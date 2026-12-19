use std::future::Future;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use c3_kameo_rest_for_one::{
    CrashNow, GenerationSnapshot, GetGeneration, GetToken, HoldUntil, LifecycleEvent, OnStopGate,
    PingSupervisor, PipelineConfig, ReadUpstreamToken, ReadUpstreamTokenGated, SetCounter,
    SetToken, Stage, StartupOverlapProbe, SupervisedPipeline,
};
use kameo::actor::{Actor, ActorRef};
use kameo::error::{ActorStopReason, SendError};
use kameo::mailbox::MailboxSender;
use kameo::message::Message;
use kameo::supervision::RestartPolicy;
use tokio::sync::Notify;

const OUTER_TEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Bounds every test with an outer timeout so a deadlock becomes a recorded failure/result
/// rather than a hung test runner.
async fn with_outer_timeout<F: Future<Output = ()>>(label: &str, fut: F) {
    tokio::time::timeout(OUTER_TEST_TIMEOUT, fut)
        .await
        .unwrap_or_else(|_| panic!("test `{label}` exceeded outer timeout ({OUTER_TEST_TIMEOUT:?})"));
}

/// Polls `actor.ask(GetGeneration)` until `generation >= target_gen`, wrapping the entire polling
/// loop (including every in-flight `ask(...).await`) inside `tokio::time::timeout`.
///
/// Using Tokio's timeout bounds unresponsive asks so absent recovery fails instead of hanging.
/// (Tokio polls the inner future before checking its timer, so a reply that becomes ready right
/// at the boundary can still complete.)
async fn poll_until_generation<A>(
    actor: &ActorRef<A>,
    target_gen: u32,
    timeout: Duration,
) -> Result<(GenerationSnapshot, Vec<String>), String>
where
    A: Actor + Message<GetGeneration, Reply = GenerationSnapshot>,
{
    let mut transient_errors = Vec::new();
    let result = tokio::time::timeout(timeout, async {
        loop {
            match actor.ask(GetGeneration).await {
                Ok(snap) if snap.generation >= target_gen => return snap,
                Ok(_) => {}
                Err(err) => {
                    transient_errors.push(format!("{err:?}"));
                }
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await;

    match result {
        Ok(snap) => Ok((snap, transient_errors)),
        Err(_) => Err(format!(
            "timed out after {timeout:?} waiting for {} to reach generation {target_gen}; transient errors: {transient_errors:?}",
            <A as Actor>::name()
        )),
    }
}

/// Polls a bounded mailbox until at least `expected_queued` signals are present.
async fn wait_for_queued_signals<A: Actor>(
    tx: &MailboxSender<A>,
    expected_queued: usize,
    timeout: Duration,
) {
    let max_cap = tx.max_capacity().expect("expected bounded mailbox");
    tokio::time::timeout(timeout, async {
        loop {
            let cap = tx.capacity().expect("expected bounded mailbox");
            if max_cap.saturating_sub(cap) >= expected_queued {
                return;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "timed out after {timeout:?} waiting for {expected_queued} queued signal(s); current capacity={:?}/{max_cap}",
            tx.capacity()
        )
    });
}

// ============================================================================
// Core RestForOne scenario & boundary cases
// ============================================================================

#[tokio::test]
async fn rest_for_one_session_crash_restarts_session_and_worker_preserving_connection() {
    with_outer_timeout("primary", async {
        let pipeline = SupervisedPipeline::spawn(PipelineConfig::new(
            RestartPolicy::Permanent,
            5,
            Duration::from_secs(10),
        ))
        .await;

        let conn_id_before = pipeline.connection.id();
        let session_id_before = pipeline.session.id();
        let worker_id_before = pipeline.worker.id();
        assert!(
            conn_id_before < session_id_before && session_id_before < worker_id_before,
            "kameo RestForOne relies on ascending ActorId order: {conn_id_before:?} < {session_id_before:?} < {worker_id_before:?}"
        );

        // 1. Verify initial generations (1, 1, 1) and fresh counters (0, 0, 0).
        let conn_snap = pipeline.connection.ask(GetGeneration).await.unwrap();
        let sess_snap = pipeline.session.ask(GetGeneration).await.unwrap();
        let work_snap = pipeline.worker.ask(GetGeneration).await.unwrap();
        assert_eq!(
            (conn_snap.generation, sess_snap.generation, work_snap.generation),
            (1, 1, 1)
        );
        assert_eq!(
            (conn_snap.counter, sess_snap.counter, work_snap.counter),
            (0, 0, 0)
        );
        assert_eq!(pipeline.connection.ask(GetToken).await.unwrap(), None);

        // 2. Mutate owned state on all three actors to non-default values before the crash.
        pipeline
            .connection
            .ask(SetToken("conn-alpha".to_owned()))
            .await
            .unwrap();
        pipeline.connection.ask(SetCounter(7)).await.unwrap();
        pipeline.session.ask(SetCounter(42)).await.unwrap();
        pipeline.worker.ask(SetCounter(99)).await.unwrap();

        assert_eq!(
            pipeline.connection.ask(GetToken).await.unwrap(),
            Some("conn-alpha".to_owned())
        );
        assert_eq!(pipeline.connection.ask(GetGeneration).await.unwrap().counter, 7);
        assert_eq!(pipeline.session.ask(GetGeneration).await.unwrap().counter, 42);
        assert_eq!(pipeline.worker.ask(GetGeneration).await.unwrap().counter, 99);
        assert_eq!(
            pipeline.worker.ask(ReadUpstreamToken).await.unwrap(),
            Some("conn-alpha".to_owned())
        );

        pipeline.log.clear();

        // 3. Send CrashNow to SessionActor and wait via bounded polling (asks inside timeout).
        let crash_start = Instant::now();
        pipeline.session.tell(CrashNow).await.unwrap();

        let (sess_after, sess_errs) =
            poll_until_generation(&pipeline.session, 2, Duration::from_secs(5))
                .await
                .unwrap();
        let (work_after, work_errs) =
            poll_until_generation(&pipeline.worker, 2, Duration::from_secs(5))
                .await
                .unwrap();
        let recovery_elapsed = crash_start.elapsed();

        let conn_after = pipeline.connection.ask(GetGeneration).await.unwrap();
        let conn_token_after = pipeline.connection.ask(GetToken).await.unwrap();

        // 4. Assert post-crash invariants, including on_start-captured ActorId identity.
        assert_eq!(
            conn_after,
            GenerationSnapshot {
                generation: 1,
                counter: 7,
                actor_id: conn_id_before,
            },
            "ConnectionActor must not restart and must preserve owned counter"
        );
        assert_eq!(
            conn_token_after,
            Some("conn-alpha".to_owned()),
            "ConnectionActor must preserve owned token across SessionActor crash"
        );
        assert_eq!(
            pipeline.connection_gen.load(Ordering::SeqCst),
            1,
            "ConnectionActor::on_start must only have run once"
        );

        assert_eq!(
            sess_after,
            GenerationSnapshot {
                generation: 2,
                counter: 0,
                actor_id: session_id_before,
            },
            "SessionActor must restart at generation 2 with fresh state (not 42) and same ActorId"
        );
        assert_eq!(
            work_after,
            GenerationSnapshot {
                generation: 2,
                counter: 0,
                actor_id: worker_id_before,
            },
            "WorkerActor must also restart at generation 2 with fresh state (not 99) and same ActorId"
        );

        assert_eq!(
            pipeline.worker.ask(ReadUpstreamToken).await.unwrap(),
            Some("conn-alpha".to_owned()),
            "restarted WorkerActor -> restarted SessionActor -> surviving ConnectionActor must still work via pre-crash ActorRefs"
        );

        let events = pipeline.log.snapshot();
        assert!(
            !events.iter().any(|e| matches!(
                e,
                LifecycleEvent::StartEntered {
                    stage: Stage::Connection,
                    ..
                } | LifecycleEvent::Stopped {
                    stage: Stage::Connection,
                    ..
                }
            )),
            "ConnectionActor must emit no stop/start events: {events:?}"
        );

        eprintln!(
            "[primary] recovery_elapsed={recovery_elapsed:?} sess_transient_errs={sess_errs:?} work_transient_errs={work_errs:?} post_crash_events={events:?}"
        );

        pipeline.shutdown().await;
    })
    .await;
}

/// Verifies the other two `RestForOne` boundary positions:
/// - Crashing `WorkerActor` (last child) restarts only `WorkerActor`.
/// - Crashing `ConnectionActor` (first child) restarts all three and reconstructs default state.
#[tokio::test]
async fn rest_for_one_boundary_cases_first_and_last_child() {
    with_outer_timeout("boundary_cases", async {
        let pipeline = SupervisedPipeline::spawn(PipelineConfig::new(
            RestartPolicy::Permanent,
            5,
            Duration::from_secs(10),
        ))
        .await;

        let conn_id = pipeline.connection.id();
        let sess_id = pipeline.session.id();
        let work_id = pipeline.worker.id();

        pipeline
            .connection
            .ask(SetToken("conn-alpha".to_owned()))
            .await
            .unwrap();
        pipeline.connection.ask(SetCounter(7)).await.unwrap();
        pipeline.session.ask(SetCounter(42)).await.unwrap();
        pipeline.worker.ask(SetCounter(99)).await.unwrap();

        // Crash last child (WorkerActor): only Worker restarts.
        let _ = pipeline.worker.ask(CrashNow).await;
        let (work_after_last, _) =
            poll_until_generation(&pipeline.worker, 2, Duration::from_secs(5))
                .await
                .unwrap();
        assert_eq!(
            work_after_last,
            GenerationSnapshot {
                generation: 2,
                counter: 0,
                actor_id: work_id,
            }
        );
        assert_eq!(
            pipeline.session.ask(GetGeneration).await.unwrap(),
            GenerationSnapshot {
                generation: 1,
                counter: 42,
                actor_id: sess_id,
            }
        );
        assert_eq!(
            pipeline.connection.ask(GetGeneration).await.unwrap(),
            GenerationSnapshot {
                generation: 1,
                counter: 7,
                actor_id: conn_id,
            }
        );
        assert_eq!(
            pipeline.connection.ask(GetToken).await.unwrap(),
            Some("conn-alpha".to_owned())
        );

        // Re-mutate Worker before crashing first child (ConnectionActor).
        pipeline.worker.ask(SetCounter(123)).await.unwrap();

        // Crash first child (ConnectionActor): all three restart with reconstructed default fields.
        let _ = pipeline.connection.ask(CrashNow).await;
        let (conn_after_first, _) =
            poll_until_generation(&pipeline.connection, 2, Duration::from_secs(5))
                .await
                .unwrap();
        let (sess_after_first, _) =
            poll_until_generation(&pipeline.session, 2, Duration::from_secs(5))
                .await
                .unwrap();
        let (work_after_first, _) =
            poll_until_generation(&pipeline.worker, 3, Duration::from_secs(5))
                .await
                .unwrap();

        assert_eq!(
            conn_after_first,
            GenerationSnapshot {
                generation: 2,
                counter: 0,
                actor_id: conn_id,
            }
        );
        assert_eq!(pipeline.connection.ask(GetToken).await.unwrap(), None);
        assert_eq!(
            sess_after_first,
            GenerationSnapshot {
                generation: 2,
                counter: 0,
                actor_id: sess_id,
            }
        );
        assert_eq!(
            work_after_first,
            GenerationSnapshot {
                generation: 3,
                counter: 0,
                actor_id: work_id,
            }
        );

        pipeline.shutdown().await;
    })
    .await;
}

// ============================================================================
// C1: In-flight upstream ask during RestForOne crash (with and without reply_timeout)
// ============================================================================

async fn run_in_flight_upstream_ask_without_timeout(policy: RestartPolicy, label: &str) {
    let pipeline = SupervisedPipeline::spawn(PipelineConfig::new(
        policy,
        5,
        Duration::from_secs(10),
    ))
    .await;

    pipeline
        .connection
        .ask(SetToken("conn-alpha".to_owned()))
        .await
        .unwrap();

    // 1. Hold SessionActor inside HoldUntil so CrashNow and Worker's GetToken queue cleanly behind it.
    let session_entered = Arc::new(Notify::new());
    let session_release = Arc::new(Notify::new());
    pipeline
        .session
        .tell(HoldUntil {
            entered: Arc::clone(&session_entered),
            release: Arc::clone(&session_release),
        })
        .await
        .unwrap();
    session_entered.notified().await;

    // 2. Queue CrashNow in SessionActor's mailbox.
    pipeline.session.tell(CrashNow).await.unwrap();

    // 3. Start WorkerActor's ReadUpstreamTokenGated (no reply_timeout) and wait until Worker
    //    has enqueued GetToken into SessionActor's mailbox behind CrashNow and is awaiting its reply.
    let worker_queued = Arc::new(Notify::new());
    let worker_ask = pipeline
        .worker
        .ask(ReadUpstreamTokenGated {
            queued: Arc::clone(&worker_queued),
            reply_timeout: None,
        })
        .enqueue()
        .await
        .unwrap();
    tokio::pin!(worker_ask);
    worker_queued.notified().await;

    pipeline.log.clear();

    // 4. Release SessionActor -> Session processes CrashNow and panics; supervisor waits for Worker.
    session_release.notify_one();

    // Wait boundedly (500ms) for recovery. Because Worker is blocked awaiting Session's GetToken
    // reply while Session's mailbox_rx is retained by the supervisor waiting for Worker to stop,
    // coordinated RestForOne does not recover within the observation window.
    let probe_window = Duration::from_millis(500);
    let sess_recovery = poll_until_generation(&pipeline.session, 2, probe_window).await;
    let work_recovery = poll_until_generation(&pipeline.worker, 2, Duration::from_millis(50)).await;

    assert!(
        sess_recovery.is_err(),
        "expected SessionActor recovery to time out (deadlock), got {sess_recovery:?}"
    );
    assert!(
        work_recovery.is_err(),
        "expected WorkerActor recovery to time out (deadlock), got {work_recovery:?}"
    );

    // Check what Worker's caller observes under a short timeout (still pending / stuck).
    let worker_caller_during_wedge =
        tokio::time::timeout(Duration::from_millis(50), &mut worker_ask).await;
    assert!(
        worker_caller_during_wedge.is_err(),
        "expected Worker caller ask to remain pending during deadlock, got {worker_caller_during_wedge:?}"
    );

    // Upstream ConnectionActor and PipelineSupervisor's own mailbox still answer.
    let conn_snap = tokio::time::timeout(
        Duration::from_millis(200),
        pipeline.connection.ask(GetGeneration),
    )
    .await
    .expect("ConnectionActor ask timed out")
    .unwrap();
    let conn_token = tokio::time::timeout(
        Duration::from_millis(200),
        pipeline.connection.ask(GetToken),
    )
    .await
    .expect("ConnectionActor GetToken timed out")
    .unwrap();
    let sup_pong = tokio::time::timeout(
        Duration::from_millis(200),
        pipeline.supervisor.ask(PingSupervisor),
    )
    .await
    .expect("PipelineSupervisor ask timed out")
    .unwrap();

    assert_eq!(conn_snap.generation, 1);
    assert_eq!(conn_token, Some("conn-alpha".to_owned()));
    assert_eq!(sup_pong, "pong");

    let final_gens = (
        pipeline.connection_gen.load(Ordering::SeqCst),
        pipeline.session_gen.load(Ordering::SeqCst),
        pipeline.worker_gen.load(Ordering::SeqCst),
    );
    assert_eq!(
        final_gens,
        (1, 1, 1),
        "neither SessionActor nor WorkerActor restarted while deadlocked"
    );

    // External intervention (not spontaneous recovery): stopping the responsive supervisor drops
    // its coordination state and retained SessionActor mailbox_rx, dropping GetToken's reply
    // sender and releasing WorkerActor so Worker's caller resolves with an error.
    pipeline.supervisor.stop_gracefully().await.unwrap();
    let worker_caller_after_stop =
        tokio::time::timeout(Duration::from_secs(2), &mut worker_ask)
            .await
            .expect("Worker caller did not resolve after stopping supervisor");
    assert!(
        worker_caller_after_stop.is_err(),
        "expected Worker caller to resolve with an error after stopping supervisor, got {worker_caller_after_stop:?}"
    );
    tokio::time::timeout(
        Duration::from_secs(2),
        pipeline.supervisor.wait_for_shutdown(),
    )
    .await
    .expect("supervisor did not finish shutting down after stop_gracefully");

    eprintln!(
        "[{label}] policy={policy:?} recovered=false worker_caller=pending(timed_out_50ms) worker_caller_after_sup_stop={worker_caller_after_stop:?} conn_alive=true(gen=1,token={conn_token:?}) supervisor_pong={sup_pong:?} final_gens={final_gens:?}"
    );
}

#[tokio::test]
async fn rest_for_one_in_flight_upstream_ask_without_timeout_permanent() {
    with_outer_timeout("c1_no_timeout_permanent", async {
        run_in_flight_upstream_ask_without_timeout(
            RestartPolicy::Permanent,
            "c1_in_flight_no_timeout_permanent",
        )
        .await;
    })
    .await;
}

#[tokio::test]
async fn rest_for_one_in_flight_upstream_ask_without_timeout_transient() {
    with_outer_timeout("c1_no_timeout_transient", async {
        run_in_flight_upstream_ask_without_timeout(
            RestartPolicy::Transient,
            "c1_in_flight_no_timeout_transient",
        )
        .await;
    })
    .await;
}

async fn run_in_flight_upstream_ask_with_reply_timeout(policy: RestartPolicy, label: &str) {
    let pipeline = SupervisedPipeline::spawn(PipelineConfig::new(
        policy,
        5,
        Duration::from_secs(10),
    ))
    .await;

    pipeline
        .connection
        .ask(SetToken("conn-alpha".to_owned()))
        .await
        .unwrap();

    let session_entered = Arc::new(Notify::new());
    let session_release = Arc::new(Notify::new());
    pipeline
        .session
        .tell(HoldUntil {
            entered: Arc::clone(&session_entered),
            release: Arc::clone(&session_release),
        })
        .await
        .unwrap();
    session_entered.notified().await;

    pipeline.session.tell(CrashNow).await.unwrap();

    let reply_timeout = Duration::from_millis(250);
    let worker_queued = Arc::new(Notify::new());
    let enqueue_started = Instant::now();
    let worker_ask = pipeline
        .worker
        .ask(ReadUpstreamTokenGated {
            queued: Arc::clone(&worker_queued),
            reply_timeout: Some(reply_timeout),
        })
        .enqueue()
        .await
        .unwrap();
    tokio::pin!(worker_ask);
    worker_queued.notified().await;

    pipeline.log.clear();

    let release_start = Instant::now();
    session_release.notify_one();

    // Prove the wedge is actually established before reply_timeout expires:
    // 1. Signal::SupervisorRestart is queued in WorkerActor's mailbox (Session crashed and
    //    supervisor entered CoordinationState::Coordinating).
    // 2. Worker's caller is still pending (Worker has not exited its handler yet).
    // 3. Less than reply_timeout has elapsed since Worker enqueued its upstream ask.
    wait_for_queued_signals(&pipeline.worker_mailbox_tx, 1, Duration::from_millis(200)).await;
    tokio::select! {
        biased;
        res = &mut worker_ask => {
            panic!("expected Worker caller to still be pending when SupervisorRestart was queued, resolved early with {res:?}");
        }
        _ = std::future::ready(()) => {}
    }
    let elapsed_at_wedge = enqueue_started.elapsed();
    assert!(
        elapsed_at_wedge < reply_timeout,
        "wedge observation took {elapsed_at_wedge:?}, not less than reply_timeout {reply_timeout:?}"
    );

    // Worker's upstream ask then times out via kameo's AskRequest::reply_timeout(250ms), returning
    // HandlerError to Worker's caller and unblocking Worker's mailbox loop so SupervisorRestart runs.
    let worker_caller_res = tokio::time::timeout(Duration::from_secs(2), &mut worker_ask)
        .await
        .expect("worker caller ask timed out despite reply_timeout");
    assert!(
        matches!(worker_caller_res, Err(SendError::HandlerError(ref msg)) if msg.contains("Timeout")),
        "expected Worker caller to receive HandlerError containing Timeout, got {worker_caller_res:?}"
    );

    let (sess_after, _) =
        poll_until_generation(&pipeline.session, 2, Duration::from_secs(2))
            .await
            .unwrap();
    let (work_after, _) =
        poll_until_generation(&pipeline.worker, 2, Duration::from_secs(2))
            .await
            .unwrap();
    let release_to_gen2_elapsed = release_start.elapsed();

    let conn_after = pipeline.connection.ask(GetGeneration).await.unwrap();
    let sup_pong = pipeline.supervisor.ask(PingSupervisor).await.unwrap();
    let end_to_end_after = pipeline.worker.ask(ReadUpstreamToken).await.unwrap();

    assert_eq!(conn_after.generation, 1);
    assert_eq!((sess_after.generation, work_after.generation), (2, 2));
    assert_eq!(sup_pong, "pong");
    assert_eq!(end_to_end_after, Some("conn-alpha".to_owned()));

    eprintln!(
        "[{label}] policy={policy:?} reply_timeout={reply_timeout:?} elapsed_at_wedge={elapsed_at_wedge:?} recovered=true release_to_gen2_elapsed={release_to_gen2_elapsed:?} worker_caller={worker_caller_res:?} final_gens=({}, {}, {}) supervisor_pong={sup_pong:?}",
        conn_after.generation, sess_after.generation, work_after.generation
    );

    pipeline.shutdown().await;
}

#[tokio::test]
async fn rest_for_one_in_flight_upstream_ask_with_reply_timeout_permanent() {
    with_outer_timeout("c1_reply_timeout_permanent", async {
        run_in_flight_upstream_ask_with_reply_timeout(
            RestartPolicy::Permanent,
            "c1_in_flight_reply_timeout_permanent",
        )
        .await;
    })
    .await;
}

#[tokio::test]
async fn rest_for_one_in_flight_upstream_ask_with_reply_timeout_transient() {
    with_outer_timeout("c1_reply_timeout_transient", async {
        run_in_flight_upstream_ask_with_reply_timeout(
            RestartPolicy::Transient,
            "c1_in_flight_reply_timeout_transient",
        )
        .await;
    })
    .await;
}

// ============================================================================
// C2: on_stop is not awaited before the replacement starts
// ============================================================================

#[tokio::test]
async fn rest_for_one_restarts_worker_before_old_on_stop_completes() {
    with_outer_timeout("c2_on_stop_gate", async {
        let on_stop_entered = Arc::new(Notify::new());
        let on_stop_release = Arc::new(Notify::new());

        let mut cfg = PipelineConfig::new(RestartPolicy::Permanent, 5, Duration::from_secs(10));
        cfg.worker_on_stop_gate = Some(OnStopGate {
            entered: Arc::clone(&on_stop_entered),
            release: Arc::clone(&on_stop_release),
            wait_timeout: Duration::from_secs(5),
        });

        let pipeline = SupervisedPipeline::spawn(cfg).await;
        pipeline.log.clear();

        // Crash SessionActor -> WorkerActor gen 1 stops, hands mailbox_rx to supervisor via
        // notify_links, then enters on_stop and blocks on on_stop_release.
        let _ = pipeline.session.ask(CrashNow).await;
        on_stop_entered.notified().await;

        // While Worker gen 1's on_stop is STILL blocked (on_stop_release NOT notified yet),
        // generation 2 already starts and answers messages.
        let (work_gen2, _) =
            poll_until_generation(&pipeline.worker, 2, Duration::from_secs(2))
                .await
                .unwrap();
        let (sess_gen2, _) =
            poll_until_generation(&pipeline.session, 2, Duration::from_secs(2))
                .await
                .unwrap();
        assert_eq!((sess_gen2.generation, work_gen2.generation), (2, 2));

        let events_while_blocked = pipeline.log.snapshot();
        assert!(
            events_while_blocked.contains(&LifecycleEvent::StartEntered {
                stage: Stage::Worker,
                generation: 2,
            }),
            "Worker gen 2 StartEntered should occur while gen 1 on_stop is still blocked: {events_while_blocked:?}"
        );
        assert!(
            !events_while_blocked.iter().any(|e| matches!(
                e,
                LifecycleEvent::Stopped {
                    stage: Stage::Worker,
                    generation: 1,
                    ..
                }
            )),
            "Worker gen 1 on_stop must not have finished yet while gate is held: {events_while_blocked:?}"
        );

        // Now release gen 1's on_stop gate so it finishes cleanly.
        on_stop_release.notify_one();
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if pipeline.log.snapshot().iter().any(|e| {
                    matches!(
                        e,
                        LifecycleEvent::Stopped {
                            stage: Stage::Worker,
                            generation: 1,
                            ..
                        }
                    )
                }) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .expect("Worker gen 1 on_stop did not finish after gate release");

        let events_after_release = pipeline.log.snapshot();
        eprintln!("[c2_on_stop_not_awaited] events_while_blocked={events_while_blocked:?}");
        eprintln!("[c2_on_stop_not_awaited] events_after_release={events_after_release:?}");

        pipeline.shutdown().await;
    })
    .await;
}

// ============================================================================
// C3: Queued messages behind CrashNow / SupervisorRestart and "fresh state"
// ============================================================================

#[tokio::test]
async fn rest_for_one_queued_tell_behind_crash_reaches_session_gen2() {
    with_outer_timeout("c3_session_queued_tell", async {
        let pipeline = SupervisedPipeline::spawn(PipelineConfig::new(
            RestartPolicy::Permanent,
            5,
            Duration::from_secs(10),
        ))
        .await;

        let entered = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        pipeline
            .session
            .tell(HoldUntil {
                entered: Arc::clone(&entered),
                release: Arc::clone(&release),
            })
            .await
            .unwrap();
        entered.notified().await;

        // Queue CrashNow followed immediately by SetCounter(123) into SessionActor's mailbox.
        pipeline.session.tell(CrashNow).await.unwrap();
        pipeline.session.tell(SetCounter(123)).await.unwrap();

        release.notify_one();

        let (sess_after, _) =
            poll_until_generation(&pipeline.session, 2, Duration::from_secs(5))
                .await
                .unwrap();
        let (work_after, _) =
            poll_until_generation(&pipeline.worker, 2, Duration::from_secs(5))
                .await
                .unwrap();

        assert_eq!(sess_after.generation, 2);
        assert_eq!(work_after.generation, 2);
        // Because leaf SessionActor skips terminal drain when restarting and reuses mailbox_rx,
        // SetCounter(123) survives into generation 2 and mutates its freshly constructed counter.
        assert_eq!(
            sess_after.counter, 123,
            "queued SetCounter(123) behind CrashNow survives into SessionActor gen 2"
        );

        eprintln!(
            "[c3_session_queued_tell] session_gen={} session_counter={} worker_gen={}",
            sess_after.generation, sess_after.counter, work_after.generation
        );

        pipeline.shutdown().await;
    })
    .await;
}

async fn run_worker_queued_messages(policy: RestartPolicy, label: &str) {
    let pipeline = SupervisedPipeline::spawn(PipelineConfig::new(
        policy,
        5,
        Duration::from_secs(10),
    ))
    .await;

    // 1. Hold WorkerActor inside HoldUntil so its mailbox accumulates Signal::SupervisorRestart
    //    and then our queued tell + ask directly behind it.
    let worker_entered = Arc::new(Notify::new());
    let worker_release = Arc::new(Notify::new());
    pipeline
        .worker
        .tell(HoldUntil {
            entered: Arc::clone(&worker_entered),
            release: Arc::clone(&worker_release),
        })
        .await
        .unwrap();
    worker_entered.notified().await;

    pipeline.log.clear();

    // 2. Crash SessionActor and wait until Signal::SupervisorRestart is sitting in Worker's mailbox.
    let crash_res = pipeline.session.ask(CrashNow).await;
    assert!(matches!(crash_res, Err(SendError::ActorStopped)));
    wait_for_queued_signals(&pipeline.worker_mailbox_tx, 1, Duration::from_secs(2)).await;

    // 3. Queue Tell(SetCounter(321)) and Ask(GetGeneration) behind Signal::SupervisorRestart.
    pipeline.worker.tell(SetCounter(321)).await.unwrap();
    let queued_ask = pipeline.worker.ask(GetGeneration).enqueue().await.unwrap();
    wait_for_queued_signals(&pipeline.worker_mailbox_tx, 3, Duration::from_secs(2)).await;

    // 4. Release WorkerActor gen 1 -> it pops Signal::SupervisorRestart, tears down, and restarts.
    worker_release.notify_one();

    let queued_ask_res = tokio::time::timeout(Duration::from_secs(2), queued_ask)
        .await
        .expect("queued ask to WorkerActor timed out");
    let (work_after, _) =
        poll_until_generation(&pipeline.worker, 2, Duration::from_secs(5))
            .await
            .unwrap();
    let (sess_after, _) =
        poll_until_generation(&pipeline.session, 2, Duration::from_secs(5))
            .await
            .unwrap();
    assert_eq!((sess_after.generation, work_after.generation), (2, 2));

    let events = pipeline.log.snapshot();
    let undelivered_counts: Vec<usize> = events
        .iter()
        .filter_map(|e| match e {
            LifecycleEvent::Undelivered {
                stage: Stage::Worker,
                count,
                ..
            } => Some(*count),
            _ => None,
        })
        .collect();

    match policy {
        RestartPolicy::Permanent => {
            // Permanent: will_restart(&Normal) == true -> mailbox is preserved into generation 2.
            assert_eq!(work_after.counter, 321);
            assert_eq!(
                queued_ask_res.unwrap(),
                GenerationSnapshot {
                    generation: 2,
                    counter: 321,
                    actor_id: pipeline.worker.id(),
                }
            );
            assert!(
                undelivered_counts.is_empty(),
                "Permanent should not invoke on_undelivered: {events:?}"
            );
        }
        RestartPolicy::Transient => {
            // Transient: Worker's Signal::SupervisorRestart maps to ActorStopReason::Normal,
            // so will_restart(&Normal) == false -> drain_undelivered runs:
            // - Tell(SetCounter(321)) goes to on_undelivered (and is dropped by default/our hook),
            //   leaving gen 2 with counter == 0;
            // - Ask(GetGeneration) bounces with SendError::ActorNotRunning;
            // - Supervisor still restarts Worker to generation 2 anyway.
            assert_eq!(work_after.counter, 0);
            assert!(
                matches!(queued_ask_res, Err(SendError::ActorNotRunning(_))),
                "expected queued ask under Transient to bounce with ActorNotRunning, got {queued_ask_res:?}"
            );
            assert_eq!(
                undelivered_counts,
                vec![1],
                "Transient should drain the 1 queued tell into on_undelivered: {events:?}"
            );
        }
        RestartPolicy::Never => unreachable!("test only covers Permanent and Transient"),
    }

    eprintln!(
        "[{label}] policy={policy:?} work_after={work_after:?} queued_ask_res={queued_ask_res:?} undelivered_counts={undelivered_counts:?}"
    );

    pipeline.shutdown().await;
}

#[tokio::test]
async fn rest_for_one_queued_messages_to_worker_permanent() {
    with_outer_timeout("c3_worker_queued_permanent", async {
        run_worker_queued_messages(RestartPolicy::Permanent, "c3_worker_queued_permanent").await;
    })
    .await;
}

#[tokio::test]
async fn rest_for_one_queued_messages_to_worker_transient() {
    with_outer_timeout("c3_worker_queued_transient", async {
        run_worker_queued_messages(RestartPolicy::Transient, "c3_worker_queued_transient").await;
    })
    .await;
}

// ============================================================================
// C5: True concurrent overlap handshake (counterexample to Session-before-Worker)
// ============================================================================

async fn assert_rest_for_one_overlaps_session_and_worker_on_start(label: &str) {
    let session_entered = Arc::new(Notify::new());
    let worker_notified = Arc::new(Notify::new());
    let handshake_succeeded_in_session = Arc::new(AtomicBool::new(false));
    let handshake_succeeded_in_worker = Arc::new(AtomicBool::new(false));

    let mut cfg = PipelineConfig::new(RestartPolicy::Permanent, 5, Duration::from_secs(10));
    cfg.overlap_probe = Some(StartupOverlapProbe {
        session_entered,
        worker_notified,
        handshake_succeeded_in_session: Arc::clone(&handshake_succeeded_in_session),
        handshake_succeeded_in_worker: Arc::clone(&handshake_succeeded_in_worker),
        wait_timeout: Duration::from_secs(2),
    });

    let pipeline = SupervisedPipeline::spawn(cfg).await;
    pipeline.log.clear();

    let crash_res = pipeline.session.ask(CrashNow).await;
    assert!(
        matches!(crash_res, Err(SendError::ActorStopped)),
        "expected ask(CrashNow) to return Err(SendError::ActorStopped), got {crash_res:?}"
    );

    let (sess_after, _) =
        poll_until_generation(&pipeline.session, 2, Duration::from_secs(5))
            .await
            .unwrap();
    let (work_after, _) =
        poll_until_generation(&pipeline.worker, 2, Duration::from_secs(5))
            .await
            .unwrap();
    assert_eq!((sess_after.generation, work_after.generation), (2, 2));

    assert!(
        handshake_succeeded_in_session.load(Ordering::SeqCst),
        "SessionActor::on_start did not receive WorkerActor's handshake while suspended"
    );
    assert!(
        handshake_succeeded_in_worker.load(Ordering::SeqCst),
        "WorkerActor::on_start did not observe SessionActor's generation-2 entry"
    );

    let events = pipeline.log.snapshot();
    let session_entered_pos = events
        .iter()
        .position(|e| {
            *e == LifecycleEvent::StartEntered {
                stage: Stage::Session,
                generation: 2,
            }
        })
        .expect("Session gen 2 StartEntered missing");
    let worker_handshake_pos = events
        .iter()
        .position(|e| {
            *e == LifecycleEvent::OverlapHandshake {
                stage: Stage::Worker,
                generation: 2,
            }
        })
        .expect("Worker gen 2 OverlapHandshake missing");
    let session_done_pos = events
        .iter()
        .position(|e| {
            *e == LifecycleEvent::StartCompleted {
                stage: Stage::Session,
                generation: 2,
            }
        })
        .expect("Session gen 2 StartCompleted missing");

    // Proves both a counterexample to "Session's on_start completes before Worker's begins"
    // and true concurrent overlap: Session entered -> Worker handshook -> Session exited.
    assert!(
        session_entered_pos < worker_handshake_pos && worker_handshake_pos < session_done_pos,
        "expected StartEntered(Session, 2) ({session_entered_pos}) < OverlapHandshake(Worker, 2) ({worker_handshake_pos}) < StartCompleted(Session, 2) ({session_done_pos}): {events:?}"
    );

    eprintln!("[{label}] post_crash_events={events:?}");

    pipeline.shutdown().await;
}

/// Counterexample to "Session's `on_start` completes before Worker's begins" and proof of true
/// concurrent `on_start` overlap on a `current_thread` Tokio runtime.
#[tokio::test]
async fn rest_for_one_overlaps_session_and_worker_on_start_current_thread() {
    with_outer_timeout("c5_overlap_current_thread", async {
        assert_rest_for_one_overlaps_session_and_worker_on_start("overlap_handshake_current_thread")
            .await;
    })
    .await;
}

/// Same counterexample and true concurrent `on_start` overlap proof on a `multi_thread` runtime.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rest_for_one_overlaps_session_and_worker_on_start_multi_thread() {
    with_outer_timeout("c5_overlap_multi_thread", async {
        assert_rest_for_one_overlaps_session_and_worker_on_start("overlap_handshake_multi_thread")
            .await;
    })
    .await;
}

// ============================================================================
// C6: Observed out-of-order start entry (renamed, no probability claim)
// ============================================================================

/// Empirical witness that across repeated `RestForOne` restarts with trivial synchronous
/// `on_start` hooks, `WorkerActor::on_start` is observed entering before `SessionActor::on_start`
/// at least once.
///
/// The mechanism (unordered `HashMap<ActorId, BoxMailboxReceiver>` iteration in
/// `kameo-0.22.2/src/actor/kind.rs:38, 261, 330` plus unawaited `tokio::spawn` in
/// `kameo-0.22.2/src/supervision.rs:706-713`) is established by source inspection; this test
/// records observed entry counts without assuming a probability distribution.
#[tokio::test]
async fn rest_for_one_observes_worker_start_before_session_entry() {
    with_outer_timeout("c6_observed_entry_order", async {
        const TRIALS: u32 = 40;
        let pipeline = SupervisedPipeline::spawn(PipelineConfig::new(
            RestartPolicy::Permanent,
            TRIALS + 10,
            Duration::from_secs(60),
        ))
        .await;

        let mut session_first: u32 = 0;
        let mut worker_first: u32 = 0;

        for trial in 0..TRIALS {
            let target_gen = trial + 2;
            pipeline.log.clear();

            let _ = pipeline.session.ask(CrashNow).await;
            let (sess_snap, _) =
                poll_until_generation(&pipeline.session, target_gen, Duration::from_secs(5))
                    .await
                    .unwrap();
            let (work_snap, _) =
                poll_until_generation(&pipeline.worker, target_gen, Duration::from_secs(5))
                    .await
                    .unwrap();
            assert_eq!(
                (sess_snap.generation, work_snap.generation),
                (target_gen, target_gen)
            );

            let events = pipeline.log.snapshot();
            let first_entered = events
                .iter()
                .find_map(|e| match e {
                    LifecycleEvent::StartEntered { stage, generation }
                        if *generation == target_gen =>
                    {
                        Some(*stage)
                    }
                    _ => None,
                })
                .expect("missing StartEntered event for restarted generation");

            match first_entered {
                Stage::Session => session_first += 1,
                Stage::Worker => worker_first += 1,
                Stage::Connection => {
                    panic!("ConnectionActor unexpectedly restarted on trial {trial}")
                }
            }
        }

        assert_eq!(
            pipeline.connection_gen.load(Ordering::SeqCst),
            1,
            "ConnectionActor must remain at generation 1 across all {TRIALS} SessionActor crashes"
        );

        eprintln!(
            "[order_trials] trials={TRIALS} session_first={session_first} worker_first={worker_first}"
        );

        assert!(
            worker_first > 0,
            "expected WorkerActor::on_start to enter before SessionActor::on_start at least once across {TRIALS} trials, got session_first={session_first}, worker_first={worker_first}"
        );

        pipeline.shutdown().await;
    })
    .await;
}

// ============================================================================
// C7: Restart-limit exhaustion
// ============================================================================

/// Configures `restart_limit(1, 60s)` and crashes `SessionActor` twice.
///
/// On the second crash, `SessionActor`'s restart budget is exhausted; `handle_link_died` falls
/// through to `PipelineSupervisor::on_link_died`, whose default `Actor::on_link_died` stops the
/// supervisor with `ActorStopReason::LinkDied`, tearing down the entire tree (`ConnectionActor`
/// and `WorkerActor` included).
#[tokio::test]
async fn rest_for_one_restart_limit_exhaustion() {
    with_outer_timeout("c7_restart_limit_exhaustion", async {
        let pipeline = SupervisedPipeline::spawn(PipelineConfig::new(
            RestartPolicy::Permanent,
            1,
            Duration::from_secs(60),
        ))
        .await;

        pipeline
            .connection
            .ask(SetToken("conn-alpha".to_owned()))
            .await
            .unwrap();

        // First crash: within restart limit 1 -> recovers to (1, 2, 2).
        let _ = pipeline.session.ask(CrashNow).await;
        let (sess_gen2, _) =
            poll_until_generation(&pipeline.session, 2, Duration::from_secs(5))
                .await
                .unwrap();
        let (work_gen2, _) =
            poll_until_generation(&pipeline.worker, 2, Duration::from_secs(5))
                .await
                .unwrap();
        assert_eq!((sess_gen2.generation, work_gen2.generation), (2, 2));
        assert_eq!(pipeline.connection.ask(GetGeneration).await.unwrap().generation, 1);

        pipeline.log.clear();

        // Second crash: exceeds restart limit 1 -> supervisor stops and tears down all children.
        let second_crash = pipeline.session.ask(CrashNow).await;
        assert!(matches!(second_crash, Err(SendError::ActorStopped)));

        tokio::time::timeout(
            Duration::from_secs(2),
            pipeline.supervisor.wait_for_shutdown(),
        )
        .await
        .expect("supervisor did not shut down after child exhausted restart limit");

        let sup_shutdown = pipeline
            .supervisor
            .get_shutdown_result()
            .expect("supervisor shutdown result should be populated");
        let sup_stop_reason = sup_shutdown
            .expect("supervisor should stop with ActorStopReason, not a lifecycle HookError");
        match &sup_stop_reason {
            ActorStopReason::LinkDied { id, reason } => {
                assert_eq!(
                    *id,
                    pipeline.session.id(),
                    "supervisor LinkDied must name SessionActor's ActorId"
                );
                assert!(
                    matches!(reason.as_ref(), ActorStopReason::Panicked(_)),
                    "expected nested ActorStopReason::Panicked, got {reason:?}"
                );
            }
            other => panic!("expected ActorStopReason::LinkDied, got {other:?}"),
        }
        let sup_reason = format!("{sup_stop_reason:?}");

        // Wait briefly (bounded) for ConnectionActor and WorkerActor mailboxes to close.
        let sess_after = tokio::time::timeout(
            Duration::from_millis(200),
            pipeline.session.ask(GetGeneration),
        )
        .await
        .expect("session ask timed out");
        let work_after = tokio::time::timeout(
            Duration::from_millis(200),
            pipeline.worker.ask(GetGeneration),
        )
        .await
        .expect("worker ask timed out");
        let conn_after = tokio::time::timeout(
            Duration::from_millis(200),
            pipeline.connection.ask(GetGeneration),
        )
        .await
        .expect("connection ask timed out");
        let sup_after = tokio::time::timeout(
            Duration::from_millis(200),
            pipeline.supervisor.ask(PingSupervisor),
        )
        .await
        .expect("supervisor ping timed out");

        assert!(
            matches!(sess_after, Err(SendError::ActorNotRunning(_))),
            "expected SessionActor not running after limit exhaustion, got {sess_after:?}"
        );
        assert!(
            matches!(work_after, Err(SendError::ActorNotRunning(_))),
            "expected WorkerActor not running after supervisor teardown, got {work_after:?}"
        );
        assert!(
            matches!(conn_after, Err(SendError::ActorNotRunning(_))),
            "expected ConnectionActor not running after supervisor teardown, got {conn_after:?}"
        );
        assert!(
            matches!(sup_after, Err(SendError::ActorNotRunning(_))),
            "expected PipelineSupervisor not running after limit exhaustion, got {sup_after:?}"
        );

        let final_gens = (
            pipeline.connection_gen.load(Ordering::SeqCst),
            pipeline.session_gen.load(Ordering::SeqCst),
            pipeline.worker_gen.load(Ordering::SeqCst),
        );
        assert_eq!(final_gens, (1, 2, 2));

        eprintln!(
            "[c7_limit_exhausted] sup_shutdown={sup_reason:?} final_gens={final_gens:?} post_exhaustion=(conn={conn_after:?}, sess={sess_after:?}, work={work_after:?}, sup={sup_after:?})"
        );
    })
    .await;
}

// ============================================================================
// Caveats + Optional Item 9: stop reason, stale kill(), and gen-2 kill() positive control
// ============================================================================

/// Verifies two lifecycle caveats discovered in `kameo v0.22.2` source plus a positive control:
/// 1. Coordinated sibling shutdown (`Signal::SupervisorRestart` in `src/actor/spawn.rs:554-558`)
///    invokes `handle_stop()`, reporting `ActorStopReason::Normal` to `WorkerActor::on_stop`.
/// 2. Pre-crash `ActorRef::kill()` aborts generation 1's `AbortHandle` and leaves generation 2
///    untouched (counter and generation atomic unchanged), whereas `kill()` on the generation-2
///    `ActorRef` captured in `SessionActor::on_start` DOES abort generation 2 and triggers a
///    `RestForOne` restart to generation 3.
#[tokio::test]
async fn rest_for_one_caveats_stop_reason_and_stale_abort_handle() {
    with_outer_timeout("caveats_and_positive_control", async {
        let pipeline = SupervisedPipeline::spawn(PipelineConfig::new(
            RestartPolicy::Transient,
            5,
            Duration::from_secs(10),
        ))
        .await;
        pipeline.log.clear();

        let _ = pipeline.session.ask(CrashNow).await;
        let (sess_after, _) =
            poll_until_generation(&pipeline.session, 2, Duration::from_secs(5))
                .await
                .unwrap();
        let (work_after, _) =
            poll_until_generation(&pipeline.worker, 2, Duration::from_secs(5))
                .await
                .unwrap();
        assert_eq!((sess_after.generation, work_after.generation), (2, 2));

        // Caveat 1: WorkerActor::on_stop observed `Normal` instead of `SupervisorRestart`.
        let events = pipeline.log.snapshot();
        let worker_stop_reason = events.iter().find_map(|e| match e {
            LifecycleEvent::Stopped {
                stage: Stage::Worker,
                generation: 1,
                reason,
            } => Some(reason.as_str()),
            _ => None,
        });
        assert_eq!(
            worker_stop_reason,
            Some("Normal"),
            "kameo v0.22.2 reports ActorStopReason::Normal to coordinated siblings: {events:?}"
        );

        // Caveat 2: Mutate gen 2 counter to 55, then call kill() on pre-crash ActorRef.
        pipeline.session.ask(SetCounter(55)).await.unwrap();
        pipeline.session.kill();
        let after_stale_kill = pipeline.session.ask(GetGeneration).await.unwrap();
        assert_eq!(
            after_stale_kill,
            GenerationSnapshot {
                generation: 2,
                counter: 55,
                actor_id: pipeline.session.id(),
            },
            "pre-crash ActorRef::kill() targets generation 1's AbortHandle and leaves generation 2 running with counter 55"
        );
        assert_eq!(pipeline.session_gen.load(Ordering::SeqCst), 2);

        // Positive control: kill() on the generation-2 ActorRef captured in on_start DOES stop
        // generation 2 (ActorStopReason::Killed is abnormal under Transient) and restarts to gen 3.
        let gen2_ref = pipeline
            .current_session_ref()
            .expect("SessionActor::on_start should have recorded gen 2 ActorRef");
        gen2_ref.kill();

        let (sess_gen3, _) =
            poll_until_generation(&pipeline.session, 3, Duration::from_secs(5))
                .await
                .unwrap();
        let (work_gen3, _) =
            poll_until_generation(&pipeline.worker, 3, Duration::from_secs(5))
                .await
                .unwrap();
        assert_eq!(
            sess_gen3,
            GenerationSnapshot {
                generation: 3,
                counter: 0,
                actor_id: pipeline.session.id(),
            },
            "gen-2 ActorRef::kill() must abort generation 2 and restart SessionActor to gen 3 with fresh counter 0"
        );
        assert_eq!(work_gen3.generation, 3);

        eprintln!(
            "[caveats] worker_stop_reason={worker_stop_reason:?} after_stale_kill={after_stale_kill:?} after_gen2_kill=(sess_gen={}, sess_counter={}, work_gen={})",
            sess_gen3.generation, sess_gen3.counter, work_gen3.generation
        );

        pipeline.shutdown().await;
    })
    .await;
}
