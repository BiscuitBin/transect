//! Prototype r3 (Option B): Self-describing MessagePack rows + consumer columnar compactor.

pub mod compactor;
pub mod consumer;
pub mod duckdb_sink;
pub mod scanner;
pub mod wire;

pub use compactor::{
    fold_column_key, format_blob_duckdb, format_f64_duckdb, format_timestamp_micros_duckdb,
    i64_loses_precision_as_f64, ColumnType, CompactorError, DynamicColumnBuilder,
    NaiveTableCompactor, TableCompactor, TypePromotion, DEFAULT_FLUSH_THRESHOLD, MAX_EXACT_F64_INT,
};
pub use consumer::{run_single_table_consumer, ConsumerConfig, ConsumerStats};
pub use duckdb_sink::{DuckDbSink, FlushReport, SinkError};
pub use scanner::{
    decode_ext_value, scan_row_rmp, visit_row_fields, BorrowedRow, BorrowedValue, RmpScanError,
};
pub use wire::{
    encode_frame_pairs, encode_frame_raw, encode_frame_struct, encode_row_pairs, BorrowedFrame,
    FrameMetadata, WireError, WireValue, FRAME_HEADER_LEN, FRAME_MAGIC, FRAME_VERSION,
};
