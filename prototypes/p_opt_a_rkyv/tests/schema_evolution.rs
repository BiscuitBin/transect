//! Integration tests for Hypothesis 2: concurrent additive schema evolution
//! in-flight without re-serializing queued older-version messages, positional
//! column-count and stale-appender controls, multi-ADD COLUMN probe, and
//! reordered / mid-message additive schema v3.
//!
//! Schema choice note (prompt says both "5 fields" in Hypothesis 2 and
//! "4 columns" in Test 2 for v1):
//! We chose **5 columns** for v1 (`schema_id = 1`) and **7 columns** for v2
//! (`schema_id = 2`, adding `extra_tag VARCHAR` and `extra_metric DOUBLE`) so
//! that all 7 `WireValue` variants (`Int64`, `Bool`, `TimestampMicros`, `Str`,
//! `Bytes`, `Float64`, and `Null` via padding) are exercised end-to-end into
//! DuckDB and verified on read-back.

use crossbeam_channel::bounded;
use duckdb::types::{TimeUnit, Value};
use duckdb::{Connection, appender_params_from_iter};
use p_opt_a_rkyv::consumer::{ConsumerError, DuckDbConsumer};
use p_opt_a_rkyv::schema::{ColumnDef, SchemaDef, SchemaError, SchemaRegistry};
use p_opt_a_rkyv::wire::{BorrowedField, WireMessage, WireValue, access_validated, encode_message};
use rkyv::util::AlignedVec;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;

const V1_ROWS: usize = 500;
const V2_ROWS: usize = 500;
const PRE_SEED_V1_BEFORE_V2: usize = 10;
const SENTINEL_V1_INDEX: usize = 10;
const SENTINEL_V1_ROW_ID: i64 = 10_000 + SENTINEL_V1_INDEX as i64;
const V1_FIRST_WAVE_END: usize = 250;
const V2_FIRST_WAVE_END: usize = 250;
const ALTER_WAIT_DEADLINE: Duration = Duration::from_secs(10);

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

