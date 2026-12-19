# Findings: Prototype c3 — OTP `RestForOne` Supervision Tree (`kameo`)

## Environment & Resolved Versions

All measurements and test runs in this document were collected on the machine below, except those in "Local macOS Results (measured by the manager)", which names its own machine:

- **Machine**: Remote Linux container (`devbox`), `Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64 GNU/Linux`
- **CPU**: `Intel(R) Xeon(R) CPU @ 2.30GHz` (`x86_64`), 4 vCPUs (`nproc = 4`)
- **Toolchain**: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Resolved crates** (pinned in `Cargo.lock`):
  - `kameo`: `0.22.2` (`kameo_macros`: `0.21.1`)
  - `tokio`: `1.54.2`

## Hypothesis & Verdict

> **Hypothesis**: `kameo` can supervise an ordered pipeline of three dependent actors (`ConnectionActor` -> `SessionActor` -> `WorkerActor`) under a `RestForOne` strategy such that a panic in `SessionActor` automatically restarts both `SessionActor` and downstream `WorkerActor` in order, while leaving upstream `ConnectionActor` untouched with its original state and generation ID intact.

**Overall verdict: `partly` (with two critical supervision failures: in-flight upstream `ask` deadlock and unordered/overlapping restarts).**

`kameo 0.22.2` ships a built-in `kameo::supervision::SupervisionStrategy::RestForOne` (`kameo-0.22.2/src/supervision.rs:300`, implemented in `kameo-0.22.2/src/actor/kind.rs:237-347`). When `WorkerActor` is idle at crash time, selective restart scope, upstream `ConnectionActor` state preservation, downstream field reconstruction, and pre-crash `ActorRef` message routing all **held**. However, two properties essential to a dependent pipeline **failed**:
1. **In-flight upstream `ask` deadlocks `RestForOne` recovery (C1, D1)**: When `WorkerActor` is inside a handler awaiting an upstream `ask` (`GetToken`) queued in `SessionActor`'s mailbox behind the crashing `CrashNow` message with no reply timeout, **coordinated `RestForOne` recovery hangs permanently** under both `RestartPolicy::Permanent` and `RestartPolicy::Transient`. **Measured** (on the remote Linux devbox): no recovery occurs within the test's ~600 ms observation window (500 ms `SessionActor` poll + 50 ms `WorkerActor` poll + 50 ms caller check), final generations stay `(1, 1, 1)`, and `WorkerActor`'s caller remains pending, while `ConnectionActor` and `PipelineSupervisor`'s own mailbox still answer. **Read from source**: nothing in `kameo 0.22.2` introduces an automatic timeout, abort, or retry to break the cycle without outside intervention (such as stopping the supervisor externally or configuring a reply timeout). Adding `kameo`'s own `AskRequest::reply_timeout(250ms)` clears the established wedge (proven with `Signal::SupervisorRestart` already queued and `worker_ask` still pending at `2.36ms`–`2.56ms`) and lets recovery complete with gate-release-to-generation-2 elapsed time of `251.549552ms` (`Permanent`) / `251.753817ms` (`Transient`) on the remote Linux devbox (which includes the remaining `250ms` reply timeout).
2. **Restart ordering ("in order", `SessionActor` before `WorkerActor`) failed**: `kameo 0.22.2` restarts coordinated children in unspecified `HashMap` iteration order and spawns replacement tasks concurrently without awaiting `on_start` completion (nor waiting for the old incarnation's `on_stop` hook to finish).

| Sub-claim | Verdict | Evidence |
| --- | --- | --- |
| Built-in `RestForOne` strategy exists | **held** | `kameo::supervision::SupervisionStrategy::RestForOne` (`src/supervision.rs:300`), selected via `Actor::supervision_strategy()` (`src/lib.rs:88`, `kameo-0.22.2/src/actor.rs:185`). Sibling order is tracked by monotonically increasing `ActorId::sequence_id` (`kameo-0.22.2/src/actor/id.rs:13, 72-79`), compared via `*child_id > &id` (`kameo-0.22.2/src/actor/kind.rs:294`). |
| Panic in idle `SessionActor` restarts `SessionActor` and `WorkerActor` with reconstructed state | **partly** (reconstructed fields **held**; clean inbox **failed**) | `rest_for_one_session_crash_restarts_session_and_worker_preserving_connection`: pre-crash owned counters `(42, 99)` reset to `(0, 0)` at generations `(2, 2)`. **Qualification (C3)**: "fresh state" means newly constructed struct fields, **not** an empty mailbox. A `SetCounter(123)` tell queued in `SessionActor` behind `CrashNow` survives into generation 2 and leaves `counter == 123` (`rest_for_one_queued_tell_behind_crash_reaches_session_gen2`). For `WorkerActor`, messages queued behind `Signal::SupervisorRestart` survive under `Permanent` (`counter == 321`, queued ask returns gen 2) but are drained/rejected under `Transient` (`on_undelivered` count 1, `counter == 0`, queued ask returns `ActorNotRunning`) even though `WorkerActor` restarts anyway. |
| Recovery succeeds while `WorkerActor` has an in-flight upstream `ask` to `SessionActor` | **failed** (without `reply_timeout`); **held** (with `AskRequest::reply_timeout`) | Trigger case (b) (`GetToken` queued behind `CrashNow`): `rest_for_one_in_flight_upstream_ask_without_timeout_{permanent,transient}` observe no recovery within ~600 ms (`recovered=false`, `final_gens=(1, 1, 1)`, Worker caller pending, `ConnectionActor` and `PipelineSupervisor` still answering); source inspection shows the cycle persists indefinitely without external intervention, and stopping the supervisor via `stop_gracefully()` externally releases Worker (`Err(HandlerError("SessionActor reply failed: ActorStopped"))`). `rest_for_one_in_flight_upstream_ask_with_reply_timeout_{permanent,transient}` establish the wedge at `2.362572ms` (`Permanent`) / `2.561368ms` (`Transient`) before the `250ms` `AskRequest::reply_timeout` expires, then recover to `(1, 2, 2)` with gate-release-to-generation-2 elapsed time of `251.549552ms` / `251.753817ms` on the remote Linux devbox. |
| Upstream `ConnectionActor` stays untouched with original owned state and generation `1` | **held** | Owned storage is established by `ConnectionActor`'s `token: Option<String>` field (`src/lib.rs:214`, not an `Arc`). Under a `SessionActor` crash, `ConnectionActor` keeps `token = Some("conn-alpha")`, `counter = 7`, `generation = 1`, and emits zero stop/start events. Crashing `ConnectionActor` itself (`rest_for_one_boundary_cases_first_and_last_child`) restarts all three and reconstructs `token = None`. |
| `SessionActor` and `WorkerActor` restart **in order** (`SessionActor` before `WorkerActor`) | **failed** | `kameo-0.22.2/src/actor/kind.rs:38, 258-265, 330` iterates `pending_mailboxes: HashMap<ActorId, BoxMailboxReceiver>` in unspecified hash order, and `kameo-0.22.2/src/supervision.rs:706-713` calls `prepared.spawn(args)` (`tokio::spawn`) without awaiting `on_start`. Counterexamples and true concurrent overlap are proven via a two-way handshake on both `current_thread` and `multi_thread` runtimes (`rest_for_one_overlaps_session_and_worker_on_start_{current_thread,multi_thread}`), and out-of-order entry is empirically observed in `rest_for_one_observes_worker_start_before_session_entry` (`session_first=21, worker_first=19` across 40 trials on the remote Linux devbox). |
| Replacement waits for old incarnation cleanup (`on_stop`) | **failed** | `run_actor_lifecycle` calls `notify_links(..., mailbox_rx)` (`kameo-0.22.2/src/actor/spawn.rs:288-292`) **before** awaiting `actor.on_stop(...)` (`src/actor/spawn.rs:295`). Proven by `rest_for_one_restarts_worker_before_old_on_stop_completes`: Worker gen 2 starts and answers `GetGeneration` while Worker gen 1 is still blocked inside `on_stop`. |
| Pre-crash `ActorRef`s still reach restarted actors | **partly** (message routing **held**; lifecycle handles **failed**) | `new_factory` (`kameo-0.22.2/src/supervision.rs:650-656, 682-716`) reuses the same `ActorId` and `MailboxSender`/`MailboxReceiver`, and `GenerationSnapshot::actor_id` (`src/lib.rs:127`) confirms at runtime that each restarted incarnation's `on_start` receives the same `ActorId`. Pre-crash `ask`/`tell` reach restarted actors (subject to the C3 `Transient` drain caveat). However, `PreparedActor::new_with` (`src/actor/spawn.rs:62-89`) mints a new `AbortHandle`, `startup_result`, and `shutdown_result` on a fresh `ActorRef` that `handle_link_died` discards (`src/actor/kind.rs:263`). Pre-crash `kill()` does not abort gen 2, while `kill()` on the gen-2 `ActorRef` captured in `on_start` does abort gen 2 and restarts it to gen 3 (`rest_for_one_caveats_stop_reason_and_stale_abort_handle`). |

## Detailed Findings & Source Citations (`kameo 0.22.2`)

### 1. In-flight upstream `ask` deadlocks `RestForOne` recovery (C1, D1, D3)

**Exact trigger distinctions**:
- **(a) `SessionActor` panics while handling `WorkerActor`'s own `ask` (does NOT wedge)**: the handler's reply sender is dropped on unwind (`kameo-0.22.2/src/message.rs:543`), so `WorkerActor` receives `SendError::ActorStopped` (`src/error.rs:330`) and exits its handler. Not tested via a Worker-originated crash (caller `ActorStopped` is exercised directly by `ask(CrashNow)`).
- **(b) `SessionActor` panics on an earlier message while `WorkerActor`'s `ask` is queued behind it (WEDGES when unbounded — covered by all four upstream-ask tests)**:
  1. `SessionActor` panics on `CrashNow`. Because `SessionActor` is a leaf actor (no children) and `will_restart` is `true`, `drain_until_children_closed` (`kameo-0.22.2/src/actor/spawn.rs:390-424`) completes immediately without draining `GetToken`, and `drain_undelivered` is skipped (`src/actor/spawn.rs:266`).
  2. `SessionActor` sends its `MailboxReceiver` (still holding `GetToken` and its `oneshot::Sender`) to `PipelineSupervisor` (`src/links.rs:178-184`).
  3. `PipelineSupervisor` enters `CoordinationState::Coordinating`, retains `SessionActor`'s `MailboxReceiver`, spawns `shutdown()` (`Signal::SupervisorRestart`) for `WorkerActor`, and waits for `WorkerActor` to stop before invoking any replacement factories (`src/actor/kind.rs:248-266, 327-343`).
  4. `WorkerActor` processes one message at a time (`src/actor/spawn.rs:524`) and never polls its mailbox for `Signal::SupervisorRestart` until its in-flight `GetToken` ask resolves.
  5. **Cycle**: `PipelineSupervisor` waits for `WorkerActor` to stop -> `WorkerActor` waits for `SessionActor` to answer `GetToken` -> `SessionActor` cannot restart until `PipelineSupervisor` exits `Coordinating`.
- **(c) Old `WorkerActor` sends an `ask` after `SessionActor` has died and before `WorkerActor` consumes `Signal::SupervisorRestart` (can also wedge — not tested, deduced from source)**: `SessionActor`'s retained `MailboxReceiver` keeps the channel open and accepting messages (`kameo-0.22.2/src/mailbox.rs:177`), forming the same cycle.

**Measured vs. source-deduced permanence**:
- **Measured** (remote Linux devbox, `rest_for_one_in_flight_upstream_ask_without_timeout_{permanent,transient}`): no recovery within the ~600 ms observation window (500 ms `SessionActor` poll + 50 ms `WorkerActor` poll + 50 ms Worker-caller check), `final_gens=(1, 1, 1)`, Worker's caller remains pending, while `ConnectionActor` (`gen=1`, `token=Some("conn-alpha")`) and `PipelineSupervisor` (`PingSupervisor -> "pong"`) continue answering their own mailboxes.
- **Deduced from source**: nothing in `kameo 0.22.2` adds an automatic reply timeout (`src/request/ask.rs:228`), shutdown abort (`src/supervision.rs:664`), or retry to clear this cycle; without outside intervention, the wedge persists indefinitely.
- **External intervention cleanup (D3)**: calling `pipeline.supervisor.stop_gracefully().await` on the responsive supervisor runs `ActorBehaviour::shutdown(self)` (`src/actor/spawn.rs:257`, `src/actor/kind.rs:463`), which drops `CoordinationState` and the retained `SessionActor` `MailboxReceiver`. Dropping that receiver drops `GetToken`'s reply sender and releases `WorkerActor`, so Worker's caller resolves with `Err(HandlerError("SessionActor reply failed: ActorStopped"))` and `supervisor.wait_for_shutdown()` completes cleanly. This is external intervention, not spontaneous recovery.

**Clearing an established wedge with `AskRequest::reply_timeout` (D1)**:
- In `rest_for_one_in_flight_upstream_ask_with_reply_timeout_{permanent,transient}` (`reply_timeout = 250ms`, `kameo-0.22.2/src/request/ask.rs:91`), after releasing `SessionActor`, the test waits until `Signal::SupervisorRestart` is queued in `WorkerActor`'s mailbox and asserts that Worker's caller is still pending and `elapsed_at_wedge < 250ms` (`2.362572ms` for `Permanent`, `2.561368ms` for `Transient` on the remote Linux devbox).
- When the `250ms` reply timeout subsequently fires, Worker's caller receives `Err(HandlerError("SessionActor reply failed: Timeout"))`, `WorkerActor` consumes `Signal::SupervisorRestart`, and both `SessionActor` and `WorkerActor` recover to `(2, 2)`. Gate release to both actors answering at generation 2 (which includes the remaining `250ms` reply timeout) was `251.549552ms` (`Permanent`) and `251.753817ms` (`Transient`) on the remote Linux devbox.

### 2. Why `RestForOne` fails ordered startup and overlaps `on_start` hooks (C5, C6)

In `kameo-0.22.2/src/actor/kind.rs:34-40, 258-265, 330`:

- `CoordinationState::Coordinating` stores `pending_mailboxes: HashMap<ActorId, BoxMailboxReceiver>`.
- When `waiting_for.is_empty()`, `handle_link_died` iterates `for (child_id, rx) in mailboxes` in unspecified `HashMap` order and invokes `(spec.factory)(rx).await`.
- `new_factory` (`kameo-0.22.2/src/supervision.rs:706-713`) calls `prepared.spawn(args)` (`tokio::spawn`, `src/actor/spawn.rs:162`) and returns immediately without awaiting `on_start` completion.

Tests establish both failure modes:
- **Forward-order counterexample & true concurrent overlap** (`rest_for_one_overlaps_session_and_worker_on_start_current_thread` and `..._multi_thread`): on generation 2, `SessionActor::on_start` signals `session_entered` and awaits `worker_notified`; `WorkerActor::on_start` awaits `session_entered`, logs `OverlapHandshake`, and signals `worker_notified`. Both tests observe `StartEntered(Session, 2) < OverlapHandshake(Worker, 2) < StartCompleted(Session, 2)` (`StartCompleted` is a completion marker logged immediately before `on_start` returns `Ok(...)`), proving both `on_start` futures were simultaneously live and disproving "Session's `on_start` completes before Worker's begins".
- **Observed out-of-order entry** (`rest_for_one_observes_worker_start_before_session_entry`): across 40 sequential crashes with synchronous `on_start` hooks on the remote Linux devbox, `Session` entered first in 21 trials and `Worker` entered first in 19 trials (reported purely as observed counts; the unordered-map + concurrent-spawn mechanism comes from source inspection).

### 3. The stop barrier does not await `on_stop` (C2)

In `kameo-0.22.2/src/actor/spawn.rs:288-296`:

- **What the supervisor waits for**: every selected child exiting its message loop, completing `drain_until_children_closed` (and `drain_undelivered` if `!is_restarting`), and delivering its `Signal::LinkDied` notification + `MailboxReceiver` via `notify_links` (`src/actor/spawn.rs:288-292`, collected in `src/actor/kind.rs:248-265`).
- **What the supervisor does NOT wait for**: `actor.on_stop(...)` (`src/actor/spawn.rs:295`) or the completion of the old lifecycle task.

Reproduced in `rest_for_one_restarts_worker_before_old_on_stop_completes`: holding generation 1 of `WorkerActor` on a gate inside `on_stop` does not prevent `WorkerActor` generation 2 from starting, completing `on_start`, and answering `GetGeneration` before generation 1's `on_stop` gate is released.

### 4. Queued messages, "fresh state", and `Transient` sibling drain (C3)

- **Crashed `SessionActor`** (`rest_for_one_queued_tell_behind_crash_reaches_session_gen2`): a `SetCounter(123)` tell queued behind `CrashNow` is retained in the reused `MailboxReceiver` and processed immediately by generation 2, leaving `counter == 123` rather than `0`. Thus "fresh state" means newly constructed actor fields, not an empty inbox.
- **Coordinated `WorkerActor`** (`rest_for_one_queued_messages_to_worker_{permanent,transient}`): gating `WorkerActor` until `Signal::SupervisorRestart` is in its mailbox (`worker_mailbox_tx.capacity()`) and queuing `Tell(SetCounter(321))` + `Ask(GetGeneration)` behind it reveals a sharp policy divergence:
  - Under **`RestartPolicy::Permanent`**: `will_restart(&ActorStopReason::Normal)` is `true`; both messages survive into generation 2 (`work_after.counter == 321`, queued ask returns `Ok(GenerationSnapshot { generation: 2, counter: 321, .. })`, `on_undelivered` not called).
  - Under **`RestartPolicy::Transient`**: `kameo-0.22.2/src/actor/spawn.rs:554-558` routes `Signal::SupervisorRestart` into `handle_stop()`, which returns `ActorStopReason::Normal` (`src/actor/kind.rs:418-424`, confirmed in `rest_for_one_caveats_stop_reason_and_stale_abort_handle`). Because `will_restart(&ActorStopReason::Normal)` (`src/links.rs:148`) returns `false`, `run_actor_lifecycle` runs `drain_undelivered` (`src/actor/spawn.rs:266-286, 430-453`): the queued `SetCounter(321)` tell is routed to `on_undelivered` (count 1, dropped by default/our observer, leaving gen 2 `counter == 0`), and the queued `GetGeneration` ask bounces with `Err(SendError::ActorNotRunning)`. Immediately afterwards, `PipelineSupervisor` restarts `WorkerActor` to generation 2 anyway because `CoordinationState::Coordinating` ignores `should_restart`.

### 5. Restart-limit exhaustion (C7, D2)

Reproduced in `rest_for_one_restart_limit_exhaustion`: with `restart_limit(1, 60s)` under `Permanent`, the first `SessionActor` crash recovers to `(1, 2, 2)`. On the second crash, `RestartTracker::record_restart` (`kameo-0.22.2/src/links.rs:346-367`) returns `MaxRestartsExceeded`; `handle_link_died` falls through to `PipelineSupervisor::on_link_died` (`src/actor/kind.rs:398`), whose default `Actor::on_link_died` (`src/actor.rs:296-321`) stops `PipelineSupervisor` with `ActorStopReason::LinkDied { id, reason: Panicked(..) }`. The test directly asserts `Ok(ActorStopReason::LinkDied)` naming `SessionActor`'s `ActorId` with a nested `ActorStopReason::Panicked` reason. Supervisor shutdown then terminates all children (`ConnectionActor` and `WorkerActor` included); all four actors return `Err(SendError::ActorNotRunning)` with final generations `(1, 2, 2)`.

### 6. Pre-crash `ActorRef` lifecycle-handle caveats & positive control

Because `PreparedActor::new_with` (`kameo-0.22.2/src/actor/spawn.rs:62-89`) mints a new `AbortHandle`, `startup_result`, and `shutdown_result` per incarnation and `handle_link_died` discards the returned `ActorRef`, any pre-crash `ActorRef` retains generation 1's `AbortHandle`, generation 1's `startup_result`, and the previous incarnation's `shutdown_result` cell (which may already be populated or still pending while generation 1's `on_stop` finishes). In `rest_for_one_caveats_stop_reason_and_stale_abort_handle`:
- Setting gen 2's counter to `55` and calling `pipeline.session.kill()` on the pre-crash `ActorRef` leaves gen 2 alive at `generation == 2, counter == 55` (`session_gen == 2`).
- Positive control: calling `kill()` on the generation-2 `ActorRef` captured in `SessionActor::on_start` aborts gen 2 and triggers a `RestForOne` restart of `SessionActor` and `WorkerActor` to generation `3` (`sess_counter == 0`).

