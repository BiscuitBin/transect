# Review of prototype c1 at `8707863`

Two reviews, both read-only: the manager (Claude Fable 5.2) read the whole diff and reran the
tests on macOS; Codex (`gpt-6-astra`, sandbox `read-only`) reviewed the same commit from the
source, without the manager's conclusions. Each finding carries its reviewer, the manager's
verdict, and the action wanted. The builder fills in **Resolution** for each: `fixed <sha>` or
a rebuttal with evidence. A rebuttal is welcome where the finding is wrong.

Local evidence, measured on macOS (Darwin arm64, Apple M5 Pro, 18 cores, load average 5 to 8,
`rustc 1.99.1`), code of `a319f70` (tests unchanged in `8707863`):

- `cargo test --locked`: 8 passed, 0 failed.
- Full suite repeated 20 times: 20 of 20 passed.
- `mid_operation_cancellation_waits_for_in_flight_completion` alone, 300 times: 300 of 300 passed.
- The same test with one line injected before its `entered.notified()` waits
  (`std::thread::sleep(Duration::from_millis(50));`, scratch copy, never committed): fails every
  time with `both SubsystemA workers should enter in-flight operation: Elapsed(())`.

## Findings

### R1. The gate loses notifications (high; manager and Codex, independently) — accepted

`src/lib.rs:201`, `tests/hierarchical_drain.rs:155`. Both A workers call
`entered.notify_one()` on one `Notify`. `Notify` stores a single permit, so if both calls land
before the test first awaits `notified()`, the second is lost and the test times out. The
manager reproduced it (above). Codex adds a second interleaving: a worker signals entry and is
descheduled before it creates `release.notified()`; `release.notify_waiters()` then misses it
and the worker waits for ever.

Action: make entry counting and release latched. For example an `mpsc` or `Semaphore` for
"entered" (one message or permit per worker) and a `CancellationToken` or `watch` for "release"
(once released, stays released, so a worker that loops round does not block again).

Resolution:

### R2. The mid-operation test can pass without shutdown ever blocking (high; Codex) — accepted

`tests/hierarchical_drain.rs:164-175`. The shutdown runs in a spawned task and the test only
checks that the task has not finished after 40 ms. A `shutdown_subsystem_a()` that cancels and
closes but never awaits the tracker passes if the spawned task simply does not run in those
40 ms. Nothing asserts that cancellation had happened before the release.

Action: do not spawn it. Pin the shutdown future, poll it while both workers are held in the
gate, assert it is `Pending`, assert `subsystem_a().is_cancelled()`, assert no flush event and
`in_flight_aborted == 0`, then release and await it under the watchdog.

Resolution:

### R3. "B's workers continue" is asserted on an aggregate counter (medium; Codex) — accepted

`tests/hierarchical_drain.rs:79-89`. One B worker could supply every tick while the other is
dead. The prompt says B's *workers* continue.

Action: count ticks per worker and assert each of B's two workers advances after
`shutdown_subsystem_a()` returns.

Resolution:

### R4. No test holds all four workers mid-operation across `shutdown_all()` (medium; Codex, manager) — accepted

`tests/hierarchical_drain.rs:92`. Step 3 of the verification method says that *when `.await`
returns* all four workers have flushed. The primary test would still pass with the waits
deleted from `shutdown_all()` if the workers happened to finish first.

Action: a gated test for `shutdown_all()` in the shape of R2: all four workers held
mid-operation, the pinned `shutdown_all()` future `Pending`, root and both children cancelled,
no flush yet; release; ready; four distinct flushes; three empty trackers; zero aborted.

Resolution:

### R5. The direct-root test only checks the effect of two calls together (medium; Codex) — accepted

`tests/hierarchical_drain.rs:258-269`. A first call that only cancels and a second that drains
would pass.

Action: assert cancellation, empty trackers and the four distinct flush identities after the
*first* call; then call again and assert it returns under the watchdog and emits nothing more.

Resolution:

### R6. The stress test would pass if partial shutdown cancelled the root (medium; Codex) — accepted

`tests/hierarchical_drain.rs:445-458`. B finishing one already-started unit satisfies `+1`.

Action: after each partial shutdown assert the root token and B's token are not cancelled and
B's tracker still holds 2 tasks.

Resolution:

### R7. The backpressure probe does not show why shutdown stalled (medium; Codex) — accepted

