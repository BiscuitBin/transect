//! Transect's Rust facade. The Python binding uses these types to declare tables,
//! establish runs, submit rows and inspect diagnostics. All run state lives in the core.
//!
//! ```
//! use transect::{Column, ColumnType, Config, Confluence, TableDefinition, Value, WriteOutcome};
//! let client = Confluence::new(Config::default())?;
//! let table = client.declare(TableDefinition::time_series("app", "events", vec![
//!     Column::new("count", ColumnType::Integer, true),
//! ]))?;
//! let run = client.establish_fake(None)?;
//! let row = [("count".to_owned(), Value::Integer(7))].into();
//! assert_eq!(client.get_client().write(&table, row), WriteOutcome::Accepted);
//! run.end()?;
//! let snapshot = client.diagnostics().run.unwrap();
//! assert_eq!(snapshot.table("app", "events").unwrap().accepted, 1);
//! # Ok::<(), transect::Error>(())
//! ```

#[doc(inline)]
pub use libtransect::{
    Attribution, Client, Column, ColumnType, CompactJson, Component, Config, Confluence,
    Diagnostics, DiscardCounters, Error, FailureCounts, FakeRecords, Host, LogLevel, LogRecord,
    LogSink, ProducerSettings, Production, ProductionDiagnostics, PushStatus, RecordedWrite,
    RowValues, Run, RunSnapshot, Table, TableCounters, TableDefinition, TableKind, TenantPath,
    TenantScope, TenantValue, Value, WriteOutcome, WriteValues, WriterStatus, after_fork_in_child,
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
