use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use c3_kameo_rest_for_one::{
    CrashNow, GenerationSnapshot, GetGeneration, GetToken, LifecycleEvent, ReadUpstreamToken,
    SetCounter, SetToken, Stage, StartupOverlapProbe, SupervisedPipeline,
};
use kameo::actor::{Actor, ActorRef};
use kameo::error::SendError;
use kameo::message::Message;
use kameo::supervision::RestartPolicy;
use tokio::sync::Notify;

/// Polls `actor.ask(GetGeneration)` until `generation >= target_gen` or `timeout` elapses.
///
/// Tracks transient `SendError` variants observed while the actor is restarting.
async fn poll_until_generation<A>(
    actor: &ActorRef<A>,
    target_gen: u32,
    timeout: Duration,
) -> (GenerationSnapshot, Vec<String>)
where
    A: Actor + Message<GetGeneration, Reply = GenerationSnapshot>,
{
    let deadline = Instant::now() + timeout;
    let mut transient_errors = Vec::new();

    loop {
        match actor.ask(GetGeneration).await {
            Ok(snap) if snap.generation >= target_gen => return (snap, transient_errors),
            Ok(_) => {}
            Err(err) => {
                transient_errors.push(format!("{err:?}"));
            }
        }

        assert!(
            Instant::now() < deadline,
            "timed out after {timeout:?} waiting for {} to reach generation {target_gen}; transient errors: {transient_errors:?}",
            <A as Actor>::name()
        );
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

#[tokio::test]
async fn rest_for_one_session_crash_restarts_session_and_worker_preserving_connection() {
    let pipeline =
        SupervisedPipeline::spawn(RestartPolicy::Permanent, 5, Duration::from_secs(10), None).await;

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

    // 3. Send CrashNow to SessionActor and wait via polling with timeout (not bare sleep).
    let crash_start = Instant::now();
    pipeline.session.tell(CrashNow).await.unwrap();

    let (sess_after, sess_errs) =
        poll_until_generation(&pipeline.session, 2, Duration::from_secs(5)).await;
    let (work_after, work_errs) =
        poll_until_generation(&pipeline.worker, 2, Duration::from_secs(5)).await;
    let recovery_elapsed = crash_start.elapsed();

    let conn_after = pipeline.connection.ask(GetGeneration).await.unwrap();
    let conn_token_after = pipeline.connection.ask(GetToken).await.unwrap();

    // 4. Assert post-crash invariants.
    assert_eq!(
        conn_after,
        GenerationSnapshot {
            generation: 1,
            counter: 7,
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
        },
        "SessionActor must restart at generation 2 with fresh state (not 42)"
    );
    assert_eq!(
        work_after,
        GenerationSnapshot {
            generation: 2,
            counter: 0,
        },
        "WorkerActor must also restart at generation 2 with fresh state (not 99)"
    );

    // Pre-crash ActorRefs still reach all restarted actors with unchanged ActorIds.
    assert_eq!(pipeline.connection.id(), conn_id_before);
    assert_eq!(pipeline.session.id(), session_id_before);
    assert_eq!(pipeline.worker.id(), worker_id_before);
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
}

async fn assert_rest_for_one_overlaps_session_and_worker_startup(label: &str) {
    let worker_started = Arc::new(Notify::new());
    let worker_finished_before_session = Arc::new(AtomicBool::new(false));
    let probe = StartupOverlapProbe {
        worker_started,
        worker_finished_before_session: Arc::clone(&worker_finished_before_session),
        wait_timeout: Duration::from_secs(2),
    };

    let pipeline = SupervisedPipeline::spawn(
        RestartPolicy::Permanent,
        5,
        Duration::from_secs(10),
        Some(probe),
    )
    .await;

    pipeline.log.clear();

    // Trigger SessionActor crash via ask (proving panic also surfaces as ActorStopped to ask callers).
    let crash_res = pipeline.session.ask(CrashNow).await;
    assert!(
        matches!(crash_res, Err(SendError::ActorStopped)),
        "expected ask(CrashNow) to return Err(SendError::ActorStopped), got {crash_res:?}"
    );

    let (sess_after, _) =
        poll_until_generation(&pipeline.session, 2, Duration::from_secs(5)).await;
    let (work_after, _) =
        poll_until_generation(&pipeline.worker, 2, Duration::from_secs(5)).await;
    assert_eq!((sess_after.generation, work_after.generation), (2, 2));

    assert!(
        worker_finished_before_session.load(Ordering::SeqCst),
        "expected WorkerActor::on_start to run and notify while SessionActor::on_start was still blocked"
    );

    let events = pipeline.log.snapshot();
    let worker_done_pos = events
        .iter()
        .position(|e| {
            *e == LifecycleEvent::StartCompleted {
                stage: Stage::Worker,
                generation: 2,
            }
        })
        .expect("Worker gen 2 StartCompleted event missing");
    let session_done_pos = events
        .iter()
        .position(|e| {
            *e == LifecycleEvent::StartCompleted {
                stage: Stage::Session,
                generation: 2,
            }
        })
        .expect("Session gen 2 StartCompleted event missing");

    assert!(
        worker_done_pos < session_done_pos,
        "WorkerActor::on_start completed (idx {worker_done_pos}) before SessionActor::on_start completed (idx {session_done_pos}): {events:?}"
    );

    eprintln!("[{label}] post_crash_events={events:?}");

    pipeline.shutdown().await;
}

/// Deterministic falsification of kameo's startup ordering during `RestForOne` recovery
/// on a single-threaded Tokio runtime (`current_thread`).
///
/// In `kameo v0.22.2` (`src/actor/kind.rs:258-265` and `src/supervision.rs:706-713`),
/// `handle_link_died` iterates `pending_mailboxes: HashMap<ActorId, BoxMailboxReceiver>`
/// and calls `(spec.factory)(rx).await`, which calls `tokio::spawn` and returns immediately
/// without awaiting `on_start` completion. As a result, `WorkerActor::on_start` runs
/// concurrently with (and can finish before) `SessionActor::on_start`.
#[tokio::test]
async fn rest_for_one_does_not_serialize_restart_order() {
    assert_rest_for_one_overlaps_session_and_worker_startup("overlap_probe_current_thread").await;
}

/// Same deterministic falsification on a multi-threaded Tokio runtime (`multi_thread`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rest_for_one_does_not_serialize_restart_order_multi_thread() {
    assert_rest_for_one_overlaps_session_and_worker_startup("overlap_probe_multi_thread").await;
}

/// Empirical proof that even with trivial synchronous `on_start` hooks (no awaits/yields),
/// `kameo v0.22.2`'s `HashMap<ActorId, BoxMailboxReceiver>` in `CoordinationState::Coordinating`
/// (`src/actor/kind.rs:38, 261, 330`) causes `WorkerActor::on_start` to be entered before
/// `SessionActor::on_start` in a substantial fraction of restarts.
#[tokio::test]
async fn rest_for_one_hashmap_causes_out_of_order_start_entry() {
    const TRIALS: u32 = 40;
    let pipeline = SupervisedPipeline::spawn(
        RestartPolicy::Permanent,
        TRIALS + 10,
        Duration::from_secs(60),
        None,
    )
    .await;

    let mut session_first: u32 = 0;
    let mut worker_first: u32 = 0;

    for trial in 0..TRIALS {
        let target_gen = trial + 2;
        pipeline.log.clear();

        let _ = pipeline.session.ask(CrashNow).await;
        let (sess_snap, _) =
            poll_until_generation(&pipeline.session, target_gen, Duration::from_secs(5)).await;
        let (work_snap, _) =
            poll_until_generation(&pipeline.worker, target_gen, Duration::from_secs(5)).await;
        assert_eq!((sess_snap.generation, work_snap.generation), (target_gen, target_gen));

        let events = pipeline.log.snapshot();
        let first_entered = events
            .iter()
            .find_map(|e| match e {
                LifecycleEvent::StartEntered { stage, generation } if *generation == target_gen => {
                    Some(*stage)
                }
                _ => None,
            })
            .expect("missing StartEntered event for restarted generation");

        match first_entered {
            Stage::Session => session_first += 1,
            Stage::Worker => worker_first += 1,
            Stage::Connection => panic!("ConnectionActor unexpectedly restarted on trial {trial}"),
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

    // Because `pending_mailboxes` is a fresh `HashMap::new()` per crash, probability of 40/40
    // in-order entries is ~2^-40 (~9e-13).
    assert!(
        worker_first > 0,
        "expected out-of-order Worker-before-Session start entries across {TRIALS} trials, got session_first={session_first}, worker_first={worker_first}"
    );

    pipeline.shutdown().await;
}

/// Verifies the other two `RestForOne` boundary positions:
/// - Crashing `WorkerActor` (last child) restarts only `WorkerActor`.
/// - Crashing `ConnectionActor` (first child) restarts all three and wipes `"conn-alpha"`
///   (confirming the token lives in owned actor state, not a shared `Arc`).
#[tokio::test]
async fn rest_for_one_boundary_cases_first_and_last_child() {
    let pipeline =
        SupervisedPipeline::spawn(RestartPolicy::Permanent, 5, Duration::from_secs(10), None).await;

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
        poll_until_generation(&pipeline.worker, 2, Duration::from_secs(5)).await;
    assert_eq!(
        work_after_last,
        GenerationSnapshot {
            generation: 2,
            counter: 0,
        }
    );
    assert_eq!(
        pipeline.session.ask(GetGeneration).await.unwrap(),
        GenerationSnapshot {
            generation: 1,
            counter: 42,
        }
    );
    assert_eq!(
        pipeline.connection.ask(GetGeneration).await.unwrap(),
        GenerationSnapshot {
            generation: 1,
            counter: 7,
        }
    );
    assert_eq!(
        pipeline.connection.ask(GetToken).await.unwrap(),
        Some("conn-alpha".to_owned())
    );

    // Re-mutate Worker before crashing first child (ConnectionActor).
    pipeline.worker.ask(SetCounter(123)).await.unwrap();

    // Crash first child (ConnectionActor): all three restart and owned state resets.
    let _ = pipeline.connection.ask(CrashNow).await;
    let (conn_after_first, _) =
        poll_until_generation(&pipeline.connection, 2, Duration::from_secs(5)).await;
    let (sess_after_first, _) =
        poll_until_generation(&pipeline.session, 2, Duration::from_secs(5)).await;
    let (work_after_first, _) =
        poll_until_generation(&pipeline.worker, 3, Duration::from_secs(5)).await;

    assert_eq!(
        conn_after_first,
        GenerationSnapshot {
            generation: 2,
            counter: 0,
        }
    );
    assert_eq!(
        pipeline.connection.ask(GetToken).await.unwrap(),
        None,
        "ConnectionActor token must reset to None on restart (falsifies shared-Arc storage)"
    );
    assert_eq!(
        sess_after_first,
        GenerationSnapshot {
            generation: 2,
            counter: 0,
        }
    );
    assert_eq!(
        work_after_first,
        GenerationSnapshot {
            generation: 3,
            counter: 0,
        }
    );

    pipeline.shutdown().await;
}

/// Verifies two lifecycle caveats discovered in `kameo v0.22.2` source:
/// 1. Coordinated sibling shutdown (`Signal::SupervisorRestart` in `src/actor/spawn.rs:554-558`)
///    invokes `handle_stop()`, which reports `ActorStopReason::Normal` (not `SupervisorRestart`)
///    to `WorkerActor::on_stop`.
/// 2. Pre-crash `ActorRef::kill()` aborts generation 1's `AbortHandle` and does NOT abort
///    restarted generation 2 (whose fresh `AbortHandle` was created in `PreparedActor::new_with`).
#[tokio::test]
async fn rest_for_one_caveats_stop_reason_and_stale_abort_handle() {
    let pipeline =
        SupervisedPipeline::spawn(RestartPolicy::Transient, 5, Duration::from_secs(10), None).await;
    pipeline.log.clear();

    let _ = pipeline.session.ask(CrashNow).await;
    let (sess_after, _) =
        poll_until_generation(&pipeline.session, 2, Duration::from_secs(5)).await;
    let (work_after, _) =
        poll_until_generation(&pipeline.worker, 2, Duration::from_secs(5)).await;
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

    // Caveat 2: Calling kill() on the pre-crash ActorRef does NOT kill generation 2.
    pipeline.session.kill();
    // Send a round-trip message to verify generation 2 is still alive and answering.
    let after_stale_kill = pipeline.session.ask(GetGeneration).await.unwrap();
    assert_eq!(
        after_stale_kill.generation, 2,
        "pre-crash ActorRef::kill() targets generation 1's AbortHandle and leaves generation 2 running"
    );

    eprintln!(
        "[caveats] worker_stop_reason={worker_stop_reason:?} session_gen_after_stale_kill={}",
        after_stale_kill.generation
    );

    pipeline.shutdown().await;
}
