use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ractor::rpc::CallResult;
use ractor::{Actor, ActorProcessingErr, ActorRef, MessagingErr, RpcReplyPort, SupervisionEvent};
use tokio::sync::{Notify, oneshot};

use crate::common::{
    BATCH_LEN, BatchTracker, INTENTIONAL_PANIC_MSG, MUTATED_STATE, TrialRecord, classify_batch,
    print_case_summary, summarize_us,
};

#[derive(Clone)]
struct RWorkerShared {
    starts: Arc<AtomicU32>,
    start_notify: Arc<Notify>,
    tracker: Arc<BatchTracker>,
    pre_start_delay_ms: Arc<AtomicU64>,
}

impl RWorkerShared {
    fn new(pre_start_delay_ms: u64) -> Self {
        Self {
            starts: Arc::new(AtomicU32::new(0)),
            start_notify: Arc::new(Notify::new()),
            tracker: Arc::new(BatchTracker::new()),
            pre_start_delay_ms: Arc::new(AtomicU64::new(pre_start_delay_ms)),
        }
    }
}

enum RWorkerMsg {
    SetState(u64, RpcReplyPort<u32>),
    GetState(RpcReplyPort<(u32, u64)>),
    Ping(RpcReplyPort<u32>),
    Hold {
        entered: Arc<Notify>,
        release: Arc<Notify>,
    },
    NoOp,
    Panic,
    WorkAsk(usize, RpcReplyPort<u32>),
    WorkTell(usize),
    ProbeAsk(RpcReplyPort<u32>),
    ProbeTell,
}

struct RWorker;

struct RWorkerState {
    instance_id: u32,
    val: u64,
    shared: RWorkerShared,
}

impl Actor for RWorker {
    type Msg = RWorkerMsg;
    type State = RWorkerState;
    type Arguments = RWorkerShared;

    async fn pre_start(
        &self,
        _myself: ActorRef<Self::Msg>,
        shared: Self::Arguments,
    ) -> Result<Self::State, ActorProcessingErr> {
        let instance_id = shared.starts.fetch_add(1, Ordering::SeqCst) + 1;
        let delay_ms = shared.pre_start_delay_ms.load(Ordering::SeqCst);
        if instance_id >= 2 && delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        }
        Ok(RWorkerState {
            instance_id,
            val: 0,
            shared,
        })
    }

    async fn post_start(
        &self,
        _myself: ActorRef<Self::Msg>,
        state: &mut Self::State,
    ) -> Result<(), ActorProcessingErr> {
        state.shared.start_notify.notify_waiters();
        Ok(())
    }

    async fn handle(
        &self,
        _myself: ActorRef<Self::Msg>,
        message: Self::Msg,
        state: &mut Self::State,
    ) -> Result<(), ActorProcessingErr> {
        match message {
            RWorkerMsg::SetState(v, reply) => {
                state.val = v;
                let _ = reply.send(state.instance_id);
            }
            RWorkerMsg::GetState(reply) => {
                let _ = reply.send((state.instance_id, state.val));
            }
            RWorkerMsg::Ping(reply) => {
                let _ = reply.send(state.instance_id);
            }
            RWorkerMsg::Hold { entered, release } => {
                entered.notify_one();
                release.notified().await;
            }
            RWorkerMsg::NoOp => {}
            RWorkerMsg::Panic => {
                panic!("{INTENTIONAL_PANIC_MSG}");
            }
            RWorkerMsg::WorkAsk(id, reply) => {
                state.shared.tracker.record_handled(id, state.instance_id);
                let _ = reply.send(state.instance_id);
            }
            RWorkerMsg::WorkTell(id) => {
                state.shared.tracker.record_handled(id, state.instance_id);
            }
            RWorkerMsg::ProbeAsk(reply) => {
                let _ = reply.send(state.instance_id);
            }
            RWorkerMsg::ProbeTell => {
                state.shared.tracker.record_probe_tell(state.instance_id);
            }
        }
        Ok(())
    }
}

struct RSupArgs {
    worker_name: String,
    worker_shared: RWorkerShared,
    restarted_tx: Arc<Mutex<Option<oneshot::Sender<Result<(), String>>>>>,
    spawn_errors: Arc<Mutex<Vec<String>>>,
}

