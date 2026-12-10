//! The core of Transect's in-application client.
//!
//! Declare tables on a shared confluence. Its production run owns the writer,
//! the claimed directory and the final hand-over of its closed database.

mod claim;
mod client;
mod config;
mod definition;
mod error;
mod logging;
mod producer;
mod push;
mod queue;
mod run;
mod store;
mod value;
mod writer;

pub use client::{Client, Confluence, Table, WriteOutcome};
pub use config::Config;
pub use definition::{Column, Component, TableDefinition, TableKind, TenantScope};
pub use error::Error;
pub use logging::{LogLevel, LogRecord, LogSink};
use producer::Producer;
pub use producer::{Host, ProducerSettings, Production};
pub use run::Run;
pub use value::{ColumnType, CompactJson, Value};

#[cfg(test)]
mod checks;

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
