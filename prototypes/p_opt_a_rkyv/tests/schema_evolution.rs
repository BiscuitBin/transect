//! Integration test for Hypothesis 2: concurrent additive schema evolution
//! in-flight without re-serializing queued older-version messages.
//!
//! Schema choice note (prompt says both "5 fields" in Hypothesis 2 and
//! "4 columns" in Test 2 for v1):
//! We chose **5 columns** for v1 (`schema_id = 1`) and **7 columns** for v2
//! (`schema_id = 2`, adding `extra_tag VARCHAR` and `extra_metric DOUBLE`) so
//! that all 7 `WireValue` variants (`Int64`, `Bool`, `TimestampMicros`, `Str`,
//! `Bytes`, `Float64`, and `Null` via padding) are exercised end-to-end into
//! DuckDB and verified on read-back.

use crossbeam_channel::bounded;
use duckdb::Connection;
use duckdb::types::{TimeUnit, Value};
use p_opt_a_rkyv::consumer::{ConsumerError, DuckDbConsumer};
use p_opt_a_rkyv::schema::{ColumnDef, SchemaDef, SchemaError, SchemaRegistry};
use p_opt_a_rkyv::wire::{WireMessage, WireValue, encode_message};
use rkyv::util::AlignedVec;
use std::sync::Arc;
use std::sync::Barrier;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use tempfile::TempDir;

const V1_ROWS: usize = 500;
const V2_ROWS: usize = 500;
const V1_PRE_BARRIER: usize = 25;
const V1_FIRST_WAVE_END: usize = 250;
const V2_FIRST_WAVE_END: usize = 250;

fn schema_v1() -> SchemaDef {
    SchemaDef {
        schema_id: 1,
        columns: vec![
            ColumnDef::new("row_id", "BIGINT"),
            ColumnDef::new("is_active", "BOOLEAN"),
            ColumnDef::new("event_ts", "TIMESTAMP"),
            ColumnDef::new("label", "VARCHAR"),
            ColumnDef::new("payload", "BLOB"),
        ],
    }
}

fn schema_v2() -> SchemaDef {
    let mut cols = schema_v1().columns;
    cols.push(ColumnDef::new("extra_tag", "VARCHAR"));
    cols.push(ColumnDef::new("extra_metric", "DOUBLE"));
    SchemaDef {
        schema_id: 2,
        columns: cols,
    }
}

fn make_v1_message(i: usize) -> WireMessage {
    let row_id = 10_000 + i as i64;
    let ts_us = 1_735_100_000_000_000 + (i as i64) * 100;
    WireMessage {
        producer_id: 1,
        schema_id: 1,
        timestamp_us: ts_us,
        routing_meta: vec![("producer".to_owned(), "p1-v1".to_owned())],
        values: vec![
            WireValue::Int64(row_id),
            WireValue::Bool(i % 2 == 0),
            WireValue::TimestampMicros(ts_us),
            WireValue::Str(format!("v1_label_{i:04}")),
            WireValue::Bytes(vec![0x11, (i & 0xFF) as u8, ((i >> 8) & 0xFF) as u8]),
        ],
    }
}

fn make_v2_message(i: usize) -> WireMessage {
    let row_id = 20_000 + i as i64;
    let ts_us = 1_735_200_000_000_000 + (i as i64) * 100;
    WireMessage {
        producer_id: 2,
        schema_id: 2,
        timestamp_us: ts_us,
        routing_meta: vec![("producer".to_owned(), "p2-v2".to_owned())],
        values: vec![
            WireValue::Int64(row_id),
            WireValue::Bool(i % 3 == 0),
            WireValue::TimestampMicros(ts_us),
            WireValue::Str(format!("v2_label_{i:04}")),
            WireValue::Bytes(vec![0x22, (i & 0xFF) as u8, ((i >> 8) & 0xFF) as u8]),
            WireValue::Str(format!("extra_tag_{i:04}")),
            WireValue::Float64((i as f64) * 1.5 + 0.125),
        ],
    }
}

