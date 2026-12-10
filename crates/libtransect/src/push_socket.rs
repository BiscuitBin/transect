//! Apply one elapsed-time budget to all socket calls in an attempt.

use super::response::ResponseStream;
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub(super) struct Deadline {
    start: Instant,
    timeout: Duration,
}

impl Deadline {
    pub(super) fn new(timeout: Duration, shutdown: Option<Instant>) -> Self {
        let start = Instant::now();
        let timeout = shutdown.map_or(timeout, |until| {
            timeout.min(until.saturating_duration_since(start))
        });
        Self { start, timeout }
    }

    pub(super) fn remaining(self) -> io::Result<Duration> {
        self.timeout
            .checked_sub(self.start.elapsed())
            .filter(|d| !d.is_zero())
            .ok_or_else(|| io::Error::from(io::ErrorKind::TimedOut))
    }

    fn retry<T>(self, mut call: impl FnMut(Duration) -> io::Result<T>) -> io::Result<T> {
        loop {
            let result = call(self.remaining()?);
            if !matches!(&result, Err(e) if e.kind() == io::ErrorKind::Interrupted) {
                return result;
            }
        }
    }
}

pub(super) struct Socket {
    stream: TcpStream,
    deadline: Deadline,
}

impl Socket {
    pub(super) fn connect(
        addresses: impl Iterator<Item = SocketAddr>,
        deadline: Deadline,
    ) -> io::Result<Self> {
        let mut last = io::Error::new(io::ErrorKind::AddrNotAvailable, "no receiver addresses");
        for address in addresses {
            match deadline.retry(|left| TcpStream::connect_timeout(&address, left)) {
                Ok(stream) => return Ok(Self { stream, deadline }),
                Err(err) => last = err,
            }
        }
        Err(last)
    }

    fn timed_read<T>(&self, mut read: impl FnMut(&TcpStream) -> io::Result<T>) -> io::Result<T> {
        self.deadline.retry(|left| {
            self.stream.set_read_timeout(Some(left))?;
            self.deadline.remaining()?;
            read(&self.stream)
        })
    }
}

impl Read for Socket {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.timed_read(|mut stream| stream.read(buf))
    }
}

impl ResponseStream for Socket {
    fn at_eof(&mut self) -> io::Result<bool> {
        self.timed_read(|stream| stream.peek(&mut [0]).map(|n| n == 0))
    }
}

impl Write for Socket {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.deadline.retry(|left| {
            self.stream.set_write_timeout(Some(left))?;
            self.deadline.remaining()?;
            self.stream.write(buf)
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        // A TcpStream does not buffer writes.
        Ok(())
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
    fn listens_to_the_same_deadline_after_an_interruption() {
        let deadline = Deadline::new(Duration::from_secs(5), None);
        let mut first = None;
        let result = deadline.retry(|left| {
            if let Some(previous) = first {
                return Ok(left <= previous && !left.is_zero());
            }
            first = Some(left);
            Err(io::ErrorKind::Interrupted.into())
        });
        assert!(result.unwrap());
    }
    #[test]
    fn falls_back_to_the_next_address_and_peeks_without_consuming() {
        use std::net::{Shutdown, TcpListener};
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let listening = listener.local_addr().unwrap();
        let mut unavailable = listening;
        unavailable.set_port(0);
        let deadline = Deadline::new(Duration::from_secs(2), None);
        let mut socket = Socket::connect([unavailable, listening].into_iter(), deadline).unwrap();
        let (mut peer, _) = listener.accept().unwrap();
        peer.write_all(b"x").unwrap();
        peer.shutdown(Shutdown::Write).unwrap();
        assert!(!socket.at_eof().unwrap());
        let mut first = [0];
        socket.read_exact(&mut first).unwrap();
        assert_eq!(&first, b"x");
        assert!(socket.at_eof().unwrap());
    }
}
