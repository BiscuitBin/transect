# 36: Measure a plain file as the local store

**Status:** ready-for-agent

**Blocked by:** none. It can run alongside the other measuring tickets and ticket 38.

**External precondition:** The maintainer authorises network access in the session that picks this up, and Docker is running for the Linux results. Without network access, stop and report.

**Recommended agent:** Claude Code, Opus 5.5 (`claude-opus-5-5`), high effort.

**What to build:** Measured facts about a plain append-only file as the client's local store, for ticket 39 to compare with the other three candidates. It delivers findings in `research/36-a-plain-file-as-the-local-store.md`. It recommends nothing, answers no open question, and does not edit the specification.

**Questions it owns:** none. It informs open questions 1, 6, 8 and 26, and the storage engine, all owned by ticket 39.

**Read first:**

- `STORAGE-MEASUREMENTS.md`, beside `CONTEXT.md`. It sets the workload, the six measurements, the timing lock and the form of the results. Follow it exactly.
- `rough_ideas.md`, "Open questions" and "Prototypes", on an append-only file as a queue.

**The candidate:** JSON Lines, one object per row, appended to a file with one write per commit. It has no compression of its own, so run the extra compression case with each commit written as one zstd frame. It is also the floor the other candidates are compared with.

**Also measure:**

1. **A torn last line.** In the killed-task measurement, record how often the file ends in part of a commit, and what a reader must do to tell.
2. **One shared owner.** This one serves every candidate. A task sends each commit over a Unix socket to the parent, with a plain blocking send and no queue of its own, and the parent alone writes the file. Run one task of 1 row, then 1, 4 and 8 tasks of 100,000 rows at once. Report each task's start-up and exit time and the parent's rows per second. Record what a write in the task does when the parent is slow, and when the parent is killed.

**Out of scope:** the other candidates; choosing or ranking; query speed; tuning beyond what the protocol allows; musl, x86_64 macOS, free-threaded Python and Rust hosts; product code.

**Adversarial review:** Follow `REVIEW.md` at one key moment, before hand-back, while the code still exists. Request both reviews: the sources lens from Codex with Astra (`gpt-6-astra`, high effort), and the reasoning lens from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. Give them the research file, the code and its raw output. Questions to put to them:

1. Does the raw output support every number and every "works" or "fails"?
2. Was the protocol followed exactly, and is each departure stated?
3. Do the settings really give the durability level claimed?
4. Is the shared-owner test fair to both layouts, and does it show what happens to rows when the parent is slow or killed?
5. Does any sentence recommend or rank a candidate?

**Acceptance criteria:**

- [ ] All six shared measurements and the ones above have results on both platforms. If one cannot be had, the maintainer agreed to leave it out, and their answer is recorded
- [ ] Every result names its versions, settings, machine and commands, and the controls are recorded beside the timings
- [ ] The research file ends with the shared table and recommends nothing
- [ ] No spike code, dependency or lockfile change is committed, the worktree is kept for ticket 39, and the timing lock is removed
- [ ] Neon and Astra both reviewed, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [ ] `just check` ends green, and `git status --short` is empty
