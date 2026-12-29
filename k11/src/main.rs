use std::{
    hint::black_box,
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use tokio::sync::{mpsc, oneshot, watch};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

static INTENTIONAL_PANICS: AtomicU64 = AtomicU64::new(0);

fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            *s
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.as_str()
        } else {
            ""
        };
        if msg.starts_with("k11 intentional ") {
            INTENTIONAL_PANICS.fetch_add(1, Ordering::Relaxed);
        } else {
            prev(info);
        }
    }));
}

#[derive(Default)]
struct WorkerStats {
    started: AtomicU64,
    completed: AtomicU64,
    dropped_early: AtomicU64,
    in_progress: AtomicBool,
    last_step_ran: AtomicBool,
    panicked: AtomicBool,
}

struct WorkGuard<'a> {
    stats: &'a WorkerStats,
    completed: bool,
}

impl Drop for WorkGuard<'_> {
    fn drop(&mut self) {
        self.stats.in_progress.store(false, Ordering::SeqCst);
        if !self.completed {
            self.stats.dropped_early.fetch_add(1, Ordering::SeqCst);
        }
    }
}

struct ExitNotifier {
    stats: Arc<WorkerStats>,
    exited_tx: Option<oneshot::Sender<()>>,
}

impl Drop for ExitNotifier {
    fn drop(&mut self) {
        if thread::panicking() {
            self.stats.panicked.store(true, Ordering::SeqCst);
        }
        if let Some(tx) = self.exited_tx.take() {
            let _ = tx.send(());
        }
    }
}

async fn do_work(
    stats: &WorkerStats,
    work_watch_tx: &watch::Sender<u64>,
    panic_during_work: bool,
) {
    stats.started.fetch_add(1, Ordering::SeqCst);
    stats.in_progress.store(true, Ordering::SeqCst);
    let mut guard = WorkGuard {
        stats,
        completed: false,
    };
    work_watch_tx.send_modify(|v| *v += 1);
    tokio::time::sleep(Duration::from_millis(2)).await;
    if panic_during_work {
        panic!("k11 intentional mid-work panic");
    }
    guard.completed = true;
    stats.completed.fetch_add(1, Ordering::SeqCst);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WorkerMode {
    WorkOutsideSelect,
    WorkInsideSelect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PanicPlan {
    None,
    AfterFirstWork,
    MidFirstWork,
}

async fn run_worker(
    worker_id: usize,
    token: CancellationToken,
    stats: Arc<WorkerStats>,
    work_watch_tx: watch::Sender<u64>,
    final_tx: mpsc::Sender<(usize, u64)>,
    mode: WorkerMode,
    panic_plan: PanicPlan,
    exited_tx: Option<oneshot::Sender<()>>,
    last_step_sleep: bool,
) {
    let _exit_notifier = ExitNotifier {
        stats: Arc::clone(&stats),
        exited_tx,
    };

    let mut interval = tokio::time::interval_at(
        tokio::time::Instant::now() + Duration::from_millis(5),
        Duration::from_millis(5),
    );
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    let mut count = 0u64;

    match mode {
        WorkerMode::WorkOutsideSelect => loop {
            tokio::select! {
                _ = token.cancelled() => {
                    break;
                }
                _ = interval.tick() => {}
            }
            let panic_now_mid = matches!(panic_plan, PanicPlan::MidFirstWork) && count == 0;
            do_work(&stats, &work_watch_tx, panic_now_mid).await;
            count += 1;
            if matches!(panic_plan, PanicPlan::AfterFirstWork) && count == 1 {
                panic!("k11 intentional worker panic after work");
            }
        },
        WorkerMode::WorkInsideSelect => loop {
            tokio::select! {
                _ = token.cancelled() => {
                    break;
                }
                _ = interval.tick() => {
                    let cancelled = tokio::select! {
                        _ = token.cancelled() => true,
                        _ = do_work(&stats, &work_watch_tx, false) => {
                            count += 1;
                            false
                        }
                    };
                    if cancelled {
                        break;
                    }
                }
            }
        },
    }

    if last_step_sleep {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    let _ = final_tx.send((worker_id, count)).await;
    stats.last_step_ran.store(true, Ordering::SeqCst);
}

#[derive(Clone, Copy, Debug)]
struct TrialConfig {
    mode: WorkerMode,
    wait_mid_work: bool,
    delay_ms: u64,
    panic_w0: PanicPlan,
    last_step_sleep: bool,
    skip_tracker_wait: bool,
    cancel_root_for_sub1: bool,
    abort_mid_work_w0: bool,
}

#[derive(Debug)]
struct TrialOutcome {
    sub1_wait_returned: bool,
    root_wait_returned: bool,
    sub1_cancelled_mid_work: bool,
    root_cancelled_mid_work: bool,
    sub1_sent_on_return: bool,
    all_sent_on_return: bool,
    non_panicking_sent_on_return: bool,
    all_counts_equal_completed: bool,
    non_panicking_counts_equal_completed: bool,
    any_work_dropped_early: bool,
    total_work_dropped_early: u64,
    other_subtree_affected: bool,
    w0_panicked: bool,
    w0_last_step_ran: bool,
    shutdown_showed_panic: bool,
}

async fn shutdown_subtree(
    token: &CancellationToken,
    tracker: &TaskTracker,
    skip_wait: bool,
) -> (bool, bool) {
    let sync_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        token.cancel();
        tracker.close();
    }));
    if sync_res.is_err() {
        return (false, true);
    }
    if skip_wait {
        return (true, false);
    }
    match tokio::time::timeout(Duration::from_secs(5), tracker.wait()).await {
        Ok(()) => (true, false),
        Err(_) => (false, false),
    }
}

