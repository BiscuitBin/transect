use super::*;
use crate::{TableDefinition, logging::Silent};
use std::sync::Arc;

fn q(rows: usize, bytes: usize, batch_bytes: usize) -> Queue {
    let config = Config {
        queue_capacity: rows,
        queue_byte_limit: bytes,
        file_max_size: batch_bytes,
        ..Config::default()
    };
    Queue::new(&config, "run".into(), false, Arc::new(Silent))
}

fn row(name: &str) -> StoredRow {
    StoredRow {
        table: Arc::new(TableDefinition::time_series("jobs", name, vec![])),
        position: 0,
        observed_time: 0,
        tenant: None,
        values: vec![],
    }
}

fn add(queue: &Queue, name: &str, size: usize) {
    assert_eq!(queue.offer(row(name), size, false), WriteOutcome::Accepted);
}

fn positions(q: &Queue) -> Vec<i64> {
    q.batch().into_iter().map(|r| r.position).collect()
}

fn counts(queue: &Queue, name: &str) -> crate::diagnostics::TableCounters {
    queue.snapshot().tables[&("jobs".into(), name.into())].clone()
}

#[test]
fn log_thread_starts_after_the_queue_lock_is_released() {
    let queue = Arc::new(q(1, 1, 1));
    let probe = Arc::downgrade(&queue);
    let (started, observed) = std::sync::mpsc::channel();
    queue.logger.before_spawn(move || {
        let queue = probe.upgrade().unwrap();
        started.send(queue.state.try_lock().is_ok()).unwrap();
        Ok(())
    });
    add(&queue, "writers", 1);
    assert_eq!(
        queue.offer(row("writers"), 1, false),
        WriteOutcome::RejectedQueueFull
    );
    assert!(observed.try_recv().unwrap());
}

#[test]
fn end_does_not_report_a_timeout_when_the_log_thread_cannot_start() {
    let config = Config {
        shutdown_timeout: Duration::from_secs(1),
        ..Config::default()
    };
    let run = crate::Run::fake(&config, Arc::new(Silent));
    run.session
        .queue
        .logger
        .before_spawn(|| Err(std::io::ErrorKind::WouldBlock.into()));
    let table = TableDefinition::time_series("jobs", "writers", vec![]);
    run.session
        .queue
        .reject(&table, WriteOutcome::RejectedInvalid);
    let start = Instant::now();
    run.end().unwrap();
    assert!(start.elapsed() < Duration::from_millis(250));
}

#[test]
fn refuse_row_when_queue_full_checks_every_limit_before_any_eviction() {
    let queue = q(3, 12, 12);
    add(&queue, "writers", 2);
    add(&queue, "writers", 2);
    add(&queue, "large", 6);
    // The arriving table holds the most rows, the other table the most bytes.
    assert_eq!(
        queue.offer(row("writers"), 4, false),
        WriteOutcome::RejectedQueueFull
    );
    assert_eq!(counts(&queue, "writers").failures.rejected_queue_full, 1);
    assert_eq!(counts(&queue, "large").failures.lost_evicted, 0);
    assert_eq!(positions(&queue), [1, 2, 3]);
}

#[test]
fn refuse_row_when_queue_full_includes_ties_and_an_exact_byte_fill_fits() {
    let queue = q(4, 10, 20);
    add(&queue, "a", 5);
    add(&queue, "b", 5);
    assert_eq!(
        queue.offer(row("a"), 1, false),
        WriteOutcome::RejectedQueueFull
    );
    assert_eq!(queue.snapshot().last_position, 2);
    assert_eq!(positions(&queue), [1, 2]);
}

#[test]
fn accept_row_by_evicting_uses_bytes_before_rows_and_rechecks_the_fullest() {
    let queue = q(6, 16, 16);
    // The table holding most rows has fewer bytes than either of the others.
    for (name, size) in [
        ("many", 1),
        ("large", 2),
        ("many", 1),
        ("medium", 6),
        ("large", 5),
        ("many", 1),
    ] {
        add(&queue, name, size);
    }
    add(&queue, "incoming", 8);
    // Large lost its oldest two-byte row, then medium became the fullest.
    assert_eq!(positions(&queue), [1, 3, 5, 6, 7]);
    assert_eq!(counts(&queue, "large").failures.lost_evicted, 1);
    assert_eq!(counts(&queue, "medium").failures.lost_evicted, 1);
    assert_eq!(counts(&queue, "many").failures.lost_evicted, 0);
}

