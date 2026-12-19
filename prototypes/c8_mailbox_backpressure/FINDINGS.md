# Prototype c8 Findings: Bounded Mailbox Backpressure vs. Load-Shedding

## Measurement Environment (Builder — Remote Linux)

Every number in the builder sections below was measured on the following machine:

- **Host / environment:** Remote Linux container (`devbox`)
- **OS / Kernel:** Ubuntu 24.04.5 LTS, `Linux 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64`
- **CPU:** `Intel(R) Xeon(R) CPU @ 2.30GHz`
- **Cores:** 4 cores (`4` vCPUs, 1 thread per core)
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)` (from repo root `rust-toolchain.toml`)
- **Dependencies:** `tokio 1.54.2` (`rt-multi-thread`, `macros`, `sync`, `time`; locked in `prototypes/c8_mailbox_backpressure/Cargo.lock`, 7 crates total)
- **Build / test command:** `cargo test -- --nocapture` (default unoptimized `test` profile, `#[tokio::test(flavor = "multi_thread", worker_threads = 4)]`)
- **Trials:** 20 consecutive independent `cargo test -- --nocapture` runs (**20/20 passed, 0 failed**)

---

## Hypothesis Verdicts

### 1. Unbounded Mailbox (`mpsc::unbounded_channel` — BEAM-like baseline): **HELD**

- **Claim:** Every caller enqueues without blocking, queue depth balloons in memory, and final requests suffer severe head-of-line queueing delay (~`500ms` end-to-end p99 latency for `50 * 10ms`).
- **Evidence (remote Linux container, Ubuntu 24.04.5 LTS, Intel Xeon @ 2.30GHz, 4 cores, 20 runs):**
  - `accepted_count`: `50` in 20/20 runs; `shed_count`: `0` in 20/20 runs.
  - `peak_queued_waiting`: `49` in 20/20 runs (`49` waiting in channel + `1` active in actor = all `50` in flight).
  - `accepted_p99`: `556.282ms` min / `559.561ms` median / `564.121ms` max (assertion `>= 400ms` held 20/20).
  - `max_queue_wait`: `544.987ms`..`552.840ms` (median `548.331ms`).
- **Why ~560ms instead of ~500ms:** Tokio's 1ms timer wheel rounds `sleep(10ms)` up to the next tick, plus Linux `epoll_wait` / timer slack adds ~`1.1–1.2ms` per sleep (`50 * ~11.2ms ≈ 560ms`).

### 2. Bounded Backpressure (`mpsc::channel(8)` + `tx.send(msg).await`): **HELD**

- **Claim:** Zero messages are dropped (`50/50` succeed) and peak queued mailbox depth is capped at `8` waiting + `1` active, **but** producers stall awaiting channel permits, propagating the full ~`500ms` end-to-end p99 latency upstream to callers.
- **Evidence (remote Linux container, Ubuntu 24.04.5 LTS, Intel Xeon @ 2.30GHz, 4 cores, 20 runs):**
  - `accepted_count`: `50` in 20/20 runs; `shed_count`: `0` in 20/20 runs.
  - `peak_queued_waiting`: `8` in 20/20 runs (`8` waiting in channel + `1` active in actor = `9`, strictly capped at mailbox capacity).
  - `accepted_p99`: `557.618ms` min / `560.947ms` median / `564.190ms` max (assertion `>= 400ms` held 20/20), statistically indistinguishable from `Unbounded` (median within `1.4ms`).
- **Important nuance:** While the *channel buffer* holds at most `8` messages (`+ 1` active), the other `41` `Request` structs and `oneshot` channels still live in memory inside the suspended `submit_request` futures parked on `tx.send(req).await`. Bounded `send().await` caps mailbox memory and transfers queueing pressure to callers, but total process memory only stays bounded if upstream concurrency is itself bounded or callers time out/shed.

### 3. Bounded Load-Shedding (`mpsc::channel(8)` + `tx.try_send(msg)`): **HELD**

