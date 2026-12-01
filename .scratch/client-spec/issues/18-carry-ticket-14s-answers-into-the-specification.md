# 18: Carry ticket 14's answers into the specification

**What to build:** The specification states the basis of its two host-log guarantees as the maintainer gave it, and records as open questions the three points about them that the maintainer left open. Ticket 14 researched both guarantees and handed back findings without editing the specification. This ticket takes the maintainer's answers to that hand-back into `docs/specs/transect-client.allium`. It changes the basis the specification gives and adds open questions. It changes no behaviour, resolves no open question and adds no code.

What the specification proposes today, on the surface `HostLog`:

- **`StandardFacade`.** Records go through the language's standard logging facade, under the client's own logger name. The client installs no handlers. Records are structured, and lost data and dropped tenants are logged at WARNING.
- **`OnsetThenTotal`.** The first occurrence of a kind of failure for a table is logged at once. Nothing more is logged for that kind and table until it stops or establish ends, when one record gives the total. The rules are `OpenFailureEpisode`, `LogOnset`, `CountIntoEpisode`, `ReportEpisodesAtEnd` and `LogTotal`.

What ticket 14 found, in `research/14-a-library-logging-its-own-failures.md` and its hand-back:

- Onset-then-total is one library's rule among the twelve read: OpenTelemetry Rust's, in its default batch processors, for a full queue only. No source gives a reason for holding the total until the end, nor for applying the rule to all six kinds of failure. Its verdict: no stated why, as the specification applies it.
- `StandardFacade` rests on a stated why that fits this client: the guidance written for libraries. Its clause on dropped tenants, judged on its own, rests on no stated why.
- "The language's standard logging facade" has no referent in Rust, where `log` and `tracing` are both de facto facades.
- "Installs no handlers" leaves unsaid whether a `NullHandler` counts. The Python HOWTO allows one, and once one is attached Python no longer prints WARNING and above to standard error when the host has configured nothing.

The maintainer's answers to ticket 14's hand-back, given on 2026-11-24, verbatim as the options they chose and the note they added:

- **On what basis was onset-then-total chosen?** "OTel Rust's rule, adopted". The option read: "Chosen knowingly as OTel Rust's queue-full rule, then extended to all six failure kinds. The basis would name that library instead of saying 'common practice'."
- **Which Rust facade does the specification mean?** "Leave it open".
- **Does adding a `NullHandler` break the 'installs no handlers' rule?** "Leave it open".
- **What is the basis for WARNING on a dropped tenant?** "Reconsider the level", with the note "Leave as an open question.."
- **Where should these be recorded?** In ticket 14's hand-back, and in a new ticket that carries the three questions and the basis wording into the specification later. This is that ticket.

The change must:

- State `OnsetThenTotal`'s basis as OpenTelemetry Rust's queue-full rule, adopted by the maintainer and extended to every kind of failure, in place of any wording that rests it on common practice. Ticket 14's proposed wording, under "Verdicts" in its research file, is the starting text. Say plainly that the time of the total and the extension to the other five kinds have no stated why from any source.
- State `StandardFacade`'s basis as the guidance written for libraries, the Python logging HOWTO and the `log` and `tracing` crates, and not as common practice.
- Add three `open question` entries, each with its "Until decided" clause keeping today's behaviour:
  - which Rust facade "the language's standard logging facade" means;
  - whether attaching a `NullHandler` counts as installing a handler;
  - at what level a dropped tenant is logged, which is WARNING until decided.
- Put the basis wording where the specification's comments sit beside each guarantee. `CONTEXT.md`'s survey line is not edited by a ticket; if the maintainer wants it changed, raise it with them.

Related open questions, by number and gist. Do not resolve them:

- 22: when a kind of failure for a table counts as stopped, and whether unattributed rows and the confluence-wide discards are logged.

**Research file:** none. This ticket cites no system beyond what ticket 14's research file records. Cite that file for every claim about another library.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the conformance and breakage lenses, at two key moments: after the specification is edited and before the first `just check`; and before hand-back. Questions to put to the reviewers:

1. Does each change match the maintainer's recorded answers above, and is anything the agent filled in marked "Derived"?
2. Does any edit change behaviour, a level, or a rule, rather than only the stated basis and the list of open questions?
3. Does each new open question's "Until decided" clause keep exactly what the specification does today?
4. Does any edit quietly answer open question 22, or one of the three new questions?

