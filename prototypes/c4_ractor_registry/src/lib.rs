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

use ractor::{Actor, ActorId, ActorProcessingErr, ActorRef, RpcReplyPort, SupervisionEvent};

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
    #[cfg(test)]
    respawn_gate: Option<std::sync::Arc<tokio::sync::Notify>>,
    #[cfg(test)]
    post_stop_ran: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

impl Default for PoolSupervisorArgs {
    fn default() -> Self {
        Self {
            worker_name: PRIMARY_CACHE_NAME.to_string(),
            #[cfg(test)]
            respawn_gate: None,
            #[cfg(test)]
            post_stop_ran: None,
        }
    }
}

impl PoolSupervisorArgs {
    /// Creates arguments with a custom registered worker name (useful for parallel tests).
    pub fn with_worker_name(worker_name: impl Into<String>) -> Self {
        Self {
            worker_name: worker_name.into(),
            #[cfg(test)]
            respawn_gate: None,
            #[cfg(test)]
            post_stop_ran: None,
        }
    }

    #[cfg(test)]
    fn with_test_hooks(
        worker_name: impl Into<String>,
        respawn_gate: Option<std::sync::Arc<tokio::sync::Notify>>,
        post_stop_ran: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    ) -> Self {
        Self {
            worker_name: worker_name.into(),
            respawn_gate,
            post_stop_ran,
        }
    }
}

/// Payload details captured from a [`SupervisionEvent::ActorTerminated`] event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminationRecord {
    /// Actor ID of the terminated child.
    pub actor_id: ActorId,
    /// Whether `SupervisionEvent::ActorTerminated` carried `Some(BoxedState)`.
    pub has_boxed_state: bool,
    /// State extracted from `BoxedState::take::<BTreeMap<String, String>>()`, if present and matching.
    pub recovered_state: Option<BTreeMap<String, String>>,
    /// Exit reason carried by `SupervisionEvent::ActorTerminated`.
    pub exit_reason: Option<String>,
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
    /// Typed RPC returning payload details of the most recent `ActorTerminated` event.
    GetLastTermination(RpcReplyPort<Option<TerminationRecord>>),
}

