//! Version 1 hands over a closed `DuckDB` file with a single plain HTTP POST.

#[path = "push_response.rs"]
mod response;
#[path = "push_socket.rs"]
mod socket;

use response::{ResponseStream, read_answer};
use socket::{Deadline, Socket};
use std::fs::File;
use std::io::{self, Read, Write};
use std::net::{Ipv6Addr, ToSocketAddrs};
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Confirmed,
    Refused(String),
}

// The caller can distinguish a damaged or missing source file from a failed transfer.
#[derive(Debug)]
struct FileError(io::Error);

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for FileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

fn file_error(error: io::Error) -> io::Error {
    io::Error::new(error.kind(), FileError(error))
}

pub(crate) fn unreadable(error: &io::Error) -> bool {
    matches!(error.get_ref(), Some(cause) if cause.is::<FileError>())
}

#[derive(Debug, Clone)]
pub(crate) struct Endpoint {
    authority: String,
    host: String,
    port: u16,
    prefix: String,
}

fn invalid_endpoint() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "invalid HTTP receiver endpoint",
    )
}

// RFC 3986 permits unreserved characters, sub-delimiters and escaped octets
// in a registered name. A path additionally permits ':', '@' and '/'.
fn uri_octets(input: &str, path: bool) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len());
    let mut bytes = input.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let mut hex = || {
                char::from(bytes.next()?)
                    .to_digit(16)
                    .and_then(|n| u8::try_from(n).ok())
            };
            let high = hex().ok_or_else(invalid_endpoint)?;
            out.push(high << 4 | hex().ok_or_else(invalid_endpoint)?);
        } else if b.is_ascii_alphanumeric()
            || b"-._~!$&'()*+,;=".contains(&b)
            || (path && b":@/".contains(&b))
        {
            out.push(b);
        } else {
            return Err(invalid_endpoint());
        }
    }
    Ok(out)
}

fn host_port(authority: &str) -> io::Result<(String, u16)> {
    let (host, port) = if let Some(literal) = authority.strip_prefix('[') {
        let (ip, suffix) = literal.split_once(']').ok_or_else(invalid_endpoint)?;
        let ip: Ipv6Addr = ip.parse().map_err(|_| invalid_endpoint())?;
        let port = if suffix.is_empty() {
            None
        } else {
            Some(suffix.strip_prefix(':').ok_or_else(invalid_endpoint)?)
        };
        (ip.to_string(), port)
    } else {
        let (name, port) = authority
            .split_once(':')
            .map_or((authority, None), |(h, p)| (h, Some(p)));
        let host = String::from_utf8(uri_octets(name, false)?).map_err(|_| invalid_endpoint())?;
        if host.is_empty()
            || host
                .bytes()
                .any(|b| b.is_ascii_control() || b" /:@?#[]\\".contains(&b))
        {
            return Err(invalid_endpoint());
        }
        (host, port)
    };
    let port = port.map_or(Ok(80), |p| {
        if !p.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid_endpoint());
        }
        p.parse::<u16>().map_err(|_| invalid_endpoint())
    })?;
    Ok((host, port))
}

impl Endpoint {
    pub(crate) fn parse(url: &str) -> io::Result<Self> {
        let (scheme, rest) = url.split_once("://").ok_or_else(invalid_endpoint)?;
        if !scheme.eq_ignore_ascii_case("http") {
            return Err(invalid_endpoint());
        }
        let authority = rest.split('/').next().ok_or_else(invalid_endpoint)?;
        let (host, port) = host_port(authority)?;
        let path = rest.strip_prefix(authority).ok_or_else(invalid_endpoint)?;
        uri_octets(path, true)?;
        Ok(Self {
            authority: authority.into(),
            host,
            port,
            prefix: path.trim_end_matches('/').into(),
        })
    }

    // DNS is charged to the attempt. The operating system's resolver cannot
    // be interrupted, so the run can leave its pushing thread behind.
    pub(crate) fn push(
        &self,
        path: &Path,
        (run_id, file_number): (&str, u64),
        timeout: Duration,
        shutdown_deadline: Option<Instant>,
    ) -> io::Result<Answer> {
        let deadline = Deadline::new(timeout, shutdown_deadline);
        self.push_to(
            path,
            (run_id, file_number),
            deadline,
            (self.host.as_str(), self.port),
        )
    }

    fn push_to(
        &self,
        path: &Path,
        (run_id, file_number): (&str, u64),
        deadline: Deadline,
        receiver: impl ToSocketAddrs,
    ) -> io::Result<Answer> {
        let addresses = deadline.retry(|_| receiver.to_socket_addrs())?;
        let mut file = deadline.retry(|_| File::open(path).map_err(file_error))?;
        let size = deadline
            .retry(|_| file.metadata().map_err(file_error))?
            .len();
        let headers = format!(
            "POST {}/v1/runs/{run_id}/files/{file_number} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/vnd.transect.duckdb; version=1\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n",
            self.prefix, self.authority
        );
        let mut socket = Socket::connect(addresses, deadline)?;
        socket.write_all(headers.as_bytes())?;
        let mut body = socket::FileBody {
            file: &mut file,
            deadline,
        };
        send_body(&mut socket, &mut body, size, run_id, file_number)
    }
}

// A receiver may have recognised a repeat or permanent refusal and sent the
// complete answer before the socket stopped accepting our request body.
fn send_body(
    peer: &mut (impl ResponseStream + Write),
    file: &mut impl Read,
    size: u64,
    run_id: &str,
    number: u64,
) -> io::Result<Answer> {
    let mut body = file.take(size);
    let mut buf = [0; 8192];
    while body.limit() != 0 {
        let n = match body.read(&mut buf) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if n == 0 {
            return Err(file_error(io::ErrorKind::UnexpectedEof.into()));
        }
        if let Err(write_error) = peer.write_all(buf.get(..n).ok_or(io::ErrorKind::InvalidData)?) {
            return read_answer(peer, run_id, number).map_err(|_| write_error);
        }
    }
    read_answer(peer, run_id, number)
}

#[cfg(test)]
#[path = "push_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
