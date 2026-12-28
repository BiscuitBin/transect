use std::env;
use std::future::pending;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::{Barrier, mpsc, oneshot};

const MPSC_CAPACITY: usize = 4;
const WORKER_THREADS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TriggerReply {
    Answered(u64),
    PeerTimeout,
    PeerSendFailed,
    PeerRecvClosed,
}

enum Msg {
    Trigger { reply: oneshot::Sender<TriggerReply> },
    Query { reply: oneshot::Sender<u64> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SlotOutcome {
    Answered,
    PeerTimeout,
    OtherError,
    WindowExpired,
}

impl SlotOutcome {
    fn from_opt(res: Option<&Result<TriggerReply, oneshot::error::RecvError>>) -> Self {
        match res {
            None => Self::WindowExpired,
            Some(Ok(TriggerReply::Answered(_))) => Self::Answered,
            Some(Ok(TriggerReply::PeerTimeout)) => Self::PeerTimeout,
            Some(Ok(TriggerReply::PeerSendFailed | TriggerReply::PeerRecvClosed))
            | Some(Err(_)) => Self::OtherError,
        }
    }

    fn is_completed_any(self) -> bool {
        !matches!(self, Self::WindowExpired)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Answered => "answered",
            Self::PeerTimeout => "peer_timeout",
            Self::OtherError => "other_error",
            Self::WindowExpired => "window_expired",
        }
    }
}

// Phase tags for Diagnostic D2 only.
const PHASE_IDLE: u8 = 0;
const PHASE_IN_TRIGGER: u8 = 1;
const PHASE_SENDING_QUERY: u8 = 2;
const PHASE_AWAITING_PEER: u8 = 3;
const PHASE_REPLIED_TRIGGER: u8 = 4;
const PHASE_HANDLING_QUERY: u8 = 5;

fn phase_name(p: u8) -> &'static str {
    match p {
        PHASE_IDLE => "idle",
        PHASE_IN_TRIGGER => "in_trigger",
        PHASE_SENDING_QUERY => "sending_query",
        PHASE_AWAITING_PEER => "awaiting_peer",
        PHASE_REPLIED_TRIGGER => "replied_trigger",
        PHASE_HANDLING_QUERY => "handling_query",
        _ => "unknown",
    }
}

/// Primary actor loop used by Parts A, B, and C (and D3).
/// Owns an mpsc::Receiver (capacity 4) and handles one message to completion before receiving the next.
async fn run_actor(
    id: u64,
    mut rx: mpsc::Receiver<Msg>,
    peer_tx: mpsc::Sender<Msg>,
    mut trigger_barrier: Option<Arc<Barrier>>,
    peer_timeout: Option<Duration>,
    _drop_token: Arc<()>,
) {
    while let Some(msg) = rx.recv().await {
        match msg {
            Msg::Trigger { reply } => {
                if let Some(barrier) = trigger_barrier.take() {
                    barrier.wait().await;
                }
                let (q_tx, q_rx) = oneshot::channel::<u64>();
                let outcome = if peer_tx.send(Msg::Query { reply: q_tx }).await.is_err() {
                    TriggerReply::PeerSendFailed
                } else {
                    match peer_timeout {
                        None => match q_rx.await {
                            Ok(v) => TriggerReply::Answered(v),
                            Err(_) => TriggerReply::PeerRecvClosed,
                        },
                        Some(limit) => match tokio::time::timeout(limit, q_rx).await {
                            Ok(Ok(v)) => TriggerReply::Answered(v),
                            Ok(Err(_)) => TriggerReply::PeerRecvClosed,
                            Err(_) => TriggerReply::PeerTimeout,
                        },
                    }
                };
                let _ = reply.send(outcome);
            }
            Msg::Query { reply } => {
                let _ = reply.send(id);
            }
        }
    }
}

/// Probed actor loop used ONLY by Diagnostic D2.
async fn run_actor_probed(
    id: u64,
    mut rx: mpsc::Receiver<Msg>,
    peer_tx: mpsc::Sender<Msg>,
    phase: Arc<AtomicU8>,
    _drop_token: Arc<()>,
) {
    phase.store(PHASE_IDLE, Ordering::Relaxed);
    while let Some(msg) = rx.recv().await {
        match msg {
            Msg::Trigger { reply } => {
                phase.store(PHASE_IN_TRIGGER, Ordering::Relaxed);
                let (q_tx, q_rx) = oneshot::channel::<u64>();
                phase.store(PHASE_SENDING_QUERY, Ordering::Relaxed);
                let outcome = if peer_tx.send(Msg::Query { reply: q_tx }).await.is_err() {
                    TriggerReply::PeerSendFailed
                } else {
                    phase.store(PHASE_AWAITING_PEER, Ordering::Relaxed);
                    match q_rx.await {
                        Ok(v) => TriggerReply::Answered(v),
                        Err(_) => TriggerReply::PeerRecvClosed,
                    }
                };
                let _ = reply.send(outcome);
                phase.store(PHASE_REPLIED_TRIGGER, Ordering::Relaxed);
            }
            Msg::Query { reply } => {
                phase.store(PHASE_HANDLING_QUERY, Ordering::Relaxed);
                let _ = reply.send(id);
                phase.store(PHASE_IDLE, Ordering::Relaxed);
            }
        }
    }
}

#[derive(Clone, Copy)]
enum ControlActorMode {
    NormalQueryPeer,
    DirectAnswer,
    HangForever,
    SleepThenAnswer(Duration),
}

async fn run_control_actor(
    id: u64,
    mode: ControlActorMode,
    mut rx: mpsc::Receiver<Msg>,
    peer_tx: mpsc::Sender<Msg>,
    mut trigger_barrier: Option<Arc<Barrier>>,
    peer_timeout: Option<Duration>,
    _drop_token: Arc<()>,
) {
    while let Some(msg) = rx.recv().await {
        match msg {
            Msg::Trigger { reply } => {
                if let Some(barrier) = trigger_barrier.take() {
                    barrier.wait().await;
                }
                let outcome = match mode {
                    ControlActorMode::NormalQueryPeer => {
                        let (q_tx, q_rx) = oneshot::channel::<u64>();
                        if peer_tx.send(Msg::Query { reply: q_tx }).await.is_err() {
                            TriggerReply::PeerSendFailed
                        } else {
                            match peer_timeout {
                                None => match q_rx.await {
                                    Ok(v) => TriggerReply::Answered(v),
                                    Err(_) => TriggerReply::PeerRecvClosed,
                                },
                                Some(limit) => match tokio::time::timeout(limit, q_rx).await {
                                    Ok(Ok(v)) => TriggerReply::Answered(v),
                                    Ok(Err(_)) => TriggerReply::PeerRecvClosed,
                                    Err(_) => TriggerReply::PeerTimeout,
                                },
                            }
                        }
                    }
                    ControlActorMode::DirectAnswer => TriggerReply::Answered(id),
                    ControlActorMode::HangForever => match peer_timeout {
                        None => {
                            pending::<()>().await;
                            unreachable!()
                        }
                        Some(limit) => match tokio::time::timeout(limit, pending::<()>()).await {
                            Ok(()) => unreachable!(),
                            Err(_) => TriggerReply::PeerTimeout,
                        },
                    },
                    ControlActorMode::SleepThenAnswer(d) => match peer_timeout {
                        None => {
                            tokio::time::sleep(d).await;
                            TriggerReply::Answered(id)
                        }
                        Some(limit) => {
                            match tokio::time::timeout(limit, tokio::time::sleep(d)).await {
                                Ok(()) => TriggerReply::Answered(id),
                                Err(_) => TriggerReply::PeerTimeout,
                            }
                        }
                    },
                };
                let _ = reply.send(outcome);
            }
            Msg::Query { reply } => {
                let _ = reply.send(id);
            }
        }
    }
}

