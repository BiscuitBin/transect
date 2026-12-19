//! Zero-copy MessagePack row scanner using `rmp-serde` (and low-level `rmp` comparison).
//!
//! `BorrowedRow<'a>` deserializes MessagePack maps via `rmp_serde::from_slice`,
//! borrowing every map key as `&'a str` and every string/binary/ext value as `&'a str`
//! or `&'a [u8]` directly from the message buffer.
//!
//! MessagePack standard Timestamp (`ext` type `-1`, 32/64/96-bit) is decoded into
//! `BorrowedValue::TimestampMicros(i64)`. Other `ext` tags are borrowed zero-copy as
//! `BorrowedValue::Ext { tag, data }`.

use rmp_serde::decode::ReadSlice;
use serde::de::{self, Deserialize, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use std::fmt;

/// A single MessagePack value borrowed from the input slice where possible.
#[derive(Debug, Clone, PartialEq)]
pub enum BorrowedValue<'a> {
    Null,
    Bool(bool),
    Int64(i64),
    UInt64(u64),
    Float64(f64),
    Str(&'a str),
    Bytes(&'a [u8]),
    /// MessagePack standard Timestamp extension (`ext` type `-1`), converted to UTC
    /// microseconds since Unix epoch (matching DuckDB `TIMESTAMP` precision).
    TimestampMicros(i64),
    /// Non-timestamp (or malformed timestamp) MessagePack `ext` value, with payload
    /// borrowed zero-copy from the frame buffer.
    Ext { tag: i8, data: &'a [u8] },
    /// Nested MessagePack arrays or maps cannot be borrowed as a flat primitive slice
    /// via serde without allocating; they are serialized as JSON text (explicitly allocating).
    NestedJson(String),
}

/// Zero-copy deserialized view of a single MessagePack map row.
#[derive(Debug, Clone, PartialEq)]
pub struct BorrowedRow<'a> {
    pub fields: Vec<(&'a str, BorrowedValue<'a>)>,
}

impl<'a> BorrowedRow<'a> {
    /// Deserialize a MessagePack map directly from `slice`, borrowing all keys,
    /// string values, binary values, and ext payloads from `slice`.
    /// Rejects any trailing bytes after the map (E8).
    pub fn from_slice(slice: &'a [u8]) -> Result<Self, rmp_serde::decode::Error> {
        let mut de = rmp_serde::Deserializer::from_read_ref(slice);
        let row = BorrowedRow::deserialize(&mut de)?;
        ensure_eof(&mut de)?;
        Ok(row)
    }
}

/// Verifies that `de` has zero unread bytes remaining.
/// `rmp_serde::Deserializer<ReadRefReader<'de, [u8]>>` does not expose `into_inner()`,
/// so we probe the next marker via `deserialize_any` with a visitor that rejects every type
/// without advancing further: `InvalidMarkerRead(UnexpectedEof)` occurs iff 0 bytes remain.
fn ensure_eof<'de, R>(
    de: &mut rmp_serde::Deserializer<R>,
) -> Result<(), rmp_serde::decode::Error>
where
    R: ReadSlice<'de>,
{
    struct ExpectEofVisitor;
    impl<'de> Visitor<'de> for ExpectEofVisitor {
        type Value = ();
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("end of MessagePack row buffer")
        }
    }
    match de.deserialize_any(ExpectEofVisitor) {
        Err(rmp_serde::decode::Error::InvalidMarkerRead(e))
            if e.kind() == std::io::ErrorKind::UnexpectedEof =>
        {
            Ok(())
        }
        _ => Err(rmp_serde::decode::Error::Uncategorized(
            "trailing bytes after MessagePack map".to_owned(),
        )),
    }
}

/// Wrapper that strictly requires `visit_borrowed_str` for map keys.
/// Deliberately does NOT implement `visit_str`, `visit_string`, or `visit_borrowed_bytes`,
/// so any copy or invalid-UTF-8 fallback fails loudly instead of silently allocating.
struct StrictBorrowedKey<'a>(&'a str);

