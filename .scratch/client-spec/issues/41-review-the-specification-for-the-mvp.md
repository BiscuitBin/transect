# 41: Review the specification for the MVP

**Status:** ready once ticket 45 is merged: tickets 38 to 40, 43 and 45 are handed back

**Blocked by:** tickets 38, 39, 40, 43 and 45, and through them 34 to 37 and 44. The maintainer requires this ticket: it is not skipped because those tickets reviewed their own changes.

**Recommended agent:** Claude Code, Fable 5.2 (`claude-fable-5-2`), high effort, in a fresh session that did not work tickets 38 to 40, 43 or 45. It needs `AskUserQuestion`.

**What to build:** A specification that is fully up to date and contains everything it should. The ticket checks `docs/specs/transect-client.allium` against everything the maintainer has answered, fixes what those answers already settle, and brings every other gap to the maintainer. It is a check: tickets 38 to 40, 43 and 45 carry their own answers.

**Questions it owns:** none. If it finds that a question blocking the MVP is still open, it puts that question to the maintainer and carries the answer.

**Check the specification against:**

- every answer by the maintainer recorded in a ticket, above all 01, 02, 11 to 20, 25, 26, 31, 32, 38 to 40, 43 and 45, with later answers replacing earlier ones;
- `CONTEXT.md`: the standing guidance, the dated notes, the pre-MVP answers and the worked hand-over examples;
- the decision records, the glossary and the open-decisions register;
- ticket 39's comparison, where a rule assumes something about the engine.

**Look for:**

- statements that are missing, stale or contradict each other, including the header, Scope, Includes, Excludes, Vocabulary and comments;
- answers marked "Settled" that the rules do not model;
- MVP behaviour with no rule, and a rule whose guards can never all hold;
- "Derived" statements the MVP depends on, which are put to the maintainer;
- "Until decided" text the maintainer has neither accepted nor deferred.

**Trace the first application end to end.** At each step, name the rule that fires, the state it leaves and the counter it moves:

1. The parent starts, declares its tables and establishes.
2. The parent writes rows and starts several tasks as subprocesses.
3. The tasks establish, write and exit normally.
4. One task is killed while rows it wrote are queued, in hand and stored, in whichever process ticket 39's layout keeps them.
5. The receiver goes down while rows keep arriving, until the size limit is reached.
6. The receiver returns, rows are pushed, one confirmation is lost, and the rows are sent again.
7. The parent stops, then starts again and finds whatever was left. Then the same with the parent killed while tasks are still running.

A step with no rule is a gap. So is a row whose fate the trace cannot state.

**How to fix what it finds:** Where a recorded answer settles the point, change the specification with the `tend` skill and cite the answer in the hand-back. Put everything else to the maintainer, as `CONTEXT.md` says under "The pre-MVP tickets". Never settle a gap by choosing the likelier reading.

Run `just check-specs` and `just analyse-specs`. A pass is not proof of meaning: the checker is lenient, and the handbook lists what it does not see. Read every rule the trace uses.

**Out of scope:** new features; reopening an answer because another design looks better; questions the maintainer has deferred until after the MVP; code.

**Adversarial review:** Follow `REVIEW.md` at two key moments: once the list of gaps and the trace are written and before anything is fixed, and before hand-back. At each, request both reviews: conformance from Codex with Astra (`gpt-6-astra`, high effort), and breakage from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. At the first, ask each reviewer to trace the application for itself before it reads the author's trace. Questions to put to them:

1. Which recorded answer is missing from the specification, or contradicted by it?
2. Which step of the trace has no rule, two rules that both fire, or a guard that cannot hold?
3. Is any row lost uncounted while its process lives, counted twice, or stored and never pushed?
4. Did any fix settle something the maintainer did not answer?
5. What would a developer building the MVP still have to guess?

**Acceptance criteria:**

- [ ] The hand-back has a table of every recorded answer that bears on the client, where the specification holds it, or the later answer that replaced it
- [ ] The hand-back has the full trace, with a rule for each step
- [ ] Every gap is fixed from a recorded answer, or put to the maintainer and carried
- [ ] No "Settled" answer the MVP needs is left unmodelled, and no "Derived" statement it depends on is left unconfirmed
- [ ] The glossary, the handbook's count of open questions and the register agree with the specification. The register's two Product entries stay: ticket 42's record closes them
- [ ] `just check-specs` and `just analyse-specs` are clean, and `just check` ends green
- [ ] Neon and Astra both reviewed at each key moment, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [ ] No code is added
