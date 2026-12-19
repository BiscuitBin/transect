# Prototype c4 Findings: `ractor` gen_server Semantics, Supervision Events & Named Registry

## Summary

All four clauses of the prototype hypothesis **held** on `ractor 0.16.6` (core crate only, without `ractor_cluster`) with `tokio 1.54.2`. `PoolSupervisor` spawns a linked `CacheWorker` registered under `"primary_cache"`, traps both `SupervisionEvent::ActorFailed` and `SupervisionEvent::ActorTerminated` without exiting, respawns a fresh `CacheWorker` under `"primary_cache"` on `ActorFailed` with no self-unregistration race, and allows callers looking up `"primary_cache"` via `ractor::registry::where_is` to resume typed `call` RPCs with timeouts against clean respawned state.

Key behavioral findings observed for `transect`:
1. **No self-unregistration race on panic, but the released-name window is open to squatters**: in `ractor 0.16.6`, transitioning a panicking actor to `ActorStatus::Stopping` synchronously calls `registry::unregister(name)` *before* `ActorLifecycleGuard::cleanup` notifies the supervisor (read: `ractor-0.16.6/src/actor.rs:509-520`, `src/actor/actor_cell.rs:339-350`). Under exclusive name ownership, calling `Actor::spawn_linked(Some(name), ...)` inside `handle_supervisor_evt` succeeded with zero errors across all crashes tested. However, a competing actor can claim the released name during that unregistration-to-respawn window (measured in the schedule-dependent race probe `competing_name_registration_during_respawn_terminates_supervisor`), and when it does, `PoolSupervisor`'s `spawn_linked` fails with `SpawnErr::ActorAlreadyRegistered`, propagating `?` out of `handle_supervisor_evt`, emitting `SupervisionEvent::ActorFailed` to `PoolSupervisor`'s own supervisor, and skipping `PoolSupervisor::post_stop` (measured deterministically in `gated_competing_registration_proves_already_registered_failure_and_skips_post_stop`; also read: `ractor-0.16.6/src/actor.rs:912-915,979-981`).
2. **What an ordinary caller observes vs. must handle across a crash**: in the multi-thread caller-loop test (`caller_resumes_rpc_traffic_through_crashes_without_consulting_supervisor`), an ordinary caller looping `ractor::registry::where_is` + `call(Get)` without consulting the supervisor resumed `Ok(CallResult::Success(_))` across all 6 worker generations (initial + 5 replacements) with a measured tally of `where_is_none = 2`, `send_err = 0`, `sender_error = 2`, `timeout = 0`, `success = 12` (see `logs/cargo-test-nocapture.txt`). That tally is a probabilistic sample — any individual transient counter may be `0` in a given run, and `timeout = 0` is a measured count on these runs rather than a guarantee. In general, a caller using `where_is` + `call` must handle `where_is == None` (transient during `ActorFailed` respawn, or persistent after `stop()`, `kill()`, or supervisor death), `Err(MessagingErr::SendErr(_))`, `Ok(CallResult::SenderError)`, `Ok(CallResult::Timeout)` (possible under scheduling delays or slow handlers), and `Err(MessagingErr::InvalidActorType)` (if a different actor type owns the name).
3. **`cast` vs `call` behind a crash**: a `cast(Put)` sent immediately after `cast(SimulateCrash)` on a `current_thread` runtime returned `Ok(())`, and `Get("after_crash")` on the replacement worker returned `None` (measured: `cast_queued_behind_crash_returns_ok_and_is_silently_dropped`). That the old worker never handled the queued `Put` and dropped it silently follows from FIFO message processing and `ActorPortSet::drop` flushing the mailbox (read: `ractor-0.16.6/src/actor.rs:889-901,988-998`, `src/actor/actor_cell.rs:79-92`). By contrast, a `call(Get)` enqueued behind `SimulateCrash` fails fast with `Ok(CallResult::SenderError)` (measured: `queued_rpc_behind_crash_returns_sender_error`).
4. **Overriding `handle_supervisor_evt` is required, and `kill()` carries state**: the default `handle_supervisor_evt` stops the supervisor itself on either child failure or clean stop (measured: `default_supervisor_stops_itself_when_child_crashes`, `default_supervisor_stops_itself_when_child_stops_cleanly`; read: `ractor-0.16.6/src/actor.rs:324-340,350-364`). Killing a running worker via `ActorCell::kill()` delivers `SupervisionEvent::ActorTerminated(cell, Some(BoxedState), Some("killed"))` — **not** `ActorFailed`, and **with** the worker's `BoxedState` intact (measured: `worker_kill_emits_actor_terminated_with_boxed_state_and_killed_reason`; read: `ractor-0.16.6/src/actor.rs:832-836,915-932,953-955`).
5. **Panic trapping requires `panic = "unwind"`**: running `examples/panic_abort_probe.rs` under default `unwind` exits `0` with `RECOVERED restart_count=1`, whereas `--config 'profile.dev.panic="abort"'` aborts the OS process with exit status `134` (SIGABRT) before `ActorFailed` can be delivered (measured; see `logs/panic-abort-probe.txt`).

---

## Environment & Machine

All measured numbers above `## Local macOS results (manager)` and the raw logs committed directly under `prototypes/c4_ractor_registry/logs/` (captured against code commit `cbfb2d5`) were produced on the machine below. The manager's local macOS logs are separate, under `logs/local-macos/`.

- **Host**: Remote Linux DevBox container (`Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC @1795419406 x86_64 x86_64 x86_64 GNU/Linux`)
- **OS**: Ubuntu 24.04.5 LTS (Noble Numbat)
- **CPU**: `INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz`
- **Cores**: 4 vCPU cores (`nproc = 4`, CPUs 0-3 online)
- **Memory**: 15 GiB RAM (8.0 GiB swap)
- **Toolchain**: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Build profile**: Cargo default `dev` / `test` profile (unoptimized + debuginfo)

Raw logs committed under `prototypes/c4_ractor_registry/logs/`:
- `logs/cargo-test-nocapture.txt` (`cargo test --locked -- --nocapture`)
- `logs/cargo-test-repeat-20.txt` (20 consecutive parallel `cargo test --locked --quiet` runs)
- `logs/panic-abort-probe.txt` (`panic_abort_probe` under `unwind` and `panic = "abort"`)

