# Prototype c9 Findings: Cyclic Bounded-Mailbox Actor Deadlocks & Prevention in Tokio

## Summary and local macOS results (manager)

This section is the manager's. The rest of the file is the builder's and reports the remote Linux machine. Each figure is labelled *measured (local macOS)*: produced on the manager's machine and seen by the manager; *measured (remote Linux)*: produced on the builder's remote machine and reported by the builder, not seen by the manager; or *read*: taken from the code.

### Which hypotheses held

| # | Hypothesis | Verdict | What decides it |
| --- | --- | --- | --- |
| 1 | Two actors that each await the other's reply inline deadlock although neither mailbox is full | **Held.** Certain when both enter the handler together; a matter of timing otherwise | `test_inline_mutual_rpc_deadlocks`, the 3-second hold test and the acyclic control. Without the in-actor barrier 47.2% of trials deadlocked, *measured (local macOS)*, and 60.6%, *measured (remote Linux)* |
| 2 | Fire-and-forget sends deadlock on full bounded mailboxes with no reply awaited | **Held.** Same split between certain and timing-dependent | `test_bounded_forward_cycle_deadlocks`, the 3-second hold test, the capacity-4 control, and the variant where external traffic fills the mailboxes |
| 3 | Timeouts on `reserve` and on the reply break the cycle with a typed error and both actors recover | **Held for recovery. The prompt's reading that the burst resolves with an error for both callers is false**: one caller succeeds in 41 of 100 runs, *measured (local macOS)*, and 40 of 50, *measured (remote Linux)* | `test_timeout_and_try_reserve_recovers_cleanly` with its standing-cycle checkpoint |
| 4 | `select!` over `recv` and a `JoinSet` of outbound calls lets both mutual calls succeed | **Held**, at the price of mailbox backpressure | `test_non_blocking_select_resolves_mutual_rpc_without_error` with its gate; `supp_fix2_unbounded_vs_bounded_backpressure` for the price |
| — | Third pattern the prompt's title promises: split request and response messages | **Partly.** Removes the hypothesis 1 deadlock; with inline sends it deadlocks at capacity 1 on the query send and on the reply send | The three `supp_fix3_*` tests |

No test needed `unsafe`. The prototype does use what the product forbids in two places, *read*: `#[allow(clippy::too_many_arguments)]` twice and `Mutex::lock().unwrap()` twice in `src/`.

### Local machine and pass rates

Apple M5 Pro, 18 cores, macOS 26.4, `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1`, `tokio 1.54.2` from the committed `Cargo.lock`. Other agents were building and testing on the machine throughout. Command: `cargo test --locked -- --nocapture` in this directory ("parallel"), and the same with `--test-threads=1` ("serial"). All *measured (local macOS)*.

| Commit | Tests | Parallel runs passed | Serial runs passed |
| --- | ---: | ---: | ---: |
| `8dc3ec0` first suite | 13 | 100 / 100 | 50 / 50 |
| `40dbc58` after review 1 | 20 | 100 / 100 | 50 / 50 |
| `8ed9505` after review 2 | 21 | 100 / 100 | **49 / 50** |
| `4b9917f` after the race fix (code last changed in `e8f3120`) | 21 | 100 / 100 | 100 / 100 |

The builder reports 50 / 50 at `8dc3ec0`, `1d1f02d`, `b5f1d8c` and `e8f3120`, *measured (remote Linux)*.

**The one local failure.** Serial run 23 at `8ed9505` failed in `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` at `tests/cyclic_deadlocks.rs:2036`: `in_flight_current` read 0 where 1 was asserted. It never failed remotely, and 300 isolated repeats of that test here did not reproduce it, *measured (local macOS)*. Cause, *read*: the actor sent its query before recording the pending entry, so the peer could be seen handling the query first. It was a fault in the test's instrumentation, not in a claim. The builder fixed it in `e8f3120` by reserving a mailbox permit, recording, then sending (see "Review 3"); 200 of 200 runs then passed here.

### Timing against the prompt's bounds, at `4b9917f`

Milliseconds, min / median / max. Local columns are 100 runs each, *measured (local macOS)*; the remote column is 50 runs at `e8f3120`, *measured (remote Linux)*.

| Quantity | Bound | Local parallel | Local serial | Remote Linux |
| --- | --- | --- | --- | --- |
| Test 1: when the 150 ms guard fired | must fire | 151.65 / 157.25 / 161.58 | 151.00 / 157.06 / 161.42 | 151.36 / 151.61 / 152.00 |
| Test 2: when the 150 ms guard fired | must fire | 151.21 / 157.26 / 161.46 | 151.17 / 157.12 / 161.77 | 151.45 / 151.81 / 152.15 |
| Test 3: cyclic burst resolved | 40 to 120 | 41.60 / 48.47 / 51.09 | 41.72 / 49.21 / 51.18 | 41.33 / 41.53 / 41.75 |
| Test 3: recovery call | under 30 | 0.01 / 0.02 / 0.25 | 0.02 / 0.08 / 0.14 | 0.10 / 0.215 / 0.40 |
| Test 4: both mutual calls succeeded | under 100 | 0.05 / 0.08 / 0.64 | 0.06 / 0.17 / 0.58 | 0.15 / 0.345 / 0.56 |
| Hypothesis 1 deadlock held, then checked | 3,000 | 3000.41 / 3009.01 / 3011.43 | 3000.61 / 3008.85 / 3011.71 | 3000.84 / 3001.89 / 3002.35 |

No prompt bound came close to failing here: the worst local values across 200 runs were 51.18 ms against 120 ms, 0.25 ms against 30 ms and 0.64 ms against 100 ms.

**The deadlocks are deadlocks, not slowness.** In both 3-second hold tests every progress counter was identical before and after the hold in 200 of 200 runs. A process running only those two tests used 0.00 s of user and 0.00 s of system CPU over 3.12 s of wall time, three times out of three, at `4b9917f`, *measured (local macOS)*. The matching controls (cycle removed, same completion condition) finished in at most 1.53 ms in 200 of 200 runs.

### Where the two platforms differ

| Observation | Local macOS | Remote Linux |
| --- | --- | --- |
| Test 3 outcome: both callers `Timeout` | 59 of 100 parallel; 96 of 100 serial | 10 of 50 |
| Test 3 outcome: one caller `Ok`, the other `Timeout` | 41 of 100 parallel; 4 of 100 serial | 40 of 50 |
| Hypothesis 1 without the barrier: trials deadlocked | 944 of 2,000 (47.2%) parallel; 867 of 2,000 (43.4%) serial | 606 of 1,000 (60.6%) |
| Hypothesis 2 without the barrier: trials deadlocked | 1,867 of 2,000 (93.3%) parallel; 1,889 of 2,000 (94.5%) serial | 786 of 1,000 (78.6%) |
| The 150 ms guard in tests 1 and 2 fires late by | 1.0 to 11.8 ms | 1.4 to 2.2 ms |
| A 40 ms reply timeout resolves the cycle after | 41.6 to 51.2 ms | 41.3 to 41.8 ms |
| Timed `reserve`, 20 ms budget, three items shed | 68.58 to 91.45 ms | 62.81 to 65.01 ms |

Local figures are at `4b9917f`, *measured (local macOS)*; remote figures at `e8f3120`, *measured (remote Linux)*. Timers fire later and less evenly on the busy Mac; no bound failed because of it. The un-barriered deadlock rates are not stable properties: across the four commits measured, hypothesis 1 ran from 25% to 47% here and from 61% to 75% remotely. Treat them as "often", not as rates. Why the test 3 split differs between platforms and between parallel and serial runs was not investigated.

Other distributions at `4b9917f`, *measured (local macOS)*, 200 runs:

- The standing-cycle checkpoint in test 3 (both queries sent, neither handled, neither trigger completed) held in 200 of 200.
- Unequal reply timeouts (A 40 ms, B 80 ms): A `Timeout` and B `Ok` in 200 of 200.
- `select!` with an unbounded `JoinSet`, peer stalled, mailbox capacity 1: the actor accepted all 1,000 triggers (high-water mark 1,000) in 200 of 200.
- Split messages with `try_send`, four callers, both mailboxes full: one `Ok` and three `PeerOverloaded` in 182 runs; two and two in 13; one `Ok`, two `PeerOverloaded` and one caller still unresolved after the 30 ms the test waits in 5. Nothing in the code would resolve it later, *read*: there is no reaper.
- Neither sensitivity test put any trial in its `undetermined` bucket (0 of 8,000).
- `try_reserve` on the capacity-1 forward cycle: both actors delivered one item and shed three in 180 runs; in the other 20 one actor delivered two or three. The builder saw one and three in 50 of 50, *measured (remote Linux)*.

### What the tests show about each way out

All *measured (local macOS)* at `4b9917f` unless marked.

