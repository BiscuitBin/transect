use crate::{
    Config, Error, Producer, Production,
    claim::Claim,
    push::Endpoint,
    queue::{Queue, Shutdown, lock},
    store::{FileRows, Store, StoredRow},
};
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, Mutex};

#[path = "writer_file.rs"]
mod file;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum FileState {
    Absent,
    Open,
    Closed,
    NeedsRecovery,
    Pushing,
    Deleted,
}

pub(crate) struct Writer {
    pub(crate) claim: Arc<Claim>,
    producer: Producer,
    endpoint: Endpoint,
    final_push: bool,
    config: Config,
    file_state: Mutex<FileState>,
    #[cfg(test)]
    pub(crate) faults: Arc<StoreFault>,
}

impl Writer {
    pub(crate) fn new(settings: &Production, config: Config) -> Result<Self, Error> {
        let endpoint = Endpoint::parse(&settings.endpoint).map_err(Error::Endpoint)?;
        let producer = settings.producer.resolve()?;
        let claim = Arc::new(Claim::create(&settings.root)?);
        Ok(Self {
            claim,
            producer,
            endpoint,
            final_push: settings.final_push.unwrap_or(settings.sweep),
            config,
            file_state: Mutex::new(FileState::Absent),
            #[cfg(test)]
            faults: Arc::default(),
        })
    }

    pub(crate) fn work(&self, queue: &Queue) -> io::Result<()> {
        let file = self.claim.first_file();
        let db = self.drain(queue, &file);
        let inventory = db.map(|db| self.seal(queue, &file, db));
        // After a writer death the file is already sealed. The guard still owns
        // the run and can request final hand-over when the host ends it.
        let limit = queue.wait_for_shutdown();
        self.finish_file(queue, &file, limit, inventory.as_ref());
        self.release_location(limit)
    }

    fn release_location(&self, limit: Shutdown) -> io::Result<()> {
        if limit.remaining().is_zero() {
            return Ok(());
        }
        self.claim.remove_empty()
    }

    fn drain(&self, queue: &Queue, file: &Path) -> Option<Store> {
        let mut db = None;
        let result = catch_unwind(AssertUnwindSafe(|| {
            self.store_batches(queue, file, &mut db);
        }));
        if result.is_err() {
            queue.stop();
        }
        db
    }

    fn store_batches(&self, queue: &Queue, file: &Path, db: &mut Option<Store>) {
        let batches = std::iter::repeat_with(|| queue.batch()).take_while(|b| !b.is_empty());
        for batch in batches {
            let wrote = self.store(queue, file, db, &batch);
            // Settle the transaction before touching the filesystem for diagnostics.
            queue.complete(wrote.is_ok());
            Self::measure_size(queue, file);
        }
    }

    fn seal(&self, queue: &Queue, file: &Path, db: Store) -> FileRows {
        let rows = db.inventory();
        #[cfg(test)]
        self.faults.closing(db.test_connection());
        *lock(&self.file_state) = match db.close() {
            Ok(()) => FileState::Closed,
            // The connection has been dropped. A WAL left by the failed
            // CHECKPOINT will be recovered under this claim before hand-over.
            Err(_) => FileState::NeedsRecovery,
        };
        Self::measure_size(queue, file);
        rows
    }

    fn store(
        &self,
        queue: &Queue,
        path: &Path,
        db: &mut Option<Store>,
        rows: &[StoredRow],
    ) -> io::Result<()> {
        let open = if let Some(open) = db {
            open
        } else {
            db.insert(self.open(queue, path)?)
        };
        #[cfg(test)]
        self.faults.fire()?;
        open.write(rows)
    }

    fn open(&self, queue: &Queue, path: &Path) -> io::Result<Store> {
        let open = Store::open(path, &self.claim.id, 1, &self.producer)?;
        *lock(&self.file_state) = FileState::Open;
        Self::measure_size(queue, path);
        Ok(open)
    }
}

#[cfg(test)]
type Hook = Box<dyn FnOnce() -> io::Result<()> + Send>;

#[cfg(test)]
type CloseHook = Box<dyn FnOnce(&duckdb::Connection) + Send>;

#[cfg(test)]
#[derive(Default)]
pub(crate) struct StoreFault(Mutex<Hooks>);

#[cfg(test)]
#[derive(Default)]
struct Hooks {
    storing: Option<Hook>,
    closing: Option<CloseHook>,
}

#[cfg(test)]
impl StoreFault {
    pub(crate) fn inject(&self, hook: impl FnOnce() -> io::Result<()> + Send + 'static) {
        lock(&self.0).storing = Some(Box::new(hook));
    }
    pub(crate) fn before_close(&self, hook: impl FnOnce(&duckdb::Connection) + Send + 'static) {
        lock(&self.0).closing = Some(Box::new(hook));
    }
    fn closing(&self, db: &duckdb::Connection) {
        let hook = lock(&self.0).closing.take();
        if let Some(hook) = hook {
            hook(db);
        }
    }
    fn fire(&self) -> io::Result<()> {
        let hook = lock(&self.0).storing.take();
        hook.map_or(Ok(()), |f| f())
    }
}

#[cfg(test)]
#[path = "writer_fault_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod fault_tests;
