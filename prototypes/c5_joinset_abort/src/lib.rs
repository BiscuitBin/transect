//! Prototype c5: Cancel-Safety & Automatic Sibling Abortion (`tokio::task::JoinSet`).
//!
//! Tests whether failing fast on one task inside a [`tokio::task::JoinSet`] cancels
//! remaining in-flight sibling tasks at their next `.await` point and executes
//! synchronous RAII [`Drop`] guards before returning, and contrasts
//! [`JoinSet::shutdown`] against dropping a `JoinSet` without awaiting shutdown,
//! detached nested `tokio::spawn` tasks, and non-cancel-safe versus cancel-safe
//! state commits.

#![forbid(unsafe_code)]

use std::fmt;
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::Barrier;
use tokio::task::{AbortHandle, JoinError, JoinSet};
use tokio::time::sleep;

/// Number of `.await` sleep steps each slow sibling executes.
pub const SIBLING_STEP_COUNT: usize = 10;

/// Duration of each sleep step in a slow sibling (`10 * 50ms = 500ms` total).
pub const SIBLING_STEP_DURATION: Duration = Duration::from_millis(50);

/// Delay before task 0 fails or panics.
pub const FAILURE_DELAY: Duration = Duration::from_millis(30);

/// Shared atomic counters proving non-vacuous lease acquisition, peak concurrency,
/// sleep-step non-progression, sibling non-completion, and RAII cleanup.
#[derive(Debug, Default)]
pub struct LeaseTracker {
    active_leases: AtomicUsize,
    peak_leases: AtomicUsize,
    total_acquired: AtomicUsize,
    total_dropped: AtomicUsize,
    leases_at_failure: AtomicUsize,
    completed_sleep_steps: AtomicUsize,
    completed_siblings: AtomicUsize,
}

impl LeaseTracker {
    /// Creates a new zeroed lease tracker.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Returns the number of currently active leases.
    #[must_use]
    pub fn active_leases(&self) -> usize {
        self.active_leases.load(Ordering::SeqCst)
    }

    /// Returns the maximum number of simultaneously active leases observed.
    #[must_use]
    pub fn peak_leases(&self) -> usize {
        self.peak_leases.load(Ordering::SeqCst)
    }

    /// Returns how many leases were acquired in total.
    #[must_use]
    pub fn total_acquired(&self) -> usize {
        self.total_acquired.load(Ordering::SeqCst)
    }

    /// Returns how many leases were released via `Drop` in total.
    #[must_use]
    pub fn total_dropped(&self) -> usize {
        self.total_dropped.load(Ordering::SeqCst)
    }

    /// Records the current active lease count right before task 0 fails.
    pub fn record_leases_at_failure(&self) {
        let current = self.active_leases.load(Ordering::SeqCst);
        self.leases_at_failure.store(current, Ordering::SeqCst);
    }

    /// Returns the active lease count captured immediately before task 0 failed.
    #[must_use]
    pub fn leases_at_failure(&self) -> usize {
        self.leases_at_failure.load(Ordering::SeqCst)
    }

    /// Records that a slow sibling completed one 50ms sleep step.
    pub fn record_sleep_step_completed(&self) {
        self.completed_sleep_steps.fetch_add(1, Ordering::SeqCst);
    }

    /// Returns the total number of 50ms sleep steps completed across all siblings.
    #[must_use]
    pub fn completed_sleep_steps(&self) -> usize {
        self.completed_sleep_steps.load(Ordering::SeqCst)
    }

    /// Records that a slow sibling ran all the way to completion.
    pub fn record_sibling_completed(&self) {
        self.completed_siblings.fetch_add(1, Ordering::SeqCst);
    }

    /// Returns how many slow siblings completed without being cancelled.
    #[must_use]
    pub fn completed_siblings(&self) -> usize {
        self.completed_siblings.load(Ordering::SeqCst)
    }
}

/// RAII guard representing an acquired resource lease.
///
/// Increments `active_leases` on acquisition and records the drop before
/// decrementing `active_leases` in [`Drop`].
#[derive(Debug)]
pub struct LeaseGuard {
    tracker: Arc<LeaseTracker>,
}

impl LeaseGuard {
    /// Acquires a lease slot and updates peak/total acquisition counters.
    #[must_use]
    pub fn acquire(tracker: Arc<LeaseTracker>) -> Self {
        let prev = tracker.active_leases.fetch_add(1, Ordering::SeqCst);
        let current = prev.saturating_add(1);
        tracker.peak_leases.fetch_max(current, Ordering::SeqCst);
        tracker.total_acquired.fetch_add(1, Ordering::SeqCst);
        Self { tracker }
    }
}

impl Drop for LeaseGuard {
    fn drop(&mut self) {
        // Increment total_dropped BEFORE decrementing active_leases so any reader
        // that observes active_leases == 0 is guaranteed to see the final drop count.
        self.tracker.total_dropped.fetch_add(1, Ordering::SeqCst);
        self.tracker.active_leases.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Error returned by [`run_all_or_cancel`] or [`run_all_or_drop`].
#[derive(Debug)]
pub enum RunError {
    /// A child task returned `Err(msg)`.
    TaskFailed(&'static str),
    /// A child task failed to join (for example, it panicked or was cancelled).
    Join(JoinError),
}

impl RunError {
    /// Returns `true` if the failure came from a task panic.
    #[must_use]
    pub fn is_panic(&self) -> bool {
        matches!(self, Self::Join(err) if err.is_panic())
    }

    /// Returns the underlying [`JoinError`] when the failure is a join error.
    #[must_use]
    pub const fn join_error(&self) -> Option<&JoinError> {
        match self {
            Self::TaskFailed(_) => None,
            Self::Join(err) => Some(err),
        }
    }

    /// Returns the application error message when a task returned `Err(...)`.
    #[must_use]
    pub const fn task_error(&self) -> Option<&'static str> {
        match self {
            Self::TaskFailed(msg) => Some(msg),
            Self::Join(_) => None,
        }
    }
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TaskFailed(msg) => write!(f, "task failed: {msg}"),
            Self::Join(err) => write!(f, "task join error: {err}"),
        }
    }
}

impl std::error::Error for RunError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::TaskFailed(_) => None,
            Self::Join(err) => Some(err),
        }
    }
}

/// Polls all tasks in `join_set` to completion; on the first task error or
/// [`JoinError`] (including panics), calls [`JoinSet::shutdown`] to abort and
/// drain every remaining sibling before returning the error.
///
/// # Errors
///
/// Returns [`RunError::TaskFailed`] if a task returns `Err(...)`, or
/// [`RunError::Join`] if a task panics or is cancelled externally.
pub async fn run_all_or_cancel(
    mut join_set: JoinSet<Result<u32, &'static str>>,
) -> Result<Vec<u32>, RunError> {
    let mut completed = Vec::new();
    while let Some(joined) = join_set.join_next().await {
        match joined {
            Ok(Ok(id)) => completed.push(id),
            Ok(Err(err)) => {
                join_set.shutdown().await;
                return Err(RunError::TaskFailed(err));
            }
            Err(join_err) => {
                join_set.shutdown().await;
                return Err(RunError::Join(join_err));
            }
        }
    }
    Ok(completed)
}

