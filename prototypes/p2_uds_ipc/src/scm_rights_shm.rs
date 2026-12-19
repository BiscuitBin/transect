use std::collections::VecDeque;
use std::io::IoSlice;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use arrow_array::RecordBatch;
use arrow_buffer::Buffer;
use bytes::Bytes;
use memmap2::{Mmap, MmapOptions};
use rustix::event::{PollFd, PollFlags};
use rustix::io::{Errno, IoSliceMut};
use rustix::net::{
    recv, recvmsg, sendmsg, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags,
    SendAncillaryBuffer, SendAncillaryMessage,
};

use crate::error::{ConsumerStats, IpcError, Result};
use crate::ipc::{decode_single_batch_aligned, verify_batch_buffers};
use crate::socket_util::{
    configure_control_stream_socket, effective_socket_buffers, ensure_fd_cloexec,
    is_peer_disconnect, poll_until_deadline, recvmsg_flags_cmsg_cloexec, send_all_nosignal,
    send_flags_nosignal,
};

const MAGIC: u32 = u32::from_le_bytes(*b"P2SH");
const HEADER_LEN: usize = 16;
const MAX_META_LEN: usize = 64 * 1024 * 1024;
const MAX_PAYLOAD_LEN: usize = 512 * 1024 * 1024;

/// Format the POSIX shared-memory object name used by non-Linux producers
/// (`<= 31` bytes to fit macOS's `PSHMNAMLEN = 31`).
pub fn shm_object_name(pid: u32, seq: u64) -> String {
    format!("/p2_{pid:x}_{seq:x}")
}

/// Wrapper around `memmap2::Mmap` passed to `bytes::Bytes::from_owner` so that:
/// 1. `Mmap` is unmapped automatically when the last `arrow_buffer::Buffer`
///    referencing the decoded `RecordBatch` is dropped.
/// 2. Tests can deterministically observe `live_mappings()` dropping back to 0
///    immediately after `drop(batch)`.
struct OwnedMmap {
    mmap: Option<Mmap>,
    live_mappings: Arc<AtomicUsize>,
}

impl OwnedMmap {
    fn new(mmap: Mmap, live_mappings: Arc<AtomicUsize>) -> Self {
        live_mappings.fetch_add(1, Ordering::AcqRel);
        Self {
            mmap: Some(mmap),
            live_mappings,
        }
    }
}

impl AsRef<[u8]> for OwnedMmap {
    fn as_ref(&self) -> &[u8] {
        self.mmap.as_deref().unwrap_or(&[])
    }
}

impl Drop for OwnedMmap {
    fn drop(&mut self) {
        // Unmap explicitly BEFORE decrementing the counter so observers see
        // `live_mappings == 0` strictly after `munmap(2)` has completed.
        drop(self.mmap.take());
        self.live_mappings.fetch_sub(1, Ordering::AcqRel);
    }
}

#[derive(Debug)]
struct FrameHeader {
    meta_len: usize,
    payload_len: usize,
}

impl FrameHeader {
    fn encode(meta_len: usize, payload_len: usize) -> Result<[u8; HEADER_LEN]> {
        let meta_u32 = u32::try_from(meta_len)
            .map_err(|_| IpcError::Protocol(format!("metadata too large: {meta_len}")))?;
        let payload_u64 = u64::try_from(payload_len)
            .map_err(|_| IpcError::Protocol(format!("payload too large: {payload_len}")))?;
        let mut buf = [0u8; HEADER_LEN];
        buf[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        buf[4..8].copy_from_slice(&meta_u32.to_le_bytes());
        buf[8..16].copy_from_slice(&payload_u64.to_le_bytes());
        Ok(buf)
    }

    fn decode(buf: &[u8; HEADER_LEN]) -> Result<Self> {
        let magic = u32::from_le_bytes(buf[0..4].try_into().unwrap());
        if magic != MAGIC {
            return Err(IpcError::Protocol(format!(
                "invalid scm_rights_shm magic: {magic:#x}"
            )));
        }
        let meta_len = u32::from_le_bytes(buf[4..8].try_into().unwrap()) as usize;
        let payload_len = u64::from_le_bytes(buf[8..16].try_into().unwrap()) as usize;
        if meta_len > MAX_META_LEN {
            return Err(IpcError::Protocol(format!(
                "metadata length {meta_len} exceeds limit {MAX_META_LEN}"
            )));
        }
        if payload_len == 0 || payload_len > MAX_PAYLOAD_LEN {
            return Err(IpcError::Protocol(format!(
                "payload length {payload_len} out of bounds (1..={MAX_PAYLOAD_LEN})"
            )));
        }
        Ok(Self {
            meta_len,
            payload_len,
        })
    }
}

/// Producer that writes Arrow IPC batches into anonymous shared memory and
/// passes the read-only/sealed file descriptor + metadata over a UDS stream
/// using `SCM_RIGHTS`.
pub struct Producer {
    stream: UnixStream,
    #[cfg(not(target_os = "linux"))]
    ipc_scratch: Vec<u8>,
}

impl Producer {
    /// Connect to a `Consumer` bound at `path`.
    pub fn connect(path: impl AsRef<Path>) -> Result<Self> {
        let stream = UnixStream::connect(path)?;
        configure_control_stream_socket(&stream)?;
        Ok(Self {
            stream,
            #[cfg(not(target_os = "linux"))]
            ipc_scratch: Vec::with_capacity(128 * 1024),
        })
    }

