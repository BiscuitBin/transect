# Experiment Plan

This plan covers cards `k01` and `k08` on branch `repro/g7`, written and pushed before running any experiment.

## Shared Infrastructure and Logging

- **Toolchain:** Rust `1.99.1` via `rust-toolchain.toml`.
- **Isolated crates:** `k01/` and `k08/` are separate Cargo packages, each with its own `[workspace]` table and committed `Cargo.lock`.
- **Raw log wrapper (`scripts/run_logged.sh`):** One POSIX-compatible script runs every experiment command, capturing complete unedited stdout+stderr to `logs/<card>/<run_name>.log`.
  - Header printed before running: exact command, git commit SHA, ISO-8601 UTC date/time, OS and kernel (`uname -a`), CPU model, core count, memory summary, load average, `rustc --version`.
  - Footer printed after running: exit code and ending load average.
  - Portable across Linux and macOS (Apple silicon) so the same script or per-card `./k01/run.sh` and `./k08/run.sh` (listed in `MAC.md`) work identically on both platforms, write only inside their own directory or `$TMPDIR`, and finish within ~10 minutes after compilation.
- **No concurrent load:** Experiments run one at a time with no unrelated background jobs running.

---

## Card k01: Two Actors That Call Each Other

### Design

- **Dependencies & build:** `tokio = "=1.54.2"` (`rt-multi-thread`, `sync`, `time`, `macros`), no actor framework. Built and run with the `dev` profile (debug build).
- **Runtime:** `tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()`.
- **Actor structure:** Each of the two actors (`A` and `B`) is a single spawned Tokio task owning a `tokio::sync::mpsc::Receiver<Msg>` with capacity `4`. Its loop processes one message completely before receiving the next (`while let Some(msg) = rx.recv().await`).
- **Messages:**
  - `Trigger { reply: oneshot::Sender<TriggerOutcome> }`: sends `Query { reply: qtx }` to the peer actor's `mpsc::Sender`, awaits `qrx` inside the handler (unbounded in Parts A and B; wrapped in `tokio::time::timeout(Duration::from_millis(40), qrx)` in Part C), then sends the result (`Ok(peer_token)` or, on timeout in Part C, `Err(TriggerError::PeerTimedOut)`) on `reply`.
  - `Query { reply: oneshot::Sender<u64> }`: immediately replies with the actor's token.
- **Trial lifecycle:** Fresh pair of actors spawned for every trial. After all observations for a trial are finished, both actor `JoinHandle`s are aborted (`abort()`) and awaited (`let _ = handle.await;`) before starting the next trial. Aborting after the observation window cleanly breaks both the mutual `mpsc::Sender` reference cycle and any deadlocked `oneshot::Receiver::await`, guaranteeing no tasks leak across trials.
- **Trigger release:** Two spawned caller tasks synchronize on an `Arc<tokio::sync::Barrier>::new(2)` and immediately send one `Trigger` to Actor A and one `Trigger` to Actor B respectively.

### Parts and Repetitions

1. **Part A — Ordinary timing:**
   - Nothing inside the actors is synchronised.
   - **5 runs × 2,000 trials/run = 10,000 trials** total.
   - **Observation window:** `35 ms` per trial (exceeds the 30 ms minimum; even in the worst case of 100% stalling, 10,000 × 35 ms = 350 s, keeping the total Mac run comfortably under 10 minutes).
   - **How we distinguish "will never complete" from "slow":**
     1. *Wait-cycle state probe at timeout:* Each actor writes a single `Relaxed` `AtomicU8` phase immediately before awaiting `qrx` (`AwaitingPeerReply`) and clears it upon waking. At window expiry, we read both actors' phases and both bounded channels' occupancy (`max_capacity() - capacity()`). If both actors are in `AwaitingPeerReply` and both peer mailboxes contain 1 unread `Query`, the two tasks form a closed wait-for cycle that cannot make progress in any finite time.
     2. *Completion latency distribution:* Record min, median, p95, p99, and max completion latency across all completing trials to inspect the separation between normal completion and the 35 ms window.
     3. *Extended long-watch subsample:* In each run, for the first **3** trials that exceed 35 ms (up to 15 trials across 5 runs), continue watching up to **3,000 ms (3 s)** before aborting, recording whether any complete between 35 ms and 3,000 ms.

