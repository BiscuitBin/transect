//! Layout version 1: the tables of a file, and how a row becomes one of theirs.

use crate::{ColumnType, TableDefinition, Value, producer::ProducerInfo, queue::Row};
use duckdb::{
    Appender, Connection, appender_params_from_iter, params,
    types::{TimeUnit, ToSqlOutput, ValueRef},
};
use uuid::Uuid;

/// No table has a constraint or an index: the client keeps the layout's rules itself.
const FILE_TABLES: &str = r#"
    CREATE SCHEMA "transect";
    CREATE TABLE "transect"."file" (layout_version INTEGER, run_id UUID, file_number BIGINT);
    CREATE TABLE "transect"."tables" (namespace VARCHAR, name VARCHAR, definition VARCHAR);
    CREATE TABLE "transect"."producers" (run_id UUID, service VARCHAR, host VARCHAR,
        process VARCHAR, pid BIGINT, parent_run_id UUID)"#;

/// Where the rows of one keyed table wait until it is known which of them stay.
const STAGING: &str = r#"temp.main."transect_staging""#;

/// Makes the tables that every file has.
pub(super) fn create_file(
    db: &mut Connection,
    run_id: Uuid,
    file_number: u64,
) -> duckdb::Result<()> {
    let transaction = db.transaction()?;
    transaction.execute_batch(FILE_TABLES)?;
    transaction.execute(
        r#"INSERT INTO "transect"."file" VALUES (1, ?, ?)"#,
        params![run_id.to_string(), file_number],
    )?;
    transaction.commit()
}

pub(super) fn add_producer(db: &Connection, producer: &ProducerInfo) -> duckdb::Result<()> {
    db.execute(
        r#"INSERT INTO "transect"."producers" VALUES (?, ?, ?, ?, ?, ?)"#,
        params![
            producer.run_id.to_string(),
            producer.service,
            producer.host,
            producer.process,
            producer.pid,
            producer.parent_run_id.map(|id| id.to_string()),
        ],
    )?;
    Ok(())
}

pub(super) fn create_table(db: &Connection, table: &TableDefinition) -> duckdb::Result<()> {
    let own = [
        "_transect_run_id UUID",
        "_transect_position BIGINT",
        "_transect_observed_time TIMESTAMPTZ",
        "_transect_attribution VARCHAR",
    ];
    let levels = level_columns(table).map(|level| format!("{level} VARCHAR"));
    let declared = table
        .columns
        .iter()
        .map(|column| format!("{} {}", quoted(&column.name), sql_type(column.column_type)));
    let columns: Vec<String> = own
        .map(str::to_owned)
        .into_iter()
        .chain(levels)
        .chain(declared)
        .collect();
    db.execute_batch(&format!(
        "CREATE SCHEMA IF NOT EXISTS {}; CREATE TABLE {} ({})",
        quoted(&table.namespace),
        full_name(table),
        columns.join(", ")
    ))?;
    db.execute(
        r#"INSERT INTO "transect"."tables" VALUES (?, ?, ?)"#,
        params![table.namespace, table.name, table.to_json_text()],
    )?;
    Ok(())
}

pub(super) fn add_rows(
    db: &Connection,
    table: &TableDefinition,
    rows: &[&Row],
) -> duckdb::Result<()> {
    append_all(
        db.appender_to_db(&table.name, &table.namespace)?,
        rows,
        false,
    )
}

/// Rewrites a table with the rows of each run together, in the order of their positions.
/// The table that takes its place is the same but for that: none has a constraint. No
/// table of the host's can have the name it is made under.
pub(super) fn sort_by_run(db: &Connection, namespace: &str, name: &str) -> duckdb::Result<()> {
    let (namespace, name) = (quoted(namespace), quoted(name));
    db.execute_batch(&format!(
        "CREATE TABLE {namespace}._transect_sorted AS SELECT * FROM {namespace}.{name}
            ORDER BY _transect_run_id, _transect_position;
        DROP TABLE {namespace}.{name};
        ALTER TABLE {namespace}._transect_sorted RENAME TO {name}"
    ))
}