### 7. Observed timings

Measured on the remote Linux container (`Linux devbox 6.18.65 x86_64`, `Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 vCPUs, unoptimized `dev` test profile):
- Idle `WorkerActor` (`rest_for_one_session_crash_restarts_session_and_worker_preserving_connection`): `387.549µs` from `session.tell(CrashNow)` to both `SessionActor` and `WorkerActor` answering `GetGeneration` at generation 2 (`sess_transient_errs=[]`, `work_transient_errs=[]`).
- In-flight `WorkerActor` ask with `AskRequest::reply_timeout(250ms)`: wedge established at `2.362572ms` (`Permanent`) / `2.561368ms` (`Transient`); gate release to both actors answering at generation 2 (which includes the remaining `250ms` reply timeout) was `251.549552ms` (`Permanent`) and `251.753817ms` (`Transient`).

## Quoted Test Output

All outputs below were captured at commit `5e869af` inside `prototypes/c3_kameo_rest_for_one/` on the remote Linux container (`Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64 GNU/Linux`, `Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 vCPUs, `rustc 1.99.1`):

### `cargo test`

```text
   Compiling c3_kameo_rest_for_one v0.1.0 (/home/antigravity/BiscuitBin/transect/prototypes/c3_kameo_rest_for_one)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 6.39s
     Running unittests src/lib.rs (target/debug/deps/c3_kameo_rest_for_one-23abd75f2ade2dd1)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/rest_for_one.rs (target/debug/deps/rest_for_one-9e00d82fe9a5a0b2)

running 15 tests
test rest_for_one_caveats_stop_reason_and_stale_abort_handle ... ok
test rest_for_one_boundary_cases_first_and_last_child ... ok
test rest_for_one_in_flight_upstream_ask_with_reply_timeout_transient ... ok
test rest_for_one_in_flight_upstream_ask_with_reply_timeout_permanent ... ok
test rest_for_one_overlaps_session_and_worker_on_start_current_thread ... ok
test rest_for_one_overlaps_session_and_worker_on_start_multi_thread ... ok
test rest_for_one_queued_messages_to_worker_permanent ... ok
test rest_for_one_queued_messages_to_worker_transient ... ok
test rest_for_one_queued_tell_behind_crash_reaches_session_gen2 ... ok
test rest_for_one_restart_limit_exhaustion ... ok
test rest_for_one_observes_worker_start_before_session_entry ... ok
test rest_for_one_restarts_worker_before_old_on_stop_completes ... ok
test rest_for_one_session_crash_restarts_session_and_worker_preserving_connection ... ok
test rest_for_one_in_flight_upstream_ask_without_timeout_permanent ... ok
test rest_for_one_in_flight_upstream_ask_without_timeout_transient ... ok

test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.61s

   Doc-tests c3_kameo_rest_for_one

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Diagnostic lines (`cargo test -- --test-threads=1 --nocapture`)

```text
[caveats] worker_stop_reason=Some("Normal") after_stale_kill=GenerationSnapshot { generation: 2, counter: 55, actor_id: ActorId(6) } after_gen2_kill=(sess_gen=3, sess_counter=0, work_gen=3)
[c1_in_flight_reply_timeout_permanent] policy=Permanent reply_timeout=250ms elapsed_at_wedge=2.362572ms recovered=true release_to_gen2_elapsed=251.549552ms worker_caller=Err("SessionActor reply failed: Timeout") final_gens=(1, 2, 2) supervisor_pong="pong"
[c1_in_flight_reply_timeout_transient] policy=Transient reply_timeout=250ms elapsed_at_wedge=2.561368ms recovered=true release_to_gen2_elapsed=251.753817ms worker_caller=Err("SessionActor reply failed: Timeout") final_gens=(1, 2, 2) supervisor_pong="pong"
[c1_in_flight_no_timeout_permanent] policy=Permanent recovered=false worker_caller=pending(timed_out_50ms) worker_caller_after_sup_stop=Err("SessionActor reply failed: ActorStopped") conn_alive=true(gen=1,token=Some("conn-alpha")) supervisor_pong="pong" final_gens=(1, 1, 1)
[c1_in_flight_no_timeout_transient] policy=Transient recovered=false worker_caller=pending(timed_out_50ms) worker_caller_after_sup_stop=Err("SessionActor reply failed: ActorStopped") conn_alive=true(gen=1,token=Some("conn-alpha")) supervisor_pong="pong" final_gens=(1, 1, 1)
[order_trials] trials=40 session_first=21 worker_first=19
[overlap_handshake_current_thread] post_crash_events=[Stopped { stage: Session, generation: 1, reason: "Panicked { err: \"SessionActor intentional crash (generation 1)\" }" }, Stopped { stage: Worker, generation: 1, reason: "Normal" }, StartEntered { stage: Worker, generation: 2 }, StartEntered { stage: Session, generation: 2 }, OverlapHandshake { stage: Worker, generation: 2 }, StartCompleted { stage: Worker, generation: 2 }, StartCompleted { stage: Session, generation: 2 }]
[overlap_handshake_multi_thread] post_crash_events=[Stopped { stage: Session, generation: 1, reason: "Panicked { err: \"SessionActor intentional crash (generation 1)\" }" }, Stopped { stage: Worker, generation: 1, reason: "Normal" }, StartEntered { stage: Worker, generation: 2 }, StartEntered { stage: Session, generation: 2 }, OverlapHandshake { stage: Worker, generation: 2 }, StartCompleted { stage: Worker, generation: 2 }, StartCompleted { stage: Session, generation: 2 }]
[c3_worker_queued_permanent] policy=Permanent work_after=GenerationSnapshot { generation: 2, counter: 321, actor_id: ActorId(39) } queued_ask_res=Ok(GenerationSnapshot { generation: 2, counter: 321, actor_id: ActorId(39) }) undelivered_counts=[]
[c3_worker_queued_transient] policy=Transient work_after=GenerationSnapshot { generation: 2, counter: 0, actor_id: ActorId(43) } queued_ask_res=Err(ActorNotRunning) undelivered_counts=[1]
[c3_session_queued_tell] session_gen=2 session_counter=123 worker_gen=2
[c7_limit_exhausted] sup_shutdown="LinkDied { id: ActorId(50), reason: Panicked { err: \"SessionActor intentional crash (generation 2)\" } }" final_gens=(1, 2, 2) post_exhaustion=(conn=Err(ActorNotRunning), sess=Err(ActorNotRunning), work=Err(ActorNotRunning), sup=Err(ActorNotRunning))
[c2_on_stop_not_awaited] events_while_blocked=[Stopped { stage: Session, generation: 1, reason: "Panicked { err: \"SessionActor intentional crash (generation 1)\" }" }, StartEntered { stage: Worker, generation: 2 }, StartCompleted { stage: Worker, generation: 2 }, StartEntered { stage: Session, generation: 2 }, StartCompleted { stage: Session, generation: 2 }]
[c2_on_stop_not_awaited] events_after_release=[Stopped { stage: Session, generation: 1, reason: "Panicked { err: \"SessionActor intentional crash (generation 1)\" }" }, StartEntered { stage: Worker, generation: 2 }, StartCompleted { stage: Worker, generation: 2 }, StartEntered { stage: Session, generation: 2 }, StartCompleted { stage: Session, generation: 2 }, Stopped { stage: Worker, generation: 1, reason: "Normal" }]
[primary] recovery_elapsed=387.549µs sess_transient_errs=[] work_transient_errs=[] post_crash_events=[Stopped { stage: Session, generation: 1, reason: "Panicked { err: \"SessionActor intentional crash (generation 1)\" }" }, Stopped { stage: Worker, generation: 1, reason: "Normal" }, StartEntered { stage: Worker, generation: 2 }, StartCompleted { stage: Worker, generation: 2 }, StartEntered { stage: Session, generation: 2 }, StartCompleted { stage: Session, generation: 2 }]
```

### `cargo clippy --lib -- -D warnings` (unchanged `src/lib.rs` since `98acc17`)

```text
    Checking c3_kameo_rest_for_one v0.1.0 (/home/antigravity/BiscuitBin/transect/prototypes/c3_kameo_rest_for_one)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.55s
