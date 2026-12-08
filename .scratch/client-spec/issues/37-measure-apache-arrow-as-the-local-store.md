# 37: Measure Apache Arrow as the local store

**Status:** handed back on 2026-12-08 (UTC): measured on both platforms, findings in the research file, reviewed by Neon and Astra, recommending nothing; pushed and opened as a pull request at the maintainer's request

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

- [x] All six shared measurements and the ones above have results on both platforms. If one cannot be had, the maintainer agreed to leave it out, and their answer is recorded
- [x] Every result names its versions, settings, machine and commands, and the controls are recorded beside the timings
- [x] The research file ends with the shared table and recommends nothing
- [x] No spike code, dependency or lockfile change is committed, the worktree is kept for ticket 39, and the timing lock is removed
- [x] Neon and Astra both reviewed, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [x] `just check` ends green, and `git status --short` is empty

## Hand-back

- **Findings:** `research/37-apache-arrow-as-the-local-store.md`. Every measurement has results on both platforms, with the power-loss limit below.
- **How it ran.** Asked where the timings should come from, the maintainer chose "Build in cloud, time on Mac (Recommended)" on 2026-12-07. Remote Antigravity sessions wrote the measurement code: Claude Opus 5.5 (high) began it, and after its quota ran out the maintainer asked to "Switch to google gemini models", so Gemini 4 Neon (xhigh) finished it. Claude Opus 5.5 on the Mac read the code, changed it as the research file lists, and ran every official timing there under the timing lock.
- **Network.** The maintainer authorised it for the remote sessions, and for this Mac for tickets 34 to 38, on 2026-12-07. The remote machines pushed nothing: their GitHub access refused it.
- An untimed replay of the long-lived process's file rotation was run after the review; the research file says what it shows.
- **A limit the maintainer accepted.** Asked on 2026-12-08 (UTC): "Do you accept a limit on the power-loss results in tickets 34 to 37?" Answer: "Accept the limit (Recommended)". Its preview: "The maintainer accepted this limit on 2026-12-08 (UTC): the power-loss runs give the cost of synced commits. They do not show that a new store in a new directory survives power loss, or that a sync inside Docker reaches the drive."
- **Kept for ticket 39:** the worktree `~/.supacode/repos/transect/ticket/37-measure-apache-arrow-as-the-local-store`, with the code, the raw output and the review files under its `ai_tmp/`. The runner scripts and logs are in `~/projects/biscuitbin/transect/ai_tmp/client-spec/`, and the Linux stores and toolchain in Docker volumes `t35-work`, `t36-work`, `t37-work` and `transect-34-work`. The research file gives each command.
- **Timing lock:** removed.

### Review

One key moment, before hand-back, while the code existed. Sources lens (S): Codex 0.174.0 with `gpt-6-astra`, high effort, read-only sandbox. Reasoning lens (R): `agy` 1.5.25 with `gemini-4-neon-high`, fenced in default mode with writes denied; its model evidence is the flag. The ticket names both. Each ran on a copy outside the worktree, and the copies were unchanged afterwards. Neon's model also wrote part of the measurement code; the review ran in a fresh session. A separate Claude Opus 5.5 subagent triaged the findings and applied the fixes. They changed wording and stated limits, so there was no second round.

| Round | Finding | About | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| 1 | S1 | `power` needs a durable directory | Valid in part | Stated at the `power` definition and above the final table. No data loss was observed. |
| 1 | S2 | the long-lived store is never read back | Valid | The count's column renamed, the gap stated in measurement 3, departure 9 and the rove paragraph. Times, memory and sizes are unaffected. |
| 1 | R1 | "memory on macOS did not grow" | Valid | Text and table. |
| 1 | R2 | "disk stopped growing by 60 s" | Valid | Text and table now speak of samples. The size at 70,000 rows is given in the text as calculated: 7/6 of the six files left. |
| 1 | R3 | rotated files not verified | Valid | Same as S2, same fix. |
| 1 | R4 | import time in the 100,000-row, 1,000-to-a-commit cases | Valid in part | Pattern stated, cause "not recorded". |
| 1 | R5 | Linux `power` figures unqualified in the table | Valid in part | Both added. |
| 1 | R6 | Feather at `kill`, and the part-written tail | Valid in part | A cross-reference, a "What a reader must do" bullet, and a "not tested" note. |
| 1 | R7 | build cost includes `zstd` | Valid | Text and table. |
| 1 | R8 | only positions are checked | Valid | Stated in measurement 1, "Also 2" and departure 9. |
| 1 | R9 | limits of the 1, 4 and 8-task runs | Valid | Limits and ranges added; the cause of the macOS rise was not recorded. |

### Gates

- Baseline: `just check` on an untouched worktree with the same files as `1254dd1` (`954d1e8`) ended "All checks passed and the worktree is unchanged."
- With every change in place and before the commit, `just check` ended "All checks passed and the worktree is unchanged."
