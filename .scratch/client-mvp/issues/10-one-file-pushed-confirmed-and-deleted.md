# 10: One file, pushed, confirmed and deleted

**Status:** ready-for-agent

**Blocked by:** ticket 08, One row to disk; ticket 09, The test receiver

**External precondition:** The maintainer's choice of HTTP client.

**Slice:** 3, One file to the receiver.

**What to build:** The MVP's sentence at its smallest: a closed file is pushed to the test receiver, confirmed, deleted, and its rows counted as purged. A run asked for a final push waits for it, and the empty folder is removed.

**The risk its slice retires:** The request and its answers are a contract with a collector built elsewhere.

**Rules of the specification it builds:**

- Pushing (`core.push`): `BeginPushFile`, `ConfirmFile`
- Deleting and the disk limits (`core.delete`): `BeginDeletingFile`, `DeleteFinishedFile`, `PurgeFileRow`
- Folders and claims (`core.claim`): `RemoveEmptyLocation`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'The hand-over' (Protocol), 'What code is authorised'.
- `plan/plan.json`: `core.push`, `core.delete`, `drivers.http`, `runtime.handover`.
- Research sweep 1, question 1; sweep 5, question 7. `research/README.md`: the row on `ureq` and `log`.

**Tests of the API proposal that join the repository's tests here:**

- `test_file_maintenance.py::test_a_closed_file_is_pushed_confirmed_and_deleted`
- `test_file_maintenance.py::test_a_task_does_not_wait_for_its_push`
- `test_hand_over.py::test_a_push_names_its_run_file_producer_and_definitions`
- `test_run_diagnostics.py::test_positions_move_from_last_to_stored_to_confirmed`

**Check first:**

- An answer that arrives before the whole file is sent: can the client still read it? If not, either the client asks first (`Expect: 100-continue`) or every receiver reads the whole request before it answers. The second binds the real collector too, so it goes to the maintainer.

**Acceptance criteria:**

- [ ] A closed file with no log is sent whole in one PUT, within `push_timeout` for the attempt. One push runs at a time.
- [ ] On a confirmation the file is marked confirmed, deleted, and each of its stored rows counted as purged; the snapshot's confirmed position moves up.
- [ ] A run that asks for a final push waits, inside the shutdown limit, until its files are pushed; any other run ends without waiting.
- [ ] A folder with no file left is removed once its run has ended.
- [ ] With a healthy receiver the whole file arrives, positions only increase, and files go oldest first.
- [ ] The receiver records exactly one request for each file.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- The hand-over thread holds the core's lock only to ask what is next and to report an answer, never during a request.
- Redirects are not followed, and no proxy setting is read from the environment.

**Out of scope:**

- Any answer but a confirmation (ticket 16).
- Other runs' folders (ticket 12).
