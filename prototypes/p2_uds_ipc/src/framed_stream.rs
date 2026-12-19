use std::collections::VecDeque;
use std::io::IoSlice;
use std::mem::MaybeUninit;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::time::{Duration, Instant};

use arrow_array::RecordBatch;
use arrow_buffer::{Buffer, MutableBuffer};
use rustix::event::{PollFd, PollFlags};
use rustix::io::Errno;
use rustix::net::{recv, sendmsg, RecvFlags, SendAncillaryBuffer};

use crate::error::{ConsumerStats, IpcError, Result};
use crate::ipc::{
    decode_single_batch_aligned, encode_batch_into_vec, verify_batch_buffers, ARROW_ALIGNMENT,
};
use crate::socket_util::{
    configure_bulk_stream_socket, effective_socket_buffers, is_peer_disconnect,
    poll_until_deadline, send_all_nosignal, send_flags_nosignal,
};

const MAGIC: u32 = u32::from_le_bytes(*b"P2FS");
const HEADER_LEN: usize = 16;
const MAX_META_LEN: usize = 64 * 1024 * 1024;
const MAX_ARROW_LEN: usize = 512 * 1024 * 1024;
const ZERO_PAD: [u8; ARROW_ALIGNMENT] = [0u8; ARROW_ALIGNMENT];

/// Compute padding bytes needed after `HEADER_LEN + meta_len` so that the Arrow
/// IPC payload begins at an exact 64-byte aligned offset inside the frame.
#[inline]
const fn arrow_padding_len(meta_len: usize) -> usize {
    let rem = (HEADER_LEN + meta_len) % ARROW_ALIGNMENT;
    if rem == 0 {
        0
    } else {
        ARROW_ALIGNMENT - rem
    }
}

#[derive(Debug, Clone, Copy)]
struct FrameHeader {
    meta_len: usize,
    pad_len: usize,
    arrow_offset: usize,
    arrow_len: usize,
    total_len: usize,
}

impl FrameHeader {
    fn encode(meta_len: usize, arrow_len: usize) -> Result<[u8; HEADER_LEN]> {
        let meta_u32 = u32::try_from(meta_len)
            .map_err(|_| IpcError::Protocol(format!("metadata too large: {meta_len}")))?;
        let arrow_u64 = u64::try_from(arrow_len)
            .map_err(|_| IpcError::Protocol(format!("Arrow payload too large: {arrow_len}")))?;
        let mut buf = [0u8; HEADER_LEN];
        buf[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        buf[4..8].copy_from_slice(&meta_u32.to_le_bytes());
        buf[8..16].copy_from_slice(&arrow_u64.to_le_bytes());
        Ok(buf)
    }

    fn decode(buf: &[u8; HEADER_LEN]) -> Result<Self> {
        let magic = u32::from_le_bytes(buf[0..4].try_into().unwrap());
        if magic != MAGIC {
            return Err(IpcError::Protocol(format!(
                "invalid framed_stream magic: {magic:#x}"
            )));
        }
        let meta_len = u32::from_le_bytes(buf[4..8].try_into().unwrap()) as usize;
        let arrow_len = u64::from_le_bytes(buf[8..16].try_into().unwrap()) as usize;
        if meta_len > MAX_META_LEN {
            return Err(IpcError::Protocol(format!(
                "metadata length {meta_len} exceeds limit {MAX_META_LEN}"
            )));
        }
        if arrow_len == 0 || arrow_len > MAX_ARROW_LEN {
            return Err(IpcError::Protocol(format!(
                "Arrow payload length {arrow_len} out of bounds (1..={MAX_ARROW_LEN})"
            )));
        }
        let pad_len = arrow_padding_len(meta_len);
        let arrow_offset = HEADER_LEN
            .checked_add(meta_len)
            .and_then(|v| v.checked_add(pad_len))
            .ok_or_else(|| IpcError::Protocol("frame offset overflow".to_string()))?;
        debug_assert_eq!(arrow_offset % ARROW_ALIGNMENT, 0);
        let total_len = arrow_offset
            .checked_add(arrow_len)
            .ok_or_else(|| IpcError::Protocol("frame length overflow".to_string()))?;
        Ok(Self {
            meta_len,
            pad_len,
            arrow_offset,
            arrow_len,
            total_len,
        })
    }
}

/// Producer that streams framed metadata + 64-byte aligned Arrow IPC bytes over
/// a `SOCK_STREAM` Unix Domain Socket.
pub struct Producer {
    stream: UnixStream,
    ipc_scratch: Vec<u8>,
}

impl Producer {
    /// Connect to a `Consumer` bound at `path`.
    pub fn connect(path: impl AsRef<Path>) -> Result<Self> {
        let stream = UnixStream::connect(path)?;
        configure_bulk_stream_socket(&stream)?;
        Ok(Self {
            stream,
            ipc_scratch: Vec::with_capacity(128 * 1024),
        })
    }

