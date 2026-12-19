use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use arrow_array::{Array, Float64Array, Int32Array, Int64Array, RecordBatch};
use arrow_schema::{DataType, Field, Schema};
use rustix::process::{kill_process, Pid, Signal};

use p2_uds_ipc::ipc::verify_batch_buffers;
use p2_uds_ipc::socket_util::{host_machine_label, monotonic_now_ns};
use p2_uds_ipc::{framed_stream, scm_rights_shm, ConsumerStats, IpcError};

/// Process-wide lock so `libtest`'s parallel test threads never run the SIGKILL
/// tests and the 1 GB throughput benchmarks concurrently on the same host.
static SERIAL_TEST_LOCK: Mutex<()> = Mutex::new(());

const ENV_CHILD_MODE: &str = "P2_CHILD_MODE";
const ENV_TRANSPORT: &str = "P2_TRANSPORT";
const ENV_SOCKET: &str = "P2_SOCKET";
const ENV_PRODUCER_ID: &str = "P2_PRODUCER_ID";
const ENV_BATCH_COUNT: &str = "P2_BATCH_COUNT";
const ENV_ROWS: &str = "P2_ROWS";
const ENV_KILL_AFTER: &str = "P2_KILL_AFTER";
const ENV_STAGGER_MS: &str = "P2_STAGGER_MS";

const MID_WRITE_MARKER: &str = "P2_MID_WRITE_ACTIVE";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Transport {
    FramedStream,
    ScmRightsShm,
}

impl Transport {
    fn as_str(self) -> &'static str {
        match self {
            Self::FramedStream => "framed_stream",
            Self::ScmRightsShm => "scm_rights_shm",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "framed_stream" => Self::FramedStream,
            "scm_rights_shm" => Self::ScmRightsShm,
            other => panic!("unknown transport: {other}"),
        }
    }
}

enum AnyProducer {
    Framed(framed_stream::Producer),
    Shm(scm_rights_shm::Producer),
}

impl AnyProducer {
    fn connect(transport: Transport, path: &Path) -> Self {
        match transport {
            Transport::FramedStream => {
                Self::Framed(framed_stream::Producer::connect(path).expect("connect framed"))
            }
            Transport::ScmRightsShm => {
                Self::Shm(scm_rights_shm::Producer::connect(path).expect("connect shm"))
            }
        }
    }

    fn send(&mut self, meta: &[u8], batch: &RecordBatch) -> p2_uds_ipc::Result<()> {
        match self {
            Self::Framed(p) => p.send(meta, batch),
            Self::Shm(p) => p.send(meta, batch),
        }
    }

    fn send_paced(
        &mut self,
        meta: &[u8],
        batch: &RecordBatch,
        chunk_size: usize,
        chunk_delay: Duration,
        on_first_chunk: impl FnOnce(),
    ) -> p2_uds_ipc::Result<()> {
        match self {
            Self::Framed(p) => p.send_paced(meta, batch, chunk_size, chunk_delay, on_first_chunk),
            Self::Shm(p) => p.send_paced(meta, batch, chunk_size, chunk_delay, on_first_chunk),
        }
    }

    fn effective_socket_buffers(&self) -> p2_uds_ipc::Result<(usize, usize)> {
        match self {
            Self::Framed(p) => p.effective_socket_buffers(),
            Self::Shm(p) => p.effective_socket_buffers(),
        }
    }
}

enum AnyConsumer {
    Framed(framed_stream::Consumer),
    Shm(scm_rights_shm::Consumer),
}

impl AnyConsumer {
    fn bind(transport: Transport, path: &Path) -> Self {
        match transport {
            Transport::FramedStream => {
                Self::Framed(framed_stream::Consumer::bind(path).expect("bind framed"))
            }
            Transport::ScmRightsShm => {
                Self::Shm(scm_rights_shm::Consumer::bind(path).expect("bind shm"))
            }
        }
    }

    fn recv_timeout(
        &mut self,
        timeout: Duration,
    ) -> p2_uds_ipc::Result<(Vec<u8>, RecordBatch, Option<(usize, usize)>)> {
        match self {
            Self::Framed(c) => {
                let (m, b) = c.recv_timeout(timeout)?;
                Ok((m, b, None))
            }
            Self::Shm(c) => {
                let (m, b, range) = c.recv_with_mapping_range(Some(timeout))?;
                Ok((m, b, Some(range)))
            }
        }
    }

    fn poll_nonblocking(&mut self) -> p2_uds_ipc::Result<()> {
        match self {
            Self::Framed(c) => c.poll_nonblocking(),
            Self::Shm(c) => c.poll_nonblocking(),
        }
    }

    fn has_ready_frames(&self) -> bool {
        match self {
            Self::Framed(c) => c.has_ready_frames(),
            Self::Shm(c) => c.has_ready_frames(),
        }
    }

    fn first_connection_socket_buffers(&self) -> Option<p2_uds_ipc::Result<(usize, usize)>> {
        match self {
            Self::Framed(c) => c.first_connection_socket_buffers(),
            Self::Shm(c) => c.first_connection_socket_buffers(),
        }
    }

    fn stats(&self) -> ConsumerStats {
        match self {
            Self::Framed(c) => c.stats(),
            Self::Shm(c) => c.stats(),
        }
    }

    fn live_mappings(&self) -> usize {
        match self {
            Self::Framed(_) => 0,
            Self::Shm(c) => c.live_mappings(),
        }
    }
}

fn isolation_schema() -> Arc<Schema> {
    let mut metadata = std::collections::HashMap::new();
    metadata.insert("p2.kind".to_string(), "isolation".to_string());
    Arc::new(Schema::new_with_metadata(
        vec![
            Field::new("id", DataType::Int64, false),
            Field::new("val", DataType::Float64, false),
            Field::new("tag", DataType::Int32, true),
        ],
        metadata,
    ))
}

/// Deterministic batch for SIGKILL isolation verification:
/// - `id`: `Int64Array` (non-null)
/// - `val`: `Float64Array` (non-null)
/// - `tag`: `Int32Array` (nullable: exercises validity bitmaps & 64-byte alignment)
fn build_isolation_batch(producer_id: u32, seq: u64, rows: usize) -> RecordBatch {
    let schema = isolation_schema();
    let base = (producer_id as i64) * 1_000_000 + (seq as i64) * 10_000;
    let ids = Int64Array::from_iter_values((0..rows).map(|r| base + r as i64));
    let vals = Float64Array::from_iter_values(
        (0..rows).map(|r| (producer_id as f64) * 1000.0 + (seq as f64) + (r as f64) * 0.125),
    );
    let tags = Int32Array::from_iter((0..rows).map(|r| {
        if r % 4 == 0 {
            None
        } else {
            Some(((producer_id as u64 + seq + r as u64) & 0x7fff_ffff) as i32)
        }
    }));
    RecordBatch::try_new(schema, vec![Arc::new(ids), Arc::new(vals), Arc::new(tags)]).unwrap()
}

fn verify_isolation_batch(batch: &RecordBatch, producer_id: u32, seq: u64, expected_rows: usize) {
    let expected_schema = isolation_schema();
    assert_eq!(
        batch.schema().as_ref(),
        expected_schema.as_ref(),
        "schema mismatch at producer={producer_id} seq={seq}"
    );
    assert_eq!(batch.num_rows(), expected_rows, "row count mismatch");
    assert_eq!(batch.num_columns(), 3, "column count mismatch");

    let ids = batch
        .column(0)
        .as_any()
        .downcast_ref::<Int64Array>()
        .expect("id column Int64");
    let vals = batch
        .column(1)
        .as_any()
        .downcast_ref::<Float64Array>()
        .expect("val column Float64");
    let tags = batch
        .column(2)
        .as_any()
        .downcast_ref::<Int32Array>()
        .expect("tag column Int32");

    let base = (producer_id as i64) * 1_000_000 + (seq as i64) * 10_000;
    for r in 0..expected_rows {
        assert_eq!(
            ids.value(r),
            base + r as i64,
            "id mismatch at producer={producer_id} seq={seq} row={r}"
        );
        let exp_val = (producer_id as f64) * 1000.0 + (seq as f64) + (r as f64) * 0.125;
        assert_eq!(
            vals.value(r).to_bits(),
            exp_val.to_bits(),
            "val mismatch at producer={producer_id} seq={seq} row={r}"
        );
        if r % 4 == 0 {
            assert!(
                tags.is_null(r),
                "expected null tag at producer={producer_id} seq={seq} row={r}"
            );
        } else {
            let exp_tag = ((producer_id as u64 + seq + r as u64) & 0x7fff_ffff) as i32;
            assert!(!tags.is_null(r));
            assert_eq!(
                tags.value(r),
                exp_tag,
                "tag mismatch at producer={producer_id} seq={seq} row={r}"
            );
        }
    }
}

/// Synthetic fixed-width benchmark batch:
/// 2 x 8-byte columns (`Int64`, `Float64`) = exact 16 bytes of Arrow array data per row:
/// - 4,096 rows = 65,536 bytes (64 KiB)
/// - 65,536 rows = 1,048,576 bytes (1 MiB)
fn build_benchmark_batch(rows: usize) -> RecordBatch {
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("value", DataType::Float64, false),
    ]));
    let ids = Int64Array::from_iter_values(0..rows as i64);
    let vals = Float64Array::from_iter_values((0..rows).map(|i| (i as f64) * 0.5 + 1.0));
    RecordBatch::try_new(schema, vec![Arc::new(ids), Arc::new(vals)]).unwrap()
}

