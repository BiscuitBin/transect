//! Zero-copy MessagePack row scanner using `rmp-serde` (and low-level `rmp` comparison).
//!
//! `BorrowedRow<'a>` deserializes MessagePack maps via `rmp_serde::from_slice`,
//! borrowing every map key as `&'a str` and every string/binary value as `&'a str`
//! or `&'a [u8]` directly from the message buffer.
//!
//! For hot-path ingestion into `TableCompactor` without allocating a per-row `Vec`,
//! `visit_row_fields` uses `serde::de::DeserializeSeed` over `rmp_serde::Deserializer`
//! with the exact same zero-copy visitors.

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
    /// string values, and binary values from `slice`.
    pub fn from_slice(slice: &'a [u8]) -> Result<Self, rmp_serde::decode::Error> {
        rmp_serde::from_slice(slice)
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
    /// marker containing invalid UTF-8 bytes also falls back to `visit_borrowed_bytes`!
    fn visit_borrowed_bytes<E>(self, v: &'de [u8]) -> Result<Self::Value, E> {
        Ok(BorrowedValue::Bytes(v))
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
                Err(ScanError::Callback(e))
            } else {
                Ok(())
            }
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
        other => Err(RmpScanError::UnsupportedMarker(other)),
    }
}

/// Suppress unused import warning on `ReadSlice` while keeping it documented.
const _: fn() = || {
    fn _assert_slice_reader<'de, R: ReadSlice<'de>>() {}
};
