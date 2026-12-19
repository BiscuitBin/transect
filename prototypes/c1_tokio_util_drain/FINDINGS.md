# Findings: Prototype c1 (`tokio-util` Hierarchical Cancellation & Graceful Drain)

## Environment & Versions

All builds, tests, and latency measurements below were collected on the following machine (testing code at commit `4e24ede`), except the section "Local macOS results (manager)", which the manager measured on a second machine named there:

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

## Local macOS results (manager)

Everything in this section is *measured (local macOS)* by the manager, not by the builder:
macOS (`Darwin 25.4.0 arm64`), Apple M5 Pro, 18 cores, `rustc 1.99.1 (58cf8f9c3 2026-10-13)`,
same `Cargo.lock`. Other prototype spikes were building on the machine at the same time, so the
load average is given with each figure. On 18 cores a load average of 81 to 110 is a heavily
oversubscribed machine, and the suite still passed 20 of 20 there.

**No platform difference was found:** every run that passed on remote Linux passed here, and the
one defect found (the lost `Notify` permit, R1 in `REVIEW.md`) is a property of the test's
synchronisation, not of the operating system.

### Final commit

`cargo test --locked` on `32ce264` (load average 31). The code of `32ce264` is identical to
`4e24ede`: `git diff 4e24ede 32ce264 -- src tests Cargo.toml Cargo.lock` is empty, and the
commits after `32ce264` change `FINDINGS.md` only.

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.08s
     Running unittests src/lib.rs (target/debug/deps/c1_tokio_util_drain-1bb1a2f19a3d23a6)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/hierarchical_drain.rs (target/debug/deps/hierarchical_drain-8fafa5dccfb36ae5)

running 9 tests
test spawn_after_close_and_drop_guard_behavior ... ok
test select_arm_cancellation_drops_in_flight_future ... ok
test mid_operation_shutdown_all_waits_for_all_four_workers ... ok
test panicking_worker_unblocks_tracker_but_skips_async_teardown ... ok
test bounded_mpsc_teardown_backpressure_deadlock_probe ... ok
test mid_operation_cancellation_waits_for_in_flight_completion ... ok
test root_shutdown_cancels_both_subsystems_directly ... ok
test hierarchical_partial_and_full_drain ... ok
test repeated_cycles_stress_and_drain_latency ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.08s

   Doc-tests c1_tokio_util_drain

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Pass rate

| Commit | What ran | Load average (1 min) | Passed |
|--------|----------|----------------------|--------|
| `a319f70` (before review, 8 tests) | full suite, 20 times | 4.9 to 5.4 | 20 of 20 |
| `a319f70` | `mid_operation_cancellation_waits_for_in_flight_completion` alone, 300 times | about 5 | 300 of 300 |
| `4e24ede` (after review, 9 tests) | full suite, 20 times | 81 to 110 | 20 of 20 |
| `32ce264` (same code as `4e24ede`) | full suite, 20 times | 21 to 27 | 20 of 20 |

A clean pass rate did not mean a sound test. At `a319f70` the mid-operation test passed 300 of
300 times and still held a race: with one line added before its first wait
(`std::thread::sleep(Duration::from_millis(50));`, in a scratch copy) it failed every time with
`both SubsystemA workers should enter in-flight operation: Elapsed(())`, because two
`notify_one()` calls on one `Notify` store a single permit. The same injected delay on the code
of `4e24ede` passes 9 of 9.

### Drain latency

`repeated_cycles_stress_and_drain_latency`, 100 cycles a run, debug build, `worker_threads = 2`,
`tick_interval = 1 ms`, `work_duration = 200 µs`. Each cell is the median over 20 runs of that
run's own statistic, with the range across the 20 runs in brackets, in microseconds.

| Commit, load | Drain | min | p50 | p95 | max |
|--------------|-------|-----|-----|-----|-----|
| `4e24ede`, load 81 to 110 | partial (`shutdown_subsystem_a()`) | 10 (4 to 17) | 1,527 (1,251 to 1,545) | 2,744 (2,081 to 3,048) | 3,090 (3,045 to 3,815) |
| `4e24ede`, load 81 to 110 | full (`shutdown_all()`) | 28 (10 to 1,058) | 1,538 (1,439 to 1,555) | 3,042 (2,628 to 3,083) | 3,129 (3,063 to 7,704) |
| `32ce264`, load 21 to 27 | partial | 11 (5 to 16) | 1,534 (1,512 to 1,546) | 2,818 (2,340 to 3,056) | 3,085 (3,038 to 3,156) |
| `32ce264`, load 21 to 27 | full | 28 (13 to 42) | 1,540 (1,532 to 1,559) | 3,042 (2,656 to 3,075) | 3,099 (3,050 to 3,184) |

Beside the remote Linux run above (one run: partial p50 1,326, p95 2,245; full p50 1,301,
p95 2,272), the medians here are about 0.2 ms higher and the p95 about 0.5 to 0.8 ms higher.
*Inference, not measured:* the test does not record whether a worker was parked or mid-unit when
cancellation arrived, but figures that sit at about 1.5 ms and 3 ms while the minimum is 4 to
17 µs are what a 200 µs `sleep` rounded up by a millisecond timer would give. Read these as "a
drain takes as long as the unit of work in flight", not as the cost of `CancellationToken` or
`TaskTracker`; the minimum is the nearer guide to that cost.

### Do the tests catch a faulty implementation?

Scratch copies of the code of `4e24ede`, each with one fault put into `src/lib.rs`, run through
`cargo test --locked --offline --test hierarchical_drain` (never committed), one run per fault.
The faults
include those the Codex review said the first version of the tests would have let through.

| Fault put in | Tests failing (of 9) | Caught by |
|--------------|----------------------|-----------|
| none (control) | 0 | |
| `Subsystem::shutdown()` does not await the tracker | 3 | primary, mid-operation (A), stress |
| `shutdown_all()` does not await any tracker | 6 | primary, both mid-operation tests, direct-root, backpressure, stress |
| `shutdown_subsystem_a()` also cancels the root token | 3 | primary, mid-operation (A), stress |
| the flushed payload is a constant zero | 6 | every test that reads a flush |
| worker 1 exits without flushing | 6 | every test that reads a flush |
| worker 1 flushes under worker 0's identity | 6 | every test that reads a flush |
| the unit of work is moved inside `select!` beside `cancelled()` | 5 | primary, both mid-operation tests, direct-root, stress |
| no fault; test thread delayed 50 ms before the gate wait | 0 | (the R1 race no longer fires) |

Only some of these catches are certain. For the two "does not await" faults, the tests that
poll the pinned shutdown future and assert `Pending` (both mid-operation tests and the
backpressure probe) fail by construction; the primary, direct-root and stress tests caught them
in this run because the workers had not yet finished when the test looked, which is timing. The
other five faults fail on a state assertion (a token, an identity, a payload, a tick count or
`in_flight_aborted`), not on timing.

### Not done

- The fixes in `4e24ede` were checked by the manager's reading and by the fault table above, not
  by a second Codex review.
- The Codex reviewer could not run `cargo` in its read-only sandbox: its review of `8707863` is
  from the source alone.
- No run was made on Linux by the manager: the remote figures above are the builder's, and its
  latency figures are from a single run.
- No test drops a live `RootSupervisor` without calling a shutdown method. That nothing drains
  on scope exit is argued from the code (no `Drop` implementation, and the probe showing that a
  dropped plain `CancellationToken` cancels nothing), not shown by a test of the supervisor.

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
