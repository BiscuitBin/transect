//! Format 4: `MsgPackDynamic` — `rmp-serde` (MessagePack) named field-value map supporting
//! missing-key and unknown-key tolerance for a fixed schema. Consumer compacts rows into Arrow
//! `ArrayBuilder`s in 50,000-row windows and flushes one dense `RecordBatch` via DuckDB's
//! `Appender::append_record_batch` (or via `ArrowVTab` `arrow(?)` scan for diagnostic comparison;
//! `ArrowVTab` is registered upfront during DB setup before any timer starts).

use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use crossbeam_channel::{Receiver, RecvTimeoutError};
use duckdb::arrow::datatypes::Schema;
use duckdb::vtab::arrow::ArrowBatchRegistration;
use duckdb::Connection;
use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};

use crate::formats::{
    recv_with_deadline, serde_bytes_wire, serde_opt_bytes_wire, ArrowRowCompactor, ConsumeSummary,
    FlushReasons, InstrumentedConsumeStats,
};
use crate::workload::{
    fold_envelope_checksum, LogicalEvent, COMMIT_WINDOW_MS, COMMIT_WINDOW_ROWS,
};

#[derive(Serialize)]
struct MsgPackEnvelopeSer<'a> {
    producer_id: u32,
    schema_version: u16,
    ingested_ts_us: i64,
    table_name: &'a str,
}

#[derive(Serialize)]
struct MsgPackRowSer<'a> {
    event_id: i64,
    user_id: i64,
    latency_ms: f64,
    score: Option<f64>,
    is_error: bool,
    status_code: i32,
    service: &'a str,
    endpoint: &'a str,
    trace_id: Option<&'a str>,
    #[serde(with = "serde_bytes_wire")]
    payload_tag: &'a [u8],
}

#[derive(Serialize)]
struct MsgPackMessageSer<'a> {
    envelope: MsgPackEnvelopeSer<'a>,
    row: MsgPackRowSer<'a>,
}

/// Custom serializer for drifted rows that can omit `score`/`trace_id` keys completely from the
/// MessagePack map and/or append 2 extra unknown columns (`extra_region`, `extra_attempt`).
struct DriftedRowSer<'a> {
    event: &'a LogicalEvent,
    omit_optional: bool,
    add_extras: bool,
}

impl Serialize for DriftedRowSer<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        struct BytesWrap<'a>(&'a [u8]);
        impl Serialize for BytesWrap<'_> {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_bytes(self.0)
            }
        }

        let r = &self.event.row;
        let len = 8
            + if self.omit_optional { 0 } else { 2 }
            + if self.add_extras { 2 } else { 0 };
        let mut map = serializer.serialize_map(Some(len))?;
        map.serialize_entry("event_id", &r.event_id)?;
        map.serialize_entry("user_id", &r.user_id)?;
        map.serialize_entry("latency_ms", &r.latency_ms)?;
        if !self.omit_optional {
            map.serialize_entry("score", &r.score)?;
        }
        map.serialize_entry("is_error", &r.is_error)?;
        map.serialize_entry("status_code", &r.status_code)?;
        map.serialize_entry("service", r.service.as_str())?;
        map.serialize_entry("endpoint", r.endpoint.as_str())?;
        if !self.omit_optional {
            map.serialize_entry("trace_id", &r.trace_id.as_deref())?;
        }
        map.serialize_entry("payload_tag", &BytesWrap(r.payload_tag.as_slice()))?;
        if self.add_extras {
            map.serialize_entry("extra_region", "us-west-2")?;
            map.serialize_entry("extra_attempt", &((r.event_id % 5) as i64))?;
        }
        map.end()
    }
}

#[derive(Serialize)]
struct DriftedMessageSer<'a> {
    envelope: MsgPackEnvelopeSer<'a>,
    row: DriftedRowSer<'a>,
}

#[derive(Deserialize)]
pub struct MsgPackEnvelopeDe<'a> {
    pub producer_id: u32,
    pub schema_version: u16,
    pub ingested_ts_us: i64,
    #[serde(borrow)]
    pub table_name: &'a str,
}

