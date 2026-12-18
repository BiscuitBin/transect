# 08: One row to disk

**Status:** ready-for-agent

**Blocked by:** ticket 02, What the build must check first; ticket 05, Every value that fits, and every one that does not; ticket 07, A production run: its folder, its claim, its producer

**External precondition:** The maintainer's answer on building `DiscardWriteWhileClosing` here and not in ticket 04.

**Slice:** 2, One row to disk.

**What to build:** A row written to a production run is queued, stored by the data writer in a DuckDB file of layout version 1, and the file is closed whole when the run ends or a file limit is reached. The `duckdb` Python package reads back the row, its position, its tenant and the producer. The wheel stores a row on wolfi-base.

**The risk its slice retires:** DuckDB from Rust on our own thread, and a thread of ours beside Python.

**Rules of the specification it builds:**

- Handles and the write decision (`core.admission`): `AcceptRow`, `DiscardWriteWhileClosing`
- The open file (`core.open_file`): `OpenDatabaseFile`, `AttachOpenFile`, `CloseOpenFile`
- Batches (`core.batch`): `TakeBatch`, `TakeRow`, `StoreBatch`, `StoreRow`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'The local store', 'The hand-over' (Format).
- Ticket 45's hand-back: 'Layout version 1' and what follows it.
- `plan/plan.json`: `core.batch`, `core.open_file`, `core.queue`, `drivers.duckdb`, `runtime.writer`.
- Research sweep 2: questions 1 to 6 and 12.

**Tests of the API proposal that join the repository's tests here:**

- `test_run_diagnostics.py::test_a_production_run_reports_its_queue_writer_and_disk`
- `test_storing.py::test_a_file_closes_on_age`
- `test_storing.py::test_a_file_names_its_producer`
- `test_storing.py::test_a_row_is_stored_and_read_back`
- `test_storing.py::test_positions_only_increase_across_a_runs_files`
- `test_storing.py::test_the_end_of_establish_stores_what_is_queued_and_closes_the_file`

**Check first:**

- Ticket 02's results for the transaction, the flush and the checkpoint: build on what was measured there.
- The open-time settings that sweep 2, questions 5 and 6, measured only on the Python wheel: with `async_threads=0`, extensions off, an empty extension folder and no access outside the file, a batch still stores and a checkpoint still closes the file whole. The sweep found that the last setting blocks `ATTACH` of another file: say so in the hand-back, for ticket 13.

**Acceptance criteria:**

- [ ] A row accepted on a production run is queued with the next position and the client's time, taken by the data writer in a batch of the oldest rows, and stored in one transaction.
- [ ] A write made while a production run is closing is discarded and counted as `discarded_closing`, between no run and foreign table in the order of ticket 04. It is driven in the core's test rig.
- [ ] The file has layout version 1 exactly as ticket 45's hand-back gives it: the layout's own tables, the file's row, the producer, each table's definition, and the data tables with position, time, attribution and tenant columns. No constraint, no index, nothing VARIANT.
- [ ] A file is closed whole, with no log beside it, when the run ends, after `file_max_age`, or at `file_max_size`. While the run is working, an open file with no data rows is left open whatever its age or size, even if it holds a producer row.
- [ ] DuckDB is opened with one thread, a memory limit, automatic extension loading and installing off, and an empty extension folder.
- [ ] The `duckdb` Python package reads back every column type, the position, the tenant and the producer.
- [ ] The tests' file reader is built here. It lists only closed files, tells them from the open one without opening it, and reads them with the `duckdb` Python package. It gives a run id as text, not the `UUID` object the package may return (`conftest.py`, `FileReader`).
- [ ] A row is stored through the wheel on `wolfi-base`.
- [ ] The snapshot shows the queue, the stored position and the writer's status while this happens.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- The writer thread holds the core's lock only to take a batch and to report what happened, never during a call into DuckDB.
- Never rename a file between creating it and closing it: ticket 45 measured that the name is in the file's bytes.
- `AcceptRow` raises `FailureCounted` for a dropped tenant level. The rules that answer it are ticket 06's, which this ticket does not wait for: raise it either way. Ticket 14 is the first to show a failure of a production run in the host's log.
- Close the connection with the call that returns its error, never by dropping it: sweep 2 read that a drop panics when the close fails.

**Out of scope:**

- Keyed state tables (ticket 11).
- Any store failure (ticket 17).
- The queue's limits (ticket 14). Until then no test fills the queue: a write that does not fit has no rule yet.
- Closing the open file for the disk limit (ticket 20).
