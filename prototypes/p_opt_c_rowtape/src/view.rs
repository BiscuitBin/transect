use crate::format::{
    FLAGS_VALID_MASK, HEADER_LEN, MAGIC_VERSION, RowHeader, TapeError, TapeValue, TypeTag,
};

/// Zero-copy, unaligned-safe reader over an encoded `RowTape` byte slice.
///
/// `RowTapeView::parse` performs O(1) structural header and section-bounds validation
/// without scanning column tags or payload bytes. Individual column reads via [`column`]
/// and [`named_column`] validate tags, offsets, lengths, and UTF-8 lazily in O(1) time
/// when the offset table flag is set.
#[derive(Copy, Clone, Debug)]
pub struct RowTapeView<'buf> {
    raw: &'buf [u8],
    header: RowHeader,
    meta: &'buf [u8],
    tags: &'buf [u8],
    offsets: Option<&'buf [u8]>,
    payload: &'buf [u8],
}

#[inline]
fn read_u16_le(slice: &[u8], offset: usize) -> Option<u16> {
    let end = offset.checked_add(2)?;
    let bytes: [u8; 2] = slice.get(offset..end)?.try_into().ok()?;
    Some(u16::from_le_bytes(bytes))
}

#[inline]
fn read_u32_le(slice: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let bytes: [u8; 4] = slice.get(offset..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

#[inline]
fn read_i64_le(slice: &[u8], offset: usize) -> Option<i64> {
    let end = offset.checked_add(8)?;
    let bytes: [u8; 8] = slice.get(offset..end)?.try_into().ok()?;
    Some(i64::from_le_bytes(bytes))
}

impl<'buf> RowTapeView<'buf> {
    /// Parse a `RowTape` frame with O(1) structural validation.
    ///
    /// Does not touch column tags, offsets, or payload bytes; those are validated lazily
    /// per column on access or eagerly via [`validate_all`](Self::validate_all).
    #[inline]
    pub fn parse(raw: &'buf [u8]) -> Result<Self, TapeError> {
        if raw.len() < HEADER_LEN {
            return Err(TapeError::TruncatedHeader {
                actual_len: raw.len(),
            });
        }

        let magic_version = read_u16_le(raw, 0).expect("header >= 16 bytes");
        if magic_version != MAGIC_VERSION {
            return Err(TapeError::InvalidMagic {
                found: magic_version,
            });
        }

        let flags = read_u16_le(raw, 2).expect("header >= 16 bytes");
        if (flags & !FLAGS_VALID_MASK) != 0 {
            return Err(TapeError::InvalidFlags { flags });
        }

        let schema_id = read_u32_le(raw, 4).expect("header >= 16 bytes");
        let col_count = read_u16_le(raw, 8).expect("header >= 16 bytes");
        let meta_len = read_u16_le(raw, 10).expect("header >= 16 bytes");
        let total_len = read_u32_le(raw, 12).expect("header >= 16 bytes");

        if total_len as usize != raw.len() {
            return Err(TapeError::TotalLenMismatch {
                header_total_len: total_len,
                actual_len: raw.len(),
            });
        }

        let header = RowHeader {
            magic_version,
            flags,
            schema_id,
            col_count,
            meta_len,
            total_len,
        };

        let meta_end = HEADER_LEN
            .checked_add(usize::from(meta_len))
            .ok_or(TapeError::SectionOutOfBounds {
                required: usize::MAX,
                actual_len: raw.len(),
            })?;
        let tags_end = meta_end
            .checked_add(usize::from(col_count))
            .ok_or(TapeError::SectionOutOfBounds {
                required: usize::MAX,
                actual_len: raw.len(),
            })?;
        let offsets_bytes = if header.has_offset_table() {
            usize::from(col_count)
                .checked_mul(4)
                .ok_or(TapeError::SectionOutOfBounds {
                    required: usize::MAX,
                    actual_len: raw.len(),
                })?
        } else {
            0
        };
        let offsets_end = tags_end
            .checked_add(offsets_bytes)
            .ok_or(TapeError::SectionOutOfBounds {
                required: usize::MAX,
                actual_len: raw.len(),
            })?;

        if offsets_end > raw.len() {
            return Err(TapeError::SectionOutOfBounds {
                required: offsets_end,
                actual_len: raw.len(),
            });
        }

        let meta = &raw[HEADER_LEN..meta_end];
        let tags = &raw[meta_end..tags_end];
        let offsets = if header.has_offset_table() {
            Some(&raw[tags_end..offsets_end])
        } else {
            None
        };
        let payload = &raw[offsets_end..];

        Ok(Self {
            raw,
            header,
            meta,
            tags,
            offsets,
            payload,
        })
    }

    /// Parse and eagerly validate every column's tag, bounds, and UTF-8 bytes
    /// (memory-safety check only; permits non-canonical / aliased offsets).
    #[inline]
    pub fn parse_validated(raw: &'buf [u8]) -> Result<Self, TapeError> {
        let view = Self::parse(raw)?;
        view.validate_all()?;
        Ok(view)
    }

    /// Parse and strictly validate canonical packed layout in a single pass proportional
    /// to frame length (rejects aliased, overlapping, decreasing, gapped, or trailing payload bytes).
    #[inline]
    pub fn parse_strict(raw: &'buf [u8]) -> Result<Self, TapeError> {
        let view = Self::parse(raw)?;
        view.validate_strict()?;
        Ok(view)
    }

    #[inline]
    pub const fn header(&self) -> RowHeader {
        self.header
    }

    #[inline]
    pub const fn schema_id(&self) -> u32 {
        self.header.schema_id
    }

    #[inline]
    pub const fn col_count(&self) -> usize {
        self.header.col_count as usize
    }

    #[inline]
    pub const fn is_named(&self) -> bool {
        self.header.is_named()
    }

    #[inline]
    pub const fn has_offset_table(&self) -> bool {
        self.header.has_offset_table()
    }

    #[inline]
    pub const fn meta(&self) -> &'buf [u8] {
        self.meta
    }

    #[inline]
    pub const fn as_bytes(&self) -> &'buf [u8] {
        self.raw
    }

    #[inline]
    pub fn column_tag(&self, idx: usize) -> Result<TypeTag, TapeError> {
        let raw_tag = *self.tags.get(idx).ok_or(TapeError::ColumnOutOfBounds {
            column: idx,
            col_count: self.col_count(),
        })?;
        TypeTag::from_u8(raw_tag).ok_or(TapeError::InvalidTag {
            column: idx,
            tag: raw_tag,
        })
    }

    #[inline]
    fn offset_for(&self, idx: usize) -> Result<usize, TapeError> {
        let offsets = self.offsets.expect("caller checked has_offset_table");
        let off = read_u32_le(offsets, idx * 4).ok_or(TapeError::ColumnOutOfBounds {
            column: idx,
            col_count: self.col_count(),
        })? as usize;
        if off > self.payload.len() {
            return Err(TapeError::OffsetOutOfBounds {
                column: idx,
                offset: off,
                payload_len: self.payload.len(),
            });
        }
        Ok(off)
    }

    #[inline]
    fn decode_name_at(
        &self,
        column: usize,
        cursor: usize,
    ) -> Result<(&'buf str, usize), TapeError> {
        let name_len = read_u16_le(self.payload, cursor).ok_or(TapeError::TruncatedPayload {
            column,
            needed: 2,
            remaining: self.payload.len().saturating_sub(cursor),
        })? as usize;
        let name_start = cursor + 2;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or(TapeError::TruncatedPayload {
                column,
                needed: name_len,
                remaining: self.payload.len().saturating_sub(name_start),
            })?;
        let name_bytes = self
            .payload
            .get(name_start..name_end)
            .ok_or(TapeError::TruncatedPayload {
                column,
                needed: name_len,
                remaining: self.payload.len().saturating_sub(name_start),
            })?;
        let name = std::str::from_utf8(name_bytes).map_err(|e| TapeError::InvalidNameUtf8 {
            column,
            valid_up_to: e.valid_up_to(),
        })?;
        Ok((name, name_end))
    }

    #[inline]
    fn decode_value_at(
        &self,
        column: usize,
        tag: TypeTag,
        cursor: usize,
    ) -> Result<(TapeValue<'buf>, usize), TapeError> {
        match tag {
            TypeTag::Null => Ok((TapeValue::Null, cursor)),
            TypeTag::BoolTrue => Ok((TapeValue::Bool(true), cursor)),
            TypeTag::BoolFalse => Ok((TapeValue::Bool(false), cursor)),
            TypeTag::I64 => {
                let v = read_i64_le(self.payload, cursor).ok_or(TapeError::TruncatedPayload {
                    column,
                    needed: 8,
                    remaining: self.payload.len().saturating_sub(cursor),
                })?;
                Ok((TapeValue::I64(v), cursor + 8))
            }
            TypeTag::F64 => {
                let bits = read_i64_le(self.payload, cursor).ok_or(TapeError::TruncatedPayload {
                    column,
                    needed: 8,
                    remaining: self.payload.len().saturating_sub(cursor),
                })? as u64;
                Ok((TapeValue::F64(f64::from_bits(bits)), cursor + 8))
            }
            TypeTag::TimestampUs => {
                let v = read_i64_le(self.payload, cursor).ok_or(TapeError::TruncatedPayload {
                    column,
                    needed: 8,
                    remaining: self.payload.len().saturating_sub(cursor),
                })?;
                Ok((TapeValue::TimestampUs(v), cursor + 8))
            }
            TypeTag::Utf8 => {
                let len = read_u32_le(self.payload, cursor).ok_or(TapeError::TruncatedPayload {
                    column,
                    needed: 4,
                    remaining: self.payload.len().saturating_sub(cursor),
                })? as usize;
                let data_start = cursor + 4;
                let data_end = data_start
                    .checked_add(len)
                    .ok_or(TapeError::TruncatedPayload {
                        column,
                        needed: len,
                        remaining: self.payload.len().saturating_sub(data_start),
                    })?;
                let slice =
                    self.payload
                        .get(data_start..data_end)
                        .ok_or(TapeError::TruncatedPayload {
                            column,
                            needed: len,
                            remaining: self.payload.len().saturating_sub(data_start),
                        })?;
                let s = std::str::from_utf8(slice).map_err(|e| TapeError::InvalidUtf8 {
                    column,
                    valid_up_to: e.valid_up_to(),
                })?;
                Ok((TapeValue::Utf8(s), data_end))
            }
            TypeTag::Bytes => {
                let len = read_u32_le(self.payload, cursor).ok_or(TapeError::TruncatedPayload {
                    column,
                    needed: 4,
                    remaining: self.payload.len().saturating_sub(cursor),
                })? as usize;
                let data_start = cursor + 4;
                let data_end = data_start
                    .checked_add(len)
                    .ok_or(TapeError::TruncatedPayload {
                        column,
                        needed: len,
                        remaining: self.payload.len().saturating_sub(data_start),
                    })?;
                let slice =
                    self.payload
                        .get(data_start..data_end)
                        .ok_or(TapeError::TruncatedPayload {
                            column,
                            needed: len,
                            remaining: self.payload.len().saturating_sub(data_start),
                        })?;
                Ok((TapeValue::Bytes(slice), data_end))
            }
        }
    }

    #[inline]
    fn skip_entry_at(&self, column: usize, cursor: usize) -> Result<usize, TapeError> {
        let tag = self.column_tag(column)?;
        let mut pos = cursor;
        if self.is_named() {
            let name_len = read_u16_le(self.payload, pos).ok_or(TapeError::TruncatedPayload {
                column,
                needed: 2,
                remaining: self.payload.len().saturating_sub(pos),
            })? as usize;
            pos = pos
                .checked_add(2)
                .and_then(|p| p.checked_add(name_len))
                .ok_or(TapeError::TruncatedPayload {
                    column,
                    needed: name_len,
                    remaining: self.payload.len().saturating_sub(pos),
                })?;
            if pos > self.payload.len() {
                return Err(TapeError::TruncatedPayload {
                    column,
                    needed: name_len,
                    remaining: self.payload.len().saturating_sub(cursor + 2),
                });
            }
        }
        match tag.fixed_value_len() {
            Some(fixed) => {
                let end = pos.checked_add(fixed).ok_or(TapeError::TruncatedPayload {
                    column,
                    needed: fixed,
                    remaining: self.payload.len().saturating_sub(pos),
                })?;
                if end > self.payload.len() {
                    return Err(TapeError::TruncatedPayload {
                        column,
                        needed: fixed,
                        remaining: self.payload.len().saturating_sub(pos),
                    });
                }
                Ok(end)
            }
            None => {
                let len = read_u32_le(self.payload, pos).ok_or(TapeError::TruncatedPayload {
                    column,
                    needed: 4,
                    remaining: self.payload.len().saturating_sub(pos),
                })? as usize;
                let data_start = pos + 4;
                let end = data_start
                    .checked_add(len)
                    .ok_or(TapeError::TruncatedPayload {
                        column,
                        needed: len,
                        remaining: self.payload.len().saturating_sub(data_start),
                    })?;
                if end > self.payload.len() {
                    return Err(TapeError::TruncatedPayload {
                        column,
                        needed: len,
                        remaining: self.payload.len().saturating_sub(data_start),
                    });
                }
                Ok(end)
            }
        }
    }

    /// Read column `idx` without allocating.
    ///
    /// When `has_offset_table()` is true, this is strictly **O(1)** and never reads or
    /// validates columns `0..idx`. When the offset table is absent (compact mode), it
    /// skips preceding entries sequentially.
    #[inline]
    pub fn column(&self, idx: usize) -> Result<TapeValue<'buf>, TapeError> {
        let tag = self.column_tag(idx)?;
        let mut cursor = if self.has_offset_table() {
            self.offset_for(idx)?
        } else {
            let mut pos = 0;
            for prev in 0..idx {
                pos = self.skip_entry_at(prev, pos)?;
            }
            pos
        };

        if self.is_named() {
            let (_name, next) = self.decode_name_at(idx, cursor)?;
            cursor = next;
        }
        let (val, _end) = self.decode_value_at(idx, tag, cursor)?;
        Ok(val)
    }

    /// Read `(name, value)` at column `idx` in Named Mode.
    #[inline]
    pub fn named_column(&self, idx: usize) -> Result<(&'buf str, TapeValue<'buf>), TapeError> {
        if !self.is_named() {
            return Err(TapeError::ModeMismatch {
                expected_named: true,
                actual_named: false,
            });
        }
        let tag = self.column_tag(idx)?;
        let cursor = if self.has_offset_table() {
            self.offset_for(idx)?
        } else {
            let mut pos = 0;
            for prev in 0..idx {
                pos = self.skip_entry_at(prev, pos)?;
            }
            pos
        };
        let (name, val_start) = self.decode_name_at(idx, cursor)?;
        let (val, _end) = self.decode_value_at(idx, tag, val_start)?;
        Ok((name, val))
    }

    /// Look up a column by inline UTF-8 name in Named Mode.
    pub fn column_by_name(&self, target: &str) -> Result<Option<TapeValue<'buf>>, TapeError> {
        if !self.is_named() {
            return Err(TapeError::ModeMismatch {
                expected_named: true,
                actual_named: false,
            });
        }
        for entry in self.iter_named()? {
            let (name, val) = entry?;
            if name == target {
                return Ok(Some(val));
            }
        }
        Ok(None)
    }

    /// Eagerly validate every column's tag, offset, bounds, and UTF-8 bytes.
    ///
    /// Checks memory safety only: does not reject aliased, overlapping, non-monotonic,
    /// or unreferenced payload bytes. For untrusted inputs where work amplification via
    /// aliased offsets must be prevented, use [`validate_strict`](Self::validate_strict).
    pub fn validate_all(&self) -> Result<(), TapeError> {
        if self.has_offset_table() {
            for idx in 0..self.col_count() {
                if self.is_named() {
                    let _ = self.named_column(idx)?;
                } else {
                    let _ = self.column(idx)?;
                }
            }
            Ok(())
        } else {
            for item in self.iter() {
                let _ = item?;
            }
            Ok(())
        }
    }

    /// Single-pass strict canonical validation in O(frame length) time.
    ///
    /// Requires:
    /// - Every column entry starts at the exact payload cursor where the previous entry ended
    ///   (so offsets, when present, are non-decreasing, non-overlapping, non-aliasing, and gap-free).
    /// - Every tag, length, name UTF-8, and value UTF-8 is valid.
    /// - The final column ends at the exact end of the payload (no trailing unreferenced bytes).
    ///
    /// Because each payload byte is visited at most once, hostile frames with 65,535 aliased
    /// offsets are rejected immediately at column 1 rather than amplifying UTF-8 scanning work.
    pub fn validate_strict(&self) -> Result<(), TapeError> {
        let mut cursor: usize = 0;
        let has_offsets = self.has_offset_table();
        let named = self.is_named();

        for idx in 0..self.col_count() {
            if has_offsets {
                let off = self.offset_for(idx)?;
                if off != cursor {
                    return Err(TapeError::NonCanonicalOffset {
                        column: idx,
                        expected_offset: cursor,
                        actual_offset: off,
                    });
                }
            }
            let tag = self.column_tag(idx)?;
            if named {
                let (_name, next) = self.decode_name_at(idx, cursor)?;
                cursor = next;
            }
            let (_val, end) = self.decode_value_at(idx, tag, cursor)?;
            cursor = end;
        }

        if cursor != self.payload.len() {
            return Err(TapeError::TrailingPayload {
                consumed: cursor,
                payload_len: self.payload.len(),
            });
        }
        Ok(())
    }

    /// Sequential zero-copy iterator over all column values.
    #[inline]
    pub fn iter(&self) -> RowTapeIter<'buf> {
        RowTapeIter {
            view: *self,
            idx: 0,
            cursor: 0,
            failed: false,
        }
    }

    /// Sequential zero-copy iterator over `(name, value)` pairs in Named Mode.
    #[inline]
    pub fn iter_named(&self) -> Result<RowTapeNamedIter<'buf>, TapeError> {
        if !self.is_named() {
            return Err(TapeError::ModeMismatch {
                expected_named: true,
                actual_named: false,
            });
        }
        Ok(RowTapeNamedIter {
            view: *self,
            idx: 0,
            cursor: 0,
            failed: false,
        })
    }
}

