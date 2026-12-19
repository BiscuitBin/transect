#![forbid(unsafe_code)]

//! Prototype c4: `ractor` gen_server semantics, supervision events, and named registry.
//!
//! Evaluates `ractor` (core crate only, without `ractor_cluster`):
//! - Erlang-style `cast` and typed `call` (RPC with timeout) via [`CacheWorker`],
//! - Named registration and lookup via `ractor::registry::where_is`,
//! - Supervision event trapping (`SupervisionEvent::ActorFailed` and
//!   `SupervisionEvent::ActorTerminated`) and automatic worker respawn via
//!   [`PoolSupervisor`].

use std::collections::BTreeMap;
use std::time::Duration;

use ractor::{Actor, ActorProcessingErr, ActorRef, RpcReplyPort, SupervisionEvent};

/// Default registered name for the supervised cache worker.
pub const PRIMARY_CACHE_NAME: &str = "primary_cache";

/// Timeout used when `PoolSupervisor` drains/stops its linked children in `post_stop`.
const CHILD_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

/// Messages accepted by [`CacheWorker`].
#[derive(Debug)]
pub enum CacheWorkerMsg {
    /// Fire-and-forget (`cast`) insert into the worker's in-memory map.
    Put(String, String),
    /// Typed request-reply (`call`) lookup in the worker's in-memory map.
    Get(String, RpcReplyPort<Option<String>>),
    /// Deliberately panics inside `Actor::handle` to exercise supervisor failure handling.
    SimulateCrash,
}

/// In-memory key-value worker actor supervised by [`PoolSupervisor`].
#[derive(Debug, Default)]
pub struct CacheWorker;

impl Actor for CacheWorker {
    type Msg = CacheWorkerMsg;
    type State = BTreeMap<String, String>;
    type Arguments = ();

    async fn pre_start(
        &self,
        _myself: ActorRef<Self::Msg>,
        _args: Self::Arguments,
    ) -> Result<Self::State, ActorProcessingErr> {
        Ok(BTreeMap::new())
    }

    async fn handle(
        &self,
        _myself: ActorRef<Self::Msg>,
        message: Self::Msg,
        state: &mut Self::State,
    ) -> Result<(), ActorProcessingErr> {
        match message {
            CacheWorkerMsg::Put(key, value) => {
                state.insert(key, value);
                Ok(())
            }
            CacheWorkerMsg::Get(key, reply) => {
                let _ = reply.send(state.get(&key).cloned());
                Ok(())
            }
            CacheWorkerMsg::SimulateCrash => {
                panic!("simulated crash in CacheWorker::handle");
            }
        }
    }
}

/// Startup arguments for [`PoolSupervisor`].
#[derive(Debug, Clone)]
pub struct PoolSupervisorArgs {
    /// Name under which the supervised [`CacheWorker`] is registered in `ractor::registry`.
    pub worker_name: String,
}

impl Default for PoolSupervisorArgs {
    fn default() -> Self {
        Self {
            worker_name: PRIMARY_CACHE_NAME.to_string(),
        }
    }
}

impl PoolSupervisorArgs {
    /// Creates arguments with a custom registered worker name (useful for parallel tests).
    pub fn with_worker_name(worker_name: impl Into<String>) -> Self {
        Self {
            worker_name: worker_name.into(),
        }
    }
}

/// Messages accepted by [`PoolSupervisor`].
#[derive(Debug)]
pub enum PoolSupervisorMsg {
    /// Typed RPC returning the number of `SupervisionEvent::ActorFailed` restarts performed.
    GetRestartCount(RpcReplyPort<usize>),
    /// Typed RPC returning the panic/error message from the most recent `ActorFailed` event.
    GetLastFailureReason(RpcReplyPort<Option<String>>),
    /// Typed RPC returning the number of `SupervisionEvent::ActorTerminated` events observed.
    GetTerminatedCount(RpcReplyPort<usize>),
}

/// Internal state of [`PoolSupervisor`].
#[derive(Debug)]
pub struct PoolSupervisorState {
    worker_name: String,
    restart_count: usize,
    terminated_count: usize,
    last_failure_reason: Option<String>,
    current_worker: Option<ActorRef<CacheWorkerMsg>>,
}

/// Supervisor actor that spawns a named [`CacheWorker`], traps its lifecycle events,
/// and automatically respawns a fresh worker under the same name on failure.
#[derive(Debug, Default)]
pub struct PoolSupervisor;

