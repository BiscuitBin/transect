//! Format 1: `ArrowSingleRow` — 1-row Arrow IPC stream (Schema + RecordBatch + EOS) after a
//! 32-byte binary envelope prefix. Consumer decodes each 1-row `RecordBatch`, unions via
//! `concat_batches`, and writes via `Appender::append_record_batch`.

use std::hint::black_box;
use std::io::Cursor;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use crossbeam_channel::{Receiver, RecvTimeoutError};
use duckdb::arrow::array::{
    ArrayRef, BinaryArray, BooleanArray, Float64Array, Int32Array, Int64Array, StringArray,
};
use duckdb::arrow::compute::concat_batches;
use duckdb::arrow::datatypes::Schema;
use duckdb::arrow::ipc::reader::StreamReader;
use duckdb::arrow::ipc::writer::{IpcWriteOptions, StreamWriter};
use duckdb::arrow::ipc::MetadataVersion;
use duckdb::arrow::record_batch::RecordBatch;
use duckdb::Connection;

use crate::formats::{recv_with_deadline, ConsumeSummary, FlushReasons, InstrumentedConsumeStats};
use crate::workload::{
    fold_envelope_checksum, LogicalEvent, COMMIT_WINDOW_MS, COMMIT_WINDOW_ROWS,
};

#[derive(Debug, Clone, Copy)]
pub struct EnvelopeHeader<'a> {
    pub producer_id: u32,
    pub schema_version: u16,
    pub ingested_ts_us: i64,
    pub table_name: &'a str,
}

fn build_single_row_batch(event: &LogicalEvent, schema: &Arc<Schema>) -> RecordBatch {
    let r = &event.row;
    let columns: Vec<ArrayRef> = vec![
        Arc::new(Int64Array::from_iter_values([r.event_id])),
        Arc::new(Int64Array::from_iter_values([r.user_id])),
        Arc::new(Float64Array::from_iter_values([r.latency_ms])),
        Arc::new(Float64Array::from(vec![r.score])),
        Arc::new(BooleanArray::from(vec![r.is_error])),
        Arc::new(Int32Array::from_iter_values([r.status_code])),
        Arc::new(StringArray::from(vec![r.service.as_str()])),
        Arc::new(StringArray::from(vec![r.endpoint.as_str()])),
        Arc::new(StringArray::from(vec![r.trace_id.as_deref()])),
        Arc::new(BinaryArray::from(vec![r.payload_tag.as_slice()])),
    ];
    RecordBatch::try_new(Arc::clone(schema), columns).expect("1-row RecordBatch")
}

/// Returns `IpcWriteOptions` for the given buffer alignment (8, 16, 32, or 64) on Metadata V5.
pub fn ipc_options_for_alignment(alignment: usize) -> IpcWriteOptions {
    IpcWriteOptions::try_new(alignment, false, MetadataVersion::V5)
        .expect("valid IPC alignment options")
}

/// Encodes the 32-byte metadata envelope prefix followed by a full self-contained 1-row Arrow IPC
/// stream using default `IpcWriteOptions` (64-byte alignment, Metadata V5).
pub fn encode_event(event: &LogicalEvent, schema: &Arc<Schema>) -> Bytes {
    encode_event_with_options(event, schema, IpcWriteOptions::default())
}

/// Encodes the 32-byte metadata envelope prefix followed by a full self-contained 1-row Arrow IPC
/// stream using explicit `IpcWriteOptions`.
pub fn encode_event_with_options(
    event: &LogicalEvent,
    schema: &Arc<Schema>,
    options: IpcWriteOptions,
) -> Bytes {
    let table_bytes = event.envelope.table_name.as_bytes();
    let table_len = u16::try_from(table_bytes.len()).expect("table_name fits in u16");

    // 4 + 2 + 8 + 2 + 16 = 32 bytes for canonical 16-char table_name.
    let mut buf = Vec::with_capacity(32 + 2048);
    buf.extend_from_slice(&event.envelope.producer_id.to_le_bytes());
    buf.extend_from_slice(&event.envelope.schema_version.to_le_bytes());
    buf.extend_from_slice(&event.envelope.ingested_ts_us.to_le_bytes());
    buf.extend_from_slice(&table_len.to_le_bytes());
    buf.extend_from_slice(table_bytes);

    let batch = build_single_row_batch(event, schema);
    {
        let mut writer =
            StreamWriter::try_new_with_options(&mut buf, schema.as_ref(), options)
                .expect("Arrow IPC StreamWriter");
        writer.write(&batch).expect("Arrow IPC write");
        writer.finish().expect("Arrow IPC finish");
    }

    Bytes::from(buf)
}

