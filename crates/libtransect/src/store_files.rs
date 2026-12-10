//! Opening, inspecting, checkpointing and removing a claimed `DuckDB` file.

use super::{FileRows, layout::identifier};
use crate::file_error;
use duckdb::{AccessMode, Config, Connection};
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

fn config(mode: AccessMode) -> duckdb::Result<Config> {
    Config::default()
        .access_mode(mode)?
        .threads(1)?
        // This pool is independent of query threads and defaults to four per CPU.
        .with("async_threads", "0")?
        .max_memory("128MiB")?
        .enable_autoload_extension(false)?
        .with("allow_persistent_secrets", "false")?
        .enable_external_access(false)
}

pub(crate) fn connection(path: &Path, mode: AccessMode) -> io::Result<Connection> {
    let options = config(mode).map_err(io::Error::other)?;
    Connection::open_with_flags(path, options).map_err(file_error::database)
}

// These are the three WAL paths used by the pinned DuckDB storage manager.
const LOG_SUFFIXES: [&str; 3] = ["wal", "wal.checkpoint", "wal.recovery"];

fn file_bytes(path: &Path) -> u64 {
    fs::symlink_metadata(path)
        .ok()
        .filter(fs::Metadata::is_file)
        .map_or(0, |m| m.len())
}

pub(crate) fn rotation_size(path: &Path) -> u64 {
    LOG_SUFFIXES
        .iter()
        .map(|suffix| file_bytes(&path.with_added_extension(suffix)))
        .fold(file_bytes(path), u64::saturating_add)
}

/// Best-effort snapshot of this database, its logs and its temporary spill files.
/// A checkpoint or deletion can remove a companion between directory and metadata reads.
pub(crate) fn database_size(path: &Path) -> u64 {
    let entries = spill_files(&path.with_added_extension("tmp")).unwrap_or_default();
    entries
        .iter()
        .map(|p| file_bytes(p))
        .fold(rotation_size(path), u64::saturating_add)
}

fn has_log(path: &Path) -> io::Result<bool> {
    let mut found = false;
    for suffix in LOG_SUFFIXES {
        match fs::symlink_metadata(path.with_added_extension(suffix)) {
            Ok(m) if m.is_file() => found = true,
            Ok(_) => {
                return Err(file_error::invalid("invalid WAL path"));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
    }
    Ok(found)
}

pub(super) fn checkpoint_and_close(db: Connection, path: &Path) -> io::Result<()> {
    checkpoint(db)?;
    if has_log(path)? {
        return Err(io::Error::other(
            "DuckDB left a WAL after checkpoint and close",
        ));
    }
    Ok(())
}

fn checkpoint(db: Connection) -> io::Result<()> {
    db.execute_batch("CHECKPOINT")
        .map_err(file_error::database)?;
    db.close().map_err(|(_, error)| file_error::database(error))
}

/// An own file can use its writer's row counts only if its log replayed completely.
pub(crate) fn recover_file(path: &Path) -> io::Result<()> {
    recover(path, |_| {
        Err(file_error::invalid(
            "DuckDB could not replay the file's log",
        ))
    })
    .map_err(file_error::local)
}

fn recover(path: &Path, unreplayed: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    if !needs_recovery(path)? {
        return Ok(());
    }
    checkpoint(connection(path, AccessMode::ReadWrite)?)?;
    // A torn first entry can leave the main WAL untouched. Only a sweeper
    // inventories the recovered database before using its row counts.
    let wal = path.with_added_extension("wal");
    if wal.try_exists()? {
        unreplayed(&wal)?;
    }
    if has_log(path)? {
        return Err(io::Error::other("DuckDB left a log after recovery"));
    }
    Ok(())
}

fn needs_recovery(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path.with_added_extension("tmp")) {
        Ok(m) if !m.is_dir() => {
            return Err(file_error::invalid("invalid spill directory"));
        }
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => (),
    }
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(file_error::invalid("invalid database path"));
    }
    // Read through std before the engine opens the database. This preserves
    // errno for missing, short, inaccessible and resource-starved files.
    fs::File::open(path)?.read_exact(&mut [0; 12])?;
    has_log(path)
}

