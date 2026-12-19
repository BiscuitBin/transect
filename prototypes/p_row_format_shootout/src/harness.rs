//! Benchmark & verification harness for all four single-row wire formats.

use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use bytes::Bytes;
use crossbeam_channel::bounded;
use duckdb::arrow::datatypes::Schema;
use tempfile::TempDir;

use crate::db::{events_arrow_schema, open_fresh_db, verify_events_table};
use crate::formats::msgpack_fmt::ArrowFlushPath;
use crate::formats::{
    arrow_ipc, msgpack_fmt, postcard_fmt, rkyv_fmt, ConsumeSummary, InstrumentedConsumeStats,
};
use crate::workload::{ExpectedStats, LogicalEvent, CHANNEL_BOUND};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireFormat {
    ArrowSingleRow,
    RkyvZeroCopy,
    PostcardPositional,
    MsgPackDynamic,
}

impl WireFormat {
    pub const ALL: [Self; 4] = [
        Self::ArrowSingleRow,
        Self::RkyvZeroCopy,
        Self::PostcardPositional,
        Self::MsgPackDynamic,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::ArrowSingleRow => "ArrowSingleRow",
            Self::RkyvZeroCopy => "RkyvZeroCopy",
            Self::PostcardPositional => "PostcardPositional",
            Self::MsgPackDynamic => "MsgPackDynamic",
        }
    }

    pub fn parse_token(token: &str) -> Result<Self, String> {
        match token.trim().to_ascii_lowercase().as_str() {
            "arrowsinglerow" | "arrow" | "arrow_single_row" => Ok(Self::ArrowSingleRow),
            "rkyvzerocopy" | "rkyv" | "rkyv_zero_copy" => Ok(Self::RkyvZeroCopy),
            "postcardpositional" | "postcard" | "postcard_positional" => {
                Ok(Self::PostcardPositional)
            }
            "msgpackdynamic" | "msgpack" | "msgpack_dynamic" => Ok(Self::MsgPackDynamic),
            other => Err(format!(
                "unknown SHOOTOUT_ORDER token '{other}'; expected one of ArrowSingleRow, RkyvZeroCopy, PostcardPositional, MsgPackDynamic (or 'reverse')"
            )),
        }
    }
}

/// Resolves execution order from env `SHOOTOUT_ORDER` (comma-separated list or `reverse`).
/// Returns `(raw_env_display, ordered_formats)`.
pub fn resolve_shootout_order() -> (String, Vec<WireFormat>) {
    match std::env::var("SHOOTOUT_ORDER") {
        Ok(raw) if !raw.trim().is_empty() => {
            let trimmed = raw.trim();
            if trimmed.eq_ignore_ascii_case("reverse") {
                let mut rev = WireFormat::ALL.to_vec();
                rev.reverse();
                (trimmed.to_owned(), rev)
            } else {
                let parsed: Vec<WireFormat> = trimmed
                    .split(',')
                    .filter(|s| !s.trim().is_empty())
                    .map(|tok| WireFormat::parse_token(tok).unwrap_or_else(|e| panic!("{e}")))
                    .collect();
                assert!(
                    !parsed.is_empty(),
                    "SHOOTOUT_ORDER produced an empty format list"
                );
                (trimmed.to_owned(), parsed)
            }
        }
        _ => ("<default>".to_owned(), WireFormat::ALL.to_vec()),
    }
}

#[derive(Debug, Clone)]
pub struct WireSizeStats {
    pub min_bytes: usize,
    pub mean_bytes: f64,
    pub p99_bytes: usize,
    pub max_bytes: usize,
    pub total_bytes: u64,
    pub total_mb_decimal: f64,
    pub total_mib: f64,
}

#[derive(Debug, Clone)]
pub struct ArrowSchemaElidedStats {
    pub schema_plus_eos_bytes: usize,
    pub batch_only: WireSizeStats,
    pub envelope_plus_batch: WireSizeStats,
}

