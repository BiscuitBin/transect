//! DuckDB setup, Arrow schema, and verification queries shared across all 4 runners.

use std::path::Path;
use std::sync::Arc;

use duckdb::arrow::datatypes::{DataType, Field, Schema};
use duckdb::Connection;

use crate::workload::ExpectedStats;

pub const CREATE_EVENTS_SQL: &str = "
CREATE TABLE events (
    event_id BIGINT NOT NULL,
    user_id BIGINT NOT NULL,
    latency_ms DOUBLE NOT NULL,
    score DOUBLE,
    is_error BOOLEAN NOT NULL,
    status_code INTEGER NOT NULL,
    service VARCHAR NOT NULL,
    endpoint VARCHAR NOT NULL,
    trace_id VARCHAR,
    payload_tag BLOB NOT NULL
);
";

pub fn events_arrow_schema() -> Arc<Schema> {
    Arc::new(Schema::new(vec![
        Field::new("event_id", DataType::Int64, false),
        Field::new("user_id", DataType::Int64, false),
        Field::new("latency_ms", DataType::Float64, false),
        Field::new("score", DataType::Float64, true),
        Field::new("is_error", DataType::Boolean, false),
        Field::new("status_code", DataType::Int32, false),
        Field::new("service", DataType::Utf8, false),
        Field::new("endpoint", DataType::Utf8, false),
        Field::new("trace_id", DataType::Utf8, true),
        Field::new("payload_tag", DataType::Binary, false),
    ]))
}

pub fn open_fresh_db(path: &Path) -> duckdb::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch(CREATE_EVENTS_SQL)?;
    Ok(conn)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerificationReport {
    pub count_all: i64,
    pub sum_event_id: i128,
    pub count_trace_id: i64,
    pub count_score: i64,
    pub error_count: i64,
    pub sum_payload_bytes: i64,
}

pub fn verify_events_table(
    conn: &Connection,
    expected: &ExpectedStats,
    format_name: &str,
) -> duckdb::Result<VerificationReport> {
    // Primary assertion mandated by the prompt:
    let (count_all, sum_event_id, count_trace_id): (i64, i128, i64) = conn.query_row(
        "SELECT count(*), sum(event_id), count(trace_id) FROM events",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;

    assert_eq!(
        count_all, expected.row_count,
        "[{format_name}] count(*) mismatch"
    );
    assert_eq!(
        sum_event_id, expected.sum_event_id,
        "[{format_name}] sum(event_id) mismatch"
    );
    assert_eq!(
        count_trace_id, expected.count_trace_id,
        "[{format_name}] count(trace_id) mismatch"
    );

    // Secondary column integrity assertions (nullable double, bool, blob length):
    let (count_score, error_count, sum_payload_bytes): (i64, i64, i64) = conn.query_row(
        "SELECT count(score), sum(CASE WHEN is_error THEN 1 ELSE 0 END)::BIGINT, sum(octet_length(payload_tag))::BIGINT FROM events",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;

    assert_eq!(
        count_score, expected.count_score,
        "[{format_name}] count(score) mismatch"
    );
    assert_eq!(
        error_count, expected.error_count,
        "[{format_name}] error_count mismatch"
    );
    assert_eq!(
        sum_payload_bytes, expected.sum_payload_bytes,
        "[{format_name}] sum(octet_length(payload_tag)) mismatch"
    );

    Ok(VerificationReport {
        count_all,
        sum_event_id,
        count_trace_id,
        count_score,
        error_count,
        sum_payload_bytes,
    })
}
