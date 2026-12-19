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

use kameo::actor::{Actor, ActorRef, Spawn, WeakActorRef};
use kameo::error::{ActorStopReason, Infallible};
use kameo::message::{Context, Message};
use kameo::supervision::{RestartPolicy, SupervisionStrategy};
use tokio::sync::Notify;

/// Identifies which stage in the pipeline emitted a lifecycle event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Connection,
    Session,
    Worker,
}

/// Lifecycle event recorded from actor hooks (`on_start` / `on_stop`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LifecycleEvent {
    StartEntered { stage: Stage, generation: u32 },
    StartCompleted { stage: Stage, generation: u32 },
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

// ============================================================================
// Messages
// ============================================================================

/// Query an actor's current generation (set in `on_start`) and owned internal counter.
#[derive(Clone, Copy, Debug)]
pub struct GetGeneration;

/// Reply to [`GetGeneration`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, kameo::Reply)]
pub struct GenerationSnapshot {
    pub generation: u32,
    pub counter: u32,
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

/// Trigger an intentional panic inside `Message::handle` to exercise supervision recovery.
#[derive(Clone, Copy, Debug)]
pub struct CrashNow;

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
    generation: u32,
    counter: u32,
    /// Owned state (not wrapped in an `Arc`), so a restart resets it to `None`.
    token: Option<String>,
    log: EventLog,
}

impl Actor for ConnectionActor {
    type Args = ConnectionArgs;
    type Error = Infallible;

    async fn on_start(args: Self::Args, _actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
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

/// Optional hook allowing tests to observe whether `WorkerActor::on_start` runs
/// concurrently while `SessionActor::on_start` is still in progress on restart.
#[derive(Clone, Debug)]
pub struct StartupOverlapProbe {
    pub worker_started: Arc<Notify>,
    pub worker_finished_before_session: Arc<AtomicBool>,
    pub wait_timeout: Duration,
}

#[derive(Clone, Debug)]
pub struct SessionArgs {
    pub generation_counter: Arc<AtomicU32>,
    pub connection: ActorRef<ConnectionActor>,
    pub log: EventLog,
    pub overlap_probe: Option<StartupOverlapProbe>,
}

#[derive(Debug)]
pub struct SessionActor {
    generation: u32,
    /// Owned state, reset to `0` on every restart.
    counter: u32,
    connection: ActorRef<ConnectionActor>,
    log: EventLog,
}

impl Actor for SessionActor {
    type Args = SessionArgs;
    type Error = Infallible;

    async fn on_start(args: Self::Args, _actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        let generation = args.generation_counter.fetch_add(1, Ordering::SeqCst) + 1;
        args.log.push(LifecycleEvent::StartEntered {
            stage: Stage::Session,
            generation,
        });

        // On restart (generation >= 2), if an overlap probe is installed, wait briefly for
        // WorkerActor::on_start to signal. Under true OTP RestForOne serialization, WorkerActor
        // would not even begin on_start until SessionActor::on_start returned, so this wait
        // would time out. If it resolves, WorkerActor ran concurrently with SessionActor's startup.
        if generation >= 2
            && let Some(probe) = &args.overlap_probe
        {
            let notified = tokio::time::timeout(
                probe.wait_timeout,
                probe.worker_started.notified(),
            )
            .await
            .is_ok();
            probe
                .worker_finished_before_session
                .store(notified, Ordering::SeqCst);
        }

        args.log.push(LifecycleEvent::StartCompleted {
            stage: Stage::Session,
            generation,
        });
        Ok(Self {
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
}

#[derive(Debug)]
pub struct WorkerActor {
    generation: u32,
    /// Owned state, reset to `0` on every restart.
    counter: u32,
    session: ActorRef<SessionActor>,
    log: EventLog,
}

impl Actor for WorkerActor {
    type Args = WorkerArgs;
    type Error = Infallible;

    async fn on_start(args: Self::Args, _actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        let generation = args.generation_counter.fetch_add(1, Ordering::SeqCst) + 1;
        args.log.push(LifecycleEvent::StartEntered {
            stage: Stage::Worker,
            generation,
        });
        args.log.push(LifecycleEvent::StartCompleted {
            stage: Stage::Worker,
            generation,
        });

        if generation >= 2
            && let Some(probe) = &args.overlap_probe
        {
            probe.worker_started.notify_one();
        }

        Ok(Self {
            generation,
            counter: 0,
            session: args.session,
            log: args.log,
        })
    }

    async fn on_stop(
        &mut self,
        _actor_ref: WeakActorRef<Self>,
        reason: ActorStopReason,
    ) -> Result<(), Self::Error> {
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

/// Handles to the supervised pipeline and its shared lifecycle observer.
pub struct SupervisedPipeline {
    pub supervisor: ActorRef<PipelineSupervisor>,
    pub connection: ActorRef<ConnectionActor>,
    pub session: ActorRef<SessionActor>,
    pub worker: ActorRef<WorkerActor>,
    pub connection_gen: Arc<AtomicU32>,
    pub session_gen: Arc<AtomicU32>,
    pub worker_gen: Arc<AtomicU32>,
    pub log: EventLog,
}

impl SupervisedPipeline {
    /// Spawns `PipelineSupervisor` (`RestForOne`) and its three children in order:
    /// `ConnectionActor` -> `SessionActor` -> `WorkerActor`.
    pub async fn spawn(
        restart_policy: RestartPolicy,
        max_restarts: u32,
        restart_window: Duration,
        overlap_probe: Option<StartupOverlapProbe>,
    ) -> Self {
        let log = EventLog::new();
        let connection_gen = Arc::new(AtomicU32::new(0));
        let session_gen = Arc::new(AtomicU32::new(0));
        let worker_gen = Arc::new(AtomicU32::new(0));

        let supervisor = PipelineSupervisor::spawn(PipelineSupervisor);
        supervisor.wait_for_startup().await;

        let connection = ConnectionActor::supervise(
            &supervisor,
            ConnectionArgs {
                generation_counter: Arc::clone(&connection_gen),
                log: log.clone(),
            },
        )
        .restart_policy(restart_policy)
        .restart_limit(max_restarts, restart_window)
        .spawn()
        .await;
        connection.wait_for_startup().await;

        let session = SessionActor::supervise(
            &supervisor,
            SessionArgs {
                generation_counter: Arc::clone(&session_gen),
                connection: connection.clone(),
                log: log.clone(),
                overlap_probe: overlap_probe.clone(),
            },
        )
        .restart_policy(restart_policy)
        .restart_limit(max_restarts, restart_window)
        .spawn()
        .await;
        session.wait_for_startup().await;

        let worker = WorkerActor::supervise(
            &supervisor,
            WorkerArgs {
                generation_counter: Arc::clone(&worker_gen),
                session: session.clone(),
                log: log.clone(),
                overlap_probe,
            },
        )
        .restart_policy(restart_policy)
        .restart_limit(max_restarts, restart_window)
        .spawn()
        .await;
        worker.wait_for_startup().await;

        Self {
            supervisor,
            connection,
            session,
            worker,
            connection_gen,
            session_gen,
            worker_gen,
            log,
        }
    }

    /// Gracefully shuts down the supervisor and waits for it to stop.
    pub async fn shutdown(self) {
        let _ = self.supervisor.stop_gracefully().await;
        self.supervisor.wait_for_shutdown().await;
    }
}
