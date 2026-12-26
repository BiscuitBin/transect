//! The core of Transect's in-application client: declared tables, runs, handles, the
//! check of every write, the counters and the host's log records.
//!
//! A [`Confluence`] holds the tables. A [`Run`] of it takes the rows that are written
//! through a [`Client`]. A fake run keeps them for a test. A production run stores them in
//! database files under a root folder and pushes each file to a receiver, on a thread of
//! its own.

mod client;
mod config;
mod confluence;
mod consumer;
mod counts;
mod definition;
mod diagnostics;
mod error;
mod fake;
mod files;
mod host_log;
mod json;
// Temporary: it uses the dependencies that no real code uses yet. The milestone that
// makes the last one real deletes `probe.rs`, `probe_tests.rs` and this item.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "a probe that only its own tests call")
)]
mod probe;
mod producer;
mod push;
mod queue;
mod row;
mod run;
mod runtime;
mod store;
#[cfg(test)]
mod support;
mod sync;
mod value;
mod wait;

pub use client::{Client, RecordPlace, WriteOutcome};
pub use config::Config;
pub use confluence::{Confluence, Run, Table, after_fork_in_child};
pub use definition::{Column, Component, TableDefinition, TableKind};
pub use diagnostics::{
    Diagnostics, Discards, FileDiagnostics, ProductionDiagnostics, PushStatus, Role,
    RunDiagnostics, TableDiagnostics, WriterStatus,
};
pub use error::Error;
pub use fake::{FakeRecords, RecordedWrite};
pub use host_log::{FailureKind, HostLog, LogPhase, LogRecord};
pub use json::{Json, JsonText, MAX_JSON_DEPTH};
pub use producer::{Host, Producer, Production};
pub use row::{Attribution, RowValues, Tenant, TenantValue, WriteValues};
pub use value::{ColumnType, Value};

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
