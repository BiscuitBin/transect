//! Benchmark & verification harness for all four single-row wire formats and matched-path diagnostics.

use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use bytes::Bytes;
use crossbeam_channel::bounded;
use duckdb::arrow::datatypes::Schema;
use tempfile::TempDir;

use crate::db::{
    events_arrow_schema, open_fresh_db, open_fresh_db_with_arrow_vtab, verify_all_rows_exact,
    verify_all_rows_exact_drifted, verify_events_table,
};
use crate::formats::msgpack_fmt::ArrowFlushPath;
use crate::formats::{
    arrow_ipc, msgpack_fmt, postcard_fmt, rkyv_fmt, ConsumeSummary, FlushReasons,
    InstrumentedConsumeStats,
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
                "unknown SHOOTOUT_ORDER token '{other}'; expected an exact permutation of ArrowSingleRow, RkyvZeroCopy, PostcardPositional, MsgPackDynamic (or 'reverse')"
            )),
        }
    }
}

/// Matched-write-path diagnostics outside the prompt's four runners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchedPathDiag {
    RkyvArrayBuilder,
    PostcardArrayBuilder,
}

impl MatchedPathDiag {
    pub const ALL: [Self; 2] = [Self::RkyvArrayBuilder, Self::PostcardArrayBuilder];

    pub fn name(self) -> &'static str {
        match self {
            Self::RkyvArrayBuilder => "Rkyv+ArrayBuilder",
            Self::PostcardArrayBuilder => "Postcard+ArrayBuilder",
        }
    }

    pub fn base_format(self) -> WireFormat {
        match self {
            Self::RkyvArrayBuilder => WireFormat::RkyvZeroCopy,
            Self::PostcardArrayBuilder => WireFormat::PostcardPositional,
        }
    }
}

/// Parses `SHOOTOUT_ORDER`, requiring either `reverse` or an **exact permutation** of all 4 formats.
pub fn parse_shootout_order(raw: &str) -> Result<Vec<WireFormat>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(WireFormat::ALL.to_vec());
    }
    if trimmed.eq_ignore_ascii_case("reverse") {
        let mut rev = WireFormat::ALL.to_vec();
        rev.reverse();
        return Ok(rev);
    }

    let mut parsed = Vec::new();
    for tok in trimmed.split(',') {
        let t = tok.trim();
        if t.is_empty() {
            return Err(format!(
                "SHOOTOUT_ORDER '{raw}' contains an empty entry; expected an exact permutation of all 4 formats"
            ));
        }
        let fmt = WireFormat::parse_token(t)?;
        if parsed.contains(&fmt) {
            return Err(format!(
                "SHOOTOUT_ORDER '{raw}' lists {} more than once; must be an exact permutation of all 4 formats",
                fmt.name()
            ));
        }
        parsed.push(fmt);
    }

    if parsed.len() != WireFormat::ALL.len() {
        let missing: Vec<&str> = WireFormat::ALL
            .iter()
            .filter(|f| !parsed.contains(f))
            .map(|f| f.name())
            .collect();
        return Err(format!(
            "SHOOTOUT_ORDER '{raw}' must be an exact permutation of all 4 formats; missing: {missing:?}"
        ));
    }

    Ok(parsed)
}

