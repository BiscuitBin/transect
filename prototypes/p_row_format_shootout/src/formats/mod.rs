//! Four single-row wire format encoders, consumers, shared `ArrowRowCompactor`, and flush stats.

use std::fmt;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

use bytes::Bytes;
use crossbeam_channel::{Receiver, RecvTimeoutError, TryRecvError};
use duckdb::arrow::array::{
    ArrayRef, BinaryBuilder, BooleanBuilder, Float64Builder, Int32Builder, Int64Builder,
    StringBuilder,
};
use duckdb::arrow::datatypes::Schema;
use duckdb::arrow::record_batch::RecordBatch;

pub mod arrow_ipc;
pub mod msgpack_fmt;
pub mod postcard_fmt;
pub mod rkyv_fmt;

/// Counts why each transaction window closed during a consumer run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FlushReasons {
    pub row_cap: usize,
    pub deadline: usize,
    pub disconnect: usize,
}

impl FlushReasons {
    pub fn total(self) -> usize {
        self.row_cap + self.deadline + self.disconnect
    }
}

impl fmt::Display for FlushReasons {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cap={},deadline={},disc={}",
            self.row_cap, self.deadline, self.disconnect
        )
    }
}

/// Lightweight summary returned by uninstrumented headline E2E runs.
#[derive(Debug, Clone, Copy)]
pub struct ConsumeSummary {
    pub rows_committed: usize,
    pub commits: usize,
    pub flush_reasons: FlushReasons,
    pub envelope_checksum: u64,
}

/// Detailed per-phase consumer breakdown collected on separate instrumented runs
/// so headline E2E throughput runs stay free of per-row timing calls.
#[derive(Debug, Clone)]
pub struct InstrumentedConsumeStats {
    pub rows_committed: usize,
    pub commits: usize,
    pub flush_reasons: FlushReasons,
    pub envelope_checksum: u64,
    pub window_rows: Vec<usize>,
    /// Pure consumer decode + row-to-columnar staging work (excludes channel wait).
    pub decode_stage_ns: u128,
    /// DuckDB appender work (`tx.appender` + `append_row`/`append_record_batch` + `flush`).
    pub append_ns: u128,
    /// DuckDB `tx.commit()` work.
    pub commit_ns: u128,
    /// Total elapsed wall-clock duration from the shared start gate through final commit.
    pub total_wall_ns: u128,
}

/// Calibrates the host cost (ns) of one empty `Instant::now() -> elapsed()` bracket
/// (2 clock reads) so instrumented phase tables can report clock-read overhead explicitly.
pub fn calibrate_empty_timed_bracket_ns(iterations: usize) -> f64 {
    let mut acc = 0u128;
    // Brief warmup.
    for _ in 0..1_000 {
        let t = Instant::now();
        acc = acc.wrapping_add(black_box(t.elapsed().as_nanos()));
    }
    let outer = Instant::now();
    for _ in 0..iterations {
        let t = Instant::now();
        acc = acc.wrapping_add(black_box(t.elapsed().as_nanos()));
    }
    let elapsed = outer.elapsed();
    black_box(acc);
    elapsed.as_nanos() as f64 / iterations as f64
}

/// Receives the next queued message before `deadline`, using `try_recv()` as a fast path so
/// bursts do not pay per-row `clock_gettime` overhead inside `recv_timeout`, while still
/// checking the deadline every 256 rows and whenever the channel is empty.
#[inline]
pub fn recv_with_deadline(
    rx: &Receiver<Bytes>,
    deadline: Instant,
    rows_in_window: usize,
) -> Result<Bytes, RecvTimeoutError> {
    if (rows_in_window & 0xFF) == 0 && Instant::now() >= deadline {
        return Err(RecvTimeoutError::Timeout);
    }
    match rx.try_recv() {
        Ok(msg) => Ok(msg),
        Err(TryRecvError::Disconnected) => Err(RecvTimeoutError::Disconnected),
        Err(TryRecvError::Empty) => rx.recv_deadline(deadline),
    }
}

