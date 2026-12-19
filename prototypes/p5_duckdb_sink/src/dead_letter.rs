use std::{
    fmt,
    fs::{self, File},
    path::{Path, PathBuf},
};

use duckdb::arrow::{
    ipc::{reader::FileReader, writer::FileWriter},
    record_batch::RecordBatch,
};

/// Which DuckDB write call raised the error that triggered rollback / dead-lettering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureStage {
    /// Failed before writing rows (opening transaction, creating appender, preparing statement,
    /// or attaching envelope columns).
    Setup,
    /// `Appender::append_record_batch` failed (e.g., DuckDB internal appender auto-flush
    /// triggered a constraint check during append, or Arrow-to-DuckDB conversion failed).
    AppendRecordBatch,
    /// Explicit `Appender::flush()` failed before `tx.commit()`.
    Flush,
    /// `Statement::execute` failed in `ArrowSqlByName` (`INSERT INTO ... BY NAME ... FROM arrow(?)`).
    Execute,
    /// `Transaction::commit()` failed.
    Commit,
}

impl fmt::Display for FailureStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Setup => "setup",
            Self::AppendRecordBatch => "append_record_batch",
            Self::Flush => "flush",
            Self::Execute => "execute",
            Self::Commit => "commit",
        };
        f.write_str(name)
    }
}

/// Metadata about a single batch quarantined to a dead-letter Arrow IPC file.
///
/// Note: The `.arrow` IPC file on disk stores `env.batch` verbatim (without `producer_id`
/// or `ingested_at_us`), while envelope metadata, error text, and `failure_stage` are
/// recorded in this in-memory record.
#[derive(Debug, Clone)]
pub struct DeadLetterRecord {
    pub path: PathBuf,
    pub producer_id: String,
    pub ingested_at_us: i64,
    pub num_rows: usize,
    pub failure_stage: FailureStage,
    pub error: String,
}

/// Write a single offending `RecordBatch` to an Arrow IPC file (`.arrow`) on disk.
///
/// Uses the batch's exact schema verbatim so decoding the file reproduces the
/// exact offending `RecordBatch` (`decoded == original`). Envelope fields (`producer_id`,
/// `ingested_at_us`) are intentionally omitted from the IPC payload.
pub fn write_dead_letter_batch(
    dir: &Path,
    seq: usize,
    batch: &RecordBatch,
) -> std::io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("dead_letter_{seq:06}.arrow"));
    let file = File::create(&path)?;
    let mut writer = FileWriter::try_new(file, batch.schema().as_ref())
        .map_err(|err| std::io::Error::other(format!("arrow ipc writer init failed: {err}")))?;
    writer
        .write(batch)
        .map_err(|err| std::io::Error::other(format!("arrow ipc write failed: {err}")))?;
    writer
        .finish()
        .map_err(|err| std::io::Error::other(format!("arrow ipc finish failed: {err}")))?;
    Ok(path)
}

/// Read all `RecordBatch`es back from a dead-letter `.arrow` IPC file.
pub fn read_dead_letter_batches(path: &Path) -> std::io::Result<Vec<RecordBatch>> {
    let file = File::open(path)?;
    let reader = FileReader::try_new(file, None)
        .map_err(|err| std::io::Error::other(format!("arrow ipc reader init failed: {err}")))?;
    let mut batches = Vec::new();
    for item in reader {
        let batch =
            item.map_err(|err| std::io::Error::other(format!("arrow ipc read failed: {err}")))?;
        batches.push(batch);
    }
    Ok(batches)
}
