//! The database files in a root folder: their names, what this writer knows of the rows
//! in each, and those that are closed and wait for the receiver.

#[path = "files_root.rs"]
mod root;

use crate::{
    Config, FailureKind, LogRecord,
    counts::{Phase, TableCounts, WriterState},
    queue::Row,
    store::{ClosedFile, RowCounts, Store, StoreError, delete, recover},
    wait::random_share,
};
#[cfg(test)]
pub(crate) use root::{Faults, Step};
pub(crate) use root::{Root, blocking, wait_until_idle};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, fs,
    io::{self, ErrorKind::NotFound},
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Duration,
};
use tokio::time::Instant;
use uuid::Uuid;

/// The name of a file: the run that wrote it, and its number among that run's files. Names
/// sort by when their run was established, and then by when it made the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FileName {
    pub(crate) run_id: Uuid,
    pub(crate) number: u64,
}

impl fmt::Display for FileName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{:08}.duckdb", self.run_id, self.number)
    }
}

impl FileName {
    /// Reads a name in exactly the form it is given in.
    fn parse(text: &str) -> Option<Self> {
        let (run_id, number) = text.strip_suffix(".duckdb")?.split_once('.')?;
        let name = Self {
            run_id: Uuid::parse_str(run_id).ok()?,
            number: number.parse().ok()?,
        };
        Some(name).filter(|name| name.to_string() == text)
    }
}

/// The database files in a folder. Every other file is somebody else's.
pub(crate) fn find_files(folder: &Path) -> io::Result<Vec<FileName>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        found.extend(entry?.file_name().to_str().and_then(FileName::parse));
    }
    Ok(found)
}

/// The bytes of a row from which on it is large. `DuckDB` handles up to 2,048 rows of a
/// column at once: those that are smaller fit in the store's memory, however many there are.
const LARGE_ROW: usize = 8 * 1024 + 1;
/// The bytes in large rows with which a file is due to close, however small it is on disk:
/// with many more the store has too little memory to replace them, or to make a checkpoint.
const LARGE_BYTES: usize = 64 * 1024 * 1024;

/// One database file, from before it is made until it is gone.
#[derive(Debug)]
pub(crate) struct DataFile {
    name: FileName,
    /// While it is open. The root's lock beside it is let go after the database is closed,
    /// however that comes about: a new writer must not open a file that is still written.
    store: Option<(Store, Root)>,
    /// Bytes on disk, when that was last looked at.
    pub(crate) size: u64,
    /// When it must close: set by its first stored row, or by a store that does not answer.
    pub(crate) due: Option<Instant>,
    /// The bytes in large rows that were stored in it.
    large_bytes: usize,
    /// What its loss would cost: the rows stored in it, and once it is closed the rows
    /// that are still in it.
    rows: RowCounts,
    /// The counters of those tables, as far as this writer took the rows itself.
    tables: BTreeMap<(Uuid, String, String), Arc<TableCounts>>,
    /// The highest position of each run in it, which a confirmation confirms.
    highest_positions: BTreeMap<Uuid, u64>,
    /// Whether it was closed for a disk limit and no push of it has been tried: until then
    /// no disk limit deletes it.
    pub(crate) awaits_push: bool,
    /// Why it is to be deleted, once that is decided. It is never pushed again.
    pub(crate) ending: Option<Ending>,
}

/// Why a closed file with rows in it is deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ending {
    /// The receiver has it.
    Confirmed,
    /// Anything else. The rows in it, if there are any, count as lost.
    Lost,
}

/// What became of a file that was closed for good or found in the folder.
#[derive(Debug)]
pub(crate) enum Settled {
    /// It can be pushed.
    Closed(ClosedFile),
    /// It is deleted.
    Gone,
    /// Something else is wrong, which may pass.
    Kept,
    /// It should be deleted, and that failed.
    Undeleted,
}

impl DataFile {
    pub(crate) const fn new(name: FileName) -> Self {
        Self {
            name,
            store: None,
            size: 0,
            due: None,
            large_bytes: 0,
            rows: RowCounts::new(),
            tables: BTreeMap::new(),
            highest_positions: BTreeMap::new(),
            awaits_push: false,
            ending: None,
        }
    }

