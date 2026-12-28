# Experiment Results

## Card `k01`: two actors that call each other

### Answers

- **Overall:** Because each actor handles one message at a time and awaits its peer's `Query` reply inside the `Trigger` handler, both outside requests complete whenever the two `Trigger` handlers do not overlap, whereas neither ever completes when both actors enter `Trigger` concurrently before either services the other's `Query`; adding a 40 ms `tokio::time::timeout` around the peer wait unblocks every forced-overlap trial near ~41.6 ms (usually yielding one normal answer and one typed timeout error, occasionally two typed timeout errors), and the actor pair recovers completely for a subsequent `Trigger`.
- **Part A (Ordinary timing, 2 worker threads, debug build):** Across 5 runs (10,000 trials pooled, 35 ms observation window), both outside requests completed in **3,161 / 10,000 (31.61%)** trials, one completed in **0 / 10,000 (0.00%)**, and neither completed in **6,839 / 10,000 (68.39%)**; extended 2,000 ms observations, mailbox depth checks, a 200 ms phase-probed run, and a >19× gap between the slowest completion (1.794 ms) and the 35 ms window all indicate that incomplete trials are permanently stalled rather than slow.
- **Part B (Forced overlap via shared handler barrier):** Across 3 runs (600 trials pooled, 40 ms base window with 9 trials watched for 5,000 ms), **0 / 600** completed both, **0 / 600** completed one, and **600 / 600 (100.00%)** completed neither, including all **9 / 9** trials observed for 5 seconds.
- **Part C (Forced overlap + 40 ms `tokio::time::timeout` + later `Trigger`):** Across 3 runs (600 trials pooled), all **600 / 600** initial pairs completed (0 one-completed, 0 neither-completed), breaking down into **0 / 600** both normal answers, **586 / 600 (97.67%)** one normal answer + one typed `PeerTimeout` error, and **14 / 600 (2.33%)** both typed `PeerTimeout` errors, finishing in **40.459–42.309 ms** (per-run medians **41.590–41.602 ms**). Every subsequent `Trigger` sent to the same pair (**600 / 600, 100%**) returned a normal answer promptly (**0.103–1.131 ms**, per-run medians **0.180–0.190 ms**).

---

### Environment

