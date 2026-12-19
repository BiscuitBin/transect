use bytes::BytesMut;
use std::fmt;

/// Magic + version field (`u16` little-endian = `0x0152`, wire bytes `[0x52, 0x01]`, `'R'` v1).
pub const MAGIC_VERSION: u16 = 0x0152;

/// Fixed byte length of the RowTape header.
pub const HEADER_LEN: usize = 16;

/// Flag bit 0: frame uses Named Mode (inline UTF-8 column names before each value).
pub const FLAG_NAMED: u16 = 0x0001;

/// Flag bit 1: frame includes a `col_count * 4`-byte little-endian `u32` offset table for O(1) column access.
pub const FLAG_HAS_OFFSET_TABLE: u16 = 0x0002;

/// Mask of all valid flag bits in RowTape v1.
pub const FLAGS_VALID_MASK: u16 = FLAG_NAMED | FLAG_HAS_OFFSET_TABLE;

/// 1-byte type and null tag per column.
///
/// `Null`, `BoolTrue`, and `BoolFalse` consume 0 value payload bytes.
#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum TypeTag {
    Null = 0,
    BoolTrue = 1,
    BoolFalse = 2,
    I64 = 3,
    F64 = 4,
    TimestampUs = 5,
    Utf8 = 6,
    Bytes = 7,
}

impl TypeTag {
    #[inline]
    pub const fn from_u8(byte: u8) -> Option<Self> {
        match byte {
            0 => Some(Self::Null),
            1 => Some(Self::BoolTrue),
            2 => Some(Self::BoolFalse),
            3 => Some(Self::I64),
            4 => Some(Self::F64),
            5 => Some(Self::TimestampUs),
            6 => Some(Self::Utf8),
            7 => Some(Self::Bytes),
            _ => None,
        }
    }

    /// Fixed byte size of the value payload when statically known (`None` for variable-width tags).
    #[inline]
    pub const fn fixed_value_len(self) -> Option<usize> {
        match self {
            Self::Null | Self::BoolTrue | Self::BoolFalse => Some(0),
            Self::I64 | Self::F64 | Self::TimestampUs => Some(8),
            Self::Utf8 | Self::Bytes => None,
        }
    }
}

/// Decoded 16-byte fixed header of a `RowTape` frame.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct RowHeader {
    pub magic_version: u16,
    pub flags: u16,
    pub schema_id: u32,
    pub col_count: u16,
    pub meta_len: u16,
    pub total_len: u32,
}

impl RowHeader {
    #[inline]
    pub const fn is_named(&self) -> bool {
        (self.flags & FLAG_NAMED) != 0
    }

    #[inline]
    pub const fn has_offset_table(&self) -> bool {
        (self.flags & FLAG_HAS_OFFSET_TABLE) != 0
    }
}

/// Zero-copy borrowed value decoded from a `RowTape` frame.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum TapeValue<'buf> {
    Null,
    Bool(bool),
    I64(i64),
    F64(f64),
    TimestampUs(i64),
    Utf8(&'buf str),
    Bytes(&'buf [u8]),
}

impl<'buf> TapeValue<'buf> {
    /// Returns the wire `TypeTag` corresponding to this value.
    #[inline]
    pub const fn tag(&self) -> TypeTag {
        match self {
            Self::Null => TypeTag::Null,
            Self::Bool(true) => TypeTag::BoolTrue,
            Self::Bool(false) => TypeTag::BoolFalse,
            Self::I64(_) => TypeTag::I64,
            Self::F64(_) => TypeTag::F64,
            Self::TimestampUs(_) => TypeTag::TimestampUs,
            Self::Utf8(_) => TypeTag::Utf8,
            Self::Bytes(_) => TypeTag::Bytes,
        }
    }

    /// Bit-exact equality (treats IEEE-754 `-0.0` vs `+0.0` and NaN bit patterns distinctly).
    #[inline]
    pub fn bit_eq(&self, other: &Self) -> bool {
        match (*self, *other) {
            (Self::Null, Self::Null) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::I64(a), Self::I64(b)) => a == b,
            (Self::F64(a), Self::F64(b)) => a.to_bits() == b.to_bits(),
            (Self::TimestampUs(a), Self::TimestampUs(b)) => a == b,
            (Self::Utf8(a), Self::Utf8(b)) => a == b,
            (Self::Bytes(a), Self::Bytes(b)) => a == b,
            _ => false,
        }
    }
}

