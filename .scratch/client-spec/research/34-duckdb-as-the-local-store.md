# Research: DuckDB as the local store

- **Ticket:** `.scratch/client-spec/issues/34-measure-duckdb-as-the-local-store.md`. This file holds measured facts about DuckDB as a local store, for ticket 39 to compare. It recommends and ranks nothing, answers no open question and edits no specification.
- **State of this file:** The full run finished on both platforms on 2026-12-08 (UTC). After the first review, two more runs of each ordinary two-DuckDB case and of the log case were added, to make five. macOS now has 337 raw records of runs and Linux 339, and all have status `ok`. Every figure comes from those runs, never from a smoke run. Both adversarial reviews have run, and the fixes from their first round are in this text. `just check` had not run when this was written.
- **Who wrote the measurement code:** Claude Opus 5.5 (high), then Gemini 4 Neon (xhigh), in remote Antigravity sessions. Claude Opus 5.5 then made two changes on the maintainer's Mac, before the official runs:
  - The short task reads DuckDB's settings back only in a case's first run (run 0), because that query costs time and memory inside the measured process.
  - The 95th percentile uses linear interpolation, as in the other tickets, not nearest rank.
- **Sources read:** 2026-12-07 and 2026-12-08 (UTC). Repository documents: `STORAGE-MEASUREMENTS.md`, `CONTEXT.md`, `REVIEW.md`, `research/17-platform-facts.md` (P10), `research/27-a-bundled-duckdb-isolated-from-the-hosts.md`, decision 0007, `release-pypi.yml` and `rust-toolchain.toml`. Also `BiscuitBin/rove` pull request 12 at `7a848c9d58edd46bdb763fed047106df6ba012e7`, and the source of `libduckdb-sys 1.20001.0` with its bundled DuckDB `v2.0.1`.
- **Authorisation:** On 2026-12-07 the maintainer authorised network access for downloading crates, wheels, container images and tools, and for reading GitHub.
- **The version the application uses:** the maintainer's answer, 2026-12-07, verbatim: "duckdb 1.2.2 (the python package, via pypi)."

## Method

### Versions and machine

| Component | Version |
| --- | --- |
| Bundled DuckDB | `v2.0.1` (`8d78114e90`), through `duckdb` and `libduckdb-sys` `=1.20001.0`, `default-features = false`, features `bundled` and `appender-arrow` |
| PyO3, maturin | `=0.30.1` with `abi3-py311`; `1.16.0` |
| Rust | `1.99.1` (`58cf8f9c3`), release build, `opt-level = 3`, `debug = false` |
| C++ compiler | macOS: Apple clang 17.0.0 (clang-1700.6.4.2). Linux: Debian c++ 12.2.0 |
| `duckdb` wheels beside it | `1.2.2` (`7c039464e4`), the application's; `1.5.6` (`069cc9f9b5`), which differs from both |
| Machine | `Mac17,9`, Apple M5 Pro, 18 CPUs, 64 GiB, on mains power |
| macOS | 26.4 (25E246), Darwin 25.4.0, APFS; CPython 3.11.18 from uv |
| Linux | `python:3.11-bookworm` at `sha256:44a0a52367a650db49c0a09d2ecf3abf3940061538a3ec6ae456ba251bd3b149`, arm64, in Docker's VM; Debian 12; kernel `6.12.76-linuxkit`; CPython 3.11.18 |
| Container | 18 CPUs; `MemTotal` 8,124,232 kB (7.75 GiB); no limit set (`cpu.max` is `max 100000`, `memory.max` is `max`) |
| Linux stores | on the named Docker volume `transect-34-work`, on `/dev/vda1`. The raw file records its type as `ext2/ext3`, the name `stat -f` gives the whole ext family, ext4 included |
| Wheels measured (SHA-256) | macOS `49046846619186bee9ff9a6481c20cfbe65520353bfacc656d5f461ffae6663f`; Linux `6ad5b1486d7d4fca79c542e3b2f6af14cb7dce1985a51bb9ae89925c3ef78570` |

**The machine was in normal use, not idle.** Other agent sessions and applications were open. The load was read once before each run, and not during or after it:

| Run | Start and end (UTC, 2026-12-08) | Load before it, over 1, 5 and 15 minutes |
| --- | --- | --- |
| macOS | 06:17:53 to 06:33:58 | 13.07, 16.92, 12.10 |
| Linux | 06:40:37 to 07:06:47 | 5.25, 9.37, 10.23 |

The macOS run started 49 seconds after a failed container build ended (see "Build cost"). Each run then built its own wheel first. The controls started 8 seconds after that build on macOS and 21 seconds after it on Linux. What this did to the first timings is not known.

**The added runs came later,** from 07:38:13 to 07:40:25 UTC on 2026-12-08, with the same wheels. They are runs 3 and 4 of each ordinary two-DuckDB case and of the log case. They had no controls beside them, the Mac was in normal use, and the load was not recorded.

### The module

- **Table.** `rows (position BIGINT, observed_us BIGINT, tenant VARCHAR, task_id VARCHAR, event VARCHAR, duration DOUBLE, success BOOLEAN, message VARCHAR, payload VARCHAR)`. It has no index or key. The time is stored as an integer and the JSON as text.
- **Write.** Python passes each commit as one list of tuples. The module turns every field into a Rust value, builds an Arrow `RecordBatch`, gives it to `Appender::append_record_batch` and calls `flush`, which commits. Each commit makes a new `Appender`, a new Arrow schema and new arrays, even with 1 row to a commit. So each text field is copied twice before DuckDB has it: into a Rust string, then into the Arrow array. Keeping one `Appender` open was not tried. A case added for comparison uses `Appender::append_row`, only with 100,000 rows at 1,000 to a commit.
- **Read.** `SELECT ... WHERE position > ? ORDER BY position LIMIT 1000`, repeated, into Rust values.

### Fixtures, processes and checks