/// Computes the exact byte length of the Arrow IPC Schema message (+ EOS) for `schema` and `options`.
pub fn schema_plus_eos_bytes_with_options(schema: &Arc<Schema>, options: IpcWriteOptions) -> usize {
    let mut buf = Vec::new();
    {
        let mut writer =
            StreamWriter::try_new_with_options(&mut buf, schema.as_ref(), options)
                .expect("Arrow IPC StreamWriter");
        writer.finish().expect("Arrow IPC finish");
    }
    buf.len()
}

/// Size-only diagnostic helper: returns the exact byte length of the Arrow IPC `RecordBatch`
/// message alone (with the IPC Schema message and EOS marker elided) for a single row under
/// `options`.
pub fn record_batch_only_ipc_bytes_with_options(
    event: &LogicalEvent,
    schema: &Arc<Schema>,
    options: IpcWriteOptions,
) -> usize {
    let batch = build_single_row_batch(event, schema);
    let mut one = Vec::with_capacity(2048);
    {
        let mut writer =
            StreamWriter::try_new_with_options(&mut one, schema.as_ref(), options.clone())
                .expect("Arrow IPC StreamWriter");
        writer.write(&batch).expect("write 1");
        writer.finish().expect("finish 1");
    }
    let mut two = Vec::with_capacity(4096);
    {
        let mut writer =
            StreamWriter::try_new_with_options(&mut two, schema.as_ref(), options)
                .expect("Arrow IPC StreamWriter");
        writer.write(&batch).expect("write 1");
        writer.write(&batch).expect("write 2");
        writer.finish().expect("finish 2");
    }
    two.len() - one.len()
}

#[inline]
pub fn decode_envelope_and_batch(bytes: &[u8]) -> (EnvelopeHeader<'_>, RecordBatch) {
    assert!(bytes.len() >= 16, "truncated arrow envelope header");
    let producer_id = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
    let schema_version = u16::from_le_bytes(bytes[4..6].try_into().unwrap());
    let ingested_ts_us = i64::from_le_bytes(bytes[6..14].try_into().unwrap());
    let table_len = u16::from_le_bytes(bytes[14..16].try_into().unwrap()) as usize;
    let header_end = 16 + table_len;
    assert!(bytes.len() >= header_end, "truncated arrow table_name");
    let table_name = std::str::from_utf8(&bytes[16..header_end]).expect("valid utf8 table_name");

    let mut reader = StreamReader::try_new(Cursor::new(&bytes[header_end..]), None)
        .expect("Arrow IPC StreamReader");
    let batch = reader
        .next()
        .expect("1-row batch present")
        .expect("valid Arrow IPC batch");

    let env = EnvelopeHeader {
        producer_id,
        schema_version,
        ingested_ts_us,
        table_name,
    };
    (env, batch)
}

/// Isolated consumer decode + `concat_batches` coalesce benchmark (no DuckDB IO).
pub fn decode_and_coalesce_isolated(messages: &[Bytes], schema: &Arc<Schema>) -> u64 {
    let mut checksum = 0u64;
    let mut window = Vec::with_capacity(COMMIT_WINDOW_ROWS);

    for msg in messages {
        let (env, batch) = decode_envelope_and_batch(msg.as_ref());
        checksum = fold_envelope_checksum(
            checksum,
            env.producer_id,
            env.schema_version,
            env.ingested_ts_us,
            env.table_name,
        );
        window.push(batch);
        if window.len() >= COMMIT_WINDOW_ROWS {
            let merged = concat_batches(schema, &window).expect("concat_batches");
            black_box(merged);
            window.clear();
        }
    }

    if !window.is_empty() {
        let merged = concat_batches(schema, &window).expect("concat_batches final");
        black_box(merged);
        window.clear();
    }

    checksum
}

/// Uninstrumented headline E2E consumer using default `COMMIT_WINDOW_ROWS` / `COMMIT_WINDOW_MS`.
pub fn consume_to_duckdb(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
    schema: &Arc<Schema>,
) -> duckdb::Result<ConsumeSummary> {
    consume_to_duckdb_with_window(rx, conn, schema, COMMIT_WINDOW_ROWS, COMMIT_WINDOW_MS)
}

