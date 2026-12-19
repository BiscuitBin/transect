//! Prototype c3: evaluating `kameo` (`0.22.2`) built-in `SupervisionStrategy::RestForOne`.
//!
//! Models an ordered three-actor pipeline (`ConnectionActor` -> `SessionActor` -> `WorkerActor`)
//! supervised under `kameo::supervision::SupervisionStrategy::RestForOne`.

#![forbid(unsafe_code)]

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
use std::time::Duration;

use kameo::actor::{Actor, ActorId, ActorRef, Spawn, WeakActorRef};
use kameo::error::{ActorStopReason, Infallible};
use kameo::mailbox::{self, MailboxSender};
use kameo::message::{BoxMessage, Context, Message};
use kameo::supervision::{RestartPolicy, SupervisionStrategy};
use tokio::sync::Notify;

/// Identifies which stage in the pipeline emitted a lifecycle event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Connection,
    Session,
    Worker,
}

/// Lifecycle event recorded from actor hooks (`on_start`, `on_stop`, `on_undelivered`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LifecycleEvent {
    StartEntered { stage: Stage, generation: u32 },
    /// Recorded inside `WorkerActor::on_start` after receiving `SessionActor`'s generation-2
    /// entry handshake and immediately before releasing `SessionActor::on_start`.
    OverlapHandshake { stage: Stage, generation: u32 },
    /// Completion marker logged immediately before `on_start` returns `Ok(...)`.
    StartCompleted { stage: Stage, generation: u32 },
    Undelivered { stage: Stage, generation: u32, count: usize },
    Stopped { stage: Stage, generation: u32, reason: String },
}

/// Shared observer for lifecycle events across actor restarts.
///
/// Only lifecycle metadata (generation counters, hook event log, and optional
/// deterministic test coordination hooks) lives here. Actor business state
/// (`token`, `counter`) is strictly owned inside each actor struct so restarts
/// genuinely reset it.
#[derive(Clone, Default, Debug)]
pub struct EventLog {
    events: Arc<Mutex<Vec<LifecycleEvent>>>,
}