---

## Hypothesis Verdicts

> **Hypothesis**: Using `ractor`, a supervisor actor can spawn named worker actors registered in `ractor`'s local registry, trap their panic/exit lifecycle events (`SupervisionEvent::ActorFailed` / `ActorTerminated`) without crashing itself, automatically respawn replacement actors under the same registered name, and allow callers looking up actors by name to resume `call` (RPC request-reply) traffic after recovery.

| Hypothesis clause | Verdict | Evidence |
| --- | --- | --- |
| Supervisor actor can spawn named worker actors registered in `ractor`'s local registry | **held** | `PoolSupervisor::pre_start` spawns a linked `CacheWorker` under `"primary_cache"` via `Actor::spawn_linked`. Immediate lookup via `ractor::registry::where_is("primary_cache")` returns `Some(ActorCell)` supervised by `PoolSupervisor` (measured: `primary_cache_recovers_after_worker_panic_and_preserves_supervisor`). Duplicate active names are rejected globally with `SpawnErr::ActorAlreadyRegistered` (measured: `duplicate_registered_name_is_rejected_globally`). |
| Trap worker panic/exit lifecycle events (`SupervisionEvent::ActorFailed` / `ActorTerminated`) without crashing itself | **held** | Overriding `handle_supervisor_evt` traps `ActorFailed` (real `panic!` in `CacheWorker::handle`) and `ActorTerminated` (both `stop()` and `kill()`) while keeping `PoolSupervisor` alive (`ActorStatus::Running`, `!supervisor_handle.is_finished()`, answering RPCs on the original `ActorRef`). Without the override, `DefaultSupervisor` exits itself on both child crash and child stop (measured: `default_supervisor_stops_itself_when_child_crashes`, `default_supervisor_stops_itself_when_child_stops_cleanly`). Panic trapping requires `panic = "unwind"` (measured in `logs/panic-abort-probe.txt`). |
| Automatically respawn replacement actors under the same registered name | **held** | On `SupervisionEvent::ActorFailed` for its `current_worker`, `PoolSupervisor` logs the panic reason, spawns a fresh linked `CacheWorker` under `"primary_cache"`, and increments `restart_count` to `1` (`5` in `supervisor_handles_repeated_consecutive_crashes`, `10` in `multi_thread_runtime_crash_recovery_without_registry_race`). Recovery covers `ActorFailed` only; `stop()` and `kill()` leave the name absent per the implementation requirements. Non-current linked children's failures are ignored (measured: `supervisor_ignores_actor_failed_from_non_current_linked_child`). Under a competing registration during the released-name window, respawn fails with `ActorAlreadyRegistered`, emitting `ActorFailed` to `PoolSupervisor`'s supervisor and skipping `post_stop` (measured: `gated_competing_registration_proves_already_registered_failure_and_skips_post_stop`; race reachability sampled in `competing_name_registration_during_respawn_terminates_supervisor`). |
| Allow callers looking up actors by name to resume `call` (RPC request-reply) traffic after recovery | **held** | After recovery, `ractor::registry::where_is("primary_cache")` returns the replacement worker, `Get("k")` with a 2s timeout returns `CallResult::Success(None)` (clean state), and subsequent `Put`/`Get` succeeds. An independent caller looping `where_is` + `call(Get)` without consulting the supervisor resumed `Ok(Success)` across all 6 worker generations across 5 crashes with measured `timeout = 0` on these runs (not a guarantee under load; individual transient-error branches are sampled, while `SendErr`, `SenderError`, and `InvalidActorType` are each deterministically covered by dedicated tests). |

### Quoted Output (from `prototypes/c4_ractor_registry/logs/`, commit `cbfb2d5`)

#### `logs/cargo-test-nocapture.txt` (`cargo test --locked -- --nocapture`)

```text
# commit: cbfb2d5b36d4b083f9bbeae395e267397120c881 (cbfb2d5)
# uname: Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC @1795419406 x86_64 x86_64 x86_64 GNU/Linux
# cpu: INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz
# cores: 4
# rustc: rustc 1.99.1 (58cf8f9c3 2026-10-13)
# cargo: cargo 1.99.1 (5f94df478 2026-08-27)

$ cargo test --locked -- --nocapture
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.02s
     Running unittests src/lib.rs (target/debug/deps/c4_ractor_registry-c452ebd8a9658a42)

running 16 tests
...
[c4 measurement] competing registration won 'c4_test_name_squatter' after 14 spawn attempts and 1 crashes; PoolSupervisor terminated (status=Stopped)
...
[c4 measurement] caller-view tally across 5 crashes (multi_thread, 4 workers): where_is_none=2, send_err=0, sender_error=2, timeout=0, success=12, distinct_workers_served=6
...
[c4 measurement] primary_cache crash-sent -> recovery-observed: 133.062µs, first-Get-ok: 143.775µs
...
[c4 measurement] multi_thread (4 workers) 10x crash-sent -> recovery-observed: [263.301µs, 168.664µs, 163.168µs, 268.025µs, 210.682µs, 167.91µs, 165.216µs, 129.356µs, 134.213µs, 137.345µs], first-Get-ok: [319.566µs, 228.975µs, 197.908µs, 294.761µs, 276.207µs, 190.546µs, 173.252µs, 148.992µs, 152.169µs, 144.915µs]
...
[c4 measurement] gated competing registration: observer recorded ActorFailed("Actor 'c4_test_gated_squatter' is already registered in the actor registry"), post_stop_ran=false, owner=Local(55)
[c4 measurement] 5x consecutive (current_thread) crash-sent -> recovery-observed: [96.92µs, 56.836µs, 44.246µs, 70.501µs, 57.717µs], first-Get-ok: [106.248µs, 64.77µs, 51.847µs, 129.93µs, 66.371µs]
...
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

   Doc-tests c4_ractor_registry

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

EXIT_STATUS=0
```

#### `logs/cargo-test-repeat-20.txt` (20 consecutive parallel `cargo test --locked --quiet` runs)

```text
--- run 20/20 ---

running 16 tests
................
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

SUMMARY: 20/20 parallel cargo test --locked --quiet runs passed
```

- Measured: **20/20** runs passed (`16 passed; 0 failed`, `libtest` execution time `0.02s` on all 20 runs, **0 unexpected cross-test collisions**).

