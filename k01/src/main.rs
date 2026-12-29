use std::env;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use tokio::sync::{Barrier, mpsc, oneshot};

const MAILBOX_CAP: usize = 4;
const WINDOW_MS: u64 = 35;
const EXTENDED_WATCH_A_MS: u64 = 3_000;
const EXTENDED_WATCH_A_LIMIT_PER_RUN: usize = 3;
const PART_A_TRIALS: usize = 2_000;
const PART_A_RUNS: usize = 5;
const PART_B_TRIALS: usize = 200;
const PART_B_LONG_TRIALS: usize = 5;
const PART_B_LONG_WATCH_MS: u64 = 5_000;
const PART_C_TRIALS: usize = 200;
const PART_C_PEER_TIMEOUT_MS: u64 = 40;
const PART_C_SAFEGUARD_MS: u64 = 500;

const PHASE_IDLE: u8 = 0;
const PHASE_AWAITING_PEER: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TriggerError {
    PeerTimedOut,
    PeerChannelClosed,
}

enum Msg {
    Trigger {
        reply: oneshot::Sender<Result<u64, TriggerError>>,
    },
    Query {
        reply: oneshot::Sender<u64>,
    },
}

#[derive(Debug, Clone, Copy)]
enum ActorMode {
    Normal,
    OneWayNoQuery,
    NeverReply,
    SleepOnQuery(Duration),
}

async fn run_actor(
    token: u64,
    mut rx: mpsc::Receiver<Msg>,
    peer_tx: mpsc::Sender<Msg>,
    mut overlap_barrier: Option<Arc<Barrier>>,
    peer_timeout: Option<Duration>,
    phase: Option<Arc<AtomicU8>>,
    mode: ActorMode,
) {
    while let Some(msg) = rx.recv().await {
        match msg {
            Msg::Trigger { reply } => match mode {
                ActorMode::OneWayNoQuery => {
                    let _ = reply.send(Ok(token));
                }
                ActorMode::NeverReply => {
                    std::future::pending::<()>().await;
                }
                ActorMode::Normal | ActorMode::SleepOnQuery(_) => {
                    if let Some(barrier) = overlap_barrier.take() {
                        barrier.wait().await;
                    }
                    let (qtx, qrx) = oneshot::channel();
                    if peer_tx.send(Msg::Query { reply: qtx }).await.is_err() {
                        let _ = reply.send(Err(TriggerError::PeerChannelClosed));
                        continue;
                    }
                    if let Some(ref p) = phase {
                        p.store(PHASE_AWAITING_PEER, Ordering::Relaxed);
                    }
                    let res = match peer_timeout {
                        Some(limit) => match tokio::time::timeout(limit, qrx).await {
                            Ok(Ok(val)) => Ok(val),
                            Ok(Err(_)) => Err(TriggerError::PeerChannelClosed),
                            Err(_) => Err(TriggerError::PeerTimedOut),
                        },
                        None => match qrx.await {
                            Ok(val) => Ok(val),
                            Err(_) => Err(TriggerError::PeerChannelClosed),
                        },
                    };
                    if let Some(ref p) = phase {
                        p.store(PHASE_IDLE, Ordering::Relaxed);
                    }
                    let _ = reply.send(res);
                }
            },
            Msg::Query { reply } => {
                if let ActorMode::SleepOnQuery(delay) = mode {
                    tokio::time::sleep(delay).await;
                }
                let _ = reply.send(token);
            }
        }
    }
}

struct TrialOutcome {
    res_a: Option<Result<u64, TriggerError>>,
    res_b: Option<Result<u64, TriggerError>>,
    elapsed_last: Option<Duration>,
    elapsed_last_ok: Option<Duration>,
    wait_cycle_at_window: bool,
    phase_a_at_window: u8,
    phase_b_at_window: u8,
    queued_a_at_window: usize,
    queued_b_at_window: usize,
    extended_watched: bool,
    completed_during_extended: bool,
    followup_res: Option<Option<Result<u64, TriggerError>>>,
    followup_elapsed: Option<Duration>,
}

struct TrialConfig {
    mode_a: ActorMode,
    mode_b: ActorMode,
    use_actor_barrier: bool,
    peer_timeout: Option<Duration>,
    window: Duration,
    extended_watch: Option<Duration>,
    use_phase_probe: bool,
    prewarm_query: bool,
    send_followup_trigger: bool,
    single_trigger_a_only: bool,
}

