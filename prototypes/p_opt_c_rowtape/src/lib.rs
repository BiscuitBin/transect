#![forbid(unsafe_code)]

//! Prototype Option C: custom binary `RowTape` wire format for polyglot FFI and DuckDB ingestion.
//!
//! See `SPEC.md` for the wire format specification and `FINDINGS.md` for measured results.

pub mod builder;
pub mod duckdb_bridge;
pub mod format;
pub mod schema;
pub mod view;

pub use builder::RowTapeBuilder;
pub use duckdb_bridge::append_row_tape;
pub use format::{
    FLAG_HAS_OFFSET_TABLE, FLAG_NAMED, FLAGS_VALID_MASK, HEADER_LEN, MAGIC_VERSION, RowHeader,
    SliceSink, TapeError, TapeSink, TapeValue, TypeTag,
};
pub use schema::{ColumnDef, ColumnType, Schema, SchemaDictionary};
pub use view::{RowTapeIter, RowTapeNamedIter, RowTapeView};
