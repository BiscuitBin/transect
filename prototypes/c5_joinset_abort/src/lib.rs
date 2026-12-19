//! Prototype c5: Cancel-Safety & Automatic Sibling Abortion (`tokio::task::JoinSet`).
//!
//! Tests whether failing fast on one task inside a [`tokio::task::JoinSet`] cancels
//! remaining in-flight sibling tasks at their next `.await` point and deterministically
//! executes synchronous RAII [`Drop`] guards, and contrasts `JoinSet::shutdown().await`
//! against dropping a `JoinSet` without awaiting shutdown as well as non-cancel-safe
//! versus cancel-safe state commits.

#![forbid(unsafe_code)]

use std::fmt;
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::Barrier;
use tokio::task::{JoinError, JoinSet};
use tokio::time::sleep;

/// Number of `.await` sleep steps each slow sibling executes.
pub const SIBLING_STEP_COUNT: usize = 10;

/// Duration of each sleep step in a slow sibling (`10 * 50ms = 500ms` total).
pub const SIBLING_STEP_DURATION: Duration = Duration::from_millis(50);

/// Delay before task 0 fails or panics.
pub const FAILURE_DELAY: Duration = Duration::from_millis(30);

/// Shared atomic counters proving non-vacuous lease acquisition, peak concurrency,
/// sibling non-completion, and deterministic RAII cleanup.
#[derive(Debug, Default)]
pub struct LeaseTracker {
    active_leases: AtomicUsize,
    peak_leases: AtomicUsize,
    total_acquired: AtomicUsize,
    total_dropped: AtomicUsize,
    leases_at_failure: AtomicUsize,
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
/// Increments `active_leases` on acquisition and decrements it in [`Drop`].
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
        self.tracker.active_leases.fetch_sub(1, Ordering::SeqCst);
        self.tracker.total_dropped.fetch_add(1, Ordering::SeqCst);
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
/// Dropping a `JoinSet` synchronously calls `abort_all()`, which schedules
/// cancellation on the runtime without waiting for sibling futures to drop.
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
pub fn spawn_slow_siblings(
    join_set: &mut JoinSet<Result<u32, &'static str>>,
    ids: RangeInclusive<u32>,
    tracker: &Arc<LeaseTracker>,
    ready: &Arc<Barrier>,
) {
    for id in ids {
        let tracker = Arc::clone(tracker);
        let ready = Arc::clone(ready);
        join_set.spawn(async move {
            let _guard = LeaseGuard::acquire(Arc::clone(&tracker));
            ready.wait().await;
            for _ in 0..SIBLING_STEP_COUNT {
                sleep(SIBLING_STEP_DURATION).await;
                tokio::task::yield_now().await;
            }
            tracker.record_sibling_completed();
            Ok(id)
        });
    }
}

/// Spawns task 0, which acquires a [`LeaseGuard`], synchronizes at `ready`,
/// sleeps [`FAILURE_DELAY`], records `leases_at_failure`, and returns
/// `Err("upstream failure")`.
pub fn spawn_failing_task_0(
    join_set: &mut JoinSet<Result<u32, &'static str>>,
    tracker: &Arc<LeaseTracker>,
    ready: &Arc<Barrier>,
) {
    let tracker = Arc::clone(tracker);
    let ready = Arc::clone(ready);
    join_set.spawn(async move {
        let _guard = LeaseGuard::acquire(Arc::clone(&tracker));
        ready.wait().await;
        sleep(FAILURE_DELAY).await;
        tracker.record_leases_at_failure();
        Err("upstream failure")
    });
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "test assertions verify prototype hypotheses"
)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use tokio::sync::{Barrier, Mutex, mpsc};
    use tokio::task::JoinSet;
    use tokio::time::sleep;

    use super::{
        FAILURE_DELAY, LeaseGuard, LeaseTracker, RunError, SIBLING_STEP_COUNT,
        SIBLING_STEP_DURATION, run_all_or_cancel, run_all_or_drop, spawn_failing_task_0,
        spawn_slow_siblings,
    };

    const MAX_ABORT_ELAPSED: Duration = Duration::from_millis(250);

    fn spawn_panicking_task_0(
        join_set: &mut JoinSet<Result<u32, &'static str>>,
        tracker: &Arc<LeaseTracker>,
        ready: &Arc<Barrier>,
    ) {
        let tracker = Arc::clone(tracker);
        let ready = Arc::clone(ready);
        join_set.spawn(async move {
            let _guard = LeaseGuard::acquire(Arc::clone(&tracker));
            ready.wait().await;
            sleep(FAILURE_DELAY).await;
            tracker.record_leases_at_failure();
            panic!("simulated panic in task 0");
        });
    }

