# Findings: Prototype c1 (`tokio-util` Hierarchical Cancellation & Graceful Drain)

## Environment & Versions

All builds, tests, and latency measurements below were collected on the following machine (testing code at commit `4e24ede`):

- **Host / container:** Remote Linux container (`devbox`), Ubuntu 24.04.5 LTS (Noble Numbat), kernel `Linux 6.18.65 x86_64`
- **CPU / cores:** `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz`, 4 cores
- **Memory:** 15 GiB RAM
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Dependencies locked in `Cargo.lock`:** `tokio 1.54.2` (`rt-multi-thread`, `macros`, `time`, `sync`), `tokio-util 0.7.20` (`rt`), **15 total packages** in the dependency graph
- **Cargo profile:** default `dev` / `test` (`panic = "unwind"`, no `[profile]` override)
- **Product-invariant compatibility:** `src/lib.rs` contains no `unsafe`, no explicit `panic!`, `unwrap`, or `expect`, and passes `cargo clippy --locked --lib -- -D warnings` even when Clippy inherits the parent repository's root `clippy.toml`. Two Tokio runtime preconditions can still panic if violated by a caller:
  1. `WorkerConfig { tick_interval: Duration::ZERO, .. }` panics in `tokio::time::interval` (*read*: `tokio-1.54.2/src/time/interval.rs:73-75`).
  2. Calling `RootSupervisor::start()` outside an active Tokio runtime panics in `tokio::task::spawn` via `TaskTracker::spawn` (*read*: `tokio-util-0.7.20/src/task/task_tracker.rs:381-387`).
  - Note on integration tests and Clippy: integration tests under `tests/` *are* compiled with `cfg(test)`, and Clippy rejects `assert!`/`assert_eq!` in `tests/hierarchical_drain.rs` because the parent repository's root `clippy.toml` (discovered upward) bans those assert macros outright via `disallowed-macros` (the product crates' test modules lift that ban with `#[expect]`).

---

## Hypothesis & Verdict

### Prompt Hypothesis — **partly**

> "A parent supervisor using `CancellationToken::child_token()` and `TaskTracker` can cancel an entire tree of multi-threaded background tasks—or cancel just one sub-tree independently—and deterministically wait for every child task to flush its in-flight cleanup state before the parent scope exits, without dropping mid-operation state."

Clause-by-clause breakdown:

| Clause | Verdict | Evidence |
|--------|---------|----------|
| **Cancel the whole tree** | **held** | Cancelling `root_token` cascades to both `SubsystemA` and `SubsystemB` child tokens and exits all 4 workers plus both Level-1 coordinators (`hierarchical_partial_and_full_drain`, `mid_operation_shutdown_all_waits_for_all_four_workers`, `root_shutdown_cancels_both_subsystems_directly`). |
| **Cancel one sub-tree independently** | **held** | `shutdown_subsystem_a()` cancels only `SubsystemA`'s child token; `root_token` and `SubsystemB`'s child token remain uncancelled, `SubsystemA`'s two workers stop and flush, and *both* of `SubsystemB`'s individual workers continue advancing (`hierarchical_partial_and_full_drain`, `repeated_cycles_stress_and_drain_latency`). |
| **Deterministically wait for every child task to flush its in-flight cleanup state** | **held** | With pinned polling while workers are held mid-operation (`mid_operation_cancellation_waits_for_in_flight_completion`, `mid_operation_shutdown_all_waits_for_all_four_workers`), `shutdown_subsystem_a()` and `shutdown_all()` stay `Pending` until the held workers finish, flush their exact per-worker `ticks_completed` payloads, and exit. Happens-before synchronization (*read* in `tokio-util-0.7.20/src/task/task_tracker.rs`): `TrackedFuture<F>` drops `future` before `token` (`lines 187-191`), `TaskTrackerToken::drop` calls `TaskTrackerInner::drop_task` (`lines 667-673`) which executes `self.state.fetch_sub(2, Ordering::Release)` (`lines 264-271`), `notify_now` executes `self.state.load(Ordering::Acquire)` before `notify_waiters()` (`lines 274-285`), `set_closed` uses `Ordering::AcqRel` (`lines 225-249`), and `is_closed_and_empty` / `TaskTrackerWaitFuture::poll` read with `Ordering::Acquire` (`lines 216-222`, `697-712`). Holds for normal worker exits and non-deadlocked teardown channels (see boundary probes below). |
| **"before the parent scope exits"** | **partly** | True *only* because the caller explicitly awaits `shutdown_subsystem_a()` or `shutdown_all()`. Nothing drains automatically when `RootSupervisor` goes out of scope: Rust has no `async Drop`, dropping a plain `CancellationToken` does not cancel its children, and even `CancellationToken::drop_guard()` can only signal cancellation synchronously without waiting for drain (`spawn_after_close_and_drop_guard_behavior`). |
| **"without dropping mid-operation state"** | **partly** | True by the *shape of the worker loop*, not enforced by `CancellationToken` or `TaskTracker`. Keeping `tokio::select! { biased; ... }` strictly on the wake/tick boundary and running each in-flight work unit outside `select!` ensures zero dropped mid-operation state (`in_flight_aborted == 0` across all positive and 100-cycle tests). Placing an async work future inside a `select!` arm alongside `token.cancelled()` drops that future mid-operation (`select_arm_cancellation_drops_in_flight_future`). |

