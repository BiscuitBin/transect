#![forbid(unsafe_code)]

//! Packed little-endian binary row format with zero-copy validated column access.
//!
//! Layout (little-endian, no alignment padding):
//! - Header (16 bytes):
//!   - `0..2`: `magic: u16` (`0x4B37`)
//!   - `2..4`: `flags: u16` (`0`)
//!   - `4..8`: `schema_id: u32`
//!   - `8..10`: `column_count: u16`
//!   - `10..12`: `metadata_len: u16`
//!   - `12..16`: `total_len: u32`
//! - Metadata (`metadata_len` bytes)
//! - Tag table (`column_count` bytes):
//!   - 0 = Null, 1 = True, 2 = False, 3 = I64, 4 = F64, 5 = Timestamp(i64),
//!     6 = Utf8Str, 7 = Bytes
//! - Offset table (`4 * column_count` bytes): `u32` relative to start of values section
//! - Packed values:
//!   - Null/True/False: 0 bytes
//!   - I64/F64/Timestamp: 8 bytes LE
//!   - Utf8Str/Bytes: `u32` byte length LE followed by payload bytes

pub const MAGIC: u16 = 0x4B37;
pub const HEADER_LEN: usize = 16;

pub const TAG_NULL: u8 = 0;
pub const TAG_TRUE: u8 = 1;
pub const TAG_FALSE: u8 = 2;
pub const TAG_I64: u8 = 3;
pub const TAG_F64: u8 = 4;
pub const TAG_TIMESTAMP: u8 = 5;
pub const TAG_STR: u8 = 6;
pub const TAG_BYTES: u8 = 7;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowError {
    TruncatedHeader,
    InvalidMagic(u16),
    UnsupportedFlags(u16),
    LengthMismatch { header_total: usize, actual: usize },
    SectionsExceedTotal { needed: usize, total: usize },
    ColumnOutOfBounds { col: usize, count: usize },
    InvalidTag(u8),
    ValueOutOfBounds { offset: usize, len: usize, values_len: usize },
    InvalidUtf8,
    MetadataTooLong(usize),
    TooManyColumns { expected: usize },
    WrongColumnCount { expected: usize, written: usize },
    PayloadTooLarge(usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ValueRef<'a> {
    Null,
    Bool(bool),
    I64(i64),
    F64(f64),
    Timestamp(i64),
    Str(&'a str),
    Bytes(&'a [u8]),
}

#[derive(Debug, Clone, PartialEq)]
pub enum OwnedValue {
    Null,
    Bool(bool),
    I64(i64),
    F64(f64),
    Timestamp(i64),
    Str(String),
    Bytes(Vec<u8>),
}

#[derive(Debug, Clone, Copy)]
pub struct RowRef<'a> {
    buf: &'a [u8],
    schema_id: u32,
    col_count: u16,
    metadata_len: u16,
    tags_start: usize,
    offsets_start: usize,
    values_start: usize,
}

#[inline]
fn read_u16_le(slice: &[u8]) -> u16 {
    u16::from_le_bytes([slice[0], slice[1]])
}

#[inline]
fn read_u32_le(slice: &[u8]) -> u32 {
    u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]])
}

#[inline]
fn read_i64_le(slice: &[u8]) -> i64 {
    i64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ])
}

#[inline]
fn read_f64_le(slice: &[u8]) -> f64 {
    f64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ])
}

