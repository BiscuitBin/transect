use crate::{
    Client, Config, Diagnostics, Discards, Error, FakeRecords, HostLog, Production, RunDiagnostics,
    TableDefinition, Tenant, WriteOutcome,
    producer::ProducerInfo,
    run::{InForce, Reporter, Work},
    runtime,
    sync::lock,
};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, TryLockError,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};
use uuid::Uuid;

static FORKED: AtomicBool = AtomicBool::new(false);

/// Marks this process as a forked child, in which no production run can be established.
/// A host calls it in the child, straight after the fork. A child that goes on without
/// starting another program also has a hold on the lock of a root folder whose writer was in
/// the parent: no other run can become the writer until the child has ended too. It has no
/// example, because the examples share one process.
pub fn after_fork_in_child() {
    FORKED.store(true, Relaxed);
}

/// Waits at most `limit` until no run of this process is at work on the disk any more, and
/// returns whether that came about. A run that ends at its limit leaves a store call behind
/// that still runs, and a process that exits under one can crash. So a host calls this last,
/// once its runs have ended. A forked child has nothing to wait for.
///
/// ```
/// assert!(libtransect::wait_for_disk(std::time::Duration::from_secs(60)));
/// ```
#[must_use]
pub fn wait_for_disk(limit: Duration) -> bool {
    FORKED.load(Relaxed) || runtime::wait_until_idle(limit)
}

/// The object tables are declared against. A clone is another hold on the same one.
///
/// Declaring a table and establishing a run can fail. Opening a handle and writing never
/// fail, whatever the state of the confluence, and never wait for a row to be stored or
/// pushed. A write shares one lock with declaring, establishing and ending a run, which
/// hold it only while they change the latest run.
///
/// ```
/// use libtransect::{Config, Confluence, TableDefinition, WriteOutcome, WriteValues};
/// let confluence = Confluence::new(Config::default())?;
/// let table = confluence.declare(TableDefinition::time_series("app", "ticks", vec![]))?;
/// let client = confluence.get_client(None);
/// let row = || WriteValues::Row([].into());
/// assert_eq!(client.write(&table, row(), None), WriteOutcome::DiscardedNotEstablished);
/// let run = confluence.establish_fake()?;
/// assert_eq!(client.write(&table, row(), None), WriteOutcome::Accepted);
/// run.end();
/// # Ok::<(), libtransect::Error>(())
/// ```
#[derive(Clone, Debug)]
pub struct Confluence(Arc<Shared>);

#[derive(Debug)]
pub(crate) struct Shared {
    pub(crate) config: Config,
    /// Tells this confluence's tables from another's.
    number: u64,
    /// The process that made it. In any other, no lock below is touched, except by a
    /// declaration, which does not wait for it.
    process: u32,
    /// Held while a table is declared and while a run begins: never by a write.
    tables: Mutex<Tables>,
    /// Every write reads it from start to end, and nothing waits while it holds it. So
    /// a run, which ends by changing it, ends between two writes.
    latest: RwLock<Latest>,
    discards: DiscardCounts,
    /// The same, in a child forked from the confluence's process.
    forked_discards: DiscardCounts,
    log: HostLog,
}

/// The declared tables by namespace and name.
type Tables = BTreeMap<(String, String), Table>;

/// The latest run.
#[derive(Clone, Debug)]
pub(crate) enum Latest {
    None,
    InForce(Arc<InForce>),
    Ended(Arc<RunDiagnostics>),
}

impl Latest {
    pub(crate) fn in_force(&self) -> Option<&InForce> {
        match self {
            Self::InForce(run) => Some(run),
            _ => None,
        }
    }

    fn with_table(&self, table: &Table) -> Self {
        match self {
            Self::InForce(run) => Self::InForce(Arc::new(run.with_table(table))),
            other => other.clone(),
        }
    }

