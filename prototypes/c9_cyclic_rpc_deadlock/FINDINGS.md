# Prototype c9 Findings: Cyclic Bounded-Mailbox Actor Deadlocks & Prevention in Tokio

## Measurement Environment & Toolchain

All measured timings and stability counts in this document were recorded on:

- **Host:** Remote Linux KVM virtual machine (`devbox`)
- **OS / Kernel:** `Linux 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64 GNU/Linux`
- **CPU:** `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz`, 4 cores (1 thread/core, 4 vCPUs online)
- **`rustc --version`:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`
- **`cargo --version`:** `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Resolved `tokio` version:** `tokio v1.54.2` (`features = ["rt-multi-thread", "macros", "sync", "time"]`; zero extra direct dependencies)
- **Product-rule notes:** Zero `unsafe` code was used anywhere in this prototype. The standalone crate does not inherit the root workspace's `clippy.toml` limits (maximum 5 function arguments and block-nesting depth) or dependency-note requirements, and integration tests use `.unwrap()` / `.expect()`.

---

## Hypothesis Verdicts

### Hypothesis 1 — Deadlock Case 1 (Mutual Synchronous RPC Wait): **HELD** (interleaving-dependent unless synchronized)

- **Result:** When `ActorA` and `ActorB` both enter `ExternalTrigger` before either handles the peer's `PeerQuery`, both send `PeerQuery` cleanly into the peer's non-full capacity-4 (or capacity-2) mailbox and then permanently deadlock awaiting `peer_reply_rx.await` inline before returning to `rx.recv().await`.
- **Proof of simultaneous trigger and real deadlock:**
  - In `test_inline_mutual_rpc_deadlocks` (capacity 4, 150 ms outer guard), both external `ExternalTrigger` sends complete in `0.005–0.041 ms` (median `0.006 ms`) *before* waiting. When the 150 ms guard fires (`151.36–151.81 ms`), per-actor progress counters prove `external_triggers_received == 1`, `peer_queries_sent == 1`, `peer_queries_handled == 0`, and `external_triggers_completed == 0` for both actors.
  - In `supp_case1_real_deadlock_multi_second_and_zero_progress`, the pair remains stuck for an additional 3.0 seconds (`3000.61–3001.94 ms`) with identical before/after progress counter snapshots (`loop_iterations == 1`, zero progress).
  - In `supp_case1_control_without_cycle_completes_promptly`, removing the cycle resolves immediately: one-directional trigger on the same cyclic pair takes `0.044–0.591 ms` (median `0.161 ms`), and simultaneous triggers on the acyclic control pair (removing only the `B -> A` edge while awaiting the identical `await_both_rpc_replies` completion condition and `Barrier::new(2)`) take `0.046–0.407 ms` (median `0.099 ms`).
  - Also verified at capacity `2` in `supp_capacity_2_matches_hypothesis` (deadlocks identically with `peer_queries_sent == 1, peer_queries_handled == 0`).
- **Does Case 1 depend on timing/interleaving, and why?**
  - **Yes — Case 1 depends on interleaving when not synchronized inside `ExternalTrigger`.** Deadlock occurs if and only if both actors dequeue their own `ExternalTrigger` before either dequeues the peer's `PeerQuery`. If `ActorA` wakes first, sends `PeerQuery` into `ActorB`'s FIFO mailbox *before* `ActorB`'s `ExternalTrigger` is enqueued (or finishes its round-trip before `ActorB` dequeues `ExternalTrigger`), `ActorB` handles `ActorA`'s `PeerQuery` first, `ActorA` returns to `rx.recv()`, and then `ActorB`'s `ExternalTrigger` succeeds cleanly.
  - Empirical evidence from `supp_case1_timing_interleaving_sensitivity` (50 runs × 20 trials = **1,000** un-barriered concurrent dispatches using only an external pre-dispatch `Barrier::new(2)`): **616 / 1,000 (61.6%) deadlocked** and **384 / 1,000 (38.4%) succeeded without deadlock**. Using an internal `Barrier::new(2)` in `test_inline_mutual_rpc_deadlocks` deterministically selects the fatal interleaving on 100% of runs.

