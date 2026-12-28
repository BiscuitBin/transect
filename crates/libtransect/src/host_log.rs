//! What the client tells the host's own log. The core queues the records and a host
//! takes them: nothing here calls out.

use crate::sync::lock;
use std::{
    collections::VecDeque,
    fmt,
    sync::{Arc, Condvar, Mutex, PoisonError},
    time::Duration,
};
use uuid::Uuid;

/// The records kept while no host takes them. One run makes a few for each table, and
/// then one for each file that is lost.
const CAPACITY: usize = 1024;

/// The characters kept of a reason that another process or the receiver gave.
const REASON_LENGTH: usize = 200;

/// A kind of loss a table counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum FailureKind {
    /// Rows refused because the queue was full.
    QueueFull,
    /// Rows refused because they were too large.
    Oversize,
    /// Rows refused because they did not fit their table.
    Invalid,
    /// Accepted rows that could not be stored.
    StoreFailed,
    /// Accepted rows still waiting when the end of the run reached its limit.
    Shutdown,
    /// Rows discarded because the data writer had stopped.
    WriterStopped,
    /// Stored rows whose file was refused, or removed at a disk limit.
    AfterStore,
    /// Accepted rows that lost a tenant level their table does not declare.
    TenantDropped,
}

impl FailureKind {
    /// Every kind.
    pub const ALL: [Self; 8] = [
        Self::QueueFull,
        Self::Oversize,
        Self::Invalid,
        Self::StoreFailed,
        Self::Shutdown,
        Self::WriterStopped,
        Self::AfterStore,
        Self::TenantDropped,
    ];

    /// The name in a log record.
    ///
    /// ```
    /// assert_eq!(libtransect::FailureKind::QueueFull.name(), "queue_full");
    /// ```
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::QueueFull => "queue_full",
            Self::Oversize => "oversize",
            Self::Invalid => "invalid",
            Self::StoreFailed => "store_failed",
            Self::Shutdown => "shutdown",
            Self::WriterStopped => "writer_stopped",
            Self::AfterStore => "after_store",
            Self::TenantDropped => "tenant_dropped",
        }
    }
}

/// Which record of a failure this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LogPhase {
    /// The first of its kind in a run, reported at once.
    Onset,
    /// How many there were, reported when the run ends.
    Total,
}

impl LogPhase {
    /// The name in a log record.
    ///
    /// ```
    /// assert_eq!(libtransect::LogPhase::Onset.name(), "onset");
    /// ```
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Onset => "onset",
            Self::Total => "total",
        }
    }
}

/// One record for the host's log. Every one is a warning, and its `Display` is the
/// message.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LogRecord {
    /// A table lost rows, or tenant levels, of one kind.
    TableFailure {
        /// The run that lost them.
        run_id: Uuid,
        /// The table's namespace.
        namespace: String,
        /// The table's name.
        table: String,
        /// The kind of loss.
        kind: FailureKind,
        /// The first, or the total.
        phase: LogPhase,
        /// How many.
        count: u64,
    },
    /// A file was deleted, before a receiver confirmed it, that held rows of runs that have
    /// ended or that an earlier writer stored.
    SweptFileLost {
        /// The run that deleted it.
        run_id: Uuid,
        /// The run in the file's name.
        source_run_id: Uuid,
        /// The tables that those rows were in, as `namespace.name`.
        tables: Vec<String>,
        /// How many rows it held that no run's own counters show as lost.
        rows_lost: u64,
    },
    /// A file could not be opened, and was deleted.
    UnreadableFile {
        /// The run that found it.
        run_id: Uuid,
        /// The run in the file's name.
        source_run_id: Uuid,
        /// The number in the file's name.
        file_number: u64,
        /// What went wrong.
        reason: String,
    },
    /// The receiver refused a file for good, and it was deleted.
    RefusedFile {
        /// The run that pushed it.
        run_id: Uuid,
        /// The run in the file's name.
        source_run_id: Uuid,
        /// The number in the file's name.
        file_number: u64,
        /// The reason the receiver gave.
        reason: String,
    },
    /// Pushes failed and are tried again.
    FailedPush {
        /// The run that pushes.
        run_id: Uuid,
        /// The first, or the total.
        phase: LogPhase,
        /// How many.
        count: u64,
    },
    /// Files that are finished with could not be deleted.
    FailedDelete {
        /// The run that deletes.
        run_id: Uuid,
        /// The first, or the total.
        phase: LogPhase,
        /// How many.
        count: u64,
    },
    /// The writer of the root folder and another run could not understand each other, or no
    /// other run can reach the writer. Rows of the other run may be lost: it counts them.
    BrokenConnection {
        /// The run that says so.
        run_id: Uuid,
        /// What went wrong the first time.
        reason: String,
    },
}