async fn run_trial(cfg: &TrialConfig) -> TrialOutcome {
    let (tx_a, rx_a) = mpsc::channel::<Msg>(MAILBOX_CAP);
    let (tx_b, rx_b) = mpsc::channel::<Msg>(MAILBOX_CAP);

    let overlap_barrier = if cfg.use_actor_barrier {
        Some(Arc::new(Barrier::new(2)))
    } else {
        None
    };

    let phase_a = if cfg.use_phase_probe {
        Some(Arc::new(AtomicU8::new(PHASE_IDLE)))
    } else {
        None
    };
    let phase_b = if cfg.use_phase_probe {
        Some(Arc::new(AtomicU8::new(PHASE_IDLE)))
    } else {
        None
    };

    let handle_a = tokio::spawn(run_actor(
        1,
        rx_a,
        tx_b.clone(),
        overlap_barrier.clone(),
        cfg.peer_timeout,
        phase_a.clone(),
        cfg.mode_a,
    ));
    let handle_b = tokio::spawn(run_actor(
        2,
        rx_b,
        tx_a.clone(),
        overlap_barrier,
        cfg.peer_timeout,
        phase_b.clone(),
        cfg.mode_b,
    ));

    if cfg.prewarm_query {
        let (qa_tx, qa_rx) = oneshot::channel();
        let (qb_tx, qb_rx) = oneshot::channel();
        tx_a.send(Msg::Query { reply: qa_tx }).await.unwrap();
        tx_b.send(Msg::Query { reply: qb_tx }).await.unwrap();
        assert_eq!(qa_rx.await.unwrap(), 1);
        assert_eq!(qb_rx.await.unwrap(), 2);
    }

    let (reply_a_tx, reply_a_rx) = oneshot::channel();
    let (reply_b_tx, reply_b_rx) = oneshot::channel();

    let t_send_a = Arc::new(OnceLock::<Instant>::new());
    let t_send_b = Arc::new(OnceLock::<Instant>::new());

    let (send_task_a, send_task_b) = if cfg.single_trigger_a_only {
        let tx_a_send = tx_a.clone();
        let t_a = t_send_a.clone();
        let sa = tokio::spawn(async move {
            let _ = t_a.set(Instant::now());
            let _ = tx_a_send.send(Msg::Trigger { reply: reply_a_tx }).await;
        });
        drop(reply_b_tx);
        let sb = tokio::spawn(async {});
        (sa, sb)
    } else {
        let trigger_barrier = Arc::new(Barrier::new(2));
        let ba = trigger_barrier.clone();
        let bb = trigger_barrier;
        let tx_a_send = tx_a.clone();
        let tx_b_send = tx_b.clone();
        let t_a = t_send_a.clone();
        let t_b = t_send_b.clone();

        let sa = tokio::spawn(async move {
            ba.wait().await;
            let _ = t_a.set(Instant::now());
            let _ = tx_a_send.send(Msg::Trigger { reply: reply_a_tx }).await;
        });
        let sb = tokio::spawn(async move {
            bb.wait().await;
            let _ = t_b.set(Instant::now());
            let _ = tx_b_send.send(Msg::Trigger { reply: reply_b_tx }).await;
        });
        (sa, sb)
    };

    let _ = send_task_a.await;
    let _ = send_task_b.await;

    let t0 = match (t_send_a.get(), t_send_b.get()) {
        (Some(a), Some(b)) => (*a).min(*b),
        (Some(a), None) => *a,
        (None, Some(b)) => *b,
        (None, None) => Instant::now(),
    };

    let mut res_a: Option<Result<u64, TriggerError>> = None;
    let mut res_b: Option<Result<u64, TriggerError>> = None;
    let mut done_a_at: Option<Instant> = None;
    let mut done_b_at: Option<Instant> = None;

    let mut fut_a = Some(reply_a_rx);
    let mut fut_b = if cfg.single_trigger_a_only {
        None
    } else {
        Some(reply_b_rx)
    };

    let deadline = tokio::time::Instant::now() + cfg.window;
    let sleep = tokio::time::sleep_until(deadline);
    tokio::pin!(sleep);

    loop {
        if fut_a.is_none() && fut_b.is_none() {
            break;
        }
        tokio::select! {
            r = async { fut_a.as_mut().unwrap().await }, if fut_a.is_some() => {
                fut_a = None;
                done_a_at = Some(Instant::now());
                res_a = Some(r.unwrap_or(Err(TriggerError::PeerChannelClosed)));
            }
            r = async { fut_b.as_mut().unwrap().await }, if fut_b.is_some() => {
                fut_b = None;
                done_b_at = Some(Instant::now());
                res_b = Some(r.unwrap_or(Err(TriggerError::PeerChannelClosed)));
            }
            _ = &mut sleep => {
                break;
            }
        }
    }

    let phase_a_at_window = phase_a
        .as_ref()
        .map_or(255, |p| p.load(Ordering::Relaxed));
    let phase_b_at_window = phase_b
        .as_ref()
        .map_or(255, |p| p.load(Ordering::Relaxed));
    let queued_a_at_window = tx_a.max_capacity().saturating_sub(tx_a.capacity());
    let queued_b_at_window = tx_b.max_capacity().saturating_sub(tx_b.capacity());
    let wait_cycle_at_window = cfg.use_phase_probe
        && phase_a_at_window == PHASE_AWAITING_PEER
        && phase_b_at_window == PHASE_AWAITING_PEER
        && queued_a_at_window == 1
        && queued_b_at_window == 1;

    let mut extended_watched = false;
    let mut completed_during_extended = false;

    if (fut_a.is_some() || fut_b.is_some())
        && let Some(extra) = cfg.extended_watch
    {
        extended_watched = true;
        let ext_sleep = tokio::time::sleep(extra);
        tokio::pin!(ext_sleep);
        loop {
            if fut_a.is_none() && fut_b.is_none() {
                break;
            }
            tokio::select! {
                r = async { fut_a.as_mut().unwrap().await }, if fut_a.is_some() => {
                    fut_a = None;
                    done_a_at = Some(Instant::now());
                    res_a = Some(r.unwrap_or(Err(TriggerError::PeerChannelClosed)));
                    completed_during_extended = true;
                }
                r = async { fut_b.as_mut().unwrap().await }, if fut_b.is_some() => {
                    fut_b = None;
                    done_b_at = Some(Instant::now());
                    res_b = Some(r.unwrap_or(Err(TriggerError::PeerChannelClosed)));
                    completed_during_extended = true;
                }
                _ = &mut ext_sleep => {
                    break;
                }
            }
        }
    }

    let elapsed_last = match (done_a_at, done_b_at) {
        (Some(a), Some(b)) => Some(a.max(b).saturating_duration_since(t0)),
        (Some(a), None) => Some(a.saturating_duration_since(t0)),
        (None, Some(b)) => Some(b.saturating_duration_since(t0)),
        (None, None) => None,
    };

    let ok_a_at = match (res_a, done_a_at) {
        (Some(Ok(_)), Some(t)) => Some(t),
        _ => None,
    };
    let ok_b_at = match (res_b, done_b_at) {
        (Some(Ok(_)), Some(t)) => Some(t),
        _ => None,
    };
    let elapsed_last_ok = match (ok_a_at, ok_b_at) {
        (Some(a), Some(b)) => Some(a.max(b).saturating_duration_since(t0)),
        (Some(a), None) => Some(a.saturating_duration_since(t0)),
        (None, Some(b)) => Some(b.saturating_duration_since(t0)),
        (None, None) => None,
    };

    let mut followup_res = None;
    let mut followup_elapsed = None;
    if cfg.send_followup_trigger {
        let (ftx, frx) = oneshot::channel();
        let ft0 = Instant::now();
        let send_ok = tx_a.send(Msg::Trigger { reply: ftx }).await.is_ok();
        if !send_ok {
            followup_res = Some(Some(Err(TriggerError::PeerChannelClosed)));
            followup_elapsed = Some(ft0.elapsed());
        } else {
            match tokio::time::timeout(Duration::from_millis(PART_C_SAFEGUARD_MS), frx).await {
                Ok(Ok(r)) => {
                    followup_res = Some(Some(r));
                    followup_elapsed = Some(ft0.elapsed());
                }
                Ok(Err(_)) => {
                    followup_res = Some(Some(Err(TriggerError::PeerChannelClosed)));
                    followup_elapsed = Some(ft0.elapsed());
                }
                Err(_) => {
                    followup_res = Some(None);
                    followup_elapsed = Some(ft0.elapsed());
                }
            }
        }
    }

    handle_a.abort();
    handle_b.abort();
    let _ = handle_a.await;
    let _ = handle_b.await;

    TrialOutcome {
        res_a,
        res_b,
        elapsed_last,
        elapsed_last_ok,
        wait_cycle_at_window,
        phase_a_at_window,
        phase_b_at_window,
        queued_a_at_window,
        queued_b_at_window,
        extended_watched,
        completed_during_extended,
        followup_res,
        followup_elapsed,
    }
}

