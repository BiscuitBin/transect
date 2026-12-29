use duckdb::arrow::array::{
    Array, ArrayRef, BooleanBuilder, Float64Builder, Int64Builder, NullArray, StringBuilder,
};
use duckdb::arrow::datatypes::{DataType, Field, Schema};
use duckdb::arrow::record_batch::RecordBatch;
use rmp::Marker;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IngestError {
    UnexpectedEof,
    ExpectedMap(u8),
    ExpectedStringKey(u8),
    InvalidUtf8,
    UnsupportedMarker(u8),
    IntegerOutOfRange(u64),
    TrailingBytes(usize),
    DuplicateKey(String),
    TypeMismatch {
        column: String,
        expected: &'static str,
        got: &'static str,
    },
    EmptyBatch,
    Arrow(String),
}

impl fmt::Display for IngestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => write!(f, "unexpected end of MessagePack buffer"),
            Self::ExpectedMap(m) => write!(f, "expected MessagePack map marker, got 0x{m:02x}"),
            Self::ExpectedStringKey(m) => write!(f, "expected string map key, got marker 0x{m:02x}"),
            Self::InvalidUtf8 => write!(f, "invalid UTF-8 in MessagePack string"),
            Self::UnsupportedMarker(m) => write!(f, "unsupported MessagePack value marker 0x{m:02x}"),
            Self::IntegerOutOfRange(v) => write!(f, "unsigned integer {v} exceeds i64::MAX"),
            Self::TrailingBytes(n) => write!(f, "{n} trailing bytes after MessagePack map"),
            Self::DuplicateKey(k) => write!(f, "duplicate key in row: {k}"),
            Self::TypeMismatch {
                column,
                expected,
                got,
            } => write!(
                f,
                "type mismatch for column '{column}': expected {expected}, got {got}"
            ),
            Self::EmptyBatch => write!(f, "cannot finish batch with zero rows"),
            Self::Arrow(msg) => write!(f, "arrow error: {msg}"),
        }
    }
}

impl std::error::Error for IngestError {}

#[derive(Debug, Clone, Copy)]
enum ParsedValSpan {
    Null,
    Bool(bool),
    Int64(i64),
    Float64(f64),
    /// Validated UTF-8 byte range `(start, end)` within the current row buffer.
    Utf8(usize, usize),
}

impl ParsedValSpan {
    #[inline]
    fn type_name(&self) -> &'static str {
        match self {
            Self::Null => "Null",
            Self::Bool(_) => "Boolean",
            Self::Int64(_) => "Int64",
            Self::Float64(_) => "Float64",
            Self::Utf8(_, _) => "Utf8",
        }
    }
}

enum ColumnBuilder {
    NullOnly,
    Int64(Int64Builder),
    Float64(Float64Builder),
    Bool(BooleanBuilder),
    Utf8(StringBuilder),
}

