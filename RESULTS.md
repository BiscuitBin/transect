# Experimental Results

Host environment for all remote Linux runs: Ubuntu Linux (`Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64`), 4 cores (`Intel(R) Xeon(R) CPU @ 2.30GHz`), 16,394,876 kB (~15.6 GiB) RAM, `rustc 1.99.1 (58cf8f9c3 2026-10-13)`. All crates were built in debug mode with `Cargo.lock` locked (`--locked`). macOS (Apple silicon) runs are configured in `MAC.md` and have not been executed here (the coordinator runs them).

## Complete Run Inventory

Every experiment invocation is logged unedited under `logs/`:

| Log file | Command | Commit | Exit | Elapsed (s) | Load start → end | Lines |
| --- | --- | --- | ---: | ---: | --- | --- |
| `logs/start.txt` | initial repo state | `c19562e` | 0 | — | — | `1-16` |
| `logs/k02/controls.log` | `./k02/target/debug/k02 controls` | `70fed7c` | 0 | 6.871 | `0.73` → `0.62` | `1,2,9,60,62,63` |
| `logs/k02/part-a.log` | `./k02/target/debug/k02 part-a` | `70fed7c` | 0 | 370.338 | `0.52` → `0.00` | `1,2,9,149,151,152` |
| `logs/k02/part-b.log` | `./k02/target/debug/k02 part-b` | `70fed7c` | 0 | 30.433 | `0.00` → `0.00` | `1,2,9,145,147,148` |
| `logs/k02/part-c.log` | `./k02/target/debug/k02 part-c` | `70fed7c` | 0 | 1.012 | `0.16` → `0.16` | `1,2,9,77,79,80` |
| `logs/k02/doubts.log` | `./k02/target/debug/k02 doubts` | `70fed7c` | 0 | 52.610 | `0.13` → `0.05` | `1,2,9,125,127,128` |
| `logs/k11/main.log` | `./k11/target/debug/k11 all` | `9fe6c26` | 0 | 34.546 | `0.04` → `1.20` | `1,2,9,25,27,28` |
| `logs/k11/doubts.log` | `./k11/target/debug/k11 doubts` | `9fe6c26` | 0 | 3.990 | `0.98` → `1.54` | `1,2,9,16,18,19` |
| `logs/k15/main.log` | `./k15/target/debug/k15 all` | `f3367ca` | 0 | 63.611 | `1.10` → `0.41` | `1,2,9,275,277,278` |
| `logs/k15/doubts.log` | `./k15/target/debug/k15 doubts` | `f3367ca` | 0 | 2.354 | `0.31` → `0.31` | `1,2,9,37,39,40` |

No runs failed or exited non-zero.

---

## Card `k02`: Supervised chain of actors when the middle one panics

### Answers

- **Overall:** Under `kameo =0.22.2`'s `RestForOne` strategy, what happens after `Session` panics depends directly on what `Worker` is doing: `Connection` is never restarted and both `Connection` and the supervisor stay responsive in all parts, while `Session` and `Worker` either deadlock permanently (Part A), recover only after `Worker`'s `reply_timeout` expires (Part B), or restart immediately in non-deterministic `on_start` order (Part C).
- **Part A (Worker busy with Session, no `reply_timeout`):** Neither `Session` nor `Worker` ever recovers (0/31 per combination across all four policy × runtime combinations, including 60.5 s watches); `Session`'s preserved mailbox holds `Worker`'s queued `ask` while `RestForOne` waits for `Worker` to stop before respawning either actor, creating a permanent circular wait while `Connection` (gen 1) and the supervisor keep answering.
- **Part B (Worker busy with Session, `reply_timeout` = 250 ms):** Recovery succeeds in 30/30 valid executions (0 setup faults) across all four combinations (`Permanent` and `Transient`, `current_thread` and `multi_thread(2)`), taking ~251–253 ms from sending the `ask` (and from releasing `Session`) because the 250 ms `reply_timeout` unblocks `Worker` so `RestForOne` can stop and respawn both `Session` and `Worker` as generation 2 while `Connection` stays at generation 1 and the supervisor keeps answering.
- **Part C (Worker idle, `Permanent`):** Both `Session` and `Worker` restart cleanly after every panic and `Connection` never restarts (0/2,400 panics), but `Worker`'s `on_start` is frequently entered before `Session`'s — 525/1,200 panics (43.75%) on `current_thread` and 701/1,200 (58.42%) on `multi_thread(2)` — because `kameo` iterates `pending_mailboxes` from an unordered `HashMap` and spawns both restarted tasks without awaiting `Session::on_start`.