    /// Read back the kernel's effective `(SO_SNDBUF, SO_RCVBUF)` on the producer socket.
    pub fn effective_socket_buffers(&self) -> Result<(usize, usize)> {
        effective_socket_buffers(&self.stream)
    }

    /// Encode `batch` with 64-byte alignment and stream
    /// `[header(16) | meta | pad(0..63) | arrow_ipc]` over the UDS socket.
    pub fn send(&mut self, meta: &[u8], batch: &RecordBatch) -> Result<()> {
        encode_batch_into_vec(&mut self.ipc_scratch, batch)?;
        let header = FrameHeader::encode(meta.len(), self.ipc_scratch.len())?;
        let pad_len = arrow_padding_len(meta.len());

        let slices: [&[u8]; 4] = [
            &header,
            meta,
            &ZERO_PAD[..pad_len],
            self.ipc_scratch.as_slice(),
        ];
        send_vectored_all(&self.stream, &slices)
    }

    /// Same wire framing as `send()`, but writes the Arrow IPC payload in
    /// `chunk_size` slices separated by `chunk_delay` after sending the header,
    /// metadata, alignment padding, and first chunk (invoking `on_first_chunk`).
    /// Used by the `SIGKILL` test to guarantee the kill lands genuinely mid-write.
    pub fn send_paced(
        &mut self,
        meta: &[u8],
        batch: &RecordBatch,
        chunk_size: usize,
        chunk_delay: Duration,
        on_first_chunk: impl FnOnce(),
    ) -> Result<()> {
        encode_batch_into_vec(&mut self.ipc_scratch, batch)?;
        let header = FrameHeader::encode(meta.len(), self.ipc_scratch.len())?;
        let pad_len = arrow_padding_len(meta.len());
        let first_len = chunk_size.max(1).min(self.ipc_scratch.len());

        let prefix: [&[u8]; 4] = [
            &header,
            meta,
            &ZERO_PAD[..pad_len],
            &self.ipc_scratch[..first_len],
        ];
        send_vectored_all(&self.stream, &prefix)?;

        on_first_chunk();

        let mut offset = first_len;
        let step = chunk_size.max(1);
        while offset < self.ipc_scratch.len() {
            if !chunk_delay.is_zero() {
                std::thread::sleep(chunk_delay);
            }
            let end = (offset + step).min(self.ipc_scratch.len());
            send_all_nosignal(&self.stream, &self.ipc_scratch[offset..end])?;
            offset = end;
        }
        Ok(())
    }
}

/// Write a fixed array of byte slices via vectored `sendmsg` (without cmsg),
/// looping cleanly across partial writes and `EINTR`.
fn send_vectored_all(stream: &UnixStream, parts: &[&[u8]; 4]) -> Result<()> {
    let flags = send_flags_nosignal();
    let mut part_idx = 0usize;
    let mut part_off = 0usize;

    while part_idx < parts.len() {
        while part_idx < parts.len() && part_off >= parts[part_idx].len() {
            part_idx += 1;
            part_off = 0;
        }
        if part_idx >= parts.len() {
            break;
        }

        let mut iov_buf = [
            IoSlice::new(&[]),
            IoSlice::new(&[]),
            IoSlice::new(&[]),
            IoSlice::new(&[]),
        ];
        let mut iov_len = 0usize;
        for (i, slice) in parts.iter().enumerate().skip(part_idx) {
            let s = if i == part_idx {
                &slice[part_off..]
            } else {
                *slice
            };
            if !s.is_empty() {
                iov_buf[iov_len] = IoSlice::new(s);
                iov_len += 1;
            }
        }
        if iov_len == 0 {
            break;
        }

        let mut empty_cmsg = SendAncillaryBuffer::default();
        match sendmsg(stream, &iov_buf[..iov_len], &mut empty_cmsg, flags) {
            Ok(0) => {
                return Err(IpcError::Io(std::io::Error::new(
                    std::io::ErrorKind::WriteZero,
                    "vectored sendmsg returned 0 bytes",
                )));
            }
            Ok(mut written) => {
                while written > 0 && part_idx < parts.len() {
                    let rem_in_part = parts[part_idx].len() - part_off;
                    if written < rem_in_part {
                        part_off += written;
                        written = 0;
                    } else {
                        written -= rem_in_part;
                        part_idx += 1;
                        part_off = 0;
                    }
                }
            }
            Err(Errno::INTR) => continue,
            Err(err) => return Err(err.into()),
        }
    }
    Ok(())
}

enum ConnReadState {
    ReadingHeader {
        buf: [u8; HEADER_LEN],
        filled: usize,
    },
    ReadingBody {
        header: FrameHeader,
        /// 64-byte aligned buffer holding `[header(16) | meta | pad | arrow_ipc]`.
        /// Because `frame.as_ptr()` is aligned to `arrow_buffer::alloc::ALIGNMENT`
        /// (>= 64 bytes) and `header.arrow_offset` is a multiple of 64 bytes,
        /// slicing at `header.arrow_offset` yields a 64-byte aligned Arrow `Buffer`.
        frame: MutableBuffer,
    },
}

impl ConnReadState {
    fn new() -> Self {
        Self::ReadingHeader {
            buf: [0u8; HEADER_LEN],
            filled: 0,
        }
    }