#### `logs/panic-abort-probe.txt` (`panic_abort_probe`, M4)

```text
$ cargo run --locked --example panic_abort_probe
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.02s
     Running `target/debug/examples/panic_abort_probe`

thread 'tokio-rt-worker' (29941) panicked at src/lib.rs:67:17:
simulated crash in CacheWorker::handle
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
RECOVERED restart_count=1
UNWIND_EXIT=0

$ cargo run --locked --example panic_abort_probe --config 'profile.dev.panic="abort"'
   Compiling c4_ractor_registry v0.1.0 (/home/antigravity/BiscuitBin/transect/prototypes/c4_ractor_registry)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.99s
     Running `target/debug/examples/panic_abort_probe`

thread 'tokio-rt-worker' (30122) panicked at src/lib.rs:67:17:
simulated crash in CacheWorker::handle
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
ABORT_EXIT=134
```

---

## Measured Numbers

Every timing and count below was **measured** in Cargo's `dev`/`test` (unoptimized + debuginfo) profile on the remote Linux DevBox container (`Linux 6.18.65`, Ubuntu 24.04.5 LTS, `INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz`, 4 vCPU cores) at commit `cbfb2d5` and archived verbatim in `logs/`:

| Metric | Runtime flavor | Crash sent -> recovery observed by polling (`yield_now`) | Crash sent -> first successful `Get` RPC on new worker | Notes |
| --- | --- | --- | --- | --- |
| Single crash recovery (`primary_cache`) | `tokio` `current_thread` | `133.062µs` | `143.775µs` | Polling checks `GetRestartCount >= 1` + fresh `ActorId` in `Running` via `where_is`, then runs `Get("k")`. |
| 5 consecutive crashes (`supervisor_handles_repeated_consecutive_crashes`) | `tokio` `current_thread` | `96.92µs`, `56.836µs`, `44.246µs`, `70.501µs`, `57.717µs` | `106.248µs`, `64.77µs`, `51.847µs`, `129.93µs`, `66.371µs` | 5 back-to-back panics under one `PoolSupervisor`. |
| 10 consecutive crashes (`multi_thread_runtime_crash_recovery_without_registry_race`) | `tokio` `multi_thread` (4 workers) | `263.301µs`, `168.664µs`, `163.168µs`, `268.025µs`, `210.682µs`, `167.91µs`, `165.216µs`, `129.356µs`, `134.213µs`, `137.345µs` | `319.566µs`, `228.975µs`, `197.908µs`, `294.761µs`, `276.207µs`, `190.546µs`, `173.252µs`, `148.992µs`, `152.169µs`, `144.915µs` | Uses `poll_until_yielding` (no `1ms` sleep). |

Additional measured figures from `logs/` (same remote Linux DevBox container, commit `cbfb2d5`):

- **Caller-view tally across 5 crashes (`multi_thread`, 4 workers, `caller_resumes_rpc_traffic_through_crashes_without_consulting_supervisor`)**:
  - **Observed in `logs/cargo-test-nocapture.txt`**: `where_is_none = 2`, `send_err = 0`, `sender_error = 2`, `timeout = 0`, `success = 12`, `distinct_workers_served = 6` (initial + 5 replacements).
  - **Sampling caveat**: this tally is a probabilistic sample of concurrent scheduling windows. Any of `where_is_none`, `send_err`, or `sender_error` can be `0` in a given run (as `send_err = 0` was here), and `timeout = 0` is a measured count on these runs, not an unconditional guarantee under CPU contention or slow handlers.
  - **What an ordinary caller has to handle**:
    1. `where_is` returning `None` — transient during an `ActorFailed` respawn window, or **persistent** after `stop()`, `kill()`, or supervisor termination;
    2. `Err(MessagingErr::SendErr(_))` — worker transitioned to `>= Draining` between lookup and send (deterministically tested in `rpc_to_already_stopped_worker_returns_send_err`);
    3. `Ok(CallResult::SenderError)` — call admitted to the mailbox behind a crash and dropped on teardown (deterministically tested in `queued_rpc_behind_crash_returns_sender_error`);
    4. `Ok(CallResult::Timeout)` — possible under scheduling delays or slow handlers;
    5. `Err(MessagingErr::InvalidActorType)` — if an actor with a different message type owns the registered name (deterministically tested in `where_is_wrong_message_type_returns_invalid_actor_type_without_crashing_worker`).
- **Competing name registration (un-hooked race probe, `competing_name_registration_during_respawn_terminates_supervisor`)**: squatter claimed `'c4_test_name_squatter'` after **14** spawn attempts and **1** worker crash, leaving `PoolSupervisor` in `ActorStatus::Stopped` and the squatter registered. Note: this un-hooked test is **schedule-dependent** (it fails if the squatter never wins the race within the 5s deadline).
- **Competing name registration (deterministic gated test, `gated_competing_registration_proves_already_registered_failure_and_skips_post_stop`)**: `SupervisorObserver` recorded `SupervisionEvent::ActorFailed` with `"Actor 'c4_test_gated_squatter' is already registered in the actor registry"`, `post_stop_ran = false` (whereas a clean-stop sanity check recorded `post_stop_ran = true`), and the squatter remained the sole owner of `'c4_test_gated_squatter'`.
- **Test-harness (`libtest`) execution time (16 tests, parallel)**: `0.02s` on `logs/cargo-test-nocapture.txt` and `0.02s` on all 20 runs in `logs/cargo-test-repeat-20.txt` (this is `libtest` execution time, not full `cargo test` wall time).
- **`panic_abort_probe` exit status (`logs/panic-abort-probe.txt`)**: `0` under default `unwind` (build phase `0.02s`); `134` (SIGABRT) under `--config 'profile.dev.panic="abort"'` (build phase `0.99s`).
- **`Cargo.lock` package count** (measured via `rg -c '^\[\[package\]\]' Cargo.lock`): **60 packages** (59 dependencies + `c4_ractor_registry`).

---

## Exact Crate Versions (`Cargo.lock`)

Direct dependencies in `prototypes/c4_ractor_registry/Cargo.toml` and key resolved versions read from `prototypes/c4_ractor_registry/Cargo.lock`:

