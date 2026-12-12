use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use crate::{
    Config, Diagnostics, DiscardCounters, Error, LogSink, Production, RecordedWrite, Run,
    TableDefinition, TenantPath, WriteValues, logging::Silent, push_line::Line, queue::lock,
    session::Session,
};

static FORK_CHILD: AtomicBool = AtomicBool::new(false);

/// Notify the core from the host's after-fork child callback. A fresh confluence in
/// this process can establish a fake run. Production requires a fresh process image.
pub fn after_fork_in_child() {
    FORK_CHILD.store(true, Ordering::Release);
}

#[derive(Default)]
struct Discards {
    pid: AtomicI64,
    absent: AtomicU64,
    closing: AtomicU64,
    closed: AtomicU64,
    foreign: AtomicU64,
}

impl Discards {
    // A child can itself fork while another thread is using these counters.
    // A negative pid identifies the process resetting them. An inherited
    // reset belongs to a vanished process and can be taken over immediately.
    fn in_process(&self, pid: u32) -> &Self {
        let pid = i64::from(pid);
        loop {
            let seen = self.pid.load(Ordering::Acquire);
            if seen == pid {
                return self;
            }
            if seen == -pid {
                std::hint::spin_loop();
                continue;
            }
            if self
                .pid
                .compare_exchange(seen, -pid, Ordering::AcqRel, Ordering::Relaxed)
                .is_err()
            {
                continue;
            }
            for counter in [&self.absent, &self.closing, &self.closed, &self.foreign] {
                counter.store(0, Ordering::Relaxed);
            }
            self.pid.store(pid, Ordering::Release);
            return self;
        }
    }

    fn count(&self, outcome: WriteOutcome) {
        let counter = match outcome {
            WriteOutcome::DiscardedNotEstablished => &self.absent,
            WriteOutcome::DiscardedClosing => &self.closing,
            WriteOutcome::DiscardedClientClosed => &self.closed,
            WriteOutcome::DiscardedForeignTable => &self.foreign,
            _ => return,
        };
        counter.fetch_add(1, Ordering::Relaxed);
    }

    fn snapshot(&self) -> DiscardCounters {
        DiscardCounters {
            discarded_not_established: self.absent.load(Ordering::Relaxed),
            discarded_closing: self.closing.load(Ordering::Relaxed),
            discarded_client_closed: self.closed.load(Ordering::Relaxed),
            discarded_foreign_table: self.foreign.load(Ordering::Relaxed),
        }
    }
}

#[derive(Default)]
struct Registry {
    tables: BTreeMap<(String, String), Arc<TableDefinition>>,
    latest: Option<Arc<Session>>,
}

struct Shared {
    registry: Mutex<Registry>,
    establishing: Mutex<()>,
    config: Config,
    origin: u32,
    discards: Discards,
    sink: Arc<dyn LogSink>,
}

impl Shared {
    fn inherited(&self) -> bool {
        self.origin != std::process::id()
    }

    fn current(&self) -> Option<Arc<Session>> {
        lock(&self.registry)
            .latest
            .as_ref()
            .filter(|s| !s.ended())
            .cloned()
    }

    fn begin(&self, production: bool) -> Result<MutexGuard<'_, ()>, Error> {
        if self.inherited() || (production && FORK_CHILD.load(Ordering::Acquire)) {
            return Err(Error::Inherited);
        }
        // Serialise startup only. A failed concurrent attempt leaves the next one free to start.
        let guard = lock(&self.establishing);
        if self.current().is_some() {
            return Err(Error::AlreadyEstablished);
        }
        Ok(guard)
    }

    fn attach(&self, session: &Arc<Session>) {
        let mut registry = lock(&self.registry);
        for table in registry.tables.values() {
            session.queue.open_table(table);
        }
        let previous = registry.latest.replace(Arc::clone(session));
        drop(registry);
        drop(previous);
    }
}