impl Actor for PoolSupervisor {
    type Msg = PoolSupervisorMsg;
    type State = PoolSupervisorState;
    type Arguments = PoolSupervisorArgs;

    async fn pre_start(
        &self,
        myself: ActorRef<Self::Msg>,
        args: Self::Arguments,
    ) -> Result<Self::State, ActorProcessingErr> {
        let (worker, _worker_handle) = Actor::spawn_linked(
            Some(args.worker_name.clone()),
            CacheWorker,
            (),
            myself.get_cell(),
        )
        .await
        .map_err(|err| -> ActorProcessingErr { Box::new(err) })?;

        Ok(PoolSupervisorState {
            worker_name: args.worker_name,
            restart_count: 0,
            terminated_count: 0,
            last_failure_reason: None,
            current_worker: Some(worker),
        })
    }

    async fn handle(
        &self,
        _myself: ActorRef<Self::Msg>,
        message: Self::Msg,
        state: &mut Self::State,
    ) -> Result<(), ActorProcessingErr> {
        match message {
            PoolSupervisorMsg::GetRestartCount(reply) => {
                let _ = reply.send(state.restart_count);
                Ok(())
            }
            PoolSupervisorMsg::GetLastFailureReason(reply) => {
                let _ = reply.send(state.last_failure_reason.clone());
                Ok(())
            }
            PoolSupervisorMsg::GetTerminatedCount(reply) => {
                let _ = reply.send(state.terminated_count);
                Ok(())
            }
        }
    }

    async fn handle_supervisor_evt(
        &self,
        myself: ActorRef<Self::Msg>,
        message: SupervisionEvent,
        state: &mut Self::State,
    ) -> Result<(), ActorProcessingErr> {
        match message {
            SupervisionEvent::ActorStarted(who) => {
                tracing::debug!(
                    actor_id = ?who.get_id(),
                    name = ?who.get_name(),
                    "supervised worker started"
                );
            }
            SupervisionEvent::ActorFailed(who, panic_reason) => {
                let reason_text = panic_reason.to_string();
                tracing::warn!(
                    actor_id = ?who.get_id(),
                    name = ?who.get_name(),
                    reason = %reason_text,
                    "supervised worker failed; respawning fresh CacheWorker"
                );

                state.last_failure_reason = Some(reason_text);

                let (replacement, _worker_handle) = Actor::spawn_linked(
                    Some(state.worker_name.clone()),
                    CacheWorker,
                    (),
                    myself.get_cell(),
                )
                .await
                .map_err(|err| -> ActorProcessingErr { Box::new(err) })?;

                state.current_worker = Some(replacement);
                state.restart_count += 1;
            }
            SupervisionEvent::ActorTerminated(who, _last_state, exit_reason) => {
                tracing::info!(
                    actor_id = ?who.get_id(),
                    name = ?who.get_name(),
                    reason = ?exit_reason,
                    "supervised worker terminated cleanly; supervisor remains alive"
                );
                state.terminated_count += 1;
                if state
                    .current_worker
                    .as_ref()
                    .is_some_and(|cur| cur.get_id() == who.get_id())
                {
                    state.current_worker = None;
                }
            }
            SupervisionEvent::ProcessGroupChanged(_) => {}
        }

        Ok(())
    }