fn percentile_ms(sorted_us: &[u128], pct: f64) -> f64 {
    if sorted_us.is_empty() {
        return f64::NAN;
    }
    let idx = ((sorted_us.len() - 1) as f64 * pct).round() as usize;
    sorted_us[idx.min(sorted_us.len() - 1)] as f64 / 1000.0
}

fn summarize_us_as_ms(samples: &mut [u128]) -> String {
    if samples.is_empty() {
        return "n=0".to_string();
    }
    samples.sort_unstable();
    let min_ms = samples[0] as f64 / 1000.0;
    let med_ms = if samples.len() % 2 == 1 {
        samples[samples.len() / 2] as f64 / 1000.0
    } else {
        (samples[samples.len() / 2 - 1] + samples[samples.len() / 2]) as f64 / 2000.0
    };
    let p95_ms = percentile_ms(samples, 0.95);
    let p99_ms = percentile_ms(samples, 0.99);
    let max_ms = *samples.last().unwrap() as f64 / 1000.0;
    format!(
        "n={} min={:.3}ms median={:.3}ms p95={:.3}ms p99={:.3}ms max={:.3}ms",
        samples.len(),
        min_ms,
        med_ms,
        p95_ms,
        p99_ms,
        max_ms
    )
}

async fn run_controls() {
    println!("=== K01 CONTROLS ===");

    // Control 1: Absent (acyclic one-way call)
    let mut both = 0usize;
    let mut one = 0usize;
    let mut neither = 0usize;
    let mut latencies_us = Vec::new();
    let cfg_absent = TrialConfig {
        mode_a: ActorMode::Normal,
        mode_b: ActorMode::OneWayNoQuery,
        use_actor_barrier: false,
        peer_timeout: None,
        window: Duration::from_millis(WINDOW_MS),
        extended_watch: None,
        use_phase_probe: true,
        prewarm_query: false,
        send_followup_trigger: false,
        single_trigger_a_only: false,
    };
    for _ in 0..200 {
        let o = run_trial(&cfg_absent).await;
        match (o.res_a, o.res_b) {
            (Some(Ok(_)), Some(Ok(_))) => {
                both += 1;
                if let Some(d) = o.elapsed_last {
                    latencies_us.push(d.as_micros());
                }
            }
            (Some(Ok(_)), _) | (_, Some(Ok(_))) => one += 1,
            _ => neither += 1,
        }
    }
    println!(
        "CONTROL_ABSENT trials=200 window_ms={} both={} one={} neither={} latency=[{}]",
        WINDOW_MS,
        both,
        one,
        neither,
        summarize_us_as_ms(&mut latencies_us)
    );

    // Control 2: Present (deliberate non-completion)
    let mut both = 0usize;
    let mut one = 0usize;
    let mut neither = 0usize;
    let cfg_present = TrialConfig {
        mode_a: ActorMode::NeverReply,
        mode_b: ActorMode::NeverReply,
        use_actor_barrier: false,
        peer_timeout: None,
        window: Duration::from_millis(WINDOW_MS),
        extended_watch: None,
        use_phase_probe: true,
        prewarm_query: false,
        send_followup_trigger: false,
        single_trigger_a_only: false,
    };
    for _ in 0..50 {
        let o = run_trial(&cfg_present).await;
        match (o.res_a, o.res_b) {
            (Some(Ok(_)), Some(Ok(_))) => both += 1,
            (Some(Ok(_)), _) | (_, Some(Ok(_))) => one += 1,
            _ => neither += 1,
        }
    }
    println!(
        "CONTROL_PRESENT trials=50 window_ms={} both={} one={} neither={}",
        WINDOW_MS, both, one, neither
    );

    // Control 3a: Part C timeout positive (B sleeps 100ms, peer timeout 40ms)
    let mut ok_cnt = 0usize;
    let mut timeout_err_cnt = 0usize;
    let mut other_cnt = 0usize;
    let mut lat_slow = Vec::new();
    let cfg_c_slow = TrialConfig {
        mode_a: ActorMode::Normal,
        mode_b: ActorMode::SleepOnQuery(Duration::from_millis(100)),
        use_actor_barrier: false,
        peer_timeout: Some(Duration::from_millis(PART_C_PEER_TIMEOUT_MS)),
        window: Duration::from_millis(PART_C_SAFEGUARD_MS),
        extended_watch: None,
        use_phase_probe: true,
        prewarm_query: false,
        send_followup_trigger: false,
        single_trigger_a_only: true,
    };
    for _ in 0..20 {
        let o = run_trial(&cfg_c_slow).await;
        match o.res_a {
            Some(Ok(_)) => ok_cnt += 1,
            Some(Err(TriggerError::PeerTimedOut)) => {
                timeout_err_cnt += 1;
                if let Some(d) = o.elapsed_last {
                    lat_slow.push(d.as_micros());
                }
            }
            _ => other_cnt += 1,
        }
    }
    println!(
        "CONTROL_C_SLOW trials=20 peer_timeout_ms={} peer_sleep_ms=100 ok={} typed_timeout_err={} other={} latency=[{}]",
        PART_C_PEER_TIMEOUT_MS,
        ok_cnt,
        timeout_err_cnt,
        other_cnt,
        summarize_us_as_ms(&mut lat_slow)
    );

    // Control 3b: Part C timeout negative (B replies immediately, peer timeout 40ms)
    let mut ok_cnt = 0usize;
    let mut timeout_err_cnt = 0usize;
    let mut other_cnt = 0usize;
    let mut lat_fast = Vec::new();
    let cfg_c_fast = TrialConfig {
        mode_a: ActorMode::Normal,
        mode_b: ActorMode::Normal,
        use_actor_barrier: false,
        peer_timeout: Some(Duration::from_millis(PART_C_PEER_TIMEOUT_MS)),
        window: Duration::from_millis(PART_C_SAFEGUARD_MS),
        extended_watch: None,
        use_phase_probe: true,
        prewarm_query: false,
        send_followup_trigger: false,
        single_trigger_a_only: true,
    };
    for _ in 0..20 {
        let o = run_trial(&cfg_c_fast).await;
        match o.res_a {
            Some(Ok(_)) => {
                ok_cnt += 1;
                if let Some(d) = o.elapsed_last {
                    lat_fast.push(d.as_micros());
                }
            }
            Some(Err(TriggerError::PeerTimedOut)) => timeout_err_cnt += 1,
            _ => other_cnt += 1,
        }
    }
    println!(
        "CONTROL_C_FAST trials=20 peer_timeout_ms={} peer_sleep_ms=0 ok={} typed_timeout_err={} other={} latency=[{}]",
        PART_C_PEER_TIMEOUT_MS,
        ok_cnt,
        timeout_err_cnt,
        other_cnt,
        summarize_us_as_ms(&mut lat_fast)
    );
}

