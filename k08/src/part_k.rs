use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use kameo::actor::{Actor, ActorRef, Spawn, WeakActorRef};
use kameo::error::{ActorStopReason, Infallible, SendError};
use kameo::mailbox::{self, MailboxSender};
use kameo::message::{BoxMessage, Context, Message};
use kameo::supervision::{RestartPolicy, SupervisionStrategy};
use tokio::sync::Notify;

use crate::common::{
    BATCH_LEN, BatchTracker, INTENTIONAL_PANIC_MSG, MUTATED_STATE, TrialRecord, classify_batch,
    print_case_summary,
};

const MAILBOX_CAP: usize = 64;

struct RestForOneSupervisor;

impl Actor for RestForOneSupervisor {
    type Args = ();
    type Error = Infallible;

    fn supervision_strategy() -> SupervisionStrategy {
        SupervisionStrategy::RestForOne
    }

    async fn on_start(_args: Self::Args, _actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        Ok(RestForOneSupervisor)
    }
}

#[derive(Clone)]
struct ChildShared {
    starts: Arc<AtomicU32>,
    start_notify: Arc<Notify>,
    stops: Arc<AtomicU32>,
    stop_notify: Arc<Notify>,
    stop_reasons: Arc<Mutex<Vec<String>>>,
    undelivered_total: Arc<AtomicUsize>,
    undelivered_calls: Arc<AtomicUsize>,
    tracker: Arc<BatchTracker>,
}

impl ChildShared {
    fn new() -> Self {
        Self {
            starts: Arc::new(AtomicU32::new(0)),
            start_notify: Arc::new(Notify::new()),
            stops: Arc::new(AtomicU32::new(0)),
            stop_notify: Arc::new(Notify::new()),
            stop_reasons: Arc::new(Mutex::new(Vec::new())),
            undelivered_total: Arc::new(AtomicUsize::new(0)),
            undelivered_calls: Arc::new(AtomicUsize::new(0)),
            tracker: Arc::new(BatchTracker::new()),
        }
    }
}

struct ChildActor {
    instance_id: u32,
    state: u64,
    shared: ChildShared,
}

impl Actor for ChildActor {
    type Args = ChildShared;
    type Error = Infallible;

    async fn on_start(shared: Self::Args, _actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        let instance_id = shared.starts.fetch_add(1, Ordering::SeqCst) + 1;
        shared.start_notify.notify_waiters();
        Ok(ChildActor {
            instance_id,
            state: 0,
            shared,
        })
    }

    async fn on_undelivered(
        &mut self,
        _reason: ActorStopReason,
        undelivered: Vec<BoxMessage<Self>>,
    ) -> Result<(), Self::Error> {
        self.shared
            .undelivered_calls
            .fetch_add(1, Ordering::SeqCst);
        self.shared
            .undelivered_total
            .fetch_add(undelivered.len(), Ordering::SeqCst);
        Ok(())
    }

    async fn on_stop(
        &mut self,
        _actor_ref: WeakActorRef<Self>,
        reason: ActorStopReason,
    ) -> Result<(), Self::Error> {
        let tag = match &reason {
            ActorStopReason::Normal => "Normal".to_string(),
            ActorStopReason::SupervisorRestart => "SupervisorRestart".to_string(),
            ActorStopReason::Killed => "Killed".to_string(),
            ActorStopReason::Panicked(_) => "Panicked".to_string(),
            ActorStopReason::LinkDied { .. } => "LinkDied".to_string(),
        };
        self.shared.stop_reasons.lock().unwrap().push(tag);
        self.shared.stops.fetch_add(1, Ordering::SeqCst);
        self.shared.stop_notify.notify_waiters();
        Ok(())
    }
}

struct SetState(u64);
impl Message<SetState> for ChildActor {
    type Reply = u32;
    async fn handle(&mut self, msg: SetState, _ctx: &mut Context<Self, Self::Reply>) -> u32 {
        self.state = msg.0;
        self.instance_id
    }
}