### Measurements

#### Part A (Worker busy with Session, no timeout; 30 × 650 ms + 1 × 60,500 ms per combination)

| Combination | Both answered as gen ≥ 2 | Ask → both (ms) | Release → both (ms) | Connection answered (restarted) | Supervisor answered | Post-window state (`sess` / `work` / `ask`) | Log line |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `Permanent`, `current_thread` | 0/31 (60.5 s: false) | N/A | N/A | 31/31 (0/31) | 31/31 | `gen=1 Timeout` / `gen=1 Timeout` / `StillBlocked` | `logs/k02/part-a.log:44-46` |
| `Permanent`, `multi_thread(2)` | 0/31 (60.5 s: false) | N/A | N/A | 31/31 (0/31) | 31/31 | `gen=1 Timeout` / `gen=1 Timeout` / `StillBlocked` | `logs/k02/part-a.log:78-80` |
| `Transient`, `current_thread` | 0/31 (60.5 s: false) | N/A | N/A | 31/31 (0/31) | 31/31 | `gen=1 Timeout` / `gen=1 Timeout` / `StillBlocked` | `logs/k02/part-a.log:112-114` |
| `Transient`, `multi_thread(2)` | 0/31 (60.5 s: false) | N/A | N/A | 31/31 (0/31) | 31/31 | `gen=1 Timeout` / `gen=1 Timeout` / `StillBlocked` | `logs/k02/part-a.log:146-148` |

#### Part B (Worker busy with Session, `reply_timeout` = 250 ms; 30 executions, 5,000 ms window from `ask`)

| Combination | Both answered as gen ≥ 2 (setup faults) | Ask → both (ms) min / med / max | Release → both (ms) min / med / max | Connection answered (restarted) | Supervisor answered | `Worker` `ask` outcome | Log line |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `Permanent`, `current_thread` | 30/30 (0) | 251.214 / 251.976 / 252.651 | 251.187 / 251.929 / 252.631 | 30/30 (0/30) | 30/30 | `Err(Timeout)` (30/30) | `logs/k02/part-b.log:44-45` |
| `Permanent`, `multi_thread(2)` | 30/30 (0) | 251.465 / 252.665 / 253.113 | 251.350 / 252.583 / 253.057 | 30/30 (0/30) | 30/30 | `Err(Timeout)` (30/30) | `logs/k02/part-b.log:77-78` |
| `Transient`, `current_thread` | 30/30 (0) | 251.228 / 251.426 / 252.414 | 251.203 / 251.399 / 252.390 | 30/30 (0/30) | 30/30 | `Err(Timeout)` (30/30) | `logs/k02/part-b.log:110-111` |
| `Transient`, `multi_thread(2)` | 30/30 (0) | 251.469 / 252.028 / 252.917 | 251.376 / 251.906 / 252.800 | 30/30 (0/30) | 30/30 | `Err(Timeout)` (30/30) | `logs/k02/part-b.log:143-144` |

#### Part C (Worker idle, `Permanent`; 30 runs × 40 panics per runtime)

| Runtime | `Worker` `on_start` first per run (min / med / max of 40) | Pooled `Worker` first | Pooled `Session` first | `Connection` restarts | Extra restarts / timeouts | Log line |
| --- | --- | --- | --- | ---: | ---: | --- |
| `current_thread` | 12 / 16.500 / 26 | 525/1200 (43.75%) | 675/1200 | 0 | 0 / 0 | `logs/k02/part-c.log:44` |
| `multi_thread(2)` | 18 / 23.000 / 29 | 701/1200 (58.42%) | 499/1200 | 0 | 0 / 0 | `logs/k02/part-c.log:76` |