/// Variant of [`run_all_or_cancel`] that drops `join_set` on failure *without*
/// awaiting [`JoinSet::shutdown`].
///
/// Dropping a `JoinSet` drains its handles and calls `abort()` on each without
/// waiting for sibling futures to drop.
///
/// # Errors
///
/// Returns [`RunError::TaskFailed`] if a task returns `Err(...)`, or
/// [`RunError::Join`] if a task panics or is cancelled externally.
pub async fn run_all_or_drop(
    mut join_set: JoinSet<Result<u32, &'static str>>,
) -> Result<Vec<u32>, RunError> {
    let mut completed = Vec::new();
    while let Some(joined) = join_set.join_next().await {
        match joined {
            Ok(Ok(id)) => completed.push(id),
            Ok(Err(err)) => {
                drop(join_set);
                return Err(RunError::TaskFailed(err));
            }
            Err(join_err) => {
                drop(join_set);
                return Err(RunError::Join(join_err));
            }
        }
    }
    Ok(completed)
}

/// Spawns slow sibling tasks (typically IDs `1..=4`) that each acquire a
/// [`LeaseGuard`], synchronize at `ready`, then sleep/yield across multiple
/// `.await` points (~500ms total) before returning `Ok(id)`.
///
/// Returns the [`AbortHandle`] for each spawned sibling so callers can inspect
/// task completion state directly.
pub fn spawn_slow_siblings(
    join_set: &mut JoinSet<Result<u32, &'static str>>,
    ids: RangeInclusive<u32>,
    tracker: &Arc<LeaseTracker>,
    ready: &Arc<Barrier>,
) -> Vec<AbortHandle> {
    let mut handles = Vec::new();
    for id in ids {
        let tracker = Arc::clone(tracker);
        let ready = Arc::clone(ready);
        let handle = join_set.spawn(async move {
            let _guard = LeaseGuard::acquire(Arc::clone(&tracker));
            ready.wait().await;
            for _ in 0..SIBLING_STEP_COUNT {
                sleep(SIBLING_STEP_DURATION).await;
                tracker.record_sleep_step_completed();
                tokio::task::yield_now().await;
            }
            tracker.record_sibling_completed();
            Ok(id)
        });
        handles.push(handle);
    }
    handles
}

/// Spawns task 0, which acquires a [`LeaseGuard`], synchronizes at `ready`,
/// sleeps [`FAILURE_DELAY`], records `leases_at_failure`, and returns
/// `Err("upstream failure")`.
///
/// Returns the [`AbortHandle`] for the spawned task.
pub fn spawn_failing_task_0(
    join_set: &mut JoinSet<Result<u32, &'static str>>,
    tracker: &Arc<LeaseTracker>,
    ready: &Arc<Barrier>,
) -> AbortHandle {
    let tracker = Arc::clone(tracker);
    let ready = Arc::clone(ready);
    join_set.spawn(async move {
        let _guard = LeaseGuard::acquire(Arc::clone(&tracker));
        ready.wait().await;
        sleep(FAILURE_DELAY).await;
        tracker.record_leases_at_failure();
        Err("upstream failure")
    })
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "test assertions verify prototype hypotheses"
)]
mod tests {
    use std::collections::{BTreeSet, VecDeque};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use tokio::runtime::Handle;
    use tokio::sync::{Barrier, Mutex, mpsc};
    use tokio::task::{AbortHandle, JoinHandle, JoinSet};
    use tokio::time::sleep;

    use super::{
        FAILURE_DELAY, LeaseGuard, LeaseTracker, RunError, SIBLING_STEP_COUNT,
        SIBLING_STEP_DURATION, run_all_or_cancel, run_all_or_drop, spawn_failing_task_0,
        spawn_slow_siblings,
    };

    const MAX_ABORT_ELAPSED: Duration = Duration::from_millis(250);
    const MAX_DROP_CLEANUP_WAIT: Duration = Duration::from_secs(5);

    fn spawn_panicking_task_0(
        join_set: &mut JoinSet<Result<u32, &'static str>>,
        tracker: &Arc<LeaseTracker>,
        ready: &Arc<Barrier>,
    ) -> AbortHandle {
        let tracker = Arc::clone(tracker);
        let ready = Arc::clone(ready);
        join_set.spawn(async move {
            let _guard = LeaseGuard::acquire(Arc::clone(&tracker));
            ready.wait().await;
            sleep(FAILURE_DELAY).await;
            tracker.record_leases_at_failure();
            panic!("simulated panic in task 0");
        })
    }

    fn count_finished(handles: &[AbortHandle]) -> usize {
        handles.iter().filter(|h| h.is_finished()).count()
    }

    async fn wait_for_drop_cleanup(
        tracker: &LeaseTracker,
        handles: &[AbortHandle],
        after_drop: Instant,
        context: &str,
    ) -> (Duration, usize) {
        let mut yields = 0usize;
        while tracker.active_leases() > 0 || !handles.iter().all(AbortHandle::is_finished) {
            assert!(
                after_drop.elapsed() < MAX_DROP_CLEANUP_WAIT,
                "{context}: drop cleanup did not finish within {MAX_DROP_CLEANUP_WAIT:?} \
                 (active_leases={}, finished={}/{})",
                tracker.active_leases(),
                count_finished(handles),
                handles.len()
            );
            tokio::task::yield_now().await;
            yields += 1;
        }
        (after_drop.elapsed(), yields)
    }

    // -------------------------------------------------------------------------
    // Required Test 1: Task 0 returns Err("upstream failure")
    // -------------------------------------------------------------------------
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn required_error_aborts_siblings_and_releases_leases() {
        let tracker = LeaseTracker::new();
        let ready = Arc::new(Barrier::new(5));
        let mut join_set = JoinSet::new();

        let mut handles = spawn_slow_siblings(&mut join_set, 1..=4, &tracker, &ready);
        handles.push(spawn_failing_task_0(&mut join_set, &tracker, &ready));

        let start = Instant::now();
        let result = run_all_or_cancel(join_set).await;
        let elapsed = start.elapsed();
        let immediate_leases = tracker.active_leases();
        let immediate_finished = count_finished(&handles);
        let alive_tasks = Handle::current().metrics().num_alive_tasks();

        println!(
            "ELAPSED_MS required_error_aborts_siblings_and_releases_leases {:.3}",
            elapsed.as_secs_f64() * 1000.0
        );
        println!(
            "ALIVE_TASKS required_error_aborts_siblings_and_releases_leases \
             finished_immediately={immediate_finished}/5 num_alive_tasks={alive_tasks}"
        );

        // Immediate post-return lease check (no sleep or yield in between).
        assert_eq!(
            immediate_leases, 0,
            "active_leases must be 0 immediately after run_all_or_cancel returns"
        );
        assert!(
            elapsed < MAX_ABORT_ELAPSED,
            "expected run_all_or_cancel to finish in < 250ms, took {elapsed:?}"
        );

        let err = result.expect_err("task 0 error must cause run_all_or_cancel to return Err");
        assert_eq!(err.task_error(), Some("upstream failure"));
        assert!(!err.is_panic());

        // Non-vacuous proof: all 5 leases were held simultaneously before failure,
        // all 5 guards ran Drop, and none of tasks 1..=4 completed or finished even one 50ms step.
        assert_eq!(tracker.total_acquired(), 5);
        assert_eq!(tracker.peak_leases(), 5);
        assert_eq!(tracker.leases_at_failure(), 5);
        assert_eq!(tracker.total_dropped(), 5);
        assert_eq!(tracker.completed_sleep_steps(), 0);
        assert_eq!(tracker.completed_siblings(), 0);

        // Direct task-completion check on every AbortHandle immediately after return.
        assert_eq!(
            immediate_finished, 5,
            "all 5 AbortHandles must report is_finished() immediately after shutdown().await"
        );
    }

