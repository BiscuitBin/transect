# Prototype c8 Findings: Bounded Mailbox Backpressure vs. Load-Shedding

## Summary (manager)

Written by the manager (Claude) after rereading the code, rerunning every test on
macOS and recomputing the builder's remote figures from its committed logs. The
builder's own sections follow unchanged; the manager's macOS results and checks
are at the end, under "Local macOS results (manager)".

Labels: *measured (remote Linux)* is the builder's 4-vCPU Xeon container;
*measured (local macOS)* is the manager's Apple M5 Pro. Ranges are minimum to
maximum over the runs named.

| Hypothesis | The prompt's assertions | The hypothesis as worded | What decided it |
| :--- | :--- | :--- | :--- |
| 1. Unbounded mailbox | **Held** on both platforms | **Partly** | Every caller enqueued in under 0.04 ms and the mailbox queued the other 49 behind the one in service. The "about 500 ms" tail was 556 to 565 ms *measured (remote Linux)* and 611 to 724 ms *measured (local macOS)*, with one 820 ms outlier. |
| 2. Bounded backpressure, `send().await` | **Held** on both platforms | **Partly** | 50 of 50 delivered and the tail equalled the unbounded one, as claimed. The mailbox never held more than 8. But "peak queued memory strictly capped at 8 + 1" is **false for live messages**: 50 `Request`s were alive at once in every run on both platforms, because each stalled sender holds the message it built. |
| 3. Bounded load-shedding, `try_send` | **Held** on both platforms | **Partly** | 9 accepted and 41 shed in every run; rejections took at most 0.058 ms. The "about 90 ms" accepted tail was 98.5 to 102.2 ms *measured (remote Linux)* and 104 to 137 ms *measured (local macOS)*. "Preventing cascading upstream timeouts" was only derived from recorded latencies, never run against a real caller deadline. |
| 4. Stretch: `timeout(25 ms, reserve())` | **Held** on both platforms | **Held**, narrowly on macOS | Accepted 11 against 9, built no message for a caller it shed, and a sweep of the window (25, 55, 105, 1000 ms) raised the accepted count each time. On macOS the 11th admission lands at 22.1 to 27.4 ms, around the 25 ms window itself, and one run of 137 accepted 10. |

What the spike found beyond the prompt:

- **`send().await` bounds the mailbox, not the messages.** Peak live `Request`s:
  50 under `Unbounded`, 50 under `BoundedBackpressure`, 10 to 13 under
  `BoundedLoadShed`, 9 under the reserve mode. *Measured (remote Linux and local
  macOS)*, every run.
- **Reserve, then build the message.** `reserve()` with a window long enough
  that nothing is shed (1000 ms) delivered 50 of 50 with the same tail latency
  as `send().await` while never holding more than 9 live `Request`s. *Measured
  (remote Linux and local macOS)*, every run.
- **The gate test cannot tell hypothesis 1 from hypothesis 2.** The medians of
  its two rows differ by under 8 ms on a figure of 560 to 700 ms. Only the
  supplementary admission-wait measurement separates them: under 0.04 ms
  against 457 to 534 ms.
- **`sleep(10 ms)` is not 10 ms.** Mean per message: 11.2 ms *measured (remote
  Linux)*; 12.6 ms *measured (local macOS)* in one session and about 13.8 ms
  (*derived*: 690 ms / 50) in a session about 20 minutes earlier on the same
  Mac. Every latency figure in the hypotheses is off by that factor.
