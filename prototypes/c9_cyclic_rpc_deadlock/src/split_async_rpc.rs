//! Fix 3: Split asynchronous request/response messages with an actor-local correlation map.
//!
//! Instead of awaiting a peer's `oneshot::Receiver` inline (Case 1) or spawning RPC futures
//! into a `JoinSet` (Fix 2), each actor:
//! 1. Stores the external caller's `oneshot::Sender` in a local `HashMap<u64, ...>` keyed by `corr_id`.
//! 2. Sends `SplitMsg::PeerQuery { corr_id, req_id }` to its peer and returns to `rx.recv().await`.
//! 3. Handles incoming `SplitMsg::PeerQuery` by sending `SplitMsg::PeerReply { corr_id, payload }`
//!    back through the peer's ordinary mailbox.
//! 4. Handles incoming `SplitMsg::PeerReply` by removing `corr_id` from the pending map and
//!    delivering `Ok(...)` to the external caller.
//!
//! Trade-offs exposed by [`SendPolicy`]:
//! - `InlineSend`: calls `peer_tx.send(...).await` directly in the actor loop (zero `JoinSet`).
//!   Eliminates Case 1 when mailbox capacity suffices, **but reintroduces Case 2 bounded-mailbox
//!   backpressure deadlocks** under capacity-1 saturation — both on `PeerQuery` sends and,
//!   uniquely to this pattern, on `PeerReply` sends (whereas `oneshot` replies can never block
//!   on a bounded mailbox).
//! - `TrySend`: never blocks the actor loop, surfacing `RpcError::PeerOverloaded` on full
//!   mailboxes when sending `PeerQuery` and shedding `PeerReply` when the peer's mailbox is full
//!   (leaving orphaned entries in the requester's `pending` map unless paired with a reaper/timeout).
//! - `OffloadSend`: hands outbound `peer_tx.send(...).await` calls to a `JoinSet<()>` so the
//!   actor's `rx.recv()` loop never blocks even at capacity 1 (at the cost of spawned send tasks
//!   and heap buffering unless capped).

use crate::{ActorPair, ReleaseGate, RpcError, RpcStats, format_pong};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::{Barrier, mpsc, oneshot};
use tokio::task::JoinSet;

/// Mailbox messages for split asynchronous request/response actors.
#[derive(Debug)]
pub enum SplitMsg {
    /// External caller request carrying a correlation-verifiable `req_id`.
    ExternalTrigger {
        req_id: u64,
        reply: oneshot::Sender<Result<String, RpcError>>,
    },
    /// Asynchronous peer query (no `oneshot` channel; peer replies via `SplitMsg::PeerReply`).
    PeerQuery { corr_id: u64, req_id: u64 },
    /// Asynchronous peer reply delivered back through the requester's ordinary mailbox.
    PeerReply { corr_id: u64, payload: String },
}

/// How the split-async actor sends `PeerQuery` and `PeerReply` into its peer's bounded mailbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendPolicy {
    /// Direct `peer_tx.send(...).await` inside the actor loop (no spawned tasks, no `JoinSet`).
    InlineSend,
    /// Non-blocking `peer_tx.try_send(...)`: sheds `PeerQuery` with `PeerOverloaded` and
    /// drops `PeerReply` (incrementing `replies_shed`) when the peer's mailbox is full.
    TrySend,
    /// Offloads `peer_tx.send(...).await` into a `JoinSet<()>` so the actor loop never blocks
    /// on peer backpressure, even at mailbox capacity 1.
    OffloadSend,
}

/// Options for spawning a [`split_async_rpc`] actor pair.
#[derive(Debug, Clone)]
pub struct SplitOptions {
    pub send_policy: SendPolicy,
    /// Optional barrier consumed once right *after* sending the first `PeerQuery` (never on
    /// the `PeerQuery` handler path), allowing a test to observe both actors holding
    /// `peer_queries_sent == 1 && external_triggers_completed == 0` simultaneously.
    pub post_query_send_barrier: Option<Arc<Barrier>>,
    /// Optional entry barrier consumed once upon receiving the first `ExternalTrigger`.
    pub entry_barrier: Option<Arc<Barrier>>,
    /// Optional barrier consumed once inside `PeerQuery` right *before* sending `PeerReply`
    /// (used only by reply-path deadlock / orphan tests, never by the capacity-4 overlap test).
    pub before_reply_send_barrier: Option<Arc<Barrier>>,
    /// Optional one-way gate awaited once inside `PeerQuery` right *before* sending `PeerReply`
    /// (used only to hold a real `PeerReply` until the requester's mailbox is filled).
    pub before_reply_send_gate: Option<ReleaseGate>,
}

impl Default for SplitOptions {
    fn default() -> Self {
        Self {
            send_policy: SendPolicy::InlineSend,
            post_query_send_barrier: None,
            entry_barrier: None,
            before_reply_send_barrier: None,
            before_reply_send_gate: None,
        }
    }
}

/// Spawn a split-async `ActorA` <-> `ActorB` pair with the given mailbox capacity and options.
pub fn spawn_pair(capacity: usize, options: SplitOptions) -> ActorPair<SplitMsg, RpcStats> {
    let (tx_a, rx_a) = mpsc::channel(capacity);
    let (tx_b, rx_b) = mpsc::channel(capacity);
    let stats_a = RpcStats::new();
    let stats_b = RpcStats::new();

    let handle_a = tokio::spawn(run_actor(
        "ActorA",
        rx_a,
        tx_b.clone(),
        Arc::clone(&stats_a),
        options.send_policy,
        options.entry_barrier.clone(),
        options.post_query_send_barrier.clone(),
        options.before_reply_send_barrier.clone(),
        options.before_reply_send_gate.clone(),
    ));
    let handle_b = tokio::spawn(run_actor(
        "ActorB",
        rx_b,
        tx_a.clone(),
        Arc::clone(&stats_b),
        options.send_policy,
        options.entry_barrier,
        options.post_query_send_barrier,
        options.before_reply_send_barrier,
        options.before_reply_send_gate,
    ));

    ActorPair::new(tx_a, tx_b, stats_a, stats_b, handle_a, handle_b)
}

