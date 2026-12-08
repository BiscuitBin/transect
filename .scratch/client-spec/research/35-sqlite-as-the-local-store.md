# Research: SQLite as the local store

- **Ticket:** `.scratch/client-spec/issues/35-measure-sqlite-as-the-local-store.md`
- **Protocol:** `.scratch/client-spec/STORAGE-MEASUREMENTS.md`
- **Status:** measured on arm64 macOS and arm64 Linux. Every case ran to its full count and no raw record is an error. Both adversarial reviews have run, and the fixes from their first round are in this text.
- **Questions owned:** none. This informs open questions 1, 6, 8 and 26, and the storage engine, all owned by ticket 39. It recommends nothing and ranks nothing.
- **Source of every number:** the raw JSON Lines of the full runs, in `ai_tmp/35/results/macos-arm64/` and `ai_tmp/35/results/linux-aarch64-bookworm/` in this ticket's worktree. None comes from a smoke run or from the remote machine the code was written on.

## Candidate and method

### Candidate

SQLite 3.54.1, compiled from the C file that `libsqlite3-sys` 0.40.0 bundles. It is called through `rusqlite` 0.43.0 from a small PyO3 `abi3-py311` module, `sqlite_spike`, in a release build.

```sql
CREATE TABLE rows (
    position INTEGER PRIMARY KEY,
    observed_us INTEGER NOT NULL,
    tenant TEXT NOT NULL,
    task_id TEXT NOT NULL,
    event TEXT NOT NULL,
    duration REAL NOT NULL,
    success INTEGER NOT NULL,
    message TEXT NOT NULL,
    payload TEXT
)
```

- **Write path.** Python parses the rows into tuples before the write timer starts. It passes each commit as one list. The module turns every field into an owned Rust value, then runs one cached prepared `INSERT` per row inside one transaction. The write time includes that conversion.
- **Compression.** SQLite has none of its own, so only the default is measured.

### Machine

| Fact | arm64 macOS | arm64 Linux |
| --- | --- | --- |
| Hardware | Apple M5 Pro, 18 CPUs, 64 GiB, on mains power | The same Mac, through Docker Desktop: 18 CPUs, 7.75 GiB, no limits set |
| System | macOS 26.4 | `python:3.11-bookworm`, glibc 2.36, kernel `6.12.76-linuxkit`, `aarch64` |
| Image digest | n/a | `sha256:44a0a52367a650db49c0a09d2ecf3abf3940061538a3ec6ae456ba251bd3b149` (see below) |
| Filesystem of the stores | APFS | ext4, on the named Docker volume `t35-work` |
| Python | CPython 3.11.18, from uv | CPython 3.11.18, from the image |
| Python's own SQLite | 3.53.1, source id `2026-05-05 10:34:17 c88b2201…` | 3.40.1, source id `2022-12-28 14:03:47 df5c253c…alt1` |
| C compiler | Apple clang 17.0.0 | gcc 12.2.0 (Debian) |
| Full run, UTC, 2026-12-08 | 05:23:23 to 05:34:55 | 05:34:55 to 05:46:13 |
| Load averages just before | 3.64, 4.44, 5.54 | 4.26, 4.64, 5.02 |

- **The machine was in normal use, not idle.** Other agent sessions and applications were open. The load was read once before each platform's run, as the table shows, and not during or after it.
- **The image digest is not in this ticket's raw files.** They record `null`, because `docker image inspect` answered "No such image" just before the full run. The digest was read afterwards with `docker image ls --digests`. The full run's log shows no image pull.
- **The Linux stores were on the VM's disk.** The scripts and the raw results were on a folder shared from the Mac.

### Versions

| Component | Version |
| --- | --- |
| Repository commit | `1254dd1a015eedb45bd8994120fe1aa5614fd9c9` |
| Rust | 1.99.1 (`58cf8f9c3`) on both |
| `pyo3` | 0.30.1, `abi3-py311` |
| `rusqlite`, `libsqlite3-sys` | 0.43.0, 0.40.0, both `bundled` |
| Bundled SQLite | 3.54.1, source id `2026-10-16 14:45:20 555e07ef33f69a0957d24d8e555b702464a131d6f1607f4c3c1e4551e8e6ca76` |
| `maturin` | 1.16.0 |

### Who wrote the code

Claude Opus 5.5 (high), then Gemini 4 Neon (xhigh), wrote it in remote Antigravity sessions. Claude Opus 5.5 then made one change here: the Linux launcher described below.

### How it was measured

- **Processes.** Each timed run is a fresh Python process, which prints one JSON line.
- **Fixtures.** Both protocol checksums were verified before any timing, and are recorded in `fixtures.jsonl` on both platforms: 100,000 rows, 19,992,868 bytes, `4d878d84…`; 300,000 rows, 60,183,677 bytes, `24e53cdc…`. The sizes and checksums of `task-2` to `task-8` are recorded there too, and match across the platforms.
- **The Linux launcher.** On Linux, exec carries the spawning process's peak memory into the child's `ru_maxrss`. Small cases first read as the driver's own 23 to 25 MiB. The official Linux run therefore starts measured processes from a small C program, `tinyspawn.c`, which also times them.
  - It starts the controls, the short tasks, the long-lived process, the process that opens a killed store, the readers and the clean build. It also starts the checking and probing processes.
  - It does not start the 1, 4 and 8 tasks at once, the tasks that are killed, or the processes that hold a transaction open. The driver starts those itself.