    // -------------------------------------------------------------------------
    // Required Test 1: Task 0 returns Err("upstream failure")
    // -------------------------------------------------------------------------
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn required_error_aborts_siblings_and_releases_leases() {
        let tracker = LeaseTracker::new();
        let ready = Arc::new(Barrier::new(5));
        let mut join_set = JoinSet::new();

        spawn_slow_siblings(&mut join_set, 1..=4, &tracker, &ready);
        spawn_failing_task_0(&mut join_set, &tracker, &ready);

        let start = Instant::now();
        let result = run_all_or_cancel(join_set).await;
        let elapsed = start.elapsed();
        let immediate_leases = tracker.active_leases();

        println!(
            "ELAPSED_MS required_error_aborts_siblings_and_releases_leases {:.3}",
            elapsed.as_secs_f64() * 1000.0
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
        // all 5 guards ran Drop, and none of tasks 1..=4 completed.
        assert_eq!(tracker.total_acquired(), 5);
        assert_eq!(tracker.peak_leases(), 5);
        assert_eq!(tracker.leases_at_failure(), 5);
        assert_eq!(tracker.total_dropped(), 5);
        assert_eq!(tracker.completed_siblings(), 0);
    }

    // -------------------------------------------------------------------------
    // Required Test 2: Task 0 panics
    // -------------------------------------------------------------------------
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn required_panic_aborts_siblings_and_releases_leases() {
        let tracker = LeaseTracker::new();
        let ready = Arc::new(Barrier::new(5));
        let mut join_set = JoinSet::new();

        spawn_slow_siblings(&mut join_set, 1..=4, &tracker, &ready);
        spawn_panicking_task_0(&mut join_set, &tracker, &ready);

        let start = Instant::now();
        let result = run_all_or_cancel(join_set).await;
        let elapsed = start.elapsed();
        let immediate_leases = tracker.active_leases();

        println!(
            "ELAPSED_MS required_panic_aborts_siblings_and_releases_leases {:.3}",
            elapsed.as_secs_f64() * 1000.0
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
        // all 5 guards (including task 0's unwound guard and siblings' aborted guards)
        // ran Drop, and none of tasks 1..=4 completed.
        assert_eq!(tracker.total_acquired(), 5);
        assert_eq!(tracker.peak_leases(), 5);
        assert_eq!(tracker.leases_at_failure(), 5);
        assert_eq!(tracker.total_dropped(), 5);
        assert_eq!(tracker.completed_siblings(), 0);
    }

    struct DropTrialResult {
        elapsed_ms: f64,
        immediate_leases: usize,
        cleanup_us: u128,
        yields: usize,
    }

    async fn run_single_drop_trial(trial: usize) -> DropTrialResult {
        let tracker = LeaseTracker::new();
        let ready = Arc::new(Barrier::new(5));
        let mut join_set = JoinSet::new();

        spawn_slow_siblings(&mut join_set, 1..=4, &tracker, &ready);
        spawn_failing_task_0(&mut join_set, &tracker, &ready);

        let start = Instant::now();
        let result = run_all_or_drop(join_set).await;
        let elapsed = start.elapsed();
        let after_drop = Instant::now();
        let immediate_leases = tracker.active_leases();

        assert!(
            elapsed < MAX_ABORT_ELAPSED,
            "trial {trial}: run_all_or_drop took {elapsed:?}"
        );
        assert!(matches!(
            result,
            Err(RunError::TaskFailed("upstream failure"))
        ));

        let mut yields = 0usize;
        while tracker.active_leases() > 0 {
            tokio::task::yield_now().await;
            yields += 1;
        }
        let cleanup_us = after_drop.elapsed().as_micros();

        assert_eq!(tracker.total_acquired(), 5);
        assert_eq!(tracker.peak_leases(), 5);
        assert_eq!(tracker.leases_at_failure(), 5);
        assert_eq!(tracker.total_dropped(), 5);
        assert_eq!(tracker.completed_siblings(), 0);

        DropTrialResult {
            elapsed_ms: elapsed.as_secs_f64() * 1000.0,
            immediate_leases,
            cleanup_us,
            yields,
        }
    }

    // -------------------------------------------------------------------------
    // Extra Test 1: Dropping JoinSet WITHOUT shutdown().await (idle siblings)
    // -------------------------------------------------------------------------
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn extra_drop_without_shutdown_idle_siblings() {
        const TRIALS: usize = 20;

        let mut nonzero_immediate_trials = 0usize;
        let mut min_immediate_leases = usize::MAX;
        let mut max_immediate_leases = 0usize;
        let mut cleanup_latencies_us: Vec<u128> = Vec::with_capacity(TRIALS);
        let mut total_yields_to_zero = 0usize;
        let mut max_yields_to_zero = 0usize;
        let mut first_run_elapsed_ms: Option<f64> = None;

        for trial in 0..TRIALS {
            let run = run_single_drop_trial(trial).await;
            first_run_elapsed_ms.get_or_insert(run.elapsed_ms);
            min_immediate_leases = min_immediate_leases.min(run.immediate_leases);
            max_immediate_leases = max_immediate_leases.max(run.immediate_leases);
            nonzero_immediate_trials += usize::from(run.immediate_leases > 0);
            cleanup_latencies_us.push(run.cleanup_us);
            total_yields_to_zero += run.yields;
            max_yields_to_zero = max_yields_to_zero.max(run.yields);
        }

        cleanup_latencies_us.sort_unstable();
        let min_us = cleanup_latencies_us[0];
        let median_us = cleanup_latencies_us[TRIALS / 2];
        let max_us = cleanup_latencies_us[TRIALS - 1];
        let first_elapsed = first_run_elapsed_ms.expect("TRIALS > 0");

        println!("ELAPSED_MS extra_drop_without_shutdown_idle_siblings {first_elapsed:.3}");
        println!(
            "DROP_WITHOUT_SHUTDOWN_IDLE trials={TRIALS} nonzero_immediate={nonzero_immediate_trials}/{TRIALS} \
             min_immediate_leases={min_immediate_leases} max_immediate_leases={max_immediate_leases} \
             cleanup_us_min={min_us} cleanup_us_median={median_us} cleanup_us_max={max_us} \
             total_yields={total_yields_to_zero} max_yields={max_yields_to_zero}"
        );
    }

    fn build_mid_poll_scenario() -> (Arc<LeaseTracker>, JoinSet<Result<u32, &'static str>>) {
        use std::sync::atomic::{AtomicBool, Ordering};

        const SYNC_STEP: Duration = Duration::from_millis(60);
        const EARLY_FAILURE: Duration = Duration::from_millis(10);

        let tracker = LeaseTracker::new();
        let ready = Arc::new(Barrier::new(5));
        let entered_sync = Arc::new(AtomicBool::new(false));
        let mut join_set = JoinSet::new();

        // Task 1: mid-poll synchronous step before next .await.
        let t1_tracker = Arc::clone(&tracker);
        let t1_ready = Arc::clone(&ready);
        let t1_entered = Arc::clone(&entered_sync);
        join_set.spawn(async move {
            let _guard = LeaseGuard::acquire(Arc::clone(&t1_tracker));
            t1_ready.wait().await;
            t1_entered.store(true, Ordering::SeqCst);
            // Intentional blocking sleep to hold a worker thread mid-poll so we
            // deterministically observe cancellation waiting for the poll to yield.
            std::thread::sleep(SYNC_STEP);
            for _ in 0..SIBLING_STEP_COUNT {
                sleep(SIBLING_STEP_DURATION).await;
            }
            t1_tracker.record_sibling_completed();
            Ok(1)
        });

        spawn_slow_siblings(&mut join_set, 2..=4, &tracker, &ready);

        // Task 0: waits via timer polls (avoiding task 1's LIFO slot) until task 1
        // enters its 60ms synchronous step, then fails 10ms later while task 1 is
        // deterministically still mid-poll.
        let t0_tracker = Arc::clone(&tracker);
        let t0_ready = Arc::clone(&ready);
        let t0_entered = Arc::clone(&entered_sync);
        join_set.spawn(async move {
            let _guard = LeaseGuard::acquire(Arc::clone(&t0_tracker));
            t0_ready.wait().await;
            while !t0_entered.load(Ordering::SeqCst) {
                sleep(Duration::from_millis(1)).await;
            }
            sleep(EARLY_FAILURE).await;
            t0_tracker.record_leases_at_failure();
            Err("upstream failure")
        });

        (tracker, join_set)
    }

    // -------------------------------------------------------------------------
    // Extra Test 2: Drop without shutdown vs shutdown().await when a sibling
    //               is mid-poll (synchronous work between .await points)
    // -------------------------------------------------------------------------
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn extra_drop_vs_shutdown_when_sibling_is_mid_poll() {
        // Part A: drop(join_set) WITHOUT shutdown().await
        let (drop_tracker, drop_set) = build_mid_poll_scenario();
        let drop_start = Instant::now();
        let drop_res = run_all_or_drop(drop_set).await;
        let drop_elapsed = drop_start.elapsed();
        let after_drop = Instant::now();
        let drop_immediate_leases = drop_tracker.active_leases();

        while drop_tracker.active_leases() > 0 {
            tokio::task::yield_now().await;
        }
        let drop_cleanup_ms = after_drop.elapsed().as_secs_f64() * 1000.0;

        assert!(matches!(
            drop_res,
            Err(RunError::TaskFailed("upstream failure"))
        ));
        assert!(drop_elapsed < MAX_ABORT_ELAPSED);
        assert!(
            drop_immediate_leases >= 1,
            "dropping JoinSet while task 1 is mid-poll must return BEFORE task 1 drops its lease"
        );
        assert_eq!(drop_tracker.total_acquired(), 5);
        assert_eq!(drop_tracker.leases_at_failure(), 5);
        assert_eq!(drop_tracker.total_dropped(), 5);
        assert_eq!(drop_tracker.completed_siblings(), 0);

        // Part B: join_set.shutdown().await
        let (shutdown_tracker, shutdown_set) = build_mid_poll_scenario();
        let shutdown_start = Instant::now();
        let shutdown_res = run_all_or_cancel(shutdown_set).await;
        let shutdown_elapsed = shutdown_start.elapsed();
        let shutdown_immediate_leases = shutdown_tracker.active_leases();

        println!(
            "ELAPSED_MS extra_drop_vs_shutdown_when_sibling_is_mid_poll {:.3}",
            shutdown_elapsed.as_secs_f64() * 1000.0
        );
        println!(
            "MID_POLL_COMPARISON drop_elapsed_ms={:.3} drop_immediate_leases={drop_immediate_leases} \
             drop_cleanup_after_return_ms={drop_cleanup_ms:.3} shutdown_elapsed_ms={:.3} \
             shutdown_immediate_leases={shutdown_immediate_leases}",
            drop_elapsed.as_secs_f64() * 1000.0,
            shutdown_elapsed.as_secs_f64() * 1000.0,
        );

        assert!(matches!(
            shutdown_res,
            Err(RunError::TaskFailed("upstream failure"))
        ));
        assert!(shutdown_elapsed < MAX_ABORT_ELAPSED);
        assert_eq!(
            shutdown_immediate_leases, 0,
            "shutdown().await must wait until the mid-poll sibling finishes and drops its lease"
        );
        assert_eq!(shutdown_tracker.total_acquired(), 5);
        assert_eq!(shutdown_tracker.leases_at_failure(), 5);
        assert_eq!(shutdown_tracker.total_dropped(), 5);
        assert_eq!(shutdown_tracker.completed_siblings(), 0);
    }

    // -------------------------------------------------------------------------
    // Extra Test 3: Non-cancel-safe state commit under abort
    //   Shows:
    //   (a) Popping from an mpsc channel and partially mutating a tokio::sync::Mutex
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
            "non-cancel-safe flow violated item conservation (4 items lost)"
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
    // Extra Test 4: Cancel-safe state commit under abort
    //   Shows:
    //   (a) Prepare-then-commit: read/prepare work without mutating shared state,
    //       perform async I/O, and mutate shared state atomically in one
    //       synchronous critical section with no .await points inside.
    //   (b) Tokio's mpsc::Sender::reserve_owned().await permit rolls back cleanly
    //       on Drop when aborted, restoring full channel capacity with 0 messages sent.
    //   (c) RAII LeaseGuard releases in-flight reservation deterministically.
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
    ) {
        let store = Arc::clone(&ctx.store);
        let out_tx = ctx.out_tx.clone();
        let tracker = Arc::clone(&ctx.tracker);
        let ready = Arc::clone(&ctx.ready);
        join_set.spawn(async move {
            // RAII reservation guard: rolls back synchronously on cancel.
            let _guard = LeaseGuard::acquire(Arc::clone(&tracker));

            // Peek item without removing it from pending.
            let item = store
                .lock()
                .await
                .pending
                .get(slot_idx)
                .copied()
                .expect("slot exists");

            // Cancel-safe channel permit reservation: if aborted before send(),
            // dropping the permit frees capacity without sending anything.
            let permit = out_tx
                .reserve_owned()
                .await
                .expect("receiver is alive during run");

            ready.wait().await;

            // Async work happens on local data; shared state is untouched.
            for _ in 0..SIBLING_STEP_COUNT {
                sleep(SIBLING_STEP_DURATION).await;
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
        });
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn extra_cancel_safe_commit_preserves_invariants_on_abort() {
        use std::sync::atomic::{AtomicUsize, Ordering};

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

        // Prove all 5 leases and all 4 channel permits were actually held before abort.
        assert_eq!(tracker.peak_leases(), 5);
        assert_eq!(tracker.leases_at_failure(), 5);
        assert_eq!(capacity_at_failure.load(Ordering::SeqCst), 0);
        assert_eq!(tracker.total_dropped(), 5);
        assert_eq!(tracker.completed_siblings(), 0);

        // Conservation invariant holds 100%: zero lost items, zero torn writes.
        let store_guard = store.lock().await;
        assert_eq!(store_guard.pending.len(), 4);
        assert_eq!(store_guard.committed.len(), 0);
        assert_eq!(store_guard.pending.len() + store_guard.committed.len(), 4);

        // All 4 reserved permits were dropped cleanly, restoring full capacity
        // with zero messages delivered.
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
}