- **Fixtures.** `rows.py` is the protocol's script unchanged. The driver checked both fixtures before any timing, and the raw files record that they match on both platforms: 19,992,868 bytes, SHA-256 `4d878d843fe00e70676c8a8be78162de18b9626df37cc2b1111722a9fdc1df20`; and 60,183,677 bytes, SHA-256 `24e53cdc388590f639a4ec7658facbb3261a0cb7d637adebce8e8dfc0357e2fd`.
- **Processes.** Each run is a fresh child process. Its parent times it and reads its peak memory with `wait4`. The child parses its rows into tuples before any timer starts.
- **Threads.** The parent counts the child's threads every 5 ms in the short task, every 20 ms with several tasks and every 100 ms in the long run. The child also counts its own after opening and after writing.
- **What the checks of stored rows cover.** Only positions, except in measurement 5.
  - Measurements 1 and 2: another process opens each store read-only and checks the count, the distinct count and the sum of positions.
  - Measurement 3: the writer itself checks the count and sum before it closes. No other process read the store, which was then deleted.
  - Measurement 4: another process checks the count and sum up to the last position told.
  - Measurement 5: the count and sum, in every run. The bytes of text read (14,156,621) also equal the fixture's. No field was compared with the fixture one by one.

**Peak memory on Linux has a floor.** On Linux, exec carries the spawning process's peak into the child's `ru_maxrss`. This ticket did not use the small launcher that other tickets used. So the driver's own peak could have hidden a smaller child's. It did not hide any peak reported here:

- The driver's peak was not recorded, but it cannot be above the smallest peak of any child started later.
- That puts it at 29.5 MiB or less during the controls, measurement 1 and the timed part of measurement 2. The smallest peak of any run reported there is 43.9 MiB.
- After that it was 54.9 MiB or less, up to the build. The smallest peak of any run reported there is 89.0 MiB, in measurement 5.
- The added two-DuckDB runs had a driver of their own, whose peak has no such low bound. The samples those children took of themselves agree with their peaks to within about 2 MiB.

### Commands

Each run held the timing lock on the Mac, with `caffeinate -ims` around it. From the worktree's root:

```sh
# macOS; PY is uv's CPython 3.11.18
$PY ai_tmp/34/run.py setup
$PY ai_tmp/34/run.py all

# Linux, once with "setup", then once with "all"
G=sha256:44a0a52367a650db49c0a09d2ecf3abf3940061538a3ec6ae456ba251bd3b149
docker run --rm --platform linux/arm64 -v "$PWD/ai_tmp/34":/src \
  -v transect-34-work:/var/transect-34 -e CARGO_BUILD_JOBS=4 \
  -e TRANSECT_IMAGE=python:3.11-bookworm -e TRANSECT_IMAGE_DIGEST=$G \
  python:3.11-bookworm@$G bash /src/container.sh setup

# The figures, from the raw files
$PY ai_tmp/34/summarise.py --details
```

`run.py all` runs the controls, `short`, `several`, `long`, `kill`, `read`, `twoduck`, `log`, `synctrace` (Linux only) and `build`, in that order. For the added runs, the run counts in `run.py` were changed from 3 to 5, and `run.py twoduck` and `run.py log` were run in the same way. The driver skips runs already recorded. The worktree is `~/.supacode/repos/transect/ticket/34-measure-duckdb-as-the-local-store`.

### Departures and assumptions

1. **Settings were not read back in every run.** They were read in run 0 of each short case, and in every run of measurements 3 and 5 and of the two extra measurements. The writers in measurements 2 and 4 and under `strace` did not read them. They pass the same empty list of settings as the short task at the first level.
2. **Run 0 of each short case costs more.** The read-back took 3.6 to 6.0 ms, inside the whole-process time but outside the four timed parts. Run 0's peak was up to about 4 MiB above the median. Run 0 is kept in the medians and percentiles. Leaving it out would move a 30-run whole-process median by at most 1.3 ms and its 95th percentile by at most 1.8, and the same two figures for peak memory by at most 0.05 and 0.6 MiB. It would move a 5-run peak-memory median by at most 0.8 MiB. In measurement 5 the read-back is in every run, so it is in that whole-process time and may be in that peak. There it took about 6.7 to 7.1 ms on macOS and 8.7 to 10.9 ms on Linux, outside the read time.
3. **Every writer reports each commit to its parent,** not only in measurement 4. That small write to a pipe is inside the write time.
4. **The child imports more than the controls do,** such as `ctypes`, `subprocess` and `threading`. That is in its whole-process time and memory.
5. **The second process met a writer that was asleep.** The writer paused 50 ms after each commit. See measurement 2.
6. **Extra cases.** The `append_row` case, and the `strace` run on Linux.
7. **The build timer leaves out `cargo fetch`,** which ran just before it.
8. **Linux builds used 4 jobs.** See "Build cost".
9. **In the two-DuckDB test the wheel wrote 10,000 rows,** with `executemany`, while the module wrote 100,000.
10. **A killed store is reopened for writing,** so DuckDB replays its log. Measurement 5 opens a finished store read-only.
11. **The second-level runs do not show the whole power-loss level.** Each store's directory was new. Nothing synced that directory or the one above it. See "What the second level does not cover".

## Settings and durability levels

| Level | macOS | Linux |
| --- | --- | --- |
| 1. A commit survives a kill | Defaults (`fsync_mode = STANDARD`): plain `fsync` of the log at every commit | Defaults: `fsync` of the log at every commit |
| 2. The power-loss level: the settings meant to make a commit survive power loss, not shown to do so | `fsync_mode = FULL`: `fcntl(F_FULLFSYNC)` in its place | The same defaults, and the same calls |

**What "survives a kill" means here.** It is not a level without syncs. DuckDB syncs every commit by default, and the protocol changes a setting only to reach a level.

- **On macOS,** the first level already calls `fsync` for every commit. That call does not flush the drive's cache. The second level calls `F_FULLFSYNC`, which does.
- **On Linux,** the two levels are the same settings, run twice. Any difference between their figures is variation between runs.
- `fsync_mode = NONE` skips the syncs. DuckDB's description says it "may cause database corruption after an operating system or hardware crash". It was not measured.

**The evidence.**

