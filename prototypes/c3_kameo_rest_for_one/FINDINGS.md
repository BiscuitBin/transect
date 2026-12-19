# Findings: Prototype c3 — OTP `RestForOne` Supervision Tree (`kameo`)

## Environment & Resolved Versions

All measurements and test runs in this document were collected on:

- **Machine**: Remote Linux container (`devbox`), `Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64 GNU/Linux`
- **CPU**: `Intel(R) Xeon(R) CPU @ 2.30GHz` (`x86_64`), 4 vCPUs (`nproc = 4`)
- **Toolchain**: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Resolved crates** (pinned in `Cargo.lock`):
  - `kameo`: `0.22.2` (`kameo_macros`: `0.21.1`)
  - `tokio`: `1.54.2`

## Hypothesis & Verdict

> **Hypothesis**: `kameo` can supervise an ordered pipeline of three dependent actors (`ConnectionActor` -> `SessionActor` -> `WorkerActor`) under a `RestForOne` strategy such that a panic in `SessionActor` automatically restarts both `SessionActor` and downstream `WorkerActor` in order, while leaving upstream `ConnectionActor` untouched with its original state and generation ID intact.

**Overall verdict: `partly`**

`kameo 0.22.2` ships a built-in `kameo::supervision::SupervisionStrategy::RestForOne` (`kameo-0.22.2/src/supervision.rs:300`, implemented in `kameo-0.22.2/src/actor/kind.rs:237-347`). Selective restart scope, upstream state preservation, downstream fresh-state reset, and pre-crash `ActorRef` message continuity all **held**. However, **restart ordering ("in order", `SessionActor` before `WorkerActor`) failed**: `kameo 0.22.2` restarts coordinated children in randomized `HashMap` iteration order and spawns them concurrently without awaiting `on_start` completion.

| Sub-claim | Verdict | Evidence |
| --- | --- | --- |
| Built-in `RestForOne` strategy exists | **held** | `kameo::supervision::SupervisionStrategy::RestForOne` (`src/supervision.rs:300`), selected via `Actor::supervision_strategy()` (`src/actor.rs:185`). Sibling order is tracked by monotonically increasing `ActorId::sequence_id` (`src/actor/id.rs:13, 72-79`), compared via `*child_id > &id` (`src/actor/kind.rs:294`). |
| Panic in `SessionActor` restarts `SessionActor` and `WorkerActor` with fresh state | **held** | `rest_for_one_session_crash_restarts_session_and_worker_preserving_connection`: pre-crash owned counters `(42, 99)` reset to `(0, 0)` at generations `(2, 2)`. |
| Upstream `ConnectionActor` stays untouched with original owned state and generation `1` | **held** | `ConnectionActor` keeps owned `token = Some("conn-alpha")`, owned `counter = 7`, `generation = 1`, and emits zero stop/start events. Crashing `ConnectionActor` itself (`rest_for_one_boundary_cases_first_and_last_child`) wipes `token` back to `None`, falsifying any shared-`Arc` shortcut. |
| `SessionActor` and `WorkerActor` restart **in order** (`SessionActor` before `WorkerActor`) | **failed** | Two independent defects in `kameo 0.22.2`: (1) `CoordinationState::Coordinating` stores `pending_mailboxes: HashMap<ActorId, BoxMailboxReceiver>` (`src/actor/kind.rs:38, 330`) and iterates it in arbitrary SipHash order (`src/actor/kind.rs:261`); (2) `(spec.factory)(rx).await` calls `prepared.spawn(args)` (`tokio::spawn`, `src/supervision.rs:706-713`) and returns immediately without awaiting `on_start`. Proven both deterministically (`rest_for_one_does_not_serialize_restart_order` & `..._multi_thread`) and empirically (`rest_for_one_hashmap_causes_out_of_order_start_entry`: 19/40 out-of-order entries on the quoted run; 23/40 and 20/40 on two prior runs, 62/120 = 51.7% overall on the remote Linux devbox). |
| Pre-crash `ActorRef`s still reach restarted actors | **partly** (messaging **held**, lifecycle handles **failed**) | `new_factory` (`src/supervision.rs:682-716`) reuses the same `ActorId`, `MailboxSender`, and recovered `MailboxReceiver`, so pre-crash `ActorRef::ask` and `tell` continue reaching restarted actors (including end-to-end `Worker(gen 2) -> Session(gen 2) -> Connection(gen 1)` queries). **Caveat**: each restart calls `PreparedActor::new_with` (`src/actor/spawn.rs:62-89`), creating a *new* `AbortHandle`, `startup_result`, and `shutdown_result` on a fresh `ActorRef` that `handle_link_died` discards (`src/actor/kind.rs:263`). Calling `kill()` on the pre-crash `ActorRef` after a restart does **not** kill generation 2 (`rest_for_one_caveats_stop_reason_and_stale_abort_handle`). |

