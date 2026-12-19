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
    /// Test-only command that panics after taking ownership of its reply sender and before
    /// sending a response, proving in-flight commands fail their caller without replay.
    #[cfg(test)]
    PanicInFlight {
        /// Channel whose sender is dropped during unwind without sending a reply.
        reply: oneshot::Sender<u64>,
        /// Shared counter proving how many times the handler ran for this command.
        attempts: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    },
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
                #[cfg(test)]
                Command::PanicInFlight { reply, attempts } => {
                    attempts.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let _taken_reply = reply;
                    panic!("in-flight boom");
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
    use std::future::Future;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    const DEFAULT_CAPACITY: usize = 16;
    const DEFAULT_WINDOW: Duration = Duration::from_secs(60);
    const TEST_TIMEOUT: Duration = Duration::from_secs(5);

    fn default_policy() -> RestartPolicy {
        RestartPolicy::sliding_window(3, DEFAULT_WINDOW)
    }

    async fn await_within_timeout<F: Future>(label: &str, fut: F) -> F::Output {
        tokio::time::timeout(TEST_TIMEOUT, fut)
            .await
            .unwrap_or_else(|_| panic!("timed out after {TEST_TIMEOUT:?} waiting for {label}"))
    }

    async fn send_cmd(tx: &mpsc::Sender<Command>, cmd: Command, label: &str) {
        await_within_timeout(label, tx.send(cmd))
            .await
            .unwrap_or_else(|e| panic!("unexpected SendError for {label}: {e}"));
    }

    async fn increment_and_get(tx: &mpsc::Sender<Command>) -> u64 {
        let (reply_tx, reply_rx) = oneshot::channel();
        send_cmd(
            tx,
            Command::IncrementAndGet { reply: reply_tx },
            "send IncrementAndGet",
        )
        .await;
        await_within_timeout("IncrementAndGet reply", reply_rx)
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

            assert_eq!(
                await_within_timeout("1st reply", r1_rx)
                    .await
                    .expect("1st reply"),
                1
            );
            assert_eq!(
                await_within_timeout("2nd reply", r2_rx)
                    .await
                    .expect("2nd reply"),
                2
            );
            assert_eq!(
                await_within_timeout("3rd reply after panic", r3_rx)
                    .await
                    .expect("3rd reply after panic"),
                1
            );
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

            assert_eq!(
                await_within_timeout("1st reply", r1_rx)
                    .await
                    .expect("1st reply"),
                1
            );
            assert_eq!(
                await_within_timeout("2nd reply", r2_rx)
                    .await
                    .expect("2nd reply"),
                2
            );
            assert_eq!(
                await_within_timeout("3rd reply after panic", r3_rx)
                    .await
                    .expect("3rd reply after panic"),
                1
            );
            assert!(!tx.is_closed(), "Sender must remain connected after panic");
            (tx, handle)
        };

        send_cmd(&tx, Command::Shutdown, "send Shutdown after recovery").await;
        let exit = await_within_timeout("supervisor join", handle)
            .await
            .expect("supervisor task should finish without panicking");
        assert_eq!(exit, SupervisorExit::CleanShutdown { restarts: 1 });
    }

    async fn run_max_restart_intensity_trips_breaker() {
        let (tx, handle) = Supervisor::spawn(DEFAULT_CAPACITY, default_policy());

        for i in 1..=4 {
            send_cmd(
                &tx,
                Command::TriggerPanic,
                &format!("send TriggerPanic #{i}"),
            )
            .await;
        }

        // Wait deterministically on mailbox closure and supervisor exit (bounded by timeout).
        await_within_timeout("tx.closed() after 4th panic", tx.closed()).await;
        let exit = await_within_timeout("supervisor join after 4th panic", handle)
            .await
            .expect("supervisor task should return cleanly after tripping breaker");
        assert_eq!(exit, SupervisorExit::RestartLimitExceeded { restarts: 3 });

        let (reply_tx, _reply_rx) = oneshot::channel();
        let err = await_within_timeout(
            "post-breaker send",
            tx.send(Command::IncrementAndGet { reply: reply_tx }),
        )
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
            send_cmd(
                &tx,
                Command::TriggerPanic,
                &format!("send TriggerPanic #{panic_num}"),
            )
            .await;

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
        send_cmd(&tx, Command::TriggerPanic, "send TriggerPanic #4").await;
        await_within_timeout("tx.closed() after 4th panic", tx.closed()).await;

        let exit = await_within_timeout("supervisor join after 4th panic", handle)
            .await
            .expect("supervisor task should exit cleanly on 4th panic");
        assert_eq!(exit, SupervisorExit::RestartLimitExceeded { restarts: 3 });

        let err = await_within_timeout(
            "5th send after breaker trip",
            tx.send(Command::TriggerPanic),
        )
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

    // --- Additional exit-reason, sliding-window, in-flight, and edge-case tests ---

    #[tokio::test]
    async fn test_clean_shutdown_and_sender_drop_exit_reasons() {
        // Clean shutdown via Command::Shutdown.
        let (tx, handle) = Supervisor::spawn(DEFAULT_CAPACITY, default_policy());
        assert_eq!(increment_and_get(&tx).await, 1);
        send_cmd(&tx, Command::Shutdown, "send Shutdown").await;
        assert_eq!(
            await_within_timeout("join clean shutdown", handle)
                .await
                .expect("join clean shutdown"),
            SupervisorExit::CleanShutdown { restarts: 0 }
        );

        // Clean exit via dropping all senders.
        let (tx, handle) = Supervisor::spawn(DEFAULT_CAPACITY, default_policy());
        assert_eq!(increment_and_get(&tx).await, 1);
        drop(tx);
        assert_eq!(
            await_within_timeout("join mailbox closed", handle)
                .await
                .expect("join mailbox closed"),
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
            send_cmd(&tx, Command::TriggerPanic, "send panic in 1st window").await;
            assert_eq!(increment_and_get(&tx).await, 1);
        }

        // Advance virtual time past the window; previous 3 panics expire.
        tokio::time::advance(window).await;

        // 3 more panics in the new window all restart.
        for _ in 0..3 {
            send_cmd(&tx, Command::TriggerPanic, "send panic in 2nd window").await;
            assert_eq!(increment_and_get(&tx).await, 1);
        }

        // A 4th panic within the new window (7th overall) trips the breaker.
        send_cmd(&tx, Command::TriggerPanic, "send 4th panic in 2nd window").await;
        await_within_timeout("tx.closed() after sliding-window trip", tx.closed()).await;
        assert_eq!(
            await_within_timeout("join after sliding-window trip", handle)
                .await
                .expect("join after sliding-window trip"),
            SupervisorExit::RestartLimitExceeded { restarts: 6 }
        );
    }

    #[tokio::test(start_paused = true)]
    async fn test_sliding_window_staggered_timestamps() {
        let window = Duration::from_secs(10);
        let (tx, handle) =
            Supervisor::spawn(DEFAULT_CAPACITY, RestartPolicy::sliding_window(3, window));

        // t = 0: panic #1 (window: [0]) -> restarts = 1.
        send_cmd(&tx, Command::TriggerPanic, "panic #1 at t=0").await;
        assert_eq!(increment_and_get(&tx).await, 1);

        // t = 9: panics #2 and #3 (window: [0, 9, 9]) -> restarts = 2, 3.
        tokio::time::advance(Duration::from_secs(9)).await;
        send_cmd(&tx, Command::TriggerPanic, "panic #2 at t=9").await;
        assert_eq!(increment_and_get(&tx).await, 1);
        send_cmd(&tx, Command::TriggerPanic, "panic #3 at t=9").await;
        assert_eq!(increment_and_get(&tx).await, 1);

        // t = 10: panic #1 at t=0 expires (10 - 0 >= 10), while panics at t=9 remain.
        // Panic #4 (window: [9, 9, 10]) -> must restart (restarts = 4).
        tokio::time::advance(Duration::from_secs(1)).await;
        send_cmd(&tx, Command::TriggerPanic, "panic #4 at t=10").await;
        assert_eq!(increment_and_get(&tx).await, 1);
        assert!(!tx.is_closed(), "4th panic at t=10 must restart, not trip");

        // Still at t = 10: panic #5 (window: [9, 9, 10, 10], len 4 > 3) -> must trip.
        send_cmd(&tx, Command::TriggerPanic, "panic #5 at t=10").await;
        await_within_timeout("tx.closed() after 5th staggered panic", tx.closed()).await;
        assert_eq!(
            await_within_timeout("join after staggered window trip", handle)
                .await
                .expect("join after staggered window trip"),
            SupervisorExit::RestartLimitExceeded { restarts: 4 }
        );
    }

    #[tokio::test(start_paused = true)]
    async fn test_max_count_policy_does_not_expire_over_time() {
        let (tx, handle) = Supervisor::spawn(DEFAULT_CAPACITY, RestartPolicy::max_restarts(3));

        send_cmd(&tx, Command::TriggerPanic, "lifetime panic #1").await;
        assert_eq!(increment_and_get(&tx).await, 1);
        tokio::time::advance(Duration::from_secs(2 * 3600)).await;

        send_cmd(&tx, Command::TriggerPanic, "lifetime panic #2").await;
        assert_eq!(increment_and_get(&tx).await, 1);
        tokio::time::advance(Duration::from_secs(24 * 3600)).await;

        send_cmd(&tx, Command::TriggerPanic, "lifetime panic #3").await;
        assert_eq!(increment_and_get(&tx).await, 1);
        tokio::time::advance(Duration::from_secs(7 * 24 * 3600)).await;

        send_cmd(&tx, Command::TriggerPanic, "lifetime panic #4").await;
        await_within_timeout("tx.closed() after 4th lifetime panic", tx.closed()).await;
        assert_eq!(
            await_within_timeout("join after max-count trip", handle)
                .await
                .expect("join after max-count trip"),
            SupervisorExit::RestartLimitExceeded { restarts: 3 }
        );
    }

    #[tokio::test(start_paused = true)]
    async fn test_zero_duration_window_prunes_all_prior_panics() {
        // Because `now.saturating_duration_since(oldest) >= Duration::ZERO` is always true,
        // every prior panic timestamp is pruned on each panic, so `recent_panics.len()` is
        // always 1 after pushing `now`. With `max_restarts = 3` (any value >= 1), it never
        // trips even on 10 back-to-back panics at the exact same paused `Instant`.
        let (tx, handle) = Supervisor::spawn(
            DEFAULT_CAPACITY,
            RestartPolicy::sliding_window(3, Duration::ZERO),
        );

        for i in 1..=10 {
            send_cmd(
                &tx,
                Command::TriggerPanic,
                &format!("zero-window panic #{i}"),
            )
            .await;
            assert_eq!(increment_and_get(&tx).await, 1);
        }
        assert!(!tx.is_closed());
        send_cmd(&tx, Command::Shutdown, "shutdown zero-window supervisor").await;
        assert_eq!(
            await_within_timeout("join zero-window max_restarts=3", handle)
                .await
                .expect("join zero-window max_restarts=3"),
            SupervisorExit::CleanShutdown { restarts: 10 }
        );

        // With `max_restarts = 0`, `1 <= 0` is false so the very first panic still trips.
        let (tx, handle) = Supervisor::spawn(
            DEFAULT_CAPACITY,
            RestartPolicy::sliding_window(0, Duration::ZERO),
        );
        send_cmd(&tx, Command::TriggerPanic, "zero-window max=0 panic #1").await;
        await_within_timeout("tx.closed() zero-window max=0", tx.closed()).await;
        assert_eq!(
            await_within_timeout("join zero-window max_restarts=0", handle)
                .await
                .expect("join zero-window max_restarts=0"),
            SupervisorExit::RestartLimitExceeded { restarts: 0 }
        );
    }

    #[tokio::test]
    async fn test_buffered_request_behind_fatal_panic_receives_recv_error() {
        let (tx, supervisor) = Supervisor::new(DEFAULT_CAPACITY, default_policy());
        let (trailing_reply_tx, mut trailing_reply_rx) = oneshot::channel();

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
        await_within_timeout("tx.closed() after fatal panic", tx.closed()).await;

        assert_eq!(
            await_within_timeout("join after fatal panic", handle)
                .await
                .expect("join after fatal panic"),
            SupervisorExit::RestartLimitExceeded { restarts: 3 }
        );
        // Dropping `rx` before returning guarantees the trailing buffered command's reply
        // sender is already closed synchronously when `handle` finishes.
        assert_eq!(
            trailing_reply_rx.try_recv(),
            Err(oneshot::error::TryRecvError::Closed)
        );
    }

    #[tokio::test]
    async fn test_in_flight_panic_drops_reply_without_replay_and_serves_next_command() {
        let (tx, supervisor) = Supervisor::new(DEFAULT_CAPACITY, default_policy());
        let (r1_tx, r1_rx) = oneshot::channel();
        let (r_panic_tx, r_panic_rx) = oneshot::channel();
        let (r2_tx, r2_rx) = oneshot::channel();
        let attempts = Arc::new(AtomicUsize::new(0));

        tx.try_send(Command::IncrementAndGet { reply: r1_tx })
            .expect("buffer Inc #1");
        tx.try_send(Command::PanicInFlight {
            reply: r_panic_tx,
            attempts: Arc::clone(&attempts),
        })
        .expect("buffer PanicInFlight");
        tx.try_send(Command::IncrementAndGet { reply: r2_tx })
            .expect("buffer Inc #2");

        let handle = tokio::spawn(supervisor.run());

        assert_eq!(
            await_within_timeout("reply before in-flight panic", r1_rx)
                .await
                .expect("r1 reply"),
            1
        );
        // The panicked in-flight command drops its reply sender during unwind -> RecvError.
        assert!(
            await_within_timeout("in-flight panic reply error", r_panic_rx)
                .await
                .is_err()
        );
        // The next queued command is served by the reset worker (counter == 1).
        assert_eq!(
            await_within_timeout("reply after in-flight panic", r2_rx)
                .await
                .expect("r2 reply"),
            1
        );
        // The panicked command was consumed once and NOT replayed after restart; also note
        // its external side effect (`attempts`) was not rolled back.
        assert_eq!(attempts.load(Ordering::SeqCst), 1);

        send_cmd(&tx, Command::Shutdown, "shutdown after in-flight panic").await;
        assert_eq!(
            await_within_timeout("join after in-flight panic", handle)
                .await
                .expect("join after in-flight panic"),
            SupervisorExit::CleanShutdown { restarts: 1 }
        );
    }

    #[tokio::test]
    async fn test_multiple_queued_commands_across_panics_preserve_fifo_order() {
        let (tx, supervisor) = Supervisor::new(DEFAULT_CAPACITY, default_policy());
        let (r1_tx, r1_rx) = oneshot::channel();
        let (r2_tx, r2_rx) = oneshot::channel();
        let (r3_tx, r3_rx) = oneshot::channel();
        let (r4_tx, r4_rx) = oneshot::channel();

        // Pre-buffer: Inc, Panic, Inc, Inc, Panic, Inc -> 1 | 1, 2 | 1 with restarts == 2.
        tx.try_send(Command::IncrementAndGet { reply: r1_tx })
            .expect("buffer r1");
        tx.try_send(Command::TriggerPanic).expect("buffer panic #1");
        tx.try_send(Command::IncrementAndGet { reply: r2_tx })
            .expect("buffer r2");
        tx.try_send(Command::IncrementAndGet { reply: r3_tx })
            .expect("buffer r3");
        tx.try_send(Command::TriggerPanic).expect("buffer panic #2");
        tx.try_send(Command::IncrementAndGet { reply: r4_tx })
            .expect("buffer r4");

        let handle = tokio::spawn(supervisor.run());

        assert_eq!(await_within_timeout("r1", r1_rx).await.expect("r1"), 1);
        assert_eq!(await_within_timeout("r2", r2_rx).await.expect("r2"), 1);
        assert_eq!(await_within_timeout("r3", r3_rx).await.expect("r3"), 2);
        assert_eq!(await_within_timeout("r4", r4_rx).await.expect("r4"), 1);

        send_cmd(&tx, Command::Shutdown, "shutdown after FIFO sequence").await;
        assert_eq!(
            await_within_timeout("join after FIFO sequence", handle)
                .await
                .expect("join after FIFO sequence"),
            SupervisorExit::CleanShutdown { restarts: 2 }
        );
    }

    #[tokio::test]
    async fn test_cloned_sender_and_blocked_producer_on_capacity_one_survive_panic() {
        let (tx1, supervisor) = Supervisor::new(1, default_policy());
        let tx2 = tx1.clone();

        // Fill the single slot before spawning so the next send must block on backpressure.
        tx1.try_send(Command::TriggerPanic)
            .expect("fill capacity-1 mailbox");

        let (r_blocked_tx, r_blocked_rx) = oneshot::channel();
        let mut blocked_send = Box::pin(tx2.send(Command::IncrementAndGet {
            reply: r_blocked_tx,
        }));
        assert!(
            futures::poll!(&mut blocked_send).is_pending(),
            "cloned producer must be blocked in send().await on full capacity-1 mailbox"
        );

        let handle = tokio::spawn(supervisor.run());

        await_within_timeout("blocked send on capacity-1 mailbox", blocked_send)
            .await
            .expect("blocked send must succeed across worker panic");
        assert_eq!(
            await_within_timeout("reply to blocked send", r_blocked_rx)
                .await
                .expect("reply to blocked send"),
            1
        );

        // Both the cloned sender and the original sender remain usable after the panic.
        assert_eq!(increment_and_get(&tx2).await, 2);
        assert_eq!(increment_and_get(&tx1).await, 3);

        send_cmd(&tx1, Command::Shutdown, "shutdown capacity-1 supervisor").await;
        assert_eq!(
            await_within_timeout("join capacity-1 supervisor", handle)
                .await
                .expect("join capacity-1 supervisor"),
            SupervisorExit::CleanShutdown { restarts: 1 }
        );
    }

    #[tokio::test]
    async fn test_dropping_all_senders_drains_queued_commands_before_mailbox_closed() {
        // Case 1: queued commands without a panic all drain before MailboxClosed.
        let (tx, supervisor) = Supervisor::new(DEFAULT_CAPACITY, default_policy());
        let (r1_tx, r1_rx) = oneshot::channel();
        let (r2_tx, r2_rx) = oneshot::channel();
        tx.try_send(Command::IncrementAndGet { reply: r1_tx })
            .expect("buffer r1");
        tx.try_send(Command::IncrementAndGet { reply: r2_tx })
            .expect("buffer r2");
        drop(tx);

        let handle = tokio::spawn(supervisor.run());
        assert_eq!(
            await_within_timeout("drain r1", r1_rx).await.expect("r1"),
            1
        );
        assert_eq!(
            await_within_timeout("drain r2", r2_rx).await.expect("r2"),
            2
        );
        assert_eq!(
            await_within_timeout("join drain without panic", handle)
                .await
                .expect("join drain without panic"),
            SupervisorExit::MailboxClosed { restarts: 0 }
        );

        // Case 2: queued commands spanning a panic also drain completely before MailboxClosed.
        let (tx, supervisor) = Supervisor::new(DEFAULT_CAPACITY, default_policy());
        let (r1_tx, r1_rx) = oneshot::channel();
        let (r2_tx, r2_rx) = oneshot::channel();
        tx.try_send(Command::IncrementAndGet { reply: r1_tx })
            .expect("buffer r1");
        tx.try_send(Command::TriggerPanic).expect("buffer panic");
        tx.try_send(Command::IncrementAndGet { reply: r2_tx })
            .expect("buffer r2");
        drop(tx);

        let handle = tokio::spawn(supervisor.run());
        assert_eq!(
            await_within_timeout("drain-across-panic r1", r1_rx)
                .await
                .expect("r1"),
            1
        );
        assert_eq!(
            await_within_timeout("drain-across-panic r2", r2_rx)
                .await
                .expect("r2"),
            1
        );
        assert_eq!(
            await_within_timeout("join drain across panic", handle)
                .await
                .expect("join drain across panic"),
            SupervisorExit::MailboxClosed { restarts: 1 }
        );
    }

    #[tokio::test]
    async fn test_zero_max_restarts_trips_on_first_panic() {
        let (tx, handle) = Supervisor::spawn(DEFAULT_CAPACITY, RestartPolicy::max_restarts(0));
        assert_eq!(increment_and_get(&tx).await, 1);

        send_cmd(
            &tx,
            Command::TriggerPanic,
            "first panic with max_restarts=0",
        )
        .await;
        await_within_timeout("tx.closed() with max_restarts=0", tx.closed()).await;
        assert_eq!(
            await_within_timeout("join with max_restarts=0", handle)
                .await
                .expect("join with max_restarts=0"),
            SupervisorExit::RestartLimitExceeded { restarts: 0 }
        );

        let err = await_within_timeout(
            "post-trip send max_restarts=0",
            tx.send(Command::TriggerPanic),
        )
        .await
        .expect_err("send after 1st panic must fail when max_restarts == 0");
        assert!(matches!(err, mpsc::error::SendError(Command::TriggerPanic)));
    }
}
