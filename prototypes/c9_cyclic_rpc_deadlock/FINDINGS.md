# Prototype c9 Findings: Cyclic Bounded-Mailbox Actor Deadlocks & Prevention in Tokio

## Measurement Environment & Toolchain (Remote Builder Machine)

All measured timings and stability counts in this document were recorded on the remote builder machine (kept separate from any local manager measurements added later):

- **Host:** Remote Linux KVM virtual machine (`devbox`)
- **OS / Kernel:** `Linux 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64 GNU/Linux`
- **CPU:** `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz`, 4 cores (1 thread/core, 4 vCPUs online)
- **`rustc --version`:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`
- **`cargo --version`:** `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Resolved `tokio` version:** `tokio v1.54.2` (`features = ["rt-multi-thread", "macros", "sync", "time"]`; zero extra direct dependencies)
- **Tested commit:** `1d1f02d` (50 consecutive `cargo test --locked -- --nocapture` runs)
- **Product-rule notes:** Zero `unsafe` code was used anywhere in this prototype. The standalone crate does not inherit the root workspace's `clippy.toml` limits (maximum 5 function arguments and block-nesting depth) or dependency-note requirements, and integration tests use `.unwrap()` / `.expect()`.

---

## Hypothesis Verdicts

### Hypothesis 1 — Deadlock Case 1 (Mutual Synchronous RPC Wait): **HELD** (interleaving-dependent unless synchronized)

- **Result:** When `ActorA` and `ActorB` both enter `ExternalTrigger` before either handles the peer's `PeerQuery`, both send `PeerQuery` cleanly into the peer's non-full capacity-4 (or capacity-2) mailbox and then permanently deadlock awaiting `peer_reply_rx.await` inline before returning to `rx.recv().await`.
- **Proof of simultaneous trigger and real deadlock (Linux KVM, 4 vCPUs):**
  - In `test_inline_mutual_rpc_deadlocks` (capacity 4, 150 ms outer guard wrapping both external sends and the reply wait), both external `ExternalTrigger` sends complete in `0.007–0.030 ms` (median `0.009 ms`, `external_sends_completed == true`) before the wait. When the 150 ms guard fires (`151.28–151.75 ms`), per-actor progress counters prove `external_triggers_received == 1`, `peer_queries_sent == 1`, `peer_queries_handled == 0`, and `external_triggers_completed == 0` for both actors.
  - In `supp_case1_real_deadlock_multi_second_and_zero_progress`, the pair remains stuck for an additional 3.0 seconds (`3000.58–3001.94 ms`) with identical before/after progress counter snapshots (`loop_iterations == 1`, zero progress).
  - In `supp_case1_control_without_cycle_completes_promptly`, removing the cycle resolves immediately: one-directional trigger on the same cyclic pair takes `0.045–0.538 ms` (median `0.171 ms`), and simultaneous triggers on the acyclic control pair (removing only the `B -> A` edge while awaiting the identical `await_both_rpc_replies` completion condition and `Barrier::new(2)`) take `0.042–0.405 ms` (median `0.106 ms`).
  - Also verified at capacity `2` in `supp_capacity_2_matches_hypothesis` (deadlocks identically with `peer_queries_sent == 1, peer_queries_handled == 0`).
- **Does Case 1 depend on timing/interleaving, and why?**
  - **Yes — Case 1 depends on interleaving when not synchronized inside `ExternalTrigger`.** Deadlock occurs if and only if both actors dequeue their own `ExternalTrigger` before either dequeues the peer's `PeerQuery`. If `ActorA` wakes first and enqueues `PeerQuery` into `ActorB`'s FIFO mailbox before `ActorB`'s `ExternalTrigger` (or finishes before `ActorB` dequeues `ExternalTrigger`), `ActorB` answers `ActorA`'s `PeerQuery` first, `ActorA` returns to `rx.recv()`, and then `ActorB`'s `ExternalTrigger` succeeds cleanly.
  - Deterministic proof of a non-deadlocking schedule on the naive cyclic pair: `supp_case1_sequential_schedule_succeeds_deterministically` triggers `ActorA`, awaits its `Ok` reply, then triggers `ActorB` and awaits its `Ok` reply — both succeed in `0.096–0.597 ms` (median `0.271 ms`) in 50/50 runs.
  - Empirical sensitivity measurement (note: `supp_case1_timing_interleaving_sensitivity` is a measurement that passes with any split, not a deadlock-rate proof): across 50 runs × 20 trials = **1,000** un-barriered concurrent dispatches on this 4-vCPU Linux KVM machine, **746 / 1,000 (74.6%) deadlocked** and **254 / 1,000 (25.4%) succeeded without deadlock**. Using an internal `Barrier::new(2)` in `test_inline_mutual_rpc_deadlocks` deterministically selects the fatal interleaving on 100% of runs.

### Hypothesis 2 — Deadlock Case 2 (Bounded Backpressure Send Cycle): **HELD**

