# Findings: Prototype c2 — Native Tokio Supervisor Preserving the Mailbox Across Panics

This is a findings-only spike on branch `prototype/c2-mailbox-panic-supervisor` under
`prototypes/c2_mailbox_panic_supervisor/`. It adopts no design and is never merged.

Epistemic labels used throughout this document:

- **(measured, remote Linux)** — directly executed and observed on the remote Linux VM described below.
- **(read)** — read from official documentation, repository files, or compiler/tooling references.
- **(reasoned)** — deduced from Rust/Tokio semantics or source inspection without a dedicated runtime measurement.

## Environment & Resolved Versions

All remote Linux measurements in this document were collected at code commit **`89f7f66`** on:

- **Machine:** Remote Linux container / KVM VM (`devbox`)
- **OS / Kernel:** `Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64 GNU/Linux` (Ubuntu 24.04)
- **CPU / Cores:** `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz`, 4 cores (1 socket × 4 cores, 1 thread/core)
- **Rust compiler:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)` (`panic="unwind"` verified via `rustc --print cfg`) **(measured, remote Linux)**
- **Cargo:** `cargo 1.99.1 (5f94df478 2026-08-27)` **(measured, remote Linux)**
- **Resolved direct dependencies (`Cargo.lock`):** **(read)**
  - `tokio` `1.54.2` (features: `macros`, `rt`, `rt-multi-thread`, `sync`, `time`; plus `test-util` in `[dev-dependencies]`)
  - `futures` `0.3.34`

*(macOS arm64 verification results are left for the manager to append.)*

## Hypothesis Verdicts

| # | Hypothesis / Claim | Verdict | Evidence & Attribution |
|---|---|---|---|
| H0 | Narrowed overall: Under `panic = "unwind"`, separating `mpsc::Receiver` ownership into a Tokio supervisor and wrapping the worker poll loop in `AssertUnwindSafe(...).catch_unwind()` recovers from worker panics, re-initializes worker-local state, keeps existing `Sender` handles (including cloned and backpressured senders) connected, and drains commands already queued in the mailbox in FIFO order—while the in-flight command that panicked is consumed and **not** replayed, its `oneshot::Sender` reply is dropped (`RecvError`), external/shared effects (an `Arc` pointee, a lock, a file) are **not** rolled back, and the supervisor halts once restart intensity is exceeded. | **held** | 18/18 unit tests pass at `89f7f66`, observed **100/100** consecutive `cargo test --locked` runs **(measured, remote Linux)**; `examples/abort_probe.rs` recovers under default `unwind` (`exit 0`) and aborts under `panic = "abort"` (`exit 134`) **(measured, remote Linux)**. |
| H1 | Existing `mpsc::Sender` handles remain connected, worker-local state (`counter`) resets to `0`, and pre-queued commands behind a panic are served in FIFO order; an in-flight panicking command drops its reply without replay. | **held** | Pre-queued survival is established on `current_thread` by `test_mailbox_survives_panic_and_resets_state` and on `multi_thread` by `test_mailbox_survives_panic_and_resets_state_multi_thread_pre_buffered` (`live_burst` alone is weak on `multi_thread` because the worker thread can race ahead of `try_send`). Multi-panic FIFO ordering is established by `test_multiple_queued_commands_across_panics_preserve_fifo_order`; cloned and capacity-1 blocked senders by `test_cloned_sender_and_blocked_producer_on_capacity_one_survive_panic`; in-flight non-replay and `RecvError` by `test_in_flight_panic_drops_reply_without_replay_and_serves_next_command` **(measured, remote Linux)**. |
| H2 | Restart intensity limit allows up to `max_restarts` (3) restarts—continuing to serve after panics 1, 2, and 3—and drops `rx` on the `(max_restarts + 1)`-th (4th) panic, returning `SupervisorExit::RestartLimitExceeded { restarts: 3 }`; a sliding window expires old panics per timestamp rather than as a fixed bucket. | **held** | Exact off-by-one boundary (serving after panics 1–3, halting on 4th) is established by `test_off_by_one_serves_after_first_three_panics_and_stops_on_fourth` (`current_thread`) and its `multi_thread` counterpart (`test_max_restart_intensity_trips_breaker` alone is weak because an uncaught 1st panic would also drop `rx`). True sliding-window expiry is established by `test_sliding_window_staggered_timestamps` (`t = 0, 9, 9, 10, 10` -> 4th restarts, 5th trips with `restarts: 4`; `test_sliding_window_expires_old_panics_deterministically` alone is weak because it also passes for a fixed 10 s bucket). Lifetime cap without expiry is established by `test_max_count_policy_does_not_expire_over_time`; `max_restarts = 0` by `test_zero_max_restarts_trips_on_first_panic` **(measured, remote Linux)**. |

### Edge case: `window = Duration::ZERO`

`test_zero_duration_window_prunes_all_prior_panics` **(measured, remote Linux)** pins down what `RestartPolicy::sliding_window(max_restarts, Duration::ZERO)` does today:

- Because `now.saturating_duration_since(oldest) >= Duration::ZERO` is tautologically `true` for every `Duration`, every prior panic timestamp is pruned on each panic, leaving `recent_panics.len() == 1`.
- With `max_restarts = 3` (or any `max_restarts >= 1`), `1 <= max_restarts` is always `true`, so 10 back-to-back panics at the exact same paused `Instant` all restart (`CleanShutdown { restarts: 10 }`) and the breaker **never trips**.
- With `max_restarts = 0`, `1 <= 0` is `false`, so the 1st panic still trips (`RestartLimitExceeded { restarts: 0 }`).
- **Assessment (reasoned):** This behaviour is **not sensible** for a restart-intensity limiter—passing `Duration::ZERO` with a positive `max_restarts` silently disables the circuit breaker and permits infinite crash-looping. If a sliding-window policy were adopted, rejecting a zero window (or requiring a non-zero duration) would avoid that footgun.

## What This Design Does NOT Recover From

Even with `AssertUnwindSafe(...).catch_unwind()`, the following failure modes terminate either the supervisor or the entire process:

1. **`panic = "abort"`** — **(measured, remote Linux)** `examples/abort_probe.rs` built with `--config 'profile.dev.panic="abort"'` aborts the entire process (`SIGABRT`, exit status `134`) on the first `TriggerPanic` without running recovery code.
2. **A panic inside a `Drop` implementation during unwinding (double panic)** — **(reasoned)** Rust immediately aborts the process if a second panic occurs while already unwinding a first panic.
3. **A panic payload whose `Drop` implementation panics** — **(reasoned)** `FutureExt::catch_unwind` returns `Err(Box<dyn Any + Send>)` into `Supervisor::run`, where `_panic_payload` is dropped *outside* `catch_unwind` at the two `Err(_panic_payload)` match arms; if dropping that boxed payload panics, it unwinds out of `Supervisor::run` and crashes the supervisor task (or aborts if already unwinding).
4. **A panicking global panic hook** — **(reasoned)** Rust invokes the global panic hook *before* stack unwinding starts; a panic inside the hook aborts the process before `catch_unwind` is ever reached.
5. **A panic crossing a non-unwinding `extern "C"` boundary** — **(reasoned)** Unwinding across a plain `extern "C"` boundary (without `-unwind`) aborts the process regardless of an enclosing `catch_unwind`.
6. **Cancellation or abort of the supervisor task itself** — **(reasoned)** Calling `JoinHandle::abort()` or dropping the `Supervisor::run()` future drops `self.rx` directly, closing the mailbox and discarding unread commands without restarting.

## Measured Output at Commit `89f7f66`

All outputs below were measured at commit **`89f7f66`** on the remote Linux VM (`devbox`, Linux 6.18.65 x86_64, Intel Xeon Platinum 8581C, 4 cores) **(measured, remote Linux)**.

### Single locked test run (`cargo test --locked`)

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.04s
     Running unittests src/lib.rs (target/debug/deps/c2_mailbox_panic_supervisor-f16245ab6b0a699d)

running 18 tests
test tests::test_dropping_all_senders_drains_queued_commands_before_mailbox_closed ... ok
test tests::test_buffered_request_behind_fatal_panic_receives_recv_error ... ok
test tests::test_clean_shutdown_and_sender_drop_exit_reasons ... ok
test tests::test_cloned_sender_and_blocked_producer_on_capacity_one_survive_panic ... ok
test tests::test_mailbox_survives_panic_and_resets_state ... ok
test tests::test_in_flight_panic_drops_reply_without_replay_and_serves_next_command ... ok
test tests::test_max_count_policy_does_not_expire_over_time ... ok
test tests::test_mailbox_survives_panic_and_resets_state_multi_thread_pre_buffered ... ok
test tests::test_mailbox_survives_panic_and_resets_state_multi_thread_live_burst ... ok
test tests::test_max_restart_intensity_trips_breaker ... ok
test tests::test_multiple_queued_commands_across_panics_preserve_fifo_order ... ok
test tests::test_off_by_one_serves_after_first_three_panics_and_stops_on_fourth ... ok
test tests::test_max_restart_intensity_trips_breaker_multi_thread ... ok
test tests::test_sliding_window_expires_old_panics_deterministically ... ok
test tests::test_sliding_window_staggered_timestamps ... ok
test tests::test_zero_duration_window_prunes_all_prior_panics ... ok
test tests::test_zero_max_restarts_trips_on_first_panic ... ok
test tests::test_off_by_one_serves_after_first_three_panics_and_stops_on_fourth_multi_thread ... ok

test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests c2_mailbox_panic_supervisor

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Repeated run observation (100 consecutive runs)

- Command: `for i in $(seq 1 100); do cargo test --locked --quiet >/dev/null 2>&1 || exit 1; done`
- Result at `89f7f66` on `devbox`: **observed 100/100 runs passed** in `7447 ms` total wall time (0 failures).

### Timeout-guard mutation check

- Temporarily mutated `self.recent_panics.len() <= self.policy.max_restarts` to `<= self.policy.max_restarts + 1` (immediately reverted before committing `89f7f66`) and ran `cargo test --locked -- --test-threads=18` on `devbox` **(measured, remote Linux)**:
- Result: **0 hangs; 10 affected tests failed in `5.01s`** with explicit timeout panics (`timed out after 5s waiting for tx.closed() ...`), including all 4 `start_paused = true` tests (where Tokio auto-advanced the paused clock immediately to trigger `Elapsed` once no runnable tasks remained).

### `panic = "unwind"` vs `panic = "abort"` probe (`examples/abort_probe.rs`)

Measured at commit **`89f7f66`** on `devbox` **(measured, remote Linux)**:

1. Default unwind (`cargo run --locked --example abort_probe`):

```text
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.01s
     Running `target/debug/examples/abort_probe`

