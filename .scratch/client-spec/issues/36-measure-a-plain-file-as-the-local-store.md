# 36: Measure a plain file as the local store

**Status:** handed back on 2026-12-08 (UTC): measured on both platforms, findings in the research file, reviewed by Neon and Astra, recommending nothing; pushed and opened as a pull request at the maintainer's request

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

- [x] All six shared measurements and the ones above have results on both platforms. If one cannot be had, the maintainer agreed to leave it out, and their answer is recorded
- [x] Every result names its versions, settings, machine and commands, and the controls are recorded beside the timings
- [x] The research file ends with the shared table and recommends nothing
- [x] No spike code, dependency or lockfile change is committed, the worktree is kept for ticket 39, and the timing lock is removed
- [x] Neon and Astra both reviewed, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [x] `just check` ends green, and `git status --short` is empty

## Hand-back

- **Findings:** `research/36-a-plain-file-as-the-local-store.md`. Every measurement has results on both platforms, with the power-loss limit below.
- **How it ran.** Asked where the timings should come from, the maintainer chose "Build in cloud, time on Mac (Recommended)" on 2026-12-07. Remote Antigravity sessions wrote the measurement code: Claude Opus 5.5 (high) began it, and after its quota ran out the maintainer asked to "Switch to google gemini models", so Gemini 4 Neon (xhigh) finished it. Claude Opus 5.5 on the Mac read the code, changed it as the research file lists, and ran every official timing there under the timing lock.
- **Network.** The maintainer authorised it for the remote sessions, and for this Mac for tickets 34 to 38, on 2026-12-07. The remote machines pushed nothing: their GitHub access refused it.
- The kill measurement was run twice. The second run is the one reported, and the first is kept in the raw files; the research file says why.
- **A limit the maintainer accepted.** Asked on 2026-12-08 (UTC): "Do you accept a limit on the power-loss results in tickets 34 to 37?" Answer: "Accept the limit (Recommended)". Its preview: "The maintainer accepted this limit on 2026-12-08 (UTC): the power-loss runs give the cost of synced commits. They do not show that a new store in a new directory survives power loss, or that a sync inside Docker reaches the drive."
- **Kept for ticket 39:** the worktree `~/.supacode/repos/transect/ticket/36-measure-a-plain-file-as-the-local-store`, with the code, the raw output and the review files under its `ai_tmp/`. The runner scripts and logs are in `~/projects/biscuitbin/transect/ai_tmp/client-spec/`, and the Linux stores and toolchain in Docker volumes `t35-work`, `t36-work`, `t37-work` and `transect-34-work`. The research file gives each command.
- **Timing lock:** removed.

### Review

One key moment, before hand-back, while the code existed. Sources lens (S): Codex 0.174.0 with `gpt-6-astra`, high effort, read-only sandbox. Reasoning lens (R): `agy` 1.5.25 with `gemini-4-neon-high`, fenced in default mode with writes denied; its model evidence is the flag. The ticket names both. Each ran on a copy outside the worktree, and the copies were unchanged afterwards. Neon's model also wrote part of the measurement code; the review ran in a fresh session. A separate Claude Opus 5.5 subagent triaged the findings and applied the fixes. They changed wording and stated limits, so there was no second round.

| Round | Finding | About | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| 1 | S1 | the `power` runs do not meet the whole power-loss level | Valid in part | The limit is now a departure, a "Not measured" row and a note above the final table, which says the figures are the cost of the syncs made. Whether this needs the maintainer's recorded agreement is a question for the maintainer, not settled by this triage. |
| 1 | S2 | shared-owner timings pooled across tasks | Valid | A table gives each task's start-up and exit medians for 4 and 8 tasks, and the pooled figures are labelled. |
| 1 | R1 | shared owner and own stores not shown on equal terms | Valid | The text says what a send does not promise, sets whole-run and send times beside measurement 2's, explains exit against close, and gives the threads and the mixed file. |
| 1 | R2 | "not the parent's limit" says more than the data | Valid in part | The sentence is replaced by "the rate reached here, not a measured limit of the parent", with the cause not recorded, and the table says the parent parses nothing. |
| 1 | R3 | import time depends on the rows already parsed | Valid in part | The pattern is stated in measurement 1, the shared-owner section and above the final table, with the cause not recorded. |
| 1 | R4 | limits of the slow-parent and killed-parent runs | Valid in part | The three limits are stated, and the text and table give the 95,000 rows never sent and the single run with one task. |
| 1 | R5 | the table's open time without its scope | Valid in part | The table says what the open covers and gives the full-read time, and the text adds the reader's error. |
| 1 | R6 | no atomic commit at `power`, and slow Linux opens | Valid in part | Both are stated, the first with its effect in a power cut marked Inferred and untested, the second with its cause not recorded. |
| 1 | R7 | what the second-opener test shows | Valid in part | Both limits are stated in measurement 2 and in the final table. |
| 1 | R8 | socket mode not read back, and no controls at the kill rerun | Valid in part | Both are now in the departures. |

### Gates

- Baseline: `just check` on an untouched worktree with the same files as `1254dd1` (`954d1e8`) ended "All checks passed and the worktree is unchanged."
- With every change in place and before the commit, `just check` ended "All checks passed and the worktree is unchanged."
