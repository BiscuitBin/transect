use std::any::Any;
use std::collections::HashMap;
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::Poll;
use std::time::{Duration, Instant};

use kameo::actor::{Actor as KameoActor, ActorRef as KameoActorRef, Spawn as KameoSpawn};
use kameo::error::Infallible;
use kameo::message::{Context as KameoContext, Message as KameoMessage};
use kameo::supervision::{RestartPolicy, SupervisionStrategy};
use ractor::{
    Actor as RactorActor, ActorProcessingErr, ActorRef as RactorRef, RpcReplyPort,
    SupervisionEvent,
};
use tokio::sync::{Notify, mpsc, oneshot, watch};

const INTENTIONAL_PANIC_MSG: &str = "k08 intentional panic";
const WAITING_IDS: [(usize, bool); 6] = [
    (1, true),  // Ask
    (2, false), // Tell
    (3, true),  // Ask
    (4, false), // Tell
    (5, true),  // Ask
    (6, false), // Tell
];
const POST_TELL_ID: usize = 99;
const TOKIO_MAX_PANICS: usize = 3;

#[derive(Clone, Debug)]
struct TrialOutcome {
    restarted: bool,
    old_handled: usize,
    new_handled: usize,
    sender_error: usize,
    vanished: usize,
    ask_old: usize,
    ask_new: usize,
    ask_err: usize,
    ask_vanished: usize,
    tell_old: usize,
    tell_new: usize,
    tell_err: usize,
    tell_vanished: usize,
    anomalies: Vec<String>,
    state_before: u64,
    state_after: Option<u64>,
    old_handle_ask: String,
    old_handle_tell_send: String,
    old_handle_tell_reached_gen: Option<usize>,
    new_handle_probe: String,
    signal_note: String,
    sample_ask_err: Option<String>,
}

#[derive(Debug)]
enum MsgSendOutcome {
    AskOk(usize), // returned gen_id
    AskErr(String),
    AskHung,
    TellOk,
    TellErr(String),
}

fn first_ask_err(outcomes: &HashMap<usize, MsgSendOutcome>) -> Option<String> {
    for &(id, is_ask) in &WAITING_IDS {
        if is_ask {
            if let Some(MsgSendOutcome::AskErr(e)) = outcomes.get(&id) {
                return Some(e.clone());
            }
        }
    }
    None
}


fn classify_waiting(
    handled: &[(usize, usize)],
    send_outcomes: &HashMap<usize, MsgSendOutcome>,
    old_gen: usize,
) -> (
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    Vec<String>,
) {
    let mut old_h = 0usize;
    let mut new_h = 0usize;
    let mut err_c = 0usize;
    let mut van_c = 0usize;

    let mut ask_old = 0usize;
    let mut ask_new = 0usize;
    let mut ask_err = 0usize;
    let mut ask_van = 0usize;

    let mut tell_old = 0usize;
    let mut tell_new = 0usize;
    let mut tell_err = 0usize;
    let mut tell_van = 0usize;

    let mut anomalies = Vec::new();

    for &(id, is_ask) in &WAITING_IDS {
        let gens: Vec<usize> = handled
            .iter()
            .filter(|&&(mid, _)| mid == id)
            .map(|&(_, g)| g)
            .collect();
        let outcome = send_outcomes.get(&id);

        if gens.len() > 1 {
            anomalies.push(format!("msg {id} handled multiple times: {gens:?}"));
        }

        if let Some(&g) = gens.first() {
            if g == old_gen {
                old_h += 1;
                if is_ask {
                    ask_old += 1;
                } else {
                    tell_old += 1;
                }
            } else {
                new_h += 1;
                if is_ask {
                    ask_new += 1;
                } else {
                    tell_new += 1;
                }
            }
            if let Some(MsgSendOutcome::AskErr(e)) = outcome {
                anomalies.push(format!("msg {id} handled by gen {g} yet AskErr({e})"));
            }
            if let Some(MsgSendOutcome::TellErr(e)) = outcome {
                anomalies.push(format!("msg {id} handled by gen {g} yet TellErr({e})"));
            }
        } else {
            match outcome {
                Some(MsgSendOutcome::AskErr(_)) => {
                    err_c += 1;
                    ask_err += 1;
                }
                Some(MsgSendOutcome::TellErr(_)) => {
                    err_c += 1;
                    tell_err += 1;
                }
                Some(MsgSendOutcome::TellOk) => {
                    van_c += 1;
                    tell_van += 1;
                }
                Some(MsgSendOutcome::AskHung) => {
                    van_c += 1;
                    ask_van += 1;
                    anomalies.push(format!("msg {id} AskHung without error"));
                }
                Some(MsgSendOutcome::AskOk(g)) => {
                    anomalies.push(format!("msg {id} AskOk({g}) without handled_log entry"));
                }
                None => {
                    anomalies.push(format!("msg {id} missing send outcome"));
                }
            }
        }
    }

    assert_eq!(
        old_h + new_h + err_c + van_c,
        WAITING_IDS.len(),
        "accounting mismatch: old={old_h} new={new_h} err={err_c} van={van_c} anomalies={anomalies:?}"
    );

    (
        old_h, new_h, err_c, van_c, ask_old, ask_new, ask_err, ask_van, tell_old, tell_new,
        tell_err, tell_van, anomalies,
    )
}

fn summarize_trials(label: &str, trials: &[TrialOutcome]) {
    let n = trials.len();
    let restarted_n = trials.iter().filter(|t| t.restarted).count();
    let sum_old: usize = trials.iter().map(|t| t.old_handled).sum();
    let sum_new: usize = trials.iter().map(|t| t.new_handled).sum();
    let sum_err: usize = trials.iter().map(|t| t.sender_error).sum();
    let sum_van: usize = trials.iter().map(|t| t.vanished).sum();

    let sum_ask_old: usize = trials.iter().map(|t| t.ask_old).sum();
    let sum_ask_new: usize = trials.iter().map(|t| t.ask_new).sum();
    let sum_ask_err: usize = trials.iter().map(|t| t.ask_err).sum();
    let sum_ask_van: usize = trials.iter().map(|t| t.ask_vanished).sum();

    let sum_tell_old: usize = trials.iter().map(|t| t.tell_old).sum();
    let sum_tell_new: usize = trials.iter().map(|t| t.tell_new).sum();
    let sum_tell_err: usize = trials.iter().map(|t| t.tell_err).sum();
    let sum_tell_van: usize = trials.iter().map(|t| t.tell_vanished).sum();

    let mut pattern_counts: HashMap<(usize, usize, usize, usize), usize> = HashMap::new();
    for t in trials {
        *pattern_counts
            .entry((t.old_handled, t.new_handled, t.sender_error, t.vanished))
            .or_insert(0) += 1;
    }
    let mut patterns: Vec<_> = pattern_counts.into_iter().collect();
    patterns.sort_by_key(|&(k, _)| k);

    let reset_count = trials.iter().filter(|t| t.state_after == Some(0)).count();
    let kept_count = trials.iter().filter(|t| t.state_after == Some(42)).count();
    let no_state_count = trials.iter().filter(|t| t.state_after.is_none()).count();

    let old_ask_reached = trials
        .iter()
        .filter(|t| t.old_handle_ask.starts_with("Ok(gen=2") || t.old_handle_ask.starts_with("Ok(gen=4"))
        .count();
    let old_tell_reached = trials
        .iter()
        .filter(|t| t.old_handle_tell_reached_gen.is_some_and(|g| g >= 2))
        .count();

    let anomaly_trials = trials.iter().filter(|t| !t.anomalies.is_empty()).count();
    let sample = &trials[0];

    println!(
        "SUMMARY {label}: trials={n} restarted={restarted_n}/{n} total_msgs={} [old={sum_old} new={sum_new} err={sum_err} vanished={sum_van}] asks=[old={sum_ask_old} new={sum_ask_new} err={sum_ask_err} van={sum_ask_van}] tells=[old={sum_tell_old} new={sum_tell_new} err={sum_tell_err} van={sum_tell_van}] patterns={patterns:?} state=[reset0={reset_count} kept42={kept_count} none={no_state_count}] old_handle=[ask_reached_new={old_ask_reached}/{n} tell_reached_new={old_tell_reached}/{n}] anomalies={anomaly_trials}",
        n * WAITING_IDS.len()
    );
    println!(
        "  SAMPLE {label} trial=1: state_before={} state_after={:?} old_handle_ask=\"{}\" old_handle_tell_send=\"{}\" old_handle_tell_reached={:?} new_handle_probe=\"{}\" signal=\"{}\" sample_ask_err={:?}",
        sample.state_before,
        sample.state_after,
        sample.old_handle_ask,
        sample.old_handle_tell_send,
        sample.old_handle_tell_reached_gen,
        sample.new_handle_probe,
        sample.signal_note,
        sample.sample_ask_err
    );
    for (idx, t) in trials.iter().enumerate() {
        if !t.anomalies.is_empty() {
            println!("  ANOMALY {label} trial={}: {:?}", idx + 1, t.anomalies);
        }
    }
}