    fn partial_bytes(&self) -> usize {
        match self {
            Self::ReadingHeader { filled, .. } => *filled,
            Self::ReadingBody { frame, .. } => frame.len(),
        }
    }

    fn has_partial(&self) -> bool {
        self.partial_bytes() > 0
    }
}

struct ClientConn {
    stream: UnixStream,
    state: ConnReadState,
}

struct ReadyFrame {
    meta: Vec<u8>,
    arrow_buffer: Buffer,
}

enum PumpOutcome {
    Frame(ReadyFrame),
    WouldBlock,
    Disconnected { partial_bytes: usize },
}

/// Multi-producer framed `SOCK_STREAM` UDS consumer. Reads frames into 64-byte
/// aligned `arrow_buffer::MutableBuffer`s and decodes Arrow batches with
/// `.with_require_alignment(true)`.
pub struct Consumer {
    listener: UnixListener,
    connections: Vec<ClientConn>,
    ready: VecDeque<ReadyFrame>,
    rr_cursor: usize,
    recv_count: u64,
    closed_connections: usize,
    partial_frames_discarded: usize,
    truncated_bytes_discarded: usize,
}

impl Consumer {
    /// Bind a UDS listener at `path` (removing any stale socket file first).
    pub fn bind(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        let listener = UnixListener::bind(path)?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            connections: Vec::new(),
            ready: VecDeque::new(),
            rr_cursor: 0,
            recv_count: 0,
            closed_connections: 0,
            partial_frames_discarded: 0,
            truncated_bytes_discarded: 0,
        })
    }

    /// Receive the next `(meta, RecordBatch)` from any connected producer.
    pub fn recv(&mut self) -> Result<(Vec<u8>, RecordBatch)> {
        self.recv_with_deadline(None)
    }

    /// Receive the next `(meta, RecordBatch)` within `timeout`, returning
    /// `Err(IpcError::Timeout)` if the deadline expires.
    pub fn recv_timeout(&mut self, timeout: Duration) -> Result<(Vec<u8>, RecordBatch)> {
        self.recv_with_deadline(Some(Instant::now() + timeout))
    }

    /// Non-blocking observation of pending accept/read events so tests can
    /// observe partial frames buffered from an active producer.
    pub fn poll_nonblocking(&mut self) -> Result<()> {
        self.accept_pending()?;
        self.pump_all_nonblocking()?;
        Ok(())
    }

    /// Returns true if at least one complete frame is queued internally waiting
    /// to be returned by `recv`.
    pub fn has_ready_frames(&self) -> bool {
        !self.ready.is_empty()
    }

    /// Read back the kernel's effective `(SO_SNDBUF, SO_RCVBUF)` on the first
    /// active accepted connection socket, if any.
    pub fn first_connection_socket_buffers(&self) -> Option<Result<(usize, usize)>> {
        self.connections
            .first()
            .map(|c| effective_socket_buffers(&c.stream))
    }

    /// Return current diagnostic counters.
    pub fn stats(&self) -> ConsumerStats {
        let mut in_flight_partial_frames = 0usize;
        let mut in_flight_partial_bytes = 0usize;
        for conn in &self.connections {
            if conn.state.has_partial() {
                in_flight_partial_frames += 1;
                in_flight_partial_bytes += conn.state.partial_bytes();
            }
        }
        ConsumerStats {
            closed_connections: self.closed_connections,
            partial_frames_discarded: self.partial_frames_discarded,
            truncated_bytes_discarded: self.truncated_bytes_discarded,
            in_flight_partial_frames,
            in_flight_partial_bytes,
            active_connections: self.connections.len(),
        }
    }

    fn recv_with_deadline(&mut self, deadline: Option<Instant>) -> Result<(Vec<u8>, RecordBatch)> {
        let frame = self.recv_raw_frame(deadline)?;
        let batch = decode_single_batch_aligned(frame.arrow_buffer)?;
        verify_batch_buffers(&batch, None)?;
        Ok((frame.meta, batch))
    }

    fn recv_raw_frame(&mut self, deadline: Option<Instant>) -> Result<ReadyFrame> {
        self.recv_count = self.recv_count.wrapping_add(1);
        if let Some(frame) = self.ready.pop_front() {
            return Ok(frame);
        }

        if self.connections.is_empty() || (self.recv_count & 63) == 0 {
            self.accept_pending()?;
        }

        if !self.connections.is_empty() {
            self.pump_all_nonblocking()?;
            if let Some(frame) = self.ready.pop_front() {
                return Ok(frame);
            }
        }

        loop {
            self.accept_pending()?;
            self.pump_all_nonblocking()?;
            if let Some(frame) = self.ready.pop_front() {
                return Ok(frame);
            }

            let mut poll_fds = Vec::with_capacity(1 + self.connections.len());
            poll_fds.push(PollFd::new(&self.listener, PollFlags::IN));
            for conn in &self.connections {
                poll_fds.push(PollFd::new(&conn.stream, PollFlags::IN));
            }
            poll_until_deadline(&mut poll_fds, deadline)?;
        }
    }

    fn accept_pending(&mut self) -> Result<()> {
        loop {
            match self.listener.accept() {
                Ok((stream, _addr)) => {
                    stream.set_nonblocking(true)?;
                    configure_bulk_stream_socket(&stream)?;
                    self.connections.push(ClientConn {
                        stream,
                        state: ConnReadState::new(),
                    });
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(err) => return Err(err.into()),
            }
        }
        Ok(())
    }

    fn pump_all_nonblocking(&mut self) -> Result<()> {
        if self.connections.is_empty() {
            return Ok(());
        }

        let len = self.connections.len();
        let start = self.rr_cursor % len;
        let mut to_remove = Vec::new();

        for step in 0..len {
            let idx = (start + step) % len;
            match pump_connection(&mut self.connections[idx])? {
                PumpOutcome::Frame(frame) => {
                    self.ready.push_back(frame);
                }
                PumpOutcome::WouldBlock => {}
                PumpOutcome::Disconnected { partial_bytes } => {
                    self.closed_connections += 1;
                    if partial_bytes > 0 {
                        self.partial_frames_discarded += 1;
                        self.truncated_bytes_discarded += partial_bytes;
                    }
                    to_remove.push(idx);
                }
            }
        }

        self.rr_cursor = (start + 1) % len.max(1);

        if !to_remove.is_empty() {
            to_remove.sort_unstable();
            for idx in to_remove.into_iter().rev() {
                self.connections.swap_remove(idx);
            }
        }
        Ok(())
    }
}

