# Research: Apache Arrow as the local store

- **Ticket:** `.scratch/client-spec/issues/37-measure-apache-arrow-as-the-local-store.md`. This file holds measured facts about Apache Arrow IPC files as a local store, for ticket 39 to compare. It recommends nothing, ranks nothing, answers no open question and edits no specification.
- **Sources read:** 2026-12-07. Repository documents at `1254dd1a015eedb45bd8994120fe1aa5614fd9c9`: `.scratch/client-spec/STORAGE-MEASUREMENTS.md`, `CONTEXT.md` and `REVIEW.md` beside it, sections E1, A1 and A2 of `research/29-columnar-compression-of-time-series-tables.md`, `docs/decisions/0007-supported-platforms.md`, `.github/workflows/release-pypi.yml`, `rust-toolchain.toml`, `Cargo.lock` and `deny.toml`. Also `BiscuitBin/rove` pull request 12 at `7a848c9d58edd46bdb763fed047106df6ba012e7`; the crate source of `arrow-ipc 60.2.0` and `zstd-sys 2.2.0+zstd.1.6.0`; the Rust `1.99.1` (`58cf8f9c3`) standard library (`library/std/src/fs.rs`, `library/std/src/sys/fs/unix.rs`); `PyO3/maturin-action` `v1.51.0` (`e83996d129638aa358a18fbd1dfb82f0b0fb5d3b`); and `apple-oss-distributions/xnu` `bsd/sys/proc_info.h` (`f6217f891ac0bb64f3d375211650a4c1ff8ca1ea`).
- **Authorisation:** On 2026-12-07 the maintainer authorised network access for downloading crates, wheels, container images and tools and for reading GitHub, and authorised pushing the draft of this file to branch `ticket/37-measure-apache-arrow-as-the-local-store`.
- **Who wrote the measurement code:** Claude Opus 5.5 (high), then Gemini 4 Neon (xhigh), in remote Antigravity sessions. Claude Opus 5.5 then made one change on the maintainer's Mac: `summarise.py` now computes the 95th percentile by linear interpolation, as the other tickets do, not by nearest rank.
- **State of this file:** The full run finished on both platforms on 2026-12-08 (UTC). Each platform has 425 raw records, and all 425 have status `ok`. Every figure here comes from that run, never from the smoke run, except those of the untimed replay in measurement 3. Both adversarial reviews have run, and the fixes from their first round are in this text. `just check` had not run when this was written.
- **Line numbers:** those in `arrow-ipc` were checked again against the crate source for this version. Those in the Rust standard library, `zstd-sys`, `maturin-action` and xnu come from the draft.

## Context from earlier work

- **Research 29 (E1, A1, A2).** Arrow defines an uncompressed columnar layout for memory and IPC. Dictionary encoding, run-end encoding and per-buffer compression (`lz4` frame or `zstd`) are optional, and compression gives up memory mapping (E1). Parquet writes encoded column chunks behind a footer written last (A1). DuckDB's native format groups 122,880 rows to a row group and compresses at `CHECKPOINT` (A2).
- **Rove's comparison.** The harness takes rove's method: one fresh child process per measurement, which prints one JSON line; the size of every file left on disk; settings read back from the store; and a check of the rows written. Measurement 3 has no such check: see departure 9.

## Candidate, versions and settings

### Candidate

Arrow IPC through the Rust `arrow` sub-crates, called from Python 3.11 through a release-build PyO3 `abi3` module, `arrowstore`. Each `commit(rows)` turns every field of every tuple into a Rust value in an Arrow builder, builds one `RecordBatch`, writes it, and flushes the `BufWriter`. The six shared measurements and the small batches use `StreamWriter`. The Feather comparison uses `FileWriter`.

### Schema

| Column | Arrow `DataType` | With dictionary encoding | Nullable |
| --- | --- | --- | --- |
| `position` | `Int64` | same | no |
| `observed_time` | `Timestamp(Microsecond, Some("UTC"))` | same | no |
| `tenant` | `Utf8` | same | no |
| `task_id` | `Utf8` | `Dictionary(Int32, Utf8)` | no |
| `event` | `Utf8` | `Dictionary(Int32, Utf8)` | no |
| `duration` | `Float64` | same | no |
| `success` | `Boolean` | same | no |
| `message` | `Utf8` | same | no |
| `payload` | `Utf8` | same | yes |

Dictionary encoding is used only in "Also 2". A store keeps one dictionary for each of the two columns. A batch with no new string writes no dictionary message. A batch with a new string sends the whole grown dictionary again, which is `arrow-ipc`'s default, `DictionaryHandling::Resend`.

### Versions and machine

| Component | Version |
| --- | --- |
| Rust | `1.99.1` (`58cf8f9c3`), LLVM 23.1.1, on both platforms |
| `arrow-array`, `arrow-buffer`, `arrow-schema`, `arrow-ipc` | `=60.2.0`; `arrow-ipc` with `default-features = false, features = ["zstd"]` |
| Other Arrow crates in the lock | `arrow-data`, `arrow-select`, `arrow-cmp`, all `60.2.0` |
| `flatbuffers` | `25.12.19` |
| `zstd`, `zstd-safe`, `zstd-sys` | `0.14.5`, `8.4.0`, `2.2.0+zstd.1.6.0` |
| `pyo3`, `maturin` | `=0.30.1` with `abi3-py311`; `1.16.0` |
| `arrowstore` | `0.0.37`, with its own empty `[workspace]`; release profile `opt-level = 3`, `debug = false`, `lto = false`, `codegen-units = 16` |
| C compiler | macOS: Apple clang 17.0.0 (clang-1700.6.4.2). Linux: Debian cc 12.2.0 |
| Machine | `Mac17,9`, Apple M5 Pro, 18 CPUs, 64 GiB, on mains power |
| macOS | 26.4, Darwin 25.4.0, APFS; CPython 3.11.18 from uv |
| Linux | `python:3.11-bookworm`, arm64, in Docker Desktop's VM; Debian 12; kernel `6.12.76-linuxkit`; CPython 3.11.18 |
| Container | 18 CPUs; `MemTotal` 8,124,232 kB (7.75 GiB); no limit set (`cpu.max` is `max 100000`, `memory.max` is `max`) |
| Linux stores | on the named Docker volume `t37-work`: `/dev/vda1 on /work type ext4 (rw,relatime,discard)` |

