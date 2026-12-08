# 38: Settle the small questions and the Python rows

**Status:** ready-for-agent

**Blocked by:** none. It can run alongside tickets 34 to 37, and finishes before ticket 39 edits the specification.

**Recommended agent:** Claude Code, Opus 5.5 (`claude-opus-5-5`), medium effort. It needs `AskUserQuestion`.

**What to build:** The maintainer settles the remaining questions about tables, tenants and writes that the MVP cannot be built without, and accepts today's behaviour for the rest. The specification carries the answers.

**Questions it owns, to decide:**

- Open question 2: which tenant identifiers are accepted, whether an empty one counts as no tenant, and first, whether the MVP has a single tenant or an ordered key path.
- Open question 3: keyed writes and a full queue.
- Open question 16: default queue capacity and maximum row size, how a table gets its own, and what refuses a bad value.
- Open question 21: how a row's size is measured.
- Open question 24: which counter counts a write to another confluence's table.
- Open question 30: which counter counts a write after the data writer has died, and what becomes of the rows already queued.
- Open question 32: whether the Python client attaches a `NullHandler` to its logger. Its "Until decided" text states no behaviour, so there is nothing to accept.
- Open question 37: how Python raises for a write through a closed handle, whether that write is counted, and what Rust does.
- With no number today: which table kinds and which hosts the MVP supports; the Python row shape; and which values fit each column type.

**Questions it owns, to accept for now:** 9, 22, 23, 27, 28, 29, 33, 34 and 36 keep their "Until decided" behaviour for the MVP. Questions 4, 5, 13 and 31 wait until after it. Put these as short groups to accept, not as reopened questions. If the maintainer wants to change one, put that one alone. Open question 35 is not in either group: ticket 39 puts it, with how a task gets its location.

**Read first:**

- `CONTEXT.md`, "The pre-MVP tickets", for the maintainer's answers and how questions are put.
- `research/30-an-ordered-key-path-in-place-of-a-single-tenant.md`, "What would change here" and "What the findings bear on".
- `.scratch/prototype-confluence/README.md`, and the strawman index, D7 and the column mapping in `transectpy_sketch.py`. They are guesses to react to, not answers.
- Ticket 20's answers on open questions 24 and 30, and ticket 26's on open question 37.
- `research/14-a-library-logging-its-own-failures.md`, for the questions about logs and counters.

**What to put to the maintainer, in this order:**

1. **What the MVP supports.** Time series tables only, or keyed state too. Python hosts only, or Rust hosts as well. If keyed state is left out, open question 3 waits until after the MVP. If Rust hosts are in, open question 31 and the Rust halves of 27 and 37 must be decided here. Either way decision 0003 stands: the binding reaches the core through the Rust client crate. "Python hosts only" means the MVP supports no Rust host through that crate yet.
2. **Tenants.** A single tenant, or a key path. A key path changes the row, the storage and the hand-over. If it is chosen, put the follow-on choices in items 1 to 5 of research 30's "What would change here", and do not hand back until they are answered. Item 6, the hand-over and its names, goes to ticket 40: list what it must carry in the hand-back. Item 7, projection and access control, is outside the client.
3. **Limits and counters.** Open questions 3 (if it still applies), 16, 21, 24 and 30. Tickets 39 and 40 choose the layout, the engine and the hand-over's format after this ticket. Put open question 21 with at least one measure that names none of them, and say which choices here would wait on them.
4. **Python rows.**
   - The row shape. On 2026-12-01 the maintainer's direction was that the client should not raise for a missing or unknown field, and that typed dictionaries might fit. For each shape, say how a write names its table.
   - Whether the sketch's `Config`, `establish(reporter)` and `get_client` are the basis for the MVP's Python API. What the production reporter is given, such as a location or the receiver's address, follows tickets 39 and 40 and is not asked here.
   - Open questions 32 and 37.
5. **Values.** For each column type: the integer range, whether a Python `bool` or `int` fits a wider column, NaN and infinity, text that is not valid Unicode, naive and non-UTC datetimes, and what counts as JSON. "Nothing is converted" is settled. These say what it means.
6. **Accept for now.** The two groups above.

**What the specification must hold afterwards:** rules for the decided outcomes and counters, the meaning of `fits` and `size_of`, and a note in each accepted question that the maintainer accepts its behaviour for the MVP or has deferred it. The specification covers both languages, so the Python row shape is recorded in this ticket's hand-back for ticket 42.

**Out of scope:** the process model, shutdown and storage (ticket 39); names, reserved words and the hand-over (ticket 40); how third-party libraries reach a confluence (ticket 32's proposal, after the MVP); writing the API or its stub.

**Adversarial review:** Follow `REVIEW.md` at one key moment, before hand-back. Request both reviews: conformance from Codex with Astra (`gpt-6-astra`, high effort), and breakage from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. Questions to put to them:

1. Does every write have exactly one outcome and one counter, including after the data writer dies and to another confluence's table?
2. Could two developers build `fits` and `size_of` from the text and disagree about any value?
3. Does an accepted behaviour contradict a settled answer, or fail the first application?
4. Was anything recorded as accepted that the maintainer was not asked about?

**Acceptance criteria:**

- [ ] Every question to decide is answered by the maintainer, verbatim in the hand-back, or deferred by their answer about what the MVP supports
- [ ] The maintainer has accepted or deferred each question in the second list, and the question says so
- [ ] The rules model the answers to 16, 21, 24, 30 and 37, and to 2 and 3 where they change a rule, and `StandardFacade` states the answer to 32
- [ ] The hand-back states the Python row shape and the value rules for every column type
- [ ] The glossary, the count of open questions and every comment that cites a removed question are updated
- [ ] `just check-specs` and `just analyse-specs` are clean, and `just check` ends green
- [ ] Neon and Astra both reviewed, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [ ] No code and no dependency is added