- **Timeouts (hypothesis 3).** The cycle breaks only when a timer fires, so a symmetric mutual call always costs the full reply timeout and always fails at least one caller. The peer still handles the query whose caller has given up. A timed `reserve` stalls the actor's loop for one budget per item it sheds. `try_reserve` on a capacity-1 mailbox shed three of four items on a healthy one-way burst with no cycle at all, in 200 of 200 runs.
- **`select!` and `JoinSet` (hypothesis 4).** Both calls succeed in well under a millisecond. Unbounded, it removes mailbox backpressure. Capped by pausing `recv`, the hypothesis 1 deadlock returns; capped by rejecting, it does not, and the rejected callers get `PeerOverloaded`. The spawned future must own its data, *read*.
- **Split request and response messages.** No task per call, but the answer now travels through a bounded mailbox. With inline sends both actors blocked inside the reply send at capacity 1; an answer sent on a `oneshot` cannot block that way. With `try_send` a shed reply left its caller unresolved and its pending entry in place for the 50 ms the test waits; the builder's "permanently" rests on reading the code, which has no reaper. Handing the sends to tasks worked, which is the `JoinSet` cost again.
- **Read across the three,** the manager's inference, not a tested claim: every variant that survived both deadlocks at capacity 1 either never waits on a peer's mailbox from the receive loop and buffers without bound, or sheds work, or pays a timeout. None of the variants built here kept bounded mailboxes, lossless delivery and a prompt answer together on a cycle; the tests do not show that no such variant exists.

### Deviations from the prompt, in one place