fn mt2_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("build multi_thread(2) runtime")
}

fn ct_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build current_thread runtime")
}

// ============================================================================
// PART K: kameo =0.22.2 (RestForOne on Session, Worker)
// ============================================================================

struct KShared {
    sess_gen: AtomicUsize,
    work_gen: AtomicUsize,
    sess_tx: watch::Sender<Option<(usize, KameoActorRef<KSession>)>>,
    work_tx: watch::Sender<Option<(usize, KameoActorRef<KWorker>)>>,
    sess_handled: Mutex<Vec<(usize, usize)>>,
    work_handled: Mutex<Vec<(usize, usize)>>,
}

impl KShared {
    fn new() -> (
        Arc<Self>,
        watch::Receiver<Option<(usize, KameoActorRef<KSession>)>>,
        watch::Receiver<Option<(usize, KameoActorRef<KWorker>)>>,
    ) {
        let (sess_tx, sess_rx) = watch::channel(None);
        let (work_tx, work_rx) = watch::channel(None);
        let shared = Arc::new(Self {
            sess_gen: AtomicUsize::new(0),
            work_gen: AtomicUsize::new(0),
            sess_tx,
            work_tx,
            sess_handled: Mutex::new(Vec::new()),
            work_handled: Mutex::new(Vec::new()),
        });
        (shared, sess_rx, work_rx)
    }
}

struct KSupervisorArgs {
    policy: RestartPolicy,
    shared: Arc<KShared>,
}

struct KSupervisor;

impl KameoActor for KSupervisor {
    type Args = KSupervisorArgs;
    type Error = Infallible;

    fn supervision_strategy() -> SupervisionStrategy {
        SupervisionStrategy::RestForOne
    }

    async fn on_start(
        args: Self::Args,
        actor_ref: KameoActorRef<Self>,
    ) -> Result<Self, Self::Error> {
        let s = KSession::supervise(
            &actor_ref,
            KChildArgs {
                shared: args.shared.clone(),
            },
        )
        .restart_policy(args.policy)
        .restart_limit(100_000, Duration::from_secs(3600))
        .spawn()
        .await;
        s.wait_for_startup().await;

        let w = KWorker::supervise(
            &actor_ref,
            KChildArgs {
                shared: args.shared.clone(),
            },
        )
        .restart_policy(args.policy)
        .restart_limit(100_000, Duration::from_secs(3600))
        .spawn()
        .await;
        w.wait_for_startup().await;

        Ok(KSupervisor)
    }
}

#[derive(Clone)]
struct KChildArgs {
    shared: Arc<KShared>,
}

struct KSession {
    gen_id: usize,
    state_val: u64,
    shared: Arc<KShared>,
}

struct KWorker {
    gen_id: usize,
    state_val: u64,
    shared: Arc<KShared>,
}

impl KameoActor for KSession {
    type Args = KChildArgs;
    type Error = Infallible;

    async fn on_start(
        args: Self::Args,
        actor_ref: KameoActorRef<Self>,
    ) -> Result<Self, Self::Error> {
        let gen_id = args.shared.sess_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = args.shared.sess_tx.send(Some((gen_id, actor_ref)));
        Ok(KSession {
            gen_id,
            state_val: 0,
            shared: args.shared,
        })
    }
}

impl KameoActor for KWorker {
    type Args = KChildArgs;
    type Error = Infallible;

    async fn on_start(
        args: Self::Args,
        actor_ref: KameoActorRef<Self>,
    ) -> Result<Self, Self::Error> {
        let gen_id = args.shared.work_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = args.shared.work_tx.send(Some((gen_id, actor_ref)));
        Ok(KWorker {
            gen_id,
            state_val: 0,
            shared: args.shared,
        })
    }
}

struct KPing;
struct KSetState(u64);
struct KGetState;
struct KNoOp;
struct KHold {
    entered_tx: oneshot::Sender<()>,
    release_rx: oneshot::Receiver<()>,
}
struct KPanic {
    flag: Arc<AtomicBool>,
}
struct KWorkAsk(usize);
struct KWorkTell(usize);

macro_rules! impl_kameo_msgs {
    ($actor:ty, $log_field:ident) => {
        impl KameoMessage<KPing> for $actor {
            type Reply = usize;
            async fn handle(
                &mut self,
                _msg: KPing,
                _ctx: &mut KameoContext<Self, Self::Reply>,
            ) -> Self::Reply {
                self.gen_id
            }
        }
        impl KameoMessage<KSetState> for $actor {
            type Reply = u64;
            async fn handle(
                &mut self,
                msg: KSetState,
                _ctx: &mut KameoContext<Self, Self::Reply>,
            ) -> Self::Reply {
                self.state_val = msg.0;
                self.state_val
            }
        }
        impl KameoMessage<KGetState> for $actor {
            type Reply = u64;
            async fn handle(
                &mut self,
                _msg: KGetState,
                _ctx: &mut KameoContext<Self, Self::Reply>,
            ) -> Self::Reply {
                self.state_val
            }
        }
        impl KameoMessage<KNoOp> for $actor {
            type Reply = ();
            async fn handle(
                &mut self,
                _msg: KNoOp,
                _ctx: &mut KameoContext<Self, Self::Reply>,
            ) -> Self::Reply {
            }
        }
        impl KameoMessage<KHold> for $actor {
            type Reply = ();
            async fn handle(
                &mut self,
                msg: KHold,
                _ctx: &mut KameoContext<Self, Self::Reply>,
            ) -> Self::Reply {
                let _ = msg.entered_tx.send(());
                let _ = msg.release_rx.await;
            }
        }
        impl KameoMessage<KPanic> for $actor {
            type Reply = ();
            async fn handle(
                &mut self,
                msg: KPanic,
                _ctx: &mut KameoContext<Self, Self::Reply>,
            ) -> Self::Reply {
                msg.flag.store(true, Ordering::SeqCst);
                panic!("{}", INTENTIONAL_PANIC_MSG);
            }
        }
        impl KameoMessage<KWorkAsk> for $actor {
            type Reply = usize;
            async fn handle(
                &mut self,
                msg: KWorkAsk,
                _ctx: &mut KameoContext<Self, Self::Reply>,
            ) -> Self::Reply {
                self.shared
                    .$log_field
                    .lock()
                    .unwrap()
                    .push((msg.0, self.gen_id));
                self.gen_id
            }
        }
        impl KameoMessage<KWorkTell> for $actor {
            type Reply = ();
            async fn handle(
                &mut self,
                msg: KWorkTell,
                _ctx: &mut KameoContext<Self, Self::Reply>,
            ) -> Self::Reply {
                self.shared
                    .$log_field
                    .lock()
                    .unwrap()
                    .push((msg.0, self.gen_id));
            }
        }
    };
}

impl_kameo_msgs!(KSession, sess_handled);
impl_kameo_msgs!(KWorker, work_handled);

fn kameo_queued<A: KameoActor>(r: &KameoActorRef<A>) -> usize {
    let tx = r.mailbox_sender();
    tx.max_capacity().unwrap() - tx.capacity().unwrap()
}

async fn kameo_wait_queued<A: KameoActor>(
    r: &KameoActorRef<A>,
    expected: usize,
    timeout: Duration,
) -> Result<(), usize> {
    let deadline = Instant::now() + timeout;
    loop {
        let q = kameo_queued(r);
        if q == expected {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(q);
        }
        tokio::task::yield_now().await;
    }
}

async fn kameo_wait_gen<A>(
    rx: &mut watch::Receiver<Option<(usize, KameoActorRef<A>)>>,
    target_gen: usize,
    timeout: Duration,
) -> Option<KameoActorRef<A>>
where
    A: KameoActor,
{
    let fut = async {
        loop {
            if let Some((g, r)) = rx.borrow().as_ref() {
                if *g >= target_gen {
                    return r.clone();
                }
            }
            if rx.changed().await.is_err() {
                return std::future::pending().await;
            }
        }
    };
    tokio::time::timeout(timeout, fut).await.ok()
}