## Detailed Findings & Source Citations (`kameo 0.22.2`)

### 1. Why `RestForOne` fails ordered restart

In `kameo-0.22.2/src/actor/kind.rs`:

- **Lines 34-40 & 327-343**: When `SessionActor` dies, `handle_link_died` enters `CoordinationState::Coordinating`, allocates a fresh `pending_mailboxes: HashMap<ActorId, BoxMailboxReceiver>`, inserts `SessionActor`'s mailbox receiver, and spawns shutdown tasks for all children with `*child_id > &id` (`WorkerActor`).
- **Lines 258-265**: Once all younger siblings report death (`waiting_for.is_empty()`), the supervisor restarts them via:
  ```rust
  let mailboxes = mem::take(pending_mailboxes);
  self.coordination = CoordinationState::Idle;
  for (child_id, rx) in mailboxes {
      let spec = links.children.get(&child_id).unwrap();
      (spec.factory)(rx).await;
  }
  ```
- Because `mailboxes` is a `HashMap`, iteration order is randomized per crash.
- Even if `pending_mailboxes` were a `BTreeMap<ActorId, BoxMailboxReceiver>`, `new_factory` (`kameo-0.22.2/src/supervision.rs:706-713`) calls `prepared.spawn(args)` and returns immediately without calling `wait_for_startup()`. Therefore, `SessionActor::on_start` and `WorkerActor::on_start` execute concurrently. Any downstream actor whose `on_start` depends on upstream initialization completing first (e.g., `WorkerActor` opening a channel or registering with a newly initialized `SessionActor`) will race with `SessionActor::on_start`.

### 2. Additional `kameo 0.22.2` supervision caveats discovered

- **Coordinated siblings receive `ActorStopReason::Normal` instead of `ActorStopReason::SupervisorRestart`**:
  `kameo-0.22.2/src/actor/spawn.rs:554-558` matches `Signal::Stop | Signal::SupervisorRestart` identically and calls `state.handle_stop().await`, which returns `ControlFlow::Break(ActorStopReason::Normal)` (`src/actor/kind.rs:418-424`). Confirmed at runtime in `rest_for_one_caveats_stop_reason_and_stale_abort_handle`: `WorkerActor::on_stop` observed `ActorStopReason::Normal`. As a secondary consequence, under `RestartPolicy::Transient`, `LinksInner::will_restart(&ActorStopReason::Normal)` (`src/links.rs:136-150`) predicts `false` during teardown, causing `run_actor_lifecycle` (`src/actor/spawn.rs:260-286`) to drain queued tells into `on_undelivered` and bounce queued asks with `ActorNotRunning` even though the supervisor is about to restart the sibling anyway.
- **Stale `AbortHandle` and `SetOnce` cells on pre-crash `ActorRef`s**:
  Because `PreparedActor::new_with` mints a new `AbortHandle`, `startup_result`, and `shutdown_result` on every restart and `handle_link_died` drops the newly created `ActorRef`, any `ActorRef` held from before the first restart retains generation 1's `AbortHandle` (so `actor_ref.kill()` is a no-op against generation 2+, verified in `rest_for_one_caveats_stop_reason_and_stale_abort_handle`) and generation 1's already-populated `startup_result`/`shutdown_result`. Message passing (`ask`/`tell`) still works because `MailboxSender` is shared across incarnations.
