use crate::{
    FailureKind, FakeRecords, RecordedWrite, Table, Tenant, WriteValues,
    confluence::{Latest, Shared},
    counts::{Phase, TableCounts},
    row::{Prepared, prepare},
    run::{InForce, Reporter},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
};
use uuid::Uuid;

/// What became of one write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WriteOutcome {
    /// The row was taken.
    Accepted,
    /// The row does not fit its table, or a tenant level is not text.
    RejectedInvalid,
    /// The row has more bytes than [`Config::max_row_size`](crate::Config::max_row_size).
    RejectedOversize,
    /// The queue had no room.
    RejectedQueueFull,
    /// No run was in force.
    DiscardedNotEstablished,
    /// The run was ending.
    DiscardedClosing,
    /// The handle was closed.
    DiscardedClientClosed,
    /// The table is not one of the handle's confluence.
    DiscardedForeignTable,
    /// The data writer had stopped.
    DiscardedWriterStopped,
}

impl WriteOutcome {
    /// The name in the host's own language.
    ///
    /// ```
    /// assert_eq!(libtransect::WriteOutcome::RejectedQueueFull.name(), "rejected_queue_full");
    /// ```
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::RejectedInvalid => "rejected_invalid",
            Self::RejectedOversize => "rejected_oversize",
            Self::RejectedQueueFull => "rejected_queue_full",
            Self::DiscardedNotEstablished => "discarded_not_established",
            Self::DiscardedClosing => "discarded_closing",
            Self::DiscardedClientClosed => "discarded_client_closed",
            Self::DiscardedForeignTable => "discarded_foreign_table",
            Self::DiscardedWriterStopped => "discarded_writer_stopped",
        }
    }
}

/// A handle for one unit of work. It binds a tenant and holds no rows. Use it only in
/// the thread or the task that opened it.
#[derive(Debug)]
pub struct Client {
    shared: Arc<Shared>,
    tenant: Option<Tenant>,
    closed: AtomicBool,
}

/// Where a fake run kept a write: the run's id, and the index in its records.
pub type RecordPlace = (Uuid, usize);

impl Client {
    pub(crate) const fn new(shared: Arc<Shared>, tenant: Option<Tenant>) -> Self {
        Self {
            shared,
            tenant,
            closed: AtomicBool::new(false),
        }
    }

    /// Ends the handle's block: every later write through it is discarded and counted.
    ///
    /// ```
    /// use libtransect::{Config, Confluence, TableDefinition, WriteOutcome, WriteValues};
    /// let confluence = Confluence::new(Config::default())?;
    /// let table = confluence.declare(TableDefinition::time_series("app", "ticks", vec![]))?;
    /// let client = confluence.get_client(None);
    /// client.close();
    /// let outcome = client.write(&table, WriteValues::Row([].into()), None);
    /// assert_eq!(outcome, WriteOutcome::DiscardedClientClosed);
    /// # Ok::<(), libtransect::Error>(())
    /// ```
    pub fn close(&self) {
        self.closed.store(true, Relaxed);
    }

    /// The confluence's [`Config::max_row_size`](crate::Config::max_row_size), for a host
    /// that counts what it converts: see [`JsonText::longer_than`](crate::JsonText::longer_than).
    ///
    /// ```
    /// use libtransect::{Config, Confluence};
    /// let client = Confluence::new(Config::default())?.get_client(None);
    /// assert_eq!(client.max_row_size(), 256 * 1024);
    /// # Ok::<(), libtransect::Error>(())
    /// ```
    #[must_use]
    pub fn max_row_size(&self) -> usize {
        self.shared.config.max_row_size
    }

    /// Offers one row, without waiting for it to be stored. Exactly one outcome applies
    /// and is counted once. A tenant given here replaces the handle's whole tenant for
    /// this write.
    #[must_use = "the outcome says whether the row was taken"]
    pub fn write(
        &self,
        table: &Table,
        values: WriteValues,
        tenant: Option<&Tenant>,
    ) -> WriteOutcome {
        self.write_recorded(Some(table), values, tenant).0
    }

