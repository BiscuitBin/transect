//! Prototype c9: Cyclic bounded-mailbox actor deadlocks and prevention patterns in Tokio.
//!
//! This crate reproduces two cyclic actor deadlocks on bounded `tokio::sync::mpsc`
//! channels and verifies two prevention patterns (bounded reserve/reply timeouts and
//! non-blocking `tokio::select!` + `JoinSet` multiplexing) without any `unsafe` code
//! or external dependencies beyond `tokio`.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;

pub mod naive_bounded_send_cycle;
pub mod naive_mutual_rpc;
pub mod non_blocking_select_rpc;
pub mod timeout_and_try_reserve_rpc;

/// Error surfaced by bounded RPC or bounded forwarding helpers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RpcError {
    /// Waiting for the peer's `oneshot` reply exceeded the RPC timeout budget.
    Timeout,
    /// Acquiring a send permit on the peer's bounded mailbox failed or timed out.
    PeerOverloaded,
    /// The peer actor exited or dropped its mailbox / reply channel.
    PeerClosed,
}

impl fmt::Display for RpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Timeout => write!(f, "RpcError::Timeout"),
            Self::PeerOverloaded => write!(f, "RpcError::PeerOverloaded"),
            Self::PeerClosed => write!(f, "RpcError::PeerClosed"),
        }
    }
}

impl std::error::Error for RpcError {}

/// Mailbox message type for mutual-RPC actor patterns.
#[derive(Debug)]
pub enum RpcMsg {
    /// External request that causes the actor to issue a `PeerQuery` to its peer
    /// and deliver the result back on `reply`.
    ExternalTrigger {
        reply: oneshot::Sender<Result<String, RpcError>>,
    },
    /// Synchronous query sent from one actor to its peer.
    PeerQuery { reply: oneshot::Sender<String> },
}

/// Immutable point-in-time snapshot of an RPC actor's progress counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RpcSnapshot {
    pub loop_iterations: u64,
    pub external_triggers_received: u64,
    pub peer_queries_sent: u64,
    pub peer_queries_handled: u64,
    pub external_triggers_completed: u64,
}

/// Lock-free progress counters for RPC actors, usable on stable Tokio on any OS.
#[derive(Debug, Default)]
pub struct RpcStats {
    loop_iterations: AtomicU64,
    external_triggers_received: AtomicU64,
    peer_queries_sent: AtomicU64,
    peer_queries_handled: AtomicU64,
    external_triggers_completed: AtomicU64,
}

impl RpcStats {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn snapshot(&self) -> RpcSnapshot {
        RpcSnapshot {
            loop_iterations: self.loop_iterations.load(Ordering::Acquire),
            external_triggers_received: self.external_triggers_received.load(Ordering::Acquire),
            peer_queries_sent: self.peer_queries_sent.load(Ordering::Acquire),
            peer_queries_handled: self.peer_queries_handled.load(Ordering::Acquire),
            external_triggers_completed: self.external_triggers_completed.load(Ordering::Acquire),
        }
    }

    pub(crate) fn record_loop_iteration(&self) {
        self.loop_iterations.fetch_add(1, Ordering::AcqRel);
    }

    pub(crate) fn record_external_trigger_received(&self) {
        self.external_triggers_received
            .fetch_add(1, Ordering::AcqRel);
    }

    pub(crate) fn record_peer_query_sent(&self) {
        self.peer_queries_sent.fetch_add(1, Ordering::AcqRel);
    }

    pub(crate) fn record_peer_query_handled(&self) {
        self.peer_queries_handled.fetch_add(1, Ordering::AcqRel);
    }

    pub(crate) fn record_external_trigger_completed(&self) {
        self.external_triggers_completed
            .fetch_add(1, Ordering::AcqRel);
    }
}

/// Immutable point-in-time snapshot of a fire-and-forget forwarding actor's progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ForwardSnapshot {
    pub loop_iterations: u64,
    pub batches_started: u64,
    pub items_send_attempted: u64,
    pub items_sent: u64,
    pub items_shed: u64,
    pub items_received: u64,
    pub batches_completed: u64,
}

/// Progress counters and `watch` notifier for forwarding actors (zero `oneshot` needed).
#[derive(Debug)]
pub struct ForwardStats {
    loop_iterations: AtomicU64,
    batches_started: AtomicU64,
    items_send_attempted: AtomicU64,
    items_sent: AtomicU64,
    items_shed: AtomicU64,
    items_received: AtomicU64,
    batches_completed: AtomicU64,
    tx: watch::Sender<ForwardSnapshot>,
}

