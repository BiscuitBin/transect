//! Stage the winning positions alongside the SQL transaction, publishing them only on commit.

use super::{StoredRow, layout};
use crate::{TableDefinition, TableKind, Value};
use duckdb::{Connection, appender_params_from_iter};
use std::collections::BTreeMap;
use std::io;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum KeyValue {
    Boolean(bool),
    Integer(i64),
    Timestamp(i64),
    Text(String),
    Bytes(Vec<u8>),
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Slot {
    tenant: Option<Vec<String>>,
    key: Vec<KeyValue>,
}

impl Slot {
    fn of(row: &StoredRow) -> io::Result<Self> {
        let mut key = Vec::with_capacity(row.table.key.len());
        for name in &row.table.key {
            let value = row
                .table
                .columns
                .iter()
                .position(|c| &c.name == name)
                .and_then(|i| row.values.get(i))
                .and_then(Option::as_ref);
            key.push(match value {
                Some(Value::Boolean(v)) => KeyValue::Boolean(*v),
                Some(Value::Integer(v)) => KeyValue::Integer(*v),
                Some(Value::Timestamp(v)) => KeyValue::Timestamp(*v),
                Some(Value::Text(v)) => KeyValue::Text(v.clone()),
                Some(Value::Bytes(v)) => KeyValue::Bytes(v.clone()),
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid keyed slot",
                    ));
                }
            });
        }
        Ok(Self {
            tenant: row.tenant.clone(),
            key,
        })
    }
}

#[derive(Default)]
pub(super) struct StoredTable {
    positions: BTreeMap<Slot, i64>,
    pub(super) count: u64,
}

#[derive(Default)]
pub(super) struct Changes<'a> {
    time_series: Vec<&'a StoredRow>,
    winners: BTreeMap<Slot, &'a StoredRow>,
    replaced: Vec<i64>,
}

impl<'a> Changes<'a> {
    pub(super) fn plan(rows: Vec<&'a StoredRow>, prior: Option<&StoredTable>) -> io::Result<Self> {
        let mut plan = Self::default();
        for row in rows {
            if row.table.kind != TableKind::KeyedState {
                plan.time_series.push(row);
                continue;
            }
            let slot = Slot::of(row)?;
            let old = prior.and_then(|t| t.positions.get(&slot));
            if old.is_some_and(|p| *p >= row.position) {
                continue;
            }
            let winner = plan.winners.entry(slot).or_insert_with(|| {
                plan.replaced.extend(old);
                row
            });
            if row.position > winner.position {
                *winner = row;
            }
        }
        Ok(plan)
    }

    pub(super) fn write(
        &self,
        db: &Connection,
        table: &TableDefinition,
        run: &str,
    ) -> duckdb::Result<()> {
        if !self.replaced.is_empty() {
            // These are our own committed integer positions, never caller-supplied SQL.
            let positions: Vec<_> = self.replaced.iter().map(i64::to_string).collect();
            let sql = format!(
                r#"DELETE FROM {}.{} WHERE "_transect_position" IN ({})"#,
                layout::identifier(&table.namespace),
                layout::identifier(&table.name),
                positions.join(",")
            );
            db.execute(&sql, [])?;
        }
        let mut appender = db.appender_to_db(&table.name, &table.namespace)?;
        for row in self.time_series.iter().chain(self.winners.values()) {
            let values = layout::stored_values(row, run);
            appender.append_row(appender_params_from_iter(values))?;
        }
        appender.flush()
    }

    pub(super) fn commit(self, table: &mut StoredTable) {
        let inserted = self.time_series.len() + self.winners.len() - self.replaced.len();
        table.count += u64::try_from(inserted).unwrap_or(u64::MAX);
        table.positions.extend(
            self.winners
                .into_iter()
                .map(|(slot, row)| (slot, row.position)),
        );
    }
}
