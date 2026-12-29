# Experiment Plan (`repro/g9`)

This plan covers cards `k05` and `k06` and is committed and pushed before any experiment is built or run.

## Shared Infrastructure and Logging

- **Toolchain:** Rust `1.99.1` via `rust-toolchain.toml`.
- **Workspace isolation:** `k05/` and `k06/` are independent Cargo crates, each with its own `[workspace]` table and committed `Cargo.lock`.
- **Raw log wrapper (`scripts/run_logged.sh`):** One POSIX shell script runs every measurement command and saves its complete, unedited stdout and stderr under `logs/k05/` and `logs/k06/`. Each log starts with:
  - exact command line
  - git commit SHA (and clean/dirty status)
  - UTC and local date/time
  - OS and kernel (`uname -a`)
  - CPU model and logical core count (Linux `/proc/cpuinfo` & `nproc`; macOS `sysctl`)
  - total memory (Linux `/proc/meminfo` / `free -h`; macOS `sysctl hw.memsize`)
  - starting load average (Linux `/proc/loadavg`; macOS `sysctl vm.loadavg`)
  - `rustc --version`
  and ends with:
  - exit code
  - ending load average
  - end timestamp
- **One measurement at a time:** No unrelated background tasks or builds run during timed measurements. Only load explicitly requested by `k05` Part C runs during Part C, and it is started, logged, stopped, and cleaned up by the harness itself.
- **macOS (Apple silicon) portability:** Both `k05` and `k06` will compile and run on macOS (`aarch64-apple-darwin`) as well as Linux (`x86_64-unknown-linux-gnu`), with single-command entry points (`./k05/run.sh` and `./k06/run.sh`) listed in `MAC.md`, using only Rust and the crates named in each card, writing only inside each card's directory or the system temporary directory, and cleaning up all temporary files on exit.

---

## Card `k05`: One commit per batch, or many batches per commit

### Question

When a writer thread puts Arrow batches into DuckDB, how does total time compare between committing every batch by itself (`per-batch`) and gathering batches into larger commits (`gathered`), and what does the difference depend on?

### Experimental Design

- **Crates (exact):**
  - `duckdb = "=1.20001.0"` with features `["bundled", "appender-arrow", "vtab-arrow"]`
  - `crossbeam-channel = "=0.5.17"`
  - `libc = "0.2"` (pinned in `k05/Cargo.lock`, used only for portable `getloadavg`)
  - Arrow types come from `duckdb::arrow` so the Arrow version matches `duckdb` exactly.
  - Release build (`--release`).
- **Workload (built once before timing starts):**
  - 500 Arrow `RecordBatch`es × 1,000 rows = 500,000 rows total.
  - Table DDL and non-null Arrow schema:
    - `event_id BIGINT NOT NULL` (`Int64`, sequential `0..500_000`)
    - `ts_us BIGINT NOT NULL` (`Int64`, `1_700_000_000_000_000 + event_id * 100`)
    - `val BIGINT NOT NULL` (`Int64`, deterministic `(event_id * 7 + 13) % 1_000_003`, bounded so `SUM(val)` never overflows `BIGINT` and serves as an exact row-content checksum)
    - `tag VARCHAR NOT NULL` (`Utf8`, 10 ASCII chars `"tag_000000"`..`"tag_000255"`, 256 distinct values, `(event_id % 256)`)
    - `producer_id VARCHAR NOT NULL` (`Utf8`, 10 ASCII chars `"prod_00000"`..`"prod_00003"`, 4 distinct values, `(event_id % 4)`)
    - `ingested_at_us BIGINT NOT NULL` (`Int64`, `ts_us + 500`)
  - Cloned `Vec<RecordBatch>` handles (`Arc` refcount clones) are handed to the producer before the barrier so batch construction is never inside the timed window.