```

## Local macOS Results (measured by the manager)

The builder's numbers above are from the remote Linux container. Everything in this section was measured by the manager on a second machine, from the same `Cargo.lock`:

- **Machine**: macOS 26.4 (`Darwin 25.4.0 arm64`), Apple M5 Pro, 18 cores
- **Toolchain**: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Command**: `cargo test --locked` inside `prototypes/c3_kameo_rest_for_one/`, unoptimized test profile
- **Commits**: the quoted output is from `1264239`; the 30-run table is from `ee06c08`. The last commit that changes code is `5e869af`; every later commit changes only this file.

### Platform differences

None in which tests pass: 15 of 15 pass on both machines, and every verdict in the table above is the same on macOS. Only timings differ.

| Measurement | Remote Linux (builder, one run at `5e869af`) | Local macOS (manager, 30 consecutive serial runs, `--test-threads=1`, at `ee06c08`) |
| --- | --- | --- |
| Tests passing | 15 of 15 | 15 of 15 in each of 30 runs; 0 failures |
| Recovery with an idle `WorkerActor` (`tell(CrashNow)` to both actors answering at generation 2) | `387.549µs` | `86.459µs` to `411.209µs` (30 values) |
| Upstream ask in flight, no reply timeout | no recovery in about 600 ms; generations `(1, 1, 1)` | no recovery in about 600 ms in all 60 test executions; generations `(1, 1, 1)` |
| Upstream ask in flight, 250 ms reply timeout: restart signal seen queued with the caller still pending | `2.362572ms`, `2.561368ms` after the ask was enqueued | `2.083583ms` to `3.132958ms` (60 values) |
| The same: gate release to both actors answering at generation 2 (includes the reply timeout) | `251.549552ms`, `251.753817ms` | `250.880916ms` to `253.147584ms` (60 values) |
| `WorkerActor`'s start hook entered before `SessionActor`'s, of 40 crashes | 19 | 12 to 24 per run (30 runs) |

The table's runs are serial so that every diagnostic line is whole. Run with the default parallel test threads, 30 consecutive runs also passed 30 of 30 at each of `7bf0abf`, `98acc17`, `fb857f9` (after a clean build, see below) and `1264239`. In those parallel runs the tests' diagnostic lines interleave: at `1264239` only 21 of the 30 idle-recovery lines were whole (`115.541µs` to `390.125µs`), which is why the table uses the serial runs.

### The no-recovery observation, widened to 60 s

The committed tests watch the wedged pipeline for about 600 ms. To check that this is not a slow recovery, the manager ran an untracked copy of the crate at `98acc17` with `probe_window` raised from 500 ms to 60 s and the outer timeout to 90 s, and nothing else changed. Both no-timeout tests passed after `60.11s`: no recovery within 60 s, generations `(1, 1, 1)`, `ConnectionActor` and the supervisor still answering, under `Permanent` and under `Transient`. This variant is not committed. The arrangement of the no-timeout tests up to the observation window is the same at `5e869af`. That the wedge lasts indefinitely remains read from the kameo source, as stated above; 60 s is the longest it has been measured.

### `cargo test --locked` at `1264239`

```text
   Compiling c3_kameo_rest_for_one v0.1.0 (prototypes/c3_kameo_rest_for_one)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.44s
     Running unittests src/lib.rs (target/debug/deps/c3_kameo_rest_for_one-86ea1b586fac84ce)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/rest_for_one.rs (target/debug/deps/rest_for_one-c03d74dd3c91b68c)

