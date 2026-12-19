#![forbid(unsafe_code)]

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::{Barrier, mpsc, oneshot};
use tokio::task::JoinSet;
use tokio::time::Instant;

/// Bounded mailbox capacity used for the bounded dispatch policies.
pub const MAILBOX_CAPACITY: usize = 8;

/// Number of concurrent requests fired simultaneously in the spike scenario.
pub const SPIKE_CONCURRENCY: usize = 50;

/// Simulated I/O work time per request inside the actor.
pub const ACTOR_WORK_DURATION: Duration = Duration::from_millis(10);

/// Burst-absorption permit wait budget for `IngressPolicy::BoundedReserveWithTimeout`.
pub const RESERVE_TIMEOUT: Duration = Duration::from_millis(25);

/// Derived upstream caller deadline used for R7 analysis.
pub const UPSTREAM_DEADLINE: Duration = Duration::from_millis(200);

/// Shared atomic gauge tracking constructed, shed-dropped, and simultaneously alive `Request`s.
#[derive(Debug, Default)]
pub struct MessageTracker {
    constructed: AtomicUsize,
    dropped_on_shed: AtomicUsize,
    alive: AtomicUsize,
    peak_alive: AtomicUsize,
}

impl MessageTracker {
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn track_construction(self: &Arc<Self>) -> MessageGuard {
        self.constructed.fetch_add(1, Ordering::Relaxed);
        let now_alive = self.alive.fetch_add(1, Ordering::AcqRel) + 1;
        self.peak_alive.fetch_max(now_alive, Ordering::AcqRel);
        MessageGuard {
            tracker: Arc::clone(self),
        }
    }

    fn record_shed_drop(&self) {
        self.dropped_on_shed.fetch_add(1, Ordering::Relaxed);
    }

    #[must_use]
    pub fn snapshot(&self) -> MessageCounts {
        MessageCounts {
            constructed: self.constructed.load(Ordering::Acquire),
            dropped_on_shed: self.dropped_on_shed.load(Ordering::Acquire),
            peak_alive: self.peak_alive.load(Ordering::Acquire),
            alive_at_end: self.alive.load(Ordering::Acquire),
        }
    }
}

/// Snapshot of `Request` lifetime counts collected by `MessageTracker`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MessageCounts {
    pub constructed: usize,
    pub dropped_on_shed: usize,
    pub peak_alive: usize,
    pub alive_at_end: usize,
}

#[derive(Debug)]
struct MessageGuard {
    tracker: Arc<MessageTracker>,
}

impl Drop for MessageGuard {
    fn drop(&mut self) {
        self.tracker.alive.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Counts of overload/closure errors broken down by variant.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ErrorCounts {
    pub mailbox_full: usize,
    pub reserve_timeout: usize,
    pub actor_closed: usize,
}

/// Metrics returned by `OrderProcessorActor` when a request finishes processing.
#[derive(Debug, Clone, Copy)]
pub struct ActorMetrics {
    pub queue_wait: Duration,
    pub dequeued_at: Instant,
    pub service_time: Duration,
}

/// Request message sent into `OrderProcessorActor`.
#[derive(Debug)]
pub struct Request {
    pub id: usize,
    pub enqueued_at: Instant,
    pub reply: oneshot::Sender<ActorMetrics>,
    _guard: MessageGuard,
}

impl Request {
    fn new(id: usize, reply: oneshot::Sender<ActorMetrics>, tracker: &Arc<MessageTracker>) -> Self {
        Self {
            id,
            enqueued_at: Instant::now(),
            reply,
            _guard: tracker.track_construction(),
        }
    }
}

/// Successful client-observed outcome from `submit_request`.
#[derive(Debug, Clone, Copy)]
pub struct RequestOutcome {
    pub id: usize,
    pub end_to_end: Duration,
    /// Time from `submit_request` entry until `send`, `try_send`, or `reserve` returned.
    pub admission_wait: Duration,
    /// Elapsed time from `Request::enqueued_at` until the actor dequeued the request.
    /// Under `BoundedBackpressure`, `Request` is constructed before `tx.send().await`, so this
    /// includes permit wait plus mailbox wait; under `BoundedReserveWithTimeout`, `Request` is
    /// constructed after `tx.reserve()` succeeds, so this measures post-permit mailbox wait.
    pub queue_wait: Duration,
    /// Time spent waiting in the mailbox after `send`/`try_send`/`reserve` returned.
    pub mailbox_residence: Duration,
    pub admitted_at: Instant,
}

/// Fail-fast rejection or channel closure returned by `submit_request`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverloadError {
    /// Bounded mailbox was full during `try_send`.
    MailboxFull { latency: Duration },
    /// Timed out waiting for a channel permit in `tx.reserve()`.
    ReserveTimeout { latency: Duration },
    /// Actor dropped its receiver before replying.
    ActorClosed { latency: Duration },
}

impl OverloadError {
    #[must_use]
    pub const fn latency(self) -> Duration {
        match self {
            Self::MailboxFull { latency }
            | Self::ReserveTimeout { latency }
            | Self::ActorClosed { latency } => latency,
        }
    }
}

impl fmt::Display for OverloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MailboxFull { latency } => {
                write!(f, "mailbox full (rejected in {latency:?})")
            }
            Self::ReserveTimeout { latency } => {
                write!(f, "reserve permit timed out (rejected in {latency:?})")
            }
            Self::ActorClosed { latency } => {
                write!(f, "actor closed (failed in {latency:?})")
            }
        }
    }
}

impl std::error::Error for OverloadError {}

/// Ingress dispatch strategy for sending requests to `OrderProcessorActor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IngressPolicy {
    Unbounded,
    BoundedBackpressure,
    BoundedLoadShed,
    BoundedReserveWithTimeout,
}

impl IngressPolicy {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unbounded => "Unbounded",
            Self::BoundedBackpressure => "BoundedBackpressure",
            Self::BoundedLoadShed => "BoundedLoadShed",
            Self::BoundedReserveWithTimeout => "BoundedReserveWithTimeout",
        }
    }
}

#[derive(Debug, Clone)]
enum PolicyChannel {
    Unbounded(mpsc::UnboundedSender<Request>),
    BoundedBackpressure(mpsc::Sender<Request>),
    BoundedLoadShed(mpsc::Sender<Request>),
    BoundedReserveWithTimeout {
        tx: mpsc::Sender<Request>,
        timeout: Duration,
    },
}

/// Client handle paired with an `OrderProcessorActor` inbox.
#[derive(Debug, Clone)]
pub struct PolicyHandle {
    channel: PolicyChannel,
    tracker: Arc<MessageTracker>,
}