### Controls and what they showed (`logs/k02/controls.log`)

- **Control 1 (Absent — no panic + mailbox ordering):** `session_message_order=["RecordOrder", "WorkFromWorker"]` in 5/5 executions (`logs/k02/controls.log:14,16,18,20,22`), confirming `Worker`'s `ask` always sits behind the first queued message in `Session`'s mailbox. `both_new_gen=0/5`, all actors remained gen 1, `worker_ask=Ok(gen=1)` 5/5, `conn_answered=5/5`, `sup_answered=5/5` (`logs/k02/controls.log:24-25`).
- **Control 2 (Present — non-recovery under `RestartPolicy::Never`):** `both_new_gen=0/5`, `sess_gen=1`, `work_gen=1` (`logs/k02/controls.log:32-33`). Notably, under `Never`, `Session`'s terminal abnormal death triggered the supervisor's default `on_link_died`, stopping the supervisor and `Connection` as well (`conn_answered=0/5`, `sup_answered=0/5`, `worker_ask=Err(ActorNotRunning)`), which additionally validated that our `conn_answered` and `sup_answered` probes return `false` when those actors actually stop.
- **Control 3 (Present — recovery & timer accuracy under `OneForOne` + 100 ms delay):** `both_new_gen=5/5`, `elapsed_ms=[min=101.716 median=101.920 max=102.014]` (`logs/k02/controls.log:40`), confirming our gen-2 wait/ping detector and latency timer work accurately.
- **Control 4 (Present — Part B setup-fault detector, 300 ms delay > 250 ms timeout):** `setup_faults=5/5` (`logs/k02/controls.log:47`).
- **Control 5 (Present — Part C directional `first_starter` detector):** `session_leads_recorded_session=5/5`, `worker_leads_recorded_worker=5/5` (`logs/k02/controls.log:59`).

### Doubt checks (`logs/k02/doubts.log`)

- **`ask().enqueue().await` + `NotifyAfterFirstPending` (5 execs × 4 combos × Parts A & B):** Part A deadlocked `0/5` across all 4 combos (`logs/k02/doubts.log:18,25,32,39`); Part B recovered `5/5` across all 4 combos with median `ask_to_both_ms` `252.078–252.609 ms` (`logs/k02/doubts.log:46,53,60,67`).
- **`ask().send().await` directly without `NotifyAfterFirstPending` (10 ms fixed settle delay before releasing `Hold`):** Part A still deadlocked `0/5` across all 4 combos (`logs/k02/doubts.log:74,81,88,95`); Part B still recovered `5/5` across all 4 combos with `ask_to_both_ms` medians `251.693–252.130 ms` and `release_to_both_ms` medians `240.380–240.691 ms` (`logs/k02/doubts.log:102,109,116,123`), confirming the wrapper had no effect on the outcome and the 250 ms `reply_timeout` from sending `ask` is what breaks the deadlock.

### What could still make `k02` wrong

- If `Worker::handle(AskSession)` propagated `Err(Timeout)` as a message `Reply::Err` (causing `Worker` itself to fail abnormally) rather than returning `()`, `Worker` would enter `on_panic` rather than stopping via `Signal::SupervisorRestart`, though in Part A `ask` never returns so the deadlock would be unchanged.
- `kameo` default bounded mailboxes (capacity 64) were used; unbounded mailboxes would still preserve `mailbox_rx` across supervision restarts, but were not tested.
- On macOS (Apple silicon), Part C's `Worker`-first ratio may differ quantitatively because Tokio's multi-thread scheduling and timer wakeups differ by OS/hardware, though the underlying `HashMap` iteration + unsynchronized task spawn in `kameo =0.22.2` (`src/actor/kind.rs`) is platform-independent.

### Choices left open by `k02`

