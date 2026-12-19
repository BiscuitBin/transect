use std::sync::Arc;

use duckdb::arrow::{
    array::{ArrayRef, Int64Array, StringArray},
    datatypes::{DataType, Field, Schema},
    record_batch::RecordBatch,
};

use crate::EnvelopeBatch;

/// Standard DDL for the benchmark and checkpoint `events` table.
pub const EVENTS_TABLE_DDL: &str = "\
CREATE TABLE events (
    event_id BIGINT NOT NULL,
    ts_us BIGINT NOT NULL,
    val BIGINT NOT NULL,
    tag VARCHAR NOT NULL,
    producer_id VARCHAR NOT NULL,
    ingested_at_us BIGINT NOT NULL
);";

/// DDL for the constrained `events` table (`CHECK (val >= 0)` and `NOT NULL`).
pub const CONSTRAINED_EVENTS_TABLE_DDL: &str = "\
CREATE TABLE events (
    event_id BIGINT NOT NULL,
    ts_us BIGINT NOT NULL,
    val BIGINT NOT NULL CHECK (val >= 0),
    tag VARCHAR NOT NULL,
    producer_id VARCHAR NOT NULL,
    ingested_at_us BIGINT NOT NULL
);";

/// Column ordering variants used to exercise `INSERT INTO ... BY NAME`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnOrder {
    /// Canonical order matching the target table prefix: `(event_id, ts_us, val, tag)`.
    Canonical,
    /// Shuffled order A: `(tag, val, event_id, ts_us)`.
    ShuffledA,
    /// Shuffled order B: `(val, ts_us, tag, event_id)`.
    ShuffledB,
}

/// Build a synthetic `EnvelopeBatch` with `num_rows` rows starting at `start_event_id`.
///
/// When `poison_check_row` is `Some(row_idx)`, that row gets `val = -1` (violating
/// `CHECK (val >= 0)`). When `poison_null_row` is `Some(row_idx)`, that row gets
/// `tag = NULL` (violating `NOT NULL`).
pub fn make_event_batch(
    batch_idx: usize,
    start_event_id: i64,
    num_rows: usize,
    order: ColumnOrder,
    poison_check_row: Option<usize>,
    poison_null_row: Option<usize>,
) -> EnvelopeBatch {
    let mut event_ids = Vec::with_capacity(num_rows);
    let mut ts_us = Vec::with_capacity(num_rows);
    let mut vals = Vec::with_capacity(num_rows);
    let mut tags: Vec<Option<String>> = Vec::with_capacity(num_rows);

    for offset in 0..num_rows {
        let id = start_event_id + offset as i64;
        event_ids.push(id);
        ts_us.push(1_700_000_000_000_000_i64 + id * 10);
        let val = if poison_check_row == Some(offset) {
            -1_i64
        } else {
            (id * 31 + 7) % 10_000
        };
        vals.push(val);
        if poison_null_row == Some(offset) {
            tags.push(None);
        } else {
            tags.push(Some(format!("sensor-{:03}", id % 256)));
        }
    }

    let tag_nullable = poison_null_row.is_some();
    let f_id = Field::new("event_id", DataType::Int64, false);
    let f_ts = Field::new("ts_us", DataType::Int64, false);
    let f_val = Field::new("val", DataType::Int64, false);
    let f_tag = Field::new("tag", DataType::Utf8, tag_nullable);

    let a_id = Arc::new(Int64Array::from(event_ids)) as ArrayRef;
    let a_ts = Arc::new(Int64Array::from(ts_us)) as ArrayRef;
    let a_val = Arc::new(Int64Array::from(vals)) as ArrayRef;
    let a_tag = Arc::new(StringArray::from(tags)) as ArrayRef;

    let (fields, columns) = match order {
        ColumnOrder::Canonical => (
            vec![f_id, f_ts, f_val, f_tag],
            vec![a_id, a_ts, a_val, a_tag],
        ),
        ColumnOrder::ShuffledA => (
            vec![f_tag, f_val, f_id, f_ts],
            vec![a_tag, a_val, a_id, a_ts],
        ),
        ColumnOrder::ShuffledB => (
            vec![f_val, f_ts, f_tag, a_id_field()],
            vec![a_val, a_ts, a_tag, a_id],
        ),
    };

    let schema = Arc::new(Schema::new(fields));
    let batch = RecordBatch::try_new(schema, columns).expect("valid synthetic event batch");

    EnvelopeBatch {
        producer_id: format!("producer-{}", batch_idx % 4),
        ingested_at_us: 1_700_000_000_000_000_i64 + (batch_idx as i64) * 1_000,
        batch,
    }
}

fn a_id_field() -> Field {
    Field::new("event_id", DataType::Int64, false)
}

/// Build a heavier synthetic `EnvelopeBatch` with high-entropy pseudo-random ASCII strings
/// so DuckDB's WAL writes and `FORCE CHECKPOINT;` perform real non-trivial disk I/O
/// even on fast NVMe storage.
pub fn make_heavy_payload_batch(
    batch_idx: usize,
    start_event_id: i64,
    num_rows: usize,
    payload_bytes_per_row: usize,
) -> EnvelopeBatch {
    let mut state: u64 =
        0x9e37_79b9_7f4a_7c15_u64 ^ ((batch_idx as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9));
    let mut next_u64 = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };

    let mut event_ids = Vec::with_capacity(num_rows);
    let mut ts_us = Vec::with_capacity(num_rows);
    let mut vals = Vec::with_capacity(num_rows);
    let mut tags = Vec::with_capacity(num_rows);

    const ALPHABET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_-";

    for offset in 0..num_rows {
        let id = start_event_id + offset as i64;
        event_ids.push(id);
        ts_us.push(1_700_000_000_000_000_i64 + id);
        vals.push((id * 17 + 3) % 100_000);

        let mut buf = Vec::with_capacity(payload_bytes_per_row);
        while buf.len() < payload_bytes_per_row {
            let mut r = next_u64();
            for _ in 0..10 {
                if buf.len() >= payload_bytes_per_row {
                    break;
                }
                buf.push(ALPHABET[(r & 63) as usize]);
                r >>= 6;
            }
        }
        tags.push(String::from_utf8(buf).expect("valid ascii"));
    }

    let schema = Arc::new(Schema::new(vec![
        Field::new("event_id", DataType::Int64, false),
        Field::new("ts_us", DataType::Int64, false),
        Field::new("val", DataType::Int64, false),
        Field::new("tag", DataType::Utf8, false),
    ]));
    let batch = RecordBatch::try_new(
        schema,
        vec![
            Arc::new(Int64Array::from(event_ids)) as ArrayRef,
            Arc::new(Int64Array::from(ts_us)) as ArrayRef,
            Arc::new(Int64Array::from(vals)) as ArrayRef,
            Arc::new(StringArray::from(tags)) as ArrayRef,
        ],
    )
    .expect("valid heavy payload batch");

    EnvelopeBatch {
        producer_id: format!("heavy-producer-{}", batch_idx % 2),
        ingested_at_us: 1_700_000_000_000_000_i64 + (batch_idx as i64) * 1_000,
        batch,
    }
}
