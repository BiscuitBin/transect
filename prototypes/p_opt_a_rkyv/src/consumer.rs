//! Consumer DuckDB writer that drains `rkyv` `AlignedVec` buffers from a
//! `crossbeam_channel::Receiver`, handles additive schema evolution via
//! flush -> `ALTER TABLE ADD COLUMN` -> reopen `Appender`, and appends rows
//! directly via `duckdb::appender_params_from_iter`.

use crate::schema::{SchemaError, SchemaPlan, SchemaRegistry};
use crate::wire::{ArchivedWireMessage, ArchivedWireValue, access_trusted, access_validated};
use crossbeam_channel::Receiver;
use duckdb::{Appender, Connection, appender_params_from_iter};
use rkyv::rancor::Error as RkyvError;
use rkyv::util::AlignedVec;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

/// Validation mode used by the consumer when reading archived wire buffers.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AccessMode {
    /// Run `bytecheck` via `rkyv::access` on every received buffer.
    Validated,
    /// Skip validation via `unsafe { rkyv::access_unchecked }` (trusted SHM).
    TrustedUnchecked,
}

/// Counters recorded during a consumer drain run (fixed-size; zero heap
/// allocations on the hot path).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ConsumerStats {
    pub rows_appended: usize,
    /// Number of evolution episodes where the `Appender` was flushed, dropped,
    /// altered, and reopened.
    pub alter_episodes: usize,
    /// Total number of `ALTER TABLE ... ADD COLUMN` SQL statements executed.
    pub alter_statements: usize,
    pub v1_rows_before_alter: usize,
    pub v1_rows_after_alter: usize,
    pub v2_rows_appended: usize,
    pub v3_rows_appended: usize,
    /// `row_id` (first `Int64` value) of the first `schema_id = 1` row appended
    /// after the first `ALTER TABLE` episode, if any.
    pub first_v1_row_id_after_alter: Option<i64>,
}

/// Errors returned by the DuckDB consumer.
#[derive(Debug)]
pub enum ConsumerError {
    Rkyv(RkyvError),
    Schema(SchemaError),
    DuckDb(duckdb::Error),
}

impl fmt::Display for ConsumerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rkyv(e) => write!(f, "rkyv access error: {e}"),
            Self::Schema(e) => write!(f, "schema error: {e}"),
            Self::DuckDb(e) => write!(f, "duckdb error: {e}"),
        }
    }
}

impl std::error::Error for ConsumerError {}

impl From<RkyvError> for ConsumerError {
    fn from(err: RkyvError) -> Self {
        Self::Rkyv(err)
    }
}

impl From<SchemaError> for ConsumerError {
    fn from(err: SchemaError) -> Self {
        Self::Schema(err)
    }
}

impl From<duckdb::Error> for ConsumerError {
    fn from(err: duckdb::Error) -> Self {
        Self::DuckDb(err)
    }
}

/// Append one already-accessed [`ArchivedWireMessage`] directly into `appender`
/// using an active [`SchemaPlan`] and `duckdb::appender_params_from_iter`.
#[inline]
pub fn append_archived_row(
    appender: &mut Appender<'_>,
    plan: &SchemaPlan,
    msg: &ArchivedWireMessage,
) -> Result<(), ConsumerError> {
    let iter = plan.row_iter(msg.values.as_slice())?;
    appender.append_row(appender_params_from_iter(iter))?;
    Ok(())
}

/// Consumer managing a DuckDB connection, target table, and [`SchemaRegistry`].
pub struct DuckDbConsumer {
    conn: Connection,
    table_name: String,
    registry: SchemaRegistry,
}