    fn ended(&self) -> Self {
        match self {
            Self::InForce(run) => Self::Ended(Arc::new(run.finish())),
            other => other.clone(),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct DiscardCounts {
    not_established: AtomicU64,
    closing: AtomicU64,
    client_closed: AtomicU64,
    foreign_table: AtomicU64,
}

impl DiscardCounts {
    /// Counts an outcome that is a discard, and ignores any other.
    pub(crate) fn count(&self, outcome: WriteOutcome) {
        let counter = match outcome {
            WriteOutcome::DiscardedNotEstablished => &self.not_established,
            WriteOutcome::DiscardedClosing => &self.closing,
            WriteOutcome::DiscardedClientClosed => &self.client_closed,
            WriteOutcome::DiscardedForeignTable => &self.foreign_table,
            _ => return,
        };
        counter.fetch_add(1, Relaxed);
    }

    fn snapshot(&self) -> Discards {
        Discards {
            not_established: self.not_established.load(Relaxed),
            closing: self.closing.load(Relaxed),
            client_closed: self.client_closed.load(Relaxed),
            foreign_table: self.foreign_table.load(Relaxed),
        }
    }
}

/// A declared table. A clone names the same one.
#[derive(Clone, Debug)]
pub struct Table {
    pub(crate) definition: Arc<TableDefinition>,
    confluence: u64,
    /// Its place among the tables of its confluence, in the order of declaring.
    pub(crate) number: usize,
}

impl Table {
    /// What the table was declared as, with its columns by name.
    ///
    /// ```
    /// use libtransect::{Config, Confluence, TableDefinition};
    /// let confluence = Confluence::new(Config::default())?;
    /// let table = confluence.declare(TableDefinition::time_series("app", "ticks", vec![]))?;
    /// assert_eq!(table.definition().name, "ticks");
    /// # Ok::<(), libtransect::Error>(())
    /// ```
    #[must_use]
    pub fn definition(&self) -> &TableDefinition {
        &self.definition
    }
}

impl Shared {
    fn new(config: Config, process: u32) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self {
            config,
            number: NEXT.fetch_add(1, Relaxed),
            process,
            tables: Mutex::default(),
            latest: RwLock::new(Latest::None),
            discards: DiscardCounts::default(),
            forked_discards: DiscardCounts::default(),
            log: HostLog::new(),
        }
    }

    /// Whether this process is a forked child that inherited the confluence. It then
    /// has no run.
    fn is_inherited(&self) -> bool {
        self.process != std::process::id()
    }

    /// Holds the latest run as it stands. Nothing in a forked child: a thread it does
    /// not have may hold the lock.
    pub(crate) fn read_latest(&self) -> Option<RwLockReadGuard<'_, Latest>> {
        let read = || self.latest.read().unwrap_or_else(PoisonError::into_inner);
        (!self.is_inherited()).then(read)
    }

    /// A copy of the latest run's pointer, to use without the lock.
    fn latest(&self) -> Latest {
        self.read_latest()
            .map_or(Latest::None, |latest| latest.clone())
    }

    /// Changes the latest run between two writes. Not for a forked child.
    fn change_latest(&self, change: impl FnOnce(&Latest) -> Latest) {
        let latest = self.latest.write();
        let mut latest = latest.unwrap_or_else(PoisonError::into_inner);
        let new = change(&latest);
        *latest = new;
    }

    /// The table's number, if it is one of this confluence.
    pub(crate) fn number_of(&self, table: &Table) -> Option<usize> {
        (table.confluence == self.number).then_some(table.number)
    }

    fn tables_to_declare_in(&self) -> Result<MutexGuard<'_, Tables>, Error> {
        if self.is_inherited() {
            // Held by a thread the child does not have, it would never be free.
            match self.tables.try_lock() {
                Ok(tables) => Ok(tables),
                Err(TryLockError::Poisoned(tables)) => Ok(tables.into_inner()),
                Err(TryLockError::WouldBlock) => Err(Error::Declaration(
                    "a table was being declared when this process was forked",
                )),
            }
        } else {
            Ok(lock(&self.tables))
        }
    }

    /// The table with the definition's name, added if there is none.
    fn declared(&self, tables: &mut Tables, definition: &TableDefinition) -> Result<Table, Error> {
        let number = tables.len();
        let name = (definition.namespace.clone(), definition.name.clone());
        let new = || Table {
            definition: Arc::new(definition.clone()),
            confluence: self.number,
            number,
        };
        let table = tables.entry(name).or_insert_with(new);
        if *table.definition == *definition {
            Ok(table.clone())
        } else {
            Err(Error::Declaration("it differs from its first declaration"))
        }
    }

    pub(crate) const fn discards_of(&self, inherited: bool) -> &DiscardCounts {
        if inherited {
            &self.forked_discards
        } else {
            &self.discards
        }
    }

    fn end_run(&self) {
        // Copied out, so that writes go on while the background thread finishes.
        if let Some(run) = self.latest().in_force() {
            run.close(self.config.shutdown_timeout);
            self.change_latest(Latest::ended);
        }
    }
}

impl Confluence {
    /// Makes a confluence. It starts no thread and touches no file.
    ///
    /// # Errors
    ///
    /// [`Error::Config`] names a setting outside its bounds.
    pub fn new(config: Config) -> Result<Self, Error> {
        config.validate()?;
        Ok(Self(Arc::new(Shared::new(config, std::process::id()))))
    }