    // -------------------------------------------------------------------------
    // Required Test 2: Task 0 panics
    // -------------------------------------------------------------------------
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn required_panic_aborts_siblings_and_releases_leases() {
        let tracker = LeaseTracker::new();
        let ready = Arc::new(Barrier::new(5));
        let mut join_set = JoinSet::new();

        let mut handles = spawn_slow_siblings(&mut join_set, 1..=4, &tracker, &ready);
        handles.push(spawn_panicking_task_0(&mut join_set, &tracker, &ready));

        let start = Instant::now();
        let result = run_all_or_cancel(join_set).await;
        let elapsed = start.elapsed();
        let immediate_leases = tracker.active_leases();
        let immediate_finished = count_finished(&handles);
        let alive_tasks = Handle::current().metrics().num_alive_tasks();

        println!(
            "ELAPSED_MS required_panic_aborts_siblings_and_releases_leases {:.3}",
            elapsed.as_secs_f64() * 1000.0
        );
        println!(
            "ALIVE_TASKS required_panic_aborts_siblings_and_releases_leases \
             finished_immediately={immediate_finished}/5 num_alive_tasks={alive_tasks}"
        );

        // Immediate post-return lease check (no sleep or yield in between).
        assert_eq!(
            immediate_leases, 0,
            "active_leases must be 0 immediately after run_all_or_cancel returns"
        );
        assert!(
            elapsed < MAX_ABORT_ELAPSED,
            "expected run_all_or_cancel to finish in < 250ms, took {elapsed:?}"
        );

        let err = result.expect_err("task 0 panic must cause run_all_or_cancel to return Err");
        let join_err = err
            .join_error()
            .expect("panic variant must return RunError::Join(JoinError)");
        assert!(
            join_err.is_panic(),
            "JoinError must report is_panic() == true, got: {join_err}"
        );
        assert!(err.is_panic());

        // Non-vacuous proof: all 5 leases were held simultaneously before panic,
        // all 5 guards ran Drop, and none of tasks 1..=4 completed or finished even one 50ms step.
        assert_eq!(tracker.total_acquired(), 5);
        assert_eq!(tracker.peak_leases(), 5);
        assert_eq!(tracker.leases_at_failure(), 5);
        assert_eq!(tracker.total_dropped(), 5);
        assert_eq!(tracker.completed_sleep_steps(), 0);
        assert_eq!(tracker.completed_siblings(), 0);

        // Direct task-completion check on every AbortHandle immediately after return.
        assert_eq!(
            immediate_finished, 5,
            "all 5 AbortHandles must report is_finished() immediately after shutdown().await"
        );
    }

    struct DropTrialResult {
        elapsed_ms: f64,
        immediate_leases: usize,
        immediate_finished: usize,
        alive_tasks_immediate: usize,
        cleanup_us: u128,
        yields: usize,
    }

    async fn run_single_drop_trial(trial: usize, panic_mode: bool) -> DropTrialResult {
        let tracker = LeaseTracker::new();
        let ready = Arc::new(Barrier::new(5));
        let mut join_set = JoinSet::new();

        let mut handles = spawn_slow_siblings(&mut join_set, 1..=4, &tracker, &ready);
        let task0_handle = if panic_mode {
            spawn_panicking_task_0(&mut join_set, &tracker, &ready)
        } else {
            spawn_failing_task_0(&mut join_set, &tracker, &ready)
        };
        handles.push(task0_handle);

        let start = Instant::now();
        let result = run_all_or_drop(join_set).await;
        let elapsed = start.elapsed();
        let after_drop = Instant::now();
        let immediate_leases = tracker.active_leases();
        let immediate_finished = count_finished(&handles);
        let alive_tasks_immediate = Handle::current().metrics().num_alive_tasks();

        assert!(
            elapsed < MAX_ABORT_ELAPSED,
            "trial {trial}: run_all_or_drop took {elapsed:?}"
        );
        if panic_mode {
            let err = result.expect_err("panic trial must return Err");
            let join_err = err
                .join_error()
                .expect("panic trial must return RunError::Join");
            assert!(join_err.is_panic(), "expected panic JoinError: {join_err}");
        } else {
            assert!(matches!(
                result,
                Err(RunError::TaskFailed("upstream failure"))
            ));
        }

        let (cleanup_elapsed, yields) =
            wait_for_drop_cleanup(&tracker, &handles, after_drop, "drop_trial").await;
        let cleanup_us = cleanup_elapsed.as_micros();

        assert_eq!(tracker.total_acquired(), 5);
        assert_eq!(tracker.peak_leases(), 5);
        assert_eq!(tracker.leases_at_failure(), 5);
        assert_eq!(tracker.total_dropped(), 5);
        assert_eq!(tracker.completed_sleep_steps(), 0);
        assert_eq!(tracker.completed_siblings(), 0);
        assert_eq!(count_finished(&handles), 5);

        DropTrialResult {
            elapsed_ms: elapsed.as_secs_f64() * 1000.0,
            immediate_leases,
            immediate_finished,
            alive_tasks_immediate,
            cleanup_us,
            yields,
        }
    }

    struct DropBatchSummary {
        first_elapsed_ms: f64,
        nonzero_immediate_trials: usize,
        min_immediate_leases: usize,
        max_immediate_leases: usize,
        min_immediate_finished: usize,
        max_immediate_finished: usize,
        last_alive_tasks: usize,
        min_us: u128,
        median_us: u128,
        max_us: u128,
        total_yields: usize,
        max_yields: usize,
    }