- **Whole-process time.** On macOS it runs from just before Python's `Popen` until the driver has reaped the child. On Linux it runs from the launcher's `fork` until the launcher has reaped the child. The macOS figure so includes some of the driver's own work, and the Linux figure does not.
- **Peak memory.** The figures are the child's `ru_maxrss` as its parent collects it, for the controls too. `summarise.py` instead prints the child's own reading for measurements 1 and 5. On macOS that is up to 0.4 MiB lower.
- **Threads.** Counted twice while the store is open: after the open and after the last write.
- **Files.** Listed just before the close, and again after the process exits. Another process then checks the row count, the sum of positions and `PRAGMA quick_check`. Every short task and every task run at once passed.
- **Percentiles.** The 95th percentile uses linear interpolation.

### Commands

The timing lock was held on the Mac around each platform's whole run, and the command ran under `caffeinate -ims`. The worktree is `~/.supacode/repos/transect/ticket/35-measure-sqlite-as-the-local-store`.

macOS, from `ai_tmp/35` in the worktree:

```bash
.venv/bin/maturin build --release --locked -i .venv/bin/python --out dist
.venv/bin/python -m pip install -q --force-reinstall --no-index --no-deps dist/sqlite_spike-*.whl
.venv/bin/python run.py all
```

Linux, from the same folder. `$DG` was empty, for the reason above, and `in35.sh` is the second block:

```bash
docker run --rm --platform linux/arm64 -e CONTAINER_IMAGE_DIGEST="$DG" \
  -e REPO_CARGO_LOCK=/repo-Cargo.lock -v "$PWD:/work" \
  -v "$PWD/../../Cargo.lock:/repo-Cargo.lock:ro" -v <path>/in35.sh:/in35.sh:ro \
  -v t35-work:/var/tmp -w /work python:3.11-bookworm bash /in35.sh
```

```bash
set -euo pipefail
export RUSTUP_HOME=/var/tmp/rustup CARGO_HOME=/var/tmp/cargo PATH=/var/tmp/cargo/bin:$PATH
[ -x $CARGO_HOME/bin/rustup ] || curl --proto '=https' -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --default-toolchain 1.99.1 --profile minimal
rustc --version; V=/var/tmp/venv35/bin
[ -x $V/maturin ] || { python3 -m venv /var/tmp/venv35; $V/python -m pip install -q --only-binary :all: maturin==1.16.0; }
CARGO_TARGET_DIR=/var/tmp/target35 $V/maturin build --release --locked -i $V/python --out /var/tmp/dist35
$V/python -m pip install -q --force-reinstall --no-index --no-deps /var/tmp/dist35/sqlite_spike-*.whl
cc -O2 -static -o /var/tmp/tinyspawn tinyspawn.c; export TINYSPAWN=/var/tmp/tinyspawn
$V/python run.py all --work-dir /var/tmp/work35 "$@"
```

The volume kept Rust, the Python environment and the build from the smoke runs. The Linux full run began from those. The clean build in measurement 6 used its own empty target folder.

`run.py all` runs `fixtures`, `controls`, `short`, `several`, `long`, `kill`, `read`, `beside` and `build`, in that order. Each can be run alone by name. `.venv/bin/python summarise.py results/macos-arm64 results/linux-aarch64-bookworm` prints a summary.

## Settings and durability

Each short task read its settings back from the open store, and every run matched this table.

| Level | Set after `PRAGMA journal_mode=WAL` | Read back on macOS | Read back on Linux | Sync at each commit |
| --- | --- | --- | --- | --- |
| Survives a kill | `synchronous=NORMAL` | `synchronous=1`, `fullfsync=0` | `synchronous=1`, `fullfsync=0` | None. Checkpoints call `fsync` |
| Power-loss level | `synchronous=FULL`, and on macOS `fullfsync=ON` | `synchronous=2`, `fullfsync=1` | `synchronous=2`, `fullfsync=0` | macOS: `fcntl(F_FULLFSYNC)`. Linux: `fsync` |
| WAL default, macOS only | Nothing | `synchronous=2`, `fullfsync=0` | Not run: the same settings as power loss | `fsync`, which on macOS does not flush the drive's cache |

The other settings were left alone. They read back as `page_size=4096`, `cache_size=-2000`, `wal_autocheckpoint=1000`, `journal_size_limit=-1`, `mmap_size=0`, `threads=0`, `auto_vacuum=0`, `checkpoint_fullfsync=0` and `busy_timeout=5000`. The last is `rusqlite`'s own default (`inner_connection.rs:90`). `auto_vacuum` differs only in the incremental run.

The sync column comes from reading the source, not from tracing system calls. Line numbers are in `libsqlite3-sys` 0.40.0's `sqlite3/sqlite3.c`.

