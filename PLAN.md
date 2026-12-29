# Experimental Plan

This plan covers cards `k02`, `k11`, and `k15` on Rust `1.99.1` (pinned in `rust-toolchain.toml`). Each card is implemented as its own standalone crate (`k02/`, `k11/`, `k15/`) with its own `[workspace]` table and committed `Cargo.lock`, built in **debug** mode (`cargo build --locked`).

Every experiment run on remote Linux will be invoked through a single portable logging script, `scripts/run_logged.sh`, which records the command, git commit, UTC and local date/time, OS and kernel, CPU model, core count, memory, start load average, and `rustc --version` at the start of each log file under `logs/<card>/`, streams complete unedited stdout/stderr, and appends the exit code and end load average. One measurement runs at a time; no unrelated builds or workloads run during timing measurements.

Statistical convention (applies to all cards): for a sorted slice of `n` values, the median is `v[n/2]` if `n` is odd and `(v[n/2 - 1] + v[n/2]) / 2.0` if `n` is even. All durations are reported in milliseconds to 3 decimal places.

---

## Card `k02`: Supervised chain of actors when the middle one panics

### Versions and build
- Crate: `k02/` with `[workspace]`, `kameo = "=0.22.2"`, `tokio = { version = "=1.54.2", features = ["full"] }`.
- Debug build, explicit `[profile.dev] panic = "unwind"`.
- Uses `kameo`'s built-in `SupervisionStrategy::RestForOne` and `Spawn::supervise` (no custom supervisor logic).

### Actors and generation tracking
- `TreeSupervisor`: implements `Actor` with `fn supervision_strategy() -> SupervisionStrategy { SupervisionStrategy::RestForOne }` and handles `Ping -> ()` to verify supervisor liveness.
- Three supervised children spawned under `TreeSupervisor` in strict order:
  1. `Connection`
  2. `Session`
  3. `Worker` (holds `ActorRef<Session>`)
- All three children use the combination's `RestartPolicy` (`Permanent` or `Transient`) and a restart limit of `10_000` restarts per `600 s` (never reached).
- Each child has a shared `Arc<AtomicU64>` generation counter incremented in `on_start` (`fetch_add(1, SeqCst) + 1`), stores its own generation in `self.gen`, notifies a shared `Notify` upon entering `on_start`, and answers `Ping` with `self.gen`.
- Before triggering the test sequence in each execution, the harness sends `Ping` to `TreeSupervisor`, `Connection`, `Session`, and `Worker`, verifying all three children are live at generation 1.