thread 'main' (20250) panicked at src/lib.rs:136:21:
boom
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
reply after TriggerPanic: 1
supervisor exit: CleanShutdown { restarts: 1 }
exit_status=0
```

2. Abort override (`cargo run --locked --example abort_probe --config 'profile.dev.panic="abort"'`):

```text
   Compiling futures-sink v0.3.34
   Compiling futures-core v0.3.34
   Compiling pin-project-lite v0.2.19
   Compiling futures-task v0.3.34
   Compiling futures-io v0.3.34
   Compiling memchr v2.8.4
   Compiling futures-channel v0.3.34
   Compiling slab v0.4.12
   Compiling tokio v1.54.2
   Compiling futures-util v0.3.34
   Compiling futures-executor v0.3.34
   Compiling futures v0.3.34
   Compiling c2_mailbox_panic_supervisor v0.1.0 (/home/antigravity/BiscuitBin/transect/prototypes/c2_mailbox_panic_supervisor)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.10s
     Running `target/debug/examples/abort_probe`

thread 'main' (20257) panicked at src/lib.rs:136:21:
boom
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
/bin/bash: line 1: 20257 Aborted                 cargo run --locked --example abort_probe --config 'profile.dev.panic="abort"'
exit_status=134
```

### Panic hook observation (`--nocapture`)

Measured at commit **`89f7f66`** on `devbox` **(measured, remote Linux)**:

```text
running 1 test