impl<'de> Deserialize<'de> for StrictBorrowedKey<'de> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct KeyVisitor;
        impl<'de> Visitor<'de> for KeyVisitor {
            type Value = StrictBorrowedKey<'de>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a borrowed UTF-8 MessagePack map key")
            }

            fn visit_borrowed_str<E>(self, v: &'de str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(StrictBorrowedKey(v))
            }
        }
        deserializer.deserialize_str(KeyVisitor)
    }
}

/// Wrapper that strictly requires `visit_borrowed_bytes` (used for zero-copy ext payloads).
struct StrictBorrowedBytes<'a>(&'a [u8]);

impl<'de> Deserialize<'de> for StrictBorrowedBytes<'de> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct BytesVisitor;
        impl<'de> Visitor<'de> for BytesVisitor {
            type Value = StrictBorrowedBytes<'de>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("borrowed bytes")
            }

            fn visit_borrowed_bytes<E>(self, v: &'de [u8]) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(StrictBorrowedBytes(v))
            }
        }
        deserializer.deserialize_bytes(BytesVisitor)
    }
}

/// Decode a MessagePack `ext` `(tag, data)` pair.
/// Standard Timestamp (`tag == -1`) in 32-bit, 64-bit, or 96-bit format is converted
/// to UTC microseconds since epoch; any other tag or out-of-spec length is preserved
/// zero-copy as `BorrowedValue::Ext`.
pub fn decode_ext_value<'a>(tag: i8, data: &'a [u8]) -> BorrowedValue<'a> {
    if tag == -1 {
        match data.len() {
            // timestamp 32: 32-bit unsigned seconds
            4 => {
                let sec = u32::from_be_bytes([data[0], data[1], data[2], data[3]]) as i64;
                if let Some(us) = sec.checked_mul(1_000_000) {
                    return BorrowedValue::TimestampMicros(us);
                }
            }
            // timestamp 64: top 30 bits nanoseconds, low 34 bits unsigned seconds
            8 => {
                let raw = u64::from_be_bytes(data.try_into().unwrap());
                let nsec = (raw >> 34) as u32;
                let sec = (raw & 0x0000_0003_ffff_ffff) as i64;
                if nsec < 1_000_000_000 {
                    if let Some(us) = sec
                        .checked_mul(1_000_000)
                        .and_then(|s| s.checked_add(i64::from(nsec / 1_000)))
                    {
                        return BorrowedValue::TimestampMicros(us);
                    }
                }
            }
            // timestamp 96: 32-bit unsigned nanoseconds + 64-bit signed seconds
            12 => {
                let nsec = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                let sec = i64::from_be_bytes(data[4..12].try_into().unwrap());
                if nsec < 1_000_000_000 {
                    if let Some(us) = sec
                        .checked_mul(1_000_000)
                        .and_then(|s| s.checked_add(i64::from(nsec / 1_000)))
                    {
                        return BorrowedValue::TimestampMicros(us);
                    }
                }
            }
            _ => {}
        }
    }
    BorrowedValue::Ext { tag, data }
}

struct BorrowedValueVisitor;

