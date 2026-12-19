//! Prototype c2: Native Tokio supervisor preserving an `mpsc` mailbox across worker panics.
//!
//! Separates ownership of the mailbox (`tokio::sync::mpsc::Receiver<Command>`) from the
//! mutable actor state (`StatefulWorker`) and runs the worker loop inside
//! `AssertUnwindSafe(...).catch_unwind()`. When the worker panics, the corrupted worker
//! instance unwinds and drops while the supervisor retains `rx`, re-initialises a fresh
//! `StatefulWorker`, and continues draining commands already queued in the channel—until
//! the configured restart intensity limit is exceeded, at which point the supervisor drops
//! `rx` and exits.

use std::collections::VecDeque;
use std::panic::AssertUnwindSafe;
use std::time::Duration;

use futures::FutureExt as _;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::Instant;

/// Commands sent to the supervised worker over its `mpsc` mailbox.
#[derive(Debug)]
pub enum Command {
    /// Increment the worker's counter and return the new value.
    IncrementAndGet {
        /// Channel receiving the incremented counter value.
        reply: oneshot::Sender<u64>,
    },
    /// Deliberately panic inside the worker to exercise supervision.
    TriggerPanic,
    /// Request a clean shutdown of the worker and its supervisor.
    Shutdown,
}

/// Reason the inner [`StatefulWorker`] loop returned without panicking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerExit {
    /// Received [`Command::Shutdown`].
    Shutdown,
    /// All [`mpsc::Sender`] handles were dropped and the mailbox drained.
    MailboxClosed,
}

/// Reason a [`Supervisor`] task terminated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupervisorExit {
    /// The worker handled [`Command::Shutdown`] and exited cleanly.
    CleanShutdown {
        /// Number of panic-induced restarts that occurred prior to shutdown.
        restarts: usize,
    },
    /// All senders were dropped and the mailbox drained cleanly.
    MailboxClosed {
        /// Number of panic-induced restarts that occurred prior to closure.
        restarts: usize,
    },
    /// A worker panic exceeded the configured restart intensity limit; the supervisor
    /// dropped `rx` and stopped restarting.
    RestartLimitExceeded {
        /// Number of restarts performed before the fatal panic tripped the breaker.
        restarts: usize,
    },
}

/// Restart intensity configuration for [`Supervisor`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestartPolicy {
    /// Maximum number of panics that trigger a restart. The `(max_restarts + 1)`-th
    /// panic (within `window`, if configured) trips the breaker and stops the supervisor.
    pub max_restarts: usize,
    /// Optional sliding window for counting panics. `None` enforces a total lifetime cap.
    pub window: Option<Duration>,
}

impl RestartPolicy {
    /// Allow at most `max_restarts` restarts within any sliding `window`.
    #[must_use]
    pub const fn sliding_window(max_restarts: usize, window: Duration) -> Self {
        Self {
            max_restarts,
            window: Some(window),
        }
    }

    /// Allow at most `max_restarts` restarts over the entire lifetime of the supervisor.
    #[must_use]
    pub const fn max_restarts(max_restarts: usize) -> Self {
        Self {
            max_restarts,
            window: None,
        }
    }
}

/// Actor holding mutable state (`counter`) that borrows the mailbox receiver from its supervisor.
#[derive(Debug, Default)]
pub struct StatefulWorker {
    counter: u64,
}

impl StatefulWorker {
    /// Construct a fresh worker with `counter = 0`.
    #[must_use]
    pub const fn new() -> Self {
        Self { counter: 0 }
    }

    /// Current counter value.
    #[must_use]
    pub const fn counter(&self) -> u64 {
        self.counter
    }

    /// Poll commands from `rx` until [`Command::Shutdown`] or channel closure.
    ///
    /// # Panics
    ///
    /// Explicitly calls `panic!("boom")` when receiving [`Command::TriggerPanic`].
    pub async fn run(&mut self, rx: &mut mpsc::Receiver<Command>) -> WorkerExit {
        while let Some(cmd) = rx.recv().await {
            match cmd {
                Command::IncrementAndGet { reply } => {
                    self.counter += 1;
                    // Ignore SendError if the caller already dropped its oneshot receiver.
                    let _ = reply.send(self.counter);
                }
                Command::TriggerPanic => {
                    panic!("boom");
                }
                Command::Shutdown => {
                    return WorkerExit::Shutdown;
                }
            }
        }
        WorkerExit::MailboxClosed
    }
}

/// Supervisor owning the `mpsc::Receiver<Command>` and restarting [`StatefulWorker`] on panics.
#[derive(Debug)]
pub struct Supervisor {
    rx: mpsc::Receiver<Command>,
    policy: RestartPolicy,
    recent_panics: VecDeque<Instant>,
}

