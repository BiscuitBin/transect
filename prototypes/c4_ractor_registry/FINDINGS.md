# Prototype c4 Findings: `ractor` gen_server Semantics, Supervision Events & Named Registry

## Summary

All four clauses of the prototype hypothesis **held** on `ractor 0.16.6` (core crate only, without `ractor_cluster`) with `tokio 1.54.2`. `PoolSupervisor` spawns a linked `CacheWorker` registered under `"primary_cache"`, traps both `SupervisionEvent::ActorFailed` and `SupervisionEvent::ActorTerminated` without exiting, respawns a fresh `CacheWorker` under `"primary_cache"` with no registry-name collision, and allows callers looking up `"primary_cache"` via `ractor::registry::where_is` to resume typed `call` RPCs with timeouts against clean respawned state.

Two practical findings matter for `transect`:
1. **No registry unregistration race on panic**: in `ractor 0.16.6`, transitioning a panicking actor to `ActorStatus::Stopping` synchronously unregisters its name from the global `DashMap` *before* `ActorLifecycleGuard::cleanup` sends `SupervisionEvent::ActorFailed` to the supervisor. Calling `Actor::spawn_linked(Some(name), ...)` immediately inside `handle_supervisor_evt` succeeded across every crash tested (both single-threaded and 4-worker `multi_thread` Tokio runtimes).
2. **`ractor` core has no built-in restart intensity / supervisor strategies, and `kill()` is not `ActorFailed`**: overriding `handle_supervisor_evt` is manual (the default implementation stops the supervisor on any child exit), restart backoff/intensity limits must be written by hand, and `ActorCell::kill()` delivers `SupervisionEvent::ActorTerminated(_, None, Some("killed"))` rather than `SupervisionEvent::ActorFailed`.

---

## Environment & Machine

All measurements and test runs in this report were captured on:

- **Host**: Remote Linux DevBox container (`Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64`)
- **OS**: Ubuntu 24.04.5 LTS (Noble Numbat)
- **CPU**: Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz
- **Cores**: 4 vCPU cores (`nproc = 4`, CPUs 0-3 online)
- **Memory**: 15 GiB RAM (8.0 GiB swap)
- **Toolchain**: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Build profile**: Cargo default `dev` / `test` profile (unoptimized + debuginfo)

---

## Hypothesis Verdicts

> **Hypothesis**: Using `ractor`, a supervisor actor can spawn named worker actors registered in `ractor`'s local registry, trap their panic/exit lifecycle events (`SupervisionEvent::ActorFailed` / `ActorTerminated`) without crashing itself, automatically respawn replacement actors under the same registered name, and allow callers looking up actors by name to resume `call` (RPC request-reply) traffic after recovery.

| Hypothesis clause | Verdict | Evidence |
| --- | --- | --- |
| Supervisor actor can spawn named worker actors registered in `ractor`'s local registry | **held** | `PoolSupervisor::pre_start` calls `Actor::spawn_linked(Some("primary_cache".into()), CacheWorker, (), myself.get_cell())`. Immediate lookup via `ractor::registry::where_is("primary_cache")` returns `Some(ActorCell)` linked to the supervisor (`primary_cache_recovers_after_worker_panic_and_preserves_supervisor`). Duplicate names are rejected globally with `SpawnErr::ActorAlreadyRegistered` (`duplicate_registered_name_is_rejected_globally`). |
| Trap worker panic/exit lifecycle events (`SupervisionEvent::ActorFailed` / `ActorTerminated`) without crashing itself | **held** | Overriding `handle_supervisor_evt` traps both `ActorFailed` (real `panic!` inside `CacheWorker::handle`) and `ActorTerminated` (both `stop()` and `kill()`). Across all tests, `PoolSupervisor` kept the exact same `ActorId`, `ActorStatus::Running`, `!supervisor_handle.is_finished()`, and answered `GetRestartCount` / `GetTerminatedCount` RPCs throughout (`primary_cache_recovers_after_worker_panic_and_preserves_supervisor`, `supervisor_traps_actor_terminated_without_crashing`, `worker_kill_emits_actor_terminated_not_actor_failed`). Note: default `handle_supervisor_evt` calls `myself.stop(None)` on either event, so overriding it is essential; panic trapping also requires `panic = "unwind"`. |
| Automatically respawn replacement actors under the same registered name | **held** | On `SupervisionEvent::ActorFailed`, `PoolSupervisor` logs the panic reason, spawns a fresh linked `CacheWorker` under `"primary_cache"`, and increments `restart_count` to exactly `1` (`5` in repeated-crash test, `10` on 4-worker `multi_thread`). The respawned actor has a distinct `ActorId`, is linked to the original `PoolSupervisor`, and is the supervisor's sole active child. Zero `ActorAlreadyRegistered` errors occurred. |
| Allow callers looking up actors by name to resume `call` (RPC request-reply) traffic after recovery | **held** | Re-looking up `"primary_cache"` via `ractor::registry::where_is` after recovery returns the new worker. Typed RPC `Get("k")` with a 2s timeout returns `CallResult::Success(None)` (clean state), and subsequent `Put("k2", "v2")` + `Get("k2")` returns `CallResult::Success(Some("v2"))`. In-flight RPCs queued behind a panic fail fast (`CallResult::SenderError` or `MessagingErr::SendErr`) rather than hanging until timeout (`queued_rpc_behind_crash_fails_fast_with_sender_error`). |