- **Recovery latency** (measured on remote Linux container, `Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 vCPUs, unoptimized `dev` test profile):
  In `rest_for_one_session_crash_restarts_session_and_worker_preserving_connection`, wall-clock time from `session.tell(CrashNow)` to both `SessionActor` and `WorkerActor` answering `GetGeneration` at generation `2` was `381.62µs` (quoted run; `635.758µs` and `1.538557ms` on earlier runs). Zero transient `SendError`s were observed during polling because neither child had grandchildren of its own, so `drain_until_children_closed` completed immediately and queued messages remained in the reused `MailboxReceiver` for generation 2.

## Quoted Test Output

Command run inside `prototypes/c3_kameo_rest_for_one/` on remote Linux container (`Linux devbox 6.18.65 x86_64`, `Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 vCPUs):

### `cargo test`

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.05s
     Running unittests src/lib.rs (target/debug/deps/c3_kameo_rest_for_one-23abd75f2ade2dd1)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/rest_for_one.rs (target/debug/deps/rest_for_one-9e00d82fe9a5a0b2)

running 6 tests
test rest_for_one_does_not_serialize_restart_order ... ok
test rest_for_one_caveats_stop_reason_and_stale_abort_handle ... ok
test rest_for_one_boundary_cases_first_and_last_child ... ok
test rest_for_one_session_crash_restarts_session_and_worker_preserving_connection ... ok
test rest_for_one_does_not_serialize_restart_order_multi_thread ... ok
test rest_for_one_hashmap_causes_out_of_order_start_entry ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

   Doc-tests c3_kameo_rest_for_one

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Diagnostic lines (`cargo test -- --test-threads=1 --nocapture`)

```text
[caveats] worker_stop_reason=Some("Normal") session_gen_after_stale_kill=2
[overlap_probe_current_thread] post_crash_events=[Stopped { stage: Session, generation: 1, reason: "Panicked { err: \"SessionActor intentional crash (generation 1)\" }" }, Stopped { stage: Worker, generation: 1, reason: "Normal" }, StartEntered { stage: Worker, generation: 2 }, StartCompleted { stage: Worker, generation: 2 }, StartEntered { stage: Session, generation: 2 }, StartCompleted { stage: Session, generation: 2 }]
[overlap_probe_multi_thread] post_crash_events=[Stopped { stage: Session, generation: 1, reason: "Panicked { err: \"SessionActor intentional crash (generation 1)\" }" }, Stopped { stage: Worker, generation: 1, reason: "Normal" }, StartEntered { stage: Session, generation: 2 }, StartEntered { stage: Worker, generation: 2 }, StartCompleted { stage: Worker, generation: 2 }, StartCompleted { stage: Session, generation: 2 }]
[order_trials] trials=40 session_first=21 worker_first=19
[primary] recovery_elapsed=381.62µs sess_transient_errs=[] work_transient_errs=[] post_crash_events=[Stopped { stage: Session, generation: 1, reason: "Panicked { err: \"SessionActor intentional crash (generation 1)\" }" }, Stopped { stage: Worker, generation: 1, reason: "Normal" }, StartEntered { stage: Session, generation: 2 }, StartCompleted { stage: Session, generation: 2 }, StartEntered { stage: Worker, generation: 2 }, StartCompleted { stage: Worker, generation: 2 }]
```

## Deviations from the Prompt & Why

1. **Standalone crate with `[workspace]` table**: Per builder brief override, created an isolated crate under `prototypes/c3_kameo_rest_for_one/` with its own `[workspace]`, `Cargo.toml`, and `Cargo.lock` rather than modifying the root workspace.
2. **Exact `kameo 0.22.2` API**:
   - Supervision strategy is configured by overriding `fn supervision_strategy() -> SupervisionStrategy` on a supervisor `Actor` (`PipelineSupervisor`) and attaching children via `Child::supervise(&supervisor, args).restart_policy(...).restart_limit(...).spawn().await`.
   - Custom message reply structs require `#[derive(kameo::Reply)]` (`GenerationSnapshot`).