    /// Read back the kernel's effective `(SO_SNDBUF, SO_RCVBUF)` on the producer socket.
    pub fn effective_socket_buffers(&self) -> Result<(usize, usize)> {
        effective_socket_buffers(&self.stream)
    }

    /// Encode `batch` into anonymous shared memory, seal/read-only protect it,
    /// and send its fd + `meta` to the consumer over UDS `SCM_RIGHTS`.
    pub fn send(&mut self, meta: &[u8], batch: &RecordBatch) -> Result<()> {
        let (shm_fd, payload_len) = self.create_sealed_shm(batch)?;
        let header = FrameHeader::encode(meta.len(), payload_len)?;
        self.send_header_fd_and_meta(&header, &shm_fd, meta)?;
        // `shm_fd` drops and closes here; the kernel retains a reference inside
        // the socket's ancillary message queue until the consumer receives it.
        Ok(())
    }

    /// Same wire protocol and shared-memory sealing as `send()`, but streams
    /// the `meta` bytes in `chunk_size` slices separated by `chunk_delay` after
    /// sending the header + `SCM_RIGHTS` fd (and invoking `on_first_chunk`).
    /// Used by the `SIGKILL` test to guarantee the kill lands genuinely mid-write.
    pub fn send_paced(
        &mut self,
        meta: &[u8],
        batch: &RecordBatch,
        chunk_size: usize,
        chunk_delay: Duration,
        on_first_chunk: impl FnOnce(),
    ) -> Result<()> {
        let (shm_fd, payload_len) = self.create_sealed_shm(batch)?;
        let header = FrameHeader::encode(meta.len(), payload_len)?;
        let first_len = chunk_size.max(1).min(meta.len());

        // Send header + SCM_RIGHTS fd + first metadata chunk on the wire.
        self.send_header_fd_and_meta(&header, &shm_fd, &meta[..first_len])?;
        drop(shm_fd);

        on_first_chunk();

        let mut offset = first_len;
        let step = chunk_size.max(1);
        while offset < meta.len() {
            if !chunk_delay.is_zero() {
                std::thread::sleep(chunk_delay);
            }
            let end = (offset + step).min(meta.len());
            send_all_nosignal(&self.stream, &meta[offset..end])?;
            offset = end;
        }
        Ok(())
    }

