# Prototype c7 Findings: Tokio Cooperative Starvation vs. `spawn_blocking` vs. `rayon`

## Test Machine

All measurements below (except the empty manager section at the end) were recorded on:

- **Machine label:** `remote-linux-kvm-4vcpu`
- **OS:** Ubuntu 24.04.5 LTS (`Linux 6.18.65`, `x86_64`)
- **CPU:** `Intel(R) Xeon(R) CPU @ 2.30GHz`
- **Core count seen by process (`std::thread::available_parallelism()`):** `4`
- **Container / virtualization:** Not a container (`/.dockerenv`, `/run/.containerenv`, and `/proc/1/cgroup` container markers are absent; `systemd-detect-virt` reports `kvm`, i.e., a remote KVM virtual machine).
- **Toolchain & crate versions:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `tokio 1.54.2`, `rayon 1.12.0` (pinned in `prototypes/c7_cpu_starvation/Cargo.lock`).
- **Commit measured:** `eea9c6f`

---

## Hypothesis Verdicts

### Hypothesis 1 — Starvation (Inline CPU): **Held**

- **Claim:** Running synchronous ~40 ms CPU bursts (with zero `.await` inside each burst) inline on async tasks when concurrency (8) exceeds `worker_threads` (2) saturates the Tokio worker pool and drives `HeartbeatActor` p99 latency into tens of milliseconds (`>= 30 ms`).
- **Evidence (`remote-linux-kvm-4vcpu`, 5 runs of `cargo test --release -- --nocapture`):**
  - `InlineTokio` `p50`: `38.57 – 40.03 ms`
  - `InlineTokio` `p95`: `80.05 – 80.11 ms`
  - `InlineTokio` `p99`: `160.02 – 160.09 ms` (5.3× the 30 ms assertion floor; cleanly quantized to multiples of the 40 ms burst)
  - `InlineTokio` `max`: `160.09 – 160.14 ms`
  - `InlineTokio` distinct compute threads: `2` in all 5 runs (the 2 Tokio worker threads)
  - `InlineTokio` probe wall time: `10,767.74 – 14,447.01 ms` (100/100 pings completed while compute was running and at least one burst was in flight). Note that in Tokio's multi-thread runtime, worker threads drive the time wheel, so starving both worker threads also delayed the `5 ms` inter-ping sleeps.
- **Verdict:** **Held** across 5/5 runs.

### Hypothesis 2 — Offload Fix A (`tokio::task::spawn_blocking`): **Held**

