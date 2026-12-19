# Codex review of `fb857f9` (second pass, narrow)

Reviewer: `codex exec -m gpt-6-astra -s read-only`, run by the manager on 2026-12-18 against commit `fb857f9`. Scope: the tests added or changed after the first review, and the headline claims built on them. Read-only: it ran no build and no test. The text below is the reviewer's output word for word, except that local absolute paths were shortened to repository-relative paths and `~/.cargo/registry/src/<index>/`.

---

Read-only review of `fb857f9`; no files changed or builds/tests run. `K/` below denotes the supplied kameo 0.22.2 source directory.

1. **Medium — The timeout tests can pass without clearing an established wedge.**  
   [tests/rest_for_one.rs:524](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:524), [src/lib.rs:642](prototypes/c3_kameo_rest_for_one/src/lib.rs:642), `K/request/ask.rs:225`: Worker starts polling its 50 ms reply timeout **before** the test releases Session. Scheduling delays could let it expire while Session remains in `HoldUntil`, or before the supervisor coordinates shutdown. Worker then becomes idle, ordinary recovery succeeds, and every assertion passes.

   **Smallest fix:** require the restart signal to be queued while Worker’s upstream reply remains pending, before timeout expiry. Until then, [FINDINGS.md:28](prototypes/c3_kameo_rest_for_one/FINDINGS.md:28) should distinguish “timeout error followed by recovery” from experimentally proving that timeout clears an established wedge. Source inspection does support that mechanism.

   The reported ~52 ms is valid **gate-release-to-generation-2-response elapsed time**, measured at `tests/rest_for_one.rs:539` and `:560`. It includes the remaining 50 ms timeout, scheduling, restart and probing; it does not isolate restart latency.

2. **Low — Restart-limit teardown is asserted, but its claimed stop reason is only printed.**  
   [tests/rest_for_one.rs:1122](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:1122) formats `get_shutdown_result()` without asserting it. An unexpected supervisor panic causing the same tree teardown could satisfy the remaining assertions.

   **Smallest fix:** assert `Ok(LinkDied)` with Session’s ID and the nested panic reason. The quoted output at `FINDINGS.md:149` does show the expected reason for that run; the defect is in the regression assertion.

3. **Low — The claim that graceful shutdown would remain blocked is incorrect for supervisor shutdown.**  
   [tests/rest_for_one.rs:467](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:467) says graceful shutdown would also wait on Worker. But stopping the responsive supervisor reaches `K/actor/spawn.rs:257`; `ActorBehaviour::shutdown(self)` at `K/actor/kind.rs:463` drops its coordination state and retained Session receiver. That drops the queued reply sender, releasing Worker.

   **Smallest fix:** remove that parenthetical or distinguish stopping Worker alone from stopping the supervisor. This is external intervention, not spontaneous recovery.

4. **Low — C4’s indefinite-wait defect is fixed, but the strict deadline guarantee remains overstated.**  
   [tests/rest_for_one.rs:33](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:33) promises never to accept a late response. Tokio polls the inner future before checking its timer (`tokio-1.54.2/src/time/timeout.rs:216`), so a ready response can win after the deadline.

   **Smallest fix:** soften the comment to describe a Tokio timeout, or explicitly check the deadline before accepting the successful snapshot. The original unbounded pending-ask problem is resolved.

5. **Low — Accepted C7 still omits restart-window reset.**  
   The earlier review explicitly included window reset at [reviews/codex-e314af7.md:78](prototypes/c3_kameo_rest_for_one/reviews/codex-e314af7.md:78). The new test exercises two crashes within a 60-second window (`tests/rest_for_one.rs:1083`); neither the accepted-resolution row (`FINDINGS.md:174`) nor the limitations (`FINDINGS.md:200`) records reset as untested.

   **Smallest fix:** add restart-window reset to the limitations and qualify C7’s resolution.

The no-timeout arrangement itself is sound. `tests/rest_for_one.rs:378` establishes Session’s hold; `:381` queues `CrashNow`; `src/lib.rs:635` enqueues Worker’s `GetToken`, then signals readiness and immediately awaits its reply at `:642`. The test releases Session at `tests/rest_for_one.rs:400`. There is no remaining gate obstructing recovery. The 64-slot Worker mailbox (`src/lib.rs:756`) is nowhere near full, and `enqueue()` sends before returning its reply future (`K/request/ask.rs:217`); it adds no acknowledgement barrier.