2. **Part B — Forced overlap:**
   - Identical to Part A, except each actor's `Trigger` handler awaits a shared `Arc<tokio::sync::Barrier>::new(2)` before sending `Query` to its peer.
   - **200 trials** total: the first **5 trials** are watched for **5,000 ms (5 s)** ("in a few of them, watch for several seconds"); the remaining **195 trials** use the **35 ms** observation window. We report both the 5 long-watch trials separately and all 200 trials pooled, along with the wait-cycle state probe.

3. **Part C — A bound on the wait:**
   - Identical to Part B, except each actor wraps `qrx` in `tokio::time::timeout(Duration::from_millis(40), qrx)` and replies `Err(TriggerError::PeerTimedOut)` on expiry. The shared barrier is stored in `Option<Arc<Barrier>>` and consumed via `.take()` on the first `Trigger` so any later `Trigger` does not wait at it.
   - **200 trials** total, each with a `500 ms` outer harness safeguard timeout to catch any unexpected hang.
   - Per trial we record:
     - Counts of outside callers receiving `Ok(answer)` vs `Err(TriggerError::PeerTimedOut)` vs harness timeout: `(2 answers / 0 errors)`, `(1 answer / 1 error)`, `(0 answers / 2 errors)`, and any incomplete/timed-out outside request.
     - Elapsed time from immediately after the trigger-sender barrier releases to the last outside reply received (min, median, max in ms); if some trials produce at least one `Ok` answer, we also report elapsed time to the last `Ok` answer separately so both readings are unambiguous.
     - **Follow-up `Trigger`:** Immediately after both initial callers finish in every trial (200/200 trials), send one more `Trigger` to Actor A of the same pair (500 ms safeguard) and record its outcome (`Ok(answer)`, `Err(TriggerError::PeerTimedOut)`, or harness timeout) and latency.

### Controls (Rule 4)

- **Control K01-ABSENT (acyclic one-way call, 200 trials):** Same 2-worker runtime, same 2-party trigger barrier, same 35 ms observation window, except Actor B's `Trigger` handler answers immediately without calling Actor A (while Actor A still queries Actor B). Because there is no cycle, **must show 200/200 both completed, 0 one completed, 0 neither completed**.
- **Control K01-PRESENT (deliberate non-completion, 50 trials):** Same harness and 35 ms window, except both actors' `Trigger` handlers await `std::future::pending::<()>()`. **Must show 0/50 both, 0/50 one, 50/50 neither**, proving that the window, outcome classification, and post-trial task abort work cleanly without hanging or leaking.
- **Control K01-C-TIMEOUT (Part C timeout & typed-error classifier, 20 slow + 20 fast trials):** Single `Trigger` to Actor A querying Actor B:
  - 20 trials where Actor B sleeps `100 ms` before replying to `Query`: **must yield 20/20 `Err(TriggerError::PeerTimedOut)` with latency ≈ 40 ms**.
  - 20 trials where Actor B replies immediately: **must yield 20/20 `Ok(answer)` with latency ≪ 40 ms**.

### Decision Criteria (What Answers the Question Each Way)

- **Parts A & B:**
  - If `neither > 0` with both actors in `AwaitingPeerReply`, both mailboxes holding 1 unread `Query`, and 0 late completions in the 3 s / 5 s long-watch trials, then overlapping `Trigger` calls deadlock permanently (neither completes).
  - If `both == 100%` in Part A (or some fraction `both` vs `neither`), Part A quantifies how often ordinary uncoordinated scheduling avoids vs hits the overlap window, while Part B tests whether forcing overlap makes deadlock deterministic.
  - Any `one` trial (one completes while the other does not) would indicate asymmetric failure/stall and will be inspected directly from raw logs.
- **Part C:**
  - If all 200 trials finish near ~40 ms without hitting the 500 ms safeguard, the timeout breaks the deadlock.
  - Separating `Ok` answers from `Err(PeerTimedOut)` distinguishes: (a) both timing out (`0 answers, 2 errors`), (b) one timing out slightly first and then servicing the peer's queued `Query` before the peer's timer fires (`1 answer, 1 error`), or (c) both answering (`2 answers, 0 errors`).
  - The follow-up `Trigger` determines whether the pair recovers to normal service (`Ok`, sub-ms) or remains stuck/broken (e.g., due to leftover `Query` messages or stalled state).