### Quoted Test Output

#### Gate command (`cargo test`, run inside `prototypes/c4_ractor_registry/` on the remote Linux DevBox container above)

```text
   Compiling c4_ractor_registry v0.1.0 (/home/antigravity/BiscuitBin/transect/prototypes/c4_ractor_registry)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.93s
     Running unittests src/lib.rs (target/debug/deps/c4_ractor_registry-c452ebd8a9658a42)

running 8 tests
test tests::duplicate_registered_name_is_rejected_globally ... ok
test tests::queued_rpc_behind_crash_fails_fast_with_sender_error ... ok
test tests::primary_cache_recovers_after_worker_panic_and_preserves_supervisor ... ok
test tests::supervisor_handles_repeated_consecutive_crashes ... ok
test tests::where_is_wrong_message_type_returns_invalid_actor_type_without_crashing_worker ... ok
test tests::supervisor_traps_actor_terminated_without_crashing ... ok
test tests::worker_kill_emits_actor_terminated_not_actor_failed ... ok
test tests::multi_thread_runtime_crash_recovery_without_registry_race ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

   Doc-tests c4_ractor_registry

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### Measurement run (`cargo test -- --nocapture`, same remote Linux DevBox container)

```text
running 8 tests
test tests::duplicate_registered_name_is_rejected_globally ... ok

thread 'tests::queued_rpc_behind_crash_fails_fast_with_sender_error' (15391) panicked at src/lib.rs:67:17:
simulated crash in CacheWorker::handle
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'tests::primary_cache_recovers_after_worker_panic_and_preserves_supervisor' (15390) panicked at src/lib.rs:67:17:
simulated crash in CacheWorker::handle