- **Database lifecycle per measurement:**
  - Fresh `.duckdb` file in a per-run directory inside the system temporary directory (same filesystem as Part C disk-sync files; filesystem type logged).
  - Before starting the clock: open `Connection::open(&db_path)`, create table `events`, apply Part B setting (`SET fsync_mode = 'FULL'`) when in Part B, and query/log active settings (`version()`, `fsync_mode`, `checkpoint_threshold` / `wal_autocheckpoint` as supported by DuckDB `1.20001.0`).
  - Producer thread and writer thread synchronize on a `std::sync::Barrier(2)`. The monotonic clock starts immediately as the barrier releases.
  - Producer sends all 500 batches over `crossbeam_channel::bounded::<RecordBatch>(64)` and drops the sender.
  - Writer thread:
    - **Per-batch:** For each received batch, opens a transaction (`conn.transaction()`), creates an `Appender` on `"events"`, calls `append_record_batch(batch)`, records `t_fc = Instant::now()`, calls `app.flush()`, drops the `Appender`, calls `tx.commit()`, and records `t_fc.elapsed()`.
    - **Gathered:** Blocks on `rx.recv()` for the first batch of a group, records `first_at = Instant::now()`, and drains further batches into a local `Vec<RecordBatch>` using `rx.recv_deadline(first_at + 250 ms)` until `rows >= 122_880`, the 250 ms deadline expires, or the channel disconnects. Then opens one transaction, creates an `Appender`, calls `append_record_batch` for each batch in the group, records `t_fc = Instant::now()`, calls `app.flush()`, drops the `Appender`, calls `tx.commit()`, and records `t_fc.elapsed()`.
  - After the channel drains and the final commit finishes, the writer records diagnostic pre-close file sizes (`.duckdb` and `.duckdb.wal`) and calls `conn.close()` inside the timed window.
  - Clock stops right after `conn.close()` returns `Ok(())`.
  - **Post-clock verification:** Reopen the database file on disk and execute:
    `SELECT COUNT(*), MIN(event_id), MAX(event_id), COUNT(DISTINCT tag), COUNT(DISTINCT producer_id), SUM(val) FROM events`
    Assert exact match (`500_000`, `0`, `499_999`, `256`, `4`, exact expected sum). Delete the database file and any `.wal` / `.tmp` files afterwards.
- **Parts:**
  - **Part A (baseline):** DuckDB default settings.
  - **Part B:** `SET fsync_mode = 'FULL'` on the connection before timing starts.
  - **Part C (exploratory):** Same as A, while child processes spawned by the `k05` binary keep the machine busy:
    - 1 CPU-spinner child process with `N_cores` threads (`std::thread::available_parallelism()`) executing non-optimizable integer math (`black_box`).
    - 4 disk-syncer child processes, each writing 64 KiB chunks into its own bounded 16 MiB file on the same filesystem as the DuckDB files (rewinding to offset 0 at 16 MiB) and calling `File::sync_all()` after each chunk.
    - 1.5 s warm-up after spawning load processes before starting Run 1 of Part C.
    - All load child processes are terminated and reaped and their files deleted via a RAII guard immediately after Part C finishes.
  - **Part A-after-C:** Measure Part A again right after Part C load stops and cleans up.
- **Repetitions and ordering:**
  - Each run is a paired comparison of `per-batch` and `gathered`, alternating which mode runs first (odd runs: `per-batch` first; even runs: `gathered` first).
  - Load average is recorded before and after every single measurement and every run.
  - **Part A:** 10 paired runs.
  - **Part B:** 5 paired runs.
  - **Part C:** 5 paired runs.
  - **Part A-after-C:** 10 paired runs.
  - **Controls:** 3 paired runs of negative control, 3 paired runs of positive control.

### Controls for `k05`

1. **Negative control (effect must be absent — A/A identical mode):**
   - Run the exact paired harness, channel, barrier, and timing code comparing `per-batch` vs `per-batch` (arm 1 vs arm 2, alternating) on fresh on-disk DBs under default settings (3 paired runs).
   - **What it must show:** Total-time ratio `arm1 / arm2` centered near `1.0` (e.g., within `0.85..1.15`) and matching median flush-and-commit times, confirming the harness and ordering introduce no systematic asymmetry.
2. **Positive control (effect must be present — synthetic per-commit cost):**
   - Run `per-batch` (500 commits) vs `gathered` (5 commits) with an explicit `std::thread::sleep(Duration::from_millis(2))` injected inside the flush-and-commit timed section of every commit (3 paired runs).
   - **What it must show:**
     - `per-batch` commits = 500, `gathered` commits = 5.
     - Median flush-and-commit time increases by ~`2.0 ms` in both modes compared to uninjected Part A.
     - `per-batch` total time increases by ~`1,000 ms` vs ~`10 ms` for `gathered`, yielding a total-time ratio clearly `>> 1.0`.
