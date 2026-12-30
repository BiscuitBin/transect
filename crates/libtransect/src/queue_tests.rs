use super::*;
use crate::{
    HostLog, Producer, TableDefinition, TableDiagnostics, counts::RunCounts, support::in_time,
    sync::now_micros,
};
use std::{collections::BTreeSet, thread};
use tokio::time::timeout;
use uuid::Uuid;

fn table() -> Arc<TableCounts> {
    let producer = Producer::new("s").resolve(Uuid::nil()).unwrap();
    let definition = TableDefinition::time_series("ops", "events", vec![]);
    Arc::new(TableCounts::new(
        Arc::new(definition),
        Arc::new(RunCounts::new(producer, Some(HostLog::new()))),
    ))
}

fn row(size: usize) -> Prepared {
    Prepared {
        attribution: Attribution::Untenanted,
        tenant: vec![],
        values: vec![],
        size,
        tenant_dropped: false,
    }
}

fn refused(counts: &TableDiagnostics) -> u64 {
    counts.failed(FailureKind::QueueFull)
}

#[tokio::test]
async fn a_full_queue_refuses_the_new_row_until_one_is_taken() {
    let (sender, mut receiver) = queue(2, 1000);
    let table = table();
    let offers = [(); 3].map(|()| sender.offer(&table, row(1)));
    assert_eq!(
        offers,
        [
            WriteOutcome::Accepted,
            WriteOutcome::Accepted,
            WriteOutcome::RejectedQueueFull
        ]
    );
    let mut batch = Vec::new();
    assert_eq!(receiver.take(&mut batch, 1).await, 1);
    assert_eq!(sender.offer(&table, row(1)), WriteOutcome::Accepted);
    assert_eq!(receiver.take(&mut batch, 10).await, 2);
    // The refused row took no position.
    let positions: Vec<_> = batch.iter().map(|row| row.position).collect();
    assert_eq!(positions, [1, 2, 3]);
    let counts = table.snapshot();
    assert_eq!((counts.accepted, refused(&counts)), (3, 1));
    assert_eq!((counts.queued_now, sender.bytes()), (0, 0));
}

#[tokio::test]
async fn a_row_past_the_byte_limit_is_refused_until_bytes_are_given_back() {
    let (sender, mut receiver) = queue(100, 10);
    let table = table();
    assert_eq!(sender.offer(&table, row(6)), WriteOutcome::Accepted);
    assert_eq!(
        sender.offer(&table, row(5)),
        WriteOutcome::RejectedQueueFull
    );
    assert_eq!(sender.offer(&table, row(4)), WriteOutcome::Accepted);
    assert_eq!(
        sender.offer(&table, row(1)),
        WriteOutcome::RejectedQueueFull
    );
    assert_eq!(sender.offer(&table, row(0)), WriteOutcome::Accepted);
    assert_eq!((sender.bytes(), sender.byte_limit()), (10, 10));
    let mut batch = Vec::new();
    assert_eq!(receiver.take(&mut batch, 1).await, 1);
    assert_eq!(sender.bytes(), 4);
    assert_eq!(sender.offer(&table, row(6)), WriteOutcome::Accepted);
    receiver.take(&mut batch, 10).await;
    assert_eq!(batch.last().unwrap().position, 4);
    assert_eq!(refused(&table.snapshot()), 2);
    // A refusal for bytes gave the row's place back too.
    assert_eq!((sender.capacity(), sender.rows.capacity()), (100, 100));
}

#[tokio::test]
async fn a_closed_queue_gives_up_what_it_holds_and_takes_no_more() {
    let (sender, mut receiver) = queue(10, 10);
    let table = table();
    sender.offer(&table, row(1));
    receiver.close();
    assert!(sender.rows.is_closed() && !sender.is_abandoned());
    assert!(!receiver.is_empty());
    let mut batch = Vec::new();
    assert_eq!(receiver.take(&mut batch, 10).await, 1);
    assert!(receiver.is_empty());
    assert_eq!(receiver.take(&mut batch, 10).await, 0);

    // The run is in force, so the task that takes the rows has died.
    let offer = || sender.offer(&table, row(1));
    assert_eq!(offer(), WriteOutcome::DiscardedWriterStopped);
    table.run.close();
    assert_eq!(offer(), WriteOutcome::DiscardedClosing);
    let counts = table.snapshot();
    assert_eq!(counts.failed(FailureKind::WriterStopped), 1);
    assert_eq!((counts.accepted, table.run.positions().last), (1, 1));
}

#[tokio::test]
async fn a_row_that_stops_waiting_for_a_place_takes_up_no_room() {
    let (sender, mut receiver) = queue(1, 10);
    let table = table();
    sender.offer(&table, row(1));
    let other = || Row {
        table: Arc::clone(&table),
        position: 2,
        observed_micros: 1,
        attribution: Attribution::Untenanted,
        tenant: vec![],
        values: vec![],
        size: 4,
    };
    let sending = sender.send(other());
    assert!(timeout(Duration::from_millis(5), sending).await.is_err());
    assert_eq!((sender.bytes(), table.snapshot().queued_now), (1, 1));
    // The next one gets the place once it is free.
    let mut batch = Vec::new();
    let both = async { tokio::join!(sender.send(other()), receiver.take(&mut batch, 1)) };
    timeout(Duration::from_secs(10), both).await.unwrap();
    assert_eq!((sender.bytes(), table.snapshot().queued_now), (4, 1));
}

