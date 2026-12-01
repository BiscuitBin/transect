# 20: Decide the researched open questions

**What to build:** The maintainer decides, or knowingly leaves open, the open questions in the specification that tickets 12, 13, 15, 16 and 19 researched, and the specification carries what is decided. Those tickets handed back findings and recommended no answer. This ticket puts each question to the maintainer with what the research found, records the answers verbatim in its hand-back, and carries them into `docs/specs/transect-client.allium`. The specification stays a proposal: this ticket adds no code, no type, no dependency and no decision record, and it closes no open question the maintainer has not answered.

Open questions are named by their number and gist at `2c42ce1`. Numbers shift when a question is removed, so trust the gist.

What the specification proposes today, set by set. Check each against the specification before relying on it:

- **Set a, store failure and data writer death (ticket 13).**
  - 12, a bounded retry before a failed batch is dropped (`:1449`). Until decided, a failed store drops its batch at once (`FailBatch`, `:824`).
  - 14, whether a dead data writer stays stopped or is restarted (`:1451`). Settled: a failure handling one batch costs only that batch. Until decided, it stays stopped for the rest of the run (`DataWriterDiesUnexpectedly`, `:855`).
  - 30, whether writes are still accepted after the data writer has died (`:1466`). It may depend on 14, and records the maintainer's leaning. Until decided, rows are accepted until their queues fill.
  - 26, the end of establish and the batch in hand (`:1462`), where an answer to 12 or 14 bears on it. Its settled parts are not reopened.
  - The guidance on panics in `surface Storing` (`:1250`).
- **Set b, hand-over, confirmation and purge (ticket 12).**
  - 7, which collector confirms when more than one reads an instance (`:1445`).
  - 8, what bounds the local databases when no collection happens (`:1446`). Settled: they are bounded, and anything removed uncollected is counted.
  - 15, whether the hand-over is a push or a pull, and its form (`:1452`).
  - 25, whether a hand-over also carries the stored position (`:1461`).
- **Set c, table definitions over time (ticket 15).**
  - 13, a declared version or definition hash, and stable column ids (`:1450`).
  - 20, what makes a declaration valid (`:1456`).
  - `NothingAcrossRuns` (`:1124`) is not part of this set: ticket 15's question 1 was answered "Decide with open Q6", and open question 6 is outside this ticket.
- **Set d, client shape and failure posture (ticket 16).**
  - 18, whether confluence, establish and core are the final names (`:1455`).
  - 27, one client handle from several threads or tasks (`:1463`). Its own text asks for a search of prior art, and a comparison of what Rust and Python users expect, before it is decided.
- **Set e, a second, strict fake core (ticket 19).**
  - Whether the client offers a strict fake beside today's, and in what form. The specification says nothing of one.
  - 23, a fake core on a confluence a forked child inherited (`:1459`). Until decided, it is refused (`EstablishFakeCore`, `:501`).
  - 24, a write naming a table declared against another confluence (`:1460`). Until decided, it has no outcome.

What the research found, and where. Each file's section "What the findings bear on" reports and decides nothing, and its verdicts are findings, not decisions:

- **Set a:** `research/13-store-failure-and-data-writer-death.md`, "Verdict on drop-and-carry-on" and "What the findings bear on in the specification" (open questions 12 and 14, and the guidance on panics), with its proposed wording. Ticket 13's hand-back asks the maintainer what "drops its batch" in its verdict box covers. `research/16-client-shape-and-failure-posture.md`, S1 to S7, G1 to G7, D1 and D3, bears on 14.
- **Set b:** `research/12-hand-over-confirmation-and-purge.md`, "Verdicts", "Corrections to the survey in `CONTEXT.md`" and "What the findings bear on in the specification". `research/17-platform-facts.md`, "What the findings bear on", bears on 8.
- **Set c:** `research/15-table-definitions-over-time.md`, "What the findings bear on in the specification". It did not survey question 20.
- **Set d:** `research/16-client-shape-and-failure-posture.md`, N1 to N3 and "What the findings bear on". It gives facts about the three names and proposes none, and it covers neither asyncio tasks nor the comparison question 27 asks for.
- **Set e:** `research/19-a-second-strict-fake-core.md`, from "What "strict" could cover, case by case" to the end, with the six forms F1 to F6.

The work, in this order: set a, then b, c, d and e. For each set:

- Read the research file's sections above again before drafting a question.
- Put the questions with `AskUserQuestion`, at most four to a dialog. A question whose answer depends on another's is put in a later dialog: 14 before 30, and 15 before 7 and 25. Each question stands on its own, with the finding it rests on in its text. Each option comes from what the research reports comparables do, or is "Leave it open", in the same place every time. Each option's preview holds the exact text it would leave in the specification, and its description says which comparables justify it, with a stated reason that fits, and which only inform. No option is marked as recommended.
- Record each answer in the hand-back, verbatim, under the question put.
- Carry each answer into the specification with the `tend` skill. Remove or narrow the open question, and state the decision where its rule or comment sits. Keep "Until decided" for what is left open. A decision that the rules do not model yet is recorded as "Settled" in its open question with a statement that the rules do not model it, as open question 26 does. Mark anything the agent filled in "Derived". Removing a question also fixes every comment that cites it by number.
- Run `just check-specs`, `just analyse-specs` and `just check-docs`, and commit the set.

