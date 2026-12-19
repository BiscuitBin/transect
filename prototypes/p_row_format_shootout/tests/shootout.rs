//! Head-to-head shootout benchmark, matched-path diagnostics, zero-copy pointer checks,
//! 100k round-trip verification, coalescing branch coverage, and fixed-schema drift tests.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use bytes::Bytes;
use crossbeam_channel::bounded;
use duckdb::arrow::array::{
    Array, BinaryArray, BooleanArray, Float64Array, Int32Array, Int64Array, StringArray,
};
use serde::Serialize;
use tempfile::TempDir;

use p_row_format_shootout::db::{
    events_arrow_schema, open_fresh_db, query_duckdb_version, verify_all_rows_exact,
};
use p_row_format_shootout::formats::msgpack_fmt::{self, ArrowFlushPath};
use p_row_format_shootout::formats::{
    arrow_ipc, calibrate_empty_timed_bracket_ns, postcard_fmt, rkyv_fmt,
};
use p_row_format_shootout::harness::{
    benchmark_format, benchmark_matched_path_diag, format_markdown_table,
    format_phase_breakdown_table, format_run_samples, measure_arrow_alignment_sizes,
    parse_shootout_order, resolve_shootout_order, run_e2e_once, run_instrumented_phase_breakdown,
    run_msgpack_drifted_100k_diagnostic, E2eRunSample, MatchedPathDiag, WireFormat,
};
use p_row_format_shootout::workload::{
    generate_event, generate_workload, ArchivedLogicalEvent, LogicalEvent, NUM_PRODUCERS,
    TABLE_NAME, TOTAL_ROWS,
};

