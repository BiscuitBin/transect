use std::collections::BTreeSet;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::Poll;
use std::time::{Duration, Instant};

use c1_tokio_util_drain::{
    AuditEvent, InFlightGuard, RootSupervisor, Subsystem, WorkGate, WorkerConfig,
};
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

/// Single watchdog bound used for every positive wait and shutdown await (R9).
const WATCHDOG: Duration = Duration::from_secs(10);

fn drain_available(rx: &mut mpsc::Receiver<AuditEvent>) -> Vec<AuditEvent> {
    let mut events = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        events.push(ev);
    }
    events
}

async fn poll_once<F: Future>(mut fut: Pin<&mut F>) -> Poll<F::Output> {
    poll_fn(|cx| Poll::Ready(fut.as_mut().poll(cx))).await
}

async fn wait_until(predicate: impl Fn() -> bool, context: &str) {
    timeout(WATCHDOG, async {
        while !predicate() {
            sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("watchdog ({WATCHDOG:?}) elapsed waiting for: {context}"));
}

async fn wait_for_gate_entries(
    rx: &mut mpsc::UnboundedReceiver<(&'static str, usize)>,
    expected: BTreeSet<(&'static str, usize)>,
) {
    timeout(WATCHDOG, async {
        let mut seen = BTreeSet::new();
        while seen != expected {
            let entry = rx
                .recv()
                .await
                .expect("gate entered channel closed before all expected workers entered");
            assert!(
                expected.contains(&entry),
                "unexpected worker entered gate: {entry:?}"
            );
            assert!(
                seen.insert(entry),
                "duplicate gate entry before release: {entry:?}"
            );
        }
    })
    .await
    .expect("watchdog elapsed waiting for expected workers to enter in-flight gate");
}

/// Asserts distinct `(subsystem, worker_id)` flush identities, exact per-worker payload match,
/// and subsystem total conservation (R8).
fn assert_subsystem_flushes(events: &[AuditEvent], subsystem: &Subsystem, require_nonzero: bool) {
    let expected_count = subsystem.worker_count();
    assert_eq!(
        events.len(),
        expected_count,
        "expected {expected_count} flush events for {}, got {events:?}",
        subsystem.name()
    );

    let mut seen_identities = BTreeSet::new();
    let mut payload_sum = 0_u64;

    for ev in events {
        assert_eq!(ev.subsystem, subsystem.name());
        assert_eq!(ev.event, "flushed");
        assert!(
            seen_identities.insert((ev.subsystem, ev.worker_id)),
            "duplicate flush identity in {events:?}"
        );

        let expected_ticks = subsystem.worker_ticks(ev.worker_id);
        assert_eq!(
            ev.ticks_completed, expected_ticks,
            "flushed payload for ({}, {}) did not match worker counter after shutdown",
            ev.subsystem, ev.worker_id
        );
        if require_nonzero {
            assert!(
                ev.ticks_completed > 0,
                "expected non-zero ticks_completed for ({}, {})",
                ev.subsystem,
                ev.worker_id
            );
        }
        payload_sum += ev.ticks_completed;
    }

    let expected_identities: BTreeSet<(&'static str, usize)> = (0..expected_count)
        .map(|worker_id| (subsystem.name(), worker_id))
        .collect();
    assert_eq!(seen_identities, expected_identities);
    assert_eq!(
        payload_sum,
        subsystem.ticks(),
        "sum of flushed payloads for {} must equal subsystem total",
        subsystem.name()
    );
}

fn assert_all_flushes(events: &[AuditEvent], supervisor: &RootSupervisor, require_nonzero: bool) {
    let mut a_events = Vec::new();
    let mut b_events = Vec::new();
    for ev in events {
        match ev.subsystem {
            "SubsystemA" => a_events.push(ev.clone()),
            "SubsystemB" => b_events.push(ev.clone()),
            other => panic!("unexpected subsystem in audit log: {other}"),
        }
    }
    assert_subsystem_flushes(&a_events, supervisor.subsystem_a(), require_nonzero);
    assert_subsystem_flushes(&b_events, supervisor.subsystem_b(), require_nonzero);
}

/// Primary hypothesis verification test required by the prompt:
/// 1. Starts RootSupervisor and both subsystems (2 workers each).
/// 2. Cancels only SubsystemA and asserts A's 2 workers flush and stop while both of B's
///    workers continue processing new ticks.
/// 3. Calls shutdown_all() and asserts all 4 workers flushed with matching per-worker state
///    and zero tasks remain in trackers.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hierarchical_partial_and_full_drain() {
    let (audit_tx, mut audit_rx) = mpsc::channel(32);
    let supervisor =
        RootSupervisor::start(WorkerConfig::default(), WorkerConfig::default(), audit_tx);

    assert_eq!(supervisor.root_active_tasks(), 2);
    assert_eq!(supervisor.subsystem_a().active_tasks(), 2);
    assert_eq!(supervisor.subsystem_b().active_tasks(), 2);

    // Wait until every individual worker in both subsystems has processed ticks.
    wait_until(
        || {
            supervisor.subsystem_a().worker_ticks(0) >= 2
                && supervisor.subsystem_a().worker_ticks(1) >= 2
                && supervisor.subsystem_b().worker_ticks(0) >= 2
                && supervisor.subsystem_b().worker_ticks(1) >= 2
        },
        "all four workers to process initial ticks",
    )
    .await;

    // Step 2: Cancel ONLY SubsystemA.
    timeout(WATCHDOG, supervisor.shutdown_subsystem_a())
        .await
        .expect("watchdog elapsed in shutdown_subsystem_a");

    assert!(supervisor.subsystem_a().is_cancelled());
    assert!(!supervisor.root_token().is_cancelled());
    assert!(!supervisor.subsystem_b().is_cancelled());
    assert!(supervisor.subsystem_a().is_empty());
    assert_eq!(supervisor.subsystem_a().active_tasks(), 0);
    assert_eq!(supervisor.subsystem_a().in_flight_aborted(), 0);
    assert_eq!(supervisor.subsystem_b().active_tasks(), 2);

    // Deterministically inspect audit log right after shutdown_subsystem_a().await returns.
    let a_events = drain_available(&mut audit_rx);
    assert_subsystem_flushes(&a_events, supervisor.subsystem_a(), true);

    // Confirm BOTH SubsystemA workers stopped while BOTH SubsystemB workers keep ticking (R3).
    let a0_frozen = supervisor.subsystem_a().worker_ticks(0);
    let a1_frozen = supervisor.subsystem_a().worker_ticks(1);
    let b0_before = supervisor.subsystem_b().worker_ticks(0);
    let b1_before = supervisor.subsystem_b().worker_ticks(1);

    wait_until(
        || {
            supervisor.subsystem_b().worker_ticks(0) >= b0_before + 3
                && supervisor.subsystem_b().worker_ticks(1) >= b1_before + 3
        },
        "both SubsystemB workers to continue processing ticks after SubsystemA shutdown",
    )
    .await;

    assert_eq!(
        supervisor.subsystem_a().worker_ticks(0),
        a0_frozen,
        "SubsystemA worker 0 must not advance after shutdown_subsystem_a()"
    );
    assert_eq!(
        supervisor.subsystem_a().worker_ticks(1),
        a1_frozen,
        "SubsystemA worker 1 must not advance after shutdown_subsystem_a()"
    );
    assert!(supervisor.subsystem_b().worker_ticks(0) >= b0_before + 3);
    assert!(supervisor.subsystem_b().worker_ticks(1) >= b1_before + 3);

    // Step 3: Cancel root and drain everything.
    timeout(WATCHDOG, supervisor.shutdown_all())
        .await
        .expect("watchdog elapsed in shutdown_all");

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
    assert_subsystem_flushes(&b_events, supervisor.subsystem_b(), true);

    let mut all_events = a_events;
    all_events.extend(b_events);
    assert_all_flushes(&all_events, &supervisor, true);
}

/// Proves via pinned polling (no clock-based stall assumption) that when cancellation arrives
/// while SubsystemA workers are mid-operation, `shutdown_subsystem_a()` cancels A's child token
/// and remains `Pending` until both in-flight operations finish and flush (R1, R2, R8, R9).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mid_operation_cancellation_waits_for_in_flight_completion() {
    let (audit_tx, mut audit_rx) = mpsc::channel(16);
    let (entered_tx, mut entered_rx) = mpsc::unbounded_channel();
    let release = CancellationToken::new();

    let gate = WorkGate {
        entered: entered_tx,
        release: release.clone(),
    };

    let supervisor = RootSupervisor::start(
        WorkerConfig {
            tick_interval: Duration::from_millis(1),
            work_duration: Duration::ZERO,
            gate: Some(gate),
        },
        WorkerConfig::default(),
        audit_tx,
    );

    // Counting entry channel: wait for both distinct SubsystemA workers to enter in-flight work.
    wait_for_gate_entries(
        &mut entered_rx,
        BTreeSet::from([("SubsystemA", 0), ("SubsystemA", 1)]),
    )
    .await;

    // Pin and poll shutdown_subsystem_a() directly without spawning (R2).
    let shutdown = supervisor.shutdown_subsystem_a();
    tokio::pin!(shutdown);
    assert!(
        poll_once(shutdown.as_mut()).await.is_pending(),
        "shutdown_subsystem_a must be Pending while SubsystemA workers are held mid-operation"
    );

    // Verify cancellation already took effect, while workers remain active and unflushed.
    assert!(supervisor.subsystem_a().is_cancelled());
    assert!(supervisor.subsystem_a().tracker().is_closed());
    assert!(!supervisor.root_token().is_cancelled());
    assert!(!supervisor.subsystem_b().is_cancelled());
    assert_eq!(supervisor.subsystem_a().active_tasks(), 2);
    assert_eq!(supervisor.subsystem_a().in_flight_aborted(), 0);
    assert!(drain_available(&mut audit_rx).is_empty());

    // Latched release: both held workers complete their in-flight operation and flush.
    release.cancel();

    timeout(WATCHDOG, shutdown)
        .await
        .expect("watchdog elapsed awaiting shutdown_subsystem_a after gate release");

    assert_eq!(supervisor.subsystem_a().worker_ticks(0), 1);
    assert_eq!(supervisor.subsystem_a().worker_ticks(1), 1);
    assert_eq!(supervisor.subsystem_a().ticks(), 2);
    assert_eq!(supervisor.subsystem_a().in_flight_aborted(), 0);
    assert!(supervisor.subsystem_a().is_empty());

    let a_events = drain_available(&mut audit_rx);
    assert_subsystem_flushes(&a_events, supervisor.subsystem_a(), true);

    timeout(WATCHDOG, supervisor.shutdown_all())
        .await
        .expect("watchdog elapsed in shutdown_all");

    let b_events = drain_available(&mut audit_rx);
    assert_subsystem_flushes(&b_events, supervisor.subsystem_b(), false);
    assert!(supervisor.subsystem_b().is_empty());
    assert!(supervisor.root_tracker().is_empty());
    assert_eq!(supervisor.subsystem_b().in_flight_aborted(), 0);
}

/// Proves via pinned polling that when all four workers across both subsystems are held
/// mid-operation, `shutdown_all()` cancels root + both children and remains `Pending` until
/// all four complete and flush (R4).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mid_operation_shutdown_all_waits_for_all_four_workers() {
    let (audit_tx, mut audit_rx) = mpsc::channel(16);
    let (entered_tx, mut entered_rx) = mpsc::unbounded_channel();
    let release = CancellationToken::new();

    let gate = WorkGate {
        entered: entered_tx,
        release: release.clone(),
    };
    let gated_cfg = WorkerConfig {
        tick_interval: Duration::from_millis(1),
        work_duration: Duration::ZERO,
        gate: Some(gate),
    };

    let supervisor = RootSupervisor::start(gated_cfg.clone(), gated_cfg, audit_tx);

    // Wait until all four distinct workers are held inside their in-flight operation.
    wait_for_gate_entries(
        &mut entered_rx,
        BTreeSet::from([
            ("SubsystemA", 0),
            ("SubsystemA", 1),
            ("SubsystemB", 0),
            ("SubsystemB", 1),
        ]),
    )
    .await;

    // Pin and poll shutdown_all() directly.
    let shutdown = supervisor.shutdown_all();
    tokio::pin!(shutdown);
    assert!(
        poll_once(shutdown.as_mut()).await.is_pending(),
        "shutdown_all must be Pending while all four workers are held mid-operation"
    );

    assert!(supervisor.root_token().is_cancelled());
    assert!(supervisor.subsystem_a().is_cancelled());
    assert!(supervisor.subsystem_b().is_cancelled());
    assert!(supervisor.subsystem_a().tracker().is_closed());
    assert!(supervisor.subsystem_b().tracker().is_closed());
    assert!(supervisor.root_tracker().is_closed());
    assert_eq!(supervisor.subsystem_a().active_tasks(), 2);
    assert_eq!(supervisor.subsystem_b().active_tasks(), 2);
    assert_eq!(supervisor.root_active_tasks(), 2);
    assert!(drain_available(&mut audit_rx).is_empty());
    assert_eq!(supervisor.subsystem_a().in_flight_aborted(), 0);
    assert_eq!(supervisor.subsystem_b().in_flight_aborted(), 0);

    // Release all four workers.
    release.cancel();

    timeout(WATCHDOG, shutdown)
        .await
        .expect("watchdog elapsed awaiting shutdown_all after gate release");

    assert_eq!(supervisor.subsystem_a().worker_ticks(0), 1);
    assert_eq!(supervisor.subsystem_a().worker_ticks(1), 1);
    assert_eq!(supervisor.subsystem_b().worker_ticks(0), 1);
    assert_eq!(supervisor.subsystem_b().worker_ticks(1), 1);
    assert!(supervisor.subsystem_a().is_empty());
    assert!(supervisor.subsystem_b().is_empty());
    assert!(supervisor.root_tracker().is_empty());
    assert_eq!(supervisor.subsystem_a().in_flight_aborted(), 0);
    assert_eq!(supervisor.subsystem_b().in_flight_aborted(), 0);

    let events = drain_available(&mut audit_rx);
    assert_all_flushes(&events, &supervisor, true);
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
    let (entered_tx, mut entered_rx) = mpsc::unbounded_channel();
    let never_completes = CancellationToken::new();
    let (audit_tx, mut audit_rx) = mpsc::channel(4);

    let t = token.clone();
    let ab = Arc::clone(&aborted);
    let nc = never_completes.clone();
    tracker.spawn(async move {
        tokio::select! {
            biased;
            () = t.cancelled() => {}
            () = async {
                let _guard = InFlightGuard::new(ab);
                let _ = entered_tx.send(());
                nc.cancelled().await;
            } => {}
        }
        let _ = audit_tx.send("flushed").await;
    });

    timeout(WATCHDOG, entered_rx.recv())
        .await
        .expect("watchdog elapsed waiting for select arm entry")
        .expect("entered channel closed unexpectedly");

    token.cancel();
    tracker.close();
    timeout(WATCHDOG, tracker.wait())
        .await
        .expect("watchdog elapsed waiting for select probe drain");

    // Even though TaskTracker drained and the teardown flush ran, the in-flight future was dropped.
    assert_eq!(audit_rx.try_recv().ok(), Some("flushed"));
    assert_eq!(
        aborted.load(Ordering::SeqCst),
        1,
        "placing in-flight work inside select! drops mid-operation state on cancel"
    );
}

/// Verifies calling `shutdown_all()` directly (without prior `shutdown_subsystem_a()`) drains
/// everything on the FIRST call, and a second call is an idempotent no-op (R5, R8, R9).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn root_shutdown_cancels_both_subsystems_directly() {
    let (audit_tx, mut audit_rx) = mpsc::channel(32);
    let supervisor =
        RootSupervisor::start(WorkerConfig::default(), WorkerConfig::default(), audit_tx);

    wait_until(
        || {
            supervisor.subsystem_a().worker_ticks(0) >= 1
                && supervisor.subsystem_a().worker_ticks(1) >= 1
                && supervisor.subsystem_b().worker_ticks(0) >= 1
                && supervisor.subsystem_b().worker_ticks(1) >= 1
        },
        "all four workers to process at least one tick",
    )
    .await;

    // First call must cancel, drain all trackers, and record all four distinct flushes.
    timeout(WATCHDOG, supervisor.shutdown_all())
        .await
        .expect("watchdog elapsed on first shutdown_all");

    assert!(supervisor.root_token().is_cancelled());
    assert!(supervisor.subsystem_a().is_cancelled());
    assert!(supervisor.subsystem_b().is_cancelled());
    assert!(supervisor.subsystem_a().is_empty());
    assert!(supervisor.subsystem_b().is_empty());
    assert!(supervisor.root_tracker().is_empty());
    assert_eq!(supervisor.subsystem_a().in_flight_aborted(), 0);
    assert_eq!(supervisor.subsystem_b().in_flight_aborted(), 0);

    let first_events = drain_available(&mut audit_rx);
    assert_all_flushes(&first_events, &supervisor, true);

    // Second call must return immediately under watchdog and emit no additional events.
    timeout(WATCHDOG, supervisor.shutdown_all())
        .await
        .expect("watchdog elapsed on second shutdown_all");

    assert!(drain_available(&mut audit_rx).is_empty());
    assert!(supervisor.subsystem_a().is_empty());
    assert!(supervisor.subsystem_b().is_empty());
    assert!(supervisor.root_tracker().is_empty());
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
    timeout(WATCHDOG, tracker.wait())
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
    let join0 = timeout(WATCHDOG, handle0)
        .await
        .expect("watchdog elapsed awaiting panicking handle");
    assert!(join0.is_err() && join0.unwrap_err().is_panic());
    let join1 = timeout(WATCHDOG, handle1)
        .await
        .expect("watchdog elapsed awaiting healthy handle");
    assert!(join1.is_ok());
}

/// Probes two tokio-util behaviors:
/// 1. `TaskTracker::close()` does NOT reject subsequent `spawn()` calls; it only enables `wait()`
///    to resolve when the count hits zero. Spawning after close re-increments `len()`.
/// 2. Dropping a `CancellationToken` does not cancel children unless `drop_guard()` is used;
///    and `DropGuard` only signals cancellation synchronously (it cannot await drain).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn spawn_after_close_and_drop_guard_behavior() {
    // Observation 1: close() does not prevent spawn().
    let tracker = TaskTracker::new();
    tracker.close();
    timeout(WATCHDOG, tracker.wait())
        .await
        .expect("closed empty tracker must resolve immediately");
    assert!(tracker.is_closed());
    assert!(tracker.is_empty());

    let release = CancellationToken::new();
    let r = release.clone();
    tracker.spawn(async move {
        r.cancelled().await;
    });
    // Task was accepted despite tracker already being closed.
    assert_eq!(tracker.len(), 1);
    release.cancel();
    timeout(WATCHDOG, tracker.wait())
        .await
        .expect("watchdog elapsed draining late-spawned task");
    assert!(tracker.is_empty());

    // Observation 2: plain CancellationToken drop does NOT cancel children; DropGuard does.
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

/// Probes bounded mpsc backpressure during teardown purely via state (no clock-based stall check):
/// 1. With `mpsc::channel(1)` and 4 workers flushing without a concurrent consumer, exactly 1
///    worker fills the single slot and exits while the remaining 3 block in `send().await`.
/// 2. Asserts the cause directly: `probe_tx.capacity() == 0`, tokens cancelled, 3 workers still
///    tracked across both subsystems, and pinned `shutdown_all()` is `Pending`.
/// 3. Once a concurrent reader drains `audit_rx`, `shutdown_all()` completes with all 4 distinct
///    flushes and empty trackers (R7, R8, R9).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bounded_mpsc_teardown_backpressure_deadlock_probe() {
    let (audit_tx, mut audit_rx) = mpsc::channel(1);
    let probe_tx = audit_tx.clone();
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

    wait_until(
        || {
            supervisor.subsystem_a().worker_ticks(0) >= 1
                && supervisor.subsystem_a().worker_ticks(1) >= 1
                && supervisor.subsystem_b().worker_ticks(0) >= 1
                && supervisor.subsystem_b().worker_ticks(1) >= 1
        },
        "all four workers to process ticks before backpressure shutdown",
    )
    .await;

    let shutdown = supervisor.shutdown_all();
    tokio::pin!(shutdown);

    // Initiate cancellation + tracker close via pinned poll; cannot finish because channel cap=1.
    assert!(
        poll_once(shutdown.as_mut()).await.is_pending(),
        "shutdown_all must not complete while channel(1) blocks remaining workers"
    );

    // Wait until the first flushing worker fills the single buffer slot and exits, leaving 3 stuck.
    wait_until(
        || {
            probe_tx.capacity() == 0
                && supervisor.subsystem_a().active_tasks() + supervisor.subsystem_b().active_tasks()
                    == 3
        },
        "first worker to fill mpsc(1) while remaining three block on backpressure",
    )
    .await;

    // Prove the stall cause from state (R7).
    assert_eq!(
        probe_tx.capacity(),
        0,
        "channel must have zero free capacity"
    );
    assert!(supervisor.root_token().is_cancelled());
    assert!(supervisor.subsystem_a().is_cancelled());
    assert!(supervisor.subsystem_b().is_cancelled());
    assert!(supervisor.subsystem_a().active_tasks() >= 1);
    assert!(supervisor.subsystem_b().active_tasks() >= 1);
    assert_eq!(
        supervisor.subsystem_a().active_tasks() + supervisor.subsystem_b().active_tasks(),
        3
    );
    assert_eq!(supervisor.root_active_tasks(), 2);
    assert!(
        poll_once(shutdown.as_mut()).await.is_pending(),
        "shutdown_all must remain Pending while teardown sends are blocked by full mpsc(1)"
    );

    // Drop probe sender so audit_rx terminates cleanly once all 4 workers exit, then drain.
    drop(probe_tx);
    let reader = tokio::spawn(async move {
        let mut received = Vec::new();
        while let Some(ev) = audit_rx.recv().await {
            received.push(ev);
        }
        received
    });

    timeout(WATCHDOG, shutdown)
        .await
        .expect("shutdown_all should complete once consumer drains the bounded mpsc channel");

    let events = timeout(WATCHDOG, reader)
        .await
        .expect("watchdog elapsed awaiting reader task")
        .expect("reader task must not panic");

    assert_all_flushes(&events, &supervisor, true);
    assert!(supervisor.subsystem_a().is_empty());
    assert!(supervisor.subsystem_b().is_empty());
    assert!(supervisor.root_tracker().is_empty());
}

