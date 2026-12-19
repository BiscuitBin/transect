//! Format 2: `RkyvZeroCopy` — rkyv v0.8 archived row + envelope.
//! Consumer validates and reads archived fields directly from the `Bytes` buffer without heap
//! deserialization and writes via `Appender::append_row`.

use std::hint::black_box;
use std::time::{Duration, Instant};

use bytes::Bytes;
use crossbeam_channel::{Receiver, RecvTimeoutError};
use duckdb::{params, Appender, Connection};
use rkyv::rancor::Error as RkyvError;

use crate::workload::{
    fold_envelope_checksum, ArchivedLogicalEvent, LogicalEvent, COMMIT_WINDOW_MS,
    COMMIT_WINDOW_ROWS,
};

#[derive(Debug, Clone, Copy)]
pub struct RkyvConsumeStats {
    pub rows_committed: usize,
    pub commits: usize,
    pub envelope_checksum: u64,
}

/// Serializes `LogicalEvent` directly into an `AlignedVec` wrapped zero-copy in `Bytes`.
#[inline]
pub fn encode_event(event: &LogicalEvent) -> Bytes {
    let aligned = rkyv::to_bytes::<RkyvError>(event).expect("rkyv::to_bytes");
    Bytes::from_owner(aligned)
}

#[inline]
fn append_archived_row(
    app: &mut Appender<'_>,
    archived: &ArchivedLogicalEvent,
    envelope_checksum: &mut u64,
) -> duckdb::Result<()> {
    let env = &archived.envelope;
    *envelope_checksum = fold_envelope_checksum(
        *envelope_checksum,
        env.producer_id.to_native(),
        env.schema_version.to_native(),
        env.ingested_ts_us.to_native(),
        env.table_name.as_str(),
    );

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

/// Isolated consumer zero-copy validate + field access benchmark (no DuckDB IO).
pub fn decode_and_coalesce_isolated(messages: &[Bytes]) -> u64 {
    let mut checksum = 0u64;

    for msg in messages {
        let archived =
            rkyv::access::<ArchivedLogicalEvent, RkyvError>(msg.as_ref()).expect("rkyv::access");
        let env = &archived.envelope;
        checksum = fold_envelope_checksum(
            checksum,
            env.producer_id.to_native(),
            env.schema_version.to_native(),
            env.ingested_ts_us.to_native(),
            env.table_name.as_str(),
        );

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

/// End-to-end consumer: validates archived buffers zero-copy and streams into DuckDB via
/// `Appender::append_row`, committing every `COMMIT_WINDOW_ROWS` rows or `COMMIT_WINDOW_MS` ms.
pub fn consume_to_duckdb(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
) -> duckdb::Result<RkyvConsumeStats> {
    let window_dur = Duration::from_millis(COMMIT_WINDOW_MS);
    let mut rows_committed = 0usize;
    let mut commits = 0usize;
    let mut envelope_checksum = 0u64;

    loop {
        let first = match rx.recv() {
            Ok(msg) => msg,
            Err(_) => break,
        };
        let window_start = Instant::now();
        let mut disconnected = false;
        let mut window_rows = 0usize;

        let tx = conn.transaction()?;
        {
            let mut app = tx.appender("events")?;
            let archived = rkyv::access::<ArchivedLogicalEvent, RkyvError>(first.as_ref())
                .expect("rkyv::access");
            append_archived_row(&mut app, archived, &mut envelope_checksum)?;
            window_rows += 1;

            while window_rows < COMMIT_WINDOW_ROWS {
                let Some(remaining) = window_dur.checked_sub(window_start.elapsed()) else {
                    break;
                };
                match rx.recv_timeout(remaining) {
                    Ok(msg) => {
                        let archived =
                            rkyv::access::<ArchivedLogicalEvent, RkyvError>(msg.as_ref())
                                .expect("rkyv::access");
                        append_archived_row(&mut app, archived, &mut envelope_checksum)?;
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

    Ok(RkyvConsumeStats {
        rows_committed,
        commits,
        envelope_checksum,
    })
}
