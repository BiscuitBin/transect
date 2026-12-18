# 10: One file, pushed, confirmed and deleted

**Status:** ready-for-agent

**Blocked by:** ticket 08, One row to disk; ticket 09, The test receiver

**External precondition:** The maintainer's choice of HTTP client. Whoever picks this ticket up asks for it first, as "Check first" says, and starts nothing else until it is answered.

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
- `research/06-evaluation.md`, which compares the four candidates for the HTTP client, and its section written after the maintainer's answer. Research sweep 1, question 1; sweep 5, question 7; sweep 6, question 5. `research/README.md`: the rows on `ureq`, `log`, hyper, tokio and `reqwest`.

**Tests of the API proposal that join the repository's tests here:**

- `test_file_maintenance.py::test_a_closed_file_is_pushed_confirmed_and_deleted`
- `test_file_maintenance.py::test_a_task_does_not_wait_for_its_push`
- `test_hand_over.py::test_a_push_names_its_run_file_producer_and_definitions`
- `test_run_diagnostics.py::test_positions_move_from_last_to_stored_to_confirmed`

**Check first:**

- The HTTP client is chosen here, by the maintainer: "Lets decide in ticket 10" (2026-12-18). Put the choice to them before anything is built on a client, with `research/06-evaluation.md`. The candidates are `ureq`, `reqwest`'s blocking client, hyper on a tokio runtime inside the pusher's thread, and a client of our own on `std::net`. What nobody has measured on macOS, and what would settle most: how far `ureq` runs past its limit while it uploads to a receiver that reads slowly. A client that brings tokio must build its runtime where a forked child never touches it. If the client chosen brings in a logging crate, ask in the same dialog whether decision 0013's sentence "A Rust logging crate is ruled out for the MVP" is to be changed: the maintainer's note allows such a dependency, and the record has not been edited.
- An answer that arrives before the whole file is sent: can the client still read it? If not, either the client asks first (`Expect: 100-continue`) or every receiver reads the whole request before it answers. The second binds the real collector too, so it goes to the maintainer.
- With an endpoint that names a host: does the attempt's limit hold while the name lookup hangs? `std` gives a lookup no time limit (sweep 5, question 7, read); `ureq` has one of its own (sweep 1, question 1, read). If the chosen client cannot bound it, stop and report before building on it.

**Acceptance criteria:**

- [ ] A closed file with no log is sent whole in one PUT, within `push_timeout` for the attempt. The hand-back and the documentation say what that limit covers: the connection, the upload and the answer, and whether the name lookup. One push runs at a time.
- [ ] On a confirmation the file is marked confirmed, deleted, and each of its stored rows counted as purged; the snapshot's confirmed position moves up.
- [ ] A run that asks for a final push waits until its files are pushed; any other run ends without waiting. Nothing cuts that wait short yet: the shutdown limit comes with ticket 15, and until then a final push to a receiver that never confirms does not end.
- [ ] A folder with no file left is removed once its run has ended.
- [ ] With a healthy receiver the whole file arrives, positions only increase, and files go oldest first.
- [ ] The receiver records exactly one request for each file.
- [ ] After a change that can make a file ready to push, the sealing of a file among them, the pusher is woken, and whoever wakes it does not wait for it. The pusher asks the core for work before it sleeps and after every wake-up, so that no change is lost between the check and the sleep. A wake-up overrides no rule: the turns between folders hold, and so does the wait after a failed push once ticket 16 builds it.
- [ ] A test with fake ports seals a file just as an idle pusher, with no wait running, is about to sleep, and the file is pushed.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- The maintainer chose on 2026-12-18 that the core picks the next file and the pusher is woken, over a queue that the data writer fills and over a pusher that asks on a timer. The plan had said only that the pusher wakes for its retry wait. How the wake-up is made depends on how the core's memory is shared, which is ticket 03's question and theirs.
- A hand-over thread holds the core's lock only to ask what is next and to report an answer, never during a request. The specification does not say which thread deletes a finished file: choose here and say so. Whatever is chosen, over a disk limit a finished file is still deleted while a push is in progress, and finished files are still deleted after the data writer has died.
- Redirects are not followed, and no proxy setting is read from the environment.
- A dependency may log. The maintainer, 2026-12-18: "for the mvp it's ok if a dependency logs if it allows us to simplify and write less code". The planning session reads that as leaving ticket 06 as it is: the client's own records go through its own queue to Python's `logging`, and through no logging crate.
- An answer that arrives after its run has stopped working matches no rule built here: `ConfirmFile` requires a working run, and the rules for a late push answer are ticket 16's. Until then it changes nothing: no count, no log, no delete, and not the claim, which still shows its push in progress. That claim is then not released, and the process starts no other push for as long as it lives (`BeginPushFile`). Build nothing here to free it. A run with no final push that ends while its push is running is the way to reach this, and no test that joins here does.
- A push that ends in anything but a confirmation has no rule until ticket 16, and it happens from this ticket on: two tests that ticket 08 joined, `test_storing.py::test_positions_only_increase_across_a_runs_files` and `test_storing.py::test_a_file_closes_on_age`, close files while their run is established, with nothing listening at the endpoint. Until ticket 16 is done, in this ticket and every one that lands before it, such an attempt ends and frees the process's one push; its file is kept; its claim takes no further part in the push line, so it starts no other push and holds up no other claim; and no count, status or log changes. Build no wait, no second attempt and no count here: ticket 16 builds `FailPush`, `RefuseFile` and `EndPushWait` in place of this. Name it in the hand-back.
- `just lock` and `just sync`, which reach the network, are authorised for the HTTP client's crate, if the maintainer's choice is one, and for nothing else (the maintainer, 2026-12-18).

**Out of scope:**

- Any answer but a confirmation (ticket 16).
- Other runs' folders (ticket 12).
- The shutdown limit (ticket 15).
