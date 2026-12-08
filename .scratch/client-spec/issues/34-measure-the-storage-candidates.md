# 34: Measure the storage candidates

**Status:** ready-for-agent

**Blocked by:** none. It can run alongside ticket 36.

**External precondition:** The maintainer authorises network access in the session that picks this up, for Rust crates, Python wheels and container images. Without it, stop and report. Linux results need a Linux machine or a running Docker.

**Recommended agent:** Claude Code, Opus 5.5 (`claude-opus-5-5`), high effort.

**What to build:** Measured facts that ticket 35 needs to choose the process layout and the storage engine, and that the research could not settle by reading. This ticket delivers findings in a research file. It recommends no engine and no layout, answers no open question, and does not edit the specification.

**Questions it owns:** none. It informs open questions 1, 6, 8 and 26, and the storage engine, all owned by ticket 35.

**The spike's rule,** as the maintainer approved it on 2026-12-07: "Ticket 34 may build and run throwaway measurement code under `ai_tmp/`, outside the Cargo workspace, with its own dependencies and commands. The code is never committed and is not a design. Only its findings are kept, in the ticket's research file." A crate there needs an empty `[workspace]` table of its own, or Cargo will look for the repository's.

**Read first:**

- `CONTEXT.md`, "The pre-MVP tickets".
- `research/27-a-bundled-duckdb-isolated-from-the-hosts.md`: sections 2.1, 3, 4.1 and 5, and "Follow-ups". The measurements below take what the first application needs from follow-ups 1, 2, 5, 8, 13 and 19, and leave the rest.
- `research/17-platform-facts.md`: P10, P11 and the table "DuckDB, fork and a pull".

**Candidates.** Three, and no more without asking the maintainer: DuckDB, bundled into the extension module; SQLite, bundled; and a plain append-only file of framed batches, as the floor that the other two are compared with.

**What to measure:**

1. **Two DuckDBs in one process.** A minimal PyO3 `abi3` module with DuckDB linked in, loaded beside the `duckdb` wheel at a different version, in both import orders. Each copy opens its own file, writes, reads, and raises and catches an error. Record which version served each call: a successful import alone proves nothing. Record memory and thread counts, with default and with limited settings.
2. **A short task.** A fresh Python process imports the module, opens a new location, creates a few tables, writes 1, 1,000 and 100,000 rows, and closes cleanly. Report start-up and exit times apart, with the median and 95th percentile of at least 30 runs, against the same process without a store. Also report peak memory and bytes left on disk.
3. **Several processes.** One, 8 and 32 such tasks at once, each with its own location. Then two processes on one location: record exactly what the second one sees.
4. **One shared owner.** The same tasks send their rows to the parent over a local socket, and only the parent stores them. Report the task's start-up and exit times, the parent's throughput, and what a write in the task does when the parent is slow or gone.
5. **A killed task.** `SIGKILL` a writing task before, during and after a commit. Another process then opens what is left. Record whether it opens, which committed rows are there, and how long it takes.
6. **Leftovers and space.** Another process reads a finished task's store and deletes its rows. Record whether the files shrink, and what makes them shrink. Where the engine has a log beside its main file, count both.
7. **Build cost.** Clean build time and wheel size for each engine, against the 45-minute limit in `release-pypi.yml`.

**Platforms:** the two gated ones in decision 0007, arm64 macOS and x86_64 glibc Linux. An x86_64 container on Apple silicon is emulated: use it for what works and what fails, and take timings from a native container, labelled as such.

**Research file:** `research/34-measure-the-storage-candidates.md`. For each measurement: the question, the exact versions, machine and commands, the result, and what it does not show. Anything not measured is listed as "Not measured", with the reason. It ends with one table of engine by layout that holds results and no verdict.

**Out of scope:** choosing anything; musl, x86_64 macOS, free-threaded Python and Rust hosts; query speed; compression; tuning an engine beyond making the comparison fair; product code.

**Adversarial review:** Follow `REVIEW.md` at one key moment, before hand-back, while the code still exists. Request both reviews: the sources lens from Codex with Astra (`gpt-6-astra`, high effort), and the reasoning lens from Antigravity (`agy`) with Neon (`gemini-4-neon-high`), fenced. Give them the research file, the spike's code and its raw output. Questions to put to them:

1. Does the raw output support every number and every "works" or "fails"?
2. Does any measurement compare unlike things, such as a store that syncs to disk with one that does not?
3. Does the two-DuckDB test show which copy served each call?
4. What would ticket 35 still have to guess about start-up, exit, a kill, leftovers or space?
5. Does any sentence recommend an engine or a layout?

**Acceptance criteria:**

- [ ] Each of the seven measurements has a result on both platforms, or a "Not measured" entry with its reason
- [ ] Every result names its versions, machine and commands, well enough to repeat it
- [ ] Durability settings are stated for each engine, and timings are compared only at like settings
- [ ] The research file recommends nothing, and no open question or specification text changes
- [ ] No spike code, dependency or lockfile change is committed
- [ ] Neon and Astra both reviewed, separate subagents triaged, and the hand-back lists every finding with its verdict, resolution and model
- [ ] `just check` ends green, and `git status --short` is empty
