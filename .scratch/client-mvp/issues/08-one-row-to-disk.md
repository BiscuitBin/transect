# 08: One row to disk

**Status:** ready-for-agent

**Blocked by:** ticket 02, What the build must check first; ticket 05, Every value that fits, and every one that does not; ticket 07, A production run: its folder, its claim, its producer

**External precondition:** None beyond its blockers.

**Slice:** 2, One row to disk.

**What to build:** A row written to a production run is queued, stored by the data writer in a DuckDB file of layout version 1, and the file is closed whole when the run ends or a file limit is reached. The `duckdb` Python package reads back the row, its position, its tenant and the producer. The wheel stores a row on wolfi-base.

**The risk its slice retires:** DuckDB from Rust on our own thread, and a thread of ours beside Python.

**Rules of the specification it builds:**

- Handles and the write decision (`core.admission`): `AcceptRow`
- The open file (`core.open_file`): `OpenDatabaseFile`, `AttachOpenFile`, `CloseOpenFile`
- Batches (`core.batch`): `TakeBatch`, `TakeRow`, `StoreBatch`, `StoreRow`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'The local store', 'The hand-over' (Format).
- Ticket 45's hand-back: 'Layout version 1' and what follows it.
- `plan/plan.json`: `core.batch`, `core.open_file`, `core.queue`, `drivers.duckdb`, `runtime.writer`.
- Research sweep 2: questions 1 to 6 and 12.

**Check first:**

- Ticket 02's results for the transaction, the flush and the checkpoint: build on what was measured there.

**Acceptance criteria:**

- [ ] A row accepted on a production run is queued with the next position and the client's time, taken by the data writer in a batch of the oldest rows, and stored in one transaction.
- [ ] The file has layout version 1 exactly as ticket 45's hand-back gives it: the layout's own tables, the file's row, the producer, each table's definition, and the data tables with position, time, attribution and tenant columns. No constraint, no index, nothing VARIANT.
- [ ] A file is closed whole, with no log beside it, when the run ends, after `file_max_age`, or at `file_max_size`; an empty file is not closed for age.
- [ ] DuckDB is opened with one thread, a memory limit, automatic extension loading and installing off, and an empty extension folder.
- [ ] The `duckdb` Python package reads back every column type, the position, the tenant and the producer. The storing tests of the API proposal pass.
- [ ] A row is stored through the wheel on `wolfi-base`.
- [ ] The snapshot shows the queue, the stored position and the writer's status while this happens.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- The writer thread holds the core's lock only to take a batch and to report what happened, never during a call into DuckDB.
- Never rename a file between creating it and closing it: ticket 45 measured that the name is in the file's bytes.

**Out of scope:**

- Keyed state tables (ticket 11).
- Any store failure (ticket 17).
- The queue's limits (ticket 14).
