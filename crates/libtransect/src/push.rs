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

    // DNS may block. Resolve on the pushing thread before starting the socket
    // budget. When ending a run its caller separately bounds its wait for us.
    pub(crate) fn push(
        &self,
        path: &Path,
        (run_id, file_number): (&str, u64),
        timeout: Duration,
        shutdown_deadline: Option<Instant>,
    ) -> io::Result<Answer> {
        Deadline::new(timeout, shutdown_deadline).remaining()?;
        let addresses = (self.host.as_str(), self.port).to_socket_addrs()?;
        let deadline = Deadline::new(timeout, shutdown_deadline);
        deadline.remaining()?;
        let mut file = File::open(path)?;
        deadline.remaining()?;
        let size = file.metadata()?.len();
        let headers = format!(
            "POST {}/v1/runs/{run_id}/files/{file_number} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/vnd.transect.duckdb; version=1\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n",
            self.prefix, self.authority
        );
        let mut socket = Socket::connect(addresses, deadline)?;
        socket.write_all(headers.as_bytes())?;
        let answer = send_body(&mut socket, &mut file, run_id, file_number)?;
        deadline.remaining()?;
        Ok(answer)
    }
}

// A receiver may have recognised a repeat or permanent refusal and sent the
// complete answer before the socket stopped accepting our request body.
fn send_body(
    peer: &mut (impl ResponseStream + Write),
    file: &mut impl Read,
    run_id: &str,
    number: u64,
) -> io::Result<Answer> {
    let sent = io::copy(file, peer);
    read_answer(peer, run_id, number).or_else(|err| {
        sent?;
        Err(err)
    })
}

#[cfg(test)]
#[path = "push_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
