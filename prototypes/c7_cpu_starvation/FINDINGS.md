# Prototype c7 Findings: Tokio Cooperative Starvation vs. `spawn_blocking` vs. `rayon`

## Summary (manager)

This is a findings-only spike. It adopts no design and the branch is never merged. Figures are milliseconds, labelled *remote* (the builder's 4-vCPU Linux KVM machine) or *local* (the manager's 18-core macOS machine, under heavy outside load); the full tables and the machines are below. The code measured is `19c2dda`.

**Hypothesis 1, inline CPU work starves the actor: held as asserted, and the assertion understates it.**

- With a caller outside the runtime and a yield between bursts (the default test), heartbeat round-trip p99 went from 0.27 to 0.43 idle to 80 to 160 loaded (remote), and from 0.04 to 0.47 to 60 to 160 (local). The prompt's `>= 30 ms` assertion passed 5 of 5 remotely and 10 of 10 locally.
- The round-trip figure only sees the starvation in that arrangement. With the caller spawned onto the same two workers, round-trip p99 stayed at 0.04 or less (remote) and 4.82 or less (local), and the damage moved to the caller's own timer, 195 to 254 late at p99. The prompt's assertion would have failed there while the runtime was just as starved.
- In the prompt's literal shape (bursts back to back with no yield), one to three pings were sent in the 800 to 960 ms the load ran, where 160 or more were due, and the round trip never rose above 2.81. A latency probe that cannot send does not record the stall.

**Hypothesis 2, `spawn_blocking`: held. The latency claim held at 8 tasks, where the prompt states it; at 256 tasks with no gate it did not, which is the oversubscription the hypothesis and the prompt's closing note predict; the semaphore clause held.**

- At 8 tasks, round-trip p99 was 2.92 to 4.09 (remote) and 0.04 to 0.06 (local), under the 15 ms ceiling in every run.
- At 256 tasks with no gate, p99 was 13.82 to 95.94 (remote, over 15 in 2 of 3 runs) and 15.38 to 116.60 (local, over 15 in 3 of 3), with up to 256 bursts burning at once and up to 512 threads, which is Tokio's default cap on the blocking pool (*read*). Later runs, in the addendum at the end, bring this to over 15 in 5 of 6 remote runs and 12 of 13 local runs.
- Behind a 2-permit semaphore at 256 tasks, p99 was 0.12 to 0.27 (remote) and 0.05 to 0.12 (local), with never more than 2 bursts burning.

**Hypothesis 3, bounded rayon pool with a oneshot reply: held at 8 and at 256 tasks, on both machines.**

- Round-trip p99 was 0.18 to 0.44 (remote) and 0.05 to 0.14 (local). The pool ran exactly 2 compute threads in every run.
- One cost showed up that the hypothesis does not mention: at 256 tasks the pool took 5.1 to 6.1 seconds to finish after the load was told to stop, because every closure was already queued and nothing cancels them. The semaphore-gated `spawn_blocking` stopped in 4 to 38 ms.

**Raw remote output:** the remote figures in this summary are the builder's tables. Unedited output from a later remote rerun is committed under `runs/linux/` and agrees with them; see the addendum at the end.

**Not tested:** a fixed-work throughput comparison (the burn is wall-clock bounded, so burst counts are not throughput); a victim doing real socket I/O; any runtime other than two workers on `tokio 1.54.2`; the scheduler knobs (`global_queue_interval`, `event_interval`, `disable_lifo_slot`); the debug profile; bare-metal Linux. The scheduler explanations are read from Tokio's documentation and source, not instrumented. The prototype needed no `unsafe`.

---

## Test Machine

All measurements in the sections from here to `## Local macOS results (manager)` (except the explicitly cited local macOS figure from `reviews/review-1.md`) were recorded by the builder on:

- **Machine label:** `remote-linux-kvm-4vcpu`
- **OS:** Ubuntu 24.04.5 LTS (`Linux 6.18.65`, `x86_64`)
- **CPU:** `Intel(R) Xeon(R) CPU @ 2.30GHz`
- **Core count seen by process (`std::thread::available_parallelism()`):** `4`
- **Container / virtualization:** Not a container (`/.dockerenv`, `/run/.containerenv`, and `/proc/1/cgroup` container markers are absent; `systemd-detect-virt` reports `kvm`, i.e., a remote KVM virtual machine).
- **Toolchain & crate versions:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `tokio 1.54.2`, `rayon 1.12.0` (pinned in `prototypes/c7_cpu_starvation/Cargo.lock`).
- **Code commit measured:** `19c2dda`

---

## Hypothesis Verdicts (Per Clause)

### Hypothesis 1 — Starvation (Inline CPU)

- **Clause 1a — Unloaded baseline is sub-millisecond:** **Held** (`remote-linux-kvm-4vcpu`, `Idle`, 5 runs).
  - Full RTT `p50` `0.18 – 0.19 ms`, `p99` `0.27 – 0.43 ms`, `max` `0.27 – 0.80 ms`; mailbox wait (`Send->Reply`) `p99` `0.20 – 0.26 ms`; caller resumption (`Reply->Res`) `p99` `0.12 – 0.23 ms`.
- **Clause 1b — Inline 40 ms bursts saturate the 2-worker Tokio pool and drive `HeartbeatActor` p99 into tens of milliseconds (`>= 30 ms`):** **Held (with placement and yield scope noted)** (`remote-linux-kvm-4vcpu`, 5 default runs + 3 spawned-probe runs + 3 unyielding runs).
  - **Default (`block_on` probe, yielding between 40 ms bursts — the mild inline case):** Full RTT `p99` rose from `0.27 – 0.43 ms` (`Idle`) to `80.10 – 160.13 ms` (`max` `160.10 – 160.13 ms`), satisfying `>= 30 ms` in 5/5 runs. The three-part split confirms the delay is genuinely actor mailbox wait: `Send->Reply p99` was `79.97 – 159.94 ms` (`max` `159.94 – 159.97 ms`), while `Reply->Res p99` stayed `0.16 – 0.34 ms`. Timer delivery was also starved (`Timer Late p99` `154.08 – 155.05 ms`). Peak simultaneous burning and distinct compute threads were both `2`, with `100/100` pings sent while `1–2` (mean `1.99 – 2.00`) bursts were burning.
  - **Unyielding literal inline shape (`block_on` probe, 8 tasks × 5 back-to-back 40 ms bursts, zero `.await` between bursts):** Worse blackout than the mild default case. Across 3 runs, only `1 – 2` pings completed in ~800 ms (vs. ~160 expected at 5 ms cadence), because `Timer Late` hit `794.19 – 794.31 ms` while both workers ran all 40 bursts back-to-back.
  - **Spawned probe (`tokio::spawn` onto the 2 workers, 3 runs):** Full RTT `p99` dropped to `0.03 – 0.04 ms` (`Send->Reply p99` `0.03 – 0.04 ms`, `Reply->Res p99` `0.00 – 0.01 ms`), while starvation moved entirely into `Timer Late` (`p99` `195.10 – 197.84 ms`, `max` `195.11 – 235.11 ms`). Thus the prompt's `inline_stats.p99 >= 30 ms` RTT assertion depends on the probe not riding the worker-local LIFO slot.

### Hypothesis 2 — Offload Fix A (`tokio::task::spawn_blocking`)

- **Clause 2a — Keeps `HeartbeatActor` p99 low (`< 10 ms` target / `< 15 ms` ceiling / `< InlineTokio.p99 / 3`) while CPU bursts run concurrently:** **Partly held — Held at `N = 8`, Failed at `N = 256` without a semaphore.**
  - **At `N = 8` (`remote-linux-kvm-4vcpu`, 5 runs):** **Held.** Full RTT `p99` was `2.92 – 4.09 ms` (`Send->Reply p99` `2.88 – 4.08 ms`, `Reply->Res p99` `0.02 – 0.05 ms`, `Timer Late p99` `4.80 – 6.98 ms`), below both `10 ms` and `15 ms`, with `InlineTokio.p99 / SpawnBlocking.p99` between `19.6×` and `54.8×` (well above `3×`). Peak simultaneous burning was `8` in all 5 runs (`Burn@Send` min `4–6`, mean `7.52 – 7.75`, `100/100` > 0).
  - **At `N = 256` without gating (`remote-linux-kvm-4vcpu`, 3 runs):** **Failed.** Full RTT `p99` climbed to `13.82 – 95.94 ms` (`max` `72.06 – 120.00 ms`; `Send->Reply p99` `9.83 – 71.96 ms`; `Reply->Res p99` `4.01 – 19.96 ms`; `Timer Late p99` `12.11 – 150.58 ms`), exceeding the `10 ms` hypothesis threshold in 3/3 runs and exceeding the `15 ms` ceiling in 2/3 runs (at earlier commit `eea9c6f` it was `34.77 – 71.32 ms` in 3/3 runs). As noted in `reviews/review-1.md`, `SpawnBlocking` at `N = 256` also failed the low-latency claim on the manager's local 18-core macOS machine (`69.20 ms` in one run with `380` distinct threads).