### Part A: Worker busy with Session (no timeout on `ask`)
- **Design (per execution, on a fresh Tokio runtime):**
  1. Send `Hold { entered_tx, release_rx }` to `Session` via `tell` and await `entered_rx`. `Session` is now blocked inside its handler and will not dequeue further messages until released.
  2. Send `PanicNow` to `Session` via `tell(...).await`. `PanicNow` is now queued first in `Session`'s mailbox.
  3. Send `AskSession` to `Worker` via `tell(...).await`. Inside `Worker::handle(AskSession)` (`type Reply = ()`):
     - `Worker` calls `self.session.ask(WorkFromWorker).send()`, wrapped in a thin `NotifyAfterFirstPending` future wrapper that records `t_ask_sent = Instant::now()` right before polling the `ask` future, polls the `ask` future once (which enqueues `WorkFromWorker` synchronously into `Session`'s non-full bounded mailbox behind `PanicNow` and parks `Worker` awaiting the reply `oneshot`), and immediately fires `awaiting_reply_tx.send(t_ask_sent)` once `Poll::Pending` is returned.
     - If `ask` ever returns, `Worker` records the `ask` outcome and timestamp in shared diagnostics and returns `()` normally (so `Worker` itself does not panic or return a message error).
  4. The harness awaits `awaiting_reply_rx` (receiving `t_ask_sent`), records `t_release = Instant::now()`, and sends on `release_tx` to release `Session`.
  5. **Watch window:** Wait concurrently for `Session` and `Worker` to reach generation `>= 2` (signalled by `on_start` `Notify`) and each answer a `Ping` with `gen >= 2` (retrying `Ping` briefly on transient mailbox/restart errors while keeping at most one in-flight `Ping` per actor). Stop watching as soon as both have answered as `gen >= 2` (recording `t_both_answered`), or when the window expires:
     - Short window: `650 ms` from `t_release` (`>= 600 ms`).
     - Long window: `60_500 ms` from `t_release` (`>= 60 s`).
  6. After the window finishes (or both answered), probe `Connection` (`Ping`, 500 ms timeout) and `TreeSupervisor` (`Ping`, 500 ms timeout), plus diagnostic `Ping`s to `Session` and `Worker` if they had not answered, and record final generations and `Worker`'s `ask` outcome. Then kill all actors and shut down the runtime cleanly.
- **Combinations and repetitions:** 4 combinations (`Permanent` / `Transient` × `current_thread` / `multi_thread(2)`). Per combination: **30 executions with the 650 ms window + 1 execution with the 60.5 s window** (31 total executions per combination, 124 total).

### Part B: Worker busy with Session (`reply_timeout` = 250 ms)
- **Design:** Identical to Part A, except:
  - `Worker` calls `self.session.ask(WorkFromWorker).reply_timeout(Duration::from_millis(250)).send()`.
  - Setup-fault guard: `Worker` sets an `AtomicBool` (`worker_ask_finished`) as soon as `ask` returns, and `Session::handle(PanicNow)` checks `worker_ask_finished` and `Instant::now().duration_since(t_ask_sent)` immediately before `panic!()`. If `worker_ask_finished` is already true OR elapsed time from `t_ask_sent` to panic is `>= 250 ms`, the execution is recorded as a **setup fault** (excluded from valid count and reported explicitly).
  - Watch window: `5_000 ms` measured from `t_ask_sent` (stopping early as soon as both `Session` and `Worker` answer `Ping` as `gen >= 2`).
- **Combinations and repetitions:** Same 4 combinations × **30 executions** each (120 total; any setup faults will be reported and additional executions run if needed to reach 30 valid ones, while logging all runs).

### Part C: Worker idle
- **Design:** Policy `Permanent`, run on both `current_thread` and `multi_thread(2)`.
  - Each run creates a fresh supervision tree (`Connection`, `Session`, `Worker`) and performs **40 sequential panics** of `Session` while `Worker` is idle.
  - A shared `Arc<AtomicU8>` (`first_starter`: `0` = none, `1` = Session, `2` = Worker) is reset to `0` before each panic. The first operation inside `Session::on_start` (when `gen > 1`) is `first_starter.compare_exchange(0, 1, SeqCst, SeqCst)`, and inside `Worker::on_start` (when `gen > 1`) is `first_starter.compare_exchange(0, 2, SeqCst, SeqCst)`.
  - After sending `PanicNow` to `Session`, wait until both `Session` and `Worker` answer `Ping` with the expected new generation (`i + 1`) before proceeding to panic `i + 1` (5 s safety timeout).
  - Record whether `Worker` entered `on_start` first after each panic, and after all 40 panics check `Connection`'s generation (and `Ping` reply) to count how many times `Connection` restarted.
- **Repetitions:** **30 runs** per runtime × **40 panics** per run (1,200 panics per runtime, 2,400 total).

### Decision criteria (how results answer `k02`)
- **A & B recovery:** If both `Session` and `Worker` answer as `gen >= 2` within the window (e.g., 31/31 or 30/30), `RestForOne` successfully restarted both despite `Worker` awaiting `Session`; if 0/31 (including the 60 s watch), recovery is blocked/stalled (or `Worker` did not restart under `Transient`), and inspecting per-actor final generations + `Connection`/`TreeSupervisor` liveness tells us whether the supervisor itself is blocked, whether only `Session` restarted, or whether `Worker` failed to restart. Comparing `Permanent` vs `Transient`, `current_thread` vs `multi_thread(2)`, and Part A (no timeout) vs Part B (250 ms `reply_timeout`) isolates whether recovery depends on restart policy, runtime flavor, or `Worker` exiting its `ask` via timeout.
- **C startup ordering & Connection isolation:** If `Worker`-first counts are 0 across all 1,200 panics, `Session` always starts before `Worker`; if non-zero, `RestForOne` restarts them concurrently or out of order. `Connection` restarts == 0 confirms `RestForOne` leaves older siblings untouched; `> 0` would mean older siblings are restarted.

### Controls for `k02` (outcomes certain regardless of answer)
1. **Control A-absent (No-panic & mailbox ordering, 5 executions):** Same `Hold` + `Worker` `ask` setup, except `RecordOrder` (non-panicking) replaces `PanicNow`. **Must show:** `Session` processes `RecordOrder` strictly before `WorkFromWorker` (proving queue ordering), `Worker`'s `ask` returns `Ok`, all three actors stay at `gen == 1` (`0/5` restart to `gen >= 2`).
2. **Control A-present-nonrecovery (`RestartPolicy::Never`, 5 executions):** Same `Hold` + `PanicNow`, but all children use `RestartPolicy::Never`. **Must show:** `0/5` recover as `gen >= 2` within 650 ms, while `Connection` and `TreeSupervisor` still answer `Ping` (proving our harness detects non-recovery without false positives and probes `Connection`/`TreeSupervisor` independently).
3. **Control A-present-recovery & timing (`OneForOne` + deliberate 100 ms delay, 5 executions):** Under `OneForOne` + `Permanent`, panic `Session` immediately, sleep `100 ms`, then panic `Worker`. **Must show:** `5/5` report both answering as `gen >= 2` with elapsed time from release `>= 100 ms` (proving gen-2 recovery detection and latency measurement work accurately).
4. **Control B-setup-fault (deliberate 300 ms hold before release, 5 executions):** Same as Part B (`reply_timeout = 250 ms`), except harness sleeps `300 ms` after `awaiting_reply_rx` before releasing `Hold`. **Must show:** `5/5` executions flagged as setup faults.
5. **Control C-ordering (directional `first_starter` check, 5 + 5 executions):** Under `OneForOne` + `Permanent`, panic `Session` 50 ms before `Worker` (must record `Session` first `5/5`) and panic `Worker` 50 ms before `Session` (must record `Worker` first `5/5`).

### Planned doubt checks for `k02`
- Verify whether `ask().enqueue().await` + awaiting `PendingReply` produces identical results to `ask().send()` on a subset of Part A/B (checks that `NotifyAfterFirstPending` around `send()` has no subtle interaction with `kameo`).
- Verify whether skipping `NotifyAfterFirstPending` (using a short 10 ms sleep after `tell(AskSession)`) gives the same outcome as with the wrapper.

### Choices left open by `k02`
- `Worker::handle(AskSession)` has `type Reply = ()` and returns normally if `ask` returns `Err(...)`, so `Worker` does not trigger a self-inflicted panic/error.
- All three children share the combination's `RestartPolicy` (`Permanent` or `Transient`) and `restart_limit(10_000, Duration::from_secs(600))`.
- Part A's 60 s watch is run as 1 extra execution (31 total per combination: 30 × 650 ms + 1 × 60.5 s) so the 30 short executions and the 60 s confirmation are both clearly visible.
- Default bounded mailbox (`mailbox::bounded(64)`) via `.spawn().await` is used for all supervised children.

---

## Card `k11`: Shutting down a tree of tasks

### Versions and build
- Crate: `k11/` with `[workspace]`, `tokio = { version = "=1.54.2", features = ["full"] }`, `tokio-util = { version = "=0.7.20", features = ["rt"] }`.
- Debug build, `tokio` multi-thread runtime with **2 worker threads**.

### Tree, workers, and instrumentation
- `root_token = CancellationToken::new()`, with child tokens `sub1_token = root_token.child_token()` and `sub2_token = root_token.child_token()`.
- Trackers: `root_tracker = TaskTracker::new()`, `sub1_tracker = TaskTracker::new()`, `sub2_tracker = TaskTracker::new()`.
- Two workers per subtree (`w1a`, `w1b` under `sub1`; `w2a`, `w2b` under `sub2`). Each worker is spawned with `root_tracker.spawn(sub_tracker.track_future(worker_fut))`, registering it synchronously in both its subtree tracker and the root tracker before shutdown can begin.
- Bounded final-count channel: `tokio::sync::mpsc::channel::<(usize, u64)>(16)` (room for all 4 workers).
- Tick timer: `tokio::time::interval_at(Instant::now() + 5ms, 5ms)` with `MissedTickBehavior::Delay`.
- Piece of asynchronous work (`do_work`):
  - Increments `started` atomic counter, notifies a per-subtree `watch` channel (signalling that a worker is now in the middle of work), constructs a RAII `WorkGuard`, awaits `tokio::time::sleep(Duration::from_millis(2))`, then marks `guard.completed = true` and increments `completed` atomic counter.
  - If the future is dropped before completing the 2 ms sleep, `WorkGuard::drop` sees `completed == false` and increments `dropped_early`.
- Asynchronous last step on cancellation: `tokio::time::sleep(Duration::from_millis(1)).await` followed by `final_tx.send((worker_id, count)).await` (guarantees the last step genuinely suspends across an `.await` point so improper shutdown without waiting is reliably caught).
- Shutdown helper `shutdown(token, tracker)`: calls `token.cancel()`, `tracker.close()`, and awaits `tracker.wait()` under a 5 s safety timeout (reporting whether `tracker.wait()` returned). Immediately upon return (with no further `.await` or yield), drains `final_rx` with non-blocking `try_recv()` to observe which workers have already sent their final count.
- Check that subtree 2 keeps working after subtree 1 shuts down: record subtree 2's completed counts when `sub1` shutdown returns, confirm `sub2_token` is not cancelled and neither `sub2` worker sent a final count, then wait up to 250 ms for both `sub2` workers to each complete at least 1 additional piece of work.

### Parts and repetitions
- **Part A (work outside `select!`):**
  - Loop waits in unbiased `tokio::select!` for `token.cancelled()` or `interval.tick()`. On tick, breaks out of `select!` and awaits `do_work().await`, then `count += 1`. On cancellation, exits loop and runs the last step.
  - **200 trials idle** + **200 trials busy** (while `2 * available_parallelism()` OS threads spin in a `black_box` busy loop until the busy batch finishes).
  - Trial pacing: in **120 of the 200 trials** (60%, strictly `>= 50%`), cancel `sub1_token` immediately after a `sub1` worker signals it entered `do_work`, and cancel `root_token` immediately after a `sub2` worker signals it entered `do_work`. In the other **80 trials**, cancel after a varied delay (`trial % 9` ms) to sample arbitrary phases.
- **Part B (work inside `select!` beside cancellation):**
  - Identical to Part A, except on tick `do_work()` is awaited inside an inner `tokio::select!` beside `token.cancelled()`; if `token.cancelled()` wins, `do_work()` is dropped and the worker breaks to run its last step.
  - **200 trials idle** + **200 trials busy** (same 120 mid-work + 80 arbitrary-phase split).
- **Part C (Part A with one worker panicking before shutdown):**
  - Identical to Part A, except worker `w1a` deliberately panics (unwinding) after completing 1 piece of work and before shutdown begins (signalled via an unwind Drop guard so shutdown starts strictly after `w1a` has panicked and exited, without awaiting its `JoinHandle`). A compact panic hook suppresses repetitive stderr trace spam during the 200 trials while preserving normal unwind semantics and counting panics.
  - **200 trials idle** + **200 trials busy** (with `w1b` / `sub2` mid-work triggering on 120/200 trials).
  - Records: whether `sub1_tracker.wait()` and `root_tracker.wait()` returned; whether they surfaced the panic (panicked or returned an error); whether `w1a`'s last step ran; whether the 3 non-panicking workers sent final counts matching completed work; and whether any work was dropped early.

### Decision criteria (how results answer `k11`)
- If `tracker.wait()` returns and all workers sent final counts equal to completed work with 0 early drops, shutdown guarantees both last-step completion and in-flight work completion.
- If `dropped_early > 0` in Part B (and 0 in Part A), whether in-flight work finishes depends on whether work is awaited outside vs inside `select!` with the cancellation token.
- Comparing idle vs 2×cores busy load tests whether CPU contention introduces races where workers fail to finish before shutdown returns or affects the other subtree.
- In Part C, observing whether `w1a`'s last step ran (0/200 expected if unwind skips the post-loop code) and whether `tracker.wait()` returns without surfacing the panic shows how `TaskTracker` handles panicking tasks.

### Controls for `k11` (outcomes certain regardless of answer)
1. **Control 1 (Absent / Broken shutdown without `tracker.wait()`, 20 trials):** Same Part A mid-work setup, except shutdown cancels and closes the tracker without awaiting `tracker.wait()`, immediately checking `final_rx.try_recv()`. **Must show:** `0/20` trials have all workers' final counts present on return (proving our check catches unfinished last steps).
2. **Control 2 (Present / Forced mid-work abort via `JoinHandle::abort()`, 20 trials):** Wait until a `sub1` worker signals it is mid-work, call `abort()` on its `JoinHandle`, then cancel and await tracker. **Must show:** `dropped_early > 0` in ~20/20 trials and aborted worker does not send its final count (proving `WorkGuard` detects dropped work and missing last steps).
3. **Control 3 (Present / Cross-subtree failure detector, 20 trials):** Cancel `root_token` instead of `sub1_token` during subtree-1 shutdown, then run the "other subtree keeps working" check. **Must show:** `20/20` trials flag subtree 2 as affected (proving the sibling-liveness check can fail).

### Planned doubt checks for `k11`
- Test a variant without the extra 1 ms sleep in the last step (only `final_tx.send(...).await`) on 50 idle + 50 busy trials of Part A to confirm it behaves consistently.
- Test a Part C variant where `w1a` panics *inside* `do_work` (mid-work) to verify `dropped_early` is observed and `TaskTracker::wait` still returns cleanly.

### Choices left open by `k11`
- Last step includes a `1 ms` async sleep before `final_tx.send(...).await` so it genuinely suspends across an `.await` point.
- Unbiased `tokio::select!` is used (standard Tokio default).
- Part C runs both 200 idle and 200 busy trials, and `w1a` panics cleanly after completing 1 piece of work (with a separate doubt-check for mid-work panic).
- Channel capacity for final counts is 16 (`>= 4` workers).

---

## Card `k15`: Fifty callers, one slow actor, four ways to send

### Versions and build
- Crate: `k15/` with `[workspace]`, `tokio = { version = "=1.54.2", features = ["full"] }`.
- Debug build, `tokio` multi-thread runtime with **4 worker threads**.

### Actor, callers, and request-value guard
- Fresh actor, channel, `Barrier::new(50)`, and `AliveTracker` for each scenario.
- `AliveTracker` holds `current: AtomicUsize` and `peak: AtomicUsize`. Constructing `AliveGuard` executes `fetch_add(1, SeqCst) + 1` and updates `peak.fetch_max(now, SeqCst)`; `Drop` executes `fetch_sub(1, SeqCst)`.
- `Request { _guard: AliveGuard, reply: oneshot::Sender<()> }`.
- Actor loop: signals `actor_ready` right before entering `while let Some(req) = rx.recv().await`, then awaits `tokio::time::sleep(Duration::from_millis(10))`, sends `()` on `req.reply`, and explicitly drops `req` (dropping `_guard`) before calling `rx.recv().await` again. The harness waits for `actor_ready` plus a 2 ms settle pause before spawning the 50 callers, so the actor is parked waiting on `rx.recv().await` when the barrier opens.
- Callers (50 spawned tasks): all call `barrier.wait().await` before any `Request` exists. Immediately after the barrier returns, each caller records `t0 = Instant::now()`:
  - **Unbounded:** builds `Request`, sends via `unbounded_channel` `send(req)`, awaits `reply_rx` -> `Accepted(t0.elapsed())`.
  - **Wait:** builds `Request`, awaits `channel(8)` `send(req).await`, awaits `reply_rx` -> `Accepted(t0.elapsed())`.
  - **Refuse:** builds `Request`, calls `channel(8)` `try_send(req)`: on `Ok(())` awaits `reply_rx` -> `Accepted(t0.elapsed())`; on `Err(TrySendError::Full(req))` drops `req` immediately -> `Refused(t0.elapsed())`.
  - **Reserve T:** awaits `tokio::time::timeout(Duration::from_millis(T), tx.reserve())`: on `Ok(Ok(permit))` builds `Request`, calls `permit.send(req)`, awaits `reply_rx` -> `Accepted(t0.elapsed())`; on `Err(_)` (timeout) gives up without ever constructing `Request` -> `Refused(t0.elapsed())`.
- After all 50 caller tasks join, drop the channel sender, join the actor task, and assert `tracker.current == 0`.
- Per scenario we record: accepted count, refused count, longest accepted wait (end-to-end barrier-to-reply, ms), longest refused wait (barrier-to-refusal/timeout, ms), highest `peak` alive values, and (as a secondary diagnostic) longest send/admission wait.

### Parts and repetitions
- **Part A:** `Unbounded`, `Wait`, `Refuse`, `Reserve(25 ms)` — **30 scenarios** each (120 scenarios total).
- **Part B:** `Reserve(5 ms)`, `Reserve(15 ms)`, `Reserve(55 ms)`, `Reserve(1000 ms)` — **20 scenarios** each (80 scenarios total).
- A short 10 ms quiet pause separates consecutive scenarios.

### Decision criteria (how results answer `k15`)
- The accepted-count tally per way directly answers how many of the 50 requests are accepted (50 for Unbounded/Wait/large-T Reserve vs capacity-limited counts for Refuse and short-T Reserve).
- The min/median/max of longest accepted wait and longest refused wait across scenarios answers how long callers wait under each strategy (and shows the tradeoff between tail latency and refusal speed as `T` varies).
- The highest `peak` alive count answers how many request values exist simultaneously under each way (expected separation between eager construction before send/wait vs post-permit construction in `Reserve`).

### Controls for `k15` (outcomes certain regardless of answer)
1. **Control 1 (Absent / Low-concurrency no-contention control, 5 scenarios per way):** Only **4 callers** (`< channel(8)` capacity) across all four ways (`Unbounded`, `Wait`, `Refuse`, `Reserve(25 ms)`). **Must show:** `4/4` accepted in every scenario of every way, `0` refused, `peak_alive <= 4`, longest accepted wait `~40 ms` (`>= 35 ms` and `< 100 ms`).
2. **Control 2 (Present / `AliveTracker` unit verification):** Construct 17 `AliveGuard`s in a `Vec`, assert `current == 17, peak == 17`; drop 5, assert `current == 12, peak == 17`; drop rest, assert `current == 0, peak == 17`.
3. **Control 3 (Present / Blocked-channel refusal & zero-construction check, 5 scenarios each):** `channel(1)` pre-filled with 1 value while actor is held blocked on a `Notify`; release 10 callers with `Refuse` and with `Reserve(5 ms)`. **Must show:** `0/10` accepted (`10/10` refused); in `Reserve(5 ms)` `peak_alive == 1` (zero caller values created on timeout) and longest refused wait `>= 5 ms`; in `Refuse` `current_alive` returns to `1` immediately when callers finish (refused values dropped) and refused wait `< 10 ms`.

### Planned doubt checks for `k15`
- Check whether running scenarios on a fresh 4-thread Tokio runtime per scenario (vs reusing one 4-thread runtime) changes accepted counts, waits, or `peak_alive` on `Refuse` and `Reserve(25 ms)`.
- Log per-scenario order and check whether the very first scenario (cold runtime) is an outlier compared to scenarios 2..30.

### Choices left open by `k15`
- "Wait" for an accepted caller is defined as end-to-end latency from barrier release to receiving the actor's `oneshot` reply (matching the card's specification of the `oneshot` reply); admission-only wait (barrier release to enqueue) is also logged as a diagnostic.
- `Barrier::new(50)` is used (only the 50 callers synchronize on it, after the actor has signalled it is ready and parked).
- Scenarios within a run share one 4-thread Tokio runtime with a fresh actor, channel, barrier, and `AliveTracker` per scenario (and a doubt-check compares against fresh runtimes per scenario).

---

## Execution order and Mac deliverables

1. Implement `scripts/run_logged.sh`, `k02/`, `k11/`, `k15/`, their standalone `./<card>/run.sh` scripts, and `MAC.md`.
2. Build and run one card at a time on remote Linux via `scripts/run_logged.sh`, saving complete unedited logs in `logs/k02/`, `logs/k11/`, and `logs/k15/`.
3. Inspect all raw logs, run the planned doubt checks (plus any additional checks motivated by the data), record any plan adjustments in `RESULTS.md`, and verify every number in `RESULTS.md` cites its exact log file and line number.
4. Commit and push incrementally after each major milestone, printing `PUSHED <short sha>` after each push and `DONE <short sha>` at the end.
