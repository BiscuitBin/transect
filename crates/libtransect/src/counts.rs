//! The live counters of a run and of its tables: atomics that host threads, the
//! consumer and the reader of a writer's acknowledgements all update without a lock.

use crate::{
    Attribution, FailureKind, FileDiagnostics, HostLog, LogPhase, LogRecord, PushStatus, Role,
    TableDefinition, TableDiagnostics,
    producer::ProducerInfo,
    sync::{lock, now_micros},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex,
        atomic::{
            AtomicBool, AtomicI64, AtomicU64,
            Ordering::{AcqRel, Acquire, Relaxed, Release},
        },
    },
};

/// How far a run has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    /// It takes writes.
    InForce,
    /// It takes no more writes, and finishes those it has.
    Closing,
    /// Nothing about it changes any more.
    Ended,
}

/// One run that produces rows, whichever process it is in: who it is, how far it has
/// come and its positions.
#[derive(Debug)]
pub(crate) struct RunCounts {
    pub(crate) producer: ProducerInfo,
    /// The host's log, or `None` for a run in another process, which reports its own.
    log: Option<HostLog>,
    closing: AtomicBool,
    ended: AtomicBool,
    last_position: AtomicU64,
    stored_position: AtomicU64,
    /// The settled positions after one that is not settled yet. One task at a time looks:
    /// the consumer, or in a sender the one that hears the writer.
    settled_ahead: Mutex<BTreeSet<u64>>,
    confirmed_position: AtomicU64,
    /// 0 before the first.
    last_store_at: AtomicI64,
    queued: AtomicU64,
    /// When the oldest queued row was observed, or a little before; stale when none is.
    oldest_queued: AtomicI64,
}

impl RunCounts {
    pub(crate) const fn new(producer: ProducerInfo, log: Option<HostLog>) -> Self {
        Self {
            producer,
            log,
            closing: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            last_position: AtomicU64::new(0),
            stored_position: AtomicU64::new(0),
            settled_ahead: Mutex::new(BTreeSet::new()),
            confirmed_position: AtomicU64::new(0),
            last_store_at: AtomicI64::new(0),
            queued: AtomicU64::new(0),
            oldest_queued: AtomicI64::new(0),
        }
    }

    pub(crate) fn phase(&self) -> Phase {
        if self.ended.load(Acquire) {
            Phase::Ended
        } else if self.closing.load(Acquire) {
            Phase::Closing
        } else {
            Phase::InForce
        }
    }

    pub(crate) fn close(&self) {
        self.closing.store(true, Release);
    }

    pub(crate) fn end(&self) {
        self.ended.store(true, Release);
    }

    /// The position and the observed time of the next accepted row. Only a row that has
    /// a place in the queue takes one, so positions have no gaps.
    pub(crate) fn stamp(&self) -> (u64, i64) {
        let before = self.last_position.fetch_add(1, Relaxed);
        (before.saturating_add(1), now_micros())
    }

    /// Hands a record to the host's log, unless the run has ended or is not this
    /// process's.
    pub(crate) fn report(&self, record: impl FnOnce() -> LogRecord) {
        if self.log.is_some() && self.phase() != Phase::Ended {
            self.log(record());
        }
    }

    /// The same for the last records of a run, which are made once it has ended.
    pub(crate) fn log(&self, record: LogRecord) {
        if let Some(log) = &self.log {
            log.push(record);
        }
    }

    pub(crate) fn positions(&self) -> Positions {
        let oldest = self.oldest_queued.load(Relaxed);
        let last_store = self.last_store_at.load(Relaxed);
        // Against the way of a row, so that no later step shows without the one before it.
        let confirmed = self.confirmed_position.load(Acquire);
        let stored = self.stored_position.load(Acquire);
        Positions {
            last: self.last_position.load(Relaxed),
            stored,
            confirmed,
            queued: self.queued.load(Relaxed),
            oldest_queued: (self.queued.load(Relaxed) > 0).then_some(oldest),
            last_store_at: (last_store > 0).then_some(last_store),
        }
    }
}