    /// Stores a batch, and first makes the file if there is none. If that leaves no store
    /// that answers, whether the batch is stored or not, the file is due to close. It blocks.
    pub(crate) fn store(&mut self, root: &Root, batch: &[Row]) -> Result<(), StoreError> {
        let stored = self.add(root, batch);
        let answers = |(store, _): &(Store, Root)| store.answers();
        if !self.store.as_ref().is_some_and(answers) {
            self.due = Some(Instant::now());
        }
        stored
    }

    fn add(&mut self, root: &Root, batch: &[Row]) -> Result<(), StoreError> {
        #[cfg(test)]
        root.faults
            .before(Step::Store(batch.len()))
            .map_err(|answers| {
                self.store.take_if(|_| !answers);
                StoreError::Foreign("on purpose")
            })?;
        let (store, _) = match &mut self.store {
            Some(open) => open,
            unopened => {
                let store = self.name.open(root)?;
                unopened.insert((store, root.clone()))
            }
        };
        let stored = store.store(batch);
        self.size = store.size();
        stored
    }

    /// Counts a batch that was stored in it. The first one gives the file its age, spread
    /// at random so that the writers of many machines do not push at the same moment. A
    /// keyed row that another has replaced counts too.
    pub(crate) fn record(&mut self, batch: &[Row], max_age: Duration) {
        let age = random_share(max_age, 0.8..1.2);
        self.due = self.due.or_else(|| Instant::now().checked_add(age));
        let sizes = batch.iter().map(|row| row.size);
        let large = sizes.filter(|size| *size >= LARGE_ROW);
        self.large_bytes = large.fold(self.large_bytes, usize::saturating_add);
        if self.large_bytes >= LARGE_BYTES {
            self.due = Some(Instant::now());
        }
        // Most rows are of the same table as the one before.
        let same_table = |a: &Row, b: &Row| Arc::ptr_eq(&a.table, &b.table);
        for rows in batch.chunk_by(same_table) {
            let Some(Row { table, .. }) = rows.first() else {
                continue;
            };
            let run_id = table.run.producer.run_id;
            let definition = &table.definition;
            let (namespace, name) = (definition.namespace.clone(), definition.name.clone());
            let key = (run_id, namespace, name);
            let sum = self.rows.entry(key.clone()).or_default();
            let highest = self.highest_positions.entry(run_id).or_default();
            for row in rows {
                table.store(1);
                table.run.settle(row.position);
                *sum = sum.saturating_add(1);
                *highest = row.position.max(*highest);
            }
            table.run.stored_now();
            self.tables.insert(key, Arc::clone(table));
        }
    }

    /// Closes the file for good if it is open, or recovers what an earlier writer or a
    /// failed close left, and deletes it if there is nothing in it to push or it has an
    /// ending. It blocks.
    pub(crate) fn settle(&mut self, root: &Root, state: &WriterState) -> Settled {
        if self.ending.is_none() {
            match self.close(root) {
                Ok(file) if !file.rows.is_empty() => return Settled::Closed(file),
                Ok(_) => {}
                Err(StoreError::Io(error)) if error.kind() == NotFound => {}
                Err(error) if error.is_damage() => self.report_damage(&error, state),
                Err(_) => return Settled::Kept,
            }
            // There is nothing in it to push, whatever was stored in it.
            self.give_up(state);
        }
        #[cfg(test)]
        root.faults.before(Step::Delete).ok();
        delete(&self.name.path(root)).map_or(Settled::Undeleted, |()| Settled::Gone)
    }

    fn close(&mut self, root: &Root) -> Result<ClosedFile, StoreError> {
        let closed = self.store.take().map(|(store, _)| {
            #[cfg(test)]
            root.faults
                .before(Step::Close)
                .map_err(|_| StoreError::Foreign("on purpose"))?;
            store.close()
        });
        match closed {
            Some(Ok(file)) => Ok(file),
            _ => recover(&self.name.path(root), self.name.run_id, self.name.number),
        }
    }