impl<'de> Visitor<'de> for BorrowedValueVisitor {
    type Value = BorrowedValue<'de>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a MessagePack value")
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(BorrowedValue::Null)
    }

    fn visit_none<E>(self) -> Result<Self::Value, E> {
        Ok(BorrowedValue::Null)
    }

    fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
        Ok(BorrowedValue::Bool(v))
    }

    fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
        Ok(BorrowedValue::Int64(v))
    }

    fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
        if v <= i64::MAX as u64 {
            Ok(BorrowedValue::Int64(v as i64))
        } else {
            Ok(BorrowedValue::UInt64(v))
        }
    }

    fn visit_f32<E>(self, v: f32) -> Result<Self::Value, E> {
        Ok(BorrowedValue::Float64(f64::from(v)))
    }

    fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E> {
        Ok(BorrowedValue::Float64(v))
    }

    /// Zero-copy UTF-8 string borrow. Notice we intentionally omit `visit_str` and
    /// `visit_string` so `rmp-serde` cannot silently fall back to copying.
    fn visit_borrowed_str<E>(self, v: &'de str) -> Result<Self::Value, E> {
        Ok(BorrowedValue::Str(v))
    }

    /// Zero-copy binary slice borrow. Note: in `rmp-serde 1.3.1`, a MessagePack `str`
    /// marker containing invalid UTF-8 bytes also falls back to `visit_borrowed_bytes`.
    fn visit_borrowed_bytes<E>(self, v: &'de [u8]) -> Result<Self::Value, E> {
        Ok(BorrowedValue::Bytes(v))
    }

    /// `rmp-serde` decodes MessagePack `ext` markers by invoking `visit_newtype_struct`
    /// with an `ExtDeserializer` that yields a 2-element sequence `(tag: i8, data: &[u8])`.
    fn visit_newtype_struct<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ExtTupleVisitor;
        impl<'de> Visitor<'de> for ExtTupleVisitor {
            type Value = (i8, &'de [u8]);

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a MessagePack ext (tag, borrowed bytes) pair")
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let tag: i8 = seq
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(0, &self))?;
                let StrictBorrowedBytes(data) = seq
                    .next_element::<StrictBorrowedBytes<'de>>()?
                    .ok_or_else(|| de::Error::invalid_length(1, &self))?;
                Ok((tag, data))
            }
        }
        let (tag, data) = deserializer.deserialize_any(ExtTupleVisitor)?;
        Ok(decode_ext_value(tag, data))
    }

    fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0));
        while let Some(v) = seq.next_element::<serde_json::Value>()? {
            items.push(v);
        }
        let s = serde_json::to_string(&items).map_err(de::Error::custom)?;
        Ok(BorrowedValue::NestedJson(s))
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut obj = serde_json::Map::with_capacity(map.size_hint().unwrap_or(0));
        while let Some((k, v)) = map.next_entry::<String, serde_json::Value>()? {
            obj.insert(k, v);
        }
        let s = serde_json::to_string(&obj).map_err(de::Error::custom)?;
        Ok(BorrowedValue::NestedJson(s))
    }
}

impl<'de> Deserialize<'de> for BorrowedValue<'de> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_any(BorrowedValueVisitor)
    }
}

impl<'de> Deserialize<'de> for BorrowedRow<'de> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct RowVisitor;
        impl<'de> Visitor<'de> for RowVisitor {
            type Value = BorrowedRow<'de>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a MessagePack map representing a row")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut fields = Vec::with_capacity(map.size_hint().unwrap_or(8));
                while let Some((StrictBorrowedKey(k), v)) =
                    map.next_entry::<StrictBorrowedKey<'de>, BorrowedValue<'de>>()?
                {
                    fields.push((k, v));
                }
                Ok(BorrowedRow { fields })
            }
        }
        deserializer.deserialize_map(RowVisitor)
    }
}

/// Stream `(key, BorrowedValue)` entries directly from a MessagePack map slice into `cb`
/// using `rmp_serde` with zero intermediate `Vec` allocation.
///
/// WARNING: Streaming directly into Arrow builders is NOT atomic if a mid-row error occurs
/// (see finding A1). Use `BorrowedRow::from_slice` + validation for atomic ingestion; this
/// helper is retained to benchmark the exact cost of atomic vs streaming ingestion.
pub fn visit_row_fields<'de, F, E>(slice: &'de [u8], cb: F) -> Result<(), ScanError<E>>
where
    F: FnMut(&'de str, BorrowedValue<'de>) -> Result<(), E>,
{
    let mut de = rmp_serde::Deserializer::from_read_ref(slice);
    let mut err_slot: Option<E> = None;
    let seed = StreamingRowSeed {
        cb,
        err_slot: &mut err_slot,
    };
    match seed.deserialize(&mut de) {
        Ok(()) => {
            if let Some(e) = err_slot {
                return Err(ScanError::Callback(e));
            }
            ensure_eof(&mut de).map_err(ScanError::Decode)
        }
        Err(de_err) => {
            if let Some(e) = err_slot {
                Err(ScanError::Callback(e))
            } else {
                Err(ScanError::Decode(de_err))
            }
        }
    }
}

