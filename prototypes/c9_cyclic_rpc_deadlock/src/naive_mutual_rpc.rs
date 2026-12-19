//! Reproducer 1: Mutual synchronous RPC wait inside a sequential `while let Some(msg) = rx.recv().await` loop.
//!
//! Both actors await their peer's `oneshot::Receiver` inline before returning to `rx.recv().await`.
//! When both enter `ExternalTrigger` concurrently, both send `PeerQuery` (succeeding immediately
//! even on a non-full mailbox such as capacity 4) and then deadlock awaiting replies neither can send.

use crate::{ActorPair, RpcError, RpcMsg, RpcStats, format_pong};
use std::sync::Arc;
use tokio::sync::{Barrier, mpsc, oneshot};

/// Spawn cyclic `ActorA` <-> `ActorB` pair with bounded mailboxes of `capacity`.
///
/// If `sync_barrier` is `Some`, each actor waits on it once upon receiving its first
/// `ExternalTrigger`, deterministically reproducing the concurrent-entry interleaving.
pub fn spawn_pair(
    capacity: usize,
    sync_barrier: Option<Arc<Barrier>>,
) -> ActorPair<RpcMsg, RpcStats> {
    spawn_pair_configured(capacity, sync_barrier, true)
}

/// Spawn an acyclic control pair (`ActorA` -> `ActorB`, where `ActorB` handles
/// `ExternalTrigger` locally instead of querying `ActorA` back).
///
/// This removes only the B -> A back-edge so the control test can await the identical
/// `(reply_a_rx, reply_b_rx)` completion condition under simultaneous triggers.
pub fn spawn_acyclic_control_pair(
    capacity: usize,
    sync_barrier: Option<Arc<Barrier>>,
) -> ActorPair<RpcMsg, RpcStats> {
    spawn_pair_configured(capacity, sync_barrier, false)
}

fn spawn_pair_configured(
    capacity: usize,
    sync_barrier: Option<Arc<Barrier>>,
    b_queries_a: bool,
) -> ActorPair<RpcMsg, RpcStats> {
    let (tx_a, rx_a) = mpsc::channel(capacity);
    let (tx_b, rx_b) = mpsc::channel(capacity);
    let stats_a = RpcStats::new();
    let stats_b = RpcStats::new();

    let handle_a = tokio::spawn(run_actor(
        "ActorA",
        rx_a,
        Some(tx_b.clone()),
        Arc::clone(&stats_a),
        sync_barrier.clone(),
    ));
    let handle_b = tokio::spawn(run_actor(
        "ActorB",
        rx_b,
        if b_queries_a {
            Some(tx_a.clone())
        } else {
            None
        },
        Arc::clone(&stats_b),
        sync_barrier,
    ));

    ActorPair::new(tx_a, tx_b, stats_a, stats_b, handle_a, handle_b)
}

async fn run_actor(
    name: &'static str,
    mut rx: mpsc::Receiver<RpcMsg>,
    peer_tx: Option<mpsc::Sender<RpcMsg>>,
    stats: Arc<RpcStats>,
    mut sync_barrier: Option<Arc<Barrier>>,
) {
    while let Some(msg) = rx.recv().await {
        stats.record_loop_iteration();
        match msg {
            RpcMsg::ExternalTrigger { req_id, reply } => {
                stats.record_external_trigger_received();
                if let Some(barrier) = sync_barrier.take() {
                    barrier.wait().await;
                }
                let result = match &peer_tx {
                    Some(peer) => {
                        let (peer_reply_tx, peer_reply_rx) = oneshot::channel();
                        if peer
                            .send(RpcMsg::PeerQuery {
                                req_id,
                                reply: peer_reply_tx,
                            })
                            .await
                            .is_err()
                        {
                            Err(RpcError::PeerClosed)
                        } else {
                            stats.record_peer_query_sent();
                            // Naive inline await: blocks this actor's `rx.recv()` loop
                            // until the peer responds.
                            match peer_reply_rx.await {
                                Ok(answer) => Ok(format!("{name}<-{answer}")),
                                Err(_) => Err(RpcError::PeerClosed),
                            }
                        }
                    }
                    None => Ok(format!("{name}<-local")),
                };
                stats.record_external_trigger_completed();
                let _ = reply.send(result);
            }
            RpcMsg::PeerQuery { req_id, reply } => {
                stats.record_peer_query_handled();
                let _ = reply.send(format_pong(name, req_id));
            }
        }
    }
}
