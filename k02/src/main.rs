use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use kameo::actor::{Actor, ActorRef, Spawn};
use kameo::error::Infallible;
use kameo::message::{Context, Message};
use kameo::supervision::{RestartPolicy, SupervisionStrategy};
use tokio::sync::{oneshot, watch};

const INTENTIONAL_PANIC_MSG: &str = "k02 intentional session panic";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RuntimeKind {
    CurrentThread,
    MultiThread2,
}

impl RuntimeKind {
    fn name(self) -> &'static str {
        match self {
            RuntimeKind::CurrentThread => "current_thread",
            RuntimeKind::MultiThread2 => "multi_thread_2",
        }
    }

    fn build(self) -> tokio::runtime::Runtime {
        match self {
            RuntimeKind::CurrentThread => tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("build current_thread runtime"),
            RuntimeKind::MultiThread2 => tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .expect("build multi_thread(2) runtime"),
        }
    }
}

fn policy_name(p: RestartPolicy) -> &'static str {
    match p {
        RestartPolicy::Permanent => "Permanent",
        RestartPolicy::Transient => "Transient",
        RestartPolicy::Never => "Never",
    }
}

/// Optional gate used ONLY in the Part C ordering detector control.
struct StartOrderGate {
    delay_session: bool,
    tx: Mutex<Option<oneshot::Sender<()>>>,
    rx: Mutex<Option<oneshot::Receiver<()>>>,
}

impl StartOrderGate {
    fn new(delay_session: bool) -> Self {
        let (tx, rx) = oneshot::channel();
        Self {
            delay_session,
            tx: Mutex::new(Some(tx)),
            rx: Mutex::new(Some(rx)),
        }
    }
}

struct TreeShared {
    conn_gen: AtomicUsize,
    sess_gen: AtomicUsize,
    work_gen: AtomicUsize,
    start_seq: AtomicUsize,
    sess_start_seqs: Mutex<Vec<(usize, usize)>>,
    work_start_seqs: Mutex<Vec<(usize, usize)>>,
    conn_tx: watch::Sender<Option<(usize, ActorRef<Connection>)>>,
    sess_tx: watch::Sender<Option<(usize, ActorRef<Session>)>>,
    work_tx: watch::Sender<Option<(usize, ActorRef<Worker>)>>,
    control_gate: Mutex<Option<Arc<StartOrderGate>>>,
}

impl TreeShared {
    fn new() -> (
        Arc<Self>,
        watch::Receiver<Option<(usize, ActorRef<Connection>)>>,
        watch::Receiver<Option<(usize, ActorRef<Session>)>>,
        watch::Receiver<Option<(usize, ActorRef<Worker>)>>,
    ) {
        let (conn_tx, conn_rx) = watch::channel(None);
        let (sess_tx, sess_rx) = watch::channel(None);
        let (work_tx, work_rx) = watch::channel(None);
        let shared = Arc::new(Self {
            conn_gen: AtomicUsize::new(0),
            sess_gen: AtomicUsize::new(0),
            work_gen: AtomicUsize::new(0),
            start_seq: AtomicUsize::new(0),
            sess_start_seqs: Mutex::new(Vec::new()),
            work_start_seqs: Mutex::new(Vec::new()),
            conn_tx,
            sess_tx,
            work_tx,
            control_gate: Mutex::new(None),
        });
        (shared, conn_rx, sess_rx, work_rx)
    }

    fn set_control_gate(&self, gate: Option<Arc<StartOrderGate>>) {
        *self.control_gate.lock().unwrap() = gate;
    }

    fn take_control_gate(&self) -> Option<Arc<StartOrderGate>> {
        self.control_gate.lock().unwrap().clone()
    }

    fn sess_seq_for(&self, gen_id: usize) -> Option<usize> {
        self.sess_start_seqs
            .lock()
            .unwrap()
            .iter()
            .find(|&&(g, _)| g == gen_id)
            .map(|&(_, s)| s)
    }

    fn work_seq_for(&self, gen_id: usize) -> Option<usize> {
        self.work_start_seqs
            .lock()
            .unwrap()
            .iter()
            .find(|&&(g, _)| g == gen_id)
            .map(|&(_, s)| s)
    }
}

// --- Supervisor ---

struct SupervisorArgs {
    policy: RestartPolicy,
    shared: Arc<TreeShared>,
}

struct Supervisor;

impl Actor for Supervisor {
    type Args = SupervisorArgs;
    type Error = Infallible;

    fn supervision_strategy() -> SupervisionStrategy {
        SupervisionStrategy::RestForOne
    }

    async fn on_start(args: Self::Args, actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        let limit_restarts = 100_000;
        let limit_window = Duration::from_secs(3600);

        let conn = Connection::supervise(
            &actor_ref,
            ConnectionArgs {
                shared: args.shared.clone(),
            },
        )
        .restart_policy(args.policy)
        .restart_limit(limit_restarts, limit_window)
        .spawn()
        .await;
        conn.wait_for_startup().await;

        let sess = Session::supervise(
            &actor_ref,
            SessionArgs {
                shared: args.shared.clone(),
            },
        )
        .restart_policy(args.policy)
        .restart_limit(limit_restarts, limit_window)
        .spawn()
        .await;
        sess.wait_for_startup().await;

        let work = Worker::supervise(
            &actor_ref,
            WorkerArgs {
                shared: args.shared.clone(),
            },
        )
        .restart_policy(args.policy)
        .restart_limit(limit_restarts, limit_window)
        .spawn()
        .await;
        work.wait_for_startup().await;

        Ok(Supervisor)
    }
}

struct SupPing;

impl Message<SupPing> for Supervisor {
    type Reply = u64;

    async fn handle(
        &mut self,
        _msg: SupPing,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        1
    }
}

// --- Connection ---

#[derive(Clone)]
struct ConnectionArgs {
    shared: Arc<TreeShared>,
}

