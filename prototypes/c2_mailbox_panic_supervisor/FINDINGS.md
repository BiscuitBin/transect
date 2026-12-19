# Findings: Prototype c2 — Native Tokio Supervisor Preserving the Mailbox Across Panics

This is a findings-only spike on branch `prototype/c2-mailbox-panic-supervisor` under
`prototypes/c2_mailbox_panic_supervisor/`. It adopts no design and is never merged.

## Environment & Resolved Versions

All measurements and test runs in this document were collected on:

- **Machine:** Remote Linux container / KVM VM (`devbox`)
- **OS / Kernel:** `Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64 GNU/Linux` (Ubuntu 24.04)
- **CPU / Cores:** `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz`, 4 cores (1 socket × 4 cores, 1 thread/core)
- **Rust compiler:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)` (`panic="unwind"` verified via `rustc --print cfg`)
- **Cargo:** `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Resolved direct dependencies (`Cargo.lock`):**
  - `tokio` `1.54.2` (features: `macros`, `rt`, `rt-multi-thread`, `sync`, `time`; plus `test-util` in `[dev-dependencies]`)
  - `futures` `0.3.34`

## Hypothesis Verdicts

| # | Hypothesis / Claim | Verdict | Evidence |
|---|---|---|---|
| H0 | Overall: Separating `mpsc::Receiver` ownership into a Tokio supervisor and running the worker loop under `AssertUnwindSafe(...).catch_unwind()` recovers from worker panics, resets corrupted state, preserves existing `Sender` handles and pre-queued messages, and halts once restart intensity is exceeded. | **held** | All 11 unit tests pass deterministically (100/100 consecutive `cargo test --locked` runs on the remote Linux VM) across both `current_thread` and `multi_thread` runtimes. See caveats below for `panic = "unwind"`, `AssertUnwindSafe`, C FFI, and global panic hooks. |
| H1 | Existing `mpsc::Sender` handles remain connected and messages already queued behind `TriggerPanic` are processed by the restarted worker with freshly reset state (`counter == 1`). | **held** | `test_mailbox_survives_panic_and_resets_state` (`current_thread`) and both `multi_thread` variants (`live_burst` and `pre_buffered`) deliver replies `1`, `2`, then `1` after `TriggerPanic`, keep `!tx.is_closed()`, and exit with `SupervisorExit::CleanShutdown { restarts: 1 }`. |
| H2 | Restart intensity limit allows up to 3 restarts (serving normally after panics 1, 2, and 3) and drops `rx` on the 4th panic, causing subsequent sends to return `Err(SendError)` and returning `SupervisorExit::RestartLimitExceeded { restarts: 3 }`. | **held** | `test_max_restart_intensity_trips_breaker`, `test_off_by_one_serves_after_first_three_panics_and_stops_on_fourth`, and their `multi_thread` counterparts prove exact off-by-one behaviour. `test_sliding_window_expires_old_panics_deterministically` proves panics older than the sliding window expire; `test_max_count_policy_does_not_expire_over_time` proves lifetime caps do not. |

## Test Output

### Single locked run (`cargo test --locked`)

Measured on remote Linux VM (`devbox`, Linux 6.18.65 x86_64, Intel Xeon Platinum 8581C, 4 cores):

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.01s

running 11 tests
     Running unittests src/lib.rs (target/debug/deps/c2_mailbox_panic_supervisor-f16245ab6b0a699d)
