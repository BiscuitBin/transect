# 35: Measure SQLite as the local store

**Status:** ready-for-agent

**Blocked by:** none. It can run alongside the other measuring tickets and ticket 38.

**External precondition:** The maintainer authorises network access in the session that picks this up, and Docker is running for the Linux results. Without network access, stop and report.

**Recommended agent:** Claude Code, Opus 5.5 (`claude-opus-5-5`), high effort.

**What to build:** Measured facts about SQLite as the client's local store, for ticket 39 to compare with the other three candidates. It delivers findings in `research/35-sqlite-as-the-local-store.md`. It recommends nothing, answers no open question, and does not edit the specification.

**Questions it owns:** none. It informs open questions 1, 6, 8 and 26, and the storage engine, all owned by ticket 39.

**Read first:**

- `STORAGE-MEASUREMENTS.md`, beside `CONTEXT.md`. It sets the workload, the six measurements, the timing lock and the form of the results. Follow it exactly.
- `research/17-platform-facts.md`: P11.
- `research/27-a-bundled-duckdb-isolated-from-the-hosts.md`: C7 and C10, on two copies of SQLite.

**The candidate:** SQLite, bundled into the extension module, in WAL mode, with a prepared insert inside one transaction per commit. It has no compression of its own, so report the default only.

**Also measure:**

1. **Beside Python's own `sqlite3`.** Load the module in a process that also uses `sqlite3`, in both import orders, with each copy on its own file. Record which version served each call. Then open the same file from both copies. While one holds a write transaction open, close the other. A separate process tries to write to the file before and after that close: record whether it is kept out both times. SQLite's documentation warns about this case.
2. **Space.** Report the WAL file apart from the main file, and what `VACUUM` or incremental auto-vacuum costs in the long-lived process.

**Out of scope:** the other candidates; choosing or ranking; query speed; tuning beyond what the protocol allows; musl, x86_64 macOS, free-threaded Python and Rust hosts; product code.

**Adversarial review:** Follow `REVIEW.md` at one key moment, before hand-back, while the code still exists. Request both reviews: the sources lens from Codex with Astra (`gpt-6-astra`, high effort), and the reasoning lens from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. Give them the research file, the code and its raw output. Questions to put to them:

1. Does the raw output support every number and every "works" or "fails"?
2. Was the protocol followed exactly, and is each departure stated?
3. Do the settings really give the durability level claimed?
4. Does the `sqlite3` test show which copy served each call, and is the lock test sound?
5. Does any sentence recommend or rank a candidate?

**Acceptance criteria:**

- [ ] All six shared measurements and the ones above have results on both platforms. If one cannot be had, the maintainer agreed to leave it out, and their answer is recorded
- [ ] Every result names its versions, settings, machine and commands, and the controls are recorded beside the timings
- [ ] The research file ends with the shared table and recommends nothing
- [ ] No spike code, dependency or lockfile change is committed, the worktree is kept for ticket 39, and the timing lock is removed
- [ ] Neon and Astra both reviewed, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [ ] `just check` ends green, and `git status --short` is empty