- **Linux, traced.** For 10 commits, `strace` shows the same calls at both levels: 12 `fsync` calls on the log and 3 on the main file. It shows no `fdatasync`. The calls beyond the 10 commits come from creating the table and from the checkpoint at close (Inferred).
- **macOS, from source and settings.** No system calls were traced. Run 0 of each case read back `STANDARD` or `FULL` as intended. With 1 row to a commit, a commit took 0.26 ms at the first level and 4.15 ms at the second.
- **`src/common/local_file_system.cpp`, lines 829 to 863.** `FileSync` returns at once for `NONE`. For `FULL`, where `F_FULLFSYNC` exists, it calls `fcntl(fd, F_FULLFSYNC)`, and falls back to `fsync` if that fails. Otherwise it calls `fdatasync` if `DUCKDB_HAVE_FDATASYNC` is defined, and `fsync` if not. `build_bundled_cc.rs` does not define it.
- **The commit path.** `SingleFileStorageCommitState::FlushCommit` calls `wal.Flush()` (`src/storage/storage_manager.cpp`, line 714), which calls `writer->Sync()` (`src/storage/write_ahead_log.cpp`, line 574). A checkpoint also flushes the log (`storage_manager.cpp`, line 293) and syncs the main file (`src/storage/single_file_block_manager.cpp`, lines 629, 882, 1402, 1428 and 1444).

These lines were opened again for this version, in the source unpacked by the macOS build.

**What the second level does not cover.**

- **The directory.** DuckDB's `src/` never opens a directory to sync it: it has no `O_DIRECTORY`, and its only sync calls are in `FileSync`. So the names of a new store and a new log are not synced by DuckDB. The harness did not sync them either. A checkpoint removes the log and a later commit makes a new one, so this applies after each checkpoint too, not only to a new store.
- **The directory above.** The harness made a new directory for each store and did not sync its parent, so that directory's own name was not synced either. The figures are the cost of the syncs DuckDB made. They leave out the cost of syncing any directory. Whether a power cut would lose a file this way was not tested.
- **Linux in Docker.** `fsync` ran inside the VM. Nothing here shows that it reached the Mac's drive. With 1 row to a commit, a commit took about 0.76 to 0.81 ms on Linux, and 4.15 ms with `F_FULLFSYNC` on macOS, on the same Mac. That suggests the Linux call did not wait for the drive's cache to be flushed each time (Inferred). So the Linux figures are the cost of `fsync` on that VM's disk and no more.
- No power was cut.

**The capped variant** sets `threads = 1` and `memory_limit = 128MiB`. Both read back as set. The defaults read back as 18 threads, and 51.1 GiB (macOS) or 6.1 GiB (Linux). `async_threads` stayed at its default of 72 in both variants. That accounts for the 90 threads by default and 73 when capped (Inferred): DuckDB's default is four for each CPU, at most 256 (`src/main/config.cpp`, `GetSystemMaxAsyncThreads`). A lower `async_threads` was not tried, so nothing shows that 73 is the fewest threads DuckDB can run with.

## Measurements

Times are in milliseconds and memory in MiB, as medians. Where two figures are joined by a slash, the second is the 95th percentile. "Log" is DuckDB's write-ahead log, `store.duckdb.wal`, and "main" is `store.duckdb`.

### 1. A short task

The figures are in the final table. Every store held every position once.

- **Threads:** 90 in every default run, even with 1 row, and 73 in every capped run.
- **Disk:** a clean close left one file and no log. With 1 row or 1,000 it is 536,576 bytes.
- **With 10,000 rows to a commit, the log was already empty before the close.** The log passed 16 MiB at the ninth commit and the tenth started a checkpoint (Inferred from "The log", below).
- **`append_row`** took 167.5 ms to write 100,000 rows on macOS and 271.3 ms on Linux. The Arrow path took 151.8 and 267.5 ms.
- **On Linux at the second level,** the 95th percentile of the 100,000-row write is 344.3 ms, against 284.4 at the first level. The settings are the same, so this is variation between runs.

**What it does not show.**

- The whole-process time is not only DuckDB. It includes starting Python and parsing the rows. Compare it with the parse control.
- Peak memory with 100,000 rows does not give DuckDB's share. The task holds the fixture's lines and the parsed rows together, then frees the lines before it opens the store. Memory DuckDB used below that earlier peak does not show.
- The table has no index or constraint. Opening a store that already holds rows is timed only in measurements 4 and 5.

### 2. Several tasks

Each task had its own store, at the first level. The times from first start to last exit are in the final table. They hide each task's own write time:

| Tasks at once | macOS write (ms) | Linux write (ms) |
| --- | --- | --- |
| 1 | 152 to 156 | 242 to 254 |
| 4 | 163 to 184 | 318 to 378 |
| 8 | 189 to 208 | 445 to 481 |

**A second process.** The writer had the store open and was asleep between two commits. It had told its parent 2,000 rows before the first attempt, and still 2,000 after the second. No lock file was added. Both attempts were refused at the open, on both platforms, whether to write or only to read:

> IO Error: Could not set lock on file ".../store.duckdb": Conflicting lock is held in .../python3.11 (PID ...)

The refusals took 4.65 ms (to write) and 4.18 ms (to read) on macOS, and 3.41 and 2.91 ms on Linux. The writer then finished, and its store held every position. The lock is `fcntl(F_SETLK)` (`src/common/local_file_system.cpp`, lines 309 to 314).

**What it does not show.** The tasks all started together, and the times include starting Python and parsing. Nothing was tried while a commit was in progress, on a network filesystem, or from a second copy of DuckDB in the same process.

### 3. A long-lived process

One run by default and one capped, each with 300 commits in 299 seconds and 24 removals by `DELETE`. File sizes were the same in all four runs, to within 20 bytes.

| Time (s) | Commits done | Rows stored | Main (MiB) | Log (MiB) | Both (MiB) | Memory, macOS | Memory, Linux | Capped, macOS | Capped, Linux |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 0 | 0 | 0 | 0.01 | 0.00 | 0.01 | 233.1 | 228.6 | 232.9 | 227.2 |
| 30 | 30 | 30,000 | 0.01 | 5.35 | 5.36 | 241.1 | 237.0 | 238.7 | 236.6 |
| 60 | 60 | 60,000 | 0.01 | 10.71 | 10.72 | 244.3 | 243.7 | 244.0 | 242.2 |
| 90 | 90 | 60,000 | 5.01 | 0.08 | 5.09 | 262.2 | 239.0 | 261.5 | 259.3 |
| 120 | 120 | 60,000 | 5.01 | 5.66 | 10.67 | 260.2 | 245.3 | 256.9 | 243.8 |
| 150 | 150 | 60,000 | 5.01 | 11.24 | 16.25 | 260.7 | 251.6 | 259.1 | 249.3 |
| 180 | 180 | 60,000 | 9.51 | 0.61 | 10.13 | 269.8 | 244.1 | 266.2 | 263.8 |
| 210 | 210 | 60,000 | 9.51 | 6.19 | 15.70 | 266.9 | 250.4 | 263.2 | 244.6 |
| 240 | 240 | 60,000 | 9.51 | 11.77 | 21.28 | 266.9 | 256.6 | 263.4 | 249.8 |
| 270 | 270 | 60,000 | 4.76 | 1.14 | 5.90 | 267.0 | 243.7 | 263.7 | 265.3 |
| 299 | 300 | 60,000 | 4.76 | 6.72 | 11.48 | 267.1 | 252.1 | 263.8 | 245.1 |