struct Connection {
    gen_id: usize,
}

impl Actor for Connection {
    type Args = ConnectionArgs;
    type Error = Infallible;

    async fn on_start(args: Self::Args, actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        let gen_id = args.shared.conn_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = args.shared.conn_tx.send(Some((gen_id, actor_ref)));
        Ok(Connection { gen_id })
    }
}

struct Ping;

impl Message<Ping> for Connection {
    type Reply = usize;

    async fn handle(&mut self, _msg: Ping, _ctx: &mut Context<Self, Self::Reply>) -> Self::Reply {
        self.gen_id
    }
}

// --- Session ---

#[derive(Clone)]
struct SessionArgs {
    shared: Arc<TreeShared>,
}

struct Session {
    gen_id: usize,
}

impl Actor for Session {
    type Args = SessionArgs;
    type Error = Infallible;

    async fn on_start(args: Self::Args, actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        let gen_id = args.shared.sess_gen.fetch_add(1, Ordering::SeqCst) + 1;
        if gen_id >= 2 {
            if let Some(gate) = args.shared.take_control_gate() {
                if gate.delay_session {
                    let rx = gate.rx.lock().unwrap().take();
                    if let Some(rx) = rx {
                        let _ = rx.await;
                    }
                }
            }
        }
        let seq = args.shared.start_seq.fetch_add(1, Ordering::SeqCst);
        args.shared.sess_start_seqs.lock().unwrap().push((gen_id, seq));
        if gen_id >= 2 {
            if let Some(gate) = args.shared.take_control_gate() {
                if !gate.delay_session {
                    if let Some(tx) = gate.tx.lock().unwrap().take() {
                        let _ = tx.send(());
                    }
                }
            }
        }
        let _ = args.shared.sess_tx.send(Some((gen_id, actor_ref)));
        Ok(Session { gen_id })
    }
}

struct Hold {
    entered_tx: oneshot::Sender<()>,
    release_rx: oneshot::Receiver<()>,
}

struct PanicMsg {
    entered_flag: Arc<AtomicBool>,
    panic_time: Arc<Mutex<Option<Instant>>>,
}

struct NoOp;
struct Echo;
struct SleepMsg(Duration);

impl Message<Ping> for Session {
    type Reply = usize;
    async fn handle(&mut self, _msg: Ping, _ctx: &mut Context<Self, Self::Reply>) -> Self::Reply {
        self.gen_id
    }
}

impl Message<Hold> for Session {
    type Reply = ();
    async fn handle(&mut self, msg: Hold, _ctx: &mut Context<Self, Self::Reply>) -> Self::Reply {
        let _ = msg.entered_tx.send(());
        let _ = msg.release_rx.await;
    }
}

impl Message<NoOp> for Session {
    type Reply = ();
    async fn handle(&mut self, _msg: NoOp, _ctx: &mut Context<Self, Self::Reply>) -> Self::Reply {}
}

impl Message<Echo> for Session {
    type Reply = usize;
    async fn handle(&mut self, _msg: Echo, _ctx: &mut Context<Self, Self::Reply>) -> Self::Reply {
        self.gen_id
    }
}

impl Message<SleepMsg> for Session {
    type Reply = usize;
    async fn handle(
        &mut self,
        msg: SleepMsg,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        tokio::time::sleep(msg.0).await;
        self.gen_id
    }
}

impl Message<PanicMsg> for Session {
    type Reply = ();
    async fn handle(
        &mut self,
        msg: PanicMsg,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        *msg.panic_time.lock().unwrap() = Some(Instant::now());
        msg.entered_flag.store(true, Ordering::SeqCst);
        panic!("{}", INTENTIONAL_PANIC_MSG);
    }
}

// --- Worker ---

#[derive(Clone)]
struct WorkerArgs {
    shared: Arc<TreeShared>,
}

struct Worker {
    gen_id: usize,
}

impl Actor for Worker {
    type Args = WorkerArgs;
    type Error = Infallible;

    async fn on_start(args: Self::Args, actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        let gen_id = args.shared.work_gen.fetch_add(1, Ordering::SeqCst) + 1;
        if gen_id >= 2 {
            if let Some(gate) = args.shared.take_control_gate() {
                if !gate.delay_session {
                    let rx = gate.rx.lock().unwrap().take();
                    if let Some(rx) = rx {
                        let _ = rx.await;
                    }
                }
            }
        }
        let seq = args.shared.start_seq.fetch_add(1, Ordering::SeqCst);
        args.shared.work_start_seqs.lock().unwrap().push((gen_id, seq));
        if gen_id >= 2 {
            if let Some(gate) = args.shared.take_control_gate() {
                if gate.delay_session {
                    if let Some(tx) = gate.tx.lock().unwrap().take() {
                        let _ = tx.send(());
                    }
                }
            }
        }
        let _ = args.shared.work_tx.send(Some((gen_id, actor_ref)));
        Ok(Worker { gen_id })
    }
}

#[derive(Debug)]
struct AskOutcome {
    result: Result<usize, String>,
    panicked_before_return: bool,
    returned_at: Instant,
}

struct AskSession {
    session: ActorRef<Session>,
    reply_timeout: Option<Duration>,
    started_tx: oneshot::Sender<Instant>,
    panic_flag: Arc<AtomicBool>,
    outcome_tx: oneshot::Sender<AskOutcome>,
}

struct AskSessionSleep {
    session: ActorRef<Session>,
    sleep: Duration,
    reply_timeout: Duration,
    outcome_tx: oneshot::Sender<AskOutcome>,
}

struct HangForever {
    entered_tx: oneshot::Sender<()>,
}

impl Message<Ping> for Worker {
    type Reply = usize;
    async fn handle(&mut self, _msg: Ping, _ctx: &mut Context<Self, Self::Reply>) -> Self::Reply {
        self.gen_id
    }
}

