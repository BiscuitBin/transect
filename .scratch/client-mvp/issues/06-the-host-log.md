# 06: The host log

**Status:** ready-for-agent

**Blocked by:** ticket 04, Write through a handle to a fake run

**External precondition:** None beyond its blockers.

**Slice:** 1, A fake run, end to end.

**What to build:** The first failure of a kind for a table is logged at once through Python's `logging`, under the logger `transectpy` at WARNING with the `transect_` fields, and the total when the run ends. No handler is installed.

**The risk its slice retires:** The shape of the core: events in, effects out, behind one lock. Everything later leans on it.

**Rules of the specification it builds:**

- Failure episodes (`core.episodes`): `OpenFailureEpisode`, `LogOnset`, `CountIntoEpisode`, `ReportEpisodesAtEnd`, `LogTotal`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'How the client reports its own failures'.
- `plan/plan.json`: `core.episodes`, `host.log`.

**Tests of the API proposal that join the repository's tests here:**

- `test_host_log.py::test_each_kind_and_table_has_its_own_pair`
- `test_host_log.py::test_the_first_loss_of_a_kind_is_logged_at_once_and_its_total_at_the_end`
- `test_host_log.py::test_the_logger_has_no_handler_not_even_a_null_one`
- `test_host_log.py::test_unattributed_rows_and_the_four_discards_are_counted_and_not_logged`

**Check first:**

- The maintainer asked on 2026-12-18 that the number of warnings the client logs be considered, so that a host is not flooded. Read "The maintainer's note on how many warnings the client logs" in `CONTEXT.md`, and raise it with them before building what this ticket logs. A limit beyond the adopted rules is theirs to decide.

**Acceptance criteria:**

- [ ] The first failure of a kind for a table in a run is logged at once, and the total when the run ends, each as one record at WARNING under the logger `transectpy` with the `transect_` fields of the stub.
- [ ] Nothing more is logged for that kind and table in between, and a kind that happened once still gets its total.
- [ ] No handler is installed, not even a `NullHandler`.
- [ ] What is counted and never logged stays unlogged: unattributed rows and the confluence-wide discards.
- [ ] Four of the seven host-log tests pass here. The other three need a production run and join with tickets 14 and 16.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- On a fake run every record is made on the Python thread that caused it. The way a record made on a thread of ours reaches `logging` is proved in ticket 07, and the first such warning comes with ticket 16.

**Out of scope:**

- A Rust logging crate: decision 0013 rules it out. The maintainer's note of 2026-12-18 allows a dependency that logs where it lets us write less code (`CONTEXT.md`). The planning session reads that note as leaving this ticket unchanged: the client's own records use no logging crate.
- Warnings for failed pushes and deletes (tickets 16 and 20).