    /// Send `[header, meta]` attaching `shm_fd` as `SCM_RIGHTS` on the first
    /// `sendmsg` call, and looping plain `send` (without re-attaching cmsg) for
    /// any remaining bytes on short writes (important on macOS's small socket buffers).
    fn send_header_fd_and_meta(
        &self,
        header: &[u8; HEADER_LEN],
        shm_fd: &OwnedFd,
        meta: &[u8],
    ) -> Result<()> {
        let flags = send_flags_nosignal();
        let fd_slice = [shm_fd.as_fd()];
        let mut cmsg_space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut cmsg_buf = SendAncillaryBuffer::new(&mut cmsg_space);
        let pushed = cmsg_buf.push(SendAncillaryMessage::ScmRights(&fd_slice));
        if !pushed {
            return Err(IpcError::Protocol(
                "failed to push SCM_RIGHTS into ancillary buffer".to_string(),
            ));
        }

        let iov = if meta.is_empty() {
            [IoSlice::new(header), IoSlice::new(&[])]
        } else {
            [IoSlice::new(header), IoSlice::new(meta)]
        };
        let iov_slice = if meta.is_empty() { &iov[..1] } else { &iov[..] };

        let written = loop {
            match sendmsg(&self.stream, iov_slice, &mut cmsg_buf, flags) {
                Ok(0) => {
                    return Err(IpcError::Io(std::io::Error::new(
                        std::io::ErrorKind::WriteZero,
                        "sendmsg returned 0 bytes",
                    )));
                }
                Ok(n) => break n,
                Err(Errno::INTR) => continue,
                Err(err) => return Err(err.into()),
            }
        };

        // Finish any unwritten remainder WITHOUT re-sending SCM_RIGHTS.
        if written < HEADER_LEN {
            send_all_nosignal(&self.stream, &header[written..])?;
            if !meta.is_empty() {
                send_all_nosignal(&self.stream, meta)?;
            }
        } else {
            let meta_written = written - HEADER_LEN;
            if meta_written < meta.len() {
                send_all_nosignal(&self.stream, &meta[meta_written..])?;
            }
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn create_sealed_shm(&mut self, batch: &RecordBatch) -> Result<(OwnedFd, usize)> {
        use rustix::fs::{fcntl_add_seals, memfd_create, MemfdFlags, SealFlags};

        let fd = memfd_create(
            c"p2_arrow_ipc",
            MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
        )?;

        // Write Arrow IPC directly into the memfd using a stack-buffered writer:
        // tiny flatbuffer headers/padding coalesce in the 4 KiB stack buffer,
        // while >=4 KiB Arrow array buffers go straight to `write(2)` with zero
        // extra userspace copy.
        let payload_len = {
            let mut writer = StackBufFdWriter::new(&fd);
            crate::ipc::encode_batch_to_writer(&mut writer, batch)?;
            writer.finish()?
        };

        // Seal the memfd against any future write, shrink, grow, or seal change.
        // Because we wrote via `write(2)` rather than `mmap(PROT_WRITE)`, there
        // are zero writable mappings and `F_SEAL_WRITE` succeeds immediately.
        fcntl_add_seals(
            &fd,
            SealFlags::WRITE | SealFlags::SHRINK | SealFlags::GROW | SealFlags::SEAL,
        )?;

        Ok((fd, payload_len))
    }

    #[cfg(not(target_os = "linux"))]
    fn create_sealed_shm(&mut self, batch: &RecordBatch) -> Result<(OwnedFd, usize)> {
        use std::sync::atomic::AtomicU64;

        use rustix::fs::{ftruncate, Mode};
        use rustix::shm;

        static SHM_SEQ: AtomicU64 = AtomicU64::new(0);

        // macOS XNU allows `ftruncate` only ONCE on a `shm_open` fd and rejects
        // `write(2)` with `ENOTSUP`, so we encode into reusable scratch memory
        // first to determine the exact payload size.
        crate::ipc::encode_batch_into_vec(&mut self.ipc_scratch, batch)?;
        let payload_len = self.ipc_scratch.len();
        if payload_len == 0 {
            return Err(IpcError::Protocol(
                "encoded Arrow IPC batch is unexpectedly empty".to_string(),
            ));
        }

        let pid = std::process::id();
        let (rw_fd, name) = loop {
            let seq = SHM_SEQ.fetch_add(1, Ordering::Relaxed);
            // Keep name strictly <= 31 bytes (macOS `PSHMNAMLEN = 31`).
            let candidate = shm_object_name(pid, seq);
            match shm::open(
                candidate.as_str(),
                shm::OFlags::CREATE | shm::OFlags::EXCL | shm::OFlags::RDWR,
                Mode::RUSR | Mode::WUSR,
            ) {
                Ok(fd) => break (fd, candidate),
                Err(Errno::EXIST) => continue,
                Err(err) => return Err(err.into()),
            }
        };

        // Ensure the POSIX shm name is unlinked even if an intermediate syscall fails.
        struct UnlinkGuard {
            name: Option<String>,
        }
        impl Drop for UnlinkGuard {
            fn drop(&mut self) {
                if let Some(name) = self.name.take() {
                    let _ = shm::unlink(name.as_str());
                }
            }
        }
        let mut guard = UnlinkGuard {
            name: Some(name.clone()),
        };

        ftruncate(&rw_fd, payload_len as u64)?;

        // Re-open read-only BEFORE unlinking so we can pass an `O_RDONLY` fd
        // over `SCM_RIGHTS` (XNU enforces `FWRITE == 0` -> `PROT_WRITE` refused),
        // then unlink immediately to make the segment anonymous and minimize the
        // name-existence window.
        let ro_fd = shm::open(name.as_str(), shm::OFlags::RDONLY, Mode::empty())?;
        shm::unlink(name.as_str())?;
        guard.name = None;

        // SAFETY: `rw_fd` is freshly created, sized to `payload_len`, unlinked
        // from the global namespace, and exclusively owned by this function.
        // We unmap and close `rw_fd` before transmitting `ro_fd`.
        {
            let mut mmap_mut = unsafe { MmapOptions::new().len(payload_len).map_mut(&rw_fd)? };
            mmap_mut.copy_from_slice(&self.ipc_scratch);
            // `mmap_mut` drops (`munmap`) at the end of this block.
        }
        drop(rw_fd);

        Ok((ro_fd, payload_len))
    }
}

/// Zero-heap-allocation buffered writer over an `OwnedFd` (Linux memfd path).
#[cfg(target_os = "linux")]
struct StackBufFdWriter<'a> {
    fd: &'a OwnedFd,
    buf: [u8; 4096],
    filled: usize,
    total_written: usize,
}

#[cfg(target_os = "linux")]
impl<'a> StackBufFdWriter<'a> {
    fn new(fd: &'a OwnedFd) -> Self {
        Self {
            fd,
            buf: [0u8; 4096],
            filled: 0,
            total_written: 0,
        }
    }