#[cfg(test)]
pub(crate) fn inspect_file(path: &Path) -> io::Result<FileRows> {
    inspect_with(path, remove_unreplayed_log)
}

/// Inventory physical rows after settling any unreplayed main WAL under the run gate.
pub(crate) fn inspect_with(
    path: &Path,
    unreplayed: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<FileRows> {
    recover(path, unreplayed).map_err(file_error::local)?;
    let db = connection(path, AccessMode::ReadOnly)?;
    inventory(&db).map_err(file_error::database)
}

pub(crate) fn remove_unreplayed_log(wal: &Path) -> io::Result<()> {
    ignore_missing(unlink_regular(wal))
}

#[cfg(test)]
pub(crate) fn count_rows(path: &Path) -> io::Result<u64> {
    Ok(inspect_file(path)?.tables.values().sum())
}

fn inventory(db: &Connection) -> duckdb::Result<FileRows> {
    let manifest: bool = db.query_row(
        "SELECT EXISTS (SELECT 1 FROM duckdb_tables() WHERE schema_name = 'transect' AND table_name = 'tables')",
        [], |row| row.get(0),
    )?;
    let mut rows = FileRows::default();
    if !manifest {
        return Ok(rows);
    }
    let mut stmt = db.prepare(r#"SELECT "namespace", "name" FROM "transect"."tables""#)?;
    let tables = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for pair in tables {
        let (namespace, name) = pair?;
        let sql = format!(
            r#"SELECT count(*), max("_transect_position") FROM {}.{}"#,
            identifier(&namespace),
            identifier(&name)
        );
        let (count, high): (u64, Option<i64>) =
            db.query_row(&sql, [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if count > 0 {
            rows.tables.insert((namespace, name), count);
            rows.highest = rows.highest.max(high.unwrap_or_default());
        }
    }
    Ok(rows)
}

// DuckDB names spill files duckdb_temp_<pid>_<instance>_{owner,block-*,storage_*}.
// Older bundled files used the same storage name without the owner prefix.
fn spill_name(name: &str) -> bool {
    let Some(tail) = name.strip_prefix("duckdb_temp_") else {
        return false;
    };
    let owned = tail.split_once('_').and_then(|(pid, tail)| {
        let (instance, name) = tail.split_once('_')?;
        (digits(pid) && digits(instance)).then_some(name)
    });
    let rest = owned.unwrap_or(tail);
    if rest == "owner" {
        return owned.is_some();
    }
    if let Some(block) = rest
        .strip_prefix("block-")
        .and_then(|s| s.strip_suffix(".block"))
    {
        return digits(block);
    }
    let Some((size, seq)) = rest
        .strip_prefix("storage_")
        .and_then(|s| s.strip_suffix(".tmp"))
        .and_then(|s| s.rsplit_once('-'))
    else {
        return false;
    };
    !size.is_empty() && size.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') && digits(seq)
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn spill_files(dir: &Path) -> io::Result<Vec<std::path::PathBuf>> {
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file() && entry.file_name().to_str().is_some_and(spill_name) {
            files.push(entry.path());
        }
    }
    Ok(files)
}

fn remove_spill(dir: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Ok(());
    }
    for file in spill_files(dir)? {
        ignore_missing(fs::remove_file(file))?;
    }
    match fs::remove_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(()),
        other => other,
    }
}

fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

// A link in a claimed location is foreign even when its name resembles a log.
fn unlink_regular(path: &Path) -> io::Result<()> {
    let kind = fs::symlink_metadata(path)?;
    if kind.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::IsADirectory,
            "directory occupies a database file path",
        ));
    }
    if kind.is_file() {
        fs::remove_file(path)?;
    }
    Ok(())
}

/// Keep the main file discoverable until companion cleanup has succeeded.
pub(crate) fn remove_files(path: &Path) -> io::Result<()> {
    for suffix in LOG_SUFFIXES {
        ignore_missing(unlink_regular(&path.with_added_extension(suffix)))?;
    }
    let tmp = path.with_added_extension("tmp");
    ignore_missing(remove_spill(&tmp))?;
    ignore_missing(unlink_regular(path))
}
