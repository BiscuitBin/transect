use crate::format::{TapeError, TapeValue};
use crate::view::RowTapeView;
use duckdb::types::{TimeUnit, ToSqlOutput, ValueRef};
use duckdb::{Appender, Error as DuckError, Result as DuckResult, ToSql, appender_params_from_iter};

impl<'buf> TapeValue<'buf> {
    /// Convert directly to a zero-copy borrowed [`duckdb::types::ValueRef`].
    ///
    /// For `Utf8` and `Bytes`, the returned `ValueRef` borrows the exact byte slice
    /// inside the underlying `RowTape` buffer without allocating a `String` or `Vec<u8>`.
    #[inline]
    pub const fn to_duckdb_value_ref(&self) -> ValueRef<'buf> {
        match *self {
            TapeValue::Null => ValueRef::Null,
            TapeValue::Bool(b) => ValueRef::Boolean(b),
            TapeValue::I64(v) => ValueRef::BigInt(v),
            TapeValue::F64(v) => ValueRef::Double(v),
            TapeValue::TimestampUs(us) => ValueRef::Timestamp(TimeUnit::Microsecond, us),
            TapeValue::Utf8(s) => ValueRef::Text(s.as_bytes()),
            TapeValue::Bytes(b) => ValueRef::Blob(b),
        }
    }
}

impl ToSql for TapeValue<'_> {
    #[inline]
    fn to_sql(&self) -> DuckResult<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::Borrowed(self.to_duckdb_value_ref()))
    }
}

/// Thin `ToSql` adapter around `Result<TapeValue<'buf>, TapeError>` so `RowTapeView::iter()`
/// can stream directly into `duckdb::appender_params_from_iter` without allocating a `Vec<TapeValue>`.
struct BorrowedTapeCell<'buf>(Result<TapeValue<'buf>, TapeError>);

impl ToSql for BorrowedTapeCell<'_> {
    #[inline]
    fn to_sql(&self) -> DuckResult<ToSqlOutput<'_>> {
        match &self.0 {
            Ok(v) => Ok(ToSqlOutput::Borrowed(v.to_duckdb_value_ref())),
            Err(e) => Err(DuckError::ToSqlConversionFailure(Box::new(e.clone()))),
        }
    }
}

/// Append a decoded [`RowTapeView`] into a DuckDB [`Appender`] via `Appender::append_row`
/// using zero-copy borrowed [`ValueRef`]s.
///
/// Note on `duckdb 1.20001.0`: `ValueRef<'a>` itself does not implement `ToSql`; instead,
/// `ToSql::to_sql` returns `ToSqlOutput::Borrowed(ValueRef<'a>)`, which `Appender::append_row`
/// binds directly to `duckdb_append_varchar_length` / `duckdb_append_blob` / primitive FFI
/// calls without cloning strings or blobs.
#[inline]
pub fn append_row_tape(appender: &mut Appender<'_>, view: &RowTapeView<'_>) -> DuckResult<()> {
    appender.append_row(appender_params_from_iter(
        view.iter().map(BorrowedTapeCell),
    ))
}
