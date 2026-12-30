# Review of the build plan and its 23 tickets: round 1

Reviewed at commit `134ab53`, on 2026-12-18 UTC: `plan/plan.json`, `plan/check_plan.py` and every file under `issues/`, against decision 0013, the specification, the hand-backs decision 0013 adopts, the API proposal and the research index.

| Who | Model | Lens | Run |
| --- | --- | --- | --- |
| Author | Claude Fable 5.2 | | The planning session |
| Astra | `gpt-6-astra`, through Codex, read-only | Conformance | Session `01a2878b-aaf5-7b82-b792-6d1ce9330280` |
| Neon | `gemini-4-neon-high`, through agy, writes denied | Breakage | Conversation `cc3ba0ce-7ae0-4b94-86e5-3a2b775b068c` |
| Triage | Claude Fable 5.2, four subagents that wrote neither the plan nor a review | | Two for each review |

Each reviewer read its own copy of the repository's tracked files, outside the worktree. Measured after both ended: all 361 files of each copy still had the SHA-256 taken before the review, and the worktree was unchanged.

Astra gave 21 findings and 3 suspicions. Neon gave 31 findings, several in parts, and 3 suspicions. Many are the same fault seen twice, so they share a row below. An id that starts with A is Astra's and one with N is Neon's; S marks a suspicion.

**The count.** Of 52 findings, 49 are valid in whole or in part. Three are not (N5, N17 and N28), and neither are seven parts of others: N4a, N13c, N15b, N22.5c, N25b, N27a and N31.3. Two need the maintainer: A14 with N20, and N27b. Three changes touch what the maintainer approved as a list, and are put to them: two new blocking edges, and one rule moved to another ticket.

## What the two reviewers both found

| Ids | Finding | Verdict | Resolution |
| --- | --- | --- | --- |
| A1, N18 | One hand-over thread pushed, opened, deleted and swept. Nothing could be deleted or swept while a push was held open, which done-check case 5 and the specification's `FileMaintenance` guidance require | Valid | The data writer keeps the run's own disk limit after each batch. The hand-over is a pushing thread and, in a sweeping run, one more thread that looks for leftovers, opens them and keeps the root's limit. `plan.json` (`runtime.writer`, `runtime.handover`) and tickets 10, 12 and 20 say so. Which thread deletes a finished file at other times, and which recovers a run's own file with a log, stay the build's |
| A4, N6 | A test given to ticket 03 opens a handle and writes, which is ticket 04's | Valid | The test joins with ticket 04 |
| A5, N8 | A test given to ticket 07 takes the `production` fixture, which needs the test receiver of ticket 09 | Valid | The test builds its own reporter with an endpoint nothing listens on. `check_plan.py` now fails when a test's ticket does not wait for the ticket that builds a fixture the test takes |
| A6, N9 | Tickets 02 and 08 read files back with the `duckdb` Python package, which ticket 09 was to add | Valid | The package joins with ticket 02 |
| A7, N13 | A final push was promised "inside the shutdown limit" in ticket 10, and a test of ticket 16 made a final push to a receiver that is never there, before the shutdown limit of ticket 15 exists | Valid. N13c, that case 4 also needs ticket 21, is not: ticket 21 waits on ticket 16 | **Ticket 16 now waits for ticket 15**, which changes an approved edge and is put to the maintainer. Ticket 10 no longer promises the limit. The other way, which the triage of Neon's review preferred, changes the test and adds no edge. It was not taken, because done-check case 4 says "a block ends within its limit" while the receiver is down, and without ticket 15 that can be shown only for a block with no final push |
| A8, N7 | A test expects position 1 after one write to a fake run. `AcceptRowOnFakeReporter` gives a fake run no positions | Valid | The test expects 0 |
| A9, N12 | Three tests of ticket 16 wait inside the block for a push, with the default limits, under which no file closes for five minutes | Valid | The three use a confluence whose files close after 200 ms. Two waits now read the client's own snapshot, not the receiver |
| A10, N11 | A test writes 60,000 rows at full speed into the default queue of 10,000 and waits for all of them to be stored | Valid | The test's queue holds 60,000. Ticket 08 says that no test fills the queue before ticket 14 |
| A11, N19a | Ticket 20 let an own file go at a disk limit "only after one push attempt". The specification says that only of a file closed because of the limit. No ticket closed the open file for the limit | Valid | Ticket 20's criteria now follow `is_next_at_limit`, `awaits_push_attempt` and `needs_to_close_open_file_at_limit`. That branch of `CloseOpenFile`, ticket 08's rule, is shown in ticket 20 |
| A14, N20 | Ticket 04 called the stub "approved", though choices 21 to 24 of `api/DECISIONS.md` were made after the maintainer's answer and not put to them. Ticket 03 builds choice 22 | Valid. **Needs the maintainer** | Tickets 03 and 04 name the four choices and build none of them before the maintainer has answered. The four are put in a dialog, and `CONTEXT.md` records the answer |
| A15, N22.3 | "A TypedDict defined inside a function under the future import is refused" is wider than what sweep 4 measured, and the check on Python 3.11 was in no ticket | Valid | Only a declaration whose annotations cannot be resolved is refused. Ticket 03 checks first on Python 3.11 and 3.14. Measured by the triage on 3.14: a function-local TypedDict whose annotations resolve is read correctly |
| A16, N22.1, N22.2 | The research index gave two checks to tickets that did not list them: `getrandom` in the lockfile, and `proptest` on the pinned toolchain | Valid, and wider: the run id comes due in ticket 03, which can run before ticket 01's lockfile exists | "Check first" items in tickets 03, 04 and 07 |
| A17, N24 | "DuckDB's own disk faults cannot be made from Rust" overstates sweep 1. Sweep 2 and ticket 41 made several from outside the process | Valid | The sentence is corrected in `plan.json`, the research index and tickets 17, 18 and 19. Ticket 17 checks first which real faults its tests will make, and its hand-back lists each failure as exercised against the real driver, through the fake store only, or not at all |
| A18, N22.4, N23 | The plan called fork low-risk and put the fork hook before the process id check. The sweeps advise the other order, because a forked child can inherit the core's lock held by a thread that is not there. No test forked from a process with a live production run | Valid | Ticket 07 checks the lock's shape first, when the first thread of ours is built. Ticket 22 has a "Check first" and a criterion for a child forked while a production run is at work. `plan.json` and the research index are corrected |
| A19, N26 | `plan.json` said slice 2 proves that a record made on a thread of ours reaches Python's `logging`. The tickets prove it in ticket 16 | Valid | The plan now says what the tickets do: ticket 16 proves it. Whether to prove it earlier, with a record made only for the test, is put to the maintainer |
| A20, N16.3 | The test for one push at a time in each process could not overlap two pushes and only counted them | Valid | The test makes two files ready together and asks the receiver for the most requests it held at once, which ticket 09 now records |
| A21, N31.5 | Three texts said each rule is in one slice. `check_plan.py` only rejected a rule in no slice | Valid | The check and a planted fault are added |

