//! Fix 1: Bounded permit acquisition (`try_reserve` or timed `reserve`) + bounded reply timeout.
//!
//! Includes both:
//! - The mutual-RPC helper (`spawn_pair` / `call_peer_with_budget`) using a 20 ms reserve
//!   budget (or `try_reserve`) and 40 ms `oneshot` reply timeout.
//! - The `bounded_forward` submodule applying the same `try_reserve` / timed `reserve`
//!   strategy to the `ForwardBatch` fire-and-forget cycle so `RpcError::PeerOverloaded`
//!   surfaces cleanly and shed items are accounted for.

use crate::{ActorPair, RpcError, RpcMsg, RpcStats};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::{Barrier, mpsc, oneshot};

/// Strategy for acquiring a send permit on a peer's bounded mailbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReservePolicy {
    /// Non-blocking `mpsc::Sender::try_reserve`; fails immediately with `PeerOverloaded` when full.
    TryReserve,
    /// Bounded wait via `tokio::time::timeout(budget, peer_tx.reserve())`.
    TimedReserve(Duration),
}

/// Time budgets for [`call_peer_with_budget`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BudgetConfig {
    pub reserve: ReservePolicy,
    pub reply_timeout: Duration,
}

impl Default for BudgetConfig {
    fn default() -> Self {
        Self {
            reserve: ReservePolicy::TimedReserve(Duration::from_millis(20)),
            reply_timeout: Duration::from_millis(40),
        }
    }
}

async fn acquire_permit<T>(
    peer_tx: &mpsc::Sender<T>,
    policy: ReservePolicy,
) -> Result<mpsc::Permit<'_, T>, RpcError> {
    match policy {
        ReservePolicy::TryReserve => match peer_tx.try_reserve() {
            Ok(permit) => Ok(permit),
            Err(TrySendError::Full(())) => Err(RpcError::PeerOverloaded),
            Err(TrySendError::Closed(())) => Err(RpcError::PeerClosed),
        },
        ReservePolicy::TimedReserve(dur) => {
            match tokio::time::timeout(dur, peer_tx.reserve()).await {
                Ok(Ok(permit)) => Ok(permit),
                Ok(Err(_closed)) => Err(RpcError::PeerClosed),
                Err(_elapsed) => Err(RpcError::PeerOverloaded),
            }
        }
    }
}

/// Inline RPC helper with bounded permit reservation and bounded `oneshot` reply wait.
pub async fn call_peer_with_budget(
    name: &'static str,
    peer_tx: &mpsc::Sender<RpcMsg>,
    budget: BudgetConfig,
    stats: &RpcStats,
) -> Result<String, RpcError> {
    let permit = acquire_permit(peer_tx, budget.reserve).await?;
    let (peer_reply_tx, peer_reply_rx) = oneshot::channel();
    permit.send(RpcMsg::PeerQuery {
        reply: peer_reply_tx,
    });
    stats.record_peer_query_sent();

    match tokio::time::timeout(budget.reply_timeout, peer_reply_rx).await {
        Ok(Ok(answer)) => Ok(format!("{name}<-{answer}")),
        Ok(Err(_recv_err)) => Err(RpcError::PeerClosed),
        Err(_elapsed) => Err(RpcError::Timeout),
    }
}

/// Spawn `ActorA` <-> `ActorB` using [`call_peer_with_budget`].
///
/// `sync_barrier` is consumed on the first `ExternalTrigger` (via `Option::take`) so
/// subsequent recovery requests proceed without waiting for a second peer.
pub fn spawn_pair(
    capacity: usize,
    budget: BudgetConfig,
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
        budget,
        Arc::clone(&stats_a),
        sync_barrier.clone(),
    ));
    let handle_b = tokio::spawn(run_actor(
        "ActorB",
        rx_b,
        tx_a.clone(),
        budget,
        Arc::clone(&stats_b),
        sync_barrier,
    ));

    ActorPair::new(tx_a, tx_b, stats_a, stats_b, handle_a, handle_b)
}