#[test]
fn evict_queued_row_uses_oldest_from_the_fullest_in_rows() {
    let queue = q(3, 128, 128);
    add(&queue, "many", 1);
    add(&queue, "large", 32);
    add(&queue, "many", 1);
    add(&queue, "large", 16);
    assert_eq!(queue.snapshot().stored_position, 1);
    assert_eq!(positions(&queue), [2, 3, 4]);
    let many = counts(&queue, "many");
    assert_eq!(
        (many.accepted, many.failures.lost_evicted, many.queued_now),
        (2, 1, 0)
    );
}

#[test]
fn take_batch_charges_bytes_and_leaves_later_positions_queued() {
    let queue = q(3, 20, 4);
    for size in [10, 2, 2] {
        add(&queue, "t", size);
    }
    assert_eq!(
        queue.offer(row("t"), 0, false),
        WriteOutcome::RejectedQueueFull
    );
    assert_eq!(positions(&queue), [1]);
    assert_eq!(queue.snapshot().stored_position, 0);
    queue.complete(true);
    assert_eq!(queue.snapshot().stored_position, 1);
    queue.close(Shutdown::new(Duration::from_secs(1)));
    assert_eq!(
        queue.offer(row("t"), 0, false),
        WriteOutcome::DiscardedClosing
    );
    assert_eq!(positions(&queue), [2, 3]);
    queue.complete(true);
    assert!(queue.batch().is_empty());
    assert_eq!(queue.snapshot().stored_position, 3);
}

#[test]
fn shutdown_limit_expires_discards_queued_rows_and_times_out_in_hand_rows() {
    for landed in [true, false] {
        let queue = q(8, 16, 1);
        add(&queue, "unsettled", 1);
        add(&queue, "unsettled", 1);
        assert_eq!(positions(&queue), [1]);
        queue.close(Shutdown::new(Duration::ZERO));
        queue.complete(landed); // A worker can wake before end() acquires the lock.
        assert!(queue.batch().is_empty());
        queue.finish();
        let snapshot = queue.snapshot();
        let c = counts(&queue, "unsettled");
        assert_eq!(
            (
                c.accepted,
                c.failures.lost_shutdown,
                c.failures.lost_store_failed,
                c.stored
            ),
            (2, 2, 0, 0)
        );
        assert_eq!(snapshot.stored_position, 2);
        queue.complete(!landed);
        queue.stop();
        assert_eq!(queue.snapshot(), snapshot);
    }
}

#[test]
fn data_writer_dies_unexpectedly_and_every_loss_is_counted_once() {
    let queue = q(8, 16, 1);
    add(&queue, "lost", 1);
    assert_eq!(positions(&queue), [1]);
    queue.complete(false);
    add(&queue, "lost", 1);
    assert_eq!(positions(&queue), [2]);
    add(&queue, "lost", 1);
    queue.stop();
    queue.stop();
    assert_eq!(
        queue.offer(row("lost"), 0, false),
        WriteOutcome::DiscardedWriterStopped
    );
    let c = counts(&queue, "lost");
    assert_eq!(
        (
            c.accepted,
            c.failures.lost_store_failed,
            c.failures.lost_shutdown,
            c.failures.discarded_writer_stopped
        ),
        (3, 3, 0, 1)
    );
    assert_eq!(queue.snapshot().stored_position, 3);
    queue.close(Shutdown::new(Duration::ZERO));
    assert!(queue.batch().is_empty());
}

#[test]
fn fail_batch_then_store_batch_and_recover() {
    use crate::diagnostics::WriterStatus;
    let queue = q(8, 16, 1);
    for (stored, expected) in [
        (false, WriterStatus::Failing),
        (true, WriterStatus::Running),
    ] {
        add(&queue, "jobs", 1);
        assert_eq!(positions(&queue).len(), 1);
        queue.complete(stored);
        assert_eq!(queue.snapshot().production.unwrap().writer_status, expected);
    }
    let c = counts(&queue, "jobs");
    assert_eq!(
        (
            c.accepted,
            c.stored,
            c.failures.lost_store_failed,
            c.queued_now
        ),
        (2, 1, 1, 0)
    );
    assert!(queue.snapshot().last_store_at.is_some());
}

