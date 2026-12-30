# Review of the build plan and its 23 tickets: round 2

Reviewed at commit `72d36ab`, on 2026-12-18 UTC: what round 1 changed, and all 91 tests of the API proposal, each against the ticket the plan gives it. This is the last round. What it changed has been checked by the gates and read by the author, and by no reviewer.

| Who | Model | Lens | Run |
| --- | --- | --- | --- |
| Author | Claude Fable 5.2 | | The planning session |
| Astra | `gpt-6-astra`, through Codex, read-only | Conformance | Session `01a287b7-87b7-7d72-9aa8-938403361f20` |
| Neon | `gemini-4-neon-high`, through agy, writes denied | Breakage | Conversation `2d69861e-3261-4e2b-8910-38e44c326470` |
| Triage | Claude Fable 5.2, three subagents that wrote neither the plan, a review nor a round 1 resolution | | One for Astra, two for Neon |

Measured after both ended: all 362 files of each reviewer's copy still had the SHA-256 taken before the review, and the worktree was unchanged.

Astra gave 5 findings and 2 suspicions. Neon gave 12 findings and 2 suspicions. All 17 findings are valid in whole or in part. One part is not: Neon's case that round 1 was wrong to reject N15b. An id that starts with 2A is Astra's and one with 2N is Neon's; S marks a suspicion.

**No resolution needed the maintainer.** One question came out of the round and is put to them: whether the three rules for a push answer that comes too late move from ticket 21 to ticket 16 (2N7).

## Fixes of round 1 that were missing, partial or wrong

| Id | Finding | Verdict | Resolution |
| --- | --- | --- | --- |
| 2A1 | Round 1's criterion for a panic made every call cost "the batch in hand". Only a store does | Valid | Ticket 17 gives each of the four calls its own rule: an open loses the batch that needed the file, a store the batch in hand, and the test query and a close lose nothing. `plan.json`, `runtime.writer`, follows |
| 2A4, 2N5a | The research index still said a class defined inside a function cannot be resolved | Valid, small | The row is narrowed, and says what the triage measured on Python 3.14.10 |
| 2A5 | Round 1's corrected cost of the HTTP client said an early answer "is lost". The sweep says it can be | Valid, small | `plan.json`, `drivers.http`: "may be lost", when the receiver then closes or resets, and asking first helps only where the receiver honours it |
| 2N1, 2N12 | Tickets 03 and 04 forbid building stub choices 21 to 24 before the maintainer answers, and named no wait. The two new edges, the moved rule and `just lock` had none either | Valid | Each ticket that waits says so under "External precondition", and `plan.json` has the same words: tickets 01, 02, 03, 04, 07, 08, 15 and 16. `CONTEXT.md` lists every wait |
| 2N2 | Nothing asked the test receiver to handle two requests at once, so "at most one at once" proved nothing. Measured by the triage: Python's plain `HTTPServer` holds one request at a time | Valid | Ticket 09: each request on a thread of its own, and two tests of the receiver that only such a server can pass |
| 2N3 | Ticket 12 did not say that the look for leftovers has a thread of its own, and ticket 16 said "the hand-over thread" | Valid, small | A criterion and a point to know in ticket 12; one word in ticket 16 |
| 2N4 | The receiver records test failures "which every test checks at its end", and nothing checked them | Valid | The `receiver` fixture, which ticket 09 builds, fails a test that ends with one recorded. Ticket 09 reads `conftest.py` first |
| 2N5b, 2N5d | The index gave the `getrandom` check to ticket 07 only. Tickets 08 and 09 did not say that a run id is given as text | Valid, small | One row, and a clause in each ticket |
| 2N5c | The plan's map of fixtures named 3 of 12, so the new check could miss a test that takes another | Valid. No test was misplaced | The map names every fixture a ticket builds. Measured: the check passes, and reports a test moved to a ticket that lacks its fixture |
| 2N8 | "Without root" was claimed of three ways to make a real fault and measured for one. `plan.json` and ticket 17 named different tools | Valid | Both now say what each sweep measured and where: the file-size limit needs no privilege; the sweep does not say what `strace` had; `unreliablefs` needs a device a container may not give. Ticket 17 finds out what CI allows |
| 2N6a | Round 1 rejected N15b for a wrong reason | Not valid | None. The disk-limit test has no final push, so its block ends with or without the shutdown limit |
| 2N6b | Round 1 rejected N13c for a reason that does not answer it: a late push answer can be reached in ticket 16 | Valid in part. No edge is needed | See 2N7 |