- `ractor`: `0.16.6` (default features: `tokio_runtime`, `message_span_propogation`; `ractor_cluster` NOT enabled)
- `tokio`: `1.54.2` (features: `macros`, `rt-multi-thread`, `sync`, `time`)
- `tracing`: `0.1.45` (also a transitive dependency of `ractor 0.16.6`; adds 0 extra crates to `Cargo.lock`)
- Key transitive crates used by `ractor 0.16.6`: `dashmap 6.2.1`, `futures 0.3.34`, `once_cell 1.21.4`, `bon 3.11.0`, `strum 0.28.0`

---

## Deviations From the Prompt & `ractor 0.16.6` API Differences

### Structural & Implementation Deviations

1. **Standalone crate with `[workspace]` table**: Per the builder brief, this prototype lives at `prototypes/c4_ractor_registry/` as a standalone Cargo workspace with its own `Cargo.toml`, `Cargo.lock`, and `.gitignore`, rather than modifying the existing `transect` Rust workspace.
2. **Added `tracing = "0.1"`**: Used `tracing::warn!` / `tracing::info!` / `tracing::debug!` in `PoolSupervisor::handle_supervisor_evt` to log panic and termination reasons (already a transitive dependency of `ractor 0.16.6`).
3. **Configurable worker name & `#[cfg(test)]` hooks (`PoolSupervisorArgs`)**: `PoolSupervisorArgs::default()` uses the exact literal `"primary_cache"`, `PoolSupervisorArgs::with_worker_name(...)` isolates parallel tests, and `#[cfg(test)]` `respawn_gate` / `post_stop_ran` hooks enable deterministic failure-cause and hook-skip measurement in `gated_competing_registration_proves_already_registered_failure_and_skips_post_stop`.
4. **Extra supervisor query messages and probes**: Added `GetLastFailureReason`, `GetTerminatedCount`, `GetLastTermination`, `DefaultSupervisor` (negative control for M3), and `examples/panic_abort_probe.rs` (M4) to measure every claim directly.
5. **Child shutdown in `PoolSupervisor::post_stop`**: Calls `myself.stop_children_and_wait(...)` during supervisor teardown. Note (read: `ractor-0.16.6/src/actor/supervision.rs:178,194-197`): `stop_all_children_and_wait` discards the inner `Result` of `cell.stop_and_wait(...)` (only panicking on `JoinError`), so it does not surface child timeout errors; our test helper `shutdown_supervisor` separately asserts `ractor::registry::where_is(worker_name).is_none()` after `supervisor_handle.await`.
6. **`BTreeMap` instead of `HashMap`**: `CacheWorker` stores entries in `BTreeMap<String, String>` so `cargo clippy --lib -- -D warnings` passes cleanly even when Clippy inherits the repository root's `clippy.toml` (`disallowed-types = HashMap`).

### `ractor 0.16.6` API Differences vs. Prompt Wording

1. **No `#[async_trait]` required** (read: `ractor-0.16.6/src/actor.rs:124-174`): `ractor 0.16.6` uses native RPITIT (`impl Future<Output = ...> + Send`) on `Actor` methods by default (`async-trait` is opt-in).
2. **`ractor::registry::where_is` signature, untyped return, and type-check behavior**:
   - Read (`ractor-0.16.6/src/registry.rs:150-156`): `pub fn where_is<K: AsRef<str>>(name: K) -> Option<ActorCell>` accepts `&str` directly and returns an untyped `ActorCell`. Callers convert via `.into()` into `ActorRef<CacheWorkerMsg>` (or call `ractor::rpc::call` / `cast` on `&ActorCell`). `ActorRef::<T>::where_is` also exists as a typed wrapper (`src/actor/actor_ref.rs:115-127`), but tests use `ractor::registry::where_is` directly as required.
   - Read vs. measured discrepancy in `ractor`'s own docs: `ractor-0.16.6/src/registry.rs:20` claims sending the wrong message type to a looked-up `ActorCell` will "runtime panic on message reception". In `ractor 0.16.6`, `ActorProperties::send_message` checks `TypeId::of::<TMessage>()` synchronously on send (read: `src/actor/actor_properties.rs:177-179`) and returns `Err(MessagingErr::InvalidActorType)` without crashing the worker (measured: `where_is_wrong_message_type_returns_invalid_actor_type_without_crashing_worker`).
3. **`Actor::spawn_linked` supervisor argument** (read: `ractor-0.16.6/src/actor.rs:415-422`, `src/actor/actor_cell.rs:678-685`): Takes `supervisor: ActorCell` (`myself.get_cell()`), not `ActorRef`.
4. **Two-layer RPC return type** (read: `ractor-0.16.6/src/rpc.rs:178-189,329-339`, `src/rpc/call_result.rs:11-18`): `ActorRef::call(msg_builder, Some(timeout))` returns `Result<CallResult<TReply>, MessagingErr<TMessage>>`.
5. **`SupervisionEvent::ActorFailed` payload** (read: `ractor-0.16.6/src/actor/messages.rs:98`, `src/actor.rs:93-101`): `ActorFailed(ActorCell, ActorProcessingErr)` wraps `String` / `&str` panic payloads via `get_panic_string` and falls back to `"Unknown panic occurred which couldn't be coerced to a string"` for non-string payloads.
6. **`ActorCell::kill()` vs `stop()` supervision payload** (measured + read):
   - Killing a **running** worker (`Signal::Kill` handled in `process_message`) exits via `actor.rs:953-955` -> `899` -> `915` (skips `post_stop`) -> `932` -> `832-836`, emitting `SupervisionEvent::ActorTerminated(cell, Some(BoxedState::new(state)), Some("killed"))` — **with** the worker's `BoxedState` intact (measured: `worker_kill_emits_actor_terminated_with_boxed_state_and_killed_reason`).
   - Gracefully stopping a worker (`stop(Some(reason))`) exits via `actor.rs:956-970` -> `915-932` (runs `post_stop`) -> `832-836`, emitting `SupervisionEvent::ActorTerminated(cell, Some(BoxedState::new(state)), Some(reason))` (measured: `supervisor_traps_actor_terminated_without_crashing`).
   - The `ActorErr::Cancelled` branch that emits `ActorTerminated(cell, None, Some("killed"))` (read: `actor.rs:838-842`) only runs if `Signal::Kill` interrupts `post_start` (`actor.rs:872-875`) or `post_stop` (`actor.rs:925-928`); executor task cancellation hits `ActorLifecycleGuard::drop` (`actor.rs:525-535`) with `None` and `Some("actor_task_cancelled")`.