test tests::test_clean_shutdown_and_sender_drop_exit_reasons ... ok
test tests::test_mailbox_survives_panic_and_resets_state ... ok
test tests::test_buffered_request_behind_fatal_panic_receives_recv_error ... ok
test tests::test_mailbox_survives_panic_and_resets_state_multi_thread_live_burst ... ok
test tests::test_max_restart_intensity_trips_breaker ... ok
test tests::test_max_count_policy_does_not_expire_over_time ... ok
test tests::test_off_by_one_serves_after_first_three_panics_and_stops_on_fourth ... ok
test tests::test_mailbox_survives_panic_and_resets_state_multi_thread_pre_buffered ... ok
test tests::test_sliding_window_expires_old_panics_deterministically ... ok
test tests::test_max_restart_intensity_trips_breaker_multi_thread ... ok
test tests::test_off_by_one_serves_after_first_three_panics_and_stops_on_fourth_multi_thread ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests c2_mailbox_panic_supervisor

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Repeated determinism check (100 consecutive runs)

Measured on remote Linux VM (`devbox`, Linux 6.18.65 x86_64, Intel Xeon Platinum 8581C, 4 cores):

- Command: `for i in $(seq 1 100); do cargo test --locked --quiet || exit 1; done`
- Result: **100/100 runs passed** (0 failures; each individual test binary finished in `0.00s`, total wall time ~10s including Cargo invocations).

### Panic hook observation (`--nocapture`)

Measured on remote Linux VM (`devbox`, Linux 6.18.65 x86_64, Intel Xeon Platinum 8581C, 4 cores):

```text
running 1 test

thread 'tests::test_mailbox_survives_panic_and_resets_state' (14301) panicked at src/lib.rs:127:21:
boom
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test tests::test_mailbox_survives_panic_and_resets_state ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out; finished in 0.00s
```

Even though `FutureExt::catch_unwind` catches the unwind and keeps the supervisor task alive,
Rust's global panic hook still executes on every caught worker panic.

### Clippy check on library target

- `cargo clippy --locked --lib`: **0 warnings** (measured on `devbox`, `0.04s`).
- `cargo clippy --locked --all-targets`: inherits the repository root's `clippy.toml`, which
  flags `assert!` / `assert_eq!` under `disallowed_macros` in the test module (`32 warnings`,
  all in `#[cfg(test)]`).

## Runtime Flavours & `current_thread` vs `multi_thread` Comparison

| Test | Tokio Runtime Flavour | Purpose |
|---|---|---|
| `test_mailbox_survives_panic_and_resets_state` | `current_thread` (default `#[tokio::test]`) | Prompt test 1: 4 synchronous `try_send`s with zero awaits between them after `Supervisor::spawn`. |
| `test_max_restart_intensity_trips_breaker` | `current_thread` | Prompt test 2: 4 `TriggerPanic` sends, awaits `tx.closed()` + `handle`, asserts `SendError`. |
| `test_off_by_one_serves_after_first_three_panics_and_stops_on_fourth` | `current_thread` | Manager's addition: proves worker serves (`1`, `2`) after each of panics 1–3 and exits only on panic 4. |
| `test_mailbox_survives_panic_and_resets_state_multi_thread_live_burst` | `multi_thread` (`worker_threads = 2`) | Same 4-command synchronous `try_send` burst after `Supervisor::spawn` on `multi_thread`. |
| `test_mailbox_survives_panic_and_resets_state_multi_thread_pre_buffered` | `multi_thread` (`worker_threads = 2`) | Buffers all 4 commands via `try_send` *before* `tokio::spawn` so pre-queued delivery is guaranteed even under parallel polling. |
| `test_max_restart_intensity_trips_breaker_multi_thread` | `multi_thread` (`worker_threads = 2`) | Prompt test 2 on `multi_thread`. |
| `test_off_by_one_serves_after_first_three_panics_and_stops_on_fourth_multi_thread` | `multi_thread` (`worker_threads = 2`) | Manager's off-by-one proof on `multi_thread`. |
| `test_clean_shutdown_and_sender_drop_exit_reasons` | `current_thread` | Verifies `CleanShutdown { restarts: 0 }` and `MailboxClosed { restarts: 0 }`. |
| `test_sliding_window_expires_old_panics_deterministically` | `current_thread` (`start_paused = true`) | Proves 3 panics expire after virtual `tokio::time::advance(window)`, allowing 3 more before tripping on the 7th. |
| `test_max_count_policy_does_not_expire_over_time` | `current_thread` (`start_paused = true`) | Proves `RestartPolicy::max_restarts(3)` still trips on panic 4 after advancing virtual time by 1 hour. |
| `test_buffered_request_behind_fatal_panic_receives_recv_error` | `current_thread` | Proves unread commands left in `rx` when panic 4 drops `rx` fail their `oneshot` callers immediately with `RecvError` instead of hanging. |

