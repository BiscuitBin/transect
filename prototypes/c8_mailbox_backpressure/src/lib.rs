#![forbid(unsafe_code)]

use std::fmt;
use std::sync::Arc;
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

/// Metrics returned by `OrderProcessorActor` when a request finishes processing.
#[derive(Debug, Clone, Copy)]
pub struct ActorMetrics {
    pub queue_wait: Duration,
}

/// Request message sent into `OrderProcessorActor`.
#[derive(Debug)]
pub struct Request {
    pub id: usize,
    pub enqueued_at: Instant,
    pub reply: oneshot::Sender<ActorMetrics>,
}

/// Successful client-observed outcome from `submit_request`.
#[derive(Debug, Clone, Copy)]
pub struct RequestOutcome {
    pub id: usize,
    pub end_to_end: Duration,
    pub queue_wait: Duration,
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

/// Client handle paired with an `OrderProcessorActor` inbox.
#[derive(Debug, Clone)]
pub enum PolicyHandle {
    Unbounded(mpsc::UnboundedSender<Request>),
    BoundedBackpressure(mpsc::Sender<Request>),
    BoundedLoadShed(mpsc::Sender<Request>),
    BoundedReserveWithTimeout {
        tx: mpsc::Sender<Request>,
        timeout: Duration,
    },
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
#[derive(Debug, Clone, Copy)]
pub struct ActorSummary {
    pub processed_count: usize,
    /// Peak number of messages observed waiting in the channel immediately after
    /// the actor dequeued one active request.
    pub peak_queued_waiting: usize,
}

/// Single stateful Tokio actor processing one request at a time with fixed work latency.
pub struct OrderProcessorActor {
    inbox: ActorInbox,
    work_duration: Duration,
}

impl OrderProcessorActor {
    /// Creates an actor and matching client handle for the given policy.
    #[must_use]
    pub fn with_policy(policy: IngressPolicy) -> (Self, PolicyHandle) {
        match policy {
            IngressPolicy::Unbounded => {
                let (tx, rx) = mpsc::unbounded_channel();
                (
                    Self {
                        inbox: ActorInbox::Unbounded(rx),
                        work_duration: ACTOR_WORK_DURATION,
                    },
                    PolicyHandle::Unbounded(tx),
                )
            }
            IngressPolicy::BoundedBackpressure => {
                let (tx, rx) = mpsc::channel(MAILBOX_CAPACITY);
                (
                    Self {
                        inbox: ActorInbox::Bounded(rx),
                        work_duration: ACTOR_WORK_DURATION,
                    },
                    PolicyHandle::BoundedBackpressure(tx),
                )
            }
            IngressPolicy::BoundedLoadShed => {
                let (tx, rx) = mpsc::channel(MAILBOX_CAPACITY);
                (
                    Self {
                        inbox: ActorInbox::Bounded(rx),
                        work_duration: ACTOR_WORK_DURATION,
                    },
                    PolicyHandle::BoundedLoadShed(tx),
                )
            }
            IngressPolicy::BoundedReserveWithTimeout => {
                let (tx, rx) = mpsc::channel(MAILBOX_CAPACITY);
                (
                    Self {
                        inbox: ActorInbox::Bounded(rx),
                        work_duration: ACTOR_WORK_DURATION,
                    },
                    PolicyHandle::BoundedReserveWithTimeout {
                        tx,
                        timeout: RESERVE_TIMEOUT,
                    },
                )
            }
        }
    }