impl DuckDbConsumer {
    /// Create the target table using `registry`'s initial schema and return a
    /// ready consumer.
    pub fn create(
        conn: Connection,
        table_name: impl Into<String>,
        registry: SchemaRegistry,
    ) -> Result<Self, ConsumerError> {
        let table_name = table_name.into();
        let ddl = registry.create_table_sql(&table_name);
        conn.execute_batch(&ddl)?;
        Ok(Self {
            conn,
            table_name,
            registry,
        })
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    pub fn registry(&self) -> &SchemaRegistry {
        &self.registry
    }

    pub fn table_name(&self) -> &str {
        &self.table_name
    }

    /// Drain all aligned buffers from `rx` until all senders disconnect, using
    /// validated `rkyv::access`.
    pub fn drain_validated(
        &mut self,
        rx: &Receiver<AlignedVec>,
        on_alter_flag: Option<&AtomicBool>,
    ) -> Result<ConsumerStats, ConsumerError> {
        // SAFETY: `AccessMode::Validated` never invokes `access_unchecked`.
        unsafe { self.drain_with_mode(rx, AccessMode::Validated, on_alter_flag) }
    }

    /// Drain all aligned buffers using the chosen [`AccessMode`].
    ///
    /// # Safety
    ///
    /// If `mode == AccessMode::TrustedUnchecked`, every buffer received from
    /// `rx` must be properly aligned for [`ArchivedWireMessage`] and contain a
    /// valid, unmodified `rkyv` archive of [`crate::wire::WireMessage`].
    pub unsafe fn drain_with_mode(
        &mut self,
        rx: &Receiver<AlignedVec>,
        mode: AccessMode,
        on_alter_flag: Option<&AtomicBool>,
    ) -> Result<ConsumerStats, ConsumerError> {
        let mut stats = ConsumerStats::default();
        let mut appender = self.conn.appender(&self.table_name)?;

        while let Ok(buf) = rx.recv() {
            let msg: &ArchivedWireMessage = match mode {
                AccessMode::Validated => access_validated(&buf)?,
                AccessMode::TrustedUnchecked => {
                    // SAFETY: Upheld by caller precondition for TrustedUnchecked.
                    unsafe { access_trusted(&buf) }
                }
            };

            let schema_id = msg.schema_id.to_native();

            let added_stmts = if self.registry.plan_for(schema_id).is_none() {
                let (reopened, stmts) = evolve_table(
                    &self.conn,
                    &self.table_name,
                    &mut self.registry,
                    appender,
                    schema_id,
                )?;
                appender = reopened;
                stmts
            } else {
                0
            };

            if added_stmts > 0 {
                stats.alter_episodes += 1;
                stats.alter_statements += added_stmts;
            }
            if let (true, Some(flag)) = (added_stmts > 0, on_alter_flag) {
                flag.store(true, Ordering::Release);
            }

            let plan = self
                .registry
                .plan_for(schema_id)
                .ok_or(SchemaError::UnknownSchema(schema_id))?;

            append_archived_row(&mut appender, plan, msg)?;
            stats.rows_appended += 1;
            record_schema_stats(&mut stats, schema_id, msg);
        }

        appender.flush()?;
        Ok(stats)
    }
}

fn record_schema_stats(stats: &mut ConsumerStats, schema_id: u32, msg: &ArchivedWireMessage) {
    match (schema_id, stats.alter_episodes) {
        (1, 0) => stats.v1_rows_before_alter += 1,
        (1, _) => {
            stats.v1_rows_after_alter += 1;
            if stats.first_v1_row_id_after_alter.is_none()
                && let Some(ArchivedWireValue::Int64(id)) = msg.values.as_slice().first()
            {
                stats.first_v1_row_id_after_alter = Some(id.to_native());
            }
        }
        (2, _) => stats.v2_rows_appended += 1,
        (3, _) => stats.v3_rows_appended += 1,
        _ => {}
    }
}

/// Flush the active `Appender`, apply additive `ALTER TABLE ADD COLUMN` DDL
/// inside an explicit transaction (rolling back all statements if any column
/// fails), commit the schema plan to `registry` ONLY after `COMMIT` succeeds,
/// and reopen the `Appender`.
fn evolve_table<'conn>(
    conn: &'conn Connection,
    table_name: &str,
    registry: &mut SchemaRegistry,
    mut appender: Appender<'conn>,
    schema_id: u32,
) -> Result<(Appender<'conn>, usize), ConsumerError> {
    let pending = registry.plan_activation(schema_id)?;
    let stmt_count = pending.added_columns().len();

    if stmt_count == 0 {
        registry.commit_activation(pending);
        return Ok((appender, 0));
    }

    appender.flush()?;
    drop(appender);

    conn.execute_batch("BEGIN TRANSACTION")?;
    for col in pending.added_columns() {
        let alter_sql = format!(
            "ALTER TABLE {} ADD COLUMN {} {}",
            table_name, col.name, col.sql_type
        );
        if let Err(err) = conn.execute_batch(&alter_sql) {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(err.into());
        }
    }
    conn.execute_batch("COMMIT")?;

    registry.commit_activation(pending);
    let reopened = conn.appender(table_name)?;
    Ok((reopened, stmt_count))
}