impl RunCounts {
    /// Records that the row at a position is stored, or lost and counted. Two threads can
    /// put their rows on the queue in the other order than that of their positions. A run in
    /// another process keeps its own positions.
    pub(crate) fn settle(&self, position: u64) {
        if self.log.is_none() {
            return;
        }
        let mut ahead = lock(&self.settled_ahead);
        ahead.insert(position);
        let mut through = self.stored_position.load(Relaxed);
        while ahead.remove(&through.saturating_add(1)) {
            through = through.saturating_add(1);
        }
        drop(ahead);
        self.settle_through(through);
    }

    /// Records that every row up to a position is stored, or lost and counted.
    pub(crate) fn settle_through(&self, position: u64) {
        self.stored_position.fetch_max(position, AcqRel);
    }

    /// Records that rows of this run were stored just now.
    pub(crate) fn stored_now(&self) {
        self.last_store_at.fetch_max(now_micros(), Relaxed);
    }

    /// Records that a receiver confirmed a file that holds this position.
    pub(crate) fn confirm_through(&self, position: u64) {
        self.confirmed_position.fetch_max(position, AcqRel);
    }
}

/// A copy of a run's own counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Positions {
    pub(crate) last: u64,
    pub(crate) stored: u64,
    pub(crate) confirmed: u64,
    pub(crate) queued: u64,
    pub(crate) oldest_queued: Option<i64>,
    pub(crate) last_store_at: Option<i64>,
}

/// One table within one run.
#[derive(Debug)]
pub(crate) struct TableCounts {
    pub(crate) definition: Arc<TableDefinition>,
    pub(crate) run: Arc<RunCounts>,
    accepted: AtomicU64,
    stored: AtomicU64,
    unattributed: AtomicU64,
    purged: AtomicU64,
    queued: AtomicU64,
    /// One for each kind.
    failures: BTreeMap<FailureKind, AtomicU64>,
}

impl TableCounts {
    pub(crate) fn new(definition: Arc<TableDefinition>, run: Arc<RunCounts>) -> Self {
        Self {
            definition,
            run,
            accepted: AtomicU64::new(0),
            stored: AtomicU64::new(0),
            unattributed: AtomicU64::new(0),
            purged: AtomicU64::new(0),
            queued: AtomicU64::new(0),
            failures: FailureKind::ALL
                .map(|kind| (kind, AtomicU64::new(0)))
                .into(),
        }
    }

    pub(crate) fn accept(&self, attribution: Attribution, tenant_dropped: bool) {
        self.accepted.fetch_add(1, Relaxed);
        if attribution == Attribution::Unattributed {
            self.unattributed.fetch_add(1, Relaxed);
        }
        self.fail(FailureKind::TenantDropped, tenant_dropped.into());
    }

    /// Counts rows that failed in one way. The first of a kind is logged at once.
    pub(crate) fn fail(&self, kind: FailureKind, rows: u64) {
        let counter = self.failures.get(&kind).filter(|_| rows > 0);
        if counter.is_some_and(|counter| counter.fetch_add(rows, AcqRel) == 0) {
            self.run
                .report(|| self.failure_record(kind, LogPhase::Onset, 1));
        }
    }

    pub(crate) fn enter_queue(&self, observed_micros: i64) {
        if self.run.queued.fetch_add(1, AcqRel) == 0 {
            self.run.oldest_queued.store(observed_micros, Relaxed);
        }
        self.queued.fetch_add(1, Relaxed);
    }

    /// Rows leave about in the order they were observed, so what is left is no older.
    pub(crate) fn leave_queue(&self, observed_micros: i64) {
        self.run.oldest_queued.store(observed_micros, Relaxed);
        self.run.queued.fetch_sub(1, AcqRel);
        self.queued.fetch_sub(1, Relaxed);
    }

