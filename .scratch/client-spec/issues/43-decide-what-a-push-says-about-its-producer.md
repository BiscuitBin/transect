# 43: Decide what a push says about its producer

**Status:** waiting on ticket 40

**Blocked by:** ticket 40, which decides what a push is. Ticket 41 waits for this ticket.

**Recommended agent:** Claude Code, Opus 5.5 (`claude-opus-5-5`), high effort. It needs `AskUserQuestion`.

**What to build:** The maintainer decides what a push says about who produced its rows, where each part comes from, and how the host reads the run id for its own logs. The specification carries the client's side as rules.

**Why it exists:** Ticket 40 asked whether naming only the run is enough for the MVP. The maintainer chose "Design it now". Their answers are in ticket 40's hand-back. Do not ask these again:

- A push should be able to say which application or service, which pod or machine, which process or task, and which library or component produced its rows.
- Verbatim: "As part of the mvp, the run id should be available to the client so that they can add it to their log events, so that logs and data from Transect can be correlated. Later after the mvp we should look at integrating with otel so that we can capture trace/span id's."

**Questions it owns:** open question 40: what a hand-over says about who produced its rows.

**Read first:**

- `CONTEXT.md`, "The pre-MVP tickets" and "Standing guidance from the maintainer".
- Ticket 40's hand-back: what is pushed, the layout of the file, and "Who produced the rows".
- Ticket 39's hand-back: the layout, what a swept run passes on, and the plan for one writer after the MVP.
- `research/31-how-an-application-and-its-components-identify-themselves.md`, "Fit" and what it says the findings bear on.

**What to put to the maintainer, in this order:**

1. **The parts.** For each of the four: its fields, whether it is required, and whether the host gives it, Transect works it out (such as the host name and process id), or both. What establish does when a required part is missing.
2. **Where each part lives.** Once in each file, with each table's definition, or on each row. After the MVP one writer will store rows for every process, so a file may then hold rows from several. An identity kept only once in a file would not survive that.
3. **Library or component.** Whether it means who declared a table, who wrote a row, or both, and how a third-party library states it without the host's help.
4. **The run id in the host's logs.** The diagnostics snapshot already exposes it. Whether the MVP also needs an easier way to reach it, and what a task's logs need so that its rows can be matched.

**Check each option against these:**

- A swept file has nothing but its own contents to say who produced it, so the identity must be in the file.
- The layout inside the file is a contract. A receiver ignores what it does not know in the schema `transect`, and names that start with `_transect_` are free for the client to add.
- A write never fails and never blocks, and the client coordinates with nobody to make an identity.
- Values such as a host name may be sensitive: say what is sent by default.

**What the specification must hold afterwards:** what a run knows about its producer, where it came from, what establish refuses, and what a hand-over exposes. The layout in the file is recorded in this ticket's hand-back for ticket 42.

**Out of scope:** OpenTelemetry, and trace and span ids, which wait until after the MVP; a registry of producers; anything the collector adds; sign-in.

**Adversarial review:** Follow `REVIEW.md` at two key moments: once the answers are recorded and before the specification changes, and before hand-back. At each, request both reviews: conformance from Codex with Astra (`gpt-6-astra`, high effort), and breakage from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. Questions to put to them:

1. For a row from a normal task, a killed task, the parent and a third-party library: can the receiver name all four parts?
2. Does the design still work when one writer stores rows for every process?
3. Can a missing or wrong identity make a write fail, lose a row or stop the host for a reason the maintainer did not choose?
4. Could someone build the client and the receiver apart, from the text alone?
5. Does every change match a recorded answer, and is anything filled in marked "Derived"?

**Acceptance criteria:**

- [ ] Open question 40 is answered by the maintainer, verbatim in the hand-back
- [ ] The hand-back gives a worked example: one file from a task, with all four parts
- [ ] The rules, surfaces and invariants hold the answers, and the count of open questions, the glossary and every comment that cites open question 40 are updated
- [ ] `just check-specs` and `just analyse-specs` are clean, and `just check` ends green
- [ ] Neon and Astra both reviewed at each key moment, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [ ] No code and no dependency is added