/// Stress-tests determinism across 100 full start -> partial drain -> full drain cycles
/// and prints drain latency percentiles (run with `-- --nocapture` to inspect) (R3, R6, R8, R9).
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

        wait_until(
            || {
                supervisor.subsystem_a().worker_ticks(0) >= 1
                    && supervisor.subsystem_a().worker_ticks(1) >= 1
                    && supervisor.subsystem_b().worker_ticks(0) >= 1
                    && supervisor.subsystem_b().worker_ticks(1) >= 1
            },
            &format!("cycle {cycle}: all four workers to tick"),
        )
        .await;

        let t0 = Instant::now();
        timeout(WATCHDOG, supervisor.shutdown_subsystem_a())
            .await
            .unwrap_or_else(|_| panic!("cycle {cycle}: watchdog elapsed in shutdown_subsystem_a"));
        partial_us.push(t0.elapsed().as_micros());

        // Assert partial shutdown did not cancel root or SubsystemB (R6).
        assert!(supervisor.subsystem_a().is_cancelled());
        assert!(
            !supervisor.root_token().is_cancelled(),
            "cycle {cycle}: partial shutdown must not cancel root token"
        );
        assert!(
            !supervisor.subsystem_b().is_cancelled(),
            "cycle {cycle}: partial shutdown must not cancel SubsystemB token"
        );
        assert_eq!(
            supervisor.subsystem_b().active_tasks(),
            2,
            "cycle {cycle}: SubsystemB must keep 2 active workers after partial shutdown"
        );
        assert!(supervisor.subsystem_a().is_empty());
        assert_eq!(supervisor.subsystem_a().in_flight_aborted(), 0);

        let a_events = drain_available(&mut audit_rx);
        assert_subsystem_flushes(&a_events, supervisor.subsystem_a(), true);

        let a0_frozen = supervisor.subsystem_a().worker_ticks(0);
        let a1_frozen = supervisor.subsystem_a().worker_ticks(1);
        let b0_before = supervisor.subsystem_b().worker_ticks(0);
        let b1_before = supervisor.subsystem_b().worker_ticks(1);

        wait_until(
            || {
                supervisor.subsystem_b().worker_ticks(0) >= b0_before + 1
                    && supervisor.subsystem_b().worker_ticks(1) >= b1_before + 1
            },
            &format!("cycle {cycle}: both SubsystemB workers to advance after partial shutdown"),
        )
        .await;

        assert_eq!(supervisor.subsystem_a().worker_ticks(0), a0_frozen);
        assert_eq!(supervisor.subsystem_a().worker_ticks(1), a1_frozen);

        let t1 = Instant::now();
        timeout(WATCHDOG, supervisor.shutdown_all())
            .await
            .unwrap_or_else(|_| panic!("cycle {cycle}: watchdog elapsed in shutdown_all"));
        full_us.push(t1.elapsed().as_micros());

        let b_events = drain_available(&mut audit_rx);
        assert_subsystem_flushes(&b_events, supervisor.subsystem_b(), true);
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