All Linux measurements ran sequentially (one process at a time) on the same machine (`logs/k01/01_controls.log:6-11`):
- **OS/Kernel:** `Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64`
- **CPU / Cores / RAM:** `Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 cores, `15.64 GiB`
- **Toolchain & Crate:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `tokio = "=1.54.2"` (`k01/Cargo.lock`), `dev` profile (`unoptimized + debuginfo`), 2 worker threads, `mpsc` capacity 4.
- **All runs reported:** 14 total logged runs (`logs/k01/01_controls.log` through `logs/k01/07_diag_d4_reverse.log`). All 14 exited with `exit_code: 0`, `sender_anomalies=0`, and `actor_leaks=0`. (Every log header shows `(dirty)` beside the commit SHA because `tee` creates the new untracked log file before `log_run.sh` invokes `git status --porcelain`; no tracked code was dirty during any run.)

---

### Part A: Ordinary timing (2,000 trials × 5 runs = 10,000 trials)

Observation window: **35 ms** per trial (strictly >= 30 ms), plus **2,000 ms** extended observation on the first 3 incomplete trials of each run (15 trials total).

| Run | Trials | Both | One (A1 / A2) | Neither | Neither % | Mailbox `(1,1)` on neither | Ext 2 s checked / recovered | Completing latency min / med / max (ms) | Log source |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| Run 1 | 2,000 | 628 | 0 (0 / 0) | 1,372 | 68.60% | 1,372 / 1,372 | 3 / 0 | 0.040 / 0.094 / 1.073 | `logs/k01/02_part_a_run1.log:14-19` |
| Run 2 | 2,000 | 594 | 0 (0 / 0) | 1,406 | 70.30% | 1,406 / 1,406 | 3 / 0 | 0.039 / 0.084 / 0.446 | `logs/k01/02_part_a_run2.log:14-19` |
| Run 3 | 2,000 | 629 | 0 (0 / 0) | 1,371 | 68.55% | 1,371 / 1,371 | 3 / 0 | 0.032 / 0.088 / 1.794 | `logs/k01/02_part_a_run3.log:14-19` |
| Run 4 | 2,000 | 673 | 0 (0 / 0) | 1,327 | 66.35% | 1,327 / 1,327 | 3 / 0 | 0.033 / 0.088 / 0.432 | `logs/k01/02_part_a_run4.log:14-19` |
| Run 5 | 2,000 | 637 | 0 (0 / 0) | 1,363 | 68.15% | 1,363 / 1,363 | 3 / 0 | 0.026 / 0.094 / 1.526 | `logs/k01/02_part_a_run5.log:14-19` |
| **Pooled** | **10,000** | **3,161 (31.61%)** | **0 (0.00%)** | **6,839 (68.39%)** | **68.39%** | **6,839 / 6,839** | **15 / 0** | **min 0.026 / run meds 0.084–0.094 / max 1.794** | Sum of lines `:17` & `:19` above |

Trigger-barrier release skew across all 5 runs (`logs/k01/02_part_a_run1.log:20` through `run5.log:20`): median `0.029–0.032 ms`, p99 `0.095–0.123 ms`.

#### How "will never complete" was distinguished from "slow"
Four independent pieces of evidence converge:
1. **Wide latency gap:** Across all 3,161 completing trials in Part A, the slowest completion took **1.794 ms** (`logs/k01/02_part_a_run3.log:19`), leaving an empty gap of >33 ms (>19× the slowest completion) below the 35 ms window.
2. **Extended 2,000 ms observation:** All **15 / 15** incomplete Part A trials watched to 2,000 ms remained incomplete (`recovered=false`, `logs/k01/02_part_a_run1.log:14-16` through `run5.log:14-16`).
3. **Non-invasive mailbox depth:** On **6,839 / 6,839** (100%) incomplete Part A trials, reading `4 - tx.capacity()` before aborting showed exact depth `(1, 1)` — one unread message sitting in each actor's mailbox (`logs/k01/02_part_a_run1.log:17` through `run5.log:17`).
4. **Wide window + atomic phase probe (Diagnostic D2):** With a **200 ms** window (5.7× wider) and `AtomicU8` actor phase markers (`logs/k01/05_diag_d2.log:14-15`), **34 / 100** completed (max `0.359 ms`), **0 / 100** completed one, and **66 / 100** completed neither — matching primary Part A's ratio — and **66 / 66 (100%)** of the incomplete trials had both actors directly observed in `awaiting_peer` with mailbox depth `(1, 1)`.

---

### Part B: Forced overlap (200 trials × 3 runs = 600 trials)

Observation window: **40 ms** per trial for standard trials, and **5,000 ms (5 s)** for the first 3 trials of each run (9 trials total).

| Run | Trials | Both | One (A1 / A2) | Neither | Mailbox `(1,1)` on neither | 5 s extended checked / recovered (actual ms) | Log source |
| --- | ---: | ---: | ---: | ---: | ---: | --- | --- |
| Run 1 | 200 | 0 | 0 (0 / 0) | 200 | 200 / 200 | 3 / 0 (5001.037, 5002.192, 5001.307) | `logs/k01/03_part_b_run1.log:14-17` |
| Run 2 | 200 | 0 | 0 (0 / 0) | 200 | 200 / 200 | 3 / 0 (5001.353, 5001.428, 5001.337) | `logs/k01/03_part_b_run2.log:14-17` |
| Run 3 | 200 | 0 | 0 (0 / 0) | 200 | 200 / 200 | 3 / 0 (5001.195, 5001.468, 5001.793) | `logs/k01/03_part_b_run3.log:14-17` |
| **Pooled** | **600** | **0 (0.00%)** | **0 (0.00%)** | **600 (100.00%)** | **600 / 600** | **9 / 0 (5001.037–5002.192)** | Sum of lines `:14-17` above |

---

### Part C: Forced overlap with 40 ms `tokio::time::timeout` + later `Trigger` (200 trials × 3 runs = 600 trials)

Peer wait timeout: **40 ms** (`tokio::time::timeout`). Outer observation window: **500 ms** for the initial pair and **500 ms** for the later `Trigger`.

#### Initial pair outcomes (typed errors separated from normal answers)

| Run | Trials | Completed any (both / one / neither) | Normal answers only (2 ans / 1 ans / 0 ans) | Breakdown: `2 ans` | Breakdown: `1 ans + 1 timeout` (`a1_ans` / `a2_ans`) | Breakdown: `2 timeout` | Other errors / incomplete | Log source |
| --- | ---: | --- | --- | ---: | --- | ---: | ---: | --- |
| Run 1 | 200 | 200 / 0 / 0 | 0 / 195 / 5 | 0 | 195 (126 / 69) | 5 | 0 | `logs/k01/04_part_c_run1.log:14` |
| Run 2 | 200 | 200 / 0 / 0 | 0 / 194 / 6 | 0 | 194 (120 / 74) | 6 | 0 | `logs/k01/04_part_c_run2.log:14` |
| Run 3 | 200 | 200 / 0 / 0 | 0 / 197 / 3 | 0 | 197 (129 / 68) | 3 | 0 | `logs/k01/04_part_c_run3.log:14` |
| **Pooled** | **600** | **600 / 0 / 0** | **0 / 586 / 14** | **0 (0.00%)** | **586 (97.67%) (375 / 211)** | **14 (2.33%)** | **0** | Sum of lines `:14` above |

#### Part C timings (min / median / max, ms) and later `Trigger`

| Run | Triggers → last reply (any, `n=200`) min / med / max (ms) | Triggers → last normal answer (`n=195/194/197`) min / med / max (ms) | `|t_reply2 - t_reply1|` min / med / max (ms) | Later `Trigger` answered / total (`to A1`, `to A2`) | Later `Trigger` latency min / med / max (ms) | Log source |
| --- | --- | --- | --- | --- | --- | --- |
| Run 1 | 40.489 / 41.602 / 42.063 | 40.489 / 41.597 / 42.060 | 0.001 / 0.002 / 0.017 | 200 / 200 (100, 100) | 0.135 / 0.190 / 0.430 | `logs/k01/04_part_c_run1.log:15-20` |
| Run 2 | 40.463 / 41.590 / 42.309 | 40.463 / 41.591 / 42.309 | 0.001 / 0.002 / 0.014 | 200 / 200 (100, 100) | 0.103 / 0.180 / 1.131 | `logs/k01/04_part_c_run2.log:15-20` |
| Run 3 | 40.459 / 41.592 / 41.987 | 40.458 / 41.587 / 41.986 | 0.001 / 0.002 / 0.251 | 200 / 200 (100, 100) | 0.121 / 0.188 / 0.431 | `logs/k01/04_part_c_run3.log:15-20` |
| **Pooled** | **min 40.459 / run meds 41.590–41.602 / max 42.309** | **min 40.458 / run meds 41.587–41.597 / max 42.309** | **min 0.001 / run meds 0.002 / max 0.251** | **600 / 600 (300, 300)** | **min 0.103 / run meds 0.180–0.190 / max 1.131** | Lines `:15-20` above |

Stratified later `Trigger` results (`logs/k01/04_part_c_run1.log:15` through `run3.log:15`): **586 / 586** answered normally after `1 answer + 1 timeout`, and **14 / 14** answered normally after `2 timeouts` (0 timeouts, 0 errors, 0 window expiries).

**Why `1 answer + 1 timeout` dominates (97.67%) over `2 timeouts` (2.33%):**
Inspecting `tokio-1.54.2/src/time/timeout.rs:215-218` confirms that `Timeout::poll` polls the inner future (`q_rx`) *before* polling the `Sleep` timer. When the ~40 ms timer tick wakes the first actor, its `Timeout` returns `Err(Elapsed)`; within the same task poll it sends `PeerTimeout` to its outside caller, loops back to `rx.recv().await`, immediately pulls the peer's queued `Query`, and answers the peer's `oneshot` channel. When the peer actor is polled ~2 µs later (median reply gap `0.002 ms`), `Timeout::poll` checks `q_rx` first, sees `Poll::Ready(Ok(id))`, and returns a normal answer instead of timing out. Only when both actors poll concurrently on the two worker threads before either drains its peer's `Query` (14 / 600 = 2.33%) do both time out.

---

### Diagnostics ("Doubt your own result")

| Diagnostic | Setup | Results | Log source |
| --- | --- | --- | --- |
| **D2: Wide window + phase probe** | Part A, 100 trials, **200 ms** window, `AtomicU8` actor state markers | `both=34`, `one=0`, `neither=66`; **66/66** on neither had both actors in `awaiting_peer` and mailbox `(1,1)`; completing latency `min=0.049`, `med=0.092`, `max=0.359 ms` | `logs/k01/05_diag_d2.log:14-15` |
| **D3: Ready-actor pre-ping** | Part A, 300 trials, 35 ms window, both actors answer a readiness `Query` before trigger barrier | `both=71 (23.67%)`, `one=0`, `neither=229 (76.33%)`; `mailbox (1,1)=229/229`; `ext 2s=3/0`; completing latency `min=0.037`, `med=0.086`, `max=0.315 ms` | `logs/k01/06_diag_d3.log:14-19` |
| **D4 (post-hoc): Reversed spawn order in Part C** | Part C, 200 trials, `a2` spawned before `a1` and `t2` before `t1` | `both_answered=0`, `1 ans + 1 timeout=197` (**`a1_ans=68`, `a2_ans=129`**), `both_timeout=3`, `later_answered=200`, `leaks=0` | `logs/k01/07_diag_d4_reverse.log:14` |

D3 shows Part A's high mutual-wait rate is not a cold-spawn artifact (pre-parking actors on `rx.recv()` slightly *increased* mutual waits from 68.39% to 76.33%). D4 flipped Part C's `a1_ans` vs `a2_ans` ratio from `375 / 211` (64.0% / 36.0%, Run 3: `129 / 68`) to `68 / 129` (34.5% / 65.5%), confirming that the asymmetry is purely a spawn-order / scheduler wake-order effect rather than any bug differentiating Actor 1 and Actor 2.

---

### Controls and what they showed

All 6 controls passed (`CONTROLS_ALL_PASSED=true`, `logs/k01/01_controls.log:20`), with 0 actor leaks across every control:

| Control | Purpose | Result | What it proved | Log source |
| --- | --- | --- | --- | --- |
| **N1a** (Acyclic, no barrier, 200 trials, 35 ms) | Effect absent (A1 queries A2; A2 answers directly) | `both=200`, `one=0`, `neither=0`, `max=0.334 ms` | Harness does not fabricate hangs without a call cycle | `logs/k01/01_controls.log:14` |
| **N1b** (Acyclic, handler barrier + 40 ms timeout + later `Trigger`, 200 trials) | Effect absent under Part C machinery | `both_ans=200`, `timeouts=0`, `incomplete=0`, `later_ans=200`, `max=0.296 ms` | Handler barrier and 40 ms timeout wrapper do not spuriously fire without a cycle | `logs/k01/01_controls.log:15` |
| **P1** (Deliberate mutual hang, 50×35 ms + 2×5,000 ms) | Effect present (`pending().await` in both actors) | `neither=50/50` (`35.519–36.595 ms`), `ext_neither=2/2` (`5001.359–5001.481 ms`), `leaks=0` | Harness detects `neither`, waits the full window (both short and 5 s), and cleanly aborts hung actors | `logs/k01/01_controls.log:16` |
| **P2** (Deliberate asymmetric hang, 50×35 ms) | Effect present (A1 answers, A2 hangs) | `one_a1_only=50/50`, `other=0`, `leaks=0` | Harness accurately detects and classifies the `one` outcome (so `one=0` in Parts A/B is real) | `logs/k01/01_controls.log:17` |
| **P3a** (Deliberate double 40 ms timeout, 50 trials) | Effect present (both hit 40 ms timeout) | `both_timeout=50/50`, `other=0`, `last_reply=40.604–43.305 ms` | Harness classifies double typed timeouts and measures ~40 ms expiry accurately | `logs/k01/01_controls.log:18` |
| **P3b** (Mixed 15 ms answer + 40 ms timeout, 50 trials) | Effect present (separate answer & timeout) | `a1_ans_a2_to=50/50`, `a1_answer=15.486–16.834 ms`, `a2_timeout=40.578–42.238 ms` | Harness separates normal answers from typed timeout errors and timestamps both accurately | `logs/k01/01_controls.log:19` |

---

### What could still make this wrong

1. **Platform and scheduler sensitivity (Linux Xeon vs macOS Apple silicon):** While the structural deadlock in Part B and recovery in Part C are properties of the actor protocol and `tokio::time::timeout`, the exact Part A mutual-wait fraction (`68.39%` here) and the Part C split between `1 answer + 1 timeout` (`97.67%`) vs `2 timeouts` (`2.33%`) depend on OS thread scheduling, core speeds, and Tokio's timer-wheel wake timing; macOS Apple silicon could produce a different Part A overlap percentage or a different `2 timeouts` fraction in Part C.
2. **Part A readiness sensitivity:** As Diagnostic D3 showed, pre-parking both actors on `rx.recv()` shifted the Part A `neither` rate from `68.39%` to `76.33%`. Real workloads where actors are already warm vs freshly spawned will sit at different overlap fractions, though still bimodal (`both` vs `neither`, `one=0`).
3. **Tokio version / `Timeout::poll` ordering:** Part C's `97.67%` `1 answer + 1 timeout` rate relies on `tokio 1.54.2`'s `Timeout::poll` checking the inner future before the timer and on the timed-out actor draining the peer's `Query` in the same poll. A future Tokio change or any `.await` yield point inserted between timeout expiry and `rx.recv()` would shift trials from `1 answer + 1 timeout` to `2 timeouts`.
4. **No single pooled median across Part C's 3 separate processes:** Each Part C run logged exact min/median/max over 200 trials in its own OS process; pooled min (`40.459 ms`) and pooled max (`42.309 ms`) are exact, while the pooled 600-trial median is bounded by the tight per-run medians (`41.590`, `41.592`, `41.602 ms`).
5. **Debug build (`dev` profile) only:** Unoptimized code executes slower per message than `--release`, widening the overlap window in Part A relative to release builds (per card condition).

---

### Choices the card left open

- **Tokio features:** `rt-multi-thread`, `sync`, `time`, `macros` (the last solely for `tokio::select!` in the test harness; runtime built explicitly via `tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_time().build()`).
- **Runtime lifecycle:** One fresh 2-worker Tokio runtime per run (one OS process per run), with fresh actors and `mpsc::channel(4)` pairs per trial.
- **Stopping and awaiting fresh actors:** Because the two actors hold a reference cycle of `mpsc::Sender`s and may be parked on peer `oneshot` replies, actors are stopped via `JoinHandle::abort()` and awaited via `handle.await` after dropping harness senders, verified by an `Arc<()>` drop-token check (`strong_count == 1`) after every trial (`0` leaks across all trials).
- **Observation windows:** Part A = **35 ms** base (plus **2,000 ms** on the first 3 incomplete trials per run); Part B = **40 ms** base (plus **5,000 ms** on the first 3 trials per run); Part C = **500 ms** outer window for both the initial pair and the later `Trigger`.
- **Repetitions for Parts B and C:** **200 trials × 3 runs = 600 trials** each (exceeding "at least 200 trials" to give per-run and pooled variance).
- **Part C timing definition and later `Trigger` target:** `t0 = min(t_send_1, t_send_2)` captured immediately after the two-party trigger barrier releases; reported both `triggers_to_last_reply_any` (any reply, answer or typed error) and `triggers_to_last_normal_answer` (last non-error answer). The later `Trigger` alternates Actor 1 (even trials) and Actor 2 (odd trials), sent immediately after both initial outside requests complete.
- **Typed error representation:** `TriggerReply::PeerTimeout` (distinct from `TriggerReply::Answered(u64)` and unexpected channel errors `PeerSendFailed` / `PeerRecvClosed`).

---

### Changes after seeing data

1. **Before running any experiment (build fix):** Added `"macros"` to `tokio` features in `k01/Cargo.toml` (`PLAN.md` had listed `["rt-multi-thread", "sync", "time"]`) because `tokio::select!` in the harness requires `"macros"`. No experiment had run yet; committed in `b57a424` before any measurements.
2. **After seeing Part C data (added Diagnostic D4):** Observed a consistent `a1_ans=375` vs `a2_ans=211` (~64% / ~36%) asymmetry across all 3 Part C runs. Added standalone subcommand `diag-d4-reverse` (`k01/src/main.rs`, `k01/run.sh`, commit `a33124e`) reversing the spawn order of actors (`a2` before `a1`) and trigger tasks (`t2` before `t1`) over 200 Part C trials without modifying any primary Part A/B/C code, and logged it in `logs/k01/07_diag_d4_reverse.log` (confirming exact mirror flip to `a1_ans=68`, `a2_ans=129`).

---

### What we did not do

- Did not execute `./k01/run.sh` on macOS (Apple silicon); per Rules 8 and `cards/k01.md`, the coordinator will run `./k01/run.sh` as recorded in `MAC.md`.
- Did not test `--release` builds, different `worker_threads` counts, other `mpsc` capacities, or other `tokio` versions beyond the exact card conditions.
- Did not dump per-trial CSV rows for all 11,800+ trials (so the exact 600-trial pooled median in Part C is represented by the three 200-trial per-run medians `41.590–41.602 ms`).
- Did not test mailbox saturation / backpressure (sending >4 concurrent messages per actor).