    async fn post_stop(
        &self,
        myself: ActorRef<Self::Msg>,
        state: &mut Self::State,
    ) -> Result<(), ActorProcessingErr> {
        myself
            .stop_children_and_wait(
                Some("supervisor stopping".to_string()),
                Some(CHILD_SHUTDOWN_TIMEOUT),
            )
            .await;
        state.current_worker = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use ractor::rpc::CallResult;
    use ractor::{Actor, ActorCell, ActorId, ActorRef, ActorStatus, MessagingErr, SpawnErr};
    use tokio::sync::Mutex;

    use super::{
        CacheWorker, CacheWorkerMsg, PRIMARY_CACHE_NAME, PoolSupervisor, PoolSupervisorArgs,
        PoolSupervisorMsg,
    };

    /// Serializes any test that registers the shared literal name `"primary_cache"` in
    /// `ractor`'s process-global registry.
    static PRIMARY_CACHE_LOCK: Mutex<()> = Mutex::const_new(());

    const RPC_TIMEOUT: Duration = Duration::from_secs(2);
    const POLL_DEADLINE: Duration = Duration::from_secs(5);
    const POLL_INTERVAL: Duration = Duration::from_millis(1);

    async fn poll_until<F, Fut, T>(deadline: Duration, description: &str, mut predicate: F) -> T
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = Option<T>>,
    {
        let start = Instant::now();
        loop {
            if let Some(value) = predicate().await {
                return value;
            }
            assert!(
                start.elapsed() < deadline,
                "timed out after {:?} waiting for: {description}",
                start.elapsed()
            );
            tokio::time::sleep(POLL_INTERVAL).await;
        }
    }

    async fn get_restart_count(supervisor: &ActorRef<PoolSupervisorMsg>) -> usize {
        supervisor
            .call(PoolSupervisorMsg::GetRestartCount, Some(RPC_TIMEOUT))
            .await
            .expect("GetRestartCount RPC send should succeed")
            .expect("GetRestartCount RPC should return a reply before timeout")
    }

    async fn get_terminated_count(supervisor: &ActorRef<PoolSupervisorMsg>) -> usize {
        supervisor
            .call(PoolSupervisorMsg::GetTerminatedCount, Some(RPC_TIMEOUT))
            .await
            .expect("GetTerminatedCount RPC send should succeed")
            .expect("GetTerminatedCount RPC should return a reply before timeout")
    }

    async fn get_last_failure_reason(supervisor: &ActorRef<PoolSupervisorMsg>) -> Option<String> {
        supervisor
            .call(PoolSupervisorMsg::GetLastFailureReason, Some(RPC_TIMEOUT))
            .await
            .expect("GetLastFailureReason RPC send should succeed")
            .expect("GetLastFailureReason RPC should return a reply before timeout")
    }

    async fn cache_get(worker: &ActorRef<CacheWorkerMsg>, key: &str) -> Option<String> {
        worker
            .call(
                |reply| CacheWorkerMsg::Get(key.to_string(), reply),
                Some(RPC_TIMEOUT),
            )
            .await
            .expect("CacheWorker Get RPC send should succeed")
            .expect("CacheWorker Get RPC should return a reply before timeout")
    }

    async fn wait_until_running(cell: &ActorCell, label: &str) {
        poll_until(POLL_DEADLINE, label, || async {
            (cell.get_status() == ActorStatus::Running).then_some(())
        })
        .await;
    }

    async fn shutdown_supervisor(
        supervisor: ActorRef<PoolSupervisorMsg>,
        handle: ractor::concurrency::JoinHandle<()>,
        worker_name: &str,
    ) {
        supervisor
            .stop_and_wait(Some("test cleanup".to_string()), Some(POLL_DEADLINE))
            .await
            .expect("supervisor stop_and_wait should complete cleanly");
        handle
            .await
            .expect("supervisor join handle should finish without panic");
        assert!(
            ractor::registry::where_is(worker_name).is_none(),
            "worker '{worker_name}' should be unregistered after supervisor shutdown"
        );
    }

    #[tokio::test]
    async fn primary_cache_recovers_after_worker_panic_and_preserves_supervisor() {
        let _guard = PRIMARY_CACHE_LOCK.lock().await;
        assert!(
            ractor::registry::where_is(PRIMARY_CACHE_NAME).is_none(),
            "primary_cache should not be registered before supervisor starts"
        );

        // 1. Start PoolSupervisor (spawns and links "primary_cache" during pre_start).
        let (supervisor, supervisor_handle) =
            Actor::spawn(None, PoolSupervisor, PoolSupervisorArgs::default())
                .await
                .expect("PoolSupervisor should start cleanly");
        let supervisor_id_before: ActorId = supervisor.get_id();
        wait_until_running(&supervisor.get_cell(), "PoolSupervisor to reach Running").await;
        assert!(!supervisor_handle.is_finished());
        assert_eq!(get_restart_count(&supervisor).await, 0);

        // 2. Look up "primary_cache" via ractor::registry::where_is, Put("k", "v"),
        //    and assert call for Get("k") with timeout returns Some("v").
        let worker_cell_before = ractor::registry::where_is(PRIMARY_CACHE_NAME)
            .expect("primary_cache must be registered in ractor::registry");
        let worker_id_before = worker_cell_before.get_id();
        wait_until_running(&worker_cell_before, "initial primary_cache to reach Running").await;
        assert_eq!(
            worker_cell_before
                .try_get_supervisor()
                .map(|sup| sup.get_id()),
            Some(supervisor_id_before),
            "initial worker must be supervised by PoolSupervisor"
        );

        let worker_before: ActorRef<CacheWorkerMsg> = worker_cell_before.clone().into();
        worker_before
            .cast(CacheWorkerMsg::Put("k".to_string(), "v".to_string()))
            .expect("Put cast should succeed");
        let value_before = cache_get(&worker_before, "k").await;
        assert_eq!(value_before, Some("v".to_string()));

        // 3. Send SimulateCrash to "primary_cache" (real panic inside handle).
        let crash_sent_at = Instant::now();
        worker_before
            .cast(CacheWorkerMsg::SimulateCrash)
            .expect("SimulateCrash cast should succeed");

        // 4. Poll with a deadline until PoolSupervisor reports restart_count >= 1
        //    AND "primary_cache" is re-registered as a distinct live actor.
        let (restart_count, worker_cell_after) = poll_until(
            POLL_DEADLINE,
            "PoolSupervisor restart_count == 1 and primary_cache re-registered",
            || async {
                let restarts = get_restart_count(&supervisor).await;
                if restarts < 1 {
                    return None;
                }
                let cell = ractor::registry::where_is(PRIMARY_CACHE_NAME)?;
                if cell.get_id() == worker_id_before || cell.get_status() != ActorStatus::Running {
                    return None;
                }
                Some((restarts, cell))
            },
        )
        .await;
        let recovery_elapsed = crash_sent_at.elapsed();

        assert_eq!(
            restart_count, 1,
            "restart_count must be exactly 1 after a single crash"
        );
        assert_ne!(
            worker_cell_after.get_id(),
            worker_id_before,
            "respawned worker must have a fresh ActorId"
        );

        let failure_reason = get_last_failure_reason(&supervisor)
            .await
            .expect("supervisor should record panic reason");
        assert!(
            failure_reason.contains("simulated crash in CacheWorker::handle"),
            "unexpected panic reason captured by supervisor: {failure_reason}"
        );

        // 5. Look up "primary_cache" again via ractor::registry::where_is and assert
        //    Get("k") returns None (clean respawned state) while PoolSupervisor
        //    remained the exact same live actor throughout.
        let looked_up_after = ractor::registry::where_is(PRIMARY_CACHE_NAME)
            .expect("primary_cache must remain registered after recovery");
        assert_eq!(looked_up_after.get_id(), worker_cell_after.get_id());
        let worker_after: ActorRef<CacheWorkerMsg> = looked_up_after.clone().into();

        let value_after = cache_get(&worker_after, "k").await;
        assert_eq!(
            value_after, None,
            "respawned CacheWorker must start with clean state"
        );

        // Confirm normal RPC/cast traffic resumes on the respawned actor.
        worker_after
            .cast(CacheWorkerMsg::Put("k2".to_string(), "v2".to_string()))
            .expect("Put on respawned worker should succeed");
        assert_eq!(cache_get(&worker_after, "k2").await, Some("v2".to_string()));
        assert_eq!(cache_get(&worker_after, "k").await, None);

        // Prove PoolSupervisor is the exact same live actor before and after.
        assert_eq!(supervisor.get_id(), supervisor_id_before);
        assert_eq!(supervisor.get_status(), ActorStatus::Running);
        assert!(!supervisor_handle.is_finished());
        assert_eq!(
            looked_up_after.try_get_supervisor().map(|sup| sup.get_id()),
            Some(supervisor_id_before),
            "respawned worker must be linked to the original PoolSupervisor"
        );
        let children = supervisor.get_children();
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].get_id(), worker_cell_after.get_id());
        assert_eq!(get_restart_count(&supervisor).await, 1);

