//! A run while it is in force, and how it ends.

use crate::{
    Config, Error, FailureKind, FakeRecords, HostLog, LogPhase, Production, ProductionDiagnostics,
    Role, RunDiagnostics, Table, TableDefinition, TableDiagnostics, WriterStatus,
    counts::{RunCounts, TableCounts, WriterState},
    producer::ProducerInfo,
    push::Destination,
    queue::{QueueReceiver, QueueSender, Row, queue},
    sync::{lock, now_micros},
    wait::{LONGEST, Stopping},
    wire::FRAME_BYTES,
};
use std::{
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};
use tokio::{sync::watch, time::Instant};
use uuid::Uuid;

/// How much sooner than the host the background thread stops, so that its report
/// normally arrives before the host gives up.
const REPORT_MARGIN: Duration = Duration::from_millis(50);

/// The rows that a sender takes from its queue at once, if they have no more bytes than a
/// frame: the rest can still go to another writer.
const ROWS_AT_ONCE: usize = 512;

/// The run in force. It is never changed: a table declared during the run makes a new
/// one that shares everything with the last.
#[derive(Clone, Debug)]
pub(crate) struct InForce {
    pub(crate) counts: Arc<RunCounts>,
    pub(crate) reporter: Arc<Reporter>,
    /// The counters of each table, by the table's number in its confluence.
    tables: Vec<Arc<TableCounts>>,
}

/// Where the run's rows go.
#[derive(Debug)]
pub(crate) enum Reporter {
    Fake(FakeRecords),
    Production(ProductionRun),
}

/// The host's hold on a production run.
#[derive(Debug)]
pub(crate) struct ProductionRun {
    pub(crate) queue: QueueSender,
    state: Arc<WriterState>,
    background: Background,
}

/// What the background thread of a production run is given.
#[derive(Debug)]
pub(crate) struct Work {
    pub(crate) queue: QueueReceiver,
    /// Where the writer puts the rows of senders.
    pub(crate) remote: QueueSender,
    pub(crate) state: Arc<WriterState>,
    pub(crate) destination: Destination,
    /// Whether the end of the run waits for what is left to push.
    pub(crate) final_push: bool,
    pub(crate) stopping: Stopping,
    /// Told once everything is done. Dropping it untold ends the host's wait too.
    pub(crate) finished: mpsc::SyncSender<()>,
}

impl Work {
    /// Waits for rows of this run and takes those that are there, or none once the run is
    /// ending and every row has been taken. Safe to cancel.
    #[expect(
        clippy::integer_division_remainder_used,
        reason = "tokio::select! expands to a `%` by its constant count of branches"
    )]
    pub(crate) async fn next_rows(&mut self) -> Vec<Row> {
        let mut rows = Vec::new();
        tokio::select! {
            biased;
            _ = self.stopping.asked() => {}
            _ = self.queue.take(&mut rows, 1) => {}
        }
        if rows.is_empty() {
            self.queue.close();
            self.queue.take(&mut rows, 1).await;
        }
        // Nothing waits once there is a row here that could be dropped.
        self.queue.fill(&mut rows, ROWS_AT_ONCE, FRAME_BYTES);
        rows
    }
}

impl InForce {
    pub(crate) fn fake(producer: ProducerInfo, log: HostLog) -> Self {
        let counts = Arc::new(RunCounts::new(producer, Some(log)));
        Self::new(counts, Reporter::Fake(FakeRecords::new()))
    }

    /// # Errors
    ///
    /// The first malformed setting. The root folder is not looked at.
    pub(crate) fn production(
        settings: &Production,
        log: HostLog,
        config: &Config,
    ) -> Result<(Self, Work), Error> {
        let producer = settings.producer.resolve(Uuid::now_v7())?;
        let destination = Destination::new(settings, config)?;
        let counts = Arc::new(RunCounts::new(producer, Some(log)));
        let state = Arc::new(WriterState::new(Arc::clone(&counts)));
        let (sender, receiver) = queue(config.queue_capacity, config.queue_byte_limit);
        let (stop, stopping) = watch::channel(None);
        let (finished, report) = mpsc::sync_channel(1);
        let work = Work {
            queue: receiver,
            remote: sender.clone(),
            state: Arc::clone(&state),
            destination,
            final_push: settings.final_push,
            stopping: Stopping(stopping),
            finished,
        };
        let reporter = Reporter::Production(ProductionRun {
            queue: sender,
            state,
            background: Background {
                stop,
                finished: Mutex::new(report),
            },
        });
        Ok((Self::new(counts, reporter), work))
    }

    fn new(counts: Arc<RunCounts>, reporter: Reporter) -> Self {
        Self {
            counts,
            reporter: Arc::new(reporter),
            tables: Vec::new(),
        }
    }

    /// The same run with counters for a table, if that is the next one.
    pub(crate) fn with_table(&self, table: &Table) -> Self {
        let new = self.tables.len() == table.number;
        let open = || TableCounts::new(Arc::clone(&table.definition), Arc::clone(&self.counts));
        let mut run = self.clone();
        run.tables.extend(new.then(open).map(Arc::new));
        run
    }

