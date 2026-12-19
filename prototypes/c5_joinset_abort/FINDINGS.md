# Prototype c5 Findings: Cancel-Safety & Automatic Sibling Abortion (`tokio::task::JoinSet`)

## Measurement Environment

All measurements in this file were collected on the remote Linux container described below and are labelled `measured (remote Linux)`:

- **Host / container:** Remote Linux container (`Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64`, KVM full virtualization)
- **OS:** Ubuntu 24.04.5 LTS (Noble Numbat)
- **CPU:** Intel(R) Xeon(R) CPU @ 2.30GHz, 4 cores (1 socket, 4 cores/socket, 1 thread/core)
- **Rust toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Crate dependency:** `tokio 1.54.2` (`features = ["rt-multi-thread", "macros", "sync", "time"]`, sole direct dependency; `Cargo.lock` committed)
- **Test runtime:** `#[tokio::test(flavor = "multi_thread", worker_threads = 2)]`, real wall-clock time (no `start_paused`, no outer timeout)
- **Measured code commit:** `e9444a1`

---

## Hypotheses and Verdicts

**Overall verdict: PARTLY** — On the `join_set.shutdown().await` path, fail-fast sibling abortion, immediate `AbortHandle::is_finished()` completion, and RAII `LeaseGuard::drop` release held across all runs for tasks spawned **directly** on the `JoinSet` (for both `Err` and panic under `panic = "unwind"`). Three important boundaries were demonstrated: (1) on the `drop(join_set)` path without `shutdown().await`, siblings are aborted and guards run eventually, not before drop returns; (2) detached tasks created with nested `tokio::spawn` are **not** cancelled by `JoinSet::shutdown().await` and outlive it; (3) RAII `Drop` releases locks/guards synchronously, but multi-step consume-then-await logic still loses items or leaves torn state unless commits are structured to be cancel-safe.