/// Third schema (Item 16): reordered fields AND a new additive column
/// `priority BIGINT` placed at index 1 (NOT last in the message).
fn schema_v3_reordered_mid_new_col() -> SchemaDef {
    SchemaDef {
        schema_id: 3,
        columns: vec![
            ColumnDef::new("label", "VARCHAR"),
            ColumnDef::new("priority", "BIGINT"),
            ColumnDef::new("row_id", "BIGINT"),
            ColumnDef::new("extra_metric", "DOUBLE"),
            ColumnDef::new("is_active", "BOOLEAN"),
            ColumnDef::new("payload", "BLOB"),
            ColumnDef::new("event_ts", "TIMESTAMP"),
            ColumnDef::new("extra_tag", "VARCHAR"),
        ],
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

fn make_v3_message(i: usize) -> WireMessage {
    let row_id = 30_000 + i as i64;
    let ts_us = 1_735_300_000_000_000 + (i as i64) * 100;
    let priority = 100 + (i as i64) * 7;
    WireMessage {
        producer_id: 3,
        schema_id: 3,
        timestamp_us: ts_us,
        routing_meta: vec![("producer".to_owned(), "p3-v3".to_owned())],
        values: vec![
            WireValue::Str(format!("v3_label_{i:04}")),
            WireValue::Int64(priority),
            WireValue::Int64(row_id),
            WireValue::Float64((i as f64) * 2.25 + 0.5),
            WireValue::Bool(i % 5 == 0),
            WireValue::Bytes(vec![0x33, (i & 0xFF) as u8, ((i >> 8) & 0xFF) as u8]),
            WireValue::TimestampMicros(ts_us),
            WireValue::Str(format!("v3_tag_{i:04}")),
        ],
    }
}

#[test]
fn test_additive_schema_evolution_in_flight() {
    let tmp_dir = TempDir::new().expect("temp dir");
    let db_path = tmp_dir.path().join("evolution.duckdb");
    let conn = Connection::open(&db_path).expect("open temp duckdb");

    let mut registry = SchemaRegistry::new(schema_v1()).expect("init v1 registry");
    // Item 18: Verify conflicting re-registration is refused and identical re-registration is ok.
    registry
        .register_known_schema(schema_v1())
        .expect("idempotent re-registration of identical v1 must succeed");
    let conflicting_v1 = SchemaDef {
        schema_id: 1,
        columns: vec![ColumnDef::new("row_id", "BIGINT")],
    };
    let conflict_err = registry
        .register_known_schema(conflicting_v1)
        .expect_err("conflicting re-registration under active schema_id=1 must fail");
    assert_eq!(
        conflict_err,
        SchemaError::ConflictingRegistration { schema_id: 1 }
    );

    registry
        .register_known_schema(schema_v2())
        .expect("register v2 schema");

    let mut consumer = DuckDbConsumer::create(conn, "events", registry).expect("create events");

    // Item 11: Serialize EVERY v1 buffer BEFORE Producer 2 creates or sends any v2 message.
    let mut pre_encoded_v1: VecDeque<AlignedVec> = (0..V1_ROWS)
        .map(|i| encode_message(&make_v1_message(i)).expect("pre-encode v1"))
        .collect();
    assert_eq!(pre_encoded_v1.len(), V1_ROWS);

    // Bounded channel (capacity 32 > 12 seeded items) forces real backpressure and interleaving.
    let (tx, rx) = bounded::<AlignedVec>(32);
    let tx_p1 = tx.clone();
    let tx_p2 = tx;

    let b_after_v1_prefix = Arc::new(Barrier::new(2));
    let b_after_v2_first = Arc::new(Barrier::new(2));
    let b_start_concurrent = Arc::new(Barrier::new(3));
    let alter_completed = Arc::new(AtomicBool::new(false));
    let consumer_done = Arc::new(AtomicBool::new(false));

    let p1_b1 = Arc::clone(&b_after_v1_prefix);
    let p1_b2 = Arc::clone(&b_after_v2_first);
    let p1_b3 = Arc::clone(&b_start_concurrent);
    let p1_alter = Arc::clone(&alter_completed);
    let p1_done = Arc::clone(&consumer_done);

    // Producer 1 (v1, 5 columns — sending exclusively pre-encoded AlignedVec buffers)
    let p1_handle = thread::spawn(move || {
        // Seed 10 v1 rows into FIFO channel before v2[0].
        for _ in 0..PRE_SEED_V1_BEFORE_V2 {
            let buf = pre_encoded_v1.pop_front().expect("v1 prefix buf");
            tx_p1.send(buf).expect("send v1 prefix");
        }
        p1_b1.wait();

        // Wait until Producer 2 has enqueued v2[0] (row_id 20_000).
        p1_b2.wait();

        // Enqueue identified sentinel v1 row (row_id 10_010) directly behind v2[0]
        // BEFORE the consumer has started draining or executed ALTER TABLE.
        let sentinel_buf = pre_encoded_v1.pop_front().expect("sentinel v1 buf");
        tx_p1.send(sentinel_buf).expect("send sentinel v1");

        // Release consumer + both producers for concurrent execution.
        p1_b3.wait();

        for i in (SENTINEL_V1_INDEX + 1)..V1_FIRST_WAVE_END {
            let buf = pre_encoded_v1.pop_front().expect("v1 wave 1 buf");
            tx_p1.send(buf).expect("send v1 wave 1");
            if i % 8 == 0 {
                thread::yield_now();
            }
        }

        // Item 15: Wait for ALTER signal with a hard deadline so a lost signal fails instead of hanging.
        let deadline = Instant::now() + ALTER_WAIT_DEADLINE;
        while !p1_alter.load(Ordering::Acquire) {
            if p1_done.load(Ordering::Acquire) {
                panic!("consumer exited before setting alter_completed flag");
            }
            assert!(
                Instant::now() < deadline,
                "timed out after {ALTER_WAIT_DEADLINE:?} waiting for consumer ALTER TABLE signal"
            );
            thread::yield_now();
        }

        for i in V1_FIRST_WAVE_END..V1_ROWS {
            let buf = pre_encoded_v1.pop_front().expect("v1 wave 2 buf");
            tx_p1.send(buf).expect("send v1 wave 2");
            if i % 8 == 0 {
                thread::yield_now();
            }
        }
        assert!(pre_encoded_v1.is_empty());
    });

    let p2_b1 = Arc::clone(&b_after_v1_prefix);
    let p2_b2 = Arc::clone(&b_after_v2_first);
    let p2_b3 = Arc::clone(&b_start_concurrent);

    // Producer 2 (v2, 7 columns: adds extra_tag and extra_metric)
    let p2_handle = thread::spawn(move || {
        p2_b1.wait();

        // Enqueue the first v2 message (row_id 20_000) right after the 10 v1 rows.
        let first_v2 = encode_message(&make_v2_message(0)).expect("encode v2[0]");
        tx_p2.send(first_v2).expect("send v2[0]");
        p2_b2.wait();

        // Start concurrent streaming with Producer 1 and the consumer.
        p2_b3.wait();

        for i in 1..V2_FIRST_WAVE_END {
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

    // Wait until [v1[0..10], v2[0], v1[10]] are seated in the FIFO queue, then start draining.
    b_start_concurrent.wait();
    let stats = consumer
        .drain_validated(&rx, Some(&alter_completed))
        .expect("consumer drain");
    consumer_done.store(true, Ordering::Release);

    p1_handle.join().expect("producer 1 join");
    p2_handle.join().expect("producer 2 join");

    println!("=== Additive Schema Evolution Stats ===");
    println!("  total rows_appended          = {}", stats.rows_appended);
    println!("  alter_episodes               = {}", stats.alter_episodes);
    println!(
        "  alter_statements             = {}",
        stats.alter_statements
    );
    println!(
        "  v1_rows_before_alter         = {}",
        stats.v1_rows_before_alter
    );
    println!(
        "  v1_rows_after_alter          = {}",
        stats.v1_rows_after_alter
    );
    println!(
        "  first_v1_row_id_after_alter  = {:?} (sentinel pre-serialized & queued behind v2[0]: {})",
        stats.first_v1_row_id_after_alter, SENTINEL_V1_ROW_ID
    );
    println!(
        "  v2_rows_appended             = {}",
        stats.v2_rows_appended
    );

    // Item 13: Assert BOTH evolution episode count (1) and ALTER statement count (2).
    assert_eq!(
        stats.alter_episodes, 1,
        "table must evolve in exactly one episode"
    );
    assert_eq!(
        stats.alter_statements, 2,
        "evolving v1 -> v2 runs two ADD COLUMN statements"
    );
    assert_eq!(stats.rows_appended, V1_ROWS + V2_ROWS);
    assert_eq!(stats.v1_rows_before_alter, PRE_SEED_V1_BEFORE_V2);
    assert_eq!(stats.v1_rows_after_alter, V1_ROWS - PRE_SEED_V1_BEFORE_V2);
    assert_eq!(
        stats.first_v1_row_id_after_alter,
        Some(SENTINEL_V1_ROW_ID),
        "identified pre-serialized v1 row queued behind v2[0] must be appended after ALTER"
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
    println!("  evolved DuckDB columns       = {col_info:?}");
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

    // Item 12: Check exact ordered sequence of `row_id`s (10000..10499 then 20000..20499) AND every column value.
    let mut stmt = conn
        .prepare(
            "SELECT row_id, is_active, event_ts, label, payload, extra_tag, extra_metric FROM events ORDER BY row_id",
        )
        .expect("prepare select all");
    let mut rows = stmt.query([]).expect("query all rows");

    let mut actual_row_ids = Vec::with_capacity(V1_ROWS + V2_ROWS);
    while let Some(row) = rows.next().expect("next row") {
        let row_id: i64 = row.get(0).expect("row_id");
        let is_active: bool = row.get(1).expect("is_active");
        let event_ts: Value = row.get(2).expect("event_ts");
        let label: String = row.get(3).expect("label");
        let payload: Vec<u8> = row.get(4).expect("payload");
        let extra_tag: Option<String> = row.get(5).expect("extra_tag");
        let extra_metric: Option<f64> = row.get(6).expect("extra_metric");
        actual_row_ids.push(row_id);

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
        }
    }
    let expected_row_ids: Vec<i64> = (10_000..10_000 + V1_ROWS as i64)
        .chain(20_000..20_000 + V2_ROWS as i64)
        .collect();
    assert_eq!(
        actual_row_ids, expected_row_ids,
        "returned row_ids must match exact ordered sequence 10000..10499 then 20000..20499"
    );
    println!(
        "  exact row_id sequence + row-by-row values verified: 10000..10499 ({V1_ROWS} v1) + 20000..20499 ({V2_ROWS} v2)"
    );

    // Item 14 Control A: Appending an unpadded 5-value row to the evolved 7-column table is refused by DuckDB.
    {
        let unpadded_buf = encode_message(&make_v1_message(999)).expect("encode unpadded");
        let unpadded_msg = access_validated(&unpadded_buf).expect("access unpadded");
        let mut raw_app = conn
            .appender("events")
            .expect("open appender for control A");
        let unpadded_iter = unpadded_msg
            .values
            .as_slice()
            .iter()
            .map(BorrowedField::Value);
        let pos_err = raw_app
            .append_row(appender_params_from_iter(unpadded_iter))
            .expect_err("DuckDB Appender must refuse an unpadded 5-value row on a 7-column table");
        println!("  Control 14a (unpadded 5-value row on 7-col table) refused: {pos_err}");
    }

    // Item 14 Control B: What happens if an old Appender is kept open across ALTER TABLE?
    {
        let ctrl_conn = Connection::open_in_memory().expect("open control in-memory db");
        ctrl_conn
            .execute_batch("CREATE TABLE stale_test (id BIGINT, label VARCHAR)")
            .expect("create stale_test");
        let mut old_app = ctrl_conn.appender("stale_test").expect("open old appender");
        old_app
            .append_row((1_i64, "before_alter"))
            .expect("append before alter");
        old_app.flush().expect("flush before alter");

        let alter_res = ctrl_conn.execute_batch("ALTER TABLE stale_test ADD COLUMN extra VARCHAR");
        match alter_res {
            Err(err) => {
                println!(
                    "  Control 14b (ALTER while old Appender open): ALTER itself refused: {err}"
                );
            }
            Ok(()) => {
                let append_old_2 = old_app.append_row((2_i64, "old_width_2"));
                let flush_after_2 = if append_old_2.is_ok() {
                    Some(old_app.flush())
                } else {
                    None
                };
                println!(
                    "  Control 14b (old Appender kept across ALTER): ALTER succeeded; append(2 cols)={append_old_2:?}, flush={flush_after_2:?}"
                );
                // Re-test with 3-column append on a fresh stale appender to show whether old appender ever sees new column.
                ctrl_conn
                    .execute_batch("CREATE TABLE stale_test2 (id BIGINT, label VARCHAR)")
                    .expect("create stale_test2");
                let mut old_app2 = ctrl_conn.appender("stale_test2").expect("open old_app2");
                old_app2
                    .append_row((1_i64, "before"))
                    .expect("append before 2");
                old_app2.flush().expect("flush before 2");
                ctrl_conn
                    .execute_batch("ALTER TABLE stale_test2 ADD COLUMN extra VARCHAR")
                    .expect("alter stale_test2");
                let append_new_3 = old_app2.append_row((3_i64, "new_width_3", "tag"));
                println!(
                    "  Control 14b (old Appender kept across ALTER): append(3 cols to stale 2-col appender)={append_new_3:?}"
                );
                assert!(
                    append_new_3.is_err(),
                    "stale 2-column appender should refuse 3-column row after ALTER"
                );
            }
        }
    }

    // Item 13 probe: Does DuckDB 2.0 accept multiple ADD COLUMN clauses in one ALTER TABLE statement?
    {
        let probe_conn = Connection::open_in_memory().expect("open probe db");
        probe_conn
            .execute_batch("CREATE TABLE multi_add_probe (id BIGINT)")
            .expect("create multi_add_probe");
        let multi_res = probe_conn
            .execute_batch("ALTER TABLE multi_add_probe ADD COLUMN a VARCHAR, ADD COLUMN b DOUBLE");
        println!("  Control 13 (single-statement multi-ADD COLUMN in DuckDB 2.0): {multi_res:?}");
    }

    // Negative checks: unknown schema_id and field-count mismatch return clean errors.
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
    println!("  negative schema checks passed: {err}; {err2}; {conflict_err}");
}

/// Item 16: Verify a third schema arriving in-flight whose fields are reordered
/// AND whose newly added column (`priority BIGINT`) appears in the middle of the
/// message (index 1, not last), interleaved with v1 and v2 rows.
#[test]
fn test_reordered_and_mid_message_schema_v3() {
    let tmp_dir = TempDir::new().expect("temp dir");
    let db_path = tmp_dir.path().join("evolution_v3.duckdb");
    let conn = Connection::open(&db_path).expect("open v3 duckdb");

    let mut registry = SchemaRegistry::new(schema_v1()).expect("init v1");
    registry.register_known_schema(schema_v2()).expect("reg v2");
    registry
        .register_known_schema(schema_v3_reordered_mid_new_col())
        .expect("reg v3");

    let mut consumer = DuckDbConsumer::create(conn, "events", registry).expect("create events");

    const N_EACH: usize = 20;
    let (tx, rx) = bounded::<AlignedVec>(128);
    // Interleave v1 -> v2 -> v1 -> v3 (reordered + mid-message new col) -> v1/v2/v3
    for i in 0..5 {
        tx.send(encode_message(&make_v1_message(i)).expect("enc v1"))
            .expect("send");
    }
    for i in 0..5 {
        tx.send(encode_message(&make_v2_message(i)).expect("enc v2"))
            .expect("send");
    }
    for i in 5..N_EACH {
        tx.send(encode_message(&make_v3_message(i - 5)).expect("enc v3"))
            .expect("send");
        tx.send(encode_message(&make_v1_message(i)).expect("enc v1"))
            .expect("send");
        tx.send(encode_message(&make_v2_message(i)).expect("enc v2"))
            .expect("send");
    }
    for i in (N_EACH - 5)..N_EACH {
        tx.send(encode_message(&make_v3_message(i)).expect("enc v3"))
            .expect("send");
    }
    drop(tx);

    let stats = consumer.drain_validated(&rx, None).expect("drain v1/v2/v3");
    println!("=== Item 16: Reordered & Mid-Message New Column (schema_id=3) ===");
    println!(
        "  rows={}, alter_episodes={}, alter_statements={}, v1_before={}, v1_after={}, v2={}, v3={}",
        stats.rows_appended,
        stats.alter_episodes,
        stats.alter_statements,
        stats.v1_rows_before_alter,
        stats.v1_rows_after_alter,
        stats.v2_rows_appended,
        stats.v3_rows_appended
    );
    assert_eq!(stats.rows_appended, N_EACH * 3);
    assert_eq!(stats.alter_episodes, 2);
    assert_eq!(stats.alter_statements, 3); // 2 cols for v2 + 1 col (`priority`) for v3
    assert_eq!(stats.v3_rows_appended, N_EACH);

    let conn = consumer.connection();
    let mut stmt = conn
        .prepare(
            "SELECT row_id, is_active, event_ts, label, payload, extra_tag, extra_metric, priority FROM events ORDER BY row_id",
        )
        .expect("prepare v3 verify");
    let mut rows = stmt.query([]).expect("query v3 verify");

    let mut actual_ids = Vec::with_capacity(N_EACH * 3);
    while let Some(row) = rows.next().expect("next") {
        let row_id: i64 = row.get(0).expect("row_id");
        let is_active: bool = row.get(1).expect("is_active");
        let event_ts: Value = row.get(2).expect("event_ts");
        let label: String = row.get(3).expect("label");
        let payload: Vec<u8> = row.get(4).expect("payload");
        let extra_tag: Option<String> = row.get(5).expect("extra_tag");
        let extra_metric: Option<f64> = row.get(6).expect("extra_metric");
        let priority: Option<i64> = row.get(7).expect("priority");
        actual_ids.push(row_id);

        if row_id < 20_000 {
            let i = (row_id - 10_000) as usize;
            assert_eq!(label, format!("v1_label_{i:04}"));
            assert_eq!(extra_tag, None);
            assert_eq!(extra_metric, None);
            assert_eq!(priority, None);
        } else if row_id < 30_000 {
            let i = (row_id - 20_000) as usize;
            assert_eq!(label, format!("v2_label_{i:04}"));
            assert_eq!(
                extra_tag.as_deref(),
                Some(format!("extra_tag_{i:04}").as_str())
            );
            assert_eq!(extra_metric, Some((i as f64) * 1.5 + 0.125));
            assert_eq!(priority, None);
        } else {
            let i = (row_id - 30_000) as usize;
            let expected_ts = 1_735_300_000_000_000 + (i as i64) * 100;
            assert_eq!(is_active, i % 5 == 0);
            assert_eq!(
                event_ts,
                Value::Timestamp(TimeUnit::Microsecond, expected_ts)
            );
            assert_eq!(label, format!("v3_label_{i:04}"));
            assert_eq!(
                payload,
                vec![0x33, (i & 0xFF) as u8, ((i >> 8) & 0xFF) as u8]
            );
            assert_eq!(
                extra_tag.as_deref(),
                Some(format!("v3_tag_{i:04}").as_str())
            );
            assert_eq!(extra_metric, Some((i as f64) * 2.25 + 0.5));
            assert_eq!(priority, Some(100 + (i as i64) * 7));
        }
    }

    let expected_ids: Vec<i64> = (10_000..10_000 + N_EACH as i64)
        .chain(20_000..20_000 + N_EACH as i64)
        .chain(30_000..30_000 + N_EACH as i64)
        .collect();
    assert_eq!(actual_ids, expected_ids);
    println!(
        "  verified all {} rows across v1, v2, and reordered v3 with mid-message `priority` column",
        actual_ids.len()
    );
}
