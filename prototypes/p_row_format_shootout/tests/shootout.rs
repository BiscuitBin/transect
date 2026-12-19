//! Head-to-head shootout benchmark, zero-copy pointer checks, and schema-drift verification tests.

use std::collections::BTreeMap;
use std::sync::Mutex;

use bytes::Bytes;
use crossbeam_channel::bounded;
use serde::Serialize;
use tempfile::TempDir;

use p_row_format_shootout::db::{events_arrow_schema, open_fresh_db};
use p_row_format_shootout::formats::msgpack_fmt::{self, ArrowFlushPath};
use p_row_format_shootout::formats::{postcard_fmt, rkyv_fmt};
use p_row_format_shootout::harness::{
    benchmark_format, format_markdown_table, format_phase_breakdown_table,
    measure_arrow_schema_elided_sizes, resolve_shootout_order, run_e2e_once,
    run_instrumented_phase_breakdown, run_msgpack_drifted_100k_diagnostic, WireFormat,
};
use p_row_format_shootout::workload::{
    generate_event, generate_workload, ArchivedLogicalEvent, LogicalEvent, NUM_PRODUCERS,
    TABLE_NAME, TOTAL_ROWS,
};

/// Serializes tests so `cargo test --release -- --nocapture` (with default parallel test threads)
/// never contends on CPU/IO or interleaves stdout during benchmark measurements.
static TEST_SERIAL_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn shootout_head_to_head_100k_rows() {
    let _guard = TEST_SERIAL_LOCK.lock().unwrap();
    let (shards, expected) = generate_workload(TOTAL_ROWS, NUM_PRODUCERS);
    let schema = events_arrow_schema();
    let all_events: Vec<&LogicalEvent> = shards.iter().flat_map(|s| s.iter()).collect();

    let (order_env, order) = resolve_shootout_order();
    let order_names: Vec<&str> = order.iter().map(|f| f.name()).collect();

    let iso_runs = 3;
    let e2e_runs = 3;

    let mut results = Vec::with_capacity(order.len());
    for &fmt in &order {
        let res = benchmark_format(
            fmt,
            &shards,
            &expected,
            iso_runs,
            e2e_runs,
            ArrowFlushPath::AppenderRecordBatch,
        );
        results.push(res);
    }

    // Size-only diagnostic for Arrow IPC with Schema+EOS elided.
    let arrow_elided = measure_arrow_schema_elided_sizes(&all_events, &schema);

    println!();
    println!("=== Head-to-Head Single-Row Wire Format Shootout (100,000 rows, 4 producers -> bounded MPSC(16384) -> 1 consumer -> on-disk DuckDB, 50k rows / 250ms tx coalescing) ===");
    println!("Shootout order (SHOOTOUT_ORDER={order_env}): {order_names:?}");
    println!();
    print!("{}", format_markdown_table(&results, Some(&arrow_elided)));
    println!("*Note: Isolated Consumer Decode+Coalesce includes row-to-columnar compaction for ArrowSingleRow (`concat_batches`) and MsgPackDynamic (`ArrayBuilder`s), whereas RkyvZeroCopy and PostcardPositional defer row-to-columnar conversion to DuckDB `Appender::append_row` (see separate per-phase breakdown below).");
    println!();

    println!("Per-run uninstrumented E2E breakdown (3 runs each, fresh on-disk TempDir DuckDB per run):");
    for r in &results {
        println!(
            "  - {:<18}: runs={:?} rows/sec (min={:.0}, median={:.0}, max={:.0}), commits/run={:?}",
            r.format.name(),
            r.e2e_runs_rows_per_sec
                .iter()
                .map(|v| v.round() as u64)
                .collect::<Vec<_>>(),
            r.e2e_min_rows_per_sec,
            r.e2e_median_rows_per_sec,
            r.e2e_max_rows_per_sec,
            r.commits_per_run,
        );
    }

    // Diagnostic comparison: MsgPackDynamic flushing via ArrowVTab `INSERT INTO events SELECT * FROM arrow(?)`
    let mut vtab_rps = Vec::with_capacity(e2e_runs);
    let mut vtab_commits = Vec::with_capacity(e2e_runs);
    for _ in 0..e2e_runs {
        let (elapsed, summary) = run_e2e_once(
            WireFormat::MsgPackDynamic,
            &shards,
            &expected,
            &schema,
            ArrowFlushPath::ArrowVTabScan,
        );
        vtab_rps.push(TOTAL_ROWS as f64 / elapsed.as_secs_f64());
        vtab_commits.push(summary.commits);
    }
    vtab_rps.sort_by(|a, b| a.total_cmp(b));
    let vtab_median = vtab_rps[vtab_rps.len() / 2];
    println!(
        "  - {:<18}: runs={:?} rows/sec (median={:.0}), commits/run={:?}",
        "MsgPack(ArrowVTab)",
        vtab_rps.iter().map(|v| v.round() as u64).collect::<Vec<_>>(),
        vtab_median,
        vtab_commits,
    );
    println!();

    // Separate instrumented consumer phase breakdown (headline E2E runs above stay uninstrumented).
    let mut breakdowns = Vec::with_capacity(order.len());
    for &fmt in &order {
        breakdowns.push(run_instrumented_phase_breakdown(
            fmt,
            &shards,
            &expected,
            &schema,
            ArrowFlushPath::AppenderRecordBatch,
        ));
    }
    println!("=== Separate Instrumented Consumer Per-Phase Breakdown (ns/row, 1 instrumented run per format) ===");
    print!("{}", format_phase_breakdown_table(&breakdowns));
    println!();

    // Drifted 100k workload E2E diagnostic for MsgPackDynamic.
    let drifted = run_msgpack_drifted_100k_diagnostic(&shards, &expected, e2e_runs);
    println!("=== MsgPackDynamic Drifted 100k Workload E2E Diagnostic ===");
    println!(
        "  Workload: {} rows ({} rows omit score & trace_id keys, {} rows carry 2 extra unknown columns)",
        drifted.total_rows, drifted.omitted_optional_rows, drifted.extra_column_rows,
    );
    println!(
        "  Wire size: min={} / mean={:.1} / p99={} bytes, total={:.2} MiB ({:.2} MB)",
        drifted.wire_size.min_bytes,
        drifted.wire_size.mean_bytes,
        drifted.wire_size.p99_bytes,
        drifted.wire_size.total_mib,
        drifted.wire_size.total_mb_decimal,
    );
    println!(
        "  E2E throughput: runs={:?} rows/sec (median={:.0}), commits/run={:?}",
        drifted
            .e2e_runs_rows_per_sec
            .iter()
            .map(|v| v.round() as u64)
            .collect::<Vec<_>>(),
        drifted.e2e_median_rows_per_sec,
        drifted.commits_per_run,
    );
    println!(
        "  Verified DuckDB counts (drifted): count(*)={}, sum(event_id)={}, count(trace_id)={}, count(score)={}, errors={}, payload_bytes={}",
        drifted.expected.row_count,
        drifted.expected.sum_event_id,
        drifted.expected.count_trace_id,
        drifted.expected.count_score,
        drifted.expected.error_count,
        drifted.expected.sum_payload_bytes,
    );
    println!();

    println!(
        "Correctness verified across all formats (+ ArrowVTab + Drifted100k): count(*)={}, sum(event_id)={}, count(trace_id)={}, count(score)={}, errors={}, payload_bytes={}",
        expected.row_count,
        expected.sum_event_id,
        expected.count_trace_id,
        expected.count_score,
        expected.error_count,
        expected.sum_payload_bytes,
    );
}

