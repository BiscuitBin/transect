use crate::format::{
    FLAG_HAS_OFFSET_TABLE, FLAG_NAMED, FLAGS_VALID_MASK, HEADER_LEN, MAGIC_VERSION, SliceSink,
    TapeError, TapeSink, TapeValue, TypeTag,
};
use bytes::BytesMut;

/// Single-pass streaming builder for a `RowTape` frame.
///
/// Writes header, metadata, tag array, optional column offset table, and packed payload
/// directly into a reusable `&mut Vec<u8>`, `&mut BytesMut`, or fixed `&mut [u8]` slice
/// without constructing intermediate `Vec<Value>` or `String` allocations.
///
/// Once any write fails (e.g. `BufferTooSmall`, `LengthOverflow`, `ModeMismatch`,
/// `TooManyColumns`), the builder transitions into a poisoned state so every subsequent
/// write and `finish` / `finish_slice` returns `Err(TapeError::BuilderPoisoned)` instead
/// of finalizing a malformed or truncated frame.
pub struct RowTapeBuilder<'buf, S: TapeSink> {
    sink: S,
    schema_id: u32,
    flags: u16,
    col_count: u16,
    meta_len: u16,
    tags_start: usize,
    offsets_start: usize,
    payload_start: usize,
    written_cols: usize,
    poisoned: bool,
    _marker: std::marker::PhantomData<&'buf mut [u8]>,
}

impl<'buf> RowTapeBuilder<'buf, &'buf mut Vec<u8>> {
    /// Start building a Positional Mode row with an O(1) offset table inside a reusable `Vec<u8>`.
    #[inline]
    pub fn positional_in_vec(
        buf: &'buf mut Vec<u8>,
        schema_id: u32,
        col_count: u16,
        meta: &[u8],
    ) -> Result<Self, TapeError> {
        Self::begin(buf, schema_id, col_count, meta, FLAG_HAS_OFFSET_TABLE)
    }

    /// Start building a compact Positional Mode row (no offset table) inside a reusable `Vec<u8>`.
    #[inline]
    pub fn positional_compact_in_vec(
        buf: &'buf mut Vec<u8>,
        schema_id: u32,
        col_count: u16,
        meta: &[u8],
    ) -> Result<Self, TapeError> {
        Self::begin(buf, schema_id, col_count, meta, 0)
    }

    /// Start building a Named Mode row with an O(1) offset table inside a reusable `Vec<u8>`.
    #[inline]
    pub fn named_in_vec(
        buf: &'buf mut Vec<u8>,
        schema_id: u32,
        col_count: u16,
        meta: &[u8],
    ) -> Result<Self, TapeError> {
        Self::begin(
            buf,
            schema_id,
            col_count,
            meta,
            FLAG_NAMED | FLAG_HAS_OFFSET_TABLE,
        )
    }

    /// Start building a compact Named Mode row (no offset table) inside a reusable `Vec<u8>`.
    #[inline]
    pub fn named_compact_in_vec(
        buf: &'buf mut Vec<u8>,
        schema_id: u32,
        col_count: u16,
        meta: &[u8],
    ) -> Result<Self, TapeError> {
        Self::begin(buf, schema_id, col_count, meta, FLAG_NAMED)
    }
}

impl<'buf> RowTapeBuilder<'buf, SliceSink<'buf>> {
    /// Start building a Positional Mode row with an O(1) offset table inside a fixed `&mut [u8]` slice.
    #[inline]
    pub fn positional_in_slice(
        buf: &'buf mut [u8],
        schema_id: u32,
        col_count: u16,
        meta: &[u8],
    ) -> Result<Self, TapeError> {
        Self::begin(
            SliceSink::new(buf),
            schema_id,
            col_count,
            meta,
            FLAG_HAS_OFFSET_TABLE,
        )
    }

    /// Start building a Named Mode row with an O(1) offset table inside a fixed `&mut [u8]` slice.
    #[inline]
    pub fn named_in_slice(
        buf: &'buf mut [u8],
        schema_id: u32,
        col_count: u16,
        meta: &[u8],
    ) -> Result<Self, TapeError> {
        Self::begin(
            SliceSink::new(buf),
            schema_id,
            col_count,
            meta,
            FLAG_NAMED | FLAG_HAS_OFFSET_TABLE,
        )
    }

    /// Finalize the frame and return the exact subslice of written bytes.
    #[inline]
    pub fn finish_slice(mut self) -> Result<&'buf [u8], TapeError> {
        self.finalize_header()?;
        Ok(self.sink.into_written())
    }
}

