//! Fix 2: Non-blocking `tokio::select!` event loop multiplexing `rx.recv()` with
//! a `tokio::task::JoinSet` of in-flight outbound peer RPCs.
//!
//! Neither `peer_tx.send(PeerQuery)` nor `peer_reply_rx.await` blocks the actor's
//! main `rx.recv()` loop, so both actors can issue simultaneous mutual RPCs and
//! answer each other's queries without deadlocking or timing out.
//!
//! Also provides [`InFlightLimit`] to compare:
//! - `Unbounded`: defeats bounded-mailbox backpressure under a stalled peer.
//! - `RejectAtCap(cap)`: bounds heap tasks AND keeps `rx.recv()` live (no deadlock).
//! - `PauseRecvAtCap(cap)`: bounds heap tasks by pausing `rx.recv()`, which brings the
//!   Case 1 mutual-RPC deadlock back when both peers hit `cap` simultaneously.

use crate::{ActorPair, ReleaseGate, RpcError, RpcMsg, RpcStats, format_pong};
use std::sync::Arc;
use tokio::sync::{Barrier, mpsc, oneshot};
use tokio::task::JoinSet;

type PendingRpcOutput = (
    oneshot::Sender<Result<String, RpcError>>,
    Result<String, RpcError>,
);

/// Policy controlling how many outbound RPC tasks may sit in `pending_rpcs` at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InFlightLimit {
    /// No cap on `pending_rpcs.len()` (matches the basic Fix 2 design).
    Unbounded,
    /// Keep `rx.recv()` active at the cap, answering `PeerQuery` immediately while
    /// rejecting excess `ExternalTrigger` requests with `RpcError::PeerOverloaded`.
    RejectAtCap(usize),
    /// Disable the `rx.recv()` branch in `tokio::select!` whenever `pending_rpcs.len() >= cap`.
    /// Restores mailbox backpressure at the cost of reintroducing mutual-RPC deadlock.
    PauseRecvAtCap(usize),
}

/// Optional test controls for [`spawn_pair_with_options`].
#[derive(Debug, Clone)]
pub struct SelectOptions {
    /// Optional barrier consumed once when each actor receives its first `ExternalTrigger`.
    pub sync_barrier: Option<Arc<Barrier>>,
    /// Optional gate held inside each spawned outbound RPC task *after* `PeerQuery` is sent
    /// and *before* the task completes into `pending_rpcs.join_next()`.
    ///
    /// Crucially, the actor's main `select!` loop (`rx.recv()` and `PeerQuery` handling)
    /// NEVER waits on this gate, so tests can prove both outbound RPCs overlap in flight
    /// while both main loops stay completely free.
    pub outbound_completion_gate: Option<ReleaseGate>,
    /// Optional gate that stalls `ActorB` before it enters its `select!` loop (used only
    /// by backpressure measurement tests).
    pub stall_actor_b_start: Option<ReleaseGate>,
    /// In-flight task limit policy applied to both actors.
    pub in_flight_limit: InFlightLimit,
}

impl Default for SelectOptions {
    fn default() -> Self {
        Self {
            sync_barrier: None,
            outbound_completion_gate: None,
            stall_actor_b_start: None,
            in_flight_limit: InFlightLimit::Unbounded,
        }
    }
}

/// Spawn `ActorA` <-> `ActorB` using `tokio::select!` + `JoinSet` multiplexing with default options.
pub fn spawn_pair(
    capacity: usize,
    sync_barrier: Option<Arc<Barrier>>,
) -> ActorPair<RpcMsg, RpcStats> {
    spawn_pair_with_options(
        capacity,
        SelectOptions {
            sync_barrier,
            ..SelectOptions::default()
        },
    )
}

