use crate::Error;
use std::path::PathBuf;

/// Host-name selection for a production run.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Host {
    /// Read the operating system's host name when establishing.
    Detect,
    /// Store this UTF-8 name verbatim.
    Custom(String),
    /// Leave the host NULL.
    Omit,
}

/// Producer identity supplied by the host at establish.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ProducerSettings {
    /// Required application or service name.
    pub service: String,
    /// Detected, custom or omitted host name.
    pub host: Host,
    /// Optional process role.
    pub process: Option<String>,
    /// Include the current operating system process ID.
    pub include_pid: bool,
    /// Optional canonical lowercase, hyphenated UUID of the parent run.
    pub parent_run_id: Option<String>,
}

/// The resolved producer row persisted at file creation.
#[derive(Debug)]
pub(crate) struct Producer {
    pub(crate) service: String,
    pub(crate) host: Option<String>,
    pub(crate) process: Option<String>,
    pub(crate) pid: Option<u32>,
    pub(crate) parent_run_id: Option<String>,
}

pub(crate) fn valid_identity(s: &str) -> bool {
    (1..=255).contains(&s.len()) && !s.bytes().any(|b| b.is_ascii_control())
}
fn valid_uuid(s: &str) -> bool {
    uuid::Uuid::parse_str(s).is_ok_and(|id| id.hyphenated().to_string() == s)
}

impl ProducerSettings {
    /// Name the service and enable host and pid detection.
    #[must_use]
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
            host: Host::Detect,
            process: None,
            include_pid: true,
            parent_run_id: None,
        }
    }

    pub(crate) fn resolve(&self) -> Result<Producer, Error> {
        if !valid_identity(&self.service) {
            return Err(Error::Producer("service"));
        }
        if !self.process.as_deref().is_none_or(valid_identity) {
            return Err(Error::Producer("process"));
        }
        if !self.parent_run_id.as_deref().is_none_or(valid_uuid) {
            return Err(Error::Producer("parent_run_id"));
        }
        let host = match &self.host {
            Host::Detect => gethostname::gethostname()
                .into_string()
                .ok()
                .filter(|h| valid_identity(h)),
            Host::Custom(h) if valid_identity(h) => Some(h.clone()),
            Host::Custom(_) => return Err(Error::Producer("host")),
            Host::Omit => None,
        };
        Ok(Producer {
            service: self.service.clone(),
            host,
            process: self.process.clone(),
            parent_run_id: self.parent_run_id.clone(),
            pid: self.include_pid.then(std::process::id).filter(|&id| id > 0),
        })
    }
}

/// Local storage and hand-over settings for one production run.
///
/// ```
/// use libtransect::{Production, ProducerSettings};
/// let settings = Production::new("spool", "http://localhost:9000", ProducerSettings::new("jobs"));
/// assert!(!settings.sweep);
/// assert_eq!(settings.final_push, None);
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Production {
    /// Root folder shared by producer processes.
    pub root: PathBuf,
    /// Plain HTTP receiver, optionally with a path prefix.
    pub endpoint: String,
    /// Settings resolved anew at each establish.
    pub producer: ProducerSettings,
    /// Request sweeping of leftovers.
    pub sweep: bool,
    /// Enable final hand-over; when absent, follows `sweep`.
    pub final_push: Option<bool>,
}

impl Production {
    /// Configure a producer. Sweeping defaults to off.
    #[must_use]
    pub fn new(
        root: impl Into<PathBuf>,
        endpoint: impl Into<String>,
        producer: ProducerSettings,
    ) -> Self {
        Self {
            root: root.into(),
            endpoint: endpoint.into(),
            producer,
            sweep: false,
            final_push: None,
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;
    #[test]
    fn producer_is_resolved_once_at_establish() {
        let mut s = ProducerSettings::new(" Worker ❤ ");
        let producer = s.resolve().unwrap();
        assert_eq!(producer.service, " Worker ❤ ");
        assert_eq!(producer.pid, Some(std::process::id()));
        assert_eq!(
            producer.host,
            gethostname::gethostname()
                .into_string()
                .ok()
                .filter(|h| valid_identity(h))
        );
        s.include_pid = false;
        s.host = Host::Omit;
        assert_eq!(s.resolve().unwrap().host, None);
        assert_eq!(s.resolve().unwrap().pid, None);
        s.host = Host::Custom(" custom ".into());
        s.process = Some("child".into());
        s.parent_run_id = Some("00000000-0000-0000-0000-000000000000".into());
        assert_eq!(s.resolve().unwrap().host.as_deref(), Some(" custom "));
        for id in [
            "",
            "00000000000000000000000000000000",
            "AAAAAAAA-0000-0000-0000-000000000000",
        ] {
            s.parent_run_id = Some(id.into());
            assert!(s.resolve().is_err());
        }
        s.parent_run_id = None;
        for invalid in ["", "a\0", "a\x7f", &"é".repeat(128)] {
            s.service = invalid.into();
            assert!(s.resolve().is_err());
            s.service = "s".into();
            s.host = Host::Custom(invalid.into());
            assert!(s.resolve().is_err());
            s.host = Host::Omit;
            s.process = Some(invalid.into());
            assert!(s.resolve().is_err());
            s.process = None;
        }
    }
}
