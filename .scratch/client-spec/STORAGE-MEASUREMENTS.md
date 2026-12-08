# How the storage candidates are measured

Tickets 34 to 37 each measure one candidate for the client's local store, in parallel. They all follow this page, so that ticket 39 can compare the results. It measures candidates and designs nothing.

**The rule for the code:** "Tickets 34 to 37 may build and run throwaway measurement code under `ai_tmp/`, outside the Cargo workspace, with its own dependencies and commands. The code is never committed and is not a design. Only its findings are kept, in each ticket's research file." Each crate needs an empty `[workspace]` table of its own, or Cargo will look for the repository's. Keep the worktree and its `ai_tmp/` until ticket 39 is handed back, so that its own ticket can run a measurement again. Give the worktree's path and each command in the hand-back.

**Permissions:** the maintainer authorises network access in each session, for crates, wheels, the container image and reading the rove pull request. Without it, stop and report.

## Start from rove's comparison

The maintainer asked for this work to draw on https://github.com/BiscuitBin/rove/pull/12, read on 2026-12-07 at `7a848c9d58edd46bdb763fed047106df6ba012e7`. Read `prototypes/duckdb-vs-sqlite/README.md`, the "Insert throughput", "Verdict" and "Caveats" sections of `RESULTS.md`, and `bench_inserts.py`. Adapt its code where that saves work.

**Take its method:** one fresh child process per measurement, which prints one JSON line with its time, its peak memory and the store's size; sizes before and after compaction, with logs and journals counted; settings read back from the store, not assumed; and a check that every row written is there.

**What it found:** written one row at a time, DuckDB took 1,000 to 1,200 rows a second at 0.5 GB of memory or more, and lost its advantage on disk. SQLite in WAL mode took about 6,000, under 180 MiB.

**Why that does not settle this choice:** its rows were web pages of 34 KB and more, and ours are small. It wrote from Python, and fed DuckDB through `executemany`, not its bulk paths. Most cells ran once. It did not test several writers, start-up and exit costs, or a killed process. Arrow files and plain JSON Lines were not among its candidates.

## The workload

From the maintainer's answers (`CONTEXT.md`, "The pre-MVP tickets"): up to 8 tasks at once, tasks from under a second to minutes, and 100,000 rows or more from one task.

- **Rows.** One time series table: a position (integer), an observed time (microseconds), a tenant (one of 5), a task id, an event name (one of 20), a duration (float), a success flag, a message of 80 to 120 characters, and JSON text that is null in about half the rows. The script below writes them as JSON Lines, one array per row. For 100,000 rows of `task-1` it writes 19,992,868 bytes with SHA-256 `4d878d843fe00e70676c8a8be78162de18b9626df37cc2b1111722a9fdc1df20`: check that before any timing, and record it. Smaller cases use that file's first rows. The long-lived process uses 300,000 rows of `task-1`: 60,183,677 bytes, SHA-256 `24e53cdc388590f639a4ec7658facbb3261a0cb7d637adebce8e8dfc0357e2fd`.
- **Path.** A Python 3.11 process calls a small PyO3 `abi3` module, release build, which writes through the candidate's fastest documented bulk path in Rust. Before the timer starts, Python parses the rows into tuples. It passes each commit as one list, and the module turns every field into a Rust value: no candidate copies the fixture's bytes.
- **Commits.** 1,000 rows to a commit. Only measurement 1 adds other sizes.
- **Durability.** Two levels: a commit survives the process being killed, and a commit also survives power loss. On macOS the second needs `F_FULLFSYNC`; a plain `fsync` does not flush the drive's cache. Say which settings give each level. Only measurement 1 runs at both, and the rest at the first: a kill cannot test power loss.
- **Compression.** The default. Only measurements 1 and 5 add the extra case, where the candidate's ticket names one.

**The row script** is the workload's definition, not client code. Run it unchanged with Python 3.11: `python rows.py ROWS TASK_ID OUT`.

