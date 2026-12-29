use std::alloc::{self, Layout};
use std::env;
use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use arrow_array::{Array, Float64Array, Int64Array, RecordBatch};
use arrow_buffer::Buffer;
use arrow_ipc::MetadataVersion;
use arrow_ipc::reader::{StreamDecoder, StreamReader};
use arrow_ipc::writer::{IpcWriteOptions, StreamWriter};
use arrow_schema::{DataType, Field, Schema};

const TOTAL_COLUMN_BYTES: u64 = 1024 * 1024 * 1024; // 1 GiB
const BYTES_PER_ROW: usize = 16; // Int64 (8) + Float64 (8)
const STRIDE_ROWS: usize = 256; // 256 * 16 = 4,096 bytes of column data

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    fn from_str(s: &str) -> Self {
        match s {
            "stream" => Transport::Stream,
            "descriptor" => Transport::Descriptor,
            other => panic!("unknown transport: {other}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadMode {
    Stride,
    Full,
}

impl ReadMode {
    fn as_str(self) -> &'static str {
        match self {
            ReadMode::Stride => "stride_4kib",
            ReadMode::Full => "full",
        }
    }
    fn from_str(s: &str) -> Self {
        match s {
            "stride_4kib" => ReadMode::Stride,
            "full" => ReadMode::Full,
            other => panic!("unknown read mode: {other}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShmWriteMode {
    Default,
    Mmap,
}

impl ShmWriteMode {
    fn as_str(self) -> &'static str {
        match self {
            ShmWriteMode::Default => "default",
            ShmWriteMode::Mmap => "mmap",
        }
    }
    fn from_str(s: &str) -> Self {
        match s {
            "default" => ShmWriteMode::Default,
            "mmap" => ShmWriteMode::Mmap,
            other => panic!("unknown shm write mode: {other}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StreamBufInit {
    Uninit,
    Zeroed,
}

impl StreamBufInit {
    fn as_str(self) -> &'static str {
        match self {
            StreamBufInit::Uninit => "uninit",
            StreamBufInit::Zeroed => "zeroed",
        }
    }
    fn from_str(s: &str) -> Self {
        match s {
            "uninit" => StreamBufInit::Uninit,
            "zeroed" => StreamBufInit::Zeroed,
            other => panic!("unknown stream buf init: {other}"),
        }
    }
}

struct TempDirGuard(PathBuf);
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct AlignedAlloc {
    ptr: NonNull<u8>,
    layout: Layout,
}
unsafe impl Send for AlignedAlloc {}
unsafe impl Sync for AlignedAlloc {}
impl std::panic::RefUnwindSafe for AlignedAlloc {}
impl Drop for AlignedAlloc {
    fn drop(&mut self) {
        unsafe { alloc::dealloc(self.ptr.as_ptr(), self.layout) };
    }
}

struct MmapAlloc {
    ptr: NonNull<u8>,
    len: usize,
    drop_counter: Option<Arc<AtomicUsize>>,
}
unsafe impl Send for MmapAlloc {}
unsafe impl Sync for MmapAlloc {}
impl std::panic::RefUnwindSafe for MmapAlloc {}
impl Drop for MmapAlloc {
    fn drop(&mut self) {
        unsafe {
            libc::munmap(self.ptr.as_ptr().cast(), self.len);
        }
        if let Some(c) = &self.drop_counter {
            c.fetch_add(1, Ordering::Relaxed);
        }
    }
}

fn build_batch(rows: usize) -> RecordBatch {
    let schema = Arc::new(Schema::new(vec![
        Field::new("i", DataType::Int64, false),
        Field::new("f", DataType::Float64, false),
    ]));
    let ints: Vec<i64> = (0..rows)
        .map(|r| (r as i64).wrapping_mul(17).wrapping_sub(3))
        .collect();
    let floats: Vec<f64> = (0..rows).map(|r| (r as f64) * 1.25 + 0.5).collect();
    RecordBatch::try_new(
        schema,
        vec![
            Arc::new(Int64Array::from(ints)),
            Arc::new(Float64Array::from(floats)),
        ],
    )
    .expect("build batch")
}

fn encode_batch_ipc(batch: &RecordBatch, out: &mut Vec<u8>) {
    out.clear();
    let opts = IpcWriteOptions::try_new(64, false, MetadataVersion::V5).expect("ipc opts");
    let mut writer =
        StreamWriter::try_new_with_options(out, batch.schema_ref(), opts).expect("stream writer");
    writer.write(batch).expect("write batch");
    writer.finish().expect("finish stream");
}

fn decode_batch_inplace(mut buf: Buffer) -> RecordBatch {
    let mut decoder = StreamDecoder::new().with_require_alignment(true);
    let batch = decoder
        .decode(&mut buf)
        .expect("decode batch")
        .expect("expected a RecordBatch");
    // Consume EOS and verify clean completion
    let next = decoder.decode(&mut buf).expect("decode eos");
    assert!(next.is_none(), "unexpected extra batch in frame");
    decoder.finish().expect("finish decoder");
    batch
}

fn checksum_batch(batch: &RecordBatch, mode: ReadMode) -> u64 {
    let ints = batch
        .column(0)
        .as_any()
        .downcast_ref::<Int64Array>()
        .expect("i64 col")
        .values();
    let floats = batch
        .column(1)
        .as_any()
        .downcast_ref::<Float64Array>()
        .expect("f64 col")
        .values();
    let len = ints.len();
    debug_assert_eq!(len, floats.len());
    let mut acc: u64 = 0;
    match mode {
        ReadMode::Stride => {
            let mut i = 0;
            while i < len {
                acc = acc
                    .wrapping_add(ints[i] as u64)
                    .wrapping_add(floats[i].to_bits());
                i += STRIDE_ROWS;
            }
        }
        ReadMode::Full => {
            for i in 0..len {
                acc = acc
                    .wrapping_add(ints[i] as u64)
                    .wrapping_add(floats[i].to_bits());
            }
        }
    }
    std::hint::black_box(acc)
}

fn configure_sockbuf(
    fd: RawFd,
    requested: Option<usize>,
) -> (Option<String>, Option<String>, usize, usize) {
    let mut snd_err = None;
    let mut rcv_err = None;
    if let Some(req) = requested {
        let val: libc::c_int = req as libc::c_int;
        let rc_s = unsafe {
            libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_SNDBUF,
                (&val as *const libc::c_int).cast(),
                std::mem::size_of::<libc::c_int>() as libc::socklen_t,
            )
        };
        if rc_s != 0 {
            snd_err = Some(io::Error::last_os_error().to_string());
        }
        let rc_r = unsafe {
            libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_RCVBUF,
                (&val as *const libc::c_int).cast(),
                std::mem::size_of::<libc::c_int>() as libc::socklen_t,
            )
        };
        if rc_r != 0 {
            rcv_err = Some(io::Error::last_os_error().to_string());
        }
    }
    let snd = get_sockbuf(fd, libc::SO_SNDBUF);
    let rcv = get_sockbuf(fd, libc::SO_RCVBUF);
    (snd_err, rcv_err, snd, rcv)
}

fn get_sockbuf(fd: RawFd, opt: libc::c_int) -> usize {
    let mut val: libc::c_int = 0;
    let mut len: libc::socklen_t = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
    let rc = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            opt,
            (&mut val as *mut libc::c_int).cast(),
            &mut len,
        )
    };
    assert_eq!(
        rc,
        0,
        "getsockopt failed: {}",
        io::Error::last_os_error()
    );
    val as usize
}

fn write_all_raw(fd: RawFd, mut data: &[u8]) -> io::Result<()> {
    while !data.is_empty() {
        let n = unsafe { libc::write(fd, data.as_ptr().cast(), data.len()) };
        if n < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(err);
        }
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "write returned 0",
            ));
        }
        data = &data[n as usize..];
    }
    Ok(())
}