impl LogRecord {
    /// A reason that another process or the receiver gave, as a record may show it. Without
    /// control characters it cannot pass for a line of the host's own log, nor change a
    /// terminal.
    pub(crate) fn one_line(reason: &str) -> String {
        let shown = |c: char| if c.is_control() { ' ' } else { c };
        reason.chars().take(REASON_LENGTH).map(shown).collect()
    }

    /// The kind of record, as a stable name.
    #[must_use]
    pub const fn event(&self) -> &'static str {
        match self {
            Self::TableFailure { .. } => "table_failure",
            Self::SweptFileLost { .. } => "swept_file_lost",
            Self::UnreadableFile { .. } => "unreadable_file",
            Self::RefusedFile { .. } => "refused_file",
            Self::FailedPush { .. } => "failed_push",
            Self::FailedDelete { .. } => "failed_delete",
            Self::BrokenConnection { .. } => "broken_connection",
        }
    }
}

impl fmt::Display for LogRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TableFailure {
                namespace,
                table,
                kind,
                phase,
                count,
                ..
            } => write!(
                f,
                "transect: {namespace}.{table}: {} ({}: {count})",
                kind.name(),
                phase.name()
            ),
            Self::SweptFileLost {
                source_run_id,
                rows_lost,
                ..
            } => write!(
                f,
                "transect: a file of run {source_run_id} was deleted before it was confirmed: {rows_lost} rows lost"
            ),
            Self::UnreadableFile {
                source_run_id,
                file_number,
                reason,
                ..
            } => write!(
                f,
                "transect: file {file_number} of run {source_run_id} could not be opened: {reason}"
            ),
            Self::RefusedFile {
                source_run_id,
                file_number,
                reason,
                ..
            } => write!(
                f,
                "transect: the receiver refused file {file_number} of run {source_run_id}: {reason}"
            ),
            Self::FailedPush { phase, count, .. } => {
                write!(f, "transect: failed pushes ({}: {count})", phase.name())
            }
            Self::FailedDelete { phase, count, .. } => {
                write!(f, "transect: failed deletes ({}: {count})", phase.name())
            }
            Self::BrokenConnection { reason, .. } => {
                write!(f, "transect: a connection to another run failed: {reason}")
            }
        }
    }
}

/// The log records of one confluence that a host has not taken yet, oldest first.
///
/// A clone is another hold on the same records. When 1,024 are waiting, each new one
/// drops the oldest.
///
/// ```
/// use libtransect::{Config, Confluence, TableDefinition, WriteValues};
/// let confluence = Confluence::new(Config::default())?;
/// let table = confluence.declare(TableDefinition::time_series("app", "ticks", vec![]))?;
/// let run = confluence.establish_fake()?;
/// let _ = confluence.get_client(None).write(&table, WriteValues::Invalid, None);
/// let records = confluence.host_log().take();
/// assert_eq!(records[0].event(), "table_failure");
/// assert_eq!(records[0].to_string(), "transect: app.ticks: invalid (onset: 1)");
/// # Ok::<(), libtransect::Error>(())
/// ```
#[derive(Clone)]
pub struct HostLog(Arc<Waiting>);

