use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use tokio::runtime::Builder;
use tokio::sync::{Semaphore, mpsc, oneshot};

const NUM_PINGS: usize = 100;
const PING_INTERVAL: Duration = Duration::from_millis(5);
const BURST_DURATION: Duration = Duration::from_millis(40);
const WORKER_THREADS: usize = 2;
const RAYON_THREADS: usize = 2;
const GATED_PERMITS: usize = 2;
const MPSC_CAP: usize = 16;

#[derive(Clone, Copy, Debug)]
enum Mode {
    Idle,
    Inline,
    Blocking,
    Pool,
    Gated,
}

impl Mode {
    fn as_str(self) -> &'static str {
        match self {
            Mode::Idle => "idle",
            Mode::Inline => "inline",
            Mode::Blocking => "blocking",
            Mode::Pool => "pool",
            Mode::Gated => "gated",
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum SleepKind {
    Tokio,
    StdThread,
}

struct BurstStats {
    active: AtomicUsize,
    max_active: AtomicUsize,
    started: AtomicUsize,
    completed: AtomicUsize,
    tasks_entered: AtomicUsize,
    min_burst_us: AtomicU64,
    max_burst_us: AtomicU64,
}

impl BurstStats {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            active: AtomicUsize::new(0),
            max_active: AtomicUsize::new(0),
            started: AtomicUsize::new(0),
            completed: AtomicUsize::new(0),
            tasks_entered: AtomicUsize::new(0),
            min_burst_us: AtomicU64::new(u64::MAX),
            max_burst_us: AtomicU64::new(0),
        })
    }
}

fn cpu_burst(stats: &BurstStats) {
    stats.started.fetch_add(1, Ordering::AcqRel);
    let cur = stats.active.fetch_add(1, Ordering::AcqRel) + 1;
    stats.max_active.fetch_max(cur, Ordering::AcqRel);

    let start = Instant::now();
    let mut acc: u64 = 0x9e37_79b9_7f4a_7c15 ^ (cur as u64);
    while start.elapsed() < BURST_DURATION {
        for _ in 0..1024 {
            acc = acc
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
        }
        black_box(acc);
    }
    let elapsed_us = start.elapsed().as_micros() as u64;

    stats.active.fetch_sub(1, Ordering::AcqRel);
    stats.completed.fetch_add(1, Ordering::AcqRel);
    stats.min_burst_us.fetch_min(elapsed_us, Ordering::Relaxed);
    stats.max_burst_us.fetch_max(elapsed_us, Ordering::Relaxed);
}

fn nearest_rank(sorted: &[f64], percentile: f64) -> f64 {
    assert!(!sorted.is_empty());
    let rank = ((percentile / 100.0) * (sorted.len() as f64)).ceil() as usize;
    let idx = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[idx]
}

struct Summary {
    p50: f64,
    p95: f64,
    p99: f64,
    max: f64,
}

fn summarize(samples_ms: &[f64]) -> Summary {
    let mut s = samples_ms.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    Summary {
        p50: nearest_rank(&s, 50.0),
        p95: nearest_rank(&s, 95.0),
        p99: nearest_rank(&s, 99.0),
        max: *s.last().unwrap(),
    }
}

struct CaseResult {
    rtt: Summary,
    sleep_late: Summary,
    sleep_late_all_ms: Vec<f64>,
    max_concurrent: usize,
    drain_ms: f64,
    bursts_completed: usize,
    active_at_start: usize,
    min_burst_ms: f64,
    max_burst_ms: f64,
}

fn build_runtime(workers: usize) -> tokio::runtime::Runtime {
    Builder::new_multi_thread()
        .worker_threads(workers)
        .enable_time()
        .build()
        .expect("failed to build Tokio runtime")
}