impl ColumnBuilder {
    #[inline]
    fn type_name(&self) -> &'static str {
        match self {
            Self::NullOnly => "NullOnly",
            Self::Int64(_) => "Int64",
            Self::Float64(_) => "Float64",
            Self::Bool(_) => "Boolean",
            Self::Utf8(_) => "Utf8",
        }
    }

    #[inline]
    fn matches(&self, val: &ParsedValSpan) -> bool {
        match (self, val) {
            (_, ParsedValSpan::Null) | (Self::NullOnly, _) => true,
            (Self::Int64(_), ParsedValSpan::Int64(_)) => true,
            (Self::Float64(_), ParsedValSpan::Float64(_)) => true,
            (Self::Bool(_), ParsedValSpan::Bool(_)) => true,
            (Self::Utf8(_), ParsedValSpan::Utf8(_, _)) => true,
            _ => false,
        }
    }

    fn from_val(val: &ParsedValSpan) -> Self {
        match val {
            ParsedValSpan::Null => Self::NullOnly,
            ParsedValSpan::Int64(_) => Self::Int64(Int64Builder::new()),
            ParsedValSpan::Float64(_) => Self::Float64(Float64Builder::new()),
            ParsedValSpan::Bool(_) => Self::Bool(BooleanBuilder::new()),
            ParsedValSpan::Utf8(_, _) => Self::Utf8(StringBuilder::new()),
        }
    }

    #[inline]
    fn append_nulls(&mut self, n: usize) {
        if n == 0 {
            return;
        }
        match self {
            Self::NullOnly => {}
            Self::Int64(b) => b.append_nulls(n),
            Self::Float64(b) => b.append_nulls(n),
            Self::Bool(b) => b.append_nulls(n),
            Self::Utf8(b) => b.append_nulls(n),
        }
    }

    #[inline]
    fn append_val(&mut self, val: ParsedValSpan, buf: &[u8], prior_rows: usize) {
        if matches!(self, Self::NullOnly) && !matches!(val, ParsedValSpan::Null) {
            *self = Self::from_val(&val);
            self.append_nulls(prior_rows);
        }
        match (self, val) {
            (Self::NullOnly, ParsedValSpan::Null) => {}
            (Self::Int64(b), ParsedValSpan::Int64(v)) => b.append_value(v),
            (Self::Int64(b), ParsedValSpan::Null) => b.append_null(),
            (Self::Float64(b), ParsedValSpan::Float64(v)) => b.append_value(v),
            (Self::Float64(b), ParsedValSpan::Null) => b.append_null(),
            (Self::Bool(b), ParsedValSpan::Bool(v)) => b.append_value(v),
            (Self::Bool(b), ParsedValSpan::Null) => b.append_null(),
            (Self::Utf8(b), ParsedValSpan::Utf8(start, end)) => {
                let s = std::str::from_utf8(&buf[start..end])
                    .expect("UTF-8 already verified in Phase 1");
                b.append_value(s);
            }
            (Self::Utf8(b), ParsedValSpan::Null) => b.append_null(),
            _ => unreachable!("type compatibility already verified in Phase 1"),
        }
    }

    fn finish(mut self, total_rows: usize) -> (DataType, ArrayRef) {
        match &mut self {
            Self::NullOnly => (DataType::Null, Arc::new(NullArray::new(total_rows))),
            Self::Int64(b) => (DataType::Int64, Arc::new(b.finish())),
            Self::Float64(b) => (DataType::Float64, Arc::new(b.finish())),
            Self::Bool(b) => (DataType::Boolean, Arc::new(b.finish())),
            Self::Utf8(b) => (DataType::Utf8, Arc::new(b.finish())),
        }
    }
}

struct ColumnSlot {
    name: String,
    builder: ColumnBuilder,
    filled_len: usize,
    last_seen_epoch: u64,
}

#[derive(Clone, Copy)]
enum ResolvedFieldSpan {
    Existing {
        idx: usize,
        val: ParsedValSpan,
    },
    New {
        key_start: usize,
        key_end: usize,
        val: ParsedValSpan,
    },
}

