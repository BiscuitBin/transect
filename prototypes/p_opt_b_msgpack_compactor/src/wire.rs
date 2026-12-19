//! Wire framing for Option B self-describing MessagePack rows.
//!
//! Frame layout (all integers little-endian):
//! ```text
//! [0..4]   magic: [u8; 4] = *b"TRB0"
//! [4..6]   version: u16 = 1
//! [6..8]   flags: u16 = 0
//! [8..12]  table_name_len: u32
//! [12..16] meta_len: u32
//! [16 .. 16 + table_name_len]                       table_name (UTF-8)
//! [16 + table_name_len .. 16 + table_name_len + meta_len] metadata_msgpack
//! [16 + table_name_len + meta_len ..]               row_msgpack_map
//! ```

use bytes::{BufMut, Bytes, BytesMut};
use serde::{Deserialize, Serialize};
use std::fmt;

pub const FRAME_MAGIC: [u8; 4] = *b"TRB0";
pub const FRAME_VERSION: u16 = 1;
pub const FRAME_HEADER_LEN: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireError {
    FrameTooShort { len: usize },
    BadMagic([u8; 4]),
    UnsupportedVersion(u16),
    TruncatedPayload { expected_min: usize, actual: usize },
    InvalidTableNameUtf8(std::str::Utf8Error),
    Encode(String),
    Decode(String),
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WireError::FrameTooShort { len } => {
                write!(f, "frame shorter than 16-byte header: {len} bytes")
            }
            WireError::BadMagic(m) => write!(f, "bad frame magic: {m:?}"),
            WireError::UnsupportedVersion(v) => write!(f, "unsupported frame version: {v}"),
            WireError::TruncatedPayload {
                expected_min,
                actual,
            } => write!(
                f,
                "truncated frame: header requires at least {expected_min} bytes, got {actual}"
            ),
            WireError::InvalidTableNameUtf8(e) => write!(f, "invalid UTF-8 table name: {e}"),
            WireError::Encode(s) => write!(f, "wire encode error: {s}"),
            WireError::Decode(s) => write!(f, "wire decode error: {s}"),
        }
    }
}

impl std::error::Error for WireError {}

/// Per-frame envelope metadata encoded in the `metadata_msgpack` segment.
/// Serialized as a compact MessagePack array (`rmp_serde::to_vec`) to keep
/// framing overhead small.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameMetadata {
    pub producer_id: u32,
    pub seq: u64,
    pub ingest_ts_us: i64,
}

impl FrameMetadata {
    pub fn new(producer_id: u32, seq: u64, ingest_ts_us: i64) -> Self {
        Self {
            producer_id,
            seq,
            ingest_ts_us,
        }
    }
}

/// Zero-copy view over a framed message buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BorrowedFrame<'a> {
    pub version: u16,
    pub flags: u16,
    pub table_name: &'a str,
    pub metadata_bytes: &'a [u8],
    pub row_bytes: &'a [u8],
}

impl<'a> BorrowedFrame<'a> {
    /// Parse a frame header and borrow the three payload segments without copying.
    pub fn parse(buf: &'a [u8]) -> Result<Self, WireError> {
        if buf.len() < FRAME_HEADER_LEN {
            return Err(WireError::FrameTooShort { len: buf.len() });
        }
        let magic: [u8; 4] = buf[0..4].try_into().unwrap();
        if magic != FRAME_MAGIC {
            return Err(WireError::BadMagic(magic));
        }
        let version = u16::from_le_bytes(buf[4..6].try_into().unwrap());
        if version != FRAME_VERSION {
            return Err(WireError::UnsupportedVersion(version));
        }
        let flags = u16::from_le_bytes(buf[6..8].try_into().unwrap());
        let table_name_len = u32::from_le_bytes(buf[8..12].try_into().unwrap()) as usize;
        let meta_len = u32::from_le_bytes(buf[12..16].try_into().unwrap()) as usize;

        let table_start = FRAME_HEADER_LEN;
        let meta_start = table_start
            .checked_add(table_name_len)
            .ok_or(WireError::TruncatedPayload {
                expected_min: usize::MAX,
                actual: buf.len(),
            })?;
        let row_start = meta_start
            .checked_add(meta_len)
            .ok_or(WireError::TruncatedPayload {
                expected_min: usize::MAX,
                actual: buf.len(),
            })?;

        if buf.len() < row_start {
            return Err(WireError::TruncatedPayload {
                expected_min: row_start,
                actual: buf.len(),
            });
        }

        let table_name = std::str::from_utf8(&buf[table_start..meta_start])
            .map_err(WireError::InvalidTableNameUtf8)?;
        let metadata_bytes = &buf[meta_start..row_start];
        let row_bytes = &buf[row_start..];

        Ok(Self {
            version,
            flags,
            table_name,
            metadata_bytes,
            row_bytes,
        })
    }