/// Spawn `ActorA` <-> `ActorB` with explicit [`SelectOptions`].
pub fn spawn_pair_with_options(
    capacity: usize,
    options: SelectOptions,
) -> ActorPair<RpcMsg, RpcStats> {
    let (tx_a, rx_a) = mpsc::channel(capacity);
    let (tx_b, rx_b) = mpsc::channel(capacity);
    let stats_a = RpcStats::new();
    let stats_b = RpcStats::new();

    let handle_a = tokio::spawn(run_actor(
        "ActorA",
        rx_a,
        tx_b.clone(),
        Arc::clone(&stats_a),
        options.sync_barrier.clone(),
        options.outbound_completion_gate.clone(),
        None,
        options.in_flight_limit,
    ));
    let handle_b = tokio::spawn(run_actor(
        "ActorB",
        rx_b,
        tx_a.clone(),
        Arc::clone(&stats_b),
        options.sync_barrier,
        options.outbound_completion_gate,
        options.stall_actor_b_start,
        options.in_flight_limit,
    ));

    ActorPair::new(tx_a, tx_b, stats_a, stats_b, handle_a, handle_b)
}

#[allow(clippy::too_many_arguments)]
async fn run_actor(
    name: &'static str,
    mut rx: mpsc::Receiver<RpcMsg>,
    peer_tx: mpsc::Sender<RpcMsg>,
    stats: Arc<RpcStats>,
    mut sync_barrier: Option<Arc<Barrier>>,
    outbound_completion_gate: Option<ReleaseGate>,
    stall_start: Option<ReleaseGate>,
    in_flight_limit: InFlightLimit,
) {
    if let Some(start_gate) = stall_start {
        start_gate.wait().await;
    }

    let mut pending_rpcs: JoinSet<PendingRpcOutput> = JoinSet::new();

    loop {
        let allow_recv = match in_flight_limit {
            InFlightLimit::PauseRecvAtCap(cap) => pending_rpcs.len() < cap,
            InFlightLimit::Unbounded | InFlightLimit::RejectAtCap(_) => true,
        };

        tokio::select! {
            maybe_msg = rx.recv(), if allow_recv => {
                let Some(msg) = maybe_msg else {
                    break;
                };
                stats.record_loop_iteration();
                match msg {
                    RpcMsg::ExternalTrigger { req_id, reply } => {
                        stats.record_external_trigger_received();
                        if let Some(barrier) = sync_barrier.take() {
                            barrier.wait().await;
                        }
                        if let InFlightLimit::RejectAtCap(cap) = in_flight_limit {
                            if pending_rpcs.len() >= cap {
                                stats.record_external_trigger_completed();
                                let _ = reply.send(Err(RpcError::PeerOverloaded));
                                continue;
                            }
                        }
                        let peer = peer_tx.clone();
                        let stats_for_task = Arc::clone(&stats);
                        let gate = outbound_completion_gate.clone();
                        let actor_name = name;
                        stats.record_in_flight_enter();
                        pending_rpcs.spawn(async move {
                            let (peer_reply_tx, peer_reply_rx) = oneshot::channel();
                            if peer
                                .send(RpcMsg::PeerQuery {
                                    req_id,
                                    reply: peer_reply_tx,
                                })
                                .await
                                .is_err()
                            {
                                return (reply, Err(RpcError::PeerClosed));
                            }
                            stats_for_task.record_peer_query_sent();
                            if let Some(g) = gate {
                                g.wait().await;
                            }
                            match peer_reply_rx.await {
                                Ok(answer) => (reply, Ok(format!("{actor_name}<-{answer}"))),
                                Err(_) => (reply, Err(RpcError::PeerClosed)),
                            }
                        });
                    }
                    RpcMsg::PeerQuery { req_id, reply } => {
                        stats.record_peer_query_handled();
                        let _ = reply.send(format_pong(name, req_id));
                    }
                }
            }
            Some(joined) = pending_rpcs.join_next(), if !pending_rpcs.is_empty() => {
                stats.record_loop_iteration();
                stats.record_in_flight_exit();
                if let Ok((caller_reply, result)) = joined {
                    stats.record_external_trigger_completed();
                    let _ = caller_reply.send(result);
                }
            }
        }
    }
}