/// Fixed-schema named-map row decoder with missing-key and unknown-key tolerance:
/// - Every field has `#[serde(default)]` so missing columns per row decode as `None`.
/// - Unknown / extra columns in the MessagePack map are ignored and dropped by Serde.
/// - Strings and binary blobs borrow directly (`#[serde(borrow)]`) from the wire buffer.
/// - Type mismatches on known fields return `Err(TypeMismatch(_))` from `rmp_serde::from_slice`.
#[derive(Deserialize)]
pub struct MsgPackRowDe<'a> {
    #[serde(default)]
    pub event_id: Option<i64>,
    #[serde(default)]
    pub user_id: Option<i64>,
    #[serde(default)]
    pub latency_ms: Option<f64>,
    #[serde(default)]
    pub score: Option<f64>,
    #[serde(default)]
    pub is_error: Option<bool>,
    #[serde(default)]
    pub status_code: Option<i32>,
    #[serde(default, borrow)]
    pub service: Option<&'a str>,
    #[serde(default, borrow)]
    pub endpoint: Option<&'a str>,
    #[serde(default, borrow)]
    pub trace_id: Option<&'a str>,
    #[serde(default, borrow, with = "serde_opt_bytes_wire")]
    pub payload_tag: Option<&'a [u8]>,
}

#[derive(Deserialize)]
pub struct MsgPackMessageDe<'a> {
    #[serde(borrow)]
    pub envelope: MsgPackEnvelopeDe<'a>,
    #[serde(borrow)]
    pub row: MsgPackRowDe<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrowFlushPath {
    AppenderRecordBatch,
    ArrowVTabScan,
}

/// Encodes envelope + row as named MessagePack maps (`to_vec_named`).
#[inline]
pub fn encode_event(event: &LogicalEvent) -> Bytes {
    let e = &event.envelope;
    let r = &event.row;
    let wire = MsgPackMessageSer {
        envelope: MsgPackEnvelopeSer {
            producer_id: e.producer_id,
            schema_version: e.schema_version,
            ingested_ts_us: e.ingested_ts_us,
            table_name: e.table_name.as_str(),
        },
        row: MsgPackRowSer {
            event_id: r.event_id,
            user_id: r.user_id,
            latency_ms: r.latency_ms,
            score: r.score,
            is_error: r.is_error,
            status_code: r.status_code,
            service: r.service.as_str(),
            endpoint: r.endpoint.as_str(),
            trace_id: r.trace_id.as_deref(),
            payload_tag: r.payload_tag.as_slice(),
        },
    };
    let vec = rmp_serde::to_vec_named(&wire).expect("rmp_serde::to_vec_named");
    Bytes::from(vec)
}

/// Encodes a drifted row where `score`/`trace_id` can be omitted from the map and/or
/// 2 extra unknown columns (`extra_region`, `extra_attempt`) are added.
#[inline]
pub fn encode_drifted_event(
    event: &LogicalEvent,
    omit_optional: bool,
    add_extras: bool,
) -> Bytes {
    let e = &event.envelope;
    let wire = DriftedMessageSer {
        envelope: MsgPackEnvelopeSer {
            producer_id: e.producer_id,
            schema_version: e.schema_version,
            ingested_ts_us: e.ingested_ts_us,
            table_name: e.table_name.as_str(),
        },
        row: DriftedRowSer {
            event,
            omit_optional,
            add_extras,
        },
    };
    let vec = rmp_serde::to_vec_named(&wire).expect("rmp_serde::to_vec_named drifted");
    Bytes::from(vec)
}

#[inline]
pub fn decode_event(bytes: &[u8]) -> Result<MsgPackMessageDe<'_>, rmp_serde::decode::Error> {
    rmp_serde::from_slice(bytes)
}

#[inline]
fn push_msgpack_row(compactor: &mut ArrowRowCompactor, row: &MsgPackRowDe<'_>) {
    // Non-nullable columns fall back to zero/empty values if a drifted row omits them;
    // nullable columns (`score`, `trace_id`) append Arrow NULL on absence.
    compactor.push_values(
        row.event_id.unwrap_or_default(),
        row.user_id.unwrap_or_default(),
        row.latency_ms.unwrap_or_default(),
        row.score,
        row.is_error.unwrap_or_default(),
        row.status_code.unwrap_or_default(),
        row.service.unwrap_or(""),
        row.endpoint.unwrap_or(""),
        row.trace_id,
        row.payload_tag.unwrap_or(&[]),
    );
}

