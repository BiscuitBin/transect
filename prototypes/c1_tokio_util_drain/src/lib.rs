//! Prototype c1: Hierarchical structured concurrency and graceful drain with `tokio-util`.
//!
//! Demonstrates a 2-level task hierarchy:
//! - Level 0: [`RootSupervisor`] owns a root [`CancellationToken`] and root [`TaskTracker`].
//! - Level 1: Two subsystem coordinator tasks (tracked by the root [`TaskTracker`]) for
//!   `SubsystemA` and `SubsystemB`, each with a `.child_token()` and its own [`TaskTracker`].
//! - Level 2: Two worker tasks per subsystem (tracked by their subsystem's [`TaskTracker`])
//!   that loop on `tokio::select!` (biased toward cancellation), execute an in-flight unit
//!   of work without dropping mid-operation state, increment a per-worker atomic counter, and
//!   write a `"flushed"` teardown [`AuditEvent`] to a shared `tokio::sync::mpsc` log before
//!   exiting.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::{MissedTickBehavior, interval, sleep};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

/// Event emitted to the shared audit log during worker teardown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEvent {
    pub subsystem: &'static str,
    pub worker_id: usize,
    pub event: &'static str,
    pub ticks_completed: u64,
}

/// RAII guard that detects if an in-flight unit of work was dropped before completion
/// (for example due to a non-cancellation-safe `select!` arm, task abort, or panic unwind).
pub struct InFlightGuard {
    aborted: Arc<AtomicU64>,
    completed: bool,
}

impl InFlightGuard {
    pub fn new(aborted: Arc<AtomicU64>) -> Self {
        Self {
            aborted,
            completed: false,
        }
    }

    pub fn complete(mut self) {
        self.completed = true;
    }
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        if !self.completed {
            self.aborted.fetch_add(1, Ordering::SeqCst);
        }
    }
}