## Astra's other findings

| Id | Finding | Verdict | Resolution |
| --- | --- | --- | --- |
| A2 | A panic was caught only at the top of the writer thread, so one bad batch would stop the writer for the run. The specification's `Storing` guidance asks that the handling of one batch contain a panic | Valid | Two levels: ticket 17 contains a panic inside one batch, and ticket 18 catches what escapes it |
| A3, N4a | Tickets 04 and 08 raise `FailureCounted` before ticket 06 builds the rules that answer it | Valid and minor. Neon's half is true and trivial | One point to know in each ticket: raise it, and until ticket 06 a failure is counted and not logged |
| A12 | Ticket 20 said a refused file's rows are never counted as lost, and ticket 21 counted every stuck delete | Valid | Both criteria now follow `DeleteFinishedFile` and `CountStuckDelete` |
| A13 | Ticket 21 told the builder to name a gap where the specification's prose asks for a behaviour: a counting open still running at the shutdown limit | Valid, and narrower: two of the three things asked already follow from the rules | Ticket 21 builds the third, that the claim is kept until the open stops, because the prose is Derived and ticket 41's hand-back lists it to be followed. The gap in the rules is told to the maintainer and left as it is |
| AS1 | An attempt's time limit may not hold while a name lookup hangs | Confirmed as a gap | Ticket 10 checks it first and says what the limit covers. `plan.json` names it as a cost of a client on `std` |
| AS2 | The age-close test leans on the file reader listing only closed files | Confirmed | The reader's contract is written in `conftest.py`, and ticket 08 builds it |
| AS3 | The reviewer could not run the gates in its copy | Not a finding | The triage ran both lines of `just build-plan` at `134ab53`, and both passed |

## Neon's other findings

