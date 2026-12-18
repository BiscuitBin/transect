# 18: The data writer dies

**Status:** ready-for-agent

**Blocked by:** ticket 15, The shutdown limit cuts a run off; ticket 17, A failed batch costs one batch

**External precondition:** None beyond its blockers.

**Slice:** 8, The store fails.

**What to build:** If the data writer dies, every queued row is counted, later writes are discarded and counted, the open file is sealed, and pushing and deleting go on.

**The risk its slice retires:** DuckDB's own disk faults cannot be made from Rust (sweep 1), so these rules are proved in the rig and the driver's reading of errors is the part left exposed.

**Rules of the specification it builds:**

- The data writer's life (`core.writer`): `DataWriterDiesUnexpectedly`
- The open file (`core.open_file`): `SealFileOnWriterDeath`
- Handles and the write decision (`core.admission`): `DiscardWriteAfterWriterDied`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'What would reopen this'.
- `plan/plan.json`: `core.writer`, `runtime.writer`.

**Acceptance criteria:**

- [ ] A failure that escapes the handling of one batch stops the data writer for good: every queued row and the batch in hand are counted as `lost_store_failed`, and the open file is sealed with its log.
- [ ] Every later write is discarded and counted as `discarded_writer_stopped`, and the first is logged.
- [ ] Pushing, deleting and sweeping go on after the writer has died.
- [ ] A panic on the writer thread is caught at the top of the thread and reported as the writer's death; it never crosses into Python.
- [ ] The snapshot shows the writer as stopped.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- A dead writer stays stopped for the MVP: the maintainer's choice, to be looked at again afterwards.

**Out of scope:**

- Restarting a writer.