running 15 tests
test rest_for_one_queued_tell_behind_crash_reaches_session_gen2 ... ok
test rest_for_one_overlaps_session_and_worker_on_start_current_thread ... ok
test rest_for_one_queued_messages_to_worker_permanent ... ok
test rest_for_one_queued_messages_to_worker_transient ... ok
test rest_for_one_restart_limit_exhaustion ... ok
test rest_for_one_caveats_stop_reason_and_stale_abort_handle ... ok
test rest_for_one_overlaps_session_and_worker_on_start_multi_thread ... ok
test rest_for_one_boundary_cases_first_and_last_child ... ok
test rest_for_one_session_crash_restarts_session_and_worker_preserving_connection ... ok
test rest_for_one_restarts_worker_before_old_on_stop_completes ... ok
test rest_for_one_observes_worker_start_before_session_entry ... ok
test rest_for_one_in_flight_upstream_ask_with_reply_timeout_transient ... ok
test rest_for_one_in_flight_upstream_ask_with_reply_timeout_permanent ... ok
test rest_for_one_in_flight_upstream_ask_without_timeout_permanent ... ok
test rest_for_one_in_flight_upstream_ask_without_timeout_transient ... ok

test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.61s

   Doc-tests c3_kameo_rest_for_one

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Diagnostic lines (`cargo test --locked -- --test-threads=1 --nocapture`) at `1264239`

