# Experiment Results

All runs were executed on the remote Linux VM (`Linux 6.18.65 x86_64`, 4 vCPU `Intel Xeon Platinum 8581C @ 2.10GHz`, 15 GiB RAM) with `rustc 1.99.1 (58cf8f9c3 2026-10-13)` using the `dev` profile. Every run was captured unedited by `scripts/run_logged.sh` under `logs/`. No other branch, repository, issue, or external answer was consulted.

---

## Card k01: Two Actors That Call Each Other

### Short Answers

- **Part A (Ordinary timing):** Under uncoordinated concurrent triggers on a 2-worker multi-thread Tokio `=1.54.2` runtime, **both** outside requests completed in **9,253 / 10,000** trials (**92.53%**), **one** completed in **0 / 10,000** (**0.00%**), and **neither** completed in **747 / 10,000** (**7.47%**, ranging from 5.70% to 10.25% across the 5 runs). Every incomplete trial was confirmed to be a permanent mutual wait-for cycle (`Query` sitting unread in each peer's mailbox while both actors awaited their peer's `oneshot`), not a slow completion.
- **Part B (Forced overlap):** Synchronising both actors at a barrier inside `Trigger` before sending `Query` made the deadlock deterministic: **0 / 200** both completed, **0 / 200** one completed, and **200 / 200** (**100%**) neither completed, including **5 / 5** trials watched for 5,000 ms.
- **Part C (40 ms timeout bound on peer wait):** Adding `tokio::time::timeout(40 ms, ...)` broke the deadlock in **200 / 200** trials (0 stalls; median time to last reply **41.684 ms**, min **40.533 ms**, max **43.785 ms**), but rarely timed out both callers equally: **0 / 200** had both real answers, **195 / 200** (**97.5%**) had **one** real `Ok` answer and **one** typed `PeerTimedOut` error (because the first actor to time out returns to `rx.recv()` and answers its peer's queued `Query` before the peer's `Timeout::poll` rejects it), and **5 / 200** (**2.5%**) had **neither** real answer (two typed `PeerTimedOut` errors). The subsequent `Trigger` to one actor of the same pair succeeded with a normal `Ok` answer in **200 / 200** trials (median **0.191 ms**, max **0.476 ms**).

### How "Will Never Complete" Was Distinguished From "Slow"

We used an observation window of **35 ms** (exceeding the 30 ms minimum) combined with three independent checks:

1. **Structural wait-cycle probe at window expiry:** Immediately before awaiting the peer's `oneshot::Receiver`, each actor writes `PHASE_AWAITING_PEER` (`2`) to a `Relaxed` `AtomicU8` (cleared upon waking), and at window expiry the harness reads both actors' phases and both bounded mailboxes' unread occupancy (`max_capacity - capacity`). In **747 / 747** incomplete Part A trials (`non_cycle_timeouts = 0`) and **200 / 200** Part B trials, both actors were in `phase = 2` while both mailboxes held `1` unread `Query` (`phase=(2,2) queued=(1,1)`), forming a closed cycle with no unblock path (`logs/k01/run_all.log:26`, `logs/k01/run_all.log:35`).
2. **Latency gap:** Across all 9,253 completing Part A trials, completion took median **0.067 ms**, p99 **0.222 ms**, and max **2.278 ms** — more than 15× below the 35 ms window (`logs/k01/run_all.log:26`).
3. **Multi-second watches:** In Part A, the first 3 incomplete trials of every run (**15 trials total**) were watched for an additional **3,000 ms** each, yielding **0 / 15** late completions (`logs/k01/run_all.log:26`). In Part B, the first **5 trials** were watched for **5,000 ms** each, yielding **0 / 5** completions (`logs/k01/run_all.log:28-33`).

### Numbers and Raw Log Citations

#### Parts A and B (and Rule 5 Diagnostics)

