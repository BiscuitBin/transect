//! The frames that a run in another process sends to the writer, and the rows in them.
#![no_main]
#![forbid(unsafe_code)]

use libfuzzer_sys::fuzz_target;
use libtransect::{Column, ColumnType, TableDefinition, fuzzing::rows_taken};
use std::{hint::black_box, sync::LazyLock};

/// Small tables, so that chance finds rows that fit: one with a tenant and nothing else, and
/// one for each type of column.
static TABLES: LazyLock<Vec<TableDefinition>> = LazyLock::new(|| {
    let types = [
        ColumnType::Boolean,
        ColumnType::Integer,
        ColumnType::Float,
        ColumnType::Text,
        ColumnType::Bytes,
        ColumnType::Timestamp,
        ColumnType::Json,
    ];
    let one_column = |kind| {
        let columns = vec![Column::new("value", kind, true)];
        TableDefinition::time_series("ops", "events", columns)
    };
    let mut tables: Vec<_> = types.map(one_column).into();
    let mut with_tenant = TableDefinition::time_series("ops", "events", vec![]);
    with_tenant.tenant_levels = Some(vec!["org".to_owned()]);
    tables.push(with_tenant);
    tables
});

// No bytes may panic or overflow the stack. The core's own tests say
// which rows are taken.
fuzz_target!(|data: &[u8]| {
    black_box(rows_taken(data, &TABLES, 256 * 1024));
});
