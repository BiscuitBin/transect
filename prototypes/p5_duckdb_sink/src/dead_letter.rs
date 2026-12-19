use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};

use duckdb::arrow::{
    ipc::{reader::FileReader, writer::FileWriter},
    record_batch::RecordBatch,
};

/// Metadata about a single batch quarantined to a dead-letter Arrow IPC file.
#[derive(Debug, Clone)]
pub struct DeadLetterRecord {
    pub path: PathBuf,
    pub producer_id: String,
    pub ingested_at_us: i64,
    pub num_rows: usize,
    pub error: String,
}

/// Write a single offending `RecordBatch` to an Arrow IPC file (`.arrow`) on disk.
///
/// Uses the batch's exact schema verbatim so decoding the file reproduces the
/// exact offending `RecordBatch` (`decoded == original`).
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
