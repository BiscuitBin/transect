use std::collections::BTreeMap;

/// Severity supplied to the host's logger.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum LogLevel {
    /// A failure or loss requiring attention.
    Warning,
}

/// A structured record for the host's logging facility.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct LogRecord {
    /// Host logging level.
    pub level: LogLevel,
    /// Stable event identifier.
    pub event: &'static str,
    /// Human-readable description.
    pub message: String,
    /// Event attributes. Counts and file numbers remain numeric.
    pub fields: BTreeMap<String, serde_json::Value>,
}

/// Receives core log records. Implementations used by a language binding
/// should enqueue the record for its own thread to emit.
pub trait LogSink: Send + Sync {
    /// Accept an owned record. Called without a client or queue lock.
    fn record(&self, record: LogRecord);
}

pub(crate) struct Silent;
impl LogSink for Silent {
    fn record(&self, _record: LogRecord) {}
}
