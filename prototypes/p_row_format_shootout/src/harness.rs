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
use crate::formats::{arrow_ipc, msgpack_fmt, postcard_fmt, rkyv_fmt};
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

fn median_f64(mut vals: Vec<f64>) -> f64 {
    vals.sort_by(|a, b| a.total_cmp(b));
    let n = vals.len();
    if n % 2 == 1 {
        vals[n / 2]
    } else {
        (vals[n / 2 - 1] + vals[n / 2]) / 2.0
    }
}

fn compute_wire_size_stats(encoded: &[Bytes]) -> WireSizeStats {
    assert!(!encoded.is_empty());
    let mut lens: Vec<usize> = encoded.iter().map(Bytes::len).collect();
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
    // Warm up allocator / caches on first 1,000 rows.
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
    // Warm up on first 1,000 rows.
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

/// Executes one full concurrent 4-producer -> bounded MPSC -> 1-consumer -> on-disk DuckDB run.
pub fn run_e2e_once(
    format: WireFormat,
    shards: &[Vec<LogicalEvent>],
    expected: &ExpectedStats,
    schema: &Arc<Schema>,
    msgpack_flush_path: ArrowFlushPath,
) -> (Duration, usize) {
    let dir = TempDir::new().expect("create TempDir for DuckDB");
    let db_path = dir.path().join("events.duckdb");
    let mut conn = open_fresh_db(&db_path).expect("open fresh on-disk DuckDB");

    let (tx, rx) = bounded::<Bytes>(CHANNEL_BOUND);
    let barrier = Arc::new(Barrier::new(shards.len() + 1));

    let (elapsed, commits, envelope_checksum, rows_committed) = thread::scope(|s| {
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
        // Drop original sender so channel disconnects cleanly when all 4 producers finish.
        drop(tx);

        barrier.wait();
        let start = Instant::now();

        let (rows_committed, commits, envelope_checksum) = match format {
            WireFormat::ArrowSingleRow => {
                let st = arrow_ipc::consume_to_duckdb(&rx, &mut conn, schema)
                    .expect("ArrowSingleRow consume");
                (st.rows_committed, st.commits, st.envelope_checksum)
            }
            WireFormat::RkyvZeroCopy => {
                let st = rkyv_fmt::consume_to_duckdb(&rx, &mut conn).expect("RkyvZeroCopy consume");
                (st.rows_committed, st.commits, st.envelope_checksum)
            }
            WireFormat::PostcardPositional => {
                let st = postcard_fmt::consume_to_duckdb(&rx, &mut conn)
                    .expect("PostcardPositional consume");
                (st.rows_committed, st.commits, st.envelope_checksum)
            }
            WireFormat::MsgPackDynamic => {
                let st = msgpack_fmt::consume_to_duckdb(&rx, &mut conn, schema, msgpack_flush_path)
                    .expect("MsgPackDynamic consume");
                (st.rows_committed, st.commits, st.envelope_checksum)
            }
        };

        let elapsed = start.elapsed();
        (elapsed, commits, envelope_checksum, rows_committed)
    });

    assert_eq!(
        rows_committed as i64,
        expected.row_count,
        "[{}] committed row count mismatch",
        format.name()
    );
    assert_eq!(
        envelope_checksum,
        expected.envelope_checksum,
        "[{}] e2e envelope checksum mismatch",
        format.name()
    );

    verify_events_table(&conn, expected, format.name()).expect("verify DuckDB events table");

    (elapsed, commits)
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

    // Drop the 100k pre-encoded buffer before running end-to-end tests.
    drop(encoded);

    let mut e2e_runs_rows_per_sec = Vec::with_capacity(e2e_runs);
    let mut e2e_elapsed_ms = Vec::with_capacity(e2e_runs);
    let mut commits_per_run = Vec::with_capacity(e2e_runs);

    for _ in 0..e2e_runs {
        let (elapsed, commits) =
            run_e2e_once(format, shards, expected, &schema, msgpack_flush_path);
        let rps = total_rows as f64 / elapsed.as_secs_f64();
        e2e_runs_rows_per_sec.push(rps);
        e2e_elapsed_ms.push(elapsed.as_secs_f64() * 1_000.0);
        commits_per_run.push(commits);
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

pub fn format_markdown_table(results: &[FormatBenchmarkResult]) -> String {
    let arrow_mean = results
        .iter()
        .find(|r| r.format == WireFormat::ArrowSingleRow)
        .map(|r| r.wire_size.mean_bytes)
        .unwrap_or(1.0);

    let mut out = String::new();
    out.push_str("| Format | Bytes/Msg (min / mean / p99) | Shrink vs Arrow | Queue Traffic (MiB / MB) | Producer Encode (ns/row) | Consumer Decode+Coalesce (ns/row) | E2E DuckDB Throughput (rows/sec, median) | E2E Wall Time (ms, median) |\n");
    out.push_str("| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n");

    for r in results {
        let ratio = arrow_mean / r.wire_size.mean_bytes;
        out.push_str(&format!(
            "| `{}` | {} / {:.1} / {} | {:.2}x | {:.2} MiB ({:.2} MB) | {:.1} | {:.1} | {:.0} | {:.1} |\n",
            r.format.name(),
            r.wire_size.min_bytes,
            r.wire_size.mean_bytes,
            r.wire_size.p99_bytes,
            ratio,
            r.wire_size.total_mib,
            r.wire_size.total_mb_decimal,
            r.producer_encode_ns_per_row,
            r.consumer_decode_coalesce_ns_per_row,
            r.e2e_median_rows_per_sec,
            r.e2e_median_elapsed_ms,
        ));
    }

    out
}