thread 'tests::supervisor_handles_repeated_consecutive_crashes' (15396) panicked at src/lib.rs:67:17:
simulated crash in CacheWorker::handle
[c4 measurement] primary_cache crash-to-recovery latency: 291.368µs
...
[c4 measurement] 5 consecutive crash-to-recovery latencies: [124.752µs, 83.094µs, 695.695µs, 98.306µs, 90.354µs]
test tests::supervisor_handles_repeated_consecutive_crashes ... ok
test tests::where_is_wrong_message_type_returns_invalid_actor_type_without_crashing_worker ... ok
test tests::supervisor_traps_actor_terminated_without_crashing ... ok
test tests::worker_kill_emits_actor_terminated_not_actor_failed ... ok
...
[c4 measurement] multi_thread (4 workers) 10x crash-to-recovery latencies: [312.518µs, 2.66254ms, 2.900244ms, 2.774375ms, 2.351709ms, 2.450278ms, 2.555983ms, 2.331966ms, 2.425463ms, 2.598978ms]
test tests::multi_thread_runtime_crash_recovery_without_registry_race ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
```

#### Stability check (10 consecutive parallel `cargo test --quiet` runs on the same container)

- 10/10 runs passed (8 tests each, 0.02s-0.03s per run, 0 failures or registry collisions).

---

## Measured Numbers

All timings below were measured in `dev`/`test` (unoptimized) mode on the remote Linux DevBox container (`Linux 6.18.65`, Ubuntu 24.04.5 LTS, Intel Xeon Platinum 8581C @ 2.10GHz, 4 vCPU cores):

| Metric | Runtime flavor | Value (dev/test build) | Notes |
| --- | --- | --- | --- |
| Single crash-to-recovery latency (`primary_cache`) | `tokio` `current_thread` | `291.368µs` (prior run: `135.965µs`, `218.391µs`) | Time from `cast(SimulateCrash)` until `GetRestartCount >= 1` AND `where_is("primary_cache")` returns a new `ActorId` in `ActorStatus::Running`. |
| 5 consecutive crash-to-recovery latencies | `tokio` `current_thread` | `124.752µs`, `83.094µs`, `695.695µs`, `98.306µs`, `90.354µs` | 5 back-to-back panics under one `PoolSupervisor`. |
| 10 consecutive crash-to-recovery latencies | `tokio` `multi_thread` (4 workers) | `312.518µs`, `2.66254ms`, `2.900244ms`, `2.774375ms`, `2.351709ms`, `2.450278ms`, `2.555983ms`, `2.331966ms`, `2.425463ms`, `2.598978ms` | The ~2.3-2.9ms iterations reflect the test's `1ms` polling sleep interval (plus Linux timer slack) when the first poll runs in parallel before the worker finishes unwinding; the `312.518µs` iteration succeeded on the first poll before sleeping. |
| Full `cargo test` suite wall time (8 tests, parallel) | mixed (`current_thread` + `multi_thread`) | `0.02s`-`0.03s` | After compilation. |
| Clean dependency check / test compile time | — | `10.09s` (`cargo check` cold build); `0.93s` incremental test rebuild | 59 locked crates in `Cargo.lock`. |

---

## Exact Crate Versions (`Cargo.lock`)

Direct dependencies in `prototypes/c4_ractor_registry/Cargo.toml` and key resolved versions in `prototypes/c4_ractor_registry/Cargo.lock`:

- `ractor`: `0.16.6` (default features: `tokio_runtime`, `message_span_propogation`; `ractor_cluster` NOT enabled)
- `tokio`: `1.54.2` (features: `macros`, `rt-multi-thread`, `sync`, `time`)
- `tracing`: `0.1.45` (also a transitive dependency of `ractor 0.16.6`; adds 0 extra crates to `Cargo.lock`)
- Key transitive crates used by `ractor 0.16.6`: `dashmap 6.2.1`, `futures 0.3.34`, `once_cell 1.21.4`, `bon 3.11.0`, `strum 0.28.0`

---

## Deviations From the Prompt & `ractor 0.16.6` API Differences

### Structural & Implementation Deviations

1. **Standalone crate with `[workspace]` table**: Per the builder brief, this prototype lives at `prototypes/c4_ractor_registry/` as a standalone Cargo workspace with its own `Cargo.toml`, `Cargo.lock`, and `.gitignore`, rather than modifying the existing `transect` Rust workspace.
2. **Added `tracing = "0.1"`**: Used `tracing::warn!` / `tracing::info!` / `tracing::debug!` in `PoolSupervisor::handle_supervisor_evt` to log panic and termination reasons. Because `ractor 0.16.6` already depends on `tracing 0.1.45`, this introduced no additional dependencies.
3. **Configurable worker name (`PoolSupervisorArgs`)**: `PoolSupervisorArgs::default()` uses the exact literal `"primary_cache"`, while `PoolSupervisorArgs::with_worker_name(...)` lets supplementary tests use distinct names without colliding in the global registry.
4. **Extra supervisor query messages**: Added `GetLastFailureReason(RpcReplyPort<Option<String>>)` and `GetTerminatedCount(RpcReplyPort<usize>)` alongside the prompt's `GetRestartCount(RpcReplyPort<usize>)` so tests can assert the captured panic reason and `ActorTerminated` trapping directly.
5. **Explicit child shutdown in `PoolSupervisor::post_stop`**: Calls `myself.stop_children_and_wait(...)` so stopping the supervisor in test teardown synchronously awaits the worker's exit and guarantees `"primary_cache"` is unregistered before the test returns.
6. **`BTreeMap` instead of `HashMap`**: `CacheWorker` stores entries in `BTreeMap<String, String>` so `cargo clippy --lib -- -D warnings` passes cleanly even when Clippy inherits the repository root's `clippy.toml` (`disallowed-types = HashMap`).
7. **Additional verification tests**: In addition to the prompt's 5-step `"primary_cache"` recovery test, added 7 focused tests covering `ActorTerminated` via `stop()`, `ActorTerminated` via `kill()`, 5x consecutive crashes, 10x crashes on a 4-worker `multi_thread` runtime, wrong message type on `where_is`, queued RPC behavior behind a crash, and global duplicate-name rejection.

### `ractor 0.16.6` API Differences vs. Prompt Wording

1. **No `#[async_trait]` required**: `ractor 0.16.6` uses native RPITIT (`impl Future<Output = ...> + Send`) on `Actor` methods by default (feature `async-trait` is opt-in). Standard `async fn` works directly inside `impl Actor`.
2. **`ractor::registry::where_is` signature and return type**:
   - Signature: `pub fn where_is<K: AsRef<str>>(name: K) -> Option<ActorCell>`. It accepts `&str` directly (no `.to_string()` needed).
   - It returns an **untyped** `ActorCell`, not an `ActorRef<CacheWorkerMsg>`. Callers either convert via `.into()` into `ActorRef<CacheWorkerMsg>` or call `ractor::rpc::call` / `ractor::rpc::cast` directly on `&ActorCell`.
   - `ActorRef::<T>::where_is` also exists as a typed wrapper that checks `ActorCell::is_message_type_of::<T>()`, but our tests intentionally use `ractor::registry::where_is` directly as required.
   - **Docstring vs. actual behavior**: `ractor-0.16.6/src/registry.rs:20` warns that sending the wrong message type to a looked-up `ActorCell` will "runtime panic on message reception". In reality, `ractor-0.16.6/src/actor/actor_properties.rs:177` checks `TypeId::of::<TMessage>()` synchronously on send and returns `Err(MessagingErr::InvalidActorType)` without crashing the target actor (verified in `where_is_wrong_message_type_returns_invalid_actor_type_without_crashing_worker`).
