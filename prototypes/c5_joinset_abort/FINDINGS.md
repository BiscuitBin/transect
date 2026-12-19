# Prototype c5 Findings: Cancel-Safety & Automatic Sibling Abortion (`tokio::task::JoinSet`)

## Measurement Environment

All timings and observations below were collected on this machine unless noted otherwise:

- **Host / container:** Remote Linux container (`Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64`, KVM full virtualization)
- **OS:** Ubuntu 24.04.5 LTS (Noble Numbat)
- **CPU:** Intel(R) Xeon(R) CPU @ 2.30GHz, 4 cores (1 socket, 4 cores/socket, 1 thread/core)
- **Rust toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Crate dependency:** `tokio 1.54.2` (`features = ["rt-multi-thread", "macros", "sync", "time"]`, sole direct dependency; `Cargo.lock` committed)
- **Test runtime:** `#[tokio::test(flavor = "multi_thread", worker_threads = 2)]`, real wall-clock time (no `start_paused`, no outer timeout)
- **Measured commit:** `5952254`

---

## Hypotheses and Verdicts

**Overall verdict: PARTLY** — Fail-fast sibling abortion and deterministic RAII `Drop` cleanup hold strictly when the coordinator calls **`join_set.shutdown().await`** and tasks keep state commits cancel-safe. The prompt's claim that merely **dropping** the `JoinSet` is equivalent to `shutdown().await` **fails** for immediate post-return resource release.

| # | Hypothesis | Verdict | Evidence (Remote Linux container: Ubuntu 24.04.5 LTS, 4-core Intel Xeon @ 2.30GHz, commit `5952254`) |
|---|---|---|---|
| H1 | On task `Err`, `run_all_or_cancel()` calling `join_set.shutdown().await` aborts 500ms siblings in `< 250ms` and runs all RAII `LeaseGuard::drop` destructors before returning (`active_leases == 0` immediately). | **HELD** | `required_error_aborts_siblings_and_releases_leases`: **`31.609 ms`** (`< 250ms`), `active_leases == 0` immediately on return (no sleep/yield), `total_acquired == 5`, `peak_leases == 5`, `leases_at_failure == 5`, `total_dropped == 5`, `completed_siblings == 0`, returned `RunError::TaskFailed("upstream failure")`. |
| H2 | On task panic (under default `panic = "unwind"`), `run_all_or_cancel()` receives a `JoinError` with `is_panic() == true`, aborts 500ms siblings via `shutdown().await` in `< 250ms`, and runs all RAII `Drop` destructors (unwound panicking task + aborted siblings) before returning. | **HELD** | `required_panic_aborts_siblings_and_releases_leases`: **`32.361 ms`** (`< 250ms`), `active_leases == 0` immediately on return, `JoinError::is_panic() == true`, `total_acquired == 5`, `peak_leases == 5`, `leases_at_failure == 5`, `total_dropped == 5`, `completed_siblings == 0`. |
| H3 | Dropping `JoinSet` *without* calling `shutdown().await` makes `active_leases == 0` immediately after drop (equivalent to `shutdown().await`). | **FAILED** (immediate release) / **PARTLY** (eventually releases asynchronously) | `JoinSet::drop` only calls `abort_all()` synchronously and does **not** wait for sibling futures to be dropped on worker threads.<br>- **Idle siblings parked at `.await`** (`extra_drop_without_shutdown_idle_siblings`, 20 trials): **`20/20` trials** had `active_leases > 0` immediately after `drop(join_set)` (`min=2`, `max=4` leases still held; across 3 prior runs, `20/20` trials each with `min=3..4`, `max=4`). Reaching `0` took **`80 µs` min / `120 µs` median / `222 µs` max** (up to `904` yields). All 5 guards did eventually drop (`total_dropped == 5`, `completed_siblings == 0`).<br>- **Mid-poll sibling in a 60ms synchronous step** (`extra_drop_vs_shutdown_when_sibling_is_mid_poll`, task 0 fails after 10ms): `drop(join_set)` returned in **`13.065 ms`** with **`4` leases still active**, taking another **`47.519 ms`** after return to reach `0`. By contrast, `shutdown().await` waited **`60.516 ms`** for the mid-poll sibling to yield and drop its guard, returning with **`0` leases active**. |
| H4 | Non-cancel-safe multi-step state mutations across `.await` lose items / leave torn state under `JoinSet` abort, whereas cancel-safe prepare-then-commit + permit reservation preserves invariants. | **HELD** | - **Non-cancel-safe** (`extra_non_cancel_safe_commit_loses_items_and_leaves_torn_state`, **`31.685 ms`**): popping 4 items from `mpsc::Receiver` and updating `started` before `.await` lost all 4 items on abort (`remaining_in_channel = 0`, `committed = 0`, `started = 4`, `finished = 0`). Holding a `tokio::sync::MutexGuard` across `.await` did **not** deadlock on abort (`try_lock().is_ok() == true` because `Drop` unlocked it), yet left partial state mutated (`held_begin = 1`, `held_end = 0`).<br>- **Cancel-safe** (`extra_cancel_safe_commit_preserves_invariants_on_abort`, **`31.365 ms`**): peeking work without mutating shared state, reserving channel capacity via `mpsc::Sender::reserve_owned().await` (`capacity_at_failure = 0` proving all 4 permits were held before abort), doing `.await` work on local data, and committing atomically in a synchronous critical section preserved every invariant (`pending = 4`, `committed = 0`, `restored_channel_capacity = 4/4`, 0 messages sent, `active_leases = 0`). |