/// Prevents tests in this binary from overlapping each other under `cargo test`'s parallel runner.
static TEST_SERIAL_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn shootout_head_to_head_100k_rows() {
    let _guard = TEST_SERIAL_LOCK.lock().unwrap();
    let (shards, expected) = generate_workload(TOTAL_ROWS, NUM_PRODUCERS);
    let schema = events_arrow_schema();
    let all_events: Vec<&LogicalEvent> = shards.iter().flat_map(|s| s.iter()).collect();

    // Measure bundled DuckDB version via `SELECT version()`.
    let ver_dir = TempDir::new().expect("TempDir for version query");
    let ver_conn = open_fresh_db(&ver_dir.path().join("ver.duckdb")).expect("open DB");
    let duckdb_ver = query_duckdb_version(&ver_conn).expect("SELECT version()");
    drop(ver_conn);
    drop(ver_dir);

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

    // Size-only Arrow alignment diagnostics (64-byte default + 8-byte alignment, full & schema-elided).
    let arrow_diag = measure_arrow_alignment_sizes(&all_events, &schema);

    println!();
    println!("=== Head-to-Head Single-Row Wire Format Shootout (100,000 rows, 4 producers -> bounded MPSC(16384) -> 1 consumer -> on-disk DuckDB, 50k rows / 250ms tx coalescing) ===");
    println!("Bundled DuckDB version (SELECT version()): {duckdb_ver}");
    println!("Shootout order (SHOOTOUT_ORDER={order_env}): {order_names:?}");
    println!(
        "Arrow IPC Schema+EOS sizes: align=64 -> {} bytes; align=8 -> {} bytes",
        arrow_diag.align64.schema_plus_eos_bytes, arrow_diag.align8.schema_plus_eos_bytes,
    );
    println!();
    print!("{}", format_markdown_table(&results, &arrow_diag));
    println!("*Note: Isolated Consumer Decode+Coalesce is single-thread elapsed time and is NOT like-for-like across formats: ArrowSingleRow (`concat_batches`) and MsgPackDynamic (`ArrayBuilder`s) include row-to-columnar conversion, whereas RkyvZeroCopy and PostcardPositional defer row-to-columnar conversion to DuckDB `Appender::append_row` (see Matched-Write-Path Diagnostics and Separate Instrumented Breakdown below).");
    println!();

    println!("Per-run uninstrumented E2E breakdown (3 runs each, execution order, fresh on-disk TempDir DuckDB per run):");
    for r in &results {
        println!(
            "  - {:<18}: median={:.0} r/s (min={:.0}, max={:.0}) | runs: [{}]",
            r.format.name(),
            r.e2e_median_rows_per_sec,
            r.e2e_min_rows_per_sec,
            r.e2e_max_rows_per_sec,
            format_run_samples(&r.e2e_samples),
        );
    }

    // Diagnostic comparison: MsgPackDynamic flushing via ArrowVTab `INSERT INTO events SELECT * FROM arrow(?)`
    // (`ArrowVTab` is registered upfront during DB setup before the start gate).
    let mut vtab_samples = Vec::with_capacity(e2e_runs);
    for run_idx in 0..e2e_runs {
        let verify_rows = if run_idx + 1 == e2e_runs {
            Some(all_events.as_slice())
        } else {
            None
        };
        let (elapsed, summary) = run_e2e_once(
            WireFormat::MsgPackDynamic,
            &shards,
            &expected,
            &schema,
            ArrowFlushPath::ArrowVTabScan,
            verify_rows,
        );
        vtab_samples.push(E2eRunSample {
            rows_per_sec: TOTAL_ROWS as f64 / elapsed.as_secs_f64(),
            elapsed_ms: elapsed.as_secs_f64() * 1_000.0,
            commits: summary.commits,
            flush_reasons: summary.flush_reasons,
        });
    }
    let mut vtab_rps_sorted: Vec<f64> = vtab_samples.iter().map(|s| s.rows_per_sec).collect();
    vtab_rps_sorted.sort_by(|a, b| a.total_cmp(b));
    let vtab_median = vtab_rps_sorted[vtab_rps_sorted.len() / 2];
    println!(
        "  - {:<18}: median={:.0} r/s | runs: [{}]",
        "MsgPack(ArrowVTab)",
        vtab_median,
        format_run_samples(&vtab_samples),
    );
    println!();

    // Matched-write-path diagnostics (outside the prompt's 4 runners): Rkyv+ArrayBuilder & Postcard+ArrayBuilder.
    let mut matched_diags = Vec::with_capacity(MatchedPathDiag::ALL.len());
    for diag in MatchedPathDiag::ALL {
        matched_diags.push(benchmark_matched_path_diag(
            diag, &shards, &expected, iso_runs, e2e_runs,
        ));
    }
    println!("=== Matched-Write-Path Diagnostics (outside the prompt's 4 runners: shared ArrowRowCompactor + Appender::append_record_batch) ===");
    println!("| Diagnostic Runner | Isolated Decode+Compact (ns/row) | E2E DuckDB Throughput (rows/sec, median) | E2E Wall Time (ms, median) | Per-run Samples (execution order) |");
    println!("| :--- | ---: | ---: | ---: | :--- |");
    for d in &matched_diags {
        println!(
            "| `{}` | {:.1} | {:.0} | {:.1} | {} |",
            d.diag.name(),
            d.isolated_decode_compact_ns_per_row,
            d.e2e_median_rows_per_sec,
            d.e2e_median_elapsed_ms,
            format_run_samples(&d.e2e_samples),
        );
    }
    println!();

    // Separate instrumented consumer phase breakdown (headline E2E runs above stay uninstrumented).
    let bracket_ns = calibrate_empty_timed_bracket_ns(100_000);
    let mut breakdowns = Vec::with_capacity(order.len() + matched_diags.len());
    for &fmt in &order {
        breakdowns.push(run_instrumented_phase_breakdown(
            fmt,
            &shards,
            &expected,
            &schema,
            ArrowFlushPath::AppenderRecordBatch,
        ));
    }
    for d in &matched_diags {
        breakdowns.push(d.phase_breakdown.clone());
    }
    println!("=== Separate Instrumented Consumer Per-Phase Breakdown (ns/row, 1 instrumented run per runner) ===");
    println!(
        "Host empty timed-bracket calibration (100k iters, 2 clock reads): {:.1} ns/bracket (=> ~{:.1} ns/row for 2-read runners, ~{:.1} ns/row for 4-read runners)",
        bracket_ns,
        bracket_ns,
        bracket_ns * 2.0,
    );
    print!("{}", format_phase_breakdown_table(&breakdowns));
    println!();

    // Drifted 100k workload E2E diagnostic for MsgPackDynamic.
    let drifted = run_msgpack_drifted_100k_diagnostic(&shards, &expected, e2e_runs);
    println!("=== MsgPackDynamic Fixed-Schema Missing/Extra-Key 100k E2E Diagnostic ===");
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
        "  E2E throughput: median={:.0} r/s | runs: [{}]",
        drifted.e2e_median_rows_per_sec,
        format_run_samples(&drifted.e2e_samples),
    );
    println!();

    println!(
        "Baseline correctness verified (aggregates + untimed 10-column row-level scan for all 4 prompt runners + ArrowVTab + Rkyv+ArrayBuilder + Postcard+ArrayBuilder): count(*)={}, sum(event_id)={}, count(trace_id)={}, count(score)={}, errors={}, payload_bytes={}",
        expected.row_count,
        expected.sum_event_id,
        expected.count_trace_id,
        expected.count_score,
        expected.error_count,
        expected.sum_payload_bytes,
    );
    println!(
        "Drifted100k correctness verified (aggregates + untimed 10-column row-level scan for MsgPackDynamic): count(*)={}, sum(event_id)={}, count(trace_id)={}, count(score)={}, errors={}, payload_bytes={}",
        drifted.expected.row_count,
        drifted.expected.sum_event_id,
        drifted.expected.count_trace_id,
        drifted.expected.count_score,
        drifted.expected.error_count,
        drifted.expected.sum_payload_bytes,
    );
}