    async fn run_drop_batch(trials: usize, panic_mode: bool) -> DropBatchSummary {
        let mut nonzero_immediate_trials = 0usize;
        let mut min_immediate_leases = usize::MAX;
        let mut max_immediate_leases = 0usize;
        let mut min_immediate_finished = usize::MAX;
        let mut max_immediate_finished = 0usize;
        let mut last_alive_tasks = 0usize;
        let mut cleanup_latencies_us: Vec<u128> = Vec::with_capacity(trials);
        let mut total_yields = 0usize;
        let mut max_yields = 0usize;
        let mut first_elapsed_ms: Option<f64> = None;

        for trial in 0..trials {
            let run = run_single_drop_trial(trial, panic_mode).await;
            first_elapsed_ms.get_or_insert(run.elapsed_ms);
            min_immediate_leases = min_immediate_leases.min(run.immediate_leases);
            max_immediate_leases = max_immediate_leases.max(run.immediate_leases);
            min_immediate_finished = min_immediate_finished.min(run.immediate_finished);
            max_immediate_finished = max_immediate_finished.max(run.immediate_finished);
            last_alive_tasks = run.alive_tasks_immediate;
            nonzero_immediate_trials += usize::from(run.immediate_leases > 0);
            cleanup_latencies_us.push(run.cleanup_us);
            total_yields += run.yields;
            max_yields = max_yields.max(run.yields);
        }

        cleanup_latencies_us.sort_unstable();
        DropBatchSummary {
            first_elapsed_ms: first_elapsed_ms.expect("trials > 0"),
            nonzero_immediate_trials,
            min_immediate_leases,
            max_immediate_leases,
            min_immediate_finished,
            max_immediate_finished,
            last_alive_tasks,
            min_us: cleanup_latencies_us[0],
            median_us: cleanup_latencies_us[trials / 2],
            max_us: cleanup_latencies_us[trials - 1],
            total_yields,
            max_yields,
        }
    }

    // -------------------------------------------------------------------------
    // Extra Test 1: Dropping JoinSet WITHOUT shutdown().await (idle siblings, Err)
    // -------------------------------------------------------------------------
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn extra_drop_without_shutdown_idle_siblings() {
        const TRIALS: usize = 20;
        let s = run_drop_batch(TRIALS, false).await;

        println!(
            "ELAPSED_MS extra_drop_without_shutdown_idle_siblings {:.3}",
            s.first_elapsed_ms
        );
        println!(
            "DROP_WITHOUT_SHUTDOWN_IDLE trials={TRIALS} nonzero_immediate={}/{TRIALS} \
             min_immediate_leases={} max_immediate_leases={} \
             immediate_finished_min={}/5 immediate_finished_max={}/5 \
             last_num_alive_tasks={} cleanup_us_min={} cleanup_us_median={} cleanup_us_max={} \
             total_yields={} max_yields={}",
            s.nonzero_immediate_trials,
            s.min_immediate_leases,
            s.max_immediate_leases,
            s.min_immediate_finished,
            s.max_immediate_finished,
            s.last_alive_tasks,
            s.min_us,
            s.median_us,
            s.max_us,
            s.total_yields,
            s.max_yields,
        );
    }

    // -------------------------------------------------------------------------
    // Extra Test 2 (R5): Dropping JoinSet WITHOUT shutdown().await on task panic
    // -------------------------------------------------------------------------
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn extra_drop_without_shutdown_on_panic() {
        const TRIALS: usize = 10;
        let s = run_drop_batch(TRIALS, true).await;

        println!(
            "ELAPSED_MS extra_drop_without_shutdown_on_panic {:.3}",
            s.first_elapsed_ms
        );
        println!(
            "DROP_WITHOUT_SHUTDOWN_PANIC trials={TRIALS} nonzero_immediate={}/{TRIALS} \
             min_immediate_leases={} max_immediate_leases={} \
             immediate_finished_min={}/5 immediate_finished_max={}/5 \
             last_num_alive_tasks={} cleanup_us_min={} cleanup_us_median={} cleanup_us_max={} \
             total_yields={} max_yields={}",
            s.nonzero_immediate_trials,
            s.min_immediate_leases,
            s.max_immediate_leases,
            s.min_immediate_finished,
            s.max_immediate_finished,
            s.last_alive_tasks,
            s.min_us,
            s.median_us,
            s.max_us,
            s.total_yields,
            s.max_yields,
        );
    }

    // -------------------------------------------------------------------------
    // Extra Test 3 (R2): Drop without shutdown vs shutdown().await when task 1
    //                    is deterministically mid-poll in a synchronous step
    // -------------------------------------------------------------------------
    #[derive(Default)]
    struct MidPollProbes {
        in_sync_step: AtomicBool,
        task1_in_sync_at_failure: AtomicBool,
        task1_lease_dropped: AtomicBool,
    }

    struct Task1DropMarker(Arc<MidPollProbes>);

    impl Drop for Task1DropMarker {
        fn drop(&mut self) {
            self.0.task1_lease_dropped.store(true, Ordering::SeqCst);
        }
    }

    struct MidPollScenario {
        tracker: Arc<LeaseTracker>,
        probes: Arc<MidPollProbes>,
        handles: Vec<AbortHandle>,
        join_set: JoinSet<Result<u32, &'static str>>,
    }