- **Disk: whether it stops growing is not settled.**
  - The log grows until a checkpoint empties it. Three checkpoints happened in five minutes, at about commits 90, 177 and 264.
  - After them the main file was 5.01, 9.51 and 4.76 MiB. After the close it was 8.01 MiB, with no log.
  - The largest sample was 21.28 MiB, for 60,000 rows. The size just before a checkpoint was not sampled. It would be about 25.6 MiB: a main file of 9.51 and a log just over 16 (calculated).
  - `summarise.py` prints "still growing (+31.0%)". That compares samples taken at different points of this cycle, so it is not used here.
- **Memory on macOS** rose by about 34 MiB by default and 31 MiB capped. From 210 seconds on it rose at every sample, but by only 0.2 MiB in all by default and 0.5 capped. Those 89 seconds hold one checkpoint, so five minutes do not settle whether it stops growing.
- **Memory on Linux** by default rose between checkpoints and fell after them. Each rise ended higher than the last: 243.7, 251.6 and 256.6 MiB. Capped, it was highest just after a checkpoint: 259.3, 263.8 and 265.3. Five minutes do not settle whether either stops growing. The 30-second samples also miss short rises: by default the highest was 256.6 MiB, but the parent, sampling every 100 ms, saw 268.7, and the process's own peak rose to 267.9 by the 180-second sample and 269.8 by the 270-second one. Those intervals each hold a checkpoint.
- **Commits.** The three longest commits of every run were the 90th, 177th and 264th, which are the checkpoints (Inferred from the file sizes). The 90th also removed rows. The other two did not. The longest `DELETE` took 2.26 ms on macOS and 6.00 ms on Linux.

**What it does not show.**

- **The parsed fixture hides DuckDB's own memory.** The process holds all 300,000 parsed rows throughout. Its peak was reached before the first commit, while Python held the lines and the parsed rows together. At the first sample, memory in use was already 38 to 45 MiB below that peak. Only the default run on Linux went above it, from 266.9 to 269.8 MiB.
- The 128 MiB limit applies to DuckDB's own buffers, not to the process. Nothing shows that DuckDB reached it: memory in use rose by at most 38 MiB in the capped runs. So they do not show what happens when the limit is reached.
- Every sample from 60 seconds on was taken with 60,000 rows stored. No sample was taken at 69,000.
- No `CHECKPOINT` was asked for, and no one read the store while it was written.

### 4. A killed task

| Figure | macOS | Linux |
| --- | --- | --- |
| Kills; stores that opened; stores with every row told | 20; 20; 20 | 20; 20; 20 |
| Time to open: median and longest | 24.74 and 32.81 ms | 29.82 and 49.62 ms |
| Scheduled delay of the kill, after the first commit was told (the moment it was sent was not recorded) | 11.8 to 148.2 ms | 20.8 to 260.4 ms |
| Kill window: measurement 1's median write | 151.8 ms | 267.5 ms |
| Tasks that finished first and were run again | 0 | 0 |
| Stores with one commit more than was told | 1 | 7 |
| Left by the kill, median: main and log | 12,288 and 12,254,963 bytes | 12,288 and 9,168,664 bytes |
| Largest log left | 16,837,904 bytes | 16,837,901 bytes |
| After reopening and closing, median main file | 4,861,952 bytes, no log | 3,026,944 bytes, no log |

- The open replays the log, and took longer where more log was left.
- 6 kills on macOS and 2 on Linux left a part-written main file beside a full log. They came during a checkpoint (Inferred). All 8 opened with every row told.
- 1 kill on macOS came after all 100 commits were told, but before the process exited. It is counted among the 20.

**What it does not show.** A kill leaves the kernel running, so it tests neither power loss nor the syncs. A killed store was not opened read-only, or by another version of DuckDB. Only positions were checked.

### 5. Reading for a push

The figures are in the final table. Each run made 100 full pages and one empty one. Peak memory ranged from 58.6 to 65.3 MiB on macOS and from 89.0 to 106.3 MiB on Linux. The most threads was 90.

**What it does not show.** The store was finished, checkpointed and held one table of 100,000 rows. With no index, each page is a new query over the table, which filters and sorts by position: 101 queries a run. How many rows each query scanned was not recorded. One query read as a stream, 1,000 rows at a time, was not measured, nor was a table with an index on position. How the time grows with a larger table was not measured.

### 6. Build cost

| Figure | macOS | Linux |
| --- | --- | --- |
| Compiler jobs | default, on 18 CPUs | 4 (`CARGO_BUILD_JOBS=4`) |
| Clean build, measured | 87,587 ms (1.5 minutes; 3.2% of 45) | 396,655 ms (6.6 minutes; 14.7% of 45) |
| The setup build before it, also from nothing | 97,020 ms | 344,845 ms |
| Wheel | 18.99 MiB (19,917,082 bytes) | 20.89 MiB (21,907,711 bytes), tagged `manylinux_2_35_aarch64` |
| The module inside it, unpacked | 64.1 MiB | 63.0 MiB |
| Crates added by `duckdb`, not already needed by `pyo3` | 91 | 90 |
| Of those, not named in the repository's `Cargo.lock` | 86 | 85 |