#[test]
fn test_additive_schema_evolution_in_flight() {
    let tmp_dir = TempDir::new().expect("temp dir");
    let db_path = tmp_dir.path().join("evolution.duckdb");
    let conn = Connection::open(&db_path).expect("open temp duckdb");

    let mut registry = SchemaRegistry::new(schema_v1()).expect("init v1 registry");
    registry.register_known_schema(schema_v2());

    let mut consumer = DuckDbConsumer::create(conn, "events", registry).expect("create events");

    // Bounded channel forces real backpressure and interleaving between concurrent producers.
    let (tx, rx) = bounded::<AlignedVec>(32);
    let tx_p1 = tx.clone();
    let tx_p2 = tx;

    let start_barrier = Arc::new(Barrier::new(2));
    let alter_completed = Arc::new(AtomicBool::new(false));
    let consumer_done = Arc::new(AtomicBool::new(false));

    let p1_barrier = Arc::clone(&start_barrier);
    let p1_alter = Arc::clone(&alter_completed);
    let p1_done = Arc::clone(&consumer_done);

    // Producer 1 (v1, 5 columns)
    let p1_handle = thread::spawn(move || {
        // Send a small initial burst so the consumer starts on the v1 appender.
        for i in 0..V1_PRE_BARRIER {
            let buf = encode_message(&make_v1_message(i)).expect("encode v1 pre");
            tx_p1.send(buf).expect("send v1 pre");
        }

        // Synchronize with Producer 2 so both threads race concurrently on the queue.
        p1_barrier.wait();

        for i in V1_PRE_BARRIER..V1_FIRST_WAVE_END {
            let buf = encode_message(&make_v1_message(i)).expect("encode v1 wave 1");
            tx_p1.send(buf).expect("send v1 wave 1");
            if i % 8 == 0 {
                thread::yield_now();
            }
        }

        // Wait until the consumer has executed ALTER TABLE for v2 so the second
        // wave deterministically tests in-flight v1 rows arriving *after* ALTER.
        while !p1_alter.load(Ordering::Acquire) {
            if p1_done.load(Ordering::Acquire) {
                break;
            }
            thread::yield_now();
        }

        for i in V1_FIRST_WAVE_END..V1_ROWS {
            let buf = encode_message(&make_v1_message(i)).expect("encode v1 wave 2");
            tx_p1.send(buf).expect("send v1 wave 2");
            if i % 8 == 0 {
                thread::yield_now();
            }
        }
    });

    let p2_barrier = Arc::clone(&start_barrier);
    // Producer 2 (v2, 7 columns: adds extra_tag and extra_metric)
    let p2_handle = thread::spawn(move || {
        p2_barrier.wait();

        for i in 0..V2_FIRST_WAVE_END {
            let buf = encode_message(&make_v2_message(i)).expect("encode v2 wave 1");
            tx_p2.send(buf).expect("send v2 wave 1");
            if i % 8 == 0 {
                thread::yield_now();
            }
        }

        for i in V2_FIRST_WAVE_END..V2_ROWS {
            let buf = encode_message(&make_v2_message(i)).expect("encode v2 wave 2");
            tx_p2.send(buf).expect("send v2 wave 2");
            if i % 8 == 0 {
                thread::yield_now();
            }
        }
    });

    let stats = consumer
        .drain_validated(&rx, Some(&alter_completed))
        .expect("consumer drain");
    consumer_done.store(true, Ordering::Release);

    p1_handle.join().expect("producer 1 join");
    p2_handle.join().expect("producer 2 join");

    println!("=== Additive Schema Evolution Stats ===");
    println!("  total rows_appended    = {}", stats.rows_appended);
    println!("  alter_count            = {}", stats.alter_count);
    println!("  v1_rows_before_alter   = {}", stats.v1_rows_before_alter);
    println!("  v1_rows_after_alter    = {}", stats.v1_rows_after_alter);
    println!("  v2_rows_appended       = {}", stats.v2_rows_appended);

    assert_eq!(stats.alter_count, 1, "table must be altered exactly once");
    assert_eq!(stats.rows_appended, V1_ROWS + V2_ROWS);
    assert!(
        stats.v1_rows_before_alter >= 1,
        "at least one v1 row must be appended before ALTER TABLE (got {})",
        stats.v1_rows_before_alter
    );
    assert!(
        stats.v1_rows_after_alter >= 1,
        "at least one v1 row must be appended after ALTER TABLE (got {})",
        stats.v1_rows_after_alter
    );
    assert_eq!(
        stats.v1_rows_before_alter + stats.v1_rows_after_alter,
        V1_ROWS
    );
    assert_eq!(stats.v2_rows_appended, V2_ROWS);

    // Inspect evolved table schema via PRAGMA table_info.
    let conn = consumer.connection();
    let mut pragma_stmt = conn
        .prepare("PRAGMA table_info('events')")
        .expect("prepare pragma");
    let col_info: Vec<(String, String)> = pragma_stmt
        .query_map([], |r| Ok((r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
        .expect("query pragma")
        .map(|r| r.expect("pragma row"))
        .collect();
    println!("  evolved DuckDB columns = {col_info:?}");
    assert_eq!(col_info.len(), 7);
    assert_eq!(col_info[5].0, "extra_tag");
    assert_eq!(col_info[6].0, "extra_metric");

    // Aggregate counts & NULL checks.
    let total_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
        .expect("total count");
    let v1_null_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM events WHERE row_id >= 10000 AND row_id < 20000 AND extra_tag IS NULL AND extra_metric IS NULL",
            [],
            |r| r.get(0),
        )
        .expect("v1 null count");
    let v2_non_null_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM events WHERE row_id >= 20000 AND extra_tag IS NOT NULL AND extra_metric IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .expect("v2 non-null count");
    println!(
        "  SQL verification: total={total_count}, v1_with_nulls={v1_null_count}, v2_with_values={v2_non_null_count}"
    );
    assert_eq!(total_count, (V1_ROWS + V2_ROWS) as i64);
    assert_eq!(v1_null_count, V1_ROWS as i64);
    assert_eq!(v2_non_null_count, V2_ROWS as i64);

    // Exact value verification across every single row in DuckDB.
    let mut stmt = conn
        .prepare(
            "SELECT row_id, is_active, event_ts, label, payload, extra_tag, extra_metric FROM events ORDER BY row_id",
        )
        .expect("prepare select all");
    let mut rows = stmt.query([]).expect("query all rows");

    let mut seen_v1 = 0_usize;
    let mut seen_v2 = 0_usize;
    while let Some(row) = rows.next().expect("next row") {
        let row_id: i64 = row.get(0).expect("row_id");
        let is_active: bool = row.get(1).expect("is_active");
        let event_ts: Value = row.get(2).expect("event_ts");
        let label: String = row.get(3).expect("label");
        let payload: Vec<u8> = row.get(4).expect("payload");
        let extra_tag: Option<String> = row.get(5).expect("extra_tag");
        let extra_metric: Option<f64> = row.get(6).expect("extra_metric");

        if row_id < 20_000 {
            let i = (row_id - 10_000) as usize;
            let expected_ts = 1_735_100_000_000_000 + (i as i64) * 100;
            assert_eq!(is_active, i % 2 == 0);
            assert_eq!(
                event_ts,
                Value::Timestamp(TimeUnit::Microsecond, expected_ts)
            );
            assert_eq!(label, format!("v1_label_{i:04}"));
            assert_eq!(
                payload,
                vec![0x11, (i & 0xFF) as u8, ((i >> 8) & 0xFF) as u8]
            );
            assert_eq!(extra_tag, None);
            assert_eq!(extra_metric, None);
            seen_v1 += 1;
        } else {
            let i = (row_id - 20_000) as usize;
            let expected_ts = 1_735_200_000_000_000 + (i as i64) * 100;
            assert_eq!(is_active, i % 3 == 0);
            assert_eq!(
                event_ts,
                Value::Timestamp(TimeUnit::Microsecond, expected_ts)
            );
            assert_eq!(label, format!("v2_label_{i:04}"));
            assert_eq!(
                payload,
                vec![0x22, (i & 0xFF) as u8, ((i >> 8) & 0xFF) as u8]
            );
            assert_eq!(
                extra_tag.as_deref(),
                Some(format!("extra_tag_{i:04}").as_str())
            );
            assert_eq!(extra_metric, Some((i as f64) * 1.5 + 0.125));
            seen_v2 += 1;
        }
    }
    assert_eq!(seen_v1, V1_ROWS);
    assert_eq!(seen_v2, V2_ROWS);
    println!("  exact row-by-row read-back verified: {seen_v1} v1 rows + {seen_v2} v2 rows");

    // Negative check: unknown schema_id and field-count mismatch return clean errors.
    let (err_tx, err_rx) = bounded::<AlignedVec>(2);
    let mut bad_schema = make_v1_message(0);
    bad_schema.schema_id = 99;
    err_tx
        .send(encode_message(&bad_schema).expect("encode bad schema"))
        .expect("send bad schema");
    drop(err_tx);
    let err = consumer
        .drain_validated(&err_rx, None)
        .expect_err("unknown schema_id must fail cleanly");
    assert!(matches!(
        err,
        ConsumerError::Schema(SchemaError::UnknownSchema(99))
    ));

    let (err_tx2, err_rx2) = bounded::<AlignedVec>(2);
    let mut short_v1 = make_v1_message(0);
    short_v1.values.pop();
    err_tx2
        .send(encode_message(&short_v1).expect("encode short v1"))
        .expect("send short v1");
    drop(err_tx2);
    let err2 = consumer
        .drain_validated(&err_rx2, None)
        .expect_err("mismatched field count must fail cleanly");
    assert!(matches!(
        err2,
        ConsumerError::Schema(SchemaError::FieldCountMismatch {
            schema_id: 1,
            expected: 5,
            actual: 4
        })
    ));
    println!("  negative schema checks passed: {err}; {err2}");
}