struct PairObservation {
    base_o1: SlotOutcome,
    base_o2: SlotOutcome,
    base_elapsed_us: u64,
    extended: bool,
    ext_o1: SlotOutcome,
    ext_o2: SlotOutcome,
    ext_elapsed_us: u64,
    reply1_us: Option<u64>,
    reply2_us: Option<u64>,
    trigger_skew_us: u64,
    q1_depth: usize,
    q2_depth: usize,
    sender_stall_anomaly: bool,
}

async fn run_trigger_pair_observation(
    tx1: &mpsc::Sender<Msg>,
    tx2: &mpsc::Sender<Msg>,
    base_window: Duration,
    extended_window: Option<Duration>,
) -> PairObservation {
    let start_barrier = Arc::new(Barrier::new(2));
    let (reply1_tx, mut reply1_rx) = oneshot::channel::<TriggerReply>();
    let (reply2_tx, mut reply2_rx) = oneshot::channel::<TriggerReply>();

    let b1 = Arc::clone(&start_barrier);
    let b2 = Arc::clone(&start_barrier);
    let send1_tx = tx1.clone();
    let send2_tx = tx2.clone();

    let mut t1 = tokio::spawn(async move {
        b1.wait().await;
        let sent_at = Instant::now();
        let _ = send1_tx.send(Msg::Trigger { reply: reply1_tx }).await;
        sent_at
    });
    let mut t2 = tokio::spawn(async move {
        b2.wait().await;
        let sent_at = Instant::now();
        let _ = send2_tx.send(Msg::Trigger { reply: reply2_tx }).await;
        sent_at
    });

    let mut ts1: Option<Instant> = None;
    let mut ts2: Option<Instant> = None;
    let mut r1: Option<(Result<TriggerReply, oneshot::error::RecvError>, Instant)> = None;
    let mut r2: Option<(Result<TriggerReply, oneshot::error::RecvError>, Instant)> = None;

    let mut window_started_at: Option<Instant> = None;
    let mut window_deadline_tokio: Option<tokio::time::Instant> = None;
    let sleep = tokio::time::sleep(Duration::from_secs(5));
    tokio::pin!(sleep);

    let mut sender_stall_anomaly = false;

    // Phase 1: base observation window.
    loop {
        if r1.is_some() && r2.is_some() {
            break;
        }
        tokio::select! {
            res = &mut reply1_rx, if r1.is_none() => {
                r1 = Some((res, Instant::now()));
            }
            res = &mut reply2_rx, if r2.is_none() => {
                r2 = Some((res, Instant::now()));
            }
            res = &mut t1, if ts1.is_none() => {
                ts1 = Some(res.expect("trigger task 1 panicked"));
                if ts2.is_some() && window_started_at.is_none() {
                    let now_std = Instant::now();
                    let now_tok = tokio::time::Instant::now();
                    window_started_at = Some(now_std);
                    window_deadline_tokio = Some(now_tok);
                    sleep.as_mut().reset(now_tok + base_window);
                }
            }
            res = &mut t2, if ts2.is_none() => {
                ts2 = Some(res.expect("trigger task 2 panicked"));
                if ts1.is_some() && window_started_at.is_none() {
                    let now_std = Instant::now();
                    let now_tok = tokio::time::Instant::now();
                    window_started_at = Some(now_std);
                    window_deadline_tokio = Some(now_tok);
                    sleep.as_mut().reset(now_tok + base_window);
                }
            }
            () = &mut sleep => {
                if window_started_at.is_none() {
                    sender_stall_anomaly = true;
                }
                break;
            }
        }
    }

    let base_end = Instant::now();

    // Ensure trigger tasks are finished before computing t0.
    if ts1.is_none() {
        if sender_stall_anomaly {
            t1.abort();
            let _ = t1.await;
        } else {
            ts1 = Some(t1.await.expect("trigger task 1 panicked"));
        }
    }
    if ts2.is_none() {
        if sender_stall_anomaly {
            t2.abort();
            let _ = t2.await;
        } else {
            ts2 = Some(t2.await.expect("trigger task 2 panicked"));
        }
    }

    let (t0, trigger_skew_us) = match (ts1, ts2) {
        (Some(a), Some(b)) => {
            if a <= b {
                (a, b.saturating_duration_since(a).as_micros() as u64)
            } else {
                (b, a.saturating_duration_since(b).as_micros() as u64)
            }
        }
        (Some(a), None) | (None, Some(a)) => (a, 0),
        (None, None) => (base_end, 0),
    };

    let base_o1 = SlotOutcome::from_opt(r1.as_ref().map(|(res, _)| res));
    let base_o2 = SlotOutcome::from_opt(r2.as_ref().map(|(res, _)| res));
    let base_elapsed_us = window_started_at
        .map_or_else(
            || base_end.saturating_duration_since(t0),
            |ws| base_end.saturating_duration_since(ws),
        )
        .as_micros() as u64;

    let mut extended = false;
    let mut ext_end = base_end;

    // Phase 2: optional extended observation window if incomplete at base cutoff.
    if !(r1.is_some() && r2.is_some())
        && let Some(ext_win) = extended_window
    {
        extended = true;
        let anchor_tok = window_deadline_tokio.unwrap_or_else(tokio::time::Instant::now);
        sleep.as_mut().reset(anchor_tok + ext_win);
        loop {
            if r1.is_some() && r2.is_some() {
                break;
            }
            tokio::select! {
                res = &mut reply1_rx, if r1.is_none() => {
                    r1 = Some((res, Instant::now()));
                }
                res = &mut reply2_rx, if r2.is_none() => {
                    r2 = Some((res, Instant::now()));
                }
                () = &mut sleep => {
                    break;
                }
            }
        }
        ext_end = Instant::now();
    }

    let ext_o1 = SlotOutcome::from_opt(r1.as_ref().map(|(res, _)| res));
    let ext_o2 = SlotOutcome::from_opt(r2.as_ref().map(|(res, _)| res));
    let ext_elapsed_us = window_started_at
        .map_or_else(
            || ext_end.saturating_duration_since(t0),
            |ws| ext_end.saturating_duration_since(ws),
        )
        .as_micros() as u64;

    let reply1_us = r1.map(|(_, at)| at.saturating_duration_since(t0).as_micros() as u64);
    let reply2_us = r2.map(|(_, at)| at.saturating_duration_since(t0).as_micros() as u64);

    let q1_depth = MPSC_CAPACITY.saturating_sub(tx1.capacity());
    let q2_depth = MPSC_CAPACITY.saturating_sub(tx2.capacity());

    PairObservation {
        base_o1,
        base_o2,
        base_elapsed_us,
        extended,
        ext_o1,
        ext_o2,
        ext_elapsed_us,
        reply1_us,
        reply2_us,
        trigger_skew_us,
        q1_depth,
        q2_depth,
        sender_stall_anomaly,
    }
}

async fn stop_and_verify_actors(
    tx1: mpsc::Sender<Msg>,
    tx2: mpsc::Sender<Msg>,
    a1: tokio::task::JoinHandle<()>,
    a2: tokio::task::JoinHandle<()>,
    tok1: Arc<()>,
    tok2: Arc<()>,
) -> usize {
    drop(tx1);
    drop(tx2);
    a1.abort();
    a2.abort();
    let _ = a1.await;
    let _ = a2.await;
    let mut leaks = 0usize;
    if Arc::strong_count(&tok1) != 1 {
        leaks += 1;
    }
    if Arc::strong_count(&tok2) != 1 {
        leaks += 1;
    }
    leaks
}

#[derive(Default)]
struct LatencyStats {
    samples_us: Vec<u64>,
}

impl LatencyStats {
    fn push(&mut self, us: u64) {
        self.samples_us.push(us);
    }