| # | Hypothesis | Verdict | Evidence (commit `e9444a1`, `measured (remote Linux)` across 4 untruncated runs) |
|---|---|---|---|
| H1 | On task `Err`, `run_all_or_cancel()` calling `join_set.shutdown().await` aborts 500ms siblings in `< 250ms` at their pending `.await`, finishes all 5 direct tasks without leaking them, and releases all RAII `LeaseGuard`s before returning (`active_leases == 0` immediately). | **HELD** (for direct `JoinSet` tasks) | `required_error_aborts_siblings_and_releases_leases`: `31.585 – 32.021 ms` (verbatim run: `31.817 ms`, `measured (remote Linux)`), `< 250ms`. Immediately on return (no sleep/yield): `active_leases == 0`, all `5/5` `AbortHandle::is_finished() == true`, `total_acquired == 5`, `peak_leases == 5`, `leases_at_failure == 5`, `total_dropped == 5`, `completed_sleep_steps == 0`, `completed_siblings == 0`. All 5 task destructors had run before `shutdown().await` returned in 4 of 4 runs (`measured (remote Linux)`). Observation only: `num_alive_tasks == 0` in 4 of 4 runs (`measured (remote Linux)`). |
| H2 | On task panic (under default `panic = "unwind"`), `run_all_or_cancel()` receives a `JoinError` with `is_panic() == true`, aborts 500ms siblings via `shutdown().await` in `< 250ms`, finishes all 5 direct tasks, and runs all 5 `LeaseGuard::drop` destructors before returning. | **HELD** (for direct `JoinSet` tasks) | `required_panic_aborts_siblings_and_releases_leases`: `31.689 – 32.154 ms` (verbatim run: `32.154 ms`, `measured (remote Linux)`), `< 250ms`. Immediately on return: `active_leases == 0`, `JoinError::is_panic() == true`, all `5/5` `AbortHandle::is_finished() == true`, `total_acquired == 5`, `peak_leases == 5`, `leases_at_failure == 5`, `total_dropped == 5`, `completed_sleep_steps == 0`, `completed_siblings == 0`. All 5 task destructors had run before `shutdown().await` returned in 4 of 4 runs (`measured (remote Linux)`). Observation only: `num_alive_tasks == 0` in 4 of 4 runs (`measured (remote Linux)`). |
| H3 | On `drop(join_set)` without `shutdown().await`, siblings are aborted and all guards run eventually, **but NOT before the drop returns**, so the prompt's "immediately after" check (`active_leases == 0` immediately on return) holds only on the `shutdown().await` path. | **PARTLY** (abort & eventual drop hold; immediate post-return release **FAILED**) | - **Asserted contrast — mid-poll sibling** (`extra_drop_vs_shutdown_when_sibling_is_mid_poll`): Task 1 holds a lease while running a 60ms synchronous step; task 0 asserts `task1_in_sync_at_failure == true` in **both** halves. On the drop path, `run_all_or_drop` returned in `12.505 – 13.869 ms` (verbatim run: `13.711 ms`, `measured (remote Linux)`) with task 1's own lease still held (`drop_t1_dropped_immediate == false`, `drop_immediate_leases == 4`, `drop_immediate_finished == 1/5`, observation `drop_alive_tasks == 4`), taking another `46.713 – 50.058 ms` (verbatim: `46.713 ms`, `measured (remote Linux)`) for all leases and handles to finish. On the `shutdown().await` path, `run_all_or_cancel` waited `60.506 – 60.841 ms` (verbatim: `60.841 ms`, `measured (remote Linux)`) and returned with task 1's own lease already released (`shutdown_t1_dropped_immediate == true`, `shutdown_immediate_leases == 0`, `shutdown_immediate_finished == 5/5`, observation `shutdown_alive_tasks == 0`).<br>- **Idle siblings on `Err` (observation for immediate non-zero)** (`extra_drop_without_shutdown_idle_siblings`, 20 trials/run, 80 trials across 4 runs): first-trial elapsed `31.360 – 32.715 ms` (verbatim: `31.530 ms`, `measured (remote Linux)`). Observation (unasserted): `nonzero_immediate` was `20/20` in all 4 runs (`80/80` trials, `min/max_immediate_leases` `3..=4`, `immediate_finished` `1/5..=2/5`, `last_num_alive_tasks == 4`), reaching `0` leases and `5/5` finished in `30 – 57 µs` min / `145 – 182 µs` median / `288 – 3445 µs` max (verbatim: `54 / 156 / 349 µs`, `measured (remote Linux)`). Eventual assertions passed (`total_dropped == 5`, `completed_sleep_steps == 0`, `completed_siblings == 0`, `5/5` finished).<br>- **Idle siblings on panic (observation for immediate non-zero)** (`extra_drop_without_shutdown_on_panic`, 10 trials/run, 40 trials across 4 runs): first-trial elapsed `31.717 – 32.334 ms` (verbatim: `32.000 ms`, `measured (remote Linux)`), `JoinError::is_panic() == true` in every trial. Observation (unasserted): `nonzero_immediate` was `10/10` in these 4 runs (`min/max_immediate_leases` `3..=4`, `immediate_finished` `1/5..=2/5`, `last_num_alive_tasks == 4`), reaching `0` leases and `5/5` finished in `22 – 42 µs` min / `89 – 210 µs` median / `269 – 616 µs` max (verbatim: `42 / 89 / 269 µs`, `measured (remote Linux)`). In one earlier run on `e9444a1`, `nonzero_immediate` was `9/10` (`min_immediate_leases == 0`, `immediate_finished_max == 5/5`), confirming why idle-drop `nonzero_immediate` is scheduler-dependent and kept as an observation rather than asserted. |
| H4 | Scope of "without leaking background tasks": `JoinSet::shutdown().await` aborts tasks spawned directly on the `JoinSet`, **not** detached grandchildren spawned via `tokio::spawn`. | **FAILED for detached nested spawns** (no-leak verdict covers direct `JoinSet` tasks only) | `extra_nested_detached_spawn_survives_joinset_shutdown`: `run_all_or_cancel` returned in `31.722 – 32.205 ms` (verbatim: `31.816 ms`, `measured (remote Linux)`) with `direct_leases_immediate == 0` and `direct_finished_immediate == 5/5`. Immediately after `shutdown().await` returned, the detached grandchild spawned by task 1 still held its lease (`grandchild_leases_immediate == 1`), reported `is_finished() == false`, and kept running for `479.287 – 482.340 ms` (verbatim: `479.287 ms`, `measured (remote Linux)`) until it completed all `10` sleep steps (`grandchild_completed == 1`). Observation: `num_alive_tasks_after_shutdown == 1` in 4 of 4 runs (`measured (remote Linux)`). |
| H5 | Non-cancel-safe consume-then-await logic loses items and leaves torn state under abort, whereas cancel-safe prepare-then-commit + `reserve_owned` preserves exact item identities across both all-aborted and mixed commit+abort runs. | **HELD** | - **Non-cancel-safe consume-then-await** (`extra_non_cancel_safe_commit_loses_items_and_leaves_torn_state`, `31.286 – 32.363 ms`, verbatim `32.112 ms`, `measured (remote Linux)`): consuming 4 items before `.await` lost all 4 (`remaining_in_channel == 0`, `committed == 0`, `started == 4`, `finished == 0`). Note: this demonstrates a consume-then-await bug after `recv().await` returns and does **not** claim that `tokio::sync::mpsc::Receiver::recv` itself is cancel-unsafe. Holding a `tokio::sync::MutexGuard` across `.await` unlocked on abort (`try_lock().is_ok() == true`, no deadlock) while leaving torn state (`held_begin == 1`, `held_end == 0`).<br>- **Cancel-safe all-aborted** (`extra_cancel_safe_commit_preserves_invariants_on_abort`, `31.603 – 31.970 ms`, verbatim `31.970 ms`, `measured (remote Linux)`): `capacity_at_failure == 0` (all 4 `reserve_owned` permits held before failure), then `pending == {1, 2, 3, 4}`, `committed == {}`, `restored_channel_capacity == 4/4`, `active_leases == 0`.<br>- **Cancel-safe mixed commit + abort** (`extra_cancel_safe_mixed_commit_and_abort_preserves_exact_identities`, `28.166 – 28.859 ms`, verbatim `28.166 ms`, `measured (remote Linux)`): fast workers 1 & 2 committed before task 0 failed while slow workers 3 & 4 were aborted with `completed_sleep_steps == 0`; `pending == {3, 4}` and `committed == {1, 2}` were disjoint with exact union `{1, 2, 3, 4}`, channel received exact set `{1, 2}`, `restored_channel_capacity == 4/4`, `active_leases == 0`, and `5/5` `AbortHandle::is_finished() == true`. |