    fn write_raw_all(&mut self, mut data: &[u8]) -> std::io::Result<()> {
        while !data.is_empty() {
            match rustix::io::write(self.fd, data) {
                Ok(0) => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::WriteZero,
                        "memfd write returned 0 bytes",
                    ));
                }
                Ok(n) => {
                    data = &data[n..];
                    self.total_written += n;
                }
                Err(Errno::INTR) => continue,
                Err(err) => return Err(std::io::Error::from(err)),
            }
        }
        Ok(())
    }

    fn flush_buf(&mut self) -> std::io::Result<()> {
        if self.filled > 0 {
            let n = self.filled;
            self.filled = 0;
            // Write the buffered slice directly without borrowing `self.buf` across `self`.
            let mut offset = 0;
            while offset < n {
                match rustix::io::write(self.fd, &self.buf[offset..n]) {
                    Ok(0) => {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::WriteZero,
                            "memfd flush returned 0 bytes",
                        ));
                    }
                    Ok(written) => {
                        offset += written;
                        self.total_written += written;
                    }
                    Err(Errno::INTR) => continue,
                    Err(err) => return Err(std::io::Error::from(err)),
                }
            }
        }
        Ok(())
    }

    fn finish(mut self) -> Result<usize> {
        self.flush_buf()?;
        Ok(self.total_written)
    }
}

#[cfg(target_os = "linux")]
impl std::io::Write for StackBufFdWriter<'_> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if data.is_empty() {
            return Ok(0);
        }
        if data.len() >= self.buf.len() {
            self.flush_buf()?;
            self.write_raw_all(data)?;
            return Ok(data.len());
        }
        if self.filled + data.len() > self.buf.len() {
            self.flush_buf()?;
        }
        self.buf[self.filled..self.filled + data.len()].copy_from_slice(data);
        self.filled += data.len();
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.flush_buf()
    }
}

enum ConnReadState {
    ReadingHeader {
        buf: [u8; HEADER_LEN],
        filled: usize,
        fd: Option<OwnedFd>,
    },
    ReadingMeta {
        fd: OwnedFd,
        payload_len: usize,
        meta: Vec<u8>,
        filled: usize,
    },
}

impl ConnReadState {
    fn new() -> Self {
        Self::ReadingHeader {
            buf: [0u8; HEADER_LEN],
            filled: 0,
            fd: None,
        }
    }

    fn partial_bytes(&self) -> usize {
        match self {
            Self::ReadingHeader { filled, fd, .. } => {
                if *filled > 0 || fd.is_some() {
                    *filled
                } else {
                    0
                }
            }
            Self::ReadingMeta { filled, .. } => HEADER_LEN + *filled,
        }
    }

    fn has_partial(&self) -> bool {
        match self {
            Self::ReadingHeader { filled, fd, .. } => *filled > 0 || fd.is_some(),
            Self::ReadingMeta { .. } => true,
        }
    }
}

struct ClientConn {
    stream: UnixStream,
    state: ConnReadState,
}

struct ReadyFrame {
    meta: Vec<u8>,
    fd: OwnedFd,
    payload_len: usize,
}

enum PumpOutcome {
    Frame(ReadyFrame),
    WouldBlock,
    Disconnected { partial_bytes: usize },
}

