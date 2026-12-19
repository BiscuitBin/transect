use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crossbeam_channel::{Receiver, RecvTimeoutError};
use duckdb::{
    Connection,
    arrow::{
        array::{ArrayRef, Int64Array, StringArray},
        datatypes::{DataType, Field, Schema},
        record_batch::RecordBatch,
    },
    vtab::arrow::{ArrowBatchRegistration, ArrowVTab},
};

use crate::{
    EnvelopeBatch,
    dead_letter::{DeadLetterRecord, FailureStage, write_dead_letter_batch},
};

/// Selectable DuckDB ingestion backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriterBackend {
    /// Backend A: positional `Appender::append_record_batch` with explicit `appender.flush()`
    /// before `tx.commit()`. Appends `producer_id` and `ingested_at_us` as trailing columns
    /// matching the table's positional layout.
    PositionalAppender,
    /// Backend B: DuckDB `ArrowVTab` (`arrow(?)`) with `INSERT INTO <table> BY NAME
    /// SELECT *, ? AS producer_id, ? AS ingested_at_us FROM arrow(?)`, supporting
    /// shuffled column orders and SQL-injected envelope metadata.
    ArrowSqlByName,
}

/// Coalescing thresholds for grouping incoming `EnvelopeBatch`es into a single transaction.
#[derive(Debug, Clone, Copy)]
pub struct CoalesceConfig {
    /// Flush once buffered rows reach or exceed this threshold.
    pub max_rows: usize,
    /// Flush once this much time has elapsed since the first batch in the window arrived.
    pub max_wait: Duration,
}

impl Default for CoalesceConfig {
    fn default() -> Self {
        Self {
            max_rows: 122_880,
            max_wait: Duration::from_millis(250),
        }
    }
}

impl CoalesceConfig {
    /// Commit every single incoming `EnvelopeBatch` in its own transaction.
    pub fn uncoalesced() -> Self {
        Self {
            max_rows: 1,
            max_wait: Duration::ZERO,
        }
    }
}

/// Optional explicit `FORCE CHECKPOINT;` trigger policy for the writer thread.
#[derive(Debug, Clone)]
pub struct CheckpointPolicy {
    /// Run `FORCE CHECKPOINT;` after every `every_n_flushes` committed flushes.
    pub every_n_flushes: usize,
    /// Optional cap on total forced checkpoints (useful when testing overlap with one pause).
    pub max_checkpoints: Option<usize>,
    /// Optional atomic counter incremented each time a forced checkpoint completes.
    pub completed_counter: Option<Arc<AtomicUsize>>,
}

/// Configuration for the dedicated DuckDB writer thread.
#[derive(Debug, Clone)]
pub struct WriterConfig {
    pub db_path: PathBuf,
    pub table_name: String,
    pub ddl: String,
    pub backend: WriterBackend,
    pub coalesce: CoalesceConfig,
    pub dead_letter_dir: PathBuf,
    pub checkpoint_policy: Option<CheckpointPolicy>,
    /// Optional DuckDB `checkpoint_threshold` override (e.g., `"1GB"` to prevent
    /// automatic checkpoints before an explicit `FORCE CHECKPOINT;` in tests).
    pub checkpoint_threshold: Option<String>,
    /// Optional DuckDB `fsync_mode` override (`"STANDARD"`, `"FULL"`, or `"NONE"`),
    /// applied via `SET fsync_mode` before the DDL.
    pub fsync_mode: Option<String>,
}

/// Wall-clock interval of an explicit `FORCE CHECKPOINT;` executed on the writer thread.
#[derive(Debug, Clone, Copy)]
pub struct CheckpointWindow {
    pub started_at: Instant,
    pub finished_at: Instant,
}

impl CheckpointWindow {
    pub fn duration(&self) -> Duration {
        self.finished_at.saturating_duration_since(self.started_at)
    }
}

/// Wall-clock interval of a flush executed on the writer thread.
#[derive(Debug, Clone, Copy)]
pub struct FlushWindow {
    pub started_at: Instant,
    pub finished_at: Instant,
}