| Part / Run | Window | Trials | Both | One | Neither (%) | Wait-cycle confirmed | Extended-watch late completions | Completing latency (min / med / max ms) | Log reference |
|---|---:|---:|---:|---:|---:|---:|---:|---|---|
| Part A — Run 1 | 35 ms | 2,000 | 1,795 | 0 | 205 (10.25%) | 205 / 205 | 0 / 3 (3,000 ms) | 0.033 / 0.067 / 0.369 | `logs/k01/run_all.log:21` |
| Part A — Run 2 | 35 ms | 2,000 | 1,828 | 0 | 172 (8.60%) | 172 / 172 | 0 / 3 (3,000 ms) | 0.031 / 0.066 / 2.278 | `logs/k01/run_all.log:22` |
| Part A — Run 3 | 35 ms | 2,000 | 1,876 | 0 | 124 (6.20%) | 124 / 124 | 0 / 3 (3,000 ms) | 0.035 / 0.067 / 0.426 | `logs/k01/run_all.log:23` |
| Part A — Run 4 | 35 ms | 2,000 | 1,886 | 0 | 114 (5.70%) | 114 / 114 | 0 / 3 (3,000 ms) | 0.030 / 0.068 / 0.391 | `logs/k01/run_all.log:24` |
| Part A — Run 5 | 35 ms | 2,000 | 1,868 | 0 | 132 (6.60%) | 132 / 132 | 0 / 3 (3,000 ms) | 0.032 / 0.068 / 0.561 | `logs/k01/run_all.log:25` |
| **Part A — Pooled** | **35 ms** | **10,000** | **9,253** | **0** | **747 (7.47%)** | **747 / 747** | **0 / 15 (3,000 ms)** | **0.030 / 0.067 / 2.278** | `logs/k01/run_all.log:26` |
| Part B — Long watch | 5,000 ms | 5 | 0 | 0 | 5 (100.00%) | 5 / 5 | — | — | `logs/k01/run_all.log:28-33` |
| Part B — Short watch | 35 ms | 195 | 0 | 0 | 195 (100.00%) | 195 / 195 | — | — | `logs/k01/run_all.log:34` |
| **Part B — Pooled** | **5,000 / 35 ms** | **200** | **0** | **0** | **200 (100.00%)** | **200 / 200** | — | — | `logs/k01/run_all.log:35` |
| Diag A — Pre-warmed | 35 ms | 2,000 | 1,960 | 0 | 40 (2.00%) | 40 / 40 | 0 / 3 (3,000 ms) | 0.032 / 0.066 / 1.591 | `logs/k01/run_diagnostics.log:16-17` |
| Diag A — No phase probe | 35 ms | 2,000 | 1,882 | 0 | 118 (5.90%) | (probe off) | 0 / 3 (3,000 ms) | 0.032 / 0.068 / 0.494 | `logs/k01/run_diagnostics.log:19-20` |

#### Part C (40 ms Peer Wait Timeout + Follow-Up `Trigger`)

| Metric | Value | Log reference |
|---|---|---|
| Trials | 200 (peer timeout = 40 ms, outer safeguard = 500 ms) | `logs/k01/run_all.log:36` |
| Real answers (`Ok`) per trial: both / one / neither | **0 / 195 / 5** | `logs/k01/run_all.log:37` |
| Exact `(Ok, PeerTimedOut)` pairs: `(2,0)` / `(1,1)` / `(0,2)` / other | **0 / 195 / 5 / 0** | `logs/k01/run_all.log:38` |
| Any reply (answer or typed error): both / one / neither | **200 / 0 / 0** (total `Ok` = 195, total `PeerTimedOut` = 205, closed err = 0, stalls = 0) | `logs/k01/run_all.log:39` |
| Time from triggers to last reply (all 200 trials; min / median / max) | **40.533 / 41.684 / 43.785 ms** (p95 = 41.900 ms, p99 = 42.230 ms) | `logs/k01/run_all.log:40` |
| Time from triggers to last `Ok` answer (195 trials with an `Ok`; min / median / max) | **40.533 / 41.685 / 43.785 ms** (p95 = 41.892 ms, p99 = 42.220 ms) | `logs/k01/run_all.log:41` |
| Follow-up `Trigger` to Actor A of same pair | **200 / 200 `Ok`**, 0 `PeerTimedOut`, 0 closed err, 0 stalls; min **0.115 ms**, median **0.191 ms**, p95 **0.350 ms**, max **0.476 ms** | `logs/k01/run_all.log:42` |

### Controls and What They Showed (`k01`)

| Control | Setup | Expected | Observed | Log reference |
|---|---|---|---|---|
| `CONTROL_ABSENT` | Acyclic one-way call (Actor B answers `Trigger` directly without querying A), 200 trials, 35 ms window | 200 both, 0 one, 0 neither | **200 both, 0 one, 0 neither** (min 0.035, median 0.063, max 0.120 ms) | `logs/k01/run_all.log:16` |
| `CONTROL_PRESENT` | Both actors await `std::future::pending()` in `Trigger`, 50 trials, 35 ms window | 0 both, 0 one, 50 neither | **0 both, 0 one, 50 neither** (cleanly aborted, no hang) | `logs/k01/run_all.log:17` |
| `CONTROL_C_SLOW` | Single `Trigger` to A; B sleeps 100 ms before answering `Query`, 40 ms peer timeout, 20 trials | 0 ok, 20 typed timeout err ≈ 40 ms | **0 ok, 20 `PeerTimedOut`, 0 other** (min 40.687, median 41.648, max 41.835 ms) | `logs/k01/run_all.log:18` |
| `CONTROL_C_FAST` | Single `Trigger` to A; B answers `Query` immediately, 40 ms peer timeout, 20 trials | 20 ok, 0 typed timeout err | **20 ok, 0 `PeerTimedOut`, 0 other** (min 0.072, median 0.086, max 0.130 ms) | `logs/k01/run_all.log:19` |