1. **The default.** `SQLITE_DEFAULT_SYNCHRONOUS` is 2, and the WAL default is the same (18662 to 18667).
2. **When a commit syncs.** `sqlite3PagerSetFlags` turns on the per-commit WAL sync only at `synchronous=FULL` or above (62636, 62659 to 62662). At `NORMAL`, `walFrames` skips it (71153). A commit is then in the operating system's page cache, which outlives a killed process. Checkpoints still sync the WAL and then the database (69231, 69287), and so does a restarted WAL's header (71079 to 71082).
3. **What a sync calls on macOS.** With `fullfsync=ON`, `full_fsync` calls `fcntl(F_FULLFSYNC)`, and falls back to `fsync` only if that fails (44469 to 44483). With it off, it calls `fsync`. `fullfsync=ON` covers checkpoints too, although `checkpoint_fullfsync` reads 0: `sqlite3PagerSetFlags` gives checkpoints the same sync flag as commits (62654 to 62659).
4. **What a sync calls on Linux.** `fdatasync`, which line 44393 defines as `fsync`, because `build.rs` does not define `HAVE_FDATASYNC`.
5. **Two syncs on macOS that stay plain `fsync`.** The sync of the directory, when a new file is first synced, never asks for a full flush (44601). The module also switches to WAL mode before it sets `fullfsync=ON`, so that first write of the database header is synced without it. macOS's `fcntl(2)` manual says that after `F_FULLFSYNC`, "data that had been fsync'd on the same device before is guaranteed to be persisted". So the next `F_FULLFSYNC` of the WAL should cover both (Inferred). The order also affects the macOS open time at the power-loss level: it includes that switch to WAL mode with plain `fsync`, and would probably be longer if `fullfsync=ON` came first (Inferred).

**What this does not show.** No power was cut. On Linux `fsync` reached the VM's virtual disk. Whether it reached the Mac's drive was not checked. With one row to a commit, a power-loss commit took about 0.57 ms on Linux and 3.34 ms on macOS, on the same Mac. That suggests the Linux call did not wait for the drive's cache to be flushed each time (Inferred). So the Linux power-loss timings do not show the cost, or the durability, on a physical Linux host.

## Measurement 1: a short task

**Command:** `run.py short`. **Results:** the table at the end. All 205 macOS runs and all 200 Linux runs held every row.

- After the close, `store.db` was the only file left. The close moves the WAL into it and deletes `-wal` and `-shm`.
- Just before the close, a 100,000-row store at 1,000 to a commit held 14.61 MiB in the main file and 4.07 MiB in the WAL. At 10,000 to a commit it held 15.47 MiB and 5.26 MiB.
- 1,000 rows at 1 to a commit left 0.18 MiB, but the WAL had reached 3.93 MiB before the close.
- One macOS run of 100,000 rows at the kill level took 307.67 ms in all, against a median of 185.03 ms. It is kept in the figures.

**What it does not show**

- The table has no second index and takes no updates. Either would add work.
- The files were in the operating system's cache. A cold disk was not tested.
- **Peak memory with 100,000 rows does not give SQLite's share.** Like the parse control, the task holds the fixture's lines and the parsed rows together, then frees the lines before it opens the store. Memory the store used below that earlier peak does not show. At the kill level, the peak at 10,000 rows to a commit is no higher than at 1,000, though each commit passes ten times the rows.
- The whole-process time is not only SQLite. It includes starting Python, compiling the 963-line `child.py`, parsing the fixture and reading back 19 values. On macOS it also includes loading `ctypes` to count threads. The controls do only the first and the parsing, from an 11-line script.

## Measurement 2: several tasks

**Command:** `run.py several`. Level: survives a kill.

**Tasks at once, each with its own store.** First start to last exit, all three runs:

| Tasks | macOS (ms) | Linux (ms) |
| --- | --- | --- |
| 1 | 183.39, 183.99, 184.85 | 176.91, 177.62, 180.62 |
| 4 | 279.73, 303.83, 320.14 | 248.85, 253.44, 254.50 |
| 8 | 608.46, 623.42, 629.30 | 299.77, 304.36, 307.61 |

With 8 tasks, each task's own write took 390 to 448 ms on macOS and 111 to 152 ms on Linux. Alone, it took about 69 and 65 ms. The runs do not show why.

**A second process on the same store.** The first process had committed 1,000 rows, and held a transaction open with 1,000 more. Both platforms gave the same answers:

| Attempt, in this order | Open | Then |
| --- | --- | --- |
| To write, with the default 5-second wait | Worked | Failed after 5,201 ms (macOS) and 5,198 ms (Linux): `database is locked`, code 5 (`DatabaseBusy`) |
| Only to read | Worked | Read the 1,000 committed rows, and none of the uncommitted ones |
| To write, with no wait (added) | Worked | Failed at once with the same error |
| To write, after the first process committed but kept its connection open (added) | Worked | The write succeeded. The store ended with 2,001 rows and `quick_check` ok |

**What it does not show.** The first process was paused inside a transaction for longer than the 5-second wait, not writing continuously. So the failed write shows that the lock holds and the wait runs out. It does not show what a writer gets while another process makes ordinary short commits. Throughput and waiting times with several writers on one file were not measured.

## Measurement 3: a long-lived process

**Command:** `run.py long`. 300 commits, one a second, over 299.0 seconds. The oldest 10,000 rows are deleted each time 70,000 are stored: 24 removals. SQLite can delete rows, so it stayed one file. Level: survives a kill.

This is the run with `auto_vacuum` at its default, off. The incremental run is under "Space". Samples were taken after every 30th commit. The first commit came at once, so commit 30 was sampled at 29.0 seconds and commit 300 at 299.0.