---

## Boundary Probes Added by the Builder

Beyond the prompt's verification test, additional probe tests document operational edge cases of `tokio-util`:

| # | Test | Observation |
|---|------|-------------|
| 1 | `select_arm_cancellation_drops_in_flight_future` | Placing a non-cancel-safe async operation directly inside a `tokio::select!` arm alongside `token.cancelled()` drops the in-flight future on cancellation (`in_flight_aborted == 1`), even though `TaskTracker::wait()` completes and the teardown `"flushed"` send still runs. |
| 2 | `panicking_worker_unblocks_tracker_but_skips_async_teardown` | Under default `panic = "unwind"`, a panicking worker drops its `TaskTrackerToken` during unwind so `TaskTracker::wait()` still unblocks (no deadlock) and synchronous RAII `Drop` guards run (`aborted == 1`), **but** the worker's async teardown block is skipped (no `"flushed"` event from the panicking worker) and `TaskTracker::wait()` returns `()`, hiding the panic unless the caller retains and awaits the `JoinHandle` returned by `TaskTracker::spawn`. |
| 3 | `spawn_after_close_and_drop_guard_behavior` | `TaskTracker::close()` enables `wait()` to resolve when empty but does **not** reject subsequent `spawn()` calls (spawning after `close()` increments `len()` back to 1). Dropping a plain `CancellationToken` does not cancel its children; `drop_guard()` cancels children synchronously on drop, without awaiting drain. |
| 4 | `bounded_mpsc_teardown_backpressure_deadlock_probe` | With `mpsc::channel(1)` and 4 workers flushing before a consumer drains `audit_rx`, exactly 1 worker fills the channel (`capacity() == 0`) and exits while the remaining 3 block in `send().await` across both subsystems (`a_active + b_active == 3`, `root_active == 2`), leaving pinned `shutdown_all()` in `Poll::Pending`. Spawning a concurrent reader unblocks drain and delivers all 4 distinct flushes. |
| 5 | `mid_operation_cancellation_waits_for_in_flight_completion`, `mid_operation_shutdown_all_waits_for_all_four_workers` | Pinned polling (`poll_once`) confirms both `shutdown_subsystem_a()` and `shutdown_all()` synchronously cancel/close and return `Poll::Pending` while gated workers are held mid-operation, then complete under `WATCHDOG` after release with exact per-worker flush payloads and zero aborted operations. |

---

## Timing & Watchdog Policy

- Every positive wait and every shutdown `.await` in `tests/hierarchical_drain.rs` is wrapped in a single `WATCHDOG = Duration::from_secs(10)` timeout so a regression fails instead of hanging.
- Every timing assertion fails only in the "too slow" direction (a finite watchdog can still trip under arbitrary host starvation; accepted as unavoidable).
- Neither "must stall" check (`mid_operation_*` and `bounded_mpsc_teardown_backpressure_deadlock_probe`) rests on a clock: both assert `Poll::Pending` and concrete state (`is_cancelled()`, `is_closed()`, `active_tasks()`, `capacity() == 0`, empty audit log) directly.

---

## Quoted Test Output

### Repeatability Run: 25 consecutive `cargo test --locked --quiet` runs (commit `4e24ede`)

Measured on: Remote Linux container (`devbox`), Ubuntu 24.04.5 LTS (`Linux 6.18.65 x86_64`), Intel Xeon Platinum 8581C @ 2.10 GHz (4 cores), `rustc 1.99.1`.

