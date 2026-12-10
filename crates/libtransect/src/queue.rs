use crate::{
    Config, LogRecord, LogSink, TableDefinition, TenantScope, WriteOutcome,
    diagnostics::{FailureKind, RunSnapshot, RunStats, WriterStatus},
    logging::LogDispatcher,
    store::StoredRow,
};
use std::collections::BTreeMap;
use std::sync::{
    Arc, Condvar, Mutex, MutexGuard,
    atomic::{AtomicI64, AtomicU64, Ordering},
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[path = "backlog.rs"]
mod backlog;
use backlog::{Backlog, Bounds, Entry, Name};

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) fn now_micros() -> i64 {
    static LAST: AtomicI64 = AtomicI64::new(i64::MIN);
    read_clock(&LAST, SystemTime::now())
}

fn read_clock(last: &AtomicI64, time: SystemTime) -> i64 {
    let micros = |d: Duration| {
        i64::try_from(d.as_micros())
            .unwrap_or(i64::MAX)
            .min(i64::MAX - 1)
    };
    let wall = match time.duration_since(UNIX_EPOCH) {
        Ok(d) => micros(d),
        Err(e) => -micros(e.duration()),
    };
    last.fetch_max(wall, Ordering::Relaxed).max(wall)
}

pub(crate) fn new_run_id() -> String {
    uuid_at(now_micros()).to_string()
}

fn uuid_at(time: i64) -> uuid::Uuid {
    let since_epoch = Duration::from_micros(u64::try_from(time).unwrap_or_default());
    let stamp = uuid::Timestamp::from_unix(
        uuid::NoContext,
        since_epoch.as_secs(),
        since_epoch.subsec_nanos(),
    );
    uuid::Uuid::new_v7(stamp)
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
}

// The writer owns the row bodies. The queue keeps enough information to
// settle a batch even when the database call hangs or unwinds.
#[derive(Default)]
struct InHand {
    first: Option<i64>,
    tables: BTreeMap<Name, (Arc<TableDefinition>, u64)>,
}
impl InHand {
    fn record(&mut self, batch: &[StoredRow]) {
        self.first = batch.first().map(|r| r.position);
        for row in batch {
            let entry = self
                .tables
                .entry(backlog::name(&row.table))
                .or_insert_with(|| (Arc::clone(&row.table), 0));
            entry.1 += 1;
        }
    }

    fn losses(&self) -> impl Iterator<Item = (&TableDefinition, u64)> {
        self.tables.values().map(|(t, n)| (t.as_ref(), *n))
    }
}

struct Waiting {
    backlog: Backlog,
    in_hand: InHand,
    stats: RunStats,
    shutdown: Option<Shutdown>,
    ended: bool,
    stopped: bool,
}

impl Waiting {
    fn elapsed(&self) -> bool {
        self.shutdown.is_some_and(|s| s.remaining().is_zero())
    }

    const fn writable(&self) -> bool {
        !self.ended && self.shutdown.is_none()
    }

    fn snapshot(&self) -> RunSnapshot {
        let mut view = self.stats.snapshot.clone();
        let oldest = self.backlog.first();
        let waiting = self.in_hand.first.or(oldest.map(|(pos, _)| pos));
        view.stored_position = waiting.map_or(view.last_position, |p| p - 1);
        view.oldest_queued_age =
            oldest.map(|(_, stamp)| Duration::from_micros(now_micros().abs_diff(stamp)));
        let Some(p) = &mut view.production else {
            return view;
        };
        for (name, depth) in self.backlog.depths() {
            p.queued_now += depth;
            if let Some(c) = view.tables.get_mut(name) {
                c.queued_now = depth;
            }
        }
        view
    }

    fn accept(&mut self, row: StoredRow, size: usize, dropped: bool, bounds: Bounds) -> Decision {
        if !self.writable() {
            return Decision::new(WriteOutcome::DiscardedClosing);
        }
        if self.stopped {
            return self.reject(&row.table, WriteOutcome::DiscardedWriterStopped);
        }
        if self.stats.snapshot.production.is_none() {
            return Decision::accepted(&mut self.stats, &row, dropped);
        }
        let Some(position) = self.stats.snapshot.last_position.checked_add(1) else {
            return self.reject(&row.table, WriteOutcome::DiscardedWriterStopped);
        };
        let Some(evicted) = self.backlog.make_room(&row.table, size, bounds) else {
            return self.reject(&row.table, WriteOutcome::RejectedQueueFull);
        };
        let mut decision = Decision::new(WriteOutcome::Accepted);
        decision.evict(&mut self.stats, evicted);
        decision.credit(&mut self.stats, &row, dropped);
        self.enqueue(row, size, position);
        decision
    }

