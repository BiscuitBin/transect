# 23: Sign-off at full size

**Status:** ready-for-agent

**Blocked by:** ticket 18, The data writer dies; ticket 21, An opening or a delete still running when a run is cut off; ticket 22, A forked host

**External precondition:** None beyond its blockers.

**Slice:** 11, Sign-off at full size.

**What to build:** All five done-check cases pass once with 8 tasks of 100,000 rows and the default limits, and the result is recorded for the maintainer.

**The risk its slice retires:** It is last because it needs everything. If it cannot pass at full size, decision 0013 reopens.

**Rules of the specification it builds:** none of its own. It is something the other tickets stand on, or a check.

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'What the MVP is, and when it is done', 'Consequences', 'What would reopen this'.
- Ticket 40's hand-back: 'The check that shows the MVP is done', with ticket 43's and 45's additions.

**Acceptance criteria:**

- [ ] All five done-check cases pass once with 8 tasks of 100,000 rows each and the default limits, on Linux and on macOS, and the hand-back names each machine's architecture.
- [ ] For each case the totals compared, for each table of each run, are recorded with the time it took and the peak memory of a task.
- [ ] The two things decision 0013 says nobody had measured are measured here: storing large rows, and DuckDB with a push loop in each task.
- [ ] Every 'check first' and 'left to the build' choice made along the way is listed in one place with the ticket that made it.
- [ ] The result goes to the maintainer. If a case cannot pass at full size, that is reported as it is: decision 0013 says it reopens the record.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Out of scope:**

- A release.