fn spawn_load_tasks(
    rt: &tokio::runtime::Runtime,
    mode: Mode,
    n_tasks: usize,
    stop: Arc<AtomicBool>,
    stats: Arc<BurstStats>,
    rayon_pool: Option<Arc<rayon::ThreadPool>>,
) -> Vec<tokio::task::JoinHandle<()>> {
    let mut handles = Vec::with_capacity(n_tasks);
    if matches!(mode, Mode::Idle) || n_tasks == 0 {
        return handles;
    }

    let sem = if matches!(mode, Mode::Gated) {
        Some(Arc::new(Semaphore::new(GATED_PERMITS)))
    } else {
        None
    };

    for _ in 0..n_tasks {
        let stop = Arc::clone(&stop);
        let stats = Arc::clone(&stats);
        let pool = rayon_pool.clone();
        let sem = sem.clone();

        let h = rt.spawn(async move {
            stats.tasks_entered.fetch_add(1, Ordering::AcqRel);
            match mode {
                Mode::Idle => {}
                Mode::Inline => {
                    while !stop.load(Ordering::Acquire) {
                        cpu_burst(&stats);
                        tokio::task::yield_now().await;
                    }
                }
                Mode::Blocking => {
                    while !stop.load(Ordering::Acquire) {
                        let s = Arc::clone(&stats);
                        tokio::task::spawn_blocking(move || cpu_burst(&s))
                            .await
                            .expect("blocking task panicked");
                        tokio::task::yield_now().await;
                    }
                }
                Mode::Pool => {
                    let pool = pool.expect("rayon pool required");
                    while !stop.load(Ordering::Acquire) {
                        let (tx, rx) = oneshot::channel();
                        let s = Arc::clone(&stats);
                        pool.spawn(move || {
                            cpu_burst(&s);
                            let _ = tx.send(());
                        });
                        let _ = rx.await;
                        tokio::task::yield_now().await;
                    }
                }
                Mode::Gated => {
                    let sem = sem.expect("semaphore required");
                    while !stop.load(Ordering::Acquire) {
                        let permit = sem.acquire().await.expect("semaphore closed");
                        if stop.load(Ordering::Acquire) {
                            drop(permit);
                            break;
                        }
                        let s = Arc::clone(&stats);
                        tokio::task::spawn_blocking(move || cpu_burst(&s))
                            .await
                            .expect("blocking task panicked");
                        drop(permit);
                        tokio::task::yield_now().await;
                    }
                }
            }
        });
        handles.push(h);
    }

    handles
}

fn wait_for_load_ready(mode: Mode, n_tasks: usize, stats: &BurstStats) {
    if matches!(mode, Mode::Idle) || n_tasks == 0 {
        return;
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    let target_started = n_tasks.min(2);
    loop {
        let started = stats.started.load(Ordering::Acquire);
        let entered = stats.tasks_entered.load(Ordering::Acquire);
        let ready = match mode {
            Mode::Inline => started >= target_started,
            Mode::Blocking | Mode::Pool | Mode::Gated => {
                entered >= n_tasks && started >= target_started
            }
            Mode::Idle => true,
        };
        if ready || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_micros(200));
    }
}

async fn run_probe_loop(
    ping_tx: mpsc::Sender<oneshot::Sender<()>>,
    num_pings: usize,
    sleep_kind: SleepKind,
) -> (Vec<f64>, Vec<f64>) {
    let mut rtts_ms = Vec::with_capacity(num_pings);
    let mut sleep_late_ms = Vec::with_capacity(num_pings.saturating_sub(1));

    for i in 0..num_pings {
        let (reply_tx, reply_rx) = oneshot::channel();
        let t0 = Instant::now();
        ping_tx.send(reply_tx).await.expect("actor channel closed");
        reply_rx.await.expect("actor dropped reply");
        rtts_ms.push(t0.elapsed().as_secs_f64() * 1000.0);

        if i + 1 < num_pings {
            let s0 = Instant::now();
            match sleep_kind {
                SleepKind::Tokio => tokio::time::sleep(PING_INTERVAL).await,
                SleepKind::StdThread => std::thread::sleep(PING_INTERVAL),
            }
            let elapsed_ms = s0.elapsed().as_secs_f64() * 1000.0;
            sleep_late_ms.push(elapsed_ms - (PING_INTERVAL.as_secs_f64() * 1000.0));
        }
    }

    (rtts_ms, sleep_late_ms)
}