### Doubt-Your-Own-Result Checks (Rule 5)

- **Warmup & probe perturbation check on Part A:** Run two extra diagnostic runs of 2,000 trials each:
  1. Pre-warmed actors (send one `Query` to A and one to B before releasing the two-party trigger barrier so both tasks are guaranteed parked in `rx.recv()`), to test whether task startup latency skews the Part A overlap rate.
  2. Probe-free actors (no `AtomicU8` phase store inside `Trigger`), to test whether the probe perturbs the race window.

---

## Card k08: What Survives When an Actor Is Restarted

### Design

- **Dependencies & build:** `tokio = "=1.54.2"` (`rt`, `rt-multi-thread`, `sync`, `time`, `macros`), `kameo = "=0.22.2"`, `ractor = "=0.16.6"`, `futures = "0.3"`. Debug build (`dev` profile) with explicit `[profile.dev] panic = "unwind"`.
- **Panic output handling:** Install a panic hook that suppresses stderr output only when the panic payload equals our exact sentinel string (`"k08_intentional_panic"`), forwarding all other panics to the default hook so genuine bugs remain loud while intentional crashes do not flood logs.
- **Runtimes:**
  - All waiting-message cases (K1, K2 before, K2 after, R waiting-messages, T) run on a multi-thread Tokio runtime (`worker_threads(4)`).
  - R's restart latency measurement runs on a single-threaded `Builder::new_current_thread().enable_all()` runtime as required.
- **Standard waiting-message batch (6 messages per trial, exceeding the ≥ 4 minimum):**
  - Interleaved `Ask(0), Tell(1), Ask(2), Tell(3), Ask(4), Tell(5)`: 3 messages expecting a reply and 3 fire-and-forget messages without a reply.
- **Accounting & State Reset Tracking:**
  - Every actor instance receives a monotonically increasing `instance_id` (`1`, `2`, …) in its start hook (`on_start` in Kameo, `pre_start` in Ractor, constructor in Tokio) via an `Arc<AtomicU32>` counter, and initializes internal state `counter = 0`.
  - Before holding/panicking, we mutate state via `SetState(42)` and await confirmation, proving the actor is live and has non-default state `42`.
  - Each of the 6 queued messages updates `handled_by[msg_id] = self.instance_id` if handled.
  - Every queued message is classified into exactly one of four categories (asserting `old + new + sender_error + vanished == 6` per trial):
    1. **Handled by old instance:** `handled_by[id] == 1`.
    2. **Handled by new instance:** `handled_by[id] >= 2` (exact instance ID also logged).
    3. **Came back to sender as an error:** `handled_by[id] == 0` and the sender's send/enqueue or reply future returned `Err(...)` (exact error variant logged).
    4. **Vanished without the sender being told:** `handled_by[id] == 0` and send returned `Ok(())` with no error returned to the sender (nor any reply within the settle window).
  - Pre-panic handle reachability: After restart (or after the settle window if no restart occurred), use the handle obtained **before** the panic to send (a) a fresh message expecting a reply and (b) a fresh fire-and-forget message (followed by a fence query on a live handle, if one exists, to verify whether the fire-and-forget message was handled by the new instance).
  - State reset check: Send `GetState` to the surviving/restarted instance (via the pre-panic handle if reachable, or the newly looked-up handle if not) and record whether `counter` is `0` (reset) or `42` (preserved).

### Parts and Repetitions

