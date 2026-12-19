//! Format 3: `PostcardPositional` — `postcard` + `serde` positional tuple with zero-copy
//! `&str` / `&[u8]` borrowing (`#[serde(borrow)]`). Consumer decodes borrowed slices and writes
//! via `Appender::append_row`.

use std::hint::black_box;
use std::time::{Duration, Instant};

use bytes::Bytes;
use crossbeam_channel::{Receiver, RecvTimeoutError};
use duckdb::{params, Appender, Connection};
use serde::{Deserialize, Serialize};

use crate::formats::{
    recv_with_deadline, serde_bytes_wire, ConsumeSummary, InstrumentedConsumeStats,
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

/// Uninstrumented headline E2E consumer: decodes borrowed positional tuples and writes via
/// `Appender::append_row`, committing every `COMMIT_WINDOW_ROWS` rows or `COMMIT_WINDOW_MS` ms.
pub fn consume_to_duckdb(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
) -> duckdb::Result<ConsumeSummary> {
    let window_dur = Duration::from_millis(COMMIT_WINDOW_MS);
    let mut rows_committed = 0usize;
    let mut commits = 0usize;
    let mut envelope_checksum = 0u64;

    loop {
        let first = match rx.recv() {
            Ok(msg) => msg,
            Err(_) => break,
        };
        let deadline = Instant::now() + window_dur;
        let mut disconnected = false;
        let mut window_rows = 0usize;

        let tx = conn.transaction()?;
        {
            let mut app = tx.appender("events")?;
            let decoded = decode_event(first.as_ref());
            fold_postcard_envelope(&decoded, &mut envelope_checksum);
            append_postcard_row_only(&mut app, &decoded)?;
            window_rows += 1;

            while window_rows < COMMIT_WINDOW_ROWS {
                match recv_with_deadline(rx, deadline, window_rows) {
                    Ok(msg) => {
                        let decoded = decode_event(msg.as_ref());
                        fold_postcard_envelope(&decoded, &mut envelope_checksum);
                        append_postcard_row_only(&mut app, &decoded)?;
                        window_rows += 1;
                    }
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
            app.flush()?;
        }
        tx.commit()?;

        rows_committed += window_rows;
        commits += 1;

        if disconnected {
            break;
        }
    }

    Ok(ConsumeSummary {
        rows_committed,
        commits,
        envelope_checksum,
    })
}

/// Separate instrumented consumer run reporting per-phase decode (`postcard::from_bytes`),
/// append (`Appender::append_row` + `flush`), and commit (`tx.commit`) times.
pub fn consume_to_duckdb_instrumented(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
) -> duckdb::Result<InstrumentedConsumeStats> {
    let total_start = Instant::now();
    let window_dur = Duration::from_millis(COMMIT_WINDOW_MS);
    let mut rows_committed = 0usize;
    let mut commits = 0usize;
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
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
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
        envelope_checksum,
        window_rows: window_rows_vec,
        decode_stage_ns,
        append_ns,
        commit_ns,
        total_wall_ns: total_start.elapsed().as_nanos(),
    })
}