### Hypothesis 2 — Deadlock Case 2 (Bounded Backpressure Send Cycle): **HELD**

- **Result:** With zero `oneshot` channels anywhere in `naive_bounded_send_cycle`, sending `ForwardBatch(4)` simultaneously to `ActorA` and `ActorB` on capacity-1 mailboxes (and capacity-2 mailboxes in `supp_capacity_2_matches_hypothesis`) permanently deadlocks both actors inside `peer_tx.send(...).await`.
- **Interleaving property:** Once both actors concurrently enter `ForwardBatch(N)` with mailbox capacity `C < N`, deadlock is **mathematically guaranteed on every interleaving**: neither actor returns to `rx.recv().await` until it sends `N` items, each peer's mailbox accepts at most `C` items, and both actors inevitably block on item `C + 1`. (If one actor completes its entire `ForwardBatch(N)` before the second `ForwardBatch(N)` is even sent, no overlap occurs.)
- **Proof of real deadlock and controls:**
  - In `test_bounded_forward_cycle_deadlocks` (capacity 1, 150 ms guard), both external `ForwardBatch(4)` sends finish immediately (`external_sends_completed = true`), so the test's own send is never what blocked. When the 150 ms guard fires (`151.36–151.71 ms`), both actors show `batches_started == 1`, `items_sent == 1`, `items_send_attempted == 2`, `items_received == 0`, `batches_completed == 0`.
  - In `supp_case2_real_deadlock_multi_second_and_zero_progress`, both actors remain stuck for 3.0 additional seconds (`3000.64–3001.63 ms`) with identical before/after snapshots (`loop_iterations == 1`, zero progress).
  - In `supp_case2_control_without_cycle_completes_promptly`, widening the mailbox from capacity `1` to `4` (keeping the identical simultaneous `ForwardBatch(4)`, `Barrier::new(2)`, and `await_forward_cycle_completion` condition) completes in `0.048–0.444 ms` (median `0.174 ms`) with all 8 forwarded items received. Keeping capacity `1` with one-directional traffic (`ActorA -> ActorB` only) completes in `0.088–0.296 ms` (median `0.170 ms`).
  - At capacity `2` (`supp_capacity_2_matches_hypothesis`), each actor sends `2` items and blocks on item `#3` (`items_sent == 2, items_send_attempted == 3, items_received == 0`).

### Hypothesis 3 — Prevention A (Bounded RPC Timeouts + `try_reserve` / Timed `reserve`): **HELD** (with operational nuances)

- **Mutual RPC cycle (required `test_timeout_and_try_reserve_recovers_cleanly`, capacity 4, 20 ms reserve / 40 ms reply):**
  - Resolves in **`41.24–41.75 ms`** (median `41.34 ms`, p95 `41.44 ms`) against the **120 ms** bound.
  - Immediate unidirectional recovery (`ActorA -> ActorB`) succeeds in **`0.09–0.33 ms`** (median `0.16 ms`, p95 `0.30 ms`) against the **30 ms** bound.
  - **Caller error distribution across 50 runs:**
    - `Caller A = Err(RpcError::Timeout)` | `Caller B = Ok(ActorB<-pong-from-ActorA)`: **41 / 50 (82%)**
    - `Caller A = Ok(ActorA<-pong-from-ActorB)` | `Caller B = Err(RpcError::Timeout)`: **3 / 50 (6%)**
    - `Caller A = Err(RpcError::Timeout)` | `Caller B = Err(RpcError::Timeout)`: **6 / 50 (12%)**
    - `RpcError::PeerOverloaded`: **0 / 50 (0%)** (expected: capacity 4 with 1 query each way never fills the mailbox).
    - **Why one caller frequently gets `Ok(...)`:** Both actors start their 40 ms timers right after the barrier. Whichever actor's timer fires first returns `Err(RpcError::Timeout)` to its caller, immediately returns to `rx.recv().await`, and answers its peer's waiting `PeerQuery` microseconds later — before the second actor's 40 ms timer expires. The cycle is still broken within ~41 ms, and stale replies from timed-out queries are cleanly ignored when `oneshot::Sender::send` sees the dropped receiver.