**The image digest** is `sha256:44a0a52367a650db49c0a09d2ecf3abf3940061538a3ec6ae456ba251bd3b149`. The full run's raw files do not record it: `docker image inspect` answered "No such image" just before that run, so the field is empty. The digest comes from the smoke run an hour earlier, and from `docker image ls --digests` after the full run. The smoke and full runs also report the same Python build (`main, Dec  4 2026, 22:51:45`).

**The machine was in normal use, not idle.** Other agent sessions and applications were open. The load averages were 3.41, 3.67 and 4.27 before the macOS run, and 5.22, 4.49 and 4.41 before the Linux run. The load was read once before each run (over 1, 5 and 15 minutes), and not during or after it. `docker ps` listed no running container before either run.

### Settings and durability levels

`IpcWriteOptions::default()` (`arrow-ipc-60.2.0/src/writer.rs`, lines 521 to 532) sets `alignment = 64`, metadata version V5 and no compression. Writers wrap `std::fs::File` in `BufWriter::new`, with its default buffer. The zstd case uses `try_with_compression(Some(CompressionType::ZSTD))`, which is level 3 (`src/compression.rs`, line 12). A stream store is one file, `store.arrows`. A Feather store is one file, `store.arrow`.

**Arrow never syncs.** `arrow-ipc 60.2.0` has no call to `sync_all`, `sync_data`, `fsync` or `F_FULLFSYNC` anywhere under `src/`. Its writers only call `Write::flush`: `FileWriter::finish` (lines 1774 to 1817) and `flush` (1839 to 1842), and `StreamWriter::finish` (2150 to 2163) and `flush` (2180 to 2183). So `arrowstore/src/lib.rs` makes both levels itself:

1. **`kill`: a commit survives the process being killed.** Each commit writes one batch and flushes the `BufWriter`, so the bytes are in the kernel before `commit` returns. `close` writes the end marker, or the Feather footer, and flushes. Nothing is synced. For Feather, the committed bytes survive, but `FileReader` cannot open a store killed before `close`: see "Also 1".
2. **`power`: a commit also survives power loss.** The same, plus `File::sync_all` after the schema, after every commit and after the end marker. The store's directory is synced once, after the file is created. No directory above it is synced. So this level holds only if the store's directory was itself already safe from power loss. The harness made a new directory for each run and did not sync its parent, so the measured stores did not meet that condition, and the figures leave out the cost of meeting it. In Rust 1.99.1, `sync_all` (`library/std/src/fs.rs`, lines 774 to 776) calls `fsync` in `library/std/src/sys/fs/unix.rs` (lines 1264 to 1276). That is `fcntl(fd, F_FULLFSYNC)` on Apple targets and `fsync(fd)` on Linux.

Each raw record holds the number of syncs made: 0 at `kill`; at `power`, the number of commits plus 2, and the directory sync reported `ok`. On Linux, `fsync` ran inside Docker's VM. Nothing here shows that it reached the Mac's drive. With 1 row to a commit, a `power` commit took about 0.45 ms on Linux and 3.32 ms on macOS, on the same Mac. That suggests the Linux call did not wait for the drive's cache to be flushed each time (Inferred). So the Linux `power` figures are the cost of `fsync` on that VM's disk and no more.

An Arrow file does not record its durability level. A separate process reads back what the file does record: schema, metadata version, batch count, codec, dictionary messages, how the messages end, and the row count, sum and order of the positions.

### Fixtures and harness

- **Fixtures.** `rows.py` is the protocol's script byte for byte (SHA-256 `4eaf04eaba5a3539acbc867c598a0862d5f3b1576858be5691a04e6db65b2591`). The driver checked both files before any timing, and every raw record on both platforms holds the result:
  - 100,000 rows of `task-1`: 19,992,868 bytes, SHA-256 `4d878d843fe00e70676c8a8be78162de18b9626df37cc2b1111722a9fdc1df20`.
  - 300,000 rows of `task-1`: 60,183,677 bytes, SHA-256 `24e53cdc388590f639a4ec7658facbb3261a0cb7d637adebce8e8dfc0357e2fd`.
  - `task-2` to `task-8`: made by `rows.py`, and checked to equal `task-1`'s file with only the task id changed.
  - The 1-row and 1,000-row cases use files holding the first lines of the 100,000-row file.
- **Controls.** `controls.py` is the shared script (SHA-256 `91ad61d01a31c04b14075489384b34cbe03c94d4cb004d404e85278c5d546d3a`). `child.py` parses its rows with the same code, before its timers start.
- **Peak memory on Linux.** There, exec carries the spawning process's peak memory into the child's `ru_maxrss`. So `run.py` first starts a small Python helper, `spawner.py`, under `python -S`. The helper starts and times every process whose time or peak memory is reported here. Its own peak (`VmHWM`) was 9.5 MiB, and the smallest child read 10.7 MiB, so the helper did not set any reading. `run.py` itself starts the killed writers and the paused writer, and no memory figure is reported for those.
- **Threads and live memory.** Linux reads `/proc/self/status` and `/proc/self/statm`. macOS calls `proc_pidinfo` with `PROC_PIDTASKINFO`.

## Commands