struct GetState;
impl Message<GetState> for ChildActor {
    type Reply = (u32, u64);
    async fn handle(&mut self, _msg: GetState, _ctx: &mut Context<Self, Self::Reply>) -> (u32, u64) {
        (self.instance_id, self.state)
    }
}

struct Ping;
impl Message<Ping> for ChildActor {
    type Reply = u32;
    async fn handle(&mut self, _msg: Ping, _ctx: &mut Context<Self, Self::Reply>) -> u32 {
        self.instance_id
    }
}

struct Hold {
    entered: Arc<Notify>,
    release: Arc<Notify>,
}
impl Message<Hold> for ChildActor {
    type Reply = ();
    async fn handle(&mut self, msg: Hold, _ctx: &mut Context<Self, Self::Reply>) {
        msg.entered.notify_one();
        msg.release.notified().await;
    }
}

struct DoNoOp;
impl Message<DoNoOp> for ChildActor {
    type Reply = ();
    async fn handle(&mut self, _msg: DoNoOp, _ctx: &mut Context<Self, Self::Reply>) {}
}

struct DoPanic;
impl Message<DoPanic> for ChildActor {
    type Reply = ();
    async fn handle(&mut self, _msg: DoPanic, _ctx: &mut Context<Self, Self::Reply>) {
        panic!("{INTENTIONAL_PANIC_MSG}");
    }
}

struct WorkAsk(usize);
impl Message<WorkAsk> for ChildActor {
    type Reply = u32;
    async fn handle(&mut self, msg: WorkAsk, _ctx: &mut Context<Self, Self::Reply>) -> u32 {
        self.shared.tracker.record_handled(msg.0, self.instance_id);
        self.instance_id
    }
}

struct WorkTell(usize);
impl Message<WorkTell> for ChildActor {
    type Reply = ();
    async fn handle(&mut self, msg: WorkTell, _ctx: &mut Context<Self, Self::Reply>) {
        self.shared.tracker.record_handled(msg.0, self.instance_id);
    }
}

struct ProbeAsk;
impl Message<ProbeAsk> for ChildActor {
    type Reply = u32;
    async fn handle(&mut self, _msg: ProbeAsk, _ctx: &mut Context<Self, Self::Reply>) -> u32 {
        self.instance_id
    }
}

struct ProbeTell;
impl Message<ProbeTell> for ChildActor {
    type Reply = ();
    async fn handle(&mut self, _msg: ProbeTell, _ctx: &mut Context<Self, Self::Reply>) {
        self.shared.tracker.record_probe_tell(self.instance_id);
    }
}

fn send_err_tag<M, E>(err: &SendError<M, E>) -> String {
    match err {
        SendError::ActorNotRunning(_) => "ActorNotRunning".to_string(),
        SendError::ActorStopped => "ActorStopped".to_string(),
        SendError::ActorRestarting(_) => "ActorRestarting".to_string(),
        SendError::MailboxFull(_) => "MailboxFull".to_string(),
        SendError::HandlerError(_) => "HandlerError".to_string(),
        SendError::Timeout(_) => "Timeout".to_string(),
    }
}

fn queued_count(tx: &MailboxSender<ChildActor>) -> usize {
    tx.max_capacity()
        .unwrap()
        .saturating_sub(tx.capacity().unwrap())
}

async fn wait_until_queued(tx: &MailboxSender<ChildActor>, expected: usize, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if queued_count(tx) == expected {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::task::yield_now().await;
    }
}

async fn wait_for_atomic_at_least(
    counter: &AtomicU32,
    notify: &Notify,
    target: u32,
    timeout: Duration,
) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        let notified = notify.notified();
        if counter.load(Ordering::SeqCst) >= target {
            return true;
        }
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            return false;
        }
        let _ = tokio::time::timeout(rem, notified).await;
    }
}

