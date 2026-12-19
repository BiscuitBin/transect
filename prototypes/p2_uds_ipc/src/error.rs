use std::fmt;

/// Errors returned by both UDS IPC transports.
#[derive(Debug)]
pub enum IpcError {
    Io(std::io::Error),
    Arrow(arrow_schema::ArrowError),
    Timeout,
    Protocol(String),
}

pub type Result<T> = std::result::Result<T, IpcError>;

impl fmt::Display for IpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "I/O error: {err}"),
            Self::Arrow(err) => write!(f, "Arrow error: {err}"),
            Self::Timeout => write!(f, "receive timed out"),
            Self::Protocol(msg) => write!(f, "protocol error: {msg}"),
        }
    }
}

impl std::error::Error for IpcError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Arrow(err) => Some(err),
            Self::Timeout | Self::Protocol(_) => None,
        }
    }
}

impl From<std::io::Error> for IpcError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<rustix::io::Errno> for IpcError {
    fn from(err: rustix::io::Errno) -> Self {
        Self::Io(std::io::Error::from(err))
    }
}

impl From<arrow_schema::ArrowError> for IpcError {
    fn from(err: arrow_schema::ArrowError) -> Self {
        Self::Arrow(err)
    }
}

/// Diagnostic counters exposed by both `Consumer` implementations so tests can
/// observe mid-frame truncation and active connections without poking internals.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConsumerStats {
    /// Total client connections dropped cleanly or abnormally.
    pub closed_connections: usize,
    /// Connections that disconnected abruptly with a partially received frame.
    pub partial_frames_discarded: usize,
    /// Total truncated bytes discarded from abruptly killed producers.
    pub truncated_bytes_discarded: usize,
    /// Number of currently open connections that have received >0 bytes of an
    /// incomplete frame.
    pub in_flight_partial_frames: usize,
    /// Sum of partial bytes currently buffered across incomplete frames.
    pub in_flight_partial_bytes: usize,
    /// Number of currently active producer connections.
    pub active_connections: usize,
}
