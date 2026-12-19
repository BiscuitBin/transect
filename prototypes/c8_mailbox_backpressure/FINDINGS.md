# Prototype c8 Findings: Bounded Mailbox Backpressure vs. Load-Shedding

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

*(To be filled by the manager after rerunning on macOS / Apple Silicon.)*
