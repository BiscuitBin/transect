# Findings: Prototype c1 (`tokio-util` Hierarchical Cancellation & Graceful Drain)

## Environment & Versions

All builds, tests, and latency measurements below were collected on the following machine:

- **Host / container:** Remote Linux container (`devbox`), Ubuntu 24.04.5 LTS (Noble Numbat), kernel `Linux 6.18.65 x86_64`
- **CPU / cores:** `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz`, 4 cores
- **Memory:** 15 GiB RAM
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Dependencies locked in `Cargo.lock`:** `tokio 1.54.2` (`rt-multi-thread`, `macros`, `time`, `sync`), `tokio-util 0.7.20` (`rt`), **15 total packages** in the dependency graph
- **Cargo profile:** default `dev` / `test` (`panic = "unwind"`, no `[profile]` override)
- **Product-invariant compatibility:** `src/lib.rs` uses **zero `unsafe`** and **zero panic paths** (`unwrap`/`expect`/`panic!`), and passes `cargo clippy --locked --lib -- -D warnings` even when Clippy inherits the parent repository's root `clippy.toml`. (Note: Clippy walks upward to the parent `clippy.toml` and rejects `assert!`/`assert_eq!` in integration tests under `tests/` because integration tests are not compiled under `#[cfg(test)]`.)

---

## Hypotheses & Verdicts

### Primary Hypothesis — **held** (as a capability; **partly** as a library-enforced guarantee)

> "A parent supervisor using `CancellationToken::child_token()` and `TaskTracker` can cancel an entire tree of multi-threaded background tasks—or cancel just one sub-tree independently—and deterministically wait for every child task to flush its in-flight cleanup state before the parent scope exits, without dropping mid-operation state."

- **Verdict: held** for cooperative workers whose loops keep in-flight operations outside `tokio::select!`.
  - Independent sub-tree cancellation (`shutdown_subsystem_a()`) cancelled only `SubsystemA`'s 2 workers, waited for both `"flushed"` events on the shared `mpsc` audit log, stopped `SubsystemA`'s counter, dropped `SubsystemA`'s `TaskTracker` to 0 active tasks, and left `RootSupervisor` and `SubsystemB` running and ticking.
  - Full-tree cancellation (`shutdown_all()`) cancelled the root token, propagated cancellation to all child tokens, drained both subsystem trackers and the root tracker to 0 tasks, and guaranteed all 4 `"flushed"` events were visible on the `mpsc` receiver immediately when `.await` returned (happens-before guaranteed by `TaskTracker`).
  - Deterministic mid-operation gate test (`mid_operation_cancellation_waits_for_in_flight_completion`) proved that cancelling while workers are paused mid-operation blocks `shutdown_subsystem_a()` until the in-flight operation finishes (`in_flight_aborted == 0`, `ticks == 2`), then flushes cleanly.
  - 100 consecutive start → partial drain → full drain cycles passed with zero failures, zero leaked tasks, and zero aborted in-flight operations.

### Sub-Hypotheses & Boundary Probes

| # | Sub-hypothesis / property probed | Verdict | Evidence |
|---|----------------------------------|---------|----------|
| 1 | `CancellationToken::child_token()` isolates sibling sub-trees on partial shutdown and cascades from root to all descendants on full shutdown. | **held** | `hierarchical_partial_and_full_drain`, `root_shutdown_cancels_both_subsystems_directly` |
| 2 | `TaskTracker::close()` + `TaskTracker::wait().await` provides a deterministic happens-before barrier for async teardown writes before returning. | **held** | `hierarchical_partial_and_full_drain`, `repeated_cycles_stress_and_drain_latency` (100/100 cycles) |
| 3 | `tokio-util` prevents dropping mid-operation state inside `tokio::select!`. | **failed** | `select_arm_cancellation_drops_in_flight_future`: placing an async work future inside a `select!` branch alongside `token.cancelled()` drops the in-flight future mid-operation (`in_flight_aborted == 1`), even though `TaskTracker::wait()` completes and teardown still emits `"flushed"`. Non-drop of in-flight work is a **worker-loop discipline** (select only on wait/trigger, execute the work unit outside `select!`), not a guarantee enforced by `CancellationToken` or `TaskTracker`. |
| 4 | Under default `panic = "unwind"`, a panicking worker drains cleanly and surfaces the failure. | **partly** | `panicking_worker_unblocks_tracker_but_skips_async_teardown`: `TaskTracker::wait()` still unblocks (no deadlock) and synchronous RAII `Drop` guards run during unwind (`aborted == 1`), **but** the panicking worker's async teardown block never runs (missing `"flushed"` event) and `TaskTracker::wait()` returns `()`, silently swallowing the panic unless the caller retains and inspects the `JoinHandle` returned by `TaskTracker::spawn`. |
| 5 | `TaskTracker::close()` prevents new spawns and dropping a `CancellationToken` automatically cancels children. | **failed** | `spawn_after_close_and_drop_guard_behavior`: `TaskTracker::close()` does **not** reject subsequent `spawn()` calls (spawning after `close()` increments `len()` back to 1 and can leak tasks if `wait()` already returned). Dropping a plain `CancellationToken` does **not** cancel children; `token.drop_guard()` is required to cancel on drop, and even `DropGuard` only signals synchronously (Rust has no `async Drop` to await drain on scope exit). |
| 6 | Teardown flush over a bounded `tokio::sync::mpsc` channel is always deadlock-free. | **failed** | `bounded_mpsc_teardown_backpressure_deadlock_probe`: with `mpsc::channel(1)` and 4 workers flushing before any consumer reads, `shutdown_all()` stalls until timeout (80 ms); it unblocks and finishes with all 4 events only once a concurrent reader drains `audit_rx`. |