    fn summary_line(&mut self, label: &str) -> String {
        if self.samples_us.is_empty() {
            return format!("{label}: n=0");
        }
        self.samples_us.sort_unstable();
        let n = self.samples_us.len();
        let min = self.samples_us[0] as f64 / 1000.0;
        let max = self.samples_us[n - 1] as f64 / 1000.0;
        let median = if n % 2 == 1 {
            self.samples_us[n / 2] as f64 / 1000.0
        } else {
            (self.samples_us[n / 2 - 1] as f64 + self.samples_us[n / 2] as f64) / 2000.0
        };
        let p95_idx = (n * 95).div_ceil(100).saturating_sub(1).min(n - 1);
        let p99_idx = (n * 99).div_ceil(100).saturating_sub(1).min(n - 1);
        let p95 = self.samples_us[p95_idx] as f64 / 1000.0;
        let p99 = self.samples_us[p99_idx] as f64 / 1000.0;
        format!(
            "{label}: n={n} min_ms={min:.3} median_ms={median:.3} p95_ms={p95:.3} p99_ms={p99:.3} max_ms={max:.3}"
        )
    }
}

#[derive(Default)]
struct AbCounts {
    both_answered: usize,
    one_a1_only: usize,
    one_a2_only: usize,
    neither: usize,
    other_error_trials: usize,
    sender_anomalies: usize,
    actor_leaks: usize,
    depth_1_1_on_neither: usize,
    depth_other_on_neither: usize,
}

impl AbCounts {
    fn record(&mut self, o1: SlotOutcome, o2: SlotOutcome, q1: usize, q2: usize) {
        if matches!(o1, SlotOutcome::OtherError) || matches!(o2, SlotOutcome::OtherError) {
            self.other_error_trials += 1;
            return;
        }
        match (o1, o2) {
            (SlotOutcome::Answered, SlotOutcome::Answered) => self.both_answered += 1,
            (SlotOutcome::Answered, SlotOutcome::WindowExpired) => self.one_a1_only += 1,
            (SlotOutcome::WindowExpired, SlotOutcome::Answered) => self.one_a2_only += 1,
            (SlotOutcome::WindowExpired, SlotOutcome::WindowExpired) => {
                self.neither += 1;
                if q1 == 1 && q2 == 1 {
                    self.depth_1_1_on_neither += 1;
                } else {
                    self.depth_other_on_neither += 1;
                }
            }
            _ => self.other_error_trials += 1,
        }
    }

    fn one_total(&self) -> usize {
        self.one_a1_only + self.one_a2_only
    }
}

async fn run_part_a(
    run_id: &str,
    trials: usize,
    window_ms: u64,
    extended_count: usize,
    extended_ms: u64,
    pre_ping_ready: bool,
) {
    let base_window = Duration::from_millis(window_ms);
    let ext_window = Duration::from_millis(extended_ms);
    let mut base_counts = AbCounts::default();
    let mut final_counts = AbCounts::default();
    let mut completed_lat = LatencyStats::default();
    let mut skew_lat = LatencyStats::default();
    let mut extended_used = 0usize;
    let mut extended_recovered = 0usize;

    let label = if pre_ping_ready {
        "diag_d3_ready_actors"
    } else {
        "part_a"
    };

    println!(
        "SECTION {label} run={run_id} trials={trials} window_ms={window_ms} extended_count={extended_count} extended_ms={extended_ms} worker_threads={WORKER_THREADS} mpsc_cap={MPSC_CAPACITY} pre_ping_ready={pre_ping_ready}"
    );

    let suite_start = Instant::now();

    for trial in 0..trials {
        let (tx1, rx1) = mpsc::channel::<Msg>(MPSC_CAPACITY);
        let (tx2, rx2) = mpsc::channel::<Msg>(MPSC_CAPACITY);
        let tok1 = Arc::new(());
        let tok2 = Arc::new(());

        let a1 = tokio::spawn(run_actor(
            1,
            rx1,
            tx2.clone(),
            None,
            None,
            Arc::clone(&tok1),
        ));
        let a2 = tokio::spawn(run_actor(
            2,
            rx2,
            tx1.clone(),
            None,
            None,
            Arc::clone(&tok2),
        ));

        if pre_ping_ready {
            let (p1_tx, p1_rx) = oneshot::channel::<u64>();
            let (p2_tx, p2_rx) = oneshot::channel::<u64>();
            tx1.send(Msg::Query { reply: p1_tx })
                .await
                .expect("ready ping 1 send");
            tx2.send(Msg::Query { reply: p2_tx })
                .await
                .expect("ready ping 2 send");
            let r1 = p1_rx.await.expect("ready ping 1 recv");
            let r2 = p2_rx.await.expect("ready ping 2 recv");
            assert_eq!(r1, 1);
            assert_eq!(r2, 2);
        }

        let allow_ext = if extended_used < extended_count {
            Some(ext_window)
        } else {
            None
        };

        let obs = run_trigger_pair_observation(&tx1, &tx2, base_window, allow_ext).await;
        let leaks = stop_and_verify_actors(tx1, tx2, a1, a2, tok1, tok2).await;

        base_counts.record(obs.base_o1, obs.base_o2, obs.q1_depth, obs.q2_depth);
        final_counts.record(obs.ext_o1, obs.ext_o2, obs.q1_depth, obs.q2_depth);
        base_counts.actor_leaks += leaks;
        if obs.sender_stall_anomaly {
            base_counts.sender_anomalies += 1;
        }
        skew_lat.push(obs.trigger_skew_us);

        if obs.base_o1 == SlotOutcome::Answered && obs.base_o2 == SlotOutcome::Answered {
            let last_us = obs.reply1_us.unwrap_or(0).max(obs.reply2_us.unwrap_or(0));
            completed_lat.push(last_us);
        }

        if obs.extended {
            extended_used += 1;
            let recovered = obs.ext_o1 != obs.base_o1 || obs.ext_o2 != obs.base_o2;
            if recovered {
                extended_recovered += 1;
            }
            println!(
                "EXTENDED {label} run={run_id} trial={trial} base=({},{}) base_ms={:.3} ext=({},{}) ext_ms={:.3} mailbox_depth=({},{}) recovered={recovered}",
                obs.base_o1.label(),
                obs.base_o2.label(),
                obs.base_elapsed_us as f64 / 1000.0,
                obs.ext_o1.label(),
                obs.ext_o2.label(),
                obs.ext_elapsed_us as f64 / 1000.0,
                obs.q1_depth,
                obs.q2_depth,
            );
        }
    }

    let wall_s = suite_start.elapsed().as_secs_f64();
    println!(
        "SUMMARY {label} run={run_id} trials={trials} window_ms={window_ms} both={} one={} (a1_only={} a2_only={}) neither={} other_errors={} mailbox_1_1_on_neither={} mailbox_other_on_neither={} extended_checked={} extended_recovered={} sender_anomalies={} actor_leaks={} wall_s={wall_s:.3}",
        base_counts.both_answered,
        base_counts.one_total(),
        base_counts.one_a1_only,
        base_counts.one_a2_only,
        base_counts.neither,
        base_counts.other_error_trials,
        base_counts.depth_1_1_on_neither,
        base_counts.depth_other_on_neither,
        extended_used,
        extended_recovered,
        base_counts.sender_anomalies,
        base_counts.actor_leaks,
    );
    println!(
        "SUMMARY_AFTER_EXT {label} run={run_id} both={} one={} neither={} other_errors={}",
        final_counts.both_answered,
        final_counts.one_total(),
        final_counts.neither,
        final_counts.other_error_trials,
    );
    println!(
        "LATENCY {label} run={run_id} {}",
        completed_lat.summary_line("both_completed_last_reply")
    );
    println!(
        "LATENCY {label} run={run_id} {}",
        skew_lat.summary_line("trigger_barrier_skew")
    );
}

