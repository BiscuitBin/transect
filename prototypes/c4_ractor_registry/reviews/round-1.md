# Review round 1 — commit `de15e4f`

For the builder. Fix or rebut every item below; a rebuttal needs evidence (a test, or a ractor `file:line`). Do not loosen any existing assertion. When done, add a section "Review round 1" to `FINDINGS.md` listing each item id with `fixed` / `rebutted` / `recorded` and one line of why, rerun `cargo test -- --nocapture`, refresh the quoted output in `FINDINGS.md`, push, and print `DONE <short sha>`.

Where an item asks what ractor does in a case the prompt did not cover, the job is to **observe and record it with a test that asserts what was observed**, not to make the prototype robust. A surprising or unwelcome behaviour is a finding.

Local macOS rerun of `de15e4f` by the manager: `cargo test --locked` 8 passed, 0 failed; 100 of 100 repeated runs passed. The manager adds the local results to `FINDINGS.md` after you finish; leave a heading `## Local macOS results (manager)` with the body `Pending.` for it.

## Manager items

- **M1 — caller's view through a crash is untested (should-fix).** The fourth clause is "callers looking up actors by name … resume `call` traffic after recovery". Every test waits on `GetRestartCount` before it looks the name up again, so no test shows what an ordinary caller sees. Add a multi_thread test with a caller task that loops `ractor::registry::where_is(name)` then `call(Get)` with the RPC timeout, never consulting the supervisor, while the worker is crashed N times. Tally the outcomes by category (`where_is` returned `None`; `Err(SendErr)`; `Ok(SenderError)`; `Ok(Timeout)`; `Ok(Success)`), assert there is no `Timeout`, assert successful calls resume after every crash, and print the tally. State in the findings what a caller has to handle.
- **M2 — a cast queued behind the crash (should-fix).** `cast(Put)` sent after `cast(SimulateCrash)` on the same ref: assert what `cast` returns and that the value is absent after recovery. If `cast` returns `Ok(())` for a message that is then dropped, say so plainly in the findings: it is the difference between a cast and a call that a reader will care about.
- **M3 — negative control for the override (should-fix).** `FINDINGS.md` says the default `handle_supervisor_evt` stops the supervisor on either event. That is read from `actor.rs:350-364`, not measured. Add a supervisor type that does not override `handle_supervisor_evt`, crash its child, and assert what happens to the supervisor and to the child's name. This makes "overriding is essential" a measured claim.
- **M4 — `panic = "abort"` is testable outside the harness (optional).** "What Could Not Be Tested" item 1: an example binary run with `cargo run --example <name> --config 'profile.dev.panic="abort"'` can show whether the process dies instead of delivering `ActorFailed`. Do it if it is cheap (one small example, the command and its exit status quoted in the findings); otherwise leave the claim labelled as read from source.
- **M5 — labels on every number.** Each figure in the findings must say whether it was measured (and on which machine) or read from source or documentation. Claims read from ractor's source are fine, but mark them "read" with the `file:line`.

## Reviewer findings (Codex `gpt-6-astra`, read-only, static; verbatim)

The manager checked A2 and A8 against the ractor 0.16.6 source and agrees with both.

A1. **should-fix — `src/lib.rs:680`:** The queued-RPC test accepts `SendErr`, which proves rejection before enqueue, not disposal of an already queued reply port. On this `current_thread` runtime, both sends occur before yielding, so require `Ok(CallResult::SenderError)`. The `<1s` assertion meaningfully excludes the 2s timeout; the accepted alternative weakens the evidence.

A2. **should-fix — `FINDINGS.md:149`, `src/lib.rs:739`:** The claimed kill payload is wrong for this test. Killing a running worker follows ractor `actor.rs:953–955`, returning through `932` and `832–836` with **`Some(BoxedState)`**, not `None`. The cited `838–843` describes the separate `ActorErr::Cancelled` branch. Assertions at `753–758` check counts/liveness but discard the payload. Record and assert termination state/reason; correct the write-up and comment.

A3. **should-fix — `src/lib.rs:276`:** `poll_until` accepts success before checking elapsed time; an awaited predicate can succeed after the five-second deadline. Thus FINDINGS.md:180’s “any deadline expiry fails … immediately” is false. Wrap the complete polling loop in a timeout. This weakens deadline enforcement, not the recovery predicates themselves.

A4. **note — `src/lib.rs:349`:** The primary test satisfies all five prompt steps: spawn `358`; registry lookup and Put/Get `368–385`; real handler panic `390` → `67`; distinct running replacement plus exact count `399–416`; fresh lookup and successful RPC returning `None` `434–442`. `cache_get` supplies the timeout at `316`. The `>=1` poll is **not** a loosened pass condition because exact equality follows. ID equality at `453` is tautological, but original-reference RPCs, `Running`, and the unfinished handle establish survival. No additional test needed.