fn pump_connection(conn: &mut ClientConn) -> Result<PumpOutcome> {
    loop {
        match &mut conn.state {
            ConnReadState::ReadingHeader { buf, filled } => {
                match recv(&conn.stream, &mut buf[*filled..HEADER_LEN], RecvFlags::empty()) {
                    Ok((0, _)) => {
                        let partial = *filled;
                        return Ok(PumpOutcome::Disconnected {
                            partial_bytes: partial,
                        });
                    }
                    Ok((n, _)) => {
                        *filled += n;
                        if *filled < HEADER_LEN {
                            continue;
                        }
                        let header = FrameHeader::decode(buf)?;
                        let mut frame = MutableBuffer::with_capacity(header.total_len);
                        // Store the 16-byte header at offset 0 so the wire
                        // layout `[header(16) | meta | pad | arrow_ipc]` maps
                        // 1:1 onto the 64-byte aligned allocation.
                        frame.extend_from_slice(buf);
                        debug_assert_eq!(header.arrow_offset, HEADER_LEN + header.meta_len + header.pad_len);
                        debug_assert_eq!(frame.as_ptr() as usize % ARROW_ALIGNMENT, 0);
                        conn.state = ConnReadState::ReadingBody { header, frame };
                    }
                    Err(Errno::INTR) => continue,
                    Err(Errno::AGAIN) => return Ok(PumpOutcome::WouldBlock),
                    Err(err) if is_peer_disconnect(err) => {
                        let partial = *filled;
                        return Ok(PumpOutcome::Disconnected {
                            partial_bytes: partial,
                        });
                    }
                    Err(err) => return Err(err.into()),
                }
            }
            ConnReadState::ReadingBody { header, frame } => {
                let filled = frame.len();
                let remaining = header.total_len - filled;
                debug_assert!(filled + remaining <= frame.capacity());

                // SAFETY: `frame` was allocated with `with_capacity(header.total_len)`
                // so `[filled .. filled + remaining)` is within the allocated
                // capacity of `frame`. Passing `&mut [MaybeUninit<u8>]` to
                // `rustix::net::recv` avoids zero-initializing up to 1 MiB per
                // batch before overwriting it with socket bytes.
                let uninit_slice: &mut [MaybeUninit<u8>] = unsafe {
                    std::slice::from_raw_parts_mut(
                        frame.as_mut_ptr().add(filled).cast::<MaybeUninit<u8>>(),
                        remaining,
                    )
                };

                match recv(&conn.stream, uninit_slice, RecvFlags::empty()) {
                    Ok(((init, _uninit), _recv_len)) => {
                        let n = init.len();
                        if n == 0 {
                            return Ok(PumpOutcome::Disconnected {
                                partial_bytes: filled,
                            });
                        }
                        // SAFETY: `rustix::net::recv` initialized `n` bytes at
                        // `frame.as_mut_ptr().add(filled)`.
                        unsafe {
                            frame.set_len(filled + n);
                        }
                        if frame.len() == header.total_len {
                            let prev = std::mem::replace(&mut conn.state, ConnReadState::new());
                            if let ConnReadState::ReadingBody { header, frame } = prev {
                                let meta =
                                    frame.as_slice()[HEADER_LEN..HEADER_LEN + header.meta_len].to_vec();
                                let arrow_buffer = Buffer::from(frame)
                                    .slice_with_length(header.arrow_offset, header.arrow_len);
                                return Ok(PumpOutcome::Frame(ReadyFrame { meta, arrow_buffer }));
                            }
                            unreachable!();
                        }
                    }
                    Err(Errno::INTR) => continue,
                    Err(Errno::AGAIN) => return Ok(PumpOutcome::WouldBlock),
                    Err(err) if is_peer_disconnect(err) => {
                        return Ok(PumpOutcome::Disconnected {
                            partial_bytes: filled,
                        });
                    }
                    Err(err) => return Err(err.into()),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use arrow_array::{Float64Array, Int64Array};
    use arrow_schema::{DataType, Field, Schema};

    use super::*;

    fn test_batch(rows: usize) -> RecordBatch {
        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("value", DataType::Float64, false),
        ]));
        let ids = Int64Array::from_iter_values(0..rows as i64);
        let vals = Float64Array::from_iter_values((0..rows).map(|i| i as f64 * 0.5));
        RecordBatch::try_new(schema, vec![Arc::new(ids), Arc::new(vals)]).unwrap()
    }

    #[test]
    fn roundtrip_with_various_unaligned_metadata_lengths() {
        let dir = tempfile::tempdir().unwrap();
        let sock_path = dir.path().join("framed_unit.sock");

        let mut consumer = Consumer::bind(&sock_path).unwrap();
        let mut producer = Producer::connect(&sock_path).unwrap();
        let expected = test_batch(512);

        // Exercise metadata lengths spanning every residue mod 64 (0, 1, 7, 15,
        // 47, 48, 49, 63, 64, 65, 131) to prove 64-byte alignment padding holds.
        for meta_len in [0usize, 1, 7, 15, 47, 48, 49, 63, 64, 65, 131] {
            let meta: Vec<u8> = (0..meta_len).map(|i| (i & 0xff) as u8).collect();
            producer.send(&meta, &expected).unwrap();
            let (recv_meta, recv_batch) = consumer.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(recv_meta, meta);
            assert_eq!(recv_batch, expected);
            let checked = verify_batch_buffers(&recv_batch, None).unwrap();
            assert!(checked >= 2);
        }
    }
}
