# 16: The receiver misbehaves

**Status:** ready-for-agent

**Blocked by:** ticket 06, The host log; ticket 12, A parent pushes what its finished tasks leave; ticket 15, The shutdown limit cuts a run off

**External precondition:** None beyond its blockers.

**Slice:** 7, The receiver misbehaves.

**What to build:** The receiver is down and comes back, is slow, refuses a file and loses a confirmation. Pushes wait a random, doubling time and go one at a time, storing never waits for them, and a refused file's rows are counted when it is deleted, a swept file's by the run that swept it. A push answer that comes after its run was cut off frees the claim and moves the wait, and changes no count and no log. A warning made on a thread of ours reaches the host's log. Done-check case 4, 'receiver faults', passes at CI size.

**The risk its slice retires:** The wait is shared by the process, and a refusal is counted only when its file is deleted.

**Rules of the specification it builds:**

- Pushing (`core.push`): `RefuseFile`, `FailPush`, `EndPushWait`, `EndPushWaitForFinalPush`, `ReportFailedPushesAtEnd`, `IgnoreLateConfirmation`, `IgnoreLateRefusal`, `IgnoreLatePushFailure`
- Deleting and the disk limits (`core.delete`): `LoseStoredRow`, `CountSweptRowsLost`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'The hand-over', 'How the client reports its own failures'.
- `plan/plan.json`: `core.push`, `runtime.outbox`, `host.log`.
- `research/README.md`: the row on PyO3.

**Tests of the API proposal that join the repository's tests here:**

- `test_establishing.py::test_the_end_of_establish_is_bounded`
- `test_hand_over.py::test_a_lost_confirmation_is_repeated_and_recognised`
- `test_hand_over.py::test_a_receiver_that_is_down_and_comes_back_gets_every_row`
- `test_hand_over.py::test_a_refused_file_is_deleted_and_its_rows_counted_as_lost`
- `test_hand_over.py::test_any_other_answer_keeps_the_file_and_tries_again`
- `test_host_log.py::test_a_refused_file_is_logged_when_the_refusal_arrives`
- `test_host_log.py::test_failed_pushes_get_one_record_at_the_first_and_one_total`

**Check first:**

- The maintainer asked on 2026-12-18 that the number of warnings the client logs be considered, so that a host is not flooded. Read "The maintainer's note on how many warnings the client logs" in `CONTEXT.md`, and raise it with them before building what this ticket logs. A limit beyond the adopted rules is theirs to decide.
- Ticket 07 proved how a record made on a thread of ours reaches Python's `logging`. Build on what it found, and repeat its check at interpreter exit with a record made on a hand-over thread.

**Acceptance criteria:**

- [ ] A push that fails keeps its file, is counted, and starts a wait for the whole process: random up to `retry_initial_wait`, doubling to `retry_max_wait`. A confirmation or a refusal ends the wait and clears the doubling.
- [ ] A 422 whose body refuses that run and file marks the file refused and logs one warning with the reason cut to 200 characters. Its rows are counted as lost when the file is deleted, not before. Every other answer is an ordinary failure.
- [ ] A refused file that was swept from another run's folder adds its rows to the sweeping run's `swept_rows_lost` and logs one warning; the run that wrote it is not changed.
- [ ] A run that asks for a final push does not wait out the retry wait first: the wait ends when its queue is stored and its file closed.
- [ ] A lost confirmation is followed by a repeat of the same bytes, which the receiver answers with 200.
- [ ] A confirmation, a refusal or a failure that arrives after its run stopped working frees the claim's slot and moves the process's retry wait as it would have, and changes nothing else: no count, no warning, no delete. The three rules are driven in the core's test rig.
- [ ] While the receiver is down or slow, writes still return at once and rows are still stored.
- [ ] The first failed push is logged at once and the total when the run ends. A warning made on a hand-over thread reaches the host's log without a thread of ours calling into Python.
- [ ] The snapshot shows whether pushes are failing. Done-check case 4, 'receiver faults', passes at CI size. A block that asks for a final push and ends while the receiver is still failing ends at the shutdown limit ticket 15 built, and its files are pushed by a later run.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- The wait belongs to the process, not the run. A wait that one run's failed push starts holds up every run's pushes in the process and can outlast that run: `EndPushWait` does not ask that the run still works. Nothing clears the doubling when a run ends, so a later run's first failure doubles from where the limit stands, kept within its own confluence's two bounds.
- A push answer that arrives after its run has stopped working is built here: `IgnoreLateConfirmation`, `IgnoreLateRefusal` and `IgnoreLatePushFailure` free the claim's slot and move the process's wait as the answer would have, and change nothing else. The maintainer moved the three rules here from ticket 21 on 2026-12-18, because this is the first ticket that can reach one: a block that ends at the shutdown limit with an attempt still in the air. A late answer to an opening or a delete stays ticket 21's.
- The wait and its limit outlive a run, and so a test. Only a confirmation or a refusal clears the limit, and the next run in the process, the next test's too, starts no push until a wait in progress has ended. So each test that leaves a failed push unanswered sets small retry waits (`retry_initial_wait` of 10 ms and `retry_max_wait` of 50 ms, as the `small` fixture has): keep that for every test added here. The specification has nothing that sets the wait back for a new run, so build nothing that does, for the tests or otherwise.
- Ticket 10 left a stand-in for a push that does not end in a confirmation: the attempt ends, and its claim takes no further part in the push line. Take it out here: `FailPush`, `RefuseFile` and the wait replace it.

**Out of scope:**

- A file the client cannot read (ticket 19).
- Disk limits while the receiver is down (ticket 20).