impl FlushWindow {
    pub fn duration(&self) -> Duration {
        self.finished_at.saturating_duration_since(self.started_at)
    }
}

/// Telemetry returned when the DuckDB writer thread exits cleanly.
#[derive(Debug, Clone)]
pub struct WriterStats {
    pub batches_received: usize,
    pub rows_received: usize,
    pub batches_committed: usize,
    pub rows_committed: usize,
    pub flushes: usize,
    pub flush_durations: Vec<Duration>,
    pub flush_windows: Vec<FlushWindow>,
    pub checkpoints: Vec<CheckpointWindow>,
    pub dead_letters: Vec<DeadLetterRecord>,
    pub fallback_replays: usize,
    /// Which DuckDB call raised the error on each failed coalesced transaction before rollback.
    pub coalesced_failure_stages: Vec<FailureStage>,
    /// Live `.duckdb` file size captured while the connection is still open (before close checkpoint).
    pub live_db_bytes: u64,
    /// Live `.duckdb.wal` file size captured while the connection is still open.
    pub live_wal_bytes: u64,
    /// Final `.duckdb` file size after closing the connection.
    pub final_db_bytes: u64,
    /// Final `.duckdb.wal` file size after closing the connection (usually 0 / absent).
    pub final_wal_bytes: u64,
    /// Total elapsed time from writer loop start until final commit + close.
    pub total_elapsed: Duration,
}

/// Spawn the dedicated DuckDB writer thread reading `EnvelopeBatch`es from `rx`.
pub fn spawn_writer(
    config: WriterConfig,
    rx: Receiver<EnvelopeBatch>,
) -> JoinHandle<Result<WriterStats, String>> {
    thread::Builder::new()
        .name("duckdb-writer".to_string())
        .spawn(move || run_writer(config, rx))
        .expect("spawn duckdb-writer thread")
}