- **Clause 2b — High concurrency oversubscribes OS threads beyond a fixed CPU budget (within Tokio's documented blocking cap):** **Held** (`remote-linux-kvm-4vcpu`, 5 default runs + 3 `N = 256` runs).
  - *Read (`tokio 1.54.2`, `tokio::runtime::Builder::max_blocking_threads` docs):* Tokio's blocking pool is **not** literally unbounded; it defaults to a cap of `512` blocking threads (not counting async worker threads), while the task queue itself applies no backpressure. A cap of 512 is far above any typical CPU core budget.
  - **Measured:** At `N = 8`, `SpawnBlocking` reached `Peak Burning = 8` with `10 – 12` cumulative distinct threads. At `N = 256`, `SpawnBlocking` reached `Peak Burning = 153 – 256` simultaneous burning bursts (`Burn@Send` mean `71.53 – 216.25`) and `292 – 512` cumulative distinct OS threads — hitting Tokio's documented 512 cap in Run 1.
- **Clause 2c — Semaphore mitigation ("unless gated by a semaphore"):** **Held** (`remote-linux-kvm-4vcpu`, `SpawnBlockingS2`, `N = 256` with 2-permit `tokio::sync::Semaphore`, 3 runs).
  - Acquiring a permit from a 2-permit `tokio::sync::Semaphore` before `spawn_blocking` and releasing it when the burst ends capped `Peak Burning` strictly at `2` (`Distinct Threads` `2 – 3`, `Burn@Send` mean `1.94 – 1.98`, `97–99/100` > 0) and restored full RTT `p99` to `0.12 – 0.27 ms` (`Send->Reply p99` `0.08 – 0.19 ms`, `Reply->Res p99` `0.06 – 0.13 ms`, `Timer Late p99` `1.88 – 5.04 ms`, `Drain Wall` `4.09 – 20.37 ms`). One run had a single `5.25 ms` `Reply->Res` `max` outlier (`max` RTT `5.31 ms`).

### Hypothesis 3 — Offload Fix B (`rayon::ThreadPool::spawn` + `tokio::sync::oneshot`)

- **Clause 3a — Keeps `HeartbeatActor` p99 low (`< 10 ms` target / `< 15 ms` ceiling / `< InlineTokio.p99 / 3`) while CPU bursts run concurrently:** **Held** at both `N = 8` and `N = 256` (`remote-linux-kvm-4vcpu`).
  - **At `N = 8` (5 default runs):** Full RTT `p99` `0.18 – 0.35 ms` (`max` `0.21 – 0.40 ms`; `Send->Reply p99` `0.14 – 0.23 ms`; `Reply->Res p99` `0.05 – 0.12 ms`; `Timer Late p99` `1.57 – 1.74 ms`) — matching `Idle` (`0.27 – 0.43 ms`), with `InlineTokio.p99 / RayonOneshot.p99` between `228.9×` and `889.4×`.
  - **At `N = 256` (3 ignored runs):** Full RTT `p99` `0.26 – 0.44 ms` (`max` `0.29 – 0.54 ms`; `Send->Reply p99` `0.16 – 0.18 ms`; `Reply->Res p99` `0.11 – 0.25 ms`; `Timer Late p99` `1.61 – 2.04 ms`).
- **Clause 3b — Caps compute OS threads at the fixed compute budget (2 threads):** **Held** (`remote-linux-kvm-4vcpu`).
  - In all 5 default runs (`N = 8`), all 3 `N = 256` runs, and all 3 spawned-probe runs, `RayonOneshot` recorded `Peak Burning = 2` and `Distinct Threads = 2` (`Burn@Send` mean `1.99 – 2.00`, `100/100` > 0). Note this caps the *compute* pool's OS threads at 2 (not total process threads, since the process also runs the 2 Tokio async workers and test/caller threads).

---

## Probe Placement, Queueing, and Measured Spawned-Probe Behavior

In the default test, `HeartbeatActor` is spawned via `tokio::spawn` onto the dedicated 2-worker runtime while `run_heartbeat_probe` executes on the **`rt.block_on` caller thread**. The two placements (`block_on` vs. `tokio::spawn` onto the 2 workers) were both measured at commit `19c2dda` and behave very differently:

- **External `block_on` probe (default test, 5 runs):** `InlineTokio` produced `Send->Reply p99 = 79.97 – 159.94 ms` (`RTT p99 = 80.10 – 160.13 ms`), `Reply->Res p99 = 0.16 – 0.34 ms`, and `Timer Late p99 = 154.08 – 155.05 ms`.
  - *Read (`tokio 1.54.2`, `tokio::runtime::Builder::global_queue_interval` docs):* Tokio's multi-threaded scheduler maintains worker-local task queues and a global queue for incoming tasks, polling the global queue periodically based on scheduler ticks (one tick roughly corresponds to one task `poll`).
  - *Inference:* Because `block_on` sits outside the 2 worker threads, waking `HeartbeatActor` from `block_on` injects `HeartbeatActor` into the global queue rather than a worker's LIFO slot; with both workers occupied by 40 ms non-yielding bursts (and 6 additional CPU tasks in the run queues), `HeartbeatActor` waits whole 40 ms burst multiples (`~40 / 80 / 160 ms`) before being polled. Once `HeartbeatActor` sends on the `oneshot`, the `block_on` thread resumes quickly (`Reply->Res p99 <= 0.34 ms`).
- **Spawned probe on the 2 workers (`benchmark_spawned_probe_all_modes`, 3 runs):** `InlineTokio` produced `RTT p99 = 0.03 – 0.04 ms` (`Send->Reply p99 = 0.03 – 0.04 ms`, `Reply->Res p99 = 0.00 – 0.01 ms`), while `Timer Late p99` jumped to **`195.10 – 197.84 ms`** (`max` `195.11 – 235.11 ms`) and `Probe Wall` stretched to `11,445 – 14,847 ms`.
  - *Read (`tokio 1.54.2`, `tokio::runtime::Builder::disable_lifo_slot` docs):* Tokio's multi-threaded scheduler includes a LIFO slot heuristic per worker for message-passing patterns, polling the last task scheduled by that worker immediately next.
  - *Inference:* When the probe task is itself on a worker thread, it pays the starvation before waking from `sleep(5ms)` (hence `Timer Late = 195 – 235 ms` and `Burn@Send avg = 0.99 – 1.00`, because the probe occupies one of the 2 workers while sending). Once the probe runs and sends a ping, `HeartbeatActor` is placed in that worker's LIFO slot and runs immediately next, returning the reply into the probe's LIFO slot within tens of microseconds.

---

## Important Note on Wall Time and Burst Counts

`Total Compute Wall Time` and `Bursts Completed` are **not throughput comparisons** across modes:

- Because compute tasks loop until the 100-ping probe finishes, any mode with a slower probe runs compute for much longer and completes more bursts (`InlineTokio` ran for `9.6 – 14.7 s` and completed `482 – 734` bursts solely because its starved probe took `9.6 – 14.6 s`).
- `Total Compute Wall Time` equals `Warmup + Probe Wall + Drain Wall`. In `RayonOneshot` at `N = 256`, `Total Compute Wall Time` was `~5.76 s` because all 256 tasks submitted closures into Rayon's queue before `stop` was set, producing `Drain Wall = ~5.12 s` after the `~0.64 s` probe ended. By contrast, `SpawnBlockingS2` gated task submission behind the 2-permit semaphore, so waiting tasks exited immediately upon `stop` (`Drain Wall = 4.09 – 20.37 ms`).
- Because `burn_cpu_ms(40)` spins on wall-clock `Instant::now()` (per the prompt), oversubscribed `SpawnBlocking` threads finish more wall-clock bursts per second while doing less arithmetic per burst when descheduled. **No fixed-work throughput comparison was run.**

---

## Spread Across 5 Default Runs (`remote-linux-kvm-4vcpu`, commit `19c2dda`)

Command: `cargo test --release -- --nocapture` inside `prototypes/c7_cpu_starvation/`. All 5 runs exited 0 and satisfied all 5 prompt assertions.

### Summary Spread — RTT & Three-Part Split (Min – Max across 5 runs, `remote-linux-kvm-4vcpu`)

| Mode | RTT p50 (ms) | RTT p95 (ms) | RTT p99 (ms) | RTT Max (ms) | Timer Late p50 / p99 / max (ms) | Send->Reply p50 / p99 / max (ms) | Reply->Res p50 / p99 / max (ms) |
|---|---:|---:|---:|---:|---:|---:|---:|
| `Idle` | 0.18 – 0.19 | 0.24 – 0.30 | 0.27 – 0.43 | 0.27 – 0.80 | 1.31–1.35 / 1.47–1.55 / 1.52–1.69 | 0.12–0.13 / 0.20–0.26 / 0.21–0.54 | 0.05–0.05 / 0.12–0.23 / 0.14–0.26 |
| `InlineTokio` | 1.11 – 40.04 | 39.52 – 80.10 | 80.10 – 160.13 | 160.10 – 160.13 | 73.85–115.02 / 154.08–155.05 / 154.77–155.12 | 1.03–39.90 / 79.97–159.94 / 159.94–159.97 | 0.09–0.15 / 0.16–0.34 / 0.20–0.54 |
| `SpawnBlocking` | 0.01 – 0.04 | 0.05 – 3.86 | 2.92 – 4.09 | 4.02 – 5.79 | 1.10–1.16 / 4.80–6.98 / 4.86–8.92 | 0.01–0.03 / 2.88–4.08 / 3.99–5.75 | 0.00–0.01 / 0.02–0.05 / 0.03–0.12 |
| `RayonOneshot` | 0.02 – 0.12 | 0.13 – 0.23 | 0.18 – 0.35 | 0.21 – 0.40 | 1.17–1.30 / 1.57–1.74 / 1.61–1.89 | 0.02–0.08 / 0.14–0.23 / 0.14–0.31 | 0.01–0.03 / 0.05–0.12 / 0.08–0.14 |

### Summary Spread — Timing Phases, Active Burning & Concurrency (Min – Max across 5 runs, `remote-linux-kvm-4vcpu`)

| Mode | Conc | Warmup (ms) | Probe Wall (ms) | Drain Wall (ms) | Total Compute Wall (ms) | Bursts | Burn@Send min / avg | Burn>0 / Pings | Peak Burning | Distinct Threads |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `Idle` | 0 | 0.00 | 646.00 – 651.41 | 0.00 | 0.00 | 0 | 0 / 0.00 | 0/100 | 0 | 0 |
| `InlineTokio` | 8 | 1.10 – 1.17 | 9606.03 – 14647.25 | 39.96 – 40.10 | 9647.27 – 14688.39 | 482 – 734 | 1–2 / 1.99–2.00 | 100/100 | 2 – 2 | 2 – 2 |
| `SpawnBlocking` | 8 | 8.89 – 22.58 | 675.91 – 723.17 | 29.59 – 40.09 | 721.86 – 777.64 | 130 – 140 | 4–6 / 7.52–7.75 | 100/100 | 8 – 8 | 10 – 12 |
| `RayonOneshot` | 8 | 1.10 – 1.20 | 620.25 – 635.74 | 123.73 – 139.30 | 760.62 – 760.77 | 38 – 38 | 1–2 / 1.99–2.00 | 100/100 | 2 – 2 | 2 – 2 |

### Per-Run Default Numbers (`remote-linux-kvm-4vcpu`, commit `19c2dda`)

| Run | Mode | RTT p50 | RTT p95 | RTT p99 | RTT Max | Timer Late p99 | Send->Reply p99 | Reply->Res p99 | Warmup | Probe Wall | Drain Wall | Bursts | Burn@Send min/avg | Peak/Thr |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | `Idle` | 0.19 ms | 0.29 ms | 0.34 ms | 0.37 ms | 1.52 ms | 0.26 ms | 0.12 ms | 0.00 ms | 648.04 ms | 0.00 ms | 0 | 0 / 0.00 | 0 / 0 |
| 2 | `Idle` | 0.19 ms | 0.30 ms | 0.34 ms | 0.37 ms | 1.55 ms | 0.20 ms | 0.14 ms | 0.00 ms | 651.41 ms | 0.00 ms | 0 | 0 / 0.00 | 0 / 0 |
| 3 | `Idle` | 0.18 ms | 0.29 ms | 0.43 ms | 0.80 ms | 1.55 ms | 0.22 ms | 0.23 ms | 0.00 ms | 648.50 ms | 0.00 ms | 0 | 0 / 0.00 | 0 / 0 |
| 4 | `Idle` | 0.18 ms | 0.24 ms | 0.27 ms | 0.27 ms | 1.47 ms | 0.21 ms | 0.13 ms | 0.00 ms | 646.00 ms | 0.00 ms | 0 | 0 / 0.00 | 0 / 0 |
| 5 | `Idle` | 0.19 ms | 0.28 ms | 0.33 ms | 0.34 ms | 1.55 ms | 0.23 ms | 0.14 ms | 0.00 ms | 650.04 ms | 0.00 ms | 0 | 0 / 0.00 | 0 / 0 |
| 1 | `InlineTokio` | 40.04 ms | 80.10 ms | 160.09 ms | 160.11 ms | 155.05 ms | 159.93 ms | 0.29 ms | 1.11 ms | 14288.56 ms | 40.02 ms | 716 | 1 / 1.99 | 2 / 2 |
| 2 | `InlineTokio` | 40.02 ms | 80.07 ms | 160.07 ms | 160.11 ms | 154.83 ms | 159.93 ms | 0.23 ms | 1.10 ms | 13567.68 ms | 40.00 ms | 680 | 2 / 2.00 | 2 / 2 |
| 3 | `InlineTokio` | 40.03 ms | 80.07 ms | 160.08 ms | 160.12 ms | 154.08 ms | 159.93 ms | 0.34 ms | 1.17 ms | 14647.25 ms | 39.96 ms | 734 | 2 / 2.00 | 2 / 2 |
| 4 | `InlineTokio` | 1.11 ms | 39.52 ms | 80.10 ms | 160.10 ms | 154.97 ms | 79.97 ms | 0.16 ms | 1.14 ms | 9606.03 ms | 40.09 ms | 482 | 2 / 2.00 | 2 / 2 |
| 5 | `InlineTokio` | 40.00 ms | 80.04 ms | 160.13 ms | 160.13 ms | 154.74 ms | 159.94 ms | 0.23 ms | 1.14 ms | 12088.58 ms | 40.10 ms | 606 | 2 / 2.00 | 2 / 2 |
| 1 | `SpawnBlocking` | 0.04 ms | 1.81 ms | 2.92 ms | 4.02 ms | 4.86 ms | 2.88 ms | 0.05 ms | 8.89 ms | 703.62 ms | 36.21 ms | 135 | 6 / 7.63 | 8 / 10 |
| 2 | `SpawnBlocking` | 0.02 ms | 0.08 ms | 3.96 ms | 4.13 ms | 4.90 ms | 3.95 ms | 0.03 ms | 22.58 ms | 694.53 ms | 29.59 ms | 135 | 5 / 7.75 | 8 / 10 |
| 3 | `SpawnBlocking` | 0.02 ms | 3.86 ms | 4.06 ms | 4.93 ms | 6.98 ms | 4.04 ms | 0.05 ms | 14.36 ms | 723.17 ms | 40.09 ms | 140 | 4 / 7.55 | 8 / 12 |
| 4 | `SpawnBlocking` | 0.01 ms | 0.05 ms | 4.09 ms | 5.79 ms | 4.89 ms | 4.08 ms | 0.03 ms | 11.80 ms | 678.89 ms | 37.94 ms | 130 | 5 / 7.52 | 8 / 11 |
| 5 | `SpawnBlocking` | 0.02 ms | 0.35 ms | 4.03 ms | 4.03 ms | 4.80 ms | 4.01 ms | 0.02 ms | 8.91 ms | 675.91 ms | 37.03 ms | 130 | 5 / 7.68 | 8 / 11 |
| 1 | `RayonOneshot` | 0.02 ms | 0.13 ms | 0.18 ms | 0.21 ms | 1.74 ms | 0.14 ms | 0.05 ms | 1.20 ms | 620.25 ms | 139.30 ms | 38 | 2 / 2.00 | 2 / 2 |
| 2 | `RayonOneshot` | 0.11 ms | 0.19 ms | 0.21 ms | 0.21 ms | 1.72 ms | 0.16 ms | 0.10 ms | 1.17 ms | 634.96 ms | 124.54 ms | 38 | 1 / 1.99 | 2 / 2 |
| 3 | `RayonOneshot` | 0.08 ms | 0.19 ms | 0.23 ms | 0.23 ms | 1.61 ms | 0.16 ms | 0.10 ms | 1.10 ms | 633.73 ms | 125.79 ms | 38 | 2 / 2.00 | 2 / 2 |
| 4 | `RayonOneshot` | 0.12 ms | 0.23 ms | 0.35 ms | 0.40 ms | 1.70 ms | 0.23 ms | 0.12 ms | 1.13 ms | 635.74 ms | 123.73 ms | 38 | 2 / 2.00 | 2 / 2 |
| 5 | `RayonOneshot` | 0.12 ms | 0.22 ms | 0.26 ms | 0.29 ms | 1.57 ms | 0.21 ms | 0.11 ms | 1.12 ms | 633.98 ms | 125.51 ms | 38 | 2 / 2.00 | 2 / 2 |

### Conjectures Regarding Observed `SpawnBlocking` vs. `RayonOneshot` Distributions at `N = 8`

- **Conjecture (not measured):** On this 4-vCPU VM, `SpawnBlocking` showed lower `p50` (`0.01 – 0.04 ms`) than `Idle` (`0.18 – 0.19 ms`) and `RayonOneshot` (`0.02 – 0.12 ms`), yet higher `p99` (`2.92 – 4.09 ms` vs. `0.18 – 0.35 ms`). Possible causes include guest vCPU idle/HLT wake-up costs when fewer than 4 vCPUs are saturated versus OS runqueue preemption delays when 8 simultaneous blocking threads (`Peak Burning = 8`, `Distinct Threads = 10–12`) compete for 4 vCPUs. Neither vCPU power states, OS scheduler quanta, per-core occupancy, nor hypervisor steal time were instrumented or measured; these remain conjectures listed under **What Could Not Be Tested**.

---

## Non-Default Ignored Measurements (`remote-linux-kvm-4vcpu`, commit `19c2dda`)

Command: `cargo test --release -- --ignored --nocapture --test-threads=1` inside `prototypes/c7_cpu_starvation/`, run 3 times sequentially.

### A. 256-Burst Oversubscription & 2-Permit Semaphore (`benchmark_256_bursts_spawn_blocking_vs_rayon`, 3 runs)

| Run | Mode | RTT p50 | RTT p95 | RTT p99 | RTT Max | Timer Late p50/p99/max | Send->Reply p50/p99/max | Reply->Res p50/p99/max | Warmup | Probe Wall | Drain Wall | Bursts | Burn@Send min/avg (Burn>0) | Peak / Thr |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | `SpawnBlocking` | 4.00 ms | 29.87 ms | 95.94 ms | 120.00 ms | 7.00 / 150.58 / 159.04 ms | 0.08 / 71.96 / 95.59 ms | 3.91 / 19.96 / 75.89 ms | 8.84 ms | 3050.85 ms | 56.10 ms | 2970 | 12 / 216.25 (100/100) | 256 / 512 |
| 2 | `SpawnBlocking` | 3.98 ms | 8.01 ms | 13.82 ms | 72.06 ms | 3.02 / 12.11 / 86.99 ms | 0.12 / 9.83 / 56.02 ms | 0.05 / 8.11 / 16.04 ms | 28.63 ms | 1453.19 ms | 152.10 ms | 1458 | 8 / 84.93 (100/100) | 159 / 292 |
| 3 | `SpawnBlocking` | 0.01 ms | 9.86 ms | 47.53 ms | 98.10 ms | 2.99 / 37.61 / 108.84 ms | 0.01 / 47.39 / 96.41 ms | 0.01 / 4.01 / 4.01 ms | 16.52 ms | 1408.05 ms | 192.34 ms | 1362 | 9 / 71.53 (100/100) | 153 / 308 |
| 1 | `SpawnBlockingS2` | 0.03 ms | 0.09 ms | 0.12 ms | 0.13 ms | 1.19 / 1.88 / 1.94 ms | 0.01 / 0.08 / 0.09 ms | 0.01 / 0.06 / 0.06 ms | 1.29 ms | 621.59 ms | 20.37 ms | 32 | 0 / 1.94 (97/100) | 2 / 2 |
| 2 | `SpawnBlockingS2` | 0.02 ms | 0.19 ms | 0.25 ms | 5.31 ms | 1.20 / 5.04 / 5.13 ms | 0.02 / 0.15 / 0.18 ms | 0.01 / 0.10 / 5.25 ms | 1.24 ms | 638.30 ms | 4.09 ms | 32 | 0 / 1.96 (98/100) | 2 / 3 |
| 3 | `SpawnBlockingS2` | 0.09 ms | 0.21 ms | 0.27 ms | 0.33 ms | 1.32 / 1.90 / 2.09 ms | 0.07 / 0.19 / 0.20 ms | 0.01 / 0.13 / 0.14 ms | 1.26 ms | 637.36 ms | 4.92 ms | 32 | 0 / 1.98 (99/100) | 2 / 2 |
| 1 | `RayonOneshot` | 0.16 ms | 0.24 ms | 0.26 ms | 0.29 ms | 1.34 / 1.82 / 1.86 ms | 0.08 / 0.17 / 0.18 ms | 0.05 / 0.13 / 0.13 ms | 1.24 ms | 647.14 ms | 5117.16 ms | 288 | 2 / 2.00 (100/100) | 2 / 2 |
| 2 | `RayonOneshot` | 0.13 ms | 0.22 ms | 0.44 ms | 0.54 ms | 1.30 / 2.04 / 3.13 ms | 0.07 / 0.16 / 0.47 ms | 0.05 / 0.25 / 0.33 ms | 0.14 ms | 644.78 ms | 5119.38 ms | 288 | 2 / 2.00 (100/100) | 2 / 2 |
| 3 | `RayonOneshot` | 0.13 ms | 0.22 ms | 0.26 ms | 0.30 ms | 1.32 / 1.61 / 1.67 ms | 0.08 / 0.18 / 0.19 ms | 0.04 / 0.11 / 0.13 ms | 0.20 ms | 642.77 ms | 5122.22 ms | 288 | 2 / 2.00 (100/100) | 2 / 2 |

### B. Spawned Probe on the 2 Tokio Workers (`benchmark_spawned_probe_all_modes`, 3 runs)

| Run | Mode | RTT p50 | RTT p99 | RTT Max | Timer Late p50 / p99 / max | Send->Reply p50 / p99 / max | Reply->Res p50 / p99 / max | Probe Wall | Drain Wall | Burn@Send min/avg | Peak / Thr |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | `Idle` | 0.00 ms | 0.04 ms | 0.04 ms | 1.21 / 1.37 / 1.43 ms | 0.00 / 0.04 / 0.04 ms | 0.00 / 0.00 / 0.00 ms | 622.95 ms | 0.00 ms | 0 / 0.00 | 0 / 0 |
| 2 | `Idle` | 0.00 ms | 0.01 ms | 0.05 ms | 1.18 / 1.38 / 1.39 ms | 0.00 / 0.00 / 0.05 ms | 0.00 / 0.00 / 0.00 ms | 619.83 ms | 0.00 ms | 0 / 0.00 | 0 / 0 |
| 3 | `Idle` | 0.00 ms | 0.01 ms | 0.04 ms | 1.19 / 1.35 / 1.41 ms | 0.00 / 0.00 / 0.04 ms | 0.00 / 0.00 / 0.00 ms | 617.08 ms | 0.00 ms | 0 / 0.00 | 0 / 0 |
| 1 | `InlineTokio` | 0.01 ms | 0.03 ms | 0.08 ms | 155.87 / 195.10 / 195.11 ms | 0.00 / 0.03 / 0.07 ms | 0.00 / 0.00 / 0.03 ms | 14847.27 ms | 40.04 ms | 1 / 1.00 | 2 / 2 |
| 2 | `InlineTokio` | 0.01 ms | 0.03 ms | 0.03 ms | 114.92 / 195.35 / 235.11 ms | 0.00 / 0.03 / 0.03 ms | 0.00 / 0.00 / 0.00 ms | 11445.32 ms | 40.01 ms | 0 / 0.99 | 2 / 2 |
| 3 | `InlineTokio` | 0.01 ms | 0.04 ms | 0.07 ms | 75.49 / 197.84 / 235.10 ms | 0.00 / 0.04 / 0.07 ms | 0.00 / 0.01 / 0.01 ms | 11489.44 ms | 40.06 ms | 1 / 1.00 | 2 / 2 |
| 1 | `SpawnBlocking` | 0.00 ms | 0.01 ms | 0.01 ms | 1.16 / 4.91 / 5.30 ms | 0.00 / 0.00 / 0.00 ms | 0.00 / 0.00 / 0.00 ms | 688.25 ms | 31.85 ms | 5 / 7.55 | 8 / 10 |
| 2 | `SpawnBlocking` | 0.00 ms | 0.01 ms | 0.01 ms | 1.12 / 4.85 / 7.56 ms | 0.00 / 0.00 / 0.00 ms | 0.00 / 0.00 / 0.00 ms | 658.01 ms | 37.11 ms | 5 / 7.63 | 8 / 12 |
| 3 | `SpawnBlocking` | 0.00 ms | 0.00 ms | 0.00 ms | 1.10 / 4.79 / 7.71 ms | 0.00 / 0.00 / 0.00 ms | 0.00 / 0.00 / 0.00 ms | 638.29 ms | 29.48 ms | 5 / 7.59 | 8 / 10 |
| 1 | `RayonOneshot` | 0.00 ms | 0.01 ms | 0.04 ms | 1.18 / 1.39 / 1.74 ms | 0.00 / 0.00 / 0.03 ms | 0.00 / 0.00 / 0.00 ms | 616.19 ms | 141.46 ms | 2 / 2.00 | 2 / 2 |
| 2 | `RayonOneshot` | 0.00 ms | 0.01 ms | 0.05 ms | 1.18 / 1.66 / 1.70 ms | 0.00 / 0.01 / 0.05 ms | 0.00 / 0.00 / 0.00 ms | 616.95 ms | 142.59 ms | 2 / 2.00 | 2 / 2 |
| 3 | `RayonOneshot` | 0.00 ms | 0.03 ms | 0.08 ms | 1.19 / 1.85 / 1.87 ms | 0.00 / 0.03 / 0.08 ms | 0.00 / 0.00 / 0.00 ms | 621.18 ms | 138.36 ms | 2 / 2.00 | 2 / 2 |

### C. Literal Unyielding Inline Workload (`benchmark_unyielding_inline_finite_bursts`, 8 tasks × 5 bursts, 3 runs)

| Run | Pings Completed | RTT p50 / p99 / max | Timer Late p50 / p99 / max | Send->Reply p50 / p99 / max | Reply->Res p50 / p99 / max | Probe Wall | Compute Wall | Bursts | Burn@Send min/avg (Burn>0) | Peak / Thr |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 2 | 0.12 / 0.27 / 0.27 ms | 1.41 / 794.30 / 794.30 ms | 0.07 / 0.17 / 0.17 ms | 0.05 / 0.10 / 0.10 ms | 806.11 ms | 807.21 ms | 40 | 0 / 0.50 (1/2) | 2 / 2 |
| 2 | 1 | 0.11 / 0.11 / 0.11 ms | 794.31 / 794.31 / 794.31 ms | 0.06 / 0.06 / 0.06 ms | 0.05 / 0.05 / 0.05 ms | 799.43 ms | 800.54 ms | 40 | 0 / 0.00 (0/1) | 2 / 2 |
| 3 | 1 | 0.03 / 0.03 / 0.03 ms | 794.19 / 794.19 / 794.19 ms | 0.01 / 0.01 / 0.01 ms | 0.02 / 0.02 / 0.02 ms | 799.22 ms | 800.38 ms | 40 | 1 / 1.00 (1/1) | 2 / 2 |

---

## Quoted Test Output (`remote-linux-kvm-4vcpu`, commit `19c2dda`)

### Representative Default Run (Run 1 of 5)

```text
running 6 tests
test tests::benchmark_256_bursts_spawn_blocking_vs_rayon ... ignored, non-default 256-burst oversubscription & semaphore measurement (run with --ignored --nocapture)
test tests::benchmark_spawned_probe_all_modes ... ignored, non-default spawned-probe measurement (run with --ignored --nocapture)
test tests::benchmark_unyielding_inline_finite_bursts ... ignored, non-default unyielding 8x5 finite inline bursts measurement (run with --ignored --nocapture)
test tests::burning_sample_stats_are_exact ... ok
test tests::latency_stats_percentiles_are_exact ... ok
Machine: os="Ubuntu 24.04.5 LTS (Linux 6.18.65)" arch=x86_64 cpu="Intel(R) Xeon(R) CPU @ 2.30GHz" available_parallelism=4 container=false (virt:kvm)
Config: tokio_workers=2, concurrency=8, burst_ms=40, pings=100, ping_interval_ms=5, rayon_threads=2, probe_location=block_on_thread

Mode             | Heartbeat p50 | Heartbeat p95 | Heartbeat p99 | Heartbeat Max | Total Compute Wall Time
----------------------------------------------------------------------------------------------------------
Idle             |       0.19 ms |       0.29 ms |       0.34 ms |       0.37 ms |                 0.00 ms
InlineTokio      |      40.04 ms |      80.10 ms |     160.09 ms |     160.11 ms |             14329.71 ms
SpawnBlocking    |       0.04 ms |       1.81 ms |       2.92 ms |       4.02 ms |               748.75 ms
RayonOneshot     |       0.02 ms |       0.13 ms |       0.18 ms |       0.21 ms |               760.77 ms

Mode             | Pings |  Timer Late p50/p99/max ms | Send->Reply p50/p99/max ms |  Reply->Res p50/p99/max ms
---------------------------------------------------------------------------------------------------------------
Idle             |   100 |         1.35 / 1.52 / 1.52 |         0.13 / 0.26 / 0.27 |         0.05 / 0.12 / 0.14
InlineTokio      |   100 |   114.97 / 155.05 / 155.11 |    39.90 / 159.93 / 159.95 |         0.15 / 0.29 / 0.47
SpawnBlocking    |   100 |         1.15 / 4.86 / 6.86 |         0.03 / 2.88 / 3.99 |         0.01 / 0.05 / 0.11
RayonOneshot     |   100 |         1.17 / 1.74 / 1.87 |         0.02 / 0.14 / 0.14 |         0.01 / 0.05 / 0.08

Mode             | Conc |     Warmup |   Probe Wall |  Drain Wall | Bursts | Burn@Send min/avg | Burn>0/Pings | Peak/Thr
------------------------------------------------------------------------------------------------------------------------
Idle             |    0 |    0.00 ms |    648.04 ms |     0.00 ms |      0 |          0 / 0.00 |        0/100 |    0 / 0
InlineTokio      |    8 |    1.11 ms |  14288.56 ms |    40.02 ms |    716 |          1 / 1.99 |      100/100 |    2 / 2
SpawnBlocking    |    8 |    8.89 ms |    703.62 ms |    36.21 ms |    135 |          6 / 7.63 |      100/100 |   8 / 10
RayonOneshot     |    8 |    1.20 ms |    620.25 ms |   139.30 ms |     38 |          2 / 2.00 |      100/100 |    2 / 2

test tests::benchmark_starvation_vs_spawn_blocking_vs_rayon ... ok

test result: ok. 3 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 16.50s
```

### Representative Ignored Run (Run 1 of 3)

```text
running 3 tests
test tests::benchmark_256_bursts_spawn_blocking_vs_rayon ... Machine: os="Ubuntu 24.04.5 LTS (Linux 6.18.65)" arch=x86_64 cpu="Intel(R) Xeon(R) CPU @ 2.30GHz" available_parallelism=4 container=false (virt:kvm)
Config (256-burst oversubscription): tokio_workers=2, concurrency=256, burst_ms=40, pings=100, ping_interval_ms=5, semaphore_permits=2, rayon_threads=2, probe_location=block_on_thread

Mode             | Heartbeat p50 | Heartbeat p95 | Heartbeat p99 | Heartbeat Max | Total Compute Wall Time
----------------------------------------------------------------------------------------------------------
SpawnBlocking    |       4.00 ms |      29.87 ms |      95.94 ms |     120.00 ms |              3115.80 ms
SpawnBlockingS2  |       0.03 ms |       0.09 ms |       0.12 ms |       0.13 ms |               643.29 ms
RayonOneshot     |       0.16 ms |       0.24 ms |       0.26 ms |       0.29 ms |              5765.56 ms

Mode             | Pings |  Timer Late p50/p99/max ms | Send->Reply p50/p99/max ms |  Reply->Res p50/p99/max ms
---------------------------------------------------------------------------------------------------------------
SpawnBlocking    |   100 |     7.00 / 150.58 / 159.04 |       0.08 / 71.96 / 95.59 |       3.91 / 19.96 / 75.89
SpawnBlockingS2  |   100 |         1.19 / 1.88 / 1.94 |         0.01 / 0.08 / 0.09 |         0.01 / 0.06 / 0.06
RayonOneshot     |   100 |         1.34 / 1.82 / 1.86 |         0.08 / 0.17 / 0.18 |         0.05 / 0.13 / 0.13

Mode             | Conc |     Warmup |   Probe Wall |  Drain Wall | Bursts | Burn@Send min/avg | Burn>0/Pings | Peak/Thr
------------------------------------------------------------------------------------------------------------------------
SpawnBlocking    |  256 |    8.84 ms |   3050.85 ms |    56.10 ms |   2970 |       12 / 216.25 |      100/100 | 256 / 512
SpawnBlockingS2  |  256 |    1.29 ms |    621.59 ms |    20.37 ms |     32 |          0 / 1.94 |       97/100 |    2 / 2
RayonOneshot     |  256 |    1.24 ms |    647.14 ms |  5117.16 ms |    288 |          2 / 2.00 |      100/100 |    2 / 2

ok
test tests::benchmark_spawned_probe_all_modes ... Machine: os="Ubuntu 24.04.5 LTS (Linux 6.18.65)" arch=x86_64 cpu="Intel(R) Xeon(R) CPU @ 2.30GHz" available_parallelism=4 container=false (virt:kvm)
Config (spawned probe): tokio_workers=2, concurrency=8, burst_ms=40, pings=100, ping_interval_ms=5, rayon_threads=2, probe_location=spawned_on_workers

Mode             | Heartbeat p50 | Heartbeat p95 | Heartbeat p99 | Heartbeat Max | Total Compute Wall Time
----------------------------------------------------------------------------------------------------------
Idle             |       0.00 ms |       0.01 ms |       0.04 ms |       0.04 ms |                 0.00 ms
InlineTokio      |       0.01 ms |       0.01 ms |       0.03 ms |       0.08 ms |             15047.61 ms
SpawnBlocking    |       0.00 ms |       0.01 ms |       0.01 ms |       0.01 ms |               729.78 ms
RayonOneshot     |       0.00 ms |       0.01 ms |       0.01 ms |       0.04 ms |               760.63 ms

Mode             | Pings |  Timer Late p50/p99/max ms | Send->Reply p50/p99/max ms |  Reply->Res p50/p99/max ms
---------------------------------------------------------------------------------------------------------------
Idle             |   100 |         1.21 / 1.37 / 1.43 |         0.00 / 0.04 / 0.04 |         0.00 / 0.00 / 0.00
InlineTokio      |   100 |   155.87 / 195.10 / 195.11 |         0.00 / 0.03 / 0.07 |         0.00 / 0.00 / 0.03
SpawnBlocking    |   100 |         1.16 / 4.91 / 5.30 |         0.00 / 0.00 / 0.00 |         0.00 / 0.00 / 0.00
RayonOneshot     |   100 |         1.18 / 1.39 / 1.74 |         0.00 / 0.00 / 0.03 |         0.00 / 0.00 / 0.00

Mode             | Conc |     Warmup |   Probe Wall |  Drain Wall | Bursts | Burn@Send min/avg | Burn>0/Pings | Peak/Thr
------------------------------------------------------------------------------------------------------------------------
Idle             |    0 |    0.00 ms |    622.95 ms |     0.00 ms |      0 |          0 / 0.00 |        0/100 |    0 / 0
InlineTokio      |    8 |    1.39 ms |  14847.27 ms |    40.04 ms |    751 |          1 / 1.00 |      100/100 |    2 / 2
SpawnBlocking    |    8 |    9.59 ms |    688.25 ms |    31.85 ms |    131 |          5 / 7.55 |      100/100 |   8 / 10
RayonOneshot     |    8 |    1.12 ms |    616.19 ms |   141.46 ms |     38 |          2 / 2.00 |      100/100 |    2 / 2

ok
test tests::benchmark_unyielding_inline_finite_bursts ... Machine: os="Ubuntu 24.04.5 LTS (Linux 6.18.65)" arch=x86_64 cpu="Intel(R) Xeon(R) CPU @ 2.30GHz" available_parallelism=4 container=false (virt:kvm)
Config (unyielding finite inline): tokio_workers=2, concurrency=8, bursts_per_task=5, burst_ms=40, ping_interval_ms=5, probe_location=block_on_thread

Mode             | Heartbeat p50 | Heartbeat p95 | Heartbeat p99 | Heartbeat Max | Total Compute Wall Time
----------------------------------------------------------------------------------------------------------
InlineTokio      |       0.12 ms |       0.27 ms |       0.27 ms |       0.27 ms |               807.21 ms

Mode             | Pings |  Timer Late p50/p99/max ms | Send->Reply p50/p99/max ms |  Reply->Res p50/p99/max ms
---------------------------------------------------------------------------------------------------------------
InlineTokio      |     2 |     1.41 / 794.30 / 794.30 |         0.07 / 0.17 / 0.17 |         0.05 / 0.10 / 0.10

Mode             | Conc |     Warmup |   Probe Wall |  Drain Wall | Bursts | Burn@Send min/avg | Burn>0/Pings | Peak/Thr
------------------------------------------------------------------------------------------------------------------------
InlineTokio      |    8 |    1.09 ms |    806.11 ms |     0.00 ms |     40 |          0 / 0.50 |          1/2 |    2 / 2

ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out; finished in 27.58s
```

---

## Deviations from Prompt & Repository Rules Check

### Deviations from the Maintainer's Prompt

1. **Standalone crate (per preamble):** Isolated standalone crate with its own `[workspace]`, `Cargo.toml`, `Cargo.lock`, and `.gitignore` under `prototypes/c7_cpu_starvation/`, touching nothing in the product crates, workspace manifests, lockfiles, or `Justfile`.
2. **Stop-flag compute loop with per-burst `yield_now().await` in default `InlineTokio`:** Each compute task loops `while !stop.load(Ordering::Acquire)` until the 100-ping probe completes. In default `InlineTokio`, each 40 ms burst has zero `.await` inside it and calls `tokio::task::yield_now().await` between bursts — making the default test the **mild inline case** (the literal unyielding chain is measured separately in `benchmark_unyielding_inline_finite_bursts`).
3. **Channel message type:** Uses `mpsc::Receiver<oneshot::Sender<Instant>>` directly, matching the prompt's explicit receiver type signature.
4. **Extra printed rows, three-part breakdown, and ignored tests (per preamble and `review-1.md`):** Added `Idle` baseline row, three-part ping latency breakdown (`Timer Late`, `Send->Reply`, `Reply->Res`), `Warmup` / `Probe Wall` / `Drain Wall`, `Burn@Send` min/mean, `Peak Burning` vs. `Distinct Threads`, and three `#[ignore]`d measurements (`N = 256` including 2-permit semaphore, spawned probe, and unyielding 8×5 inline). All five prompt assertions remain unchanged in the default test.
5. **Crate versions:** `rayon = "1.12"` resolved to `rayon 1.12.0` and `tokio = "1"` resolved to `tokio 1.54.2`; no API mismatches.

### Repository Product-Crate Rules Check

- **`unsafe` code:** **None.** Zero `unsafe` blocks anywhere in `prototypes/c7_cpu_starvation/`.
- **Product-crate clippy rules (`clippy.toml` at repo root):** The builder reports that running `cargo clippy` inside the prototype inherits the repo root's `clippy.toml` (the manager did not rerun it; the manager read the file and it does contain both rules), which disallows `std::collections::HashSet` (used here for `ThreadId` because `std::thread::ThreadId` does not implement `Ord`) and `assert!` / `assert_eq!` (used in input preconditions, warm-up timeout failure, and tests).
- **Dependencies:** Confined strictly to `prototypes/c7_cpu_starvation/Cargo.toml` and `prototypes/c7_cpu_starvation/Cargo.lock`.

---

## What Could Not Be Tested

- **Bare-metal / high-core-count macOS behavior:** Measured here only on a 4-vCPU `x86_64` Linux KVM VM (manager runs macOS locally).
- **Power-state, OS scheduler, and CPU-time attribution:** KVM vCPU idle/HLT wake-up latency, Linux CFS/EEVDF scheduler quanta, per-core occupancy, hypervisor steal time, and actual CPU time vs. wall time consumed per `burn_cpu_ms` burst were not instrumented.
- **Fixed-work throughput comparison:** Compute runs until the probe finishes and `burn_cpu_ms` is wall-clock-bounded; no fixed-work throughput benchmark was run.
- **Debug profile (`cargo test` without `--release`):** Only `--release` was benchmarked per the gate command.

---

## Review 1: findings and resolutions

1. **Split the round trip into its parts:** Fixed in `19c2dda` — `run_one_ping` now keeps the actor's `Instant` and records `Timer Late`, `Send->Reply`, and `Reply->Res` (`p50`/`p99`/`max`) per mode alongside full RTT; the five prompt assertions remain on full RTT.
2. **Add an unloaded baseline (`Idle`):** Fixed in `19c2dda` — added `ComputeMode::Idle` (zero compute tasks, same 2-worker runtime and probe, no assertion) as the first row in both the default and spawned-probe tables.
3. **Make the load counters mean something:** Fixed in `19c2dda` — removed tautological `active_tasks`, moved `record_thread_id` before `ActiveBurstGuard::enter`, sampled `active_bursts` at each ping send (`Burn@Send` min/mean and `Burn>0/Pings`), and made warm-up timeout panic with an explicit message.
4. **Separate cumulative threads from peak concurrency:** Fixed in `19c2dda` (code) and updated `FINDINGS.md` — `ActiveBurstGuard::enter` tracks peak simultaneous burning bursts via `fetch_max` printed beside cumulative `Distinct Threads`; causal attribution of tail latency to thread count is labelled inference/conjecture.
5. **Test the semaphore clause of hypothesis 2:** Fixed in `19c2dda` — added `ComputeMode::SpawnBlockingSem2` (`tokio::sync::Semaphore` with 2 permits acquired before `spawn_blocking` and released when the burst ends) as the third row in `benchmark_256_bursts_spawn_blocking_vs_rayon`.
6. **Measure the spawned probe instead of predicting it:** Fixed in `19c2dda` (code) and updated `FINDINGS.md` — removed the disproved "pays twice" prediction, added `benchmark_spawned_probe_all_modes` (`#[ignore]`) with the 3-part split (showing `RTT p99 = 0.03 – 0.04 ms` and `Timer Late p99 = 195.10 – 197.84 ms`), and labelled scheduler explanations *read* (citing `tokio 1.54.2` docs) or *inference*.
7. **Measure the prompt's literal inline shape:** Fixed in `19c2dda` (code) and updated `FINDINGS.md` — added `benchmark_unyielding_inline_finite_bursts` (`#[ignore]`, 8 tasks × 5 bursts back-to-back with no `.await`, `block_on` probe every 5 ms until all tasks end; completed `1–2` pings with `Timer Late = 794 ms`) and stated that the default test's yield makes it the mild case.
8. **Do not present wall time and burst totals as a throughput comparison:** Fixed in `19c2dda` (code) and updated `FINDINGS.md` — printed `Warmup`, `Probe Wall`, and `Drain Wall` separately and stated explicitly that `Total Compute Wall Time` and `Bursts Completed` are not throughput comparisons and no fixed-work benchmark was run.
9. **Label conjecture as conjecture:** Fixed in `FINDINGS.md` — marked KVM idle/HLT wakeups, OS scheduler quanta, and per-core occupancy explicitly as **Conjecture (not measured)** and listed them under **What Could Not Be Tested**.
10. **Verdicts per clause:** Fixed in `FINDINGS.md` — split verdicts per clause across all three hypotheses, stated explicitly that hypothesis 2's low-p99 claim failed at `N = 256` on both the remote VM and local macOS (`69.20 ms` / `380` distinct threads per `review-1.md`), and replaced "unbounded" with Tokio's documented `512` default `max_blocking_threads` cap.
11. **Leave `## Local macOS results (manager)` empty:** Fixed in `FINDINGS.md` — kept the section below empty for the manager to fill after the final commit.

---

## Local macOS results (manager)

Machine label `local-macos-m5pro-18core`: macOS 26.4 (Darwin 25.4.0), Apple M5 Pro, `aarch64`, 18 cores (`sysctl` reports 6 at performance level 0 and 12 at level 1), not a container, `rustc 1.99.1`, the versions pinned in `Cargo.lock` (`tokio 1.54.2`, `rayon 1.12.0`). Every figure in this section is *measured (local macOS)* by the manager unless it is marked *read*.

The machine was shared with twelve other prototype spikes while these ran. The one-minute load average from `uptime` at the start of each run is given beside it; it ranged from 4 to 122 on 18 cores. Treat the spread, not any single row, as the result.

### Which commit

The code measured is `19c2dda`. The runs below were made with `5db30b6` checked out, whose `src/`, `Cargo.toml` and `Cargo.lock` are identical to `19c2dda` (`git diff 19c2dda 5db30b6 -- src Cargo.toml Cargo.lock` is empty). The commit that adds this section changes only `FINDINGS.md`, so it could not be measured before it existed; the code it carries is still `19c2dda`.

### Default test: `cargo test --release -- --nocapture`

All five runs exited 0 with the prompt's five assertions passing. Milliseconds throughout.

| Run | Load (1 min) | `Idle` RTT p99 | `InlineTokio` RTT p50 / p99 / max | Inline timer late p99 | Inline send→reply p99 | `SpawnBlocking` RTT p99 / max | SB peak / threads | `RayonOneshot` RTT p99 / max | Rayon peak / threads |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 111.20 | 0.47 | 18.36 / 60.36 / 66.99 | 199.41 | 60.36 | 0.06 / 0.53 | 8 / 11 | 0.10 / 0.10 | 2 / 2 |
| 2 | 22.28 | 0.08 | 40.01 / 80.02 / 160.05 | 154.94 | 80.01 | 0.04 / 0.23 | 8 / 13 | 0.05 / 0.05 | 2 / 2 |
| 3 | 18.98 | 0.13 | 40.01 / 160.02 / 160.03 | 115.09 | 160.01 | 0.05 / 0.94 | 8 / 13 | 0.07 / 0.07 | 2 / 2 |
| 4 | 16.41 | 0.04 | 40.01 / 160.02 / 160.03 | 155.03 | 160.01 | 0.06 / 0.06 | 8 / 10 | 0.05 / 0.06 | 2 / 2 |
| 5 | 14.06 | 0.04 | 40.01 / 160.03 / 160.03 | 115.03 | 160.02 | 0.06 / 0.07 | 8 / 13 | 0.06 / 0.07 | 2 / 2 |

- Spread: `InlineTokio` RTT p99 60.36 to 160.03; `SpawnBlocking` RTT p99 0.04 to 0.06; `RayonOneshot` RTT p99 0.05 to 0.10; `Idle` RTT p99 0.04 to 0.47.
- In every run all 100 pings were sent while at least one burst was burning, in every loaded mode (`Burn@Send` minimum 1 or more).
- Run 1 is the outlier: at a load average of 111 the inline p99 fell to 60.36 and its samples stopped landing on multiples of 40. The assertion (30 or more) still passed with a factor of two to spare. Why heavy outside load lowers this figure was not investigated.
- The earlier code at `eea9c6f` (same assertions, fewer printed columns) also passed five runs out of five here, at load averages of 4 to 9: inline RTT p99 160.02 to 160.03, `SpawnBlocking` 0.05 to 0.28, `RayonOneshot` 0.05 to 0.08. That makes ten local passes out of ten.

### Ignored measurement A: 256 concurrent tasks

Each ignored test was run by name, one at a time (`cargo test --release -- --ignored --nocapture --exact tests::<name>`), three times.

| Run | Load (1 min) | `SpawnBlocking` RTT p99 / max | SB timer late p99 | SB send→reply p99 | SB reply→resumed p99 | SB peak / threads | `SpawnBlockingS2` RTT p99 / max | S2 peak / threads | S2 drain | `RayonOneshot` RTT p99 / max | Rayon peak / threads | Rayon drain |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 117.92 | 71.29 / 77.45 | 85.97 | 59.12 | 45.14 | 256 / 512 | 0.12 / 0.25 | 2 / 3 | 30.48 | 0.14 / 0.16 | 2 / 2 | 6099.33 |
| 2 | 11.29 | 15.38 / 19.79 | 22.65 | 4.08 | 5.93 | 256 / 342 | 0.09 / 0.13 | 2 / 3 | 37.53 | 0.05 / 0.12 | 2 / 2 | 5120.97 |
| 3 | 8.69 | 116.60 / 122.64 | 38.39 | 30.93 | 24.68 | 256 / 374 | 0.05 / 0.06 | 2 / 2 | 17.44 | 0.05 / 0.08 | 2 / 2 | 5097.39 |

- Ungated `spawn_blocking` broke the 15 ms ceiling in three runs out of three on an 18-core machine (15.38 to 116.60), with 256 bursts burning at once and 342 to 512 threads used over the run. One further run at `eea9c6f` gave 69.20 with 380 threads.
- The same call behind a 2-permit semaphore, and the 2-thread rayon pool, both stayed at or under 0.14.
- They differ in what happens after the load is told to stop: the semaphore version drained in 17 to 38 ms, the rayon version took 5.1 to 6.1 seconds, because all 256 closures were already queued in the pool and nothing cancels them.

### Ignored measurement B: probe spawned onto the two workers

| Run | Load (1 min) | `InlineTokio` RTT p50 / p99 / max | Inline timer late p50 / p99 / max | `Idle` RTT p99 | `SpawnBlocking` RTT p99 | `RayonOneshot` RTT p99 |
|---:|---:|---:|---:|---:|---:|---:|
| 1 | 122.29 | 0.00 / 4.82 / 14.58 | 114.97 / 254.34 / 266.31 | 0.00 | 0.01 | 0.00 |
| 2 | 10.01 | 0.00 / 0.00 / 0.01 | 155.02 / 195.03 / 235.03 | 0.01 | 0.00 | 0.00 |
| 3 | 8.47 | 0.00 / 0.00 / 0.01 | 155.01 / 195.03 / 195.04 | 0.01 | 0.00 | 0.00 |

A printed 0.00 is a duration under 0.005 ms. With the caller inside the starved runtime the inline round trip stayed under 5 ms at p99 in all three runs, so the prompt's `inline p99 >= 30 ms` assertion would have failed three times out of three in this placement, while the caller's 5 ms timer fired 115 to 155 ms late at p50 and up to 266 ms late. This matches the remote result.

### Ignored measurement C: the prompt's literal inline shape (8 tasks, 5 bursts back to back, no yield)

| Run | Load (1 min) | Pings completed | RTT max | Timer late max | Probe wall |
|---:|---:|---:|---:|---:|---:|
| 1 | 115.60 | 3 | 2.81 | 879.68 | 961.89 |
| 2 | 9.09 | 1 | 0.02 | 793.87 | 798.89 |
| 3 | 7.56 | 1 | 0.01 | 793.84 | 798.85 |

About 160 pings were due in 800 ms; one to three were sent. The round-trip figure never rose above 2.81 ms, so here too the prompt's 30 ms assertion would not have fired. This matches the remote result.

### Local against remote

- No test passed on one machine and failed on the other. The default test passed 5 of 5 remotely and 5 of 5 here on `19c2dda`.
- The largest difference is `SpawnBlocking` at 8 tasks: RTT p99 2.92 to 4.09 on the 4-vCPU remote machine against 0.04 to 0.06 here on 18 cores. Eight burning threads exceed four cores and do not exceed eighteen, which fits, but the two machines also differ in operating system, processor and virtualisation, so the cause is not isolated.
- Timer lateness with nothing running (`Idle`) was 1.9 to 2.5 at p50 here against 1.3 remotely.

### What the Tokio source says (*read*, `tokio 1.54.2` as vendored in the local cargo registry)

These are the passages the explanations above lean on. They were read, not instrumented: which queue a given wake-up actually took in these runs was not observed.

- `src/task/yield_now.rs`: a yielding task's waker is handed to the scheduler, "which wakes deferred tasks only after it has run out of ready tasks and polled the driver". So in the default test a worker polls the timer driver once per pass over its ready tasks, and in the unyielding shape not until its queue is empty. *Inference:* the default test's timer lateness of 115 to 155 ms at p50 on both machines fits one driver poll every three to four 40 ms bursts, which is one pass over a worker's share of the eight tasks; this was not instrumented.
- `src/runtime/scheduler/multi_thread/worker.rs`, `schedule_task`: a wake-up from a thread that holds no worker core goes to the inject queue; a wake-up from a worker goes to that worker's LIFO slot unless it is a yield. The `block_on` probe is the first case, the spawned probe the second.
- `src/runtime/builder.rs`: `max_blocking_threads` defaults to 512, and a busy worker polls the driver once every `event_interval` tasks.

### Did the prototype need anything the product forbids?

No `unsafe`: `rg unsafe prototypes/c7_cpu_starvation/src` finds nothing. Outside its tests the prototype does use `expect`, `assert!`, slice indexing and `as` casts, which invariant 3 rejects for the product crates. All are conveniences of a throwaway benchmark; none is needed by `spawn_blocking`, the semaphore gate or the rayon and oneshot bridge. It adds two dependencies, `tokio` and `rayon`, in its own manifest only.

### Final local run, quoted

Run 5 of the default test, with `5db30b6` checked out (code `19c2dda`), load average 14.06 at the start:

```text
running 6 tests
test tests::benchmark_256_bursts_spawn_blocking_vs_rayon ... ignored, non-default 256-burst oversubscription & semaphore measurement (run with --ignored --nocapture)
test tests::benchmark_spawned_probe_all_modes ... ignored, non-default spawned-probe measurement (run with --ignored --nocapture)
test tests::benchmark_unyielding_inline_finite_bursts ... ignored, non-default unyielding 8x5 finite inline bursts measurement (run with --ignored --nocapture)
test tests::burning_sample_stats_are_exact ... ok
test tests::latency_stats_percentiles_are_exact ... ok
Machine: os="macOS 26.4" arch=aarch64 cpu="Apple M5 Pro" available_parallelism=18 container=false
Config: tokio_workers=2, concurrency=8, burst_ms=40, pings=100, ping_interval_ms=5, rayon_threads=2, probe_location=block_on_thread

Mode             | Heartbeat p50 | Heartbeat p95 | Heartbeat p99 | Heartbeat Max | Total Compute Wall Time
----------------------------------------------------------------------------------------------------------
Idle             |       0.02 ms |       0.03 ms |       0.04 ms |       0.09 ms |                 0.00 ms
InlineTokio      |      40.01 ms |      80.02 ms |     160.03 ms |     160.03 ms |             15162.52 ms
SpawnBlocking    |       0.02 ms |       0.06 ms |       0.06 ms |       0.07 ms |               720.82 ms
RayonOneshot     |       0.02 ms |       0.04 ms |       0.06 ms |       0.07 ms |               840.24 ms

Mode             | Pings |  Timer Late p50/p99/max ms | Send->Reply p50/p99/max ms |  Reply->Res p50/p99/max ms
---------------------------------------------------------------------------------------------------------------
Idle             |   100 |         2.02 / 2.55 / 2.56 |         0.01 / 0.03 / 0.07 |         0.01 / 0.02 / 0.02
InlineTokio      |   100 |   115.01 / 115.03 / 153.78 |    40.00 / 160.02 / 160.02 |         0.01 / 0.02 / 0.02
SpawnBlocking    |   100 |         1.70 / 2.81 / 2.86 |         0.01 / 0.05 / 0.06 |         0.01 / 0.04 / 0.04
RayonOneshot     |   100 |         1.87 / 2.54 / 2.55 |         0.01 / 0.03 / 0.03 |         0.01 / 0.04 / 0.04

Mode             | Conc |     Warmup |   Probe Wall |  Drain Wall | Bursts | Burn@Send min/avg | Burn>0/Pings | Peak/Thr
------------------------------------------------------------------------------------------------------------------------
Idle             |    0 |    0.00 ms |    696.64 ms |     0.00 ms |      0 |          0 / 0.00 |        0/100 |    0 / 0
InlineTokio      |    8 |    1.27 ms |  15121.25 ms |    40.00 ms |    758 |          2 / 2.00 |      100/100 |    2 / 2
SpawnBlocking    |    8 |    1.26 ms |    689.40 ms |    30.15 ms |    144 |          4 / 7.96 |      100/100 |   8 / 13
RayonOneshot     |    8 |    1.26 ms |    686.60 ms |   152.37 ms |     42 |          2 / 2.00 |      100/100 |    2 / 2

test tests::benchmark_starvation_vs_spawn_blocking_vs_rayon ... ok

test result: ok. 3 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 17.43s
```

---

## Addendum: raw remote runs and ten more local 256-task runs (manager, collector request 01)

Added after the summary above was written. Nothing in `src/`, `Cargo.toml` or `Cargo.lock` has changed since `19c2dda`.

### Raw remote output is now committed

Until now every remote figure in this file existed only as the builder's tables and two quoted blocks. The builder has since rerun the suite on the same remote machine at `ecdd733` and committed the unedited output as `5f902ad`: `runs/linux/default-run1.txt` to `default-run5.txt` (`cargo test --release --locked -- --nocapture`) and `runs/linux/ignored-run1.txt` to `ignored-run3.txt` (`cargo test --release --locked -- --ignored --nocapture`). Each file starts with the commit, `uname -a`, `nproc` (4) and `uptime`. These are new runs, not the runs behind the tables above, so the earlier tables remain builder-reported; the manager read all eight files and took the figures below from them. *Measured (remote Linux), raw output committed.* Milliseconds.

| Remote, raw, `ecdd733` | Runs | Result |
|---|---:|---|
| Default test | 5 | Exit 0 in 5 of 5; load average 0.07 to 1.05 at the start |
| `Idle` RTT p99 | 5 | 0.34 to 0.47 |
| `InlineTokio` RTT p99 | 5 | 120.05 to 160.09 |
| `SpawnBlocking` at 8 tasks, RTT p99 / max | 5 | 3.99 to 5.87 / 5.81 to 9.77; peak 8 burning, 10 to 11 distinct threads |
| `RayonOneshot` at 8 tasks, RTT p99 | 5 | 0.21 to 0.31; peak 2, 2 threads |
| `SpawnBlocking` at 256 tasks, no gate, RTT p99 | 3 | 56.87, 95.95, 20.03; peak 135 to 250 burning, 245 to 414 distinct threads |
| `SpawnBlockingS2` at 256 tasks, RTT p99 | 3 | 0.28 to 0.33; peak 2, 2 threads |
| `RayonOneshot` at 256 tasks, RTT p99 / drain | 3 | 0.24 to 0.33 / 5087.76 to 5120.00; peak 2, 2 threads |
| Spawned probe, `InlineTokio` RTT p99 / timer late p99 | 3 | 0.01 to 0.03 / 195.09 to 235.08 |
| Unyielding inline, pings completed / timer late | 3 | 1 in each run / 794.23 to 794.54 |

- The raw runs agree with the builder's tables in every verdict. Two ranges widen a little: `SpawnBlocking` at 8 tasks is 2.92 to 5.87 across the ten remote runs (five builder-reported, five raw), still under the 15 ms ceiling in all ten; `SpawnBlockingS2` at 256 tasks is 0.12 to 0.33 across six.
- Remote ungated `SpawnBlocking` at 256 tasks was over 15 ms in 5 of 6 runs (builder-reported 95.94, 13.82, 47.53; raw 56.87, 95.95, 20.03).

### Ten more local runs of the 256-task measurement

*Measured (local macOS)*, `ecdd733` checked out, `cargo test --release --locked -- --ignored --nocapture --exact tests::benchmark_256_bursts_spawn_blocking_vs_rayon`, ten runs back to back. Outside load was low: the load average was 3.60 before run 1. From run 2 on, the load average at the start mostly reflects the previous run's own threads, so it is not a measure of outside load.

| Run | Load (1 min) at start | `SpawnBlocking` RTT p99 | SB reply→resumed p99 | SB peak / threads | `SpawnBlockingS2` RTT p99 | `RayonOneshot` RTT p99 | Rayon drain |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 3.60 | 114.82 | 48.98 | 256 / 512 | 0.23 | 0.06 | 5108.40 |
| 2 | 20.91 | 21.52 | 12.52 | 256 / 359 | 0.06 | 0.05 | 5100.90 |
| 3 | 19.63 | 17.00 | 1.05 | 256 / 380 | 0.05 | 0.04 | 5110.24 |
| 4 | 35.22 | 57.38 | 29.38 | 256 / 413 | 0.04 | 0.06 | 5114.20 |
| 5 | 30.41 | 36.13 | 10.01 | 256 / 488 | 0.07 | 0.07 | 5102.49 |
| 6 | 28.86 | 34.42 | 5.54 | 256 / 361 | 0.04 | 0.06 | 5104.19 |
| 7 | 25.11 | 6.28 | 6.26 | 256 / 348 | 0.04 | 0.05 | 5106.06 |
| 8 | 23.58 | 31.48 | 23.33 | 256 / 385 | 0.05 | 0.06 | 5120.07 |
| 9 | 42.37 | 23.04 | 18.45 | 256 / 436 | 0.05 | 0.05 | 5108.29 |
| 10 | 39.46 | 82.67 | 8.67 | 256 / 340 | 0.05 | 0.05 | 5115.19 |

- Ungated `SpawnBlocking` p99 was over 15 ms in 9 of 10 runs: minimum 6.28, median 32.95, maximum 114.82. The one run under 15 (run 7) had a maximum sample of 117.51.
- With the three earlier local runs on the same code (71.29, 15.38, 116.60), that is 12 of 13 over 15 ms on an 18-core machine.
- `SpawnBlockingS2` p99 was 0.04 to 0.23 and `RayonOneshot` p99 0.04 to 0.07 in the same ten runs; both kept 2 bursts burning at most (the semaphore version used 2 to 3 distinct threads, rayon 2).

### Which label hypothesis 2 carries

The summary's "held" and the builder's "partly held: held at N = 8, failed at N = 256 without a semaphore" describe the same measurements. The manager's label is: held at 8 tasks; at 256 tasks with no gate the latency claim no longer holds, as the hypothesis itself anticipates; behind a 2-permit semaphore it holds again.