- **Claim:** Callers exceeding active worker + `8`-slot mailbox capacity fail immediately in sub-millisecond time (`Err(OverloadError::MailboxFull)`), capping end-to-end latency for both rejected requests (`< 2ms` hypothesis, `< 10ms` test threshold) and accepted requests (~`90ms` hypothesis, `< 160ms` test threshold).
- **Evidence (remote Linux container, Ubuntu 24.04.5 LTS, Intel Xeon @ 2.30GHz, 4 cores, 20 runs):**
  - `accepted_count`: `9` in 20/20 runs (`1` dequeued during barrier wakeup + `8` buffered; assertion `8..=12` held 20/20).
  - `shed_count`: `41` in 20/20 runs (assertion `>= 38` held 20/20).
  - `peak_queued_waiting`: `8` in 20/20 runs.
  - `shed_max`: `0.001ms` min / `0.002ms` median / `0.006ms` max (`1–6 µs` — well under both the `< 2ms` hypothesis and `< 10ms` assertion, held 20/20).
  - `accepted_max` (and `accepted_p99`): `99.542ms` min / `101.000ms` median / `102.205ms` max (`9 * ~11.2ms`; assertion `< 160ms` held 20/20). `max_queue_wait` was `88.176ms`..`90.895ms`.

### 4. Stretch Mode — Bounded Reserve With Timeout (`timeout(25ms, tx.reserve()).await` + `Permit::send`): **HELD**

- **Claim:** Grants callers a brief `25ms` burst-absorption window via `tx.reserve()` + `Permit::send` (avoiding `Request`/`oneshot` construction on timeout), absorbing more requests than pure `try_send` (`load_shed.accepted_count < accepted < 50`) while bounding shed latency (`shed_max < 60ms`) and keeping accepted latency bounded.
- **Evidence (remote Linux container, Ubuntu 24.04.5 LTS, Intel Xeon @ 2.30GHz, 4 cores, 20 runs):**
  - `accepted_count`: `11` in 20/20 runs (`9` at `t ≈ 0ms` + `1` at `t ≈ 11ms` + `1` at `t ≈ 22ms`; assertions `> load_shed.accepted_count` (`11 > 9`) and `< 50` held 20/20).
  - `shed_count`: `39` in 20/20 runs.
  - `peak_queued_waiting`: `8` in 20/20 runs.
  - `shed_max`: `26.020ms` min / `26.255ms` median / `27.221ms` max (`25ms` timeout + ~`1–2ms` timer/wakeup slack; assertion `< 60ms` held 20/20).
  - `accepted_max` (and `accepted_p99`): `121.161ms` min / `122.673ms` median / `125.242ms` max (`11 * ~11.2ms`).
- **Notable observation:** `max_queue_wait` for `BoundedReserveWithTimeout` stayed at `88.087ms`..`91.180ms` (matching `BoundedLoadShed`), even though `accepted_max` was ~`122.7ms`. That is because `Request` (with `enqueued_at`) is allocated only *after* `tx.reserve()` returns a `Permit`: the 11th request spent ~`22ms` waiting for a permit, ~`90ms` in the 8-slot mailbox, and ~`11ms` in actor work (`~123ms` end-to-end), while all 39 timed-out callers allocated neither a `oneshot` nor a `Request`.
- **Cross-platform sensitivity note for macOS:** With `10ms` work and a `25ms` reserve window, the margin for absorbing the second extra request (`11` vs `10`) is `25ms - 2 * (10ms + timer_slack)`. On macOS with coarser timer coalescing, `BoundedReserveWithTimeout` may accept `10` instead of `11` (still satisfying `10 > 9` if `BoundedLoadShed` accepts `8` or `9`), or if barrier wakeup jitter allows `BoundedLoadShed` to accept `10` while `BoundedReserveWithTimeout` also accepts `10`, the strict `>` assertion could become tight.

---

## Spread Across 20 Independent Runs (Remote Linux)