thread 'tests::test_mailbox_survives_panic_and_resets_state' (20506) panicked at src/lib.rs:136:21:
boom
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test tests::test_mailbox_survives_panic_and_resets_state ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 17 filtered out; finished in 0.00s
```

`FutureExt::catch_unwind` catches stack unwinding inside the task, but Rust's global panic hook still runs on every caught worker panic **(measured, remote Linux)**.

### Clippy check at `89f7f66`

Measured on `devbox` **(measured, remote Linux)**:

- `cargo clippy --locked --lib`: **0 warnings** (`0.05s`).
- `cargo clippy --locked --examples`: **0 warnings** (`0.01s`).
- `cargo clippy --locked --all-targets`: inherits the repository root's `clippy.toml` (`disallowed_macros`), producing **66 warnings** in `#[cfg(test)]` (`assert!` / `assert_eq!`).

## Runtime Flavours & `current_thread` vs `multi_thread` Comparison

Of the **18** unit tests, **14 run on `current_thread`** (10 on real time, 4 on `start_paused = true`) and **4 run on `multi_thread`** (`worker_threads = 2`):

| Test | Tokio Runtime Flavour | Proof Strength & Role |
|---|---|---|
| `test_mailbox_survives_panic_and_resets_state` | `current_thread` | Prompt test 1 (strong on `current_thread`: 4 synchronous `try_send`s run before the spawned supervisor is polled). |
| `test_max_restart_intensity_trips_breaker` | `current_thread` | Prompt test 2 (**weak alone**: would also pass with no supervision at all because an uncaught 1st panic drops `rx`). |
| `test_off_by_one_serves_after_first_three_panics_and_stops_on_fourth` | `current_thread` | **Actual off-by-one proof** on `current_thread`: worker serves `1`, `2` after panics 1–3 and trips on panic 4. |
| `test_mailbox_survives_panic_and_resets_state_multi_thread_live_burst` | `multi_thread` (`worker_threads = 2`) | Live post-spawn `try_send` burst (**weak alone** for pre-queued survival on `multi_thread` because the worker thread can race ahead of `try_send`). |
| `test_mailbox_survives_panic_and_resets_state_multi_thread_pre_buffered` | `multi_thread` (`worker_threads = 2`) | **Actual pre-queued survival proof** on `multi_thread`: buffers all 4 commands via `Supervisor::new` before `tokio::spawn`. |
| `test_max_restart_intensity_trips_breaker_multi_thread` | `multi_thread` (`worker_threads = 2`) | Prompt test 2 on `multi_thread` (**weak alone**, same caveat as `current_thread` counterpart). |
| `test_off_by_one_serves_after_first_three_panics_and_stops_on_fourth_multi_thread` | `multi_thread` (`worker_threads = 2`) | **Actual off-by-one proof** on `multi_thread`. |
| `test_clean_shutdown_and_sender_drop_exit_reasons` | `current_thread` | Verifies `CleanShutdown { restarts: 0 }` and `MailboxClosed { restarts: 0 }`. |
| `test_buffered_request_behind_fatal_panic_receives_recv_error` | `current_thread` | Proves unread trailing request is already cancelled (`try_recv() == Err(TryRecvError::Closed)`) once `handle` returns. |
| `test_in_flight_panic_drops_reply_without_replay_and_serves_next_command` | `current_thread` | **Actual in-flight proof**: `#[cfg(test)] PanicInFlight` yields `RecvError`, `attempts == 1` (not replayed, external effect not rolled back), `restarts == 1`, next command gets `1`. |
| `test_multiple_queued_commands_across_panics_preserve_fifo_order` | `current_thread` | Proves multi-panic FIFO ordering: `Inc, Panic, Inc, Inc, Panic, Inc -> 1 \| 1, 2 \| 1` with `restarts == 2`. |
| `test_cloned_sender_and_blocked_producer_on_capacity_one_survive_panic` | `current_thread` | Proves a cloned `Sender` and a producer verified `Poll::Pending` in `send().await` on a capacity-1 mailbox survive a panic. |
| `test_dropping_all_senders_drains_queued_commands_before_mailbox_closed` | `current_thread` | Proves dropping all `Sender`s drains remaining queued commands (both without and across a panic) before `MailboxClosed`. |
| `test_zero_max_restarts_trips_on_first_panic` | `current_thread` | Proves `RestartPolicy::max_restarts(0)` trips immediately on the 1st panic (`RestartLimitExceeded { restarts: 0 }`). |
| `test_sliding_window_expires_old_panics_deterministically` | `current_thread` (`start_paused = true`) | **Weak alone** for sliding vs fixed-bucket window (all old panics are at `t = 0`). |
| `test_sliding_window_staggered_timestamps` | `current_thread` (`start_paused = true`) | **Actual sliding-window proof**: panics at `t = 0, 9, 9, 10, 10` (window 10 s, max 3) -> 4th restarts, 5th trips (`restarts: 4`). |
| `test_max_count_policy_does_not_expire_over_time` | `current_thread` (`start_paused = true`) | Proves `RestartPolicy::max_restarts(3)` does not expire across 2 h, 24 h, and 7 d virtual advances. |
| `test_zero_duration_window_prunes_all_prior_panics` | `current_thread` (`start_paused = true`) | Pins down current `Duration::ZERO` window behaviour (infinite restarts for `max_restarts >= 1`, immediate trip for `max_restarts == 0`). |

