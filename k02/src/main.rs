use std::{
    collections::BTreeMap,
    future::Future,
    io::{self, Write},
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering},
    },
    task::{Context as TaskContext, Poll},
    time::{Duration, Instant},
};

use kameo::{
    actor::{Actor, ActorRef, Spawn},
    error::Infallible,
    message::{Context, Message},
    supervision::{RestartPolicy, SupervisionStrategy},
};
use tokio::sync::{Notify, oneshot};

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
        if msg.starts_with("k02 intentional ") {
            INTENTIONAL_PANICS.fetch_add(1, Ordering::Relaxed);
        } else {
            prev(info);
        }
    }));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RuntimeKind {
    CurrentThread,
    MultiThread2,
}

impl RuntimeKind {
    fn name(self) -> &'static str {
        match self {
            Self::CurrentThread => "current_thread",
            Self::MultiThread2 => "multi_thread_2",
        }
    }

    fn build(self) -> tokio::runtime::Runtime {
        match self {
            Self::CurrentThread => tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("build current_thread runtime"),
            Self::MultiThread2 => tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .expect("build multi_thread(2) runtime"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PolicyKind {
    Permanent,
    Transient,
}

impl PolicyKind {
    fn name(self) -> &'static str {
        match self {
            Self::Permanent => "Permanent",
            Self::Transient => "Transient",
        }
    }

    fn to_kameo(self) -> RestartPolicy {
        match self {
            Self::Permanent => RestartPolicy::Permanent,
            Self::Transient => RestartPolicy::Transient,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AskMode {
    SendWithWrapper,
    EnqueueWithWrapper,
    SendDirect,
}

impl AskMode {
    fn name(self) -> &'static str {
        match self {
            Self::SendWithWrapper => "send_with_wrapper",
            Self::EnqueueWithWrapper => "enqueue_with_wrapper",
            Self::SendDirect => "send_direct",
        }
    }
}

// ==================== Supervisors ====================

struct RestForOneSupervisor;

impl Actor for RestForOneSupervisor {
    type Args = Self;
    type Error = Infallible;

    fn supervision_strategy() -> SupervisionStrategy {
        SupervisionStrategy::RestForOne
    }

    async fn on_start(state: Self::Args, _actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        Ok(state)
    }
}

struct OneForOneSupervisor;

impl Actor for OneForOneSupervisor {
    type Args = Self;
    type Error = Infallible;

    fn supervision_strategy() -> SupervisionStrategy {
        SupervisionStrategy::OneForOne
    }

    async fn on_start(state: Self::Args, _actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        Ok(state)
    }
}

struct SupPing;

impl Message<SupPing> for RestForOneSupervisor {
    type Reply = ();

    async fn handle(
        &mut self,
        _msg: SupPing,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
    }
}

impl Message<SupPing> for OneForOneSupervisor {
    type Reply = ();

    async fn handle(
        &mut self,
        _msg: SupPing,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
    }
}

// ==================== Shared Messages ====================

struct Ping;

// ==================== Connection Actor ====================

#[derive(Clone)]
struct ConnArgs {
    gen_counter: Arc<AtomicU64>,
}

struct Connection {
    generation: u64,
}

impl Actor for Connection {
    type Args = ConnArgs;
    type Error = Infallible;

    async fn on_start(args: Self::Args, _actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        let generation = args.gen_counter.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(Connection { generation })
    }
}

impl Message<Ping> for Connection {
    type Reply = u64;

    async fn handle(&mut self, _msg: Ping, _ctx: &mut Context<Self, Self::Reply>) -> Self::Reply {
        self.generation
    }
}

// ==================== Session Actor ====================

#[derive(Clone)]
struct SessionArgs {
    gen_counter: Arc<AtomicU64>,
    started_notify: Arc<Notify>,
    first_starter: Arc<AtomicU8>,
    order_log: Arc<Mutex<Vec<&'static str>>>,
    ask_finished_flag: Arc<AtomicBool>,
    ask_sent_at: Arc<Mutex<Option<Instant>>>,
    panic_time: Arc<Mutex<Option<Instant>>>,
    setup_fault_before_panic: Arc<AtomicBool>,
}

struct Session {
    generation: u64,
    args: SessionArgs,
}

impl Actor for Session {
    type Args = SessionArgs;
    type Error = Infallible;

    async fn on_start(args: Self::Args, _actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        let generation = args.gen_counter.fetch_add(1, Ordering::SeqCst) + 1;
        if generation > 1 {
            let _ = args
                .first_starter
                .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst);
        }
        args.started_notify.notify_waiters();
        Ok(Session { generation, args })
    }
}

impl Message<Ping> for Session {
    type Reply = u64;

    async fn handle(&mut self, _msg: Ping, _ctx: &mut Context<Self, Self::Reply>) -> Self::Reply {
        self.generation
    }
}

struct Hold {
    entered_tx: oneshot::Sender<()>,
    release_rx: oneshot::Receiver<()>,
}

impl Message<Hold> for Session {
    type Reply = ();

    async fn handle(&mut self, msg: Hold, _ctx: &mut Context<Self, Self::Reply>) -> Self::Reply {
        let _ = msg.entered_tx.send(());
        let _ = msg.release_rx.await;
    }
}

struct PanicNow {
    reply_timeout_limit: Option<Duration>,
}

impl Message<PanicNow> for Session {
    type Reply = ();

    async fn handle(
        &mut self,
        msg: PanicNow,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        let now = Instant::now();
        *self.args.panic_time.lock().unwrap() = Some(now);
        if self.args.ask_finished_flag.load(Ordering::SeqCst) {
            self.args
                .setup_fault_before_panic
                .store(true, Ordering::SeqCst);
        }
        if let Some(limit) = msg.reply_timeout_limit {
            if let Some(sent_at) = *self.args.ask_sent_at.lock().unwrap() {
                if now.saturating_duration_since(sent_at) >= limit {
                    self.args
                        .setup_fault_before_panic
                        .store(true, Ordering::SeqCst);
                }
            }
        }
        panic!("k02 intentional session panic");
    }
}

struct RecordOrder;

impl Message<RecordOrder> for Session {
    type Reply = ();

    async fn handle(
        &mut self,
        _msg: RecordOrder,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        self.args.order_log.lock().unwrap().push("RecordOrder");
    }
}

struct WorkFromWorker;

impl Message<WorkFromWorker> for Session {
    type Reply = u64;

    async fn handle(
        &mut self,
        _msg: WorkFromWorker,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        self.args.order_log.lock().unwrap().push("WorkFromWorker");
        self.generation
    }
}

// ==================== Worker Actor ====================

#[derive(Clone)]
struct WorkerArgs {
    gen_counter: Arc<AtomicU64>,
    started_notify: Arc<Notify>,
    first_starter: Arc<AtomicU8>,
    session: ActorRef<Session>,
    ask_finished_flag: Arc<AtomicBool>,
    ask_sent_at: Arc<Mutex<Option<Instant>>>,
    ask_outcome: Arc<Mutex<Option<String>>>,
    ask_returned_at: Arc<Mutex<Option<Instant>>>,
}

struct Worker {
    generation: u64,
    args: WorkerArgs,
}

impl Actor for Worker {
    type Args = WorkerArgs;
    type Error = Infallible;

    async fn on_start(args: Self::Args, _actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        let generation = args.gen_counter.fetch_add(1, Ordering::SeqCst) + 1;
        if generation > 1 {
            let _ = args
                .first_starter
                .compare_exchange(0, 2, Ordering::SeqCst, Ordering::SeqCst);
        }
        args.started_notify.notify_waiters();
        Ok(Worker { generation, args })
    }
}

impl Message<Ping> for Worker {
    type Reply = u64;

    async fn handle(&mut self, _msg: Ping, _ctx: &mut Context<Self, Self::Reply>) -> Self::Reply {
        self.generation
    }
}

struct WorkerPanicNow;

impl Message<WorkerPanicNow> for Worker {
    type Reply = ();

    async fn handle(
        &mut self,
        _msg: WorkerPanicNow,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        panic!("k02 intentional worker panic (control)");
    }
}

struct NotifyAfterFirstPending<F> {
    fut: Pin<Box<F>>,
    notify_tx: Option<oneshot::Sender<Instant>>,
    t_sent: Instant,
}

impl<F> NotifyAfterFirstPending<F> {
    fn new(fut: F, notify_tx: oneshot::Sender<Instant>, t_sent: Instant) -> Self {
        Self {
            fut: Box::pin(fut),
            notify_tx: Some(notify_tx),
            t_sent,
        }
    }
}

impl<F: Future> Future for NotifyAfterFirstPending<F> {
    type Output = F::Output;

    fn poll(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Self::Output> {
        match self.fut.as_mut().poll(cx) {
            Poll::Ready(out) => {
                if let Some(tx) = self.notify_tx.take() {
                    let _ = tx.send(self.t_sent);
                }
                Poll::Ready(out)
            }
            Poll::Pending => {
                if let Some(tx) = self.notify_tx.take() {
                    let _ = tx.send(self.t_sent);
                }
                Poll::Pending
            }
        }
    }
}

struct AskSession {
    reply_timeout: Option<Duration>,
    mode: AskMode,
    awaiting_tx: oneshot::Sender<Instant>,
}

impl Message<AskSession> for Worker {
    type Reply = ();

    async fn handle(
        &mut self,
        msg: AskSession,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        let t_sent = Instant::now();
        *self.args.ask_sent_at.lock().unwrap() = Some(t_sent);

        let outcome_str = match msg.mode {
            AskMode::SendWithWrapper => match msg.reply_timeout {
                Some(dur) => {
                    let fut = self
                        .args
                        .session
                        .ask(WorkFromWorker)
                        .reply_timeout(dur)
                        .send();
                    format_ask_res(NotifyAfterFirstPending::new(fut, msg.awaiting_tx, t_sent).await)
                }
                None => {
                    let fut = self.args.session.ask(WorkFromWorker).send();
                    format_ask_res(NotifyAfterFirstPending::new(fut, msg.awaiting_tx, t_sent).await)
                }
            },
            AskMode::EnqueueWithWrapper => match msg.reply_timeout {
                Some(dur) => match self
                    .args
                    .session
                    .ask(WorkFromWorker)
                    .reply_timeout(dur)
                    .enqueue()
                    .await
                {
                    Ok(pending) => format_ask_res(
                        NotifyAfterFirstPending::new(pending, msg.awaiting_tx, t_sent).await,
                    ),
                    Err(e) => {
                        let _ = msg.awaiting_tx.send(t_sent);
                        format!("EnqueueErr({e:?})")
                    }
                },
                None => match self.args.session.ask(WorkFromWorker).enqueue().await {
                    Ok(pending) => format_ask_res(
                        NotifyAfterFirstPending::new(pending, msg.awaiting_tx, t_sent).await,
                    ),
                    Err(e) => {
                        let _ = msg.awaiting_tx.send(t_sent);
                        format!("EnqueueErr({e:?})")
                    }
                },
            },
            AskMode::SendDirect => {
                let _ = msg.awaiting_tx.send(t_sent);
                match msg.reply_timeout {
                    Some(dur) => format_ask_res(
                        self.args
                            .session
                            .ask(WorkFromWorker)
                            .reply_timeout(dur)
                            .send()
                            .await,
                    ),
                    None => format_ask_res(self.args.session.ask(WorkFromWorker).send().await),
                }
            }
        };

        self.args.ask_finished_flag.store(true, Ordering::SeqCst);
        *self.args.ask_returned_at.lock().unwrap() = Some(Instant::now());
        *self.args.ask_outcome.lock().unwrap() = Some(outcome_str);
    }
}

fn format_ask_res<E: std::fmt::Debug>(res: Result<u64, E>) -> String {
    match res {
        Ok(g) => format!("Ok(gen={g})"),
        Err(e) => format!("Err({e:?})"),
    }
}

// ==================== Helper Functions ====================

async fn wait_gen_and_ping<A>(
    actor: ActorRef<A>,
    gen_counter: Arc<AtomicU64>,
    started_notify: Arc<Notify>,
    target_gen: u64,
) -> u64
where
    A: Actor + Message<Ping, Reply = u64>,
{
    loop {
        let notified = started_notify.notified();
        if gen_counter.load(Ordering::SeqCst) >= target_gen {
            match tokio::time::timeout(Duration::from_millis(200), actor.ask(Ping).send()).await {
                Ok(Ok(reply_gen)) if reply_gen >= target_gen => return reply_gen,
                _ => {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                    continue;
                }
            }
        }
        notified.await;
    }
}

async fn probe_child_ping<A>(actor: &ActorRef<A>, timeout: Duration) -> String
where
    A: Actor + Message<Ping, Reply = u64>,
{
    match tokio::time::timeout(timeout, actor.ask(Ping).send()).await {
        Ok(Ok(g)) => format!("Ok({g})"),
        Ok(Err(e)) => format!("Err({e:?})"),
        Err(_) => "Timeout".to_string(),
    }
}

async fn probe_sup_ping(sup: &ActorRef<RestForOneSupervisor>, timeout: Duration) -> bool {
    matches!(
        tokio::time::timeout(timeout, sup.ask(SupPing).send()).await,
        Ok(Ok(()))
    )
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

fn stats_u64(mut vals: Vec<u64>) -> Option<(u64, f64, u64)> {
    if vals.is_empty() {
        return None;
    }
    vals.sort_unstable();
    let n = vals.len();
    let min = vals[0];
    let max = vals[n - 1];
    let median = if n % 2 == 1 {
        vals[n / 2] as f64
    } else {
        (vals[n / 2 - 1] as f64 + vals[n / 2] as f64) / 2.0
    };
    Some((min, median, max))
}

fn dur_ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

// ==================== Part A & B Single Execution ====================

struct BusyExecResult {
    both_answered_new_gen: bool,
    ask_to_both_ms: Option<f64>,
    release_to_both_ms: Option<f64>,
    conn_answered: bool,
    conn_gen_reply: String,
    conn_gen_counter: u64,
    sup_answered: bool,
    sess_gen_counter: u64,
    work_gen_counter: u64,
    sess_ping_after: String,
    work_ping_after: String,
    worker_ask_outcome: String,
    worker_ask_elapsed_ms: Option<f64>,
    panic_after_ask_ms: Option<f64>,
    setup_fault: bool,
}

fn run_busy_execution(
    rt_kind: RuntimeKind,
    policy: RestartPolicy,
    reply_timeout: Option<Duration>,
    watch_window: Duration,
    window_from_ask: bool,
    ask_mode: AskMode,
    pre_release_delay: Option<Duration>,
    no_panic_control: bool,
) -> BusyExecResult {
    let rt = rt_kind.build();
    let result = rt.block_on(async move {
        let sup = RestForOneSupervisor::spawn(RestForOneSupervisor);
        let conn_gen = Arc::new(AtomicU64::new(0));
        let sess_gen = Arc::new(AtomicU64::new(0));
        let work_gen = Arc::new(AtomicU64::new(0));
        let sess_notify = Arc::new(Notify::new());
        let work_notify = Arc::new(Notify::new());
        let first_starter = Arc::new(AtomicU8::new(0));
        let order_log = Arc::new(Mutex::new(Vec::new()));
        let ask_finished_flag = Arc::new(AtomicBool::new(false));
        let ask_sent_at = Arc::new(Mutex::new(None));
        let panic_time = Arc::new(Mutex::new(None));
        let setup_fault_before_panic = Arc::new(AtomicBool::new(false));
        let ask_outcome = Arc::new(Mutex::new(None));
        let ask_returned_at = Arc::new(Mutex::new(None));

        let limit_restarts = 10_000;
        let limit_window = Duration::from_secs(600);

        let conn = Connection::supervise(
            &sup,
            ConnArgs {
                gen_counter: Arc::clone(&conn_gen),
            },
        )
        .restart_policy(policy)
        .restart_limit(limit_restarts, limit_window)
        .spawn()
        .await;

        let sess = Session::supervise(
            &sup,
            SessionArgs {
                gen_counter: Arc::clone(&sess_gen),
                started_notify: Arc::clone(&sess_notify),
                first_starter: Arc::clone(&first_starter),
                order_log: Arc::clone(&order_log),
                ask_finished_flag: Arc::clone(&ask_finished_flag),
                ask_sent_at: Arc::clone(&ask_sent_at),
                panic_time: Arc::clone(&panic_time),
                setup_fault_before_panic: Arc::clone(&setup_fault_before_panic),
            },
        )
        .restart_policy(policy)
        .restart_limit(limit_restarts, limit_window)
        .spawn()
        .await;

        let work = Worker::supervise(
            &sup,
            WorkerArgs {
                gen_counter: Arc::clone(&work_gen),
                started_notify: Arc::clone(&work_notify),
                first_starter: Arc::clone(&first_starter),
                session: sess.clone(),
                ask_finished_flag: Arc::clone(&ask_finished_flag),
                ask_sent_at: Arc::clone(&ask_sent_at),
                ask_outcome: Arc::clone(&ask_outcome),
                ask_returned_at: Arc::clone(&ask_returned_at),
            },
        )
        .restart_policy(policy)
        .restart_limit(limit_restarts, limit_window)
        .spawn()
        .await;

        // Verify initial generation 1 on all actors.
        sup.ask(SupPing).send().await.expect("initial sup ping");
        assert_eq!(conn.ask(Ping).send().await.expect("initial conn ping"), 1);
        assert_eq!(sess.ask(Ping).send().await.expect("initial sess ping"), 1);
        assert_eq!(work.ask(Ping).send().await.expect("initial work ping"), 1);

        // Step 1: Hold Session in an earlier message.
        let (entered_tx, entered_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        sess.tell(Hold {
            entered_tx,
            release_rx,
        })
        .send()
        .await
        .expect("tell Hold");
        entered_rx.await.expect("Session entered Hold");

        // Step 2: Queue PanicNow (or RecordOrder in control) first in Session's mailbox.
        if no_panic_control {
            sess.tell(RecordOrder)
                .send()
                .await
                .expect("tell RecordOrder");
        } else {
            sess.tell(PanicNow {
                reply_timeout_limit: reply_timeout,
            })
            .send()
            .await
            .expect("tell PanicNow");
        }

        // Step 3: Tell Worker to send ask to Session; await confirmation it is queued & awaiting.
        let (awaiting_tx, awaiting_rx) = oneshot::channel();
        work.tell(AskSession {
            reply_timeout,
            mode: ask_mode,
            awaiting_tx,
        })
        .send()
        .await
        .expect("tell AskSession");

        let t_ask_sent = awaiting_rx.await.expect("Worker awaiting ask reply");

        if matches!(ask_mode, AskMode::SendDirect) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        if let Some(delay) = pre_release_delay {
            tokio::time::sleep(delay).await;
        }

        // Step 4: Release Session.
        let t_release = Instant::now();
        let _ = release_tx.send(());

        // Step 5: Watch for both Session and Worker to answer as gen >= 2 within window.
        let deadline_std = if window_from_ask {
            t_ask_sent + watch_window
        } else {
            t_release + watch_window
        };
        let deadline = tokio::time::Instant::from_std(deadline_std);

        let watch_fut = async {
            let s_fut = wait_gen_and_ping(
                sess.clone(),
                Arc::clone(&sess_gen),
                Arc::clone(&sess_notify),
                2,
            );
            let w_fut = wait_gen_and_ping(
                work.clone(),
                Arc::clone(&work_gen),
                Arc::clone(&work_notify),
                2,
            );
            tokio::join!(s_fut, w_fut)
        };

        let (both_answered_new_gen, t_both, sess_ping_after, work_ping_after) =
            match tokio::time::timeout_at(deadline, watch_fut).await {
                Ok((sg, wg)) => (
                    true,
                    Some(Instant::now()),
                    format!("Ok({sg})"),
                    format!("Ok({wg})"),
                ),
                Err(_) => {
                    let sp = probe_child_ping(&sess, Duration::from_millis(200)).await;
                    let wp = probe_child_ping(&work, Duration::from_millis(200)).await;
                    (false, None, sp, wp)
                }
            };

        // Step 6: Probe Connection and Supervisor liveness.
        let conn_ping = probe_child_ping(&conn, Duration::from_millis(500)).await;
        let conn_answered = conn_ping.starts_with("Ok(");
        let sup_answered = probe_sup_ping(&sup, Duration::from_millis(500)).await;

        let ask_outcome_str = ask_outcome
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| "StillBlocked".to_string());
        let worker_ask_elapsed_ms = ask_returned_at
            .lock()
            .unwrap()
            .map(|t| dur_ms(t.saturating_duration_since(t_ask_sent)));
        let panic_after_ask_ms = panic_time
            .lock()
            .unwrap()
            .map(|t| dur_ms(t.saturating_duration_since(t_ask_sent)));
        let setup_fault = setup_fault_before_panic.load(Ordering::SeqCst);

        let ask_to_both_ms = t_both.map(|t| dur_ms(t.saturating_duration_since(t_ask_sent)));
        let release_to_both_ms = t_both.map(|t| dur_ms(t.saturating_duration_since(t_release)));

        if no_panic_control {
            let log = order_log.lock().unwrap().clone();
            println!("  [control-order-check] session_message_order={log:?}");
        }

        // Clean up actors before runtime shutdown.
        work.kill();
        sess.kill();
        conn.kill();
        sup.kill();

        BusyExecResult {
            both_answered_new_gen,
            ask_to_both_ms,
            release_to_both_ms,
            conn_answered,
            conn_gen_reply: conn_ping,
            conn_gen_counter: conn_gen.load(Ordering::SeqCst),
            sup_answered,
            sess_gen_counter: sess_gen.load(Ordering::SeqCst),
            work_gen_counter: work_gen.load(Ordering::SeqCst),
            sess_ping_after,
            work_ping_after,
            worker_ask_outcome: ask_outcome_str,
            worker_ask_elapsed_ms,
            panic_after_ask_ms,
            setup_fault,
        }
    });
    rt.shutdown_timeout(Duration::from_millis(500));
    result
}

fn summarize_busy_combo(label: &str, results: &[BusyExecResult]) {
    let total = results.len();
    let setup_faults = results.iter().filter(|r| r.setup_fault).count();
    let valid: Vec<&BusyExecResult> = results.iter().filter(|r| !r.setup_fault).collect();
    let valid_n = valid.len();
    let both_ok = valid.iter().filter(|r| r.both_answered_new_gen).count();
    let conn_ok = valid.iter().filter(|r| r.conn_answered).count();
    let sup_ok = valid.iter().filter(|r| r.sup_answered).count();
    let conn_restarted = valid.iter().filter(|r| r.conn_gen_counter > 1).count();
    let sess_restarted = valid.iter().filter(|r| r.sess_gen_counter >= 2).count();
    let work_restarted = valid.iter().filter(|r| r.work_gen_counter >= 2).count();

    let ask_times: Vec<f64> = valid.iter().filter_map(|r| r.ask_to_both_ms).collect();
    let rel_times: Vec<f64> = valid.iter().filter_map(|r| r.release_to_both_ms).collect();

    let ask_str = match stats_f64(ask_times) {
        Some((mn, md, mx)) => format!("min={mn:.3} median={md:.3} max={mx:.3}"),
        None => "N/A".to_string(),
    };
    let rel_str = match stats_f64(rel_times) {
        Some((mn, md, mx)) => format!("min={mn:.3} median={md:.3} max={mx:.3}"),
        None => "N/A".to_string(),
    };

    let mut outcome_tally: BTreeMap<String, usize> = BTreeMap::new();
    let mut sess_ping_tally: BTreeMap<String, usize> = BTreeMap::new();
    let mut work_ping_tally: BTreeMap<String, usize> = BTreeMap::new();
    for r in &valid {
        *outcome_tally
            .entry(r.worker_ask_outcome.clone())
            .or_insert(0) += 1;
        *sess_ping_tally.entry(r.sess_ping_after.clone()).or_insert(0) += 1;
        *work_ping_tally.entry(r.work_ping_after.clone()).or_insert(0) += 1;
    }

    println!(
        "SUMMARY {label}: both_new_gen={both_ok}/{valid_n} (total={total}, setup_faults={setup_faults}) | ask_to_both_ms=[{ask_str}] | release_to_both_ms=[{rel_str}] | conn_answered={conn_ok}/{valid_n} (conn_restarted={conn_restarted}/{valid_n}) | sup_answered={sup_ok}/{valid_n} | sess_gen>=2={sess_restarted}/{valid_n} | work_gen>=2={work_restarted}/{valid_n}"
    );
    println!(
        "DIAG {label}: sess_ping_after={sess_ping_tally:?} | work_ping_after={work_ping_tally:?} | worker_ask_outcome={outcome_tally:?}"
    );
    let _ = io::stdout().flush();
}

// ==================== Controls ====================

fn run_controls() {
    println!("=== k02 CONTROLS ===");

    // Control 1: Absent (no-panic & mailbox ordering)
    println!("--- Control 1: No-panic & mailbox ordering (5 execs, multi_thread_2, Permanent) ---");
    let mut c1 = Vec::new();
    for i in 1..=5 {
        let r = run_busy_execution(
            RuntimeKind::MultiThread2,
            RestartPolicy::Permanent,
            None,
            Duration::from_millis(200),
            false,
            AskMode::SendWithWrapper,
            None,
            true,
        );
        println!(
            "  ctrl1 exec={i}: both_new_gen={} sess_gen={} work_gen={} conn_gen={} worker_ask={} sup={}",
            r.both_answered_new_gen,
            r.sess_gen_counter,
            r.work_gen_counter,
            r.conn_gen_counter,
            r.worker_ask_outcome,
            r.sup_answered
        );
        c1.push(r);
    }
    summarize_busy_combo("CTRL1_NO_PANIC", &c1);

    // Control 2: Present non-recovery (RestartPolicy::Never)
    println!("--- Control 2: RestartPolicy::Never non-recovery (5 execs, multi_thread_2) ---");
    let mut c2 = Vec::new();
    for i in 1..=5 {
        let r = run_busy_execution(
            RuntimeKind::MultiThread2,
            RestartPolicy::Never,
            None,
            Duration::from_millis(650),
            false,
            AskMode::SendWithWrapper,
            None,
            false,
        );
        println!(
            "  ctrl2 exec={i}: both_new_gen={} sess_gen={} work_gen={} conn={} sup={} worker_ask={}",
            r.both_answered_new_gen,
            r.sess_gen_counter,
            r.work_gen_counter,
            r.conn_gen_reply,
            r.sup_answered,
            r.worker_ask_outcome
        );
        c2.push(r);
    }
    summarize_busy_combo("CTRL2_POLICY_NEVER", &c2);

    // Control 3: Present recovery & timing (OneForOne + Permanent, panic Session then 100ms later panic Worker)
    println!("--- Control 3: OneForOne + 100ms delayed Worker panic (5 execs, multi_thread_2) ---");
    let mut c3_times = Vec::new();
    let mut c3_ok = 0usize;
    for i in 1..=5 {
        let rt = RuntimeKind::MultiThread2.build();
        let (ok, ms, conn_ok, sup_ok) = rt.block_on(async move {
            let sup = OneForOneSupervisor::spawn(OneForOneSupervisor);
            let conn_gen = Arc::new(AtomicU64::new(0));
            let sess_gen = Arc::new(AtomicU64::new(0));
            let work_gen = Arc::new(AtomicU64::new(0));
            let sess_notify = Arc::new(Notify::new());
            let work_notify = Arc::new(Notify::new());
            let first_starter = Arc::new(AtomicU8::new(0));
            let conn = Connection::supervise(
                &sup,
                ConnArgs {
                    gen_counter: Arc::clone(&conn_gen),
                },
            )
            .restart_policy(RestartPolicy::Permanent)
            .restart_limit(1000, Duration::from_secs(60))
            .spawn()
            .await;
            let sess = Session::supervise(
                &sup,
                SessionArgs {
                    gen_counter: Arc::clone(&sess_gen),
                    started_notify: Arc::clone(&sess_notify),
                    first_starter: Arc::clone(&first_starter),
                    order_log: Arc::new(Mutex::new(Vec::new())),
                    ask_finished_flag: Arc::new(AtomicBool::new(false)),
                    ask_sent_at: Arc::new(Mutex::new(None)),
                    panic_time: Arc::new(Mutex::new(None)),
                    setup_fault_before_panic: Arc::new(AtomicBool::new(false)),
                },
            )
            .restart_policy(RestartPolicy::Permanent)
            .restart_limit(1000, Duration::from_secs(60))
            .spawn()
            .await;
            let work = Worker::supervise(
                &sup,
                WorkerArgs {
                    gen_counter: Arc::clone(&work_gen),
                    started_notify: Arc::clone(&work_notify),
                    first_starter: Arc::clone(&first_starter),
                    session: sess.clone(),
                    ask_finished_flag: Arc::new(AtomicBool::new(false)),
                    ask_sent_at: Arc::new(Mutex::new(None)),
                    ask_outcome: Arc::new(Mutex::new(None)),
                    ask_returned_at: Arc::new(Mutex::new(None)),
                },
            )
            .restart_policy(RestartPolicy::Permanent)
            .restart_limit(1000, Duration::from_secs(60))
            .spawn()
            .await;

            assert_eq!(conn.ask(Ping).send().await.unwrap(), 1);
            assert_eq!(sess.ask(Ping).send().await.unwrap(), 1);
            assert_eq!(work.ask(Ping).send().await.unwrap(), 1);

            let t0 = Instant::now();
            sess.tell(PanicNow {
                reply_timeout_limit: None,
            })
            .send()
            .await
            .unwrap();
            let work_clone = work.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(100)).await;
                let _ = work_clone.tell(WorkerPanicNow).send().await;
            });

            let res = tokio::time::timeout(Duration::from_millis(1000), async {
                let s_fut = wait_gen_and_ping(
                    sess.clone(),
                    Arc::clone(&sess_gen),
                    Arc::clone(&sess_notify),
                    2,
                );
                let w_fut = wait_gen_and_ping(
                    work.clone(),
                    Arc::clone(&work_gen),
                    Arc::clone(&work_notify),
                    2,
                );
                tokio::join!(s_fut, w_fut)
            })
            .await;
            let elapsed = dur_ms(t0.elapsed());
            let conn_ok = conn.ask(Ping).send().await.is_ok();
            let sup_ok = sup.ask(SupPing).send().await.is_ok();
            work.kill();
            sess.kill();
            conn.kill();
            sup.kill();
            (res.is_ok(), elapsed, conn_ok, sup_ok)
        });
        rt.shutdown_timeout(Duration::from_millis(500));
        if ok {
            c3_ok += 1;
            c3_times.push(ms);
        }
        println!("  ctrl3 exec={i}: both_new_gen={ok} elapsed_ms={ms:.3} conn_ok={conn_ok} sup_ok={sup_ok}");
    }
    let (mn, md, mx) = stats_f64(c3_times).unwrap_or((0.0, 0.0, 0.0));
    println!(
        "SUMMARY CTRL3_ONE_FOR_ONE_DELAYED: both_new_gen={c3_ok}/5 | elapsed_ms=[min={mn:.3} median={md:.3} max={mx:.3}]"
    );

    // Control 4: Part B setup-fault detector (300ms hold before release with 250ms reply_timeout)
    println!("--- Control 4: Part B setup-fault detector (300ms delay > 250ms timeout, 5 execs) ---");
    let mut c4 = Vec::new();
    for i in 1..=5 {
        let r = run_busy_execution(
            RuntimeKind::MultiThread2,
            RestartPolicy::Permanent,
            Some(Duration::from_millis(250)),
            Duration::from_millis(1000),
            true,
            AskMode::SendWithWrapper,
            Some(Duration::from_millis(300)),
            false,
        );
        println!(
            "  ctrl4 exec={i}: setup_fault={} panic_after_ask_ms={:?} worker_ask={} ask_elapsed_ms={:?}",
            r.setup_fault, r.panic_after_ask_ms, r.worker_ask_outcome, r.worker_ask_elapsed_ms
        );
        c4.push(r);
    }
    let c4_faults = c4.iter().filter(|r| r.setup_fault).count();
    println!("SUMMARY CTRL4_SETUP_FAULT_DETECTOR: setup_faults={c4_faults}/5");

    // Control 5: Part C directional ordering detector (Session 50ms before Worker, and Worker 50ms before Session)
    println!("--- Control 5: Directional first_starter detector (5 Session-first + 5 Worker-first) ---");
    let mut sess_first_hits = 0usize;
    let mut work_first_hits = 0usize;
    for session_leads in [true, false] {
        for i in 1..=5 {
            let rt = RuntimeKind::MultiThread2.build();
            let winner = rt.block_on(async move {
                let sup = OneForOneSupervisor::spawn(OneForOneSupervisor);
                let sess_gen = Arc::new(AtomicU64::new(0));
                let work_gen = Arc::new(AtomicU64::new(0));
                let sess_notify = Arc::new(Notify::new());
                let work_notify = Arc::new(Notify::new());
                let first_starter = Arc::new(AtomicU8::new(0));
                let sess = Session::supervise(
                    &sup,
                    SessionArgs {
                        gen_counter: Arc::clone(&sess_gen),
                        started_notify: Arc::clone(&sess_notify),
                        first_starter: Arc::clone(&first_starter),
                        order_log: Arc::new(Mutex::new(Vec::new())),
                        ask_finished_flag: Arc::new(AtomicBool::new(false)),
                        ask_sent_at: Arc::new(Mutex::new(None)),
                        panic_time: Arc::new(Mutex::new(None)),
                        setup_fault_before_panic: Arc::new(AtomicBool::new(false)),
                    },
                )
                .restart_policy(RestartPolicy::Permanent)
                .restart_limit(1000, Duration::from_secs(60))
                .spawn()
                .await;
                let work = Worker::supervise(
                    &sup,
                    WorkerArgs {
                        gen_counter: Arc::clone(&work_gen),
                        started_notify: Arc::clone(&work_notify),
                        first_starter: Arc::clone(&first_starter),
                        session: sess.clone(),
                        ask_finished_flag: Arc::new(AtomicBool::new(false)),
                        ask_sent_at: Arc::new(Mutex::new(None)),
                        ask_outcome: Arc::new(Mutex::new(None)),
                        ask_returned_at: Arc::new(Mutex::new(None)),
                    },
                )
                .restart_policy(RestartPolicy::Permanent)
                .restart_limit(1000, Duration::from_secs(60))
                .spawn()
                .await;
                assert_eq!(sess.ask(Ping).send().await.unwrap(), 1);
                assert_eq!(work.ask(Ping).send().await.unwrap(), 1);
                first_starter.store(0, Ordering::SeqCst);

                if session_leads {
                    sess.tell(PanicNow {
                        reply_timeout_limit: None,
                    })
                    .send()
                    .await
                    .unwrap();
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    work.tell(WorkerPanicNow).send().await.unwrap();
                } else {
                    work.tell(WorkerPanicNow).send().await.unwrap();
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    sess.tell(PanicNow {
                        reply_timeout_limit: None,
                    })
                    .send()
                    .await
                    .unwrap();
                }

                let _ = tokio::time::timeout(Duration::from_secs(2), async {
                    let s_fut = wait_gen_and_ping(
                        sess.clone(),
                        Arc::clone(&sess_gen),
                        Arc::clone(&sess_notify),
                        2,
                    );
                    let w_fut = wait_gen_and_ping(
                        work.clone(),
                        Arc::clone(&work_gen),
                        Arc::clone(&work_notify),
                        2,
                    );
                    tokio::join!(s_fut, w_fut)
                })
                .await
                .expect("ctrl5 restart");
                let w = first_starter.load(Ordering::SeqCst);
                work.kill();
                sess.kill();
                sup.kill();
                w
            });
            rt.shutdown_timeout(Duration::from_millis(500));
            if session_leads && winner == 1 {
                sess_first_hits += 1;
            }
            if !session_leads && winner == 2 {
                work_first_hits += 1;
            }
            println!(
                "  ctrl5 session_leads={session_leads} exec={i}: first_starter={winner} (1=Session,2=Worker)"
            );
        }
    }
    println!(
        "SUMMARY CTRL5_ORDER_DETECTOR: session_leads_recorded_session={sess_first_hits}/5 | worker_leads_recorded_worker={work_first_hits}/5"
    );
    let _ = io::stdout().flush();
}

// ==================== Part A ====================

fn run_part_a() {
    println!("=== k02 PART A: Worker busy with Session (no reply_timeout) ===");
    let combos = [
        (PolicyKind::Permanent, RuntimeKind::CurrentThread),
        (PolicyKind::Permanent, RuntimeKind::MultiThread2),
        (PolicyKind::Transient, RuntimeKind::CurrentThread),
        (PolicyKind::Transient, RuntimeKind::MultiThread2),
    ];

    for (policy, rt_kind) in combos {
        let label = format!("PART_A_{}_{}", policy.name(), rt_kind.name());
        println!("--- {label} (30x 650ms + 1x 60500ms) ---");
        let mut results = Vec::with_capacity(31);
        for i in 1..=31 {
            let is_long = i == 31;
            let window = if is_long {
                Duration::from_millis(60_500)
            } else {
                Duration::from_millis(650)
            };
            let r = run_busy_execution(
                rt_kind,
                policy.to_kameo(),
                None,
                window,
                false,
                AskMode::SendWithWrapper,
                None,
                false,
            );
            println!(
                "  {label} exec={i:02} window_ms={} both_new_gen={} ask_to_both_ms={:?} rel_to_both_ms={:?} conn={} (gen={}) sup={} sess_gen={} sess_after={} work_gen={} work_after={} worker_ask={}",
                window.as_millis(),
                r.both_answered_new_gen,
                r.ask_to_both_ms.map(|x| format!("{x:.3}")),
                r.release_to_both_ms.map(|x| format!("{x:.3}")),
                r.conn_gen_reply,
                r.conn_gen_counter,
                r.sup_answered,
                r.sess_gen_counter,
                r.sess_ping_after,
                r.work_gen_counter,
                r.work_ping_after,
                r.worker_ask_outcome
            );
            let _ = io::stdout().flush();
            results.push(r);
        }
        summarize_busy_combo(&label, &results);
    }
}

// ==================== Part B ====================

fn run_part_b() {
    println!("=== k02 PART B: Worker busy with Session (reply_timeout = 250ms) ===");
    let combos = [
        (PolicyKind::Permanent, RuntimeKind::CurrentThread),
        (PolicyKind::Permanent, RuntimeKind::MultiThread2),
        (PolicyKind::Transient, RuntimeKind::CurrentThread),
        (PolicyKind::Transient, RuntimeKind::MultiThread2),
    ];

    for (policy, rt_kind) in combos {
        let label = format!("PART_B_{}_{}", policy.name(), rt_kind.name());
        println!("--- {label} (30 execs, 5000ms window from ask) ---");
        let mut results = Vec::with_capacity(30);
        for i in 1..=30 {
            let r = run_busy_execution(
                rt_kind,
                policy.to_kameo(),
                Some(Duration::from_millis(250)),
                Duration::from_millis(5_000),
                true,
                AskMode::SendWithWrapper,
                None,
                false,
            );
            println!(
                "  {label} exec={i:02} fault={} panic_after_ask_ms={:?} both_new_gen={} ask_to_both_ms={:?} rel_to_both_ms={:?} conn={} (gen={}) sup={} sess_gen={} sess_after={} work_gen={} work_after={} worker_ask={} ask_elapsed_ms={:?}",
                r.setup_fault,
                r.panic_after_ask_ms.map(|x| format!("{x:.3}")),
                r.both_answered_new_gen,
                r.ask_to_both_ms.map(|x| format!("{x:.3}")),
                r.release_to_both_ms.map(|x| format!("{x:.3}")),
                r.conn_gen_reply,
                r.conn_gen_counter,
                r.sup_answered,
                r.sess_gen_counter,
                r.sess_ping_after,
                r.work_gen_counter,
                r.work_ping_after,
                r.worker_ask_outcome,
                r.worker_ask_elapsed_ms.map(|x| format!("{x:.3}")),
            );
            let _ = io::stdout().flush();
            results.push(r);
        }
        summarize_busy_combo(&label, &results);
    }
}

// ==================== Part C ====================

fn run_part_c() {
    println!("=== k02 PART C: Worker idle (40 panics/run x 30 runs x 2 runtimes, Permanent) ===");
    let runtimes = [RuntimeKind::CurrentThread, RuntimeKind::MultiThread2];
    let runs_per_rt = 30usize;
    let panics_per_run = 40u64;

    for rt_kind in runtimes {
        let label = format!("PART_C_{}", rt_kind.name());
        println!("--- {label} ---");
        let mut worker_first_per_run: Vec<u64> = Vec::with_capacity(runs_per_rt);
        let mut pooled_worker_first = 0u64;
        let mut pooled_session_first = 0u64;
        let mut pooled_unknown = 0u64;
        let mut pooled_panics = 0u64;
        let mut total_conn_restarts = 0u64;
        let mut extra_restarts = 0u64;
        let mut timeouts = 0u64;

        for run_idx in 1..=runs_per_rt {
            let rt = rt_kind.build();
            let (wf, sf, unk, conn_restarts, extras, timed_out) = rt.block_on(async move {
                let sup = RestForOneSupervisor::spawn(RestForOneSupervisor);
                let conn_gen = Arc::new(AtomicU64::new(0));
                let sess_gen = Arc::new(AtomicU64::new(0));
                let work_gen = Arc::new(AtomicU64::new(0));
                let sess_notify = Arc::new(Notify::new());
                let work_notify = Arc::new(Notify::new());
                let first_starter = Arc::new(AtomicU8::new(0));

                let conn = Connection::supervise(
                    &sup,
                    ConnArgs {
                        gen_counter: Arc::clone(&conn_gen),
                    },
                )
                .restart_policy(RestartPolicy::Permanent)
                .restart_limit(10_000, Duration::from_secs(600))
                .spawn()
                .await;

                let sess = Session::supervise(
                    &sup,
                    SessionArgs {
                        gen_counter: Arc::clone(&sess_gen),
                        started_notify: Arc::clone(&sess_notify),
                        first_starter: Arc::clone(&first_starter),
                        order_log: Arc::new(Mutex::new(Vec::new())),
                        ask_finished_flag: Arc::new(AtomicBool::new(false)),
                        ask_sent_at: Arc::new(Mutex::new(None)),
                        panic_time: Arc::new(Mutex::new(None)),
                        setup_fault_before_panic: Arc::new(AtomicBool::new(false)),
                    },
                )
                .restart_policy(RestartPolicy::Permanent)
                .restart_limit(10_000, Duration::from_secs(600))
                .spawn()
                .await;

                let work = Worker::supervise(
                    &sup,
                    WorkerArgs {
                        gen_counter: Arc::clone(&work_gen),
                        started_notify: Arc::clone(&work_notify),
                        first_starter: Arc::clone(&first_starter),
                        session: sess.clone(),
                        ask_finished_flag: Arc::new(AtomicBool::new(false)),
                        ask_sent_at: Arc::new(Mutex::new(None)),
                        ask_outcome: Arc::new(Mutex::new(None)),
                        ask_returned_at: Arc::new(Mutex::new(None)),
                    },
                )
                .restart_policy(RestartPolicy::Permanent)
                .restart_limit(10_000, Duration::from_secs(600))
                .spawn()
                .await;

                assert_eq!(conn.ask(Ping).send().await.expect("c conn ping"), 1);
                assert_eq!(sess.ask(Ping).send().await.expect("c sess ping"), 1);
                assert_eq!(work.ask(Ping).send().await.expect("c work ping"), 1);

                let mut wf = 0u64;
                let mut sf = 0u64;
                let mut unk = 0u64;
                let mut extras = 0u64;
                let mut timed_out = 0u64;

                let mut expected_sess = 1u64;
                let mut expected_work = 1u64;

                for _p in 1..=panics_per_run {
                    first_starter.store(0, Ordering::SeqCst);
                    expected_sess += 1;
                    expected_work += 1;
                    sess.tell(PanicNow {
                        reply_timeout_limit: None,
                    })
                    .send()
                    .await
                    .expect("c tell PanicNow");

                    let wait_res = tokio::time::timeout(Duration::from_secs(5), async {
                        let s_fut = wait_gen_and_ping(
                            sess.clone(),
                            Arc::clone(&sess_gen),
                            Arc::clone(&sess_notify),
                            expected_sess,
                        );
                        let w_fut = wait_gen_and_ping(
                            work.clone(),
                            Arc::clone(&work_gen),
                            Arc::clone(&work_notify),
                            expected_work,
                        );
                        tokio::join!(s_fut, w_fut)
                    })
                    .await;

                    match wait_res {
                        Ok((sg, wg)) => {
                            if sg > expected_sess {
                                extras += sg - expected_sess;
                                expected_sess = sg;
                            }
                            if wg > expected_work {
                                extras += wg - expected_work;
                                expected_work = wg;
                            }
                            match first_starter.load(Ordering::SeqCst) {
                                1 => sf += 1,
                                2 => wf += 1,
                                _ => unk += 1,
                            }
                        }
                        Err(_) => {
                            timed_out += 1;
                            break;
                        }
                    }
                }

                let conn_reply_gen = conn.ask(Ping).send().await.unwrap_or(0);
                let conn_counter = conn_gen.load(Ordering::SeqCst);
                let conn_restarts = conn_counter.saturating_sub(1);
                assert_eq!(conn_reply_gen, conn_counter);

                work.kill();
                sess.kill();
                conn.kill();
                sup.kill();
                (wf, sf, unk, conn_restarts, extras, timed_out)
            });
            rt.shutdown_timeout(Duration::from_millis(500));

            worker_first_per_run.push(wf);
            pooled_worker_first += wf;
            pooled_session_first += sf;
            pooled_unknown += unk;
            pooled_panics += wf + sf + unk;
            total_conn_restarts += conn_restarts;
            extra_restarts += extras;
            timeouts += timed_out;

            println!(
                "  {label} run={run_idx:02}: worker_first={wf}/{panics_per_run} session_first={sf} unknown={unk} conn_restarts={conn_restarts} extra_restarts={extras} timeouts={timed_out}"
            );
            let _ = io::stdout().flush();
        }

        let (mn, md, mx) = stats_u64(worker_first_per_run).unwrap_or((0, 0.0, 0));
        let pct = if pooled_panics > 0 {
            100.0 * (pooled_worker_first as f64) / (pooled_panics as f64)
        } else {
            0.0
        };
        println!(
            "SUMMARY {label}: worker_first_per_run=[min={mn} median={md:.3} max={mx}] | pooled_worker_first={pooled_worker_first}/{pooled_panics} ({pct:.2}%) | pooled_session_first={pooled_session_first}/{pooled_panics} | unknown={pooled_unknown} | conn_restarts={total_conn_restarts} | extra_restarts={extra_restarts} | timeouts={timeouts}"
        );
        let _ = io::stdout().flush();
    }
}

// ==================== Doubt Checks ====================

fn run_doubts() {
    println!("=== k02 DOUBT CHECKS ===");
    for mode in [AskMode::EnqueueWithWrapper, AskMode::SendDirect] {
        for (part, reply_timeout, window, from_ask) in [
            ("A", None, Duration::from_millis(650), false),
            (
                "B",
                Some(Duration::from_millis(250)),
                Duration::from_millis(5_000),
                true,
            ),
        ] {
            for (policy, rt_kind) in [
                (PolicyKind::Permanent, RuntimeKind::MultiThread2),
                (PolicyKind::Transient, RuntimeKind::MultiThread2),
                (PolicyKind::Permanent, RuntimeKind::CurrentThread),
                (PolicyKind::Transient, RuntimeKind::CurrentThread),
            ] {
                let label = format!(
                    "DOUBT_{}_PART_{}_{}_{}",
                    mode.name(),
                    part,
                    policy.name(),
                    rt_kind.name()
                );
                let mut res = Vec::new();
                for i in 1..=5 {
                    let r = run_busy_execution(
                        rt_kind,
                        policy.to_kameo(),
                        reply_timeout,
                        window,
                        from_ask,
                        mode,
                        None,
                        false,
                    );
                    println!(
                        "  {label} exec={i}: fault={} both_new_gen={} ask_to_both={:?} rel_to_both={:?} conn={} sup={} sess_gen={} work_gen={} worker_ask={}",
                        r.setup_fault,
                        r.both_answered_new_gen,
                        r.ask_to_both_ms.map(|x| format!("{x:.3}")),
                        r.release_to_both_ms.map(|x| format!("{x:.3}")),
                        r.conn_gen_reply,
                        r.sup_answered,
                        r.sess_gen_counter,
                        r.work_gen_counter,
                        r.worker_ask_outcome
                    );
                    res.push(r);
                }
                summarize_busy_combo(&label, &res);
            }
        }
    }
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
            eprintln!("Unknown argument: {other}. Expected: all|controls|part-a|part-b|part-c|doubts");
            std::process::exit(2);
        }
    }
    println!(
        "k02_done elapsed_s={:.3} intentional_panics_suppressed={}",
        t_start.elapsed().as_secs_f64(),
        INTENTIONAL_PANICS.load(Ordering::Relaxed)
    );
}
