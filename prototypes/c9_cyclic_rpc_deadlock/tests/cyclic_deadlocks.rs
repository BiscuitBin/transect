use c9_cyclic_rpc_deadlock::naive_bounded_send_cycle::{self, ForwardMsg};
use c9_cyclic_rpc_deadlock::naive_mutual_rpc;
use c9_cyclic_rpc_deadlock::non_blocking_select_rpc::{self, InFlightLimit, SelectOptions};
use c9_cyclic_rpc_deadlock::split_async_rpc::{self, SendPolicy, SplitMsg, SplitOptions};
use c9_cyclic_rpc_deadlock::timeout_and_try_reserve_rpc::bounded_forward::{
    self, BoundedForwardMsg,
};
use c9_cyclic_rpc_deadlock::timeout_and_try_reserve_rpc::{self, BudgetConfig, ReservePolicy};
use c9_cyclic_rpc_deadlock::{ForwardSnapshot, ForwardStats, ReleaseGate, RpcError, RpcMsg};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{Barrier, oneshot};

/// Shared completion condition for Case 1 deadlock tests, controls, Fix 1, Fix 2, and Fix 3:
/// awaits both external callers' `oneshot::Receiver` replies.
async fn await_both_rpc_replies(
    rx_a: oneshot::Receiver<Result<String, RpcError>>,
    rx_b: oneshot::Receiver<Result<String, RpcError>>,
) -> (
    Result<Result<String, RpcError>, oneshot::error::RecvError>,
    Result<Result<String, RpcError>, oneshot::error::RecvError>,
) {
    tokio::join!(rx_a, rx_b)
}

/// Shared completion condition for Case 2 deadlock tests and controls:
/// awaits both actors finishing `expected_batches` and receiving `expected_items`
/// forwarded items from their peer (using `watch::Receiver::wait_for`, zero `oneshot`s).
async fn await_forward_cycle_completion(
    stats_a: &ForwardStats,
    stats_b: &ForwardStats,
    expected_batches: u64,
    expected_items: u64,
) -> (ForwardSnapshot, ForwardSnapshot) {
    tokio::join!(
        stats_a.wait_until(|s| {
            s.batches_completed >= expected_batches && s.items_received >= expected_items
        }),
        stats_b.wait_until(|s| {
            s.batches_completed >= expected_batches && s.items_received >= expected_items
        }),
    )
}

fn format_rpc_result(res: &Result<String, RpcError>) -> String {
    match res {
        Ok(val) => format!("Ok({val})"),
        Err(err) => format!("Err({err})"),
    }
}

// ============================================================================
// Required Test 1: Deadlock Case 1 (Mutual Synchronous RPC Wait, capacity 4)
// ============================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_inline_mutual_rpc_deadlocks() {
    let barrier = Arc::new(Barrier::new(2));
    let pair = naive_mutual_rpc::spawn_pair(4, Some(barrier));

    let external_sends_completed = Arc::new(AtomicBool::new(false));
    let sends_flag = Arc::clone(&external_sends_completed);
    let send_nanos = Arc::new(AtomicU64::new(0));
    let send_nanos_clone = Arc::clone(&send_nanos);

    let tx_a = pair.tx_a.clone();
    let tx_b = pair.tx_b.clone();

    let awaiting_desc = "both external caller oneshot::Receiver replies (reply_a_rx, reply_b_rx) via tokio::join! after sending both ExternalTriggers inside the 150ms guard";
    let start = Instant::now();
    let outcome = tokio::time::timeout(Duration::from_millis(150), async move {
        let (reply_a_tx, reply_a_rx) = oneshot::channel();
        let (reply_b_tx, reply_b_rx) = oneshot::channel();

        let send_start = Instant::now();
        let (send_a, send_b) = tokio::join!(
            tx_a.send(RpcMsg::external_trigger(reply_a_tx)),
            tx_b.send(RpcMsg::external_trigger(reply_b_tx)),
        );
        send_a.expect("send ExternalTrigger to ActorA");
        send_b.expect("send ExternalTrigger to ActorB");
        send_nanos_clone.store(send_start.elapsed().as_nanos() as u64, Ordering::Release);
        sends_flag.store(true, Ordering::Release);

        await_both_rpc_replies(reply_a_rx, reply_b_rx).await
    })
    .await;
    let elapsed = start.elapsed();

    let snap_a = pair.stats_a.snapshot();
    let snap_b = pair.stats_b.snapshot();
    let send_ms = send_nanos.load(Ordering::Acquire) as f64 / 1_000_000.0;

    println!(
        "[test_inline_mutual_rpc_deadlocks] elapsed={:.2}ms (guard=150ms, external_sends_completed={}, external_sends={:.3}ms) | awaiting: {awaiting_desc} | ActorA={snap_a:?} | ActorB={snap_b:?}",
        elapsed.as_secs_f64() * 1000.0,
        external_sends_completed.load(Ordering::Acquire),
        send_ms,
    );

    assert!(
        outcome.is_err(),
        "expected outer 150ms timeout to fire on mutual inline RPC deadlock, got {outcome:?}"
    );
    assert!(
        external_sends_completed.load(Ordering::Acquire),
        "test's own ExternalTrigger sends must complete before waiting; timeout must not be from test send"
    );
    // Prove simultaneous trigger: both actors received ExternalTrigger AND sent PeerQuery
    // before either could answer the peer's PeerQuery.
    assert_eq!(snap_a.external_triggers_received, 1);
    assert_eq!(snap_b.external_triggers_received, 1);
    assert_eq!(snap_a.peer_queries_sent, 1);
    assert_eq!(snap_b.peer_queries_sent, 1);
    assert_eq!(snap_a.peer_queries_handled, 0);
    assert_eq!(snap_b.peer_queries_handled, 0);
    assert_eq!(snap_a.external_triggers_completed, 0);
    assert_eq!(snap_b.external_triggers_completed, 0);

    pair.shutdown().await;
}

// ============================================================================
// Required Test 2: Deadlock Case 2 (Bounded Forward Send Cycle, capacity 1)
// ============================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_bounded_forward_cycle_deadlocks() {
    let barrier = Arc::new(Barrier::new(2));
    let pair = naive_bounded_send_cycle::spawn_pair(1, Some(barrier));

    let external_sends_completed = Arc::new(AtomicBool::new(false));
    let sends_flag = Arc::clone(&external_sends_completed);
    let tx_a = pair.tx_a.clone();
    let tx_b = pair.tx_b.clone();
    let stats_a = Arc::clone(&pair.stats_a);
    let stats_b = Arc::clone(&pair.stats_b);

    let awaiting_desc = "ActorA & ActorB to each complete ForwardBatch(4) and receive 4 ForwardedItems (via watch::Receiver::wait_for, zero oneshots)";
    let start = Instant::now();
    let outcome = tokio::time::timeout(Duration::from_millis(150), async move {
        let (send_a, send_b) = tokio::join!(
            tx_a.send(ForwardMsg::ForwardBatch(4)),
            tx_b.send(ForwardMsg::ForwardBatch(4)),
        );
        send_a.expect("send ForwardBatch(4) to ActorA");
        send_b.expect("send ForwardBatch(4) to ActorB");
        sends_flag.store(true, Ordering::Release);

        await_forward_cycle_completion(&stats_a, &stats_b, 1, 4).await
    })
    .await;
    let elapsed = start.elapsed();

    let snap_a = pair.stats_a.snapshot();
    let snap_b = pair.stats_b.snapshot();

    println!(
        "[test_bounded_forward_cycle_deadlocks] elapsed={:.2}ms (guard=150ms, external_sends_completed={}) | awaiting: {awaiting_desc} | ActorA={snap_a:?} | ActorB={snap_b:?}",
        elapsed.as_secs_f64() * 1000.0,
        external_sends_completed.load(Ordering::Acquire),
    );

    assert!(
        outcome.is_err(),
        "expected outer 150ms timeout to fire on bounded forward send cycle, got {outcome:?}"
    );
    assert!(
        external_sends_completed.load(Ordering::Acquire),
        "test's own ForwardBatch sends must complete before waiting; timeout must not be from test send"
    );
    assert_eq!(snap_a.batches_started, 1);
    assert_eq!(snap_b.batches_started, 1);
    assert_eq!(
        snap_a.items_sent, 1,
        "ActorA should fill ActorB's 1-slot channel"
    );
    assert_eq!(
        snap_b.items_sent, 1,
        "ActorB should fill ActorA's 1-slot channel"
    );
    assert_eq!(
        snap_a.items_send_attempted, 2,
        "ActorA should block on item #2"
    );
    assert_eq!(
        snap_b.items_send_attempted, 2,
        "ActorB should block on item #2"
    );
    assert_eq!(snap_a.items_received, 0);
    assert_eq!(snap_b.items_received, 0);
    assert_eq!(snap_a.batches_completed, 0);
    assert_eq!(snap_b.batches_completed, 0);

    pair.shutdown().await;
}