async fn kameo_enqueue_waiting<A>(
    target: &KameoActorRef<A>,
    starting_queued: usize,
) -> (
    Vec<(usize, tokio::task::JoinHandle<MsgSendOutcome>)>,
    HashMap<usize, MsgSendOutcome>,
    usize,
)
where
    A: KameoActor
        + KameoMessage<KWorkAsk, Reply = usize>
        + KameoMessage<KWorkTell, Reply = ()>,
{
    let mut ask_handles = Vec::new();
    let mut tell_outcomes = HashMap::new();
    let mut cur_q = starting_queued;

    for &(id, is_ask) in &WAITING_IDS {
        if is_ask {
            let r = target.clone();
            let jh = tokio::spawn(async move {
                match r.ask(KWorkAsk(id)).send().await {
                    Ok(g) => MsgSendOutcome::AskOk(g),
                    Err(e) => MsgSendOutcome::AskErr(format!("{e:?}")),
                }
            });
            // Wait until either the message enters the bounded mailbox OR the task returns an immediate error
            let deadline = Instant::now() + Duration::from_secs(1);
            loop {
                if kameo_queued(target) == cur_q + 1 {
                    cur_q += 1;
                    break;
                }
                if jh.is_finished() {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "timed out waiting for Ask({id}) to enqueue (q={}, expected={})",
                    kameo_queued(target),
                    cur_q + 1
                );
                tokio::task::yield_now().await;
            }
            ask_handles.push((id, jh));
        } else {
            match target.tell(KWorkTell(id)).send().await {
                Ok(()) => {
                    cur_q += 1;
                    assert_eq!(kameo_queued(target), cur_q);
                    tell_outcomes.insert(id, MsgSendOutcome::TellOk);
                }
                Err(e) => {
                    tell_outcomes.insert(id, MsgSendOutcome::TellErr(format!("{e:?}")));
                }
            }
        }
    }

    (ask_handles, tell_outcomes, cur_q)
}

async fn collect_ask_handles(
    ask_handles: Vec<(usize, tokio::task::JoinHandle<MsgSendOutcome>)>,
    outcomes: &mut HashMap<usize, MsgSendOutcome>,
) {
    for (id, jh) in ask_handles {
        match tokio::time::timeout(Duration::from_millis(300), jh).await {
            Ok(Ok(o)) => {
                outcomes.insert(id, o);
            }
            Ok(Err(join_err)) => {
                outcomes.insert(id, MsgSendOutcome::AskErr(format!("JoinErr({join_err})")));
            }
            Err(_) => {
                outcomes.insert(id, MsgSendOutcome::AskHung);
            }
        }
    }
}

