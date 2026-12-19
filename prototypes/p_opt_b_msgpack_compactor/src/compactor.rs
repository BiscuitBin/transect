//! Consumer-side Row-to-Columnar Compactor (`TableCompactor` + `DynamicColumnBuilder`).
//!
//! Accumulates heterogeneous MessagePack rows into typed Arrow builders using
//! watermark NULL-backfilling so each ingested row touches only `O(present_fields)`
//! columns rather than `O(total_table_columns)`.

use crate::scanner::{visit_row_fields, BorrowedRow, BorrowedValue, ScanError};
use crate::wire::BorrowedFrame;
use duckdb::arrow::array::{
    Array, ArrayBuilder, ArrayRef, BinaryBuilder, BooleanBuilder, Float64Builder, Int64Builder,
    StringBuilder, UInt64Builder,
};
use duckdb::arrow::datatypes::{DataType, Field, Schema};
use duckdb::arrow::record_batch::RecordBatch;
use indexmap::IndexMap;
use std::fmt;
use std::sync::Arc;

/// Maximum magnitude of an `i64` that can be represented exactly in IEEE-754 `f64` (2^53).
pub const MAX_EXACT_F64_INT: i64 = 1_i64 << 53;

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
    Utf8,
    Binary,
}

impl ColumnType {
    pub fn as_duckdb_sql(self) -> &'static str {
        match self {
            ColumnType::NullOnly | ColumnType::Utf8 => "VARCHAR",
            ColumnType::Boolean => "BOOLEAN",
            ColumnType::Int64 => "BIGINT",
            ColumnType::UInt64 => "UBIGINT",
            ColumnType::Float64 => "DOUBLE",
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
/// a potentially lossy widening (e.g. `|i64| > 2^53` converted to `Float64`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypePromotion {
    pub column: String,
    pub from: ColumnType,
    pub to: ColumnType,
    pub at_row: usize,
    pub lossless: bool,
    pub detail: String,
}

#[derive(Debug)]
pub enum CompactorError {
    TableMismatch { expected: String, actual: String },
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
            CompactorError::DuplicateKeyInRow { column, row_index } => {
                write!(f, "duplicate key '{column}' in row {row_index}")
            }
            CompactorError::Decode(e) => write!(f, "decode error: {e}"),
            CompactorError::Arrow(e) => write!(f, "arrow error: {e}"),
        }
    }
}

impl std::error::Error for CompactorError {}

enum TypedBuilder {
    /// Column only saw NULLs so far; stores the count of rows written (`watermark`).
    NullOnly(usize),
    Boolean(BooleanBuilder),
    Int64(Int64Builder),
    UInt64(UInt64Builder),
    Float64(Float64Builder),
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
    fn new_for_value(
        prior_nulls: usize,
        value: BorrowedValue<'_>,
    ) -> Self {
        let mut builder = match value {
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
            BorrowedValue::Str(s) => {
                let mut b = StringBuilder::with_capacity(prior_nulls + 64, (prior_nulls + 64) * 16);
                if prior_nulls > 0 {
                    b.append_nulls(prior_nulls);
                }
                b.append_value(s);
                Self {
                    inner: TypedBuilder::Utf8(b),
                }
            }
            BorrowedValue::NestedJson(s) => {
                let mut b = StringBuilder::with_capacity(prior_nulls + 64, (prior_nulls + 64) * 16);
                if prior_nulls > 0 {
                    b.append_nulls(prior_nulls);
                }
                b.append_value(&s);
                Self {
                    inner: TypedBuilder::Utf8(b),
                }
            }
            BorrowedValue::Bytes(bytes) => {
                let mut b = BinaryBuilder::with_capacity(prior_nulls + 64, (prior_nulls + 64) * 16);
                if prior_nulls > 0 {
                    b.append_nulls(prior_nulls);
                }
                b.append_value(bytes);
                Self {
                    inner: TypedBuilder::Binary(b),
                }
            }
        };
        let _ = &mut builder;
        builder
    }