impl Message<AskSession> for Worker {
    type Reply = ();
    async fn handle(
        &mut self,
        msg: AskSession,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        let t_send = Instant::now();
        let _ = msg.started_tx.send(t_send);
        let res = match msg.reply_timeout {
            Some(dur) => msg
                .session
                .ask(Echo)
                .reply_timeout(dur)
                .send()
                .await
                .map_err(|e| format!("{e:?}")),
            None => msg
                .session
                .ask(Echo)
                .send()
                .await
                .map_err(|e| format!("{e:?}")),
        };
        let returned_at = Instant::now();
        let panicked_before_return = msg.panic_flag.load(Ordering::SeqCst);
        let _ = msg.outcome_tx.send(AskOutcome {
            result: res,
            panicked_before_return,
            returned_at,
        });
    }
}

impl Message<AskSessionSleep> for Worker {
    type Reply = ();
    async fn handle(
        &mut self,
        msg: AskSessionSleep,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        let res = msg
            .session
            .ask(SleepMsg(msg.sleep))
            .reply_timeout(msg.reply_timeout)
            .send()
            .await
            .map_err(|e| format!("{e:?}"));
        let returned_at = Instant::now();
        let _ = msg.outcome_tx.send(AskOutcome {
            result: res,
            panicked_before_return: false,
            returned_at,
        });
    }
}

impl Message<HangForever> for Worker {
    type Reply = ();
    async fn handle(
        &mut self,
        msg: HangForever,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        let _ = msg.entered_tx.send(());
        std::future::pending::<()>().await
    }
}

// --- Helpers ---

fn mailbox_queued<A: Actor>(actor_ref: &ActorRef<A>) -> usize {
    let tx = actor_ref.mailbox_sender();
    let max_cap = tx.max_capacity().expect("bounded mailbox expected");
    let cap = tx.capacity().expect("bounded mailbox expected");
    max_cap - cap
}

async fn wait_for_queued<A: Actor>(
    actor_ref: &ActorRef<A>,
    expected: usize,
    timeout: Duration,
) -> Result<(), usize> {
    let deadline = Instant::now() + timeout;
    loop {
        let q = mailbox_queued(actor_ref);
        if q == expected {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(q);
        }
        tokio::task::yield_now().await;
    }
}

async fn wait_and_ping<A>(
    rx: &mut watch::Receiver<Option<(usize, ActorRef<A>)>>,
    target_gen: usize,
) -> Result<usize, String>
where
    A: Actor + Message<Ping, Reply = usize>,
{
    loop {
        let maybe_ref = {
            let borrowed = rx.borrow();
            match &*borrowed {
                Some((g, r)) if *g >= target_gen => Some((*g, r.clone())),
                _ => None,
            }
        };
        if let Some((_g, actor_ref)) = maybe_ref {
            match actor_ref.ask(Ping).send().await {
                Ok(ans) if ans >= target_gen => return Ok(ans),
                Ok(_) => {}
                Err(_e) => {}
            }
        }
        if rx.changed().await.is_err() {
            return Err("watch channel closed".to_string());
        }
    }
}

async fn probe_conn(conn_ref: &ActorRef<Connection>) -> String {
    match tokio::time::timeout(Duration::from_millis(200), conn_ref.ask(Ping).send()).await {
        Ok(Ok(g)) => format!("Ok(gen={g})"),
        Ok(Err(e)) => format!("Err({e:?})"),
        Err(_) => "Timeout(200ms)".to_string(),
    }
}

async fn probe_sup(sup_ref: &ActorRef<Supervisor>) -> String {
    match tokio::time::timeout(Duration::from_millis(200), sup_ref.ask(SupPing).send()).await {
        Ok(Ok(v)) => format!("Ok({v})"),
        Ok(Err(e)) => format!("Err({e:?})"),
        Err(_) => "Timeout(200ms)".to_string(),
    }
}

fn stats_f64(mut vals: Vec<f64>) -> (f64, f64, f64) {
    vals.sort_by(|a, b| a.total_cmp(b));
    let n = vals.len();
    let min = vals[0];
    let max = vals[n - 1];
    let med = if n % 2 == 1 {
        vals[n / 2]
    } else {
        (vals[n / 2 - 1] + vals[n / 2]) / 2.0
    };
    (min, med, max)
}

fn stats_usize(mut vals: Vec<usize>) -> (usize, f64, usize) {
    vals.sort_unstable();
    let n = vals.len();
    let min = vals[0];
    let max = vals[n - 1];
    let med = if n % 2 == 1 {
        vals[n / 2] as f64
    } else {
        (vals[n / 2 - 1] + vals[n / 2]) as f64 / 2.0
    };
    (min, med, max)
}

// --- Part A / Part B execution ---

struct BusyTrialResult {
    recovered: bool,
    setup_fault: bool,
    setup_fault_reason: Option<String>,
    from_ask_ms: Option<f64>,
    from_release_ms: Option<f64>,
    ask_to_panic_ms: Option<f64>,
    sess_gen: usize,
    work_gen: usize,
    conn_gen: usize,
    conn_probe: String,
    sup_probe: String,
    worker_ask_status: String,
}