struct RSupState {
    worker_name: String,
    worker_shared: RWorkerShared,
    restarted_tx: Arc<Mutex<Option<oneshot::Sender<Result<(), String>>>>>,
    spawn_errors: Arc<Mutex<Vec<String>>>,
    current_worker: Option<ActorRef<RWorkerMsg>>,
}

enum RSupMsg {
    GetWorker(RpcReplyPort<Option<ActorRef<RWorkerMsg>>>),
}

struct RSupervisor;

impl Actor for RSupervisor {
    type Msg = RSupMsg;
    type State = RSupState;
    type Arguments = RSupArgs;

    async fn pre_start(
        &self,
        myself: ActorRef<Self::Msg>,
        args: Self::Arguments,
    ) -> Result<Self::State, ActorProcessingErr> {
        let (worker_ref, _jh) = Actor::spawn_linked(
            Some(args.worker_name.clone()),
            RWorker,
            args.worker_shared.clone(),
            myself.get_cell(),
        )
        .await?;
        Ok(RSupState {
            worker_name: args.worker_name,
            worker_shared: args.worker_shared,
            restarted_tx: args.restarted_tx,
            spawn_errors: args.spawn_errors,
            current_worker: Some(worker_ref),
        })
    }

    async fn handle(
        &self,
        _myself: ActorRef<Self::Msg>,
        message: Self::Msg,
        state: &mut Self::State,
    ) -> Result<(), ActorProcessingErr> {
        match message {
            RSupMsg::GetWorker(reply) => {
                let _ = reply.send(state.current_worker.clone());
            }
        }
        Ok(())
    }

    async fn handle_supervisor_evt(
        &self,
        myself: ActorRef<Self::Msg>,
        message: SupervisionEvent,
        state: &mut Self::State,
    ) -> Result<(), ActorProcessingErr> {
        if let SupervisionEvent::ActorFailed(_who, _err) = message {
            let res = Actor::spawn_linked(
                Some(state.worker_name.clone()),
                RWorker,
                state.worker_shared.clone(),
                myself.get_cell(),
            )
            .await;
            let notify_res = match res {
                Ok((new_ref, _jh)) => {
                    state.current_worker = Some(new_ref);
                    Ok(())
                }
                Err(e) => {
                    let s = format!("{e}");
                    state.spawn_errors.lock().unwrap().push(s.clone());
                    Err(s)
                }
            };
            if let Some(tx) = state.restarted_tx.lock().unwrap().take() {
                let _ = tx.send(notify_res);
            }
        }
        Ok(())
    }
}

fn fmt_call_res<T: std::fmt::Debug>(
    r: Result<CallResult<T>, MessagingErr<RWorkerMsg>>,
) -> String {
    match r {
        Ok(CallResult::Success(v)) => format!("Ok({v:?})"),
        Ok(CallResult::Timeout) => "CallResult::Timeout".to_string(),
        Ok(CallResult::SenderError) => "CallResult::SenderError".to_string(),
        Err(MessagingErr::SendErr(_)) => "MessagingErr::SendErr".to_string(),
        Err(MessagingErr::ChannelClosed) => "MessagingErr::ChannelClosed".to_string(),
        Err(MessagingErr::InvalidActorType) => "MessagingErr::InvalidActorType".to_string(),
    }
}

fn fmt_cast_res(r: Result<(), MessagingErr<RWorkerMsg>>) -> String {
    match r {
        Ok(()) => "Ok".to_string(),
        Err(MessagingErr::SendErr(_)) => "MessagingErr::SendErr".to_string(),
        Err(MessagingErr::ChannelClosed) => "MessagingErr::ChannelClosed".to_string(),
        Err(MessagingErr::InvalidActorType) => "MessagingErr::InvalidActorType".to_string(),
    }
}

#[derive(Clone, Copy)]
enum RMode {
    MainSupervised,
    MainSupervisedSpawnedCalls,
    ControlAbsentNoPanic,
    ControlPresentUnsupervised,
}