3. **Persistence / integrity control:**
   - Verify an empty table returns `0` rows before writes and every committed measurement returns exact `500,000` rows, exact `event_id` bounds, exact distinct cardinalities, and exact `SUM(val)` after closing and reopening the database file.

### Decision Criteria (Which Result Answers Which Way)

- **Per-batch is substantially slower than gathered:** Paired `per-batch / gathered` ratios are consistently `> 1.1` across runs with spread above `1.0`, driven by per-commit flush-and-commit cost multiplied by ~100× more commits (500 vs 5).
- **Per-batch and gathered perform similarly:** Paired ratios cluster around `1.0` (e.g., `0.9..1.1`) with spread straddling `1.0`, indicating commit count is minor compared to Arrow-to-DuckDB append and close/checkpoint work.
- **Gathered is slower than per-batch:** Paired ratios are consistently `< 0.9` with spread below `1.0`, indicating gathering/timeout/large-transaction overhead outweighs fewer commits.
- **"It depends":** The ratio changes qualitatively across parts — for example, small/moderate under default settings (Part A), dramatically larger under `fsync_mode = 'FULL'` (Part B) or disk+CPU contention (Part C), and returning to baseline in Part A-after-C — showing the difference depends on durability sync mode and/or concurrent disk/CPU contention.
- **"I could not tell":** High run-to-run noise causes ratios to span widely across `1.0` without clear separation, or `SET fsync_mode = 'FULL'` fails/errors in DuckDB `1.20001.0`.

### Planned Doubt-Your-Own-Result Checks (`k05`)

- Log phase breakdowns per measurement (append time, flush-only time, commit-only time, flush+commit median & p95, `conn.close()` time, commit count, trigger breakdown: row-threshold vs 250 ms timeout vs EOF, pre-close `.duckdb` and `.wal` sizes) to see whether `conn.close()` checkpointing or appender creation masks or explains the difference.
- Verify DuckDB settings actually changed between Part A and Part B by querying `duckdb_settings()` (or `current_setting('fsync_mode')`) and logging the raw result.
- Run a targeted diagnostic check comparing creating `Appender` inside each transaction vs reusing `Appender` (if DuckDB permits it) to check whether `conn.appender("events")` creation overhead contributes meaningfully to per-batch cost.
- Check filesystem type and mount options of the DB directory (`df -T` / `mount` on Linux).

---

## Card `k06`: Two ways of moving Arrow batches over a Unix socket

### Question

When a producer process sends Arrow record batches to a consumer process on the same machine — either as bytes through a Unix `SOCK_STREAM` socket (`stream`) or as shared memory whose file descriptor is passed via `SCM_RIGHTS` (`descriptor`) — what throughput (MB/s, `10^6` bytes of column data per second) does each reach, and how do they compare at different socket buffer sizes?

### Experimental Design

- **Crates (exact):**
  - `arrow-array = "=60.2.0"`
  - `arrow-buffer = "=60.2.0"`
  - `arrow-data = "=60.2.0"`
  - `arrow-ipc = "=60.2.0"`
  - `arrow-schema = "=60.2.0"`
  - `arrow-select = "=60.2.0"`
  - `libc = "0.2"` (pinned in `k06/Cargo.lock`)
  - Release build (`--release`).