fn run_busy_trial(
    rt_kind: RuntimeKind,
    policy: RestartPolicy,
    reply_timeout: Option<Duration>,
    watch_window: Duration,
    window_from_ask: bool,
    inject_release_delay: Option<Duration>,
) -> BusyTrialResult {
    let rt = rt_kind.build();
    let res = rt.block_on(async move {
        let (shared, _conn_rx, mut sess_rx, mut work_rx) = TreeShared::new();
        let sup_ref = Supervisor::spawn(SupervisorArgs {
            policy,
            shared: shared.clone(),
        });
        sup_ref.wait_for_startup().await;

        let conn_ref = shared
            .conn_tx
            .borrow()
            .as_ref()
            .expect("conn gen 1")
            .1
            .clone();
        let sess_ref = shared
            .sess_tx
            .borrow()
            .as_ref()
            .expect("sess gen 1")
            .1
            .clone();
        let work_ref = shared
            .work_tx
            .borrow()
            .as_ref()
            .expect("work gen 1")
            .1
            .clone();

        assert_eq!(conn_ref.ask(Ping).send().await.unwrap(), 1);
        assert_eq!(sess_ref.ask(Ping).send().await.unwrap(), 1);
        assert_eq!(work_ref.ask(Ping).send().await.unwrap(), 1);

        // 1. Hold Session
        let (entered_tx, entered_rx) = oneshot::channel();
        let (release_tx, release_rx) = oneshot::channel();
        sess_ref
            .tell(Hold {
                entered_tx,
                release_rx,
            })
            .send()
            .await
            .expect("tell Hold");
        entered_rx.await.expect("session entered Hold");
        assert_eq!(mailbox_queued(&sess_ref), 0);

        // 2. Queue Panic on Session
        let panic_flag = Arc::new(AtomicBool::new(false));
        let panic_time = Arc::new(Mutex::new(None));
        sess_ref
            .tell(PanicMsg {
                entered_flag: panic_flag.clone(),
                panic_time: panic_time.clone(),
            })
            .send()
            .await
            .expect("tell PanicMsg");
        wait_for_queued(&sess_ref, 1, Duration::from_secs(1))
            .await
            .expect("panic queued");

        // 3. Tell Worker to send ask to Session
        let (started_tx, started_rx) = oneshot::channel();
        let (outcome_tx, mut outcome_rx) = oneshot::channel();
        work_ref
            .tell(AskSession {
                session: sess_ref.clone(),
                reply_timeout,
                started_tx,
                panic_flag: panic_flag.clone(),
                outcome_tx,
            })
            .send()
            .await
            .expect("tell AskSession");

        let t_ask_sent = started_rx.await.expect("worker entered AskSession");
        wait_for_queued(&sess_ref, 2, Duration::from_secs(1))
            .await
            .expect("worker ask queued behind panic in Session mailbox");

        if let Some(delay) = inject_release_delay {
            tokio::time::sleep(delay).await;
        }

        // 4. Release Session
        let t_release = Instant::now();
        let _ = release_tx.send(());

        // 5. Watch for both Session and Worker to answer as new generations
        let deadline = if window_from_ask {
            t_ask_sent + watch_window
        } else {
            t_release + watch_window
        };

        let watch_res = tokio::time::timeout_at(
            tokio::time::Instant::from_std(deadline),
            async {
                let (s, w) = tokio::join!(
                    wait_and_ping(&mut sess_rx, 2),
                    wait_and_ping(&mut work_rx, 2)
                );
                (s, w, Instant::now())
            },
        )
        .await;

        let (recovered, from_ask_ms, from_release_ms) = match watch_res {
            Ok((Ok(s_g), Ok(w_g), t_done)) if s_g >= 2 && w_g >= 2 => (
                true,
                Some((t_done - t_ask_sent).as_secs_f64() * 1000.0),
                Some((t_done - t_release).as_secs_f64() * 1000.0),
            ),
            _ => (false, None, None),
        };

        // Check ask outcome without blocking long
        let worker_ask_outcome = match outcome_rx.try_recv() {
            Ok(o) => Some(o),
            Err(_) => None,
        };

        let t_panic_opt = *panic_time.lock().unwrap();
        let ask_to_panic_ms = t_panic_opt.map(|tp| tp.saturating_duration_since(t_ask_sent).as_secs_f64() * 1000.0);

        let mut setup_fault = false;
        let mut setup_fault_reason = None;
        if let Some(limit) = reply_timeout {
            if let Some(ref o) = worker_ask_outcome {
                if !o.panicked_before_return {
                    setup_fault = true;
                    setup_fault_reason = Some(format!(
                        "worker ask returned before Session panicked (elapsed={:.2}ms, res={:?})",
                        o.returned_at.saturating_duration_since(t_ask_sent).as_secs_f64() * 1000.0,
                        o.result
                    ));
                }
            }
            if let Some(atp) = ask_to_panic_ms {
                if atp >= limit.as_secs_f64() * 1000.0 {
                    setup_fault = true;
                    setup_fault_reason = Some(format!(
                        "Session panicked after reply_timeout ({atp:.2}ms >= {}ms)",
                        limit.as_millis()
                    ));
                }
            } else {
                setup_fault = true;
                setup_fault_reason = Some("Session never entered Panic handler".to_string());
            }
        }

        let worker_ask_status = match worker_ask_outcome {
            Some(o) => format!(
                "returned(panicked_before={}, elapsed={:.2}ms, res={:?})",
                o.panicked_before_return,
                o.returned_at.saturating_duration_since(t_ask_sent).as_secs_f64() * 1000.0,
                o.result
            ),
            None => "still_pending_or_dropped".to_string(),
        };

        let conn_probe = probe_conn(&conn_ref).await;
        let sup_probe = probe_sup(&sup_ref).await;

        let sess_gen = shared.sess_gen.load(Ordering::SeqCst);
        let work_gen = shared.work_gen.load(Ordering::SeqCst);
        let conn_gen = shared.conn_gen.load(Ordering::SeqCst);

        sup_ref.kill();

        BusyTrialResult {
            recovered,
            setup_fault,
            setup_fault_reason,
            from_ask_ms,
            from_release_ms,
            ask_to_panic_ms,
            sess_gen,
            work_gen,
            conn_gen,
            conn_probe,
            sup_probe,
            worker_ask_status,
        }
    });
    rt.shutdown_timeout(Duration::from_millis(50));
    res
}

// --- Controls ---