/// Zero-copy slice cursor over a MessagePack buffer using `rmp::Marker`.
struct MpCursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> MpCursor<'a> {
    #[inline]
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    #[inline]
    fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    #[inline]
    fn read_u8(&mut self) -> Result<u8, IngestError> {
        if self.pos >= self.buf.len() {
            return Err(IngestError::UnexpectedEof);
        }
        let b = self.buf[self.pos];
        self.pos += 1;
        Ok(b)
    }

    #[inline]
    fn read_span(&mut self, len: usize) -> Result<(usize, usize), IngestError> {
        let start = self.pos;
        let end = start.checked_add(len).ok_or(IngestError::UnexpectedEof)?;
        if end > self.buf.len() {
            return Err(IngestError::UnexpectedEof);
        }
        self.pos = end;
        Ok((start, end))
    }

    #[inline]
    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], IngestError> {
        let (start, end) = self.read_span(len)?;
        Ok(&self.buf[start..end])
    }

    #[inline]
    fn read_be_u16(&mut self) -> Result<u16, IngestError> {
        let s = self.read_slice(2)?;
        Ok(u16::from_be_bytes([s[0], s[1]]))
    }

    #[inline]
    fn read_be_u32(&mut self) -> Result<u32, IngestError> {
        let s = self.read_slice(4)?;
        Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }

    #[inline]
    fn read_be_u64(&mut self) -> Result<u64, IngestError> {
        let s = self.read_slice(8)?;
        Ok(u64::from_be_bytes([
            s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
        ]))
    }

    #[inline]
    fn read_map_len(&mut self) -> Result<usize, IngestError> {
        let raw = self.read_u8()?;
        match Marker::from_u8(raw) {
            Marker::FixMap(n) => Ok(n as usize),
            Marker::Map16 => Ok(self.read_be_u16()? as usize),
            Marker::Map32 => Ok(self.read_be_u32()? as usize),
            _ => Err(IngestError::ExpectedMap(raw)),
        }
    }

    #[inline]
    fn read_str_key(&mut self) -> Result<(&'a str, usize, usize), IngestError> {
        let raw = self.read_u8()?;
        let len = match Marker::from_u8(raw) {
            Marker::FixStr(n) => n as usize,
            Marker::Str8 => self.read_u8()? as usize,
            Marker::Str16 => self.read_be_u16()? as usize,
            Marker::Str32 => self.read_be_u32()? as usize,
            _ => return Err(IngestError::ExpectedStringKey(raw)),
        };
        let (start, end) = self.read_span(len)?;
        let s = std::str::from_utf8(&self.buf[start..end]).map_err(|_| IngestError::InvalidUtf8)?;
        Ok((s, start, end))
    }

    #[inline]
    fn read_value(&mut self) -> Result<ParsedValSpan, IngestError> {
        let raw = self.read_u8()?;
        match Marker::from_u8(raw) {
            Marker::Null => Ok(ParsedValSpan::Null),
            Marker::False => Ok(ParsedValSpan::Bool(false)),
            Marker::True => Ok(ParsedValSpan::Bool(true)),
            Marker::FixPos(v) => Ok(ParsedValSpan::Int64(v as i64)),
            Marker::FixNeg(v) => Ok(ParsedValSpan::Int64(v as i64)),
            Marker::U8 => Ok(ParsedValSpan::Int64(self.read_u8()? as i64)),
            Marker::U16 => Ok(ParsedValSpan::Int64(self.read_be_u16()? as i64)),
            Marker::U32 => Ok(ParsedValSpan::Int64(self.read_be_u32()? as i64)),
            Marker::U64 => {
                let v = self.read_be_u64()?;
                let signed = i64::try_from(v).map_err(|_| IngestError::IntegerOutOfRange(v))?;
                Ok(ParsedValSpan::Int64(signed))
            }
            Marker::I8 => Ok(ParsedValSpan::Int64(self.read_u8()? as i8 as i64)),
            Marker::I16 => Ok(ParsedValSpan::Int64(self.read_be_u16()? as i16 as i64)),
            Marker::I32 => Ok(ParsedValSpan::Int64(self.read_be_u32()? as i32 as i64)),
            Marker::I64 => Ok(ParsedValSpan::Int64(self.read_be_u64()? as i64)),
            Marker::F32 => Ok(ParsedValSpan::Float64(
                f32::from_bits(self.read_be_u32()?) as f64,
            )),
            Marker::F64 => Ok(ParsedValSpan::Float64(f64::from_bits(self.read_be_u64()?))),
            Marker::FixStr(n) => {
                let (start, end) = self.read_span(n as usize)?;
                let _ = std::str::from_utf8(&self.buf[start..end])
                    .map_err(|_| IngestError::InvalidUtf8)?;
                Ok(ParsedValSpan::Utf8(start, end))
            }
            Marker::Str8 => {
                let n = self.read_u8()? as usize;
                let (start, end) = self.read_span(n)?;
                let _ = std::str::from_utf8(&self.buf[start..end])
                    .map_err(|_| IngestError::InvalidUtf8)?;
                Ok(ParsedValSpan::Utf8(start, end))
            }
            Marker::Str16 => {
                let n = self.read_be_u16()? as usize;
                let (start, end) = self.read_span(n)?;
                let _ = std::str::from_utf8(&self.buf[start..end])
                    .map_err(|_| IngestError::InvalidUtf8)?;
                Ok(ParsedValSpan::Utf8(start, end))
            }
            Marker::Str32 => {
                let n = self.read_be_u32()? as usize;
                let (start, end) = self.read_span(n)?;
                let _ = std::str::from_utf8(&self.buf[start..end])
                    .map_err(|_| IngestError::InvalidUtf8)?;
                Ok(ParsedValSpan::Utf8(start, end))
            }
            _ => Err(IngestError::UnsupportedMarker(raw)),
        }
    }
}

pub struct DynamicBatchBuilder {
    columns: Vec<ColumnSlot>,
    col_index: HashMap<String, usize>,
    row_count: usize,
    row_epoch: u64,
    scratch: Vec<ResolvedFieldSpan>,
}

impl Default for DynamicBatchBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl DynamicBatchBuilder {
    pub fn new() -> Self {
        Self {
            columns: Vec::new(),
            col_index: HashMap::new(),
            row_count: 0,
            row_epoch: 0,
            scratch: Vec::with_capacity(16),
        }
    }

    pub fn row_count(&self) -> usize {
        self.row_count
    }

    pub fn column_count(&self) -> usize {
        self.columns.len()
    }