// ============================================================================
// Required Test 3: Fix 1 (Timeout + Reserve Budget Recovers Cleanly)
// ============================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_timeout_and_try_reserve_recovers_cleanly() {
    let budget = BudgetConfig {
        reserve: ReservePolicy::TimedReserve(Duration::from_millis(20)),
        reply_timeout: Duration::from_millis(40),
    };
    let barrier = Arc::new(Barrier::new(2));
    let pair = timeout_and_try_reserve_rpc::spawn_pair(4, budget, Some(barrier));

    // Phase 1: Trigger simultaneous cyclic mutual RPCs; assert resolution in [40ms, 120ms).
    let (reply_a_tx, reply_a_rx) = oneshot::channel();
    let (reply_b_tx, reply_b_rx) = oneshot::channel();

    let cycle_start = Instant::now();
    pair.tx_a
        .send(RpcMsg::external_trigger(reply_a_tx))
        .await
        .expect("send cyclic trigger to ActorA");
    pair.tx_b
        .send(RpcMsg::external_trigger(reply_b_tx))
        .await
        .expect("send cyclic trigger to ActorB");

    let cycle_res = tokio::time::timeout(
        Duration::from_millis(120),
        await_both_rpc_replies(reply_a_rx, reply_b_rx),
    )
    .await
    .expect("cyclic burst must resolve within 120ms");
    let cycle_elapsed = cycle_start.elapsed();

    // Snapshot immediately after the cyclic burst resolves, before the recovery request.
    let cycle_snap_a = pair.stats_a.snapshot();
    let cycle_snap_b = pair.stats_b.snapshot();

    let res_a = cycle_res.0.expect("ActorA external reply channel open");
    let res_b = cycle_res.1.expect("ActorB external reply channel open");

    let is_ok_or_expected_err = |r: &Result<String, RpcError>| {
        matches!(r, Ok(_) | Err(RpcError::Timeout | RpcError::PeerOverloaded))
    };
    let is_expected_err = |r: &Result<String, RpcError>| {
        matches!(r, Err(RpcError::Timeout | RpcError::PeerOverloaded))
    };

    assert!(
        is_ok_or_expected_err(&res_a) && is_ok_or_expected_err(&res_b),
        "each caller must get Ok or Timeout/PeerOverloaded, got A={res_a:?}, B={res_b:?}"
    );
    assert!(
        !(res_a.is_ok() && res_b.is_ok()),
        "both callers must not succeed without a timeout breaking the cycle: A={res_a:?}, B={res_b:?}"
    );
    assert!(
        is_expected_err(&res_a) || is_expected_err(&res_b),
        "expected at least one caller to surface Timeout or PeerOverloaded, got A={res_a:?}, B={res_b:?}"
    );
    assert!(
        cycle_elapsed >= Duration::from_millis(40),
        "cyclic burst resolved in {cycle_elapsed:?} (< 40ms reply timeout), so timeout did not break the cycle"
    );
    assert!(
        cycle_elapsed < Duration::from_millis(120),
        "cyclic burst took {cycle_elapsed:?}, exceeding 120ms bound"
    );
    // Prove both actors actually sent their PeerQuery before the cycle resolved.
    assert_eq!(cycle_snap_a.peer_queries_sent, 1);
    assert_eq!(cycle_snap_b.peer_queries_sent, 1);

    // Phase 2: Immediately send a single unidirectional ExternalTrigger to ActorA alone
    // and assert it succeeds in < 30ms.
    let (rec_tx, rec_rx) = oneshot::channel();
    let recovery_start = Instant::now();
    pair.tx_a
        .send(RpcMsg::external_trigger(rec_tx))
        .await
        .expect("send unidirectional recovery trigger to ActorA");
    let recovery_res = tokio::time::timeout(Duration::from_millis(30), rec_rx)
        .await
        .expect("unidirectional recovery request must resolve within 30ms")
        .expect("ActorA recovery reply channel open");
    let recovery_elapsed = recovery_start.elapsed();

    println!(
        "[test_timeout_and_try_reserve_recovers_cleanly] cycle_elapsed={:.2}ms (bound=40..120ms) | caller_a={} | caller_b={} | cycle_sent=(A:{}, B:{}) | recovery_elapsed={:.2}ms (bound=30ms) | recovery={} | ActorA={:?} | ActorB={:?}",
        cycle_elapsed.as_secs_f64() * 1000.0,
        format_rpc_result(&res_a),
        format_rpc_result(&res_b),
        cycle_snap_a.peer_queries_sent,
        cycle_snap_b.peer_queries_sent,
        recovery_elapsed.as_secs_f64() * 1000.0,
        format_rpc_result(&recovery_res),
        pair.stats_a.snapshot(),
        pair.stats_b.snapshot(),
    );

    assert_eq!(recovery_res, Ok("ActorA<-pong-from-ActorB".to_string()));
    assert!(
        recovery_elapsed < Duration::from_millis(30),
        "recovery took {recovery_elapsed:?}, exceeding 30ms bound"
    );

    pair.shutdown().await;
}

// ============================================================================
// Required Test 4: Fix 2 (Non-Blocking select! + JoinSet Resolves Without Error)
// ============================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_non_blocking_select_resolves_mutual_rpc_without_error() {
    // The test-controlled gate sits inside each spawned outbound RPC task *after*
    // `peer.send(PeerQuery)` and *before* returning to `pending_rpcs.join_next()`.
    // Crucially, the main `select!` loop (`rx.recv()` and `PeerQuery` handling) NEVER
    // waits on this gate, so we prove both outbound RPCs overlap in-flight simultaneously
    // while both main loops remain free to answer each other's queries.
    let (gate_ctrl, gate) = ReleaseGate::new();
    let pair = non_blocking_select_rpc::spawn_pair_with_options(
        4,
        SelectOptions {
            sync_barrier: Some(Arc::new(Barrier::new(2))),
            outbound_completion_gate: Some(gate),
            ..SelectOptions::default()
        },
    );

    let (reply_a_tx, reply_a_rx) = oneshot::channel();
    let (reply_b_tx, reply_b_rx) = oneshot::channel();

    let start = Instant::now();
    let (mid_a, mid_b, res_a, res_b) = tokio::time::timeout(Duration::from_millis(100), async {
        pair.tx_a
            .send(RpcMsg::external_trigger_with_id(1, reply_a_tx))
            .await
            .expect("send ExternalTrigger#1 to ActorA");
        pair.tx_b
            .send(RpcMsg::external_trigger_with_id(2, reply_b_tx))
            .await
            .expect("send ExternalTrigger#2 to ActorB");

        // Wait while gate is HELD until BOTH spawned outbound RPC tasks have sent PeerQuery.
        let (mid_a, mid_b) = tokio::join!(
            pair.stats_a.wait_until(|s| s.peer_queries_sent >= 1),
            pair.stats_b.wait_until(|s| s.peer_queries_sent >= 1),
        );
        // Snapshot while gate is STILL held to prove overlap: both PeerQueries sent,
        // neither external trigger completed yet.
        let held_a = pair.stats_a.snapshot();
        let held_b = pair.stats_b.snapshot();
        assert_eq!(mid_a.peer_queries_sent, 1);
        assert_eq!(mid_b.peer_queries_sent, 1);
        assert_eq!(held_a.peer_queries_sent, 1);
        assert_eq!(held_b.peer_queries_sent, 1);
        assert_eq!(held_a.external_triggers_completed, 0);
        assert_eq!(held_b.external_triggers_completed, 0);
        assert_eq!(held_a.in_flight_current, 1);
        assert_eq!(held_b.in_flight_current, 1);

        gate_ctrl.release();

        let (res_a, res_b) = await_both_rpc_replies(reply_a_rx, reply_b_rx).await;
        (held_a, held_b, res_a, res_b)
    })
    .await
    .expect("non-blocking select! mutual RPC must resolve within 100ms");
    let elapsed = start.elapsed();

    let res_a = res_a.expect("ActorA external reply channel open");
    let res_b = res_b.expect("ActorB external reply channel open");
    let snap_a = pair.stats_a.snapshot();
    let snap_b = pair.stats_b.snapshot();

    println!(
        "[test_non_blocking_select_resolves_mutual_rpc_without_error] elapsed={:.2}ms (bound=100ms) | while_gated=(A:sent={},done={},inflight={}; B:sent={},done={},inflight={}) | caller_a={} | caller_b={} | ActorA={snap_a:?} | ActorB={snap_b:?}",
        elapsed.as_secs_f64() * 1000.0,
        mid_a.peer_queries_sent,
        mid_a.external_triggers_completed,
        mid_a.in_flight_current,
        mid_b.peer_queries_sent,
        mid_b.external_triggers_completed,
        mid_b.in_flight_current,
        format_rpc_result(&res_a),
        format_rpc_result(&res_b),
    );

    assert_eq!(res_a, Ok("ActorA<-pong-from-ActorB#1".to_string()));
    assert_eq!(res_b, Ok("ActorB<-pong-from-ActorA#2".to_string()));
    assert!(
        elapsed < Duration::from_millis(100),
        "select! mutual RPC took {elapsed:?}, exceeding 100ms bound"
    );
    assert_eq!(snap_a.external_triggers_received, 1);
    assert_eq!(snap_b.external_triggers_received, 1);
    assert_eq!(snap_a.peer_queries_sent, 1);
    assert_eq!(snap_b.peer_queries_sent, 1);
    assert_eq!(snap_a.peer_queries_handled, 1);
    assert_eq!(snap_b.peer_queries_handled, 1);
    assert_eq!(snap_a.external_triggers_completed, 1);
    assert_eq!(snap_b.external_triggers_completed, 1);
    assert_eq!(snap_a.in_flight_current, 0);
    assert_eq!(snap_b.in_flight_current, 0);

    pair.shutdown().await;
}

