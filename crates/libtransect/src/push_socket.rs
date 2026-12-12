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

    fn connect_share(self, remaining_addresses: usize) -> io::Result<Self> {
        let left = self.remaining()?;
        let count = u32::try_from(remaining_addresses).unwrap_or(u32::MAX);
        let share = left
            .checked_div(count.max(1))
            .unwrap_or(left)
            .max(Duration::from_nanos(1));
        Ok(Self {
            timeout: self.timeout.saturating_sub(left.saturating_sub(share)),
            ..self
        })
    }

    fn for_writes(self) -> io::Result<Self> {
        let reserve = self
            .remaining()?
            .checked_div(10)
            .unwrap_or_default()
            .min(Duration::from_secs(2));
        Ok(Self {
            timeout: self.timeout.saturating_sub(reserve),
            ..self
        })
    }

    pub(super) fn retry<T>(self, mut call: impl FnMut(Duration) -> io::Result<T>) -> io::Result<T> {
        loop {
            let result = call(self.remaining()?);
            if !matches!(&result, Err(e) if e.kind() == io::ErrorKind::Interrupted) {
                return result;
            }
        }
    }
}

pub(super) struct FileBody<'a> {
    pub(super) file: &'a mut std::fs::File,
    pub(super) deadline: Deadline,
}

impl Read for FileBody<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.deadline
            .retry(|_| self.file.read(buf).map_err(super::file_error))
    }
}

pub(super) struct Socket {
    stream: TcpStream,
    deadline: Deadline,
    write_by: Deadline,
    nonblocking: bool,
}

impl Socket {
    pub(super) fn connect(
        addresses: impl Iterator<Item = SocketAddr>,
        deadline: Deadline,
    ) -> io::Result<Self> {
        let mut last = io::Error::new(io::ErrorKind::AddrNotAvailable, "no receiver addresses");
        let choices: Vec<_> = addresses.collect();
        for (i, address) in choices.iter().enumerate() {
            let connect_by = deadline.connect_share(choices.len() - i)?;
            match connect_by.retry(|left| TcpStream::connect_timeout(address, left)) {
                Ok(stream) => {
                    return Ok(Self {
                        stream,
                        deadline,
                        write_by: deadline.for_writes()?,
                        nonblocking: false,
                    });
                }
                Err(err) => last = err,
            }
        }
        Err(last)
    }

    fn mode(&mut self, nonblocking: bool) -> io::Result<()> {
        if self.nonblocking != nonblocking {
            self.deadline
                .retry(|_| self.stream.set_nonblocking(nonblocking))?;
            self.nonblocking = nonblocking;
        }
        Ok(())
    }

    fn timed_read<T>(
        &mut self,
        mut read: impl FnMut(&TcpStream) -> io::Result<T>,
    ) -> io::Result<T> {
        self.mode(false)?;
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
        // A blocking send on Darwin can return a partial write after its socket
        // timeout. Nonblocking sends preserve the read budget even in that case.
        self.mode(true)?;
        loop {
            let result = self.write_by.retry(|left| {
                self.stream.set_write_timeout(Some(left))?;
                self.write_by.remaining()?;
                self.stream.write(buf)
            });
            if !matches!(&result, Err(e) if e.kind() == io::ErrorKind::WouldBlock) {
                return result;
            }
            let left = self.write_by.remaining()?;
            std::thread::park_timeout(left.min(Duration::from_millis(5)));
        }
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

    #[test]
    fn each_untried_address_has_a_share_and_the_final_one_has_the_remaining_budget() {
        let deadline = Deadline::new(Duration::from_secs(12), None);
        let first = deadline.connect_share(3).unwrap();
        assert!(first.timeout >= Duration::from_secs(4));
        assert!(first.timeout < Duration::from_secs(5));
        assert_eq!(deadline.connect_share(1).unwrap().timeout, deadline.timeout);
        assert!(deadline.connect_share(usize::MAX).unwrap().timeout < Duration::from_secs(1));
    }

    #[test]
    fn a_stalled_socket_write_leaves_time_to_read_the_receivers_early_reply() {
        let deadline = Deadline::new(Duration::from_secs(10), None);
        let write = deadline.for_writes().unwrap();
        assert!(write.timeout < deadline.timeout);
        assert!(write.timeout >= Duration::from_secs(9));
        assert_eq!(write.start, deadline.start);
    }
}
