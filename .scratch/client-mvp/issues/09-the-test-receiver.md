# 09: The test receiver

**Status:** ready-for-agent

**Blocked by:** ticket 08, One row to disk

**External precondition:** None beyond its blockers.

**Slice:** 3, One file to the receiver.

**What to build:** A small HTTP server in the Python tests takes a PUT of a file, checks it as decision 0013 says every receiver must, stores it and answers 201, 200, 422 or 500. It records every push, row, definition and producer, and can be told to be down, be slow, refuse, fail or lose a confirmation.

**The risk its slice retires:** The request and its answers are a contract with a collector built elsewhere.

**Rules of the specification it builds:** none of its own. It is something the other tickets stand on, or a check.

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'The hand-over'.
- Ticket 45's hand-back: 'The request as chosen'. Ticket 43's: 'The test receiver and the done check'.
- `plan/plan.json`: `tests.receiver`.
- `api/tests/conftest.py`: the `Receiver` and `Push` protocols and the `receiver` fixture. Every test that takes the receiver is written against them.
- Research sweep 2: question 13.

**Acceptance criteria:**

- [ ] A PUT to `/v1/runs/<run id>/files/<file number>` stores the file and answers 201 for a first store and 200 for a repeat with the same bytes, each with a body that confirms the run and file.
- [ ] It checks in decision 0013's order: the format version, then whether it already holds that run and file, then the contents of a file it does not hold. A format version it does not know gets 415, on every push, a repeat too. A repeat whose SHA-256 differs is refused.
- [ ] A body shorter than its `Content-Length`, and a push of a file it is still storing, each get an ordinary error: never a 422, and never the answer for a repeat.
- [ ] A new file with broken producer data, a NULL where none may be, two rows for one keyed slot, or any other break of the layout gets 500, never a refusal. Only a 422 whose body names the run and file is a refusal.
- [ ] A file with no data rows is stored and confirmed like any other.
- [ ] It records every push and repeat, the most requests it held open at once, every row, table definition and producer it receives, and the rows of a file it refuses, for the tests to read. Wherever a test reads a run id from it, it gives text, not the `UUID` object the `duckdb` package may return. It records as a test failure: a repeat whose bytes differ, a file whose inner run id or file number is not the request's, and a row whose `_transect_run_id` names no row of `transect.producers` in its file.
- [ ] It is the `Receiver` of `conftest.py`, and the `receiver` fixture is built here. When a test ends, the fixture fails it if the receiver recorded a test failure. The receiver's own tests that plant one read the record and clear it before they end.
- [ ] It can be told to be down, for all. For every push or for one named file (a run id and a file number) it can be told to answer slowly, to refuse, to answer an ordinary error with the status the test names, or to store the file and lose the confirmation, which it does by closing the connection with no answer, so the client's attempt fails at once and not after `push_timeout`; once, or until the test stops it. A refusal it was told to give is sent only after it has read the whole request, as its own refusals are, so that any client can read it. That binds the test receiver only: whether the real collector must read a whole request before it answers is still open (ticket 10). Done-check case 4 needs "always 413 for one swept file" and then "the error stops".
- [ ] It handles each request on a thread of its own (`http.server.ThreadingHTTPServer`, or the same built by hand), so a slow answer holds up no other request and two requests can be open at once.
- [ ] Its own tests pass with files made by ticket 08, and it is never part of the wheel. Two of them show what only such a server can: two requests held open together give `most_at_once() == 2`, and a second push of a run and file whose first push it is still storing gets an ordinary error.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- These checks bind every receiver, the test receiver and the real collector alike. This repository builds only the test receiver.
- The `duckdb` Python package is already in the development environment, since ticket 02.
- Requests overlap, so what the receiver records and stores is shared between its threads: guard it with a lock.

**Out of scope:**

- The client's side of a push (ticket 10).