async fn run_part_a_batch(
    label: &str,
    runs: usize,
    trials_per_run: usize,
    use_phase_probe: bool,
    prewarm_query: bool,
    extended_limit_per_run: usize,
) {
    println!(
        "=== {} (runs={} trials_per_run={} window_ms={} extended_ms={} probe={} prewarm={}) ===",
        label, runs, trials_per_run, WINDOW_MS, EXTENDED_WATCH_A_MS, use_phase_probe, prewarm_query
    );

    let mut pooled_both = 0usize;
    let mut pooled_one = 0usize;
    let mut pooled_neither = 0usize;
    let mut pooled_wait_cycles = 0usize;
    let mut pooled_non_cycle_timeouts = 0usize;
    let mut pooled_ext_watched = 0usize;
    let mut pooled_ext_late = 0usize;
    let mut pooled_lat_us = Vec::new();

    for run_idx in 1..=runs {
        let mut both = 0usize;
        let mut one = 0usize;
        let mut neither = 0usize;
        let mut wait_cycles = 0usize;
        let mut non_cycle_timeouts = 0usize;
        let mut ext_watched = 0usize;
        let mut ext_late = 0usize;
        let mut lat_us = Vec::new();

        for trial_idx in 0..trials_per_run {
            let allow_ext = ext_watched < extended_limit_per_run;
            let cfg = TrialConfig {
                mode_a: ActorMode::Normal,
                mode_b: ActorMode::Normal,
                use_actor_barrier: false,
                peer_timeout: None,
                window: Duration::from_millis(WINDOW_MS),
                extended_watch: if allow_ext {
                    Some(Duration::from_millis(EXTENDED_WATCH_A_MS))
                } else {
                    None
                },
                use_phase_probe,
                prewarm_query,
                send_followup_trigger: false,
                single_trigger_a_only: false,
            };
            let o = run_trial(&cfg).await;
            if o.extended_watched {
                ext_watched += 1;
                if o.completed_during_extended {
                    ext_late += 1;
                    println!(
                        "{}_EXT_LATE run={} trial={} res_a={:?} res_b={:?} wait_cycle_at_window={}",
                        label, run_idx, trial_idx, o.res_a, o.res_b, o.wait_cycle_at_window
                    );
                }
            }
            match (o.res_a, o.res_b) {
                (Some(Ok(_)), Some(Ok(_))) => {
                    both += 1;
                    if let Some(d) = o.elapsed_last {
                        lat_us.push(d.as_micros());
                    }
                }
                (Some(Ok(_)), _) | (_, Some(Ok(_))) => {
                    one += 1;
                    println!(
                        "{}_ODD_ONE run={} trial={} res_a={:?} res_b={:?} phase=({},{}) queued=({},{})",
                        label,
                        run_idx,
                        trial_idx,
                        o.res_a,
                        o.res_b,
                        o.phase_a_at_window,
                        o.phase_b_at_window,
                        o.queued_a_at_window,
                        o.queued_b_at_window
                    );
                }
                _ => {
                    neither += 1;
                    if use_phase_probe {
                        if o.wait_cycle_at_window {
                            wait_cycles += 1;
                        } else {
                            non_cycle_timeouts += 1;
                            println!(
                                "{}_NON_CYCLE_TIMEOUT run={} trial={} phase=({},{}) queued=({},{})",
                                label,
                                run_idx,
                                trial_idx,
                                o.phase_a_at_window,
                                o.phase_b_at_window,
                                o.queued_a_at_window,
                                o.queued_b_at_window
                            );
                        }
                    }
                }
            }
        }

        pooled_both += both;
        pooled_one += one;
        pooled_neither += neither;
        pooled_wait_cycles += wait_cycles;
        pooled_non_cycle_timeouts += non_cycle_timeouts;
        pooled_ext_watched += ext_watched;
        pooled_ext_late += ext_late;
        pooled_lat_us.extend_from_slice(&lat_us);

        println!(
            "{}_RUN run={} trials={} both={} one={} neither={} neither_pct={:.2}% wait_cycle_confirmed={} non_cycle_timeouts={} ext_watched={} ext_late_completions={} completing_latency=[{}]",
            label,
            run_idx,
            trials_per_run,
            both,
            one,
            neither,
            (neither as f64) * 100.0 / (trials_per_run as f64),
            wait_cycles,
            non_cycle_timeouts,
            ext_watched,
            ext_late,
            summarize_us_as_ms(&mut lat_us)
        );
    }

    let total = runs * trials_per_run;
    println!(
        "{}_POOLED total_trials={} window_ms={} both={} one={} neither={} neither_pct={:.2}% wait_cycle_confirmed={} non_cycle_timeouts={} ext_watched={} ext_late_completions={} completing_latency=[{}]",
        label,
        total,
        WINDOW_MS,
        pooled_both,
        pooled_one,
        pooled_neither,
        (pooled_neither as f64) * 100.0 / (total as f64),
        pooled_wait_cycles,
        pooled_non_cycle_timeouts,
        pooled_ext_watched,
        pooled_ext_late,
        summarize_us_as_ms(&mut pooled_lat_us)
    );
}

