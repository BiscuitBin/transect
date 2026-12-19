//! Wire message definitions, rkyv serialization/access helpers, and zero-copy
//! DuckDB `ValueRef` / `ToSql` adapters.

use duckdb::types::{TimeUnit, ToSqlOutput, ValueRef};
use duckdb::ToSql;
use rkyv::rancor::Error as RkyvError;
use rkyv::util::AlignedVec;
use rkyv::{Archive, Deserialize, Serialize};

/// Dynamic column value carried inside a [`WireMessage`].
#[derive(Archive, Serialize, Deserialize, Debug, Clone, PartialEq)]
#[rkyv(derive(Debug))]
pub enum WireValue {
    Null,
    Bool(bool),
    Int64(i64),
    Float64(f64),
    Str(String),
    Bytes(Vec<u8>),
    TimestampMicros(i64),
}

/// Single-row envelope plus dynamic column values archived with `rkyv`.
#[derive(Archive, Serialize, Deserialize, Debug, Clone, PartialEq)]
#[rkyv(derive(Debug))]
pub struct WireMessage {
    pub producer_id: u32,
    pub schema_id: u32,
    pub timestamp_us: i64,
    pub routing_meta: Vec<(String, String)>,
    pub values: Vec<WireValue>,
}

/// Serialize a [`WireMessage`] into an aligned [`AlignedVec`] suitable for
/// zero-copy transfer across an in-process queue or shared-memory boundary.
pub fn encode_message(msg: &WireMessage) -> Result<AlignedVec, RkyvError> {
    rkyv::to_bytes::<RkyvError>(msg)
}

/// Validate and access an archived [`WireMessage`] using `rkyv::access`
/// (`bytecheck` validation enabled via `rkyv` default features).
#[inline]
pub fn access_validated(bytes: &[u8]) -> Result<&ArchivedWireMessage, RkyvError> {
    rkyv::access::<ArchivedWireMessage, RkyvError>(bytes)
}

/// Access an archived [`WireMessage`] without running `bytecheck` validation
/// (for trusted local shared-memory paths).
///
/// # Safety
///
/// `bytes` must be properly aligned for [`ArchivedWireMessage`] and must
/// contain a valid, unmodified `rkyv` archive produced from [`WireMessage`].
#[inline]
pub unsafe fn access_trusted(bytes: &[u8]) -> &ArchivedWireMessage {
    // SAFETY: Caller upholds alignment and archive validity preconditions.
    unsafe { rkyv::access_unchecked::<ArchivedWireMessage>(bytes) }
}

/// Borrow a DuckDB [`ValueRef`] directly from an [`ArchivedWireValue`].
///
/// For `Str` and `Bytes`, the returned `ValueRef::Text` / `ValueRef::Blob`
/// borrows the slice directly from the underlying `AlignedVec` buffer without
/// allocating or copying.
#[inline]
pub fn archived_value_to_ref(value: &ArchivedWireValue) -> ValueRef<'_> {
    match value {
        ArchivedWireValue::Null => ValueRef::Null,
        ArchivedWireValue::Bool(b) => ValueRef::Boolean(*b),
        ArchivedWireValue::Int64(n) => ValueRef::BigInt(n.to_native()),
        ArchivedWireValue::Float64(x) => ValueRef::Double(x.to_native()),
        ArchivedWireValue::Str(s) => ValueRef::Text(s.as_str().as_bytes()),
        ArchivedWireValue::Bytes(b) => ValueRef::Blob(b.as_slice()),
        ArchivedWireValue::TimestampMicros(us) => {
            ValueRef::Timestamp(TimeUnit::Microsecond, us.to_native())
        }
    }
}

/// A single positional column parameter yielded into `duckdb::appender_params_from_iter`.
///
/// Either borrows an [`ArchivedWireValue`] from the received buffer or pads a
/// trailing/missing column with SQL `NULL` after additive schema evolution.
#[derive(Copy, Clone, Debug)]
pub enum BorrowedField<'a> {
    Value(&'a ArchivedWireValue),
    Null,
}

impl ToSql for BorrowedField<'_> {
    #[inline]
    fn to_sql(&self) -> duckdb::Result<ToSqlOutput<'_>> {
        let value_ref = match self {
            Self::Null => ValueRef::Null,
            Self::Value(v) => archived_value_to_ref(v),
        };
        Ok(ToSqlOutput::Borrowed(value_ref))
    }
}