#[derive(Debug)]
pub enum ScanError<E> {
    Decode(rmp_serde::decode::Error),
    Callback(E),
}

impl<E: fmt::Display> fmt::Display for ScanError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScanError::Decode(e) => write!(f, "msgpack decode error: {e}"),
            ScanError::Callback(e) => write!(f, "{e}"),
        }
    }
}

impl<E: fmt::Display + fmt::Debug> std::error::Error for ScanError<E> {}

struct StreamingRowSeed<'e, F, E> {
    cb: F,
    err_slot: &'e mut Option<E>,
}

impl<'de, 'e, F, E> DeserializeSeed<'de> for StreamingRowSeed<'e, F, E>
where
    F: FnMut(&'de str, BorrowedValue<'de>) -> Result<(), E>,
{
    type Value = ();

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct StreamingVisitor<'e, F, E> {
            cb: F,
            err_slot: &'e mut Option<E>,
        }

        impl<'de, 'e, F, E> Visitor<'de> for StreamingVisitor<'e, F, E>
        where
            F: FnMut(&'de str, BorrowedValue<'de>) -> Result<(), E>,
        {
            type Value = ();

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a MessagePack map representing a row")
            }

            fn visit_map<A>(mut self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                while let Some((StrictBorrowedKey(k), v)) =
                    map.next_entry::<StrictBorrowedKey<'de>, BorrowedValue<'de>>()?
                {
                    if let Err(e) = (self.cb)(k, v) {
                        *self.err_slot = Some(e);
                        return Err(de::Error::custom("callback error"));
                    }
                }
                Ok(())
            }
        }

        deserializer.deserialize_map(StreamingVisitor {
            cb: self.cb,
            err_slot: self.err_slot,
        })
    }
}

/// Low-level `rmp::decode` zero-copy scanner for flat MessagePack maps.
/// Unlike `rmp-serde`, this inspects raw MessagePack markers directly so an invalid-UTF-8
/// `str` marker is unambiguously rejected with `RmpScanError::InvalidUtf8` rather than
/// silently coerced to `Bytes`.
#[derive(Debug)]
pub enum RmpScanError {
    NotAMap(rmp::Marker),
    InvalidMarker(String),
    UnexpectedEof,
    TrailingBytes(usize),
    InvalidUtf8(std::str::Utf8Error),
    UnsupportedMarker(rmp::Marker),
}

impl fmt::Display for RmpScanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for RmpScanError {}

pub fn scan_row_rmp<'a>(mut slice: &'a [u8]) -> Result<BorrowedRow<'a>, RmpScanError> {
    let map_len = read_map_len(&mut slice)?;
    let mut fields = Vec::with_capacity(map_len);
    for _ in 0..map_len {
        let key = read_str_borrowed(&mut slice)?;
        let val = read_val_borrowed(&mut slice)?;
        fields.push((key, val));
    }
    if !slice.is_empty() {
        return Err(RmpScanError::TrailingBytes(slice.len()));
    }
    Ok(BorrowedRow { fields })
}

fn take_bytes<'a>(slice: &mut &'a [u8], n: usize) -> Result<&'a [u8], RmpScanError> {
    if slice.len() < n {
        return Err(RmpScanError::UnexpectedEof);
    }
    let (head, tail) = slice.split_at(n);
    *slice = tail;
    Ok(head)
}