async fn run_part_b(
    run_id: &str,
    trials: usize,
    window_ms: u64,
    extended_count: usize,
    extended_ms: u64,
) {
    let base_window = Duration::from_millis(window_ms);
    let ext_window = Duration::from_millis(extended_ms);
    let mut base_counts = AbCounts::default();
    let mut final_counts = AbCounts::default();
    let mut completed_lat = LatencyStats::default();
    let mut extended_checked = 0usize;
    let mut extended_recovered = 0usize;

    println!(
        "SECTION part_b run={run_id} trials={trials} window_ms={window_ms} extended_count={extended_count} extended_ms={extended_ms} worker_threads={WORKER_THREADS} mpsc_cap={MPSC_CAPACITY}"
    );

    let suite_start = Instant::now();

    for trial in 0..trials {
        let (tx1, rx1) = mpsc::channel::<Msg>(MPSC_CAPACITY);
        let (tx2, rx2) = mpsc::channel::<Msg>(MPSC_CAPACITY);
        let tok1 = Arc::new(());
        let tok2 = Arc::new(());
        let handler_barrier = Arc::new(Barrier::new(2));

        let a1 = tokio::spawn(run_actor(
            1,
            rx1,
            tx2.clone(),
            Some(Arc::clone(&handler_barrier)),
            None,
            Arc::clone(&tok1),
        ));
        let a2 = tokio::spawn(run_actor(
            2,
            rx2,
            tx1.clone(),
            Some(Arc::clone(&handler_barrier)),
            None,
            Arc::clone(&tok2),
        ));

        let allow_ext = if trial < extended_count {
            Some(ext_window)
        } else {
            None
        };

        let obs = run_trigger_pair_observation(&tx1, &tx2, base_window, allow_ext).await;
        let leaks = stop_and_verify_actors(tx1, tx2, a1, a2, tok1, tok2).await;

        base_counts.record(obs.base_o1, obs.base_o2, obs.q1_depth, obs.q2_depth);
        final_counts.record(obs.ext_o1, obs.ext_o2, obs.q1_depth, obs.q2_depth);
        base_counts.actor_leaks += leaks;
        if obs.sender_stall_anomaly {
            base_counts.sender_anomalies += 1;
        }

        if obs.base_o1 == SlotOutcome::Answered && obs.base_o2 == SlotOutcome::Answered {
            let last_us = obs.reply1_us.unwrap_or(0).max(obs.reply2_us.unwrap_or(0));
            completed_lat.push(last_us);
        }

        if obs.extended {
            extended_checked += 1;
            let recovered = obs.ext_o1 != obs.base_o1 || obs.ext_o2 != obs.base_o2;
            if recovered {
                extended_recovered += 1;
            }
            println!(
                "EXTENDED part_b run={run_id} trial={trial} base=({},{}) base_ms={:.3} ext=({},{}) ext_ms={:.3} mailbox_depth=({},{}) recovered={recovered}",
                obs.base_o1.label(),
                obs.base_o2.label(),
                obs.base_elapsed_us as f64 / 1000.0,
                obs.ext_o1.label(),
                obs.ext_o2.label(),
                obs.ext_elapsed_us as f64 / 1000.0,
                obs.q1_depth,
                obs.q2_depth,
            );
        }
    }

    let wall_s = suite_start.elapsed().as_secs_f64();
    println!(
        "SUMMARY part_b run={run_id} trials={trials} window_ms={window_ms} extended_ms={extended_ms} both={} one={} (a1_only={} a2_only={}) neither={} other_errors={} mailbox_1_1_on_neither={} mailbox_other_on_neither={} extended_checked={} extended_recovered={} sender_anomalies={} actor_leaks={} wall_s={wall_s:.3}",
        base_counts.both_answered,
        base_counts.one_total(),
        base_counts.one_a1_only,
        base_counts.one_a2_only,
        base_counts.neither,
        base_counts.other_error_trials,
        base_counts.depth_1_1_on_neither,
        base_counts.depth_other_on_neither,
        extended_checked,
        extended_recovered,
        base_counts.sender_anomalies,
        base_counts.actor_leaks,
    );
    println!(
        "SUMMARY_AFTER_EXT part_b run={run_id} both={} one={} neither={} other_errors={}",
        final_counts.both_answered,
        final_counts.one_total(),
        final_counts.neither,
        final_counts.other_error_trials,
    );
    println!(
        "LATENCY part_b run={run_id} {}",
        completed_lat.summary_line("both_completed_last_reply")
    );
}

#[derive(Default)]
struct PartCCounts {
    // Breakdown of (a1, a2) outcomes for the initial forced-overlap pair.
    both_answered: usize,
    one_ans_one_timeout_a1_ans: usize,
    one_ans_one_timeout_a2_ans: usize,
    both_timeout: usize,
    one_completed_only: usize,
    neither_completed: usize,
    other_combinations: usize,
    // Exact normal-answer counts per trial (0, 1, or 2 normal answers).
    ans_both: usize,
    ans_one: usize,
    ans_zero: usize,
    // Later Trigger outcomes.
    later_answered: usize,
    later_timeout: usize,
    later_other_error: usize,
    later_window_expired: usize,
    // Later Trigger stratified by target actor.
    later_to_a1_answered: usize,
    later_to_a1_other: usize,
    later_to_a2_answered: usize,
    later_to_a2_other: usize,
    // Later Trigger stratified by whether initial pair had 1 timeout vs 2 timeouts.
    later_after_1ans_1to_answered: usize,
    later_after_1ans_1to_other: usize,
    later_after_2to_answered: usize,
    later_after_2to_other: usize,
    sender_anomalies: usize,
    actor_leaks: usize,
}

async fn send_single_trigger(
    tx: &mpsc::Sender<Msg>,
    outer_window: Duration,
) -> (SlotOutcome, u64) {
    let (r_tx, r_rx) = oneshot::channel::<TriggerReply>();
    let t0 = Instant::now();
    if tx.send(Msg::Trigger { reply: r_tx }).await.is_err() {
        return (SlotOutcome::OtherError, t0.elapsed().as_micros() as u64);
    }
    match tokio::time::timeout(outer_window, r_rx).await {
        Ok(res) => (
            SlotOutcome::from_opt(Some(&res)),
            t0.elapsed().as_micros() as u64,
        ),
        Err(_) => (SlotOutcome::WindowExpired, t0.elapsed().as_micros() as u64),
    }
}