/// Structured error returned by `RowTapeBuilder` and `RowTapeView` without panicking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TapeError {
    /// Frame buffer is shorter than the 16-byte header.
    TruncatedHeader { actual_len: usize },
    /// `magic_version` does not match [`MAGIC_VERSION`].
    InvalidMagic { found: u16 },
    /// Reserved flag bits were non-zero.
    InvalidFlags { flags: u16 },
    /// Header `total_len` does not equal the input slice length.
    TotalLenMismatch { header_total_len: u32, actual_len: usize },
    /// Header section sizes (meta, tags, offset table) exceed `total_len` or overflow `usize`.
    SectionOutOfBounds { required: usize, actual_len: usize },
    /// Column index is `>= col_count`.
    ColumnOutOfBounds { column: usize, col_count: usize },
    /// Unrecognized tag byte (`>= 8`).
    InvalidTag { column: usize, tag: u8 },
    /// Offset table entry points past the end of the payload section.
    OffsetOutOfBounds { column: usize, offset: usize, payload_len: usize },
    /// Payload ended before a fixed-width value, length prefix, name, or variable body completed.
    TruncatedPayload { column: usize, needed: usize, remaining: usize },
    /// UTF-8 column value failed UTF-8 validation.
    InvalidUtf8 { column: usize, valid_up_to: usize },
    /// Named Mode column name failed UTF-8 validation.
    InvalidNameUtf8 { column: usize, valid_up_to: usize },
    /// Called a Named Mode API on a Positional Mode frame (or vice versa).
    ModeMismatch { expected_named: bool, actual_named: bool },
    /// Builder attempted to write more columns than declared in `col_count`.
    TooManyColumns { max_cols: usize },
    /// Builder finished with fewer columns than declared in `col_count`.
    IncompleteRow { written: usize, expected: usize },
    /// Metadata, column name, value, or total frame size exceeded wire integer limits.
    LengthOverflow { field: &'static str, len: usize },
    /// Fixed-capacity sink (`&mut [u8]`) ran out of space.
    BufferTooSmall { needed: usize, capacity: usize },
    /// Strict validation: column offset did not match the exact packed cursor position.
    NonCanonicalOffset {
        column: usize,
        expected_offset: usize,
        actual_offset: usize,
    },
    /// Strict validation: unreferenced trailing bytes remained after the last column.
    TrailingPayload { consumed: usize, payload_len: usize },
    /// Builder was poisoned by an earlier write error and cannot accept further calls or finish.
    BuilderPoisoned,
}