A5. **should-fix — `src/lib.rs:205`:** Respawn failure escapes through `?`, terminating the supervisor; ractor propagates handler errors at `actor.rs:979–981`, and skips `post_stop` on failure at `912–915`. A competing registration during the released-name window can trigger this. Also, the `ActorFailed` branch never verifies that `who` is `current_worker`; another linked child’s failure attempts a duplicate registration. Add identity filtering and a forced-respawn-failure test; explicitly document or handle escalation.

A6. **should-fix — `FINDINGS.md:107`:** All three recovery rows measure **crash-send to polling detection**, including scheduling, supervisor RPCs, and polling sleeps—not panic-to-restart latency or time to the first successful recovered RPC. Timers stop at `lib.rs:411,586,816`, before recovered Get succeeds. The ~2.3–2.9ms samples can be polling-dominated; exact attribution to Linux slack and the “first poll” claim lack instrumentation. Relabel the measurements or timestamp recovery and successful RPC separately.

A7. **note — `FINDINGS.md:110`:** The quoted `0.03s` measures test-harness execution, not full Cargo command wall time. `0.93s` supports the build-phase label; `10.09s`, earlier latency samples, and ten-run stability have no corresponding captured output here. The lockfile contains **60 packages: 59 dependencies plus this crate**. Clarify labels and retain supporting logs.

A8. **note — `FINDINGS.md:134`:** Child shutdown is not unconditionally guaranteed by `stop_children_and_wait`: ractor `actor/supervision.rs:178,194–197` ignores inner timeout errors. Passing tests separately establish registry removal at `lib.rs:342–345`; that is narrower than guaranteed child completion. Qualify the claim or explicitly check child shutdown results with a delayed-child test.

A9. **note — `FINDINGS.md:179`:** Recovery covers `ActorFailed` only; stop/kill deliberately leave the name absent. This follows the implementation requirements but limits the broad hypothesis wording. Decision-relevant gaps are caller lookup/send races during recovery, contested names/failed startup, and restart storms. Add a caller retrying through a crash without consulting restart counts, plus failure-injection coverage. Distributed behavior is explicitly excluded; exotic panic payloads and large benchmarks are peripheral to this hypothesis.

A10. **note — `FINDINGS.md:190`:** Remaining cited locations match: ractor `registry.rs:20,113`, `actor/actor_properties.rs:177`, `actor.rs:509–520`, `actor/actor_cell.rs:339–350`, and `errors.rs:156–157`. `actor.rs:795–811` supports the startup-error path but does not establish the whole pre/post-start comparison; add `813–821`, `862–875`, and `1140–1148`. The materially wrong citation application is the kill claim in finding 2.

Static verdicts; tests were not rerun:

- **PROVES** `primary_cache_recovers_after_worker_panic_and_preserves_supervisor` — all five steps; old-worker substitution excluded.
- **PROVES** `supervisor_traps_actor_terminated_without_crashing` — graceful-exit notification, unregistration, and original-supervisor survival.
- **PROVES** `supervisor_handles_repeated_consecutive_crashes` — five distinct replacements, exact counts, and clean state.
- **PROVES** `where_is_wrong_message_type_returns_invalid_actor_type_without_crashing_worker` — exact rejection plus successful traffic to the original worker.
- **PARTLY** `queued_rpc_behind_crash_fails_fast_with_sender_error` — excludes timeout but accepts failure before enqueue.
- **PROVES** `duplicate_registered_name_is_rejected_globally` — exact duplicate-name rejection; process-wide scope additionally follows from the static registry.
- **PARTLY** `worker_kill_emits_actor_terminated_not_actor_failed` — proves event classification and survival, not the claimed payload.
- **PROVES** `multi_thread_runtime_crash_recovery_without_registry_race` — ten distinct, clean recoveries with exact counts; does not establish immunity to competing registrations.
## Manager notes on the reviewer findings

- **A1:** split it if that is cleaner: one test that requires `Ok(CallResult::SenderError)` for a call queued behind the crash, and one that requires `Err(SendErr)` for a call to a ref already `Stopped`. If the first is not deterministic on `current_thread`, show the evidence.
- **A2:** record the `ActorTerminated` payload the supervisor actually receives (whether the boxed state is present, and the reason string) for `stop()` and for `kill()`, and assert it. Correct the claim and the citation.
- **A5:** this is an observe-and-record item. Filter `ActorFailed` on the current worker's id, then add a test in which the name is taken by another actor during the window between the old worker's unregistration and the supervisor's respawn (for example a task on a multi_thread runtime that keeps trying to spawn under that name), and assert what happens to the supervisor and to the name. If you cannot make the squatter win within a deadline, say how many attempts were made. Do not add restart-intensity logic.
- **A6:** relabel the three rows as "crash sent to recovery observed by polling". If you want a tighter figure, poll with `tokio::task::yield_now()` instead of the 1 ms sleep in the measuring loops and time to the first successful `Get` on the new worker as a second column. Remove the attribution to Linux timer slack unless you instrument it.
- **A7:** fix the labels; the manager will add the local logs.