impl Supervisor {
    /// Create a mailbox channel of `capacity` and a [`Supervisor`] ready to be spawned.
    #[must_use]
    pub fn new(capacity: usize, policy: RestartPolicy) -> (mpsc::Sender<Command>, Self) {
        let (tx, rx) = mpsc::channel(capacity);
        let supervisor = Self {
            rx,
            policy,
            recent_panics: VecDeque::new(),
        };
        (tx, supervisor)
    }

    /// Create a mailbox channel and immediately spawn the [`Supervisor`] on the current Tokio runtime.
    #[must_use]
    pub fn spawn(
        capacity: usize,
        policy: RestartPolicy,
    ) -> (mpsc::Sender<Command>, JoinHandle<SupervisorExit>) {
        let (tx, supervisor) = Self::new(capacity, policy);
        let handle = tokio::spawn(supervisor.run());
        (tx, handle)
    }

    /// Run the supervision loop until clean shutdown, mailbox exhaustion, or restart limit exceeded.
    pub async fn run(mut self) -> SupervisorExit {
        let mut restarts: usize = 0;

        loop {
            // `AssertUnwindSafe` is required because `&mut mpsc::Receiver<Command>` is not
            // `UnwindSafe`. Here `rx.recv().await` finishes popping a command before user code
            // runs, so `rx` is quiescent when `TriggerPanic` unwinds.
            let outcome = AssertUnwindSafe(async {
                let mut worker = StatefulWorker::new();
                worker.run(&mut self.rx).await
            })
            .catch_unwind()
            .await;

            match outcome {
                Ok(WorkerExit::Shutdown) => return SupervisorExit::CleanShutdown { restarts },
                Ok(WorkerExit::MailboxClosed) => {
                    return SupervisorExit::MailboxClosed { restarts };
                }
                Err(_panic_payload) if self.record_panic_and_allow_restart() => {
                    restarts += 1;
                }
                Err(_panic_payload) => {
                    // Explicitly drop `rx` so all senders immediately observe channel closure.
                    drop(self.rx);
                    return SupervisorExit::RestartLimitExceeded { restarts };
                }
            }
        }
    }