    /// Declares a table, or returns the one declared before with the same definition.
    /// The order of columns, and of a key's columns, makes no difference.
    ///
    /// # Errors
    ///
    /// [`Error::Declaration`] says why the definition is malformed, or that it differs
    /// from the first one with its name. Nothing changes then.
    pub fn declare(&self, definition: TableDefinition) -> Result<Table, Error> {
        let definition = definition.checked()?;
        let mut tables = self.0.tables_to_declare_in()?;
        let table = self.0.declared(&mut tables, &definition)?;
        if !self.0.is_inherited() {
            self.0.change_latest(|latest| latest.with_table(&table));
        }
        Ok(table)
    }

    /// Establishes a run of the fake reporter, which keeps every write and has no queue,
    /// no thread and no file.
    ///
    /// # Errors
    ///
    /// [`Error::AlreadyEstablished`] while another run is in force, and [`Error::Forked`]
    /// on a confluence that a forked child inherited.
    pub fn establish_fake(&self) -> Result<Run, Error> {
        self.establish(false, || {
            // Nothing stores a fake run's rows, so nothing reads more than its id.
            let producer = ProducerInfo {
                run_id: Uuid::now_v7(),
                service: String::new(),
                host: None,
                process: None,
                pid: None,
                parent_run_id: None,
            };
            Ok(InForce::fake(producer, self.0.log.clone()))
        })
    }

    /// Establishes a production run, and starts the one thread that it has. Of all the
    /// runs that name one root folder, in any process, one at a time is the writer: it stores
    /// the rows of all of them there and pushes the files. The others send it their rows, and
    /// when it ends one of them takes its place. Nobody chooses the writer, but the first run
    /// on a root becomes it, so establish the one that lives longest first. They should all
    /// have the same limits: the writer's hold for every row.
    ///
    /// It does not contact the receiver here: if that is down, files wait on disk, up to the
    /// disk limits.
    ///
    /// ```
    /// use libtransect::{
    ///     Config, Confluence, Producer, Production, TableDefinition, WriteOutcome, WriteValues,
    /// };
    /// let config = Config::default();
    /// # // A busy machine may need more than the two seconds of the default.
    /// # let mut config = config;
    /// # config.shutdown_timeout = std::time::Duration::from_secs(60);
    /// let confluence = Confluence::new(config)?;
    /// let table = confluence.declare(TableDefinition::time_series("app", "ticks", vec![]))?;
    /// let root = std::env::temp_dir().join(format!("transect-example-{}", std::process::id()));
    /// let mut settings = Production::new(&root, "http://localhost:9000", Producer::new("example"));
    /// // Nobody listens there, so the end of the run need not wait for a push.
    /// settings.final_push = false;
    ///
    /// let run = confluence.establish_production(&settings)?;
    /// let outcome = confluence.get_client(None).write(&table, WriteValues::Row([].into()), None);
    /// assert_eq!(outcome, WriteOutcome::Accepted);
    /// run.end();
    /// let counts = confluence.diagnostics().run.unwrap().tables.into_values().next().unwrap();
    /// # std::fs::remove_dir_all(root).unwrap();
    /// assert_eq!((counts.accepted, counts.stored), (1, 1));
    /// # Ok::<(), libtransect::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::AlreadyEstablished`] while another run is in force, [`Error::Forked`] in a
    /// forked child, [`Error::Endpoint`] and [`Error::Producer`] for a malformed setting,
    /// and [`Error::Io`] if the root folder cannot be used, or its path is too long for a
    /// socket in it, or if the thread cannot be started.
    pub fn establish_production(&self, settings: &Production) -> Result<Run, Error> {
        self.establish_with(settings, |work| {
            Ok(runtime::start(work, &settings.root, self.0.config)?)
        })
    }

    /// The same with another start of the background thread, which is given its part. An
    /// error from it means that there is no run.
    pub(crate) fn establish_with(
        &self,
        settings: &Production,
        start: impl FnOnce(Work) -> Result<(), Error>,
    ) -> Result<Run, Error> {
        self.establish(true, || {
            let log = self.0.log.clone();
            let (run, work) = InForce::production(settings, log, &self.0.config)?;
            start(work)?;
            Ok(run)
        })
    }