impl<'a> RowRef<'a> {
    #[inline]
    pub fn open(buf: &'a [u8]) -> Result<Self, RowError> {
        if buf.len() < HEADER_LEN {
            return Err(RowError::TruncatedHeader);
        }
        let magic = read_u16_le(&buf[0..2]);
        if magic != MAGIC {
            return Err(RowError::InvalidMagic(magic));
        }
        let flags = read_u16_le(&buf[2..4]);
        if flags != 0 {
            return Err(RowError::UnsupportedFlags(flags));
        }
        let schema_id = read_u32_le(&buf[4..8]);
        let col_count = read_u16_le(&buf[8..10]);
        let metadata_len = read_u16_le(&buf[10..12]);
        let total_len = read_u32_le(&buf[12..16]) as usize;

        if total_len != buf.len() {
            return Err(RowError::LengthMismatch {
                header_total: total_len,
                actual: buf.len(),
            });
        }

        let tags_start = HEADER_LEN + metadata_len as usize;
        let offsets_start = tags_start + col_count as usize;
        let values_start = offsets_start + (col_count as usize) * 4;
        if values_start > total_len {
            return Err(RowError::SectionsExceedTotal {
                needed: values_start,
                total: total_len,
            });
        }

        Ok(Self {
            buf,
            schema_id,
            col_count,
            metadata_len,
            tags_start,
            offsets_start,
            values_start,
        })
    }

    #[inline]
    pub fn schema_id(&self) -> u32 {
        self.schema_id
    }

    #[inline]
    pub fn column_count(&self) -> usize {
        self.col_count as usize
    }

    #[inline]
    pub fn metadata(&self) -> &'a [u8] {
        &self.buf[HEADER_LEN..HEADER_LEN + self.metadata_len as usize]
    }

    #[inline]
    pub fn total_len(&self) -> usize {
        self.buf.len()
    }

    #[inline]
    pub fn read_col(&self, k: usize) -> Result<ValueRef<'a>, RowError> {
        let count = self.col_count as usize;
        if k >= count {
            return Err(RowError::ColumnOutOfBounds { col: k, count });
        }

        let tag = self.buf[self.tags_start + k];
        let off_pos = self.offsets_start + k * 4;
        let rel_off = read_u32_le(&self.buf[off_pos..off_pos + 4]) as usize;
        let values = &self.buf[self.values_start..];
        let values_len = values.len();

        match tag {
            TAG_NULL => {
                if rel_off > values_len {
                    return Err(RowError::ValueOutOfBounds {
                        offset: rel_off,
                        len: 0,
                        values_len,
                    });
                }
                Ok(ValueRef::Null)
            }
            TAG_TRUE => {
                if rel_off > values_len {
                    return Err(RowError::ValueOutOfBounds {
                        offset: rel_off,
                        len: 0,
                        values_len,
                    });
                }
                Ok(ValueRef::Bool(true))
            }
            TAG_FALSE => {
                if rel_off > values_len {
                    return Err(RowError::ValueOutOfBounds {
                        offset: rel_off,
                        len: 0,
                        values_len,
                    });
                }
                Ok(ValueRef::Bool(false))
            }
            TAG_I64 => {
                let end = rel_off.checked_add(8).ok_or(RowError::ValueOutOfBounds {
                    offset: rel_off,
                    len: 8,
                    values_len,
                })?;
                if end > values_len {
                    return Err(RowError::ValueOutOfBounds {
                        offset: rel_off,
                        len: 8,
                        values_len,
                    });
                }
                Ok(ValueRef::I64(read_i64_le(&values[rel_off..end])))
            }
            TAG_F64 => {
                let end = rel_off.checked_add(8).ok_or(RowError::ValueOutOfBounds {
                    offset: rel_off,
                    len: 8,
                    values_len,
                })?;
                if end > values_len {
                    return Err(RowError::ValueOutOfBounds {
                        offset: rel_off,
                        len: 8,
                        values_len,
                    });
                }
                Ok(ValueRef::F64(read_f64_le(&values[rel_off..end])))
            }
            TAG_TIMESTAMP => {
                let end = rel_off.checked_add(8).ok_or(RowError::ValueOutOfBounds {
                    offset: rel_off,
                    len: 8,
                    values_len,
                })?;
                if end > values_len {
                    return Err(RowError::ValueOutOfBounds {
                        offset: rel_off,
                        len: 8,
                        values_len,
                    });
                }
                Ok(ValueRef::Timestamp(read_i64_le(&values[rel_off..end])))
            }
            TAG_STR => {
                let len_end = rel_off.checked_add(4).ok_or(RowError::ValueOutOfBounds {
                    offset: rel_off,
                    len: 4,
                    values_len,
                })?;
                if len_end > values_len {
                    return Err(RowError::ValueOutOfBounds {
                        offset: rel_off,
                        len: 4,
                        values_len,
                    });
                }
                let byte_len = read_u32_le(&values[rel_off..len_end]) as usize;
                let end = len_end.checked_add(byte_len).ok_or(RowError::ValueOutOfBounds {
                    offset: len_end,
                    len: byte_len,
                    values_len,
                })?;
                if end > values_len {
                    return Err(RowError::ValueOutOfBounds {
                        offset: len_end,
                        len: byte_len,
                        values_len,
                    });
                }
                let s = std::str::from_utf8(&values[len_end..end])
                    .map_err(|_| RowError::InvalidUtf8)?;
                Ok(ValueRef::Str(s))
            }
            TAG_BYTES => {
                let len_end = rel_off.checked_add(4).ok_or(RowError::ValueOutOfBounds {
                    offset: rel_off,
                    len: 4,
                    values_len,
                })?;
                if len_end > values_len {
                    return Err(RowError::ValueOutOfBounds {
                        offset: rel_off,
                        len: 4,
                        values_len,
                    });
                }
                let byte_len = read_u32_le(&values[rel_off..len_end]) as usize;
                let end = len_end.checked_add(byte_len).ok_or(RowError::ValueOutOfBounds {
                    offset: len_end,
                    len: byte_len,
                    values_len,
                })?;
                if end > values_len {
                    return Err(RowError::ValueOutOfBounds {
                        offset: len_end,
                        len: byte_len,
                        values_len,
                    });
                }
                Ok(ValueRef::Bytes(&values[len_end..end]))
            }
            other => Err(RowError::InvalidTag(other)),
        }
    }
}

