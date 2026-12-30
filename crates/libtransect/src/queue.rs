//! The one queue: every host thread puts rows on it without waiting, and one task
//! takes them off.

use crate::{
    Attribution, FailureKind, Value, WriteOutcome,
    counts::{Phase, TableCounts, WriterState},
    row::Prepared,
};
use std::{
    sync::{
        Arc,
        atomic::{
            AtomicBool, AtomicUsize,
            Ordering::{AcqRel, Relaxed},
        },
    },
    time::{Duration, Instant},
};
use tokio::sync::{
    Notify, mpsc,
    mpsc::error::{TryRecvError, TrySendError},
};

/// How long a queue whose receiving half goes waits for the places already taken.
const PLACE_WAIT: Duration = Duration::from_millis(100);

/// An accepted row, with all that storing or sending it needs.
#[derive(Debug)]
pub(crate) struct Row {
    /// Its table's definition and counters, and through them the run that produced it.
    pub(crate) table: Arc<TableCounts>,
    pub(crate) position: u64,
    pub(crate) observed_micros: i64,
    pub(crate) attribution: Attribution,
    /// One entry for each declared level, in order: all are set, or none is.
    pub(crate) tenant: Vec<Option<String>>,
    /// One entry for each declared column, in the definition's order.
    pub(crate) values: Vec<Option<Value>>,
    /// The bytes of the values and of the tenant.
    pub(crate) size: usize,
}

impl Row {
    /// Counts it as one that will not be stored: for its own run, or for the writer if that
    /// run has gone and nobody reads its counts any more.
    pub(crate) fn lose(&self, state: &WriterState) {
        if self.table.run.phase() == Phase::Ended {
            state.swept_rows_lost.fetch_add(1, Relaxed);
        } else {
            self.fail();
        }
    }

    /// The same when the task that had it is gone. While the run is in force that is a
    /// failure to store, and the end of a run counts what it leaves itself.
    pub(crate) fn abandon(&self) {
        if self.table.run.phase() == Phase::InForce {
            self.fail();
        }
    }

    fn fail(&self) {
        self.table.fail(FailureKind::StoreFailed, 1);
        self.table.run.settle(self.position);
    }
}

/// How many bytes of values the queue holds, and may hold.
#[derive(Debug)]
struct Budget {
    used: AtomicUsize,
    limit: usize,
    /// Whether the receiving half is gone. A queue that is only closed is still emptied.
    abandoned: AtomicBool,
    /// Told when a row has left the queue.
    given_back: Notify,
}

impl Budget {
    /// Takes room for a row, or nothing.
    fn take(&self, size: usize) -> bool {
        let fitting = |used: usize| used.checked_add(size).filter(|sum| *sum <= self.limit);
        self.used.try_update(AcqRel, Relaxed, fitting).is_ok()
    }

    /// Gives back what a row that left the queue took up in it.
    fn forget(&self, row: &Row) {
        row.table.leave_queue(row.observed_micros);
        self.used.fetch_sub(row.size, AcqRel);
        self.given_back.notify_waiters();
    }
}

pub(crate) fn queue(capacity: usize, byte_limit: usize) -> (QueueSender, QueueReceiver) {
    let (sender, receiver) = mpsc::channel(capacity);
    let budget = Arc::new(Budget {
        used: AtomicUsize::new(0),
        limit: byte_limit,
        abandoned: AtomicBool::new(false),
        given_back: Notify::new(),
    });
    let sender = QueueSender {
        rows: sender,
        budget: Arc::clone(&budget),
    };
    let receiver = QueueReceiver {
        rows: receiver,
        budget,
    };
    (sender, receiver)
}

/// Where host threads put rows.
#[derive(Clone, Debug)]
pub(crate) struct QueueSender {
    rows: mpsc::Sender<Row>,
    budget: Arc<Budget>,
}

impl QueueSender {
    /// Offers a row, never waits, and counts what became of it in its table.
    pub(crate) fn offer(&self, table: &Arc<TableCounts>, prepared: Prepared) -> WriteOutcome {
        let place = match self.rows.try_reserve() {
            Ok(place) => place,
            Err(TrySendError::Full(())) => return refuse_for_room(table),
            Err(TrySendError::Closed(())) => return discard(table),
        };
        // Without room for its bytes the row gives its place back, by dropping it.
        if !self.budget.take(prepared.size) {
            return refuse_for_room(table);
        }
        // From here nothing can refuse the row, so its position is never wasted. It is
        // counted before the consumer can see it.
        let (position, observed_micros) = table.run.stamp();
        table.accept(prepared.attribution, prepared.tenant_dropped);
        table.enter_queue(observed_micros);
        place.send(Row {
            table: Arc::clone(table),
            position,
            observed_micros,
            attribution: prepared.attribution,
            tenant: prepared.tenant,
            values: prepared.values,
            size: prepared.size,
        });
        WriteOutcome::Accepted
    }