fn run_case(
    mode: Mode,
    n_tasks: usize,
    spawn_probe: bool,
    sleep_kind: SleepKind,
    workers: usize,
    num_pings: usize,
    actor_delay: Option<Duration>,
) -> CaseResult {
    let rt = build_runtime(workers);
    let rayon_pool = if matches!(mode, Mode::Pool) {
        Some(Arc::new(
            rayon::ThreadPoolBuilder::new()
                .num_threads(RAYON_THREADS)
                .build()
                .expect("failed to build rayon pool"),
        ))
    } else {
        None
    };

    let (ping_tx, mut ping_rx) = mpsc::channel::<oneshot::Sender<()>>(MPSC_CAP);
    let actor_handle = rt.spawn(async move {
        while let Some(reply) = ping_rx.recv().await {
            if let Some(delay) = actor_delay {
                let d0 = Instant::now();
                let mut x: u64 = 1;
                while d0.elapsed() < delay {
                    for _ in 0..512 {
                        x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    }
                    black_box(x);
                }
            }
            let _ = reply.send(());
        }
    });

    let stop = Arc::new(AtomicBool::new(false));
    let stats = BurstStats::new();

    let load_handles = spawn_load_tasks(
        &rt,
        mode,
        n_tasks,
        Arc::clone(&stop),
        Arc::clone(&stats),
        rayon_pool.clone(),
    );

    wait_for_load_ready(mode, n_tasks, &stats);
    let active_at_start = stats.active.load(Ordering::Acquire);

    let (rtts_ms, sleep_late_ms, drain_ms) = rt.block_on(async {
        let (rtts_ms, sleep_late_ms) = if spawn_probe {
            let probe_handle = tokio::spawn(run_probe_loop(ping_tx, num_pings, sleep_kind));
            probe_handle.await.expect("probe task panicked")
        } else {
            run_probe_loop(ping_tx, num_pings, sleep_kind).await
        };

        let probe_end = Instant::now();
        stop.store(true, Ordering::Release);
        for h in load_handles {
            h.await.expect("load task panicked");
        }
        let drain_ms = probe_end.elapsed().as_secs_f64() * 1000.0;
        let _ = actor_handle.await;
        (rtts_ms, sleep_late_ms, drain_ms)
    });

    drop(rayon_pool);
    drop(rt);

    let rtt = summarize(&rtts_ms);
    let sleep_late = summarize(&sleep_late_ms);
    let min_us = stats.min_burst_us.load(Ordering::Relaxed);
    let max_us = stats.max_burst_us.load(Ordering::Relaxed);

    CaseResult {
        rtt,
        sleep_late,
        sleep_late_all_ms: sleep_late_ms,
        max_concurrent: stats.max_active.load(Ordering::Acquire),
        drain_ms,
        bursts_completed: stats.completed.load(Ordering::Acquire),
        active_at_start,
        min_burst_ms: if min_us == u64::MAX {
            0.0
        } else {
            min_us as f64 / 1000.0
        },
        max_burst_ms: max_us as f64 / 1000.0,
    }
}