The full run was started by a script that took the timing lock for each platform in turn, with the ticket number and the time in `owner`. It ran each command under `caffeinate -ims`, and removed the lock when the command ended. Both commands exited 0.

| Platform | Start (UTC) | End (UTC) |
| --- | --- | --- |
| macOS | 2026-12-08 05:46:13 | 2026-12-08 05:52:49 |
| Linux | 2026-12-08 05:52:49 | 2026-12-08 06:03:31 |

The Linux span includes installing Rust in the container. Its release build began at 05:57:24.

macOS, in `<worktree>/ai_tmp/37`, where `.venv` holds uv's CPython 3.11.18 and `requirements.txt`:

```sh
.venv/bin/python run.py all
```

Linux, in the same directory. `$DG` was meant to hold the image digest, and was empty:

```sh
docker run --rm --platform linux/arm64 -e TRANSECT_IMAGE_DIGEST="$DG" \
  -v "$PWD:/src:ro" -v "$PWD/results:/results" \
  -v "$PWD/../../Cargo.lock:/repo-Cargo.lock:ro" -v t37-work:/work \
  python:3.11-bookworm bash /src/container.sh all
```

`container.sh` installs Rust 1.99.1, copies the source to `/work/37` on the volume, makes the virtual environment, and runs `run.py --work /work/37/work --results /results --repo-lock /repo-Cargo.lock all`.

The summary, run afterwards:

```sh
.venv/bin/python summarise.py --labels macos-arm64,linux-aarch64
```

`run.py all` runs the stages in this order: fixtures, build, controls, `short`, `several`, `long`, `kill`, `read`, `feather`, `batches`, controls again. Each can be run alone, as `run.py short`. Raw output is in `ai_tmp/37/results/<label>/raw/*.jsonl`, one JSON line for each run. A second script, written apart from `summarise.py`, recomputed the figures from those files, and they agree.

## Measurements

All results are in the final table. The sections below give the method, what stands out, and what the results do not show.

### 1. A short task (`run.py short`)

- **Method.** A fresh process parses the fixture into tuples. It then times the import, the open (which creates the file and writes the schema), all commits, and the close. The helper times the whole process. Another process checks every store.
- **Results.** Every store held every position, once and in order, in one file. The check did not compare the other eight fields with the fixture. The thread count was 1 in every run.
  - At 1 row to a commit, each row took about 1,600 bytes on disk, against about 189 in the 1,000-row store written in one commit.
  - On macOS, the first of the 30 one-row `kill` runs took 231.8 ms, of which the import was 212.4 ms. The cause was not recorded. It is in the figures, but moves neither the median nor the 95th percentile much.
  - The import took longer in the runs with 100,000 rows at 1,000 to a commit: medians of 1.91 to 1.97 ms on macOS and 1.46 to 1.58 ms on Linux. With 100,000 rows at 10,000 to a commit it took 0.93 and 0.38 to 0.40 ms, and with 1 row 0.69 and 0.22 to 0.23 ms. The module is the same in all of them. The import is timed after Python has parsed the rows and split them into commits, so it depends on what the process already holds. The cause was not recorded.
  - On Linux, the slowest open of the 30 one-row `power` runs took 46.1 ms.
  - On macOS, the 1,000-row store written 1 row to a commit at `power` had 2.00 to 2.06 MiB allocated for its 1.53 MiB of data.
- **What this does not show.** Whole-process time and peak memory include starting Python and parsing the fixture: compare them with the parse control. With 100,000 rows, peak memory does not give Arrow's share. Like the parse control, the task holds the fixture's lines and the parsed rows together, then frees the lines before it opens the store. Memory the store used below that earlier peak does not show. The peak is no more than 0.1 MiB higher at 10,000 rows to a commit than at 1,000, though each batch holds ten times the rows. No power was cut. Threads were counted after the open and after the last commit, not during a commit.

### 2. Several tasks (`run.py several`)

- **Method.** 1, 4 and 8 tasks at once, each with its own store and task id, 3 runs each. Then two sessions, each with a first writer that stops after 50 of its 100 commits and keeps its file open. In one session a second process tries to write. In the other, a second process only reads.
- **Opening to write, as a new store.** The second process got `FileExistsError: File exists (os error 17)`. The module opens a new store with `create_new(true)`, so the operating system refuses a file that exists. The store did not change.
- **Opening to write, in append mode.** The second process succeeded, and its 1,000 rows were then destroyed without an error to anyone. Both platforms gave the same bytes and counts:
  1. The first writer had written 50,000 rows, and the file was 9,337,472 bytes long. Every commit had been flushed, so the first writer's own file offset was also 9,337,472.
  2. The second process opened the file with `OpenOptions::append(true)`. It wrote a schema, one batch of 1,000 `task-2` rows and an end marker: 188,680 bytes. The file grew to 9,526,152 bytes. Its `close` reported 1 commit and 1,000 rows.
  3. While the first writer was still paused, the second writer's rows were in the file, but the stream reader could not reach them. A walk over the raw messages found 2 schemas, 51 batches and 51,000 rows. `StreamReader` returned the first 50,000 rows, then failed with `Ipc error: Expected a record batch, but found a schema`. It accepts one schema to a stream (`arrow-ipc-60.2.0/src/reader.rs`, line 1758).
  4. The first writer resumed. It had opened the file with `write(true).create_new(true)`, which does not set append mode. So it went on writing at its own offset, 9,337,472, and not at the new end of the file. Its remaining 9,333,256 bytes covered all 188,680 bytes of the second writer.
  5. The first writer closed and exited 0. The file was 18,670,728 bytes, the size of a store with one writer. It held 1 schema, 100 batches and positions 1 to 100,000, once each. Nothing of the second writer was left.

  Arrow has no lock and no check for another writer. The overwriting follows from how this module opens its files.