/// Multi-producer UDS consumer that accepts concurrent producer connections,
/// receives `SCM_RIGHTS` shared-memory fds + metadata, `mmap`s each payload
/// read-only via `Bytes::from_owner`, and decodes zero-copy with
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
    live_mappings: Arc<AtomicUsize>,
    last_mapped_range: Option<(usize, usize)>,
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
            live_mappings: Arc::new(AtomicUsize::new(0)),
            last_mapped_range: None,
        })
    }

    /// Receive the next `(meta, RecordBatch)` from any connected producer.
    pub fn recv(&mut self) -> Result<(Vec<u8>, RecordBatch)> {
        let (meta, batch, _) = self.recv_with_mapping_range(None)?;
        Ok((meta, batch))
    }

    /// Receive the next `(meta, RecordBatch)` within `timeout`, returning
    /// `Err(IpcError::Timeout)` if the deadline expires.
    pub fn recv_timeout(&mut self, timeout: Duration) -> Result<(Vec<u8>, RecordBatch)> {
        let (meta, batch, _) = self.recv_with_mapping_range(Some(timeout))?;
        Ok((meta, batch))
    }

    /// Receive the next `(meta, RecordBatch)` together with the read-only
    /// `mmap` virtual address range `(start, end)` backing the zero-copy batch.
    pub fn recv_with_mapping_range(
        &mut self,
        timeout: Option<Duration>,
    ) -> Result<(Vec<u8>, RecordBatch, (usize, usize))> {
        let deadline = timeout.map(|t| Instant::now() + t);
        let frame = self.recv_raw_frame(deadline)?;
        let (batch, range) = self.map_and_decode(frame.fd, frame.payload_len)?;
        self.last_mapped_range = Some(range);
        Ok((frame.meta, batch, range))
    }

    /// Number of currently live `Mmap` regions held by returned `RecordBatch`es.
    pub fn live_mappings(&self) -> usize {
        self.live_mappings.load(Ordering::Acquire)
    }

    /// Virtual address range `(start, end)` of the most recently decoded mapping.
    pub fn last_mapped_range(&self) -> Option<(usize, usize)> {
        self.last_mapped_range
    }

    /// Non-blocking observation of current connection and partial-frame state.
    /// Also pumps pending accept/read events once without blocking so callers
    /// can observe newly arrived partial chunks from a producer.
    pub fn poll_nonblocking(&mut self) -> Result<()> {
        self.accept_pending()?;
        self.pump_all_nonblocking()?;
        Ok(())
    }

    /// Returns true if at least one complete frame is queued internally waiting
    /// to be mapped and returned by `recv`.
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

    fn recv_raw_frame(&mut self, deadline: Option<Instant>) -> Result<ReadyFrame> {
        self.recv_count = self.recv_count.wrapping_add(1);
        if let Some(frame) = self.ready.pop_front() {
            return Ok(frame);
        }

        // Periodically accept newly arriving producers even under saturation.
        if self.connections.is_empty() || (self.recv_count & 63) == 0 {
            self.accept_pending()?;
        }

        // Fast path: try pumping already-connected sockets without a `poll()` syscall.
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
                    configure_control_stream_socket(&stream)?;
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
                // Dropping `ClientConn` closes both the client socket and any
                // orphaned `OwnedFd` held inside `ConnReadState::ReadingMeta`.
                self.connections.swap_remove(idx);
            }
        }
        Ok(())
    }

    fn map_and_decode(
        &self,
        fd: OwnedFd,
        payload_len: usize,
    ) -> Result<(RecordBatch, (usize, usize))> {
        let mmap = map_received_fd_readonly(&fd, payload_len)?;
        // Close the received shm file descriptor immediately after `mmap(2)`.
        // POSIX guarantees the mapping remains valid until `munmap(2)` on drop,
        // and closing early avoids hitting macOS's low default `RLIMIT_NOFILE`.
        drop(fd);

        let map_start = mmap.as_ptr() as usize;
        let map_end = map_start + mmap.len();

        let owned = OwnedMmap::new(mmap, Arc::clone(&self.live_mappings));
        let bytes = Bytes::from_owner(owned);
        let buffer = Buffer::from(bytes);

        let batch = decode_single_batch_aligned(buffer)?;
        verify_batch_buffers(&batch, Some((map_start, map_end)))?;
        Ok((batch, (map_start, map_end)))
    }
}

#[cfg(target_os = "linux")]
fn map_received_fd_readonly(fd: &OwnedFd, payload_len: usize) -> Result<Mmap> {
    // `memmap2::MmapOptions::map_if_safe` verifies via `F_GET_SEALS` that the
    // memfd carries at least `F_SEAL_WRITE | F_SEAL_SHRINK` and that
    // `payload_len <= file_size`, making the read-only mapping sound with ZERO
    // `unsafe` code in this crate.
    MmapOptions::new()
        .len(payload_len)
        .map_if_safe(fd)
        .map_err(|err| IpcError::Protocol(format!("sealed memfd map_if_safe failed: {err}")))
}

#[cfg(not(target_os = "linux"))]
fn map_received_fd_readonly(fd: &OwnedFd, payload_len: usize) -> Result<Mmap> {
    // macOS has no `F_GET_SEALS` (`map_if_safe` returns `NotSupported`).
    // Verify via `fstat` that the backing object is at least `payload_len` bytes
    // (note: XNU rounds POSIX shm `st_size` up to the 16 KiB page boundary on
    // Apple Silicon, so `st_size >= payload_len`), then map exact `payload_len`
    // bytes with `PROT_READ`.
    let stat = rustix::fs::fstat(fd)?;
    let obj_len = u64::try_from(stat.st_size).unwrap_or(0);
    if obj_len < payload_len as u64 {
        return Err(IpcError::Protocol(format!(
            "received shm object length {obj_len} is smaller than header payload_len {payload_len}"
        )));
    }
    // SAFETY: On macOS, the producer unlinked the POSIX shm object, unmapped
    // its writable mapping, closed `rw_fd`, and sent an `O_RDONLY` fd whose
    // size we verified above. macOS lacks kernel-enforced cross-process write
    // seals, so soundness relies on producer protocol discipline (documented in
    // FINDINGS.md).
    let mmap = unsafe { MmapOptions::new().len(payload_len).map(fd)? };
    Ok(mmap)
}