    /// Returns `(name, filled_len)` for every discovered column (used to verify
    /// whole-row atomicity in tests and controls).
    pub fn column_lengths(&self) -> Vec<(String, usize)> {
        self.columns
            .iter()
            .map(|c| (c.name.clone(), c.filled_len))
            .collect()
    }

    /// Validates an entire MessagePack map row BEFORE mutating any Arrow builder,
    /// then appends all fields with late null filling.
    pub fn push_msgpack_row(&mut self, buf: &[u8]) -> Result<(), IngestError> {
        let mut cur = MpCursor::new(buf);
        let map_len = cur.read_map_len()?;

        self.row_epoch = self.row_epoch.wrapping_add(1);
        let epoch = self.row_epoch;

        // Phase 1: parse and validate the ENTIRE row without mutating any Arrow builder.
        self.scratch.clear();
        if self.scratch.capacity() < map_len {
            self.scratch.reserve(map_len - self.scratch.capacity());
        }
        let mut new_keys_small: Vec<&str> = Vec::new();
        let mut new_keys_set: Option<HashSet<&str>> = None;

        for _ in 0..map_len {
            let (key, key_start, key_end) = cur.read_str_key()?;
            let val = cur.read_value()?;

            if let Some(&idx) = self.col_index.get(key) {
                let slot = &mut self.columns[idx];
                if slot.last_seen_epoch == epoch {
                    return Err(IngestError::DuplicateKey(key.to_owned()));
                }
                if !slot.builder.matches(&val) {
                    return Err(IngestError::TypeMismatch {
                        column: slot.name.clone(),
                        expected: slot.builder.type_name(),
                        got: val.type_name(),
                    });
                }
                slot.last_seen_epoch = epoch;
                self.scratch.push(ResolvedFieldSpan::Existing { idx, val });
            } else {
                if let Some(ref mut set) = new_keys_set {
                    if !set.insert(key) {
                        return Err(IngestError::DuplicateKey(key.to_owned()));
                    }
                } else {
                    if new_keys_small.contains(&key) {
                        return Err(IngestError::DuplicateKey(key.to_owned()));
                    }
                    new_keys_small.push(key);
                    if new_keys_small.len() > 16 {
                        let mut set = HashSet::with_capacity(map_len);
                        for &k in &new_keys_small {
                            set.insert(k);
                        }
                        new_keys_set = Some(set);
                    }
                }
                self.scratch.push(ResolvedFieldSpan::New {
                    key_start,
                    key_end,
                    val,
                });
            }
        }

        if cur.remaining() != 0 {
            return Err(IngestError::TrailingBytes(cur.remaining()));
        }

        // Phase 2: whole row validated; now mutate builders with late null filling.
        let cur_row = self.row_count;
        for i in 0..self.scratch.len() {
            match self.scratch[i] {
                ResolvedFieldSpan::Existing { idx, val } => {
                    let slot = &mut self.columns[idx];
                    let missing = cur_row - slot.filled_len;
                    if missing > 0 && !matches!(slot.builder, ColumnBuilder::NullOnly) {
                        slot.builder.append_nulls(missing);
                    }
                    slot.builder.append_val(val, buf, cur_row);
                    slot.filled_len = cur_row + 1;
                }
                ResolvedFieldSpan::New {
                    key_start,
                    key_end,
                    val,
                } => {
                    let key = std::str::from_utf8(&buf[key_start..key_end])
                        .expect("key UTF-8 already verified in Phase 1");
                    let mut builder = ColumnBuilder::from_val(&val);
                    if cur_row > 0 && !matches!(builder, ColumnBuilder::NullOnly) {
                        builder.append_nulls(cur_row);
                    }
                    builder.append_val(val, buf, cur_row);
                    let idx = self.columns.len();
                    let name = key.to_owned();
                    self.col_index.insert(name.clone(), idx);
                    self.columns.push(ColumnSlot {
                        name,
                        builder,
                        filled_len: cur_row + 1,
                        last_seen_epoch: epoch,
                    });
                }
            }
        }

        self.row_count += 1;
        Ok(())
    }

    pub fn finish(self) -> Result<RecordBatch, IngestError> {
        if self.row_count == 0 {
            return Err(IngestError::EmptyBatch);
        }
        let total_rows = self.row_count;
        let mut fields = Vec::with_capacity(self.columns.len());
        let mut arrays = Vec::with_capacity(self.columns.len());

        for mut slot in self.columns {
            let missing = total_rows - slot.filled_len;
            if missing > 0 {
                slot.builder.append_nulls(missing);
            }
            let (dt, arr) = slot.builder.finish(total_rows);
            debug_assert_eq!(arr.len(), total_rows);
            fields.push(Field::new(slot.name, dt, true));
            arrays.push(arr);
        }

        RecordBatch::try_new(Arc::new(Schema::new(fields)), arrays)
            .map_err(|e| IngestError::Arrow(e.to_string()))
    }
}

