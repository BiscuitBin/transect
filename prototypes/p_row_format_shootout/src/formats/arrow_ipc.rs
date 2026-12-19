//! Format 1: `ArrowSingleRow` — 1-row Arrow IPC stream + 32-byte binary envelope header.
//! Consumer decodes each 1-row `RecordBatch`, unions via `concat_batches`, and writes via
//! `Appender::append_record_batch`.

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
use duckdb::arrow::ipc::writer::StreamWriter;
use duckdb::arrow::record_batch::RecordBatch;
use duckdb::Connection;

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

#[derive(Debug, Clone, Copy)]
pub struct ArrowConsumeStats {
    pub rows_committed: usize,
    pub commits: usize,
    pub envelope_checksum: u64,
}

/// Encodes the 32-byte metadata envelope header followed by a 1-row Arrow IPC stream.
pub fn encode_event(event: &LogicalEvent, schema: &Arc<Schema>) -> Bytes {
    let table_bytes = event.envelope.table_name.as_bytes();
    let table_len = u16::try_from(table_bytes.len()).expect("table_name fits in u16");

    // 4 + 2 + 8 + 2 + 16 = 32 bytes for canonical 16-char table_name.
    let mut buf = Vec::with_capacity(32 + 2048);
    buf.extend_from_slice(&event.envelope.producer_id.to_le_bytes());
    buf.extend_from_slice(&event.envelope.schema_version.to_le_bytes());
    buf.extend_from_slice(&event.envelope.ingested_ts_us.to_le_bytes());
    buf.extend_from_slice(&table_len.to_le_bytes());
    buf.extend_from_slice(table_bytes);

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

    let batch = RecordBatch::try_new(Arc::clone(schema), columns).expect("1-row RecordBatch");
    {
        let mut writer =
            StreamWriter::try_new(&mut buf, schema.as_ref()).expect("Arrow IPC StreamWriter");
        writer.write(&batch).expect("Arrow IPC write");
        writer.finish().expect("Arrow IPC finish");
    }

    Bytes::from(buf)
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

/// End-to-end consumer: decodes 1-row IPC messages, coalesces via `concat_batches` every
/// `COMMIT_WINDOW_ROWS` rows or `COMMIT_WINDOW_MS` ms, and writes via `Appender::append_record_batch`.
pub fn consume_to_duckdb(
    rx: &Receiver<Bytes>,
    conn: &mut Connection,
    schema: &Arc<Schema>,
) -> duckdb::Result<ArrowConsumeStats> {
    let window_dur = Duration::from_millis(COMMIT_WINDOW_MS);
    let mut window: Vec<RecordBatch> = Vec::with_capacity(COMMIT_WINDOW_ROWS);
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

        let (env, batch) = decode_envelope_and_batch(first.as_ref());
        envelope_checksum = fold_envelope_checksum(
            envelope_checksum,
            env.producer_id,
            env.schema_version,
            env.ingested_ts_us,
            env.table_name,
        );
        window.push(batch);

        while window.len() < COMMIT_WINDOW_ROWS {
            let Some(remaining) = window_dur.checked_sub(window_start.elapsed()) else {
                break;
            };
            match rx.recv_timeout(remaining) {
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
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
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

    Ok(ArrowConsumeStats {
        rows_committed,
        commits,
        envelope_checksum,
    })
}