async fn run_r_trial(mode: RMode, trial_idx: usize, prefix: &str) -> TrialRecord {
    let name = format!("k08_{prefix}_{trial_idx}");
    let worker_shared = RWorkerShared::new(0);
    let restarted_slot: Arc<Mutex<Option<oneshot::Sender<Result<(), String>>>>> =
        Arc::new(Mutex::new(None));
    let spawn_errors = Arc::new(Mutex::new(Vec::new()));

    let (sup_opt, old_worker_ref, unsup_jh_opt) = match mode {
        RMode::ControlPresentUnsupervised => {
            let (wref, jh) = Actor::spawn(Some(name.clone()), RWorker, worker_shared.clone())
                .await
                .expect("spawn unsupervised worker");
            (None, wref, Some(jh))
        }
        _ => {
            let (sup_ref, sup_jh) = Actor::spawn(
                None,
                RSupervisor,
                RSupArgs {
                    worker_name: name.clone(),
                    worker_shared: worker_shared.clone(),
                    restarted_tx: restarted_slot.clone(),
                    spawn_errors: spawn_errors.clone(),
                },
            )
            .await
            .expect("spawn ractor supervisor");
            let wref = match sup_ref
                .call(RSupMsg::GetWorker, Some(Duration::from_secs(2)))
                .await
                .unwrap()
            {
                CallResult::Success(Some(w)) => w,
                other => panic!("unexpected GetWorker: {other:?}"),
            };
            (Some((sup_ref, sup_jh)), wref, None)
        }
    };

    // Mutate state to 42 on instance 1
    match old_worker_ref
        .call(
            |rp| RWorkerMsg::SetState(MUTATED_STATE, rp),
            Some(Duration::from_secs(2)),
        )
        .await
        .unwrap()
    {
        CallResult::Success(inst) => assert_eq!(inst, 1),
        other => panic!("SetState failed: {other:?}"),
    }

    // Hold instance 1
    let hold_entered = Arc::new(Notify::new());
    let hold_release = Arc::new(Notify::new());
    old_worker_ref
        .cast(RWorkerMsg::Hold {
            entered: hold_entered.clone(),
            release: hold_release.clone(),
        })
        .unwrap();
    hold_entered.notified().await;

    // Prepare restart notification if supervised panic
    let restarted_rx = if matches!(mode, RMode::MainSupervised | RMode::MainSupervisedSpawnedCalls)
    {
        let (tx, rx) = oneshot::channel();
        *restarted_slot.lock().unwrap() = Some(tx);
        Some(rx)
    } else {
        None
    };

    // Queue trigger (Panic or NoOp)
    match mode {
        RMode::ControlAbsentNoPanic => old_worker_ref.cast(RWorkerMsg::NoOp).unwrap(),
        _ => old_worker_ref.cast(RWorkerMsg::Panic).unwrap(),
    }

    // Queue 6 waiting messages behind trigger
    let mut send_errs: [Option<String>; BATCH_LEN] = std::array::from_fn(|_| None);
    let mut ask_rxs: Vec<(usize, oneshot::Receiver<u32>)> = Vec::new();
    let mut spawned_call_handles: Vec<(
        usize,
        tokio::task::JoinHandle<Result<CallResult<u32>, MessagingErr<RWorkerMsg>>>,
    )> = Vec::new();

    if matches!(mode, RMode::MainSupervisedSpawnedCalls) {
        // Rule 5 cross-check: exercise ractor::rpc::call directly via spawned tasks,
        // synchronizing on msg_builder + brief settle while Worker is still held.
        for id in 0..BATCH_LEN {
            if id % 2 == 0 {
                let wref = old_worker_ref.clone();
                let (built_tx, built_rx) = oneshot::channel();
                let jh = tokio::spawn(async move {
                    ractor::rpc::call(
                        &wref,
                        move |rp| {
                            let _ = built_tx.send(());
                            RWorkerMsg::WorkAsk(id, rp)
                        },
                        Some(Duration::from_millis(500)),
                    )
                    .await
                });
                let _ = built_rx.await;
                spawned_call_handles.push((id, jh));
            } else if let Err(e) = old_worker_ref.cast(RWorkerMsg::WorkTell(id)) {
                send_errs[id] = Some(fmt_cast_res(Err(e)));
            }
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    } else {
        for id in 0..BATCH_LEN {
            if id % 2 == 0 {
                let (tx, rx) = oneshot::channel();
                let port: RpcReplyPort<u32> = tx.into();
                match old_worker_ref.cast(RWorkerMsg::WorkAsk(id, port)) {
                    Ok(()) => ask_rxs.push((id, rx)),
                    Err(e) => send_errs[id] = Some(fmt_cast_res(Err(e))),
                }
            } else if let Err(e) = old_worker_ref.cast(RWorkerMsg::WorkTell(id)) {
                send_errs[id] = Some(fmt_cast_res(Err(e)));
            }
        }
    }

    // Release hold
    hold_release.notify_one();

    // Wait for restart or settle
    match mode {
        RMode::ControlAbsentNoPanic => {
            let _ = old_worker_ref
                .call(RWorkerMsg::Ping, Some(Duration::from_secs(2)))
                .await;
        }
        RMode::ControlPresentUnsupervised => {
            if let Some(jh) = unsup_jh_opt {
                let _ = tokio::time::timeout(Duration::from_secs(2), jh).await;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        RMode::MainSupervised | RMode::MainSupervisedSpawnedCalls => {
            let rx = restarted_rx.unwrap();
            let res = tokio::time::timeout(Duration::from_secs(2), rx)
                .await
                .expect("restart notify timeout")
                .expect("restart notify dropped");
            assert!(res.is_ok(), "ractor respawn failed: {res:?}");
            // Fence Ping on new registered worker
            let new_ref = ActorRef::<RWorkerMsg>::where_is(&name).expect("new worker registered");
            let ping = new_ref
                .call(RWorkerMsg::Ping, Some(Duration::from_secs(2)))
                .await
                .unwrap();
            assert!(
                matches!(ping, CallResult::Success(2)),
                "expected Ping from inst 2, got {ping:?}"
            );
        }
    }

    // Collect ask outcomes
    let mut ask_reply_errs: [Option<String>; BATCH_LEN] = std::array::from_fn(|_| None);
    for (id, rx) in ask_rxs {
        match tokio::time::timeout(Duration::from_millis(300), rx).await {
            Ok(Ok(_inst)) => {}
            Ok(Err(_)) => ask_reply_errs[id] = Some("OneshotClosed(SenderError)".to_string()),
            Err(_) => ask_reply_errs[id] = Some("HarnessReplyTimeout".to_string()),
        }
    }
    for (id, jh) in spawned_call_handles {
        match tokio::time::timeout(Duration::from_millis(500), jh).await {
            Ok(Ok(Ok(CallResult::Success(_)))) => {}
            Ok(Ok(other)) => ask_reply_errs[id] = Some(fmt_call_res(other)),
            Ok(Err(je)) => ask_reply_errs[id] = Some(format!("JoinErr({je})")),
            Err(_) => ask_reply_errs[id] = Some("HarnessReplyTimeout".to_string()),
        }
    }

    // Test pre-panic handle (old_worker_ref)
    let pre_handle_ask = fmt_call_res(
        old_worker_ref
            .call(RWorkerMsg::ProbeAsk, Some(Duration::from_millis(300)))
            .await,
    );
    let pre_handle_tell_send = fmt_cast_res(old_worker_ref.cast(RWorkerMsg::ProbeTell));

    // Fence / recovery check via registry::where_is(&name)
    let (recovery_note, state_after) = if matches!(mode, RMode::ControlAbsentNoPanic) {
        let st = fmt_call_res(
            old_worker_ref
                .call(RWorkerMsg::GetState, Some(Duration::from_millis(300)))
                .await,
        );
        ("no_restart_needed".to_string(), st)
    } else if let Some(new_ref) = ActorRef::<RWorkerMsg>::where_is(&name) {
        let rec_ask = fmt_call_res(
            new_ref
                .call(RWorkerMsg::ProbeAsk, Some(Duration::from_millis(300)))
                .await,
        );
        // Check if old_ref's ProbeTell reached new_ref BEFORE we send a ProbeTell through new_ref!
        let _ = new_ref
            .call(RWorkerMsg::Ping, Some(Duration::from_millis(300)))
            .await;
        let st = fmt_call_res(
            new_ref
                .call(RWorkerMsg::GetState, Some(Duration::from_millis(300)))
                .await,
        );
        (format!("where_is_ask={rec_ask}"), st)
    } else {
        tokio::time::sleep(Duration::from_millis(20)).await;
        ("where_is=None".to_string(), "unreachable(where_is=None)".to_string())
    };

    let pre_handle_tell_handled_by = worker_shared
        .tracker
        .probe_tell_handled_by
        .load(Ordering::SeqCst);

    // Also test recovery cast via where_is (after recording pre_handle_tell_handled_by)
    let recovery_note = if let Some(new_ref) = ActorRef::<RWorkerMsg>::where_is(&name) {
        if !matches!(mode, RMode::ControlAbsentNoPanic) {
            let cast_r = fmt_cast_res(new_ref.cast(RWorkerMsg::ProbeTell));
            let _ = new_ref
                .call(RWorkerMsg::Ping, Some(Duration::from_millis(300)))
                .await;
            let rec_tell_inst = worker_shared
                .tracker
                .probe_tell_handled_by
                .load(Ordering::SeqCst);
            format!("{recovery_note},where_is_cast={cast_r}(inst={rec_tell_inst})")
        } else {
            recovery_note
        }
    } else {
        recovery_note
    };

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
    ) = classify_batch(&worker_shared.tracker, 1, &send_errs, &ask_reply_errs);

    let starts_count = worker_shared.starts.load(Ordering::SeqCst);
    let errs = spawn_errors.lock().unwrap().join(";");
    let extra_note = if errs.is_empty() {
        format!(
            "old_id={:?},new_id={:?}",
            old_worker_ref.get_id(),
            ActorRef::<RWorkerMsg>::where_is(&name).map(|r| r.get_id())
        )
    } else {
        format!("spawn_errors=[{errs}]")
    };

    // Clean up supervisor and child, ensuring name is unregistered
    if let Some((sup_ref, sup_jh)) = sup_opt {
        sup_ref.stop(None);
        let _ = tokio::time::timeout(Duration::from_secs(2), sup_jh).await;
    }
    if let Some(rem) = ActorRef::<RWorkerMsg>::where_is(&name) {
        rem.stop(None);
        for _ in 0..200 {
            if ActorRef::<RWorkerMsg>::where_is(&name).is_none() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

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
        starts_count,
        extra_note,
    }
}

pub async fn run_r_controls_mt(trials: usize) {
    println!("=== K08 PART R CONTROLS (multi-thread, trials={trials}) ===");
    let mut absent = Vec::with_capacity(trials);
    for i in 0..trials {
        absent.push(run_r_trial(RMode::ControlAbsentNoPanic, i, "ctrl_absent").await);
    }
    print_case_summary("CONTROL_R_ABSENT", &absent);

    let mut present = Vec::with_capacity(trials);
    for i in 0..trials {
        present.push(run_r_trial(RMode::ControlPresentUnsupervised, i, "ctrl_present").await);
    }
    print_case_summary("CONTROL_R_PRESENT_UNSUPERVISED", &present);
}

pub async fn run_part_r_messages_mt(trials: usize, check_trials: usize) {
    println!("=== K08 PART R: RACTOR 0.16.6 WAITING MESSAGES (multi-thread, trials={trials}) ===");
    let mut main_rec = Vec::with_capacity(trials);
    for i in 0..trials {
        main_rec.push(run_r_trial(RMode::MainSupervised, i, "main").await);
    }
    print_case_summary("R_MAIN", &main_rec);

    let mut rpc_check = Vec::with_capacity(check_trials);
    for i in 0..check_trials {
        rpc_check.push(run_r_trial(RMode::MainSupervisedSpawnedCalls, i, "rpccall").await);
    }
    print_case_summary("R_CHECK_RPC_CALL", &rpc_check);
}

pub async fn run_part_r_latency_ct(crashes: usize, poll_crashes: usize, delay_crashes: usize) {
    println!(
        "=== K08 PART R: RACTOR 0.16.6 RESTART LATENCY (current-thread, crashes={crashes}) ==="
    );

    // 1. Control baseline: no-panic call(Ping) round-trip
    {
        let name = "k08_r_lat_baseline".to_string();
        let worker_shared = RWorkerShared::new(0);
        let (wref, jh) = Actor::spawn(Some(name.clone()), RWorker, worker_shared)
            .await
            .unwrap();
        let mut samples = Vec::with_capacity(50);
        for _ in 0..50 {
            let t0 = Instant::now();
            let r = wref
                .call(RWorkerMsg::Ping, Some(Duration::from_secs(2)))
                .await
                .unwrap();
            assert!(matches!(r, CallResult::Success(1)));
            samples.push(t0.elapsed().as_micros());
        }
        println!(
            "CONTROL_R_LAT_NOPANIC_PING [{}]",
            summarize_us(&mut samples)
        );
        wref.stop(None);
        let _ = jh.await;
    }

    // 2. Primary restart latency measurement (crashes >= 100; 200 planned)
    {
        let name = "k08_r_lat_primary".to_string();
        let worker_shared = RWorkerShared::new(0);
        let restarted_slot: Arc<Mutex<Option<oneshot::Sender<Result<(), String>>>>> =
            Arc::new(Mutex::new(None));
        let spawn_errors = Arc::new(Mutex::new(Vec::new()));

        let (sup_ref, sup_jh) = Actor::spawn(
            None,
            RSupervisor,
            RSupArgs {
                worker_name: name.clone(),
                worker_shared: worker_shared.clone(),
                restarted_tx: restarted_slot.clone(),
                spawn_errors: spawn_errors.clone(),
            },
        )
        .await
        .unwrap();

        let mut samples_all = Vec::with_capacity(crashes);
        let mut first_crash_us = 0u128;

        for k in 1..=(crashes as u32) {
            let cur_ref = ActorRef::<RWorkerMsg>::where_is(&name).expect("current worker registered");
            let ping = cur_ref
                .call(RWorkerMsg::Ping, Some(Duration::from_secs(2)))
                .await
                .unwrap();
            assert!(
                matches!(ping, CallResult::Success(id) if id == k),
                "expected inst {k}, got {ping:?}"
            );

            let (tx, rx) = oneshot::channel();
            *restarted_slot.lock().unwrap() = Some(tx);

            let t0 = Instant::now();
            cur_ref.cast(RWorkerMsg::Panic).expect("cast Panic");
            let r_notify = rx.await.expect("restart notify dropped");
            assert!(r_notify.is_ok(), "respawn failed: {r_notify:?}");
            let new_ref =
                ActorRef::<RWorkerMsg>::where_is(&name).expect("replacement worker registered");
            let reply = new_ref
                .call(RWorkerMsg::Ping, Some(Duration::from_secs(2)))
                .await
                .expect("call Ping on replacement");
            let elapsed_us = t0.elapsed().as_micros();
            assert!(
                matches!(reply, CallResult::Success(id) if id == k + 1),
                "expected inst {}, got {reply:?}",
                k + 1
            );

            if k == 1 {
                first_crash_us = elapsed_us;
            }
            samples_all.push(elapsed_us);
        }

        let mut samples_after_first = samples_all[1..].to_vec();
        let spawn_err_cnt = spawn_errors.lock().unwrap().len();
        println!(
            "R_LATENCY_PRIMARY crashes={crashes} spawn_errors={spawn_err_cnt} crash1={first_crash_us}us all=[{}] crashes_2_to_n=[{}]",
            summarize_us(&mut samples_all),
            summarize_us(&mut samples_after_first)
        );

        sup_ref.stop(None);
        let _ = sup_jh.await;
        if let Some(rem) = ActorRef::<RWorkerMsg>::where_is(&name) {
            rem.stop(None);
            for _ in 0..200 {
                if ActorRef::<RWorkerMsg>::where_is(&name).is_none() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }
    }

    // 3. Rule 5 cross-check: external yield_now() polling where_is(&name) without supervisor notify
    {
        let name = "k08_r_lat_poll".to_string();
        let worker_shared = RWorkerShared::new(0);
        let restarted_slot = Arc::new(Mutex::new(None));
        let spawn_errors = Arc::new(Mutex::new(Vec::new()));

        let (sup_ref, sup_jh) = Actor::spawn(
            None,
            RSupervisor,
            RSupArgs {
                worker_name: name.clone(),
                worker_shared,
                restarted_tx: restarted_slot,
                spawn_errors,
            },
        )
        .await
        .unwrap();

        let mut samples = Vec::with_capacity(poll_crashes);
        for k in 1..=(poll_crashes as u32) {
            let cur_ref = ActorRef::<RWorkerMsg>::where_is(&name).expect("current worker registered");
            let old_id = cur_ref.get_id();
            let ping = cur_ref
                .call(RWorkerMsg::Ping, Some(Duration::from_secs(2)))
                .await
                .unwrap();
            assert!(matches!(ping, CallResult::Success(id) if id == k));

            let t0 = Instant::now();
            cur_ref.cast(RWorkerMsg::Panic).expect("cast Panic");
            let new_ref = loop {
                if let Some(cand) = ActorRef::<RWorkerMsg>::where_is(&name)
                    && cand.get_id() != old_id
                {
                    break cand;
                }
                tokio::task::yield_now().await;
            };
            let reply = new_ref
                .call(RWorkerMsg::Ping, Some(Duration::from_secs(2)))
                .await
                .expect("call Ping on replacement");
            let elapsed_us = t0.elapsed().as_micros();
            assert!(matches!(reply, CallResult::Success(id) if id == k + 1));
            samples.push(elapsed_us);
        }
        println!(
            "R_LATENCY_CHECK_EXTERNAL_POLL crashes={poll_crashes} [{}]",
            summarize_us(&mut samples)
        );

        sup_ref.stop(None);
        let _ = sup_jh.await;
        if let Some(rem) = ActorRef::<RWorkerMsg>::where_is(&name) {
            rem.stop(None);
            for _ in 0..200 {
                if ActorRef::<RWorkerMsg>::where_is(&name).is_none() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }
    }

    // 4. Control: injected 5ms pre_start delay on restart
    {
        let name = "k08_r_lat_delay5ms".to_string();
        let worker_shared = RWorkerShared::new(5);
        let restarted_slot: Arc<Mutex<Option<oneshot::Sender<Result<(), String>>>>> =
            Arc::new(Mutex::new(None));
        let spawn_errors = Arc::new(Mutex::new(Vec::new()));

        let (sup_ref, sup_jh) = Actor::spawn(
            None,
            RSupervisor,
            RSupArgs {
                worker_name: name.clone(),
                worker_shared,
                restarted_tx: restarted_slot.clone(),
                spawn_errors,
            },
        )
        .await
        .unwrap();

        let mut samples = Vec::with_capacity(delay_crashes);
        for k in 1..=(delay_crashes as u32) {
            let cur_ref = ActorRef::<RWorkerMsg>::where_is(&name).expect("current worker registered");
            let ping = cur_ref
                .call(RWorkerMsg::Ping, Some(Duration::from_secs(2)))
                .await
                .unwrap();
            assert!(matches!(ping, CallResult::Success(id) if id == k));

            let (tx, rx) = oneshot::channel();
            *restarted_slot.lock().unwrap() = Some(tx);

            let t0 = Instant::now();
            cur_ref.cast(RWorkerMsg::Panic).expect("cast Panic");
            let _ = rx.await.unwrap();
            let new_ref = ActorRef::<RWorkerMsg>::where_is(&name).expect("replacement");
            let reply = new_ref
                .call(RWorkerMsg::Ping, Some(Duration::from_secs(2)))
                .await
                .unwrap();
            let elapsed_us = t0.elapsed().as_micros();
            assert!(matches!(reply, CallResult::Success(id) if id == k + 1));
            samples.push(elapsed_us);
        }
        println!(
            "CONTROL_R_LAT_INJECTED_5MS crashes={delay_crashes} [{}]",
            summarize_us(&mut samples)
        );

        sup_ref.stop(None);
        let _ = sup_jh.await;
        if let Some(rem) = ActorRef::<RWorkerMsg>::where_is(&name) {
            rem.stop(None);
            for _ in 0..200 {
                if ActorRef::<RWorkerMsg>::where_is(&name).is_none() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }
    }
}