- **Opening only to read.** The reader opened the store and got all 50,000 committed rows with no error. The file had no end marker yet, and `StreamReader` takes the end of the file as the end of the stream. After the first writer closed, the store held all 100,000 rows.
- **What this does not show.** The times for 1, 4 and 8 tasks include starting Python and parsing in every task, and ran at `kill` only, so they say nothing about several tasks syncing at once. They also hide the write time of each task. On macOS that was 12.6 to 13.6 ms with 1 task, 22.5 to 35.2 with 4 and 70.9 to 96.9 with 8. On Linux it was 10.7 to 10.8, 11.3 to 12.8 and 12.2 to 14.6. The cause of the macOS rise was not recorded. In the two sessions, the first writer was paused, not writing, when the second process came. A reader that meets a half-written batch is not tested here. Two writers both in append mode, or a second writer that writes more than the first has left to write, would leave a different file. No lock was tested.

### 3. A long-lived process (`run.py long`)

- **Method.** One commit of 1,000 rows a second, 300 commits, at `kill`. Arrow files cannot delete rows. So the process starts a new file every 10,000 rows and, each time 70,000 rows are stored, removes the oldest file. A commit's time includes any change of file and any removal. There were 24 removals.

| Time (s) | Rows stored, as the writer counted | macOS memory (MiB) | macOS disk, size / allocated (MiB) | Linux memory (MiB) | Linux disk, size / allocated (MiB) |
| --- | --- | --- | --- | --- | --- |
| 0 | 0 | 204.3 | 0.00 / 0.00 | 190.6 | 0.00 / 0.00 |
| 30 | 31,000 | 204.8 | 5.52 / 6.34 | 191.2 | 5.52 / 5.53 |
| 60 | 61,000 | 205.0 | 10.87 / 12.54 | 191.2 | 10.87 / 10.88 |
| 90 | 61,000 | 205.1 | 10.87 / 12.41 | 191.2 | 10.87 / 10.88 |
| 120 | 61,000 | 203.1 | 10.86 / 12.36 | 191.2 | 10.86 / 10.88 |
| 150 | 61,000 | 203.1 | 10.86 / 12.41 | 191.2 | 10.86 / 10.88 |
| 180 | 61,000 | 203.1 | 10.86 / 12.46 | 191.2 | 10.86 / 10.87 |
| 210 | 61,000 | 203.1 | 10.86 / 12.47 | 191.5 | 10.86 / 10.87 |
| 240 | 61,000 | 203.1 | 10.86 / 12.51 | 192.1 | 10.86 / 10.88 |
| 270 | 61,000 | 30.0 | 10.86 / 12.52 | 192.9 | 10.86 / 10.88 |
| 299 | 60,000 | 47.7 | 10.68 / 12.29 | 193.3 | 10.68 / 10.70 |

- **Disk did not grow from one sample to the next after 60 s** on either platform, beyond small changes in allocated space on macOS. Each of those samples, to 270 s, had 61,000 rows and 10.9 MiB of data. Between samples the store was larger. It first reached 70,000 rows at the 70th commit, at 69 s, and from then on went from 60,000 to 70,000 rows and back every 10 seconds. Seven full files would be about 12.5 MiB of data, with 14.3 allocated on macOS and 12.5 on Linux. That is calculated from the six files left at the end, not sampled.
- **Memory on macOS did not grow up to 240 s. After that, the samples cannot say.** It was highest at 90 s. It fell from 203.1 MiB at 240 s to 30.0 MiB at 270 s. The cause was not recorded. Resident memory leaves out pages the system has compressed or moved out, so the fall does not show that the process needed less. It could also hide growth. Peak memory cannot show growth either: it was already 275.4 MiB at the first sample, and never rose.
- **Memory on Linux had not clearly stopped growing.** It was flat at 191.2 MiB from 30 s to 180 s, then rose at every sample, to 193.3 MiB at the end. `summarise.py` prints "stops growing: True", because its rule allows the second half to be 5% above the first. The run is too short to say whether the rise goes on.
- **The longest commit** was the 260th on macOS and the 300th on Linux. Each also closed a file and removed one.
- **What this does not show.** The process holds all 300,000 parsed rows throughout, so most of its memory is the fixture. Its peak was reached before the first commit, while Python held the fixture's lines and the parsed rows together. At the first sample, memory in use was already 71.1 MiB (macOS) and 73.9 MiB (Linux) below that peak, so the peak hides the store's own use. No process read the files back: the row counts are the writer's own, and the six files left were listed and then deleted. On 2026-12-08 at about 07:07 UTC, an untimed replay wrote the same 300 commits through the same code on both platforms, and another process read the six files left. Each held 10,000 rows, together positions 240,001 to 300,000 with no error, and each file's size matched the timed run's. This checks the code path, not the timed run's own files. Every 30-second sample fell just after a new file began, with 61,000 rows stored once the store was full. The peak just before a removal, at 70,000 rows, was never sampled. The last sample was at 299 s, after the last commit and the close.

### 4. A killed task (`run.py kill`)

- **Method.** The writer tells its parent each commit's last position with an unbuffered `os.write`. After the first, the parent waits a random time, up to measurement 1's median write time (12.5 ms on macOS, 11.0 ms on Linux), and sends `SIGKILL`. A task that had already told its last commit was run again: none on macOS, 3 on Linux. Another process then opens the store.
- **Results.** All 20 stores opened on each platform, and all 20 held every row told. Each held exactly those rows and no more.
  - **macOS:** 12 of the 20 files ended inside a batch that had not been committed. `StreamReader` returned every whole batch, then failed with `Io error: failed to fill whole buffer`. The other 8 ended between batches and gave no error.
  - **Linux:** all 20 ended between batches and gave no error.
  - A file that ends between batches reads as a normal end of stream, even with no end marker (`reader.rs`, `read_meta_len`). So `StreamReader` alone does not tell such a killed store from a finished one.