fn run_controls() {
    println!("=== CONTROLS ===");

    // Control 1 (Negative RTT): Idle N=0 on 2 workers
    let neg_rtt = run_case(
        Mode::Idle,
        0,
        false,
        SleepKind::Tokio,
        WORKER_THREADS,
        NUM_PINGS,
        None,
    );
    println!(
        "CONTROL neg_rtt_idle: p50_ms={:.4} p95_ms={:.4} p99_ms={:.4} max_ms={:.4} max_concurrent={} sleep_late_p99_ms={:.4}",
        neg_rtt.rtt.p50,
        neg_rtt.rtt.p95,
        neg_rtt.rtt.p99,
        neg_rtt.rtt.max,
        neg_rtt.max_concurrent,
        neg_rtt.sleep_late.p99
    );
    assert_eq!(neg_rtt.max_concurrent, 0, "idle must run 0 bursts");

    // Control 2 (Positive RTT): Idle actor spins 15 ms per ping (20 pings)
    let pos_rtt = run_case(
        Mode::Idle,
        0,
        false,
        SleepKind::Tokio,
        WORKER_THREADS,
        20,
        Some(Duration::from_millis(15)),
    );
    println!(
        "CONTROL pos_rtt_15ms_actor: p50_ms={:.4} p95_ms={:.4} p99_ms={:.4} max_ms={:.4} max_concurrent={}",
        pos_rtt.rtt.p50,
        pos_rtt.rtt.p95,
        pos_rtt.rtt.p99,
        pos_rtt.rtt.max,
        pos_rtt.max_concurrent
    );
    assert!(
        pos_rtt.rtt.p50 >= 15.0,
        "positive RTT control expected >= 15 ms, got {:.4}",
        pos_rtt.rtt.p50
    );

    // Control 3 (Positive burst duration & concurrency counter): 4 OS threads behind Barrier(4)
    let stats = BurstStats::new();
    let barrier = Arc::new(Barrier::new(4));
    let mut threads = Vec::with_capacity(4);
    for _ in 0..4 {
        let s = Arc::clone(&stats);
        let b = Arc::clone(&barrier);
        threads.push(std::thread::spawn(move || {
            b.wait();
            cpu_burst(&s);
        }));
    }
    for t in threads {
        t.join().unwrap();
    }
    let max_conc = stats.max_active.load(Ordering::Acquire);
    let min_ms = stats.min_burst_us.load(Ordering::Relaxed) as f64 / 1000.0;
    let max_ms = stats.max_burst_us.load(Ordering::Relaxed) as f64 / 1000.0;
    println!(
        "CONTROL pos_burst_4threads: max_concurrent={} bursts_completed={} min_burst_ms={:.4} max_burst_ms={:.4}",
        max_conc,
        stats.completed.load(Ordering::Acquire),
        min_ms,
        max_ms
    );
    assert_eq!(max_conc, 4, "4 barrier-synced threads must hit concurrency 4");
    assert!(min_ms >= 39.5, "burst must spin ~40 ms, got {:.4}", min_ms);

    // Control 4a (Negative Part C sleep lateness): spawned probe on Idle 2-worker runtime
    let neg_sleep = run_case(
        Mode::Idle,
        0,
        true,
        SleepKind::Tokio,
        WORKER_THREADS,
        NUM_PINGS,
        None,
    );
    println!(
        "CONTROL neg_sleep_spawned_idle: rtt_p50_ms={:.4} rtt_p99_ms={:.4} sleep_late_p50_ms={:.4} sleep_late_p95_ms={:.4} sleep_late_p99_ms={:.4} sleep_late_max_ms={:.4}",
        neg_sleep.rtt.p50,
        neg_sleep.rtt.p99,
        neg_sleep.sleep_late.p50,
        neg_sleep.sleep_late.p95,
        neg_sleep.sleep_late.p99,
        neg_sleep.sleep_late.max
    );

    // Control 4b (Positive Part C sleep lateness): spawned probe on 1-worker runtime with 1 inline 40 ms spinner
    let pos_sleep = run_case(
        Mode::Inline,
        1,
        true,
        SleepKind::Tokio,
        1,
        20,
        None,
    );
    println!(
        "CONTROL pos_sleep_1worker_inline: rtt_p50_ms={:.4} rtt_p99_ms={:.4} sleep_late_p50_ms={:.4} sleep_late_p95_ms={:.4} sleep_late_p99_ms={:.4} sleep_late_max_ms={:.4} max_concurrent={}",
        pos_sleep.rtt.p50,
        pos_sleep.rtt.p99,
        pos_sleep.sleep_late.p50,
        pos_sleep.sleep_late.p95,
        pos_sleep.sleep_late.p99,
        pos_sleep.sleep_late.max,
        pos_sleep.max_concurrent
    );
    assert!(
        pos_sleep.sleep_late.p99 >= 20.0,
        "positive sleep lateness control expected >= 20 ms, got {:.4}",
        pos_sleep.sleep_late.p99
    );
}