#[test]
fn shootout_order_requires_exact_permutation() {
    assert_eq!(parse_shootout_order("").unwrap(), WireFormat::ALL.to_vec());
    assert_eq!(
        parse_shootout_order("reverse").unwrap(),
        vec![
            WireFormat::MsgPackDynamic,
            WireFormat::PostcardPositional,
            WireFormat::RkyvZeroCopy,
            WireFormat::ArrowSingleRow,
        ]
    );
    assert_eq!(
        parse_shootout_order("postcard,rkyv,msgpack,arrow").unwrap(),
        vec![
            WireFormat::PostcardPositional,
            WireFormat::RkyvZeroCopy,
            WireFormat::MsgPackDynamic,
            WireFormat::ArrowSingleRow,
        ]
    );

    // Partial lists, duplicates, empty entries, and unknown tokens must fail.
    assert!(parse_shootout_order("rkyv").is_err());
    assert!(parse_shootout_order("rkyv,postcard,msgpack").is_err());
    assert!(parse_shootout_order("rkyv,rkyv,postcard,msgpack").is_err());
    assert!(parse_shootout_order("arrow,rkyv,postcard,msgpack,").is_err());
    assert!(parse_shootout_order("arrow,rkyv,postcard,json").is_err());
}

/// Untimed round-trip verification over all 100,000 events for all four wire formats:
/// asserts `decode(encode(event))` matches every envelope field and every row column.
#[test]
fn roundtrip_all_100k_events_all_formats() {
    let _guard = TEST_SERIAL_LOCK.lock().unwrap();
    let (shards, _) = generate_workload(TOTAL_ROWS, NUM_PRODUCERS);
    let schema = events_arrow_schema();
    let mut checked = 0usize;

    for ev in shards.iter().flat_map(|s| s.iter()) {
        checked += 1;
        // 1. ArrowSingleRow
        {
            let wire = arrow_ipc::encode_event(ev, &schema);
            let (env, batch) = arrow_ipc::decode_envelope_and_batch(wire.as_ref());
            assert_eq!(env.producer_id, ev.envelope.producer_id);
            assert_eq!(env.schema_version, ev.envelope.schema_version);
            assert_eq!(env.ingested_ts_us, ev.envelope.ingested_ts_us);
            assert_eq!(env.table_name, ev.envelope.table_name);
            assert_eq!(batch.num_rows(), 1);
            assert_eq!(batch.num_columns(), 10);

            let c0 = batch.column(0).as_any().downcast_ref::<Int64Array>().unwrap();
            let c1 = batch.column(1).as_any().downcast_ref::<Int64Array>().unwrap();
            let c2 = batch.column(2).as_any().downcast_ref::<Float64Array>().unwrap();
            let c3 = batch.column(3).as_any().downcast_ref::<Float64Array>().unwrap();
            let c4 = batch.column(4).as_any().downcast_ref::<BooleanArray>().unwrap();
            let c5 = batch.column(5).as_any().downcast_ref::<Int32Array>().unwrap();
            let c6 = batch.column(6).as_any().downcast_ref::<StringArray>().unwrap();
            let c7 = batch.column(7).as_any().downcast_ref::<StringArray>().unwrap();
            let c8 = batch.column(8).as_any().downcast_ref::<StringArray>().unwrap();
            let c9 = batch.column(9).as_any().downcast_ref::<BinaryArray>().unwrap();

            assert_eq!(c0.value(0), ev.row.event_id);
            assert_eq!(c1.value(0), ev.row.user_id);
            assert_eq!(c2.value(0).to_bits(), ev.row.latency_ms.to_bits());
            let score = if c3.is_null(0) { None } else { Some(c3.value(0)) };
            assert_eq!(score.map(f64::to_bits), ev.row.score.map(f64::to_bits));
            assert_eq!(c4.value(0), ev.row.is_error);
            assert_eq!(c5.value(0), ev.row.status_code);
            assert_eq!(c6.value(0), ev.row.service);
            assert_eq!(c7.value(0), ev.row.endpoint);
            let trace = if c8.is_null(0) { None } else { Some(c8.value(0)) };
            assert_eq!(trace, ev.row.trace_id.as_deref());
            assert_eq!(c9.value(0), ev.row.payload_tag.as_slice());
        }

        // 2. RkyvZeroCopy
        {
            let wire = rkyv_fmt::encode_event(ev);
            let a = rkyv_fmt::access_archived(wire.as_ref());
            assert_eq!(a.envelope.producer_id.to_native(), ev.envelope.producer_id);
            assert_eq!(
                a.envelope.schema_version.to_native(),
                ev.envelope.schema_version
            );
            assert_eq!(
                a.envelope.ingested_ts_us.to_native(),
                ev.envelope.ingested_ts_us
            );
            assert_eq!(a.envelope.table_name.as_str(), ev.envelope.table_name);
            assert_eq!(a.row.event_id.to_native(), ev.row.event_id);
            assert_eq!(a.row.user_id.to_native(), ev.row.user_id);
            assert_eq!(
                a.row.latency_ms.to_native().to_bits(),
                ev.row.latency_ms.to_bits()
            );
            assert_eq!(
                a.row.score.as_ref().map(|v| v.to_native().to_bits()),
                ev.row.score.map(f64::to_bits)
            );
            assert_eq!(a.row.is_error, ev.row.is_error);
            assert_eq!(a.row.status_code.to_native(), ev.row.status_code);
            assert_eq!(a.row.service.as_str(), ev.row.service);
            assert_eq!(a.row.endpoint.as_str(), ev.row.endpoint);
            assert_eq!(
                a.row.trace_id.as_ref().map(|s| s.as_str()),
                ev.row.trace_id.as_deref()
            );
            assert_eq!(a.row.payload_tag.as_slice(), ev.row.payload_tag.as_slice());
        }

        // 3. PostcardPositional
        {
            let wire = postcard_fmt::encode_event(ev);
            let d = postcard_fmt::decode_event(wire.as_ref());
            assert_eq!(d.0 .0, ev.envelope.producer_id);
            assert_eq!(d.0 .1, ev.envelope.schema_version);
            assert_eq!(d.0 .2, ev.envelope.ingested_ts_us);
            assert_eq!(d.0 .3, ev.envelope.table_name);
            assert_eq!(d.1 .0, ev.row.event_id);
            assert_eq!(d.1 .1, ev.row.user_id);
            assert_eq!(d.1 .2.to_bits(), ev.row.latency_ms.to_bits());
            assert_eq!(d.1 .3.map(f64::to_bits), ev.row.score.map(f64::to_bits));
            assert_eq!(d.1 .4, ev.row.is_error);
            assert_eq!(d.1 .5, ev.row.status_code);
            assert_eq!(d.1 .6, ev.row.service);
            assert_eq!(d.1 .7, ev.row.endpoint);
            assert_eq!(d.1 .8, ev.row.trace_id.as_deref());
            assert_eq!(d.1 .9, ev.row.payload_tag.as_slice());
        }

        // 4. MsgPackDynamic
        {
            let wire = msgpack_fmt::encode_event(ev);
            let d = msgpack_fmt::decode_event(wire.as_ref()).expect("msgpack roundtrip");
            assert_eq!(d.envelope.producer_id, ev.envelope.producer_id);
            assert_eq!(d.envelope.schema_version, ev.envelope.schema_version);
            assert_eq!(d.envelope.ingested_ts_us, ev.envelope.ingested_ts_us);
            assert_eq!(d.envelope.table_name, ev.envelope.table_name);
            assert_eq!(d.row.event_id, Some(ev.row.event_id));
            assert_eq!(d.row.user_id, Some(ev.row.user_id));
            assert_eq!(
                d.row.latency_ms.map(f64::to_bits),
                Some(ev.row.latency_ms.to_bits())
            );
            assert_eq!(
                d.row.score.map(f64::to_bits),
                ev.row.score.map(f64::to_bits)
            );
            assert_eq!(d.row.is_error, Some(ev.row.is_error));
            assert_eq!(d.row.status_code, Some(ev.row.status_code));
            assert_eq!(d.row.service, Some(ev.row.service.as_str()));
            assert_eq!(d.row.endpoint, Some(ev.row.endpoint.as_str()));
            assert_eq!(d.row.trace_id, ev.row.trace_id.as_deref());
            assert_eq!(d.row.payload_tag, Some(ev.row.payload_tag.as_slice()));
        }
    }

    // Added by the manager (second review pass): an empty or shortened workload must not pass.
    assert_eq!(checked, TOTAL_ROWS, "round-trip must cover every generated event");
}