fn run_k1_trial(policy: RestartPolicy, do_panic: bool) -> TrialOutcome {
    let rt = mt2_runtime();
    let res = rt.block_on(async move {
        let (shared, mut sess_rx, _work_rx) = KShared::new();
        let sup = KSupervisor::spawn(KSupervisorArgs {
            policy,
            shared: shared.clone(),
        });
        sup.wait_for_startup().await;
        let old_sess = shared.sess_tx.borrow().as_ref().unwrap().1.clone();
        let state_before = old_sess.ask(KSetState(42)).send().await.unwrap();
        assert_eq!(old_sess.ask(KGetState).send().await.unwrap(), 42);

        // Hold Session
        let (entered_tx, entered_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        old_sess
            .tell(KHold {
                entered_tx,
                release_rx,
            })
            .send()
            .await
            .unwrap();
        entered_rx.await.unwrap();
        assert_eq!(kameo_queued(&old_sess), 0);

        // Queue Panic (or NoOp for control)
        let panic_flag = Arc::new(AtomicBool::new(false));
        if do_panic {
            old_sess
                .tell(KPanic {
                    flag: panic_flag.clone(),
                })
                .send()
                .await
                .unwrap();
        } else {
            old_sess.tell(KNoOp).send().await.unwrap();
        }
        kameo_wait_queued(&old_sess, 1, Duration::from_secs(1))
            .await
            .unwrap();

        // Queue 6 waiting messages
        let (ask_handles, mut outcomes, q_after) = kameo_enqueue_waiting(&old_sess, 1).await;
        assert_eq!(q_after, 7);

        // Release Session
        let _ = release_tx.send(());

        let (restarted, new_sess_opt) = if do_panic {
            let ns = kameo_wait_gen(&mut sess_rx, 2, Duration::from_secs(2)).await;
            (ns.is_some(), ns)
        } else {
            (false, None)
        };

        // Fence Ping on active actor so all surviving queued messages ahead of it drain
        let new_handle_probe = if let Some(ref ns) = new_sess_opt {
            match tokio::time::timeout(Duration::from_millis(500), ns.ask(KPing).send()).await {
                Ok(Ok(g)) => format!(
                    "Ok(gen={g}, same_id={}, same_chan={})",
                    old_sess.id() == ns.id(),
                    old_sess
                        .mailbox_sender()
                        .same_channel(ns.mailbox_sender())
                ),
                Ok(Err(e)) => format!("Err({e:?})"),
                Err(_) => "Timeout".to_string(),
            }
        } else {
            match tokio::time::timeout(Duration::from_millis(500), old_sess.ask(KPing).send()).await
            {
                Ok(Ok(g)) => format!("Ok(gen={g})"),
                Ok(Err(e)) => format!("Err({e:?})"),
                Err(_) => "Timeout".to_string(),
            }
        };

        collect_ask_handles(ask_handles, &mut outcomes).await;

        let state_after = if let Some(ref ns) = new_sess_opt {
            ns.ask(KGetState).send().await.ok()
        } else {
            old_sess.ask(KGetState).send().await.ok()
        };

        // Pre-panic handle test (ask + tell)
        let old_handle_ask =
            match tokio::time::timeout(Duration::from_millis(300), old_sess.ask(KPing).send()).await
            {
                Ok(Ok(g)) => format!("Ok(gen={g})"),
                Ok(Err(e)) => format!("Err({e:?})"),
                Err(_) => "Timeout".to_string(),
            };
        let old_handle_tell_send = match old_sess.tell(KWorkTell(POST_TELL_ID)).send().await {
            Ok(()) => "Ok(())".to_string(),
            Err(e) => format!("Err({e:?})"),
        };
        if let Some(ref ns) = new_sess_opt {
            let _ = tokio::time::timeout(Duration::from_millis(300), ns.ask(KPing).send()).await;
        } else {
            let _ =
                tokio::time::timeout(Duration::from_millis(300), old_sess.ask(KPing).send()).await;
        }

        let handled = shared.sess_handled.lock().unwrap().clone();
        let old_handle_tell_reached_gen = handled
            .iter()
            .find(|&&(id, _)| id == POST_TELL_ID)
            .map(|&(_, g)| g);

        let (
            old_handled,
            new_handled,
            sender_error,
            vanished,
            ask_old,
            ask_new,
            ask_err,
            ask_vanished,
            tell_old,
            tell_new,
            tell_err,
            tell_vanished,
            anomalies,
        ) = classify_waiting(&handled, &outcomes, 1);

        sup.kill();

        TrialOutcome {
            restarted,
            old_handled,
            new_handled,
            sender_error,
            vanished,
            ask_old,
            ask_new,
            ask_err,
            ask_vanished,
            tell_old,
            tell_new,
            tell_err,
            tell_vanished,
            anomalies,
            state_before,
            state_after,
            old_handle_ask,
            old_handle_tell_send,
            old_handle_tell_reached_gen,
            new_handle_probe,
            signal_note: format!("queued_before_release={q_after}"),
            sample_ask_err: first_ask_err(&outcomes),
        }
    });
    rt.shutdown_timeout(Duration::from_millis(50));
    res
}

fn run_k2_trial(policy: RestartPolicy, queue_before_panic: bool) -> TrialOutcome {
    let rt = mt2_runtime();
    let res = rt.block_on(async move {
        let (shared, _sess_rx, mut work_rx) = KShared::new();
        let sup = KSupervisor::spawn(KSupervisorArgs {
            policy,
            shared: shared.clone(),
        });
        sup.wait_for_startup().await;
        let old_sess = shared.sess_tx.borrow().as_ref().unwrap().1.clone();
        let old_work = shared.work_tx.borrow().as_ref().unwrap().1.clone();

        let state_before = old_work.ask(KSetState(42)).send().await.unwrap();
        assert_eq!(old_work.ask(KGetState).send().await.unwrap(), 42);

        // Hold Worker
        let (entered_tx, entered_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        old_work
            .tell(KHold {
                entered_tx,
                release_rx,
            })
            .send()
            .await
            .unwrap();
        entered_rx.await.unwrap();
        assert_eq!(kameo_queued(&old_work), 0);

        let panic_flag = Arc::new(AtomicBool::new(false));
        let (ask_handles, mut outcomes, signal_note);

        if queue_before_panic {
            // K2 before: queue 6 messages BEFORE Session panics
            let (ah, out, q_after_msgs) = kameo_enqueue_waiting(&old_work, 0).await;
            assert_eq!(q_after_msgs, 6);
            ask_handles = ah;
            outcomes = out;

            // Now panic Session
            old_sess
                .tell(KPanic {
                    flag: panic_flag.clone(),
                })
                .send()
                .await
                .unwrap();

            // Wait for Session to panic and SupervisorRestart signal to enter Worker's mailbox (queued 6 -> 7)
            let sig_res = kameo_wait_queued(&old_work, 7, Duration::from_secs(2)).await;
            assert!(
                panic_flag.load(Ordering::SeqCst),
                "Session must have panicked"
            );
            signal_note = match sig_res {
                Ok(()) => format!(
                    "K2_before: queued 6->7 observed via MailboxSender::capacity() (is_alive={})",
                    old_work.is_alive()
                ),
                Err(q) => format!(
                    "K2_before: signal_wait_timeout(q={q}, is_alive={})",
                    old_work.is_alive()
                ),
            };
        } else {
            // K2 after: panic Session FIRST, wait for SupervisorRestart signal (queued 0 -> 1)
            old_sess
                .tell(KPanic {
                    flag: panic_flag.clone(),
                })
                .send()
                .await
                .unwrap();

            let sig_res = kameo_wait_queued(&old_work, 1, Duration::from_secs(2)).await;
            assert!(
                panic_flag.load(Ordering::SeqCst),
                "Session must have panicked"
            );
            let q_with_sig = kameo_queued(&old_work);
            let alive_after_sig = old_work.is_alive();

            // Now queue the 6 messages AFTER SupervisorRestart has arrived
            let (ah, out, q_after_msgs) = kameo_enqueue_waiting(&old_work, q_with_sig).await;
            ask_handles = ah;
            outcomes = out;
            signal_note = match sig_res {
                Ok(()) => format!(
                    "K2_after: queued 0->1 observed via MailboxSender::capacity() (alive_after_sig={alive_after_sig}, q_after_6msgs={q_after_msgs})"
                ),
                Err(q) => format!(
                    "K2_after: signal_wait_timeout(q={q}, alive_after_sig={alive_after_sig}, q_after_6msgs={q_after_msgs})"
                ),
            };
        }

        // Release Worker
        let _ = release_tx.send(());

        // Wait for Worker gen 2
        let new_work_opt = kameo_wait_gen(&mut work_rx, 2, Duration::from_secs(2)).await;
        let restarted = new_work_opt.is_some();

        let new_handle_probe = if let Some(ref nw) = new_work_opt {
            match tokio::time::timeout(Duration::from_millis(500), nw.ask(KPing).send()).await {
                Ok(Ok(g)) => format!(
                    "Ok(gen={g}, same_id={}, same_chan={})",
                    old_work.id() == nw.id(),
                    old_work
                        .mailbox_sender()
                        .same_channel(nw.mailbox_sender())
                ),
                Ok(Err(e)) => format!("Err({e:?})"),
                Err(_) => "Timeout".to_string(),
            }
        } else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            "no_gen2".to_string()
        };

        collect_ask_handles(ask_handles, &mut outcomes).await;

        let state_after = if let Some(ref nw) = new_work_opt {
            nw.ask(KGetState).send().await.ok()
        } else {
            None
        };

        // Pre-panic handle test
        let old_handle_ask =
            match tokio::time::timeout(Duration::from_millis(300), old_work.ask(KPing).send()).await
            {
                Ok(Ok(g)) => format!("Ok(gen={g})"),
                Ok(Err(e)) => format!("Err({e:?})"),
                Err(_) => "Timeout".to_string(),
            };
        let old_handle_tell_send = match old_work.tell(KWorkTell(POST_TELL_ID)).send().await {
            Ok(()) => "Ok(())".to_string(),
            Err(e) => format!("Err({e:?})"),
        };
        if let Some(ref nw) = new_work_opt {
            let _ = tokio::time::timeout(Duration::from_millis(300), nw.ask(KPing).send()).await;
        } else {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        let handled = shared.work_handled.lock().unwrap().clone();
        let old_handle_tell_reached_gen = handled
            .iter()
            .find(|&&(id, _)| id == POST_TELL_ID)
            .map(|&(_, g)| g);

        let (
            old_handled,
            new_handled,
            sender_error,
            vanished,
            ask_old,
            ask_new,
            ask_err,
            ask_vanished,
            tell_old,
            tell_new,
            tell_err,
            tell_vanished,
            anomalies,
        ) = classify_waiting(&handled, &outcomes, 1);

        sup.kill();

        TrialOutcome {
            restarted,
            old_handled,
            new_handled,
            sender_error,
            vanished,
            ask_old,
            ask_new,
            ask_err,
            ask_vanished,
            tell_old,
            tell_new,
            tell_err,
            tell_vanished,
            anomalies,
            state_before,
            state_after,
            old_handle_ask,
            old_handle_tell_send,
            old_handle_tell_reached_gen,
            new_handle_probe,
            signal_note,
            sample_ask_err: first_ask_err(&outcomes),
        }
    });
    rt.shutdown_timeout(Duration::from_millis(50));
    res
}

fn run_part_k() {
    println!("=== K08 PART K (kameo =0.22.2 RestForOne, 50 trials/case on multi_thread_2) ===");
    for policy in [RestartPolicy::Permanent, RestartPolicy::Transient] {
        let pname = match policy {
            RestartPolicy::Permanent => "Permanent",
            RestartPolicy::Transient => "Transient",
            RestartPolicy::Never => "Never",
        };
        let mut k1_trials = Vec::with_capacity(50);
        for _ in 0..50 {
            k1_trials.push(run_k1_trial(policy, true));
        }
        summarize_trials(&format!("K1_{pname}"), &k1_trials);

        let mut k2b_trials = Vec::with_capacity(50);
        for _ in 0..50 {
            k2b_trials.push(run_k2_trial(policy, true));
        }
        summarize_trials(&format!("K2_before_{pname}"), &k2b_trials);

        let mut k2a_trials = Vec::with_capacity(50);
        for _ in 0..50 {
            k2a_trials.push(run_k2_trial(policy, false));
        }
        summarize_trials(&format!("K2_after_{pname}"), &k2a_trials);
    }
}

// ============================================================================
// PART R: ractor =0.16.6 (named worker + supervisor restarting on ActorFailed)
// ============================================================================

struct RShared {
    worker_name: String,
    gen_counter: AtomicUsize,
    gen_tx: watch::Sender<Option<(usize, RactorRef<RWorkerMsg>)>>,
    handled: Mutex<Vec<(usize, usize)>>,
    spawn_errors: Mutex<Vec<String>>,
    restarted_notify: Notify,
}

impl RShared {
    fn new(name: String) -> (Arc<Self>, watch::Receiver<Option<(usize, RactorRef<RWorkerMsg>)>>) {
        let (gen_tx, gen_rx) = watch::channel(None);
        let shared = Arc::new(Self {
            worker_name: name,
            gen_counter: AtomicUsize::new(0),
            gen_tx,
            handled: Mutex::new(Vec::new()),
            spawn_errors: Mutex::new(Vec::new()),
            restarted_notify: Notify::new(),
        });
        (shared, gen_rx)
    }
}

enum RWorkerMsg {
    Ping(RpcReplyPort<usize>),
    SetState(u64, RpcReplyPort<u64>),
    GetState(RpcReplyPort<u64>),
    Hold(oneshot::Sender<()>, oneshot::Receiver<()>),
    NoOp,
    Panic,
    WorkAsk(usize, RpcReplyPort<usize>),
    WorkTell(usize),
}

struct RWorker;
struct RWorkerState {
    gen_id: usize,
    state_val: u64,
    shared: Arc<RShared>,
}

impl RactorActor for RWorker {
    type Msg = RWorkerMsg;
    type State = RWorkerState;
    type Arguments = Arc<RShared>;

    async fn pre_start(
        &self,
        myself: RactorRef<Self::Msg>,
        args: Self::Arguments,
    ) -> Result<Self::State, ActorProcessingErr> {
        let gen_id = args.gen_counter.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = args.gen_tx.send(Some((gen_id, myself)));
        Ok(RWorkerState {
            gen_id,
            state_val: 0,
            shared: args,
        })
    }

    async fn handle(
        &self,
        _myself: RactorRef<Self::Msg>,
        message: Self::Msg,
        state: &mut Self::State,
    ) -> Result<(), ActorProcessingErr> {
        match message {
            RWorkerMsg::Ping(reply) => {
                let _ = reply.send(state.gen_id);
            }
            RWorkerMsg::SetState(v, reply) => {
                state.state_val = v;
                let _ = reply.send(state.state_val);
            }
            RWorkerMsg::GetState(reply) => {
                let _ = reply.send(state.state_val);
            }
            RWorkerMsg::Hold(entered_tx, release_rx) => {
                let _ = entered_tx.send(());
                let _ = release_rx.await;
            }
            RWorkerMsg::NoOp => {}
            RWorkerMsg::Panic => {
                panic!("{}", INTENTIONAL_PANIC_MSG);
            }
            RWorkerMsg::WorkAsk(id, reply) => {
                state.shared.handled.lock().unwrap().push((id, state.gen_id));
                let _ = reply.send(state.gen_id);
            }
            RWorkerMsg::WorkTell(id) => {
                state.shared.handled.lock().unwrap().push((id, state.gen_id));
            }
        }
        Ok(())
    }
}

struct RSupervisor;

impl RactorActor for RSupervisor {
    type Msg = ();
    type State = Arc<RShared>;
    type Arguments = Arc<RShared>;

    async fn pre_start(
        &self,
        myself: RactorRef<Self::Msg>,
        args: Self::Arguments,
    ) -> Result<Self::State, ActorProcessingErr> {
        RactorActor::spawn_linked(
            Some(args.worker_name.clone()),
            RWorker,
            args.clone(),
            myself.get_cell(),
        )
        .await
        .map_err(|e| ActorProcessingErr::from(format!("initial spawn_linked failed: {e}")))?;
        Ok(args)
    }

    async fn handle_supervisor_evt(
        &self,
        myself: RactorRef<Self::Msg>,
        message: SupervisionEvent,
        state: &mut Self::State,
    ) -> Result<(), ActorProcessingErr> {
        if let SupervisionEvent::ActorFailed(_cell, _err) = message {
            match RactorActor::spawn_linked(
                Some(state.worker_name.clone()),
                RWorker,
                state.clone(),
                myself.get_cell(),
            )
            .await
            {
                Ok(_) => {
                    state.restarted_notify.notify_one();
                }
                Err(e) => {
                    state
                        .spawn_errors
                        .lock()
                        .unwrap()
                        .push(format!("restart spawn_linked failed: {e}"));
                }
            }
        }
        Ok(())
    }
}

static RACTOR_NAME_SEQ: AtomicUsize = AtomicUsize::new(0);

fn run_r_trial(do_panic: bool) -> TrialOutcome {
    let rt = mt2_runtime();
    let res = rt.block_on(async move {
        let seq = RACTOR_NAME_SEQ.fetch_add(1, Ordering::SeqCst);
        let name = format!("k08-ractor-worker-{seq}");
        let (shared, mut gen_rx) = RShared::new(name.clone());

        let (sup_ref, sup_handle) = RactorActor::spawn(None, RSupervisor, shared.clone())
            .await
            .expect("spawn RSupervisor");

        // Wait for gen 1
        let old_worker = loop {
            if let Some((g, r)) = gen_rx.borrow().as_ref() {
                if *g >= 1 {
                    break r.clone();
                }
            }
            gen_rx.changed().await.unwrap();
        };

        let state_before = old_worker
            .call(|reply| RWorkerMsg::SetState(42, reply), Some(Duration::from_secs(1)))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            old_worker
                .call(RWorkerMsg::GetState, Some(Duration::from_secs(1)))
                .await
                .unwrap()
                .unwrap(),
            42
        );

        // Hold Worker
        let (entered_tx, entered_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        old_worker
            .cast(RWorkerMsg::Hold(entered_tx, release_rx))
            .unwrap();
        entered_rx.await.unwrap();

        // Queue Panic (or NoOp) + 6 waiting messages synchronously in exact FIFO order
        if do_panic {
            old_worker.cast(RWorkerMsg::Panic).unwrap();
        } else {
            old_worker.cast(RWorkerMsg::NoOp).unwrap();
        }

        let mut ask_rxs = Vec::new();
        let mut outcomes = HashMap::new();
        for &(id, is_ask) in &WAITING_IDS {
            if is_ask {
                let (tx, rx) = ractor::concurrency::oneshot();
                let port: RpcReplyPort<usize> = tx.into();
                match old_worker.cast(RWorkerMsg::WorkAsk(id, port)) {
                    Ok(()) => ask_rxs.push((id, rx)),
                    Err(e) => {
                        outcomes.insert(id, MsgSendOutcome::AskErr(format!("MessagingErr({e})")));
                    }
                }
            } else {
                match old_worker.cast(RWorkerMsg::WorkTell(id)) {
                    Ok(()) => {
                        outcomes.insert(id, MsgSendOutcome::TellOk);
                    }
                    Err(e) => {
                        outcomes.insert(id, MsgSendOutcome::TellErr(format!("MessagingErr({e})")));
                    }
                }
            }
        }

        // Release Worker
        let _ = release_tx.send(());

        let (restarted, new_worker_opt) = if do_panic {
            let fut = async {
                loop {
                    if let Some((g, r)) = gen_rx.borrow().as_ref() {
                        if *g >= 2 {
                            return r.clone();
                        }
                    }
                    gen_rx.changed().await.unwrap();
                }
            };
            let nw = tokio::time::timeout(Duration::from_secs(2), fut).await.ok();
            (nw.is_some(), nw)
        } else {
            (false, None)
        };

        // Lookup by registered name & fence Ping
        let new_handle_probe = if let Some(ref nw) = new_worker_opt {
            let reg_cell = ractor::registry::where_is(name.clone());
            let reg_matches = reg_cell
                .as_ref()
                .is_some_and(|c| c.get_id() == nw.get_id() && c.get_id() != old_worker.get_id());
            let reg_ping = match reg_cell {
                Some(cell) => {
                    let rref: RactorRef<RWorkerMsg> = cell.into();
                    match rref.call(RWorkerMsg::Ping, Some(Duration::from_millis(500))).await {
                        Ok(ractor::rpc::CallResult::Success(g)) => format!("Ok(gen={g})"),
                        other => format!("{other:?}"),
                    }
                }
                None => "None".to_string(),
            };
            format!("where_is_new_id={reg_matches} reg_ping={reg_ping}")
        } else {
            match old_worker
                .call(RWorkerMsg::Ping, Some(Duration::from_millis(500)))
                .await
            {
                Ok(ractor::rpc::CallResult::Success(g)) => format!("Ok(gen={g})"),
                other => format!("{other:?}"),
            }
        };

        // Collect all 3 waiting Ask replies
        for (id, rx) in ask_rxs {
            match tokio::time::timeout(Duration::from_millis(300), rx).await {
                Ok(Ok(g)) => {
                    outcomes.insert(id, MsgSendOutcome::AskOk(g));
                }
                Ok(Err(_closed)) => {
                    outcomes.insert(id, MsgSendOutcome::AskErr("SenderError(oneshot_dropped)".to_string()));
                }
                Err(_) => {
                    outcomes.insert(id, MsgSendOutcome::AskHung);
                }
            }
        }

        let state_after = if let Some(ref nw) = new_worker_opt {
            nw.call(RWorkerMsg::GetState, Some(Duration::from_millis(300)))
                .await
                .ok()
                .and_then(|cr| cr.success_or(()).ok())
        } else {
            old_worker
                .call(RWorkerMsg::GetState, Some(Duration::from_millis(300)))
                .await
                .ok()
                .and_then(|cr| cr.success_or(()).ok())
        };

        // Pre-panic handle check
        let old_handle_ask = match old_worker
            .call(RWorkerMsg::Ping, Some(Duration::from_millis(300)))
            .await
        {
            Ok(ractor::rpc::CallResult::Success(g)) => format!("Ok(gen={g})"),
            Ok(other) => format!("CallResult({other:?})"),
            Err(e) => format!("MessagingErr({e})"),
        };
        let old_handle_tell_send = match old_worker.cast(RWorkerMsg::WorkTell(POST_TELL_ID)) {
            Ok(()) => "Ok(())".to_string(),
            Err(e) => format!("MessagingErr({e})"),
        };

        // Fence Ping on active actor
        if let Some(ref nw) = new_worker_opt {
            let _ = nw.call(RWorkerMsg::Ping, Some(Duration::from_millis(300))).await;
        } else {
            let _ = old_worker
                .call(RWorkerMsg::Ping, Some(Duration::from_millis(300)))
                .await;
        }

        let handled = shared.handled.lock().unwrap().clone();
        let old_handle_tell_reached_gen = handled
            .iter()
            .find(|&&(id, _)| id == POST_TELL_ID)
            .map(|&(_, g)| g);

        let (
            old_handled,
            new_handled,
            sender_error,
            vanished,
            ask_old,
            ask_new,
            ask_err,
            ask_vanished,
            tell_old,
            tell_new,
            tell_err,
            tell_vanished,
            mut anomalies,
        ) = classify_waiting(&handled, &outcomes, 1);

        let spawn_errs = shared.spawn_errors.lock().unwrap().clone();
        for se in spawn_errs {
            anomalies.push(se);
        }

        sup_ref.stop(None);
        let _ = tokio::time::timeout(Duration::from_millis(200), sup_handle).await;

        TrialOutcome {
            restarted,
            old_handled,
            new_handled,
            sender_error,
            vanished,
            ask_old,
            ask_new,
            ask_err,
            ask_vanished,
            tell_old,
            tell_new,
            tell_err,
            tell_vanished,
            anomalies,
            state_before,
            state_after,
            old_handle_ask,
            old_handle_tell_send,
            old_handle_tell_reached_gen,
            new_handle_probe,
            signal_note: format!("registered_name={name}"),
            sample_ask_err: first_ask_err(&outcomes),
        }
    });
    rt.shutdown_timeout(Duration::from_millis(50));
    res
}

fn percentile_us(sorted_us: &[f64], pct: f64) -> f64 {
    let n = sorted_us.len();
    assert!(n > 0);
    if pct == 50.0 {
        if n % 2 == 1 {
            sorted_us[n / 2]
        } else {
            (sorted_us[n / 2 - 1] + sorted_us[n / 2]) / 2.0
        }
    } else {
        // Nearest-rank ceiling index for p95
        let rank = ((pct / 100.0) * (n as f64)).ceil() as usize;
        let idx = rank.saturating_sub(1).min(n - 1);
        sorted_us[idx]
    }
}

fn run_r_latency(crashes: usize, use_direct_notify: bool, label: &str) {
    let rt = ct_runtime();
    rt.block_on(async move {
        let seq = RACTOR_NAME_SEQ.fetch_add(1, Ordering::SeqCst);
        let name = format!("k08-ractor-lat-{seq}");
        let (shared, mut gen_rx) = RShared::new(name.clone());

        let (sup_ref, sup_handle) = RactorActor::spawn(None, RSupervisor, shared.clone())
            .await
            .expect("spawn RSupervisor");

        let mut cur_worker = loop {
            if let Some((g, r)) = gen_rx.borrow().as_ref() {
                if *g >= 1 {
                    break r.clone();
                }
            }
            gen_rx.changed().await.unwrap();
        };
        let mut cur_gen = 1usize;
        assert_eq!(
            cur_worker
                .call(RWorkerMsg::Ping, Some(Duration::from_secs(1)))
                .await
                .unwrap()
                .unwrap(),
            1
        );

        let mut times_us = Vec::with_capacity(crashes);
        for crash_i in 1..=crashes {
            let old_id = cur_worker.get_id();
            let expected_gen = cur_gen + 1;

            let t0 = Instant::now();
            cur_worker.cast(RWorkerMsg::Panic).expect("cast Panic");

            let new_worker: RactorRef<RWorkerMsg> = if use_direct_notify {
                shared.restarted_notify.notified().await;
                let cell = ractor::registry::where_is(name.clone())
                    .expect("registered after notify");
                assert_ne!(cell.get_id(), old_id);
                cell.into()
            } else {
                loop {
                    if let Some(cell) = ractor::registry::where_is(name.clone()) {
                        if cell.get_id() != old_id {
                            break cell.into();
                        }
                    }
                    tokio::task::yield_now().await;
                }
            };

            let ans = new_worker
                .call(RWorkerMsg::Ping, Some(Duration::from_secs(2)))
                .await
                .expect("call Ping on replacement")
                .expect("CallResult::Success");
            let t1 = Instant::now();
            assert_eq!(ans, expected_gen, "crash {crash_i} expected gen {expected_gen}");

            times_us.push((t1 - t0).as_secs_f64() * 1_000_000.0);
            cur_worker = new_worker;
            cur_gen = expected_gen;
        }

        let spawn_errs = shared.spawn_errors.lock().unwrap().clone();
        sup_ref.stop(None);
        let _ = tokio::time::timeout(Duration::from_millis(200), sup_handle).await;

        let first_us = times_us[0];
        let mut sorted = times_us.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let min_us = sorted[0];
        let med_us = percentile_us(&sorted, 50.0);
        let p95_us = percentile_us(&sorted, 95.0);
        let max_us = sorted[sorted.len() - 1];

        println!(
            "SUMMARY {label}: crashes={crashes} spawn_errors={} first_us={first_us:.1} min_us={min_us:.1} median_us={med_us:.1} p95_us={p95_us:.1} max_us={max_us:.1}",
            spawn_errs.len()
        );
        // Also print first 10 and top 5 values for full visibility
        let first10: Vec<String> = times_us.iter().take(10).map(|v| format!("{v:.1}")).collect();
        let top5: Vec<String> = sorted.iter().rev().take(5).map(|v| format!("{v:.1}")).collect();
        println!("  DETAIL {label}: first10_us=[{}] top5_us=[{}]", first10.join(", "), top5.join(", "));
    });
    rt.shutdown_timeout(Duration::from_millis(50));
}

fn run_part_r() {
    println!("=== K08 PART R (ractor =0.16.6) ===");
    let mut r_trials = Vec::with_capacity(50);
    for _ in 0..50 {
        r_trials.push(run_r_trial(true));
    }
    summarize_trials("R_mailbox_mt2", &r_trials);

    println!("-- Part R latency: 120 single crashes on current_thread --");
    run_r_latency(120, false, "R_latency_yield_poll_120");
    run_r_latency(120, true, "R_latency_direct_notify_120");
}

// ============================================================================
// PART T: Plain Tokio (supervisor owns mpsc::Receiver, catch_unwind, N = 3)
// ============================================================================

enum TokioMsg {
    Ping(oneshot::Sender<usize>),
    SetState(u64, oneshot::Sender<u64>),
    GetState(oneshot::Sender<u64>),
    Hold(oneshot::Sender<()>, oneshot::Receiver<()>),
    NoOp,
    Panic,
    WorkAsk(usize, oneshot::Sender<usize>),
    WorkTell(usize),
}

struct TokioShared {
    handled: Mutex<Vec<(usize, usize)>>,
    gen_tx: watch::Sender<usize>,
    stopped_tx: watch::Sender<bool>,
}

async fn run_tokio_worker(
    rx: &mut mpsc::Receiver<TokioMsg>,
    gen_id: usize,
    shared: Arc<TokioShared>,
) {
    let mut state_val: u64 = 0;
    while let Some(msg) = rx.recv().await {
        match msg {
            TokioMsg::Ping(reply) => {
                let _ = reply.send(gen_id);
            }
            TokioMsg::SetState(v, reply) => {
                state_val = v;
                let _ = reply.send(state_val);
            }
            TokioMsg::GetState(reply) => {
                let _ = reply.send(state_val);
            }
            TokioMsg::Hold(entered_tx, release_rx) => {
                let _ = entered_tx.send(());
                let _ = release_rx.await;
            }
            TokioMsg::NoOp => {}
            TokioMsg::Panic => {
                panic!("{}", INTENTIONAL_PANIC_MSG);
            }
            TokioMsg::WorkAsk(id, reply) => {
                shared.handled.lock().unwrap().push((id, gen_id));
                let _ = reply.send(gen_id);
            }
            TokioMsg::WorkTell(id) => {
                shared.handled.lock().unwrap().push((id, gen_id));
            }
        }
    }
}

fn spawn_tokio_supervisor(
    max_panics: usize,
) -> (
    mpsc::Sender<TokioMsg>,
    Arc<TokioShared>,
    watch::Receiver<usize>,
    watch::Receiver<bool>,
    tokio::task::JoinHandle<usize>,
) {
    let (tx, mut rx) = mpsc::channel::<TokioMsg>(64);
    let (gen_tx, gen_rx) = watch::channel(0usize);
    let (stopped_tx, stopped_rx) = watch::channel(false);
    let shared = Arc::new(TokioShared {
        handled: Mutex::new(Vec::new()),
        gen_tx,
        stopped_tx,
    });
    let shared_cl = shared.clone();
    let sup_jh = tokio::spawn(async move {
        let mut gen_id = 0usize;
        let mut panic_count = 0usize;
        loop {
            gen_id += 1;
            let _ = shared_cl.gen_tx.send(gen_id);
            let res = {
                // Lend &mut rx to the worker loop inside catch_unwind
                let rx_ptr: &mut mpsc::Receiver<TokioMsg> = &mut rx;
                // Safe non-boxed CatchUnwind using Pin::new_unchecked? Even cleaner: wrap async fn in a future struct!
                catch_unwind_borrow(run_tokio_worker(rx_ptr, gen_id, shared_cl.clone())).await
            };
            match res {
                Ok(()) => break,
                Err(_panic_payload) => {
                    panic_count += 1;
                    if panic_count > max_panics {
                        drop(rx);
                        let _ = shared_cl.stopped_tx.send(true);
                        break;
                    }
                }
            }
        }
        panic_count
    });
    (tx, shared, gen_rx, stopped_rx, sup_jh)
}

/// Zero-dependency, safe Future wrapper around `std::panic::catch_unwind` for any `Future` (even borrowing `&mut rx`).
struct CatchUnwindFut<F>(F);

impl<F: Future> Future for CatchUnwindFut<F> {
    type Output = Result<F::Output, Box<dyn Any + Send>>;

    fn poll(self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Self::Output> {
        // SAFETY: structural pin projection to sole field `0`, never moved after pinning.
        let inner = unsafe { self.map_unchecked_mut(|s| &mut s.0) };
        match std::panic::catch_unwind(AssertUnwindSafe(|| inner.poll(cx))) {
            Ok(Poll::Pending) => Poll::Pending,
            Ok(Poll::Ready(v)) => Poll::Ready(Ok(v)),
            Err(payload) => Poll::Ready(Err(payload)),
        }
    }
}

fn catch_unwind_borrow<F: Future>(fut: F) -> CatchUnwindFut<F> {
    CatchUnwindFut(fut)
}

async fn tokio_ping(tx: &mpsc::Sender<TokioMsg>) -> Result<usize, String> {
    let (rtx, rrx) = oneshot::channel();
    tx.send(TokioMsg::Ping(rtx))
        .await
        .map_err(|e| format!("SendError({e})"))?;
    match tokio::time::timeout(Duration::from_millis(300), rrx).await {
        Ok(Ok(g)) => Ok(g),
        Ok(Err(_)) => Err("RecvError(oneshot_dropped)".to_string()),
        Err(_) => Err("Timeout".to_string()),
    }
}

async fn tokio_get_state(tx: &mpsc::Sender<TokioMsg>) -> Option<u64> {
    let (rtx, rrx) = oneshot::channel();
    tx.send(TokioMsg::GetState(rtx)).await.ok()?;
    tokio::time::timeout(Duration::from_millis(300), rrx)
        .await
        .ok()?
        .ok()
}

async fn run_tokio_panic_step(
    tx: &mpsc::Sender<TokioMsg>,
    shared: &Arc<TokioShared>,
    gen_rx: &mut watch::Receiver<usize>,
    stopped_rx: &mut watch::Receiver<bool>,
    expected_old_gen: usize,
    do_panic: bool,
    expect_stop: bool,
) -> TrialOutcome {
    shared.handled.lock().unwrap().clear();

    let (stx, srx) = oneshot::channel();
    tx.send(TokioMsg::SetState(42, stx)).await.unwrap();
    let state_before = srx.await.unwrap();
    assert_eq!(tokio_get_state(tx).await, Some(42));

    // Hold worker
    let (entered_tx, entered_rx) = oneshot::channel();
    let (release_tx, release_rx) = oneshot::channel();
    tx.send(TokioMsg::Hold(entered_tx, release_rx)).await.unwrap();
    entered_rx.await.unwrap();
    assert_eq!(tx.max_capacity() - tx.capacity(), 0);

    // Queue Panic (or NoOp) + 6 waiting messages
    if do_panic {
        tx.send(TokioMsg::Panic).await.unwrap();
    } else {
        tx.send(TokioMsg::NoOp).await.unwrap();
    }
    assert_eq!(tx.max_capacity() - tx.capacity(), 1);

    let mut ask_rxs = Vec::new();
    let mut outcomes = HashMap::new();
    for &(id, is_ask) in &WAITING_IDS {
        if is_ask {
            let (rtx, rrx) = oneshot::channel();
            match tx.send(TokioMsg::WorkAsk(id, rtx)).await {
                Ok(()) => ask_rxs.push((id, rrx)),
                Err(e) => {
                    outcomes.insert(id, MsgSendOutcome::AskErr(format!("SendError({e})")));
                }
            }
        } else {
            match tx.send(TokioMsg::WorkTell(id)).await {
                Ok(()) => {
                    outcomes.insert(id, MsgSendOutcome::TellOk);
                }
                Err(e) => {
                    outcomes.insert(id, MsgSendOutcome::TellErr(format!("SendError({e})")));
                }
            }
        }
    }
    assert_eq!(tx.max_capacity() - tx.capacity(), 7);

    // Release worker
    let _ = release_tx.send(());

    let restarted = if do_panic && !expect_stop {
        let target = expected_old_gen + 1;
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if *gen_rx.borrow() >= target {
                    return true;
                }
                if gen_rx.changed().await.is_err() {
                    return false;
                }
            }
        })
        .await
        .unwrap_or(false)
    } else if do_panic && expect_stop {
        let _ = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if *stopped_rx.borrow() {
                    return;
                }
                if stopped_rx.changed().await.is_err() {
                    return;
                }
            }
        })
        .await;
        false
    } else {
        false
    };

    // Fence Ping (or wait for channel closed if stopped)
    let new_handle_probe = match tokio_ping(tx).await {
        Ok(g) => format!("Ok(gen={g}, same_sender=true)"),
        Err(e) => format!("Err({e})"),
    };

    // Collect all 3 Ask replies
    for (id, rrx) in ask_rxs {
        match tokio::time::timeout(Duration::from_millis(300), rrx).await {
            Ok(Ok(g)) => {
                outcomes.insert(id, MsgSendOutcome::AskOk(g));
            }
            Ok(Err(_)) => {
                outcomes.insert(id, MsgSendOutcome::AskErr("RecvError(oneshot_dropped)".to_string()));
            }
            Err(_) => {
                outcomes.insert(id, MsgSendOutcome::AskHung);
            }
        }
    }

    let state_after = tokio_get_state(tx).await;

    // Pre-panic handle (same tx) ask + tell check
    let old_handle_ask = match tokio_ping(tx).await {
        Ok(g) => format!("Ok(gen={g})"),
        Err(e) => format!("Err({e})"),
    };
    let old_handle_tell_send = match tx.send(TokioMsg::WorkTell(POST_TELL_ID)).await {
        Ok(()) => "Ok(())".to_string(),
        Err(e) => format!("SendError({e})"),
    };
    let _ = tokio_ping(tx).await;

    let handled = shared.handled.lock().unwrap().clone();
    let old_handle_tell_reached_gen = handled
        .iter()
        .find(|&&(id, _)| id == POST_TELL_ID)
        .map(|&(_, g)| g);

    let (
        old_handled,
        new_handled,
        sender_error,
        vanished,
        ask_old,
        ask_new,
        ask_err,
        ask_vanished,
        tell_old,
        tell_new,
        tell_err,
        tell_vanished,
        anomalies,
    ) = classify_waiting(&handled, &outcomes, expected_old_gen);

    TrialOutcome {
        restarted,
        old_handled,
        new_handled,
        sender_error,
        vanished,
        ask_old,
        ask_new,
        ask_err,
        ask_vanished,
        tell_old,
        tell_new,
        tell_err,
        tell_vanished,
        anomalies,
        state_before,
        state_after,
        old_handle_ask,
        old_handle_tell_send,
        old_handle_tell_reached_gen,
        new_handle_probe,
        signal_note: format!("is_closed={}", tx.is_closed()),
        sample_ask_err: first_ask_err(&outcomes),
    }
}

