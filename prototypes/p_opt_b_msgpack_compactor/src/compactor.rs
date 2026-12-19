//! Consumer-side Row-to-Columnar Compactor (`TableCompactor` + `DynamicColumnBuilder`).
//!
//! Accumulates heterogeneous MessagePack rows into typed Arrow builders using:
//! - Atomic all-or-nothing row validation before mutating any builder (A1),
//! - Deferred `DataType::Null` emission for all-nil columns (A2),
//! - DuckDB-parity VARCHAR formatting on fallback widening (A3),
//! - Canonical ASCII case folding of column identifiers (A4),
//! - Native MessagePack Timestamp (`ext` -1) -> Arrow `Timestamp(Microsecond, None)` (A5),
//! - Watermark NULL-backfilling so each ingested row touches only `O(present_fields)` columns.

use crate::scanner::{visit_row_fields, BorrowedRow, BorrowedValue, ScanError};
use crate::wire::BorrowedFrame;
use duckdb::arrow::array::{
    Array, ArrayBuilder, ArrayRef, BinaryBuilder, BooleanBuilder, Float64Builder, Int64Builder,
    NullArray, StringBuilder, TimestampMicrosecondBuilder, UInt64Builder,
};
use duckdb::arrow::datatypes::{DataType, Field, Schema, TimeUnit};
use duckdb::arrow::record_batch::{RecordBatch, RecordBatchOptions};
use indexmap::IndexMap;
use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;

/// Maximum magnitude of an `i64` where every consecutive integer is exactly representable
/// in IEEE-754 `f64` (2^53). Note that even integers above 2^53 (such as `2^53 + 2`) are
/// still exact in `f64`; use [`i64_loses_precision_as_f64`] for exact loss detection (E15).
pub const MAX_EXACT_F64_INT: i64 = 1_i64 << 53;

/// Returns `true` iff converting `v` to `f64` actually changes its mathematical integer value.
/// Exact for every `i64` including `i64::MIN` (`-2^63`, exact) and `i64::MAX` (`2^63 - 1`, lossy) (E15).
#[inline]
pub fn i64_loses_precision_as_f64(v: i64) -> bool {
    let f = v as f64;
    (f as i128) != i128::from(v)
}

/// Default row threshold for flushing a `TableCompactor` batch.
pub const DEFAULT_FLUSH_THRESHOLD: usize = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnType {
    /// Column has only seen explicit `NULL` values so far; concrete type deferred.
    NullOnly,
    Boolean,
    Int64,
    UInt64,
    Float64,
    TimestampMicros,
    Utf8,
    Binary,
}

impl ColumnType {
    pub fn as_duckdb_sql(self) -> &'static str {
        match self {
            ColumnType::NullOnly => "NULL",
            ColumnType::Utf8 => "VARCHAR",
            ColumnType::Boolean => "BOOLEAN",
            ColumnType::Int64 => "BIGINT",
            ColumnType::UInt64 => "UBIGINT",
            ColumnType::Float64 => "DOUBLE",
            ColumnType::TimestampMicros => "TIMESTAMP",
            ColumnType::Binary => "BLOB",
        }
    }
}

impl fmt::Display for ColumnType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

/// Audit record emitted whenever a column changes type within a batch or experiences
/// a precision-losing conversion (e.g. an `i64` that rounds when converted to `Float64`).
/// Repeated occurrences of the same `(column, from, to, lossless)` within a batch are
/// aggregated via `occurrences` and cleared at `finish_batch` so log memory stays O(columns) (D7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypePromotion {
    pub column: String,
    pub from: ColumnType,
    pub to: ColumnType,
    pub at_row: usize,
    pub lossless: bool,
    pub occurrences: usize,
    pub detail: String,
}

#[derive(Debug)]
pub enum CompactorError {
    TableMismatch { expected: String, actual: String },
    EmptyKeyInRow { row_index: usize },
    DuplicateKeyInRow { column: String, row_index: usize },
    Decode(String),
    Arrow(String),
}

impl fmt::Display for CompactorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CompactorError::TableMismatch { expected, actual } => {
                write!(f, "frame table '{actual}' does not match compactor '{expected}'")
            }
            CompactorError::EmptyKeyInRow { row_index } => {
                write!(f, "empty key \"\" in row {row_index}")
            }
            CompactorError::DuplicateKeyInRow { column, row_index } => {
                write!(f, "duplicate key '{column}' in row {row_index}")
            }
            CompactorError::Decode(e) => write!(f, "decode error: {e}"),
            CompactorError::Arrow(e) => write!(f, "arrow error: {e}"),
        }
    }
}

