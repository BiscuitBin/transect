//! Opening, closing, recovering, reading and deleting a database file as a whole.

use super::{error::StoreError, layout::quoted};
use duckdb::{AccessMode, Config, Connection, params, types::Type};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, ErrorKind::NotFound},
    path::{Path, PathBuf},
};
use uuid::Uuid;

/// What the bundled `DuckDB` adds to a file's name for the logs it keeps beside it.
const LOGS: [&str; 3] = ["wal", "wal.checkpoint", "wal.recovery"];

/// The length of the headers that `DuckDB` writes, in three steps, to make a file.
const HEADERS: u64 = 3 * 4096;

/// How many rows there are, by run id, namespace and table.
pub(crate) type RowCounts = BTreeMap<(Uuid, String, String), u64>;

/// A file that is never written again.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ClosedFile {
    pub(crate) size: u64,
    /// The rows in it, without the keyed ones that another has replaced. So a run that
    /// stored rows in the file may have none here.
    pub(crate) rows: RowCounts,
}

/// The most memory that an open file takes.
pub(super) const MEMORY: &str = "128MiB";

/// The same while a log is replayed. That needs more than writing the log did, so with the
/// same limit a file that had reached it could never be closed.
const REPLAY_MEMORY: &str = "1GiB";

/// Opens a file with one thread, a memory limit, and nothing from outside it.
pub(super) fn connect(path: &Path, mode: AccessMode, memory: &str) -> duckdb::Result<Connection> {
    // No such folder is made: `DuckDB` finds no extension there, and may load none.
    let extensions = path.with_added_extension("extensions");
    let config = Config::default()
        .access_mode(mode)?
        .threads(1)?
        // A pool of its own, four for each CPU by default.
        .with("async_threads", "0")?
        .max_memory(memory)?
        .enable_autoload_extension(false)?
        .with("autoinstall_known_extensions", "false")?
        .with("extension_directory", extensions.to_string_lossy())?
        .with("allow_persistent_secrets", "false")?
        .enable_external_access(false)?;
    Connection::open_with_flags(path, config)
}

/// Closes with the calls that return an error: a drop would hide it.
pub(super) fn checkpoint_and_close(db: Connection) -> duckdb::Result<()> {
    db.execute_batch("CHECKPOINT")?;
    db.close().map_err(|(_, error)| error)
}

/// A closed file is pushed alone, so nothing may be left in a log.
pub(super) fn refuse_log(path: &Path) -> io::Result<()> {
    if has_log(path)? {
        return Err(io::Error::other("a log is left beside a closed file"));
    }
    Ok(())
}

fn has_log(path: &Path) -> io::Result<bool> {
    for log in LOGS {
        if path.with_added_extension(log).try_exists()? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The bytes on disk of a file and its logs, as far as they can be read.
pub(crate) fn size_on_disk(path: &Path) -> u64 {
    let logs = LOGS.map(|log| path.with_added_extension(log));
    logs.iter()
        .map(PathBuf::as_path)
        .chain([path])
        .filter_map(|file| fs::metadata(file).ok())
        .map(|file| file.len())
        .fold(0, u64::saturating_add)
}

/// Closes a file that an earlier writer left, or whose close failed, where it is, and
/// reads what is in it. Its name gives the run id and the number it must hold.
///
/// An error that [`is_damage`](StoreError::is_damage) means that it never can be. A file
/// whose writer was killed while making it is closed and has no rows.
pub(crate) fn recover(
    path: &Path,
    run_id: Uuid,
    file_number: u64,
) -> Result<ClosedFile, StoreError> {
    let rows = if fs::metadata(path)?.len() < HEADERS {
        RowCounts::new()
    } else {
        replay_log(path)?;
        read_rows(path, run_id, file_number)?
    };
    Ok(ClosedFile {
        size: size_on_disk(path),
        rows,
    })
}

fn replay_log(path: &Path) -> Result<(), StoreError> {
    if !has_log(path)? {
        return Ok(());
    }
    checkpoint_and_close(connect(path, AccessMode::ReadWrite, REPLAY_MEMORY)?)?;
    // A log cut off in its first entry holds nothing, and `DuckDB` leaves it there.
    delete_logs(path)?;
    Ok(())
}

fn read_rows(path: &Path, run_id: Uuid, file_number: u64) -> Result<RowCounts, StoreError> {
    // Not a byte of a closed file may change.
    let db = connect(path, AccessMode::ReadOnly, MEMORY)?;
    let made: bool = db.query_row("SELECT count(*) > 0 FROM duckdb_tables()", [], |found| {
        found.get(0)
    })?;
    if !made {
        return Ok(RowCounts::new());
    }
    let header = r#"SELECT count(*) = 1 AND bool_and(layout_version = 1 AND run_id = ?::UUID
        AND file_number = ?) FROM "transect"."file""#;
    let named = params![run_id.to_string(), file_number];
    let matches: Option<bool> = db.query_row(header, named, |found| found.get(0))?;
    if matches != Some(true) {
        return Err(StoreError::Foreign(
            "the file does not hold what its name says",
        ));
    }
    Ok(count_rows(&db)?)
}

/// Counts the data rows of each run in each table.
pub(super) fn count_rows(db: &Connection) -> duckdb::Result<RowCounts> {
    let mut counts = RowCounts::new();
    let mut tables = db.prepare(r#"SELECT "namespace", "name" FROM "transect"."tables""#)?;
    let tables = tables.query_map([], |found| Ok((found.get(0)?, found.get(1)?)))?;
    for table in tables {
        let (namespace, name): (String, String) = table?;
        let mut runs = db.prepare(&format!(
            "SELECT _transect_run_id::VARCHAR, count(*) FROM {}.{} GROUP BY 1",
            quoted(&namespace),
            quoted(&name)
        ))?;
        let mut runs = runs.query([])?;
        while let Some(found) = runs.next()? {
            let run_id: String = found.get(0)?;
            let run_id = Uuid::parse_str(&run_id).map_err(|error| {
                duckdb::Error::FromSqlConversionFailure(0, Type::Text, error.into())
            })?;
            let key = (run_id, namespace.clone(), name.clone());
            counts.insert(key, found.get(1)?);
        }
    }
    Ok(counts)
}

/// Deletes a file and everything `DuckDB` keeps beside it. The file itself goes last, so
/// that what is left after a failure is still found by its name.
pub(crate) fn delete(path: &Path) -> io::Result<()> {
    delete_logs(path)?;
    ignore_missing(fs::remove_dir_all(path.with_added_extension("tmp")))?;
    ignore_missing(fs::remove_file(path))
}

fn delete_logs(path: &Path) -> io::Result<()> {
    for log in LOGS {
        ignore_missing(fs::remove_file(path.with_added_extension(log)))?;
    }
    Ok(())
}

fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == NotFound => Ok(()),
        other => other,
    }
}
