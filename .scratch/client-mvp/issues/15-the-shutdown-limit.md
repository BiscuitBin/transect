# 15: The shutdown limit cuts a run off

**Status:** ready-for-agent

**Blocked by:** ticket 11, Keyed state; ticket 12, A parent pushes what its finished tasks leave; ticket 13, A killed task's rows arrive; ticket 14, A full queue

**External precondition:** The maintainer's answer on this ticket waiting for ticket 13.

**Slice:** 6, A full queue and a hard stop.

**What to build:** The end of establish takes at most the shutdown timeout. Rows still queued or being stored then are counted as lost, the run ends, and a batch that lands afterwards changes no count. Done-check case 2, 'burst', passes at CI size.

**The risk its slice retires:** Every 'late' answer is a rule. Most can only be reached in the rig.

**Rules of the specification it builds:**

- The run (`core.run`): `ShutdownLimitExpires`
- The queue (`core.queue`): `DiscardQueuedRow`
- Batches (`core.batch`): `TimeOutInHandRow`, `StuckBatchLandsLate`, `LandStuckRow`, `LandSupersededStuckRow`, `StuckBatchFailsLate`, `FailStuckRow`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'How processes share the work'.
- Ticket 39's hand-back: 'Exit wait'. Ticket 40's: the burst case.
- `plan/plan.json`: `core.run`, `core.batch`, `core.writer`.

**Tests of the API proposal that join the repository's tests here:**

- `test_hand_over.py::test_the_totals_add_up`

**Acceptance criteria:**

- [ ] The end of establish stops accepting writes at once, stores what is queued, closes the open file, and takes at most `shutdown_timeout` of elapsed time.
- [ ] At the limit each row still queued or in hand is counted once as `lost_shutdown`, the run ends, and the totals are logged after those losses.
- [ ] A batch still being written at the limit is left to finish. Whether it lands or fails afterwards, no counter and no log total changes; a row that landed travels with its file.
- [ ] The data writer stops only when nothing is waiting, stuck or open, and the run's claim is kept until then.
- [ ] Done-check case 2, 'burst', passes at CI size, the second time with a shutdown limit too short to store everything.
- [ ] The documentation shows how a host turns SIGTERM into a normal exit. The client installs no signal handler.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- Most of this is reached only in the core's test rig, with a clock the test moves and a store the test holds up.

**Out of scope:**

- Late answers to a push, an opening or a delete (ticket 21).
