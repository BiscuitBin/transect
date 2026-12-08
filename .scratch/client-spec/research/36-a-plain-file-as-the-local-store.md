# Research: a plain file as the local store

- **Ticket:** `.scratch/client-spec/issues/36-measure-a-plain-file-as-the-local-store.md`.
- **Questions it informs:** open questions 1, 6, 8 and 26, and the storage engine, all owned by ticket 39. This ticket owns no open question, edits no specification, and recommends or ranks nothing.
- **Authorisation:** the maintainer authorised network access on 2026-12-07 for crates, wheels, the container image and reading `BiscuitBin/rove` PR #12, read that day at `7a848c9d58edd46bdb763fed047106df6ba012e7`.
- **Code:** throwaway, in `ai_tmp/36/` of the worktree `~/.supacode/repos/transect/ticket/36-measure-a-plain-file-as-the-local-store`, never committed. It was written in remote Antigravity sessions by Claude Opus 5.5 (high), then Gemini 4 Neon (xhigh). It was then changed on the Mac. Claude Opus 5.5 added `tinyspawn.c` and the lines in `run.py` and `container.sh` that use it. Before the kill rerun, `run.py` was changed to run a task again if every commit was told before the kill.
- **Evidence:** every result comes from the full runs, in `ai_tmp/36/work/raw/macos-arm64/` and `ai_tmp/36/work/raw/linux-arm64/`. Measurement 4 comes from a rerun of `run.py kill` alone; its first run is kept in `superseded/kill-first-run.jsonl` beside the new file. Every run counted has status `ok`, and none failed or was stopped. Two macOS kill runs were repeated: see measurement 4.

## Method

- **Candidate:** JSON Lines, one object per row with the workload's 9 fields, appended with one `write(2)` per commit. The extra compression case writes each commit as one zstd frame.
- **Path:** Python 3.11 calls a release-built PyO3 `abi3-py311` module, `t36store`. Python parses the rows into tuples before the timers start, and passes each commit as one list. `encode_commit` (`store/src/lib.rs:64-77`) turns every field into a Rust value and serialises the row with `serde_json`. No fixture bytes are copied.
- **Fixtures:** written by the protocol's `rows.py` in an earlier smoke run. Each full run checked them again before any timing, and recorded the checksums. Both platforms recorded the same values:
  - 100,000 rows of `task-1`: 19,992,868 bytes, SHA-256 `4d878d843fe00e70676c8a8be78162de18b9626df37cc2b1111722a9fdc1df20`, as the protocol expects.
  - 300,000 rows of `task-1`: 60,183,677 bytes, SHA-256 `24e53cdc388590f639a4ec7658facbb3261a0cb7d637adebce8e8dfc0357e2fd`, as the protocol expects.
  - `task-2` to `task-8`: 19,992,868 bytes each, identical to `task-1` but for the task id.
- **One process per run:** `run.py` starts a fresh process for each run. Afterwards an untimed process checks the row count, that positions run on from 1, their sum, that every line parses, and that no bytes trail the last line. A line parses only if its fields have the right types. The check reads the values of the position and the task id. It does not compare the other seven fields with the fixture.
- **Whole-process time and peak memory on macOS:** the Python driver times from just before the spawn until `wait4` returns, and takes `ru_maxrss` from `wait4`.
- **The same on Linux:** exec carries the spawning process's peak memory into the child's `ru_maxrss`, so small cases first read as the driver's own 23 to 25 MiB. In the full run, a small C launcher, `tinyspawn`, starts the measured process, times it and reads its `ru_maxrss`. It serves measurement 1 (205 runs), the reads of measurement 5 (10 runs) and the controls (60 runs). Every other Linux process starts from the Python driver. Of those, only the long-lived process has its memory reported here, and it is far above the driver's 28 MiB.
- **Figures:** medians, and the 95th percentile (linear interpolation) where there are 30 runs. MiB are 1,048,576 bytes.

### Machine and versions

