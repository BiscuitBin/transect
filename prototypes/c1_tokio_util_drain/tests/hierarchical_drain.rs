use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use c1_tokio_util_drain::{AuditEvent, InFlightGuard, RootSupervisor, WorkGate, WorkerConfig};
use tokio::sync::{Notify, mpsc};
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

fn drain_available(rx: &mut mpsc::Receiver<AuditEvent>) -> Vec<AuditEvent> {
    let mut events = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        events.push(ev);
    }
    events
}

async fn wait_for_ticks(get_ticks: impl Fn() -> u64, min_ticks: u64) {
    timeout(Duration::from_secs(2), async {
        while get_ticks() < min_ticks {
            sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .expect("timed out waiting for subsystem workers to process ticks");
}

/// Primary hypothesis verification test required by the prompt:
/// 1. Starts RootSupervisor and both subsystems (2 workers each).
/// 2. Cancels only SubsystemA and asserts A's 2 workers flush and stop while B keeps ticking.
/// 3. Calls shutdown_all() and asserts all 4 workers flushed and zero tasks remain in trackers.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hierarchical_partial_and_full_drain() {
    let (audit_tx, mut audit_rx) = mpsc::channel(32);
    let supervisor =
        RootSupervisor::start(WorkerConfig::default(), WorkerConfig::default(), audit_tx);

    assert_eq!(supervisor.root_active_tasks(), 2);
    assert_eq!(supervisor.subsystem_a().active_tasks(), 2);
    assert_eq!(supervisor.subsystem_b().active_tasks(), 2);

    // Wait until both subsystems have processed multiple ticks.
    wait_for_ticks(|| supervisor.subsystem_a().ticks(), 4).await;
    wait_for_ticks(|| supervisor.subsystem_b().ticks(), 4).await;

    // Step 2: Cancel ONLY SubsystemA.
    supervisor.shutdown_subsystem_a().await;

    assert!(supervisor.subsystem_a().is_cancelled());
    assert!(!supervisor.root_token().is_cancelled());
    assert!(!supervisor.subsystem_b().is_cancelled());
    assert!(supervisor.subsystem_a().is_empty());
    assert_eq!(supervisor.subsystem_a().active_tasks(), 0);
    assert_eq!(supervisor.subsystem_a().in_flight_aborted(), 0);
    assert_eq!(supervisor.subsystem_b().active_tasks(), 2);

    // Deterministically inspect audit log right after shutdown_subsystem_a().await returns.
    let a_events = drain_available(&mut audit_rx);
    assert_eq!(
        a_events.len(),
        2,
        "expected 2 SubsystemA flush events, got {a_events:?}"
    );
    let a_workers: BTreeSet<(&'static str, usize, &'static str)> = a_events
        .iter()
        .map(|e| (e.subsystem, e.worker_id, e.event))
        .collect();
    assert_eq!(
        a_workers,
        BTreeSet::from([("SubsystemA", 0, "flushed"), ("SubsystemA", 1, "flushed"),])
    );

    // Confirm SubsystemA has stopped ticking while SubsystemB continues processing new ticks.
    let a_ticks_frozen = supervisor.subsystem_a().ticks();
    let b_ticks_before = supervisor.subsystem_b().ticks();

    wait_for_ticks(|| supervisor.subsystem_b().ticks(), b_ticks_before + 6).await;

    assert_eq!(
        supervisor.subsystem_a().ticks(),
        a_ticks_frozen,
        "SubsystemA counter must not advance after shutdown_subsystem_a()"
    );
    assert!(
        supervisor.subsystem_b().ticks() >= b_ticks_before + 6,
        "SubsystemB must keep processing new ticks while SubsystemA is stopped"
    );

    // Step 3: Cancel root and drain everything.
    supervisor.shutdown_all().await;

    assert!(supervisor.root_token().is_cancelled());
    assert!(supervisor.subsystem_b().is_cancelled());
    assert!(supervisor.subsystem_a().is_empty());
    assert!(supervisor.subsystem_b().is_empty());
    assert!(supervisor.root_tracker().is_empty());
    assert_eq!(supervisor.subsystem_a().active_tasks(), 0);
    assert_eq!(supervisor.subsystem_b().active_tasks(), 0);
    assert_eq!(supervisor.root_active_tasks(), 0);
    assert_eq!(supervisor.subsystem_a().in_flight_aborted(), 0);
    assert_eq!(supervisor.subsystem_b().in_flight_aborted(), 0);

    let b_events = drain_available(&mut audit_rx);
    assert_eq!(
        b_events.len(),
        2,
        "expected 2 SubsystemB flush events, got {b_events:?}"
    );

    let mut all_events = a_events;
    all_events.extend(b_events);
    assert_eq!(all_events.len(), 4);

    let all_workers: BTreeSet<(&'static str, usize, &'static str)> = all_events
        .iter()
        .map(|e| (e.subsystem, e.worker_id, e.event))
        .collect();
    assert_eq!(
        all_workers,
        BTreeSet::from([
            ("SubsystemA", 0, "flushed"),
            ("SubsystemA", 1, "flushed"),
            ("SubsystemB", 0, "flushed"),
            ("SubsystemB", 1, "flushed"),
        ])
    );
}

/// Proves that when cancellation arrives while workers are mid-operation, shutdown blocks
/// until the in-flight operation completes rather than dropping mid-operation state.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mid_operation_cancellation_waits_for_in_flight_completion() {
    let (audit_tx, mut audit_rx) = mpsc::channel(16);
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());

    let gate = WorkGate {
        entered: Arc::clone(&entered),
        release: Arc::clone(&release),
    };

    let supervisor = Arc::new(RootSupervisor::start(
        WorkerConfig {
            tick_interval: Duration::from_millis(1),
            work_duration: Duration::ZERO,
            gate: Some(gate),
        },
        WorkerConfig::default(),
        audit_tx,
    ));

    // Wait until both SubsystemA workers have entered their in-flight operation.
    timeout(Duration::from_secs(2), async {
        entered.notified().await;
        entered.notified().await;
    })
    .await
    .expect("both SubsystemA workers should enter in-flight operation");

    // Start shutting down SubsystemA while both workers are paused mid-operation.
    let sup_clone = Arc::clone(&supervisor);
    let mut shutdown_handle = tokio::spawn(async move {
        sup_clone.shutdown_subsystem_a().await;
    });

    // Shutdown must NOT complete while workers are still mid-operation.
    let premature = timeout(Duration::from_millis(40), &mut shutdown_handle).await;
    assert!(
        premature.is_err(),
        "shutdown_subsystem_a must wait for in-flight operations to finish"
    );
    assert_eq!(supervisor.subsystem_a().in_flight_aborted(), 0);
    assert!(drain_available(&mut audit_rx).is_empty());

    // Release both in-flight operations.
    release.notify_waiters();

    timeout(Duration::from_secs(2), shutdown_handle)
        .await
        .expect("shutdown_subsystem_a should finish once in-flight work completes")
        .expect("shutdown task must not panic");

    assert_eq!(supervisor.subsystem_a().ticks(), 2);
    assert_eq!(supervisor.subsystem_a().in_flight_aborted(), 0);
    assert!(supervisor.subsystem_a().is_empty());

    let a_events = drain_available(&mut audit_rx);
    assert_eq!(a_events.len(), 2);
    assert!(
        a_events
            .iter()
            .all(|e| e.subsystem == "SubsystemA" && e.event == "flushed")
    );

    supervisor.shutdown_all().await;
    let b_events = drain_available(&mut audit_rx);
    assert_eq!(b_events.len(), 2);
    assert!(supervisor.root_tracker().is_empty());
}