All four controls passed cleanly, showing the harness distinguishes completing calls, non-completing deadlocks, and timed-out vs answered Part C replies.

### What Could Still Make `k01` Wrong (and Rule 5 Checks)

- **Scheduling sensitivity in Part A:** The 7.47% deadlock rate in Part A is specific to this 2-worker Linux scheduling/startup timing. Our Rule 5 pre-warm check (`DIAG_A_PREWARM`, `logs/k01/run_diagnostics.log:16-17`) sent a `Query` to each actor before releasing the trigger barrier so both tasks were already parked in `rx.recv()`, and the deadlock rate dropped to **2.00%** (40 / 2,000, still 40 / 40 confirmed wait-cycles and 0 / 3 late completions in 3 s). Different CPU core speeds, OS schedulers (such as macOS Apple silicon), or release builds will produce a different non-zero Part A deadlock frequency.
- **Phase probe perturbation:** Tested via `DIAG_A_NOPROBE` (`logs/k01/run_diagnostics.log:19-20`), which omitted the `AtomicU8` stores completely and observed **5.90%** (118 / 2,000), right inside Part A's 5-run range (5.70%–10.25%), showing the probe did not create the deadlock.
- **Why Part C produces 195/200 `(1 Ok, 1 PeerTimedOut)`:** In `tokio =1.54.2`, `Timeout::poll` polls the inner future (`qrx`) *before* polling the sleep delay (`tokio-1.54.2/src/time/timeout.rs:215-223`), and timers share ~1 ms wheel ticks (~40.5–41.8 ms). When the tick fires, whichever actor polls `Timeout` first returns `Err(PeerTimedOut)` and immediately loops to answer the peer's queued `Query`; when the peer is then polled, `qrx` is already ready and wins over `delay`. Under different hardware parallelism (e.g., faster simultaneous wakeup on Apple silicon), the split between `(1 Ok, 1 Err)` and `(0 Ok, 2 Err)` could shift, though `(2 Ok, 0 Err)` remains impossible because both actors are blocked behind the barrier until at least one timeout breaks the cycle.
- **Stale `Query` messages in Part C:** When both actors time out (5 / 200 trials), each leaves an unread `Query` (whose `oneshot::Receiver` was dropped) in its peer's mailbox. Our follow-up `Trigger` tested recovery on every trial (`200 / 200 Ok`) and showed that the actors drained stale `Query` messages harmlessly (ignoring `oneshot::Sender::send` error on closed receiver) before handling the later `Trigger`.

### Choices the Card Left Open (`k01`)

- **Observation window:** Chose **35 ms** for Part A and standard Part B trials (≥ 30 ms required), plus **3,000 ms** for 15 extended Part A trials and **5,000 ms** for 5 Part B trials.
- **Actor teardown between trials:** Used `JoinHandle::abort()` followed by awaiting both `JoinHandle`s after each trial's observation window (and follow-up `Trigger` in Part C) to guarantee termination even when tasks are deadlocked and hold cyclic `mpsc::Sender`s to each other.
- **Part C follow-up scope:** Sent the follow-up `Trigger` (to Actor A) at the end of **every** Part C trial (all 200 trials) rather than just once.
- **Part C start timestamp:** Measured from `min(t_send_a, t_send_b)` captured immediately after the two-party trigger barrier released, and reported both time-to-last-reply (any outcome) and time-to-last-`Ok`-answer.

### Changes After Seeing Data (`k01`)

None. `k01` ran as planned in `PLAN.md` without modifying the harness or parameters. Note that during `logs/k01/run_all.log` (`dirty_paths=1`, line 3) and `logs/k01/run_diagnostics.log` (`dirty_paths=2`, line 3), `k01/` itself was committed cleanly at `75ef863` and the dirty paths were only the untracked `k08/` stub directory (and the uncommitted `run_all.log` during `run_diagnostics.log`).

---

## Card k08: What Survives When an Actor Is Restarted