/// Resolves execution order from env `SHOOTOUT_ORDER` (exact 4-format permutation or `reverse`).
pub fn resolve_shootout_order() -> (String, Vec<WireFormat>) {
    match std::env::var("SHOOTOUT_ORDER") {
        Ok(raw) if !raw.trim().is_empty() => {
            let trimmed = raw.trim().to_owned();
            let parsed = parse_shootout_order(&trimmed).unwrap_or_else(|e| panic!("{e}"));
            (trimmed, parsed)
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
pub struct ArrowBaselineSizeGroup {
    pub alignment: usize,
    pub schema_plus_eos_bytes: usize,
    pub full_stream: WireSizeStats,
    pub envelope_plus_batch: WireSizeStats,
    pub batch_only_raw: WireSizeStats,
}

#[derive(Debug, Clone)]
pub struct ArrowAlignmentDiagStats {
    pub align64: ArrowBaselineSizeGroup,
    pub align8: ArrowBaselineSizeGroup,
}

#[derive(Debug, Clone, Copy)]
pub struct E2eRunSample {
    pub rows_per_sec: f64,
    pub elapsed_ms: f64,
    pub commits: usize,
    pub flush_reasons: FlushReasons,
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
    pub e2e_samples: Vec<E2eRunSample>,
}

#[derive(Debug, Clone)]
pub struct MatchedPathDiagResult {
    pub diag: MatchedPathDiag,
    pub isolated_decode_compact_ns_per_row: f64,
    pub e2e_median_rows_per_sec: f64,
    pub e2e_min_rows_per_sec: f64,
    pub e2e_max_rows_per_sec: f64,
    pub e2e_median_elapsed_ms: f64,
    pub e2e_samples: Vec<E2eRunSample>,
    pub phase_breakdown: PhaseBreakdownResult,
}

#[derive(Debug, Clone)]
pub struct PhaseBreakdownResult {
    pub label: String,
    pub clock_reads_per_row: usize,
    pub decode_stage_ns_per_row: f64,
    pub append_ns_per_row: f64,
    pub commit_ns_per_row: f64,
    pub consumer_work_ns_per_row: f64,
    pub unaccounted_elapsed_ns_per_row: f64,
    pub total_wall_ms: f64,
    pub commits: usize,
    pub flush_reasons: FlushReasons,
    pub window_rows: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct DriftedDiagnosticResult {
    pub total_rows: usize,
    pub omitted_optional_rows: usize,
    pub extra_column_rows: usize,
    pub wire_size: WireSizeStats,
    pub e2e_median_rows_per_sec: f64,
    pub e2e_samples: Vec<E2eRunSample>,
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

fn measure_arrow_size_group(
    all_events: &[&LogicalEvent],
    schema: &Arc<Schema>,
    alignment: usize,
) -> ArrowBaselineSizeGroup {
    let options = arrow_ipc::ipc_options_for_alignment(alignment);
    let schema_eos = arrow_ipc::schema_plus_eos_bytes_with_options(schema, options.clone());

    // Verify exact byte decomposition on the first 100 events (covering null & non-null variants).
    for ev in all_events.iter().take(100) {
        let full = arrow_ipc::encode_event_with_options(ev, schema, options.clone());
        let batch_only =
            arrow_ipc::record_batch_only_ipc_bytes_with_options(ev, schema, options.clone());
        let env_len = 16 + ev.envelope.table_name.len();
        assert_eq!(
            full.len(),
            env_len + schema_eos + batch_only,
            "Arrow IPC align={alignment} full stream must equal envelope + schema_plus_eos + record_batch_only"
        );
    }

    let mut full_lens = Vec::with_capacity(all_events.len());
    let mut batch_only_lens = Vec::with_capacity(all_events.len());
    let mut env_plus_batch_lens = Vec::with_capacity(all_events.len());
    for ev in all_events {
        let full_len = arrow_ipc::encode_event_with_options(ev, schema, options.clone()).len();
        let env_len = 16 + ev.envelope.table_name.len();
        let batch_only = full_len - env_len - schema_eos;
        full_lens.push(full_len);
        batch_only_lens.push(batch_only);
        env_plus_batch_lens.push(env_len + batch_only);
    }

    ArrowBaselineSizeGroup {
        alignment,
        schema_plus_eos_bytes: schema_eos,
        full_stream: compute_size_stats_from_lens(full_lens),
        envelope_plus_batch: compute_size_stats_from_lens(env_plus_batch_lens),
        batch_only_raw: compute_size_stats_from_lens(batch_only_lens),
    }
}

/// Computes exact Arrow IPC wire sizes for both default 64-byte alignment and 8-byte alignment,
/// with full stream and schema-elided RecordBatch baselines.
pub fn measure_arrow_alignment_sizes(
    all_events: &[&LogicalEvent],
    schema: &Arc<Schema>,
) -> ArrowAlignmentDiagStats {
    ArrowAlignmentDiagStats {
        align64: measure_arrow_size_group(all_events, schema, 64),
        align8: measure_arrow_size_group(all_events, schema, 8),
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

fn measure_isolated_compacted_decode(
    diag: MatchedPathDiag,
    encoded: &[Bytes],
    schema: &Arc<Schema>,
    expected: &ExpectedStats,
    runs: usize,
) -> f64 {
    let warmup_slice = &encoded[..encoded.len().min(1_000)];
    let _ = match diag {
        MatchedPathDiag::RkyvArrayBuilder => {
            rkyv_fmt::decode_and_compact_isolated(warmup_slice, schema)
        }
        MatchedPathDiag::PostcardArrayBuilder => {
            postcard_fmt::decode_and_compact_isolated(warmup_slice, schema)
        }
    };

    let mut per_run_ns = Vec::with_capacity(runs);
    for _ in 0..runs {
        let start = Instant::now();
        let checksum = match diag {
            MatchedPathDiag::RkyvArrayBuilder => {
                rkyv_fmt::decode_and_compact_isolated(encoded, schema)
            }
            MatchedPathDiag::PostcardArrayBuilder => {
                postcard_fmt::decode_and_compact_isolated(encoded, schema)
            }
        };
        let elapsed = start.elapsed();
        assert_eq!(
            checksum,
            expected.envelope_checksum,
            "[{}] isolated compacted decode envelope checksum mismatch",
            diag.name()
        );
        per_run_ns.push(elapsed.as_nanos() as f64 / encoded.len() as f64);
    }

    median_f64(per_run_ns)
}

/// Executes one uninstrumented headline concurrent 4-producer -> bounded MPSC -> 1-consumer ->
/// on-disk DuckDB run.
///
/// Uses a two-barrier start gate (`ready_barrier` then consumer captures `Instant::now()` then
/// `go_barrier`) so the timer is strictly taken BEFORE any producer is released to encode.
/// When `verify_row_level` is `Some(all_events)`, performs an untimed 10-column row-by-row
/// comparison after the timer stops.
pub fn run_e2e_once(
    format: WireFormat,
    shards: &[Vec<LogicalEvent>],
    expected: &ExpectedStats,
    schema: &Arc<Schema>,
    msgpack_flush_path: ArrowFlushPath,
    verify_row_level: Option<&[&LogicalEvent]>,
) -> (Duration, ConsumeSummary) {
    let dir = TempDir::new().expect("create TempDir for DuckDB");
    let db_path = dir.path().join("events.duckdb");
    let mut conn = if format == WireFormat::MsgPackDynamic
        && msgpack_flush_path == ArrowFlushPath::ArrowVTabScan
    {
        open_fresh_db_with_arrow_vtab(&db_path).expect("open fresh DB with ArrowVTab")
    } else {
        open_fresh_db(&db_path).expect("open fresh on-disk DuckDB")
    };

    let (tx, rx) = bounded::<Bytes>(CHANNEL_BOUND);
    let ready_barrier = Arc::new(Barrier::new(shards.len() + 1));
    let go_barrier = Arc::new(Barrier::new(shards.len() + 1));

    let (elapsed, summary) = thread::scope(|s| {
        for shard in shards {
            let tx = tx.clone();
            let ready = Arc::clone(&ready_barrier);
            let go = Arc::clone(&go_barrier);
            let schema = Arc::clone(schema);
            s.spawn(move || {
                ready.wait();
                go.wait();
                for ev in shard {
                    let msg = encode_one(format, ev, &schema);
                    tx.send(msg).expect("send to bounded MPSC channel");
                }
            });
        }
        drop(tx);

        // Wait until every producer thread is spawned and waiting at `go_barrier`.
        ready_barrier.wait();
        // Capture timer strictly BEFORE releasing producers.
        let start = Instant::now();
        go_barrier.wait();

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

    let label = if format == WireFormat::MsgPackDynamic
        && msgpack_flush_path == ArrowFlushPath::ArrowVTabScan
    {
        "MsgPack(ArrowVTab)"
    } else {
        format.name()
    };

    assert_eq!(
        summary.rows_committed as i64, expected.row_count,
        "[{label}] committed row count mismatch"
    );
    assert_eq!(
        summary.envelope_checksum, expected.envelope_checksum,
        "[{label}] e2e envelope checksum mismatch"
    );
    assert_eq!(
        summary.flush_reasons.total(),
        summary.commits,
        "[{label}] flush reason sum mismatch"
    );

    verify_events_table(&conn, expected, label).expect("verify DuckDB events table");
    if let Some(all_events) = verify_row_level {
        verify_all_rows_exact(&conn, all_events, label).expect("row-level exact verification");
    }

    (elapsed, summary)
}

fn phase_result_from_stats(
    label: &str,
    clock_reads_per_row: usize,
    stats: InstrumentedConsumeStats,
) -> PhaseBreakdownResult {
    let rows = stats.rows_committed as f64;
    let work_ns = stats.decode_stage_ns + stats.append_ns + stats.commit_ns;
    let unaccounted_ns = stats.total_wall_ns.saturating_sub(work_ns);

    PhaseBreakdownResult {
        label: label.to_owned(),
        clock_reads_per_row,
        decode_stage_ns_per_row: stats.decode_stage_ns as f64 / rows,
        append_ns_per_row: stats.append_ns as f64 / rows,
        commit_ns_per_row: stats.commit_ns as f64 / rows,
        consumer_work_ns_per_row: work_ns as f64 / rows,
        unaccounted_elapsed_ns_per_row: unaccounted_ns as f64 / rows,
        total_wall_ms: stats.total_wall_ns as f64 / 1_000_000.0,
        commits: stats.commits,
        flush_reasons: stats.flush_reasons,
        window_rows: stats.window_rows,
    }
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
    let mut conn = if format == WireFormat::MsgPackDynamic
        && msgpack_flush_path == ArrowFlushPath::ArrowVTabScan
    {
        open_fresh_db_with_arrow_vtab(&db_path).expect("open fresh DB with ArrowVTab")
    } else {
        open_fresh_db(&db_path).expect("open fresh on-disk DuckDB")
    };

    let (tx, rx) = bounded::<Bytes>(CHANNEL_BOUND);
    let ready_barrier = Arc::new(Barrier::new(shards.len() + 1));
    let go_barrier = Arc::new(Barrier::new(shards.len() + 1));

    let stats: InstrumentedConsumeStats = thread::scope(|s| {
        for shard in shards {
            let tx = tx.clone();
            let ready = Arc::clone(&ready_barrier);
            let go = Arc::clone(&go_barrier);
            let schema = Arc::clone(schema);
            s.spawn(move || {
                ready.wait();
                go.wait();
                for ev in shard {
                    let msg = encode_one(format, ev, &schema);
                    tx.send(msg).expect("send to bounded MPSC channel");
                }
            });
        }
        drop(tx);

        ready_barrier.wait();
        let run_start = Instant::now();
        go_barrier.wait();

        match format {
            WireFormat::ArrowSingleRow => {
                arrow_ipc::consume_to_duckdb_instrumented(&rx, &mut conn, schema, run_start)
                    .expect("ArrowSingleRow instrumented")
            }
            WireFormat::RkyvZeroCopy => {
                rkyv_fmt::consume_to_duckdb_instrumented(&rx, &mut conn, run_start)
                    .expect("RkyvZeroCopy instrumented")
            }
            WireFormat::PostcardPositional => {
                postcard_fmt::consume_to_duckdb_instrumented(&rx, &mut conn, run_start)
                    .expect("PostcardPositional instrumented")
            }
            WireFormat::MsgPackDynamic => msgpack_fmt::consume_to_duckdb_instrumented(
                &rx,
                &mut conn,
                schema,
                msgpack_flush_path,
                run_start,
            )
            .expect("MsgPackDynamic instrumented"),
        }
    });

    assert_eq!(stats.rows_committed as i64, expected.row_count);
    assert_eq!(stats.envelope_checksum, expected.envelope_checksum);
    assert_eq!(stats.flush_reasons.total(), stats.commits);
    verify_events_table(&conn, expected, format.name()).expect("verify instrumented DB");

    let clock_reads_per_row = match format {
        WireFormat::ArrowSingleRow | WireFormat::MsgPackDynamic => 2,
        WireFormat::RkyvZeroCopy | WireFormat::PostcardPositional => 4,
    };
    phase_result_from_stats(format.name(), clock_reads_per_row, stats)
}

/// Runs one uninstrumented E2E matched-write-path diagnostic (`Rkyv+ArrayBuilder` or
/// `Postcard+ArrayBuilder`).
pub fn run_matched_path_diag_once(
    diag: MatchedPathDiag,
    shards: &[Vec<LogicalEvent>],
    expected: &ExpectedStats,
    schema: &Arc<Schema>,
    verify_row_level: Option<&[&LogicalEvent]>,
) -> (Duration, ConsumeSummary) {
    let dir = TempDir::new().expect("create TempDir for matched-path DuckDB");
    let db_path = dir.path().join("events_diag.duckdb");
    let mut conn = open_fresh_db(&db_path).expect("open fresh DB");

    let (tx, rx) = bounded::<Bytes>(CHANNEL_BOUND);
    let ready_barrier = Arc::new(Barrier::new(shards.len() + 1));
    let go_barrier = Arc::new(Barrier::new(shards.len() + 1));
    let base = diag.base_format();

    let (elapsed, summary) = thread::scope(|s| {
        for shard in shards {
            let tx = tx.clone();
            let ready = Arc::clone(&ready_barrier);
            let go = Arc::clone(&go_barrier);
            let schema = Arc::clone(schema);
            s.spawn(move || {
                ready.wait();
                go.wait();
                for ev in shard {
                    let msg = encode_one(base, ev, &schema);
                    tx.send(msg).expect("send to channel");
                }
            });
        }
        drop(tx);

        ready_barrier.wait();
        let start = Instant::now();
        go_barrier.wait();

        let summary = match diag {
            MatchedPathDiag::RkyvArrayBuilder => {
                rkyv_fmt::consume_to_duckdb_compacted(&rx, &mut conn, schema)
                    .expect("Rkyv+ArrayBuilder consume")
            }
            MatchedPathDiag::PostcardArrayBuilder => {
                postcard_fmt::consume_to_duckdb_compacted(&rx, &mut conn, schema)
                    .expect("Postcard+ArrayBuilder consume")
            }
        };

        (start.elapsed(), summary)
    });

    assert_eq!(summary.rows_committed as i64, expected.row_count);
    assert_eq!(summary.envelope_checksum, expected.envelope_checksum);
    assert_eq!(summary.flush_reasons.total(), summary.commits);
    verify_events_table(&conn, expected, diag.name()).expect("verify matched-path DB");
    if let Some(all_events) = verify_row_level {
        verify_all_rows_exact(&conn, all_events, diag.name()).expect("row-level verify diag");
    }

    (elapsed, summary)
}

/// Separate instrumented E2E run for matched-write-path diagnostics (`Rkyv+ArrayBuilder`,
/// `Postcard+ArrayBuilder`).
pub fn run_matched_path_diag_instrumented(
    diag: MatchedPathDiag,
    shards: &[Vec<LogicalEvent>],
    expected: &ExpectedStats,
    schema: &Arc<Schema>,
) -> PhaseBreakdownResult {
    let dir = TempDir::new().expect("create TempDir for matched-path instrumented DB");
    let db_path = dir.path().join("events_diag_inst.duckdb");
    let mut conn = open_fresh_db(&db_path).expect("open fresh DB");

    let (tx, rx) = bounded::<Bytes>(CHANNEL_BOUND);
    let ready_barrier = Arc::new(Barrier::new(shards.len() + 1));
    let go_barrier = Arc::new(Barrier::new(shards.len() + 1));
    let base = diag.base_format();

    let stats = thread::scope(|s| {
        for shard in shards {
            let tx = tx.clone();
            let ready = Arc::clone(&ready_barrier);
            let go = Arc::clone(&go_barrier);
            let schema = Arc::clone(schema);
            s.spawn(move || {
                ready.wait();
                go.wait();
                for ev in shard {
                    let msg = encode_one(base, ev, &schema);
                    tx.send(msg).expect("send to channel");
                }
            });
        }
        drop(tx);

        ready_barrier.wait();
        let run_start = Instant::now();
        go_barrier.wait();

        match diag {
            MatchedPathDiag::RkyvArrayBuilder => {
                rkyv_fmt::consume_to_duckdb_compacted_instrumented(&rx, &mut conn, schema, run_start)
                    .expect("Rkyv+ArrayBuilder instrumented")
            }
            MatchedPathDiag::PostcardArrayBuilder => {
                postcard_fmt::consume_to_duckdb_compacted_instrumented(
                    &rx, &mut conn, schema, run_start,
                )
                .expect("Postcard+ArrayBuilder instrumented")
            }
        }
    });

    assert_eq!(stats.rows_committed as i64, expected.row_count);
    assert_eq!(stats.envelope_checksum, expected.envelope_checksum);
    assert_eq!(stats.flush_reasons.total(), stats.commits);
    verify_events_table(&conn, expected, diag.name()).expect("verify instrumented diag DB");

    phase_result_from_stats(diag.name(), 2, stats)
}

/// Benchmarks one matched-write-path diagnostic (`Rkyv+ArrayBuilder` or `Postcard+ArrayBuilder`).
pub fn benchmark_matched_path_diag(
    diag: MatchedPathDiag,
    shards: &[Vec<LogicalEvent>],
    expected: &ExpectedStats,
    iso_runs: usize,
    e2e_runs: usize,
) -> MatchedPathDiagResult {
    let schema = events_arrow_schema();
    let all_events: Vec<&LogicalEvent> = shards.iter().flat_map(|s| s.iter()).collect();
    let total_rows = all_events.len();

    let encoded: Vec<Bytes> = all_events
        .iter()
        .map(|ev| encode_one(diag.base_format(), ev, &schema))
        .collect();
    let isolated_decode_compact_ns_per_row =
        measure_isolated_compacted_decode(diag, &encoded, &schema, expected, iso_runs);
    drop(encoded);

    let mut samples = Vec::with_capacity(e2e_runs);
    for run_idx in 0..e2e_runs {
        let verify_rows = if run_idx + 1 == e2e_runs {
            Some(all_events.as_slice())
        } else {
            None
        };
        let (elapsed, summary) =
            run_matched_path_diag_once(diag, shards, expected, &schema, verify_rows);
        let rps = total_rows as f64 / elapsed.as_secs_f64();
        samples.push(E2eRunSample {
            rows_per_sec: rps,
            elapsed_ms: elapsed.as_secs_f64() * 1_000.0,
            commits: summary.commits,
            flush_reasons: summary.flush_reasons,
        });
    }

    let rps_vals: Vec<f64> = samples.iter().map(|s| s.rows_per_sec).collect();
    let ms_vals: Vec<f64> = samples.iter().map(|s| s.elapsed_ms).collect();
    let e2e_median_rows_per_sec = median_f64(rps_vals.clone());
    let e2e_min_rows_per_sec = rps_vals.iter().copied().fold(f64::INFINITY, f64::min);
    let e2e_max_rows_per_sec = rps_vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let e2e_median_elapsed_ms = median_f64(ms_vals);

    let phase_breakdown = run_matched_path_diag_instrumented(diag, shards, expected, &schema);

    MatchedPathDiagResult {
        diag,
        isolated_decode_compact_ns_per_row,
        e2e_median_rows_per_sec,
        e2e_min_rows_per_sec,
        e2e_max_rows_per_sec,
        e2e_median_elapsed_ms,
        e2e_samples: samples,
        phase_breakdown,
    }
}

/// Runs `MsgPackDynamic` end-to-end over a drifted 100k workload where:
/// - 30% of rows (`(event_id - 1) % 10 < 3`) omit `score` and `trace_id` keys completely.
/// - 30% of rows (`(event_id - 1) % 10 >= 7`) carry 2 extra unknown columns.
pub fn run_msgpack_drifted_100k_diagnostic(
    shards: &[Vec<LogicalEvent>],
    base_expected: &ExpectedStats,
    e2e_runs: usize,
) -> DriftedDiagnosticResult {
    let schema = events_arrow_schema();
    let all_events: Vec<&LogicalEvent> = shards.iter().flat_map(|s| s.iter()).collect();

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
    let mut samples = Vec::with_capacity(e2e_runs);

    for run_idx in 0..e2e_runs {
        let dir = TempDir::new().expect("create TempDir for drifted DuckDB");
        let db_path = dir.path().join("events_drifted.duckdb");
        let mut conn = open_fresh_db(&db_path).expect("open fresh drifted DuckDB");

        let (tx, rx) = bounded::<Bytes>(CHANNEL_BOUND);
        let ready_barrier = Arc::new(Barrier::new(shards.len() + 1));
        let go_barrier = Arc::new(Barrier::new(shards.len() + 1));

        let (elapsed, summary) = thread::scope(|s| {
            for shard in shards {
                let tx = tx.clone();
                let ready = Arc::clone(&ready_barrier);
                let go = Arc::clone(&go_barrier);
                s.spawn(move || {
                    ready.wait();
                    go.wait();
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

            ready_barrier.wait();
            let start = Instant::now();
            go_barrier.wait();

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
        assert_eq!(summary.flush_reasons.total(), summary.commits);
        verify_events_table(&conn, &drifted_expected, "MsgPackDynamic(Drifted100k)")
            .expect("verify drifted 100k table");
        if run_idx + 1 == e2e_runs {
            verify_all_rows_exact_drifted(&conn, &all_events, "MsgPackDynamic(Drifted100k)")
                .expect("row-level verify drifted 100k");
        }

        samples.push(E2eRunSample {
            rows_per_sec: total_rows as f64 / elapsed.as_secs_f64(),
            elapsed_ms: elapsed.as_secs_f64() * 1_000.0,
            commits: summary.commits,
            flush_reasons: summary.flush_reasons,
        });
    }

    let rps_vals: Vec<f64> = samples.iter().map(|s| s.rows_per_sec).collect();

    DriftedDiagnosticResult {
        total_rows,
        omitted_optional_rows,
        extra_column_rows,
        wire_size,
        e2e_median_rows_per_sec: median_f64(rps_vals),
        e2e_samples: samples,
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

    let mut samples = Vec::with_capacity(e2e_runs);
    for run_idx in 0..e2e_runs {
        // Perform untimed 10-column row-level verification once per format on the final run.
        let verify_rows = if run_idx + 1 == e2e_runs {
            Some(all_events.as_slice())
        } else {
            None
        };
        let (elapsed, summary) =
            run_e2e_once(format, shards, expected, &schema, msgpack_flush_path, verify_rows);
        samples.push(E2eRunSample {
            rows_per_sec: total_rows as f64 / elapsed.as_secs_f64(),
            elapsed_ms: elapsed.as_secs_f64() * 1_000.0,
            commits: summary.commits,
            flush_reasons: summary.flush_reasons,
        });
    }

    let rps_vals: Vec<f64> = samples.iter().map(|s| s.rows_per_sec).collect();
    let ms_vals: Vec<f64> = samples.iter().map(|s| s.elapsed_ms).collect();
    let e2e_median_rows_per_sec = median_f64(rps_vals.clone());
    let e2e_min_rows_per_sec = rps_vals.iter().copied().fold(f64::INFINITY, f64::min);
    let e2e_max_rows_per_sec = rps_vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let e2e_median_elapsed_ms = median_f64(ms_vals);

    FormatBenchmarkResult {
        format,
        wire_size,
        producer_encode_ns_per_row,
        consumer_decode_coalesce_ns_per_row,
        e2e_median_rows_per_sec,
        e2e_min_rows_per_sec,
        e2e_max_rows_per_sec,
        e2e_median_elapsed_ms,
        e2e_samples: samples,
    }
}

pub fn format_run_samples(samples: &[E2eRunSample]) -> String {
    let parts: Vec<String> = samples
        .iter()
        .map(|s| {
            format!(
                "{} r/s ({} commits: {})",
                s.rows_per_sec.round() as u64,
                s.commits,
                s.flush_reasons
            )
        })
        .collect();
    parts.join(", ")
}

pub fn format_markdown_table(
    results: &[FormatBenchmarkResult],
    arrow_diag: &ArrowAlignmentDiagStats,
) -> String {
    let a64_full = arrow_diag.align64.full_stream.mean_bytes;
    let a64_elided = arrow_diag.align64.envelope_plus_batch.mean_bytes;
    let a8_full = arrow_diag.align8.full_stream.mean_bytes;
    let a8_elided = arrow_diag.align8.envelope_plus_batch.mean_bytes;

    let mut out = String::new();
    out.push_str("| Format | Bytes/Msg (min / mean / p99) | Shrink vs 64B Full / Elided | Shrink vs 8B Full / Elided | Queue Traffic (MiB / MB) | Producer Encode (ns/row) | Consumer Decode+Coalesce* (ns/row) | E2E DuckDB Throughput (rows/sec, median) | E2E Wall Time (ms, median) |\n");
    out.push_str("| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n");

    for r in results {
        let m = r.wire_size.mean_bytes;
        out.push_str(&format!(
            "| `{}` | {} / {:.1} / {} | {:.2}x / {:.2}x | {:.2}x / {:.2}x | {:.2} MiB ({:.2} MB) | {:.1} | {:.1} | {:.0} | {:.1} |\n",
            r.format.name(),
            r.wire_size.min_bytes,
            m,
            r.wire_size.p99_bytes,
            a64_full / m,
            a64_elided / m,
            a8_full / m,
            a8_elided / m,
            r.wire_size.total_mib,
            r.wire_size.total_mb_decimal,
            r.producer_encode_ns_per_row,
            r.consumer_decode_coalesce_ns_per_row,
            r.e2e_median_rows_per_sec,
            r.e2e_median_elapsed_ms,
        ));
    }

    // Size-only Arrow diagnostic rows (64-byte schema-elided + 8-byte full & schema-elided).
    let diag_rows: [(&str, &WireSizeStats, bool); 5] = [
        (
            "ArrowRecordBatchOnly (diag: align=64, 32B env + IPC RecordBatch, schema+EOS elided)",
            &arrow_diag.align64.envelope_plus_batch,
            true,
        ),
        (
            "ArrowRecordBatchOnlyRaw (diag: align=64, IPC RecordBatch alone, no env)",
            &arrow_diag.align64.batch_only_raw,
            false,
        ),
        (
            "ArrowSingleRowAlign8 (diag: align=8, 32B env + full IPC stream)",
            &arrow_diag.align8.full_stream,
            true,
        ),
        (
            "ArrowRecordBatchOnlyAlign8 (diag: align=8, 32B env + IPC RecordBatch, schema+EOS elided)",
            &arrow_diag.align8.envelope_plus_batch,
            true,
        ),
        (
            "ArrowRecordBatchOnlyAlign8Raw (diag: align=8, IPC RecordBatch alone, no env)",
            &arrow_diag.align8.batch_only_raw,
            false,
        ),
    ];

    for (label, stats, show_ratios) in diag_rows {
        let m = stats.mean_bytes;
        let (r64, r8) = if show_ratios {
            (
                format!("{:.2}x / {:.2}x", a64_full / m, a64_elided / m),
                format!("{:.2}x / {:.2}x", a8_full / m, a8_elided / m),
            )
        } else {
            ("—".to_owned(), "—".to_owned())
        };
        out.push_str(&format!(
            "| `{}` | {} / {:.1} / {} | {} | {} | {:.2} MiB ({:.2} MB) | — | — | — | — |\n",
            label,
            stats.min_bytes,
            m,
            stats.p99_bytes,
            r64,
            r8,
            stats.total_mib,
            stats.total_mb_decimal,
        ));
    }

    out
}

pub fn format_phase_breakdown_table(breakdowns: &[PhaseBreakdownResult]) -> String {
    let mut out = String::new();
    out.push_str("| Runner | Clock Reads/Row | Decode/Stage (ns/row) | Append (ns/row) | Commit (ns/row) | Total Consumer Work (ns/row) | Unaccounted elapsed (ns/row) | Instrumented Wall (ms) | Commits (Flush Reasons) |\n");
    out.push_str("| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :--- |\n");
    for b in breakdowns {
        out.push_str(&format!(
            "| `{}` | {} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {} ({}) |\n",
            b.label,
            b.clock_reads_per_row,
            b.decode_stage_ns_per_row,
            b.append_ns_per_row,
            b.commit_ns_per_row,
            b.consumer_work_ns_per_row,
            b.unaccounted_elapsed_ns_per_row,
            b.total_wall_ms,
            b.commits,
            b.flush_reasons,
        ));
    }
    out
}
