//! The core of Transect's in-application client.
//!
//! Declare tables on a shared confluence. Its production run owns the writer,
//! its claimed directory and the hand-over of its closed databases.

mod claim;
mod client;
mod config;
mod definition;
mod diagnostics;
mod error;
mod file_error;
mod files;
mod logging;
mod maintenance;
mod producer;
mod push;
mod push_line;
mod queue;
mod row;
mod run;
mod session;
mod store;
mod sweep;
mod value;
mod writer;

pub use client::{Client, Confluence, Table, WriteOutcome, after_fork_in_child};
pub use config::Config;
pub use definition::{Column, Component, TableDefinition, TableKind, TenantScope};
pub use diagnostics::{
    Diagnostics, DiscardCounters, FailureCounts, ProductionDiagnostics, PushStatus, RunSnapshot,
    TableCounters, WriterStatus,
};
pub use error::Error;
pub use logging::{LogLevel, LogRecord, LogSink};
use producer::Producer;
pub use producer::{Host, ProducerSettings, Production};
pub use row::{Attribution, RecordedWrite, RowValues, TenantPath, TenantValue, WriteValues};
pub use run::Run;
pub use session::FakeRecords;
pub use value::{ColumnType, CompactJson, Value};

#[cfg(test)]
mod checks;

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod semantics_tests;

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod lifecycle_tests;

/// The version of this crate, as the workspace manifest states it.
///
/// ```
/// assert_eq!(libtransect::version(), env!("CARGO_PKG_VERSION"));
/// ```
#[must_use]
pub const fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::version;

    #[test]
    fn the_version_is_the_manifests() {
        assert_eq!(version(), env!("CARGO_PKG_VERSION"));
    }
}
