//! Format 3: `PostcardPositional` — `postcard` + `serde` positional tuple with zero-copy
//! `&str` / `&[u8]` borrowing (`#[serde(borrow)]`). Prompt consumer decodes borrowed slices and
//! writes via `Appender::append_row`.
//! Also includes the matched-write-path diagnostic runner (`Postcard+ArrayBuilder`) that compacts
//! decoded borrowed fields into `ArrowRowCompactor` and flushes via `Appender::append_record_batch`.

use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use crossbeam_channel::{Receiver, RecvTimeoutError};
use duckdb::arrow::datatypes::Schema;
use duckdb::{params, Appender, Connection};
use serde::{Deserialize, Serialize};

use crate::formats::{
    recv_with_deadline, serde_bytes_wire, ArrowRowCompactor, ConsumeSummary, FlushReasons,
    InstrumentedConsumeStats,
};
use crate::workload::{
    fold_envelope_checksum, LogicalEvent, COMMIT_WINDOW_MS, COMMIT_WINDOW_ROWS,
};

#[derive(Serialize)]
struct PostcardEnvelopeSer<'a>(u32, u16, i64, &'a str);

#[derive(Serialize)]
struct PostcardRowSer<'a>(
    i64,
    i64,
    f64,
    Option<f64>,
    bool,
    i32,
    &'a str,
    &'a str,
    Option<&'a str>,
    #[serde(with = "serde_bytes_wire")] &'a [u8],
);

#[derive(Serialize)]
struct PostcardMessageSer<'a>(PostcardEnvelopeSer<'a>, PostcardRowSer<'a>);

#[derive(Deserialize)]
pub struct PostcardEnvelopeDe<'a>(pub u32, pub u16, pub i64, #[serde(borrow)] pub &'a str);

#[derive(Deserialize)]
pub struct PostcardRowDe<'a>(
    pub i64,
    pub i64,
    pub f64,
    pub Option<f64>,
    pub bool,
    pub i32,
    #[serde(borrow)] pub &'a str,
    #[serde(borrow)] pub &'a str,
    #[serde(borrow)] pub Option<&'a str>,
    #[serde(borrow, with = "serde_bytes_wire")] pub &'a [u8],
);

#[derive(Deserialize)]
pub struct PostcardMessageDe<'a>(
    #[serde(borrow)] pub PostcardEnvelopeDe<'a>,
    #[serde(borrow)] pub PostcardRowDe<'a>,
);

#[inline]
pub fn encode_event(event: &LogicalEvent) -> Bytes {
    let e = &event.envelope;
    let r = &event.row;
    let wire = PostcardMessageSer(
        PostcardEnvelopeSer(
            e.producer_id,
            e.schema_version,
            e.ingested_ts_us,
            e.table_name.as_str(),
        ),
        PostcardRowSer(
            r.event_id,
            r.user_id,
            r.latency_ms,
            r.score,
            r.is_error,
            r.status_code,
            r.service.as_str(),
            r.endpoint.as_str(),
            r.trace_id.as_deref(),
            r.payload_tag.as_slice(),
        ),
    );
    let vec = postcard::to_allocvec(&wire).expect("postcard::to_allocvec");
    Bytes::from(vec)
}

#[inline]
pub fn decode_event(bytes: &[u8]) -> PostcardMessageDe<'_> {
    postcard::from_bytes(bytes).expect("postcard::from_bytes")
}

#[inline]
fn fold_postcard_envelope(msg: &PostcardMessageDe<'_>, envelope_checksum: &mut u64) {
    let env = &msg.0;
    *envelope_checksum = fold_envelope_checksum(*envelope_checksum, env.0, env.1, env.2, env.3);
}

#[inline]
fn append_postcard_row_only(
    app: &mut Appender<'_>,
    msg: &PostcardMessageDe<'_>,
) -> duckdb::Result<()> {
    let r = &msg.1;
    app.append_row(params![
        r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9,
    ])
}

#[inline]
fn push_postcard_into_compactor(
    compactor: &mut ArrowRowCompactor,
    msg: &PostcardMessageDe<'_>,
) {
    let r = &msg.1;
    compactor.push_values(r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9);
}

