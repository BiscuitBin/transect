//! Opening, inspecting, checkpointing and removing a claimed `DuckDB` file.

use super::layout::identifier;
use duckdb::{AccessMode, Config, Connection};
use std::{fs, io, path::Path};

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
    Connection::open_with_flags(path, options).map_err(io::Error::other)
}

// These are the three WAL paths used by the pinned DuckDB storage manager.
const LOG_SUFFIXES: [&str; 3] = ["wal", "wal.checkpoint", "wal.recovery"];

fn file_bytes(path: &Path) -> u64 {
    fs::symlink_metadata(path)
        .ok()
        .filter(fs::Metadata::is_file)
        .map_or(0, |m| m.len())
}

/// Best-effort snapshot of this database, its logs and its temporary spill files.
/// A checkpoint or deletion can remove a companion between directory and metadata reads.
pub(crate) fn database_size(path: &Path) -> u64 {
    let logs = LOG_SUFFIXES
        .iter()
        .map(|suffix| file_bytes(&path.with_added_extension(suffix)));
    let spill = fs::read_dir(path.with_added_extension("tmp"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| file_bytes(&entry.path()));
    logs.chain(spill)
        .fold(file_bytes(path), u64::saturating_add)
}

fn has_log(path: &Path) -> io::Result<bool> {
    for suffix in LOG_SUFFIXES {
        if path.with_added_extension(suffix).try_exists()? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn checkpoint_and_close(db: Connection, path: &Path) -> io::Result<()> {
    db.execute_batch("CHECKPOINT").map_err(io::Error::other)?;
    db.close().map_err(|(_, error)| io::Error::other(error))?;
    if has_log(path)? {
        return Err(io::Error::other(
            "DuckDB left a WAL after checkpoint and close",
        ));
    }
    Ok(())
}

/// Inspect under the claim. Only a crash log permits reopening a sealed file for writes.
pub(crate) fn count_rows(path: &Path) -> io::Result<u64> {
    if has_log(path)? {
        fs::metadata(path)?;
        checkpoint_and_close(connection(path, AccessMode::ReadWrite)?, path)?;
    }
    let db = connection(path, AccessMode::ReadOnly)?;
    count_data_rows(&db).map_err(io::Error::other)
}

fn count_data_rows(db: &Connection) -> duckdb::Result<u64> {
    let manifest: bool = db.query_row(
        "SELECT EXISTS (SELECT 1 FROM duckdb_tables() WHERE schema_name = 'transect' AND table_name = 'tables')",
        [], |row| row.get(0),
    )?;
    if !manifest {
        return Ok(0);
    }
    let mut stmt = db.prepare(r#"SELECT "namespace", "name" FROM "transect"."tables""#)?;
    let tables = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut total = 0_u64;
    for pair in tables {
        let (namespace, name) = pair?;
        let sql = format!(
            "SELECT count(*) FROM {}.{}",
            identifier(&namespace),
            identifier(&name)
        );
        let count: u64 = db.query_row(&sql, [], |r| r.get(0))?;
        total = total.saturating_add(count);
    }
    Ok(total)
}

fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Keep the main file discoverable until companion cleanup has succeeded.
pub(crate) fn remove_files(path: &Path) -> io::Result<()> {
    for suffix in LOG_SUFFIXES {
        ignore_missing(fs::remove_file(path.with_added_extension(suffix)))?;
    }
    ignore_missing(fs::remove_dir_all(path.with_added_extension("tmp")))?;
    ignore_missing(fs::remove_file(path))
}