- **The first container build failed for lack of memory.** It ran one compiler for each of the 18 CPUs, in the VM's 7.75 GiB. The kernel killed `cc1plus`. The run's log records the failed build. The killed compilers are in the setup log on the Docker volume, which the coordinating session read and this file's author did not.
- **Later container builds used 4 jobs,** so the two build times are not comparable. `summarise.py` prints "on 18 CPUs" for both, which is wrong for Linux. The raw file does not record the setting. It does show 3.9 CPUs busy on average, against 13.9 on macOS (user and system time over elapsed time).
- **Arrow accounts for 39 of the crates on macOS and 38 on Linux.** They come only through `arrow`, which the `duckdb` crate always requires: its `Cargo.toml` does not make it optional. So leaving out the `appender-arrow` feature would not remove them. That feature adds `num`, and with it 3 more crates found nowhere else in this build: `num-bigint 0.4.8`, `num-iter` and `num-rational` (read from `Cargo.lock`). A build without the feature was not measured.
- **Crates on both platforms (89):** `adler2 2.0.1`, `ahash 0.8.16`, `aho-corasick 1.1.5`, `arrow 60.2.0`, `arrow-arith 60.2.0`, `arrow-array 60.2.0`, `arrow-buffer 60.2.0`, `arrow-cast 60.2.0`, `arrow-cmp 60.2.0`, `arrow-data 60.2.0`, `arrow-ord 60.2.0`, `arrow-row 60.2.0`, `arrow-schema 60.2.0`, `arrow-select 60.2.0`, `arrow-string 60.2.0`, `atoi 3.1.1`, `autocfg 1.5.1`, `base64 0.23.1`, `bitflags 2.13.2`, `block-buffer 0.12.2`, `bytes 1.12.2`, `cast 0.3.0`, `cc 1.13.0`, `cfg-if 1.0.5`, `chrono 0.4.45`, `comfy-table 8.0.1`, `const-oid 0.10.3`, `cpufeatures 0.3.1`, `crc32fast 1.5.6`, `crypto-common 0.2.2`, `digest 0.11.3`, `duckdb 1.20001.0`, `fallible-iterator 0.3.0`, `fallible-streaming-iterator 0.1.9`, `filetime 0.2.30`, `find-msvc-tools 0.1.17`, `flate2 1.1.11`, `foldhash 0.1.5`, `getrandom 0.4.4`, `half 2.7.1`, `hashbrown 0.15.5`, `hashbrown 0.17.2`, `hashlink 0.10.0`, `hybrid-array 0.4.15`, `iana-time-zone 0.1.65`, `itoa 1.0.19`, `jobserver 0.1.35`, `lexical-core 1.0.6`, `lexical-parse-float 1.0.6`, `lexical-parse-integer 1.0.6`, `lexical-util 1.0.7`, `lexical-write-float 1.0.6`, `lexical-write-integer 1.0.6`, `libduckdb-sys 1.20001.0`, `libm 0.2.16`, `memchr 2.8.4`, `miniz_oxide 0.9.1`, `num 0.4.3`, `num-bigint 0.4.8`, `num-bigint 0.5.1`, `num-complex 0.4.6`, `num-integer 0.1.47`, `num-iter 0.1.46`, `num-rational 0.4.2`, `num-traits 0.2.19`, `regex 1.13.2`, `regex-automata 0.4.19`, `regex-syntax 0.8.12`, `rustix 1.1.6`, `ryu 1.0.23`, `serde 1.0.229`, `serde_core 1.0.229`, `serde_derive 1.0.229`, `serde_json 1.0.157`, `sha2 0.11.3`, `shlex 2.0.1`, `simd-adler32 0.3.10`, `strum 0.27.2`, `strum_macros 0.27.2`, `syn 2.0.119`, `tar 0.4.46`, `typenum 1.20.1`, `unicode-segmentation 1.13.3`, `unicode-width 0.2.3`, `version_check 0.9.5`, `xattr 1.7.0`, `zerocopy 0.8.66`, `zerocopy-derive 0.8.66`, `zmij 1.0.23`. macOS adds `core-foundation-sys 0.8.7` and `errno 0.3.15`. Linux adds `linux-raw-sys 0.12.1`.

**Decision 0007's six targets, from documentation** (`research/27`, sections 4.1, 4.2 and 5.1, and `release-pypi.yml`). Nothing here was built.

- **Both musl targets look difficult.**
  - The `musllinux` policy does not allow an external `libstdc++` or `libgcc_s`, so they must be packed into the wheel or linked statically.
  - PyPI has no `musllinux` wheel of `duckdb` 2.0.1 to test beside.
  - DuckDB's documentation says of musl builds that "for some workloads, the slowdown can be more than 5×".
- **`aarch64` on Linux, glibc and musl,** is built on an x86_64 `ubuntu-22.04` runner. That needs a C++17 cross-compiler, which `duckdb-rs` does not cover in its CI.
- **Both glibc targets** must keep within the symbol versions of their `manylinux` policy. The Linux wheel built here, on Debian 12, is tagged `manylinux_2_35`. A build in a `manylinux` image was not tried.
- **`x86_64` macOS:** DuckDB 2.0 marks it deprecated, to be dropped in 2.1.
- **`arm64` macOS:** nothing found that looks difficult.

**What it does not show.** Both builds ran on this Mac, with the crates already downloaded, and built only this small module. The release workflow runs on GitHub's `ubuntu-22.04`, `macos-15-intel` and `macos-latest` runners, and builds the whole client. So the percentages do not predict a release build's time. The memory a compiler needs on those runners was not measured.

### Also 1. Two DuckDBs in one process

The module (DuckDB `v2.0.1`) was loaded beside `duckdb` 1.2.2 and beside 1.5.6, in both import orders. Each of the four cases ran 5 times, and once more with the loader's trace on: 24 runs on each platform. The last two of the five came later: see "Versions and machine". Each copy opened its own file.

**Which version served each call.**

- **Version queries.** Each copy's connection was asked its version after the writes, and again after the errors. In all 24 runs on both platforms, the module's answered `v2.0.1` and the wheel's answered its own version.
- **Writes.** The header of each file names the version that created it. It matches in every run.
- **Reads and errors.** These ran on the same two connections, between the two version queries. The answers do not carry a version themselves. Every count and sum was right for that copy's own file.
- **Errors.** A missing table and a bad cast were raised and caught on each copy. The module's came as `_duckbench.DuckBenchError`, and the wheel's as its own `CatalogException` and `ConversionException`. Their texts differ too: 2.0.1 underlines the whole fault, and both wheels mark one character.

**Whether either copy used the other's symbols.**

- **Linux:** the loader's trace (`LD_DEBUG=bindings`) shows no symbol bound from one copy to the other, in any of the four cases.
- **macOS:** the trace cannot answer this. `summarise.py` prints "0 bindings between the two copies", but each line of `DYLD_PRINT_BINDINGS` names only the module being bound, not where the symbol came from. The module's own file says more. `nm` lists one exported symbol, `_PyInit__duckbench`, so the wheel has nothing of DuckDB's to bind to there. The module's undefined symbols come from `libc++`, `libSystem` and Python. The driver does not run `nm`, and no output from the first check was kept. `nm` was run after the review on the module from the measured wheel, and shows the same. That output is kept in `ai_tmp/client-spec-review/34/1-round-1/nm-macos.txt`.

