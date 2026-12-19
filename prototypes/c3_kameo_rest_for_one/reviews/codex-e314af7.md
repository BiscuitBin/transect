# Codex review of `e314af7`

Reviewer: `codex exec -m gpt-6-astra -s read-only`, run by the manager on 2026-12-18 against commit `e314af7`. Read-only: it ran no build and no test. The text below is the reviewer's output word for word, except that local absolute paths were shortened to repository-relative paths and `~/.cargo/registry/src/<index>/`.

---

The **“failed” verdict for Session-before-Worker restart ordering is fair**. The required generation/state scenario is substantively tested, and recovery uses kameo’s own strategy. Some stronger claims about overlap, message continuity, and shutdown completion need qualification.

This was a read-only review of `e314af7`; I ran no builds or tests. Below, `K/` denotes the supplied `kameo-0.22.2/src/` directory.

1. **High — Recovery with an outstanding upstream request is neither tested nor documented.**  
   Evidence: [tests/rest_for_one.rs:93](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:93), [src/lib.rs:485](prototypes/c3_kameo_rest_for_one/src/lib.rs:485), [FINDINGS.md:124](prototypes/c3_kameo_rest_for_one/FINDINGS.md:124).

   Both end-to-end queries occur outside recovery. Source inspection exposes a possible deadlock: Worker awaits a `GetToken` queued behind Session’s `CrashNow`; Session’s receiver is retained pending coordinated recovery; the supervisor waits for Worker to stop; Worker cannot process `SupervisorRestart` while its handler awaits Session. Kameo awaits each handler before receiving another signal (`K/actor/spawn.rs:524`), and waits for every selected sibling before restarting (`K/actor/kind.rs:258`). Leaf Session does not bounce that queued ask during teardown (`K/actor/spawn.rs:401`).

   **Smallest fix:** list this as an untested, source-derived recovery risk. Add a bounded test that gates the crash until Worker’s upstream ask is queued behind it. This review establishes the possible execution path, not a reproduced hang.

2. **High — The stop barrier does not wait for `on_stop` completion.**  
   Evidence: [FINDINGS.md:37](prototypes/c3_kameo_rest_for_one/FINDINGS.md:37), [FINDINGS.md:128](prototypes/c3_kameo_rest_for_one/FINDINGS.md:128), [K/actor/spawn.rs:288](~/.cargo/registry/src/<index>/kameo-0.22.2/src/actor/spawn.rs:288).

   Kameo hands the mailbox to the supervisor through `notify_links` **before** awaiting `on_stop` at `K/actor/spawn.rs:295`. A replacement can therefore start while the old incarnation still performs cleanup.

   Precisely, for an otherwise successful coordinated recovery:

   - The failed actor exits its message loop; younger siblings receive shutdown signals from independently spawned tasks, without reverse-order sequencing.
   - The supervisor collects all selected actors’ death notifications and receivers before invoking replacement factories.
   - That collection does **not** establish that their `on_stop` hooks or lifecycle tasks have finished.
   - Factories are invoked sequentially in unspecified `HashMap` iteration order; their spawned actors have no guaranteed startup-entry or startup-completion order (`K/actor/kind.rs:261`, `K/supervision.rs:706`).

   **Smallest fix:** document this distinction and add a deliberately blocked `on_stop` probe. Also change “already-populated … shutdown_result” at `FINDINGS.md:54` to “the previous incarnation’s shutdown-result cell”; it may still be pending when generation 2 starts.