fn run_t_single_trial(do_panic: bool) -> TrialOutcome {
    let rt = mt2_runtime();
    let res = rt.block_on(async move {
        let (tx, shared, mut gen_rx, mut stopped_rx, sup_jh) =
            spawn_tokio_supervisor(TOKIO_MAX_PANICS);
        assert_eq!(tokio_ping(&tx).await.unwrap(), 1);
        let out = run_tokio_panic_step(&tx, &shared, &mut gen_rx, &mut stopped_rx, 1, do_panic, false).await;
        drop(tx);
        let _ = tokio::time::timeout(Duration::from_millis(200), sup_jh).await;
        out
    });
    rt.shutdown_timeout(Duration::from_millis(50));
    res
}

fn run_t_limit_trial() -> (TrialOutcome, TrialOutcome, usize) {
    let rt = mt2_runtime();
    let res = rt.block_on(async move {
        let (tx, shared, mut gen_rx, mut stopped_rx, sup_jh) =
            spawn_tokio_supervisor(TOKIO_MAX_PANICS);
        assert_eq!(tokio_ping(&tx).await.unwrap(), 1);

        // Drive panics 1 and 2 (bringing worker to gen 3)
        for next_gen in 2..=3 {
            tx.send(TokioMsg::Panic).await.unwrap();
            loop {
                if *gen_rx.borrow() >= next_gen {
                    break;
                }
                gen_rx.changed().await.unwrap();
            }
            assert_eq!(tokio_ping(&tx).await.unwrap(), next_gen);
        }

        // Panic N = 3 (worker is gen 3 -> should restart to gen 4)
        let nth = run_tokio_panic_step(&tx, &shared, &mut gen_rx, &mut stopped_rx, 3, true, false).await;

        // Panic N+1 = 4 (worker is gen 4 -> should stop for good, dropping rx)
        let next_p = run_tokio_panic_step(&tx, &shared, &mut gen_rx, &mut stopped_rx, 4, true, true).await;

        let total_panics = tokio::time::timeout(Duration::from_secs(1), sup_jh)
            .await
            .expect("supervisor task exited")
            .expect("supervisor join ok");

        (nth, next_p, total_panics)
    });
    rt.shutdown_timeout(Duration::from_millis(50));
    res
}