impl std::error::Error for CompactorError {}

/// Canonicalize a column identifier by ASCII case folding (matches DuckDB's case-insensitive
/// column identifiers). Zero-allocation fast path when the key contains no ASCII uppercase.
#[inline]
pub fn fold_column_key(key: &str) -> Cow<'_, str> {
    if key.bytes().all(|b| !b.is_ascii_uppercase()) {
        Cow::Borrowed(key)
    } else {
        Cow::Owned(key.to_ascii_lowercase())
    }
}

/// Format raw bytes using DuckDB's exact `Blob::ToString` rules (`src/common/types/blob.cpp`):
/// printable ASCII `32..=126` excluding `\`, `'`, `"` is emitted verbatim; all other bytes
/// are emitted as `\xHH` uppercase hex.
pub fn format_blob_duckdb(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut s = String::with_capacity(bytes.len() * 4);
    for &b in bytes {
        if (32..=126).contains(&b) && b != b'\\' && b != b'\'' && b != b'"' {
            s.push(b as char);
        } else {
            s.push('\\');
            s.push('x');
            s.push(HEX[(b >> 4) as usize] as char);
            s.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    s
}

/// Format an `f64` matching DuckDB's `DOUBLE::VARCHAR` (`duckdb_fmt`) conventions:
/// - `NaN` -> `"nan"`, `inf` -> `"inf"`, `-inf` -> `"-inf"`
/// - `0.0` -> `"0.0"`, `-0.0` -> `"-0.0"`
/// - Values with `|v| >= 1e16` or `0 < |v| < 1e-4` use scientific notation (`1e+21`, `1e-05`)
/// - Finite values in fixed range without a decimal point get `.0` (`42.0` -> `"42.0"`)
pub fn format_f64_duckdb(v: f64) -> String {
    if v.is_nan() {
        return "nan".to_owned();
    }
    if v.is_infinite() {
        return if v.is_sign_positive() {
            "inf".to_owned()
        } else {
            "-inf".to_owned()
        };
    }
    if v == 0.0 {
        return if v.is_sign_negative() {
            "-0.0".to_owned()
        } else {
            "0.0".to_owned()
        };
    }
    let abs = v.abs();
    if !(1e-4..1e16).contains(&abs) {
        // Format in scientific notation matching DuckDB (`1e+21`, `1.5e+21`, `1e-05`).
        let s = format!("{v:e}");
        if let Some((mantissa, exp_str)) = s.split_once('e') {
            let exp: i32 = exp_str.parse().unwrap_or(0);
            if exp >= 0 {
                return format!("{mantissa}e+{exp:02}");
            } else {
                return format!("{mantissa}e-{:02}", -exp);
            }
        }
        return s;
    }
    let mut s = v.to_string();
    if !s.contains('.') && !s.contains('e') && !s.contains('E') {
        s.push_str(".0");
    }
    s
}

/// Format UTC microseconds since Unix epoch as DuckDB `TIMESTAMP::VARCHAR`
/// (`YYYY-MM-DD HH:MM:SS[.ffffff]`, trimming trailing fractional zeroes).
pub fn format_timestamp_micros_duckdb(us: i64) -> String {
    let secs = us.div_euclid(1_000_000);
    let sub_us = us.rem_euclid(1_000_000) as u32;
    let days = secs.div_euclid(86_400);
    let rem_secs = secs.rem_euclid(86_400) as u32;
    let hour = rem_secs / 3_600;
    let minute = (rem_secs % 3_600) / 60;
    let second = rem_secs % 60;

    // Howard Hinnant's civil_from_days algorithm (days since 1970-01-01).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    if sub_us == 0 {
        format!("{year:04}-{m:02}-{d:02} {hour:02}:{minute:02}:{second:02}")
    } else {
        let mut frac = format!("{sub_us:06}");
        while frac.ends_with('0') {
            frac.pop();
        }
        format!("{year:04}-{m:02}-{d:02} {hour:02}:{minute:02}:{second:02}.{frac}")
    }
}

enum TypedBuilder {
    /// Column only saw NULLs so far; stores the count of rows written (`watermark`).
    NullOnly(usize),
    Boolean(BooleanBuilder),
    Int64(Int64Builder),
    UInt64(UInt64Builder),
    Float64(Float64Builder),
    TimestampMicros(TimestampMicrosecondBuilder),
    Utf8(StringBuilder),
    Binary(BinaryBuilder),
}

/// Dynamic typed Arrow column builder with watermark NULL-backfilling.
///
/// The builder's current length `len()` acts as the watermark (`last_updated_row + 1`).
/// When a value arrives at `row_idx`, only `row_idx - len()` NULLs are backfilled
/// before appending; absent columns are untouched until they next receive a value
/// or until `finish_to_len(total_rows)` pads any trailing NULLs at flush time.
pub struct DynamicColumnBuilder {
    inner: TypedBuilder,
}

impl DynamicColumnBuilder {
    fn new_for_value(prior_nulls: usize, value: BorrowedValue<'_>) -> Self {
        match value {
            BorrowedValue::Null => Self {
                inner: TypedBuilder::NullOnly(prior_nulls + 1),
            },
            BorrowedValue::Bool(v) => {
                let mut b = BooleanBuilder::with_capacity(prior_nulls + 64);
                if prior_nulls > 0 {
                    b.append_nulls(prior_nulls);
                }
                b.append_value(v);
                Self {
                    inner: TypedBuilder::Boolean(b),
                }
            }
            BorrowedValue::Int64(v) => {
                let mut b = Int64Builder::with_capacity(prior_nulls + 64);
                if prior_nulls > 0 {
                    b.append_nulls(prior_nulls);
                }
                b.append_value(v);
                Self {
                    inner: TypedBuilder::Int64(b),
                }
            }
            BorrowedValue::UInt64(v) => {
                let mut b = UInt64Builder::with_capacity(prior_nulls + 64);
                if prior_nulls > 0 {
                    b.append_nulls(prior_nulls);
                }
                b.append_value(v);
                Self {
                    inner: TypedBuilder::UInt64(b),
                }
            }
            BorrowedValue::Float64(v) => {
                let mut b = Float64Builder::with_capacity(prior_nulls + 64);
                if prior_nulls > 0 {
                    b.append_nulls(prior_nulls);
                }
                b.append_value(v);
                Self {
                    inner: TypedBuilder::Float64(b),
                }
            }
            BorrowedValue::TimestampMicros(us) => {
                let mut b = TimestampMicrosecondBuilder::with_capacity(prior_nulls + 64);
                if prior_nulls > 0 {
                    b.append_nulls(prior_nulls);
                }
                b.append_value(us);
                Self {
                    inner: TypedBuilder::TimestampMicros(b),
                }
            }
            BorrowedValue::Str(s) => {
                let mut b =
                    StringBuilder::with_capacity(prior_nulls + 64, (prior_nulls + 64) * 16);
                if prior_nulls > 0 {
                    b.append_nulls(prior_nulls);
                }
                b.append_value(s);
                Self {
                    inner: TypedBuilder::Utf8(b),
                }
            }
            BorrowedValue::NestedJson(s) => {
                let mut b =
                    StringBuilder::with_capacity(prior_nulls + 64, (prior_nulls + 64) * 16);
                if prior_nulls > 0 {
                    b.append_nulls(prior_nulls);
                }
                b.append_value(&s);
                Self {
                    inner: TypedBuilder::Utf8(b),
                }
            }
            BorrowedValue::Ext { tag, data } => {
                let mut b =
                    StringBuilder::with_capacity(prior_nulls + 64, (prior_nulls + 64) * 16);
                if prior_nulls > 0 {
                    b.append_nulls(prior_nulls);
                }
                b.append_value(format!("ext({tag},{})", format_blob_duckdb(data)));
                Self {
                    inner: TypedBuilder::Utf8(b),
                }
            }
            BorrowedValue::Bytes(bytes) => {
                let mut b =
                    BinaryBuilder::with_capacity(prior_nulls + 64, (prior_nulls + 64) * 16);
                if prior_nulls > 0 {
                    b.append_nulls(prior_nulls);
                }
                b.append_value(bytes);
                Self {
                    inner: TypedBuilder::Binary(b),
                }
            }
        }
    }

    pub fn column_type(&self) -> ColumnType {
        match &self.inner {
            TypedBuilder::NullOnly(_) => ColumnType::NullOnly,
            TypedBuilder::Boolean(_) => ColumnType::Boolean,
            TypedBuilder::Int64(_) => ColumnType::Int64,
            TypedBuilder::UInt64(_) => ColumnType::UInt64,
            TypedBuilder::Float64(_) => ColumnType::Float64,
            TypedBuilder::TimestampMicros(_) => ColumnType::TimestampMicros,
            TypedBuilder::Utf8(_) => ColumnType::Utf8,
            TypedBuilder::Binary(_) => ColumnType::Binary,
        }
    }

    /// Number of rows currently materialized in this column (the watermark).
    #[inline]
    pub fn len(&self) -> usize {
        match &self.inner {
            TypedBuilder::NullOnly(n) => *n,
            TypedBuilder::Boolean(b) => b.len(),
            TypedBuilder::Int64(b) => b.len(),
            TypedBuilder::UInt64(b) => b.len(),
            TypedBuilder::Float64(b) => b.len(),
            TypedBuilder::TimestampMicros(b) => b.len(),
            TypedBuilder::Utf8(b) => b.len(),
            TypedBuilder::Binary(b) => b.len(),
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub fn append_nulls(&mut self, n: usize) {
        if n == 0 {
            return;
        }
        match &mut self.inner {
            TypedBuilder::NullOnly(len) => *len += n,
            TypedBuilder::Boolean(b) => b.append_nulls(n),
            TypedBuilder::Int64(b) => b.append_nulls(n),
            TypedBuilder::UInt64(b) => b.append_nulls(n),
            TypedBuilder::Float64(b) => b.append_nulls(n),
            TypedBuilder::TimestampMicros(b) => b.append_nulls(n),
            TypedBuilder::Utf8(b) => b.append_nulls(n),
            TypedBuilder::Binary(b) => b.append_nulls(n),
        }
    }

    /// Backfill any missing rows up to `row_idx`, then append `value`, promoting the
    /// column type if necessary.
    pub fn append_at(
        &mut self,
        row_idx: usize,
        value: BorrowedValue<'_>,
        col_name: &str,
        promotions: &mut Vec<TypePromotion>,
    ) -> Result<(), CompactorError> {
        let cur_len = self.len();
        if cur_len > row_idx {
            return Err(CompactorError::DuplicateKeyInRow {
                column: col_name.to_owned(),
                row_index: row_idx,
            });
        }
        let gap = row_idx - cur_len;
        if gap > 0 {
            self.append_nulls(gap);
        }
        self.append_value(row_idx, value, col_name, promotions);
        Ok(())
    }

    fn append_value(
        &mut self,
        row_idx: usize,
        value: BorrowedValue<'_>,
        col_name: &str,
        promotions: &mut Vec<TypePromotion>,
    ) {
        if matches!(value, BorrowedValue::Null) {
            self.append_nulls(1);
            return;
        }

        // Fast path: value matches current builder type (or column was NullOnly).
        match (&mut self.inner, &value) {
            (TypedBuilder::NullOnly(prior), _) => {
                let prior_nulls = *prior;
                *self = Self::new_for_value(prior_nulls, value);
                return;
            }
            (TypedBuilder::Boolean(b), BorrowedValue::Bool(v)) => {
                b.append_value(*v);
                return;
            }
            (TypedBuilder::Int64(b), BorrowedValue::Int64(v)) => {
                b.append_value(*v);
                return;
            }
            (TypedBuilder::UInt64(b), BorrowedValue::UInt64(v)) => {
                b.append_value(*v);
                return;
            }
            (TypedBuilder::Float64(b), BorrowedValue::Float64(v)) => {
                b.append_value(*v);
                return;
            }
            (TypedBuilder::Float64(b), BorrowedValue::Int64(v)) => {
                let v = *v;
                if i64_loses_precision_as_f64(v) {
                    record_promotion(
                        promotions,
                        col_name,
                        ColumnType::Int64,
                        ColumnType::Float64,
                        row_idx,
                        false,
                        1,
                        || {
                            format!(
                                "i64 value {v} loses precision when cast to f64 ({})",
                                v as f64
                            )
                        },
                    );
                }
                b.append_value(v as f64);
                return;
            }
            (TypedBuilder::TimestampMicros(b), BorrowedValue::TimestampMicros(us)) => {
                b.append_value(*us);
                return;
            }
            (TypedBuilder::Utf8(b), BorrowedValue::Str(s)) => {
                b.append_value(s);
                return;
            }
            (TypedBuilder::Utf8(b), BorrowedValue::NestedJson(s)) => {
                b.append_value(s);
                return;
            }
            (TypedBuilder::Utf8(b), _) => {
                append_value_as_varchar(b, &value);
                return;
            }
            (TypedBuilder::Binary(b), BorrowedValue::Bytes(bytes)) => {
                b.append_value(bytes);
                return;
            }
            _ => {}
        }

        // Conflict path: widen Int64 -> Float64 or fall back to Utf8 (VARCHAR).
        let from_type = self.column_type();
        match (&mut self.inner, &value) {
            (TypedBuilder::Int64(int_builder), BorrowedValue::Float64(new_f)) => {
                let arr = int_builder.finish();
                let mut f_builder = Float64Builder::with_capacity(arr.len() + 64);
                let mut lossy_count = 0usize;
                for i in 0..arr.len() {
                    if arr.is_null(i) {
                        f_builder.append_null();
                    } else {
                        let v = arr.value(i);
                        if i64_loses_precision_as_f64(v) {
                            lossy_count += 1;
                        }
                        f_builder.append_value(v as f64);
                    }
                }
                f_builder.append_value(*new_f);
                self.inner = TypedBuilder::Float64(f_builder);
                record_promotion(
                    promotions,
                    col_name,
                    from_type,
                    ColumnType::Float64,
                    row_idx,
                    lossy_count == 0,
                    lossy_count.max(1),
                    || {
                        if lossy_count == 0 {
                            format!(
                                "widened {} buffered Int64 rows to Float64 losslessly",
                                arr.len()
                            )
                        } else {
                            format!(
                                "widened {} buffered Int64 rows to Float64 with {lossy_count} value(s) losing integer precision",
                                arr.len()
                            )
                        }
                    },
                );
            }
            _ => {
                let mut str_builder = self.drain_into_varchar_builder();
                append_value_as_varchar(&mut str_builder, &value);
                self.inner = TypedBuilder::Utf8(str_builder);
                record_promotion(
                    promotions,
                    col_name,
                    from_type,
                    ColumnType::Utf8,
                    row_idx,
                    true,
                    1,
                    || {
                        format!(
                            "promoted {from_type} -> Utf8 (VARCHAR) on conflicting incoming value"
                        )
                    },
                );
            }
        }
    }

    fn drain_into_varchar_builder(&mut self) -> StringBuilder {
        match &mut self.inner {
            TypedBuilder::NullOnly(n) => {
                let mut sb = StringBuilder::with_capacity(*n + 64, 128);
                sb.append_nulls(*n);
                sb
            }
            TypedBuilder::Boolean(b) => {
                let arr = b.finish();
                let mut sb = StringBuilder::with_capacity(arr.len() + 64, arr.len() * 6 + 64);
                for i in 0..arr.len() {
                    if arr.is_null(i) {
                        sb.append_null();
                    } else {
                        sb.append_value(if arr.value(i) { "true" } else { "false" });
                    }
                }
                sb
            }
            TypedBuilder::Int64(b) => {
                let arr = b.finish();
                let mut sb = StringBuilder::with_capacity(arr.len() + 64, arr.len() * 12 + 64);
                let mut buf = String::with_capacity(24);
                for i in 0..arr.len() {
                    if arr.is_null(i) {
                        sb.append_null();
                    } else {
                        use std::fmt::Write;
                        buf.clear();
                        let _ = write!(buf, "{}", arr.value(i));
                        sb.append_value(&buf);
                    }
                }
                sb
            }
            TypedBuilder::UInt64(b) => {
                let arr = b.finish();
                let mut sb = StringBuilder::with_capacity(arr.len() + 64, arr.len() * 12 + 64);
                let mut buf = String::with_capacity(24);
                for i in 0..arr.len() {
                    if arr.is_null(i) {
                        sb.append_null();
                    } else {
                        use std::fmt::Write;
                        buf.clear();
                        let _ = write!(buf, "{}", arr.value(i));
                        sb.append_value(&buf);
                    }
                }
                sb
            }
            TypedBuilder::Float64(b) => {
                let arr = b.finish();
                let mut sb = StringBuilder::with_capacity(arr.len() + 64, arr.len() * 16 + 64);
                for i in 0..arr.len() {
                    if arr.is_null(i) {
                        sb.append_null();
                    } else {
                        sb.append_value(format_f64_duckdb(arr.value(i)));
                    }
                }
                sb
            }
            TypedBuilder::TimestampMicros(b) => {
                let arr = b.finish();
                let mut sb = StringBuilder::with_capacity(arr.len() + 64, arr.len() * 24 + 64);
                for i in 0..arr.len() {
                    if arr.is_null(i) {
                        sb.append_null();
                    } else {
                        sb.append_value(format_timestamp_micros_duckdb(arr.value(i)));
                    }
                }
                sb
            }
            TypedBuilder::Utf8(b) => {
                let arr = b.finish();
                let mut sb = StringBuilder::with_capacity(arr.len() + 64, arr.values().len() + 64);
                for i in 0..arr.len() {
                    if arr.is_null(i) {
                        sb.append_null();
                    } else {
                        sb.append_value(arr.value(i));
                    }
                }
                sb
            }
            TypedBuilder::Binary(b) => {
                let arr = b.finish();
                let mut sb =
                    StringBuilder::with_capacity(arr.len() + 64, arr.values().len() * 4 + 64);
                for i in 0..arr.len() {
                    if arr.is_null(i) {
                        sb.append_null();
                    } else {
                        sb.append_value(format_blob_duckdb(arr.value(i)));
                    }
                }
                sb
            }
        }
    }

    /// Pad trailing NULLs up to `total_rows` and finalize into an Arrow `(DataType, ArrayRef)`.
    /// An all-nil column (`NullOnly`) finishes as `DataType::Null` so downstream sinks do not
    /// infer or alter a column type from nil-only data (A2).
    pub fn finish_to_len(&mut self, total_rows: usize) -> (DataType, ArrayRef) {
        let cur = self.len();
        if cur < total_rows {
            self.append_nulls(total_rows - cur);
        }
        match &mut self.inner {
            TypedBuilder::NullOnly(_) => (DataType::Null, Arc::new(NullArray::new(total_rows))),
            TypedBuilder::Boolean(b) => (DataType::Boolean, Arc::new(b.finish())),
            TypedBuilder::Int64(b) => (DataType::Int64, Arc::new(b.finish())),
            TypedBuilder::UInt64(b) => (DataType::UInt64, Arc::new(b.finish())),
            TypedBuilder::Float64(b) => (DataType::Float64, Arc::new(b.finish())),
            TypedBuilder::TimestampMicros(b) => (
                DataType::Timestamp(TimeUnit::Microsecond, None),
                Arc::new(b.finish()),
            ),
            TypedBuilder::Utf8(b) => (DataType::Utf8, Arc::new(b.finish())),
            TypedBuilder::Binary(b) => (DataType::Binary, Arc::new(b.finish())),
        }
    }
}

fn append_value_as_varchar(b: &mut StringBuilder, value: &BorrowedValue<'_>) {
    match value {
        BorrowedValue::Null => b.append_null(),
        BorrowedValue::Bool(v) => b.append_value(if *v { "true" } else { "false" }),
        BorrowedValue::Int64(v) => b.append_value(v.to_string()),
        BorrowedValue::UInt64(v) => b.append_value(v.to_string()),
        BorrowedValue::Float64(v) => b.append_value(format_f64_duckdb(*v)),
        BorrowedValue::TimestampMicros(us) => b.append_value(format_timestamp_micros_duckdb(*us)),
        BorrowedValue::Str(s) => b.append_value(s),
        BorrowedValue::NestedJson(s) => b.append_value(s),
        BorrowedValue::Bytes(bytes) => b.append_value(format_blob_duckdb(bytes)),
        BorrowedValue::Ext { tag, data } => {
            b.append_value(format!("ext({tag},{})", format_blob_duckdb(data)));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn record_promotion(
    promotions: &mut Vec<TypePromotion>,
    col_name: &str,
    from: ColumnType,
    to: ColumnType,
    row_idx: usize,
    lossless: bool,
    count: usize,
    detail: impl FnOnce() -> String,
) {
    if let Some(existing) = promotions.iter_mut().find(|p| {
        p.column == col_name && p.from == from && p.to == to && p.lossless == lossless
    }) {
        existing.occurrences += count;
    } else {
        promotions.push(TypePromotion {
            column: col_name.to_owned(),
            from,
            to,
            at_row: row_idx,
            lossless,
            occurrences: count,
            detail: detail(),
        });
    }
}

/// Validate that a decoded row contains no empty keys (`""`, D6) and no duplicate keys
/// after ASCII case folding (A4).
/// Uses an allocation-free O(k^2) scan for typical rows (<= 16 fields) and a HashSet for wider rows.
fn validate_row_keys(
    fields: &[(&str, BorrowedValue<'_>)],
    row_idx: usize,
) -> Result<(), CompactorError> {
    for (k, _) in fields {
        if k.is_empty() {
            return Err(CompactorError::EmptyKeyInRow { row_index: row_idx });
        }
    }
    if fields.len() <= 16 {
        for i in 0..fields.len() {
            for j in (i + 1)..fields.len() {
                if fields[i].0.eq_ignore_ascii_case(fields[j].0) {
                    return Err(CompactorError::DuplicateKeyInRow {
                        column: fold_column_key(fields[j].0).into_owned(),
                        row_index: row_idx,
                    });
                }
            }
        }
    } else {
        let mut seen = HashSet::with_capacity(fields.len());
        for (k, _) in fields {
            let folded = fold_column_key(k);
            if !seen.insert(folded.clone()) {
                return Err(CompactorError::DuplicateKeyInRow {
                    column: folded.into_owned(),
                    row_index: row_idx,
                });
            }
        }
    }
    Ok(())
}

/// Accumulates self-describing MessagePack rows for a single table into dense Arrow columns
/// using watermark NULL-backfilling (`O(present_fields)` per row) and atomic row validation.
pub struct TableCompactor {
    table_name: String,
    flush_threshold: usize,
    pub row_count: usize,
    pub columns: IndexMap<String, DynamicColumnBuilder>,
    pub promotions: Vec<TypePromotion>,
    last_batch_promotions: Vec<TypePromotion>,
}

impl TableCompactor {
    pub fn new(table_name: impl Into<String>, flush_threshold: usize) -> Self {
        Self {
            table_name: table_name.into(),
            flush_threshold,
            row_count: 0,
            columns: IndexMap::new(),
            promotions: Vec::new(),
            last_batch_promotions: Vec::new(),
        }
    }

    pub fn with_default_threshold(table_name: impl Into<String>) -> Self {
        Self::new(table_name, DEFAULT_FLUSH_THRESHOLD)
    }

    pub fn table_name(&self) -> &str {
        &self.table_name
    }

    pub fn row_count(&self) -> usize {
        self.row_count
    }

    pub fn column_count(&self) -> usize {
        self.columns.len()
    }

    pub fn should_flush(&self) -> bool {
        self.row_count >= self.flush_threshold
    }

    /// Promotions accumulated in the current in-progress batch (cleared at `finish_batch`, D7).
    pub fn promotions(&self) -> &[TypePromotion] {
        &self.promotions
    }

    /// Promotions emitted by the most recently finalized batch (bounded to O(columns), D7).
    pub fn last_batch_promotions(&self) -> &[TypePromotion] {
        &self.last_batch_promotions
    }

    /// Ingest a parsed frame atomically (validating table name, full MessagePack decode,
    /// non-empty keys, and case-folded key uniqueness before mutating any column builder).
    pub fn push_frame(&mut self, frame: &BorrowedFrame<'_>) -> Result<(), CompactorError> {
        if frame.table_name != self.table_name {
            return Err(CompactorError::TableMismatch {
                expected: self.table_name.clone(),
                actual: frame.table_name.to_owned(),
            });
        }
        self.push_row_bytes(frame.row_bytes)
    }

    /// Decode and validate a complete MessagePack map row BEFORE touching any Arrow builder,
    /// guaranteeing all-or-nothing row atomicity (A1, D6, E8).
    pub fn push_row_bytes(&mut self, row_bytes: &[u8]) -> Result<(), CompactorError> {
        let row =
            BorrowedRow::from_slice(row_bytes).map_err(|e| CompactorError::Decode(e.to_string()))?;
        let row_idx = self.row_count;
        validate_row_keys(&row.fields, row_idx)?;

        // From here on, all appends are infallible (duplicates and empty keys already rejected).
        for (key, val) in row.fields {
            let folded = fold_column_key(key);
            append_field_to_map(&mut self.columns, &mut self.promotions, row_idx, &folded, val)?;
        }
        self.row_count += 1;
        Ok(())
    }

    /// Non-atomic streaming baseline (skips per-row `Vec` decode buffer; leaks partial fields
    /// if a row fails mid-decode). Retained ONLY to measure the ns/row cost of atomic rows (A1).
    pub fn push_row_bytes_unchecked_streaming(
        &mut self,
        row_bytes: &[u8],
    ) -> Result<(), CompactorError> {
        let row_idx = self.row_count;
        let columns = &mut self.columns;
        let promotions = &mut self.promotions;
        visit_row_fields(row_bytes, |key, val| {
            if key.is_empty() {
                return Err(CompactorError::EmptyKeyInRow { row_index: row_idx });
            }
            let folded = fold_column_key(key);
            append_field_to_map(columns, promotions, row_idx, &folded, val)
        })
        .map_err(|e| match e {
            ScanError::Decode(de) => CompactorError::Decode(de.to_string()),
            ScanError::Callback(ce) => ce,
        })?;
        self.row_count += 1;
        Ok(())
    }

    /// Ingest a previously deserialized `BorrowedRow<'_>` atomically.
    pub fn push_borrowed_row(&mut self, row: &BorrowedRow<'_>) -> Result<(), CompactorError> {
        let row_idx = self.row_count;
        validate_row_keys(&row.fields, row_idx)?;
        for (key, val) in &row.fields {
            let folded = fold_column_key(key);
            append_field_to_map(
                &mut self.columns,
                &mut self.promotions,
                row_idx,
                &folded,
                val.clone(),
            )?;
        }
        self.row_count += 1;
        Ok(())
    }

    /// Finalize all builders to `row_count`, emit a unified `RecordBatch`, and reset the
    /// compactor (including clearing the per-batch promotions log, D7) for the next batch.
    /// Supports batches made solely of empty maps `{}` via `RecordBatchOptions::with_row_count` (E7).
    pub fn finish_batch(&mut self) -> Result<Option<RecordBatch>, CompactorError> {
        if self.row_count == 0 {
            return Ok(None);
        }
        let total_rows = self.row_count;
        let mut fields = Vec::with_capacity(self.columns.len());
        let mut arrays = Vec::with_capacity(self.columns.len());
        for (name, mut builder) in self.columns.drain(..) {
            let (dt, arr) = builder.finish_to_len(total_rows);
            debug_assert_eq!(arr.len(), total_rows);
            fields.push(Field::new(name, dt, true));
            arrays.push(arr);
        }

        let schema = Arc::new(Schema::new(fields));
        let batch = if arrays.is_empty() {
            let opts = RecordBatchOptions::new().with_row_count(Some(total_rows));
            RecordBatch::try_new_with_options(schema, arrays, &opts)
                .map_err(|e| CompactorError::Arrow(e.to_string()))?
        } else {
            RecordBatch::try_new(schema, arrays)
                .map_err(|e| CompactorError::Arrow(e.to_string()))?
        };

        self.row_count = 0;
        self.last_batch_promotions = std::mem::take(&mut self.promotions);
        Ok(Some(batch))
    }
}

#[inline]
fn append_field_to_map(
    columns: &mut IndexMap<String, DynamicColumnBuilder>,
    promotions: &mut Vec<TypePromotion>,
    row_idx: usize,
    key: &str,
    val: BorrowedValue<'_>,
) -> Result<(), CompactorError> {
    if let Some(col_builder) = columns.get_mut(key) {
        col_builder.append_at(row_idx, val, key, promotions)
    } else {
        let builder = DynamicColumnBuilder::new_for_value(row_idx, val);
        columns.insert(key.to_owned(), builder);
        Ok(())
    }
}

/// Naive comparison variant that explicitly loops over every absent column on every row
/// to append NULL (`O(total_table_columns)` per row), used to empirically contrast
/// against `TableCompactor`'s `O(present_fields)` watermark backfilling.
pub struct NaiveTableCompactor {
    pub row_count: usize,
    pub columns: IndexMap<String, DynamicColumnBuilder>,
    pub promotions: Vec<TypePromotion>,
}

impl NaiveTableCompactor {
    pub fn new() -> Self {
        Self {
            row_count: 0,
            columns: IndexMap::new(),
            promotions: Vec::new(),
        }
    }

    pub fn push_row_bytes(&mut self, row_bytes: &[u8]) -> Result<(), CompactorError> {
        let row =
            BorrowedRow::from_slice(row_bytes).map_err(|e| CompactorError::Decode(e.to_string()))?;
        let row_idx = self.row_count;
        validate_row_keys(&row.fields, row_idx)?;
        for (key, val) in row.fields {
            let folded = fold_column_key(key);
            append_field_to_map(&mut self.columns, &mut self.promotions, row_idx, &folded, val)?;
        }
        self.row_count += 1;

        // Naive O(total_table_columns) per-row NULL backfill for every absent column.
        let target_len = self.row_count;
        for builder in self.columns.values_mut() {
            if builder.len() < target_len {
                builder.append_nulls(target_len - builder.len());
            }
        }
        Ok(())
    }

    pub fn finish_batch(&mut self) -> Result<Option<RecordBatch>, CompactorError> {
        if self.row_count == 0 {
            return Ok(None);
        }
        let total_rows = self.row_count;
        let mut fields = Vec::with_capacity(self.columns.len());
        let mut arrays = Vec::with_capacity(self.columns.len());
        for (name, mut builder) in self.columns.drain(..) {
            let (dt, arr) = builder.finish_to_len(total_rows);
            fields.push(Field::new(name, dt, true));
            arrays.push(arr);
        }

        let schema = Arc::new(Schema::new(fields));
        let batch = if arrays.is_empty() {
            let opts = RecordBatchOptions::new().with_row_count(Some(total_rows));
            RecordBatch::try_new_with_options(schema, arrays, &opts)
                .map_err(|e| CompactorError::Arrow(e.to_string()))?
        } else {
            RecordBatch::try_new(schema, arrays)
                .map_err(|e| CompactorError::Arrow(e.to_string()))?
        };
        self.row_count = 0;
        self.promotions.clear();
        Ok(Some(batch))
    }
}

impl Default for NaiveTableCompactor {
    fn default() -> Self {
        Self::new()
    }
}
