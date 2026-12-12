//! Mapping between declarations, queued values and layout version 1.

use super::StoredRow;
use crate::{ColumnType, Producer, TableDefinition, TenantScope, Value};
use duckdb::types::{OrderedMap, TimeUnit, Value as SqlValue};
use duckdb::{Connection, params};

const FILE_SCHEMA: &str = r#"
    CREATE SCHEMA "transect";
    CREATE TABLE "transect"."file" ("layout_version" INTEGER, "run_id" VARCHAR, "file_number" BIGINT);
    CREATE TABLE "transect"."tables" ("namespace" VARCHAR, "name" VARCHAR, "definition" VARCHAR);
    CREATE TABLE "transect"."producers" ("run_id" VARCHAR, "service" VARCHAR, "host" VARCHAR,
        "process" VARCHAR, "pid" BIGINT, "parent_run_id" VARCHAR)
"#;

pub(super) fn init_file(
    db: &mut Connection,
    run_id: &str,
    number: i64,
    producer: &Producer,
) -> duckdb::Result<()> {
    let tx = db.transaction()?;
    tx.execute_batch(FILE_SCHEMA)?;
    tx.execute(
        r#"INSERT INTO "transect"."file" VALUES (1, ?, ?)"#,
        params![run_id, number],
    )?;
    tx.execute(
        r#"INSERT INTO "transect"."producers" VALUES (?, ?, ?, ?, ?, ?)"#,
        params![
            run_id,
            producer.service,
            producer.host,
            producer.process,
            producer.pid,
            producer.parent_run_id
        ],
    )?;
    tx.commit()
}

pub(super) fn identifier(name: &str) -> String {
    format!(r#""{}""#, name.replace('"', "\"\""))
}

const fn sql_type(column: ColumnType) -> &'static str {
    match column {
        ColumnType::Boolean => "BOOLEAN",
        ColumnType::Integer => "BIGINT",
        ColumnType::Float => "DOUBLE",
        ColumnType::Text | ColumnType::Json => "VARCHAR",
        ColumnType::Bytes => "BLOB",
        ColumnType::Timestamp => "TIMESTAMP",
    }
}

pub(super) fn create_table(db: &Connection, table: &TableDefinition) -> duckdb::Result<()> {
    let namespace = identifier(&table.namespace);
    let name = identifier(&table.name);
    let mut columns = vec![
        r#""_transect_run_id" VARCHAR"#.into(),
        r#""_transect_position" BIGINT"#.into(),
        r#""_transect_observed_time" TIMESTAMP"#.into(),
        r#""_transect_attribution" VARCHAR"#.into(),
    ];
    if table.tenant_scope == TenantScope::TenantScoped {
        let levels: Vec<_> = table
            .tenant_levels
            .iter()
            .map(|level| format!("{} VARCHAR", identifier(level)))
            .collect();
        columns.push(format!(
            r#""_transect_tenant" STRUCT({})"#,
            levels.join(", ")
        ));
    }
    for column in &table.columns {
        columns.push(format!(
            "{} {}",
            identifier(&column.name),
            sql_type(column.column_type)
        ));
    }
    db.execute_batch(&format!(
        "CREATE SCHEMA IF NOT EXISTS {namespace}; CREATE TABLE {namespace}.{name} ({})",
        columns.join(", ")
    ))?;
    db.execute(
        r#"INSERT INTO "transect"."tables" VALUES (?, ?, ?)"#,
        params![table.namespace, table.name, table.definition_json()],
    )?;
    Ok(())
}

fn sql_value(value: Option<&Value>) -> SqlValue {
    match value {
        // Row preparation refuses an oversized JSON value before enqueueing.
        None | Some(Value::OversizeJson) => SqlValue::Null,
        Some(Value::Boolean(b)) => SqlValue::Boolean(*b),
        Some(Value::Integer(i)) => SqlValue::BigInt(*i),
        Some(Value::Float(f)) => SqlValue::Double(*f),
        Some(Value::Text(s)) => SqlValue::Text(s.clone()),
        Some(Value::Bytes(b)) => SqlValue::Blob(b.clone()),
        Some(Value::Timestamp(t)) => SqlValue::Timestamp(TimeUnit::Microsecond, *t),
        Some(Value::Json(j)) => SqlValue::Text(j.as_str().into()),
    }
}

pub(super) fn stored_values(row: &StoredRow, run_id: &str) -> Vec<SqlValue> {
    let attribution = match (&row.table.tenant_scope, &row.tenant) {
        (TenantScope::TenantFree, _) => "untenanted",
        (TenantScope::TenantScoped, Some(_)) => "attributed",
        (TenantScope::TenantScoped, None) => "unattributed",
    };
    let mut values = vec![
        SqlValue::Text(run_id.into()),
        SqlValue::BigInt(row.position),
        SqlValue::Timestamp(TimeUnit::Microsecond, row.observed_time),
        SqlValue::Text(attribution.into()),
    ];
    if row.table.tenant_scope == TenantScope::TenantScoped {
        values.push(row.tenant.as_ref().map_or(SqlValue::Null, |tenant| {
            let fields: Vec<_> = row
                .table
                .tenant_levels
                .iter()
                .cloned()
                .zip(tenant.iter().cloned().map(SqlValue::Text))
                .collect();
            SqlValue::Struct(OrderedMap::from(fields))
        }));
    }
    values.extend(row.values.iter().map(|v| sql_value(v.as_ref())));
    values
}