/// Shared declaration and run registry. Handles follow the current run.
///
/// ```
/// use libtransect::{Config, Confluence, TableDefinition, WriteOutcome};
/// let c = Confluence::new(Config::default())?;
/// let table = c.declare(TableDefinition::time_series("jobs","heartbeat",vec![]))?;
/// assert_eq!(c.get_client().write(&table, Default::default()), WriteOutcome::DiscardedNotEstablished);
/// # Ok::<(), libtransect::Error>(())
/// ```
#[derive(Clone)]
pub struct Confluence(Arc<Shared>);

impl fmt::Debug for Confluence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Confluence")
            .field("config", &self.0.config)
            .finish_non_exhaustive()
    }
}

impl Confluence {
    /// Create an inert confluence with the given limits.
    ///
    /// # Errors
    /// Returns a configuration error when limits are inconsistent.
    pub fn new(config: Config) -> Result<Self, Error> {
        Self::with_sink(config, Arc::new(Silent))
    }

    /// Create a confluence with a host-provided structured log sink.
    ///
    /// # Errors
    /// Returns a configuration error when limits are inconsistent.
    pub fn with_sink(config: Config, sink: Arc<dyn LogSink>) -> Result<Self, Error> {
        config.validate()?;
        Ok(Self(Arc::new(Shared {
            registry: Mutex::default(),
            establishing: Mutex::default(),
            config,
            origin: std::process::id(),
            discards: Discards::default(),
            sink,
        })))
    }

    /// Declare a table or retrieve its existing identical definition.
    ///
    /// # Errors
    /// Reports an invalid declaration or conflicting use of a table name.
    pub fn declare(&self, mut definition: TableDefinition) -> Result<Table, Error> {
        definition.validate()?;
        definition.columns.sort_by(|a, b| a.name.cmp(&b.name));
        definition.key.sort();
        let key = (definition.namespace.clone(), definition.name.clone());
        // A lock held by a vanished parent thread can never become available in a child.
        let mut registry = if self.0.inherited() {
            self.0.registry.try_lock().map_err(|_| Error::Inherited)?
        } else {
            lock(&self.0.registry)
        };
        let definition = match registry.tables.entry(key) {
            std::collections::btree_map::Entry::Vacant(v) => {
                Arc::clone(v.insert(Arc::new(definition)))
            }
            std::collections::btree_map::Entry::Occupied(o) if **o.get() == definition => {
                Arc::clone(o.get())
            }
            std::collections::btree_map::Entry::Occupied(_) => {
                return Err(Error::Declaration("conflicting definition"));
            }
        };
        if !self.0.inherited()
            && let Some(s) = registry.latest.as_ref().filter(|s| !s.ended())
        {
            s.queue.open_table(&definition);
        }
        Ok(Table {
            definition,
            owner: Arc::downgrade(&self.0),
        })
    }

    /// Establish a production run under an exclusive location claim.
    ///
    /// # Errors
    /// Reports invalid settings, another run in force, a fork, or a storage or thread error.
    pub fn establish(&self, settings: &Production) -> Result<Run, Error> {
        #[cfg(not(test))]
        let line = Line::process;
        #[cfg(test)]
        let line = Arc::default;
        self.establish_on(settings, line)
    }

    // Check for a fork before touching the process's lazy push coordinator.
    pub(crate) fn establish_on(
        &self,
        settings: &Production,
        line: impl FnOnce() -> Arc<Line>,
    ) -> Result<Run, Error> {
        let _starting = self.0.begin(true)?;
        let run = Run::start(&self.0.config, Arc::clone(&self.0.sink), settings, line())?;
        self.0.attach(&run.session);
        Ok(run)
    }