    fn enqueue(&mut self, mut row: StoredRow, size: usize, position: i64) {
        row.position = position;
        row.observed_time = now_micros();
        self.stats.snapshot.last_position = position;
        self.backlog.insert(row, size);
    }

    fn reject(&mut self, table: &TableDefinition, outcome: WriteOutcome) -> Decision {
        if !self.writable() {
            return Decision::new(WriteOutcome::DiscardedClosing);
        }
        let mut result = Decision::new(outcome);
        let kind = match outcome {
            WriteOutcome::RejectedInvalid => FailureKind::Invalid,
            WriteOutcome::RejectedOversize => FailureKind::Oversize,
            WriteOutcome::RejectedQueueFull => FailureKind::QueueFull,
            WriteOutcome::DiscardedWriterStopped => FailureKind::WriterStopped,
            _ => return result,
        };
        result.logs.extend(self.stats.failure(table, kind, 1));
        result
    }

    const fn set_writer(&mut self, status: WriterStatus) {
        if let Some(p) = &mut self.stats.snapshot.production {
            p.writer_status = status;
        }
    }

    fn complete(&mut self, stored: bool) -> Vec<LogRecord> {
        if self.ended || self.elapsed() || self.in_hand.first.is_none() {
            return Vec::new();
        }
        let batch = std::mem::take(&mut self.in_hand);
        if stored {
            self.stats.snapshot.last_store_at = Some(now_micros());
            self.set_writer(WriterStatus::Running);
            for (table, n) in batch.losses() {
                self.stats.table_mut(table).stored += n;
            }
            return Vec::new();
        }
        self.set_writer(WriterStatus::Failing);
        batch
            .losses()
            .filter_map(|(t, n)| self.stats.failure(t, FailureKind::StoreFailed, n))
            .collect()
    }

    fn lose_waiting(&mut self, kind: FailureKind) -> (Backlog, Vec<LogRecord>) {
        let backlog = std::mem::take(&mut self.backlog);
        let batch = std::mem::take(&mut self.in_hand);
        let losses = backlog.losses().chain(batch.losses());
        let records = losses
            .filter_map(|(t, n)| self.stats.failure(t, kind, n))
            .collect();
        (backlog, records)
    }
}

struct Decision {
    outcome: WriteOutcome,
    logs: Vec<LogRecord>,
    // Drop evicted payloads after the queue lock is released.
    evicted: Vec<Entry>,
}

impl Decision {
    const fn new(outcome: WriteOutcome) -> Self {
        Self {
            outcome,
            logs: Vec::new(),
            evicted: Vec::new(),
        }
    }

    fn accepted(stats: &mut RunStats, row: &StoredRow, dropped: bool) -> Self {
        let mut result = Self::new(WriteOutcome::Accepted);
        result.credit(stats, row, dropped);
        result
    }

    fn credit(&mut self, stats: &mut RunStats, row: &StoredRow, dropped: bool) {
        let unattributed =
            row.table.tenant_scope == TenantScope::TenantScoped && row.tenant.is_none();
        self.logs
            .extend(stats.accepted(&row.table, unattributed, dropped));
    }

    fn evict(&mut self, stats: &mut RunStats, evicted: Vec<Entry>) {
        self.logs.extend(
            evicted
                .iter()
                .filter_map(|e| stats.failure(&e.row.table, FailureKind::Evicted, 1)),
        );
        self.evicted = evicted;
    }
}

pub(crate) struct Queue {
    // File workers increment this under the run gate after a successful deletion.
    files_removed: AtomicU64,
    state: Mutex<Waiting>,
    ready: Condvar,
    bounds: Bounds,
    batch_bytes: usize,
    logger: LogDispatcher,
}

impl Queue {
    pub(crate) fn new(config: &Config, id: String, fake: bool, sink: Arc<dyn LogSink>) -> Self {
        let stats = RunStats::new(id, (!fake).then_some(config.queue_capacity));
        Self {
            files_removed: AtomicU64::new(0),
            state: Mutex::new(Waiting {
                backlog: Backlog::default(),
                in_hand: InHand::default(),
                stats,
                shutdown: None,
                ended: false,
                stopped: false,
            }),
            ready: Condvar::new(),
            bounds: Bounds {
                rows: config.queue_capacity,
                bytes: config.queue_byte_limit,
            },
            batch_bytes: config.file_max_size.min(8 * 1024 * 1024),
            logger: LogDispatcher::new(sink),
        }
    }

