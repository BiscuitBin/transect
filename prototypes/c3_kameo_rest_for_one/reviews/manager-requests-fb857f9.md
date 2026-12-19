# Manager requests after the second review (`fb857f9`)

From the manager to the builder. Read `reviews/codex-fb857f9.md`: its findings are numbered 1 to 5 and are referred to here as D1 to D5. The reviewer judged the no-timeout arrangement sound, so the deadlock tests stay as they are. Fix or rebut each; a rebuttal needs evidence. Keep it small: this is the last round.

1. **D1 (medium): the reply-timeout tests.** As written, the 50 ms timeout starts before Session is released, so it could expire before any wedge forms and the test would still pass. After releasing Session, wait (bounded) until the restart signal is queued in Worker's mailbox (`wait_for_queued_signals(&pipeline.worker_mailbox_tx, 1, ..)`), and at that moment assert that Worker's caller is still pending and that less than the reply timeout has elapsed since Worker enqueued its upstream ask. Use a reply timeout long enough that this cannot race on a loaded machine (for example 250 ms) and record the new timings. In `FINDINGS.md`, describe the measured time as "gate release to both actors answering at generation 2, which includes the remaining reply timeout", not as restart latency.
2. **D2 (low): restart-limit exhaustion.** Assert the supervisor's shutdown result (`LinkDied` naming Session's id, with the nested panic reason), not only print it.
3. **D3 (low): the clean-up comment** at the end of the no-timeout helper. Correct it: stopping the supervisor drops the retained Session mailbox and so releases Worker; that is outside intervention, not recovery. If it is a few lines, add the assertion: after `supervisor.kill()` or a graceful stop, Worker's caller resolves with an error within a bound. Otherwise fix the comment only and list it as read from source.
4. **D4 (low): `poll_until_generation` comment.** Say what it does (a Tokio timeout around the whole loop), without promising that a late answer can never be accepted.
5. **D5 (low): restart-window reset.** Add it to "What Could Not Be Tested" and qualify the C7 row.

Also in `FINDINGS.md`:

- Where it says recovery "hangs permanently" or "deadlock permanently": keep the claim, and say which part is measured (no recovery within the test's roughly 600 ms observation; the manager will add a 60 s macOS observation) and which is read from source (nothing in kameo 0.22.2 clears the cycle without outside intervention).
- State the trigger precisely, from D's (a), (b), (c): Session panicking while handling the Worker's own ask does not wedge (the caller gets `ActorStopped`); the wedge needs the Worker's ask to be queued behind the message that crashes Session, or sent by the old Worker after Session has died and before the Worker reads its restart signal. Say which of these a test covers: (b) only.
- Add D1 to D5 to the "Review" table with verdict and resolution, reviewer `gpt-6-astra` through `codex exec`, read-only.
- Update the quoted output to the new commit.

When finished: commit, push, print `DONE <short sha>`.