### What `completed_sleep_steps == 0` Does and Does Not Show

- **What it shows:** With task 0 failing after `30 ms` against `50 ms` sibling sleep steps, asserting `completed_sleep_steps == 0` in both required tests proves all 4 siblings were cancelled while parked on their very first pending `sleep(50ms).await` and ran zero subsequent loop iterations.
- **What it does not show:** An `.await` whose future is immediately `Poll::Ready` does not yield back to the executor and is therefore **not** a cancellation point. Cooperative cancellation in Tokio only drops a task when it yields (`Poll::Pending`) or before its next poll.

### Internals Cited (Read Only)

- `read (tokio 1.54.2 source)`: `impl<T> Drop for JoinSet<T>` in `src/task/join_set.rs` (lines 591–595) calls `self.inner.drain(|join_handle| join_handle.abort())` — it does not literally call `abort_all()`, and it does not wait for aborted tasks to finish dropping.
- `read (tokio 1.54.2 source)`: `JoinSet::shutdown` in `src/task/join_set.rs` (lines 381–384) calls `self.abort_all()` followed by `while self.join_next().await.is_some() {}`, which is why all direct sibling destructors had run and all direct `AbortHandle::is_finished()` checks returned `true` before `shutdown().await` returned.
- `read (tokio 1.54.2 source)`: `RuntimeMetrics::num_alive_tasks` in `src/runtime/metrics/runtime.rs` (lines 52–76) is documented as lacking strong consistency on the multi-threaded runtime ("no tasks may be running but the metric reports otherwise"), so it is printed as an observation only and never asserted.
- `read (tokio 1.54.2 source)`: `AbortHandle::is_finished` in `src/runtime/task/abort.rs` (lines 59–66) returns `true` only once the task's state transitions to complete after cancellation finishes.

