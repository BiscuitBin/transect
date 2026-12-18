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
- Research sweep 2: question 13.

**Acceptance criteria:**

- [ ] A PUT to `/v1/runs/<run id>/files/<file number>` stores the file and answers 201 for a first store and 200 for a repeat with the same bytes, each with a body that confirms the run and file.
- [ ] It checks in decision 0013's order: the format version, then whether it already holds that run and file, then the contents of a file it does not hold. A repeat whose SHA-256 differs is refused.
- [ ] A new file with broken producer data, a NULL where none may be, two rows for one keyed slot, or any other break of the layout gets 500, never a refusal. Only a 422 whose body names the run and file is a refusal.
- [ ] A file with no data rows is stored and confirmed like any other.
- [ ] It records every push and repeat, and every row, table definition and producer it receives, for the tests to read.
- [ ] It can be told to be down, be slow, refuse the next file, fail the next push, and lose the next confirmation.
- [ ] Its own tests pass with files made by ticket 08, and it is never part of the wheel.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- These checks bind every receiver, the test receiver and the real collector alike. This repository builds only the test receiver.
- The `duckdb` Python package joins the development environment here, pinned, with its reason.

**Out of scope:**

- The client's side of a push (ticket 10).