/// Contrast probe: demonstrates that placing a non-cancel-safe async operation directly
/// inside `tokio::select!` alongside `token.cancelled()` DOES drop mid-operation state.
/// `CancellationToken` + `TaskTracker` do not prevent this by themselves; the worker loop
/// structure is what enforces no dropped mid-operation state.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn select_arm_cancellation_drops_in_flight_future() {
    let token = CancellationToken::new();
    let tracker = TaskTracker::new();
    let aborted = Arc::new(AtomicU64::new(0));
    let entered = Arc::new(Notify::new());
    let never_completes = Arc::new(Notify::new());
    let (audit_tx, mut audit_rx) = mpsc::channel(4);

    let t = token.clone();
    let ab = Arc::clone(&aborted);
    let en = Arc::clone(&entered);
    let nc = Arc::clone(&never_completes);
    tracker.spawn(async move {
        tokio::select! {
            biased;
            () = t.cancelled() => {}
            () = async {
                let _guard = InFlightGuard::new(ab);
                en.notify_one();
                nc.notified().await;
            } => {}
        }
        let _ = audit_tx.send("flushed").await;
    });

    entered.notified().await;
    token.cancel();
    tracker.close();
    tracker.wait().await;

    // Even though TaskTracker drained and the teardown flush ran, the in-flight future was dropped!
    assert_eq!(audit_rx.try_recv().ok(), Some("flushed"));
    assert_eq!(
        aborted.load(Ordering::SeqCst),
        1,
        "placing in-flight work inside select! drops mid-operation state on cancel"
    );
}

