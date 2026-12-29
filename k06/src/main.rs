use std::alloc::{Layout, alloc, dealloc};
use std::env;
use std::ffi::CString;
use std::hint::black_box;
use std::mem::{self, size_of};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::panic::RefUnwindSafe;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr::{self, NonNull};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use arrow_array::{Array, Float64Array, Int64Array, RecordBatch};
use arrow_buffer::Buffer;
use arrow_ipc::MetadataVersion;
use arrow_ipc::reader::StreamDecoder;
use arrow_ipc::writer::{IpcWriteOptions, StreamWriter};
use arrow_schema::{DataType, Field, Schema};

const TOTAL_COLUMN_BYTES: usize = 1024 * 1024 * 1024; // 1 GiB
const BYTES_PER_ROW: usize = 16; // Int64 (8) + Float64 (8)
const SPARSE_ROW_STRIDE: usize = 4096 / BYTES_PER_ROW; // 256 rows = 4 KiB of column data
const SMALL_ROWS: usize = 4_096; // 64 KiB of column data
const LARGE_ROWS: usize = 65_536; // 1 MiB of column data
const ALIGN_64: usize = 64;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Transport {
    Stream,
    Descriptor,
}

impl Transport {
    fn as_str(self) -> &'static str {
        match self {
            Transport::Stream => "stream",
            Transport::Descriptor => "descriptor",
        }
    }

    fn parse(s: &str) -> Result<Self, String> {
        match s {
            "stream" => Ok(Transport::Stream),
            "descriptor" => Ok(Transport::Descriptor),
            _ => Err(format!("invalid transport: {s}")),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum ReadMode {
    Sparse,
    All,
}

impl ReadMode {
    fn as_str(self) -> &'static str {
        match self {
            ReadMode::Sparse => "sparse_4kib",
            ReadMode::All => "all_values",
        }
    }

    fn parse(s: &str) -> Result<Self, String> {
        match s {
            "sparse_4kib" | "sparse" => Ok(ReadMode::Sparse),
            "all_values" | "all" => Ok(ReadMode::All),
            _ => Err(format!("invalid read mode: {s}")),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum ShmFillMode {
    Mmap,
    #[cfg(target_os = "linux")]
    Write,
}

impl ShmFillMode {
    fn as_str(self) -> &'static str {
        match self {
            ShmFillMode::Mmap => "mmap",
            #[cfg(target_os = "linux")]
            ShmFillMode::Write => "write",
        }
    }

    fn parse(s: &str) -> Result<Self, String> {
        match s {
            "mmap" => Ok(ShmFillMode::Mmap),
            #[cfg(target_os = "linux")]
            "write" => Ok(ShmFillMode::Write),
            _ => Err(format!("invalid shm fill mode on this OS: {s}")),
        }
    }
}

#[derive(Copy, Clone, Debug)]
struct SyntheticSlowdown {
    sleep_us_per_batch: u64,
    extra_copies_per_batch: usize,
}

impl SyntheticSlowdown {
    const NONE: Self = Self {
        sleep_us_per_batch: 0,
        extra_copies_per_batch: 0,
    };
}

// ---------------------------------------------------------------------------
// Backing allocations for zero-copy in-place Arrow IPC decoding
// ---------------------------------------------------------------------------

struct AlignedAllocation {
    ptr: NonNull<u8>,
    layout: Layout,
    drop_counter: Option<Arc<AtomicUsize>>,
}

unsafe impl Send for AlignedAllocation {}
unsafe impl Sync for AlignedAllocation {}
impl RefUnwindSafe for AlignedAllocation {}

impl AlignedAllocation {
    fn new_uninit(len: usize, drop_counter: Option<Arc<AtomicUsize>>) -> Result<Self, String> {
        let alloc_len = len.max(1);
        let layout = Layout::from_size_align(alloc_len, ALIGN_64)
            .map_err(|e| format!("invalid layout ({alloc_len}, {ALIGN_64}): {e}"))?;
        let raw = unsafe { alloc(layout) };
        let ptr = NonNull::new(raw).ok_or_else(|| format!("alloc failed for {alloc_len} bytes"))?;
        Ok(Self {
            ptr,
            layout,
            drop_counter,
        })
    }

    fn as_mut_ptr(&self) -> *mut u8 {
        self.ptr.as_ptr()
    }
}

impl Drop for AlignedAllocation {
    fn drop(&mut self) {
        unsafe {
            dealloc(self.ptr.as_ptr(), self.layout);
        }
        if let Some(c) = &self.drop_counter {
            c.fetch_add(1, Ordering::Relaxed);
        }
    }
}

struct MmapAllocation {
    ptr: NonNull<u8>,
    len: usize,
    drop_counter: Arc<AtomicUsize>,
}

unsafe impl Send for MmapAllocation {}
unsafe impl Sync for MmapAllocation {}
impl RefUnwindSafe for MmapAllocation {}

impl MmapAllocation {
    fn map_readonly(fd: RawFd, len: usize, drop_counter: Arc<AtomicUsize>) -> Result<Self, String> {
        if len == 0 {
            return Err("cannot mmap 0-length payload".to_string());
        }
        let mapped = unsafe {
            libc::mmap(
                ptr::null_mut(),
                len,
                libc::PROT_READ,
                libc::MAP_SHARED,
                fd,
                0,
            )
        };
        if mapped == libc::MAP_FAILED {
            let err = std::io::Error::last_os_error();
            return Err(format!("consumer mmap(len={len}) failed: {err}"));
        }
        let ptr = NonNull::new(mapped.cast::<u8>())
            .ok_or_else(|| "mmap returned null pointer".to_string())?;
        Ok(Self {
            ptr,
            len,
            drop_counter,
        })
    }
}

impl Drop for MmapAllocation {
    fn drop(&mut self) {
        let rc = unsafe { libc::munmap(self.ptr.as_ptr().cast(), self.len) };
        debug_assert_eq!(rc, 0, "munmap failed: {}", std::io::Error::last_os_error());
        self.drop_counter.fetch_add(1, Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------------------
// Low-level POSIX socket & shared memory helpers (Linux + macOS)
// ---------------------------------------------------------------------------

#[derive(Copy, Clone, Debug)]
struct SockBufInfo {
    granted_snd: usize,
    granted_rcv: usize,
    set_snd_errno: i32,
    set_rcv_errno: i32,
}

fn configure_sockbufs(fd: RawFd, req: Option<usize>) -> Result<SockBufInfo, String> {
    let mut set_snd_errno = 0;
    let mut set_rcv_errno = 0;
    if let Some(bytes) = req {
        let val: libc::c_int = bytes
            .try_into()
            .map_err(|_| format!("buffer size overflow: {bytes}"))?;
        let rc_s = unsafe {
            libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_SNDBUF,
                (&val as *const libc::c_int).cast(),
                size_of::<libc::c_int>() as libc::socklen_t,
            )
        };
        if rc_s != 0 {
            set_snd_errno = std::io::Error::last_os_error().raw_os_error().unwrap_or(-1);
        }
        let rc_r = unsafe {
            libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_RCVBUF,
                (&val as *const libc::c_int).cast(),
                size_of::<libc::c_int>() as libc::socklen_t,
            )
        };
        if rc_r != 0 {
            set_rcv_errno = std::io::Error::last_os_error().raw_os_error().unwrap_or(-1);
        }
    }

    let granted_snd = get_sockbuf(fd, libc::SO_SNDBUF)?;
    let granted_rcv = get_sockbuf(fd, libc::SO_RCVBUF)?;
    Ok(SockBufInfo {
        granted_snd,
        granted_rcv,
        set_snd_errno,
        set_rcv_errno,
    })
}

fn get_sockbuf(fd: RawFd, opt: libc::c_int) -> Result<usize, String> {
    let mut val: libc::c_int = 0;
    let mut len: libc::socklen_t = size_of::<libc::c_int>() as libc::socklen_t;
    let rc = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            opt,
            (&mut val as *mut libc::c_int).cast(),
            &mut len,
        )
    };
    if rc != 0 {
        return Err(format!(
            "getsockopt({opt}) failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(val.max(0) as usize)
}

fn write_all_fd(fd: RawFd, mut buf: &[u8]) -> Result<(), String> {
    while !buf.is_empty() {
        let n = unsafe { libc::write(fd, buf.as_ptr().cast(), buf.len()) };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(format!("write failed: {err}"));
        }
        if n == 0 {
            return Err("write returned 0 bytes".to_string());
        }
        buf = &buf[n as usize..];
    }
    Ok(())
}

fn writev_two(fd: RawFd, a: &[u8], b: &[u8]) -> Result<(), String> {
    let mut off_a = 0usize;
    let mut off_b = 0usize;
    let total = a.len() + b.len();
    let mut written = 0usize;
    while written < total {
        let mut iovs = [
            libc::iovec {
                iov_base: ptr::null_mut(),
                iov_len: 0,
            },
            libc::iovec {
                iov_base: ptr::null_mut(),
                iov_len: 0,
            },
        ];
        let count = if off_a < a.len() {
            iovs[0].iov_base = a[off_a..].as_ptr() as *mut libc::c_void;
            iovs[0].iov_len = a.len() - off_a;
            iovs[1].iov_base = b.as_ptr() as *mut libc::c_void;
            iovs[1].iov_len = b.len();
            2
        } else {
            iovs[0].iov_base = b[off_b..].as_ptr() as *mut libc::c_void;
            iovs[0].iov_len = b.len() - off_b;
            1
        };
        let n = unsafe { libc::writev(fd, iovs.as_ptr(), count) };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(format!("writev failed: {err}"));
        }
        if n == 0 {
            return Err("writev returned 0 bytes".to_string());
        }
        let mut rem = n as usize;
        written += rem;
        if off_a < a.len() {
            let take = rem.min(a.len() - off_a);
            off_a += take;
            rem -= take;
        }
        off_b += rem;
    }
    Ok(())
}

unsafe fn read_exact_raw(fd: RawFd, ptr: *mut u8, len: usize) -> Result<(), String> {
    let mut off = 0usize;
    while off < len {
        let n = unsafe { libc::read(fd, ptr.add(off).cast(), len - off) };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(format!("read failed: {err}"));
        }
        if n == 0 {
            return Err(format!("unexpected EOF after {off}/{len} bytes"));
        }
        off += n as usize;
    }
    Ok(())
}

fn read_exact_slice(fd: RawFd, buf: &mut [u8]) -> Result<(), String> {
    unsafe { read_exact_raw(fd, buf.as_mut_ptr(), buf.len()) }
}

#[cfg(target_os = "linux")]
fn create_shm_object(payload: &[u8], _seq: u64, fill_mode: ShmFillMode) -> Result<RawFd, String> {
    let name = CString::new("k06").unwrap();
    let fd = unsafe { libc::memfd_create(name.as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(format!(
            "memfd_create failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    let res = match fill_mode {
        ShmFillMode::Mmap => fill_shm_via_mmap(fd, payload),
        ShmFillMode::Write => write_all_fd(fd, payload),
    };
    if let Err(e) = res {
        unsafe { libc::close(fd) };
        return Err(e);
    }
    Ok(fd)
}

#[cfg(target_os = "macos")]
fn create_shm_object(payload: &[u8], seq: u64, _fill_mode: ShmFillMode) -> Result<RawFd, String> {
    let pid = std::process::id();
    // macOS PSHMNAMLEN is 31 bytes including leading '/'. Keep well below 31.
    let name = format!("/k06_{}_{}", pid, seq);
    let cname = CString::new(name.as_str()).map_err(|e| format!("cstring: {e}"))?;
    let mode: libc::c_uint = 0o600;
    let fd = unsafe {
        libc::shm_open(
            cname.as_ptr(),
            libc::O_RDWR | libc::O_CREAT | libc::O_EXCL,
            mode,
        )
    };
    if fd < 0 {
        return Err(format!(
            "shm_open({name}) failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    // Unlink immediately while keeping the open file descriptor alive.
    let unlink_rc = unsafe { libc::shm_unlink(cname.as_ptr()) };
    if unlink_rc != 0 {
        let err = std::io::Error::last_os_error();
        unsafe { libc::close(fd) };
        return Err(format!("shm_unlink({name}) failed: {err}"));
    }
    if let Err(e) = fill_shm_via_mmap(fd, payload) {
        unsafe { libc::close(fd) };
        return Err(e);
    }
    Ok(fd)
}

fn fill_shm_via_mmap(fd: RawFd, payload: &[u8]) -> Result<(), String> {
    let len = payload.len();
    let rc = unsafe { libc::ftruncate(fd, len as libc::off_t) };
    if rc != 0 {
        return Err(format!(
            "ftruncate(len={len}) failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    let mapped = unsafe {
        libc::mmap(
            ptr::null_mut(),
            len,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            fd,
            0,
        )
    };
    if mapped == libc::MAP_FAILED {
        return Err(format!(
            "producer mmap(len={len}) failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    unsafe {
        ptr::copy_nonoverlapping(payload.as_ptr(), mapped.cast::<u8>(), len);
        let urc = libc::munmap(mapped, len);
        if urc != 0 {
            return Err(format!(
                "producer munmap(len={len}) failed: {}",
                std::io::Error::last_os_error()
            ));
        }
    }
    Ok(())
}

fn send_fd_with_header(sock_fd: RawFd, fd_to_send: RawFd, payload_len: u64, seq: u64) -> Result<(), String> {
    let mut header = [0u8; 16];
    header[0..8].copy_from_slice(&payload_len.to_le_bytes());
    header[8..16].copy_from_slice(&seq.to_le_bytes());

    let mut iov = libc::iovec {
        iov_base: header.as_mut_ptr().cast(),
        iov_len: header.len(),
    };

    let cmsg_space = unsafe { libc::CMSG_SPACE(size_of::<RawFd>() as libc::c_uint) } as usize;
    let mut cbuf = [0u64; 16];
    assert!(cmsg_space <= size_of_val(&cbuf));

    let mut msg: libc::msghdr = unsafe { mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1 as _;
    msg.msg_control = cbuf.as_mut_ptr().cast();
    msg.msg_controllen = cmsg_space as _;

    unsafe {
        let cmsg = libc::CMSG_FIRSTHDR(&msg);
        if cmsg.is_null() {
            return Err("CMSG_FIRSTHDR returned null".to_string());
        }
        (*cmsg).cmsg_level = libc::SOL_SOCKET;
        (*cmsg).cmsg_type = libc::SCM_RIGHTS;
        (*cmsg).cmsg_len = libc::CMSG_LEN(size_of::<RawFd>() as libc::c_uint) as _;
        ptr::copy_nonoverlapping(
            (&fd_to_send as *const RawFd).cast::<u8>(),
            libc::CMSG_DATA(cmsg),
            size_of::<RawFd>(),
        );
    }

    let sent = loop {
        let n = unsafe { libc::sendmsg(sock_fd, &msg, 0) };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(format!("sendmsg(seq={seq}) failed: {err}"));
        }
        break n as usize;
    };

    if sent == 0 {
        return Err(format!("sendmsg(seq={seq}) returned 0"));
    }
    if sent < header.len() {
        write_all_fd(sock_fd, &header[sent..])?;
    }
    Ok(())
}

fn recv_fd_with_header(sock_fd: RawFd, expected_seq: u64) -> Result<(RawFd, usize), String> {
    let mut header = [0u8; 16];
    let mut iov = libc::iovec {
        iov_base: header.as_mut_ptr().cast(),
        iov_len: header.len(),
    };

    let mut cbuf = [0u64; 16];
    let mut msg: libc::msghdr = unsafe { mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1 as _;
    msg.msg_control = cbuf.as_mut_ptr().cast();
    msg.msg_controllen = size_of_val(&cbuf) as _;

    #[cfg(target_os = "linux")]
    let flags = libc::MSG_CMSG_CLOEXEC;
    #[cfg(not(target_os = "linux"))]
    let flags = 0;

    let got = loop {
        let n = unsafe { libc::recvmsg(sock_fd, &mut msg, flags) };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(format!("recvmsg(seq={expected_seq}) failed: {err}"));
        }
        break n as usize;
    };

    if got == 0 {
        return Err(format!("recvmsg(seq={expected_seq}): unexpected EOF"));
    }
    if (msg.msg_flags & libc::MSG_CTRUNC) != 0 {
        return Err(format!("recvmsg(seq={expected_seq}): MSG_CTRUNC set"));
    }

    let mut fds = Vec::new();
    unsafe {
        let mut cmsg = libc::CMSG_FIRSTHDR(&msg);
        while !cmsg.is_null() {
            if (*cmsg).cmsg_level == libc::SOL_SOCKET && (*cmsg).cmsg_type == libc::SCM_RIGHTS {
                let data_ptr = libc::CMSG_DATA(cmsg);
                let header_len = libc::CMSG_LEN(0) as usize;
                let cmsg_len = (*cmsg).cmsg_len as usize;
                if cmsg_len >= header_len {
                    let payload_bytes = cmsg_len - header_len;
                    let n_fds = payload_bytes / size_of::<RawFd>();
                    for i in 0..n_fds {
                        let mut fd: RawFd = -1;
                        ptr::copy_nonoverlapping(
                            data_ptr.add(i * size_of::<RawFd>()),
                            (&mut fd as *mut RawFd).cast::<u8>(),
                            size_of::<RawFd>(),
                        );
                        fds.push(fd);
                    }
                }
            }
            cmsg = libc::CMSG_NXTHDR(&msg, cmsg);
        }
    }

    if fds.len() != 1 {
        let got_fds = fds.len();
        for fd in fds {
            unsafe { libc::close(fd) };
        }
        return Err(format!(
            "recvmsg(seq={expected_seq}): expected 1 fd, got {got_fds}"
        ));
    }

    if got < header.len() {
        if let Err(e) = read_exact_slice(sock_fd, &mut header[got..]) {
            unsafe { libc::close(fds[0]) };
            return Err(e);
        }
    }

    let payload_len = u64::from_le_bytes(header[0..8].try_into().unwrap()) as usize;
    let seq = u64::from_le_bytes(header[8..16].try_into().unwrap());
    if seq != expected_seq {
        unsafe { libc::close(fds[0]) };
        return Err(format!(
            "header seq mismatch: expected {expected_seq}, got {seq}"
        ));
    }

    Ok((fds[0], payload_len))
}

// ---------------------------------------------------------------------------
// Arrow batch construction, IPC encoding/decoding, and reading
// ---------------------------------------------------------------------------

fn build_batch(num_rows: usize) -> Result<RecordBatch, String> {
    let schema = Arc::new(Schema::new(vec![
        Field::new("col_i64", DataType::Int64, false),
        Field::new("col_f64", DataType::Float64, false),
    ]));
    let mut i64_vals = Vec::with_capacity(num_rows);
    let mut f64_vals = Vec::with_capacity(num_rows);
    for i in 0..num_rows {
        i64_vals.push((i as i64).wrapping_mul(31).wrapping_add(7));
        f64_vals.push((i as f64) * 1.25 + 0.5);
    }
    let col0 = Arc::new(Int64Array::from(i64_vals));
    let col1 = Arc::new(Float64Array::from(f64_vals));
    RecordBatch::try_new(schema, vec![col0, col1]).map_err(|e| format!("build_batch: {e}"))
}

fn encode_batch_ipc(batch: &RecordBatch, out: &mut Vec<u8>) -> Result<(), String> {
    out.clear();
    let opts = IpcWriteOptions::try_new(64, false, MetadataVersion::V5)
        .map_err(|e| format!("IpcWriteOptions: {e}"))?;
    let mut writer = StreamWriter::try_new_with_options(out, batch.schema_ref(), opts)
        .map_err(|e| format!("StreamWriter::try_new_with_options: {e}"))?;
    writer
        .write(batch)
        .map_err(|e| format!("StreamWriter::write: {e}"))?;
    writer
        .finish()
        .map_err(|e| format!("StreamWriter::finish: {e}"))?;
    Ok(())
}

fn decode_batch_in_place(mut buffer: Buffer) -> Result<RecordBatch, String> {
    let mut decoder = StreamDecoder::new().with_require_alignment(true);
    let batch = decoder
        .decode(&mut buffer)
        .map_err(|e| format!("StreamDecoder::decode: {e}"))?
        .ok_or_else(|| "StreamDecoder returned None".to_string())?;
    drop(buffer);
    drop(decoder);
    Ok(batch)
}

fn read_batch_checksum(batch: &RecordBatch, mode: ReadMode) -> u64 {
    let col0 = batch
        .column(0)
        .as_any()
        .downcast_ref::<Int64Array>()
        .expect("col 0 Int64Array");
    let col1 = batch
        .column(1)
        .as_any()
        .downcast_ref::<Float64Array>()
        .expect("col 1 Float64Array");
    let i64s = col0.values();
    let f64s = col1.values();
    let n = batch.num_rows();
    let mut sum = 0u64;
    match mode {
        ReadMode::Sparse => {
            let mut idx = 0usize;
            while idx < n {
                sum = sum
                    .wrapping_add(i64s[idx] as u64)
                    .wrapping_add(f64s[idx].to_bits());
                idx += SPARSE_ROW_STRIDE;
            }
        }
        ReadMode::All => {
            for i in 0..n {
                sum = sum
                    .wrapping_add(i64s[i] as u64)
                    .wrapping_add(f64s[i].to_bits());
            }
        }
    }
    sum
}

fn expected_total_checksum(num_rows: usize, num_batches: usize, mode: ReadMode) -> Result<u64, String> {
    let batch = build_batch(num_rows)?;
    let one = read_batch_checksum(&batch, mode);
    Ok(one.wrapping_mul(num_batches as u64))
}

fn verify_in_place_pointers(batch: &RecordBatch, base_ptr: usize, backing_len: usize) -> Result<(), String> {
    let col0 = batch
        .column(0)
        .as_any()
        .downcast_ref::<Int64Array>()
        .ok_or("col0 downcast failed")?;
    let col1 = batch
        .column(1)
        .as_any()
        .downcast_ref::<Float64Array>()
        .ok_or("col1 downcast failed")?;
    let p0 = col0.values().as_ptr() as usize;
    let p1 = col1.values().as_ptr() as usize;
    let end = base_ptr + backing_len;
    if !(base_ptr <= p0 && p0 < end && base_ptr <= p1 && p1 < end) {
        return Err(format!(
            "decoded buffers not in-place: base={base_ptr:#x}..{end:#x}, p0={p0:#x}, p1={p1:#x}"
        ));
    }
    if p0 % 64 != 0 || p1 % 64 != 0 {
        return Err(format!(
            "decoded buffers not 64-byte aligned: p0={p0:#x}, p1={p1:#x}"
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Producer and Consumer roles (separate OS processes)
// ---------------------------------------------------------------------------

struct RoleConfig {
    sock_path: PathBuf,
    transport: Transport,
    num_rows: usize,
    num_batches: usize,
    read_mode: ReadMode,
    buf_bytes: Option<usize>,
    shm_fill: ShmFillMode,
    slowdown: SyntheticSlowdown,
    verify_in_place_first: bool,
}

fn run_producer(cfg: &RoleConfig) -> Result<(), String> {
    let stream = loop {
        match UnixStream::connect(&cfg.sock_path) {
            Ok(s) => break s,
            Err(e)
                if e.kind() == std::io::ErrorKind::NotFound
                    || e.kind() == std::io::ErrorKind::ConnectionRefused =>
            {
                thread::sleep(Duration::from_millis(1));
            }
            Err(e) => return Err(format!("producer connect failed: {e}")),
        }
    };
    let fd = stream.as_raw_fd();
    let bufs = configure_sockbufs(fd, cfg.buf_bytes)?;

    let batch = build_batch(cfg.num_rows)?;
    let mut encode_buf = Vec::with_capacity(cfg.num_rows * BYTES_PER_ROW + 2048);

    // Send 1 uncounted warm-up batch (seq = 0).
    send_one_batch(fd, &batch, &mut encode_buf, 0, cfg)?;

    // Wait for 1-byte GO from consumer (after consumer finished & dropped warm-up batch).
    let mut go = [0u8; 1];
    read_exact_slice(fd, &mut go)?;
    if go[0] != b'G' {
        return Err(format!("producer expected GO byte b'G', got {}", go[0]));
    }

    let t0 = Instant::now();
    for seq in 1..=(cfg.num_batches as u64) {
        if cfg.slowdown.sleep_us_per_batch > 0 {
            thread::sleep(Duration::from_micros(cfg.slowdown.sleep_us_per_batch));
        }
        send_one_batch(fd, &batch, &mut encode_buf, seq, cfg)?;
    }
    let send_elapsed_ns = t0.elapsed().as_nanos();

    // Wait for consumer DONE byte so socket stays open until consumer drops last batch.
    let mut done = [0u8; 1];
    read_exact_slice(fd, &mut done)?;
    if done[0] != b'D' {
        return Err(format!("producer expected DONE byte b'D', got {}", done[0]));
    }

    println!(
        "PRODUCER_RESULT prod_snd_granted={} prod_rcv_granted={} prod_snd_err={} prod_rcv_err={} encoded_bytes={} send_ns={}",
        bufs.granted_snd,
        bufs.granted_rcv,
        bufs.set_snd_errno,
        bufs.set_rcv_errno,
        encode_buf.len(),
        send_elapsed_ns
    );
    Ok(())
}

fn send_one_batch(
    sock_fd: RawFd,
    batch: &RecordBatch,
    encode_buf: &mut Vec<u8>,
    seq: u64,
    cfg: &RoleConfig,
) -> Result<(), String> {
    encode_batch_ipc(batch, encode_buf)?;
    match cfg.transport {
        Transport::Stream => {
            let len_bytes = (encode_buf.len() as u64).to_le_bytes();
            writev_two(sock_fd, &len_bytes, encode_buf)?;
        }
        Transport::Descriptor => {
            let shm_fd = create_shm_object(encode_buf, seq, cfg.shm_fill)?;
            let send_res = send_fd_with_header(sock_fd, shm_fd, encode_buf.len() as u64, seq);
            unsafe { libc::close(shm_fd) };
            send_res?;
        }
    }
    Ok(())
}

fn run_consumer(cfg: &RoleConfig) -> Result<(), String> {
    if cfg.sock_path.exists() {
        let _ = std::fs::remove_file(&cfg.sock_path);
    }
    let listener = UnixListener::bind(&cfg.sock_path)
        .map_err(|e| format!("consumer bind {:?} failed: {e}", cfg.sock_path))?;
    let (stream, _) = listener
        .accept()
        .map_err(|e| format!("consumer accept failed: {e}"))?;
    let fd = stream.as_raw_fd();
    let bufs = configure_sockbufs(fd, cfg.buf_bytes)?;

    let drop_counter = Arc::new(AtomicUsize::new(0));
    let mut scratch_copy: Vec<u8> = Vec::new();

    // Receive, decode, read, and drop 1 uncounted warm-up batch (seq = 0).
    let warmup_sum = recv_decode_read_drop(
        fd,
        0,
        cfg,
        &drop_counter,
        cfg.verify_in_place_first,
        &mut scratch_copy,
    )?;
    black_box(warmup_sum);
    let drops_after_warmup = drop_counter.load(Ordering::Relaxed);
    if drops_after_warmup != 1 {
        return Err(format!(
            "expected drop_counter=1 after warm-up batch, got {drops_after_warmup}"
        ));
    }

    // Start clock and release producer with 1-byte GO.
    let t_start = Instant::now();
    write_all_fd(fd, b"G")?;

    let mut total_checksum = 0u64;
    for seq in 1..=(cfg.num_batches as u64) {
        let sum = recv_decode_read_drop(
            fd,
            seq,
            cfg,
            &drop_counter,
            false,
            &mut scratch_copy,
        )?;
        total_checksum = total_checksum.wrapping_add(sum);
    }

    let elapsed = t_start.elapsed();
    let elapsed_ns = elapsed.as_nanos();
    let elapsed_s = elapsed.as_secs_f64();

    // Tell producer we finished and dropped the last batch.
    write_all_fd(fd, b"D")?;

    let expected = expected_total_checksum(cfg.num_rows, cfg.num_batches, cfg.read_mode)?;
    if total_checksum != expected {
        return Err(format!(
            "checksum mismatch: got {total_checksum:#018x}, expected {expected:#018x}"
        ));
    }

    let final_drops = drop_counter.load(Ordering::Relaxed);
    let expected_drops = cfg.num_batches + 1;
    if final_drops != expected_drops {
        return Err(format!(
            "release/unmap count mismatch: got {final_drops}, expected {expected_drops}"
        ));
    }

    let column_bytes = (cfg.num_rows as u64) * (BYTES_PER_ROW as u64) * (cfg.num_batches as u64);
    let mb_per_s = (column_bytes as f64 / elapsed_s) / 1_000_000.0;

    println!(
        "CONSUMER_RESULT cons_snd_granted={} cons_rcv_granted={} cons_snd_err={} cons_rcv_err={} elapsed_ns={} elapsed_s={:.6} column_bytes={} mb_s={:.3} checksum={:#018x} releases={}",
        bufs.granted_snd,
        bufs.granted_rcv,
        bufs.set_snd_errno,
        bufs.set_rcv_errno,
        elapsed_ns,
        elapsed_s,
        column_bytes,
        mb_per_s,
        black_box(total_checksum),
        final_drops
    );
    Ok(())
}

fn recv_decode_read_drop(
    sock_fd: RawFd,
    expected_seq: u64,
    cfg: &RoleConfig,
    drop_counter: &Arc<AtomicUsize>,
    verify_in_place: bool,
    scratch_copy: &mut Vec<u8>,
) -> Result<u64, String> {
    let (base_ptr, backing_len, buffer) = match cfg.transport {
        Transport::Stream => {
            let mut len_bytes = [0u8; 8];
            read_exact_slice(sock_fd, &mut len_bytes)?;
            let payload_len = u64::from_le_bytes(len_bytes) as usize;
            let alloc_owner = AlignedAllocation::new_uninit(payload_len, Some(drop_counter.clone()))?;
            let ptr = alloc_owner.ptr;
            unsafe {
                read_exact_raw(sock_fd, alloc_owner.as_mut_ptr(), payload_len)?;
            }
            let base = ptr.as_ptr() as usize;
            let buf = unsafe { Buffer::from_custom_allocation(ptr, payload_len, Arc::new(alloc_owner)) };
            (base, payload_len, buf)
        }
        Transport::Descriptor => {
            let (shm_fd, payload_len) = recv_fd_with_header(sock_fd, expected_seq)?;
            let map_res = MmapAllocation::map_readonly(shm_fd, payload_len, drop_counter.clone());
            unsafe { libc::close(shm_fd) };
            let mmap_owner = map_res?;
            let ptr = mmap_owner.ptr;
            let base = ptr.as_ptr() as usize;
            let buf = unsafe { Buffer::from_custom_allocation(ptr, payload_len, Arc::new(mmap_owner)) };
            (base, payload_len, buf)
        }
    };

    if cfg.slowdown.extra_copies_per_batch > 0 {
        let src = buffer.as_slice();
        if scratch_copy.len() != src.len() {
            scratch_copy.resize(src.len(), 0);
        }
        for _ in 0..cfg.slowdown.extra_copies_per_batch {
            scratch_copy.copy_from_slice(src);
            black_box(scratch_copy.as_ptr());
        }
    }

    let drops_before = drop_counter.load(Ordering::Relaxed);
    let batch = decode_batch_in_place(buffer)?;
    if verify_in_place {
        verify_in_place_pointers(&batch, base_ptr, backing_len)?;
        // Backing allocation MUST still be alive while RecordBatch is alive!
        let drops_while_alive = drop_counter.load(Ordering::Relaxed);
        if drops_while_alive != drops_before {
            return Err(format!(
                "backing allocation released while batch still alive! before={drops_before} alive={drops_while_alive}"
            ));
        }
    }

    let sum = read_batch_checksum(&batch, cfg.read_mode);
    drop(batch);

    if verify_in_place {
        let drops_after = drop_counter.load(Ordering::Relaxed);
        if drops_after != drops_before + 1 {
            return Err(format!(
                "backing allocation NOT released immediately on batch drop! before={drops_before} after={drops_after}"
            ));
        }
    }
    Ok(sum)
}

// ---------------------------------------------------------------------------
// Orchestrator: spawns separate producer and consumer processes per trial
// ---------------------------------------------------------------------------

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Result<Self, String> {
        let base = env::temp_dir();
        let pid = std::process::id();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        // Keep path short for macOS sun_path (104 bytes max).
        let path = base.join(format!("{prefix}_{pid}_{}", nanos % 1_000_000_000));
        std::fs::create_dir_all(&path)
            .map_err(|e| format!("create_dir_all {:?}: {e}", path))?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[derive(Debug, Clone)]
struct TrialOutput {
    mb_s: f64,
    elapsed_s: f64,
    prod_snd: usize,
    prod_rcv: usize,
    cons_snd: usize,
    cons_rcv: usize,
    prod_snd_err: i32,
    prod_rcv_err: i32,
    cons_snd_err: i32,
    cons_rcv_err: i32,
    encoded_bytes: usize,
    checksum: String,
    releases: usize,
}

fn parse_kv(line: &str, key: &str) -> Result<String, String> {
    let prefix = format!("{key}=");
    for tok in line.split_whitespace() {
        if let Some(v) = tok.strip_prefix(&prefix) {
            return Ok(v.to_string());
        }
    }
    Err(format!("missing key {key} in line: {line}"))
}

fn run_one_trial(
    exe: &Path,
    dir: &Path,
    trial_id: usize,
    transport: Transport,
    num_rows: usize,
    num_batches: usize,
    read_mode: ReadMode,
    buf_bytes: Option<usize>,
    shm_fill: ShmFillMode,
    slowdown: SyntheticSlowdown,
    verify_in_place_first: bool,
) -> Result<TrialOutput, String> {
    let sock_path = dir.join(format!("s{trial_id}.sock"));
    let buf_arg = match buf_bytes {
        Some(b) => b.to_string(),
        None => "default".to_string(),
    };

    let common_args = |role: &str| -> Vec<String> {
        vec![
            "--role".to_string(),
            role.to_string(),
            "--sock".to_string(),
            sock_path.to_string_lossy().to_string(),
            "--transport".to_string(),
            transport.as_str().to_string(),
            "--rows".to_string(),
            num_rows.to_string(),
            "--batches".to_string(),
            num_batches.to_string(),
            "--read-mode".to_string(),
            read_mode.as_str().to_string(),
            "--buf".to_string(),
            buf_arg.clone(),
            "--shm-fill".to_string(),
            shm_fill.as_str().to_string(),
            "--sleep-us".to_string(),
            slowdown.sleep_us_per_batch.to_string(),
            "--extra-copies".to_string(),
            slowdown.extra_copies_per_batch.to_string(),
            "--verify-in-place".to_string(),
            if verify_in_place_first { "1" } else { "0" }.to_string(),
        ]
    };

    let cons_child = Command::new(exe)
        .args(common_args("consumer"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn consumer failed: {e}"))?;

    // Wait briefly until listener socket appears so producer connects cleanly.
    let wait_start = Instant::now();
    while !sock_path.exists() {
        if wait_start.elapsed() > Duration::from_secs(5) {
            break;
        }
        thread::sleep(Duration::from_millis(1));
    }

    let prod_child = Command::new(exe)
        .args(common_args("producer"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn producer failed: {e}"))?;

    let cons_out = cons_child
        .wait_with_output()
        .map_err(|e| format!("wait consumer: {e}"))?;
    let prod_out = prod_child
        .wait_with_output()
        .map_err(|e| format!("wait producer: {e}"))?;

    let _ = std::fs::remove_file(&sock_path);

    if !cons_out.status.success() || !prod_out.status.success() {
        return Err(format!(
            "trial failed (cons={}, prod={}):\ncons stderr: {}\nprod stderr: {}",
            cons_out.status,
            prod_out.status,
            String::from_utf8_lossy(&cons_out.stderr),
            String::from_utf8_lossy(&prod_out.stderr),
        ));
    }

    let cons_stdout = String::from_utf8_lossy(&cons_out.stdout);
    let prod_stdout = String::from_utf8_lossy(&prod_out.stdout);
    let cons_line = cons_stdout
        .lines()
        .find(|l| l.starts_with("CONSUMER_RESULT "))
        .ok_or_else(|| format!("missing CONSUMER_RESULT in: {cons_stdout}"))?;
    let prod_line = prod_stdout
        .lines()
        .find(|l| l.starts_with("PRODUCER_RESULT "))
        .ok_or_else(|| format!("missing PRODUCER_RESULT in: {prod_stdout}"))?;

    Ok(TrialOutput {
        mb_s: parse_kv(cons_line, "mb_s")?.parse().map_err(|e| format!("{e}"))?,
        elapsed_s: parse_kv(cons_line, "elapsed_s")?.parse().map_err(|e| format!("{e}"))?,
        prod_snd: parse_kv(prod_line, "prod_snd_granted")?.parse().map_err(|e| format!("{e}"))?,
        prod_rcv: parse_kv(prod_line, "prod_rcv_granted")?.parse().map_err(|e| format!("{e}"))?,
        cons_snd: parse_kv(cons_line, "cons_snd_granted")?.parse().map_err(|e| format!("{e}"))?,
        cons_rcv: parse_kv(cons_line, "cons_rcv_granted")?.parse().map_err(|e| format!("{e}"))?,
        prod_snd_err: parse_kv(prod_line, "prod_snd_err")?.parse().map_err(|e| format!("{e}"))?,
        prod_rcv_err: parse_kv(prod_line, "prod_rcv_err")?.parse().map_err(|e| format!("{e}"))?,
        cons_snd_err: parse_kv(cons_line, "cons_snd_err")?.parse().map_err(|e| format!("{e}"))?,
        cons_rcv_err: parse_kv(cons_line, "cons_rcv_err")?.parse().map_err(|e| format!("{e}"))?,
        encoded_bytes: parse_kv(prod_line, "encoded_bytes")?.parse().map_err(|e| format!("{e}"))?,
        checksum: parse_kv(cons_line, "checksum")?,
        releases: parse_kv(cons_line, "releases")?.parse().map_err(|e| format!("{e}"))?,
    })
}

fn batches_for_1gib(num_rows: usize) -> usize {
    let row_bytes = num_rows * BYTES_PER_ROW;
    assert_eq!(TOTAL_COLUMN_BYTES % row_bytes, 0);
    TOTAL_COLUMN_BYTES / row_bytes
}

fn batch_label(num_rows: usize) -> &'static str {
    match num_rows {
        SMALL_ROWS => "64KiB",
        LARGE_ROWS => "1MiB",
        _ => "custom",
    }
}

fn format_buf_req(req: Option<usize>) -> String {
    match req {
        Some(b) => format!("{b}"),
        None => "default".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Controls, Suites, and Diagnostics
// ---------------------------------------------------------------------------

fn run_structural_controls(exe: &Path, dir: &Path) -> Result<(), String> {
    println!("=== STRUCTURAL CONTROLS ===");
    // 1. Verify misalignment rejection on StreamDecoder::with_require_alignment(true).
    let batch = build_batch(SMALL_ROWS)?;
    let mut encoded = Vec::new();
    encode_batch_ipc(&batch, &mut encoded)?;
    let mut shifted = Vec::with_capacity(encoded.len() + 1);
    shifted.push(0xAAu8);
    shifted.extend_from_slice(&encoded);
    let misaligned_buf = Buffer::from_vec(shifted).slice(1);
    let misaligned_ptr = misaligned_buf.as_ptr() as usize;
    assert_ne!(misaligned_ptr % 8, 0, "expected shifted buffer to be misaligned");
    match decode_batch_in_place(misaligned_buf) {
        Ok(_) => {
            return Err("CONTROL FAILED: misaligned buffer unexpectedly decoded without error".to_string());
        }
        Err(e) => {
            println!("CONTROL_MISALIGNED_REJECTED ok=true ptr_mod8={} err={e}", misaligned_ptr % 8);
        }
    }

    // 2. Verify distinct non-zero checksums for sparse vs all.
    let c_sparse = expected_total_checksum(SMALL_ROWS, 4, ReadMode::Sparse)?;
    let c_all = expected_total_checksum(SMALL_ROWS, 4, ReadMode::All)?;
    assert_ne!(c_sparse, 0);
    assert_ne!(c_all, 0);
    assert_ne!(c_sparse, c_all);
    println!("CONTROL_CHECKSUMS_DISTINCT ok=true sparse={c_sparse:#018x} all={c_all:#018x}");

    // 3. End-to-end two-process zero-copy in-place & immediate-release checks for BOTH transports.
    for (idx, tr) in [Transport::Stream, Transport::Descriptor].iter().enumerate() {
        let out = run_one_trial(
            exe,
            dir,
            9000 + idx,
            *tr,
            SMALL_ROWS,
            16,
            ReadMode::All,
            Some(32 * 1024),
            ShmFillMode::Mmap,
            SyntheticSlowdown::NONE,
            true,
        )?;
        println!(
            "CONTROL_INPLACE_AND_RELEASE transport={} ok=true releases={} encoded_bytes={} checksum={}",
            tr.as_str(),
            out.releases,
            out.encoded_bytes,
            out.checksum
        );
    }
    Ok(())
}

fn run_controls(exe: &Path, runs: usize) -> Result<(), String> {
    let dir = TempDirGuard::new("k06c")?;
    run_structural_controls(exe, dir.path())?;

    let cells = [
        (SMALL_ROWS, ReadMode::Sparse),
        (SMALL_ROWS, ReadMode::All),
        (LARGE_ROWS, ReadMode::Sparse),
        (LARGE_ROWS, ReadMode::All),
    ];

    println!("=== NEGATIVE CONTROL (A/A: stream 4MiB vs stream 4MiB) ===");
    let mut trial_id = 1usize;
    let mut neg_ratios = Vec::new();
    let mut neg_arm1_wins = 0usize;
    let mut neg_total_pairs = 0usize;
    for run in 1..=runs {
        for (cidx, &(rows, mode)) in cells.iter().enumerate() {
            let nbatches = batches_for_1gib(rows);
            let arm1_first = (run + cidx) % 2 == 1;
            let (out1, out2) = if arm1_first {
                let a = run_one_trial(
                    exe, dir.path(), trial_id, Transport::Stream, rows, nbatches, mode,
                    Some(4 * 1024 * 1024), ShmFillMode::Mmap, SyntheticSlowdown::NONE, false,
                )?;
                trial_id += 1;
                let b = run_one_trial(
                    exe, dir.path(), trial_id, Transport::Stream, rows, nbatches, mode,
                    Some(4 * 1024 * 1024), ShmFillMode::Mmap, SyntheticSlowdown::NONE, false,
                )?;
                trial_id += 1;
                (a, b)
            } else {
                let b = run_one_trial(
                    exe, dir.path(), trial_id, Transport::Stream, rows, nbatches, mode,
                    Some(4 * 1024 * 1024), ShmFillMode::Mmap, SyntheticSlowdown::NONE, false,
                )?;
                trial_id += 1;
                let a = run_one_trial(
                    exe, dir.path(), trial_id, Transport::Stream, rows, nbatches, mode,
                    Some(4 * 1024 * 1024), ShmFillMode::Mmap, SyntheticSlowdown::NONE, false,
                )?;
                trial_id += 1;
                (a, b)
            };
            let ratio = out1.mb_s / out2.mb_s;
            neg_ratios.push(ratio);
            neg_total_pairs += 1;
            if out1.mb_s > out2.mb_s {
                neg_arm1_wins += 1;
            }
            println!(
                "NEG_CTRL run={} batch={} read={} order={} arm1_mb_s={:.3} arm2_mb_s={:.3} ratio={:.4}",
                run,
                batch_label(rows),
                mode.as_str(),
                if arm1_first { "arm1_first" } else { "arm2_first" },
                out1.mb_s,
                out2.mb_s,
                ratio
            );
        }
    }
    neg_ratios.sort_by(|a, b| a.total_cmp(b));
    println!(
        "NEG_CTRL_SUMMARY pairs={} arm1_wins={} ratio_min={:.4} ratio_median={:.4} ratio_max={:.4}",
        neg_total_pairs,
        neg_arm1_wins,
        neg_ratios[0],
        neg_ratios[neg_ratios.len() / 2],
        neg_ratios[neg_ratios.len() - 1],
    );

    println!("=== POSITIVE CONTROL (normal stream 4MiB vs throttled stream 4MiB) ===");
    let mut pos_normal_wins = 0usize;
    let mut pos_total_pairs = 0usize;
    let mut pos_ratios = Vec::new();
    for run in 1..=runs {
        for (cidx, &(rows, mode)) in cells.iter().enumerate() {
            let nbatches = batches_for_1gib(rows);
            let slowdown = if rows == SMALL_ROWS {
                SyntheticSlowdown {
                    sleep_us_per_batch: 50,
                    extra_copies_per_batch: 0,
                }
            } else {
                SyntheticSlowdown {
                    sleep_us_per_batch: 0,
                    extra_copies_per_batch: 8,
                }
            };
            let normal_first = (run + cidx) % 2 == 1;
            let (norm, slow) = if normal_first {
                let a = run_one_trial(
                    exe, dir.path(), trial_id, Transport::Stream, rows, nbatches, mode,
                    Some(4 * 1024 * 1024), ShmFillMode::Mmap, SyntheticSlowdown::NONE, false,
                )?;
                trial_id += 1;
                let b = run_one_trial(
                    exe, dir.path(), trial_id, Transport::Stream, rows, nbatches, mode,
                    Some(4 * 1024 * 1024), ShmFillMode::Mmap, slowdown, false,
                )?;
                trial_id += 1;
                (a, b)
            } else {
                let b = run_one_trial(
                    exe, dir.path(), trial_id, Transport::Stream, rows, nbatches, mode,
                    Some(4 * 1024 * 1024), ShmFillMode::Mmap, slowdown, false,
                )?;
                trial_id += 1;
                let a = run_one_trial(
                    exe, dir.path(), trial_id, Transport::Stream, rows, nbatches, mode,
                    Some(4 * 1024 * 1024), ShmFillMode::Mmap, SyntheticSlowdown::NONE, false,
                )?;
                trial_id += 1;
                (a, b)
            };
            let ratio = norm.mb_s / slow.mb_s;
            pos_ratios.push(ratio);
            pos_total_pairs += 1;
            if norm.mb_s > slow.mb_s {
                pos_normal_wins += 1;
            }
            println!(
                "POS_CTRL run={} batch={} read={} order={} normal_mb_s={:.3} throttled_mb_s={:.3} speedup={:.4} normal_s={:.4} throttled_s={:.4}",
                run,
                batch_label(rows),
                mode.as_str(),
                if normal_first { "normal_first" } else { "throttled_first" },
                norm.mb_s,
                slow.mb_s,
                ratio,
                norm.elapsed_s,
                slow.elapsed_s,
            );
        }
    }
    pos_ratios.sort_by(|a, b| a.total_cmp(b));
    println!(
        "POS_CTRL_SUMMARY pairs={} normal_wins={} speedup_min={:.4} speedup_median={:.4} speedup_max={:.4}",
        pos_total_pairs,
        pos_normal_wins,
        pos_ratios[0],
        pos_ratios[pos_ratios.len() / 2],
        pos_ratios[pos_ratios.len() - 1],
    );
    Ok(())
}

fn run_part(exe: &Path, part: &str, runs: usize, shm_fill: ShmFillMode) -> Result<(), String> {
    let (stream_req, desc_req) = match part {
        "A" => (Some(4 * 1024 * 1024), Some(32 * 1024)),
        "B" => (Some(32 * 1024), Some(32 * 1024)),
        "C" => (None, None),
        _ => return Err(format!("unknown part: {part}")),
    };

    let dir = TempDirGuard::new(&format!("k06_{part}"))?;
    let cells = [
        (SMALL_ROWS, ReadMode::Sparse),
        (SMALL_ROWS, ReadMode::All),
        (LARGE_ROWS, ReadMode::Sparse),
        (LARGE_ROWS, ReadMode::All),
    ];

    println!(
        "=== PART {part} (runs={runs} stream_req={} desc_req={} shm_fill={}) ===",
        format_buf_req(stream_req),
        format_buf_req(desc_req),
        shm_fill.as_str()
    );

    let mut trial_id = 1usize;
    let mut stream_wins = 0usize;
    let mut desc_wins = 0usize;
    let mut ties = 0usize;
    let mut stream_ge_1000 = 0usize;
    let mut desc_ge_1000 = 0usize;

    let mut cell_stream_mb: [Vec<f64>; 4] = Default::default();
    let mut cell_desc_mb: [Vec<f64>; 4] = Default::default();
    let mut cell_stream_wins = [0usize; 4];
    let mut cell_desc_wins = [0usize; 4];

    for run in 1..=runs {
        for (cidx, &(rows, mode)) in cells.iter().enumerate() {
            let nbatches = batches_for_1gib(rows);
            // Alternate order both across runs and across cells.
            let stream_first = (run + cidx) % 2 == 1;
            let verify_first = run == 1 && cidx == 0;

            let (s_out, d_out) = if stream_first {
                let s = run_one_trial(
                    exe, dir.path(), trial_id, Transport::Stream, rows, nbatches, mode,
                    stream_req, shm_fill, SyntheticSlowdown::NONE, verify_first,
                )?;
                trial_id += 1;
                let d = run_one_trial(
                    exe, dir.path(), trial_id, Transport::Descriptor, rows, nbatches, mode,
                    desc_req, shm_fill, SyntheticSlowdown::NONE, verify_first,
                )?;
                trial_id += 1;
                (s, d)
            } else {
                let d = run_one_trial(
                    exe, dir.path(), trial_id, Transport::Descriptor, rows, nbatches, mode,
                    desc_req, shm_fill, SyntheticSlowdown::NONE, verify_first,
                )?;
                trial_id += 1;
                let s = run_one_trial(
                    exe, dir.path(), trial_id, Transport::Stream, rows, nbatches, mode,
                    stream_req, shm_fill, SyntheticSlowdown::NONE, verify_first,
                )?;
                trial_id += 1;
                (s, d)
            };

            let order_str = if stream_first {
                "stream_then_desc"
            } else {
                "desc_then_stream"
            };
            let winner = if s_out.mb_s > d_out.mb_s {
                stream_wins += 1;
                cell_stream_wins[cidx] += 1;
                "stream"
            } else if d_out.mb_s > s_out.mb_s {
                desc_wins += 1;
                cell_desc_wins[cidx] += 1;
                "descriptor"
            } else {
                ties += 1;
                "tie"
            };

            if s_out.mb_s >= 1000.0 {
                stream_ge_1000 += 1;
            }
            if d_out.mb_s >= 1000.0 {
                desc_ge_1000 += 1;
            }

            cell_stream_mb[cidx].push(s_out.mb_s);
            cell_desc_mb[cidx].push(d_out.mb_s);

            println!(
                "CELL part={part} run={run} batch={} read={} transport=stream order={order_str} mb_s={:.3} elapsed_s={:.6} req_buf={} prod_snd={} prod_rcv={} cons_snd={} cons_rcv={} errs={},{},{},{} encoded_bytes={} releases={} checksum={}",
                batch_label(rows),
                mode.as_str(),
                s_out.mb_s,
                s_out.elapsed_s,
                format_buf_req(stream_req),
                s_out.prod_snd,
                s_out.prod_rcv,
                s_out.cons_snd,
                s_out.cons_rcv,
                s_out.prod_snd_err,
                s_out.prod_rcv_err,
                s_out.cons_snd_err,
                s_out.cons_rcv_err,
                s_out.encoded_bytes,
                s_out.releases,
                s_out.checksum,
            );
            println!(
                "CELL part={part} run={run} batch={} read={} transport=descriptor order={order_str} mb_s={:.3} elapsed_s={:.6} req_buf={} prod_snd={} prod_rcv={} cons_snd={} cons_rcv={} errs={},{},{},{} encoded_bytes={} releases={} checksum={}",
                batch_label(rows),
                mode.as_str(),
                d_out.mb_s,
                d_out.elapsed_s,
                format_buf_req(desc_req),
                d_out.prod_snd,
                d_out.prod_rcv,
                d_out.cons_snd,
                d_out.cons_rcv,
                d_out.prod_snd_err,
                d_out.prod_rcv_err,
                d_out.cons_snd_err,
                d_out.cons_rcv_err,
                d_out.encoded_bytes,
                d_out.releases,
                d_out.checksum,
            );
            println!(
                "PAIR part={part} run={run} batch={} read={} order={order_str} stream_mb_s={:.3} desc_mb_s={:.3} ratio_stream_over_desc={:.4} winner={winner}",
                batch_label(rows),
                mode.as_str(),
                s_out.mb_s,
                d_out.mb_s,
                s_out.mb_s / d_out.mb_s,
            );
        }
    }

    for (cidx, &(rows, mode)) in cells.iter().enumerate() {
        let (s_min, s_med, s_max) = min_med_max(&cell_stream_mb[cidx]);
        let (d_min, d_med, d_max) = min_med_max(&cell_desc_mb[cidx]);
        let s_ge = cell_stream_mb[cidx].iter().filter(|&&v| v >= 1000.0).count();
        let d_ge = cell_desc_mb[cidx].iter().filter(|&&v| v >= 1000.0).count();
        println!(
            "CELL_SUMMARY part={part} batch={} read={} stream_med={:.3} stream_min={:.3} stream_max={:.3} stream_ge1000={s_ge}/{runs} desc_med={:.3} desc_min={:.3} desc_max={:.3} desc_ge1000={d_ge}/{runs} stream_wins={} desc_wins={}",
            batch_label(rows),
            mode.as_str(),
            s_med,
            s_min,
            s_max,
            d_med,
            d_min,
            d_max,
            cell_stream_wins[cidx],
            cell_desc_wins[cidx],
        );
    }

    let total_pairs = runs * cells.len();
    println!(
        "PART_SUMMARY part={part} pairs={total_pairs} stream_wins={stream_wins} desc_wins={desc_wins} ties={ties} stream_cells_ge1000={stream_ge_1000}/{total_pairs} desc_cells_ge1000={desc_ge_1000}/{total_pairs} total_cells_ge1000={}/{}",
        stream_ge_1000 + desc_ge_1000,
        total_pairs * 2
    );
    Ok(())
}

fn run_diag_ceiling() -> Result<(), String> {
    println!("=== DIAGNOSTIC: SINGLE-PROCESS ENCODE & READ CEILING ===");
    for &rows in &[SMALL_ROWS, LARGE_ROWS] {
        let nbatches = batches_for_1gib(rows);
        let batch = build_batch(rows)?;
        let mut encode_buf = Vec::with_capacity(rows * BYTES_PER_ROW + 2048);

        // Warm-up
        encode_batch_ipc(&batch, &mut encode_buf)?;

        let t0 = Instant::now();
        let mut total_bytes = 0usize;
        for _ in 0..nbatches {
            encode_batch_ipc(&batch, &mut encode_buf)?;
            total_bytes += encode_buf.len();
            black_box(encode_buf.as_ptr());
        }
        let enc_s = t0.elapsed().as_secs_f64();
        let enc_mb_s = (TOTAL_COLUMN_BYTES as f64 / enc_s) / 1_000_000.0;

        // Decode + read in place from a single aligned buffer (no socket/shm IPC)
        for &mode in &[ReadMode::Sparse, ReadMode::All] {
            let mut sum = 0u64;
            let t1 = Instant::now();
            for _ in 0..nbatches {
                let owner = AlignedAllocation::new_uninit(encode_buf.len(), None)?;
                unsafe {
                    ptr::copy_nonoverlapping(encode_buf.as_ptr(), owner.as_mut_ptr(), encode_buf.len());
                }
                let ptr = owner.ptr;
                let buf = unsafe {
                    Buffer::from_custom_allocation(ptr, encode_buf.len(), Arc::new(owner))
                };
                let dec = decode_batch_in_place(buf)?;
                sum = sum.wrapping_add(read_batch_checksum(&dec, mode));
                drop(dec);
            }
            let dec_s = t1.elapsed().as_secs_f64();
            let dec_mb_s = (TOTAL_COLUMN_BYTES as f64 / dec_s) / 1_000_000.0;
            println!(
                "DIAG_CEILING batch={} read={} encode_only_mb_s={:.3} encode_s={:.6} alloc_copy_decode_read_mb_s={:.3} dec_s={:.6} encoded_wire_bytes={} total_wire={} checksum={:#018x}",
                batch_label(rows),
                mode.as_str(),
                enc_mb_s,
                enc_s,
                dec_mb_s,
                dec_s,
                encode_buf.len(),
                total_bytes,
                black_box(sum),
            );
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn run_diag_memfd_write(exe: &Path, runs: usize) -> Result<(), String> {
    println!("=== DIAGNOSTIC (LINUX): MEMFD PRODUCER MMAP vs WRITE (32KiB socket) ===");
    let dir = TempDirGuard::new("k06mw")?;
    let cells = [
        (SMALL_ROWS, ReadMode::Sparse),
        (SMALL_ROWS, ReadMode::All),
        (LARGE_ROWS, ReadMode::Sparse),
        (LARGE_ROWS, ReadMode::All),
    ];
    let mut trial_id = 1usize;
    for run in 1..=runs {
        for (cidx, &(rows, mode)) in cells.iter().enumerate() {
            let nbatches = batches_for_1gib(rows);
            let mmap_first = (run + cidx) % 2 == 1;
            let (m_out, w_out) = if mmap_first {
                let m = run_one_trial(
                    exe, dir.path(), trial_id, Transport::Descriptor, rows, nbatches, mode,
                    Some(32 * 1024), ShmFillMode::Mmap, SyntheticSlowdown::NONE, false,
                )?;
                trial_id += 1;
                let w = run_one_trial(
                    exe, dir.path(), trial_id, Transport::Descriptor, rows, nbatches, mode,
                    Some(32 * 1024), ShmFillMode::Write, SyntheticSlowdown::NONE, false,
                )?;
                trial_id += 1;
                (m, w)
            } else {
                let w = run_one_trial(
                    exe, dir.path(), trial_id, Transport::Descriptor, rows, nbatches, mode,
                    Some(32 * 1024), ShmFillMode::Write, SyntheticSlowdown::NONE, false,
                )?;
                trial_id += 1;
                let m = run_one_trial(
                    exe, dir.path(), trial_id, Transport::Descriptor, rows, nbatches, mode,
                    Some(32 * 1024), ShmFillMode::Mmap, SyntheticSlowdown::NONE, false,
                )?;
                trial_id += 1;
                (m, w)
            };
            println!(
                "DIAG_MEMFD_FILL run={run} batch={} read={} order={} mmap_mb_s={:.3} write_mb_s={:.3} ratio_write_over_mmap={:.4}",
                batch_label(rows),
                mode.as_str(),
                if mmap_first { "mmap_first" } else { "write_first" },
                m_out.mb_s,
                w_out.mb_s,
                w_out.mb_s / m_out.mb_s,
            );
        }
    }
    Ok(())
}

fn min_med_max(vals: &[f64]) -> (f64, f64, f64) {
    let mut v = vals.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    let med = if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    };
    (v[0], med, v[n - 1])
}

fn parse_flag_val<'a>(args: &'a [String], name: &str) -> Result<&'a str, String> {
    let mut i = 0;
    while i + 1 < args.len() {
        if args[i] == name {
            return Ok(args[i + 1].as_str());
        }
        i += 1;
    }
    Err(format!("missing flag {name}"))
}

fn main() {
    if let Err(e) = real_main() {
        eprintln!("ERROR: {e}");
        std::process::exit(1);
    }
}

fn real_main() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        return Err(
            "usage: k06 <controls|suite|diag-ceiling|diag-memfd-write|--role consumer|producer> ..."
                .to_string(),
        );
    }

    if args[1] == "--role" {
        let role = parse_flag_val(&args, "--role")?;
        let sock = PathBuf::from(parse_flag_val(&args, "--sock")?);
        let transport = Transport::parse(parse_flag_val(&args, "--transport")?)?;
        let num_rows: usize = parse_flag_val(&args, "--rows")?.parse().map_err(|e| format!("{e}"))?;
        let num_batches: usize = parse_flag_val(&args, "--batches")?.parse().map_err(|e| format!("{e}"))?;
        let read_mode = ReadMode::parse(parse_flag_val(&args, "--read-mode")?)?;
        let buf_str = parse_flag_val(&args, "--buf")?;
        let buf_bytes = if buf_str == "default" {
            None
        } else {
            Some(buf_str.parse::<usize>().map_err(|e| format!("{e}"))?)
        };
        let shm_fill = ShmFillMode::parse(parse_flag_val(&args, "--shm-fill")?)?;
        let sleep_us: u64 = parse_flag_val(&args, "--sleep-us")?.parse().map_err(|e| format!("{e}"))?;
        let extra_copies: usize = parse_flag_val(&args, "--extra-copies")?.parse().map_err(|e| format!("{e}"))?;
        let verify_in_place_first = parse_flag_val(&args, "--verify-in-place")? == "1";

        let cfg = RoleConfig {
            sock_path: sock,
            transport,
            num_rows,
            num_batches,
            read_mode,
            buf_bytes,
            shm_fill,
            slowdown: SyntheticSlowdown {
                sleep_us_per_batch: sleep_us,
                extra_copies_per_batch: extra_copies,
            },
            verify_in_place_first,
        };
        return match role {
            "producer" => run_producer(&cfg),
            "consumer" => run_consumer(&cfg),
            _ => Err(format!("unknown role: {role}")),
        };
    }

    let exe = env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    match args[1].as_str() {
        "controls" => {
            let runs: usize = parse_flag_val(&args, "--runs")
                .unwrap_or("3")
                .parse()
                .map_err(|e| format!("{e}"))?;
            run_controls(&exe, runs)
        }
        "suite" => {
            let part = parse_flag_val(&args, "--part")?;
            let runs: usize = parse_flag_val(&args, "--runs")
                .unwrap_or("6")
                .parse()
                .map_err(|e| format!("{e}"))?;
            let shm_fill = ShmFillMode::parse(parse_flag_val(&args, "--shm-fill").unwrap_or("mmap"))?;
            if part == "all" {
                run_part(&exe, "A", runs, shm_fill)?;
                run_part(&exe, "B", runs, shm_fill)?;
                run_part(&exe, "C", runs, shm_fill)?;
                Ok(())
            } else {
                run_part(&exe, part, runs, shm_fill)
            }
        }
        "diag-ceiling" => run_diag_ceiling(),
        "diag-memfd-write" => {
            #[cfg(target_os = "linux")]
            {
                let runs: usize = parse_flag_val(&args, "--runs")
                    .unwrap_or("3")
                    .parse()
                    .map_err(|e| format!("{e}"))?;
                run_diag_memfd_write(&exe, runs)
            }
            #[cfg(not(target_os = "linux"))]
            {
                Err("diag-memfd-write is Linux-only".to_string())
            }
        }
        other => Err(format!("unknown subcommand: {other}")),
    }
}