// ============================================================================
// Supplementary Tests: Real Deadlock Proofs, Controls, Interleavings, Capacity 2
// ============================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_case1_real_deadlock_multi_second_and_zero_progress() {
    let barrier = Arc::new(Barrier::new(2));
    let pair = naive_mutual_rpc::spawn_pair(4, Some(barrier));

    let (reply_a_tx, reply_a_rx) = oneshot::channel();
    let (reply_b_tx, reply_b_rx) = oneshot::channel();

    pair.tx_a
        .send(RpcMsg::external_trigger(reply_a_tx))
        .await
        .expect("send ExternalTrigger to ActorA");
    pair.tx_b
        .send(RpcMsg::external_trigger(reply_b_tx))
        .await
        .expect("send ExternalTrigger to ActorB");

    let mut both_replies = Box::pin(await_both_rpc_replies(reply_a_rx, reply_b_rx));

    // Phase 1: Allow actors to reach the deadlocked state (100ms), then snapshot counters.
    let settle_res = tokio::time::timeout(Duration::from_millis(100), &mut both_replies).await;
    assert!(settle_res.is_err(), "expected deadlock during 100ms settle");
    let before_a = pair.stats_a.snapshot();
    let before_b = pair.stats_b.snapshot();

    assert_eq!(before_a.external_triggers_received, 1);
    assert_eq!(before_b.external_triggers_received, 1);
    assert_eq!(before_a.peer_queries_sent, 1);
    assert_eq!(before_b.peer_queries_sent, 1);
    assert_eq!(before_a.peer_queries_handled, 0);
    assert_eq!(before_b.peer_queries_handled, 0);

    // Phase 2: Hold for 3 full seconds and verify still stuck with zero progress.
    let hold_start = Instant::now();
    let hold_res = tokio::time::timeout(Duration::from_secs(3), &mut both_replies).await;
    let hold_elapsed = hold_start.elapsed();
    let after_a = pair.stats_a.snapshot();
    let after_b = pair.stats_b.snapshot();

    println!(
        "[supp_case1_real_deadlock_multi_second_and_zero_progress] hold_elapsed={:.2}ms | awaiting: both caller oneshot::Receiver replies (reply_a_rx, reply_b_rx) | before=({before_a:?}, {before_b:?}) | after=({after_a:?}, {after_b:?})",
        hold_elapsed.as_secs_f64() * 1000.0,
    );

    assert!(
        hold_res.is_err(),
        "expected Case 1 to remain deadlocked after 3s"
    );
    assert_eq!(
        before_a, after_a,
        "ActorA made unexpected progress during 3s hold"
    );
    assert_eq!(
        before_b, after_b,
        "ActorB made unexpected progress during 3s hold"
    );

    pair.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_case1_control_without_cycle_completes_promptly() {
    // Control 1A: Same cyclic ActorA <-> ActorB topology (capacity 4), one-directional trigger.
    let cyclic_pair = naive_mutual_rpc::spawn_pair(4, None);
    let (reply_a_tx, reply_a_rx) = oneshot::channel();
    let start_one_dir = Instant::now();
    cyclic_pair
        .tx_a
        .send(RpcMsg::external_trigger(reply_a_tx))
        .await
        .expect("send one-directional trigger to ActorA");
    let one_dir_res = tokio::time::timeout(Duration::from_millis(150), reply_a_rx)
        .await
        .expect("one-directional control must not time out")
        .expect("reply channel open");
    let one_dir_elapsed = start_one_dir.elapsed();
    assert_eq!(one_dir_res, Ok("ActorA<-pong-from-ActorB".to_string()));
    cyclic_pair.shutdown().await;

    // Control 1B: Simultaneous ExternalTrigger on both ActorA and ActorB with the IDENTICAL
    // `await_both_rpc_replies(reply_a_rx, reply_b_rx)` completion condition and Barrier(2),
    // differing ONLY by removing the B -> A cycle edge.
    let acyclic_pair =
        naive_mutual_rpc::spawn_acyclic_control_pair(4, Some(Arc::new(Barrier::new(2))));
    let (acyc_a_tx, acyc_a_rx) = oneshot::channel();
    let (acyc_b_tx, acyc_b_rx) = oneshot::channel();
    let start_acyclic = Instant::now();
    acyclic_pair
        .tx_a
        .send(RpcMsg::external_trigger(acyc_a_tx))
        .await
        .expect("send trigger to ActorA");
    acyclic_pair
        .tx_b
        .send(RpcMsg::external_trigger(acyc_b_tx))
        .await
        .expect("send trigger to ActorB");
    let (res_a, res_b) = tokio::time::timeout(
        Duration::from_millis(150),
        await_both_rpc_replies(acyc_a_rx, acyc_b_rx),
    )
    .await
    .expect("acyclic simultaneous control must complete promptly");
    let acyclic_elapsed = start_acyclic.elapsed();

    assert_eq!(
        res_a.expect("ActorA reply open"),
        Ok("ActorA<-pong-from-ActorB".to_string())
    );
    assert_eq!(
        res_b.expect("ActorB reply open"),
        Ok("ActorB<-local".to_string())
    );
    acyclic_pair.shutdown().await;

    println!(
        "[supp_case1_control_without_cycle_completes_promptly] one_directional_elapsed={:.3}ms | acyclic_both_replies_elapsed={:.3}ms",
        one_dir_elapsed.as_secs_f64() * 1000.0,
        acyclic_elapsed.as_secs_f64() * 1000.0,
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_case1_sequential_schedule_succeeds_deterministically() {
    // Deterministic proof that a non-deadlocking interleaving exists on the naive cyclic pair:
    // trigger ActorA, await its reply, then trigger ActorB, await its reply.
    let pair = naive_mutual_rpc::spawn_pair(4, None);
    let start = Instant::now();

    let (a_tx, a_rx) = oneshot::channel();
    pair.tx_a
        .send(RpcMsg::external_trigger_with_id(1, a_tx))
        .await
        .unwrap();
    let res_a = tokio::time::timeout(Duration::from_millis(100), a_rx)
        .await
        .expect("sequential A->B must complete promptly")
        .unwrap();

    let (b_tx, b_rx) = oneshot::channel();
    pair.tx_b
        .send(RpcMsg::external_trigger_with_id(2, b_tx))
        .await
        .unwrap();
    let res_b = tokio::time::timeout(Duration::from_millis(100), b_rx)
        .await
        .expect("sequential B->A must complete promptly")
        .unwrap();

    let elapsed = start.elapsed();
    println!(
        "[supp_case1_sequential_schedule_succeeds_deterministically] elapsed={:.3}ms | res_a={} | res_b={}",
        elapsed.as_secs_f64() * 1000.0,
        format_rpc_result(&res_a),
        format_rpc_result(&res_b),
    );
    assert_eq!(res_a, Ok("ActorA<-pong-from-ActorB#1".to_string()));
    assert_eq!(res_b, Ok("ActorB<-pong-from-ActorA#2".to_string()));
    pair.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_case1_timing_interleaving_sensitivity() {
    // Empirical measurement (not a deadlock-rate pass/fail proof; passes with any split):
    // runs 20 un-barriered concurrent dispatches using only a pre-dispatch Barrier(2).
    let trials = 20usize;
    let mut deadlocked = 0usize;
    let mut succeeded = 0usize;
    let total_start = Instant::now();

    for _ in 0..trials {
        let pair = naive_mutual_rpc::spawn_pair(4, None);
        let dispatch_barrier = Arc::new(Barrier::new(2));

        let (reply_a_tx, reply_a_rx) = oneshot::channel();
        let (reply_b_tx, reply_b_rx) = oneshot::channel();

        let tx_a = pair.tx_a.clone();
        let tx_b = pair.tx_b.clone();
        let b1 = Arc::clone(&dispatch_barrier);
        let b2 = Arc::clone(&dispatch_barrier);

        let send_a = tokio::spawn(async move {
            b1.wait().await;
            tx_a.send(RpcMsg::external_trigger(reply_a_tx))
                .await
                .expect("dispatch A");
        });
        let send_b = tokio::spawn(async move {
            b2.wait().await;
            tx_b.send(RpcMsg::external_trigger(reply_b_tx))
                .await
                .expect("dispatch B");
        });
        let _ = tokio::join!(send_a, send_b);

        match tokio::time::timeout(
            Duration::from_millis(30),
            await_both_rpc_replies(reply_a_rx, reply_b_rx),
        )
        .await
        {
            Ok((Ok(Ok(_)), Ok(Ok(_)))) => {
                succeeded += 1;
            }
            Err(_elapsed) => {
                let sa = pair.stats_a.snapshot();
                let sb = pair.stats_b.snapshot();
                assert_eq!(sa.external_triggers_received, 1);
                assert_eq!(sb.external_triggers_received, 1);
                assert_eq!(sa.peer_queries_sent, 1);
                assert_eq!(sb.peer_queries_sent, 1);
                assert_eq!(sa.peer_queries_handled, 0);
                assert_eq!(sb.peer_queries_handled, 0);
                deadlocked += 1;
            }
            other => panic!("unexpected trial outcome: {other:?}"),
        }

        pair.shutdown().await;
    }

    println!(
        "[supp_case1_timing_interleaving_sensitivity] trials={trials} | deadlocked={deadlocked} | succeeded_without_deadlock={succeeded} | total_elapsed={:.2}ms",
        total_start.elapsed().as_secs_f64() * 1000.0,
    );
    assert_eq!(deadlocked + succeeded, trials);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_case2_real_deadlock_multi_second_and_zero_progress() {
    let barrier = Arc::new(Barrier::new(2));
    let pair = naive_bounded_send_cycle::spawn_pair(1, Some(barrier));

    let (send_a, send_b) = tokio::join!(
        pair.tx_a.send(ForwardMsg::ForwardBatch(4)),
        pair.tx_b.send(ForwardMsg::ForwardBatch(4)),
    );
    send_a.expect("send ForwardBatch(4) to ActorA");
    send_b.expect("send ForwardBatch(4) to ActorB");

    let mut completion = Box::pin(await_forward_cycle_completion(
        &pair.stats_a,
        &pair.stats_b,
        1,
        4,
    ));

    // Phase 1: Settle for 100ms, verify both actors filled peer's 1-slot channel and blocked on #2.
    let settle_res = tokio::time::timeout(Duration::from_millis(100), &mut completion).await;
    assert!(settle_res.is_err(), "expected deadlock during 100ms settle");
    let before_a = pair.stats_a.snapshot();
    let before_b = pair.stats_b.snapshot();
    assert_eq!(before_a.items_sent, 1);
    assert_eq!(before_b.items_sent, 1);
    assert_eq!(before_a.items_send_attempted, 2);
    assert_eq!(before_b.items_send_attempted, 2);
    assert_eq!(before_a.items_received, 0);
    assert_eq!(before_b.items_received, 0);

    // Phase 2: Hold for 3 full seconds and verify zero progress on every counter.
    let hold_start = Instant::now();
    let hold_res = tokio::time::timeout(Duration::from_secs(3), &mut completion).await;
    let hold_elapsed = hold_start.elapsed();
    let after_a = pair.stats_a.snapshot();
    let after_b = pair.stats_b.snapshot();

    println!(
        "[supp_case2_real_deadlock_multi_second_and_zero_progress] hold_elapsed={:.2}ms | awaiting: ActorA & ActorB to each complete ForwardBatch(4) and receive 4 ForwardedItems | before=({before_a:?}, {before_b:?}) | after=({after_a:?}, {after_b:?})",
        hold_elapsed.as_secs_f64() * 1000.0,
    );

    assert!(
        hold_res.is_err(),
        "expected Case 2 to remain deadlocked after 3s"
    );
    assert_eq!(
        before_a, after_a,
        "ActorA made unexpected progress during 3s hold"
    );
    assert_eq!(
        before_b, after_b,
        "ActorB made unexpected progress during 3s hold"
    );

    drop(completion);
    pair.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_case2_control_without_cycle_completes_promptly() {
    // Control 2A: IDENTICAL simultaneous ForwardBatch(4) + Barrier(2) + completion condition,
    // differing ONLY in mailbox capacity = 4 (large enough to buffer all 4 forwarded items).
    let wide_pair = naive_bounded_send_cycle::spawn_pair(4, Some(Arc::new(Barrier::new(2))));
    let start_wide = Instant::now();
    let (send_a, send_b) = tokio::join!(
        wide_pair.tx_a.send(ForwardMsg::ForwardBatch(4)),
        wide_pair.tx_b.send(ForwardMsg::ForwardBatch(4)),
    );
    send_a.expect("send ForwardBatch(4) to ActorA (cap=4)");
    send_b.expect("send ForwardBatch(4) to ActorB (cap=4)");

    let (snap_a, snap_b) = tokio::time::timeout(
        Duration::from_millis(150),
        await_forward_cycle_completion(&wide_pair.stats_a, &wide_pair.stats_b, 1, 4),
    )
    .await
    .expect("capacity-4 control must complete promptly");
    let wide_elapsed = start_wide.elapsed();
    assert_eq!(snap_a.items_sent, 4);
    assert_eq!(snap_b.items_sent, 4);
    assert_eq!(snap_a.items_received, 4);
    assert_eq!(snap_b.items_received, 4);
    wide_pair.shutdown().await;

    // Control 2B: Same capacity = 1, one direction only (ActorA forwards 4 items while ActorB
    // stays free to drain its mailbox).
    let one_dir_pair = naive_bounded_send_cycle::spawn_pair(1, None);
    let start_one_dir = Instant::now();
    one_dir_pair
        .tx_a
        .send(ForwardMsg::ForwardBatch(4))
        .await
        .expect("send one-directional ForwardBatch(4) to ActorA");
    let (one_a, one_b) = tokio::time::timeout(Duration::from_millis(150), async {
        tokio::join!(
            one_dir_pair
                .stats_a
                .wait_until(|s| s.batches_completed >= 1 && s.items_sent >= 4),
            one_dir_pair.stats_b.wait_until(|s| s.items_received >= 4),
        )
    })
    .await
    .expect("one-directional capacity-1 control must complete promptly");
    let one_dir_elapsed = start_one_dir.elapsed();
    assert_eq!(one_a.items_sent, 4);
    assert_eq!(one_b.items_received, 4);
    one_dir_pair.shutdown().await;

    println!(
        "[supp_case2_control_without_cycle_completes_promptly] cap4_both_elapsed={:.3}ms | cap1_one_dir_elapsed={:.3}ms",
        wide_elapsed.as_secs_f64() * 1000.0,
        one_dir_elapsed.as_secs_f64() * 1000.0,
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_case2_timing_interleaving_sensitivity() {
    // Case 2 twin of `supp_case1_timing_interleaving_sensitivity`: empirical measurement over
    // 20 un-barriered concurrent dispatches of ForwardBatch(4) on capacity-1 channels, plus a
    // deterministic sequential schedule proving a non-deadlocking schedule exists.
    let seq_pair = naive_bounded_send_cycle::spawn_pair(1, None);
    let seq_start = Instant::now();
    seq_pair
        .tx_a
        .send(ForwardMsg::ForwardBatch(4))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_millis(100), async {
        tokio::join!(
            seq_pair
                .stats_a
                .wait_until(|s| s.batches_completed >= 1 && s.items_sent >= 4),
            seq_pair.stats_b.wait_until(|s| s.items_received >= 4),
        )
    })
    .await
    .expect("sequential A ForwardBatch(4) must complete");
    seq_pair
        .tx_b
        .send(ForwardMsg::ForwardBatch(4))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_millis(100), async {
        tokio::join!(
            seq_pair
                .stats_b
                .wait_until(|s| s.batches_completed >= 1 && s.items_sent >= 4),
            seq_pair.stats_a.wait_until(|s| s.items_received >= 4),
        )
    })
    .await
    .expect("sequential B ForwardBatch(4) must complete");
    let seq_elapsed = seq_start.elapsed();
    seq_pair.shutdown().await;

    let trials = 20usize;
    let mut deadlocked = 0usize;
    let mut succeeded = 0usize;
    let total_start = Instant::now();

    for _ in 0..trials {
        let pair = naive_bounded_send_cycle::spawn_pair(1, None);
        let dispatch_barrier = Arc::new(Barrier::new(2));

        let tx_a = pair.tx_a.clone();
        let tx_b = pair.tx_b.clone();
        let b1 = Arc::clone(&dispatch_barrier);
        let b2 = Arc::clone(&dispatch_barrier);

        let send_a = tokio::spawn(async move {
            b1.wait().await;
            let _ = tx_a.send(ForwardMsg::ForwardBatch(4)).await;
        });
        let send_b = tokio::spawn(async move {
            b2.wait().await;
            let _ = tx_b.send(ForwardMsg::ForwardBatch(4)).await;
        });

        match tokio::time::timeout(
            Duration::from_millis(30),
            await_forward_cycle_completion(&pair.stats_a, &pair.stats_b, 1, 4),
        )
        .await
        {
            Ok((sa, sb)) => {
                let _ = tokio::join!(send_a, send_b);
                assert_eq!(sa.items_received, 4);
                assert_eq!(sb.items_received, 4);
                succeeded += 1;
            }
            Err(_elapsed) => {
                send_a.abort();
                send_b.abort();
                let sa = pair.stats_a.snapshot();
                let sb = pair.stats_b.snapshot();
                assert_eq!(sa.batches_completed, 0);
                assert_eq!(sb.batches_completed, 0);
                deadlocked += 1;
            }
        }

        pair.shutdown().await;
    }

    println!(
        "[supp_case2_timing_interleaving_sensitivity] sequential_elapsed={:.3}ms | trials={trials} | deadlocked={deadlocked} | succeeded_without_deadlock={succeeded} | total_elapsed={:.2}ms",
        seq_elapsed.as_secs_f64() * 1000.0,
        total_start.elapsed().as_secs_f64() * 1000.0,
    );
    assert_eq!(deadlocked + succeeded, trials);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_case2_external_traffic_fills_mailboxes_deadlocks() {
    // Directly models Hypothesis 2's scenario: independent external traffic (`ExternalNoop`)
    // fills both capacity-2 mailboxes while each actor attempts to forward just 1 item
    // (`ForwardBatch(1)`), deadlocking both actors on their very first `peer_tx.send().await`.
    let barrier = Arc::new(Barrier::new(3));
    let pair = naive_bounded_send_cycle::spawn_pair(2, Some(Arc::clone(&barrier)));

    let (sa, sb) = tokio::join!(
        pair.tx_a.send(ForwardMsg::ForwardBatch(1)),
        pair.tx_b.send(ForwardMsg::ForwardBatch(1)),
    );
    sa.unwrap();
    sb.unwrap();

    // Wait until both actors have dequeued `ForwardBatch(1)` and parked at `barrier`.
    tokio::join!(
        pair.stats_a.wait_until(|s| s.batches_started >= 1),
        pair.stats_b.wait_until(|s| s.batches_started >= 1),
    );

    // Independent external traffic fills both capacity-2 mailboxes completely before forwarding.
    for _ in 0..2 {
        pair.tx_a.send(ForwardMsg::ExternalNoop).await.unwrap();
        pair.tx_b.send(ForwardMsg::ExternalNoop).await.unwrap();
    }
    assert_eq!(
        pair.tx_a.capacity(),
        0,
        "ActorA mailbox must be full of external traffic"
    );
    assert_eq!(
        pair.tx_b.capacity(),
        0,
        "ActorB mailbox must be full of external traffic"
    );

    // Release both actors into `peer_tx.send(ForwardedItem { seq: 0 }).await`.
    barrier.wait().await;

    let start = Instant::now();
    let outcome = tokio::time::timeout(
        Duration::from_millis(150),
        await_forward_cycle_completion(&pair.stats_a, &pair.stats_b, 1, 1),
    )
    .await;
    let deadlock_elapsed = start.elapsed();

    let snap_a = pair.stats_a.snapshot();
    let snap_b = pair.stats_b.snapshot();
    assert!(
        outcome.is_err(),
        "expected deadlock when external traffic fills both cap-2 mailboxes"
    );
    assert_eq!(snap_a.items_sent, 0);
    assert_eq!(snap_b.items_sent, 0);
    assert_eq!(snap_a.items_send_attempted, 1);
    assert_eq!(snap_b.items_send_attempted, 1);
    assert_eq!(snap_a.external_noops_received, 0);
    assert_eq!(snap_b.external_noops_received, 0);
    pair.shutdown().await;

    // Control: identical `ForwardBatch(1)` on capacity-2 mailboxes WITHOUT external traffic flood.
    let ctrl = naive_bounded_send_cycle::spawn_pair(2, Some(Arc::new(Barrier::new(2))));
    let ctrl_start = Instant::now();
    let (ca, cb) = tokio::join!(
        ctrl.tx_a.send(ForwardMsg::ForwardBatch(1)),
        ctrl.tx_b.send(ForwardMsg::ForwardBatch(1)),
    );
    ca.unwrap();
    cb.unwrap();
    let (ctrl_a, ctrl_b) = tokio::time::timeout(
        Duration::from_millis(150),
        await_forward_cycle_completion(&ctrl.stats_a, &ctrl.stats_b, 1, 1),
    )
    .await
    .expect("ForwardBatch(1) without external flood must complete promptly");
    let ctrl_elapsed = ctrl_start.elapsed();
    assert_eq!(ctrl_a.items_sent, 1);
    assert_eq!(ctrl_b.items_sent, 1);
    assert_eq!(ctrl_a.items_received, 1);
    assert_eq!(ctrl_b.items_received, 1);
    ctrl.shutdown().await;

    println!(
        "[supp_case2_external_traffic_fills_mailboxes_deadlocks] deadlock_elapsed={:.2}ms (cap=2, ForwardBatch(1) + 2 ExternalNoop each) | control_elapsed={:.3}ms | ActorA={snap_a:?} | ActorB={snap_b:?}",
        deadlock_elapsed.as_secs_f64() * 1000.0,
        ctrl_elapsed.as_secs_f64() * 1000.0,
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_capacity_2_matches_hypothesis() {
    // Hypothesis text cites capacity 2 while requirements specify 4 (Case 1) and 1 (Case 2).
    // Verify both deadlock cases also hold at capacity 2.
    let rpc_pair = naive_mutual_rpc::spawn_pair(2, Some(Arc::new(Barrier::new(2))));
    let (ra_tx, ra_rx) = oneshot::channel();
    let (rb_tx, rb_rx) = oneshot::channel();
    rpc_pair
        .tx_a
        .send(RpcMsg::external_trigger(ra_tx))
        .await
        .unwrap();
    rpc_pair
        .tx_b
        .send(RpcMsg::external_trigger(rb_tx))
        .await
        .unwrap();

    let fwd_pair = naive_bounded_send_cycle::spawn_pair(2, Some(Arc::new(Barrier::new(2))));
    let (fa, fb) = tokio::join!(
        fwd_pair.tx_a.send(ForwardMsg::ForwardBatch(4)),
        fwd_pair.tx_b.send(ForwardMsg::ForwardBatch(4)),
    );
    fa.unwrap();
    fb.unwrap();

    // Run both 150ms guards concurrently so this supplementary check adds only ~150ms.
    let start = Instant::now();
    let (rpc_timeout, fwd_timeout) = tokio::join!(
        tokio::time::timeout(
            Duration::from_millis(150),
            await_both_rpc_replies(ra_rx, rb_rx)
        ),
        tokio::time::timeout(
            Duration::from_millis(150),
            await_forward_cycle_completion(&fwd_pair.stats_a, &fwd_pair.stats_b, 1, 4)
        ),
    );
    let elapsed = start.elapsed();

    let rpc_a = rpc_pair.stats_a.snapshot();
    let rpc_b = rpc_pair.stats_b.snapshot();
    let fwd_a = fwd_pair.stats_a.snapshot();
    let fwd_b = fwd_pair.stats_b.snapshot();

    println!(
        "[supp_capacity_2_matches_hypothesis] elapsed={:.2}ms | cap2_case1=({rpc_a:?}, {rpc_b:?}) | cap2_case2=({fwd_a:?}, {fwd_b:?})",
        elapsed.as_secs_f64() * 1000.0,
    );

    assert!(rpc_timeout.is_err(), "Case 1 at capacity 2 must deadlock");
    assert_eq!(rpc_a.peer_queries_sent, 1);
    assert_eq!(rpc_b.peer_queries_sent, 1);
    assert_eq!(rpc_a.peer_queries_handled, 0);
    assert_eq!(rpc_b.peer_queries_handled, 0);

    assert!(fwd_timeout.is_err(), "Case 2 at capacity 2 must deadlock");
    assert_eq!(fwd_a.items_sent, 2, "ActorA fills peer's 2-slot mailbox");
    assert_eq!(fwd_b.items_sent, 2, "ActorB fills peer's 2-slot mailbox");
    assert_eq!(fwd_a.items_send_attempted, 3, "ActorA blocks on item #3");
    assert_eq!(fwd_b.items_send_attempted, 3, "ActorB blocks on item #3");
    assert_eq!(fwd_a.items_received, 0);
    assert_eq!(fwd_b.items_received, 0);

    rpc_pair.shutdown().await;
    fwd_pair.shutdown().await;
}

// ============================================================================
// Supplementary Tests: Fix 1 (Unequal Timeouts, Bounded Forward, Saturated RPC)
// ============================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_fix1_unequal_reply_timeouts_deterministic_winner() {
    // ActorA has a 40ms reply timeout while ActorB has an 80ms reply timeout.
    // Proves deterministically that whichever actor's timer fires first breaks the cycle
    // with `Err(RpcError::Timeout)` and immediately unblocks the peer (`Ok`).
    let budget_a = BudgetConfig {
        reserve: ReservePolicy::TimedReserve(Duration::from_millis(20)),
        reply_timeout: Duration::from_millis(40),
    };
    let budget_b = BudgetConfig {
        reserve: ReservePolicy::TimedReserve(Duration::from_millis(20)),
        reply_timeout: Duration::from_millis(80),
    };
    let pair = timeout_and_try_reserve_rpc::spawn_pair_asymmetric(
        4,
        budget_a,
        budget_b,
        Some(Arc::new(Barrier::new(2))),
    );

    let (a_tx, a_rx) = oneshot::channel();
    let (b_tx, b_rx) = oneshot::channel();

    let start = Instant::now();
    pair.tx_a
        .send(RpcMsg::external_trigger_with_id(1, a_tx))
        .await
        .unwrap();
    pair.tx_b
        .send(RpcMsg::external_trigger_with_id(2, b_tx))
        .await
        .unwrap();

    let (res_a, res_b) = tokio::time::timeout(
        Duration::from_millis(120),
        await_both_rpc_replies(a_rx, b_rx),
    )
    .await
    .expect("asymmetric timeout cycle must resolve promptly");
    let elapsed = start.elapsed();

    let res_a = res_a.unwrap();
    let res_b = res_b.unwrap();

    println!(
        "[supp_fix1_unequal_reply_timeouts_deterministic_winner] elapsed={:.2}ms (A=40ms, B=80ms) | caller_a={} | caller_b={}",
        elapsed.as_secs_f64() * 1000.0,
        format_rpc_result(&res_a),
        format_rpc_result(&res_b),
    );

    assert_eq!(
        res_a,
        Err(RpcError::Timeout),
        "shorter timer (ActorA 40ms) must time out first"
    );
    assert_eq!(
        res_b,
        Ok("ActorB<-pong-from-ActorA#2".to_string()),
        "ActorA returning to recv() must answer ActorB before B's 80ms timer fires"
    );
    assert!(elapsed >= Duration::from_millis(40));
    assert!(elapsed < Duration::from_millis(75));

    pair.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers() {
    for (label, policy, bound_ms) in [
        ("try_reserve", ReservePolicy::TryReserve, 120u64),
        (
            "timed_reserve_20ms",
            ReservePolicy::TimedReserve(Duration::from_millis(20)),
            200u64,
        ),
    ] {
        let pair = bounded_forward::spawn_pair(1, policy, Some(Arc::new(Barrier::new(2))));

        let (rep_a_tx, rep_a_rx) = oneshot::channel();
        let (rep_b_tx, rep_b_rx) = oneshot::channel();

        let cycle_start = Instant::now();
        let (sa, sb) = tokio::join!(
            pair.tx_a.send(BoundedForwardMsg::ForwardBatch {
                count: 4,
                report: rep_a_tx,
            }),
            pair.tx_b.send(BoundedForwardMsg::ForwardBatch {
                count: 4,
                report: rep_b_tx,
            }),
        );
        sa.unwrap();
        sb.unwrap();

        let (out_a, out_b) = tokio::time::timeout(Duration::from_millis(bound_ms), async {
            tokio::join!(rep_a_rx, rep_b_rx)
        })
        .await
        .unwrap_or_else(|_| panic!("{label}: ForwardBatch cycle must resolve within {bound_ms}ms"));
        let out_a = out_a.unwrap();
        let out_b = out_b.unwrap();
        let cycle_elapsed = cycle_start.elapsed();

        // Wait for both actors to drain every item that was accepted into their mailboxes.
        let (drain_a, drain_b) = tokio::time::timeout(Duration::from_millis(50), async {
            tokio::join!(
                pair.stats_a
                    .wait_until(|s| s.items_received >= out_b.forwarded() as u64),
                pair.stats_b
                    .wait_until(|s| s.items_received >= out_a.forwarded() as u64),
            )
        })
        .await
        .expect("accepted items must drain promptly after shedding breaks the cycle");

        // Assert exact partitioning of 0..4 into forwarded_seqs and shed seqs, and exact delivery.
        let mut part_a: Vec<usize> = out_a
            .forwarded_seqs
            .iter()
            .copied()
            .chain(out_a.shed.iter().map(|(seq, _)| *seq))
            .collect();
        part_a.sort_unstable();
        assert_eq!(
            part_a,
            vec![0, 1, 2, 3],
            "{label}: ActorA forwarded+shed must partition 0..4"
        );

        let mut part_b: Vec<usize> = out_b
            .forwarded_seqs
            .iter()
            .copied()
            .chain(out_b.shed.iter().map(|(seq, _)| *seq))
            .collect();
        part_b.sort_unstable();
        assert_eq!(
            part_b,
            vec![0, 1, 2, 3],
            "{label}: ActorB forwarded+shed must partition 0..4"
        );

        let recv_by_a = pair.stats_a.received_seqs();
        let recv_by_b = pair.stats_b.received_seqs();
        assert_eq!(
            recv_by_a, out_b.forwarded_seqs,
            "{label}: ActorA must receive the exact sequence numbers ActorB forwarded"
        );
        assert_eq!(
            recv_by_b, out_a.forwarded_seqs,
            "{label}: ActorB must receive the exact sequence numbers ActorA forwarded"
        );

        let total_shed = out_a.shed.len() + out_b.shed.len();
        assert!(
            total_shed >= 3,
            "{label}: expected >= 3 shed items, got A={out_a:?}, B={out_b:?}"
        );
        assert!(
            out_a
                .shed
                .iter()
                .chain(out_b.shed.iter())
                .all(|(_, err)| *err == RpcError::PeerOverloaded),
            "{label}: every shed item must surface RpcError::PeerOverloaded"
        );
        assert_eq!(drain_a.items_received, out_b.forwarded() as u64);
        assert_eq!(drain_b.items_received, out_a.forwarded() as u64);

        // Recovery check: send a unidirectional ForwardBatch(4) to ActorA on the same cap-1 channels.
        let (rec_tx, rec_rx) = oneshot::channel();
        let rec_start = Instant::now();
        pair.tx_a
            .send(BoundedForwardMsg::ForwardBatch {
                count: 4,
                report: rec_tx,
            })
            .await
            .unwrap();
        let rec_out = tokio::time::timeout(Duration::from_millis(100), rec_rx)
            .await
            .expect("recovery ForwardBatch(4) must resolve promptly")
            .unwrap();
        let expected_b_received = (out_a.forwarded() + rec_out.forwarded()) as u64;
        let rec_drain_b = tokio::time::timeout(
            Duration::from_millis(50),
            pair.stats_b
                .wait_until(|s| s.items_received >= expected_b_received),
        )
        .await
        .expect("ActorB must receive all recovered items");
        let rec_elapsed = rec_start.elapsed();

        let all_recv_by_b = pair.stats_b.received_seqs();
        let mut expected_b_seqs = out_a.forwarded_seqs.clone();
        expected_b_seqs.extend_from_slice(&rec_out.forwarded_seqs);
        assert_eq!(
            all_recv_by_b, expected_b_seqs,
            "{label}: ActorB total received sequence log must match cycle + recovery forwarded seqs"
        );

        println!(
            "[supp_fix1_bounded_forward_cycle:{label}] cycle_elapsed={:.2}ms | A(forwarded={:?}, shed={:?}) | B(forwarded={:?}, shed={:?}) | delivered=(A:{:?}, B:{:?}) | recovery_elapsed={:.2}ms | recovery(forwarded={:?}, shed={:?}, B_total_received={})",
            cycle_elapsed.as_secs_f64() * 1000.0,
            out_a.forwarded_seqs,
            out_a.shed,
            out_b.forwarded_seqs,
            out_b.shed,
            recv_by_a,
            recv_by_b,
            rec_elapsed.as_secs_f64() * 1000.0,
            rec_out.forwarded_seqs,
            rec_out.shed,
            rec_drain_b.items_received,
        );

        assert!(
            rec_out.forwarded() >= 1,
            "{label}: recovery batch must make forward progress"
        );
        if matches!(policy, ReservePolicy::TimedReserve(_)) {
            assert_eq!(
                rec_out.forwarded_seqs,
                vec![0, 1, 2, 3],
                "timed_reserve_20ms unidirectional recovery should forward all 4 items"
            );
            assert!(rec_out.shed.is_empty());
        }

        pair.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated() {
    // Proves `RpcError::PeerOverloaded` is reachable (not dead code) in `call_peer_with_budget`
    // for both `TryReserve` and `TimedReserve(20ms)` without a 20ms-vs-40ms scheduling race:
    // ActorB uses a 1000ms reply timeout so ActorB stays blocked waiting on ActorA well past
    // ActorA's 20ms reserve budget, keeping ActorB's 1-slot mailbox deterministically full
    // until ActorA sheds with `PeerOverloaded` and immediately unblocks ActorB.
    for (label, policy) in [
        ("try_reserve", ReservePolicy::TryReserve),
        (
            "timed_reserve_20ms",
            ReservePolicy::TimedReserve(Duration::from_millis(20)),
        ),
    ] {
        let budget_a = BudgetConfig {
            reserve: policy,
            reply_timeout: Duration::from_millis(40),
        };
        let budget_b = BudgetConfig {
            reserve: policy,
            reply_timeout: Duration::from_millis(1000),
        };
        let barrier = Arc::new(Barrier::new(3));
        let pair = timeout_and_try_reserve_rpc::spawn_pair_asymmetric(
            1,
            budget_a,
            budget_b,
            Some(Arc::clone(&barrier)),
        );

        let (reply_a_tx, reply_a_rx) = oneshot::channel();
        let (reply_b_tx, reply_b_rx) = oneshot::channel();
        let (filler_tx, filler_rx) = oneshot::channel();

        pair.tx_a
            .send(RpcMsg::external_trigger(reply_a_tx))
            .await
            .unwrap();
        pair.tx_b
            .send(RpcMsg::external_trigger(reply_b_tx))
            .await
            .unwrap();
        // Completes only after ActorB has dequeued its ExternalTrigger and parked at `barrier`,
        // deterministically filling ActorB's 1-slot mailbox before `barrier` releases.
        pair.tx_b.send(RpcMsg::peer_query(filler_tx)).await.unwrap();

        let start = Instant::now();
        barrier.wait().await;

        let (res_a, res_b) = tokio::time::timeout(
            Duration::from_millis(120),
            await_both_rpc_replies(reply_a_rx, reply_b_rx),
        )
        .await
        .expect("saturated RPC burst must resolve within 120ms");
        let elapsed = start.elapsed();

        let res_a = res_a.unwrap();
        let res_b = res_b.unwrap();
        let filler_answer = tokio::time::timeout(Duration::from_millis(50), filler_rx)
            .await
            .expect("pre-filled PeerQuery must be drained once ActorB recovers")
            .unwrap();

        // Subsequent unidirectional recovery request.
        let (rec_tx, rec_rx) = oneshot::channel();
        let rec_start = Instant::now();
        pair.tx_a
            .send(RpcMsg::external_trigger(rec_tx))
            .await
            .unwrap();
        let rec_res = tokio::time::timeout(Duration::from_millis(30), rec_rx)
            .await
            .expect("recovery must succeed within 30ms")
            .unwrap();
        let rec_elapsed = rec_start.elapsed();

        println!(
            "[supp_fix1_rpc_saturated:{label}] elapsed={:.2}ms | caller_a={} | caller_b={} | filler={filler_answer} | recovery_elapsed={:.2}ms | recovery={}",
            elapsed.as_secs_f64() * 1000.0,
            format_rpc_result(&res_a),
            format_rpc_result(&res_b),
            rec_elapsed.as_secs_f64() * 1000.0,
            format_rpc_result(&rec_res),
        );

        assert_eq!(
            res_a,
            Err(RpcError::PeerOverloaded),
            "{label}: ActorA must observe PeerOverloaded on ActorB's full capacity-1 mailbox"
        );
        assert_eq!(
            res_b,
            Ok("ActorB<-pong-from-ActorA".to_string()),
            "{label}: once ActorA sheds with PeerOverloaded, ActorA drains and answers ActorB"
        );
        assert_eq!(filler_answer, "pong-from-ActorB");
        assert_eq!(rec_res, Ok("ActorA<-pong-from-ActorB".to_string()));

        pair.shutdown().await;
    }
}

// ============================================================================
// Supplementary Tests: Fix 2 (Capacity-1 Burst Correlation + Backpressure Cost)
// ============================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_fix2_select_under_capacity_1_and_burst() {
    // Verifies Fix 2 (select! + JoinSet) resolves a simultaneous burst of 4 uniquely-identified
    // triggers per actor even on capacity-1 mailboxes, proving per-caller correlation & counters.
    let pair = non_blocking_select_rpc::spawn_pair(1, Some(Arc::new(Barrier::new(2))));

    let ids_a = [101u64, 102, 103, 104];
    let ids_b = [201u64, 202, 203, 204];

    let mut rxs_a = Vec::with_capacity(ids_a.len());
    let mut rxs_b = Vec::with_capacity(ids_b.len());
    let mut txs_a = Vec::with_capacity(ids_a.len());
    let mut txs_b = Vec::with_capacity(ids_b.len());
    for id in ids_a {
        let (tx, rx) = oneshot::channel();
        txs_a.push((id, tx));
        rxs_a.push((id, rx));
    }
    for id in ids_b {
        let (tx, rx) = oneshot::channel();
        txs_b.push((id, tx));
        rxs_b.push((id, rx));
    }

    let sender_a_tx = pair.tx_a.clone();
    let sender_b_tx = pair.tx_b.clone();

    let start = Instant::now();
    let (results_a, results_b) = tokio::time::timeout(Duration::from_millis(100), async move {
        let send_a = tokio::spawn(async move {
            for (req_id, reply) in txs_a {
                sender_a_tx
                    .send(RpcMsg::external_trigger_with_id(req_id, reply))
                    .await
                    .unwrap();
            }
        });
        let send_b = tokio::spawn(async move {
            for (req_id, reply) in txs_b {
                sender_b_tx
                    .send(RpcMsg::external_trigger_with_id(req_id, reply))
                    .await
                    .unwrap();
            }
        });
        let _ = tokio::join!(send_a, send_b);

        let mut out_a = Vec::with_capacity(rxs_a.len());
        for (req_id, rx) in rxs_a {
            out_a.push((req_id, rx.await.unwrap()));
        }
        let mut out_b = Vec::with_capacity(rxs_b.len());
        for (req_id, rx) in rxs_b {
            out_b.push((req_id, rx.await.unwrap()));
        }
        (out_a, out_b)
    })
    .await
    .expect("select! + JoinSet must resolve capacity-1 burst within 100ms");
    let elapsed = start.elapsed();

    let snap_a = pair.stats_a.snapshot();
    let snap_b = pair.stats_b.snapshot();

    println!(
        "[supp_fix2_select_under_capacity_1_and_burst] elapsed={:.2}ms (bound=100ms, cap=1, burst=4x2, correlated) | ActorA={snap_a:?} | ActorB={snap_b:?}",
        elapsed.as_secs_f64() * 1000.0,
    );

    for (req_id, res) in results_a {
        assert_eq!(res, Ok(format!("ActorA<-pong-from-ActorB#{req_id}")));
    }
    for (req_id, res) in results_b {
        assert_eq!(res, Ok(format!("ActorB<-pong-from-ActorA#{req_id}")));
    }
    assert_eq!(snap_a.external_triggers_received, 4);
    assert_eq!(snap_b.external_triggers_received, 4);
    assert_eq!(snap_a.peer_queries_sent, 4);
    assert_eq!(snap_b.peer_queries_sent, 4);
    assert_eq!(snap_a.peer_queries_handled, 4);
    assert_eq!(snap_b.peer_queries_handled, 4);
    assert_eq!(snap_a.external_triggers_completed, 4);
    assert_eq!(snap_b.external_triggers_completed, 4);
    assert_eq!(snap_a.in_flight_current, 0);
    assert_eq!(snap_b.in_flight_current, 0);

    pair.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_fix2_unbounded_vs_bounded_backpressure() {
    const N: usize = 1_000;
    const CAP: usize = 4;

    // --- Part A: Unbounded Fix 2 at mailbox capacity 1 with ActorB stalled ---
    // Proves unbounded JoinSet defeats bounded-mailbox backpressure completely:
    // ActorA accepts all 1,000 triggers into heap-allocated tasks while ActorB is stalled.
    let (stall_ctrl, stall_gate) = ReleaseGate::new();
    let unb = non_blocking_select_rpc::spawn_pair_with_options(
        1,
        SelectOptions {
            stall_actor_b_start: Some(stall_gate),
            in_flight_limit: InFlightLimit::Unbounded,
            ..SelectOptions::default()
        },
    );
    let unb_start = Instant::now();
    let mut unb_rxs = Vec::with_capacity(N);
    for id in 1..=(N as u64) {
        let (tx, rx) = oneshot::channel();
        unb.tx_a
            .send(RpcMsg::external_trigger_with_id(id, tx))
            .await
            .unwrap();
        unb_rxs.push((id, rx));
    }
    // Wait until ActorA has spawned all N tasks into `pending_rpcs` while ActorB is STILL stalled.
    let stalled_snap = tokio::time::timeout(
        Duration::from_millis(500),
        unb.stats_a
            .wait_until(|s| s.in_flight_high_water >= N as u64),
    )
    .await
    .expect("unbounded ActorA must accept all 1000 triggers despite stalled cap-1 peer");
    assert_eq!(stalled_snap.external_triggers_received, N as u64);
    assert_eq!(stalled_snap.in_flight_high_water, N as u64);
    assert_eq!(stalled_snap.external_triggers_completed, 0);

    stall_ctrl.release();
    for (id, rx) in unb_rxs {
        let res = tokio::time::timeout(Duration::from_secs(2), rx)
            .await
            .expect("unstalled unbounded replies must drain")
            .unwrap();
        assert_eq!(res, Ok(format!("ActorA<-pong-from-ActorB#{id}")));
    }
    let unb_elapsed = unb_start.elapsed();
    unb.shutdown().await;

    // --- Part B: Bounded RejectAtCap(4) at mailbox capacity 1 with ActorB stalled ---
    // Caps in-flight tasks at 4 (rejecting 996 with PeerOverloaded) AND keeps rx.recv() live.
    let (stall_ctrl_b, stall_gate_b) = ReleaseGate::new();
    let bnd = non_blocking_select_rpc::spawn_pair_with_options(
        1,
        SelectOptions {
            stall_actor_b_start: Some(stall_gate_b),
            in_flight_limit: InFlightLimit::RejectAtCap(CAP),
            ..SelectOptions::default()
        },
    );
    let bnd_start = Instant::now();
    let mut bnd_rxs = Vec::with_capacity(N);
    for id in 1..=(N as u64) {
        let (tx, rx) = oneshot::channel();
        bnd.tx_a
            .send(RpcMsg::external_trigger_with_id(id, tx))
            .await
            .unwrap();
        bnd_rxs.push((id, rx));
    }
    let bnd_stalled = tokio::time::timeout(
        Duration::from_millis(500),
        bnd.stats_a.wait_until(|s| {
            s.external_triggers_received >= N as u64
                && s.external_triggers_completed >= (N - CAP) as u64
        }),
    )
    .await
    .expect("RejectAtCap ActorA must drain external triggers promptly");
    assert_eq!(bnd_stalled.in_flight_high_water, CAP as u64);
    assert_eq!(bnd_stalled.in_flight_current, CAP as u64);

    stall_ctrl_b.release();
    let mut bnd_ok = 0usize;
    let mut bnd_overloaded = 0usize;
    for (id, rx) in bnd_rxs {
        match tokio::time::timeout(Duration::from_millis(500), rx)
            .await
            .expect("bounded reply must arrive")
            .unwrap()
        {
            Ok(val) => {
                assert_eq!(val, format!("ActorA<-pong-from-ActorB#{id}"));
                bnd_ok += 1;
            }
            Err(RpcError::PeerOverloaded) => bnd_overloaded += 1,
            other => panic!("unexpected RejectAtCap outcome: {other:?}"),
        }
    }
    let bnd_elapsed = bnd_start.elapsed();
    assert_eq!(bnd_ok, CAP);
    assert_eq!(bnd_overloaded, N - CAP);
    bnd.shutdown().await;

    // Verify RejectAtCap(1) does NOT reintroduce deadlock under simultaneous mutual RPCs.
    let reject_mutual = non_blocking_select_rpc::spawn_pair_with_options(
        1,
        SelectOptions {
            sync_barrier: Some(Arc::new(Barrier::new(2))),
            in_flight_limit: InFlightLimit::RejectAtCap(1),
            ..SelectOptions::default()
        },
    );
    let (rm_a_tx, rm_a_rx) = oneshot::channel();
    let (rm_b_tx, rm_b_rx) = oneshot::channel();
    let rm_start = Instant::now();
    reject_mutual
        .tx_a
        .send(RpcMsg::external_trigger_with_id(1, rm_a_tx))
        .await
        .unwrap();
    reject_mutual
        .tx_b
        .send(RpcMsg::external_trigger_with_id(2, rm_b_tx))
        .await
        .unwrap();
    let (rm_a, rm_b) = tokio::time::timeout(
        Duration::from_millis(100),
        await_both_rpc_replies(rm_a_rx, rm_b_rx),
    )
    .await
    .expect("RejectAtCap(1) must remain deadlock-free on mutual RPCs");
    let rm_elapsed = rm_start.elapsed();
    assert_eq!(rm_a.unwrap(), Ok("ActorA<-pong-from-ActorB#1".to_string()));
    assert_eq!(rm_b.unwrap(), Ok("ActorB<-pong-from-ActorA#2".to_string()));
    reject_mutual.shutdown().await;

    // --- Part C: PauseRecvAtCap(1) brings Case 1 deadlock RIGHT BACK ---
    let pause_pair = non_blocking_select_rpc::spawn_pair_with_options(
        4,
        SelectOptions {
            sync_barrier: Some(Arc::new(Barrier::new(2))),
            in_flight_limit: InFlightLimit::PauseRecvAtCap(1),
            ..SelectOptions::default()
        },
    );
    let (p_a_tx, p_a_rx) = oneshot::channel();
    let (p_b_tx, p_b_rx) = oneshot::channel();
    pause_pair
        .tx_a
        .send(RpcMsg::external_trigger(p_a_tx))
        .await
        .unwrap();
    pause_pair
        .tx_b
        .send(RpcMsg::external_trigger(p_b_tx))
        .await
        .unwrap();
    let pause_start = Instant::now();
    let pause_outcome = tokio::time::timeout(
        Duration::from_millis(150),
        await_both_rpc_replies(p_a_rx, p_b_rx),
    )
    .await;
    let pause_elapsed = pause_start.elapsed();
    let pa = pause_pair.stats_a.snapshot();
    let pb = pause_pair.stats_b.snapshot();
    assert!(
        pause_outcome.is_err(),
        "PauseRecvAtCap(1) must deadlock when both peers pause rx.recv() at cap"
    );
    assert_eq!(pa.peer_queries_sent, 1);
    assert_eq!(pb.peer_queries_sent, 1);
    assert_eq!(pa.peer_queries_handled, 0);
    assert_eq!(pb.peer_queries_handled, 0);
    pause_pair.shutdown().await;

    println!(
        "[supp_fix2_unbounded_vs_bounded_backpressure] N={N} cap=1 | unbounded(accepted={}, high_water={}, drain_elapsed={:.2}ms) | RejectAtCap({CAP})(high_water={}, ok={bnd_ok}, overloaded={bnd_overloaded}, elapsed={:.2}ms; mutual_cap1_ok={:.2}ms) | PauseRecvAtCap(1)(deadlocked_elapsed={:.2}ms, sent=({},{}), handled=({},{}))",
        stalled_snap.external_triggers_received,
        stalled_snap.in_flight_high_water,
        unb_elapsed.as_secs_f64() * 1000.0,
        bnd_stalled.in_flight_high_water,
        bnd_elapsed.as_secs_f64() * 1000.0,
        rm_elapsed.as_secs_f64() * 1000.0,
        pause_elapsed.as_secs_f64() * 1000.0,
        pa.peer_queries_sent,
        pb.peer_queries_sent,
        pa.peer_queries_handled,
        pb.peer_queries_handled,
    );
}

// ============================================================================
// Supplementary Tests: Fix 3 (Split Async Request/Response + Correlation Map)
// ============================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4() {
    // 3-party post-send barrier: ActorA, ActorB, and this test task.
    // Neither actor touches the barrier on its PeerQuery path; instead both send their
    // PeerQuery into the peer's mailbox first and pause right after sending so the test
    // observes `peer_queries_sent == 1 && external_triggers_completed == 0` simultaneously.
    let post_send = Arc::new(Barrier::new(3));
    let pair = split_async_rpc::spawn_pair(
        4,
        SplitOptions {
            send_policy: SendPolicy::InlineSend,
            post_query_send_barrier: Some(Arc::clone(&post_send)),
            entry_barrier: Some(Arc::new(Barrier::new(2))),
        },
    );

    let (a_tx, a_rx) = oneshot::channel();
    let (b_tx, b_rx) = oneshot::channel();

    let start = Instant::now();
    let (held_a, held_b, res_a, res_b) = tokio::time::timeout(Duration::from_millis(100), async {
        pair.tx_a
            .send(SplitMsg::ExternalTrigger {
                req_id: 11,
                reply: a_tx,
            })
            .await
            .unwrap();
        pair.tx_b
            .send(SplitMsg::ExternalTrigger {
                req_id: 22,
                reply: b_tx,
            })
            .await
            .unwrap();

        tokio::join!(
            pair.stats_a.wait_until(|s| s.peer_queries_sent >= 1),
            pair.stats_b.wait_until(|s| s.peer_queries_sent >= 1),
        );
        let held_a = pair.stats_a.snapshot();
        let held_b = pair.stats_b.snapshot();
        assert_eq!(held_a.peer_queries_sent, 1);
        assert_eq!(held_b.peer_queries_sent, 1);
        assert_eq!(held_a.peer_queries_handled, 0);
        assert_eq!(held_b.peer_queries_handled, 0);
        assert_eq!(held_a.external_triggers_completed, 0);
        assert_eq!(held_b.external_triggers_completed, 0);
        assert_eq!(held_a.in_flight_current, 1);
        assert_eq!(held_b.in_flight_current, 1);

        // Release both actors back to `rx.recv().await` (no further gates).
        post_send.wait().await;

        let (res_a, res_b) = await_both_rpc_replies(a_rx, b_rx).await;
        (held_a, held_b, res_a, res_b)
    })
    .await
    .expect("split async request/response at capacity 4 must resolve within 100ms");
    let elapsed = start.elapsed();

    let res_a = res_a.unwrap();
    let res_b = res_b.unwrap();
    let snap_a = pair.stats_a.snapshot();
    let snap_b = pair.stats_b.snapshot();

    println!(
        "[supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4] elapsed={:.2}ms (bound=100ms, InlineSend, zero JoinSet) | while_gated=(A:sent={},done={}; B:sent={},done={}) | caller_a={} | caller_b={} | ActorA={snap_a:?} | ActorB={snap_b:?}",
        elapsed.as_secs_f64() * 1000.0,
        held_a.peer_queries_sent,
        held_a.external_triggers_completed,
        held_b.peer_queries_sent,
        held_b.external_triggers_completed,
        format_rpc_result(&res_a),
        format_rpc_result(&res_b),
    );

    assert_eq!(res_a, Ok("ActorA<-pong-from-ActorB#11".to_string()));
    assert_eq!(res_b, Ok("ActorB<-pong-from-ActorA#22".to_string()));
    assert_eq!(snap_a.in_flight_current, 0);
    assert_eq!(snap_b.in_flight_current, 0);
    assert_eq!(snap_a.peer_queries_handled, 1);
    assert_eq!(snap_b.peer_queries_handled, 1);

    pair.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations() {
    // --- Part 1: Naive InlineSend at capacity 1 under simultaneous burst DEADLOCKS ---
    // Both actors dequeue trigger #1 and park at `entry_barrier(3)`; trigger #2 fills both
    // 1-slot mailboxes; releasing the barrier causes both actors to block forever in
    // `peer_tx.send(SplitMsg::PeerQuery).await` (Case 2 backpressure deadlock returns!).
    let entry_dead = Arc::new(Barrier::new(3));
    let dead_pair = split_async_rpc::spawn_pair(
        1,
        SplitOptions {
            send_policy: SendPolicy::InlineSend,
            entry_barrier: Some(Arc::clone(&entry_dead)),
            post_query_send_barrier: None,
        },
    );
    let (da1_tx, da1_rx) = oneshot::channel();
    let (da2_tx, _da2_rx) = oneshot::channel();
    let (db1_tx, db1_rx) = oneshot::channel();
    let (db2_tx, _db2_rx) = oneshot::channel();

    dead_pair
        .tx_a
        .send(SplitMsg::ExternalTrigger {
            req_id: 1,
            reply: da1_tx,
        })
        .await
        .unwrap();
    dead_pair
        .tx_b
        .send(SplitMsg::ExternalTrigger {
            req_id: 2,
            reply: db1_tx,
        })
        .await
        .unwrap();
    // Second send completes only once each actor dequeued trigger #1 and parked at `entry_dead`.
    let (fill_a, fill_b) = tokio::join!(
        dead_pair.tx_a.send(SplitMsg::ExternalTrigger {
            req_id: 3,
            reply: da2_tx,
        }),
        dead_pair.tx_b.send(SplitMsg::ExternalTrigger {
            req_id: 4,
            reply: db2_tx,
        }),
    );
    fill_a.unwrap();
    fill_b.unwrap();
    assert_eq!(dead_pair.tx_a.capacity(), 0);
    assert_eq!(dead_pair.tx_b.capacity(), 0);

    entry_dead.wait().await;
    let dead_start = Instant::now();
    let dead_res = tokio::time::timeout(
        Duration::from_millis(150),
        await_both_rpc_replies(da1_rx, db1_rx),
    )
    .await;
    let dead_elapsed = dead_start.elapsed();
    let dead_a = dead_pair.stats_a.snapshot();
    let dead_b = dead_pair.stats_b.snapshot();
    assert!(
        dead_res.is_err(),
        "split_async_rpc InlineSend at capacity 1 under burst must deadlock on Case 2 backpressure"
    );
    assert_eq!(dead_a.peer_queries_sent, 0);
    assert_eq!(dead_b.peer_queries_sent, 0);
    dead_pair.shutdown().await;

    // --- Part 2: TrySend mitigation breaks the deadlock, but exposes two costs ---
    // (2a) PeerQuery TrySend: sheds trigger #1 immediately with PeerOverloaded, then drains #2.
    let entry_try = Arc::new(Barrier::new(3));
    let try_pair = split_async_rpc::spawn_pair(
        1,
        SplitOptions {
            send_policy: SendPolicy::TrySend,
            entry_barrier: Some(Arc::clone(&entry_try)),
            post_query_send_barrier: None,
        },
    );
    let (ta1_tx, ta1_rx) = oneshot::channel();
    let (ta2_tx, ta2_rx) = oneshot::channel();
    let (tb1_tx, tb1_rx) = oneshot::channel();
    let (tb2_tx, tb2_rx) = oneshot::channel();

    try_pair
        .tx_a
        .send(SplitMsg::ExternalTrigger {
            req_id: 1,
            reply: ta1_tx,
        })
        .await
        .unwrap();
    try_pair
        .tx_b
        .send(SplitMsg::ExternalTrigger {
            req_id: 2,
            reply: tb1_tx,
        })
        .await
        .unwrap();
    let (fa, fb) = tokio::join!(
        try_pair.tx_a.send(SplitMsg::ExternalTrigger {
            req_id: 3,
            reply: ta2_tx,
        }),
        try_pair.tx_b.send(SplitMsg::ExternalTrigger {
            req_id: 4,
            reply: tb2_tx,
        }),
    );
    fa.unwrap();
    fb.unwrap();

    let try_start = Instant::now();
    entry_try.wait().await;
    // Both actors MUST remain live and dequeue trigger #2 (unlike InlineSend, which deadlocked).
    tokio::time::timeout(Duration::from_millis(100), async {
        tokio::join!(
            try_pair
                .stats_a
                .wait_until(|s| s.external_triggers_received >= 2),
            try_pair
                .stats_b
                .wait_until(|s| s.external_triggers_received >= 2),
        )
    })
    .await
    .expect("TrySend must keep both actors live so both dequeue trigger #2");
    let try_elapsed = try_start.elapsed();

    // Check trigger #1 caller outcomes: the first actor to run `try_send(PeerQuery)` MUST
    // hit the peer's full 1-slot mailbox (`PeerOverloaded`). Once it loops back and dequeues
    // trigger #2, the second actor's `try_send(PeerQuery)` may either also fail
    // (`PeerOverloaded`), succeed and receive `Ok`, or succeed and then have its `PeerReply`
    // shed (`replies_shed >= 1`, leaving an orphaned pending entry!).
    let try_ta1 = tokio::time::timeout(Duration::from_millis(30), ta1_rx).await;
    let try_tb1 = tokio::time::timeout(Duration::from_millis(30), tb1_rx).await;
    let try_snap_a = try_pair.stats_a.snapshot();
    let try_snap_b = try_pair.stats_b.snapshot();

    let is_overloaded = |r: &Result<Result<Result<String, RpcError>, _>, _>| {
        matches!(r, Ok(Ok(Err(RpcError::PeerOverloaded))))
    };
    let is_ok = |r: &Result<Result<Result<String, RpcError>, _>, _>| matches!(r, Ok(Ok(Ok(_))));
    assert!(
        is_overloaded(&try_ta1) || is_overloaded(&try_tb1),
        "at least one actor must hit PeerOverloaded on the full cap-1 mailbox: A={try_ta1:?}, B={try_tb1:?}"
    );
    assert!(
        !(is_ok(&try_ta1) && is_ok(&try_tb1)),
        "both trigger #1 callers cannot succeed when both 1-slot mailboxes started full"
    );
    // If either trigger #1 caller timed out (orphaned), it MUST be explained by a shed PeerReply.
    if try_ta1.is_err() || try_tb1.is_err() {
        assert!(
            try_snap_a.replies_shed + try_snap_b.replies_shed >= 1,
            "an unresolved trigger #1 under TrySend must correspond to a shed PeerReply: A={try_snap_a:?}, B={try_snap_b:?}"
        );
    }
    let _ = (ta2_rx, tb2_rx);
    try_pair.shutdown().await;

    // (2b) PeerReply TrySend cost: if ActorA's mailbox is full when ActorB sends PeerReply,
    // ActorB sheds the reply (`replies_shed == 1`), which leaves any pending map entry on
    // ActorA orphaned unless paired with a reaper/timeout.
    let a_park = Arc::new(Barrier::new(2));
    let shed_reply_pair = split_async_rpc::spawn_pair(
        1,
        SplitOptions {
            send_policy: SendPolicy::TrySend,
            entry_barrier: Some(Arc::clone(&a_park)),
            post_query_send_barrier: None,
        },
    );
    let (sr_tx, _sr_rx) = oneshot::channel();
    let (sr2_tx, _sr2_rx) = oneshot::channel();
    shed_reply_pair
        .tx_a
        .send(SplitMsg::ExternalTrigger {
            req_id: 1,
            reply: sr_tx,
        })
        .await
        .unwrap();
    // Completes only once ActorA dequeues trigger #1 and parks at `a_park`, filling `tx_a` to 1/1.
    shed_reply_pair
        .tx_a
        .send(SplitMsg::ExternalTrigger {
            req_id: 2,
            reply: sr2_tx,
        })
        .await
        .unwrap();
    assert_eq!(shed_reply_pair.tx_a.capacity(), 0);
    // Now send PeerQuery directly to ActorB; ActorB is idle, handles it immediately, and
    // `try_send(PeerReply)` to ActorA's full 1-slot mailbox fails -> `replies_shed == 1`.
    shed_reply_pair
        .tx_b
        .send(SplitMsg::PeerQuery {
            corr_id: 777,
            req_id: 777,
        })
        .await
        .unwrap();
    let shed_b = tokio::time::timeout(
        Duration::from_millis(100),
        shed_reply_pair.stats_b.wait_until(|s| s.replies_shed >= 1),
    )
    .await
    .expect("ActorB must shed PeerReply into ActorA's full capacity-1 mailbox");
    assert_eq!(shed_b.replies_shed, 1);
    a_park.wait().await;
    shed_reply_pair.shutdown().await;

    // --- Part 3: OffloadSend mitigation at capacity 1 under simultaneous 4x2 burst ---
    // Offloading outbound `peer_tx.send(...).await` to tasks resolves all 8/8 callers `Ok`
    // with exact correlation in < 100ms!
    let offload_pair = split_async_rpc::spawn_pair(
        1,
        SplitOptions {
            send_policy: SendPolicy::OffloadSend,
            entry_barrier: Some(Arc::new(Barrier::new(2))),
            post_query_send_barrier: None,
        },
    );
    let ids_a = [301u64, 302, 303, 304];
    let ids_b = [401u64, 402, 403, 404];
    let mut txs_a = Vec::new();
    let mut rxs_a = Vec::new();
    let mut txs_b = Vec::new();
    let mut rxs_b = Vec::new();
    for id in ids_a {
        let (tx, rx) = oneshot::channel();
        txs_a.push((id, tx));
        rxs_a.push((id, rx));
    }
    for id in ids_b {
        let (tx, rx) = oneshot::channel();
        txs_b.push((id, tx));
        rxs_b.push((id, rx));
    }
    let o_tx_a = offload_pair.tx_a.clone();
    let o_tx_b = offload_pair.tx_b.clone();

    let offload_start = Instant::now();
    let (off_a, off_b) = tokio::time::timeout(Duration::from_millis(100), async move {
        let sa = tokio::spawn(async move {
            for (req_id, reply) in txs_a {
                o_tx_a
                    .send(SplitMsg::ExternalTrigger { req_id, reply })
                    .await
                    .unwrap();
            }
        });
        let sb = tokio::spawn(async move {
            for (req_id, reply) in txs_b {
                o_tx_b
                    .send(SplitMsg::ExternalTrigger { req_id, reply })
                    .await
                    .unwrap();
            }
        });
        let _ = tokio::join!(sa, sb);

        let mut out_a = Vec::new();
        for (req_id, rx) in rxs_a {
            out_a.push((req_id, rx.await.unwrap()));
        }
        let mut out_b = Vec::new();
        for (req_id, rx) in rxs_b {
            out_b.push((req_id, rx.await.unwrap()));
        }
        (out_a, out_b)
    })
    .await
    .expect("OffloadSend at capacity 1 must resolve 4x2 burst within 100ms");
    let offload_elapsed = offload_start.elapsed();

    for (req_id, res) in off_a {
        assert_eq!(res, Ok(format!("ActorA<-pong-from-ActorB#{req_id}")));
    }
    for (req_id, res) in off_b {
        assert_eq!(res, Ok(format!("ActorB<-pong-from-ActorA#{req_id}")));
    }
    let off_snap_a = offload_pair.stats_a.snapshot();
    let off_snap_b = offload_pair.stats_b.snapshot();
    assert_eq!(off_snap_a.external_triggers_completed, 4);
    assert_eq!(off_snap_b.external_triggers_completed, 4);
    assert_eq!(off_snap_a.in_flight_current, 0);
    assert_eq!(off_snap_b.in_flight_current, 0);
    offload_pair.shutdown().await;

    println!(
        "[supp_fix3_split_async_cap1_burst] InlineSend_deadlocked={:.2}ms | TrySend_shed_query={:.2}ms (replies_shed_proof={}) | OffloadSend_4x2_ok={:.2}ms",
        dead_elapsed.as_secs_f64() * 1000.0,
        try_elapsed.as_secs_f64() * 1000.0,
        shed_b.replies_shed,
        offload_elapsed.as_secs_f64() * 1000.0,
    );
}