- **What a reader must do.** "Hold every row told" counts the batches `StreamReader` returned before any error. The check keeps those batches and stops at the error. A reader that treats the error as a failure of the whole read would not return them as a success. The reader in measurement 5 is written that way, and was run only on finished stores.
- **What this does not show.** Whether a reader can tell a part-written last batch from other damage was not tested. A kill leaves the kernel's cache whole, so this does not test power loss. The check covers the positions, not the other fields' values. Opening reads only the schema; the table also gives the time to open and read everything. The opening process had already read the file once, so these times are from a warm cache. Writing to a killed store again was not tested.

### 5. Reading for a push (`run.py read`)

- **Method.** One process writes a finished 100,000-row store. Then 5 fresh processes each read it with `StreamReader`, turn every row into an owned Rust struct, and hand them on 1,000 at a time. Then the same with a zstd store.
- **Results.** Every run read 100,000 rows in order, and their positions summed to 5,000,050,000.
- **What this does not show.** The file was in the page cache. Nothing was serialised or sent. Reading a store split over several files, as in measurement 3, was not timed.

### 6. Build cost (`run.py build`)

- **Method.** `cargo fetch --locked` runs first, untimed. Then `maturin build --release --locked --offline` is timed with an empty target directory and 18 jobs. "Crates added" are those whose names are not in the repository's `Cargo.lock`.
- **Results.** The builds took 0.6% (macOS) and 0.5% (Linux) of the 45-minute limit in `release-pypi.yml`. Both builds include the optional `zstd` feature. Of the added crates compiled here, 8 come only with it: `zstd`, `zstd-safe`, `zstd-sys`, `cc`, `find-msvc-tools`, `jobserver`, `pkg-config` and `shlex` (read from `Cargo.lock`). The Linux wheel is tagged `manylinux_2_34_aarch64`, not the `manylinux2014` the release uses.
- **Decision 0007's six targets, from documentation and crate source:**
  - Without `zstd`, the Arrow crates and `flatbuffers` are pure Rust. The Arrow crates need Rust 1.88, and the repository pins 1.99.1.
  - The `zstd` feature adds `zstd-sys`, which compiles bundled C sources of zstd 1.6.0 with `cc` (`zstd-sys/build.rs`, lines 275 to 331, and its `Readme.md`). By default it needs no `bindgen`, `cmake` or `pkg-config`, and it hides its C symbols.
  - `x86_64-apple-darwin`, `aarch64-apple-darwin` and `x86_64-unknown-linux-gnu` build with a native C compiler (`maturin-action` `src/index.ts`, lines 30 to 71). No documented obstacle was found.
  - `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl` look the most difficult. They use the `manylinux2014-cross:aarch64` and `rust-musl-cross` images, so the C code needs a working cross or musl C toolchain. The pure-Rust scaffold does not need one today. This is an inference, and none of the three was built.
  - The licences of the Arrow crates, `flatbuffers` and the `zstd` crates are all on `deny.toml`'s allow-list. The spike's lock holds two versions of `syn` (`2.0.119` and `3.0.10`), which `deny.toml` would report as a warning.
- **What this does not show.** Download time, wheel repair and smoke tests are left out. A build without `zstd` was not measured. Both builds ran on the 18-CPU Mac and built only this small module. The release workflow runs on GitHub's `ubuntu-22.04`, `macos-15-intel` and `macos-latest` runners, and builds the whole client. So the percentages do not predict a release build's time.

### Also 1. Stream against Feather (`run.py feather`)

- **Method.** The 100,000-row short task, 5 runs, and the killed task, 20 kills, with `FileWriter`. The kill window is the same as in measurement 4. One Linux task had finished first and was run again.
- **How the two files differ.** Feather puts a 64-byte header (`ARROW1` and zeros) before the same messages. It writes its footer only in `FileWriter::finish`. A finished Feather store was 3,058 bytes larger: the 64-byte header, and 2,994 bytes of footer, footer length and closing `ARROW1`.
- **After a kill, before the footer is written:**

| Reader | macOS | Linux |
| --- | --- | --- |
| Stream file, `StreamReader` | 20 of 20 opened and held every row told; 12 then gave an error on a part-written batch | 20 of 20 opened and held every row told; none gave an error |
| Feather file, `FileReader` | 0 of 20 opened | 0 of 20 opened |
| Feather file, `StreamReader` started after the header | 20 of 20 opened and held every row told; 4 then gave an error on a part-written batch | 20 of 20 opened and held every row told; 1 then gave an error on a part-written batch |

- **What can be recovered.** The normal Feather reader recovers nothing. It looks for the footer first, and fails with `Parser error: Arrow file does not contain correct footer`. The rows are still in the file. This harness got back every row told by skipping the header and reading the rest as a stream. That step is the harness's own code: `arrow-ipc`'s `FileReader` does not do it.
- **What this does not show.** The counts of part-written batches depend on when each kill landed. They do not show that one format is cut more often than the other. The small differences in write time are also within the run's drift: on macOS the same stream case took 12.5 ms in measurement 1 and 15.0 ms in "Also 2", and Feather took 13.6 ms between them. Feather with zstd or with dictionaries, and its random access, were not tested.

### Also 2. Small batches (`run.py batches`)

- **Method.** 100,000 rows in the stream format at `kill`, 5 runs each, at 1, 1,000 and 10,000 rows to a batch, with and without dictionary encoding of the task id and event name.
- **Results.** Sizes were the same in every run and on both platforms.

