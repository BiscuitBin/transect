//! DuckDB Arrow sink with schema evolution (`ALTER TABLE ... ADD COLUMN IF NOT EXISTS`,
//! `ALTER TABLE ... ALTER COLUMN ... SET DATA TYPE`, and `INSERT INTO ... BY NAME`).
//!
//! Uses `duckdb::vtab::arrow::{ArrowVTab, ArrowBatchRegistration}` rather than
//! `Appender::append_record_batch` because `Appender` requires positional column
//! equality with the target table schema, whereas `INSERT INTO ... BY NAME SELECT ...
//! FROM arrow(?)` natively handles:
//! - columns arriving in arbitrary order across flushes,
//! - later batches omitting columns that already exist in the table (NULL-filled by DuckDB),
//! - type widening/casts when the DuckDB column is already wider than an incoming batch.

use duckdb::arrow::datatypes::DataType;
use duckdb::arrow::record_batch::RecordBatch;
use duckdb::vtab::arrow::{ArrowBatchRegistration, ArrowVTab};
use duckdb::Connection;
use indexmap::IndexMap;
use std::collections::HashMap;
use std::fmt;
use std::path::Path;

#[derive(Debug)]
pub enum SinkError {
    DuckDb(duckdb::Error),
    UnsupportedArrowType(DataType),
    Sql(String),
}

impl fmt::Display for SinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SinkError::DuckDb(e) => write!(f, "duckdb error: {e}"),
            SinkError::UnsupportedArrowType(dt) => write!(f, "unsupported Arrow type: {dt:?}"),
            SinkError::Sql(s) => write!(f, "sql error: {s}"),
        }
    }
}

impl std::error::Error for SinkError {}

impl From<duckdb::Error> for SinkError {
    fn from(e: duckdb::Error) -> Self {
        SinkError::DuckDb(e)
    }
}

/// Summary of schema changes and rows written by a single `flush_batch` call.
#[derive(Debug, Clone, Default)]
pub struct FlushReport {
    pub created_table: bool,
    pub added_columns: Vec<(String, String)>,
    pub altered_columns: Vec<(String, String, String)>,
    pub rows_inserted: usize,
}

/// Manages a DuckDB connection and handles incremental schema evolution + Arrow batch inserts.
pub struct DuckDbSink {
    conn: Connection,
    table_schemas: HashMap<String, IndexMap<String, String>>,
}