fn read_exact_raw(fd: RawFd, mut dst: *mut u8, mut remaining: usize) -> io::Result<()> {
    while remaining > 0 {
        let n = unsafe { libc::read(fd, dst.cast(), remaining) };
        if n < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(err);
        }
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "unexpected eof on socket",
            ));
        }
        unsafe {
            dst = dst.add(n as usize);
        }
        remaining -= n as usize;
    }
    Ok(())
}

#[repr(C)]
union CmsgSpace {
    _align: libc::cmsghdr,
    buf: [u8; 128],
}

fn send_header_and_fd(sock: RawFd, header: &[u8; 8], fd: RawFd) -> io::Result<()> {
    let mut cbuf = CmsgSpace { buf: [0u8; 128] };
    let mut iov = libc::iovec {
        iov_base: header.as_ptr() as *mut libc::c_void,
        iov_len: header.len(),
    };
    let space = unsafe { libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as _) };
    assert!((space as usize) <= 128);
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1 as _;
    msg.msg_control = unsafe { cbuf.buf.as_mut_ptr().cast() };
    msg.msg_controllen = space as _;

    unsafe {
        let cmsg = libc::CMSG_FIRSTHDR(&msg);
        assert!(!cmsg.is_null());
        (*cmsg).cmsg_level = libc::SOL_SOCKET;
        (*cmsg).cmsg_type = libc::SCM_RIGHTS;
        (*cmsg).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<RawFd>() as _) as _;
        std::ptr::copy_nonoverlapping(
            (&fd as *const RawFd).cast::<u8>(),
            libc::CMSG_DATA(cmsg),
            std::mem::size_of::<RawFd>(),
        );
    }

    let sent = loop {
        let n = unsafe { libc::sendmsg(sock, &msg, 0) };
        if n < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(err);
        }
        break n as usize;
    };
    if sent == 0 {
        return Err(io::Error::new(
            io::ErrorKind::WriteZero,
            "sendmsg returned 0",
        ));
    }
    if sent < header.len() {
        write_all_raw(sock, &header[sent..])?;
    }
    Ok(())
}

fn recv_header_and_fd(sock: RawFd) -> io::Result<([u8; 8], RawFd)> {
    let mut header = [0u8; 8];
    let mut got = 0usize;
    let mut received_fd: Option<RawFd> = None;

    while got < header.len() {
        let mut cbuf = CmsgSpace { buf: [0u8; 128] };
        let mut iov = libc::iovec {
            iov_base: header[got..].as_mut_ptr().cast(),
            iov_len: header.len() - got,
        };
        let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1 as _;
        msg.msg_control = unsafe { cbuf.buf.as_mut_ptr().cast() };
        msg.msg_controllen = 128 as _;

        let n = loop {
            let r = unsafe { libc::recvmsg(sock, &mut msg, 0) };
            if r < 0 {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(err);
            }
            break r as usize;
        };
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "eof during recvmsg",
            ));
        }
        if (msg.msg_flags & libc::MSG_CTRUNC) != 0 {
            return Err(io::Error::other("recvmsg MSG_CTRUNC set"));
        }

        unsafe {
            let mut cmsg = libc::CMSG_FIRSTHDR(&msg);
            while !cmsg.is_null() {
                if (*cmsg).cmsg_level == libc::SOL_SOCKET && (*cmsg).cmsg_type == libc::SCM_RIGHTS {
                    let hdr_len = libc::CMSG_LEN(0) as usize;
                    let total_len = (*cmsg).cmsg_len as usize;
                    assert!(total_len >= hdr_len);
                    let data_len = total_len - hdr_len;
                    let n_fds = data_len / std::mem::size_of::<RawFd>();
                    let data_ptr = libc::CMSG_DATA(cmsg);
                    for i in 0..n_fds {
                        let fd_ptr = data_ptr.add(i * std::mem::size_of::<RawFd>()) as *const RawFd;
                        let fd = std::ptr::read_unaligned(fd_ptr);
                        assert!(
                            received_fd.is_none(),
                            "received more than one fd for one header"
                        );
                        received_fd = Some(fd);
                    }
                }
                cmsg = libc::CMSG_NXTHDR(&msg, cmsg);
            }
        }
        got += n;
    }

    let fd = received_fd.ok_or_else(|| io::Error::other("header received without SCM_RIGHTS fd"))?;
    Ok((header, fd))
}