    pub(crate) fn failure_record(
        &self,
        kind: FailureKind,
        phase: LogPhase,
        count: u64,
    ) -> LogRecord {
        LogRecord::TableFailure {
            run_id: self.run.producer.run_id,
            namespace: self.definition.namespace.clone(),
            table: self.definition.name.clone(),
            kind,
            phase,
            count,
        }
    }

    pub(crate) fn snapshot(&self) -> TableDiagnostics {
        // Against the way of a row, so that no later step shows without the one before it.
        let purged = self.purged.load(Acquire);
        let failures = self.failures.iter();
        let failures = failures
            .map(|(kind, counter)| (*kind, counter.load(Acquire)))
            .collect();
        let stored = self.stored.load(Acquire);
        TableDiagnostics {
            accepted: self.accepted.load(Relaxed),
            stored,
            unattributed: self.unattributed.load(Relaxed),
            purged,
            queued_now: self.queued.load(Relaxed),
            failures,
        }
    }
}

impl TableCounts {
    /// Counts rows that are in a committed file.
    pub(crate) fn store(&self, rows: u64) {
        self.stored.fetch_add(rows, AcqRel);
    }

    /// Counts stored rows that were confirmed and then removed.
    pub(crate) fn purge(&self, rows: u64) {
        self.purged.fetch_add(rows, AcqRel);
    }
}

/// What a production run knows about storing and pushing, beside its tables' counters.
#[derive(Debug)]
pub(crate) struct WriterState {
    pub(crate) run: Arc<RunCounts>,
    role: Mutex<Role>,
    store_failing: AtomicBool,
    push_failing: AtomicBool,
    /// Whether that has been logged.
    connection_broken: AtomicBool,
    push_failures: AtomicU64,
    delete_failures: AtomicU64,
    /// 0 before the first.
    last_push_at: AtomicI64,
    /// Bytes on disk for the run's files.
    pub(crate) local_database_size: AtomicU64,
    pub(crate) unreadable_databases: AtomicU64,
    pub(crate) swept_rows_lost: AtomicU64,
}

impl WriterState {
    pub(crate) const fn new(run: Arc<RunCounts>) -> Self {
        Self {
            run,
            role: Mutex::new(Role::Electing),
            store_failing: AtomicBool::new(false),
            push_failing: AtomicBool::new(false),
            connection_broken: AtomicBool::new(false),
            push_failures: AtomicU64::new(0),
            delete_failures: AtomicU64::new(0),
            last_push_at: AtomicI64::new(0),
            local_database_size: AtomicU64::new(0),
            unreadable_databases: AtomicU64::new(0),
            swept_rows_lost: AtomicU64::new(0),
        }
    }

    fn push_record(&self, phase: LogPhase, count: u64) -> LogRecord {
        LogRecord::FailedPush {
            run_id: self.run.producer.run_id,
            phase,
            count,
        }
    }

    fn delete_record(&self, phase: LogPhase, count: u64) -> LogRecord {
        LogRecord::FailedDelete {
            run_id: self.run.producer.run_id,
            phase,
            count,
        }
    }

    /// The totals of the failures that belong to no table.
    pub(crate) fn totals(&self) -> impl Iterator<Item = LogRecord> {
        let pushes = self.push_failures.load(Relaxed);
        let deletes = self.delete_failures.load(Relaxed);
        let pushes = (pushes > 0).then(|| self.push_record(LogPhase::Total, pushes));
        let deletes = (deletes > 0).then(|| self.delete_record(LogPhase::Total, deletes));
        pushes.into_iter().chain(deletes)
    }

    pub(crate) fn role(&self) -> Role {
        *lock(&self.role)
    }

    pub(crate) fn store_failing(&self) -> bool {
        self.store_failing.load(Relaxed)
    }