#[test]
fn clock_never_moves_backwards_across_reads_and_equal_timestamps_mint_unique_ids() {
    use std::sync::atomic::AtomicI64;
    let last = AtomicI64::new(i64::MIN);
    let before_epoch = UNIX_EPOCH - Duration::from_micros(5);
    assert_eq!(read_clock(&last, before_epoch), -5);
    let stamp = UNIX_EPOCH + Duration::from_micros(1_750_000_000_123_456);
    let time = read_clock(&last, stamp);
    assert_eq!(time, 1_750_000_000_123_456);
    assert_eq!(read_clock(&last, UNIX_EPOCH), time);
    let a = uuid_at(time);
    let b = uuid_at(time);
    assert_ne!(a, b);
    assert_eq!(a.get_version_num(), 7);
    assert_eq!(
        a.get_timestamp().unwrap().to_unix(),
        (1_750_000_000, 123_000_000)
    );
}

#[test]
fn queued_positions_get_their_observed_time_at_acceptance() {
    let queue = q(3, 16, 16);
    let before = now_micros();
    add(&queue, "jobs", 1);
    let age = queue.snapshot().oldest_queued_age.unwrap();
    let row = queue.batch().pop().unwrap();
    assert!(row.observed_time >= before);
    assert!(age <= Duration::from_micros(now_micros().abs_diff(before)));
    assert_eq!(queue.snapshot().oldest_queued_age, None);
}

#[test]
fn refuse_row_when_queue_full_even_if_the_other_table_owns_more_rows() {
    let queue = q(3, 12, 12);
    add(&queue, "large", 6);
    add(&queue, "writers", 2);
    add(&queue, "writers", 2);
    assert_eq!(
        queue.offer(row("large"), 4, false),
        WriteOutcome::RejectedQueueFull
    );
    assert_eq!(positions(&queue), [1, 2, 3]);
}

#[test]
fn refuse_row_when_queue_full_in_rows_even_if_all_sizes_are_zero() {
    let queue = q(2, 8, 8);
    add(&queue, "a", 0);
    add(&queue, "b", 0);
    assert_eq!(
        queue.offer(row("a"), 0, false),
        WriteOutcome::RejectedQueueFull
    );
    assert_eq!(positions(&queue), [1, 2]);
}

#[test]
fn accept_row_by_evicting_never_reconsiders_the_writing_table() {
    let queue = q(10, 20, 20);
    add(&queue, "own", 8);
    add(&queue, "donor", 5);
    add(&queue, "donor", 5);
    add(&queue, "small", 2);
    // After the first eviction 'own' holds the most bytes. The initial
    // decision already admitted the incoming row, so both donor rows go.
    add(&queue, "own", 10);
    let snapshot = queue.snapshot();
    assert_eq!(snapshot.production.unwrap().queued_now, 3);
    assert_eq!(counts(&queue, "own").queued_now, 2);
    assert_eq!(counts(&queue, "donor").failures.lost_evicted, 2);
    assert_eq!(positions(&queue), [1, 4, 5]);
}

#[test]
fn counters_match_the_rows_across_concurrent_writers_and_every_loss_is_counted_once() {
    let queue = q(10, 30, 5);
    let outcomes = std::thread::scope(|scope| {
        let handles = ["one", "two", "three", "four"].map(|name| {
            let queue = &queue;
            scope.spawn(move || {
                let accepted = (0..6)
                    .cycle()
                    .take(40)
                    .filter(|&size| queue.offer(row(name), size, false) == WriteOutcome::Accepted)
                    .count() as u64;
                (name, accepted)
            })
        });
        handles.map(|h| h.join().unwrap())
    });
    queue.close(Shutdown::new(Duration::from_secs(2)));
    while !queue.batch().is_empty() {
        queue.complete(true);
    }
    queue.finish();
    let snapshot = queue.snapshot();
    for (name, accepted) in outcomes {
        let c = snapshot.table("jobs", name).unwrap();
        assert_eq!(c.accepted, accepted);
        assert_eq!(c.accepted + c.failures.rejected_queue_full, 40);
        assert_eq!(c.stored + c.failures.lost_evicted, c.accepted);
        assert_eq!(
            (
                c.queued_now,
                c.failures.lost_store_failed,
                c.failures.lost_shutdown
            ),
            (0, 0, 0)
        );
    }
    assert_eq!(snapshot.stored_position, snapshot.last_position);
}

#[test]
fn observed_time_clamps_extreme_wall_clock_readings_to_finite_duckdb_timestamps() {
    let last = AtomicI64::new(i64::MIN);
    let offset = Duration::from_micros(u64::MAX);
    let low = read_clock(&last, UNIX_EPOCH - offset);
    assert!(crate::Value::Timestamp(low).fits(crate::ColumnType::Timestamp));
    let high = read_clock(&last, UNIX_EPOCH + offset);
    assert_eq!(high, i64::MAX - 1);
    assert_eq!(read_clock(&last, UNIX_EPOCH - offset), high);
}