fn run_controls() {
    println!("=== K02 CONTROLS ===");

    // Control 1: No-panic control (effect absent)
    println!("-- Control 1: No-panic (effect absent), 5 trials per runtime --");
    for rt_kind in [RuntimeKind::CurrentThread, RuntimeKind::MultiThread2] {
        let mut ok_count = 0usize;
        for trial in 1..=5 {
            let rt = rt_kind.build();
            let passed = rt.block_on(async {
                let (shared, _c, _s, _w) = TreeShared::new();
                let sup_ref = Supervisor::spawn(SupervisorArgs {
                    policy: RestartPolicy::Permanent,
                    shared: shared.clone(),
                });
                sup_ref.wait_for_startup().await;
                let conn_ref = shared.conn_tx.borrow().as_ref().unwrap().1.clone();
                let sess_ref = shared.sess_tx.borrow().as_ref().unwrap().1.clone();
                let work_ref = shared.work_tx.borrow().as_ref().unwrap().1.clone();

                let (entered_tx, entered_rx) = oneshot::channel();
                let (release_tx, release_rx) = oneshot::channel();
                sess_ref.tell(Hold { entered_tx, release_rx }).send().await.unwrap();
                entered_rx.await.unwrap();

                sess_ref.tell(NoOp).send().await.unwrap();
                wait_for_queued(&sess_ref, 1, Duration::from_secs(1)).await.unwrap();

                let panic_flag = Arc::new(AtomicBool::new(false));
                let (started_tx, started_rx) = oneshot::channel();
                let (outcome_tx, outcome_rx) = oneshot::channel();
                work_ref
                    .tell(AskSession {
                        session: sess_ref.clone(),
                        reply_timeout: None,
                        started_tx,
                        panic_flag,
                        outcome_tx,
                    })
                    .send()
                    .await
                    .unwrap();
                let _ = started_rx.await.unwrap();
                wait_for_queued(&sess_ref, 2, Duration::from_secs(1)).await.unwrap();

                let _ = release_tx.send(());
                let outcome = tokio::time::timeout(Duration::from_millis(600), outcome_rx)
                    .await
                    .expect("ask outcome within 600ms")
                    .expect("outcome tx");
                let cg = shared.conn_gen.load(Ordering::SeqCst);
                let sg = shared.sess_gen.load(Ordering::SeqCst);
                let wg = shared.work_gen.load(Ordering::SeqCst);
                let cp = probe_conn(&conn_ref).await;
                let sp = probe_sup(&sup_ref).await;
                sup_ref.kill();
                let pass = outcome.result == Ok(1) && cg == 1 && sg == 1 && wg == 1 && cp == "Ok(gen=1)" && sp == "Ok(1)";
                println!(
                    "  ctrl1_no_panic rt={} trial={} ask={:?} gens=({},{},{}) conn={} sup={} pass={}",
                    rt_kind.name(), trial, outcome.result, cg, sg, wg, cp, sp, pass
                );
                pass
            });
            rt.shutdown_timeout(Duration::from_millis(50));
            if passed {
                ok_count += 1;
            }
        }
        println!("  SUMMARY ctrl1_no_panic rt={} passed={}/5", rt_kind.name(), ok_count);
    }

    // Control 2: Guaranteed-hang control (effect present)
    println!("-- Control 2: Guaranteed-hang Worker (effect present), 5 trials per runtime --");
    for rt_kind in [RuntimeKind::CurrentThread, RuntimeKind::MultiThread2] {
        let mut hung_detected = 0usize;
        for trial in 1..=5 {
            let rt = rt_kind.build();
            let detected = rt.block_on(async {
                let (shared, _c, mut sess_rx, mut work_rx) = TreeShared::new();
                let sup_ref = Supervisor::spawn(SupervisorArgs {
                    policy: RestartPolicy::Permanent,
                    shared: shared.clone(),
                });
                sup_ref.wait_for_startup().await;
                let sess_ref = shared.sess_tx.borrow().as_ref().unwrap().1.clone();
                let work_ref = shared.work_tx.borrow().as_ref().unwrap().1.clone();

                let (entered_tx, entered_rx) = oneshot::channel();
                work_ref.tell(HangForever { entered_tx }).send().await.unwrap();
                entered_rx.await.unwrap();

                let panic_flag = Arc::new(AtomicBool::new(false));
                let panic_time = Arc::new(Mutex::new(None));
                sess_ref
                    .tell(PanicMsg {
                        entered_flag: panic_flag,
                        panic_time,
                    })
                    .send()
                    .await
                    .unwrap();

                let watch_res = tokio::time::timeout(Duration::from_millis(600), async {
                    tokio::join!(
                        wait_and_ping(&mut sess_rx, 2),
                        wait_and_ping(&mut work_rx, 2)
                    )
                })
                .await;

                let sg = shared.sess_gen.load(Ordering::SeqCst);
                let wg = shared.work_gen.load(Ordering::SeqCst);
                let sp = probe_sup(&sup_ref).await;
                sup_ref.kill();
                let timed_out = watch_res.is_err();
                println!(
                    "  ctrl2_hang rt={} trial={} timed_out={} gens=(sess={},work={}) sup={}",
                    rt_kind.name(), trial, timed_out, sg, wg, sp
                );
                timed_out && wg == 1
            });
            rt.shutdown_timeout(Duration::from_millis(50));
            if detected {
                hung_detected += 1;
            }
        }
        println!("  SUMMARY ctrl2_hang rt={} detected_non_recovery={}/5", rt_kind.name(), hung_detected);
    }

    // Control 3a: reply_timeout fires at ~250ms on slow non-panicking Session
    println!("-- Control 3a: reply_timeout(250ms) on 350ms sleeping Session, 3 trials --");
    for trial in 1..=3 {
        let rt = RuntimeKind::MultiThread2.build();
        rt.block_on(async {
            let (shared, _c, _s, _w) = TreeShared::new();
            let sup_ref = Supervisor::spawn(SupervisorArgs {
                policy: RestartPolicy::Permanent,
                shared: shared.clone(),
            });
            sup_ref.wait_for_startup().await;
            let sess_ref = shared.sess_tx.borrow().as_ref().unwrap().1.clone();
            let work_ref = shared.work_tx.borrow().as_ref().unwrap().1.clone();

            let (outcome_tx, outcome_rx) = oneshot::channel();
            let t0 = Instant::now();
            work_ref
                .tell(AskSessionSleep {
                    session: sess_ref,
                    sleep: Duration::from_millis(350),
                    reply_timeout: Duration::from_millis(250),
                    outcome_tx,
                })
                .send()
                .await
                .unwrap();
            let outcome = outcome_rx.await.unwrap();
            let elapsed_ms = (outcome.returned_at - t0).as_secs_f64() * 1000.0;
            sup_ref.kill();
            println!(
                "  ctrl3a_timeout trial={} elapsed_ms={:.2} result={:?}",
                trial, elapsed_ms, outcome.result
            );
        });
        rt.shutdown_timeout(Duration::from_millis(50));
    }

    // Control 3b: setup-fault detector catches delayed release (>250ms)
    println!("-- Control 3b: setup-fault detector (350ms release delay > 250ms timeout), 3 trials --");
    let mut faults = 0usize;
    for trial in 1..=3 {
        let r = run_busy_trial(
            RuntimeKind::MultiThread2,
            RestartPolicy::Permanent,
            Some(Duration::from_millis(250)),
            Duration::from_secs(2),
            true,
            Some(Duration::from_millis(350)),
        );
        if r.setup_fault {
            faults += 1;
        }
        println!(
            "  ctrl3b_setup_fault trial={} setup_fault={} reason={:?} ask_to_panic_ms={:?}",
            trial, r.setup_fault, r.setup_fault_reason, r.ask_to_panic_ms
        );
    }
    println!("  SUMMARY ctrl3b_setup_fault detected={}/3", faults);

    // Control 4: Part C ordering detector control (forced Session-first and forced Worker-first)
    println!("-- Control 4: Part C on_start ordering detector, 10 trials each direction --");
    for (label, delay_session) in [("forced_session_first", false), ("forced_worker_first", true)] {
        let mut worker_first = 0usize;
        for _trial in 1..=10 {
            let rt = RuntimeKind::MultiThread2.build();
            let wf = rt.block_on(async {
                let (shared, _c, mut sess_rx, mut work_rx) = TreeShared::new();
                shared.set_control_gate(Some(Arc::new(StartOrderGate::new(delay_session))));
                let sup_ref = Supervisor::spawn(SupervisorArgs {
                    policy: RestartPolicy::Permanent,
                    shared: shared.clone(),
                });
                sup_ref.wait_for_startup().await;
                let sess_ref = shared.sess_tx.borrow().as_ref().unwrap().1.clone();
                let panic_flag = Arc::new(AtomicBool::new(false));
                let panic_time = Arc::new(Mutex::new(None));
                sess_ref
                    .tell(PanicMsg {
                        entered_flag: panic_flag,
                        panic_time,
                    })
                    .send()
                    .await
                    .unwrap();
                let (s, w) = tokio::time::timeout(Duration::from_secs(2), async {
                    tokio::join!(
                        wait_and_ping(&mut sess_rx, 2),
                        wait_and_ping(&mut work_rx, 2)
                    )
                })
                .await
                .expect("control 4 restart within 2s");
                assert_eq!(s.unwrap(), 2);
                assert_eq!(w.unwrap(), 2);
                let s_seq = shared.sess_seq_for(2).unwrap();
                let w_seq = shared.work_seq_for(2).unwrap();
                sup_ref.kill();
                w_seq < s_seq
            });
            rt.shutdown_timeout(Duration::from_millis(50));
            if wf {
                worker_first += 1;
            }
        }
        println!("  SUMMARY ctrl4_{} worker_first={}/10", label, worker_first);
    }
}