    /// Runs the actor loop until all client handles are dropped.
    pub async fn run(mut self) -> ActorSummary {
        let mut processed_count = 0usize;
        let mut peak_queued_waiting = 0usize;

        while let Some(req) = self.inbox.recv().await {
            peak_queued_waiting = peak_queued_waiting.max(self.inbox.len());
            let queue_wait = req.enqueued_at.elapsed();
            tokio::time::sleep(self.work_duration).await;
            peak_queued_waiting = peak_queued_waiting.max(self.inbox.len());
            let _ = req.reply.send(ActorMetrics { queue_wait });
            processed_count += 1;
        }

        ActorSummary {
            processed_count,
            peak_queued_waiting,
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

    match policy_handle {
        PolicyHandle::Unbounded(tx) => {
            let (reply_tx, reply_rx) = oneshot::channel();
            let req = Request {
                id,
                enqueued_at: Instant::now(),
                reply: reply_tx,
            };
            tx.send(req).map_err(|_| OverloadError::ActorClosed {
                latency: started_at.elapsed(),
            })?;
            let metrics = reply_rx.await.map_err(|_| OverloadError::ActorClosed {
                latency: started_at.elapsed(),
            })?;
            Ok(RequestOutcome {
                id,
                end_to_end: started_at.elapsed(),
                queue_wait: metrics.queue_wait,
            })
        }
        PolicyHandle::BoundedBackpressure(tx) => {
            let (reply_tx, reply_rx) = oneshot::channel();
            let req = Request {
                id,
                enqueued_at: Instant::now(),
                reply: reply_tx,
            };
            tx.send(req).await.map_err(|_| OverloadError::ActorClosed {
                latency: started_at.elapsed(),
            })?;
            let metrics = reply_rx.await.map_err(|_| OverloadError::ActorClosed {
                latency: started_at.elapsed(),
            })?;
            Ok(RequestOutcome {
                id,
                end_to_end: started_at.elapsed(),
                queue_wait: metrics.queue_wait,
            })
        }
        PolicyHandle::BoundedLoadShed(tx) => {
            let (reply_tx, reply_rx) = oneshot::channel();
            let req = Request {
                id,
                enqueued_at: Instant::now(),
                reply: reply_tx,
            };
            match tx.try_send(req) {
                Ok(()) => {}
                Err(mpsc::error::TrySendError::Full(_)) => {
                    return Err(OverloadError::MailboxFull {
                        latency: started_at.elapsed(),
                    });
                }
                Err(mpsc::error::TrySendError::Closed(_)) => {
                    return Err(OverloadError::ActorClosed {
                        latency: started_at.elapsed(),
                    });
                }
            }
            let metrics = reply_rx.await.map_err(|_| OverloadError::ActorClosed {
                latency: started_at.elapsed(),
            })?;
            Ok(RequestOutcome {
                id,
                end_to_end: started_at.elapsed(),
                queue_wait: metrics.queue_wait,
            })
        }
        PolicyHandle::BoundedReserveWithTimeout { tx, timeout } => {
            match tokio::time::timeout(*timeout, tx.reserve()).await {
                Ok(Ok(permit)) => {
                    // Allocate oneshot and construct Request only after acquiring a permit,
                    // avoiding message construction/drop churn on timeout.
                    let (reply_tx, reply_rx) = oneshot::channel();
                    let req = Request {
                        id,
                        enqueued_at: Instant::now(),
                        reply: reply_tx,
                    };
                    permit.send(req);
                    let metrics = reply_rx.await.map_err(|_| OverloadError::ActorClosed {
                        latency: started_at.elapsed(),
                    })?;
                    Ok(RequestOutcome {
                        id,
                        end_to_end: started_at.elapsed(),
                        queue_wait: metrics.queue_wait,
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

/// Aggregated metrics from a single spike scenario run.
#[derive(Debug, Clone)]
pub struct ScenarioReport {
    pub policy: IngressPolicy,
    pub accepted_count: usize,
    pub shed_count: usize,
    pub accepted_p50: Duration,
    pub accepted_p95: Duration,
    pub accepted_p99: Duration,
    pub accepted_max: Duration,
    pub rejected_max: Option<Duration>,
    pub max_queue_wait: Duration,
    pub peak_queued_waiting: usize,
    pub actor_processed_count: usize,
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
    let (actor, handle) = OrderProcessorActor::with_policy(policy);
    let actor_task = tokio::spawn(actor.run());

    let barrier = Arc::new(Barrier::new(SPIKE_CONCURRENCY));
    let mut join_set = JoinSet::new();

    for id in 0..SPIKE_CONCURRENCY {
        let handle = handle.clone();
        let barrier = Arc::clone(&barrier);
        join_set.spawn(async move {
            barrier.wait().await;
            submit_request(&handle, id).await
        });
    }
    drop(handle);

    let mut accepted_latencies = Vec::with_capacity(SPIKE_CONCURRENCY);
    let mut rejected_latencies = Vec::new();
    let mut max_queue_wait = Duration::ZERO;

    while let Some(joined) = join_set.join_next().await {
        let outcome = joined.expect("client task panicked");
        match outcome {
            Ok(ok) => {
                accepted_latencies.push(ok.end_to_end);
                if ok.queue_wait > max_queue_wait {
                    max_queue_wait = ok.queue_wait;
                }
            }
            Err(err) => {
                rejected_latencies.push(err.latency());
            }
        }
    }

    let actor_summary = actor_task.await.expect("actor task panicked");

    accepted_latencies.sort_unstable();
    rejected_latencies.sort_unstable();

    let accepted_count = accepted_latencies.len();
    let shed_count = rejected_latencies.len();

    ScenarioReport {
        policy,
        accepted_count,
        shed_count,
        accepted_p50: percentile(&accepted_latencies, 50.0),
        accepted_p95: percentile(&accepted_latencies, 95.0),
        accepted_p99: percentile(&accepted_latencies, 99.0),
        accepted_max: accepted_latencies.last().copied().unwrap_or(Duration::ZERO),
        rejected_max: rejected_latencies.last().copied(),
        max_queue_wait,
        peak_queued_waiting: actor_summary.peak_queued_waiting,
        actor_processed_count: actor_summary.processed_count,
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
}