fn pump_connection(conn: &mut ClientConn) -> Result<PumpOutcome> {
    loop {
        match &mut conn.state {
            ConnReadState::ReadingHeader { buf, filled, fd } => {
                let mut cmsg_space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(4))];
                let mut cmsg_buf = RecvAncillaryBuffer::new(&mut cmsg_space);
                let mut iov = [IoSliceMut::new(&mut buf[*filled..HEADER_LEN])];

                let res = recvmsg(
                    &conn.stream,
                    &mut iov,
                    &mut cmsg_buf,
                    recvmsg_flags_cmsg_cloexec(),
                );
                match res {
                    Ok(msg) => {
                        if msg.flags.contains(ReturnFlags::CTRUNC) {
                            let partial = conn.state.partial_bytes().max(1);
                            return Ok(PumpOutcome::Disconnected {
                                partial_bytes: partial,
                            });
                        }

                        // Drain all ancillary fds so none ever leak.
                        let mut extra_fd_error = false;
                        for cmsg in cmsg_buf.drain() {
                            if let RecvAncillaryMessage::ScmRights(iter) = cmsg {
                                for received_fd in iter {
                                    ensure_fd_cloexec(&received_fd)?;
                                    if fd.is_none() {
                                        *fd = Some(received_fd);
                                    } else {
                                        extra_fd_error = true;
                                    }
                                }
                            }
                        }
                        if extra_fd_error {
                            return Err(IpcError::Protocol(
                                "received more than one SCM_RIGHTS fd in a single header"
                                    .to_string(),
                            ));
                        }

                        if msg.bytes == 0 {
                            let partial = conn.state.partial_bytes();
                            return Ok(PumpOutcome::Disconnected {
                                partial_bytes: partial,
                            });
                        }

                        *filled += msg.bytes;
                        if *filled < HEADER_LEN {
                            continue;
                        }

                        let parsed = FrameHeader::decode(buf)?;
                        let received_fd = fd.take().ok_or_else(|| {
                            IpcError::Protocol(
                                "received scm_rights_shm header without an attached fd".to_string(),
                            )
                        })?;

                        if parsed.meta_len == 0 {
                            conn.state = ConnReadState::new();
                            return Ok(PumpOutcome::Frame(ReadyFrame {
                                meta: Vec::new(),
                                fd: received_fd,
                                payload_len: parsed.payload_len,
                            }));
                        }

                        conn.state = ConnReadState::ReadingMeta {
                            fd: received_fd,
                            payload_len: parsed.payload_len,
                            meta: vec![0u8; parsed.meta_len],
                            filled: 0,
                        };
                    }
                    Err(Errno::INTR) => continue,
                    Err(Errno::AGAIN) => return Ok(PumpOutcome::WouldBlock),
                    Err(err) if is_peer_disconnect(err) => {
                        let partial = conn.state.partial_bytes();
                        return Ok(PumpOutcome::Disconnected {
                            partial_bytes: partial,
                        });
                    }
                    Err(err) => return Err(err.into()),
                }
            }
            ConnReadState::ReadingMeta { meta, filled, .. } => {
                // Read AT MOST the exact remaining metadata bytes so we never
                // consume byte 0 (and the attached SCM_RIGHTS) of the next frame.
                match recv(&conn.stream, &mut meta[*filled..], RecvFlags::empty()) {
                    Ok((n, _recv_len)) => {
                        if n == 0 {
                            let partial = conn.state.partial_bytes();
                            return Ok(PumpOutcome::Disconnected {
                                partial_bytes: partial,
                            });
                        }
                        *filled += n;
                        if *filled == meta.len() {
                            let prev = std::mem::replace(&mut conn.state, ConnReadState::new());
                            if let ConnReadState::ReadingMeta {
                                fd,
                                payload_len,
                                meta,
                                ..
                            } = prev
                            {
                                return Ok(PumpOutcome::Frame(ReadyFrame {
                                    meta,
                                    fd,
                                    payload_len,
                                }));
                            }
                            unreachable!();
                        }
                    }
                    Err(Errno::INTR) => continue,
                    Err(Errno::AGAIN) => return Ok(PumpOutcome::WouldBlock),
                    Err(err) if is_peer_disconnect(err) => {
                        let partial = conn.state.partial_bytes();
                        return Ok(PumpOutcome::Disconnected {
                            partial_bytes: partial,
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
        let vals = Float64Array::from_iter_values((0..rows).map(|i| i as f64 * 0.25));
        RecordBatch::try_new(schema, vec![Arc::new(ids), Arc::new(vals)]).unwrap()
    }

    #[test]
    fn roundtrip_zero_copy_alignment_and_auto_munmap() {
        let dir = tempfile::tempdir().unwrap();
        let sock_path = dir.path().join("scm_unit.sock");

        let mut consumer = Consumer::bind(&sock_path).unwrap();
        let mut producer = Producer::connect(&sock_path).unwrap();

        let expected = test_batch(4096);
        let expected_meta = b"producer=0;seq=42";
        producer.send(expected_meta, &expected).unwrap();

        assert_eq!(consumer.live_mappings(), 0);
        let (meta, received, (map_start, map_end)) = consumer
            .recv_with_mapping_range(Some(Duration::from_secs(5)))
            .unwrap();

        assert_eq!(meta, expected_meta);
        assert_eq!(received, expected);
        assert_eq!(consumer.live_mappings(), 1);
        assert_eq!(consumer.last_mapped_range(), Some((map_start, map_end)));

        // Explicitly re-verify zero-copy pointers lie inside the mmap range and
        // are 64-byte aligned (runs on both Linux and macOS).
        let checked = verify_batch_buffers(&received, Some((map_start, map_end))).unwrap();
        assert!(checked >= 2, "expected >=2 Arrow buffers checked, got {checked}");

        // Dropping the RecordBatch must automatically drop `Bytes` -> `OwnedMmap` -> `munmap`.
        drop(received);
        assert_eq!(
            consumer.live_mappings(),
            0,
            "Mmap was not unmapped when RecordBatch dropped"
        );
    }

    #[test]
    fn shm_fd_rejects_writable_mmap() {
        let dir = tempfile::tempdir().unwrap();
        let sock_path = dir.path().join("scm_ro_check.sock");
        let mut consumer = Consumer::bind(&sock_path).unwrap();
        let mut producer = Producer::connect(&sock_path).unwrap();

        let batch = test_batch(64);
        producer.send(b"ro-check", &batch).unwrap();

        let frame = consumer
            .recv_raw_frame(Some(Instant::now() + Duration::from_secs(5)))
            .unwrap();

        // Attempting to map the received fd writable MUST fail on BOTH Linux
        // (F_SEAL_WRITE) and macOS (O_RDONLY shm fd -> EPERM/EACCES).
        let write_map = unsafe {
            MmapOptions::new()
                .len(frame.payload_len)
                .map_mut(&frame.fd)
        };
        assert!(
            write_map.is_err(),
            "received shared-memory fd must reject writable mmap on this platform"
        );

        // On Linux, also verify the exact seal bits via `F_GET_SEALS`.
        #[cfg(target_os = "linux")]
        {
            use rustix::fs::{fcntl_get_seals, SealFlags};
            let seals = fcntl_get_seals(&frame.fd).unwrap();
            assert!(seals.contains(SealFlags::WRITE));
            assert!(seals.contains(SealFlags::SHRINK));
            assert!(seals.contains(SealFlags::GROW));
            assert!(seals.contains(SealFlags::SEAL));
        }
    }

    #[test]
    fn shm_fd_mprotect_write_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let sock_path = dir.path().join("scm_mprotect_check.sock");
        let mut consumer = Consumer::bind(&sock_path).unwrap();
        let mut producer = Producer::connect(&sock_path).unwrap();

        let batch = test_batch(64);
        producer.send(b"mprotect-check", &batch).unwrap();

        let frame = consumer
            .recv_raw_frame(Some(Instant::now() + Duration::from_secs(5)))
            .unwrap();
        let ro_mmap = map_received_fd_readonly(&frame.fd, frame.payload_len).unwrap();

        // `Mmap::make_mut` invokes `mprotect(PROT_READ | PROT_WRITE)` on the
        // existing read-only mapping. Both Linux (sealed memfd) and macOS
        // (`O_RDONLY` shm fd capping `max_prot`) must reject it with EACCES/EPERM.
        let err = ro_mmap
            .make_mut()
            .expect_err("mprotect(PROT_READ | PROT_WRITE) on received read-only mapping must fail");
        assert_eq!(
            err.kind(),
            std::io::ErrorKind::PermissionDenied,
            "expected PermissionDenied (EACCES/EPERM) from mprotect, got {err:?}"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn producer_kept_fd_cannot_mutate_sealed_memfd() {
        use rustix::fs::{fcntl_add_seals, ftruncate, memfd_create, MemfdFlags, SealFlags};

        let dir = tempfile::tempdir().unwrap();
        let sock_path = dir.path().join("scm_linux_kept_fd.sock");
        let mut consumer = Consumer::bind(&sock_path).unwrap();
        let producer = Producer::connect(&sock_path).unwrap();

        let payload_len = 4096usize;
        let kept_fd = memfd_create(
            c"p2_kept_fd_test",
            MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
        )
        .unwrap();
        let initial = vec![0x11u8; payload_len];
        let mut written = 0;
        while written < initial.len() {
            written += rustix::io::write(&kept_fd, &initial[written..]).unwrap();
        }
        fcntl_add_seals(
            &kept_fd,
            SealFlags::WRITE | SealFlags::SHRINK | SealFlags::GROW | SealFlags::SEAL,
        )
        .unwrap();

        // Send the sealed memfd over SCM_RIGHTS while KEEPING `kept_fd` open.
        let header = FrameHeader::encode(0, payload_len).unwrap();
        producer
            .send_header_fd_and_meta(&header, &kept_fd, &[])
            .unwrap();

        let frame = consumer
            .recv_raw_frame(Some(Instant::now() + Duration::from_secs(5)))
            .unwrap();
        let cons_mmap = map_received_fd_readonly(&frame.fd, frame.payload_len).unwrap();
        assert_eq!(cons_mmap[0], 0x11);

        // Even with the original fd retained, Linux refuses write, truncate,
        // and writable mmap with EPERM/EACCES.
        let write_err = rustix::io::write(&kept_fd, &[0x42u8])
            .expect_err("write to sealed memfd via kept fd must fail");
        assert_eq!(write_err, Errno::PERM);

        let trunc_err =
            ftruncate(&kept_fd, 0).expect_err("ftruncate on sealed memfd via kept fd must fail");
        assert_eq!(trunc_err, Errno::PERM);

        let map_mut_err = unsafe { MmapOptions::new().len(payload_len).map_mut(&kept_fd) }
            .expect_err("writable mmap on sealed memfd via kept fd must fail");
        assert_eq!(map_mut_err.kind(), std::io::ErrorKind::PermissionDenied);

        assert_eq!(cons_mmap[0], 0x11);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn producer_kept_mapping_can_mutate_consumer_view() {
        use rustix::fs::{ftruncate, Mode};
        use rustix::shm;

        struct TestUnlinkGuard(Option<String>);
        impl Drop for TestUnlinkGuard {
            fn drop(&mut self) {
                if let Some(name) = self.0.take() {
                    let _ = shm::unlink(name.as_str());
                }
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let sock_path = dir.path().join("scm_macos_kept_map.sock");
        let mut consumer = Consumer::bind(&sock_path).unwrap();
        let producer = Producer::connect(&sock_path).unwrap();

        let payload_len = 4096usize;
        let name = format!("/p2_mut_{:x}", std::process::id());
        let _ = shm::unlink(name.as_str());
        let rw_fd = shm::open(
            name.as_str(),
            shm::OFlags::CREATE | shm::OFlags::EXCL | shm::OFlags::RDWR,
            Mode::RUSR | Mode::WUSR,
        )
        .unwrap();
        let mut guard = TestUnlinkGuard(Some(name.clone()));

        ftruncate(&rw_fd, payload_len as u64).unwrap();
        let ro_fd = shm::open(name.as_str(), shm::OFlags::RDONLY, Mode::empty()).unwrap();
        shm::unlink(name.as_str()).unwrap();
        guard.0 = None;

        // Producer keeps its writable mapping alive after sending `ro_fd`.
        let mut prod_mmap = unsafe { MmapOptions::new().len(payload_len).map_mut(&rw_fd).unwrap() };
        prod_mmap.fill(0x11);

        let header = FrameHeader::encode(0, payload_len).unwrap();
        producer
            .send_header_fd_and_meta(&header, &ro_fd, &[])
            .unwrap();
        drop(ro_fd);

        let frame = consumer
            .recv_raw_frame(Some(Instant::now() + Duration::from_secs(5)))
            .unwrap();
        let cons_mmap = map_received_fd_readonly(&frame.fd, frame.payload_len).unwrap();

        let before = unsafe { std::ptr::read_volatile(cons_mmap.as_ptr()) };
        assert_eq!(before, 0x11);

        // Because macOS has no kernel write seal, mutating through the
        // producer's kept writable mapping changes what the consumer sees live.
        unsafe {
            std::ptr::write_volatile(prod_mmap.as_mut_ptr(), 0x42);
        }
        let after = unsafe { std::ptr::read_volatile(cons_mmap.as_ptr()) };
        assert_eq!(
            after, 0x42,
            "consumer's read-only mapping must observe producer's kept-mapping write on macOS"
        );

        drop(cons_mmap);
        drop(prod_mmap);
        drop(rw_fd);
    }
}