    fn report_damage(&self, error: &StoreError, state: &WriterState) {
        state.unreadable_databases.fetch_add(1, Relaxed);
        state.run.report(|| LogRecord::UnreadableFile {
            run_id: state.run.producer.run_id,
            source_run_id: self.name.run_id,
            file_number: self.name.number,
            reason: error.to_string(),
        });
    }

    /// Notes that the receiver has it, before it is deleted.
    pub(crate) fn confirm(&mut self) {
        self.ending = Some(Ending::Confirmed);
        for ((run_id, ..), table) in &self.tables {
            if let Some(position) = self.highest_positions.get(run_id) {
                table.run.confirm_through(*position);
            }
        }
    }

    /// Notes that it is to be deleted without a confirmation, and counts its rows. That
    /// comes before the delete, which may hang: then no loss goes uncounted.
    pub(crate) fn give_up(&mut self, state: &WriterState) {
        self.ending = Some(Ending::Lost);
        self.lose(state);
    }

    /// Notes that the receiver will never take it, before it is deleted.
    pub(crate) fn refuse(&mut self, reason: String, state: &WriterState) {
        state.run.report(|| LogRecord::RefusedFile {
            run_id: state.run.producer.run_id,
            source_run_id: self.name.run_id,
            file_number: self.name.number,
            reason,
        });
        self.give_up(state);
    }

    /// Counts the rows that the receiver has, once the file is gone.
    fn count_purged(&self) {
        if self.ending == Some(Ending::Confirmed) {
            for (key, table) in &self.tables {
                table.purge(self.rows.get(key).copied().unwrap_or_default());
            }
        }
    }

    /// Counts its rows as lost: each for its own run and table, or for the writer if that
    /// run has ended or was never here.
    fn lose(&self, state: &WriterState) {
        let mut tables = BTreeSet::new();
        let mut rows_lost: u64 = 0;
        for (key, rows) in &self.rows {
            let table = self.tables.get(key);
            if let Some(table) = table.filter(|table| table.run.phase() != Phase::Ended) {
                table.fail(FailureKind::AfterStore, *rows);
            } else {
                tables.insert(format!("{}.{}", key.1, key.2));
                rows_lost = rows_lost.saturating_add(*rows);
            }
        }
        if rows_lost > 0 {
            state.swept_rows_lost.fetch_add(rows_lost, Relaxed);
            state.run.report(|| LogRecord::SweptFileLost {
                run_id: state.run.producer.run_id,
                source_run_id: self.name.run_id,
                tables: tables.into_iter().collect(),
                rows_lost,
            });
        }
    }
}

impl FileName {
    pub(crate) fn path(self, root: &Root) -> PathBuf {
        root.folder.join(self.to_string())
    }

    fn open(self, root: &Root) -> Result<Store, StoreError> {
        Store::open(&self.path(root), self.run_id, self.number)
    }
}

/// The place of a closed file: earlier writers' files, then this writer's own, each in the
/// order of their names.
type Place = (bool, FileName);

/// The files in the root folder that this writer answers for, except the open one.
#[derive(Debug)]
pub(crate) struct Files {
    run_id: Uuid,
    last_number: u64,
    /// The closed files, oldest first.
    closed: BTreeMap<Place, DataFile>,
    /// The one that is being pushed.
    pushing: Option<Place>,
    /// Files that something went wrong with. They are tried again with the next file that
    /// closes or is deleted.
    unsettled: Vec<DataFile>,
}

impl Files {
    pub(crate) const fn new(run_id: Uuid) -> Self {
        Self {
            run_id,
            last_number: 0,
            closed: BTreeMap::new(),
            pushing: None,
            unsettled: Vec::new(),
        }
    }

    /// A new file of this writer. A number is never used twice, not even if the file could
    /// not be made.
    pub(crate) const fn next(&mut self) -> DataFile {
        self.last_number = self.last_number.saturating_add(1);
        DataFile::new(FileName {
            run_id: self.run_id,
            number: self.last_number,
        })
    }

    /// The files that could not be settled before.
    pub(crate) fn take_unsettled(&mut self) -> Vec<DataFile> {
        std::mem::take(&mut self.unsettled)
    }