- **The prototype needed no `unsafe`** and nothing beyond first-party `tokio`.
  It does use what the product crates forbid: assertion macros (clippy with the
  repository's root `clippy.toml` rejects 76 of them, *measured (local macOS)*),
  and `expect`, integer division and `println!` (*read* from `AGENTS.md`).

Every test passed in every run: 47 of 47 runs *(remote Linux, counted in the
builder's logs; 27 of them with the two supplementary tests)* and 73 of 73 runs
*(local macOS; 32 of them with the two supplementary tests)*.

---

## Measurement Environment (Builder — Remote Linux)

Every number in the builder sections below was measured on the following machine:

- **Host / environment:** Remote Linux container (`devbox`)
- **OS / Kernel:** Ubuntu 24.04.5 LTS, `Linux 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64`
- **CPU:** `Intel(R) Xeon(R) CPU @ 2.30GHz`
- **Cores:** 4 cores (`4` vCPUs, 1 thread per core)
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)` (from repo root `rust-toolchain.toml`)
- **Dependencies:** `tokio 1.54.2` (`rt-multi-thread`, `macros`, `sync`, `time`; locked in `prototypes/c8_mailbox_backpressure/Cargo.lock`, 7 crates total)
- **Build / test commands:**
  - `cargo test -- --nocapture` (default parallel test execution, 3 tests: 1 unchanged gate test + 2 supplementary R1–R8 tests): **15/15 runs passed, 0 failed**
  - `cargo test -- --nocapture --test-threads=1` (serialized execution for uncontended timing & non-interleaved transcripts): **12/12 runs passed, 0 failed**
  - *(Baseline commit `a086075` gate test alone also passed 20/20 runs.)*

---

## Hypothesis Verdicts

Under the nearest-rank percentile definition used here, **p99 equals the maximum at 50 samples**, and **both p95 and p99 equal the maximum at 9 or 11 samples**.

### 1. Unbounded Mailbox (`mpsc::unbounded_channel` — BEAM-like baseline)

- **Prompt's assertions (`accepted == 50`, `shed == 0`, `accepted_p99 >= 400ms`):** **HELD** (15/15 parallel, 12/12 serial).
- **Hypothesis as worded ("enqueues instantaneously without blocking", "queue depth balloons in memory", "~`500ms` end-to-end p99 latency"):** **PARTLY**.
  - Non-blocking enqueue and unbounded queue growth held (R1 `max_admission_wait`: `0.004..0.013ms` serial, `0.006..0.039ms` parallel; R2 sampled `peak_queued_waiting = 49` and `peak_alive = 50` in 27/27 runs).
  - The `~500ms` p99 figure did **not** match the measured figure: `accepted_p99` (= `accepted_max` at `n = 50`) was **`555.938..565.044ms`** (median `559.914ms`, serial) and **`557.273..563.127ms`** (median `558.245ms`, parallel), because measured actor `sleep(10ms)` service time averaged `11.200ms` serial / `11.161ms` parallel (`10.191..13.379ms` across runs; R6).

### 2. Bounded Backpressure (`mpsc::channel(8)` + `tx.send(msg).await`)

- **Prompt's assertions (`accepted == 50`, `shed == 0`, `accepted_p99 >= 400ms`):** **HELD** (15/15 parallel, 12/12 serial). Note that the gate test's assertions alone do not distinguish `BoundedBackpressure` from `Unbounded` (the difference of gate `accepted_p99` medians is only `+1.282ms` serial: `561.196ms` vs `559.914ms`, and `+0.647ms` parallel: `558.892ms` vs `558.245ms`); supplementary tests R1 and R2 separate them.
- **Hypothesis as worded ("50/50 succeed", "peak queued memory is strictly capped at 8 waiting + 1 active", "producers stall awaiting channel permits, propagating the full ~`500ms` end-to-end p99 latency"):** **PARTLY**.
  - Zero drops (`50/50`), producer permit stalling (R1 `max_admission_wait`: `457.680..464.656ms` serial, `456.974..464.473ms` parallel), and bounded channel capacity (`Sender::max_capacity() == 8`, sampled `peak_queued_waiting = 8`, post-admission `max_mailbox_residence = 90.532..91.663ms` serial) all held.
  - Two parts of the wording did **not** hold as stated:
    1. Measured `accepted_p99` (= `accepted_max` at `n = 50`) was **`559.101..563.194ms`** (median `561.196ms`, serial) and **`555.732..563.935ms`** (median `558.892ms`, parallel) rather than `~500ms` (due to `11.191ms` median mean service time; R6).
    2. **Live-message memory is NOT capped at `8 + 1`:** R2 measured `peak_alive = 50` in 27/27 runs (`constructed = 50`). While the *mailbox* holds at most `8` waiting (`+ 1` active), the other `41` blocked producers each retain a constructed `Request` (plus `oneshot::Sender`) inside `tx.send(req).await`. By contrast, R4 shows that construct-after-permit backpressure (`Reserve(1000ms)`) delivers `50/50` requests while capping `peak_alive` at **`9`** in 27/27 runs.

### 3. Bounded Load-Shedding (`mpsc::channel(8)` + `tx.try_send(msg)`)

- **Prompt's assertions (`accepted in 8..=12`, `shed >= 38`, `shed_max < 10ms`, `accepted_max < 160ms`):** **HELD** (15/15 parallel, 12/12 serial).
- **Hypothesis as worded ("fail immediately in sub-millisecond time (`Err(Overloaded)`)", "rejected < `2ms`", "accepted ~`90ms`", "preventing cascading upstream timeouts"):** **PARTLY**.
  - Immediate fail-fast rejection held both inside `submit_request` (`shed_max = 0.003..0.023ms` gate serial; `0.001..0.034ms` gate parallel) and measured outside `submit_request(...).await` (R8 `caller_observed_rejected_max = 0.004..0.042ms` serial, `0.003..0.026ms` parallel — well under `< 2ms`), with 100% `MailboxFull` errors and `0` `ActorClosed` (R3). All 50 callers constructed a `Request` and all 41 shed callers immediately dropped theirs (`constructed = 50`, `shed_dropped = 41`, `peak_alive = 10..12`; R2).
  - Two parts of the wording held only partly or by derivation:
    1. Measured `accepted_p99` (= `accepted_p95` = `accepted_max` at `n = 9`) was **`99.608..101.950ms`** (median `100.732ms`, serial) and **`98.503..101.463ms`** (median `100.359ms`, parallel) rather than `~90ms` (due to `~11.19ms` mean service time × `9` accepted; R6).
    2. "Preventing cascading upstream timeouts" was not tested with real upstream timeout cancellation; R7 narrows this to a **derived** count from recorded latencies showing `0/50` callers exceeded `200ms` under `BoundedLoadShed` versus `32–33/50` under `Unbounded` and `BoundedBackpressure`.

### 4. Stretch Mode — Bounded Reserve With Timeout (`timeout(25ms, tx.reserve()).await` + `Permit::send`)

- **Prompt's assertions (`accepted > load_shed.accepted`, `accepted < 50`, `shed_max < 60ms`):** **HELD** (15/15 parallel, 12/12 serial).
- **Claim as worded ("brief `25ms` burst-absorption window before shedding via `Permit::send`, avoiding message construction/drop churn on timeout", "absorbs a tunable slice of the burst without unbounded tail latency"):** **HELD**.
  - R1 confirms accepted admission wait stayed at `21.613..22.748ms` serial (`21.690..22.817ms` parallel) and every rejected caller waited at least the `25ms` timeout (`min_rejected_admission_wait = 25.757..26.840ms` serial, `25.362..26.754ms` parallel).
  - R2 confirms zero message construction churn on timeout: `constructed = 11 == accepted_count`, `shed_dropped = 0`, `peak_alive = 9` in 27/27 runs.
  - R3 confirms 100% `ReserveTimeout` (`39/39`) and `0` `ActorClosed`.
  - R4 confirms tunability and bounded accepted latency across `25ms`, `55ms`, `105ms`, and `1000ms` windows (`accepted` rises `11 -> 13..14 -> 18 -> 50`, every `accepted_max < window + 160ms`, every shedding window rejects at `>= window`, and `peak_alive == 9` at every window including `1000ms`).
  - R7 (derived) shows `0/50` callers exceeded `200ms` at the `25ms` window, and R8 confirms outer `caller_observed_rejected_max = 26.022..27.215ms` serial (`25.834..27.269ms` parallel).

---

## Spread Across Repeated Runs (Remote Linux)

All numbers in the tables below were measured on remote Linux container (`devbox`), Ubuntu 24.04.5 LTS, `Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 cores (`rustc 1.99.1`, `tokio 1.54.2`).

Note on percentiles: under nearest-rank, **`p99 == max` at `n = 50`**, and **`p95 == p99 == max` at `n = 9` or `n = 11`**.
Note on `queue_wait`: **`max_queue_wait` includes permit wait under `BoundedBackpressure`** (because `Request` is constructed before `tx.send(req).await`) and **excludes permit wait under `BoundedReserveWithTimeout`** (because `Request` is constructed after `tx.reserve()` grants a permit). Post-admission mailbox residence (`dequeued_at - admitted_at`) isolates mailbox wait alone.

### Gate Test Spread (`bounded_mailbox_backpressure_vs_load_shedding_spike`)

#### 12 Serial Runs (`cargo test -- --nocapture --test-threads=1`, 12/12 passed)

| Policy | Accepted (min/max) | Shed (min/max) | Accepted p50 (min / med / max) | Accepted p99 = Max (min / med / max) | Shed Max (min / med / max) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `Unbounded` | 50 / 50 | 0 / 0 | 276.469 / 279.787 / 282.760ms | 555.938 / 559.914 / 565.044ms | `-` |
| `BoundedBackpressure` | 50 / 50 | 0 / 0 | 278.788 / 281.394 / 283.302ms | 559.101 / 561.196 / 563.194ms | `-` |
| `BoundedLoadShed` | 9 / 9 | 41 / 41 | 54.652 / 55.550 / 57.143ms | 99.608 / 100.732 / 101.950ms | 0.003 / 0.006 / 0.023ms |
| `BoundedReserveWithTimeout` | 11 / 11 | 39 / 39 | 66.164 / 67.473 / 68.492ms | 122.544 / 123.482 / 124.946ms | 25.985 / 26.211 / 27.278ms |

*Difference of gate `accepted_p99` medians (`BoundedBackpressure - Unbounded`): `+1.282ms` serial.*

#### 15 Parallel Runs (`cargo test -- --nocapture`, 15/15 passed)

| Policy | Accepted (min/max) | Shed (min/max) | Accepted p50 (min / med / max) | Accepted p99 = Max (min / med / max) | Shed Max (min / med / max) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `Unbounded` | 50 / 50 | 0 / 0 | 277.364 / 278.808 / 281.482ms | 557.273 / 558.245 / 563.127ms | `-` |
| `BoundedBackpressure` | 50 / 50 | 0 / 0 | 277.516 / 279.495 / 283.535ms | 555.732 / 558.892 / 563.935ms | `-` |
| `BoundedLoadShed` | 9 / 9 | 41 / 41 | 54.310 / 55.546 / 56.788ms | 98.503 / 100.359 / 101.463ms | 0.001 / 0.004 / 0.034ms |
| `BoundedReserveWithTimeout` | 11 / 11 | 39 / 39 | 65.274 / 66.916 / 67.973ms | 120.484 / 122.362 / 124.211ms | 25.837 / 26.040 / 27.210ms |

*Difference of gate `accepted_p99` medians (`BoundedBackpressure - Unbounded`): `+0.647ms` parallel.*

---

### R1, R2, R3, R6, R7, R8 Spread (12 Serial Runs / 15 Parallel Runs, Remote Linux)

#### R1: Admission Wait vs `queue_wait` vs Post-Admission Mailbox Residence (12 Serial Runs)

*(Reminder: `max_queue_wait` includes permit wait under `BoundedBackpressure` and excludes permit wait under `BoundedReserveWithTimeout`.)*

| Policy | Max Admit Wait (min / med / max) | Accepted Admit Max (min / med / max) | Rejected Admit Min (min / med / max) | `max_queue_wait` (min / med / max) | Post-Admission Mailbox Residence Max (min / med / max) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `Unbounded` | 0.004 / 0.007 / 0.013ms | 0.004 / 0.007 / 0.013ms | `-` | 543.293 / 549.119 / 550.674ms | 543.293 / 549.118 / 550.673ms |
| `BoundedBackpressure` | 457.680 / 460.606 / 464.656ms | 457.680 / 460.606 / 464.656ms | `-` | 548.096 / 549.989 / 553.837ms *(incl. permit wait)* | 90.532 / 90.801 / 91.663ms |
| `BoundedLoadShed` | 0.004 / 0.005 / 0.036ms | 0.004 / 0.005 / 0.036ms | 0.000 / 0.000 / 0.000ms | 88.241 / 89.451 / 90.605ms | 88.240 / 89.451 / 90.604ms |
| `BoundedReserveWithTimeout` | 26.022 / 26.198 / 27.215ms | 21.613 / 22.623 / 22.748ms | 25.757 / 25.881 / 26.840ms | 88.072 / 89.711 / 90.865ms *(excl. permit wait)* | 88.072 / 89.713 / 90.865ms |

*(15 parallel runs showed the same separation: `Unbounded` max admit `0.006..0.039ms`, `BoundedBackpressure` `456.974..464.473ms`, `BoundedLoadShed` `0.004..0.012ms`, `BoundedReserveWithTimeout` accepted admit max `21.690..22.817ms` and rejected admit min `25.362..26.754ms`.)*

#### R2 & R3: Live `Request` Counts, Sampled Mailbox Depth, `max_capacity()`, and Error Kinds (12 Serial + 15 Parallel Runs)

| Policy | Constructed | Shed Dropped | Peak Alive (serial / parallel) | Sampled Peak Waiting | `max_capacity()` | `MailboxFull` | `ReserveTimeout` | `ActorClosed` |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `Unbounded` | 50 | 0 | 50 / 50 | 49 | `None` | 0 | 0 | 0 |
| `BoundedBackpressure` | 50 | 0 | 50 / 50 | 8 | `Some(8)` | 0 | 0 | 0 |
| `BoundedLoadShed` | 50 | 41 | 10–12 (med 11) / 11–12 (med 11) | 8 | `Some(8)` | 41 | 0 | 0 |
| `BoundedReserveWithTimeout` | 11 | 0 | 9 / 9 | 8 | `Some(8)` | 0 | 39 | 0 |

*Every scenario ended with `alive_at_end == 0` in 27/27 runs.*

#### R4: Tunable Reserve Windows vs `BoundedBackpressure` (12 Serial Runs / 15 Parallel Runs)

| Mode / Window | Accepted (serial / parallel) | Shed (serial / parallel) | Accepted Max (serial min / med / max) | Shed Max (serial min / med / max) | Peak Live | Constructed | Max Admit (serial med) |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `Reserve(25ms)` | 11 / 11 | 39 / 39 | 121.391 / 123.731 / 124.733ms | 25.810 / 25.995 / 27.235ms | 9 | 11 | 25.995ms |
| `Reserve(55ms)` | 13–14 (med 14) / 14 | 36–37 / 36 | 146.187 / 155.669 / 158.004ms | 55.922 / 56.471 / 57.340ms | 9 | 13–14 | 56.471ms |
| `Reserve(105ms)` | 18 / 18 | 32 / 32 | 200.826 / 202.637 / 204.315ms | 105.962 / 106.404 / 106.963ms | 9 | 18 | 106.404ms |
| `Reserve(1000ms)` | 50 / 50 | 0 / 0 | 558.672 / 561.540 / 564.847ms | `-` | **9** | 50 | 460.502ms |
| `BoundedBackpressure` | 50 / 50 | 0 / 0 | 558.915 / 562.621 / 564.936ms | `-` | **50** | 50 | 460.830ms |

*In all 27 runs (12 serial + 15 parallel), accepted count rose strictly across `25ms < 55ms < 105ms < 1000ms`, `accepted_max < window + 160ms` held for every window, every shedding rejection waited `>= window`, and `Reserve(1000ms)` kept `peak_alive == 9` versus `BoundedBackpressure`'s `peak_alive == 50`.*

#### R5: Measured Barrier Spread & Admission/Dequeue Timeline (12 Serial Runs)

- **Barrier `entry_spread` across the 50 callers on 4 workers:**
  - `Unbounded`: `0.076..0.228ms` (median `0.093ms`; parallel max `0.789ms`)
  - `BoundedBackpressure`: `0.104..0.200ms` (median `0.143ms`; parallel max `0.291ms`)
  - `BoundedLoadShed`: `0.164..0.233ms` (median `0.181ms`; parallel max `0.465ms`)
  - `BoundedReserveWithTimeout`: `0.144..0.303ms` (median `0.174ms`; parallel max `0.397ms`)
- **Confirmation of the `BoundedLoadShed` (9 accepted) mechanism:** In **12/12 serial runs**, the actor dequeued request #1 (`deq[0] = 0.011..0.014ms` in runs 1–3) *before* the 9th accepted caller completed `try_send` (`admit[8] <= 0.111ms` across all 12 runs), while the 2nd dequeue never occurred before `10.331ms`. This confirms **with timestamps** that 9 accepted = 1 dequeued during the `~0.18ms` barrier wakeup + 8 buffered in the channel.
- **Confirmation of the `BoundedReserveWithTimeout` (11 accepted) mechanism:** Across all 12 serial runs, the first 9 requests were admitted within `0.043..0.118ms` (again with #1 dequeued during barrier wakeup), the 10th was admitted at `10.354..11.574ms` (within `~16–20µs` of `deq[1]`), and the 11th was admitted at `21.668..22.872ms` (within `~16–20µs` of `deq[2]`), before the remaining 39 callers timed out at `25.757..27.215ms`. This confirms the 9 + 1 + 1 timeline directly with measured offsets.

#### R6: Measured Actor Service Time (`tokio::time::sleep(10ms)`, 12 Serial / 15 Parallel Runs)

- **Serial (12 runs):**
  - `Unbounded`: min `10.198ms`, median of per-run means `11.200ms` (range `11.088..11.232ms`), max `13.379ms`
  - `BoundedBackpressure`: min `10.219ms`, median of per-run means `11.191ms` (range `11.153..11.256ms`), max `11.631ms`
  - `BoundedLoadShed`: min `10.235ms`, median of per-run means `11.192ms` (range `11.062..11.333ms`), max `11.542ms`
  - `BoundedReserveWithTimeout`: min `10.231ms`, median of per-run means `11.155ms` (range `10.977..11.314ms`), max `11.704ms`
- **Parallel (15 runs):** per-run mean medians `11.146..11.195ms`, overall min `10.179ms`, overall max `12.602ms`.
- **Cause note (marked as inference):** The measured `~1.15–1.20ms` overshoot above `10.000ms` per sleep explains why 50 messages take `~560ms` and 9 messages take `~101ms` on this host. Splitting that overshoot between Tokio's 1ms timer wheel rounding and Linux kernel `epoll_wait`/timer slack is an **inference**; neither component was profiled separately.

#### R7 (Derived): Callers Exceeding `200ms` Upstream Deadline (12 Serial + 15 Parallel Runs)

*Derived by counting how many of the 50 recorded caller latencies exceeded `200ms`; this is **not** an experiment with live upstream timeout cancellation.*

- `Unbounded`: `32–33/50` callers (median `33`) exceeded `200ms`.
- `BoundedBackpressure`: `32–33/50` callers (median `33`) exceeded `200ms`.
- `BoundedLoadShed`: `0/50` callers exceeded `200ms` in 27/27 runs.
- `BoundedReserveWithTimeout` (`25ms`): `0/50` callers exceeded `200ms` in 27/27 runs.

#### R8: Inner vs Outer Caller-Observed Rejection Max Latency (12 Serial / 15 Parallel Runs)

| Policy | Inner `rejected_max` (serial min / med / max) | Outer `caller_observed_rejected_max` (serial min / med / max) | Outer `caller_observed_rejected_max` (parallel min / med / max) |
| :--- | :--- | :--- | :--- |
| `BoundedLoadShed` | 0.002 / 0.003 / 0.027ms | 0.004 / 0.005 / 0.042ms | 0.003 / 0.005 / 0.026ms |
| `BoundedReserveWithTimeout` | 26.022 / 26.198 / 27.215ms | 26.022 / 26.198 / 27.215ms | 25.834 / 26.765 / 27.269ms |

---

## Quoted Test Output (Representative Serial Run 1 of 12, Remote Linux)

Measured on remote Linux container (`devbox`), Ubuntu 24.04.5 LTS, `Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 cores (`cargo test -- --nocapture --test-threads=1`):

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.03s
     Running unittests src/lib.rs (target/debug/deps/c8_mailbox_backpressure-7832a1c8f8a9614a)

running 3 tests
test tests::bounded_mailbox_backpressure_vs_load_shedding_spike ... 
Policy                    | Accepted | Shed | Accepted p50 | Accepted p99 | Accepted Max |   Shed Max
--------------------------+----------+------+--------------+--------------+--------------+-----------
Unbounded                 |       50 |    0 |    278.831ms |    558.088ms |    558.088ms |          -
BoundedBackpressure       |       50 |    0 |    282.311ms |    562.811ms |    562.811ms |          -
BoundedLoadShed           |        9 |   41 |     57.143ms |    101.697ms |    101.697ms |    0.016ms
BoundedReserveWithTimeout |       11 |   39 |     68.006ms |    124.844ms |    124.844ms |   26.510ms

Additional observability (not in required assertions):
  Unbounded                : accepted_p95=535.365ms, max_queue_wait=546.747ms, peak_queued_waiting=49
  BoundedBackpressure      : accepted_p95=540.126ms, max_queue_wait=551.466ms, peak_queued_waiting=8
  BoundedLoadShed          : accepted_p95=101.697ms, max_queue_wait=91.181ms, peak_queued_waiting=8
  BoundedReserveWithTimeout: accepted_p95=124.844ms, max_queue_wait=90.533ms, peak_queued_waiting=8
ok
test tests::supplementary_r1_r2_r3_r5_r6_r7_r8_diagnostics ... 
=== R1: Admission Wait vs Queue Wait vs Post-Admission Mailbox Residence ===
  Unbounded                : max_admit=0.006ms (acc_max=0.006ms, rej_min=-, rej_max=-), max_queue_wait=548.783ms, max_mailbox_residence=548.782ms
  BoundedBackpressure      : max_admit=464.656ms (acc_max=464.656ms, rej_min=-, rej_max=-), max_queue_wait=553.837ms, max_mailbox_residence=91.663ms
  BoundedLoadShed          : max_admit=0.005ms (acc_max=0.005ms, rej_min=0.000ms, rej_max=0.003ms), max_queue_wait=89.446ms, max_mailbox_residence=89.446ms
  BoundedReserveWithTimeout: max_admit=27.124ms (acc_max=21.626ms, rej_min=26.790ms, rej_max=27.124ms), max_queue_wait=88.580ms, max_mailbox_residence=88.581ms

=== R2: Live Request Counts & Sampled Mailbox Depth ===
  Unbounded                : constructed=50, shed_dropped=0, peak_alive=50, alive_end=0, sampled_peak_waiting=49, max_capacity=None
  BoundedBackpressure      : constructed=50, shed_dropped=0, peak_alive=50, alive_end=0, sampled_peak_waiting=8, max_capacity=Some(8)
  BoundedLoadShed          : constructed=50, shed_dropped=41, peak_alive=11, alive_end=0, sampled_peak_waiting=8, max_capacity=Some(8)
  BoundedReserveWithTimeout: constructed=11, shed_dropped=0, peak_alive=9, alive_end=0, sampled_peak_waiting=8, max_capacity=Some(8)

=== R3: Error Kind Counts ===
  Unbounded                : mailbox_full=0, reserve_timeout=0, actor_closed=0
  BoundedBackpressure      : mailbox_full=0, reserve_timeout=0, actor_closed=0
  BoundedLoadShed          : mailbox_full=41, reserve_timeout=0, actor_closed=0
  BoundedReserveWithTimeout: mailbox_full=0, reserve_timeout=39, actor_closed=0

=== R5: Barrier Entry Spread & Admission/Dequeue Timeline ===
  Unbounded                : entry_spread=0.094ms
  BoundedBackpressure      : entry_spread=0.125ms
  BoundedLoadShed          : entry_spread=0.168ms
  BoundedReserveWithTimeout: entry_spread=0.167ms
  BoundedLoadShed accepted admission offsets (9): [0.005ms, 0.049ms, 0.053ms, 0.055ms, 0.056ms, 0.058ms, 0.061ms, 0.061ms, 0.064ms]
  BoundedLoadShed actor dequeue offsets      (9): [0.011ms, 11.388ms, 22.661ms, 34.093ms, 45.348ms, 55.605ms, 66.921ms, 78.206ms, 89.510ms]
  BoundedReserveWithTimeout admission offsets(11): [0.006ms, 0.054ms, 0.059ms, 0.059ms, 0.063ms, 0.067ms, 0.068ms, 0.071ms, 0.073ms, 10.398ms, 21.704ms]
  BoundedReserveWithTimeout dequeue offsets  (11): [0.016ms, 10.382ms, 21.688ms, 32.346ms, 43.619ms, 54.999ms, 65.242ms, 76.472ms, 87.725ms, 98.979ms, 110.242ms]

=== R6: Measured Actor Service Time (sleep(10ms)) ===
  Unbounded                : min=10.279ms, mean=11.192ms, max=11.600ms
  BoundedBackpressure      : min=10.358ms, mean=11.256ms, max=11.631ms
  BoundedLoadShed          : min=10.248ms, mean=11.188ms, max=11.423ms
  BoundedReserveWithTimeout: min=10.235ms, mean=11.048ms, max=11.440ms

=== R7 (Derived): Callers Exceeding 200ms Upstream Deadline (from recorded latencies) ===
  Unbounded                : 33/50 callers > 200ms
  BoundedBackpressure      : 33/50 callers > 200ms
  BoundedLoadShed          : 0/50 callers > 200ms
  BoundedReserveWithTimeout: 0/50 callers > 200ms

=== R8: Inner vs Caller-Observed Rejection Max Latency ===
  Unbounded                : inner_rejected_max=-, caller_observed_rejected_max=-
  BoundedBackpressure      : inner_rejected_max=-, caller_observed_rejected_max=-
  BoundedLoadShed          : inner_rejected_max=0.003ms, caller_observed_rejected_max=0.004ms
  BoundedReserveWithTimeout: inner_rejected_max=27.124ms, caller_observed_rejected_max=27.124ms
ok
test tests::supplementary_r4_tunable_reserve_windows ... 
=== R4: BoundedReserveWithTimeout Window Sweep vs BoundedBackpressure ===
Mode / Window             | Accepted | Shed | Accepted Max |   Shed Max | Peak Live | Constructed |    Max Admit
--------------------------+----------+------+--------------+------------+-----------+-------------+-------------
Reserve(25ms)             |       11 |   39 |    124.257ms |   25.810ms |         9 |          11 |     25.810ms
Reserve(55ms)             |       14 |   36 |    156.455ms |   55.954ms |         9 |          14 |     55.954ms
Reserve(105ms)            |       18 |   32 |    202.778ms |  106.188ms |         9 |          18 |    106.188ms
Reserve(1000ms)           |       50 |    0 |    560.562ms |          - |         9 |          50 |    459.773ms
BoundedBackpressure       |       50 |    0 |    563.601ms |          - |        50 |          50 |    462.810ms
ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.32s

   Doc-tests c8_mailbox_backpressure

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

---

## Response to `REVIEW.md` Items

| Item | Status | Notes / Commit |
| :--- | :--- | :--- |
| Gate test unchanged | Fixed | `bounded_mailbox_backpressure_vs_load_shedding_spike` untouched in `1864663`. |
| R1 (Admission wait) | Fixed (`1864663`) | Recorded `admission_wait` separately from `queue_wait` and `mailbox_residence`; asserted all 4 policies with pre-stated thresholds in `supplementary_r1_r2_r3_r5_r6_r7_r8_diagnostics`. |
| R2 (Live messages & sampled depth) | Fixed (`1864663`) | Added atomic `MessageTracker`/`MessageGuard` + `PolicyHandle::max_capacity()`; asserted constructed, shed-dropped, peak alive, `alive_at_end == 0`, sampled depth (`> 8` vs `<= 8`), and `max_capacity() == Some(8)`. |
| R3 (Error kinds) | Fixed (`1864663`) | Added `ErrorCounts` counting `MailboxFull`, `ReserveTimeout`, and `ActorClosed` separately; asserted `actor_closed == 0` everywhere and exact variant mapping per shedding policy. |
| R4 (Tunable reserve windows) | Fixed (`1864663`) | Added `run_reserve_timeout_scenario` and `supplementary_r4_tunable_reserve_windows` sweeping `25ms`, `55ms`, `105ms`, `1000ms` plus `BoundedBackpressure` comparison; asserted strict rise in accepted count, `accepted_max < window + 160ms`, rejection `>= window`, and `Reserve(1000ms)` `peak_alive <= 9 < 50`. |
| R5 (Timeline instead of inference) | Fixed (`1864663`) | Recorded `entry_spread`, `accepted_admission_offsets`, and `actor_dequeue_offsets`; confirmed both the `1 + 8` and `9 + 1 + 1` timelines directly with timestamps in `FINDINGS.md`. |
| R6 (Measured service time) | Fixed (`1864663`) | Recorded `service_time` min/mean/max of `sleep(10ms)` in `OrderProcessorActor`; reported measured figures and marked timer-wheel vs `epoll_wait` split as an inference in `FINDINGS.md`. |
| R7 (Derived 200ms deadline) | Fixed (`1864663`) | Computed `exceeded_200ms_count` from recorded latencies, labelled as derived, and narrowed the cascading-timeout claim in `FINDINGS.md`. |
| R8 (Caller-observed latency) | Fixed (`1864663`) | Timed outer `submit_request(...).await` in the client task; reported and asserted `caller_observed_rejected_max`. |
| `FINDINGS.md` wording & two-line verdicts | Fixed (this commit) | Split each hypothesis into prompt-assertion vs worded-hypothesis verdicts (`PARTLY` where figures or memory claims diverged); stated nearest-rank `p99 == max` / `p95 == p99 == max` edge cases; replaced "statistically indistinguishable" with measured median differences (`+1.282ms` serial, `+0.647ms` parallel); labelled queue depth "sampled"; noted `queue_wait` permit-wait inclusion/exclusion beside the numbers; kept `## Local macOS results (manager)` empty and `REVIEW.md` unedited. |

---

## Deviations from the Task

1. **Standalone crate instead of existing scaffolding:** Per builder preamble override, implemented as a standalone crate at `prototypes/c8_mailbox_backpressure/` with its own `[workspace]` table and `Cargo.lock`, leaving root workspace manifests, `Justfile`, `docs/`, and product crates untouched.
2. **Rejection latency carried in `OverloadError`:** Defined `OverloadError::{MailboxFull, ReserveTimeout, ActorClosed} { latency: Duration }` (with `OverloadError::latency()`) instead of a unit variant `OverloadError::MailboxFull`, so `submit_request` keeps the exact `Result<RequestOutcome, OverloadError>` signature while returning rejection latency directly.
3. **`PolicyHandle` wraps the channel and `MessageTracker`:** `PolicyHandle` is a struct holding the internal channel enum plus `Arc<MessageTracker>` (for R2 live-message tracking) and exposing `max_capacity()`. `submit_request` borrows `&PolicyHandle` to avoid an extra `Sender::clone`.
4. **Extra observability & supplementary tests:** Added R1–R8 fields to `ScenarioReport`, `run_reserve_timeout_scenario` for R4, and two supplementary tests (`supplementary_r1_r2_r3_r5_r6_r7_r8_diagnostics` and `supplementary_r4_tunable_reserve_windows`). The original gate test `bounded_mailbox_backpressure_vs_load_shedding_spike` and its table/assertions remain unchanged.
5. **Three-decimal millisecond formatting (`{:.3}ms`):** Used microsecond precision in millisecond units so sub-millisecond `BoundedLoadShed` rejections (`0.001..0.042ms`) do not round down to `0.00ms`.
6. **Tokio API compatibility:** Every Tokio API referenced in the task (`mpsc::unbounded_channel`, `mpsc::channel`, `try_send`, `reserve`, `Permit::send`, `oneshot`, `Barrier`, `JoinSet`, `time::timeout`, `time::sleep`, `#[tokio::test(flavor = "multi_thread", worker_threads = 4)]`) existed as stated in `tokio 1.54.2`; no API adaptations were needed.

---

## Repository Product-Crate Rule Compatibility Findings

Although repository lint/dependency rules do not bind `prototypes/`, checking against them surfaced the following points if any of this pattern were later adapted for product crates:

- **`unsafe_code`:** Zero `unsafe` needed in prototype code (`#![forbid(unsafe_code)]` enabled in `src/lib.rs`). Note that `tokio` itself uses `unsafe` internally as a dependency.
- **`clippy.toml` inheritance (`disallowed_macros`):** Running `cargo clippy --all-targets -- -D warnings` inside `prototypes/c8_mailbox_backpressure/` automatically inherits the repository root's `clippy.toml`, which rejects `assert!` and `assert_eq!` even in `#[cfg(test)]` targets.
- **Panic / expect / integer division / stdout lints:** `run_spike_scenario_inner` uses `.expect(...)` on `JoinSet`/`JoinHandle` results and integer division `/` for `service_time.mean` (production code would propagate `Result` and use `checked_div`), and the tests use `println!` (`print_stdout`).
- **Public API lints:** Public prototype structs/enums omit `#[non_exhaustive]`, `OrderProcessorActor` omits `Debug`, and crate-level docs are omitted for brevity.
- **Dependencies:** Adds `tokio = "1"` (7 crates in `Cargo.lock`) without a decision-0005 rationale note in the root workspace.

---

## Assumptions

1. **Percentile formula:** Nearest-rank method: `idx = ceil((p / 100.0) * n) - 1`, clamped to `[0, n - 1]` on ascending-sorted `Duration`s. At `n = 50`, `p50` is the 25th sample, `p95` is the 48th, and `p99` is the 50th (`max`). At `n = 9` or `11`, `p95` and `p99` both equal `max`.
2. **Real-time monotonic clock:** Used `tokio::time::Instant` without `start_paused = true` so measurements reflect real multi-thread scheduling and OS timer behavior.
3. **`enqueued_at` timestamp semantics:** In `Unbounded`, `BoundedBackpressure`, and `BoundedLoadShed`, `enqueued_at` is stamped before `send`/`try_send` (so `BoundedBackpressure`'s `queue_wait` includes permit wait + mailbox wait). In `BoundedReserveWithTimeout`, `Request` and `oneshot::channel()` are constructed only after `tx.reserve()` succeeds, so `queue_wait` excludes permit wait while `end_to_end` always measures full wall-clock duration from entry into `submit_request`.
4. **Sampled mailbox depth:** `OrderProcessorActor::run` reads `rx.len()` twice per processed message (immediately after `recv().await` and immediately before sending the reply). Two discrete samples per message are a sampled observation, not a continuous bound; `Sender::max_capacity() == 8` enforces the channel capacity bound structurally.
5. **Sequential scenarios within each test:** Each test runs its scenarios sequentially, dropping all sender clones so each actor exits cleanly before the next scenario begins. Under default `cargo test -- --nocapture`, the three `#[tokio::test]` functions execute concurrently on separate multi-threaded runtimes; all 15 parallel runs and 12 serialized runs passed with zero failures.
6. **Debug test profile:** Benchmarked under `cargo test -- --nocapture` (default `test` profile), matching the task's verification command.

---

## What Could Not Be Tested

1. **macOS / Apple Silicon timing and scheduler behavior:** Timer coalescing and wakeup order differ on macOS/Apple Silicon; deferred to the manager section below.
2. **Actual heap RSS and allocator profiling:** Live message bounds were measured via an atomic `Request` lifetime counter (`MessageTracker`) and sampled channel message counts (`rx.len()`), not OS-level resident memory (RSS) or allocator byte churn.
3. **Real upstream timeout cancellation:** R7 derives the `200ms` deadline count from recorded latencies rather than cancelling in-flight client futures at `200ms` (which would also test dropped `oneshot` receivers / wasted actor work).
4. **Sustained overload, variable service times, and real I/O:** Only a single instantaneous 50-request barrier spike against fixed `10ms` synthetic sleeps was tested.
5. **Release-mode (`--release`) latency spread:** Only the task's debug `cargo test -- --nocapture` profile was run.

---

## Local macOS results (manager)

Written by the manager (Claude). Every figure here is *measured (local macOS)*
unless it is marked *measured (remote Linux)*, *derived* or *read*.

### Machine and commands

- **Machine:** Apple M5 Pro, 18 cores (6 + 12), macOS 26.4, arm64.
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `tokio 1.54.2` from the
  committed `Cargo.lock`.
- **Command:** `cargo test --locked -- --nocapture` inside
  `prototypes/c8_mailbox_backpressure/` (the prompt's command, with `--locked`
  added so the committed lockfile is the pin), debug test profile. The serial
  runs add `--test-threads=1`.
- **The machine was not quiet.** Other prototype spikes were building and
  testing on it at the same time. Treat the spreads as "a busy developer Mac",
  not as a clean benchmark.
- **Raw output:** every run is in `runs/local-macos/`, with the scripts that
  computed the figures below (`spread.py`, `gen_table.py`, `order_check.py`).

| Commit | Tests in the suite | Mode | Runs | Passed |
| :--- | :--- | :--- | :--- | :--- |
| `55280fd` | gate only | default | 31 | 31 |
| `a086075` | gate only (same `src/lib.rs` as `55280fd`) | default | 10 | 10 |
| `c30a29e` | gate + 2 supplementary | default (parallel) | 20 | 20 |
| `c30a29e` | gate + 2 supplementary | `--test-threads=1` | 12 | 12 |

`src/lib.rs`, `Cargo.toml` and `Cargo.lock` are byte-identical from `1864663`
through every later commit on this branch (`git diff --stat 1864663 HEAD` over
those paths is empty): the commits after `c30a29e` add only `FINDINGS.md` text
and run logs. So the `c30a29e` runs are runs of the final code.

### Remote Linux beside local macOS

Each cell is minimum / median / maximum over the runs, or a count with how many
runs showed it. The remote column was recomputed by the manager from the
builder's committed log `runs/remote-linux/r1_r8_serial_12_runs.log` with
`runs/local-macos/gen_table.py`; it matches the builder's tables above.

| Quantity | Remote Linux, serial, 12 runs | Local macOS, serial, 12 runs | Local macOS, parallel, 20 runs |
| :--- | :--- | :--- | :--- |
| Gate: `Unbounded` accepted p99 (= max), ms | 555.938 / 559.914 / 565.044 | 625.292 / 635.958 / 819.698 | 611.290 / 631.009 / 641.291 |
| Gate: `BoundedBackpressure` accepted p99 (= max), ms | 559.101 / 561.196 / 563.194 | 628.583 / 636.486 / 648.332 | 615.731 / 627.695 / 642.825 |
| Gate: `BoundedLoadShed` accepted count | 9 (12/12) | 9 (12/12) | 9 (20/20) |
| Gate: `BoundedLoadShed` accepted max, ms (limit 160) | 99.608 / 100.732 / 101.950 | 107.700 / 114.642 / 118.059 | 103.736 / 112.864 / 118.722 |
| Gate: `BoundedLoadShed` shed max, ms (limit 10) | 0.003 / 0.006 / 0.023 | 0.001 / 0.001 / 0.023 | 0.000 / 0.002 / 0.020 |
| Gate: `BoundedReserveWithTimeout` accepted count | 11 (12/12) | 11 (12/12) | 11 (20/20) |
| Gate: `BoundedReserveWithTimeout` accepted max, ms | 122.544 / 123.482 / 124.946 | 134.445 / 139.409 / 147.392 | 129.692 / 138.470 / 145.277 |
| Gate: `BoundedReserveWithTimeout` shed max, ms (limit 60) | 25.985 / 26.211 / 27.278 | 25.491 / 26.421 / 27.297 | 25.529 / 26.540 / 27.812 |
| R1: `Unbounded` max admission wait, ms | 0.004 / 0.007 / 0.013 | 0.001 / 0.002 / 0.017 | 0.001 / 0.007 / 0.015 |
| R1: `BoundedBackpressure` max admission wait, ms | 457.680 / 460.606 / 464.656 | 508.365 / 516.191 / 534.161 | 499.023 / 516.122 / 529.755 |
| R1: `BoundedLoadShed` max admission wait, ms | 0.004 / 0.005 / 0.036 | 0.001 / 0.003 / 0.021 | 0.001 / 0.002 / 0.022 |
| R1: reserve, accepted max admission wait, ms | 21.613 / 22.623 / 22.748 | 22.131 / 24.493 / 26.855 | 22.528 / 25.256 / 27.342 |
| R1: reserve, rejected min admission wait, ms | 25.757 / 25.881 / 26.840 | 25.489 / 26.840 / 27.277 | 25.480 / 26.572 / 27.684 |
| R2: `Unbounded` peak live requests | 50 (12/12) | 50 (12/12) | 50 (20/20) |
| R2: `BoundedBackpressure` peak live requests | 50 (12/12) | 50 (12/12) | 50 (20/20) |
| R2: `BoundedLoadShed` peak live requests | 10 (1/12), 11 (10/12), 12 (1/12) | 11 (6/12), 12 (6/12) | 10 (2/20), 11 (16/20), 12 (1/20), 13 (1/20) |
| R2: `BoundedLoadShed` requests constructed | 50 (12/12) | 50 (12/12) | 50 (20/20) |
| R2: reserve (25 ms) peak live requests | 9 (12/12) | 9 (12/12) | 9 (20/20) |
| R2: reserve (25 ms) requests constructed | 11 (12/12) | 11 (12/12) | 11 (20/20) |
| R2: `Unbounded` sampled mailbox depth | 49 (12/12) | 49 (12/12) | 49 (20/20) |
| R2: `BoundedBackpressure` sampled mailbox depth | 8 (12/12) | 8 (12/12) | 8 (20/20) |
| R4: `Reserve(25ms)` accepted | 11 (12/12) | 11 (12/12) | 11 (20/20) |
| R4: `Reserve(55ms)` accepted | 13 (2/12), 14 (10/12) | 13 (12/12) | 13 (19/20), 14 (1/20) |
| R4: `Reserve(105ms)` accepted | 18 (12/12) | 17 (11/12), 18 (1/12) | 17 (17/20), 18 (3/20) |
| R4: `Reserve(1000ms)` accepted | 50 (12/12) | 50 (12/12) | 50 (20/20) |
| R4: `Reserve(25ms)` accepted max, ms | 121.391 / 123.731 / 124.733 | 132.527 / 139.550 / 143.023 | 132.737 / 140.051 / 143.530 |
| R4: `Reserve(55ms)` accepted max, ms | 146.187 / 155.669 / 158.004 | 159.224 / 166.533 / 173.222 | 160.246 / 165.017 / 174.135 |
| R4: `Reserve(105ms)` accepted max, ms | 200.826 / 202.637 / 204.315 | 210.181 / 215.821 / 221.543 | 206.413 / 213.141 / 221.197 |
| R4: `Reserve(1000ms)` accepted max, ms | 558.672 / 561.540 / 564.847 | 627.744 / 637.445 / 644.395 | 612.379 / 626.500 / 635.936 |
| R4: `BoundedBackpressure` accepted max, ms | 558.915 / 562.621 / 564.936 | 625.293 / 634.995 / 643.451 | 602.547 / 630.230 / 647.835 |
| R4: `Reserve(1000ms)` peak live requests | 9 (12/12) | 9 (12/12) | 9 (20/20) |
| R4: `BoundedBackpressure` peak live requests | 50 (12/12) | 50 (12/12) | 50 (20/20) |
| R5: `BoundedLoadShed` entry spread of the 50 callers, ms | 0.164 / 0.181 / 0.233 | 0.045 / 0.095 / 0.177 | 0.042 / 0.076 / 0.116 |
| R5: reserve, 10th admission offset, ms | 10.354 / 11.392 / 11.574 | 11.090 / 11.811 / 13.603 | 11.123 / 12.617 / 13.934 |
| R5: reserve, 11th admission offset, ms | 21.668 / 22.688 / 22.872 | 22.143 / 24.505 / 26.867 | 22.551 / 25.267 / 27.361 |
| R6: `Unbounded` mean service time per run, ms | 11.088 / 11.200 / 11.232 | 12.465 / 12.647 / 12.872 | 12.399 / 12.601 / 12.858 |
| R6: `Unbounded` longest single sleep per run, ms | 11.420 / 11.469 / 13.379 | 13.796 / 13.818 / 13.891 | 13.788 / 13.814 / 14.004 |
| R6: `Unbounded` shortest single sleep per run, ms | 10.198 / 10.239 / 10.299 | 10.464 / 10.976 / 11.319 | 10.062 / 10.773 / 11.264 |
| R7: `Unbounded` callers over 200 ms, of 50 | 32 (1/12), 33 (11/12) | 34 (3/12), 35 (9/12) | 34 (7/20), 35 (13/20) |
| R7: `BoundedBackpressure` callers over 200 ms, of 50 | 32 (1/12), 33 (11/12) | 34 (5/12), 35 (7/12) | 34 (5/20), 35 (15/20) |
| R7: `BoundedLoadShed` callers over 200 ms, of 50 | 0 (12/12) | 0 (12/12) | 0 (20/20) |
| R7: reserve (25 ms) callers over 200 ms, of 50 | 0 (12/12) | 0 (12/12) | 0 (20/20) |
| R8: `BoundedLoadShed` caller-observed rejection max, ms | 0.004 / 0.005 / 0.042 | 0.001 / 0.003 / 0.022 | 0.001 / 0.003 / 0.023 |
| R8: reserve caller-observed rejection max, ms | 26.022 / 26.198 / 27.215 | 25.647 / 26.936 / 27.414 | 25.579 / 26.739 / 27.843 |

Gate figures from the two earlier local sessions, gate test only:

| Quantity | `55280fd`, 31 runs | `a086075`, 10 runs |
| :--- | :--- | :--- |
| `Unbounded` accepted p99 (= max), ms | 663.142 / 690.068 / 723.856 | 670.138 / 697.900 / 703.333 |
| `BoundedBackpressure` accepted p99 (= max), ms | 666.056 / 696.412 / 712.647 | 673.455 / 690.566 / 712.723 |
| `BoundedLoadShed` accepted count | 9 (31/31) | 9 (10/10) |
| `BoundedLoadShed` accepted max, ms (limit 160) | 113.740 / 123.622 / 137.270 | 115.575 / 126.561 / 135.912 |
| `BoundedLoadShed` shed max, ms (limit 10) | 0.000 / 0.001 / 0.058 | 0.000 / 0.001 / 0.003 |
| `BoundedReserveWithTimeout` accepted count | 10 (1/31), 11 (30/31) | 11 (10/10) |
| `BoundedReserveWithTimeout` accepted max, ms | 134.591 / 151.904 / 161.159 | 147.382 / 151.855 / 163.206 |
| `BoundedReserveWithTimeout` shed max, ms (limit 60) | 26.006 / 27.734 / 31.147 | 26.278 / 27.439 / 31.472 |

### Where the two platforms differ

1. **No test passes on one platform and fails on the other.** Every assertion
   the prompt lists held in all 73 local gate runs and in all 47 remote ones
   (*measured (remote Linux)*, counted by the manager in the builder's logs).
2. **A 10 ms sleep costs more on macOS, and the cost moved between sessions.**
   Mean service time per message was 12.6 ms over the `c30a29e` runs (single
   sleeps from 10.06 to 14.30 ms), and about 13.8 ms in the `55280fd` runs
   about 20 minutes earlier (*derived*: 690 ms / 50; that commit did not time
   the sleeps). The remote container gave 11.2 ms (single sleeps from 10.18 to
   13.38 ms). Why the Mac changed between sessions was not investigated; other
   load on the machine is a guess, not a finding. Every latency scales with
   this figure, so every "about N ms" in the hypotheses is 12% low on that
   Linux container and 26% to 38% low on this Mac.
3. **The narrowest gate margin is on macOS.** `BoundedLoadShed` accepted max
   reached 137.3 ms against the 160 ms limit; on remote Linux it never passed
   102.2 ms. That worst run spent 15.3 ms per accepted message (*derived*:
   137.3 ms / 9); the limit fails at 17.8 ms per message (*derived*: 160 ms / 9).
4. **The stretch mode's "11 accepted" is a near-tie on macOS.** The 11th
   request is admitted when the third dequeue frees a permit, at 22.1 to
   27.4 ms after the spike; the 25 ms timeouts fire at 25.5 to 27.7 ms (both
   over the `c30a29e` runs). On
   remote Linux the same admission lands at 21.7 to 22.9 ms, clear of the
   window. One local run of 137 of this scenario accepted 10. The gate's
   `accepted > load_shed.accepted` still held there (10 > 9).
5. **The window sweep follows the service time.** `Reserve(55ms)` accepted 13
   in 31 of 32 local runs and 14 in 10 of 12 remote serial runs;
   `Reserve(105ms)` accepted 17 in 28 of 32 local runs and 18 in every remote
   run. Both fit accepted ≈ 9 + floor(window / service time) (*derived*).
6. **The barrier releases the 50 callers within a fraction of a millisecond.**
   Entry spread was 0.02 to 0.18 ms locally and 0.08 to 0.79 ms remotely
   (*measured (remote Linux)*). "The exact same instant" in the prompt means
   "inside 0.2 ms" on this Mac and "inside 0.8 ms" on that container.
7. **One outlier.** In serial run 10 at `c30a29e` the gate's `Unbounded`
   scenario took 819.7 ms where the other 31 took 611 to 644 ms. It still
   passed (the assertion is a floor). Not investigated.

### What the manager checked, and how

- **The gate test is unchanged.** The body of
  `bounded_mailbox_backpressure_vs_load_shedding_spike` is byte-identical
  between `a086075` and `c30a29e` (compared with `diff`). Its thresholds are
  the prompt's: `== 50`, `== 0`, `>= 400ms`, `8..=12`, `>= 38`, `< 10ms`,
  `< 160ms`, `> load_shed.accepted_count`, `< 50`, `< 60ms`.
- **The gate runs on instrumented code.** The supplementary work added an
  atomic counter to `Request` and extra timestamps to `submit_request`, which
  the gate test also exercises. The remote gate figures before and after are
  within 1 ms of each other (*measured (remote Linux)*: `Unbounded` median
  559.6 ms at `a086075`, 559.9 ms at `c30a29e`).
- **The builder's timeline claims hold run by run.** In every remote and local
  run the first dequeue is stamped before the 9th admission under
  `BoundedLoadShed` (27 of 27 remote, 32 of 32 local), and the second dequeue
  never comes before 10.2 ms. One correction to the builder's text above: the
  10th and 11th admissions follow their dequeues by 14 to 54 µs in its logs,
  not "~16–20µs".
- **An independent review.** Codex `gpt-6-astra`, read-only, reviewed
  `a086075`. It found no assertion loosened and all four hypotheses only
  partly proved by the gate test alone. `REVIEW.md` merges its findings with
  the manager's; the builder answered them in `1864663` and `c30a29e`. Codex's
  sandbox could not run `cargo`, so its review is by reading.
- **Clippy, as the builder reported.** `cargo clippy --locked --all-targets --
  -D warnings` in this directory picks up the repository's root `clippy.toml`
  and fails with 77 errors on the final code: 43 `assert_eq!`, 33 `assert!`
  and one "block is too nested". The workspace lint tables are not inherited
  by a standalone crate, so `expect`, integer division and `println!` were not
  flagged here; that the product crates reject them is *read* from
  `AGENTS.md`, not run.

### What is still unknown

- **Real memory.** Live `Request`s were counted; bytes were not. With a
  `Request` this small the 50-against-9 difference is a count, not a
  measurable difference in resident memory.
- **A real caller deadline.** No caller was cancelled at a deadline, so what a
  dropped `oneshot` receiver costs the actor (work done for nobody) was not
  seen.
- **Anything but one spike.** One burst of 50, one fixed 10 ms service time,
  one actor, capacity 8. No sustained overload, no variable service time, no
  real I/O.
- **Fairness.** That `reserve()` and `send().await` complete in the order they
  were requested is *read* from the doc comments in tokio 1.54.2
  (`src/sync/mpsc/bounded.rs`); no test here checks the order in which stalled
  callers were admitted.
- **A quiet machine, and release mode.** Neither platform was run with
  `--release`, and the Mac was shared with other work.
- **The remote machine itself.** Its description (Xeon at 2.30 GHz, 4 vCPUs,
  Ubuntu 24.04.5) is the builder's report. The manager saw the committed logs,
  not the runs.

### Quoted local output

`cargo test --locked -- --nocapture`, run 1 of 20 in the default (parallel)
mode at `c30a29e`, *measured (local macOS)*. The three tests print as they
finish, so their order differs from the remote serial transcript above.

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.00s
     Running unittests src/lib.rs (target/debug/deps/c8_mailbox_backpressure-96219eb0b2747048)

running 3 tests

=== R1: Admission Wait vs Queue Wait vs Post-Admission Mailbox Residence ===
  Unbounded                : max_admit=0.015ms (acc_max=0.015ms, rej_min=-, rej_max=-), max_queue_wait=613.885ms, max_mailbox_residence=613.884ms
  BoundedBackpressure      : max_admit=519.553ms (acc_max=519.553ms, rej_min=-, rej_max=-), max_queue_wait=616.919ms, max_mailbox_residence=106.937ms
  BoundedLoadShed          : max_admit=0.001ms (acc_max=0.001ms, rej_min=0.000ms, rej_max=0.001ms), max_queue_wait=100.038ms, max_mailbox_residence=100.037ms
  BoundedReserveWithTimeout: max_admit=26.170ms (acc_max=23.569ms, rej_min=26.081ms, rej_max=26.170ms), max_queue_wait=95.821ms, max_mailbox_residence=95.821ms

=== R2: Live Request Counts & Sampled Mailbox Depth ===
  Unbounded                : constructed=50, shed_dropped=0, peak_alive=50, alive_end=0, sampled_peak_waiting=49, max_capacity=None
  BoundedBackpressure      : constructed=50, shed_dropped=0, peak_alive=50, alive_end=0, sampled_peak_waiting=8, max_capacity=Some(8)
  BoundedLoadShed          : constructed=50, shed_dropped=41, peak_alive=11, alive_end=0, sampled_peak_waiting=8, max_capacity=Some(8)
  BoundedReserveWithTimeout: constructed=11, shed_dropped=0, peak_alive=9, alive_end=0, sampled_peak_waiting=8, max_capacity=Some(8)

=== R3: Error Kind Counts ===
  Unbounded                : mailbox_full=0, reserve_timeout=0, actor_closed=0
  BoundedBackpressure      : mailbox_full=0, reserve_timeout=0, actor_closed=0
  BoundedLoadShed          : mailbox_full=41, reserve_timeout=0, actor_closed=0
  BoundedReserveWithTimeout: mailbox_full=0, reserve_timeout=39, actor_closed=0

=== R5: Barrier Entry Spread & Admission/Dequeue Timeline ===
  Unbounded                : entry_spread=0.052ms
  BoundedBackpressure      : entry_spread=0.031ms
  BoundedLoadShed          : entry_spread=0.087ms
  BoundedReserveWithTimeout: entry_spread=0.048ms
  BoundedLoadShed accepted admission offsets (9): [0.001ms, 0.001ms, 0.002ms, 0.003ms, 0.004ms, 0.005ms, 0.005ms, 0.006ms, 0.006ms]
  BoundedLoadShed actor dequeue offsets      (9): [0.002ms, 13.853ms, 25.093ms, 37.719ms, 49.339ms, 63.105ms, 75.130ms, 88.161ms, 100.044ms]
  BoundedReserveWithTimeout admission offsets(11): [0.002ms, 0.006ms, 0.008ms, 0.009ms, 0.010ms, 0.010ms, 0.011ms, 0.011ms, 0.013ms, 11.133ms, 23.583ms]
  BoundedReserveWithTimeout dequeue offsets  (11): [0.004ms, 11.130ms, 23.580ms, 35.277ms, 47.783ms, 58.819ms, 70.221ms, 81.853ms, 95.636ms, 106.954ms, 119.012ms]

=== R6: Measured Actor Service Time (sleep(10ms)) ===
  Unbounded                : min=10.728ms, mean=12.543ms, max=13.822ms
  BoundedBackpressure      : min=10.639ms, mean=12.563ms, max=13.778ms
  BoundedLoadShed          : min=11.238ms, mean=12.644ms, max=13.849ms
  BoundedReserveWithTimeout: min=11.032ms, mean=12.068ms, max=13.779ms

=== R7 (Derived): Callers Exceeding 200ms Upstream Deadline (from recorded latencies) ===
  Unbounded                : 34/50 callers > 200ms
  BoundedBackpressure      : 35/50 callers > 200ms
  BoundedLoadShed          : 0/50 callers > 200ms
  BoundedReserveWithTimeout: 0/50 callers > 200ms

=== R8: Inner vs Caller-Observed Rejection Max Latency ===
  Unbounded                : inner_rejected_max=-, caller_observed_rejected_max=-
  BoundedBackpressure      : inner_rejected_max=-, caller_observed_rejected_max=-
  BoundedLoadShed          : inner_rejected_max=0.001ms, caller_observed_rejected_max=0.001ms
  BoundedReserveWithTimeout: inner_rejected_max=26.170ms, caller_observed_rejected_max=26.170ms
test tests::supplementary_r1_r2_r3_r5_r6_r7_r8_diagnostics ... ok

Policy                    | Accepted | Shed | Accepted p50 | Accepted p99 | Accepted Max |   Shed Max
--------------------------+----------+------+--------------+--------------+--------------+-----------
Unbounded                 |       50 |    0 |    319.972ms |    641.247ms |    641.247ms |          -
BoundedBackpressure       |       50 |    0 |    317.388ms |    634.404ms |    634.404ms |          -
BoundedLoadShed           |        9 |   41 |     62.929ms |    112.256ms |    112.256ms |    0.001ms
BoundedReserveWithTimeout |       11 |   39 |     73.788ms |    137.734ms |    137.734ms |   25.529ms

Additional observability (not in required assertions):
  Unbounded                : accepted_p95=614.863ms, max_queue_wait=627.471ms, peak_queued_waiting=49
  BoundedBackpressure      : accepted_p95=610.290ms, max_queue_wait=622.454ms, peak_queued_waiting=8
  BoundedLoadShed          : accepted_p95=112.256ms, max_queue_wait=99.712ms, peak_queued_waiting=8
  BoundedReserveWithTimeout: accepted_p95=137.734ms, max_queue_wait=99.611ms, peak_queued_waiting=8
test tests::bounded_mailbox_backpressure_vs_load_shedding_spike ... ok

=== R4: BoundedReserveWithTimeout Window Sweep vs BoundedBackpressure ===
Mode / Window             | Accepted | Shed | Accepted Max |   Shed Max | Peak Live | Constructed |    Max Admit
--------------------------+----------+------+--------------+------------+-----------+-------------+-------------
Reserve(25ms)             |       11 |   39 |    138.604ms |   27.099ms |         9 |          11 |     27.099ms
Reserve(55ms)             |       13 |   37 |    164.138ms |   57.068ms |         9 |          13 |     57.068ms
Reserve(105ms)            |       18 |   32 |    220.118ms |  108.302ms |         9 |          18 |    108.302ms
Reserve(1000ms)           |       50 |    0 |    620.141ms |          - |         9 |          50 |    510.523ms
BoundedBackpressure       |       50 |    0 |    623.549ms |          - |        50 |          50 |    517.588ms
test tests::supplementary_r4_tunable_reserve_windows ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.77s

   Doc-tests c8_mailbox_backpressure

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```