async fn run_part_b() {
    println!(
        "=== PART_B (trials={} long_trials={} long_window_ms={} short_window_ms={}) ===",
        PART_B_TRIALS, PART_B_LONG_TRIALS, PART_B_LONG_WATCH_MS, WINDOW_MS
    );

    let mut long_both = 0usize;
    let mut long_one = 0usize;
    let mut long_neither = 0usize;
    let mut long_wait_cycles = 0usize;

    let mut short_both = 0usize;
    let mut short_one = 0usize;
    let mut short_neither = 0usize;
    let mut short_wait_cycles = 0usize;

    for idx in 0..PART_B_TRIALS {
        let is_long = idx < PART_B_LONG_TRIALS;
        let window_ms = if is_long {
            PART_B_LONG_WATCH_MS
        } else {
            WINDOW_MS
        };
        let cfg = TrialConfig {
            mode_a: ActorMode::Normal,
            mode_b: ActorMode::Normal,
            use_actor_barrier: true,
            peer_timeout: None,
            window: Duration::from_millis(window_ms),
            extended_watch: None,
            use_phase_probe: true,
            prewarm_query: false,
            send_followup_trigger: false,
            single_trigger_a_only: false,
        };
        let o = run_trial(&cfg).await;
        let outcome_tag = match (o.res_a, o.res_b) {
            (Some(Ok(_)), Some(Ok(_))) => {
                if is_long {
                    long_both += 1;
                } else {
                    short_both += 1;
                }
                "both"
            }
            (Some(Ok(_)), _) | (_, Some(Ok(_))) => {
                if is_long {
                    long_one += 1;
                } else {
                    short_one += 1;
                }
                "one"
            }
            _ => {
                if is_long {
                    long_neither += 1;
                    if o.wait_cycle_at_window {
                        long_wait_cycles += 1;
                    }
                } else {
                    short_neither += 1;
                    if o.wait_cycle_at_window {
                        short_wait_cycles += 1;
                    }
                }
                "neither"
            }
        };
        if is_long {
            println!(
                "PART_B_LONG_TRIAL trial={} window_ms={} outcome={} wait_cycle={} phase=({},{}) queued=({},{})",
                idx,
                window_ms,
                outcome_tag,
                o.wait_cycle_at_window,
                o.phase_a_at_window,
                o.phase_b_at_window,
                o.queued_a_at_window,
                o.queued_b_at_window
            );
        }
    }

    println!(
        "PART_B_LONG_SUMMARY trials={} window_ms={} both={} one={} neither={} wait_cycle_confirmed={}",
        PART_B_LONG_TRIALS,
        PART_B_LONG_WATCH_MS,
        long_both,
        long_one,
        long_neither,
        long_wait_cycles
    );
    println!(
        "PART_B_SHORT_SUMMARY trials={} window_ms={} both={} one={} neither={} wait_cycle_confirmed={}",
        PART_B_TRIALS - PART_B_LONG_TRIALS,
        WINDOW_MS,
        short_both,
        short_one,
        short_neither,
        short_wait_cycles
    );
    println!(
        "PART_B_POOLED total_trials={} both={} one={} neither={} wait_cycle_confirmed={}",
        PART_B_TRIALS,
        long_both + short_both,
        long_one + short_one,
        long_neither + short_neither,
        long_wait_cycles + short_wait_cycles
    );
}