/// Verifies calling `shutdown_all()` directly (without prior `shutdown_subsystem_a()`),
/// plus idempotency of repeated `shutdown_all()` calls.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn root_shutdown_cancels_both_subsystems_directly() {
    let (audit_tx, mut audit_rx) = mpsc::channel(32);
    let supervisor =
        RootSupervisor::start(WorkerConfig::default(), WorkerConfig::default(), audit_tx);

    wait_for_ticks(|| supervisor.subsystem_a().ticks(), 2).await;
    wait_for_ticks(|| supervisor.subsystem_b().ticks(), 2).await;

    supervisor.shutdown_all().await;
    // Second call must be a clean, idempotent no-op.
    supervisor.shutdown_all().await;

    assert!(supervisor.subsystem_a().is_empty());
    assert!(supervisor.subsystem_b().is_empty());
    assert!(supervisor.root_tracker().is_empty());
    assert_eq!(supervisor.subsystem_a().in_flight_aborted(), 0);
    assert_eq!(supervisor.subsystem_b().in_flight_aborted(), 0);

    let events = drain_available(&mut audit_rx);
    assert_eq!(events.len(), 4);
}

/// Probes worker panic behavior under default `panic = "unwind"`:
/// - `TaskTracker::wait()` still unblocks when a tracked worker panics (no deadlock).
/// - Under `panic = "unwind"`, RAII `Drop` guards execute during unwind.
/// - HOWEVER, the worker's async teardown block after the panic does NOT execute, so no
///   `"flushed"` audit event is emitted by the panicking worker, and discarding the
///   `JoinHandle` returned by `TaskTracker::spawn` silently hides the panic from `wait()`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn panicking_worker_unblocks_tracker_but_skips_async_teardown() {
    let token = CancellationToken::new();
    let tracker = TaskTracker::new();
    let aborted = Arc::new(AtomicU64::new(0));
    let (audit_tx, mut audit_rx) = mpsc::channel(8);

    // Worker 0 panics mid-operation.
    let ab0 = Arc::clone(&aborted);
    let tx0 = audit_tx.clone();
    let should_panic = std::hint::black_box(true);
    let handle0 = tracker.spawn(async move {
        let _guard = InFlightGuard::new(ab0);
        if should_panic {
            panic!("simulated worker panic under panic=unwind");
        }
        let _ = tx0.send(("worker", 0, "flushed")).await;
    });

    // Worker 1 stays healthy and waits for cancellation.
    let t1 = token.clone();
    let tx1 = audit_tx.clone();
    let handle1 = tracker.spawn(async move {
        t1.cancelled().await;
        let _ = tx1.send(("worker", 1, "flushed")).await;
    });

    // Cancel and drain via TaskTracker.
    token.cancel();
    tracker.close();
    timeout(Duration::from_secs(2), tracker.wait())
        .await
        .expect("TaskTracker::wait must unblock even when a tracked worker panics");

    assert!(tracker.is_empty());
    // RAII Drop guard ran because Cargo default profile is panic = "unwind".
    assert_eq!(aborted.load(Ordering::SeqCst), 1);

    // Only the healthy worker emitted "flushed"; panicking worker skipped async teardown.
    let mut events = Vec::new();
    while let Ok(e) = audit_rx.try_recv() {
        events.push(e);
    }
    assert_eq!(events, vec![("worker", 1, "flushed")]);

    // TaskTracker::wait() itself returns `()`, hiding the panic unless JoinHandle is checked.
    let join0 = handle0.await;
    assert!(join0.is_err() && join0.unwrap_err().is_panic());
    assert!(handle1.await.is_ok());
}

/// Probes two tokio-util footguns:
/// 1. `TaskTracker::close()` does NOT reject subsequent `spawn()` calls; it only enables `wait()`
///    to resolve when the count hits zero. Spawning after close re-increments `len()`.
/// 2. Dropping a `CancellationToken` does not cancel children unless `drop_guard()` is used;
///    and `DropGuard` only signals cancellation synchronously (it cannot await drain).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn spawn_after_close_and_drop_guard_behavior() {
    // Footgun 1: close() does not prevent spawn().
    let tracker = TaskTracker::new();
    tracker.close();
    tracker.wait().await; // Already closed and empty -> returns immediately.
    assert!(tracker.is_closed());
    assert!(tracker.is_empty());

    let gate = Arc::new(Notify::new());
    let g = Arc::clone(&gate);
    tracker.spawn(async move {
        g.notified().await;
    });
    // Task was accepted despite tracker already being closed!
    assert_eq!(tracker.len(), 1);
    gate.notify_one();
    tracker.wait().await;
    assert!(tracker.is_empty());

    // Footgun 2: plain CancellationToken drop does NOT cancel children; DropGuard does.
    let parent_plain = CancellationToken::new();
    let child_plain = parent_plain.child_token();
    drop(parent_plain);
    assert!(
        !child_plain.is_cancelled(),
        "dropping a plain CancellationToken does not cancel its children"
    );

    let parent_guarded = CancellationToken::new();
    let child_guarded = parent_guarded.child_token();
    let guard = parent_guarded.drop_guard();
    drop(guard);
    assert!(
        child_guarded.is_cancelled(),
        "dropping a DropGuard cancels the token and its children"
    );
}