async fn run_part_c(run_id: &str, trials: usize, timeout_ms: u64, outer_window_ms: u64) {
    let peer_timeout = Duration::from_millis(timeout_ms);
    let outer_window = Duration::from_millis(outer_window_ms);

    let mut counts = PartCCounts::default();
    let mut last_reply_lat = LatencyStats::default();
    let mut first_reply_lat = LatencyStats::default();
    let mut reply_gap_lat = LatencyStats::default();
    let mut last_answer_lat = LatencyStats::default();
    let mut later_lat = LatencyStats::default();

    println!(
        "SECTION part_c run={run_id} trials={trials} peer_timeout_ms={timeout_ms} outer_window_ms={outer_window_ms} worker_threads={WORKER_THREADS} mpsc_cap={MPSC_CAPACITY}"
    );

    let suite_start = Instant::now();

    for trial in 0..trials {
        let (tx1, rx1) = mpsc::channel::<Msg>(MPSC_CAPACITY);
        let (tx2, rx2) = mpsc::channel::<Msg>(MPSC_CAPACITY);
        let tok1 = Arc::new(());
        let tok2 = Arc::new(());
        let handler_barrier = Arc::new(Barrier::new(2));

        let a1 = tokio::spawn(run_actor(
            1,
            rx1,
            tx2.clone(),
            Some(Arc::clone(&handler_barrier)),
            Some(peer_timeout),
            Arc::clone(&tok1),
        ));
        let a2 = tokio::spawn(run_actor(
            2,
            rx2,
            tx1.clone(),
            Some(Arc::clone(&handler_barrier)),
            Some(peer_timeout),
            Arc::clone(&tok2),
        ));

        let obs = run_trigger_pair_observation(&tx1, &tx2, outer_window, None).await;
        if obs.sender_stall_anomaly {
            counts.sender_anomalies += 1;
        }

        let o1 = obs.base_o1;
        let o2 = obs.base_o2;

        match usize::from(o1 == SlotOutcome::Answered) + usize::from(o2 == SlotOutcome::Answered) {
            2 => counts.ans_both += 1,
            1 => counts.ans_one += 1,
            _ => counts.ans_zero += 1,
        }

        let initial_class = match (o1, o2) {
            (SlotOutcome::Answered, SlotOutcome::Answered) => {
                counts.both_answered += 1;
                "2ans"
            }
            (SlotOutcome::Answered, SlotOutcome::PeerTimeout) => {
                counts.one_ans_one_timeout_a1_ans += 1;
                "1ans_1to"
            }
            (SlotOutcome::PeerTimeout, SlotOutcome::Answered) => {
                counts.one_ans_one_timeout_a2_ans += 1;
                "1ans_1to"
            }
            (SlotOutcome::PeerTimeout, SlotOutcome::PeerTimeout) => {
                counts.both_timeout += 1;
                "2to"
            }
            (a, b) if a.is_completed_any() ^ b.is_completed_any() => {
                counts.one_completed_only += 1;
                "one_only"
            }
            (SlotOutcome::WindowExpired, SlotOutcome::WindowExpired) => {
                counts.neither_completed += 1;
                "neither"
            }
            _ => {
                counts.other_combinations += 1;
                "other"
            }
        };

        if let (Some(u1), Some(u2)) = (obs.reply1_us, obs.reply2_us) {
            first_reply_lat.push(u1.min(u2));
            last_reply_lat.push(u1.max(u2));
            reply_gap_lat.push(u1.abs_diff(u2));
        }
        let ans_times: [Option<u64>; 2] = [
            if o1 == SlotOutcome::Answered {
                obs.reply1_us
            } else {
                None
            },
            if o2 == SlotOutcome::Answered {
                obs.reply2_us
            } else {
                None
            },
        ];
        if let Some(last_ans) = ans_times.into_iter().flatten().max() {
            last_answer_lat.push(last_ans);
        }

        // Send one more Trigger to one actor of the same pair (alternating Actor 1 / Actor 2).
        let target_is_a1 = trial % 2 == 0;
        let target_tx = if target_is_a1 { &tx1 } else { &tx2 };
        let (later_outcome, later_us) = send_single_trigger(target_tx, outer_window).await;

        let leaks = stop_and_verify_actors(tx1, tx2, a1, a2, tok1, tok2).await;
        counts.actor_leaks += leaks;

        later_lat.push(later_us);
        match later_outcome {
            SlotOutcome::Answered => counts.later_answered += 1,
            SlotOutcome::PeerTimeout => counts.later_timeout += 1,
            SlotOutcome::OtherError => counts.later_other_error += 1,
            SlotOutcome::WindowExpired => counts.later_window_expired += 1,
        }
        if target_is_a1 {
            if later_outcome == SlotOutcome::Answered {
                counts.later_to_a1_answered += 1;
            } else {
                counts.later_to_a1_other += 1;
            }
        } else if later_outcome == SlotOutcome::Answered {
            counts.later_to_a2_answered += 1;
        } else {
            counts.later_to_a2_other += 1;
        }
        if initial_class == "1ans_1to" {
            if later_outcome == SlotOutcome::Answered {
                counts.later_after_1ans_1to_answered += 1;
            } else {
                counts.later_after_1ans_1to_other += 1;
            }
        } else if initial_class == "2to" {
            if later_outcome == SlotOutcome::Answered {
                counts.later_after_2to_answered += 1;
            } else {
                counts.later_after_2to_other += 1;
            }
        }
    }

    let one_ans_one_to = counts.one_ans_one_timeout_a1_ans + counts.one_ans_one_timeout_a2_ans;
    let both_completed_any = counts.both_answered + one_ans_one_to + counts.both_timeout;
    let wall_s = suite_start.elapsed().as_secs_f64();

    println!(
        "SUMMARY part_c run={run_id} trials={trials} peer_timeout_ms={timeout_ms} outer_window_ms={outer_window_ms} both_completed_any={both_completed_any} one_completed_any={} neither_completed={} other_combinations={} | breakdown: both_answered={} one_answer_one_timeout={one_ans_one_to} (a1_ans={} a2_ans={}) both_timeout={} | answers_only_counts: both_ans={} one_ans={} zero_ans={} | sender_anomalies={} actor_leaks={} wall_s={wall_s:.3}",
        counts.one_completed_only,
        counts.neither_completed,
        counts.other_combinations,
        counts.both_answered,
        counts.one_ans_one_timeout_a1_ans,
        counts.one_ans_one_timeout_a2_ans,
        counts.both_timeout,
        counts.ans_both,
        counts.ans_one,
        counts.ans_zero,
        counts.sender_anomalies,
        counts.actor_leaks,
    );
    println!(
        "LATER_TRIGGER part_c run={run_id} trials={trials} answered={} peer_timeout={} other_error={} window_expired={} | to_a1_ans={} to_a1_other={} to_a2_ans={} to_a2_other={} | after_1ans_1to_ans={} after_1ans_1to_other={} after_2to_ans={} after_2to_other={}",
        counts.later_answered,
        counts.later_timeout,
        counts.later_other_error,
        counts.later_window_expired,
        counts.later_to_a1_answered,
        counts.later_to_a1_other,
        counts.later_to_a2_answered,
        counts.later_to_a2_other,
        counts.later_after_1ans_1to_answered,
        counts.later_after_1ans_1to_other,
        counts.later_after_2to_answered,
        counts.later_after_2to_other,
    );
    println!(
        "LATENCY part_c run={run_id} {}",
        last_reply_lat.summary_line("triggers_to_last_reply_any")
    );
    println!(
        "LATENCY part_c run={run_id} {}",
        last_answer_lat.summary_line("triggers_to_last_normal_answer")
    );
    println!(
        "LATENCY part_c run={run_id} {}",
        first_reply_lat.summary_line("triggers_to_first_reply_any")
    );
    println!(
        "LATENCY part_c run={run_id} {}",
        reply_gap_lat.summary_line("abs_gap_between_two_replies")
    );
    println!(
        "LATENCY part_c run={run_id} {}",
        later_lat.summary_line("later_trigger_reply")
    );
}

async fn run_diag_d2(trials: usize, window_ms: u64) {
    let base_window = Duration::from_millis(window_ms);
    let mut counts = AbCounts::default();
    let mut completed_lat = LatencyStats::default();
    let mut both_awaiting_peer = 0usize;
    let mut other_phase_pairs = 0usize;

    println!(
        "SECTION diag_d2_wide_window_and_phase trials={trials} window_ms={window_ms} worker_threads={WORKER_THREADS} mpsc_cap={MPSC_CAPACITY}"
    );
    let suite_start = Instant::now();

    for trial in 0..trials {
        let (tx1, rx1) = mpsc::channel::<Msg>(MPSC_CAPACITY);
        let (tx2, rx2) = mpsc::channel::<Msg>(MPSC_CAPACITY);
        let tok1 = Arc::new(());
        let tok2 = Arc::new(());
        let phase1 = Arc::new(AtomicU8::new(PHASE_IDLE));
        let phase2 = Arc::new(AtomicU8::new(PHASE_IDLE));

        let a1 = tokio::spawn(run_actor_probed(
            1,
            rx1,
            tx2.clone(),
            Arc::clone(&phase1),
            Arc::clone(&tok1),
        ));
        let a2 = tokio::spawn(run_actor_probed(
            2,
            rx2,
            tx1.clone(),
            Arc::clone(&phase2),
            Arc::clone(&tok2),
        ));

        let obs = run_trigger_pair_observation(&tx1, &tx2, base_window, None).await;
        let p1 = phase1.load(Ordering::Relaxed);
        let p2 = phase2.load(Ordering::Relaxed);
        let leaks = stop_and_verify_actors(tx1, tx2, a1, a2, tok1, tok2).await;

        counts.record(obs.base_o1, obs.base_o2, obs.q1_depth, obs.q2_depth);
        counts.actor_leaks += leaks;
        if obs.sender_stall_anomaly {
            counts.sender_anomalies += 1;
        }
        if obs.base_o1 == SlotOutcome::Answered && obs.base_o2 == SlotOutcome::Answered {
            let last_us = obs.reply1_us.unwrap_or(0).max(obs.reply2_us.unwrap_or(0));
            completed_lat.push(last_us);
        } else if obs.base_o1 == SlotOutcome::WindowExpired
            && obs.base_o2 == SlotOutcome::WindowExpired
        {
            if p1 == PHASE_AWAITING_PEER && p2 == PHASE_AWAITING_PEER {
                both_awaiting_peer += 1;
            } else {
                other_phase_pairs += 1;
                println!(
                    "DIAG_D2_NON_AWAITING trial={trial} phases=({},{}) mailbox_depth=({},{})",
                    phase_name(p1),
                    phase_name(p2),
                    obs.q1_depth,
                    obs.q2_depth
                );
            }
        }
    }

    let wall_s = suite_start.elapsed().as_secs_f64();
    println!(
        "SUMMARY diag_d2 trials={trials} window_ms={window_ms} both={} one={} (a1_only={} a2_only={}) neither={} other_errors={} on_neither_both_awaiting_peer={both_awaiting_peer} on_neither_other_phases={other_phase_pairs} mailbox_1_1_on_neither={} mailbox_other_on_neither={} sender_anomalies={} actor_leaks={} wall_s={wall_s:.3}",
        counts.both_answered,
        counts.one_total(),
        counts.one_a1_only,
        counts.one_a2_only,
        counts.neither,
        counts.other_error_trials,
        counts.depth_1_1_on_neither,
        counts.depth_other_on_neither,
        counts.sender_anomalies,
        counts.actor_leaks,
    );
    println!(
        "LATENCY diag_d2 {}",
        completed_lat.summary_line("both_completed_last_reply")
    );
}

