//! DuckDB Arrow sink with schema evolution (`ALTER TABLE ... ADD COLUMN IF NOT EXISTS`,
//! `ALTER TABLE ... ALTER COLUMN ... SET DATA TYPE`, and `INSERT INTO ... BY NAME`).
//!
//! Uses `duckdb::vtab::arrow::{ArrowVTab, ArrowBatchRegistration}` rather than
//! `Appender::append_record_batch` because `Appender` requires positional column
//! equality with the target table schema, whereas `INSERT INTO ... BY NAME SELECT ...
//! FROM arrow(?)` natively handles:
//! - columns arriving in arbitrary order across flushes,
//! - later batches omitting columns that already exist in the table,
//! - type widening/casts when the DuckDB column is already wider or user-defined.
//!
//! Key round-1 & round-2 hardening:
//! - `flush_batch` takes `&RecordBatch` (B7) so the caller retains ownership on error.
//! - DDL + `INSERT` execute in one DuckDB transaction, and `ROLLBACK` runs ONLY if
//!   `flush_batch` itself successfully executed `BEGIN TRANSACTION` (B7, E9).
//! - Explicit all-nil (`DataType::Null`) columns for existing DuckDB columns emit
//!   `CAST(NULL AS <existing_type>) AS "<col>"` so `DEFAULT` values are NOT substituted (E1)
//!   and the column's type is never demoted (A2). Brand-new all-nil columns are deferred.
//! - Zero-column batches (`{}` empty maps, E7) insert `DEFAULT VALUES` into existing tables
//!   or fail cleanly before commit if the table does not exist yet.
//! - On a schema cache miss for an existing table, the catalog is refreshed from
//!   `information_schema.columns` so out-of-band DDL (`ALTER TABLE`) is respected (E10).
//! - Exact precision-loss detection for `BIGINT <-> DOUBLE` in BOTH arrival orders (E3, E15).

use crate::compactor::i64_loses_precision_as_f64;
use duckdb::arrow::array::{Array, Int64Array};
use duckdb::arrow::datatypes::{DataType, Schema, TimeUnit};
use duckdb::arrow::record_batch::RecordBatch;
use duckdb::vtab::arrow::{ArrowBatchRegistration, ArrowVTab};
use duckdb::Connection;
use indexmap::IndexMap;
use std::collections::HashMap;
use std::fmt;
use std::path::Path;
use std::sync::Arc;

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
    /// Columns whose incoming batch was all-NULL (`DataType::Null`) and therefore skipped
    /// from DDL/type inference so they cannot create or demote a column type (A2).
    pub skipped_null_columns: Vec<String>,
    /// Columns where a `BIGINT <-> DOUBLE` conversion (either widening stored `BIGINT` rows
    /// to `DOUBLE`, or inserting incoming `BIGINT` rows into an existing `DOUBLE` column)
    /// actually changed the mathematical value of `count` integers (E3, E15).
    pub lossy_widened_rows: Vec<(String, usize)>,
    pub rows_inserted: usize,
}

#[derive(Debug, Clone)]
struct TableColumn {
    /// Original column name as recorded in DuckDB's catalog.
    original_name: String,
    /// DuckDB SQL `data_type` string (e.g. `"BIGINT"`, `"INTEGER"`, `"TIMESTAMP"`).
    sql_type: String,
}

/// Manages a DuckDB connection and handles incremental schema evolution + Arrow batch inserts.
pub struct DuckDbSink {
    conn: Connection,
    /// Map of `table_name.to_ascii_lowercase()` -> (`col_name.to_ascii_lowercase()` -> `TableColumn`).
    table_schemas: HashMap<String, IndexMap<String, TableColumn>>,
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