    pub(crate) fn file_removed(&self) {
        self.files_removed.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn files_removed(&self) -> u64 {
        self.files_removed.load(Ordering::Relaxed)
    }

    pub(crate) fn open_table(&self, table: &TableDefinition) {
        let mut s = lock(&self.state);
        if !s.ended {
            s.stats.open_table(table);
        }
    }

    pub(crate) fn snapshot(&self) -> RunSnapshot {
        lock(&self.state).snapshot()
    }
    pub(crate) fn working(&self) -> bool {
        let s = lock(&self.state);
        !s.ended && !s.elapsed()
    }

    pub(crate) fn closing(&self) -> bool {
        !lock(&self.state).writable()
    }

    fn publish_logs(&self, state: MutexGuard<'_, Waiting>, records: Vec<LogRecord>) {
        if !records.is_empty() {
            // Enqueue in accounting order, but spawn outside the queue lock.
            self.logger.enqueue(records);
            drop(state);
            self.logger.start();
        }
    }

    pub(crate) fn offer(&self, row: StoredRow, size: usize, dropped: bool) -> WriteOutcome {
        let mut s = lock(&self.state);
        let decision = s.accept(row, size, dropped, self.bounds);
        self.ready.notify_one();
        self.publish_logs(s, decision.logs);
        decision.outcome
    }

    pub(crate) fn reject(&self, table: &TableDefinition, outcome: WriteOutcome) -> WriteOutcome {
        let mut s = lock(&self.state);
        let decision = s.reject(table, outcome);
        self.publish_logs(s, decision.logs);
        decision.outcome
    }

    pub(crate) fn close(&self, limit: Shutdown) {
        lock(&self.state).shutdown = Some(limit);
        self.ready.notify_all();
    }

    pub(crate) fn stop(&self) {
        let mut s = lock(&self.state);
        if s.ended || s.elapsed() {
            return;
        }
        s.stopped = true;
        s.set_writer(WriterStatus::Stopped);
        let (discarded, records) = s.lose_waiting(FailureKind::StoreFailed);
        self.ready.notify_all();
        self.publish_logs(s, records);
        drop(discarded);
    }

    #[cfg(test)]
    pub(crate) fn batch(&self) -> Vec<StoredRow> {
        self.batch_until(None).unwrap_or_default()
    }

    /// None wakes the writer for a file-age deadline. An empty batch stops it.
    pub(crate) fn batch_until(&self, deadline: Option<Instant>) -> Option<Vec<StoredRow>> {
        let mut s = lock(&self.state);
        let idle = |s: &mut Waiting| s.backlog.is_empty() && s.writable() && !s.stopped;
        if let Some(deadline) = deadline {
            let (guard, _) = self
                .ready
                .wait_timeout_while(s, deadline.saturating_duration_since(Instant::now()), idle)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            s = guard;
            if s.writable() && !s.stopped && Instant::now() >= deadline {
                return None;
            }
        } else {
            s = self
                .ready
                .wait_while(s, idle)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        if s.ended || s.elapsed() || s.stopped {
            return Some(Vec::new());
        }
        let rows = s.backlog.batch(self.batch_bytes);
        s.in_hand.record(&rows);
        Some(rows)
    }

    pub(crate) fn complete(&self, stored: bool) {
        let mut s = lock(&self.state);
        let records = s.complete(stored);
        self.publish_logs(s, records);
    }

    /// The caller holds the run maintenance gate and has checked its deadline.
    /// A delete that started before the deadline accounts for its rows atomically.
    pub(crate) fn account(&self, f: impl FnOnce(&mut RunStats) -> Vec<LogRecord>) {
        let mut s = lock(&self.state);
        if !s.ended {
            let records = f(&mut s.stats);
            self.publish_logs(s, records);
        }
    }

    pub(crate) fn finish(&self) {
        let mut s = lock(&self.state);
        if s.ended {
            return;
        }
        s.ended = true;
        let (discarded, mut records) = s.lose_waiting(FailureKind::Shutdown);
        records.extend(s.stats.finish());
        self.ready.notify_all();
        self.publish_logs(s, records);
        drop(discarded);
    }

    pub(crate) fn flush_logs(&self, limit: Shutdown) -> bool {
        self.logger.flush(limit.remaining())
    }
}

#[cfg(test)]
#[path = "queue_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
