//! What a host reads about the client: plain copies of the counters at one moment.

use crate::FailureKind;
use std::{collections::BTreeMap, time::Duration};
use uuid::Uuid;

/// A snapshot of one confluence.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Diagnostics {
    /// The writes discarded before they reached a table, since the confluence was made.
    pub discards: Discards,
    /// The latest run, in force or ended; `None` before the first.
    pub run: Option<RunDiagnostics>,
}

/// Writes discarded before they reached a table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Discards {
    /// No run was in force.
    pub not_established: u64,
    /// The run was ending.
    pub closing: u64,
    /// The handle was closed.
    pub client_closed: u64,
    /// The table was not one of this confluence.
    pub foreign_table: u64,
}

/// A snapshot of one run. None of it changes after the run has ended.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RunDiagnostics {
    /// The run id.
    pub id: Uuid,
    /// The highest position given to an accepted row; 0 before the first, and always
    /// for a fake run.
    pub last_position: u64,
    /// At or below this position every row is stored, or lost and counted.
    pub stored_position: u64,
    /// The highest position in a file that a receiver confirmed.
    pub confirmed_position: u64,
    /// How long the oldest queued row of this run has waited. In a writer that says nothing
    /// of the rows of senders.
    pub oldest_queued_age: Option<Duration>,
    /// When rows were last stored, in UTC microseconds.
    pub last_store_at: Option<i64>,
    /// What only a production run has.
    pub production: Option<ProductionDiagnostics>,
    /// The counters of each table, by namespace and name.
    pub tables: BTreeMap<(String, String), TableDiagnostics>,
}

/// The part of a snapshot that only a production run has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProductionDiagnostics {
    /// What the run does on its root folder.
    pub role: Role,
    /// Whether rows are being stored.
    pub writer_status: WriterStatus,
    /// Rows waiting in the queue. In the writer that is one queue for all: the rows of
    /// senders count here, and not in the writer's tables.
    pub queued_now: u64,
    /// The most rows it holds.
    pub queue_capacity: usize,
    /// Bytes of values waiting in the queue, those of senders too.
    pub queued_bytes: usize,
    /// The most bytes it holds.
    pub queue_byte_limit: usize,
    /// The files and the pushes; `None` in a sender, which has none.
    pub files: Option<FileDiagnostics>,
}

/// The database files and the pushes of a run that stores rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct FileDiagnostics {
    /// Whether the receiver takes files.
    pub push_status: PushStatus,
    /// Failed pushes.
    pub push_failures: u64,
    /// When a receiver last confirmed a file, in UTC microseconds.
    pub last_push_at: Option<i64>,
    /// Bytes on disk for the run's files.
    pub local_database_size: u64,
    /// Files that could not be opened, and were deleted.
    pub unreadable_databases: u64,
    /// Lost rows of runs whose own counters no longer change. The log
    /// names only those that were lost with a file after their run had gone.
    pub swept_rows_lost: u64,
}

/// What a production run does on its root folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Role {
    /// It is looking for the writer, or trying to become it.
    Electing,
    /// It stores and pushes the rows of every process.
    Writer,
    /// It sends its rows to the writer.
    Sender,
}

impl Role {
    /// The name in the host's own language.
    ///
    /// ```
    /// use libtransect::Role;
    /// let names = [Role::Electing, Role::Writer, Role::Sender].map(Role::name);
    /// assert_eq!(names, ["electing", "writer", "sender"]);
    /// ```
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Electing => "electing",
            Self::Writer => "writer",
            Self::Sender => "sender",
        }
    }
}

/// Whether a run's rows are being stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WriterStatus {
    /// They are.
    Running,
    /// The last batch could not be stored. A sender stores none, so it never says this: its
    /// tables count what the writer could not store.
    Failing,
    /// Nothing is stored any more in this run.
    Stopped,
}

impl WriterStatus {
    /// The name in the host's own language.
    ///
    /// ```
    /// use libtransect::WriterStatus::{Failing, Running, Stopped};
    /// let names = [Running, Failing, Stopped].map(libtransect::WriterStatus::name);
    /// assert_eq!(names, ["running", "failing", "stopped"]);
    /// ```
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Running => "running",
            // The one word a host reads for a failing store and for a failing push.
            Self::Failing => PushStatus::Failing.name(),
            Self::Stopped => "stopped",
        }
    }
}

/// Whether the receiver takes files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PushStatus {
    /// No push has failed since the last confirmation or refusal.
    Ok,
    /// A push has.
    Failing,
}

impl PushStatus {
    /// The name in the host's own language.
    ///
    /// ```
    /// use libtransect::PushStatus;
    /// assert_eq!([PushStatus::Ok, PushStatus::Failing].map(PushStatus::name), ["ok", "failing"]);
    /// ```
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Failing => "failing",
        }
    }
}

/// The counters of one table within one run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct TableDiagnostics {
    /// Writes taken.
    pub accepted: u64,
    /// Accepted rows in a committed file.
    pub stored: u64,
    /// Accepted rows whose tenant had a level missing.
    pub unattributed: u64,
    /// Stored rows that a receiver confirmed, and whose local copy was removed.
    pub purged: u64,
    /// Accepted rows waiting in the queue.
    pub queued_now: u64,
    /// What was refused or lost, by its kind. A kind that never happened may be absent:
    /// [`Self::failed`] gives 0 for it.
    pub failures: BTreeMap<FailureKind, u64>,
}

impl TableDiagnostics {
    /// How many rows failed in one way.
    ///
    /// ```
    /// let counts = libtransect::TableDiagnostics::default();
    /// assert_eq!(counts.failed(libtransect::FailureKind::QueueFull), 0);
    /// ```
    #[must_use]
    pub fn failed(&self, kind: FailureKind) -> u64 {
        self.failures.get(&kind).copied().unwrap_or_default()
    }
}
