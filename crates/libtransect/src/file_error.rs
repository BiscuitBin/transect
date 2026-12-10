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

/// `DuckDB` can erase errno when it reports an OS shortage while opening a file.
pub(crate) fn shortage(error: &io::Error) -> bool {
    if matches!(error.raw_os_error(), Some(4 | 12 | 23 | 24 | 28))
        || matches!(
            error.kind(),
            io::ErrorKind::OutOfMemory
                | io::ErrorKind::StorageFull
                | io::ErrorKind::Interrupted
                | io::ErrorKind::WouldBlock
        )
    {
        return true;
    }
    let message = error.to_string();
    message.starts_with("Out of Memory Error:")
        || [
            "Too many open files",
            "Could not get working directory!",
            "Cannot allocate memory",
            "No space left on device",
            "Resource temporarily unavailable",
        ]
        .iter()
        .any(|shortage| message.contains(shortage))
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

fn replay_diagnosis(detail: &str) -> &str {
    let Some(replay) = detail.strip_prefix("Failure while replaying WAL file \"") else {
        return detail;
    };
    // DuckDB inserts the path verbatim. Multiple closing delimiters make
    // the diagnosis ambiguous, so use the ordinary retry policy.
    match replay.split_once("\": ") {
        Some((path, cause))
            if [".wal", ".wal.checkpoint", ".wal.recovery"]
                .iter()
                .any(|suffix| path.ends_with(suffix))
                && !cause.contains("\": ") =>
        {
            cause
        }
        _ => "",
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
            let detail = replay_diagnosis(detail);
            detail.ends_with("not a valid DuckDB database file!")
                || [
                    "Trying to read a database file with storage version number ",
                    "Could not read enough bytes from file ",
                    "Failed to read WAL of version ",
                    "Failed to decode LEB128 integer: data may be corrupt",
                    "Data corruption detected,",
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
    fn operating_system_and_duckdb_resource_shortages_are_exempt_from_the_open_bound() {
        for number in [4, 12, 23, 24, 28] {
            assert!(shortage(&io::Error::from_raw_os_error(number)));
        }
        for kind in [
            io::ErrorKind::OutOfMemory,
            io::ErrorKind::StorageFull,
            io::ErrorKind::Interrupted,
            io::ErrorKind::WouldBlock,
        ] {
            assert!(shortage(&kind.into()));
        }
        for message in [
            "IO Error: Could not open file: Too many open files",
            "IO Error: Could not get working directory!",
            "IO Error: Cannot allocate memory",
            "IO Error: No space left on device",
            "IO Error: Resource temporarily unavailable",
            "Out of Memory Error: failed to allocate a block",
        ] {
            assert!(shortage(&io::Error::other(message)));
        }
        assert!(!shortage(&io::Error::other("unrecognised")));
    }

    #[test]
    fn a_duckdb_open_or_read_error_must_diagnose_database_damage_to_delete() {
        for message in [
            "IO Error: Cannot open file \"00000001.duckdb.wal\": Too many open files",
            "IO Error: Failure while replaying WAL file \"/r/1.duckdb.wal\": Could not read from file \"/r/1.duckdb.wal\": Input/output error",
            "IO Error: Could not get working directory!",
            "Out of Memory Error: failed to allocate data",
            "unknown engine failure",
        ] {
            assert!(!database_damage(message), "{message}");
        }
        for message in [
            "IO Error: The file \"/r/1.duckdb\" exists, but it is not a valid DuckDB database file!",
            "IO Error: Could not read enough bytes from file \"00000001.duckdb\": attempted to read 4096 bytes from location 0",
            "Data Corruption Error: Failure while replaying WAL file \"/r/1.duckdb.wal\": Corrupt WAL file: entry at byte position 725 computed checksum 1 does not match stored checksum 2",
            "Serialization Error: Corrupt WAL file: found an empty entry",
            "IO Error: Failure while replaying WAL file \"/r: x/1.duckdb.wal\": WAL does not match database file.",
            "IO Error: Failure while replaying WAL file \"/r/1.duckdb.wal\": Failed to decode LEB128 integer: data may be corrupt",
            "IO Error: Data corruption detected, read of length_in_bytes (16) would exceed buffer capacity",
        ] {
            assert!(database_damage(message), "{message}");
        }
    }

    #[test]
    fn an_ambiguous_quoted_wal_path_cannot_turn_an_io_error_into_damage() {
        for path in [
            "/r\": Data corruption detected, directory/1.duckdb.wal",
            "/r.wal\": WAL does not match database file./1.duckdb.wal",
        ] {
            let message = format!(
                "IO Error: Failure while replaying WAL file \"{path}\": Could not read from file \"{path}\": Input/output error"
            );
            assert!(!database_damage(&message), "{message}");
        }
    }
}