1. **Part K — `kameo =0.22.2` (`RestForOne`, children `Session` then `Worker`, 50 trials per variant = 300 trials):**
   - Supervisor overrides `supervision_strategy() -> SupervisionStrategy::RestForOne`.
   - Children are spawned in order (`Session`, then `Worker`) so `Worker`'s monotonic `ActorId > Session`'s `ActorId`. Both children receive the policy under test (`RestartPolicy::Permanent` or `RestartPolicy::Transient`) and `restart_limit(100, Duration::from_secs(60))`.
   - Both children are spawned via `.spawn_with_mailbox(kameo::mailbox::bounded(64))`, retaining a read-only clone of each `MailboxSender` to read exact channel occupancy `queued = max_capacity - capacity`.
   - **How we know messages are queued and how we know the supervisor's restart signal has arrived at Worker's mailbox (K2):**
     - After `SetState(42)` completes and Worker signals it has entered the `Hold` handler (blocking on an `Arc<Notify>`), `Signal::StartupFinished` and `Hold` have both been popped, so `worker_queued() == 0` (asserted).
     - Under `RestForOne`, when Session dies, Kameo's supervisor stops Worker by sending `Signal::SupervisorRestart` into Worker's bounded `mpsc` mailbox. While Worker remains blocked inside `Hold` and no other task writes to Worker's mailbox, `worker_queued()` increments by exactly `1` if and only if `Signal::SupervisorRestart` has been enqueued into Worker's mailbox.
     - **K2 before (50 Permanent + 50 Transient):** With Worker held (`worker_queued() == 0`), enqueue the 6 messages (3 `ask(...).enqueue().await` + 3 `tell(...).send().await`), assert `worker_queued() == 6`, trigger Session's panic, wait until BOTH Session's `on_stop` has run AND `worker_queued() == 7`, then release Worker's `Hold`.
     - **K2 after (50 Permanent + 50 Transient):** With Worker held (`worker_queued() == 0`), trigger Session's panic, wait until BOTH Session's `on_stop` has run AND `worker_queued() == 1` (`Signal::SupervisorRestart` is in Worker's mailbox), then enqueue the 6 messages (recording any immediate send error and verifying `worker_queued() == 1 + enqueued_ok`), then release Worker's `Hold`.
     - **K1 (50 Permanent + 50 Transient):** Mutate Session state to `42`, hold Session (`session_queued() == 0`), enqueue `Panic` (`tell`) + 6 waiting messages (`3 ask.enqueue + 3 tell.send`), assert `session_queued() == 7`, release Session's `Hold`.
   - In all K variants we use bounded waits (e.g., 500 ms if no restart occurs, or early exit once restarted + fence completes) and record `on_stop` reasons, `on_undelivered` counts (reported separately from sender-visible errors), restart counts for both Session and Worker, pre-panic `ActorRef` reachability (Ask and Tell), and `GetState`. Supervisor is killed and awaited between trials.

2. **Part R — `ractor =0.16.6`:**
   - **R-messages (50 trials, multi-thread runtime):**
     - Unique registered worker name per trial (`k08_r_msg_<trial>`).
     - Supervisor actor spawns `RWorker` with `Actor::spawn_linked(Some(name.clone()), ...)` and on `SupervisionEvent::ActorFailed` spawns a replacement under the same `name`.
     - Mutate state to `42`, hold instance 1, synchronously enqueue `Panic` (`cast`) and 6 waiting messages (`3` carrying `RpcReplyPort` from `oneshot::channel` + `3` fire-and-forget `cast`s), release hold, wait for replacement startup (`starts == 2`), settle all reply channels and a fence `call(Ping)` via `ActorRef::where_is(&name)`.
     - Test pre-panic `ActorRef` with `call` and `cast`, test `ActorRef::where_is(&name)` with `call` and `cast`, and check `GetState`.
   - **R-latency (200 single crashes, current-thread runtime):**
     - Single supervisor + registered worker on `Builder::new_current_thread().enable_all()`.
     - Confirm worker instance `k` answers `call(Ping)`. Record `t0 = Instant::now()`, send `cast(Panic)` (nothing queued behind it), await the supervisor's immediate post-`spawn_linked` notification, look up `ActorRef::where_is(&name)`, send `call(Ping)` confirming `instance_id == k + 1`, and record `t0.elapsed()` in µs.
     - Report median, 95th percentile, max (plus min, and crash 1 vs crashes 2..200).

3. **Part T — Plain Tokio (`N = 3`, 50 trials each for T1 and T2, multi-thread runtime):**
   - Supervisor task owns `mpsc::Receiver<TMsg>` (capacity 64) and runs `AssertUnwindSafe(worker.run(&mut rx)).catch_unwind().await` in a loop. On panic `panics += 1`; if `panics <= N` (`N = 3`), construct a fresh `PlainWorker` and continue with the same `rx`; if `panics > N` (the 4th panic), drop `rx` and exit.
   - **T1 (first panic, 50 trials):** Mutate state to `42`, hold instance 1, enqueue `Panic` + 6 waiting messages (3 with `oneshot` reply, 3 without), release hold, wait for instance 2 + fence, test pre-panic `mpsc::Sender` (reply and no-reply) and `GetState`.
   - **T2 (N-th and (N+1)-th panic with `N = 3`, 50 trials):** Drive a fresh supervised actor through panics 1 and 2 (verifying restarts to instance 2 and 3), then:
     - *At the N-th panic (panic 3):* Set state to `42`, hold instance 3, enqueue `Panic` + 6 waiting messages, release hold; verify restart to instance 4, fate of all 6 messages, pre-panic `Sender` reachability, and `GetState`.
     - *At the (N+1)-th panic (panic 4):* Set state to `42`, hold instance 4, enqueue `Panic` + 6 waiting messages, release hold; await supervisor exit; verify fate of all 6 messages and that subsequent pre-panic `Sender` sends (with and without reply) return `Err(SendError)`.

### Controls (Rule 4)

- **Control K08-ABSENT (no panic, 20 trials each for K, R, T):** Same hold + `SetState(42)` + queue `NoOp` (instead of `Panic`) + 6 waiting messages + release. **Must show 6/6 handled by instance 1, 0 by new instance, 0 sender errors, 0 vanished, `starts == 1`, `state == 42`, pre-panic handle reaches instance 1.**
- **Control K08-PRESENT (terminal death with no restart, 20 trials each for K (`RestartPolicy::Never`), R (unsupervised worker), T (`N = 0`)):** Same hold + queue `Panic` + 6 waiting messages + release. **Must show `new_handled == 0`, waiting reply-expecting messages returning errors to their senders (and fire-and-forget messages not handled by any new instance), and subsequent sends on the handle failing (or returning actor-not-running/channel-closed).**
- **Control K08-R-LATENCY (current-thread timer validation):**
  - *No-panic baseline (50 calls):* Measure `call(Ping)` round-trip without crashing to establish baseline call overhead.
  - *Injected 5 ms delay (20 crashes):* Sleep `5 ms` in the restarted worker's `pre_start`. **Median measured restart time must increase by ≥ 5,000 µs**, confirming the timer genuinely spans panic through replacement startup and first reply.

### Decision Criteria (What Answers the Question Each Way)

- **Waiting messages:** Direct empirical counts `(old_handled, new_handled, sender_error, vanished)` across all 50 trials per variant (both pooled and per-trial consistency) answer whether queued messages are preserved for the new instance, drained by the old instance before stopping, bounced back as sender errors, or silently dropped — and whether reply-expecting and fire-and-forget messages diverge.
- **Pre-panic handles:** Direct empirical success/failure of post-restart `ask`/`call`/request and `tell`/`cast`/notify through the handle taken before the panic answers whether handles stay valid across restart; when invalid, testing `where_is(&name)` (or re-acquiring a handle) shows what a caller must do.
- **State reset:** `GetState` returning `0` vs `42` (or unreachable if no restart occurred) answers whether actor state was reset.
- **R latency & T threshold:** Direct percentiles (µs) for R, and exact side-by-side outcomes of the 3rd vs 4th panic for T.

### Doubt-Your-Own-Result Checks (Rule 5)

- **R latency polling check:** Compare 50 current-thread crashes measured with a pure external `where_is(&name)` + `tokio::task::yield_now()` loop (no supervisor notification channel) against the 200-crash primary measurement to verify whether the notification channel introduces any bias.
- **Kameo `ask` vs `tell` and `on_undelivered` check:** Inspect whether Kameo's `on_undelivered` hook captures any tells that vanished from the sender's perspective, and check whether `Transient` vs `Permanent` differs in whether Worker restarts at all on `Signal::SupervisorRestart` (using explicit `on_stop` reason logging rather than assuming restart succeeds).
- **Ractor `call()` helper check:** Verify that using `ractor::rpc::call` via spawned caller tasks produces the same sender-error outcome (`CallResult::SenderError`) as queuing `RpcReplyPort` directly via `cast`.
