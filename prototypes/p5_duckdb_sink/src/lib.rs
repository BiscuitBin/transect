#![forbid(unsafe_code)]

pub mod dead_letter;
pub mod synth;
pub mod writer;

use std::time::Duration;

use duckdb::arrow::record_batch::RecordBatch;

pub use dead_letter::{
    DeadLetterRecord, FailureStage, read_dead_letter_batches, write_dead_letter_batch,
};
pub use writer::{
    CheckpointPolicy, CheckpointWindow, CoalesceConfig, FlushWindow, WriterBackend, WriterConfig,
    WriterStats, attach_envelope_columns, db_and_wal_sizes, run_writer, spawn_writer,
};

/// An in-memory Arrow `RecordBatch` paired with upstream envelope metadata.
#[derive(Debug, Clone)]
pub struct EnvelopeBatch {
    pub producer_id: String,
    pub ingested_at_us: i64,
    pub batch: RecordBatch,
}

/// Compute nearest-rank percentile (e.g., `0.99` for p99) over a slice of durations.
pub fn percentile_duration(samples: &[Duration], p: f64) -> Duration {
    if samples.is_empty() {
        return Duration::ZERO;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let rank = ((sorted.len() as f64) * p).ceil() as usize;
    let idx = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[idx]
}