/// Tests partial final window flushing (non-multiple of window size: 257 rows with window=100 ->
/// 2 row-cap commits + 1 partial disconnect commit = 3 commits) for all 4 prompt consumers plus
/// both matched-write-path diagnostic consumers.
#[test]
fn coalescing_partial_final_window_all_consumers() {
    let _guard = TEST_SERIAL_LOCK.lock().unwrap();
    let total = 257usize;
    let window_cap = 100usize;
    let events: Vec<LogicalEvent> = (0..total).map(|i| generate_event(i, (i % 4) as u32)).collect();
    let event_refs: Vec<&LogicalEvent> = events.iter().collect();
    let schema = events_arrow_schema();

    // 1. ArrowSingleRow
    {
        let dir = TempDir::new().unwrap();
        let mut conn = open_fresh_db(&dir.path().join("p_arrow.duckdb")).unwrap();
        let (tx, rx) = bounded(512);
        for ev in &events {
            tx.send(arrow_ipc::encode_event(ev, &schema)).unwrap();
        }
        drop(tx);
        let st =
            arrow_ipc::consume_to_duckdb_with_window(&rx, &mut conn, &schema, window_cap, 5_000)
                .unwrap();
        assert_eq!(st.rows_committed, total);
        assert_eq!(st.commits, 3);
        assert_eq!(st.flush_reasons.row_cap, 2);
        assert_eq!(st.flush_reasons.disconnect, 1);
        verify_all_rows_exact(&conn, &event_refs, "partial-ArrowSingleRow").unwrap();
    }

    // 2. RkyvZeroCopy
    {
        let dir = TempDir::new().unwrap();
        let mut conn = open_fresh_db(&dir.path().join("p_rkyv.duckdb")).unwrap();
        let (tx, rx) = bounded(512);
        for ev in &events {
            tx.send(rkyv_fmt::encode_event(ev)).unwrap();
        }
        drop(tx);
        let st = rkyv_fmt::consume_to_duckdb_with_window(&rx, &mut conn, window_cap, 5_000)
            .unwrap();
        assert_eq!(st.rows_committed, total);
        assert_eq!(st.commits, 3);
        assert_eq!(st.flush_reasons.row_cap, 2);
        assert_eq!(st.flush_reasons.disconnect, 1);
        verify_all_rows_exact(&conn, &event_refs, "partial-RkyvZeroCopy").unwrap();
    }

    // 3. PostcardPositional
    {
        let dir = TempDir::new().unwrap();
        let mut conn = open_fresh_db(&dir.path().join("p_pc.duckdb")).unwrap();
        let (tx, rx) = bounded(512);
        for ev in &events {
            tx.send(postcard_fmt::encode_event(ev)).unwrap();
        }
        drop(tx);
        let st = postcard_fmt::consume_to_duckdb_with_window(&rx, &mut conn, window_cap, 5_000)
            .unwrap();
        assert_eq!(st.rows_committed, total);
        assert_eq!(st.commits, 3);
        assert_eq!(st.flush_reasons.row_cap, 2);
        assert_eq!(st.flush_reasons.disconnect, 1);
        verify_all_rows_exact(&conn, &event_refs, "partial-PostcardPositional").unwrap();
    }

    // 4. MsgPackDynamic
    {
        let dir = TempDir::new().unwrap();
        let mut conn = open_fresh_db(&dir.path().join("p_mp.duckdb")).unwrap();
        let (tx, rx) = bounded(512);
        for ev in &events {
            tx.send(msgpack_fmt::encode_event(ev)).unwrap();
        }
        drop(tx);
        let st = msgpack_fmt::consume_to_duckdb_with_window(
            &rx,
            &mut conn,
            &schema,
            ArrowFlushPath::AppenderRecordBatch,
            window_cap,
            5_000,
        )
        .unwrap();
        assert_eq!(st.rows_committed, total);
        assert_eq!(st.commits, 3);
        assert_eq!(st.flush_reasons.row_cap, 2);
        assert_eq!(st.flush_reasons.disconnect, 1);
        verify_all_rows_exact(&conn, &event_refs, "partial-MsgPackDynamic").unwrap();
    }

    // 5. Rkyv+ArrayBuilder & 6. Postcard+ArrayBuilder
    {
        let dir = TempDir::new().unwrap();
        let mut conn = open_fresh_db(&dir.path().join("p_rkyv_ab.duckdb")).unwrap();
        let (tx, rx) = bounded(512);
        for ev in &events {
            tx.send(rkyv_fmt::encode_event(ev)).unwrap();
        }
        drop(tx);
        let st = rkyv_fmt::consume_to_duckdb_compacted_with_window(
            &rx, &mut conn, &schema, window_cap, 5_000,
        )
        .unwrap();
        assert_eq!(st.rows_committed, total);
        assert_eq!(st.commits, 3);
        assert_eq!(st.flush_reasons.row_cap, 2);
        assert_eq!(st.flush_reasons.disconnect, 1);
        verify_all_rows_exact(&conn, &event_refs, "partial-Rkyv+ArrayBuilder").unwrap();
    }
    {
        let dir = TempDir::new().unwrap();
        let mut conn = open_fresh_db(&dir.path().join("p_pc_ab.duckdb")).unwrap();
        let (tx, rx) = bounded(512);
        for ev in &events {
            tx.send(postcard_fmt::encode_event(ev)).unwrap();
        }
        drop(tx);
        let st = postcard_fmt::consume_to_duckdb_compacted_with_window(
            &rx, &mut conn, &schema, window_cap, 5_000,
        )
        .unwrap();
        assert_eq!(st.rows_committed, total);
        assert_eq!(st.commits, 3);
        assert_eq!(st.flush_reasons.row_cap, 2);
        assert_eq!(st.flush_reasons.disconnect, 1);
        verify_all_rows_exact(&conn, &event_refs, "partial-Postcard+ArrayBuilder").unwrap();
    }
}