**Blocked by:** ticket 14, whose hand-back carries the answers.

**Status:** handed back on 2026-11-30: the basis and three open questions carried into the specification, nothing pushed

- [x] The basis of `OnsetThenTotal` names OpenTelemetry Rust's queue-full rule, adopted by the maintainer, and says that the time of the total and its extension to the other kinds have no stated why
- [x] The basis of `StandardFacade` names the guidance written for libraries, not common practice
- [x] Three open questions are added: the Rust facade, `NullHandler`, and the level for a dropped tenant; each "Until decided" clause keeps today's behaviour
- [x] No behaviour, level or rule changes, and no existing open question is resolved by the agent
- [x] Handbook text that restates the specification (the glossary, and the count of open questions) is updated in the same change
- [x] `just check-specs` and `just analyse-specs` report zero diagnostics and zero findings, and `just check` ends green
- [x] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No code is added

## Hand-back

### The maintainer's answers

Given on 2026-11-24, in answer to ticket 14's hand-back, and recorded there under "Open points, and the maintainer's answers". Each is quoted as the option the maintainer chose, with the note they added.

1. **On what basis was onset-then-total chosen?**
   - **Answer:** "OTel Rust's rule, adopted". The option read: "Chosen knowingly as OTel Rust's queue-full rule, then extended to all six failure kinds. The basis would name that library instead of saying 'common practice'."
2. **Which Rust facade does the specification mean?**
   - **Answer:** "Leave it open".
3. **Does adding a `NullHandler` break the 'installs no handlers' rule?**
   - **Answer:** "Leave it open".
4. **What is the basis for WARNING on a dropped tenant?**
   - **Answer:** "Reconsider the level", with the note "Leave as an open question.."
5. **Where should these be recorded?**
   - **Answer:** in ticket 14's hand-back, and in a new ticket that carries the three questions and the basis wording into the specification later. This is that ticket.

### What changed

- **`docs/specs/transect-client.allium`**, on the surface `HostLog`. Only comments and `open question` lines changed. No rule, entity, level or existing open question changed.
  - `StandardFacade` (`:1367`) keeps its four lines. They are followed by pointers to open questions 31 to 33, and by a basis: the guidance written for libraries, not common practice. The basis names the libraries that do not follow that guidance, the one stated reason for WARNING on lost data, and no reason for WARNING on a dropped tenant.
  - `OnsetThenTotal` (`:1391`) keeps its four lines. They are followed by a basis: OpenTelemetry Rust's rule for a full queue, adopted by the maintainer and extended to every kind of failure. It says that no source read states why the total waits for the end, nor why the rule extends to the other five kinds. It starts from ticket 14's proposed wording, under "Verdicts" in its research file.
  - Open questions 31 (the Rust facade), 32 (`NullHandler`) and 33 (the level for a dropped tenant) are added at `:1467` to `:1469`. Each "Until decided" clause restates what the specification says today.
- **`docs/how-to/work-with-the-specs.md:46`**: "28 open questions" becomes "31".
- **This hand-back.**
- **Not edited:** `CONTEXT.md`, the research file, ticket 14, the rules, `LogRecord` and the glossary.
  - **The glossary.** It was checked against the acceptance box on handbook text. Its "Dropped tenant" row says the write "is counted and logged" and names no level. Question 33 keeps that true whatever it decides, and the change adds or renames no term.

**Where the text differs from the approved plan.** Each difference narrows a claim to what the research file says:

- **Structured records.** "log gives one for structured records" became "log states a purpose for structured records". The research gives `log` a "stated purpose" for structured records (`research/14-…md:1588`), not a reason.
- **Total and extension.** "No source states why the total waits" became "No source read states why". The research's finding is about the sources it read (`:1640`).
- **Question 33's opening.** It now reads "a tenant an accepted write named for a tenant-free table: the row is kept without it, so no data is lost". This came from triage at key moment 1, below.

Nothing is marked "Derived". The basis text restates ticket 14's cited findings and the maintainer's recorded answer, each "Until decided" clause restates today's text, and neither key moment's reviewers found anything filled in.