```text
[caveats] worker_stop_reason=Some("Normal") after_stale_kill=GenerationSnapshot { generation: 2, counter: 55, actor_id: ActorId(6) } after_gen2_kill=(sess_gen=3, sess_counter=0, work_gen=3)
[c1_in_flight_reply_timeout_permanent] policy=Permanent reply_timeout=250ms elapsed_at_wedge=2.342917ms recovered=true release_to_gen2_elapsed=252.608959ms worker_caller=Err("SessionActor reply failed: Timeout") final_gens=(1, 2, 2) supervisor_pong="pong"
[c1_in_flight_reply_timeout_transient] policy=Transient reply_timeout=250ms elapsed_at_wedge=2.367291ms recovered=true release_to_gen2_elapsed=252.867584ms worker_caller=Err("SessionActor reply failed: Timeout") final_gens=(1, 2, 2) supervisor_pong="pong"
[c1_in_flight_no_timeout_permanent] policy=Permanent recovered=false worker_caller=pending(timed_out_50ms) worker_caller_after_sup_stop=Err("SessionActor reply failed: ActorStopped") conn_alive=true(gen=1,token=Some("conn-alpha")) supervisor_pong="pong" final_gens=(1, 1, 1)
[c1_in_flight_no_timeout_transient] policy=Transient recovered=false worker_caller=pending(timed_out_50ms) worker_caller_after_sup_stop=Err("SessionActor reply failed: ActorStopped") conn_alive=true(gen=1,token=Some("conn-alpha")) supervisor_pong="pong" final_gens=(1, 1, 1)
[order_trials] trials=40 session_first=20 worker_first=20
[overlap_handshake_current_thread] post_crash_events=[Stopped { stage: Session, generation: 1, reason: "Panicked { err: \"SessionActor intentional crash (generation 1)\" }" }, Stopped { stage: Worker, generation: 1, reason: "Normal" }, StartEntered { stage: Worker, generation: 2 }, StartEntered { stage: Session, generation: 2 }, OverlapHandshake { stage: Worker, generation: 2 }, StartCompleted { stage: Worker, generation: 2 }, StartCompleted { stage: Session, generation: 2 }]
[overlap_handshake_multi_thread] post_crash_events=[Stopped { stage: Session, generation: 1, reason: "Panicked { err: \"SessionActor intentional crash (generation 1)\" }" }, Stopped { stage: Worker, generation: 1, reason: "Normal" }, StartEntered { stage: Session, generation: 2 }, StartEntered { stage: Worker, generation: 2 }, OverlapHandshake { stage: Worker, generation: 2 }, StartCompleted { stage: Worker, generation: 2 }, StartCompleted { stage: Session, generation: 2 }]
[c3_worker_queued_permanent] policy=Permanent work_after=GenerationSnapshot { generation: 2, counter: 321, actor_id: ActorId(39) } queued_ask_res=Ok(GenerationSnapshot { generation: 2, counter: 321, actor_id: ActorId(39) }) undelivered_counts=[]
[c3_worker_queued_transient] policy=Transient work_after=GenerationSnapshot { generation: 2, counter: 0, actor_id: ActorId(43) } queued_ask_res=Err(ActorNotRunning) undelivered_counts=[1]
[c3_session_queued_tell] session_gen=2 session_counter=123 worker_gen=2
[c7_limit_exhausted] sup_shutdown="LinkDied { id: ActorId(50), reason: Panicked { err: \"SessionActor intentional crash (generation 2)\" } }" final_gens=(1, 2, 2) post_exhaustion=(conn=Err(ActorNotRunning), sess=Err(ActorNotRunning), work=Err(ActorNotRunning), sup=Err(ActorNotRunning))
[c2_on_stop_not_awaited] events_while_blocked=[Stopped { stage: Session, generation: 1, reason: "Panicked { err: \"SessionActor intentional crash (generation 1)\" }" }, StartEntered { stage: Worker, generation: 2 }, StartCompleted { stage: Worker, generation: 2 }, StartEntered { stage: Session, generation: 2 }, StartCompleted { stage: Session, generation: 2 }]
[c2_on_stop_not_awaited] events_after_release=[Stopped { stage: Session, generation: 1, reason: "Panicked { err: \"SessionActor intentional crash (generation 1)\" }" }, StartEntered { stage: Worker, generation: 2 }, StartCompleted { stage: Worker, generation: 2 }, StartEntered { stage: Session, generation: 2 }, StartCompleted { stage: Session, generation: 2 }, Stopped { stage: Worker, generation: 1, reason: "Normal" }]
[primary] recovery_elapsed=107.833µs sess_transient_errs=[] work_transient_errs=[] post_crash_events=[Stopped { stage: Session, generation: 1, reason: "Panicked { err: \"SessionActor intentional crash (generation 1)\" }" }, Stopped { stage: Worker, generation: 1, reason: "Normal" }, StartEntered { stage: Session, generation: 2 }, StartCompleted { stage: Session, generation: 2 }, StartEntered { stage: Worker, generation: 2 }, StartCompleted { stage: Worker, generation: 2 }]
```

