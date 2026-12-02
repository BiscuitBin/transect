# 25: Carry the confluence prototype's findings into the specification

**Status:** handed back on 2026-12-01: one establish event, one guard and open questions 34 and 35 carried into the specification; nothing pushed

**Blocked by:** None.

**What to build:** The specification has one establish event that takes the core, in place of one event per core, and records as an open question whether a host may supply a core of its own. This ticket takes the maintainer's decisions about the confluence prototype into `docs/specs/transect-client.allium`. It changes how establish is offered, adds one guard that refuses nothing new, and adds one open question. It resolves no open question and adds no code.

Where this comes from. `.scratch/prototype-confluence/` holds a throwaway Python sketch, kept for the record by the maintainer's exception to `AGENTS.md` (its `README.md` says what it claims and where its claims end). It explored one `Confluence.establish(core)` that takes `Production(location)` or `Fake()` through an open protocol, and its divergence index lists seven places, D1 to D7, where it departs from the specification. On 2026-12-01 the maintainer first marked D1, D2, D4, D5 and D6 "to be carried into the specification, in a change of their own", and chose D3's split form for the sketch without ruling on the specification.

Advice taken before deciding. The maintainer asked for a recommendation from Astra on Codex (`gpt-6-astra`, read-only sandbox, 2026-12-01). It advised against carrying D1 to D6 as they stand: most are the structure of one Python binding, and the specification describes behaviour. The agent's prompt had told it to be strict on exactly that point, which the maintainer was told. The agent checked the advice against the specification and found one thing it had not said: the specification names no refusal reason, so D3's order between reasons cannot be stated without new vocabulary. It also advised carrying D3 as an order between refusals and D4 as records of the latest run only, both of which the maintainer declined. This is the agent's paraphrase: the advice is not tracked in this repository, so a reviewer cannot check it. Advice is not a decision; the decisions are the maintainer's, below.

What the specification proposes today. Check each against the module before relying on it:

- **Two establish events.** The surface `Establishing` provides `HostEstablishesProduction(host, confluence, location)` and `HostEstablishesFake(host, confluence)`, answered by `EstablishProductionCore` and `EstablishFakeCore`.
- **A closed set of cores.** `enum CoreKind { production | fake }`; six rules and four invariants read `run.core` directly.
- **Refusals without names.** `EstablishProductionCore` requires no run in force, a process that is not a forked child, an unclaimed location and ready storage. `EstablishFakeCore` requires no run in force and a confluence that is not inherited, the last until open question 23 is decided. The guarantee `LoudFailure` says a refused establish fails loudly and creates no run; it names no reason and no order.
- **Fake records per run.** `Run.recorded_writes`, and the surface `FakeCoreRecords` exposes them for any fake run.

The maintainer's decisions, given on 2026-12-01, verbatim as the options they chose. Each is recorded in full, with the question put, in the hand-back.

