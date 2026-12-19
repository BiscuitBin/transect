//! Real channel-driven consumer loop with both row-count threshold and timeout flushing (B1).

use crate::compactor::TableCompactor;
use crate::duckdb_sink::{DuckDbSink, FlushReport};
use crate::wire::BorrowedFrame;
use bytes::Bytes;
use crossbeam_channel::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub struct ConsumerConfig {
    pub flush_threshold: usize,
    pub flush_timeout: Duration,
}

#[derive(Debug, Default, Clone)]
pub struct ConsumerStats {
    pub rows_ingested: usize,
    pub rows_rejected: usize,
    pub threshold_flushes: usize,
    pub timeout_flushes: usize,
    pub final_flushes: usize,
}

/// Runs a single-table consumer reading framed messages from `rx` until all senders drop.
///
/// Flushes whenever `compactor.row_count() >= config.flush_threshold` OR when
/// `config.flush_timeout` elapses while buffered rows exist (even with no further input).
/// Calls `on_flush(&FlushReport)` after each committed flush so callers/tests can observe
/// commits without polling DuckDB files.
pub fn run_single_table_consumer<F>(
    table_name: &str,
    rx: &Receiver<Bytes>,
    sink: &mut DuckDbSink,
    config: ConsumerConfig,
    mut on_flush: F,
) -> Result<ConsumerStats, String>
where
    F: FnMut(&FlushReport),
{
    let mut compactor = TableCompactor::new(table_name, config.flush_threshold);
    let mut stats = ConsumerStats::default();
    let mut batch_started: Option<Instant> = None;

    loop {
        let wait = match batch_started {
            Some(started) => config
                .flush_timeout
                .saturating_sub(started.elapsed()),
            None => config.flush_timeout,
        };

        match rx.recv_timeout(wait) {
            Ok(frame_buf) => {
                let frame = BorrowedFrame::parse(&frame_buf).map_err(|e| e.to_string())?;
                match compactor.push_frame(&frame) {
                    Ok(()) => {
                        if batch_started.is_none() {
                            batch_started = Some(Instant::now());
                        }
                        stats.rows_ingested += 1;
                    }
                    Err(_) => {
                        stats.rows_rejected += 1;
                        continue;
                    }
                }

                let hit_threshold = compactor.should_flush();
                let hit_timeout = batch_started
                    .map(|t| t.elapsed() >= config.flush_timeout)
                    .unwrap_or(false);
                if hit_threshold || hit_timeout {
                    if let Some(batch) = compactor.finish_batch().map_err(|e| e.to_string())? {
                        let report = sink
                            .flush_batch(table_name, &batch)
                            .map_err(|e| e.to_string())?;
                        if hit_threshold {
                            stats.threshold_flushes += 1;
                        } else {
                            stats.timeout_flushes += 1;
                        }
                        on_flush(&report);
                    }
                    batch_started = None;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if compactor.row_count() > 0 {
                    if let Some(batch) = compactor.finish_batch().map_err(|e| e.to_string())? {
                        let report = sink
                            .flush_batch(table_name, &batch)
                            .map_err(|e| e.to_string())?;
                        stats.timeout_flushes += 1;
                        on_flush(&report);
                    }
                    batch_started = None;
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                if compactor.row_count() > 0 {
                    if let Some(batch) = compactor.finish_batch().map_err(|e| e.to_string())? {
                        let report = sink
                            .flush_batch(table_name, &batch)
                            .map_err(|e| e.to_string())?;
                        stats.final_flushes += 1;
                        on_flush(&report);
                    }
                }
                break;
            }
        }
    }

    Ok(stats)
}
