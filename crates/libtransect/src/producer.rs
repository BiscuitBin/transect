use crate::Error;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::{ffi::OsString, path::PathBuf};
use uuid::Uuid;

/// The host name in a producer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Host {
    /// Read the operating system's host name at each establish.
    #[default]
    Detect,
    /// Use this text.
    Named(String),
    /// Send none.
    Omit,
}

/// Who produces a production run's rows, as the host describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Producer {
    /// The application or service.
    pub service: String,
    /// The pod or machine.
    pub host: Host,
    /// The role of this process or task.
    pub process: Option<String>,
    /// Whether the operating system's process id is sent.
    pub include_pid: bool,
    /// The run id of the run that started this process, in lower-case text with hyphens.
    pub parent_run_id: Option<String>,
}

impl Producer {
    /// Names the service. The host and the process id are detected until the fields say
    /// otherwise.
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

    /// Checks the settings and detects what they ask for, for one run.
    ///
    /// # Errors
    ///
    /// [`Error::Producer`] names the first malformed setting.
    pub(crate) fn resolve(&self, run_id: Uuid) -> Result<ProducerInfo, Error> {
        let host = match &self.host {
            Host::Omit => None,
            Host::Named(name) => Some(identity("host", name)?),
            Host::Detect => usable_host(gethostname::gethostname()),
        };
        let process = self.process.as_deref();
        let parent = self.parent_run_id.as_deref();
        Ok(ProducerInfo {
            run_id,
            service: identity("service", &self.service)?,
            host,
            process: process.map(|name| identity("process", name)).transpose()?,
            pid: self.include_pid.then(std::process::id),
            parent_run_id: parent.map(parse_run_id).transpose()?,
        })
    }
}

/// Who produced a run's rows: a row of `transect.producers`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct ProducerInfo {
    pub(crate) run_id: Uuid,
    pub(crate) service: String,
    pub(crate) host: Option<String>,
    pub(crate) process: Option<String>,
    pub(crate) pid: Option<u32>,
    pub(crate) parent_run_id: Option<Uuid>,
}

impl ProducerInfo {
    /// Whether each name can stand in a database file. One from another process may not.
    pub(crate) fn is_valid(&self) -> bool {
        let names = [
            Some(&self.service),
            self.host.as_ref(),
            self.process.as_ref(),
        ];
        names.into_iter().flatten().all(|name| is_identity(name))
    }
}

/// Whether a text can name a service, a host, a process or a component: 1 to 255 bytes
/// and no ASCII control character.
pub(crate) fn is_identity(text: &str) -> bool {
    (1..=255).contains(&text.len()) && !text.bytes().any(|byte| byte.is_ascii_control())
}

/// A detected host name that cannot be used is left out: it never fails the establish.
fn usable_host(name: OsString) -> Option<String> {
    name.into_string().ok().filter(|name| is_identity(name))
}

fn identity(setting: &'static str, text: &str) -> Result<String, Error> {
    if is_identity(text) {
        Ok(text.to_owned())
    } else {
        Err(Error::Producer(setting))
    }
}

/// Reads a run id in the one form a run gives its own in.
fn parse_run_id(text: &str) -> Result<Uuid, Error> {
    Uuid::parse_str(text)
        .ok()
        .filter(|id| id.to_string() == text)
        .ok_or(Error::Producer("parent_run_id"))
}

/// The settings of the production reporter. They are checked by the establish.
///
/// ```
/// use libtransect::{Host, Producer, Production};
/// let mut producer = Producer::new("jobs");
/// assert_eq!(producer.host, Host::Detect);
/// producer.host = Host::Named("pod-1".to_owned());
/// let settings = Production::new("spool", "http://localhost:9000", producer);
/// assert!(settings.final_push);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Production {
    /// The folder every process of the application names.
    pub root: PathBuf,
    /// The receiver's address: an `http` URL with no user name, query or fragment.
    pub endpoint: String,
    /// Who produces the rows.
    pub producer: Producer,
    /// Whether the end of the run waits for what is left to be pushed. It matters only
    /// in a run that is the writer when it ends.
    pub final_push: bool,
}

impl Production {
    /// Settings that make a final push.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>, endpoint: impl Into<String>, producer: Producer) -> Self {
        Self {
            root: root.into(),
            endpoint: endpoint.into(),
            producer,
            final_push: true,
        }
    }
}