fn run_part_a_short() {
    println!("=== K02 PART A (30 executions x 600ms per combination) ===");
    for policy in [RestartPolicy::Permanent, RestartPolicy::Transient] {
        for rt_kind in [RuntimeKind::CurrentThread, RuntimeKind::MultiThread2] {
            println!(
                "-- Part A short: policy={} runtime={} --",
                policy_name(policy),
                rt_kind.name()
            );
            let mut recovered_n = 0usize;
            let mut conn_ok_n = 0usize;
            let mut conn_gen1_n = 0usize;
            let mut sup_ok_n = 0usize;
            let mut from_ask_vals = Vec::new();
            let mut from_rel_vals = Vec::new();
            let mut sess_gen2_n = 0usize;
            let mut work_gen2_n = 0usize;

            for trial in 1..=30 {
                let r = run_busy_trial(
                    rt_kind,
                    policy,
                    None,
                    Duration::from_millis(600),
                    false,
                    None,
                );
                if r.recovered {
                    recovered_n += 1;
                    from_ask_vals.push(r.from_ask_ms.unwrap());
                    from_rel_vals.push(r.from_release_ms.unwrap());
                }
                if r.conn_probe.starts_with("Ok(") {
                    conn_ok_n += 1;
                }
                if r.conn_gen == 1 {
                    conn_gen1_n += 1;
                }
                if r.sup_probe.starts_with("Ok(") {
                    sup_ok_n += 1;
                }
                if r.sess_gen >= 2 {
                    sess_gen2_n += 1;
                }
                if r.work_gen >= 2 {
                    work_gen2_n += 1;
                }
                println!(
                    "  trial={:02} recovered={} from_ask_ms={:?} from_rel_ms={:?} gens=(c={},s={},w={}) conn={} sup={} ask={}",
                    trial,
                    r.recovered,
                    r.from_ask_ms.map(|v| format!("{v:.3}")),
                    r.from_release_ms.map(|v| format!("{v:.3}")),
                    r.conn_gen,
                    r.sess_gen,
                    r.work_gen,
                    r.conn_probe,
                    r.sup_probe,
                    r.worker_ask_status
                );
            }

            let ask_summary = if !from_ask_vals.is_empty() {
                let (mn, md, mx) = stats_f64(from_ask_vals);
                format!("min={mn:.3}ms med={md:.3}ms max={mx:.3}ms")
            } else {
                "N/A".to_string()
            };
            let rel_summary = if !from_rel_vals.is_empty() {
                let (mn, md, mx) = stats_f64(from_rel_vals);
                format!("min={mn:.3}ms med={md:.3}ms max={mx:.3}ms")
            } else {
                "N/A".to_string()
            };
            println!(
                "SUMMARY PartA_600ms policy={} rt={} both_recovered={}/30 sess_gen>=2={}/30 work_gen>=2={}/30 from_ask=[{}] from_release=[{}] conn_ok={}/30 conn_gen1={}/30 sup_ok={}/30",
                policy_name(policy),
                rt_kind.name(),
                recovered_n,
                sess_gen2_n,
                work_gen2_n,
                ask_summary,
                rel_summary,
                conn_ok_n,
                conn_gen1_n,
                sup_ok_n
            );
        }
    }
}