fn run_part_t() {
    println!("=== K08 PART T (Plain Tokio, N={TOKIO_MAX_PANICS}, 50 trials/case on multi_thread_2) ===");
    let mut t1_trials = Vec::with_capacity(50);
    for _ in 0..50 {
        t1_trials.push(run_t_single_trial(true));
    }
    summarize_trials("T_panic1_mt2", &t1_trials);

    let mut tn_trials = Vec::with_capacity(50);
    let mut tn1_trials = Vec::with_capacity(50);
    let mut sup_panics_ok = 0usize;
    for _ in 0..50 {
        let (nth, next_p, total_panics) = run_t_limit_trial();
        if total_panics == TOKIO_MAX_PANICS + 1 {
            sup_panics_ok += 1;
        }
        tn_trials.push(nth);
        tn1_trials.push(next_p);
    }
    summarize_trials("T_Nth_panic3_mt2", &tn_trials);
    summarize_trials("T_Nplus1_panic4_mt2", &tn1_trials);
    println!("  SUMMARY T_supervisor_total_panics_eq_4: {sup_panics_ok}/50");
}

// ============================================================================
// CONTROLS
// ============================================================================

fn run_controls() {
    println!("=== K08 CONTROLS ===");

    // Control 1: No-panic control (effect absent) for K, R, T (10 trials each)
    let k_nopanic: Vec<_> = (0..10)
        .map(|_| run_k1_trial(RestartPolicy::Permanent, false))
        .collect();
    summarize_trials("ctrl1_no_panic_K", &k_nopanic);

    let r_nopanic: Vec<_> = (0..10).map(|_| run_r_trial(false)).collect();
    summarize_trials("ctrl1_no_panic_R", &r_nopanic);

    let t_nopanic: Vec<_> = (0..10).map(|_| run_t_single_trial(false)).collect();
    summarize_trials("ctrl1_no_panic_T", &t_nopanic);

    // Control 2: Receiver-drop / vanished-message accounting control (effect present, 10 trials)
    let mut drop_trials = Vec::with_capacity(10);
    for _ in 0..10 {
        let rt = mt2_runtime();
        let out = rt.block_on(async {
            let (tx, rx) = mpsc::channel::<TokioMsg>(64);
            let mut ask_rxs = Vec::new();
            let mut outcomes = HashMap::new();
            for &(id, is_ask) in &WAITING_IDS {
                if is_ask {
                    let (rtx, rrx) = oneshot::channel();
                    tx.send(TokioMsg::WorkAsk(id, rtx)).await.unwrap();
                    ask_rxs.push((id, rrx));
                } else {
                    tx.send(TokioMsg::WorkTell(id)).await.unwrap();
                    outcomes.insert(id, MsgSendOutcome::TellOk);
                }
            }
            drop(rx);
            for (id, rrx) in ask_rxs {
                match rrx.await {
                    Ok(g) => {
                        outcomes.insert(id, MsgSendOutcome::AskOk(g));
                    }
                    Err(_) => {
                        outcomes.insert(id, MsgSendOutcome::AskErr("RecvError".to_string()));
                    }
                }
            }
            let (
                old_handled,
                new_handled,
                sender_error,
                vanished,
                ask_old,
                ask_new,
                ask_err,
                ask_vanished,
                tell_old,
                tell_new,
                tell_err,
                tell_vanished,
                anomalies,
            ) = classify_waiting(&[], &outcomes, 1);
            TrialOutcome {
                restarted: false,
                old_handled,
                new_handled,
                sender_error,
                vanished,
                ask_old,
                ask_new,
                ask_err,
                ask_vanished,
                tell_old,
                tell_new,
                tell_err,
                tell_vanished,
                anomalies,
                state_before: 42,
                state_after: None,
                old_handle_ask: "N/A".to_string(),
                old_handle_tell_send: "N/A".to_string(),
                old_handle_tell_reached_gen: None,
                new_handle_probe: "dropped".to_string(),
                signal_note: "explicit_rx_drop".to_string(),
                sample_ask_err: first_ask_err(&outcomes),
            }
        });
        rt.shutdown_timeout(Duration::from_millis(50));
        drop_trials.push(out);
    }
    summarize_trials("ctrl2_explicit_rx_drop", &drop_trials);

    // Control 3: K2 mailbox-capacity signal detector control (10 trials)
    let mut cap_ok = 0usize;
    for _ in 0..10 {
        let rt = mt2_runtime();
        let ok = rt.block_on(async {
            let (shared, _srx, _wrx) = KShared::new();
            let sup = KSupervisor::spawn(KSupervisorArgs {
                policy: RestartPolicy::Permanent,
                shared: shared.clone(),
            });
            sup.wait_for_startup().await;
            let work = shared.work_tx.borrow().as_ref().unwrap().1.clone();
            let (etx, erx) = oneshot::channel();
            let (rtx, rrx) = oneshot::channel();
            work.tell(KHold {
                entered_tx: etx,
                release_rx: rrx,
            })
            .send()
            .await
            .unwrap();
            erx.await.unwrap();
            let q0 = kameo_queued(&work);
            tokio::time::sleep(Duration::from_millis(50)).await;
            let q_after_50ms = kameo_queued(&work);
            work.tell(KNoOp).send().await.unwrap();
            let q_after_msg = kameo_queued(&work);
            let _ = rtx.send(());
            sup.kill();
            q0 == 0 && q_after_50ms == 0 && q_after_msg == 1
        });
        rt.shutdown_timeout(Duration::from_millis(50));
        if ok {
            cap_ok += 1;
        }
    }
    println!("SUMMARY ctrl3_k2_capacity_detector: passed={cap_ok}/10 (0 spurious over 50ms, exact +1 on message)");

    // Control 4: R latency timer control (20 trials each: 5ms sleep and 0-work baseline)
    let rt = ct_runtime();
    rt.block_on(async {
        let mut sleep_us = Vec::with_capacity(20);
        let mut noop_us = Vec::with_capacity(20);
        for _ in 0..20 {
            let t0 = Instant::now();
            tokio::time::sleep(Duration::from_millis(5)).await;
            sleep_us.push(t0.elapsed().as_secs_f64() * 1_000_000.0);

            let t1 = Instant::now();
            tokio::task::yield_now().await;
            noop_us.push(t1.elapsed().as_secs_f64() * 1_000_000.0);
        }
        sleep_us.sort_by(|a, b| a.total_cmp(b));
        noop_us.sort_by(|a, b| a.total_cmp(b));
        println!(
            "SUMMARY ctrl4_timer_5ms_sleep: min_us={:.1} median_us={:.1} p95_us={:.1} max_us={:.1}",
            sleep_us[0],
            percentile_us(&sleep_us, 50.0),
            percentile_us(&sleep_us, 95.0),
            sleep_us[sleep_us.len() - 1]
        );
        println!(
            "SUMMARY ctrl4_timer_yield_baseline: min_us={:.1} median_us={:.1} p95_us={:.1} max_us={:.1}",
            noop_us[0],
            percentile_us(&noop_us, 50.0),
            percentile_us(&noop_us, 95.0),
            noop_us[noop_us.len() - 1]
        );
    });
    rt.shutdown_timeout(Duration::from_millis(50));
}