    /// Establish an in-memory fake run. Pass `None` for production settings.
    ///
    /// # Errors
    /// A fake refuses production settings, another run in force, or an inherited confluence.
    pub fn establish_fake(&self, production: Option<&Production>) -> Result<Run, Error> {
        let _starting = self.0.begin(false)?;
        if production.is_some() {
            return Err(Error::FakeSettings);
        }
        let run = Run::fake(&self.0.config, Arc::clone(&self.0.sink));
        self.0.attach(&run.session);
        Ok(run)
    }

    /// Open an unbound handle for writes to this confluence.
    #[must_use]
    pub fn get_client(&self) -> Client {
        Client {
            confluence: self.clone(),
            closed: false,
            tenant: None,
        }
    }

    /// Open a handle with a tenant path shared by its writes.
    #[must_use]
    pub fn get_client_with_tenant(&self, tenant: TenantPath) -> Client {
        Client {
            tenant: Some(tenant),
            ..self.get_client()
        }
    }

    /// Read lifetime discards and the most recent run's counters.
    #[must_use]
    pub fn diagnostics(&self) -> Diagnostics {
        if self.0.inherited() {
            return Diagnostics {
                discards: self.0.discards.in_process(std::process::id()).snapshot(),
                run: None,
            };
        }
        let latest = lock(&self.0.registry).latest.clone();
        Diagnostics {
            discards: self.0.discards.snapshot(),
            run: latest.map(|s| s.snapshot()),
        }
    }
}

/// A declared table associated with exactly one confluence.
#[derive(Debug, Clone)]
pub struct Table {
    pub(crate) definition: Arc<TableDefinition>,
    owner: Weak<Shared>,
}

impl Table {
    /// The canonical definition shared by every identical declaration.
    #[must_use]
    pub fn definition(&self) -> &TableDefinition {
        &self.definition
    }
}

/// How the core handled one attempted write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WriteOutcome {
    /// The run accepted the row.
    Accepted,
    /// Names, types, tenancy or required values failed validation.
    RejectedInvalid,
    /// The row exceeded the configured maximum value bytes.
    RejectedOversize,
    /// The arriving table already held the most queued rows or bytes for an exceeded limit.
    RejectedQueueFull,
    /// This confluence has no production or fake run in force.
    DiscardedNotEstablished,
    /// The run is draining.
    DiscardedClosing,
    /// The handle has been closed.
    DiscardedClientClosed,
    /// The table belongs to another confluence.
    DiscardedForeignTable,
    /// The writer has stopped.
    DiscardedWriterStopped,
}

/// A handle for application writes. Use it on the thread or task that opened it.
#[derive(Debug)]
pub struct Client {
    confluence: Confluence,
    closed: bool,
    tenant: Option<TenantPath>,
}
impl Client {
    /// Stop accepting writes through this handle.
    pub const fn close(&mut self) {
        self.closed = true;
    }

    /// Supply a time series row with the handle's bound tenant.
    #[must_use]
    pub fn write(&self, table: &Table, values: crate::RowValues) -> WriteOutcome {
        self.write_with(table, WriteValues::TimeSeries(values), None)
    }

    /// Supply row arguments and an optional whole-path tenant override.
    #[must_use]
    pub fn write_with(
        &self,
        table: &Table,
        values: WriteValues,
        tenant: Option<&TenantPath>,
    ) -> WriteOutcome {
        self.dispatch(Some(table), values, tenant).0
    }

    /// Count an attempted host write whose table argument was not a table.
    /// A fake run records this discard with an absent table.
    ///
    /// ```
    /// use libtransect::{Config, Confluence, WriteOutcome};
    /// let c = Confluence::new(Config::default())?;
    /// let run = c.establish_fake(None)?;
    /// assert_eq!(c.get_client().write_without_table(), WriteOutcome::DiscardedForeignTable);
    /// assert!(run.fake_records().unwrap().snapshot()[0].table.is_none());
    /// # Ok::<(), libtransect::Error>(())
    /// ```
    #[must_use]
    pub fn write_without_table(&self) -> WriteOutcome {
        self.dispatch(None, WriteValues::Invalid, None).0
    }

