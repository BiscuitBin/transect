# 37: Measure Apache Arrow as the local store

**Status:** ready-for-agent

**Blocked by:** none. It can run alongside the other measuring tickets and ticket 38.

**External precondition:** The maintainer authorises network access in the session that picks this up, and Docker is running for the Linux results. Without network access, stop and report.

**Recommended agent:** Claude Code, Opus 5.5 (`claude-opus-5-5`), high effort.

**What to build:** Measured facts about Apache Arrow files as the client's local store, for ticket 39 to compare with the other three candidates. It delivers findings in `research/37-apache-arrow-as-the-local-store.md`. It recommends nothing, answers no open question, and does not edit the specification.

**Questions it owns:** none. It informs open questions 1, 6, 8 and 26, and the storage engine, all owned by ticket 39.

**Read first:**

- `STORAGE-MEASUREMENTS.md`, beside `CONTEXT.md`. It sets the workload, the six measurements, the timing lock and the form of the results. Follow it exactly.
- `research/29-columnar-compression-of-time-series-tables.md`: E1, on Arrow IPC, and A1 and A2 for contrast.

**The candidate:** Arrow IPC, through the Rust `arrow` crates, with one record batch per commit. Use the stream format for the six shared measurements. Feather version 2 is the Arrow IPC file format, and is compared below. For the extra compression case, use zstd.

**Also measure:**

1. **Stream against Feather.** Repeat the short task and the killed task with the file format, which ends in a footer. Record what a reader can recover when the process dies before the footer is written.
2. **Small batches.** Report bytes per row at 1, 1,000 and 10,000 rows to a batch. The task id and event name may use dictionary encoding: report with and without it.

**Out of scope:** the other candidates; choosing or ranking; query speed; tuning beyond what the protocol allows; musl, x86_64 macOS, free-threaded Python and Rust hosts; product code.

**Adversarial review:** Follow `REVIEW.md` at one key moment, before hand-back, while the code still exists. Request both reviews: the sources lens from Codex with Astra (`gpt-6-astra`, high effort), and the reasoning lens from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. Give them the research file, the code and its raw output. Questions to put to them:

1. Does the raw output support every number and every "works" or "fails"?
2. Was the protocol followed exactly, and is each departure stated?
3. Do the settings really give the durability level claimed?
4. Does the killed-task test separate the stream format from Feather, and is dictionary encoding reported both ways?
5. Does any sentence recommend or rank a candidate?

**Acceptance criteria:**

- [ ] All six shared measurements and the ones above have results on both platforms. If one cannot be had, the maintainer agreed to leave it out, and their answer is recorded
- [ ] Every result names its versions, settings, machine and commands, and the controls are recorded beside the timings
- [ ] The research file ends with the shared table and recommends nothing
- [ ] No spike code, dependency or lockfile change is committed, the worktree is kept for ticket 39, and the timing lock is removed
- [ ] Neon and Astra both reviewed, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [ ] `just check` ends green, and `git status --short` is empty
