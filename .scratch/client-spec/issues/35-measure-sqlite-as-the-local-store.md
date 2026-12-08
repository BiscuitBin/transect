# 35: Measure SQLite as the local store

**Status:** handed back on 2026-12-08 (UTC): measured on both platforms, findings in the research file, reviewed by Neon and Astra, recommending nothing; pushed and opened as a pull request at the maintainer's request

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

- [x] All six shared measurements and the ones above have results on both platforms. If one cannot be had, the maintainer agreed to leave it out, and their answer is recorded
- [x] Every result names its versions, settings, machine and commands, and the controls are recorded beside the timings
- [x] The research file ends with the shared table and recommends nothing
- [x] No spike code, dependency or lockfile change is committed, the worktree is kept for ticket 39, and the timing lock is removed
- [x] Neon and Astra both reviewed, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [x] `just check` ends green, and `git status --short` is empty

## Hand-back

- **Findings:** `research/35-sqlite-as-the-local-store.md`. Every measurement has results on both platforms, with the power-loss limit below.
- **How it ran.** Asked where the timings should come from, the maintainer chose "Build in cloud, time on Mac (Recommended)" on 2026-12-07. Remote Antigravity sessions wrote the measurement code: Claude Opus 5.5 (high) began it, and after its quota ran out the maintainer asked to "Switch to google gemini models", so Gemini 4 Neon (xhigh) finished it. Claude Opus 5.5 on the Mac read the code, changed it as the research file lists, and ran every official timing there under the timing lock.
- **Network.** The maintainer authorised it for the remote sessions, and for this Mac for tickets 34 to 38, on 2026-12-07. The remote machines pushed nothing: their GitHub access refused it.
- **A limit the maintainer accepted.** Asked on 2026-12-08 (UTC): "Do you accept a limit on the power-loss results in tickets 34 to 37?" Answer: "Accept the limit (Recommended)". Its preview: "The maintainer accepted this limit on 2026-12-08 (UTC): the power-loss runs give the cost of synced commits. They do not show that a new store in a new directory survives power loss, or that a sync inside Docker reaches the drive."
- **Kept for ticket 39:** the worktree `~/.supacode/repos/transect/ticket/35-measure-sqlite-as-the-local-store`, with the code, the raw output and the review files under its `ai_tmp/`. The runner scripts and logs are in `~/projects/biscuitbin/transect/ai_tmp/client-spec/`, and the Linux stores and toolchain in Docker volumes `t35-work`, `t36-work`, `t37-work` and `transect-34-work`. The research file gives each command.
- **Timing lock:** removed.

### Review

One key moment, before hand-back, while the code existed. Sources lens (S): Codex 0.174.0 with `gpt-6-astra`, high effort, read-only sandbox. Reasoning lens (R): `agy` 1.5.25 with `gemini-4-neon-high`, fenced in default mode with writes denied; its model evidence is the flag. The ticket names both. Each ran on a copy outside the worktree, and the copies were unchanged afterwards. Neon's model also wrote part of the measurement code; the review ran in a fresh session. A separate Claude Opus 5.5 subagent triaged the findings and applied the fixes. They changed wording and stated limits, so there was no second round.

| Round | Finding | About | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| 1 | S1 | "Second" column holds commit numbers | Valid | Column renamed "Commits done", the timing explained, and every phrase and table cell that used those seconds now names the commit. |
| 1 | S2 | "No process got an error" exceeds the record | Valid | The sentence and the final table now speak of the two commits, and say the close's errors were not recorded. The loss of row 202 stands. |
| 1 | R1 | same-store test and its table row | Valid in part | Row label and cells extended; the limit spelled out. |
| 1 | R2 | memory masked by parsing | Valid in part | The file says its memory use is not known. |
| 1 | R3 | Linux power-loss rows unqualified | Valid in part | Both added. |
| 1 | R4 | `checkpoint_fullfsync=0` and pragma order | Valid in part | All three stated. |
| 1 | R5 | swallowed `holder.close()` error | Valid | Same as S2, same fix. |
| 1 | R6 | build time against the 45-minute limit | Valid in part | Machine, scope and the runners named in `release-pypi.yml` stated; the stray mention removed. |
| 1 | R7 | incremental run sampled only after removals | Valid | Stated in the Space section and the final table. The "about 1.7 MiB" is the reviewer's estimate and was not adopted. |
| 1 | R8 | separate-file test lacks its limits | Valid | A "What it does not show" note. At triage, `nm -gU` on the installed macOS module, whose SHA-256 matches the one in the wheel (`4f6b2d4c...`), listed only `_PyInit_sqlite_spike`; the Symbols bullet now says so. The Linux module was not inspected, because that needs a container. |
| 1 | R9 | two mismatches | Valid | "about 4 to 8" removed. (b) Same as S1. |

### Gates

- Baseline: `just check` on an untouched worktree with the same files as `1254dd1` (`954d1e8`) ended "All checks passed and the worktree is unchanged."
- With every change in place and before the commit, `just check` ended "All checks passed and the worktree is unchanged."