pub struct RowWriter<'a> {
    buf: &'a mut Vec<u8>,
    base_offset: usize,
    col_count: usize,
    next_col: usize,
    tags_start: usize,
    offsets_start: usize,
    values_start: usize,
}

impl<'a> RowWriter<'a> {
    /// Begins writing a row into `buf` after clearing it.
    /// Does zero heap allocations if `buf.capacity()` is already large enough.
    #[inline]
    pub fn begin(
        buf: &'a mut Vec<u8>,
        schema_id: u32,
        col_count: u16,
        metadata: &[u8],
    ) -> Result<Self, RowError> {
        buf.clear();
        Self::begin_appending(buf, schema_id, col_count, metadata)
    }

    /// Begins writing a row appended at the current end of `buf` (useful for packing
    /// many rows into a single slab without intermediate buffers).
    #[inline]
    pub fn begin_appending(
        buf: &'a mut Vec<u8>,
        schema_id: u32,
        col_count: u16,
        metadata: &[u8],
    ) -> Result<Self, RowError> {
        if metadata.len() > u16::MAX as usize {
            return Err(RowError::MetadataTooLong(metadata.len()));
        }
        let base_offset = buf.len();
        let meta_len = metadata.len() as u16;
        let tags_start = base_offset + HEADER_LEN + metadata.len();
        let offsets_start = tags_start + col_count as usize;
        let values_start = offsets_start + (col_count as usize) * 4;

        buf.extend_from_slice(&MAGIC.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes()); // flags
        buf.extend_from_slice(&schema_id.to_le_bytes());
        buf.extend_from_slice(&col_count.to_le_bytes());
        buf.extend_from_slice(&meta_len.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes()); // placeholder total_len
        buf.extend_from_slice(metadata);
        buf.resize(values_start, 0u8);

        Ok(Self {
            buf,
            base_offset,
            col_count: col_count as usize,
            next_col: 0,
            tags_start,
            offsets_start,
            values_start,
        })
    }

