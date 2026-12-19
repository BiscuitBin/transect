# Review round 2 — commit `ecc2923`

For the builder. Round 1 is accepted: no assertion was loosened, the new ractor citations all check out, and the second reviewer found no blocker. This round is small. Fix or rebut each item, add a "Review round 2" section to `FINDINGS.md` with the same `fixed` / `rebutted` / `recorded` dispositions, rerun, push, and print `DONE <short sha>`. Leave `## Local macOS results (manager)` as `Pending.`; the manager fills it after you finish.

Local macOS rerun of `ecc2923` by the manager: `cargo test --locked` 15 passed, 0 failed; 100 of 100 repeated runs passed; `panic_abort_probe` exits 0 under unwind and 134 under `panic="abort"`, as on Linux. One difference worth knowing before you word B3: across those 100 local runs the caller-view tally had `where_is_none = 0` in 22 runs and `send_err = 0` in 90 runs, while `sender_error` was at least 1 in every run and `timeout` was 0 in every run. So the three failure modes are sampled, not guaranteed to appear.

## Items

- **B1 — `poll_until` and `poll_until_yielding` still accept a late success (should-fix).** `tokio::time::timeout` polls the wrapped future before its timer, so a predicate that completes after the deadline is still accepted. Check elapsed time before accepting a success in both helpers, and correct assumption 3 ("fails immediately").
- **B2 — the squatter test shows the outcome but not the cause, and depends on winning a race (should-fix).** Keep `competing_name_registration_during_respawn_terminates_supervisor` as the un-hooked probe that the window is reachable, and say in the findings that it is schedule-dependent (it fails if the squatter never wins within the deadline). Add a second, deterministic test that proves the cause and the skipped hook:
  - hold the supervisor's respawn behind a test-only gate (for example an optional `Arc<tokio::sync::Notify>` or semaphore in `PoolSupervisorArgs`, awaited in the `ActorFailed` branch before `spawn_linked`); crash the worker; wait until `where_is(name)` is `None`; spawn the competing actor under the name and require that to succeed; release the gate;
  - spawn `PoolSupervisor` linked to a small observer actor in the test that records the `SupervisionEvent` it receives from `PoolSupervisor`, and assert the event kind and that its reason names the already-registered error;
  - record whether `PoolSupervisor::post_stop` ran (for example an `Arc<AtomicBool>` in the args) and assert what you observe.
  Then label each part of finding 1 as measured or read accordingly.