3. **Medium — “Fresh state” means reconstructed fields, not an empty mailbox.**  
   Evidence: [FINDINGS.md:25](prototypes/c3_kameo_rest_for_one/FINDINGS.md:25), [tests/rest_for_one.rs:133](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:133), [K/actor/spawn.rs:260](~/.cargo/registry/src/<index>/kameo-0.22.2/src/actor/spawn.rs:260).

   **Yes: a message already queued behind `CrashNow` survives into generation 2 in this leaf-actor scenario.** The eligible crashed actor skips terminal draining, and the factory reuses its receiver (`K/supervision.rs:690`). A queued `SetCounter(123)` can consequently change the freshly constructed zero counter before the next query. The existing test proves reconstruction after previously completed mutations, which satisfies the stated verification; it does not prove a clean inbox.

   Message treatment depends on the path:

   - Accepted messages during ordinary recovery queue in the retained mailbox, subject to capacity.
   - The crashing message itself is consumed; `ask(CrashNow)` loses its reply sender and returns `ActorStopped`.
   - While teardown waits for an actor’s own children, tells are preserved; asks consumed by that drain return `ActorRestarting` or `ActorNotRunning` (`K/actor/spawn.rs:401`).
   - A coordinated **Transient** sibling incorrectly predicts terminal shutdown because its reason is `Normal`. Tells present during terminal draining go to `on_undelivered`; asks return `ActorNotRunning` (`K/actor/spawn.rs:430`). This prototype inherits the default hook, which discards those tells (`K/actor.rs:404`). Messages arriving after that drain can still survive.

   **Smallest fix:** qualify “fresh state” and “message continuity”; add gated queued-tell and queued-ask tests. The Transient paragraph is correct by inspection, but its message consequences were not measured.

4. **Medium — The advertised five-second polling timeout is ineffective around a pending ask.**  
   Evidence: [tests/rest_for_one.rs:32](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:32), [FINDINGS.md:109](prototypes/c3_kameo_rest_for_one/FINDINGS.md:109).

   The deadline is checked only after `ask(...).await` returns. A retained mailbox with no responding actor can hang indefinitely. A successful response arriving after the deadline also returns immediately at line 33, bypassing the deadline assertion. Thus tests can pass after the claimed recovery bound.

   **Smallest fix:** wrap the entire polling operation in `tokio::time::timeout`, including the asks. This makes absent recovery fail rather than hang.

5. **Medium — Both overlap tests can pass without overlapping startup hooks.**  
   Evidence: [src/lib.rs:286](prototypes/c3_kameo_rest_for_one/src/lib.rs:286), [tests/rest_for_one.rs:214](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:214), [FINDINGS.md:95](prototypes/c3_kameo_rest_for_one/FINDINGS.md:95).

   `notify_one()` retains a permit when Session is not waiting. Worker can finish first; Session subsequently consumes the permit and records `true`. Tokio explicitly documents this at `tokio-1.54.2/src/sync/notify.rs:40`. The quoted single-thread trace actually shows Worker’s completion marker **before Session’s entry marker**.

   These tests nevertheless provide valid counterexamples to **Session-completes-before-Worker-starts** ordering. Under that ordering, Session’s two-second wait expires, the Boolean is false, and the assertion fails. The timeout creates possible scheduler-related false failures, not a false success for that forward-order guarantee.

   Additionally, `StartCompleted` is logged before the hook returns (`src/lib.rs:416`), so it is a completion marker, not direct observation of future completion.

   **Smallest fix:** describe these as forward-order counterexamples. To prove actual overlap, make Worker wait for a generation-specific Session-entry handshake before notifying, and assert Session-entry < Worker-notification < Session-exit under an outer timeout. Simply changing the `Notify` method is insufficient.

6. **Medium — The 40-trial test proves an inversion, not its statistical distribution or exclusive cause.**  
   Evidence: [tests/rest_for_one.rs:268](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:268), [tests/rest_for_one.rs:325](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:325), [FINDINGS.md:27](prototypes/c3_kameo_rest_for_one/FINDINGS.md:27).

   The assertion requires at least one Worker-first entry. It would fail if every observed startup entry were correctly ordered. However, it also passes if Worker is **always** first, or if scheduling reverses otherwise ordered factory calls. It does not instrument factory invocation order.

   A fresh `HashMap` does not establish independent, equiprobable startup orders. The `2^-40` calculation assumes both without evidence. The inspected map iteration explains the absence of a guarantee, but does not justify that probability or an expected 50% frequency.

   **Smallest fix:** rename the test to describe observed out-of-order entry, remove the probability claim, and report the counts as observations. Keep it as a potentially flaky empirical witness; use source inspection for the mechanism.