    /// Flush a dense Arrow `RecordBatch` into `table_name` inside a single DuckDB transaction.
    ///
    /// Takes `&RecordBatch` so the caller retains ownership of the batch if the flush fails (B7).
    /// Only rolls back a transaction that `flush_batch` itself began (E9).
    pub fn flush_batch(
        &mut self,
        table_name: &str,
        batch: &RecordBatch,
    ) -> Result<FlushReport, SinkError> {
        let num_rows = batch.num_rows();
        if num_rows == 0 {
            return Ok(FlushReport::default());
        }

        let table_key = table_name.to_ascii_lowercase();
        let mut refreshed_from_catalog = false;
        if !self.table_schemas.contains_key(&table_key) {
            if let Some(existing) = self.load_table_schema(table_name)? {
                self.table_schemas.insert(table_key.clone(), existing);
            }
            refreshed_from_catalog = true;
        }

        let mut report = FlushReport {
            rows_inserted: num_rows,
            ..FlushReport::default()
        };

        let schema = batch.schema();
        let mut typed_indices = Vec::with_capacity(schema.fields().len());
        let mut typed_cols: Vec<(String, String, &'static str)> =
            Vec::with_capacity(schema.fields().len());
        let mut null_cols: Vec<(String, String)> = Vec::new();

        for (idx, f) in schema.fields().iter().enumerate() {
            if f.data_type() == &DataType::Null {
                report.skipped_null_columns.push(f.name().clone());
                null_cols.push((f.name().clone(), f.name().to_ascii_lowercase()));
                continue;
            }
            let sql_type = arrow_type_to_duckdb_sql(f.data_type())?;
            typed_indices.push(idx);
            typed_cols.push((f.name().clone(), f.name().to_ascii_lowercase(), sql_type));
        }

        let quoted_table = quote_ident(table_name);
        let mut staged_schema = self.table_schemas.get(&table_key).cloned();

        // E10: If the table is cached and any incoming column (typed or all-null) is missing
        // from the cache, refresh from DuckDB's catalog BEFORE running DDL so out-of-band
        // `ALTER TABLE` changes by the user are never overwritten.
        if !refreshed_from_catalog {
            let needs_refresh = match &staged_schema {
                Some(cols) => {
                    typed_cols.iter().any(|(_, k, _)| !cols.contains_key(k))
                        || null_cols.iter().any(|(_, k)| !cols.contains_key(k))
                }
                None => false,
            };
            if needs_refresh {
                staged_schema = self.load_table_schema(table_name)?;
            }
        }

        // E9: Detect an already-active caller transaction BEFORE issuing `BEGIN TRANSACTION`.
        // Note: in `duckdb 1.20001.0`, `Connection::is_autocommit()` is a stub hardcoded to `true`,
        // and in DuckDB C++ even a failing nested `BEGIN` invalidates an active transaction so a
        // later `COMMIT` silently becomes `ROLLBACK`. Reading `txid_current()` twice returns the
        // same ID iff an explicit transaction is open, and distinct IDs in autocommit mode.
        let tx1: u64 = self
            .conn
            .query_row("SELECT txid_current()", [], |r| r.get(0))?;
        let tx2: u64 = self
            .conn
            .query_row("SELECT txid_current()", [], |r| r.get(0))?;
        if tx1 == tx2 {
            return Err(SinkError::Sql(
                "cannot start flush transaction while a transaction is already active on this connection"
                    .to_owned(),
            ));
        }

        let mut began_tx = false;
        let tx_result = (|| -> Result<(), SinkError> {
            self.conn.execute_batch("BEGIN TRANSACTION")?;
            began_tx = true;

            // Edge case 1: batch has zero columns at all (made solely of empty maps `{}`, E7).
            if typed_cols.is_empty() && null_cols.is_empty() {
                if staged_schema.is_some() {
                    let sql = format!("INSERT INTO {quoted_table} DEFAULT VALUES;");
                    for _ in 0..num_rows {
                        self.conn.execute_batch(&sql)?;
                    }
                    self.conn.execute_batch("COMMIT")?;
                    return Ok(());
                } else {
                    return Err(SinkError::Sql(format!(
                        "cannot create table '{table_name}' from a zero-column batch of {num_rows} empty map(s)"
                    )));
                }
            }

            // Edge case 2: batch had ONLY all-NULL columns (no typed columns).
            if typed_cols.is_empty() {
                if let Some(existing) = &staged_schema {
                    // E1: Explicitly project `CAST(NULL AS <ty>) AS <col>` for every named
                    // existing column so DuckDB stores NULL rather than applying column DEFAULTs.
                    let existing_null_exprs: Vec<String> = null_cols
                        .iter()
                        .filter_map(|(_, key)| {
                            existing.get(key).map(|c| {
                                format!(
                                    "CAST(NULL AS {}) AS {}",
                                    c.sql_type,
                                    quote_ident(&c.original_name)
                                )
                            })
                        })
                        .collect();
                    if !existing_null_exprs.is_empty() {
                        let sql = format!(
                            "INSERT INTO {quoted_table} BY NAME SELECT {} FROM range({num_rows})",
                            existing_null_exprs.join(", ")
                        );
                        self.conn.execute_batch(&sql)?;
                    } else {
                        let sql = format!("INSERT INTO {quoted_table} DEFAULT VALUES;");
                        for _ in 0..num_rows {
                            self.conn.execute_batch(&sql)?;
                        }
                    }
                    self.conn.execute_batch("COMMIT")?;
                    return Ok(());
                } else {
                    // Table does not exist and every column in the very first batch is all-NULL.
                    // Fallback: create VARCHAR columns so rows are not lost (pinned in E1b).
                    let col_defs: Vec<String> = report
                        .skipped_null_columns
                        .iter()
                        .map(|n| format!("{} VARCHAR", quote_ident(n)))
                        .collect();
                    let create_sql = format!(
                        "CREATE TABLE IF NOT EXISTS {quoted_table} ({})",
                        col_defs.join(", ")
                    );
                    self.conn.execute_batch(&create_sql)?;
                    let null_exprs: Vec<String> = report
                        .skipped_null_columns
                        .iter()
                        .map(|n| format!("CAST(NULL AS VARCHAR) AS {}", quote_ident(n)))
                        .collect();
                    let ins_sql = format!(
                        "INSERT INTO {quoted_table} BY NAME SELECT {} FROM range({num_rows})",
                        null_exprs.join(", ")
                    );
                    self.conn.execute_batch(&ins_sql)?;
                    let mut map = IndexMap::new();
                    for name in &report.skipped_null_columns {
                        map.insert(
                            name.to_ascii_lowercase(),
                            TableColumn {
                                original_name: name.clone(),
                                sql_type: "VARCHAR".to_owned(),
                            },
                        );
                    }
                    staged_schema = Some(map);
                    report.created_table = true;
                    self.conn.execute_batch("COMMIT")?;
                    return Ok(());
                }
            }

            let mut needs_explicit_select = false;
            let mut target_sql_types: Vec<String> = Vec::with_capacity(typed_cols.len());

            if staged_schema.is_none() {
                let col_defs: Vec<String> = typed_cols
                    .iter()
                    .map(|(name, _, ty)| format!("{} {ty}", quote_ident(name)))
                    .collect();
                let create_sql = format!(
                    "CREATE TABLE IF NOT EXISTS {quoted_table} ({})",
                    col_defs.join(", ")
                );
                self.conn.execute_batch(&create_sql)?;
                let mut map = IndexMap::new();
                for (name, key, ty) in &typed_cols {
                    map.insert(
                        key.clone(),
                        TableColumn {
                            original_name: name.clone(),
                            sql_type: (*ty).to_owned(),
                        },
                    );
                    target_sql_types.push((*ty).to_owned());
                }
                staged_schema = Some(map);
                report.created_table = true;
            } else {
                let table_cols = staged_schema.as_mut().unwrap();
                for (col_pos, (name, key, incoming_ty)) in typed_cols.iter().enumerate() {
                    match table_cols.get(key).cloned() {
                        None => {
                            let alter_sql = format!(
                                "ALTER TABLE {quoted_table} ADD COLUMN IF NOT EXISTS {} {incoming_ty}",
                                quote_ident(name)
                            );
                            self.conn.execute_batch(&alter_sql)?;
                            table_cols.insert(
                                key.clone(),
                                TableColumn {
                                    original_name: name.clone(),
                                    sql_type: (*incoming_ty).to_owned(),
                                },
                            );
                            report
                                .added_columns
                                .push((name.clone(), (*incoming_ty).to_owned()));
                            target_sql_types.push((*incoming_ty).to_owned());
                        }
                        Some(existing_col) => {
                            let existing_norm = normalize_duckdb_type(&existing_col.sql_type);
                            if existing_norm == *incoming_ty {
                                if existing_col.original_name != *name {
                                    needs_explicit_select = true;
                                }
                                target_sql_types.push(existing_col.sql_type.clone());
                            } else if !is_compactor_managed_type(existing_norm) {
                                // A6 / D4: Existing column has a type outside the six
                                // compactor-managed types (e.g. INTEGER, SMALLINT, TIMESTAMP,
                                // DATE, UUID, DECIMAL): never rewrite; let DuckDB cast or fail.
                                needs_explicit_select = true;
                                target_sql_types.push(existing_col.sql_type.clone());
                            } else {
                                let unified = unify_managed_duckdb_types(existing_norm, incoming_ty);
                                if unified != existing_norm {
                                    // B8 / E15: Before widening stored BIGINT -> DOUBLE, count rows
                                    // whose mathematical integer value actually changes in f64.
                                    if existing_norm == "BIGINT" && unified == "DOUBLE" {
                                        let q_col = quote_ident(&existing_col.original_name);
                                        let check_sql = format!(
                                            "SELECT COUNT(*) FROM {quoted_table} \
                                             WHERE {q_col} IS NOT NULL \
                                               AND ({q_col}::DOUBLE::HUGEINT != {q_col}::HUGEINT)"
                                        );
                                        let lossy: i64 =
                                            self.conn.query_row(&check_sql, [], |r| r.get(0))?;
                                        if lossy > 0 {
                                            report
                                                .lossy_widened_rows
                                                .push((existing_col.original_name.clone(), lossy as usize));
                                        }
                                    }
                                    let alter_sql = format!(
                                        "ALTER TABLE {quoted_table} ALTER COLUMN {} SET DATA TYPE {unified}",
                                        quote_ident(&existing_col.original_name)
                                    );
                                    self.conn.execute_batch(&alter_sql)?;
                                    report.altered_columns.push((
                                        existing_col.original_name.clone(),
                                        existing_norm.to_owned(),
                                        unified.to_owned(),
                                    ));
                                    table_cols.insert(
                                        key.clone(),
                                        TableColumn {
                                            original_name: existing_col.original_name.clone(),
                                            sql_type: unified.to_owned(),
                                        },
                                    );
                                } else if existing_norm == "DOUBLE" && *incoming_ty == "BIGINT" {
                                    // E3 / E15: Existing column is already DOUBLE and an incoming
                                    // batch brings BIGINT — scan incoming Int64Array for values
                                    // that actually lose precision when cast to DOUBLE!
                                    let orig_idx = typed_indices[col_pos];
                                    if let Some(int_arr) =
                                        batch.column(orig_idx).as_any().downcast_ref::<Int64Array>()
                                    {
                                        let mut lossy = 0usize;
                                        for row_i in 0..int_arr.len() {
                                            if !int_arr.is_null(row_i)
                                                && i64_loses_precision_as_f64(int_arr.value(row_i))
                                            {
                                                lossy += 1;
                                            }
                                        }
                                        if lossy > 0 {
                                            report
                                                .lossy_widened_rows
                                                .push((existing_col.original_name.clone(), lossy));
                                        }
                                    }
                                }
                                if unified != *incoming_ty || existing_col.original_name != *name {
                                    needs_explicit_select = true;
                                }
                                target_sql_types.push(unified.to_owned());
                            }
                        }
                    }
                }
            }

            // E1: Any all-NULL incoming column that ALREADY exists in the DuckDB table must be
            // projected explicitly as `CAST(NULL AS <existing_type>) AS "<col>"` so DuckDB writes
            // SQL NULL instead of substituting the column's DEFAULT value!
            let existing_null_projections: Vec<String> = {
                let table_cols = staged_schema.as_ref().unwrap();
                null_cols
                    .iter()
                    .filter_map(|(_, key)| {
                        table_cols.get(key).map(|c| {
                            format!(
                                "CAST(NULL AS {}) AS {}",
                                c.sql_type,
                                quote_ident(&c.original_name)
                            )
                        })
                    })
                    .collect()
            };
            if !existing_null_projections.is_empty() {
                needs_explicit_select = true;
            }

            // Build projected RecordBatch excluding DataType::Null columns (zero data copy: Arc clones).
            let projected_batch = if typed_indices.len() == batch.num_columns() {
                batch.clone()
            } else {
                let fields: Vec<_> = typed_indices
                    .iter()
                    .map(|&i| batch.schema().field(i).clone())
                    .collect();
                let cols: Vec<_> = typed_indices
                    .iter()
                    .map(|&i| batch.column(i).clone())
                    .collect();
                RecordBatch::try_new(Arc::new(Schema::new(fields)), cols)
                    .map_err(|e| SinkError::Sql(e.to_string()))?
            };

            let reg = ArrowBatchRegistration::new(projected_batch);
            let insert_sql = if !needs_explicit_select {
                format!("INSERT INTO {quoted_table} BY NAME SELECT * FROM arrow(?)")
            } else {
                let table_cols = staged_schema.as_ref().unwrap();
                let mut select_exprs: Vec<String> = typed_cols
                    .iter()
                    .zip(target_sql_types.iter())
                    .map(|((name, key, incoming_ty), target_ty)| {
                        let q_src = quote_ident(name);
                        let dest_name = table_cols
                            .get(key)
                            .map(|c| c.original_name.as_str())
                            .unwrap_or(name.as_str());
                        let q_dst = quote_ident(dest_name);
                        if normalize_duckdb_type(target_ty) == *incoming_ty {
                            if q_src == q_dst {
                                q_src
                            } else {
                                format!("{q_src} AS {q_dst}")
                            }
                        } else {
                            format!("CAST({q_src} AS {target_ty}) AS {q_dst}")
                        }
                    })
                    .collect();
                select_exprs.extend(existing_null_projections);
                format!(
                    "INSERT INTO {quoted_table} BY NAME SELECT {} FROM arrow(?)",
                    select_exprs.join(", ")
                )
            };

            self.conn.execute(&insert_sql, [&reg])?;
            self.conn.execute_batch("COMMIT")?;
            Ok(())
        })();

        match tx_result {
            Ok(()) => {
                if let Some(s) = staged_schema {
                    self.table_schemas.insert(table_key, s);
                }
                Ok(report)
            }
            Err(err) => {
                // E9: Only roll back if THIS call opened the transaction.
                if began_tx {
                    let _ = self.conn.execute_batch("ROLLBACK");
                }
                Err(err)
            }
        }
    }

    /// Alternative fast-path helper using `Appender::append_record_batch` for benchmarking
    /// comparison when the schema is already fixed and columns are in exact positional order.
    pub fn flush_batch_via_appender(
        &mut self,
        table_name: &str,
        batch: &RecordBatch,
    ) -> Result<usize, SinkError> {
        let num_rows = batch.num_rows();
        if num_rows == 0 {
            return Ok(0);
        }
        let table_key = table_name.to_ascii_lowercase();
        if !self.table_schemas.contains_key(&table_key) {
            if let Some(existing) = self.load_table_schema(table_name)? {
                self.table_schemas.insert(table_key.clone(), existing);
            } else {
                let quoted_table = quote_ident(table_name);
                let schema = batch.schema();
                let mut map = IndexMap::new();
                let mut col_defs = Vec::with_capacity(schema.fields().len());
                for f in schema.fields() {
                    let ty = arrow_type_to_duckdb_sql(f.data_type())?;
                    col_defs.push(format!("{} {ty}", quote_ident(f.name())));
                    map.insert(
                        f.name().to_ascii_lowercase(),
                        TableColumn {
                            original_name: f.name().clone(),
                            sql_type: ty.to_owned(),
                        },
                    );
                }
                let create_sql = format!(
                    "CREATE TABLE IF NOT EXISTS {quoted_table} ({})",
                    col_defs.join(", ")
                );
                self.conn.execute_batch(&create_sql)?;
                self.table_schemas.insert(table_key, map);
            }
        }
        let mut app = self.conn.appender(table_name)?;
        app.append_record_batch(batch.clone())?;
        app.flush()?;
        Ok(num_rows)
    }

    fn load_table_schema(
        &self,
        table_name: &str,
    ) -> Result<Option<IndexMap<String, TableColumn>>, SinkError> {
        let mut stmt = self.conn.prepare(
            "SELECT column_name, data_type FROM information_schema.columns \
             WHERE table_schema = 'main' AND lower(table_name) = lower(?) \
             ORDER BY ordinal_position",
        )?;
        let mut rows = stmt.query([table_name])?;
        let mut cols = IndexMap::new();
        while let Some(row) = rows.next()? {
            let name: String = row.get(0)?;
            let dt: String = row.get(1)?;
            cols.insert(
                name.to_ascii_lowercase(),
                TableColumn {
                    original_name: name,
                    sql_type: dt,
                },
            );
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
        DataType::Timestamp(TimeUnit::Microsecond, None) => Ok("TIMESTAMP"),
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
        "TIMESTAMP" | "DATETIME" => "TIMESTAMP",
        "VARCHAR" | "TEXT" | "STRING" => "VARCHAR",
        "BLOB" | "BYTEA" => "BLOB",
        _ => ty,
    }
}

/// Returns true for the six core types that `DuckDbSink` evolves automatically across flushes
/// (`BIGINT -> DOUBLE`, or incompatible -> `VARCHAR`).
/// Types outside this set (`INTEGER`, `SMALLINT`, `TIMESTAMP`, `DATE`, `UUID`, `DECIMAL`, etc.)
/// are preserved without `ALTER COLUMN`, regardless of whether the user or compactor created them
/// (see D3 and D4).
fn is_compactor_managed_type(norm: &str) -> bool {
    matches!(
        norm,
        "BOOLEAN" | "BIGINT" | "UBIGINT" | "DOUBLE" | "VARCHAR" | "BLOB"
    )
}

/// Type-unification lattice for cross-flush schema evolution on compactor-managed columns.
pub fn unify_managed_duckdb_types(existing: &str, incoming: &str) -> &'static str {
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