/// Optional deterministic synchronization hook used in tests to pause workers mid-operation.
///
/// Uses a counting unbounded channel for entry (so concurrent entries never coalesce) and a
/// latched [`CancellationToken`] for release (so a release fired before a worker reaches
/// `cancelled().await` is never lost, and workers that loop again do not block).
#[derive(Clone)]
pub struct WorkGate {
    /// Counting channel: worker sends `(subsystem, worker_id)` as soon as it enters an in-flight
    /// operation.
    pub entered: mpsc::UnboundedSender<(&'static str, usize)>,
    /// Latched release signal: awaited by the worker before completing the in-flight operation.
    pub release: CancellationToken,
}

/// Configuration for worker tasks in a subsystem.
#[derive(Clone)]
pub struct WorkerConfig {
    pub tick_interval: Duration,
    pub work_duration: Duration,
    pub gate: Option<WorkGate>,
}

impl Default for WorkerConfig {
    fn default() -> Self {
        Self {
            tick_interval: Duration::from_millis(5),
            work_duration: Duration::from_millis(2),
            gate: None,
        }
    }
}

/// One branch of the 2-level hierarchy (`SubsystemA` or `SubsystemB`).
pub struct Subsystem {
    name: &'static str,
    token: CancellationToken,
    tracker: TaskTracker,
    worker_ticks: Vec<Arc<AtomicU64>>,
    in_flight_aborted: Arc<AtomicU64>,
}

impl Subsystem {
    fn new(name: &'static str, parent_token: &CancellationToken, worker_count: usize) -> Self {
        let worker_ticks = (0..worker_count)
            .map(|_| Arc::new(AtomicU64::new(0)))
            .collect();
        Self {
            name,
            token: parent_token.child_token(),
            tracker: TaskTracker::new(),
            worker_ticks,
            in_flight_aborted: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Spawns one worker task per counter synchronously into this subsystem's [`TaskTracker`].
    ///
    /// Synchronous registration guarantees that every worker is accounted for in `self.tracker`
    /// before `start()` returns, avoiding a spawn-vs-shutdown race.
    fn spawn_workers(&self, config: &WorkerConfig, audit_tx: &mpsc::Sender<AuditEvent>) {
        for (worker_id, counter) in self.worker_ticks.iter().enumerate() {
            let ctx = WorkerContext {
                subsystem: self.name,
                worker_id,
                token: self.token.clone(),
                worker_ticks: Arc::clone(counter),
                in_flight_aborted: Arc::clone(&self.in_flight_aborted),
                config: config.clone(),
                audit_tx: audit_tx.clone(),
            };

            self.tracker.spawn(run_worker(ctx));
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn worker_count(&self) -> usize {
        self.worker_ticks.len()
    }

    pub fn worker_ticks(&self, worker_id: usize) -> u64 {
        self.worker_ticks
            .get(worker_id)
            .map_or(0, |counter| counter.load(Ordering::SeqCst))
    }

    pub fn ticks(&self) -> u64 {
        self.worker_ticks
            .iter()
            .map(|counter| counter.load(Ordering::SeqCst))
            .sum()
    }

    pub fn in_flight_aborted(&self) -> u64 {
        self.in_flight_aborted.load(Ordering::SeqCst)
    }

    pub fn active_tasks(&self) -> usize {
        self.tracker.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracker.is_empty()
    }

    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }

    pub fn token(&self) -> &CancellationToken {
        &self.token
    }

    pub fn tracker(&self) -> &TaskTracker {
        &self.tracker
    }

    /// Cancels this subsystem's child token, closes its tracker, and waits for all workers to exit.
    pub async fn shutdown(&self) {
        self.token.cancel();
        self.tracker.close();
        self.tracker.wait().await;
    }
}

struct WorkerContext {
    subsystem: &'static str,
    worker_id: usize,
    token: CancellationToken,
    worker_ticks: Arc<AtomicU64>,
    in_flight_aborted: Arc<AtomicU64>,
    config: WorkerConfig,
    audit_tx: mpsc::Sender<AuditEvent>,
}

async fn run_worker(ctx: WorkerContext) {
    let mut ticker = interval(ctx.config.tick_interval);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        // Wait for either cancellation or the next tick.
        // `biased;` ensures cancellation wins immediately if both branches are ready.
        // Crucially, the in-flight work itself runs *outside* `select!` so cancelling
        // mid-operation never drops the in-flight future; instead the worker finishes the
        // current unit, then observes cancellation on the next iteration and flushes.
        tokio::select! {
            biased;
            () = ctx.token.cancelled() => {
                break;
            }
            _ = ticker.tick() => {}
        }

        let guard = InFlightGuard::new(Arc::clone(&ctx.in_flight_aborted));

        if let Some(gate) = &ctx.config.gate {
            let _ = gate.entered.send((ctx.subsystem, ctx.worker_id));
            gate.release.cancelled().await;
        }

        if !ctx.config.work_duration.is_zero() {
            sleep(ctx.config.work_duration).await;
        }

        ctx.worker_ticks.fetch_add(1, Ordering::SeqCst);
        guard.complete();
    }

    // Teardown block: deterministically flush this worker's final state before exiting.
    let final_ticks = ctx.worker_ticks.load(Ordering::SeqCst);
    let _ = ctx
        .audit_tx
        .send(AuditEvent {
            subsystem: ctx.subsystem,
            worker_id: ctx.worker_id,
            event: "flushed",
            ticks_completed: final_ticks,
        })
        .await;
}

/// Top-level supervisor owning the root [`CancellationToken`], root [`TaskTracker`],
/// and both subsystem branches (`SubsystemA` and `SubsystemB`).
pub struct RootSupervisor {
    root_token: CancellationToken,
    root_tracker: TaskTracker,
    subsystem_a: Subsystem,
    subsystem_b: Subsystem,
}

impl RootSupervisor {
    /// Starts the 2-level task hierarchy:
    /// - 2 workers in `SubsystemA` (tracked by `subsystem_a.tracker`)
    /// - 2 workers in `SubsystemB` (tracked by `subsystem_b.tracker`)
    /// - 2 subsystem supervisor tasks (tracked by `root_tracker`), each waiting for its
    ///   subsystem's child token and draining that subsystem's tracker.
    pub fn start(
        config_a: WorkerConfig,
        config_b: WorkerConfig,
        audit_tx: mpsc::Sender<AuditEvent>,
    ) -> Self {
        let root_token = CancellationToken::new();
        let root_tracker = TaskTracker::new();

        let subsystem_a = Subsystem::new("SubsystemA", &root_token, 2);
        let subsystem_b = Subsystem::new("SubsystemB", &root_token, 2);

        subsystem_a.spawn_workers(&config_a, &audit_tx);
        subsystem_b.spawn_workers(&config_b, &audit_tx);

        for sub in [&subsystem_a, &subsystem_b] {
            let sub_token = sub.token.clone();
            let sub_tracker = sub.tracker.clone();
            root_tracker.spawn(async move {
                sub_token.cancelled().await;
                sub_tracker.close();
                sub_tracker.wait().await;
            });
        }

        Self {
            root_token,
            root_tracker,
            subsystem_a,
            subsystem_b,
        }
    }

    pub fn subsystem_a(&self) -> &Subsystem {
        &self.subsystem_a
    }

    pub fn subsystem_b(&self) -> &Subsystem {
        &self.subsystem_b
    }

    pub fn root_token(&self) -> &CancellationToken {
        &self.root_token
    }

    pub fn root_tracker(&self) -> &TaskTracker {
        &self.root_tracker
    }

    pub fn root_active_tasks(&self) -> usize {
        self.root_tracker.len()
    }

    /// Cancels only `SubsystemA`'s child token, closes `SubsystemA`'s tracker,
    /// and waits for `SubsystemA`'s workers to flush and exit.
    pub async fn shutdown_subsystem_a(&self) {
        self.subsystem_a.shutdown().await;
    }

    /// Cancels the root token (propagating to all children), closes all trackers,
    /// and awaits both subsystem trackers and the root tracker until every task exits.
    pub async fn shutdown_all(&self) {
        self.root_token.cancel();

        self.subsystem_a.tracker.close();
        self.subsystem_b.tracker.close();
        self.root_tracker.close();

        self.subsystem_a.tracker.wait().await;
        self.subsystem_b.tracker.wait().await;
        self.root_tracker.wait().await;
    }
}