- **Result:** With zero `oneshot` channels anywhere in `naive_bounded_send_cycle`, sending `ForwardBatch(4)` simultaneously to `ActorA` and `ActorB` on capacity-1 mailboxes (and capacity-2 mailboxes in `supp_capacity_2_matches_hypothesis`) permanently deadlocks both actors inside `peer_tx.send(...).await`.
- **Interleaving property & external-traffic variant (Linux KVM, 4 vCPUs):**
  - Once both actors concurrently enter `ForwardBatch(N)` with mailbox capacity `C < N`, deadlock is mathematically guaranteed on every interleaving (neither actor returns to `rx.recv().await` until it sends `N` items, each peer's mailbox accepts at most `C` items, and both actors block on item `C + 1`).
  - Without an internal barrier, `supp_case2_timing_interleaving_sensitivity` (an empirical measurement that passes with any split, paired with a deterministic sequential schedule completing in `0.218–0.575 ms`) recorded **871 / 1,000 (87.1%) deadlocked** and **129 / 1,000 (12.9%) succeeded** across 1,000 un-barriered concurrent dispatches on this Linux KVM machine.
  - Independent external traffic variant (`supp_case2_external_traffic_fills_mailboxes_deadlocks`): directly modelling Hypothesis 2's wording, two independent `ExternalNoop` messages fill each capacity-2 mailbox while both actors attempt just `ForwardBatch(1)` (only 1 item each way, which could never fill capacity-2 mailboxes by themselves). Both actors block immediately on item #1 (`items_sent == 0, items_send_attempted == 1, external_noops_received == 0`), hitting the 150 ms guard (`151.23–151.47 ms`), whereas the control without external traffic completes in `0.068–0.250 ms` (median `0.153 ms`).
- **Proof of real deadlock and controls (Linux KVM, 4 vCPUs):**
  - In `test_bounded_forward_cycle_deadlocks` (capacity 1, 150 ms guard), both external `ForwardBatch(4)` sends finish immediately (`external_sends_completed = true`). When the 150 ms guard fires (`151.30–151.70 ms`), both actors show `batches_started == 1`, `items_sent == 1`, `items_send_attempted == 2`, `items_received == 0`, `batches_completed == 0`.
  - In `supp_case2_real_deadlock_multi_second_and_zero_progress`, both actors remain stuck for 3.0 additional seconds (`3000.75–3001.89 ms`) with identical before/after snapshots (`loop_iterations == 1`, zero progress).
  - In `supp_case2_control_without_cycle_completes_promptly`, widening capacity from `1` to `4` (keeping the identical simultaneous `ForwardBatch(4)`, `Barrier::new(2)`, and `await_forward_cycle_completion` condition) completes in `0.069–0.404 ms` (median `0.158 ms`). Keeping capacity `1` with one-directional traffic (`ActorA -> ActorB` only) completes in `0.071–0.284 ms` (median `0.174 ms`).
  - At capacity `2` (`supp_capacity_2_matches_hypothesis`), each actor sends `2` items and blocks on item `#3` (`items_sent == 2, items_send_attempted == 3, items_received == 0`).

### Hypothesis 3 — Prevention A (Bounded RPC Timeouts + `try_reserve` / Timed `reserve`): **HELD** (with operational costs)

- **Mutual RPC cycle (required `test_timeout_and_try_reserve_recovers_cleanly`, capacity 4, 20 ms reserve / 40 ms reply, Linux KVM 4 vCPUs):**
  - Resolves in **`41.25–41.46 ms`** (median `41.35 ms`, p95 `41.43 ms`) — asserted `>= 40 ms` (proving the 40 ms reply timeout, not scheduling luck, broke the cycle) and `< 120 ms` (78+ ms headroom). Both actors are verified to have sent their `PeerQuery` (`cycle_snap.peer_queries_sent == 1` on both) before the cycle resolved.
  - Immediate unidirectional recovery (`ActorA -> ActorB`) succeeds in **`0.08–0.27 ms`** (median `0.16 ms`, p95 `0.25 ms`) against the **30 ms** bound.
  - **Caller error distribution across 50 runs (Linux KVM, 4 vCPUs):**
    - `Caller A = Err(RpcError::Timeout)` | `Caller B = Ok(ActorB<-pong-from-ActorA)`: **37 / 50 (74%)**
    - `Caller A = Ok(ActorA<-pong-from-ActorB)` | `Caller B = Err(RpcError::Timeout)`: **8 / 50 (16%)**
    - `Caller A = Err(RpcError::Timeout)` | `Caller B = Err(RpcError::Timeout)`: **5 / 50 (10%)**
    - Both `Ok`: **0 / 50 (0%)** (explicitly asserted impossible).
    - `RpcError::PeerOverloaded`: **0 / 50 (0%)** (capacity 4 with 1 query each way never fills the mailbox).
  - **Deterministic timeout-winner proof (`supp_fix1_unequal_reply_timeouts_deterministic_winner`):** With `ActorA = 40 ms` and `ActorB = 80 ms`, `ActorA` timed out (`Err(RpcError::Timeout)`) and immediately returned to `rx.recv()` to answer `ActorB` (`Ok("ActorB<-pong-from-ActorA#2")`) in **`41.23–41.47 ms`** on **50 / 50 (100%)** runs, confirming that which caller fails is determined by which timer expires first.
- **Saturated RPC mailbox (`supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated`, capacity 1, Linux KVM 4 vCPUs):**
  - Uses asymmetric reply timeouts (`ActorB` = `1000 ms` vs `ActorA` reserve = `TryReserve` / `20 ms`) to remove the 20 ms vs 40 ms scheduling race while resolving as soon as `ActorA` sheds and answers `ActorB`:
    - `ReservePolicy::TryReserve`: `ActorA = Err(RpcError::PeerOverloaded)` in `0.06–0.16 ms` (50/50), unblocking `ActorB` (`Ok`) and recovering in `0.05–0.12 ms`.
    - `ReservePolicy::TimedReserve(20ms)`: `ActorA = Err(RpcError::PeerOverloaded)` in `21.13–24.31 ms` (50/50), unblocking `ActorB` (`Ok`) and recovering in `0.08–0.32 ms`.
- **Bounded-forward cycle (`supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers`, capacity 1, `ForwardBatch(4)`, Linux KVM 4 vCPUs):**
  - Asserts exact sequence-number partitioning (`forwarded_seqs ∪ shed_seqs == {0, 1, 2, 3}`) and exact FIFO delivery (`stats_b.received_seqs() == out_a.forwarded_seqs`, `stats_a.received_seqs() == out_b.forwarded_seqs`, plus exact combined recovery log):
    - **`try_reserve`**: Cycle resolves in `0.06–0.20 ms`. In **50/50 runs**, both actors forward `[0]` and shed `[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)]`; exact delivered sequences are `A: [0], B: [0]`. On unidirectional recovery at capacity 1, `try_reserve` still sheds 3 of 4 items (`forwarded=[0]`, `shed=[1, 2, 3]`) in **50/50 runs** (`0.05–0.22 ms`).
    - **`timeout(20ms, reserve())`**: Cycle resolves in `62.74–64.02 ms` (~3 × 20 ms). Across 50 runs, shed counts `(A, B)` were `(3, 2)` in **34/50**, `(2, 3)` in **15/50**, and `(3, 3)` in **1/50** (when one actor finishes its 3rd 20 ms timeout first and drains item `[0]`, the peer's item `[3]` succeeds, delivering `[0, 3]`). On unidirectional recovery at capacity 1, **all 4/4 items `[0, 1, 2, 3]` are delivered with 0 shed in 50/50 runs** (`0.15–0.43 ms`).
  - **Fate of shed items:** Every shed item failed permit acquisition with `RpcError::PeerOverloaded`, was never enqueued into the peer's mailbox, was recorded by sequence number and error in `BatchOutcome.shed`, and was dropped at the sender.

### Hypothesis 4 — Prevention B (Non-Blocking `tokio::select!` + `JoinSet`): **HELD** (with backpressure trade-off)

- **Result:** Multiplexing `rx.recv()` with `pending_rpcs.join_next()` inside `tokio::select!` eliminates mutual-RPC head-of-line deadlock without timeouts or dropped messages.
- **What the overlap gate proves in `test_non_blocking_select_resolves_mutual_rpc_without_error` (Linux KVM, 4 vCPUs):**
  - A test-controlled `ReleaseGate` (`watch::channel(false)`) sits inside each spawned outbound RPC task *after* `peer.send(PeerQuery)` + `record_peer_query_sent()` and *before* `peer_reply_rx.await` completes into `pending_rpcs.join_next()`. The actor's main `select!` loop (`rx.recv()` and `PeerQuery` handling) never waits on this gate.
  - While the gate is held, the test observes and asserts `peer_queries_sent == 1`, `external_triggers_completed == 0`, and `in_flight_current == 1` on **both** actors simultaneously — proving both spawned outbound RPC tasks were polled, both sent `PeerQuery`, and both remained in flight concurrently before either external caller received its reply.
  - After releasing the gate, both callers receive correlated `Ok` replies (`ActorA<-pong-from-ActorB#1`, `ActorB<-pong-from-ActorA#2`) in **`0.14–0.44 ms`** (median `0.30 ms`, p95 `0.40 ms`) against the **100 ms** bound (50/50 runs).
- **Capacity-1 correlated burst (`supp_fix2_select_under_capacity_1_and_burst`, Linux KVM, 4 vCPUs):**
  - 4 uniquely identified requests per actor (`101..=104` on A, `201..=204` on B) on capacity-1 mailboxes all return their exact correlated replies with verified per-actor counters (`external_triggers_received == 4`, `peer_queries_sent == 4`, `peer_queries_handled == 4`, `external_triggers_completed == 4`, `in_flight_current == 0`) in **`0.23–0.49 ms`** (median `0.355 ms`).
- **Backpressure cost & bounded variants (`supp_fix2_unbounded_vs_bounded_backpressure`, N = 1,000, capacity 1, Linux KVM 4 vCPUs):**
  - **Unbounded `JoinSet`:** With `ActorB` stalled, `ActorA` accepts all **1,000** triggers despite capacity-1 mailboxes (`in_flight_high_water == 1,000`, `external_triggers_completed == 0`), proving unbounded Fix 2 completely defeats mailbox backpressure. After unstalling `ActorB`, all 1,000 correlated replies drain in `42.82–67.09 ms` (median `48.405 ms`).
  - **Bounded `RejectAtCap(4)`:** Keeps `rx.recv()` active and rejects triggers above cap with `RpcError::PeerOverloaded`. Under 1,000 triggers with `ActorB` stalled, `in_flight_high_water == 4`, 4 succeed `Ok`, 996 return `Err(RpcError::PeerOverloaded)` (`16.14–25.26 ms`). Does **not** bring deadlock back: even at `RejectAtCap(1)` on capacity-1 channels, simultaneous mutual RPCs both return `Ok` in `0.15–0.32 ms`.
  - **Bounded `PauseRecvAtCap(1)`:** Disables `rx.recv()` in `tokio::select!` when `pending_rpcs.len() >= cap`. Restores mailbox backpressure **but brings the Case 1 deadlock right back**: simultaneous mutual triggers hit the 150 ms guard (`150.43–151.72 ms`) with `peer_queries_sent == 1, peer_queries_handled == 0` on both actors.

### Prevention Pattern C — Split Asynchronous Request/Response Messages (`split_async_rpc`): **HELD for Case 1; REINTRODUCES Case 2 under capacity-1 bursts**

- **Capacity-4 mutual RPC (`supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4`, Linux KVM 4 vCPUs):**
  - Uses `SplitMsg::PeerQuery { corr_id, req_id }`, `SplitMsg::PeerReply { corr_id, payload }`, and an actor-local `HashMap<u64, oneshot::Sender<...>>` with `SendPolicy::InlineSend` (zero inline `oneshot` waits, zero `JoinSet`).
  - Gated with `entry_barrier(2)` plus a 3-party `post_query_send_barrier` (never on the `PeerQuery` path): while the test holds the 3rd slot, it observes and asserts `peer_queries_sent == 1`, `peer_queries_handled == 0`, `external_triggers_completed == 0`, and `in_flight_current == 1` on both actors simultaneously. Releasing the barrier delivers correlated `Ok` replies (`#11`, `#22`) in **`0.16–0.33 ms`** (median `0.22 ms`, 50/50 runs).
- **Capacity-1 burst from both sides (`supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations`, Linux KVM 4 vCPUs):**
  - **`SendPolicy::InlineSend` DEADLOCKS:** Because both `PeerQuery` and `PeerReply` travel through bounded mailboxes via `peer_tx.send(...).await` inside the actor loop, a capacity-1 burst fills both mailboxes and brings back the Case 2 backpressure deadlock (`151.15–152.02 ms`, `peer_queries_sent == 0` on both actors, 50/50 runs).
  - **`SendPolicy::TrySend` breaks the deadlock (`0.02–0.20 ms` to keep both actors live) at two costs:**
    1. Outbound `PeerQuery` sheds immediately with `Err(RpcError::PeerOverloaded)` on full capacity-1 mailboxes.
    2. Outbound `PeerReply` into a full peer mailbox is dropped (`replies_shed == 1`, proven deterministically in Part 2b and also observed live in Part 2a when the first actor drains `trig2` and lets the second actor's `PeerQuery` through), leaving the requester's `pending` map entry orphaned until a timeout/reaper sweeps it.
  - **`SendPolicy::OffloadSend` resolves the capacity-1 4×2 simultaneous burst cleanly (`0.34–0.97 ms`, median `0.47 ms`, 8/8 correlated `Ok`, 50/50 runs):** handing `peer_tx.send(...).await` to a `JoinSet<()>` removes the Case 2 backpressure cycle at the cost of reintroducing spawned send tasks and heap buffering (the same unbounded-task caveat as Fix 2 unless capped).

---

## What Each Fix Costs

| Pattern | Cost / Trade-Off | Evidence |
| --- | --- | --- |
| **Fix 1** (`timeout_and_try_reserve_rpc`) | Stale `PeerQuery` messages remain in the peer's mailbox and are still executed after the caller timed out (wasted CPU, and duplicate/unwanted side effects if the query is not idempotent). | `test_timeout_and_try_reserve_recovers_cleanly` (`peer_queries_handled` counts stale queries drained after timeout) |
| **Fix 1** (`timeout_and_try_reserve_rpc`) | In a symmetric cycle, Fix 1 fails one or both callers on every cycle (50/50 runs) and adds the full reply timeout (`41.25–41.46 ms`) as tail latency. | `test_timeout_and_try_reserve_recovers_cleanly` |
| **Fix 1** (`TimedReserve` on `ForwardBatch`) | Stalls the actor's main loop for one full reserve budget per shed item (`~3 × 20 ms = 62.74–64.02 ms` for 3 shed items), so loop stall latency grows linearly with batch size. | `supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers` |
| **Fix 1** (`TryReserve` on `ForwardBatch`) | Sheds items even on a healthy one-directional burst when the sender outruns the receiver on a small mailbox (`forwarded=[0], shed=[1, 2, 3]` in 50/50 recovery runs at capacity 1). | `supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers` |
| **Fix 2** (`non_blocking_select_rpc`, unbounded) | Completely defeats bounded-mailbox backpressure under a stalled peer: accepts 1,000 triggers into heap-allocated `JoinSet` tasks even at mailbox capacity 1 (`in_flight_high_water == 1,000`). | `supp_fix2_unbounded_vs_bounded_backpressure` |
| **Fix 2** (`non_blocking_select_rpc`, bounded) | Bounding by pausing `rx.recv()` (`PauseRecvAtCap`) brings the Case 1 deadlock back; bounding by rejecting (`RejectAtCap`) stays deadlock-free but reintroduces load-shedding (`PeerOverloaded`). | `supp_fix2_unbounded_vs_bounded_backpressure` |
| **Fix 2** (`non_blocking_select_rpc`) | Spawned `JoinSet` futures must be `'static` (owned data only): the handler can no longer borrow `&mut ActorState` across the peer RPC `.await`. | Structural Rust/Tokio requirement of `JoinSet::spawn` *(compile-time property; not a runtime test)* |
| **Fix 2** (`non_blocking_select_rpc`) | Replies complete out of order relative to arrival order because `JoinSet::join_next()` yields whichever task finishes first. | Correlation by `req_id` verified in `supp_fix2_select_under_capacity_1_and_burst`; out-of-order completion itself is *(untested)* |
| **Fix 2** (`non_blocking_select_rpc`) | A panicking RPC task in `JoinSet` causes `if let Ok((caller_reply, result)) = joined` (`src/non_blocking_select_rpc.rs`) to drop `caller_reply` silently, so the caller observes `oneshot::RecvError` rather than a typed `RpcError`. | *(untested; directly visible in `src/non_blocking_select_rpc.rs`)* |
| **Fix 3** (`split_async_rpc`, `InlineSend`) | Eliminates Case 1 without `JoinSet` or `'static` tasks, **but** still calls `peer_tx.send(...).await` inline, so it brings back Case 2 bounded-mailbox backpressure deadlock under capacity-1 bursts. | `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` |
| **Fix 3** (`split_async_rpc`, `TrySend`) | Breaks the capacity-1 deadlock without spawned tasks, but sheds `PeerQuery` (`PeerOverloaded`) and drops `PeerReply` (`replies_shed >= 1`), leaving orphaned entries in the requester's `pending` map unless paired with a timeout/reaper. | `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` |
| **Fix 3** (`split_async_rpc`, `OffloadSend`) | Resolves capacity-1 bursts with 8/8 `Ok`, at the cost of reintroducing spawned send tasks (`JoinSet<()>`) and heap buffering of outbound messages (same unbounded-memory caveat as Fix 2 unless capped). | `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` |

---

## Stability & Timing Spread (50 Consecutive Runs — Remote Linux KVM Devbox)

Executed 50 consecutive runs of `cargo test --locked -- --nocapture` at commit `1d1f02d` on the 4-vCPU Linux KVM devbox (`Intel Xeon Platinum 8581C @ 2.10GHz`, `rustc 1.99.1`, `tokio 1.54.2`):

- **Pass rate:** **50 / 50 (100.0%)**, 0 failures, 20 tests per run (1,000 test executions total).
- **Total elapsed wall time (50 runs):** `167.03 s` (`3.34 s` median per full `cargo test` run, including two 3-second real-deadlock proofs running in parallel).

| Test / Metric (Linux x86_64 KVM, 4 vCPUs) | Bound / Guard | Min (ms) | Median (ms) | p95 (ms) | Max (ms) | Notes |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| Full `cargo test --locked -- --nocapture` wall clock | — | 3335.03 | 3339.57 | 3342.94 | 3369.79 | Parallel 3 s deadlock holds dominate |
| `test_inline_mutual_rpc_deadlocks` (elapsed) | 150 ms guard | 151.28 | 151.45 | 151.62 | 151.75 | Sends inside guard: 0.007–0.030 ms |
| `test_bounded_forward_cycle_deadlocks` (elapsed) | 150 ms guard | 151.30 | 151.57 | 151.69 | 151.70 | `external_sends_completed == true` |
| `test_timeout_and_try_reserve_recovers_cleanly` (cycle) | 40..120 ms | 41.25 | 41.35 | 41.43 | 41.46 | 37 A-err/B-ok, 8 A-ok/B-err, 5 both-err |
| `test_timeout_and_try_reserve_recovers_cleanly` (recovery) | < 30 ms | 0.08 | 0.16 | 0.25 | 0.27 | 50/50 `Ok`; >110× headroom |
| `test_non_blocking_select_resolves_mutual_rpc_without_error` | < 100 ms | 0.14 | 0.30 | 0.40 | 0.44 | Gated overlap proven; 50/50 both `Ok` |
| `supp_case1_real_deadlock_multi_second_and_zero_progress` | 3000 ms hold | 3000.58 | 3001.62 | 3001.83 | 3001.94 | Zero counter change across 3 s |
| `supp_case1_control` (one-directional) | < 150 ms | 0.045 | 0.171 | 0.479 | 0.538 | Cyclic topology, single direction |
| `supp_case1_control` (acyclic both replies) | < 150 ms | 0.042 | 0.106 | 0.196 | 0.405 | Identical `tokio::join!` completion |
| `supp_case1_sequential_schedule_succeeds_deterministically` | < 100 ms each | 0.096 | 0.271 | 0.565 | 0.597 | Deterministic A-then-B on naive pair |
| `supp_case1_timing_interleaving_sensitivity` (20 trials) | 30 ms/trial | 318.86 | 476.15 | 600.72 | 603.76 | 746/1000 deadlocked, 254/1000 ok |
| `supp_case2_real_deadlock_multi_second_and_zero_progress` | 3000 ms hold | 3000.75 | 3001.67 | 3001.79 | 3001.89 | Zero counter change across 3 s |
| `supp_case2_control` (capacity 4, both actors) | < 150 ms | 0.069 | 0.158 | 0.357 | 0.404 | Identical `watch` completion |
| `supp_case2_control` (capacity 1, one-directional) | < 150 ms | 0.071 | 0.174 | 0.269 | 0.284 | No reverse cycle |
| `supp_case2_timing_interleaving_sensitivity` (seq / 20 trials) | 30 ms/trial | 0.218 / 382.93 | 0.379 / 566.00 | 0.551 / 601.31 | 0.575 / 632.82 | 871/1000 deadlocked, 129/1000 ok |
| `supp_case2_external_traffic_fills_mailboxes` (deadlock / ctrl) | 150 ms guard | 151.23 / 0.068 | 151.36 / 0.153 | 151.45 / 0.222 | 151.47 / 0.250 | Cap 2, `ForwardBatch(1)` + 2 noops |
| `supp_capacity_2_matches_hypothesis` | 150 ms guard | 150.73 | 151.60 | 151.97 | 152.04 | Cap-2 Case 1 & Case 2 concurrent |
| `supp_fix1_unequal_reply_timeouts_deterministic_winner` | 40..75 ms | 41.23 | 41.35 | 41.41 | 41.47 | 50/50 A=`Timeout`, B=`Ok` |
| `supp_fix1_bounded_forward` (`try_reserve` cycle / rec) | < 120 / 100 ms | 0.06 / 0.05 | 0.10 / 0.09 | 0.16 / 0.15 | 0.20 / 0.22 | `(3,3)` shed; rec `forwarded=[0]` 50/50 |
| `supp_fix1_bounded_forward` (`timed_reserve_20ms` cycle / rec) | < 200 / 100 ms | 62.74 / 0.15 | 63.78 / 0.22 | 63.92 / 0.37 | 64.02 / 0.43 | `(3,2)`:34, `(2,3)`:15, `(3,3)`:1; rec 4/4 |
| `supp_fix1_rpc_saturated` (`try_reserve` / recovery) | < 120 / 30 ms | 0.06 / 0.05 | 0.10 / 0.07 | 0.16 / 0.11 | 0.16 / 0.12 | 50/50 A=`PeerOverloaded`, B=`Ok` |
| `supp_fix1_rpc_saturated` (`timed_reserve_20ms` / recovery) | < 120 / 30 ms | 21.13 / 0.08 | 21.31 / 0.155 | 21.38 / 0.29 | 24.31 / 0.32 | 50/50 A=`PeerOverloaded`, B=`Ok` |
| `supp_fix2_select_under_capacity_1_and_burst` | < 100 ms | 0.23 | 0.355 | 0.43 | 0.49 | 8/8 correlated `Ok` + counters asserted |
| `supp_fix2_backpressure` (unbounded 1k / RejectAtCap / mutual / PauseRecv) | — | 42.82 / 16.14 / 0.15 / 150.43 | 48.41 / 18.95 / 0.20 / 151.46 | 63.42 / 22.67 / 0.28 / 151.67 | 67.09 / 25.26 / 0.32 / 151.72 | High-water 1000 vs 4; PauseRecv deadlocks |
| `supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4` | < 100 ms | 0.16 | 0.22 | 0.30 | 0.33 | Gated overlap proven; zero `JoinSet` |
| `supp_fix3_split_async_cap1` (Inline / TrySend / OffloadSend) | 150 / 100 / 100 ms | 151.15 / 0.02 / 0.34 | 151.57 / 0.105 / 0.47 | 151.80 / 0.15 / 0.60 | 152.02 / 0.20 / 0.97 | Inline deadlocks; Offload 8/8 `Ok` |

---

## Representative Verbatim Test Output (`cargo test --locked -- --nocapture`)

Measured on remote `Linux 6.18.65 x86_64` KVM devbox (`Intel Xeon Platinum 8581C`, 4 vCPUs, `rustc 1.99.1`, `tokio 1.54.2`, commit `1d1f02d`, Run 1 of 50):

```text
running 20 tests
[supp_case1_sequential_schedule_succeeds_deterministically] elapsed=0.276ms | res_a=Ok(ActorA<-pong-from-ActorB#1) | res_b=Ok(ActorB<-pong-from-ActorA#2)
test supp_case1_sequential_schedule_succeeds_deterministically ... ok
[supp_case1_control_without_cycle_completes_promptly] one_directional_elapsed=0.479ms | acyclic_both_replies_elapsed=0.059ms
test supp_case1_control_without_cycle_completes_promptly ... ok
[supp_case2_control_without_cycle_completes_promptly] cap4_both_elapsed=0.147ms | cap1_one_dir_elapsed=0.190ms
test supp_case2_control_without_cycle_completes_promptly ... ok
[supp_capacity_2_matches_hypothesis] elapsed=151.51ms | cap2_case1=(RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_shed: 0 }, RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_shed: 0 }) | cap2_case2=(ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 3, items_sent: 2, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }, ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 3, items_sent: 2, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 })
test supp_capacity_2_matches_hypothesis ... ok
[supp_case2_external_traffic_fills_mailboxes_deadlocks] deadlock_elapsed=151.31ms (cap=2, ForwardBatch(1) + 2 ExternalNoop each) | control_elapsed=0.214ms | ActorA=ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 1, items_sent: 0, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 } | ActorB=ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 1, items_sent: 0, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }
test supp_case2_external_traffic_fills_mailboxes_deadlocks ... ok
[supp_case1_timing_interleaving_sensitivity] trials=20 | deadlocked=16 | succeeded_without_deadlock=4 | total_elapsed=506.49ms
test supp_case1_timing_interleaving_sensitivity ... ok
[supp_fix1_bounded_forward_cycle:try_reserve] cycle_elapsed=0.10ms | A(forwarded=[0], shed=[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)]) | B(forwarded=[0], shed=[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)]) | delivered=(A:[0], B:[0]) | recovery_elapsed=0.10ms | recovery(forwarded=[0], shed=[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)], B_total_received=2)
[supp_fix1_bounded_forward_cycle:timed_reserve_20ms] cycle_elapsed=62.78ms | A(forwarded=[0], shed=[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)]) | B(forwarded=[0, 3], shed=[(1, PeerOverloaded), (2, PeerOverloaded)]) | delivered=(A:[0, 3], B:[0]) | recovery_elapsed=0.23ms | recovery(forwarded=[0, 1, 2, 3], shed=[], B_total_received=5)
test supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers ... ok
[supp_fix1_rpc_saturated:try_reserve] elapsed=0.08ms | caller_a=Err(RpcError::PeerOverloaded) | caller_b=Ok(ActorB<-pong-from-ActorA) | filler=pong-from-ActorB | recovery_elapsed=0.05ms | recovery=Ok(ActorA<-pong-from-ActorB)
[supp_fix1_rpc_saturated:timed_reserve_20ms] elapsed=21.29ms | caller_a=Err(RpcError::PeerOverloaded) | caller_b=Ok(ActorB<-pong-from-ActorA) | filler=pong-from-ActorB | recovery_elapsed=0.26ms | recovery=Ok(ActorA<-pong-from-ActorB)
test supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated ... ok
[supp_fix1_unequal_reply_timeouts_deterministic_winner] elapsed=41.35ms (A=40ms, B=80ms) | caller_a=Err(RpcError::Timeout) | caller_b=Ok(ActorB<-pong-from-ActorA#2)
test supp_fix1_unequal_reply_timeouts_deterministic_winner ... ok
[supp_fix2_select_under_capacity_1_and_burst] elapsed=0.23ms (bound=100ms, cap=1, burst=4x2, correlated) | ActorA=RpcSnapshot { loop_iterations: 12, external_triggers_received: 4, peer_queries_sent: 4, peer_queries_handled: 4, external_triggers_completed: 4, in_flight_current: 0, in_flight_high_water: 3, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 12, external_triggers_received: 4, peer_queries_sent: 4, peer_queries_handled: 4, external_triggers_completed: 4, in_flight_current: 0, in_flight_high_water: 3, replies_shed: 0 }
test supp_fix2_select_under_capacity_1_and_burst ... ok
[supp_case2_timing_interleaving_sensitivity] sequential_elapsed=0.495ms | trials=20 | deadlocked=18 | succeeded_without_deadlock=2 | total_elapsed=569.01ms
test supp_case2_timing_interleaving_sensitivity ... ok
[supp_fix2_unbounded_vs_bounded_backpressure] N=1000 cap=1 | unbounded(accepted=1000, high_water=1000, drain_elapsed=47.22ms) | RejectAtCap(4)(high_water=4, ok=4, overloaded=996, elapsed=18.07ms; mutual_cap1_ok=0.20ms) | PauseRecvAtCap(1)(deadlocked_elapsed=150.57ms, sent=(1,1), handled=(0,0))
test supp_fix2_unbounded_vs_bounded_backpressure ... ok
[supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4] elapsed=0.31ms (bound=100ms, InlineSend, zero JoinSet) | while_gated=(A:sent=1,done=0; B:sent=1,done=0) | caller_a=Ok(ActorA<-pong-from-ActorB#11) | caller_b=Ok(ActorB<-pong-from-ActorA#22) | ActorA=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 1, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 1, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 1, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 1, replies_shed: 0 }
test supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4 ... ok
[supp_fix3_split_async_cap1_burst] InlineSend_deadlocked=151.47ms | TrySend_shed_query=0.07ms (replies_shed_proof=1) | OffloadSend_4x2_ok=0.43ms
test supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations ... ok
[test_bounded_forward_cycle_deadlocks] elapsed=151.60ms (guard=150ms, external_sends_completed=true) | awaiting: ActorA & ActorB to each complete ForwardBatch(4) and receive 4 ForwardedItems (via watch::Receiver::wait_for, zero oneshots) | ActorA=ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 } | ActorB=ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }
test test_bounded_forward_cycle_deadlocks ... ok
[test_non_blocking_select_resolves_mutual_rpc_without_error] elapsed=0.37ms (bound=100ms) | while_gated=(A:sent=1,done=0,inflight=1; B:sent=1,done=0,inflight=1) | caller_a=Ok(ActorA<-pong-from-ActorB#1) | caller_b=Ok(ActorB<-pong-from-ActorA#2) | ActorA=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 1, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 1, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 1, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 1, replies_shed: 0 }
test test_non_blocking_select_resolves_mutual_rpc_without_error ... ok
[test_inline_mutual_rpc_deadlocks] elapsed=151.49ms (guard=150ms, external_sends_completed=true, external_sends=0.008ms) | awaiting: both external caller oneshot::Receiver replies (reply_a_rx, reply_b_rx) via tokio::join! after sending both ExternalTriggers inside the 150ms guard | ActorA=RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_shed: 0 }
test test_inline_mutual_rpc_deadlocks ... ok
[test_timeout_and_try_reserve_recovers_cleanly] cycle_elapsed=41.27ms (bound=40..120ms) | caller_a=Err(RpcError::Timeout) | caller_b=Ok(ActorB<-pong-from-ActorA) | cycle_sent=(A:1, B:1) | recovery_elapsed=0.08ms (bound=30ms) | recovery=Ok(ActorA<-pong-from-ActorB) | ActorA=RpcSnapshot { loop_iterations: 3, external_triggers_received: 2, peer_queries_sent: 2, peer_queries_handled: 1, external_triggers_completed: 2, in_flight_current: 0, in_flight_high_water: 0, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 2, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 0, replies_shed: 0 }
test test_timeout_and_try_reserve_recovers_cleanly ... ok
[supp_case1_real_deadlock_multi_second_and_zero_progress] hold_elapsed=3000.68ms | awaiting: both caller oneshot::Receiver replies (reply_a_rx, reply_b_rx) | before=(RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_shed: 0 }, RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_shed: 0 }) | after=(RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_shed: 0 }, RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_shed: 0 })
test supp_case1_real_deadlock_multi_second_and_zero_progress ... ok
[supp_case2_real_deadlock_multi_second_and_zero_progress] hold_elapsed=3001.67ms | awaiting: ActorA & ActorB to each complete ForwardBatch(4) and receive 4 ForwardedItems | before=(ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }, ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }) | after=(ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }, ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 })
test supp_case2_real_deadlock_multi_second_and_zero_progress ... ok

test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.26s
```

---

## Deviations, Reversible Assumptions, and Design Notes

1. **Standalone crate isolation:** Per the builder brief, this prototype lives in its own `[workspace]` crate at `prototypes/c9_cyclic_rpc_deadlock/` with its own `Cargo.toml`, `Cargo.lock`, and `.gitignore`, modifying nothing outside this directory.
2. **Zero extra dependencies (`JoinSet` instead of `FuturesUnordered`):** Used `tokio::task::JoinSet` with only `tokio` (`rt-multi-thread`, `macros`, `sync`, `time`), matching the prompt's zero-extra-dependency option.
3. **Capacity discrepancy (`2` vs `4` and `1`):** The Hypothesis section cites capacity `2`, while the Implementation Requirements specify capacity `4` for Case 1 / Fix 1 / Fix 2 and capacity `1` for Case 2. The four required tests follow the exact requirements (`4` and `1`), and `supp_capacity_2_matches_hypothesis` plus `supp_case2_external_traffic_fills_mailboxes_deadlocks` additionally verify capacity `2`.
4. **Fix 1 cyclic burst assertion (`>= 1` caller errors, never both `Ok`):** In `test_timeout_and_try_reserve_recovers_cleanly`, we assert each caller receives `Ok` or `Err(RpcError::Timeout | RpcError::PeerOverloaded)`, never both `Ok`, `cycle_elapsed >= 40 ms` and `< 120 ms`, and `peer_queries_sent == 1` on both actors before resolution. Requiring *both* callers to error would fail on 90% of runs here (45/50) because the first actor whose 40 ms timer fires returns to `rx.recv()` and answers its peer's waiting `PeerQuery` before the peer's 40 ms timer expires.
5. **Explicit task abort on teardown (`ActorPair::shutdown` + `Drop`):** Dropping external `mpsc::Sender` handles does not close cyclic actor mailboxes because `ActorA` holds `tx_b` and `ActorB` holds `tx_a`, and deadlocked actors never return to `rx.recv()`. `ActorPair` aborts both `JoinHandle`s in `Drop` and awaits their termination in `shutdown()`.
6. **Zero-`oneshot` completion tracking for Case 2:** `naive_bounded_send_cycle` tracks progress via lock-free atomics plus `tokio::sync::watch::Sender<ForwardSnapshot>`, so Reproducer 2 contains zero `oneshot` channels anywhere while still giving tests a real completion condition (`await_forward_cycle_completion`) shared identically with the capacity-4 control.
7. **`req_id` field on `RpcMsg`:** Added `req_id: u64` (with default-0 helper constructors) so bursts in Fix 2 and Fix 3 verify exact per-caller reply correlation.

---

## What Could Not Be Tested Here

- **`current_thread` runtime flavor:** All 20 tests use `#[tokio::test(flavor = "multi_thread", worker_threads = 2)]`; single-threaded `current_thread` scheduling and task-starvation behavior were not tested.
- **Cycles of more than two actors (`N >= 3` rings / arbitrary graphs):** Only 2-actor (`ActorA <-> ActorB`) cycles were tested.
- **Task cancellation and peer failure mid-RPC:** Dropping an external caller's `oneshot::Receiver` mid-flight, aborting one peer mid-RPC, or panicking inside a `JoinSet` RPC task were not tested (only clean shutdown and normal/overloaded paths were tested).
- **Sustained overload / memory ceilings:** `supp_fix2_unbounded_vs_bounded_backpressure` measures a 1,000-request burst under a stalled peer, not sustained long-running overload or OOM behavior.
- **Busy Apple-silicon macOS scheduler and timer coalescing:** All numbers in this file were measured on the remote 4-vCPU x86_64 Linux KVM devbox; local macOS behavior is measured separately by the manager.

---

## Review 1

1. **fixed** — Added `ReleaseGate` inside `non_blocking_select_rpc`'s spawned outbound RPC task (after `peer.send(PeerQuery)` + `record_peer_query_sent()`, never on the main loop's `PeerQuery` path); `test_non_blocking_select_resolves_mutual_rpc_without_error` now observes and asserts `peer_queries_sent == 1`, `external_triggers_completed == 0`, and `in_flight_current == 1` on both actors while held, then releases and asserts both `Ok` within 100 ms.
2. **fixed** — Strengthened `test_timeout_and_try_reserve_recovers_cleanly` to assert each caller is `Ok` or `Err(Timeout | PeerOverloaded)`, never both `Ok`, `cycle_elapsed >= 40 ms` (and `< 120 ms`), and `peer_queries_sent == 1` on both actors before resolution; added `supp_fix1_unequal_reply_timeouts_deterministic_winner` (A = 40 ms, B = 80 ms) asserting deterministic A `Timeout` / B `Ok` in 50/50 runs.
3. **fixed** — Moved both `ExternalTrigger` sends inside the 150 ms `tokio::time::timeout` guard in `test_inline_mutual_rpc_deadlocks` and added the `external_sends_completed` flag assertion proving the sends completed before waiting.
4. **fixed** — Implemented the third prevention pattern in `src/split_async_rpc.rs` (split `PeerQuery` / `PeerReply` messages with actor-local `HashMap` correlation map, no inline `oneshot` wait, no `JoinSet`), added `supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4` (gated overlap at capacity 4) and `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` proving `InlineSend` reintroduces Case 2 deadlock at capacity 1 and comparing `TrySend` (sheds queries & replies, risking orphaned `pending` entries) vs `OffloadSend` (8/8 `Ok`, reintroducing spawned send tasks).
5. **fixed** — Added `InFlightLimit` (`Unbounded`, `RejectAtCap`, `PauseRecvAtCap`) and `in_flight_high_water` tracking to `non_blocking_select_rpc`, plus `supp_fix2_unbounded_vs_bounded_backpressure` measuring `N = 1,000` at capacity 1 (high-water 1,000 unbounded vs 4 with `RejectAtCap(4)`), proving `RejectAtCap(1)` stays deadlock-free while `PauseRecvAtCap(1)` brings Case 1 deadlock back.
6. **fixed** — Added unique `req_id` correlation to `RpcMsg` and updated `supp_fix2_select_under_capacity_1_and_burst` to verify all 8 callers (`101..=104`, `201..=204`) receive their own correlated reply and to assert all per-actor counters explicitly.
7. **fixed** — Added `supp_case2_timing_interleaving_sensitivity` (un-barriered Case 2 twin: 871/1,000 deadlocked + deterministic sequential schedule) and `supp_case2_external_traffic_fills_mailboxes_deadlocks` (independent `ExternalNoop` traffic filling capacity-2 mailboxes while both actors execute `ForwardBatch(1)`, plus non-flooded control).
8. **fixed** — Documented that `supp_case1_timing_interleaving_sensitivity` (and its Case 2 twin) are empirical measurements rather than pass/fail deadlock-rate proofs, and added `supp_case1_sequential_schedule_succeeds_deterministically` proving A-then-B succeeds deterministically on the naive cyclic pair.
9. **fixed** — Updated `supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated` to use `spawn_pair_asymmetric` with `ActorB` `reply_timeout = 1000 ms` vs `ActorA` `TryReserve` / `20 ms`, eliminating the 20 ms vs 40 ms scheduling race while resolving in ~21 ms as soon as `ActorA` sheds and unblocks `ActorB`.
10. **fixed** — Recorded exact delivered sequence numbers in `ForwardStats::received_seqs()` and `BatchOutcome.forwarded_seqs`, asserted exact sequence-number partitioning (`0..4`) and exact FIFO delivery on both actors in `supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers`, and documented Fix 1's linear `O(shed × reserve_budget)` loop stall in "What each fix costs".
11. **fixed** — Added the "What each fix costs" section to `FINDINGS.md` with every trade-off linked to its proving test or marked untested.
12. **fixed** — Labelled all measured numbers with the remote 4-vCPU Linux KVM devbox machine and kept them completely separate from any local manager measurements (did not write any manager macOS section).
13. **fixed** — Expanded "What could not be tested here" to include `current_thread`, cycles of more than two actors, task cancellation and peer failure mid-RPC, sustained overload, and busy Apple-silicon macOS behavior.