| Commits done | macOS memory now (MiB) | Linux memory now (MiB) | Main file (MiB) | WAL (MiB) | All files (MiB) |
| --- | --- | --- | --- | --- | --- |
| 0 | 207.14 | 194.06 | 0.00 | 0.01 | 0.04 |
| 30 | 209.92 | 196.36 | 3.77 | 4.07 | 7.88 |
| 60 | 209.92 | 196.36 | 7.39 | 4.07 | 11.50 |
| 90 | 210.17 | 196.36 | 12.04 | 4.09 | 16.16 |
| 120 | 210.19 | 196.37 | 12.05 | 5.42 | 17.50 |
| 150 | 210.19 | 196.37 | 12.05 | 5.42 | 17.50 |
| 180 | 210.19 | 196.37 | 12.05 | 5.42 | 17.50 |
| 210 | 210.19 | 197.78 | 12.05 | 5.42 | 17.50 |
| 240 | 210.17 | 198.25 | 12.05 | 5.42 | 17.50 |
| 270 | 108.78 | 199.00 | 12.05 | 5.44 | 17.52 |
| 300 | 126.52 | 199.34 | 12.05 | 5.44 | 17.52 |

File sizes were the same on both platforms. `-shm` was 32,768 bytes throughout.

- **Disk levelled off.** The main file did not grow after the sample at commit 120. The WAL grew once more, by 20,600 bytes, between commits 240 and 270.
- **Whether memory stops growing is not settled.** Peak memory was 277.08 MiB on macOS and 266.16 MiB on Linux at every sample, but it had reached that before the first commit, while Python parsed the fixture. The lines and the parsed rows were then held together. At the first sample, with the lines freed, memory in use was already 69.9 MiB (macOS) and 72.1 MiB (Linux) below that peak. The peak cannot show growth below itself. `summarise.py` prints "RSS stopped" from this figure, and that is not evidence.
- **Memory in use, on Linux,** was flat from commit 30 to commit 180, then rose by 2.98 MiB to the end. It was still rising at the last sample. In the incremental run it rose by 2.16 MiB over the same time. The cause was not looked for.
- **Memory in use, on macOS,** was flat to commit 240, then fell by about 101 MiB and partly came back. In the incremental run it stayed at 208.2 MiB.
- **Commit times** are in the final table. A commit that removes rows is the insert and the delete added together. They are two transactions.

**What it does not show**

- Most of the memory is the 300,000 parsed rows that Python holds. The store's own share was not separated.
- From commit 90 on, every sample falls just after a removal. The state just before one was not sampled.
- No reader was open. A long read stops SQLite from reusing the WAL, which can then grow.
- Five minutes cannot show slow growth over hours.

## Measurement 4: a killed task

**Command:** `run.py kill`. Level: survives a kill. The wait before each kill was drawn from 0 to measurement 1's median write time (68.84 ms on macOS, 63.42 ms on Linux), from a fixed random seed.

- All 20 stores opened on each platform. All 20 held every row up to the last position told, and passed `quick_check`.
- The kills came 5.52 to 65.31 ms after the first commit on macOS, and 5.02 to 63.37 ms on Linux. The last position told ranged from 10,000 to 93,000, and from 14,000 to 95,000.
- Four macOS stores and seven Linux stores held one more commit of 1,000 rows than the parent had been told of.
- One macOS task finished before its kill and was run again.
- The killed stores' WAL files were up to 4.07 MiB. The open time includes SQLite's recovery from that file.

**What it does not show.** A kill leaves the operating system running, so this says nothing about power loss or a kernel crash. The kills were at random times, not at each system call. A larger WAL was not tested.

## Measurement 5: reading for a push

**Command:** `run.py read`. One finished store, read by 5 fresh processes. Each page is `WHERE position > ? ORDER BY position LIMIT 1000`, and every field becomes an owned Rust value. The connection was opened for reading and writing. All 5 runs on each platform counted 100,000 rows in 100 pages, with the right sum, 5,000,050,000.

The whole-process time and peak memory include a second, short open to read back the settings. Straight after the read, macOS peak memory was 23.69 MiB rather than 24.05. On Linux the two were the same.

**What it does not show.** The store was closed and its WAL empty, no writer was active, and the file was in cache. Nothing was encoded or sent.

## Measurement 6: build cost

**Command:** `run.py build`: `cargo fetch --locked`, then a timed `maturin build --release --locked` with an empty target folder and no network. Profile: `opt-level = 3`, no LTO, 16 codegen units.

- The clean build took 13.5 s on macOS and 25.0 s on Linux: 0.50% and 0.93% of the 45-minute limit in `release-pypi.yml` (lines 88, 154 and 212). The download is not included.
- **Crates added.** The module's lockfile names 32 crates besides its own. 27 are used on each measured target. Compared by name with the repository's `Cargo.lock`, 17 are new, and 13 of those are used on these targets: `cc`, `fallible-iterator`, `fallible-streaming-iterator`, `find-msvc-tools`, `foldhash`, `hashbrown`, `hashlink`, `libsqlite3-sys`, `pkg-config`, `rusqlite`, `shlex`, `smallvec` and `vcpkg`. The other four are `rsqlite-vfs`, `sqlite-wasm-rs`, `thiserror` and `thiserror-impl`.
- The Linux wheel was tagged `manylinux_2_34`, from the image's glibc. The release workflow builds in other images.

### Decision 0007's six targets, from documentation