- `Worker::handle(AskSession)` uses `type Reply = ()` and records the `ask` result without panicking or returning an error.
- All three children use the combination's `RestartPolicy` (`Permanent` or `Transient`) and `restart_limit(10_000, Duration::from_secs(600))`.
- Part A runs 30 executions at 650 ms plus 1 execution at 60,500 ms (31 total per combination) so both the 30 short executions and the 60 s confirmation are distinct and explicit.
- Default bounded mailboxes (`capacity = 64`) via `.spawn().await`.

### Changes after seeing data (`k02`)

None.

### What I did not do (`k02`)

- Did not test macOS directly (deferred to coordinator via `./k02/run.sh` in `MAC.md`).
- Did not test `Worker` returning `Result::Err` from `AskSession` or unbounded mailboxes.

---

## Card `k11`: Shutting down a tree of tasks

### Answers

- **Overall:** Awaiting `TaskTracker::wait()` after cancelling a `CancellationToken` and closing the tracker guarantees that every non-panicking worker finishes its asynchronous last step before shutdown returns (under both idle and 2×cores busy load), but whether in-flight work finishes depends on whether work runs outside vs inside `select!` beside cancellation, and a worker that panics skips its last step silently without `TaskTracker::wait()` reporting the panic.
- **Part A (work outside `select!`):** Across 200 idle and 200 busy trials (with 182/200 idle and 181/200 busy cancelling while a worker was mid-work), `tracker.wait()` always returned, every worker had already sent its final count equal to its completed work (200/200 each), zero started pieces of work were dropped early (0/200 each), and shutting down one subtree never affected the other subtree (0/200 each).
- **Part B (work inside `select!` beside cancellation):** `tracker.wait()` always returned and every worker still finished its last step and sent a count equal to its *completed* work (200/200 idle, 200/200 busy), but awaiting work inside `select!` dropped started in-flight work before completion in 177/200 idle trials (622 dropped pieces) and 186/200 busy trials (539 dropped pieces).
- **Part C (one worker panics before shutdown):** `tracker.wait()` still returned cleanly in 200/200 idle and 200/200 busy trials without showing the panic (`shutdown_showed_panic=0/200`), the panicking worker's last step never ran (`0/200`), so all-4-workers final-count delivery was `0/200`, while the three healthy workers all finished cleanly (`200/200`) with zero early work drops (`0/200`, because `w0` panicked after completing its first piece of work).

### Measurements (`logs/k11/main.log`)

| Part & load | Trials | `tracker.wait()` returned (sub1 / root) | Every worker sent final count | Count == work completed | Trials with work dropped early (items) | Other subtree affected | Mid-work at cancel (sub1 / root / either) | Panicking worker last step / shutdown showed panic | Busy spinners (iters) | Log line |
| --- | ---: | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Part A — Idle | 200 | 200/200 / 200/200 | 200/200 | 200/200 | 0/200 (0) | 0/200 | 149 / 175 / 182 | — | 0 | `logs/k11/main.log:17` |
| Part A — Busy | 200 | 200/200 / 200/200 | 200/200 | 200/200 | 0/200 (0) | 0/200 | 143 / 174 / 181 | — | 8 (`1,775,611,904`) | `logs/k11/main.log:18` |
| Part B — Idle | 200 | 200/200 / 200/200 | 200/200 | 200/200 | 177/200 (622) | 0/200 | 147 / 169 / 178 | — | 0 | `logs/k11/main.log:20` |
| Part B — Busy | 200 | 200/200 / 200/200 | 200/200 | 200/200 | 186/200 (539) | 0/200 | 145 / 183 / 186 | — | 8 (`1,222,185,984`) | `logs/k11/main.log:21` |
| Part C — Idle | 200 | 200/200 / 200/200 | 0/200 (healthy 3: 200/200) | 0/200 (healthy 3: 200/200) | 0/200 (0) | 0/200 | 173 / 166 / 191 | 0/200 / 0/200 | 0 | `logs/k11/main.log:23` |
| Part C — Busy | 200 | 200/200 / 200/200 | 0/200 (healthy 3: 200/200) | 0/200 (healthy 3: 200/200) | 0/200 (0) | 0/200 | 174 / 170 / 193 | 0/200 / 0/200 | 8 (`2,361,802,752`) | `logs/k11/main.log:24` |

