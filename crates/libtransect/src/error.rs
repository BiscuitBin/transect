use std::{fmt, io};

/// A loud configuration, declaration, establish or shutdown error.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The named configuration field violates its bounds.
    Config(&'static str),
    /// The declaration is malformed or conflicts with an existing table.
    Declaration(&'static str),
    /// The named producer setting is malformed.
    Producer(&'static str),
    /// The receiver address is malformed.
    Endpoint(io::Error),
    /// A run is already established.
    AlreadyEstablished,
    /// Production-only arguments were supplied to the fake reporter.
    FakeSettings,
    /// The process forked and cannot perform this operation.
    Inherited,
    /// The elapsed shutdown budget was exhausted.
    ShutdownTimeout,
    /// Local storage, thread creation or hand-over failed.
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(s) => write!(f, "invalid configuration field {s}"),
            Self::Declaration(s) => write!(f, "invalid table declaration: {s}"),
            Self::Producer(s) => write!(f, "invalid producer field {s}"),
            Self::Endpoint(e) => write!(f, "invalid receiver endpoint: {e}"),
            Self::AlreadyEstablished => f.write_str("a run is already established"),
            Self::FakeSettings => f.write_str("a fake reporter cannot take production settings"),
            Self::Inherited => f.write_str("operation unavailable in this forked process"),
            Self::ShutdownTimeout => f.write_str("run shutdown timed out"),
            Self::Io(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) | Self::Endpoint(e) => Some(e),
            _ => None,
        }
    }
}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
