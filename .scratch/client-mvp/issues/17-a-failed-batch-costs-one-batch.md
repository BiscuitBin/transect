# 17: A failed batch costs one batch

**Status:** ready-for-agent

**Blocked by:** ticket 13, A killed task's rows arrive; ticket 16, The receiver misbehaves

**External precondition:** None beyond its blockers.

**Slice:** 8, The store fails.

**What to build:** A failed open, a failed store, a file that stops working and a failed close each lose the batch in hand and nothing else. The writer reports that it is failing until a store succeeds, and a file left with a log is made whole before it is pushed.

**The risk its slice retires:** DuckDB's own disk faults cannot be made from Rust (sweep 1), so these rules are proved in the rig and the driver's reading of errors is the part left exposed.

**Rules of the specification it builds:**

- Batches (`core.batch`): `DropBatchWithoutFile`, `StoreBatchAndRecover`, `FailBatch`, `FailAnotherBatch`, `LoseRowToStoreFailure`
- The open file (`core.open_file`): `KeepWorkingFile`, `CloseUnusableFile`, `FailCloseOpenFile`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Ticket 41's hand-back: what it measured about a refused write and a failed checkpoint.
- `plan/plan.json`: `core.batch`, `core.open_file`, `drivers.duckdb`.
- Research sweep 2: questions 10 to 12. Sweep 1: question 9.

**Check first:**

- How the crate's error tells a write that was refused from a file that is broken, and which DuckDB calls can panic. The research names two that can.

**Acceptance criteria:**

- [ ] A failed open loses the batch that needed the file, and the next batch tries again.
- [ ] A failed store loses the batch in hand, whether or not it reached the disk, and nothing is taken or closed until the file has been tested with a trivial query.
- [ ] A file that still works is kept. One that does not is closed as it is, with its log, and a new file is opened.
- [ ] The writer reports `failing` from the first failure until a store succeeds.
- [ ] A close that fails leaves a file with a log, which is opened and closed under the claim before it is pushed.
- [ ] Each lost row is counted once as `lost_store_failed`, and the first for a table is logged at once from the writer thread.
- [ ] Every one of these is driven in the core's test rig. The store driver's reading of DuckDB's errors is tested for the failures that can be made for real, and the rest are listed as not reachable.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- DuckDB's own disk faults cannot be made from Rust. The driver's reading of errors is the part left exposed: say plainly what was and was not exercised.

**Out of scope:**

- The writer's death (ticket 18).
