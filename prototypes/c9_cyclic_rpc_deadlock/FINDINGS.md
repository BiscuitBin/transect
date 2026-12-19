# Prototype c9 Findings: Cyclic Bounded-Mailbox Actor Deadlocks & Prevention in Tokio

## Measurement Environment & Toolchain (Remote Builder Machine)

All measured timings and stability counts in this document were recorded on the remote builder machine (kept separate from any local manager measurements added later):

- **Host:** Remote Linux KVM virtual machine (`devbox`)
- **OS / Kernel:** `Linux 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64 GNU/Linux`
- **CPU:** `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz`, 4 cores (1 thread/core, 4 vCPUs online)
- **`rustc --version`:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`
- **`cargo --version`:** `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Resolved `tokio` version:** `tokio v1.54.2` (`features = ["rt-multi-thread", "macros", "sync", "time"]`; zero extra direct dependencies)
- **Tested commit:** `b5f1d8c` (50 consecutive `cargo test --locked -- --nocapture` runs across all 21 tests)
- **Product-rule notes:** Zero `unsafe` code was used anywhere in this prototype. The standalone crate relaxes the following root product-crate rules:
  - `src/` uses `#[allow(clippy::too_many_arguments)]` twice (`src/non_blocking_select_rpc.rs` and `src/split_async_rpc.rs`); the product forbids `allow` and accepts only `#[expect(..., reason = ...)]`.
  - `ForwardStats` in `src/lib.rs` calls `Mutex::lock().unwrap()` twice; the product rejects the panic family outside tests.
  - The standalone crate does not inherit root `clippy.toml` nesting/argument limits or dependency-note requirements, and integration tests use `.unwrap()` / `.expect()`.

---

## Hypothesis Verdicts

### Hypothesis 1 — Deadlock Case 1 (Mutual Synchronous RPC Wait): **HELD** (interleaving-dependent unless synchronized)

- **Result:** When `ActorA` and `ActorB` both enter `ExternalTrigger` before either handles the peer's `PeerQuery`, both send `PeerQuery` cleanly into the peer's non-full capacity-4 (or capacity-2) mailbox and then permanently deadlock awaiting `peer_reply_rx.await` inline before returning to `rx.recv().await`.
- **Proof of simultaneous trigger and real deadlock (Linux KVM, 4 vCPUs):**
  - In `test_inline_mutual_rpc_deadlocks` (capacity 4, 150 ms outer guard wrapping both external sends and the reply wait), both external `ExternalTrigger` sends complete in `0.008–0.027 ms` (median `0.011 ms`, `external_sends_completed == true`) before the wait. When the 150 ms guard fires (`151.36–151.73 ms`), per-actor progress counters prove `external_triggers_received == 1`, `peer_queries_sent == 1`, `peer_queries_handled == 0`, and `external_triggers_completed == 0` for both actors.
  - In `supp_case1_real_deadlock_multi_second_and_zero_progress`, the pair remains stuck for an additional 3.0 seconds (`3000.65–3001.99 ms`) with identical before/after progress counter snapshots (`loop_iterations == 1`, zero progress).
  - In `supp_case1_control_without_cycle_completes_promptly`, removing the cycle resolves immediately: one-directional trigger on the same cyclic pair takes `0.056–0.588 ms` (median `0.150 ms`), and simultaneous triggers on the acyclic control pair (removing only the `B -> A` edge while awaiting the identical `await_both_rpc_replies` completion condition and `Barrier::new(2)`) take `0.040–0.453 ms` (median `0.107 ms`).
  - Also verified at capacity `2` in `supp_capacity_2_matches_hypothesis` (deadlocks identically with `peer_queries_sent == 1, peer_queries_handled == 0`).
- **Does Case 1 depend on timing/interleaving, and why?**
  - **Yes — Case 1 depends on interleaving when not synchronized inside `ExternalTrigger`.** Deadlock occurs if and only if both actors dequeue their own `ExternalTrigger` before either dequeues the peer's `PeerQuery`. If `ActorA` wakes first and enqueues `PeerQuery` into `ActorB`'s FIFO mailbox before `ActorB`'s `ExternalTrigger` (or finishes before `ActorB` dequeues `ExternalTrigger`), `ActorB` answers `ActorA`'s `PeerQuery` first, `ActorA` returns to `rx.recv()`, and then `ActorB`'s `ExternalTrigger` succeeds cleanly.
  - Deterministic proof of a non-deadlocking schedule on the naive cyclic pair: `supp_case1_sequential_schedule_succeeds_deterministically` triggers `ActorA`, awaits its `Ok` reply, then triggers `ActorB` and awaits its `Ok` reply — both succeed in `0.091–0.673 ms` (median `0.301 ms`) in 50/50 runs.
  - Empirical sensitivity measurement (note: `supp_case1_timing_interleaving_sensitivity` is a measurement that passes with any split, not a deadlock-rate proof; a 30 ms expiry counts as deadlocked only when both dispatches completed and both actors show `external_triggers_received == 1`, `peer_queries_sent == 1`, `peer_queries_handled == 0`, `external_triggers_completed == 0`, with any other expiry counted in `undetermined`): across 50 runs × 20 trials = **1,000** un-barriered concurrent dispatches on this 4-vCPU Linux KVM machine, **633 / 1,000 (63.3%) deadlocked**, **367 / 1,000 (36.7%) succeeded without deadlock**, and **0 / 1,000 were `undetermined`**. Using an internal `Barrier::new(2)` in `test_inline_mutual_rpc_deadlocks` deterministically selects the fatal interleaving on 100% of runs.

### Hypothesis 2 — Deadlock Case 2 (Bounded Backpressure Send Cycle): **HELD**

