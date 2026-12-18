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
- Ticket 40's hand-back: 'The check that shows the MVP is done'.
- `plan/plan.json`: `core.claim`, `core.push`, `tests.harness`, `tests.done_check`.

**Tests of the API proposal that join the repository's tests here:**

- `test_file_maintenance.py::test_a_live_runs_folder_is_never_swept`
- `test_file_maintenance.py::test_a_sweeping_parent_pushes_what_a_finished_task_left`
- `test_file_maintenance.py::test_one_push_at_a_time_in_each_process`

**Acceptance criteria:**

- [ ] A run established with `sweep=True` looks under its root at the start, every `sweep_interval`, and once more when a final push begins. It claims each folder that no live run holds and that is not its own.
- [ ] It pushes the closed files it finds there to its own endpoint, in turn with its own files, deletes them when confirmed, and removes the empty folder.
- [ ] It never opens, pushes or deletes in a folder whose claim another run holds.
- [ ] A process harness starts a parent and eight tasks as real subprocesses and reads what the receiver got.
- [ ] Done-check case 1, 'no loss', passes at CI size as ticket 40's hand-back gives it: time series and keyed tables, attributed, unattributed and tenant-free rows.
- [ ] The documentation says that a swept file goes to the sweeping run's endpoint.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- Each claim has a place in the push line; an idle run keeps its place and never holds the line up.
- No comparable client was found that claims folders by lock and sweeps another process's files: there is nothing to lean on here.

**Out of scope:**

- A leftover file that is still open or has a log (ticket 13).
