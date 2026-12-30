# 12: A parent pushes what its finished tasks leave

**Status:** ready-for-agent

**Blocked by:** ticket 10, One file, pushed, confirmed and deleted; ticket 11, Keyed state

**External precondition:** None beyond its blockers.

**Slice:** 5, A parent and its tasks.

**What to build:** Eight tasks and a sweeping parent share one root. Each run has its own folder. The parent finds the folders that finished tasks left, claims them and pushes their files. Done-check case 1, 'no loss', passes at CI size.

**The risk its slice retires:** Claims between processes: the one part no comparable client was found to have.

**Rules of the specification it builds:**

- Folders and claims (`core.claim`): `SweeperClaimsLocation`, `FinishFinalSweep`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'What the MVP is, and when it is done', 'How processes share the work'.
- Ticket 40's hand-back: 'The check that shows the MVP is done'. Ticket 43's: 'The test receiver and the done check'. Ticket 45's changes to both.
- `plan/plan.json`: `core.claim`, `core.push`, `tests.harness`, `tests.done_check`.
- `plan/plan.json`: `runtime.handover`.
- Research sweep 5: question 2, a lock taken on a file its holder has just removed.

**Tests of the API proposal that join the repository's tests here:**

- `test_file_maintenance.py::test_a_live_runs_folder_is_never_swept`
- `test_file_maintenance.py::test_a_sweeping_parent_pushes_what_a_finished_task_left`
- `test_file_maintenance.py::test_one_push_at_a_time_in_each_process`

**Acceptance criteria:**

- [ ] A run established with `sweep=True` looks under its root at the start, every `sweep_interval`, and once more when a final push begins. It claims each folder that no live run holds and that is not its own. A look never waits for a push in progress: with a push held open, the next look still comes at its interval.
- [ ] It pushes the closed files it finds there to its own endpoint, in turn with its own files, deletes them when confirmed, and removes the empty folder.
- [ ] It never opens, pushes or deletes in a folder whose claim another run holds.
- [ ] A process harness starts a parent and eight tasks as real subprocesses and reads what the receiver got.
- [ ] Done-check case 1, 'no loss', passes at CI size as ticket 40's hand-back gives it, with ticket 43's additions: time series and keyed tables; attributed, unattributed and tenant-free rows; every run's rows name that run with its `service` and `process`; each task's `parent_run_id` is the parent's and the parent has none; `host` and `pid` are checked, and one task gives its own `host` and turns the pid off; a library's table carries its component, and a table declared without one has `"component": null`.
- [ ] For case 1 at CI size, the time from the first start to the last exit and each task's peak memory are written down. It is the first measurement of DuckDB with a push loop in each task (decision 0013, 'Consequences'): the maintainer asked for it here on 2026-12-18, and ticket 23 repeats it at full size.
- [ ] Two processes on one root declare one table name differently and neither is refused, and the documentation says so (`Declaring.NothingAcrossProcesses`).
- [ ] The documentation says that a swept file goes to the sweeping run's endpoint.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- Each claim has a place in the push line; an idle run keeps its place and never holds the line up.
- The look for leftovers runs on a thread of its own, beside the pushing thread (`plan.json`, `runtime.handover`; the specification's `FileMaintenance` guidance, Derived). Build that thread here. Ticket 13 opens leftovers on it, and ticket 20 keeps the root's disk limit on it.
- No comparable client was found that claims folders by lock and sweeps another process's files: there is nothing to lean on here.
- A sweeping run can open a folder's lock just as the holder removes the folder. After taking a claim, check that the folder is still there and is the one locked; give up a claim on a folder that has gone.

**Out of scope:**

- A leftover file that is still open or has a log (ticket 13).