| Id | Finding | Verdict | Resolution |
| --- | --- | --- | --- |
| N1 | `DiscardWriteWhileClosing` cannot be reached in ticket 04: a fake run is never closing between two steps | Valid | **The rule moves to ticket 08 and slice 2**, the first with a handle and a run that stays closing. It is put to the maintainer. A comment in the specification says a fake reporter records such a write; by the rules it cannot happen. That is told to the maintainer and not settled here |
| N2 | `FinishOpeningSealedFile` has no own file to act on in ticket 13 | Valid in part: a leftover can be scripted there | The own-file criterion moves from ticket 13 to ticket 17, where such a file first exists. The rule stays |
| N3, N15c | Two cases need both of two tickets that have no order: an own file with a log that cannot be opened (17 and 19), and a disk limit measured after a failed batch (17 and 20) | Valid, small | Each ticket says that whichever is done second drives the case. No edge |
| N4b | Ticket 04 owns `RefuseOversizeRow`, and its one test was in ticket 05 | Valid, small | The test joins with ticket 04, which measures text and integers |
| N5 | Two components' names do not cover every rule they own | Not valid: true and trivial | None |
| N10 | Two tests read tenant levels as `org` and `project`. Layout version 1 names the columns `_transect_tenant_<level>` | Valid | The tests read the layout's names |
| N14a | The second burst run can leave an unclosed file, which only ticket 13 can sweep | Valid | **Ticket 15 now waits for ticket 13**, which changes an approved edge and is put to the maintainer |
| N14b | `test_the_totals_add_up` fails if the shutdown limit falls between storing and pushing | Valid | The test uses the done check's limit of 20 seconds and asserts that nothing was lost at shutdown |
| N15a | The disk-limit test fills a queue no earlier ticket bounds | Valid | The test's queue holds its 200,000 rows |
| N15b | The same test needs the shutdown limit | Not valid: it has no final push, so its block ends | None |
| N16.1 | `test_the_end_of_establish_is_bounded` writes nothing, so it passes with no limit at all | Valid | Rewritten with a final push that cannot succeed. It joins with ticket 16, which now has both the failed push and the limit |
| N16.2 | `test_a_task_does_not_wait_for_its_push` starts no push | Valid in part | Its docstring says what it shows. The stronger case is the rig's |
| N16.4 | The sweeping-parent test left its block before the parent had deleted the folder | Valid | One more wait |
| N17 | The edge from ticket 09 to 22 is not genuine, and six edges are implied by others | Not valid: the test takes the receiver's fixture, and a graph need not be minimal | None |
| N19b | Ticket 20 measured the root's limit "after every batch". A sweeping parent that writes nothing has no batch | Valid | The root's limit is measured each time the run sweeps |
| N21 | Ticket 08 said only that an empty file is not closed for age | Valid | An open file with no data rows is left open whatever its age or size |
| N22.5 | Two DuckDB settings were measured only on the Python wheel: `async_threads=0`, and the lock-down settings | Valid. A third part, `ryu` in the lock, is trivial | "Check first" items in tickets 01 and 08 |
| N25 | The plan put the loss of an early answer among the costs of a client of our own only. `ureq` has it too | Valid. The part on one JSON crate is trivial, and is corrected too | `plan.json`, `drivers.http` |
| N27a | The check on which DuckDB calls panic waits for ticket 17 | Not valid: neither path is reached by what ticket 08 builds | One point to know in ticket 08 |
| N27b | Large rows, and DuckDB with a push loop in each task, are first measured in the last ticket | Valid. **Needs the maintainer** | Nothing is changed. Whether to measure each once, early and small, is put to them |
| N28 | Tickets 03 and 08 are too large, and ticket 21 is out of slice order | Not valid: the maintainer answered "About right" with what each ticket delivers in hand | None. This round added "Check first" items to both tickets, which the report says |
| N29 | Three things decision 0013 asks the documentation to say were in no criterion, and two guarantees mapped to a slice had no ticket | Valid | Criteria in tickets 04, 05 and 12, and two corrections to `plan.json` |
| N30 | Ticket 09 left out six things decision 0013 asks of the test receiver: 415 for an unknown format, faults for one named file, the rows of a refused file, positions compared within one run, a short body and a file still being stored, and three test failures it must record | Valid. The fourth belonged to ticket 11 | Criteria in tickets 09 and 11 |
| N31 | Tickets 12 and 13 left out ticket 43's additions to the done check. Ticket 02 left out "whether any other name must be reserved". Ticket 01 did not say how Python is added to `wolfi-base`, and one way hides a missing library | Valid. A part on repeating the dependency rule is trivial | Tickets 01, 02, 12 and 13 |
| NS1 | The lockfile claims cannot be checked | Cannot be confirmed: no lockfile has the `duckdb` crate yet | Tickets 01, 03 and 07 read it |
| NS2 | Behaviour on macOS and on aarch64 Linux | Cannot be confirmed without a build | Ticket 23's hand-back names each machine's architecture |
| NS3 | A lock taken on a file its holder has just removed | Confirmed in part, and it belongs to ticket 12 | A point to know and a "Read first" line in ticket 12 |

## Seen by the triage, and not in either review

- The `duckdb` package may give a run id as a `UUID`, where the tests compare it with text. The file reader and the receiver give it as text, and `conftest.py` says so.
- No ticket says whether `just lock`, which reaches the network, is authorised for the dependencies it adds. That is the maintainer's to say and is put to them.

## What the author checked after the reviews

Measured with a script over all 91 tests: only the two tests of A4 and A5 took a fixture that a later ticket builds. The script's check is now part of `check_plan.py`. The reviewers found two more classes of fault by sampling: a wait the default limits can never satisfy, and an assertion the specification contradicts. For the first, the author read all 12 waits the tests now make, each against the limits its confluence has, and found none left. The second was not swept across all 91 tests: round 2 is asked whether a conforming client passes each test at its ticket.

`just api-proposal` passes on the changed tests: mypy and pyright report nothing, and both positive controls fail as they must. `ty` reports 12 lines, as before the changes.