impl PolicyHandle {
    /// Returns `Sender::max_capacity()` for bounded policies, or `None` for `Unbounded`.
    #[must_use]
    pub fn max_capacity(&self) -> Option<usize> {
        match &self.channel {
            PolicyChannel::Unbounded(_) => None,
            PolicyChannel::BoundedBackpressure(tx)
            | PolicyChannel::BoundedLoadShed(tx)
            | PolicyChannel::BoundedReserveWithTimeout { tx, .. } => Some(tx.max_capacity()),
        }
    }
}

enum ActorInbox {
    Unbounded(mpsc::UnboundedReceiver<Request>),
    Bounded(mpsc::Receiver<Request>),
}

impl ActorInbox {
    async fn recv(&mut self) -> Option<Request> {
        match self {
            Self::Unbounded(rx) => rx.recv().await,
            Self::Bounded(rx) => rx.recv().await,
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Unbounded(rx) => rx.len(),
            Self::Bounded(rx) => rx.len(),
        }
    }
}

/// Summary collected by `OrderProcessorActor` upon shutdown.
#[derive(Debug, Clone)]
pub struct ActorSummary {
    pub processed_count: usize,
    /// Sampled maximum waiting count observed via `rx.len()` immediately after dequeue and
    /// immediately before replying (two samples per processed message).
    pub peak_queued_waiting: usize,
    /// Measured duration of each `tokio::time::sleep(work_duration)` call.
    pub service_times: Vec<Duration>,
    /// Timestamp when each processed message was dequeued from the inbox.
    pub dequeue_instants: Vec<Instant>,
}

/// Single stateful Tokio actor processing one request at a time with fixed work latency.
pub struct OrderProcessorActor {
    inbox: ActorInbox,
    work_duration: Duration,
}

impl OrderProcessorActor {
    /// Creates an actor and matching client handle for the given policy using `RESERVE_TIMEOUT`.
    #[must_use]
    pub fn with_policy(policy: IngressPolicy) -> (Self, PolicyHandle) {
        Self::with_policy_and_timeout(policy, RESERVE_TIMEOUT)
    }

    /// Creates an actor and matching client handle for the given policy and reserve timeout.
    #[must_use]
    pub fn with_policy_and_timeout(
        policy: IngressPolicy,
        reserve_timeout: Duration,
    ) -> (Self, PolicyHandle) {
        let tracker = MessageTracker::new();
        match policy {
            IngressPolicy::Unbounded => {
                let (tx, rx) = mpsc::unbounded_channel();
                (
                    Self {
                        inbox: ActorInbox::Unbounded(rx),
                        work_duration: ACTOR_WORK_DURATION,
                    },
                    PolicyHandle {
                        channel: PolicyChannel::Unbounded(tx),
                        tracker,
                    },
                )
            }
            IngressPolicy::BoundedBackpressure => {
                let (tx, rx) = mpsc::channel(MAILBOX_CAPACITY);
                (
                    Self {
                        inbox: ActorInbox::Bounded(rx),
                        work_duration: ACTOR_WORK_DURATION,
                    },
                    PolicyHandle {
                        channel: PolicyChannel::BoundedBackpressure(tx),
                        tracker,
                    },
                )
            }
            IngressPolicy::BoundedLoadShed => {
                let (tx, rx) = mpsc::channel(MAILBOX_CAPACITY);
                (
                    Self {
                        inbox: ActorInbox::Bounded(rx),
                        work_duration: ACTOR_WORK_DURATION,
                    },
                    PolicyHandle {
                        channel: PolicyChannel::BoundedLoadShed(tx),
                        tracker,
                    },
                )
            }
            IngressPolicy::BoundedReserveWithTimeout => {
                let (tx, rx) = mpsc::channel(MAILBOX_CAPACITY);
                (
                    Self {
                        inbox: ActorInbox::Bounded(rx),
                        work_duration: ACTOR_WORK_DURATION,
                    },
                    PolicyHandle {
                        channel: PolicyChannel::BoundedReserveWithTimeout {
                            tx,
                            timeout: reserve_timeout,
                        },
                        tracker,
                    },
                )
            }
        }
    }

    /// Runs the actor loop until all client handles are dropped.
    pub async fn run(mut self) -> ActorSummary {
        let mut processed_count = 0usize;
        let mut peak_queued_waiting = 0usize;
        let mut service_times = Vec::with_capacity(SPIKE_CONCURRENCY);
        let mut dequeue_instants = Vec::with_capacity(SPIKE_CONCURRENCY);

        while let Some(req) = self.inbox.recv().await {
            let dequeued_at = Instant::now();
            peak_queued_waiting = peak_queued_waiting.max(self.inbox.len());
            let queue_wait = req.enqueued_at.elapsed();
            let work_start = Instant::now();
            tokio::time::sleep(self.work_duration).await;
            let service_time = work_start.elapsed();
            peak_queued_waiting = peak_queued_waiting.max(self.inbox.len());
            let _ = req.reply.send(ActorMetrics {
                queue_wait,
                dequeued_at,
                service_time,
            });
            drop(req._guard);
            processed_count += 1;
            service_times.push(service_time);
            dequeue_instants.push(dequeued_at);
        }

        ActorSummary {
            processed_count,
            peak_queued_waiting,
            service_times,
            dequeue_instants,
        }
    }
}