## Faults the fixes made, or left

| Id | Finding | Verdict | Resolution |
| --- | --- | --- | --- |
| 2N7 | Tickets 10, 16 and 21 disagreed on what a push answer does when it comes after its run has stopped working. The rules for it are ticket 21's | Valid | Nothing moves. Tickets 10 and 16 say that until ticket 21 such an answer changes nothing, the claim it belongs to stays held, and the process then starts no other push. A test that ends a block at the shutdown limit can meet this if an attempt is in the air at that instant: seldom, and nobody has measured how seldom. **Put to the maintainer:** moving the three rules to ticket 16 removes it |
| 2N10 | From ticket 10 to ticket 16 a push that does not end in a confirmation has no rule, and two tests of ticket 08 make one every run | Valid | A point to know in ticket 10: until ticket 16 such an attempt ends, frees the process's one push, keeps its file and takes its claim out of the push line, with no wait, count or log. Ticket 16 takes the stand-in out. No change to the two tests removes the failed push, and moving `FailPush` to ticket 10 would move three or four rules and add an edge |

## Tests a conforming client could fail

Both reviewers read all 91 tests.

| Id | Finding | Verdict | Resolution |
| --- | --- | --- | --- |
| 2A2 | The position test required every file's rows in order as read. The rules order positions between files only | Valid | The test sorts within each file |
| 2A3 | The full-queue test required a refusal. A writer that keeps up refuses nothing, and nothing in Python can hold the writer | Valid | The test asserts what holds at any pace of the writer: the queue within its limit, the quiet table never refused, at most one row evicted, every write counted once. **It no longer shows that a full queue refuses or evicts.** The core's tests show that, and ticket 14 says so |
| 2N9 | The retry wait belongs to the process, so a test that leaves a failed push behind holds the next test's push. Read from `FailPush`: the bounds are the failing run's, and only a confirmation or a refusal clears the doubling | Valid. One part is not: no test fails this way run alone | The four tests that leave a wait, and the helper three others share, set retry waits of 10 and 50 ms. Ticket 16 says to keep that for every test added |
| 2N11 | The disk-limit test wrote the same 100 characters 200,000 times. With a small block size or an early checkpoint, both open to the build, the folder may never pass its limit | Valid | Each name is 100 random characters, which no file stores in under 75 bytes. The triage found the same fault in the position test, fixed the same way |
| 2AS1 | The lost-confirmation test passes or fails by how the receiver loses the confirmation, which nothing said | Confirmed as a gap | The receiver closes the connection with no answer, as the worked examples of tickets 40 and 45 have it |
| 2NS1 | A child forked from a process with threads may abort on macOS in code that is not ours | Cannot be confirmed without a build | Ticket 22 checks it first and stops if it fails |
| 2NS2 | CI may not allow the Linux fault tools | Cannot be confirmed from the files | Ticket 17's check, under 2N8 |

## Seen by the triage, and not in either review

- `plan.json` pointed two guarantees about positions at a test file that reads no position. They now point at the test that does.

## What the author checked after the fixes

Round 2 made a late push answer matter: until ticket 21 it leaves its claim held. So the author read every wait that ends a block with no final push, to see whether a push answer can still be in the air when the block ends. One test could leave one there almost every run: `test_every_stored_row_of_a_killed_task_arrives` left its block as soon as the receiver held the rows, before the parent had taken the confirmation. It now waits for the task's folder to go, as its sibling does. Every other such block ends on something the client itself reports, or makes no push while established.

## What was run after the fixes

`just build-plan` passes, and its self-test reports all 18 planted faults. `just api-proposal` passes: mypy and pyright report nothing on the changed tests, and both positive controls fail as they must. `ty` reports 12 lines, as before. No test has been run: no client exists.