```python
"""Row fixture for the storage measurements: python rows.py ROWS TASK_ID OUT."""
import json
import random
import sys

WORDS = (
    "fetched parsed stored retried skipped queued merged closed opened failed timeout "
    "batch record page shard worker upstream cache index lease token after before "
    "while from into with without status reason attempt bytes rows offset cursor "
    "connection reset refused slow partial complete invalid missing duplicate "
    "schedule window limit budget header payload retry backoff checkpoint"
).split()
rows, task_id, out = int(sys.argv[1]), sys.argv[2], sys.argv[3]
r = random.Random(42).random
observed = 1_700_000_000_000_000
with open(out, "w", encoding="ascii", newline="\n") as f:
    for position in range(1, rows + 1):
        observed += int(r() * 2000)
        length, message = 80 + int(r() * 41), ""
        while len(message) < length:
            word = WORDS[int(r() * len(WORDS))]
            message += (word if r() < 0.7 else f"{word}={int(r() * 1e6):x}") + " "
        payload = {"attempt": int(r() * 5), "bytes": int(r() * 1e7), "ok": r() < 0.9}
        row = [position, observed, f"tenant-{int(r() * 5)}", task_id,
               f"event-{int(r() * 20):02d}", round(r() * r() * 60, 6), r() < 0.95,
               message[: length - 1] + ".",
               json.dumps(payload, separators=(",", ":")) if r() < 0.5 else None]
        f.write(json.dumps(row, separators=(",", ":")) + "\n")
```

## What every ticket measures

1. **A short task.** A fresh process imports the module, opens a new store, writes, closes and exits. Report the import, the open (which creates the table), the write and the close apart; the whole process as its parent times it; peak memory; the most threads while the store is open; and bytes left on disk, in every file. Run 1, 1,000 and 100,000 rows at both levels, 30 runs each. Then, 5 runs each: 1,000 rows at 1 to a commit, at both levels; 100,000 rows at 10,000 to a commit, at both levels; and 100,000 rows with the extra compression case, at the first level.
2. **Several tasks.** The 100,000-row task, 1, 4 and 8 at once, each with its own store and its own id from `task-1` to `task-8`, 3 runs each: report first start to last exit. Then, once, while one process writes to a store, a second opens it by the candidate's own means, with no lock file added: first to write, then only to read. Record exactly what each attempt gets.
3. **A long-lived process.** Once: one commit a second for five minutes. Each time 70,000 rows are stored, remove the oldest 10,000. Where a candidate cannot delete rows, start a new file every 10,000 rows and remove the oldest file, and say so. Every 30 seconds record memory and bytes on disk. Report whether each stops growing, and the median and longest commit, removals included.
4. **A killed task.** 20 kills. The 100,000-row task tells its parent each commit's last position as it finishes, unbuffered. The parent sends `SIGKILL` at a random moment after the first, within measurement 1's median write time, and runs again a task that finished first. Another process opens what is left. Report how many open, how many hold every row up to the last position told, and the longest time to open.
5. **Reading for a push.** Another process reads a finished 100,000-row store in position order, 1,000 rows at a time, into Rust values, and checks the count and the sum of positions. 5 runs, and 5 with the extra compression case. Report the time and peak memory.
6. **Build cost.** Once on each platform: clean build time, wheel size, and the crates added. Compare the build time with the 45-minute limit in `release-pypi.yml`. From documentation, name any of decision 0007's six targets that looks difficult.

Unless the ticket says otherwise, its own extra measurements use this workload at the first level, and repeat the short task only with 100,000 rows, 5 runs. Stop a case that runs past ten minutes, and report the rate it reached.

## Keeping the results comparable

- **Two platforms.** arm64 macOS on the maintainer's Mac, and arm64 Linux in the official `python:3.11-bookworm` image on that Mac, not emulated and with no limit set. Record the image's digest and the container's CPUs and memory, and install the Rust version that `rust-toolchain.toml` names. x86_64 Linux goes under "Not measured".
- **Only one ticket measures or builds at a time.** The lock is the directory `/tmp/transect-storage-timing.lock` on the Mac itself, never inside a container. Create it with `mkdir` before a measurement or a release build, with the ticket's number and the time in a file named `owner` inside, and remove it when that one ends. While another ticket holds it, run no build, container or measurement. Remove another ticket's lock only if the maintainer says so, quoting its `owner`.
- **Controls.** With each set of timings, run two controls 30 times each, in Python's standard library only, so that every ticket's are the same. One parses the 100,000-row fixture into tuples and exits. The other also writes the fixture's lines to a new file, 1,000 to a write, with no sync. Report each one's whole-process time and peak memory.
- **Units.** Report medians, and the 95th percentile too where there are 30 runs, in milliseconds and MiB. Peak memory is `ru_maxrss`: bytes on macOS, kilobytes on Linux.
- Change a setting from its default only to reach a durability level, or to cap memory or threads. Report both results when you do.

## The research file

For each measurement: exact versions, settings and commands; the results; and what they do not show. List anything missing under "Not measured", with the reason. End with one table: a row for each measurement above, in this order, then the controls, and a column each for macOS and Linux, holding every figure the measurement says to report. Recommend nothing: ticket 39 compares.
