//! Format 3: `PostcardPositional` — `postcard` + `serde` positional tuple with zero-copy
//! `&str` / `&[u8]` borrowing (`#[serde(borrow)]`). Consumer decodes borrowed slices and writes
//! via `Appender::append_row`.

use std::hint::black_box;
use std::time::{Duration, Instant};

use bytes::Bytes;
use crossbeam_channel::{Receiver, RecvTimeoutError};
use duckdb::{params, Appender, Connection};
use serde::{Deserialize, Serialize};

use crate::formats::serde_bytes_wire;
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
struct PostcardEnvelopeDe<'a>(u32, u16, i64, #[serde(borrow)] &'a str);

#[derive(Deserialize)]
struct PostcardRowDe<'a>(
    i64,
    i64,
    f64,
    Option<f64>,
    bool,
    i32,
    #[serde(borrow)] &'a str,
    #[serde(borrow)] &'a str,
    #[serde(borrow)] Option<&'a str>,
    #[serde(borrow, with = "serde_bytes_wire")] &'a [u8],
);

#[derive(Deserialize)]
struct PostcardMessageDe<'a>(
    #[serde(borrow)] PostcardEnvelopeDe<'a>,
    #[serde(borrow)] PostcardRowDe<'a>,
);

#[derive(Debug, Clone, Copy)]
pub struct PostcardConsumeStats {
    pub rows_committed: usize,
    pub commits: usize,
    pub envelope_checksum: u64,
}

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
fn append_postcard_row(
    app: &mut Appender<'_>,
    msg: &PostcardMessageDe<'_>,
    envelope_checksum: &mut u64,
) -> duckdb::Result<()> {
    let env = &msg.0;
    *envelope_checksum =
        fold_envelope_checksum(*envelope_checksum, env.0, env.1, env.2, env.3);

    let r = &msg.1;
    app.append_row(params![
        r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9,
    ])
}

/// Isolated consumer zero-copy borrowed decode benchmark (no DuckDB IO).
pub fn decode_and_coalesce_isolated(messages: &[Bytes]) -> u64 {
    let mut checksum = 0u64;

    for raw in messages {
        let decoded: PostcardMessageDe<'_> =
            postcard::from_bytes(raw.as_ref()).expect("postcard::from_bytes");
        let env = &decoded.0;
        checksum = fold_envelope_checksum(checksum, env.0, env.1, env.2, env.3);

        let r = &decoded.1;
        black_box((r.0, r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8, r.9));
    }

    checksum
}

/// End-to-end consumer: decodes borrowed positional tuples and writes via `Appender::append_row`,
/// committing every `COMMIT_WINDOW_ROWS` rows or `COMMIT_WINDOW_MS` ms.
pub fn consume_to_duckdb(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
) -> duckdb::Result<PostcardConsumeStats> {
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
            let decoded: PostcardMessageDe<'_> =
                postcard::from_bytes(first.as_ref()).expect("postcard::from_bytes");
            append_postcard_row(&mut app, &decoded, &mut envelope_checksum)?;
            window_rows += 1;

            while window_rows < COMMIT_WINDOW_ROWS {
                let Some(remaining) = window_dur.checked_sub(window_start.elapsed()) else {
                    break;
                };
                match rx.recv_timeout(remaining) {
                    Ok(msg) => {
                        let decoded: PostcardMessageDe<'_> =
                            postcard::from_bytes(msg.as_ref()).expect("postcard::from_bytes");
                        append_postcard_row(&mut app, &decoded, &mut envelope_checksum)?;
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

    Ok(PostcardConsumeStats {
        rows_committed,
        commits,
        envelope_checksum,
    })
}