async fn run_part_c() {
    println!(
        "=== PART_C (trials={} peer_timeout_ms={} safeguard_ms={}) ===",
        PART_C_TRIALS, PART_C_PEER_TIMEOUT_MS, PART_C_SAFEGUARD_MS
    );

    // Breakdown by (answers_ok, typed_timeout_errors, other_errors_or_stalls)
    let mut ans_both = 0usize; // 2 Ok answers
    let mut ans_one = 0usize; // 1 Ok answer
    let mut ans_neither = 0usize; // 0 Ok answers

    let mut combo_2ok_0err = 0usize;
    let mut combo_1ok_1err = 0usize;
    let mut combo_0ok_2err = 0usize;
    let mut combo_other = 0usize;

    let mut req_completed_both = 0usize; // either Ok or Err(PeerTimedOut) for both
    let mut req_completed_one = 0usize;
    let mut req_completed_neither = 0usize;

    let mut total_ok_replies = 0usize;
    let mut total_timeout_errs = 0usize;
    let mut total_closed_errs = 0usize;
    let mut total_stalls = 0usize;

    let mut last_reply_us = Vec::new();
    let mut last_ok_us = Vec::new();

    let mut followup_ok = 0usize;
    let mut followup_timeout_err = 0usize;
    let mut followup_closed_err = 0usize;
    let mut followup_stall = 0usize;
    let mut followup_lat_us = Vec::new();

    let cfg = TrialConfig {
        mode_a: ActorMode::Normal,
        mode_b: ActorMode::Normal,
        use_actor_barrier: true,
        peer_timeout: Some(Duration::from_millis(PART_C_PEER_TIMEOUT_MS)),
        window: Duration::from_millis(PART_C_SAFEGUARD_MS),
        extended_watch: None,
        use_phase_probe: true,
        prewarm_query: false,
        send_followup_trigger: true,
        single_trigger_a_only: false,
    };

    for idx in 0..PART_C_TRIALS {
        let o = run_trial(&cfg).await;

        let mut oks = 0usize;
        let mut terrs = 0usize;
        let mut cerrs = 0usize;
        let mut stalls = 0usize;

        for r in [o.res_a, o.res_b] {
            match r {
                Some(Ok(_)) => oks += 1,
                Some(Err(TriggerError::PeerTimedOut)) => terrs += 1,
                Some(Err(TriggerError::PeerChannelClosed)) => cerrs += 1,
                None => stalls += 1,
            }
        }

        total_ok_replies += oks;
        total_timeout_errs += terrs;
        total_closed_errs += cerrs;
        total_stalls += stalls;

        match oks {
            2 => ans_both += 1,
            1 => ans_one += 1,
            0 => ans_neither += 1,
            _ => unreachable!(),
        }

        match oks + terrs + cerrs {
            2 => req_completed_both += 1,
            1 => req_completed_one += 1,
            0 => req_completed_neither += 1,
            _ => unreachable!(),
        }

        match (oks, terrs, cerrs, stalls) {
            (2, 0, 0, 0) => combo_2ok_0err += 1,
            (1, 1, 0, 0) => combo_1ok_1err += 1,
            (0, 2, 0, 0) => combo_0ok_2err += 1,
            _ => {
                combo_other += 1;
                println!(
                    "PART_C_ODD trial={} res_a={:?} res_b={:?}",
                    idx, o.res_a, o.res_b
                );
            }
        }

        if let Some(d) = o.elapsed_last {
            last_reply_us.push(d.as_micros());
        }
        if let Some(d) = o.elapsed_last_ok {
            last_ok_us.push(d.as_micros());
        }

        match o.followup_res {
            Some(Some(Ok(_))) => {
                followup_ok += 1;
                if let Some(d) = o.followup_elapsed {
                    followup_lat_us.push(d.as_micros());
                }
            }
            Some(Some(Err(TriggerError::PeerTimedOut))) => followup_timeout_err += 1,
            Some(Some(Err(TriggerError::PeerChannelClosed))) => followup_closed_err += 1,
            Some(None) => followup_stall += 1,
            None => {}
        }
    }

    println!(
        "PART_C_ANSWERS_ONLY trials={} both_answered={} one_answered={} neither_answered={}",
        PART_C_TRIALS, ans_both, ans_one, ans_neither
    );
    println!(
        "PART_C_COMBOS trials={} ok2_err0={} ok1_err1={} ok0_err2={} other={}",
        PART_C_TRIALS, combo_2ok_0err, combo_1ok_1err, combo_0ok_2err, combo_other
    );
    println!(
        "PART_C_ANY_REPLY trials={} both_replied={} one_replied={} neither_replied={} total_ok={} total_typed_timeout_err={} total_closed_err={} total_stalls={}",
        PART_C_TRIALS,
        req_completed_both,
        req_completed_one,
        req_completed_neither,
        total_ok_replies,
        total_timeout_errs,
        total_closed_errs,
        total_stalls
    );
    println!(
        "PART_C_TIME_TO_LAST_REPLY [{}]",
        summarize_us_as_ms(&mut last_reply_us)
    );
    println!(
        "PART_C_TIME_TO_LAST_OK_ANSWER [{}]",
        summarize_us_as_ms(&mut last_ok_us)
    );
    println!(
        "PART_C_FOLLOWUP trials={} ok={} typed_timeout_err={} closed_err={} stall={} ok_latency=[{}]",
        PART_C_TRIALS,
        followup_ok,
        followup_timeout_err,
        followup_closed_err,
        followup_stall,
        summarize_us_as_ms(&mut followup_lat_us)
    );
}