async fn run_controls() -> bool {
    let mut all_ok = true;
    println!("SECTION controls worker_threads={WORKER_THREADS} mpsc_cap={MPSC_CAPACITY}");

    // Control N1a: Acyclic (A1 queries A2; A2 answers Trigger directly), no handler barrier, 200 trials, 35 ms.
    {
        let trials = 200;
        let window = Duration::from_millis(35);
        let mut both = 0usize;
        let mut one = 0usize;
        let mut neither = 0usize;
        let mut leaks = 0usize;
        let mut lat = LatencyStats::default();

        for _ in 0..trials {
            let (tx1, rx1) = mpsc::channel::<Msg>(MPSC_CAPACITY);
            let (tx2, rx2) = mpsc::channel::<Msg>(MPSC_CAPACITY);
            let tok1 = Arc::new(());
            let tok2 = Arc::new(());
            let a1 = tokio::spawn(run_control_actor(
                1,
                ControlActorMode::NormalQueryPeer,
                rx1,
                tx2.clone(),
                None,
                None,
                Arc::clone(&tok1),
            ));
            let a2 = tokio::spawn(run_control_actor(
                2,
                ControlActorMode::DirectAnswer,
                rx2,
                tx1.clone(),
                None,
                None,
                Arc::clone(&tok2),
            ));
            let obs = run_trigger_pair_observation(&tx1, &tx2, window, None).await;
            leaks += stop_and_verify_actors(tx1, tx2, a1, a2, tok1, tok2).await;
            match (obs.base_o1, obs.base_o2) {
                (SlotOutcome::Answered, SlotOutcome::Answered) => {
                    both += 1;
                    lat.push(obs.reply1_us.unwrap_or(0).max(obs.reply2_us.unwrap_or(0)));
                }
                (SlotOutcome::Answered, SlotOutcome::WindowExpired)
                | (SlotOutcome::WindowExpired, SlotOutcome::Answered) => one += 1,
                (SlotOutcome::WindowExpired, SlotOutcome::WindowExpired) => neither += 1,
                _ => {}
            }
        }
        let pass = both == trials && one == 0 && neither == 0 && leaks == 0;
        all_ok &= pass;
        println!(
            "CONTROL N1a_acyclic_no_barrier pass={pass} trials={trials} both={both} one={one} neither={neither} leaks={leaks} {}",
            lat.summary_line("last_reply")
        );
    }

    // Control N1b: Acyclic with handler barrier + 40 ms timeout + later Trigger, 200 trials, 500 ms outer window.
    {
        let trials = 200;
        let peer_timeout = Duration::from_millis(40);
        let outer_window = Duration::from_millis(500);
        let mut both_ans = 0usize;
        let mut timeouts = 0usize;
        let mut incomplete = 0usize;
        let mut later_ans = 0usize;
        let mut leaks = 0usize;
        let mut lat = LatencyStats::default();
        let mut later_lat = LatencyStats::default();

        for trial in 0..trials {
            let (tx1, rx1) = mpsc::channel::<Msg>(MPSC_CAPACITY);
            let (tx2, rx2) = mpsc::channel::<Msg>(MPSC_CAPACITY);
            let tok1 = Arc::new(());
            let tok2 = Arc::new(());
            let barrier = Arc::new(Barrier::new(2));
            let a1 = tokio::spawn(run_control_actor(
                1,
                ControlActorMode::NormalQueryPeer,
                rx1,
                tx2.clone(),
                Some(Arc::clone(&barrier)),
                Some(peer_timeout),
                Arc::clone(&tok1),
            ));
            let a2 = tokio::spawn(run_control_actor(
                2,
                ControlActorMode::DirectAnswer,
                rx2,
                tx1.clone(),
                Some(Arc::clone(&barrier)),
                Some(peer_timeout),
                Arc::clone(&tok2),
            ));
            let obs = run_trigger_pair_observation(&tx1, &tx2, outer_window, None).await;
            if obs.base_o1 == SlotOutcome::Answered && obs.base_o2 == SlotOutcome::Answered {
                both_ans += 1;
                lat.push(obs.reply1_us.unwrap_or(0).max(obs.reply2_us.unwrap_or(0)));
            }
            if obs.base_o1 == SlotOutcome::PeerTimeout || obs.base_o2 == SlotOutcome::PeerTimeout {
                timeouts += 1;
            }
            if !obs.base_o1.is_completed_any() || !obs.base_o2.is_completed_any() {
                incomplete += 1;
            }
            let target_tx = if trial % 2 == 0 { &tx1 } else { &tx2 };
            let (lo, lu) = send_single_trigger(target_tx, outer_window).await;
            if lo == SlotOutcome::Answered {
                later_ans += 1;
            }
            later_lat.push(lu);
            leaks += stop_and_verify_actors(tx1, tx2, a1, a2, tok1, tok2).await;
        }
        let pass =
            both_ans == trials && timeouts == 0 && incomplete == 0 && later_ans == trials && leaks == 0;
        all_ok &= pass;
        println!(
            "CONTROL N1b_acyclic_barrier_timeout pass={pass} trials={trials} both_ans={both_ans} timeouts={timeouts} incomplete={incomplete} later_ans={later_ans} leaks={leaks} {} {}",
            lat.summary_line("last_reply"),
            later_lat.summary_line("later_trigger")
        );
    }

    // Control P1: Deliberate mutual hang (50 trials at 35 ms + 2 trials at 5,000 ms).
    {
        let trials = 50;
        let window = Duration::from_millis(35);
        let mut neither = 0usize;
        let mut other = 0usize;
        let mut leaks = 0usize;
        let mut win_lat = LatencyStats::default();

        for _ in 0..trials {
            let (tx1, rx1) = mpsc::channel::<Msg>(MPSC_CAPACITY);
            let (tx2, rx2) = mpsc::channel::<Msg>(MPSC_CAPACITY);
            let tok1 = Arc::new(());
            let tok2 = Arc::new(());
            let a1 = tokio::spawn(run_control_actor(
                1,
                ControlActorMode::HangForever,
                rx1,
                tx2.clone(),
                None,
                None,
                Arc::clone(&tok1),
            ));
            let a2 = tokio::spawn(run_control_actor(
                2,
                ControlActorMode::HangForever,
                rx2,
                tx1.clone(),
                None,
                None,
                Arc::clone(&tok2),
            ));
            let obs = run_trigger_pair_observation(&tx1, &tx2, window, None).await;
            leaks += stop_and_verify_actors(tx1, tx2, a1, a2, tok1, tok2).await;
            win_lat.push(obs.base_elapsed_us);
            if obs.base_o1 == SlotOutcome::WindowExpired
                && obs.base_o2 == SlotOutcome::WindowExpired
            {
                neither += 1;
            } else {
                other += 1;
            }
        }

        let ext_trials = 2;
        let ext_window = Duration::from_millis(5000);
        let mut ext_neither = 0usize;
        let mut ext_lat = LatencyStats::default();
        for _ in 0..ext_trials {
            let (tx1, rx1) = mpsc::channel::<Msg>(MPSC_CAPACITY);
            let (tx2, rx2) = mpsc::channel::<Msg>(MPSC_CAPACITY);
            let tok1 = Arc::new(());
            let tok2 = Arc::new(());
            let a1 = tokio::spawn(run_control_actor(
                1,
                ControlActorMode::HangForever,
                rx1,
                tx2.clone(),
                None,
                None,
                Arc::clone(&tok1),
            ));
            let a2 = tokio::spawn(run_control_actor(
                2,
                ControlActorMode::HangForever,
                rx2,
                tx1.clone(),
                None,
                None,
                Arc::clone(&tok2),
            ));
            let obs = run_trigger_pair_observation(&tx1, &tx2, window, Some(ext_window)).await;
            leaks += stop_and_verify_actors(tx1, tx2, a1, a2, tok1, tok2).await;
            ext_lat.push(obs.ext_elapsed_us);
            if obs.ext_o1 == SlotOutcome::WindowExpired && obs.ext_o2 == SlotOutcome::WindowExpired
            {
                ext_neither += 1;
            }
        }

        let min_base_ok = win_lat.samples_us.iter().copied().min().unwrap_or(0) >= 34_000;
        let min_ext_ok = ext_lat.samples_us.iter().copied().min().unwrap_or(0) >= 4_950_000;
        let pass = neither == trials
            && other == 0
            && ext_neither == ext_trials
            && leaks == 0
            && min_base_ok
            && min_ext_ok;
        all_ok &= pass;
        println!(
            "CONTROL P1_deliberate_mutual_hang pass={pass} trials={trials} neither={neither} other={other} ext_trials={ext_trials} ext_neither={ext_neither} leaks={leaks} {} {}",
            win_lat.summary_line("base_window"),
            ext_lat.summary_line("ext_5s_window")
        );
    }

    // Control P2: Deliberate asymmetric hang (A1 answers, A2 hangs), 50 trials at 35 ms.
    {
        let trials = 50;
        let window = Duration::from_millis(35);
        let mut a1_only = 0usize;
        let mut other = 0usize;
        let mut leaks = 0usize;
        for _ in 0..trials {
            let (tx1, rx1) = mpsc::channel::<Msg>(MPSC_CAPACITY);
            let (tx2, rx2) = mpsc::channel::<Msg>(MPSC_CAPACITY);
            let tok1 = Arc::new(());
            let tok2 = Arc::new(());
            let a1 = tokio::spawn(run_control_actor(
                1,
                ControlActorMode::DirectAnswer,
                rx1,
                tx2.clone(),
                None,
                None,
                Arc::clone(&tok1),
            ));
            let a2 = tokio::spawn(run_control_actor(
                2,
                ControlActorMode::HangForever,
                rx2,
                tx1.clone(),
                None,
                None,
                Arc::clone(&tok2),
            ));
            let obs = run_trigger_pair_observation(&tx1, &tx2, window, None).await;
            leaks += stop_and_verify_actors(tx1, tx2, a1, a2, tok1, tok2).await;
            if obs.base_o1 == SlotOutcome::Answered && obs.base_o2 == SlotOutcome::WindowExpired {
                a1_only += 1;
            } else {
                other += 1;
            }
        }
        let pass = a1_only == trials && other == 0 && leaks == 0;
        all_ok &= pass;
        println!(
            "CONTROL P2_deliberate_asymmetric_hang pass={pass} trials={trials} one_a1_only={a1_only} other={other} leaks={leaks}"
        );
    }

    // Control P3a: Deliberate double 40 ms timeout, 50 trials, 500 ms outer window.
    {
        let trials = 50;
        let peer_timeout = Duration::from_millis(40);
        let outer_window = Duration::from_millis(500);
        let mut both_to = 0usize;
        let mut other = 0usize;
        let mut leaks = 0usize;
        let mut lat = LatencyStats::default();
        for _ in 0..trials {
            let (tx1, rx1) = mpsc::channel::<Msg>(MPSC_CAPACITY);
            let (tx2, rx2) = mpsc::channel::<Msg>(MPSC_CAPACITY);
            let tok1 = Arc::new(());
            let tok2 = Arc::new(());
            let a1 = tokio::spawn(run_control_actor(
                1,
                ControlActorMode::HangForever,
                rx1,
                tx2.clone(),
                None,
                Some(peer_timeout),
                Arc::clone(&tok1),
            ));
            let a2 = tokio::spawn(run_control_actor(
                2,
                ControlActorMode::HangForever,
                rx2,
                tx1.clone(),
                None,
                Some(peer_timeout),
                Arc::clone(&tok2),
            ));
            let obs = run_trigger_pair_observation(&tx1, &tx2, outer_window, None).await;
            leaks += stop_and_verify_actors(tx1, tx2, a1, a2, tok1, tok2).await;
            if obs.base_o1 == SlotOutcome::PeerTimeout && obs.base_o2 == SlotOutcome::PeerTimeout {
                both_to += 1;
                lat.push(obs.reply1_us.unwrap_or(0).max(obs.reply2_us.unwrap_or(0)));
            } else {
                other += 1;
            }
        }
        let min_ok = lat.samples_us.iter().copied().min().unwrap_or(0) >= 39_000;
        let pass = both_to == trials && other == 0 && leaks == 0 && min_ok;
        all_ok &= pass;
        println!(
            "CONTROL P3a_deliberate_double_timeout pass={pass} trials={trials} both_timeout={both_to} other={other} leaks={leaks} {}",
            lat.summary_line("last_reply")
        );
    }

    // Control P3b: Mixed 15 ms normal answer (A1) + 40 ms timeout (A2), 50 trials, 500 ms outer window.
    {
        let trials = 50;
        let peer_timeout = Duration::from_millis(40);
        let outer_window = Duration::from_millis(500);
        let mut mixed = 0usize;
        let mut other = 0usize;
        let mut leaks = 0usize;
        let mut ans_lat = LatencyStats::default();
        let mut to_lat = LatencyStats::default();
        for _ in 0..trials {
            let (tx1, rx1) = mpsc::channel::<Msg>(MPSC_CAPACITY);
            let (tx2, rx2) = mpsc::channel::<Msg>(MPSC_CAPACITY);
            let tok1 = Arc::new(());
            let tok2 = Arc::new(());
            let a1 = tokio::spawn(run_control_actor(
                1,
                ControlActorMode::SleepThenAnswer(Duration::from_millis(15)),
                rx1,
                tx2.clone(),
                None,
                Some(peer_timeout),
                Arc::clone(&tok1),
            ));
            let a2 = tokio::spawn(run_control_actor(
                2,
                ControlActorMode::HangForever,
                rx2,
                tx1.clone(),
                None,
                Some(peer_timeout),
                Arc::clone(&tok2),
            ));
            let obs = run_trigger_pair_observation(&tx1, &tx2, outer_window, None).await;
            leaks += stop_and_verify_actors(tx1, tx2, a1, a2, tok1, tok2).await;
            if obs.base_o1 == SlotOutcome::Answered && obs.base_o2 == SlotOutcome::PeerTimeout {
                mixed += 1;
                ans_lat.push(obs.reply1_us.unwrap_or(0));
                to_lat.push(obs.reply2_us.unwrap_or(0));
            } else {
                other += 1;
            }
        }
        let ans_min = ans_lat.samples_us.iter().copied().min().unwrap_or(0);
        let ans_max = ans_lat.samples_us.iter().copied().max().unwrap_or(u64::MAX);
        let to_min = to_lat.samples_us.iter().copied().min().unwrap_or(0);
        let ans_ok = ans_min >= 14_000 && ans_max < 35_000;
        let to_ok = to_min >= 39_000;
        let pass = mixed == trials && other == 0 && leaks == 0 && ans_ok && to_ok;
        all_ok &= pass;
        println!(
            "CONTROL P3b_mixed_15ms_answer_40ms_timeout pass={pass} trials={trials} a1_ans_a2_to={mixed} other={other} leaks={leaks} {} {}",
            ans_lat.summary_line("a1_answer"),
            to_lat.summary_line("a2_timeout")
        );
    }

    println!("CONTROLS_ALL_PASSED={all_ok}");
    all_ok
}