### What the Measurements Suggest

1. **Await `join_set.shutdown().await` rather than relying on `Drop` whenever callers depend on immediate cleanup.** Dropping a `JoinSet` returns while cancelled siblings may still be queued for drop or still executing a synchronous poll step on another worker thread. If the caller immediately closes or reclaims a resource the siblings may still hold after `drop(join_set)`, a sibling can still be using it.
2. **Do not detach child work with raw `tokio::spawn` inside `JoinSet` tasks if structured cancellation is expected.** The no-leak verdict covers only tasks spawned directly on the `JoinSet`; detached grandchildren outlive `JoinSet::shutdown().await` and keep holding their resources until they exit on their own.
3. **RAII `Drop` handles synchronous resource release (leases, lock guards, channel permits), not multi-step async state-machine cancel-safety.** Holding a `tokio::sync::MutexGuard` across `.await` releases the lock on abort rather than deadlocking, but leaves any pre-`.await` partial mutation intact. Keep shared state untouched until a single synchronous commit block after the final `.await`, use cancel-safe permit APIs (`reserve_owned`), or attach a synchronous RAII rollback guard.

---

## Quoted Test Output

Verbatim output from `cargo test --locked -- --nocapture` at commit `e9444a1`, `measured (remote Linux)` (Ubuntu 24.04.5 LTS, Intel Xeon @ 2.30GHz, 4 cores, `rustc 1.99.1`, `tokio 1.54.2`):

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.02s
     Running unittests src/lib.rs (target/debug/deps/c5_joinset_abort-d3c20dc0ea73b88b)

running 9 tests
ELAPSED_MS extra_cancel_safe_mixed_commit_and_abort_preserves_exact_identities 28.166
CANCEL_SAFE_MIXED pending={3, 4} committed={1, 2} received={1, 2} restored_channel_capacity=4/4 active_leases=0
test tests::extra_cancel_safe_mixed_commit_and_abort_preserves_exact_identities ... ok
ELAPSED_MS extra_cancel_safe_commit_preserves_invariants_on_abort 31.970
CANCEL_SAFE pending=4 committed=0 capacity_at_failure=0 restored_channel_capacity=4/4 active_leases=0
test tests::extra_cancel_safe_commit_preserves_invariants_on_abort ... ok

thread 'tokio-rt-worker' (21208) panicked at src/lib.rs:341:13:
simulated panic in task 0
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'tokio-rt-worker' (21208) panicked at src/lib.rs:341:13:
simulated panic in task 0
ELAPSED_MS extra_drop_vs_shutdown_when_sibling_is_mid_poll 60.841
MID_POLL_COMPARISON drop_elapsed_ms=13.711 drop_t1_dropped_immediate=false drop_immediate_leases=4 drop_immediate_finished=1/5 drop_cleanup_after_return_ms=46.713 drop_alive_tasks=4 shutdown_elapsed_ms=60.841 shutdown_t1_dropped_immediate=true shutdown_immediate_leases=0 shutdown_immediate_finished=5/5 shutdown_alive_tasks=0
test tests::extra_drop_vs_shutdown_when_sibling_is_mid_poll ... ok

thread 'tokio-rt-worker' (21208) panicked at src/lib.rs:341:13:
simulated panic in task 0
ELAPSED_MS extra_non_cancel_safe_commit_loses_items_and_leaves_torn_state 32.112
NON_CANCEL_SAFE remaining_in_channel=0 committed=0 started=4 finished=0 held_mutex_unlocked=true held_begin=1 held_end=0
test tests::extra_non_cancel_safe_commit_loses_items_and_leaves_torn_state ... ok