No wheel was built for another target. The points about `rusqlite`'s CI were read by the draft's author on 2026-12-07, and were not checked again here.

- **All six.** `build.rs` compiles one C file with the `cc` crate and copies ready-made bindings. It needs no C++, `cmake` or `libclang`.
- **`x86_64` and `aarch64` musl.** `rusqlite`'s CI tests neither. `build.rs` always turns on extension loading, which needs `dlopen`. That should work in a dynamically linked `musllinux_1_2` wheel, and would fail if the C runtime were linked statically (Inferred).
- **`aarch64` GNU Linux.** It is cross-compiled from x86_64, so `cc` must find the container's `aarch64` compiler. `rusqlite`'s CI does not test it.
- **`x86_64` GNU Linux and both macOS targets.** Nothing in the documentation looks difficult.
- **Symbols.** `build.rs` does not pass `-fvisibility=hidden` (`research/27-a-bundled-duckdb-isolated-from-the-hosts.md`, C7). `nm -gU` on the macOS module lists one exported symbol, `_PyInit_sqlite_spike`, and no `sqlite3_*`. The Linux wheel's exports were not inspected.

**What it does not show.** Both builds ran on the 18-CPU Mac, with the crates already downloaded, and built only this small module. The release workflow runs on GitHub's `ubuntu-22.04`, `macos-15-intel` and `macos-latest` runners, and builds the whole client. So the percentages do not predict a release build's time. The release images, cross-compiling, wheel repair and incremental builds were not timed.

## Also measured 1: beside Python's own `sqlite3`

**Command:** `run.py beside`. Each case ran once on each platform, with Python's default `dlopen` flags.

### Each copy on its own file

Both import orders worked on both platforms. Each connection was asked for `sqlite_version()` and `sqlite_source_id()` in SQL, twice, between interleaved writes.

| Connection | macOS | Linux |
| --- | --- | --- |
| Opened by `sqlite_spike` | 3.54.1, both times, in both orders | 3.54.1, both times, in both orders |
| Opened by `sqlite3` | 3.53.1, both times, in both orders | 3.40.1, both times, in both orders |

The source ids differed between the copies and did not change. Each file ended with its own 20 rows.

**What it does not show.** The modules were loaded with Python's default flags, which keep a module's symbols local. A host that loads libraries with `RTLD_GLOBAL` was not tried, and the Linux module's exported symbols were not inspected.

### Both copies on the same file

One process opens the same WAL-mode file twice. The "holder" keeps a write transaction open. The "other" connection is then closed. A separate process, the "probe", tries to write before and after that close. It uses the bundled copy and does not wait for locks. The file starts with 10 rows, at positions 1 to 10.

There were five cases:

- **Four with two copies:** both import orders, with each copy as the holder in turn.
- **One control with a single copy:** both connections were opened by `sqlite_spike`. `sqlite3` was imported but opened nothing.

The macOS and Linux results were the same, and so were the four two-copy cases. This is what each step recorded:

| Step | Single-copy control | Two copies (all 4 cases) |
| --- | --- | --- |
| 1. Both connections open the file and count its rows | Both 3.54.1, 10 rows each | One 3.54.1, the other 3.53.1 (macOS) or 3.40.1 (Linux), 10 rows each |
| 2. The holder runs `BEGIN IMMEDIATE` and inserts row 100 | Worked. `same.db`, `-wal` and `-shm` exist | The same |
| 3. A probe tries to write row 201 | **Kept out:** `database is locked`, code 5 | **Kept out:** the same error |
| 4. The other connection closes, and the files are listed | `same.db`, `-wal` and `-shm` still exist | **Only `same.db` exists.** `-wal` and `-shm` are gone, with the holder's transaction still open |
| 5. A new probe tries to write row 202 | **Kept out:** the same error | **Not kept out:** the insert and the `COMMIT` both succeeded |
| 6. The holder commits | Succeeded | Succeeded, with no error |
| 7. A fresh process reads the file | Rows 1 to 10 and 100. `integrity_check` ok | Rows 1 to 10 and 100. **Row 202 is missing.** `integrity_check` ok |

**What "row lost" means.** The raw field `probe_after_row_lost_after_holder_commit`, which the summary prints as "row lost!", is about row 202. That is the separate process's row. SQLite told that process its commit had succeeded, and the row was not in the file at the end. The holder's own row, 100, was there. Neither commit reported an error, and `integrity_check` found nothing wrong. The test did not record whether the holder's close, after its commit, reported one.

**What the control showed.** With one copy, the same steps kept the probe out both times, left the WAL files in place and lost nothing. So the test's own steps do not cause the two-copy result.

**A likely cause (Inferred, not observed).** SQLite's documentation says two copies in one process do not know of each other's connections, so a close in one can clear the other's locks (`research/27-a-bundled-duckdb-isolated-from-the-hosts.md`, C10). A closing WAL connection also asks for an exclusive lock on the database file. If it gets one, it takes itself to be the last connection, and deletes `-wal` and `-shm` (`sqlite3WalClose`, `sqlite3.c:69461`). POSIX locks do not conflict within one process, so the holder would not prevent that. The second probe would then make new files and lock those. The holder would commit to its deleted WAL, and later copy its older version of the page over the probe's.

**What it does not show**