### Key Takeaway for Transect

1. **Always `join_set.shutdown().await` (never rely on `Drop`) when post-error invariants matter.** Dropping a `JoinSet` returns while cancelled tasks are still queued for drop or still executing a synchronous poll step on another worker thread. If the caller immediately closes a DuckDB database, removes a staging file, or checks resource counters after `drop(join_set)`, sibling tasks can still be running or holding handles.
2. **RAII `Drop` guarantees *synchronous* resource release (leases, locks, channel permits), not state-machine cancel-safety.** Holding a `tokio::sync::MutexGuard` across `.await` does not deadlock when aborted, but leaves any pre-`.await` partial mutation visible. State transitions must either keep shared state untouched until a single synchronous commit block after the last `.await`, use Tokio's cancel-safe permit APIs (`reserve_owned`), or attach a synchronous RAII rollback guard.

---

## Quoted Test Output

Measured on remote Linux container (Ubuntu 24.04.5 LTS, Intel Xeon @ 2.30GHz, 4 cores, `rustc 1.99.1`, `tokio 1.54.2`, commit `5952254`) via `cargo test --locked -- --nocapture`:

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.05s
     Running unittests src/lib.rs (target/debug/deps/c5_joinset_abort-d3c20dc0ea73b88b)

running 6 tests
ELAPSED_MS extra_cancel_safe_commit_preserves_invariants_on_abort 31.365
CANCEL_SAFE pending=4 committed=0 capacity_at_failure=0 restored_channel_capacity=4/4 active_leases=0
test tests::extra_cancel_safe_commit_preserves_invariants_on_abort ... ok
ELAPSED_MS extra_non_cancel_safe_commit_loses_items_and_leaves_torn_state 31.685
NON_CANCEL_SAFE remaining_in_channel=0 committed=0 started=4 finished=0 held_mutex_unlocked=true held_begin=1 held_end=0
test tests::extra_non_cancel_safe_commit_loses_items_and_leaves_torn_state ... ok
ELAPSED_MS required_error_aborts_siblings_and_releases_leases 31.609
test tests::required_error_aborts_siblings_and_releases_leases ... ok

