use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{
    Config, Error, LogSink, Production, Run, TableDefinition, Value,
    logging::Silent,
    queue::{Queue, lock},
    store::StoredRow,
};

type Tables = BTreeMap<(String, String), Arc<TableDefinition>>;
pub(crate) struct Shared {
    tables: Mutex<Tables>,
    pub(crate) active: Mutex<Option<Arc<Queue>>>,
    establishing: Mutex<()>,
    pub(crate) config: Config,
    origin: u32,
    pub(crate) sink: Arc<dyn LogSink>,
}

/// Shared declaration and run registry. Handles can be opened before a run,
/// and follow the currently established run of their confluence.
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
            tables: Mutex::default(),
            active: Mutex::default(),
            establishing: Mutex::default(),
            config,
            origin: std::process::id(),
            sink,
        })))
    }

    /// Declare a time series table or retrieve an identical declaration.
    ///
    /// # Errors
    /// Reports an invalid declaration or a name already used by another definition.
    pub fn declare(&self, mut definition: TableDefinition) -> Result<Table, Error> {
        definition.validate()?;
        definition.columns.sort_by(|a, b| a.name.cmp(&b.name));
        let key = (definition.namespace.clone(), definition.name.clone());
        let mut tables = lock(&self.0.tables);
        let entry = match tables.entry(key) {
            std::collections::btree_map::Entry::Vacant(v) => v.insert(Arc::new(definition)),
            std::collections::btree_map::Entry::Occupied(o) if **o.get() == definition => {
                o.into_mut()
            }
            std::collections::btree_map::Entry::Occupied(_) => {
                return Err(Error::Declaration("conflicting definition"));
            }
        };
        Ok(Table {
            definition: Arc::clone(entry),
            owner: Arc::downgrade(&self.0),
        })
    }

    /// Establish a production run under an exclusive location claim.
    ///
    /// # Errors
    /// Reports invalid production settings, a concurrent establish, an inherited
    /// confluence, or failure to acquire storage or start the writer.
    pub fn establish(&self, settings: &Production) -> Result<Run, Error> {
        if self.0.origin != std::process::id() {
            return Err(Error::Inherited);
        }
        let _starting = self
            .0
            .establishing
            .try_lock()
            .map_err(|_| Error::AlreadyEstablished)?;
        if lock(&self.0.active).is_some() {
            return Err(Error::AlreadyEstablished);
        }
        Run::start(Arc::clone(&self.0), settings)
    }

    /// Open a handle for application writes to this confluence.
    #[must_use]
    pub fn get_client(&self) -> Client {
        Client {
            confluence: self.clone(),
            closed: false,
        }
    }
}

/// A declared table associated with exactly one confluence.
#[derive(Debug, Clone)]
pub struct Table {
    definition: Arc<TableDefinition>,
    owner: Weak<Shared>,
}

/// How the core handled one attempted write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WriteOutcome {
    /// The writer's queue accepted the row.
    Accepted,
    /// Names, types or required values failed validation.
    RejectedInvalid,
    /// The row exceeded the configured maximum value bytes.
    RejectedOversize,
    /// The shared queue reached its row limit.
    RejectedQueueFull,
    /// This confluence has no production run.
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

/// A handle for application writes. The caller owns the handle's lifetime.
#[derive(Debug)]
pub struct Client {
    confluence: Confluence,
    closed: bool,
}
impl Client {
    /// Stop accepting writes through this handle.
    pub const fn close(&mut self) {
        self.closed = true;
    }

    /// Validate and offer a row. The store and receiver run on a separate thread.
    #[must_use]
    pub fn write(&self, table: &Table, values: BTreeMap<String, Value>) -> WriteOutcome {
        if self.closed {
            return WriteOutcome::DiscardedClientClosed;
        }
        let shared = &self.confluence.0;
        let Some(queue) = lock(&shared.active).clone() else {
            return WriteOutcome::DiscardedNotEstablished;
        };
        if queue.closing() {
            return WriteOutcome::DiscardedClosing;
        }
        if !Weak::ptr_eq(&table.owner, &Arc::downgrade(shared)) {
            return WriteOutcome::DiscardedForeignTable;
        }
        match prepare(&table.definition, values, shared.config.max_row_size) {
            Ok((row, size)) => queue.offer(row, size),
            Err(outcome) => outcome,
        }
    }
}

fn prepare(
    table: &Arc<TableDefinition>,
    mut input: BTreeMap<String, Value>,
    max: usize,
) -> Result<(StoredRow, usize), WriteOutcome> {
    let mut values = Vec::with_capacity(table.columns.len());
    let mut size = 0usize;
    for col in &table.columns {
        let v = input.remove(&col.name);
        match &v {
            Some(val) if val.fits(col.column_type) => size = size.saturating_add(val.size_bytes()),
            None if !col.required => (),
            _ => return Err(WriteOutcome::RejectedInvalid),
        }
        values.push(v);
    }
    if !input.is_empty() {
        return Err(WriteOutcome::RejectedInvalid);
    }
    if size > max {
        return Err(WriteOutcome::RejectedOversize);
    }
    Ok((
        StoredRow {
            table: Arc::clone(table),
            position: 0,
            observed_time: observed_time(SystemTime::now()),
            tenant: None,
            values,
        },
        size,
    ))
}

fn observed_time(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_micros()).unwrap_or(i64::MAX - 1),
        Err(e) => -i64::try_from(e.duration().as_micros()).unwrap_or(i64::MAX - 1),
    }
}

#[cfg(test)]
#[path = "shutdown_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod shutdown_tests;