/// Uniform async client entrypoint measuring wall-clock `end_to_end` duration from
/// call start until either response receipt or overload rejection.
pub async fn submit_request(
    policy_handle: &PolicyHandle,
    id: usize,
) -> Result<RequestOutcome, OverloadError> {
    let started_at = Instant::now();

    match &policy_handle.channel {
        PolicyChannel::Unbounded(tx) => {
            let (reply_tx, reply_rx) = oneshot::channel();
            let req = Request::new(id, reply_tx, &policy_handle.tracker);
            tx.send(req).map_err(|_| OverloadError::ActorClosed {
                latency: started_at.elapsed(),
            })?;
            let admitted_at = Instant::now();
            let admission_wait = admitted_at.saturating_duration_since(started_at);
            let metrics = reply_rx.await.map_err(|_| OverloadError::ActorClosed {
                latency: started_at.elapsed(),
            })?;
            Ok(RequestOutcome {
                id,
                end_to_end: started_at.elapsed(),
                admission_wait,
                queue_wait: metrics.queue_wait,
                mailbox_residence: metrics.dequeued_at.saturating_duration_since(admitted_at),
                admitted_at,
            })
        }
        PolicyChannel::BoundedBackpressure(tx) => {
            let (reply_tx, reply_rx) = oneshot::channel();
            let req = Request::new(id, reply_tx, &policy_handle.tracker);
            tx.send(req).await.map_err(|_| OverloadError::ActorClosed {
                latency: started_at.elapsed(),
            })?;
            let admitted_at = Instant::now();
            let admission_wait = admitted_at.saturating_duration_since(started_at);
            let metrics = reply_rx.await.map_err(|_| OverloadError::ActorClosed {
                latency: started_at.elapsed(),
            })?;
            Ok(RequestOutcome {
                id,
                end_to_end: started_at.elapsed(),
                admission_wait,
                queue_wait: metrics.queue_wait,
                mailbox_residence: metrics.dequeued_at.saturating_duration_since(admitted_at),
                admitted_at,
            })
        }
        PolicyChannel::BoundedLoadShed(tx) => {
            let (reply_tx, reply_rx) = oneshot::channel();
            let req = Request::new(id, reply_tx, &policy_handle.tracker);
            match tx.try_send(req) {
                Ok(()) => {}
                Err(mpsc::error::TrySendError::Full(rejected_req)) => {
                    policy_handle.tracker.record_shed_drop();
                    drop(rejected_req);
                    return Err(OverloadError::MailboxFull {
                        latency: started_at.elapsed(),
                    });
                }
                Err(mpsc::error::TrySendError::Closed(rejected_req)) => {
                    drop(rejected_req);
                    return Err(OverloadError::ActorClosed {
                        latency: started_at.elapsed(),
                    });
                }
            }
            let admitted_at = Instant::now();
            let admission_wait = admitted_at.saturating_duration_since(started_at);
            let metrics = reply_rx.await.map_err(|_| OverloadError::ActorClosed {
                latency: started_at.elapsed(),
            })?;
            Ok(RequestOutcome {
                id,
                end_to_end: started_at.elapsed(),
                admission_wait,
                queue_wait: metrics.queue_wait,
                mailbox_residence: metrics.dequeued_at.saturating_duration_since(admitted_at),
                admitted_at,
            })
        }
        PolicyChannel::BoundedReserveWithTimeout { tx, timeout } => {
            match tokio::time::timeout(*timeout, tx.reserve()).await {
                Ok(Ok(permit)) => {
                    let admitted_at = Instant::now();
                    let admission_wait = admitted_at.saturating_duration_since(started_at);
                    // Allocate oneshot and construct Request only after acquiring a permit,
                    // avoiding message construction/drop churn on timeout.
                    let (reply_tx, reply_rx) = oneshot::channel();
                    let req = Request::new(id, reply_tx, &policy_handle.tracker);
                    permit.send(req);
                    let metrics = reply_rx.await.map_err(|_| OverloadError::ActorClosed {
                        latency: started_at.elapsed(),
                    })?;
                    Ok(RequestOutcome {
                        id,
                        end_to_end: started_at.elapsed(),
                        admission_wait,
                        queue_wait: metrics.queue_wait,
                        mailbox_residence: metrics
                            .dequeued_at
                            .saturating_duration_since(admitted_at),
                        admitted_at,
                    })
                }
                Ok(Err(_closed)) => Err(OverloadError::ActorClosed {
                    latency: started_at.elapsed(),
                }),
                Err(_elapsed) => Err(OverloadError::ReserveTimeout {
                    latency: started_at.elapsed(),
                }),
            }
        }
    }
}

/// Measured actor `sleep(10ms)` service-time summary (R6).
#[derive(Debug, Clone, Copy, Default)]
pub struct ServiceTimeStats {
    pub min: Duration,
    pub mean: Duration,
    pub max: Duration,
}

/// Aggregated metrics from a single spike scenario run.
#[derive(Debug, Clone)]
pub struct ScenarioReport {
    pub policy: IngressPolicy,
    pub reserve_timeout: Option<Duration>,
    pub channel_max_capacity: Option<usize>,
    pub accepted_count: usize,
    pub shed_count: usize,
    pub error_counts: ErrorCounts,
    pub accepted_p50: Duration,
    pub accepted_p95: Duration,
    pub accepted_p99: Duration,
    pub accepted_max: Duration,
    pub rejected_max: Option<Duration>,
    /// R1: maximum admission wait across all 50 requests (accepted and rejected).
    pub max_admission_wait: Duration,
    /// R1: maximum admission wait across accepted requests.
    pub max_accepted_admission_wait: Duration,
    /// R1: minimum and maximum admission wait across rejected requests.
    pub min_rejected_admission_wait: Option<Duration>,
    pub max_rejected_admission_wait: Option<Duration>,
    /// Maximum `Request::enqueued_at.elapsed()` observed by the actor upon dequeue.
    /// Includes permit wait for `BoundedBackpressure`; excludes permit wait for
    /// `BoundedReserveWithTimeout`.
    pub max_queue_wait: Duration,
    /// Maximum post-admission mailbox residence (`dequeued_at - admitted_at`).
    pub max_mailbox_residence: Duration,
    /// R2: sampled maximum waiting count (`rx.len()` before and after work in actor).
    pub peak_queued_waiting: usize,
    /// R2: constructed, shed-dropped, peak simultaneously alive, and end-of-run alive `Request`s.
    pub message_counts: MessageCounts,
    pub actor_processed_count: usize,
    /// R5: barrier wakeup spread (`max(entry_at) - min(entry_at)`) across all 50 client tasks.
    pub entry_spread: Duration,
    /// R5: sorted admission offsets (`admitted_at - earliest_entry`) of accepted requests.
    pub accepted_admission_offsets: Vec<Duration>,
    /// R5: sorted actor dequeue offsets (`dequeued_at - earliest_entry`) of processed requests.
    pub actor_dequeue_offsets: Vec<Duration>,
    /// R6: measured `tokio::time::sleep(10ms)` durations in the actor.
    pub service_time: ServiceTimeStats,
    /// R7 (derived): count of the 50 callers whose recorded latency exceeded `UPSTREAM_DEADLINE` (200ms).
    pub exceeded_200ms_count: usize,
    /// R8: maximum rejection latency timed outside `submit_request(...).await` in the client task.
    pub caller_observed_rejected_max: Option<Duration>,
    /// R8: maximum accepted latency timed outside `submit_request(...).await` in the client task.
    pub caller_observed_accepted_max: Duration,
}

/// Nearest-rank percentile over a non-empty ascending slice of durations.
fn percentile(sorted: &[Duration], pct: f64) -> Duration {
    if sorted.is_empty() {
        return Duration::ZERO;
    }
    let rank = ((pct / 100.0) * (sorted.len() as f64)).ceil() as usize;
    let idx = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted.get(idx).copied().unwrap_or(Duration::ZERO)
}

/// Spawns a fresh `OrderProcessorActor` and fires `SPIKE_CONCURRENCY` (50)
/// concurrent requests simultaneously behind a `Barrier`.
pub async fn run_spike_scenario(policy: IngressPolicy) -> ScenarioReport {
    run_spike_scenario_inner(policy, RESERVE_TIMEOUT).await
}