### Does the result differ between `current_thread` and `multi_thread`?

- **Pass/fail results do not differ:** every test passes deterministically on both `current_thread`
  and `multi_thread` with zero sleeps (synchronizing via oneshot replies, `tx.closed().await`,
  and `JoinHandle::await`).
- **Subtle scheduling difference in Test 1:**
  - On `current_thread`, calling `Supervisor::spawn(...)` followed by four synchronous `try_send`
    calls (zero `.await` points) guarantees the supervisor task has not been polled yet, so all
    four commands are strictly sitting in the channel buffer *before* the worker processes the
    first command.
  - On `multi_thread`, `Supervisor::spawn(...)` immediately schedules the supervisor on another
    worker thread. That thread *may* begin consuming `Inc1`, `Inc2`, and even `TriggerPanic`
    before the test thread finishes its fourth `try_send`. All assertions still hold in every
    interleaving (panic #1 does not close `rx`, and FIFO order guarantees `TriggerPanic` precedes
    `Inc3`), **but** a live post-spawn burst on `multi_thread` cannot guarantee the 4th message
    was already buffered *prior* to the panic. `test_mailbox_survives_panic_and_resets_state_multi_thread_pre_buffered`
    eliminates that ambiguity by calling `Supervisor::new` -> 4× `try_send` -> `tokio::spawn`.
- **Paused virtual clock:** Tokio restricts `start_paused = true` to `current_thread`, so the
  two virtual-time policy tests run only on `current_thread`.

## Deviations from Prompt & Manager's Additions

1. **Standalone crate override (Builder brief):** Built as a detached crate under
   `prototypes/c2_mailbox_panic_supervisor/` with an empty `[workspace]` table, its own
   `Cargo.toml`, `.gitignore`, and `Cargo.lock`, leaving the root workspace, `Justfile`, `docs/`,
   and existing crates untouched.
2. **Explicit `panic = "unwind"` profiles:** Declared `panic = "unwind"` on `[profile.dev]`
   (inherited by `[profile.test]`) and `[profile.release]` in `Cargo.toml`. Cargo accepts this
   with zero warnings.
3. **`tokio` `test-util` in `[dev-dependencies]`:** Added `tokio = { version = "1", features = ["test-util"] }`
   exclusively under `[dev-dependencies]` so sliding-window expiry could be tested deterministically
   with `start_paused = true` and `tokio::time::advance` without sleeps. Only `tokio` and `futures`
   are used anywhere in the manifest.