fn main() {
    let mut runs_a: usize = 10;
    let mut runs_b: usize = 10;
    let mut runs_c: usize = 5;
    let mut runs_doubt: usize = 3;

    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--runs-a" => {
                i += 1;
                runs_a = args[i].parse().expect("invalid --runs-a");
            }
            "--runs-b" => {
                i += 1;
                runs_b = args[i].parse().expect("invalid --runs-b");
            }
            "--runs-c" => {
                i += 1;
                runs_c = args[i].parse().expect("invalid --runs-c");
            }
            "--runs-doubt" => {
                i += 1;
                runs_doubt = args[i].parse().expect("invalid --runs-doubt");
            }
            other => {
                eprintln!("Unknown arg: {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }

    println!(
        "CONFIG workers={} rayon_threads={} pings={} interval_ms={} burst_ms={} runs_a={} runs_b={} runs_c={} runs_doubt={}",
        WORKER_THREADS,
        RAYON_THREADS,
        NUM_PINGS,
        PING_INTERVAL.as_millis(),
        BURST_DURATION.as_millis(),
        runs_a,
        runs_b,
        runs_c,
        runs_doubt
    );

    run_controls();

    println!("=== PART A (N=8, probe on block_on thread) ===");
    let modes_a = [Mode::Idle, Mode::Inline, Mode::Blocking, Mode::Pool];
    for run in 1..=runs_a {
        for &mode in &modes_a {
            let n = if matches!(mode, Mode::Idle) { 0 } else { 8 };
            let r = run_case(
                mode,
                n,
                false,
                SleepKind::Tokio,
                WORKER_THREADS,
                NUM_PINGS,
                None,
            );
            println!(
                "PART_A run={} mode={} n={} p50_ms={:.4} p95_ms={:.4} p99_ms={:.4} max_ms={:.4} max_concurrent={} active_at_start={} bursts_completed={} min_burst_ms={:.3} max_burst_ms={:.3} sleep_late_p99_ms={:.4}",
                run,
                mode.as_str(),
                n,
                r.rtt.p50,
                r.rtt.p95,
                r.rtt.p99,
                r.rtt.max,
                r.max_concurrent,
                r.active_at_start,
                r.bursts_completed,
                r.min_burst_ms,
                r.max_burst_ms,
                r.sleep_late.p99
            );
        }
    }

    println!("=== PART B (N=256, probe on block_on thread) ===");
    let modes_b = [Mode::Blocking, Mode::Gated, Mode::Pool];
    for run in 1..=runs_b {
        for &mode in &modes_b {
            let r = run_case(
                mode,
                256,
                false,
                SleepKind::Tokio,
                WORKER_THREADS,
                NUM_PINGS,
                None,
            );
            println!(
                "PART_B run={} mode={} n=256 p50_ms={:.4} p95_ms={:.4} p99_ms={:.4} max_ms={:.4} max_concurrent={} drain_ms={:.4} active_at_start={} bursts_completed={} min_burst_ms={:.3} max_burst_ms={:.3} sleep_late_p99_ms={:.4}",
                run,
                mode.as_str(),
                r.rtt.p50,
                r.rtt.p95,
                r.rtt.p99,
                r.rtt.max,
                r.max_concurrent,
                r.drain_ms,
                r.active_at_start,
                r.bursts_completed,
                r.min_burst_ms,
                r.max_burst_ms,
                r.sleep_late.p99
            );
        }
    }

    println!("=== PART C (N=8, inline, probe spawned onto runtime) ===");
    for run in 1..=runs_c {
        let r = run_case(
            Mode::Inline,
            8,
            true,
            SleepKind::Tokio,
            WORKER_THREADS,
            NUM_PINGS,
            None,
        );
        println!(
            "PART_C run={} mode=inline_spawned n=8 p50_ms={:.4} p95_ms={:.4} p99_ms={:.4} max_ms={:.4} max_concurrent={} sleep_late_p50_ms={:.4} sleep_late_p95_ms={:.4} sleep_late_p99_ms={:.4} sleep_late_max_ms={:.4} active_at_start={} bursts_completed={} min_burst_ms={:.3} max_burst_ms={:.3}",
            run,
            r.rtt.p50,
            r.rtt.p95,
            r.rtt.p99,
            r.rtt.max,
            r.max_concurrent,
            r.sleep_late.p50,
            r.sleep_late.p95,
            r.sleep_late.p99,
            r.sleep_late.max,
            r.active_at_start,
            r.bursts_completed,
            r.min_burst_ms,
            r.max_burst_ms
        );
        let all_str: Vec<String> = r
            .sleep_late_all_ms
            .iter()
            .map(|v| format!("{v:.3}"))
            .collect();
        println!("PART_C_SLEEPS run={} count={} values_ms=[{}]", run, all_str.len(), all_str.join(","));
    }

    println!("=== DOUBT CHECK (Part A inline with std::thread::sleep on block_on thread) ===");
    for run in 1..=runs_doubt {
        let r = run_case(
            Mode::Inline,
            8,
            false,
            SleepKind::StdThread,
            WORKER_THREADS,
            NUM_PINGS,
            None,
        );
        println!(
            "DOUBT_STD_SLEEP run={} mode=inline_std_sleep n=8 p50_ms={:.4} p95_ms={:.4} p99_ms={:.4} max_ms={:.4} max_concurrent={} sleep_late_p99_ms={:.4} bursts_completed={}",
            run,
            r.rtt.p50,
            r.rtt.p95,
            r.rtt.p99,
            r.rtt.max,
            r.max_concurrent,
            r.sleep_late.p99,
            r.bursts_completed
        );
    }
}
