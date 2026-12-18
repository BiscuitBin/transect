# 04: Write through a handle to a fake run

**Status:** ready-for-agent

**Blocked by:** ticket 03, Declare tables and run a fake reporter

**External precondition:** None beyond its blockers.

**Slice:** 1, A fake run, end to end.

**What to build:** From Python: declare a scope, open a handle with or without a tenant, and write. Every outcome a fake run can give is counted once and recorded, with its attribution and tenant. A write through a closed handle raises ClientClosedError. An application can now test its own code against the fake reporter.

**The risk its slice retires:** The shape of the core: events in, effects out, behind one lock. Everything later leans on it.

**Rules of the specification it builds:**

- Handles and the write decision (`core.admission`): `OpenClientHandle`, `CloseClientHandle`, `DiscardWriteThroughClosedHandleInPython`, `DiscardWriteWithoutRun`, `DiscardWriteWhileClosing`, `DiscardWriteToForeignTable`, `RefuseInvalidRow`, `RefuseOversizeRow`
- The fake reporter (`core.fake`): `AcceptRowOnFakeReporter`, `FakeReporterRecordsWrite`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'Python'.
- `CONTEXT.md`: the maintainer's answers on the Python API.
- `plan/plan.json`: `core.admission`, `core.fake`, `values.tenant`.
- `research/typing-spike.md`: why the stub types handles and writes as it does.

**Acceptance criteria:**

- [ ] `scope(TenantClass)` and `get_client()` / `get_client(scope, {...})` open a handle; opening and closing never raise.
- [ ] A write to a fake run ends in exactly one outcome, checked in the specification's order: closed handle, no run, closing, foreign table, does not fit, too large, accepted. Each is counted once in the counter its outcome names.
- [ ] A write through a closed handle is counted and then raises `ClientClosedError`, with or without a run. A write called wrongly raises nothing and is counted, as decision 0013 says.
- [ ] The tenant in force is resolved against the table's levels: attributed, unattributed or untenanted, with a dropped level counted. A tenant on the write replaces the handle's whole tenant.
- [ ] `FakeRun.recorded_writes` holds one record for each write that reached the run, with its outcome, values, attribution and tenant.
- [ ] With the columns needed so far (text and integer), the writing, fake-reporter-records and run-diagnostics tests of the API proposal that need no other column type pass. A scene shows an application testing its own code with the fake reporter.
- [ ] The documentation says that a handle is used only by the thread or task that opened it, and that this is not checked.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- The write decision does no I/O. That is what makes 'never blocks' true.
- The checked handle and the two write signatures are in the approved stub: build them as they are.

**Out of scope:**

- The other five column types and the json text (ticket 05).
- The queue: a fake run has none.