    pub(crate) fn table(&self, number: usize) -> Option<&Arc<TableCounts>> {
        self.tables.get(number)
    }

    /// Refuses new writes and gives the background thread, if the run has one, at most
    /// `limit` to finish.
    pub(crate) fn close(&self, limit: Duration) {
        self.counts.close();
        if let Reporter::Production(run) = &*self.reporter {
            run.background.stop(limit);
        }
    }

    /// Ends the run whatever is left of it, and returns what a host reads from now on:
    /// a late answer of an abandoned store or push changes no counter in it. No write is
    /// in the middle of being made while this runs.
    pub(crate) fn finish(&self) -> RunDiagnostics {
        self.counts.end();
        let mut last = self.snapshot();
        if let Reporter::Production(run) = &*self.reporter {
            self.settle(&mut last);
            run.state.totals().for_each(|total| self.counts.log(total));
        }
        self.log_totals(&last);
        last
    }

    /// Counts what is left as lost, and everything as settled.
    fn settle(&self, last: &mut RunDiagnostics) {
        for table in &self.tables {
            if let Some(counts) = last.tables.get_mut(&name_of(&table.definition)) {
                lose_the_rest(table, counts);
            }
        }
        last.stored_position = last.last_position;
        last.oldest_queued_age = None;
        if let Some(production) = &mut last.production {
            production.writer_status = WriterStatus::Stopped;
            production.queued_now = 0;
            production.queued_bytes = 0;
        }
    }

    fn log_totals(&self, last: &RunDiagnostics) {
        for table in &self.tables {
            let counts = last.tables.get(&name_of(&table.definition));
            let failures = counts.iter().flat_map(|counts| &counts.failures);
            for (kind, count) in failures.filter(|(_, count)| **count > 0) {
                self.counts
                    .log(table.failure_record(*kind, LogPhase::Total, *count));
            }
        }
    }

    pub(crate) fn snapshot(&self) -> RunDiagnostics {
        let positions = self.counts.positions();
        let age = |observed: i64| {
            let micros = now_micros().saturating_sub(observed);
            Duration::from_micros(u64::try_from(micros).unwrap_or_default())
        };
        RunDiagnostics {
            id: self.counts.producer.run_id,
            last_position: positions.last,
            stored_position: positions.stored,
            confirmed_position: positions.confirmed,
            oldest_queued_age: positions.oldest_queued.map(age),
            last_store_at: positions.last_store_at,
            production: match &*self.reporter {
                Reporter::Fake(_) => None,
                Reporter::Production(run) => Some(run.snapshot(positions.queued)),
            },
            tables: self
                .tables
                .iter()
                .map(|table| (name_of(&table.definition), table.snapshot()))
                .collect(),
        }
    }
}

/// Counts every accepted row that is neither stored nor lost as lost now, wherever it is:
/// on the queue, in a batch, or sent to a writer and not acknowledged.
fn lose_the_rest(table: &TableCounts, counts: &mut TableDiagnostics) {
    let lost = counts.failed(FailureKind::Shutdown);
    let left = counts
        .accepted
        .saturating_sub(counts.stored)
        .saturating_sub(counts.failed(FailureKind::StoreFailed))
        .saturating_sub(lost);
    counts.queued_now = 0;
    counts
        .failures
        .insert(FailureKind::Shutdown, lost.saturating_add(left));
    if lost == 0 && left > 0 {
        let onset = table.failure_record(FailureKind::Shutdown, LogPhase::Onset, 1);
        table.run.log(onset);
    }
}

fn name_of(definition: &TableDefinition) -> (String, String) {
    (definition.namespace.clone(), definition.name.clone())
}

impl ProductionRun {
    fn snapshot(&self, queued: u64) -> ProductionDiagnostics {
        let role = self.state.role();
        let capacity = self.queue.capacity();
        ProductionDiagnostics {
            role,
            writer_status: if self.queue.is_abandoned() {
                WriterStatus::Stopped
            } else if self.state.store_failing() {
                WriterStatus::Failing
            } else {
                WriterStatus::Running
            },
            // A row leaves the channel a moment before it leaves this count.
            queued_now: queued.min(u64::try_from(capacity).unwrap_or(u64::MAX)),
            queue_capacity: capacity,
            queued_bytes: self.queue.bytes(),
            queue_byte_limit: self.queue.byte_limit(),
            files: (role != Role::Sender).then(|| self.state.files()),
        }
    }
}

/// The host's side of the background thread. Nothing here joins it.
#[derive(Debug)]
struct Background {
    stop: watch::Sender<Option<Instant>>,
    /// In a mutex only because every host thread shares the run.
    finished: Mutex<mpsc::Receiver<()>>,
}

impl Background {
    /// Asks the thread to finish and waits at most `limit` for it to say that it has.
    fn stop(&self, limit: Duration) {
        let limit = limit.min(LONGEST);
        let sooner = Instant::now() + limit.saturating_sub(REPORT_MARGIN);
        self.stop.send_replace(Some(sooner));
        // Late, or dead: the run ends without it either way.
        let _ = lock(&self.finished).recv_timeout(limit);
    }
}
