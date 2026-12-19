use c9_cyclic_rpc_deadlock::naive_bounded_send_cycle::{self, ForwardMsg};
use c9_cyclic_rpc_deadlock::naive_mutual_rpc;
use c9_cyclic_rpc_deadlock::non_blocking_select_rpc;
use c9_cyclic_rpc_deadlock::timeout_and_try_reserve_rpc::bounded_forward::{
    self, BoundedForwardMsg,
};
use c9_cyclic_rpc_deadlock::timeout_and_try_reserve_rpc::{self, BudgetConfig, ReservePolicy};
use c9_cyclic_rpc_deadlock::{ForwardSnapshot, ForwardStats, RpcError, RpcMsg};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{Barrier, oneshot};

/// Shared completion condition for Case 1 deadlock tests, controls, Fix 1, and Fix 2:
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

    let (reply_a_tx, reply_a_rx) = oneshot::channel();
    let (reply_b_tx, reply_b_rx) = oneshot::channel();

    // Send both external triggers first; on capacity-4 empty mailboxes these never block.
    let send_start = Instant::now();
    pair.tx_a
        .send(RpcMsg::ExternalTrigger { reply: reply_a_tx })
        .await
        .expect("send ExternalTrigger to ActorA");
    pair.tx_b
        .send(RpcMsg::ExternalTrigger { reply: reply_b_tx })
        .await
        .expect("send ExternalTrigger to ActorB");
    let send_elapsed = send_start.elapsed();

    let awaiting_desc =
        "both external caller oneshot::Receiver replies (reply_a_rx, reply_b_rx) via tokio::join!";
    let wait_start = Instant::now();
    let outcome = tokio::time::timeout(
        Duration::from_millis(150),
        await_both_rpc_replies(reply_a_rx, reply_b_rx),
    )
    .await;
    let elapsed = wait_start.elapsed();

    let snap_a = pair.stats_a.snapshot();
    let snap_b = pair.stats_b.snapshot();

    println!(
        "[test_inline_mutual_rpc_deadlocks] elapsed={:.2}ms (guard=150ms, external_sends={:.3}ms) | awaiting: {awaiting_desc} | ActorA={snap_a:?} | ActorB={snap_b:?}",
        elapsed.as_secs_f64() * 1000.0,
        send_elapsed.as_secs_f64() * 1000.0,
    );

    assert!(
        outcome.is_err(),
        "expected outer 150ms timeout to fire on mutual inline RPC deadlock, got {outcome:?}"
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

    // Phase 1: Trigger simultaneous cyclic mutual RPCs; assert resolution < 120ms.
    let (reply_a_tx, reply_a_rx) = oneshot::channel();
    let (reply_b_tx, reply_b_rx) = oneshot::channel();

    let cycle_start = Instant::now();
    pair.tx_a
        .send(RpcMsg::ExternalTrigger { reply: reply_a_tx })
        .await
        .expect("send cyclic trigger to ActorA");
    pair.tx_b
        .send(RpcMsg::ExternalTrigger { reply: reply_b_tx })
        .await
        .expect("send cyclic trigger to ActorB");

    let cycle_res = tokio::time::timeout(
        Duration::from_millis(120),
        await_both_rpc_replies(reply_a_rx, reply_b_rx),
    )
    .await
    .expect("cyclic burst must resolve within 120ms");
    let cycle_elapsed = cycle_start.elapsed();

    let res_a = cycle_res.0.expect("ActorA external reply channel open");
    let res_b = cycle_res.1.expect("ActorB external reply channel open");

    let is_expected_err = |r: &Result<String, RpcError>| {
        matches!(r, Err(RpcError::Timeout | RpcError::PeerOverloaded))
    };
    assert!(
        is_expected_err(&res_a) || is_expected_err(&res_b),
        "expected at least one caller to surface Timeout or PeerOverloaded, got A={res_a:?}, B={res_b:?}"
    );
    assert!(
        !matches!(res_a, Err(RpcError::PeerClosed)) && !matches!(res_b, Err(RpcError::PeerClosed)),
        "neither caller should observe PeerClosed: A={res_a:?}, B={res_b:?}"
    );
    assert!(
        cycle_elapsed < Duration::from_millis(120),
        "cyclic burst took {cycle_elapsed:?}, exceeding 120ms bound"
    );

    // Phase 2: Immediately send a single unidirectional ExternalTrigger to ActorA alone
    // and assert it succeeds in < 30ms.
    let (rec_tx, rec_rx) = oneshot::channel();
    let recovery_start = Instant::now();
    pair.tx_a
        .send(RpcMsg::ExternalTrigger { reply: rec_tx })
        .await
        .expect("send unidirectional recovery trigger to ActorA");
    let recovery_res = tokio::time::timeout(Duration::from_millis(30), rec_rx)
        .await
        .expect("unidirectional recovery request must resolve within 30ms")
        .expect("ActorA recovery reply channel open");
    let recovery_elapsed = recovery_start.elapsed();

    println!(
        "[test_timeout_and_try_reserve_recovers_cleanly] cycle_elapsed={:.2}ms (bound=120ms) | caller_a={} | caller_b={} | recovery_elapsed={:.2}ms (bound=30ms) | recovery={} | ActorA={:?} | ActorB={:?}",
        cycle_elapsed.as_secs_f64() * 1000.0,
        format_rpc_result(&res_a),
        format_rpc_result(&res_b),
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
    let barrier = Arc::new(Barrier::new(2));
    let pair = non_blocking_select_rpc::spawn_pair(4, Some(barrier));

    let (reply_a_tx, reply_a_rx) = oneshot::channel();
    let (reply_b_tx, reply_b_rx) = oneshot::channel();

    let start = Instant::now();
    pair.tx_a
        .send(RpcMsg::ExternalTrigger { reply: reply_a_tx })
        .await
        .expect("send ExternalTrigger to ActorA");
    pair.tx_b
        .send(RpcMsg::ExternalTrigger { reply: reply_b_tx })
        .await
        .expect("send ExternalTrigger to ActorB");

    let (res_a, res_b) = tokio::time::timeout(
        Duration::from_millis(100),
        await_both_rpc_replies(reply_a_rx, reply_b_rx),
    )
    .await
    .expect("non-blocking select! mutual RPC must resolve within 100ms");
    let elapsed = start.elapsed();

    let res_a = res_a.expect("ActorA external reply channel open");
    let res_b = res_b.expect("ActorB external reply channel open");
    let snap_a = pair.stats_a.snapshot();
    let snap_b = pair.stats_b.snapshot();

    println!(
        "[test_non_blocking_select_resolves_mutual_rpc_without_error] elapsed={:.2}ms (bound=100ms) | caller_a={} | caller_b={} | ActorA={snap_a:?} | ActorB={snap_b:?}",
        elapsed.as_secs_f64() * 1000.0,
        format_rpc_result(&res_a),
        format_rpc_result(&res_b),
    );

    assert_eq!(res_a, Ok("ActorA<-pong-from-ActorB".to_string()));
    assert_eq!(res_b, Ok("ActorB<-pong-from-ActorA".to_string()));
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

    pair.shutdown().await;
}

// ============================================================================
// Supplementary Tests: Real Deadlock Proofs, Controls, Capacity 2, PeerOverloaded
// ============================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_case1_real_deadlock_multi_second_and_zero_progress() {
    let barrier = Arc::new(Barrier::new(2));
    let pair = naive_mutual_rpc::spawn_pair(4, Some(barrier));

    let (reply_a_tx, reply_a_rx) = oneshot::channel();
    let (reply_b_tx, reply_b_rx) = oneshot::channel();

    pair.tx_a
        .send(RpcMsg::ExternalTrigger { reply: reply_a_tx })
        .await
        .expect("send ExternalTrigger to ActorA");
    pair.tx_b
        .send(RpcMsg::ExternalTrigger { reply: reply_b_tx })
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
    // Control 1A: Same cyclic ActorA <-> ActorB topology (capacity 4), one-directional trigger
    // (only ActorA triggered, so no cycle is formed).
    let cyclic_pair = naive_mutual_rpc::spawn_pair(4, None);
    let (reply_a_tx, reply_a_rx) = oneshot::channel();
    let start_one_dir = Instant::now();
    cyclic_pair
        .tx_a
        .send(RpcMsg::ExternalTrigger { reply: reply_a_tx })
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
        .send(RpcMsg::ExternalTrigger { reply: acyc_a_tx })
        .await
        .expect("send trigger to ActorA");
    acyclic_pair
        .tx_b
        .send(RpcMsg::ExternalTrigger { reply: acyc_b_tx })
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
async fn supp_case1_timing_interleaving_sensitivity() {
    // Demonstrates whether Case 1 deadlocks on every interleaving or depends on timing when
    // no internal Barrier forces simultaneous entry inside ExternalTrigger.
    // We use only an external pre-dispatch Barrier(2) before sending ExternalTrigger to A and B.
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
            tx_a.send(RpcMsg::ExternalTrigger { reply: reply_a_tx })
                .await
                .expect("dispatch A");
        });
        let send_b = tokio::spawn(async move {
            b2.wait().await;
            tx_b.send(RpcMsg::ExternalTrigger { reply: reply_b_tx })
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
async fn supp_capacity_2_matches_hypothesis() {
    // Hypothesis text cites capacity 2 while requirements specify 4 (Case 1) and 1 (Case 2).
    // Verify both deadlock cases also hold at capacity 2.
    let rpc_pair = naive_mutual_rpc::spawn_pair(2, Some(Arc::new(Barrier::new(2))));
    let (ra_tx, ra_rx) = oneshot::channel();
    let (rb_tx, rb_rx) = oneshot::channel();
    rpc_pair
        .tx_a
        .send(RpcMsg::ExternalTrigger { reply: ra_tx })
        .await
        .unwrap();
    rpc_pair
        .tx_b
        .send(RpcMsg::ExternalTrigger { reply: rb_tx })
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
                    .wait_until(|s| s.items_received >= out_b.forwarded as u64),
                pair.stats_b
                    .wait_until(|s| s.items_received >= out_a.forwarded as u64),
            )
        })
        .await
        .expect("accepted items must drain promptly after shedding breaks the cycle");

        assert_eq!(out_a.forwarded + out_a.shed.len(), 4);
        assert_eq!(out_b.forwarded + out_b.shed.len(), 4);
        let total_shed = out_a.shed.len() + out_b.shed.len();
        // Pigeonhole invariant: whichever actor exits ForwardBatch(4) first ran all 4 items
        // while the peer had not yet called rx.recv(), so at least 3 items must be shed.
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
        assert_eq!(drain_a.items_received, out_b.forwarded as u64);
        assert_eq!(drain_b.items_received, out_a.forwarded as u64);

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
        let expected_b_received = (out_a.forwarded + rec_out.forwarded) as u64;
        let rec_drain_b = tokio::time::timeout(
            Duration::from_millis(50),
            pair.stats_b
                .wait_until(|s| s.items_received >= expected_b_received),
        )
        .await
        .expect("ActorB must receive all recovered items");
        let rec_elapsed = rec_start.elapsed();

        println!(
            "[supp_fix1_bounded_forward_cycle:{label}] cycle_elapsed={:.2}ms | A(forwarded={}, shed={:?}) | B(forwarded={}, shed={:?}) | drained=(A:{}, B:{}) | recovery_elapsed={:.2}ms | recovery(forwarded={}, shed={:?}, B_total_received={})",
            cycle_elapsed.as_secs_f64() * 1000.0,
            out_a.forwarded,
            out_a.shed,
            out_b.forwarded,
            out_b.shed,
            drain_a.items_received,
            drain_b.items_received,
            rec_elapsed.as_secs_f64() * 1000.0,
            rec_out.forwarded,
            rec_out.shed,
            rec_drain_b.items_received,
        );

        // Note: under `try_reserve`, even unidirectional sending on capacity 1 can shed if
        // ActorA loops faster than ActorB drains; under `timed_reserve_20ms`, all 4 succeed
        // with 0 shed because ActorB drains in microseconds. Assert recovery liveness for both,
        // and zero-shed specifically for `timed_reserve_20ms`.
        assert!(
            rec_out.forwarded >= 1,
            "{label}: recovery batch must make forward progress"
        );
        if matches!(policy, ReservePolicy::TimedReserve(_)) {
            assert_eq!(
                rec_out.forwarded, 4,
                "timed_reserve_20ms unidirectional recovery should forward all 4 items"
            );
            assert!(rec_out.shed.is_empty());
        }

        pair.shutdown().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated() {
    // Proves `RpcError::PeerOverloaded` is reachable (not dead code) in the RPC helper itself
    // for both `TryReserve` and `TimedReserve(20ms)` when the peer's capacity-1 mailbox is full.
    for (label, policy) in [
        ("try_reserve", ReservePolicy::TryReserve),
        (
            "timed_reserve_20ms",
            ReservePolicy::TimedReserve(Duration::from_millis(20)),
        ),
    ] {
        let budget = BudgetConfig {
            reserve: policy,
            reply_timeout: Duration::from_millis(40),
        };
        // 3-party barrier: ActorA, ActorB, and this test task.
        let barrier = Arc::new(Barrier::new(3));
        let pair = timeout_and_try_reserve_rpc::spawn_pair(1, budget, Some(Arc::clone(&barrier)));

        let (reply_a_tx, reply_a_rx) = oneshot::channel();
        let (reply_b_tx, reply_b_rx) = oneshot::channel();
        let (filler_tx, filler_rx) = oneshot::channel();

        pair.tx_a
            .send(RpcMsg::ExternalTrigger { reply: reply_a_tx })
            .await
            .unwrap();
        pair.tx_b
            .send(RpcMsg::ExternalTrigger { reply: reply_b_tx })
            .await
            .unwrap();
        // Because tx_b has capacity 1, this second send completes only after ActorB has
        // dequeued its ExternalTrigger (and is parked at `barrier`), deterministically leaving
        // ActorB's 1-slot mailbox FULL when `barrier` releases.
        pair.tx_b
            .send(RpcMsg::PeerQuery { reply: filler_tx })
            .await
            .unwrap();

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
            .send(RpcMsg::ExternalTrigger { reply: rec_tx })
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn supp_fix2_select_under_capacity_1_and_burst() {
    // Verifies Fix 2 (select! + JoinSet) resolves a simultaneous burst of 4 triggers per actor
    // even on capacity-1 mailboxes without deadlocking or dropping messages.
    let pair = non_blocking_select_rpc::spawn_pair(1, Some(Arc::new(Barrier::new(2))));

    let burst = 4usize;
    let mut rxs_a = Vec::with_capacity(burst);
    let mut rxs_b = Vec::with_capacity(burst);
    let mut txs_a = Vec::with_capacity(burst);
    let mut txs_b = Vec::with_capacity(burst);
    for _ in 0..burst {
        let (tx, rx) = oneshot::channel();
        txs_a.push(tx);
        rxs_a.push(rx);
        let (tx, rx) = oneshot::channel();
        txs_b.push(tx);
        rxs_b.push(rx);
    }

    let sender_a_tx = pair.tx_a.clone();
    let sender_b_tx = pair.tx_b.clone();

    let start = Instant::now();
    let outcome = tokio::time::timeout(Duration::from_millis(100), async move {
        let send_a = tokio::spawn(async move {
            for reply in txs_a {
                sender_a_tx
                    .send(RpcMsg::ExternalTrigger { reply })
                    .await
                    .unwrap();
            }
        });
        let send_b = tokio::spawn(async move {
            for reply in txs_b {
                sender_b_tx
                    .send(RpcMsg::ExternalTrigger { reply })
                    .await
                    .unwrap();
            }
        });
        let _ = tokio::join!(send_a, send_b);

        let mut results_a = Vec::with_capacity(burst);
        for rx in rxs_a {
            results_a.push(rx.await.unwrap());
        }
        let mut results_b = Vec::with_capacity(burst);
        for rx in rxs_b {
            results_b.push(rx.await.unwrap());
        }
        (results_a, results_b)
    })
    .await
    .expect("select! + JoinSet must resolve capacity-1 burst within 100ms");
    let elapsed = start.elapsed();

    println!(
        "[supp_fix2_select_under_capacity_1_and_burst] elapsed={:.2}ms (bound=100ms, cap=1, burst=4x2) | ActorA={:?} | ActorB={:?}",
        elapsed.as_secs_f64() * 1000.0,
        pair.stats_a.snapshot(),
        pair.stats_b.snapshot(),
    );

    for res in outcome.0 {
        assert_eq!(res, Ok("ActorA<-pong-from-ActorB".to_string()));
    }
    for res in outcome.1 {
        assert_eq!(res, Ok("ActorB<-pong-from-ActorA".to_string()));
    }

    pair.shutdown().await;
}
