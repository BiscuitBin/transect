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
    fs, io,
    path::{Path, PathBuf},
};
use uuid::Uuid;

/// The rows of a batch by their table's namespace and name, with its definition.
type Groups<'a> = BTreeMap<(&'a str, &'a str), (&'a TableDefinition, Vec<&'a Row>)>;

/// The kinds of tables by their namespace and name.
type Tables = BTreeMap<(String, String), TableKind>;

/// What a stored batch held. A keyed row that another has replaced counts too.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Stored {
    pub(crate) rows: RowCounts,
    /// The highest position of each run in the batch.
    pub(crate) highest_positions: BTreeMap<Uuid, u64>,
}

/// The one open database file.
#[derive(Debug)]
pub(crate) struct Store {
    db: Connection,
    path: PathBuf,
    /// The tables and the runs that a committed batch has put in the file.
    tables: Tables,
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
            tables: Tables::new(),
            runs: BTreeSet::new(),
        })
    }

    /// Stores a batch in one transaction, or nothing of it. All rows of one table must
    /// have the same definition: this is not checked.
    pub(crate) fn store(&mut self, batch: &[Row]) -> Result<Stored, StoreError> {
        self.write(batch)?;
        Ok(count(batch))
    }

    /// Whether it can still be used after a failed batch. If not, its file must be closed
    /// and recovered.
    pub(crate) fn answers(&self) -> bool {
        self.db.execute_batch("SELECT 1").is_ok()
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
        let tables = groups.into_values().map(|(table, _)| table);
        self.tables.extend(
            tables.map(|table| ((table.namespace.clone(), table.name.clone()), table.kind)),
        );
        if self.is_sortable() {
            // More log than a full file has. A failure costs bytes and no row.
            let keep = "SET checkpoint_threshold = '64MiB'";
            self.db.execute_batch(keep).ok();
        }
        Ok(())
    }

    /// The bytes on disk of the file and its log.
    pub(crate) fn size(&self) -> u64 {
        size_on_disk(&self.path)
    }

    /// Closes the file for good. After a failure, [`recover`] can still settle it.
    pub(crate) fn close(mut self) -> Result<ClosedFile, StoreError> {
        let rows = files::count_rows(&self.db)?;
        // Without it the file has the same rows and more bytes.
        self.sort().ok();
        files::checkpoint_and_close(self.db)?;
        files::refuse_log(&self.path)?;
        Ok(ClosedFile {
            size: size_on_disk(&self.path),
            rows,
        })
    }

    /// Whether sorting can make the file smaller. Rows of several runs that lie mixed take
    /// up to three times the bytes. But once a checkpoint has moved rows from the log to the
    /// file itself, it does not give up their space when they are written again.
    ///
    /// So a file that several runs share keeps its log until it closes. The log counts towards
    /// the file's size, so a file of one run, which has nothing to sort, does not.
    fn is_sortable(&self) -> bool {
        let only_headers = |file: fs::Metadata| file.len() <= files::HEADERS;
        self.runs.len() > 1 && fs::metadata(&self.path).is_ok_and(only_headers)
    }

    /// Puts the rows of each time series table in the order of run and position, if that
    /// can make the file smaller, all in one transaction.
    fn sort(&mut self) -> duckdb::Result<()> {
        if !self.is_sortable() {
            return Ok(());
        }
        let transaction = self.db.transaction()?;
        for ((namespace, name), kind) in &self.tables {
            if *kind == TableKind::TimeSeries {
                layout::sort_by_run(&transaction, namespace, name)?;
            }
        }
        transaction.commit()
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
    known: &Tables,
) -> duckdb::Result<()> {
    if !known.contains_key(&(table.namespace.clone(), table.name.clone())) {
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
