//! Prototype r3 (Option B): Self-describing MessagePack rows + consumer columnar compactor.

pub mod compactor;
pub mod duckdb_sink;
pub mod scanner;
pub mod wire;

pub use compactor::{
    ColumnType, CompactorError, DynamicColumnBuilder, NaiveTableCompactor, TableCompactor,
    TypePromotion, DEFAULT_FLUSH_THRESHOLD, MAX_EXACT_F64_INT,
};
pub use duckdb_sink::{DuckDbSink, FlushReport, SinkError};
pub use scanner::{scan_row_rmp, visit_row_fields, BorrowedRow, BorrowedValue, RmpScanError};
pub use wire::{
    encode_frame_pairs, encode_frame_raw, encode_frame_struct, encode_row_pairs, BorrowedFrame,
    FrameMetadata, WireError, WireValue, FRAME_HEADER_LEN, FRAME_MAGIC, FRAME_VERSION,
};