/// Internal state of [`PoolSupervisor`].
#[derive(Debug)]
pub struct PoolSupervisorState {
    worker_name: String,
    restart_count: usize,
    terminated_count: usize,
    last_failure_reason: Option<String>,
    last_termination: Option<TerminationRecord>,
    current_worker: Option<ActorRef<CacheWorkerMsg>>,
    #[cfg(test)]
    respawn_gate: Option<std::sync::Arc<tokio::sync::Notify>>,
    #[cfg(test)]
    post_stop_ran: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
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
            last_termination: None,
            current_worker: Some(worker),
            #[cfg(test)]
            respawn_gate: args.respawn_gate,
            #[cfg(test)]
            post_stop_ran: args.post_stop_ran,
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
            PoolSupervisorMsg::GetLastTermination(reply) => {
                let _ = reply.send(state.last_termination.clone());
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
                let is_current_worker = state
                    .current_worker
                    .as_ref()
                    .is_some_and(|cur| cur.get_id() == who.get_id());
                if !is_current_worker {
                    tracing::warn!(
                        actor_id = ?who.get_id(),
                        name = ?who.get_name(),
                        reason = %reason_text,
                        "ignoring ActorFailed from non-current linked child"
                    );
                    return Ok(());
                }

                tracing::warn!(
                    actor_id = ?who.get_id(),
                    name = ?who.get_name(),
                    reason = %reason_text,
                    "supervised worker failed; respawning fresh CacheWorker"
                );

                state.last_failure_reason = Some(reason_text);

                #[cfg(test)]
                if let Some(gate) = &state.respawn_gate {
                    gate.notified().await;
                }

                // Propagate spawn errors (e.g. competing registration) so the escalation
                // behavior in ractor can be observed directly.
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
            SupervisionEvent::ActorTerminated(who, mut last_state, exit_reason) => {
                let has_boxed_state = last_state.is_some();
                let recovered_state = last_state
                    .as_mut()
                    .and_then(|boxed| boxed.take::<BTreeMap<String, String>>().ok());

                tracing::info!(
                    actor_id = ?who.get_id(),
                    name = ?who.get_name(),
                    has_boxed_state,
                    reason = ?exit_reason,
                    "supervised worker terminated; supervisor remains alive"
                );
                state.terminated_count += 1;
                state.last_termination = Some(TerminationRecord {
                    actor_id: who.get_id(),
                    has_boxed_state,
                    recovered_state,
                    exit_reason,
                });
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
        #[cfg(test)]
        if let Some(flag) = &state.post_stop_ran {
            flag.store(true, std::sync::atomic::Ordering::Release);
        }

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

/// Negative-control supervisor that spawns a named [`CacheWorker`] but does **not**
/// override `Actor::handle_supervisor_evt`, inheriting `ractor`'s default self-stop behavior.
#[derive(Debug, Default)]
pub struct DefaultSupervisor;

impl Actor for DefaultSupervisor {
    type Msg = ();
    type State = ();
    type Arguments = String;

    async fn pre_start(
        &self,
        myself: ActorRef<Self::Msg>,
        worker_name: Self::Arguments,
    ) -> Result<Self::State, ActorProcessingErr> {
        let (_worker, _worker_handle) =
            Actor::spawn_linked(Some(worker_name), CacheWorker, (), myself.get_cell())
                .await
                .map_err(|err| -> ActorProcessingErr { Box::new(err) })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use ractor::rpc::CallResult;
    use ractor::{
        Actor, ActorCell, ActorId, ActorProcessingErr, ActorRef, ActorStatus, MessagingErr,
        SpawnErr, SupervisionEvent,
    };
    use tokio::sync::{Mutex, Notify};

    use super::{
        CacheWorker, CacheWorkerMsg, DefaultSupervisor, PRIMARY_CACHE_NAME, PoolSupervisor,
        PoolSupervisorArgs, PoolSupervisorMsg, TerminationRecord,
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
        match tokio::time::timeout(deadline, async {
            loop {
                if let Some(value) = predicate().await {
                    let elapsed = start.elapsed();
                    assert!(
                        elapsed <= deadline,
                        "predicate succeeded late after {elapsed:?} (deadline {deadline:?}) waiting for: {description}"
                    );
                    return value;
                }
                let elapsed = start.elapsed();
                assert!(
                    elapsed < deadline,
                    "timed out after {elapsed:?} (deadline {deadline:?}) waiting for: {description}"
                );
                tokio::time::sleep(POLL_INTERVAL).await;
            }
        })
        .await
        {
            Ok(value) => {
                let elapsed = start.elapsed();
                assert!(
                    elapsed <= deadline,
                    "predicate succeeded late after {elapsed:?} (deadline {deadline:?}) waiting for: {description}"
                );
                value
            }
            Err(_) => panic!(
                "timed out after {:?} (deadline {:?}) waiting for: {description}",
                start.elapsed(),
                deadline
            ),
        }
    }

    async fn poll_until_yielding<F, Fut, T>(
        deadline: Duration,
        description: &str,
        mut predicate: F,
    ) -> T
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = Option<T>>,
    {
        let start = Instant::now();
        match tokio::time::timeout(deadline, async {
            loop {
                if let Some(value) = predicate().await {
                    let elapsed = start.elapsed();
                    assert!(
                        elapsed <= deadline,
                        "predicate succeeded late after {elapsed:?} (deadline {deadline:?}) waiting for: {description}"
                    );
                    return value;
                }
                let elapsed = start.elapsed();
                assert!(
                    elapsed < deadline,
                    "timed out after {elapsed:?} (deadline {deadline:?}) waiting for: {description}"
                );
                tokio::task::yield_now().await;
            }
        })
        .await
        {
            Ok(value) => {
                let elapsed = start.elapsed();
                assert!(
                    elapsed <= deadline,
                    "predicate succeeded late after {elapsed:?} (deadline {deadline:?}) waiting for: {description}"
                );
                value
            }
            Err(_) => panic!(
                "timed out after {:?} (deadline {:?}) waiting for: {description}",
                start.elapsed(),
                deadline
            ),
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

    async fn get_last_termination(
        supervisor: &ActorRef<PoolSupervisorMsg>,
    ) -> Option<TerminationRecord> {
        supervisor
            .call(PoolSupervisorMsg::GetLastTermination, Some(RPC_TIMEOUT))
            .await
            .expect("GetLastTermination RPC send should succeed")
            .expect("GetLastTermination RPC should return a reply before timeout")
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
        let (restart_count, worker_cell_after) = poll_until_yielding(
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
        let recovery_observed = crash_sent_at.elapsed();

        assert_eq!(
            restart_count, 1,
            "restart_count must be exactly 1 after a single crash"
        );
        assert_ne!(
            worker_cell_after.get_id(),
            worker_id_before,
            "respawned worker must have a fresh ActorId"
        );

        // 5. Look up "primary_cache" again via ractor::registry::where_is and assert
        //    Get("k") returns None (clean respawned state) while PoolSupervisor
        //    remained the exact same live actor throughout.
        let looked_up_after = ractor::registry::where_is(PRIMARY_CACHE_NAME)
            .expect("primary_cache must remain registered after recovery");
        assert_eq!(looked_up_after.get_id(), worker_cell_after.get_id());
        let worker_after: ActorRef<CacheWorkerMsg> = looked_up_after.clone().into();

        let value_after = cache_get(&worker_after, "k").await;
        let first_get_ok = crash_sent_at.elapsed();
        assert_eq!(
            value_after, None,
            "respawned CacheWorker must start with clean state"
        );

        let failure_reason = get_last_failure_reason(&supervisor)
            .await
            .expect("supervisor should record panic reason");
        assert!(
            failure_reason.contains("simulated crash in CacheWorker::handle"),
            "unexpected panic reason captured by supervisor: {failure_reason}"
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
            "[c4 measurement] primary_cache crash-sent -> recovery-observed: {:?}, first-Get-ok: {:?}",
            recovery_observed, first_get_ok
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
        let worker_id = worker_cell.get_id();
        wait_until_running(&worker_cell, "worker Running").await;

        let worker_ref: ActorRef<CacheWorkerMsg> = worker_cell.clone().into();
        worker_ref
            .cast(CacheWorkerMsg::Put(
                "before_stop".to_string(),
                "saved".to_string(),
            ))
            .expect("Put should succeed");
        assert_eq!(
            cache_get(&worker_ref, "before_stop").await,
            Some("saved".to_string())
        );

        // Gracefully stop the worker (triggers SupervisionEvent::ActorTerminated with Some(BoxedState)).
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

        let record = get_last_termination(&supervisor)
            .await
            .expect("supervisor should record termination payload");
        assert_eq!(record.actor_id, worker_id);
        assert!(
            record.has_boxed_state,
            "graceful stop should carry Some(BoxedState)"
        );
        assert_eq!(
            record.recovered_state,
            Some(BTreeMap::from([(
                "before_stop".to_string(),
                "saved".to_string()
            )]))
        );
        assert_eq!(record.exit_reason.as_deref(), Some("graceful test stop"));

        // Supervisor trapped ActorTerminated instead of executing default self-stop.
        assert_eq!(supervisor.get_id(), supervisor_id);
        assert_eq!(supervisor.get_status(), ActorStatus::Running);
        assert!(!supervisor_handle.is_finished());

        shutdown_supervisor(supervisor, supervisor_handle, worker_name).await;
    }

    #[tokio::test]
    async fn worker_kill_emits_actor_terminated_with_boxed_state_and_killed_reason() {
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
        let worker_id = worker_cell.get_id();
        wait_until_running(&worker_cell, "worker Running").await;

        let worker_ref: ActorRef<CacheWorkerMsg> = worker_cell.clone().into();
        worker_ref
            .cast(CacheWorkerMsg::Put(
                "before_kill".to_string(),
                "present".to_string(),
            ))
            .expect("Put should succeed");
        assert_eq!(
            cache_get(&worker_ref, "before_kill").await,
            Some("present".to_string())
        );

        // Killing a running worker exits `processing_loop` via `ActorPortMessage::Signal`
        // (`actor.rs:953-955` -> `932` -> `832-836`), delivering
        // `SupervisionEvent::ActorTerminated(cell, Some(BoxedState), Some("killed"))`
        // rather than `ActorFailed` (and skips `post_stop`).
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

        let record = get_last_termination(&supervisor)
            .await
            .expect("supervisor should record kill termination payload");
        assert_eq!(record.actor_id, worker_id);
        assert!(
            record.has_boxed_state,
            "killing a running actor via Signal::Kill delivers Some(BoxedState) in ractor 0.16.6"
        );
        assert_eq!(
            record.recovered_state,
            Some(BTreeMap::from([(
                "before_kill".to_string(),
                "present".to_string()
            )]))
        );
        assert_eq!(record.exit_reason.as_deref(), Some("killed"));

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
        let mut observed_latencies = Vec::new();
        let mut first_get_latencies = Vec::new();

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

            let next_cell = poll_until_yielding(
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
            observed_latencies.push(sent.elapsed());

            let next_ref: ActorRef<CacheWorkerMsg> = next_cell.clone().into();
            let get_val = cache_get(&next_ref, "round").await;
            first_get_latencies.push(sent.elapsed());

            assert_eq!(get_val, None);
            assert_eq!(get_restart_count(&supervisor).await, expected_restarts);
            assert!(
                !seen_ids.contains(&next_cell.get_id()),
                "each respawn must allocate a distinct ActorId"
            );
            seen_ids.push(next_cell.get_id());
        }

        assert_eq!(supervisor.get_id(), supervisor_id);
        assert_eq!(supervisor.get_status(), ActorStatus::Running);
        assert!(!supervisor_handle.is_finished());

        println!(
            "[c4 measurement] 5x consecutive (current_thread) crash-sent -> recovery-observed: {:?}, first-Get-ok: {:?}",
            observed_latencies, first_get_latencies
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
    async fn queued_rpc_behind_crash_returns_sender_error() {
        let worker_name = "c4_test_queued_rpc_sender_error";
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

        // On `current_thread`, both `cast(SimulateCrash)` and the synchronous send inside
        // `call(Get)` execute before yielding to the worker task. Thus `Get` is admitted to
        // the mailbox behind `SimulateCrash` and its `RpcReplyPort` is dropped when the
        // crashing worker drops `ActorPortSet`, yielding `Ok(CallResult::SenderError)`.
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

        assert!(
            matches!(call_outcome, Ok(CallResult::SenderError)),
            "expected Ok(CallResult::SenderError) for queued RPC behind crash, got {call_outcome:?}"
        );
        assert!(
            elapsed < Duration::from_secs(1),
            "queued RPC behind crash should fail fast instead of hitting 2s timeout (took {elapsed:?})"
        );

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
    async fn rpc_to_already_stopped_worker_returns_send_err() {
        let worker_name = "c4_test_stopped_rpc_send_err";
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
        let worker_before: ActorRef<CacheWorkerMsg> = cell_before.clone().into();

        worker_before
            .cast(CacheWorkerMsg::SimulateCrash)
            .expect("SimulateCrash cast should succeed");

        poll_until(POLL_DEADLINE, "crashed worker to reach Stopped", || async {
            (cell_before.get_status() == ActorStatus::Stopped).then_some(())
        })
        .await;

        let call_outcome = worker_before
            .call(
                |reply| CacheWorkerMsg::Get("k".to_string(), reply),
                Some(RPC_TIMEOUT),
            )
            .await;
        assert!(
            matches!(call_outcome, Err(MessagingErr::SendErr(_))),
            "expected Err(MessagingErr::SendErr) on already-stopped worker, got {call_outcome:?}"
        );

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
    async fn cast_queued_behind_crash_returns_ok_and_is_silently_dropped() {
        let worker_name = "c4_test_cast_behind_crash";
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

        // On `current_thread`, `cast(Put)` executes before the worker polls `SimulateCrash`,
        // so `cast` admits the message into the unbounded mailbox and returns `Ok(())`.
        worker_before
            .cast(CacheWorkerMsg::SimulateCrash)
            .expect("SimulateCrash cast should succeed");
        let put_result = worker_before.cast(CacheWorkerMsg::Put(
            "after_crash".to_string(),
            "lost_value".to_string(),
        ));
        assert!(
            put_result.is_ok(),
            "cast queued behind an unprocessed crash is admitted and returns Ok(()), got {put_result:?}"
        );

        let cell_after = poll_until(POLL_DEADLINE, "worker recovery", || async {
            if get_restart_count(&supervisor).await < 1 {
                return None;
            }
            let cell = ractor::registry::where_is(worker_name)?;
            (cell.get_id() != id_before && cell.get_status() == ActorStatus::Running)
                .then_some(cell)
        })
        .await;

        let worker_after: ActorRef<CacheWorkerMsg> = cell_after.into();
        assert_eq!(
            cache_get(&worker_after, "after_crash").await,
            None,
            "the Put cast that returned Ok(()) was silently dropped on worker panic"
        );

        shutdown_supervisor(supervisor, supervisor_handle, worker_name).await;
    }

    #[tokio::test]
    async fn default_supervisor_stops_itself_when_child_crashes() {
        let worker_name = "c4_test_default_sup_crash";
        let (supervisor, supervisor_handle) =
            Actor::spawn(None, DefaultSupervisor, worker_name.to_string())
                .await
                .expect("DefaultSupervisor should start");
        wait_until_running(&supervisor.get_cell(), "DefaultSupervisor Running").await;

        let worker_cell =
            ractor::registry::where_is(worker_name).expect("child worker should be registered");
        wait_until_running(&worker_cell, "child worker Running").await;
        let worker_ref: ActorRef<CacheWorkerMsg> = worker_cell.into();

        worker_ref
            .cast(CacheWorkerMsg::Put("k".to_string(), "v".to_string()))
            .expect("Put should succeed");
        assert_eq!(cache_get(&worker_ref, "k").await, Some("v".to_string()));

        // Trigger panic in child; DefaultSupervisor inherits `myself.stop(None)` on ActorFailed.
        worker_ref
            .cast(CacheWorkerMsg::SimulateCrash)
            .expect("SimulateCrash should succeed");

        tokio::time::timeout(POLL_DEADLINE, supervisor_handle)
            .await
            .expect("DefaultSupervisor should exit within deadline when child panics")
            .expect("DefaultSupervisor join handle should complete cleanly");

        assert_eq!(supervisor.get_status(), ActorStatus::Stopped);
        assert!(
            matches!(supervisor.cast(()), Err(MessagingErr::SendErr(_))),
            "stopped DefaultSupervisor must reject further messages"
        );
        assert!(
            ractor::registry::where_is(worker_name).is_none(),
            "child worker name must remain absent because DefaultSupervisor exited instead of respawning"
        );
    }

    #[tokio::test]
    async fn default_supervisor_stops_itself_when_child_stops_cleanly() {
        let worker_name = "c4_test_default_sup_stop";
        let (supervisor, supervisor_handle) =
            Actor::spawn(None, DefaultSupervisor, worker_name.to_string())
                .await
                .expect("DefaultSupervisor should start");
        wait_until_running(&supervisor.get_cell(), "DefaultSupervisor Running").await;

        let worker_cell =
            ractor::registry::where_is(worker_name).expect("child worker should be registered");
        wait_until_running(&worker_cell, "child worker Running").await;

        worker_cell.stop(Some("normal stop".to_string()));

        tokio::time::timeout(POLL_DEADLINE, supervisor_handle)
            .await
            .expect("DefaultSupervisor should exit within deadline when child stops")
            .expect("DefaultSupervisor join handle should complete cleanly");

        assert_eq!(supervisor.get_status(), ActorStatus::Stopped);
        assert!(ractor::registry::where_is(worker_name).is_none());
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
    async fn supervisor_ignores_actor_failed_from_non_current_linked_child() {
        let worker_name = "c4_test_non_current_child";
        let (supervisor, supervisor_handle) = Actor::spawn(
            None,
            PoolSupervisor,
            PoolSupervisorArgs::with_worker_name(worker_name),
        )
        .await
        .expect("supervisor should start");
        wait_until_running(&supervisor.get_cell(), "supervisor Running").await;

        let primary_cell =
            ractor::registry::where_is(worker_name).expect("primary worker should be registered");
        let primary_id = primary_cell.get_id();
        wait_until_running(&primary_cell, "primary worker Running").await;

        // Attach a second unnamed linked child to the same supervisor and crash it.
        let (extra_worker, extra_handle) =
            Actor::spawn_linked(None, CacheWorker, (), supervisor.get_cell())
                .await
                .expect("extra linked child should spawn");
        wait_until_running(&extra_worker.get_cell(), "extra worker Running").await;

        extra_worker
            .cast(CacheWorkerMsg::SimulateCrash)
            .expect("SimulateCrash on extra worker should succeed");
        tokio::time::timeout(POLL_DEADLINE, extra_handle)
            .await
            .expect("extra worker should finish after panic")
            .expect("extra worker join handle should finish");

        // Supervisor should have processed the ActorFailed for `extra_worker`, ignored it,
        // remained alive, kept `restart_count == 0`, and left the primary worker untouched.
        assert_eq!(get_restart_count(&supervisor).await, 0);
        assert_eq!(supervisor.get_status(), ActorStatus::Running);
        assert!(!supervisor_handle.is_finished());
        let still_primary =
            ractor::registry::where_is(worker_name).expect("primary worker must remain registered");
        assert_eq!(still_primary.get_id(), primary_id);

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

        let mut observed_latencies = Vec::with_capacity(10);
        let mut first_get_latencies = Vec::with_capacity(10);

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

            let next_cell = poll_until_yielding(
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
            observed_latencies.push(sent.elapsed());

            let next_ref: ActorRef<CacheWorkerMsg> = next_cell.into();
            let get_val = cache_get(&next_ref, "iter").await;
            first_get_latencies.push(sent.elapsed());

            assert_eq!(get_val, None);
            assert_eq!(get_restart_count(&supervisor).await, expected_restarts);
        }

        assert_eq!(supervisor.get_id(), supervisor_id);
        assert_eq!(supervisor.get_status(), ActorStatus::Running);
        assert!(!supervisor_handle.is_finished());

        println!(
            "[c4 measurement] multi_thread (4 workers) 10x crash-sent -> recovery-observed: {:?}, first-Get-ok: {:?}",
            observed_latencies, first_get_latencies
        );

        shutdown_supervisor(supervisor, supervisor_handle, worker_name).await;
    }

    #[derive(Debug, Default)]
    struct CallerOutcomeTally {
        where_is_none: usize,
        send_err: usize,
        sender_error: usize,
        timeout: usize,
        success: usize,
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn caller_resumes_rpc_traffic_through_crashes_without_consulting_supervisor() {
        let worker_name = "c4_test_caller_view_through_crashes";
        let crashes_to_inject = 5usize;

        let (supervisor, supervisor_handle) = Actor::spawn(
            None,
            PoolSupervisor,
            PoolSupervisorArgs::with_worker_name(worker_name),
        )
        .await
        .expect("supervisor should start");
        wait_until_running(&supervisor.get_cell(), "supervisor Running").await;

        let stop_caller = Arc::new(AtomicBool::new(false));
        let succeeded_ids: Arc<Mutex<BTreeSet<ActorId>>> = Arc::new(Mutex::new(BTreeSet::new()));

        let caller_stop = Arc::clone(&stop_caller);
        let caller_ids = Arc::clone(&succeeded_ids);
        let caller_name = worker_name.to_string();

        // Ordinary caller: ONLY uses `ractor::registry::where_is` + `call(Get)` with RPC_TIMEOUT.
        // Never queries `PoolSupervisor` or `GetRestartCount`.
        let caller_task = tokio::spawn(async move {
            let mut tally = CallerOutcomeTally::default();
            while !caller_stop.load(Ordering::Acquire) {
                let Some(cell) = ractor::registry::where_is(&caller_name) else {
                    tally.where_is_none += 1;
                    tokio::task::yield_now().await;
                    continue;
                };
                let id = cell.get_id();
                let worker: ActorRef<CacheWorkerMsg> = cell.into();
                match worker
                    .call(
                        |reply| CacheWorkerMsg::Get("probe".to_string(), reply),
                        Some(RPC_TIMEOUT),
                    )
                    .await
                {
                    Ok(CallResult::Success(_)) => {
                        tally.success += 1;
                        caller_ids.lock().await.insert(id);
                    }
                    Ok(CallResult::SenderError) => {
                        tally.sender_error += 1;
                    }
                    Ok(CallResult::Timeout) => {
                        tally.timeout += 1;
                    }
                    Err(MessagingErr::SendErr(_)) => {
                        tally.send_err += 1;
                    }
                    Err(other) => {
                        panic!("unexpected messaging error in caller loop: {other:?}");
                    }
                }
            }
            tally
        });

        let mut expected_ids = Vec::with_capacity(crashes_to_inject + 1);
        let initial_cell =
            ractor::registry::where_is(worker_name).expect("initial worker registered");
        let mut current_id = initial_cell.get_id();
        expected_ids.push(current_id);

        // Wait until the caller has observed a successful RPC on the initial worker.
        poll_until_yielding(
            POLL_DEADLINE,
            "caller to complete an RPC on initial worker",
            || async {
                succeeded_ids
                    .lock()
                    .await
                    .contains(&current_id)
                    .then_some(())
            },
        )
        .await;

        for round in 1..=crashes_to_inject {
            let cell_to_crash = poll_until_yielding(
                POLL_DEADLINE,
                "current worker visible to crash driver",
                || async {
                    let cell = ractor::registry::where_is(worker_name)?;
                    (cell.get_id() == current_id).then_some(cell)
                },
            )
            .await;
            let worker_ref: ActorRef<CacheWorkerMsg> = cell_to_crash.into();
            worker_ref
                .cast(CacheWorkerMsg::SimulateCrash)
                .expect("SimulateCrash cast should succeed");

            // Wait until a distinct replacement worker appears AND the independent caller
            // has completed at least one successful `call(Get)` on that replacement.
            let next_id = poll_until_yielding(
                POLL_DEADLINE,
                &format!("caller to resume Ok(Success) after crash {round}"),
                || async {
                    let cell = ractor::registry::where_is(worker_name)?;
                    let id = cell.get_id();
                    if id == current_id {
                        return None;
                    }
                    succeeded_ids.lock().await.contains(&id).then_some(id)
                },
            )
            .await;

            current_id = next_id;
            expected_ids.push(current_id);
        }

        stop_caller.store(true, Ordering::Release);
        let tally = tokio::time::timeout(POLL_DEADLINE, caller_task)
            .await
            .expect("caller task should stop within deadline")
            .expect("caller task should not panic");

        let observed_generations = succeeded_ids.lock().await.len();

        println!(
            "[c4 measurement] caller-view tally across {crashes_to_inject} crashes (multi_thread, 4 workers): \
             where_is_none={}, send_err={}, sender_error={}, timeout={}, success={}, distinct_workers_served={}",
            tally.where_is_none,
            tally.send_err,
            tally.sender_error,
            tally.timeout,
            tally.success,
            observed_generations
        );

        assert_eq!(tally.timeout, 0, "caller must observe zero RPC timeouts");
        assert_eq!(
            observed_generations,
            crashes_to_inject + 1,
            "caller must observe Ok(Success) on initial worker and after every crash"
        );
        assert!(tally.success >= crashes_to_inject + 1);
        assert_eq!(get_restart_count(&supervisor).await, crashes_to_inject);

        shutdown_supervisor(supervisor, supervisor_handle, worker_name).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn competing_name_registration_during_respawn_terminates_supervisor() {
        let worker_name = "c4_test_name_squatter";
        let (supervisor, mut supervisor_handle) = Actor::spawn(
            None,
            PoolSupervisor,
            PoolSupervisorArgs::with_worker_name(worker_name),
        )
        .await
        .expect("supervisor should start");
        wait_until_running(&supervisor.get_cell(), "supervisor Running").await;

        let stop_squatter = Arc::new(AtomicBool::new(false));
        let squatter_attempts = Arc::new(AtomicUsize::new(0));

        let sq_stop = Arc::clone(&stop_squatter);
        let sq_attempts = Arc::clone(&squatter_attempts);
        let sq_name = worker_name.to_string();

        // Competing task continuously trying to claim `worker_name` in the window between
        // the crashed worker's synchronous unregistration and PoolSupervisor's respawn.
        let squatter_task = tokio::spawn(async move {
            while !sq_stop.load(Ordering::Acquire) {
                sq_attempts.fetch_add(1, Ordering::Relaxed);
                match Actor::spawn(Some(sq_name.clone()), CacheWorker, ()).await {
                    Ok((squatter_ref, squatter_handle)) => {
                        return Some((squatter_ref, squatter_handle));
                    }
                    Err(SpawnErr::ActorAlreadyRegistered(_)) => {
                        tokio::task::yield_now().await;
                    }
                    Err(other) => {
                        panic!("unexpected squatter spawn error: {other:?}");
                    }
                }
            }
            None
        });

        let mut crashes_sent = 0usize;
        let mut last_crashed_id: Option<ActorId> = None;
        let deadline = Instant::now() + POLL_DEADLINE;
        while !supervisor_handle.is_finished() && Instant::now() < deadline {
            if let Some(cell) = ractor::registry::where_is(worker_name) {
                let id = cell.get_id();
                // Only crash each supervised worker generation once (never crash the squatter).
                if last_crashed_id != Some(id)
                    && cell
                        .try_get_supervisor()
                        .is_some_and(|sup| sup.get_id() == supervisor.get_id())
                {
                    let worker: ActorRef<CacheWorkerMsg> = cell.into();
                    if worker.cast(CacheWorkerMsg::SimulateCrash).is_ok() {
                        last_crashed_id = Some(id);
                        crashes_sent += 1;
                    }
                }
            }
            tokio::task::yield_now().await;
        }

        stop_squatter.store(true, Ordering::Release);
        let squatter_result = tokio::time::timeout(POLL_DEADLINE, squatter_task)
            .await
            .expect("squatter task should finish")
            .expect("squatter task should not panic");
        let attempts = squatter_attempts.load(Ordering::Relaxed);

        let (squatter_ref, squatter_handle) = squatter_result.unwrap_or_else(|| {
            panic!(
                "squatter did not win name '{worker_name}' within {:?} after {attempts} spawn attempts and {crashes_sent} crashes",
                POLL_DEADLINE
            )
        });

        // Because PoolSupervisor propagates `SpawnErr::ActorAlreadyRegistered` via `?`,
        // `handle_supervisor_evt` returns Err -> ractor terminates the supervisor.
        tokio::time::timeout(POLL_DEADLINE, &mut supervisor_handle)
            .await
            .expect("supervisor should terminate after respawn fails with ActorAlreadyRegistered")
            .expect("supervisor join handle should complete without panic");

        assert_eq!(supervisor.get_status(), ActorStatus::Stopped);
        let current_owner = ractor::registry::where_is(worker_name)
            .expect("squatter should own worker_name in registry");
        assert_eq!(current_owner.get_id(), squatter_ref.get_id());
        assert!(current_owner.try_get_supervisor().is_none());

        println!(
            "[c4 measurement] competing registration won '{worker_name}' after {attempts} spawn attempts and {crashes_sent} crashes; PoolSupervisor terminated (status={:?})",
            supervisor.get_status()
        );

        // Clean up the squatter so the global registry is left empty.
        squatter_ref
            .stop_and_wait(Some("squatter cleanup".to_string()), Some(POLL_DEADLINE))
            .await
            .expect("squatter stop_and_wait should complete");
        squatter_handle
            .await
            .expect("squatter join handle should complete");
        assert!(ractor::registry::where_is(worker_name).is_none());
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum ObservedSupervisorEvent {
        ActorStarted(ActorId),
        ActorFailed {
            actor_id: ActorId,
            reason: String,
        },
        ActorTerminated {
            actor_id: ActorId,
            exit_reason: Option<String>,
        },
    }

    struct SupervisorObserver;

    impl Actor for SupervisorObserver {
        type Msg = ();
        type State = Arc<Mutex<Vec<ObservedSupervisorEvent>>>;
        type Arguments = Arc<Mutex<Vec<ObservedSupervisorEvent>>>;

        async fn pre_start(
            &self,
            _myself: ActorRef<Self::Msg>,
            events: Self::Arguments,
        ) -> Result<Self::State, ActorProcessingErr> {
            Ok(events)
        }

        async fn handle_supervisor_evt(
            &self,
            _myself: ActorRef<Self::Msg>,
            message: SupervisionEvent,
            state: &mut Self::State,
        ) -> Result<(), ActorProcessingErr> {
            let recorded = match message {
                SupervisionEvent::ActorStarted(who) => {
                    Some(ObservedSupervisorEvent::ActorStarted(who.get_id()))
                }
                SupervisionEvent::ActorFailed(who, err) => {
                    Some(ObservedSupervisorEvent::ActorFailed {
                        actor_id: who.get_id(),
                        reason: err.to_string(),
                    })
                }
                SupervisionEvent::ActorTerminated(who, _, exit_reason) => {
                    Some(ObservedSupervisorEvent::ActorTerminated {
                        actor_id: who.get_id(),
                        exit_reason,
                    })
                }
                SupervisionEvent::ProcessGroupChanged(_) => None,
            };
            if let Some(evt) = recorded {
                state.lock().await.push(evt);
            }
            Ok(())
        }
    }

    #[tokio::test]
    async fn gated_competing_registration_proves_already_registered_failure_and_skips_post_stop() {
        // Sanity check: confirm `post_stop_ran` flips to `true` on clean supervisor stop.
        let sanity_name = "c4_test_post_stop_sanity";
        let sanity_post_stop = Arc::new(AtomicBool::new(false));
        let (sanity_sup, sanity_handle) = Actor::spawn(
            None,
            PoolSupervisor,
            PoolSupervisorArgs::with_test_hooks(
                sanity_name,
                None,
                Some(Arc::clone(&sanity_post_stop)),
            ),
        )
        .await
        .expect("sanity supervisor should start");
        shutdown_supervisor(sanity_sup, sanity_handle, sanity_name).await;
        assert!(
            sanity_post_stop.load(Ordering::Acquire),
            "post_stop hook must run on clean PoolSupervisor shutdown"
        );

        // Deterministic gated test: hold PoolSupervisor before `spawn_linked`, take the name
        // with a competing actor, release the gate, and assert the observed SupervisionEvent
        // and skipped `post_stop`.
        let worker_name = "c4_test_gated_squatter";
        let observed_events: Arc<Mutex<Vec<ObservedSupervisorEvent>>> =
            Arc::new(Mutex::new(Vec::new()));
        let (observer, observer_handle) =
            Actor::spawn(None, SupervisorObserver, Arc::clone(&observed_events))
                .await
                .expect("SupervisorObserver should start");
        wait_until_running(&observer.get_cell(), "SupervisorObserver Running").await;

        let respawn_gate = Arc::new(Notify::new());
        let post_stop_ran = Arc::new(AtomicBool::new(false));

        let (supervisor, supervisor_handle) = Actor::spawn_linked(
            None,
            PoolSupervisor,
            PoolSupervisorArgs::with_test_hooks(
                worker_name,
                Some(Arc::clone(&respawn_gate)),
                Some(Arc::clone(&post_stop_ran)),
            ),
            observer.get_cell(),
        )
        .await
        .expect("PoolSupervisor linked to observer should start");
        let supervisor_id = supervisor.get_id();
        wait_until_running(&supervisor.get_cell(), "PoolSupervisor Running").await;

        let worker_cell =
            ractor::registry::where_is(worker_name).expect("initial worker registered");
        wait_until_running(&worker_cell, "initial worker Running").await;
        let worker_ref: ActorRef<CacheWorkerMsg> = worker_cell.into();

        // 1. Crash the worker; PoolSupervisor enters ActorFailed and blocks on `respawn_gate`.
        worker_ref
            .cast(CacheWorkerMsg::SimulateCrash)
            .expect("SimulateCrash cast should succeed");

        // 2. Wait until the crashed worker unregisters `worker_name`.
        poll_until_yielding(
            POLL_DEADLINE,
            "crashed worker to unregister before squatter claims name",
            || async { ractor::registry::where_is(worker_name).is_none().then_some(()) },
        )
        .await;

        // 3. Deterministically claim `worker_name` with a competing CacheWorker.
        let (squatter_ref, squatter_handle) =
            Actor::spawn(Some(worker_name.to_string()), CacheWorker, ())
                .await
                .expect("competing actor must claim unregistered worker_name");
        wait_until_running(&squatter_ref.get_cell(), "squatter Running").await;

        // 4. Release `respawn_gate`; PoolSupervisor's `spawn_linked` hits ActorAlreadyRegistered.
        respawn_gate.notify_one();

        tokio::time::timeout(POLL_DEADLINE, supervisor_handle)
            .await
            .expect("PoolSupervisor should exit after respawn fails")
            .expect("PoolSupervisor join handle should complete without panic");
        assert_eq!(supervisor.get_status(), ActorStatus::Stopped);

        // 5. Verify SupervisorObserver received `ActorFailed` naming the already-registered error.
        let failure_reason = poll_until_yielding(
            POLL_DEADLINE,
            "SupervisorObserver to record ActorFailed for PoolSupervisor",
            || async {
                let events = observed_events.lock().await;
                events.iter().find_map(|evt| match evt {
                    ObservedSupervisorEvent::ActorFailed { actor_id, reason }
                        if *actor_id == supervisor_id =>
                    {
                        Some(reason.clone())
                    }
                    _ => None,
                })
            },
        )
        .await;

        assert!(
            failure_reason.contains(worker_name)
                && failure_reason.contains("already registered"),
            "expected ActorAlreadyRegistered error naming '{worker_name}', got: {failure_reason}"
        );

        // 6. Verify `PoolSupervisor::post_stop` was skipped on failure exit.
        assert!(
            !post_stop_ran.load(Ordering::Acquire),
            "PoolSupervisor::post_stop must be skipped when handle_supervisor_evt returns Err"
        );

        // 7. Verify the competing actor still owns `worker_name`.
        let owner = ractor::registry::where_is(worker_name)
            .expect("squatter must remain registered under worker_name");
        assert_eq!(owner.get_id(), squatter_ref.get_id());

        println!(
            "[c4 measurement] gated competing registration: observer recorded ActorFailed({failure_reason:?}), post_stop_ran={}, owner={:?}",
            post_stop_ran.load(Ordering::Acquire),
            owner.get_id()
        );

        // Clean up squatter and observer.
        squatter_ref
            .stop_and_wait(Some("squatter cleanup".to_string()), Some(POLL_DEADLINE))
            .await
            .expect("squatter stop_and_wait should complete");
        squatter_handle
            .await
            .expect("squatter join handle should complete");
        observer
            .stop_and_wait(Some("observer cleanup".to_string()), Some(POLL_DEADLINE))
            .await
            .expect("observer stop_and_wait should complete");
        observer_handle
            .await
            .expect("observer join handle should complete");
        assert!(ractor::registry::where_is(worker_name).is_none());
    }
}