7. **Synchronous name unregistration ordering** (read: `ractor-0.16.6/src/actor.rs:509-520`, `src/actor/actor_cell.rs:339-350`): `set_status(ActorStatus::Stopping)` synchronously runs `registry::unregister(name)` *before* `notify_supervisor(SupervisionEvent::ActorFailed)`. `unlink(supervisor)` and `set_status(ActorStatus::Stopped)` happen after `notify_supervisor`.
8. **Startup failure vs `post_start` failure** (read: `ractor-0.16.6/src/actor.rs:795-811,813-821,862-875,1140-1149`): `pre_start` runs *before* `try_link` (`813-821`), so a `pre_start` panic returns `Err(SpawnErr::StartupFailed)` to the spawner and never triggers `SupervisionEvent::ActorFailed`. Supervision is linked at `814-820`, so a `post_start` panic (`862-875,1140-1149`) produces `ActorErr::Failed` and notifies the supervisor.
9. **Queued-message teardown on crash** (read: `ractor-0.16.6/src/actor.rs:889-901,988-998`, `src/actor/actor_cell.rs:79-92`): messages in `message_rx` are processed sequentially (FIFO), and when the processing loop exits on panic, `ActorPortSet::drop` closes and drains all four receivers, dropping any queued `cast` messages silently and dropping queued `RpcReplyPort` senders (causing `CallResult::SenderError`).

---

## Handling the Process-Global Registry in Parallel `cargo test`

`ractor::registry` stores all named actors in one process-wide static (`static ACTOR_REGISTRY: OnceCell<Arc<DashMap<ActorName, ActorCell>>>`; read: `ractor-0.16.6/src/registry.rs:113`). There is no per-runtime or per-supervisor registry instance.

To keep default parallel `cargo test` (without `--test-threads=1`) free of cross-test interference:
1. The primary verification test uses the exact literal `"primary_cache"`, holds a `static PRIMARY_CACHE_LOCK: tokio::sync::Mutex<()>` for its duration, and asserts `where_is("primary_cache").is_none()` both before start and after teardown.
2. All 15 supplementary tests pass distinct worker names via `PoolSupervisorArgs::with_worker_name(...)`, `PoolSupervisorArgs::with_test_hooks(...)`, or unique `DefaultSupervisor` names, so they run concurrently with 0 unexpected cross-test collisions (three tests — `duplicate_registered_name_is_rejected_globally`, `competing_name_registration_during_respawn_terminates_supervisor`, and `gated_competing_registration_proves_already_registered_failure_and_skips_post_stop` — intentionally create within-test collisions on their own isolated names).
3. Every test tears down its actors and explicitly asserts `ractor::registry::where_is(worker_name).is_none()`.

---

## Compatibility With Main `transect` Repository Rules

Although this throwaway directory is exempt from the main workspace's rules, the following items conflict with `transect`'s workspace invariants:

- **Explicit `panic!` outside tests (`src/lib.rs:67`)**: `CacheWorkerMsg::SimulateCrash` calls `panic!("simulated crash in CacheWorker::handle")`, which violates `transect` Decision 0004 (`clippy::panic` denied outside tests). Required by the prototype specification.
- **`unsafe` code**: Our prototype crate and example set `#![forbid(unsafe_code)]` and contain zero `unsafe`. `ractor 0.16.6` itself contains one `#[allow(unsafe_code)] unsafe impl<T> Sync for MessagingErr<T> {}` (read: `ractor-0.16.6/src/errors.rs:156-157`), and transitive crates (`tokio`, `dashmap`, `parking_lot_core`, `once_cell`) use `unsafe` internally.
- **Parent `clippy.toml` inheritance in tests**: Clippy walks upward to `/home/antigravity/BiscuitBin/transect/clippy.toml`, flagging `assert!`/`assert_eq!` in `#[cfg(test)]` under `disallowed_macros` if run with `--all-targets`. `cargo clippy --lib -- -D warnings` passes with 0 warnings.
- **Dependencies & workspace policy**: `Cargo.toml` lists `ractor`, `tokio`, and `tracing` without Decision 0005 rationale notes and without inheriting the root workspace version/lint table.

---

## Assumptions Made

1. **Initial spawn in `pre_start`**: `PoolSupervisor` spawns `"primary_cache"` in `pre_start` rather than `post_start` so `"primary_cache"` is registered before `Actor::spawn(None, PoolSupervisor, ...).await` resolves.
2. **Respawn scope**: `PoolSupervisor` respawns and increments `restart_count` on `SupervisionEvent::ActorFailed` for its current worker only; `ActorTerminated` (`stop`/`kill`) is trapped and counted without respawning, and respawn errors (`SpawnErr`) are propagated via `?` rather than swallowed so escalation behavior is observable.
3. **Timeouts & deadlines**: `RPC_TIMEOUT = 2s`, `POLL_DEADLINE = 5s`, `POLL_INTERVAL = 1ms` (for status waits), and `tokio::task::yield_now()` (for latency-measured polling loops). Both `poll_until` and `poll_until_yielding` wrap their loops in `tokio::time::timeout(deadline, ...)` *and* check `start.elapsed() <= deadline` before accepting any `Some(value)` (and `start.elapsed() < deadline` before sleeping/yielding) so late completions are rejected; as with any async timer, an executor stall can still delay detection until the task is next polled.
4. **Logging verification**: `PoolSupervisor` emits `tracing` events and also stores `last_failure_reason` / `last_termination` in state so tests assert observed payloads without installing a global `tracing` subscriber.
5. **Storage map**: `BTreeMap<String, String>` inside `CacheWorker` for deterministic ordering and clean `cargo clippy --lib`.

---

## What Could Not Be Tested