    #[inline]
    fn record_slot(&mut self, tag: u8) -> Result<(), RowError> {
        if self.next_col >= self.col_count {
            return Err(RowError::TooManyColumns {
                expected: self.col_count,
            });
        }
        let rel_off = self.buf.len() - self.values_start;
        let rel_off_u32 = u32::try_from(rel_off).map_err(|_| RowError::PayloadTooLarge(rel_off))?;
        let k = self.next_col;
        self.buf[self.tags_start + k] = tag;
        let off_pos = self.offsets_start + k * 4;
        self.buf[off_pos..off_pos + 4].copy_from_slice(&rel_off_u32.to_le_bytes());
        self.next_col += 1;
        Ok(())
    }

    #[inline]
    pub fn push_null(&mut self) -> Result<(), RowError> {
        self.record_slot(TAG_NULL)
    }

    #[inline]
    pub fn push_bool(&mut self, v: bool) -> Result<(), RowError> {
        self.record_slot(if v { TAG_TRUE } else { TAG_FALSE })
    }

    #[inline]
    pub fn push_i64(&mut self, v: i64) -> Result<(), RowError> {
        self.record_slot(TAG_I64)?;
        self.buf.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    #[inline]
    pub fn push_f64(&mut self, v: f64) -> Result<(), RowError> {
        self.record_slot(TAG_F64)?;
        self.buf.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    #[inline]
    pub fn push_timestamp(&mut self, v: i64) -> Result<(), RowError> {
        self.record_slot(TAG_TIMESTAMP)?;
        self.buf.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    #[inline]
    pub fn push_str(&mut self, s: &str) -> Result<(), RowError> {
        let len_u32 =
            u32::try_from(s.len()).map_err(|_| RowError::PayloadTooLarge(s.len()))?;
        self.record_slot(TAG_STR)?;
        self.buf.extend_from_slice(&len_u32.to_le_bytes());
        self.buf.extend_from_slice(s.as_bytes());
        Ok(())
    }

    #[inline]
    pub fn push_bytes(&mut self, bytes: &[u8]) -> Result<(), RowError> {
        let len_u32 =
            u32::try_from(bytes.len()).map_err(|_| RowError::PayloadTooLarge(bytes.len()))?;
        self.record_slot(TAG_BYTES)?;
        self.buf.extend_from_slice(&len_u32.to_le_bytes());
        self.buf.extend_from_slice(bytes);
        Ok(())
    }

    #[inline]
    pub fn push_owned(&mut self, val: &OwnedValue) -> Result<(), RowError> {
        match val {
            OwnedValue::Null => self.push_null(),
            OwnedValue::Bool(b) => self.push_bool(*b),
            OwnedValue::I64(v) => self.push_i64(*v),
            OwnedValue::F64(v) => self.push_f64(*v),
            OwnedValue::Timestamp(v) => self.push_timestamp(*v),
            OwnedValue::Str(s) => self.push_str(s),
            OwnedValue::Bytes(b) => self.push_bytes(b),
        }
    }

    #[inline]
    pub fn finish(self) -> Result<&'a [u8], RowError> {
        if self.next_col != self.col_count {
            return Err(RowError::WrongColumnCount {
                expected: self.col_count,
                written: self.next_col,
            });
        }
        let total = self.buf.len() - self.base_offset;
        let total_u32 = u32::try_from(total).map_err(|_| RowError::PayloadTooLarge(total))?;
        self.buf[self.base_offset + 12..self.base_offset + 16]
            .copy_from_slice(&total_u32.to_le_bytes());
        Ok(&self.buf[self.base_offset..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_all_types_with_metadata() {
        let mut buf = Vec::with_capacity(512);
        let meta = b"meta-v1";
        let mut w = RowWriter::begin(&mut buf, 42, 8, meta).unwrap();
        w.push_null().unwrap();
        w.push_bool(true).unwrap();
        w.push_bool(false).unwrap();
        w.push_i64(-9_876_543_210).unwrap();
        w.push_f64(3.141592653589793).unwrap();
        w.push_timestamp(1_735_430_000_123_456).unwrap();
        w.push_str("hello-utf8-λ").unwrap();
        w.push_bytes(&[0xde, 0xad, 0xbe, 0xef]).unwrap();
        let bytes = w.finish().unwrap();

        let row = RowRef::open(bytes).unwrap();
        assert_eq!(row.schema_id(), 42);
        assert_eq!(row.column_count(), 8);
        assert_eq!(row.metadata(), meta);
        assert_eq!(row.read_col(0).unwrap(), ValueRef::Null);
        assert_eq!(row.read_col(1).unwrap(), ValueRef::Bool(true));
        assert_eq!(row.read_col(2).unwrap(), ValueRef::Bool(false));
        assert_eq!(row.read_col(3).unwrap(), ValueRef::I64(-9_876_543_210));
        assert_eq!(row.read_col(4).unwrap(), ValueRef::F64(3.141592653589793));
        assert_eq!(
            row.read_col(5).unwrap(),
            ValueRef::Timestamp(1_735_430_000_123_456)
        );
        assert_eq!(row.read_col(6).unwrap(), ValueRef::Str("hello-utf8-λ"));
        assert_eq!(
            row.read_col(7).unwrap(),
            ValueRef::Bytes(&[0xde, 0xad, 0xbe, 0xef])
        );
        assert_eq!(
            row.read_col(8),
            Err(RowError::ColumnOutOfBounds { col: 8, count: 8 })
        );
    }

    #[test]
    fn rejects_corruption_and_invalid_utf8() {
        let mut buf = Vec::with_capacity(256);
        let mut w = RowWriter::begin(&mut buf, 1, 2, b"").unwrap();
        w.push_i64(7).unwrap();
        w.push_str("abcd").unwrap();
        w.finish().unwrap();

        // Bad magic
        let mut bad = buf.clone();
        bad[0] ^= 0xff;
        assert!(matches!(RowRef::open(&bad), Err(RowError::InvalidMagic(_))));

        // Bad total_len
        let mut bad = buf.clone();
        bad.push(0);
        assert!(matches!(
            RowRef::open(&bad),
            Err(RowError::LengthMismatch { .. })
        ));

        // Invalid tag
        let mut bad = buf.clone();
        bad[HEADER_LEN] = 99;
        let row = RowRef::open(&bad).unwrap();
        assert_eq!(row.read_col(0), Err(RowError::InvalidTag(99)));

        // Corrupt UTF-8 in string column
        let mut bad = buf.clone();
        let last = bad.len() - 1;
        bad[last] = 0xff;
        let row = RowRef::open(&bad).unwrap();
        assert_eq!(row.read_col(1), Err(RowError::InvalidUtf8));

        // Corrupt offset out of bounds
        let mut bad = buf.clone();
        let off_pos = HEADER_LEN + 2; // col 0 offset
        bad[off_pos..off_pos + 4].copy_from_slice(&9999u32.to_le_bytes());
        let row = RowRef::open(&bad).unwrap();
        assert!(matches!(
            row.read_col(0),
            Err(RowError::ValueOutOfBounds { .. })
        ));
    }

    #[test]
    fn max_u16_columns_65535() {
        let cols: u16 = u16::MAX;
        let mut buf = Vec::with_capacity(1024 * 1024);
        let mut w = RowWriter::begin(&mut buf, 9, cols, b"").unwrap();
        for i in 0..cols as usize {
            if i == cols as usize - 1 {
                w.push_i64(123_456_789).unwrap();
            } else {
                w.push_null().unwrap();
            }
        }
        let bytes = w.finish().unwrap();
        let row = RowRef::open(bytes).unwrap();
        assert_eq!(row.column_count(), 65_535);
        assert_eq!(row.read_col(0).unwrap(), ValueRef::Null);
        assert_eq!(row.read_col(65_534).unwrap(), ValueRef::I64(123_456_789));
    }
}
