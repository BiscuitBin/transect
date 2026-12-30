//! What a host offers in one write, and the check that turns it into a row.

use crate::{Column, ColumnType, TableDefinition, TableKind, Value, WriteOutcome};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Values by the name of their column.
pub type RowValues = BTreeMap<String, Value>;

/// The values of one write.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum WriteValues {
    /// For a time series table.
    Row(RowValues),
    /// For a keyed state table: each part holds only its own columns.
    Keyed {
        /// The columns of the key.
        key: RowValues,
        /// The other columns.
        values: RowValues,
    },
    /// What the host was given cannot be made into values. The write is refused as
    /// invalid.
    Invalid,
}

/// The value of one tenant level.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TenantValue {
    /// Text. An empty one counts as missing.
    Text(String),
    /// The host said that there is none.
    Missing,
    /// What the host was given is not text.
    Invalid,
}

/// A tenant, bound to a handle or named on one write.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Tenant {
    /// The values by the name of their level. A key that is not text, whose value is not
    /// missing, goes in under a name that no table can declare, such as the empty one:
    /// like any other level that a table does not declare, it is dropped and counted.
    Levels(BTreeMap<String, TenantValue>),
    /// What the host was given is not a tenant at all.
    Invalid,
}

/// How an accepted row is marked for tenancy.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub enum Attribution {
    /// The tenant gives every level the table declares.
    Attributed,
    /// A level is missing, so none is stored.
    Unattributed,
    /// The table is tenant-free.
    Untenanted,
}

impl Attribution {
    /// The name in a database file and in the host's own language.
    ///
    /// ```
    /// assert_eq!(libtransect::Attribution::Unattributed.name(), "unattributed");
    /// ```
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Attributed => "attributed",
            Self::Unattributed => "unattributed",
            Self::Untenanted => "untenanted",
        }
    }
}

/// A write that fits its table and has not been offered to a reporter yet.
#[derive(Debug, PartialEq)]
pub(crate) struct Prepared {
    pub(crate) attribution: Attribution,
    /// One entry for each declared level, in order: all are set, or none is.
    pub(crate) tenant: Vec<Option<String>>,
    /// One entry for each declared column, in the definition's order.
    pub(crate) values: Vec<Option<Value>>,
    /// The bytes of the values and of the tenant.
    pub(crate) size: usize,
    /// Whether the write itself named a level the table does not declare.
    pub(crate) tenant_dropped: bool,
}

/// Checks one write against its table: first that it fits, then that it is not too large.
///
/// `bound` is the handle's tenant and `named` the write's own, which replaces it whole.
pub(crate) fn prepare(
    table: &TableDefinition,
    values: WriteValues,
    bound: Option<&Tenant>,
    named: Option<&Tenant>,
    max_size: usize,
) -> Result<Prepared, WriteOutcome> {
    let values = by_column(table, values)
        .and_then(|values| in_order(table, values))
        .ok_or(WriteOutcome::RejectedInvalid)?;
    let (attribution, tenant) =
        attribute(table, named.or(bound)).ok_or(WriteOutcome::RejectedInvalid)?;
    let size = size_of(&values, &tenant);
    if size > max_size {
        return Err(WriteOutcome::RejectedOversize);
    }
    Ok(Prepared {
        attribution,
        tenant,
        values,
        size,
        tenant_dropped: names_other_levels(table, named),
    })
}

/// The write's values as one set, if it has the parts its table's kind asks for.
fn by_column(table: &TableDefinition, values: WriteValues) -> Option<RowValues> {
    match (table.kind, values) {
        (TableKind::TimeSeries, WriteValues::Row(values)) => Some(values),
        (TableKind::KeyedState, WriteValues::Keyed { key, mut values }) => {
            let of_the_key = |name: &String| table.key.contains(name);
            let apart = key.keys().all(of_the_key) && !values.keys().any(of_the_key);
            values.extend(key);
            apart.then_some(values)
        }
        _ => None,
    }
}

/// The values in the order of the columns, if every one fits and none is left over.
fn in_order(table: &TableDefinition, mut values: RowValues) -> Option<Vec<Option<Value>>> {
    let mut ordered = Vec::with_capacity(table.columns.len());
    for column in &table.columns {
        let value = values.remove(&column.name).filter(|value| {
            // A null fits no column but one for json, where it counts as leaving it out.
            column.column_type != ColumnType::Json || !is_null(value)
        });
        if !fits_column(column, value.as_ref()) {
            return None;
        }
        ordered.push(value);
    }
    values.is_empty().then_some(ordered)
}

/// Whether a column can hold this value, or none. A json null is never a value of its own.
pub(crate) fn fits_column(column: &Column, value: Option<&Value>) -> bool {
    value.map_or(!column.required, |value| {
        value.fits(column.column_type) && !is_null(value)
    })
}

/// The bytes that count towards the size of a row.
pub(crate) fn size_of(values: &[Option<Value>], tenant: &[Option<String>]) -> usize {
    let levels = tenant.iter().flatten().map(String::len);
    let values = values.iter().flatten().map(Value::size);
    values.chain(levels).fold(0, usize::saturating_add)
}

fn is_null(value: &Value) -> bool {
    matches!(value, Value::Json(text) if text.as_str() == "null")
}

/// The levels to store and the mark that goes with them, or `None` if the tenant is
/// invalid for this table. A tenant-free table takes any.
fn attribute(
    table: &TableDefinition,
    tenant: Option<&Tenant>,
) -> Option<(Attribution, Vec<Option<String>>)> {
    let Some(declared) = &table.tenant_levels else {
        return Some((Attribution::Untenanted, Vec::new()));
    };
    let nothing = BTreeMap::new();
    let given = match tenant {
        None => &nothing,
        Some(Tenant::Levels(given)) => given,
        Some(Tenant::Invalid) => return None,
    };
    let mut levels = Vec::with_capacity(declared.len());
    for name in declared {
        levels.push(match given.get(name) {
            Some(TenantValue::Invalid) => return None,
            Some(TenantValue::Text(text)) if !text.is_empty() => Some(text.clone()),
            _ => None,
        });
    }
    if levels.iter().all(Option::is_some) {
        Some((Attribution::Attributed, levels))
    } else {
        Some((Attribution::Unattributed, vec![None; declared.len()]))
    }
}

fn names_other_levels(table: &TableDefinition, named: Option<&Tenant>) -> bool {
    match named {
        None => false,
        Some(Tenant::Invalid) => true,
        Some(Tenant::Levels(levels)) => levels.iter().any(|(name, value)| {
            let missing = match value {
                TenantValue::Missing => true,
                TenantValue::Text(text) => text.is_empty(),
                TenantValue::Invalid => false,
            };
            !missing && !table.levels().contains(name)
        }),
    }
}

#[cfg(test)]
#[path = "row_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