    fn build_mid_poll_scenario() -> MidPollScenario {
        const SYNC_STEP: Duration = Duration::from_millis(60);
        const EARLY_FAILURE: Duration = Duration::from_millis(10);

        let tracker = LeaseTracker::new();
        let probes = Arc::new(MidPollProbes::default());
        let ready = Arc::new(Barrier::new(5));
        let mut join_set = JoinSet::new();
        let mut handles = Vec::with_capacity(5);

        // Task 1: mid-poll synchronous step before next .await, tracked specifically via probes.
        // Declared order ensures _lease drops BEFORE _t1_probe_guard sets task1_lease_dropped.
        let t1_tracker = Arc::clone(&tracker);
        let t1_probes = Arc::clone(&probes);
        let t1_ready = Arc::clone(&ready);
        let t1_dropped_bridge = Arc::clone(&t1_probes);
        handles.push(join_set.spawn(async move {
            let _t1_probe_guard = Task1DropMarker(Arc::clone(&t1_dropped_bridge));
            let _lease = LeaseGuard::acquire(Arc::clone(&t1_tracker));
            t1_ready.wait().await;
            t1_probes.in_sync_step.store(true, Ordering::SeqCst);
            // Intentional blocking sleep to hold a worker thread mid-poll so we
            // observe cancellation waiting for the poll to yield.
            std::thread::sleep(SYNC_STEP);
            t1_probes.in_sync_step.store(false, Ordering::SeqCst);
            for _ in 0..SIBLING_STEP_COUNT {
                sleep(SIBLING_STEP_DURATION).await;
                t1_tracker.record_sleep_step_completed();
            }
            t1_tracker.record_sibling_completed();
            Ok(1)
        }));

        handles.extend(spawn_slow_siblings(&mut join_set, 2..=4, &tracker, &ready));

        // Task 0: waits via timer polls until task 1 enters its 60ms synchronous step,
        // sleeps 10ms, records whether task 1 is still in its sync step, and fails.
        let t0_tracker = Arc::clone(&tracker);
        let t0_probes = Arc::clone(&probes);
        let t0_ready = Arc::clone(&ready);
        handles.push(join_set.spawn(async move {
            let _guard = LeaseGuard::acquire(Arc::clone(&t0_tracker));
            t0_ready.wait().await;
            while !t0_probes.in_sync_step.load(Ordering::SeqCst) {
                sleep(Duration::from_millis(1)).await;
            }
            sleep(EARLY_FAILURE).await;
            let t1_in_sync = t0_probes.in_sync_step.load(Ordering::SeqCst);
            t0_probes
                .task1_in_sync_at_failure
                .store(t1_in_sync, Ordering::SeqCst);
            t0_tracker.record_leases_at_failure();
            Err("upstream failure")
        }));

        MidPollScenario {
            tracker,
            probes,
            handles,
            join_set,
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn extra_drop_vs_shutdown_when_sibling_is_mid_poll() {
        // Part A: drop(join_set) WITHOUT shutdown().await
        let drop_sc = build_mid_poll_scenario();
        let drop_start = Instant::now();
        let drop_res = run_all_or_drop(drop_sc.join_set).await;
        let drop_elapsed = drop_start.elapsed();
        let after_drop = Instant::now();
        let drop_immediate_leases = drop_sc.tracker.active_leases();
        let drop_t1_dropped_immediately = drop_sc.probes.task1_lease_dropped.load(Ordering::SeqCst);
        let drop_immediate_finished = count_finished(&drop_sc.handles);
        let drop_alive_tasks = Handle::current().metrics().num_alive_tasks();

        let (drop_cleanup, _) = wait_for_drop_cleanup(
            &drop_sc.tracker,
            &drop_sc.handles,
            after_drop,
            "mid_poll_drop",
        )
        .await;
        let drop_cleanup_ms = drop_cleanup.as_secs_f64() * 1000.0;

        assert!(matches!(
            drop_res,
            Err(RunError::TaskFailed("upstream failure"))
        ));
        assert!(drop_elapsed < MAX_ABORT_ELAPSED);
        assert!(
            drop_sc
                .probes
                .task1_in_sync_at_failure
                .load(Ordering::SeqCst),
            "drop half: task 1 must still be inside its synchronous step when task 0 fails"
        );
        assert!(
            !drop_t1_dropped_immediately,
            "drop half: task 1's own lease must still be held immediately after drop returns"
        );
        assert!(drop_immediate_leases >= 1);
        assert!(
            drop_sc.probes.task1_lease_dropped.load(Ordering::SeqCst),
            "drop half: task 1's lease must eventually drop"
        );
        assert_eq!(drop_sc.tracker.total_acquired(), 5);
        assert_eq!(drop_sc.tracker.leases_at_failure(), 5);
        assert_eq!(drop_sc.tracker.total_dropped(), 5);
        assert_eq!(drop_sc.tracker.completed_siblings(), 0);
        assert_eq!(count_finished(&drop_sc.handles), 5);

        // Part B: join_set.shutdown().await
        let shut_sc = build_mid_poll_scenario();
        let shutdown_start = Instant::now();
        let shutdown_res = run_all_or_cancel(shut_sc.join_set).await;
        let shutdown_elapsed = shutdown_start.elapsed();
        let shutdown_immediate_leases = shut_sc.tracker.active_leases();
        let shutdown_t1_dropped_immediately =
            shut_sc.probes.task1_lease_dropped.load(Ordering::SeqCst);
        let shutdown_immediate_finished = count_finished(&shut_sc.handles);
        let shutdown_alive_tasks = Handle::current().metrics().num_alive_tasks();

        println!(
            "ELAPSED_MS extra_drop_vs_shutdown_when_sibling_is_mid_poll {:.3}",
            shutdown_elapsed.as_secs_f64() * 1000.0
        );
        println!(
            "MID_POLL_COMPARISON drop_elapsed_ms={:.3} drop_t1_dropped_immediate={drop_t1_dropped_immediately} \
             drop_immediate_leases={drop_immediate_leases} drop_immediate_finished={drop_immediate_finished}/5 \
             drop_cleanup_after_return_ms={drop_cleanup_ms:.3} drop_alive_tasks={drop_alive_tasks} \
             shutdown_elapsed_ms={:.3} shutdown_t1_dropped_immediate={shutdown_t1_dropped_immediately} \
             shutdown_immediate_leases={shutdown_immediate_leases} shutdown_immediate_finished={shutdown_immediate_finished}/5 \
             shutdown_alive_tasks={shutdown_alive_tasks}",
            drop_elapsed.as_secs_f64() * 1000.0,
            shutdown_elapsed.as_secs_f64() * 1000.0,
        );

        assert!(matches!(
            shutdown_res,
            Err(RunError::TaskFailed("upstream failure"))
        ));
        assert!(shutdown_elapsed < MAX_ABORT_ELAPSED);
        assert!(
            shut_sc
                .probes
                .task1_in_sync_at_failure
                .load(Ordering::SeqCst),
            "shutdown half: task 1 must still be inside its synchronous step when task 0 fails"
        );
        assert!(
            shutdown_t1_dropped_immediately,
            "shutdown half: task 1's own lease must already be released when shutdown().await returns"
        );
        assert_eq!(shutdown_immediate_leases, 0);
        assert_eq!(shutdown_immediate_finished, 5);
        assert_eq!(shut_sc.tracker.total_acquired(), 5);
        assert_eq!(shut_sc.tracker.leases_at_failure(), 5);
        assert_eq!(shut_sc.tracker.total_dropped(), 5);
        assert_eq!(shut_sc.tracker.completed_siblings(), 0);
    }

    // -------------------------------------------------------------------------
    // Extra Test 4 (R6): Nested detached tokio::spawn grandchild outlives
    //                    JoinSet::shutdown().await
    // -------------------------------------------------------------------------
    fn spawn_detached_grandchild(
        gc_tracker: Arc<LeaseTracker>,
        gc_ready: Arc<Barrier>,
    ) -> JoinHandle<()> {
        tokio::spawn(async move {
            let _gc_guard = LeaseGuard::acquire(Arc::clone(&gc_tracker));
            gc_ready.wait().await;
            for _ in 0..SIBLING_STEP_COUNT {
                sleep(SIBLING_STEP_DURATION).await;
                gc_tracker.record_sleep_step_completed();
            }
            gc_tracker.record_sibling_completed();
        })
    }

    fn spawn_parent_with_detached_grandchild(
        join_set: &mut JoinSet<Result<u32, &'static str>>,
        direct_tracker: Arc<LeaseTracker>,
        grandchild_tracker: Arc<LeaseTracker>,
        ready: Arc<Barrier>,
        gc_handle_tx: tokio::sync::oneshot::Sender<JoinHandle<()>>,
    ) -> AbortHandle {
        join_set.spawn(async move {
            let _direct_guard = LeaseGuard::acquire(Arc::clone(&direct_tracker));
            let gc_handle = spawn_detached_grandchild(grandchild_tracker, Arc::clone(&ready));
            let _ = gc_handle_tx.send(gc_handle);
            ready.wait().await;
            for _ in 0..SIBLING_STEP_COUNT {
                sleep(SIBLING_STEP_DURATION).await;
                direct_tracker.record_sleep_step_completed();
            }
            direct_tracker.record_sibling_completed();
            Ok(1)
        })
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn extra_nested_detached_spawn_survives_joinset_shutdown() {
        let direct_tracker = LeaseTracker::new();
        let grandchild_tracker = LeaseTracker::new();
        // 5 direct tasks in JoinSet + 1 detached grandchild spawned by task 1.
        let ready = Arc::new(Barrier::new(6));
        let (gc_handle_tx, gc_handle_rx) = tokio::sync::oneshot::channel::<JoinHandle<()>>();
        let mut join_set = JoinSet::new();
        let mut direct_handles = Vec::with_capacity(5);

        direct_handles.push(spawn_parent_with_detached_grandchild(
            &mut join_set,
            Arc::clone(&direct_tracker),
            Arc::clone(&grandchild_tracker),
            Arc::clone(&ready),
            gc_handle_tx,
        ));

        direct_handles.extend(spawn_slow_siblings(
            &mut join_set,
            2..=4,
            &direct_tracker,
            &ready,
        ));
        direct_handles.push(spawn_failing_task_0(&mut join_set, &direct_tracker, &ready));

        let start = Instant::now();
        let result = run_all_or_cancel(join_set).await;
        let elapsed = start.elapsed();
        let after_shutdown = Instant::now();
        let direct_leases_immediate = direct_tracker.active_leases();
        let direct_finished_immediate = count_finished(&direct_handles);
        let grandchild_leases_immediate = grandchild_tracker.active_leases();
        let alive_tasks_after_shutdown = Handle::current().metrics().num_alive_tasks();

        let gc_handle = gc_handle_rx
            .await
            .expect("task 1 spawned and sent grandchild handle before barrier");
        let gc_finished_immediate = gc_handle.is_finished();

        // Await the detached grandchild to measure how long it keeps running after shutdown().
        gc_handle
            .await
            .expect("detached grandchild completes without panic");
        let gc_survived_ms = after_shutdown.elapsed().as_secs_f64() * 1000.0;

        println!(
            "ELAPSED_MS extra_nested_detached_spawn_survives_joinset_shutdown {:.3}",
            elapsed.as_secs_f64() * 1000.0
        );
        println!(
            "NESTED_DETACHED direct_leases_immediate={direct_leases_immediate} \
             direct_finished_immediate={direct_finished_immediate}/5 \
             grandchild_leases_immediate={grandchild_leases_immediate} \
             grandchild_finished_immediate={gc_finished_immediate} \
             grandchild_survived_ms={gc_survived_ms:.3} \
             grandchild_completed={} grandchild_sleep_steps={} \
             num_alive_tasks_after_shutdown={alive_tasks_after_shutdown}",
            grandchild_tracker.completed_siblings(),
            grandchild_tracker.completed_sleep_steps(),
        );

        assert!(elapsed < MAX_ABORT_ELAPSED);
        assert!(matches!(
            result,
            Err(RunError::TaskFailed("upstream failure"))
        ));
        // Direct JoinSet tasks were aborted and cleaned up before shutdown().await returned.
        assert_eq!(direct_leases_immediate, 0);
        assert_eq!(direct_finished_immediate, 5);
        assert_eq!(direct_tracker.total_acquired(), 5);
        assert_eq!(direct_tracker.leases_at_failure(), 5);
        assert_eq!(direct_tracker.total_dropped(), 5);
        assert_eq!(direct_tracker.completed_siblings(), 0);
        // Detached grandchild was NOT aborted by JoinSet::shutdown().await and ran to completion.
        assert_eq!(grandchild_leases_immediate, 1);
        assert!(!gc_finished_immediate);
        assert_eq!(grandchild_tracker.total_acquired(), 1);
        assert_eq!(grandchild_tracker.completed_siblings(), 1);
        assert_eq!(
            grandchild_tracker.completed_sleep_steps(),
            SIBLING_STEP_COUNT
        );
        assert_eq!(grandchild_tracker.active_leases(), 0);
        assert_eq!(grandchild_tracker.total_dropped(), 1);
    }

    // -------------------------------------------------------------------------
    // Extra Test 5: Non-cancel-safe consume-then-await state commit under abort
    //   Shows:
    //   (a) Consuming from an mpsc channel and partially mutating a tokio::sync::Mutex
    //       before an .await point loses items and leaves torn state on abort.
    //   (b) Holding a tokio::sync::MutexGuard across an .await point does NOT
    //       deadlock on abort (Drop unlocks it), yet leaves the partial write intact.
    // -------------------------------------------------------------------------
    #[derive(Debug, Default)]
    struct NonCancelSafeLog {
        started: usize,
        finished: usize,
        committed: Vec<u32>,
    }

    #[derive(Debug, Default)]
    struct HeldGuardState {
        begin_count: usize,
        end_count: usize,
    }

    fn spawn_non_cancel_safe_worker_with_held_mutex(
        join_set: &mut JoinSet<Result<u32, &'static str>>,
        rx: Arc<Mutex<mpsc::Receiver<u32>>>,
        log: Arc<Mutex<NonCancelSafeLog>>,
        held_mutex: Arc<Mutex<HeldGuardState>>,
        ready: Arc<Barrier>,
    ) {
        join_set.spawn(async move {
            let item = rx
                .lock()
                .await
                .recv()
                .await
                .expect("4 items were enqueued for 4 siblings");
            log.lock().await.started += 1;

            // Hold a separate tokio::sync::MutexGuard across the .await point.
            let mut held = held_mutex.lock().await;
            held.begin_count += 1;
            ready.wait().await;
            for _ in 0..SIBLING_STEP_COUNT {
                sleep(SIBLING_STEP_DURATION).await;
            }
            // Never reached when aborted:
            held.end_count += 1;
            drop(held);
            let mut guard = log.lock().await;
            guard.committed.push(item);
            guard.finished += 1;
            Ok(1)
        });
    }

    fn spawn_non_cancel_safe_worker(
        join_set: &mut JoinSet<Result<u32, &'static str>>,
        id: u32,
        rx: Arc<Mutex<mpsc::Receiver<u32>>>,
        log: Arc<Mutex<NonCancelSafeLog>>,
        ready: Arc<Barrier>,
    ) {
        join_set.spawn(async move {
            let item = rx
                .lock()
                .await
                .recv()
                .await
                .expect("4 items were enqueued for 4 siblings");
            log.lock().await.started += 1;
            ready.wait().await;
            for _ in 0..SIBLING_STEP_COUNT {
                sleep(SIBLING_STEP_DURATION).await;
            }
            let mut guard = log.lock().await;
            guard.committed.push(item);
            guard.finished += 1;
            Ok(id)
        });
    }

    async fn count_remaining_in_channel(rx: &Mutex<mpsc::Receiver<u32>>) -> usize {
        let mut count = 0usize;
        let mut rx_guard = rx.lock().await;
        while rx_guard.try_recv().is_ok() {
            count += 1;
        }
        count
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn extra_non_cancel_safe_commit_loses_items_and_leaves_torn_state() {
        let (tx, rx) = mpsc::channel::<u32>(8);
        for item in 1..=4 {
            tx.send(item).await.expect("channel has capacity 8");
        }
        drop(tx);

        let rx = Arc::new(Mutex::new(rx));
        let log = Arc::new(Mutex::new(NonCancelSafeLog::default()));
        let held_mutex = Arc::new(Mutex::new(HeldGuardState::default()));
        let ready = Arc::new(Barrier::new(5));
        let mut join_set = JoinSet::new();

        spawn_non_cancel_safe_worker_with_held_mutex(
            &mut join_set,
            Arc::clone(&rx),
            Arc::clone(&log),
            Arc::clone(&held_mutex),
            Arc::clone(&ready),
        );
        for id in 2..=4 {
            spawn_non_cancel_safe_worker(
                &mut join_set,
                id,
                Arc::clone(&rx),
                Arc::clone(&log),
                Arc::clone(&ready),
            );
        }

        let t0_ready = Arc::clone(&ready);
        join_set.spawn(async move {
            t0_ready.wait().await;
            sleep(FAILURE_DELAY).await;
            Err("upstream failure")
        });

        let start = Instant::now();
        let result = run_all_or_cancel(join_set).await;
        let elapsed = start.elapsed();

        println!(
            "ELAPSED_MS extra_non_cancel_safe_commit_loses_items_and_leaves_torn_state {:.3}",
            elapsed.as_secs_f64() * 1000.0
        );

        assert!(elapsed < MAX_ABORT_ELAPSED);
        assert!(matches!(
            result,
            Err(RunError::TaskFailed("upstream failure"))
        ));

        let remaining_in_channel = count_remaining_in_channel(&rx).await;
        let log_guard = log.lock().await;
        assert_eq!(
            remaining_in_channel, 0,
            "all 4 items were popped before abort"
        );
        assert_eq!(
            log_guard.started, 4,
            "all 4 siblings started partial state update"
        );
        assert_eq!(log_guard.finished, 0, "none finished committing");
        assert_eq!(log_guard.committed.len(), 0, "none reached committed log");
        assert_ne!(
            remaining_in_channel + log_guard.committed.len(),
            4,
            "non-cancel-safe consume-then-await flow violated item conservation (4 items lost)"
        );

        // Prove tokio::sync::MutexGuard held across .await was unlocked on abort,
        // NOT deadlocked, yet left torn state (begin_count == 1, end_count == 0).
        let held_guard = held_mutex
            .try_lock()
            .expect("aborted task's tokio::sync::MutexGuard must be unlocked on Drop");
        assert_eq!(held_guard.begin_count, 1);
        assert_eq!(held_guard.end_count, 0);

        println!(
            "NON_CANCEL_SAFE remaining_in_channel={remaining_in_channel} committed={} \
             started={} finished={} held_mutex_unlocked=true held_begin={} held_end={}",
            log_guard.committed.len(),
            log_guard.started,
            log_guard.finished,
            held_guard.begin_count,
            held_guard.end_count,
        );
    }

    // -------------------------------------------------------------------------
    // Extra Test 6: Cancel-safe state commit under abort (all 4 workers aborted)
    // -------------------------------------------------------------------------
    #[derive(Debug)]
    struct CancelSafeStore {
        pending: VecDeque<u32>,
        committed: Vec<u32>,
    }

    struct CancelSafeContext {
        store: Arc<Mutex<CancelSafeStore>>,
        out_tx: mpsc::Sender<u32>,
        tracker: Arc<LeaseTracker>,
        ready: Arc<Barrier>,
    }

    fn spawn_cancel_safe_worker(
        join_set: &mut JoinSet<Result<u32, &'static str>>,
        slot_idx: usize,
        id: u32,
        ctx: &CancelSafeContext,
    ) -> AbortHandle {
        let store = Arc::clone(&ctx.store);
        let out_tx = ctx.out_tx.clone();
        let tracker = Arc::clone(&ctx.tracker);
        let ready = Arc::clone(&ctx.ready);
        join_set.spawn(async move {
            let _guard = LeaseGuard::acquire(Arc::clone(&tracker));

            let item = store
                .lock()
                .await
                .pending
                .get(slot_idx)
                .copied()
                .expect("slot exists");

            let permit = out_tx
                .reserve_owned()
                .await
                .expect("receiver is alive during run");

            ready.wait().await;

            for _ in 0..SIBLING_STEP_COUNT {
                sleep(SIBLING_STEP_DURATION).await;
                tracker.record_sleep_step_completed();
            }

            // Atomic synchronous commit point (no .await inside):
            let mut guard = store.lock().await;
            if let Some(pos) = guard.pending.iter().position(|&v| v == item) {
                guard.pending.remove(pos);
                guard.committed.push(item);
            }
            drop(guard);
            permit.send(item);
            tracker.record_sibling_completed();
            Ok(id)
        })
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn extra_cancel_safe_commit_preserves_invariants_on_abort() {
        let store = Arc::new(Mutex::new(CancelSafeStore {
            pending: VecDeque::from([1, 2, 3, 4]),
            committed: Vec::new(),
        }));
        let (out_tx, mut out_rx) = mpsc::channel::<u32>(4);
        let tracker = LeaseTracker::new();
        let capacity_at_failure = Arc::new(AtomicUsize::new(usize::MAX));
        let ready = Arc::new(Barrier::new(5));
        let mut join_set = JoinSet::new();
        let ctx = CancelSafeContext {
            store: Arc::clone(&store),
            out_tx: out_tx.clone(),
            tracker: Arc::clone(&tracker),
            ready: Arc::clone(&ready),
        };

        for (slot_idx, id) in (1..=4_u32).enumerate() {
            spawn_cancel_safe_worker(&mut join_set, slot_idx, id, &ctx);
        }

        let t0_tracker = Arc::clone(&tracker);
        let t0_out_tx = out_tx.clone();
        let t0_cap = Arc::clone(&capacity_at_failure);
        let t0_ready = Arc::clone(&ready);
        join_set.spawn(async move {
            let _guard = LeaseGuard::acquire(Arc::clone(&t0_tracker));
            t0_ready.wait().await;
            sleep(FAILURE_DELAY).await;
            t0_tracker.record_leases_at_failure();
            t0_cap.store(t0_out_tx.capacity(), Ordering::SeqCst);
            Err("upstream failure")
        });

        let start = Instant::now();
        let result = run_all_or_cancel(join_set).await;
        let elapsed = start.elapsed();
        let immediate_leases = tracker.active_leases();

        println!(
            "ELAPSED_MS extra_cancel_safe_commit_preserves_invariants_on_abort {:.3}",
            elapsed.as_secs_f64() * 1000.0
        );

        assert_eq!(immediate_leases, 0);
        assert!(elapsed < MAX_ABORT_ELAPSED);
        assert!(matches!(
            result,
            Err(RunError::TaskFailed("upstream failure"))
        ));

        assert_eq!(tracker.peak_leases(), 5);
        assert_eq!(tracker.leases_at_failure(), 5);
        assert_eq!(capacity_at_failure.load(Ordering::SeqCst), 0);
        assert_eq!(tracker.total_dropped(), 5);
        assert_eq!(tracker.completed_siblings(), 0);

        let store_guard = store.lock().await;
        let pending_set: BTreeSet<u32> = store_guard.pending.iter().copied().collect();
        let committed_set: BTreeSet<u32> = store_guard.committed.iter().copied().collect();
        assert_eq!(pending_set, BTreeSet::from([1, 2, 3, 4]));
        assert!(committed_set.is_empty());
        assert_eq!(out_tx.capacity(), out_tx.max_capacity());
        assert!(out_rx.try_recv().is_err());

        println!(
            "CANCEL_SAFE pending={} committed={} capacity_at_failure={} restored_channel_capacity={}/{} active_leases={immediate_leases}",
            store_guard.pending.len(),
            store_guard.committed.len(),
            capacity_at_failure.load(Ordering::SeqCst),
            out_tx.capacity(),
            out_tx.max_capacity(),
        );
    }

    // -------------------------------------------------------------------------
    // Extra Test 7 (R7): Mixed cancel-safe run where workers 1 & 2 commit
    //                    before task 0 fails and workers 3 & 4 are aborted
    // -------------------------------------------------------------------------
    fn spawn_fast_cancel_safe_worker(
        join_set: &mut JoinSet<Result<u32, &'static str>>,
        slot_idx: usize,
        id: u32,
        ctx: &CancelSafeContext,
        fast_committed: Arc<Barrier>,
    ) -> AbortHandle {
        let store = Arc::clone(&ctx.store);
        let out_tx = ctx.out_tx.clone();
        let tracker = Arc::clone(&ctx.tracker);
        let ready = Arc::clone(&ctx.ready);
        join_set.spawn(async move {
            let _guard = LeaseGuard::acquire(Arc::clone(&tracker));

            let item = store
                .lock()
                .await
                .pending
                .get(slot_idx)
                .copied()
                .expect("slot exists");

            let permit = out_tx
                .reserve_owned()
                .await
                .expect("receiver is alive during run");

            ready.wait().await;
            sleep(Duration::from_millis(10)).await;

            // Atomic synchronous commit point (no .await inside):
            let mut guard = store.lock().await;
            if let Some(pos) = guard.pending.iter().position(|&v| v == item) {
                guard.pending.remove(pos);
                guard.committed.push(item);
            }
            drop(guard);
            permit.send(item);
            tracker.record_sibling_completed();
            fast_committed.wait().await;
            Ok(id)
        })
    }

    fn drain_channel_items(rx: &mut mpsc::Receiver<u32>) -> Vec<u32> {
        let mut received = Vec::new();
        while let Ok(item) = rx.try_recv() {
            received.push(item);
        }
        received
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn extra_cancel_safe_mixed_commit_and_abort_preserves_exact_identities() {
        let store = Arc::new(Mutex::new(CancelSafeStore {
            pending: VecDeque::from([1, 2, 3, 4]),
            committed: Vec::new(),
        }));
        let (out_tx, mut out_rx) = mpsc::channel::<u32>(4);
        let tracker = LeaseTracker::new();
        let ready = Arc::new(Barrier::new(5));
        // Workers 1 & 2 signal task 0 after committing so the mixed state is non-vacuous.
        let fast_committed = Arc::new(Barrier::new(3));
        let mut join_set = JoinSet::new();
        let mut handles = Vec::with_capacity(5);
        let ctx = CancelSafeContext {
            store: Arc::clone(&store),
            out_tx: out_tx.clone(),
            tracker: Arc::clone(&tracker),
            ready: Arc::clone(&ready),
        };

        // Fast workers 1 & 2 commit before task 0 fails.
        for (slot_idx, id) in [(0usize, 1u32), (1usize, 2u32)] {
            handles.push(spawn_fast_cancel_safe_worker(
                &mut join_set,
                slot_idx,
                id,
                &ctx,
                Arc::clone(&fast_committed),
            ));
        }
        // Slow workers 3 & 4 are aborted mid-sleep.
        for (slot_idx, id) in [(2usize, 3u32), (3usize, 4u32)] {
            handles.push(spawn_cancel_safe_worker(&mut join_set, slot_idx, id, &ctx));
        }

        // Task 0 waits until fast workers 1 & 2 have committed, then fails while 3 & 4 sleep.
        let t0_tracker = Arc::clone(&tracker);
        let t0_ready = Arc::clone(&ready);
        let t0_fast = Arc::clone(&fast_committed);
        handles.push(join_set.spawn(async move {
            let _guard = LeaseGuard::acquire(Arc::clone(&t0_tracker));
            t0_ready.wait().await;
            t0_fast.wait().await;
            sleep(Duration::from_millis(15)).await;
            t0_tracker.record_leases_at_failure();
            Err("upstream failure")
        }));

        let start = Instant::now();
        let result = run_all_or_cancel(join_set).await;
        let elapsed = start.elapsed();
        let immediate_leases = tracker.active_leases();
        let immediate_finished = count_finished(&handles);

        println!(
            "ELAPSED_MS extra_cancel_safe_mixed_commit_and_abort_preserves_exact_identities {:.3}",
            elapsed.as_secs_f64() * 1000.0
        );

        assert_eq!(immediate_leases, 0);
        assert_eq!(immediate_finished, 5);
        assert!(elapsed < MAX_ABORT_ELAPSED);
        assert!(matches!(
            result,
            Err(RunError::TaskFailed("upstream failure"))
        ));
        assert_eq!(tracker.peak_leases(), 5);
        assert_eq!(tracker.total_acquired(), 5);
        assert_eq!(tracker.total_dropped(), 5);
        assert_eq!(tracker.completed_siblings(), 2);
        assert_eq!(tracker.completed_sleep_steps(), 0);

        let store_guard = store.lock().await;
        let pending_set: BTreeSet<u32> = store_guard.pending.iter().copied().collect();
        let committed_set: BTreeSet<u32> = store_guard.committed.iter().copied().collect();
        let union_set: BTreeSet<u32> = pending_set.union(&committed_set).copied().collect();
        let received_vec = drain_channel_items(&mut out_rx);
        let received_set: BTreeSet<u32> = received_vec.iter().copied().collect();

        assert_eq!(pending_set.len(), store_guard.pending.len());
        assert_eq!(committed_set.len(), store_guard.committed.len());
        assert!(pending_set.is_disjoint(&committed_set));
        assert_eq!(union_set, BTreeSet::from([1, 2, 3, 4]));
        assert_eq!(committed_set, BTreeSet::from([1, 2]));
        assert_eq!(pending_set, BTreeSet::from([3, 4]));
        assert_eq!(received_vec.len(), committed_set.len());
        assert_eq!(received_set, committed_set);
        assert_eq!(out_tx.capacity(), out_tx.max_capacity());

        println!(
            "CANCEL_SAFE_MIXED pending={pending_set:?} committed={committed_set:?} \
             received={received_set:?} restored_channel_capacity={}/{} active_leases={immediate_leases}",
            out_tx.capacity(),
            out_tx.max_capacity(),
        );
    }
}