thread 'tokio-rt-worker' (12831) panicked at src/lib.rs:313:13:
simulated panic in task 0
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
ELAPSED_MS required_panic_aborts_siblings_and_releases_leases 32.361
test tests::required_panic_aborts_siblings_and_releases_leases ... ok
ELAPSED_MS extra_drop_vs_shutdown_when_sibling_is_mid_poll 60.516
MID_POLL_COMPARISON drop_elapsed_ms=13.065 drop_immediate_leases=4 drop_cleanup_after_return_ms=47.519 shutdown_elapsed_ms=60.516 shutdown_immediate_leases=0
test tests::extra_drop_vs_shutdown_when_sibling_is_mid_poll ... ok
ELAPSED_MS extra_drop_without_shutdown_idle_siblings 31.406
DROP_WITHOUT_SHUTDOWN_IDLE trials=20 nonzero_immediate=20/20 min_immediate_leases=2 max_immediate_leases=4 cleanup_us_min=80 cleanup_us_median=120 cleanup_us_max=222 total_yields=7355 max_yields=904
test tests::extra_drop_without_shutdown_idle_siblings ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.64s

   Doc-tests c5_joinset_abort

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Summary of Multi-Run Stability (Same Remote Linux Container, Commit `5952254`)

Across 4 runs of `cargo test --locked -- --nocapture`:

- `required_error_aborts_siblings_and_releases_leases`: `31.518 – 31.794 ms`
- `required_panic_aborts_siblings_and_releases_leases`: `31.587 – 32.361 ms`
- `extra_drop_without_shutdown_idle_siblings`: `31.406 – 31.751 ms` (first trial), `nonzero_immediate = 20/20` on every run (`80/80` cumulative trials), median cleanup latency `108 – 188 µs`, max `222 – 333 µs`
- `extra_drop_vs_shutdown_when_sibling_is_mid_poll`: `drop_elapsed_ms = 13.018 – 13.890 ms`, `drop_immediate_leases = 4` on every run, `drop_cleanup_after_return_ms = 46.345 – 47.519 ms`, `shutdown_elapsed_ms = 60.450 – 60.516 ms`, `shutdown_immediate_leases = 0` on every run
- `extra_non_cancel_safe_commit_loses_items_and_leaves_torn_state`: `31.685 – 32.605 ms`
- `extra_cancel_safe_commit_preserves_invariants_on_abort`: `31.066 – 32.239 ms`

---

## Deviations from Prompt & Reversible Assumptions

1. **Standalone crate instead of existing workspace scaffolding:** Per the builder brief, created an isolated crate at `prototypes/c5_joinset_abort/` with its own `[workspace]` table and committed `Cargo.lock`, touching no files outside `prototypes/c5_joinset_abort/`.
2. **Minimal `tokio` feature flags:** Used `tokio = { version = "1", features = ["rt-multi-thread", "macros", "sync", "time"] }` instead of `"full"` to keep the dependency graph minimal (`tokio` remains the sole direct dependency, resolving to `tokio 1.54.2`). No API differences existed between the prompt's sketch and `tokio 1.54.2`.
3. **Non-vacuous synchronization and counters:** Added a 5-party `tokio::sync::Barrier` and a `LeaseTracker` struct (`active_leases`, `peak_leases`, `total_acquired`, `total_dropped`, `leases_at_failure`, `completed_siblings`) so tests prove all 5 leases were held simultaneously before task 0 failed, all 5 `Drop` destructors ran, and zero siblings completed.
4. **Owned `JoinSet` parameter & typed `RunError`:** `run_all_or_cancel(mut join_set: JoinSet<Result<u32, &'static str>>) -> Result<Vec<u32>, RunError>` consumes the `JoinSet` so callers cannot poll it after `shutdown().await`, and preserves the `tokio::task::JoinError` inside `RunError::Join(JoinError)` so the panic test directly asserts `join_err.is_panic()`.
5. **Additional tests beyond the two required tests:** Added `run_all_or_drop` and four `extra_*` tests covering drop-without-shutdown (idle siblings and mid-poll synchronous work) and non-cancel-safe vs. cancel-safe commits.
6. **Tokio LIFO-slot interaction encountered in `extra_drop_vs_shutdown_when_sibling_is_mid_poll`:** An initial implementation synchronized task 1 entering its 60ms synchronous block with task 0 via `tokio::sync::oneshot`. On `worker_threads = 2`, sending on the oneshot placed task 0 into task 1's unstealable Tokio LIFO slot right before `std::thread::sleep(60ms)` blocked that worker thread, delaying task 0 until after the 60ms sleep finished (`drop_elapsed_ms = 71.688 ms`). Replacing the oneshot with an `AtomicBool` polled via 1ms timer sleeps avoided task 1's LIFO slot and reliably reproduced the mid-poll overlap (`drop_elapsed_ms ~ 13 ms`, `drop_cleanup_after_return_ms ~ 47 ms`). This is also a real scheduler caveat for Transect: blocking a Tokio worker thread immediately after waking another task can stall the woken task in the worker's LIFO slot even when other worker threads are idle.

