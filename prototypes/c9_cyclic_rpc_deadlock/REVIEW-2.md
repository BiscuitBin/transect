# Review 2 of prototype c9 (code at `1d1f02d`, findings at `40dbc58`)

Second round, from the manager (who read the whole diff) and the same read-only reviewer (Codex, `gpt-6-astra`). Review 1's findings 1, 3, 5, 6, 8, 10, 11, 12 and 13 are accepted as fixed. Six points remain. Fix or rebut each, add a "Review 2" section to `FINDINGS.md` in the same form as "Review 1", rerun the 50-run measurement, and refresh the numbers. Keep the four required tests' names, capacities and bounds. Print `PUSHED <sha>` after each push and `DONE <sha>` at the end. This is the last round: where a point cannot be settled cheaply, narrow the sentence in `FINDINGS.md` to what the tests show and say so.

Local macOS so far, for your information (do not write a macOS section): at `40dbc58`, 100 of 100 parallel and 50 of 50 serial (`--test-threads=1`) runs of the 20 tests passed on the 18-core Apple M5 Pro.

## Must fix

1. **Required test 3 samples the counters after the cycle has resolved** (`tests/cyclic_deadlocks.rs:234-270`). If B is descheduled after the entry barrier for longer than A's 40 ms, A sends, times out and returns to its loop; B then sends and gets A's answer; every assertion passes, with no mutual wait ever having existed. Add a checkpoint taken while the cycle is standing: wait until both actors have `peer_queries_sent == 1`, then assert, before the first timeout can have fired, that both have `peer_queries_handled == 0` and `external_triggers_completed == 0`. Then keep the existing assertions. Correct `FINDINGS.md` line 49 to say what is now proven.

2. **`RpcStats::publish` can publish an older snapshot over a newer one** (`src/lib.rs`, `publish`: it snapshots the atomics and then calls `send_replace`; the actor task and its spawned `JoinSet` tasks publish concurrently). A `wait_until` can then hang although the counters satisfy its predicate. This cannot make a deadlock test pass falsely, because those assert on fresh atomics, but it can fail a test falsely. Build the snapshot inside the `watch` update (for example `send_modify`), in `ForwardStats` too.

## Should fix

3. **`supp_case2_timing_interleaving_sensitivity` counts any 30 ms expiry with no completed batch as a deadlock** (`tests/cyclic_deadlocks.rs:833-841`), including a trial where a dispatch or a batch never started. Count a trial as deadlocked only when both dispatches completed and both actors show `batches_started == 1` with a send attempted and not completed (`items_send_attempted > items_sent`); count anything else in a third bucket, `undetermined`, and print it. Do the same in the case 1 twin if any outcome there is unclassified. Restate the 87.1% figure accordingly.

4. **The `TrySend` part shows a reply being shed, not a pending entry being orphaned** (`tests/cyclic_deadlocks.rs:1898-1948`): the injected `PeerQuery` uses `corr_id: 777`, which matches no pending entry. Drop a real correlated reply instead: a real `ExternalTrigger` on A whose query B answers into A's full mailbox, then assert the reply was shed, A's caller is still unresolved after a wait, and A's `in_flight_current` stays at 1 after A's mailbox has drained. In part 2a, assert the outcome of all four callers, not one of them. If you cannot build the orphan deterministically, change `FINDINGS.md` lines 91 and 110 to "a credible risk visible in the code, not demonstrated".

5. **The split pattern's capacity-1 deadlock is a query-send cycle caused by inline sends plus external triggers filling the mailboxes** (`tests/cyclic_deadlocks.rs:1736-1802`); no reply is ever sent in it. Narrow `FINDINGS.md` line 88 to say that. Then add the case that is specific to this pattern: both actors are answering the other's query (each is inside `peer_tx.send(PeerReply).await`) while both capacity-1 mailboxes are full, so the reply itself is what blocks. With `oneshot` replies the answer can never block on a mailbox; show whether it can here. A deadlock is a valid result.

6. **"Deterministic" is too strong in two places.** `supp_fix1_unequal_reply_timeouts_deterministic_winner` and the reworked `supp_fix1_rpc_surfaces_peer_overloaded_when_mailbox_saturated` still depend on the two actors being scheduled within the gap between the two budgets (40 ms, 980 ms). Keep the tests. In `FINDINGS.md` (lines 57 and 239) describe them as the outcome whenever scheduling delay stays under that gap, give the gap, and report the observed rate.

## Put in FINDINGS.md

7. Under the product-rule notes: `src/` uses `#[allow(clippy::too_many_arguments)]` twice (the product forbids `allow` and accepts only `#[expect(..., reason = ...)]`) and `Mutex::lock().unwrap()` in `ForwardStats` (the product rejects the panic family outside tests).
8. One sentence under hypothesis 4 saying what the gate in required test 4 does and does not prove: both outbound tasks were in flight and unfinished at once; it does not hold both peer queries unanswered, because the main loops stay free to answer, which is the point of the fix.