    /// Puts a row of another process on it, and waits until there is room for it and for its
    /// bytes. It takes up neither while it waits, so it is safe to drop. A closed queue drops
    /// the row, which the other process then counts.
    pub(crate) async fn send(&self, row: Row) {
        loop {
            let given_back = self.budget.given_back.notified();
            let Ok(place) = self.rows.reserve().await else {
                return;
            };
            if self.budget.take(row.size) {
                row.table.enter_queue(row.observed_micros);
                place.send(row);
                return;
            }
            drop(place);
            given_back.await;
        }
    }

    /// Whether the task that takes the rows is gone.
    pub(crate) fn is_abandoned(&self) -> bool {
        self.budget.abandoned.load(Relaxed)
    }

    /// The places that are taken: all of them when it refuses a row for want of one.
    pub(crate) fn rows(&self) -> usize {
        self.capacity().saturating_sub(self.rows.capacity())
    }

    pub(crate) fn capacity(&self) -> usize {
        self.rows.max_capacity()
    }

    pub(crate) fn bytes(&self) -> usize {
        self.budget.used.load(Relaxed)
    }

    pub(crate) fn byte_limit(&self) -> usize {
        self.budget.limit
    }
}

fn refuse_for_room(table: &TableCounts) -> WriteOutcome {
    table.fail(FailureKind::QueueFull, 1);
    WriteOutcome::RejectedQueueFull
}

/// The queue is closed: by the end of the run, which another thread began after this
/// write was checked, or because the task that stores the rows died.
fn discard(table: &TableCounts) -> WriteOutcome {
    match table.run.phase() {
        Phase::InForce => {
            table.fail(FailureKind::WriterStopped, 1);
            WriteOutcome::DiscardedWriterStopped
        }
        Phase::Closing | Phase::Ended => WriteOutcome::DiscardedClosing,
    }
}

/// Where the one task takes them. Dropping it stops the queue: every later write is
/// discarded, and what is still on it is lost.
///
/// Never hold a place on the queue across a wait: dropping this waits a little for those
/// places to be used, and a row that comes later is counted only at the end of the run.
#[derive(Debug)]
pub(crate) struct QueueReceiver {
    rows: mpsc::Receiver<Row>,
    budget: Arc<Budget>,
}

impl QueueReceiver {
    /// Waits for rows and adds at most `room` of them to a batch, giving their bytes
    /// back to the queue. It returns how many: 0 only if the queue is closed and
    /// empty, or if there is no room. Safe to cancel.
    pub(crate) async fn take(&mut self, batch: &mut Vec<Row>, room: usize) -> usize {
        let before = batch.len();
        let taken = self.rows.recv_many(batch, room).await;
        for row in batch.iter().skip(before) {
            self.budget.forget(row);
        }
        taken
    }

    /// Adds rows that are there already to a batch, until it holds this many rows, or until
    /// this many bytes of values were added. The last row may pass the bytes.
    pub(crate) fn fill(&mut self, batch: &mut Vec<Row>, rows: usize, bytes: usize) {
        let mut size: usize = 0;
        while batch.len() < rows
            && size < bytes
            && let Ok(row) = self.rows.try_recv()
        {
            self.budget.forget(&row);
            size = size.saturating_add(row.size);
            batch.push(row);
        }
    }

    /// Refuses every later write. The rows already on the queue can still be taken.
    pub(crate) fn close(&mut self) {
        self.rows.close();
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

impl Drop for QueueReceiver {
    fn drop(&mut self) {
        self.rows.close();
        self.budget.abandoned.store(true, Relaxed);
        let closed_at = Instant::now();
        loop {
            match self.rows.try_recv() {
                Ok(row) => {
                    self.budget.forget(&row);
                    row.abandon();
                }
                // A thread that has a place already is about to use it.
                Err(TryRecvError::Empty) if closed_at.elapsed() < PLACE_WAIT => {
                    std::thread::yield_now();
                }
                Err(_) => break,
            }
        }
    }
}

#[cfg(test)]
#[path = "queue_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