        // Confirm the old crashed ActorRef is stopped and rejects new messages.
        poll_until(POLL_DEADLINE, "old worker to reach Stopped", || async {
            (worker_cell_before.get_status() == ActorStatus::Stopped).then_some(())
        })
        .await;
        assert!(matches!(
            worker_before.cast(CacheWorkerMsg::Put("stale".into(), "x".into())),
            Err(MessagingErr::SendErr(_))
        ));

        println!(
            "[c4 measurement] primary_cache crash-to-recovery latency: {:?}",
            recovery_elapsed
        );

        shutdown_supervisor(supervisor, supervisor_handle, PRIMARY_CACHE_NAME).await;
    }

    #[tokio::test]
    async fn supervisor_traps_actor_terminated_without_crashing() {
        let worker_name = "c4_test_actor_terminated";
        let (supervisor, supervisor_handle) = Actor::spawn(
            None,
            PoolSupervisor,
            PoolSupervisorArgs::with_worker_name(worker_name),
        )
        .await
        .expect("supervisor should start");
        let supervisor_id = supervisor.get_id();
        wait_until_running(&supervisor.get_cell(), "supervisor Running").await;

        let worker_cell =
            ractor::registry::where_is(worker_name).expect("worker should be registered");
        wait_until_running(&worker_cell, "worker Running").await;

        // Gracefully stop the worker (triggers SupervisionEvent::ActorTerminated).
        worker_cell.stop(Some("graceful test stop".to_string()));

        let terminated = poll_until(
            POLL_DEADLINE,
            "supervisor to observe ActorTerminated",
            || async {
                let count = get_terminated_count(&supervisor).await;
                (count >= 1).then_some(count)
            },
        )
        .await;
        assert_eq!(terminated, 1);
        assert_eq!(get_restart_count(&supervisor).await, 0);
        assert!(
            ractor::registry::where_is(worker_name).is_none(),
            "cleanly stopped worker should be unregistered"
        );

        // Supervisor trapped ActorTerminated instead of executing default self-stop.
        assert_eq!(supervisor.get_id(), supervisor_id);
        assert_eq!(supervisor.get_status(), ActorStatus::Running);
        assert!(!supervisor_handle.is_finished());

        shutdown_supervisor(supervisor, supervisor_handle, worker_name).await;
    }

    #[tokio::test]
    async fn supervisor_handles_repeated_consecutive_crashes() {
        let worker_name = "c4_test_repeated_crashes";
        let (supervisor, supervisor_handle) = Actor::spawn(
            None,
            PoolSupervisor,
            PoolSupervisorArgs::with_worker_name(worker_name),
        )
        .await
        .expect("supervisor should start");
        let supervisor_id = supervisor.get_id();
        wait_until_running(&supervisor.get_cell(), "supervisor Running").await;

        let mut seen_ids = Vec::new();
        let mut latencies = Vec::new();

        let initial_cell =
            ractor::registry::where_is(worker_name).expect("initial worker registered");
        wait_until_running(&initial_cell, "initial worker Running").await;
        seen_ids.push(initial_cell.get_id());

        for expected_restarts in 1..=5 {
            let current_cell =
                ractor::registry::where_is(worker_name).expect("current worker registered");
            let current_id = current_cell.get_id();
            let current_ref: ActorRef<CacheWorkerMsg> = current_cell.into();

            current_ref
                .cast(CacheWorkerMsg::Put(
                    "round".to_string(),
                    expected_restarts.to_string(),
                ))
                .expect("Put should succeed");
            assert_eq!(
                cache_get(&current_ref, "round").await,
                Some(expected_restarts.to_string())
            );

            let sent = Instant::now();
            current_ref
                .cast(CacheWorkerMsg::SimulateCrash)
                .expect("SimulateCrash should succeed");

            let next_cell = poll_until(
                POLL_DEADLINE,
                "supervisor restart and fresh worker registration",
                || async {
                    if get_restart_count(&supervisor).await < expected_restarts {
                        return None;
                    }
                    let cell = ractor::registry::where_is(worker_name)?;
                    if cell.get_id() == current_id || cell.get_status() != ActorStatus::Running {
                        return None;
                    }
                    Some(cell)
                },
            )
            .await;
            latencies.push(sent.elapsed());

            assert_eq!(get_restart_count(&supervisor).await, expected_restarts);
            assert!(
                !seen_ids.contains(&next_cell.get_id()),
                "each respawn must allocate a distinct ActorId"
            );
            seen_ids.push(next_cell.get_id());

            let next_ref: ActorRef<CacheWorkerMsg> = next_cell.into();
            assert_eq!(cache_get(&next_ref, "round").await, None);
        }

        assert_eq!(supervisor.get_id(), supervisor_id);
        assert_eq!(supervisor.get_status(), ActorStatus::Running);
        assert!(!supervisor_handle.is_finished());

        println!(
            "[c4 measurement] 5 consecutive crash-to-recovery latencies: {:?}",
            latencies
        );

        shutdown_supervisor(supervisor, supervisor_handle, worker_name).await;
    }

    #[tokio::test]
    async fn where_is_wrong_message_type_returns_invalid_actor_type_without_crashing_worker() {
        let worker_name = "c4_test_wrong_msg_type";
        let (supervisor, supervisor_handle) = Actor::spawn(
            None,
            PoolSupervisor,
            PoolSupervisorArgs::with_worker_name(worker_name),
        )
        .await
        .expect("supervisor should start");

        let raw_cell = ractor::registry::where_is(worker_name).expect("worker registered");
        wait_until_running(&raw_cell, "worker Running").await;

        // `From<ActorCell>` is unchecked at conversion time; type mismatch is caught on send.
        let mistyped_ref: ActorRef<String> = raw_cell.clone().into();
        let send_result = mistyped_ref.cast("wrong type".to_string());
        assert!(
            matches!(send_result, Err(MessagingErr::InvalidActorType)),
            "expected MessagingErr::InvalidActorType, got {send_result:?}"
        );

        // Worker must remain healthy and un-restarted.
        let typed_ref: ActorRef<CacheWorkerMsg> = raw_cell.into();
        typed_ref
            .cast(CacheWorkerMsg::Put("ok".into(), "still_alive".into()))
            .expect("valid cast should succeed after rejected mistyped cast");
        assert_eq!(
            cache_get(&typed_ref, "ok").await,
            Some("still_alive".to_string())
        );
        assert_eq!(get_restart_count(&supervisor).await, 0);

        shutdown_supervisor(supervisor, supervisor_handle, worker_name).await;
    }

    #[tokio::test]
    async fn queued_rpc_behind_crash_fails_fast_with_sender_error() {
        let worker_name = "c4_test_inflight_rpc_crash";
        let (supervisor, supervisor_handle) = Actor::spawn(
            None,
            PoolSupervisor,
            PoolSupervisorArgs::with_worker_name(worker_name),
        )
        .await
        .expect("supervisor should start");

        let cell_before = ractor::registry::where_is(worker_name).expect("worker registered");
        let id_before = cell_before.get_id();
        wait_until_running(&cell_before, "worker Running").await;
        let worker_before: ActorRef<CacheWorkerMsg> = cell_before.into();

        // Queue a crash immediately followed by an RPC call with a 2s timeout.
        worker_before
            .cast(CacheWorkerMsg::SimulateCrash)
            .expect("SimulateCrash cast should succeed");
        let started = Instant::now();
        let call_outcome = worker_before
            .call(
                |reply| CacheWorkerMsg::Get("k".to_string(), reply),
                Some(RPC_TIMEOUT),
            )
            .await;
        let elapsed = started.elapsed();

        // Either the worker already transitioned to Stopping (SendErr) or the queued message
        // was flushed when ActorPortSet dropped (CallResult::SenderError). Neither should
        // hang until the 2s RPC timeout.
        match call_outcome {
            Ok(CallResult::SenderError) | Err(MessagingErr::SendErr(_)) => {}
            other => panic!("expected SenderError or SendErr on crashing worker, got {other:?}"),
        }
        assert!(
            elapsed < Duration::from_secs(1),
            "RPC to crashing actor should fail fast instead of hitting timeout (took {elapsed:?})"
        );

        // Wait for recovery before teardown.
        poll_until(POLL_DEADLINE, "worker recovery", || async {
            if get_restart_count(&supervisor).await < 1 {
                return None;
            }
            let cell = ractor::registry::where_is(worker_name)?;
            (cell.get_id() != id_before && cell.get_status() == ActorStatus::Running).then_some(())
        })
        .await;

        shutdown_supervisor(supervisor, supervisor_handle, worker_name).await;
    }

    #[tokio::test]
    async fn duplicate_registered_name_is_rejected_globally() {
        let worker_name = "c4_test_duplicate_name";
        let (supervisor, supervisor_handle) = Actor::spawn(
            None,
            PoolSupervisor,
            PoolSupervisorArgs::with_worker_name(worker_name),
        )
        .await
        .expect("first supervisor should start");

        let duplicate = Actor::spawn(Some(worker_name.to_string()), CacheWorker, ()).await;
        match duplicate {
            Err(SpawnErr::ActorAlreadyRegistered(name)) => {
                assert_eq!(name, worker_name);
            }
            other => panic!("expected SpawnErr::ActorAlreadyRegistered, got {other:?}"),
        }

        shutdown_supervisor(supervisor, supervisor_handle, worker_name).await;
    }

    #[tokio::test]
    async fn worker_kill_emits_actor_terminated_not_actor_failed() {
        let worker_name = "c4_test_kill_event";
        let (supervisor, supervisor_handle) = Actor::spawn(
            None,
            PoolSupervisor,
            PoolSupervisorArgs::with_worker_name(worker_name),
        )
        .await
        .expect("supervisor should start");
        let supervisor_id = supervisor.get_id();
        wait_until_running(&supervisor.get_cell(), "supervisor Running").await;

        let worker_cell = ractor::registry::where_is(worker_name).expect("worker registered");
        wait_until_running(&worker_cell, "worker Running").await;

        // `Signal::Kill` maps to `ActorErr::Cancelled` -> `SupervisionEvent::ActorTerminated`
        // (with reason `Some("killed")` and no `BoxedState`), NOT `ActorFailed`.
        worker_cell.kill();

        let terminated = poll_until(
            POLL_DEADLINE,
            "supervisor to observe ActorTerminated after kill()",
            || async {
                let count = get_terminated_count(&supervisor).await;
                (count >= 1).then_some(count)
            },
        )
        .await;

        assert_eq!(terminated, 1);
        assert_eq!(get_restart_count(&supervisor).await, 0);
        assert!(ractor::registry::where_is(worker_name).is_none());
        assert_eq!(supervisor.get_id(), supervisor_id);
        assert_eq!(supervisor.get_status(), ActorStatus::Running);
        assert!(!supervisor_handle.is_finished());

        shutdown_supervisor(supervisor, supervisor_handle, worker_name).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn multi_thread_runtime_crash_recovery_without_registry_race() {
        let worker_name = "c4_test_multithread_recovery";
        let (supervisor, supervisor_handle) = Actor::spawn(
            None,
            PoolSupervisor,
            PoolSupervisorArgs::with_worker_name(worker_name),
        )
        .await
        .expect("supervisor should start on multi_thread runtime");
        let supervisor_id = supervisor.get_id();
        wait_until_running(&supervisor.get_cell(), "supervisor Running").await;

        let mut latencies = Vec::with_capacity(10);

        for expected_restarts in 1..=10 {
            let current_cell =
                ractor::registry::where_is(worker_name).expect("worker should be registered");
            let current_id = current_cell.get_id();
            wait_until_running(&current_cell, "current worker Running").await;
            let worker_ref: ActorRef<CacheWorkerMsg> = current_cell.into();

            worker_ref
                .cast(CacheWorkerMsg::Put(
                    "iter".to_string(),
                    expected_restarts.to_string(),
                ))
                .expect("Put should succeed");
            assert_eq!(
                cache_get(&worker_ref, "iter").await,
                Some(expected_restarts.to_string())
            );

            let sent = Instant::now();
            worker_ref
                .cast(CacheWorkerMsg::SimulateCrash)
                .expect("SimulateCrash should succeed");

            let next_cell = poll_until(
                POLL_DEADLINE,
                "multi_thread crash recovery",
                || async {
                    if get_restart_count(&supervisor).await < expected_restarts {
                        return None;
                    }
                    let cell = ractor::registry::where_is(worker_name)?;
                    if cell.get_id() == current_id || cell.get_status() != ActorStatus::Running {
                        return None;
                    }
                    Some(cell)
                },
            )
            .await;
            latencies.push(sent.elapsed());

            assert_eq!(get_restart_count(&supervisor).await, expected_restarts);
            let next_ref: ActorRef<CacheWorkerMsg> = next_cell.into();
            assert_eq!(cache_get(&next_ref, "iter").await, None);
        }

        assert_eq!(supervisor.get_id(), supervisor_id);
        assert_eq!(supervisor.get_status(), ActorStatus::Running);
        assert!(!supervisor_handle.is_finished());

        println!(
            "[c4 measurement] multi_thread (4 workers) 10x crash-to-recovery latencies: {:?}",
            latencies
        );

        shutdown_supervisor(supervisor, supervisor_handle, worker_name).await;
    }
}