    /// Submit a host write and identify its record if a fake reporter captured it.
    /// The run id and zero-based index let the binding attach host arguments
    /// that cannot be represented in Rust, even when writes occur concurrently.
    ///
    /// ```
    /// use libtransect::{Config, Confluence, WriteOutcome, WriteValues};
    /// let c = Confluence::new(Config::default())?;
    /// let run = c.establish_fake(None)?;
    /// let (outcome, receipt) = c.get_client().write_for_host(None, WriteValues::Invalid, None);
    /// assert_eq!(outcome, WriteOutcome::DiscardedForeignTable);
    /// assert_eq!(receipt, Some((run.id().to_owned(), 0)));
    /// # Ok::<(), libtransect::Error>(())
    /// ```
    #[must_use]
    pub fn write_for_host(
        &self,
        table: Option<&Table>,
        values: WriteValues,
        tenant: Option<&TenantPath>,
    ) -> (WriteOutcome, Option<(String, usize)>) {
        let (outcome, record) = self.dispatch(table, values, tenant);
        (
            outcome,
            record.map(|(session, index)| (session.id.clone(), index)),
        )
    }

    fn dispatch(
        &self,
        table: Option<&Table>,
        values: WriteValues,
        tenant: Option<&TenantPath>,
    ) -> (WriteOutcome, Option<(Arc<Session>, usize)>) {
        let shared = &self.confluence.0;
        let idle = if self.closed {
            WriteOutcome::DiscardedClientClosed
        } else {
            WriteOutcome::DiscardedNotEstablished
        };
        if shared.inherited() {
            shared.discards.in_process(std::process::id()).count(idle);
            return (idle, None);
        }
        let (outcome, record) = shared.current().map_or((idle, None), |session| {
            let (outcome, index) = self.attempt(&session, table, values, tenant);
            (outcome, index.map(|index| (session, index)))
        });
        shared.discards.count(outcome);
        (outcome, record)
    }

    fn attempt(
        &self,
        session: &Session,
        table: Option<&Table>,
        values: WriteValues,
        tenant: Option<&TenantPath>,
    ) -> (WriteOutcome, Option<usize>) {
        let original = session.records.as_ref().map(|_| values.clone());
        let candidate = if self.closed {
            Err(WriteOutcome::DiscardedClientClosed)
        } else if session.queue.closing() {
            Err(WriteOutcome::DiscardedClosing)
        } else if let Some(table) =
            table.filter(|t| Weak::ptr_eq(&t.owner, &Arc::downgrade(&self.confluence.0)))
        {
            crate::row::prepare(
                &table.definition,
                values,
                self.tenant.as_ref(),
                tenant,
                self.confluence.0.config.max_row_size,
            )
        } else {
            Err(WriteOutcome::DiscardedForeignTable)
        };
        let record = original.map(|v| {
            RecordedWrite::candidate(table.map(|t| &t.definition), v, candidate.as_ref().ok())
        });
        let mut records = session.records.as_ref().map(crate::FakeRecords::lock);
        if session.ended() {
            let idle = if self.closed {
                WriteOutcome::DiscardedClientClosed
            } else {
                WriteOutcome::DiscardedNotEstablished
            };
            return (idle, None);
        }
        let outcome = match (candidate, table) {
            (Ok(prepared), _) => session
                .queue
                .offer(prepared.row, prepared.size, prepared.dropped),
            (
                Err(result @ (WriteOutcome::RejectedOversize | WriteOutcome::RejectedInvalid)),
                Some(table),
            ) => session.queue.reject(&table.definition, result),
            (Err(result), _) => result,
        };
        let index = records.as_mut().zip(record).map(|(records, mut record)| {
            record.decide(outcome);
            let index = records.len();
            records.push(Arc::new(record));
            index
        });
        (outcome, index)
    }
}

#[cfg(test)]
#[path = "shutdown_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod shutdown_tests;
