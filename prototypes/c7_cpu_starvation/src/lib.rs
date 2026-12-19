//! Prototype c7: Measuring Tokio cooperative starvation under synchronous CPU load
//! and comparing `spawn_blocking` vs. a bounded `rayon::ThreadPool` + `oneshot` bridge.

use std::collections::HashSet;
use std::fmt;
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use tokio::sync::{Semaphore, mpsc, oneshot};

/// Default number of concurrent compute tasks per scenario (matches the prompt).
pub const DEFAULT_CONCURRENCY: usize = 8;
/// Default duration of each synchronous CPU burst in milliseconds.
pub const DEFAULT_BURST_MS: u64 = 40;
/// Default number of sequential heartbeat pings per probe.
pub const DEFAULT_PING_COUNT: usize = 100;
/// Default interval between sequential heartbeat pings.
pub const DEFAULT_PING_INTERVAL: Duration = Duration::from_millis(5);
/// Fixed Tokio multi-thread runtime worker count for deterministic starvation.
pub const TOKIO_WORKER_THREADS: usize = 2;
/// Fixed Rayon thread pool size for `ComputeMode::RayonOneshot`.
pub const RAYON_POOL_THREADS: usize = 2;
/// Permit count for semaphore-gated `spawn_blocking` (matches `RAYON_POOL_THREADS`).
pub const SEMAPHORE_PERMITS: usize = 2;
/// Burst count per task for the finite, unyielding inline measurement.
pub const UNYIELDING_BURSTS_PER_TASK: usize = 5;

/// Compute dispatch strategy under test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComputeMode {
    /// Unloaded baseline: same 2-worker Tokio runtime and probe with zero compute tasks.
    Idle,
    /// Run `burn_cpu_ms` directly inside async tasks on the Tokio worker threads
    /// (yielding between 40 ms bursts; zero `.await` inside each burst).
    InlineTokio,
    /// Offload each `burn_cpu_ms` burst via `tokio::task::spawn_blocking`.
    SpawnBlocking,
    /// Offload each `burn_cpu_ms` burst via `tokio::task::spawn_blocking`, gated by a
    /// `tokio::sync::Semaphore` with [`SEMAPHORE_PERMITS`] permits acquired before
    /// `spawn_blocking` and released when the burst finishes.
    SpawnBlockingSem2,
    /// Offload each `burn_cpu_ms` burst to a fixed 2-thread `rayon::ThreadPool`
    /// and await completion via `tokio::sync::oneshot`.
    RayonOneshot,
}

impl fmt::Display for ComputeMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Idle => write!(f, "Idle"),
            Self::InlineTokio => write!(f, "InlineTokio"),
            Self::SpawnBlocking => write!(f, "SpawnBlocking"),
            Self::SpawnBlockingSem2 => write!(f, "SpawnBlockingS2"),
            Self::RayonOneshot => write!(f, "RayonOneshot"),
        }
    }
}

/// Where the heartbeat probe executes relative to the 2-worker Tokio runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbePlacement {
    /// Execute the probe future directly on the caller's `rt.block_on` thread.
    BlockOnThread,
    /// Spawn the probe future onto the 2-worker Tokio runtime via `tokio::spawn`.
    SpawnedOnWorkers,
}

impl fmt::Display for ProbePlacement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BlockOnThread => write!(f, "block_on_thread"),
            Self::SpawnedOnWorkers => write!(f, "spawned_on_workers"),
        }
    }
}

/// Summary latency statistics computed from sorted duration samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatencyStats {
    pub p50: Duration,
    pub p95: Duration,
    pub p99: Duration,
    pub max: Duration,
    pub sample_count: usize,
}

impl LatencyStats {
    /// Compute nearest-rank `p50`, `p95`, `p99`, and `max` from a non-empty sample list.
    ///
    /// # Panics
    /// Panics if `samples` is empty.
    pub fn from_samples(mut samples: Vec<Duration>) -> Self {
        assert!(!samples.is_empty(), "samples must not be empty");
        samples.sort_unstable();
        let len = samples.len();
        Self {
            p50: percentile(&samples, 0.50),
            p95: percentile(&samples, 0.95),
            p99: percentile(&samples, 0.99),
            max: samples[len - 1],
            sample_count: len,
        }
    }
}

fn percentile(sorted: &[Duration], p: f64) -> Duration {
    let len = sorted.len();
    let rank = ((len as f64) * p).ceil() as usize;
    let idx = rank.saturating_sub(1).min(len - 1);
    sorted[idx]
}

/// Summary statistics for the number of bursts actively burning at each ping send.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BurningSampleStats {
    pub sample_count: usize,
    pub nonzero_samples: usize,
    pub min: usize,
    pub mean: f64,
}

impl BurningSampleStats {
    /// Compute count, non-zero count, minimum, and arithmetic mean from samples.
    ///
    /// # Panics
    /// Panics if `samples` is empty.
    pub fn from_samples(samples: &[usize]) -> Self {
        assert!(!samples.is_empty(), "burning samples must not be empty");
        let sample_count = samples.len();
        let mut nonzero_samples = 0usize;
        let mut min = usize::MAX;
        let mut sum = 0usize;
        for &v in samples {
            if v > 0 {
                nonzero_samples += 1;
            }
            if v < min {
                min = v;
            }
            sum += v;
        }
        Self {
            sample_count,
            nonzero_samples,
            min,
            mean: (sum as f64) / (sample_count as f64),
        }
    }
}