thread 'tokio-rt-worker' (21209) panicked at src/lib.rs:341:13:
simulated panic in task 0
ELAPSED_MS required_error_aborts_siblings_and_releases_leases 31.817
ALIVE_TASKS required_error_aborts_siblings_and_releases_leases finished_immediately=5/5 num_alive_tasks=0
test tests::required_error_aborts_siblings_and_releases_leases ... ok

thread 'tokio-rt-worker' (21209) panicked at src/lib.rs:341:13:
simulated panic in task 0

thread 'tokio-rt-worker' (21220) panicked at src/lib.rs:341:13:
simulated panic in task 0

thread 'tokio-rt-worker' (21209) panicked at src/lib.rs:341:13:
simulated panic in task 0
ELAPSED_MS required_panic_aborts_siblings_and_releases_leases 32.154
ALIVE_TASKS required_panic_aborts_siblings_and_releases_leases finished_immediately=5/5 num_alive_tasks=0
test tests::required_panic_aborts_siblings_and_releases_leases ... ok

thread 'tokio-rt-worker' (21209) panicked at src/lib.rs:341:13:
simulated panic in task 0

thread 'tokio-rt-worker' (21209) panicked at src/lib.rs:341:13:
simulated panic in task 0

thread 'tokio-rt-worker' (21209) panicked at src/lib.rs:341:13:
simulated panic in task 0
ELAPSED_MS extra_drop_without_shutdown_on_panic 32.000
DROP_WITHOUT_SHUTDOWN_PANIC trials=10 nonzero_immediate=10/10 min_immediate_leases=4 max_immediate_leases=4 immediate_finished_min=1/5 immediate_finished_max=1/5 last_num_alive_tasks=4 cleanup_us_min=42 cleanup_us_median=89 cleanup_us_max=269 total_yields=1822 max_yields=661

thread 'tokio-rt-worker' (21208) panicked at src/lib.rs:341:13:
simulated panic in task 0
test tests::extra_drop_without_shutdown_on_panic ... ok
ELAPSED_MS extra_nested_detached_spawn_survives_joinset_shutdown 31.816
NESTED_DETACHED direct_leases_immediate=0 direct_finished_immediate=5/5 grandchild_leases_immediate=1 grandchild_finished_immediate=false grandchild_survived_ms=479.287 grandchild_completed=1 grandchild_sleep_steps=10 num_alive_tasks_after_shutdown=1
test tests::extra_nested_detached_spawn_survives_joinset_shutdown ... ok
ELAPSED_MS extra_drop_without_shutdown_idle_siblings 31.530
DROP_WITHOUT_SHUTDOWN_IDLE trials=20 nonzero_immediate=20/20 min_immediate_leases=4 max_immediate_leases=4 immediate_finished_min=1/5 immediate_finished_max=1/5 last_num_alive_tasks=4 cleanup_us_min=54 cleanup_us_median=156 cleanup_us_max=349 total_yields=8019 max_yields=833
test tests::extra_drop_without_shutdown_idle_siblings ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.64s

   Doc-tests c5_joinset_abort

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Multi-Run Range Summary (4 Complete Runs at Commit `e9444a1`, `measured (remote Linux)`)

All 9 tests passed in 4 of 4 runs (`measured (remote Linux)`):