### Adversarial review

The reviewers were Codex (`codex exec`, v0.172.0) running `gpt-6-astra`, read-only, one per lens. Each was given the ticket, `CONTEXT.md`, `REVIEW.md`, `AGENTS.md`, the handbook page, the ticket's four questions, the `git diff`, and the research file and ticket 14 as evidence. They were not given the author's rationale. Triage was done by two fresh Claude Code subagents on Opus 5.5 (`claude-opus-5-5`), each working on its own. Prompts, findings and triage are under `ai_tmp/client-spec-review/18/`.

**Key moment 1**, after the specification was edited and before the first `just check`. One round.

- **Breakage:** no findings.
- **Conformance 1: "The required glossary update is absent"** (`docs/project/glossary.md:36`, suggested severity low). The reviewer suggested citing question 33 and the interim WARNING level in the glossary row.
  - **Verdict:** invalid, from both triage subagents.
  - **Why:** the glossary row says "counted and logged" and names no level, so nothing it says was changed. The handbook ties glossary edits to a term added or renamed (`work-with-the-specs.md:41`), and none was. Ticket 11 met the same box without a glossary edit when it added questions 27 to 30 (`b42076f`). The suggested edit would also restate in the handbook the level question 33 has just put in question.
  - **Resolution:** no change, and the glossary note under "What changed" above.
  - **A difference between the two triage briefs:** one subagent's brief asked it to consider the glossary and the docs contract, and the other's did not. Both reached the same verdict.
- **Raised in triage, not by a reviewer:** question 33 called a dropped tenant "an accepted row kept without its tenant". The glossary defines it as the tenant, and says "These words mean one thing here".
  - **Verdict:** valid, from the triage subagent that raised it.
  - **Resolution:** reworded as listed above. The change decides nothing.

The fixes were not substantial, so no second round ran.

**Key moment 2**, on the final diff before this section was written. One round.

- **Conformance:** no findings, and no suspicions.
- **Breakage:** no findings.
- No triage was needed.

**The final consistency pass.** The `code-review` skill ran at a low level on the uncommitted diff before the commit. It returned no output after one tool call in about three seconds, so it is not evidence that the diff was read. The two key moments above are the review this change rests on.

### Open points for the maintainer

1. **`CONTEXT.md`'s survey lines.**
   - `:123` still calls the library self-logging practice "The common practice".
   - `:128` records "The maintainer chose this rule" without the basis now stated in the specification.
   - Ticket 14 proposed replacement wording for that line, under "The basis recorded for `StandardFacade`" in its research file. A ticket does not edit `CONTEXT.md`: should it be changed?
2. **`LogRecord`'s comment** "One WARNING record in the host's logs." (`docs/specs/transect-client.allium:407`) restates the level question 33 asks about. It is left as is, because the question's "Until decided" clause keeps WARNING. It will need changing if the answer to question 33 changes the level.

### Gates

- **Baseline**, at `1b1eaaa`, on the untouched worktree:

  > All checks passed and the worktree is unchanged.

- **After the edits:**
  - `just check-specs` and `just analyse-specs` report empty `diagnostics` and `findings`.
  - `just check-docs` validated 26 pages and 28 canonical topics.
  - `just check` ended with "All checks passed and the worktree is unchanged."

- **Final**, at `a7082a7`, the specification, the handbook and this hand-back committed:

  > All checks passed and the worktree is unchanged.

### Acceptance

- [x] The basis of `OnsetThenTotal` names OpenTelemetry Rust's queue-full rule, adopted by the maintainer, and says that the time of the total and its extension to the other kinds have no stated why
- [x] The basis of `StandardFacade` names the guidance written for libraries, not common practice
- [x] Three open questions are added: the Rust facade, `NullHandler`, and the level for a dropped tenant; each "Until decided" clause keeps today's behaviour
- [x] No behaviour, level or rule changes, and no existing open question is resolved by the agent
- [x] Handbook text that restates the specification (the glossary, and the count of open questions) is updated in the same change: the count is 31, and the glossary restates nothing the change altered
- [x] `just check-specs` and `just analyse-specs` report zero diagnostics and zero findings, and `just check` ends green
- [x] The adversarial review ran at each key moment as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No code is added
