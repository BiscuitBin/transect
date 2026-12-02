# 25: Carry the confluence prototype's findings into the specification

**Status:** in progress

**Blocked by:** None.

**What to build:** The specification has one establish event that takes the core, in place of one event per core, and records as an open question whether a host may supply a core of its own. This ticket takes the maintainer's decisions about the confluence prototype into `docs/specs/transect-client.allium`. It changes how establish is offered, adds one guard that refuses nothing new, and adds one open question. It resolves no open question and adds no code.

Where this comes from. `.scratch/prototype-confluence/` holds a throwaway Python sketch, kept for the record by the maintainer's exception to `AGENTS.md` (its `README.md` says what it claims and where its claims end). It explored one `Confluence.establish(core)` that takes `Production(location)` or `Fake()` through an open protocol, and its divergence index lists seven places, D1 to D7, where it departs from the specification. On 2026-12-01 the maintainer first marked D1, D2, D4, D5 and D6 "to be carried into the specification, in a change of their own", and chose D3's split form for the sketch without ruling on the specification.

Advice taken before deciding. The maintainer asked for a recommendation from Astra on Codex (`gpt-6-astra`, read-only sandbox, 2026-12-01). It advised against carrying D1 to D6 as they stand: most are the structure of one Python binding, and the specification describes behaviour. The agent's prompt had told it to be strict on exactly that point, which the maintainer was told. The agent checked the advice against the specification and found one thing it had not said: the specification names no refusal reason, so D3's order between reasons cannot be stated without new vocabulary. Advice is not a decision; the decisions are the maintainer's, below.

What the specification proposes today. Check each against the module before relying on it:

- **Two establish events.** The surface `Establishing` provides `HostEstablishesProduction(host, confluence, location)` and `HostEstablishesFake(host, confluence)`, answered by `EstablishProductionCore` and `EstablishFakeCore`.
- **A closed set of cores.** `enum CoreKind { production | fake }`; nine rules and five invariants read `run.core`.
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
- Add one `open question`: "May a host supply a core other than the production and fake cores, and if so what must such a core promise? Until decided, the production core and the fake core are the only cores."
- Mark as "Derived", or record as an `open question`, anything the single event makes expressible that the maintainer did not answer, such as a fake establish that is given a location.
- Update the handbook text that restates the specification: the count of open questions, and the glossary if it names either event.
- Update the prototype's `README.md` and the verdict paragraph of its divergence index, which say D1, D2, D4, D5 and D6 are to be carried, to say what was decided and point here.

The change must not:

- Remove or open `CoreKind`, change a rule that reads `run.core`, or change `RunDiagnostics`, `FakeCoreRecords`, `Run.recorded_writes` or `Run.location`.
- Name a refusal reason or state an order between refusals.
- Edit `CONTEXT.md`, `REVIEW.md`, another ticket or a research file. `CONTEXT.md` line 223 and `research/19-a-second-strict-fake-core.md` name `HostEstablishesProduction`; the hand-back raises that with the maintainer.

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

- [ ] The surface `Establishing` provides one establish event that takes the core, and both establish rules answer it
- [ ] `EstablishProductionCore` requires a confluence that is not inherited, and no establish is refused or allowed that was not before
- [ ] One open question on host-supplied cores is added, and its "Until decided" clause keeps today's behaviour
- [ ] `CoreKind`, the rules that read `run.core`, `RunDiagnostics`, `FakeCoreRecords`, `Run.recorded_writes` and `Run.location` are unchanged, and no refusal reason or order is named
- [ ] Anything the maintainer did not answer is marked "Derived" or recorded as an open question, and no existing open question is resolved
- [ ] Handbook text that restates the specification is updated in the same change, and the prototype's record says what was decided
- [ ] `just check-specs` and `just analyse-specs` report zero diagnostics and zero findings, and `just check` ends green
- [ ] The adversarial review ran as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [ ] No code is added