/// Tests the 250 ms deadline flush branch for all 4 prompt consumers plus both matched-path
/// diagnostic consumers: sends 40 rows, pauses 350 ms (> 250 ms `COMMIT_WINDOW_MS`), sends 40
/// more rows, then disconnects. Asserts >= 2 commits, >= 1 deadline flush, and zero row loss.
#[test]
fn coalescing_deadline_flush_all_consumers() {
    let _guard = TEST_SERIAL_LOCK.lock().unwrap();
    let total = 80usize;
    let events: Vec<LogicalEvent> = (0..total).map(|i| generate_event(i, 0)).collect();
    let event_refs: Vec<&LogicalEvent> = events.iter().collect();
    let schema = events_arrow_schema();
    let pause = Duration::from_millis(350);

    macro_rules! run_deadline_case {
        ($label:expr, $encode:expr, $consume:expr) => {{
            let dir = TempDir::new().unwrap();
            let mut conn = open_fresh_db(&dir.path().join("deadline.duckdb")).unwrap();
            let (tx, rx) = bounded::<Bytes>(256);
            let encoded: Vec<Bytes> = events.iter().map($encode).collect();
            let st = thread::scope(|s| {
                s.spawn(move || {
                    for msg in &encoded[..40] {
                        tx.send(msg.clone()).unwrap();
                    }
                    thread::sleep(pause);
                    for msg in &encoded[40..] {
                        tx.send(msg.clone()).unwrap();
                    }
                    drop(tx);
                });
                $consume(&rx, &mut conn).unwrap()
            });
            assert_eq!(st.rows_committed, total, "[{}] row count", $label);
            assert!(
                st.commits >= 2,
                "[{}] expected >= 2 commits across 350ms pause, got {}",
                $label,
                st.commits
            );
            assert!(
                st.flush_reasons.deadline >= 1,
                "[{}] expected >= 1 deadline flush, got {:?}",
                $label,
                st.flush_reasons
            );
            assert_eq!(st.flush_reasons.total(), st.commits);
            verify_all_rows_exact(&conn, &event_refs, $label).unwrap();
        }};
    }

    run_deadline_case!(
        "deadline-ArrowSingleRow",
        |ev| arrow_ipc::encode_event(ev, &schema),
        |rx, conn| arrow_ipc::consume_to_duckdb(rx, conn, &schema)
    );
    run_deadline_case!(
        "deadline-RkyvZeroCopy",
        |ev| rkyv_fmt::encode_event(ev),
        |rx, conn| rkyv_fmt::consume_to_duckdb(rx, conn)
    );
    run_deadline_case!(
        "deadline-PostcardPositional",
        |ev| postcard_fmt::encode_event(ev),
        |rx, conn| postcard_fmt::consume_to_duckdb(rx, conn)
    );
    run_deadline_case!(
        "deadline-MsgPackDynamic",
        |ev| msgpack_fmt::encode_event(ev),
        |rx, conn| {
            msgpack_fmt::consume_to_duckdb(rx, conn, &schema, ArrowFlushPath::AppenderRecordBatch)
        }
    );
    run_deadline_case!(
        "deadline-Rkyv+ArrayBuilder",
        |ev| rkyv_fmt::encode_event(ev),
        |rx, conn| rkyv_fmt::consume_to_duckdb_compacted(rx, conn, &schema)
    );
    run_deadline_case!(
        "deadline-Postcard+ArrayBuilder",
        |ev| postcard_fmt::encode_event(ev),
        |rx, conn| postcard_fmt::consume_to_duckdb_compacted(rx, conn, &schema)
    );
}