- `required_error_aborts_siblings_and_releases_leases`: `31.585 – 32.021 ms`, `finished_immediately = 5/5`, `active_leases = 0`, `completed_sleep_steps = 0`, observation `num_alive_tasks = 0` (`4/4` runs)
- `required_panic_aborts_siblings_and_releases_leases`: `31.689 – 32.154 ms`, `finished_immediately = 5/5`, `active_leases = 0`, `completed_sleep_steps = 0`, observation `num_alive_tasks = 0` (`4/4` runs)
- `extra_drop_without_shutdown_idle_siblings`: first-trial `31.360 – 32.715 ms`, observation `nonzero_immediate = 20/20` (`80/80` trials), `cleanup_us` min `30 – 57 µs` / median `145 – 182 µs` / max `288 – 3445 µs`, `immediate_finished` `1/5..=2/5`
- `extra_drop_without_shutdown_on_panic`: first-trial `31.717 – 32.334 ms`, observation `nonzero_immediate = 10/10` (`40/40` trials; `9/10` with `min_immediate_leases = 0` seen in an earlier run on `e9444a1`), `cleanup_us` min `22 – 42 µs` / median `89 – 210 µs` / max `269 – 616 µs`
- `extra_drop_vs_shutdown_when_sibling_is_mid_poll`: `drop_elapsed_ms = 12.505 – 13.869 ms`, `drop_t1_dropped_immediate = false` (`4/4`), `drop_immediate_leases = 4` (`4/4`), `drop_immediate_finished = 1/5` (`4/4`), `drop_cleanup_after_return_ms = 46.713 – 50.058 ms`; `shutdown_elapsed_ms = 60.506 – 60.841 ms`, `shutdown_t1_dropped_immediate = true` (`4/4`), `shutdown_immediate_leases = 0` (`4/4`), `shutdown_immediate_finished = 5/5` (`4/4`)
- `extra_nested_detached_spawn_survives_joinset_shutdown`: `31.722 – 32.205 ms`, `direct_leases_immediate = 0` (`4/4`), `direct_finished_immediate = 5/5` (`4/4`), `grandchild_leases_immediate = 1` (`4/4`), `grandchild_finished_immediate = false` (`4/4`), `grandchild_survived_ms = 479.287 – 482.340 ms`, `grandchild_completed = 1` (`4/4`), `grandchild_sleep_steps = 10` (`4/4`)
- `extra_non_cancel_safe_commit_loses_items_and_leaves_torn_state`: `31.286 – 32.363 ms`
- `extra_cancel_safe_commit_preserves_invariants_on_abort`: `31.603 – 31.970 ms`
- `extra_cancel_safe_mixed_commit_and_abort_preserves_exact_identities`: `28.166 – 28.859 ms`, `pending = {3, 4}`, `committed = {1, 2}`, `received = {1, 2}` (`4/4`)

---

## Deviations from Prompt & Reversible Assumptions

1. **Standalone crate instead of existing workspace scaffolding:** Per the builder brief, created an isolated crate at `prototypes/c5_joinset_abort/` with its own `[workspace]` table and committed `Cargo.lock`, touching no files outside `prototypes/c5_joinset_abort/`.
2. **Minimal `tokio` feature flags:** Used `tokio = { version = "1", features = ["rt-multi-thread", "macros", "sync", "time"] }` instead of `"full"` to keep the dependency graph minimal (`tokio 1.54.2` remains the sole direct dependency). No API differences existed between the prompt's sketch and `tokio 1.54.2`.
3. **Non-vacuous synchronization and counters:** Added a `tokio::sync::Barrier`, `LeaseTracker` counters (`active_leases`, `peak_leases`, `total_acquired`, `total_dropped`, `leases_at_failure`, `completed_sleep_steps`, `completed_siblings`), and returned `AbortHandle`s so tests verify simultaneous lease holding, zero sleep-step progression on aborted siblings, zero sibling completions, and immediate task-completion status.
4. **Owned `JoinSet` parameter & typed `RunError`:** `run_all_or_cancel(mut join_set: JoinSet<Result<u32, &'static str>>) -> Result<Vec<u32>, RunError>` consumes the `JoinSet` so callers cannot poll it after `shutdown().await`, and preserves `tokio::task::JoinError` in `RunError::Join(JoinError)` so panic tests directly assert `join_err.is_panic()`.
5. **Seven extra tests beyond the two required tests:** Added `run_all_or_drop` and `extra_*` tests covering idle drop on error, idle drop on panic, mid-poll drop vs. `shutdown().await`, nested detached `tokio::spawn`, non-cancel-safe consume-then-await, cancel-safe all-aborted, and cancel-safe mixed commit+abort.
6. **Mid-poll synchronization note (diagnosis from one observation, not a tested result):** An early uncommitted version of `build_mid_poll_scenario` synchronized task 0 with task 1 via `tokio::sync::oneshot` right before `std::thread::sleep(60ms)` and observed `drop_elapsed_ms = 71.688 ms` (`measured (remote Linux)`, single observation) instead of `~13 ms`. The working diagnosis is that `oneshot::send` placed task 0 into task 1's Tokio LIFO slot immediately before task 1 blocked that worker thread for 60ms; this is a diagnosis from one observation, not a tested result, as no committed test reproduces it. Switching synchronization to an `AtomicBool` polled via 1ms timer sleeps avoided that delay and produced the asserted overlap in `extra_drop_vs_shutdown_when_sibling_is_mid_poll`.