impl<'buf> RowTapeBuilder<'buf, &'buf mut BytesMut> {
    /// Start building a Positional Mode row with an O(1) offset table inside a `BytesMut`.
    #[inline]
    pub fn positional_in_bytes_mut(
        buf: &'buf mut BytesMut,
        schema_id: u32,
        col_count: u16,
        meta: &[u8],
    ) -> Result<Self, TapeError> {
        Self::begin(buf, schema_id, col_count, meta, FLAG_HAS_OFFSET_TABLE)
    }

    /// Start building a Named Mode row with an O(1) offset table inside a `BytesMut`.
    #[inline]
    pub fn named_in_bytes_mut(
        buf: &'buf mut BytesMut,
        schema_id: u32,
        col_count: u16,
        meta: &[u8],
    ) -> Result<Self, TapeError> {
        Self::begin(
            buf,
            schema_id,
            col_count,
            meta,
            FLAG_NAMED | FLAG_HAS_OFFSET_TABLE,
        )
    }
}

impl<'buf, S: TapeSink> RowTapeBuilder<'buf, S> {
    /// Generic constructor over any [`TapeSink`].
    #[inline]
    pub fn begin(
        mut sink: S,
        schema_id: u32,
        col_count: u16,
        meta: &[u8],
        flags: u16,
    ) -> Result<Self, TapeError> {
        if (flags & !FLAGS_VALID_MASK) != 0 {
            return Err(TapeError::InvalidFlags { flags });
        }
        let meta_len = u16::try_from(meta.len()).map_err(|_| TapeError::LengthOverflow {
            field: "meta_len",
            len: meta.len(),
        })?;
        let cols = usize::from(col_count);
        let tags_start = HEADER_LEN + meta.len();
        let offsets_start = tags_start + cols;
        let offsets_bytes = if (flags & FLAG_HAS_OFFSET_TABLE) != 0 {
            cols * 4
        } else {
            0
        };
        let payload_start = offsets_start + offsets_bytes;

        sink.reset_with_zeroed_prefix(payload_start)?;
        if !meta.is_empty() {
            sink.patch_bytes(HEADER_LEN, meta)?;
        }

        Ok(Self {
            sink,
            schema_id,
            flags,
            col_count,
            meta_len,
            tags_start,
            offsets_start,
            payload_start,
            written_cols: 0,
            poisoned: false,
            _marker: std::marker::PhantomData,
        })
    }

    #[inline]
    const fn is_named(&self) -> bool {
        (self.flags & FLAG_NAMED) != 0
    }

    #[inline]
    const fn has_offset_table(&self) -> bool {
        (self.flags & FLAG_HAS_OFFSET_TABLE) != 0
    }

    /// Runs a fallible builder operation, rejecting calls on an already-poisoned builder and
    /// poisoning the builder if `op` returns `Err`.
    #[inline]
    fn checked_write<F>(&mut self, op: F) -> Result<(), TapeError>
    where
        F: FnOnce(&mut Self) -> Result<(), TapeError>,
    {
        if self.poisoned {
            return Err(TapeError::BuilderPoisoned);
        }
        let res = op(self);
        if res.is_err() {
            self.poisoned = true;
        }
        res
    }

    #[inline]
    fn record_column_header(&mut self, tag: TypeTag) -> Result<(), TapeError> {
        let max_cols = usize::from(self.col_count);
        if self.written_cols >= max_cols {
            return Err(TapeError::TooManyColumns { max_cols });
        }
        let col_idx = self.written_cols;
        self.sink.patch_bytes(self.tags_start + col_idx, &[tag as u8])?;
        if self.has_offset_table() {
            let rel_offset = self.sink.written_len() - self.payload_start;
            let rel_u32 = u32::try_from(rel_offset).map_err(|_| TapeError::LengthOverflow {
                field: "column_offset",
                len: rel_offset,
            })?;
            self.sink
                .patch_bytes(self.offsets_start + col_idx * 4, &rel_u32.to_le_bytes())?;
        }
        self.written_cols += 1;
        Ok(())
    }

    #[inline]
    fn ensure_mode(&self, expected_named: bool) -> Result<(), TapeError> {
        let actual_named = self.is_named();
        if actual_named != expected_named {
            return Err(TapeError::ModeMismatch {
                expected_named,
                actual_named,
            });
        }
        Ok(())
    }