### What the manager checked beyond the runs

- Read in `kameo-0.22.2/src/`, independently of the builder's summary: `RestForOne` selects siblings by `ActorId` comparison (`actor/kind.rs:290-299`); siblings are stopped by spawned shutdown tasks and restarted by iterating a `HashMap` (`actor/kind.rs:259-264`, `334-337`); the factory spawns without awaiting `on_start` (`supervision.rs:682-713`); `notify_links` runs before `on_stop` (`actor/spawn.rs:288-295`); `will_restart` is false for `Normal` under `Transient` (`links.rs:136-150`); `kill` aborts the handle stored in that `ActorRef` (`actor/actor_ref.rs:306`); the one `unsafe` (`error.rs:80`); the default mailbox is bounded at 64 (`actor.rs:45`), the same capacity the prototype passes explicitly for `WorkerActor`.
- Read every test at `1264239`: the token and counters are actor-owned and set by messages before the crash; generations come from `on_start`; each wait is bounded; the restart is kameo's own, with nothing hand-rolled.
- A manager error, corrected: the 60 s copy shared this crate's `target/` directory, and the first local run at `fb857f9` silently reused its test binary (it took 60 s). Those two outputs were set aside, the crate's build was cleaned, and every local number in this section comes from runs made after that.

## Review