async fn run_actor(
    name: &'static str,
    mut rx: mpsc::Receiver<RpcMsg>,
    peer_tx: mpsc::Sender<RpcMsg>,
    budget: BudgetConfig,
    stats: Arc<RpcStats>,
    mut sync_barrier: Option<Arc<Barrier>>,
) {
    while let Some(msg) = rx.recv().await {
        stats.record_loop_iteration();
        match msg {
            RpcMsg::ExternalTrigger { reply } => {
                stats.record_external_trigger_received();
                if let Some(barrier) = sync_barrier.take() {
                    barrier.wait().await;
                }
                let result = call_peer_with_budget(name, &peer_tx, budget, &stats).await;
                stats.record_external_trigger_completed();
                let _ = reply.send(result);
            }
            RpcMsg::PeerQuery { reply } => {
                stats.record_peer_query_handled();
                // If the peer timed out and dropped `peer_reply_rx`, `send` returns `Err`;
                // ignoring it safely discards the stale reply.
                let _ = reply.send(format!("pong-from-{name}"));
            }
        }
    }
}

/// Applies Fix 1 (`try_reserve` or timed `reserve`) to the fire-and-forget `ForwardBatch`
/// cycle so full peer mailboxes surface `RpcError::PeerOverloaded` and shed excess items
/// instead of wedging both actors forever.
pub mod bounded_forward {
    use super::{ReservePolicy, acquire_permit};
    use crate::{ActorPair, ForwardStats, RpcError};
    use std::sync::Arc;
    use tokio::sync::{Barrier, mpsc, oneshot};

    /// Explicit outcome of a `ForwardBatch` command showing forwarded vs shed items.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct BatchOutcome {
        pub actor: &'static str,
        pub requested: usize,
        pub forwarded: usize,
        /// Sequence numbers of items that could not be enqueued, paired with the surfaced error.
        /// Shed items are dropped at the sender and never delivered to the peer.
        pub shed: Vec<(usize, RpcError)>,
    }

    /// Mailbox messages for the bounded-reserve forwarding actor.
    #[derive(Debug)]
    pub enum BoundedForwardMsg {
        ForwardBatch {
            count: usize,
            report: oneshot::Sender<BatchOutcome>,
        },
        ForwardedItem {
            from: &'static str,
            seq: usize,
        },
    }

    pub fn spawn_pair(
        capacity: usize,
        policy: ReservePolicy,
        sync_barrier: Option<Arc<Barrier>>,
    ) -> ActorPair<BoundedForwardMsg, ForwardStats> {
        let (tx_a, rx_a) = mpsc::channel(capacity);
        let (tx_b, rx_b) = mpsc::channel(capacity);
        let stats_a = ForwardStats::new();
        let stats_b = ForwardStats::new();

        let handle_a = tokio::spawn(run_forward_actor(
            "ActorA",
            rx_a,
            tx_b.clone(),
            policy,
            Arc::clone(&stats_a),
            sync_barrier.clone(),
        ));
        let handle_b = tokio::spawn(run_forward_actor(
            "ActorB",
            rx_b,
            tx_a.clone(),
            policy,
            Arc::clone(&stats_b),
            sync_barrier,
        ));

        ActorPair::new(tx_a, tx_b, stats_a, stats_b, handle_a, handle_b)
    }

    async fn run_forward_actor(
        name: &'static str,
        mut rx: mpsc::Receiver<BoundedForwardMsg>,
        peer_tx: mpsc::Sender<BoundedForwardMsg>,
        policy: ReservePolicy,
        stats: Arc<ForwardStats>,
        mut sync_barrier: Option<Arc<Barrier>>,
    ) {
        while let Some(msg) = rx.recv().await {
            stats.record_loop_iteration();
            match msg {
                BoundedForwardMsg::ForwardBatch { count, report } => {
                    stats.record_batch_started();
                    if let Some(barrier) = sync_barrier.take() {
                        barrier.wait().await;
                    }
                    let mut forwarded = 0usize;
                    let mut shed = Vec::new();
                    for seq in 0..count {
                        stats.record_item_send_attempted();
                        match acquire_permit(&peer_tx, policy).await {
                            Ok(permit) => {
                                permit.send(BoundedForwardMsg::ForwardedItem { from: name, seq });
                                stats.record_item_sent();
                                forwarded += 1;
                            }
                            Err(err) => {
                                stats.record_item_shed();
                                shed.push((seq, err));
                            }
                        }
                    }
                    stats.record_batch_completed();
                    let _ = report.send(BatchOutcome {
                        actor: name,
                        requested: count,
                        forwarded,
                        shed,
                    });
                }
                BoundedForwardMsg::ForwardedItem { from: _, seq: _ } => {
                    stats.record_item_received();
                }
            }
        }
    }
}