fn encode_meta(producer_id: u32, seq: u64, send_ns: u64) -> [u8; 20] {
    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&producer_id.to_le_bytes());
    out[4..12].copy_from_slice(&seq.to_le_bytes());
    out[12..20].copy_from_slice(&send_ns.to_le_bytes());
    out
}

fn decode_meta(meta: &[u8]) -> (u32, u64, u64) {
    assert!(
        meta.len() >= 20,
        "metadata too short: expected >=20 bytes, got {}",
        meta.len()
    );
    let producer_id = u32::from_le_bytes(meta[0..4].try_into().unwrap());
    let seq = u64::from_le_bytes(meta[4..12].try_into().unwrap());
    let send_ns = u64::from_le_bytes(meta[12..20].try_into().unwrap());
    (producer_id, seq, send_ns)
}

fn percentile(sorted: &[u64], pct: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let idx = (((sorted.len() - 1) as f64) * pct / 100.0).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

/// Child-process entrypoint re-invoked via `std::env::current_exe()` so every
/// producer runs in its own OS process without external binaries.
#[test]
fn producer_child_entrypoint() {
    let Ok(mode) = std::env::var(ENV_CHILD_MODE) else {
        // Normal `cargo test` run (parent harness): no-op.
        return;
    };

    let transport = Transport::from_str(&std::env::var(ENV_TRANSPORT).expect("P2_TRANSPORT"));
    let sock_path = std::path::PathBuf::from(std::env::var(ENV_SOCKET).expect("P2_SOCKET"));

    match mode.as_str() {
        "sigkill_worker" => run_sigkill_child(transport, &sock_path),
        "sigkill_unpaced_victim" => run_sigkill_unpaced_victim(transport, &sock_path),
        "bench_worker" => run_bench_child(transport, &sock_path),
        other => panic!("unknown child mode: {other}"),
    }
}

fn run_sigkill_unpaced_victim(transport: Transport, sock_path: &Path) {
    let producer_id: u32 = std::env::var(ENV_PRODUCER_ID)
        .expect("P2_PRODUCER_ID")
        .parse()
        .unwrap();
    let rows: usize = std::env::var(ENV_ROWS).expect("P2_ROWS").parse().unwrap();

    // Pre-build the first 24 distinct 1 MiB+ batches (~30 MiB) before connecting
    // so that once streaming begins, child #2 spends virtually 100% of its time
    // actively writing into the kernel UDS socket (saturating the socket buffer)
    // rather than spending ~90% of its time constructing synthetic arrays.
    const PREBUILT: usize = 32;
    let prebuilt: Vec<RecordBatch> = (0..PREBUILT as u64)
        .map(|seq| build_isolation_batch(producer_id, seq, rows))
        .collect();

    let mut producer = AnyProducer::connect(transport, sock_path);

    // Send 1 MiB+ batches in a tight loop with NO sleep and NO marker so the
    // parent's SIGKILL is completely unsynchronised with producer writes.
    for seq in 0..10_000u64 {
        let meta = encode_meta(producer_id, seq, monotonic_now_ns());
        let res = if (seq as usize) < prebuilt.len() {
            producer.send(&meta, &prebuilt[seq as usize])
        } else {
            let batch = build_isolation_batch(producer_id, seq, rows);
            producer.send(&meta, &batch)
        };
        if res.is_err() {
            break;
        }
    }
    // If the parent failed to kill us before 10,000 x 1 MiB batches finished,
    // exit non-zero so `status.signal() == Some(9)` fails loudly.
    std::process::exit(98);
}

fn run_sigkill_child(transport: Transport, sock_path: &Path) {
    let producer_id: u32 = std::env::var(ENV_PRODUCER_ID)
        .expect("P2_PRODUCER_ID")
        .parse()
        .unwrap();
    let batch_count: u64 = std::env::var(ENV_BATCH_COUNT)
        .expect("P2_BATCH_COUNT")
        .parse()
        .unwrap();
    let rows: usize = std::env::var(ENV_ROWS).expect("P2_ROWS").parse().unwrap();
    let kill_after: Option<u64> = std::env::var(ENV_KILL_AFTER)
        .ok()
        .map(|s| s.parse().unwrap());
    let stagger_ms: u64 = std::env::var(ENV_STAGGER_MS)
        .ok()
        .map(|s| s.parse().unwrap())
        .unwrap_or(0);

    let mut producer = AnyProducer::connect(transport, sock_path);

    if let Some(victim_seq) = kill_after {
        // Send `0..victim_seq` complete batches first so the consumer observes
        // this producer as healthy and active prior to the crash.
        for seq in 0..victim_seq {
            let batch = build_isolation_batch(producer_id, seq, rows);
            let meta = encode_meta(producer_id, seq, monotonic_now_ns());
            producer.send(&meta, &batch).expect("victim pre-kill send");
        }

        // Now send the victim batch paced in small chunks over ~1.5-2.0 seconds
        // so the parent can observe the in-flight partial frame in the consumer
        // and deliver SIGKILL strictly mid-write.
        let (victim_meta, victim_batch, chunk_size, chunk_delay) = match transport {
            Transport::FramedStream => {
                // 1 MiB Arrow batch written in 4 KiB chunks every 8 ms (~2.0 s).
                let meta = encode_meta(producer_id, victim_seq, monotonic_now_ns()).to_vec();
                let batch = build_isolation_batch(producer_id, victim_seq, 52_428);
                (meta, batch, 4096usize, Duration::from_millis(8))
            }
            Transport::ScmRightsShm => {
                // Send header + sealed/ro SCM_RIGHTS fd + first 2 KiB of a
                // 256 KiB metadata payload, then stream the remaining 254 KiB
                // in 2 KiB chunks every 12 ms (~1.5 s).
                let mut meta = vec![0xA5u8; 256 * 1024];
                meta[0..20].copy_from_slice(&encode_meta(
                    producer_id,
                    victim_seq,
                    monotonic_now_ns(),
                ));
                let batch = build_isolation_batch(producer_id, victim_seq, rows);
                (meta, batch, 2048usize, Duration::from_millis(12))
            }
        };

        let _ = producer.send_paced(
            &victim_meta,
            &victim_batch,
            chunk_size,
            chunk_delay,
            || {
                let mut out = std::io::stdout().lock();
                let _ = writeln!(out, "{MID_WRITE_MARKER}");
                let _ = out.flush();
            },
        );

        // If SIGKILL somehow failed to kill us mid-write, exit non-zero so the
        // parent's `status.signal() == Some(9)` assertion fails loudly.
        std::process::exit(99);
    } else {
        for seq in 0..batch_count {
            let batch = build_isolation_batch(producer_id, seq, rows);
            let meta = encode_meta(producer_id, seq, monotonic_now_ns());
            producer.send(&meta, &batch).expect("surviving worker send");
            if stagger_ms > 0 {
                std::thread::sleep(Duration::from_millis(stagger_ms));
            }
        }
    }
}

fn run_bench_child(transport: Transport, sock_path: &Path) {
    let batch_count: u64 = std::env::var(ENV_BATCH_COUNT)
        .expect("P2_BATCH_COUNT")
        .parse()
        .unwrap();
    let rows: usize = std::env::var(ENV_ROWS).expect("P2_ROWS").parse().unwrap();

    let batch = build_benchmark_batch(rows);
    let mut producer = AnyProducer::connect(transport, sock_path);
    let (prod_sndbuf, prod_rcvbuf) = producer
        .effective_socket_buffers()
        .expect("producer effective_socket_buffers");

    // 1 warmup batch (seq = u64::MAX) to synchronize start after child execve.
    let warmup_meta = encode_meta(1, u64::MAX, monotonic_now_ns());
    producer.send(&warmup_meta, &batch).expect("warmup send");

    // Gate the measured send loop on a 1-byte go signal from the parent so the
    // producer cannot get an unmeasured head start before the parent's clock starts.
    let mut go = [0u8; 1];
    std::io::Read::read_exact(&mut std::io::stdin().lock(), &mut go)
        .expect("read benchmark go signal from stdin");
    assert_eq!(go[0], b'G', "unexpected benchmark go byte");

    let mut send_latencies_ns = Vec::with_capacity(batch_count as usize);
    let producer_start = Instant::now();
    for seq in 0..batch_count {
        let t0 = Instant::now();
        let meta = encode_meta(1, seq, monotonic_now_ns());
        producer.send(&meta, &batch).expect("bench send");
        send_latencies_ns.push(t0.elapsed().as_nanos() as u64);
    }
    let producer_elapsed = producer_start.elapsed();

    send_latencies_ns.sort_unstable();
    let p50_us = percentile(&send_latencies_ns, 50.0) as f64 / 1000.0;
    let p99_us = percentile(&send_latencies_ns, 99.0) as f64 / 1000.0;
    println!(
        "PRODUCER_STATS elapsed_s={:.6} send_p50_us={p50_us:.2} send_p99_us={p99_us:.2} sndbuf={prod_sndbuf} rcvbuf={prod_rcvbuf}",
        producer_elapsed.as_secs_f64()
    );
}

fn spawn_child(
    mode: &str,
    transport: Transport,
    sock_path: &Path,
    extra_envs: &[(&str, String)],
    pipe_stdout: bool,
) -> Child {
    spawn_child_with_stdio(mode, transport, sock_path, extra_envs, false, pipe_stdout)
}

fn spawn_child_with_stdio(
    mode: &str,
    transport: Transport,
    sock_path: &Path,
    extra_envs: &[(&str, String)],
    pipe_stdin: bool,
    pipe_stdout: bool,
) -> Child {
    let exe = std::env::current_exe().expect("current_exe");
    let mut cmd = Command::new(exe);
    cmd.args(["--exact", "producer_child_entrypoint", "--nocapture"])
        .env(ENV_CHILD_MODE, mode)
        .env(ENV_TRANSPORT, transport.as_str())
        .env(ENV_SOCKET, sock_path);
    for (k, v) in extra_envs {
        cmd.env(k, v);
    }
    if pipe_stdin {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    if pipe_stdout {
        cmd.stdout(Stdio::piped());
    } else {
        cmd.stdout(Stdio::null());
    }
    cmd.spawn().expect("spawn producer child process")
}

/// Panic-safe guard that kills (SIGKILL) and reaps every spawned child process
/// on drop so a failing or timed-out test never leaves orphan producers behind.
struct ChildGuard {
    children: Vec<Option<Child>>,
}

impl ChildGuard {
    fn new() -> Self {
        Self {
            children: Vec::new(),
        }
    }

    fn push(&mut self, child: Child) -> usize {
        let idx = self.children.len();
        self.children.push(Some(child));
        idx
    }

    fn id(&self, idx: usize) -> u32 {
        self.children[idx]
            .as_ref()
            .expect("child already reaped")
            .id()
    }

    fn take_stdin(&mut self, idx: usize) -> Option<std::process::ChildStdin> {
        self.children[idx]
            .as_mut()
            .expect("child already reaped")
            .stdin
            .take()
    }

    fn take_stdout(&mut self, idx: usize) -> Option<std::process::ChildStdout> {
        self.children[idx]
            .as_mut()
            .expect("child already reaped")
            .stdout
            .take()
    }

    /// Poll `try_wait` until the child exits or `deadline` expires (panicking
    /// on expiry, after which `Drop` kills and reaps all remaining children).
    fn wait_with_deadline(
        &mut self,
        idx: usize,
        deadline: Instant,
        label: &str,
    ) -> std::process::ExitStatus {
        loop {
            let child = self.children[idx]
                .as_mut()
                .expect("child already reaped");
            match child.try_wait().expect("try_wait child") {
                Some(status) => {
                    self.children[idx] = None;
                    return status;
                }
                None => {
                    assert!(
                        Instant::now() < deadline,
                        "timed out waiting for {label} (pid={}) to exit",
                        child.id()
                    );
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        for slot in &mut self.children {
            if let Some(mut child) = slot.take() {
                if matches!(child.try_wait(), Ok(None)) {
                    if let Some(pid) = Pid::from_raw(child.id() as i32) {
                        let _ = kill_process(pid, Signal::KILL);
                    }
                    let _ = child.wait();
                }
            }
        }
    }
}

fn wait_thread_with_deadline(
    handle: std::thread::JoinHandle<()>,
    done: &AtomicBool,
    deadline: Instant,
    label: &str,
) {
    while !done.load(Ordering::Acquire) {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for helper thread {label} to finish"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    handle
        .join()
        .unwrap_or_else(|e| panic!("helper thread {label} panicked: {e:?}"));
}

/// Count the parent process's currently open file descriptors via `/dev/fd`
/// (available on both Linux and macOS). `read_dir("/dev/fd")` opens one
/// directory fd during iteration and closes it before returning, so before and
/// after counts are symmetric.
fn count_open_fds() -> usize {
    std::fs::read_dir("/dev/fd")
        .expect("read_dir(/dev/fd)")
        .map(|entry| entry.expect("read_dir(/dev/fd) entry"))
        .count()
}

#[test]
fn test_recv_timeout_expires() {
    let _serial = SERIAL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    for transport in [Transport::FramedStream, Transport::ScmRightsShm] {
        let dir = tempfile::tempdir().unwrap();
        let sock_path = dir.path().join("p2.sock");
        let mut consumer = AnyConsumer::bind(transport, &sock_path);

        // 1. Timeout with no connected producer.
        let t0 = Instant::now();
        let err = consumer
            .recv_timeout(Duration::from_millis(120))
            .expect_err("expected Timeout with no producer");
        let elapsed = t0.elapsed();
        assert!(
            matches!(err, IpcError::Timeout),
            "expected IpcError::Timeout, got {err:?}"
        );
        assert!(
            elapsed >= Duration::from_millis(80) && elapsed < Duration::from_secs(3),
            "unexpected timeout duration: {elapsed:?}"
        );

        // 2. Timeout with an idle connected producer that sends nothing.
        let _silent_producer = AnyProducer::connect(transport, &sock_path);
        let t1 = Instant::now();
        let err = consumer
            .recv_timeout(Duration::from_millis(120))
            .expect_err("expected Timeout with silent producer");
        let elapsed = t1.elapsed();
        assert!(
            matches!(err, IpcError::Timeout),
            "expected IpcError::Timeout, got {err:?}"
        );
        assert!(
            elapsed >= Duration::from_millis(80) && elapsed < Duration::from_secs(3),
            "unexpected timeout duration with silent producer: {elapsed:?}"
        );
    }
}

#[test]
fn test_sigkill_producer_isolation() {
    let _serial = SERIAL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    run_sigkill_isolation(Transport::FramedStream);
    run_sigkill_unpaced_rounds(Transport::FramedStream);
    run_sigkill_isolation(Transport::ScmRightsShm);
    run_sigkill_unpaced_rounds(Transport::ScmRightsShm);
}

fn run_sigkill_isolation(transport: Transport) {
    const SURVIVING_BATCHES: u64 = 60;
    const VICTIM_PRE_KILL_BATCHES: u64 = 5;
    const ROWS: usize = 4_096; // >= 64 KiB Arrow array data per batch
    const OVERALL_TIMEOUT: Duration = Duration::from_secs(20);

    // Snapshot parent open fd count before binding consumer or spawning any child.
    let fds_before = count_open_fds();

    // Single deadline bounding spawn, receipt, EOF handling, watcher join, and child reaping.
    let deadline = Instant::now() + OVERALL_TIMEOUT;

    let dir = tempfile::tempdir().unwrap();
    let sock_path = dir.path().join("p2.sock");
    let mut consumer = AnyConsumer::bind(transport, &sock_path);
    let mut children = ChildGuard::new();

    let parent_pid = std::process::id();

    // Spawn 4 separate producer OS processes via std::env::current_exe().
    // Children #1, #3, #4 stagger slightly (3 ms/batch => ~180 ms stream) so
    // they are actively writing before, during, and after child #2's SIGKILL.
    // Child #2 sends 5 batches immediately, then begins its paced mid-write
    // victim batch #5 and prints MID_WRITE_MARKER once chunk 1 is on the wire.
    let c1 = children.push(spawn_child(
        "sigkill_worker",
        transport,
        &sock_path,
        &[
            (ENV_PRODUCER_ID, "1".to_string()),
            (ENV_BATCH_COUNT, SURVIVING_BATCHES.to_string()),
            (ENV_ROWS, ROWS.to_string()),
            (ENV_STAGGER_MS, "3".to_string()),
        ],
        false,
    ));
    let c2 = children.push(spawn_child(
        "sigkill_worker",
        transport,
        &sock_path,
        &[
            (ENV_PRODUCER_ID, "2".to_string()),
            (ENV_BATCH_COUNT, SURVIVING_BATCHES.to_string()),
            (ENV_ROWS, ROWS.to_string()),
            (ENV_KILL_AFTER, VICTIM_PRE_KILL_BATCHES.to_string()),
        ],
        true,
    ));
    let c3 = children.push(spawn_child(
        "sigkill_worker",
        transport,
        &sock_path,
        &[
            (ENV_PRODUCER_ID, "3".to_string()),
            (ENV_BATCH_COUNT, SURVIVING_BATCHES.to_string()),
            (ENV_ROWS, ROWS.to_string()),
            (ENV_STAGGER_MS, "3".to_string()),
        ],
        false,
    ));
    let c4 = children.push(spawn_child(
        "sigkill_worker",
        transport,
        &sock_path,
        &[
            (ENV_PRODUCER_ID, "4".to_string()),
            (ENV_BATCH_COUNT, SURVIVING_BATCHES.to_string()),
            (ENV_ROWS, ROWS.to_string()),
            (ENV_STAGGER_MS, "3".to_string()),
        ],
        false,
    ));

    let child2_pid = children.id(c2);
    for idx in [c1, c2, c3, c4] {
        assert_ne!(
            children.id(idx),
            parent_pid,
            "producer must be a separate OS process"
        );
    }

    let child2_mid_write = Arc::new(AtomicBool::new(false));
    let child2_mid_write_flag = Arc::clone(&child2_mid_write);
    let watcher_done = Arc::new(AtomicBool::new(false));
    let watcher_done_flag = Arc::clone(&watcher_done);
    let child2_stdout = children.take_stdout(c2).expect("child2 piped stdout");
    let stdout_watcher = std::thread::spawn(move || {
        let reader = BufReader::new(child2_stdout);
        for line in reader.lines().map_while(std::result::Result::ok) {
            if line.contains(MID_WRITE_MARKER) {
                child2_mid_write_flag.store(true, Ordering::Release);
                break;
            }
        }
        watcher_done_flag.store(true, Ordering::Release);
    });

    let mut received: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
    let mut received_send_ns: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
    let mut child2_killed = false;
    let mut kill_ts_ns = 0u64;
    let mut observed_partial_bytes_before_kill = 0usize;
    let mut observed_partial_frames_before_kill = 0usize;
    let mut surviving_at_kill = [0usize; 3];

    let surviving_complete = |map: &BTreeMap<u32, Vec<u64>>| -> bool {
        [1u32, 3, 4]
            .iter()
            .all(|pid| map.get(pid).map(Vec::len).unwrap_or(0) == SURVIVING_BATCHES as usize)
    };

    while !surviving_complete(&received) || !child2_killed {
        let now = Instant::now();
        assert!(
            now < deadline,
            "[{}] timed out waiting for surviving producers (killed={}, received={:?}, stats={:?})",
            transport.as_str(),
            child2_killed,
            received
                .iter()
                .map(|(k, v)| (*k, v.len()))
                .collect::<Vec<_>>(),
            consumer.stats()
        );

        // Wait until:
        // (1) all `VICTIM_PRE_KILL_BATCHES` from child #2 have been decoded,
        // (2) child #2 emitted `MID_WRITE_MARKER` after sending chunk 1 of batch #5, AND
        // (3) the consumer itself has ingested partial bytes of that incomplete frame.
        // Only then deliver SIGKILL so the kill is provably mid-write.
        let child2_pre_done =
            received.get(&2).map(Vec::len).unwrap_or(0) == VICTIM_PRE_KILL_BATCHES as usize;
        if !child2_killed && child2_pre_done && child2_mid_write.load(Ordering::Acquire) {
            consumer.poll_nonblocking().expect("poll_nonblocking");
            let st = consumer.stats();
            if st.in_flight_partial_frames > 0 && st.in_flight_partial_bytes > 0 {
                observed_partial_frames_before_kill = st.in_flight_partial_frames;
                observed_partial_bytes_before_kill = st.in_flight_partial_bytes;
                surviving_at_kill = [
                    received.get(&1).map(Vec::len).unwrap_or(0),
                    received.get(&3).map(Vec::len).unwrap_or(0),
                    received.get(&4).map(Vec::len).unwrap_or(0),
                ];
                let pid = Pid::from_raw(child2_pid as i32).expect("valid child2 pid");
                kill_process(pid, Signal::KILL).expect("kill -9 child2");
                kill_ts_ns = monotonic_now_ns();
                child2_killed = true;
                if surviving_complete(&received) {
                    break;
                }
            }
        }

        let remaining = deadline.saturating_duration_since(Instant::now());
        let step_timeout = if !child2_killed {
            remaining.min(Duration::from_millis(10))
        } else {
            remaining
        };

        match consumer.recv_timeout(step_timeout) {
            Ok((meta, batch, mapped_range)) => {
                let (producer_id, seq, send_ns) = decode_meta(&meta);
                assert!(
                    (1..=4).contains(&producer_id),
                    "unexpected producer_id {producer_id}"
                );
                if producer_id == 2 {
                    assert!(
                        seq < VICTIM_PRE_KILL_BATCHES,
                        "[{}] killed producer #2's victim batch seq={seq} must not arrive complete",
                        transport.as_str()
                    );
                } else {
                    let seen = received.get(&producer_id).map(Vec::len).unwrap_or(0);
                    assert!(
                        seen < SURVIVING_BATCHES as usize,
                        "[{}] unexpected extra/duplicate batch from survivor #{producer_id} seq={seq} (already received {seen})",
                        transport.as_str()
                    );
                }
                if let Some((start, end)) = mapped_range {
                    assert_eq!(consumer.live_mappings(), 1);
                    let checked = verify_batch_buffers(&batch, Some((start, end)))
                        .expect("zero-copy + 64-byte alignment check");
                    assert!(checked >= 3);
                } else {
                    let checked = verify_batch_buffers(&batch, None).expect("64-byte alignment");
                    assert!(checked >= 3);
                }

                verify_isolation_batch(&batch, producer_id, seq, ROWS);
                drop(batch);
                if transport == Transport::ScmRightsShm {
                    assert_eq!(
                        consumer.live_mappings(),
                        0,
                        "RecordBatch drop must unmap shm region immediately"
                    );
                }
                received.entry(producer_id).or_default().push(seq);
                received_send_ns.entry(producer_id).or_default().push(send_ns);
            }
            Err(IpcError::Timeout) if !child2_killed && Instant::now() < deadline => {
                continue;
            }
            Err(err) => {
                panic!(
                    "[{}] consumer recv failed: {err:?} (stats={:?})",
                    transport.as_str(),
                    consumer.stats()
                );
            }
        }
    }

    // Reap child #2 under the same overall deadline and verify SIGKILL (signal 9).
    let status2 = children.wait_with_deadline(c2, deadline, "victim child #2");
    wait_thread_with_deadline(stdout_watcher, &watcher_done, deadline, "child2 stdout watcher");
    assert_eq!(
        status2.signal(),
        Some(9),
        "[{}] expected child #2 to terminate via SIGKILL (9), got {status2:?}",
        transport.as_str()
    );

    // Keep draining under the same deadline until ALL 4 producer connections
    // have reached EOF and no ready frames remain; fail on ANY further batch.
    while consumer.stats().closed_connections < 4
        || consumer.stats().active_connections > 0
        || consumer.has_ready_frames()
    {
        assert!(
            Instant::now() < deadline,
            "[{}] timed out waiting for EOF on all 4 producers (stats={:?})",
            transport.as_str(),
            consumer.stats()
        );
        consumer.poll_nonblocking().expect("poll_nonblocking eof");
        if consumer.has_ready_frames() {
            let rem = deadline.saturating_duration_since(Instant::now());
            let (meta, _batch, _range) = consumer
                .recv_timeout(rem)
                .expect("drain unexpected trailing frame");
            let (producer_id, seq, _ts) = decode_meta(&meta);
            panic!(
                "[{}] unexpected extra/duplicate trailing batch after expected counts: producer=#{producer_id} seq={seq}",
                transport.as_str()
            );
        }
        if consumer.stats().closed_connections < 4 || consumer.stats().active_connections > 0 {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    // Reap surviving children under the same overall deadline and verify clean exit.
    for (label, idx) in [
        ("surviving child #1", c1),
        ("surviving child #3", c3),
        ("surviving child #4", c4),
    ] {
        let st = children.wait_with_deadline(idx, deadline, label);
        assert!(
            st.success(),
            "[{}] {label} exited abnormally: {st:?}",
            transport.as_str()
        );
    }

    // Final non-blocking poll after all children are reaped: confirm no extra
    // connection or trailing frame arrived after EOF drain.
    consumer.poll_nonblocking().expect("final poll_nonblocking");
    assert!(
        !consumer.has_ready_frames(),
        "[{}] unexpected ready frame after all children exited",
        transport.as_str()
    );
    let final_stats = consumer.stats();
    assert_eq!(
        final_stats.closed_connections, 4,
        "[{}] expected all 4 producer connections closed at EOF, got {final_stats:?}",
        transport.as_str()
    );
    assert_eq!(
        final_stats.active_connections, 0,
        "[{}] expected 0 active connections after EOF, got {final_stats:?}",
        transport.as_str()
    );
    assert!(child2_killed, "child #2 was never killed");
    assert!(kill_ts_ns > 0, "kill_ts_ns was never recorded");
    assert!(
        observed_partial_bytes_before_kill > 0,
        "must observe in-flight partial bytes before sending SIGKILL"
    );
    assert_eq!(
        final_stats.partial_frames_discarded, 1,
        "[{}] expected exactly 1 truncated mid-write frame discarded from child #2, got {final_stats:?}",
        transport.as_str()
    );
    assert!(
        final_stats.truncated_bytes_discarded >= observed_partial_bytes_before_kill,
        "[{}] expected truncated_bytes_discarded ({}) >= observed_partial_bytes_before_kill ({})",
        transport.as_str(),
        final_stats.truncated_bytes_discarded,
        observed_partial_bytes_before_kill
    );
    assert_eq!(consumer.live_mappings(), 0);

    // Exact count, strictly monotonic sequence `0..SURVIVING_BATCHES`, and proof
    // that EVERY survivor (#1, #3, #4) sent batches AFTER `kill_ts_ns`.
    let expected_surviving: Vec<u64> = (0..SURVIVING_BATCHES).collect();
    let mut post_kill_sends = [0usize; 3];
    for (slot, pid) in [1u32, 3, 4].iter().enumerate() {
        let seqs = received
            .get(pid)
            .unwrap_or_else(|| panic!("missing batches from surviving producer #{pid}"));
        assert_eq!(
            seqs,
            &expected_surviving,
            "[{}] surviving producer #{pid} sequence mismatch",
            transport.as_str()
        );
        let post = received_send_ns
            .get(pid)
            .map(|v| v.iter().filter(|&&ts| ts > kill_ts_ns).count())
            .unwrap_or(0);
        assert!(
            post >= 1,
            "[{}] surviving producer #{pid} delivered 0 batches with send_ns > kill_ts_ns ({kill_ts_ns})",
            transport.as_str()
        );
        post_kill_sends[slot] = post;
    }
    let expected_victim_pre: Vec<u64> = (0..VICTIM_PRE_KILL_BATCHES).collect();
    assert_eq!(
        received.get(&2).map(Vec::as_slice).unwrap_or(&[]),
        expected_victim_pre.as_slice(),
        "[{}] victim producer #2 pre-kill batches mismatch",
        transport.as_str()
    );

    // Drop consumer, all child handles, and tempdir (stdout_watcher was already
    // joined and closed its pipe) before verifying no parent fd leaked.
    drop(consumer);
    drop(children);
    drop(dir);
    let fds_after = count_open_fds();
    assert_eq!(
        fds_after,
        fds_before,
        "[{}] parent open fd count changed across paced SIGKILL round: before={fds_before} after={fds_after}",
        transport.as_str()
    );

    println!(
        "[sigkill_isolation] transport={} PASS | child2_pid={} killed_by=SIGKILL(9) \
         in_flight_before_kill=(frames={}, bytes={}) discarded=(frames={}, bytes={}) \
         surviving_at_kill={{#1:{}, #3:{}, #4:{}}} post_kill_sends={{#1:{}, #3:{}, #4:{}}} \
         surviving_final={{#1:{}, #3:{}, #4:{}}} victim_pre_kill=#2:{} open_fds=({}->{})",
        transport.as_str(),
        child2_pid,
        observed_partial_frames_before_kill,
        observed_partial_bytes_before_kill,
        final_stats.partial_frames_discarded,
        final_stats.truncated_bytes_discarded,
        surviving_at_kill[0],
        surviving_at_kill[1],
        surviving_at_kill[2],
        post_kill_sends[0],
        post_kill_sends[1],
        post_kill_sends[2],
        received[&1].len(),
        received[&3].len(),
        received[&4].len(),
        received[&2].len(),
        fds_before,
        fds_after,
    );
}

#[cfg(target_os = "linux")]
fn resolve_producer_task_dir(pid: u32) -> String {
    let task_root = format!("/proc/{pid}/task");
    let pid_str = pid.to_string();
    let mut fallback_non_main: Option<String> = None;

    if let Ok(entries) = std::fs::read_dir(&task_root) {
        for entry in entries.flatten() {
            let tid_name = entry.file_name();
            let Some(tid_str) = tid_name.to_str() else {
                continue;
            };
            let dir = format!("{task_root}/{tid_str}");
            if let Ok(comm) = std::fs::read_to_string(format!("{dir}/comm")) {
                if comm.trim().starts_with("producer_child") {
                    return dir;
                }
            }
            if tid_str != pid_str && fallback_non_main.is_none() {
                fallback_non_main = Some(dir);
            }
        }
    }

    fallback_non_main.unwrap_or_else(|| format!("/proc/{pid}"))
}

#[cfg(target_os = "linux")]
#[derive(Default)]
struct LinuxKillProcStats {
    sendmsg: usize,
    sendto: usize,
    write: usize,
    running: usize,
    other: usize,
    other_syscalls: BTreeMap<String, usize>,
    stat_states: BTreeMap<String, usize>,
    syscall_errors: Vec<String>,
    stat_errors: Vec<String>,
    total_victim_after_kill: usize,
    min_victim_after_kill: Option<usize>,
    max_victim_after_kill: Option<usize>,
}

#[cfg(target_os = "linux")]
impl LinuxKillProcStats {
    fn sample_before_kill(&mut self, pid: u32) {
        #[cfg(target_arch = "x86_64")]
        const SYS_WRITE: i64 = 1;
        #[cfg(target_arch = "x86_64")]
        const SYS_SENDTO: i64 = 44;
        #[cfg(target_arch = "x86_64")]
        const SYS_SENDMSG: i64 = 46;

        #[cfg(target_arch = "aarch64")]
        const SYS_WRITE: i64 = 64;
        #[cfg(target_arch = "aarch64")]
        const SYS_SENDTO: i64 = 206;
        #[cfg(target_arch = "aarch64")]
        const SYS_SENDMSG: i64 = 211;

        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        const SYS_WRITE: i64 = -999;
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        const SYS_SENDTO: i64 = -998;
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        const SYS_SENDMSG: i64 = -997;

        // `libtest` runs `producer_child_entrypoint` on a dedicated test worker
        // thread while the main thread (TID == PID) waits in `futex(202)`.
        // Inspect the producer thread under `/proc/<pid>/task/<tid>/`, falling
        // back to `/proc/<pid>/` if the process is single-threaded.
        let target_dir = resolve_producer_task_dir(pid);
        let syscall_path = format!("{target_dir}/syscall");
        match std::fs::read_to_string(&syscall_path) {
            Ok(raw) => {
                let tok = raw.split_whitespace().next().unwrap_or("");
                if tok == "running" {
                    self.running += 1;
                } else if let Ok(nr) = tok.parse::<i64>() {
                    match nr {
                        SYS_SENDMSG => self.sendmsg += 1,
                        SYS_SENDTO => self.sendto += 1,
                        SYS_WRITE => self.write += 1,
                        _ => {
                            self.other += 1;
                            *self.other_syscalls.entry(nr.to_string()).or_default() += 1;
                        }
                    }
                } else {
                    self.other += 1;
                    *self
                        .other_syscalls
                        .entry(format!("unparsed({tok:?})"))
                        .or_default() += 1;
                }
            }
            Err(err) => {
                self.syscall_errors.push(err.to_string());
            }
        }

        let stat_path = format!("{target_dir}/stat");
        match std::fs::read_to_string(&stat_path) {
            Ok(raw) => {
                if let Some(state) = raw
                    .rfind(')')
                    .and_then(|idx| raw[idx + 1..].split_whitespace().next())
                {
                    *self.stat_states.entry(state.to_string()).or_default() += 1;
                } else {
                    self.stat_errors
                        .push(format!("unparseable {stat_path}: {:?}", raw.trim()));
                }
            }
            Err(err) => {
                self.stat_errors.push(err.to_string());
            }
        }
    }

    fn record_victim_after_kill(&mut self, count: usize) {
        self.total_victim_after_kill += count;
        self.min_victim_after_kill = Some(self.min_victim_after_kill.map_or(count, |m| m.min(count)));
        self.max_victim_after_kill = Some(self.max_victim_after_kill.map_or(count, |m| m.max(count)));
    }

    fn format_summary(&self) -> String {
        let send_total = self.sendmsg + self.sendto + self.write;
        let other_detail = if self.other_syscalls.is_empty() {
            String::new()
        } else {
            let items: Vec<String> = self
                .other_syscalls
                .iter()
                .map(|(k, v)| format!("{k}:{v}"))
                .collect();
            format!("[{}]", items.join(","))
        };
        let stat_detail = if self.stat_states.is_empty() {
            "none".to_string()
        } else {
            let items: Vec<String> = self
                .stat_states
                .iter()
                .map(|(k, v)| format!("{k}:{v}"))
                .collect();
            format!("{{{}}}", items.join(","))
        };
        let mut err_part = String::new();
        if !self.syscall_errors.is_empty() {
            err_part.push_str(&format!(
                " syscall_read_err={}({:?})",
                self.syscall_errors.len(),
                self.syscall_errors[0]
            ));
        }
        if !self.stat_errors.is_empty() {
            err_part.push_str(&format!(
                " stat_read_err={}({:?})",
                self.stat_errors.len(),
                self.stat_errors[0]
            ));
        }
        let after_range = match (self.min_victim_after_kill, self.max_victim_after_kill) {
            (Some(lo), Some(hi)) => format!("min={lo},max={hi}"),
            _ => "none".to_string(),
        };
        format!(
            "proc_at_kill=(send_syscall={send_total}[sendmsg={},sendto={},write={}] running={} other={}{other_detail} stat={stat_detail}{err_part}) victim_frames_after_kill={}({after_range})",
            self.sendmsg,
            self.sendto,
            self.write,
            self.running,
            self.other,
            self.total_victim_after_kill,
        )
    }
}

/// R1 unpaced SIGKILL round: victim #2 streams 1 MiB+ batches in a tight loop
/// with no sleeps and no markers; the parent kills it unsynchronised after
/// receiving a few batches, repeated 20 times per transport.
fn run_sigkill_unpaced_rounds(transport: Transport) {
    const ROUNDS: usize = 20;
    const SURVIVING_BATCHES: u64 = 12;
    const SURVIVOR1_ROWS: usize = 65_536; // >= 1 MiB Arrow data per batch
    const SURVIVOR_SMALL_ROWS: usize = 4_096; // >= 64 KiB Arrow data per batch
    const VICTIM_ROWS: usize = 65_536; // >= 1 MiB Arrow data per batch
    const ROUND_TIMEOUT: Duration = Duration::from_secs(20);

    let fds_before_all = count_open_fds();
    let parent_pid = std::process::id();
    let mut partial_frame_kills = 0usize;
    let mut min_truncated: Option<usize> = None;
    let mut max_truncated: Option<usize> = None;
    let mut total_victim_batches = 0usize;
    let mut min_post_kill_sends = [usize::MAX; 3];
    #[cfg(target_os = "linux")]
    let mut linux_kill_stats = LinuxKillProcStats::default();
    #[cfg(not(target_os = "linux"))]
    let mut macos_shm_unlinks = 0usize;

    for round in 0..ROUNDS {
        let fds_before = count_open_fds();
        // One deadline bounding spawn through receipt, EOF drain, and child reaping.
        let deadline = Instant::now() + ROUND_TIMEOUT;

        let dir = tempfile::tempdir().unwrap();
        let sock_path = dir.path().join("p2.sock");
        let mut consumer = AnyConsumer::bind(transport, &sock_path);
        let mut children = ChildGuard::new();

        // Spawn victim #2 first and receive its batch 0 so its one-time
        // pre-build finishes before survivors start their staggered streams;
        // that way all three survivors are actively sending across the kill.
        let c2 = children.push(spawn_child(
            "sigkill_unpaced_victim",
            transport,
            &sock_path,
            &[
                (ENV_PRODUCER_ID, "2".to_string()),
                (ENV_ROWS, VICTIM_ROWS.to_string()),
            ],
            false,
        ));
        let child2_pid = children.id(c2);
        assert_ne!(child2_pid, parent_pid, "producer must be a separate OS process");

        let mut received: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
        let mut received_send_ns: BTreeMap<u32, Vec<u64>> = BTreeMap::new();

        {
            let rem = deadline.saturating_duration_since(Instant::now());
            let (meta, batch, mapped_range) = consumer
                .recv_timeout(rem)
                .expect("initial unpaced victim batch 0");
            let (producer_id, seq, send_ns) = decode_meta(&meta);
            assert_eq!(producer_id, 2);
            assert_eq!(seq, 0);
            if let Some((start, end)) = mapped_range {
                assert_eq!(consumer.live_mappings(), 1);
                let checked = verify_batch_buffers(&batch, Some((start, end)))
                    .expect("zero-copy + 64-byte alignment");
                assert!(checked >= 3);
            } else {
                let checked = verify_batch_buffers(&batch, None).expect("64-byte alignment");
                assert!(checked >= 3);
            }
            verify_isolation_batch(&batch, producer_id, seq, VICTIM_ROWS);
            drop(batch);
            if transport == Transport::ScmRightsShm {
                assert_eq!(consumer.live_mappings(), 0);
            }
            received.entry(producer_id).or_default().push(seq);
            received_send_ns.entry(producer_id).or_default().push(send_ns);
        }

        let c1 = children.push(spawn_child(
            "sigkill_worker",
            transport,
            &sock_path,
            &[
                (ENV_PRODUCER_ID, "1".to_string()),
                (ENV_BATCH_COUNT, SURVIVING_BATCHES.to_string()),
                (ENV_ROWS, SURVIVOR1_ROWS.to_string()),
                (ENV_STAGGER_MS, "4".to_string()),
            ],
            false,
        ));
        let c3 = children.push(spawn_child(
            "sigkill_worker",
            transport,
            &sock_path,
            &[
                (ENV_PRODUCER_ID, "3".to_string()),
                (ENV_BATCH_COUNT, SURVIVING_BATCHES.to_string()),
                (ENV_ROWS, SURVIVOR_SMALL_ROWS.to_string()),
                (ENV_STAGGER_MS, "4".to_string()),
            ],
            false,
        ));
        let c4 = children.push(spawn_child(
            "sigkill_worker",
            transport,
            &sock_path,
            &[
                (ENV_PRODUCER_ID, "4".to_string()),
                (ENV_BATCH_COUNT, SURVIVING_BATCHES.to_string()),
                (ENV_ROWS, SURVIVOR_SMALL_ROWS.to_string()),
                (ENV_STAGGER_MS, "4".to_string()),
            ],
            false,
        ));

        for idx in [c1, c3, c4] {
            assert_ne!(
                children.id(idx),
                parent_pid,
                "producer must be a separate OS process"
            );
        }

        let kill_after_recv = 4 + (round % 3);
        let mut kill_at: Option<Instant> = None;
        let mut child2_killed = false;
        let mut kill_ts_ns = 0u64;
        #[cfg(target_os = "linux")]
        let mut victim_before_kill = 0usize;

        let surviving_complete = |map: &BTreeMap<u32, Vec<u64>>| -> bool {
            [1u32, 3, 4]
                .iter()
                .all(|pid| map.get(pid).map(Vec::len).unwrap_or(0) == SURVIVING_BATCHES as usize)
        };

        while !surviving_complete(&received) || !child2_killed {
            let now = Instant::now();
            assert!(
                now < deadline,
                "[{} unpaced round {round}] timed out (killed={child2_killed}, stats={:?})",
                transport.as_str(),
                consumer.stats()
            );

            if !child2_killed {
                if let Some(target) = kill_at {
                    if now >= target {
                        #[cfg(target_os = "linux")]
                        {
                            linux_kill_stats.sample_before_kill(child2_pid);
                            victim_before_kill = received.get(&2).map(Vec::len).unwrap_or(0);
                        }
                        let pid = Pid::from_raw(child2_pid as i32).expect("valid child2 pid");
                        kill_process(pid, Signal::KILL).expect("kill -9 child2");
                        kill_ts_ns = monotonic_now_ns();
                        child2_killed = true;
                        if surviving_complete(&received) {
                            break;
                        }
                    }
                }
            }

            let remaining = deadline.saturating_duration_since(Instant::now());
            let step_timeout = if let (false, Some(target)) = (child2_killed, kill_at) {
                remaining.min(
                    target
                        .saturating_duration_since(Instant::now())
                        .max(Duration::from_micros(50)),
                )
            } else {
                remaining
            };

            match consumer.recv_timeout(step_timeout) {
                Ok((meta, batch, mapped_range)) => {
                    let (producer_id, seq, send_ns) = decode_meta(&meta);
                    assert!((1..=4).contains(&producer_id));
                    if producer_id != 2 {
                        let seen = received.get(&producer_id).map(Vec::len).unwrap_or(0);
                        assert!(
                            seen < SURVIVING_BATCHES as usize,
                            "[{} unpaced round {round}] unexpected extra/duplicate batch from survivor #{producer_id} seq={seq} (already received {seen})",
                            transport.as_str()
                        );
                    }

                    if let Some((start, end)) = mapped_range {
                        assert_eq!(consumer.live_mappings(), 1);
                        let checked = verify_batch_buffers(&batch, Some((start, end)))
                            .expect("zero-copy + 64-byte alignment");
                        assert!(checked >= 3);
                    } else {
                        let checked = verify_batch_buffers(&batch, None).expect("64-byte alignment");
                        assert!(checked >= 3);
                    }

                    let expected_rows = match producer_id {
                        1 => SURVIVOR1_ROWS,
                        2 => VICTIM_ROWS,
                        _ => SURVIVOR_SMALL_ROWS,
                    };
                    verify_isolation_batch(&batch, producer_id, seq, expected_rows);
                    drop(batch);
                    if transport == Transport::ScmRightsShm {
                        assert_eq!(consumer.live_mappings(), 0);
                    }
                    received.entry(producer_id).or_default().push(seq);
                    received_send_ns.entry(producer_id).or_default().push(send_ns);

                    // Simulate realistic consumer sink work (~3 ms per 1 MiB
                    // victim batch) so the unpaced victim naturally fills the
                    // kernel socket buffer and blocks mid-`sendmsg`.
                    if producer_id == 2 && !child2_killed {
                        std::thread::sleep(Duration::from_millis(3));
                    }

                    if !child2_killed
                        && kill_at.is_none()
                        && received.get(&2).map(Vec::len).unwrap_or(0) >= kill_after_recv
                    {
                        // Schedule kill at a varying wall-clock offset not
                        // synchronised with the victim's send calls.
                        let jitter_us = 100 + ((round as u64 * 263) % 1500);
                        kill_at = Some(Instant::now() + Duration::from_micros(jitter_us));
                    }
                }
                Err(IpcError::Timeout)
                    if !child2_killed && kill_at.is_some() && Instant::now() < deadline =>
                {
                    continue;
                }
                Err(err) => {
                    panic!(
                        "[{} unpaced round {round}] recv failed: {err:?} (stats={:?})",
                        transport.as_str(),
                        consumer.stats()
                    )
                }
            }
        }

        // Reap victim under the same deadline and confirm SIGKILL (9).
        let status2 = children.wait_with_deadline(c2, deadline, "unpaced victim child #2");
        assert_eq!(
            status2.signal(),
            Some(9),
            "[{} unpaced round {round}] expected SIGKILL(9), got {status2:?}",
            transport.as_str()
        );

        // Drain all remaining buffered complete victim frames and wait for EOF
        // on all 4 producer sockets under the same deadline; fail on ANY
        // extra/duplicate frame from a surviving producer (#1, #3, #4).
        while consumer.stats().closed_connections < 4
            || consumer.stats().active_connections > 0
            || consumer.has_ready_frames()
        {
            assert!(
                Instant::now() < deadline,
                "[{} unpaced round {round}] timed out draining EOFs (stats={:?})",
                transport.as_str(),
                consumer.stats()
            );
            consumer.poll_nonblocking().expect("poll_nonblocking drain");
            let mut drained_any = false;
            while consumer.has_ready_frames() {
                drained_any = true;
                let rem = deadline.saturating_duration_since(Instant::now());
                let (meta, batch, mapped_range) = consumer
                    .recv_timeout(rem)
                    .expect("drain ready frame");
                let (producer_id, seq, _ts) = decode_meta(&meta);
                assert_eq!(
                    producer_id, 2,
                    "[{} unpaced round {round}] unexpected extra/duplicate trailing batch from survivor #{producer_id} seq={seq}",
                    transport.as_str()
                );
                if let Some((start, end)) = mapped_range {
                    assert_eq!(consumer.live_mappings(), 1);
                    let checked = verify_batch_buffers(&batch, Some((start, end)))
                        .expect("trailing zero-copy + alignment");
                    assert!(checked >= 3);
                } else {
                    let checked = verify_batch_buffers(&batch, None).expect("trailing alignment");
                    assert!(checked >= 3);
                }
                verify_isolation_batch(&batch, producer_id, seq, VICTIM_ROWS);
                drop(batch);
                if transport == Transport::ScmRightsShm {
                    assert_eq!(consumer.live_mappings(), 0);
                }
                received.entry(producer_id).or_default().push(seq);
            }
            if !drained_any
                && (consumer.stats().closed_connections < 4
                    || consumer.stats().active_connections > 0)
            {
                std::thread::sleep(Duration::from_millis(1));
            }
        }

        // Reap surviving children under the same deadline and confirm clean exit.
        for (label, idx) in [
            ("unpaced survivor #1", c1),
            ("unpaced survivor #3", c3),
            ("unpaced survivor #4", c4),
        ] {
            let st = children.wait_with_deadline(idx, deadline, label);
            assert!(
                st.success(),
                "[{} unpaced round {round}] {label} exited abnormally: {st:?}",
                transport.as_str()
            );
        }

        // Final non-blocking check after all children exited.
        consumer.poll_nonblocking().expect("final poll_nonblocking");
        assert!(
            !consumer.has_ready_frames(),
            "[{} unpaced round {round}] unexpected ready frame after all children exited",
            transport.as_str()
        );
        assert_eq!(consumer.stats().closed_connections, 4);
        assert_eq!(consumer.stats().active_connections, 0);

        // Verify victim received sequence is a gap-free prefix 0..k (k >= kill_after_recv).
        let victim_seqs = received.get(&2).map(Vec::as_slice).unwrap_or(&[]);
        assert!(
            victim_seqs.len() >= kill_after_recv,
            "[{} unpaced round {round}] expected >= {kill_after_recv} victim batches, got {}",
            transport.as_str(),
            victim_seqs.len()
        );
        let expected_victim: Vec<u64> = (0..victim_seqs.len() as u64).collect();
        assert_eq!(
            victim_seqs,
            expected_victim.as_slice(),
            "[{} unpaced round {round}] victim prefix has gap or reordering",
            transport.as_str()
        );
        total_victim_batches += victim_seqs.len();
        #[cfg(target_os = "linux")]
        {
            let after_kill = victim_seqs.len().saturating_sub(victim_before_kill);
            linux_kill_stats.record_victim_after_kill(after_kill);
        }

        // Verify every survivor delivered exact 0..SURVIVING_BATCHES in order
        // AND sent at least one batch AFTER `kill_ts_ns`.
        let expected_surviving: Vec<u64> = (0..SURVIVING_BATCHES).collect();
        for (slot, pid) in [1u32, 3, 4].iter().enumerate() {
            assert_eq!(
                received.get(pid).map(Vec::as_slice).unwrap_or(&[]),
                expected_surviving.as_slice(),
                "[{} unpaced round {round}] survivor #{pid} mismatch",
                transport.as_str()
            );
            let post = received_send_ns
                .get(pid)
                .map(|v| v.iter().filter(|&&ts| ts > kill_ts_ns).count())
                .unwrap_or(0);
            assert!(
                post >= 1,
                "[{} unpaced round {round}] survivor #{pid} delivered 0 batches after kill_ts_ns ({kill_ts_ns})",
                transport.as_str()
            );
            min_post_kill_sends[slot] = min_post_kill_sends[slot].min(post);
        }

        let st = consumer.stats();
        assert!(
            st.partial_frames_discarded <= 1,
            "[{} unpaced round {round}] expected 0 or 1 partial frame discarded, got {st:?}",
            transport.as_str()
        );
        assert_eq!(consumer.live_mappings(), 0);

        if st.partial_frames_discarded == 1 {
            partial_frame_kills += 1;
            let bytes = st.truncated_bytes_discarded;
            assert!(bytes > 0);
            min_truncated = Some(min_truncated.map_or(bytes, |m| m.min(bytes)));
            max_truncated = Some(max_truncated.map_or(bytes, |m| m.max(bytes)));
        }

        // On non-Linux (macOS), clean up and count any named shm objects left
        // behind if SIGKILL landed between `shm_open` and `shm_unlink`.
        #[cfg(not(target_os = "linux"))]
        if transport == Transport::ScmRightsShm {
            let last_seq = victim_seqs.last().copied().unwrap_or(0);
            let upper = last_seq.saturating_add(64);
            for seq in 0..=upper {
                let name = scm_rights_shm::shm_object_name(child2_pid, seq);
                if rustix::shm::unlink(name.as_str()).is_ok() {
                    macos_shm_unlinks += 1;
                }
            }
        }

        drop(consumer);
        drop(children);
        drop(dir);
        let fds_after = count_open_fds();
        assert_eq!(
            fds_after,
            fds_before,
            "[{} unpaced round {round}] parent open fd count changed: before={fds_before} after={fds_after}",
            transport.as_str()
        );
    }

    let fds_after_all = count_open_fds();
    assert_eq!(
        fds_after_all,
        fds_before_all,
        "[{} unpaced] parent open fd count changed across {ROUNDS} rounds: before={fds_before_all} after={fds_after_all}",
        transport.as_str()
    );

    let trunc_range = match (min_truncated, max_truncated) {
        (Some(lo), Some(hi)) => format!("min={lo} max={hi}"),
        _ => "none".to_string(),
    };

    #[cfg(target_os = "linux")]
    let leak_report = "n/a (memfd)".to_string();
    #[cfg(not(target_os = "linux"))]
    let leak_report = if transport == Transport::ScmRightsShm {
        format!("{macos_shm_unlinks}")
    } else {
        "n/a".to_string()
    };

    #[cfg(target_os = "linux")]
    let linux_diag = format!(" {}", linux_kill_stats.format_summary());
    #[cfg(not(target_os = "linux"))]
    let linux_diag = "";

    println!(
        "[sigkill_unpaced] transport={} PASS | rounds={} kills_with_partial_frame={}/{} \
         truncated_bytes=({}) min_post_kill_sends={{#1:{}, #3:{}, #4:{}}} \
         total_victim_batches_verified={} shm_names_unlinked={} open_fds=({}->{}){}",
        transport.as_str(),
        ROUNDS,
        partial_frame_kills,
        ROUNDS,
        trunc_range,
        min_post_kill_sends[0],
        min_post_kill_sends[1],
        min_post_kill_sends[2],
        total_victim_batches,
        leak_report,
        fds_before_all,
        fds_after_all,
        linux_diag,
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReadMode {
    PageProbe,
    FullRead,
}

impl ReadMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::PageProbe => "page_probe",
            Self::FullRead => "full_read",
        }
    }
}

#[derive(Debug)]
struct BenchResult {
    mode: ReadMode,
    transport: Transport,
    batch_bytes: usize,
    batch_count: u64,
    total_arrow_bytes: u64,
    elapsed: Duration,
    producer_elapsed_s: f64,
    throughput_mb_s: f64,
    throughput_mib_s: f64,
    recv_p50_us: f64,
    recv_p99_us: f64,
    transit_p50_us: f64,
    transit_p99_us: f64,
    send_p50_us: f64,
    send_p99_us: f64,
    prod_sockbuf: (usize, usize),
    cons_sockbuf: (usize, usize),
}

fn parse_kv<T: std::str::FromStr>(line: &str, key: &str) -> T
where
    T::Err: std::fmt::Debug,
{
    let prefix = format!("{key}=");
    line.split_whitespace()
        .find_map(|tok| tok.strip_prefix(&prefix))
        .unwrap_or_else(|| panic!("missing key `{key}` in `{line}`"))
        .parse::<T>()
        .unwrap_or_else(|e| panic!("failed to parse `{key}` in `{line}`: {e:?}"))
}

fn run_single_benchmark(
    transport: Transport,
    batch_bytes: usize,
    rows: usize,
    mode: ReadMode,
) -> BenchResult {
    const TOTAL_TARGET_BYTES: u64 = 1024 * 1024 * 1024; // 1 GiB = 1,073,741,824 bytes (> 1.07 GB)
    assert_eq!(TOTAL_TARGET_BYTES % batch_bytes as u64, 0);
    let batch_count = TOTAL_TARGET_BYTES / batch_bytes as u64;

    let expected_id_sum: u64 = (0..rows as i64).fold(0u64, |acc, v| acc.wrapping_add(v as u64));
    let expected_val_bits_sum: u64 = (0..rows).fold(0u64, |acc, i| {
        let bits = ((i as f64) * 0.5 + 1.0).to_bits();
        acc.wrapping_add(bits)
    });

    let deadline = Instant::now() + Duration::from_secs(120);
    let dir = tempfile::tempdir().unwrap();
    let sock_path = dir.path().join("p2.sock");
    let mut consumer = AnyConsumer::bind(transport, &sock_path);
    let mut children = ChildGuard::new();

    let c_idx = children.push(spawn_child_with_stdio(
        "bench_worker",
        transport,
        &sock_path,
        &[
            (ENV_BATCH_COUNT, batch_count.to_string()),
            (ENV_ROWS, rows.to_string()),
        ],
        true,
        true,
    ));
    assert_ne!(children.id(c_idx), std::process::id());
    let mut bench_stdin = children.take_stdin(c_idx).expect("bench child stdin");
    let bench_stdout = children.take_stdout(c_idx).expect("bench child stdout");

    // Receive warmup batch so measurement starts after child `execve` completes.
    let (warm_meta, warm_batch, warm_range) = consumer
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .expect("warmup recv");
    let (_, warm_seq, _) = decode_meta(&warm_meta);
    assert_eq!(warm_seq, u64::MAX);
    assert_eq!(warm_batch.num_rows(), rows);
    if let Some((start, end)) = warm_range {
        verify_batch_buffers(&warm_batch, Some((start, end))).expect("warmup zero-copy");
    }
    drop(warm_batch);
    assert_eq!(consumer.live_mappings(), 0);

    // Read back effective consumer socket buffer sizes while the data socket is live.
    let cons_sockbuf = consumer
        .first_connection_socket_buffers()
        .expect("benchmark consumer must have accepted connection")
        .expect("consumer effective_socket_buffers");

    let mut recv_latencies_ns = Vec::with_capacity(batch_count as usize);
    let mut transit_latencies_ns = Vec::with_capacity(batch_count as usize);
    let mut total_rows = 0u64;

    // Start the parent timer BEFORE releasing the child's measured loop via the
    // 1-byte go signal on piped stdin.
    let bench_start = Instant::now();
    bench_stdin.write_all(b"G").expect("write go signal");
    bench_stdin.flush().expect("flush go signal");
    drop(bench_stdin);

    for expected_seq in 0..batch_count {
        let rem = deadline.saturating_duration_since(Instant::now());
        let r0 = Instant::now();
        let (meta, batch, _mapped_range) = consumer.recv_timeout(rem).expect("bench recv");
        let recv_ns = r0.elapsed().as_nanos() as u64;
        let decoded_mono = monotonic_now_ns();

        let (_pid, seq, send_ns) = decode_meta(&meta);
        assert_eq!(seq, expected_seq, "out-of-order batch in benchmark");
        assert_eq!(batch.num_rows(), rows);

        let ids = batch
            .column(0)
            .as_any()
            .downcast_ref::<Int64Array>()
            .unwrap();
        let vals = batch
            .column(1)
            .as_any()
            .downcast_ref::<Float64Array>()
            .unwrap();

        let transit_end_mono = match mode {
            ReadMode::PageProbe => {
                // Touch and verify 1 row per 4 KiB page of BOTH columns (512 * 8B = 4 KiB)
                // plus the final row so `scm_rights_shm` touches every mapped 4 KiB page.
                let mut r = 0usize;
                while r < rows {
                    assert_eq!(ids.value(r), r as i64);
                    assert_eq!(vals.value(r).to_bits(), ((r as f64) * 0.5 + 1.0).to_bits());
                    r += 512;
                }
                assert_eq!(ids.value(rows - 1), (rows - 1) as i64);
                assert_eq!(
                    vals.value(rows - 1).to_bits(),
                    (((rows - 1) as f64) * 0.5 + 1.0).to_bits()
                );
                decoded_mono
            }
            ReadMode::FullRead => {
                // Read every single 8-byte value of BOTH columns (100% of the 1 GiB
                // Arrow data) and check wrapping sums against the expected totals.
                let mut id_sum = 0u64;
                for &v in ids.values().iter() {
                    id_sum = id_sum.wrapping_add(v as u64);
                }
                let mut val_bits_sum = 0u64;
                for &v in vals.values().iter() {
                    val_bits_sum = val_bits_sum.wrapping_add(v.to_bits());
                }
                assert_eq!(
                    id_sum, expected_id_sum,
                    "full_read id sum mismatch at seq={expected_seq}"
                );
                assert_eq!(
                    val_bits_sum, expected_val_bits_sum,
                    "full_read val bits sum mismatch at seq={expected_seq}"
                );
                // R9: take receive timestamp AFTER the full-column scan completes so
                // `transit` covers producer send through full consumption of the batch.
                monotonic_now_ns()
            }
        };

        total_rows += batch.num_rows() as u64;
        drop(batch);

        recv_latencies_ns.push(recv_ns);
        transit_latencies_ns.push(transit_end_mono.saturating_sub(send_ns));
    }
    let elapsed = bench_start.elapsed();

    assert_eq!(total_rows, batch_count * rows as u64);
    assert_eq!(consumer.live_mappings(), 0);

    let status = children.wait_with_deadline(c_idx, deadline, "bench child");
    assert!(status.success(), "bench child failed: {status:?}");
    let mut stdout_str = String::new();
    std::io::Read::read_to_string(&mut BufReader::new(bench_stdout), &mut stdout_str)
        .expect("read bench child stdout");
    let stats_line = stdout_str
        .lines()
        .find(|l| l.starts_with("PRODUCER_STATS"))
        .unwrap_or_else(|| panic!("missing PRODUCER_STATS in child stdout: {stdout_str:?}"));

    let producer_elapsed_s: f64 = parse_kv(stats_line, "elapsed_s");
    let send_p50_us: f64 = parse_kv(stats_line, "send_p50_us");
    let send_p99_us: f64 = parse_kv(stats_line, "send_p99_us");
    let prod_sndbuf: usize = parse_kv(stats_line, "sndbuf");
    let prod_rcvbuf: usize = parse_kv(stats_line, "rcvbuf");

    recv_latencies_ns.sort_unstable();
    transit_latencies_ns.sort_unstable();

    let secs = elapsed.as_secs_f64();
    let throughput_mb_s = (TOTAL_TARGET_BYTES as f64 / 1_000_000.0) / secs;
    let throughput_mib_s = (TOTAL_TARGET_BYTES as f64 / (1024.0 * 1024.0)) / secs;

    BenchResult {
        mode,
        transport,
        batch_bytes,
        batch_count,
        total_arrow_bytes: TOTAL_TARGET_BYTES,
        elapsed,
        producer_elapsed_s,
        throughput_mb_s,
        throughput_mib_s,
        recv_p50_us: percentile(&recv_latencies_ns, 50.0) as f64 / 1000.0,
        recv_p99_us: percentile(&recv_latencies_ns, 99.0) as f64 / 1000.0,
        transit_p50_us: percentile(&transit_latencies_ns, 50.0) as f64 / 1000.0,
        transit_p99_us: percentile(&transit_latencies_ns, 99.0) as f64 / 1000.0,
        send_p50_us,
        send_p99_us,
        prod_sockbuf: (prod_sndbuf, prod_rcvbuf),
        cons_sockbuf,
    }
}

#[test]
fn test_throughput_benchmark() {
    let _serial = SERIAL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let machine = host_machine_label();
    println!("=========================================================================");
    println!("Prototype 2 Throughput Benchmark (1 GiB = 1,073,741,824 B Arrow data/run)");
    println!("Machine: {machine}");
    println!("=========================================================================");

    let cases: &[(usize, usize)] = &[
        (64 * 1024, 4_096),    // 64 KiB Arrow array data (16,384 batches = 1 GiB)
        (1024 * 1024, 65_536), // 1 MiB Arrow array data (1,024 batches = 1 GiB)
    ];

    let mut results = Vec::new();
    let mut printed_sockbuf = [false; 2];

    for (mode, banner) in [
        (
            ReadMode::PageProbe,
            "--- Mode: page_probe (1 row per 4 KiB page + final row; transit = send -> decoded batch) ---",
        ),
        (
            ReadMode::FullRead,
            "--- Mode: full_read (wrapping sum over every value; transit = send -> post-read) ---",
        ),
    ] {
        println!("{banner}");
        for &(batch_bytes, rows) in cases {
            for (t_idx, transport) in [Transport::FramedStream, Transport::ScmRightsShm]
                .into_iter()
                .enumerate()
            {
                let res = run_single_benchmark(transport, batch_bytes, rows, mode);
                if !printed_sockbuf[t_idx] {
                    println!(
                        "effective_sockbuf transport={:<14} producer(SO_SNDBUF={}, SO_RCVBUF={}) consumer(SO_SNDBUF={}, SO_RCVBUF={})",
                        res.transport.as_str(),
                        res.prod_sockbuf.0,
                        res.prod_sockbuf.1,
                        res.cons_sockbuf.0,
                        res.cons_sockbuf.1,
                    );
                    printed_sockbuf[t_idx] = true;
                }
                println!(
                    "mode={:<10} transport={:<14} batch={:>4} KiB batches={:>5} bytes={} parent_elapsed={:.3}s producer_elapsed={:.3}s \
                     throughput={:>8.1} MB/s ({:>8.1} MiB/s) | recv p50={:>7.2}us p99={:>8.2}us | \
                     transit p50={:>8.2}us p99={:>9.2}us | send p50={:>7.2}us p99={:>8.2}us",
                    res.mode.as_str(),
                    res.transport.as_str(),
                    res.batch_bytes / 1024,
                    res.batch_count,
                    res.total_arrow_bytes,
                    res.elapsed.as_secs_f64(),
                    res.producer_elapsed_s,
                    res.throughput_mb_s,
                    res.throughput_mib_s,
                    res.recv_p50_us,
                    res.recv_p99_us,
                    res.transit_p50_us,
                    res.transit_p99_us,
                    res.send_p50_us,
                    res.send_p99_us,
                );
                results.push(res);
            }
        }
    }

    assert_eq!(results.len(), 8);
}
