# 34: Measure DuckDB as the local store

**Status:** ready-for-agent

**Blocked by:** none. It can run alongside the other measuring tickets and ticket 38.

**External precondition:** The maintainer authorises network access in the session that picks this up and says which DuckDB version the application uses, and Docker is running for the Linux results. Without network access, stop and report.

**Recommended agent:** Claude Code, Opus 5.5 (`claude-opus-5-5`), high effort. It needs `AskUserQuestion`, to ask for that version if it was not given.

**What to build:** Measured facts about DuckDB as the client's local store, for ticket 39 to compare with the other three candidates. It delivers findings in `research/34-duckdb-as-the-local-store.md`. It recommends nothing, answers no open question, and does not edit the specification.

**Questions it owns:** none. It informs open questions 1, 6, 8 and 26, and the storage engine, all owned by ticket 39.

**Read first:**

- `STORAGE-MEASUREMENTS.md`, beside `CONTEXT.md`. It sets the workload, the six measurements, the timing lock and the form of the results. Follow it exactly.
- `research/27-a-bundled-duckdb-isolated-from-the-hosts.md`: sections 2.1, 3, 4.1 and 5, and "Follow-ups" 1, 2, 5, 8 and 13.
- `research/17-platform-facts.md`: P10.

**The candidate:** DuckDB, bundled into the extension module and written through its Appender. Measure with its default settings. Repeat only the 100,000-row short task and the long-lived process with one thread and a memory limit, and report the limit. DuckDB compresses by default when it checkpoints, so it has no extra compression case.

**Also measure:**

1. **Two DuckDBs in one process.** The application uses DuckDB itself, so ask the maintainer which version before starting. Load the module beside that `duckdb` wheel, and beside one other version that differs from the bundled one, in both import orders. Each copy opens its own file, writes, reads, and raises and catches an error. Record which version served each call: a successful import alone proves nothing. Record memory and threads with both copies working.
2. **The log.** Report the write-ahead log apart from the main file in every size, and what makes each shrink.

**Out of scope:** the other candidates; choosing or ranking; query speed; tuning beyond what the protocol allows; musl, x86_64 macOS, free-threaded Python and Rust hosts; product code.

**Adversarial review:** Follow `REVIEW.md` at one key moment, before hand-back, while the code still exists. Request both reviews: the sources lens from Codex with Astra (`gpt-6-astra`, high effort), and the reasoning lens from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. Give them the research file, the code and its raw output. Questions to put to them:

1. Does the raw output support every number and every "works" or "fails"?
2. Was the protocol followed exactly, and is each departure stated?
3. Do the settings really give the durability level claimed?
4. Does the two-DuckDB test show which copy served each call, in both import orders?
5. Does any sentence recommend or rank a candidate?

**Acceptance criteria:**

- [ ] All six shared measurements and the ones above have results on both platforms. If one cannot be had, the maintainer agreed to leave it out, and their answer is recorded
- [ ] Every result names its versions, settings, machine and commands, and the controls are recorded beside the timings
- [ ] The research file ends with the shared table and recommends nothing
- [ ] No spike code, dependency or lockfile change is committed, the worktree is kept for ticket 39, and the timing lock is removed
- [ ] Neon and Astra both reviewed, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [ ] `just check` ends green, and `git status --short` is empty
