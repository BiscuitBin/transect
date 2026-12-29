use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use tokio::runtime::Builder;
use tokio::sync::{Notify, watch};
use tokio::task::JoinSet;

const PANIC_SENTINEL: &str = "k12_intentional_panic";
const UNSET_NS: u64 = u64::MAX;

static QUIET_INTENTIONAL_PANICS: AtomicBool = AtomicBool::new(false);
static INTENTIONAL_PANIC_COUNT: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, PartialEq, Eq)]
enum FailureMode {
    Error,
    Panic,
}

impl FailureMode {
    fn as_str(self) -> &'static str {
        match self {
            FailureMode::Error => "error",
            FailureMode::Panic => "panic",
        }
    }
}

struct Guard {
    held: Arc<AtomicUsize>,
    epoch: Instant,
    zero_at_nanos: Arc<AtomicU64>,
    zero_notify: Arc<Notify>,
}

impl Guard {
    fn new(
        held: Arc<AtomicUsize>,
        epoch: Instant,
        zero_at_nanos: Arc<AtomicU64>,
        zero_notify: Arc<Notify>,
    ) -> Self {
        held.fetch_add(1, Ordering::SeqCst);
        Self {
            held,
            epoch,
            zero_at_nanos,
            zero_notify,
        }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if self.held.fetch_sub(1, Ordering::SeqCst) == 1 {
            let ns = self.epoch.elapsed().as_nanos() as u64;
            self.zero_at_nanos.store(ns, Ordering::SeqCst);
            self.zero_notify.notify_waiters();
        }
    }
}

struct FirstPollSignal<F> {
    inner: Pin<Box<F>>,
    signaled: bool,
    flag: Arc<AtomicBool>,
    notify: Arc<Notify>,
    epoch: Instant,
    started_at_ns: Arc<AtomicU64>,
}

impl<F: Future> Future for FirstPollSignal<F> {
    type Output = F::Output;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let res = self.inner.as_mut().poll(cx);
        if !self.signaled {
            self.signaled = true;
            self.started_at_ns
                .store(self.epoch.elapsed().as_nanos() as u64, Ordering::SeqCst);
            self.flag.store(true, Ordering::SeqCst);
            self.notify.notify_waiters();
        }
        res
    }
}

async fn wait_atomic_eq(counter: &AtomicUsize, target: usize, notify: &Notify) {
    loop {
        let fut = notify.notified();
        tokio::pin!(fut);
        fut.as_mut().enable();
        if counter.load(Ordering::SeqCst) == target {
            return;
        }
        fut.await;
    }
}

async fn wait_flag_true(flag: &AtomicBool, notify: &Notify) {
    loop {
        let fut = notify.notified();
        tokio::pin!(fut);
        fut.as_mut().enable();
        if flag.load(Ordering::SeqCst) {
            return;
        }
        fut.await;
    }
}

async fn wait_zero_timestamp(zero_at_nanos: &AtomicU64, notify: &Notify) -> u64 {
    loop {
        let fut = notify.notified();
        tokio::pin!(fut);
        fut.as_mut().enable();
        let v = zero_at_nanos.load(Ordering::SeqCst);
        if v != UNSET_NS {
            return v;
        }
        fut.await;
    }
}

fn stats_f64(mut vals: Vec<f64>) -> (f64, f64, f64) {
    assert!(!vals.is_empty());
    vals.sort_by(|a, b| a.total_cmp(b));
    let min = vals[0];
    let max = vals[vals.len() - 1];
    let mid = vals.len() / 2;
    let median = if vals.len() % 2 == 1 {
        vals[mid]
    } else {
        (vals[mid - 1] + vals[mid]) / 2.0
    };
    (min, median, max)
}

fn ns_to_ms(ns: u64) -> f64 {
    ns as f64 / 1_000_000.0
}

fn ns_to_us(ns: u64) -> f64 {
    ns as f64 / 1_000.0
}