- **Saturated RPC mailbox (`supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated`, capacity 1):**
  - Proves `RpcError::PeerOverloaded` is reachable (not dead code) in `call_peer_with_budget` itself:
    - With `ReservePolicy::TryReserve`: `ActorA` surfaces `Err(RpcError::PeerOverloaded)` in `0.08–0.20 ms` (50/50 runs), unblocking `ActorB` (`Ok`), draining the pre-filled query, and recovering in `0.05–0.49 ms`.
    - With `ReservePolicy::TimedReserve(20ms)`: `ActorA` surfaces `Err(RpcError::PeerOverloaded)` in `21.21–21.49 ms` (50/50 runs), unblocking `ActorB` (`Ok`), and recovering in `0.10–0.35 ms`.
- **Bounded-forward cycle (`supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers`, capacity 1, `ForwardBatch(4)`):**
  - Applies Fix 1 to Case 2 in both modes:
    - **`try_reserve`**: Resolves the cycle in `0.07–0.17 ms` (median `0.11 ms`). In **50/50 runs**, both `ActorA` and `ActorB` forward item `0` (`forwarded = 1`) and shed items `1, 2, 3` with `RpcError::PeerOverloaded` (`(3, 3)` shed counts). Accepted items drain (`A: 1, B: 1`). **Important trade-off observed on unidirectional recovery:** because `try_reserve` does not wait even microseconds, a healthy unidirectional `ForwardBatch(4)` on capacity 1 still sheds 3 of 4 items (`forwarded = 1, shed = 3` in 50/50 runs) whenever the sender loops faster than the receiver wakes up.
    - **`timeout(20ms, reserve())`**: Resolves the cycle in `62.79–63.99 ms` (median `63.79 ms`, ~3 × 20 ms). Across 50 runs, shed counts `(A, B)` were `(3, 2)` in **39/50 runs** and `(2, 3)` in **11/50 runs** — whichever actor's 3rd 20 ms timer expires first exits `ForwardBatch(4)`, drains the peer's item `0`, and unblocks the peer's item `3`. Every accepted item drains (`A` receives `B.forwarded`, `B` receives `A.forwarded`). On subsequent unidirectional recovery, **all 4/4 items are forwarded with 0 shed in 50/50 runs** (`0.16–0.50 ms`, median `0.24 ms`).
  - **What happened to the shed items:** Every shed item failed permit acquisition with `RpcError::PeerOverloaded`, was never enqueued into the peer's mailbox, was recorded by sequence number and error in `BatchOutcome.shed`, and was dropped at the sender (explicit load-shedding; no silent hang).

### Hypothesis 4 — Prevention B (Non-Blocking `tokio::select!` + `JoinSet`): **HELD**

- **Result:** Multiplexing `rx.recv()` with `pending_rpcs.join_next()` inside `tokio::select!` (and spawning the outbound `peer.send(PeerQuery)` + `peer_reply_rx.await` into `JoinSet`) completely eliminates head-of-line mutual RPC deadlock without timeouts or dropped messages.
- **Measured timings (50/50 runs passed, 0 timeouts, 0 errors):**
  - `test_non_blocking_select_resolves_mutual_rpc_without_error` (capacity 4, synchronized with `Barrier::new(2)` inside `ExternalTrigger`): **`0.11–0.37 ms`** (median `0.22 ms`, p95 `0.31 ms`) against the **100 ms** bound.
  - `supp_fix2_select_under_capacity_1_and_burst` (capacity 1, simultaneous 4×2 burst = 8 mutual RPCs): **`0.21–0.38 ms`** (median `0.295 ms`, p95 `0.37 ms`) against the **100 ms** bound — all 8 callers receive `Ok(...)`.