async fn run_diag_d4_reverse(trials: usize, timeout_ms: u64, outer_window_ms: u64) {
    let peer_timeout = Duration::from_millis(timeout_ms);
    let outer_window = Duration::from_millis(outer_window_ms);

    let mut both_ans = 0usize;
    let mut a1_ans_a2_to = 0usize;
    let mut a2_ans_a1_to = 0usize;
    let mut both_to = 0usize;
    let mut other = 0usize;
    let mut later_ans = 0usize;
    let mut leaks = 0usize;

    println!(
        "SECTION diag_d4_part_c_reverse_spawn trials={trials} peer_timeout_ms={timeout_ms} outer_window_ms={outer_window_ms} worker_threads={WORKER_THREADS} mpsc_cap={MPSC_CAPACITY}"
    );
    let suite_start = Instant::now();

    for trial in 0..trials {
        let (tx1, rx1) = mpsc::channel::<Msg>(MPSC_CAPACITY);
        let (tx2, rx2) = mpsc::channel::<Msg>(MPSC_CAPACITY);
        let tok1 = Arc::new(());
        let tok2 = Arc::new(());
        let handler_barrier = Arc::new(Barrier::new(2));

        // Reversed spawn order: Actor 2 spawned before Actor 1.
        let a2 = tokio::spawn(run_actor(
            2,
            rx2,
            tx1.clone(),
            Some(Arc::clone(&handler_barrier)),
            Some(peer_timeout),
            Arc::clone(&tok2),
        ));
        let a1 = tokio::spawn(run_actor(
            1,
            rx1,
            tx2.clone(),
            Some(Arc::clone(&handler_barrier)),
            Some(peer_timeout),
            Arc::clone(&tok1),
        ));

        // Reversed trigger-task spawn order: pass (&tx2, &tx1) so tx2's trigger task spawns first.
        let obs = run_trigger_pair_observation(&tx2, &tx1, outer_window, None).await;
        // Map back to (o1 = Actor 1, o2 = Actor 2).
        let o2 = obs.base_o1;
        let o1 = obs.base_o2;

        match (o1, o2) {
            (SlotOutcome::Answered, SlotOutcome::Answered) => both_ans += 1,
            (SlotOutcome::Answered, SlotOutcome::PeerTimeout) => a1_ans_a2_to += 1,
            (SlotOutcome::PeerTimeout, SlotOutcome::Answered) => a2_ans_a1_to += 1,
            (SlotOutcome::PeerTimeout, SlotOutcome::PeerTimeout) => both_to += 1,
            _ => other += 1,
        }

        let target_tx = if trial % 2 == 0 { &tx1 } else { &tx2 };
        let (later_outcome, _) = send_single_trigger(target_tx, outer_window).await;
        if later_outcome == SlotOutcome::Answered {
            later_ans += 1;
        }
        leaks += stop_and_verify_actors(tx1, tx2, a1, a2, tok1, tok2).await;
    }

    let wall_s = suite_start.elapsed().as_secs_f64();
    println!(
        "SUMMARY diag_d4_reverse trials={trials} both_answered={both_ans} one_answer_one_timeout={} (a1_ans={a1_ans_a2_to} a2_ans={a2_ans_a1_to}) both_timeout={both_to} other={other} later_answered={later_ans} actor_leaks={leaks} wall_s={wall_s:.3}",
        a1_ans_a2_to + a2_ans_a1_to
    );
}