impl fmt::Display for TapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TruncatedHeader { actual_len } => {
                write!(f, "truncated RowTape header: got {actual_len} bytes, need {HEADER_LEN}")
            }
            Self::InvalidMagic { found } => {
                write!(f, "invalid RowTape magic/version: 0x{found:04x} (expected 0x{MAGIC_VERSION:04x})")
            }
            Self::InvalidFlags { flags } => write!(f, "invalid RowTape flags: 0x{flags:04x}"),
            Self::TotalLenMismatch {
                header_total_len,
                actual_len,
            } => write!(
                f,
                "RowTape total_len mismatch: header says {header_total_len}, buffer has {actual_len} bytes"
            ),
            Self::SectionOutOfBounds { required, actual_len } => {
                write!(f, "RowTape sections require {required} bytes, buffer has {actual_len}")
            }
            Self::ColumnOutOfBounds { column, col_count } => {
                write!(f, "column index {column} out of bounds for col_count {col_count}")
            }
            Self::InvalidTag { column, tag } => {
                write!(f, "invalid TypeTag {tag} at column {column}")
            }
            Self::OffsetOutOfBounds {
                column,
                offset,
                payload_len,
            } => write!(
                f,
                "offset {offset} out of bounds for payload len {payload_len} at column {column}"
            ),
            Self::TruncatedPayload {
                column,
                needed,
                remaining,
            } => write!(
                f,
                "truncated payload at column {column}: needed {needed} bytes, {remaining} remaining"
            ),
            Self::InvalidUtf8 { column, valid_up_to } => {
                write!(f, "invalid UTF-8 in column {column} at byte {valid_up_to}")
            }
            Self::InvalidNameUtf8 { column, valid_up_to } => {
                write!(f, "invalid UTF-8 in column {column} name at byte {valid_up_to}")
            }
            Self::ModeMismatch {
                expected_named,
                actual_named,
            } => write!(
                f,
                "RowTape mode mismatch: expected named={expected_named}, actual named={actual_named}"
            ),
            Self::TooManyColumns { max_cols } => {
                write!(f, "attempted to write more than {max_cols} declared columns")
            }
            Self::IncompleteRow { written, expected } => {
                write!(f, "incomplete RowTape row: wrote {written} of {expected} columns")
            }
            Self::LengthOverflow { field, len } => {
                write!(f, "RowTape {field} length {len} exceeds wire format limit")
            }
            Self::BufferTooSmall { needed, capacity } => {
                write!(f, "RowTape buffer too small: needed {needed} bytes, capacity {capacity}")
            }
            Self::NonCanonicalOffset {
                column,
                expected_offset,
                actual_offset,
            } => write!(
                f,
                "non-canonical offset at column {column}: expected {expected_offset}, found {actual_offset}"
            ),
            Self::TrailingPayload {
                consumed,
                payload_len,
            } => write!(
                f,
                "trailing unreferenced payload bytes: consumed {consumed} of {payload_len} bytes"
            ),
            Self::BuilderPoisoned => {
                write!(f, "RowTapeBuilder is poisoned after an earlier write error")
            }
        }
    }
}

impl std::error::Error for TapeError {}

/// Destination byte buffer for zero-allocation single-pass `RowTape` encoding.
///
/// Implemented for:
/// - `&mut [u8]` (fixed-capacity slice, e.g. shared memory slot — never allocates),
/// - `&mut Vec<u8>` (reusable scratch buffer cleared via `clear()`, zero allocations once sized),
/// - `&mut bytes::BytesMut` (reusable/splittable IPC frame buffer).
pub trait TapeSink {
    /// Reset write position to zero and reserve `prefix_len` zero-initialized bytes.
    fn reset_with_zeroed_prefix(&mut self, prefix_len: usize) -> Result<(), TapeError>;

    /// Append bytes at the current write position.
    fn append_bytes(&mut self, src: &[u8]) -> Result<(), TapeError>;

    /// Current total written length in bytes.
    fn written_len(&self) -> usize;

    /// Overwrite bytes at `[offset .. offset + src.len()]` inside the already-written prefix.
    fn patch_bytes(&mut self, offset: usize, src: &[u8]) -> Result<(), TapeError>;

    /// Borrow the written frame bytes `[0 .. written_len()]`.
    fn as_written_slice(&self) -> &[u8];
}

/// Wrapper around `&'buf mut [u8]` tracking the written cursor for fixed-buffer encoding.
pub struct SliceSink<'buf> {
    buf: &'buf mut [u8],
    len: usize,
}

impl<'buf> SliceSink<'buf> {
    #[inline]
    pub fn new(buf: &'buf mut [u8]) -> Self {
        Self { buf, len: 0 }
    }

    #[inline]
    pub fn into_written(self) -> &'buf [u8] {
        &self.buf[..self.len]
    }
}