#[allow(clippy::too_many_arguments)]
async fn run_actor(
    name: &'static str,
    mut rx: mpsc::Receiver<SplitMsg>,
    peer_tx: mpsc::Sender<SplitMsg>,
    stats: Arc<RpcStats>,
    send_policy: SendPolicy,
    mut entry_barrier: Option<Arc<Barrier>>,
    mut post_query_send_barrier: Option<Arc<Barrier>>,
    mut before_reply_send_barrier: Option<Arc<Barrier>>,
    mut before_reply_send_gate: Option<ReleaseGate>,
) {
    let mut pending: HashMap<u64, oneshot::Sender<Result<String, RpcError>>> = HashMap::new();
    let mut next_corr_id: u64 = 1;
    // Used ONLY when `send_policy == SendPolicy::OffloadSend`; stays completely unused/empty
    // for `InlineSend` and `TrySend`.
    let mut outbound_sends: JoinSet<()> = JoinSet::new();

    loop {
        tokio::select! {
            maybe_msg = rx.recv() => {
                let Some(msg) = maybe_msg else {
                    break;
                };
                stats.record_loop_iteration();
                match msg {
                    SplitMsg::ExternalTrigger { req_id, reply } => {
                        stats.record_external_trigger_received();
                        if let Some(b) = entry_barrier.take() {
                            b.wait().await;
                        }
                        let corr_id = next_corr_id;
                        next_corr_id += 1;
                        let query = SplitMsg::PeerQuery { corr_id, req_id };

                        match send_policy {
                            SendPolicy::InlineSend => {
                                pending.insert(corr_id, reply);
                                stats.record_in_flight_enter();
                                match peer_tx.reserve().await {
                                    Ok(permit) => {
                                        stats.record_peer_query_sent();
                                        permit.send(query);
                                        if let Some(b) = post_query_send_barrier.take() {
                                            b.wait().await;
                                        }
                                    }
                                    Err(_) => {
                                        stats.record_in_flight_exit();
                                        if let Some(caller) = pending.remove(&corr_id) {
                                            stats.record_external_trigger_completed();
                                            let _ = caller.send(Err(RpcError::PeerClosed));
                                        }
                                    }
                                }
                            }
                            SendPolicy::TrySend => match peer_tx.try_reserve() {
                                Ok(permit) => {
                                    pending.insert(corr_id, reply);
                                    stats.record_in_flight_enter();
                                    stats.record_peer_query_sent();
                                    permit.send(query);
                                    if let Some(b) = post_query_send_barrier.take() {
                                        b.wait().await;
                                    }
                                }
                                Err(TrySendError::Full(())) => {
                                    stats.record_external_trigger_completed();
                                    let _ = reply.send(Err(RpcError::PeerOverloaded));
                                }
                                Err(TrySendError::Closed(())) => {
                                    stats.record_external_trigger_completed();
                                    let _ = reply.send(Err(RpcError::PeerClosed));
                                }
                            },
                            SendPolicy::OffloadSend => {
                                pending.insert(corr_id, reply);
                                stats.record_in_flight_enter();
                                let peer = peer_tx.clone();
                                let s = Arc::clone(&stats);
                                outbound_sends.spawn(async move {
                                    if let Ok(permit) = peer.reserve().await {
                                        s.record_peer_query_sent();
                                        permit.send(query);
                                    }
                                });
                            }
                        }
                    }
                    SplitMsg::PeerQuery { corr_id, req_id } => {
                        stats.record_peer_query_handled();
                        if let Some(b) = before_reply_send_barrier.take() {
                            b.wait().await;
                        }
                        if let Some(g) = before_reply_send_gate.take() {
                            g.wait().await;
                        }
                        let reply_msg = SplitMsg::PeerReply {
                            corr_id,
                            payload: format_pong(name, req_id),
                        };
                        match send_policy {
                            SendPolicy::InlineSend => {
                                if let Ok(permit) = peer_tx.reserve().await {
                                    stats.record_reply_sent();
                                    permit.send(reply_msg);
                                }
                            }
                            SendPolicy::TrySend => {
                                if let Ok(permit) = peer_tx.try_reserve() {
                                    stats.record_reply_sent();
                                    permit.send(reply_msg);
                                } else {
                                    // Shedding a PeerReply leaves the peer's pending entry
                                    // orphaned unless the peer enforces a reaper/timeout!
                                    stats.record_reply_shed();
                                }
                            }
                            SendPolicy::OffloadSend => {
                                let peer = peer_tx.clone();
                                let s = Arc::clone(&stats);
                                outbound_sends.spawn(async move {
                                    if let Ok(permit) = peer.reserve().await {
                                        s.record_reply_sent();
                                        permit.send(reply_msg);
                                    }
                                });
                            }
                        }
                    }
                    SplitMsg::PeerReply { corr_id, payload } => {
                        if let Some(caller) = pending.remove(&corr_id) {
                            stats.record_in_flight_exit();
                            stats.record_external_trigger_completed();
                            let _ = caller.send(Ok(format!("{name}<-{payload}")));
                        }
                    }
                }
            }
            Some(_) = outbound_sends.join_next(), if !outbound_sends.is_empty() => {}
        }
    }
}