- **Architectural caveat:** Offloading outbound sends into an unbounded `JoinSet` moves backpressure from the bounded `mpsc` mailbox into heap-allocated tasks. In production, cap `pending_rpcs.len()` (or pair Fix 2 with a permit/concurrency limit and outer timeout) so sustained peer slowness cannot grow in-flight tasks without bound.

---

## Stability & Timing Spread (50 Consecutive Runs)

Executed 50 consecutive runs of `cargo test -- --nocapture` on the 4-vCPU Linux KVM devbox (`Intel Xeon Platinum 8581C @ 2.10GHz`, `rustc 1.99.1`, `tokio 1.54.2`):

- **Pass rate:** **50 / 50 (100.0%)**, 0 failures, 13 tests per run (650 test executions total).
- **Total elapsed wall time (50 runs):** `160.56 s` (`3.18 s` median per full `cargo test` run, including two 3-second real-deadlock proofs running in parallel).

| Test / Metric | Bound / Guard | Min (ms) | Median (ms) | p95 (ms) | Max (ms) | Notes (Linux x86_64 KVM, 4 vCPUs) |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| Full `cargo test -- --nocapture` wall clock | — | 3178.60 | 3183.60 | 3189.57 | 4536.10 | Dominated by parallel 3 s deadlock proofs |
| `test_inline_mutual_rpc_deadlocks` (elapsed) | 150 ms guard | 151.36 | 151.51 | 151.76 | 151.81 | External sends: 0.005–0.041 ms |
| `test_bounded_forward_cycle_deadlocks` (elapsed) | 150 ms guard | 151.36 | 151.53 | 151.63 | 151.71 | External sends completed before wait |
| `test_timeout_and_try_reserve_recovers_cleanly` (cycle) | < 120 ms | 41.24 | 41.34 | 41.44 | 41.75 | 40 ms reply timeout; 78+ ms headroom |
| `test_timeout_and_try_reserve_recovers_cleanly` (recovery) | < 30 ms | 0.09 | 0.16 | 0.30 | 0.33 | 50/50 `Ok`; >90× headroom |
| `test_non_blocking_select_resolves_mutual_rpc_without_error` | < 100 ms | 0.11 | 0.22 | 0.31 | 0.37 | 50/50 both `Ok`; >270× headroom |
| `supp_case1_real_deadlock_multi_second_and_zero_progress` | 3000 ms hold | 3000.61 | 3000.77 | 3001.79 | 3001.94 | Zero counter change across 3 s |
| `supp_case1_control` (one-directional) | < 150 ms | 0.044 | 0.161 | 0.470 | 0.591 | Cyclic topology, single direction |
| `supp_case1_control` (acyclic both replies) | < 150 ms | 0.046 | 0.099 | 0.271 | 0.407 | Identical `tokio::join!` completion wait |
| `supp_case1_timing_interleaving_sensitivity` (20 trials) | 30 ms/trial | 161.19 | 382.85 | 506.93 | 538.57 | 616/1000 deadlocked, 384/1000 succeeded |
| `supp_case2_real_deadlock_multi_second_and_zero_progress` | 3000 ms hold | 3000.64 | 3001.49 | 3001.62 | 3001.63 | Zero counter change across 3 s |
| `supp_case2_control` (capacity 4, both actors) | < 150 ms | 0.048 | 0.174 | 0.289 | 0.444 | Identical `watch` completion wait |
| `supp_case2_control` (capacity 1, one-directional) | < 150 ms | 0.088 | 0.170 | 0.269 | 0.296 | No reverse cycle |
| `supp_capacity_2_matches_hypothesis` | 150 ms guard | 150.69 | 151.68 | 151.94 | 152.06 | Case 1 & Case 2 cap-2 guards run concurrently |
| `supp_fix1_bounded_forward` (`try_reserve` cycle) | < 120 ms | 0.07 | 0.11 | 0.15 | 0.17 | `(3,3)` shed in 50/50 runs |
| `supp_fix1_bounded_forward` (`try_reserve` recovery) | < 100 ms | 0.06 | 0.08 | 0.10 | 0.22 | Sheds 3/4 on cap-1 burst (`forwarded=1`) |
| `supp_fix1_bounded_forward` (`timed_reserve_20ms` cycle) | < 200 ms | 62.79 | 63.79 | 63.96 | 63.99 | `(3,2)` in 39/50, `(2,3)` in 11/50 |
| `supp_fix1_bounded_forward` (`timed_reserve_20ms` recovery) | < 100 ms | 0.16 | 0.24 | 0.42 | 0.50 | `4/4` forwarded, `0` shed in 50/50 runs |
| `supp_fix1_rpc_saturated` (`try_reserve` / recovery) | < 120 / 30 ms | 0.08 / 0.05 | 0.11 / 0.06 | 0.16 / 0.14 | 0.20 / 0.49 | `ActorA = PeerOverloaded` in 50/50 |
| `supp_fix1_rpc_saturated` (`timed_reserve_20ms` / recovery) | < 120 / 30 ms | 21.21 / 0.10 | 21.30 / 0.145 | 21.42 / 0.32 | 21.49 / 0.35 | `ActorA = PeerOverloaded` in 50/50 |
| `supp_fix2_select_under_capacity_1_and_burst` | < 100 ms | 0.21 | 0.295 | 0.37 | 0.38 | 8/8 `Ok` on capacity-1 channels |

