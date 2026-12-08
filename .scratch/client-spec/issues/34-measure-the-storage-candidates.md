# 34: Measure the storage candidates

**Status:** ready-for-agent

**Blocked by:** none. It can run alongside ticket 36.

**External precondition:** The maintainer authorises network access in the session that picks this up, for Rust crates, Python wheels and container images. Without it, stop and report. Linux results need a Linux machine or a running Docker.

**Recommended agent:** Claude Code, Opus 5.5 (`claude-opus-5-5`), high effort. It needs `AskUserQuestion` for the four facts below.

**What to build:** Measured facts that ticket 35 needs to choose the process layout and the storage engine, and that the research could not settle by reading. This ticket delivers findings in a research file. It recommends no engine and no layout, answers no open question, and does not edit the specification.

**Questions it owns:** none. It informs open questions 1, 6, 8 and 26, and the storage engine, all owned by ticket 35.

**The spike's rule,** as the maintainer approved it on 2026-12-07: "Ticket 34 may build and run throwaway measurement code under `ai_tmp/`, outside the Cargo workspace, with its own dependencies and commands. The code is never committed and is not a design. Only its findings are kept, in the ticket's research file." A crate there needs an empty `[workspace]` table of its own, or Cargo will look for the repository's.

**Read first:**

- `CONTEXT.md`, "The pre-MVP tickets".
- `research/27-a-bundled-duckdb-isolated-from-the-hosts.md`: sections 2.1, 3, 4.1 and 5, and "Follow-ups". The measurements below take what the first application needs from follow-ups 1, 2, 5, 8, 13 and 19, and leave the rest.
- `research/17-platform-facts.md`: P10, P11 and the table "DuckDB, fork and a pull".

**Candidates.** Three, and no more without asking the maintainer: DuckDB, bundled into the extension module; SQLite, bundled; and a plain append-only file of framed batches, as the floor that the other two are compared with.

**Ask first.** Before building anything, put these facts about the first application to the maintainer with `AskUserQuestion`, and record the answers verbatim in the research file: how many tasks run at once, how long a task lasts, how many rows it writes, and whether the application uses DuckDB itself and at which version. Where an answer falls outside the sizes below, measure at that size as well. If the application uses DuckDB, measurement 1 includes its version. Ticket 35 carries these answers and does not ask again.

**What to measure:**

1. **Two DuckDBs in one process.** A minimal PyO3 `abi3` module with DuckDB linked in, loaded beside the `duckdb` wheel at a different version, in both import orders. Each copy opens its own file, writes, reads, and raises and catches an error. Record which version served each call: a successful import alone proves nothing. Record memory and thread counts, with default and with limited settings. Then load the bundled SQLite beside Python's own `sqlite3` module in the same way, and record which copy served each call.
2. **A short task.** A fresh Python process imports the module, opens a new location, creates a few tables, writes 1, 1,000 and 100,000 rows, and closes cleanly. Report start-up and exit times apart, with the median and 95th percentile of at least 30 runs, against the same process without a store. Also report peak memory and bytes left on disk.
3. **Several processes.** One, 8 and 32 such tasks at once, each with its own location. Then two processes on one location: record exactly what the second one sees.
4. **One shared owner.** The same tasks send their rows to the parent over a local socket, and only the parent stores them. Report the task's start-up and exit times, the parent's throughput, and what a write in the task does when the parent is slow or gone.
5. **A killed task.** `SIGKILL` a writing task before, during and after a commit. Another process then opens what is left. Record whether it opens, which committed rows are there, and how long it takes.
6. **Leftovers and space.** Another process reads a finished task's store and deletes its rows. Record whether the files shrink, and what makes them shrink. Where the engine has a log beside its main file, count both. Then delete rows from a store that is still being written, as the long-lived parent's is, and record whether its files stop growing.
7. **Build cost.** Clean build time and wheel size for each engine, against the 45-minute limit in `release-pypi.yml`.

**Platforms:** the two gated ones in decision 0007, arm64 macOS and x86_64 glibc Linux. An x86_64 container on Apple silicon is emulated: use it for what works and what fails, and take timings from a native arm64 Linux container, labelled as such: they are not x86_64 timings.

**Research file:** `research/34-measure-the-storage-candidates.md`. For each measurement: the question, the exact versions, machine and commands, the result, and what it does not show. Anything not measured is listed as "Not measured", with the reason. It ends with one table of engine by layout that holds results and no verdict.

**Out of scope:** choosing anything; musl, x86_64 macOS, free-threaded Python and Rust hosts; query speed; compression; tuning an engine beyond making the comparison fair; product code.

**Adversarial review:** Follow `REVIEW.md` at one key moment, before hand-back, while the code still exists. Request both reviews: the sources lens from Codex with Astra (`gpt-6-astra`, high effort), and the reasoning lens from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. Give them the research file, the spike's code and its raw output. Questions to put to them:

1. Does the raw output support every number and every "works" or "fails"?
2. Does any measurement compare unlike things, such as a store that syncs to disk with one that does not?
3. Does the two-DuckDB test show which copy served each call?
4. What would ticket 35 still have to guess about start-up, exit, a kill, leftovers or space?
5. Does any sentence recommend an engine or a layout?

**Acceptance criteria:**

