//! The open database file, in layout version 1. All of it is blocking code, and one
//! caller at a time uses it.

#[path = "store_error.rs"]
mod error;
#[path = "store_files.rs"]
mod files;
#[path = "store_layout.rs"]
mod layout;

use crate::{TableDefinition, TableKind, producer::ProducerInfo, queue::Row};
use duckdb::{AccessMode, Connection};
pub(crate) use error::StoreError;
pub(crate) use files::{ClosedFile, RowCounts, delete, recover, size_on_disk};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::{Path, PathBuf},
};
use uuid::Uuid;

/// The rows of a batch by their table's namespace and name, with its definition.
type Groups<'a> = BTreeMap<(&'a str, &'a str), (&'a TableDefinition, Vec<&'a Row>)>;

/// What a stored batch held. A keyed row that another has replaced counts too.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Stored {
    pub(crate) rows: RowCounts,
    /// The highest position of each run in the batch.
    pub(crate) highest_positions: BTreeMap<Uuid, u64>,
}

/// A batch of which nothing was stored.
#[derive(Debug)]
pub(crate) struct FailedBatch {
    pub(crate) error: StoreError,
    /// Whether the store still answers. If not, its file must be closed and recovered.
    pub(crate) usable: bool,
}

/// The one open database file.
#[derive(Debug)]
pub(crate) struct Store {
    db: Connection,
    path: PathBuf,
    /// The tables and the runs that a committed batch has put in the file.
    tables: BTreeSet<(String, String)>,
    runs: BTreeSet<Uuid>,
}

impl Store {
    /// Makes a new file, which must not exist, under the writer's run id and the file's
    /// number. A failure leaves nothing on disk.
    pub(crate) fn open(path: &Path, run_id: Uuid, file_number: u64) -> Result<Self, StoreError> {
        refuse_existing(path)?;
        Self::make(path, run_id, file_number).inspect_err(|_| {
            delete(path).ok();
        })
    }

    fn make(path: &Path, run_id: Uuid, file_number: u64) -> Result<Self, StoreError> {
        let mut db = files::connect(path, AccessMode::ReadWrite)?;
        layout::create_file(&mut db, run_id, file_number)?;
        Ok(Self {
            db,
            path: path.to_owned(),
            tables: BTreeSet::new(),
            runs: BTreeSet::new(),
        })
    }

    /// Stores a batch in one transaction, or nothing of it. All rows of one table must
    /// have the same definition: this is not checked.
    pub(crate) fn store(&mut self, batch: &[Row]) -> Result<Stored, FailedBatch> {
        self.write(batch).map_err(|error| FailedBatch {
            error: error.into(),
            usable: self.db.execute_batch("SELECT 1").is_ok(),
        })?;
        Ok(count(batch))
    }

    fn write(&mut self, batch: &[Row]) -> duckdb::Result<()> {
        let groups = by_table(batch);
        let producers = new_producers(batch, &self.runs);
        // An error drops the transaction, which rolls it back.
        let transaction = self.db.transaction()?;
        producers
            .values()
            .try_for_each(|producer| layout::add_producer(&transaction, producer))?;
        groups
            .values()
            .try_for_each(|(table, rows)| store_table(&transaction, table, rows, &self.tables))?;
        transaction.commit()?;
        self.runs.extend(producers.into_keys());
        let tables = groups.into_keys();
        self.tables
            .extend(tables.map(|(namespace, name)| (namespace.to_owned(), name.to_owned())));
        Ok(())
    }

    /// The bytes on disk of the file and its log.
    pub(crate) fn size(&self) -> u64 {
        size_on_disk(&self.path)
    }

    /// Closes the file for good. After a failure, [`recover`] can still settle it.
    pub(crate) fn close(self) -> Result<ClosedFile, StoreError> {
        let rows = files::count_rows(&self.db)?;
        files::checkpoint_and_close(self.db)?;
        files::refuse_log(&self.path)?;
        Ok(ClosedFile {
            size: size_on_disk(&self.path),
            rows,
        })
    }
}

fn refuse_existing(path: &Path) -> io::Result<()> {
    if path.try_exists()? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    Ok(())
}

/// The runs of a batch that the file does not name yet.
fn new_producers<'a>(batch: &'a [Row], known: &BTreeSet<Uuid>) -> BTreeMap<Uuid, &'a ProducerInfo> {
    let producers = batch.iter().map(|row| &row.table.run.producer);
    producers
        .map(|producer| (producer.run_id, producer))
        .filter(|(run_id, _)| !known.contains(run_id))
        .collect()
}

fn by_table(batch: &[Row]) -> Groups<'_> {
    let mut groups = Groups::new();
    for row in batch {
        let table = &row.table.definition;
        groups
            .entry((&table.namespace, &table.name))
            .or_insert_with(|| (table, Vec::new()))
            .1
            .push(row);
    }
    groups
}

/// Adds rows of one table to the file, and first the table itself if it is new there.
fn store_table(
    db: &Connection,
    table: &TableDefinition,
    rows: &[&Row],
    known: &BTreeSet<(String, String)>,
) -> duckdb::Result<()> {
    if !known.contains(&(table.namespace.clone(), table.name.clone())) {
        layout::create_table(db, table)?;
    }
    match table.kind {
        TableKind::KeyedState => layout::replace_slots(db, table, rows),
        _ => layout::add_rows(db, table, rows),
    }
}

fn count(batch: &[Row]) -> Stored {
    let mut stored = Stored::default();
    for row in batch {
        let table = &row.table.definition;
        let run_id = row.table.run.producer.run_id;
        let key = (run_id, table.namespace.clone(), table.name.clone());
        let rows = stored.rows.entry(key).or_default();
        *rows = rows.saturating_add(1);
        let highest = stored.highest_positions.entry(run_id).or_default();
        *highest = row.position.max(*highest);
    }
    stored
}

#[cfg(test)]
#[path = "store_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;

#[cfg(test)]
#[path = "store_key_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod key_tests;

#[cfg(test)]
#[path = "store_check_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod check_tests;
