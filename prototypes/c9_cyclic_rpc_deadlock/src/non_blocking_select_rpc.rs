//! Fix 2: Non-blocking `tokio::select!` event loop multiplexing `rx.recv()` with
//! a `tokio::task::JoinSet` of in-flight outbound peer RPCs.
//!
//! Neither `peer_tx.send(PeerQuery)` nor `peer_reply_rx.await` blocks the actor's
//! main `rx.recv()` loop, so both actors can issue simultaneous mutual RPCs and
//! answer each other's queries without deadlocking or timing out.

use crate::{ActorPair, RpcError, RpcMsg, RpcStats};
use std::sync::Arc;
use tokio::sync::{Barrier, mpsc, oneshot};
use tokio::task::JoinSet;

type PendingRpcOutput = (
    oneshot::Sender<Result<String, RpcError>>,
    Result<String, RpcError>,
);

/// Spawn `ActorA` <-> `ActorB` using `tokio::select!` + `JoinSet` multiplexing.
pub fn spawn_pair(
    capacity: usize,
    sync_barrier: Option<Arc<Barrier>>,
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
        sync_barrier.clone(),
    ));
    let handle_b = tokio::spawn(run_actor(
        "ActorB",
        rx_b,
        tx_a.clone(),
        Arc::clone(&stats_b),
        sync_barrier,
    ));

    ActorPair::new(tx_a, tx_b, stats_a, stats_b, handle_a, handle_b)
}

async fn run_actor(
    name: &'static str,
    mut rx: mpsc::Receiver<RpcMsg>,
    peer_tx: mpsc::Sender<RpcMsg>,
    stats: Arc<RpcStats>,
    mut sync_barrier: Option<Arc<Barrier>>,
) {
    let mut pending_rpcs: JoinSet<PendingRpcOutput> = JoinSet::new();

    loop {
        tokio::select! {
            maybe_msg = rx.recv() => {
                let Some(msg) = maybe_msg else {
                    break;
                };
                stats.record_loop_iteration();
                match msg {
                    RpcMsg::ExternalTrigger { reply } => {
                        stats.record_external_trigger_received();
                        if let Some(barrier) = sync_barrier.take() {
                            barrier.wait().await;
                        }
                        let peer = peer_tx.clone();
                        let stats_for_task = Arc::clone(&stats);
                        let actor_name = name;
                        pending_rpcs.spawn(async move {
                            let (peer_reply_tx, peer_reply_rx) = oneshot::channel();
                            if peer
                                .send(RpcMsg::PeerQuery {
                                    reply: peer_reply_tx,
                                })
                                .await
                                .is_err()
                            {
                                return (reply, Err(RpcError::PeerClosed));
                            }
                            stats_for_task.record_peer_query_sent();
                            match peer_reply_rx.await {
                                Ok(answer) => (reply, Ok(format!("{actor_name}<-{answer}"))),
                                Err(_) => (reply, Err(RpcError::PeerClosed)),
                            }
                        });
                    }
                    RpcMsg::PeerQuery { reply } => {
                        stats.record_peer_query_handled();
                        let _ = reply.send(format!("pong-from-{name}"));
                    }
                }
            }
            Some(joined) = pending_rpcs.join_next(), if !pending_rpcs.is_empty() => {
                stats.record_loop_iteration();
                if let Ok((caller_reply, result)) = joined {
                    stats.record_external_trigger_completed();
                    let _ = caller_reply.send(result);
                }
            }
        }
    }
}