### Controls and what they showed (`logs/k11/main.log`)

- **Control 1 (Absent — broken shutdown skipping `tracker.wait()`, 20 trials):** `all_sent_final=0/20`, `sub1_sent=0/20`, `count_eq_completed=0/20` (`logs/k11/main.log:13`), confirming our immediate non-blocking `try_recv()` check catches unfinished workers when `tracker.wait()` is omitted.
- **Control 2 (Present — forced mid-work `JoinHandle::abort()`, 20 trials):** `dropped_work_trials=20/20 (dropped_items=20)`, `w0_last_step=0/20`, `all_sent_final=0/20` (healthy 3: `20/20`) (`logs/k11/main.log:14`), confirming `WorkGuard` catches mid-work drops and missing last steps.
- **Control 3 (Present — cancelling `root_token` instead of `sub1_token`, 20 trials):** `other_subtree_affected=20/20` (`logs/k11/main.log:15`), confirming our sibling-liveness probe catches cross-subtree cancellation.

### Doubt checks (`logs/k11/doubts.log`)

- **Doubt 1 (Part A without the extra 1 ms sleep in the last step — bare `final_tx.send().await`):** 50/50 idle and 50/50 busy trials matched Part A identically (`wait_returned=50/50`, `all_sent_final=50/50`, `count_eq_completed=50/50`, `dropped_work_trials=0/50`, `other_subtree_affected=0/50`; `logs/k11/doubts.log:13-14`).
- **Doubt 2 (Part C with `w0` panicking *inside* `do_work`):** In 50/50 idle trials, `dropped_work_trials=50/50 (dropped_items=50)`, `w0_last_step=0/50`, `wait_returned=[50/50, 50/50]`, `shutdown_showed_panic=0/50`, and the 3 healthy workers still finished 50/50 (`logs/k11/doubts.log:15`).

### What could still make `k11` wrong

