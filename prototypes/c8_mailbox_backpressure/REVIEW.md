# Prototype c8: review of `a086075` and what to do next

Written by the manager for the builder. Two reviewers read `src/lib.rs` and
`FINDINGS.md` at `a086075`: the manager (Claude), and Codex `gpt-6-astra`
read-only. Their findings are merged below.

## What stands

- No assertion or threshold from the prompt was loosened, dropped or reordered.
  The percentile function is a correct nearest-rank. Keep the test
  `bounded_mailbox_backpressure_vs_load_shedding_spike` exactly as it is: it is
  the gate.
- It passes 20/20 on remote Linux (builder) and 41/41 on local macOS (manager:
  Apple M5 Pro, 18 cores, macOS 26.4, rustc 1.99.1, tokio 1.54.2).

## The main finding of the review

Each hypothesis claims more than the prompt's assertions check, so each is only
**partly proved** by the test as written. The `Unbounded` and
`BoundedBackpressure` rows of the table are indistinguishable: nothing measured
tells a caller that enqueued at once from a caller that stalled for a permit.
Close the gaps below with **supplementary tests in the same crate**, using only
`tokio` and `std`. Do not edit the gate test's assertions.

State each new threshold, and the reasoning behind it, in a comment **before**
you run it. If a supplementary assertion fails, do not tune it until it passes:
keep it, report the measured value, and say the claim failed.

## Required changes

### R1. Admission wait: tell hypothesis 1 from hypothesis 2

Record per request the time from call start until the send, `try_send` or
`reserve` returns (`admission_wait`), separately from mailbox residence
(`queue_wait`). Report the maximum per policy. Assert:

- `Unbounded`: maximum admission wait is small (every caller enqueues without
  blocking).
- `BoundedBackpressure`: maximum admission wait is large (producers stall).
- `BoundedLoadShed`: maximum admission wait is small for accepted and rejected.
- `BoundedReserveWithTimeout`: accepted callers waited no longer than the
  timeout plus slack; rejected callers waited **at least** the timeout.

### R2. Live messages: test hypothesis 2's memory claim

The prompt says backpressure caps "peak queued memory" at 8 waiting + 1 active.
`FINDINGS.md` already says in prose that the 41 blocked senders each hold a
constructed `Request`; nothing measures it. Count constructed `Request`s and the
peak number alive at once (constructed, not yet replied to or dropped) per
scenario, with a shared atomic gauge. Report and assert what you find. The
manager expects, but has not measured: `Unbounded` 50 alive at peak;
`BoundedBackpressure` also 50 (so the cap holds for the mailbox and **not** for
live messages); `BoundedLoadShed` 50 constructed and 41 dropped;
`BoundedReserveWithTimeout` constructs only what it accepts. If the measurement
disagrees, the measurement wins.

Also assert the sampled mailbox depth: above 8 for `Unbounded`, at most 8 for
each bounded policy, and `Sender::max_capacity() == 8`. Call it "sampled" in the
findings: two samples per message in the actor are not a continuous bound.

### R3. Error kinds

Count `MailboxFull`, `ReserveTimeout` and `ActorClosed` separately. Assert
`ActorClosed == 0` in every scenario, that every `BoundedLoadShed` rejection is
`MailboxFull`, and that every `BoundedReserveWithTimeout` rejection is
`ReserveTimeout`. Today any error counts as "shed".

### R4. Is the reserve window tunable, and are accepted callers bounded?

The stretch claim is "absorbs a tunable slice of the burst without unbounded
tail latency". Nothing varies the window and nothing bounds accepted latency in
that mode. Add a test that runs the reserve policy at several windows (for
example 25 ms, 55 ms, 105 ms, and one long enough that nothing is shed) and
reports accepted count, accepted max, shed max and peak live messages for each.
Assert that the accepted count rises with the window, that accepted max stays
under the window plus the prompt's 160 ms budget, and that rejections take at
least the window. The long window doubles as "backpressure that constructs the
message only after it holds a permit": report its peak live messages beside
`BoundedBackpressure`'s from R2.

### R5. Timeline instead of inference

`FINDINGS.md` explains 9 accepted as "1 dequeued during barrier wakeup + 8
buffered" and 11 as "9 at t ≈ 0 ms + 1 at ≈ 11 ms + 1 at ≈ 22 ms". These are
inferences. Record for each request its entry instant and its admission
instant, relative to the earliest entry in the scenario. Report the spread of
entry instants across the 50 callers (what the `Barrier` really delivers on 4
workers) and the admission offsets of the accepted requests in the two shedding
modes. Then either confirm the explanation with the numbers or correct it.

### R6. Measured service time instead of inferred cause

Record the actual duration of each `sleep(10ms)` in the actor and report
minimum, mean and maximum. `FINDINGS.md:28` attributes the extra time to the
timer wheel plus `epoll_wait` slack without measuring either. Keep the measured
figure; mark the split of causes as an inference. For reference, the manager
measured about 13.8 ms per message on macOS (691 ms / 50) against your about
11.2 ms on Linux.

### R7. Caller deadline, derived

For "preventing cascading upstream timeouts": from the latencies already
collected, report per policy how many of the 50 callers would have exceeded an
upstream deadline of 200 ms. Label it as derived from the recorded latencies,
not as an experiment with real upstream timeouts, and narrow the claim in the
findings to match.

### R8. Caller-observed latency

Rejection latency is taken inside `submit_request` before it returns. Also time
the outer `submit_request(...).await` in the client task and report the
rejected maximum measured that way.

## Changes to `FINDINGS.md`

- Give each hypothesis two lines: what the **prompt's assertions** show, and
  what the **hypothesis as worded** claims, with a verdict for each. Where the
  shape holds and the figure does not (about 500 ms against 560 ms measured;
  about 90 ms against 101 ms measured), say "partly" and give both figures.
- Say that p99 equals the maximum at 50 samples under nearest-rank, and that
  p95 and p99 equal the maximum at 9 or 11 samples.
- Replace "statistically indistinguishable" with the measured difference of the
  medians.
- Replace "capturing peak waiting items" with "sampled".
- State that `queue_wait` includes the permit wait under `BoundedBackpressure`
  and excludes it under `BoundedReserveWithTimeout`, next to the numbers, not
  only under Assumptions.
- Add a short section answering each item above: fixed (with the commit) or
  rebutted (with the reason).
- Leave `## Local macOS results (manager)` empty; the manager fills it on your
  final commit.

## When you are done

Run the whole suite at least ten times, report the spread, push, and print
`DONE <short sha>`. Leave `REVIEW.md` in place and unedited.