/// Runs `IngressPolicy::BoundedReserveWithTimeout` with a custom permit wait window (R4).
pub async fn run_reserve_timeout_scenario(reserve_timeout: Duration) -> ScenarioReport {
    run_spike_scenario_inner(IngressPolicy::BoundedReserveWithTimeout, reserve_timeout).await
}

async fn run_spike_scenario_inner(
    policy: IngressPolicy,
    reserve_timeout: Duration,
) -> ScenarioReport {
    let (actor, handle) = OrderProcessorActor::with_policy_and_timeout(policy, reserve_timeout);
    let channel_max_capacity = handle.max_capacity();
    let tracker = Arc::clone(&handle.tracker);
    let actor_task = tokio::spawn(actor.run());

    let barrier = Arc::new(Barrier::new(SPIKE_CONCURRENCY));
    let mut join_set = JoinSet::new();

    for id in 0..SPIKE_CONCURRENCY {
        let handle = handle.clone();
        let barrier = Arc::clone(&barrier);
        join_set.spawn(async move {
            barrier.wait().await;
            let entry_at = Instant::now();
            let result = submit_request(&handle, id).await;
            let caller_observed = entry_at.elapsed();
            (entry_at, caller_observed, result)
        });
    }
    drop(handle);

    let mut accepted_latencies = Vec::with_capacity(SPIKE_CONCURRENCY);
    let mut rejected_latencies = Vec::new();
    let mut caller_observed_accepted = Vec::with_capacity(SPIKE_CONCURRENCY);
    let mut caller_observed_rejected = Vec::new();
    let mut accepted_admission_waits = Vec::with_capacity(SPIKE_CONCURRENCY);
    let mut rejected_admission_waits = Vec::new();
    let mut entry_instants = Vec::with_capacity(SPIKE_CONCURRENCY);
    let mut accepted_admitted_instants = Vec::with_capacity(SPIKE_CONCURRENCY);
    let mut max_queue_wait = Duration::ZERO;
    let mut max_mailbox_residence = Duration::ZERO;
    let mut error_counts = ErrorCounts::default();
    let mut exceeded_200ms_count = 0usize;

    while let Some(joined) = join_set.join_next().await {
        let (entry_at, caller_observed, outcome) = joined.expect("client task panicked");
        entry_instants.push(entry_at);
        match outcome {
            Ok(ok) => {
                accepted_latencies.push(ok.end_to_end);
                caller_observed_accepted.push(caller_observed);
                accepted_admission_waits.push(ok.admission_wait);
                accepted_admitted_instants.push(ok.admitted_at);
                if ok.queue_wait > max_queue_wait {
                    max_queue_wait = ok.queue_wait;
                }
                if ok.mailbox_residence > max_mailbox_residence {
                    max_mailbox_residence = ok.mailbox_residence;
                }
                if ok.end_to_end > UPSTREAM_DEADLINE {
                    exceeded_200ms_count += 1;
                }
            }
            Err(err) => {
                match err {
                    OverloadError::MailboxFull { .. } => error_counts.mailbox_full += 1,
                    OverloadError::ReserveTimeout { .. } => error_counts.reserve_timeout += 1,
                    OverloadError::ActorClosed { .. } => error_counts.actor_closed += 1,
                }
                let latency = err.latency();
                rejected_latencies.push(latency);
                rejected_admission_waits.push(latency);
                caller_observed_rejected.push(caller_observed);
                if latency > UPSTREAM_DEADLINE {
                    exceeded_200ms_count += 1;
                }
            }
        }
    }

    let actor_summary = actor_task.await.expect("actor task panicked");
    let message_counts = tracker.snapshot();

    accepted_latencies.sort_unstable();
    rejected_latencies.sort_unstable();
    caller_observed_accepted.sort_unstable();
    caller_observed_rejected.sort_unstable();
    accepted_admission_waits.sort_unstable();
    rejected_admission_waits.sort_unstable();

    let earliest_entry = entry_instants.iter().copied().min();
    let latest_entry = entry_instants.iter().copied().max();
    let entry_spread = match (earliest_entry, latest_entry) {
        (Some(min_t), Some(max_t)) => max_t.saturating_duration_since(min_t),
        _ => Duration::ZERO,
    };

    let mut accepted_admission_offsets: Vec<Duration> = match earliest_entry {
        Some(t0) => accepted_admitted_instants
            .iter()
            .map(|t| t.saturating_duration_since(t0))
            .collect(),
        None => Vec::new(),
    };
    accepted_admission_offsets.sort_unstable();

    let mut actor_dequeue_offsets: Vec<Duration> = match earliest_entry {
        Some(t0) => actor_summary
            .dequeue_instants
            .iter()
            .map(|t| t.saturating_duration_since(t0))
            .collect(),
        None => Vec::new(),
    };
    actor_dequeue_offsets.sort_unstable();

    let service_time = if actor_summary.service_times.is_empty() {
        ServiceTimeStats::default()
    } else {
        let min = actor_summary
            .service_times
            .iter()
            .copied()
            .min()
            .unwrap_or(Duration::ZERO);
        let max = actor_summary
            .service_times
            .iter()
            .copied()
            .max()
            .unwrap_or(Duration::ZERO);
        let total_nanos: u128 = actor_summary
            .service_times
            .iter()
            .map(Duration::as_nanos)
            .sum();
        let mean_nanos = total_nanos / (actor_summary.service_times.len() as u128);
        let mean = Duration::from_nanos(u64::try_from(mean_nanos).unwrap_or(u64::MAX));
        ServiceTimeStats { min, mean, max }
    };

    let accepted_count = accepted_latencies.len();
    let shed_count = rejected_latencies.len();
    let max_accepted_admission_wait = accepted_admission_waits
        .last()
        .copied()
        .unwrap_or(Duration::ZERO);
    let min_rejected_admission_wait = rejected_admission_waits.first().copied();
    let max_rejected_admission_wait = rejected_admission_waits.last().copied();
    let max_admission_wait =
        max_accepted_admission_wait.max(max_rejected_admission_wait.unwrap_or(Duration::ZERO));

    ScenarioReport {
        policy,
        reserve_timeout: matches!(policy, IngressPolicy::BoundedReserveWithTimeout)
            .then_some(reserve_timeout),
        channel_max_capacity,
        accepted_count,
        shed_count,
        error_counts,
        accepted_p50: percentile(&accepted_latencies, 50.0),
        accepted_p95: percentile(&accepted_latencies, 95.0),
        accepted_p99: percentile(&accepted_latencies, 99.0),
        accepted_max: accepted_latencies.last().copied().unwrap_or(Duration::ZERO),
        rejected_max: rejected_latencies.last().copied(),
        max_admission_wait,
        max_accepted_admission_wait,
        min_rejected_admission_wait,
        max_rejected_admission_wait,
        max_queue_wait,
        max_mailbox_residence,
        peak_queued_waiting: actor_summary.peak_queued_waiting,
        message_counts,
        actor_processed_count: actor_summary.processed_count,
        entry_spread,
        accepted_admission_offsets,
        actor_dequeue_offsets,
        service_time,
        exceeded_200ms_count,
        caller_observed_rejected_max: caller_observed_rejected.last().copied(),
        caller_observed_accepted_max: caller_observed_accepted
            .last()
            .copied()
            .unwrap_or(Duration::ZERO),
    }
}

