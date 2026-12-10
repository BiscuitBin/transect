use std::collections::BTreeMap;
use std::sync::Arc;

use crate::{TableDefinition, TableKind, TenantScope, Value, WriteOutcome, store::StoredRow};

/// Values supplied by column name.
pub type RowValues = BTreeMap<String, Value>;

/// Arguments to one host write. Key and value dictionaries have separate domains.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum WriteValues {
    /// One dictionary of time series column values.
    TimeSeries(RowValues),
    /// The key and the remaining values of a keyed observation.
    Keyed {
        /// All and only the declared key columns.
        key: RowValues,
        /// Supplied non-key columns.
        values: RowValues,
    },
    /// A host argument could not be represented as valid row values.
    Invalid,
}

/// A tenant level supplied by a host.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TenantValue {
    /// Exact UTF-8 text. The empty string counts as missing.
    Text(String),
    /// An explicitly absent level.
    Missing,
    /// A value that cannot be represented as UTF-8 text.
    Invalid,
}

/// A handle binding or a complete per-write replacement for it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TenantPath {
    /// Values indexed by their supplied level names.
    Levels(BTreeMap<String, TenantValue>),
    /// The host supplied a malformed path.
    Invalid,
}

/// The tenant marking stored on an accepted write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Attribution {
    /// The row has every declared tenant level.
    Attributed,
    /// At least one declared level was missing.
    Unattributed,
    /// The table is tenant-free.
    Untenanted,
}

/// One write observed by a fake reporter, including its original arguments.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct RecordedWrite {
    /// Table definition and declaring component, absent for a non-table argument.
    pub table: Option<Arc<TableDefinition>>,
    /// The supplied key and values.
    pub values: WriteValues,
    /// How the core handled this write.
    pub outcome: WriteOutcome,
    /// Tenant marking for an accepted write.
    pub attribution: Option<Attribution>,
    /// Stored names and values in declaration order.
    pub tenant: Vec<(String, String)>,
    /// An accepted write supplied at least one unused non-empty level.
    pub tenant_dropped: bool,
}

fn drops_levels(table: &TableDefinition, supplied: Option<&TenantPath>) -> bool {
    match supplied {
        None => false,
        Some(TenantPath::Invalid) => true,
        Some(TenantPath::Levels(levels)) => levels.iter().any(|(name, value)| {
            !table.tenant_levels.contains(name)
                && !matches!(value, TenantValue::Missing)
                && !matches!(value, TenantValue::Text(s) if s.is_empty())
        }),
    }
}

fn resolve_tenant(
    table: &TableDefinition,
    bound: Option<&TenantPath>,
) -> Result<Option<Vec<String>>, WriteOutcome> {
    if table.tenant_scope == TenantScope::TenantFree {
        return Ok(None);
    }
    let Some(bound) = bound else { return Ok(None) };
    let TenantPath::Levels(levels) = bound else {
        return Err(WriteOutcome::RejectedInvalid);
    };
    let mut path = Vec::with_capacity(table.tenant_levels.len());
    for name in &table.tenant_levels {
        match levels.get(name) {
            Some(TenantValue::Invalid) => return Err(WriteOutcome::RejectedInvalid),
            Some(TenantValue::Text(s)) if !s.is_empty() => path.push(s.clone()),
            _ => (),
        }
    }
    Ok((path.len() == table.tenant_levels.len()).then_some(path))
}

fn columns_for(table: &TableDefinition, input: WriteValues) -> Result<RowValues, WriteOutcome> {
    match (table.kind, input) {
        (TableKind::TimeSeries, WriteValues::TimeSeries(values)) => Ok(values),
        (TableKind::KeyedState, WriteValues::Keyed { key, mut values }) => {
            if key.len() != table.key.len()
                || !table
                    .key
                    .iter()
                    .all(|n| key.contains_key(n) && !values.contains_key(n))
            {
                return Err(WriteOutcome::RejectedInvalid);
            }
            values.extend(key);
            Ok(values)
        }
        _ => Err(WriteOutcome::RejectedInvalid),
    }
}

pub(crate) struct Prepared {
    pub(crate) row: StoredRow,
    pub(crate) size: usize,
    pub(crate) dropped: bool,
}

impl RecordedWrite {
    pub(crate) fn candidate(
        table: Option<&Arc<TableDefinition>>,
        values: WriteValues,
        prepared: Option<&Prepared>,
    ) -> Self {
        let path = prepared.and_then(|p| p.row.tenant.as_deref());
        let attribution = prepared.map(|p| match (p.row.table.tenant_scope, path) {
            (TenantScope::TenantFree, _) => Attribution::Untenanted,
            (_, None) => Attribution::Unattributed,
            (_, Some(_)) => Attribution::Attributed,
        });
        Self {
            table: table.cloned(),
            values,
            outcome: WriteOutcome::Accepted,
            attribution,
            tenant: table
                .into_iter()
                .flat_map(|t| &t.tenant_levels)
                .cloned()
                .zip(path.unwrap_or_default().iter().cloned())
                .collect(),
            tenant_dropped: prepared.is_some_and(|p| p.dropped),
        }
    }

    pub(crate) fn decide(&mut self, outcome: WriteOutcome) {
        self.outcome = outcome;
        if outcome != WriteOutcome::Accepted {
            self.attribution = None;
            self.tenant.clear();
            self.tenant_dropped = false;
        }
    }
}

pub(crate) fn prepare(
    table: &Arc<TableDefinition>,
    input: WriteValues,
    handle: Option<&TenantPath>,
    supplied: Option<&TenantPath>,
    max: usize,
) -> Result<Prepared, WriteOutcome> {
    let mut input = columns_for(table, input)?;
    let tenant = resolve_tenant(table, supplied.or(handle))?;
    let mut size = tenant
        .iter()
        .flatten()
        .fold(0_usize, |n, s| n.saturating_add(s.len()));
    let mut values = Vec::with_capacity(table.columns.len());
    for col in &table.columns {
        let v = input.remove(&col.name).filter(|v| {
            !(col.column_type == crate::ColumnType::Json
                && matches!(v, Value::Json(j) if j.as_str() == "null"))
        });
        match &v {
            Some(val) if val.fits(col.column_type) => size = size.saturating_add(val.size_bytes()),
            None if !col.required => (),
            _ => return Err(WriteOutcome::RejectedInvalid),
        }
        values.push(v);
    }
    if !input.is_empty() {
        return Err(WriteOutcome::RejectedInvalid);
    }
    if size > max {
        return Err(WriteOutcome::RejectedOversize);
    }
    let row = StoredRow {
        table: Arc::clone(table),
        position: 0,
        observed_time: 0,
        tenant,
        values,
    };
    Ok(Prepared {
        row,
        size,
        dropped: drops_levels(table, supplied),
    })
}