- The prototype is a standalone crate here, not a module in existing scaffolding (maintainer's ruling).
- Mailbox capacities are 4 and 1 as the requirements say. The hypothesis text says 2; `supp_capacity_2_matches_hypothesis` shows both deadlocks at 2 as well.
- The "simultaneous" trigger is a `Barrier` inside each actor's handler, which the prompt allows.
- Test 2 sends one `ForwardBatch(4)` to each actor, reading "a burst of `ForwardBatch(4)` commands" as one command per actor.
- Test 3 asserts that at least one caller errs and never both succeed, not that both err (see hypothesis 3 above).
- `JoinSet` is used, not `FuturesUnordered`; `tokio` is the only dependency.
- In the fixes (not in the two naive reproducers) a peer send is written as `reserve().await`, record the counter, then `permit.send(..)`, where the prompt writes `peer_tx.send(..)`. The builder made this change in `e8f3120`, after both reviews, so that a counter is never behind a message the peer can already see. It does not change blocking behaviour: `Sender::send` in tokio 1.54.2 is itself `reserve().await` followed by `permit.send(value)`, *read* (`tokio-1.54.2/src/sync/mpsc/bounded.rs`, `send`).
- Seventeen supplementary tests and a third prevention pattern were added at the manager's and the reviewer's request.

### Reviews

A read-only reviewer on a different tool (Codex, `gpt-6-astra`) read the suite twice, at `8dc3ec0` and at `40dbc58`, and the manager read every diff. Round 1 found one required test that did not prove its hypothesis (test 4 did not show the two outbound calls overlapping); round 2 found another (test 3 sampled its counters after the cycle had resolved). Both are fixed and listed with the other findings under "Review 1" and "Review 2". "Review 3" is the local failure above. The race fix in `e8f3120` was read by the manager and not sent to the reviewer.

### Local run on the final code

`cargo test --locked -- --nocapture` at `4b9917f`, *measured (local macOS)*. Every commit after `4b9917f` changes only this file. The four required tests' lines are whole; the supplementary tests are listed by result, with six of their printed lines.

```text
running 21 tests
[test_non_blocking_select_resolves_mutual_rpc_without_error] elapsed=0.14ms (bound=100ms) | while_gated=(A:sent=1,done=0,inflight=1; B:sent=1,done=0,inflight=1) | caller_a=Ok(ActorA<-pong-from-ActorB#1) | caller_b=Ok(ActorB<-pong-from-ActorA#2) | ActorA=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 1, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 1, replies_sent: 0, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 1, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 1, replies_sent: 0, replies_shed: 0 }
[test_timeout_and_try_reserve_recovers_cleanly] cycle_elapsed=51.06ms (bound=40..120ms) | standing=(A:sent=1,handled=0,done=0; B:sent=1,handled=0,done=0) | caller_a=Err(RpcError::Timeout) | caller_b=Err(RpcError::Timeout) | recovery_elapsed=0.03ms (bound=30ms) | recovery=Ok(ActorA<-pong-from-ActorB) | ActorA=RpcSnapshot { loop_iterations: 3, external_triggers_received: 2, peer_queries_sent: 2, peer_queries_handled: 1, external_triggers_completed: 2, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 2, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 }
[test_bounded_forward_cycle_deadlocks] elapsed=155.60ms (guard=150ms, external_sends_completed=true) | awaiting: ActorA & ActorB to each complete ForwardBatch(4) and receive 4 ForwardedItems (via watch::Receiver::wait_for, zero oneshots) | ActorA=ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 } | ActorB=ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }
[test_inline_mutual_rpc_deadlocks] elapsed=156.82ms (guard=150ms, external_sends_completed=true, external_sends=0.004ms) | awaiting: both external caller oneshot::Receiver replies (reply_a_rx, reply_b_rx) via tokio::join! after sending both ExternalTriggers inside the 150ms guard | ActorA=RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 }
test supp_capacity_2_matches_hypothesis ... ok
test supp_case1_control_without_cycle_completes_promptly ... ok
test supp_case1_real_deadlock_multi_second_and_zero_progress ... ok
test supp_case1_sequential_schedule_succeeds_deterministically ... ok
test supp_case1_timing_interleaving_sensitivity ... ok
test supp_case2_control_without_cycle_completes_promptly ... ok
test supp_case2_external_traffic_fills_mailboxes_deadlocks ... ok
test supp_case2_real_deadlock_multi_second_and_zero_progress ... ok
test supp_case2_timing_interleaving_sensitivity ... ok
test supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers ... ok
test supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated ... ok
test supp_fix1_unequal_reply_timeouts_deterministic_winner ... ok
test supp_fix2_select_under_capacity_1_and_burst ... ok
test supp_fix2_unbounded_vs_bounded_backpressure ... ok
test supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations ... ok
test supp_fix3_split_async_reply_send_deadlocks_at_capacity_1 ... ok
test supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4 ... ok
test test_bounded_forward_cycle_deadlocks ... ok
test test_inline_mutual_rpc_deadlocks ... ok
test test_non_blocking_select_resolves_mutual_rpc_without_error ... ok
test test_timeout_and_try_reserve_recovers_cleanly ... ok
[supp_fix1_unequal_reply_timeouts_deterministic_winner] elapsed=45.99ms (A=40ms, B=80ms) | caller_a=Err(RpcError::Timeout) | caller_b=Ok(ActorB<-pong-from-ActorA#2)
[supp_fix3_split_async_reply_send_deadlocks_at_capacity_1] InlineSend_reply_deadlocked=158.57ms (queries_handled=(1,1), replies_sent=(0,0)) | OffloadSend_4_ok=0.18ms
[supp_fix2_unbounded_vs_bounded_backpressure] N=1000 cap=1 | unbounded(accepted=1000, high_water=1000, drain_elapsed=18.67ms) | RejectAtCap(4)(high_water=4, ok=4, overloaded=996, elapsed=17.30ms; mutual_cap1_ok=0.07ms) | PauseRecvAtCap(1)(deadlocked_elapsed=159.43ms, sent=(1,1), handled=(0,0))
[supp_fix3_split_async_cap1_burst] InlineSend_query_deadlocked=158.46ms | TrySend_4callers=(ok=1,overloaded=3,orphaned=0,live=0.15ms) | real_orphan_proof=(replies_shed=1,in_flight_stuck=1) | OffloadSend_4x2_ok=0.25ms
[supp_case1_timing_interleaving_sensitivity] trials=20 | deadlocked=9 | succeeded_without_deadlock=11 | undetermined=0 | total_elapsed=312.98ms
[supp_case2_timing_interleaving_sensitivity] sequential_elapsed=0.582ms | trials=20 | deadlocked=16 | succeeded_without_deadlock=4 | undetermined=0 | total_elapsed=591.54ms
test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.11s
```

### Not known

- Anything on the `current_thread` runtime, with more than two worker threads, or with more than two actors in a cycle.
- Cancellation, a peer that panics or exits mid-call, and a panicking task in the `JoinSet`.
- Sustained overload: the 1,000-trigger test is one burst.
- Linux on Arm, and macOS on an idle machine.
- Whether a timeout-and-retry policy on both sides livelocks: no test retries.

---

## Measurement Environment & Toolchain (Remote Builder Machine)

All measured timings and stability counts in this document were recorded on the remote builder machine (kept separate from any local manager measurements added later):

- **Host:** Remote Linux KVM virtual machine (`devbox`)
- **OS / Kernel:** `Linux 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64 GNU/Linux`
- **CPU:** `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz`, 4 cores (1 thread/core, 4 vCPUs online)
- **`rustc --version`:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`
- **`cargo --version`:** `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Resolved `tokio` version:** `tokio v1.54.2` (`features = ["rt-multi-thread", "macros", "sync", "time"]`; zero extra direct dependencies)
- **Tested commit:** `e8f3120` (50 consecutive `cargo test --locked -- --nocapture` runs across all 21 tests)
- **Product-rule notes:** Zero `unsafe` code was used anywhere in this prototype. The standalone crate relaxes the following root product-crate rules:
  - `src/` uses `#[allow(clippy::too_many_arguments)]` twice (`src/non_blocking_select_rpc.rs` and `src/split_async_rpc.rs`); the product forbids `allow` and accepts only `#[expect(..., reason = ...)]`.
  - `ForwardStats` in `src/lib.rs` calls `Mutex::lock().unwrap()` twice; the product rejects the panic family outside tests.
  - The standalone crate does not inherit root `clippy.toml` nesting/argument limits or dependency-note requirements, and integration tests use `.unwrap()` / `.expect()`.

---

## Hypothesis Verdicts

### Hypothesis 1 — Deadlock Case 1 (Mutual Synchronous RPC Wait): **HELD** (interleaving-dependent unless synchronized)

- **Result:** When `ActorA` and `ActorB` both enter `ExternalTrigger` before either handles the peer's `PeerQuery`, both send `PeerQuery` cleanly into the peer's non-full capacity-4 (or capacity-2) mailbox and then permanently deadlock awaiting `peer_reply_rx.await` inline before returning to `rx.recv().await`.
- **Proof of simultaneous trigger and real deadlock (Linux KVM, 4 vCPUs):**
  - In `test_inline_mutual_rpc_deadlocks` (capacity 4, 150 ms outer guard wrapping both external sends and the reply wait), both external `ExternalTrigger` sends complete in `0.010–0.064 ms` (median `0.012 ms`, `external_sends_completed == true`) before the wait. When the 150 ms guard fires (`151.36–152.00 ms`), per-actor progress counters prove `external_triggers_received == 1`, `peer_queries_sent == 1`, `peer_queries_handled == 0`, and `external_triggers_completed == 0` for both actors.
  - In `supp_case1_real_deadlock_multi_second_and_zero_progress`, the pair remains stuck for an additional 3.0 seconds (`3000.84–3002.35 ms`) with identical before/after progress counter snapshots (`loop_iterations == 1`, zero progress).
  - In `supp_case1_control_without_cycle_completes_promptly`, removing the cycle resolves immediately: one-directional trigger on the same cyclic pair takes `0.036–0.599 ms` (median `0.173 ms`), and simultaneous triggers on the acyclic control pair (removing only the `B -> A` edge while awaiting the identical `await_both_rpc_replies` completion condition and `Barrier::new(2)`) take `0.049–0.251 ms` (median `0.102 ms`).
  - Also verified at capacity `2` in `supp_capacity_2_matches_hypothesis` (deadlocks identically with `peer_queries_sent == 1, peer_queries_handled == 0`).
- **Does Case 1 depend on timing/interleaving, and why?**
  - **Yes — Case 1 depends on interleaving when not synchronized inside `ExternalTrigger`.** Deadlock occurs if and only if both actors dequeue their own `ExternalTrigger` before either dequeues the peer's `PeerQuery`. If `ActorA` wakes first and enqueues `PeerQuery` into `ActorB`'s FIFO mailbox before `ActorB`'s `ExternalTrigger` (or finishes before `ActorB` dequeues `ExternalTrigger`), `ActorB` answers `ActorA`'s `PeerQuery` first, `ActorA` returns to `rx.recv()`, and then `ActorB`'s `ExternalTrigger` succeeds cleanly.
  - Deterministic proof of a non-deadlocking schedule on the naive cyclic pair: `supp_case1_sequential_schedule_succeeds_deterministically` triggers `ActorA`, awaits its `Ok` reply, then triggers `ActorB` and awaits its `Ok` reply — both succeed in `0.077–0.809 ms` (median `0.333 ms`) in 50/50 runs.
  - Empirical sensitivity measurement (note: `supp_case1_timing_interleaving_sensitivity` is a measurement that passes with any split, not a deadlock-rate proof; a 30 ms expiry counts as deadlocked only when both dispatches completed and both actors show `external_triggers_received == 1`, `peer_queries_sent == 1`, `peer_queries_handled == 0`, `external_triggers_completed == 0`, with any other expiry counted in `undetermined`): across 50 runs × 20 trials = **1,000** un-barriered concurrent dispatches on this 4-vCPU Linux KVM machine, **606 / 1,000 (60.6%) deadlocked**, **394 / 1,000 (39.4%) succeeded without deadlock**, and **0 / 1,000 were `undetermined`**. Using an internal `Barrier::new(2)` in `test_inline_mutual_rpc_deadlocks` deterministically selects the fatal interleaving on 100% of runs.

### Hypothesis 2 — Deadlock Case 2 (Bounded Backpressure Send Cycle): **HELD**

- **Result:** With zero `oneshot` channels anywhere in `naive_bounded_send_cycle`, sending `ForwardBatch(4)` simultaneously to `ActorA` and `ActorB` on capacity-1 mailboxes (and capacity-2 mailboxes in `supp_capacity_2_matches_hypothesis`) permanently deadlocks both actors inside `peer_tx.send(...).await`.
- **Interleaving property & external-traffic variant (Linux KVM, 4 vCPUs):**
  - Once both actors concurrently enter `ForwardBatch(N)` with mailbox capacity `C < N`, deadlock is mathematically guaranteed on every interleaving (neither actor returns to `rx.recv().await` until it sends `N` items, each peer's mailbox accepts at most `C` items, and both actors block on item `C + 1`).
  - Without an internal barrier, `supp_case2_timing_interleaving_sensitivity` (an empirical measurement passing with any split, paired with a deterministic sequential schedule completing in `0.223–0.644 ms`; a 30 ms expiry counts as deadlocked only when both dispatches completed and both actors show `batches_started == 1`, `items_send_attempted > items_sent`, and `batches_completed == 0`, with anything else counted in `undetermined`) recorded **786 / 1,000 (78.6%) deadlocked**, **214 / 1,000 (21.4%) succeeded**, and **0 / 1,000 `undetermined`** across 1,000 un-barriered concurrent dispatches on this Linux KVM machine.
  - Independent external traffic variant (`supp_case2_external_traffic_fills_mailboxes_deadlocks`): directly modelling Hypothesis 2's wording, two independent `ExternalNoop` messages fill each capacity-2 mailbox while both actors attempt just `ForwardBatch(1)` (only 1 item each way, which could never fill capacity-2 mailboxes by themselves). Both actors block immediately on item #1 (`items_sent == 0, items_send_attempted == 1, external_noops_received == 0`), hitting the 150 ms guard (`151.27–152.31 ms`), whereas the control without external traffic completes in `0.066–0.327 ms` (median `0.159 ms`).
- **Proof of real deadlock and controls (Linux KVM, 4 vCPUs):**
  - In `test_bounded_forward_cycle_deadlocks` (capacity 1, 150 ms guard), both external `ForwardBatch(4)` sends finish immediately (`external_sends_completed = true`). When the 150 ms guard fires (`151.45–152.15 ms`), both actors show `batches_started == 1`, `items_sent == 1`, `items_send_attempted == 2`, `items_received == 0`, `batches_completed == 0`.
  - In `supp_case2_real_deadlock_multi_second_and_zero_progress`, both actors remain stuck for 3.0 additional seconds (`3000.69–3001.90 ms`) with identical before/after snapshots (`loop_iterations == 1`, zero progress).
  - In `supp_case2_control_without_cycle_completes_promptly`, widening capacity from `1` to `4` (keeping the identical simultaneous `ForwardBatch(4)`, `Barrier::new(2)`, and `await_forward_cycle_completion` condition) completes in `0.070–0.322 ms` (median `0.143 ms`). Keeping capacity `1` with one-directional traffic (`ActorA -> ActorB` only) completes in `0.078–0.274 ms` (median `0.179 ms`).
  - At capacity `2` (`supp_capacity_2_matches_hypothesis`), each actor sends `2` items and blocks on item `#3` (`items_sent == 2, items_send_attempted == 3, items_received == 0`).

### Hypothesis 3 — Prevention A (Bounded RPC Timeouts + `try_reserve` / Timed `reserve`): **HELD** (with operational costs)

- **Mutual RPC cycle (required `test_timeout_and_try_reserve_recovers_cleanly`, capacity 4, 20 ms reserve / 40 ms reply, Linux KVM 4 vCPUs):**
  - **Live standing-cycle checkpoint:** Before the first 40 ms timeout can fire, the test waits until both actors have `peer_queries_sent >= 1` and asserts on fresh snapshots that both hold `peer_queries_sent == 1`, `peer_queries_handled == 0`, and `external_triggers_completed == 0` simultaneously — proving a genuine mutual wait stood before either timeout fired (not a one-sided descheduled wait).
  - Resolves in **`41.33–41.75 ms`** (median `41.53 ms`, p95 `41.63 ms`) — asserted `>= 40 ms` and `< 120 ms` (78+ ms headroom).
  - Immediate unidirectional recovery (`ActorA -> ActorB`) succeeds in **`0.10–0.40 ms`** (median `0.215 ms`, p95 `0.39 ms`) against the **30 ms** bound.
  - **Caller error distribution across 50 runs (Linux KVM, 4 vCPUs):**
    - `Caller A = Err(RpcError::Timeout)` | `Caller B = Ok(ActorB<-pong-from-ActorA)`: **34 / 50 (68%)**
    - `Caller A = Err(RpcError::Timeout)` | `Caller B = Err(RpcError::Timeout)`: **10 / 50 (20%)**
    - `Caller A = Ok(ActorA<-pong-from-ActorB)` | `Caller B = Err(RpcError::Timeout)`: **6 / 50 (12%)**
    - Both `Ok`: **0 / 50 (0%)** (explicitly asserted impossible).
    - `RpcError::PeerOverloaded`: **0 / 50 (0%)** (capacity 4 with 1 query each way never fills the mailbox).
  - **Unequal reply timeouts (`supp_fix1_unequal_reply_timeouts_deterministic_winner`):** With `ActorA = 40 ms` and `ActorB = 80 ms` (**40 ms budget gap**), whenever scheduling delay between the two actors stays below that 40 ms gap, `ActorA` times out (`Err(RpcError::Timeout)`) and immediately returns to `rx.recv()` to answer `ActorB` (`Ok("ActorB<-pong-from-ActorA#2")`). Observed outcome on this Linux KVM machine: **`50 / 50 (100%)`** A `Timeout` / B `Ok` in **`41.25–41.53 ms`**.
- **Saturated RPC mailbox (`supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated`, capacity 1, Linux KVM 4 vCPUs):**
  - Uses asymmetric budgets (`ActorB` `reply_timeout = 1000 ms` vs `ActorA` `TryReserve` or `TimedReserve(20 ms)`, giving a **980 ms budget gap** for `TimedReserve(20 ms)` and **1000 ms** for `TryReserve`), so `ActorA` surfaces `Err(RpcError::PeerOverloaded)` and then unblocks `ActorB` (`Ok`) whenever scheduling delay stays below that gap. Observed outcome on this Linux KVM machine: **`50 / 50 (100%)`** for both policies:
    - `ReservePolicy::TryReserve`: `0.06–0.14 ms`, recovery `0.04–0.41 ms`.
    - `ReservePolicy::TimedReserve(20ms)`: `20.58–21.54 ms`, recovery `0.10–0.49 ms`.
- **Bounded-forward cycle (`supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers`, capacity 1, `ForwardBatch(4)`, Linux KVM 4 vCPUs):**
  - Asserts exact sequence-number partitioning (`forwarded_seqs ∪ shed_seqs == {0, 1, 2, 3}`) and exact FIFO delivery (`stats_b.received_seqs() == out_a.forwarded_seqs`, `stats_a.received_seqs() == out_b.forwarded_seqs`, plus exact combined recovery log):
    - **`try_reserve`**: Cycle resolves in `0.07–0.29 ms`. In **50/50 runs**, both actors forward `[0]` and shed `[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)]`; exact delivered sequences are `A: [0], B: [0]`. On unidirectional recovery at capacity 1, `try_reserve` still sheds 3 of 4 items (`forwarded=[0]`, `shed=[1, 2, 3]`) in **50/50 runs** (`0.07–0.28 ms`).
    - **`timeout(20ms, reserve())`**: Cycle resolves in `62.81–65.01 ms` (~3 × 20 ms). Across 50 runs, shed counts `(A, B)` were `(3, 2)` in **44/50**, `(2, 3)` in **5/50**, and `(3, 3)` in **1/50** (when one actor finishes its 3rd 20 ms timeout first and drains item `[0]`, the peer's item `[3]` succeeds, delivering `[0, 3]`). On unidirectional recovery at capacity 1, **all 4/4 items `[0, 1, 2, 3]` are delivered with 0 shed in 50/50 runs** (`0.15–0.55 ms`).
  - **Fate of shed items:** Every shed item failed permit acquisition with `RpcError::PeerOverloaded`, was never enqueued into the peer's mailbox, was recorded by sequence number and error in `BatchOutcome.shed`, and was dropped at the sender.

### Hypothesis 4 — Prevention B (Non-Blocking `tokio::select!` + `JoinSet`): **HELD** (with backpressure trade-off)

- **Result:** Multiplexing `rx.recv()` with `pending_rpcs.join_next()` inside `tokio::select!` eliminates mutual-RPC head-of-line deadlock without timeouts or dropped messages.
- **What the overlap gate in `test_non_blocking_select_resolves_mutual_rpc_without_error` does and does not prove (Linux KVM, 4 vCPUs):**
  - A test-controlled `ReleaseGate` (`watch::channel(false)`) sits inside each spawned outbound RPC task *after* `peer.reserve().await` + `record_peer_query_sent()` + `permit.send(PeerQuery)` and *before* `peer_reply_rx.await` completes into `pending_rpcs.join_next()`. The actor's main `select!` loop (`rx.recv()` and `PeerQuery` handling) never waits on this gate.
  - While the gate is held, the test observes `peer_queries_sent == 1`, `external_triggers_completed == 0`, and `in_flight_current == 1` on both actors simultaneously. **This proves both outbound RPC tasks were in flight and unfinished at once; it does not hold both `PeerQuery` messages unanswered, because both actors' main loops stay free to answer immediately — which is the point of the fix.**
  - After releasing the gate, both callers receive correlated `Ok` replies (`ActorA<-pong-from-ActorB#1`, `ActorB<-pong-from-ActorA#2`) in **`0.15–0.56 ms`** (median `0.345 ms`, p95 `0.46 ms`) against the **100 ms** bound (50/50 runs).
- **Capacity-1 correlated burst (`supp_fix2_select_under_capacity_1_and_burst`, Linux KVM, 4 vCPUs):**
  - 4 uniquely identified requests per actor (`101..=104` on A, `201..=204` on B) on capacity-1 mailboxes all return their exact correlated replies with verified per-actor counters (`external_triggers_received == 4`, `peer_queries_sent == 4`, `peer_queries_handled == 4`, `external_triggers_completed == 4`, `in_flight_current == 0`) in **`0.23–0.54 ms`** (median `0.380 ms`, p95 `0.50 ms`).
- **Backpressure cost & bounded variants (`supp_fix2_unbounded_vs_bounded_backpressure`, N = 1,000, capacity 1, Linux KVM 4 vCPUs):**
  - **Unbounded `JoinSet`:** With `ActorB` stalled, `ActorA` accepts all **1,000** triggers despite capacity-1 mailboxes (`in_flight_high_water == 1,000`, `external_triggers_completed == 0`), proving unbounded Fix 2 completely defeats mailbox backpressure. After unstalling `ActorB`, all 1,000 correlated replies drain in `42.30–63.63 ms` (median `47.60 ms`).
  - **Bounded `RejectAtCap(4)`:** Keeps `rx.recv()` active and rejects triggers above cap with `RpcError::PeerOverloaded`. Under 1,000 triggers with `ActorB` stalled, `in_flight_high_water == 4`, 4 succeed `Ok`, 996 return `Err(RpcError::PeerOverloaded)` (`13.65–26.03 ms`). Does **not** bring deadlock back: even at `RejectAtCap(1)` on capacity-1 channels, simultaneous mutual RPCs both return `Ok` in `0.14–0.41 ms`.
  - **Bounded `PauseRecvAtCap(1)`:** Disables `rx.recv()` in `tokio::select!` when `pending_rpcs.len() >= cap`. Restores mailbox backpressure **but brings the Case 1 deadlock right back**: simultaneous mutual triggers hit the 150 ms guard (`150.47–151.96 ms`) with `peer_queries_sent == 1, peer_queries_handled == 0` on both actors.

### Prevention Pattern C — Split Asynchronous Request/Response Messages (`split_async_rpc`): **HELD for Case 1; REINTRODUCES Case 2 on both query sends and reply sends at capacity 1**

- **Capacity-4 mutual RPC (`supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4`, Linux KVM 4 vCPUs):**
  - Uses `SplitMsg::PeerQuery { corr_id, req_id }`, `SplitMsg::PeerReply { corr_id, payload }`, and an actor-local `HashMap<u64, oneshot::Sender<...>>` with `SendPolicy::InlineSend` (zero inline `oneshot` waits, zero `JoinSet`).
  - Gated with `entry_barrier(2)` plus a 3-party `post_query_send_barrier` (never on the `PeerQuery` path): while the test holds the 3rd slot, it observes and asserts `peer_queries_sent == 1`, `peer_queries_handled == 0`, `external_triggers_completed == 0`, and `in_flight_current == 1` on both actors simultaneously. Releasing the barrier delivers correlated `Ok` replies (`#11`, `#22`) in **`0.16–0.45 ms`** (median `0.23 ms`, 50/50 runs).
- **Capacity-1 query-send burst & mitigations (`supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations`, Linux KVM 4 vCPUs):**
  - **`SendPolicy::InlineSend` (query-send cycle):** Inline `peer_tx.reserve().await` + `permit.send(SplitMsg::PeerQuery)` combined with external triggers filling both capacity-1 mailboxes deadlocks before any query or reply is sent (`150.87–152.10 ms`, `peer_queries_sent == 0`, `replies_sent == 0` on both actors, 50/50 runs).
  - **`SendPolicy::TrySend` (4-caller burst + real correlated orphan proof):**
    - Part 2a (all 4 callers asserted + 1-to-1 conservation `orphaned == replies_shed == in_flight_current`): keeps both actors live (`0.05–0.43 ms`). Across 50 runs at `e8f3120`, the 4-caller outcomes `(ok, overloaded, orphaned)` were `(1, 3, 0)` in **46/50** and `(2, 2, 0)` in **4/50** (and `(1, 2, 1)` live orphans also occurred in 8/50 runs on the earlier sweep at `b5f1d8c`).
    - Part 2b (real correlated orphaned pending-entry proof): sends real `ExternalTrigger #99` to `ActorA` (reserving a slot via `try_reserve`, inserting the real pending entry and recording `in_flight_current == 1` strictly before `permit.send(query)`), holds `ActorB`'s real `PeerReply #99` until `ExternalTrigger #100` fills `ActorA`'s capacity-1 mailbox, releases `ActorB` (`replies_shed == 1`), then releases `ActorA` so `ActorA` drains `#100` cleanly (`Ok("ActorA<-pong-from-ActorB#100")`). Caller `#99` remains unresolved after 50 ms and `ActorA.in_flight_current` stays permanently stuck at `1` (50/50 runs).
  - **`SendPolicy::OffloadSend`:** Handing outbound sends to `JoinSet<()>` resolves the capacity-1 4×2 simultaneous burst cleanly (`0.37–0.76 ms`, median `0.530 ms`, 8/8 correlated `Ok`, 50/50 runs).
- **Capacity-1 reply-send deadlock unique to split-async (`supp_fix3_split_async_reply_send_deadlocks_at_capacity_1`, Linux KVM 4 vCPUs):**
  - Unlike `oneshot::Sender::send` (which is synchronous and can never block on a peer's mailbox), split-async sends `PeerReply` back through the peer's bounded mailbox. When both actors have already sent and dequeued each other's `PeerQuery` (`peer_queries_sent == 1`, `peer_queries_handled == 1`) and external triggers fill both capacity-1 mailboxes right before `peer_tx.reserve().await` for `SplitMsg::PeerReply`, **both actors deadlock specifically on sending the reply** (`151.46–151.96 ms`, `replies_sent == 0`, `external_triggers_completed == 0` on both actors, 50/50 runs).
  - Under the identical reply-send saturation setup, `SendPolicy::OffloadSend` resolves all 4 callers `Ok` cleanly in **`0.15–0.47 ms`** (median `0.260 ms`, p95 `0.38 ms`, 50/50 runs).

---

## What Each Fix Costs

| Pattern | Cost / Trade-Off | Evidence |
| --- | --- | --- |
| **Fix 1** (`timeout_and_try_reserve_rpc`) | Stale `PeerQuery` messages remain in the peer's mailbox and are still executed after the caller timed out (wasted CPU, and duplicate/unwanted side effects if the query is not idempotent). | `test_timeout_and_try_reserve_recovers_cleanly` (`peer_queries_handled` counts stale queries drained after timeout) |
| **Fix 1** (`timeout_and_try_reserve_rpc`) | In a symmetric cycle, Fix 1 fails one or both callers on every cycle (50/50 runs) and adds the full reply timeout (`41.33–41.75 ms`) as tail latency. | `test_timeout_and_try_reserve_recovers_cleanly` |
| **Fix 1** (`TimedReserve` on `ForwardBatch`) | Stalls the actor's main loop for one full reserve budget per shed item (`~3 × 20 ms = 62.81–65.01 ms` for 3 shed items), so loop stall latency grows linearly with batch size. | `supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers` |
| **Fix 1** (`TryReserve` on `ForwardBatch`) | Sheds items even on a healthy one-directional burst when the sender outruns the receiver on a small mailbox (`forwarded=[0], shed=[1, 2, 3]` in 50/50 recovery runs at capacity 1). | `supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers` |
| **Fix 2** (`non_blocking_select_rpc`, unbounded) | Completely defeats bounded-mailbox backpressure under a stalled peer: accepts 1,000 triggers into heap-allocated `JoinSet` tasks even at mailbox capacity 1 (`in_flight_high_water == 1,000`). | `supp_fix2_unbounded_vs_bounded_backpressure` |
| **Fix 2** (`non_blocking_select_rpc`, bounded) | Bounding by pausing `rx.recv()` (`PauseRecvAtCap`) brings the Case 1 deadlock back; bounding by rejecting (`RejectAtCap`) stays deadlock-free but reintroduces load-shedding (`PeerOverloaded`). | `supp_fix2_unbounded_vs_bounded_backpressure` |
| **Fix 2** (`non_blocking_select_rpc`) | Spawned `JoinSet` futures must be `'static` (owned data only): the handler can no longer borrow `&mut ActorState` across the peer RPC `.await`. | Structural Rust/Tokio requirement of `JoinSet::spawn` *(compile-time property; not a runtime test)* |
| **Fix 2** (`non_blocking_select_rpc`) | Replies complete out of order relative to arrival order because `JoinSet::join_next()` yields whichever task finishes first. | Correlation by `req_id` verified in `supp_fix2_select_under_capacity_1_and_burst`; out-of-order completion itself is *(untested)* |
| **Fix 2** (`non_blocking_select_rpc`) | A panicking RPC task in `JoinSet` causes `if let Ok((caller_reply, result)) = joined` (`src/non_blocking_select_rpc.rs`) to drop `caller_reply` silently, so the caller observes `oneshot::RecvError` rather than a typed `RpcError`. | *(untested; directly visible in `src/non_blocking_select_rpc.rs`)* |
| **Fix 3** (`split_async_rpc`, `InlineSend`) | Eliminates Case 1 without `JoinSet` or `'static` tasks, **but** still awaits `peer_tx.reserve().await` inline — bringing back Case 2 backpressure deadlocks on both `PeerQuery` sends and (uniquely to split-async) `PeerReply` sends under capacity-1 saturation. | `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` & `supp_fix3_split_async_reply_send_deadlocks_at_capacity_1` |
| **Fix 3** (`split_async_rpc`, `TrySend`) | Breaks the capacity-1 deadlock without spawned tasks, but sheds `PeerQuery` (`PeerOverloaded`) and sheds `PeerReply` (`replies_shed >= 1`), leaving real correlated entries permanently orphaned in the requester's `pending` map (`in_flight_current == 1`) unless paired with a timeout/reaper. | `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` (Part 2b correlated `#99` proof 50/50) |
| **Fix 3** (`split_async_rpc`, `OffloadSend`) | Resolves both query-send and reply-send capacity-1 saturation with 100% `Ok`, at the cost of reintroducing spawned send tasks (`JoinSet<()>`) and heap buffering of outbound messages (same unbounded-memory caveat as Fix 2 unless capped). | `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` & `supp_fix3_split_async_reply_send_deadlocks_at_capacity_1` |

---

## Stability & Timing Spread (50 Consecutive Runs — Remote Linux KVM Devbox)

Executed 50 consecutive runs of `cargo test --locked -- --nocapture` at commit `e8f3120` on the 4-vCPU Linux KVM devbox (`Intel Xeon Platinum 8581C @ 2.10GHz`, `rustc 1.99.1`, `tokio 1.54.2`):

- **Pass rate:** **50 / 50 (100.0%)**, 0 failures, 21 tests per run (1,050 test executions total).
- **Total elapsed wall time (50 runs):** `167.23 s` (`3.35 s` median per full `cargo test` run, including two 3-second real-deadlock proofs running in parallel).

| Test / Metric (Linux x86_64 KVM, 4 vCPUs) | Bound / Guard | Min (ms) | Median (ms) | p95 (ms) | Max (ms) | Notes |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| Full `cargo test --locked -- --nocapture` wall clock | — | 3225.89 | 3347.00 | 3351.05 | 3351.33 | Parallel 3 s deadlock holds dominate |
| `test_inline_mutual_rpc_deadlocks` (elapsed) | 150 ms guard | 151.36 | 151.61 | 151.90 | 152.00 | Sends inside guard: 0.010–0.064 ms |
| `test_bounded_forward_cycle_deadlocks` (elapsed) | 150 ms guard | 151.45 | 151.81 | 152.04 | 152.15 | `external_sends_completed == true` |
| `test_timeout_and_try_reserve_recovers_cleanly` (cycle) | 40..120 ms | 41.33 | 41.53 | 41.63 | 41.75 | Standing checkpoint 50/50; 34 A-err/B-ok, 10 both-err, 6 A-ok/B-err |
| `test_timeout_and_try_reserve_recovers_cleanly` (recovery) | < 30 ms | 0.10 | 0.215 | 0.39 | 0.40 | 50/50 `Ok`; >75× headroom |
| `test_non_blocking_select_resolves_mutual_rpc_without_error` | < 100 ms | 0.15 | 0.345 | 0.46 | 0.56 | Gated overlap proven; 50/50 both `Ok` |
| `supp_case1_real_deadlock_multi_second_and_zero_progress` | 3000 ms hold | 3000.84 | 3001.89 | 3002.07 | 3002.35 | Zero counter change across 3 s |
| `supp_case1_control` (one-directional) | < 150 ms | 0.036 | 0.173 | 0.468 | 0.599 | Cyclic topology, single direction |
| `supp_case1_control` (acyclic both replies) | < 150 ms | 0.049 | 0.102 | 0.215 | 0.251 | Identical `tokio::join!` completion |
| `supp_case1_sequential_schedule_succeeds_deterministically` | < 100 ms each | 0.077 | 0.333 | 0.695 | 0.809 | Deterministic A-then-B on naive pair |
| `supp_case1_timing_interleaving_sensitivity` (20 trials) | 30 ms/trial | 35.79 | 384.46 | 576.08 | 606.61 | 606/1000 deadlocked, 394/1000 ok, 0 undetermined |
| `supp_case2_real_deadlock_multi_second_and_zero_progress` | 3000 ms hold | 3000.69 | 3000.91 | 3001.80 | 3001.90 | Zero counter change across 3 s |
| `supp_case2_control` (capacity 4, both actors) | < 150 ms | 0.070 | 0.143 | 0.310 | 0.322 | Identical `watch` completion |
| `supp_case2_control` (capacity 1, one-directional) | < 150 ms | 0.078 | 0.179 | 0.240 | 0.274 | No reverse cycle |
| `supp_case2_timing_interleaving_sensitivity` (seq / 20 trials) | 30 ms/trial | 0.223 / 383.64 | 0.393 / 508.93 | 0.494 / 575.68 | 0.644 / 604.33 | 786/1000 deadlocked, 214/1000 ok, 0 undetermined |
| `supp_case2_external_traffic_fills_mailboxes` (deadlock / ctrl) | 150 ms guard | 151.27 / 0.066 | 151.44 / 0.159 | 151.67 / 0.255 | 152.31 / 0.327 | Cap 2, `ForwardBatch(1)` + 2 noops |
| `supp_capacity_2_matches_hypothesis` | 150 ms guard | 150.68 | 151.70 | 152.06 | 152.09 | Cap-2 Case 1 & Case 2 concurrent |
| `supp_fix1_unequal_reply_timeouts_deterministic_winner` | 40..75 ms | 41.25 | 41.44 | 41.49 | 41.53 | 50/50 A=`Timeout`, B=`Ok` (40 ms gap) |
| `supp_fix1_bounded_forward` (`try_reserve` cycle / rec) | < 120 / 100 ms | 0.07 / 0.07 | 0.11 / 0.09 | 0.28 / 0.23 | 0.29 / 0.28 | `(3,3)` shed; rec `forwarded=[0]` 50/50 |
| `supp_fix1_bounded_forward` (`timed_reserve_20ms` cycle / rec) | < 200 / 100 ms | 62.81 / 0.15 | 64.02 / 0.27 | 64.27 / 0.46 | 65.01 / 0.55 | `(3,2)`:44, `(2,3)`:5, `(3,3)`:1; rec 4/4 |
| `supp_fix1_rpc_saturated` (`try_reserve` / recovery) | < 120 / 30 ms | 0.06 / 0.04 | 0.11 / 0.06 | 0.13 / 0.13 | 0.14 / 0.41 | 50/50 A=`PeerOverloaded`, B=`Ok` (1000 ms gap) |
| `supp_fix1_rpc_saturated` (`timed_reserve_20ms` / recovery) | < 120 / 30 ms | 20.58 / 0.10 | 21.38 / 0.16 | 21.49 / 0.33 | 21.54 / 0.49 | 50/50 A=`PeerOverloaded`, B=`Ok` (980 ms gap) |
| `supp_fix2_select_under_capacity_1_and_burst` | < 100 ms | 0.23 | 0.380 | 0.50 | 0.54 | 8/8 correlated `Ok` + counters asserted |
| `supp_fix2_backpressure` (unbounded 1k / RejectAtCap / mutual / PauseRecv) | — | 42.30 / 13.65 / 0.14 / 150.47 | 47.60 / 16.29 / 0.225 / 151.58 | 58.34 / 21.36 / 0.35 / 151.87 | 63.63 / 26.03 / 0.41 / 151.96 | High-water 1000 vs 4; PauseRecv deadlocks |
| `supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4` | < 100 ms | 0.16 | 0.23 | 0.36 | 0.45 | Gated overlap proven; zero `JoinSet` |
| `supp_fix3_split_async_cap1` (Inline query / TrySend live / Offload 4×2) | 150 / 100 / 100 ms | 150.87 / 0.05 / 0.37 | 151.80 / 0.13 / 0.530 | 152.00 / 0.30 / 0.70 | 152.10 / 0.43 / 0.76 | Real orphan `#99` 50/50; Offload 8/8 `Ok` |
| `supp_fix3_split_async_reply_send_deadlocks_at_capacity_1` (Inline / Offload) | 150 / 100 ms | 151.46 / 0.15 | 151.70 / 0.260 | 151.94 / 0.38 | 151.96 / 0.47 | Reply-send deadlock 50/50; Offload 4/4 `Ok` |

---

## Representative Verbatim Test Output (`cargo test --locked -- --nocapture`)

Measured on remote `Linux 6.18.65 x86_64` KVM devbox (`Intel Xeon Platinum 8581C`, 4 vCPUs, `rustc 1.99.1`, `tokio 1.54.2`, commit `e8f3120`, Run 1 of 50):

```text
running 21 tests
[supp_case1_sequential_schedule_succeeds_deterministically] elapsed=0.671ms | res_a=Ok(ActorA<-pong-from-ActorB#1) | res_b=Ok(ActorB<-pong-from-ActorA#2)
[supp_case1_control_without_cycle_completes_promptly] one_directional_elapsed=0.130ms | acyclic_both_replies_elapsed=0.104ms
test supp_case1_control_without_cycle_completes_promptly ... ok
test supp_case1_sequential_schedule_succeeds_deterministically ... ok
[supp_case2_control_without_cycle_completes_promptly] cap4_both_elapsed=0.110ms | cap1_one_dir_elapsed=0.228ms
test supp_case2_control_without_cycle_completes_promptly ... ok
[supp_capacity_2_matches_hypothesis] elapsed=151.72ms | cap2_case1=(RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 }, RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 }) | cap2_case2=(ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 3, items_sent: 2, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }, ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 3, items_sent: 2, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 })
test supp_capacity_2_matches_hypothesis ... ok
[supp_case2_external_traffic_fills_mailboxes_deadlocks] deadlock_elapsed=151.37ms (cap=2, ForwardBatch(1) + 2 ExternalNoop each) | control_elapsed=0.137ms | ActorA=ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 1, items_sent: 0, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 } | ActorB=ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 1, items_sent: 0, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }
test supp_case2_external_traffic_fills_mailboxes_deadlocks ... ok
[supp_case1_timing_interleaving_sensitivity] trials=20 | deadlocked=12 | succeeded_without_deadlock=8 | undetermined=0 | total_elapsed=382.82ms
test supp_case1_timing_interleaving_sensitivity ... ok
[supp_fix1_bounded_forward_cycle:try_reserve] cycle_elapsed=0.10ms | A(forwarded=[0], shed=[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)]) | B(forwarded=[0], shed=[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)]) | delivered=(A:[0], B:[0]) | recovery_elapsed=0.07ms | recovery(forwarded=[0], shed=[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)], B_total_received=2)
[supp_fix1_bounded_forward_cycle:timed_reserve_20ms] cycle_elapsed=64.02ms | A(forwarded=[0, 3], shed=[(1, PeerOverloaded), (2, PeerOverloaded)]) | B(forwarded=[0], shed=[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)]) | delivered=(A:[0], B:[0, 3]) | recovery_elapsed=0.41ms | recovery(forwarded=[0, 1, 2, 3], shed=[], B_total_received=6)
test supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers ... ok
[supp_fix1_rpc_saturated:try_reserve] elapsed=0.10ms | caller_a=Err(RpcError::PeerOverloaded) | caller_b=Ok(ActorB<-pong-from-ActorA) | filler=pong-from-ActorB | recovery_elapsed=0.06ms | recovery=Ok(ActorA<-pong-from-ActorB)
[supp_fix1_rpc_saturated:timed_reserve_20ms] elapsed=21.49ms | caller_a=Err(RpcError::PeerOverloaded) | caller_b=Ok(ActorB<-pong-from-ActorA) | filler=pong-from-ActorB | recovery_elapsed=0.20ms | recovery=Ok(ActorA<-pong-from-ActorB)
test supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated ... ok
[supp_fix1_unequal_reply_timeouts_deterministic_winner] elapsed=41.41ms (A=40ms, B=80ms) | caller_a=Err(RpcError::Timeout) | caller_b=Ok(ActorB<-pong-from-ActorA#2)
test supp_fix1_unequal_reply_timeouts_deterministic_winner ... ok
[supp_fix2_select_under_capacity_1_and_burst] elapsed=0.42ms (bound=100ms, cap=1, burst=4x2, correlated) | ActorA=RpcSnapshot { loop_iterations: 12, external_triggers_received: 4, peer_queries_sent: 4, peer_queries_handled: 4, external_triggers_completed: 4, in_flight_current: 0, in_flight_high_water: 3, replies_sent: 0, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 12, external_triggers_received: 4, peer_queries_sent: 4, peer_queries_handled: 4, external_triggers_completed: 4, in_flight_current: 0, in_flight_high_water: 4, replies_sent: 0, replies_shed: 0 }
test supp_fix2_select_under_capacity_1_and_burst ... ok
[supp_case2_timing_interleaving_sensitivity] sequential_elapsed=0.336ms | trials=20 | deadlocked=15 | succeeded_without_deadlock=5 | undetermined=0 | total_elapsed=476.81ms
test supp_case2_timing_interleaving_sensitivity ... ok
[supp_fix2_unbounded_vs_bounded_backpressure] N=1000 cap=1 | unbounded(accepted=1000, high_water=1000, drain_elapsed=44.64ms) | RejectAtCap(4)(high_water=4, ok=4, overloaded=996, elapsed=14.40ms; mutual_cap1_ok=0.27ms) | PauseRecvAtCap(1)(deadlocked_elapsed=150.69ms, sent=(1,1), handled=(0,0))
test supp_fix2_unbounded_vs_bounded_backpressure ... ok
[supp_fix3_split_async_cap1_burst] InlineSend_query_deadlocked=151.62ms | TrySend_4callers=(ok=1,overloaded=3,orphaned=0,live=0.16ms) | real_orphan_proof=(replies_shed=1,in_flight_stuck=1) | OffloadSend_4x2_ok=0.59ms
test supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations ... ok
[supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4] elapsed=0.28ms (bound=100ms, InlineSend, zero JoinSet) | while_gated=(A:sent=1,done=0; B:sent=1,done=0) | caller_a=Ok(ActorA<-pong-from-ActorB#11) | caller_b=Ok(ActorB<-pong-from-ActorA#22) | ActorA=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 1, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 1, replies_sent: 1, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 1, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 1, replies_sent: 1, replies_shed: 0 }
test supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4 ... ok
[supp_fix3_split_async_reply_send_deadlocks_at_capacity_1] InlineSend_reply_deadlocked=151.61ms (queries_handled=(1,1), replies_sent=(0,0)) | OffloadSend_4_ok=0.26ms
test supp_fix3_split_async_reply_send_deadlocks_at_capacity_1 ... ok
[test_bounded_forward_cycle_deadlocks] elapsed=151.80ms (guard=150ms, external_sends_completed=true) | awaiting: ActorA & ActorB to each complete ForwardBatch(4) and receive 4 ForwardedItems (via watch::Receiver::wait_for, zero oneshots) | ActorA=ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 } | ActorB=ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }
test test_bounded_forward_cycle_deadlocks ... ok
[test_non_blocking_select_resolves_mutual_rpc_without_error] elapsed=0.36ms (bound=100ms) | while_gated=(A:sent=1,done=0,inflight=1; B:sent=1,done=0,inflight=1) | caller_a=Ok(ActorA<-pong-from-ActorB#1) | caller_b=Ok(ActorB<-pong-from-ActorA#2) | ActorA=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 1, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 1, replies_sent: 0, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 1, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 1, replies_sent: 0, replies_shed: 0 }
test test_non_blocking_select_resolves_mutual_rpc_without_error ... ok
[test_inline_mutual_rpc_deadlocks] elapsed=151.52ms (guard=150ms, external_sends_completed=true, external_sends=0.010ms) | awaiting: both external caller oneshot::Receiver replies (reply_a_rx, reply_b_rx) via tokio::join! after sending both ExternalTriggers inside the 150ms guard | ActorA=RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 }
[test_timeout_and_try_reserve_recovers_cleanly] cycle_elapsed=41.54ms (bound=40..120ms) | standing=(A:sent=1,handled=0,done=0; B:sent=1,handled=0,done=0) | caller_a=Err(RpcError::Timeout) | caller_b=Ok(ActorB<-pong-from-ActorA) | recovery_elapsed=0.39ms (bound=30ms) | recovery=Ok(ActorA<-pong-from-ActorB) | ActorA=RpcSnapshot { loop_iterations: 3, external_triggers_received: 2, peer_queries_sent: 2, peer_queries_handled: 1, external_triggers_completed: 2, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 2, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 }
test test_inline_mutual_rpc_deadlocks ... ok
test test_timeout_and_try_reserve_recovers_cleanly ... ok
[supp_case1_real_deadlock_multi_second_and_zero_progress] hold_elapsed=3001.81ms | awaiting: both caller oneshot::Receiver replies (reply_a_rx, reply_b_rx) | before=(RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 }, RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 }) | after=(RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 }, RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 })
test supp_case1_real_deadlock_multi_second_and_zero_progress ... ok
[supp_case2_real_deadlock_multi_second_and_zero_progress] hold_elapsed=3000.90ms | awaiting: ActorA & ActorB to each complete ForwardBatch(4) and receive 4 ForwardedItems | before=(ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }, ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }) | after=(ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }, ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 })
test supp_case2_real_deadlock_multi_second_and_zero_progress ... ok

test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.26s
```

---

## Deviations, Reversible Assumptions, and Design Notes

1. **Standalone crate isolation:** Per the builder brief, this prototype lives in its own `[workspace]` crate at `prototypes/c9_cyclic_rpc_deadlock/` with its own `Cargo.toml`, `Cargo.lock`, and `.gitignore`, modifying nothing outside this directory.
2. **Zero extra dependencies (`JoinSet` instead of `FuturesUnordered`):** Used `tokio::task::JoinSet` with only `tokio` (`rt-multi-thread`, `macros`, `sync`, `time`), matching the prompt's zero-extra-dependency option.
3. **Capacity discrepancy (`2` vs `4` and `1`):** The Hypothesis section cites capacity `2`, while the Implementation Requirements specify capacity `4` for Case 1 / Fix 1 / Fix 2 and capacity `1` for Case 2. The four required tests follow the exact requirements (`4` and `1`), and `supp_capacity_2_matches_hypothesis` plus `supp_case2_external_traffic_fills_mailboxes_deadlocks` additionally verify capacity `2`.
4. **Fix 1 cyclic burst assertion (`>= 1` caller errors, never both `Ok`):** In `test_timeout_and_try_reserve_recovers_cleanly`, we assert a live standing-cycle checkpoint (`peer_queries_sent == 1`, `peer_queries_handled == 0`, `external_triggers_completed == 0` on both actors before the 40 ms timeout fires), each caller receives `Ok` or `Err(RpcError::Timeout | RpcError::PeerOverloaded)`, never both `Ok`, and `cycle_elapsed` is in `[40 ms, 120 ms)`. Requiring *both* callers to error would fail on 80% of runs here (40/50) because the first actor whose 40 ms timer fires returns to `rx.recv()` and answers its peer's waiting `PeerQuery` before the peer's 40 ms timer expires.
5. **Explicit task abort on teardown (`ActorPair::shutdown` + `Drop`):** Dropping external `mpsc::Sender` handles does not close cyclic actor mailboxes because `ActorA` holds `tx_b` and `ActorB` holds `tx_a`, and deadlocked actors never return to `rx.recv()`. `ActorPair` aborts both `JoinHandle`s in `Drop` and awaits their termination in `shutdown()`.
6. **Zero-`oneshot` completion tracking for Case 2:** `naive_bounded_send_cycle` tracks progress via lock-free atomics plus `tokio::sync::watch::Sender<ForwardSnapshot>`, so Reproducer 2 contains zero `oneshot` channels anywhere while still giving tests a real completion condition (`await_forward_cycle_completion`) shared identically with the capacity-4 control.
7. **`req_id` field on `RpcMsg`:** Added `req_id: u64` (with default-0 helper constructors) so bursts in Fix 2 and Fix 3 verify exact per-caller reply correlation.

---

## What Could Not Be Tested Here

- **`current_thread` runtime flavor:** All 21 tests use `#[tokio::test(flavor = "multi_thread", worker_threads = 2)]`; single-threaded `current_thread` scheduling and task-starvation behavior were not tested.
- **Cycles of more than two actors (`N >= 3` rings / arbitrary graphs):** Only 2-actor (`ActorA <-> ActorB`) cycles were tested.
- **Task cancellation and peer failure mid-RPC:** Dropping an external caller's `oneshot::Receiver` mid-flight, aborting one peer mid-RPC, or panicking inside a `JoinSet` RPC task were not tested (only clean shutdown and normal/overloaded paths were tested).
- **Sustained overload / memory ceilings:** `supp_fix2_unbounded_vs_bounded_backpressure` measures a 1,000-request burst under a stalled peer, not sustained long-running overload or OOM behavior.
- **Busy Apple-silicon macOS scheduler and timer coalescing:** All numbers in the builder's sections of this file were measured on the remote 4-vCPU x86_64 Linux KVM devbox; local macOS behavior is measured separately by the manager, in the first section.

---

## Review 1

1. **fixed** — Added `ReleaseGate` inside `non_blocking_select_rpc`'s spawned outbound RPC task (after `peer.reserve().await` + `record_peer_query_sent()` + `permit.send(PeerQuery)`, never on the main loop's `PeerQuery` path); `test_non_blocking_select_resolves_mutual_rpc_without_error` now observes and asserts `peer_queries_sent == 1`, `external_triggers_completed == 0`, and `in_flight_current == 1` on both actors while held, then releases and asserts both `Ok` within 100 ms.
2. **fixed** — Strengthened `test_timeout_and_try_reserve_recovers_cleanly` to assert each caller is `Ok` or `Err(Timeout | PeerOverloaded)`, never both `Ok`, `cycle_elapsed >= 40 ms` (and `< 120 ms`), and `peer_queries_sent == 1` on both actors before resolution; added `supp_fix1_unequal_reply_timeouts_deterministic_winner` (A = 40 ms, B = 80 ms, 40 ms budget gap) observing A `Timeout` / B `Ok` in 50/50 runs.
3. **fixed** — Moved both `ExternalTrigger` sends inside the 150 ms `tokio::time::timeout` guard in `test_inline_mutual_rpc_deadlocks` and added the `external_sends_completed` flag assertion proving the sends completed before waiting.
4. **fixed** — Implemented the third prevention pattern in `src/split_async_rpc.rs` (split `PeerQuery` / `PeerReply` messages with actor-local `HashMap` correlation map, no inline `oneshot` wait, no `JoinSet`), added `supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4` (gated overlap at capacity 4) and `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` proving `InlineSend` reintroduces Case 2 deadlock at capacity 1 and comparing `TrySend` vs `OffloadSend`.
5. **fixed** — Added `InFlightLimit` (`Unbounded`, `RejectAtCap`, `PauseRecvAtCap`) and `in_flight_high_water` tracking to `non_blocking_select_rpc`, plus `supp_fix2_unbounded_vs_bounded_backpressure` measuring `N = 1,000` at capacity 1 (high-water 1,000 unbounded vs 4 with `RejectAtCap(4)`), proving `RejectAtCap(1)` stays deadlock-free while `PauseRecvAtCap(1)` brings Case 1 deadlock back.
6. **fixed** — Added unique `req_id` correlation to `RpcMsg` and updated `supp_fix2_select_under_capacity_1_and_burst` to verify all 8 callers (`101..=104`, `201..=204`) receive their own correlated reply and to assert all per-actor counters explicitly.
7. **fixed** — Added `supp_case2_timing_interleaving_sensitivity` and `supp_case2_external_traffic_fills_mailboxes_deadlocks` (independent `ExternalNoop` traffic filling capacity-2 mailboxes while both actors execute `ForwardBatch(1)`, plus non-flooded control).
8. **fixed** — Documented that `supp_case1_timing_interleaving_sensitivity` (and its Case 2 twin) are empirical measurements rather than pass/fail deadlock-rate proofs, and added `supp_case1_sequential_schedule_succeeds_deterministically` proving A-then-B succeeds deterministically on the naive cyclic pair.
9. **fixed** — Updated `supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated` to use `spawn_pair_asymmetric` with `ActorB` `reply_timeout = 1000 ms` vs `ActorA` `TryReserve` / `20 ms` (980 ms budget gap), observing A `PeerOverloaded` / B `Ok` in 50/50 runs.
10. **fixed** — Recorded exact delivered sequence numbers in `ForwardStats::received_seqs()` and `BatchOutcome.forwarded_seqs`, asserted exact sequence-number partitioning (`0..4`) and exact FIFO delivery on both actors in `supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers`, and documented Fix 1's linear `O(shed × reserve_budget)` loop stall in "What each fix costs".
11. **fixed** — Added the "What each fix costs" section to `FINDINGS.md` with every trade-off linked to its proving test or marked untested.
12. **fixed** — Labelled all measured numbers with the remote 4-vCPU Linux KVM devbox machine and kept them completely separate from any local manager measurements.
13. **fixed** — Expanded "What could not be tested here" to include `current_thread`, cycles of more than two actors, task cancellation and peer failure mid-RPC, sustained overload, and busy Apple-silicon macOS behavior.

---

## Review 2

1. **fixed** — Added a live standing-cycle checkpoint inside `test_timeout_and_try_reserve_recovers_cleanly` that waits until both actors have `peer_queries_sent >= 1` and asserts `peer_queries_sent == 1`, `peer_queries_handled == 0`, and `external_triggers_completed == 0` on both actors *before* the 40 ms reply timeout can fire, then retains all existing assertions; updated `FINDINGS.md` to describe what the standing checkpoint proves.
2. **fixed** — Changed both `RpcStats::publish` and `ForwardStats::publish` in `src/lib.rs` to build the snapshot inside `watch::Sender::send_modify`, holding the `watch` write lock so concurrent publishers can never overwrite a newer snapshot with an older one.
3. **fixed** — Added dispatch-completion tracking and a third `undetermined` bucket to both `supp_case2_timing_interleaving_sensitivity` (counting deadlocked only when both dispatches completed and both actors show `batches_started == 1`, `items_send_attempted > items_sent`, `batches_completed == 0`) and `supp_case1_timing_interleaving_sensitivity` (counting deadlocked only when both dispatches completed and both actors show `external_triggers_received == 1`, `peer_queries_sent == 1`, `peer_queries_handled == 0`, `external_triggers_completed == 0`); restated the refreshed 1,000-trial figures (`78.6%` deadlocked / `0` undetermined for Case 2; `60.6%` deadlocked / `0` undetermined for Case 1).
4. **fixed** — Replaced the synthetic `corr_id: 777` injection in `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` Part 2b with a real correlated `ExternalTrigger #99` on `ActorA` whose real `PeerReply` `ActorB` sheds into `ActorA`'s full mailbox (`replies_shed == 1`), proving `#100` drains cleanly while `#99` stays unresolved after 50 ms and `ActorA.in_flight_current` stays permanently stuck at `1`; updated Part 2a to assert all four callers (`ta1`, `ta2`, `tb1`, `tb2`) and exact 1-to-1 conservation (`orphaned == replies_shed == in_flight_current`).
5. **fixed** — Narrowed the `FINDINGS.md` description of Part 1 of `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` to a query-send cycle (no reply sent) and added `supp_fix3_split_async_reply_send_deadlocks_at_capacity_1` proving the pattern-specific `PeerReply`-send deadlock (`queries_handled=(1,1)`, `replies_sent=(0,0)` blocked on full capacity-1 mailboxes, unlike `oneshot` replies) along with `OffloadSend` resolving all 4 callers `Ok`.
6. **fixed** — Replaced "deterministic" in `FINDINGS.md` for `supp_fix1_unequal_reply_timeouts_deterministic_winner` and `supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated` with accurate statements specifying the budget gaps (`40 ms` and `980 ms`/`1000 ms`), the scheduling-delay condition, and the `50 / 50` observed rates on the remote Linux KVM machine.
7. **fixed** — Added explicit notes under Product-rule notes for the two `#[allow(clippy::too_many_arguments)]` attributes in `src/` and the two `Mutex::lock().unwrap()` calls in `ForwardStats` (`src/lib.rs`).
8. **fixed** — Added the explicit sentence under Hypothesis 4 clarifying what the `ReleaseGate` in `test_non_blocking_select_resolves_mutual_rpc_without_error` proves (both outbound RPC tasks in flight and unfinished simultaneously) and does not prove (does not hold both `PeerQuery` messages unanswered, because both main loops remain free to answer).

---

## Review 3

1. **fixed** — **What was wrong:** Under `SendPolicy::TrySend` in `src/split_async_rpc.rs`, `ActorA` called `peer_tx.try_send(query)` *before* `pending.insert(corr_id, reply)`, `stats.record_in_flight_enter()`, and `stats.record_peer_query_sent()`. On a fast multi-core machine (1/150 runs on macOS at `8ed9505`), `ActorB` could dequeue `query` and increment `peer_queries_handled` before `ActorA` incremented `in_flight_current`, causing `tests/cyclic_deadlocks.rs:2036` (`assert_eq!(orphan_pair.stats_a.snapshot().in_flight_current, 1)` right after waiting only on `stats_b.peer_queries_handled >= 1`) to observe `0`. Auditing every other `wait_until` and snapshot-after-wait assertion across `src/` and `tests/` uncovered the same send-before-record pattern on `InlineSend`/`OffloadSend` in `src/split_async_rpc.rs` (`send` before `record_peer_query_sent` / `record_reply_sent`), `src/non_blocking_select_rpc.rs` (`peer.send` before `record_peer_query_sent`), and `src/timeout_and_try_reserve_rpc.rs` (`permit.send` before `record_peer_query_sent`).
   - **What changed (`e8f3120`):** Converted all peer sends in `src/split_async_rpc.rs` and `src/non_blocking_select_rpc.rs` to `try_reserve()` / `reserve().await` so `pending.insert` and every `record_*` counter update execute strictly *before* `permit.send(...)` makes the message visible to the peer, moved `stats.record_peer_query_sent()` strictly before `permit.send(...)` in `src/timeout_and_try_reserve_rpc.rs`, and updated Part 2b of `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` to wait explicitly on both `orphan_pair.stats_a.wait_until(|s| s.in_flight_current >= 1 && s.peer_queries_sent >= 1)` and `orphan_pair.stats_b.wait_until(|s| s.peer_queries_handled >= 1)` without weakening the `in_flight_current == 1` assertion. Verified 50 / 50 consecutive `cargo test --locked -- --nocapture` runs on the remote Linux KVM devbox.