#[derive(Clone, Copy)]
enum KMode {
    K1,
    K2Before,
    K2After,
    ControlAbsentNoPanic,
    ControlPresentNeverPolicy,
}

async fn run_k_trial(mode: KMode, policy: RestartPolicy) -> TrialRecord {
    let sup = RestForOneSupervisor::spawn(());
    sup.wait_for_startup().await;

    let session_shared = ChildShared::new();
    let worker_shared = ChildShared::new();

    let (session_tx, session_rx) = mailbox::bounded::<ChildActor>(MAILBOX_CAP);
    let session_tx_probe = session_tx.clone();
    let (worker_tx, worker_rx) = mailbox::bounded::<ChildActor>(MAILBOX_CAP);
    let worker_tx_probe = worker_tx.clone();

    let effective_policy = match mode {
        KMode::ControlPresentNeverPolicy => RestartPolicy::Never,
        _ => policy,
    };

    let session_ref = ChildActor::supervise(&sup, session_shared.clone())
        .restart_policy(effective_policy)
        .restart_limit(100, Duration::from_secs(60))
        .spawn_with_mailbox((session_tx, session_rx))
        .await;
    let worker_ref = ChildActor::supervise(&sup, worker_shared.clone())
        .restart_policy(effective_policy)
        .restart_limit(100, Duration::from_secs(60))
        .spawn_with_mailbox((worker_tx, worker_rx))
        .await;

    assert!(
        worker_ref.id() > session_ref.id(),
        "RestForOne requires Worker ActorId > Session ActorId"
    );

    assert!(wait_for_atomic_at_least(
        &session_shared.starts,
        &session_shared.start_notify,
        1,
        Duration::from_secs(2)
    )
    .await);
    assert!(wait_for_atomic_at_least(
        &worker_shared.starts,
        &worker_shared.start_notify,
        1,
        Duration::from_secs(2)
    )
    .await);

    // Warm up both children and set target's state to MUTATED_STATE (42)
    let (target_ref, target_shared, target_tx_probe) = match mode {
        KMode::K1 | KMode::ControlAbsentNoPanic | KMode::ControlPresentNeverPolicy => {
            assert_eq!(worker_ref.ask(Ping).send().await.unwrap(), 1);
            assert_eq!(
                session_ref.ask(SetState(MUTATED_STATE)).send().await.unwrap(),
                1
            );
            (&session_ref, &session_shared, &session_tx_probe)
        }
        KMode::K2Before | KMode::K2After => {
            assert_eq!(session_ref.ask(Ping).send().await.unwrap(), 1);
            assert_eq!(
                worker_ref.ask(SetState(MUTATED_STATE)).send().await.unwrap(),
                1
            );
            (&worker_ref, &worker_shared, &worker_tx_probe)
        }
    };

    assert_eq!(queued_count(target_tx_probe), 0);

    // Hold target actor inside a Hold message
    let hold_entered = Arc::new(Notify::new());
    let hold_release = Arc::new(Notify::new());
    target_ref
        .tell(Hold {
            entered: hold_entered.clone(),
            release: hold_release.clone(),
        })
        .send()
        .await
        .unwrap();
    hold_entered.notified().await;
    assert_eq!(queued_count(target_tx_probe), 0);

    let mut send_errs: [Option<String>; BATCH_LEN] = std::array::from_fn(|_| None);
    let mut pending_asks: Vec<(usize, kameo::request::PendingReply<WorkAsk, u32>)> = Vec::new();
    let mut signal_check_note = String::new();

    match mode {
        KMode::K1 | KMode::ControlPresentNeverPolicy => {
            target_ref.tell(DoPanic).send().await.unwrap();
            for id in 0..BATCH_LEN {
                if id % 2 == 0 {
                    match target_ref.ask(WorkAsk(id)).enqueue().await {
                        Ok(p) => pending_asks.push((id, p)),
                        Err(e) => send_errs[id] = Some(send_err_tag(&e)),
                    }
                } else if let Err(e) = target_ref.tell(WorkTell(id)).send().await {
                    send_errs[id] = Some(send_err_tag(&e));
                }
            }
            assert_eq!(queued_count(target_tx_probe), 1 + BATCH_LEN);
            hold_release.notify_one();
        }
        KMode::ControlAbsentNoPanic => {
            target_ref.tell(DoNoOp).send().await.unwrap();
            for id in 0..BATCH_LEN {
                if id % 2 == 0 {
                    match target_ref.ask(WorkAsk(id)).enqueue().await {
                        Ok(p) => pending_asks.push((id, p)),
                        Err(e) => send_errs[id] = Some(send_err_tag(&e)),
                    }
                } else if let Err(e) = target_ref.tell(WorkTell(id)).send().await {
                    send_errs[id] = Some(send_err_tag(&e));
                }
            }
            assert_eq!(queued_count(target_tx_probe), 1 + BATCH_LEN);
            hold_release.notify_one();
        }
        KMode::K2Before => {
            // Queue 6 messages at Worker BEFORE Session panics
            for id in 0..BATCH_LEN {
                if id % 2 == 0 {
                    match worker_ref.ask(WorkAsk(id)).enqueue().await {
                        Ok(p) => pending_asks.push((id, p)),
                        Err(e) => send_errs[id] = Some(send_err_tag(&e)),
                    }
                } else if let Err(e) = worker_ref.tell(WorkTell(id)).send().await {
                    send_errs[id] = Some(send_err_tag(&e));
                }
            }
            let q_before = queued_count(&worker_tx_probe);
            assert_eq!(q_before, BATCH_LEN);

            // Make Session panic
            session_ref.tell(DoPanic).send().await.unwrap();
            assert!(
                wait_for_atomic_at_least(
                    &session_shared.stops,
                    &session_shared.stop_notify,
                    1,
                    Duration::from_secs(2)
                )
                .await,
                "Session failed to stop on panic"
            );
            // Prove supervisor's Signal::SupervisorRestart has reached Worker's mailbox:
            // occupancy must jump from BATCH_LEN (6) to BATCH_LEN + 1 (7).
            let arrived = wait_until_queued(
                &worker_tx_probe,
                BATCH_LEN + 1,
                Duration::from_secs(2),
            )
            .await;
            assert!(
                arrived,
                "SupervisorRestart signal did not reach Worker mailbox (queued={})",
                queued_count(&worker_tx_probe)
            );
            signal_check_note = format!("q_before={q_before},q_after_sig={}", queued_count(&worker_tx_probe));

            // Now release Worker
            hold_release.notify_one();
        }
        KMode::K2After => {
            // Make Session panic FIRST while Worker is held with empty mailbox
            session_ref.tell(DoPanic).send().await.unwrap();
            assert!(
                wait_for_atomic_at_least(
                    &session_shared.stops,
                    &session_shared.stop_notify,
                    1,
                    Duration::from_secs(2)
                )
                .await,
                "Session failed to stop on panic"
            );
            // Prove supervisor's Signal::SupervisorRestart has reached Worker's mailbox:
            // occupancy must jump from 0 to 1.
            let arrived = wait_until_queued(&worker_tx_probe, 1, Duration::from_secs(2)).await;
            assert!(
                arrived,
                "SupervisorRestart signal did not reach Worker mailbox (queued={})",
                queued_count(&worker_tx_probe)
            );
            let q_sig = queued_count(&worker_tx_probe);

            // Queue 6 messages AFTER restart signal has arrived
            let mut ok_enq = 0usize;
            for id in 0..BATCH_LEN {
                if id % 2 == 0 {
                    match worker_ref.ask(WorkAsk(id)).enqueue().await {
                        Ok(p) => {
                            ok_enq += 1;
                            pending_asks.push((id, p));
                        }
                        Err(e) => send_errs[id] = Some(send_err_tag(&e)),
                    }
                } else {
                    match worker_ref.tell(WorkTell(id)).send().await {
                        Ok(()) => ok_enq += 1,
                        Err(e) => send_errs[id] = Some(send_err_tag(&e)),
                    }
                }
            }
            let q_after = queued_count(&worker_tx_probe);
            assert_eq!(q_after, 1 + ok_enq);
            signal_check_note = format!("q_sig={q_sig},q_after_msgs={q_after}");

            // Now release Worker
            hold_release.notify_one();
        }
    }

    // Wait for target lifecycle transition and settle
    match mode {
        KMode::ControlAbsentNoPanic => {
            // No stop/restart expected; wait for fence Ping to guarantee all 6 processed
            let _ = target_ref
                .ask(Ping)
                .reply_timeout(Duration::from_millis(500))
                .send()
                .await;
        }
        KMode::ControlPresentNeverPolicy => {
            assert!(
                wait_for_atomic_at_least(
                    &target_shared.stops,
                    &target_shared.stop_notify,
                    1,
                    Duration::from_secs(2)
                )
                .await
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        KMode::K1 | KMode::K2Before | KMode::K2After => {
            // Wait for target's old instance to stop
            assert!(
                wait_for_atomic_at_least(
                    &target_shared.stops,
                    &target_shared.stop_notify,
                    1,
                    Duration::from_secs(2)
                )
                .await,
                "Target actor did not stop"
            );
            // Wait up to 300ms for a restarted instance (starts >= 2)
            let restarted = wait_for_atomic_at_least(
                &target_shared.starts,
                &target_shared.start_notify,
                2,
                Duration::from_millis(300),
            )
            .await;
            if restarted {
                // Fence Ping so any messages preserved in the mailbox are handled before we inspect
                let _ = target_ref
                    .ask(Ping)
                    .reply_timeout(Duration::from_millis(500))
                    .send()
                    .await;
            } else {
                // Give supervisor a brief extra moment to settle any pending coordination
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }

    // Collect all pending ask results (bounded timeout so nothing can hang)
    let mut ask_reply_errs: [Option<String>; BATCH_LEN] = std::array::from_fn(|_| None);
    for (id, pending) in pending_asks {
        match tokio::time::timeout(Duration::from_millis(300), pending).await {
            Ok(Ok(_inst_id)) => {}
            Ok(Err(e)) => {
                ask_reply_errs[id] = Some(send_err_tag(&e));
            }
            Err(_) => {
                ask_reply_errs[id] = Some("HarnessReplyTimeout".to_string());
            }
        }
    }

    // Test pre-panic handle reachability (Ask and Tell) and check state
    let pre_handle_ask = match target_ref
        .ask(ProbeAsk)
        .reply_timeout(Duration::from_millis(300))
        .send()
        .await
    {
        Ok(inst) => format!("Ok(inst={inst})"),
        Err(e) => format!("Err({})", send_err_tag(&e)),
    };

    let pre_handle_tell_send = match target_ref.tell(ProbeTell).send().await {
        Ok(()) => "Ok".to_string(),
        Err(e) => format!("Err({})", send_err_tag(&e)),
    };

    let state_after = match target_ref
        .ask(GetState)
        .reply_timeout(Duration::from_millis(300))
        .send()
        .await
    {
        Ok((inst, val)) => format!("Ok(inst={inst},val={val})"),
        Err(e) => {
            // Brief settle for ProbeTell if actor isn't answering asks
            tokio::time::sleep(Duration::from_millis(20)).await;
            format!("Err({})", send_err_tag(&e))
        }
    };

    let pre_handle_tell_handled_by = target_shared
        .tracker
        .probe_tell_handled_by
        .load(Ordering::SeqCst);

    let (
        old_handled_ask,
        old_handled_tell,
        new_handled_ask,
        new_handled_tell,
        sender_err_ask,
        sender_err_tell,
        vanished_ask,
        vanished_tell,
        error_variants,
    ) = classify_batch(&target_shared.tracker, 1, &send_errs, &ask_reply_errs);

    let target_starts = target_shared.starts.load(Ordering::SeqCst);
    let session_starts = session_shared.starts.load(Ordering::SeqCst);
    let worker_starts = worker_shared.starts.load(Ordering::SeqCst);
    let target_stop_reasons = target_shared.stop_reasons.lock().unwrap().join(",");
    let session_stop_reasons = session_shared.stop_reasons.lock().unwrap().join(",");
    let worker_stop_reasons = worker_shared.stop_reasons.lock().unwrap().join(",");
    let target_undeliv = target_shared.undelivered_total.load(Ordering::SeqCst);
    let target_alive = target_ref.is_alive();
    let target_closed = target_tx_probe.is_closed();

    let recovery_note = if target_starts >= 2 {
        "same_ActorRef_reaches_new_instance".to_string()
    } else if matches!(mode, KMode::ControlAbsentNoPanic) {
        "no_restart_needed".to_string()
    } else {
        format!("no_restart(alive={target_alive},closed={target_closed})")
    };

    let extra_note = format!(
        "sess_starts={session_starts},work_starts={worker_starts},sess_stops=[{session_stop_reasons}],work_stops=[{worker_stop_reasons}],target_stops=[{target_stop_reasons}],target_undeliv={target_undeliv},alive={target_alive},closed={target_closed},sig=[{signal_check_note}]"
    );

    // Clean up supervisor and any remaining children
    sup.kill();
    let _ = tokio::time::timeout(Duration::from_secs(2), sup.wait_for_shutdown()).await;

    TrialRecord {
        old_handled_ask,
        old_handled_tell,
        new_handled_ask,
        new_handled_tell,
        sender_err_ask,
        sender_err_tell,
        vanished_ask,
        vanished_tell,
        error_variants,
        pre_handle_ask,
        pre_handle_tell_send,
        pre_handle_tell_handled_by,
        recovery_note,
        state_after,
        starts_count: target_starts,
        extra_note,
    }
}

pub async fn run_k_controls(trials: usize) {
    println!("=== K08 PART K CONTROLS (trials={trials}) ===");
    let mut absent = Vec::with_capacity(trials);
    for _ in 0..trials {
        absent.push(run_k_trial(KMode::ControlAbsentNoPanic, RestartPolicy::Permanent).await);
    }
    print_case_summary("CONTROL_K_ABSENT", &absent);

    let mut present = Vec::with_capacity(trials);
    for _ in 0..trials {
        present.push(run_k_trial(KMode::ControlPresentNeverPolicy, RestartPolicy::Never).await);
    }
    print_case_summary("CONTROL_K_PRESENT_NEVER", &present);
}

pub async fn run_part_k(trials: usize) {
    println!("=== K08 PART K: KAMEO 0.22.2 RestForOne (trials={trials} per case) ===");
    let cases = [
        ("K1_PERMANENT", KMode::K1, RestartPolicy::Permanent),
        ("K1_TRANSIENT", KMode::K1, RestartPolicy::Transient),
        ("K2_BEFORE_PERMANENT", KMode::K2Before, RestartPolicy::Permanent),
        ("K2_BEFORE_TRANSIENT", KMode::K2Before, RestartPolicy::Transient),
        ("K2_AFTER_PERMANENT", KMode::K2After, RestartPolicy::Permanent),
        ("K2_AFTER_TRANSIENT", KMode::K2After, RestartPolicy::Transient),
    ];

    for (label, mode, policy) in cases {
        let mut records = Vec::with_capacity(trials);
        for _ in 0..trials {
            records.push(run_k_trial(mode, policy).await);
        }
        print_case_summary(label, &records);
    }
}