/// Reads the receiver's address: an `http` URL with no user name, query or fragment. A
/// path before the client's own is allowed.
pub(crate) fn parse_endpoint(endpoint: &str) -> Result<Url, Error> {
    // The parser repairs what a person most likely mistyped, such as `http:///host`.
    let scheme_and_slashes = endpoint
        .split_at_checked(7)
        .filter(|(start, rest)| start.eq_ignore_ascii_case("http://") && !rest.starts_with('/'));
    let repaired = |c: char| c.is_whitespace() || c.is_control() || c == '\\';
    if scheme_and_slashes.is_none() || endpoint.contains(repaired) {
        return Err(Error::Endpoint("it is not an http URL"));
    }
    let url = Url::parse(endpoint).map_err(|_| Error::Endpoint("it is not an http URL"))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Error::Endpoint("it has a user name"));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(Error::Endpoint("it has a query or a fragment"));
    }
    Ok(url)
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;

    const PARENT: &str = "0192f3a0-9100-7a00-8001-2b4c6d8e0f10";

    fn refused(change: impl FnOnce(&mut Producer)) -> Option<&'static str> {
        let mut producer = Producer::new("s");
        change(&mut producer);
        match producer.resolve(Uuid::nil()) {
            Ok(_) => None,
            Err(Error::Producer(name)) => Some(name),
            Err(other) => panic!("{other}"),
        }
    }

    #[test]
    fn the_host_and_the_process_id_are_detected() {
        let info = Producer::new(" Worker é ").resolve(Uuid::max()).unwrap();
        assert_eq!(info.run_id, Uuid::max());
        assert_eq!(info.service, " Worker é ");
        assert_eq!(info.pid, Some(std::process::id()));
        assert_eq!(info.host, usable_host(gethostname::gethostname()));
        assert_eq!((info.process, info.parent_run_id), (None, None));
    }

    #[test]
    fn a_detected_host_name_that_cannot_be_used_is_left_out() {
        let not_text = std::os::unix::ffi::OsStringExt::from_vec(vec![b'a', 0xff]);
        for name in ["".into(), "a".repeat(256).into(), "a\n".into(), not_text] {
            assert_eq!(usable_host(name), None);
        }
        assert_eq!(usable_host("pod-1".into()).as_deref(), Some("pod-1"));
    }

    #[test]
    fn what_the_host_says_is_kept() {
        let mut producer = Producer::new("jobs");
        producer.host = Host::Named(" pod ".to_owned());
        producer.process = Some("ingest".to_owned());
        producer.include_pid = false;
        producer.parent_run_id = Some(PARENT.to_owned());
        let info = producer.resolve(Uuid::nil()).unwrap();
        assert_eq!(info.host.as_deref(), Some(" pod "));
        assert_eq!(info.process.as_deref(), Some("ingest"));
        assert_eq!(info.pid, None);
        assert_eq!(info.parent_run_id.unwrap().to_string(), PARENT);
        producer.host = Host::Omit;
        assert_eq!(producer.resolve(Uuid::nil()).unwrap().host, None);
    }

    #[test]
    fn a_malformed_setting_is_refused_by_name() {
        let long = "é".repeat(128);
        for bad in ["", "a\0", "a\u{7f}", long.as_str()] {
            let bad = || bad.to_owned();
            assert_eq!(refused(|p| p.service = bad()), Some("service"));
            assert_eq!(refused(|p| p.host = Host::Named(bad())), Some("host"));
            assert_eq!(refused(|p| p.process = Some(bad())), Some("process"));
        }
        let longest = "a".repeat(255);
        assert_eq!(refused(|p| p.service = longest), None);
        for bad in ["", &PARENT.to_uppercase(), &PARENT.replace('-', "")] {
            let bad = Some(bad.to_owned());
            assert_eq!(refused(|p| p.parent_run_id = bad), Some("parent_run_id"));
        }
    }

    #[test]
    fn an_http_address_is_taken_with_a_port_and_a_path() {
        for (endpoint, url) in [
            ("http://localhost:9000", "http://localhost:9000/"),
            ("HTTP://collector/a/b/", "http://collector/a/b/"),
            ("http://[::1]:80/a", "http://[::1]/a"),
        ] {
            assert_eq!(parse_endpoint(endpoint).unwrap().as_str(), url);
        }
    }

    #[test]
    fn any_other_address_is_refused() {
        for endpoint in [
            "",
            "localhost:9000",
            "https://localhost",
            "http:/localhost",
            "http://",
            "http:///localhost",
            "http://:9000",
            "http://localhost:99999",
            "http://local host",
            " http://localhost",
            "http://localhost\n",
            "http://localhost\\a",
            "http://me@localhost",
            "http://:secret@localhost",
            "http://localhost?",
            "http://localhost/#a",
        ] {
            let refused = parse_endpoint(endpoint);
            assert!(matches!(refused, Err(Error::Endpoint(_))), "{endpoint}");
        }
    }
}