impl EventLog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&self, event: LifecycleEvent) {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event);
    }

    pub fn snapshot(&self) -> Vec<LifecycleEvent> {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn clear(&self) {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

/// Supervisor actor configured with `kameo`'s built-in `SupervisionStrategy::RestForOne`.
#[derive(Clone, Debug, Default)]
pub struct PipelineSupervisor;

impl Actor for PipelineSupervisor {
    type Args = Self;
    type Error = Infallible;

    fn supervision_strategy() -> SupervisionStrategy {
        SupervisionStrategy::RestForOne
    }

    async fn on_start(state: Self::Args, _actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        Ok(state)
    }
}

/// Lightweight ping to verify whether `PipelineSupervisor`'s own mailbox still answers.
#[derive(Clone, Copy, Debug)]
pub struct PingSupervisor;

impl Message<PingSupervisor> for PipelineSupervisor {
    type Reply = &'static str;

    async fn handle(
        &mut self,
        _msg: PingSupervisor,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        "pong"
    }
}

// ============================================================================
// Messages
// ============================================================================

/// Query an actor's current generation (set in `on_start`), `ActorId` (captured in `on_start`),
/// and owned internal counter.
#[derive(Clone, Copy, Debug)]
pub struct GetGeneration;

/// Reply to [`GetGeneration`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, kameo::Reply)]
pub struct GenerationSnapshot {
    pub generation: u32,
    pub counter: u32,
    pub actor_id: ActorId,
}

/// Mutate an actor's owned internal counter to a specific non-default value.
#[derive(Clone, Copy, Debug)]
pub struct SetCounter(pub u32);

/// Set `ConnectionActor`'s owned active connection token.
#[derive(Clone, Debug)]
pub struct SetToken(pub String);

/// Read `ConnectionActor`'s owned active connection token.
#[derive(Clone, Copy, Debug)]
pub struct GetToken;

/// Ask `WorkerActor` to fetch the active connection token through `SessionActor` -> `ConnectionActor`.
#[derive(Clone, Copy, Debug)]
pub struct ReadUpstreamToken;

/// Gated variant of [`ReadUpstreamToken`]: enqueues `GetToken` into `SessionActor`'s mailbox,
/// notifies `queued`, and then awaits the reply (optionally with kameo's `AskRequest::reply_timeout`).
#[derive(Clone, Debug)]
pub struct ReadUpstreamTokenGated {
    pub queued: Arc<Notify>,
    pub reply_timeout: Option<Duration>,
}

/// Blocks an actor inside its message handler until `release` is notified, notifying `entered`
/// as soon as the handler begins. Used to deterministically queue subsequent messages behind it.
#[derive(Clone, Debug)]
pub struct HoldUntil {
    pub entered: Arc<Notify>,
    pub release: Arc<Notify>,
}

/// Trigger an intentional panic inside `Message::handle` to exercise supervision recovery.
#[derive(Clone, Copy, Debug)]
pub struct CrashNow;

// ============================================================================
// Test coordination probes
// ============================================================================

/// Two-way handshake probe used to prove true concurrent overlap between
/// `SessionActor::on_start` and `WorkerActor::on_start` on generation 2.
///
/// On generation 2:
/// - `SessionActor::on_start` logs `StartEntered`, notifies `session_entered`, and waits (bounded)
///   for `worker_notified`.
/// - `WorkerActor::on_start` logs `StartEntered`, waits (bounded) for `session_entered`, logs
///   `OverlapHandshake`, and notifies `worker_notified`.
///
/// Neither hook can complete the handshake unless both `on_start` futures are simultaneously live.
#[derive(Clone, Debug)]
pub struct StartupOverlapProbe {
    pub session_entered: Arc<Notify>,
    pub worker_notified: Arc<Notify>,
    pub handshake_succeeded_in_session: Arc<AtomicBool>,
    pub handshake_succeeded_in_worker: Arc<AtomicBool>,
    pub wait_timeout: Duration,
}

/// Gate installed in `WorkerActor::on_stop` (generation 1) to test whether the supervisor starts
/// generation 2 before generation 1's `on_stop` completes.
#[derive(Clone, Debug)]
pub struct OnStopGate {
    pub entered: Arc<Notify>,
    pub release: Arc<Notify>,
    pub wait_timeout: Duration,
}

// ============================================================================
// ConnectionActor (stage 1 — upstream)
// ============================================================================

#[derive(Clone, Debug)]
pub struct ConnectionArgs {
    pub generation_counter: Arc<AtomicU32>,
    pub log: EventLog,
}

#[derive(Debug)]
pub struct ConnectionActor {
    actor_id: ActorId,
    generation: u32,
    counter: u32,
    /// Owned state (not wrapped in an `Arc`), so a restart resets it to `None`.
    token: Option<String>,
    log: EventLog,
}

impl Actor for ConnectionActor {
    type Args = ConnectionArgs;
    type Error = Infallible;

    async fn on_start(args: Self::Args, actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        let generation = args.generation_counter.fetch_add(1, Ordering::SeqCst) + 1;
        args.log.push(LifecycleEvent::StartEntered {
            stage: Stage::Connection,
            generation,
        });
        args.log.push(LifecycleEvent::StartCompleted {
            stage: Stage::Connection,
            generation,
        });
        Ok(Self {
            actor_id: actor_ref.id(),
            generation,
            counter: 0,
            token: None,
            log: args.log,
        })
    }

    async fn on_stop(
        &mut self,
        _actor_ref: WeakActorRef<Self>,
        reason: ActorStopReason,
    ) -> Result<(), Self::Error> {
        self.log.push(LifecycleEvent::Stopped {
            stage: Stage::Connection,
            generation: self.generation,
            reason: format!("{reason:?}"),
        });
        Ok(())
    }
}

impl Message<GetGeneration> for ConnectionActor {
    type Reply = GenerationSnapshot;

    async fn handle(
        &mut self,
        _msg: GetGeneration,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        GenerationSnapshot {
            generation: self.generation,
            counter: self.counter,
            actor_id: self.actor_id,
        }
    }
}

impl Message<SetCounter> for ConnectionActor {
    type Reply = u32;

    async fn handle(
        &mut self,
        msg: SetCounter,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        self.counter = msg.0;
        self.counter
    }
}

impl Message<SetToken> for ConnectionActor {
    type Reply = ();

    async fn handle(
        &mut self,
        msg: SetToken,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        self.token = Some(msg.0);
    }
}

impl Message<GetToken> for ConnectionActor {
    type Reply = Option<String>;

    async fn handle(
        &mut self,
        _msg: GetToken,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        self.token.clone()
    }
}

impl Message<CrashNow> for ConnectionActor {
    type Reply = ();

    async fn handle(
        &mut self,
        _msg: CrashNow,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        panic!("ConnectionActor intentional crash (generation {})", self.generation);
    }
}

// ============================================================================
// SessionActor (stage 2 — middle)
// ============================================================================

#[derive(Clone, Debug)]
pub struct SessionArgs {
    pub generation_counter: Arc<AtomicU32>,
    pub connection: ActorRef<ConnectionActor>,
    pub log: EventLog,
    pub overlap_probe: Option<StartupOverlapProbe>,
    /// Records the `ActorRef` handed to `SessionActor::on_start` on each incarnation.
    pub latest_ref: Arc<Mutex<Option<ActorRef<SessionActor>>>>,
}

#[derive(Debug)]
pub struct SessionActor {
    actor_id: ActorId,
    generation: u32,
    /// Owned state, reset to `0` on every restart.
    counter: u32,
    connection: ActorRef<ConnectionActor>,
    log: EventLog,
}

impl Actor for SessionActor {
    type Args = SessionArgs;
    type Error = Infallible;

    async fn on_start(args: Self::Args, actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        let generation = args.generation_counter.fetch_add(1, Ordering::SeqCst) + 1;
        *args
            .latest_ref
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(actor_ref.clone());

        args.log.push(LifecycleEvent::StartEntered {
            stage: Stage::Session,
            generation,
        });

        if generation >= 2
            && let Some(probe) = &args.overlap_probe
        {
            probe.session_entered.notify_one();
            let notified = tokio::time::timeout(
                probe.wait_timeout,
                probe.worker_notified.notified(),
            )
            .await
            .is_ok();
            probe
                .handshake_succeeded_in_session
                .store(notified, Ordering::SeqCst);
        }

        args.log.push(LifecycleEvent::StartCompleted {
            stage: Stage::Session,
            generation,
        });
        Ok(Self {
            actor_id: actor_ref.id(),
            generation,
            counter: 0,
            connection: args.connection,
            log: args.log,
        })
    }

    async fn on_stop(
        &mut self,
        _actor_ref: WeakActorRef<Self>,
        reason: ActorStopReason,
    ) -> Result<(), Self::Error> {
        self.log.push(LifecycleEvent::Stopped {
            stage: Stage::Session,
            generation: self.generation,
            reason: format!("{reason:?}"),
        });
        Ok(())
    }
}

impl Message<GetGeneration> for SessionActor {
    type Reply = GenerationSnapshot;

    async fn handle(
        &mut self,
        _msg: GetGeneration,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        GenerationSnapshot {
            generation: self.generation,
            counter: self.counter,
            actor_id: self.actor_id,
        }
    }
}

impl Message<SetCounter> for SessionActor {
    type Reply = u32;

    async fn handle(
        &mut self,
        msg: SetCounter,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        self.counter = msg.0;
        self.counter
    }
}

impl Message<GetToken> for SessionActor {
    type Reply = Result<Option<String>, String>;

    async fn handle(
        &mut self,
        _msg: GetToken,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        self.connection
            .ask(GetToken)
            .await
            .map_err(|err| format!("ConnectionActor unreachable: {err:?}"))
    }
}

impl Message<HoldUntil> for SessionActor {
    type Reply = ();

    async fn handle(
        &mut self,
        msg: HoldUntil,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        msg.entered.notify_one();
        msg.release.notified().await;
    }
}

impl Message<CrashNow> for SessionActor {
    type Reply = ();

    async fn handle(
        &mut self,
        _msg: CrashNow,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        panic!("SessionActor intentional crash (generation {})", self.generation);
    }
}

// ============================================================================
// WorkerActor (stage 3 — downstream)
// ============================================================================

#[derive(Clone, Debug)]
pub struct WorkerArgs {
    pub generation_counter: Arc<AtomicU32>,
    pub session: ActorRef<SessionActor>,
    pub log: EventLog,
    pub overlap_probe: Option<StartupOverlapProbe>,
    pub on_stop_gate: Option<OnStopGate>,
}

#[derive(Debug)]
pub struct WorkerActor {
    actor_id: ActorId,
    generation: u32,
    /// Owned state, reset to `0` on every restart.
    counter: u32,
    session: ActorRef<SessionActor>,
    log: EventLog,
    on_stop_gate: Option<OnStopGate>,
}

impl Actor for WorkerActor {
    type Args = WorkerArgs;
    type Error = Infallible;

    async fn on_start(args: Self::Args, actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        let generation = args.generation_counter.fetch_add(1, Ordering::SeqCst) + 1;
        args.log.push(LifecycleEvent::StartEntered {
            stage: Stage::Worker,
            generation,
        });

        if generation >= 2
            && let Some(probe) = &args.overlap_probe
        {
            let saw_session = tokio::time::timeout(
                probe.wait_timeout,
                probe.session_entered.notified(),
            )
            .await
            .is_ok();
            probe
                .handshake_succeeded_in_worker
                .store(saw_session, Ordering::SeqCst);
            if saw_session {
                args.log.push(LifecycleEvent::OverlapHandshake {
                    stage: Stage::Worker,
                    generation,
                });
                probe.worker_notified.notify_one();
            }
        }

        args.log.push(LifecycleEvent::StartCompleted {
            stage: Stage::Worker,
            generation,
        });

        Ok(Self {
            actor_id: actor_ref.id(),
            generation,
            counter: 0,
            session: args.session,
            log: args.log,
            on_stop_gate: args.on_stop_gate,
        })
    }

    async fn on_undelivered(
        &mut self,
        _reason: ActorStopReason,
        undelivered: Vec<BoxMessage<Self>>,
    ) -> Result<(), Self::Error> {
        self.log.push(LifecycleEvent::Undelivered {
            stage: Stage::Worker,
            generation: self.generation,
            count: undelivered.len(),
        });
        Ok(())
    }

    async fn on_stop(
        &mut self,
        _actor_ref: WeakActorRef<Self>,
        reason: ActorStopReason,
    ) -> Result<(), Self::Error> {
        if self.generation == 1
            && let Some(gate) = &self.on_stop_gate
        {
            gate.entered.notify_one();
            let _ = tokio::time::timeout(gate.wait_timeout, gate.release.notified()).await;
        }
        self.log.push(LifecycleEvent::Stopped {
            stage: Stage::Worker,
            generation: self.generation,
            reason: format!("{reason:?}"),
        });
        Ok(())
    }
}

impl Message<GetGeneration> for WorkerActor {
    type Reply = GenerationSnapshot;

    async fn handle(
        &mut self,
        _msg: GetGeneration,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        GenerationSnapshot {
            generation: self.generation,
            counter: self.counter,
            actor_id: self.actor_id,
        }
    }
}

impl Message<SetCounter> for WorkerActor {
    type Reply = u32;

    async fn handle(
        &mut self,
        msg: SetCounter,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        self.counter = msg.0;
        self.counter
    }
}

impl Message<ReadUpstreamToken> for WorkerActor {
    type Reply = Result<Option<String>, String>;

    async fn handle(
        &mut self,
        _msg: ReadUpstreamToken,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        self.session
            .ask(GetToken)
            .await
            .map_err(|err| format!("SessionActor unreachable: {err:?}"))
    }
}

impl Message<ReadUpstreamTokenGated> for WorkerActor {
    type Reply = Result<Option<String>, String>;

    async fn handle(
        &mut self,
        msg: ReadUpstreamTokenGated,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        let pending = match msg.reply_timeout {
            Some(timeout) => self
                .session
                .ask(GetToken)
                .reply_timeout(timeout)
                .enqueue()
                .await
                .map_err(|err| format!("SessionActor enqueue failed: {err:?}"))?,
            None => self
                .session
                .ask(GetToken)
                .enqueue()
                .await
                .map_err(|err| format!("SessionActor enqueue failed: {err:?}"))?,
        };
        msg.queued.notify_one();
        pending
            .await
            .map_err(|err| format!("SessionActor reply failed: {err:?}"))
    }
}

impl Message<HoldUntil> for WorkerActor {
    type Reply = ();

    async fn handle(
        &mut self,
        msg: HoldUntil,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        msg.entered.notify_one();
        msg.release.notified().await;
    }
}

impl Message<CrashNow> for WorkerActor {
    type Reply = ();

    async fn handle(
        &mut self,
        _msg: CrashNow,
        _ctx: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        panic!("WorkerActor intentional crash (generation {})", self.generation);
    }
}

// ============================================================================
// Supervised pipeline builder
// ============================================================================

/// Configuration options for spawning a [`SupervisedPipeline`].
#[derive(Clone, Debug)]
pub struct PipelineConfig {
    pub restart_policy: RestartPolicy,
    pub max_restarts: u32,
    pub restart_window: Duration,
    pub overlap_probe: Option<StartupOverlapProbe>,
    pub worker_on_stop_gate: Option<OnStopGate>,
}

impl PipelineConfig {
    pub fn new(restart_policy: RestartPolicy, max_restarts: u32, restart_window: Duration) -> Self {
        Self {
            restart_policy,
            max_restarts,
            restart_window,
            overlap_probe: None,
            worker_on_stop_gate: None,
        }
    }
}

/// Handles to the supervised pipeline and its shared lifecycle observer.
pub struct SupervisedPipeline {
    pub supervisor: ActorRef<PipelineSupervisor>,
    pub connection: ActorRef<ConnectionActor>,
    pub session: ActorRef<SessionActor>,
    pub worker: ActorRef<WorkerActor>,
    pub worker_mailbox_tx: MailboxSender<WorkerActor>,
    pub latest_session_ref: Arc<Mutex<Option<ActorRef<SessionActor>>>>,
    pub connection_gen: Arc<AtomicU32>,
    pub session_gen: Arc<AtomicU32>,
    pub worker_gen: Arc<AtomicU32>,
    pub log: EventLog,
}

impl SupervisedPipeline {
    /// Spawns `PipelineSupervisor` (`RestForOne`) and its three children in order:
    /// `ConnectionActor` -> `SessionActor` -> `WorkerActor`.
    pub async fn spawn(config: PipelineConfig) -> Self {
        let log = EventLog::new();
        let connection_gen = Arc::new(AtomicU32::new(0));
        let session_gen = Arc::new(AtomicU32::new(0));
        let worker_gen = Arc::new(AtomicU32::new(0));
        let latest_session_ref = Arc::new(Mutex::new(None));

        let supervisor = PipelineSupervisor::spawn(PipelineSupervisor);
        supervisor.wait_for_startup().await;

        let connection = ConnectionActor::supervise(
            &supervisor,
            ConnectionArgs {
                generation_counter: Arc::clone(&connection_gen),
                log: log.clone(),
            },
        )
        .restart_policy(config.restart_policy)
        .restart_limit(config.max_restarts, config.restart_window)
        .spawn()
        .await;
        connection.wait_for_startup().await;

        let session = SessionActor::supervise(
            &supervisor,
            SessionArgs {
                generation_counter: Arc::clone(&session_gen),
                connection: connection.clone(),
                log: log.clone(),
                overlap_probe: config.overlap_probe.clone(),
                latest_ref: Arc::clone(&latest_session_ref),
            },
        )
        .restart_policy(config.restart_policy)
        .restart_limit(config.max_restarts, config.restart_window)
        .spawn()
        .await;
        session.wait_for_startup().await;

        let (worker_tx, worker_rx) = mailbox::bounded(64);
        let worker_mailbox_tx = worker_tx.clone();
        let worker = WorkerActor::supervise(
            &supervisor,
            WorkerArgs {
                generation_counter: Arc::clone(&worker_gen),
                session: session.clone(),
                log: log.clone(),
                overlap_probe: config.overlap_probe,
                on_stop_gate: config.worker_on_stop_gate,
            },
        )
        .restart_policy(config.restart_policy)
        .restart_limit(config.max_restarts, config.restart_window)
        .spawn_with_mailbox((worker_tx, worker_rx))
        .await;
        worker.wait_for_startup().await;

        Self {
            supervisor,
            connection,
            session,
            worker,
            worker_mailbox_tx,
            latest_session_ref,
            connection_gen,
            session_gen,
            worker_gen,
            log,
        }
    }

    /// Returns the most recent `ActorRef<SessionActor>` passed to `SessionActor::on_start`.
    pub fn current_session_ref(&self) -> Option<ActorRef<SessionActor>> {
        self.latest_session_ref
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Gracefully shuts down the supervisor and waits for it to stop (bounded).
    pub async fn shutdown(self) {
        let _ = self.supervisor.stop_gracefully().await;
        let _ = tokio::time::timeout(
            Duration::from_secs(2),
            self.supervisor.wait_for_shutdown(),
        )
        .await;
    }
}