### Does the result differ between `current_thread` and `multi_thread`?

- **Pass/fail outcomes on the 4 scenarios tested under both flavours do not differ** **(measured, remote Linux)**: all 4 `multi_thread` tests and their `current_thread` counterparts passed in all 100/100 observed runs with zero sleeps.
- **Scheduling difference in Test 1 (reasoned):** On `current_thread`, `Supervisor::spawn(...)` followed by four synchronous `try_send` calls guarantees the supervisor is not polled until the first `.await`, so all four commands are queued before the first poll. On `multi_thread`, `Supervisor::spawn(...)` immediately schedules the supervisor on a second worker thread, which may begin draining before the 4th `try_send` finishes; assertions still pass in every interleaving, while `test_mailbox_survives_panic_and_resets_state_multi_thread_pre_buffered` proves pre-queued survival regardless of thread scheduling.
- **Paused virtual clock (read / measured):** Tokio supports `start_paused = true` only on `current_thread`, so the 4 virtual-time tests run on `current_thread`.

## Deviations from Prompt & Additions

1. **Standalone crate override (Builder brief):** Built as a detached crate at `prototypes/c2_mailbox_panic_supervisor/` with an empty `[workspace]` table, its own `Cargo.toml`, `.gitignore`, and `Cargo.lock`, leaving the root workspace, `Justfile`, `docs/`, and existing crates untouched.
2. **Cargo `panic` profile setting (read: Cargo Book, Profiles reference):** `Cargo.toml` declares `panic = "unwind"` on `[profile.dev]` and `[profile.release]`. Per the Cargo profiles reference, Cargo **ignores** the `panic` profile setting when building test targets and always compiles tests with unwind; those profile entries therefore govern non-test binaries and examples (such as `examples/abort_probe.rs`), not `cargo test`.
3. **`tokio` `test-util` in `[dev-dependencies]`:** Added `tokio = { version = "1", features = ["test-util"] }` exclusively under `[dev-dependencies]` for `start_paused = true` and `tokio::time::advance`. No crate other than `tokio` and `futures` is referenced anywhere in `Cargo.toml`.
4. **Manager's additions (initial brief + Review Round 1):**
   - Returned typed `SupervisorExit` (`CleanShutdown { restarts }`, `MailboxClosed { restarts }`, `RestartLimitExceeded { restarts }`) from `Supervisor::run` / `JoinHandle`.
   - Added off-by-one proof (`test_off_by_one_serves_after_first_three_panics_and_stops_on_fourth` + `multi_thread` variant).
   - Used synchronous `mpsc::Sender::try_send` in Test 1 with zero `.await` points between the 4 commands, synchronized termination on `tx.closed().await` / `handle.await`, and wrapped every potentially blocking test `.await` in `tokio::time::timeout(5 s, ...)` so a broken supervisor fails instead of hanging.
   - Added `#[cfg(test)]`-only `Command::PanicInFlight` (leaving the 3 public `Command` variants unchanged) to test in-flight panic behaviour without replay.
   - Added staggered sliding-window (`t = 0, 9, 9, 10, 10`), extended multi-day max-count, `Duration::ZERO` window, multi-panic FIFO, cloned/capacity-1 blocked sender, sender-drop drain, `max_restarts = 0`, trailing-request `try_recv()`, and `examples/abort_probe.rs` probes.