1. **Non-string panic payloads**: Only `&str` panics were triggered. By inspection (read: `ractor-0.16.6/src/actor.rs:93-101`), non-string `panic_any(T)` payloads collapse to the generic fallback string.
2. **Panics in `pre_start` or `post_start` (and `Signal::Kill` interrupting `post_start` / `post_stop`)**: Only panics inside `Actor::handle` and `stop()`/`kill()` of a running worker were executed; `pre_start` vs `post_start` and `ActorErr::Cancelled` paths are documented from source reads (`actor.rs:795-821,838-842,862-875,925-928,1140-1149`).
3. **Supervisor restart-intensity limiting / crash-loop backoff**: `ractor` core provides no built-in Erlang `max_restarts`/`max_seconds` circuit breaker; per review round 1 we did not add custom restart-intensity logic.
4. **Long-duration memory / RSS soak under sustained restarts**: Worker `JoinHandle`s are dropped (detaching completed tasks in Tokio), but multi-hour RSS stability was not benchmarked.
5. **Distributed / clustered registry (`ractor_cluster`)**: Explicitly excluded by the prompt.

---

## Review round 1

- **M1**: `fixed` — added multi-thread `caller_resumes_rpc_traffic_through_crashes_without_consulting_supervisor` looping `where_is` + `call(Get)` across 5 crashes without querying the supervisor, asserting zero timeouts and `Ok(Success)` on all 6 worker generations, and documented the outcome tally and caller handling.
- **M2**: `fixed` — added `cast_queued_behind_crash_returns_ok_and_is_silently_dropped` proving `cast(Put)` behind `SimulateCrash` returns `Ok(())` and leaves the key absent on recovery, contrasted against `call(Get)` in Findings.
- **M3**: `fixed` — added `DefaultSupervisor` (without overriding `handle_supervisor_evt`) and tests `default_supervisor_stops_itself_when_child_crashes` and `default_supervisor_stops_itself_when_child_stops_cleanly` asserting supervisor stop and absent worker name.
- **M4**: `fixed` — added `examples/panic_abort_probe.rs` and measured both default `unwind` (exit `0`, `RECOVERED restart_count=1`) and `--config 'profile.dev.panic="abort"'` (exit `134` / SIGABRT), quoting commands and output.
- **M5**: `fixed` — labelled every number and claim in `FINDINGS.md` as either measured (with machine and profile) or read (with exact `ractor-0.16.6` `file:line`).
- **A1**: `fixed` — split into two strict tests: `queued_rpc_behind_crash_returns_sender_error` requiring `Ok(CallResult::SenderError)` strictly and `rpc_to_already_stopped_worker_returns_send_err` requiring `Err(MessagingErr::SendErr(_))` strictly.
- **A2**: `fixed` — recorded `TerminationRecord` (`has_boxed_state`, downcast `recovered_state`, `exit_reason`) in `PoolSupervisor`, asserted `Some(BoxedState)` + exact state + reason for both `stop()` and `kill()`, and corrected comments and `actor.rs` citations.
- **A3**: `fixed` — wrapped both `poll_until` and `poll_until_yielding` loops inside `tokio::time::timeout(deadline, ...)` (further hardened with explicit elapsed-time checks in round 2 `B1`).
- **A4**: `recorded` — acknowledged static verification of `primary_cache_recovers_after_worker_panic_and_preserves_supervisor`; no additional test needed.
- **A5**: `fixed` — added `current_worker` `ActorId` filtering in `PoolSupervisor::handle_supervisor_evt` (verified by `supervisor_ignores_actor_failed_from_non_current_linked_child`) and added competing-registration tests (race probe in round 1 + deterministic gated cause/hook test in round 2 `B2`).
- **A6**: `fixed` — relabelled latency rows as "crash sent -> recovery observed by polling", switched timing loops to `tokio::task::yield_now()`, added a second column for "crash sent -> first successful `Get` RPC on new worker", and removed the uninstrumented timer-slack claim.
- **A7**: `fixed` — clarified `libtest` execution time vs build-phase time, corrected lockfile count to 60 packages (59 dependencies + `c4_ractor_registry`), removed unquoted earlier samples, and added `## Local macOS results (manager)`.
- **A8**: `fixed` — qualified `stop_children_and_wait` in `FINDINGS.md` citing `ractor-0.16.6/src/actor/supervision.rs:178,194-197` (inner timeout errors discarded; teardown helper separately asserts `where_is(worker_name).is_none()`).
- **A9**: `fixed` — explicitly noted `ActorFailed`-only recovery scope and added caller-retry (M1) and competing-registration failure-injection (A5) tests.
- **A10**: `fixed` — corrected the `kill()` citations (`actor.rs:832-836,915-932,953-955` vs `838-842,872-875,925-928`) and added `actor.rs:813-821,862-875,1140-1149` for the `pre_start` vs `post_start` comparison.

---

## Review round 2

- **B1**: `fixed` — added explicit `start.elapsed() <= deadline` checks before accepting `Some(value)` (and `start.elapsed() < deadline` before sleeping/yielding) in both `poll_until` and `poll_until_yielding`, and qualified Assumption 3 to account for executor stalls instead of claiming immediate failure.
- **B2**: `fixed` — kept `competing_name_registration_during_respawn_terminates_supervisor` as the un-hooked, schedule-dependent race probe and added deterministic `gated_competing_registration_proves_already_registered_failure_and_skips_post_stop` (using `respawn_gate`, `post_stop_ran`, and `SupervisorObserver`) proving `ActorFailed` with `ActorAlreadyRegistered` and `post_stop_ran = false` (vs `true` on clean stop), updating Summary/Findings labels accordingly.
- **B3**: `fixed` — reworded Summary, Hypothesis verdict table, and Measured Numbers to separate sampled crash-run outcomes (`timeout = 0` as a measured count; transient counters may be `0`) from exhaustive caller handling (`where_is == None` both transient and persistent, `SendErr`, `SenderError`, `Timeout`, and `InvalidActorType`).
- **B4**: `fixed` — separated the measured acceptance/absence assertions in `cast_queued_behind_crash_returns_ok_and_is_silently_dropped` from the source-read FIFO/teardown explanation citing `ractor-0.16.6/src/actor.rs:889-901,988-998` and `ractor-0.16.6/src/actor/actor_cell.rs:79-92`.
- **B5**: `fixed` — committed raw remote outputs for commit `cbfb2d5` under `prototypes/c4_ractor_registry/logs/` (`cargo-test-nocapture.txt`, `cargo-test-repeat-20.txt`, `panic-abort-probe.txt`) with commit SHA, `uname -a`, CPU model, and core count headers, quoted directly from them, and changed "0 registry collisions" to "0 unexpected cross-test collisions".

---

## Local macOS results (manager)