/// Formats a `Duration` cleanly in milliseconds with microsecond precision (three decimal places).
#[must_use]
pub fn format_ms(duration: Duration) -> String {
    format!("{:.3}ms", duration.as_secs_f64() * 1000.0)
}

/// Formats the required summary table across scenario reports.
#[must_use]
pub fn format_summary_table(reports: &[ScenarioReport]) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "{:<25} | {:>8} | {:>4} | {:>12} | {:>12} | {:>12} | {:>10}\n",
        "Policy", "Accepted", "Shed", "Accepted p50", "Accepted p99", "Accepted Max", "Shed Max"
    ));
    out.push_str(&format!(
        "{:-<25}-+-{:-<8}-+-{:-<4}-+-{:-<12}-+-{:-<12}-+-{:-<12}-+-{:-<10}\n",
        "", "", "", "", "", "", ""
    ));
    for r in reports {
        let shed_max = r.rejected_max.map_or_else(|| "-".to_owned(), format_ms);
        out.push_str(&format!(
            "{:<25} | {:>8} | {:>4} | {:>12} | {:>12} | {:>12} | {:>10}\n",
            r.policy.label(),
            r.accepted_count,
            r.shed_count,
            format_ms(r.accepted_p50),
            format_ms(r.accepted_p99),
            format_ms(r.accepted_max),
            shed_max
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn bounded_mailbox_backpressure_vs_load_shedding_spike() {
        let unbounded = run_spike_scenario(IngressPolicy::Unbounded).await;
        let backpressure = run_spike_scenario(IngressPolicy::BoundedBackpressure).await;
        let load_shed = run_spike_scenario(IngressPolicy::BoundedLoadShed).await;
        let reserve_timeout = run_spike_scenario(IngressPolicy::BoundedReserveWithTimeout).await;

        let reports = [
            unbounded.clone(),
            backpressure.clone(),
            load_shed.clone(),
            reserve_timeout.clone(),
        ];

        println!("\n{}", format_summary_table(&reports));
        println!("Additional observability (not in required assertions):");
        for r in &reports {
            println!(
                "  {:<25}: accepted_p95={}, max_queue_wait={}, peak_queued_waiting={}",
                r.policy.label(),
                format_ms(r.accepted_p95),
                format_ms(r.max_queue_wait),
                r.peak_queued_waiting,
            );
        }

        for r in &reports {
            assert_eq!(
                r.actor_processed_count,
                r.accepted_count,
                "actor processed count must match accepted count for {}",
                r.policy.label()
            );
            assert_eq!(
                r.accepted_count + r.shed_count,
                SPIKE_CONCURRENCY,
                "accepted + shed must equal spike concurrency for {}",
                r.policy.label()
            );
        }

        // 1. Unbounded: all succeed, severe queueing tail latency.
        assert_eq!(unbounded.accepted_count, 50);
        assert_eq!(unbounded.shed_count, 0);
        assert!(
            unbounded.accepted_p99 >= Duration::from_millis(400),
            "expected Unbounded accepted_p99 >= 400ms, got {:?}",
            unbounded.accepted_p99
        );

        // 2. BoundedBackpressure: all succeed, memory bounded, tail latency still unbounded.
        assert_eq!(backpressure.accepted_count, 50);
        assert_eq!(backpressure.shed_count, 0);
        assert!(
            backpressure.accepted_p99 >= Duration::from_millis(400),
            "expected BoundedBackpressure accepted_p99 >= 400ms, got {:?}",
            backpressure.accepted_p99
        );

        // 3. BoundedLoadShed: fail-fast overload shedding, predictable accepted SLA.
        assert!(
            (8..=12).contains(&load_shed.accepted_count),
            "expected BoundedLoadShed accepted_count in 8..=12, got {}",
            load_shed.accepted_count
        );
        assert!(
            load_shed.shed_count >= 38,
            "expected BoundedLoadShed shed_count >= 38, got {}",
            load_shed.shed_count
        );
        let load_shed_rejected_max = load_shed
            .rejected_max
            .expect("expected shed requests under BoundedLoadShed");
        assert!(
            load_shed_rejected_max < Duration::from_millis(10),
            "expected BoundedLoadShed shed_max < 10ms, got {:?}",
            load_shed_rejected_max
        );
        assert!(
            load_shed.accepted_max < Duration::from_millis(160),
            "expected BoundedLoadShed accepted_max < 160ms, got {:?}",
            load_shed.accepted_max
        );

        // 4. BoundedReserveWithTimeout: absorbs a tunable burst slice, caps shed latency.
        assert!(
            reserve_timeout.accepted_count > load_shed.accepted_count,
            "expected BoundedReserveWithTimeout accepted_count ({}) > BoundedLoadShed accepted_count ({})",
            reserve_timeout.accepted_count,
            load_shed.accepted_count
        );
        assert!(
            reserve_timeout.accepted_count < 50,
            "expected BoundedReserveWithTimeout accepted_count < 50, got {}",
            reserve_timeout.accepted_count
        );
        let reserve_rejected_max = reserve_timeout
            .rejected_max
            .expect("expected shed requests under BoundedReserveWithTimeout");
        assert!(
            reserve_rejected_max < Duration::from_millis(60),
            "expected BoundedReserveWithTimeout shed_max < 60ms, got {:?}",
            reserve_rejected_max
        );
    }

    fn format_offsets(offsets: &[Duration]) -> String {
        offsets
            .iter()
            .map(|d| format_ms(*d))
            .collect::<Vec<_>>()
            .join(", ")
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn supplementary_r1_r2_r3_r5_r6_r7_r8_diagnostics() {
        let unbounded = run_spike_scenario(IngressPolicy::Unbounded).await;
        let backpressure = run_spike_scenario(IngressPolicy::BoundedBackpressure).await;
        let load_shed = run_spike_scenario(IngressPolicy::BoundedLoadShed).await;
        let reserve_timeout = run_spike_scenario(IngressPolicy::BoundedReserveWithTimeout).await;

        let reports = [&unbounded, &backpressure, &load_shed, &reserve_timeout];

        println!("\n=== R1: Admission Wait vs Queue Wait vs Post-Admission Mailbox Residence ===");
        for r in reports {
            let min_rej = r
                .min_rejected_admission_wait
                .map_or_else(|| "-".to_owned(), format_ms);
            let max_rej = r
                .max_rejected_admission_wait
                .map_or_else(|| "-".to_owned(), format_ms);
            println!(
                "  {:<25}: max_admit={} (acc_max={}, rej_min={}, rej_max={}), max_queue_wait={}, max_mailbox_residence={}",
                r.policy.label(),
                format_ms(r.max_admission_wait),
                format_ms(r.max_accepted_admission_wait),
                min_rej,
                max_rej,
                format_ms(r.max_queue_wait),
                format_ms(r.max_mailbox_residence),
            );
        }

        println!("\n=== R2: Live Request Counts & Sampled Mailbox Depth ===");
        for r in reports {
            println!(
                "  {:<25}: constructed={}, shed_dropped={}, peak_alive={}, alive_end={}, sampled_peak_waiting={}, max_capacity={:?}",
                r.policy.label(),
                r.message_counts.constructed,
                r.message_counts.dropped_on_shed,
                r.message_counts.peak_alive,
                r.message_counts.alive_at_end,
                r.peak_queued_waiting,
                r.channel_max_capacity,
            );
        }

        println!("\n=== R3: Error Kind Counts ===");
        for r in reports {
            println!(
                "  {:<25}: mailbox_full={}, reserve_timeout={}, actor_closed={}",
                r.policy.label(),
                r.error_counts.mailbox_full,
                r.error_counts.reserve_timeout,
                r.error_counts.actor_closed,
            );
        }

        println!("\n=== R5: Barrier Entry Spread & Admission/Dequeue Timeline ===");
        for r in reports {
            println!(
                "  {:<25}: entry_spread={}",
                r.policy.label(),
                format_ms(r.entry_spread),
            );
        }
        println!(
            "  BoundedLoadShed accepted admission offsets ({}): [{}]",
            load_shed.accepted_admission_offsets.len(),
            format_offsets(&load_shed.accepted_admission_offsets),
        );
        println!(
            "  BoundedLoadShed actor dequeue offsets      ({}): [{}]",
            load_shed.actor_dequeue_offsets.len(),
            format_offsets(&load_shed.actor_dequeue_offsets),
        );
        println!(
            "  BoundedReserveWithTimeout admission offsets({}): [{}]",
            reserve_timeout.accepted_admission_offsets.len(),
            format_offsets(&reserve_timeout.accepted_admission_offsets),
        );
        println!(
            "  BoundedReserveWithTimeout dequeue offsets  ({}): [{}]",
            reserve_timeout.actor_dequeue_offsets.len(),
            format_offsets(&reserve_timeout.actor_dequeue_offsets),
        );

        println!("\n=== R6: Measured Actor Service Time (sleep(10ms)) ===");
        for r in reports {
            println!(
                "  {:<25}: min={}, mean={}, max={}",
                r.policy.label(),
                format_ms(r.service_time.min),
                format_ms(r.service_time.mean),
                format_ms(r.service_time.max),
            );
        }

        println!(
            "\n=== R7 (Derived): Callers Exceeding 200ms Upstream Deadline (from recorded latencies) ==="
        );
        for r in reports {
            println!(
                "  {:<25}: {}/{} callers > 200ms",
                r.policy.label(),
                r.exceeded_200ms_count,
                SPIKE_CONCURRENCY,
            );
        }

        println!("\n=== R8: Inner vs Caller-Observed Rejection Max Latency ===");
        for r in reports {
            let inner = r.rejected_max.map_or_else(|| "-".to_owned(), format_ms);
            let outer = r
                .caller_observed_rejected_max
                .map_or_else(|| "-".to_owned(), format_ms);
            println!(
                "  {:<25}: inner_rejected_max={}, caller_observed_rejected_max={}",
                r.policy.label(),
                inner,
                outer,
            );
        }

        // --- R1 assertions ---
        // Threshold: Unbounded max_admission_wait < 20ms.
        // Reasoning: UnboundedSender::send never blocks on actor work; even across 50 tasks waking
        // on 4 threads, enqueueing completes without waiting on the 10ms actor service cycles.
        assert!(
            unbounded.max_admission_wait < Duration::from_millis(20),
            "expected Unbounded max_admission_wait < 20ms, got {:?}",
            unbounded.max_admission_wait
        );

        // Threshold: BoundedBackpressure max_admission_wait >= 350ms.
        // Reasoning: 50 callers hit an 8-slot channel + 1 active actor slot = 9 admitted at once,
        // leaving 41 producers stalled for permits freed at >= 10ms each (>= 410ms floor; 350ms
        // leaves scheduler slack while decisively separating stalled sends from Unbounded < 20ms).
        assert!(
            backpressure.max_admission_wait >= Duration::from_millis(350),
            "expected BoundedBackpressure max_admission_wait >= 350ms, got {:?}",
            backpressure.max_admission_wait
        );

        // Threshold: BoundedLoadShed accepted and rejected max admission waits < 10ms.
        // Reasoning: try_send is strictly non-blocking for both Ok and TrySendError::Full, so
        // neither outcome should wait for even a single 10ms actor work cycle.
        assert!(
            load_shed.max_accepted_admission_wait < Duration::from_millis(10),
            "expected BoundedLoadShed max_accepted_admission_wait < 10ms, got {:?}",
            load_shed.max_accepted_admission_wait
        );
        let load_shed_rej_admit_max = load_shed
            .max_rejected_admission_wait
            .expect("expected rejected requests under BoundedLoadShed");
        assert!(
            load_shed_rej_admit_max < Duration::from_millis(10),
            "expected BoundedLoadShed max_rejected_admission_wait < 10ms, got {:?}",
            load_shed_rej_admit_max
        );

        // Threshold: BoundedReserveWithTimeout accepted max admission wait <= RESERVE_TIMEOUT + 15ms (40ms),
        // and rejected min admission wait >= RESERVE_TIMEOUT (25ms).
        // Reasoning: Accepted callers acquired a permit before the 25ms deadline (+ 15ms slack for
        // wakeup/scheduling between permit grant and timestamp capture); rejected callers timed out
        // only after the full 25ms timeout elapsed.
        assert!(
            reserve_timeout.max_accepted_admission_wait
                <= RESERVE_TIMEOUT + Duration::from_millis(15),
            "expected BoundedReserveWithTimeout max_accepted_admission_wait <= 40ms, got {:?}",
            reserve_timeout.max_accepted_admission_wait
        );
        let reserve_rej_admit_min = reserve_timeout
            .min_rejected_admission_wait
            .expect("expected rejected requests under BoundedReserveWithTimeout");
        assert!(
            reserve_rej_admit_min >= RESERVE_TIMEOUT,
            "expected BoundedReserveWithTimeout min_rejected_admission_wait >= 25ms, got {:?}",
            reserve_rej_admit_min
        );

        // --- R2 assertions ---
        // Thresholds:
        // - Every scenario ends with 0 live requests (no leaks).
        // - Unbounded: 50 constructed, 50 peak alive, sampled peak waiting > 8, max_capacity == None.
        // - BoundedBackpressure: 50 constructed, 50 peak alive (41 live inside parked send().await
        //   futures + 8 buffered + 1 active), sampled peak waiting <= 8, max_capacity == Some(8).
        // - BoundedLoadShed: 50 constructed, shed_dropped == shed_count, sampled peak waiting <= 8,
        //   max_capacity == Some(8).
        // - BoundedReserveWithTimeout: constructed == accepted_count (zero built on timeout),
        //   shed_dropped == 0, peak_alive <= 9 (8 permits + 1 active), sampled peak waiting <= 8,
        //   max_capacity == Some(8).
        for r in reports {
            assert_eq!(
                r.message_counts.alive_at_end,
                0,
                "expected 0 live requests after shutdown for {}",
                r.policy.label()
            );
        }

        assert_eq!(unbounded.message_counts.constructed, SPIKE_CONCURRENCY);
        assert_eq!(unbounded.message_counts.dropped_on_shed, 0);
        assert_eq!(unbounded.message_counts.peak_alive, SPIKE_CONCURRENCY);
        assert_eq!(unbounded.channel_max_capacity, None);
        assert!(
            unbounded.peak_queued_waiting > MAILBOX_CAPACITY,
            "expected Unbounded sampled peak waiting > 8, got {}",
            unbounded.peak_queued_waiting
        );

        assert_eq!(backpressure.message_counts.constructed, SPIKE_CONCURRENCY);
        assert_eq!(backpressure.message_counts.dropped_on_shed, 0);
        assert_eq!(backpressure.message_counts.peak_alive, SPIKE_CONCURRENCY);
        assert_eq!(backpressure.channel_max_capacity, Some(MAILBOX_CAPACITY));
        assert!(
            backpressure.peak_queued_waiting <= MAILBOX_CAPACITY,
            "expected BoundedBackpressure sampled peak waiting <= 8, got {}",
            backpressure.peak_queued_waiting
        );

        assert_eq!(load_shed.message_counts.constructed, SPIKE_CONCURRENCY);
        assert_eq!(
            load_shed.message_counts.dropped_on_shed,
            load_shed.shed_count
        );
        assert_eq!(load_shed.channel_max_capacity, Some(MAILBOX_CAPACITY));
        assert!(
            load_shed.peak_queued_waiting <= MAILBOX_CAPACITY,
            "expected BoundedLoadShed sampled peak waiting <= 8, got {}",
            load_shed.peak_queued_waiting
        );

        assert_eq!(
            reserve_timeout.message_counts.constructed,
            reserve_timeout.accepted_count
        );
        assert_eq!(reserve_timeout.message_counts.dropped_on_shed, 0);
        assert!(
            reserve_timeout.message_counts.peak_alive <= MAILBOX_CAPACITY + 1,
            "expected BoundedReserveWithTimeout peak_alive <= 9, got {}",
            reserve_timeout.message_counts.peak_alive
        );
        assert_eq!(reserve_timeout.channel_max_capacity, Some(MAILBOX_CAPACITY));
        assert!(
            reserve_timeout.peak_queued_waiting <= MAILBOX_CAPACITY,
            "expected BoundedReserveWithTimeout sampled peak waiting <= 8, got {}",
            reserve_timeout.peak_queued_waiting
        );

        // --- R3 assertions ---
        // Reasoning: Actor never drops its receiver early (actor_closed == 0 everywhere);
        // BoundedLoadShed rejects exclusively via MailboxFull; BoundedReserveWithTimeout rejects
        // exclusively via ReserveTimeout.
        for r in reports {
            assert_eq!(
                r.error_counts.actor_closed,
                0,
                "expected 0 ActorClosed errors for {}",
                r.policy.label()
            );
        }
        assert_eq!(unbounded.error_counts.mailbox_full, 0);
        assert_eq!(unbounded.error_counts.reserve_timeout, 0);
        assert_eq!(backpressure.error_counts.mailbox_full, 0);
        assert_eq!(backpressure.error_counts.reserve_timeout, 0);
        assert_eq!(load_shed.error_counts.mailbox_full, load_shed.shed_count);
        assert_eq!(load_shed.error_counts.reserve_timeout, 0);
        assert_eq!(
            reserve_timeout.error_counts.reserve_timeout,
            reserve_timeout.shed_count
        );
        assert_eq!(reserve_timeout.error_counts.mailbox_full, 0);

        // --- R5 structural assertions ---
        for r in reports {
            assert_eq!(r.accepted_admission_offsets.len(), r.accepted_count);
            assert_eq!(r.actor_dequeue_offsets.len(), r.accepted_count);
        }

        // --- R7 derived deadline assertions ---
        // Thresholds: Unbounded and BoundedBackpressure have > 0 callers exceeding 200ms;
        // BoundedLoadShed and BoundedReserveWithTimeout (25ms) have 0 callers exceeding 200ms.
        // Reasoning: At >= 10ms per request, requests beyond the first 20 exceed 200ms under
        // full queueing, whereas shedding caps accepted max under 160ms/185ms and shed max under 60ms.
        assert!(
            unbounded.exceeded_200ms_count > 0,
            "expected Unbounded callers exceeding 200ms > 0"
        );
        assert!(
            backpressure.exceeded_200ms_count > 0,
            "expected BoundedBackpressure callers exceeding 200ms > 0"
        );
        assert_eq!(
            load_shed.exceeded_200ms_count, 0,
            "expected 0 BoundedLoadShed callers exceeding 200ms"
        );
        assert_eq!(
            reserve_timeout.exceeded_200ms_count, 0,
            "expected 0 BoundedReserveWithTimeout callers exceeding 200ms"
        );

        // --- R8 caller-observed rejection latency assertions ---
        // Thresholds: BoundedLoadShed outer rejection max < 10ms; BoundedReserveWithTimeout outer
        // rejection max >= 25ms and < 60ms.
        // Reasoning: Timing the outer submit_request(...).await future includes async return
        // overhead and must still satisfy the fail-fast (< 10ms) and reserve-timeout ([25ms, 60ms)) bounds.
        let load_shed_outer_rej = load_shed
            .caller_observed_rejected_max
            .expect("expected outer rejection latency under BoundedLoadShed");
        assert!(
            load_shed_outer_rej < Duration::from_millis(10),
            "expected BoundedLoadShed caller_observed_rejected_max < 10ms, got {:?}",
            load_shed_outer_rej
        );
        let reserve_outer_rej = reserve_timeout
            .caller_observed_rejected_max
            .expect("expected outer rejection latency under BoundedReserveWithTimeout");
        assert!(
            reserve_outer_rej >= RESERVE_TIMEOUT,
            "expected BoundedReserveWithTimeout caller_observed_rejected_max >= 25ms, got {:?}",
            reserve_outer_rej
        );
        assert!(
            reserve_outer_rej < Duration::from_millis(60),
            "expected BoundedReserveWithTimeout caller_observed_rejected_max < 60ms, got {:?}",
            reserve_outer_rej
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn supplementary_r4_tunable_reserve_windows() {
        let windows = [
            Duration::from_millis(25),
            Duration::from_millis(55),
            Duration::from_millis(105),
            Duration::from_millis(1000),
        ];

        let mut results = Vec::with_capacity(windows.len());
        for w in windows {
            results.push((w, run_reserve_timeout_scenario(w).await));
        }
        let backpressure = run_spike_scenario(IngressPolicy::BoundedBackpressure).await;

        println!("\n=== R4: BoundedReserveWithTimeout Window Sweep vs BoundedBackpressure ===");
        println!(
            "{:<25} | {:>8} | {:>4} | {:>12} | {:>10} | {:>9} | {:>11} | {:>12}",
            "Mode / Window",
            "Accepted",
            "Shed",
            "Accepted Max",
            "Shed Max",
            "Peak Live",
            "Constructed",
            "Max Admit"
        );
        println!(
            "{:-<25}-+-{:-<8}-+-{:-<4}-+-{:-<12}-+-{:-<10}-+-{:-<9}-+-{:-<11}-+-{:-<12}",
            "", "", "", "", "", "", "", ""
        );
        for (w, r) in &results {
            let shed_max = r.rejected_max.map_or_else(|| "-".to_owned(), format_ms);
            println!(
                "{:<25} | {:>8} | {:>4} | {:>12} | {:>10} | {:>9} | {:>11} | {:>12}",
                format!("Reserve({}ms)", w.as_millis()),
                r.accepted_count,
                r.shed_count,
                format_ms(r.accepted_max),
                shed_max,
                r.message_counts.peak_alive,
                r.message_counts.constructed,
                format_ms(r.max_admission_wait),
            );
        }
        println!(
            "{:<25} | {:>8} | {:>4} | {:>12} | {:>10} | {:>9} | {:>11} | {:>12}",
            "BoundedBackpressure",
            backpressure.accepted_count,
            backpressure.shed_count,
            format_ms(backpressure.accepted_max),
            "-",
            backpressure.message_counts.peak_alive,
            backpressure.message_counts.constructed,
            format_ms(backpressure.max_admission_wait),
        );

        let (w25, r25) = &results[0];
        let (w55, r55) = &results[1];
        let (w105, r105) = &results[2];
        let (_w1000, r1000) = &results[3];

        // Threshold: Accepted count strictly increases across 25ms < 55ms < 105ms < 1000ms, and
        // 1000ms sheds nothing (50/50 accepted).
        // Reasoning: Steps of +30ms, +50ms, and +895ms exceed multiple actor completions even at
        // ~14ms/message (macOS), and 1000ms exceeds the full 50-message drain (~560ms Linux, ~691ms macOS).
        assert!(
            r25.accepted_count < r55.accepted_count,
            "expected accepted_count({}) < accepted_count({}): {} vs {}",
            w25.as_millis(),
            w55.as_millis(),
            r25.accepted_count,
            r55.accepted_count
        );
        assert!(
            r55.accepted_count < r105.accepted_count,
            "expected accepted_count({}) < accepted_count({}): {} vs {}",
            w55.as_millis(),
            w105.as_millis(),
            r55.accepted_count,
            r105.accepted_count
        );
        assert!(
            r105.accepted_count < r1000.accepted_count,
            "expected accepted_count({}) < accepted_count(1000): {} vs {}",
            w105.as_millis(),
            r105.accepted_count,
            r1000.accepted_count
        );
        assert_eq!(r1000.accepted_count, SPIKE_CONCURRENCY);
        assert_eq!(r1000.shed_count, 0);

        // Threshold: For every window w, accepted_max < w + 160ms, and for every shedding window,
        // rejections take at least w (both inner and caller-observed) and are exclusively ReserveTimeout.
        // Reasoning: An accepted caller waits at most w for a permit before entering the 8-slot
        // mailbox whose drain is bounded by the prompt's 160ms SLA budget; tokio::time::timeout(w, ..)
        // must not reject before w elapses.
        let mailbox_sla_budget = Duration::from_millis(160);
        for (w, r) in &results {
            assert_eq!(r.error_counts.actor_closed, 0);
            assert_eq!(r.error_counts.mailbox_full, 0);
            assert_eq!(r.error_counts.reserve_timeout, r.shed_count);
            assert_eq!(r.message_counts.constructed, r.accepted_count);
            assert_eq!(r.message_counts.alive_at_end, 0);
            assert!(
                r.accepted_max < *w + mailbox_sla_budget,
                "expected Reserve({}ms) accepted_max < {:?}, got {:?}",
                w.as_millis(),
                *w + mailbox_sla_budget,
                r.accepted_max
            );
            if r.shed_count > 0 {
                let min_rej = r
                    .min_rejected_admission_wait
                    .expect("expected min_rejected_admission_wait when shed_count > 0");
                assert!(
                    min_rej >= *w,
                    "expected Reserve({}ms) min_rejected_admission_wait >= {:?}, got {:?}",
                    w.as_millis(),
                    *w,
                    min_rej
                );
                let outer_rej_max = r
                    .caller_observed_rejected_max
                    .expect("expected caller_observed_rejected_max when shed_count > 0");
                assert!(
                    outer_rej_max >= *w,
                    "expected Reserve({}ms) caller_observed_rejected_max >= {:?}, got {:?}",
                    w.as_millis(),
                    *w,
                    outer_rej_max
                );
            }
        }

        // Threshold: Long-window reserve backpressure (1000ms) constructs all 50 messages over the
        // run but keeps peak simultaneously alive messages <= 9 (8 permits + 1 active), strictly
        // below BoundedBackpressure's 50 peak live messages.
        // Reasoning: tx.reserve().await defers Request construction until a channel permit is held,
        // whereas tx.send(req).await requires callers to construct Request before awaiting a permit.
        assert_eq!(r1000.message_counts.constructed, SPIKE_CONCURRENCY);
        assert!(
            r1000.message_counts.peak_alive <= MAILBOX_CAPACITY + 1,
            "expected Reserve(1000ms) peak_alive <= 9, got {}",
            r1000.message_counts.peak_alive
        );
        assert_eq!(backpressure.message_counts.peak_alive, SPIKE_CONCURRENCY);
        assert!(
            r1000.message_counts.peak_alive < backpressure.message_counts.peak_alive,
            "expected Reserve(1000ms) peak_alive ({}) < BoundedBackpressure peak_alive ({})",
            r1000.message_counts.peak_alive,
            backpressure.message_counts.peak_alive
        );
    }
}