| Rows to a batch | Dictionary | Bytes per row | Bytes on disk | Dictionary messages | macOS write (ms) | Linux write (ms) |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | no | 1,600.0 | 160,000,584 | 0 | 489.3 | 355.0 |
| 1 | yes | 1,408.1 | 140,808,776 | 21 | 587.0 | 459.1 |
| 1,000 | no | 186.7 | 18,670,728 | 0 | 15.0 | 11.0 |
| 1,000 | yes | 172.6 | 17,263,688 | 2 | 14.7 | 11.7 |
| 10,000 | no | 185.9 | 18,593,288 | 0 | 9.72 | 12.5 |
| 10,000 | yes | 171.9 | 17,192,008 | 2 | 11.6 | 11.9 |

- **What this does not show.** Only the positions were checked. The task ids and event names decoded from the dictionaries were not compared with the fixture. The fixture has 1 task id and 20 event names. More distinct values would mean larger dictionaries, sent more often. Dictionaries with zstd, on `tenant`, with smaller keys, or with `DictionaryHandling::Delta` were not tested.

### Controls (`run.py controls`)

Each control ran 30 times before the measurements and 30 times after. The medians moved by 2 to 3 ms on macOS, upwards, and by 6 to 10 ms on Linux, downwards. Differences of that size between whole-process times may be drift.

## Departures from `STORAGE-MEASUREMENTS.md`, and assumptions

### Departures

1. **The image digest is not in the full run's raw files.** See "Versions and machine".
2. **The second process met a paused writer.** The protocol says "while one process writes". Here the first writer held the store open but was stopped between commits. The write and read attempts used two separate stores, so that the reader did not meet a store the second writer had changed.
3. **Two attempts to write, not one.** Arrow has no means of its own to open a store for a second writer, so both `create_new` and append mode were tried.
4. **Threads were counted twice in each run,** after the open and after the last commit. A thread that lived only inside a commit would be missed. The source of `arrow-ipc 60.2.0`, and of `zstd-sys` without its `zstdmt` feature, starts none.
5. **The last sample in measurement 3 was at 299 s,** not 300 s.
6. **Build time leaves out `cargo fetch`.**
7. **The killed store's opener first reads the whole file** to walk its messages, and only then times the open.
8. **Controls ran twice,** before and after.
9. **A separate process checks each store, except in measurement 3.** It does so after the timed writer exits, so the check is in none of the writer's figures. It checks the positions, not the other fields. In measurement 3 nothing read the files back, though the protocol asks for a check that every row written is there.
10. **Measurement 5 reads from a warm page cache.**
11. **On Linux and macOS, `spawner.py` starts the timed processes,** not `run.py`, for the reason given under "Fixtures and harness".
12. **The driver does not take the timing lock.** The script that starts it does.
13. **The final table holds more than was asked:** the ticket's two extra rows, and the time to open and read every row of a killed store.

### Assumptions

- The Arrow sub-crates are used directly, not through the umbrella `arrow` crate, which re-exports them.
- A kill counts only if it landed before the writer told its last commit. So no counted kill fell after the end marker or footer was written.
- Feather kills use the stream format's median write time as their window. No counted kill fell while a footer was being written.
- Dictionaries use `Int32` keys and the default `Resend`.
- The `power` level syncs the store's own directory, and no directory above it. See "Settings and durability levels" for what that leaves out.

## Not measured

- **x86_64 Linux:** left out by the protocol. The remote x86_64 machine was used only to write and try the harness.
- **musl, x86_64 macOS, free-threaded Python and Rust hosts:** out of scope in the ticket.
- **Query speed, and several tables in a store:** out of scope in the ticket and the protocol.
- **LZ4, other zstd levels, and other buffer, alignment or dictionary settings:** the protocol allows only the default and the ticket's zstd case.
- **Reads from a cold cache:** dropping the cache needs privileges the runs did not have.
- **Real power loss:** it needs hardware that can cut the power.

## Final table

Times are medians in milliseconds, memory and disk are in MiB, and "a / b" is the median and the 95th percentile of 30 runs. Cases with fewer runs give the median alone. "Process" is the whole process as its parent times it. Disk is the size of every file left. Peak memory with 100,000 rows or more written includes parsing the fixture, and can hide the store's own use. `power` assumes that the store's directory is itself already safe from power loss.