/// Three-part breakdown of each ping alongside full round-trip latency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PingBreakdownStats {
    /// Full round-trip: `resumed_at - sent_at` (used for the five prompt assertions).
    pub rtt: LatencyStats,
    /// Sleep overshoot: `(woke_at - sleep_start).saturating_sub(ping_interval)`.
    pub timer_lateness: LatencyStats,
    /// Mailbox wait + actor handling: `actor_reply_instant - sent_at`.
    pub send_to_reply: LatencyStats,
    /// Wake-up / caller resume delay: `resumed_at - actor_reply_instant`.
    pub reply_to_resumed: LatencyStats,
}

/// Complete measurement record returned by [`run_load_scenario`].
#[derive(Debug, Clone)]
pub struct ScenarioReport {
    pub mode: ComputeMode,
    pub concurrency: usize,
    pub probe_placement: ProbePlacement,
    /// Full round-trip stats (alias of `breakdown.rtt` for ergonomic assertions).
    pub stats: LatencyStats,
    pub breakdown: PingBreakdownStats,
    pub warmup_wall_time: Duration,
    pub probe_wall_time: Duration,
    pub drain_wall_time: Duration,
    pub total_compute_wall_time: Duration,
    pub bursts_completed: usize,
    pub burning_at_send: BurningSampleStats,
    pub peak_concurrent_bursts: usize,
    pub distinct_compute_threads: usize,
}

/// Host/container environment summary printed at the top of benchmark output.
#[derive(Debug, Clone)]
pub struct MachineInfo {
    pub os: String,
    pub arch: String,
    pub cpu_model: String,
    pub available_parallelism: usize,
    pub container_status: String,
}

impl MachineInfo {
    pub fn detect() -> Self {
        let os = detect_os();
        let arch = std::env::consts::ARCH.to_string();
        let cpu_model = detect_cpu_model();
        let available_parallelism = thread::available_parallelism()
            .map(std::num::NonZeroUsize::get)
            .unwrap_or(0);
        let container_status = detect_container_status();
        Self {
            os,
            arch,
            cpu_model,
            available_parallelism,
            container_status,
        }
    }
}

impl fmt::Display for MachineInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Machine: os=\"{}\" arch={} cpu=\"{}\" available_parallelism={} container={}",
            self.os, self.arch, self.cpu_model, self.available_parallelism, self.container_status
        )
    }
}

fn detect_os() -> String {
    #[cfg(target_os = "linux")]
    {
        let pretty = std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|contents| {
                contents.lines().find_map(|line| {
                    line.strip_prefix("PRETTY_NAME=")
                        .map(|v| v.trim_matches('"').to_string())
                })
            });
        let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .ok()
            .map(|s| s.trim().to_string());
        match (pretty, kernel) {
            (Some(p), Some(k)) => format!("{p} (Linux {k})"),
            (Some(p), None) => p,
            (None, Some(k)) => format!("Linux {k}"),
            (None, None) => std::env::consts::OS.to_string(),
        }
    }
    #[cfg(target_os = "macos")]
    {
        let version = std::process::Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
        match version {
            Some(v) if !v.is_empty() => format!("macOS {v}"),
            _ => std::env::consts::OS.to_string(),
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        std::env::consts::OS.to_string()
    }
}

