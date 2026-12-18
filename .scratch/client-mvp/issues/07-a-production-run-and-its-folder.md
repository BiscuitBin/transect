# 07: A production run: its folder, its claim, its producer

**Status:** ready-for-agent

**Blocked by:** ticket 01, Bundled DuckDB in the wheel, on every platform; ticket 03, Declare tables and run a fake reporter

**External precondition:** None beyond its blockers.

**Slice:** 2, One row to disk.

**What to build:** `establish(Production(...))` checks its settings, makes the run's own folder under the root, claims it, resolves the producer, and gives the folder back when the block ends. A second run on the same root gets its own folder. Every refusal raises EstablishError and leaves no run.

**The risk its slice retires:** DuckDB from Rust on our own thread, and a thread of ours beside Python.

**Rules of the specification it builds:**

- The run (`core.run`): `EstablishProductionReporter`
- Folders and claims (`core.claim`): `CreateRunLocation`, `ClaimOwnLocation`, `ReleaseClaim`
- The data writer's life (`core.writer`): `StartDataWriter`, `DataWriterStopsAtTheEnd`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'How processes share the work', 'What happens when the host forks', 'Left to the build'.
- `plan/plan.json`: `core.run`, `core.claim`, `core.writer`, `drivers.fs`, `drivers.system`, `runtime.outbox`, `host.log`.
- Research sweep 5: questions 1, 2 and 10. `research/README.md`: the rows on file locks.
- `research/README.md`: the row on PyO3.

**Tests of the API proposal that join the repository's tests here:**

- `test_establishing.py::test_a_bad_endpoint_is_refused`
- `test_establishing.py::test_a_malformed_producer_setting_is_refused`
- `test_establishing.py::test_each_run_gets_its_own_folder_under_the_root`
- `test_establishing.py::test_establish_does_not_contact_the_receiver`

**Check first:**

- On macOS and Linux, with the build's own lock: a second claim on a held folder is refused; a killed holder's claim is free at once; a subprocess does not hold it.
- In the lockfile as it stands: is `getrandom` already there, and in which version? Ticket 03 added it for the run id if it ran first; sweep 1, question 3 says the `duckdb` crate brings it. Whatever the answer, `gethostname`, and `getrandom` if it is not yet a direct dependency, each need their reason beside their range (decision 0005).
- With the data writer thread running, and the core's lock held by it at the moment of a fork: what a forked child can do without touching that lock. Sweep 4, question 8: the fork hook "cannot unlock Rust mutexes", and the process id must be checked "before touching any Rust lock". Ticket 22 builds the child's behaviour. Settle here that the lock's shape allows it, and change the shape here if it does not. Say also whether a test can hold the lock at a fork on purpose: no Rust test can fork, since `unsafe` is forbidden, and a Python test cannot hold a Rust lock without a hook in the module.
- The way a record made on a thread of ours reaches Python's `logging` (the maintainer asked for this check here, 2026-12-18). A reading of PyO3 0.30.1 says a Rust thread must not attach to Python on this build. The plan's answer is a Python thread that waits inside a call into Rust: prove it here, at interpreter exit too, on the floor Python and the pinned one. No rule built here makes such a record, so make one on the data writer thread for the test only, through a hook that is no public name. Keep the outbox and the waiting thread: ticket 16 builds on them. If it cannot be proved, stop and report: another answer touches "logged at once", which decision 0013 adopts.

**Acceptance criteria:**

- [ ] `establish(Production(...))` raises `EstablishError` and makes no run for: an empty root, a root that cannot hold runs, an endpoint that is not valid, a producer that is missing or not valid, and an establish inside another. The refusal in a forked child comes with ticket 22.
- [ ] A production run gets a run id that sorts by time, its own folder under the root named by that id, and the claim on that folder. A second process on the same root gets a folder of its own.
- [ ] The producer is resolved once: the service, the host name (detected, given, or left out), the process role, the process id and the parent run id.
- [ ] When the block ends the run ends, its data writer stops, and its claim is released. A subprocess started as a new program never holds its parent's claim.
- [ ] The tests listed above pass on macOS and on Linux.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- The research and a reading of the standard library point to `std`'s file lock on a lock file inside the folder. DuckDB's own lock is a process's lock and cannot be the claim. The kind of lock is left to the build by decision 0013: choose it here and say so.
- A root on a Docker Desktop bind mount on a Mac may grant one lock twice (read, not run). Say so in the documentation.
- Writes to a production run are accepted from ticket 08 on.
- `just lock` and `just sync`, which reach the network, are authorised for `gethostname`, and for `getrandom` if it is not yet a direct dependency, and for nothing else (the maintainer, 2026-12-18).

**Out of scope:**

- Storing rows (ticket 08).
- Claiming another run's folder (ticket 12).