fn run_part_a_long() {
    println!("=== K02 PART A LONG (1 execution x 60s per combination) ===");
    for policy in [RestartPolicy::Permanent, RestartPolicy::Transient] {
        for rt_kind in [RuntimeKind::CurrentThread, RuntimeKind::MultiThread2] {
            let r = run_busy_trial(
                rt_kind,
                policy,
                None,
                Duration::from_secs(60),
                false,
                None,
            );
            println!(
                "SUMMARY PartA_60s policy={} rt={} both_recovered={}/1 from_ask_ms={:?} from_rel_ms={:?} gens=(c={},s={},w={}) conn={} sup={} ask={}",
                policy_name(policy),
                rt_kind.name(),
                usize::from(r.recovered),
                r.from_ask_ms.map(|v| format!("{v:.3}")),
                r.from_release_ms.map(|v| format!("{v:.3}")),
                r.conn_gen,
                r.sess_gen,
                r.work_gen,
                r.conn_probe,
                r.sup_probe,
                r.worker_ask_status
            );
        }
    }
}

fn run_part_b() {
    println!("=== K02 PART B (30 executions x 5s window, reply_timeout=250ms) ===");
    for policy in [RestartPolicy::Permanent, RestartPolicy::Transient] {
        for rt_kind in [RuntimeKind::CurrentThread, RuntimeKind::MultiThread2] {
            println!(
                "-- Part B: policy={} runtime={} --",
                policy_name(policy),
                rt_kind.name()
            );
            let mut valid_n = 0usize;
            let mut setup_fault_n = 0usize;
            let mut recovered_n = 0usize;
            let mut conn_ok_n = 0usize;
            let mut conn_gen1_n = 0usize;
            let mut sup_ok_n = 0usize;
            let mut sess_gen2_n = 0usize;
            let mut work_gen2_n = 0usize;
            let mut from_ask_vals = Vec::new();
            let mut from_rel_vals = Vec::new();
            let mut ask_to_panic_vals = Vec::new();

            for trial in 1..=30 {
                let r = run_busy_trial(
                    rt_kind,
                    policy,
                    Some(Duration::from_millis(250)),
                    Duration::from_secs(5),
                    true,
                    None,
                );
                if r.setup_fault {
                    setup_fault_n += 1;
                } else {
                    valid_n += 1;
                    if let Some(atp) = r.ask_to_panic_ms {
                        ask_to_panic_vals.push(atp);
                    }
                    if r.recovered {
                        recovered_n += 1;
                        from_ask_vals.push(r.from_ask_ms.unwrap());
                        from_rel_vals.push(r.from_release_ms.unwrap());
                    }
                    if r.conn_probe.starts_with("Ok(") {
                        conn_ok_n += 1;
                    }
                    if r.conn_gen == 1 {
                        conn_gen1_n += 1;
                    }
                    if r.sup_probe.starts_with("Ok(") {
                        sup_ok_n += 1;
                    }
                    if r.sess_gen >= 2 {
                        sess_gen2_n += 1;
                    }
                    if r.work_gen >= 2 {
                        work_gen2_n += 1;
                    }
                }
                println!(
                    "  trial={:02} setup_fault={} fault_reason={:?} recovered={} ask_to_panic_ms={:?} from_ask_ms={:?} from_rel_ms={:?} gens=(c={},s={},w={}) conn={} sup={} ask={}",
                    trial,
                    r.setup_fault,
                    r.setup_fault_reason,
                    r.recovered,
                    r.ask_to_panic_ms.map(|v| format!("{v:.3}")),
                    r.from_ask_ms.map(|v| format!("{v:.3}")),
                    r.from_release_ms.map(|v| format!("{v:.3}")),
                    r.conn_gen,
                    r.sess_gen,
                    r.work_gen,
                    r.conn_probe,
                    r.sup_probe,
                    r.worker_ask_status
                );
            }

            let ask_summary = if !from_ask_vals.is_empty() {
                let (mn, md, mx) = stats_f64(from_ask_vals);
                format!("min={mn:.3}ms med={md:.3}ms max={mx:.3}ms")
            } else {
                "N/A".to_string()
            };
            let rel_summary = if !from_rel_vals.is_empty() {
                let (mn, md, mx) = stats_f64(from_rel_vals);
                format!("min={mn:.3}ms med={md:.3}ms max={mx:.3}ms")
            } else {
                "N/A".to_string()
            };
            let atp_summary = if !ask_to_panic_vals.is_empty() {
                let (mn, md, mx) = stats_f64(ask_to_panic_vals);
                format!("min={mn:.3}ms med={md:.3}ms max={mx:.3}ms")
            } else {
                "N/A".to_string()
            };
            println!(
                "SUMMARY PartB policy={} rt={} valid={}/30 setup_faults={} both_recovered={}/{} sess_gen>=2={}/{} work_gen>=2={}/{} ask_to_panic=[{}] from_ask=[{}] from_release=[{}] conn_ok={}/{} conn_gen1={}/{} sup_ok={}/{}",
                policy_name(policy),
                rt_kind.name(),
                valid_n,
                setup_fault_n,
                recovered_n,
                valid_n,
                sess_gen2_n,
                valid_n,
                work_gen2_n,
                valid_n,
                atp_summary,
                ask_summary,
                rel_summary,
                conn_ok_n,
                valid_n,
                conn_gen1_n,
                valid_n,
                sup_ok_n,
                valid_n
            );
        }
    }
}