impl ForwardStats {
    pub fn new() -> Arc<Self> {
        let (tx, _rx) = watch::channel(ForwardSnapshot::default());
        Arc::new(Self {
            loop_iterations: AtomicU64::new(0),
            batches_started: AtomicU64::new(0),
            items_send_attempted: AtomicU64::new(0),
            items_sent: AtomicU64::new(0),
            items_shed: AtomicU64::new(0),
            items_received: AtomicU64::new(0),
            batches_completed: AtomicU64::new(0),
            tx,
        })
    }

    pub fn snapshot(&self) -> ForwardSnapshot {
        ForwardSnapshot {
            loop_iterations: self.loop_iterations.load(Ordering::Acquire),
            batches_started: self.batches_started.load(Ordering::Acquire),
            items_send_attempted: self.items_send_attempted.load(Ordering::Acquire),
            items_sent: self.items_sent.load(Ordering::Acquire),
            items_shed: self.items_shed.load(Ordering::Acquire),
            items_received: self.items_received.load(Ordering::Acquire),
            batches_completed: self.batches_completed.load(Ordering::Acquire),
        }
    }

    pub fn subscribe(&self) -> watch::Receiver<ForwardSnapshot> {
        self.tx.subscribe()
    }

    /// Wait until this actor's snapshot satisfies `predicate`.
    pub async fn wait_until<F>(&self, mut predicate: F) -> ForwardSnapshot
    where
        F: FnMut(&ForwardSnapshot) -> bool,
    {
        let mut rx = self.subscribe();
        // `wait_for` checks the current value first and returns immediately if already met.
        let out = match rx.wait_for(|snap| predicate(snap)).await {
            Ok(snap) => *snap,
            Err(_) => self.snapshot(),
        };
        out
    }

    fn publish(&self) {
        let snap = self.snapshot();
        self.tx.send_replace(snap);
    }

    pub(crate) fn record_loop_iteration(&self) {
        self.loop_iterations.fetch_add(1, Ordering::AcqRel);
        self.publish();
    }

    pub(crate) fn record_batch_started(&self) {
        self.batches_started.fetch_add(1, Ordering::AcqRel);
        self.publish();
    }

    pub(crate) fn record_item_send_attempted(&self) {
        self.items_send_attempted.fetch_add(1, Ordering::AcqRel);
        self.publish();
    }

    pub(crate) fn record_item_sent(&self) {
        self.items_sent.fetch_add(1, Ordering::AcqRel);
        self.publish();
    }

    pub(crate) fn record_item_shed(&self) {
        self.items_shed.fetch_add(1, Ordering::AcqRel);
        self.publish();
    }

    pub(crate) fn record_item_received(&self) {
        self.items_received.fetch_add(1, Ordering::AcqRel);
        self.publish();
    }

    pub(crate) fn record_batch_completed(&self) {
        self.batches_completed.fetch_add(1, Ordering::AcqRel);
        self.publish();
    }
}

/// Handle to a spawned pair of actors (`ActorA` and `ActorB`).
///
/// Dropping this handle aborts both actor tasks so deadlocked cyclic `mpsc::Sender`
/// pairs cannot leak tasks across tests. Call [`ActorPair::shutdown`] to also await
/// task termination explicitly.
#[derive(Debug)]
pub struct ActorPair<M, S> {
    pub tx_a: mpsc::Sender<M>,
    pub tx_b: mpsc::Sender<M>,
    pub stats_a: Arc<S>,
    pub stats_b: Arc<S>,
    handle_a: Option<JoinHandle<()>>,
    handle_b: Option<JoinHandle<()>>,
}

impl<M, S> ActorPair<M, S> {
    pub(crate) fn new(
        tx_a: mpsc::Sender<M>,
        tx_b: mpsc::Sender<M>,
        stats_a: Arc<S>,
        stats_b: Arc<S>,
        handle_a: JoinHandle<()>,
        handle_b: JoinHandle<()>,
    ) -> Self {
        Self {
            tx_a,
            tx_b,
            stats_a,
            stats_b,
            handle_a: Some(handle_a),
            handle_b: Some(handle_b),
        }
    }

    /// Abort both actor tasks and await their completion so no background tasks remain.
    pub async fn shutdown(mut self) {
        let handle_a = self.handle_a.take();
        let handle_b = self.handle_b.take();
        if let Some(h) = &handle_a {
            h.abort();
        }
        if let Some(h) = &handle_b {
            h.abort();
        }
        if let Some(h) = handle_a {
            let _ = h.await;
        }
        if let Some(h) = handle_b {
            let _ = h.await;
        }
    }
}

impl<M, S> Drop for ActorPair<M, S> {
    fn drop(&mut self) {
        if let Some(h) = self.handle_a.take() {
            h.abort();
        }
        if let Some(h) = self.handle_b.take() {
            h.abort();
        }
    }
}