impl DuckDbSink {
    pub fn open_in_memory() -> Result<Self, SinkError> {
        let conn = Connection::open_in_memory()?;
        Self::from_connection(conn)
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self, SinkError> {
        let conn = Connection::open(path)?;
        Self::from_connection(conn)
    }

    fn from_connection(conn: Connection) -> Result<Self, SinkError> {
        conn.register_table_function::<ArrowVTab>("arrow")?;
        Ok(Self {
            conn,
            table_schemas: HashMap::new(),
        })
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    /// Flush a dense Arrow `RecordBatch` into `table_name`, creating the table or evolving
    /// its schema as needed before executing `INSERT INTO <table> BY NAME SELECT ... FROM arrow(?)`.
    pub fn flush_batch(
        &mut self,
        table_name: &str,
        batch: RecordBatch,
    ) -> Result<FlushReport, SinkError> {
        let num_rows = batch.num_rows();
        if num_rows == 0 {
            return Ok(FlushReport::default());
        }

        let mut report = FlushReport {
            rows_inserted: num_rows,
            ..FlushReport::default()
        };

        // Load existing schema from DuckDB if not cached yet (handles reopened databases).
        if !self.table_schemas.contains_key(table_name) {
            if let Some(existing) = self.load_table_schema(table_name)? {
                self.table_schemas.insert(table_name.to_owned(), existing);
            }
        }

        let quoted_table = quote_ident(table_name);
        let schema = batch.schema();
        let incoming_cols: Vec<(String, &'static str)> = schema
            .fields()
            .iter()
            .map(|f| {
                let sql_type = arrow_type_to_duckdb_sql(f.data_type())?;
                Ok((f.name().clone(), sql_type))
            })
            .collect::<Result<_, SinkError>>()?;

        let mut needs_explicit_cast = false;

        if !self.table_schemas.contains_key(table_name) {
            // Create table with the first batch's columns.
            let col_defs: Vec<String> = incoming_cols
                .iter()
                .map(|(name, ty)| format!("{} {ty}", quote_ident(name)))
                .collect();
            let create_sql = format!(
                "CREATE TABLE IF NOT EXISTS {quoted_table} ({})",
                col_defs.join(", ")
            );
            self.conn.execute_batch(&create_sql)?;
            let mut map = IndexMap::new();
            for (name, ty) in &incoming_cols {
                map.insert(name.clone(), (*ty).to_owned());
            }
            self.table_schemas.insert(table_name.to_owned(), map);
            report.created_table = true;
        } else {
            let table_cols = self.table_schemas.get_mut(table_name).unwrap();
            for (name, incoming_ty) in &incoming_cols {
                match table_cols.get(name) {
                    None => {
                        let alter_sql = format!(
                            "ALTER TABLE {quoted_table} ADD COLUMN IF NOT EXISTS {} {incoming_ty}",
                            quote_ident(name)
                        );
                        self.conn.execute_batch(&alter_sql)?;
                        table_cols.insert(name.clone(), (*incoming_ty).to_owned());
                        report
                            .added_columns
                            .push((name.clone(), (*incoming_ty).to_owned()));
                    }
                    Some(existing_ty) => {
                        let existing_norm = normalize_duckdb_type(existing_ty);
                        if existing_norm != *incoming_ty {
                            let unified = unify_duckdb_types(existing_norm, incoming_ty);
                            if unified != existing_norm {
                                let alter_sql = format!(
                                    "ALTER TABLE {quoted_table} ALTER COLUMN {} SET DATA TYPE {unified}",
                                    quote_ident(name)
                                );
                                self.conn.execute_batch(&alter_sql)?;
                                report.altered_columns.push((
                                    name.clone(),
                                    existing_norm.to_owned(),
                                    unified.to_owned(),
                                ));
                                table_cols.insert(name.clone(), unified.to_owned());
                            }
                            if unified != *incoming_ty {
                                needs_explicit_cast = true;
                            }
                        }
                    }
                }
            }
        }

        let reg = ArrowBatchRegistration::new(batch);
        let insert_sql = if !needs_explicit_cast {
            format!("INSERT INTO {quoted_table} BY NAME SELECT * FROM arrow(?)")
        } else {
            let table_cols = self.table_schemas.get(table_name).unwrap();
            let select_exprs: Vec<String> = incoming_cols
                .iter()
                .map(|(name, incoming_ty)| {
                    let q = quote_ident(name);
                    let target_ty = table_cols
                        .get(name)
                        .map(|s| normalize_duckdb_type(s))
                        .unwrap_or(*incoming_ty);
                    if target_ty == *incoming_ty {
                        q
                    } else {
                        format!("CAST({q} AS {target_ty}) AS {q}")
                    }
                })
                .collect();
            format!(
                "INSERT INTO {quoted_table} BY NAME SELECT {} FROM arrow(?)",
                select_exprs.join(", ")
            )
        };

        self.conn.execute(&insert_sql, [&reg])?;
        Ok(report)
    }

    /// Alternative fast-path helper using `Appender::append_record_batch` for benchmarking
    /// comparison when the schema is already fixed and columns are in exact positional order.
    pub fn flush_batch_via_appender(
        &mut self,
        table_name: &str,
        batch: RecordBatch,
    ) -> Result<usize, SinkError> {
        let num_rows = batch.num_rows();
        if num_rows == 0 {
            return Ok(0);
        }
        if !self.table_schemas.contains_key(table_name) {
            if let Some(existing) = self.load_table_schema(table_name)? {
                self.table_schemas.insert(table_name.to_owned(), existing);
            } else {
                let quoted_table = quote_ident(table_name);
                let schema = batch.schema();
                let mut map = IndexMap::new();
                let mut col_defs = Vec::with_capacity(schema.fields().len());
                for f in schema.fields() {
                    let ty = arrow_type_to_duckdb_sql(f.data_type())?;
                    col_defs.push(format!("{} {ty}", quote_ident(f.name())));
                    map.insert(f.name().clone(), ty.to_owned());
                }
                let create_sql = format!(
                    "CREATE TABLE IF NOT EXISTS {quoted_table} ({})",
                    col_defs.join(", ")
                );
                self.conn.execute_batch(&create_sql)?;
                self.table_schemas.insert(table_name.to_owned(), map);
            }
        }
        let mut app = self.conn.appender(table_name)?;
        app.append_record_batch(batch)?;
        app.flush()?;
        Ok(num_rows)
    }

    fn load_table_schema(
        &self,
        table_name: &str,
    ) -> Result<Option<IndexMap<String, String>>, SinkError> {
        let mut stmt = self.conn.prepare(
            "SELECT column_name, data_type FROM information_schema.columns \
             WHERE table_schema = 'main' AND table_name = ? \
             ORDER BY ordinal_position",
        )?;
        let mut rows = stmt.query([table_name])?;
        let mut cols = IndexMap::new();
        while let Some(row) = rows.next()? {
            let name: String = row.get(0)?;
            let dt: String = row.get(1)?;
            cols.insert(name, dt);
        }
        if cols.is_empty() {
            Ok(None)
        } else {
            Ok(Some(cols))
        }
    }
}

pub fn quote_ident(ident: &str) -> String {
    format!("\"{}\"", ident.replace('"', "\"\""))
}

pub fn arrow_type_to_duckdb_sql(dt: &DataType) -> Result<&'static str, SinkError> {
    match dt {
        DataType::Boolean => Ok("BOOLEAN"),
        DataType::Int64 => Ok("BIGINT"),
        DataType::UInt64 => Ok("UBIGINT"),
        DataType::Float64 => Ok("DOUBLE"),
        DataType::Utf8 => Ok("VARCHAR"),
        DataType::Binary => Ok("BLOB"),
        other => Err(SinkError::UnsupportedArrowType(other.clone())),
    }
}

fn normalize_duckdb_type(ty: &str) -> &str {
    match ty.to_ascii_uppercase().as_str() {
        "BOOLEAN" | "BOOL" => "BOOLEAN",
        "BIGINT" | "INT8" | "LONG" => "BIGINT",
        "UBIGINT" => "UBIGINT",
        "DOUBLE" | "FLOAT8" => "DOUBLE",
        "VARCHAR" | "TEXT" | "STRING" => "VARCHAR",
        "BLOB" | "BYTEA" => "BLOB",
        _ => ty,
    }
}

/// Type-unification lattice for cross-flush DuckDB schema evolution.
pub fn unify_duckdb_types(existing: &str, incoming: &str) -> &'static str {
    let a = normalize_duckdb_type(existing);
    let b = normalize_duckdb_type(incoming);
    if a == b {
        return match a {
            "BOOLEAN" => "BOOLEAN",
            "BIGINT" => "BIGINT",
            "UBIGINT" => "UBIGINT",
            "DOUBLE" => "DOUBLE",
            "BLOB" => "BLOB",
            _ => "VARCHAR",
        };
    }
    match (a, b) {
        ("BIGINT", "DOUBLE") | ("DOUBLE", "BIGINT") => "DOUBLE",
        _ => "VARCHAR",
    }
}