fn install_filtered_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let is_intentional = info
            .payload()
            .downcast_ref::<&str>()
            .is_some_and(|s| *s == INTENTIONAL_PANIC_MSG)
            || info
                .payload()
                .downcast_ref::<String>()
                .is_some_and(|s| s == INTENTIONAL_PANIC_MSG);
        if !is_intentional {
            default_hook(info);
        }
    }));
}

fn run_doubt_checks() {
    println!("=== K08 DOUBT CHECKS ===");
    println!("-- Doubt check 1: Inspect exact waiting-ask error variants (5 trials each) --");
    let k2a_t: Vec<_> = (0..5)
        .map(|_| run_k2_trial(RestartPolicy::Transient, false))
        .collect();
    summarize_trials("doubt_K2_after_Transient_5", &k2a_t);

    let r5: Vec<_> = (0..5).map(|_| run_r_trial(true)).collect();
    summarize_trials("doubt_R_mailbox_5", &r5);

    let mut tn1_5 = Vec::with_capacity(5);
    for _ in 0..5 {
        let (_nth, next_p, _) = run_t_limit_trial();
        tn1_5.push(next_p);
    }
    summarize_trials("doubt_T_Nplus1_panic4_5", &tn1_5);

    println!("-- Doubt check 2: Part R latency (120 crashes) with default (unfiltered) panic hook --");
    run_r_latency(120, false, "doubt_R_latency_default_panic_hook_120");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or("--all");

    if mode != "--doubt-checks" {
        install_filtered_panic_hook();
    }

    match mode {
        "--controls" => run_controls(),
        "--part-k" => run_part_k(),
        "--part-r" => run_part_r(),
        "--part-t" => run_part_t(),
        "--doubt-checks" => run_doubt_checks(),
        "--all" => {
            run_controls();
            run_part_k();
            run_part_r();
            run_part_t();
        }
        other => {
            eprintln!("Unknown argument: {other}");
            eprintln!("Usage: k08 [--all | --controls | --part-k | --part-r | --part-t | --doubt-checks]");
            std::process::exit(2);
        }
    }
}
