//! Reproducer 2: Bounded backpressure send cycle on fire-and-forget messages.
//!
//! Neither actor sends or awaits any `oneshot` reply. Both receive a `ForwardBatch(count)`
//! command simultaneously on bounded channels of capacity `C < count` (or with independent
//! `ExternalNoop` traffic filling the mailboxes). Each actor blocks forever inside
//! `peer_tx.send(...).await` once the peer's mailbox is full.

use crate::{ActorPair, ForwardStats};
use std::sync::Arc;
use tokio::sync::{Barrier, mpsc};

/// Fire-and-forget mailbox messages (no `oneshot` channels anywhere).
#[derive(Debug)]
pub enum ForwardMsg {
    /// Forward `usize` fire-and-forget items to the peer actor.
    ForwardBatch(usize),
    /// A single fire-and-forget item sent by the peer actor.
    ForwardedItem { from: &'static str, seq: usize },
    /// Independent external traffic message used to saturate mailboxes from outside.
    ExternalNoop,
}

/// Spawn cyclic `ActorA` <-> `ActorB` pair with bounded mailboxes of `capacity`.
///
/// If `sync_barrier` is `Some`, both actors synchronize once upon receiving their first
/// `ForwardBatch`, guaranteeing both execute their send loops concurrently.
pub fn spawn_pair(
    capacity: usize,
    sync_barrier: Option<Arc<Barrier>>,
) -> ActorPair<ForwardMsg, ForwardStats> {
    let (tx_a, rx_a) = mpsc::channel(capacity);
    let (tx_b, rx_b) = mpsc::channel(capacity);
    let stats_a = ForwardStats::new();
    let stats_b = ForwardStats::new();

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
    mut rx: mpsc::Receiver<ForwardMsg>,
    peer_tx: mpsc::Sender<ForwardMsg>,
    stats: Arc<ForwardStats>,
    mut sync_barrier: Option<Arc<Barrier>>,
) {
    while let Some(msg) = rx.recv().await {
        stats.record_loop_iteration();
        match msg {
            ForwardMsg::ForwardBatch(count) => {
                stats.record_batch_started();
                if let Some(barrier) = sync_barrier.take() {
                    barrier.wait().await;
                }
                for seq in 0..count {
                    stats.record_item_send_attempted();
                    if peer_tx
                        .send(ForwardMsg::ForwardedItem { from: name, seq })
                        .await
                        .is_err()
                    {
                        break;
                    }
                    stats.record_item_sent();
                }
                stats.record_batch_completed();
            }
            ForwardMsg::ForwardedItem { from: _, seq } => {
                stats.record_item_received(seq);
            }
            ForwardMsg::ExternalNoop => {
                stats.record_external_noop_received();
            }
        }
    }
}
