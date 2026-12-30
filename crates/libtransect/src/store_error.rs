use std::{fmt, io};

/// Why a database file could not be opened, written, closed or read.
#[derive(Debug)]
pub(crate) enum StoreError {
    /// What `DuckDB` said.
    Database(duckdb::Error),
    /// The operating system refused.
    Io(io::Error),
    /// The file is not one the client can have left.
    Foreign(&'static str),
}

impl StoreError {
    /// Whether the error proves that the file itself is no good. Any other failure, such
    /// as no memory, no space, too many open files or one not known here, may pass.
    pub(crate) fn is_damage(&self) -> bool {
        match self {
            Self::Database(error) => match error {
                duckdb::Error::DuckDBFailure(_, Some(message)) => names_damage(message),
                // A value that the layout does not allow where it was found.
                duckdb::Error::InvalidColumnType(..)
                | duckdb::Error::FromSqlConversionFailure(..) => true,
                _ => false,
            },
            Self::Io(_) => false,
            Self::Foreign(_) => true,
        }
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Database(error) => error.fmt(f),
            Self::Io(error) => error.fmt(f),
            Self::Foreign(reason) => f.write_str(reason),
        }
    }
}

impl From<duckdb::Error> for StoreError {
    fn from(error: duckdb::Error) -> Self {
        Self::Database(error)
    }
}

impl From<io::Error> for StoreError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Whether a commit that gave this error is in the file all the same: only the checkpoint
/// after it failed, and the database must be opened again.
pub(super) fn is_durable(error: &duckdb::Error) -> bool {
    let durable = "FATAL Error: Transaction COMMIT succeeded and is durable, ";
    matches!(error, duckdb::Error::DuckDBFailure(_, Some(message)) if message.starts_with(durable))
}

/// Whether a message of the bundled `DuckDB` diagnoses damage. It gives an error of the
/// operating system as text too, so only what is known to mean damage counts.
fn names_damage(message: &str) -> bool {
    let (kind, detail) = message.split_once(": ").unwrap_or_default();
    match kind {
        "Data Corruption Error"
        | "Serialization Error"
        | "Catalog Error"
        | "Binder Error"
        | "Conversion Error" => true,
        "IO Error" => {
            let detail = replay_cause(detail);
            detail.ends_with("not a valid DuckDB database file!")
                || [
                    "Trying to read a database file with storage version number ",
                    "Could not read enough bytes from file ",
                    "Failed to read WAL of version ",
                    "Failed to decode LEB128 integer: data may be corrupt",
                    "WAL does not match database file.",
                    "This WAL was created for this database file, but the WAL checkpoint iteration",
                ]
                .iter()
                .any(|start| detail.starts_with(start))
        }
        _ => false,
    }
}

/// What went wrong while a log was replayed, without the log's path before it. The path
/// is given as it is, so if it could end in two places nothing is concluded.
fn replay_cause(detail: &str) -> &str {
    let Some(replay) = detail.strip_prefix("Failure while replaying WAL file \"") else {
        return detail;
    };
    match replay.split_once("\": ") {
        Some((_, cause)) if !cause.contains("\": ") => cause,
        _ => "",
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
    fn a_shortage_or_an_unknown_failure_is_not_damage() {
        for message in [
            "IO Error: Cannot open file \"1.duckdb.wal\": Too many open files",
            "IO Error: Could not write file \"1.duckdb\": No space left on device",
            "IO Error: Failure while replaying WAL file \"/r/1.duckdb.wal\": Could not read from file \"/r/1.duckdb.wal\": Input/output error",
            "IO Error: Could not get working directory!",
            "Out of Memory Error: failed to allocate data of size 32.0 KiB",
            "an unknown failure",
        ] {
            assert!(!names_damage(message), "{message}");
        }
        assert!(!StoreError::from(io::Error::from_raw_os_error(28)).is_damage());
        assert!(!StoreError::from(duckdb::Error::InvalidQuery).is_damage());
    }

    #[test]
    fn a_diagnosis_of_the_file_is_damage() {
        for message in [
            "IO Error: The file \"/r/1.duckdb\" exists, but it is not a valid DuckDB database file!",
            "IO Error: Could not read enough bytes from file \"1.duckdb\": attempted to read 4096 bytes from location 0",
            "Data Corruption Error: Failure while replaying WAL file \"/r/1.duckdb.wal\": Corrupt WAL file",
            "Serialization Error: Corrupt WAL file: found an empty entry",
            "IO Error: Trying to read a database file with storage version number 99, but we can only read storage versions between 64 and 68.",
            "IO Error: Failure while replaying WAL file \"/r/1.duckdb.wal\": Failed to read WAL of version 9 - can only read version 1, 2 and 3 (encrypted)",
            "IO Error: Failure while replaying WAL file \"/r: x/1.duckdb.wal\": WAL does not match database file.",
        ] {
            assert!(names_damage(message), "{message}");
        }
        let error = StoreError::Foreign("another file");
        assert!(error.is_damage());
        assert_eq!(error.to_string(), "another file");
    }

    #[test]
    fn a_path_that_reads_like_a_diagnosis_proves_nothing() {
        let path = "/r\": WAL does not match database file./1.duckdb.wal";
        let message = format!(
            "IO Error: Failure while replaying WAL file \"{path}\": Could not read from file \"{path}\": Input/output error"
        );
        assert!(!names_damage(&message), "{message}");
    }
}