    #[inline]
    fn write_name_prefix(&mut self, name: &str) -> Result<(), TapeError> {
        let name_len = u16::try_from(name.len()).map_err(|_| TapeError::LengthOverflow {
            field: "name_len",
            len: name.len(),
        })?;
        self.sink.append_bytes(&name_len.to_le_bytes())?;
        self.sink.append_bytes(name.as_bytes())
    }

    // ---- Positional Mode streaming methods ----

    #[inline]
    pub fn put_null(&mut self) -> Result<(), TapeError> {
        self.checked_write(|this| {
            this.ensure_mode(false)?;
            this.record_column_header(TypeTag::Null)
        })
    }

    #[inline]
    pub fn put_bool(&mut self, value: bool) -> Result<(), TapeError> {
        self.checked_write(|this| {
            this.ensure_mode(false)?;
            let tag = if value {
                TypeTag::BoolTrue
            } else {
                TypeTag::BoolFalse
            };
            this.record_column_header(tag)
        })
    }

    #[inline]
    pub fn put_i64(&mut self, value: i64) -> Result<(), TapeError> {
        self.checked_write(|this| {
            this.ensure_mode(false)?;
            this.record_column_header(TypeTag::I64)?;
            this.sink.append_bytes(&value.to_le_bytes())
        })
    }

    #[inline]
    pub fn put_f64(&mut self, value: f64) -> Result<(), TapeError> {
        self.checked_write(|this| {
            this.ensure_mode(false)?;
            this.record_column_header(TypeTag::F64)?;
            this.sink.append_bytes(&value.to_bits().to_le_bytes())
        })
    }

    #[inline]
    pub fn put_timestamp_us(&mut self, micros: i64) -> Result<(), TapeError> {
        self.checked_write(|this| {
            this.ensure_mode(false)?;
            this.record_column_header(TypeTag::TimestampUs)?;
            this.sink.append_bytes(&micros.to_le_bytes())
        })
    }

    #[inline]
    pub fn put_str(&mut self, value: &str) -> Result<(), TapeError> {
        self.checked_write(|this| {
            this.ensure_mode(false)?;
            let len = u32::try_from(value.len()).map_err(|_| TapeError::LengthOverflow {
                field: "utf8_len",
                len: value.len(),
            })?;
            this.record_column_header(TypeTag::Utf8)?;
            this.sink.append_bytes(&len.to_le_bytes())?;
            this.sink.append_bytes(value.as_bytes())
        })
    }

    #[inline]
    pub fn put_bytes(&mut self, value: &[u8]) -> Result<(), TapeError> {
        self.checked_write(|this| {
            this.ensure_mode(false)?;
            let len = u32::try_from(value.len()).map_err(|_| TapeError::LengthOverflow {
                field: "bytes_len",
                len: value.len(),
            })?;
            this.record_column_header(TypeTag::Bytes)?;
            this.sink.append_bytes(&len.to_le_bytes())?;
            this.sink.append_bytes(value)
        })
    }

    #[inline]
    pub fn put_value(&mut self, value: TapeValue<'_>) -> Result<(), TapeError> {
        match value {
            TapeValue::Null => self.put_null(),
            TapeValue::Bool(v) => self.put_bool(v),
            TapeValue::I64(v) => self.put_i64(v),
            TapeValue::F64(v) => self.put_f64(v),
            TapeValue::TimestampUs(v) => self.put_timestamp_us(v),
            TapeValue::Utf8(v) => self.put_str(v),
            TapeValue::Bytes(v) => self.put_bytes(v),
        }
    }

    // ---- Named Mode streaming methods ----

    #[inline]
    pub fn put_named_null(&mut self, name: &str) -> Result<(), TapeError> {
        self.checked_write(|this| {
            this.ensure_mode(true)?;
            this.record_column_header(TypeTag::Null)?;
            this.write_name_prefix(name)
        })
    }

    #[inline]
    pub fn put_named_bool(&mut self, name: &str, value: bool) -> Result<(), TapeError> {
        self.checked_write(|this| {
            this.ensure_mode(true)?;
            let tag = if value {
                TypeTag::BoolTrue
            } else {
                TypeTag::BoolFalse
            };
            this.record_column_header(tag)?;
            this.write_name_prefix(name)
        })
    }

