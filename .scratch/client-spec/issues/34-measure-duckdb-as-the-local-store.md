# 34: Measure DuckDB as the local store

**Status:** handed back on 2026-12-08 (UTC): measured on both platforms, findings in the research file, reviewed by Neon and Astra, recommending nothing; pushed and opened as a pull request at the maintainer's request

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

- [x] All six shared measurements and the ones above have results on both platforms. If one cannot be had, the maintainer agreed to leave it out, and their answer is recorded
- [x] Every result names its versions, settings, machine and commands, and the controls are recorded beside the timings
- [x] The research file ends with the shared table and recommends nothing
- [x] No spike code, dependency or lockfile change is committed, the worktree is kept for ticket 39, and the timing lock is removed
- [x] Neon and Astra both reviewed, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [x] `just check` ends green, and `git status --short` is empty

## Hand-back

- **Findings:** `research/34-duckdb-as-the-local-store.md`. Every measurement has results on both platforms, with the power-loss limit below.
- **How it ran.** Asked where the timings should come from, the maintainer chose "Build in cloud, time on Mac (Recommended)" on 2026-12-07. Remote Antigravity sessions wrote the measurement code: Claude Opus 5.5 (high) began it, and after its quota ran out the maintainer asked to "Switch to google gemini models", so Gemini 4 Neon (xhigh) finished it. Claude Opus 5.5 on the Mac read the code, changed it as the research file lists, and ran every official timing there under the timing lock.
- **Network.** The maintainer authorised it for the remote sessions, and for this Mac for tickets 34 to 38, on 2026-12-07. The remote machines pushed nothing: their GitHub access refused it.
- The maintainer on the DuckDB version the application uses, 2026-12-07, verbatim: "duckdb 1.2.2 (the python package, via pypi)."
- **More runs after the review.** Finding S2 was right that the two extra measurements had 3 runs and not 5. Two more were run on each platform, and the figures use all five.
- **A limit the maintainer accepted.** Asked on 2026-12-08 (UTC): "Do you accept a limit on the power-loss results in tickets 34 to 37?" Answer: "Accept the limit (Recommended)". Its preview: "The maintainer accepted this limit on 2026-12-08 (UTC): the power-loss runs give the cost of synced commits. They do not show that a new store in a new directory survives power loss, or that a sync inside Docker reaches the drive."
- **Kept for ticket 39:** the worktree `~/.supacode/repos/transect/ticket/34-measure-duckdb-as-the-local-store`, with the code, the raw output and the review files under its `ai_tmp/`. The runner scripts and logs are in `~/projects/biscuitbin/transect/ai_tmp/client-spec/`, and the Linux stores and toolchain in Docker volumes `t35-work`, `t36-work`, `t37-work` and `transect-34-work`. The research file gives each command.
- **Timing lock:** removed.

### Review

One key moment, before hand-back, while the code existed. Sources lens (S): Codex 0.174.0 with `gpt-6-astra`, high effort, read-only sandbox. Reasoning lens (R): `agy` 1.5.25 with `gemini-4-neon-high`, fenced in default mode with writes denied; its model evidence is the flag. The ticket names both. Each ran on a copy outside the worktree, and the copies were unchanged afterwards. Neon's model also wrote part of the measurement code; the review ran in a fresh session. A separate Claude Opus 5.5 subagent triaged the findings and applied the fixes. They changed wording, stated limits and recomputed the two extra measurements from five runs. There was no second round: the new runs agree with the old on every "works" and "fails".

| Round | Finding | About | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| 1 | S1 | "survives power loss" says more than was shown | Valid | The level is now called the "power-loss level", defined as settings and not a result. The unsynced directories are a departure, a "Not measured" entry and a note above the final table. |
| 1 | S2 | three runs where the protocol asks for five | Valid | The two missing runs of each case were made on both platforms, and every two-DuckDB and log figure is recomputed from 5 runs. The text says those runs came later, with no controls beside them and the Mac in normal use. |
| 1 | S3 | kill times are scheduled, not observed | Valid | The row is now "Scheduled delay of the kill", and says that the moment it was sent was not recorded. |
| 1 | R1 | the final table drops the missing directory sync | Valid in part | The note above the final table now gives both limits, and the body says that the gap returns with each new log. |
| 1 | R2 | reading makes 101 queries on a table with no index | Valid in part | The body and the final table give the 101 queries, the missing index and the read-back time, and say that one streamed query was not measured. There was no rerun. |
| 1 | R3 | crates said to come only from `appender-arrow` | Valid in part | The Arrow share is given in measurement 6 and the final table, with the fact that dropping the feature would not remove it; the feature itself accounts for 4 crates. |
| 1 | R4 | no recorded `nm` output, and limits of the two-DuckDB memory figures | Valid in part | The `nm` output is kept in `nm-macos.txt` beside the triage, and the other two limits are stated in the section and the final table. |
| 1 | R5 | memory in the long run | Valid in part | MacOS memory is now "not settled", with the small rise given, and the Linux text and table give the rise between samples. |
| 1 | R6 | "largest peak" is a maximum, not a median | Valid | The figures stay, and the table row now says that they are the highest of any task in the 3 runs, not medians. |
| 1 | R7 | limits of the capped runs, the write path and run 0 | Valid in part | The limit, the new `Appender` for each commit and the untried lower `async_threads` are stated, and departure 2 gives how far run 0 moves the figures. |
| 1 | R8 | average CPUs busy during the build | Valid | The text now says 3.9 and 13.9, and how they are calculated. |

### Gates

- Baseline: `just check` on an untouched worktree with the same files as `1254dd1` (`954d1e8`) ended "All checks passed and the worktree is unchanged."
- With every change in place and before the commit, `just check` ended "All checks passed and the worktree is unchanged."