/// Isolated consumer zero-copy borrowed decode benchmark (no DuckDB IO).
pub fn decode_and_coalesce_isolated(messages: &[Bytes]) -> u64 {
    let mut checksum = 0u64;

    for raw in messages {
        let decoded = decode_event(raw.as_ref());
        fold_postcard_envelope(&decoded, &mut checksum);

        let r = &decoded.1;
        black_box((r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9));
    }

    checksum
}

/// Isolated consumer decode + `ArrowRowCompactor` compaction benchmark for the matched-write-path
/// diagnostic (`Postcard+ArrayBuilder`, no DuckDB IO).
pub fn decode_and_compact_isolated(messages: &[Bytes], schema: &Arc<Schema>) -> u64 {
    let mut checksum = 0u64;
    let mut compactor = ArrowRowCompactor::with_capacity(COMMIT_WINDOW_ROWS);

    for raw in messages {
        let decoded = decode_event(raw.as_ref());
        fold_postcard_envelope(&decoded, &mut checksum);
        push_postcard_into_compactor(&mut compactor, &decoded);
        if compactor.len() >= COMMIT_WINDOW_ROWS {
            let batch = compactor.finish_batch(schema);
            black_box(batch);
            compactor = ArrowRowCompactor::with_capacity(COMMIT_WINDOW_ROWS);
        }
    }

    if !compactor.is_empty() {
        let batch = compactor.finish_batch(schema);
        black_box(batch);
    }

    checksum
}

/// Uninstrumented headline E2E consumer (`Appender::append_row`).
pub fn consume_to_duckdb(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
) -> duckdb::Result<ConsumeSummary> {
    consume_to_duckdb_with_window(rx, conn, COMMIT_WINDOW_ROWS, COMMIT_WINDOW_MS)
}