async fn run_one_trial(cfg: TrialConfig) -> TrialOutcome {
    let root_token = CancellationToken::new();
    let sub1_token = root_token.child_token();
    let sub2_token = root_token.child_token();

    let root_tracker = TaskTracker::new();
    let sub1_tracker = TaskTracker::new();
    let sub2_tracker = TaskTracker::new();

    let (final_tx, mut final_rx) = mpsc::channel::<(usize, u64)>(16);
    let (sub1_watch_tx, mut sub1_watch_rx) = watch::channel(0u64);
    let (sub2_watch_tx, mut sub2_watch_rx) = watch::channel(0u64);

    let stats: [Arc<WorkerStats>; 4] = std::array::from_fn(|_| Arc::new(WorkerStats::default()));

    let (w0_exited_tx, w0_exited_rx) = if !matches!(cfg.panic_w0, PanicPlan::None) {
        let (tx, rx) = oneshot::channel();
        (Some(tx), Some(rx))
    } else {
        (None, None)
    };

    // Spawn all 4 workers registered in both subtree tracker and root tracker BEFORE shutdown begins.
    let w0_handle = root_tracker.spawn(sub1_tracker.track_future(run_worker(
        0,
        sub1_token.clone(),
        Arc::clone(&stats[0]),
        sub1_watch_tx.clone(),
        final_tx.clone(),
        cfg.mode,
        cfg.panic_w0,
        w0_exited_tx,
        cfg.last_step_sleep,
    )));
    let _w1_handle = root_tracker.spawn(sub1_tracker.track_future(run_worker(
        1,
        sub1_token.clone(),
        Arc::clone(&stats[1]),
        sub1_watch_tx,
        final_tx.clone(),
        cfg.mode,
        PanicPlan::None,
        None,
        cfg.last_step_sleep,
    )));
    let _w2_handle = root_tracker.spawn(sub2_tracker.track_future(run_worker(
        2,
        sub2_token.clone(),
        Arc::clone(&stats[2]),
        sub2_watch_tx.clone(),
        final_tx.clone(),
        cfg.mode,
        PanicPlan::None,
        None,
        cfg.last_step_sleep,
    )));
    let _w3_handle = root_tracker.spawn(sub2_tracker.track_future(run_worker(
        3,
        sub2_token.clone(),
        Arc::clone(&stats[3]),
        sub2_watch_tx,
        final_tx.clone(),
        cfg.mode,
        PanicPlan::None,
        None,
        cfg.last_step_sleep,
    )));

    // If Part C: wait until worker 0 has panicked and started unwinding before shutdown begins.
    if let Some(rx) = w0_exited_rx {
        let _ = tokio::time::timeout(Duration::from_secs(2), rx).await;
        // Brief pause so unwind finishes dropping TrackedFuture before shutdown begins.
        tokio::time::sleep(Duration::from_millis(2)).await;
    }

    // Triggering phase for subtree 1 shutdown.
    if cfg.abort_mid_work_w0 {
        // Control 2: wait until w0 is in the middle of work, then abort its JoinHandle.
        let deadline = Instant::now() + Duration::from_secs(2);
        while !stats[0].in_progress.load(Ordering::SeqCst) && Instant::now() < deadline {
            let _ = tokio::time::timeout(Duration::from_millis(50), sub1_watch_rx.changed()).await;
        }
        w0_handle.abort();
    } else if cfg.wait_mid_work {
        // Wait until a live worker in subtree 1 signals it entered do_work.
        let _ = tokio::time::timeout(Duration::from_secs(2), sub1_watch_rx.changed()).await;
        // If w0 already panicked in Part C, ensure w1 specifically is in_progress if possible.
        if !matches!(cfg.panic_w0, PanicPlan::None) && !stats[1].in_progress.load(Ordering::SeqCst) {
            let _ = tokio::time::timeout(Duration::from_millis(200), sub1_watch_rx.changed()).await;
        }
    } else if cfg.delay_ms > 0 {
        tokio::time::sleep(Duration::from_millis(cfg.delay_ms)).await;
    }

    let sub1_cancelled_mid_work =
        stats[0].in_progress.load(Ordering::SeqCst) || stats[1].in_progress.load(Ordering::SeqCst);

    let sub1_target_token = if cfg.cancel_root_for_sub1 {
        &root_token
    } else {
        &sub1_token
    };

    let (sub1_wait_returned, sub1_panicked) =
        shutdown_subtree(sub1_target_token, &sub1_tracker, cfg.skip_tracker_wait).await;

    // Immediately drain final_rx without awaiting or yielding!
    let mut received: [Option<u64>; 4] = [None; 4];
    while let Ok((wid, cnt)) = final_rx.try_recv() {
        received[wid] = Some(cnt);
    }

    let sub1_sent_on_return = received[0].is_some() && received[1].is_some();

    // Check whether subtree 2 keeps working after subtree 1 shuts down.
    let mut other_subtree_affected = false;
    if sub2_token.is_cancelled() || received[2].is_some() || received[3].is_some() {
        other_subtree_affected = true;
    } else {
        let c2_before = stats[2].completed.load(Ordering::SeqCst);
        let c3_before = stats[3].completed.load(Ordering::SeqCst);
        let check_deadline = Instant::now() + Duration::from_millis(300);
        loop {
            let c2_now = stats[2].completed.load(Ordering::SeqCst);
            let c3_now = stats[3].completed.load(Ordering::SeqCst);
            if c2_now > c2_before && c3_now > c3_before {
                break;
            }
            if Instant::now() >= check_deadline {
                other_subtree_affected = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }

    // Triggering phase for root shutdown.
    if cfg.wait_mid_work && !other_subtree_affected {
        let _ = sub2_watch_rx.borrow_and_update();
        let _ = tokio::time::timeout(Duration::from_secs(2), sub2_watch_rx.changed()).await;
    } else if cfg.delay_ms > 0 {
        tokio::time::sleep(Duration::from_millis(cfg.delay_ms)).await;
    }

    let root_cancelled_mid_work =
        stats[2].in_progress.load(Ordering::SeqCst) || stats[3].in_progress.load(Ordering::SeqCst);

    let (root_wait_returned, root_panicked) =
        shutdown_subtree(&root_token, &root_tracker, cfg.skip_tracker_wait).await;

    // Immediately drain final_rx without awaiting or yielding!
    while let Ok((wid, cnt)) = final_rx.try_recv() {
        received[wid] = Some(cnt);
    }

    // Clean up if control skipped waiting so background tasks don't leak across trials.
    if cfg.skip_tracker_wait {
        let _ = tokio::time::timeout(Duration::from_secs(2), root_tracker.wait()).await;
    }

    let all_sent_on_return = received.iter().all(|r| r.is_some());
    let non_panicking_sent_on_return =
        received[1].is_some() && received[2].is_some() && received[3].is_some();

    let all_counts_equal_completed = (0..4)
        .all(|w| received[w] == Some(stats[w].completed.load(Ordering::SeqCst)));
    let non_panicking_counts_equal_completed = (1..4)
        .all(|w| received[w] == Some(stats[w].completed.load(Ordering::SeqCst)));

    let total_work_dropped_early: u64 = stats
        .iter()
        .map(|s| s.dropped_early.load(Ordering::SeqCst))
        .sum();
    let any_work_dropped_early = total_work_dropped_early > 0;

    TrialOutcome {
        sub1_wait_returned,
        root_wait_returned,
        sub1_cancelled_mid_work,
        root_cancelled_mid_work,
        sub1_sent_on_return,
        all_sent_on_return,
        non_panicking_sent_on_return,
        all_counts_equal_completed,
        non_panicking_counts_equal_completed,
        any_work_dropped_early,
        total_work_dropped_early,
        other_subtree_affected,
        w0_panicked: stats[0].panicked.load(Ordering::SeqCst),
        w0_last_step_ran: stats[0].last_step_ran.load(Ordering::SeqCst),
        shutdown_showed_panic: sub1_panicked || root_panicked,
    }
}

struct BusyLoadGuard {
    stop: Arc<AtomicBool>,
    handles: Vec<thread::JoinHandle<u64>>,
    spinner_count: usize,
}

impl BusyLoadGuard {
    fn start() -> Self {
        let cores = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let spinner_count = cores * 2;
        let stop = Arc::new(AtomicBool::new(false));
        let mut handles = Vec::with_capacity(spinner_count);
        for tid in 0..spinner_count {
            let stop_c = Arc::clone(&stop);
            handles.push(thread::spawn(move || {
                let mut acc = (tid as u64).wrapping_add(1);
                let mut iters = 0u64;
                while !stop_c.load(Ordering::Relaxed) {
                    for _ in 0..1024 {
                        acc = black_box(acc.wrapping_mul(6364136223846793005).wrapping_add(1));
                    }
                    iters += 1024;
                }
                black_box(acc);
                iters
            }));
        }
        // Brief pause so all spinning threads are active on CPUs.
        thread::sleep(Duration::from_millis(20));
        Self {
            stop,
            handles,
            spinner_count,
        }
    }

    fn stop_and_report(self) -> (usize, u64) {
        self.stop.store(true, Ordering::Relaxed);
        let mut total_iters = 0u64;
        for h in self.handles {
            total_iters = total_iters.saturating_add(h.join().unwrap_or(0));
        }
        (self.spinner_count, total_iters)
    }
}

fn build_rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("build multi_thread(2) runtime")
}

fn run_batch(
    label: &str,
    trials: usize,
    mid_work_trials: usize,
    base_cfg: TrialConfig,
    busy: bool,
) {
    let t0 = Instant::now();
    let load_guard = if busy {
        Some(BusyLoadGuard::start())
    } else {
        None
    };

    let rt = build_rt();
    let mut sub1_wait_ok = 0usize;
    let mut root_wait_ok = 0usize;
    let mut sub1_mid_work = 0usize;
    let mut root_mid_work = 0usize;
    let mut either_mid_work = 0usize;
    let mut sub1_sent_ok = 0usize;
    let mut all_sent_ok = 0usize;
    let mut non_panic_sent_ok = 0usize;
    let mut all_counts_ok = 0usize;
    let mut non_panic_counts_ok = 0usize;
    let mut dropped_trials = 0usize;
    let mut total_dropped_items = 0u64;
    let mut other_affected = 0usize;
    let mut w0_panicked_n = 0usize;
    let mut w0_last_step_n = 0usize;
    let mut shutdown_panic_n = 0usize;

    rt.block_on(async {
        for i in 0..trials {
            let mut cfg = base_cfg;
            if i < mid_work_trials {
                cfg.wait_mid_work = true;
                cfg.delay_ms = 0;
            } else {
                cfg.wait_mid_work = false;
                cfg.delay_ms = (i as u64) % 9;
            }
            let out = run_one_trial(cfg).await;
            if out.sub1_wait_returned {
                sub1_wait_ok += 1;
            }
            if out.root_wait_returned {
                root_wait_ok += 1;
            }
            if out.sub1_cancelled_mid_work {
                sub1_mid_work += 1;
            }
            if out.root_cancelled_mid_work {
                root_mid_work += 1;
            }
            if out.sub1_cancelled_mid_work || out.root_cancelled_mid_work {
                either_mid_work += 1;
            }
            if out.sub1_sent_on_return {
                sub1_sent_ok += 1;
            }
            if out.all_sent_on_return {
                all_sent_ok += 1;
            }
            if out.non_panicking_sent_on_return {
                non_panic_sent_ok += 1;
            }
            if out.all_counts_equal_completed {
                all_counts_ok += 1;
            }
            if out.non_panicking_counts_equal_completed {
                non_panic_counts_ok += 1;
            }
            if out.any_work_dropped_early {
                dropped_trials += 1;
                total_dropped_items += out.total_work_dropped_early;
            }
            if out.other_subtree_affected {
                other_affected += 1;
            }
            if out.w0_panicked {
                w0_panicked_n += 1;
            }
            if out.w0_last_step_ran {
                w0_last_step_n += 1;
            }
            if out.shutdown_showed_panic {
                shutdown_panic_n += 1;
            }
        }
    });
    rt.shutdown_timeout(Duration::from_secs(2));

    let busy_info = if let Some(g) = load_guard {
        let (n, iters) = g.stop_and_report();
        format!("busy_spinners={n} spinner_iters={iters}")
    } else {
        "busy_spinners=0".to_string()
    };

    let elapsed_s = t0.elapsed().as_secs_f64();
    println!(
        "SUMMARY {label}: trials={trials} | wait_returned=[sub1={sub1_wait_ok}/{trials}, root={root_wait_ok}/{trials}] | all_sent_final={all_sent_ok}/{trials} (sub1_sent={sub1_sent_ok}/{trials}, non_panic_3={non_panic_sent_ok}/{trials}) | count_eq_completed={all_counts_ok}/{trials} (non_panic_3={non_panic_counts_ok}/{trials}) | dropped_work_trials={dropped_trials}/{trials} (dropped_items={total_dropped_items}) | other_subtree_affected={other_affected}/{trials} | mid_work_at_cancel=[sub1={sub1_mid_work}/{trials}, root={root_mid_work}/{trials}, either={either_mid_work}/{trials}] | w0_panicked={w0_panicked_n}/{trials} w0_last_step={w0_last_step_n}/{trials} shutdown_showed_panic={shutdown_panic_n}/{trials} | {busy_info} | elapsed_s={elapsed_s:.3}"
    );
    let _ = io::stdout().flush();
}

fn run_controls() {
    println!("=== k11 CONTROLS ===");
    // Control 1: Absent / Broken shutdown skipping tracker.wait()
    run_batch(
        "CTRL1_SKIP_TRACKER_WAIT",
        20,
        20,
        TrialConfig {
            mode: WorkerMode::WorkOutsideSelect,
            wait_mid_work: true,
            delay_ms: 0,
            panic_w0: PanicPlan::None,
            last_step_sleep: true,
            skip_tracker_wait: true,
            cancel_root_for_sub1: false,
            abort_mid_work_w0: false,
        },
        false,
    );

    // Control 2: Present / Forced mid-work abort via JoinHandle::abort()
    run_batch(
        "CTRL2_ABORT_MID_WORK",
        20,
        20,
        TrialConfig {
            mode: WorkerMode::WorkOutsideSelect,
            wait_mid_work: true,
            delay_ms: 0,
            panic_w0: PanicPlan::None,
            last_step_sleep: true,
            skip_tracker_wait: false,
            cancel_root_for_sub1: false,
            abort_mid_work_w0: true,
        },
        false,
    );

    // Control 3: Present / Cross-subtree contamination (cancelling root_token instead of sub1_token)
    run_batch(
        "CTRL3_CANCEL_ROOT_FOR_SUB1",
        20,
        20,
        TrialConfig {
            mode: WorkerMode::WorkOutsideSelect,
            wait_mid_work: true,
            delay_ms: 0,
            panic_w0: PanicPlan::None,
            last_step_sleep: true,
            skip_tracker_wait: false,
            cancel_root_for_sub1: true,
            abort_mid_work_w0: false,
        },
        false,
    );
}

fn run_part_a() {
    println!("=== k11 PART A: Work outside select! ===");
    let base = TrialConfig {
        mode: WorkerMode::WorkOutsideSelect,
        wait_mid_work: true,
        delay_ms: 0,
        panic_w0: PanicPlan::None,
        last_step_sleep: true,
        skip_tracker_wait: false,
        cancel_root_for_sub1: false,
        abort_mid_work_w0: false,
    };
    run_batch("PART_A_IDLE", 200, 120, base, false);
    run_batch("PART_A_BUSY", 200, 120, base, true);
}

fn run_part_b() {
    println!("=== k11 PART B: Work inside select! beside cancellation ===");
    let base = TrialConfig {
        mode: WorkerMode::WorkInsideSelect,
        wait_mid_work: true,
        delay_ms: 0,
        panic_w0: PanicPlan::None,
        last_step_sleep: true,
        skip_tracker_wait: false,
        cancel_root_for_sub1: false,
        abort_mid_work_w0: false,
    };
    run_batch("PART_B_IDLE", 200, 120, base, false);
    run_batch("PART_B_BUSY", 200, 120, base, true);
}

fn run_part_c() {
    println!("=== k11 PART C: One worker panics before shutdown ===");
    let base = TrialConfig {
        mode: WorkerMode::WorkOutsideSelect,
        wait_mid_work: true,
        delay_ms: 0,
        panic_w0: PanicPlan::AfterFirstWork,
        last_step_sleep: true,
        skip_tracker_wait: false,
        cancel_root_for_sub1: false,
        abort_mid_work_w0: false,
    };
    run_batch("PART_C_IDLE", 200, 120, base, false);
    run_batch("PART_C_BUSY", 200, 120, base, true);
}

fn run_doubts() {
    println!("=== k11 DOUBT CHECKS ===");
    // Doubt 1: Part A without 1ms sleep in last step (bare final_tx.send().await)
    let no_sleep = TrialConfig {
        mode: WorkerMode::WorkOutsideSelect,
        wait_mid_work: true,
        delay_ms: 0,
        panic_w0: PanicPlan::None,
        last_step_sleep: false,
        skip_tracker_wait: false,
        cancel_root_for_sub1: false,
        abort_mid_work_w0: false,
    };
    run_batch("DOUBT1_PART_A_NO_LAST_SLEEP_IDLE", 50, 30, no_sleep, false);
    run_batch("DOUBT1_PART_A_NO_LAST_SLEEP_BUSY", 50, 30, no_sleep, true);

    // Doubt 2: Part C where worker 0 panics mid-work (inside do_work)
    let mid_panic = TrialConfig {
        mode: WorkerMode::WorkOutsideSelect,
        wait_mid_work: true,
        delay_ms: 0,
        panic_w0: PanicPlan::MidFirstWork,
        last_step_sleep: true,
        skip_tracker_wait: false,
        cancel_root_for_sub1: false,
        abort_mid_work_w0: false,
    };
    run_batch("DOUBT2_PART_C_MID_WORK_PANIC_IDLE", 50, 30, mid_panic, false);
}

fn main() {
    install_panic_hook();
    let arg = std::env::args().nth(1);
    let t_start = Instant::now();
    match arg.as_deref() {
        None | Some("all") => {
            run_controls();
            run_part_a();
            run_part_b();
            run_part_c();
        }
        Some("controls") => run_controls(),
        Some("part-a") => run_part_a(),
        Some("part-b") => run_part_b(),
        Some("part-c") => run_part_c(),
        Some("doubts") => run_doubts(),
        Some(other) => {
            eprintln!(
                "Unknown argument: {other}. Expected: all|controls|part-a|part-b|part-c|doubts"
            );
            std::process::exit(2);
        }
    }
    println!(
        "k11_done elapsed_s={:.3} intentional_panics_suppressed={}",
        t_start.elapsed().as_secs_f64(),
        INTENTIONAL_PANICS.load(Ordering::Relaxed)
    );
}