impl TapeSink for SliceSink<'_> {
    #[inline]
    fn reset_with_zeroed_prefix(&mut self, prefix_len: usize) -> Result<(), TapeError> {
        if prefix_len > self.buf.len() {
            return Err(TapeError::BufferTooSmall {
                needed: prefix_len,
                capacity: self.buf.len(),
            });
        }
        self.buf[..prefix_len].fill(0);
        self.len = prefix_len;
        Ok(())
    }

    #[inline]
    fn append_bytes(&mut self, src: &[u8]) -> Result<(), TapeError> {
        let new_len = self.len.checked_add(src.len()).ok_or(TapeError::BufferTooSmall {
            needed: usize::MAX,
            capacity: self.buf.len(),
        })?;
        if new_len > self.buf.len() {
            return Err(TapeError::BufferTooSmall {
                needed: new_len,
                capacity: self.buf.len(),
            });
        }
        self.buf[self.len..new_len].copy_from_slice(src);
        self.len = new_len;
        Ok(())
    }

    #[inline]
    fn written_len(&self) -> usize {
        self.len
    }

    #[inline]
    fn patch_bytes(&mut self, offset: usize, src: &[u8]) -> Result<(), TapeError> {
        let end = offset.checked_add(src.len()).ok_or(TapeError::BufferTooSmall {
            needed: usize::MAX,
            capacity: self.len,
        })?;
        if end > self.len {
            return Err(TapeError::BufferTooSmall {
                needed: end,
                capacity: self.len,
            });
        }
        self.buf[offset..end].copy_from_slice(src);
        Ok(())
    }

    #[inline]
    fn as_written_slice(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

impl TapeSink for &mut Vec<u8> {
    #[inline]
    fn reset_with_zeroed_prefix(&mut self, prefix_len: usize) -> Result<(), TapeError> {
        self.clear();
        self.resize(prefix_len, 0);
        Ok(())
    }

    #[inline]
    fn append_bytes(&mut self, src: &[u8]) -> Result<(), TapeError> {
        self.extend_from_slice(src);
        Ok(())
    }

    #[inline]
    fn written_len(&self) -> usize {
        self.len()
    }

    #[inline]
    fn patch_bytes(&mut self, offset: usize, src: &[u8]) -> Result<(), TapeError> {
        let end = offset.checked_add(src.len()).ok_or(TapeError::BufferTooSmall {
            needed: usize::MAX,
            capacity: self.len(),
        })?;
        if end > self.len() {
            return Err(TapeError::BufferTooSmall {
                needed: end,
                capacity: self.len(),
            });
        }
        self[offset..end].copy_from_slice(src);
        Ok(())
    }

    #[inline]
    fn as_written_slice(&self) -> &[u8] {
        self.as_slice()
    }
}

impl TapeSink for &mut BytesMut {
    #[inline]
    fn reset_with_zeroed_prefix(&mut self, prefix_len: usize) -> Result<(), TapeError> {
        self.clear();
        self.resize(prefix_len, 0);
        Ok(())
    }

    #[inline]
    fn append_bytes(&mut self, src: &[u8]) -> Result<(), TapeError> {
        self.extend_from_slice(src);
        Ok(())
    }

    #[inline]
    fn written_len(&self) -> usize {
        self.len()
    }

    #[inline]
    fn patch_bytes(&mut self, offset: usize, src: &[u8]) -> Result<(), TapeError> {
        let end = offset.checked_add(src.len()).ok_or(TapeError::BufferTooSmall {
            needed: usize::MAX,
            capacity: self.len(),
        })?;
        if end > self.len() {
            return Err(TapeError::BufferTooSmall {
                needed: end,
                capacity: self.len(),
            });
        }
        self[offset..end].copy_from_slice(src);
        Ok(())
    }

    #[inline]
    fn as_written_slice(&self) -> &[u8] {
        self.as_ref()
    }
}
