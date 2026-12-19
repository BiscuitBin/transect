//! Real channel-driven consumer loop with both row-count threshold and timeout flushing (B1).
//!
//! Round-2 updates:
//! - Malformed frames (`BorrowedFrame::parse` failure) are counted as rejected rows rather than
//!   aborting the consumer and discarding previously buffered rows (E2).
//! - Rejected rows/frames no longer `continue` past the timeout check, so continuous bad traffic
//!   cannot postpone flushing already-buffered valid rows past `flush_timeout` (E11).
//! - Note (D5): a DuckDB flush error (e.g. a batch containing 1 row that overflows a user-declared
//!   `SMALLINT` column) still stops the consumer and drops that batch; a production consumer would
//!   need a bisect / dead-letter path or pre-flush validation against table constraints.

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
/// `config.flush_timeout` elapses while buffered rows exist (even with no further input
/// or under a continuous stream of rejected frames, E11).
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
            Some(started) => config.flush_timeout.saturating_sub(started.elapsed()),
            None => config.flush_timeout,
        };

        match rx.recv_timeout(wait) {
            Ok(frame_buf) => {
                // E2: Malformed frame headers are rejected per-row rather than dropping buffered rows.
                match BorrowedFrame::parse(&frame_buf) {
                    Ok(frame) => match compactor.push_frame(&frame) {
                        Ok(()) => {
                            if batch_started.is_none() {
                                batch_started = Some(Instant::now());
                            }
                            stats.rows_ingested += 1;
                        }
                        Err(_) => {
                            stats.rows_rejected += 1;
                        }
                    },
                    Err(_) => {
                        stats.rows_rejected += 1;
                    }
                }

                // E11: Always check threshold and timeout even after a rejected row/frame.
                if compactor.row_count() > 0 {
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