/// Isolated consumer named-map decode + Arrow `ArrayBuilder` compaction benchmark (no DuckDB IO).
pub fn decode_and_coalesce_isolated(messages: &[Bytes], schema: &Arc<Schema>) -> u64 {
    let mut checksum = 0u64;
    let mut compactor = ArrowRowCompactor::with_capacity(COMMIT_WINDOW_ROWS);

    for raw in messages {
        let decoded = decode_event(raw.as_ref()).expect("rmp_serde::from_slice");
        let env = &decoded.envelope;
        checksum = fold_envelope_checksum(
            checksum,
            env.producer_id,
            env.schema_version,
            env.ingested_ts_us,
            env.table_name,
        );
        push_msgpack_row(&mut compactor, &decoded.row);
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

/// Uninstrumented headline E2E consumer using default `COMMIT_WINDOW_ROWS` / `COMMIT_WINDOW_MS`.
/// When `flush_path == ArrowFlushPath::ArrowVTabScan`, the caller must register `ArrowVTab`
/// ("arrow") on `conn` before calling this function (so setup stays outside benchmark timers).
pub fn consume_to_duckdb(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
    schema: &Arc<Schema>,
    flush_path: ArrowFlushPath,
) -> duckdb::Result<ConsumeSummary> {
    consume_to_duckdb_with_window(
        rx,
        conn,
        schema,
        flush_path,
        COMMIT_WINDOW_ROWS,
        COMMIT_WINDOW_MS,
    )
}

/// Uninstrumented consumer with configurable coalesce window.
pub fn consume_to_duckdb_with_window(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
    schema: &Arc<Schema>,
    flush_path: ArrowFlushPath,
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

        let decoded = decode_event(first.as_ref()).expect("rmp_serde::from_slice");
        envelope_checksum = fold_envelope_checksum(
            envelope_checksum,
            decoded.envelope.producer_id,
            decoded.envelope.schema_version,
            decoded.envelope.ingested_ts_us,
            decoded.envelope.table_name,
        );
        push_msgpack_row(&mut compactor, &decoded.row);

        while compactor.len() < max_window_rows {
            match recv_with_deadline(rx, deadline, compactor.len()) {
                Ok(msg) => {
                    let decoded = decode_event(msg.as_ref()).expect("rmp_serde::from_slice");
                    envelope_checksum = fold_envelope_checksum(
                        envelope_checksum,
                        decoded.envelope.producer_id,
                        decoded.envelope.schema_version,
                        decoded.envelope.ingested_ts_us,
                        decoded.envelope.table_name,
                    );
                    push_msgpack_row(&mut compactor, &decoded.row);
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
        match flush_path {
            ArrowFlushPath::AppenderRecordBatch => {
                let mut app = tx.appender("events")?;
                app.append_record_batch(batch)?;
                app.flush()?;
            }
            ArrowFlushPath::ArrowVTabScan => {
                let reg = ArrowBatchRegistration::new(batch);
                tx.execute("INSERT INTO events SELECT * FROM arrow(?)", [&reg])?;
            }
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

/// Separate instrumented consumer run reporting per-phase decode+compact, append, and commit times.
/// `run_start` must be captured strictly before producers are released.
pub fn consume_to_duckdb_instrumented(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
    schema: &Arc<Schema>,
    flush_path: ArrowFlushPath,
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
        let decoded = decode_event(first.as_ref()).expect("rmp_serde::from_slice");
        envelope_checksum = fold_envelope_checksum(
            envelope_checksum,
            decoded.envelope.producer_id,
            decoded.envelope.schema_version,
            decoded.envelope.ingested_ts_us,
            decoded.envelope.table_name,
        );
        push_msgpack_row(&mut compactor, &decoded.row);
        decode_stage_ns += t0.elapsed().as_nanos();

        while compactor.len() < COMMIT_WINDOW_ROWS {
            match recv_with_deadline(rx, deadline, compactor.len()) {
                Ok(msg) => {
                    let t_dec = Instant::now();
                    let decoded = decode_event(msg.as_ref()).expect("rmp_serde::from_slice");
                    envelope_checksum = fold_envelope_checksum(
                        envelope_checksum,
                        decoded.envelope.producer_id,
                        decoded.envelope.schema_version,
                        decoded.envelope.ingested_ts_us,
                        decoded.envelope.table_name,
                    );
                    push_msgpack_row(&mut compactor, &decoded.row);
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
        match flush_path {
            ArrowFlushPath::AppenderRecordBatch => {
                let mut app = tx.appender("events")?;
                app.append_record_batch(batch)?;
                app.flush()?;
            }
            ArrowFlushPath::ArrowVTabScan => {
                let reg = ArrowBatchRegistration::new(batch);
                tx.execute("INSERT INTO events SELECT * FROM arrow(?)", [&reg])?;
            }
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