    pub(crate) fn files(&self) -> FileDiagnostics {
        let last_push = self.last_push_at.load(Relaxed);
        FileDiagnostics {
            push_status: if self.push_failing.load(Relaxed) {
                PushStatus::Failing
            } else {
                PushStatus::Ok
            },
            push_failures: self.push_failures.load(Relaxed),
            last_push_at: (last_push > 0).then_some(last_push),
            local_database_size: self.local_database_size.load(Relaxed),
            unreadable_databases: self.unreadable_databases.load(Relaxed),
            swept_rows_lost: self.swept_rows_lost.load(Relaxed),
        }
    }
}

impl WriterState {
    pub(crate) fn set_role(&self, role: Role) {
        *lock(&self.role) = role;
    }

    /// Records whether the last batch was stored.
    pub(crate) fn store_answered(&self, stored: bool) {
        self.store_failing.store(!stored, Relaxed);
    }

    pub(crate) fn push_failed(&self) {
        self.push_failing.store(true, Relaxed);
        if self.push_failures.fetch_add(1, AcqRel) == 0 {
            self.run.report(|| self.push_record(LogPhase::Onset, 1));
        }
    }

    /// Records a confirmation just now, or a refusal.
    pub(crate) fn push_answered(&self, confirmed: bool) {
        self.push_failing.store(false, Relaxed);
        if confirmed {
            self.last_push_at.fetch_max(now_micros(), Relaxed);
        }
    }

    /// Notes that this run and another do not understand each other. Only the first time is
    /// logged, because the other run tries again and again.
    pub(crate) fn connection_broken(&self, reason: &str) {
        if !self.connection_broken.swap(true, AcqRel) {
            self.run.report(|| LogRecord::BrokenConnection {
                run_id: self.run.producer.run_id,
                reason: LogRecord::one_line(reason),
            });
        }
    }

