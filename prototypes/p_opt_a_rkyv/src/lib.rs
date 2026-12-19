//! Standalone prototype for Option A: `rkyv` (v0.8) zero-copy archived rows
//! over aligned buffers directly into DuckDB's `Appender::append_row`.

pub mod consumer;
pub mod schema;
pub mod wire;