All numbers measured on remote Linux container (`devbox`), Ubuntu 24.04.5 LTS, `Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 cores (`cargo test -- --nocapture`, 20/20 passed).

| Policy | Accepted (min / med / max) | Shed (min / med / max) | Accepted p50 (min / med / max) | Accepted p95 (min / med / max) | Accepted p99 (min / med / max) | Accepted Max (min / med / max) | Shed Max (min / med / max) | Peak Waiting |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `Unbounded` | 50 / 50 / 50 | 0 / 0 / 0 | 277.212 / 279.130 / 283.119ms | 533.712 / 537.127 / 541.575ms | 556.282 / 559.561 / 564.121ms | 556.282 / 559.561 / 564.121ms | `-` | 49 / 49 / 49 |
| `BoundedBackpressure` | 50 / 50 / 50 | 0 / 0 / 0 | 276.632 / 280.426 / 283.070ms | 535.333 / 538.926 / 541.645ms | 557.618 / 560.947 / 564.190ms | 557.618 / 560.947 / 564.190ms | `-` | 8 / 8 / 8 |
| `BoundedLoadShed` | 9 / 9 / 9 | 41 / 41 / 41 | 55.383 / 56.418 / 56.868ms | 99.542 / 101.000 / 102.205ms | 99.542 / 101.000 / 102.205ms | 99.542 / 101.000 / 102.205ms | 0.001 / 0.002 / 0.006ms | 8 / 8 / 8 |
| `BoundedReserveWithTimeout` | 11 / 11 / 11 | 39 / 39 / 39 | 65.491 / 67.130 / 68.627ms | 121.161 / 122.673 / 125.242ms | 121.161 / 122.673 / 125.242ms | 121.161 / 122.673 / 125.242ms | 26.020 / 26.255 / 27.221ms | 8 / 8 / 8 |

---

## Quoted Test Output (Representative Run 1 of 20, Remote Linux)

Measured on remote Linux container (`devbox`), Ubuntu 24.04.5 LTS, `Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 cores (`cargo test -- --nocapture`):

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.02s
     Running unittests src/lib.rs (target/debug/deps/c8_mailbox_backpressure-7832a1c8f8a9614a)

running 1 test

Policy                    | Accepted | Shed | Accepted p50 | Accepted p99 | Accepted Max |   Shed Max
--------------------------+----------+------+--------------+--------------+--------------+-----------
Unbounded                 |       50 |    0 |    280.621ms |    560.138ms |    560.138ms |          -
BoundedBackpressure       |       50 |    0 |    283.070ms |    562.628ms |    562.628ms |          -
BoundedLoadShed           |        9 |   41 |     55.768ms |    100.989ms |    100.989ms |    0.001ms
BoundedReserveWithTimeout |       11 |   39 |     66.120ms |    122.666ms |    122.666ms |   27.133ms

Additional observability (not in required assertions):
  Unbounded                : accepted_p95=537.683ms, max_queue_wait=548.894ms, peak_queued_waiting=49
  BoundedBackpressure      : accepted_p95=540.091ms, max_queue_wait=551.383ms, peak_queued_waiting=8
  BoundedLoadShed          : accepted_p95=100.989ms, max_queue_wait=89.557ms, peak_queued_waiting=8
  BoundedReserveWithTimeout: accepted_p95=122.666ms, max_queue_wait=89.486ms, peak_queued_waiting=8
test tests::bounded_mailbox_backpressure_vs_load_shedding_spike ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.35s

   Doc-tests c8_mailbox_backpressure

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

---

## Deviations from the Task

1. **Standalone crate instead of existing scaffolding:** Per builder preamble override, implemented as a standalone crate at `prototypes/c8_mailbox_backpressure/` with its own `[workspace]` table and `Cargo.lock`, leaving root workspace manifests, `Justfile`, `docs/`, and product crates untouched.
2. **Rejection latency carried in `OverloadError`:** Defined `OverloadError::{MailboxFull, ReserveTimeout, ActorClosed} { latency: Duration }` (with `OverloadError::latency()`) instead of a unit variant `OverloadError::MailboxFull`, so `submit_request` keeps the exact `Result<RequestOutcome, OverloadError>` signature while returning rejection latency directly.
3. **`submit_request` borrows `&PolicyHandle`:** Takes `&PolicyHandle` rather than owning `PolicyHandle` to avoid an extra `Sender::clone` inside `submit_request`; each spawned task still holds its own cloned `PolicyHandle`.
4. **Extra observability metrics:** Added `max_queue_wait`, `peak_queued_waiting`, and `actor_processed_count` to `ScenarioReport` and printed a separate observability block below the required summary table to verify mailbox depth bounds (`rx.len()`) and accounting (`accepted + shed == 50`, `actor_processed_count == accepted`). None of the task's required table columns or assertions were changed.
5. **Three-decimal millisecond formatting (`{:.3}ms`):** Used microsecond precision in millisecond units so `BoundedLoadShed` `Shed Max` (`0.001ms`..`0.006ms`) does not round down to `0.00ms`.
6. **Tokio API compatibility:** Every Tokio API referenced in the task (`mpsc::unbounded_channel`, `mpsc::channel`, `try_send`, `reserve`, `Permit::send`, `oneshot`, `Barrier`, `JoinSet`, `time::timeout`, `time::sleep`, `#[tokio::test(flavor = "multi_thread", worker_threads = 4)]`) existed as stated in `tokio 1.54.2`; no API adaptations were needed.

