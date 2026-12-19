# Manager requests after the review of `e314af7`

From the manager to the builder. Read `reviews/codex-e314af7.md` first: its findings are numbered 1 to 9 and are referred to here as C1 to C9. The manager has reread the kameo 0.22.2 source for C1, C2 and C3 and agrees the paths exist; none has been reproduced.

Fix or rebut each finding. A rebuttal needs evidence (a file and line, or test output). Where a new test shows kameo doing something other than this file predicts, assert what kameo does and say so: do not bend a test towards the prediction. Every new test is bounded by an outer `tokio::time::timeout`, so a hang is a recorded result and not a stuck run.

The local macOS results at `e314af7` are at the end, for information. Do not copy them into `FINDINGS.md`: the manager adds the macOS section after your `DONE`.

## Must do

1. **C1: an upstream ask in flight during the crash.** This is the case the prototype exists for (a downstream actor that depends on an upstream one), so it needs a test and not only a note.
   - Arrange, with gates and not sleeps: `SessionActor` is held inside a handler; `CrashNow` is queued in its mailbox; `WorkerActor` is inside `ReadUpstreamToken`, awaiting a `GetToken` queued in the Session mailbox behind `CrashNow`. Then release Session.
   - Under an outer timeout, record which happens: recovery to generations (2, 2), or no recovery. Record what the Worker's caller receives, whether `ConnectionActor` and the supervisor still answer, and the final generations.
   - If recovery does not happen, add one variant where the Worker's upstream ask carries a reply timeout (kameo's own, if 0.22.2 has one; otherwise `tokio::time::timeout` around the ask), and record whether recovery then completes and after how long.
   - Run it under `RestartPolicy::Permanent`. Add `Transient` only if it is a parameter change.
2. **C4: the polling deadline.** Wrap the whole of `poll_until_generation`, asks included, in `tokio::time::timeout`, so that an actor that never answers fails the test instead of hanging it, and an answer after the deadline fails too.
3. **C3: queued messages and "fresh state".** Add a gated test: hold Session, queue `CrashNow` and then a `SetCounter(123)` tell behind it, release, wait for generation 2, and assert the counter kameo leaves. Do the same for a tell and an ask queued to `WorkerActor` (the coordinated sibling) under `Permanent` and under `Transient`. Then qualify "fresh state" and "message continuity" in `FINDINGS.md` with what was measured.
4. **C8 and C9: wording.**
   - Quote the output for every run whose number appears in `FINDINGS.md`, or label that number "reported by the builder, output not kept".
   - Correct the Clippy sentence: the root `clippy.toml` bans the assertion macros everywhere and has no test exemption; each test module lifts the ban with a reasoned `#[expect]`.
   - Attribute `ActorId` reuse to the source (the test reads the same `ActorRef`'s id twice), and attribute token ownership to the field at `src/lib.rs:141`, not to the reset.
   - Change "already-populated `shutdown_result`" to wording that allows it to be still pending when generation 2 starts.

## Should do

5. **C2: `on_stop` is not awaited before the replacement starts.** Add a probe: hold `WorkerActor::on_stop` of generation 1 on a gate, and assert whether generation 2's `on_start` is entered before the gate is released. State in `FINDINGS.md` exactly what the supervisor waits for (the death notice and the mailbox) and what it does not (the end of `on_stop`).
6. **C5: the overlap probe.** Reword both tests and the findings as counterexamples to "Session's start hook completes before Worker's begins". If it is a small change, add the handshake C5 describes (Worker waits, bounded, for Session's generation-2 entry before it notifies; assert Session entry, then Worker notification, then Session exit), which would show true overlap.
7. **C6: the 40-trial test.** Rename it to say what it observes (Worker's start hook entered first at least once), delete the `2^-40` argument, and report the counts as observations. The mechanism stays attributed to the source.
8. **C7: restart-limit exhaustion.** One bounded test: restart limit 1, crash Session twice, and record what happens to Session, Worker, Connection and the supervisor. List the other two cases in C7 (a failure in the replacement's `on_start`, and a second crash during a coordinated restart) under "What Could Not Be Tested" as source-derived risks, unless one of them is a few lines to test.

## Optional

9. **Stale `kill()`.** A positive control: obtain a handle to generation 2 if kameo offers one and show `kill()` on it does stop the actor; or set a counter before the stale `kill()` and assert the counter and the generation atomic are unchanged afterwards.

## In `FINDINGS.md`

- Add a section "Review" listing C1 to C9, each with your verdict (accepted / rebutted), the resolution, and the reviewer (`gpt-6-astra` through `codex exec`, read-only).
- Revisit the verdict table once the new tests have run. If C1 reproduces as a hang, it belongs in the first paragraph, not in a caveat.
- Keep every number labelled with the machine it was measured on.

When finished: commit, push, print `DONE <short sha>`.

## Local macOS results at `e314af7` (measured by the manager)

macOS 26.4, Apple M5 Pro, 18 cores, `rustc 1.99.1`, `cargo test --locked`, unoptimised test profile.

- 6 of 6 tests pass. 30 consecutive runs at `7bf0abf` (same code): 30 pass, 0 fail.
- Order trials, 30 runs of 40 crashes: Worker's start hook entered first in 12 to 24 of 40 in every run.
- Recovery in the primary test: 104 µs to 365 µs.
- No difference from the remote Linux results in which tests pass.