/// Sequential zero-copy iterator over column values in a [`RowTapeView`].
pub struct RowTapeIter<'buf> {
    view: RowTapeView<'buf>,
    idx: usize,
    cursor: usize,
    failed: bool,
}

impl<'buf> Iterator for RowTapeIter<'buf> {
    type Item = Result<TapeValue<'buf>, TapeError>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.failed || self.idx >= self.view.col_count() {
            return None;
        }
        let col = self.idx;
        self.idx += 1;

        let res = (|| {
            let tag = self.view.column_tag(col)?;
            let mut pos = if self.view.has_offset_table() {
                self.view.offset_for(col)?
            } else {
                self.cursor
            };
            if self.view.is_named() {
                let (_name, next) = self.view.decode_name_at(col, pos)?;
                pos = next;
            }
            let (val, end) = self.view.decode_value_at(col, tag, pos)?;
            self.cursor = end;
            Ok(val)
        })();

        if res.is_err() {
            self.failed = true;
        }
        Some(res)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.failed {
            (0, Some(0))
        } else {
            // R8: Lower bound must be 0 because an error terminates the iterator early.
            let rem = self.view.col_count().saturating_sub(self.idx);
            (0, Some(rem))
        }
    }
}

/// Sequential zero-copy iterator over `(name, value)` pairs in a Named Mode [`RowTapeView`].
pub struct RowTapeNamedIter<'buf> {
    view: RowTapeView<'buf>,
    idx: usize,
    cursor: usize,
    failed: bool,
}

impl<'buf> Iterator for RowTapeNamedIter<'buf> {
    type Item = Result<(&'buf str, TapeValue<'buf>), TapeError>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.failed || self.idx >= self.view.col_count() {
            return None;
        }
        let col = self.idx;
        self.idx += 1;

        let res = (|| {
            let tag = self.view.column_tag(col)?;
            let pos = if self.view.has_offset_table() {
                self.view.offset_for(col)?
            } else {
                self.cursor
            };
            let (name, val_start) = self.view.decode_name_at(col, pos)?;
            let (val, end) = self.view.decode_value_at(col, tag, val_start)?;
            self.cursor = end;
            Ok((name, val))
        })();

        if res.is_err() {
            self.failed = true;
        }
        Some(res)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.failed {
            (0, Some(0))
        } else {
            // R8: Lower bound must be 0 because an error terminates the iterator early.
            let rem = self.view.col_count().saturating_sub(self.idx);
            (0, Some(rem))
        }
    }
}
