//! The Rust client API of Transect's in-application client.
//!
//! It is the core's API, unchanged: a host depends on this crate and never on the core.
//! A production run stores rows in database files and pushes each file to a receiver. A fake
//! run keeps them for a test.
//!
//! No Rust host is supported yet: this is what the Python client is built on, and it can still
//! change.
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
//!
//! A production run needs a root folder, the receiver's address and the name of the service.
//! Its end can wait: for the rows to be stored and, unless `final_push` is off, for the files
//! to be pushed. What went wrong is in the counters and in the log records:
//!
//! ```
//! use transect::{
//!     Column, ColumnType, Config, Confluence, Producer, Production, TableDefinition, Value,
//!     WriteValues,
//! };
//!
//! let config = Config::default();
//! # // A busy machine may need more than the two seconds of the default.
//! # let mut config = config;
//! # config.shutdown_timeout = std::time::Duration::from_secs(60);
//! let confluence = Confluence::new(config)?;
//! let columns = vec![Column::new("path", ColumnType::Text, true)];
//! let requests = confluence.declare(TableDefinition::time_series("web", "requests", columns))?;
//!
//! let root = std::env::temp_dir().join(format!("transect-example-{}", std::process::id()));
//! let mut production = Production::new(&root, "http://127.0.0.1:1", Producer::new("web"));
//! production.final_push = false;
//! let run = confluence.establish_production(&production)?;
//! let row = [("path".to_owned(), Value::Text("/".to_owned()))];
//! confluence.get_client(None).write(&requests, WriteValues::Row(row.into()), None);
//! run.end();
//!
//! let latest = confluence.diagnostics().run;
//! let counts = latest.and_then(|run| run.tables.into_values().next());
//! assert_eq!(counts.map(|table| (table.accepted, table.stored)), Some((1, 1)));
//! assert_eq!(confluence.host_log().take(), []);
//! # std::fs::remove_dir_all(&root)?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

pub use libtransect::{
    Attribution, Client, Column, ColumnType, Component, Config, Confluence, Diagnostics, Discards,
    Error, FailureKind, FakeRecords, FileDiagnostics, Host, HostLog, Json, JsonText, JsonWriter,
    LogPhase, LogRecord, MAX_JSON_DEPTH, Producer, Production, ProductionDiagnostics, PushStatus,
    RecordPlace, RecordedWrite, Role, RowValues, Run, RunDiagnostics, Table, TableDefinition,
    TableDiagnostics, TableKind, Tenant, TenantValue, Value, WriteOutcome, WriteValues,
    WriterStatus, after_fork_in_child, wait_for_disk,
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
