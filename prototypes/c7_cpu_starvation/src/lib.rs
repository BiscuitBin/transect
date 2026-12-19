//! Prototype c7: Measuring Tokio cooperative starvation under synchronous CPU load
//! and comparing `spawn_blocking` vs. a bounded `rayon::ThreadPool` + `oneshot` bridge.

use std::collections::HashSet;
use std::fmt;
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use tokio::sync::{mpsc, oneshot};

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

/// Compute dispatch strategy under test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComputeMode {
    /// Run `burn_cpu_ms` directly inside async tasks on the Tokio worker threads.
    InlineTokio,
    /// Offload each `burn_cpu_ms` burst via `tokio::task::spawn_blocking`.
    SpawnBlocking,
    /// Offload each `burn_cpu_ms` burst to a fixed 2-thread `rayon::ThreadPool`
    /// and await completion via `tokio::sync::oneshot`.
    RayonOneshot,
}

impl fmt::Display for ComputeMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InlineTokio => write!(f, "InlineTokio"),
            Self::SpawnBlocking => write!(f, "SpawnBlocking"),
            Self::RayonOneshot => write!(f, "RayonOneshot"),
        }
    }
}

/// Summary latency statistics computed from sorted ping round-trip samples.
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

/// Complete measurement record returned by [`run_load_scenario`].
#[derive(Debug, Clone)]
pub struct ScenarioReport {
    pub mode: ComputeMode,
    pub concurrency: usize,
    pub stats: LatencyStats,
    pub probe_wall_time: Duration,
    pub total_compute_wall_time: Duration,
    pub bursts_completed: usize,
    pub pings_while_compute_running: usize,
    pub pings_with_burst_in_flight: usize,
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
            for marker in ["docker", "kubepods", "containerd", "podman", "lxc"] {
                if lower.contains(marker) {
                    return format!("true (cgroup:{marker})");
                }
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
    fn enter(counter: &Arc<AtomicUsize>) -> Self {
        counter.fetch_add(1, Ordering::AcqRel);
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

struct ActiveTaskGuard {
    counter: Arc<AtomicUsize>,
}

impl ActiveTaskGuard {
    fn new(counter: Arc<AtomicUsize>) -> Self {
        Self { counter }
    }
}

impl Drop for ActiveTaskGuard {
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
    stats: LatencyStats,
    probe_wall_time: Duration,
    pings_while_compute_running: usize,
    pings_with_burst_in_flight: usize,
}

async fn run_heartbeat_probe(
    ping_tx: &mpsc::Sender<oneshot::Sender<Instant>>,
    ping_count: usize,
    ping_interval: Duration,
    active_tasks: &AtomicUsize,
    active_bursts: &AtomicUsize,
) -> ProbeOutcome {
    let probe_start = Instant::now();
    let mut samples = Vec::with_capacity(ping_count);
    let mut pings_while_compute_running = 0usize;
    let mut pings_with_burst_in_flight = 0usize;

    for _ in 0..ping_count {
        tokio::time::sleep(ping_interval).await;
        let (reply_tx, reply_rx) = oneshot::channel();
        let sent_at = Instant::now();
        ping_tx
            .send(reply_tx)
            .await
            .expect("heartbeat actor channel closed prematurely");
        let _reply_instant = reply_rx
            .await
            .expect("heartbeat actor dropped reply channel");
        let rtt = sent_at.elapsed();

        if active_tasks.load(Ordering::Acquire) > 0 {
            pings_while_compute_running += 1;
        }
        if active_bursts.load(Ordering::Acquire) > 0 {
            pings_with_burst_in_flight += 1;
        }
        samples.push(rtt);
    }

    let probe_wall_time = probe_start.elapsed();
    ProbeOutcome {
        stats: LatencyStats::from_samples(samples),
        probe_wall_time,
        pings_while_compute_running,
        pings_with_burst_in_flight,
    }
}

/// Run a single starvation/offload scenario with the prompt's default parameters
/// (8 concurrent compute tasks, 40 ms bursts, 100 pings spaced 5 ms apart, 2 Tokio workers).
pub fn run_load_scenario(mode: ComputeMode) -> ScenarioReport {
    run_load_scenario_with_concurrency(mode, DEFAULT_CONCURRENCY)
}

/// Run a scenario with an explicit compute concurrency level (e.g. 8 for the default
/// comparison, or 256 for the oversubscription comparison).
///
/// The `HeartbeatActor` is spawned onto the 2-worker Tokio pool, while the heartbeat
/// probe itself executes on the `block_on` thread so `sent_at.elapsed()` isolates
/// actor scheduling/mailbox latency on the worker pool rather than double-counting
/// probe wakeup delay.
pub fn run_load_scenario_with_concurrency(mode: ComputeMode, concurrency: usize) -> ScenarioReport {
    assert!(concurrency > 0, "concurrency must be positive");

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
        ComputeMode::InlineTokio | ComputeMode::SpawnBlocking => None,
    };

    rt.block_on(async move {
        let (ping_tx, ping_rx) = mpsc::channel::<oneshot::Sender<Instant>>(64);
        let actor_handle = tokio::spawn(HeartbeatActor::new(ping_rx).run());

        let stop = Arc::new(AtomicBool::new(false));
        let active_tasks = Arc::new(AtomicUsize::new(concurrency));
        let active_bursts = Arc::new(AtomicUsize::new(0));
        let bursts_completed = Arc::new(AtomicUsize::new(0));
        let thread_ids = Arc::new(Mutex::new(HashSet::<ThreadId>::new()));

        let compute_start = Instant::now();
        let mut compute_handles = Vec::with_capacity(concurrency);

        for _ in 0..concurrency {
            let stop = Arc::clone(&stop);
            let active_tasks = Arc::clone(&active_tasks);
            let active_bursts = Arc::clone(&active_bursts);
            let bursts_completed = Arc::clone(&bursts_completed);
            let thread_ids = Arc::clone(&thread_ids);
            let rayon_pool = rayon_pool.clone();

            let handle = tokio::spawn(async move {
                let _task_guard = ActiveTaskGuard::new(active_tasks);
                while !stop.load(Ordering::Acquire) {
                    match mode {
                        ComputeMode::InlineTokio => {
                            let _burst_guard = ActiveBurstGuard::enter(&active_bursts);
                            record_thread_id(&thread_ids);
                            let acc = burn_cpu_ms(DEFAULT_BURST_MS);
                            black_box(acc);
                            drop(_burst_guard);
                            bursts_completed.fetch_add(1, Ordering::Relaxed);
                            // Yield between 40ms bursts so other tasks and the stop flag
                            // can be observed at burst boundaries (zero `.await` inside
                            // the 40ms burst itself).
                            tokio::task::yield_now().await;
                        }
                        ComputeMode::SpawnBlocking => {
                            let active_bursts = Arc::clone(&active_bursts);
                            let thread_ids = Arc::clone(&thread_ids);
                            let acc = tokio::task::spawn_blocking(move || {
                                let _burst_guard = ActiveBurstGuard::enter(&active_bursts);
                                record_thread_id(&thread_ids);
                                burn_cpu_ms(DEFAULT_BURST_MS)
                            })
                            .await
                            .expect("spawn_blocking task panicked");
                            black_box(acc);
                            bursts_completed.fetch_add(1, Ordering::Relaxed);
                        }
                        ComputeMode::RayonOneshot => {
                            let pool = rayon_pool
                                .as_ref()
                                .expect("rayon pool must exist for RayonOneshot");
                            let (tx, rx) = oneshot::channel();
                            let active_bursts = Arc::clone(&active_bursts);
                            let thread_ids = Arc::clone(&thread_ids);
                            pool.spawn(move || {
                                let _burst_guard = ActiveBurstGuard::enter(&active_bursts);
                                record_thread_id(&thread_ids);
                                let res = burn_cpu_ms(DEFAULT_BURST_MS);
                                let _ = tx.send(res);
                            });
                            let acc = rx.await.expect("rayon worker dropped oneshot sender");
                            black_box(acc);
                            bursts_completed.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            });
            compute_handles.push(handle);
        }

        // Wait until compute bursts are actively executing before starting ping #1
        // so every ping observes live CPU contention.
        let target_in_flight = concurrency.min(TOKIO_WORKER_THREADS);
        let warmup_deadline = Instant::now() + Duration::from_secs(5);
        while active_bursts.load(Ordering::Acquire) < target_in_flight
            && Instant::now() < warmup_deadline
        {
            thread::sleep(Duration::from_millis(1));
        }

        let probe = run_heartbeat_probe(
            &ping_tx,
            DEFAULT_PING_COUNT,
            DEFAULT_PING_INTERVAL,
            &active_tasks,
            &active_bursts,
        )
        .await;

        // Signal compute workers to finish after their in-flight burst completes.
        stop.store(true, Ordering::Release);
        for handle in compute_handles {
            handle.await.expect("compute task panicked");
        }
        let total_compute_wall_time = compute_start.elapsed();

        drop(ping_tx);
        actor_handle.await.expect("heartbeat actor panicked");

        let distinct_compute_threads = thread_ids.lock().expect("thread_ids mutex poisoned").len();

        ScenarioReport {
            mode,
            concurrency,
            stats: probe.stats,
            probe_wall_time: probe.probe_wall_time,
            total_compute_wall_time,
            bursts_completed: bursts_completed.load(Ordering::Relaxed),
            pings_while_compute_running: probe.pings_while_compute_running,
            pings_with_burst_in_flight: probe.pings_with_burst_in_flight,
            distinct_compute_threads,
        }
    })
}

/// Format a `Duration` in milliseconds with two decimal places.
pub fn fmt_ms(d: Duration) -> String {
    format!("{:.2} ms", d.as_secs_f64() * 1_000.0)
}

/// Print the prompt's comparison table plus the per-mode diagnostics requested.
pub fn print_comparison_table(reports: &[ScenarioReport]) {
    println!();
    println!(
        "{:<14} | {:>13} | {:>13} | {:>13} | {:>13} | {:>23}",
        "Mode",
        "Heartbeat p50",
        "Heartbeat p95",
        "Heartbeat p99",
        "Heartbeat Max",
        "Total Compute Wall Time"
    );
    println!("{}", "-".repeat(104));
    for r in reports {
        println!(
            "{:<14} | {:>13} | {:>13} | {:>13} | {:>13} | {:>23}",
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
        "{:<14} | {:>11} | {:>15} | {:>16} | {:>26} | {:>16}",
        "Mode",
        "Concurrency",
        "Probe Wall Time",
        "Bursts Completed",
        "Pings During Compute",
        "Distinct Threads"
    );
    println!("{}", "-".repeat(112));
    for r in reports {
        let pings_summary = format!(
            "{}/{} (in-flight: {}/{})",
            r.pings_while_compute_running,
            r.stats.sample_count,
            r.pings_with_burst_in_flight,
            r.stats.sample_count
        );
        println!(
            "{:<14} | {:>11} | {:>15} | {:>16} | {:>26} | {:>16}",
            r.mode.to_string(),
            r.concurrency,
            fmt_ms(r.probe_wall_time),
            r.bursts_completed,
            pings_summary,
            r.distinct_compute_threads,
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
    fn benchmark_starvation_vs_spawn_blocking_vs_rayon() {
        let machine = MachineInfo::detect();
        println!("{machine}");
        println!(
            "Config: tokio_workers={TOKIO_WORKER_THREADS}, concurrency={DEFAULT_CONCURRENCY}, burst_ms={DEFAULT_BURST_MS}, pings={DEFAULT_PING_COUNT}, ping_interval_ms={}, rayon_threads={RAYON_POOL_THREADS}, probe_location=block_on_thread",
            DEFAULT_PING_INTERVAL.as_millis()
        );

        // Run all three modes sequentially inside one test so cargo's default parallel
        // test runner never runs two CPU-burning scenarios at the same time.
        let inline_report = run_load_scenario(ComputeMode::InlineTokio);
        let spawn_blocking_report = run_load_scenario(ComputeMode::SpawnBlocking);
        let rayon_report = run_load_scenario(ComputeMode::RayonOneshot);

        print_comparison_table(&[
            inline_report.clone(),
            spawn_blocking_report.clone(),
            rayon_report.clone(),
        ]);

        let inline_stats = inline_report.stats;
        let spawn_blocking_stats = spawn_blocking_report.stats;
        let rayon_stats = rayon_report.stats;

        // Exact assertions required by the prompt:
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
    #[ignore = "non-default 256-burst oversubscription measurement (run with --ignored --nocapture)"]
    fn benchmark_256_bursts_spawn_blocking_vs_rayon() {
        const HIGH_CONCURRENCY: usize = 256;
        let machine = MachineInfo::detect();
        println!("{machine}");
        println!(
            "Config (256-burst oversubscription): tokio_workers={TOKIO_WORKER_THREADS}, concurrency={HIGH_CONCURRENCY}, burst_ms={DEFAULT_BURST_MS}, pings={DEFAULT_PING_COUNT}, ping_interval_ms={}, rayon_threads={RAYON_POOL_THREADS}, probe_location=block_on_thread",
            DEFAULT_PING_INTERVAL.as_millis()
        );

        let spawn_blocking_report =
            run_load_scenario_with_concurrency(ComputeMode::SpawnBlocking, HIGH_CONCURRENCY);
        let rayon_report =
            run_load_scenario_with_concurrency(ComputeMode::RayonOneshot, HIGH_CONCURRENCY);

        print_comparison_table(&[spawn_blocking_report, rayon_report]);
    }
}
