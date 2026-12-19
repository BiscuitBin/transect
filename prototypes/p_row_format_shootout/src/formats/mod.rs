//! Four single-row wire format encoders and consumers.

use std::time::Instant;

use bytes::Bytes;
use crossbeam_channel::{Receiver, RecvTimeoutError, TryRecvError};

pub mod arrow_ipc;
pub mod msgpack_fmt;
pub mod postcard_fmt;
pub mod rkyv_fmt;

/// Lightweight summary returned by uninstrumented headline E2E runs.
#[derive(Debug, Clone, Copy)]
pub struct ConsumeSummary {
    pub rows_committed: usize,
    pub commits: usize,
    pub envelope_checksum: u64,
}

/// Detailed per-phase consumer breakdown collected on separate instrumented runs
/// so headline E2E throughput runs stay free of per-row timing calls.
#[derive(Debug, Clone)]
pub struct InstrumentedConsumeStats {
    pub rows_committed: usize,
    pub commits: usize,
    pub envelope_checksum: u64,
    pub window_rows: Vec<usize>,
    /// Pure consumer decode + row-to-columnar staging work (excludes channel wait).
    pub decode_stage_ns: u128,
    /// DuckDB appender work (`tx.appender` + `append_row`/`append_record_batch` + `flush`).
    pub append_ns: u128,
    /// DuckDB `tx.commit()` work.
    pub commit_ns: u128,
    /// Total consumer wall-clock duration from barrier release through final commit.
    pub total_wall_ns: u128,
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
