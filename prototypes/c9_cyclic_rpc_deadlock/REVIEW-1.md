# Review 1 of prototype c9 (code at `8dc3ec0`, findings at `9d9ff93`)

From the manager (who read all of `src/` and `tests/`) and a read-only reviewer on a different tool (Codex, `gpt-6-astra`). Fix or rebut each numbered finding. For each one, add a line to a new "Review 1" section in `FINDINGS.md`: the finding number, `fixed` or `rebutted`, and what changed or why not. Keep the four required tests' names, capacities and bounds. Do not loosen anything. Rerun the 50-run measurement after the changes and refresh the numbers. Print `PUSHED <sha>` after each push and `DONE <sha>` at the end.

Local macOS results so far, for your information (the manager adds its own section to `FINDINGS.md` at the end; do not write it): at `8dc3ec0`, 100 of 100 `cargo test --locked -- --nocapture` runs passed on an 18-core Apple M5 Pro, macOS 26.4, while other agents were using the machine. Fix 1 required test: both callers `Timeout` in 67 runs, A `Timeout` and B `Ok` in 31, A `Ok` and B `Timeout` in 2 (your Linux box: 6, 41 and 3 of 50). Un-barriered case 1: 567 of 2,000 trials deadlocked (28%; yours 61.6%). Both deadlock-hold tests together used 0.00 s user and 0.00 s system CPU over 3.11 s of wall time.

## Must fix

1. **Required test 4 does not establish that the two outbound RPCs overlap** (`tests/cyclic_deadlocks.rs:281`, `src/non_blocking_select_rpc.rs:65`). The barrier sits before the spawn, so B can answer A's query while B's own outbound task has not yet been polled, and every assertion still passes. The prompt says "at the exact same instant". Add a test-controlled gate so the test observes, while it is held, that both actors have `peer_queries_sent == 1` and `external_triggers_completed == 0`, then releases it and requires both `Ok` within the 100 ms bound. Do not put the gate on the `PeerQuery` path of the main loop: that would block the loop the fix exists to keep free. Say in the findings what state the gate proves.

2. **Required test 3 does not show that the cycle was broken by the timeout** (`tests/cyclic_deadlocks.rs:193-240`). Keep "at least one caller errs" (your deviation 4 is accepted as the honest assertion, and the both-callers-err reading of the prompt is recorded as false on most runs), and add:
   - assert each caller's result is `Ok(..)` or `Err(Timeout | PeerOverloaded)`, never both `Ok`;
   - assert `cycle_elapsed >= 40 ms`, so resolution cannot have come from scheduling luck before the reply timeout;
   - assert from the counters that both queries were sent (`peer_queries_sent`) before the cycle resolved;
   - a supplementary test with unequal reply timeouts (for example A 40 ms, B 80 ms) asserting the deterministic outcome A `Timeout`, B `Ok`, to show that who fails is decided by which timer fires first.

3. **Required test 1: the trigger sends sit outside the 150 ms guard** (`tests/cyclic_deadlocks.rs:66-73`). The prompt says to wrap the simultaneous trigger calls in the guard. Move the two sends inside it, and keep an assertion that the sends themselves completed (as test 2 does with its flag), so the timeout cannot come from the test's own send.

4. **The prompt's title promises three prevention patterns; two are built** (your deviation 7). Build the third the takeaway names: split asynchronous request and response messages (a `PeerQuery` carrying a correlation id, the answer coming back as an ordinary mailbox message, a pending map in the actor, no inline `oneshot` wait and no `JoinSet`). Supplementary tests:
   - simultaneous mutual triggers at capacity 4 both succeed (gate it the same way as finding 1);
   - the same pattern at capacity 1 under a burst from both sides. The reply now travels through the peer's bounded mailbox with `send().await`, so this pattern may bring back the case 2 backpressure cycle. Find out and report which: a deadlock here is a valid result, not a failure to fix. If it deadlocks, show what removes it (`try_send`, a reserved permit, or handing the reply send to a task) and what that costs.

## Should fix

5. **Fix 2's cost is asserted nowhere** (`src/non_blocking_select_rpc.rs:71`). Add a supplementary test that stalls the peer (a gate), sends N external triggers (N well above the mailbox capacity, for example 1,000 at capacity 1) and reports the high-water mark of in-flight RPC tasks and how many triggers the actor accepted while the peer was stalled. This measures whether Fix 2 defeats mailbox backpressure. Then show one bounded variant (a cap on `pending_rpcs.len()` or a semaphore) and say what the actor does at the cap, and whether the cap brings the deadlock back.

6. **`supp_fix2_select_under_capacity_1_and_burst` proves eight replies, not correlation** (`tests/cyclic_deadlocks.rs:943`). The counters are only printed and every reply string is identical. Give each request a unique id that comes back in its reply, assert each caller got its own, and assert the counters.

7. **Case 2 has no un-barriered sensitivity measurement**, although `FINDINGS.md` says it is guaranteed "once both actors concurrently enter". Add the case 2 twin of `supp_case1_timing_interleaving_sensitivity` and report the deadlock rate. Also add one variant where independent external traffic fills the two mailboxes while each actor is forwarding: hypothesis 2 says "external traffic fills both mailboxes", and the reproducer has only the peers filling each other.

8. **`supp_case1_timing_interleaving_sensitivity` is a measurement, not a proof** (`tests/cyclic_deadlocks.rs:529`): it passes with any split. Say so in the findings, and add the deterministic non-deadlocking schedule beside it (trigger A, await its reply, then trigger B: both succeed on the naive pair).

9. **`supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated` depends on scheduling** (`tests/cyclic_deadlocks.rs:847`). The three-party barrier fills B's mailbox but does not keep it full until A tries to reserve: if A is delayed, B's 40 ms timeout can fire first and B drains the filler. It passed 100 of 100 here, so this is a robustness point: either coordinate the reservation explicitly or state the dependence.

10. **`supp_fix1_bounded_forward_cycle_...` asserts shedding and progress, not which items arrived** (`tests/cyclic_deadlocks.rs:718`). Assert the exact delivered and shed sequence numbers on both sides. State in the findings, as a cost of Fix 1, that a timed reserve stalls the actor's loop for one budget per shed item (about 3 x 20 ms here), so the stall grows with the batch.

## Put in FINDINGS.md

11. A section "What each fix costs", with each line pointing at the test that shows it or marked untested: stale queries are still handled after the caller timed out (wasted work, and a side effect if the query is not idempotent); in a symmetric cycle Fix 1 fails one or both callers every time and adds the full reply timeout as latency; `try_reserve` sheds on a healthy one-directional burst; Fix 2 needs owned (`'static`) state in the spawned future, so the handler can no longer borrow actor state across the await, and replies complete out of order; a panicking RPC task drops the caller's reply sender silently (`src/non_blocking_select_rpc.rs:97`).
12. Label every number with the machine it came from, as now, and keep the remote numbers apart from any the manager adds.
13. Under "What could not be tested": the `current_thread` runtime flavour, more than two actors in a cycle, cancellation and peer failure mid-RPC, sustained overload.