---

## Repository Product-Crate Rule Compatibility Findings

Although repository lint/dependency rules do not bind `prototypes/`, checking against them surfaced the following points if any of this pattern were later adapted for product crates:

- **`unsafe_code`:** Zero `unsafe` needed in prototype code (`#![forbid(unsafe_code)]` enabled in `src/lib.rs`). Note that `tokio` itself uses `unsafe` internally as a dependency.
- **`clippy.toml` inheritance (`disallowed_macros`):** Running `cargo clippy --all-targets -- -D warnings` inside `prototypes/c8_mailbox_backpressure/` automatically inherits the repository root's `clippy.toml`, which rejects `assert!` and `assert_eq!` even in `#[cfg(test)]` targets.
- **Panic / expect / stdout lints:** `run_spike_scenario` uses `.expect(...)` on `JoinSet` and `JoinHandle` results (acceptable for a benchmark driver; production code would propagate `Result`), and the benchmark test uses `println!` to display the summary table (`print_stdout`).
- **Public API lints:** Public prototype structs/enums omit `#[non_exhaustive]`, `OrderProcessorActor` omits `Debug`, and crate-level docs are omitted for brevity.
- **Dependencies:** Adds `tokio = "1"` (7 crates in `Cargo.lock`) without a decision-0005 rationale note in the root workspace.

---

## Assumptions

1. **Percentile formula:** Nearest-rank method: `idx = ceil((p / 100.0) * n) - 1`, clamped to `[0, n - 1]` on ascending-sorted `Duration`s. For `n = 50`, `p50` is the 25th sample, `p95` is the 48th, and `p99` is the 50th (`max`). For `n = 9` or `11`, `p95` and `p99` equal `max`.
2. **Real-time monotonic clock:** Used `tokio::time::Instant` without `start_paused = true` so measurements reflect real multi-thread scheduling and OS timer behavior.
3. **`enqueued_at` timestamp semantics:** In `Unbounded`, `BoundedBackpressure`, and `BoundedLoadShed`, `enqueued_at` is captured before `send`/`try_send` (so `BoundedBackpressure`'s `queue_wait` includes permit wait + mailbox wait). In `BoundedReserveWithTimeout`, `Request` and `oneshot::channel()` are constructed only after `tx.reserve()` succeeds (avoiding allocation churn on timeout), so `queue_wait` measures post-permit mailbox wait while `end_to_end` always measures total call duration from entry into `submit_request`.
4. **Peak mailbox depth sampling:** `OrderProcessorActor::run` records `rx.len()` both immediately after `recv().await` and immediately before sending the reply (end of the `10ms` work window), capturing peak waiting items while `1` request is actively executing.
5. **Sequential scenario execution:** The four policies run sequentially in one test, each with a fresh actor whose sender clones are dropped so the actor exits cleanly before the next policy starts.
6. **Debug test profile:** Benchmarked under `cargo test -- --nocapture` (default `test` profile), matching the task's verification command.

---

## What Could Not Be Tested

1. **macOS / Apple Silicon timing and scheduler behavior:** Timer coalescing and wakeup order differ on macOS/Apple Silicon; deferred to the manager section below.
2. **Actual heap RSS and allocator churn:** Queue bounding was verified via channel message counts (`rx.len()`: 49 vs 8), not process RSS or heap allocation counts for large request payloads or `oneshot` churn avoided by `tx.reserve()`.
3. **Upstream parked-caller memory under `BoundedBackpressure`:** The 41 suspended caller tasks holding `Request` + `oneshot::Sender` while awaiting `tx.send().await` were analyzed qualitatively rather than heap-profiled.
4. **Sustained overload, variable service times, and real I/O:** Only a single instantaneous 50-request barrier spike against fixed `10ms` synthetic sleeps was tested.
5. **Release-mode (`--release`) latency spread:** Only the task's `cargo test -- --nocapture` command was run.

---

## Local macOS results (manager)

*(To be filled by the manager after rerunning on macOS / Apple Silicon.)*