- It does not separate a lock cleared by the close from a lock left on a deleted file. Either would let the second probe in.
- The files were not listed between steps 3 and 4. The first probe also opened and closed the file in that gap. In the control the same probe left the files in place.
- The file was not read between steps 5 and 6, so the moment row 202 went missing was not seen.
- Every commit here fits on one page of the table. Changes over many pages might end differently, and `integrity_check` might then fail. That was not tried.
- The control covers two connections of the bundled copy, not two of Python's.
- Rollback-journal mode, `fork`, links to the same file and `RTLD_GLOBAL` were not tried.
- These connections ran at `synchronous=2`, the default, not at the first level. No step involved a kill or power loss.

## Also measured 2: space

**The WAL apart from the main file** is under measurements 1 and 3, and in the final table.

**`VACUUM`, once, after the 300th commit of the default run**

| Moment | Main file (MiB) | WAL (MiB) | All files (MiB) | Free pages |
| --- | --- | --- | --- | --- |
| Before | 12.05 | 5.44 | 17.52 | 444 of 3,086 |
| After `VACUUM` | 10.32 | 12.50 | 22.85 | 0 of 2,641 |
| After `wal_checkpoint(TRUNCATE)` | 10.32 | 0 | 10.35 | 0 of 2,641 |
| After the close | 10.32 | no file | 10.32 | not read |

Sizes were the same on both platforms. `VACUUM` took 36.33 ms on macOS and 29.81 ms on Linux. The checkpoint took 0.83 and 0.51 ms. What memory `VACUUM` used is not known. Peak memory did not rise, but that peak dates from parsing. At the last sample before `VACUUM` it was 150.6 MiB (macOS) and 66.8 MiB (Linux) above the memory in use, which was not read again.

**Incremental auto-vacuum, in its own five-minute run.** `PRAGMA incremental_vacuum` ran to its end after each of the 24 removals. It freed 436 to 442 pages each time, and 10,554 in all.

| Figure | macOS | Linux |
| --- | --- | --- |
| The vacuum step alone, median and longest | 4.13 and 10.51 ms | 8.89 and 10.73 ms |
| The delete alone, median, in this run and in the default run | 3.87 and 4.04 ms | 6.33 and 6.14 ms |
| A commit with its removal and vacuum, median | 8.79 ms | 16.66 ms |
| A commit with its removal in the default run, median | 6.19 ms | 8.09 ms |

At the samples from commit 90 on, the main file was between 10.33 and 10.35 MiB, the WAL between 5.47 and 5.51 MiB, and all files between 15.85 and 15.89 MiB. No free pages were left at any sample. Each of these samples was taken just after a removal and its vacuum, with 60,000 rows stored. The size just before a removal, with 70,000 rows, was not sampled.

**What it does not show.** `VACUUM` ran once, on a store of 60,000 rows with no other connection open. It can also use a temporary file outside the store's folder, which was not counted. `auto_vacuum=FULL` and `VACUUM INTO` were not tried.

## Controls

**Command:** `run.py controls`, which runs the shared `controls.py` 30 times in each mode, before measurement 1. The results are in the final table.

**What they do not show.** They cover starting Python, parsing, and writing plain lines with no sync. They include no conversion to Rust values.

## Departures from the protocol, and additions

**Departures**

1. The Mac was in normal use, not idle.
2. Whole-process time is taken differently on the two platforms, as "How it was measured" says. The 1, 4 and 8 tasks at once are timed by the driver on both.
3. Threads were counted at two moments, not continuously. A thread that lived only between them would be missed.
4. In measurement 2, the first process was paused inside an open transaction while the second tried the store.
5. The image digest was read after the run, not recorded by it.
6. The timing lock was held for each platform's whole run, not for one measurement at a time.
7. The `sqlite3` same-file test ran at SQLite's default `synchronous=2`, not at the first level.

**Additions**

1. Five macOS runs at SQLite's WAL default, because both levels change a default there.
2. Two more write attempts in measurement 2's shared-store test.
3. A second five-minute run, with incremental auto-vacuum, for the ticket's space question.
4. The single-copy control, and both import orders and both holders, in the same-file test.

## Not measured

- **x86_64 Linux:** the protocol leaves it out.
- **Extra compression:** SQLite has none of its own.
- **musl, x86_64 macOS, free-threaded Python, Rust hosts and query speed:** out of the ticket's scope.
- **Other page, cache, checkpoint or memory-map settings:** the protocol does not allow the tuning.
- **Real power loss:** a kill cannot test it. The levels rest on the source and on the settings read back.
- **Network filesystems:** WAL mode needs every process on one host.
- **Whether the store's own memory stops growing:** the parsed fixture hides it, as measurement 3 says.

## Final table

Times are in milliseconds and memory in MiB. Figures are medians, with the 95th percentile after a slash where there are 30 runs. "Whole" is the whole process. "Memory" is its peak, which with 100,000 rows or more written includes parsing the fixture and can hide the store's own use. "Left" is the bytes left on disk after the process exits, all in `store.db`. "Before close" is the main file and the WAL; `-shm` adds 0.03 MiB.

The power-loss rows give the cost of the syncs SQLite made. The harness created a new directory for each store and did not sync that directory's entry in its parent. So they do not show that a new store in a new directory survives power loss.

