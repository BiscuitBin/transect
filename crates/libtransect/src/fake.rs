//! The fake reporter: it stores and pushes nothing, and keeps what became of each write.

use crate::{Attribution, TableDefinition, WriteOutcome, row::Prepared, sync::lock};
use std::sync::{Arc, Mutex, MutexGuard};

/// One write to a table while a fake run was in force. It leaves the values out: a host that
/// wants them keeps its own, by the place that
/// [`Client::write_recorded`](crate::Client::write_recorded) gives.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RecordedWrite {
    /// The definition of the table, which may be one of another confluence.
    pub table: Arc<TableDefinition>,
    /// What became of the write.
    pub outcome: WriteOutcome,
    /// How the row is marked; `None` unless the write was accepted.
    pub attribution: Option<Attribution>,
    /// The levels stored with the row and their names, in the declared order; empty
    /// unless the row is attributed.
    pub tenant: Vec<(String, String)>,
    /// Whether an accepted write named a level its table does not declare.
    pub tenant_dropped: bool,
}

impl RecordedWrite {
    pub(crate) fn new(
        table: &Arc<TableDefinition>,
        judged: Result<Prepared, WriteOutcome>,
    ) -> Self {
        let mut record = Self {
            table: Arc::clone(table),
            outcome: WriteOutcome::Accepted,
            attribution: None,
            tenant: Vec::new(),
            tenant_dropped: false,
        };
        match judged {
            Err(outcome) => record.outcome = outcome,
            Ok(prepared) => {
                record.attribution = Some(prepared.attribution);
                record.tenant_dropped = prepared.tenant_dropped;
                let names = table.levels().iter().cloned();
                record.tenant = names
                    .zip(prepared.tenant)
                    .filter_map(|(name, level)| Some((name, level?)))
                    .collect();
            }
        }
        record
    }
}

/// The records of one fake run, in the order the writes were made. They can be read
/// during the run and after it. A clone reads the same records.
///
/// ```
/// use libtransect::{Config, Confluence, TableDefinition, WriteOutcome, WriteValues};
/// let confluence = Confluence::new(Config::default())?;
/// let table = confluence.declare(TableDefinition::time_series("app", "ticks", vec![]))?;
/// let run = confluence.establish_fake()?;
/// let records = run.fake_records().unwrap().clone();
/// let row = WriteValues::Row([].into());
/// assert_eq!(confluence.get_client(None).write(&table, row, None), WriteOutcome::Accepted);
/// run.end();
/// assert_eq!(records.writes()[0].outcome, WriteOutcome::Accepted);
/// # Ok::<(), libtransect::Error>(())
/// ```
#[derive(Clone, Debug)]
pub struct FakeRecords {
    writes: Arc<Mutex<Vec<RecordedWrite>>>,
    process: u32,
}

impl FakeRecords {
    pub(crate) fn new() -> Self {
        Self {
            writes: Arc::default(),
            process: std::process::id(),
        }
    }

    /// A copy of the records so far. There is none in a forked child.
    #[must_use]
    pub fn writes(&self) -> Vec<RecordedWrite> {
        // The lock a child inherits may be held by a thread it does not have.
        if self.process == std::process::id() {
            self.lock().clone()
        } else {
            Vec::new()
        }
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Vec<RecordedWrite>> {
        lock(&self.writes)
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

    #[test]
    fn a_forked_child_reads_no_records_and_touches_no_lock() {
        let records = FakeRecords {
            process: std::process::id() + 1,
            ..FakeRecords::new()
        };
        let child = records.clone();
        let _held = records.lock();
        assert_eq!(in_time(move || child.writes()), []);
    }
}