3. **Falsifiable assertions & polling**:
   - Mutated `ConnectionActor` owned state (`token = Some("conn-alpha")`, `counter = 7`), `SessionActor` owned counter (`42`), and `WorkerActor` owned counter (`99`) pre-crash so fresh-state assertions (`0` vs `42`/`99`, and `None` on `ConnectionActor` restart) cannot pass vacuously.
   - Replaced bare sleeps with `poll_until_generation` (1 ms poll interval with a 5 s timeout).
   - Did not bend an ordering assertion to pass: because `kameo 0.22.2` fails startup ordering, added dedicated tests (`rest_for_one_does_not_serialize_restart_order`, `rest_for_one_does_not_serialize_restart_order_multi_thread`, and `rest_for_one_hashmap_causes_out_of_order_start_entry`) that deterministically and empirically demonstrate the ordering violation.
   - Wired `ConnectionActor -> SessionActor -> WorkerActor` with real `ActorRef` links (`ReadUpstreamToken`) so end-to-end inter-actor communication through pre-crash `ActorRef`s is also verified post-restart.

## Repository `AGENTS.md` Invariant Audit

Although `AGENTS.md` binds product crates rather than this throwaway prototype, the following items would interact with `transect`'s invariants if `kameo` were adopted in product code:

- **`unsafe` code**: `prototypes/c3_kameo_rest_for_one/src/lib.rs` sets `#![forbid(unsafe_code)]` and uses zero `unsafe`. However, `kameo 0.22.2` itself contains one `unsafe` call (`std::mem::transmute` for `PANIC_HOOK` in `kameo-0.22.2/src/error.rs:80`).
- **Panics (`clippy::panic`) & `panic = "unwind"`**:
  - `src/lib.rs` uses `panic!` inside the three `Message<CrashNow>::handle` implementations specifically to test panic-triggered supervision recovery; all non-crash handlers avoid `panic!`, `unwrap()`, and `expect()` (returning `Result` or using `PoisonError::into_inner`).
  - `kameo`'s panic recovery relies on `AssertUnwindSafe(...).catch_unwind().await` (`kameo-0.22.2/src/actor/kind.rs:186`) and therefore requires `panic = "unwind"`. Note that `kameo` also supports non-panicking failure recovery via `tell` messages whose `Message::Reply` is `Result<T, E>` returning `Err(e)` (which routes to `Actor::on_panic` without panicking).
- **Root `clippy.toml` inheritance**: Running `cargo clippy --all-targets` inside `prototypes/c3_kameo_rest_for_one/` picks up the repository root's `clippy.toml` via parent-directory lookup, flagging `assert!`/`assert_eq!` in `tests/rest_for_one.rs` as `disallowed_macros` (integration tests are not matched by `tests` unit-test cfg exemptions in `clippy.toml`). `cargo clippy --lib` passes cleanly with zero warnings.
- **Dependency policy (decision 0005)**: Dependencies in `prototypes/c3_kameo_rest_for_one/Cargo.toml` are standalone for the prototype without decision notes.

## What Could Not Be Tested

- **macOS (Apple silicon) runtime behavior**: Measured only on the remote x86_64 Linux container; scheduler interleaving on macOS Apple silicon is verified when the manager reruns `cargo test`.
- **`panic = "abort"`**: Not tested; by inspection (`catch_unwind` in `src/actor/kind.rs:186`), `panic = "abort"` terminates the process immediately instead of triggering supervision.
- **Shutdown ordering across multiple downstream siblings (4+ actors)**: Not runtime-tested with two or more younger siblings. By static inspection of `kameo-0.22.2/src/actor/kind.rs:290-300, 334-337`, younger siblings are shut down concurrently via `tokio::spawn(shutdown())` in `HashMap` iteration order rather than OTP's reverse-spawn-order sequential teardown.
- **`RestartPolicy::Never` on a downstream sibling under `RestForOne`**: Not runtime-tested. By static inspection of `kameo-0.22.2/src/actor/kind.rs:248-266`, `CoordinationState::Coordinating` invokes `(spec.factory)(rx).await` unconditionally without calling `spec.should_restart(&reason)`, despite the comment in `src/links.rs:289-292` stating `Never` takes precedence over coordinator-initiated restarts.
- **Remote / distributed supervision** (`feature = "remote"` / `libp2p`): Out of scope for this local supervision prototype.
