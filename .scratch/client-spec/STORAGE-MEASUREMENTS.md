# How the storage candidates are measured

Tickets 34 to 37 each measure one candidate for the client's local store, in parallel. They all follow this page, so that ticket 39 can compare the results. It measures candidates and designs nothing.

**The rule for the code:** "Tickets 34 to 37 may build and run throwaway measurement code under `ai_tmp/`, outside the Cargo workspace, with its own dependencies and commands. The code is never committed and is not a design. Only its findings are kept, in each ticket's research file." Each crate needs an empty `[workspace]` table of its own, or Cargo will look for the repository's. Keep the worktree and its `ai_tmp/` until ticket 39 is handed back, so that a measurement can be run again.

**Permissions:** the maintainer authorises network access in each session, for crates, wheels, the container image and reading the rove pull request. Without it, stop and report.

## Start from rove's comparison

The maintainer asked for this work to draw on https://github.com/BiscuitBin/rove/pull/12, read on 2026-12-07 at `7a848c9d58edd46bdb763fed047106df6ba012e7`. Read `prototypes/duckdb-vs-sqlite/README.md`, the "Insert throughput", "Verdict" and "Caveats" sections of `RESULTS.md`, and `bench_inserts.py`. Adapt its code where that saves work.

**Take its method:** one fresh child process per measurement, which prints one JSON line with its time, its peak memory and the store's size; sizes before and after compaction, with logs and journals counted; settings read back from the store, not assumed; and a check that every row written is there.

**What it found:** written one row at a time, DuckDB took 1,000 to 1,200 rows a second at 0.5 GB of memory or more, and lost its advantage on disk. SQLite in WAL mode took about 6,000, under 180 MiB.

**Why that does not settle this choice:** its rows were web pages of 34 KB and more, and ours are small. It wrote from Python, and fed DuckDB through `executemany`, not its bulk paths. Most cells ran once. It did not test several writers, start-up and exit costs, or a killed process. Arrow files and plain JSON Lines were not among its candidates.

## The workload

From the maintainer's answers (`CONTEXT.md`, "The pre-MVP tickets"): up to 8 tasks at once, tasks from under a second to minutes, and 100,000 rows or more from one task.

- **Rows.** One time series table. Each row has a position (integer), an observed time (microseconds), a tenant (one of 5), a task id, an event name (one of 20), a duration (float), a success flag, a message of 80 to 120 characters, and a JSON value that is absent in half the rows. Make them from a fixed seed, 42, before the timer starts.
- **Path.** A Python 3.11 process calls a small PyO3 `abi3` module, release build, which writes through the candidate's fastest documented bulk path in Rust. Every candidate is measured this way.
- **Commits.** 1,000 rows to a commit. Also run 1 and 10,000 to a commit for the 100,000-row case.
- **Durability.** Two levels, each reported: a commit survives the process being killed, and a commit also survives power loss. On macOS the second needs `F_FULLFSYNC`; a plain `fsync` does not flush the drive's cache. Say which settings give each level.
- **Compression.** The default, and once with the candidate's own compression turned on, if it has one.

## What every ticket measures

1. **A short task.** A fresh process opens a new store, writes 1, 1,000 and 100,000 rows, and closes. Report the time to open, write and close apart, with the median and 95th percentile of 30 runs; peak memory; threads; and bytes left on disk.
2. **Several tasks.** The 100,000-row task, 1, 4 and 8 at once, each with its own store. Then two processes on one store: record exactly what the second one sees.
3. **A long-lived process.** 1,000 rows a second for five minutes, while the oldest rows are removed to keep about 60,000. Report whether the files and memory stop growing, and the longest pause in a write. Where a candidate cannot delete rows, start a new file every 10,000 rows and remove whole files, and say so.
4. **A killed task.** `SIGKILL` a writing task 20 times at random moments, at each durability level. Another process opens what is left. Report whether it opens, whether every row of a finished commit is there, and how long it takes.
5. **Reading for a push.** Another process reads a finished 100,000-row store in position order, 1,000 rows at a time. Report the time and peak memory.
6. **Build cost.** Clean build time, wheel size, and the crates added. Compare the build time with the 45-minute limit in `release-pypi.yml`. From documentation, name any of decision 0007's six targets that looks difficult.

## Keeping the results comparable

- Use the maintainer's Mac for arm64 macOS. Use the official `python:3.11-bookworm` image for Linux, and record its digest: natively on arm64 for timings, and emulated on x86_64 only for what works and what fails.
- **Only one ticket takes timings at a time.** Create the directory `/tmp/transect-storage-timing.lock` before a timed run and remove it afterwards. If it exists, do other work and try again. Remove a lock you did not create only if the maintainer says so.
- Beside each set of timings, record two controls: the same process with no store, and 100,000 rows written as raw bytes to a plain file, 1,000 to a write, with no sync.
- Change a setting from its default only to reach a durability level, or to cap memory or threads. Report both results when you do.

## The research file

For each measurement: exact versions, settings and commands; the results; and what they do not show. List anything missing under "Not measured", with the reason. End with one table that has a row for each measurement above, in this order. Recommend nothing: ticket 39 compares.