| Measurement | macOS (arm64) | Linux (arm64, `python:3.11-bookworm`) |
| --- | --- | --- |
| 1. A short task | **1 row, 1 to a commit, `kill`, 30 runs:** process 17.1 / 17.6; import 0.693 / 0.778; open 0.114 / 0.133; write 0.038 / 0.041; close 0.039 / 0.044; peak 19.0 / 19.1 MiB; threads 1; disk 0.002 MiB (2,184 bytes)<br>**1 row, 1 to a commit, `power`, 30 runs:** process 28.6 / 32.1; import 0.693 / 0.742; open 4.08 / 7.09; write 3.86 / 3.98; close 3.50 / 4.05; peak 19.0 / 19.1 MiB; threads 1; disk 0.002 MiB (2,184 bytes)<br>**1,000 rows, 1,000 to a commit, `kill`, 30 runs:** process 18.5 / 20.0; import 0.705 / 0.779; open 0.122 / 0.136; write 0.178 / 0.199; close 0.078 / 0.333; peak 20.0 / 20.2 MiB; threads 1; disk 0.18 MiB (188,680 bytes)<br>**1,000 rows, 1,000 to a commit, `power`, 30 runs:** process 29.8 / 33.5; import 0.714 / 0.776; open 4.00 / 5.14; write 3.92 / 4.05; close 3.85 / 4.13; peak 20.0 / 20.2 MiB; threads 1; disk 0.18 MiB (188,680 bytes)<br>**100,000 rows, 1,000 to a commit, `kill`, 30 runs:** process 118.5 / 124.9; import 1.95 / 2.09; open 0.127 / 0.141; write 12.5 / 13.2; close 0.082 / 0.120; peak 103.0 / 103.1 MiB; threads 1; disk 17.81 MiB (18,670,728 bytes)<br>**100,000 rows, 1,000 to a commit, `power`, 30 runs:** process 517.8 / 522.8; import 1.97 / 2.08; open 5.44 / 6.25; write 401.8 / 405.7; close 3.58 / 4.13; peak 103.1 / 103.2 MiB; threads 1; disk 17.81 MiB (18,670,728 bytes)<br>**1,000 rows, 1 to a commit, `kill`, 5 runs:** process 23.9; import 0.717; open 0.128; write 5.13; close 0.116; peak 20.3 MiB; threads 1; disk 1.53 MiB (1,600,584 bytes)<br>**1,000 rows, 1 to a commit, `power`, 5 runs:** process 3,354; import 0.697; open 5.40; write 3,322; close 3.13; peak 20.1 MiB; threads 1; disk 1.53 MiB (1,600,584 bytes)<br>**100,000 rows, 10,000 to a commit, `kill`, 5 runs:** process 114.9; import 0.930; open 0.132; write 8.66; close 0.079; peak 103.1 MiB; threads 1; disk 17.73 MiB (18,593,288 bytes)<br>**100,000 rows, 10,000 to a commit, `power`, 5 runs:** process 171.4; import 0.928; open 5.47; write 55.3; close 3.15; peak 103.0 MiB; threads 1; disk 17.73 MiB (18,593,288 bytes)<br>**100,000 rows, 1,000 to a commit, `kill`, zstd, 5 runs:** process 155.2; import 1.91; open 0.135; write 46.7; close 0.278; peak 102.8 MiB; threads 1; disk 5.71 MiB (5,990,216 bytes) | **1 row, 1 to a commit, `kill`, 30 runs:** process 10.2 / 11.5; import 0.230 / 0.268; open 0.049 / 0.059; write 0.026 / 0.036; close 0.004 / 0.005; peak 10.9 / 10.9 MiB; threads 1; disk 0.002 MiB (2,184 bytes)<br>**1 row, 1 to a commit, `power`, 30 runs:** `fsync` inside the VM, not shown to reach the Mac's drive; process 11.3 / 14.7; import 0.218 / 0.248; open 0.727 / 1.29; write 0.404 / 1.30; close 0.357 / 1.23; peak 10.9 / 10.9 MiB; threads 1; disk 0.002 MiB (2,184 bytes)<br>**1,000 rows, 1,000 to a commit, `kill`, 30 runs:** process 11.2 / 12.6; import 0.251 / 0.372; open 0.049 / 0.066; write 0.174 / 0.204; close 0.005 / 0.006; peak 12.1 / 12.1 MiB; threads 1; disk 0.18 MiB (188,680 bytes)<br>**1,000 rows, 1,000 to a commit, `power`, 30 runs:** `fsync` inside the VM, not shown to reach the Mac's drive; process 14.5 / 18.5; import 0.299 / 0.457; open 0.947 / 1.22; write 1.05 / 1.29; close 0.408 / 1.48; peak 12.1 / 12.1 MiB; threads 1; disk 0.18 MiB (188,680 bytes)<br>**100,000 rows, 1,000 to a commit, `kill`, 30 runs:** process 129.5 / 135.4; import 1.58 / 1.72; open 0.057 / 0.076; write 11.0 / 11.5; close 0.009 / 0.014; peak 94.4 / 94.4 MiB; threads 1; disk 17.81 MiB (18,670,728 bytes)<br>**100,000 rows, 1,000 to a commit, `power`, 30 runs:** `fsync` inside the VM, not shown to reach the Mac's drive; process 194.7 / 220.3; import 1.51 / 1.77; open 3.16 / 5.22; write 74.2 / 90.5; close 0.349 / 0.988; peak 94.4 / 94.4 MiB; threads 1; disk 17.81 MiB (18,670,728 bytes)<br>**1,000 rows, 1 to a commit, `kill`, 5 runs:** process 16.4; import 0.389; open 0.056; write 3.64; close 0.009; peak 11.8 MiB; threads 1; disk 1.53 MiB (1,600,584 bytes)<br>**1,000 rows, 1 to a commit, `power`, 5 runs:** `fsync` inside the VM, not shown to reach the Mac's drive; process 461.6; import 0.297; open 0.907; write 446.9; close 0.349; peak 11.8 MiB; threads 1; disk 1.53 MiB (1,600,584 bytes)<br>**100,000 rows, 10,000 to a commit, `kill`, 5 runs:** process 126.6; import 0.401; open 0.056; write 12.0; close 0.009; peak 94.4 MiB; threads 1; disk 17.73 MiB (18,593,288 bytes)<br>**100,000 rows, 10,000 to a commit, `power`, 5 runs:** `fsync` inside the VM, not shown to reach the Mac's drive; process 143.3; import 0.380; open 0.782; write 25.8; close 0.248; peak 94.4 MiB; threads 1; disk 17.73 MiB (18,593,288 bytes)<br>**100,000 rows, 1,000 to a commit, `kill`, zstd, 5 runs:** process 166.4; import 1.46; open 0.055; write 53.4; close 0.010; peak 94.4 MiB; threads 1; disk 5.71 MiB (5,990,216 bytes) |
| 2. Several tasks | **1 at once, 3 runs:** first start to last exit 122.3<br>**4 at once, 3 runs:** first start to last exit 161.8<br>**8 at once, 3 runs:** first start to last exit 231.0<br>**Second process, to write a new store, while the first is paused between commits with the store open:** `FileExistsError: File exists (os error 17)`<br>**Second process, to write in append mode, while the first is paused between commits with the store open:** succeeds and reports 1,000 rows; a reader then gets the first writer's 50,000 rows and `Expected a record batch, but found a schema`; the first writer resumes and overwrites the second writer's rows, with no error; the store ends with the first writer's 100,000 rows only<br>**Second process, only to read, while the first is paused between commits with the store open:** opens and gets all 50,000 rows committed so far, with no error | **1 at once, 3 runs:** first start to last exit 127.1<br>**4 at once, 3 runs:** first start to last exit 147.3<br>**8 at once, 3 runs:** first start to last exit 157.2<br>**Second process, to write a new store, while the first is paused between commits with the store open:** `FileExistsError: File exists (os error 17)`<br>**Second process, to write in append mode, while the first is paused between commits with the store open:** succeeds and reports 1,000 rows; a reader then gets the first writer's 50,000 rows and `Expected a record batch, but found a schema`; the first writer resumes and overwrites the second writer's rows, with no error; the store ends with the first writer's 100,000 rows only<br>**Second process, only to read, while the first is paused between commits with the store open:** opens and gets all 50,000 rows committed so far, with no error |
| 3. A long-lived process | **Memory:** does not grow up to 240 s, then not known; 204.3 at the start, highest sample 205.1 at 90 s, 203.1 at 240 s, 30.0 at 270 s, 47.7 at the end; peak 275.4 MiB, reached while parsing<br>**Disk:** no growth between samples after 60 s; from then to 270 s, each with 61,000 rows, 10.86 to 10.87 MiB of data, 12.36 to 12.54 allocated; the most, at 70,000 rows, was not sampled<br>**Commit, removals included:** median 0.199, longest 1.42 | **Memory:** not clearly stopped; 190.6 at the start, 191.2 from 30 s to 180 s, then rising at each sample to 193.3 at the end; peak 264.5 MiB, reached while parsing<br>**Disk:** no growth between samples after 60 s; from then to 270 s, each with 61,000 rows, 10.86 to 10.87 MiB of data, 10.87 to 10.88 allocated; the most, at 70,000 rows, was not sampled<br>**Commit, removals included:** median 0.444, longest 3.38 |
| 4. A killed task (stream, 20 kills) | 20 of 20 open; 20 of 20 hold every row told; longest open 0.073, longest open and read of every row 2.27; 12 end in an error on a part-written batch | 20 of 20 open; 20 of 20 hold every row told; longest open 0.053, longest open and read of every row 4.06; 0 end in an error on a part-written batch |
| 5. Reading for a push | **Uncompressed, 5 runs:** read 11.8; process 30.3; peak 19.6 MiB<br>**zstd, 5 runs:** read 23.6; process 41.5; peak 20.1 MiB | **Uncompressed, 5 runs:** read 13.7; process 23.8; peak 11.4 MiB<br>**zstd, 5 runs:** read 25.8; process 36.1; peak 11.7 MiB |
| 6. Build cost | clean build 15,574 (0.6% of 45 minutes), on this 18-CPU Mac and with `zstd`; wheel 1.30 MiB (1,361,978 bytes); crates added 60 in the lock, of which 35 compiled here | clean build 14,093 (0.5% of 45 minutes), on this 18-CPU Mac and with `zstd`; wheel 1.55 MiB (1,627,226 bytes); crates added 60 in the lock, of which 34 compiled here |
| Also 1. Stream against Feather | **Feather, 100,000 rows, 1,000 to a commit, `kill`, 5 runs:** process 123.0; import 1.85; open 0.124; write 13.6; close 0.119; peak 102.9 MiB; threads 1; disk 17.81 MiB (18,673,786 bytes)<br>**Killed, `FileReader`:** 0 of 20 open; 0 of 20 hold every row told; longest failed open 0.062; no rows recovered<br>**Killed, `StreamReader` after the header:** 20 of 20 open; 20 of 20 hold every row told; longest open 0.092, longest open and read of every row 2.01; 4 end in an error on a part-written batch | **Feather, 100,000 rows, 1,000 to a commit, `kill`, 5 runs:** process 121.7; import 1.42; open 0.058; write 10.5; close 0.018; peak 94.2 MiB; threads 1; disk 17.81 MiB (18,673,786 bytes)<br>**Killed, `FileReader`:** 0 of 20 open; 0 of 20 hold every row told; longest failed open 0.014; no rows recovered<br>**Killed, `StreamReader` after the header:** 20 of 20 open; 20 of 20 hold every row told; longest open 0.061, longest open and read of every row 3.63; 1 end in an error on a part-written batch |
| Also 2. Small batches | Bytes per row, without / with dictionary encoding:<br>**1 to a batch:** 1,600.0 / 1,408.1<br>**1,000 to a batch:** 186.7 / 172.6<br>**10,000 to a batch:** 185.9 / 171.9 | Bytes per row, without / with dictionary encoding:<br>**1 to a batch:** 1,600.0 / 1,408.1<br>**1,000 to a batch:** 186.7 / 172.6<br>**10,000 to a batch:** 185.9 / 171.9 |
| Controls | **Parse, before, 30 runs:** process 105.7 / 115.3; peak 101.3 / 101.3 MiB<br>**Parse and write, before, 30 runs:** process 110.1 / 114.0; peak 101.7 / 101.9 MiB<br>**Parse, after, 30 runs:** process 108.7 / 114.3; peak 101.3 / 101.5 MiB<br>**Parse and write, after, 30 runs:** process 112.1 / 123.1; peak 101.7 / 102.2 MiB | **Parse, before, 30 runs:** process 118.2 / 124.0; peak 93.5 / 93.5 MiB<br>**Parse and write, before, 30 runs:** process 126.7 / 135.7; peak 93.8 / 93.9 MiB<br>**Parse, after, 30 runs:** process 112.0 / 116.7; peak 93.5 / 93.5 MiB<br>**Parse and write, after, 30 runs:** process 117.2 / 124.7; peak 93.8 / 93.9 MiB |
