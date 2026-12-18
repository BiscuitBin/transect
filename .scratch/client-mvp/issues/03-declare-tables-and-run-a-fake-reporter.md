# 03: Declare tables and run a fake reporter

**Status:** ready-for-agent

**Blocked by:** None (can start immediately)

**External precondition:** Decision 0013 merged to main.

**Slice:** 1, A fake run, end to end.

**What to build:** From Python: make a confluence from a Config, declare time series and keyed state tables from TypedDicts, and enter and leave `establish(Fake())`. Bad settings and bad declarations raise. A snapshot shows the run. The core's test rig exists and checks every invariant after every step.

**The risk its slice retires:** The shape of the core: events in, effects out, behind one lock. Everything later leans on it.

**Rules of the specification it builds:**

- Confluences and tables (`core.registry`): `CreateConfluence`, `DeclareTable`, `RedeclareIdenticalTable`
- The run (`core.run`): `OpenCountersForLateTable`, `EstablishFakeReporter`, `AttachRun`, `BeginClosing`, `FinishClosing`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'What is adopted', 'Python', 'What code is authorised'.
- The API proposal: the stub and `DECISIONS.md`.
- `plan/plan.json`: the parts, and the components `core.registry`, `core.run`, `core.counters`, `host.declare`, `tests.rig`.
- Research sweep 4: reading a TypedDict at run time.

**Check first:**

- The open-decisions entry on arithmetic overflow comes due with the first counters and positions. Take it to the maintainer in this ticket; do not choose.

**Acceptance criteria:**

- [ ] A confluence is made from a `Config`; each of the twelve limits below its minimum, or of the wrong type, raises as the stub says.
- [ ] `time_series` and `keyed_state` declare a table from TypedDicts. Every refusal of a declaration raises `DeclarationError`; an identical redeclaration returns the same table; a snapshot state table is refused.
- [ ] `establish(Fake())` yields a run with an id, a second establish inside it raises `EstablishError`, and one after it starts a new run.
- [ ] `diagnostics()` returns a snapshot with the confluence's counters and the run's, all at zero.
- [ ] The core takes events and gives effects behind one lock, and reads no clock, file or socket. A test rig drives it with scripted events and checks every invariant that can already be broken after every step.
- [ ] The declaring, diagnostics and fake-run establishing tests of the API proposal join the repository's tests and pass.
- [ ] The stub gains exactly the names built here, as the approved proposal has them, and `just py-stubtest` passes.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- Everything later leans on the core's shape. Keep it one machine: an event in, one step, work for the outside out.
- A TypedDict defined inside a function under `from __future__ import annotations` cannot be resolved: it is refused with `DeclarationError`, not misread.

**Out of scope:**

- Handles and writes (ticket 04).
- A production reporter (ticket 07).