- **Result:** With zero `oneshot` channels anywhere in `naive_bounded_send_cycle`, sending `ForwardBatch(4)` simultaneously to `ActorA` and `ActorB` on capacity-1 mailboxes (and capacity-2 mailboxes in `supp_capacity_2_matches_hypothesis`) permanently deadlocks both actors inside `peer_tx.send(...).await`.
- **Interleaving property & external-traffic variant (Linux KVM, 4 vCPUs):**
  - Once both actors concurrently enter `ForwardBatch(N)` with mailbox capacity `C < N`, deadlock is mathematically guaranteed on every interleaving (neither actor returns to `rx.recv().await` until it sends `N` items, each peer's mailbox accepts at most `C` items, and both actors block on item `C + 1`).
  - Without an internal barrier, `supp_case2_timing_interleaving_sensitivity` (an empirical measurement passing with any split, paired with a deterministic sequential schedule completing in `0.160–0.614 ms`; a 30 ms expiry counts as deadlocked only when both dispatches completed and both actors show `batches_started == 1`, `items_send_attempted > items_sent`, and `batches_completed == 0`, with anything else counted in `undetermined`) recorded **820 / 1,000 (82.0%) deadlocked**, **180 / 1,000 (18.0%) succeeded**, and **0 / 1,000 `undetermined`** across 1,000 un-barriered concurrent dispatches on this Linux KVM machine.
  - Independent external traffic variant (`supp_case2_external_traffic_fills_mailboxes_deadlocks`): directly modelling Hypothesis 2's wording, two independent `ExternalNoop` messages fill each capacity-2 mailbox while both actors attempt just `ForwardBatch(1)` (only 1 item each way, which could never fill capacity-2 mailboxes by themselves). Both actors block immediately on item #1 (`items_sent == 0, items_send_attempted == 1, external_noops_received == 0`), hitting the 150 ms guard (`151.27–151.56 ms`), whereas the control without external traffic completes in `0.086–0.263 ms` (median `0.147 ms`).
- **Proof of real deadlock and controls (Linux KVM, 4 vCPUs):**
  - In `test_bounded_forward_cycle_deadlocks` (capacity 1, 150 ms guard), both external `ForwardBatch(4)` sends finish immediately (`external_sends_completed = true`). When the 150 ms guard fires (`151.33–151.85 ms`), both actors show `batches_started == 1`, `items_sent == 1`, `items_send_attempted == 2`, `items_received == 0`, `batches_completed == 0`.
  - In `supp_case2_real_deadlock_multi_second_and_zero_progress`, both actors remain stuck for 3.0 additional seconds (`3000.53–3002.03 ms`) with identical before/after snapshots (`loop_iterations == 1`, zero progress).
  - In `supp_case2_control_without_cycle_completes_promptly`, widening capacity from `1` to `4` (keeping the identical simultaneous `ForwardBatch(4)`, `Barrier::new(2)`, and `await_forward_cycle_completion` condition) completes in `0.086–0.375 ms` (median `0.157 ms`). Keeping capacity `1` with one-directional traffic (`ActorA -> ActorB` only) completes in `0.069–0.331 ms` (median `0.159 ms`).
  - At capacity `2` (`supp_capacity_2_matches_hypothesis`), each actor sends `2` items and blocks on item `#3` (`items_sent == 2, items_send_attempted == 3, items_received == 0`).

### Hypothesis 3 — Prevention A (Bounded RPC Timeouts + `try_reserve` / Timed `reserve`): **HELD** (with operational costs)

- **Mutual RPC cycle (required `test_timeout_and_try_reserve_recovers_cleanly`, capacity 4, 20 ms reserve / 40 ms reply, Linux KVM 4 vCPUs):**
  - **Live standing-cycle checkpoint:** Before the first 40 ms timeout can fire, the test waits until both actors have `peer_queries_sent >= 1` and asserts on fresh snapshots that both hold `peer_queries_sent == 1`, `peer_queries_handled == 0`, and `external_triggers_completed == 0` simultaneously — proving a genuine mutual wait stood before either timeout fired (not a one-sided descheduled wait).
  - Resolves in **`41.25–41.61 ms`** (median `41.41 ms`, p95 `41.58 ms`) — asserted `>= 40 ms` and `< 120 ms` (78+ ms headroom).
  - Immediate unidirectional recovery (`ActorA -> ActorB`) succeeds in **`0.09–0.32 ms`** (median `0.175 ms`, p95 `0.28 ms`) against the **30 ms** bound.
  - **Caller error distribution across 50 runs (Linux KVM, 4 vCPUs):**
    - `Caller A = Err(RpcError::Timeout)` | `Caller B = Ok(ActorB<-pong-from-ActorA)`: **35 / 50 (70%)**
    - `Caller A = Ok(ActorA<-pong-from-ActorB)` | `Caller B = Err(RpcError::Timeout)`: **8 / 50 (16%)**
    - `Caller A = Err(RpcError::Timeout)` | `Caller B = Err(RpcError::Timeout)`: **7 / 50 (14%)**
    - Both `Ok`: **0 / 50 (0%)** (explicitly asserted impossible).
    - `RpcError::PeerOverloaded`: **0 / 50 (0%)** (capacity 4 with 1 query each way never fills the mailbox).
  - **Unequal reply timeouts (`supp_fix1_unequal_reply_timeouts_deterministic_winner`):** With `ActorA = 40 ms` and `ActorB = 80 ms` (**40 ms budget gap**), whenever scheduling delay between the two actors stays below that 40 ms gap, `ActorA` times out (`Err(RpcError::Timeout)`) and immediately returns to `rx.recv()` to answer `ActorB` (`Ok("ActorB<-pong-from-ActorA#2")`). Observed outcome on this Linux KVM machine: **`50 / 50 (100%)`** A `Timeout` / B `Ok` in **`41.23–41.54 ms`**.
- **Saturated RPC mailbox (`supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated`, capacity 1, Linux KVM 4 vCPUs):**
  - Uses asymmetric budgets (`ActorB` `reply_timeout = 1000 ms` vs `ActorA` `TryReserve` or `TimedReserve(20 ms)`, giving a **980 ms budget gap** for `TimedReserve(20 ms)` and **1000 ms** for `TryReserve`), so `ActorA` surfaces `Err(RpcError::PeerOverloaded)` and then unblocks `ActorB` (`Ok`) whenever scheduling delay stays below that gap. Observed outcome on this Linux KVM machine: **`50 / 50 (100%)`** for both policies:
    - `ReservePolicy::TryReserve`: `0.06–0.25 ms`, recovery `0.05–0.29 ms`.
    - `ReservePolicy::TimedReserve(20ms)`: `21.18–21.61 ms`, recovery `0.07–0.63 ms`.
- **Bounded-forward cycle (`supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers`, capacity 1, `ForwardBatch(4)`, Linux KVM 4 vCPUs):**
  - Asserts exact sequence-number partitioning (`forwarded_seqs ∪ shed_seqs == {0, 1, 2, 3}`) and exact FIFO delivery (`stats_b.received_seqs() == out_a.forwarded_seqs`, `stats_a.received_seqs() == out_b.forwarded_seqs`, plus exact combined recovery log):
    - **`try_reserve`**: Cycle resolves in `0.06–0.28 ms`. In **50/50 runs**, both actors forward `[0]` and shed `[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)]`; exact delivered sequences are `A: [0], B: [0]`. On unidirectional recovery at capacity 1, `try_reserve` still sheds 3 of 4 items (`forwarded=[0]`, `shed=[1, 2, 3]`) in **50/50 runs** (`0.06–0.28 ms`).
    - **`timeout(20ms, reserve())`**: Cycle resolves in `62.76–64.25 ms` (~3 × 20 ms). Across 50 runs, shed counts `(A, B)` were `(3, 2)` in **33/50**, `(2, 3)` in **15/50**, and `(3, 3)` in **2/50** (when one actor finishes its 3rd 20 ms timeout first and drains item `[0]`, the peer's item `[3]` succeeds, delivering `[0, 3]`). On unidirectional recovery at capacity 1, **all 4/4 items `[0, 1, 2, 3]` are delivered with 0 shed in 50/50 runs** (`0.15–0.47 ms`).
  - **Fate of shed items:** Every shed item failed permit acquisition with `RpcError::PeerOverloaded`, was never enqueued into the peer's mailbox, was recorded by sequence number and error in `BatchOutcome.shed`, and was dropped at the sender.

### Hypothesis 4 — Prevention B (Non-Blocking `tokio::select!` + `JoinSet`): **HELD** (with backpressure trade-off)

- **Result:** Multiplexing `rx.recv()` with `pending_rpcs.join_next()` inside `tokio::select!` eliminates mutual-RPC head-of-line deadlock without timeouts or dropped messages.
- **What the overlap gate in `test_non_blocking_select_resolves_mutual_rpc_without_error` does and does not prove (Linux KVM, 4 vCPUs):**
  - A test-controlled `ReleaseGate` (`watch::channel(false)`) sits inside each spawned outbound RPC task *after* `peer.send(PeerQuery)` + `record_peer_query_sent()` and *before* `peer_reply_rx.await` completes into `pending_rpcs.join_next()`. The actor's main `select!` loop (`rx.recv()` and `PeerQuery` handling) never waits on this gate.
  - While the gate is held, the test observes `peer_queries_sent == 1`, `external_triggers_completed == 0`, and `in_flight_current == 1` on both actors simultaneously. **This proves both outbound RPC tasks were in flight and unfinished at once; it does not hold both `PeerQuery` messages unanswered, because both actors' main loops stay free to answer immediately — which is the point of the fix.**
  - After releasing the gate, both callers receive correlated `Ok` replies (`ActorA<-pong-from-ActorB#1`, `ActorB<-pong-from-ActorA#2`) in **`0.20–0.67 ms`** (median `0.32 ms`, p95 `0.47 ms`) against the **100 ms** bound (50/50 runs).
- **Capacity-1 correlated burst (`supp_fix2_select_under_capacity_1_and_burst`, Linux KVM, 4 vCPUs):**
  - 4 uniquely identified requests per actor (`101..=104` on A, `201..=204` on B) on capacity-1 mailboxes all return their exact correlated replies with verified per-actor counters (`external_triggers_received == 4`, `peer_queries_sent == 4`, `peer_queries_handled == 4`, `external_triggers_completed == 4`, `in_flight_current == 0`) in **`0.24–2.31 ms`** (median `0.355 ms`, p95 `0.48 ms`).
- **Backpressure cost & bounded variants (`supp_fix2_unbounded_vs_bounded_backpressure`, N = 1,000, capacity 1, Linux KVM 4 vCPUs):**
  - **Unbounded `JoinSet`:** With `ActorB` stalled, `ActorA` accepts all **1,000** triggers despite capacity-1 mailboxes (`in_flight_high_water == 1,000`, `external_triggers_completed == 0`), proving unbounded Fix 2 completely defeats mailbox backpressure. After unstalling `ActorB`, all 1,000 correlated replies drain in `35.79–60.00 ms` (median `46.195 ms`).
  - **Bounded `RejectAtCap(4)`:** Keeps `rx.recv()` active and rejects triggers above cap with `RpcError::PeerOverloaded`. Under 1,000 triggers with `ActorB` stalled, `in_flight_high_water == 4`, 4 succeed `Ok`, 996 return `Err(RpcError::PeerOverloaded)` (`11.17–28.15 ms`). Does **not** bring deadlock back: even at `RejectAtCap(1)` on capacity-1 channels, simultaneous mutual RPCs both return `Ok` in `0.13–0.36 ms`.
  - **Bounded `PauseRecvAtCap(1)`:** Disables `rx.recv()` in `tokio::select!` when `pending_rpcs.len() >= cap`. Restores mailbox backpressure **but brings the Case 1 deadlock right back**: simultaneous mutual triggers hit the 150 ms guard (`150.43–151.76 ms`) with `peer_queries_sent == 1, peer_queries_handled == 0` on both actors.

### Prevention Pattern C — Split Asynchronous Request/Response Messages (`split_async_rpc`): **HELD for Case 1; REINTRODUCES Case 2 on both query sends and reply sends at capacity 1**

- **Capacity-4 mutual RPC (`supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4`, Linux KVM 4 vCPUs):**
  - Uses `SplitMsg::PeerQuery { corr_id, req_id }`, `SplitMsg::PeerReply { corr_id, payload }`, and an actor-local `HashMap<u64, oneshot::Sender<...>>` with `SendPolicy::InlineSend` (zero inline `oneshot` waits, zero `JoinSet`).
  - Gated with `entry_barrier(2)` plus a 3-party `post_query_send_barrier` (never on the `PeerQuery` path): while the test holds the 3rd slot, it observes and asserts `peer_queries_sent == 1`, `peer_queries_handled == 0`, `external_triggers_completed == 0`, and `in_flight_current == 1` on both actors simultaneously. Releasing the barrier delivers correlated `Ok` replies (`#11`, `#22`) in **`0.16–0.39 ms`** (median `0.22 ms`, 50/50 runs).
- **Capacity-1 query-send burst & mitigations (`supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations`, Linux KVM 4 vCPUs):**
  - **`SendPolicy::InlineSend` (query-send cycle):** Inline `peer_tx.send(SplitMsg::PeerQuery).await` combined with external triggers filling both capacity-1 mailboxes deadlocks before any query or reply is sent (`151.38–151.80 ms`, `peer_queries_sent == 0`, `replies_sent == 0` on both actors, 50/50 runs).
  - **`SendPolicy::TrySend` (4-caller burst + real correlated orphan proof):**
    - Part 2a (all 4 callers asserted + 1-to-1 conservation `orphaned == replies_shed == in_flight_current`): keeps both actors live (`0.06–0.26 ms`). Across 50 runs, the 4-caller outcomes `(ok, overloaded, orphaned)` were `(1, 3, 0)` in **36/50**, `(1, 2, 1)` in **8/50** (natural live reply shed leaving an orphaned entry), and `(2, 2, 0)` in **6/50**.
    - Part 2b (real correlated orphaned pending-entry proof): sends real `ExternalTrigger #99` to `ActorA` (inserting a real pending entry), holds `ActorB`'s real `PeerReply #99` until `ExternalTrigger #100` fills `ActorA`'s capacity-1 mailbox, releases `ActorB` (`replies_shed == 1`), then releases `ActorA` so `ActorA` drains `#100` cleanly (`Ok("ActorA<-pong-from-ActorB#100")`). Caller `#99` remains unresolved after 50 ms and `ActorA.in_flight_current` stays permanently stuck at `1` (50/50 runs).
  - **`SendPolicy::OffloadSend`:** Handing outbound sends to `JoinSet<()>` resolves the capacity-1 4×2 simultaneous burst cleanly (`0.30–0.86 ms`, median `0.475 ms`, 8/8 correlated `Ok`, 50/50 runs).
- **Capacity-1 reply-send deadlock unique to split-async (`supp_fix3_split_async_reply_send_deadlocks_at_capacity_1`, Linux KVM 4 vCPUs):**
  - Unlike `oneshot::Sender::send` (which is synchronous and can never block on a peer's mailbox), split-async sends `PeerReply` back through the peer's bounded mailbox. When both actors have already sent and dequeued each other's `PeerQuery` (`peer_queries_sent == 1`, `peer_queries_handled == 1`) and external triggers fill both capacity-1 mailboxes right before `peer_tx.send(SplitMsg::PeerReply).await`, **both actors deadlock specifically on sending the reply** (`151.38–151.82 ms`, `replies_sent == 0`, `external_triggers_completed == 0` on both actors, 50/50 runs).
  - Under the identical reply-send saturation setup, `SendPolicy::OffloadSend` resolves all 4 callers `Ok` cleanly in **`0.13–1.88 ms`** (median `0.255 ms`, p95 `0.41 ms`, 50/50 runs).

---

## What Each Fix Costs

| Pattern | Cost / Trade-Off | Evidence |
| --- | --- | --- |
| **Fix 1** (`timeout_and_try_reserve_rpc`) | Stale `PeerQuery` messages remain in the peer's mailbox and are still executed after the caller timed out (wasted CPU, and duplicate/unwanted side effects if the query is not idempotent). | `test_timeout_and_try_reserve_recovers_cleanly` (`peer_queries_handled` counts stale queries drained after timeout) |
| **Fix 1** (`timeout_and_try_reserve_rpc`) | In a symmetric cycle, Fix 1 fails one or both callers on every cycle (50/50 runs) and adds the full reply timeout (`41.25–41.61 ms`) as tail latency. | `test_timeout_and_try_reserve_recovers_cleanly` |
| **Fix 1** (`TimedReserve` on `ForwardBatch`) | Stalls the actor's main loop for one full reserve budget per shed item (`~3 × 20 ms = 62.76–64.25 ms` for 3 shed items), so loop stall latency grows linearly with batch size. | `supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers` |
| **Fix 1** (`TryReserve` on `ForwardBatch`) | Sheds items even on a healthy one-directional burst when the sender outruns the receiver on a small mailbox (`forwarded=[0], shed=[1, 2, 3]` in 50/50 recovery runs at capacity 1). | `supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers` |
| **Fix 2** (`non_blocking_select_rpc`, unbounded) | Completely defeats bounded-mailbox backpressure under a stalled peer: accepts 1,000 triggers into heap-allocated `JoinSet` tasks even at mailbox capacity 1 (`in_flight_high_water == 1,000`). | `supp_fix2_unbounded_vs_bounded_backpressure` |
| **Fix 2** (`non_blocking_select_rpc`, bounded) | Bounding by pausing `rx.recv()` (`PauseRecvAtCap`) brings the Case 1 deadlock back; bounding by rejecting (`RejectAtCap`) stays deadlock-free but reintroduces load-shedding (`PeerOverloaded`). | `supp_fix2_unbounded_vs_bounded_backpressure` |
| **Fix 2** (`non_blocking_select_rpc`) | Spawned `JoinSet` futures must be `'static` (owned data only): the handler can no longer borrow `&mut ActorState` across the peer RPC `.await`. | Structural Rust/Tokio requirement of `JoinSet::spawn` *(compile-time property; not a runtime test)* |
| **Fix 2** (`non_blocking_select_rpc`) | Replies complete out of order relative to arrival order because `JoinSet::join_next()` yields whichever task finishes first. | Correlation by `req_id` verified in `supp_fix2_select_under_capacity_1_and_burst`; out-of-order completion itself is *(untested)* |
| **Fix 2** (`non_blocking_select_rpc`) | A panicking RPC task in `JoinSet` causes `if let Ok((caller_reply, result)) = joined` (`src/non_blocking_select_rpc.rs`) to drop `caller_reply` silently, so the caller observes `oneshot::RecvError` rather than a typed `RpcError`. | *(untested; directly visible in `src/non_blocking_select_rpc.rs`)* |
| **Fix 3** (`split_async_rpc`, `InlineSend`) | Eliminates Case 1 without `JoinSet` or `'static` tasks, **but** still calls `peer_tx.send(...).await` inline — bringing back Case 2 backpressure deadlocks on both `PeerQuery` sends and (uniquely to split-async) `PeerReply` sends under capacity-1 saturation. | `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` & `supp_fix3_split_async_reply_send_deadlocks_at_capacity_1` |
| **Fix 3** (`split_async_rpc`, `TrySend`) | Breaks the capacity-1 deadlock without spawned tasks, but sheds `PeerQuery` (`PeerOverloaded`) and sheds `PeerReply` (`replies_shed >= 1`), leaving real correlated entries permanently orphaned in the requester's `pending` map (`in_flight_current == 1`) unless paired with a timeout/reaper. | `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` (Part 2a natural 8/50 orphans + Part 2b correlated `#99` proof 50/50) |
| **Fix 3** (`split_async_rpc`, `OffloadSend`) | Resolves both query-send and reply-send capacity-1 saturation with 100% `Ok`, at the cost of reintroducing spawned send tasks (`JoinSet<()>`) and heap buffering of outbound messages (same unbounded-memory caveat as Fix 2 unless capped). | `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` & `supp_fix3_split_async_reply_send_deadlocks_at_capacity_1` |

---

## Stability & Timing Spread (50 Consecutive Runs — Remote Linux KVM Devbox)

Executed 50 consecutive runs of `cargo test --locked -- --nocapture` at commit `b5f1d8c` on the 4-vCPU Linux KVM devbox (`Intel Xeon Platinum 8581C @ 2.10GHz`, `rustc 1.99.1`, `tokio 1.54.2`):

- **Pass rate:** **50 / 50 (100.0%)**, 0 failures, 21 tests per run (1,050 test executions total).
- **Total elapsed wall time (50 runs):** `167.16 s` (`3.34 s` median per full `cargo test` run, including two 3-second real-deadlock proofs running in parallel).

| Test / Metric (Linux x86_64 KVM, 4 vCPUs) | Bound / Guard | Min (ms) | Median (ms) | p95 (ms) | Max (ms) | Notes |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| Full `cargo test --locked -- --nocapture` wall clock | — | 3334.14 | 3343.19 | 3348.94 | 3349.49 | Parallel 3 s deadlock holds dominate |
| `test_inline_mutual_rpc_deadlocks` (elapsed) | 150 ms guard | 151.36 | 151.52 | 151.69 | 151.73 | Sends inside guard: 0.008–0.027 ms |
| `test_bounded_forward_cycle_deadlocks` (elapsed) | 150 ms guard | 151.33 | 151.62 | 151.78 | 151.85 | `external_sends_completed == true` |
| `test_timeout_and_try_reserve_recovers_cleanly` (cycle) | 40..120 ms | 41.25 | 41.41 | 41.58 | 41.61 | Standing checkpoint 50/50; 35 A-err/B-ok, 8 A-ok/B-err, 7 both-err |
| `test_timeout_and_try_reserve_recovers_cleanly` (recovery) | < 30 ms | 0.09 | 0.175 | 0.28 | 0.32 | 50/50 `Ok`; >90× headroom |
| `test_non_blocking_select_resolves_mutual_rpc_without_error` | < 100 ms | 0.20 | 0.32 | 0.47 | 0.67 | Gated overlap proven; 50/50 both `Ok` |
| `supp_case1_real_deadlock_multi_second_and_zero_progress` | 3000 ms hold | 3000.65 | 3001.74 | 3001.92 | 3001.99 | Zero counter change across 3 s |
| `supp_case1_control` (one-directional) | < 150 ms | 0.056 | 0.150 | 0.532 | 0.588 | Cyclic topology, single direction |
| `supp_case1_control` (acyclic both replies) | < 150 ms | 0.040 | 0.107 | 0.229 | 0.453 | Identical `tokio::join!` completion |
| `supp_case1_sequential_schedule_succeeds_deterministically` | < 100 ms each | 0.091 | 0.301 | 0.608 | 0.673 | Deterministic A-then-B on naive pair |
| `supp_case1_timing_interleaving_sensitivity` (20 trials) | 30 ms/trial | 163.00 | 413.77 | 507.21 | 631.96 | 633/1000 deadlocked, 367/1000 ok, 0 undetermined |
| `supp_case2_real_deadlock_multi_second_and_zero_progress` | 3000 ms hold | 3000.53 | 3001.66 | 3001.81 | 3002.03 | Zero counter change across 3 s |
| `supp_case2_control` (capacity 4, both actors) | < 150 ms | 0.086 | 0.157 | 0.278 | 0.375 | Identical `watch` completion |
| `supp_case2_control` (capacity 1, one-directional) | < 150 ms | 0.069 | 0.159 | 0.258 | 0.331 | No reverse cycle |
| `supp_case2_timing_interleaving_sensitivity` (seq / 20 trials) | 30 ms/trial | 0.160 / 413.19 | 0.360 / 508.31 | 0.492 / 627.89 | 0.614 / 634.52 | 820/1000 deadlocked, 180/1000 ok, 0 undetermined |
| `supp_case2_external_traffic_fills_mailboxes` (deadlock / ctrl) | 150 ms guard | 151.27 / 0.086 | 151.37 / 0.147 | 151.52 / 0.251 | 151.56 / 0.263 | Cap 2, `ForwardBatch(1)` + 2 noops |
| `supp_capacity_2_matches_hypothesis` | 150 ms guard | 150.59 | 151.71 | 151.95 | 152.05 | Cap-2 Case 1 & Case 2 concurrent |
| `supp_fix1_unequal_reply_timeouts_deterministic_winner` | 40..75 ms | 41.23 | 41.36 | 41.49 | 41.54 | 50/50 A=`Timeout`, B=`Ok` (40 ms gap) |
| `supp_fix1_bounded_forward` (`try_reserve` cycle / rec) | < 120 / 100 ms | 0.06 / 0.06 | 0.10 / 0.09 | 0.16 / 0.15 | 0.28 / 0.28 | `(3,3)` shed; rec `forwarded=[0]` 50/50 |
| `supp_fix1_bounded_forward` (`timed_reserve_20ms` cycle / rec) | < 200 / 100 ms | 62.76 / 0.15 | 63.86 / 0.25 | 64.04 / 0.38 | 64.25 / 0.47 | `(3,2)`:33, `(2,3)`:15, `(3,3)`:2; rec 4/4 |
| `supp_fix1_rpc_saturated` (`try_reserve` / recovery) | < 120 / 30 ms | 0.06 / 0.05 | 0.10 / 0.06 | 0.19 / 0.11 | 0.25 / 0.29 | 50/50 A=`PeerOverloaded`, B=`Ok` (1000 ms gap) |
| `supp_fix1_rpc_saturated` (`timed_reserve_20ms` / recovery) | < 120 / 30 ms | 21.18 / 0.07 | 21.32 / 0.15 | 21.47 / 0.39 | 21.61 / 0.63 | 50/50 A=`PeerOverloaded`, B=`Ok` (980 ms gap) |
| `supp_fix2_select_under_capacity_1_and_burst` | < 100 ms | 0.24 | 0.355 | 0.48 | 2.31 | 8/8 correlated `Ok` + counters asserted |
| `supp_fix2_backpressure` (unbounded 1k / RejectAtCap / mutual / PauseRecv) | — | 35.79 / 11.17 / 0.13 / 150.43 | 46.20 / 16.30 / 0.20 / 151.52 | 55.34 / 21.34 / 0.31 / 151.67 | 60.00 / 28.15 / 0.36 / 151.76 | High-water 1000 vs 4; PauseRecv deadlocks |
| `supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4` | < 100 ms | 0.16 | 0.22 | 0.33 | 0.39 | Gated overlap proven; zero `JoinSet` |
| `supp_fix3_split_async_cap1` (Inline query / TrySend live / Offload 4×2) | 150 / 100 / 100 ms | 151.38 / 0.06 / 0.30 | 151.59 / 0.11 / 0.475 | 151.72 / 0.18 / 0.63 | 151.80 / 0.26 / 0.86 | Real orphan `#99` 50/50; Offload 8/8 `Ok` |
| `supp_fix3_split_async_reply_send_deadlocks_at_capacity_1` (Inline / Offload) | 150 / 100 ms | 151.38 / 0.13 | 151.60 / 0.255 | 151.73 / 0.41 | 151.82 / 1.88 | Reply-send deadlock 50/50; Offload 4/4 `Ok` |

---

## Representative Verbatim Test Output (`cargo test --locked -- --nocapture`)

Measured on remote `Linux 6.18.65 x86_64` KVM devbox (`Intel Xeon Platinum 8581C`, 4 vCPUs, `rustc 1.99.1`, `tokio 1.54.2`, commit `b5f1d8c`, Run 1 of 50):

```text
running 21 tests
[supp_case1_sequential_schedule_succeeds_deterministically] elapsed=0.445ms | res_a=Ok(ActorA<-pong-from-ActorB#1) | res_b=Ok(ActorB<-pong-from-ActorA#2)
[supp_case1_control_without_cycle_completes_promptly] one_directional_elapsed=0.087ms | acyclic_both_replies_elapsed=0.123ms
test supp_case1_sequential_schedule_succeeds_deterministically ... ok
test supp_case1_control_without_cycle_completes_promptly ... ok
[supp_case2_control_without_cycle_completes_promptly] cap4_both_elapsed=0.155ms | cap1_one_dir_elapsed=0.137ms
test supp_case2_control_without_cycle_completes_promptly ... ok
[supp_capacity_2_matches_hypothesis] elapsed=151.64ms | cap2_case1=(RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 }, RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 }) | cap2_case2=(ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 3, items_sent: 2, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }, ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 3, items_sent: 2, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 })
test supp_capacity_2_matches_hypothesis ... ok
[supp_case2_external_traffic_fills_mailboxes_deadlocks] deadlock_elapsed=151.41ms (cap=2, ForwardBatch(1) + 2 ExternalNoop each) | control_elapsed=0.086ms | ActorA=ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 1, items_sent: 0, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 } | ActorB=ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 1, items_sent: 0, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }
test supp_case2_external_traffic_fills_mailboxes_deadlocks ... ok
[supp_case1_timing_interleaving_sensitivity] trials=20 | deadlocked=5 | succeeded_without_deadlock=15 | undetermined=0 | total_elapsed=163.00ms
test supp_case1_timing_interleaving_sensitivity ... ok
[supp_fix1_bounded_forward_cycle:try_reserve] cycle_elapsed=0.15ms | A(forwarded=[0], shed=[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)]) | B(forwarded=[0], shed=[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)]) | delivered=(A:[0], B:[0]) | recovery_elapsed=0.09ms | recovery(forwarded=[0], shed=[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)], B_total_received=2)
[supp_fix1_bounded_forward_cycle:timed_reserve_20ms] cycle_elapsed=63.80ms | A(forwarded=[0, 3], shed=[(1, PeerOverloaded), (2, PeerOverloaded)]) | B(forwarded=[0], shed=[(1, PeerOverloaded), (2, PeerOverloaded), (3, PeerOverloaded)]) | delivered=(A:[0], B:[0, 3]) | recovery_elapsed=0.38ms | recovery(forwarded=[0, 1, 2, 3], shed=[], B_total_received=6)
test supp_fix1_bounded_forward_cycle_surfaces_peer_overloaded_and_recovers ... ok
[supp_fix1_rpc_saturated:try_reserve] elapsed=0.10ms | caller_a=Err(RpcError::PeerOverloaded) | caller_b=Ok(ActorB<-pong-from-ActorA) | filler=pong-from-ActorB | recovery_elapsed=0.06ms | recovery=Ok(ActorA<-pong-from-ActorB)
[supp_fix1_rpc_saturated:timed_reserve_20ms] elapsed=21.41ms | caller_a=Err(RpcError::PeerOverloaded) | caller_b=Ok(ActorB<-pong-from-ActorA) | filler=pong-from-ActorB | recovery_elapsed=0.33ms | recovery=Ok(ActorA<-pong-from-ActorB)
test supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated ... ok
[supp_fix1_unequal_reply_timeouts_deterministic_winner] elapsed=41.33ms (A=40ms, B=80ms) | caller_a=Err(RpcError::Timeout) | caller_b=Ok(ActorB<-pong-from-ActorA#2)
test supp_fix1_unequal_reply_timeouts_deterministic_winner ... ok
[supp_fix2_select_under_capacity_1_and_burst] elapsed=0.36ms (bound=100ms, cap=1, burst=4x2, correlated) | ActorA=RpcSnapshot { loop_iterations: 12, external_triggers_received: 4, peer_queries_sent: 4, peer_queries_handled: 4, external_triggers_completed: 4, in_flight_current: 0, in_flight_high_water: 3, replies_sent: 0, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 12, external_triggers_received: 4, peer_queries_sent: 4, peer_queries_handled: 4, external_triggers_completed: 4, in_flight_current: 0, in_flight_high_water: 4, replies_sent: 0, replies_shed: 0 }
test supp_fix2_select_under_capacity_1_and_burst ... ok
[supp_fix2_unbounded_vs_bounded_backpressure] N=1000 cap=1 | unbounded(accepted=1000, high_water=1000, drain_elapsed=49.05ms) | RejectAtCap(4)(high_water=4, ok=4, overloaded=996, elapsed=16.28ms; mutual_cap1_ok=0.31ms) | PauseRecvAtCap(1)(deadlocked_elapsed=151.59ms, sent=(1,1), handled=(0,0))
test supp_fix2_unbounded_vs_bounded_backpressure ... ok
[supp_case2_timing_interleaving_sensitivity] sequential_elapsed=0.489ms | trials=20 | deadlocked=16 | succeeded_without_deadlock=4 | undetermined=0 | total_elapsed=509.17ms
test supp_case2_timing_interleaving_sensitivity ... ok
[supp_fix3_split_async_cap1_burst] InlineSend_query_deadlocked=151.48ms | TrySend_4callers=(ok=1,overloaded=3,orphaned=0,live=0.10ms) | real_orphan_proof=(replies_shed=1,in_flight_stuck=1) | OffloadSend_4x2_ok=0.62ms
test supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations ... ok
[supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4] elapsed=0.20ms (bound=100ms, InlineSend, zero JoinSet) | while_gated=(A:sent=1,done=0; B:sent=1,done=0) | caller_a=Ok(ActorA<-pong-from-ActorB#11) | caller_b=Ok(ActorB<-pong-from-ActorA#22) | ActorA=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 1, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 1, replies_sent: 1, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 1, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 1, replies_sent: 1, replies_shed: 0 }
test supp_fix3_split_async_resolves_mutual_rpc_at_capacity_4 ... ok
[supp_fix3_split_async_reply_send_deadlocks_at_capacity_1] InlineSend_reply_deadlocked=151.69ms (queries_handled=(1,1), replies_sent=(0,0)) | OffloadSend_4_ok=0.28ms
test supp_fix3_split_async_reply_send_deadlocks_at_capacity_1 ... ok
[test_bounded_forward_cycle_deadlocks] elapsed=151.68ms (guard=150ms, external_sends_completed=true) | awaiting: ActorA & ActorB to each complete ForwardBatch(4) and receive 4 ForwardedItems (via watch::Receiver::wait_for, zero oneshots) | ActorA=ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 } | ActorB=ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }
test test_bounded_forward_cycle_deadlocks ... ok
[test_non_blocking_select_resolves_mutual_rpc_without_error] elapsed=0.40ms (bound=100ms) | while_gated=(A:sent=1,done=0,inflight=1; B:sent=1,done=0,inflight=1) | caller_a=Ok(ActorA<-pong-from-ActorB#1) | caller_b=Ok(ActorB<-pong-from-ActorA#2) | ActorA=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 1, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 1, replies_sent: 0, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 1, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 1, replies_sent: 0, replies_shed: 0 }
test test_non_blocking_select_resolves_mutual_rpc_without_error ... ok
[test_timeout_and_try_reserve_recovers_cleanly] cycle_elapsed=41.50ms (bound=40..120ms) | standing=(A:sent=1,handled=0,done=0; B:sent=1,handled=0,done=0) | caller_a=Ok(ActorA<-pong-from-ActorB) | caller_b=Err(RpcError::Timeout) | recovery_elapsed=0.16ms (bound=30ms) | recovery=Ok(ActorA<-pong-from-ActorB) | ActorA=RpcSnapshot { loop_iterations: 3, external_triggers_received: 2, peer_queries_sent: 2, peer_queries_handled: 1, external_triggers_completed: 2, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 3, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 2, external_triggers_completed: 1, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 }
test test_timeout_and_try_reserve_recovers_cleanly ... ok
[test_inline_mutual_rpc_deadlocks] elapsed=151.67ms (guard=150ms, external_sends_completed=true, external_sends=0.011ms) | awaiting: both external caller oneshot::Receiver replies (reply_a_rx, reply_b_rx) via tokio::join! after sending both ExternalTriggers inside the 150ms guard | ActorA=RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 } | ActorB=RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 }
test test_inline_mutual_rpc_deadlocks ... ok
[supp_case1_real_deadlock_multi_second_and_zero_progress] hold_elapsed=3001.84ms | awaiting: both caller oneshot::Receiver replies (reply_a_rx, reply_b_rx) | before=(RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 }, RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 }) | after=(RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 }, RpcSnapshot { loop_iterations: 1, external_triggers_received: 1, peer_queries_sent: 1, peer_queries_handled: 0, external_triggers_completed: 0, in_flight_current: 0, in_flight_high_water: 0, replies_sent: 0, replies_shed: 0 })
test supp_case1_real_deadlock_multi_second_and_zero_progress ... ok
[supp_case2_real_deadlock_multi_second_and_zero_progress] hold_elapsed=3000.65ms | awaiting: ActorA & ActorB to each complete ForwardBatch(4) and receive 4 ForwardedItems | before=(ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }, ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }) | after=(ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 }, ForwardSnapshot { loop_iterations: 1, batches_started: 1, items_send_attempted: 2, items_sent: 1, items_shed: 0, items_received: 0, external_noops_received: 0, batches_completed: 0 })
test supp_case2_real_deadlock_multi_second_and_zero_progress ... ok

test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.26s
```

---

## Deviations, Reversible Assumptions, and Design Notes

1. **Standalone crate isolation:** Per the builder brief, this prototype lives in its own `[workspace]` crate at `prototypes/c9_cyclic_rpc_deadlock/` with its own `Cargo.toml`, `Cargo.lock`, and `.gitignore`, modifying nothing outside this directory.
2. **Zero extra dependencies (`JoinSet` instead of `FuturesUnordered`):** Used `tokio::task::JoinSet` with only `tokio` (`rt-multi-thread`, `macros`, `sync`, `time`), matching the prompt's zero-extra-dependency option.
3. **Capacity discrepancy (`2` vs `4` and `1`):** The Hypothesis section cites capacity `2`, while the Implementation Requirements specify capacity `4` for Case 1 / Fix 1 / Fix 2 and capacity `1` for Case 2. The four required tests follow the exact requirements (`4` and `1`), and `supp_capacity_2_matches_hypothesis` plus `supp_case2_external_traffic_fills_mailboxes_deadlocks` additionally verify capacity `2`.
4. **Fix 1 cyclic burst assertion (`>= 1` caller errors, never both `Ok`):** In `test_timeout_and_try_reserve_recovers_cleanly`, we assert a live standing-cycle checkpoint (`peer_queries_sent == 1`, `peer_queries_handled == 0`, `external_triggers_completed == 0` on both actors before the 40 ms timeout fires), each caller receives `Ok` or `Err(RpcError::Timeout | RpcError::PeerOverloaded)`, never both `Ok`, and `cycle_elapsed` is in `[40 ms, 120 ms)`. Requiring *both* callers to error would fail on 86% of runs here (43/50) because the first actor whose 40 ms timer fires returns to `rx.recv()` and answers its peer's waiting `PeerQuery` before the peer's 40 ms timer expires.
5. **Explicit task abort on teardown (`ActorPair::shutdown` + `Drop`):** Dropping external `mpsc::Sender` handles does not close cyclic actor mailboxes because `ActorA` holds `tx_b` and `ActorB` holds `tx_a`, and deadlocked actors never return to `rx.recv()`. `ActorPair` aborts both `JoinHandle`s in `Drop` and awaits their termination in `shutdown()`.
6. **Zero-`oneshot` completion tracking for Case 2:** `naive_bounded_send_cycle` tracks progress via lock-free atomics plus `tokio::sync::watch::Sender<ForwardSnapshot>`, so Reproducer 2 contains zero `oneshot` channels anywhere while still giving tests a real completion condition (`await_forward_cycle_completion`) shared identically with the capacity-4 control.
7. **`req_id` field on `RpcMsg`:** Added `req_id: u64` (with default-0 helper constructors) so bursts in Fix 2 and Fix 3 verify exact per-caller reply correlation.

---

## What Could Not Be Tested Here

- **`current_thread` runtime flavor:** All 21 tests use `#[tokio::test(flavor = "multi_thread", worker_threads = 2)]`; single-threaded `current_thread` scheduling and task-starvation behavior were not tested.
- **Cycles of more than two actors (`N >= 3` rings / arbitrary graphs):** Only 2-actor (`ActorA <-> ActorB`) cycles were tested.
- **Task cancellation and peer failure mid-RPC:** Dropping an external caller's `oneshot::Receiver` mid-flight, aborting one peer mid-RPC, or panicking inside a `JoinSet` RPC task were not tested (only clean shutdown and normal/overloaded paths were tested).
- **Sustained overload / memory ceilings:** `supp_fix2_unbounded_vs_bounded_backpressure` measures a 1,000-request burst under a stalled peer, not sustained long-running overload or OOM behavior.
- **Busy Apple-silicon macOS scheduler and timer coalescing:** All numbers in this file were measured on the remote 4-vCPU x86_64 Linux KVM devbox; local macOS behavior is measured separately by the manager.

---

## Review 1

1. **fixed** — Added `ReleaseGate` inside `non_blocking_select_rpc`'s spawned outbound RPC task (after `peer.send(PeerQuery)` + `record_peer_query_sent()`, never on the main loop's `PeerQuery` path); `test_non_blocking_select_resolves_mutual_rpc_without_error` now observes and asserts `peer_queries_sent == 1`, `external_triggers_completed == 0`, and `in_flight_current == 1` on both actors while held, then releases and asserts both `Ok` within 100 ms.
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
3. **fixed** — Added dispatch-completion tracking and a third `undetermined` bucket to both `supp_case2_timing_interleaving_sensitivity` (counting deadlocked only when both dispatches completed and both actors show `batches_started == 1`, `items_send_attempted > items_sent`, `batches_completed == 0`) and `supp_case1_timing_interleaving_sensitivity` (counting deadlocked only when both dispatches completed and both actors show `external_triggers_received == 1`, `peer_queries_sent == 1`, `peer_queries_handled == 0`, `external_triggers_completed == 0`); restated the refreshed 1,000-trial figures (`82.0%` deadlocked / `0` undetermined for Case 2; `63.3%` deadlocked / `0` undetermined for Case 1).
4. **fixed** — Replaced the synthetic `corr_id: 777` injection in `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` Part 2b with a real correlated `ExternalTrigger #99` on `ActorA` whose real `PeerReply` `ActorB` sheds into `ActorA`'s full mailbox (`replies_shed == 1`), proving `#100` drains cleanly while `#99` stays unresolved after 50 ms and `ActorA.in_flight_current` stays permanently stuck at `1`; updated Part 2a to assert all four callers (`ta1`, `ta2`, `tb1`, `tb2`) and exact 1-to-1 conservation (`orphaned == replies_shed == in_flight_current`).
5. **fixed** — Narrowed the `FINDINGS.md` description of Part 1 of `supp_fix3_split_async_capacity_1_burst_deadlocks_and_mitigations` to a query-send cycle (no reply sent) and added `supp_fix3_split_async_reply_send_deadlocks_at_capacity_1` proving the pattern-specific `PeerReply`-send deadlock (`queries_handled=(1,1)`, `replies_sent=(0,0)` blocked on full capacity-1 mailboxes, unlike `oneshot` replies) along with `OffloadSend` resolving all 4 callers `Ok`.
6. **fixed** — Replaced "deterministic" in `FINDINGS.md` for `supp_fix1_unequal_reply_timeouts_deterministic_winner` and `supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated` with accurate statements specifying the budget gaps (`40 ms` and `980 ms`/`1000 ms`), the scheduling-delay condition, and the `50 / 50` observed rates on the remote Linux KVM machine.
7. **fixed** — Added explicit notes under Product-rule notes for the two `#[allow(clippy::too_many_arguments)]` attributes in `src/` and the two `Mutex::lock().unwrap()` calls in `ForwardStats` (`src/lib.rs`).
8. **fixed** — Added the explicit sentence under Hypothesis 4 clarifying what the `ReleaseGate` in `test_non_blocking_select_resolves_mutual_rpc_without_error` proves (both outbound RPC tasks in flight and unfinished simultaneously) and does not prove (does not hold both `PeerQuery` messages unanswered, because both main loops remain free to answer).