### Round 1 (`e314af7`)

Adversarial read-only review by **`gpt-6-astra` through `codex exec` (read-only)** (`reviews/codex-e314af7.md`), with manager follow-up requests (`reviews/manager-requests-e314af7.md`):

| ID | Finding | Verdict | Resolution |
| --- | --- | --- | --- |
| C1 | Recovery with an in-flight upstream `ask` (Worker awaiting Session behind `CrashNow`) untested; possible deadlock | **accepted** | Added gated tests `rest_for_one_in_flight_upstream_ask_without_timeout_{permanent,transient}` (reproduced wedge; elevated to first paragraph) and `..._with_reply_timeout_{permanent,transient}` using `kameo`'s `AskRequest::reply_timeout`. |
| C2 | Stop barrier does not wait for `on_stop` completion; `shutdown_result` wording too strong | **accepted** | Added `rest_for_one_restarts_worker_before_old_on_stop_completes` proving gen 2 starts and answers while gen 1 is blocked in `on_stop`. Documented exact supervisor barrier and revised `shutdown_result` wording to allow it to be still pending. |
| C3 | "Fresh state" means reconstructed fields, not an empty mailbox; queued messages behave differently under `Permanent` vs `Transient` | **accepted** | Added gated tests `rest_for_one_queued_tell_behind_crash_reaches_session_gen2` and `rest_for_one_queued_messages_to_worker_{permanent,transient}`. Qualified "fresh state" and "message continuity" in the verdict table and Detailed Findings. |
| C4 | `poll_until_generation` checked deadline only after `ask(...).await` returned | **accepted** | Wrapped the entire `poll_until_generation` loop (all `ask`s included) in `tokio::time::timeout`, and wrapped every test in an outer 10 s `tokio::time::timeout`. |
| C5 | Overlap tests could pass without true concurrent overlap due to stored `Notify` permit; `StartCompleted` is a marker | **accepted** | Reworded as forward-order counterexamples + true overlap, upgraded `StartupOverlapProbe` to a two-way handshake (`StartEntered(Session, 2) < OverlapHandshake(Worker, 2) < StartCompleted(Session, 2)`), and labelled `StartCompleted` as a pre-return marker. |
| C6 | 40-trial test name overclaimed causation and cited an unjustified `2^-40` / 50% probability | **accepted** | Renamed to `rest_for_one_observes_worker_start_before_session_entry`, removed the `2^-40` / 50% claims, reported counts purely as observations, and kept causal mechanism attributed to source inspection. |
| C7 | Missing failure paths: restart-limit exhaustion and window reset, replacement `on_start` failure, and second crash during coordination | **accepted** | Added bounded `rest_for_one_restart_limit_exhaustion` test (reproduced full tree teardown when `PipelineSupervisor` stops with `LinkDied`); restart-window reset, replacement `on_start` failure, and second crash during coordination are listed under "What Could Not Be Tested". |
| C8 | Unquoted prior-run numbers and inaccurate Clippy test-exemption explanation | **accepted** | Removed all unquoted prior-run numbers; quoted verbatim output for `cargo test`, `--nocapture` diagnostics, and `cargo clippy --lib -- -D warnings`. Corrected Clippy explanation to match root `clippy.toml:26-38` (no test exemption; tests lift via reasoned `#[expect]`). |
| C9 | `ActorId` reuse and token ownership assertions attributed too much to runtime checks | **accepted** | Returned `on_start`-captured `actor_id` in `GenerationSnapshot` alongside source attribution (`src/supervision.rs:641, 651, 706`), and attributed token ownership directly to `ConnectionActor.token: Option<String>` (`src/lib.rs:214`). Also added the optional gen-2 `kill()` positive control in `rest_for_one_caveats_stop_reason_and_stale_abort_handle`. |

### Round 2 (`fb857f9`)

Narrow read-only review by **`gpt-6-astra` through `codex exec` (read-only)** (`reviews/codex-fb857f9.md`), with manager follow-up requests (`reviews/manager-requests-fb857f9.md`):

| ID | Finding | Verdict | Resolution |
| --- | --- | --- | --- |
| D1 | Reply-timeout tests started a 50 ms timer before Session release and did not prove the wedge formed before expiry; ~52 ms was not isolated restart latency | **accepted** | Raised `reply_timeout` to `250ms` in `run_in_flight_upstream_ask_with_reply_timeout`; after releasing Session, waited for `Signal::SupervisorRestart` in `WorkerActor`'s mailbox (`wait_for_queued_signals`), asserted `worker_ask` was still pending (`tokio::select! { biased; ... }`) and `elapsed_at_wedge < 250ms` (`2.36ms`–`2.56ms`). Labelled `251.55ms`–`251.75ms` as gate-release-to-generation-2 elapsed time including remaining reply timeout. |
| D2 | `rest_for_one_restart_limit_exhaustion` printed `get_shutdown_result()` without asserting `LinkDied` | **accepted** | Directly asserted `Ok(ActorStopReason::LinkDied { id, reason })` naming `SessionActor`'s `ActorId` with a nested `ActorStopReason::Panicked` reason. |
| D3 | Clean-up comment in no-timeout helper wrongly stated graceful supervisor shutdown would also block on Worker | **accepted** | Replaced the comment and kill sequence with `pipeline.supervisor.stop_gracefully().await`, asserting that Worker's caller resolves with an error (`Err(HandlerError("SessionActor reply failed: ActorStopped"))`) and supervisor shutdown finishes within 2 s, documented as external intervention rather than spontaneous recovery. |
| D4 | `poll_until_generation` comment overstated strict deadline enforcement (Tokio polls inner future before checking timer) | **accepted** | Softened the doc comment in `tests/rest_for_one.rs` to state accurately that `tokio::time::timeout` bounds the whole polling loop without promising a reply ready at the boundary can never win a poll. |
| D5 | Accepted C7 omitted restart-window reset from resolution and limitations | **accepted** | Qualified C7's resolution row above and added restart-window reset to "What Could Not Be Tested". |