fn detect_cpu_model() -> String {
    #[cfg(target_os = "linux")]
    {
        if let Ok(cpuinfo) = std::fs::read_to_string("/proc/cpuinfo") {
            for line in cpuinfo.lines() {
                if let Some(rest) = line.strip_prefix("model name")
                    && let Some((_, value)) = rest.split_once(':')
                {
                    let trimmed = value.trim();
                    if !trimmed.is_empty() {
                        return trimmed.to_string();
                    }
                }
            }
        }
        "unknown".to_string()
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("sysctl")
            .args(["-n", "machdep.cpu.brand_string"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "unknown".to_string())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        "unknown".to_string()
    }
}

fn detect_container_status() -> String {
    #[cfg(target_os = "linux")]
    {
        if std::path::Path::new("/.dockerenv").exists() {
            return "true (/.dockerenv)".to_string();
        }
        if std::path::Path::new("/run/.containerenv").exists() {
            return "true (/run/.containerenv)".to_string();
        }
        if let Ok(cgroup) = std::fs::read_to_string("/proc/1/cgroup") {
            let lower = cgroup.to_ascii_lowercase();
            let markers = ["docker", "kubepods", "containerd", "podman", "lxc"];
            if let Some(marker) = markers.into_iter().find(|m| lower.contains(m)) {
                return format!("true (cgroup:{marker})");
            }
        }
        if let Ok(output) = std::process::Command::new("systemd-detect-virt").output()
            && output.status.success()
        {
            let virt = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !virt.is_empty() && virt != "none" {
                return format!("false (virt:{virt})");
            }
        }
        "false".to_string()
    }
    #[cfg(not(target_os = "linux"))]
    {
        "false".to_string()
    }
}

/// Deterministic synchronous CPU burn function.
///
/// Spins performing non-trivial splitmix64-style mixing with `std::hint::black_box`
/// until `target_ms` wall-clock milliseconds have elapsed, preventing the compiler
/// from optimizing the loop away in either debug or `--release` builds.
pub fn burn_cpu_ms(target_ms: u64) -> u64 {
    let start = Instant::now();
    let target = Duration::from_millis(target_ms);
    let mut state: u64 = black_box(0x9e37_79b9_7f4a_7c15);

    while start.elapsed() < target {
        // Run a small batch of ALU operations between clock reads so the burst
        // spends its time doing genuine CPU work rather than clock syscalls.
        for _ in 0..1024 {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            state = black_box(z ^ (z >> 31));
        }
    }

    black_box(state)
}

/// Lightweight Tokio actor whose mailbox latency measures scheduler responsiveness.
///
/// Listens on a `tokio::sync::mpsc::Receiver<oneshot::Sender<Instant>>` and replies
/// immediately with `Instant::now()` with zero blocking work.
pub struct HeartbeatActor {
    rx: mpsc::Receiver<oneshot::Sender<Instant>>,
}

impl HeartbeatActor {
    pub fn new(rx: mpsc::Receiver<oneshot::Sender<Instant>>) -> Self {
        Self { rx }
    }

    pub async fn run(mut self) {
        while let Some(reply_tx) = self.rx.recv().await {
            let _ = reply_tx.send(Instant::now());
        }
    }
}

struct ActiveBurstGuard {
    counter: Arc<AtomicUsize>,
}

impl ActiveBurstGuard {
    fn enter(counter: &Arc<AtomicUsize>, peak: &AtomicUsize) -> Self {
        let now_active = counter.fetch_add(1, Ordering::AcqRel) + 1;
        peak.fetch_max(now_active, Ordering::AcqRel);
        Self {
            counter: Arc::clone(counter),
        }
    }
}

impl Drop for ActiveBurstGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::AcqRel);
    }
}

struct RemainingTasksGuard {
    counter: Arc<AtomicUsize>,
}

impl RemainingTasksGuard {
    fn new(counter: Arc<AtomicUsize>) -> Self {
        Self { counter }
    }
}

impl Drop for RemainingTasksGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::AcqRel);
    }
}

fn record_thread_id(thread_ids: &Mutex<HashSet<ThreadId>>) {
    let tid = thread::current().id();
    let mut guard = thread_ids.lock().expect("thread_ids mutex poisoned");
    guard.insert(tid);
}

struct ProbeOutcome {
    breakdown: PingBreakdownStats,
    probe_wall_time: Duration,
    burning_at_send: BurningSampleStats,
}

async fn run_one_ping(
    ping_tx: &mpsc::Sender<oneshot::Sender<Instant>>,
    ping_interval: Duration,
    active_bursts: &AtomicUsize,
) -> (Duration, Duration, Duration, Duration, usize) {
    let sleep_start = Instant::now();
    tokio::time::sleep(ping_interval).await;
    let woke_at = Instant::now();
    let timer_lateness = woke_at
        .saturating_duration_since(sleep_start)
        .saturating_sub(ping_interval);

    let (reply_tx, reply_rx) = oneshot::channel();
    let sent_at = Instant::now();
    let burning_at_send = active_bursts.load(Ordering::Acquire);
    ping_tx
        .send(reply_tx)
        .await
        .expect("heartbeat actor channel closed prematurely");
    let replied_at = reply_rx
        .await
        .expect("heartbeat actor dropped reply channel");
    let resumed_at = Instant::now();

    let rtt = resumed_at.saturating_duration_since(sent_at);
    let send_to_reply = replied_at.saturating_duration_since(sent_at);
    let reply_to_resumed = resumed_at.saturating_duration_since(replied_at);

    (
        rtt,
        timer_lateness,
        send_to_reply,
        reply_to_resumed,
        burning_at_send,
    )
}

async fn run_heartbeat_probe(
    ping_tx: mpsc::Sender<oneshot::Sender<Instant>>,
    ping_count: usize,
    ping_interval: Duration,
    active_bursts: Arc<AtomicUsize>,
) -> ProbeOutcome {
    let probe_start = Instant::now();
    let mut rtts = Vec::with_capacity(ping_count);
    let mut timer_latenesses = Vec::with_capacity(ping_count);
    let mut send_to_replies = Vec::with_capacity(ping_count);
    let mut reply_to_resumeds = Vec::with_capacity(ping_count);
    let mut burning_samples = Vec::with_capacity(ping_count);

    for _ in 0..ping_count {
        let (rtt, late, send_to_reply, reply_to_resumed, burning) =
            run_one_ping(&ping_tx, ping_interval, &active_bursts).await;
        rtts.push(rtt);
        timer_latenesses.push(late);
        send_to_replies.push(send_to_reply);
        reply_to_resumeds.push(reply_to_resumed);
        burning_samples.push(burning);
    }

    let probe_wall_time = probe_start.elapsed();
    ProbeOutcome {
        breakdown: PingBreakdownStats {
            rtt: LatencyStats::from_samples(rtts),
            timer_lateness: LatencyStats::from_samples(timer_latenesses),
            send_to_reply: LatencyStats::from_samples(send_to_replies),
            reply_to_resumed: LatencyStats::from_samples(reply_to_resumeds),
        },
        probe_wall_time,
        burning_at_send: BurningSampleStats::from_samples(&burning_samples),
    }
}