3. **`Actor::spawn_linked` supervisor argument**: Takes `supervisor: ActorCell` (`myself.get_cell()`), not `ActorRef`. (`ActorCell::spawn_linked(&self, ...)` also exists as a convenience method.)
4. **Two-layer RPC return type**: `ActorRef::call(msg_builder, Some(timeout))` returns `Result<CallResult<TReply>, MessagingErr<TMessage>>` — callers must handle both send failure (`Err(MessagingErr::SendErr(_))`) and reply failure (`CallResult::Timeout` / `CallResult::SenderError`).
5. **`SupervisionEvent::ActorFailed` payload type**: `ActorFailed(ActorCell, ActorProcessingErr)` where `ActorProcessingErr = Box<dyn std::error::Error + Send + Sync + 'static>`. Panics caught via `FutureExt::catch_unwind` are converted by `get_panic_string`, which extracts `String` or `&str` payloads and falls back to `"Unknown panic occurred which couldn't be coerced to a string"` for any other panic payload type.
6. **`kill()` emits `ActorTerminated`, not `ActorFailed`**: In `ractor-0.16.6/src/actor.rs:838-843`, `Signal::Kill` produces `ActorErr::Cancelled`, which maps to `SupervisionEvent::ActorTerminated(cell, None, Some("killed"))`. Only `panic!` and `Err(ActorProcessingErr)` produce `SupervisionEvent::ActorFailed`.
7. **Synchronous name unregistration ordering**: In `ractor-0.16.6/src/actor.rs:509-520` and `src/actor/actor_cell.rs:339-350`, `set_status(ActorStatus::Stopping)` runs `crate::registry::unregister(name)` synchronously *before* `notify_supervisor(SupervisionEvent::ActorFailed)` is sent. Note that `unlink(supervisor)` and `set_status(ActorStatus::Stopped)` happen *after* `notify_supervisor`, which is safe for respawning because the new worker receives a fresh `ActorId` and `unlink` removes only the old `ActorId`.

---

## Handling the Process-Global Registry in Parallel `cargo test`

`ractor::registry` stores all named actors in a single process-wide static (`static ACTOR_REGISTRY: OnceCell<Arc<DashMap<ActorName, ActorCell>>>` in `ractor-0.16.6/src/registry.rs:113`). There is no per-runtime or per-supervisor registry instance.

To keep default parallel `cargo test` (without `--test-threads=1`) completely collision-free:
1. The primary verification test uses the exact literal `"primary_cache"`, holds a `static PRIMARY_CACHE_LOCK: tokio::sync::Mutex<()>` for its duration, and asserts `where_is("primary_cache").is_none()` both before start and after teardown.
2. All 7 supplementary tests pass distinct worker names via `PoolSupervisorArgs::with_worker_name(...)`, so they run concurrently without contention.
3. Every test tears down its supervisor via `stop_and_wait` + `handle.await`, and `PoolSupervisor::post_stop` calls `myself.stop_children_and_wait(...)`, guaranteeing every registered name is removed from `ACTOR_REGISTRY` before the test exits.