    pub fn decode_metadata(&self) -> Result<FrameMetadata, WireError> {
        rmp_serde::from_slice(self.metadata_bytes).map_err(|e| WireError::Decode(e.to_string()))
    }
}

/// Producer-side dynamic field value used to encode heterogeneous MessagePack maps
/// in arbitrary key order.
#[derive(Debug, Clone, PartialEq)]
pub enum WireValue<'a> {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f64),
    Str(&'a str),
    Bytes(&'a [u8]),
}

/// Encode a slice of `(key, value)` pairs as a MessagePack map in the exact order given.
pub fn encode_row_pairs(fields: &[(&str, WireValue<'_>)]) -> Result<Vec<u8>, WireError> {
    let mut out = Vec::with_capacity(fields.len() * 16 + 8);
    write_row_pairs(&mut out, fields)?;
    Ok(out)
}

/// Write a slice of `(key, value)` pairs as a MessagePack map into `out` using `rmp::encode`.
pub fn write_row_pairs(
    out: &mut Vec<u8>,
    fields: &[(&str, WireValue<'_>)],
) -> Result<(), WireError> {
    let map_len = u32::try_from(fields.len())
        .map_err(|_| WireError::Encode("too many fields in row".into()))?;
    rmp::encode::write_map_len(out, map_len).map_err(|e| WireError::Encode(e.to_string()))?;
    for (k, v) in fields {
        rmp::encode::write_str(out, k).map_err(|e| WireError::Encode(e.to_string()))?;
        match v {
            WireValue::Null => {
                rmp::encode::write_nil(out).map_err(|e| WireError::Encode(e.to_string()))?;
            }
            WireValue::Bool(b) => {
                rmp::encode::write_bool(out, *b).map_err(|e| WireError::Encode(e.to_string()))?;
            }
            WireValue::Int(n) => {
                rmp::encode::write_sint(out, *n).map_err(|e| WireError::Encode(e.to_string()))?;
            }
            WireValue::UInt(n) => {
                rmp::encode::write_uint(out, *n).map_err(|e| WireError::Encode(e.to_string()))?;
            }
            WireValue::Float(f) => {
                rmp::encode::write_f64(out, *f).map_err(|e| WireError::Encode(e.to_string()))?;
            }
            WireValue::Str(s) => {
                rmp::encode::write_str(out, s).map_err(|e| WireError::Encode(e.to_string()))?;
            }
            WireValue::Bytes(b) => {
                rmp::encode::write_bin(out, b).map_err(|e| WireError::Encode(e.to_string()))?;
            }
        }
    }
    Ok(())
}

/// Encode a complete framed message from pre-encoded row MessagePack bytes.
pub fn encode_frame_raw(
    table_name: &str,
    meta: &FrameMetadata,
    row_msgpack: &[u8],
) -> Result<Bytes, WireError> {
    let meta_bytes =
        rmp_serde::to_vec(meta).map_err(|e| WireError::Encode(e.to_string()))?;
    let table_len = u32::try_from(table_name.len())
        .map_err(|_| WireError::Encode("table name too long".into()))?;
    let meta_len = u32::try_from(meta_bytes.len())
        .map_err(|_| WireError::Encode("metadata too long".into()))?;

    let total_len = FRAME_HEADER_LEN + table_name.len() + meta_bytes.len() + row_msgpack.len();
    let mut buf = BytesMut::with_capacity(total_len);
    buf.put_slice(&FRAME_MAGIC);
    buf.put_u16_le(FRAME_VERSION);
    buf.put_u16_le(0); // flags
    buf.put_u32_le(table_len);
    buf.put_u32_le(meta_len);
    buf.put_slice(table_name.as_bytes());
    buf.put_slice(&meta_bytes);
    buf.put_slice(row_msgpack);
    Ok(buf.freeze())
}

/// Encode a framed message directly from `(key, WireValue)` pairs.
pub fn encode_frame_pairs(
    table_name: &str,
    meta: &FrameMetadata,
    fields: &[(&str, WireValue<'_>)],
) -> Result<Bytes, WireError> {
    let row = encode_row_pairs(fields)?;
    encode_frame_raw(table_name, meta, &row)
}

/// Encode any `serde::Serialize` struct/map as a named MessagePack map inside a frame.
pub fn encode_frame_struct<T: Serialize>(
    table_name: &str,
    meta: &FrameMetadata,
    row: &T,
) -> Result<(Bytes, usize), WireError> {
    let row_bytes =
        rmp_serde::to_vec_named(row).map_err(|e| WireError::Encode(e.to_string()))?;
    let row_len = row_bytes.len();
    let frame = encode_frame_raw(table_name, meta, &row_bytes)?;
    Ok((frame, row_len))
}