    #[inline]
    pub fn put_named_i64(&mut self, name: &str, value: i64) -> Result<(), TapeError> {
        self.checked_write(|this| {
            this.ensure_mode(true)?;
            this.record_column_header(TypeTag::I64)?;
            this.write_name_prefix(name)?;
            this.sink.append_bytes(&value.to_le_bytes())
        })
    }

    #[inline]
    pub fn put_named_f64(&mut self, name: &str, value: f64) -> Result<(), TapeError> {
        self.checked_write(|this| {
            this.ensure_mode(true)?;
            this.record_column_header(TypeTag::F64)?;
            this.write_name_prefix(name)?;
            this.sink.append_bytes(&value.to_bits().to_le_bytes())
        })
    }

    #[inline]
    pub fn put_named_timestamp_us(&mut self, name: &str, micros: i64) -> Result<(), TapeError> {
        self.checked_write(|this| {
            this.ensure_mode(true)?;
            this.record_column_header(TypeTag::TimestampUs)?;
            this.write_name_prefix(name)?;
            this.sink.append_bytes(&micros.to_le_bytes())
        })
    }

    #[inline]
    pub fn put_named_str(&mut self, name: &str, value: &str) -> Result<(), TapeError> {
        self.checked_write(|this| {
            this.ensure_mode(true)?;
            let len = u32::try_from(value.len()).map_err(|_| TapeError::LengthOverflow {
                field: "utf8_len",
                len: value.len(),
            })?;
            this.record_column_header(TypeTag::Utf8)?;
            this.write_name_prefix(name)?;
            this.sink.append_bytes(&len.to_le_bytes())?;
            this.sink.append_bytes(value.as_bytes())
        })
    }

    #[inline]
    pub fn put_named_bytes(&mut self, name: &str, value: &[u8]) -> Result<(), TapeError> {
        self.checked_write(|this| {
            this.ensure_mode(true)?;
            let len = u32::try_from(value.len()).map_err(|_| TapeError::LengthOverflow {
                field: "bytes_len",
                len: value.len(),
            })?;
            this.record_column_header(TypeTag::Bytes)?;
            this.write_name_prefix(name)?;
            this.sink.append_bytes(&len.to_le_bytes())?;
            this.sink.append_bytes(value)
        })
    }

    #[inline]
    pub fn put_named_value(&mut self, name: &str, value: TapeValue<'_>) -> Result<(), TapeError> {
        match value {
            TapeValue::Null => self.put_named_null(name),
            TapeValue::Bool(v) => self.put_named_bool(name, v),
            TapeValue::I64(v) => self.put_named_i64(name, v),
            TapeValue::F64(v) => self.put_named_f64(name, v),
            TapeValue::TimestampUs(v) => self.put_named_timestamp_us(name, v),
            TapeValue::Utf8(v) => self.put_named_str(name, v),
            TapeValue::Bytes(v) => self.put_named_bytes(name, v),
        }
    }

    #[inline]
    fn finalize_header(&mut self) -> Result<usize, TapeError> {
        if self.poisoned {
            return Err(TapeError::BuilderPoisoned);
        }
        let expected = usize::from(self.col_count);
        if self.written_cols != expected {
            self.poisoned = true;
            return Err(TapeError::IncompleteRow {
                written: self.written_cols,
                expected,
            });
        }
        let total_len = self.sink.written_len();
        let total_u32 = u32::try_from(total_len).map_err(|_| {
            self.poisoned = true;
            TapeError::LengthOverflow {
                field: "total_len",
                len: total_len,
            }
        })?;

        let mut header = [0u8; HEADER_LEN];
        header[0..2].copy_from_slice(&MAGIC_VERSION.to_le_bytes());
        header[2..4].copy_from_slice(&self.flags.to_le_bytes());
        header[4..8].copy_from_slice(&self.schema_id.to_le_bytes());
        header[8..10].copy_from_slice(&self.col_count.to_le_bytes());
        header[10..12].copy_from_slice(&self.meta_len.to_le_bytes());
        header[12..16].copy_from_slice(&total_u32.to_le_bytes());

        if let Err(e) = self.sink.patch_bytes(0, &header) {
            self.poisoned = true;
            return Err(e);
        }
        Ok(total_len)
    }

    /// Finish writing the frame, patch the 16-byte header, and return total frame length in bytes.
    #[inline]
    pub fn finish(mut self) -> Result<usize, TapeError> {
        self.finalize_header()
    }
}