/// Adds rows to a keyed table and keeps one row for each slot, which does not include
/// the run. Each row replaces the slot's row before it, unless both are of one run and the
/// new one has the lower position. So where one batch ends and the next begins makes no
/// difference: what the file holds is the row before the first.
///
/// In SQL, the row that stays is the one with the highest position among a slot's last
/// rows that are all of one run.
///
/// The rows go through a staging table, so that `DuckDB` itself compares the keys.
pub(super) fn replace_slots(
    db: &Connection,
    table: &TableDefinition,
    rows: &[&Row],
) -> duckdb::Result<()> {
    let name = full_name(table);
    db.execute_batch(&format!(
        "CREATE TEMP TABLE {STAGING} AS SELECT *, 0::BIGINT AS _transect_arrival FROM {name} LIMIT 0"
    ))?;
    let appender = db.appender_to_catalog_and_db("transect_staging", "temp", "main")?;
    append_all(appender, rows, true)?;

    let slot = slot_columns(table);
    // The levels of an unattributed row are NULL, and it has a slot too.
    let same_slot: Vec<String> = slot
        .iter()
        .map(|column| format!("staged.{column} IS NOT DISTINCT FROM held.{column}"))
        .collect();
    let same_slot = same_slot.join(" AND ");
    let slot = slot.join(", ");
    db.execute_batch(&format!(
        "INSERT INTO {STAGING} SELECT held.*, 0 FROM {name} AS held
            SEMI JOIN {STAGING} AS staged ON {same_slot};
        DELETE FROM {name} AS held USING {STAGING} AS staged WHERE {same_slot};
        INSERT INTO {name} SELECT * EXCLUDE (_transect_arrival) FROM (
            SELECT * FROM {STAGING} QUALIFY count(DISTINCT _transect_run_id) OVER (
                PARTITION BY {slot} ORDER BY _transect_arrival DESC) = 1
            ) QUALIFY row_number() OVER (PARTITION BY {slot} ORDER BY _transect_position DESC) = 1;
        DROP TABLE {STAGING}"
    ))
}

/// What one row of a file is told apart by in a keyed table.
fn slot_columns(table: &TableDefinition) -> Vec<String> {
    ["_transect_attribution".to_owned()]
        .into_iter()
        .chain(level_columns(table))
        .chain(table.key.iter().map(|column| quoted(column)))
        .collect()
}

fn level_columns(table: &TableDefinition) -> impl Iterator<Item = String> {
    let levels = table.levels().iter();
    levels.map(|level| quoted(&format!("_transect_tenant_{level}")))
}

fn full_name(table: &TableDefinition) -> String {
    format!("{}.{}", quoted(&table.namespace), quoted(&table.name))
}

/// A name as SQL takes it, whatever is in it: a keyword is a valid name of a table.
pub(super) fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

const fn sql_type(column: ColumnType) -> &'static str {
    match column {
        ColumnType::Boolean => "BOOLEAN",
        ColumnType::Integer => "BIGINT",
        ColumnType::Float => "DOUBLE",
        ColumnType::Text | ColumnType::Json => "VARCHAR",
        ColumnType::Bytes => "BLOB",
        ColumnType::Timestamp => "TIMESTAMPTZ",
    }
}

/// Appends rows, for the staging table with the order they arrived in. The flush is
/// checked, because dropping the appender would hide its error, and the commit would then
/// succeed without the rows.
fn append_all(mut appender: Appender<'_>, rows: &[&Row], staged: bool) -> duckdb::Result<()> {
    for (arrival, row) in (1..).zip(rows) {
        append(&mut appender, row, staged.then_some(arrival))?;
    }
    appender.flush()
}

fn append(appender: &mut Appender<'_>, row: &Row, arrival: Option<i64>) -> duckdb::Result<()> {
    // The appender takes a UUID as text only, and an instant as microseconds.
    let run_id = row.table.run.producer.run_id.to_string();
    let own = [
        ValueRef::Text(run_id.as_bytes()),
        ValueRef::UBigInt(row.position),
        ValueRef::Timestamp(TimeUnit::Microsecond, row.observed_micros),
        ValueRef::Text(row.attribution.name().as_bytes()),
    ];
    let levels = row.tenant.iter().map(|level| {
        let level = level.as_ref();
        level.map_or(ValueRef::Null, |level| ValueRef::Text(level.as_bytes()))
    });
    let values = row.values.iter().map(|value| cell(value.as_ref()));
    let cells = own.into_iter().chain(levels).chain(values);
    let cells = cells.chain(arrival.map(ValueRef::BigInt));
    appender.append_row(appender_params_from_iter(cells.map(ToSqlOutput::Borrowed)))
}

fn cell(value: Option<&Value>) -> ValueRef<'_> {
    match value {
        None => ValueRef::Null,
        Some(Value::Boolean(value)) => ValueRef::Boolean(*value),
        Some(Value::Integer(value)) => ValueRef::BigInt(*value),
        Some(Value::Float(value)) => ValueRef::Double(*value),
        Some(Value::Text(value)) => ValueRef::Text(value.as_bytes()),
        Some(Value::Bytes(value)) => ValueRef::Blob(value),
        Some(Value::Timestamp(value)) => ValueRef::Timestamp(TimeUnit::Microsecond, *value),
        Some(Value::Json(value)) => ValueRef::Text(value.as_str().as_bytes()),
    }
}