---

## Representative Verbatim Test Output (`cargo test -- --nocapture`)

Measured on `Linux 6.18.65 x86_64` KVM devbox (`Intel Xeon Platinum 8581C`, 4 vCPUs, `rustc 1.99.1`, `tokio 1.54.2`, Run 1 of 50):

```text
running 13 tests
[supp_case1_control_without_cycle_completes_promptly] one_directional_elapsed=0.044ms | acyclic_both_replies_elapsed=0.149ms
test supp_case1_control_without_cycle_completes_promptly ... ok
[supp_case2_control_without_cycle_completes_promptly] cap4_both_elapsed=0.213ms | cap1_one_dir_elapsed=0.172ms
test supp_case2_control_without_cycle_completes_promptly ... ok
[supp_capacity_2_matches_hypothesis] elapsed=151.65ms | cap2_case1=(RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0 }, RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0 }) | cap2_case2=(ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 3, items_sent: 2, items_shed: 0, items_received: 0, batches_completed: 0 }, ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 3, items_sent: 2, items_shed: 0, items_received: 0, batches_completed: 0 })
test supp_capacity_2_matches_hypothesis ... ok
[supp_fix1_bounded_forward_cycle:try_reserve] cycle_elapsed=0.11ms | A(forwarded=1, shed=[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)]) | B(forwarded=1, shed=[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)]) | drained=(A:1, B:1) | recovery_elapsed=0.10ms | recovery(forwarded=1, shed=[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)], B_total_received=2)
[supp_fix1_bounded_forward_cycle:timed_reserve_20ms] cycle_elapsed=63.96ms | A(forwarded=2, shed=[(1, PeerOverloaded), (2, PeerOverloaded)]) | B(forwarded=1, shed=[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)]) | drained=(A:1, B:2) | recovery_elapsed=0.24ms | recovery(forwarded=4, shed=[], B_total_received=6)
test supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers ... ok
[supp_fix1_rpc_saturated:try_reserve] elapsed=0.11ms | caller_a=Err(RpcError::PeerOverloaded) | caller_b=Ok(ActorB<-pong-from-ActorA) | filler=pong-from-ActorB | recovery_elapsed=0.05ms | recovery=Ok(ActorA<-pong-from-ActorB)
[supp_fix1_rpc_saturated:timed_reserve_20ms] elapsed=21.27ms | caller_a=Err(RpcError::PeerOverloaded) | caller_b=Ok(ActorB<-pong-from-ActorA) | filler=pong-from-ActorB | recovery_elapsed=0.13ms | recovery=Ok(ActorA<-pong-from-ActorB)
test supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated ... ok
[supp_fix2_select_under_capacity_1_and_burst] elapsed=0.32ms (bound=100ms, cap=1, burst=4x2) | ActorA=RpcSnapshot { loop_iterations: 12, external_triggers_received: 4, peer_queries_sent: 4, peer_queries_handled: 4, external_triggers_completed: 4 } | ActorB=RpcSnapshot { loop_iterations: 12, external_triggers_received: 4, peer_queries_sent: 4, peer_queries_handled: 4, external_triggers_completed: 4 }
test supp_fix2_select_under_capacity_1_and_burst ... ok
[supp_case1_timing_interleaving_sensitivity] trials=20 | deadlocked=10 | succeeded_without_deadlock=10 | total_elapsed=318.95ms
test supp_case1_timing_interleaving_sensitivity ... ok
[test_bounded_forward_cycle_deadlocks] elapsed=151.54ms (guard=150ms, external_sends_completed=true) | awaiting: ActorA & ActorB to each complete ForwardBatch(4) and receive 4 ForwardedItems (via watch::Receiver::wait_for, zero oneshots) | ActorA=ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, batches_completed: 0 } | ActorB=ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, batches_completed: 0 }
test test_bounded_forward_cycle_deadlocks ... ok
[test_non_blocking_select_resolves_mutual_rpc_without_error] elapsed=0.29ms (bound=100ms) | caller_a=Ok(ActorA<-pong-from-ActorB) | caller_b=Ok(ActorB<-pong-from-ActorA) | ActorA=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 1, external_triggers_completed: 1 } | ActorB=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 1, external_triggers_completed: 1 }
test test_non_blocking_select_resolves_mutual_rpc_without_error ... ok
[test_timeout_and_try_reserve_recovers_cleanly] cycle_elapsed=41.37ms (bound=120ms) | caller_a=Err(RpcError::Timeout) | caller_b=Ok(ActorB<-pong-from-ActorA) | recovery_elapsed=0.18ms (bound=30ms) | recovery=Ok(ActorA<-pong-from-ActorB) | ActorA=RpcSnapshot { loop_iterations: 3, external_triggers_received: 2, peer_queries_sent: 2, peer_queries_handled: 1, external_triggers_completed: 2 } | ActorB=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 2, external_triggers_completed: 1 }
test test_timeout_and_try_reserve_recovers_cleanly ... ok
[test_inline_mutual_rpc_deadlocks] elapsed=151.38ms (guard=150ms, external_sends=0.007ms) | awaiting: both external caller oneshot::Receiver replies (reply_a_rx, reply_b_rx) via tokio::join! | ActorA=RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0 } | ActorB=RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0 }
test test_inline_mutual_rpc_deadlocks ... ok
[supp_case1_real_deadlock_multi_second_and_zero_progress] hold_elapsed=3001.54ms | awaiting: both caller oneshot::Receiver replies (reply_a_rx, reply_b_rx) | before=(RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0 }, RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0 }) | after=(RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0 }, RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0 })
test supp_case1_real_deadlock_multi_second_and_zero_progress ... ok
[supp_case2_real_deadlock_multi_second_and_zero_progress] hold_elapsed=3001.49ms | awaiting: ActorA & ActorB to each complete ForwardBatch(4) and receive 4 ForwardedItems | before=(ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, batches_completed: 0 }, ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, batches_completed: 0 }) | after=(ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, batches_completed: 0 }, ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, batches_completed: 0 })
test supp_case2_real_deadlock_multi_second_and_zero_progress ... ok

test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.11s
```