**Memory and threads,** medians of 5 runs. "While writing" is the highest sample from the start of both writers to the end of the slower. "Whole" is the process's peak.

| Wheel | Order | macOS while writing | macOS whole | macOS threads | Linux while writing | Linux whole | Linux threads |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `1.2.2` | wheel first | 163.0 | 169.0 | 110 | 221.0 | 219.3 | 110 |
| `1.2.2` | module first | 162.9 | 169.2 | 110 | 221.0 | 219.4 | 110 |
| `1.5.6` | wheel first | 167.3 | 173.4 | 127 | 263.3 | 264.5 | 127 |
| `1.5.6` | module first | 167.4 | 173.6 | 127 | 264.0 | 263.7 | 127 |

- All these figures include the 100,000 parsed rows, which the process holds throughout. The parse control alone peaks at 101.3 MiB on macOS and 93.4 on Linux.
- The thread counts include four of Python's: the main thread, two writers and the sampler.
- `summarise.py` labels the "whole" figure "while both write".
- On Linux, some samples are up to about 2 MiB above the process's own reported peak. So the Linux memory figures are good to a few MiB.

**What it does not show.** The writers started together, but the wheel's `executemany` took most of the 3.8 to 8.1 seconds (Inferred), so the two copies wrote at once for only part of it. The writers were not timed apart, so nothing shows whether the highest memory or thread sample came while both were writing. On Linux the two later runs of each case took longer, 6.2 to 8.1 seconds against 5.3 to 6.3. The cause was not recorded. The modules were loaded with Python's default flags. A host that uses `RTLD_GLOBAL` was not tried, nor were DuckDB extensions, or both copies on one file.

### Also 2. The log

Five runs of 100 commits of 1,000 rows, then the steps below. The last two came later: see "Versions and machine". The sizes were the same on both platforms and in every run, to within 6 bytes. The table gives the first macOS run.

| After | Main (bytes) | Log (bytes) |
| --- | --- | --- |
| open and create | 12,288 | 387 |
| commit 1 | 12,288 | 188,753 |
| commit 90 | 12,288 | 16,837,850 |
| commit 91 | 5,255,168 | 0 |
| commit 100 | 5,255,168 | 1,680,480 |
| `CHECKPOINT` | 6,041,600 | 0 |
| `DELETE` of the oldest half | 6,041,600 | 401,346 |
| `CHECKPOINT` | 6,041,600 | 0 |
| `VACUUM`, then `CHECKPOINT` | 6,041,600 | 0 |
| close, then reopen | 6,041,600 | 0 |
| one more commit | 6,041,600 | 188,404 |
| close | 6,303,744 | 0 |
| reopen, then `DELETE` of every row | 6,303,744 | 409,443 |
| `CHECKPOINT` | 274,432 | 0 |

- **What empties the log:** a checkpoint, which removes the file. One happens by itself at the first commit after the log passes `checkpoint_threshold` (16 MiB by default), on `CHECKPOINT`, and on a clean close.
- **What shrinks the main file:** here, only a checkpoint after every row was deleted. Deleting the oldest half did not shrink it, with or without `VACUUM`. DuckDB cuts free blocks off the end of the file only (`src/storage/single_file_block_manager.cpp`, lines 1242 to 1264). In measurement 3 the main file did shrink once, from 9.51 to 4.76 MiB, at the third checkpoint.

**What it does not show.** Other thresholds, `trim_free_blocks`, and deleting the newest rows were not tried.

### Controls

The figures are in the final table. They ran once on each platform, 30 times each, before measurement 1.

## Not measured

- **x86_64 Linux:** left out by the protocol.
- **musl, x86_64 macOS, free-threaded Python and Rust hosts:** out of the ticket's scope.
- **An extra compression case:** the ticket names none, because DuckDB compresses by default when it checkpoints.
- **System calls on macOS:** not traced. The calls are taken from DuckDB's source and the settings read back.
- **Power loss:** no power was cut. No directory was synced, so the whole power-loss level was not measured.
- **Reading as one streamed query, or with an index on position:** measurement 5 ran one query for each page, without an index.
- **`fsync_mode = NONE`:** a setting beyond what the protocol allows.

## Final table

Times are in milliseconds and memory in MiB. Figures are medians; after a slash, the 95th percentile. "Memory" is the process's peak. With 100,000 rows or more written, it includes parsing the fixture and can hide the store's own use. "Log" is the write-ahead log. At both levels DuckDB syncs every commit: on macOS with `fsync` at the first and `F_FULLFSYNC` at the second, on Linux with `fsync` at both. "Power-loss level" names those settings, not a result: no power was cut, and no system calls were traced on macOS. Neither DuckDB nor the harness synced any directory, so the names of a new store, of each new log and of the store's new directory were not synced. The figures leave out that cost. Checks of stored rows cover positions only. The load was read only before each run: 13.07 on macOS and 5.25 on Linux. The last two of the five runs in "Also 1" and "Also 2" came later, with no controls beside them and the Mac in normal use.