All main waiting-message cases were run **twice** in full (50 trials per case in `logs/k08/run_all.log`, and an identical quiet-system replicate of 50 trials per case in `logs/k08/run_all_2.log`, 100 trials total per case across both runs) with **6 interleaved waiting messages** per trial (`Ask(0), Tell(1), Ask(2), Tell(3), Ask(4), Tell(5)` — 3 expecting a reply, 3 fire-and-forget) on a 4-worker multi-thread Tokio `=1.54.2` runtime. R's restart latency was measured over **200 single crashes** per run on a current-thread runtime. Every trial satisfied strict message conservation (`old + new + sender_err + vanished == 6`).

### Short Answers

- **K1 (`kameo =0.22.2`, Session panics, `Permanent` and `Transient`):** Under **both** policies, **all 6 / 6** waiting messages (`3 ask, 3 tell`) survived in the reused mailbox and were handled by the **new** Session instance (0 old, 0 error, 0 vanished). The pre-panic `ActorRef` continued to reach the new instance for both `ask` and `tell`, and Session's state was **reset** (`42 -> 0`).
- **K2 before (`kameo =0.22.2`, Worker held, messages queued before Session panics, `Permanent` and `Transient`):** Under **both** policies, **all 6 / 6** waiting messages were handled by the **old** Worker instance before it processed the supervisor's `Signal::SupervisorRestart` queued behind them in FIFO order (0 new, 0 error, 0 vanished). Worker then restarted, the pre-panic `ActorRef` reached the new instance for both `ask` and `tell`, and Worker's state was **reset** (`42 -> 0`).
- **K2 after (`kameo =0.22.2`, Worker held, messages queued after Session panicked and restart signal arrived):** Outcome **diverged completely by policy**:
  - Under **`Permanent`**, **all 6 / 6** messages survived and were handled by the **new** Worker instance (0 old, 0 error, 0 vanished).
  - Under **`Transient`**, **0 / 6** were handled by either instance: all **3 / 3 `ask`s** came back to the sender as `SendError::ActorNotRunning` and all **3 / 3 `tell`s** vanished without notifying the sender (handed internally to Worker's `on_undelivered` hook), **even though** the supervisor still restarted Worker (`starts = 2`).
  - Under **both** policies, Worker restarted, the pre-panic `ActorRef` reached the new instance for both `ask` and `tell`, and Worker's state was **reset** (`42 -> 0`).
- **R (`ractor =0.16.6`, supervisor respawns under same registered name):** **0 / 6** waiting messages were handled by either instance: all **3 / 3** reply-expecting messages came back to the sender as an error (`CallResult::SenderError` / dropped oneshot) and all **3 / 3** fire-and-forget `cast`s vanished without telling the sender. A handle (`ActorRef`) taken before the panic **cannot** reach the new instance (`MessagingErr::SendErr` for both `call` and `cast`); callers must look up the replacement by registered name (`ActorRef::where_is(&name)` / `ractor::registry::where_is(&name)`). State was **reset** (`42 -> 0`). Current-thread single-crash restart latency over 200 crashes was **median 40.0 µs, p95 67 µs, max 131 µs** in Run 1 (and **median 41.0 µs, p95 82 µs, max 159 µs** in Run 2).
- **T (Plain Tokio, `N = 3`, supervisor owns `mpsc::Receiver` and lends it across `catch_unwind`):** On panics 1 through **N = 3** (including the **3rd / N-th panic**), **all 6 / 6** waiting messages were handled by the **new** worker instance, the pre-panic `mpsc::Sender` reached the new instance for both reply and no-reply messages, and worker state was **reset** (`42 -> 0`). On the **(N+1)-th (4th) panic**, the supervisor stopped for good and dropped `mpsc::Receiver`: **0 / 6** messages were handled, all **3 / 3** reply-expecting messages returned `oneshot::RecvError` to the sender, all **3 / 3** fire-and-forget messages vanished silently, and subsequent sends on the pre-panic `mpsc::Sender` failed with `SendError` (channel closed).

### How Arrival of the Supervisor's Restart Signal Was Verified in Kameo K2

Both `Session` and `Worker` were spawned via `.spawn_with_mailbox(kameo::mailbox::bounded(64))` (the same capacity as Kameo's default bounded mailbox), keeping a read-only clone of `MailboxSender<ChildActor>` to read exact channel occupancy `queued = max_capacity - capacity`. After `SetState(42)` finished and `Worker` signalled entry into `Hold`, `Signal::StartupFinished` and `Hold` had been dequeued (`queued == 0`, asserted). Under `RestForOne`, Kameo's supervisor stops `Worker` by sending `Signal::SupervisorRestart` into `Worker`'s mailbox, and nothing else writes to it while `Worker` is held:

- **K2 before:** After queuing the 6 messages we asserted `queued == 6` (`q_before=6`) before panicking Session, then waited until both Session's `on_stop` ran and `queued == 7` (`q_after_sig=7`) before releasing `Hold` (`logs/k08/run_all.log:66,71`).
- **K2 after:** With `queued == 0`, we panicked Session, waited until both Session's `on_stop` ran and `queued == 1` (`q_sig=1`, proving `Signal::SupervisorRestart` was in Worker's mailbox), then queued the 6 messages and asserted `queued == 7` (`q_after_msgs=7`) before releasing `Hold` (`logs/k08/run_all.log:76,82`).

### Summary Table: Waiting Messages, Pre-Panic Handles, and State (`k08`)

Every row below reports Run 1 (`logs/k08/run_all.log`, 50 trials × 6 messages = 300 messages; 20 trials = 120 messages for `R_CHECK_RPC_CALL`). Run 2 (`logs/k08/run_all_2.log`, identical line numbers) reproduced every single count, pattern, error variant, handle outcome, and state value **100% identically**.

| Case | Per-trial `(old,new,err,van)` across 50 trials | Pooled: Old / New / Sender Err / Vanished | Sender error variant(s) | Pre-panic handle (`ask`/`call` ; `tell`/`cast`) | Caller action if invalid | State after (`42 -> ?`) | Log reference (Run 1 ; Run 2 identical lines) |
|---|---|---|---|---|---|---|---|
| **K1 `Permanent`** | `(0,6,0,0)` × 50 | 0 / **300** (150a,150t) / 0 / 0 | — | Reaches inst 2 (`Ok(inst=2)` ; `Ok`, inst 2) | None (reused mailbox) | Reset (`0`, inst 2) | `logs/k08/run_all.log:52-56` ; `run_all_2.log:52-56` |
| **K1 `Transient`** | `(0,6,0,0)` × 50 | 0 / **300** (150a,150t) / 0 / 0 | — | Reaches inst 2 (`Ok(inst=2)` ; `Ok`, inst 2) | None (reused mailbox) | Reset (`0`, inst 2) | `logs/k08/run_all.log:57-61` ; `run_all_2.log:57-61` |
| **K2 before `Permanent`** | `(6,0,0,0)` × 50 | **300** (150a,150t) / 0 / 0 / 0 | — | Reaches inst 2 (`Ok(inst=2)` ; `Ok`, inst 2) | None (reused mailbox) | Reset (`0`, inst 2) | `logs/k08/run_all.log:62-66` ; `run_all_2.log:62-66` |
| **K2 before `Transient`** | `(6,0,0,0)` × 50 | **300** (150a,150t) / 0 / 0 / 0 | — | Reaches inst 2 (`Ok(inst=2)` ; `Ok`, inst 2) | None (reused mailbox) | Reset (`0`, inst 2) | `logs/k08/run_all.log:67-71` ; `run_all_2.log:67-71` |
| **K2 after `Permanent`** | `(0,6,0,0)` × 50 | 0 / **300** (150a,150t) / 0 / 0 | — | Reaches inst 2 (`Ok(inst=2)` ; `Ok`, inst 2) | None (reused mailbox) | Reset (`0`, inst 2) | `logs/k08/run_all.log:72-76` ; `run_all_2.log:72-76` |
| **K2 after `Transient`** | `(0,0,3,3)` × 50 | 0 / 0 / **150** (150a,0t) / **150** (0a,150t) *(actor `on_undelivered=3`)* | `SendError::ActorNotRunning` (150) | Reaches inst 2 (`Ok(inst=2)` ; `Ok`, inst 2) | None for new msgs (reused mailbox; restarted inst 2) | Reset (`0`, inst 2) | `logs/k08/run_all.log:77-82` ; `run_all_2.log:77-82` |
| **R (`ractor` main)** | `(0,0,3,3)` × 50 | 0 / 0 / **150** (150a,0t) / **150** (0a,150t) | `OneshotClosed(SenderError)` (150) | **Fails** (`MessagingErr::SendErr` ; `MessagingErr::SendErr`, handled=0) | Re-lookup via `ActorRef::where_is(&name)` (verified 50/50 `call` & `cast` reach inst 2) | Reset (`0`, inst 2) | `logs/k08/run_all.log:84-89` ; `run_all_2.log:84-89` |
| **R (Rule 5 `rpc::call` check, 20 trials)** | `(0,0,3,3)` × 20 | 0 / 0 / **60** (60a,0t) / **60** (0a,60t) | `CallResult::SenderError` (60) | **Fails** (`MessagingErr::SendErr` ; `MessagingErr::SendErr`, handled=0) | Re-lookup via `ActorRef::where_is(&name)` (20/20 reach inst 2) | Reset (`0`, inst 2) | `logs/k08/run_all.log:90-95` ; `run_all_2.log:90-95` |
| **T (1st panic, `N=3`)** | `(0,6,0,0)` × 50 | 0 / **300** (150a,150t) / 0 / 0 | — | Reaches inst 2 (`Ok(inst=2)` ; `Ok`, inst 2) | None (same `mpsc::Sender`) | Reset (`0`, inst 2) | `logs/k08/run_all.log:97-101` ; `run_all_2.log:97-101` |
| **T (N-th = 3rd panic, `N=3`)** | `(0,6,0,0)` × 50 | 0 / **300** (150a,150t) / 0 / 0 | — | Reaches inst 4 (`Ok(inst=4)` ; `Ok`, inst 4) | None (same `mpsc::Sender`) | Reset (`0`, inst 4) | `logs/k08/run_all.log:102-106` ; `run_all_2.log:102-106` |
| **T ((N+1)-th = 4th panic, `N=3`)** | `(0,0,3,3)` × 50 | 0 / 0 / **150** (150a,0t) / **150** (0a,150t) | `oneshot::RecvError` (150) | **Fails** (`SendErr(ChannelClosed)` ; `SendErr(ChannelClosed)`, handled=0) | Supervisor exited (`rx` dropped); must spawn a new supervisor + channel | Actor stopped (`SendErr(ChannelClosed)`) | `logs/k08/run_all.log:107-112` ; `run_all_2.log:107-112` |

#### Why `K2_AFTER_TRANSIENT` Dropped Messages While Still Restarting Worker

Inspecting `kameo =0.22.2`'s public source after observing the divergence confirms the mechanism recorded in our `EXTRA` logs (`work_stops=[Normal], work_starts=2, target_undeliv=3`, `logs/k08/run_all.log:82`):
1. `recv_mailbox_loop` handles `Signal::Stop | Signal::SupervisorRestart` identically via `handle_stop()`, which exits with `ActorStopReason::Normal` rather than `ActorStopReason::SupervisorRestart` (`kameo-0.22.2/src/actor/spawn.rs:554-558`, `kameo-0.22.2/src/actor/kind.rs:418-424`).
2. During teardown, `LinksInner::will_restart(&ActorStopReason::Normal)` returns `true` for `RestartPolicy::Permanent` (preserving the queued messages in `mailbox_rx`), but returns **`false`** for `RestartPolicy::Transient` (`!reason.is_normal()` is false), causing `run_actor_lifecycle` to call `drain_undelivered(&mut mailbox_rx)` — bouncing every queued `ask` with `SendError::ActorNotRunning` and handing every queued `tell` to `Actor::on_undelivered` without telling the sender (`kameo-0.22.2/src/actor/spawn.rs:260-286`, `kameo-0.22.2/src/links.rs:136-150`).
3. `notify_links` still forwards `mailbox_rx` to the supervisor, whose `CoordinationState::Coordinating` restarts every child in `waiting_for` unconditionally (`kameo-0.22.2/src/actor/kind.rs:248-267`), so Worker restarts (`starts=2`) with an emptied mailbox while the pre-panic `ActorRef` stays valid.

### Part R: Single-Crash Restart Latency (Current-Thread Runtime)

| Measurement | Run 1 (`logs/k08/run_all.log`) | Run 2 (`logs/k08/run_all_2.log`) | Log reference |
|---|---|---|---|
| **Primary restart latency (200 crashes)** | **median 40.0 µs, p95 67 µs, max 131 µs** (min 37 µs, p99 92 µs, crash 1 = 79 µs, spawn_errors = 0) | **median 41.0 µs, p95 82 µs, max 159 µs** (min 39 µs, p99 119 µs, crash 1 = 84 µs, spawn_errors = 0) | `logs/k08/run_all.log:115` ; `run_all_2.log:115` |
| Primary crashes 2..=200 (199 crashes) | min 37, median 40.0, p95 67, p99 92, max 131 µs | min 39, median 41.0, p95 82, p99 119, max 159 µs | `logs/k08/run_all.log:115` ; `run_all_2.log:115` |
| Rule 5 check: external `where_is` + `yield_now` polling (50 crashes, no supervisor notify) | min 39, **median 41.0 µs, p95 77 µs, max 102 µs** | min 39, **median 41.0 µs, p95 69 µs, max 159 µs** | `logs/k08/run_all.log:116` ; `run_all_2.log:116` |
| Control: no-panic `call(Ping)` baseline (50 calls) | min 5, median 5.0 µs, p95 11 µs, max 78 µs | min 5, median 5.0 µs, p95 8 µs, max 80 µs | `logs/k08/run_all.log:114` ; `run_all_2.log:114` |
| Control: injected 5 ms `pre_start` delay on restart (20 crashes) | min 5,532, **median 6,401.5 µs**, p95 6,528, max 6,528 µs | min 5,497, **median 6,403.0 µs**, p95 6,458, max 6,584 µs | `logs/k08/run_all.log:117` ; `run_all_2.log:117` |

### Controls and What They Showed (`k08`)

All 20-trial controls produced identical results in both `logs/k08/run_all.log` and `logs/k08/run_all_2.log`:

| Control | Setup | Expected | Observed (Run 1 & Run 2 identical) | Log reference |
|---|---|---|---|---|
| `CONTROL_K_ABSENT` | Kameo, `DoNoOp` instead of panic (20 trials) | 6 old, 0 new/err/van, state=42, starts=1 | **120/120 old**, 0 new/err/van, `starts=1`, `val=42`, pre-handle reaches inst 1 | `logs/k08/run_all.log:16-20` |
| `CONTROL_K_PRESENT_NEVER` | Kameo, `RestartPolicy::Never` on panic (20 trials) | 0 new, asks error, tells vanish, handle fails | **0 old, 0 new, 60/60 ask `ActorNotRunning`, 60/60 tell vanished** (`undeliv=3`), `starts=1`, handle `Err(ActorNotRunning)` | `logs/k08/run_all.log:21-26` |
| `CONTROL_R_ABSENT` | Ractor, `NoOp` instead of panic (20 trials) | 6 old, 0 new/err/van, state=42, starts=1 | **120/120 old**, 0 new/err/van, `starts=1`, `val=42`, pre-handle reaches inst 1 | `logs/k08/run_all.log:28-32` |
| `CONTROL_R_PRESENT_UNSUPERVISED` | Ractor, unsupervised worker panics (20 trials) | 0 new, asks error, tells vanish, handle fails | **0 old, 0 new, 60/60 ask `OneshotClosed(SenderError)`, 60/60 tell vanished**, `starts=1`, handle `MessagingErr::SendErr`, `where_is=None` | `logs/k08/run_all.log:33-38` |
| `CONTROL_T_ABSENT` | Plain Tokio, `NoOp` instead of panic (20 trials) | 6 old, 0 new/err/van, state=42, starts=1 | **120/120 old**, 0 new/err/van, `starts=1`, `val=42`, pre-handle reaches inst 1 | `logs/k08/run_all.log:40-44` |
| `CONTROL_T_PRESENT_N0` | Plain Tokio, `max_panics = 0` on panic (20 trials) | 0 new, asks error, tells vanish, handle fails | **0 old, 0 new, 60/60 ask `oneshot::RecvError`, 60/60 tell vanished**, `starts=1`, handle `SendErr(ChannelClosed)` | `logs/k08/run_all.log:45-50` |
| `CONTROL_R_LAT_NOPANIC_PING` | Ractor current-thread, no-panic `Ping` (50 calls) | Much smaller than crash+restart | Median **5.0 µs** (vs 40.0–41.0 µs crash+restart) | `logs/k08/run_all.log:114` |
| `CONTROL_R_LAT_INJECTED_5MS` | Ractor current-thread, 5 ms sleep in restarted `pre_start` (20 crashes) | Jump ≥ +5,000 µs | Median **6,401.5 µs** (Run 1) / **6,403.0 µs** (Run 2) — confirms timer spans full crash-to-replacement-ready path | `logs/k08/run_all.log:117` ; `run_all_2.log:117` |

### What Could Still Make `k08` Wrong (and Rule 5 Checks)

- **Panic hook suppression:** Installing a custom panic hook suppressed stderr formatting for the intentional panic string (`k08_intentional_panic`). While this has zero effect on message/handle/state outcomes, it removes stderr I/O from Ractor's current-thread restart latency measurement (40–41 µs). With Rust's default stderr panic printer active, wall-clock restart times would be higher by the cost of writing the panic message to stderr (and any backtrace if `RUST_BACKTRACE` is set).
- **Ractor restart latency method:** Our primary 200-crash benchmark used a supervisor-triggered `oneshot` right after `Actor::spawn_linked` returned before calling `where_is(&name)` + `call(Ping)`. Our Rule 5 cross-check (`R_LATENCY_CHECK_EXTERNAL_POLL`, 50 crashes, `logs/k08/run_all.log:116`, `run_all_2.log:116`) polled `where_is(&name)` with `tokio::task::yield_now()` and no supervisor notification channel, obtaining an almost identical median of **41.0 µs** (vs 40.0 / 41.0 µs).
- **Ractor `call` queuing mechanism:** In `R_MAIN`, reply-expecting waiting messages were enqueued synchronously using `RpcReplyPort::from(oneshot_tx)` via `cast` to guarantee FIFO ordering behind `Panic` without spawning extra tasks. Our Rule 5 cross-check (`R_CHECK_RPC_CALL`, 20 trials, `logs/k08/run_all.log:90-95`) used `ractor::rpc::call` directly via spawned tasks and confirmed the exact same `3 CallResult::SenderError` + `3 vanished` pattern on 20 / 20 trials.
- **Kameo `ask` vs `tell` during child teardown (`drain_until_children_closed`):** In our K1/K2 tests, Session and Worker had no supervised children of their own, so `drain_until_children_closed` returned immediately (`wait_children_closed` resolved immediately) without bouncing `SendError::ActorRestarting`. A supervised actor that *itself* supervises slow-to-close grandchildren could additionally bounce queued `ask`s with `SendError::ActorRestarting` while waiting for its own children to close.
- **Kameo mixed policies across children:** In K1 and K2 we applied the tested policy (`Permanent` or `Transient`) to both `Session` and `Worker`. Under `K2 after`, the message-preservation vs drain difference is governed specifically by **Worker's** `RestartPolicy` (since `Session` panicked abnormally, which restarts under both `Permanent` and `Transient`).

### Choices the Card Left Open (`k08`)

- **Number and mix of waiting messages:** Chose **6** interleaved messages (`3` reply-expecting, `3` fire-and-forget; exceeds the ≥ 4 minimum).
- **Kameo mailbox type & capacity:** Used `kameo::mailbox::bounded(64)` (matching Kameo's default capacity 64) so `MailboxSender::capacity()` could deterministically verify exact queue occupancy and restart-signal arrival.
- **Kameo policy assignment:** Applied the tested `RestartPolicy` (`Permanent` or `Transient`) to both `Session` and `Worker` in each condition, with `restart_limit(100, 60s)`.
- **How the panic was triggered:** Triggered the panic via a fire-and-forget message (`tell` / `cast` / `TMsg::Panic`) after holding the actor, with `SetState(42)` applied beforehand to verify state reset.
- **Plain Tokio `N` and channel capacity:** Chose **`N = 3`** (panics 1–3 restart; panic 4 stops for good) and bounded `mpsc::channel(64)`.
- **Multi-thread worker count:** Fixed `worker_threads(4)` for multi-thread `k08` runs; current-thread runtime used for R's restart latency.
- **Repetitions:** 50 trials per main case (2× full runs = 100 trials total per case), 20 trials per control, 200 single crashes per run for R's latency.

### Changes After Seeing Data (`k08`)

- **Added a second full quiet-system replicate (`logs/k08/run_all_2.log`):** Because `logs/k08/run_all.log` started 5 seconds after `cargo build` with a 1-minute load average of `0.54` (`logs/k08/run_all.log:10`), we ran a second full replicate after load settled to `0.18` (`logs/k08/run_all_2.log:10`). Both runs are committed and reported in full; all outcomes were identical and R's median latency was 40.0 µs (Run 1) vs 41.0 µs (Run 2). No code or parameters were changed.
- **Logged portable-script smoke test (`logs/k08/run_sh_smoke.log`):** Ran `./k08/run.sh` end-to-end via `scripts/run_logged.sh` to verify the `MAC.md` wrapper (`exit_code: 0`, `logs/k08/run_sh_smoke.log:129,133`). All waiting-message, handle, and state outcomes matched Runs 1 and 2 identically (`logs/k08/run_sh_smoke.log:26-122`), and R's primary 200-crash latency was min 36 µs, median **38.0 µs**, p95 **67 µs**, max **129 µs** (`logs/k08/run_sh_smoke.log:125`; external-poll check median 39.0 µs, `logs/k08/run_sh_smoke.log:126`; 5 ms delay control median 6,390.5 µs, `logs/k08/run_sh_smoke.log:127`).

---

## What We Did Not Do

- **macOS (Apple silicon) execution:** We have no macOS host in this environment; portable scripts (`./k01/run.sh`, `./k08/run.sh`) are documented in `MAC.md` for the coordinator to run.
- **Release-profile runs or alternative worker-thread counts:** Cards `k01` and `k08` explicitly specified debug (`dev`) builds (and 2 workers for `k01`, current-thread for `k08` Part R latency); we did not run `--release` or sweep worker counts.
- **Kameo grandchildren or `OneForAll` / `OneForOne` strategies:** Only `RestForOne` with two children (`Session`, `Worker`) under `Permanent` and `Transient` (plus `Never` as a control) was measured, as asked by `cards/k08.md`.
- **Ractor default stderr panic overhead:** Intentionally suppressed the test panic's stderr print via a sentinel-matched panic hook so logs stay concise and latency reflects runtime/framework restart work rather than terminal I/O.