/// Shared columnar Arrow `ArrayBuilder` compactor used by `MsgPackDynamic` and the matched-path
/// diagnostic runners (`Rkyv+ArrayBuilder`, `Postcard+ArrayBuilder`).
pub struct ArrowRowCompactor {
    event_id: Int64Builder,
    user_id: Int64Builder,
    latency_ms: Float64Builder,
    score: Float64Builder,
    is_error: BooleanBuilder,
    status_code: Int32Builder,
    service: StringBuilder,
    endpoint: StringBuilder,
    trace_id: StringBuilder,
    payload_tag: BinaryBuilder,
    len: usize,
}

impl ArrowRowCompactor {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            event_id: Int64Builder::with_capacity(cap),
            user_id: Int64Builder::with_capacity(cap),
            latency_ms: Float64Builder::with_capacity(cap),
            score: Float64Builder::with_capacity(cap),
            is_error: BooleanBuilder::with_capacity(cap),
            status_code: Int32Builder::with_capacity(cap),
            service: StringBuilder::with_capacity(cap, cap * 16),
            endpoint: StringBuilder::with_capacity(cap, cap * 32),
            trace_id: StringBuilder::with_capacity(cap, cap * 32),
            payload_tag: BinaryBuilder::with_capacity(cap, cap * 24),
            len: 0,
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub fn push_values(
        &mut self,
        event_id: i64,
        user_id: i64,
        latency_ms: f64,
        score: Option<f64>,
        is_error: bool,
        status_code: i32,
        service: &str,
        endpoint: &str,
        trace_id: Option<&str>,
        payload_tag: &[u8],
    ) {
        self.event_id.append_value(event_id);
        self.user_id.append_value(user_id);
        self.latency_ms.append_value(latency_ms);
        self.score.append_option(score);
        self.is_error.append_value(is_error);
        self.status_code.append_value(status_code);
        self.service.append_value(service);
        self.endpoint.append_value(endpoint);
        self.trace_id.append_option(trace_id);
        self.payload_tag.append_value(payload_tag);
        self.len += 1;
    }

    pub fn finish_batch(mut self, schema: &Arc<Schema>) -> RecordBatch {
        let columns: Vec<ArrayRef> = vec![
            Arc::new(self.event_id.finish()),
            Arc::new(self.user_id.finish()),
            Arc::new(self.latency_ms.finish()),
            Arc::new(self.score.finish()),
            Arc::new(self.is_error.finish()),
            Arc::new(self.status_code.finish()),
            Arc::new(self.service.finish()),
            Arc::new(self.endpoint.finish()),
            Arc::new(self.trace_id.finish()),
            Arc::new(self.payload_tag.finish()),
        ];
        RecordBatch::try_new(Arc::clone(schema), columns).expect("compacted RecordBatch")
    }
}

/// Zero-copy serde byte-slice helper so `payload_tag` encodes as native binary
/// (not a sequence of integers) in both `postcard` and `rmp-serde` (MessagePack).
pub mod serde_bytes_wire {
    use serde::{Deserializer, Serializer};

    pub fn serialize<S>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_bytes(bytes)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<&'de [u8], D::Error>
    where
        D: Deserializer<'de>,
    {
        struct BorrowedBytesVisitor;

        impl<'de> serde::de::Visitor<'de> for BorrowedBytesVisitor {
            type Value = &'de [u8];

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("borrowed byte slice")
            }

            fn visit_borrowed_bytes<E>(self, v: &'de [u8]) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(v)
            }
        }

        deserializer.deserialize_bytes(BorrowedBytesVisitor)
    }
}

/// Zero-copy optional byte-slice deserializer for dynamic MessagePack rows
/// where `payload_tag` may be missing or null.
pub mod serde_opt_bytes_wire {
    use serde::Deserializer;

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<&'de [u8]>, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct OptBorrowedBytesVisitor;

        impl<'de> serde::de::Visitor<'de> for OptBorrowedBytesVisitor {
            type Value = Option<&'de [u8]>;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("optional borrowed byte slice")
            }

            fn visit_none<E>(self) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(None)
            }

            fn visit_unit<E>(self) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(None)
            }

            fn visit_some<D2>(self, deserializer: D2) -> Result<Self::Value, D2::Error>
            where
                D2: Deserializer<'de>,
            {
                super::serde_bytes_wire::deserialize(deserializer).map(Some)
            }

            fn visit_borrowed_bytes<E>(self, v: &'de [u8]) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(Some(v))
            }
        }

        deserializer.deserialize_option(OptBorrowedBytesVisitor)
    }
}