#[cfg(target_os = "linux")]
fn create_shm_with_bytes(data: &[u8], _seq: u64, write_mode: ShmWriteMode) -> io::Result<RawFd> {
    let fd = unsafe { libc::memfd_create(c"k06".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    if unsafe { libc::ftruncate(fd, data.len() as libc::off_t) } != 0 {
        let err = io::Error::last_os_error();
        unsafe { libc::close(fd) };
        return Err(err);
    }
    match write_mode {
        ShmWriteMode::Default => {
            if let Err(err) = write_all_raw(fd, data) {
                unsafe { libc::close(fd) };
                return Err(err);
            }
        }
        ShmWriteMode::Mmap => {
            let ptr = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    data.len(),
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_SHARED,
                    fd,
                    0,
                )
            };
            if ptr == libc::MAP_FAILED {
                let err = io::Error::last_os_error();
                unsafe { libc::close(fd) };
                return Err(err);
            }
            unsafe {
                std::ptr::copy_nonoverlapping(data.as_ptr(), ptr.cast::<u8>(), data.len());
                libc::munmap(ptr, data.len());
            }
        }
    }
    Ok(fd)
}

#[cfg(target_os = "macos")]
fn create_shm_with_bytes(data: &[u8], seq: u64, _write_mode: ShmWriteMode) -> io::Result<RawFd> {
    let name = format!("/k06_{:x}_{:x}\0", std::process::id(), seq);
    debug_assert!(name.len() <= 31, "macOS shm name too long: {name}");
    let fd = unsafe {
        libc::shm_open(
            name.as_ptr().cast::<libc::c_char>(),
            libc::O_CREAT | libc::O_EXCL | libc::O_RDWR,
            0o600 as libc::c_uint,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // Unlink immediately so the name never lingers even on failure.
    unsafe {
        libc::shm_unlink(name.as_ptr().cast::<libc::c_char>());
    }
    if unsafe { libc::ftruncate(fd, data.len() as libc::off_t) } != 0 {
        let err = io::Error::last_os_error();
        unsafe { libc::close(fd) };
        return Err(err);
    }
    let ptr = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            data.len(),
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            fd,
            0,
        )
    };
    if ptr == libc::MAP_FAILED {
        let err = io::Error::last_os_error();
        unsafe { libc::close(fd) };
        return Err(err);
    }
    unsafe {
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr.cast::<u8>(), data.len());
        libc::munmap(ptr, data.len());
    }
    Ok(fd)
}

fn recv_stream_buffer(fd: RawFd, init_mode: StreamBufInit) -> io::Result<(Buffer, usize, usize)> {
    let mut len_bytes = [0u8; 8];
    read_exact_raw(fd, len_bytes.as_mut_ptr(), 8)?;
    let frame_len = u64::from_le_bytes(len_bytes) as usize;
    assert!(frame_len > 0);
    let layout = Layout::from_size_align(frame_len, 64).expect("layout");
    let raw_ptr = unsafe {
        match init_mode {
            StreamBufInit::Uninit => alloc::alloc(layout),
            StreamBufInit::Zeroed => alloc::alloc_zeroed(layout),
        }
    };
    let ptr = NonNull::new(raw_ptr).expect("alloc failed");
    assert_eq!((ptr.as_ptr() as usize) % 64, 0, "buffer not 64-byte aligned");
    if let Err(e) = read_exact_raw(fd, ptr.as_ptr(), frame_len) {
        unsafe { alloc::dealloc(ptr.as_ptr(), layout) };
        return Err(e);
    }
    let start = ptr.as_ptr() as usize;
    let owner = Arc::new(AlignedAlloc { ptr, layout });
    let buf = unsafe { Buffer::from_custom_allocation(ptr, frame_len, owner) };
    Ok((buf, start, start + frame_len))
}

fn recv_descriptor_buffer(
    sock: RawFd,
    drop_counter: Option<Arc<AtomicUsize>>,
) -> io::Result<(Buffer, usize, usize)> {
    let (hdr, shm_fd) = recv_header_and_fd(sock)?;
    let frame_len = u64::from_le_bytes(hdr) as usize;
    assert!(frame_len > 0);
    let raw_ptr = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            frame_len,
            libc::PROT_READ,
            libc::MAP_SHARED,
            shm_fd,
            0,
        )
    };
    // Close fd immediately after mmap; mapping remains valid.
    unsafe { libc::close(shm_fd) };
    if raw_ptr == libc::MAP_FAILED {
        return Err(io::Error::last_os_error());
    }
    let ptr = NonNull::new(raw_ptr.cast::<u8>()).expect("mmap returned null");
    assert_eq!((ptr.as_ptr() as usize) % 64, 0, "mmap not 64-byte aligned");
    let start = ptr.as_ptr() as usize;
    let owner = Arc::new(MmapAlloc {
        ptr,
        len: frame_len,
        drop_counter,
    });
    let buf = unsafe { Buffer::from_custom_allocation(ptr, frame_len, owner) };
    Ok((buf, start, start + frame_len))
}

fn send_one_batch(
    sock: RawFd,
    transport: Transport,
    batch: &RecordBatch,
    encode_buf: &mut Vec<u8>,
    seq: u64,
    shm_write_mode: ShmWriteMode,
) -> io::Result<()> {
    encode_batch_ipc(batch, encode_buf);
    let len_bytes = (encode_buf.len() as u64).to_le_bytes();
    match transport {
        Transport::Stream => {
            write_all_raw(sock, &len_bytes)?;
            write_all_raw(sock, encode_buf)?;
        }
        Transport::Descriptor => {
            let shm_fd = create_shm_with_bytes(encode_buf, seq, shm_write_mode)?;
            let res = send_header_and_fd(sock, &len_bytes, shm_fd);
            unsafe { libc::close(shm_fd) };
            res?;
        }
    }
    Ok(())
}

