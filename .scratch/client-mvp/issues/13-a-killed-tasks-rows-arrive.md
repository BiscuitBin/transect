# 13: A killed task's rows arrive

**Status:** ready-for-agent

**Blocked by:** ticket 12, A parent pushes what its finished tasks leave

**External precondition:** None beyond its blockers.

**Slice:** 5, A parent and its tasks.

**What to build:** A task is killed while its file is still open. The parent claims its folder on its next look, makes the file whole, and pushes it: every row the task had stored arrives. Done-check case 3, 'killed task', passes at CI size.

**The risk its slice retires:** Claims between processes: the one part no comparable client was found to have.

**Rules of the specification it builds:**

- Leftover files (`core.leftover`): `BeginOpenFile`, `SweeperRecoversOpenFile`, `LandUnfinishedRow`, `FinishOpeningSealedFile`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'Left to the build'.
- Ticket 34's research file: measurement 4. Ticket 45's: check C11 and its addendum.
- `plan/plan.json`: `core.leftover`.
- Ticket 40's hand-back: 'The check that shows the MVP is done', case 3. Ticket 43's: 'The test receiver and the done check'.

**Tests of the API proposal that join the repository's tests here:**

- `test_file_maintenance.py::test_every_stored_row_of_a_killed_task_arrives`

**Check first:**

- On macOS and Linux: kill a writer part-way through a batch, then recover with one DuckDB thread and without renaming. Ticket 34 and 45 measured this outside the client.

**Acceptance criteria:**

- [ ] A task killed while its file is open leaves the file and its log. The task's claim is free as soon as it is dead, and the sweeping run claims the folder on its next look.
- [ ] It opens the file under the claim, which replays and removes the log, closes it, and pushes it. Every row the task had stored arrives.
- [ ] A batch whose store never returned but had reached the disk travels with the file; the dead run's counters are not changed.
- [ ] A leftover that turns out to be empty is deleted with no push, no warning and no count.
- [ ] Done-check case 3, 'killed task', passes at CI size as ticket 40's hand-back gives it, with ticket 43's additions: the killed task's rows name its run, `service`, `process` and `parent_run_id`, and its `host` and `pid`, which the parent knows.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- Decision 0013 leaves to the build how a file killed before its tables were committed is told from one closed cleanly, and which thread recovers a run's own file. Choose here and say so.

**Out of scope:**

- A file that cannot be opened at all (ticket 19).
- A run's own closed file that still has a log: no rule makes one before ticket 17, which shows its recovery.