async fn run_heartbeat_probe_until_done(
    ping_tx: mpsc::Sender<oneshot::Sender<Instant>>,
    ping_interval: Duration,
    active_bursts: Arc<AtomicUsize>,
    remaining_tasks: Arc<AtomicUsize>,
) -> ProbeOutcome {
    let probe_start = Instant::now();
    let mut rtts = Vec::new();
    let mut timer_latenesses = Vec::new();
    let mut send_to_replies = Vec::new();
    let mut reply_to_resumeds = Vec::new();
    let mut burning_samples = Vec::new();

    while remaining_tasks.load(Ordering::Acquire) > 0 {
        let (rtt, late, send_to_reply, reply_to_resumed, burning) =
            run_one_ping(&ping_tx, ping_interval, &active_bursts).await;
        rtts.push(rtt);
        timer_latenesses.push(late);
        send_to_replies.push(send_to_reply);
        reply_to_resumeds.push(reply_to_resumed);
        burning_samples.push(burning);
    }

    let probe_wall_time = probe_start.elapsed();
    ProbeOutcome {
        breakdown: PingBreakdownStats {
            rtt: LatencyStats::from_samples(rtts),
            timer_lateness: LatencyStats::from_samples(timer_latenesses),
            send_to_reply: LatencyStats::from_samples(send_to_replies),
            reply_to_resumed: LatencyStats::from_samples(reply_to_resumeds),
        },
        probe_wall_time,
        burning_at_send: BurningSampleStats::from_samples(&burning_samples),
    }
}

fn warmup_target(mode: ComputeMode, concurrency: usize) -> usize {
    match mode {
        ComputeMode::Idle => 0,
        ComputeMode::InlineTokio => concurrency.min(TOKIO_WORKER_THREADS),
        ComputeMode::SpawnBlocking => concurrency.min(DEFAULT_CONCURRENCY),
        ComputeMode::SpawnBlockingSem2 => concurrency.min(SEMAPHORE_PERMITS),
        ComputeMode::RayonOneshot => concurrency.min(RAYON_POOL_THREADS),
    }
}

fn wait_for_warmup(
    mode: ComputeMode,
    concurrency: usize,
    active_bursts: &AtomicUsize,
    target_in_flight: usize,
) {
    if target_in_flight == 0 {
        return;
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let observed = active_bursts.load(Ordering::Acquire);
        if observed >= target_in_flight {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "warm-up timed out for {mode} (concurrency={concurrency}): observed {observed} burning bursts, expected at least {target_in_flight}"
        );
        thread::sleep(Duration::from_millis(1));
    }
}

fn execute_burst(
    active_bursts: &Arc<AtomicUsize>,
    peak_active_bursts: &AtomicUsize,
    thread_ids: &Mutex<HashSet<ThreadId>>,
) -> u64 {
    // Record thread ID BEFORE entering the burst guard so mutex wait time is never
    // counted as active CPU burning.
    record_thread_id(thread_ids);
    let _burst_guard = ActiveBurstGuard::enter(active_bursts, peak_active_bursts);
    burn_cpu_ms(DEFAULT_BURST_MS)
}

#[derive(Clone)]
struct ComputeContext {
    stop: Arc<AtomicBool>,
    active_bursts: Arc<AtomicUsize>,
    peak_active_bursts: Arc<AtomicUsize>,
    bursts_completed: Arc<AtomicUsize>,
    thread_ids: Arc<Mutex<HashSet<ThreadId>>>,
    rayon_pool: Option<Arc<rayon::ThreadPool>>,
    semaphore: Option<Arc<Semaphore>>,
}