fn main() {
    let mode = env::args().nth(1).unwrap_or_else(|| "all".to_string());
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("build multi-thread runtime with 2 worker threads");

    rt.block_on(async move {
        println!("k01_config runtime=multi_thread worker_threads=2 mailbox_cap={} profile=dev", MAILBOX_CAP);
        match mode.as_str() {
            "all" => {
                run_controls().await;
                run_part_a_batch(
                    "PART_A",
                    PART_A_RUNS,
                    PART_A_TRIALS,
                    true,
                    false,
                    EXTENDED_WATCH_A_LIMIT_PER_RUN,
                )
                .await;
                run_part_b().await;
                run_part_c().await;
            }
            "diagnostics" => {
                run_part_a_batch("DIAG_A_PREWARM", 1, PART_A_TRIALS, true, true, 3).await;
                run_part_a_batch("DIAG_A_NOPROBE", 1, PART_A_TRIALS, false, false, 3).await;
            }
            "controls" => run_controls().await,
            "part-a" => {
                run_part_a_batch(
                    "PART_A",
                    PART_A_RUNS,
                    PART_A_TRIALS,
                    true,
                    false,
                    EXTENDED_WATCH_A_LIMIT_PER_RUN,
                )
                .await;
            }
            "part-b" => run_part_b().await,
            "part-c" => run_part_c().await,
            other => {
                eprintln!("Unknown mode: {other}. Expected: all | diagnostics | controls | part-a | part-b | part-c");
                std::process::exit(2);
            }
        }
    });
}