`tests/hierarchical_drain.rs:395-399`. Only elapsed time is asserted.

Action: after the stall, assert the cause: the channel has no free capacity (keep a sender
clone and read `capacity()`), the tokens are cancelled, and the trackers still hold the
workers whose sends are pending. Keep the timeout as a watchdog only.

Resolution:

### R8. Flushes are counted, not identified, and the payload is never checked (medium; Codex) — accepted

`tests/hierarchical_drain.rs:189`, `:268`, `:418`, `:448`; `src/lib.rs:214-221`. Four tests
accept one worker flushing twice. Replacing `ticks_completed` with a constant zero passes all
eight tests, so nothing shows that the state a worker flushes is the state it held.

Action: check the set of distinct `(subsystem, worker_id)` identities wherever flushes are
counted. Make `ticks_completed` the worker's own count (see R3) and assert it equals that
worker's counter read after shutdown, and that the two sum to the subsystem total.

Resolution:

### R9. Watchdogs: the primary test's shutdown awaits have none; the others use 2 s (low; manager, Codex) — accepted in part

`tests/hierarchical_drain.rs:49`, `:92`, `:20`. A regression that blocks the drain hangs the
primary test instead of failing it. Codex also notes that any finite watchdog can fail under
arbitrary load: accepted as unavoidable, so record it rather than chase it.

Action: one `WATCHDOG` constant (10 s) used for every positive wait, and wrap every shutdown
await in it. Say in the findings that every timing assertion fails only in the "too slow"
direction; the two "must stall" checks should rest on state (R2, R7), not on a clock.

Resolution:

### R10. `shutdown_subsystem_a()` closes A's tracker, and the findings do not say so (low; manager) — accepted

`src/lib.rs:163-167`. The prompt says it "cancels only Subsystem A's child token and awaits
Subsystem A's `TaskTracker`". `TaskTracker::wait()` returns only when the tracker is *both
closed and empty* (read: `tokio-util-0.7.20/src/task/task_tracker.rs:299`), so the close is
required. That is a difference between the prompt and the API and belongs under deviations,
with its consequence: A's tracker stays closed afterwards.

Action: record it. No code change.

Resolution:

### R11. FINDINGS.md wording (low; Codex, manager) — accepted

- Line 13, "zero panic paths": `WorkerConfig { tick_interval: Duration::ZERO, .. }` reaches
  `tokio::time::interval`, which panics on a zero period (read: `tokio-1.54.2/src/time/interval.rs:74`),
  and `start()` outside a runtime panics in `spawn`. Say "no `unsafe`, no explicit `panic!`,
  `unwrap` or `expect`", and name the two preconditions.
- Line 13, Clippy: integration tests *are* compiled with `cfg(test)`. The assertions are
  rejected because the repository's `clippy.toml` bans the assert macros outright
  (`disallowed-macros`) and the product's test modules lift the ban with `#[expect]`.
- Lines 29-38: sub-hypotheses 3, 5 and 6 were never claimed by the prompt. Head the table
  "Boundary probes added by the builder" and word each as an observation, not a failed
  hypothesis. The prompt has one hypothesis; give it one verdict, clause by clause:
  cancel the whole tree; cancel one sub-tree; wait for every child to flush; "before the
  parent scope exits" (true only because the caller awaits a shutdown method: nothing drains
  on scope exit, there is no async `Drop`); "without dropping mid-operation state" (true by
  the shape of the worker loop, not by either primitive).
- Line 25, "happens-before guaranteed by `TaskTracker`": label it *read* and cite the source
  lines.
- Line 123: 0.97 s is the test executable's own figure, not the `cargo test` command's.
- Lines 125-126: the explanation of the latency distribution is an inference; say so. Full
  drain waits for one or two coordinators, not two: A's may already have exited.
- Line 143: a `spawn_blocking` task holds a tracker open only if it is registered
  (`TaskTracker::spawn_blocking`) or awaited by a tracked task. Drop the mention of DuckDB:
  the product's design is undecided and this spike must not imply one.

Resolution:

## Not asked for

No change to the hypothesis, the worker loop or the dependencies. Do not weaken an assertion
to make a test pass: if a strengthened test fails, that is a finding. Leave a section
"Local macOS results (manager)" out of FINDINGS.md; the manager adds it after the last code
commit.
