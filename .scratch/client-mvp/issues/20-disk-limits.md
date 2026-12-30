# 20: Disk limits

**Status:** ready-for-agent

**Blocked by:** ticket 13, A killed task's rows arrive; ticket 16, The receiver misbehaves

**External precondition:** None beyond its blockers.

**Slice:** 9, Disk limits.

**What to build:** Each run keeps its folder, and a sweeping run its root, within the disk limits: finished files are deleted first, then the oldest. Every row lost that way is counted, and a delete that fails is counted and tried again. Done-check case 5, 'disk limits', passes at CI size.

**The risk its slice retires:** Which file goes is the maintainer's answer; the order is a table of cases.

**Rules of the specification it builds:**

- Deleting and the disk limits (`core.delete`): `DeleteOwnFileAtLimit`, `DeleteSweptFileAtLimit`, `FailDeleteFile`, `ReportFailedDeletesAtEnd`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'How processes share the work' (the limits), 'Consequences'.
- Ticket 40's hand-back: the disk-limit case.
- `plan/plan.json`: `core.delete`, `drivers.fs`, `runtime.writer`, `runtime.handover`.
- Research sweep 2: question 4. Sweep 5: questions 3 and 4.

**Tests of the API proposal that join the repository's tests here:**

- `test_file_maintenance.py::test_a_run_over_its_disk_limit_deletes_whole_files_and_counts_them`

**Check first:**

- The maintainer asked on 2026-12-18 that the number of warnings the client logs be considered, so that a host is not flooded. Read "The maintainer's note on how many warnings the client logs" in `CONTEXT.md`, and raise it with them before building what this ticket logs. A limit beyond the adopted rules is theirs to decide.
- Length against allocated blocks for a real DuckDB file and its log, on macOS and Linux. Decision 0013 leaves the choice to the build: choose here and say so.

**Acceptance criteria:**

- [ ] Each live run keeps its own folder to `run_disk_limit`, measured after every batch. A failed batch counts too: whichever of this ticket and ticket 17 is done second shows that in the rig. Each sweeping run keeps its root to `root_disk_limit`, measured each time it sweeps.
- [ ] Both limits are kept while a push is in progress: the data writer keeps the run's own limit and the sweeping thread the root's. With one push held open, other files are deleted meanwhile, as the second part of done-check case 5 asks.
- [ ] A run over its own limit with no closed file it can delete closes its open file, if that file holds data rows. That file gets one push attempt, in its ordinary turn, before it may be deleted for the limit. While it waits for that attempt, or while a delete is in progress, no further file is closed for the limit. (`CloseOpenFile` is ticket 08's rule; this branch of it is shown here. If ticket 17 has landed, a close for the limit that fails marks its file the same way.)
- [ ] At a limit, finished files are deleted first. Then the oldest unfinished closed file goes: an own file at once, unless its run closed it because of the limit, and then only after one push attempt for it has ended; a swept file only if it has no log and its claim is first in the push line. A file being pushed or opened, or one whose delete failed, is passed over for the next oldest.
- [ ] Each stored row of an own file deleted that way is counted as `lost_after_store`; a swept file adds its rows to the sweeper's `swept_rows_lost` and logs one warning, through the counting ticket 16 built.
- [ ] A file this run has confirmed or been refused is finished for it. It goes first, through `DeleteFinishedFile`, and never through the two limit rules. A confirmed file's rows are purged and never counted as lost. A refused file's rows are counted once, when it is deleted, as ticket 16 built. A live run's files are never deleted by another run.
- [ ] A delete that fails is counted, logged at the first, and tried again later.
- [ ] Done-check case 5, 'disk limits', passes at CI size.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Out of scope:**

- A delete still running at the shutdown limit (ticket 21).
