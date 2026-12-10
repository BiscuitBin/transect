use crate::{Config, WriteOutcome, store::StoredRow};
use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Shutdown {
    started: Instant,
    limit: Duration,
}

impl Shutdown {
    pub(crate) fn new(limit: Duration) -> Self {
        Self {
            started: Instant::now(),
            limit,
        }
    }
    pub(crate) fn remaining(self) -> Duration {
        self.limit.saturating_sub(self.started.elapsed())
    }
    pub(crate) fn deadline(self) -> Option<Instant> {
        self.started.checked_add(self.limit)
    }
}

#[derive(Default)]
struct Waiting {
    rows: VecDeque<(StoredRow, usize)>,
    position: i64,
    shutdown: Option<Shutdown>,
    stopped: bool,
}

pub(crate) struct Queue {
    state: Mutex<Waiting>,
    ready: Condvar,
    capacity: usize,
    batch_bytes: usize,
}

impl Queue {
    pub(crate) fn new(config: &Config) -> Self {
        Self {
            state: Mutex::default(),
            ready: Condvar::new(),
            capacity: config.queue_capacity,
            batch_bytes: config.file_max_size.min(8 * 1024 * 1024),
        }
    }

    pub(crate) fn closing(&self) -> bool {
        lock(&self.state).shutdown.is_some()
    }

    pub(crate) fn offer(&self, mut row: StoredRow, size: usize) -> WriteOutcome {
        let mut s = lock(&self.state);
        if s.shutdown.is_some() {
            return WriteOutcome::DiscardedClosing;
        }
        if s.stopped {
            return WriteOutcome::DiscardedWriterStopped;
        }
        if s.rows.len() >= self.capacity {
            return WriteOutcome::RejectedQueueFull;
        }
        let Some(position) = s.position.checked_add(1) else {
            return WriteOutcome::DiscardedWriterStopped;
        };
        s.position = position;
        row.position = position;
        s.rows.push_back((row, size));
        self.ready.notify_one();
        WriteOutcome::Accepted
    }

    pub(crate) fn close(&self, shutdown: Shutdown) {
        lock(&self.state).shutdown = Some(shutdown);
        self.ready.notify_all();
    }

    pub(crate) fn shutdown(&self) -> Option<Shutdown> {
        lock(&self.state).shutdown
    }

    pub(crate) fn stop(&self) {
        let mut s = lock(&self.state);
        s.stopped = true;
        let remaining = std::mem::take(&mut s.rows);
        drop(s);
        drop(remaining);
    }

    pub(crate) fn batch(&self) -> Vec<StoredRow> {
        let s = lock(&self.state);
        let mut s = self
            .ready
            .wait_while(s, |s| s.rows.is_empty() && s.shutdown.is_none())
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if s.shutdown.is_some_and(|d| d.remaining().is_zero()) {
            return Vec::new();
        }
        let mut bytes = 0usize;
        let mut batch = Vec::new();
        // Bound the queue-lock interval even for tables with zero value bytes.
        while batch.len() < 1024
            && let Some((_, size)) = s.rows.front()
        {
            let next = bytes.saturating_add(*size);
            if !batch.is_empty() && next > self.batch_bytes {
                break;
            }
            if let Some((row, _)) = s.rows.pop_front() {
                batch.push(row);
            }
            bytes = next;
        }
        batch
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;
    use crate::TableDefinition;
    use std::sync::Arc;
    fn row() -> StoredRow {
        StoredRow {
            table: Arc::new(TableDefinition::time_series("jobs", "beats", vec![])),
            position: 0,
            observed_time: 0,
            tenant: None,
            values: vec![],
        }
    }
    #[test]
    fn take_batch_charges_bytes_and_leaves_later_positions_queued() {
        let config = Config {
            queue_capacity: 3,
            file_max_size: 4,
            ..Config::default()
        };
        let q = Queue::new(&config);
        for size in [10, 2, 2] {
            assert_eq!(q.offer(row(), size), WriteOutcome::Accepted);
        }
        assert_eq!(q.offer(row(), 0), WriteOutcome::RejectedQueueFull);
        assert_eq!(
            q.batch().iter().map(|r| r.position).collect::<Vec<_>>(),
            [1]
        );
        q.close(Shutdown::new(Duration::from_secs(1)));
        assert_eq!(q.offer(row(), 0), WriteOutcome::DiscardedClosing);
        assert_eq!(
            q.batch().iter().map(|r| r.position).collect::<Vec<_>>(),
            [2, 3]
        );
        assert!(q.batch().is_empty());
    }
    #[test]
    fn expired_shutdown_and_stopped_writer_take_no_more_rows() {
        let q = Queue::new(&Config::default());
        q.offer(row(), 0);
        q.stop();
        assert_eq!(q.offer(row(), 0), WriteOutcome::DiscardedWriterStopped);
        q.close(Shutdown::new(Duration::ZERO));
        assert!(q.batch().is_empty());
    }
}