fn read_map_len(slice: &mut &[u8]) -> Result<usize, RmpScanError> {
    let marker = rmp::decode::read_marker(slice)
        .map_err(|e| RmpScanError::InvalidMarker(format!("{e:?}")))?;
    match marker {
        rmp::Marker::FixMap(n) => Ok(usize::from(n)),
        rmp::Marker::Map16 => {
            let b = take_bytes(slice, 2)?;
            Ok(usize::from(u16::from_be_bytes([b[0], b[1]])))
        }
        rmp::Marker::Map32 => {
            let b = take_bytes(slice, 4)?;
            Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
        }
        other => Err(RmpScanError::NotAMap(other)),
    }
}

fn read_str_borrowed<'a>(slice: &mut &'a [u8]) -> Result<&'a str, RmpScanError> {
    let marker = rmp::decode::read_marker(slice)
        .map_err(|e| RmpScanError::InvalidMarker(format!("{e:?}")))?;
    let len = match marker {
        rmp::Marker::FixStr(n) => usize::from(n),
        rmp::Marker::Str8 => usize::from(take_bytes(slice, 1)?[0]),
        rmp::Marker::Str16 => {
            let b = take_bytes(slice, 2)?;
            usize::from(u16::from_be_bytes([b[0], b[1]]))
        }
        rmp::Marker::Str32 => {
            let b = take_bytes(slice, 4)?;
            u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize
        }
        other => return Err(RmpScanError::UnsupportedMarker(other)),
    };
    let raw = take_bytes(slice, len)?;
    std::str::from_utf8(raw).map_err(RmpScanError::InvalidUtf8)
}