/// Uninstrumented consumer with configurable coalesce window (used by coalescing unit tests).
pub fn consume_to_duckdb_with_window(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
    schema: &Arc<Schema>,
    max_window_rows: usize,
    window_ms: u64,
) -> duckdb::Result<ConsumeSummary> {
    let window_dur = Duration::from_millis(window_ms);
    let mut window: Vec<RecordBatch> = Vec::with_capacity(max_window_rows);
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

        let (env, batch) = decode_envelope_and_batch(first.as_ref());
        envelope_checksum = fold_envelope_checksum(
            envelope_checksum,
            env.producer_id,
            env.schema_version,
            env.ingested_ts_us,
            env.table_name,
        );
        window.push(batch);

        while window.len() < max_window_rows {
            match recv_with_deadline(rx, deadline, window.len()) {
                Ok(msg) => {
                    let (env, batch) = decode_envelope_and_batch(msg.as_ref());
                    envelope_checksum = fold_envelope_checksum(
                        envelope_checksum,
                        env.producer_id,
                        env.schema_version,
                        env.ingested_ts_us,
                        env.table_name,
                    );
                    window.push(batch);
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

        if window.len() >= max_window_rows {
            flush_reasons.row_cap += 1;
        } else if hit_deadline {
            flush_reasons.deadline += 1;
        } else {
            flush_reasons.disconnect += 1;
        }

        let merged = concat_batches(schema, &window).expect("concat_batches");
        let n = merged.num_rows();

        let tx = conn.transaction()?;
        {
            let mut app = tx.appender("events")?;
            app.append_record_batch(merged)?;
            app.flush()?;
        }
        tx.commit()?;

        rows_committed += n;
        commits += 1;
        window.clear();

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

/// Separate instrumented consumer run reporting per-phase decode+concat, append, and commit times.
/// `run_start` must be captured strictly before producers are released.
pub fn consume_to_duckdb_instrumented(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
    schema: &Arc<Schema>,
    run_start: Instant,
) -> duckdb::Result<InstrumentedConsumeStats> {
    let window_dur = Duration::from_millis(COMMIT_WINDOW_MS);
    let mut window: Vec<RecordBatch> = Vec::with_capacity(COMMIT_WINDOW_ROWS);
    let mut rows_committed = 0usize;
    let mut commits = 0usize;
    let mut flush_reasons = FlushReasons::default();
    let mut envelope_checksum = 0u64;
    let mut window_rows = Vec::new();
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
        let (env, batch) = decode_envelope_and_batch(first.as_ref());
        envelope_checksum = fold_envelope_checksum(
            envelope_checksum,
            env.producer_id,
            env.schema_version,
            env.ingested_ts_us,
            env.table_name,
        );
        window.push(batch);
        decode_stage_ns += t0.elapsed().as_nanos();

        while window.len() < COMMIT_WINDOW_ROWS {
            match recv_with_deadline(rx, deadline, window.len()) {
                Ok(msg) => {
                    let t_dec = Instant::now();
                    let (env, batch) = decode_envelope_and_batch(msg.as_ref());
                    envelope_checksum = fold_envelope_checksum(
                        envelope_checksum,
                        env.producer_id,
                        env.schema_version,
                        env.ingested_ts_us,
                        env.table_name,
                    );
                    window.push(batch);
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

        if window.len() >= COMMIT_WINDOW_ROWS {
            flush_reasons.row_cap += 1;
        } else if hit_deadline {
            flush_reasons.deadline += 1;
        } else {
            flush_reasons.disconnect += 1;
        }

        let t_cat = Instant::now();
        let merged = concat_batches(schema, &window).expect("concat_batches");
        decode_stage_ns += t_cat.elapsed().as_nanos();

        let n = merged.num_rows();
        window_rows.push(n);

        let t_app = Instant::now();
        let tx = conn.transaction()?;
        {
            let mut app = tx.appender("events")?;
            app.append_record_batch(merged)?;
            app.flush()?;
        }
        append_ns += t_app.elapsed().as_nanos();

        let t_com = Instant::now();
        tx.commit()?;
        commit_ns += t_com.elapsed().as_nanos();

        rows_committed += n;
        commits += 1;
        window.clear();

        if disconnected {
            break;
        }
    }

    Ok(InstrumentedConsumeStats {
        rows_committed,
        commits,
        flush_reasons,
        envelope_checksum,
        window_rows,
        decode_stage_ns,
        append_ns,
        commit_ns,
        total_wall_ns: run_start.elapsed().as_nanos(),
    })
}