fn check_batch_buffers_within(batch: &RecordBatch, start: usize, end: usize) -> (usize, usize) {
    let mut inside = 0usize;
    let mut total = 0usize;
    for col in batch.columns() {
        let data = col.to_data();
        for b in data.buffers() {
            total += 1;
            let p = b.as_ptr() as usize;
            let pe = p + b.len();
            if p >= start && pe <= end {
                inside += 1;
            }
        }
    }
    (inside, total)
}

fn run_producer(
    sock_path: &Path,
    transport: Transport,
    rows: usize,
    batches: usize,
    req_buf: Option<usize>,
    sleep_us_per_batch: u64,
    shm_write_mode: ShmWriteMode,
) {
    let batch = build_batch(rows);
    let mut encode_buf = Vec::with_capacity(rows * BYTES_PER_ROW + 4096);

    // Connect with brief retry while consumer binds.
    let stream = loop {
        match UnixStream::connect(sock_path) {
            Ok(s) => break s,
            Err(_) => std::thread::sleep(Duration::from_millis(2)),
        }
    };
    let fd = stream.as_raw_fd();
    let (snd_err, rcv_err, snd_granted, rcv_granted) = configure_sockbuf(fd, req_buf);

    // Send 1 uncounted warm-up batch.
    send_one_batch(fd, transport, &batch, &mut encode_buf, 0, shm_write_mode)
        .expect("producer warmup send");

    // Wait for consumer 1-byte GO signal.
    let mut go = [0u8; 1];
    read_exact_raw(fd, go.as_mut_ptr(), 1).expect("producer wait GO");
    assert_eq!(go[0], b'G');

    for seq in 1..=(batches as u64) {
        if sleep_us_per_batch > 0 {
            std::thread::sleep(Duration::from_micros(sleep_us_per_batch));
        }
        send_one_batch(fd, transport, &batch, &mut encode_buf, seq, shm_write_mode)
            .expect("producer send batch");
    }

    // Wait for consumer DONE byte before exiting so socket stays clean.
    let mut done = [0u8; 1];
    let _ = read_exact_raw(fd, done.as_mut_ptr(), 1);

    println!(
        "PRODUCER_SOCKBUF snd_granted={} rcv_granted={} snd_err={} rcv_err={}",
        snd_granted,
        rcv_granted,
        snd_err.as_deref().unwrap_or("none"),
        rcv_err.as_deref().unwrap_or("none")
    );
}

#[allow(clippy::too_many_arguments)]
fn run_consumer(
    sock_path: &Path,
    transport: Transport,
    rows: usize,
    batches: usize,
    read_mode: ReadMode,
    req_buf: Option<usize>,
    verify_inplace: bool,
    stream_buf_init: StreamBufInit,
) {
    if sock_path.exists() {
        let _ = std::fs::remove_file(sock_path);
    }
    let listener = UnixListener::bind(sock_path).expect("bind unix listener");
    // Signal coordinator that socket is bound.
    println!("READY");

    let (stream, _) = listener.accept().expect("accept");
    let fd = stream.as_raw_fd();
    let (snd_err, rcv_err, snd_granted, rcv_granted) = configure_sockbuf(fd, req_buf);

    let expected_single = checksum_batch(&build_batch(rows), read_mode);
    let drop_counter = if verify_inplace && transport == Transport::Descriptor {
        Some(Arc::new(AtomicUsize::new(0)))
    } else {
        None
    };

    // Warm-up batch (uncounted)
    {
        let (buf, start, end) = match transport {
            Transport::Stream => recv_stream_buffer(fd, stream_buf_init).expect("warmup recv"),
            Transport::Descriptor => {
                recv_descriptor_buffer(fd, drop_counter.clone()).expect("warmup recv")
            }
        };
        let batch = decode_batch_inplace(buf);
        if verify_inplace {
            let (inside, total) = check_batch_buffers_within(&batch, start, end);
            assert_eq!(
                inside, total,
                "warmup batch not decoded in place: {inside}/{total}"
            );
        }
        let cs = checksum_batch(&batch, read_mode);
        assert_eq!(cs, expected_single, "warmup checksum mismatch");
        drop(batch);
    }

    let mut total_cs: u64 = 0;
    let mut inplace_inside_total = 0usize;
    let mut inplace_bufs_total = 0usize;

    let t0 = Instant::now();
    // Send GO signal to producer.
    write_all_raw(fd, b"G").expect("send GO");

    for _ in 0..batches {
        let (buf, start, end) = match transport {
            Transport::Stream => recv_stream_buffer(fd, stream_buf_init).expect("recv"),
            Transport::Descriptor => {
                recv_descriptor_buffer(fd, drop_counter.clone()).expect("recv")
            }
        };
        let batch = decode_batch_inplace(buf);
        if verify_inplace {
            let (inside, total) = check_batch_buffers_within(&batch, start, end);
            inplace_inside_total += inside;
            inplace_bufs_total += total;
        }
        total_cs = total_cs.wrapping_add(checksum_batch(&batch, read_mode));
        drop(batch);
    }
    let elapsed = t0.elapsed();

    // Signal DONE to producer.
    let _ = write_all_raw(fd, b"D");

    let expected_total = expected_single.wrapping_mul(batches as u64);
    assert_eq!(total_cs, expected_total, "total checksum mismatch");

    let unmapped = drop_counter
        .as_ref()
        .map(|c| c.load(Ordering::Relaxed))
        .unwrap_or(0);
    let col_bytes = (rows as u64) * (BYTES_PER_ROW as u64) * (batches as u64);
    let secs = elapsed.as_secs_f64();
    let mb_s = (col_bytes as f64) / (secs * 1_000_000.0);

    println!(
        "CONSUMER_RESULT elapsed_ns={} col_bytes={} mb_s={:.3} checksum={} snd_granted={} rcv_granted={} snd_err={} rcv_err={} inplace={}/{} unmapped={}",
        elapsed.as_nanos(),
        col_bytes,
        mb_s,
        total_cs,
        snd_granted,
        rcv_granted,
        snd_err.as_deref().unwrap_or("none"),
        rcv_err.as_deref().unwrap_or("none"),
        inplace_inside_total,
        inplace_bufs_total,
        unmapped
    );
}

