//! Format 2: `RkyvZeroCopy` — rkyv v0.8 archived row + envelope.
//! Consumer validates and reads archived fields directly from the `Bytes` buffer without heap
//! deserialization and writes via `Appender::append_row`.

use std::hint::black_box;
use std::time::{Duration, Instant};

use bytes::Bytes;
use crossbeam_channel::{Receiver, RecvTimeoutError};
use duckdb::{params, Appender, Connection};
use rkyv::rancor::Error as RkyvError;

use crate::formats::{recv_with_deadline, ConsumeSummary, InstrumentedConsumeStats};
use crate::workload::{
    fold_envelope_checksum, ArchivedLogicalEvent, LogicalEvent, COMMIT_WINDOW_MS,
    COMMIT_WINDOW_ROWS,
};

/// Serializes `LogicalEvent` directly into an `AlignedVec` wrapped zero-copy in `Bytes`.
#[inline]
pub fn encode_event(event: &LogicalEvent) -> Bytes {
    let aligned = rkyv::to_bytes::<RkyvError>(event).expect("rkyv::to_bytes");
    Bytes::from_owner(aligned)
}

#[inline]
pub fn access_archived(bytes: &[u8]) -> &ArchivedLogicalEvent {
    rkyv::access::<ArchivedLogicalEvent, RkyvError>(bytes).expect("rkyv::access")
}

#[inline]
fn append_archived_row_only(
    app: &mut Appender<'_>,
    archived: &ArchivedLogicalEvent,
) -> duckdb::Result<()> {
    let r = &archived.row;
    let event_id: i64 = r.event_id.to_native();
    let user_id: i64 = r.user_id.to_native();
    let latency_ms: f64 = r.latency_ms.to_native();
    let score: Option<f64> = r.score.as_ref().map(|v| v.to_native());
    let is_error: bool = r.is_error;
    let status_code: i32 = r.status_code.to_native();
    let service: &str = r.service.as_str();
    let endpoint: &str = r.endpoint.as_str();
    let trace_id: Option<&str> = r.trace_id.as_ref().map(|s| s.as_str());
    let payload_tag: &[u8] = r.payload_tag.as_slice();

    app.append_row(params![
        event_id,
        user_id,
        latency_ms,
        score,
        is_error,
        status_code,
        service,
        endpoint,
        trace_id,
        payload_tag,
    ])
}

#[inline]
fn fold_archived_envelope(archived: &ArchivedLogicalEvent, envelope_checksum: &mut u64) {
    let env = &archived.envelope;
    *envelope_checksum = fold_envelope_checksum(
        *envelope_checksum,
        env.producer_id.to_native(),
        env.schema_version.to_native(),
        env.ingested_ts_us.to_native(),
        env.table_name.as_str(),
    );
}

/// Isolated consumer zero-copy validate + field access benchmark (no DuckDB IO).
pub fn decode_and_coalesce_isolated(messages: &[Bytes]) -> u64 {
    let mut checksum = 0u64;

    for msg in messages {
        let archived = access_archived(msg.as_ref());
        fold_archived_envelope(archived, &mut checksum);

        let r = &archived.row;
        black_box((
            r.event_id.to_native(),
            r.user_id.to_native(),
            r.latency_ms.to_native(),
            r.score.as_ref().map(|v| v.to_native()),
            r.is_error,
            r.status_code.to_native(),
            r.service.as_str(),
            r.endpoint.as_str(),
            r.trace_id.as_ref().map(|s| s.as_str()),
            r.payload_tag.as_slice(),
        ));
    }

    checksum
}

/// Uninstrumented headline E2E consumer: validates archived buffers zero-copy and streams into
/// DuckDB via `Appender::append_row`, committing every `COMMIT_WINDOW_ROWS` rows or
/// `COMMIT_WINDOW_MS` ms.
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
            let archived = access_archived(first.as_ref());
            fold_archived_envelope(archived, &mut envelope_checksum);
            append_archived_row_only(&mut app, archived)?;
            window_rows += 1;

            while window_rows < COMMIT_WINDOW_ROWS {
                match recv_with_deadline(rx, deadline, window_rows) {
                    Ok(msg) => {
                        let archived = access_archived(msg.as_ref());
                        fold_archived_envelope(archived, &mut envelope_checksum);
                        append_archived_row_only(&mut app, archived)?;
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

/// Separate instrumented consumer run reporting per-phase decode (`rkyv::access`), append
/// (`Appender::append_row` + `flush`), and commit (`tx.commit`) times.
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
        let archived = access_archived(first.as_ref());
        fold_archived_envelope(archived, &mut envelope_checksum);
        decode_stage_ns += t_dec.elapsed().as_nanos();

        let t_app = Instant::now();
        append_archived_row_only(&mut app, archived)?;
        append_ns += t_app.elapsed().as_nanos();
        window_rows += 1;

        while window_rows < COMMIT_WINDOW_ROWS {
            match recv_with_deadline(rx, deadline, window_rows) {
                Ok(msg) => {
                    let t_dec = Instant::now();
                    let archived = access_archived(msg.as_ref());
                    fold_archived_envelope(archived, &mut envelope_checksum);
                    decode_stage_ns += t_dec.elapsed().as_nanos();

                    let t_app = Instant::now();
                    append_archived_row_only(&mut app, archived)?;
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