- **Result:** **25 of 25 passed** (`REPEAT_SUMMARY passed=25 failed=0 total=25`), 9 tests passing per run (test executable self-reported durations ranged from `0.81s` to `0.89s`).

### Command 1: `cargo test --locked` (commit `4e24ede`)

Measured on: Remote Linux container (`devbox`), Ubuntu 24.04.5 LTS (`Linux 6.18.65 x86_64`), Intel Xeon Platinum 8581C @ 2.10 GHz (4 cores), `rustc 1.99.1`.

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.01s
     Running unittests src/lib.rs (target/debug/deps/c1_tokio_util_drain-119f4c132b2a6567)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/hierarchical_drain.rs (target/debug/deps/hierarchical_drain-2fe3f83ee5da4ce9)

running 9 tests
test mid_operation_shutdown_all_waits_for_all_four_workers ... ok
test panicking_worker_unblocks_tracker_but_skips_async_teardown ... ok
test mid_operation_cancellation_waits_for_in_flight_completion ... ok
test bounded_mpsc_teardown_backpressure_deadlock_probe ... ok
test select_arm_cancellation_drops_in_flight_future ... ok
test spawn_after_close_and_drop_guard_behavior ... ok
test root_shutdown_cancels_both_subsystems_directly ... ok
test hierarchical_partial_and_full_drain ... ok
test repeated_cycles_stress_and_drain_latency ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.87s

   Doc-tests c1_tokio_util_drain

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Command 2: `cargo test --locked -- --nocapture --test-threads=1` (commit `4e24ede`)

Measured on: Remote Linux container (`devbox`), Ubuntu 24.04.5 LTS (`Linux 6.18.65 x86_64`), Intel Xeon Platinum 8581C @ 2.10 GHz (4 cores), `rustc 1.99.1`.

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.01s
     Running unittests src/lib.rs (target/debug/deps/c1_tokio_util_drain-119f4c132b2a6567)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/hierarchical_drain.rs (target/debug/deps/hierarchical_drain-2fe3f83ee5da4ce9)

running 9 tests
test bounded_mpsc_teardown_backpressure_deadlock_probe ... ok
test hierarchical_partial_and_full_drain ... ok
test mid_operation_cancellation_waits_for_in_flight_completion ... ok
test mid_operation_shutdown_all_waits_for_all_four_workers ... ok
test panicking_worker_unblocks_tracker_but_skips_async_teardown ... 
thread 'tokio-rt-worker' (23677) panicked at tests/hierarchical_drain.rs:495:13:
simulated worker panic under panic=unwind
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
ok
test repeated_cycles_stress_and_drain_latency ... STRESS_METRICS cycles=100 partial_drain_us[min=77,p50=1326,p95=2245,max=2331] full_drain_us[min=59,p50=1301,p95=2272,max=4265]
ok
test root_shutdown_cancels_both_subsystems_directly ... ok
test select_arm_cancellation_drops_in_flight_future ... ok
test spawn_after_close_and_drop_guard_behavior ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.90s

   Doc-tests c1_tokio_util_drain

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

---

## Measured Numbers

All numbers below were measured on the **remote Linux container (`devbox`), Ubuntu 24.04.5 LTS (`Linux 6.18.65 x86_64`), Intel Xeon Platinum 8581C CPU @ 2.10 GHz, 4 cores, 15 GiB RAM, `rustc 1.99.1`**:

- **Total locked dependency count:** 15 crates (`tokio 1.54.2`, `tokio-util 0.7.20`, and transitive deps).
- **Clean `cargo check` time (initial cold download):** 5.72 s.
- **Test executable self-reported runtime (`tests/hierarchical_drain.rs`, 9 tests, commit `4e24ede`):** `0.87 s` (`cargo test --locked`, default parallelism) and `0.90 s` (`--test-threads=1`); across 25 consecutive `cargo test --locked --quiet` runs, `0.81 s`–`0.89 s` per run (note: this is the test binary's own `finished in ...` figure, not the outer `cargo test` process wall time).
- **100-cycle drain latency (`repeated_cycles_stress_and_drain_latency`, commit `4e24ede`, `worker_threads = 2`, `tick_interval = 1 ms`, `work_duration = 200 µs`):**
  - Partial drain (`shutdown_subsystem_a()`, 2 workers): **min 77 µs, p50 1,326 µs, p95 2,245 µs, max 2,331 µs**.
  - Full drain (`shutdown_all()`, remaining 2 workers + 1 or 2 Level-1 coordinators, since `SubsystemA`'s coordinator may already have exited): **min 59 µs, p50 1,301 µs, p95 2,272 µs, max 4,265 µs**.
  - *Inference:* the ~1.3 ms median vs ~60–80 µs minimum is consistent with workers either already parked in `select!` (fast path) or inside `tokio::time::sleep(200 µs)` subject to Tokio's 1 ms timer-wheel granularity when cancellation arrives mid-work.

---

## Deviations & Assumptions

1. **Standalone crate instead of existing scaffolding:** Per the maintainer ruling in the builder brief, the prototype is a standalone crate at `prototypes/c1_tokio_util_drain/` with its own empty `[workspace]` table and its own `Cargo.lock`, without touching the repository's workspace `Cargo.toml`, `Justfile`, `docs/`, lockfiles, or existing crates.
2. **`shutdown_subsystem_a()` closes `SubsystemA`'s `TaskTracker`:** The prompt describes `shutdown_subsystem_a()` as "cancels only Subsystem A's child token and awaits Subsystem A's `TaskTracker`", omitting `.close()`. In `tokio-util 0.7.20`, `TaskTracker::wait()` resolves only when the tracker is *both closed and empty* (*read*: `tokio-util-0.7.20/src/task/task_tracker.rs:299-302, 216-222, 697-712`). Consequently `Subsystem::shutdown()` calls `self.tracker.close()` before `self.tracker.wait().await`. A side effect of this API requirement is that `SubsystemA`'s tracker stays closed afterwards (unless a caller explicitly calls `TaskTracker::reopen()`).
3. **Other `tokio-util 0.7.20` APIs:** `CancellationToken::child_token()`, `TaskTracker::new()`, `spawn()`, `close()`, `wait()`, `len()`, and `is_empty()` all exist under feature `rt` as named in the prompt.
4. **Synchronous worker registration in `RootSupervisor::start()`:** Level-2 workers are spawned synchronously into each subsystem's `TaskTracker` before `RootSupervisor::start()` returns, while Level-1 coordinator tasks in `root_tracker` await each subsystem's child token and drain its `TaskTracker`. Spawning workers asynchronously from inside the Level-1 tasks would create a race where an immediate `shutdown_subsystem_a()` could close and drain an empty `TaskTracker` before workers were spawned.
5. **In-flight work placed outside `tokio::select!`:** Because placing an async work future inside a `select!` arm drops it on cancellation (`select_arm_cancellation_drops_in_flight_future`), `run_worker` uses `tokio::select! { biased; () = ctx.token.cancelled() => break; _ = ticker.tick() => {} }` strictly for waiting/dispatching, then executes the in-flight operation outside `select!` guarded by `InFlightGuard`.
6. **Per-worker atomic counters:** Each worker increments its own `AtomicU64` (summed by `Subsystem::ticks()`) so tests can prove both `SubsystemB` workers keep advancing individually and each worker's flushed `ticks_completed` payload matches its own post-shutdown count.
7. **Silent receiver-drop in `run_worker` teardown:** `run_worker` discards `SendError` (`let _ = ctx.audit_tx.send(...).await;`) instead of calling `.expect(...)`, keeping `src/lib.rs` free of explicit panics; tests assert exact receipt of all expected `"flushed"` events on `audit_rx`.

---

## What Could Not Be Tested

- **Real blocking / OS / FFI I/O:** A `spawn_blocking` task holds a `TaskTracker` open only if it is registered via `TaskTracker::spawn_blocking` or awaited by a tracked task; once started on a blocking thread, it cannot be interrupted mid-call by `CancellationToken` and delays drain until the blocking call returns. This prototype simulated async work only (`tokio::time::sleep` / `WorkGate`), not real blocking I/O or FFI calls.
- **Hard shutdown timeouts / forced abort escalation:** Production shutdown often pairs a graceful drain timeout with forced abort escalation for stuck tasks. Because `TaskTracker` does not retain `JoinHandle`s (unlike `JoinSet`), forced abort requires storing handles separately; escalation paths were not prototyped.
- **Process-level signals (`SIGTERM` / `SIGINT`) and `panic = "abort"`:** Out of scope for this spike (default `panic = "unwind"` was required).
- **High-core contention / NUMA scaling:** Measured on a 4-vCPU remote container with `worker_threads = 2` as specified in the prompt.
- **Comparison against third-party supervision crates or `JoinSet`:** Deferred to sibling prototypes.