    /// The same for a host that may have been given something that is not a table, which
    /// is counted as a foreign one, and that wants to know where a fake run kept the
    /// write. A write to no table is counted and not kept.
    ///
    /// ```
    /// use libtransect::{Config, Confluence, WriteOutcome, WriteValues};
    /// let confluence = Confluence::new(Config::default())?;
    /// let _run = confluence.establish_fake()?;
    /// let client = confluence.get_client(None);
    /// let written = client.write_recorded(None, WriteValues::Invalid, None);
    /// assert_eq!(written, (WriteOutcome::DiscardedForeignTable, None));
    /// # Ok::<(), libtransect::Error>(())
    /// ```
    #[must_use = "the outcome says whether the row was taken"]
    pub fn write_recorded(
        &self,
        table: Option<&Table>,
        values: WriteValues,
        tenant: Option<&Tenant>,
    ) -> (WriteOutcome, Option<RecordPlace>) {
        let write = Write {
            client: self,
            table,
            tenant,
        };
        // Held until the write is counted, so that a run never ends in the middle of
        // one. A forked child has none.
        let latest = self.shared.read_latest();
        let (outcome, place) = match latest.as_deref().and_then(Latest::in_force) {
            None => (write.without_run(), None),
            Some(run) => match &*run.reporter {
                Reporter::Fake(records) => write.keep(run, records, values),
                Reporter::Production(production) => {
                    let outcome = match write.judge(run, values) {
                        Ok((table, prepared)) => production.queue.offer(table, prepared),
                        Err(outcome) => outcome,
                    };
                    (outcome, None)
                }
            },
        };
        self.shared.discards_of(latest.is_none()).count(outcome);
        (outcome, place)
    }
}

/// One write, without its values.
struct Write<'a> {
    client: &'a Client,
    table: Option<&'a Table>,
    tenant: Option<&'a Tenant>,
}

impl Write<'_> {
    fn without_run(&self) -> WriteOutcome {
        if self.client.closed.load(Relaxed) {
            WriteOutcome::DiscardedClientClosed
        } else {
            WriteOutcome::DiscardedNotEstablished
        }
    }

    /// Everything that can refuse a write before a reporter does, in order. A refusal
    /// that is the table's own is counted in it.
    fn judge<'run>(
        &self,
        run: &'run InForce,
        values: WriteValues,
    ) -> Result<(&'run Arc<TableCounts>, Prepared), WriteOutcome> {
        if self.client.closed.load(Relaxed) {
            return Err(WriteOutcome::DiscardedClientClosed);
        }
        if run.counts.phase() != Phase::InForce {
            return Err(WriteOutcome::DiscardedClosing);
        }
        let shared = &self.client.shared;
        let counts = self
            .table
            .and_then(|table| shared.number_of(table))
            .and_then(|number| run.table(number))
            .ok_or(WriteOutcome::DiscardedForeignTable)?;
        let bound = self.client.tenant.as_ref();
        let max_size = shared.config.max_row_size;
        prepare(&counts.definition, values, bound, self.tenant, max_size)
            .map(|prepared| (counts, prepared))
            .inspect_err(|outcome| {
                let oversize = *outcome == WriteOutcome::RejectedOversize;
                let kind = if oversize {
                    FailureKind::Oversize
                } else {
                    FailureKind::Invalid
                };
                counts.fail(kind, 1);
            })
    }

    /// Makes the write on a fake run, and keeps it if it names a table.
    fn keep(
        &self,
        run: &InForce,
        records: &FakeRecords,
        values: WriteValues,
    ) -> (WriteOutcome, Option<RecordPlace>) {
        // Held for the whole write, so that the records are in the order of the writes.
        let mut records = records.lock();
        let judged = self.judge(run, values).map(|(counts, prepared)| {
            counts.accept(prepared.attribution, prepared.tenant_dropped);
            prepared
        });
        let outcome = judged.as_ref().err().copied();
        let place = self.table.map(|table| {
            records.push(RecordedWrite::new(&table.definition, judged));
            (run.counts.producer.run_id, records.len().saturating_sub(1))
        });
        (outcome.unwrap_or(WriteOutcome::Accepted), place)
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;

    #[test]
    fn an_outcome_has_the_name_the_host_reads() {
        for (outcome, name) in [
            (WriteOutcome::Accepted, "accepted"),
            (WriteOutcome::RejectedInvalid, "rejected_invalid"),
            (WriteOutcome::RejectedOversize, "rejected_oversize"),
            (WriteOutcome::RejectedQueueFull, "rejected_queue_full"),
            (
                WriteOutcome::DiscardedNotEstablished,
                "discarded_not_established",
            ),
            (WriteOutcome::DiscardedClosing, "discarded_closing"),
            (
                WriteOutcome::DiscardedClientClosed,
                "discarded_client_closed",
            ),
            (
                WriteOutcome::DiscardedForeignTable,
                "discarded_foreign_table",
            ),
            (
                WriteOutcome::DiscardedWriterStopped,
                "discarded_writer_stopped",
            ),
        ] {
            assert_eq!(outcome.name(), name);
        }
    }
}