Written by the manager (Claude Fable 5.2), not the builder. Everything in this section was **measured (local macOS)** unless it says *read*. The raw output is in `logs/local-macos/`.

### Machine

- macOS 26.4 (`Darwin 25.4.0 arm64`), Apple M5 Pro, 18 cores (6 "Super" + 12 "Performance" as `sysctl` names them), 64 GiB RAM.
- `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`, the same toolchain as the remote container; Cargo's `dev`/`test` profile (unoptimised).
- The manager's brief says other prototype spikes share this machine; the manager did not measure the load. The few-millisecond maxima below sit far from the medians and may be that contention, so read the medians, not the maxima.

### Result on the final code

Run at commit `24978ec`. No commit after `cbfb2d5` touches code: `git diff --stat cbfb2d5 HEAD -- src examples Cargo.toml Cargo.lock` is empty at the commit that adds this section, so `cbfb2d5` (remote logs), `24978ec` (this run) and the branch head are the same program.

`cargo test --locked -- --nocapture` inside `prototypes/c4_ractor_registry/`, exit status 0 (`logs/local-macos/cargo-test.txt`, panic messages elided here):

```text
running 16 tests
test tests::duplicate_registered_name_is_rejected_globally ... ok
test tests::default_supervisor_stops_itself_when_child_crashes ... ok
test tests::queued_rpc_behind_crash_returns_sender_error ... ok
test tests::cast_queued_behind_crash_returns_ok_and_is_silently_dropped ... ok
test tests::where_is_wrong_message_type_returns_invalid_actor_type_without_crashing_worker ... ok
[c4 measurement] primary_cache crash-sent -> recovery-observed: 120.5µs, first-Get-ok: 132.958µs
test tests::supervisor_traps_actor_terminated_without_crashing ... ok
test tests::primary_cache_recovers_after_worker_panic_and_preserves_supervisor ... ok
test tests::worker_kill_emits_actor_terminated_with_boxed_state_and_killed_reason ... ok
test tests::default_supervisor_stops_itself_when_child_stops_cleanly ... ok
[c4 measurement] 5x consecutive (current_thread) crash-sent -> recovery-observed: [138.584µs, 134.25µs, 167.958µs, 123.208µs, 98.75µs], first-Get-ok: [148.75µs, 145.666µs, 177.708µs, 132.333µs, 108.166µs]
test tests::supervisor_handles_repeated_consecutive_crashes ... ok
[c4 measurement] caller-view tally across 5 crashes (multi_thread, 4 workers): where_is_none=6, send_err=0, sender_error=5, timeout=0, success=12, distinct_workers_served=6
test tests::caller_resumes_rpc_traffic_through_crashes_without_consulting_supervisor ... ok
[c4 measurement] multi_thread (4 workers) 10x crash-sent -> recovery-observed: [462.917µs, 149.125µs, 139.75µs, 205.916µs, 224.416µs, 172.167µs, 113µs, 112.959µs, 112.041µs, 111.083µs], first-Get-ok: [480.292µs, 173.25µs, 147.25µs, 479.041µs, 277.916µs, 230.834µs, 148.708µs, 125.084µs, 124.375µs, 125.417µs]
test tests::multi_thread_runtime_crash_recovery_without_registry_race ... ok
test tests::rpc_to_already_stopped_worker_returns_send_err ... ok
test tests::supervisor_ignores_actor_failed_from_non_current_linked_child ... ok
[c4 measurement] competing registration won 'c4_test_name_squatter' after 189 spawn attempts and 34 crashes; PoolSupervisor terminated (status=Stopped)
test tests::competing_name_registration_during_respawn_terminates_supervisor ... ok
[c4 measurement] gated competing registration: observer recorded ActorFailed("Actor 'c4_test_gated_squatter' is already registered in the actor registry"), post_stop_ran=false, owner=Local(256)
test tests::gated_competing_registration_proves_already_registered_failure_and_skips_post_stop ... ok
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
```

- **Repeats:** 100 of 100 consecutive `cargo test --locked -q -- --nocapture` runs passed, 16 tests each (`logs/local-macos/repeat-100.txt`). `cargo test --locked -q -- --test-threads=1` also passed 16 of 16.
- **Earlier commits, same machine:** `926a28a` 6 of 6 tests, 100 of 100 runs; `de15e4f` 8 of 8, 100 of 100; `ecc2923` 15 of 15, 100 of 100. No test failed locally at any commit.
- **`panic_abort_probe`** (`logs/local-macos/panic-abort-probe.txt`): exit 0 with `RECOVERED restart_count=1` under the default `unwind`; exit 134 (SIGABRT) with no recovery line under `--config 'profile.dev.panic="abort"'`. Same as remote Linux.

### Local numbers beside the remote ones

Local figures are over the 100 repeated runs at `24978ec`. Remote figures are from the builder's committed logs at `cbfb2d5` (one `--nocapture` run in `logs/cargo-test-nocapture.txt`, and 20 quiet runs in `logs/cargo-test-repeat-20.txt`), which the manager read line by line in the logs and did not see produced. All times start just before `cast(SimulateCrash)` is sent; "observed" stops when a `yield_now` polling loop sees `restart_count` advance and a new `Running` actor under the name, and "first `Get`" stops when a `call(Get)` on the new worker has replied. They include the test's own polling RPCs, so they bound the recovery time from above rather than measure it exactly.

| Measurement | measured (local macOS), 100 runs | measured (remote Linux), 1 run, from the builder's log |
| --- | --- | --- |
| Single crash, `current_thread`: observed | n=100: min 67 µs, median 122 µs, p95 336 µs, max 3.3 ms | 133 µs |
| Single crash, `current_thread`: first `Get` | n=100: min 73 µs, median 129 µs, p95 344 µs, max 3.4 ms | 144 µs |
| 5 crashes in a row, `current_thread`: observed | n=500: min 49 µs, median 71 µs, p95 202 µs, max 3.4 ms | 44 to 97 µs (n=5) |
| 5 crashes in a row, `current_thread`: first `Get` | n=500: min 53 µs, median 77 µs, p95 213 µs, max 3.5 ms | 52 to 130 µs (n=5) |
| 10 crashes in a row, `multi_thread` (4 workers): observed | n=1000: min 53 µs, median 70 µs, p95 180 µs, max 3.5 ms | 129 to 268 µs (n=10) |
| 10 crashes in a row, `multi_thread` (4 workers): first `Get` | n=1000: min 60 µs, median 85 µs, p95 213 µs, max 3.5 ms | 145 to 320 µs (n=10) |