| | macOS | Linux |
| --- | --- | --- |
| Hardware | Apple M5 Pro, 18 CPUs, 64 GiB, on mains power | the same Mac; container with 18 CPUs and 7.75 GiB, no limit set (`memory.max` and `cpu.max` both read `max`) |
| System | macOS 26.4 (25E246), Darwin 25.4.0 | `python:3.11-bookworm`, arm64, glibc 2.36, kernel 6.12.76-linuxkit |
| Python | CPython 3.11.18, from uv | CPython 3.11.18, from the image |
| Store's file system | APFS | a named Docker volume on the VM's disk, `/dev/vda1`; ext4 (the raw files record the type as `ext2/3/4`, `0xef53`) |
| Full run, UTC | 2026-12-08 05:10:42 to 05:17:14 | 2026-12-08 05:17:14 to 05:23:23 |
| Kill rerun, UTC | 2026-12-08 07:07:16 to 07:07:21 | 2026-12-08 07:07:21 to 07:07:25 |
| Load averages before the full run (1, 5, 15 min) | 5.57, 7.92, 7.12 | 4.99, 5.77, 6.40 (the Mac's) |

- **Not an idle machine.** It was in normal use, with other agent sessions and applications open. The load was read once before each platform's full run, and not during or after it. The kill rerun's logs hold no load reading.
- **The image's digest** is `sha256:44a0a52367a650db49c0a09d2ecf3abf3940061538a3ec6ae456ba251bd3b149`. The run did not record it: `docker image inspect` answered "No such image", so `image_digest` is empty in the raw file. The digest is the one `docker images --digests` gave for that tag on the Mac after the run.
- **Both platforms:** rustc 1.99.1 (58cf8f9c3 2026-10-13), as `rust-toolchain.toml` names; maturin 1.16.0; pyo3 0.30.1; serde 1.0.229; serde_json 1.0.157; libc 0.2.191; zstd 0.14.5 with zstd-safe 8.4.0 and zstd-sys 2.2.0, which bundles libzstd 1.6.0. `store/Cargo.lock` has the same SHA-256 on both, starting `2fe603039972`.

### Commands

The virtual environment was made with the Python named above, and `pip install --require-hashes --only-binary :all: -r requirements.txt`. Both full runs then ran from `ai_tmp/36`, under `caffeinate -ims`, with `/tmp/transect-storage-timing.lock` held on the Mac and its `owner` file written:

```sh
# macOS
.venv/bin/python run.py all

# Linux
DG=$(docker image inspect --format '{{index .RepoDigests 0}}' python:3.11-bookworm)   # failed: see above
mkdir -p work/raw
docker run --rm --platform linux/arm64 -e T36_IMAGE_DIGEST="$DG" \
  -v "$PWD:/src:ro" -v t36-work:/work -v "$PWD/work/raw:/raw" \
  python:3.11-bookworm sh /src/container.sh all

# The kill rerun: macOS, then Linux with the same docker command, ending in `kill`
.venv/bin/python run.py kill

# The summary, from both sets of raw files
.venv/bin/python summarise.py
```

`container.sh` builds the launcher with `cc -O2 -static -o /work/tinyspawn /src/tinyspawn.c`, then runs `run.py --work /work/w --raw /raw/linux-arm64 --label linux-arm64 all`. `all` runs the subcommands `fixtures`, `build`, `env`, `controls`, `short`, `several`, `long`, `kill`, `read` and `owner`, in that order.

### Departures from the protocol, and choices it leaves open

1. Whole-process times are not taken the same way on the two platforms: by the Python driver on macOS, and by the C launcher on Linux for measurement 1, the reads and the controls.
2. The second opener ran twice, not once: against a paused writer, and against one that slept 10 ms after each commit. Neither writer was at full speed.
3. Kills were sent later than the moment drawn: by up to 4.0 ms on macOS and 2.1 ms on Linux. Every counted kill was still sent inside the window.
4. The long-lived process parsed all 300,000 rows first and kept them, so its memory is mostly the fixture.
5. Threads were counted at three moments (after the open, the first commit and the last commit), not continuously.
6. The controls ran once on each platform, just before measurement 1, not again beside each later measurement. The kill rerun came nearly two hours after them, and has no controls of its own.
7. The Linux full run did not record the image's digest.
8. The `power` runs do not show the whole power-loss level. Each store's directory was new, and nothing synced the directory above it: see "Settings and durability".
9. In the shared-owner test, the task's socket is recorded as blocking from the code, not read back. The slow-parent run shows sends that blocked.

## Settings and durability

- **A commit survives the process being killed** (`kill`). The file is opened with `O_APPEND | O_CREAT | O_EXCL`. Each commit goes to the kernel in one `write(2)`, with no buffer kept across commits and no sync. Once the call returns, the bytes are in the kernel's page cache, which outlives the process. Measurement 4 tests this level.
- **A commit also survives power loss** (`power`). The same, plus two syncs made directly through `libc`:
  - When the file is created, its directory is synced: `fcntl(dirfd, F_FULLFSYNC)` on macOS and `fsync(dirfd)` on Linux. The code falls back to `fsync` if `F_FULLFSYNC` fails on a directory. It never did.
  - After each commit's write, the file is synced: `fcntl(fd, F_FULLFSYNC)` on macOS and `fsync(fd)` on Linux (`store/src/platform.rs:21-35`).
- **Read back in every run of measurement 1:** `O_APPEND` set, `O_SYNC` and `O_DSYNC` not set, at most one `write(2)` per commit, and at the `power` level one sync per commit (1, 10, 100 or 1,000 as the case needs).
- **What the `power` level does not cover here:** only the file's own directory is synced. The driver makes that directory just before each run, and nothing syncs the directory above it. So this level holds only if the store's directory was itself already safe from power loss. The measured stores did not meet that condition, and the figures leave out the cost of meeting it.
- **What a synced commit does not promise:** the `power` level covers a commit once its sync has returned. The file has no mark or checksum for a commit, and nothing undoes a part-written one. That comes from the code. Inferred, and not tested: power lost between the write and the end of the sync could leave part of that commit, or other damage at the end of the file.
- **What `fsync` reaches on Linux:** it runs inside a VM, and what the VM's disk layer passes to the Mac's drive was not checked. With one row to a commit, a commit took 0.35 ms on Linux and 3.25 ms on macOS. Inferred: the Linux call may not flush the drive's cache each time. The Linux `power` figures show the cost of `fsync` in this VM, not of a commit known to survive power loss on this Mac.
- **Compression:** zstd at the library's default level, 3, with each commit one self-contained frame. The `zstdmt` feature is off, so it uses one thread.
- Nothing else is changed from its default.

## 1. A short task

`run.py short`. 30 runs of each 1,000-row-commit case without compression, and 5 of each of the others. Every store is one file.

**macOS**, times in ms, peak memory in MiB:

| Rows | Rows to a commit | Level | Import | Open | Write | Close | Whole process | Peak | Most threads |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 1,000 | kill | 0.77 (p95 0.89) | 0.08 (p95 0.10) | 0.04 (p95 0.24) | 0.031 (p95 0.045) | 18.3 (p95 22.2) | 18.1 (p95 18.3) | 1 |
| 1,000 | 1,000 | kill | 0.75 (p95 0.89) | 0.07 (p95 0.10) | 0.37 (p95 0.41) | 0.065 (p95 0.071) | 19.1 (p95 21.7) | 19.2 (p95 19.5) | 1 |
| 100,000 | 1,000 | kill | 1.99 (p95 2.18) | 0.10 (p95 0.14) | 32.30 (p95 35.43) | 0.116 (p95 0.161) | 143.4 (p95 155.0) | 102.6 (p95 102.7) | 1 |
| 1 | 1,000 | power | 0.77 (p95 0.87) | 3.92 (p95 4.30) | 4.05 (p95 4.57) | 0.008 (p95 0.011) | 25.9 (p95 28.1) | 18.0 (p95 18.2) | 1 |
| 1,000 | 1,000 | power | 0.67 (p95 0.77) | 3.63 (p95 4.14) | 4.03 (p95 4.15) | 0.006 (p95 0.011) | 24.8 (p95 27.1) | 19.2 (p95 19.5) | 1 |
| 100,000 | 1,000 | power | 2.05 (p95 2.30) | 4.32 (p95 4.68) | 400.00 (p95 416.41) | 0.011 (p95 0.018) | 519.0 (p95 538.8) | 102.5 (p95 102.7) | 1 |
| 1,000 | 1 | kill | 0.67 | 0.07 | 1.62 | 0.067 | 19.6 | 19.1 | 1 |
| 1,000 | 1 | power | 0.70 | 4.21 | 3,246.93 | 0.010 | 3,271.0 | 19.0 | 1 |
| 100,000 | 10,000 | kill | 0.93 | 0.08 | 34.24 | 0.111 | 153.1 | 102.7 | 1 |
| 100,000 | 10,000 | power | 1.01 | 4.51 | 75.83 | 0.010 | 197.1 | 102.6 | 1 |
| 100,000 | 1,000 | kill, zstd | 1.94 | 0.11 | 71.47 | 0.271 | 178.3 | 102.7 | 1 |

**Linux**, times in ms, peak memory in MiB:

| Rows | Rows to a commit | Level | Import | Open | Write | Close | Whole process | Peak | Most threads |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 1,000 | kill | 0.23 (p95 0.28) | 0.02 (p95 0.03) | 0.02 (p95 0.02) | 0.001 (p95 0.001) | 11.0 (p95 11.4) | 10.0 (p95 10.0) | 1 |
| 1,000 | 1,000 | kill | 0.26 (p95 0.34) | 0.02 (p95 0.03) | 0.36 (p95 0.44) | 0.001 (p95 0.001) | 12.5 (p95 12.9) | 11.1 (p95 11.1) | 1 |
| 100,000 | 1,000 | kill | 0.40 (p95 0.43) | 0.03 (p95 0.03) | 27.56 (p95 29.81) | 0.002 (p95 0.003) | 140.4 (p95 145.0) | 94.2 (p95 94.2) | 1 |
| 1 | 1,000 | power | 0.22 (p95 0.25) | 0.61 (p95 0.68) | 0.55 (p95 1.57) | 0.002 (p95 0.005) | 12.4 (p95 13.1) | 10.0 (p95 10.0) | 1 |
| 1,000 | 1,000 | power | 0.25 (p95 0.38) | 0.62 (p95 0.74) | 1.06 (p95 1.35) | 0.003 (p95 0.004) | 13.8 (p95 14.7) | 10.9 (p95 10.9) | 1 |
| 100,000 | 1,000 | power | 0.41 (p95 0.43) | 3.01 (p95 3.17) | 90.40 (p95 96.76) | 0.005 (p95 0.006) | 204.5 (p95 210.9) | 94.2 (p95 94.2) | 1 |
| 1,000 | 1 | kill | 0.25 | 0.03 | 0.58 | 0.001 | 12.9 | 10.8 | 1 |
| 1,000 | 1 | power | 0.34 | 0.62 | 349.25 | 0.005 | 362.5 | 10.8 | 1 |
| 100,000 | 10,000 | kill | 1.59 | 0.05 | 28.95 | 0.002 | 145.1 | 94.2 | 1 |
| 100,000 | 10,000 | power | 1.48 | 2.98 | 47.06 | 0.005 | 166.0 | 94.2 | 1 |
| 100,000 | 1,000 | kill, zstd | 0.44 | 0.03 | 78.24 | 0.002 | 193.0 | 94.2 | 1 |

Bytes on disk are the same on both platforms: 292 for 1 row, 292,471 for 1,000 rows, 29,292,869 for 100,000 rows, and 6,027,130 for 100,000 rows with zstd. The fixture's 100,000 rows take 19,992,868 bytes as arrays; as objects, each row repeats its column names.

**Two patterns in the figures, with no recorded cause:**

- **Import.** The module is the same in every case, but the import took longer in some 100,000-row cases. On macOS it took 1.94 to 2.05 ms at 1,000 rows to a commit and 0.93 to 1.01 at 10,000, against 0.67 to 0.77 with fewer rows. On Linux it was the other way round: 0.40 to 0.44 ms at 1,000 and 1.48 to 1.59 at 10,000, against 0.22 to 0.34. The import is timed after Python has parsed the rows and split them into commits, so it depends on what the process already holds. The readers of measurement 5, which parse nothing first, took 0.70 to 0.71 ms on macOS and 0.26 on Linux.
- **Open, at `power` on Linux.** The open does the same work whatever the row count: it creates an empty file and syncs its directory. It took 0.61 to 0.62 ms in the cases of 1 and 1,000 rows, and about 3 ms in those of 100,000. Within the 100,000-row cases, 4 of 30 runs (1,000 to a commit) and 2 of 5 (10,000 to a commit) took only 0.67 to 0.85 ms. So the 3 ms is not a cost of the rows themselves, which had not been written yet.

**What this does not show:**

- A real power cut, on either platform.
- A cold file system or page cache, or an application competing for the CPU or the drive.
- Memory without the rows: peak memory includes the parsed fixture. The `parse` control alone peaks at 101.3 MiB on macOS and 93.4 MiB on Linux. Like that control, the task holds the fixture's lines and the parsed rows together, then frees the lines before it opens the store. With 100,000 rows, memory the store used below that earlier peak does not show. The peak is no more than 0.1 MiB higher at 10,000 rows to a commit than at 1,000, though each commit holds ten times the rows.
- A schema, an index or a query. Opening this store only creates a file; there is no table to create.

## 2. Several tasks

`run.py several`. Each task writes 100,000 rows to its own store.

| Tasks at once | macOS: first start to last exit, ms (each run) | Linux |
| --- | --- | --- |
| 1 | 138.1 (134.3, 140.0, 138.1) | 136.7 (133.4, 136.7, 137.0) |
| 4 | 169.8 (168.1, 169.8, 171.5) | 162.6 (172.9, 158.6, 162.6) |
| 8 | 194.6 (205.2, 194.6, 193.6) | 195.2 (195.2, 211.6, 174.2) |

The driver starts the tasks one after another. With 8 tasks, the last started 15.4 to 18.6 ms after the first on macOS, and 3.7 to 5.3 ms on Linux. That delay is in the figures.

**A second opener, with no lock file.** Both platforms gave the same answers, against the paused writer and the paced one:

- **To write, as a new store:** refused, `FileExistsError: [Errno 17] open: File exists (os error 17)`. This is `O_EXCL` refusing a path that exists. It does not detect a writer: from the code, a finished store would be refused in the same way.
- **To write, by appending:** the open and a 1,000-row write of `task-2` both succeeded. Nothing told either process about the other.
- **Only to read:** the open succeeded. Against the paused writer, the reader saw 51,000 rows: 50,000 of `task-1` and 1,000 of `task-2`. Against the paced one it saw 4,000 on macOS and 3,000 on Linux. It met no torn line and no line that failed to parse.
- **The file afterwards:** 101,000 rows, both tasks complete and in order, with the second writer's 1,000 rows in one block inside the first's.

**What this does not show:** two writers at full speed on one file, or on a network file system. Nor does it show a reader against a writer at full speed: the paced writer slept for most of the time, so "no torn line" says little about a read during a write. One clean append does not prove that large appends never interleave. It also does not show several tasks at the `power` level.

## 3. A long-lived process

`run.py long`, once on each platform: 300 commits of 1,000 rows, one a second. A plain file cannot delete rows, so the store starts a new file every 10,000 rows and removes the oldest file each time 70,000 rows are stored. 24 files were removed. The 60,000 rows left at the end (positions 240,001 to 300,000, in 6 files) were all there.

| | macOS | Linux |
| --- | --- | --- |
| Median commit | 0.495 ms | 1.102 ms |
| Longest commit | 2.217 ms (removed no file) | 3.973 ms (removed a file) |
| Longest commit that removed a file | 2.128 ms | 3.973 ms |

| Seconds | macOS memory, MiB | Linux memory, MiB | Bytes on disk, both | Files |
| --- | --- | --- | --- | --- |
| 0 | 204.9 | 190.0 | 0 | 0 |
| 30 | 205.0 | 190.3 | 8,780,663 | 3 |
| 60 | 205.0 | 190.3 | 17,574,625 | 6 |
| 90 | 205.0 | 190.3 | 17,583,781 | 6 |
| 120 | 205.0 | 190.3 | 17,599,297 | 6 |
| 150 | 205.0 | 190.3 | 17,631,465 | 6 |
| 180 | 205.0 | 190.6 | 17,636,940 | 6 |
| 210 | 205.0 | 191.1 | 17,632,943 | 6 |
| 240 | 128.3 | 191.8 | 17,637,490 | 6 |
| 270 | 143.4 | 192.5 | 17,635,984 | 6 |
| 299 | 158.9 | 192.7 | 17,635,328 | 6 |

Memory is resident memory at that moment. Peak memory (`ru_maxrss`) was 275.0 MiB on macOS and 264.3 MiB on Linux at every sample, the first included: it was reached before the first commit, while Python held the fixture's lines and the parsed rows together. At the first sample, memory in use was already 70.1 MiB (macOS) and 74.4 MiB (Linux) below that peak, so the peak hides the store's own use.

**Bytes on disk stop growing.** Once removals began, the live files held at most 20,284,663 bytes after any commit, and that peak did not climb from one removal to the next beyond 0.4%. Just before each removal, the disk briefly holds one commit more than that count.

**Whether memory stops growing is not settled on either platform.** `summarise.py` prints "True" for macOS and "False" for Linux. Its rule is its own: the highest sample in the second half may be at most 1 MiB above the highest in the first.

- **Linux:** memory was level from 30 to 150 seconds, then rose by 2.3 MiB by the end. The last step, 0.2 MiB, was smaller than the three before it, but one small step is not a plateau. The run does not show the cause, or whether the growth would continue. From reading the code, the store keeps only one commit's buffer and a list of at most 7 files, and the script keeps a few numbers for each commit. Nothing there accounts for 2.3 MiB.
- **macOS:** memory was level for 210 seconds, fell by 76.7 MiB, then rose by about 15 MiB at each of the last two samples. It was still rising at the end. The rule passes only because the first half was higher. Inferred: the system took back memory holding rows not in use, and it returned as later commits read their rows. The rows take about 0.6 MiB a commit, which is near the rate of the rise.

**What this does not show:** the store's own memory. The process holds all 300,000 parsed rows throughout, about 190 to 205 MiB, and a change of 2 MiB cannot be pinned on the store. It also does not show hours or days, the `power` level, zstd, deleting chosen rows, or a reader holding a removed file open, which keeps its space in use.

## 4. A killed task, and the torn last line

`run.py kill`. 20 kills on each platform, at the `kill` level without compression. Another process opens the file, finds the last complete line from the end, then reads the whole file.

These figures are from a rerun on 2026-12-08 at about 07:07 UTC. In the first run, 3 of the 20 macOS kills landed after the last commit had been told, so `run.py` now runs such a task again. The first run left a torn last line in 0 of 20 on macOS and 5 of 20 on Linux; every file opened and held every row told.

| | macOS | Linux |
| --- | --- | --- |
| Opened | 20 of 20 | 20 of 20 |
| Held every row up to the last position told | 20 of 20 | 20 of 20 |
| Longest open, finding the last complete line | 0.109 ms | 0.088 ms |
| Longest full read | 44.1 ms | 40.5 ms |
| Ended in a torn last line | 0 of 20 | 3 of 20 |
| Ended in part of a commit | 0 of 20 | 3 of 20 (the same 3) |
| Runs repeated, because every commit was told before the kill | 2 | 0 |
| Kills sent, after the first commit was told | 1.3 to 31.6 ms | 1.6 to 25.6 ms |
| Window the moments were drawn from | 32.3 ms | 27.6 ms |

**The torn files on Linux:**

| Run | Last position told | Last complete row | Complete rows of the cut commit | Bytes of torn line | File length |
| --- | --- | --- | --- | --- | --- |
| 1 | 84,000 | 84,757 | 757 | 81 | 24,825,856 |
| 11 | 61,000 | 61,347 | 347 | 124 | 17,969,152 |
| 12 | 54,000 | 54,570 | 570 | 83 | 15,986,688 |

- All three lengths are exact multiples of 4,096 bytes. None of the other 17 is. Inferred: the kill stopped the kernel part-way through one `write(2)`, between pages. So one write per commit did not make a commit all or nothing.
- No torn commit had been told to the parent. Every commit that had been told was whole.
- On macOS, no kill cut a commit. One of the 20 left a whole commit that the task had not yet told. This does not show that macOS cannot tear a write.

**What a reader must do to tell:**

- **A torn line:** check whether the file ends in a newline. If not, find the last newline and ignore, or cut off, what follows it. `open_tail` does this from the end of the file (`store/src/lib.rs:635-675`).
- **Part of a commit:** the lines alone cannot say. Each complete line is valid on its own, and the cut commit left 347 to 757 of them. This harness can tell only because it knows that every commit has 1,000 rows. A reader would need a mark for each commit in the file, or the commit's size. A cut that fell just after a newline would leave no torn line at all. None did here.
- **Before appending again:** cut the torn line off first, or the next row joins it and neither parses.
- **What the open time covers:** `open_tail` opens the file only to read. It reads the end of the file and parses one line. It cuts nothing off, and checks no earlier line. Checking every line is the full read, up to 44.1 ms on macOS and 40.5 ms on Linux.
- **The reader in measurement 5** was run only on finished stores. From the code, it returns an error when it meets a torn last line.

**What this does not show:** power loss or a kernel crash, which can leave other damage; how often tearing happens beyond 20 kills; or a kill with zstd, which was not run. From the code, `scan` treats a cut last frame as incomplete and drops that whole commit.

## 5. Reading for a push

`run.py read`. A fresh process reads a finished 100,000-row store in position order, 1,000 rows at a time, into `Vec<Row>`. All runs found 100,000 rows and a position sum of 5,000,050,000. 5 runs each.

| | macOS: open and read, ms | Whole process, ms | Peak, MiB | Linux: open and read, ms | Whole process, ms | Peak, MiB |
| --- | --- | --- | --- | --- | --- | --- |
| No compression | 38.02 | 55.5 | 18.7 | 42.49 | 53.7 | 10.3 |
| zstd | 49.20 | 66.5 | 19.1 | 49.34 | 60.4 | 11.1 |

**What this does not show:** a cold read, since the file had just been written; sending the rows, or turning them into another format; or starting from a position in the middle, which needs a scan or a stored byte offset.

## 6. Build cost

`run.py build`, once on each platform: `maturin build --release --locked`, with an empty target directory. The crates were fetched before the timer.

| | macOS | Linux |
| --- | --- | --- |
| Clean build | 7,784 ms | 6,504 ms |
| Share of the 45-minute limit | 0.3% | 0.2% |
| Wheel | 646,535 bytes (`macosx_11_0_arm64`) | 795,207 bytes (`manylinux_2_34_aarch64`) |

**Crates added:** the lockfile holds 32 besides the module itself. 17 are not in this repository's `Cargo.lock`. The other 15 are, 14 at the same version (`target-lexicon` is 0.13.6 here and 0.13.5 there).

- 7 of the 17 serve plain JSON Lines: `itoa`, `memchr`, `serde`, `serde_core`, `serde_derive`, `serde_json` and `zmij`.
- 10 come with zstd: `cc`, `find-msvc-tools`, `getrandom`, `jobserver`, `pkg-config`, `r-efi`, `shlex`, `zstd`, `zstd-safe` and `zstd-sys`.

**Decision 0007's six targets, from source and `release-pypi.yml`; none was built through that workflow:**

- **Plain JSON Lines:** no target looks difficult. The 7 crates are Rust, with no C library.
- **With zstd:** `zstd-sys` compiles its bundled C source, so each target needs a working C compiler. By default it needs neither `cmake` nor a system zstd. The two aarch64 Linux targets need the most care, because they are cross-compiled on x86_64 runners. On x86_64 it also compiles one assembly file; its `no_asm` feature turns that off.

**What this does not show:** build time on GitHub's runners, or of the whole client: both builds ran on the 18-CPU Mac and built only this small module, so the percentages do not predict a release build's time; or the build time and wheel size without zstd, since one wheel holds both.

## Also measured: one shared owner

`run.py owner`. A parent process listens on a Unix socket and alone writes one shared file, with no sync. Each task turns its rows into JSON Lines and sends each commit with a blocking `write_all`. It has no queue, and the parent sends nothing back. The parent has one thread per task, and writes a commit only once it has received all of it (`store/src/lib.rs:758-773` and `832-859`). 5 runs of each case; every row arrived in all of them.

**A send is not a commit at the `kill` level.** Once the parent's `write(2)` returns, those rows survive a kill of any process here. But a send can return before that, and the task's close does not wait for the parent. So the task's times do not include a confirmation that its rows are written. In measurements 1 and 2, a write that returns is already at the `kill` level.

| Tasks × rows | Platform | Start-up, in the task, ms | Start-up, from spawn, ms | Exit, ms | Parent, rows a second |
| --- | --- | --- | --- | --- | --- |
| 1 × 1 | macOS | 0.77 | 15.1 | 2.17 | 24,590 |
| 1 × 1 | Linux | 0.25 | 9.0 | 3.45 | 74,766 |
| 1 × 100,000 | macOS | 2.01 | 16.1 | 7.41 | 2,096,136 |
| 1 × 100,000 | Linux | 0.43 | 9.3 | 7.83 | 3,568,948 |
| 4 × 100,000 | macOS | 2.31 | 16.8 | 8.51 | 4,669,906 |
| 4 × 100,000 | Linux | 0.49 | 12.2 | 8.70 | 6,444,415 |
| 8 × 100,000 | macOS | 2.55 | 18.9 | 8.91 | 6,889,603 |
| 8 × 100,000 | Linux | 0.48 | 14.2 | 9.03 | 10,341,390 |

- **Each figure for 4 and 8 tasks** is the median over all the tasks of all 5 runs (20 and 40 values). The next table gives each task apart.
- **Start-up, in the task** is the import and the connect. **From spawn** is from the process's start until it has connected, less the time spent parsing the fixture. Connecting took a median of 0.02 to 0.04 ms. The rest of the in-task figure is the import, which on macOS took 0.75 ms with 1 row and 1.98 ms with 100,000: see the import pattern in measurement 1.
- **Exit** is the close and the time from the task's last output until the driver sees it gone. It includes Python freeing the rows, and nearly all of it is Python ending: the close alone has a median of 0.003 to 0.015 ms. It is not the same as "Close" in measurement 1, which leaves that out. There, the time from last output to exit was 7.60 ms on macOS and 7.61 on Linux with 100,000 rows (1,000 to a commit, `kill`).
- **The parent's rate** runs from the first whole commit received to the last write. It is the rate reached here, not a measured limit of the parent. The parent only copies bytes that the tasks have already turned into JSON Lines: it parses no row and builds no table or index. What held the rate back was not recorded. For the 1-row case the rate describes one row over a median of 0.04 ms on macOS and 0.01 ms on Linux, and means little.

**Each task apart,** medians of 5 runs, in ms: start-up in the task / start-up from spawn / exit.

| Task | 4 tasks, macOS | 4 tasks, Linux | 8 tasks, macOS | 8 tasks, Linux |
| --- | --- | --- | --- | --- |
| `task-1` | 2.31 / 17.7 / 8.71 | 0.46 / 12.6 / 9.03 | 2.54 / 19.0 / 9.14 | 0.46 / 13.0 / 9.22 |
| `task-2` | 2.37 / 16.8 / 8.73 | 0.49 / 11.2 / 9.12 | 2.34 / 18.0 / 9.08 | 0.56 / 14.4 / 9.54 |
| `task-3` | 2.31 / 16.8 / 8.22 | 0.49 / 11.6 / 8.57 | 2.32 / 18.5 / 9.10 | 0.45 / 13.1 / 8.73 |
| `task-4` | 2.26 / 16.7 / 8.18 | 0.50 / 15.1 / 8.15 | 2.77 / 19.4 / 9.13 | 0.52 / 12.8 / 9.00 |
| `task-5` | | | 2.55 / 19.3 / 8.88 | 0.52 / 11.7 / 9.59 |
| `task-6` | | | 2.58 / 19.3 / 8.43 | 0.48 / 14.3 / 8.70 |
| `task-7` | | | 2.88 / 19.5 / 8.32 | 0.51 / 15.4 / 8.12 |
| `task-8` | | | 2.36 / 19.1 / 8.14 | 0.48 / 15.8 / 7.70 |

**Whole run and time spent sending,** beside the same figures for tasks with their own stores (measurement 2). Medians in ms, with the range of the runs for first start to last exit:

| Tasks of 100,000 rows | Platform | Shared owner: first start to last exit | Own stores: first start to last exit | Shared owner: a task's sends | Own stores: a task's writes |
| --- | --- | --- | --- | --- | --- |
| 1 | macOS | 157.2 (151.3 to 163.1) | 138.1 (134.3 to 140.0) | 48.3 | 30.8 |
| 1 | Linux | 141.7 (139.8 to 142.3) | 136.7 (133.4 to 137.0) | 28.5 | 26.4 |
| 4 | macOS | 202.7 (195.8 to 209.0) | 169.8 (168.1 to 171.5) | 80.3 | 36.6 |
| 4 | Linux | 190.4 (180.1 to 201.0) | 162.6 (158.6 to 172.9) | 43.3 | 29.9 |
| 8 | macOS | 243.9 (241.0 to 246.5) | 194.6 (193.6 to 205.2) | 101.6 | 37.0 |
| 8 | Linux | 205.9 (200.0 to 223.1) | 195.2 (174.2 to 211.6) | 57.5 | 32.5 |

- Both columns include starting Python and parsing in every task. The shared owner had 5 runs and the own stores 3, some minutes apart. The parent was already running, so its own start is not included.
- Sends and writes both include turning the rows into JSON Lines. They do not give the same promise: see above. The cause of the difference was not recorded.
- The parent had 2, 5 and 9 threads with 1, 4 and 8 tasks.
- The shared file mixes the tasks' commits: with 4 and 8 tasks, the task id changed at nearly every commit. From the code, the reader in measurement 5 would refuse such a file, because positions from several tasks do not rise through it.

**When the parent is slow** (it sleeps 100 ms before each write; one run on each platform): the task slows to the parent's pace.

- The first send returned in 0.61 ms on macOS and 0.42 ms on Linux. Every later send blocked, for 100.3 to 105.4 ms on macOS and 101.2 to 106.4 ms on Linux.
- The task's 100 sends took 10,255 ms on macOS and 10,309 ms on Linux. There was no error, and all 100,000 rows reached the file.
- A commit is about 292,000 bytes, more than the socket buffers reported: 8,192 bytes on macOS and 212,992 on Linux. Smaller commits could wait in the buffer, and were not tried.

**When the parent is killed** (`SIGKILL` when the task reports its fifth send; one run on each platform): the sixth, seventh and eighth sends each failed within 0.75 ms with `BrokenPipeError: [Errno 32] send: Broken pipe (os error 32)`. The task stopped there, as written, and exited with code 0. The other 95,000 of its 100,000 rows reached no file.

| | macOS | Linux |
| --- | --- | --- |
| Rows the task sent without error | 5,000 | 5,000 |
| Complete rows in the file | 5,000 | 4,766 |
| Sent without error, but not in the file | 0 | 234 |
| Torn last line | none | 189 bytes |

- **Where the 234 rows went.** They are the end of the fifth commit, rows 4,767 to 5,000; the torn line is the start of row 4,767. The parent writes only whole commits, so it had already received all of this one. The file is 1,392,640 bytes, an exact multiple of 4,096, like the torn files in measurement 4. So the kill cut the parent's own write; the rows were not waiting in the socket.
- **What it means for the task.** A send that returns says the kernel took the bytes. It does not say the parent wrote them. Here the task had no error for those rows, and learned of the parent's death only at its next send.
- **What the difference between platforms shows.** Nothing firm. It is one kill each, sent just as a write was due. The macOS parent had finished its write; another run could differ.

**What this does not show:** the most that can be lost. With smaller commits, whole commits could also be lost from the socket buffer. The slow and killed cases each ran once on each platform, with one task. So they do not show several tasks losing their parent together, or a torn line in a file that holds other tasks' rows. The slow parent sleeps before it takes the file's lock, so they also do not show tasks waiting for one slow write. A task killed during a send was not run; from the code, the parent drops a commit it has not fully received. It also does not show a task that keeps its rows until the parent confirms them, a task with its own queue, a host that does not ignore `SIGPIPE` as Python does, the `power` level, or a parent writing to another candidate's store.

## Controls

`controls.py`, Python's standard library only, 30 runs each on the 100,000-row fixture. `parse` reads the rows into tuples. `write` also writes the fixture's lines to a new file, 1,000 to a write, with no sync.

| | macOS: whole process, ms | Peak, MiB | Linux: whole process, ms | Peak, MiB |
| --- | --- | --- | --- | --- |
| `parse` | 109.9 (p95 116.0) | 101.3 (p95 101.5) | 110.3 (p95 121.4) | 93.4 (p95 93.5) |
| `write` | 110.7 (p95 115.7) | 101.7 (p95 102.0) | 116.2 (p95 119.5) | 93.8 (p95 93.8) |

**What this does not show:** the cost of turning rows into Rust values or JSON objects. `write` copies the fixture's own lines.

## Not measured

| Item | Reason |
| --- | --- |
| x86_64 Linux | The protocol puts it here. |
| musl, x86_64 macOS, free-threaded Python, Rust hosts | Out of scope in the ticket. |
| A real power cut | A kill cannot test it. The syncs are known from the code and the counts read back. |
| The `power` level in a directory already safe from power loss | The driver makes each store's directory just before the run, and does not sync the one above it. |
| What `fsync` in the Linux VM does to the Mac's drive | Not checked. |
| The long-lived process's memory without the parsed fixture | The harness parses every row first. |
| A kill with zstd | Measurement 4 runs without compression. |
| The build without zstd | One wheel holds both. |

## Final table

Medians, with the 95th percentile (p95) where there are 30 runs. "kill" and "power" are the two durability levels. Peak memory with 100,000 rows or more written includes parsing the fixture, and can hide the store's own use. "power" syncs only the store's own directory, and assumes that directory is itself already safe from power loss. The measured stores did not meet that condition, so these figures are the cost of the syncs made, not of a store shown to meet the whole level. The row checks cover positions, task ids and that every line parses, not the other fields' values. Some import times, and the Linux opens at "power", change with the case for no recorded cause: see measurement 1.

| Measurement | macOS | Linux |
| --- | --- | --- |
| 1. A short task | 1 row, 1,000 to a commit, kill: import 0.77 (p95 0.89), open 0.08 (p95 0.10), write 0.04 (p95 0.24), close 0.031 (p95 0.045), whole process 18.3 (p95 22.2) ms; peak 18.1 (p95 18.3) MiB; 1 thread; 292 bytes<br>1,000 rows, 1,000 to a commit, kill: import 0.75 (p95 0.89), open 0.07 (p95 0.10), write 0.37 (p95 0.41), close 0.065 (p95 0.071), whole process 19.1 (p95 21.7) ms; peak 19.2 (p95 19.5) MiB; 1 thread; 292,471 bytes<br>100,000 rows, 1,000 to a commit, kill: import 1.99 (p95 2.18), open 0.10 (p95 0.14), write 32.30 (p95 35.43), close 0.116 (p95 0.161), whole process 143.4 (p95 155.0) ms; peak 102.6 (p95 102.7) MiB; 1 thread; 29,292,869 bytes<br>1 row, 1,000 to a commit, power: import 0.77 (p95 0.87), open 3.92 (p95 4.30), write 4.05 (p95 4.57), close 0.008 (p95 0.011), whole process 25.9 (p95 28.1) ms; peak 18.0 (p95 18.2) MiB; 1 thread; 292 bytes<br>1,000 rows, 1,000 to a commit, power: import 0.67 (p95 0.77), open 3.63 (p95 4.14), write 4.03 (p95 4.15), close 0.006 (p95 0.011), whole process 24.8 (p95 27.1) ms; peak 19.2 (p95 19.5) MiB; 1 thread; 292,471 bytes<br>100,000 rows, 1,000 to a commit, power: import 2.05 (p95 2.30), open 4.32 (p95 4.68), write 400.00 (p95 416.41), close 0.011 (p95 0.018), whole process 519.0 (p95 538.8) ms; peak 102.5 (p95 102.7) MiB; 1 thread; 29,292,869 bytes<br>1,000 rows, 1 to a commit, kill: import 0.67, open 0.07, write 1.62, close 0.067, whole process 19.6 ms; peak 19.1 MiB; 1 thread; 292,471 bytes<br>1,000 rows, 1 to a commit, power: import 0.70, open 4.21, write 3,246.93, close 0.010, whole process 3,271.0 ms; peak 19.0 MiB; 1 thread; 292,471 bytes<br>100,000 rows, 10,000 to a commit, kill: import 0.93, open 0.08, write 34.24, close 0.111, whole process 153.1 ms; peak 102.7 MiB; 1 thread; 29,292,869 bytes<br>100,000 rows, 10,000 to a commit, power: import 1.01, open 4.51, write 75.83, close 0.010, whole process 197.1 ms; peak 102.6 MiB; 1 thread; 29,292,869 bytes<br>100,000 rows, 1,000 to a commit, kill, zstd: import 1.94, open 0.11, write 71.47, close 0.271, whole process 178.3 ms; peak 102.7 MiB; 1 thread; 6,027,130 bytes | 1 row, 1,000 to a commit, kill: import 0.23 (p95 0.28), open 0.02 (p95 0.03), write 0.02 (p95 0.02), close 0.001 (p95 0.001), whole process 11.0 (p95 11.4) ms; peak 10.0 (p95 10.0) MiB; 1 thread; 292 bytes<br>1,000 rows, 1,000 to a commit, kill: import 0.26 (p95 0.34), open 0.02 (p95 0.03), write 0.36 (p95 0.44), close 0.001 (p95 0.001), whole process 12.5 (p95 12.9) ms; peak 11.1 (p95 11.1) MiB; 1 thread; 292,471 bytes<br>100,000 rows, 1,000 to a commit, kill: import 0.40 (p95 0.43), open 0.03 (p95 0.03), write 27.56 (p95 29.81), close 0.002 (p95 0.003), whole process 140.4 (p95 145.0) ms; peak 94.2 (p95 94.2) MiB; 1 thread; 29,292,869 bytes<br>1 row, 1,000 to a commit, power: `fsync` inside the Docker VM, not shown to reach the Mac's drive; import 0.22 (p95 0.25), open 0.61 (p95 0.68), write 0.55 (p95 1.57), close 0.002 (p95 0.005), whole process 12.4 (p95 13.1) ms; peak 10.0 (p95 10.0) MiB; 1 thread; 292 bytes<br>1,000 rows, 1,000 to a commit, power: `fsync` inside the Docker VM, not shown to reach the Mac's drive; import 0.25 (p95 0.38), open 0.62 (p95 0.74), write 1.06 (p95 1.35), close 0.003 (p95 0.004), whole process 13.8 (p95 14.7) ms; peak 10.9 (p95 10.9) MiB; 1 thread; 292,471 bytes<br>100,000 rows, 1,000 to a commit, power: `fsync` inside the Docker VM, not shown to reach the Mac's drive; import 0.41 (p95 0.43), open 3.01 (p95 3.17), write 90.40 (p95 96.76), close 0.005 (p95 0.006), whole process 204.5 (p95 210.9) ms; peak 94.2 (p95 94.2) MiB; 1 thread; 29,292,869 bytes<br>1,000 rows, 1 to a commit, kill: import 0.25, open 0.03, write 0.58, close 0.001, whole process 12.9 ms; peak 10.8 MiB; 1 thread; 292,471 bytes<br>1,000 rows, 1 to a commit, power: `fsync` inside the Docker VM, not shown to reach the Mac's drive; import 0.34, open 0.62, write 349.25, close 0.005, whole process 362.5 ms; peak 10.8 MiB; 1 thread; 292,471 bytes<br>100,000 rows, 10,000 to a commit, kill: import 1.59, open 0.05, write 28.95, close 0.002, whole process 145.1 ms; peak 94.2 MiB; 1 thread; 29,292,869 bytes<br>100,000 rows, 10,000 to a commit, power: `fsync` inside the Docker VM, not shown to reach the Mac's drive; import 1.48, open 2.98, write 47.06, close 0.005, whole process 166.0 ms; peak 94.2 MiB; 1 thread; 29,292,869 bytes<br>100,000 rows, 1,000 to a commit, kill, zstd: import 0.44, open 0.03, write 78.24, close 0.002, whole process 193.0 ms; peak 94.2 MiB; 1 thread; 6,027,130 bytes |
| 2. Several tasks | First start to last exit: 1 task 138.1 ms; 4 tasks 169.8 ms; 8 tasks 194.6 ms<br>Second opener, to write, while the first is paused after 50 commits with the file open, and again while it sleeps 10 ms after each commit: creating is refused because the path exists (`FileExistsError`, errno 17), not because a writer is detected; appending 1,000 rows succeeds<br>Second opener, only to read: succeeds; 51,000 rows seen with the first paused, 4,000 with it sleeping 10 ms after each commit; nothing torn; no read against a writer at full speed | First start to last exit: 1 task 136.7 ms; 4 tasks 162.6 ms; 8 tasks 195.2 ms<br>Second opener, to write, while the first is paused after 50 commits with the file open, and again while it sleeps 10 ms after each commit: creating is refused because the path exists (`FileExistsError`, errno 17), not because a writer is detected; appending 1,000 rows succeeds<br>Second opener, only to read: succeeds; 51,000 rows seen with the first paused, 3,000 with it sleeping 10 ms after each commit; nothing torn; no read against a writer at full speed |
| 3. A long-lived process | Commit: median 0.495 ms, longest 2.217 ms<br>Memory: not settled; 205.0 MiB to 210 s, 128.3 at 240 s, 143.4 at 270 s, 158.9 at 299 s; mostly the fixture; peak 275.0 MiB, reached while parsing<br>Disk: stops growing; at most 20,284,663 bytes after a commit, 17,635,328 at the end<br>Removes whole files, not rows | Commit: median 1.102 ms, longest 3.973 ms<br>Memory: not settled; 190.3 MiB from 30 to 150 s, then up to 192.7 at 299 s; mostly the fixture; peak 264.3 MiB, reached while parsing<br>Disk: stops growing; at most 20,284,663 bytes after a commit, 17,635,328 at the end<br>Removes whole files, not rows |
| 4. A killed task | 20 of 20 open; 20 of 20 hold every row told; longest open 0.109 ms, which finds and parses only the last complete line and repairs nothing; longest full read 44.1 ms<br>Kills sent at 1.3 to 31.6 ms, in a 32.3 ms window; 2 runs repeated | 20 of 20 open; 20 of 20 hold every row told; longest open 0.088 ms, which finds and parses only the last complete line and repairs nothing; longest full read 40.5 ms<br>Kills sent at 1.6 to 25.6 ms, in a 27.6 ms window; no run repeated |
| 5. Reading for a push | No compression: open and read 38.02 ms, whole process 55.5 ms, peak 18.7 MiB<br>zstd: 49.20 ms, 66.5 ms, 19.1 MiB | No compression: open and read 42.49 ms, whole process 53.7 ms, peak 10.3 MiB<br>zstd: 49.34 ms, 60.4 ms, 11.1 MiB |
| 6. Build cost | Clean build 7,784 ms, 0.3% of 45 minutes, on this 18-CPU Mac and with zstd; wheel 646,535 bytes; 32 crates, 17 new to the repository (7 without zstd)<br>Difficult targets: none for plain JSON Lines; with zstd, aarch64 Linux (glibc and musl) needs a C cross-compiler | Clean build 6,504 ms, 0.2% of 45 minutes, on this 18-CPU Mac and with zstd; wheel 795,207 bytes; the same crates<br>Difficult targets: the same |
| Ticket 36: a torn last line | Part of a commit: 0 of 20; torn line: 0 of 20 | Part of a commit: 3 of 20; torn line: the same 3, of 81, 83 and 124 bytes, each with 347 to 757 complete rows of the cut commit before it |
| Ticket 36: one shared owner | No sync. A send can return before the parent has written the rows. The parent copies bytes and parses nothing. Start-up and exit for 4 and 8 tasks are medians over all tasks; each task is in the section above. Exit includes Python ending<br>1 task of 1 row: start-up 0.77 ms (15.1 from spawn), exit 2.17 ms, parent 24,590 rows a second<br>1 task of 100,000 rows: start-up 2.01 ms (16.1 from spawn), exit 7.41 ms, parent 2,096,136 rows a second, first start to last exit 157.2 ms<br>4 tasks of 100,000 rows: start-up 2.31 ms (16.8 from spawn), exit 8.51 ms, per-task medians: start-up 2.26 to 2.37 ms (16.7 to 17.7 from spawn), exit 8.18 to 8.73; parent 4,669,906 rows a second, first start to last exit 202.7 ms<br>8 tasks of 100,000 rows: start-up 2.55 ms (18.9 from spawn), exit 8.91 ms, per-task medians: start-up 2.32 to 2.88 ms (18.0 to 19.5 from spawn), exit 8.14 to 9.14; parent 6,889,603 rows a second, first start to last exit 243.9 ms<br>Slow parent (100 ms; one run, one task): first send 0.61 ms, then each blocks, median 104.1 ms, longest 105.4; no error, no row lost<br>Killed parent (one run, one task): next send fails with `BrokenPipeError`, and the task stops after three errors with 95,000 rows unsent; 5,000 rows sent without error, 5,000 in the file | No sync. A send can return before the parent has written the rows. The parent copies bytes and parses nothing. Start-up and exit for 4 and 8 tasks are medians over all tasks; each task is in the section above. Exit includes Python ending<br>1 task of 1 row: start-up 0.25 ms (9.0 from spawn), exit 3.45 ms, parent 74,766 rows a second<br>1 task of 100,000 rows: start-up 0.43 ms (9.3 from spawn), exit 7.83 ms, parent 3,568,948 rows a second, first start to last exit 141.7 ms<br>4 tasks of 100,000 rows: start-up 0.49 ms (12.2 from spawn), exit 8.70 ms, per-task medians: start-up 0.46 to 0.50 ms (11.2 to 15.1 from spawn), exit 8.15 to 9.12; parent 6,444,415 rows a second, first start to last exit 190.4 ms<br>8 tasks of 100,000 rows: start-up 0.48 ms (14.2 from spawn), exit 9.03 ms, per-task medians: start-up 0.45 to 0.56 ms (11.7 to 15.8 from spawn), exit 7.70 to 9.59; parent 10,341,390 rows a second, first start to last exit 205.9 ms<br>Slow parent (100 ms; one run, one task): first send 0.42 ms, then each blocks, median 104.2 ms, longest 106.4; no error, no row lost<br>Killed parent (one run, one task): next send fails with `BrokenPipeError`, and the task stops after three errors with 95,000 rows unsent; 5,000 rows sent without error, 4,766 in the file, 234 not; torn last line of 189 bytes |
| Controls | `parse`: 109.9 ms (p95 116.0), peak 101.3 MiB (p95 101.5)<br>`write`: 110.7 ms (p95 115.7), peak 101.7 MiB (p95 102.0) | `parse`: 110.3 ms (p95 121.4), peak 93.4 MiB (p95 93.5)<br>`write`: 116.2 ms (p95 119.5), peak 93.8 MiB (p95 93.8) |
