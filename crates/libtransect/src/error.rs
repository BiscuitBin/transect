use std::{fmt, io};

/// Why a confluence, a table declaration or an establish was refused. A write never
/// gives one: it has a [`WriteOutcome`](crate::WriteOutcome).
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The named setting of [`Config`](crate::Config) is outside its bounds.
    Config(&'static str),
    /// The declaration is malformed, or differs from the first one of the same table.
    Declaration(&'static str),
    /// The named setting of [`Producer`](crate::Producer) is malformed.
    Producer(&'static str),
    /// The receiver's address is malformed.
    Endpoint(&'static str),
    /// A run is already in force on this confluence.
    AlreadyEstablished,
    /// This process was forked from one in which the client was in use.
    Forked,
    /// The root folder or the background thread could not be used.
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(name) => write!(f, "the setting {name} is outside its bounds"),
            Self::Declaration(reason) => write!(f, "the table was refused: {reason}"),
            Self::Producer(name) => write!(f, "the producer's {name} is malformed"),
            Self::Endpoint(reason) => write!(f, "the endpoint was refused: {reason}"),
            Self::AlreadyEstablished => f.write_str("a run is already in force"),
            Self::Forked => f.write_str("a forked process cannot establish this run"),
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;
    use std::error::Error as _;

    #[test]
    fn each_error_says_what_was_refused() {
        for (error, text) in [
            (
                Error::Config("max_row_size"),
                "the setting max_row_size is outside its bounds",
            ),
            (
                Error::Declaration("empty key"),
                "the table was refused: empty key",
            ),
            (
                Error::Producer("service"),
                "the producer's service is malformed",
            ),
            (
                Error::Endpoint("it has a user name"),
                "the endpoint was refused: it has a user name",
            ),
            (Error::AlreadyEstablished, "a run is already in force"),
            (Error::Forked, "a forked process cannot establish this run"),
        ] {
            assert_eq!(error.to_string(), text);
            assert!(error.source().is_none());
        }
        let error = Error::from(io::Error::other("no space"));
        assert_eq!(error.to_string(), "no space");
        assert!(error.source().is_some());
    }
}