#[derive(Serialize)]
#[serde(untagged)]
enum DynVal<'a> {
    I64(i64),
    F64(f64),
    Bool(bool),
    Str(&'a str),
    Bytes(#[serde(with = "p_row_format_shootout::formats::serde_bytes_wire")] &'a [u8]),
    Nested(Vec<i32>),
}

#[derive(Serialize)]
struct DynEnvelope<'a> {
    producer_id: u32,
    schema_version: u16,
    ingested_ts_us: i64,
    table_name: &'a str,
}

#[derive(Serialize)]
struct DynMessage<'a> {
    envelope: DynEnvelope<'a>,
    row: BTreeMap<&'a str, DynVal<'a>>,
}

/// Proves `MsgPackDynamic` supports per-row schema drift and verifies exact stored values,
/// silent defaulting for missing NOT NULL columns, absence of extra columns in the DuckDB table,
/// and fail-fast error behavior on column type mismatch.
#[test]
fn msgpack_dynamic_handles_per_row_schema_drift() {
    let _guard = TEST_SERIAL_LOCK.lock().unwrap();
    let dir = TempDir::new().expect("TempDir");
    let mut conn = open_fresh_db(&dir.path().join("drift.duckdb")).expect("open db");
    let schema = events_arrow_schema();
    let (tx, rx) = bounded::<Bytes>(16);

    // Row 1: missing optional `score` & `trace_id`, plus two extra unknown columns.
    let mut row1 = BTreeMap::new();
    row1.insert("event_id", DynVal::I64(101));
    row1.insert("user_id", DynVal::I64(5001));
    row1.insert("latency_ms", DynVal::F64(12.5));
    row1.insert("is_error", DynVal::Bool(false));
    row1.insert("status_code", DynVal::I64(200));
    row1.insert("service", DynVal::Str("checkout-api"));
    row1.insert("endpoint", DynVal::Str("/api/v2/orders/checkout/init"));
    row1.insert("payload_tag", DynVal::Bytes(&[1, 2, 3, 4]));
    row1.insert("extra_region", DynVal::Str("us-west-2"));
    row1.insert("extra_retry_delays_ms", DynVal::Nested(vec![10, 20, 40]));

    // Row 2: full row + extra float column.
    let mut row2 = BTreeMap::new();
    row2.insert("event_id", DynVal::I64(102));
    row2.insert("user_id", DynVal::I64(5002));
    row2.insert("latency_ms", DynVal::F64(45.0));
    row2.insert("score", DynVal::F64(0.875));
    row2.insert("is_error", DynVal::Bool(true));
    row2.insert("status_code", DynVal::I64(503));
    row2.insert("service", DynVal::Str("billing-core"));
    row2.insert("endpoint", DynVal::Str("/api/v2/billing/invoice/sync"));
    row2.insert("trace_id", DynVal::Str("0123456789abcdef0123456789abcdef"));
    row2.insert("payload_tag", DynVal::Bytes(&[9, 8, 7]));
    row2.insert("extra_cost_usd", DynVal::F64(0.0042));

    // Row 3: missing NOT NULL `status_code` plus missing optional `score`, `trace_id`, and extra bool.
    let mut row3 = BTreeMap::new();
    row3.insert("event_id", DynVal::I64(103));
    row3.insert("user_id", DynVal::I64(5003));
    row3.insert("latency_ms", DynVal::F64(3.25));
    row3.insert("is_error", DynVal::Bool(false));
    row3.insert("service", DynVal::Str("auth-gateway"));
    row3.insert("endpoint", DynVal::Str("/api/v2/auth/session/refresh"));
    row3.insert("payload_tag", DynVal::Bytes(&[42]));
    row3.insert("extra_canary", DynVal::Bool(true));

    for (idx, row) in [row1, row2, row3].into_iter().enumerate() {
        let msg = DynMessage {
            envelope: DynEnvelope {
                producer_id: idx as u32,
                schema_version: (idx + 1) as u16,
                ingested_ts_us: 1_735_689_600_000_000 + idx as i64,
                table_name: TABLE_NAME,
            },
            row,
        };
        let bytes = Bytes::from(rmp_serde::to_vec_named(&msg).expect("encode drift row"));
        tx.send(bytes).unwrap();
    }
    drop(tx);

    let stats = msgpack_fmt::consume_to_duckdb(
        &rx,
        &mut conn,
        &schema,
        ArrowFlushPath::AppenderRecordBatch,
    )
    .expect("consume drifted rows");
    assert_eq!(stats.rows_committed, 3);

    // Aggregate counts.
    let (cnt, sum_id, cnt_trace, cnt_score): (i64, i128, i64, i64) = conn
        .query_row(
            "SELECT count(*), sum(event_id), count(trace_id), count(score) FROM events",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(cnt, 3);
    assert_eq!(sum_id, 306);
    assert_eq!(cnt_trace, 1);
    assert_eq!(cnt_score, 1);

    // Row 1 exact stored values: score IS NULL, trace_id IS NULL, status_code = 200, payload_tag = [1,2,3,4].
    let (r1_score, r1_trace, r1_status, r1_service, r1_tag): (
        Option<f64>,
        Option<String>,
        i32,
        String,
        Vec<u8>,
    ) = conn
        .query_row(
            "SELECT score, trace_id, status_code, service, payload_tag FROM events WHERE event_id = 101",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    assert_eq!(r1_score, None, "row 1 omitted score must be SQL NULL");
    assert_eq!(r1_trace, None, "row 1 omitted trace_id must be SQL NULL");
    assert_eq!(r1_status, 200);
    assert_eq!(r1_service, "checkout-api");
    assert_eq!(r1_tag, vec![1, 2, 3, 4]);

    // Row 2 exact stored values.
    let (r2_score, r2_trace, r2_status, r2_err): (Option<f64>, Option<String>, i32, bool) = conn
        .query_row(
            "SELECT score, trace_id, status_code, is_error FROM events WHERE event_id = 102",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(r2_score, Some(0.875));
    assert_eq!(
        r2_trace.as_deref(),
        Some("0123456789abcdef0123456789abcdef")
    );
    assert_eq!(r2_status, 503);
    assert!(r2_err);

    // Row 3 exact stored values: omitted NOT NULL `status_code` silently defaults to 0.
    let (r3_score, r3_trace, r3_status): (Option<f64>, Option<String>, i32) = conn
        .query_row(
            "SELECT score, trace_id, status_code FROM events WHERE event_id = 103",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(r3_score, None);
    assert_eq!(r3_trace, None);
    assert_eq!(
        r3_status, 0,
        "row 3 omitted NOT NULL status_code defaults to 0 under MsgPackRowDe"
    );

    // Extra unknown columns are dropped and never added to the DuckDB table schema.
    let mut stmt = conn
        .prepare("SELECT name FROM pragma_table_info('events') ORDER BY cid")
        .unwrap();
    let cols: Vec<String> = stmt
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert_eq!(
        cols,
        vec![
            "event_id",
            "user_id",
            "latency_ms",
            "score",
            "is_error",
            "status_code",
            "service",
            "endpoint",
            "trace_id",
            "payload_tag",
        ]
    );
    for dropped in [
        "extra_region",
        "extra_retry_delays_ms",
        "extra_cost_usd",
        "extra_canary",
    ] {
        assert!(
            !cols.iter().any(|c| c == dropped),
            "extra column {dropped} must be absent from events table"
        );
    }

    // Type change on a known column (e.g. string "500" for `status_code: i32`) fails decode cleanly.
    let mut bad_row = BTreeMap::new();
    bad_row.insert("event_id", DynVal::I64(104));
    bad_row.insert("status_code", DynVal::Str("500"));
    let bad_msg = DynMessage {
        envelope: DynEnvelope {
            producer_id: 0,
            schema_version: 1,
            ingested_ts_us: 1_735_689_600_000_004,
            table_name: TABLE_NAME,
        },
        row: bad_row,
    };
    let bad_bytes = rmp_serde::to_vec_named(&bad_msg).expect("encode bad-type row");
    let err = msgpack_fmt::decode_event(&bad_bytes)
        .err()
        .expect("type mismatch on status_code must fail decode");
    assert!(
        matches!(err, rmp_serde::decode::Error::TypeMismatch(_)),
        "expected rmp_serde::decode::Error::TypeMismatch, got: {err}"
    );
}

fn assert_slice_within(parent: &[u8], child: &[u8], label: &str) {
    assert!(!child.is_empty(), "{label}: expected non-empty slice");
    let p_start = parent.as_ptr() as usize;
    let p_end = p_start + parent.len();
    let c_start = child.as_ptr() as usize;
    let c_end = c_start + child.len();
    assert!(
        c_start >= p_start && c_end <= p_end,
        "{label}: borrowed slice [{c_start:#x}..{c_end:#x}) is NOT inside wire buffer [{p_start:#x}..{p_end:#x})"
    );
}

/// Asserts that zero-copy borrowed `&str` and `&[u8]` fields for `rkyv`, `postcard`, and
/// `msgpack` point strictly inside the original `Bytes` wire buffer (no heap copy).
#[test]
fn zero_copy_borrowed_pointers_lie_inside_wire_buffer() {
    let _guard = TEST_SERIAL_LOCK.lock().unwrap();
    // Pick index 1 so both `score` and `trace_id` are `Some(...)` and all string/bytes fields are non-empty.
    let event = generate_event(1, 0);
    assert!(event.row.trace_id.is_some());

    // 1. rkyv
    let rkyv_buf = rkyv_fmt::encode_event(&event);
    let rkyv_slice = rkyv_buf.as_ref();
    assert_eq!(
        (rkyv_slice.as_ptr() as usize) % std::mem::align_of::<ArchivedLogicalEvent>(),
        0,
        "rkyv Bytes buffer must preserve ArchivedLogicalEvent alignment via Bytes::from_owner(AlignedVec)"
    );
    let archived = rkyv_fmt::access_archived(rkyv_slice);
    assert_slice_within(
        rkyv_slice,
        archived.envelope.table_name.as_bytes(),
        "rkyv.envelope.table_name",
    );
    assert_slice_within(
        rkyv_slice,
        archived.row.service.as_bytes(),
        "rkyv.row.service",
    );
    assert_slice_within(
        rkyv_slice,
        archived.row.endpoint.as_bytes(),
        "rkyv.row.endpoint",
    );
    assert_slice_within(
        rkyv_slice,
        archived.row.trace_id.as_ref().unwrap().as_bytes(),
        "rkyv.row.trace_id",
    );
    assert_slice_within(
        rkyv_slice,
        archived.row.payload_tag.as_slice(),
        "rkyv.row.payload_tag",
    );

    // 2. postcard
    let postcard_buf = postcard_fmt::encode_event(&event);
    let postcard_slice = postcard_buf.as_ref();
    let decoded_pc = postcard_fmt::decode_event(postcard_slice);
    assert_slice_within(
        postcard_slice,
        decoded_pc.0 .3.as_bytes(),
        "postcard.envelope.table_name",
    );
    assert_slice_within(
        postcard_slice,
        decoded_pc.1 .6.as_bytes(),
        "postcard.row.service",
    );
    assert_slice_within(
        postcard_slice,
        decoded_pc.1 .7.as_bytes(),
        "postcard.row.endpoint",
    );
    assert_slice_within(
        postcard_slice,
        decoded_pc.1 .8.unwrap().as_bytes(),
        "postcard.row.trace_id",
    );
    assert_slice_within(
        postcard_slice,
        decoded_pc.1 .9,
        "postcard.row.payload_tag",
    );

    // 3. msgpack
    let mp_buf = msgpack_fmt::encode_event(&event);
    let mp_slice = mp_buf.as_ref();
    let decoded_mp = msgpack_fmt::decode_event(mp_slice).expect("msgpack decode");
    assert_slice_within(
        mp_slice,
        decoded_mp.envelope.table_name.as_bytes(),
        "msgpack.envelope.table_name",
    );
    assert_slice_within(
        mp_slice,
        decoded_mp.row.service.unwrap().as_bytes(),
        "msgpack.row.service",
    );
    assert_slice_within(
        mp_slice,
        decoded_mp.row.endpoint.unwrap().as_bytes(),
        "msgpack.row.endpoint",
    );
    assert_slice_within(
        mp_slice,
        decoded_mp.row.trace_id.unwrap().as_bytes(),
        "msgpack.row.trace_id",
    );
    assert_slice_within(
        mp_slice,
        decoded_mp.row.payload_tag.unwrap(),
        "msgpack.row.payload_tag",
    );
}