Beside the sets:

- **Status lines.** Tickets 12 to 16 still read `**Status:** ready-for-agent`, though each was handed back and merged. The maintainer asked for them to be corrected on this branch, in ticket 17's form.
- **Ticket 15's case for ticket 16.** Ticket 15's question 2 was answered "Hand it to ticket 16": whether declaring should fail loudly for a table declared during a run. Ticket 16 ran in parallel from the same base and never gained the case. Check that, report it, and put to the maintainer what becomes of it (set d).
- **Text that restates what is decided.** `docs/how-to/work-with-the-specs.md` states the number of open questions, and `docs/project/glossary.md` defines the three names of question 18: update them in the same change. `CONTEXT.md` restates several of these questions (`:76`, `:90` to `:93`, `:200`) and records surveys that tickets 12 and 13 proposed corrected wording for. A ticket does not edit `CONTEXT.md`: put to the maintainer what becomes of each, and edit it only as they choose, in a commit of its own.
- **The register.** If an answer would close an entry on `docs/project/open-decisions.md`, stop and ask: a decision record closes an entry, and this ticket writes none.

The rules:

- Nothing open is closed without the maintainer's answer, and the agent answers no question for them.
- A comparable justifies, and the text says "because", only where a research file's own verdict is that its stated reason fits this client. Where the fit rests on an Inferred step, the text says "informs". The maintainer chose this strict reading in ticket 15.
- No code, no type, no trait, no dependency and no decision record.

**Research file:** none. This ticket cites no system beyond what the research files above record. Cite those files for every claim about another system.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the conformance and breakage lenses, at one key moment: before hand-back, once every set is carried. `REVIEW.md`'s table of lenses does not name this ticket, which was written after it. Use Codex with `gpt-6-astra`, one reviewer per lens, up to two rounds. Questions to put to the reviewers:

1. Does every change to the specification match an answer recorded in the hand-back, and is anything the agent filled in marked "Derived"?
2. Is any open question closed, narrowed or reworded without an answer that says so, and does each "Until decided" clause keep exactly what the specification did before?
3. Does any text say "because" of a comparable whose fit rests on an Inferred step, or on no stated reason?
4. Is every comment that cites a removed or renumbered question, and every count or name the handbook states, still right?

**Blocked by:** tickets 12, 13, 15, 16 and 19, whose findings are put.

**Status:** in progress

- [ ] Each question in sets a to e is put to the maintainer, with its finding and an option to leave it open, and each answer is recorded verbatim in the hand-back
- [ ] The specification carries each answer, and nothing the maintainer did not answer is closed or changed
- [ ] "Because" stands only on a stated reason that fits; the rest says "informs"
- [ ] Every comment citing a removed question, the handbook's count of open questions and the glossary are updated in the same change
- [ ] Tickets 12 to 16 carry a correct status line
- [ ] Ticket 15's case for ticket 16 is checked, reported and put to the maintainer
- [ ] `CONTEXT.md` is changed only as the maintainer chose
- [ ] `just check-specs` and `just analyse-specs` report zero diagnostics and zero findings, and `just check` ends green
- [ ] The adversarial review ran as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No code is added

## Hand-back

### The maintainer's answers

Each question was put with `AskUserQuestion`. Each is recorded here as the question put, the option chosen with its text, and any note the maintainer added, verbatim. The previews, which held the exact text each option would leave, are summarised under "What changed".

#### Set a: store failure and data writer death (ticket 13), 2026-12-01

Dialog 1, three questions.

1. **Ticket 13's verdict box.** "Ticket 13 judged "a failed store drops its batch and the data writer carries on": it rests on "a stated why that does not transfer". Carrying on has two stated reasons that fit (sentry-python #7186, OpenTelemetry .NET's resend thread). Dropping at once has stated reasons only about a remote server, a handler hanging its thread, or retrying without limit. The verdict read "drops its batch" as "at once, with no retry". Its triage asked you: did the verdict box mean that, or only "dropped rather than held", with the timing left to open question 12?"
   - **Answer:** "At once, no retry". The option read: "The research file's reading. Ticket 13's verdict stands as written. The specification does not change because of this answer."
   - The other options were "Dropped, not held" and "Leave it open".
2. **Open question 12.** "Open question 12: should a bounded retry come before a failed batch is dropped? Until decided, a failed store drops its batch at once. Research 13: of the libraries that fail at a write to a local file or disk, none retries it (CPython's file handlers, tracing-appender, Logback, Log4j 2, OpenTelemetry .NET's disk buffer, the Collector's persistent queue), and most state no reason. Most that export over a network retry within a bound first, for reasons about transient network failure. No stated reason that transfers chooses either way. Its reading (Inferred): the data writer holds one batch at a time, so a retry holds back every queue while it lasts. What do you decide?"
   - **Answer:** "Drop at once". The option read: "Decides today's interim. Informs: the local-write comparables, which do not retry, mostly with no stated reason; CPython's maintainer's objection to an unlimited retry transfers only as a stalled data writer. No comparable justifies it."
   - The other options were "Bounded retry first" and "Leave it open".
