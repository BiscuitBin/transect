# 17: A failed batch costs one batch

**Status:** ready-for-agent

**Blocked by:** ticket 13, A killed task's rows arrive; ticket 16, The receiver misbehaves

**External precondition:** None beyond its blockers.

**Slice:** 8, The store fails.

**What to build:** A failed open, a failed store, a file that stops working and a failed close each lose the batch in hand and nothing else. The writer reports that it is failing until a store succeeds, and a file left with a log is made whole before it is pushed.

**The risk its slice retires:** A fake file system in Rust cannot reach DuckDB's own disk calls (sweep 1, question 9), so these rules are proved in the rig with a fake store. The store driver's reading of DuckDB's errors is tested against real faults made from outside the process: sweep 2, question 11 and ticket 41 made several. What is not made for real is the part left exposed.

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
- Which real faults the store driver's tests will make, before any failure is called unreachable. Two need no tool: a file-size limit on a child process (`RLIMIT_FSIZE` with `SIGXFSZ` ignored: sweep 2, question 11, and sweep 5, question 4, measured unprivileged on Linux and read for macOS), and DuckDB's own setting that makes a checkpoint fail, made inside the process (sweep 2, question 3, and ticket 41 measured it on the Python package: read ticket 02's result for the crate's bundled build). Three more are Linux only, and none has been run in this repository: `strace` fault injection, with which sweep 2, question 11 made `ENOSPC` and `EIO` without saying what privilege it had; and the two tools sweep 1, question 9 read and did not run, `unreliablefs`, which needs `/dev/fuse` and in a container `--cap-add SYS_ADMIN`, and a preloaded C shim, which the sweep reads as unprivileged on glibc. Find out what CI allows before a test leans on one of the three: a tool that CI cannot run is not a gate, and its faults are listed as not exercised, with the reason. Say which run on macOS and which on Linux only.

**Acceptance criteria:**

- [ ] A failed open loses the batch that needed the file, and the next batch tries again.
- [ ] A failed store loses the batch in hand, whether or not it reached the disk, and nothing is taken or closed until the file has been tested with a trivial query.
- [ ] A file that still works is kept. One that does not is closed as it is, with its log, and a new file is opened.
- [ ] The writer reports `failing` from the first failure until a store succeeds.
- [ ] A close that fails leaves a file with a log, which is opened and closed under the claim before it is pushed. This is the first run's own closed file with a log: `FinishOpeningSealedFile`, built in ticket 13, is shown on it here. If ticket 20 has landed, a close for the disk limit that fails still marks its file as waiting for its one push attempt.
- [ ] Each lost row is counted once as `lost_store_failed`, and the first for a table is logged at once from the writer thread.
- [ ] A panic that unwinds out of a call made for one batch (an open, a store, the test query or a close) is caught around that call and handled as that call's failure, under that call's own rule, and the writer goes on. In an open (`DropBatchWithoutFile`): the batch that needed the file is lost and counted, the writer reports `failing`, there is no file to test, and the next batch tries to open one again. In a store (`FailBatch`, `FailAnotherBatch`): the batch in hand is lost and counted, the writer reports `failing`, and nothing is taken or closed until the file has been tested. In the test query (`CloseUnusableFile`): the file is closed as it is, with its log, the next batch goes into a new file, and no further row is lost. In a close (`FailCloseOpenFile`): no row is in hand, so none is lost or counted, the writer's status does not change, and the file is left with its log as after any close that fails (the criterion on a close that fails, above). The fake store panics inside each of the four calls to show it, and no profile sets `panic = "abort"`.
- [ ] Two cases wait for whichever of this ticket and its neighbour is done second, which drives them in the rig: with ticket 19, a run's own file that is left with a log and then cannot be opened (the own-file branch of `MarkFileUnreadable`); with ticket 20, the disk limits measured after a failed batch.
- [ ] Every one of these is driven in the core's test rig. The store driver's reading of DuckDB's errors is tested against every real fault the check above found it can make in the bundled DuckDB. The hand-back lists each failure of sweep 2, question 11's table as exercised against the real driver, exercised only through the fake store, or not exercised, with the reason.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- A file-system trait in Rust cannot inject into DuckDB's own disk calls: that is all sweep 1 found. "Not injectable through our ports" is not "not exercised against the real driver". Keep the two apart in the hand-back.

**Out of scope:**

- The writer's death (ticket 18).