---

## What Could Not Be Tested / Not Tested

- **A task that never yields:** An infinite synchronous CPU loop with no `.await` point never returns from `poll()`, so cooperative cancellation cannot abort it and `shutdown().await` would wait indefinitely (not tested).
- **`tokio::task::spawn_blocking` started before the abort:** Blocking-pool tasks cannot be forcibly terminated mid-execution by `JoinSet::shutdown().await`; `abort()` only prevents a queued `spawn_blocking` task from starting if it has not begun running (not tested).
- **Coordinator future cancelled during `shutdown().await`:** If `run_all_or_cancel()` is itself dropped mid-flight (for example inside `tokio::select!` or an outer timeout) while awaiting `join_next()` or `shutdown().await`, Rust drops its owned `JoinSet` synchronously rather than finishing the `shutdown().await` drain loop (not tested).
- **Wall-clock dependency of every test:** All tests run on real time against a `250 ms` ceiling (`MAX_ABORT_ELAPSED`), so a heavily loaded machine can exceed `250 ms` even when sibling cancellation worked correctly.
- **`panic = "abort"` build profile (`read/expected, not measured`):** Tested only under the crate default `panic = "unwind"`. Under `panic = "abort"`, a panicking child is expected to terminate the entire process immediately without unwinding `LeaseGuard::drop` or delivering `JoinError` (read/expected, not measured).
- **Asynchronous cleanup (`AsyncDrop`):** Rust `Drop` is synchronous and cannot `.await`, so cleanup requiring async I/O or awaiting an async lock cannot run inside `Drop`; only synchronous RAII cleanup (atomics, `MutexGuard` unlock, `OwnedPermit` drop) was tested.

---

## Product-Crate Lint & Safety Audit

Checked whether the prototype required `unsafe` or anything forbidden by the repository's product crates (root `Cargo.toml` and `clippy.toml`):

- **`unsafe`:** **Not needed.** `src/lib.rs` enforces `#![forbid(unsafe_code)]`.
- **Panic-family macros (`unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`), unchecked indexing/slicing, integer division/remainder, `dbg!`, `print!`/`eprint!` outside tests:** **Not needed in library code.** Verified with zero warnings/errors at commit `e9444a1` via:
  ```text
  cargo clippy --lib -- -D warnings -D clippy::pedantic -D clippy::unwrap_used -D clippy::expect_used -D clippy::panic -D clippy::indexing_slicing -D clippy::unreachable -D clippy::todo -D clippy::unimplemented -D clippy::print_stdout -D clippy::print_stderr -D clippy::dbg_macro -D clippy::integer_division_remainder_used
  ```