- **Processes:**
  - Single binary `k06` supporting `--role runner`, `--role consumer`, and `--role producer`. Each measurement spawns two separate OS processes (one producer, one consumer) communicating over a fresh Unix domain socket under a per-run directory in the system temporary directory (short path to stay well under macOS's 104-byte `sun_path` limit).
- **Batch and data volume:**
  - Non-null schema: `col_i64: Int64` (8 B/row) and `col_f64: Float64` (8 B/row) = 16 bytes of column data per row.
  - Deterministic non-zero values: `col_i64[i] = (i as i64).wrapping_mul(31).wrapping_add(7)`, `col_f64[i] = (i as f64) * 1.25 + 0.5`.
  - Two batch sizes:
    - `64 KiB` (`4,096` rows): `16,384` timed batches = `1,073,741,824` bytes (`1 GiB`) of column data (+ 1 uncounted warm-up batch).
    - `1 MiB` (`65,536` rows): `1,024` timed batches = `1,073,741,824` bytes (`1 GiB`) of column data (+ 1 uncounted warm-up batch).
  - Prebuilt once in the producer before warm-up. For every send, encoded anew to Arrow IPC stream format with 64-byte alignment (`IpcWriteOptions::try_new(64, false, MetadataVersion::V5)`) via `StreamWriter::try_new_with_options` into a reusable `Vec<u8>`.
- **Transports:**
  - **Stream (`stream`):**
    - Producer sends an 8-byte little-endian payload length prefix plus the encoded IPC bytes using `writev` (handling partial writes and `EINTR`).
    - Consumer reads the 8-byte length, allocates a fresh 64-byte-aligned heap buffer (`std::alloc::alloc` with `Layout::from_size_align(len, 64)`), reads the exact `len` bytes directly into that buffer via a `libc::read` loop (avoiding redundant zero-fill before overwriting), wraps it in `arrow_buffer::Buffer::from_custom_allocation`, and decodes in place with `arrow_ipc::reader::StreamDecoder::new().with_require_alignment(true)`.
  - **Descriptor (`descriptor`):**
    - For each batch, producer creates a fresh shared-memory object:
      - Linux: `libc::memfd_create("k06", libc::MFD_CLOEXEC)`
      - macOS: `libc::shm_open("/k06_<pid>_<seq>", O_RDWR | O_CREAT | O_EXCL, 0o600)` (name < 26 chars, well under macOS's 31-byte limit) followed immediately by `libc::shm_unlink`
    - Producer calls `ftruncate(fd, len)`, maps `PROT_READ | PROT_WRITE` (`MAP_SHARED`), copies the encoded IPC bytes into the mapping, unmaps (`munmap`), sends a 16-byte header (`len: u64 LE`, `seq: u64 LE`) alongside the fd via `sendmsg` (`SCM_RIGHTS`), and immediately closes `fd`.
    - Consumer calls `recvmsg` to receive the 16-byte header + `fd` (verifying no `MSG_CTRUNC` and exact 1 fd, handling short payload reads safely), maps it `PROT_READ` (`MAP_SHARED`), closes `fd` immediately, wraps `(ptr, len)` in an `MmapAllocation` whose `Drop` calls `munmap`, constructs `arrow_buffer::Buffer::from_custom_allocation`, and decodes in place with `StreamDecoder::new().with_require_alignment(true)`. Dropping the `RecordBatch` drops the `Buffer` and executes `munmap`.
- **Two ways of reading (and checksum):**
  - **`sparse` (touch one row in every 4 KiB of column data):** Since 1 row = 16 bytes of column data, 4 KiB of column data = 256 rows. Consumer reads `col_i64[i]` and `col_f64[i].to_bits()` at `i = 0, 256, 512, ...` (touching every 2 KiB of each column, hence every 4 KiB Linux page and every 16 KiB macOS page of both columns).
  - **`all` (read every value):** Consumer iterates over all rows `0..num_rows`, reading every `col_i64[i]` and `col_f64[i].to_bits()`.
  - Both modes accumulate a `u64` `wrapping_add` checksum across all timed batches (which cannot cancel across even batch counts) and assert exact equality with the independently precomputed expected checksum.
- **Timing boundary:**
  - After connecting and setting/reading `SO_SNDBUF` and `SO_RCVBUF` on both ends, producer sends 1 warm-up batch; consumer receives, decodes, reads, and drops it.
  - Consumer then starts its monotonic `Instant::now()` clock and writes a 1-byte `GO` signal back on the Unix socket.
  - Producer receives `GO` and immediately sends all timed batches with no pauses.
  - Consumer receives, decodes, reads, and explicitly drops every batch (ensuring final `munmap` / free completes). Immediately after dropping the last batch, consumer stops its clock, sends a 1-byte `DONE` signal so producer exits cleanly, verifies the checksum, and reports elapsed time and `MB/s = 1073.741824 / elapsed_secs`.
- **Socket buffers (`SO_SNDBUF` and `SO_RCVBUF`):**
  - Always call `getsockopt` on BOTH producer and consumer to report all 4 granted buffer sizes (`prod_snd`, `prod_rcv`, `cons_snd`, `cons_rcv`).
  - **Part A:** Stream asks for 4 MiB (`4_194_304`), Descriptor asks for 32 KiB (`32_768`).
  - **Part B:** Both ask for 32 KiB (`32_768`).
  - **Part C:** Stream left at system default (no `setsockopt` for `SO_SNDBUF`/`SO_RCVBUF`); Descriptor also run at system default in alternating pairs for symmetry, with Stream-default cells clearly reported on their own as well.
- **Repetitions and ordering:**
  - **Part A:** 6 runs × 4 cells (`64KiB/sparse`, `64KiB/all`, `1MiB/sparse`, `1MiB/all`) × 2 transports = 48 measurements.
  - **Part B:** 6 runs × 4 cells × 2 transports = 48 measurements.
  - **Part C:** 6 runs × 4 cells × 2 transports = 48 measurements.
  - Transports alternate on every cell and the starting transport flips between runs and cells so neither transport systematically goes first.
  - **Controls:** Structural self-tests + 3 runs of A/A negative control + 3 runs of positive control.

### Controls for `k06`

1. **Structural correctness & zero-copy controls (deterministic assertions):**
   - **In-place decoding proof:** For both `stream` and `descriptor`, assert that the raw data pointers of decoded `col_i64` and `col_f64` lie strictly within `[backing_ptr, backing_ptr + backing_len)`.
   - **Alignment enforcement proof:** Construct a misaligned copy (shifted by +1 byte) and assert `StreamDecoder::with_require_alignment(true)` returns `Err(...)`.
   - **Unmap-on-drop proof:** Track an atomic counter inside `MmapAllocation::drop`; assert count does not increment while `RecordBatch` is alive, increments immediately upon `drop(batch)`, and equals total batches received at end of measurement.
   - **Checksum integrity proof:** Assert exact match against expected checksum for both `sparse` and `all`, and verify expected checksums are distinct and non-zero.
2. **Negative control (effect must be absent — A/A same transport):**
   - Run 3 runs × 4 cells comparing `stream` (4 MiB) vs `stream` (4 MiB) in alternating pairs.
   - **What it must show:** Paired throughput ratios centered near `1.0` (e.g., `0.90..1.10`) and roughly balanced pair wins, proving process launching, warm-up, and alternation do not bias one arm.
3. **Positive control (effect must be present — synthetic per-batch throttle):**
   - Run 3 runs comparing normal `stream` (4 MiB) vs throttled `stream` (4 MiB) with a deliberate synthetic slowdown (`50 µs` sleep per batch on `64 KiB` batches = `+819 ms`; 8× extra full-buffer copy per batch on `1 MiB` batches).
   - **What it must show:** Normal arm wins 100% of like-for-like pairs (`12/12`) with a clear, predictable throughput drop on the throttled arm, proving the harness detects genuine transport/work differences and that the compiler cannot optimize away memory reads/copies.

### Decision Criteria (Which Result Answers Which Way)

- **Descriptor faster than Stream (or vice versa):** Consistent throughput advantage across runs in the same `(part, batch_size, read_mode)` cell and lopsided pair win counts (e.g., ≥ 5/6 runs per cell, or clear majority of 24 pairs in Part A / Part B).
- **Depends on batch size, read mode, or socket buffer size:** e.g., Stream wins at 64 KiB (where per-batch `memfd` + `mmap` + `munmap` + `SCM_RIGHTS` overhead is amortized over only 64 KiB) while Descriptor wins at 1 MiB (or vice versa); or Stream degrades substantially at 32 KiB (Part B) vs 4 MiB (Part A) / default (Part C) so the winner flips or gap shifts between A and B.
- **1,000 MB/s threshold:** Directly count how many individual timed cells across runs achieve `>= 1,000.0 MB/s` (per transport and per part/cell).
- **"I could not tell":** Wide run-to-run variance causing pair wins to split near 50/50 with overlapping distributions across all cells.

### Planned Doubt-Your-Own-Result Checks (`k06`)

- **Encode & read ceiling diagnostic:** Measure standalone single-process Arrow IPC encoding rate and array reading rate (no IPC transport at all) to determine how much of total time is IPC transport vs Arrow encoding/reading.
- **Linux `memfd` write vs `mmap+memcpy+munmap` diagnostic:** Since macOS `shm_open` requires `mmap+memcpy+munmap`, the main cross-platform implementation uses `ftruncate + mmap + memcpy + munmap` on both OSes. On Linux, run a separate diagnostic comparison using `write()` into `memfd` instead of producer `mmap+memcpy+munmap` to test whether that choice materially alters Descriptor throughput or the Stream-vs-Descriptor comparison.
- **Verify granted vs requested buffer sizes:** Inspect kernel doubling (`2×` on Linux) and capping (`rmem_max`/`wmem_max`) so any discrepancy between requested and granted buffers is explicitly accounted for.
