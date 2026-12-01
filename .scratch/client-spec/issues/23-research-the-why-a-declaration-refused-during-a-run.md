# 23: Research the why: a declaration refused during a run

**What to build:** The maintainer can see why comparable libraries fail loudly, or quietly, when a definition is refused after the program has started, and whether those reasons hold for this client, for a table declared while a run is in force. This ticket delivers findings. It recommends no answer, does not edit the specification and adds no code.

The maintainer asked for it on 2026-12-01, in ticket 20. Ticket 15 had put this question: "The specification gives the reason declaring may fail loudly as "it runs at start-up, where the developer can see it". Should that reason cover a table declared during a run, or should ticket 16 take up that case with the rest of the failure posture?" The answer was "Hand it to ticket 16". Ticket 16 ran in parallel from the same base and never gained the case. Asked in ticket 20 what should become of it, the maintainer chose "Follow-up ticket". The option read: "A research ticket, written on this branch, takes the case up as ticket 16 would have. The specification does not change."

What the specification proposes today. Check each against `docs/specs/transect-client.allium` before relying on it:

- **Declare at any time.** A table may be declared at any time, with or without a run in force (`DeclareTable`), and one declared while a run is in force is usable at once (`OpenCountersForLateTable`).
- **A refusal is loud.** A declaration that omits the tenant scope, or repeats a namespace and name with any difference, fails loudly and changes nothing: an exception in Python, an error result in Rust, never a panic (`LoudFailure` on `surface Declaring`).
- **The reason given.** "Declaring fails loudly because it runs at start-up, where the developer can see it" (the `@guidance` of `surface Declaring`). It does not cover a declaration made while a run is in force.

What to investigate:

- **A late refusal.** Why comparables that allow a definition after start-up fail loudly, quietly or not at all when it conflicts, and what their users reported.
- **Start-up and later.** Whether any comparable states a reason that distinguishes a refusal at start-up from one later in the program's life.
- **What loud costs late.** Whether a loud failure after start-up has been reported to end or harm a host, and what was done about it.

Where to start:

- `research/15-table-definitions-over-time.md`, "Declare at any time, usable at once", and "A tension in the specification's own guidance": OpenTelemetry's reversal in 2022, which jack-berg gave as a crash at run time "days" after start (otel-25).
- `research/16-client-shape-and-failure-posture.md`, Fit E: `client_golang`'s stated reason for checking at registration, that an inconsistency "will usually be detected at start-up time" (E7), with the file's note that a table may be declared later, where the start-up reason does not hold; and Micrometer's reasons for quiet set-up (E5).

Related open questions, by number and gist. Do not resolve them:

- 20: what makes a declaration valid, which ticket 21 researches.

**Research file:** `research/23-a-declaration-refused-during-a-run.md`, created by the agent that works this ticket. `CONTEXT.md`'s table of research files does not list it, because this ticket was written after that table: raise that with the maintainer and do not edit `CONTEXT.md`. Follow "Citing a comparable" in `CONTEXT.md`.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the lenses for research, sources and reasoning, at two key moments: after the findings are drafted and before any fit verdict is written; and before hand-back. `REVIEW.md`'s table of lenses does not name this ticket, which was written after it. Questions to put to the reviewers:

1. Does each source say what the research file claims, and is every quotation verbatim? Is each "why" stated by the library's own authors?
2. Does each fit argument face the differences: here a refused declaration is an error result or an exception, never a panic, and the host decides what to do with it?
3. Does the file recommend or imply a failure posture for a late declaration?

**External precondition:** Web research must be authorised in the session that picks this up.

**Blocked by:** None (can start immediately).

**Status:** ready-for-agent

- [ ] Each comparable records every field under "Citing a comparable" in `CONTEXT.md`, with at least one that chose otherwise
- [ ] The file says whether any stated reason distinguishes a refusal at start-up from one later, and gives one verdict on the loud refusal of a declaration made while a run is in force
- [ ] The file recommends no posture, and the specification is not edited
- [ ] A "Hand-back" section appended to this ticket summarises the findings and points to the research file
- [ ] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No tracked file other than this ticket and its research file is changed, and no code is added
