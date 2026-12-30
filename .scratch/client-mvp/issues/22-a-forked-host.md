# 22: A forked host

**Status:** ready-for-agent

**Blocked by:** ticket 04, Write through a handle to a fake run; ticket 07, A production run: its folder, its claim, its producer; ticket 09, The test receiver

**External precondition:** None beyond its blockers.

**Slice:** 10, A forked host, and what is left.

**What to build:** In a forked child, the copy of a confluence keeps its tables and handles and has no run: writes are discarded and counted, a production establish raises, and a fake reporter is refused on the copy but allowed on a confluence the child makes.

**The risk its slice retires:** Fork is refused, not supported, so little is built. What is at risk is the refusal itself: a forked child inherits the core's lock, perhaps held by a thread that does not exist there (sweep 4, question 8). Ticket 07 checks the lock's shape first, and this slice proves it with a live production run.

**Rules of the specification it builds:**

- Confluences and tables (`core.registry`): `ForkCopiesConfluence`, `InheritedConfluenceCarriesState`

**Read first:**

- `.scratch/client-mvp/CONTEXT.md`, and decision 0013 in full before any client code.
- Decision 0013: 'What happens when the host forks'.
- `plan/plan.json`: `core.registry`, `host.blocks`.
- Research sweep 4: fork detection. Sweep 5: question 6.

**Tests of the API proposal that join the repository's tests here:**

- `test_establishing.py::test_a_forked_child_cannot_establish_production`
- `test_establishing.py::test_a_forked_childs_copy_discards_writes`
- `test_establishing.py::test_a_subprocess_is_not_a_forked_child`

**Check first:**

- In a child forked while a production run's threads are alive in the parent: the first call on the inherited confluence returns, and does not wait on a lock one of those threads held. Sweeps 4 and 5 advise a recorded process id, checked before any lock is touched; `os.register_at_fork` does not fire for a fork made in C and cannot free such a lock. Ticket 07 settled the lock's shape: build on what it found.
- That the hook's `after_in_child` has run before the child's first call, on Python 3.11 and the newest supported.
- On macOS: that a child forked while the data writer is inside DuckDB gets as far as its first call on the inherited confluence and exits cleanly. Sweep 5, question 6 read, and did not run, that Apple's frameworks can abort a child forked from a process with threads. If the child dies in code that is not ours, stop and report: the criteria below say "on Linux and on macOS", and what they say for macOS then is the maintainer's.

**Acceptance criteria:**

- [ ] When the host forks, the child gets a copy of each confluence with its tables and open handles and no run.
- [ ] A write through the copy is discarded and counted as `discarded_not_established`.
- [ ] A production establish in a forked child raises `EstablishError`, whatever root it names.
- [ ] A fake reporter is refused on the copy and allowed on a confluence the child makes for itself.
- [ ] A subprocess that has started a new program is not a forked child, and is refused nothing.
- [ ] The tests listed above pass on Linux and on macOS.
- [ ] A child forked while a production run is established and its threads are at work neither hangs nor crashes: its establish raises, its write returns and is counted, and it exits. A test forks many times while rows are being written and stored, so that some forks fall while a thread of ours holds the core's lock; the hand-back says how many, and whether ticket 07 found a way to hold the lock on purpose. On Linux and on macOS.
- [ ] Each rule listed above is named by at least one test, and `just build-plan` still passes.
- [ ] Each test of the API proposal listed above has joined the repository's tests and passes.
- [ ] Behaviour, its tests and its documentation land together; `just check` ends with `All checks passed and the worktree is unchanged.`
- [ ] An adversarial review by Codex or Claude Code was run on the change, and the hand-back lists each finding with its verdict, its resolution and the model that reviewed.

**Points to know:**

- Forked workers are not supported. Whether they ever are stays on the open-decisions register.

**Out of scope:**

- Supporting a forked worker.
