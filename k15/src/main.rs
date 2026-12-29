use std::{
    collections::BTreeMap,
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use tokio::sync::{Barrier, Notify, mpsc, oneshot};

struct AliveTracker {
    current: AtomicUsize,
    peak: AtomicUsize,
}

impl AliveTracker {
    fn new() -> Self {
        Self {
            current: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
        }
    }

    fn on_create(&self) {
        let now = self.current.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(now, Ordering::SeqCst);
    }

    fn on_drop(&self) {
        self.current.fetch_sub(1, Ordering::SeqCst);
    }

    fn current(&self) -> usize {
        self.current.load(Ordering::SeqCst)
    }

    fn peak(&self) -> usize {
        self.peak.load(Ordering::SeqCst)
    }
}

struct AliveGuard {
    tracker: Arc<AliveTracker>,
}

impl AliveGuard {
    fn new(tracker: Arc<AliveTracker>) -> Self {
        tracker.on_create();
        Self { tracker }
    }
}

impl Drop for AliveGuard {
    fn drop(&mut self) {
        self.tracker.on_drop();
    }
}

struct Request {
    _guard: AliveGuard,
    reply: oneshot::Sender<()>,
}

#[derive(Clone, Copy, Debug)]
enum SendWay {
    Unbounded,
    Wait,
    Refuse,
    Reserve(u64),
}

impl SendWay {
    fn label(self) -> String {
        match self {
            Self::Unbounded => "Unbounded".to_string(),
            Self::Wait => "Wait".to_string(),
            Self::Refuse => "Refuse".to_string(),
            Self::Reserve(t) => format!("Reserve_{t}ms"),
        }
    }
}

enum CallerOutcome {
    Accepted { e2e_ms: f64, admit_ms: f64 },
    Refused { wait_ms: f64 },
}

struct ScenarioResult {
    accepted: usize,
    refused: usize,
    max_accepted_e2e_ms: Option<f64>,
    max_accepted_admit_ms: Option<f64>,
    max_refused_ms: Option<f64>,
    peak_alive: usize,
    end_alive: usize,
}

fn dur_ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn stats_f64(mut vals: Vec<f64>) -> Option<(f64, f64, f64)> {
    if vals.is_empty() {
        return None;
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    let n = vals.len();
    let min = vals[0];
    let max = vals[n - 1];
    let median = if n % 2 == 1 {
        vals[n / 2]
    } else {
        (vals[n / 2 - 1] + vals[n / 2]) / 2.0
    };
    Some((min, median, max))
}

async fn run_scenario(way: SendWay, num_callers: usize) -> ScenarioResult {
    let tracker = Arc::new(AliveTracker::new());
    let barrier = Arc::new(Barrier::new(num_callers));
    let (ready_tx, ready_rx) = oneshot::channel::<()>();

    let mut caller_handles = Vec::with_capacity(num_callers);

    let actor_handle = match way {
        SendWay::Unbounded => {
            let (tx, mut rx) = mpsc::unbounded_channel::<Request>();
            let actor = tokio::spawn(async move {
                let _ = ready_tx.send(());
                while let Some(req) = rx.recv().await {
                    let Request { _guard, reply } = req;
                    tokio::time::sleep(Duration::from_millis(10)).await;
                    let _ = reply.send(());
                    drop(_guard);
                }
            });
            let _ = ready_rx.await;
            tokio::time::sleep(Duration::from_millis(2)).await;

            for _ in 0..num_callers {
                let tx_c = tx.clone();
                let bar_c = Arc::clone(&barrier);
                let trk_c = Arc::clone(&tracker);
                caller_handles.push(tokio::spawn(async move {
                    bar_c.wait().await;
                    let t0 = Instant::now();
                    let (rtx, rrx) = oneshot::channel();
                    let req = Request {
                        _guard: AliveGuard::new(trk_c),
                        reply: rtx,
                    };
                    tx_c.send(req).expect("unbounded send");
                    let admit_ms = dur_ms(t0.elapsed());
                    rrx.await.expect("actor reply");
                    let e2e_ms = dur_ms(t0.elapsed());
                    CallerOutcome::Accepted { e2e_ms, admit_ms }
                }));
            }
            drop(tx);
            actor
        }
        SendWay::Wait | SendWay::Refuse | SendWay::Reserve(_) => {
            let (tx, mut rx) = mpsc::channel::<Request>(8);
            let actor = tokio::spawn(async move {
                let _ = ready_tx.send(());
                while let Some(req) = rx.recv().await {
                    let Request { _guard, reply } = req;
                    tokio::time::sleep(Duration::from_millis(10)).await;
                    let _ = reply.send(());
                    drop(_guard);
                }
            });
            let _ = ready_rx.await;
            tokio::time::sleep(Duration::from_millis(2)).await;

            for _ in 0..num_callers {
                let tx_c = tx.clone();
                let bar_c = Arc::clone(&barrier);
                let trk_c = Arc::clone(&tracker);
                caller_handles.push(tokio::spawn(async move {
                    bar_c.wait().await;
                    let t0 = Instant::now();
                    match way {
                        SendWay::Wait => {
                            let (rtx, rrx) = oneshot::channel();
                            let req = Request {
                                _guard: AliveGuard::new(trk_c),
                                reply: rtx,
                            };
                            tx_c.send(req).await.expect("bounded send");
                            let admit_ms = dur_ms(t0.elapsed());
                            rrx.await.expect("actor reply");
                            let e2e_ms = dur_ms(t0.elapsed());
                            CallerOutcome::Accepted { e2e_ms, admit_ms }
                        }
                        SendWay::Refuse => {
                            let (rtx, rrx) = oneshot::channel();
                            let req = Request {
                                _guard: AliveGuard::new(trk_c),
                                reply: rtx,
                            };
                            match tx_c.try_send(req) {
                                Ok(()) => {
                                    let admit_ms = dur_ms(t0.elapsed());
                                    rrx.await.expect("actor reply");
                                    let e2e_ms = dur_ms(t0.elapsed());
                                    CallerOutcome::Accepted { e2e_ms, admit_ms }
                                }
                                Err(mpsc::error::TrySendError::Full(returned_req)) => {
                                    drop(returned_req);
                                    let wait_ms = dur_ms(t0.elapsed());
                                    CallerOutcome::Refused { wait_ms }
                                }
                                Err(mpsc::error::TrySendError::Closed(_)) => {
                                    panic!("actor channel closed unexpectedly");
                                }
                            }
                        }
                        SendWay::Reserve(t_ms) => {
                            match tokio::time::timeout(
                                Duration::from_millis(t_ms),
                                tx_c.reserve(),
                            )
                            .await
                            {
                                Ok(Ok(permit)) => {
                                    let (rtx, rrx) = oneshot::channel();
                                    let req = Request {
                                        _guard: AliveGuard::new(trk_c),
                                        reply: rtx,
                                    };
                                    permit.send(req);
                                    let admit_ms = dur_ms(t0.elapsed());
                                    rrx.await.expect("actor reply");
                                    let e2e_ms = dur_ms(t0.elapsed());
                                    CallerOutcome::Accepted { e2e_ms, admit_ms }
                                }
                                Err(_) => {
                                    let wait_ms = dur_ms(t0.elapsed());
                                    CallerOutcome::Refused { wait_ms }
                                }
                                Ok(Err(_)) => {
                                    panic!("actor channel closed unexpectedly during reserve");
                                }
                            }
                        }
                        SendWay::Unbounded => unreachable!(),
                    }
                }));
            }
            drop(tx);
            actor
        }
    };

    let mut accepted = 0usize;
    let mut refused = 0usize;
    let mut max_acc_e2e: Option<f64> = None;
    let mut max_acc_admit: Option<f64> = None;
    let mut max_ref: Option<f64> = None;

    for h in caller_handles {
        match h.await.expect("caller join") {
            CallerOutcome::Accepted { e2e_ms, admit_ms } => {
                accepted += 1;
                max_acc_e2e = Some(max_acc_e2e.map_or(e2e_ms, |m| m.max(e2e_ms)));
                max_acc_admit = Some(max_acc_admit.map_or(admit_ms, |m| m.max(admit_ms)));
            }
            CallerOutcome::Refused { wait_ms } => {
                refused += 1;
                max_ref = Some(max_ref.map_or(wait_ms, |m| m.max(wait_ms)));
            }
        }
    }

    actor_handle.await.expect("actor join");
    let end_alive = tracker.current();
    assert_eq!(end_alive, 0, "all request guards must be dropped at scenario end");

    ScenarioResult {
        accepted,
        refused,
        max_accepted_e2e_ms: max_acc_e2e,
        max_accepted_admit_ms: max_acc_admit,
        max_refused_ms: max_ref,
        peak_alive: tracker.peak(),
        end_alive,
    }
}

fn build_rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .expect("build 4-thread runtime")
}

fn summarize_way(prefix: &str, way: SendWay, results: &[ScenarioResult]) {
    let mut acc_tally: BTreeMap<usize, usize> = BTreeMap::new();
    let mut peak_tally: BTreeMap<usize, usize> = BTreeMap::new();
    let mut acc_e2e = Vec::new();
    let mut acc_admit = Vec::new();
    let mut ref_waits = Vec::new();
    let mut highest_peak = 0usize;

    for r in results {
        *acc_tally.entry(r.accepted).or_insert(0) += 1;
        *peak_tally.entry(r.peak_alive).or_insert(0) += 1;
        highest_peak = highest_peak.max(r.peak_alive);
        if let Some(x) = r.max_accepted_e2e_ms {
            acc_e2e.push(x);
        }
        if let Some(x) = r.max_accepted_admit_ms {
            acc_admit.push(x);
        }
        if let Some(x) = r.max_refused_ms {
            ref_waits.push(x);
        }
    }

    let fmt_opt = |s: Option<(f64, f64, f64)>| match s {
        Some((mn, md, mx)) => format!("min={mn:.3} median={md:.3} max={mx:.3}"),
        None => "N/A".to_string(),
    };

    println!(
        "SUMMARY {prefix}_{}: scenarios={} | accepted_tally={acc_tally:?} | longest_accepted_ms=[{}] | longest_refused_ms=[{}] | highest_peak_alive={highest_peak} | peak_alive_tally={peak_tally:?} | diag_longest_admit_ms=[{}]",
        way.label(),
        results.len(),
        fmt_opt(stats_f64(acc_e2e)),
        fmt_opt(stats_f64(ref_waits)),
        fmt_opt(stats_f64(acc_admit)),
    );
    let _ = io::stdout().flush();
}

fn run_way_scenarios(
    prefix: &str,
    way: SendWay,
    scenarios: usize,
    num_callers: usize,
    fresh_rt_each: bool,
) {
    let label = format!("{prefix}_{}", way.label());
    println!("--- {label} (scenarios={scenarios}, callers={num_callers}, fresh_rt_each={fresh_rt_each}) ---");
    let mut results = Vec::with_capacity(scenarios);

    if fresh_rt_each {
        for s in 1..=scenarios {
            let rt = build_rt();
            let r = rt.block_on(run_scenario(way, num_callers));
            rt.shutdown_timeout(Duration::from_secs(2));
            println!(
                "  {label} scenario={s:02}: accepted={} refused={} max_acc_ms={:?} max_ref_ms={:?} peak_alive={} end_alive={} diag_max_admit_ms={:?}",
                r.accepted,
                r.refused,
                r.max_accepted_e2e_ms.map(|x| format!("{x:.3}")),
                r.max_refused_ms.map(|x| format!("{x:.3}")),
                r.peak_alive,
                r.end_alive,
                r.max_accepted_admit_ms.map(|x| format!("{x:.3}")),
            );
            results.push(r);
        }
    } else {
        let rt = build_rt();
        rt.block_on(async {
            for s in 1..=scenarios {
                let r = run_scenario(way, num_callers).await;
                println!(
                    "  {label} scenario={s:02}: accepted={} refused={} max_acc_ms={:?} max_ref_ms={:?} peak_alive={} end_alive={} diag_max_admit_ms={:?}",
                    r.accepted,
                    r.refused,
                    r.max_accepted_e2e_ms.map(|x| format!("{x:.3}")),
                    r.max_refused_ms.map(|x| format!("{x:.3}")),
                    r.peak_alive,
                    r.end_alive,
                    r.max_accepted_admit_ms.map(|x| format!("{x:.3}")),
                );
                results.push(r);
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        });
        rt.shutdown_timeout(Duration::from_secs(2));
    }

    summarize_way(prefix, way, &results);
}

fn run_controls() {
    println!("=== k15 CONTROLS ===");

    // Control 1: Absent / Low-concurrency no-contention control (4 callers < channel(8))
    println!("--- Control 1: 4 callers (< capacity 8), 5 scenarios each ---");
    for way in [
        SendWay::Unbounded,
        SendWay::Wait,
        SendWay::Refuse,
        SendWay::Reserve(25),
    ] {
        run_way_scenarios("CTRL1_4CALLERS", way, 5, 4, false);
    }

    // Control 2: Present / AliveTracker unit verification
    println!("--- Control 2: AliveTracker deliberate allocation/drop verification ---");
    let tracker = Arc::new(AliveTracker::new());
    let mut guards: Vec<AliveGuard> = (0..17)
        .map(|_| AliveGuard::new(Arc::clone(&tracker)))
        .collect();
    let c_after_17 = tracker.current();
    let p_after_17 = tracker.peak();
    guards.truncate(12);
    let c_after_drop5 = tracker.current();
    let p_after_drop5 = tracker.peak();
    drop(guards);
    let c_after_all = tracker.current();
    let p_after_all = tracker.peak();
    assert_eq!((c_after_17, p_after_17), (17, 17));
    assert_eq!((c_after_drop5, p_after_drop5), (12, 17));
    assert_eq!((c_after_all, p_after_all), (0, 17));
    println!(
        "SUMMARY CTRL2_ALIVE_TRACKER: after_17=(cur={c_after_17},peak={p_after_17}) after_drop5=(cur={c_after_drop5},peak={p_after_drop5}) after_all=(cur={c_after_all},peak={p_after_all})"
    );

    // Control 3: Present / Blocked channel(1) pre-filled with 1 item, 10 callers using Refuse & Reserve(5ms)
    println!("--- Control 3: Blocked channel(1) pre-filled, 10 callers (5 scenarios each) ---");
    let rt = build_rt();
    for (name, reserve_ms) in [("CTRL3_BLOCKED_REFUSE", None), ("CTRL3_BLOCKED_RESERVE_5ms", Some(5u64))] {
        let mut results = Vec::new();
        rt.block_on(async {
            for s in 1..=5 {
                let trk = Arc::new(AliveTracker::new());
                let (tx, mut rx) = mpsc::channel::<Request>(1);
                let release_actor = Arc::new(Notify::new());
                let rel_c = Arc::clone(&release_actor);
                let actor = tokio::spawn(async move {
                    rel_c.notified().await;
                    while let Some(req) = rx.recv().await {
                        let Request { _guard, reply } = req;
                        let _ = reply.send(());
                        drop(_guard);
                    }
                });
                // Pre-fill the single slot before callers start.
                let (pre_tx, pre_rx) = oneshot::channel();
                tx.try_send(Request {
                    _guard: AliveGuard::new(Arc::clone(&trk)),
                    reply: pre_tx,
                })
                .expect("prefill slot");
                assert_eq!(trk.current(), 1);
                assert_eq!(trk.peak(), 1);

                let bar = Arc::new(Barrier::new(10));
                let mut hs = Vec::new();
                for _ in 0..10 {
                    let tx_c = tx.clone();
                    let bar_c = Arc::clone(&bar);
                    let trk_c = Arc::clone(&trk);
                    hs.push(tokio::spawn(async move {
                        bar_c.wait().await;
                        let t0 = Instant::now();
                        match reserve_ms {
                            None => {
                                let (rtx, _rrx) = oneshot::channel();
                                let req = Request {
                                    _guard: AliveGuard::new(trk_c),
                                    reply: rtx,
                                };
                                match tx_c.try_send(req) {
                                    Ok(()) => CallerOutcome::Accepted {
                                        e2e_ms: dur_ms(t0.elapsed()),
                                        admit_ms: dur_ms(t0.elapsed()),
                                    },
                                    Err(mpsc::error::TrySendError::Full(r)) => {
                                        drop(r);
                                        CallerOutcome::Refused {
                                            wait_ms: dur_ms(t0.elapsed()),
                                        }
                                    }
                                    Err(mpsc::error::TrySendError::Closed(_)) => unreachable!(),
                                }
                            }
                            Some(ms) => {
                                match tokio::time::timeout(
                                    Duration::from_millis(ms),
                                    tx_c.reserve(),
                                )
                                .await
                                {
                                    Ok(Ok(permit)) => {
                                        let (rtx, _rrx) = oneshot::channel();
                                        let req = Request {
                                            _guard: AliveGuard::new(trk_c),
                                            reply: rtx,
                                        };
                                        permit.send(req);
                                        CallerOutcome::Accepted {
                                            e2e_ms: dur_ms(t0.elapsed()),
                                            admit_ms: dur_ms(t0.elapsed()),
                                        }
                                    }
                                    Err(_) => CallerOutcome::Refused {
                                        wait_ms: dur_ms(t0.elapsed()),
                                    },
                                    Ok(Err(_)) => unreachable!(),
                                }
                            }
                        }
                    }));
                }

                let mut acc = 0usize;
                let mut ref_n = 0usize;
                let mut max_ref: Option<f64> = None;
                for h in hs {
                    match h.await.unwrap() {
                        CallerOutcome::Accepted { .. } => acc += 1,
                        CallerOutcome::Refused { wait_ms } => {
                            ref_n += 1;
                            max_ref = Some(max_ref.map_or(wait_ms, |m| m.max(wait_ms)));
                        }
                    }
                }
                let cur_before_release = trk.current();
                let peak = trk.peak();

                drop(tx);
                release_actor.notify_one();
                let _ = pre_rx.await;
                actor.await.unwrap();
                let end_alive = trk.current();
                println!(
                    "  {name} scenario={s}: accepted={acc} refused={ref_n} max_ref_ms={:?} peak_alive={peak} cur_before_release={cur_before_release} end_alive={end_alive}",
                    max_ref.map(|x| format!("{x:.3}")),
                );
                results.push((acc, ref_n, max_ref.unwrap_or(0.0), peak, cur_before_release));
            }
        });
        let total_acc: usize = results.iter().map(|r| r.0).sum();
        let total_ref: usize = results.iter().map(|r| r.1).sum();
        let highest_peak = results.iter().map(|r| r.3).max().unwrap_or(0);
        let max_cur_before = results.iter().map(|r| r.4).max().unwrap_or(0);
        let (mn, md, mx) = stats_f64(results.iter().map(|r| r.2).collect()).unwrap_or((0.0, 0.0, 0.0));
        println!(
            "SUMMARY {name}: total_accepted={total_acc}/50 total_refused={total_ref}/50 | longest_refused_ms=[min={mn:.3} median={md:.3} max={mx:.3}] | highest_peak_alive={highest_peak} | max_cur_before_release={max_cur_before}"
        );
    }
    rt.shutdown_timeout(Duration::from_secs(2));
}

fn run_part_a() {
    println!("=== k15 PART A: 50 callers, 4 ways (30 scenarios each) ===");
    for way in [
        SendWay::Unbounded,
        SendWay::Wait,
        SendWay::Refuse,
        SendWay::Reserve(25),
    ] {
        run_way_scenarios("PART_A", way, 30, 50, false);
    }
}

fn run_part_b() {
    println!("=== k15 PART B: 50 callers, Reserve with T = 5, 15, 55, 1000 ms (20 scenarios each) ===");
    for t in [5, 15, 55, 1000] {
        run_way_scenarios("PART_B", SendWay::Reserve(t), 20, 50, false);
    }
}

fn run_doubts() {
    println!("=== k15 DOUBT CHECKS: Fresh 4-thread runtime per scenario ===");
    run_way_scenarios("DOUBT_FRESH_RT", SendWay::Refuse, 10, 50, true);
    run_way_scenarios("DOUBT_FRESH_RT", SendWay::Reserve(25), 10, 50, true);
}

fn main() {
    let arg = std::env::args().nth(1);
    let t_start = Instant::now();
    match arg.as_deref() {
        None | Some("all") => {
            run_controls();
            run_part_a();
            run_part_b();
        }
        Some("controls") => run_controls(),
        Some("part-a") => run_part_a(),
        Some("part-b") => run_part_b(),
        Some("doubts") => run_doubts(),
        Some(other) => {
            eprintln!("Unknown argument: {other}. Expected: all|controls|part-a|part-b|doubts");
            std::process::exit(2);
        }
    }
    println!("k15_done elapsed_s={:.3}", t_start.elapsed().as_secs_f64());
}
