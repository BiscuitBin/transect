//! Mark only positive evidence that a source file is missing or cannot be read as a database.
//! Transport errors can have the same OS kinds, so their origin matters.
use std::io;

#[derive(Debug)]
struct Unreadable(io::Error);

impl std::fmt::Display for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for Unreadable {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

fn marked(error: io::Error) -> io::Error {
    io::Error::new(error.kind(), Unreadable(error))
}

pub(crate) fn unreadable(error: &io::Error) -> bool {
    matches!(error.get_ref(), Some(cause) if cause.is::<Unreadable>())
}

pub(crate) fn local(error: io::Error) -> io::Error {
    match error.kind() {
        io::ErrorKind::NotFound
        | io::ErrorKind::NotADirectory
        | io::ErrorKind::IsADirectory
        | io::ErrorKind::UnexpectedEof => marked(error),
        _ => error,
    }
}

pub(crate) fn invalid(reason: &'static str) -> io::Error {
    marked(io::Error::new(io::ErrorKind::InvalidData, reason))
}

pub(crate) fn database(error: duckdb::Error) -> io::Error {
    // duckdb_open_ext returns only text, even for an OS error. A general IO
    // error (including one opening a WAL), OOM, or an unknown diagnosis must
    // leave the file eligible for retry. These are the bundled engine's
    // diagnoses of invalid storage, and of an inconsistent table inventory.
    let damaged = match &error {
        duckdb::Error::DuckDBFailure(_, Some(message)) => database_damage(message),
        duckdb::Error::InvalidColumnType(..)
        | duckdb::Error::IntegralValueOutOfRange(..)
        | duckdb::Error::UnsignedIntegralValueOutOfRange(..)
        | duckdb::Error::FromSqlConversionFailure(..) => true,
        _ => false,
    };
    if damaged {
        marked(io::Error::new(io::ErrorKind::InvalidData, error))
    } else {
        io::Error::other(error)
    }
}

fn database_damage(message: &str) -> bool {
    let (kind, detail) = message.split_once(": ").unwrap_or_default();
    match kind {
        "Data Corruption Error"
        | "Serialization Error"
        | "Catalog Error"
        | "Binder Error"
        | "Conversion Error" => true,
        "IO Error" => {
            detail.ends_with("not a valid DuckDB database file!")
                || [
                    "Trying to read a database file with storage version number ",
                    "Could not read enough bytes from file ",
                    "Failed to read WAL of version ",
                    "Failed to read WAL: the WAL is marked as encrypted",
                    "WAL does not match database file.",
                    "This WAL was created for this database file, but the WAL checkpoint iteration",
                ]
                .iter()
                .any(|prefix| detail.starts_with(prefix))
        }
        _ => false,
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;

    #[test]
    fn a_duckdb_open_or_read_error_must_diagnose_database_damage_to_delete() {
        for message in [
            "IO Error: Cannot open file \"00000001.duckdb.wal\": Too many open files",
            "IO Error: Could not read from file \"00000001.duckdb\": Input/output error",
            "Out of Memory Error: failed to allocate data",
            "unknown engine failure",
        ] {
            assert!(!database_damage(message), "{message}");
        }
        for message in [
            "IO Error: The file is not a valid DuckDB database file!",
            "IO Error: Could not read enough bytes from file \"00000001.duckdb\": attempted to read 4096 bytes from location 0",
            "Data Corruption Error: Corrupt database file: checksum mismatch",
            "Serialization Error: Corrupt WAL file: found an empty entry",
            "IO Error: WAL does not match database file.",
        ] {
            assert!(database_damage(message), "{message}");
        }
    }
}
