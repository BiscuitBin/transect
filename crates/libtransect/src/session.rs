use crate::{
    Config, LogSink, RecordedWrite,
    queue::{Queue, lock},
};
use std::sync::{
    Arc, Mutex, MutexGuard,
    atomic::{AtomicBool, Ordering},
};

/// Records belonging to one fake run. A host can keep this handle after the run ends.
///
/// ```
/// use libtransect::{Config, Confluence, TableDefinition, WriteOutcome};
/// let c = Confluence::new(Config::default())?;
/// let t = c.declare(TableDefinition::time_series("app", "tick", vec![]))?;
/// let run = c.establish_fake(None)?;
/// let records = run.fake_records().unwrap();
/// assert_eq!(c.get_client().write(&t, Default::default()), WriteOutcome::Accepted);
/// run.end()?;
/// assert_eq!(records.snapshot()[0].outcome, WriteOutcome::Accepted);
/// # Ok::<(), libtransect::Error>(())
/// ```
#[derive(Clone)]
pub struct FakeRecords {
    rows: Arc<Mutex<Vec<Arc<RecordedWrite>>>>,
    origin: u32,
}

impl std::fmt::Debug for FakeRecords {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FakeRecords").finish_non_exhaustive()
    }
}

impl FakeRecords {
    /// Copy the recorded writes in order. An inherited handle has no child records.
    #[must_use]
    pub fn snapshot(&self) -> Vec<RecordedWrite> {
        if self.origin == std::process::id() {
            // Release the write-side lock before cloning the variable-size payloads.
            let rows = self.lock().clone();
            rows.iter().map(|row| row.as_ref().clone()).collect()
        } else {
            Vec::new()
        }
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Vec<Arc<RecordedWrite>>> {
        lock(&self.rows)
    }
}

pub(crate) struct Session {
    pub(crate) id: String,
    pub(crate) queue: Queue,
    pub(crate) records: Option<FakeRecords>,
    ended: AtomicBool,
    pub(crate) maintenance: Option<Arc<crate::maintenance::Maintenance>>,
}
impl Session {
    pub(crate) fn new(
        config: &Config,
        sink: Arc<dyn LogSink>,
        id: String,
        maintenance: Option<Arc<crate::maintenance::Maintenance>>,
    ) -> Arc<Self> {
        let fake = maintenance.is_none();
        Arc::new(Self {
            maintenance,
            queue: Queue::new(config, id.clone(), fake, sink),
            id,
            records: fake.then(|| FakeRecords {
                rows: Arc::default(),
                origin: std::process::id(),
            }),
            ended: AtomicBool::new(false),
        })
    }
    pub(crate) fn snapshot(&self) -> crate::RunSnapshot {
        let mut snapshot = self.queue.snapshot();
        if let Some(prod) = &mut snapshot.production
            && let Some(size) = self.maintenance.as_ref().and_then(|m| m.local_bytes())
        {
            prod.local_database_size = size;
        }
        snapshot
    }
    pub(crate) fn ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }
    pub(crate) fn finish(&self) {
        // Complete accepted fake writes and their records as one transition.
        let _records = self.records.as_ref().map(FakeRecords::lock);
        self.queue.finish();
        self.ended.store(true, Ordering::Release);
    }
}