#[derive(Debug, Clone)]
pub struct FormatBenchmarkResult {
    pub format: WireFormat,
    pub wire_size: WireSizeStats,
    pub producer_encode_ns_per_row: f64,
    pub consumer_decode_coalesce_ns_per_row: f64,
    pub e2e_median_rows_per_sec: f64,
    pub e2e_min_rows_per_sec: f64,
    pub e2e_max_rows_per_sec: f64,
    pub e2e_median_elapsed_ms: f64,
    pub commits_per_run: Vec<usize>,
    pub e2e_runs_rows_per_sec: Vec<f64>,
}

#[derive(Debug, Clone)]
pub struct PhaseBreakdownResult {
    pub format: WireFormat,
    pub decode_stage_ns_per_row: f64,
    pub append_ns_per_row: f64,
    pub commit_ns_per_row: f64,
    pub consumer_work_ns_per_row: f64,
    pub wait_other_ns_per_row: f64,
    pub total_wall_ms: f64,
    pub commits: usize,
    pub window_rows: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct DriftedDiagnosticResult {
    pub total_rows: usize,
    pub omitted_optional_rows: usize,
    pub extra_column_rows: usize,
    pub wire_size: WireSizeStats,
    pub e2e_median_rows_per_sec: f64,
    pub e2e_runs_rows_per_sec: Vec<f64>,
    pub commits_per_run: Vec<usize>,
    pub expected: ExpectedStats,
}

fn median_f64(mut vals: Vec<f64>) -> f64 {
    vals.sort_by(|a, b| a.total_cmp(b));
    let n = vals.len();
    if n % 2 == 1 {
        vals[n / 2]
    } else {
        (vals[n / 2 - 1] + vals[n / 2]) / 2.0
    }
}

fn compute_size_stats_from_lens(mut lens: Vec<usize>) -> WireSizeStats {
    assert!(!lens.is_empty());
    lens.sort_unstable();
    let total_bytes: u64 = lens.iter().map(|&l| l as u64).sum();
    let n = lens.len();
    let p99_idx = ((n - 1) * 99) / 100;

    WireSizeStats {
        min_bytes: lens[0],
        mean_bytes: total_bytes as f64 / n as f64,
        p99_bytes: lens[p99_idx],
        max_bytes: lens[n - 1],
        total_bytes,
        total_mb_decimal: total_bytes as f64 / 1_000_000.0,
        total_mib: total_bytes as f64 / (1024.0 * 1024.0),
    }
}

fn compute_wire_size_stats(encoded: &[Bytes]) -> WireSizeStats {
    let lens: Vec<usize> = encoded.iter().map(Bytes::len).collect();
    compute_size_stats_from_lens(lens)
}

/// Size-only diagnostic for `ArrowSingleRow`: decomposes each message into
/// `32-byte envelope + Schema+EOS + RecordBatch` and reports exact sizes with Schema+EOS elided.
pub fn measure_arrow_schema_elided_sizes(
    all_events: &[&LogicalEvent],
    schema: &Arc<Schema>,
) -> ArrowSchemaElidedStats {
    let schema_eos = arrow_ipc::schema_plus_eos_bytes(schema);

    // Verify exact byte decomposition on the first 100 events (covering null & non-null variants).
    for ev in all_events.iter().take(100) {
        let full = arrow_ipc::encode_event(ev, schema);
        let batch_only = arrow_ipc::record_batch_only_ipc_bytes(ev, schema);
        let env_len = 16 + ev.envelope.table_name.len();
        assert_eq!(
            full.len(),
            env_len + schema_eos + batch_only,
            "Arrow IPC full stream must equal envelope + schema_plus_eos + record_batch_only"
        );
    }

    // Because `full.len() == env_len + schema_eos + batch_only` holds identically for every row,
    // compute exact lengths across all 100,000 rows without paying 2x StreamWriter cost per row.
    let mut batch_only_lens = Vec::with_capacity(all_events.len());
    let mut env_plus_batch_lens = Vec::with_capacity(all_events.len());
    for ev in all_events {
        let full_len = arrow_ipc::encode_event(ev, schema).len();
        let env_len = 16 + ev.envelope.table_name.len();
        let batch_only = full_len - env_len - schema_eos;
        batch_only_lens.push(batch_only);
        env_plus_batch_lens.push(env_len + batch_only);
    }

    ArrowSchemaElidedStats {
        schema_plus_eos_bytes: schema_eos,
        batch_only: compute_size_stats_from_lens(batch_only_lens),
        envelope_plus_batch: compute_size_stats_from_lens(env_plus_batch_lens),
    }
}

fn encode_one(format: WireFormat, ev: &LogicalEvent, schema: &Arc<Schema>) -> Bytes {
    match format {
        WireFormat::ArrowSingleRow => arrow_ipc::encode_event(ev, schema),
        WireFormat::RkyvZeroCopy => rkyv_fmt::encode_event(ev),
        WireFormat::PostcardPositional => postcard_fmt::encode_event(ev),
        WireFormat::MsgPackDynamic => msgpack_fmt::encode_event(ev),
    }
}

fn measure_isolated_encode(
    format: WireFormat,
    all_events: &[&LogicalEvent],
    schema: &Arc<Schema>,
    runs: usize,
) -> (f64, Vec<Bytes>) {
    for ev in all_events.iter().take(1_000) {
        std::hint::black_box(encode_one(format, ev, schema));
    }

    let mut per_run_ns = Vec::with_capacity(runs);
    let mut last_encoded = Vec::new();
    for _ in 0..runs {
        let mut out = Vec::with_capacity(all_events.len());
        let start = Instant::now();
        for ev in all_events {
            out.push(encode_one(format, ev, schema));
        }
        let elapsed = start.elapsed();
        per_run_ns.push(elapsed.as_nanos() as f64 / all_events.len() as f64);
        last_encoded = out;
    }

    (median_f64(per_run_ns), last_encoded)
}

fn measure_isolated_decode(
    format: WireFormat,
    encoded: &[Bytes],
    schema: &Arc<Schema>,
    expected: &ExpectedStats,
    runs: usize,
) -> f64 {
    let warmup_slice = &encoded[..encoded.len().min(1_000)];
    let _ = match format {
        WireFormat::ArrowSingleRow => arrow_ipc::decode_and_coalesce_isolated(warmup_slice, schema),
        WireFormat::RkyvZeroCopy => rkyv_fmt::decode_and_coalesce_isolated(warmup_slice),
        WireFormat::PostcardPositional => postcard_fmt::decode_and_coalesce_isolated(warmup_slice),
        WireFormat::MsgPackDynamic => {
            msgpack_fmt::decode_and_coalesce_isolated(warmup_slice, schema)
        }
    };

    let mut per_run_ns = Vec::with_capacity(runs);
    for _ in 0..runs {
        let start = Instant::now();
        let checksum = match format {
            WireFormat::ArrowSingleRow => arrow_ipc::decode_and_coalesce_isolated(encoded, schema),
            WireFormat::RkyvZeroCopy => rkyv_fmt::decode_and_coalesce_isolated(encoded),
            WireFormat::PostcardPositional => postcard_fmt::decode_and_coalesce_isolated(encoded),
            WireFormat::MsgPackDynamic => msgpack_fmt::decode_and_coalesce_isolated(encoded, schema),
        };
        let elapsed = start.elapsed();
        assert_eq!(
            checksum,
            expected.envelope_checksum,
            "[{}] isolated decode envelope checksum mismatch",
            format.name()
        );
        per_run_ns.push(elapsed.as_nanos() as f64 / encoded.len() as f64);
    }

    median_f64(per_run_ns)
}

/// Executes one uninstrumented headline concurrent 4-producer -> bounded MPSC -> 1-consumer ->
/// on-disk DuckDB run.
pub fn run_e2e_once(
    format: WireFormat,
    shards: &[Vec<LogicalEvent>],
    expected: &ExpectedStats,
    schema: &Arc<Schema>,
    msgpack_flush_path: ArrowFlushPath,
) -> (Duration, ConsumeSummary) {
    let dir = TempDir::new().expect("create TempDir for DuckDB");
    let db_path = dir.path().join("events.duckdb");
    let mut conn = open_fresh_db(&db_path).expect("open fresh on-disk DuckDB");

    let (tx, rx) = bounded::<Bytes>(CHANNEL_BOUND);
    let barrier = Arc::new(Barrier::new(shards.len() + 1));

    let (elapsed, summary) = thread::scope(|s| {
        for shard in shards {
            let tx = tx.clone();
            let barrier = Arc::clone(&barrier);
            let schema = Arc::clone(schema);
            s.spawn(move || {
                barrier.wait();
                for ev in shard {
                    let msg = encode_one(format, ev, &schema);
                    tx.send(msg).expect("send to bounded MPSC channel");
                }
            });
        }
        drop(tx);

        barrier.wait();
        let start = Instant::now();

        let summary = match format {
            WireFormat::ArrowSingleRow => {
                arrow_ipc::consume_to_duckdb(&rx, &mut conn, schema).expect("ArrowSingleRow consume")
            }
            WireFormat::RkyvZeroCopy => {
                rkyv_fmt::consume_to_duckdb(&rx, &mut conn).expect("RkyvZeroCopy consume")
            }
            WireFormat::PostcardPositional => {
                postcard_fmt::consume_to_duckdb(&rx, &mut conn).expect("PostcardPositional consume")
            }
            WireFormat::MsgPackDynamic => {
                msgpack_fmt::consume_to_duckdb(&rx, &mut conn, schema, msgpack_flush_path)
                    .expect("MsgPackDynamic consume")
            }
        };

        let elapsed = start.elapsed();
        (elapsed, summary)
    });

    assert_eq!(
        summary.rows_committed as i64,
        expected.row_count,
        "[{}] committed row count mismatch",
        format.name()
    );
    assert_eq!(
        summary.envelope_checksum,
        expected.envelope_checksum,
        "[{}] e2e envelope checksum mismatch",
        format.name()
    );

    verify_events_table(&conn, expected, format.name()).expect("verify DuckDB events table");

    (elapsed, summary)
}

/// Separate instrumented E2E run measuring per-phase consumer timings (decode, append, commit)
/// without contaminating the uninstrumented headline throughput numbers.
pub fn run_instrumented_phase_breakdown(
    format: WireFormat,
    shards: &[Vec<LogicalEvent>],
    expected: &ExpectedStats,
    schema: &Arc<Schema>,
    msgpack_flush_path: ArrowFlushPath,
) -> PhaseBreakdownResult {
    let dir = TempDir::new().expect("create TempDir for instrumented DuckDB");
    let db_path = dir.path().join("events_inst.duckdb");
    let mut conn = open_fresh_db(&db_path).expect("open fresh on-disk DuckDB");

    let (tx, rx) = bounded::<Bytes>(CHANNEL_BOUND);
    let barrier = Arc::new(Barrier::new(shards.len() + 1));

    let stats: InstrumentedConsumeStats = thread::scope(|s| {
        for shard in shards {
            let tx = tx.clone();
            let barrier = Arc::clone(&barrier);
            let schema = Arc::clone(schema);
            s.spawn(move || {
                barrier.wait();
                for ev in shard {
                    let msg = encode_one(format, ev, &schema);
                    tx.send(msg).expect("send to bounded MPSC channel");
                }
            });
        }
        drop(tx);

        barrier.wait();

        match format {
            WireFormat::ArrowSingleRow => {
                arrow_ipc::consume_to_duckdb_instrumented(&rx, &mut conn, schema)
                    .expect("ArrowSingleRow instrumented")
            }
            WireFormat::RkyvZeroCopy => rkyv_fmt::consume_to_duckdb_instrumented(&rx, &mut conn)
                .expect("RkyvZeroCopy instrumented"),
            WireFormat::PostcardPositional => {
                postcard_fmt::consume_to_duckdb_instrumented(&rx, &mut conn)
                    .expect("PostcardPositional instrumented")
            }
            WireFormat::MsgPackDynamic => msgpack_fmt::consume_to_duckdb_instrumented(
                &rx,
                &mut conn,
                schema,
                msgpack_flush_path,
            )
            .expect("MsgPackDynamic instrumented"),
        }
    });

    assert_eq!(stats.rows_committed as i64, expected.row_count);
    assert_eq!(stats.envelope_checksum, expected.envelope_checksum);
    verify_events_table(&conn, expected, format.name()).expect("verify instrumented DB");

    let rows = stats.rows_committed as f64;
    let work_ns = stats.decode_stage_ns + stats.append_ns + stats.commit_ns;
    let wait_ns = stats.total_wall_ns.saturating_sub(work_ns);

    PhaseBreakdownResult {
        format,
        decode_stage_ns_per_row: stats.decode_stage_ns as f64 / rows,
        append_ns_per_row: stats.append_ns as f64 / rows,
        commit_ns_per_row: stats.commit_ns as f64 / rows,
        consumer_work_ns_per_row: work_ns as f64 / rows,
        wait_other_ns_per_row: wait_ns as f64 / rows,
        total_wall_ms: stats.total_wall_ns as f64 / 1_000_000.0,
        commits: stats.commits,
        window_rows: stats.window_rows,
    }
}

/// Runs `MsgPackDynamic` end-to-end over a drifted 100k workload where:
/// - 30% of rows (`event_id % 10 < 3`) omit `score` and `trace_id` keys completely from the map.
/// - 30% of rows (`event_id % 10 >= 7`) carry 2 extra unknown columns (`extra_region`, `extra_attempt`).
pub fn run_msgpack_drifted_100k_diagnostic(
    shards: &[Vec<LogicalEvent>],
    base_expected: &ExpectedStats,
    e2e_runs: usize,
) -> DriftedDiagnosticResult {
    let schema = events_arrow_schema();

    let mut omitted_optional_rows = 0usize;
    let mut extra_column_rows = 0usize;
    let mut expected_score_non_null = 0i64;
    let mut expected_trace_non_null = 0i64;
    let mut wire_lens = Vec::with_capacity(base_expected.row_count as usize);

    for shard in shards {
        for ev in shard {
            let bucket = (ev.row.event_id - 1) % 10;
            let omit_optional = bucket < 3;
            let add_extras = bucket >= 7;
            if omit_optional {
                omitted_optional_rows += 1;
            }
            if add_extras {
                extra_column_rows += 1;
            }
            if !omit_optional && ev.row.score.is_some() {
                expected_score_non_null += 1;
            }
            if !omit_optional && ev.row.trace_id.is_some() {
                expected_trace_non_null += 1;
            }
            wire_lens.push(msgpack_fmt::encode_drifted_event(ev, omit_optional, add_extras).len());
        }
    }

    let drifted_expected = ExpectedStats {
        row_count: base_expected.row_count,
        sum_event_id: base_expected.sum_event_id,
        count_trace_id: expected_trace_non_null,
        count_score: expected_score_non_null,
        error_count: base_expected.error_count,
        sum_payload_bytes: base_expected.sum_payload_bytes,
        envelope_checksum: base_expected.envelope_checksum,
    };

    let wire_size = compute_size_stats_from_lens(wire_lens);
    let total_rows = base_expected.row_count as usize;
    let mut runs_rps = Vec::with_capacity(e2e_runs);
    let mut commits_per_run = Vec::with_capacity(e2e_runs);

    for _ in 0..e2e_runs {
        let dir = TempDir::new().expect("create TempDir for drifted DuckDB");
        let db_path = dir.path().join("events_drifted.duckdb");
        let mut conn = open_fresh_db(&db_path).expect("open fresh drifted DuckDB");

        let (tx, rx) = bounded::<Bytes>(CHANNEL_BOUND);
        let barrier = Arc::new(Barrier::new(shards.len() + 1));

        let (elapsed, summary) = thread::scope(|s| {
            for shard in shards {
                let tx = tx.clone();
                let barrier = Arc::clone(&barrier);
                s.spawn(move || {
                    barrier.wait();
                    for ev in shard {
                        let bucket = (ev.row.event_id - 1) % 10;
                        let omit_optional = bucket < 3;
                        let add_extras = bucket >= 7;
                        let msg = msgpack_fmt::encode_drifted_event(ev, omit_optional, add_extras);
                        tx.send(msg).expect("send drifted msg");
                    }
                });
            }
            drop(tx);

            barrier.wait();
            let start = Instant::now();
            let summary = msgpack_fmt::consume_to_duckdb(
                &rx,
                &mut conn,
                &schema,
                ArrowFlushPath::AppenderRecordBatch,
            )
            .expect("consume drifted 100k");
            (start.elapsed(), summary)
        });

        assert_eq!(summary.rows_committed, total_rows);
        assert_eq!(
            summary.envelope_checksum,
            drifted_expected.envelope_checksum
        );
        verify_events_table(&conn, &drifted_expected, "MsgPackDynamic(Drifted100k)")
            .expect("verify drifted 100k table");

        runs_rps.push(total_rows as f64 / elapsed.as_secs_f64());
        commits_per_run.push(summary.commits);
    }

    DriftedDiagnosticResult {
        total_rows,
        omitted_optional_rows,
        extra_column_rows,
        wire_size,
        e2e_median_rows_per_sec: median_f64(runs_rps.clone()),
        e2e_runs_rows_per_sec: runs_rps,
        commits_per_run,
        expected: drifted_expected,
    }
}

pub fn benchmark_format(
    format: WireFormat,
    shards: &[Vec<LogicalEvent>],
    expected: &ExpectedStats,
    iso_runs: usize,
    e2e_runs: usize,
    msgpack_flush_path: ArrowFlushPath,
) -> FormatBenchmarkResult {
    let schema = events_arrow_schema();
    let all_events: Vec<&LogicalEvent> = shards.iter().flat_map(|s| s.iter()).collect();
    let total_rows = all_events.len();

    let (producer_encode_ns_per_row, encoded) =
        measure_isolated_encode(format, &all_events, &schema, iso_runs);
    let wire_size = compute_wire_size_stats(&encoded);
    let consumer_decode_coalesce_ns_per_row =
        measure_isolated_decode(format, &encoded, &schema, expected, iso_runs);

    drop(encoded);

    let mut e2e_runs_rows_per_sec = Vec::with_capacity(e2e_runs);
    let mut e2e_elapsed_ms = Vec::with_capacity(e2e_runs);
    let mut commits_per_run = Vec::with_capacity(e2e_runs);

    for _ in 0..e2e_runs {
        let (elapsed, summary) =
            run_e2e_once(format, shards, expected, &schema, msgpack_flush_path);
        let rps = total_rows as f64 / elapsed.as_secs_f64();
        e2e_runs_rows_per_sec.push(rps);
        e2e_elapsed_ms.push(elapsed.as_secs_f64() * 1_000.0);
        commits_per_run.push(summary.commits);
    }

    let e2e_median_rows_per_sec = median_f64(e2e_runs_rows_per_sec.clone());
    let e2e_min_rows_per_sec = e2e_runs_rows_per_sec
        .iter()
        .copied()
        .fold(f64::INFINITY, f64::min);
    let e2e_max_rows_per_sec = e2e_runs_rows_per_sec
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let e2e_median_elapsed_ms = median_f64(e2e_elapsed_ms);

    FormatBenchmarkResult {
        format,
        wire_size,
        producer_encode_ns_per_row,
        consumer_decode_coalesce_ns_per_row,
        e2e_median_rows_per_sec,
        e2e_min_rows_per_sec,
        e2e_max_rows_per_sec,
        e2e_median_elapsed_ms,
        commits_per_run,
        e2e_runs_rows_per_sec,
    }
}

pub fn format_markdown_table(
    results: &[FormatBenchmarkResult],
    arrow_elided: Option<&ArrowSchemaElidedStats>,
) -> String {
    let arrow_full_mean = results
        .iter()
        .find(|r| r.format == WireFormat::ArrowSingleRow)
        .map(|r| r.wire_size.mean_bytes);
    let arrow_elided_env_mean = arrow_elided.map(|a| a.envelope_plus_batch.mean_bytes);

    let mut out = String::new();
    out.push_str("| Format | Bytes/Msg (min / mean / p99) | Shrink vs Full Arrow | Shrink vs Schema-Elided Arrow | Queue Traffic (MiB / MB) | Producer Encode (ns/row) | Consumer Decode+Coalesce* (ns/row) | E2E DuckDB Throughput (rows/sec, median) | E2E Wall Time (ms, median) |\n");
    out.push_str("| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n");

    for r in results {
        let ratio_full = match arrow_full_mean {
            Some(m) => format!("{:.2}x", m / r.wire_size.mean_bytes),
            None => "n/a".to_owned(),
        };
        let ratio_elided = match arrow_elided_env_mean {
            Some(m) => format!("{:.2}x", m / r.wire_size.mean_bytes),
            None => "n/a".to_owned(),
        };
        out.push_str(&format!(
            "| `{}` | {} / {:.1} / {} | {} | {} | {:.2} MiB ({:.2} MB) | {:.1} | {:.1} | {:.0} | {:.1} |\n",
            r.format.name(),
            r.wire_size.min_bytes,
            r.wire_size.mean_bytes,
            r.wire_size.p99_bytes,
            ratio_full,
            ratio_elided,
            r.wire_size.total_mib,
            r.wire_size.total_mb_decimal,
            r.producer_encode_ns_per_row,
            r.consumer_decode_coalesce_ns_per_row,
            r.e2e_median_rows_per_sec,
            r.e2e_median_elapsed_ms,
        ));
    }

    if let Some(elided) = arrow_elided {
        let env_ratio_full = match arrow_full_mean {
            Some(m) => format!("{:.2}x", m / elided.envelope_plus_batch.mean_bytes),
            None => "n/a".to_owned(),
        };
        out.push_str(&format!(
            "| `ArrowRecordBatchOnly` (size-only diag: 32B env + IPC RecordBatch, schema+EOS={}B elided) | {} / {:.1} / {} | {} | 1.00x | {:.2} MiB ({:.2} MB) | — | — | — | — |\n",
            elided.schema_plus_eos_bytes,
            elided.envelope_plus_batch.min_bytes,
            elided.envelope_plus_batch.mean_bytes,
            elided.envelope_plus_batch.p99_bytes,
            env_ratio_full,
            elided.envelope_plus_batch.total_mib,
            elided.envelope_plus_batch.total_mb_decimal,
        ));
        out.push_str(&format!(
            "| `ArrowRecordBatchOnlyRaw` (size-only diag: IPC RecordBatch alone, no envelope) | {} / {:.1} / {} | — | — | {:.2} MiB ({:.2} MB) | — | — | — | — |\n",
            elided.batch_only.min_bytes,
            elided.batch_only.mean_bytes,
            elided.batch_only.p99_bytes,
            elided.batch_only.total_mib,
            elided.batch_only.total_mb_decimal,
        ));
    }

    out
}

pub fn format_phase_breakdown_table(breakdowns: &[PhaseBreakdownResult]) -> String {
    let mut out = String::new();
    out.push_str("| Format | Decode/Stage (ns/row) | Append (ns/row) | Commit (ns/row) | Total Consumer Work (ns/row) | Channel Wait / Other (ns/row) | Instrumented Wall (ms) | Commits |\n");
    out.push_str("| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n");
    for b in breakdowns {
        out.push_str(&format!(
            "| `{}` | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {} |\n",
            b.format.name(),
            b.decode_stage_ns_per_row,
            b.append_ns_per_row,
            b.commit_ns_per_row,
            b.consumer_work_ns_per_row,
            b.wait_other_ns_per_row,
            b.total_wall_ms,
            b.commits,
        ));
    }
    out
}