async fn run_compute_worker(mode: ComputeMode, ctx: ComputeContext) {
    while !ctx.stop.load(Ordering::Acquire) {
        match mode {
            ComputeMode::Idle => return,
            ComputeMode::InlineTokio => {
                let acc =
                    execute_burst(&ctx.active_bursts, &ctx.peak_active_bursts, &ctx.thread_ids);
                black_box(acc);
                ctx.bursts_completed.fetch_add(1, Ordering::Relaxed);
                // Yield between 40ms bursts (zero `.await` inside each burst).
                tokio::task::yield_now().await;
            }
            ComputeMode::SpawnBlocking => {
                let active_bursts = Arc::clone(&ctx.active_bursts);
                let peak_active_bursts = Arc::clone(&ctx.peak_active_bursts);
                let thread_ids = Arc::clone(&ctx.thread_ids);
                let acc = tokio::task::spawn_blocking(move || {
                    execute_burst(&active_bursts, &peak_active_bursts, &thread_ids)
                })
                .await
                .expect("spawn_blocking task panicked");
                black_box(acc);
                ctx.bursts_completed.fetch_add(1, Ordering::Relaxed);
            }
            ComputeMode::SpawnBlockingSem2 => {
                let sem = ctx
                    .semaphore
                    .as_ref()
                    .expect("semaphore must exist for SpawnBlockingSem2");
                let permit = Arc::clone(sem)
                    .acquire_owned()
                    .await
                    .expect("semaphore closed unexpectedly");
                if ctx.stop.load(Ordering::Acquire) {
                    drop(permit);
                    break;
                }
                let active_bursts = Arc::clone(&ctx.active_bursts);
                let peak_active_bursts = Arc::clone(&ctx.peak_active_bursts);
                let thread_ids = Arc::clone(&ctx.thread_ids);
                let acc = tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    execute_burst(&active_bursts, &peak_active_bursts, &thread_ids)
                })
                .await
                .expect("spawn_blocking task panicked");
                black_box(acc);
                ctx.bursts_completed.fetch_add(1, Ordering::Relaxed);
            }
            ComputeMode::RayonOneshot => {
                let pool = ctx
                    .rayon_pool
                    .as_ref()
                    .expect("rayon pool must exist for RayonOneshot");
                let (tx, rx) = oneshot::channel();
                let active_bursts = Arc::clone(&ctx.active_bursts);
                let peak_active_bursts = Arc::clone(&ctx.peak_active_bursts);
                let thread_ids = Arc::clone(&ctx.thread_ids);
                pool.spawn(move || {
                    let res = execute_burst(&active_bursts, &peak_active_bursts, &thread_ids);
                    let _ = tx.send(res);
                });
                let acc = rx.await.expect("rayon worker dropped oneshot sender");
                black_box(acc);
                ctx.bursts_completed.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// Run a single starvation/offload scenario with the prompt's default parameters
/// (8 concurrent compute tasks, 40 ms bursts, 100 pings spaced 5 ms apart, 2 Tokio
/// workers, probe on the `block_on` thread).
pub fn run_load_scenario(mode: ComputeMode) -> ScenarioReport {
    let concurrency = if mode == ComputeMode::Idle {
        0
    } else {
        DEFAULT_CONCURRENCY
    };
    run_load_scenario_with_options(mode, concurrency, ProbePlacement::BlockOnThread)
}

/// Run a scenario with explicit compute concurrency and probe placement.
pub fn run_load_scenario_with_options(
    mode: ComputeMode,
    concurrency: usize,
    probe_placement: ProbePlacement,
) -> ScenarioReport {
    if mode != ComputeMode::Idle {
        assert!(concurrency > 0, "concurrency must be positive for {mode}");
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(TOKIO_WORKER_THREADS)
        .enable_all()
        .build()
        .expect("failed to build dedicated 2-worker tokio runtime");

    let rayon_pool = match mode {
        ComputeMode::RayonOneshot => Some(Arc::new(
            rayon::ThreadPoolBuilder::new()
                .num_threads(RAYON_POOL_THREADS)
                .build()
                .expect("failed to build 2-thread rayon pool"),
        )),
        _ => None,
    };

    let semaphore = match mode {
        ComputeMode::SpawnBlockingSem2 => Some(Arc::new(Semaphore::new(SEMAPHORE_PERMITS))),
        _ => None,
    };

    rt.block_on(async move {
        let (ping_tx, ping_rx) = mpsc::channel::<oneshot::Sender<Instant>>(64);
        let actor_handle = tokio::spawn(HeartbeatActor::new(ping_rx).run());

        let ctx = ComputeContext {
            stop: Arc::new(AtomicBool::new(false)),
            active_bursts: Arc::new(AtomicUsize::new(0)),
            peak_active_bursts: Arc::new(AtomicUsize::new(0)),
            bursts_completed: Arc::new(AtomicUsize::new(0)),
            thread_ids: Arc::new(Mutex::new(HashSet::<ThreadId>::new())),
            rayon_pool,
            semaphore,
        };

        let effective_concurrency = if mode == ComputeMode::Idle {
            0
        } else {
            concurrency
        };
        let compute_start = Instant::now();
        let mut compute_handles = Vec::with_capacity(effective_concurrency);

        for _ in 0..effective_concurrency {
            let worker_ctx = ctx.clone();
            compute_handles.push(tokio::spawn(run_compute_worker(mode, worker_ctx)));
        }

        let target_in_flight = warmup_target(mode, effective_concurrency);
        wait_for_warmup(
            mode,
            effective_concurrency,
            &ctx.active_bursts,
            target_in_flight,
        );
        let warmup_wall_time = if effective_concurrency == 0 {
            Duration::ZERO
        } else {
            compute_start.elapsed()
        };

        let probe = match probe_placement {
            ProbePlacement::BlockOnThread => {
                run_heartbeat_probe(
                    ping_tx.clone(),
                    DEFAULT_PING_COUNT,
                    DEFAULT_PING_INTERVAL,
                    Arc::clone(&ctx.active_bursts),
                )
                .await
            }
            ProbePlacement::SpawnedOnWorkers => tokio::spawn(run_heartbeat_probe(
                ping_tx.clone(),
                DEFAULT_PING_COUNT,
                DEFAULT_PING_INTERVAL,
                Arc::clone(&ctx.active_bursts),
            ))
            .await
            .expect("spawned heartbeat probe panicked"),
        };

        let drain_start = Instant::now();
        ctx.stop.store(true, Ordering::Release);
        for handle in compute_handles {
            handle.await.expect("compute task panicked");
        }
        let drain_wall_time = if effective_concurrency == 0 {
            Duration::ZERO
        } else {
            drain_start.elapsed()
        };
        let total_compute_wall_time = if effective_concurrency == 0 {
            Duration::ZERO
        } else {
            compute_start.elapsed()
        };

        drop(ping_tx);
        actor_handle.await.expect("heartbeat actor panicked");

        let distinct_compute_threads = ctx
            .thread_ids
            .lock()
            .expect("thread_ids mutex poisoned")
            .len();

        ScenarioReport {
            mode,
            concurrency: effective_concurrency,
            probe_placement,
            stats: probe.breakdown.rtt,
            breakdown: probe.breakdown,
            warmup_wall_time,
            probe_wall_time: probe.probe_wall_time,
            drain_wall_time,
            total_compute_wall_time,
            bursts_completed: ctx.bursts_completed.load(Ordering::Relaxed),
            burning_at_send: probe.burning_at_send,
            peak_concurrent_bursts: ctx.peak_active_bursts.load(Ordering::Acquire),
            distinct_compute_threads,
        }
    })
}

/// Run the literal unyielding inline workload: `concurrency` tasks, each executing
/// `bursts_per_task` back-to-back `burn_cpu_ms(40)` bursts with zero `.await` between
/// them, while the probe on `block_on` pings every 5 ms until all compute tasks end.
pub fn run_unyielding_inline_scenario(
    concurrency: usize,
    bursts_per_task: usize,
) -> ScenarioReport {
    assert!(concurrency > 0, "concurrency must be positive");
    assert!(bursts_per_task > 0, "bursts_per_task must be positive");

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(TOKIO_WORKER_THREADS)
        .enable_all()
        .build()
        .expect("failed to build dedicated 2-worker tokio runtime");

    rt.block_on(async move {
        let (ping_tx, ping_rx) = mpsc::channel::<oneshot::Sender<Instant>>(64);
        let actor_handle = tokio::spawn(HeartbeatActor::new(ping_rx).run());

        let remaining_tasks = Arc::new(AtomicUsize::new(concurrency));
        let active_bursts = Arc::new(AtomicUsize::new(0));
        let peak_active_bursts = Arc::new(AtomicUsize::new(0));
        let bursts_completed = Arc::new(AtomicUsize::new(0));
        let thread_ids = Arc::new(Mutex::new(HashSet::<ThreadId>::new()));

        let compute_start = Instant::now();
        let mut compute_handles = Vec::with_capacity(concurrency);

        for _ in 0..concurrency {
            let remaining_tasks = Arc::clone(&remaining_tasks);
            let active_bursts = Arc::clone(&active_bursts);
            let peak_active_bursts = Arc::clone(&peak_active_bursts);
            let bursts_completed = Arc::clone(&bursts_completed);
            let thread_ids = Arc::clone(&thread_ids);

            compute_handles.push(tokio::spawn(async move {
                let _done_guard = RemainingTasksGuard::new(remaining_tasks);
                for _ in 0..bursts_per_task {
                    let acc = execute_burst(&active_bursts, &peak_active_bursts, &thread_ids);
                    black_box(acc);
                    bursts_completed.fetch_add(1, Ordering::Relaxed);
                }
            }));
        }

        let target_in_flight = concurrency.min(TOKIO_WORKER_THREADS);
        wait_for_warmup(
            ComputeMode::InlineTokio,
            concurrency,
            &active_bursts,
            target_in_flight,
        );
        let warmup_wall_time = compute_start.elapsed();

        let probe = run_heartbeat_probe_until_done(
            ping_tx.clone(),
            DEFAULT_PING_INTERVAL,
            Arc::clone(&active_bursts),
            Arc::clone(&remaining_tasks),
        )
        .await;

        let drain_start = Instant::now();
        for handle in compute_handles {
            handle.await.expect("compute task panicked");
        }
        let drain_wall_time = drain_start.elapsed();
        let total_compute_wall_time = compute_start.elapsed();

        drop(ping_tx);
        actor_handle.await.expect("heartbeat actor panicked");

        let distinct_compute_threads = thread_ids.lock().expect("thread_ids mutex poisoned").len();

        ScenarioReport {
            mode: ComputeMode::InlineTokio,
            concurrency,
            probe_placement: ProbePlacement::BlockOnThread,
            stats: probe.breakdown.rtt,
            breakdown: probe.breakdown,
            warmup_wall_time,
            probe_wall_time: probe.probe_wall_time,
            drain_wall_time,
            total_compute_wall_time,
            bursts_completed: bursts_completed.load(Ordering::Relaxed),
            burning_at_send: probe.burning_at_send,
            peak_concurrent_bursts: peak_active_bursts.load(Ordering::Acquire),
            distinct_compute_threads,
        }
    })
}

/// Format a `Duration` in milliseconds with two decimal places.
pub fn fmt_ms(d: Duration) -> String {
    format!("{:.2} ms", d.as_secs_f64() * 1_000.0)
}

fn fmt_triplet(stats: LatencyStats) -> String {
    format!(
        "{:.2} / {:.2} / {:.2}",
        stats.p50.as_secs_f64() * 1_000.0,
        stats.p99.as_secs_f64() * 1_000.0,
        stats.max.as_secs_f64() * 1_000.0,
    )
}

/// Print the prompt's comparison table plus the three-part latency split and load diagnostics.
pub fn print_comparison_table(reports: &[ScenarioReport]) {
    println!();
    println!(
        "{:<16} | {:>13} | {:>13} | {:>13} | {:>13} | {:>23}",
        "Mode",
        "Heartbeat p50",
        "Heartbeat p95",
        "Heartbeat p99",
        "Heartbeat Max",
        "Total Compute Wall Time"
    );
    println!("{}", "-".repeat(106));
    for r in reports {
        println!(
            "{:<16} | {:>13} | {:>13} | {:>13} | {:>13} | {:>23}",
            r.mode.to_string(),
            fmt_ms(r.stats.p50),
            fmt_ms(r.stats.p95),
            fmt_ms(r.stats.p99),
            fmt_ms(r.stats.max),
            fmt_ms(r.total_compute_wall_time),
        );
    }

    println!();
    println!(
        "{:<16} | {:>5} | {:>26} | {:>26} | {:>26}",
        "Mode",
        "Pings",
        "Timer Late p50/p99/max ms",
        "Send->Reply p50/p99/max ms",
        "Reply->Res p50/p99/max ms"
    );
    println!("{}", "-".repeat(111));
    for r in reports {
        println!(
            "{:<16} | {:>5} | {:>26} | {:>26} | {:>26}",
            r.mode.to_string(),
            r.stats.sample_count,
            fmt_triplet(r.breakdown.timer_lateness),
            fmt_triplet(r.breakdown.send_to_reply),
            fmt_triplet(r.breakdown.reply_to_resumed),
        );
    }

    println!();
    println!(
        "{:<16} | {:>4} | {:>10} | {:>12} | {:>11} | {:>6} | {:>17} | {:>12} | {:>8}",
        "Mode",
        "Conc",
        "Warmup",
        "Probe Wall",
        "Drain Wall",
        "Bursts",
        "Burn@Send min/avg",
        "Burn>0/Pings",
        "Peak/Thr"
    );
    println!("{}", "-".repeat(120));
    for r in reports {
        let burn_min_avg = format!("{} / {:.2}", r.burning_at_send.min, r.burning_at_send.mean);
        let burn_nonzero = format!(
            "{}/{}",
            r.burning_at_send.nonzero_samples, r.burning_at_send.sample_count
        );
        let peak_thr = format!(
            "{} / {}",
            r.peak_concurrent_bursts, r.distinct_compute_threads
        );
        println!(
            "{:<16} | {:>4} | {:>10} | {:>12} | {:>11} | {:>6} | {:>17} | {:>12} | {:>8}",
            r.mode.to_string(),
            r.concurrency,
            fmt_ms(r.warmup_wall_time),
            fmt_ms(r.probe_wall_time),
            fmt_ms(r.drain_wall_time),
            r.bursts_completed,
            burn_min_avg,
            burn_nonzero,
            peak_thr,
        );
    }
    println!();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latency_stats_percentiles_are_exact() {
        // Pure unit test: zero CPU burn.
        let samples: Vec<Duration> = (1..=100).rev().map(Duration::from_millis).collect();
        let stats = LatencyStats::from_samples(samples);
        assert_eq!(stats.sample_count, 100);
        assert_eq!(stats.p50, Duration::from_millis(50));
        assert_eq!(stats.p95, Duration::from_millis(95));
        assert_eq!(stats.p99, Duration::from_millis(99));
        assert_eq!(stats.max, Duration::from_millis(100));
    }

    #[test]
    fn burning_sample_stats_are_exact() {
        // Pure unit test: zero CPU burn.
        let stats = BurningSampleStats::from_samples(&[0, 2, 2, 4]);
        assert_eq!(stats.sample_count, 4);
        assert_eq!(stats.nonzero_samples, 3);
        assert_eq!(stats.min, 0);
        assert!((stats.mean - 2.0).abs() < f64::EPSILON);
    }

    static BENCHMARK_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn benchmark_starvation_vs_spawn_blocking_vs_rayon() {
        let _guard = BENCHMARK_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let machine = MachineInfo::detect();
        println!("{machine}");
        println!(
            "Config: tokio_workers={TOKIO_WORKER_THREADS}, concurrency={DEFAULT_CONCURRENCY}, burst_ms={DEFAULT_BURST_MS}, pings={DEFAULT_PING_COUNT}, ping_interval_ms={}, rayon_threads={RAYON_POOL_THREADS}, probe_location={}",
            DEFAULT_PING_INTERVAL.as_millis(),
            ProbePlacement::BlockOnThread
        );

        // Run all modes sequentially inside one test so cargo's default parallel
        // test runner never runs two CPU-burning scenarios at the same time.
        let idle_report = run_load_scenario(ComputeMode::Idle);
        let inline_report = run_load_scenario(ComputeMode::InlineTokio);
        let spawn_blocking_report = run_load_scenario(ComputeMode::SpawnBlocking);
        let rayon_report = run_load_scenario(ComputeMode::RayonOneshot);

        print_comparison_table(&[
            idle_report,
            inline_report.clone(),
            spawn_blocking_report.clone(),
            rayon_report.clone(),
        ]);

        let inline_stats = inline_report.stats;
        let spawn_blocking_stats = spawn_blocking_report.stats;
        let rayon_stats = rayon_report.stats;

        // Exact assertions required by the prompt (unchanged):
        assert!(
            inline_stats.p99 >= Duration::from_millis(30),
            "expected InlineTokio p99 >= 30ms, got {:?}",
            inline_stats.p99
        );
        assert!(
            spawn_blocking_stats.p99 < Duration::from_millis(15),
            "expected SpawnBlocking p99 < 15ms, got {:?}",
            spawn_blocking_stats.p99
        );
        assert!(
            inline_stats.p99 > spawn_blocking_stats.p99 * 3,
            "expected InlineTokio p99 ({:?}) > 3 * SpawnBlocking p99 ({:?})",
            inline_stats.p99,
            spawn_blocking_stats.p99
        );
        assert!(
            rayon_stats.p99 < Duration::from_millis(15),
            "expected RayonOneshot p99 < 15ms, got {:?}",
            rayon_stats.p99
        );
        assert!(
            inline_stats.p99 > rayon_stats.p99 * 3,
            "expected InlineTokio p99 ({:?}) > 3 * RayonOneshot p99 ({:?})",
            inline_stats.p99,
            rayon_stats.p99
        );
    }

    #[test]
    #[ignore = "non-default 256-burst oversubscription & semaphore measurement (run with --ignored --nocapture)"]
    fn benchmark_256_bursts_spawn_blocking_vs_rayon() {
        let _guard = BENCHMARK_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        const HIGH_CONCURRENCY: usize = 256;
        let machine = MachineInfo::detect();
        println!("{machine}");
        println!(
            "Config (256-burst oversubscription): tokio_workers={TOKIO_WORKER_THREADS}, concurrency={HIGH_CONCURRENCY}, burst_ms={DEFAULT_BURST_MS}, pings={DEFAULT_PING_COUNT}, ping_interval_ms={}, semaphore_permits={SEMAPHORE_PERMITS}, rayon_threads={RAYON_POOL_THREADS}, probe_location={}",
            DEFAULT_PING_INTERVAL.as_millis(),
            ProbePlacement::BlockOnThread
        );

        let spawn_blocking_report = run_load_scenario_with_options(
            ComputeMode::SpawnBlocking,
            HIGH_CONCURRENCY,
            ProbePlacement::BlockOnThread,
        );
        let semaphore_report = run_load_scenario_with_options(
            ComputeMode::SpawnBlockingSem2,
            HIGH_CONCURRENCY,
            ProbePlacement::BlockOnThread,
        );
        let rayon_report = run_load_scenario_with_options(
            ComputeMode::RayonOneshot,
            HIGH_CONCURRENCY,
            ProbePlacement::BlockOnThread,
        );

        print_comparison_table(&[spawn_blocking_report, semaphore_report, rayon_report]);
    }

    #[test]
    #[ignore = "non-default spawned-probe measurement (run with --ignored --nocapture)"]
    fn benchmark_spawned_probe_all_modes() {
        let _guard = BENCHMARK_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let machine = MachineInfo::detect();
        println!("{machine}");
        println!(
            "Config (spawned probe): tokio_workers={TOKIO_WORKER_THREADS}, concurrency={DEFAULT_CONCURRENCY}, burst_ms={DEFAULT_BURST_MS}, pings={DEFAULT_PING_COUNT}, ping_interval_ms={}, rayon_threads={RAYON_POOL_THREADS}, probe_location={}",
            DEFAULT_PING_INTERVAL.as_millis(),
            ProbePlacement::SpawnedOnWorkers
        );

        let idle_report =
            run_load_scenario_with_options(ComputeMode::Idle, 0, ProbePlacement::SpawnedOnWorkers);
        let inline_report = run_load_scenario_with_options(
            ComputeMode::InlineTokio,
            DEFAULT_CONCURRENCY,
            ProbePlacement::SpawnedOnWorkers,
        );
        let spawn_blocking_report = run_load_scenario_with_options(
            ComputeMode::SpawnBlocking,
            DEFAULT_CONCURRENCY,
            ProbePlacement::SpawnedOnWorkers,
        );
        let rayon_report = run_load_scenario_with_options(
            ComputeMode::RayonOneshot,
            DEFAULT_CONCURRENCY,
            ProbePlacement::SpawnedOnWorkers,
        );

        print_comparison_table(&[
            idle_report,
            inline_report,
            spawn_blocking_report,
            rayon_report,
        ]);
    }

    #[test]
    #[ignore = "non-default unyielding 8x5 finite inline bursts measurement (run with --ignored --nocapture)"]
    fn benchmark_unyielding_inline_finite_bursts() {
        let _guard = BENCHMARK_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let machine = MachineInfo::detect();
        println!("{machine}");
        println!(
            "Config (unyielding finite inline): tokio_workers={TOKIO_WORKER_THREADS}, concurrency={DEFAULT_CONCURRENCY}, bursts_per_task={UNYIELDING_BURSTS_PER_TASK}, burst_ms={DEFAULT_BURST_MS}, ping_interval_ms={}, probe_location={}",
            DEFAULT_PING_INTERVAL.as_millis(),
            ProbePlacement::BlockOnThread
        );

        let report =
            run_unyielding_inline_scenario(DEFAULT_CONCURRENCY, UNYIELDING_BURSTS_PER_TASK);
        print_comparison_table(&[report]);
    }
}