- **Claim:** Offloading the same 40 ms bursts to `tokio::task::spawn_blocking` frees the 2 Tokio worker threads and keeps `HeartbeatActor` p99 low (`< 10 ms` in hypothesis, `< 15 ms` assertion ceiling, and `< InlineTokio.p99 / 3`), while allowing unbounded OS thread oversubscription under high concurrency (up to Tokio's 512 blocking-thread cap).
- **Evidence at default concurrency `N = 8` (`remote-linux-kvm-4vcpu`, 5 runs):**
  - `SpawnBlocking` `p50`: `0.01 – 0.03 ms`
  - `SpawnBlocking` `p95`: `0.07 – 2.58 ms`
  - `SpawnBlocking` `p99`: `2.76 – 3.95 ms` (well below both the 10 ms target and 15 ms assertion ceiling; `InlineTokio.p99 / SpawnBlocking.p99` ratio is `40.5× – 58.0×`, far above `3×`)
  - `SpawnBlocking` `max`: `3.82 – 9.67 ms`
  - `SpawnBlocking` distinct compute threads: `9 – 11` across the 5 runs (already exceeding the 4 available cores at `N = 8`, which explains the 2.76–3.95 ms OS-scheduler tail jitter vs. `0.01 ms` median).
- **Evidence at `N = 256` (`remote-linux-kvm-4vcpu`, 3 runs of `--ignored` test):**
  - `SpawnBlocking` spawned `297 – 488` distinct OS threads (approaching Tokio's 512 default blocking-pool limit).
  - OS scheduler contention pushed `SpawnBlocking` `p99` to `34.77 – 71.32 ms` (`max` `39.19 – 100.00 ms`) and stretched probe wall time to `1,367.97 – 1,972.00 ms` — re-introducing starvation-scale tail latency through the OS scheduler rather than Tokio's cooperative scheduler.
- **Verdict:** **Held** across both the default `N = 8` suite (5/5 runs) and the `N = 256` oversubscription check (3/3 runs).

### Hypothesis 3 — Offload Fix B (`rayon::ThreadPool::spawn` + `tokio::sync::oneshot`): **Held**

- **Claim:** Offloading bursts to a fixed 2-thread `rayon::ThreadPool` and awaiting results via `tokio::sync::oneshot` keeps `HeartbeatActor` p99 equally low (`< 10 ms` / `< 15 ms` assertion ceiling / `< InlineTokio.p99 / 3`) while capping compute OS threads at 2 even under high concurrency.
- **Evidence at default concurrency `N = 8` (`remote-linux-kvm-4vcpu`, 5 runs):**
  - `RayonOneshot` `p50`: `0.08 – 0.11 ms`
  - `RayonOneshot` `p95`: `0.18 – 0.20 ms`
  - `RayonOneshot` `p99`: `0.22 – 0.28 ms` (`571× – 727×` lower than `InlineTokio.p99`, and `12× – 17×` lower than `SpawnBlocking.p99` on this 4-core machine)
  - `RayonOneshot` `max`: `0.24 – 0.44 ms`
  - `RayonOneshot` distinct compute threads: `2` in all 5 runs.
- **Evidence at `N = 256` (`remote-linux-kvm-4vcpu`, 3 runs of `--ignored` test):**
  - `RayonOneshot` distinct compute threads remained strictly `2` in all 3 runs.
  - `RayonOneshot` `p99` remained `0.23 – 0.25 ms` (`max` `0.23 – 0.29 ms`) — indistinguishable from `N = 8` and `151× – 285×` lower than `SpawnBlocking` at `N = 256`.
- **Verdict:** **Held** across 5/5 default runs and 3/3 `N = 256` runs.

---

## Where the Probe Runs and Why

`HeartbeatActor` is spawned via `tokio::spawn` onto the dedicated 2-worker Tokio runtime. The heartbeat probe (`run_heartbeat_probe`) runs on the **`rt.block_on(...)` thread** (not spawned onto the 2 worker threads).

The two placements measure different things:

- **Probe on `block_on` (chosen here):** Isolates **`HeartbeatActor`'s own responsiveness on the 2-worker runtime** (akin to an external caller or dedicated I/O thread messaging an actor on the worker pool). When `HeartbeatActor` replies on the `oneshot`, `block_on` wakes on its own OS thread immediately, so `sent_at.elapsed()` measures the actor's mailbox-to-reply wait without double-counting worker-pool starvation on the probe's wakeup path.
- **Probe spawned onto the 2 workers:** Measures **in-runtime actor-to-actor round-trip** where both the sender and receiver compete with inline CPU tasks for the same 2 workers; each ping pays worker starvation twice (once for `HeartbeatActor` to be polled, and again for the probe task to resume after `reply_tx.send`).

Even with the probe isolated on `block_on`, `InlineTokio` consistently produced `p99 = 160 ms` (`max = 160 ms`). Note also that in Tokio's multi-threaded runtime, `tokio::time::sleep` is driven by the worker threads rather than `block_on`, which is why `InlineTokio`'s probe wall time stretched to ~11–14 s even though `sent_at` is captured *after* `sleep(5ms)` returns.

---

## Spread Across 5 Default Runs (`remote-linux-kvm-4vcpu`)

Command: `cargo test --release -- --nocapture` (inside `prototypes/c7_cpu_starvation/`, commit `eea9c6f`). All 5 runs exited 0 and satisfied every assertion.

### Summary Spread (Min – Max across 5 runs, `remote-linux-kvm-4vcpu`)

| Mode | p50 (ms) | p95 (ms) | p99 (ms) | Max (ms) | Probe Wall (ms) | Compute Wall (ms) | Bursts Completed | Pings During Compute | Distinct Threads |
|---|---:|---:|---:|---:|---:|---:|---:|---|---:|
| `InlineTokio` | 38.57 – 40.03 | 80.05 – 80.11 | 160.02 – 160.09 | 160.09 – 160.14 | 10767.74 – 14447.01 | 10808.92 – 14488.18 | 540 – 724 | 100/100 (in-flight: 100/100) | 2 – 2 |
| `SpawnBlocking` | 0.01 – 0.03 | 0.07 – 2.58 | 2.76 – 3.95 | 3.82 – 9.67 | 688.39 – 726.87 | 732.28 – 763.07 | 131 – 136 | 100/100 (in-flight: 100/100) | 9 – 11 |
| `RayonOneshot` | 0.08 – 0.11 | 0.18 – 0.20 | 0.22 – 0.28 | 0.24 – 0.44 | 631.57 – 636.35 | 760.57 – 761.18 | 38 – 38 | 100/100 (in-flight: 100/100) | 2 – 2 |

### Per-Run Numbers (`remote-linux-kvm-4vcpu`)

| Run | Mode | p50 | p95 | p99 | Max | Probe Wall | Compute Wall | Bursts | Distinct Threads |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | `InlineTokio` | 40.02 ms | 80.11 ms | 160.04 ms | 160.09 ms | 13487.36 ms | 13528.62 ms | 676 | 2 |
| 2 | `InlineTokio` | 40.01 ms | 80.07 ms | 160.02 ms | 160.10 ms | 13009.96 ms | 13051.29 ms | 652 | 2 |
| 3 | `InlineTokio` | 40.03 ms | 80.06 ms | 160.06 ms | 160.09 ms | 14447.01 ms | 14488.18 ms | 724 | 2 |
| 4 | `InlineTokio` | 40.03 ms | 80.05 ms | 160.06 ms | 160.14 ms | 13887.46 ms | 13928.69 ms | 696 | 2 |
| 5 | `InlineTokio` | 38.57 ms | 80.07 ms | 160.09 ms | 160.12 ms | 10767.74 ms | 10808.92 ms | 540 | 2 |
| 1 | `SpawnBlocking` | 0.01 ms | 0.07 ms | 2.76 ms | 4.04 ms | 706.12 ms | 746.89 ms | 135 | 10 |
| 2 | `SpawnBlocking` | 0.01 ms | 0.07 ms | 3.81 ms | 3.82 ms | 693.18 ms | 732.28 ms | 131 | 10 |
| 3 | `SpawnBlocking` | 0.02 ms | 0.10 ms | 3.90 ms | 9.67 ms | 688.39 ms | 732.76 ms | 132 | 10 |
| 4 | `SpawnBlocking` | 0.03 ms | 2.58 ms | 3.95 ms | 3.99 ms | 726.87 ms | 763.07 ms | 136 | 9 |
| 5 | `SpawnBlocking` | 0.01 ms | 0.09 ms | 3.82 ms | 4.04 ms | 715.36 ms | 756.61 ms | 134 | 11 |
| 1 | `RayonOneshot` | 0.11 ms | 0.20 ms | 0.22 ms | 0.44 ms | 631.82 ms | 761.18 ms | 38 | 2 |
| 2 | `RayonOneshot` | 0.11 ms | 0.18 ms | 0.23 ms | 0.33 ms | 633.00 ms | 760.59 ms | 38 | 2 |
| 3 | `RayonOneshot` | 0.11 ms | 0.19 ms | 0.28 ms | 0.36 ms | 633.78 ms | 760.70 ms | 38 | 2 |
| 4 | `RayonOneshot` | 0.08 ms | 0.20 ms | 0.25 ms | 0.25 ms | 636.35 ms | 760.67 ms | 38 | 2 |
| 5 | `RayonOneshot` | 0.08 ms | 0.18 ms | 0.22 ms | 0.24 ms | 631.57 ms | 760.57 ms | 38 | 2 |

### Two Non-Obvious Observations from the Data

1. **Why `SpawnBlocking` has lower `p50` (`0.01 ms`) than `RayonOneshot` (`0.08–0.11 ms`) yet 15× worse `p99` (`2.76–3.95 ms` vs. `0.22–0.28 ms`) on 4 vCPUs:** Under `RayonOneshot`, only 2 of the 4 vCPUs are occupied, so the remaining 2 vCPUs frequently enter idle/HLT between 5 ms pings and incur ~80–110 µs KVM wakeup latency on the median ping — but never contend for a core, keeping `p99` tightly bounded under 0.3 ms. Under `SpawnBlocking`, 8 active threads saturate all 4 vCPUs (no idle wakeup when a core happens to preempt cleanly, giving ~10 µs `p50`), but when all 4 vCPUs are occupied by blocking threads, `HeartbeatActor` waits an OS scheduler quantum (~3–4 ms, up to 9.67 ms).
2. **Wall-clock `burn_cpu_ms` under oversubscription:** Because `burn_cpu_ms(40)` spins until 40 ms of *wall-clock* `Instant::now()` time has elapsed (as specified in the prompt), oversubscribed `SpawnBlocking` threads complete more wall-clock bursts per second (`131–136` bursts in ~750 ms at `N = 8`, and `1,335–1,774` bursts at `N = 256`) than `RayonOneshot` (`38` bursts in ~761 ms at `N = 8`, `286` bursts in ~5,726 ms at `N = 256`) — not because they did more total CPU work, but because each oversubscribed burst only received a fraction of a core during its 40 ms wall-clock window while `RayonOneshot` gave each burst a dedicated core for the full 40 ms.

---

## Non-Default 256-Burst Oversubscription Measurement (`remote-linux-kvm-4vcpu`)

Command: `cargo test --release -- --ignored --nocapture` (inside `prototypes/c7_cpu_starvation/`, commit `eea9c6f`). Run 3 times sequentially.

### Summary Spread (Min – Max across 3 runs, `remote-linux-kvm-4vcpu`)

| Mode | Concurrency | p50 (ms) | p95 (ms) | p99 (ms) | Max (ms) | Probe Wall (ms) | Compute Wall (ms) | Bursts Completed | Pings During Compute | Distinct Threads |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|---:|
| `SpawnBlocking` | 256 | 0.01 – 4.01 | 9.80 – 12.24 | 34.77 – 71.32 | 39.19 – 100.00 | 1367.97 – 1972.00 | 1556.67 – 2017.95 | 1335 – 1774 | 100/100 (in-flight: 100/100) | 297 – 488 |
| `RayonOneshot` | 256 | 0.03 – 0.10 | 0.17 – 0.21 | 0.23 – 0.25 | 0.23 – 0.29 | 628.42 – 634.64 | 5723.99 – 5729.35 | 286 – 286 | 100/100 (in-flight: 100/100) | 2 – 2 |

### Per-Run Numbers (`remote-linux-kvm-4vcpu`)

| Run | Mode | p50 | p95 | p99 | Max | Probe Wall | Compute Wall | Bursts | Distinct Threads |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | `SpawnBlocking` | 4.01 ms | 9.85 ms | 71.32 ms | 100.00 ms | 1972.00 ms | 2017.95 ms | 1774 | 488 |
| 2 | `SpawnBlocking` | 0.01 ms | 12.24 ms | 36.25 ms | 39.19 ms | 1367.97 ms | 1556.67 ms | 1335 | 297 |
| 3 | `SpawnBlocking` | 4.00 ms | 9.80 ms | 34.77 ms | 70.91 ms | 1503.66 ms | 1674.30 ms | 1373 | 318 |
| 1 | `RayonOneshot` | 0.10 ms | 0.20 ms | 0.25 ms | 0.29 ms | 634.64 ms | 5729.35 ms | 286 | 2 |
| 2 | `RayonOneshot` | 0.05 ms | 0.17 ms | 0.23 ms | 0.24 ms | 632.77 ms | 5725.70 ms | 286 | 2 |
| 3 | `RayonOneshot` | 0.03 ms | 0.21 ms | 0.23 ms | 0.23 ms | 628.42 ms | 5723.99 ms | 286 | 2 |

---

## Quoted Test Output (`remote-linux-kvm-4vcpu`)

### Representative Default Run (Run 1 of 5)

```text
running 3 tests
test tests::benchmark_256_bursts_spawn_blocking_vs_rayon ... ignored, non-default 256-burst oversubscription measurement (run with --ignored --nocapture)
test tests::latency_stats_percentiles_are_exact ... ok
Machine: os="Ubuntu 24.04.5 LTS (Linux 6.18.65)" arch=x86_64 cpu="Intel(R) Xeon(R) CPU @ 2.30GHz" available_parallelism=4 container=false (virt:kvm)
Config: tokio_workers=2, concurrency=8, burst_ms=40, pings=100, ping_interval_ms=5, rayon_threads=2, probe_location=block_on_thread

Mode           | Heartbeat p50 | Heartbeat p95 | Heartbeat p99 | Heartbeat Max | Total Compute Wall Time
--------------------------------------------------------------------------------------------------------
InlineTokio    |      40.02 ms |      80.11 ms |     160.04 ms |     160.09 ms |             13528.62 ms
SpawnBlocking  |       0.01 ms |       0.07 ms |       2.76 ms |       4.04 ms |               746.89 ms
RayonOneshot   |       0.11 ms |       0.20 ms |       0.22 ms |       0.44 ms |               761.18 ms

Mode           | Concurrency | Probe Wall Time | Bursts Completed |       Pings During Compute | Distinct Threads
----------------------------------------------------------------------------------------------------------------
InlineTokio    |           8 |     13487.36 ms |              676 | 100/100 (in-flight: 100/100) |                2
SpawnBlocking  |           8 |       706.12 ms |              135 | 100/100 (in-flight: 100/100) |               10
RayonOneshot   |           8 |       631.82 ms |               38 | 100/100 (in-flight: 100/100) |                2

test tests::benchmark_starvation_vs_spawn_blocking_vs_rayon ... ok

test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 15.05s
```

### Representative 256-Burst Run (Run 1 of 3)

```text
running 1 test
Machine: os="Ubuntu 24.04.5 LTS (Linux 6.18.65)" arch=x86_64 cpu="Intel(R) Xeon(R) CPU @ 2.30GHz" available_parallelism=4 container=false (virt:kvm)
Config (256-burst oversubscription): tokio_workers=2, concurrency=256, burst_ms=40, pings=100, ping_interval_ms=5, rayon_threads=2, probe_location=block_on_thread

Mode           | Heartbeat p50 | Heartbeat p95 | Heartbeat p99 | Heartbeat Max | Total Compute Wall Time
--------------------------------------------------------------------------------------------------------
SpawnBlocking  |       4.01 ms |       9.85 ms |      71.32 ms |     100.00 ms |              2017.95 ms
RayonOneshot   |       0.10 ms |       0.20 ms |       0.25 ms |       0.29 ms |              5729.35 ms

Mode           | Concurrency | Probe Wall Time | Bursts Completed |       Pings During Compute | Distinct Threads
----------------------------------------------------------------------------------------------------------------
SpawnBlocking  |         256 |      1972.00 ms |             1774 | 100/100 (in-flight: 100/100) |              488
RayonOneshot   |         256 |       634.64 ms |              286 | 100/100 (in-flight: 100/100) |                2

test tests::benchmark_256_bursts_spawn_blocking_vs_rayon ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 7.82s
```

---

## Deviations from Prompt & Repository Rules Check

### Deviations from the Maintainer's Prompt

1. **Standalone crate (per preamble):** Created an isolated standalone crate with its own `[workspace]`, `Cargo.toml`, `Cargo.lock`, and `.gitignore` under `prototypes/c7_cpu_starvation/` instead of modifying the repository's workspace `Cargo.toml`, `Cargo.lock`, `Justfile`, or product crates.
2. **Stop-flag compute loop with per-burst `yield_now().await` in `InlineTokio`:** Each compute task loops `while !stop.load(Ordering::Acquire)` until the 100-ping probe finishes, guaranteeing 100/100 pings observe live CPU contention across all modes and host core counts. In `InlineTokio`, each 40 ms `burn_cpu_ms(40)` burst runs with zero `.await` inside it, followed by `tokio::task::yield_now().await` at the burst boundary (matching the per-burst `.await` boundary of `spawn_blocking(...).await` and `oneshot_rx.await`, and preventing deadlock on the stop flag while still saturating both worker threads for 40 ms–160 ms per ping).
3. **Channel message type:** The prompt simultaneously mentions `mpsc::Receiver<oneshot::Sender<Instant>>` and `Ping(reply_tx)`. The implementation uses `mpsc::Receiver<oneshot::Sender<Instant>>` directly so it matches the explicit type signature with zero wrapper boilerplate.
4. **Additional printed diagnostics & ignored 256-burst test (per preamble):** Added machine detection output, a second table with concurrency, probe wall time, bursts completed, pings during compute (active tasks and bursts in flight), and distinct OS thread count, plus an `#[ignore]`d `benchmark_256_bursts_spawn_blocking_vs_rayon` test. All 5 prompt assertions remain unchanged in the default test.
5. **Crate versions:** `rayon = "1.12"` resolved cleanly to `rayon 1.12.0` (no API mismatch), and `tokio = "1"` resolved to `tokio 1.54.2`.

### Repository Product-Crate Rules Check

- **`unsafe` code:** **None.** Zero `unsafe` blocks anywhere in `prototypes/c7_cpu_starvation/`.
- **Product-crate clippy rules (`clippy.toml` in repo root):** If `cargo clippy --all-targets -- -D warnings` is run inside `prototypes/c7_cpu_starvation/`, Clippy inherits the repository root's `clippy.toml` and flags:
  - `std::collections::HashSet` (`disallowed-types`: repo prefers `BTreeSet` for deterministic iteration). Used `HashSet<ThreadId>` here because `std::thread::ThreadId` does not implement `Ord` in `std`, and we only read `.len()`.
  - `assert!` / `assert_eq!` (`disallowed-macros`: repo forbids panicking assertions outside tests, and `clippy.toml` applies globally without `#[expect]` overrides in standalone prototype code). Used in `LatencyStats::from_samples`, `run_load_scenario_with_concurrency`, and the test module.
  - `excessive-nesting` in two helper blocks (`detect_container_status` and the compute-task dispatch loop).
- **Dependencies:** `tokio` and `rayon` are confined to `prototypes/c7_cpu_starvation/Cargo.toml` and `prototypes/c7_cpu_starvation/Cargo.lock`, with no changes to the repository's workspace manifests or lockfiles.

---

## What Could Not Be Tested

- **Bare-metal / high-core-count macOS behavior:** This environment is a 4-vCPU Linux KVM VM (`x86_64`). On a higher-core Apple Silicon macOS host (e.g., 8–16 cores), `SpawnBlocking` at `N = 8` will not oversubscribe physical cores (so its `p99` at `N = 8` may be much closer to `RayonOneshot`), while `N = 256` will still oversubscribe heavily.
- **Spawned probe (in-runtime actor-to-actor) vs. `block_on` probe:** Only the `block_on` probe placement was executed in the automated suite; spawning the probe onto the 2 worker threads would add probe-wakeup latency on top of actor latency in `InlineTokio`.
- **Debug profile (`cargo test` without `--release`):** Only `--release` was benchmarked, per the gate command.
- **CPU-time-bounded (work-fixed) burn loop:** `burn_cpu_ms` spins on wall-clock `Instant::now()` per the prompt, which measures scheduling latency faithfully under contention but does not measure fixed-work throughput under oversubscription.

---

## Local macOS results (manager)

_To be filled by the manager after running `cargo test --release -- --nocapture` (and optionally `cargo test --release -- --ignored --nocapture`) locally on macOS._