fn run_part_c() {
    println!("=== K02 PART C (30 runs x 40 panics per runtime, policy=Permanent, Worker idle) ===");
    for rt_kind in [RuntimeKind::CurrentThread, RuntimeKind::MultiThread2] {
        println!("-- Part C: runtime={} --", rt_kind.name());
        let mut per_run_worker_first = Vec::new();
        let mut total_worker_first = 0usize;
        let mut total_panics = 0usize;
        let mut total_conn_restarts = 0usize;

        for run_idx in 1..=30 {
            let rt = rt_kind.build();
            let (wf_count, conn_restarts, conn_probe, sup_probe) = rt.block_on(async {
                let (shared, _c, mut sess_rx, mut work_rx) = TreeShared::new();
                let sup_ref = Supervisor::spawn(SupervisorArgs {
                    policy: RestartPolicy::Permanent,
                    shared: shared.clone(),
                });
                sup_ref.wait_for_startup().await;

                let conn_ref = shared.conn_tx.borrow().as_ref().unwrap().1.clone();
                let mut cur_sess = shared.sess_tx.borrow().as_ref().unwrap().1.clone();
                let mut cur_work = shared.work_tx.borrow().as_ref().unwrap().1.clone();
                assert_eq!(conn_ref.ask(Ping).send().await.unwrap(), 1);
                assert_eq!(cur_sess.ask(Ping).send().await.unwrap(), 1);
                assert_eq!(cur_work.ask(Ping).send().await.unwrap(), 1);

                let mut wf_in_run = 0usize;
                for panic_i in 1..=40 {
                    let target_gen = panic_i + 1;
                    assert_eq!(mailbox_queued(&cur_work), 0, "worker must be idle");

                    let panic_flag = Arc::new(AtomicBool::new(false));
                    let panic_time = Arc::new(Mutex::new(None));
                    cur_sess
                        .tell(PanicMsg {
                            entered_flag: panic_flag,
                            panic_time,
                        })
                        .send()
                        .await
                        .expect("tell panic");

                    let (s_res, w_res) = tokio::time::timeout(Duration::from_secs(5), async {
                        tokio::join!(
                            wait_and_ping(&mut sess_rx, target_gen),
                            wait_and_ping(&mut work_rx, target_gen)
                        )
                    })
                    .await
                    .expect("part C restart within 5s");

                    assert_eq!(s_res.expect("session ping"), target_gen);
                    assert_eq!(w_res.expect("worker ping"), target_gen);

                    let s_seq = shared
                        .sess_seq_for(target_gen)
                        .expect("session start seq recorded");
                    let w_seq = shared
                        .work_seq_for(target_gen)
                        .expect("worker start seq recorded");
                    if w_seq < s_seq {
                        wf_in_run += 1;
                    }

                    cur_sess = shared.sess_tx.borrow().as_ref().unwrap().1.clone();
                    cur_work = shared.work_tx.borrow().as_ref().unwrap().1.clone();
                }

                let conn_restarts = shared.conn_gen.load(Ordering::SeqCst) - 1;
                let cp = probe_conn(&conn_ref).await;
                let sp = probe_sup(&sup_ref).await;
                sup_ref.kill();
                (wf_in_run, conn_restarts, cp, sp)
            });
            rt.shutdown_timeout(Duration::from_millis(50));
            per_run_worker_first.push(wf_count);
            total_worker_first += wf_count;
            total_panics += 40;
            total_conn_restarts += conn_restarts;
            println!(
                "  run={:02} worker_first={}/40 conn_restarts={} conn={} sup={}",
                run_idx, wf_count, conn_restarts, conn_probe, sup_probe
            );
        }

        let (mn, md, mx) = stats_usize(per_run_worker_first);
        println!(
            "SUMMARY PartC rt={} runs=30 panics_per_run=40 worker_first_per_run=[min={} med={:.1} max={}] pooled={}/{} ({:.2}%) conn_restarts={}",
            rt_kind.name(),
            mn,
            md,
            mx,
            total_worker_first,
            total_panics,
            (total_worker_first as f64) * 100.0 / (total_panics as f64),
            total_conn_restarts
        );
    }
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

fn main() {
    install_filtered_panic_hook();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map(String::as_str).unwrap_or("--all");

    match mode {
        "--controls" => run_controls(),
        "--part-a" => run_part_a_short(),
        "--part-a-long" => run_part_a_long(),
        "--part-b" => run_part_b(),
        "--part-c" => run_part_c(),
        "--all" => {
            run_controls();
            run_part_a_short();
            run_part_a_long();
            run_part_b();
            run_part_c();
        }
        other => {
            eprintln!("Unknown argument: {other}");
            eprintln!("Usage: k02 [--all | --controls | --part-a | --part-a-long | --part-b | --part-c]");
            std::process::exit(2);
        }
    }
}