Counts over the same 100 local runs:

| Count | measured (local macOS), per run over 100 runs | measured (remote Linux), from the builder's logs: 1 run unless it says otherwise |
| --- | --- | --- |
| Caller loop: `where_is` returned `None` | min 0, median 2, max 27; zero in 27 runs | 2 |
| Caller loop: `Err(SendErr)` | min 0, median 0, max 21; zero in 86 runs | 0 |
| Caller loop: `Ok(SenderError)` | min 1, median 4, max 5; never zero | 2 |
| Caller loop: `Ok(Timeout)` | 0 in all 100 runs | 0 |
| Caller loop: `Ok(Success)` | min 11, median 13, max 18 | 12 |
| Caller loop: worker generations that answered | 6 of 6 in all 100 runs | 6 of 6 |
| Race probe: squatter took the name (the test fails otherwise) | 100 of 100 runs | 20 of 20 runs (`logs/cargo-test-repeat-20.txt`) |
| Race probe: spawn attempts before it won | min 2, median 18, max 1036 | 14 |
| Race probe: worker crashes before it won | min 1, median 1, max 116 | 1 |
| Gated test: supervisor's own supervisor received `ActorFailed("Actor '<name>' is already registered in the actor registry")`, `post_stop` not run | 100 of 100 runs | 1 of 1 |

### Differences between the platforms

- **None in outcome.** Every test that passes on remote Linux passes here and the reverse, at every commit. The prompt asks for nothing platform-specific and nothing needed porting.
- **The caller tally is a sample and it moves with the scheduler, not obviously with the platform.** The remote run at `ecc2923` had `where_is_none = 1165` and `send_err = 2513` (as the builder quoted it in this file at that commit; no log of it was committed); the remote run at `cbfb2d5` had 2 and 0; local runs range from 0 to 27 and 0 to 21. Local runs at `ecc2923` showed the same spread (one run reached `where_is_none = 5927`). Only `sender_error >= 1`, `timeout = 0` and six generations served were constant across every run the manager saw.
- **The un-hooked race probe never lost here or remotely**, but it is still a race with a five-second deadline. Its counts show how easy the window is to hit: a median of 18 spawn attempts and one crash on this machine.

### The manager's reading

Verdict per clause of the hypothesis, on `ractor 0.16.6` and `tokio 1.54.2`:

1. **Spawn named workers registered in the local registry: held.** The registry is one process-wide map (*read*: `registry.rs:113`), which is why the tests need distinct names or a lock.
2. **Trap `ActorFailed` and `ActorTerminated` without crashing: held**, and only because `handle_supervisor_evt` is overridden: the default stops the supervisor on either event (measured by the two `default_supervisor_*` tests; *read*: `actor.rs:324-340`). It also needs `panic = "unwind"`: under `abort` the process dies (measured by the probe on both machines).
3. **Respawn under the same name: held for `ActorFailed` while nothing else registers that name.** The name is released before the supervisor is told (*read*: `actor.rs:504-521`, `actor/actor_cell.rs:333-354`), so the respawn does not collide with the dead worker. The same ordering leaves a window in which any other code in the process can take the name; when that happens the respawn fails, the supervisor itself fails without running `post_stop`, and the name stays with whoever took it (measured, deterministically, by the gated test). `stop()` and `kill()` arrive as `ActorTerminated`, which this prototype traps and does not respawn, as the prompt specified.
4. **Callers resume `call` traffic by name after recovery: held, by looking the name up again.** A reference obtained before the crash is dead for good: it returns `Err(SendErr)` once the worker has stopped, or `Ok(SenderError)` for a call already queued behind the crash. A `cast` queued behind the crash returns `Ok(())` and its message is never handled (measured: accepted, and absent afterwards; that it was dropped rather than handled is *read* from the mailbox teardown). Between the crash and the respawn `where_is` returns `None`. No call ran to its two-second timeout in any run here or remotely, which is a count over these runs and not a guarantee.

What the spike does not tell you:

- Nothing here was measured in a release build or under load; the recovery times are debug-build figures with one or two idle actors.
- The prototype has no restart limit or backoff, and the core crate appears to offer none (*read*: a case-insensitive search of `ractor-0.16.6/src` for `max_restarts`, `restart_intensity`, `backoff`, `one_for_one` and `RestartStrategy` finds nothing). A worker that panics on every message would be respawned without bound. Not tested.
- Panics in `pre_start` and `post_start`, non-string panic payloads, and a kill that lands during `post_start` or `post_stop` are described from source only.
- `where_is` returns an untyped `ActorCell`. A wrong message type is refused at send time with `InvalidActorType` (measured), although ractor's own module documentation says it panics on reception (*read*: `registry.rs:16-21`). The documentation and the code disagree; the test records what the code does at this version.
- The repository's rules that this throwaway crate would break if it were product code: a `panic!` outside tests (`src/lib.rs:67`, required by the prompt) and three dependencies without a decision note. The prototype itself has no `unsafe` (`#![forbid(unsafe_code)]`); ractor has one `unsafe impl Sync` (*read*: `errors.rs:156-157`).

### How this was checked

- The manager read the prototype and its tests in full at the builder's first commit and every later diff in full, and read the ractor 0.16.6 source for the claims the verdicts rest on: the default supervision handler, the unregister-before-notify order, the kill path, the send-time type check, the port priority order, the `catch_unwind` wrapper, the single `unsafe` impl and `stop_children_and_wait`.
- A second tool reviewed twice, read-only: Codex `gpt-6-astra` on `de15e4f` and again on `ecc2923`. Its findings are quoted verbatim in `reviews/round-1.md` and `reviews/round-2.md` with the manager's own items; the builder's dispositions are in "Review round 1" and "Review round 2" above. Neither pass found a blocker. The first judged that the primary test performs the prompt's five steps without loosening; the second that no original assertion had been loosened since. The first pass caught a wrong claim about the `kill()` payload, which is now asserted by a test.
- The builder was Antigravity's remote agent on `gemini-4-neon-high`. The remote figures in this file come from its committed logs.