    pub(crate) fn delete_failed(&self) {
        if self.delete_failures.fetch_add(1, AcqRel) == 0 {
            self.run.report(|| self.delete_record(LogPhase::Onset, 1));
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;
    use crate::Producer;
    use uuid::Uuid;

    fn run(log: Option<HostLog>) -> Arc<RunCounts> {
        let producer = Producer::new("s").resolve(Uuid::max()).unwrap();
        Arc::new(RunCounts::new(producer, log))
    }

    fn table(run: &Arc<RunCounts>) -> TableCounts {
        let definition = TableDefinition::time_series("ops", "events", vec![]);
        TableCounts::new(Arc::new(definition), Arc::clone(run))
    }

    #[test]
    fn only_the_first_failure_of_a_kind_is_logged_and_all_are_counted() {
        let log = HostLog::new();
        let table = table(&run(Some(log.clone())));
        table.fail(FailureKind::Invalid, 0);
        assert_eq!(log.take(), []);
        table.fail(FailureKind::Invalid, 5);
        table.fail(FailureKind::Invalid, 2);
        table.fail(FailureKind::StoreFailed, 1);
        let onset = |kind| table.failure_record(kind, LogPhase::Onset, 1);
        assert_eq!(
            log.take(),
            [onset(FailureKind::Invalid), onset(FailureKind::StoreFailed)]
        );
        assert_eq!(table.snapshot().failed(FailureKind::Invalid), 7);
    }

    #[test]
    fn a_run_in_another_process_and_an_ended_one_log_nothing() {
        table(&run(None)).fail(FailureKind::StoreFailed, 1);
        let log = HostLog::new();
        let run = run(Some(log.clone()));
        run.end();
        table(&run).fail(FailureKind::StoreFailed, 1);
        WriterState::new(run).push_failed();
        assert_eq!(log.take(), []);
    }

    #[test]
    fn a_connection_is_told_of_once_and_in_one_short_line() {
        let log = HostLog::new();
        let state = WriterState::new(run(Some(log.clone())));
        state.connection_broken(&format!("no\nCRITICAL \x1b[2J{}", "x".repeat(300)));
        state.connection_broken("again");
        let reason = format!("no CRITICAL  [2J{}", "x".repeat(184));
        let run_id = Uuid::max();
        assert_eq!(log.take(), [LogRecord::BrokenConnection { run_id, reason }]);
    }

    #[test]
    fn a_position_never_moves_back() {
        let run = run(None);
        assert_eq!((run.stamp().0, run.stamp().0), (1, 2));
        for position in [2, 1] {
            run.settle_through(position);
            run.confirm_through(position);
        }
        let positions = run.positions();
        assert_eq!((positions.last, positions.stored), (2, 2));
        assert_eq!(positions.confirmed, 2);
        assert_eq!(positions.last_store_at, None);
        let before = now_micros();
        run.stored_now();
        assert!(run.positions().last_store_at >= Some(before));
        assert_eq!(positions.oldest_queued, None);
    }

    #[test]
    fn the_stored_position_waits_for_a_gap_to_close() {
        let run = run(Some(HostLog::new()));
        let through = |position| {
            run.settle(position);
            run.positions().stored
        };
        assert_eq!([2, 1, 5, 4, 3, 6].map(through), [0, 2, 2, 2, 5, 6]);
        // A run whose earlier rows went elsewhere goes on from there.
        run.settle_through(100);
        assert_eq!([102, 101].map(through), [100, 102]);
        // Nothing is kept for one in another process.
        let remote = self::run(None);
        remote.settle(1);
        remote.settle(3);
        assert_eq!(remote.positions().stored, 0);
        assert!(lock(&remote.settled_ahead).is_empty());
    }

    #[test]
    fn the_oldest_queued_row_follows_the_queue() {
        let run = run(None);
        let table = table(&run);
        table.enter_queue(10);
        table.enter_queue(20);
        assert_eq!(run.positions().oldest_queued, Some(10));
        table.leave_queue(10);
        table.leave_queue(20);
        assert_eq!(run.positions().oldest_queued, None);
        table.enter_queue(90);
        assert_eq!(run.positions().oldest_queued, Some(90));
        assert_eq!(
            (run.positions().queued, table.snapshot().queued_now),
            (1, 1)
        );
    }

    #[test]
    fn stored_and_purged_rows_are_counted_apart() {
        let table = table(&run(None));
        table.store(5);
        table.purge(3);
        let snapshot = table.snapshot();
        assert_eq!((snapshot.stored, snapshot.purged), (5, 3));
    }

    #[test]
    fn failed_pushes_and_deletes_are_logged_at_the_first_and_in_total() {
        let log = HostLog::new();
        let state = WriterState::new(run(Some(log.clone())));
        assert_eq!(state.totals().count(), 0);
        state.push_failed();
        state.push_failed();
        state.delete_failed();
        state.delete_failed();
        state.delete_failed();
        let onsets = [
            state.push_record(LogPhase::Onset, 1),
            state.delete_record(LogPhase::Onset, 1),
        ];
        assert_eq!(log.take(), onsets);
        let totals = [
            state.push_record(LogPhase::Total, 2),
            state.delete_record(LogPhase::Total, 3),
        ];
        assert_eq!(state.totals().collect::<Vec<_>>(), totals);
    }

    #[test]
    fn a_push_fails_until_a_confirmation_or_a_refusal() {
        let state = WriterState::new(run(None));
        assert_eq!(state.files().push_status, PushStatus::Ok);
        state.push_failed();
        assert_eq!(state.files().push_status, PushStatus::Failing);
        state.push_answered(false);
        assert_eq!(state.files().push_status, PushStatus::Ok);
        assert_eq!(state.files().last_push_at, None);
        state.push_failed();
        let before = now_micros();
        state.push_answered(true);
        let files = state.files();
        assert_eq!(files.push_status, PushStatus::Ok);
        assert!(files.last_push_at >= Some(before));
        assert_eq!(files.push_failures, 2);
    }
}