fn read_val_borrowed<'a>(slice: &mut &'a [u8]) -> Result<BorrowedValue<'a>, RmpScanError> {
    let marker = rmp::decode::read_marker(slice)
        .map_err(|e| RmpScanError::InvalidMarker(format!("{e:?}")))?;
    match marker {
        rmp::Marker::Null => Ok(BorrowedValue::Null),
        rmp::Marker::False => Ok(BorrowedValue::Bool(false)),
        rmp::Marker::True => Ok(BorrowedValue::Bool(true)),
        rmp::Marker::FixPos(v) => Ok(BorrowedValue::Int64(i64::from(v))),
        rmp::Marker::FixNeg(v) => Ok(BorrowedValue::Int64(i64::from(v))),
        rmp::Marker::U8 => Ok(BorrowedValue::Int64(i64::from(take_bytes(slice, 1)?[0]))),
        rmp::Marker::U16 => {
            let b = take_bytes(slice, 2)?;
            Ok(BorrowedValue::Int64(i64::from(u16::from_be_bytes([b[0], b[1]]))))
        }
        rmp::Marker::U32 => {
            let b = take_bytes(slice, 4)?;
            Ok(BorrowedValue::Int64(i64::from(u32::from_be_bytes([
                b[0], b[1], b[2], b[3],
            ]))))
        }
        rmp::Marker::U64 => {
            let b = take_bytes(slice, 8)?;
            let v = u64::from_be_bytes(b.try_into().unwrap());
            if v <= i64::MAX as u64 {
                Ok(BorrowedValue::Int64(v as i64))
            } else {
                Ok(BorrowedValue::UInt64(v))
            }
        }
        rmp::Marker::I8 => Ok(BorrowedValue::Int64(i64::from(
            take_bytes(slice, 1)?[0] as i8,
        ))),
        rmp::Marker::I16 => {
            let b = take_bytes(slice, 2)?;
            Ok(BorrowedValue::Int64(i64::from(i16::from_be_bytes([b[0], b[1]]))))
        }
        rmp::Marker::I32 => {
            let b = take_bytes(slice, 4)?;
            Ok(BorrowedValue::Int64(i64::from(i32::from_be_bytes([
                b[0], b[1], b[2], b[3],
            ]))))
        }
        rmp::Marker::I64 => {
            let b = take_bytes(slice, 8)?;
            Ok(BorrowedValue::Int64(i64::from_be_bytes(b.try_into().unwrap())))
        }
        rmp::Marker::F32 => {
            let b = take_bytes(slice, 4)?;
            Ok(BorrowedValue::Float64(f64::from(f32::from_be_bytes(
                b.try_into().unwrap(),
            ))))
        }
        rmp::Marker::F64 => {
            let b = take_bytes(slice, 8)?;
            Ok(BorrowedValue::Float64(f64::from_be_bytes(
                b.try_into().unwrap(),
            )))
        }
        rmp::Marker::FixStr(n) => {
            let raw = take_bytes(slice, usize::from(n))?;
            Ok(BorrowedValue::Str(
                std::str::from_utf8(raw).map_err(RmpScanError::InvalidUtf8)?,
            ))
        }
        rmp::Marker::Str8 => {
            let len = usize::from(take_bytes(slice, 1)?[0]);
            let raw = take_bytes(slice, len)?;
            Ok(BorrowedValue::Str(
                std::str::from_utf8(raw).map_err(RmpScanError::InvalidUtf8)?,
            ))
        }
        rmp::Marker::Str16 => {
            let b = take_bytes(slice, 2)?;
            let len = usize::from(u16::from_be_bytes([b[0], b[1]]));
            let raw = take_bytes(slice, len)?;
            Ok(BorrowedValue::Str(
                std::str::from_utf8(raw).map_err(RmpScanError::InvalidUtf8)?,
            ))
        }
        rmp::Marker::Str32 => {
            let b = take_bytes(slice, 4)?;
            let len = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize;
            let raw = take_bytes(slice, len)?;
            Ok(BorrowedValue::Str(
                std::str::from_utf8(raw).map_err(RmpScanError::InvalidUtf8)?,
            ))
        }
        rmp::Marker::Bin8 => {
            let len = usize::from(take_bytes(slice, 1)?[0]);
            Ok(BorrowedValue::Bytes(take_bytes(slice, len)?))
        }
        rmp::Marker::Bin16 => {
            let b = take_bytes(slice, 2)?;
            let len = usize::from(u16::from_be_bytes([b[0], b[1]]));
            Ok(BorrowedValue::Bytes(take_bytes(slice, len)?))
        }
        rmp::Marker::Bin32 => {
            let b = take_bytes(slice, 4)?;
            let len = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize;
            Ok(BorrowedValue::Bytes(take_bytes(slice, len)?))
        }
        rmp::Marker::FixExt1 => read_ext_borrowed(slice, 1),
        rmp::Marker::FixExt2 => read_ext_borrowed(slice, 2),
        rmp::Marker::FixExt4 => read_ext_borrowed(slice, 4),
        rmp::Marker::FixExt8 => read_ext_borrowed(slice, 8),
        rmp::Marker::FixExt16 => read_ext_borrowed(slice, 16),
        rmp::Marker::Ext8 => {
            let len = usize::from(take_bytes(slice, 1)?[0]);
            read_ext_borrowed(slice, len)
        }
        rmp::Marker::Ext16 => {
            let b = take_bytes(slice, 2)?;
            let len = usize::from(u16::from_be_bytes([b[0], b[1]]));
            read_ext_borrowed(slice, len)
        }
        rmp::Marker::Ext32 => {
            let b = take_bytes(slice, 4)?;
            let len = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize;
            read_ext_borrowed(slice, len)
        }
        other => Err(RmpScanError::UnsupportedMarker(other)),
    }
}

fn read_ext_borrowed<'a>(slice: &mut &'a [u8], len: usize) -> Result<BorrowedValue<'a>, RmpScanError> {
    let tag = take_bytes(slice, 1)?[0] as i8;
    let data = take_bytes(slice, len)?;
    Ok(decode_ext_value(tag, data))
}

/// Suppress unused import warning on `ReadSlice` while keeping it documented.
const _: fn() = || {
    fn _assert_slice_reader<'de, R: ReadSlice<'de>>() {}
};