    fn record_panic_and_allow_restart(&mut self) -> bool {
        let now = Instant::now();
        if let Some(window) = self.policy.window {
            while self
                .recent_panics
                .front()
                .is_some_and(|&oldest| now.saturating_duration_since(oldest) >= window)
            {
                self.recent_panics.pop_front();
            }
        }
        self.recent_panics.push_back(now);
        self.recent_panics.len() <= self.policy.max_restarts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT_CAPACITY: usize = 16;
    const DEFAULT_WINDOW: Duration = Duration::from_secs(60);

    fn default_policy() -> RestartPolicy {
        RestartPolicy::sliding_window(3, DEFAULT_WINDOW)
    }

    async fn increment_and_get(tx: &mpsc::Sender<Command>) -> u64 {
        let (reply_tx, reply_rx) = oneshot::channel();
        tx.send(Command::IncrementAndGet { reply: reply_tx })
            .await
            .expect("mailbox should be open");
        reply_rx
            .await
            .expect("worker should reply to IncrementAndGet")
    }

    async fn run_mailbox_survives_panic_and_resets_state(enqueue_before_spawn: bool) {
        let (tx, handle) = if enqueue_before_spawn {
            let (tx, supervisor) = Supervisor::new(DEFAULT_CAPACITY, default_policy());
            let (r1_tx, r1_rx) = oneshot::channel();
            let (r2_tx, r2_rx) = oneshot::channel();
            let (r3_tx, r3_rx) = oneshot::channel();

            // Enqueue all four commands synchronously before spawning so all four are
            // provably buffered in the mailbox prior to the worker's first poll on any
            // runtime flavour (including multi_thread).
            tx.try_send(Command::IncrementAndGet { reply: r1_tx })
                .expect("enqueue 1st IncrementAndGet");
            tx.try_send(Command::IncrementAndGet { reply: r2_tx })
                .expect("enqueue 2nd IncrementAndGet");
            tx.try_send(Command::TriggerPanic)
                .expect("enqueue TriggerPanic");
            tx.try_send(Command::IncrementAndGet { reply: r3_tx })
                .expect("enqueue 3rd IncrementAndGet");

            let handle = tokio::spawn(supervisor.run());

            assert_eq!(r1_rx.await.expect("1st reply"), 1);
            assert_eq!(r2_rx.await.expect("2nd reply"), 2);
            assert_eq!(r3_rx.await.expect("3rd reply after panic"), 1);
            assert!(!tx.is_closed(), "Sender must remain connected after panic");
            (tx, handle)
        } else {
            let (tx, handle) = Supervisor::spawn(DEFAULT_CAPACITY, default_policy());
            let (r1_tx, r1_rx) = oneshot::channel();
            let (r2_tx, r2_rx) = oneshot::channel();
            let (r3_tx, r3_rx) = oneshot::channel();

            // Enqueue all four commands synchronously with zero `.await` points between them.
            tx.try_send(Command::IncrementAndGet { reply: r1_tx })
                .expect("enqueue 1st IncrementAndGet");
            tx.try_send(Command::IncrementAndGet { reply: r2_tx })
                .expect("enqueue 2nd IncrementAndGet");
            tx.try_send(Command::TriggerPanic)
                .expect("enqueue TriggerPanic");
            tx.try_send(Command::IncrementAndGet { reply: r3_tx })
                .expect("enqueue 3rd IncrementAndGet");

            assert_eq!(r1_rx.await.expect("1st reply"), 1);
            assert_eq!(r2_rx.await.expect("2nd reply"), 2);
            assert_eq!(r3_rx.await.expect("3rd reply after panic"), 1);
            assert!(!tx.is_closed(), "Sender must remain connected after panic");
            (tx, handle)
        };

        tx.send(Command::Shutdown)
            .await
            .expect("send Shutdown after recovery");
        let exit = handle
            .await
            .expect("supervisor task should finish without panicking");
        assert_eq!(exit, SupervisorExit::CleanShutdown { restarts: 1 });
    }

    async fn run_max_restart_intensity_trips_breaker() {
        let (tx, handle) = Supervisor::spawn(DEFAULT_CAPACITY, default_policy());

        for i in 1..=4 {
            tx.send(Command::TriggerPanic)
                .await
                .unwrap_or_else(|e| panic!("TriggerPanic #{i} send unexpectedly failed: {e}"));
        }

        // Wait deterministically on mailbox closure and supervisor exit rather than sleeping.
        tx.closed().await;
        let exit = handle
            .await
            .expect("supervisor task should return cleanly after tripping breaker");
        assert_eq!(exit, SupervisorExit::RestartLimitExceeded { restarts: 3 });

        let (reply_tx, _reply_rx) = oneshot::channel();
        let err = tx
            .send(Command::IncrementAndGet { reply: reply_tx })
            .await
            .expect_err("subsequent send must fail with SendError once breaker trips");
        assert!(matches!(
            err,
            mpsc::error::SendError(Command::IncrementAndGet { .. })
        ));
    }

    async fn run_off_by_one_serves_after_first_three_panics_and_stops_on_fourth() {
        let (tx, handle) = Supervisor::spawn(DEFAULT_CAPACITY, default_policy());

        // Establish non-zero state before any panic.
        assert_eq!(increment_and_get(&tx).await, 1);
        assert_eq!(increment_and_get(&tx).await, 2);

        // Panics 1, 2, and 3 must each restart the worker cleanly and keep serving.
        for panic_num in 1..=3 {
            tx.send(Command::TriggerPanic)
                .await
                .unwrap_or_else(|e| panic!("send TriggerPanic #{panic_num}: {e}"));

            assert_eq!(
                increment_and_get(&tx).await,
                1,
                "counter must reset to 1 after panic #{panic_num}"
            );
            assert_eq!(
                increment_and_get(&tx).await,
                2,
                "worker must continue incrementing normally after panic #{panic_num}"
            );
            assert!(
                !tx.is_closed(),
                "mailbox must remain open after panic #{panic_num}"
            );
            assert!(
                !handle.is_finished(),
                "supervisor must still be running after panic #{panic_num}"
            );
        }

        // Panic 4 exceeds max_restarts = 3 and must close the mailbox and terminate the supervisor.
        tx.send(Command::TriggerPanic)
            .await
            .expect("send TriggerPanic #4");
        tx.closed().await;

        let exit = handle
            .await
            .expect("supervisor task should exit cleanly on 4th panic");
        assert_eq!(exit, SupervisorExit::RestartLimitExceeded { restarts: 3 });

        let err = tx
            .send(Command::TriggerPanic)
            .await
            .expect_err("5th send must return Err(SendError)");
        assert!(matches!(err, mpsc::error::SendError(Command::TriggerPanic)));
    }

    // --- Required prompt tests (default #[tokio::test] = current_thread) ---

    #[tokio::test]
    async fn test_mailbox_survives_panic_and_resets_state() {
        run_mailbox_survives_panic_and_resets_state(false).await;
    }

    #[tokio::test]
    async fn test_max_restart_intensity_trips_breaker() {
        run_max_restart_intensity_trips_breaker().await;
    }

    // --- Manager's addition: off-by-one proof (current_thread) ---

    #[tokio::test]
    async fn test_off_by_one_serves_after_first_three_panics_and_stops_on_fourth() {
        run_off_by_one_serves_after_first_three_panics_and_stops_on_fourth().await;
    }

    // --- Multi-thread runtime flavour comparisons ---

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_mailbox_survives_panic_and_resets_state_multi_thread_live_burst() {
        run_mailbox_survives_panic_and_resets_state(false).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_mailbox_survives_panic_and_resets_state_multi_thread_pre_buffered() {
        run_mailbox_survives_panic_and_resets_state(true).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_max_restart_intensity_trips_breaker_multi_thread() {
        run_max_restart_intensity_trips_breaker().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn test_off_by_one_serves_after_first_three_panics_and_stops_on_fourth_multi_thread() {
        run_off_by_one_serves_after_first_three_panics_and_stops_on_fourth().await;
    }

    // --- Additional exit-reason and sliding-window proofs ---

    #[tokio::test]
    async fn test_clean_shutdown_and_sender_drop_exit_reasons() {
        // Clean shutdown via Command::Shutdown.
        let (tx, handle) = Supervisor::spawn(DEFAULT_CAPACITY, default_policy());
        assert_eq!(increment_and_get(&tx).await, 1);
        tx.send(Command::Shutdown).await.expect("send Shutdown");
        assert_eq!(
            handle.await.expect("join clean shutdown"),
            SupervisorExit::CleanShutdown { restarts: 0 }
        );

        // Clean exit via dropping all senders.
        let (tx, handle) = Supervisor::spawn(DEFAULT_CAPACITY, default_policy());
        assert_eq!(increment_and_get(&tx).await, 1);
        drop(tx);
        assert_eq!(
            handle.await.expect("join mailbox closed"),
            SupervisorExit::MailboxClosed { restarts: 0 }
        );
    }

    #[tokio::test(start_paused = true)]
    async fn test_sliding_window_expires_old_panics_deterministically() {
        let window = Duration::from_secs(10);
        let (tx, handle) =
            Supervisor::spawn(DEFAULT_CAPACITY, RestartPolicy::sliding_window(3, window));

        // 3 panics at t = 0 all restart.
        for _ in 0..3 {
            tx.send(Command::TriggerPanic).await.expect("send panic");
            assert_eq!(increment_and_get(&tx).await, 1);
        }

        // Advance virtual time past the window; previous 3 panics expire.
        tokio::time::advance(window).await;

        // 3 more panics in the new window all restart.
        for _ in 0..3 {
            tx.send(Command::TriggerPanic).await.expect("send panic");
            assert_eq!(increment_and_get(&tx).await, 1);
        }

        // A 4th panic within the new window (7th overall) trips the breaker.
        tx.send(Command::TriggerPanic)
            .await
            .expect("send 4th panic in new window");
        tx.closed().await;
        assert_eq!(
            handle.await.expect("join after sliding-window trip"),
            SupervisorExit::RestartLimitExceeded { restarts: 6 }
        );
    }

    #[tokio::test(start_paused = true)]
    async fn test_max_count_policy_does_not_expire_over_time() {
        let (tx, handle) = Supervisor::spawn(DEFAULT_CAPACITY, RestartPolicy::max_restarts(3));

        for _ in 0..3 {
            tx.send(Command::TriggerPanic).await.expect("send panic");
            assert_eq!(increment_and_get(&tx).await, 1);
        }

        tokio::time::advance(Duration::from_secs(3600)).await;

        tx.send(Command::TriggerPanic)
            .await
            .expect("send 4th lifetime panic");
        tx.closed().await;
        assert_eq!(
            handle.await.expect("join after max-count trip"),
            SupervisorExit::RestartLimitExceeded { restarts: 3 }
        );
    }

    #[tokio::test]
    async fn test_buffered_request_behind_fatal_panic_receives_recv_error() {
        let (tx, supervisor) = Supervisor::new(DEFAULT_CAPACITY, default_policy());
        let (trailing_reply_tx, trailing_reply_rx) = oneshot::channel();

        // Buffer 4 panics followed by an IncrementAndGet before starting the supervisor.
        for _ in 0..4 {
            tx.try_send(Command::TriggerPanic)
                .expect("buffer TriggerPanic");
        }
        tx.try_send(Command::IncrementAndGet {
            reply: trailing_reply_tx,
        })
        .expect("buffer trailing IncrementAndGet");

        let handle = tokio::spawn(supervisor.run());
        tx.closed().await;

        assert_eq!(
            handle.await.expect("join after fatal panic"),
            SupervisorExit::RestartLimitExceeded { restarts: 3 }
        );
        // Dropping `rx` must drop the unread buffered command and fail its oneshot caller
        // immediately rather than hanging.
        assert!(trailing_reply_rx.await.is_err());
    }
}
