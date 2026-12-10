//! Owned snapshots of confluence and per-run diagnostics.

#[path = "diagnostics_run.rs"]
mod accounting;
#[path = "diagnostics_counters.rs"]
mod counters;
pub(crate) use accounting::RunStats;
pub(crate) use counters::FailureKind;
pub use counters::{FailureCounts, TableCounters};
use std::{collections::BTreeMap, time::Duration};

/// The lifetime discard counters of the handle's confluence.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct DiscardCounters {
    /// No run was in force.
    pub discarded_not_established: u64,
    /// The run was closing.
    pub discarded_closing: u64,
    /// The write used a closed handle.
    pub discarded_client_closed: u64,
    /// The table was declared on a different confluence.
    pub discarded_foreign_table: u64,
}

/// A snapshot includes the confluence-wide discards even before its first establish.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Diagnostics {
    /// Discards accumulated across runs.
    pub discards: DiscardCounters,
    /// The most recently established run. Its counters remain readable after it ends.
    pub run: Option<RunSnapshot>,
}

/// Health of the production data writer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum WriterStatus {
    /// Accepts batches for storage.
    #[default]
    Running,
    /// The last attempted batch failed.
    Failing,
    /// The data writer has stopped taking batches.
    Stopped,
}

/// Health of the receiver as seen by this run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum PushStatus {
    /// The last push completed or no push has been attempted.
    #[default]
    Ok,
    /// An ordinary failure has occurred since the last confirmation or refusal.
    Failing,
}

/// Production storage and hand-over measurements.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProductionDiagnostics {
    /// Rows waiting in the shared queue.
    pub queued_now: usize,
    /// Configured row bound for that queue.
    pub queue_capacity: usize,
    /// State of the writer serving this queue.
    pub writer_status: WriterStatus,
    /// Bytes occupied by local database files and their logs.
    pub local_database_size: u64,
    /// UTC microseconds of the most recent confirmed push.
    pub last_push_at: Option<i64>,
    /// Most recent push health.
    pub push_status: PushStatus,
    /// Ordinary failure responses and failed transport attempts.
    pub push_failures: u64,
    /// Database files this run found unreadable.
    pub unreadable_databases: u64,
    /// Unconfirmed rows deleted from other runs' files.
    pub swept_rows_lost: u64,
}

/// Immutable observations for one production or fake run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RunSnapshot {
    /// Canonical run identifier.
    pub run_id: String,
    /// Highest position assigned to a queued row.
    pub last_position: i64,
    /// Highest position through which every row was stored or counted as lost.
    pub stored_position: i64,
    /// Highest position in a confirmed file of this run.
    pub confirmed_position: i64,
    /// Time since the earliest queued observation.
    pub oldest_queued_age: Option<Duration>,
    /// UTC microseconds of the last successful store.
    pub last_store_at: Option<i64>,
    /// Storage and hand-over details, present for a production run.
    pub production: Option<ProductionDiagnostics>,
    /// Per-table counts keyed by namespace and table name.
    pub tables: BTreeMap<(String, String), TableCounters>,
}

impl RunSnapshot {
    /// Find counters for a declaration by namespace and table name.
    ///
    /// ```
    /// use libtransect::{Config, Confluence, TableDefinition, WriteOutcome};
    /// let c = Confluence::new(Config::default())?;
    /// let tasks = c.declare(TableDefinition::time_series("jobs", "tasks", vec![]))?;
    /// let run = c.establish_fake(None)?;
    /// assert_eq!(c.get_client().write(&tasks, Default::default()), WriteOutcome::Accepted);
    /// run.end()?;
    /// let snapshot = c.diagnostics().run.unwrap();
    /// assert_eq!(snapshot.table("jobs", "tasks").unwrap().accepted, 1);
    /// # Ok::<(), libtransect::Error>(())
    /// ```
    #[must_use]
    pub fn table(&self, namespace: &str, name: &str) -> Option<&TableCounters> {
        self.tables.get(&(namespace.to_owned(), name.to_owned()))
    }
}

#[cfg(test)]
#[path = "diagnostics_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