- **Assertion macros outside tests:** **Not needed in library code.** Clippy inherits the repository's root `clippy.toml` (`disallowed-macros` banning `assert*!` and `debug_assert*!`). Non-test code uses none of them; `#[cfg(test)] mod tests` lifts `clippy::disallowed_macros` with a reasoned `#[expect(clippy::disallowed_macros, reason = "test assertions verify prototype hypotheses")]`, and `cargo clippy --all-targets -- -D warnings` passes with zero warnings/errors.
- **Test-only items (`#[cfg(test)]` only):** `panic!("simulated panic in task 0")` is intentionally invoked to test `JoinError::is_panic()`, `std::thread::sleep` is intentionally used in `extra_drop_vs_shutdown_when_sibling_is_mid_poll` to hold a worker mid-poll, and `println!` prints the `ELAPSED_MS` and observation lines.

---

## Review round 1

- **R1 — fixed:** `LeaseGuard::drop` now increments `total_dropped` before decrementing `active_leases`, and every drop-path cleanup wait uses `wait_for_drop_cleanup` bounded at `5 s` (`MAX_DROP_CLEANUP_WAIT`).
- **R2 — fixed:** `extra_drop_vs_shutdown_when_sibling_is_mid_poll` tracks task 1 specifically via `MidPollProbes` (`in_sync_step`, `task1_in_sync_at_failure`, `task1_lease_dropped`), asserts `task1_in_sync_at_failure` in both halves, asserts `!drop_t1_dropped_immediately` on the drop half, and asserts `shutdown_t1_dropped_immediately` on the shutdown half.
- **R3 — fixed:** Kept the `AbortHandle` returned by `JoinSet::spawn` for all 5 tasks, asserted `5/5` `is_finished()` immediately after `run_all_or_cancel` in both required tests (after the existing timing/lease lines), reported immediate finished count and asserted eventual `5/5` completion on drop paths, and printed `Handle::current().metrics().num_alive_tasks()` as an observation only.
- **R4 — fixed:** Added `completed_sleep_steps` tracking and asserted `completed_sleep_steps == 0` in both required tests; documented what this shows and does not show (immediately-ready `.await` does not yield) and replaced "deterministically" with observed `4 of 4 runs` counts.
- **R5 — fixed:** Added `extra_drop_without_shutdown_on_panic` exercising `run_all_or_drop` with panicking task 0 across 10 trials and reported its measurements and observations.
- **R6 — fixed:** Added `extra_nested_detached_spawn_survives_joinset_shutdown` proving a detached `tokio::spawn` grandchild holds its lease and runs to completion (`479.287 – 482.340 ms`, `measured (remote Linux)`) after `shutdown().await`, and scoped the no-leak verdict to direct `JoinSet` tasks only.
- **R7 — fixed:** Added `extra_cancel_safe_mixed_commit_and_abort_preserves_exact_identities` exercising both commits and aborts with exact `BTreeSet` disjointness/union/channel assertions, and clarified that the non-cancel-safe test is a consume-then-await example rather than claiming `mpsc::Receiver::recv` is cancel-unsafe.
- **R8 — fixed:** Kept `nonzero_immediate` in the idle-drop tests unasserted, labelled it explicitly as an observation in `FINDINGS.md`, and let R2's asserted mid-poll test carry the drop-versus-shutdown contrast.
- **R9 — fixed:** Restated H3 without attributing a drop-vs-shutdown equivalence claim to the prompt: on drop, siblings are aborted and guards run eventually, not before drop returns, so "immediately after" holds only on `shutdown().await`.
- **R10 — fixed:** Cited exact `tokio 1.54.2` source files and line ranges labelled `read (tokio 1.54.2 source)` (`JoinSet::drop` drains with `join_handle.abort()`, `JoinSet::shutdown` calls `abort_all()` + `join_next()` loop), labelled the LIFO-slot note as a diagnosis from one observation (`71.688 ms`), and labelled `panic = "abort"` as `read/expected, not measured`.
- **R11 — fixed:** Renamed takeaways to "What the measurements suggest" and removed all product-specific references in favor of generic resource wording.
- **R12 — fixed:** Added non-yielding task, `spawn_blocking`, coordinator cancellation during `shutdown().await`, and wall-clock load sensitivity to "What Could Not Be Tested / Not Tested", and labelled every measured number `measured (remote Linux)`.