3. **Open question 14.** "Open question 14: does a data writer that has died stay stopped, or is it restarted? Settled: a failure handling one batch costs only that batch. Until decided, it stays stopped for the rest of the run; open question 30 (writes after the death) may depend on this. Research 13: of seven libraries read, none restarts a dead worker with a limit, and none states why it leaves one dead; field reports were answered with a wider guard or a fix. sentry-python restarts on the next submit, with no limit, by a check written for fork. Erlang/OTP and Akka restart with a limit, in runtimes built for it; OTP's reason for a limit is to stop a process that "repeatedly dies for the same reason". What do you decide?"
   - **Answer:** "Stays stopped". The option read: "Decides today's interim. Informs: the seven libraries, none of which states a reason. No comparable justifies it. Open question 30 then drops its sentence on depending on 14."
   - **Note:** "For the MVP, let's go with this option for now because it is likely the more simple option and the option that is likely to cause the least harm to consumers. Later, after the MVP, we should reassess."
   - The other options were "Restart, with a limit", "Restart, no limit" and "Leave it open".

Dialog 2, three questions, put after dialog 1 because open question 30 depends on 14.

4. **Open question 30.** "Open question 30: you have just decided that a dead data writer stays stopped for the rest of the run (open question 14). While it does, are writes still accepted into their queues, where nothing will store them, or discarded at once? Until decided, rows are accepted until their queues fill, then refused as queue-full. Your leaning, quoted in the question: "if we're not going to restart the writer and we're just going to hold that data in memory, that's probably unacceptable." Research 13, each Inferred from the code with no stated reason: OpenTelemetry Python and Java keep queuing until full; OpenTelemetry Rust and tracing-appender (lossy mode) drop each later item at once, and tracing-appender counts it. What do you decide?"
   - **Answer:** "Discard at once". The option read: "Settles that once the data writer has died, a write is discarded at once and counted, not queued. Which counter counts it, and what becomes of rows already queued, stay open, and the rules do not model the discard yet. Informs: OpenTelemetry Rust and tracing-appender, no stated reason. No comparable justifies it."
   - The other options were "Accept until full" and "Leave it open".
5. **The note on open question 14.** "On open question 14 you chose "Stays stopped" with the note: "For the MVP, let's go with this option for now because it is likely the more simple option and the option that is likely to cause the least harm to consumers. Later, after the MVP, we should reassess." The preview you approved held no reason and no reassessment. Where should your note go?"
   - **Answer:** "Comment, your words". The option read: "The comment above DataWriterDiesUnexpectedly states the decision as yours for the MVP, quotes your reason, and says it is to be reassessed after the MVP. The reason is yours, not a comparable's, so no comparable is cited for it."
   - The other option was "Hand-back only".
6. **Ticket 13's proposed wording.** "Ticket 13 proposed basis wording for the specification, never applied: a comment for FailBatch (comparables inform dropping and carrying on), three sentences for DataWriterDiesUnexpectedly (no library read restarts a dead worker or says why), and an addition to the Rust panic guidance (only an unwinding panic can be contained; no comparable read contains one). Each changes only the stated basis, not behaviour. Adapted to your answers, should it be applied?"
   - **Answer:** "Apply, adapted". The option read: "All three go in. The two that named an open question now say the matter is decided. The death comment ends "The decision does not rest on these libraries", since your answer gave your own reason. Everything else is ticket 13's text."
   - The other options were "Panic guidance only" and "Leave it".

Open question 26 was not put: none of these answers bears on the end of establish, since no retry is under way at the end and a dead data writer is not restarted.

### What changed

#### Set a

- **`docs/specs/transect-client.allium`.** Comments and `open question` lines only; no rule, entity or guarantee changed.
  - `FailBatch`: its comment says the batch is dropped at once and counted, with no retry, followed by ticket 13's basis wording, from "Comparable libraries inform this" to "against retrying without limit", as previewed.
  - `DataWriterDiesUnexpectedly`: its comment says the data writer stays stopped for the rest of the run, quotes the maintainer's reason and says the choice is for the MVP and to be reassessed after it, then states open question 30's settled part and the interim the rules keep, then ticket 13's sentences on the seven libraries.
  - The `@guidance` of `surface Storing` gains ticket 13's sentences on unwinding, `panic = "abort"` and OpenTelemetry Rust's stated reason.
  - Open questions 12 and 14 are removed. Open question 30 is replaced with the previewed text: which counter counts a write discarded once the data writer has died, and what becomes of rows already queued, with the discard settled and the interim kept.
- **`docs/how-to/work-with-the-specs.md:46`**: "31 open questions" becomes "29".

**Where the text differs from the previews.** In `DataWriterDiesUnexpectedly`, ticket 13's sentences open "Comparable libraries inform staying stopped" where the preview read "inform this", and a blank comment line separates them from the decision. After the open question 30 sentences, "this" would no longer have pointed at staying stopped. The words are otherwise the preview's.