---

## What Could Not Be Tested / Not Tested

- **macOS / Apple Silicon timings:** All measurements here are from the remote Linux x86_64 container; rerun `cargo test --locked -- --nocapture` on macOS to collect native macOS numbers.
- **`panic = "abort"` build profile:** Tested only with the crate default `panic = "unwind"`. Under `panic = "abort"`, a panicking child terminates the process immediately without running `Drop` guards or returning `JoinError`.
- **Unbounded blocking or non-yielding CPU / C-FFI loops:** Cooperative cancellation in Tokio only takes effect when a future yields at `.await` (or returns from `poll()`). Extra Test 2 exercised a bounded 60ms synchronous step; a task stuck indefinitely in blocking FFI (e.g., an uninterruptible DuckDB call) would stall `shutdown().await` indefinitely, and `spawn_blocking` tasks also cannot be forcibly terminated once started.
- **Asynchronous cleanup (`AsyncDrop`):** Rust `Drop` is synchronous and cannot `.await`. Any rollback requiring async I/O or awaiting an async lock cannot run inside `Drop`; only synchronous RAII cleanup (atomics, `MutexGuard` unlock, `OwnedPermit` drop) was tested.
- **Outer cancellation of `run_all_or_cancel()` itself:** If `run_all_or_cancel()` is itself dropped mid-flight (e.g., inside `tokio::select!` or an outer `timeout`), Rust drops its owned `JoinSet` synchronously without awaiting `shutdown().await`, degrading to the asynchronous cleanup behavior measured in Extra Tests 1 and 2.

---

## Product-Crate Lint & Safety Audit

Checked whether the prototype required `unsafe` or anything forbidden by Transect's product crates (root `Cargo.toml` and `clippy.toml`):

- **`unsafe`:** **Not needed.** `src/lib.rs` enforces `#![forbid(unsafe_code)]`.
- **Panic-family macros (`unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `unimplemented!`), unchecked indexing/slicing, integer division/remainder, `dbg!`, `print!`/`eprint!` outside tests:** **Not needed in library code.** Verified with zero warnings/errors via:
  ```text
  cargo clippy --lib -- -D warnings -D clippy::pedantic -D clippy::unwrap_used -D clippy::expect_used -D clippy::panic -D clippy::indexing_slicing -D clippy::unreachable -D clippy::todo -D clippy::unimplemented -D clippy::print_stdout -D clippy::print_stderr -D clippy::dbg_macro -D clippy::integer_division_remainder_used
  ```
- **Assertion macros outside tests:** **Not needed in library code.** Clippy inherits the repository's root `clippy.toml` (`disallowed-macros` banning `assert*!` and `debug_assert*!`). Non-test code uses none of them; `#[cfg(test)] mod tests` lifts `clippy::disallowed_macros` with a reasoned `#[expect(clippy::disallowed_macros, reason = "test assertions verify prototype hypotheses")]`, matching the repository convention. `cargo clippy --all-targets -- -D warnings` passes with zero warnings/errors.
- **Test-only items (`#[cfg(test)]` only):** `panic!("simulated panic in task 0")` is intentionally invoked inside `required_panic_aborts_siblings_and_releases_leases` to verify `JoinError::is_panic()`, `std::thread::sleep` is intentionally used in `extra_drop_vs_shutdown_when_sibling_is_mid_poll` to simulate a mid-poll synchronous section, and `println!` prints the required `ELAPSED_MS` measurements.