struct Waiting {
    /// The records, and whether a wait has been told to end.
    records: Mutex<(VecDeque<LogRecord>, bool)>,
    arrived: Condvar,
    process: u32,
}

impl fmt::Debug for HostLog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostLog").finish_non_exhaustive()
    }
}

impl HostLog {
    pub(crate) fn new() -> Self {
        Self(Arc::new(Waiting {
            records: Mutex::default(),
            arrived: Condvar::new(),
            process: std::process::id(),
        }))
    }

    /// Takes every waiting record, without waiting for one. There is none in a forked
    /// child.
    #[must_use]
    pub fn take(&self) -> Vec<LogRecord> {
        // The lock a child inherits may be held by a thread it does not have.
        if self.0.process != std::process::id() {
            return Vec::new();
        }
        lock(&self.0.records).0.drain(..).collect()
    }

    /// Waits at most `timeout` for a record, or for [`Self::wake`], and takes every record
    /// that is there then.
    ///
    /// ```
    /// use std::time::Duration;
    /// let confluence = libtransect::Confluence::new(libtransect::Config::default())?;
    /// assert_eq!(confluence.host_log().wait(Duration::from_millis(1)), []);
    /// # Ok::<(), libtransect::Error>(())
    /// ```
    #[must_use]
    pub fn wait(&self, timeout: Duration) -> Vec<LogRecord> {
        if self.0.process != std::process::id() {
            return Vec::new();
        }
        let records = lock(&self.0.records);
        let (mut records, _) = self
            .0
            .arrived
            .wait_timeout_while(records, timeout, |(records, woken)| {
                records.is_empty() && !*woken
            })
            .unwrap_or_else(PoisonError::into_inner);
        records.1 = false;
        records.0.drain(..).collect()
    }

    /// Ends one wait at once, with or without a record: the one in progress, or else the
    /// next. In a forked child it does nothing.
    ///
    /// ```
    /// use std::time::Duration;
    /// let confluence = libtransect::Confluence::new(libtransect::Config::default())?;
    /// let log = confluence.host_log();
    /// log.wake();
    /// assert_eq!(log.wait(Duration::from_secs(3600)), []);
    /// # Ok::<(), libtransect::Error>(())
    /// ```
    pub fn wake(&self) {
        if self.0.process == std::process::id() {
            lock(&self.0.records).1 = true;
            self.0.arrived.notify_one();
        }
    }

