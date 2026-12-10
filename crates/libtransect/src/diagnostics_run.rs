//! Count each transition under the run's queue lock. Records returned here
//! are handed to the host by the log dispatcher.

use super::{FailureKind, ProductionDiagnostics, PushStatus, RunSnapshot, TableCounters};
use crate::{LogLevel, LogRecord, TableDefinition};
use std::collections::BTreeMap;

pub(crate) struct RunStats {
    pub(crate) snapshot: RunSnapshot,
    episodes: Vec<((String, String), FailureKind)>,
    failed_deletes: u64,
    reported: bool,
}

impl RunStats {
    pub(crate) fn new(id: String, capacity: Option<usize>) -> Self {
        Self {
            snapshot: RunSnapshot {
                run_id: id,
                production: capacity.map(|queue_capacity| ProductionDiagnostics {
                    queue_capacity,
                    ..ProductionDiagnostics::default()
                }),
                ..RunSnapshot::default()
            },
            episodes: Vec::new(),
            failed_deletes: 0,
            reported: false,
        }
    }

    pub(crate) fn table_mut(&mut self, table: &TableDefinition) -> &mut TableCounters {
        self.snapshot
            .tables
            .entry((table.namespace.clone(), table.name.clone()))
            .or_default()
    }

    pub(crate) fn open_table(&mut self, table: &TableDefinition) {
        self.table_mut(table);
    }

    pub(crate) fn accepted(
        &mut self,
        table: &TableDefinition,
        unattributed: bool,
        dropped: bool,
    ) -> Option<LogRecord> {
        let counts = self.table_mut(table);
        counts.accepted = counts.accepted.saturating_add(1);
        counts.unattributed = counts.unattributed.saturating_add(unattributed.into());
        if dropped {
            return self.failure(table, FailureKind::TenantDropped, 1);
        }
        None
    }

    pub(crate) fn failure(
        &mut self,
        table: &TableDefinition,
        kind: FailureKind,
        count: u64,
    ) -> Option<LogRecord> {
        let counter = self.table_mut(table).failures.counter(kind);
        let first = increment(counter, count);
        first.then(|| self.onset((&table.namespace, &table.name), kind))
    }

    pub(crate) fn deleted_rows(
        &mut self,
        table: &(String, String),
        count: u64,
        refused: bool,
    ) -> Option<LogRecord> {
        let counters = self.snapshot.tables.get_mut(table)?;
        if !refused {
            counters.purged = counters.purged.saturating_add(count);
            return None;
        }
        increment(&mut counters.failures.lost_after_store, count)
            .then(|| self.onset((&table.0, &table.1), FailureKind::AfterStore))
    }

    pub(crate) const fn set_size(&mut self, bytes: u64) {
        if let Some(prod) = &mut self.snapshot.production {
            prod.local_database_size = bytes;
        }
    }

    pub(crate) fn push_failed(&mut self) -> Option<LogRecord> {
        let prod = self.snapshot.production.as_mut()?;
        prod.push_status = PushStatus::Failing;
        increment(&mut prod.push_failures, 1)
            .then(|| self.file_log(FileFailure::Push, Phase::Onset, 1))
    }

    pub(crate) fn delete_failed(&mut self) -> Option<LogRecord> {
        increment(&mut self.failed_deletes, 1)
            .then(|| self.file_log(FileFailure::Delete, Phase::Onset, 1))
    }

    pub(crate) fn confirmed(&mut self, position: i64, now: i64) {
        if let Some(prod) = &mut self.snapshot.production {
            prod.push_status = PushStatus::Ok;
            prod.last_push_at = Some(now);
            self.snapshot.confirmed_position = self.snapshot.confirmed_position.max(position);
        }
    }

    pub(crate) const fn refused(&mut self) {
        if let Some(prod) = &mut self.snapshot.production {
            prod.push_status = PushStatus::Ok;
        }
    }

    pub(crate) fn finish(&mut self) -> Vec<LogRecord> {
        if std::mem::replace(&mut self.reported, true) {
            return Vec::new();
        }
        // Healthy tables cause no work at shutdown. The public counter is
        // also the episode count, so a batched loss needs only one update.
        let mut records = Vec::with_capacity(self.episodes.len());
        for (key, kind) in self.episodes.drain(..) {
            if let Some(table) = self.snapshot.tables.get_mut(&key) {
                let count = *table.failures.counter(kind);
                records.push(table_log((&key.0, &key.1), kind, Phase::Total, count));
            }
        }
        if let Some(prod) = &self.snapshot.production
            && prod.push_failures > 0
        {
            records.push(self.file_log(FileFailure::Push, Phase::Total, prod.push_failures));
        }
        if self.failed_deletes > 0 {
            records.push(self.file_log(FileFailure::Delete, Phase::Total, self.failed_deletes));
        }
        records
    }

    fn onset(&mut self, table: (&str, &str), kind: FailureKind) -> LogRecord {
        self.episodes
            .push(((table.0.to_owned(), table.1.to_owned()), kind));
        table_log(table, kind, Phase::Onset, 1)
    }

    fn file_log(&self, failure: FileFailure, phase: Phase, count: u64) -> LogRecord {
        let (event, what) = match failure {
            FileFailure::Push => ("transect.push.failed", "Failed pushes"),
            FileFailure::Delete => ("transect.delete.failed", "Failed file deletions"),
        };
        LogRecord {
            level: LogLevel::Warning,
            event,
            message: format!("{what} ({} count {count})", phase.name()),
            fields: BTreeMap::from([
                ("source_run_id".into(), self.snapshot.run_id.clone().into()),
                ("phase".into(), phase.name().into()),
                ("count".into(), count.into()),
            ]),
        }
    }
}

const fn increment(counter: &mut u64, count: u64) -> bool {
    let first = *counter == 0 && count != 0;
    *counter = counter.saturating_add(count);
    first
}

#[derive(Clone, Copy)]
enum Phase {
    Onset,
    Total,
}

impl Phase {
    const fn name(self) -> &'static str {
        match self {
            Self::Onset => "onset",
            Self::Total => "total",
        }
    }
}

#[derive(Clone, Copy)]
enum FileFailure {
    Push,
    Delete,
}

fn table_log(
    (namespace, name): (&str, &str),
    kind: FailureKind,
    phase: Phase,
    count: u64,
) -> LogRecord {
    let event = match phase {
        Phase::Onset => "transect.loss.onset",
        Phase::Total => "transect.loss.total",
    };
    let kind = kind.name();
    LogRecord {
        level: LogLevel::Warning,
        event,
        message: format!("{namespace}.{name} {kind} ({} count {count})", phase.name()),
        fields: BTreeMap::from([
            ("namespace".into(), namespace.into()),
            ("name".into(), name.into()),
            ("kind".into(), kind.into()),
            ("phase".into(), phase.name().into()),
            ("count".into(), count.into()),
        ]),
    }
}