/// Run the DuckDB writer loop on the current thread until `rx` disconnects and drains.
pub fn run_writer(
    config: WriterConfig,
    rx: Receiver<EnvelopeBatch>,
) -> Result<WriterStats, String> {
    let mut conn = Connection::open(&config.db_path)
        .map_err(|err| format!("open duckdb at {}: {err}", config.db_path.display()))?;

    if let Some(threshold) = &config.checkpoint_threshold {
        conn.execute_batch(&format!("SET checkpoint_threshold = '{threshold}';"))
            .map_err(|err| format!("set checkpoint_threshold: {err}"))?;
    }

    if let Some(mode) = &config.fsync_mode {
        conn.execute_batch(&format!("SET fsync_mode = '{mode}';"))
            .map_err(|err| format!("set fsync_mode: {err}"))?;
    }

    if config.backend == WriterBackend::ArrowSqlByName {
        conn.register_table_function::<ArrowVTab>("arrow")
            .map_err(|err| format!("register ArrowVTab: {err}"))?;
    }

    conn.execute_batch(&config.ddl)
        .map_err(|err| format!("execute ddl: {err}"))?;

    let mut stats = WriterStats {
        batches_received: 0,
        rows_received: 0,
        batches_committed: 0,
        rows_committed: 0,
        flushes: 0,
        flush_durations: Vec::new(),
        flush_windows: Vec::new(),
        checkpoints: Vec::new(),
        dead_letters: Vec::new(),
        fallback_replays: 0,
        coalesced_failure_stages: Vec::new(),
        live_db_bytes: 0,
        live_wal_bytes: 0,
        final_db_bytes: 0,
        final_wal_bytes: 0,
        total_elapsed: Duration::ZERO,
    };

    let run_start = Instant::now();
    let mut buffer: Vec<EnvelopeBatch> = Vec::new();
    let mut disconnected = false;

    loop {
        let first = match rx.recv() {
            Ok(batch) => batch,
            Err(_) => break,
        };

        let mut buffered_rows = first.batch.num_rows();
        stats.batches_received += 1;
        stats.rows_received += buffered_rows;
        buffer.clear();
        buffer.push(first);

        if buffered_rows < config.coalesce.max_rows && !config.coalesce.max_wait.is_zero() {
            let deadline = Instant::now() + config.coalesce.max_wait;
            while buffered_rows < config.coalesce.max_rows {
                if Instant::now() >= deadline {
                    break;
                }
                match rx.recv_deadline(deadline) {
                    Ok(batch) => {
                        let n = batch.batch.num_rows();
                        buffered_rows += n;
                        stats.batches_received += 1;
                        stats.rows_received += n;
                        buffer.push(batch);
                    }
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }

        let flush_start = Instant::now();
        flush_buffer(&mut conn, &config, &buffer, &mut stats)?;
        let flush_end = Instant::now();
        stats
            .flush_durations
            .push(flush_end.saturating_duration_since(flush_start));
        stats.flush_windows.push(FlushWindow {
            started_at: flush_start,
            finished_at: flush_end,
        });
        stats.flushes += 1;

        if let Some(policy) = &config.checkpoint_policy {
            let under_cap = policy
                .max_checkpoints
                .is_none_or(|cap| stats.checkpoints.len() < cap);
            if policy.every_n_flushes > 0
                && stats.flushes % policy.every_n_flushes == 0
                && under_cap
            {
                let started_at = Instant::now();
                conn.execute_batch("FORCE CHECKPOINT;")
                    .map_err(|err| format!("FORCE CHECKPOINT failed: {err}"))?;
                let finished_at = Instant::now();
                stats.checkpoints.push(CheckpointWindow {
                    started_at,
                    finished_at,
                });
                if let Some(counter) = &policy.completed_counter {
                    counter.fetch_add(1, Ordering::Release);
                }
            }
        }

        if disconnected {
            break;
        }
    }

    let (live_db_bytes, live_wal_bytes) = db_and_wal_sizes(&config.db_path);
    stats.live_db_bytes = live_db_bytes;
    stats.live_wal_bytes = live_wal_bytes;

    drop(conn);

    let (final_db_bytes, final_wal_bytes) = db_and_wal_sizes(&config.db_path);
    stats.final_db_bytes = final_db_bytes;
    stats.final_wal_bytes = final_wal_bytes;
    stats.total_elapsed = run_start.elapsed();

    Ok(stats)
}

fn flush_buffer(
    conn: &mut Connection,
    config: &WriterConfig,
    buffer: &[EnvelopeBatch],
    stats: &mut WriterStats,
) -> Result<(), String> {
    match write_batches_in_tx(conn, &config.table_name, config.backend, buffer) {
        Ok(()) => {
            stats.batches_committed += buffer.len();
            stats.rows_committed += buffer.iter().map(|b| b.batch.num_rows()).sum::<usize>();
            Ok(())
        }
        Err((coalesced_stage, _coalesced_err)) => {
            // Coalesced transaction failed and was rolled back. Replay every buffered
            // batch individually to isolate offending batch(es) into dead-letter IPC files
            // while committing all valid sibling batches. Note: any error from DuckDB
            // (not only constraint violations) triggers rollback and dead-lettering.
            stats.fallback_replays += 1;
            stats.coalesced_failure_stages.push(coalesced_stage);
            for env in buffer {
                match write_batches_in_tx(
                    conn,
                    &config.table_name,
                    config.backend,
                    std::slice::from_ref(env),
                ) {
                    Ok(()) => {
                        stats.batches_committed += 1;
                        stats.rows_committed += env.batch.num_rows();
                    }
                    Err((single_stage, single_err)) => {
                        let seq = stats.dead_letters.len() + 1;
                        let path =
                            write_dead_letter_batch(&config.dead_letter_dir, seq, &env.batch)
                                .map_err(|io_err| {
                                    format!("write dead-letter ipc failed: {io_err}")
                                })?;
                        stats.dead_letters.push(DeadLetterRecord {
                            path,
                            producer_id: env.producer_id.clone(),
                            ingested_at_us: env.ingested_at_us,
                            num_rows: env.batch.num_rows(),
                            failure_stage: single_stage,
                            error: single_err.to_string(),
                        });
                    }
                }
            }
            Ok(())
        }
    }
}

fn write_batches_in_tx(
    conn: &mut Connection,
    table: &str,
    backend: WriterBackend,
    batches: &[EnvelopeBatch],
) -> Result<(), (FailureStage, duckdb::Error)> {
    let tx = conn.transaction().map_err(|e| (FailureStage::Setup, e))?;
    let write_res: Result<(), (FailureStage, duckdb::Error)> = match backend {
        WriterBackend::PositionalAppender => {
            match tx.appender(table) {
                Ok(mut appender) => {
                    let mut res = Ok(());
                    for env in batches {
                        match attach_envelope_columns(env) {
                            Ok(full_batch) => {
                                if let Err(err) = appender.append_record_batch(full_batch) {
                                    res = Err((FailureStage::AppendRecordBatch, err));
                                    break;
                                }
                            }
                            Err(err) => {
                                res = Err((FailureStage::Setup, err));
                                break;
                            }
                        }
                    }
                    if res.is_ok() {
                        if let Err(err) = appender.flush() {
                            res = Err((FailureStage::Flush, err));
                        }
                    }
                    // Drop `appender` explicitly before committing or rolling back `tx`.
                    drop(appender);
                    res
                }
                Err(err) => Err((FailureStage::Setup, err)),
            }
        }
        WriterBackend::ArrowSqlByName => {
            let sql = format!(
                "INSERT INTO {table} BY NAME SELECT *, ? AS producer_id, ? AS ingested_at_us FROM arrow(?)"
            );
            match tx.prepare(&sql) {
                Ok(mut stmt) => {
                    let mut res = Ok(());
                    for env in batches {
                        let reg = ArrowBatchRegistration::new(env.batch.clone());
                        if let Err(err) = stmt.execute(duckdb::params![
                            env.producer_id.as_str(),
                            env.ingested_at_us,
                            &reg
                        ]) {
                            res = Err((FailureStage::Execute, err));
                            break;
                        }
                    }
                    drop(stmt);
                    res
                }
                Err(err) => Err((FailureStage::Setup, err)),
            }
        }
    };

    match write_res {
        Ok(()) => tx.commit().map_err(|e| (FailureStage::Commit, e)),
        Err(stage_err) => {
            // Explicitly roll back so the connection leaves any aborted transaction state
            // before subsequent individual replay transactions begin.
            let _ = tx.rollback();
            Err(stage_err)
        }
    }
}

/// Append constant `producer_id` and `ingested_at_us` columns to a payload `RecordBatch`
/// for `PositionalAppender`, which binds columns strictly by position.
pub fn attach_envelope_columns(env: &EnvelopeBatch) -> Result<RecordBatch, duckdb::Error> {
    let n = env.batch.num_rows();
    let base_schema = env.batch.schema();

    let mut fields: Vec<Field> = base_schema
        .fields()
        .iter()
        .map(|f| f.as_ref().clone())
        .collect();
    fields.push(Field::new("producer_id", DataType::Utf8, false));
    fields.push(Field::new("ingested_at_us", DataType::Int64, false));

    let mut columns: Vec<ArrayRef> = env.batch.columns().to_vec();
    let producer_col = StringArray::from(vec![env.producer_id.as_str(); n]);
    let ingested_col = Int64Array::from(vec![env.ingested_at_us; n]);
    columns.push(Arc::new(producer_col) as ArrayRef);
    columns.push(Arc::new(ingested_col) as ArrayRef);

    RecordBatch::try_new(Arc::new(Schema::new(fields)), columns)
        .map_err(|err| duckdb::Error::ToSqlConversionFailure(Box::new(err)))
}

/// Return `(db_bytes, wal_bytes)` for an on-disk DuckDB file and its sibling `.wal` file.
pub fn db_and_wal_sizes(db_path: &Path) -> (u64, u64) {
    let db_bytes = fs::metadata(db_path).map(|m| m.len()).unwrap_or(0);
    let mut wal_os = db_path.as_os_str().to_os_string();
    wal_os.push(".wal");
    let wal_path = PathBuf::from(wal_os);
    let wal_bytes = fs::metadata(wal_path).map(|m| m.len()).unwrap_or(0);
    (db_bytes, wal_bytes)
}