4. **Manager's additions (beyond the original prompt):**
   - Returned a typed `SupervisorExit` enum (`CleanShutdown { restarts }`,
     `MailboxClosed { restarts }`, `RestartLimitExceeded { restarts }`) from the supervisor's
     `JoinHandle` and asserted on it in tests.
   - Added the off-by-one proof (`test_off_by_one_serves_after_first_three_panics_and_stops_on_fourth`
     plus its `multi_thread` counterpart) verifying the supervisor stays alive and serves
     (`IncrementAndGet` -> `1`, then `2`) after panics 1, 2, and 3, and halts only on panic 4
     (closing the gap where the prompt's second test alone would pass with no supervision at all).
   - Enqueued all four commands in Test 1 with synchronous `mpsc::Sender::try_send` (no `.await`
     points between them) and waited on `tx.closed().await` / `handle.await` with zero sleeps.
   - Tested both `current_thread` and `multi_thread` flavours and documented the scheduling
     difference above.
5. **Additional constructor & safety test:** Exposed `Supervisor::new` alongside `Supervisor::spawn`
   to enable pre-buffered `multi_thread` testing, and added
   `test_buffered_request_behind_fatal_panic_receives_recv_error` to prove callers with commands
   queued behind a fatal 4th panic receive `RecvError` immediately when `rx` is dropped.
6. **Prompt API accuracy:** All APIs named in the prompt (`tokio::sync::mpsc::Receiver`,
   `tokio::sync::oneshot::Sender`, `mpsc::error::SendError`, `std::panic::AssertUnwindSafe`,
   `futures::FutureExt::catch_unwind`) matched `tokio 1.54.2` and `futures 0.3.34` without
   modification.

## Compatibility Findings Against `BiscuitBin/transect` Product Crate Rules

If this pattern were ever considered for `crates/libtransect` or `crates/transect`, note the
following interactions with the root workspace's invariants (`Cargo.toml`):

- **`unsafe_code = "forbid"`:** **Not violated.** Neither the supervisor nor `AssertUnwindSafe`
  requires any `unsafe` block.
- **`clippy::panic = "warn"` (denied in CI):** **Violated by `StatefulWorker` (`panic!("boom")`)**
  because `TriggerPanic` triggers a panic outside `#[cfg(test)]`. In production code, a real
  actor would not panic intentionally; test-only panic injection would need a trait/closure seam
  so `panic!` stays inside `#[cfg(test)]`.
- **`std::panic::AssertUnwindSafe` (logical unwind safety):** Not banned by the workspace lints
  and not `unsafe`, but it suppresses Rust's `UnwindSafe` check on `&mut mpsc::Receiver<Command>`.
  This is sound here *only* because `rx.recv().await` finishes removing the message before command
  handling begins, leaving `rx` quiescent when a panic unwinds. Any *other* mutable state borrowed
  from the supervisor across the `AssertUnwindSafe` boundary (such as a shared buffer, file, or
  connection) could be observed in a half-mutated state after unwind; all mutable actor resources
  must therefore be owned *inside* the worker future so they drop during unwind and are cleanly
  recreated on restart.
- **Hard requirement on `panic = "unwind"`:** `catch_unwind` is silently ineffective under
  `panic = "abort"`. A production crate relying on this pattern should add a compile-time guard
  (`#[cfg(not(panic = "unwind"))] compile_error!(...)`) and verify compatibility with downstream
  binaries and Python/PyO3 extension builds (`transectpy`), where unwinding across non-unwind
  `extern "C"` FFI boundaries (e.g., DuckDB C API) still aborts the process.
- **Global panic hook fires on every caught panic:** Embedded in a host application, every
  recovered worker panic will still invoke the host's panic hook (stderr backtraces, Sentry/crash
  telemetry, etc.) unless coordinated at the application level.
- **`clippy::exhaustive_enums` / `exhaustive_structs` & Decision 0005:** Public types in this
  throwaway crate omit `#[non_exhaustive]` and dependency rationale comments required in product
  crates.

## What Could Not Be Tested

- **macOS on Apple silicon:** Not available in this remote Linux container; the manager will rerun
  `cargo test --locked` repeatedly on macOS Apple silicon.
- **Behaviour under `panic = "abort"`:** Cannot be asserted inside a normal `cargo test` run
  because aborting terminates the test harness process immediately.
- **Panics inside C / DuckDB FFI or inside `Command::drop`:** Unwinding across plain `extern "C"`
  FFI aborts regardless of `catch_unwind`, and a panic inside a message's `Drop` during `rx.recv()`
  was not exercised.
- **Resource cleanup for heavyweight worker state:** `StatefulWorker` holds only a `u64` counter;
  async cleanup (e.g., flushing/closing files or network sockets) cannot run in synchronous `Drop`
  during stack unwinding, so real actors relying on async teardown would need a separate
  reconciliation step on restart.