5. **Prompt API accuracy (read / measured):** All APIs named in the prompt (`tokio::sync::mpsc::Receiver`, `tokio::sync::oneshot::Sender`, `mpsc::error::SendError`, `std::panic::AssertUnwindSafe`, `futures::FutureExt::catch_unwind`) matched `tokio 1.54.2` and `futures 0.3.34` as written.

## Notes Against `BiscuitBin/transect` Product Crate Rules

*(Observations only; this repository's product design is undecided and nothing below prescribes a design.)*

- **`unsafe_code = "forbid"` (read: root `Cargo.toml`):** Not triggered. Neither `Supervisor` nor `AssertUnwindSafe` uses `unsafe`.
- **`clippy::panic = "warn"` (read: root `Cargo.toml`):** Triggered by `StatefulWorker`'s `Command::TriggerPanic` (`panic!("boom")`) outside `#[cfg(test)]`. In a crate that forbids `panic!` outside tests, keeping test panic injection behind a `#[cfg(test)]`-only seam (such as a test-only variant, trait, or closure) is one possible way to keep `panic!` out of non-test code **(reasoned)**.
- **`std::panic::AssertUnwindSafe` (reasoned):** Not banned by the root lint table and not `unsafe`, but it disables Rust's static `UnwindSafe` check on `&mut mpsc::Receiver<Command>`. Here `rx.recv().await` finishes removing the message before command handling runs, leaving `rx` quiescent when user code panics. If any additional mutable state were borrowed from outside the `AssertUnwindSafe` boundary, a panic mid-mutation could expose partially updated state on restart; owning mutable worker resources inside the restarted future (or explicitly resetting/reconciling them on restart) is one option to avoid observing torn state.
- **Dependence on `panic = "unwind"` (measured, remote Linux; reasoned):** `catch_unwind` is silently ineffective when compiled with `panic = "abort"`. A crate relying on `catch_unwind` could optionally guard against misconfiguration with a compile-time `#[cfg(not(panic = "unwind"))] compile_error!(...)` check, while noting that unwinding across any non-unwinding `extern "C"` boundary still aborts the process even under `panic = "unwind"`.
- **Global panic hook (measured, remote Linux):** Every caught worker panic still runs the process-wide panic hook (emitting stderr/backtrace output or triggering host crash hooks).
- **Other root workspace lints (read: root `Cargo.toml`):** This throwaway crate omits `#[non_exhaustive]` (`clippy::exhaustive_enums` / `exhaustive_structs`) and Decision 0005 dependency rationale notes.

## What Could Not Be Tested Here

- **macOS on Apple silicon:** Not available in this remote Linux container; left to the manager to rerun `cargo test --locked` and both `abort_probe` invocations on macOS arm64.
- **Panics across an `extern "C"` boundary, double panics in `Drop`, panicking panic payloads, or panicking panic hooks:** Reasoned from Rust language semantics rather than probed at runtime.
- **Async resource teardown on unwind:** `StatefulWorker` holds only a `u64` counter; synchronous `Drop` during unwind cannot `.await` async cleanup for heavier resources, so any async teardown/reconciliation behaviour remains untested.