7. **Medium — Important failure paths are absent from both tests and limitations.**  
   Evidence: [FINDINGS.md:124](prototypes/c3_kameo_rest_for_one/FINDINGS.md:124), [tests/rest_for_one.rs:275](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:275).

   Beyond findings 1–3, missing cases include:

   - **Restart-limit exhaustion and window reset.** Forty crashes use a budget of fifty. Limits are per child; coordinated siblings bypass their own `should_restart` checks. Exhaustion reaches the supervisor’s `on_link_died`, whose default abnormal-exit behavior stops it (`K/links.rs:346`, `K/actor/kind.rs:398`, `K/actor.rs:296`).
   - **Failure in a replacement’s `on_start`.** This follows a separate lifecycle branch without a constructed actor (`K/actor/spawn.rs:329`).
   - **Another crash during coordination.** The special branch handles only IDs in `waiting_for`. An earlier sibling’s failure can fall through and replace the existing coordination state, potentially dropping retained receivers and leaving impossible waits (`K/actor/kind.rs:248`, `K/actor/kind.rs:339`). The forty trials wait for recovery between crashes, so they cannot expose this.

   **Smallest fix:** add these to the limitations as untested paths, then add bounded, deliberately scheduled tests. Treat the overlapping-coordination failure as a source-derived risk until reproduced.

8. **Low — Some reported measurements and explanations lack the stated evidence.**  
   Evidence: [FINDINGS.md:27](prototypes/c3_kameo_rest_for_one/FINDINGS.md:27), [FINDINGS.md:56](prototypes/c3_kameo_rest_for_one/FINDINGS.md:56), [FINDINGS.md:121](prototypes/c3_kameo_rest_for_one/FINDINGS.md:121).

   The quotation supports **19/40**, **381.62 µs**, empty error vectors, the logged lifecycle markers, and six passing tests. It does not show the two earlier runs, their latencies, the **62/120** aggregate, or either Clippy run. Empty error vectors are consistent with the leaf-mailbox source path; they do not themselves instrument message retention.

   The Clippy explanation is also wrong: the root configuration has **no assertion-macro test exemption**, rather than an exemption that excludes integration tests. It explicitly requires reasoned `#[expect]` annotations ([clippy.toml:26](clippy.toml:26)).

   **Smallest fix:** attach supporting outputs or label the additional runs as unquoted reports; distinguish source explanations from measurements; correct the Clippy explanation.

9. **Low — Two auxiliary assertions prove less than their descriptions suggest.**  
   Evidence: [tests/rest_for_one.rs:150](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:150), [tests/rest_for_one.rs:403](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:403), [FINDINGS.md:26](prototypes/c3_kameo_rest_for_one/FINDINGS.md:26).

   Reading the same retained `ActorRef`’s ID twice does not independently establish the replacement actor’s identity. Successful generation-2 replies establish routing continuity; source inspection establishes ID reuse. Likewise, observing a reset token does not logically exclude shared storage that is explicitly cleared. The actual owned `Option<String>` field establishes ownership (`src/lib.rs:141`).

   **Smallest fix:** attribute these implementation facts to source inspection. For runtime identity evidence, return the actor’s startup-supplied ID in its snapshot.

Per-test conclusions—“could pass vacuously” below refers to the stronger claim identified, not denial of the actual observed inversion:

- `rest_for_one_session_crash_restarts_session_and_worker_preserving_connection` — **proves its claim**: verified initial values, nondefault mutations, exact recovered generations/state, upstream preservation, and post-recovery communication ([test:62](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:62), [test:113](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:113)); existing assertions detect false scope/reset claims once the timeout is fixed.
- `rest_for_one_does_not_serialize_restart_order` — **could pass vacuously for actual overlap**; proves failure of forward serialization. Use the handshake in finding 5 to distinguish overlap from reversed sequential startup ([test:258](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:258)).
- `rest_for_one_does_not_serialize_restart_order_multi_thread` — **could pass vacuously for actual overlap** for the same reason; its quoted run does show overlapping marker intervals ([test:264](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:264)).
- `rest_for_one_hashmap_causes_out_of_order_start_entry` — **could pass vacuously for the named causal attribution**; substantively proves at least one inversion, forty exact generation advances, and no Connection restart. Narrow its name or instrument factory order ([test:290](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:290)).
- `rest_for_one_boundary_cases_first_and_last_child` — **proves its claim**: Worker-only recovery preserves upstream state; Connection recovery resets all three. Existing exact snapshots fail if those behaviors are false; storage-layout attribution needs the wording fix above ([test:353](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:353), [test:386](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:386)).
- `rest_for_one_caveats_stop_reason_and_stale_abort_handle` — **proves its behavioral claims in this single-thread runtime**: Worker reports `Normal`, and stale `kill()` leaves Session generation 2 answering. A correctly targeted abort would prevent that reply; a fresh-generation handle kill would be a useful positive control for the mechanism ([test:432](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:432), [test:461](prototypes/c3_kameo_rest_for_one/tests/rest_for_one.rs:461)).

Kameo source claims confirmed correct, with the qualifications above:

- **Built-in strategy and suffix selection:** `RestForOne` exists; locally increasing IDs determine younger siblings (`K/supervision.rs:300`, `K/actor/id.rs:72`, `K/actor/kind.rs:294`). The prototype selects it at `src/lib.rs:82` and registers children at `src/lib.rs:537`; it contains no hand-rolled restart loop. Only initial startup is manually awaited in order.
- **Unordered restart factories and no startup await:** correct (`K/actor/kind.rs:261`, `K/supervision.rs:706`, `K/actor/spawn.rs:162`). Uniform randomness and inevitable overlapping execution are overstated.
- **Coordinated sibling stop reason `Normal`:** correct for the exercised normal stop path (`K/actor/spawn.rs:554`, `K/actor/kind.rs:418`).
- **Transient queued-tell draining and queued-ask rejection:** correct by inspection, for messages present during the relevant drain (`K/links.rs:148`, `K/actor/spawn.rs:266`, `K/actor/spawn.rs:430`).
- **Younger sibling’s `RestartPolicy::Never` ignored during coordination:** correct; the factory path bypasses `should_restart`, contradicting its precedence comment (`K/actor/kind.rs:248`, `K/links.rs:289`).
- **Reused mailbox/ID but stale lifecycle handles:** correct (`K/supervision.rs:682`, `K/actor/spawn.rs:67`, `K/actor/actor_ref.rs:307`). The immediate-query kill check is not a scheduling false positive here: [`futures-util` checks abortion before polling the actor again](~/.cargo/registry/src/<index>/futures-util-0.3.34/src/abortable.rs:138), and the test uses one runtime thread.
- **The `unsafe` transmute:** present exactly at [K/error.rs:80](~/.cargo/registry/src/<index>/kameo-0.22.2/src/error.rs:80), the sole explicit `unsafe` occurrence found in that source tree. The prototype’s `forbid(unsafe_code)` does not extend into dependencies.
- **`panic = "abort"` defeats recovery from actual panics:** correct; `catch_unwind` cannot intercept process abort (`K/actor/kind.rs:186`). Ordinary error-returning tells can still reach `on_panic` without an unwinding panic (`K/message.rs:552`, `K/actor/kind.rs:202`, `K/actor/kind.rs:436`).