---

## Compatibility With Main `transect` Repository Rules

Although this throwaway directory is exempt from the main workspace's rules, the following items would conflict with `transect`'s workspace invariants if promoted into production crates:

- **Explicit `panic!` outside tests (`src/lib.rs:67`)**: `CacheWorkerMsg::SimulateCrash` calls `panic!("simulated crash in CacheWorker::handle")`, which violates `transect` Decision 0004 (`clippy::panic` denied outside tests). This panic is intentional and required by the prototype specification.
- **`unsafe` code**: Our prototype crate sets `#![forbid(unsafe_code)]` and contains zero `unsafe`. However, `ractor 0.16.6` itself contains one `#[allow(unsafe_code)] unsafe impl<T> Sync for MessagingErr<T> {}` (`ractor-0.16.6/src/errors.rs:156-157`), and transitive crates (`tokio`, `dashmap`, `parking_lot_core`, `once_cell`) use `unsafe` internally.
- **Parent `clippy.toml` inheritance in tests**: Because Clippy walks upward to `/home/antigravity/BiscuitBin/transect/clippy.toml`, running `cargo clippy --all-targets` inside `prototypes/c4_ractor_registry/` flags `assert!`/`assert_eq!` in `#[cfg(test)]` under `disallowed_macros`. `cargo clippy --lib -- -D warnings` passes with 0 warnings.
- **Dependencies & workspace policy**: `Cargo.toml` specifies `ractor`, `tokio`, and `tracing` without Decision 0005 rationale notes and without inheriting the root workspace version/lint table.

---

## Assumptions Made

1. **Initial spawn in `pre_start`**: `PoolSupervisor` spawns `"primary_cache"` in `pre_start` rather than `post_start` so `"primary_cache"` is guaranteed to be registered as soon as `Actor::spawn(None, PoolSupervisor, ...).await` resolves.
2. **Respawn policy**: Following the Implementation Requirements literally, `PoolSupervisor` respawns and increments `restart_count` on `SupervisionEvent::ActorFailed`, while trapping `SupervisionEvent::ActorTerminated` (logging and incrementing `terminated_count`) without crashing itself and without respawning cleanly stopped workers.
3. **Polling & timeout parameters**: Used `RPC_TIMEOUT = 2s`, `POLL_DEADLINE = 5s`, and `POLL_INTERVAL = 1ms` for condition polling loops; any deadline expiry fails the test immediately.
4. **Logging verification**: `PoolSupervisor` emits `tracing::warn!` on `ActorFailed` (standard in `ractor`, which uses `tracing`) and also saves `last_failure_reason` in state so unit tests verify the captured panic reason without installing a global `tracing` subscriber.
5. **Storage map**: Used `BTreeMap<String, String>` inside `CacheWorker` for deterministic ordering and clean `cargo clippy --lib` checks.

---

## What Could Not Be Tested

1. **`panic = "abort"` profile**: `ractor` relies on `futures::FutureExt::catch_unwind`, which cannot trap panics under `panic = "abort"` (the whole OS process terminates instead of emitting `ActorFailed`). This cannot be tested inside `cargo test` because the Rust test harness itself requires unwinding.
2. **Non-string panic payloads**: Only string-literal panics (`&str`) were triggered. Arbitrary `std::panic::panic_any(T)` payloads cannot be downcast by `ractor::actor::get_panic_string` and collapse to a generic fallback string.
3. **Panics in `pre_start` or `post_start`**: Only panics inside `Actor::handle` were tested. By inspection of `ractor-0.16.6/src/actor.rs:795-811`, a `pre_start` panic does *not* invoke `handle_supervisor_evt` (it returns `Err(SpawnErr::StartupFailed)` to the spawner), whereas a `post_start` panic does.
4. **Supervisor crash-loop / restart-intensity limiting**: `ractor` core provides no built-in Erlang `max_restarts`/`max_seconds` circuit breaker; unbounded crash loops would respawn indefinitely unless rate-limiting logic is implemented in `PoolSupervisor`.
5. **High-concurrency caller retry storms & long-duration soak tests**: Sustained multi-client traffic hitting transient `where_is == None` windows during continuous restarts and long-running memory/RSS stability of detached worker `JoinHandle`s were not benchmarked.
6. **Distributed / clustered registry (`ractor_cluster`)**: Excluded by the prompt.