- [ ] Each of the seven measurements has a result on both platforms, or a "Not measured" entry with its reason. Measurements 1 to 3 have a result on both: if one cannot be had, stop and ask the maintainer
- [ ] Every result names its versions, machine and commands, well enough to repeat it
- [ ] Durability settings are stated for each engine, and timings are compared only at like settings
- [ ] The research file recommends nothing, and no open question or specification text changes
- [ ] No spike code, dependency or lockfile change is committed
- [ ] Neon and Astra both reviewed, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [ ] `just check` ends green, and `git status --short` is empty

## Review of the drafts

This section covers tickets 34 to 39 as drafts, and the edits to `CONTEXT.md`, `REVIEW.md` and `AGENTS.md` that support them. It is not the review each ticket requests. It ran on 2026-12-07, one round, at `0cbe921`. The author was Claude Code on Opus 5.5 (`claude-opus-5-5`).

- **Conformance:** Codex with Astra (`gpt-6-astra`, high effort), read-only, session `01a2533c-e0b6-7692-86bc-528357b5c641`. Triaged by a Claude Code subagent on Sonnet 5.5.
- **Breakage:** `agy` with Neon (`gemini-4-neon-high`), from a copy outside the worktree with writes, shell commands and web search denied, conversation `bf6dab8b-d25b-4344-b6c6-1332b70b3e21`. The copy was unchanged afterwards. Triaged by a Claude Code subagent on Fable 5.2.

Both reviewers found that each of the 30 open questions has exactly one owner, and that no whole ticket is unnecessary. There was no second round, because each fix is a sentence or a bullet and the order of the tickets did not change. No reviewer has read the fixes. The full reviews and triages are under `ai_tmp/client-spec-review/34-39/`, which is not tracked.

| # | Finding | Verdict | Resolution |
| --- | --- | --- | --- |
| Astra 1, Neon 3 | Ticket 39 can finish while approval is pending | Valid in part | The box stays open until approval, and planning stays blocked until the merge |
| Neon 3 | Ticket 34 passes with everything "Not measured" | Valid | Measurements 1 to 3 need a result on both platforms, or the agent stops and asks |
| Astra 2, Neon 6 | Open question 32 has no behaviour to accept | Valid (Neon's triage); valid in part (Astra's) | Ticket 36 decides it |
| Neon 6 | Open question 35 is accepted too early, and contradicts the sketch | Valid on timing; invalid on the contradiction | Ticket 35 owns it, after how a task gets its location |
| Astra 3, Neon 10 | A key path would pull in ticket 37's questions and downstream design | Valid; valid in part | Limited to items 1 to 5 of research 30's list |
| Neon 10 | Ticket 36 needs two key moments | Invalid: tickets 20 and 26 ran one | None |
| Astra 4 | "The host keeps each key to one process" is an inference | Valid in part | Replaced with what the maintainer said |
| Astra 5 | Reusing research conflicts with `AGENTS.md` and the handbook | Invalid: these tickets cite files already checked | None |
| Neon 1 | Ticket 34 measures before the application's facts are known | Valid | Ticket 34 asks four facts first |
| Neon 1 | Open questions 16, 21 and 30 should follow ticket 35 | Invalid for 16 and 30; valid in part for 21 | Question 21 is put with a measure that needs no engine, and ticket 35 checks ticket 36's answers |
| Neon 2 | Tickets 35 and 37 overlap on pushes at shutdown and of leftovers | Valid in part | Ticket 35 says which process may push; ticket 37 writes the push rules |
| Neon 4 | Ticket 39's review timing, stale facts and missing pages | Valid in part | Changes at approval are reviewed; true statements stay; decision 0007 is added |
| Neon 4 | `AGENTS.md` does not permit ticket 39's other edits | Invalid | None |
| Neon 5 | "Python hosts only" conflicts with decision 0003 | Valid in part: no conflict | Ticket 36 says what the choice means |
| Neon 5 | How the Rust core reaches Python's logging is undecided | Out of scope: build detail | None |
| Neon 7 | Undecided: what a stored row survives, unreadable leftovers, a killed run's last position, how a write names its table, how the host names the receiver | Valid or valid in part | Added to tickets 35, 36 and 37 |
| Neon 7 | Undecided: what is persisted, counting of removed leftovers, the rest of the Python surface, where settings live | Out of scope or invalid: private, already asked, or build detail | None |
| Neon 8 | Gaps in what ticket 34 measures | Valid or valid in part for three; invalid or out of scope for the rest | Added SQLite beside Python's `sqlite3`, deletion in a live store, and the container's architecture |
| Neon 9 | Ticket 37 has a dead end and a narrow criterion | Valid in part | Both reworded |
| Neon 11 | Ticket 38's trace assumes one layout and omits a killed parent | Valid in part; valid | Both fixed, and the register's Product entries are left to ticket 39 |
| Neon 12 | What happens if a reviewer cannot run; "two exceptions" names different tickets | Valid | The usual fallback applies and the box stays unticked; heading changed |
| Neon 12 | Ticket 38's reading list, and preconditions on tickets 35 to 39 | Invalid | None |
| Neon B | Drop the two-DuckDB test, the build-time limit, three accepted questions and ticket 38's full table | Out of scope or invalid: the maintainer asked for the test and the full check | None |
