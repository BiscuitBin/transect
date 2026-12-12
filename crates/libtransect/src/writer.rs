#[cfg(test)]
use crate::queue::lock;
use crate::{
    Config, Error, LogLevel, LogRecord, Producer, Production,
    claim::Claim,
    maintenance::Maintenance,
    queue::Queue,
    store::{self, Store, StoredRow},
};
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
#[cfg(test)]
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[path = "writer_manifest.rs"]
mod manifest;

#[derive(Default)]
struct Rotation {
    at: Option<Instant>,
}

impl Rotation {
    fn stored(&mut self, now: Instant, age: Duration, sample: impl FnOnce() -> f64) {
        if self.at.is_none() {
            let seconds = age.as_secs_f64() * (0.8 + sample() * 0.4);
            let spread = Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX);
            self.at = now.checked_add(spread);
        }
    }
}

#[derive(Default)]
struct Current {
    number: i64,
    store: Option<Store>,
    rotation: Rotation,
}

struct Work<'a> {
    queue: &'a Queue,
    maintenance: &'a Maintenance,
}

pub(crate) struct Writer {
    pub(crate) claim: Arc<Claim>,
    producer: Producer,
    final_push: bool,
    stopped: AtomicBool,
    config: Config,
    #[cfg(test)]
    pub(crate) faults: Arc<StoreFault>,
}

impl Writer {
    pub(crate) fn new(settings: &Production, config: Config) -> Result<Self, Error> {
        let producer = settings.producer.resolve()?;
        let claim = Arc::new(Claim::create(&settings.root)?);
        Ok(Self {
            claim,
            producer,
            final_push: settings.final_push.unwrap_or(settings.sweep),
            stopped: AtomicBool::new(false),
            config,
            #[cfg(test)]
            faults: Arc::default(),
        })
    }

    pub(crate) fn work(&self, queue: &Queue, maintenance: &Maintenance) {
        let work = Work { queue, maintenance };
        let mut current = Current::default();
        let result = catch_unwind(AssertUnwindSafe(|| self.drain(&work, &mut current)));
        if result.is_err() {
            self.died(queue, maintenance);
        }
        self.seal(&work, &mut current);
    }

    pub(crate) fn died(&self, queue: &Queue, maintenance: &Maintenance) {
        if self.stopped.swap(true, Ordering::Relaxed) {
            return;
        }
        maintenance.while_working(|| {
            queue.stop();
            queue.account(|_| {
                vec![LogRecord {
                    level: LogLevel::Warning,
                    event: "transect.writer.stopped",
                    message: "The data writer stopped unexpectedly.".into(),
                    fields: [("source_run_id".into(), self.claim.id.clone().into())].into(),
                }]
            });
        });
    }

    fn drain(&self, work: &Work<'_>, current: &mut Current) {
        loop {
            if current.rotation.at.is_some_and(|at| at <= Instant::now()) {
                self.seal(work, current);
            }
            let Some(batch) = work.queue.batch_until(current.rotation.at) else {
                continue;
            };
            if batch.is_empty() {
                return;
            }
            let stored = self.store(work, current, &batch).is_ok();
            // Settle the transaction before the size checks touch the filesystem.
            work.maintenance
                .while_working(|| work.queue.complete(stored));
            if stored {
                self.after_batch(work, current);
            }
        }
    }

    fn store(&self, work: &Work<'_>, current: &mut Current, batch: &[StoredRow]) -> io::Result<()> {
        let database = if let Some(open) = &mut current.store {
            open
        } else {
            let number = current
                .number
                .checked_add(1)
                .ok_or_else(|| io::Error::other("file number exhausted"))?;
            current.number = number;
            current.store.insert(self.open(work, number)?)
        };
        #[cfg(test)]
        self.faults.fire()?;
        database.write(batch)?;
        current
            .rotation
            .stored(Instant::now(), self.config.file_max_age, fastrand::f64);
        Ok(())
    }

    fn after_batch(&self, work: &Work<'_>, current: &mut Current) {
        if store::rotation_size(&self.claim.file(current.number))
            >= self.config.file_max_size as u64
        {
            self.seal(work, current);
            return;
        }
        if self.needs_space(work) {
            self.seal(work, current);
        }
    }

    fn seal(&self, work: &Work<'_>, current: &mut Current) {
        let Some(store) = current.store.take() else {
            return;
        };
        let number = current.number;
        current.rotation = Rotation::default();
        let rows = store.inventory();
        let closed = catch_unwind(AssertUnwindSafe(|| {
            #[cfg(test)]
            self.faults.closing(store.test_connection());
            store.close()
        }));
        if closed.is_err() {
            self.died(work.queue, work.maintenance);
        }
        let recovery = if matches!(closed, Ok(Ok(()))) {
            Ok(())
        } else {
            if !work.queue.working() || (work.queue.closing() && !self.final_push) {
                return;
            }
            store::recover_file(&self.claim.file(number))
        };
        self.publish(work, number, rows, recovery);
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
    opening: Option<Hook>,
    storing: Option<Hook>,
    closing: Option<CloseHook>,
}

#[cfg(test)]
impl StoreFault {
    pub(crate) fn after_open(&self, hook: impl FnOnce() -> io::Result<()> + Send + 'static) {
        lock(&self.0).opening = Some(Box::new(hook));
    }
    fn opened(&self, store: Store) -> io::Result<Store> {
        let hook = lock(&self.0).opening.take();
        if let Some(hook) = hook {
            hook()?;
        }
        Ok(store)
    }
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

#[cfg(test)]
#[path = "writer_rotation_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod rotation_tests;

#[cfg(test)]
#[path = "writer_recovery_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod recovery_tests;