- If the bounded final-count channel were sized smaller than the number of workers (violating the card's "bounded channel with room") and drained only after `tracker.wait()`, workers could block in `final_tx.send().await` and deadlock shutdown.
- Using `TaskTracker::spawn` discards the `JoinHandle` unless the caller retains and awaits it; someone who instead collects `JoinHandle`s (or uses a `JoinSet`) would observe the Part C panic, whereas plain `TaskTracker::wait()` does not.
- Under extreme OS scheduling stalls > 300 ms, the "other subtree keeps working" timeout could falsely mark subtree 2 affected, though 0/200 were affected even under 2×cores busy load.

### Choices left open by `k11`

- Added a 1 ms async sleep before `final_tx.send().await` in the main runs so the last step always suspends across an `.await` point (verified equivalent to bare `send().await` in Doubt 1).
- Unbiased `tokio::select!`; `tokio::time::interval_at(now + 5ms, 5ms)` with `MissedTickBehavior::Delay`; channel capacity 16.
- 120 of 200 trials (60%) explicitly wait for a worker mid-work signal before cancelling; the other 80 sample arbitrary phases (`trial % 9` ms), yielding >90% trials with at least one shutdown occurring mid-work.
- Part C ran both 200 idle and 200 busy trials, with `w0` panicking cleanly after completing 1 piece of work (plus Doubt 2 testing mid-work panic).

### Changes after seeing data (`k11`)

None.

### What I did not do (`k11`)

- Did not test macOS directly (deferred to coordinator via `./k11/run.sh` in `MAC.md`).
- Did not test `biased;` `select!` or a `JoinSet`-based shutdown alternative.

---

## Card `k15`: Fifty callers, one slow actor, four ways to send

### Answers

- **Part A (Unbounded, Wait, Refuse, Reserve 25 ms):** `Unbounded` and `Wait` accept all 50 callers with ~562–564 ms longest end-to-end wait and 50 live request values at once (bounding the channel in `Wait` does not bound live request values because callers build them before awaiting `send()`); `Refuse` accepts only 9 callers (~101 ms max accepted wait), rejects 41 almost instantaneously (≤0.012 ms), and peaks at 11 live values (9 accepted + up to 2 concurrently rejected before drop); `Reserve(25 ms)` accepts 11 callers (~124 ms max accepted wait), rejects 39 at ~26 ms, and strictly caps live request values at 9 (`capacity 8 + 1 in-flight`).
- **Part B (Reserve with T = 5, 15, 55, 1000 ms):** Varying `T` trades acceptance count and refused-caller wait monotonically — from 9 accepted / ~6.5 ms refused wait at `T=5 ms`, to 10 / ~16.9 ms at `T=15 ms`, to 13–14 / ~56.7 ms at `T=55 ms`, to all 50 accepted / ~564 ms longest wait at `T=1000 ms` — while keeping peak live request values strictly capped at 9 in every single scenario (even at `T=1000 ms`, matching `Wait`'s throughput and latency with 9 instead of 50 live values).

### Measurements (`logs/k15/main.log`)

#### Part A (50 callers, 30 scenarios per way)

| Way | Accepted tally (count: scenarios) | Longest accepted wait (ms) min / med / max | Longest refused wait (ms) min / med / max | Highest alive values (tally) | Diag: longest admit wait (ms) min / med / max | Log line |
| --- | --- | --- | --- | --- | --- | --- |
| `Unbounded` | `{50: 30}` | 559.242 / 562.010 / 566.307 | N/A | 50 (`{50: 30}`) | 0.004 / 0.005 / 0.045 | `logs/k15/main.log:89` |
| `Wait` (`channel(8)`) | `{50: 30}` | 560.303 / 564.011 / 568.110 | N/A | 50 (`{50: 30}`) | 459.292 / 462.349 / 465.926 | `logs/k15/main.log:121` |
| `Refuse` (`try_send`) | `{9: 30}` | 99.524 / 101.314 / 102.539 | 0.001 / 0.003 / 0.012 | 11 (`{10: 15, 11: 15}`) | 0.004 / 0.004 / 0.044 | `logs/k15/main.log:153` |
| `Reserve(25 ms)` | `{11: 30}` | 121.094 / 124.310 / 127.861 | 25.890 / 26.227 / 27.220 | 9 (`{9: 30}`) | 21.758 / 22.716 / 23.049 | `logs/k15/main.log:185` |

#### Part B (50 callers, `Reserve T`, 20 scenarios per `T`)

| Way | Accepted tally (count: scenarios) | Longest accepted wait (ms) min / med / max | Longest refused wait (ms) min / med / max | Highest alive values (tally) | Diag: longest admit wait (ms) min / med / max | Log line |
| --- | --- | --- | --- | --- | --- | --- |
| `Reserve(5 ms)` | `{9: 20}` | 99.164 / 101.550 / 102.824 | 5.853 / 6.519 / 6.769 | 9 (`{9: 20}`) | 0.009 / 0.011 / 0.059 | `logs/k15/main.log:208` |
| `Reserve(15 ms)` | `{10: 20}` | 110.952 / 112.056 / 114.356 | 15.853 / 16.866 / 17.210 | 9 (`{9: 20}`) | 10.420 / 11.476 / 11.694 | `logs/k15/main.log:230` |
| `Reserve(55 ms)` | `{13: 3, 14: 17}` | 146.724 / 157.163 / 159.120 | 55.646 / 56.667 / 57.299 | 9 (`{9: 20}`) | 45.278 / 56.052 / 57.198 | `logs/k15/main.log:252` |
| `Reserve(1000 ms)` | `{50: 20}` | 557.868 / 564.446 / 567.956 | N/A | 9 (`{9: 20}`) | 458.246 / 462.977 / 466.687 | `logs/k15/main.log:274` |

*(Note on `Reserve(55 ms)`: each `tokio::time::sleep(10 ms)` takes ~11.2 ms on Linux's timer wheel, so 5 drained requests take ~56 ms, straddling the 55 ms + ~1.5 ms timeout expiry and producing 13 accepted in 3/20 scenarios and 14 in 17/20.)*

### Controls and what they showed (`logs/k15/main.log`)

- **Control 1 (Absent — 4 callers < channel capacity 8, 5 scenarios per way):** All four ways accepted `{4: 5}`, refused 0, peaked at 4 alive values, and finished with median longest accepted wait `44.987–45.062 ms` (`logs/k15/main.log:20,27,34,41`).
- **Control 2 (Present — `AliveTracker` guard test):** `after_17=(cur=17,peak=17)`, `after_drop5=(cur=12,peak=17)`, `after_all=(cur=0,peak=17)` (`logs/k15/main.log:43`).
- **Control 3 (Present — blocked `channel(1)` pre-filled with 1 value, 10 callers × 5 scenarios):** Both `Refuse` and `Reserve(5 ms)` accepted `0/50` and refused `50/50`; `Reserve(5 ms)` kept `highest_peak_alive=1` (0 caller values built on timeout) with median refused wait `6.406 ms` (`logs/k15/main.log:56`), whereas `Refuse` transiently reached `highest_peak_alive=2` with median refused wait `0.002 ms` and returned `cur_before_release=1` (`logs/k15/main.log:50`).

### Doubt checks (`logs/k15/doubts.log`)

- **Fresh 4-thread runtime per scenario (10 scenarios each for `Refuse` and `Reserve(25 ms)`):** Produced virtually identical results to reusing one 4-thread runtime: `Refuse` had `accepted={9: 10}`, longest accepted median `101.206 ms`, longest refused median `0.004 ms`, `highest_peak_alive=11` (`{10: 2, 11: 8}`) (`logs/k15/doubts.log:24`); `Reserve(25 ms)` had `accepted={11: 10}`, longest accepted median `124.197 ms`, longest refused median `26.843 ms`, `highest_peak_alive=9` (`{9: 10}`) (`logs/k15/doubts.log:36`).
- **Cold-start scenario check:** Scenario 01 in every `logs/k15/main.log` batch had no outlier behavior relative to scenarios 02–30 (`logs/k15/main.log:59,91,123,155,188,210,232,254`).

### What could still make `k15` wrong

- In `Refuse`, if the actor were not yet parked in `rx.recv().await` when the barrier opened, `accepted` could drop from 9 to 8; our 2 ms settle pause after `actor_ready` ensured the actor was always parked before callers were spawned. Conversely, on a machine with different wakeup timing across 4 worker threads, `Refuse`'s transient `peak_alive` could reach up to `9 + 3 = 12` (or higher if all 4 threads run callers before the actor pulls item #1).
- On macOS (Apple silicon), Tokio's `sleep(10 ms)` timer overshoot may differ slightly from Linux's ~1.2 ms, which can shift `Reserve(T)` acceptance counts right at boundary values like `T = 55 ms`.
- If "wait" for accepted callers were defined as admission-only wait rather than end-to-end reply wait, the numbers differ sharply for `Unbounded` (0.005 ms vs 562 ms) and `Refuse` (0.004 ms vs 101 ms); both metrics are reported in the table above to avoid ambiguity.

### Choices left open by `k15`

- Primary wait metric for accepted callers is end-to-end duration from barrier release to receiving the actor's `oneshot` reply; admission-only wait is also reported as a diagnostic column.
- `Barrier::new(50)` synchronizes only the 50 callers (after the actor signals readiness and settles for 2 ms).
- Main scenarios share one 4-thread runtime with a fresh actor, channel, barrier, and `AliveTracker` per scenario (cross-checked against fresh runtimes per scenario in `logs/k15/doubts.log`).

### Changes after seeing data (`k15`)

None. (A compile error on a partial move in `k15` Control 3 was fixed before any experiment ran and before the initial experiment commit `70fed7c`.)

### What I did not do (`k15`)

- Did not test macOS directly (deferred to coordinator via `./k15/run.sh` in `MAC.md`).
- Did not vary `channel` capacity beyond 8 or worker thread count beyond 4.