**“Permanently” is supported by source, meaning indefinitely without intervention—not by the finite observation alone.** The supervisor retains Session’s receiver until Worker dies (`K/actor/kind.rs:258`, `:332`); Worker cannot process its queued restart signal while awaiting the reply (`K/actor/spawn.rs:524`); the reply has no deadline (`K/request/ask.rs:228`). The shutdown closure only enqueues a signal (`K/supervision.rs:664`). There is no automatic timeout, abort or retry that breaks this cycle. Dropping Worker’s external caller does not cancel its running handler.

The trigger distinctions are:

- **(a) Session panics handling Worker’s own ask:** no wedge from this request. The handler’s reply sender is dropped (`K/message.rs:543`), producing `ActorStopped` (`K/error.rs:330`) and releasing Worker. There is no dedicated Worker-originated test of this case; direct `ask(CrashNow)` assertions cover the caller error.
- **(b) Session panics on an earlier message:** wedges when Worker’s queued ask has no deadline. This is the arrangement covered by all four upstream-ask tests.
- **(c) Worker sends after Session dies:** can produce the same wedge if the **old Worker** sends before consuming its restart signal. The retained receiver still accepts messages (`K/mailbox.rs:177`). This timing is not tested. A replacement Worker asking during replacement Session startup does not establish the same cycle.

No further unsupported numeric test results stood out: `FINDINGS.md:139` through its subsequent diagnostic lines contain the reported timings, counts and outcomes. Indefinite persistence, internal coordination state and the implementation mechanisms are source deductions, not directly measured states. Apart from the qualifications above, the table’s substantive verdicts are supported.

Per-test verdicts below distinguish the asserted behavior from stronger documented claims:

- `rest_for_one_in_flight_upstream_ask_without_timeout_permanent` — **proves its claim** of bounded non-recovery in the intended arrangement; permanence is source-derived (`tests/rest_for_one.rs:405`, `:457`).
- `rest_for_one_in_flight_upstream_ask_without_timeout_transient` — **proves its claim**, with the same qualification (`tests/rest_for_one.rs:485`, shared assertions at `:405`).
- `rest_for_one_in_flight_upstream_ask_with_reply_timeout_permanent` — **could pass vacuously** as proof of clearing an established wedge (`tests/rest_for_one.rs:535`, `:548`).
- `rest_for_one_in_flight_upstream_ask_with_reply_timeout_transient` — **could pass vacuously** for the same reason (`tests/rest_for_one.rs:592`, shared helper at `:496`).
- `rest_for_one_restarts_worker_before_old_on_stop_completes` — **proves its claim**: generation 2 answers while generation 1’s pre-return stop marker is absent (`tests/rest_for_one.rs:630`, `:648`; `src/lib.rs:566`).
- `rest_for_one_queued_tell_behind_crash_reaches_session_gen2` — **proves its claim**: the ordered queued tell produces counter 123 in generation 2 (`tests/rest_for_one.rs:718`, `:736`).
- `rest_for_one_queued_messages_to_worker_permanent` — **proves its claim**: both queued effects survive into generation 2 (`tests/rest_for_one.rs:778`, `:817`).
- `rest_for_one_queued_messages_to_worker_transient` — **proves its claim**: rejected ask, one undelivered tell and zero counter are asserted (`tests/rest_for_one.rs:838`).
- `rest_for_one_overlaps_session_and_worker_on_start_current_thread` — **proves its claim**: both handshake results and event ordering are asserted (`tests/rest_for_one.rs:913`, `:953`).
- `rest_for_one_overlaps_session_and_worker_on_start_multi_thread` — **proves its claim** through the same handshake and ordering assertions (`tests/rest_for_one.rs:976`).
- `rest_for_one_restart_limit_exhaustion` — **could pass vacuously** for the documented stop reason; actual tree teardown is asserted (`tests/rest_for_one.rs:1122`, `:1153`).
- `rest_for_one_caveats_stop_reason_and_stale_abort_handle` — **proves its claim**, including the fresh-handle positive control: stale kill preserves generation 2/counter 55; current kill produces generation 3/counter 0 (`tests/rest_for_one.rs:1235`, `:1253`, `:1263`).