#[derive(Debug, Clone)]
struct TransferOutcome {
    elapsed_ns: u128,
    mb_s: f64,
    checksum: u64,
    cons_snd: usize,
    cons_rcv: usize,
    prod_snd: usize,
    prod_rcv: usize,
    cons_snd_err: String,
    cons_rcv_err: String,
    prod_snd_err: String,
    prod_rcv_err: String,
    inplace: String,
    unmapped: usize,
}

fn parse_kv(line: &str, key: &str) -> String {
    let prefix = format!("{key}=");
    for tok in line.split_whitespace() {
        if let Some(rest) = tok.strip_prefix(&prefix) {
            return rest.to_string();
        }
    }
    panic!("missing key {key} in line: {line}");
}

#[allow(clippy::too_many_arguments)]
fn run_pair_transfer(
    exe: &Path,
    tmp_dir: &Path,
    transport: Transport,
    rows: usize,
    batches: usize,
    read_mode: ReadMode,
    req_buf: Option<usize>,
    verify_inplace: bool,
    sleep_us: u64,
    shm_write_mode: ShmWriteMode,
    stream_buf_init: StreamBufInit,
) -> TransferOutcome {
    let sock_path = tmp_dir.join("k06.sock");
    let _ = std::fs::remove_file(&sock_path);
    let req_str = req_buf
        .map(|v| v.to_string())
        .unwrap_or_else(|| "default".to_string());

    let mut cons_cmd = Command::new(exe);
    cons_cmd
        .args([
            "--role",
            "consumer",
            "--sock",
            sock_path.to_str().unwrap(),
            "--transport",
            transport.as_str(),
            "--rows",
            &rows.to_string(),
            "--batches",
            &batches.to_string(),
            "--read-mode",
            read_mode.as_str(),
            "--sockbuf",
            &req_str,
            "--stream-buf-init",
            stream_buf_init.as_str(),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    if verify_inplace {
        cons_cmd.arg("--verify-inplace");
    }
    let mut cons_child = cons_cmd.spawn().expect("spawn consumer");

    // Wait until consumer prints READY on stdout.
    use std::io::{BufRead, BufReader};
    let cons_stdout = cons_child.stdout.take().expect("cons stdout");
    let mut cons_reader = BufReader::new(cons_stdout);
    let mut ready_line = String::new();
    cons_reader
        .read_line(&mut ready_line)
        .expect("read READY line");
    assert_eq!(ready_line.trim(), "READY", "consumer did not signal READY");

    let mut prod_cmd = Command::new(exe);
    prod_cmd
        .args([
            "--role",
            "producer",
            "--sock",
            sock_path.to_str().unwrap(),
            "--transport",
            transport.as_str(),
            "--rows",
            &rows.to_string(),
            "--batches",
            &batches.to_string(),
            "--sockbuf",
            &req_str,
            "--sleep-us",
            &sleep_us.to_string(),
            "--shm-write-mode",
            shm_write_mode.as_str(),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    let prod_child = prod_cmd.spawn().expect("spawn producer");

    let mut result_line = String::new();
    cons_reader
        .read_line(&mut result_line)
        .expect("read CONSUMER_RESULT");
    let cons_status = cons_child.wait().expect("wait consumer");
    assert!(cons_status.success(), "consumer failed: {cons_status}");

    let prod_out = prod_child.wait_with_output().expect("wait producer");
    assert!(
        prod_out.status.success(),
        "producer failed: {}",
        prod_out.status
    );
    let prod_str = String::from_utf8_lossy(&prod_out.stdout);
    let prod_line = prod_str
        .lines()
        .find(|l| l.starts_with("PRODUCER_SOCKBUF"))
        .expect("missing PRODUCER_SOCKBUF");

    let _ = std::fs::remove_file(&sock_path);

    TransferOutcome {
        elapsed_ns: parse_kv(&result_line, "elapsed_ns").parse().unwrap(),
        mb_s: parse_kv(&result_line, "mb_s").parse().unwrap(),
        checksum: parse_kv(&result_line, "checksum").parse().unwrap(),
        cons_snd: parse_kv(&result_line, "snd_granted").parse().unwrap(),
        cons_rcv: parse_kv(&result_line, "rcv_granted").parse().unwrap(),
        prod_snd: parse_kv(prod_line, "snd_granted").parse().unwrap(),
        prod_rcv: parse_kv(prod_line, "rcv_granted").parse().unwrap(),
        cons_snd_err: parse_kv(&result_line, "snd_err"),
        cons_rcv_err: parse_kv(&result_line, "rcv_err"),
        prod_snd_err: parse_kv(prod_line, "snd_err"),
        prod_rcv_err: parse_kv(prod_line, "rcv_err"),
        inplace: parse_kv(&result_line, "inplace"),
        unmapped: parse_kv(&result_line, "unmapped").parse().unwrap(),
    }
}

fn run_controls(exe: &Path, tmp_dir: &Path) {
    println!("=== CONTROLS ===");

    // Control 1: In-place decode verification (Stream & Descriptor) vs StreamReader copy positive control.
    {
        let o_stream = run_pair_transfer(
            exe,
            tmp_dir,
            Transport::Stream,
            4096,
            8,
            ReadMode::Full,
            Some(4 * 1024 * 1024),
            true,
            0,
            ShmWriteMode::Default,
            StreamBufInit::Uninit,
        );
        let o_desc = run_pair_transfer(
            exe,
            tmp_dir,
            Transport::Descriptor,
            4096,
            8,
            ReadMode::Full,
            Some(32 * 1024),
            true,
            0,
            ShmWriteMode::Default,
            StreamBufInit::Uninit,
        );
        assert_eq!(o_stream.inplace, "16/16", "Stream must decode in place");
        assert_eq!(o_desc.inplace, "16/16", "Descriptor must decode in place");
        assert_eq!(
            o_desc.unmapped, 9,
            "Descriptor must unmap warmup + 8 batches"
        );

        // Positive control for copy detection: decode via StreamReader (copies out of source slice).
        let batch = build_batch(4096);
        let mut encoded = Vec::new();
        encode_batch_ipc(&batch, &mut encoded);
        let src_start = encoded.as_ptr() as usize;
        let src_end = src_start + encoded.len();
        let mut reader =
            StreamReader::try_new(std::io::Cursor::new(encoded.as_slice()), None).unwrap();
        let copied_batch = reader.next().unwrap().unwrap();
        let (inside_copied, total_copied) =
            check_batch_buffers_within(&copied_batch, src_start, src_end);
        assert_eq!(
            inside_copied, 0,
            "StreamReader positive control should allocate outside source"
        );
        println!(
            "CONTROL_1_INPLACE stream_inplace={} desc_inplace={} desc_unmapped={}/9 copy_control_inside={}/{} PASS",
            o_stream.inplace, o_desc.inplace, o_desc.unmapped, inside_copied, total_copied
        );
    }

    // Control 2: Checksum integrity (1-bit corruption detected; stride != full).
    {
        let batch = build_batch(4096);
        let cs_full = checksum_batch(&batch, ReadMode::Full);
        let cs_stride = checksum_batch(&batch, ReadMode::Stride);
        assert_ne!(cs_full, cs_stride, "stride and full checksums must differ");

        // Flip 1 bit in row 100 of Int64 column.
        let mut ints: Vec<i64> = batch
            .column(0)
            .as_any()
            .downcast_ref::<Int64Array>()
            .unwrap()
            .values()
            .to_vec();
        ints[100] ^= 1;
        let corrupted = RecordBatch::try_new(
            batch.schema(),
            vec![Arc::new(Int64Array::from(ints)), batch.column(1).clone()],
        )
        .unwrap();
        let cs_corrupted = checksum_batch(&corrupted, ReadMode::Full);
        assert_ne!(
            cs_full, cs_corrupted,
            "checksum failed to detect 1-bit flip"
        );
        println!(
            "CONTROL_2_CHECKSUM full={} stride={} corrupted={} diff_detected=true PASS",
            cs_full, cs_stride, cs_corrupted
        );
    }

    // Control 3: Throughput sensitivity (slow control with 2ms sleep per 1 MiB batch, plus in-process ceiling).
    {
        let slow = run_pair_transfer(
            exe,
            tmp_dir,
            Transport::Stream,
            65_536,
            64,
            ReadMode::Stride,
            Some(4 * 1024 * 1024),
            false,
            2000, // 2 ms per 1 MiB batch -> ceiling ~500 MB/s
            ShmWriteMode::Default,
            StreamBufInit::Uninit,
        );
        assert!(
            slow.mb_s < 550.0,
            "slow control should be < 550 MB/s, got {:.3}",
            slow.mb_s
        );

        // In-process encode+decode+read ceiling (1 GiB of 1 MiB batches, stride & full).
        let batch_1m = build_batch(65_536);
        let mut enc_buf = Vec::with_capacity(1024 * 1024 + 4096);
        let t0 = Instant::now();
        let mut cs = 0u64;
        for _ in 0..1024 {
            encode_batch_ipc(&batch_1m, &mut enc_buf);
            let layout = Layout::from_size_align(enc_buf.len(), 64).unwrap();
            let ptr = NonNull::new(unsafe { alloc::alloc(layout) }).unwrap();
            unsafe { std::ptr::copy_nonoverlapping(enc_buf.as_ptr(), ptr.as_ptr(), enc_buf.len()) };
            let buf = unsafe {
                Buffer::from_custom_allocation(
                    ptr,
                    enc_buf.len(),
                    Arc::new(AlignedAlloc { ptr, layout }),
                )
            };
            let decoded = decode_batch_inplace(buf);
            cs = cs.wrapping_add(checksum_batch(&decoded, ReadMode::Full));
        }
        let secs = t0.elapsed().as_secs_f64();
        let ceil_mb_s = (TOTAL_COLUMN_BYTES as f64) / (secs * 1_000_000.0);
        println!(
            "CONTROL_3_SENSITIVITY slow_2ms_mb_s={:.3} inproc_1mib_full_ceiling_mb_s={:.3} cs={} PASS",
            slow.mb_s, ceil_mb_s, cs
        );
    }

    // Control 4: Socket buffer setsockopt/getsockopt distinction (32 KiB vs 4 MiB).
    {
        let (a, _b) = UnixStream::pair().expect("socketpair");
        let (s1_err, r1_err, s1, r1) = configure_sockbuf(a.as_raw_fd(), Some(32 * 1024));
        let (s2_err, r2_err, s2, r2) = configure_sockbuf(a.as_raw_fd(), Some(4 * 1024 * 1024));
        assert!(
            s2 > s1 && r2 > r1,
            "setsockopt did not change granted buffer sizes: 32k=({s1},{r1}) 4m=({s2},{r2})"
        );
        println!(
            "CONTROL_4_SOCKBUF req_32k_granted=({},{}) req_4m_granted=({},{}) errs=({},{},{},{}) PASS",
            s1,
            r1,
            s2,
            r2,
            s1_err.as_deref().unwrap_or("none"),
            r1_err.as_deref().unwrap_or("none"),
            s2_err.as_deref().unwrap_or("none"),
            r2_err.as_deref().unwrap_or("none")
        );
    }
}

fn median(vals: &[f64]) -> f64 {
    let mut s = vals.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let n = s.len();
    if n % 2 == 1 {
        s[n / 2]
    } else {
        0.5 * (s[n / 2 - 1] + s[n / 2])
    }
}

fn run_experiment(exe: &Path, tmp_dir: &Path, runs: usize) {
    let cells: [(usize, usize, ReadMode, &str); 4] = [
        (4_096, 16_384, ReadMode::Stride, "64KiB_stride"),
        (4_096, 16_384, ReadMode::Full, "64KiB_full"),
        (65_536, 1_024, ReadMode::Stride, "1MiB_stride"),
        (65_536, 1_024, ReadMode::Full, "1MiB_full"),
    ];

    println!("=== EXPERIMENT (runs={runs}) ===");

    // Part A: Stream 4 MiB, Descriptor 32 KiB
    // Part B: Both 32 KiB
    for (part_name, stream_req, desc_req) in [
        ("A", Some(4 * 1024 * 1024), Some(32 * 1024)),
        ("B", Some(32 * 1024), Some(32 * 1024)),
    ] {
        println!("--- PART {part_name} ---");
        let mut stream_wins = 0usize;
        let mut desc_wins = 0usize;
        let mut ties = 0usize;
        let mut stream_ge_1000 = 0usize;
        let mut desc_ge_1000 = 0usize;
        let mut per_cell_stream: [Vec<f64>; 4] = Default::default();
        let mut per_cell_desc: [Vec<f64>; 4] = Default::default();

        for run in 0..runs {
            for (cell_idx, &(rows, batches, read_mode, cell_label)) in cells.iter().enumerate() {
                let order = if (run + cell_idx) % 2 == 0 {
                    [Transport::Stream, Transport::Descriptor]
                } else {
                    [Transport::Descriptor, Transport::Stream]
                };
                let mut s_out: Option<TransferOutcome> = None;
                let mut d_out: Option<TransferOutcome> = None;

                for (pos, &tr) in order.iter().enumerate() {
                    let req = match tr {
                        Transport::Stream => stream_req,
                        Transport::Descriptor => desc_req,
                    };
                    let out = run_pair_transfer(
                        exe,
                        tmp_dir,
                        tr,
                        rows,
                        batches,
                        read_mode,
                        req,
                        false,
                        0,
                        ShmWriteMode::Default,
                        StreamBufInit::Uninit,
                    );
                    println!(
                        "PART={part_name} run={run} cell={cell_label} order_pos={pos} transport={} req_buf={} mb_s={:.3} elapsed_ms={:.3} prod_snd={} prod_rcv={} cons_snd={} cons_rcv={} errs={}/{}/{}/{} checksum={}",
                        tr.as_str(),
                        req.map(|v| v.to_string()).unwrap_or_else(|| "default".into()),
                        out.mb_s,
                        (out.elapsed_ns as f64) / 1_000_000.0,
                        out.prod_snd,
                        out.prod_rcv,
                        out.cons_snd,
                        out.cons_rcv,
                        out.prod_snd_err,
                        out.prod_rcv_err,
                        out.cons_snd_err,
                        out.cons_rcv_err,
                        out.checksum
                    );
                    match tr {
                        Transport::Stream => {
                            if out.mb_s >= 1000.0 {
                                stream_ge_1000 += 1;
                            }
                            per_cell_stream[cell_idx].push(out.mb_s);
                            s_out = Some(out);
                        }
                        Transport::Descriptor => {
                            if out.mb_s >= 1000.0 {
                                desc_ge_1000 += 1;
                            }
                            per_cell_desc[cell_idx].push(out.mb_s);
                            d_out = Some(out);
                        }
                    }
                }
                let s_mb = s_out.unwrap().mb_s;
                let d_mb = d_out.unwrap().mb_s;
                if s_mb > d_mb {
                    stream_wins += 1;
                } else if d_mb > s_mb {
                    desc_wins += 1;
                } else {
                    ties += 1;
                }
            }
        }
        for (cell_idx, &(_, _, _, cell_label)) in cells.iter().enumerate() {
            let sm = median(&per_cell_stream[cell_idx]);
            let dm = median(&per_cell_desc[cell_idx]);
            let s_min = per_cell_stream[cell_idx]
                .iter()
                .copied()
                .fold(f64::INFINITY, f64::min);
            let s_max = per_cell_stream[cell_idx]
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max);
            let d_min = per_cell_desc[cell_idx]
                .iter()
                .copied()
                .fold(f64::INFINITY, f64::min);
            let d_max = per_cell_desc[cell_idx]
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max);
            println!(
                "SUMMARY_CELL PART={part_name} cell={cell_label} stream_med={sm:.3} stream_min={s_min:.3} stream_max={s_max:.3} desc_med={dm:.3} desc_min={d_min:.3} desc_max={d_max:.3}"
            );
        }
        println!(
            "SUMMARY_PART PART={part_name} pairs={} stream_wins={} desc_wins={} ties={} stream_cells_ge_1000={} desc_cells_ge_1000={} total_cells_ge_1000={}",
            runs * cells.len(),
            stream_wins,
            desc_wins,
            ties,
            stream_ge_1000,
            desc_ge_1000,
            stream_ge_1000 + desc_ge_1000
        );
    }

    // Part C: Stream left at system default
    {
        println!("--- PART C ---");
        let mut ge_1000 = 0usize;
        let mut per_cell: [Vec<f64>; 4] = Default::default();
        for run in 0..runs {
            for (cell_idx, &(rows, batches, read_mode, cell_label)) in cells.iter().enumerate() {
                let out = run_pair_transfer(
                    exe,
                    tmp_dir,
                    Transport::Stream,
                    rows,
                    batches,
                    read_mode,
                    None,
                    false,
                    0,
                    ShmWriteMode::Default,
                    StreamBufInit::Uninit,
                );
                if out.mb_s >= 1000.0 {
                    ge_1000 += 1;
                }
                per_cell[cell_idx].push(out.mb_s);
                println!(
                    "PART=C run={run} cell={cell_label} order_pos=0 transport=stream req_buf=default mb_s={:.3} elapsed_ms={:.3} prod_snd={} prod_rcv={} cons_snd={} cons_rcv={} errs={}/{}/{}/{} checksum={}",
                    out.mb_s,
                    (out.elapsed_ns as f64) / 1_000_000.0,
                    out.prod_snd,
                    out.prod_rcv,
                    out.cons_snd,
                    out.cons_rcv,
                    out.prod_snd_err,
                    out.prod_rcv_err,
                    out.cons_snd_err,
                    out.cons_rcv_err,
                    out.checksum
                );
            }
        }
        for (cell_idx, &(_, _, _, cell_label)) in cells.iter().enumerate() {
            let sm = median(&per_cell[cell_idx]);
            let s_min = per_cell[cell_idx]
                .iter()
                .copied()
                .fold(f64::INFINITY, f64::min);
            let s_max = per_cell[cell_idx]
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max);
            println!(
                "SUMMARY_CELL PART=C cell={cell_label} stream_med={sm:.3} stream_min={s_min:.3} stream_max={s_max:.3}"
            );
        }
        println!(
            "SUMMARY_PART PART=C total_cells={} stream_cells_ge_1000={}",
            runs * cells.len(),
            ge_1000
        );
    }
}

fn run_doubt_checks(exe: &Path, tmp_dir: &Path) {
    println!("=== DOUBT_CHECKS ===");
    // 1. Compare Stream consumer buffer init: uninit vs zeroed (1 MiB full, 4 MiB sockbuf, 3 runs)
    for init_mode in [StreamBufInit::Uninit, StreamBufInit::Zeroed] {
        for r in 0..3 {
            let out = run_pair_transfer(
                exe,
                tmp_dir,
                Transport::Stream,
                65_536,
                1_024,
                ReadMode::Full,
                Some(4 * 1024 * 1024),
                false,
                0,
                ShmWriteMode::Default,
                init_mode,
            );
            println!(
                "DOUBT_STREAM_INIT mode={} run={} mb_s={:.3} elapsed_ms={:.3}",
                init_mode.as_str(),
                r,
                out.mb_s,
                (out.elapsed_ns as f64) / 1_000_000.0
            );
        }
    }

    // 2. Compare Descriptor producer copy path: default (write on Linux / mmap on macOS) vs mmap (1 MiB stride & 64 KiB stride, 3 runs)
    for &(rows, batches, label) in [(4_096, 16_384, "64KiB_stride"), (65_536, 1_024, "1MiB_stride")].iter() {
        for shm_mode in [ShmWriteMode::Default, ShmWriteMode::Mmap] {
            for r in 0..3 {
                let out = run_pair_transfer(
                    exe,
                    tmp_dir,
                    Transport::Descriptor,
                    rows,
                    batches,
                    ReadMode::Stride,
                    Some(32 * 1024),
                    false,
                    0,
                    shm_mode,
                    StreamBufInit::Uninit,
                );
                println!(
                    "DOUBT_SHM_WRITE cell={label} mode={} run={} mb_s={:.3} elapsed_ms={:.3}",
                    shm_mode.as_str(),
                    r,
                    out.mb_s,
                    (out.elapsed_ns as f64) / 1_000_000.0
                );
            }
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut role = String::from("driver");
    let mut sock = PathBuf::new();
    let mut transport = Transport::Stream;
    let mut rows = 4_096usize;
    let mut batches = 16_384usize;
    let mut read_mode = ReadMode::Stride;
    let mut sockbuf: Option<usize> = None;
    let mut verify_inplace = false;
    let mut sleep_us = 0u64;
    let mut runs = 5usize;
    let mut doubt = false;
    let mut shm_write_mode = ShmWriteMode::Default;
    let mut stream_buf_init = StreamBufInit::Uninit;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--role" => {
                i += 1;
                role = args[i].clone();
            }
            "--sock" => {
                i += 1;
                sock = PathBuf::from(&args[i]);
            }
            "--transport" => {
                i += 1;
                transport = Transport::from_str(&args[i]);
            }
            "--rows" => {
                i += 1;
                rows = args[i].parse().unwrap();
            }
            "--batches" => {
                i += 1;
                batches = args[i].parse().unwrap();
            }
            "--read-mode" => {
                i += 1;
                read_mode = ReadMode::from_str(&args[i]);
            }
            "--sockbuf" => {
                i += 1;
                sockbuf = if args[i] == "default" {
                    None
                } else {
                    Some(args[i].parse().unwrap())
                };
            }
            "--verify-inplace" => {
                verify_inplace = true;
            }
            "--sleep-us" => {
                i += 1;
                sleep_us = args[i].parse().unwrap();
            }
            "--runs" => {
                i += 1;
                runs = args[i].parse().unwrap();
            }
            "--doubt-checks" => {
                doubt = true;
            }
            "--shm-write-mode" => {
                i += 1;
                shm_write_mode = ShmWriteMode::from_str(&args[i]);
            }
            "--stream-buf-init" => {
                i += 1;
                stream_buf_init = StreamBufInit::from_str(&args[i]);
            }
            other => panic!("unknown arg: {other}"),
        }
        i += 1;
    }

    match role.as_str() {
        "producer" => run_producer(
            &sock,
            transport,
            rows,
            batches,
            sockbuf,
            sleep_us,
            shm_write_mode,
        ),
        "consumer" => run_consumer(
            &sock,
            transport,
            rows,
            batches,
            read_mode,
            sockbuf,
            verify_inplace,
            stream_buf_init,
        ),
        "driver" => {
            let exe = env::current_exe().expect("current_exe");
            let tmp_path = env::temp_dir().join(format!("k06_work_{}", std::process::id()));
            std::fs::create_dir_all(&tmp_path).expect("create temp dir");
            let _guard = TempDirGuard(tmp_path.clone());
            if doubt {
                run_doubt_checks(&exe, &tmp_path);
            } else {
                run_controls(&exe, &tmp_path);
                run_experiment(&exe, &tmp_path, runs);
            }
        }
        other => panic!("unknown role: {other}"),
    }
}