fn parse_flag_u64(args: &[String], flag: &str, default: u64) -> u64 {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| {
            w[1].parse::<u64>()
                .unwrap_or_else(|e| panic!("invalid value for {flag}: {} ({e})", w[1]))
        })
        .unwrap_or(default)
}

fn parse_flag_str<'a>(args: &'a [String], flag: &str, default: &'a str) -> &'a str {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].as_str())
        .unwrap_or(default)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let Some(cmd) = args.get(1).map(String::as_str) else {
        eprintln!(
            "Usage: k01 <controls|part-a|part-b|part-c|diag-d2|diag-d3|diag-d4-reverse> [flags]"
        );
        return ExitCode::from(2);
    };

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(WORKER_THREADS)
        .enable_time()
        .build()
        .expect("failed to build tokio multi-thread runtime with 2 worker threads");

    match cmd {
        "controls" => {
            let ok = rt.block_on(run_controls());
            if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        "part-a" => {
            let run_id = parse_flag_str(&args, "--run", "1");
            let trials = parse_flag_u64(&args, "--trials", 2000) as usize;
            let window_ms = parse_flag_u64(&args, "--window-ms", 35);
            let extended_count = parse_flag_u64(&args, "--extended-count", 3) as usize;
            let extended_ms = parse_flag_u64(&args, "--extended-ms", 2000);
            rt.block_on(run_part_a(
                run_id,
                trials,
                window_ms,
                extended_count,
                extended_ms,
                false,
            ));
            ExitCode::SUCCESS
        }
        "part-b" => {
            let run_id = parse_flag_str(&args, "--run", "1");
            let trials = parse_flag_u64(&args, "--trials", 200) as usize;
            let window_ms = parse_flag_u64(&args, "--window-ms", 40);
            let extended_count = parse_flag_u64(&args, "--extended-count", 3) as usize;
            let extended_ms = parse_flag_u64(&args, "--extended-ms", 5000);
            rt.block_on(run_part_b(
                run_id,
                trials,
                window_ms,
                extended_count,
                extended_ms,
            ));
            ExitCode::SUCCESS
        }
        "part-c" => {
            let run_id = parse_flag_str(&args, "--run", "1");
            let trials = parse_flag_u64(&args, "--trials", 200) as usize;
            let timeout_ms = parse_flag_u64(&args, "--timeout-ms", 40);
            let outer_window_ms = parse_flag_u64(&args, "--outer-window-ms", 500);
            rt.block_on(run_part_c(run_id, trials, timeout_ms, outer_window_ms));
            ExitCode::SUCCESS
        }
        "diag-d2" => {
            let trials = parse_flag_u64(&args, "--trials", 100) as usize;
            let window_ms = parse_flag_u64(&args, "--window-ms", 200);
            rt.block_on(run_diag_d2(trials, window_ms));
            ExitCode::SUCCESS
        }
        "diag-d3" => {
            let run_id = parse_flag_str(&args, "--run", "1");
            let trials = parse_flag_u64(&args, "--trials", 300) as usize;
            let window_ms = parse_flag_u64(&args, "--window-ms", 35);
            let extended_count = parse_flag_u64(&args, "--extended-count", 3) as usize;
            let extended_ms = parse_flag_u64(&args, "--extended-ms", 2000);
            rt.block_on(run_part_a(
                run_id,
                trials,
                window_ms,
                extended_count,
                extended_ms,
                true,
            ));
            ExitCode::SUCCESS
        }
        "diag-d4-reverse" => {
            let trials = parse_flag_u64(&args, "--trials", 200) as usize;
            let timeout_ms = parse_flag_u64(&args, "--timeout-ms", 40);
            let outer_window_ms = parse_flag_u64(&args, "--outer-window-ms", 500);
            rt.block_on(run_diag_d4_reverse(trials, timeout_ms, outer_window_ms));
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("Unknown subcommand: {other}");
            ExitCode::from(2)
        }
    }
}