## Deviations from the Prompt & Why

1. **Standalone crate with `[workspace]` table**: Per builder brief override, created an isolated crate under `prototypes/c3_kameo_rest_for_one/` with its own `[workspace]`, `Cargo.toml`, and `Cargo.lock` rather than modifying the root workspace.
2. **Exact `kameo 0.22.2` API**:
   - Supervision strategy is configured by overriding `fn supervision_strategy() -> SupervisionStrategy` on a supervisor `Actor` (`PipelineSupervisor`) and attaching children via `Child::supervise(&supervisor, args).restart_policy(...).restart_limit(...).spawn().await` (or `spawn_with_mailbox`).
   - Custom message reply structs require `#[derive(kameo::Reply)]` (`GenerationSnapshot`).
3. **Falsifiable assertions, bounded polling, and negative/edge tests**:
   - Mutated `ConnectionActor` owned state (`token = Some("conn-alpha")`, `counter = 7`), `SessionActor` owned counter (`42`), and `WorkerActor` owned counter (`99`) pre-crash.
   - Replaced bare sleeps with `poll_until_generation` wrapped in `tokio::time::timeout`, and wrapped every test in an outer 10 s timeout.
   - Wired `ConnectionActor -> SessionActor -> WorkerActor` with real `ActorRef` links (`ReadUpstreamToken`, `ReadUpstreamTokenGated`) and added deterministic gated tests for in-flight upstream `ask` deadlock and `reply_timeout` recovery, `on_stop` concurrency, queued messages behind crash/restart, two-way `on_start` overlap, restart-limit exhaustion, and generation-2 `kill()` positive control.

## Repository `AGENTS.md` Invariant Audit

Although `AGENTS.md` binds product crates rather than this throwaway prototype, adopting `kameo` in product code would interact with `transect`'s invariants as follows:

- **`unsafe` code**: `prototypes/c3_kameo_rest_for_one/src/lib.rs` sets `#![forbid(unsafe_code)]` and uses zero `unsafe`. However, `kameo 0.22.2` itself contains one explicit `unsafe` call (`std::mem::transmute` for `PANIC_HOOK` in `kameo-0.22.2/src/error.rs:80`).
- **Panics (`clippy::panic`) & `panic = "unwind"`**:
  - `src/lib.rs` uses `panic!` inside the three `Message<CrashNow>::handle` implementations (`src/lib.rs:316, 467, 670`) specifically to test panic-triggered supervision recovery; all non-crash handlers avoid `panic!`, `unwrap()`, and `expect()` (returning `Result` or using `PoisonError::into_inner`).
  - `kameo`'s panic recovery relies on `AssertUnwindSafe(...).catch_unwind().await` (`kameo-0.22.2/src/actor/kind.rs:186`) and therefore requires `panic = "unwind"`. Error-returning `tell` messages (`Message::Reply = Result<T, E>` returning `Err(e)`) can still trigger `on_panic` without an unwinding panic (`kameo-0.22.2/src/message.rs:552`, `src/actor/kind.rs:202, 436`).
- **Root `clippy.toml` inheritance**: Running `cargo clippy --all-targets` inside `prototypes/c3_kameo_rest_for_one/` inherits the repository root's `clippy.toml` by upward directory search. `clippy.toml:26-38` bans `assert!`, `assert_eq!`, `assert_ne!`, and their `debug_` forms everywhere with **no test exemption**; product test modules lift the ban explicitly with a reasoned `#[expect(clippy::disallowed_macros, reason = "...")]`. `cargo clippy --lib -- -D warnings` passes cleanly (quoted above).
- **Dependency policy (decision 0005)**: Dependencies in `prototypes/c3_kameo_rest_for_one/Cargo.toml` are standalone for the prototype without decision notes.

## What Could Not Be Tested

- **macOS (Apple silicon) runtime behavior**: Not measured by the builder (it runs on a remote x86_64 Linux container). The manager measured it; see "Local macOS Results (measured by the manager)".
- **`panic = "abort"`**: Not tested; by source inspection (`catch_unwind` in `kameo-0.22.2/src/actor/kind.rs:186`), `panic = "abort"` terminates the process immediately instead of triggering supervision.
- **Trigger cases (a) and (c) for upstream `ask` during crash**: Case (a) (`SessionActor` panicking while handling `WorkerActor`'s own ask, expected not to wedge per `src/message.rs:543`) and case (c) (old `WorkerActor` sending an ask after `SessionActor` has died and before consuming `Signal::SupervisorRestart`, expected to wedge per `src/mailbox.rs:177`) were not runtime-tested; only case (b) is covered by the upstream-ask tests.
- **Restart-window reset after `restart_window` elapses (C7 / D5)**: Not runtime-tested; `rest_for_one_restart_limit_exhaustion` tests two crashes within a 60 s window (`kameo-0.22.2/src/links.rs:351` resets `restart_count` when `now.duration_since(last_restart) > restart_window`).
- **Failure in a replacement actor's `on_start` (C7, source-derived risk)**: Not runtime-tested. Follows a separate error branch without a constructed actor (`kameo-0.22.2/src/actor/spawn.rs:329-364`).
- **Second crash of an earlier sibling during `CoordinationState::Coordinating` (C7, source-derived risk)**: Not runtime-tested. By inspection of `kameo-0.22.2/src/actor/kind.rs:248-267, 339`, the `Coordinating` branch handles only IDs in `waiting_for`; an earlier sibling failing mid-coordination falls through and overwrites `self.coordination`, risking dropped retained `MailboxReceiver`s and wedged waits.
- **Shutdown ordering across multiple downstream siblings (4+ actors)**: Not runtime-tested with two or more younger siblings. By inspection of `kameo-0.22.2/src/actor/kind.rs:290-300, 334-337`, younger siblings are shut down concurrently via `tokio::spawn(shutdown())` in `HashMap` order rather than OTP's reverse-spawn-order sequential teardown.
- **`RestartPolicy::Never` on a downstream sibling under `RestForOne`**: Not runtime-tested. By inspection of `kameo-0.22.2/src/actor/kind.rs:248-266`, `CoordinationState::Coordinating` invokes `(spec.factory)(rx).await` unconditionally without calling `spec.should_restart(&reason)`, contradicting the comment in `kameo-0.22.2/src/links.rs:289-292`.
- **Remote / distributed supervision** (`feature = "remote"` / `libp2p`): Out of scope for this local supervision prototype.
