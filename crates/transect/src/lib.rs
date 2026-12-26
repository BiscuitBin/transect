//! The Rust client API of Transect's in-application client.
//!
//! It is the core's API, unchanged: a host depends on this crate and never on the core.
//! A production run stores rows in database files and pushes each file to a receiver. A fake
//! run keeps them for a test:
//!
//! ```
//! use transect::{
//!     Column, ColumnType, Config, Confluence, TableDefinition, Value, WriteOutcome, WriteValues,
//! };
//!
//! let confluence = Confluence::new(Config::default())?;
//! let columns = vec![Column::new("path", ColumnType::Text, true)];
//! let requests = confluence.declare(TableDefinition::time_series("web", "requests", columns))?;
//!
//! let run = confluence.establish_fake()?;
//! let client = confluence.get_client(None);
//! let row = [("path".to_owned(), Value::Text("/".to_owned()))];
//! let outcome = client.write(&requests, WriteValues::Row(row.into()), None);
//! assert_eq!(outcome, WriteOutcome::Accepted);
//! run.end();
//! # Ok::<(), transect::Error>(())
//! ```

pub use libtransect::{
    Attribution, Client, Column, ColumnType, Component, Config, Confluence, Diagnostics, Discards,
    Error, FailureKind, FakeRecords, FileDiagnostics, Host, HostLog, Json, JsonText, LogPhase,
    LogRecord, MAX_JSON_DEPTH, Producer, Production, ProductionDiagnostics, PushStatus,
    RecordPlace, RecordedWrite, Role, RowValues, Run, RunDiagnostics, Table, TableDefinition,
    TableDiagnostics, TableKind, Tenant, TenantValue, Value, WriteOutcome, WriteValues,
    WriterStatus, after_fork_in_child,
};

/// The version of the client, which is the version of the core it is built on.
///
/// ```
/// assert_eq!(transect::version(), env!("CARGO_PKG_VERSION"));
/// assert_eq!(transect::version(), libtransect::version());
/// ```
#[must_use]
pub const fn version() -> &'static str {
    libtransect::version()
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::version;

    #[test]
    fn the_version_is_the_cores_and_the_manifests() {
        assert_eq!(version(), libtransect::version());
        assert_eq!(version(), env!("CARGO_PKG_VERSION"));
    }
}