#[test]
fn positions_have_no_gaps_whatever_is_refused_between_them() {
    const THREADS: u64 = 4;
    const OFFERS: u64 = 5_000;
    let (sender, mut receiver) = queue(64, 200);
    let table = table();
    let offering: Vec<_> = (0..THREADS)
        .map(|_| {
            let (sender, table) = (sender.clone(), Arc::clone(&table));
            thread::spawn(move || {
                let offers = (0..OFFERS)
                    .map(|n| sender.offer(&table, row(if n.is_multiple_of(7) { 9 } else { 0 })));
                offers
                    .filter(|outcome| *outcome == WriteOutcome::Accepted)
                    .count()
            })
        })
        .collect();
    drop(sender);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let mut taken = Vec::new();
    // It ends when the last thread has let go of the queue.
    while runtime.block_on(receiver.take(&mut taken, 16)) > 0 {}
    let accepted: usize = offering
        .into_iter()
        .map(|thread| thread.join().unwrap())
        .sum();

    let positions: BTreeSet<_> = taken.iter().map(|row| row.position).collect();
    let last = u64::try_from(accepted).unwrap();
    assert_eq!((taken.len(), positions.len()), (accepted, accepted));
    assert_eq!(
        (positions.first(), positions.last()),
        (Some(&1), Some(&last))
    );
    let counts = table.snapshot();
    assert!(refused(&counts) > 0, "nothing was refused");
    assert_eq!((counts.accepted, counts.queued_now), (last, 0));
    assert_eq!(counts.accepted + refused(&counts), THREADS * OFFERS);
    assert_eq!(table.run.positions().last, last);
}

#[test]
fn the_rows_of_one_thread_are_never_observed_out_of_order() {
    const THREADS: usize = 4;
    let (sender, mut receiver) = queue(4000, 100_000);
    let table = table();
    let before = now_micros();
    thread::scope(|scope| {
        for thread in 0..THREADS {
            let (sender, table) = (&sender, &table);
            // The size of a row says which thread offered it.
            scope.spawn(move || {
                let offers = std::iter::repeat_with(|| sender.offer(table, row(thread)));
                offers.take(1000).count()
            });
        }
    });
    let mut batch = Vec::new();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    assert_eq!(runtime.block_on(receiver.take(&mut batch, 4000)), 4000);
    assert!(batch.iter().all(|row| row.observed_micros >= before));
    for thread in 0..THREADS {
        let rows: Vec<_> = batch.iter().filter(|row| row.size == thread).collect();
        assert_eq!(rows.len(), 1000);
        assert!(rows.is_sorted_by_key(|row| row.position));
        assert!(rows.is_sorted_by_key(|row| row.observed_micros));
    }
}

#[test]
fn rows_left_when_their_taker_dies_are_failed_stores_at_once() {
    // A thread may be in the middle of an offer, which only sometimes happens.
    for _ in 0..100 {
        let (sender, receiver) = queue(10_000, 100_000);
        let table = table();
        let accepted: u64 = thread::scope(|scope| {
            let offer = || {
                let offers = std::iter::repeat_with(|| sender.offer(&table, row(1)));
                let taken = offers.take_while(|outcome| *outcome == WriteOutcome::Accepted);
                u64::try_from(taken.count()).unwrap()
            };
            let offering = [(); 3].map(|()| scope.spawn(offer));
            while table.snapshot().queued_now < 10 {
                thread::yield_now();
            }
            drop(receiver);
            offering.map(|thread| thread.join().unwrap()).iter().sum()
        });
        assert!(sender.is_abandoned());
        let counts = table.snapshot();
        let lost = counts.failed(FailureKind::StoreFailed);
        // A thread kept off the processor for longer than the drop waits sends its row
        // afterwards: that row stays queued until the end of the run, and is never lost
        // from the counts.
        assert_eq!(counts.accepted, accepted);
        assert_eq!(lost + counts.queued_now, accepted);
        if counts.queued_now == 0 {
            assert_eq!(table.run.positions().stored, accepted);
        }
        assert_eq!(u64::try_from(sender.bytes()).unwrap(), counts.queued_now);
    }
}

#[test]
fn rows_left_by_the_end_of_a_run_are_not_failed_stores() {
    let (sender, receiver) = queue(10, 10);
    let table = table();
    sender.offer(&table, row(1));
    table.run.close();
    drop(receiver);
    let counts = table.snapshot();
    assert_eq!(counts.failed(FailureKind::StoreFailed), 0);
    assert_eq!((counts.queued_now, sender.bytes()), (0, 0));
}

#[test]
fn a_place_that_is_never_used_does_not_hold_up_the_drop() {
    let (sender, receiver) = queue(10, 10);
    let table = table();
    sender.offer(&table, row(1));
    let _place = sender.rows.try_reserve().unwrap();
    in_time(move || drop(receiver));
    let lost = table.snapshot().failed(FailureKind::StoreFailed);
    assert_eq!((lost, sender.bytes()), (1, 0));
}