- **B3 — the caller guidance overstates (should-fix).** `FINDINGS.md` says a caller "must retry on all three transient failures" and reports zero timeouts. Reword so it separates what was observed from what a caller has to handle: zero `Timeout` is a measured count on these runs, not a guarantee; a `None` from `where_is` is not always transient (after `stop()`, `kill()` or the supervisor's own death the name stays absent); a different actor type holding the name gives `InvalidActorType`; and the tally is a sample whose branches may all be zero in a given run (see the local numbers above). Apply the same wording to the Summary and the verdict table.
- **B4 — the dropped cast (note).** The test measures that `cast` returned `Ok(())` and that the key is absent on the replacement. That the old worker never handled it rests on FIFO order and mailbox teardown, which is read from source: label it so and cite `ractor-0.16.6/src/actor/actor_cell.rs:79-92` (check the lines).
- **B5 — keep the raw remote output (note).** Commit the remote output for the final commit under `prototypes/c4_ractor_registry/logs/`: the `cargo test --locked -- --nocapture` run, the repeated-run check, and both `panic_abort_probe` runs, each with the commit sha, `uname -a`, CPU model and core count in its first lines. Quote from those files in `FINDINGS.md`. Say "0 unexpected cross-test collisions" rather than "0 registry collisions", since two tests create collisions on purpose.

## Reviewer findings (Codex `gpt-6-astra`, read-only, static, second pass; verbatim)

1. **should-fix — A3 — `src/lib.rs:352`:** Still accepts late success; likewise line 381. Tokio polls the wrapped future before its timer (`tokio/src/time/timeout.rs:215–221`). The wrapper fixes pending predicates, but “fails immediately” remains false. **Fix:** check elapsed time before accepting success; qualify executor-stall guarantees.

2. **should-fix — A5 — `src/lib.rs:1429`:** The squatter is not guaranteed to win within five seconds. Correct behavior under another schedule can fail this test. Attempt counts improve diagnostics, not determinism. **Fix:** gate respawning in the test until the competing registration succeeds. The identity-filter portion of A5 is genuinely fixed.

3. **should-fix — M1/A9 — `FINDINGS.md:140`:** Caller guidance omits `Timeout`, which remains possible under scheduling delays. Absence also need not be transient after stop/kill or supervisor failure; another message-type owner can produce `InvalidActorType`. **Fix:** distinguish observed crash outcomes from exhaustive caller handling. Summary/table “zero Timeouts” is supported **as a measured count**, not a guarantee.

4. **note — M1 — `src/lib.rs:1375`:** M1’s requested implementation is present, but every transient-error counter may remain zero. The saved macOS run actually passed with `where_is_none=0`, `send_err=0`. Six-generation recovery is real; coverage of each failure branch is probabilistic. **Fix:** describe the tally as sampling; use controlled cases for guaranteed branch coverage. The zero-timeout assertion can fail under load.

5. **note — A5/M5 — `FINDINGS.md:8`:** The cited source supports “without running `post_stop`.” The test observes neither that hook nor the supervisor’s actual error; unrelated supervisor death followed by squatter registration could satisfy its assertions. **Fix:** explicitly separate measured termination/ownership from source-derived cause/hook behavior, or record the error and hook invocation.

6. **note — M2/M5 — `FINDINGS.md:10`:** M2’s requested assertions are implemented, but absence in a fresh replacement does not independently prove the old worker never handled `Put`. FIFO execution and mailbox teardown supply that conclusion. **Fix:** label the mechanism as source-derived and cite `actor/actor_cell.rs:79–92`; retain the measured acceptance/absence claim.

7. **note — M5/A7 — `FINDINGS.md:99`:** Labels/counts are corrected, but the remote 20-run result still lacks supporting captured output here. “0 registry collisions” also needs qualification because this suite deliberately creates collisions. **Fix:** retain the corresponding log and say “0 unexpected cross-test collisions.”

8. **note — `FINDINGS.md:234`:** **M3, M4, A1, A2, A4, A6, A8, A10:** dispositions supported; no fix needed. A1/A2 contain substantive stronger assertions, not cosmetic renames. No original behavioral assertion was loosened. **Wrong new ractor citations: none.** M5 remains partial for the distinctions above; A9’s explicit `ActorFailed` scope is corrected.

- **PROVES** `primary_cache_recovers_after_worker_panic_and_preserves_supervisor` — original assertions retained; polling and first-success timings now distinguished.
- **PROVES** `supervisor_traps_actor_terminated_without_crashing` — exact child, boxed map, reason, counts, and supervisor survival.
- **PROVES** `worker_kill_emits_actor_terminated_with_boxed_state_and_killed_reason` — substantive payload assertions establish running-kill behavior.
- **PROVES** `supervisor_handles_repeated_consecutive_crashes` — five distinct replacements, exact counts, clean state.
- **PROVES** `queued_rpc_behind_crash_returns_sender_error` — strict admitted-call `SenderError`; retained `<1s` wall-clock assertion remains load-sensitive.
- **PROVES** `rpc_to_already_stopped_worker_returns_send_err` — establishes `Stopped` before requiring exact `SendErr`.
- **PARTLY** `cast_queued_behind_crash_returns_ok_and_is_silently_dropped` — proves acceptance and replacement-state absence; nonexecution/drop mechanism additionally relies on source.
- **PROVES** `default_supervisor_stops_itself_when_child_crashes` — supervisor completion, stopped status, and absent name.
- **PROVES** `default_supervisor_stops_itself_when_child_stops_cleanly` — same negative control for clean termination.
- **PROVES** `supervisor_ignores_actor_failed_from_non_current_linked_child` — child join follows synchronous notification; supervision is polled before ordinary messages (`actor/actor_cell.rs:178–185`). Thus the subsequent restart-count reply establishes event processing on this `current_thread` runtime.
- **PROVES** `multi_thread_runtime_crash_recovery_without_registry_race` — ten successful clean recoveries under exclusive name ownership.
- **PARTLY** `caller_resumes_rpc_traffic_through_crashes_without_consulting_supervisor` — genuine successful RPCs on all six generations; transient branches are sampled, and timeout absence is schedule-dependent.
- **PARTLY** `competing_name_registration_during_respawn_terminates_supervisor` — proves stopped supervisor plus squatter ownership when the race wins; not exact failure cause or skipped hook.
- **PROVES** `panic_abort_probe` — recorded runs show recovery under unwind and the actual worker panic aborting the process under abort.