    fn establish(
        &self,
        production: bool,
        make: impl FnOnce() -> Result<InForce, Error>,
    ) -> Result<Run, Error> {
        let shared = &self.0;
        if shared.is_inherited() || (production && FORKED.load(Relaxed)) {
            return Err(Error::Forked);
        }
        let tables = lock(&shared.tables);
        if shared.latest().in_force().is_some() {
            return Err(Error::AlreadyEstablished);
        }
        let mut declared: Vec<_> = tables.values().collect();
        declared.sort_by_key(|table| table.number);
        let run = declared
            .iter()
            .fold(make()?, |run, table| run.with_table(table));
        let guard = Run {
            confluence: self.clone(),
            id: run.counts.producer.run_id,
            reporter: Arc::clone(&run.reporter),
        };
        shared.change_latest(|_| Latest::InForce(Arc::new(run)));
        Ok(guard)
    }

    /// Opens a handle for one unit of work, with the tenant its writes have unless they
    /// name their own.
    #[must_use]
    pub fn get_client(&self, tenant: Option<Tenant>) -> Client {
        Client::new(Arc::clone(&self.0), tenant)
    }

    /// A snapshot of the counters and of the latest run. A forked child has its own
    /// counters and no run.
    ///
    /// ```
    /// use libtransect::{
    ///     Column, ColumnType, Config, Confluence, TableDefinition, Tenant, TenantValue, Value,
    ///     WriteOutcome, WriteValues,
    /// };
    /// let confluence = Confluence::new(Config::default())?;
    /// let key = vec![Column::new("name", ColumnType::Text, true)];
    /// let values = vec![Column::new("size", ColumnType::Integer, true)];
    /// let mut state = TableDefinition::keyed_state("app", "caches", key, values);
    /// state.tenant_levels = Some(vec!["org".to_owned()]);
    /// let caches = confluence.declare(state)?;
    ///
    /// let acme = TenantValue::Text("acme".to_owned());
    /// let client = confluence.get_client(Some(Tenant::Levels([("org".to_owned(), acme)].into())));
    /// let write = || {
    ///     let key = [("name".to_owned(), Value::Text("pages".to_owned()))].into();
    ///     let values = [("size".to_owned(), Value::Integer(7))].into();
    ///     client.write(&caches, WriteValues::Keyed { key, values }, None)
    /// };
    /// assert_eq!(write(), WriteOutcome::DiscardedNotEstablished);
    /// let run = confluence.establish_fake()?;
    /// assert_eq!(write(), WriteOutcome::Accepted);
    ///
    /// let diagnostics = confluence.diagnostics();
    /// assert_eq!(diagnostics.discards.not_established, 1);
    /// let latest = diagnostics.run.unwrap();
    /// assert_eq!(latest.id, run.id());
    /// let counts = &latest.tables[&("app".to_owned(), "caches".to_owned())];
    /// assert_eq!((counts.accepted, counts.unattributed), (1, 0));
    /// # Ok::<(), libtransect::Error>(())
    /// ```
    #[must_use]
    pub fn diagnostics(&self) -> Diagnostics {
        Diagnostics {
            discards: self.0.discards_of(self.0.is_inherited()).snapshot(),
            run: match self.0.latest() {
                Latest::None => None,
                Latest::InForce(run) => Some(run.snapshot()),
                Latest::Ended(run) => Some(RunDiagnostics::clone(&run)),
            },
        }
    }

    /// The records for the host's log.
    #[must_use]
    pub fn host_log(&self) -> HostLog {
        self.0.log.clone()
    }
}

/// One establish. The run ends when this is dropped.
#[derive(Debug)]
#[must_use = "the run ends when this is dropped"]
pub struct Run {
    confluence: Confluence,
    id: Uuid,
    reporter: Arc<Reporter>,
}

impl Run {
    /// The run id, a version 7 UUID.
    ///
    /// ```
    /// let confluence = libtransect::Confluence::new(libtransect::Config::default())?;
    /// assert_eq!(confluence.establish_fake()?.id().get_version_num(), 7);
    /// # Ok::<(), libtransect::Error>(())
    /// ```
    #[must_use]
    pub const fn id(&self) -> Uuid {
        self.id
    }

    /// The records, if this is a run of the fake reporter.
    #[must_use]
    pub fn fake_records(&self) -> Option<&FakeRecords> {
        match &*self.reporter {
            Reporter::Fake(records) => Some(records),
            Reporter::Production(_) => None,
        }
    }

    /// Ends the run, which takes at most
    /// [`Config::shutdown_timeout`](crate::Config::shutdown_timeout). What is not stored
    /// by then is counted as lost. In a forked child it does nothing.
    pub fn end(self) {
        drop(self);
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.confluence.0.end_run();
    }
}

#[cfg(test)]
#[path = "confluence_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
