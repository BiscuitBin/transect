use std::{
    sync::{
        Arc, Barrier,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use crossbeam_channel::bounded;
use duckdb::Connection;
use p5_duckdb_sink::{
    CheckpointPolicy, CoalesceConfig, EnvelopeBatch, WriterBackend, WriterConfig, WriterStats,
    attach_envelope_columns, percentile_duration, read_dead_letter_batches, spawn_writer,
    synth::{
        CONSTRAINED_EVENTS_TABLE_DDL, ColumnOrder, EVENTS_TABLE_DDL, make_event_batch,
        make_heavy_payload_batch,
    },
};
use tempfile::tempdir;

fn run_benchmark_mode(
    label: &str,
    backend: WriterBackend,
    coalesce: CoalesceConfig,
    batches: Vec<EnvelopeBatch>,
) -> (WriterStats, Duration) {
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

    // Verify all 500,000 rows query back accurately from the on-disk `.duckdb` file.
    let verify_conn = Connection::open(&db_path).expect("reopen duckdb for verification");
    let (count, min_id, max_id, sum_id, sum_val, distinct_producers, distinct_ingested): (
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
    ) = verify_conn
        .query_row(
            "SELECT
                COUNT(*),
                MIN(event_id),
                MAX(event_id),
                CAST(SUM(event_id) AS BIGINT),
                CAST(SUM(val) AS BIGINT),
                COUNT(DISTINCT producer_id),
                COUNT(DISTINCT ingested_at_us)
             FROM events",
            [],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .expect("aggregate verification query");

    let expected_rows: i64 = 500_000;
    let expected_sum_id: i64 = (expected_rows - 1) * expected_rows / 2;
    let expected_sum_val: i64 = (0..expected_rows).map(|id| (id * 31 + 7) % 10_000).sum();

    assert_eq!(count, expected_rows, "{label}: row count mismatch");
    assert_eq!(min_id, 0, "{label}: min event_id mismatch");
    assert_eq!(max_id, expected_rows - 1, "{label}: max event_id mismatch");
    assert_eq!(sum_id, expected_sum_id, "{label}: sum(event_id) mismatch");
    assert_eq!(sum_val, expected_sum_val, "{label}: sum(val) mismatch");
    assert_eq!(
        distinct_producers, 4,
        "{label}: distinct producer_id mismatch"
    );
    assert_eq!(
        distinct_ingested, 500,
        "{label}: distinct ingested_at_us mismatch"
    );

    // Spot-check rows across canonical and shuffled batches to verify no column transposition.
    for sample_id in [0_i64, 1_000, 2_000, 250_000, 499_999] {
        let batch_idx = (sample_id / 1_000) as usize;
        let expected_ts = 1_700_000_000_000_000_i64 + sample_id * 10;
        let expected_val = (sample_id * 31 + 7) % 10_000;
        let expected_tag = format!("sensor-{:03}", sample_id % 256);
        let expected_producer = format!("producer-{}", batch_idx % 4);
        let expected_ingested = 1_700_000_000_000_000_i64 + (batch_idx as i64) * 1_000;

        let (ts, val, tag, prod, ing): (i64, i64, String, String, i64) = verify_conn
            .query_row(
                "SELECT ts_us, val, tag, producer_id, ingested_at_us FROM events WHERE event_id = ?",
                [sample_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .expect("spot-check query");

        assert_eq!(ts, expected_ts, "{label}: ts_us mismatch at id={sample_id}");
        assert_eq!(val, expected_val, "{label}: val mismatch at id={sample_id}");
        assert_eq!(tag, expected_tag, "{label}: tag mismatch at id={sample_id}");
        assert_eq!(
            prod, expected_producer,
            "{label}: producer_id mismatch at id={sample_id}"
        );
        assert_eq!(
            ing, expected_ingested,
            "{label}: ingested_at_us mismatch at id={sample_id}"
        );
    }

    assert_eq!(
        stats.dead_letters.len(),
        0,
        "{label}: unexpected dead letters"
    );
    (stats, wall_elapsed)
}

#[test]
fn test_coalescing_and_backend_benchmark() {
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
    );

    let (_stats_appender, elapsed_appender) = run_benchmark_mode(
        "mode (b): coalesced PositionalAppender (122,880 rows / 250ms)",
        WriterBackend::PositionalAppender,
        CoalesceConfig::default(),
        canonical_batches,
    );

    let (_stats_arrow_sql, elapsed_arrow_sql) = run_benchmark_mode(
        "mode (c): coalesced ArrowSqlByName w/ shuffled columns + metadata (122,880 rows / 250ms)",
        WriterBackend::ArrowSqlByName,
        CoalesceConfig::default(),
        shuffled_batches.clone(),
    );

    // Supplemental baseline: uncoalesced ArrowSqlByName so we also measure pure coalescing
    // gain within Backend B itself.
    let (_stats_uncoalesced_sql, elapsed_uncoalesced_sql) = run_benchmark_mode(
        "supplemental: uncoalesced per-batch commit (ArrowSqlByName)",
        WriterBackend::ArrowSqlByName,
        CoalesceConfig::uncoalesced(),
        shuffled_batches,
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
fn test_checkpoint_pause_isolation() {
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
    };

    let (tx, rx) = bounded::<EnvelopeBatch>(CHANNEL_CAPACITY);
    let writer_handle = spawn_writer(config, rx);
    let producer_cp_done = Arc::clone(&cp_done);

    let producer_handle = thread::Builder::new()
        .name("paced-producer".to_string())
        .spawn(move || {
            let mut send_records: Vec<(Instant, Duration)> = Vec::with_capacity(MIN_BATCHES);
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
                let send_start = Instant::now();
                tx.send(batch).expect("enqueue batch");
                let send_dur = send_start.elapsed();
                send_records.push((send_start, send_dur));

                if producer_cp_done.load(Ordering::Acquire) >= 1 {
                    trailing_after_cp += 1;
                    if send_records.len() >= MIN_BATCHES && trailing_after_cp >= 25 {
                        break;
                    }
                }
            }
            drop(tx);
            send_records
        })
        .expect("spawn paced producer");

    let send_records = producer_handle.join().expect("join producer");
    let stats = writer_handle
        .join()
        .expect("join writer")
        .expect("writer succeeded");

    let send_durations: Vec<Duration> = send_records.iter().map(|(_, d)| *d).collect();
    let p50_send = percentile_duration(&send_durations, 0.50);
    let p99_send = percentile_duration(&send_durations, 0.99);
    let max_send = send_durations
        .iter()
        .copied()
        .max()
        .unwrap_or(Duration::ZERO);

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
    let max_duckdb_pause = max_flush.max(max_checkpoint);

    // Measure sends that occurred strictly inside the `FORCE CHECKPOINT;` wall-clock interval.
    let mut during_cp_durations = Vec::new();
    for (sent_at, dur) in &send_records {
        if stats
            .checkpoints
            .iter()
            .any(|w| *sent_at >= w.started_at && *sent_at <= w.finished_at)
        {
            during_cp_durations.push(*dur);
        }
    }
    let during_cp_p99 = percentile_duration(&during_cp_durations, 0.99);
    let during_cp_max = during_cp_durations
        .iter()
        .copied()
        .max()
        .unwrap_or(Duration::ZERO);

    println!(
        "\n=== Checkpoint Pause Isolation ===\n  \
         batches sent / committed            = {} / {}\n  \
         upstream send p50/p99/max           = {:.4} ms / {:.4} ms / {:.4} ms\n  \
         duckdb flushes / checkpoints        = {} / {}\n  \
         max flush duration                  = {:.2} ms\n  \
         max FORCE CHECKPOINT                = {:.2} ms\n  \
         sends during FORCE CHECKPOINT       = {} (p99 = {:.4} ms, max = {:.4} ms)",
        send_records.len(),
        stats.batches_committed,
        p50_send.as_secs_f64() * 1_000.0,
        p99_send.as_secs_f64() * 1_000.0,
        max_send.as_secs_f64() * 1_000.0,
        stats.flushes,
        stats.checkpoints.len(),
        max_flush.as_secs_f64() * 1_000.0,
        max_checkpoint.as_secs_f64() * 1_000.0,
        during_cp_durations.len(),
        during_cp_p99.as_secs_f64() * 1_000.0,
        during_cp_max.as_secs_f64() * 1_000.0,
    );

    assert_eq!(stats.batches_committed, send_records.len());
    assert_eq!(stats.rows_committed, send_records.len() * ROWS_PER_BATCH);
    assert!(
        !stats.checkpoints.is_empty(),
        "expected at least one explicit FORCE CHECKPOINT"
    );
    assert!(
        max_duckdb_pause > Duration::from_millis(20),
        "expected DuckDB flush/checkpoint pause > 20 ms, measured {:.2} ms",
        max_duckdb_pause.as_secs_f64() * 1_000.0
    );
    assert!(
        !during_cp_durations.is_empty(),
        "expected upstream sends to overlap concurrently with FORCE CHECKPOINT"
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

fn verify_dead_letter_scenario(
    label: &str,
    backend: WriterBackend,
    poison_check_row: Option<usize>,
    poison_null_row: Option<usize>,
    shuffle_columns: bool,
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
         flushes={} fallback_replays={} batches_committed={} rows_committed={} dead_letters={}",
        stats.flushes,
        stats.fallback_replays,
        stats.batches_committed,
        stats.rows_committed,
        stats.dead_letters.len(),
    );
    for dl in &stats.dead_letters {
        println!(
            "  dead_letter: path={} rows={} error={}",
            dl.path.display(),
            dl.num_rows,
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

    // Verify DuckDB contains all 50 valid batches and none of the poisoned batch's event_ids.
    let verify_conn = Connection::open(&db_path).expect("reopen duckdb");
    let total_rows: i64 = verify_conn
        .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
        .expect("count");
    assert_eq!(total_rows, 50_000, "{label}: DuckDB row count mismatch");

    let poison_start_id = (VALID_BEFORE * ROWS_PER_BATCH) as i64;
    let poison_end_id = poison_start_id + ROWS_PER_BATCH as i64;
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
    // Primary prompt test: PositionalAppender with explicit `appender.flush()` on CHECK (val >= 0).
    verify_dead_letter_scenario(
        "PositionalAppender + CHECK (val >= 0)",
        WriterBackend::PositionalAppender,
        Some(500),
        None,
        false,
    );
}

#[test]
fn test_dead_letter_not_null_and_arrow_sql_and_continuation() {
    // 1. PositionalAppender + NOT NULL constraint
    verify_dead_letter_scenario(
        "PositionalAppender + NOT NULL",
        WriterBackend::PositionalAppender,
        None,
        Some(500),
        false,
    );

    // 2. ArrowSqlByName + CHECK (val >= 0) with shuffled columns
    verify_dead_letter_scenario(
        "ArrowSqlByName + CHECK (val >= 0) + shuffled columns",
        WriterBackend::ArrowSqlByName,
        Some(500),
        None,
        true,
    );

    // 3. ArrowSqlByName + NOT NULL with shuffled columns
    verify_dead_letter_scenario(
        "ArrowSqlByName + NOT NULL + shuffled columns",
        WriterBackend::ArrowSqlByName,
        None,
        Some(500),
        true,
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
    };

    let (tx, rx) = bounded::<EnvelopeBatch>(64);
    let writer_handle = spawn_writer(config, rx);

    // Window 1: valid + poisoned + valid
    tx.send(make_event_batch(
        0,
        0,
        1_000,
        ColumnOrder::Canonical,
        None,
        None,
    ))
    .unwrap();
    tx.send(make_event_batch(
        1,
        1_000,
        1_000,
        ColumnOrder::Canonical,
        Some(10),
        None,
    ))
    .unwrap();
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
    assert_eq!(stats.batches_committed, 4);
    assert_eq!(stats.rows_committed, 4_000);
    assert_eq!(stats.dead_letters.len(), 1);

    let verify_conn = Connection::open(&db_path).unwrap();
    let count: i64 = verify_conn
        .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 4_000);
}

#[test]
fn test_appender_rollback_atomicity_past_internal_flush_and_drop_gotcha() {
    // 1. Verify that even when a coalesced Appender transaction exceeds DuckDB's internal
    //    204,800-row appender auto-flush boundary before hitting a poisoned batch, rolling
    //    back `conn.transaction()` reverts the internally-flushed rows cleanly (zero duplicates
    //    after per-batch replay!).
    const VALID_BEFORE: usize = 210; // 210,000 rows > 204,800 internal flush threshold
    const VALID_AFTER: usize = 5;
    const ROWS_PER_BATCH: usize = 1_000;
    const TOTAL: usize = VALID_BEFORE + 1 + VALID_AFTER;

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
    };

    let (tx, rx) = bounded::<EnvelopeBatch>(256);
    let writer_handle = spawn_writer(config, rx);
    for i in 0..TOTAL {
        let poison = if i == VALID_BEFORE { Some(500) } else { None };
        tx.send(make_event_batch(
            i,
            (i * ROWS_PER_BATCH) as i64,
            ROWS_PER_BATCH,
            ColumnOrder::Canonical,
            poison,
            None,
        ))
        .unwrap();
    }
    drop(tx);

    let stats = writer_handle.join().unwrap().unwrap();
    let verify_conn = Connection::open(&db_path).unwrap();
    let count: i64 = verify_conn
        .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
        .unwrap();
    let distinct_ids: i64 = verify_conn
        .query_row("SELECT COUNT(DISTINCT event_id) FROM events", [], |r| {
            r.get(0)
        })
        .unwrap();

    println!(
        "\n=== Internal Flush Boundary Rollback Atomicity (>204,800 rows) ===\n  \
         flushes={} fallback_replays={} committed_rows={} db_count={} distinct_ids={} dead_letters={}",
        stats.flushes,
        stats.fallback_replays,
        stats.rows_committed,
        count,
        distinct_ids,
        stats.dead_letters.len()
    );

    assert_eq!(stats.flushes, 1);
    assert_eq!(stats.fallback_replays, 1);
    assert_eq!(stats.dead_letters.len(), 1);
    assert_eq!(
        count,
        ((VALID_BEFORE + VALID_AFTER) * ROWS_PER_BATCH) as i64
    );
    assert_eq!(
        distinct_ids, count,
        "rollback must not leave duplicate rows"
    );

    // 2. Demonstrate why explicit `appender.flush()` before `tx.commit()` is mandatory:
    //    dropping an `Appender` without calling `flush()` silently discards the constraint error!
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
    // The poisoned batch was silently dropped (0 rows) and `tx.commit()` returned Ok(()) or Err
    // — record exact observed behavior and assert zero poisoned rows entered the table.
    assert_eq!(rows_after_silent_drop, 0);
}

#[test]
fn test_appender_with_columns_shuffled_diagnostic() {
    // Diagnostic experiment for FINDINGS.md: test whether DuckDB 2.x's
    // `Connection::appender_with_columns` works with `append_record_batch` on shuffled schemas
    // and benchmark its speed vs `ArrowSqlByName` on 500 x 1,000 shuffled batches.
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
        chunk_start = chunk_end;
    }
    drop(conn);
    let elapsed = start.elapsed();

    let verify_conn = Connection::open(&db_path).expect("reopen");
    let (count, sum_id, sum_val): (i64, i64, i64) = verify_conn
        .query_row(
            "SELECT COUNT(*), CAST(SUM(event_id) AS BIGINT), CAST(SUM(val) AS BIGINT) FROM events",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .expect("verify");

    let expected_rows: i64 = 500_000;
    let expected_sum_id: i64 = (expected_rows - 1) * expected_rows / 2;
    let expected_sum_val: i64 = (0..expected_rows).map(|id| (id * 31 + 7) % 10_000).sum();
    assert_eq!(count, expected_rows);
    assert_eq!(sum_id, expected_sum_id);
    assert_eq!(sum_val, expected_sum_val);

    println!(
        "\n=== Diagnostic: Appender w/ Dynamic add_column() on Shuffled Schemas ===\n  \
         elapsed    = {:.3} s\n  \
         throughput = {:.0} rows/sec",
        elapsed.as_secs_f64(),
        (expected_rows as f64) / elapsed.as_secs_f64()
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
        chunk_start = chunk_end;
    }
    drop(conn_proj);
    let elapsed_proj = start_proj.elapsed();

    let verify_proj = Connection::open(&db_path_proj).expect("reopen proj");
    let (count_p, sum_id_p, sum_val_p): (i64, i64, i64) = verify_proj
        .query_row(
            "SELECT COUNT(*), CAST(SUM(event_id) AS BIGINT), CAST(SUM(val) AS BIGINT) FROM events",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .expect("verify proj");
    assert_eq!(count_p, expected_rows);
    assert_eq!(sum_id_p, expected_sum_id);
    assert_eq!(sum_val_p, expected_sum_val);

    println!(
        "=== Diagnostic: Zero-Copy Rust RecordBatch::project() + PositionalAppender on Shuffled Schemas ===\n  \
         elapsed    = {:.3} s\n  \
         throughput = {:.0} rows/sec",
        elapsed_proj.as_secs_f64(),
        (expected_rows as f64) / elapsed_proj.as_secs_f64()
    );
}