/// Added by the manager (second review pass). The pause test above only reaches the deadline
/// through the empty-queue `recv_deadline` path. This one keeps the queue non-empty: 1,000
/// messages are queued before the consumer starts, the sender is dropped, the row cap is out of
/// reach (4,096) and the window is 0 ms, so the only way a window can close early is the
/// deadline check `recv_with_deadline` makes every 256 rows. The outcome does not depend on
/// machine speed: three 256-row deadline flushes, then 232 rows flushed on disconnect.
#[test]
fn coalescing_busy_queue_deadline_check_all_consumers() {
    let _guard = TEST_SERIAL_LOCK.lock().unwrap();
    let total = 1_000usize;
    let cap = 4_096usize;
    let events: Vec<LogicalEvent> = (0..total).map(|i| generate_event(i, (i % 4) as u32)).collect();
    let event_refs: Vec<&LogicalEvent> = events.iter().collect();
    let schema = events_arrow_schema();

    macro_rules! run_busy_case {
        ($label:expr, $encode:expr, $consume:expr) => {{
            let dir = TempDir::new().unwrap();
            let mut conn = open_fresh_db(&dir.path().join("busy.duckdb")).unwrap();
            let (tx, rx) = bounded::<Bytes>(1_024);
            for ev in &events {
                tx.send($encode(ev)).unwrap();
            }
            drop(tx);
            let st = $consume(&rx, &mut conn).unwrap();
            assert_eq!(st.rows_committed, total, "[{}] row count", $label);
            assert_eq!(st.commits, 4, "[{}] commits", $label);
            assert_eq!(st.flush_reasons.row_cap, 0, "[{}] row-cap flushes", $label);
            assert_eq!(st.flush_reasons.deadline, 3, "[{}] deadline flushes", $label);
            assert_eq!(st.flush_reasons.disconnect, 1, "[{}] disconnect flushes", $label);
            verify_all_rows_exact(&conn, &event_refs, $label).unwrap();
        }};
    }

    run_busy_case!(
        "busy-ArrowSingleRow",
        |ev| arrow_ipc::encode_event(ev, &schema),
        |rx, conn| arrow_ipc::consume_to_duckdb_with_window(rx, conn, &schema, cap, 0)
    );
    run_busy_case!(
        "busy-RkyvZeroCopy",
        |ev| rkyv_fmt::encode_event(ev),
        |rx, conn| rkyv_fmt::consume_to_duckdb_with_window(rx, conn, cap, 0)
    );
    run_busy_case!(
        "busy-PostcardPositional",
        |ev| postcard_fmt::encode_event(ev),
        |rx, conn| postcard_fmt::consume_to_duckdb_with_window(rx, conn, cap, 0)
    );
    run_busy_case!(
        "busy-MsgPackDynamic",
        |ev| msgpack_fmt::encode_event(ev),
        |rx, conn| {
            msgpack_fmt::consume_to_duckdb_with_window(
                rx,
                conn,
                &schema,
                ArrowFlushPath::AppenderRecordBatch,
                cap,
                0,
            )
        }
    );
    run_busy_case!(
        "busy-Rkyv+ArrayBuilder",
        |ev| rkyv_fmt::encode_event(ev),
        |rx, conn| rkyv_fmt::consume_to_duckdb_compacted_with_window(rx, conn, &schema, cap, 0)
    );
    run_busy_case!(
        "busy-Postcard+ArrayBuilder",
        |ev| postcard_fmt::encode_event(ev),
        |rx, conn| postcard_fmt::consume_to_duckdb_compacted_with_window(rx, conn, &schema, cap, 0)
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

/// Verifies `MsgPackDynamic`'s missing-key and unknown-key tolerance for a fixed schema:
/// exact stored values, silent defaulting for missing NOT NULL columns, absence of extra columns
/// in the DuckDB table, and exact fail-fast `TypeMismatch(FixStr(3))` error on type mismatch.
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

    // Type change on a known column (string "500" for `status_code: i32`) fails decode with
    // `TypeMismatch` on `FixStr(3)` ("wrong msgpack marker FixStr(3)").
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
    assert_eq!(err.to_string(), "wrong msgpack marker FixStr(3)");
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