/// Probes bounded mpsc backpressure during teardown:
/// If teardown sends to a bounded mpsc channel whose buffer is smaller than the number of
/// flushing workers AND the consumer only reads after `shutdown_all().await`, drain deadlocks.
/// Once the consumer drains concurrently, `shutdown_all()` unblocks and finishes cleanly.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bounded_mpsc_teardown_backpressure_deadlock_probe() {
    // Buffer capacity 1, but 4 workers will each send 1 "flushed" event on shutdown_all().
    let (audit_tx, mut audit_rx) = mpsc::channel(1);
    let supervisor = RootSupervisor::start(
        WorkerConfig {
            tick_interval: Duration::from_millis(1),
            work_duration: Duration::ZERO,
            gate: None,
        },
        WorkerConfig {
            tick_interval: Duration::from_millis(1),
            work_duration: Duration::ZERO,
            gate: None,
        },
        audit_tx,
    );

    let drain_result = timeout(Duration::from_millis(80), supervisor.shutdown_all()).await;
    assert!(
        drain_result.is_err(),
        "shutdown_all must stall when bounded mpsc teardown channel fills without concurrent consumer"
    );

    // Now drain concurrently so the blocked teardown sends can complete.
    let reader = tokio::spawn(async move {
        let mut received = Vec::new();
        while let Some(ev) = audit_rx.recv().await {
            received.push(ev);
            if received.len() == 4 {
                break;
            }
        }
        received
    });

    timeout(Duration::from_secs(2), supervisor.shutdown_all())
        .await
        .expect("shutdown_all should complete once consumer drains the bounded mpsc channel");

    let events = reader.await.expect("reader task must not panic");
    assert_eq!(events.len(), 4);
    assert!(supervisor.subsystem_a().is_empty());
    assert!(supervisor.subsystem_b().is_empty());
    assert!(supervisor.root_tracker().is_empty());
}

/// Stress-tests determinism across 100 full start -> partial drain -> full drain cycles
/// and prints drain latency percentiles (run with `-- --nocapture` to inspect).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn repeated_cycles_stress_and_drain_latency() {
    const CYCLES: usize = 100;
    let mut partial_us = Vec::with_capacity(CYCLES);
    let mut full_us = Vec::with_capacity(CYCLES);

    for cycle in 0..CYCLES {
        let (audit_tx, mut audit_rx) = mpsc::channel(16);
        let cfg = WorkerConfig {
            tick_interval: Duration::from_millis(1),
            work_duration: Duration::from_micros(200),
            gate: None,
        };
        let supervisor = RootSupervisor::start(cfg.clone(), cfg, audit_tx);

        wait_for_ticks(|| supervisor.subsystem_a().ticks(), 1).await;
        wait_for_ticks(|| supervisor.subsystem_b().ticks(), 1).await;

        let t0 = Instant::now();
        supervisor.shutdown_subsystem_a().await;
        partial_us.push(t0.elapsed().as_micros());

        let a_events = drain_available(&mut audit_rx);
        assert_eq!(
            a_events.len(),
            2,
            "cycle {cycle}: expected 2 SubsystemA flushes"
        );
        assert!(supervisor.subsystem_a().is_empty());
        assert_eq!(supervisor.subsystem_a().in_flight_aborted(), 0);

        let b_before = supervisor.subsystem_b().ticks();
        wait_for_ticks(|| supervisor.subsystem_b().ticks(), b_before + 1).await;

        let t1 = Instant::now();
        supervisor.shutdown_all().await;
        full_us.push(t1.elapsed().as_micros());

        let b_events = drain_available(&mut audit_rx);
        assert_eq!(
            b_events.len(),
            2,
            "cycle {cycle}: expected 2 SubsystemB flushes"
        );
        assert!(supervisor.subsystem_b().is_empty());
        assert!(supervisor.root_tracker().is_empty());
        assert_eq!(supervisor.subsystem_b().in_flight_aborted(), 0);
    }

    partial_us.sort_unstable();
    full_us.sort_unstable();
    let pct = |v: &[u128], p: usize| v[(v.len() * p / 100).min(v.len() - 1)];

    println!(
        "STRESS_METRICS cycles={CYCLES} \
         partial_drain_us[min={},p50={},p95={},max={}] \
         full_drain_us[min={},p50={},p95={},max={}]",
        partial_us[0],
        pct(&partial_us, 50),
        pct(&partial_us, 95),
        partial_us[CYCLES - 1],
        full_us[0],
        pct(&full_us, 50),
        pct(&full_us, 95),
        full_us[CYCLES - 1],
    );
}