---

## Deviations, Reversible Assumptions, and Design Notes

1. **Standalone crate isolation:** Per the builder brief, this prototype lives in its own `[workspace]` crate at `prototypes/c9_cyclic_rpc_deadlock/` with its own `Cargo.toml`, `Cargo.lock`, and `.gitignore`, modifying nothing outside this directory.
2. **Zero extra dependencies (`JoinSet` instead of `FuturesUnordered`):** Used `tokio::task::JoinSet` with only `tokio` (`rt-multi-thread`, `macros`, `sync`, `time`), matching the prompt's zero-extra-dependency option.
3. **Capacity discrepancy (`2` vs `4` and `1`):** The Hypothesis section cites capacity `2`, while the Implementation Requirements specify capacity `4` for Case 1 / Fix 1 / Fix 2 and capacity `1` for Case 2. The four required tests follow the exact requirements (`4` and `1`), and `supp_capacity_2_matches_hypothesis` additionally verifies both deadlock cases at capacity `2`.
4. **Fix 1 cyclic burst assertion (`>= 1` caller errors vs both callers error):** In `test_timeout_and_try_reserve_recovers_cleanly`, we assert that *at least one* caller observes `Err(RpcError::Timeout | RpcError::PeerOverloaded)` and neither observes `Err(RpcError::PeerClosed)`. Requiring *both* callers to error would fail ~88% of the time (44/50 runs here) because the first actor whose 40 ms timer fires immediately returns to `rx.recv()` and answers its peer's waiting `PeerQuery` before the peer's 40 ms timer fires.
5. **Explicit task abort on teardown (`ActorPair::shutdown` + `Drop`):** Dropping external `mpsc::Sender` handles does not close cyclic actor mailboxes because `ActorA` holds `tx_b` and `ActorB` holds `tx_a`, and deadlocked actors never return to `rx.recv()`. `ActorPair` aborts both `JoinHandle`s in `Drop` and awaits their termination in `shutdown()`.
6. **Zero-`oneshot` completion tracking for Case 2:** `naive_bounded_send_cycle` tracks progress via lock-free atomics plus `tokio::sync::watch::Sender<ForwardSnapshot>`, so Reproducer 2 contains zero `oneshot` channels anywhere while still giving tests a real completion condition (`await_forward_cycle_completion`) shared identically with the capacity-4 control.
7. **Prompt mentions "three prevention patterns" in title/context, defines two (`Fix 1` and `Fix 2`):** The prompt title/context refers to "three prevention patterns" while the Hypothesis and Implementation Requirements specify two fixes (`Fix 1: timeout_and_try_reserve_rpc` and `Fix 2: non_blocking_select_rpc`), with the Architectural Takeaway mentioning a third conceptual option ("split asynchronous request/response messages"). We implemented both specified fixes plus both `try_reserve` and timed `reserve` variants of Fix 1 across RPC and fire-and-forget cycles.

---

## What Could Not Be Tested Here

- **macOS Apple-silicon scheduler and timer coalescing:** All 50 runs were executed on a 4-vCPU x86_64 Linux KVM virtual machine. While all timing bounds have large headroom (41.8 ms max vs 120 ms; 0.33 ms max vs 30 ms; 0.37 ms max vs 100 ms) and all assertions avoid OS-specific features (`tokio_unstable`, `/proc`, task dumps), busy Apple-silicon macOS behavior must be verified directly on the manager's machine.
- **Sustained overload / memory growth of unbounded `JoinSet`:** `non_blocking_select_rpc` proves correctness under simultaneous mutual RPCs and small capacity-1 bursts, not long-running memory ceilings under unbounded arrival rates.