/// Computes exact logical data + validity bitmap bytes occupied by a RecordBatch
/// (contrasted with `RecordBatch::get_array_memory_size()`, which includes buffer capacity slack).
pub fn batch_logical_bytes(batch: &RecordBatch) -> usize {
    let mut total = 0usize;
    for col in batch.columns() {
        let data = col.to_data();
        for buf in data.buffers() {
            total += buf.len();
        }
        if let Some(nulls) = data.nulls() {
            total += nulls.validity().len();
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use duckdb::arrow::array::{BooleanArray, Float64Array, Int64Array, StringArray};
    use serde::Serialize;

    #[derive(Serialize)]
    struct SampleRow {
        a: i64,
        b: String,
        c: f64,
        d: bool,
    }

    #[test]
    fn late_null_fill_and_whole_row_atomicity() {
        let mut b = DynamicBatchBuilder::new();

        // Row 0: a, b, c, d
        let r0 = rmp_serde::to_vec_named(&SampleRow {
            a: 10,
            b: "hi".to_owned(),
            c: 1.5,
            d: true,
        })
        .unwrap();
        b.push_msgpack_row(&r0).unwrap();

        // Row 1: only "a" and a brand-new column "e"
        let mut r1 = Vec::new();
        rmp::encode::write_map_len(&mut r1, 2).unwrap();
        rmp::encode::write_str(&mut r1, "a").unwrap();
        rmp::encode::write_sint(&mut r1, 20).unwrap();
        rmp::encode::write_str(&mut r1, "e").unwrap();
        rmp::encode::write_sint(&mut r1, 99).unwrap();
        b.push_msgpack_row(&r1).unwrap();

        // Bad Row: valid "a" first, then type mismatch on "b" (integer instead of string)
        let mut bad = Vec::new();
        rmp::encode::write_map_len(&mut bad, 2).unwrap();
        rmp::encode::write_str(&mut bad, "a").unwrap();
        rmp::encode::write_sint(&mut bad, 30).unwrap();
        rmp::encode::write_str(&mut bad, "b").unwrap();
        rmp::encode::write_sint(&mut bad, 12345).unwrap();
        let err = b.push_msgpack_row(&bad).unwrap_err();
        assert!(matches!(err, IngestError::TypeMismatch { .. }));
        // Crucial: NO partial mutation occurred!
        assert_eq!(b.row_count(), 2);
        assert_eq!(
            b.column_lengths(),
            vec![
                ("a".to_owned(), 2),
                ("b".to_owned(), 1),
                ("c".to_owned(), 1),
                ("d".to_owned(), 1),
                ("e".to_owned(), 2),
            ]
        );

        // Row 2: "b" reappears (must late-fill null at row 1)
        let mut r2 = Vec::new();
        rmp::encode::write_map_len(&mut r2, 1).unwrap();
        rmp::encode::write_str(&mut r2, "b").unwrap();
        rmp::encode::write_str(&mut r2, "back").unwrap();
        b.push_msgpack_row(&r2).unwrap();

        let batch = b.finish().unwrap();
        assert_eq!(batch.num_rows(), 3);
        assert_eq!(batch.num_columns(), 5);

        let a = batch.column(0).as_any().downcast_ref::<Int64Array>().unwrap();
        assert_eq!(a.value(0), 10);
        assert_eq!(a.value(1), 20);
        assert!(a.is_null(2));

        let b_col = batch.column(1).as_any().downcast_ref::<StringArray>().unwrap();
        assert_eq!(b_col.value(0), "hi");
        assert!(b_col.is_null(1));
        assert_eq!(b_col.value(2), "back");

        let c = batch.column(2).as_any().downcast_ref::<Float64Array>().unwrap();
        assert_eq!(c.value(0), 1.5);
        assert!(c.is_null(1));
        assert!(c.is_null(2));

        let d = batch.column(3).as_any().downcast_ref::<BooleanArray>().unwrap();
        assert!(d.value(0));
        assert!(d.is_null(1));
        assert!(d.is_null(2));

        let e = batch.column(4).as_any().downcast_ref::<Int64Array>().unwrap();
        assert!(e.is_null(0));
        assert_eq!(e.value(1), 99);
        assert!(e.is_null(2));
    }
}
