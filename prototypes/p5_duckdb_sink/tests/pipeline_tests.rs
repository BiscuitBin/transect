use std::{
    path::Path,
    sync::{
        Arc, Barrier, Mutex, MutexGuard,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use crossbeam_channel::bounded;
use duckdb::Connection;
use p5_duckdb_sink::{
    CheckpointPolicy, CoalesceConfig, EnvelopeBatch, FailureStage, WriterBackend, WriterConfig,
    WriterStats, attach_envelope_columns, percentile_duration, read_dead_letter_batches,
    spawn_writer,
    synth::{
        CONSTRAINED_EVENTS_TABLE_DDL, ColumnOrder, EVENTS_TABLE_DDL, make_event_batch,
        make_heavy_payload_batch,
    },
};
use tempfile::tempdir;

/// Shared lock so timing-sensitive benchmark and checkpoint tests never overlap another test
/// during the default parallel `cargo test --release -- --nocapture` run.
static TIMING_LOCK: Mutex<()> = Mutex::new(());

fn acquire_test_lock() -> MutexGuard<'static, ()> {
    TIMING_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Verify in a single SQL query that every row in `events` matches the exact synthetic
/// generating formula (`ts_us`, `val`, `tag`, `producer_id`, `ingested_at_us` all derived
/// from `event_id`) with exact row count and `COUNT(DISTINCT event_id)`.
fn verify_all_benchmark_rows(db_path: &Path, label: &str, expected_rows: i64, rows_per_batch: i64) {
    let verify_conn = Connection::open(db_path).expect("reopen duckdb for verification");
    let (count, distinct_ids, formula_matching): (i64, i64, i64) = verify_conn
        .query_row(
            "SELECT
                COUNT(*),
                COUNT(DISTINCT event_id),
                COUNT(*) FILTER (WHERE
                    event_id >= 0
                    AND event_id < ?
                    AND ts_us = 1700000000000000 + event_id * 10
                    AND val = (event_id * 31 + 7) % 10000
                    AND tag = 'sensor-' || lpad(CAST(event_id % 256 AS VARCHAR), 3, '0')
                    AND producer_id = 'producer-' || CAST((event_id // ?) % 4 AS VARCHAR)
                    AND ingested_at_us = 1700000000000000 + (event_id // ?) * 1000
                )
             FROM events",
            [expected_rows, rows_per_batch, rows_per_batch],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .expect("full-row formula verification query");

    assert_eq!(count, expected_rows, "{label}: row count mismatch");
    assert_eq!(
        distinct_ids, expected_rows,
        "{label}: COUNT(DISTINCT event_id) mismatch"
    );
    assert_eq!(
        formula_matching, expected_rows,
        "{label}: not every row matched its generating formula"
    );
}

fn run_benchmark_mode(
    label: &str,
    backend: WriterBackend,
    coalesce: CoalesceConfig,
    batches: Vec<EnvelopeBatch>,
    fsync_mode: Option<&str>,
) -> (WriterStats, Duration) {
    let expected_batches = batches.len();
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("bench.duckdb");
    let dead_letter_dir = dir.path().join("dead_letter");

    let config = WriterConfig {
        db_path: db_path.clone(),
        table_name: "events".to_string(),
        ddl: EVENTS_TABLE_DDL.to_string(),
        backend,
        coalesce,
        dead_letter_dir,
        checkpoint_policy: None,
        checkpoint_threshold: None,
        fsync_mode: fsync_mode.map(str::to_string),
    };

    let (tx, rx) = bounded::<EnvelopeBatch>(64);
    let barrier = Arc::new(Barrier::new(2));
    let producer_barrier = Arc::clone(&barrier);

    let writer_handle = spawn_writer(config, rx);
    let producer_handle = thread::Builder::new()
        .name("synth-producer".to_string())
        .spawn(move || {
            producer_barrier.wait();
            for batch in batches {
                tx.send(batch).expect("send batch to writer");
            }
            drop(tx);
        })
        .expect("spawn producer");

    barrier.wait();
    let wall_start = Instant::now();
    producer_handle.join().expect("join producer");
    let stats = writer_handle
        .join()
        .expect("join writer")
        .expect("writer succeeded");
    let wall_elapsed = wall_start.elapsed();

    let rows_per_sec = (stats.rows_committed as f64) / wall_elapsed.as_secs_f64();
    let p50_flush = percentile_duration(&stats.flush_durations, 0.50);
    let p99_flush = percentile_duration(&stats.flush_durations, 0.99);
    let max_flush = stats
        .flush_durations
        .iter()
        .copied()
        .max()
        .unwrap_or(Duration::ZERO);

    println!(
        "[{label}]\n  \
         elapsed       = {:.3} s\n  \
         throughput    = {:.0} rows/sec\n  \
         flushes       = {}\n  \
         flush p50/p99/max = {:.2} ms / {:.2} ms / {:.2} ms\n  \
         live  .duckdb / .wal = {} bytes / {} bytes\n  \
         final .duckdb / .wal = {} bytes / {} bytes",
        wall_elapsed.as_secs_f64(),
        rows_per_sec,
        stats.flushes,
        p50_flush.as_secs_f64() * 1_000.0,
        p99_flush.as_secs_f64() * 1_000.0,
        max_flush.as_secs_f64() * 1_000.0,
        stats.live_db_bytes,
        stats.live_wal_bytes,
        stats.final_db_bytes,
        stats.final_wal_bytes,
    );

    if coalesce.max_rows == 1 && coalesce.max_wait.is_zero() {
        assert_eq!(
            stats.flushes, expected_batches,
            "{label}: expected 1 flush per batch in uncoalesced mode"
        );
    }

    // Verify all 500,000 rows query back accurately and every single row matches its
    // generating formula across all 6 columns (`event_id`, `ts_us`, `val`, `tag`,
    // `producer_id`, `ingested_at_us`).
    verify_all_benchmark_rows(&db_path, label, 500_000, 1_000);

    assert_eq!(
        stats.dead_letters.len(),
        0,
        "{label}: unexpected dead letters"
    );
    (stats, wall_elapsed)
}

#[test]
fn test_coalescing_and_backend_benchmark() {
    let _guard = acquire_test_lock();

    const NUM_BATCHES: usize = 500;
    const ROWS_PER_BATCH: usize = 1_000;

    let canonical_batches: Vec<EnvelopeBatch> = (0..NUM_BATCHES)
        .map(|i| {
            make_event_batch(
                i,
                (i * ROWS_PER_BATCH) as i64,
                ROWS_PER_BATCH,
                ColumnOrder::Canonical,
                None,
                None,
            )
        })
        .collect();

    // Mix canonical and shuffled column orders for Backend B (`ArrowSqlByName`).
    let shuffled_batches: Vec<EnvelopeBatch> = (0..NUM_BATCHES)
        .map(|i| {
            let order = match i % 3 {
                0 => ColumnOrder::Canonical,
                1 => ColumnOrder::ShuffledA,
                _ => ColumnOrder::ShuffledB,
            };
            make_event_batch(
                i,
                (i * ROWS_PER_BATCH) as i64,
                ROWS_PER_BATCH,
                order,
                None,
                None,
            )
        })
        .collect();

    println!("\n=== Benchmark: 500 batches x 1,000 rows (500,000 rows total) ===");

    let (_stats_uncoalesced, elapsed_uncoalesced) = run_benchmark_mode(
        "mode (a): uncoalesced per-batch commit (PositionalAppender)",
        WriterBackend::PositionalAppender,
        CoalesceConfig::uncoalesced(),
        canonical_batches.clone(),
        None,
    );

    let (_stats_appender, elapsed_appender) = run_benchmark_mode(
        "mode (b): coalesced PositionalAppender (122,880 rows / 250ms)",
        WriterBackend::PositionalAppender,
        CoalesceConfig::default(),
        canonical_batches,
        None,
    );

    let (_stats_arrow_sql, elapsed_arrow_sql) = run_benchmark_mode(
        "mode (c): coalesced ArrowSqlByName w/ shuffled columns + metadata (122,880 rows / 250ms)",
        WriterBackend::ArrowSqlByName,
        CoalesceConfig::default(),
        shuffled_batches.clone(),
        None,
    );

    // Supplemental baseline: uncoalesced ArrowSqlByName so we also measure pure coalescing
    // gain within Backend B itself.
    let (_stats_uncoalesced_sql, elapsed_uncoalesced_sql) = run_benchmark_mode(
        "supplemental: uncoalesced per-batch commit (ArrowSqlByName)",
        WriterBackend::ArrowSqlByName,
        CoalesceConfig::uncoalesced(),
        shuffled_batches,
        None,
    );

    let speedup_appender = elapsed_uncoalesced.as_secs_f64() / elapsed_appender.as_secs_f64();
    let speedup_arrow_sql = elapsed_uncoalesced.as_secs_f64() / elapsed_arrow_sql.as_secs_f64();
    let speedup_arrow_sql_self =
        elapsed_uncoalesced_sql.as_secs_f64() / elapsed_arrow_sql.as_secs_f64();
    let appender_vs_sql = elapsed_arrow_sql.as_secs_f64() / elapsed_appender.as_secs_f64();

    println!(
        "=== Speedup Summary ===\n  \
         coalesced PositionalAppender vs uncoalesced Appender : {:.2}x\n  \
         coalesced ArrowSqlByName     vs uncoalesced Appender : {:.2}x\n  \
         coalesced ArrowSqlByName     vs uncoalesced ArrowSQL : {:.2}x\n  \
         coalesced PositionalAppender vs coalesced ArrowSQL   : {:.2}x",
        speedup_appender, speedup_arrow_sql, speedup_arrow_sql_self, appender_vs_sql
    );
}

#[test]
fn test_coalescing_benchmark_fsync_full() {
    let _guard = acquire_test_lock();

    const NUM_BATCHES: usize = 500;
    const ROWS_PER_BATCH: usize = 1_000;

    let canonical_batches: Vec<EnvelopeBatch> = (0..NUM_BATCHES)
        .map(|i| {
            make_event_batch(
                i,
                (i * ROWS_PER_BATCH) as i64,
                ROWS_PER_BATCH,
                ColumnOrder::Canonical,
                None,
                None,
            )
        })
        .collect();

    println!(
        "\n=== Benchmark (fsync_mode = FULL): 500 batches x 1,000 rows (500,000 rows total) ==="
    );

    let (_stats_uncoalesced, elapsed_uncoalesced) = run_benchmark_mode(
        "mode (a) [fsync_mode=FULL]: uncoalesced per-batch commit (PositionalAppender)",
        WriterBackend::PositionalAppender,
        CoalesceConfig::uncoalesced(),
        canonical_batches.clone(),
        Some("FULL"),
    );

    let (_stats_appender, elapsed_appender) = run_benchmark_mode(
        "mode (b) [fsync_mode=FULL]: coalesced PositionalAppender (122,880 rows / 250ms)",
        WriterBackend::PositionalAppender,
        CoalesceConfig::default(),
        canonical_batches,
        Some("FULL"),
    );

    let speedup_appender = elapsed_uncoalesced.as_secs_f64() / elapsed_appender.as_secs_f64();

    println!(
        "=== Speedup Summary (fsync_mode = FULL) ===\n  \
         coalesced PositionalAppender vs uncoalesced Appender : {:.2}x",
        speedup_appender
    );
}

#[derive(Debug, Clone, Copy)]
struct SendSample {
    started_at: Instant,
    duration: Duration,
    depth_after_send: usize,
}

#[test]
fn test_checkpoint_pause_isolation() {
    let _guard = acquire_test_lock();

    // First 32 batches carry high-entropy 1,024-byte ASCII strings (32,000 rows ~= 32 MB) so
    // flush #1 + explicit `FORCE CHECKPOINT;` reliably takes > 20 ms even on fast Apple Silicon
    // NVMe. Subsequent paced batches (every 1 ms) are normal 1,000-row batches so hundreds of
    // concurrent sends overlap the checkpoint without ballooning RAM or post-checkpoint drain time.
    const HEAVY_BATCHES: usize = 32;
    const ROWS_PER_BATCH: usize = 1_000;
    const PAYLOAD_BYTES: usize = 1_024;
    const MIN_BATCHES: usize = 250;
    const MAX_BATCHES: usize = 3_000;
    const CHANNEL_CAPACITY: usize = 4_000;

    let heavy_pool: Vec<EnvelopeBatch> = (0..HEAVY_BATCHES)
        .map(|i| {
            make_heavy_payload_batch(
                i,
                (i * ROWS_PER_BATCH) as i64,
                ROWS_PER_BATCH,
                PAYLOAD_BYTES,
            )
        })
        .collect();
    let light_template = make_event_batch(
        HEAVY_BATCHES,
        (HEAVY_BATCHES * ROWS_PER_BATCH) as i64,
        ROWS_PER_BATCH,
        ColumnOrder::Canonical,
        None,
        None,
    );

    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("checkpoint.duckdb");
    let dead_letter_dir = dir.path().join("dead_letter");
    let cp_done = Arc::new(AtomicUsize::new(0));

    let config = WriterConfig {
        db_path: db_path.clone(),
        table_name: "events".to_string(),
        ddl: EVENTS_TABLE_DDL.to_string(),
        backend: WriterBackend::PositionalAppender,
        // Flush #1 triggers at 32,000 rows (~32 MB of incompressible ASCII strings), then
        // immediately runs `FORCE CHECKPOINT;` once while the producer keeps pushing every 1 ms.
        coalesce: CoalesceConfig {
            max_rows: HEAVY_BATCHES * ROWS_PER_BATCH,
            max_wait: Duration::from_millis(250),
        },
        dead_letter_dir,
        checkpoint_policy: Some(CheckpointPolicy {
            every_n_flushes: 1,
            max_checkpoints: Some(1),
            completed_counter: Some(Arc::clone(&cp_done)),
        }),
        // Prevent DuckDB from auto-checkpointing before our explicit `FORCE CHECKPOINT;`.
        checkpoint_threshold: Some("1GB".to_string()),
        fsync_mode: None,
    };

    let (tx, rx) = bounded::<EnvelopeBatch>(CHANNEL_CAPACITY);
    let writer_handle = spawn_writer(config, rx);
    let producer_cp_done = Arc::clone(&cp_done);

    let producer_handle = thread::Builder::new()
        .name("paced-producer".to_string())
        .spawn(move || {
            let mut send_samples: Vec<SendSample> = Vec::with_capacity(MIN_BATCHES);
            let start = Instant::now();
            let mut trailing_after_cp = 0usize;

            for i in 0..MAX_BATCHES {
                let target = start + Duration::from_millis(i as u64);
                if let Some(remaining) = target.checked_duration_since(Instant::now()) {
                    thread::sleep(remaining);
                }

                let batch = if i < HEAVY_BATCHES {
                    heavy_pool[i].clone()
                } else {
                    light_template.clone()
                };
                let started_at = Instant::now();
                tx.send(batch).expect("enqueue batch");
                let duration = started_at.elapsed();
                let depth_after_send = tx.len();
                send_samples.push(SendSample {
                    started_at,
                    duration,
                    depth_after_send,
                });

                if producer_cp_done.load(Ordering::Acquire) >= 1 {
                    trailing_after_cp += 1;
                    if send_samples.len() >= MIN_BATCHES && trailing_after_cp >= 25 {
                        break;
                    }
                }
            }
            drop(tx);
            send_samples
        })
        .expect("spawn paced producer");

    let send_samples = producer_handle.join().expect("join producer");
    let stats = writer_handle
        .join()
        .expect("join writer")
        .expect("writer succeeded");

    let send_durations: Vec<Duration> = send_samples.iter().map(|s| s.duration).collect();
    let p50_send = percentile_duration(&send_durations, 0.50);
    let p99_send = percentile_duration(&send_durations, 0.99);
    let max_send = send_durations
        .iter()
        .copied()
        .max()
        .unwrap_or(Duration::ZERO);
    let peak_depth_overall = send_samples
        .iter()
        .map(|s| s.depth_after_send)
        .max()
        .unwrap_or(0);

    let max_flush = stats
        .flush_durations
        .iter()
        .copied()
        .max()
        .unwrap_or(Duration::ZERO);
    let max_checkpoint = stats
        .checkpoints
        .iter()
        .map(|w| w.duration())
        .max()
        .unwrap_or(Duration::ZERO);

    // Measure sends and peak channel depth strictly inside the `FORCE CHECKPOINT;` interval.
    let mut during_cp_durations = Vec::new();
    let mut peak_depth_during_cp = 0usize;
    for sample in &send_samples {
        if stats
            .checkpoints
            .iter()
            .any(|w| sample.started_at >= w.started_at && sample.started_at <= w.finished_at)
        {
            during_cp_durations.push(sample.duration);
            peak_depth_during_cp = peak_depth_during_cp.max(sample.depth_after_send);
        }
    }
    let during_cp_p99 = percentile_duration(&during_cp_durations, 0.99);
    let during_cp_max = during_cp_durations
        .iter()
        .copied()
        .max()
        .unwrap_or(Duration::ZERO);

    println!(
        "\n=== Checkpoint Pause Isolation (capacity={CHANNEL_CAPACITY}) ===\n  \
         batches sent / committed            = {} / {}\n  \
         upstream send p50/p99/max           = {:.4} ms / {:.4} ms / {:.4} ms\n  \
         peak channel depth (overall / cp)   = {} / {} (of {CHANNEL_CAPACITY})\n  \
         duckdb flushes / checkpoints        = {} / {}\n  \
         max flush duration                  = {:.2} ms\n  \
         max FORCE CHECKPOINT                = {:.2} ms\n  \
         sends during FORCE CHECKPOINT       = {} (p99 = {:.4} ms, max = {:.4} ms)",
        send_samples.len(),
        stats.batches_committed,
        p50_send.as_secs_f64() * 1_000.0,
        p99_send.as_secs_f64() * 1_000.0,
        max_send.as_secs_f64() * 1_000.0,
        peak_depth_overall,
        peak_depth_during_cp,
        stats.flushes,
        stats.checkpoints.len(),
        max_flush.as_secs_f64() * 1_000.0,
        max_checkpoint.as_secs_f64() * 1_000.0,
        during_cp_durations.len(),
        during_cp_p99.as_secs_f64() * 1_000.0,
        during_cp_max.as_secs_f64() * 1_000.0,
    );

    assert_eq!(stats.batches_committed, send_samples.len());
    assert_eq!(stats.rows_committed, send_samples.len() * ROWS_PER_BATCH);
    assert!(
        !stats.checkpoints.is_empty(),
        "expected at least one explicit FORCE CHECKPOINT"
    );
    assert!(
        max_checkpoint > Duration::from_millis(20),
        "expected FORCE CHECKPOINT pause > 20 ms, measured {:.2} ms",
        max_checkpoint.as_secs_f64() * 1_000.0
    );
    assert!(
        !during_cp_durations.is_empty(),
        "expected upstream sends to overlap concurrently with FORCE CHECKPOINT"
    );
    assert!(
        peak_depth_during_cp > 0,
        "expected channel queue depth to grow during FORCE CHECKPOINT"
    );
    assert!(
        p99_send < Duration::from_millis(1),
        "expected upstream p99 enqueue latency < 1 ms, measured {:.4} ms",
        p99_send.as_secs_f64() * 1_000.0
    );
    assert!(
        during_cp_p99 < Duration::from_millis(1),
        "expected upstream p99 enqueue latency during FORCE CHECKPOINT < 1 ms, measured {:.4} ms",
        during_cp_p99.as_secs_f64() * 1_000.0
    );
}

#[test]
fn test_checkpoint_backpressure_when_channel_undersized() {
    let _guard = acquire_test_lock();

    // Companion test proving the real operating limit of Hypothesis 1 (`capacity >= rate * pause`):
    // with `CHANNEL_CAPACITY = 16` at 1 batch/ms (~16 ms buffer), the channel fills during
    // flush #1 + `FORCE CHECKPOINT;` and `channel.send()` blocks for roughly the remaining pause.
    const HEAVY_BATCHES: usize = 32;
    const ROWS_PER_BATCH: usize = 1_000;
    const PAYLOAD_BYTES: usize = 1_024;
    const CHANNEL_CAPACITY: usize = 16;
    const MIN_BATCHES: usize = 100;
    const MAX_BATCHES: usize = 2_000;

    let heavy_pool: Vec<EnvelopeBatch> = (0..HEAVY_BATCHES)
        .map(|i| {
            make_heavy_payload_batch(
                i,
                (i * ROWS_PER_BATCH) as i64,
                ROWS_PER_BATCH,
                PAYLOAD_BYTES,
            )
        })
        .collect();
    let light_template = make_event_batch(
        HEAVY_BATCHES,
        (HEAVY_BATCHES * ROWS_PER_BATCH) as i64,
        ROWS_PER_BATCH,
        ColumnOrder::Canonical,
        None,
        None,
    );

    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("checkpoint_backpressure.duckdb");
    let dead_letter_dir = dir.path().join("dead_letter");
    let cp_done = Arc::new(AtomicUsize::new(0));

    let config = WriterConfig {
        db_path: db_path.clone(),
        table_name: "events".to_string(),
        ddl: EVENTS_TABLE_DDL.to_string(),
        backend: WriterBackend::PositionalAppender,
        coalesce: CoalesceConfig {
            max_rows: HEAVY_BATCHES * ROWS_PER_BATCH,
            max_wait: Duration::from_millis(250),
        },
        dead_letter_dir,
        checkpoint_policy: Some(CheckpointPolicy {
            every_n_flushes: 1,
            max_checkpoints: Some(1),
            completed_counter: Some(Arc::clone(&cp_done)),
        }),
        checkpoint_threshold: Some("1GB".to_string()),
        fsync_mode: None,
    };

    let (tx, rx) = bounded::<EnvelopeBatch>(CHANNEL_CAPACITY);
    let writer_handle = spawn_writer(config, rx);
    let producer_cp_done = Arc::clone(&cp_done);

    let producer_handle = thread::Builder::new()
        .name("backpressure-producer".to_string())
        .spawn(move || {
            let mut send_samples: Vec<SendSample> = Vec::with_capacity(MIN_BATCHES);
            let start = Instant::now();
            let mut trailing_after_cp = 0usize;

            for i in 0..MAX_BATCHES {
                let target = start + Duration::from_millis(i as u64);
                if let Some(remaining) = target.checked_duration_since(Instant::now()) {
                    thread::sleep(remaining);
                }

                let batch = if i < HEAVY_BATCHES {
                    heavy_pool[i].clone()
                } else {
                    light_template.clone()
                };
                let started_at = Instant::now();
                tx.send(batch).expect("enqueue batch");
                let duration = started_at.elapsed();
                let depth_after_send = tx.len();
                send_samples.push(SendSample {
                    started_at,
                    duration,
                    depth_after_send,
                });

                if producer_cp_done.load(Ordering::Acquire) >= 1 {
                    trailing_after_cp += 1;
                    if send_samples.len() >= MIN_BATCHES && trailing_after_cp >= 25 {
                        break;
                    }
                }
            }
            drop(tx);
            send_samples
        })
        .expect("spawn backpressure producer");

    let send_samples = producer_handle.join().expect("join producer");
    let stats = writer_handle
        .join()
        .expect("join writer")
        .expect("writer succeeded");

    let send_durations: Vec<Duration> = send_samples.iter().map(|s| s.duration).collect();
    let p50_send = percentile_duration(&send_durations, 0.50);
    let p99_send = percentile_duration(&send_durations, 0.99);
    let max_sample = send_samples
        .iter()
        .copied()
        .max_by_key(|s| s.duration)
        .expect("at least one send");
    let peak_depth = send_samples
        .iter()
        .map(|s| s.depth_after_send)
        .max()
        .unwrap_or(0);
    let blocked_over_1ms = send_durations
        .iter()
        .filter(|d| **d > Duration::from_millis(1))
        .count();

    let flush1 = stats.flush_windows[0];
    let cp = stats.checkpoints[0];
    let total_writer_pause = cp.finished_at.saturating_duration_since(flush1.started_at);
    let expected_remaining_pause = cp
        .finished_at
        .saturating_duration_since(max_sample.started_at);

    println!(
        "\n=== Checkpoint Backpressure (undersized capacity={CHANNEL_CAPACITY}) ===\n  \
         batches sent / committed            = {} / {}\n  \
         peak channel depth                  = {} / {CHANNEL_CAPACITY}\n  \
         flush #1 / FORCE CHECKPOINT / total = {:.2} ms / {:.2} ms / {:.2} ms\n  \
         upstream send p50/p99/max           = {:.4} ms / {:.2} ms / {:.2} ms\n  \
         sends blocked > 1 ms                = {}\n  \
         expected remaining pause at block   = {:.2} ms (observed max send = {:.2} ms)",
        send_samples.len(),
        stats.batches_committed,
        peak_depth,
        flush1.duration().as_secs_f64() * 1_000.0,
        cp.duration().as_secs_f64() * 1_000.0,
        total_writer_pause.as_secs_f64() * 1_000.0,
        p50_send.as_secs_f64() * 1_000.0,
        p99_send.as_secs_f64() * 1_000.0,
        max_sample.duration.as_secs_f64() * 1_000.0,
        blocked_over_1ms,
        expected_remaining_pause.as_secs_f64() * 1_000.0,
        max_sample.duration.as_secs_f64() * 1_000.0,
    );

    assert_eq!(stats.batches_committed, send_samples.len());
    assert_eq!(
        peak_depth, CHANNEL_CAPACITY,
        "expected undersized channel to fill to capacity {CHANNEL_CAPACITY}"
    );
    assert!(
        total_writer_pause > Duration::from_millis(20),
        "expected flush #1 + FORCE CHECKPOINT pause > 20 ms, measured {:.2} ms",
        total_writer_pause.as_secs_f64() * 1_000.0
    );
    assert!(
        max_sample.started_at >= flush1.started_at && max_sample.started_at <= cp.finished_at,
        "expected longest blocked send to start inside [flush #1 start, FORCE CHECKPOINT end]"
    );
    assert!(
        expected_remaining_pause > Duration::ZERO,
        "expected positive remaining pause at block start, measured {:?}",
        expected_remaining_pause
    );
    // Once the 16-slot channel fills, send() must block for roughly the pause (at least half of
    // FORCE CHECKPOINT, and at least the remaining time until FORCE CHECKPOINT finishes minus
    // tiny thread-wakeup slack).
    assert!(
        max_sample.duration >= cp.duration().mul_f64(0.5),
        "expected max send() block ({:.2} ms) >= 50% of FORCE CHECKPOINT ({:.2} ms)",
        max_sample.duration.as_secs_f64() * 1_000.0,
        cp.duration().as_secs_f64() * 1_000.0,
    );
    assert!(
        max_sample.duration >= expected_remaining_pause.saturating_sub(Duration::from_millis(5)),
        "expected blocked send() ({:.2} ms) to wait until FORCE CHECKPOINT finished ({:.2} ms remaining)",
        max_sample.duration.as_secs_f64() * 1_000.0,
        expected_remaining_pause.as_secs_f64() * 1_000.0,
    );
    assert!(
        max_sample.duration <= total_writer_pause + Duration::from_millis(100),
        "expected blocked send() ({:.2} ms) not to vastly exceed total writer pause ({:.2} ms)",
        max_sample.duration.as_secs_f64() * 1_000.0,
        total_writer_pause.as_secs_f64() * 1_000.0,
    );
}

fn verify_dead_letter_scenario(
    label: &str,
    backend: WriterBackend,
    poison_check_row: Option<usize>,
    poison_null_row: Option<usize>,
    shuffle_columns: bool,
    expected_coalesced_stage: FailureStage,
    expected_replay_stage: FailureStage,
) {
    const VALID_BEFORE: usize = 25;
    const VALID_AFTER: usize = 25;
    const ROWS_PER_BATCH: usize = 1_000;
    const TOTAL_BATCHES: usize = VALID_BEFORE + 1 + VALID_AFTER;

    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("dead_letter_test.duckdb");
    let dead_letter_dir = dir.path().join("dead_letters");

    let config = WriterConfig {
        db_path: db_path.clone(),
        table_name: "events".to_string(),
        ddl: CONSTRAINED_EVENTS_TABLE_DDL.to_string(),
        backend,
        coalesce: CoalesceConfig::default(), // 122,880 rows / 250ms -> all 51,000 rows in one window
        dead_letter_dir: dead_letter_dir.clone(),
        checkpoint_policy: None,
        checkpoint_threshold: None,
        fsync_mode: None,
    };

    let mut all_batches = Vec::with_capacity(TOTAL_BATCHES);
    for i in 0..TOTAL_BATCHES {
        let is_poison = i == VALID_BEFORE;
        let order = if shuffle_columns && i % 2 == 1 {
            ColumnOrder::ShuffledA
        } else {
            ColumnOrder::Canonical
        };
        let batch = make_event_batch(
            i,
            (i * ROWS_PER_BATCH) as i64,
            ROWS_PER_BATCH,
            order,
            if is_poison { poison_check_row } else { None },
            if is_poison { poison_null_row } else { None },
        );
        all_batches.push(batch);
    }
    let expected_poisoned_batch = all_batches[VALID_BEFORE].batch.clone();

    let (tx, rx) = bounded::<EnvelopeBatch>(128);
    let writer_handle = spawn_writer(config, rx);

    for batch in all_batches {
        tx.send(batch).expect("send batch");
    }
    drop(tx);

    let stats = writer_handle
        .join()
        .expect("join writer")
        .expect("writer exited cleanly");

    println!(
        "\n=== Dead-Letter Isolation ({label}) ===\n  \
         flushes={} fallback_replays={} coalesced_failure_stages={:?} batches_committed={} rows_committed={} dead_letters={}",
        stats.flushes,
        stats.fallback_replays,
        stats.coalesced_failure_stages,
        stats.batches_committed,
        stats.rows_committed,
        stats.dead_letters.len(),
    );
    for dl in &stats.dead_letters {
        println!(
            "  dead_letter: path={} rows={} failure_stage={} error={}",
            dl.path.display(),
            dl.num_rows,
            dl.failure_stage,
            dl.error
        );
    }

    assert_eq!(
        stats.flushes, 1,
        "{label}: expected all 51 batches (51,000 rows) in a single coalesced window"
    );
    assert_eq!(
        stats.fallback_replays, 1,
        "{label}: expected 1 fallback replay after coalesced failure"
    );
    assert_eq!(
        stats.coalesced_failure_stages,
        vec![expected_coalesced_stage],
        "{label}: unexpected coalesced failure stage"
    );
    assert_eq!(
        stats.batches_committed,
        VALID_BEFORE + VALID_AFTER,
        "{label}: expected 50 valid batches committed"
    );
    assert_eq!(
        stats.rows_committed,
        (VALID_BEFORE + VALID_AFTER) * ROWS_PER_BATCH,
        "{label}: expected 50,000 valid rows committed"
    );
    assert_eq!(
        stats.dead_letters.len(),
        1,
        "{label}: expected exactly 1 dead-letter batch"
    );

    let dl = &stats.dead_letters[0];
    assert_eq!(
        dl.failure_stage, expected_replay_stage,
        "{label}: unexpected individual replay failure stage"
    );
    assert!(
        dl.path.exists(),
        "{label}: dead-letter .arrow file does not exist at {}",
        dl.path.display()
    );
    let decoded = read_dead_letter_batches(&dl.path).expect("decode dead-letter .arrow file");
    assert_eq!(
        decoded.len(),
        1,
        "{label}: expected 1 RecordBatch in dead-letter .arrow file"
    );
    assert_eq!(
        decoded[0], expected_poisoned_batch,
        "{label}: decoded dead-letter RecordBatch did not match the exact poisoned batch"
    );

    // Verify DuckDB contains all 50 valid batches (exact count, distinct event_ids, and sum)
    // and none of the poisoned batch's event_ids.
    let verify_conn = Connection::open(&db_path).expect("reopen duckdb");
    let (total_rows, distinct_ids, sum_ids): (i64, i64, i64) = verify_conn
        .query_row(
            "SELECT COUNT(*), COUNT(DISTINCT event_id), CAST(SUM(event_id) AS BIGINT) FROM events",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .expect("aggregate verification");

    let total_all_rows = (TOTAL_BATCHES * ROWS_PER_BATCH) as i64;
    let poison_start_id = (VALID_BEFORE * ROWS_PER_BATCH) as i64;
    let poison_end_id = poison_start_id + ROWS_PER_BATCH as i64;
    let expected_sum_all = (total_all_rows - 1) * total_all_rows / 2;
    let expected_sum_poison = (poison_start_id + poison_end_id - 1) * (ROWS_PER_BATCH as i64) / 2;
    let expected_sum_valid = expected_sum_all - expected_sum_poison;

    assert_eq!(total_rows, 50_000, "{label}: DuckDB row count mismatch");
    assert_eq!(
        distinct_ids, 50_000,
        "{label}: COUNT(DISTINCT event_id) mismatch"
    );
    assert_eq!(
        sum_ids, expected_sum_valid,
        "{label}: SUM(event_id) mismatch"
    );

    let poisoned_present: i64 = verify_conn
        .query_row(
            "SELECT COUNT(*) FROM events WHERE event_id >= ? AND event_id < ?",
            [poison_start_id, poison_end_id],
            |r| r.get(0),
        )
        .expect("poison range check");
    assert_eq!(
        poisoned_present, 0,
        "{label}: rows from poisoned batch leaked into DuckDB"
    );
}

#[test]
fn test_explicit_flush_dead_letter_isolation() {
    let _guard = acquire_test_lock();

    // Primary prompt test: PositionalAppender with explicit `appender.flush()` on CHECK (val >= 0).
    // Asserts that `FailureStage::Flush` (not `append_record_batch` or `commit`) caught the error.
    verify_dead_letter_scenario(
        "PositionalAppender + CHECK (val >= 0)",
        WriterBackend::PositionalAppender,
        Some(500),
        None,
        false,
        FailureStage::Flush,
        FailureStage::Flush,
    );
}

#[test]
fn test_dead_letter_not_null_and_arrow_sql_and_continuation() {
    let _guard = acquire_test_lock();

    // 1. PositionalAppender + NOT NULL constraint -> caught by explicit `appender.flush()`
    verify_dead_letter_scenario(
        "PositionalAppender + NOT NULL",
        WriterBackend::PositionalAppender,
        None,
        Some(500),
        false,
        FailureStage::Flush,
        FailureStage::Flush,
    );

    // 2. ArrowSqlByName + CHECK (val >= 0) with shuffled columns -> caught by `stmt.execute()`
    verify_dead_letter_scenario(
        "ArrowSqlByName + CHECK (val >= 0) + shuffled columns",
        WriterBackend::ArrowSqlByName,
        Some(500),
        None,
        true,
        FailureStage::Execute,
        FailureStage::Execute,
    );

    // 3. ArrowSqlByName + NOT NULL with shuffled columns -> caught by `stmt.execute()`
    verify_dead_letter_scenario(
        "ArrowSqlByName + NOT NULL + shuffled columns",
        WriterBackend::ArrowSqlByName,
        None,
        Some(500),
        true,
        FailureStage::Execute,
        FailureStage::Execute,
    );

    // 4. Verify the writer loop continues accepting and committing subsequent windows cleanly
    //    after a dead-letter recovery on the exact same live connection.
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("continuation.duckdb");
    let dead_letter_dir = dir.path().join("dead_letters");
    let config = WriterConfig {
        db_path: db_path.clone(),
        table_name: "events".to_string(),
        ddl: CONSTRAINED_EVENTS_TABLE_DDL.to_string(),
        backend: WriterBackend::PositionalAppender,
        coalesce: CoalesceConfig {
            max_rows: 122_880,
            max_wait: Duration::from_millis(50),
        },
        dead_letter_dir,
        checkpoint_policy: None,
        checkpoint_threshold: None,
        fsync_mode: None,
    };

    let (tx, rx) = bounded::<EnvelopeBatch>(64);
    let writer_handle = spawn_writer(config, rx);

    // Window 1: valid + poisoned + valid
    let poisoned_env = make_event_batch(1, 1_000, 1_000, ColumnOrder::Canonical, Some(10), None);
    let expected_poisoned_batch = poisoned_env.batch.clone();
    tx.send(make_event_batch(
        0,
        0,
        1_000,
        ColumnOrder::Canonical,
        None,
        None,
    ))
    .unwrap();
    tx.send(poisoned_env).unwrap();
    tx.send(make_event_batch(
        2,
        2_000,
        1_000,
        ColumnOrder::Canonical,
        None,
        None,
    ))
    .unwrap();

    // Let window 1 flush via the 50 ms coalescing timer.
    thread::sleep(Duration::from_millis(120));

    // Window 2: clean batches sent AFTER dead-letter recovery on the still-running writer.
    tx.send(make_event_batch(
        3,
        3_000,
        1_000,
        ColumnOrder::Canonical,
        None,
        None,
    ))
    .unwrap();
    tx.send(make_event_batch(
        4,
        4_000,
        1_000,
        ColumnOrder::Canonical,
        None,
        None,
    ))
    .unwrap();
    drop(tx);

    let stats = writer_handle.join().unwrap().unwrap();
    assert_eq!(stats.flushes, 2);
    assert_eq!(stats.fallback_replays, 1);
    assert_eq!(stats.coalesced_failure_stages, vec![FailureStage::Flush]);
    assert_eq!(stats.batches_committed, 4);
    assert_eq!(stats.rows_committed, 4_000);
    assert_eq!(stats.dead_letters.len(), 1);
    assert_eq!(stats.dead_letters[0].failure_stage, FailureStage::Flush);
    assert!(stats.dead_letters[0].path.exists());
    let decoded = read_dead_letter_batches(&stats.dead_letters[0].path)
        .expect("decode continuation dead-letter .arrow file");
    assert_eq!(decoded, vec![expected_poisoned_batch]);

    let verify_conn = Connection::open(&db_path).unwrap();
    let count: i64 = verify_conn
        .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 4_000);
}

fn verify_above_internal_flush_window(
    label: &str,
    poison_batch_idx: usize,
    total_batches: usize,
    expected_coalesced_stage: FailureStage,
    expected_replay_stage: FailureStage,
) {
    const ROWS_PER_BATCH: usize = 1_000;

    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("internal_flush.duckdb");
    let dead_letter_dir = dir.path().join("dead_letters");
    let config = WriterConfig {
        db_path: db_path.clone(),
        table_name: "events".to_string(),
        ddl: CONSTRAINED_EVENTS_TABLE_DDL.to_string(),
        backend: WriterBackend::PositionalAppender,
        coalesce: CoalesceConfig {
            max_rows: 250_000,
            max_wait: Duration::from_millis(500),
        },
        dead_letter_dir,
        checkpoint_policy: None,
        checkpoint_threshold: None,
        fsync_mode: None,
    };

    let (tx, rx) = bounded::<EnvelopeBatch>(256);
    let writer_handle = spawn_writer(config, rx);
    let mut expected_poisoned_batch = None;
    for i in 0..total_batches {
        let poison = if i == poison_batch_idx {
            Some(500)
        } else {
            None
        };
        let env = make_event_batch(
            i,
            (i * ROWS_PER_BATCH) as i64,
            ROWS_PER_BATCH,
            ColumnOrder::Canonical,
            poison,
            None,
        );
        if i == poison_batch_idx {
            expected_poisoned_batch = Some(env.batch.clone());
        }
        tx.send(env).unwrap();
    }
    drop(tx);

    let stats = writer_handle.join().unwrap().unwrap();
    let verify_conn = Connection::open(&db_path).unwrap();
    let (count, distinct_ids, sum_ids): (i64, i64, i64) = verify_conn
        .query_row(
            "SELECT COUNT(*), COUNT(DISTINCT event_id), CAST(SUM(event_id) AS BIGINT) FROM events",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();

    let total_all_rows = (total_batches * ROWS_PER_BATCH) as i64;
    let poison_start_id = (poison_batch_idx * ROWS_PER_BATCH) as i64;
    let poison_end_id = poison_start_id + ROWS_PER_BATCH as i64;
    let expected_sum_valid = ((total_all_rows - 1) * total_all_rows / 2)
        - ((poison_start_id + poison_end_id - 1) * (ROWS_PER_BATCH as i64) / 2);

    println!(
        "\n=== Internal Flush Boundary (>204,800 rows: {label}) ===\n  \
         flushes={} fallback_replays={} coalesced_failure_stages={:?} replay_stage={} \
         committed_rows={} db_count={} distinct_ids={} dead_letters={}",
        stats.flushes,
        stats.fallback_replays,
        stats.coalesced_failure_stages,
        stats.dead_letters[0].failure_stage,
        stats.rows_committed,
        count,
        distinct_ids,
        stats.dead_letters.len()
    );

    assert_eq!(stats.flushes, 1);
    assert_eq!(stats.fallback_replays, 1);
    assert_eq!(
        stats.coalesced_failure_stages,
        vec![expected_coalesced_stage]
    );
    assert_eq!(stats.dead_letters.len(), 1);
    assert_eq!(stats.dead_letters[0].failure_stage, expected_replay_stage);
    assert!(stats.dead_letters[0].path.exists());
    let decoded = read_dead_letter_batches(&stats.dead_letters[0].path)
        .expect("decode >204.8k dead-letter .arrow file");
    assert_eq!(
        decoded,
        vec![expected_poisoned_batch.expect("poisoned batch captured")],
        "{label}: decoded dead-letter RecordBatch mismatch"
    );
    assert_eq!(count, ((total_batches - 1) * ROWS_PER_BATCH) as i64);
    assert_eq!(
        distinct_ids, count,
        "{label}: rollback must not leave duplicate rows"
    );
    assert_eq!(
        sum_ids, expected_sum_valid,
        "{label}: SUM(event_id) mismatch"
    );
}

#[test]
fn test_appender_rollback_atomicity_past_internal_flush_and_drop_gotcha() {
    let _guard = acquire_test_lock();

    // 1a. Poisoned batch AFTER DuckDB's internal 204,800-row appender auto-flush boundary
    //     (210 valid batches -> internal auto-flush -> 1 poisoned batch -> 5 valid batches):
    //     explicit `appender.flush()` raises the error (`FailureStage::Flush`), and `tx.rollback()`
    //     cleanly reverts the 204,800+ internally-flushed rows (zero duplicates on replay).
    verify_above_internal_flush_window(
        "poison AFTER 204,800-row auto-flush (batch 210/216)",
        210,
        216,
        FailureStage::Flush,
        FailureStage::Flush,
    );

    // 1b. Poisoned batch BEFORE DuckDB's internal 204,800-row appender auto-flush boundary
    //     (100 valid batches -> 1 poisoned batch -> 115 valid batches):
    //     DuckDB's internal auto-flush fires inside `append_record_batch()` around row 204,800
    //     (`FailureStage::AppendRecordBatch`), whereas individual 1,000-row replay catches it at
    //     explicit `appender.flush()` (`FailureStage::Flush`).
    verify_above_internal_flush_window(
        "poison BEFORE 204,800-row auto-flush (batch 100/216)",
        100,
        216,
        FailureStage::AppendRecordBatch,
        FailureStage::Flush,
    );

    // 2. Demonstrate why explicit `appender.flush()` before `tx.commit()` is mandatory:
    //    dropping an `Appender` without calling `flush()` silently discards the constraint error!
    let dir = tempdir().expect("tempdir");
    let drop_db = dir.path().join("drop_gotcha.duckdb");
    let mut conn = Connection::open(&drop_db).unwrap();
    conn.execute_batch(CONSTRAINED_EVENTS_TABLE_DDL).unwrap();
    let poisoned = make_event_batch(0, 0, 100, ColumnOrder::Canonical, Some(10), None);
    let full = attach_envelope_columns(&poisoned).unwrap();

    let commit_res = {
        let tx = conn.transaction().unwrap();
        {
            let mut app = tx.appender("events").unwrap();
            // Small batch stays buffered; append_record_batch returns Ok(())!
            app.append_record_batch(full).unwrap();
            // Intentionally omit `app.flush()?` — `Drop` calls `duckdb_appender_destroy`
            // and discards the flush error!
        }
        tx.commit()
    };
    let rows_after_silent_drop: i64 = conn
        .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
        .unwrap();
    println!(
        "=== Implicit Drop Without Explicit flush() Gotcha ===\n  \
         tx.commit() returned: {commit_res:?}\n  \
         rows persisted in DB: {rows_after_silent_drop}"
    );
    assert!(
        commit_res.is_ok(),
        "expected tx.commit() to return Ok(()) when Appender::drop discarded flush error, got {commit_res:?}"
    );
    assert_eq!(rows_after_silent_drop, 0);
}

#[test]
fn test_appender_with_columns_shuffled_diagnostic() {
    let _guard = acquire_test_lock();

    // Diagnostic experiment for FINDINGS.md: test whether DuckDB 2.x's
    // `Appender::add_column` / `clear_columns` works with `append_record_batch` on shuffled schemas
    // and benchmark it against zero-copy Rust `RecordBatch::project()` + `PositionalAppender`.
    const NUM_BATCHES: usize = 500;
    const ROWS_PER_BATCH: usize = 1_000;

    let shuffled_batches: Vec<EnvelopeBatch> = (0..NUM_BATCHES)
        .map(|i| {
            let order = match i % 3 {
                0 => ColumnOrder::Canonical,
                1 => ColumnOrder::ShuffledA,
                _ => ColumnOrder::ShuffledB,
            };
            make_event_batch(
                i,
                (i * ROWS_PER_BATCH) as i64,
                ROWS_PER_BATCH,
                order,
                None,
                None,
            )
        })
        .collect();

    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("appender_cols.duckdb");
    let mut conn = Connection::open(&db_path).expect("open");
    conn.execute_batch(EVENTS_TABLE_DDL).expect("ddl");

    let start = Instant::now();
    let mut chunk_start = 0usize;
    let mut flushes_add_col = 0usize;
    while chunk_start < shuffled_batches.len() {
        let mut rows = 0usize;
        let mut chunk_end = chunk_start;
        while chunk_end < shuffled_batches.len() && rows < 122_880 {
            rows += shuffled_batches[chunk_end].batch.num_rows();
            chunk_end += 1;
        }
        let tx = conn.transaction().expect("tx");
        {
            let mut app = tx.appender("events").expect("appender");
            let mut active_cols: Vec<String> = Vec::new();
            for env in &shuffled_batches[chunk_start..chunk_end] {
                let full = attach_envelope_columns(env).expect("attach envelope");
                let batch_cols: Vec<String> = full
                    .schema()
                    .fields()
                    .iter()
                    .map(|f| f.name().clone())
                    .collect();
                if batch_cols != active_cols {
                    app.clear_columns().expect("clear_columns");
                    for col in &batch_cols {
                        app.add_column(col).expect("add_column");
                    }
                    active_cols = batch_cols;
                }
                app.append_record_batch(full).expect("append_record_batch");
            }
            app.flush().expect("flush");
        }
        tx.commit().expect("commit");
        flushes_add_col += 1;
        chunk_start = chunk_end;
    }
    drop(conn);
    let elapsed = start.elapsed();

    let expected_rows: i64 = (NUM_BATCHES * ROWS_PER_BATCH) as i64;
    verify_all_benchmark_rows(
        &db_path,
        "diagnostic: Appender w/ dynamic add_column()",
        expected_rows,
        ROWS_PER_BATCH as i64,
    );

    println!(
        "\n=== Diagnostic: Appender w/ Dynamic add_column() on Shuffled Schemas ===\n  \
         elapsed    = {:.3} s\n  \
         throughput = {:.0} rows/sec\n  \
         flushes    = {}",
        elapsed.as_secs_f64(),
        (expected_rows as f64) / elapsed.as_secs_f64(),
        flushes_add_col,
    );

    // Compare against zero-copy Rust column projection by name (`RecordBatch::project`)
    // into canonical table order + plain `PositionalAppender` (avoids per-schema-switch
    // Appender internal flushes AND per-batch SQL re-binding).
    let canonical_payload_cols = ["event_id", "ts_us", "val", "tag"];
    let db_path_proj = dir.path().join("appender_rust_proj.duckdb");
    let mut conn_proj = Connection::open(&db_path_proj).expect("open proj");
    conn_proj.execute_batch(EVENTS_TABLE_DDL).expect("ddl proj");

    let start_proj = Instant::now();
    let mut chunk_start = 0usize;
    let mut flushes_proj = 0usize;
    while chunk_start < shuffled_batches.len() {
        let mut rows = 0usize;
        let mut chunk_end = chunk_start;
        while chunk_end < shuffled_batches.len() && rows < 122_880 {
            rows += shuffled_batches[chunk_end].batch.num_rows();
            chunk_end += 1;
        }
        let tx = conn_proj.transaction().expect("tx proj");
        {
            let mut app = tx.appender("events").expect("appender proj");
            for env in &shuffled_batches[chunk_start..chunk_end] {
                let schema = env.batch.schema();
                let indices: Vec<usize> = canonical_payload_cols
                    .iter()
                    .map(|name| schema.index_of(name).expect("column exists"))
                    .collect();
                let aligned = EnvelopeBatch {
                    producer_id: env.producer_id.clone(),
                    ingested_at_us: env.ingested_at_us,
                    batch: env.batch.project(&indices).expect("zero-copy project"),
                };
                let full = attach_envelope_columns(&aligned).expect("attach envelope");
                app.append_record_batch(full).expect("append_record_batch");
            }
            app.flush().expect("flush proj");
        }
        tx.commit().expect("commit proj");
        flushes_proj += 1;
        chunk_start = chunk_end;
    }
    drop(conn_proj);
    let elapsed_proj = start_proj.elapsed();

    verify_all_benchmark_rows(
        &db_path_proj,
        "diagnostic: zero-copy RecordBatch::project() + PositionalAppender",
        expected_rows,
        ROWS_PER_BATCH as i64,
    );

    println!(
        "=== Diagnostic: Zero-Copy Rust RecordBatch::project() + PositionalAppender on Shuffled Schemas ===\n  \
         elapsed    = {:.3} s\n  \
         throughput = {:.0} rows/sec\n  \
         flushes    = {}",
        elapsed_proj.as_secs_f64(),
        (expected_rows as f64) / elapsed_proj.as_secs_f64(),
        flushes_proj,
    );
}

#[test]
fn test_coalescing_time_window_on_slow_trickle() {
    let _guard = acquire_test_lock();

    // Verify that with a huge `max_rows` (never reached), a slow trickle closes windows
    // strictly on `max_wait` while still coalescing multiple batches per window.
    const NUM_BATCHES: usize = 8;
    const ROWS_PER_BATCH: usize = 100;

    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("slow_trickle.duckdb");
    let dead_letter_dir = dir.path().join("dead_letters");
    let config = WriterConfig {
        db_path: db_path.clone(),
        table_name: "events".to_string(),
        ddl: EVENTS_TABLE_DDL.to_string(),
        backend: WriterBackend::PositionalAppender,
        coalesce: CoalesceConfig {
            max_rows: 10_000_000,
            max_wait: Duration::from_millis(60),
        },
        dead_letter_dir,
        checkpoint_policy: None,
        checkpoint_threshold: None,
        fsync_mode: None,
    };

    let (tx, rx) = bounded::<EnvelopeBatch>(32);
    let writer_handle = spawn_writer(config, rx);

    for i in 0..NUM_BATCHES {
        if i > 0 {
            thread::sleep(Duration::from_millis(40));
        }
        tx.send(make_event_batch(
            i,
            (i * ROWS_PER_BATCH) as i64,
            ROWS_PER_BATCH,
            ColumnOrder::Canonical,
            None,
            None,
        ))
        .expect("send trickle batch");
    }
    drop(tx);

    let stats = writer_handle
        .join()
        .expect("join writer")
        .expect("writer succeeded");

    println!(
        "\n=== Coalescing Time Window on Slow Trickle ===\n  \
         batches={} rows={} flushes={} max_rows=10000000 max_wait=60ms",
        stats.batches_committed, stats.rows_committed, stats.flushes,
    );

    assert_eq!(stats.batches_committed, NUM_BATCHES);
    assert_eq!(stats.rows_committed, NUM_BATCHES * ROWS_PER_BATCH);
    assert!(
        stats.flushes >= 3 && stats.flushes < NUM_BATCHES,
        "expected time-triggered coalescing to produce between 3 and {} flushes, got {}",
        NUM_BATCHES - 1,
        stats.flushes
    );
    verify_all_benchmark_rows(
        &db_path,
        "slow trickle time window",
        (NUM_BATCHES * ROWS_PER_BATCH) as i64,
        ROWS_PER_BATCH as i64,
    );
}

#[test]
fn test_dead_letter_multiple_poisoned_batches_in_one_window() {
    let _guard = acquire_test_lock();

    // Verify 3 poisoned batches (mixing CHECK and NOT NULL violations) inside a single
    // coalesced window produce 3 distinct `.arrow` files each decoding back to its exact
    // poisoned batch, while all 17 valid sibling batches commit exactly once.
    const TOTAL_BATCHES: usize = 20;
    const ROWS_PER_BATCH: usize = 1_000;
    const POISON_INDICES: [usize; 3] = [3, 10, 17];

    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("multi_poison.duckdb");
    let dead_letter_dir = dir.path().join("dead_letters");
    let config = WriterConfig {
        db_path: db_path.clone(),
        table_name: "events".to_string(),
        ddl: CONSTRAINED_EVENTS_TABLE_DDL.to_string(),
        backend: WriterBackend::PositionalAppender,
        coalesce: CoalesceConfig::default(),
        dead_letter_dir,
        checkpoint_policy: None,
        checkpoint_threshold: None,
        fsync_mode: None,
    };

    let mut all_batches = Vec::with_capacity(TOTAL_BATCHES);
    let mut expected_poisoned = Vec::new();
    for i in 0..TOTAL_BATCHES {
        let (poison_check, poison_null) = match i {
            3 => (Some(100), None),
            10 => (None, Some(500)),
            17 => (Some(999), None),
            _ => (None, None),
        };
        let env = make_event_batch(
            i,
            (i * ROWS_PER_BATCH) as i64,
            ROWS_PER_BATCH,
            ColumnOrder::Canonical,
            poison_check,
            poison_null,
        );
        if POISON_INDICES.contains(&i) {
            expected_poisoned.push(env.batch.clone());
        }
        all_batches.push(env);
    }

    let (tx, rx) = bounded::<EnvelopeBatch>(64);
    let writer_handle = spawn_writer(config, rx);
    for batch in all_batches {
        tx.send(batch).expect("send batch");
    }
    drop(tx);

    let stats = writer_handle
        .join()
        .expect("join writer")
        .expect("writer succeeded");

    println!(
        "\n=== Dead-Letter Isolation (3 poisoned batches in 1 window) ===\n  \
         flushes={} fallback_replays={} coalesced_failure_stages={:?} batches_committed={} rows_committed={} dead_letters={}",
        stats.flushes,
        stats.fallback_replays,
        stats.coalesced_failure_stages,
        stats.batches_committed,
        stats.rows_committed,
        stats.dead_letters.len(),
    );

    assert_eq!(stats.flushes, 1);
    assert_eq!(stats.fallback_replays, 1);
    assert_eq!(stats.coalesced_failure_stages, vec![FailureStage::Flush]);
    assert_eq!(
        stats.batches_committed,
        TOTAL_BATCHES - POISON_INDICES.len()
    );
    assert_eq!(
        stats.rows_committed,
        (TOTAL_BATCHES - POISON_INDICES.len()) * ROWS_PER_BATCH
    );
    assert_eq!(stats.dead_letters.len(), 3);

    let mut seen_paths = std::collections::HashSet::new();
    for (idx, (dl, expected_batch)) in stats
        .dead_letters
        .iter()
        .zip(expected_poisoned.iter())
        .enumerate()
    {
        assert!(
            seen_paths.insert(dl.path.clone()),
            "duplicate dead-letter path {}",
            dl.path.display()
        );
        assert!(dl.path.exists(), "missing dead-letter file #{idx}");
        assert_eq!(dl.failure_stage, FailureStage::Flush);
        let decoded = read_dead_letter_batches(&dl.path).expect("decode dead-letter file");
        assert_eq!(
            decoded,
            vec![expected_batch.clone()],
            "dead-letter file #{idx} did not decode to exact poisoned batch"
        );
    }

    let verify_conn = Connection::open(&db_path).expect("reopen duckdb");
    let (total_rows, distinct_ids, sum_ids): (i64, i64, i64) = verify_conn
        .query_row(
            "SELECT COUNT(*), COUNT(DISTINCT event_id), CAST(SUM(event_id) AS BIGINT) FROM events",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .expect("aggregate verify");

    let total_all_rows = (TOTAL_BATCHES * ROWS_PER_BATCH) as i64;
    let expected_sum_all = (total_all_rows - 1) * total_all_rows / 2;
    let expected_sum_poison: i64 = POISON_INDICES
        .iter()
        .map(|&idx| {
            let start = (idx * ROWS_PER_BATCH) as i64;
            let end = start + ROWS_PER_BATCH as i64;
            (start + end - 1) * (ROWS_PER_BATCH as i64) / 2
        })
        .sum();
    let expected_valid_rows = ((TOTAL_BATCHES - POISON_INDICES.len()) * ROWS_PER_BATCH) as i64;

    assert_eq!(total_rows, expected_valid_rows);
    assert_eq!(distinct_ids, expected_valid_rows);
    assert_eq!(sum_ids, expected_sum_all - expected_sum_poison);

    for poison_idx in POISON_INDICES {
        let start = (poison_idx * ROWS_PER_BATCH) as i64;
        let end = start + ROWS_PER_BATCH as i64;
        let leaked: i64 = verify_conn
            .query_row(
                "SELECT COUNT(*) FROM events WHERE event_id >= ? AND event_id < ?",
                [start, end],
                |r| r.get(0),
            )
            .expect("poison leak check");
        assert_eq!(
            leaked, 0,
            "rows from poisoned batch {poison_idx} leaked into DuckDB"
        );
    }
}