| Measurement | arm64 macOS | arm64 Linux (`python:3.11-bookworm`) |
| --- | --- | --- |
| 1. Short task: 1 row, survives a kill, 30 runs | Import 1.78 / 1.92; open 9.30 / 9.83; write 1.66 / 1.87; close 1.39 / 1.57; whole 36.01 / 39.00; memory 45.38 / 45.54; threads 90; left: main 0.51 MiB (536,576 bytes), log 0; before close: main 0.01, log 0.0008 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 0.94 / 1.03; open 12.13 / 13.32; write 2.48 / 3.31; close 3.66 / 4.55; whole 38.34 / 42.66; memory 44.07 / 44.20; threads 90; left: main 0.51 MiB (536,576 bytes), log 0; before close: main 0.01, log 0.0008 MiB |
| 1. Short task: 1 row, power-loss level, 30 runs | Import 1.81 / 1.91; open 16.64 / 18.01; write 4.84 / 5.90; close 12.00 / 12.93; whole 58.36 / 63.36; memory 45.46 / 45.79; threads 90; left: main 0.51 MiB (536,576 bytes), log 0; before close: main 0.01, log 0.0008 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 0.95 / 1.05; open 12.39 / 12.96; write 2.51 / 2.82; close 3.95 / 5.05; whole 39.66 / 44.13; memory 44.04 / 44.20; threads 90; left: main 0.51 MiB (536,576 bytes), log 0; before close: main 0.01, log 0.0008 MiB |
| 1. Short task: 1,000 rows, 1,000 to a commit, survives a kill, 30 runs | Import 1.79 / 1.91; open 9.22 / 10.00; write 2.45 / 2.60; close 1.58 / 1.74; whole 37.71 / 39.63; memory 46.95 / 47.06; threads 90; left: main 0.51 MiB (536,576 bytes), log 0; before close: main 0.01, log 0.18 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 0.94 / 1.04; open 11.92 / 13.27; write 3.71 / 4.02; close 3.94 / 5.52; whole 40.44 / 46.24; memory 45.92 / 46.11; threads 90; left: main 0.51 MiB (536,576 bytes), log 0; before close: main 0.01, log 0.18 MiB |
| 1. Short task: 1,000 rows, 1,000 to a commit, power-loss level, 30 runs | Import 1.82 / 1.97; open 16.61 / 18.05; write 6.04 / 6.13; close 12.70 / 13.06; whole 60.15 / 63.32; memory 46.92 / 47.31; threads 90; left: main 0.51 MiB (536,576 bytes), log 0; before close: main 0.01, log 0.18 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 0.98 / 1.14; open 12.51 / 14.87; write 3.84 / 4.90; close 3.98 / 5.31; whole 42.16 / 48.62; memory 45.92 / 46.11; threads 90; left: main 0.51 MiB (536,576 bytes), log 0; before close: main 0.01, log 0.18 MiB |
| 1. Short task: 100,000 rows, 1,000 to a commit, survives a kill, 30 runs | Import 2.02 / 2.24; open 9.49 / 10.34; write 151.8 / 166.2; close 5.25 / 6.00; whole 281.6 / 305.1; memory 137.8 / 140.2; threads 90; left: main 5.76 MiB (6,041,600 bytes), log 0; before close: main 5.01, log 1.60 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 1.12 / 1.24; open 14.78 / 16.39; write 267.5 / 284.4; close 9.67 / 10.72; whole 422.8 / 438.0; memory 148.5 / 150.3; threads 90; left: main 5.76 MiB (6,041,600 bytes), log 0; before close: main 5.01, log 1.60 MiB |
| 1. Short task: 100,000 rows, 1,000 to a commit, power-loss level, 30 runs | Import 1.97 / 2.17; open 16.68 / 18.20; write 555.3 / 574.4; close 16.90 / 17.27; whole 705.6 / 734.1; memory 138.5 / 141.2; threads 90; left: main 5.76 MiB (6,041,600 bytes), log 0; before close: main 5.01, log 1.60 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 1.10 / 1.34; open 14.88 / 16.06; write 271.2 / 344.3; close 9.71 / 12.93; whole 422.1 / 542.4; memory 148.6 / 150.8; threads 90; left: main 5.76 MiB (6,041,600 bytes), log 0; before close: main 5.01, log 1.60 MiB |
| 1. Short task: 1,000 rows, 1 to a commit, survives a kill, 5 runs | Import 1.74; open 9.08; write 262.2; close 1.75; whole 297.4; memory 47.44; threads 90; left: main 0.51 MiB (536,576 bytes), log 0; before close: main 0.01, log 0.42 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 0.96; open 13.00; write 806.8; close 4.65; whole 848.7; memory 50.38; threads 90; left: main 0.51 MiB (536,576 bytes), log 0; before close: main 0.01, log 0.42 MiB |
| 1. Short task: 1,000 rows, 1 to a commit, power-loss level, 5 runs | Import 1.89; open 16.76; write 4,153.0; close 12.88; whole 4,206.9; memory 47.80; threads 90; left: main 0.51 MiB (536,576 bytes), log 0; before close: main 0.01, log 0.42 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 0.89; open 11.92; write 757.7; close 4.27; whole 793.6; memory 49.95; threads 90; left: main 0.51 MiB (536,576 bytes), log 0; before close: main 0.01, log 0.42 MiB |
| 1. Short task: 100,000 rows, 10,000 to a commit, survives a kill, 5 runs | Import 2.00; open 9.38; write 118.3; close 0.96; whole 246.6; memory 146.0; threads 90; left: main 5.51 MiB (5,779,456 bytes), log 0; before close: main 5.51, log 0 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 1.05; open 13.34; write 160.6; close 3.30; whole 298.5; memory 165.7; threads 90; left: main 5.51 MiB (5,779,456 bytes), log 0; before close: main 5.51, log 0 MiB |
| 1. Short task: 100,000 rows, 10,000 to a commit, power-loss level, 5 runs | Import 1.96; open 18.48; write 178.1; close 1.01; whole 312.1; memory 147.1; threads 90; left: main 5.51 MiB (5,779,456 bytes), log 0; before close: main 5.51, log 0 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 1.08; open 14.20; write 163.9; close 3.08; whole 303.4; memory 163.5; threads 90; left: main 5.51 MiB (5,779,456 bytes), log 0; before close: main 5.51, log 0 MiB |
| 1. Short task: extra compression case | None: the ticket names none | None: the ticket names none |
| 1. Short task: 100,000 rows, 1,000 to a commit, one thread and a 128 MiB limit, survives a kill, 5 runs | Import 1.96; open 9.13; write 134.5; close 5.17; whole 263.7; memory 137.0; threads 73; left: main 5.76 MiB (6,041,600 bytes), log 0; before close: main 5.01, log 1.60 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 1.08; open 16.07; write 229.1; close 8.38; whole 376.8; memory 134.2; threads 73; left: main 5.76 MiB (6,041,600 bytes), log 0; before close: main 5.01, log 1.60 MiB |
| 1. Short task: 100,000 rows, 1,000 to a commit, `append_row` (added), survives a kill, 5 runs | Import 1.99; open 9.42; write 167.5; close 5.19; whole 297.0; memory 137.3; threads 90; left: main 5.76 MiB (6,041,600 bytes), log 0; before close: main 5.01, log 1.60 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 1.08; open 14.56; write 271.3; close 9.10; whole 415.7; memory 146.9; threads 90; left: main 5.76 MiB (6,041,600 bytes), log 0; before close: main 5.01, log 1.60 MiB |
| 2. Several tasks: first start to last exit, median of 3 runs each, survives a kill; "largest peak" is the highest of any task in the 3 runs, not a median | 1 task 283.8, largest peak 139.8 MiB; 4 tasks 307.4, largest peak 141.0 MiB; 8 tasks 353.3, largest peak 142.8 MiB; threads 90 in each | `fsync` inside the VM, not shown to reach the Mac's drive. 1 task 394.0, largest peak 148.3 MiB; 4 tasks 537.0, largest peak 151.3 MiB; 8 tasks 657.6, largest peak 151.4 MiB; threads 90 in each |
| 2. A second process opens the store while the first has it open, asleep between commits | To write: refused at the open, `Could not set lock on file`, after 4.65. To read: the same, after 4.18 | To write: refused at the open, `Could not set lock on file`, after 3.41. To read: the same, after 2.91 |
| 3. Long-lived process, 5 minutes, defaults | Commit, removals included: median 1.74, longest 57.84. Disk: whether it stops growing is not settled; largest sample 21.28 MiB (main 9.51, log 11.77) at 240 s, 11.48 at the end (main 4.76, log 6.72), 8.01 after close. Memory in use: 233.1 at the start, highest sample 269.8, 267.1 at the end; whether it stops growing is not settled (up 0.2 over the last four samples). Peak 277.5, reached while parsing, before the first commit | `fsync` inside the VM, not shown to reach the Mac's drive. Commit, removals included: median 7.87, longest 88.66. Disk: whether it stops growing is not settled; largest sample 21.28 MiB (main 9.51, log 11.77) at 240 s, 11.48 at the end (main 4.76, log 6.72), 8.01 after close. Memory in use: 228.6 at the start, highest 30-second sample 256.6, though the parent saw 268.7 between samples; 252.1 at the end; whether it stops growing is not settled. Peak 269.8, 266.9 of it reached while parsing, before the first commit |
| 3. Long-lived process, 5 minutes, one thread and a 128 MiB limit, not shown to be reached | Commit, removals included: median 1.60, longest 55.27. Disk: whether it stops growing is not settled; largest sample 21.28 MiB (main 9.51, log 11.77) at 240 s, 11.48 at the end (main 4.76, log 6.72), 8.01 after close. Memory in use: 232.9 at the start, highest sample 266.2, 263.8 at the end; whether it stops growing is not settled (up 0.5 over the last four samples). Peak 277.7, reached while parsing, before the first commit | `fsync` inside the VM, not shown to reach the Mac's drive. Commit, removals included: median 6.79, longest 79.48. Disk: whether it stops growing is not settled; largest sample 21.28 MiB (main 9.51, log 11.77) at 240 s, 11.48 at the end (main 4.76, log 6.72), 8.01 after close. Memory in use: 227.2 at the start, highest sample 265.3, 245.1 at the end; whether it stops growing is not settled. Peak 266.8, reached while parsing, before the first commit |
| 4. Killed task, 20 kills | 20 of 20 open; 20 of 20 hold every row told; longest open 32.81 | 20 of 20 open; 20 of 20 hold every row told; longest open 49.62 |
| 5. Reading 100,000 rows for a push, 5 runs. Each run is 101 separate queries, one a page, on a table with no index; one streamed query was not measured | Read 225.8; open 5.73; whole 264.6, with about 7 of settings read-back; memory 58.70; count and sum right in 5 of 5; store: main 5.76 MiB, log 0. No extra compression case | Read 359.8; open 8.38; whole 405.6, with about 9 to 11 of settings read-back; memory 97.50; count and sum right in 5 of 5; store: main 5.76 MiB, log 0. No extra compression case |
| 6. Build cost, once | Clean build 87,587 (3.2% of 45 minutes), default jobs on this 18-CPU Mac; wheel 18.99 MiB; 91 crates added (39 only through `arrow`, which `duckdb` always requires), 86 of them new to the repository's lock. Difficult targets, from documentation: both musl; `aarch64` Linux needs a C++17 cross-compiler; `x86_64` macOS is deprecated | Clean build 396,655 (14.7% of 45 minutes), 4 jobs, after a build with 18 ran out of memory; wheel 20.89 MiB; 90 crates added (38 only through `arrow`, which `duckdb` always requires), 85 of them new to the repository's lock. Difficult targets: as for macOS |
| Also 1. Two DuckDBs in one process, both import orders, 5 runs a case and 1 traced | The module's connection answered `v2.0.1`, the wheel's `v1.2.2` or `v1.5.6`, in both orders, before and after the errors, in 24 of 24 runs; each file's header names the same version. Every write and read right, every error caught. Memory while either writer ran, the parsed fixture included, wheel first and module first: beside 1.2.2, 163.0 and 162.9 MiB (whole process 169.0 and 169.2), 110 threads; beside 1.5.6, 167.3 and 167.4 MiB (whole process 173.4 and 173.6), 127 threads. The loader trace cannot show cross-bindings; the module exports only `_PyInit__duckbench` | The module's connection answered `v2.0.1`, the wheel's `v1.2.2` or `v1.5.6`, in both orders, before and after the errors, in 24 of 24 runs; each file's header names the same version. Every write and read right, every error caught. Memory while either writer ran, the parsed fixture included, wheel first and module first: beside 1.2.2, 221.0 and 221.0 MiB (whole process 219.3 and 219.4), 110 threads; beside 1.5.6, 263.3 and 264.0 MiB (whole process 264.5 and 263.7), 127 threads. Loader trace: no symbol bound from one copy to the other |
| Also 2. The log, 5 runs | Grows to 16.06 MiB, then emptied by itself at commit 91. Emptied by a checkpoint: automatic past 16 MiB, `CHECKPOINT`, or a clean close. Main file 5.76 MiB for 100,000 rows; not shrunk by deleting the oldest half, with or without `VACUUM`; 0.26 MiB after deleting every row and a `CHECKPOINT` | The same |
| Control: parse 100,000 rows, 30 runs | Whole 109.8 / 120.8; memory 101.3 / 101.5 | Whole 111.6 / 115.4; memory 93.39 / 93.39 |
| Control: parse and write 100,000 rows, 30 runs | Whole 108.9 / 117.1; memory 101.7 / 102.1 | Whole 120.8 / 126.6; memory 93.82 / 93.82 |