| Measurement | arm64 macOS | arm64 Linux (`python:3.11-bookworm`) |
| --- | --- | --- |
| 1. Short task: 1 row, survives a kill, 30 runs | Import 0.79 / 1.01; open 0.83 / 1.20; write 0.06 / 0.08; close 0.32 / 0.46; whole 24.73 / 27.75; memory 21.89 / 21.96; threads 1; left 0.008 MiB (8,192 bytes); before close 0.004 + 0.012 MiB | Import 0.21 / 0.31; open 2.50 / 3.78; write 0.03 / 0.04; close 1.00 / 1.76; whole 16.39 / 18.38; memory 13.12 / 13.12; threads 1; left 0.008 MiB (8,192 bytes); before close 0.004 + 0.012 MiB |
| 1. Short task: 1 row, power-loss level, 30 runs | Import 0.79 / 0.85; open 7.23 / 10.61; write 3.08 / 4.03; close 6.17 / 7.20; whole 39.93 / 43.85; memory 21.90 / 21.97; threads 1; left 0.008 MiB (8,192 bytes); before close 0.004 + 0.012 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 0.24 / 0.25; open 2.83 / 3.59; write 0.43 / 1.36; close 0.57 / 1.26; whole 18.64 / 20.13; memory 13.12 / 13.12; threads 1; left 0.008 MiB (8,192 bytes); before close 0.004 + 0.012 MiB |
| 1. Short task: 1,000 rows, 1,000 to a commit, survives a kill, 30 runs | Import 0.84 / 1.03; open 0.83 / 0.97; write 0.68 / 0.84; close 0.49 / 0.61; whole 25.35 / 28.70; memory 23.06 / 23.12; threads 1; left 0.180 MiB (188,416 bytes); before close 0.004 + 0.189 MiB | Import 0.24 / 0.32; open 2.54 / 3.99; write 0.52 / 0.56; close 1.33 / 2.70; whole 18.66 / 21.42; memory 14.39 / 14.39; threads 1; left 0.180 MiB (188,416 bytes); before close 0.004 + 0.189 MiB |
| 1. Short task: 1,000 rows, 1,000 to a commit, power-loss level, 30 runs | Import 0.85 / 1.00; open 7.28 / 7.92; write 4.04 / 4.16; close 4.17 / 6.14; whole 39.91 / 43.28; memory 23.04 / 23.20; threads 1; left 0.180 MiB (188,416 bytes); before close 0.004 + 0.189 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 0.21 / 0.29; open 2.93 / 4.66; write 1.12 / 1.26; close 0.77 / 1.35; whole 18.79 / 20.08; memory 14.39 / 14.39; threads 1; left 0.180 MiB (188,416 bytes); before close 0.004 + 0.189 MiB |
| 1. Short task: 100,000 rows, 1,000 to a commit, survives a kill, 30 runs | Import 0.98 / 1.04; open 1.16 / 1.22; write 68.84 / 71.22; close 3.28 / 3.59; whole 185.03 / 188.98; memory 104.74 / 104.84; threads 1; left 17.19 MiB (18,022,400 bytes); before close 14.61 + 4.07 MiB | Import 0.34 / 0.38; open 7.82 / 8.94; write 63.42 / 64.75; close 3.89 / 4.90; whole 179.57 / 184.06; memory 95.96 / 95.96; threads 1; left 17.19 MiB (18,022,400 bytes); before close 14.61 + 4.07 MiB |
| 1. Short task: 100,000 rows, 1,000 to a commit, power-loss level, 30 runs | Import 1.00 / 1.06; open 9.06 / 14.96; write 451.98 / 465.95; close 8.24 / 9.61; whole 582.19 / 602.37; memory 104.76 / 104.87; threads 1; left 17.19 MiB (18,022,400 bytes); before close 14.61 + 4.07 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 0.35 / 0.42; open 8.19 / 9.45; write 104.62 / 154.77; close 2.87 / 4.85; whole 219.92 / 274.24; memory 95.96 / 95.97; threads 1; left 17.19 MiB (18,022,400 bytes); before close 14.61 + 4.07 MiB |
| 1. Short task: 1,000 rows, 1 to a commit, survives a kill, 5 runs | Import 0.81; open 0.75; write 8.64; close 0.38; whole 33.37; memory 22.84; threads 1; left 0.180 MiB (188,416 bytes); before close 0.168 + 3.93 MiB | Import 0.21; open 4.93; write 6.73; close 1.09; whole 26.86; memory 13.97; threads 1; left 0.180 MiB (188,416 bytes); before close 0.168 + 3.93 MiB |
| 1. Short task: 1,000 rows, 1 to a commit, power-loss level, 5 runs | Import 0.86; open 8.78; write 3,343.13; close 4.75; whole 3,379.49; memory 22.95; threads 1; left 0.180 MiB (188,416 bytes); before close 0.168 + 3.93 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 0.24; open 5.47; write 573.03; close 0.74; whole 593.98; memory 13.97; threads 1; left 0.180 MiB (188,416 bytes); before close 0.168 + 3.93 MiB |
| 1. Short task: 100,000 rows, 10,000 to a commit, survives a kill, 5 runs | Import 0.99; open 0.92; write 71.33; close 2.29; whole 187.38; memory 104.58; threads 1; left 17.19 MiB (18,022,400 bytes); before close 15.47 + 5.26 MiB | Import 0.35; open 4.88; write 59.51; close 3.06; whole 172.01; memory 95.95; threads 1; left 17.19 MiB (18,022,400 bytes); before close 15.47 + 5.26 MiB |
| 1. Short task: 100,000 rows, 10,000 to a commit, power-loss level, 5 runs | Import 0.97; open 8.96; write 142.38; close 6.74; whole 270.41; memory 104.77; threads 1; left 17.19 MiB (18,022,400 bytes); before close 15.47 + 5.26 MiB | `fsync` inside the VM, not shown to reach the Mac's drive. Import 0.34; open 5.47; write 62.74; close 1.86; whole 174.74; memory 95.95; threads 1; left 17.19 MiB (18,022,400 bytes); before close 15.47 + 5.26 MiB |
| 1. Short task: 100,000 rows, 1,000 to a commit, WAL default, 5 runs | Import 0.98; open 1.00; write 72.57; close 2.94; whole 187.94; memory 104.78; threads 1; left 17.19 MiB (18,022,400 bytes); before close 14.61 + 4.07 MiB | Not run: the same settings as the power-loss level |
| 2. Several tasks: first start to last exit, 3 runs each | 1 task 183.99; 4 tasks 303.83; 8 tasks 623.42 | 1 task 177.62; 4 tasks 253.44; 8 tasks 304.36 |
| 2. A second process opens the store while the first is paused inside a write transaction | To write: opens, then `database is locked` (code 5) after 5,201 ms. To read: opens, and reads the 1,000 committed rows. Added: to write with no wait, the same error at once; to write after the first process committed, with its connection still open, succeeded | To write: opens, then `database is locked` (code 5) after 5,198 ms. To read: opens, and reads the 1,000 committed rows. Added: to write with no wait, the same error at once; to write after the first process committed, with its connection still open, succeeded |
| 3. Long-lived process, 5 minutes, `auto_vacuum` off | Commit, removals included: median 0.63, longest 15.42. Disk levels off: 17.50 MiB from commit 120, 17.52 at the end (main 12.05, WAL 5.44). Peak memory 277.08, reached before the first commit. Memory in use: 210.2 up to commit 240, then 108.8 and 126.5. Whether it stops growing is not settled | Commit, removals included: median 1.71, longest 16.03. Disk levels off: 17.50 MiB from commit 120, 17.52 at the end (main 12.05, WAL 5.44). Peak memory 266.16, reached before the first commit. Memory in use: 196.4 up to commit 180, then rising to 199.3 at the end. Whether it stops growing is not settled |
| 4. Killed task, 20 kills | 20 of 20 open; 20 of 20 hold every row told; longest open 1.54 | 20 of 20 open; 20 of 20 hold every row told; longest open 1.36 |
| 5. Reading 100,000 rows for a push, 5 runs | Read 25.82; whole 46.55; memory 24.05 | Read 31.42; whole 45.89; memory 15.22 |
| 6. Build cost, once | Clean build 13,522 ms (0.50% of 45 minutes); wheel 1.21 MiB; 13 crates added on this target, 17 in the lockfile | Clean build 24,992 ms (0.93% of 45 minutes); wheel 1.33 MiB; 13 crates added on this target, 17 in the lockfile |
| Beside `sqlite3`, each copy on its own file, both import orders | `sqlite_spike` served by 3.54.1, `sqlite3` by 3.53.1, in both orders | `sqlite_spike` served by 3.54.1, `sqlite3` by 3.40.1, in both orders |
| Beside `sqlite3`, same file, two copies, 4 cases | Other process kept out before the close: 4 of 4. After it: 0 of 4. Its committed row was missing at the end in 4 of 4. Neither commit reported an error, and `integrity_check` was ok. Errors from the holder's close were not recorded | Other process kept out before the close: 4 of 4. After it: 0 of 4. Its committed row was missing at the end in 4 of 4. Neither commit reported an error, and `integrity_check` was ok. Errors from the holder's close were not recorded |
| Beside `sqlite3`, same file, single-copy control | Kept out before and after the close. No row missing | Kept out before and after the close. No row missing |
| Space: `VACUUM` after the 5-minute run | 36.33, and 0.83 for the checkpoint. Main file 12.05 to 10.32 MiB. WAL 5.44 to 12.50 MiB, then 0 | 29.81, and 0.51 for the checkpoint. Main file 12.05 to 10.32 MiB. WAL 5.44 to 12.50 MiB, then 0 |
| Space: 5 minutes with incremental auto-vacuum | Commit, removals and vacuum included: median 0.67, longest 25.71. Vacuum step: median 4.13, longest 10.51. End, just after a removal and its vacuum: main 10.34 MiB, WAL 5.51 MiB. Peak memory 277.14, reached before the first commit; in use 208.2 at the end | Commit, removals and vacuum included: median 1.80, longest 19.53. Vacuum step: median 8.89, longest 10.73. End, just after a removal and its vacuum: main 10.34 MiB, WAL 5.51 MiB. Peak memory 266.15, reached before the first commit; in use 198.6 at the end, still rising |
| Control: parse 100,000 rows, 30 runs | Whole 105.38 / 108.75; memory 101.33 / 101.46 | Whole 102.88 / 112.98; memory 93.39 / 93.47 |
| Control: parse and write 100,000 rows, 30 runs | Whole 110.91 / 121.20; memory 101.74 / 101.97 | Whole 107.13 / 109.04; memory 93.82 / 93.82 |
