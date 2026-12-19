//! Head-to-head shootout benchmark + correctness & schema-drift verification tests.

use std::collections::BTreeMap;

use bytes::Bytes;
use crossbeam_channel::bounded;
use serde::Serialize;
use tempfile::TempDir;

use p_row_format_shootout::db::{events_arrow_schema, open_fresh_db};
use p_row_format_shootout::formats::msgpack_fmt::{self, ArrowFlushPath};
use p_row_format_shootout::harness::{
    benchmark_format, format_markdown_table, run_e2e_once, WireFormat,
};
use p_row_format_shootout::workload::{
    generate_workload, NUM_PRODUCERS, TABLE_NAME, TOTAL_ROWS,
};

#[test]
fn shootout_head_to_head_100k_rows() {
    let (shards, expected) = generate_workload(TOTAL_ROWS, NUM_PRODUCERS);

    let iso_runs = 3;
    let e2e_runs = 3;

    let mut results = Vec::with_capacity(WireFormat::ALL.len());
    for fmt in WireFormat::ALL {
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

    println!();
    println!("=== Head-to-Head Single-Row Wire Format Shootout (100,000 rows, 4 producers -> bounded MPSC(16384) -> 1 consumer -> on-disk DuckDB, 50k rows / 250ms tx coalescing) ===");
    println!();
    print!("{}", format_markdown_table(&results));
    println!();

    println!("Per-run E2E breakdown (3 runs each, fresh on-disk TempDir DuckDB per run):");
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
    let schema = events_arrow_schema();
    let mut vtab_rps = Vec::with_capacity(e2e_runs);
    let mut vtab_commits = Vec::with_capacity(e2e_runs);
    for _ in 0..e2e_runs {
        let (elapsed, commits) = run_e2e_once(
            WireFormat::MsgPackDynamic,
            &shards,
            &expected,
            &schema,
            ArrowFlushPath::ArrowVTabScan,
        );
        vtab_rps.push(TOTAL_ROWS as f64 / elapsed.as_secs_f64());
        vtab_commits.push(commits);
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
    println!(
        "Correctness verified across all 4 formats (+ ArrowVTab diagnostic): count(*)={}, sum(event_id)={}, count(trace_id)={}, count(score)={}, errors={}, payload_bytes={}",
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

/// Proves `MsgPackDynamic` supports arbitrary per-row schema drift:
/// - Row 1: missing optional columns (`score`, `trace_id`) + extra unknown columns (string + nested array)
/// - Row 2: all columns present in arbitrary key order + extra numeric column
/// - Row 3: missing non-optional column (`status_code`) + extra column
#[test]
fn msgpack_dynamic_handles_per_row_schema_drift() {
    let dir = TempDir::new().expect("TempDir");
    let mut conn = open_fresh_db(&dir.path().join("drift.duckdb")).expect("open db");
    let schema = events_arrow_schema();
    let (tx, rx) = bounded::<Bytes>(16);

    // Row 1: missing score & trace_id, plus two extra unknown columns.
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

    // Row 3: missing `status_code`, `score`, `trace_id`, plus extra bool.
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
}