    pub fn column_type(&self) -> ColumnType {
        match &self.inner {
            TypedBuilder::NullOnly(_) => ColumnType::NullOnly,
            TypedBuilder::Boolean(_) => ColumnType::Boolean,
            TypedBuilder::Int64(_) => ColumnType::Int64,
            TypedBuilder::UInt64(_) => ColumnType::UInt64,
            TypedBuilder::Float64(_) => ColumnType::Float64,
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
                if v.saturating_abs() > MAX_EXACT_F64_INT {
                    promotions.push(TypePromotion {
                        column: col_name.to_owned(),
                        from: ColumnType::Int64,
                        to: ColumnType::Float64,
                        at_row: row_idx,
                        lossless: false,
                        detail: format!(
                            "i64 value {v} exceeds 2^53 ({MAX_EXACT_F64_INT}); cast to f64 ({}) loses precision",
                            v as f64
                        ),
                    });
                }
                b.append_value(v as f64);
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
                // Column is already VARCHAR fallback: format any incoming primitive cleanly.
                append_value_as_varchar(b, &value);
                return;
            }
            (TypedBuilder::Binary(b), BorrowedValue::Bytes(bytes)) => {
                b.append_value(bytes);
                return;
            }
            _ => {}
        }

        // Conflict path: decide whether to widen to Float64 or fall back to Utf8 (VARCHAR).
        let from_type = self.column_type();
        match (&mut self.inner, &value) {
            // Int64 -> Float64 widening
            (TypedBuilder::Int64(int_builder), BorrowedValue::Float64(new_f)) => {
                let arr = int_builder.finish();
                let mut f_builder = Float64Builder::with_capacity(arr.len() + 64);
                let mut lossy_count = 0usize;
                for i in 0..arr.len() {
                    if arr.is_null(i) {
                        f_builder.append_null();
                    } else {
                        let v = arr.value(i);
                        if v.saturating_abs() > MAX_EXACT_F64_INT {
                            lossy_count += 1;
                        }
                        f_builder.append_value(v as f64);
                    }
                }
                f_builder.append_value(*new_f);
                self.inner = TypedBuilder::Float64(f_builder);
                promotions.push(TypePromotion {
                    column: col_name.to_owned(),
                    from: from_type,
                    to: ColumnType::Float64,
                    at_row: row_idx,
                    lossless: lossy_count == 0,
                    detail: if lossy_count == 0 {
                        format!("widened {} buffered Int64 rows to Float64 losslessly", arr.len())
                    } else {
                        format!(
                            "widened {} buffered Int64 rows to Float64 with {lossy_count} value(s) exceeding 2^53 (lossy)",
                            arr.len()
                        )
                    },
                });
            }
            // All other conflicts fall back to Utf8 (DuckDB VARCHAR)
            _ => {
                let mut str_builder = self.drain_into_varchar_builder();
                append_value_as_varchar(&mut str_builder, &value);
                self.inner = TypedBuilder::Utf8(str_builder);
                promotions.push(TypePromotion {
                    column: col_name.to_owned(),
                    from: from_type,
                    to: ColumnType::Utf8,
                    at_row: row_idx,
                    lossless: true,
                    detail: format!(
                        "promoted {from_type} -> Utf8 (VARCHAR) on conflicting incoming value"
                    ),
                });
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
                let mut buf = String::with_capacity(32);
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
                    StringBuilder::with_capacity(arr.len() + 64, arr.values().len() * 2 + 64);
                for i in 0..arr.len() {
                    if arr.is_null(i) {
                        sb.append_null();
                    } else {
                        sb.append_value(encode_hex(arr.value(i)));
                    }
                }
                sb
            }
        }
    }

    /// Pad trailing NULLs up to `total_rows` and finalize into an Arrow `(DataType, ArrayRef)`.
    pub fn finish_to_len(&mut self, total_rows: usize) -> (DataType, ArrayRef) {
        let cur = self.len();
        if cur < total_rows {
            self.append_nulls(total_rows - cur);
        }
        match &mut self.inner {
            TypedBuilder::NullOnly(n) => {
                let mut sb = StringBuilder::with_capacity(*n, 0);
                sb.append_nulls(*n);
                (DataType::Utf8, Arc::new(sb.finish()))
            }
            TypedBuilder::Boolean(b) => (DataType::Boolean, Arc::new(b.finish())),
            TypedBuilder::Int64(b) => (DataType::Int64, Arc::new(b.finish())),
            TypedBuilder::UInt64(b) => (DataType::UInt64, Arc::new(b.finish())),
            TypedBuilder::Float64(b) => (DataType::Float64, Arc::new(b.finish())),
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
        BorrowedValue::Float64(v) => b.append_value(v.to_string()),
        BorrowedValue::Str(s) => b.append_value(s),
        BorrowedValue::NestedJson(s) => b.append_value(s),
        BorrowedValue::Bytes(bytes) => b.append_value(encode_hex(bytes)),
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(2 + bytes.len() * 2);
    s.push_str("0x");
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

/// Accumulates self-describing MessagePack rows for a single table into dense Arrow columns
/// using watermark NULL-backfilling (`O(present_fields)` per row).
pub struct TableCompactor {
    table_name: String,
    flush_threshold: usize,
    pub row_count: usize,
    pub columns: IndexMap<String, DynamicColumnBuilder>,
    pub promotions: Vec<TypePromotion>,
}

impl TableCompactor {
    pub fn new(table_name: impl Into<String>, flush_threshold: usize) -> Self {
        Self {
            table_name: table_name.into(),
            flush_threshold,
            row_count: 0,
            columns: IndexMap::new(),
            promotions: Vec::new(),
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

    pub fn promotions(&self) -> &[TypePromotion] {
        &self.promotions
    }

    /// Ingest a parsed frame (validating table name) using zero-allocation streaming scan.
    pub fn push_frame(&mut self, frame: &BorrowedFrame<'_>) -> Result<(), CompactorError> {
        if frame.table_name != self.table_name {
            return Err(CompactorError::TableMismatch {
                expected: self.table_name.clone(),
                actual: frame.table_name.to_owned(),
            });
        }
        self.push_row_bytes(frame.row_bytes)
    }

    /// Stream fields directly from a MessagePack map byte slice into the compactor
    /// with zero per-row `Vec` allocation.
    pub fn push_row_bytes(&mut self, row_bytes: &[u8]) -> Result<(), CompactorError> {
        let row_idx = self.row_count;
        let columns = &mut self.columns;
        let promotions = &mut self.promotions;
        visit_row_fields(row_bytes, |key, val| {
            append_field_to_map(columns, promotions, row_idx, key, val)
        })
        .map_err(|e| match e {
            ScanError::Decode(de) => CompactorError::Decode(de.to_string()),
            ScanError::Callback(ce) => ce,
        })?;
        self.row_count += 1;
        Ok(())
    }

    /// Ingest a previously deserialized `BorrowedRow<'_>`.
    pub fn push_borrowed_row(&mut self, row: &BorrowedRow<'_>) -> Result<(), CompactorError> {
        let row_idx = self.row_count;
        for (key, val) in &row.fields {
            append_field_to_map(
                &mut self.columns,
                &mut self.promotions,
                row_idx,
                key,
                val.clone(),
            )?;
        }
        self.row_count += 1;
        Ok(())
    }

    /// Finalize all builders to `row_count`, emit a unified `RecordBatch`, and reset the
    /// compactor for the next batch.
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
        self.row_count = 0;

        let schema = Arc::new(Schema::new(fields));
        let batch = RecordBatch::try_new(schema, arrays)
            .map_err(|e| CompactorError::Arrow(e.to_string()))?;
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
    // Fast lookup using `&str` avoids allocating a `String` for existing column names!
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
        let row_idx = self.row_count;
        let columns = &mut self.columns;
        let promotions = &mut self.promotions;
        visit_row_fields(row_bytes, |key, val| {
            append_field_to_map(columns, promotions, row_idx, key, val)
        })
        .map_err(|e| match e {
            ScanError::Decode(de) => CompactorError::Decode(de.to_string()),
            ScanError::Callback(ce) => ce,
        })?;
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
        self.row_count = 0;

        let schema = Arc::new(Schema::new(fields));
        let batch = RecordBatch::try_new(schema, arrays)
            .map_err(|e| CompactorError::Arrow(e.to_string()))?;
        Ok(Some(batch))
    }
}

impl Default for NaiveTableCompactor {
    fn default() -> Self {
        Self::new()
    }
}