---

## Quoted Test Output

### Command 1: `cargo test --locked`

Measured on: Remote Linux container (`devbox`), Ubuntu 24.04.5 LTS (`Linux 6.18.65 x86_64`), Intel Xeon Platinum 8581C @ 2.10 GHz (4 cores), `rustc 1.99.1`.

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.01s
     Running unittests src/lib.rs (target/debug/deps/c1_tokio_util_drain-119f4c132b2a6567)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/hierarchical_drain.rs (target/debug/deps/hierarchical_drain-2fe3f83ee5da4ce9)

running 8 tests
test panicking_worker_unblocks_tracker_but_skips_async_teardown ... ok
test hierarchical_partial_and_full_drain ... ok
test root_shutdown_cancels_both_subsystems_directly ... ok
test select_arm_cancellation_drops_in_flight_future ... ok
test spawn_after_close_and_drop_guard_behavior ... ok
test mid_operation_cancellation_waits_for_in_flight_completion ... ok
test bounded_mpsc_teardown_backpressure_deadlock_probe ... ok
test repeated_cycles_stress_and_drain_latency ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.97s

   Doc-tests c1_tokio_util_drain

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Command 2: `cargo test --locked -- --nocapture --test-threads=1`

Measured on: Remote Linux container (`devbox`), Ubuntu 24.04.5 LTS (`Linux 6.18.65 x86_64`), Intel Xeon Platinum 8581C @ 2.10 GHz (4 cores), `rustc 1.99.1`.

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.71s
     Running unittests src/lib.rs (target/debug/deps/c1_tokio_util_drain-119f4c132b2a6567)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/hierarchical_drain.rs (target/debug/deps/hierarchical_drain-2fe3f83ee5da4ce9)

running 8 tests
test bounded_mpsc_teardown_backpressure_deadlock_probe ... ok
test hierarchical_partial_and_full_drain ... ok
test mid_operation_cancellation_waits_for_in_flight_completion ... 
thread 'tokio-rt-worker' (12488) panicked at tests/hierarchical_drain.rs:292:13:
simulated worker panic under panic=unwind
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
ok
test panicking_worker_unblocks_tracker_but_skips_async_teardown ... ok
test repeated_cycles_stress_and_drain_latency ... STRESS_METRICS cycles=100 partial_drain_us[min=56,p50=1361,p95=2329,max=2414] full_drain_us[min=50,p50=1353,p95=2250,max=2350]
ok
test root_shutdown_cancels_both_subsystems_directly ... ok
test select_arm_cancellation_drops_in_flight_future ... ok
test spawn_after_close_and_drop_guard_behavior ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.14s

   Doc-tests c1_tokio_util_drain

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

---

## Measured Numbers

All numbers below were measured on the **remote Linux container (`devbox`), Ubuntu 24.04.5 LTS (`Linux 6.18.65 x86_64`), Intel Xeon Platinum 8581C CPU @ 2.10 GHz, 4 cores, 15 GiB RAM, `rustc 1.99.1`**:

- **Total locked dependency count:** 15 crates (`tokio 1.54.2`, `tokio-util 0.7.20`, and transitive deps).
- **Clean `cargo check` time (with cold download):** 5.72 s.
- **Full test suite wall time (`cargo test --locked`, 8 tests):** 0.97 s (1.14 s with `--test-threads=1`).
- **100-cycle drain latency (`repeated_cycles_stress_and_drain_latency`, `worker_threads = 2`, `tick_interval = 1 ms`, `work_duration = 200 µs`):**
  - Partial drain (`shutdown_subsystem_a()`, 2 workers): **min 56 µs, p50 1,361 µs, p95 2,329 µs, max 2,414 µs** (dominated by in-flight `200 µs` simulated work + `tokio::time::sleep` 1 ms timer-wheel granularity when cancellation hits mid-work; ~50 µs when workers are parked in `select!`).
  - Full drain (`shutdown_all()`, remaining 2 workers + 2 Level-1 supervisor tasks): **min 50 µs, p50 1,353 µs, p95 2,250 µs, max 2,350 µs**.

---

## Deviations & Assumptions

1. **Standalone crate instead of existing scaffolding:** Per the maintainer ruling in the builder brief, the prototype is a standalone crate at `prototypes/c1_tokio_util_drain/` with its own empty `[workspace]` table and its own `Cargo.lock`, without touching the repository's workspace `Cargo.toml`, `Justfile`, `docs/`, lockfiles, or existing crates.
2. **API compatibility with current `tokio-util` (`0.7.20`):** Every API named in the prompt (`CancellationToken::child_token()`, `TaskTracker::new()`, `spawn()`, `close()`, `wait()`, `len()`, `is_empty()`) exists unchanged in `tokio-util 0.7.20` under feature `rt`. No API workaround was needed.
3. **Synchronous worker registration in `RootSupervisor::start()`:** Level-2 workers are spawned synchronously into each subsystem's `TaskTracker` before `RootSupervisor::start()` returns, while Level-1 coordinator tasks in `root_tracker` await each subsystem's child token and drain its `TaskTracker`. Spawning workers asynchronously from inside the Level-1 tasks would create a race where an immediate `shutdown_subsystem_a()` could close and wait on an empty `TaskTracker` before workers were even spawned.
4. **In-flight work placed outside `tokio::select!`:** The prompt notes workers "loop on `tokio::select!` (biased toward cancellation or tracking in-flight work)". Putting async work *inside* a `select!` branch drops the work future on cancel (proved in `select_arm_cancellation_drops_in_flight_future`), so `run_worker` uses `tokio::select! { biased; () = ctx.token.cancelled() => break; _ = ticker.tick() => {} }` strictly for waiting/dispatching, then runs the in-flight operation outside `select!` guarded by `InFlightGuard`.
5. **Expanded probe tests:** Beyond the required primary test (`hierarchical_partial_and_full_drain`), 7 additional tests were added to directly verify mid-operation blocking, `select!` future drop behavior, idempotent direct root shutdown, worker panics under `panic = "unwind"`, `TaskTracker::close()` / `DropGuard` semantics, bounded `mpsc` teardown deadlock, and 100-cycle drain latency.
6. **Silent receiver-drop in `run_worker` teardown:** `run_worker` uses `let _ = ctx.audit_tx.send(...).await;` rather than `.expect(...)` so `src/lib.rs` has zero panic paths; tests assert exact receipt of all 4 `"flushed"` events on `audit_rx`.

---

## What Could Not Be Tested

- **Real blocking / FFI / DuckDB I/O:** `tokio::task::spawn_blocking` tasks (such as synchronous DuckDB commits or file rotation) cannot be interrupted mid-call by `CancellationToken` and will hold `TaskTracker::wait()` open until the blocking thread returns; this prototype only simulated async work (`tokio::time::sleep` / `Notify`), not real disk or FFI I/O.
- **Hard shutdown timeouts / forced abort escalation:** Production clients typically pair graceful drain (`timeout(grace_period, tracker.wait())`) with a forced escalation path if a stuck worker never exits. Escalation/abort semantics for stuck tasks (where `TaskTracker` does not store `JoinHandle`s, unlike `JoinSet`) were not prototyped.
- **Process-level signals (`SIGTERM` / `SIGINT`) and `panic = "abort"`:** Out of scope for this spike (default `panic = "unwind"` was required).
- **High-core contention / NUMA scaling:** Measured on a 4-vCPU remote container with `worker_threads = 2` as specified in the prompt.
- **Comparison against third-party supervision crates or `JoinSet`:** Deferred to sibling prototypes.
