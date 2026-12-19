//! DuckDB setup, Arrow schema, and verification queries shared across all runners.

use std::path::Path;
use std::sync::Arc;

use duckdb::arrow::datatypes::{DataType, Field, Schema};
use duckdb::vtab::arrow::ArrowVTab;
use duckdb::Connection;

use crate::workload::{ExpectedStats, LogicalEvent};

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

/// Opens a fresh on-disk DuckDB database and registers `ArrowVTab` upfront during setup
/// (strictly outside any benchmark timer).
pub fn open_fresh_db_with_arrow_vtab(path: &Path) -> duckdb::Result<Connection> {
    let conn = open_fresh_db(path)?;
    conn.register_table_function::<ArrowVTab>("arrow")?;
    Ok(conn)
}

/// Queries the runtime bundled DuckDB version via `SELECT version()`.
pub fn query_duckdb_version(conn: &Connection) -> duckdb::Result<String> {
    conn.query_row("SELECT version()", [], |row| row.get(0))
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

/// Untimed row-level verification: reads the entire `events` table ordered by `event_id` and
/// compares all 10 columns against `expected_events` (which must be sorted by `event_id`).
pub fn verify_all_rows_exact(
    conn: &Connection,
    expected_events: &[&LogicalEvent],
    format_name: &str,
) -> duckdb::Result<()> {
    let mut stmt = conn.prepare(
        "SELECT event_id, user_id, latency_ms, score, is_error, status_code, service, endpoint, trace_id, payload_tag \
         FROM events ORDER BY event_id",
    )?;
    let mut rows = stmt.query([])?;
    let mut seen = 0usize;

    while let Some(row) = rows.next()? {
        assert!(
            seen < expected_events.len(),
            "[{format_name}] stored table has more rows than expected ({})",
            expected_events.len()
        );
        let exp = &expected_events[seen].row;

        let event_id: i64 = row.get(0)?;
        let user_id: i64 = row.get(1)?;
        let latency_ms: f64 = row.get(2)?;
        let score: Option<f64> = row.get(3)?;
        let is_error: bool = row.get(4)?;
        let status_code: i32 = row.get(5)?;
        let service: String = row.get(6)?;
        let endpoint: String = row.get(7)?;
        let trace_id: Option<String> = row.get(8)?;
        let payload_tag: Vec<u8> = row.get(9)?;

        assert_eq!(event_id, exp.event_id, "[{format_name}] row {seen} event_id");
        assert_eq!(user_id, exp.user_id, "[{format_name}] row {seen} user_id");
        assert_eq!(
            latency_ms.to_bits(),
            exp.latency_ms.to_bits(),
            "[{format_name}] row {seen} latency_ms"
        );
        assert_eq!(
            score.map(f64::to_bits),
            exp.score.map(f64::to_bits),
            "[{format_name}] row {seen} score"
        );
        assert_eq!(is_error, exp.is_error, "[{format_name}] row {seen} is_error");
        assert_eq!(
            status_code, exp.status_code,
            "[{format_name}] row {seen} status_code"
        );
        assert_eq!(service, exp.service, "[{format_name}] row {seen} service");
        assert_eq!(endpoint, exp.endpoint, "[{format_name}] row {seen} endpoint");
        assert_eq!(trace_id, exp.trace_id, "[{format_name}] row {seen} trace_id");
        assert_eq!(
            payload_tag, exp.payload_tag,
            "[{format_name}] row {seen} payload_tag"
        );

        seen += 1;
    }

    assert_eq!(
        seen,
        expected_events.len(),
        "[{format_name}] row-level scan saw {seen} rows, expected {}",
        expected_events.len()
    );
    Ok(())
}

/// Untimed row-level verification for the drifted 100k workload where rows with
/// `(event_id - 1) % 10 < 3` omit `score` and `trace_id` (so both must be SQL NULL).
pub fn verify_all_rows_exact_drifted(
    conn: &Connection,
    expected_events: &[&LogicalEvent],
    format_name: &str,
) -> duckdb::Result<()> {
    let mut stmt = conn.prepare(
        "SELECT event_id, user_id, latency_ms, score, is_error, status_code, service, endpoint, trace_id, payload_tag \
         FROM events ORDER BY event_id",
    )?;
    let mut rows = stmt.query([])?;
    let mut seen = 0usize;

    while let Some(row) = rows.next()? {
        assert!(seen < expected_events.len());
        let exp = &expected_events[seen].row;
        let omit_optional = (exp.event_id - 1) % 10 < 3;
        let exp_score = if omit_optional { None } else { exp.score };
        let exp_trace = if omit_optional {
            None
        } else {
            exp.trace_id.as_deref()
        };

        let event_id: i64 = row.get(0)?;
        let user_id: i64 = row.get(1)?;
        let latency_ms: f64 = row.get(2)?;
        let score: Option<f64> = row.get(3)?;
        let is_error: bool = row.get(4)?;
        let status_code: i32 = row.get(5)?;
        let service: String = row.get(6)?;
        let endpoint: String = row.get(7)?;
        let trace_id: Option<String> = row.get(8)?;
        let payload_tag: Vec<u8> = row.get(9)?;

        assert_eq!(event_id, exp.event_id, "[{format_name}] row {seen} event_id");
        assert_eq!(user_id, exp.user_id, "[{format_name}] row {seen} user_id");
        assert_eq!(
            latency_ms.to_bits(),
            exp.latency_ms.to_bits(),
            "[{format_name}] row {seen} latency_ms"
        );
        assert_eq!(
            score.map(f64::to_bits),
            exp_score.map(f64::to_bits),
            "[{format_name}] row {seen} score"
        );
        assert_eq!(is_error, exp.is_error, "[{format_name}] row {seen} is_error");
        assert_eq!(
            status_code, exp.status_code,
            "[{format_name}] row {seen} status_code"
        );
        assert_eq!(service, exp.service, "[{format_name}] row {seen} service");
        assert_eq!(endpoint, exp.endpoint, "[{format_name}] row {seen} endpoint");
        assert_eq!(
            trace_id.as_deref(),
            exp_trace,
            "[{format_name}] row {seen} trace_id"
        );
        assert_eq!(
            payload_tag, exp.payload_tag,
            "[{format_name}] row {seen} payload_tag"
        );

        seen += 1;
    }

    assert_eq!(seen, expected_events.len());
    Ok(())
}