/// Uninstrumented `append_row` consumer with configurable coalesce window.
pub fn consume_to_duckdb_with_window(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
    max_window_rows: usize,
    window_ms: u64,
) -> duckdb::Result<ConsumeSummary> {
    let window_dur = Duration::from_millis(window_ms);
    let mut rows_committed = 0usize;
    let mut commits = 0usize;
    let mut flush_reasons = FlushReasons::default();
    let mut envelope_checksum = 0u64;

    loop {
        let first = match rx.recv() {
            Ok(msg) => msg,
            Err(_) => break,
        };
        let deadline = Instant::now() + window_dur;
        let mut disconnected = false;
        let mut hit_deadline = false;
        let mut window_rows = 0usize;

        let tx = conn.transaction()?;
        {
            let mut app = tx.appender("events")?;
            let decoded = decode_event(first.as_ref());
            fold_postcard_envelope(&decoded, &mut envelope_checksum);
            append_postcard_row_only(&mut app, &decoded)?;
            window_rows += 1;

            while window_rows < max_window_rows {
                match recv_with_deadline(rx, deadline, window_rows) {
                    Ok(msg) => {
                        let decoded = decode_event(msg.as_ref());
                        fold_postcard_envelope(&decoded, &mut envelope_checksum);
                        append_postcard_row_only(&mut app, &decoded)?;
                        window_rows += 1;
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        hit_deadline = true;
                        break;
                    }
                    Err(RecvTimeoutError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
            app.flush()?;
        }
        tx.commit()?;

        if window_rows >= max_window_rows {
            flush_reasons.row_cap += 1;
        } else if hit_deadline {
            flush_reasons.deadline += 1;
        } else {
            flush_reasons.disconnect += 1;
        }

        rows_committed += window_rows;
        commits += 1;

        if disconnected {
            break;
        }
    }

    debug_assert_eq!(flush_reasons.total(), commits);
    Ok(ConsumeSummary {
        rows_committed,
        commits,
        flush_reasons,
        envelope_checksum,
    })
}

/// Separate instrumented consumer run for `PostcardPositional` (`append_row` path).
pub fn consume_to_duckdb_instrumented(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
    run_start: Instant,
) -> duckdb::Result<InstrumentedConsumeStats> {
    let window_dur = Duration::from_millis(COMMIT_WINDOW_MS);
    let mut rows_committed = 0usize;
    let mut commits = 0usize;
    let mut flush_reasons = FlushReasons::default();
    let mut envelope_checksum = 0u64;
    let mut window_rows_vec = Vec::new();
    let mut decode_stage_ns = 0u128;
    let mut append_ns = 0u128;
    let mut commit_ns = 0u128;

    loop {
        let first = match rx.recv() {
            Ok(msg) => msg,
            Err(_) => break,
        };
        let deadline = Instant::now() + window_dur;
        let mut disconnected = false;
        let mut hit_deadline = false;
        let mut window_rows = 0usize;

        let t_open = Instant::now();
        let tx = conn.transaction()?;
        let mut app = tx.appender("events")?;
        append_ns += t_open.elapsed().as_nanos();

        let t_dec = Instant::now();
        let decoded = decode_event(first.as_ref());
        fold_postcard_envelope(&decoded, &mut envelope_checksum);
        decode_stage_ns += t_dec.elapsed().as_nanos();

        let t_app = Instant::now();
        append_postcard_row_only(&mut app, &decoded)?;
        append_ns += t_app.elapsed().as_nanos();
        window_rows += 1;

        while window_rows < COMMIT_WINDOW_ROWS {
            match recv_with_deadline(rx, deadline, window_rows) {
                Ok(msg) => {
                    let t_dec = Instant::now();
                    let decoded = decode_event(msg.as_ref());
                    fold_postcard_envelope(&decoded, &mut envelope_checksum);
                    decode_stage_ns += t_dec.elapsed().as_nanos();

                    let t_app = Instant::now();
                    append_postcard_row_only(&mut app, &decoded)?;
                    append_ns += t_app.elapsed().as_nanos();
                    window_rows += 1;
                }
                Err(RecvTimeoutError::Timeout) => {
                    hit_deadline = true;
                    break;
                }
                Err(RecvTimeoutError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }

        if window_rows >= COMMIT_WINDOW_ROWS {
            flush_reasons.row_cap += 1;
        } else if hit_deadline {
            flush_reasons.deadline += 1;
        } else {
            flush_reasons.disconnect += 1;
        }

        let t_flush = Instant::now();
        app.flush()?;
        drop(app);
        append_ns += t_flush.elapsed().as_nanos();
        window_rows_vec.push(window_rows);

        let t_com = Instant::now();
        tx.commit()?;
        commit_ns += t_com.elapsed().as_nanos();

        rows_committed += window_rows;
        commits += 1;

        if disconnected {
            break;
        }
    }

    Ok(InstrumentedConsumeStats {
        rows_committed,
        commits,
        flush_reasons,
        envelope_checksum,
        window_rows: window_rows_vec,
        decode_stage_ns,
        append_ns,
        commit_ns,
        total_wall_ns: run_start.elapsed().as_nanos(),
    })
}

/// Matched-write-path diagnostic (`Postcard+ArrayBuilder`, outside the prompt's 4 runners):
/// uninstrumented consumer pushing borrowed fields into `ArrowRowCompactor` and flushing via
/// `Appender::append_record_batch`.
pub fn consume_to_duckdb_compacted(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
    schema: &Arc<Schema>,
) -> duckdb::Result<ConsumeSummary> {
    consume_to_duckdb_compacted_with_window(rx, conn, schema, COMMIT_WINDOW_ROWS, COMMIT_WINDOW_MS)
}

pub fn consume_to_duckdb_compacted_with_window(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
    schema: &Arc<Schema>,
    max_window_rows: usize,
    window_ms: u64,
) -> duckdb::Result<ConsumeSummary> {
    let window_dur = Duration::from_millis(window_ms);
    let mut rows_committed = 0usize;
    let mut commits = 0usize;
    let mut flush_reasons = FlushReasons::default();
    let mut envelope_checksum = 0u64;

    loop {
        let first = match rx.recv() {
            Ok(msg) => msg,
            Err(_) => break,
        };
        let deadline = Instant::now() + window_dur;
        let mut disconnected = false;
        let mut hit_deadline = false;
        let mut compactor = ArrowRowCompactor::with_capacity(max_window_rows);

        let decoded = decode_event(first.as_ref());
        fold_postcard_envelope(&decoded, &mut envelope_checksum);
        push_postcard_into_compactor(&mut compactor, &decoded);

        while compactor.len() < max_window_rows {
            match recv_with_deadline(rx, deadline, compactor.len()) {
                Ok(msg) => {
                    let decoded = decode_event(msg.as_ref());
                    fold_postcard_envelope(&decoded, &mut envelope_checksum);
                    push_postcard_into_compactor(&mut compactor, &decoded);
                }
                Err(RecvTimeoutError::Timeout) => {
                    hit_deadline = true;
                    break;
                }
                Err(RecvTimeoutError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }

        if compactor.len() >= max_window_rows {
            flush_reasons.row_cap += 1;
        } else if hit_deadline {
            flush_reasons.deadline += 1;
        } else {
            flush_reasons.disconnect += 1;
        }

        let batch = compactor.finish_batch(schema);
        let n = batch.num_rows();

        let tx = conn.transaction()?;
        {
            let mut app = tx.appender("events")?;
            app.append_record_batch(batch)?;
            app.flush()?;
        }
        tx.commit()?;

        rows_committed += n;
        commits += 1;

        if disconnected {
            break;
        }
    }

    debug_assert_eq!(flush_reasons.total(), commits);
    Ok(ConsumeSummary {
        rows_committed,
        commits,
        flush_reasons,
        envelope_checksum,
    })
}

/// Separate instrumented consumer run for matched-write-path diagnostic `Postcard+ArrayBuilder`.
pub fn consume_to_duckdb_compacted_instrumented(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
    schema: &Arc<Schema>,
    run_start: Instant,
) -> duckdb::Result<InstrumentedConsumeStats> {
    let window_dur = Duration::from_millis(COMMIT_WINDOW_MS);
    let mut rows_committed = 0usize;
    let mut commits = 0usize;
    let mut flush_reasons = FlushReasons::default();
    let mut envelope_checksum = 0u64;
    let mut window_rows_vec = Vec::new();
    let mut decode_stage_ns = 0u128;
    let mut append_ns = 0u128;
    let mut commit_ns = 0u128;

    loop {
        let first = match rx.recv() {
            Ok(msg) => msg,
            Err(_) => break,
        };
        let deadline = Instant::now() + window_dur;
        let mut disconnected = false;
        let mut hit_deadline = false;

        let t0 = Instant::now();
        let mut compactor = ArrowRowCompactor::with_capacity(COMMIT_WINDOW_ROWS);
        let decoded = decode_event(first.as_ref());
        fold_postcard_envelope(&decoded, &mut envelope_checksum);
        push_postcard_into_compactor(&mut compactor, &decoded);
        decode_stage_ns += t0.elapsed().as_nanos();

        while compactor.len() < COMMIT_WINDOW_ROWS {
            match recv_with_deadline(rx, deadline, compactor.len()) {
                Ok(msg) => {
                    let t_dec = Instant::now();
                    let decoded = decode_event(msg.as_ref());
                    fold_postcard_envelope(&decoded, &mut envelope_checksum);
                    push_postcard_into_compactor(&mut compactor, &decoded);
                    decode_stage_ns += t_dec.elapsed().as_nanos();
                }
                Err(RecvTimeoutError::Timeout) => {
                    hit_deadline = true;
                    break;
                }
                Err(RecvTimeoutError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }

        if compactor.len() >= COMMIT_WINDOW_ROWS {
            flush_reasons.row_cap += 1;
        } else if hit_deadline {
            flush_reasons.deadline += 1;
        } else {
            flush_reasons.disconnect += 1;
        }

        let t_fin = Instant::now();
        let batch = compactor.finish_batch(schema);
        decode_stage_ns += t_fin.elapsed().as_nanos();

        let n = batch.num_rows();
        window_rows_vec.push(n);

        let t_app = Instant::now();
        let tx = conn.transaction()?;
        {
            let mut app = tx.appender("events")?;
            app.append_record_batch(batch)?;
            app.flush()?;
        }
        append_ns += t_app.elapsed().as_nanos();

        let t_com = Instant::now();
        tx.commit()?;
        commit_ns += t_com.elapsed().as_nanos();

        rows_committed += n;
        commits += 1;

        if disconnected {
            break;
        }
    }

    Ok(InstrumentedConsumeStats {
        rows_committed,
        commits,
        flush_reasons,
        envelope_checksum,
        window_rows: window_rows_vec,
        decode_stage_ns,
        append_ns,
        commit_ns,
        total_wall_ns: run_start.elapsed().as_nanos(),
    })
}