fn spawn_five_tasks(
    set: &mut JoinSet<Result<(), &'static str>>,
    mode: Option<FailureMode>,
    epoch: Instant,
    held: &Arc<AtomicUsize>,
    zero_at_nanos: &Arc<AtomicU64>,
    zero_notify: &Arc<Notify>,
    ready: &Arc<AtomicUsize>,
    all_ready: &Arc<Notify>,
    start_rx: &watch::Receiver<bool>,
    completed_workers: &Arc<AtomicUsize>,
    blocking_worker0_ms: Option<u64>,
) {
    // 4 worker tasks sleeping 10 x 50 ms
    for w in 0..4usize {
        let held_c = Arc::clone(held);
        let zero_ns_c = Arc::clone(zero_at_nanos);
        let zero_n_c = Arc::clone(zero_notify);
        let ready_c = Arc::clone(ready);
        let all_ready_c = Arc::clone(all_ready);
        let mut rx = start_rx.clone();
        let completed_c = Arc::clone(completed_workers);
        let block_ms = if w == 0 { blocking_worker0_ms } else { None };
        set.spawn(async move {
            let _guard = Guard::new(held_c, epoch, zero_ns_c, zero_n_c);
            if ready_c.fetch_add(1, Ordering::SeqCst) + 1 == 5 {
                all_ready_c.notify_waiters();
            }
            let _ = rx.wait_for(|&go| go).await;
            if let Some(ms) = block_ms {
                std::thread::sleep(Duration::from_millis(ms));
            }
            for _ in 0..10 {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            completed_c.fetch_add(1, Ordering::SeqCst);
            Ok(())
        });
    }

    // 5th task: fails after 30 ms (or sleeps 10 x 50 ms if mode is None for absent control)
    {
        let held_c = Arc::clone(held);
        let zero_ns_c = Arc::clone(zero_at_nanos);
        let zero_n_c = Arc::clone(zero_notify);
        let ready_c = Arc::clone(ready);
        let all_ready_c = Arc::clone(all_ready);
        let mut rx = start_rx.clone();
        set.spawn(async move {
            let _guard = Guard::new(held_c, epoch, zero_ns_c, zero_n_c);
            if ready_c.fetch_add(1, Ordering::SeqCst) + 1 == 5 {
                all_ready_c.notify_waiters();
            }
            let _ = rx.wait_for(|&go| go).await;
            match mode {
                Some(FailureMode::Error) => {
                    tokio::time::sleep(Duration::from_millis(30)).await;
                    Err("boom")
                }
                Some(FailureMode::Panic) => {
                    tokio::time::sleep(Duration::from_millis(30)).await;
                    panic!("{PANIC_SENTINEL}");
                }
                None => {
                    for _ in 0..10 {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                    Ok(())
                }
            }
        });
    }
}

async fn run_part_a_once(
    mode: FailureMode,
    blocking_worker0_ms: Option<u64>,
    extra_parent_guard_ms: Option<u64>,
) -> (f64, usize, usize, Option<f64>) {
    let epoch = Instant::now();
    let held = Arc::new(AtomicUsize::new(0));
    let zero_at_nanos = Arc::new(AtomicU64::new(UNSET_NS));
    let zero_notify = Arc::new(Notify::new());
    let ready = Arc::new(AtomicUsize::new(0));
    let all_ready = Arc::new(Notify::new());
    let completed = Arc::new(AtomicUsize::new(0));
    let (start_tx, start_rx) = watch::channel(false);

    let extra_guard = extra_parent_guard_ms.map(|_| {
        Guard::new(
            Arc::clone(&held),
            epoch,
            Arc::clone(&zero_at_nanos),
            Arc::clone(&zero_notify),
        )
    });

    let mut set = JoinSet::new();
    spawn_five_tasks(
        &mut set,
        Some(mode),
        epoch,
        &held,
        &zero_at_nanos,
        &zero_notify,
        &ready,
        &all_ready,
        &start_rx,
        &completed,
        blocking_worker0_ms,
    );

    wait_atomic_eq(&ready, 5, &all_ready).await;
    let expected_held = if extra_guard.is_some() { 6 } else { 5 };
    assert_eq!(held.load(Ordering::SeqCst), expected_held);

    let t_release = Instant::now();
    start_tx.send(true).expect("send start");

    let mut saw_failure = false;
    while let Some(res) = set.join_next().await {
        match (mode, res) {
            (FailureMode::Error, Ok(Err(_))) => {
                saw_failure = true;
                break;
            }
            (FailureMode::Panic, Err(je)) if je.is_panic() => {
                saw_failure = true;
                break;
            }
            (_, other) => panic!("unexpected join_next result in Part A: {other:?}"),
        }
    }
    assert!(saw_failure);

    set.shutdown().await;
    let elapsed_ms = t_release.elapsed().as_secs_f64() * 1000.0;
    let t_after_shutdown_ns = epoch.elapsed().as_nanos() as u64;
    let held_after_shutdown = held.load(Ordering::SeqCst);
    let completed_workers = completed.load(Ordering::SeqCst);

    let extra_delay_ms = if let (Some(g), Some(delay_ms)) = (extra_guard, extra_parent_guard_ms) {
        tokio::spawn(async move {
            let _g = g;
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        });
        let z = wait_zero_timestamp(&zero_at_nanos, &zero_notify).await;
        assert_eq!(held.load(Ordering::SeqCst), 0);
        Some(ns_to_ms(z.saturating_sub(t_after_shutdown_ns)))
    } else {
        let _ = wait_zero_timestamp(&zero_at_nanos, &zero_notify).await;
        assert_eq!(held.load(Ordering::SeqCst), 0);
        None
    };

    (elapsed_ms, held_after_shutdown, completed_workers, extra_delay_ms)
}

async fn run_part_b_once(
    mode: FailureMode,
    blocking_worker0_ms: Option<u64>,
    spin_after_drop_ms: Option<u64>,
) -> (usize, usize, u64, usize) {
    let epoch = Instant::now();
    let held = Arc::new(AtomicUsize::new(0));
    let zero_at_nanos = Arc::new(AtomicU64::new(UNSET_NS));
    let zero_notify = Arc::new(Notify::new());
    let ready = Arc::new(AtomicUsize::new(0));
    let all_ready = Arc::new(Notify::new());
    let completed = Arc::new(AtomicUsize::new(0));
    let (start_tx, start_rx) = watch::channel(false);

    let mut set = JoinSet::new();
    spawn_five_tasks(
        &mut set,
        Some(mode),
        epoch,
        &held,
        &zero_at_nanos,
        &zero_notify,
        &ready,
        &all_ready,
        &start_rx,
        &completed,
        blocking_worker0_ms,
    );

    wait_atomic_eq(&ready, 5, &all_ready).await;
    assert_eq!(held.load(Ordering::SeqCst), 5);
    start_tx.send(true).expect("send start");

    let mut saw_failure = false;
    while let Some(res) = set.join_next().await {
        match (mode, res) {
            (FailureMode::Error, Ok(Err(_))) => {
                saw_failure = true;
                break;
            }
            (FailureMode::Panic, Err(je)) if je.is_panic() => {
                saw_failure = true;
                break;
            }
            (_, other) => panic!("unexpected join_next result in Part B: {other:?}"),
        }
    }
    assert!(saw_failure);
    let held_before_drop = held.load(Ordering::SeqCst);

    drop(set);
    let t_after_drop_ns = epoch.elapsed().as_nanos() as u64;
    let held_after_drop = held.load(Ordering::SeqCst);

    if let Some(spin_ms) = spin_after_drop_ms {
        let spin_start = Instant::now();
        while spin_start.elapsed() < Duration::from_millis(spin_ms) {
            std::hint::spin_loop();
        }
    }

    let z_ns = tokio::time::timeout(
        Duration::from_secs(5),
        wait_zero_timestamp(&zero_at_nanos, &zero_notify),
    )
    .await
    .expect("timed out waiting for guards to reach zero in Part B");
    assert_eq!(held.load(Ordering::SeqCst), 0);

    let delay_ns = if held_after_drop == 0 {
        0
    } else {
        z_ns.saturating_sub(t_after_drop_ns)
    };
    let completed_workers = completed.load(Ordering::SeqCst);
    (held_before_drop, held_after_drop, delay_ns, completed_workers)
}

async fn run_part_c_once(mode: FailureMode) -> (f64, usize, usize, usize, f64, usize, f64) {
    let epoch = Instant::now();
    let held = Arc::new(AtomicUsize::new(0));
    let zero_at_nanos = Arc::new(AtomicU64::new(UNSET_NS));
    let zero_notify = Arc::new(Notify::new());
    let ready = Arc::new(AtomicUsize::new(0));
    let all_ready = Arc::new(Notify::new());
    let completed = Arc::new(AtomicUsize::new(0));
    let (start_tx, start_rx) = watch::channel(false);

    // Separate tracking for the detached tokio::spawn task
    let det_held = Arc::new(AtomicUsize::new(0));
    let det_zero_ns = Arc::new(AtomicU64::new(UNSET_NS));
    let det_zero_notify = Arc::new(Notify::new());
    let det_sleeping = Arc::new(AtomicBool::new(false));
    let det_sleeping_notify = Arc::new(Notify::new());
    let det_sleep_start_ns = Arc::new(AtomicU64::new(UNSET_NS));
    let det_completed = Arc::new(AtomicUsize::new(0));

    let mut set = JoinSet::new();

    // 4 JoinSet workers; worker 0 spawns the detached task via plain tokio::spawn
    for w in 0..4usize {
        let held_c = Arc::clone(&held);
        let zero_ns_c = Arc::clone(&zero_at_nanos);
        let zero_n_c = Arc::clone(&zero_notify);
        let ready_c = Arc::clone(&ready);
        let all_ready_c = Arc::clone(&all_ready);
        let mut rx = start_rx.clone();
        let completed_c = Arc::clone(&completed);

        let det_held_c = Arc::clone(&det_held);
        let det_zero_ns_c = Arc::clone(&det_zero_ns);
        let det_zero_n_c = Arc::clone(&det_zero_notify);
        let det_sleeping_c = Arc::clone(&det_sleeping);
        let det_sleeping_n_c = Arc::clone(&det_sleeping_notify);
        let det_sleep_start_c = Arc::clone(&det_sleep_start_ns);
        let det_completed_c = Arc::clone(&det_completed);

        set.spawn(async move {
            let _guard = Guard::new(held_c, epoch, zero_ns_c, zero_n_c);
            if w == 0 {
                tokio::spawn(async move {
                    let _det_guard = Guard::new(det_held_c, epoch, det_zero_ns_c, det_zero_n_c);
                    FirstPollSignal {
                        inner: Box::pin(tokio::time::sleep(Duration::from_millis(50))),
                        signaled: false,
                        flag: det_sleeping_c,
                        notify: det_sleeping_n_c,
                        epoch,
                        started_at_ns: det_sleep_start_c,
                    }
                    .await;
                    for _ in 0..9 {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                    det_completed_c.fetch_add(1, Ordering::SeqCst);
                });
            }
            if ready_c.fetch_add(1, Ordering::SeqCst) + 1 == 5 {
                all_ready_c.notify_waiters();
            }
            let _ = rx.wait_for(|&go| go).await;
            for _ in 0..10 {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            completed_c.fetch_add(1, Ordering::SeqCst);
            Ok(())
        });
    }

    // 5th task: fails after 30 ms
    {
        let held_c = Arc::clone(&held);
        let zero_ns_c = Arc::clone(&zero_at_nanos);
        let zero_n_c = Arc::clone(&zero_notify);
        let ready_c = Arc::clone(&ready);
        let all_ready_c = Arc::clone(&all_ready);
        let mut rx = start_rx.clone();
        set.spawn(async move {
            let _guard = Guard::new(held_c, epoch, zero_ns_c, zero_n_c);
            if ready_c.fetch_add(1, Ordering::SeqCst) + 1 == 5 {
                all_ready_c.notify_waiters();
            }
            let _ = rx.wait_for(|&go| go).await;
            tokio::time::sleep(Duration::from_millis(30)).await;
            match mode {
                FailureMode::Error => Err("boom"),
                FailureMode::Panic => panic!("{PANIC_SENTINEL}"),
            }
        });
    }

    // Wait until all 5 JoinSet tasks hold their guards AND the detached task holds its guard and has begun sleeping
    wait_atomic_eq(&ready, 5, &all_ready).await;
    wait_flag_true(&det_sleeping, &det_sleeping_notify).await;
    assert_eq!(held.load(Ordering::SeqCst), 5);
    assert_eq!(det_held.load(Ordering::SeqCst), 1);

    let t_release_ns = epoch.elapsed().as_nanos() as u64;
    let t_release = Instant::now();
    let det_lead_ms = ns_to_ms(t_release_ns.saturating_sub(det_sleep_start_ns.load(Ordering::SeqCst)));
    start_tx.send(true).expect("send start");

    let mut saw_failure = false;
    while let Some(res) = set.join_next().await {
        match (mode, res) {
            (FailureMode::Error, Ok(Err(_))) => {
                saw_failure = true;
                break;
            }
            (FailureMode::Panic, Err(je)) if je.is_panic() => {
                saw_failure = true;
                break;
            }
            (_, other) => panic!("unexpected join_next result in Part C: {other:?}"),
        }
    }
    assert!(saw_failure);

    set.shutdown().await;
    let shutdown_ms = t_release.elapsed().as_secs_f64() * 1000.0;
    let t_shutdown_ns = epoch.elapsed().as_nanos() as u64;
    let held_after_shutdown = held.load(Ordering::SeqCst);
    let det_held_after_shutdown = det_held.load(Ordering::SeqCst);
    let completed_workers = completed.load(Ordering::SeqCst);

    let _ = wait_zero_timestamp(&zero_at_nanos, &zero_notify).await;
    let det_drop_ns = tokio::time::timeout(
        Duration::from_secs(5),
        wait_zero_timestamp(&det_zero_ns, &det_zero_notify),
    )
    .await
    .expect("timed out waiting for detached task to drop guard");
    assert_eq!(det_held.load(Ordering::SeqCst), 0);

    let det_after_shutdown_ms = (det_drop_ns as i128 - t_shutdown_ns as i128) as f64 / 1_000_000.0;
    let det_comp = det_completed.load(Ordering::SeqCst);

    (
        shutdown_ms,
        held_after_shutdown,
        completed_workers,
        det_held_after_shutdown,
        det_after_shutdown_ms,
        det_comp,
        det_lead_ms,
    )
}

async fn run_control_absent_no_failure() -> (f64, usize, usize) {
    let epoch = Instant::now();
    let held = Arc::new(AtomicUsize::new(0));
    let zero_at_nanos = Arc::new(AtomicU64::new(UNSET_NS));
    let zero_notify = Arc::new(Notify::new());
    let ready = Arc::new(AtomicUsize::new(0));
    let all_ready = Arc::new(Notify::new());
    let completed = Arc::new(AtomicUsize::new(0));
    let (start_tx, start_rx) = watch::channel(false);

    let mut set = JoinSet::new();
    spawn_five_tasks(
        &mut set,
        None,
        epoch,
        &held,
        &zero_at_nanos,
        &zero_notify,
        &ready,
        &all_ready,
        &start_rx,
        &completed,
        None,
    );

    wait_atomic_eq(&ready, 5, &all_ready).await;
    assert_eq!(held.load(Ordering::SeqCst), 5);
    let t_release = Instant::now();
    start_tx.send(true).expect("send start");

    while let Some(res) = set.join_next().await {
        res.expect("join ok").expect("task ok");
    }
    set.shutdown().await;
    let elapsed_ms = t_release.elapsed().as_secs_f64() * 1000.0;
    let held_after = held.load(Ordering::SeqCst);
    let comp = completed.load(Ordering::SeqCst);
    let _ = wait_zero_timestamp(&zero_at_nanos, &zero_notify).await;
    (elapsed_ms, held_after, comp)
}

fn main() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let is_intentional = info
            .payload()
            .downcast_ref::<&str>()
            .is_some_and(|s| *s == PANIC_SENTINEL)
            || info
                .payload()
                .downcast_ref::<String>()
                .is_some_and(|s| s == PANIC_SENTINEL);
        if is_intentional {
            INTENTIONAL_PANIC_COUNT.fetch_add(1, Ordering::SeqCst);
            if QUIET_INTENTIONAL_PANICS.load(Ordering::SeqCst) {
                return;
            }
        }
        default_hook(info);
    }));

    let rt = Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("build tokio multi-thread runtime");

    println!(
        "k12_build_profile: debug_assertions={}",
        cfg!(debug_assertions)
    );
    println!("k12_runtime: multi_thread worker_threads=2");

    rt.block_on(async {
        QUIET_INTENTIONAL_PANICS.store(true, Ordering::SeqCst);

        // === CONTROLS ===
        println!("\n=== SECTION 1: CONTROLS ===");
        for r in 1..=3 {
            let (ms, h, comp) = run_control_absent_no_failure().await;
            println!("control1_absent_no_failure run={r} elapsed_ms={ms:.3} held_after={h} completed_workers={comp}");
        }
        for r in 1..=3 {
            let (ms, h, comp, extra_ms) =
                run_part_a_once(FailureMode::Error, None, Some(20)).await;
            println!(
                "control2_present_extra_guard run={r} shutdown_ms={ms:.3} held_after_shutdown={h} completed_workers={comp} delay_to_zero_ms={:.3}",
                extra_ms.unwrap()
            );
        }
        for r in 1..=3 {
            let (ms, h, comp, _) =
                run_part_a_once(FailureMode::Error, Some(80), None).await;
            println!("control3a_present_blocking_shutdown run={r} shutdown_ms={ms:.3} held_after_shutdown={h} completed_workers={comp}");
        }
        for r in 1..=3 {
            let (h_before, h_after, delay_ns, comp) =
                run_part_b_once(FailureMode::Error, Some(80), None).await;
            println!(
                "control3b_present_blocking_drop run={r} held_before_drop={h_before} held_after_drop={h_after} delay_ms={:.3} completed_workers={comp}",
                ns_to_ms(delay_ns)
            );
        }

        // === PART A ===
        println!("\n=== SECTION 2: PART A (JoinSet::shutdown().await, 50 error + 50 panic) ===");
        for mode in [FailureMode::Error, FailureMode::Panic] {
            let mut times_ms = Vec::with_capacity(50);
            let mut max_held = 0usize;
            let mut sum_held = 0usize;
            let mut total_completed = 0usize;
            for r in 1..=50 {
                let (ms, h, comp, _) = run_part_a_once(mode, None, None).await;
                times_ms.push(ms);
                max_held = max_held.max(h);
                sum_held += h;
                total_completed += comp;
                println!(
                    "part_a mode={} run={r:02} elapsed_ms={ms:.3} held_after_shutdown={h} completed_workers={comp}",
                    mode.as_str()
                );
            }
            let (min, med, max) = stats_f64(times_ms);
            println!(
                "summary_part_a mode={} runs=50 min_ms={min:.3} median_ms={med:.3} max_ms={max:.3} sum_held_after_shutdown={sum_held} max_held_after_shutdown={max_held} total_workers_completed={total_completed}",
                mode.as_str()
            );
        }

        // === PART B ===
        println!("\n=== SECTION 3: PART B (drop(JoinSet), 350 error + 350 panic) ===");
        for mode in [FailureMode::Error, FailureMode::Panic] {
            let mut held_positive_trials = 0usize;
            let mut all_delays_ms = Vec::with_capacity(350);
            let mut pos_delays_ms = Vec::new();
            let mut pos_delays_us = Vec::new();
            let mut held_hist = [0usize; 6];
            let mut total_completed = 0usize;
            for r in 1..=350 {
                let (h_before, h_after, delay_ns, comp) =
                    run_part_b_once(mode, None, None).await;
                let d_ms = ns_to_ms(delay_ns);
                all_delays_ms.push(d_ms);
                if h_after > 0 {
                    held_positive_trials += 1;
                    pos_delays_ms.push(d_ms);
                    pos_delays_us.push(ns_to_us(delay_ns));
                }
                if h_after < held_hist.len() {
                    held_hist[h_after] += 1;
                }
                total_completed += comp;
                println!(
                    "part_b mode={} trial={r:03} held_before_drop={h_before} held_after_drop={h_after} delay_us={:.1} delay_ms={d_ms:.4} completed_workers={comp}",
                    mode.as_str(),
                    ns_to_us(delay_ns)
                );
            }
            let (all_min, all_med, all_max) = stats_f64(all_delays_ms);
            println!(
                "summary_part_b mode={} trials=350 held_positive_trials={held_positive_trials} held_hist={held_hist:?} total_workers_completed={total_completed} all_trials_delay_ms=(min={all_min:.4}, median={all_med:.4}, max={all_max:.4})",
                mode.as_str()
            );
            if !pos_delays_ms.is_empty() {
                let (pmin, pmed, pmax) = stats_f64(pos_delays_ms);
                let (umin, umed, umax) = stats_f64(pos_delays_us);
                println!(
                    "summary_part_b_positive_only mode={} count={} delay_ms=(min={pmin:.4}, median={pmed:.4}, max={pmax:.4}) delay_us=(min={umin:.1}, median={umed:.1}, max={umax:.1})",
                    mode.as_str(),
                    held_positive_trials
                );
            }
        }

        // === PART C ===
        println!("\n=== SECTION 4: PART C (detached tokio::spawn task, 30 error + 30 panic) ===");
        for mode in [FailureMode::Error, FailureMode::Panic] {
            let mut shutdown_times = Vec::with_capacity(30);
            let mut det_after_times = Vec::with_capacity(30);
            let mut det_still_running = 0usize;
            let mut det_completed_runs = 0usize;
            let mut max_joinset_held = 0usize;
            let mut joinset_workers_completed = 0usize;
            for r in 1..=30 {
                let (s_ms, h_js, comp_js, h_det, det_after_ms, det_comp, det_lead_ms) =
                    run_part_c_once(mode).await;
                shutdown_times.push(s_ms);
                det_after_times.push(det_after_ms);
                if h_det > 0 {
                    det_still_running += 1;
                }
                det_completed_runs += det_comp;
                max_joinset_held = max_joinset_held.max(h_js);
                joinset_workers_completed += comp_js;
                println!(
                    "part_c mode={} run={r:02} shutdown_ms={s_ms:.3} joinset_held={h_js} joinset_completed={comp_js} detached_held_at_shutdown={h_det} detached_after_shutdown_ms={det_after_ms:.3} detached_completed={det_comp} detached_lead_ms={det_lead_ms:.3}",
                    mode.as_str()
                );
            }
            let (smin, smed, smax) = stats_f64(shutdown_times);
            let (dmin, dmed, dmax) = stats_f64(det_after_times);
            println!(
                "summary_part_c mode={} runs=30 shutdown_ms=(min={smin:.3}, median={smed:.3}, max={smax:.3}) max_joinset_held={max_joinset_held} joinset_workers_completed={joinset_workers_completed} detached_still_running_at_shutdown={det_still_running}/30 detached_completed={det_completed_runs}/30 detached_after_shutdown_ms=(min={dmin:.3}, median={dmed:.3}, max={dmax:.3})",
                mode.as_str()
            );
        }

        // === DOUBT CHECKS ===
        println!("\n=== SECTION 5: DOUBT CHECKS ===");
        // Doubt check 1: Part B parent inside tokio::spawn (worker thread) vs block_on (main thread)
        {
            let mut held_pos = 0usize;
            let mut delays_us = Vec::with_capacity(30);
            for _ in 0..30 {
                let (_, h_after, delay_ns, _) =
                    tokio::spawn(run_part_b_once(FailureMode::Error, None, None))
                        .await
                        .expect("spawned parent ok");
                if h_after > 0 {
                    held_pos += 1;
                }
                delays_us.push(ns_to_us(delay_ns));
            }
            let (min, med, max) = stats_f64(delays_us);
            println!("doubt_check_1_part_b_parent_on_worker trials=30 held_positive={held_pos} delay_us=(min={min:.1}, median={med:.1}, max={max:.1})");
        }

        // Doubt check 2: Part B parent does 2 ms synchronous CPU work right after drop(set) (on worker thread)
        {
            let mut held_pos = 0usize;
            let mut delays_us = Vec::with_capacity(30);
            for _ in 0..30 {
                let (_, h_after, delay_ns, _) =
                    tokio::spawn(run_part_b_once(FailureMode::Error, None, Some(2)))
                        .await
                        .expect("spawned parent ok");
                if h_after > 0 {
                    held_pos += 1;
                }
                delays_us.push(ns_to_us(delay_ns));
            }
            let (min, med, max) = stats_f64(delays_us);
            println!("doubt_check_2_part_b_parent_on_worker_spin2ms trials=30 held_positive={held_pos} delay_us=(min={min:.1}, median={med:.1}, max={max:.1})");
        }

        // Doubt check 3: Unmodified default panic hook (stderr enabled) for 10 Part A + 20 Part B panic runs
        QUIET_INTENTIONAL_PANICS.store(false, Ordering::SeqCst);
        {
            let mut times_ms = Vec::with_capacity(10);
            let mut sum_held = 0usize;
            for _ in 0..10 {
                let (ms, h, _, _) = run_part_a_once(FailureMode::Panic, None, None).await;
                times_ms.push(ms);
                sum_held += h;
            }
            let (min, med, max) = stats_f64(times_ms);
            println!("doubt_check_3a_default_panic_hook_part_a runs=10 min_ms={min:.3} median_ms={med:.3} max_ms={max:.3} sum_held={sum_held}");
        }
        {
            let mut held_pos = 0usize;
            let mut delays_us = Vec::with_capacity(20);
            for _ in 0..20 {
                let (_, h_after, delay_ns, _) =
                    run_part_b_once(FailureMode::Panic, None, None).await;
                if h_after > 0 {
                    held_pos += 1;
                }
                delays_us.push(ns_to_us(delay_ns));
            }
            let (min, med, max) = stats_f64(delays_us);
            println!("doubt_check_3b_default_panic_hook_part_b trials=20 held_positive={held_pos} delay_us=(min={min:.1}, median={med:.1}, max={max:.1})");
        }
        QUIET_INTENTIONAL_PANICS.store(true, Ordering::SeqCst);
        println!(
            "total_intentional_panics_observed: {}",
            INTENTIONAL_PANIC_COUNT.load(Ordering::SeqCst)
        );
    });
}