- **D2, D5, D6 — does the specification keep its closed set of cores?** "Closed, plus a question (Recommended)". `CoreKind` stays, D5 and D6 are not carried, and D2 becomes a new open question.
- **D1.** Put to the maintainer inside that question as settled unless they said otherwise, and they did not: one `HostEstablishes` event taking the core, with `Run.location` kept, because the invariant `OneClaimPerLocation` compares it.
- **D3 — should the specification say which refusal an establish reports, and in what order?** "Guard only (Recommended)". `EstablishProductionCore` gains `requires: not confluence.is_inherited`. No reason is named and no order is stated.
- **D4 — what does the specification say about a fake core's records across runs?** "Keep the spec (Recommended)". Records stay per run; a reusable fake object that clears is a choice of a binding.
- **How should the change be made?** "Ticket 25, then edit (Recommended)": this ticket, then the edit on this branch, with an adversarial review before hand-back, and nothing pushed.
- **D7** (a missing or unknown row field raises in the sketch's row constructor) was decided earlier the same day: left open and outside the sketch's scope. This ticket does not touch it.

The change must:

- Replace the two establish events on the surface `Establishing` with one that takes the core, and the location a production core needs.
- Make `EstablishProductionCore` and `EstablishFakeCore` answer that event, each guarded on its core. Every other guard and every outcome stays as it is.
- Add `requires: not confluence.is_inherited` to `EstablishProductionCore`. It refuses nothing the rule does not refuse today: an inherited confluence is in a forked child, which the rule already refuses.
- Add an `open question`: "May a host supply a core other than the production and fake cores, and if so what must such a core promise? Until decided, the production core and the fake core are the only cores."
- Mark as "Derived", or record as an `open question`, anything the single event makes expressible that the maintainer did not answer, such as a fake establish that is given a location.
- Update the handbook text that restates the specification: the count of open questions, and the glossary if it names either event.
- Update the prototype's `README.md` and the verdict paragraph of its divergence index, which say D1, D2, D4, D5 and D6 are to be carried, to say what was decided and point here.

The change must not:

- Remove or open `CoreKind`, change a rule that reads `run.core`, or change `RunDiagnostics`, `FakeCoreRecords`, `Run.recorded_writes` or `Run.location`.
- Name a refusal reason or state an order between refusals.
- Edit `CONTEXT.md`, `REVIEW.md`, another ticket or a research file. `CONTEXT.md` and `research/19-a-second-strict-fake-core.md` each name one of the old events; the hand-back raises that with the maintainer.

Related open questions, by number and gist. Do not resolve them:

- 6: what establish does with local databases a previous run left in the same location.
- 18: what core is renamed to, and whether there is a better name than confluence.
- 23: whether a fake core may be established on a confluence a forked child inherited.
- 26: what bounds the wait at the end of establish, and what becomes of the run afterwards.
- 29: whether the diagnostics snapshot describes the most recent run only.
- 30: which counter counts a write discarded once the data writer has died.

**Research file:** none. This ticket cites no other system.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the conformance and breakage lenses, at one key moment: after the specification is edited and the gates pass, before hand-back. `REVIEW.md`'s table of lenses does not name this ticket, which was written after it. Questions to put to the reviewers:

1. Does each change match the maintainer's recorded decisions, and is anything the agent filled in marked "Derived" or recorded as an open question?
2. Does any edit change behaviour beyond the form of the establish event: an establish refused that was allowed, or allowed that was refused?
3. Does the new open question's "Until decided" clause keep exactly what the specification does today, and does any edit quietly answer open question 6, 18, 23, 26, 29 or 30?
4. Do this ticket, the prototype's `README.md` and its divergence index state the decisions accurately, and does anything still say D2, D4, D5 or D6 will be carried?

- [x] The surface `Establishing` provides one establish event that takes the core, and both establish rules answer it
- [x] `EstablishProductionCore` requires a confluence that is not inherited, and no establish is refused or allowed that was not before
- [x] An open question on host-supplied cores is added, and its "Until decided" clause keeps today's behaviour
- [x] `CoreKind`, the rules that read `run.core`, `RunDiagnostics`, `FakeCoreRecords`, `Run.recorded_writes` and `Run.location` are unchanged, and no refusal reason or order is named
- [x] Anything the maintainer did not answer is marked "Derived" or recorded as an open question, and no existing open question is resolved
- [x] Handbook text that restates the specification is updated in the same change, and the prototype's record says what was decided
- [x] `just check-specs` and `just analyse-specs` report zero diagnostics and zero findings, and `just check` ends green
- [x] The adversarial review ran as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No code is added

## Hand-back

### The maintainer's answers

Given on 2026-12-01 in one dialog, after Astra's recommendation. Each question is summarised; the option chosen is verbatim, with the text the dialog showed for it.

1. **Does the specification keep its closed set of cores (`enum CoreKind { production | fake }`)?** The question said this decides D2, D5 and D6 together, that it would reverse the earlier marking of those three as "to be carried", that Astra's verdict was partly an echo of the agent's prompt, and: "D1 I take as settled in Astra's form unless you say otherwise: one `HostEstablishes` event taking the core, with `Run.location` kept, because the invariant OneClaimPerLocation compares it."
   - Chosen: "Closed, plus a question (Recommended)". Its text: "CoreKind stays. D5 and D6 are dropped as structure. D2 becomes a new open question: may a host supply a core of its own, and what must it promise? Matches your earlier statement that the two built-in cores are the only supported ones for now."
   - The preview shown gave the question's wording: "May a host supply a core other than the production and fake cores, and if so what must such a core promise? Until decided, the production core and the fake core are the only cores."
   - Not chosen: "Closed, no question"; "Open the set".
   - The maintainer added nothing about D1.
2. **D3: should the specification say which refusal an establish reports, and in what order?** The question said the specification names no refusal reason, and that the refusal of a fake core on an inherited confluence keeps its "until open question 23 is decided" wording either way.
   - Chosen: "Guard only (Recommended)". Its text: "Add `requires: not confluence.is_inherited` to EstablishProductionCore, so InheritedConfluencesStayInert rests on a guard in both establish rules. No reasons are named and no order is stated. Behaviour is unchanged: the fork_child guard already refuses this case."
   - The preview shown had the rule answering `HostEstablishes(host, confluence, core, location)` with `requires: core = production` first.
   - Not chosen: "Name reasons and order"; "Carry nothing".
3. **D4: what does the specification say about a fake core's records across runs?**
   - Chosen: "Keep the spec (Recommended)". Its text: "Records stay per run; nothing is lost. A reusable `Fake` object that clears is then a choice of the Python binding, not of the spec. No fake-core identity is added to the model, and nothing about overlap needs deciding."
   - Not chosen: "Latest only, overlap open"; "Latest only, overlap refused".
4. **How should the spec change be made?** The question said: "Whatever you answer in this dialog counts as confirmed; only text I add beyond your answers would be marked 'Derived'. No option here settles open questions 23, 26, 29 or 30."
   - Chosen: "Ticket 25, then edit (Recommended)". Its text: "Write `.scratch/client-spec/issues/25-...md` on this branch with these decisions and its key fields at the top, commit it, then make the spec edit under that ticket on this branch with an adversarial review before hand-back. Nothing is pushed."
   - Not chosen: "Ticket only, edit later"; "Edit directly, no ticket".

### What was done

- **The specification** (`docs/specs/transect-client.allium`). The surface `Establishing` provides `HostEstablishes(host, confluence, core, location?)` in place of the two events. `EstablishProductionCore` and `EstablishFakeCore` answer it, guarded on `core = production` and `core = fake`. The production rule gains `requires: not confluence.is_inherited`. Open question 34 is added with the wording the maintainer was shown. The comment above the rules says no rule or guarantee names a refusal reason or an order. `CoreKind`, every rule and invariant that reads `run.core`, `RunDiagnostics`, `FakeCoreRecords`, `Run.recorded_writes` and `Run.location` are unchanged.
- **Two statements were marked "Derived"** at first, and are now behaviours that hold until open question 35 is decided (see below), because one event for both cores makes two calls expressible that the two events did not: a production establish that names no location fails loudly (`requires: location != null`), and a location named with a fake core is not used and does not refuse the establish. The dialog's preview showed the event with a location and did not say it was optional; making it optional is the agent's.
- **The handbook.** `docs/how-to/work-with-the-specs.md` counts 29 open questions. The glossary names neither event and is unchanged.
- **The prototype's record.** Its `README.md` and the verdict paragraph of its divergence index say what was decided and point here.
- **Edited afterwards on the maintainer's instruction** (2026-12-01, "update the two files"): `CONTEXT.md` and `research/19-a-second-strict-fake-core.md` each named one of the two old events, and now name `HostEstablishes`. A ticket does not otherwise edit either file.

### Gates

Baseline before the ticket, at `dcf8a97`: `All checks passed and the worktree is unchanged.` After the edits, `just check-specs` and `just analyse-specs` each report one specification with empty diagnostics and findings, and `just check` ends with the same line.

### Adversarial review

One key moment, one round, at `4a6e2e1`. Two reviewers ran in parallel on Codex with `gpt-6-astra` in a read-only sandbox, one per lens; each session header recorded the model. The author ran on Claude Fable 5.2, so the reviewers ran on the other tool. Triage was by a fresh Claude Code subagent on Claude Fable 5.2 (`claude-fable-5-2`), neither author nor reviewer. Raw output is under `ai_tmp/client-spec-review/25/hand-back-round-1/`, not committed. No high or medium finding was made.

1. **The ticket said nine rules and five invariants read `run.core`** (both lenses, low). Valid: six rules and four invariants do. The ticket is corrected. The same wrong count was in the question put to the maintainer; it does not bear on what was chosen, since the option kept all of them unchanged.
2. **"A location named with a fake core is not used" is a policy choice, clearer as an open question than as "Derived"** (breakage, remark). Valid, and it needs the maintainer. In the meantime the marker stays and the comment now says what was not asked. See the open point below.
3. **"A production establish that names no location fails loudly" as "Derived"** (considered with 2). Invalid as a finding: `Run.location` is production only, and the claim and storage guards need one. No edit.
4. **`OneWriterProcessPerInstance` ("another establish on it fails loudly") against a fake establish that names a claimed location** (breakage, suspicion). No rule or invariant is broken: only a production run holds a claim, and a fake run stores no location. Valid as a new ambiguity in how "on it" reads. The guarantee is the maintainer's text and is not reworded; it is part of the open point below.
5. **Whether the ticket paraphrases Astra's advice accurately** (conformance, suspicion). Valid as uncheckable: the advice is not tracked. The ticket now says it is a paraphrase and names the two pieces of advice the maintainer declined.

Both reviewers compared the old and new establish rules guard by guard and found no establish refused that was allowed, or allowed that was refused, among the calls the old surface could express. The one difference in the guards, an inherited confluence in a process that is not a forked child, cannot arise: only `ForkCopiesConfluence` sets `origin`, and it requires a forked child.

The comment reworded for finding 2 was not reviewed again; the triager judged a second round unnecessary unless the maintainer's answer to the open point changes a guard, the event or the list of open questions.

### The open point, put to the maintainer and answered

The first hand-back, at `640b92e`, left one point open, and the maintainer answered it the same day. Asked "What should a fake establish that names a location do?", with the two "Derived" statements and the reviewer's remark set out:

- Chosen: "Open question 35". Its text: "Leave it undecided: the rule stays as written, and the \"Derived\" comment on the fake rule becomes an open question with an \"Until decided\" clause. The handbook count becomes 30; needs a second review round."
- The preview shown: "35. What does an establish with a fake core do when it names a location: is it refused, or is the location unused? Until decided, the location is not used and the establish is not refused for it."
- The maintainer's note: "Fake probably should not receive a location. And production should not be possible to be established without location. These should be type or compiler errors.."
- Not chosen: "Confirm as written (Recommended)"; "Refuse loudly"; "Leave as Derived".

What was done with it. Open question 35 is wider than the preview, because the note covers the production core too: "May an establish name a location with a fake core, or name none with the production core?" It records the note as the maintainer's leaning and decides nothing. Its "Until decided" clause keeps what the rules do: a production establish that names no location fails loudly, and a location named with a fake core is not used. The two "Derived" comments became "Until open question 35 is decided" comments, so the module carries no "Derived" marker from this ticket. The handbook counts 30 open questions. No rule, guard or outcome changed.

Second review round, on that change before it was committed: one reviewer on Codex with `gpt-6-astra`, read-only, with both lenses; the session header recorded the model. It made no finding at any severity. It confirmed that the question carries the note without adopting it, that the "Until decided" clause matches the rules, and that 30 is the right count. It noted that "leaning" compresses a tentative "probably should not" for the fake and a firmer "should not be possible" for production; the note is quoted in full above for that reason. It repeated, as a suspicion and not a contradiction, the ambiguity of `OneWriterProcessPerInstance` recorded as finding 4, which open question 35 now owns. With no finding there was nothing to triage. Raw output is under `ai_tmp/client-spec-review/25/hand-back-round-2/`.

After it, `just check-specs` and `just analyse-specs` report empty diagnostics and findings, and `just check` ends `All checks passed and the worktree is unchanged.`