    pub(crate) fn push(&self, record: LogRecord) {
        let mut waiting = lock(&self.0.records);
        if waiting.0.len() >= CAPACITY {
            waiting.0.pop_front();
        }
        waiting.0.push_back(record);
        drop(waiting);
        self.0.arrived.notify_one();
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;
    use crate::support::in_time;
    use std::{
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };

    fn pushes(count: u64) -> LogRecord {
        LogRecord::FailedPush {
            run_id: Uuid::nil(),
            phase: LogPhase::Total,
            count,
        }
    }

    #[test]
    fn records_are_taken_once_and_in_order() {
        let log = HostLog::new();
        assert_eq!(log.take(), []);
        log.push(pushes(1));
        log.clone().push(pushes(2));
        assert_eq!(log.take(), [pushes(1), pushes(2)]);
        assert_eq!(log.take(), []);
    }

    #[test]
    fn a_wait_ends_at_its_limit() {
        let log = HostLog::new();
        let start = Instant::now();
        assert_eq!(log.wait(Duration::from_millis(20)), []);
        assert!(start.elapsed() >= Duration::from_millis(20));
    }

    #[test]
    fn a_record_wakes_a_thread_that_waits_for_one() {
        let log = HostLog::new();
        let (about_to_wait, told) = mpsc::channel();
        let (taken, waited) = thread::scope(|scope| {
            let waiting = scope.spawn(|| {
                let start = Instant::now();
                about_to_wait.send(()).unwrap();
                (log.wait(Duration::from_secs(20)), start.elapsed())
            });
            told.recv().unwrap();
            // Long enough for the wait to have begun. If it has not, the test proves less.
            thread::sleep(Duration::from_millis(50));
            log.push(pushes(3));
            waiting.join().unwrap()
        });
        assert_eq!(taken, [pushes(3)]);
        assert!(waited < Duration::from_secs(10), "{waited:?}");
    }

    #[test]
    fn a_wake_ends_one_wait() {
        let log = HostLog::new();
        log.wake();
        // Taking is no wait, so it uses up no wake.
        assert_eq!(log.take(), []);
        let woken = log.clone();
        assert_eq!(in_time(move || woken.wait(Duration::from_mins(1))), []);
        let start = Instant::now();
        assert_eq!(log.wait(Duration::from_millis(20)), []);
        assert!(start.elapsed() >= Duration::from_millis(20));
    }

    #[test]
    fn the_oldest_record_makes_room_for_the_newest() {
        let log = HostLog::new();
        for count in 0..1026 {
            log.push(pushes(count));
        }
        let taken = log.take();
        assert_eq!(taken.len(), 1024);
        assert_eq!((&taken[0], &taken[1023]), (&pushes(2), &pushes(1025)));
    }

    #[test]
    fn a_forked_child_has_no_records_and_touches_no_lock() {
        let log = HostLog(Arc::new(Waiting {
            records: Mutex::new(([pushes(1)].into(), false)),
            arrived: Condvar::new(),
            process: std::process::id() + 1,
        }));
        let child = log.clone();
        let _held = lock(&log.0.records);
        assert_eq!(
            in_time(move || {
                child.wake();
                [child.take(), child.wait(Duration::from_mins(1))].concat()
            }),
            []
        );
    }

    #[test]
    fn a_table_failure_names_its_kind() {
        let expected = [
            "queue_full",
            "oversize",
            "invalid",
            "store_failed",
            "shutdown",
            "writer_stopped",
            "after_store",
            "tenant_dropped",
        ];
        for (kind, name) in FailureKind::ALL.into_iter().zip(expected) {
            let record = LogRecord::TableFailure {
                run_id: Uuid::nil(),
                namespace: "a".to_owned(),
                table: "b".to_owned(),
                kind,
                phase: LogPhase::Total,
                count: 2,
            };
            assert_eq!(record.event(), "table_failure");
            let message = format!("transect: a.b: {name} (total: 2)");
            assert_eq!(record.to_string(), message);
        }
    }

    #[test]
    fn each_record_has_its_event_and_its_message() {
        let run_id = Uuid::max();
        let source_run_id = Uuid::nil();
        let reason = "why".to_owned();
        for (record, event, message) in [
            (
                LogRecord::SweptFileLost {
                    run_id,
                    source_run_id,
                    tables: vec!["a.b".to_owned()],
                    rows_lost: 7,
                },
                "swept_file_lost",
                "transect: a file of run {source} was deleted before it was confirmed: 7 rows lost",
            ),
            (
                LogRecord::UnreadableFile {
                    run_id,
                    source_run_id,
                    file_number: 2,
                    reason: reason.clone(),
                },
                "unreadable_file",
                "transect: file 2 of run {source} could not be opened: why",
            ),
            (
                LogRecord::RefusedFile {
                    run_id,
                    source_run_id,
                    file_number: 3,
                    reason: reason.clone(),
                },
                "refused_file",
                "transect: the receiver refused file 3 of run {source}: why",
            ),
            (
                pushes(4),
                "failed_push",
                "transect: failed pushes (total: 4)",
            ),
            (
                LogRecord::FailedDelete {
                    run_id,
                    phase: LogPhase::Onset,
                    count: 1,
                },
                "failed_delete",
                "transect: failed deletes (onset: 1)",
            ),
            (
                LogRecord::BrokenConnection { run_id, reason },
                "broken_connection",
                "transect: a connection to another run failed: why",
            ),
        ] {
            assert_eq!(record.event(), event);
            let message = message.replace("{source}", &source_run_id.to_string());
            assert_eq!(record.to_string(), message);
        }
    }
}