    /// Takes in a closed file, to be pushed in its turn.
    pub(crate) fn add_closed(&mut self, file: DataFile) {
        let own = file.name.run_id == self.run_id;
        self.closed.insert((own, file.name), file);
    }

    /// Takes in what became of a file.
    pub(crate) fn take_in(&mut self, mut file: DataFile, settled: Settled, state: &WriterState) {
        match settled {
            Settled::Closed(closed) => {
                file.size = closed.size;
                file.rows = closed.rows;
                self.add_closed(file);
            }
            Settled::Gone => file.count_purged(),
            Settled::Kept => self.unsettled.push(file),
            Settled::Undeleted => {
                state.delete_failed();
                self.unsettled.push(file);
            }
        }
    }

    /// Bytes on disk of this writer's own files, without the open one.
    pub(crate) fn own_size(&self) -> u64 {
        self.size_of(|file| file.name.run_id == self.run_id)
    }

    fn size_of(&self, counts: impl Fn(&DataFile) -> bool) -> u64 {
        let files = self.closed.values().chain(&self.unsettled);
        files
            .filter(|file| counts(file))
            .fold(0, |sum, file| sum.saturating_add(file.size))
    }
}

/// Pushing: one file at a time, the oldest first.
impl Files {
    /// Whether a push could begin.
    pub(crate) fn can_push(&self) -> bool {
        self.pushing.is_none() && !self.closed.is_empty()
    }

    pub(crate) fn all_pushed(&self) -> bool {
        self.closed.is_empty()
    }

    /// The oldest file, if a push of it begins now.
    pub(crate) fn begin_push(&mut self) -> Option<FileName> {
        if !self.can_push() {
            return None;
        }
        self.pushing = self.closed.first_key_value().map(|(place, _)| *place);
        self.pushing.map(|(_, name)| name)
    }

    /// Takes out the file whose push has ended.
    pub(crate) fn end_push(&mut self) -> Option<DataFile> {
        let mut file = self.closed.remove(&self.pushing.take()?)?;
        file.awaits_push = false;
        Some(file)
    }
}

/// The disk limits.
impl Files {
    /// Takes out the files that have to go while `open` more bytes are in use, the oldest
    /// first.
    pub(crate) fn take_over_limit(&mut self, open: u64, config: &Config) -> Vec<DataFile> {
        let mut taken = Vec::new();
        while let Some(place) = self.next_to_go(open, config)
            && let Some(file) = self.closed.remove(&place)
        {
            taken.push(file);
        }
        taken
    }

    /// Whether the open file must close for a limit: no closed file can go, and none that
    /// was closed for this still waits for its push.
    pub(crate) fn must_close_open(&self, open: u64, config: &Config) -> bool {
        let over = self.over_limits(open, config) != (false, false);
        let waits = self.closed.values().any(|file| file.awaits_push);
        over && !waits && self.next_to_go(open, config).is_none()
    }

    /// The oldest closed file that can go. One that is being pushed is passed over.
    fn next_to_go(&self, open: u64, config: &Config) -> Option<Place> {
        let (own_over, root_over) = self.over_limits(open, config);
        let can_go = |(place, file): &(&Place, &DataFile)| {
            let helps = root_over || (own_over && place.0);
            helps && !file.awaits_push && self.pushing != Some(**place)
        };
        self.closed.iter().find(can_go).map(|(place, _)| *place)
    }

    /// Whether this writer's own files are over their limit, and whether all are over the
    /// root's. A file that could not be deleted does not count: it would cost the others,
    /// one by one, for nothing.
    fn over_limits(&self, open: u64, config: &Config) -> (bool, bool) {
        let stays = |file: &DataFile| file.ending.is_none();
        let own = self.size_of(|file| stays(file) && file.name.run_id == self.run_id);
        let all = self.size_of(stays);
        (
            own.saturating_add(open) > config.run_disk_limit,
            all.saturating_add(open) > config.root_disk_limit,
        )
    }
}

#[cfg(test)]
#[path = "files_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
