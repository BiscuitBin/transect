# Prototype 5 Findings: Decoupled DuckDB Writer (`Appender` vs. `arrow()` SQL + Coalescing + Dead-Letter)

## Summary (manager)

This section and **Local macOS results (manager)** were written by the manager (Claude Fable 5.2), who reran every test on macOS. The builder (agy, `gemini-4-neon-xhigh`) wrote the rest from its remote Linux runs. Every figure below is labelled with where it was measured:

- **measured (remote Linux)**: the builder's runs at `7adf335` on a 4-core Xeon KVM guest; raw logs in [`runs/linux/`](runs/linux/). The manager recomputed the min / median / max from those logs and they match the tables in this file.
- **measured (local macOS)**: the manager's runs at `d088df2` on an Apple M5 Pro; raw logs in [`runs/macos/`](runs/macos/). `d088df2` has the same code as `7adf335`; it adds only this file and the Linux logs.
- **read**: taken from the pinned crate source or the bundled DuckDB `v2.0.1` source, with the file named.

Each range covers ten runs per machine: five with the prompt's command and five with `--test-threads=1`.

| Hypothesis | Verdict | Measured (remote Linux) | Measured (local macOS) |
|---|---|---|---|
| 1. A bounded channel keeps upstream enqueue under 1 ms while DuckDB flushes and checkpoints | **Held, within a limit** | `send()` p99 0.0007–0.0061 ms while a `FORCE CHECKPOINT` took 791–949 ms | `send()` p99 0.0021–0.0041 ms while a `FORCE CHECKPOINT` took 230–321 ms |
| 1, the limit: the channel must have room for everything that arrives during the pause | **Demonstrated** | capacity 16: the channel filled and one `send()` blocked 959–1,033 ms | capacity 16: the channel filled and one `send()` blocked 241–299 ms |
| 2a. Coalescing gives more than 5x over per-batch commits (positional appender) | **Partly: it depends on what a commit costs** | 8.46x–9.75x | 2.94x–3.24x with DuckDB's default `fsync_mode` in the ten committed runs (3.21x–5.78x in five later scratch runs under heavy machine load, see macOS section 5); 15.63x–17.41x with `fsync_mode = FULL` |
| 2a, same question for the Arrow SQL `BY NAME` backend | **Not held on either machine as a rule** | 4.48x–5.14x (above 5x in one run of ten) | 1.86x–2.10x |
| 2b. An explicit `flush()` catches constraint violations, the bad batch goes to a dead-letter file, valid batches are kept | **Held for the cases tested** | all assertions pass in all ten runs | all assertions pass in all ten runs |

What qualifies each verdict:

- **Hypothesis 1** was tested with one finite pause. Sustained arrival faster than the writer drains was not tested.
- **Hypothesis 2a** turns on the cost of a commit. On macOS, DuckDB's default `fsync_mode = STANDARD` does not call `F_FULLFSYNC` (read: `duckdb/src/common/local_file_system.cpp`, `LocalFileSystem::FileSync`), a per-batch commit takes about 0.5 ms (measured, local macOS), and coalescing saves little. That holds for the runs listed in this file, on a lightly loaded machine: in five later scratch runs under heavy load from other sessions the same commit slowed to as much as 1.34 ms and the gain reached 5.78x (measured, local macOS; macOS section 5). With `fsync_mode = FULL` the same commit takes about 4 ms and the gain passes 15x. On the Linux guest a commit takes about 9 ms in either mode.
- **Hypothesis 2b**: the error is not always raised by `flush()`. In a window above the appender's 204,800-row auto-flush point, with the bad batch before that point, `append_record_batch` raises it (measured on both machines). An appender dropped without `flush()` loses a bad batch silently: `tx.commit()` returns `Ok(())` and no rows are stored (measured on both machines).
- The tested cases are flat `Int64` and `Utf8` columns, `CHECK` and `NOT NULL` violations, one to three bad batches per window, one writer, and a fresh dead-letter directory. See **Untested Limitations** for what the writer does not handle.

No `unsafe` was needed: the crate is `#![forbid(unsafe_code)]`. The prompt's API guesses were out of date in three places; see **Deviations from the Prompt**.

---

## Measurement Environment

All Linux measurements in this document were captured by the builder on the following machine (remote Linux dev container), with raw logs and full environment capture committed under `runs/linux/`:

- **Label:** `linux-devbox` (full capture in [`runs/linux/env.txt`](runs/linux/env.txt))
- **OS:** Ubuntu 24.04.5 LTS (`Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64`)
- **Environment:** Remote KVM virtual machine / container, root filesystem `overlay` (98 GiB)
- **CPU:** Intel(R) Xeon(R) CPU @ 2.30 GHz, 4 cores (1 socket, 4 cores, 1 thread/core)
- **RAM:** 15 GiB
- **Rust toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1`
- **C/C++ compiler:** `gcc` / `g++` 13.3.0 (Ubuntu 13.3.0-6ubuntu2~24.04.1)
- **Pinned crates (`Cargo.lock`):**
  - `duckdb = 1.20001.0` / `libduckdb-sys = 1.20001.0` (bundles **DuckDB `v2.0.1`**, commit `8d78114e90a53823803660bf821f6073ac87da8c`)
  - `arrow = 60.2.0` (unified with `duckdb`'s `arrow = "60"`, adding the `ipc` feature)
  - `crossbeam-channel = 0.5.17`
  - `tempfile = 3.27.0`
- **Code commit measured:** `7adf335` on branch `prototype/p5-duckdb-sink` (`10` tests serialized via shared `TIMING_LOCK`; 5 default-parallel runs in `runs/linux/parallel_run_{1..5}.log` and 5 sequential runs in `runs/linux/sequential_run_{1..5}.log`).

### Measurement & Label Definitions

- **Provenance tags on causes:**
  - **`[measured]`** — directly observed in the committed `runs/linux/` test runs on `linux-devbox`.
  - **`[read: <path>]`** — directly verified in the pinned crate or bundled DuckDB `v2.0.1` source tree.
  - **`[inferred]`** — reasoned from measured behavior and/or read source without direct profiling isolation.
- **Benchmark clock (`elapsed`, `throughput`):** `wall_start = Instant::now()` is taken immediately after the 2-thread `Barrier::wait()` releases the producer thread, and stops after both producer and writer threads join (which includes `drop(conn)` and DuckDB's close checkpoint).
- **Flush time (`flush p50/p99/max`):** Measures the entire `flush_buffer` call for one transaction — including envelope column attachment (Backend A), append or SQL execution, explicit `appender.flush()` (Backend A), `tx.commit()`, and any dead-letter fallback replay if triggered.
- **`p99` over 5 samples:** In the coalesced benchmark modes (`flushes = 5`), nearest-rank `p99` (`idx = ceil(5 * 0.99) - 1 = 4`) equals the maximum flush duration.
- **"During checkpoint":** Counts upstream sends whose `started_at` timestamp fell inside `[checkpoint.started_at, checkpoint.finished_at]`.

---

## Hypothesis Verdicts

### Hypothesis 1 — **HELD for a finite pause while free capacity covers the arrivals during it; sustained arrival above the drain rate was not tested**

> *Placing a bounded in-memory channel (`flume` or `crossbeam-channel`) between an upstream producer/drain thread and the DuckDB writer thread keeps upstream enqueue latency sub-millisecond even while DuckDB blocks for tens/hundreds of milliseconds on disk flushes and `CHECKPOINT`s.*

- **Operating limit (`capacity >= rate × max_pause`):** Isolation holds only while free channel capacity absorbs all arrivals during the writer stall (`flush + FORCE CHECKPOINT`). Once `tx.len()` hits `CHANNEL_CAPACITY`, `channel.send()` blocks for the remaining pause `[measured]`.
- **Provisioned above `rate × max_pause` (`test_checkpoint_pause_isolation`, `capacity = 4,000`, rate `= 1 batch/ms`, `linux-devbox`, 5 runs each way at `7adf335`) `[measured]`:**
  - Default parallel (`runs/linux/parallel_run_{1..5}.log`):
    - Total batches / rows written per run: `1,062`–`1,204` batches (**`1,062,000`–`1,204,000` rows**, consisting of `32,000` heavy 1,024-byte-tag rows triggering flush #1 + `FORCE CHECKPOINT;` followed by 1,000-row light batches).
    - `FORCE CHECKPOINT;` pause: min `800.78 ms` / median **`831.61 ms`** / max `948.87 ms` (max flush `184.84 / 191.83 / 204.18 ms`).
    - Peak channel depth (`tx.len()`) during checkpoint: min `1,005` / median **`1,020`** / max `1,147` of `4,000`.
    - Sends starting inside `FORCE CHECKPOINT;`: `800 / 831 / 949` batches; p99 during checkpoint **`0.0007 / 0.0007 / 0.0008 ms`** (max `0.0008 / 0.0043 / 0.1291 ms`); overall p99 `0.0007 / 0.0007 / 0.0009 ms`, max `0.0009 / 0.0128 / 0.1291 ms` (all well below `< 1 ms`).
  - Sequential (`runs/linux/sequential_run_{1..5}.log`):
    - Total batches / rows written per run: `1,012`–`1,150` batches (**`1,012,000`–`1,150,000` rows**; `1,047,000` rows in `sequential_run_1.log`).
    - `FORCE CHECKPOINT;` pause: min `791.27 ms` / median **`824.77 ms`** / max `883.17 ms` (max flush `162.49 / 183.78 / 205.42 ms`).
    - Peak channel depth (`tx.len()`) during checkpoint: min `955` / median **`1,021`** / max `1,093` of `4,000`.
    - Sends starting inside `FORCE CHECKPOINT;`: `791 / 825 / 883` batches; p99 during checkpoint **`0.0007 / 0.0008 / 0.0061 ms`** (max `0.0009 / 0.0011 / 0.0542 ms`); overall p99 `0.0008 / 0.0008 / 0.0061 ms`, max `0.0010 / 0.0016 / 0.0542 ms` (all well below `< 1 ms`).
- **Undersized below `rate × max_pause` (`test_checkpoint_backpressure_when_channel_undersized`, `capacity = 16`, rate `= 1 batch/ms`, `linux-devbox`, 5 runs each way at `7adf335`) `[measured]`:**
  - Default parallel: peak channel depth **`16 / 16`** in all 5 runs; total flush #1 + `FORCE CHECKPOINT;` pause `973.73 / 1,014.88 / 1,045.75 ms`; longest `channel.send()` started inside `[flush #1 start, checkpoint end]` and blocked for **`958.61 / 999.71 / 1,033.49 ms`** (matching remaining pause `958.45 / 999.65 / 1,033.36 ms`), raising send p99 to `30.23 / 32.10 / 34.05 ms`.
  - Sequential: peak channel depth **`16 / 16`** in all 5 runs; total pause `1,006.53 / 1,011.16 / 1,031.76 ms`; longest `channel.send()` blocked for **`993.34 / 998.73 / 1,016.73 ms`** (remaining pause `993.24 / 998.66 / 1,016.63 ms`), raising send p99 to `29.80 / 31.25 / 37.04 ms`.

### Hypothesis 2 — **PARTLY (throughput half is platform-, backend-, and `fsync_mode`-dependent; dead-letter isolation HELD for the tested constraint-failure cases)**

> *Coalescing small `RecordBatch`es (e.g., 1,000 rows) into bulk transactions (~122,880 rows or 250 ms window) yields a >5x throughput gain over per-batch commits, and calling explicit `appender.flush()` (or per-batch savepoints/isolation) reliably catches constraint violations so bad batches can be written to a dead-letter Arrow IPC file without losing valid batches in the stream.*

1. **Throughput half (`>5x` gain) — platform-, backend-, and `fsync_mode`-dependent:**
   - **On `linux-devbox` (5 runs each way at `7adf335`) `[measured]`:**
     - Coalesced `PositionalAppender` vs. uncoalesced per-batch `PositionalAppender` (default `fsync_mode = STANDARD`):
       - Default parallel: min `8.46x` / median **`9.51x`** / max `9.63x` (`998,758 / 1,007,890 / 1,022,679 rows/s` vs. `105,544 / 106,190 / 119,914 rows/s`).
       - Sequential (`--test-threads=1`): min `9.28x` / median **`9.41x`** / max `9.75x` (`962,314 / 983,184 / 1,006,768 rows/s` vs. `100,176 / 104,495 / 107,151 rows/s`).
       - Live `.duckdb.wal` shrunk from `13,317,738`–`13,317,747 B` (`~13.32 MB`, 500 uncoalesced commits) to `487,616`–`487,625 B` (`~488 KB`, 5 coalesced flushes) `[measured]`.
     - Coalesced `PositionalAppender` vs. uncoalesced (`fsync_mode = FULL`, `test_coalescing_benchmark_fsync_full`):
       - Default parallel: min `8.24x` / median **`9.53x`** / max `10.16x`.
       - Sequential (`--test-threads=1`): min `9.18x` / median **`9.61x`** / max `9.92x`.
     - Coalesced `ArrowSqlByName` (shuffled columns + SQL-injected metadata, reused `tx.prepare` per transaction):
       - Vs. uncoalesced `PositionalAppender`: `4.48x / 4.71x / 4.87x` (parallel) and `4.56x / 4.82x / 5.14x` (sequential).
       - Vs. uncoalesced `ArrowSqlByName`: `4.79x / 4.83x / 4.89x` (parallel) and `4.73x / 4.87x / 4.97x` (sequential).
   - **Platform and `fsync_mode` mechanism:**
     - `[read: duckdb/src/include/duckdb/main/settings.hpp (FsyncModeSetting)]`: `fsync_mode` defaults to `"STANDARD"` (`STANDARD`, `NONE`, or `FULL`); description states `"FULL uses fullfsync on macOS."`
     - `[read: duckdb/src/common/local_file_system.cpp (LocalFileSystem::FileSync)]`: `#ifdef F_FULLFSYNC` only calls `::fcntl(fd, F_FULLFSYNC)` when `fsync_mode == FileSyncMode::FULL`; otherwise Unix falls through to `::fdatasync(fd)` (under `DUCKDB_HAVE_FDATASYNC`) or `::fsync(fd)`. On Linux `F_FULLFSYNC` is undefined, so `STANDARD` and `FULL` execute the same sync code path.
     - `[measured]` on `linux-devbox`: `fsync_mode = FULL` (`8.24x–10.16x` parallel; `9.18x–9.92x` sequential) matches default `STANDARD` (`8.46x–9.63x` parallel; `9.28x–9.75x` sequential), consistent with Linux executing the same sync path in both modes.
     - For macOS results under both `STANDARD` and `FULL`, see **Local macOS results (manager)** below.
   - **Backend gap (`PositionalAppender` vs. `ArrowSqlByName`) and shuffled-schema alternatives:**
     - `[measured]` on `linux-devbox`: Coalesced `PositionalAppender` beat coalesced `ArrowSqlByName` by `1.89x / 1.99x / 2.05x` (parallel) and `1.90x / 1.95x / 2.03x` (sequential).
     - `[read: duckdb-1.20001.0/src/vtab/arrow/mod.rs]` & `[read: duckdb-1.20001.0/src/appender/arrow.rs]`: Both backends convert Arrow slices via `record_batch_to_duckdb_data_chunk`.
     - `[read: duckdb-1.20001.0/src/vtab/arrow/tests/registration.rs (test_prepared_statement_follows_registration_lifetime)]`: DuckDB 2.0 re-binds prepared statements on every execution.
     - `[inferred]`: Executing one `INSERT INTO ... BY NAME ... FROM arrow(?)` statement per 1,000-row batch pays per-batch SQL re-binding, planning, and `ArrowVTab` bind/init/scan overhead that `Appender` avoids.
     - `[measured]` on `linux-devbox` (`test_appender_with_columns_shuffled_diagnostic`, 5 runs each way): `Appender::clear_columns()` + `add_column()` on alternating shuffled schemas achieved `399,783 / 422,901 / 438,176 rows/s` (parallel) and `403,885 / 412,022 / 426,967 rows/s` (sequential). `[read: duckdb-1.20001.0/src/appender/mod.rs (Appender::add_column, Appender::clear_columns)]`: both methods flush pending buffered data before changing the active column list. `[inferred]`: frequent internal flushes on schema switches caused the throughput drop relative to plain `PositionalAppender`.
     - `[measured]` on `linux-devbox`: Zero-copy Rust `RecordBatch::project(&indices)` (by-name `Arc` column reorder) + `PositionalAppender` achieved **`1,050,613 / 1,095,021 / 1,137,361 rows/s`** (parallel) and **`959,196 / 1,015,891 / 1,071,762 rows/s`** (sequential), matching canonical `PositionalAppender` while verifying all 500,000 rows match their generating formula.
   - **Time-based coalescing (`test_coalescing_time_window_on_slow_trickle`) `[measured]`:** With `max_rows = 10,000,000` and `max_wait = 60 ms`, 8 batches of 100 rows spaced 40 ms apart closed on `max_wait` in **`4` flushes** in all 10 runs, with all 800 rows matching their generating formula.

2. **Dead-letter & explicit `flush()` half — HELD for the tested flat `Int64`/`Utf8` `CHECK` and `NOT NULL` constraint failures in a single writer with isolated fresh dead-letter directories `[measured]`:**
   - **Internal Appender auto-flush boundary:** `[read: duckdb/src/include/duckdb/main/appender.hpp (BaseAppender::DEFAULT_FLUSH_COUNT = STANDARD_VECTOR_SIZE * 100ULL)]` and `[read: duckdb/src/include/duckdb/common/vector_size.hpp (DEFAULT_STANDARD_VECTOR_SIZE = 2048U)]` set DuckDB's default internal appender auto-flush threshold to `204,800` rows.
   - **Exact failure stage proven per backend and window size `[measured]`:**
     - `PositionalAppender` (51,000 rows < 204,800), `CHECK (val >= 0)` and `NOT NULL`: coalesced failure raised at **`FailureStage::Flush`**; individual replay raised at **`FailureStage::Flush`**.
     - `PositionalAppender` (> 204,800 rows, 216,000 rows in 1 window):
       - Poison *after* auto-flush (batch 210/216): coalesced **`FailureStage::Flush`**, replay **`FailureStage::Flush`**, dead-letter `.arrow` decoded verbatim (`==`), DB `COUNT(*) = COUNT(DISTINCT event_id) = 215,000` and exact `SUM(event_id)`.
       - Poison *before* auto-flush (batch 100/216): coalesced **`FailureStage::AppendRecordBatch`**, replay **`FailureStage::Flush`**, dead-letter `.arrow` decoded verbatim (`==`), DB `COUNT(*) = COUNT(DISTINCT event_id) = 215,000` and exact `SUM(event_id)`.
     - `ArrowSqlByName` (51,000 rows, shuffled columns), `CHECK (val >= 0)` and `NOT NULL`: coalesced **`FailureStage::Execute`**, replay **`FailureStage::Execute`**.
     - Multiple poisoned batches in one window (`test_dead_letter_multiple_poisoned_batches_in_one_window`, 3 poisoned batches mixing `CHECK` and `NOT NULL` among 20 batches): coalesced **`FailureStage::Flush`**, 3 distinct `.arrow` files each decoding verbatim (`==`) to its own poisoned batch, all 17 valid sibling batches committed once (`COUNT(*) = COUNT(DISTINCT event_id) = 17,000` and exact `SUM(event_id)`).
     - Continuation after recovery: Window 1 quarantined 1 poisoned batch (`.arrow` decoded verbatim `==`); Window 2 committed cleanly on the same live connection.
   - **Silent data loss without explicit `flush()`:** `[read: duckdb-1.20001.0/src/appender/mod.rs (Appender::flush, Drop for Appender)]` shows `Drop` calls `duckdb_appender_destroy` and discards flush errors. `[measured]` (and asserted): omitting explicit `appender.flush()` caused `tx.commit()` to return **`Ok(())`** with **`0` rows persisted**.
   - **Prototype dead-letter design caveats:**
     - **`.arrow` files drop `producer_id` and `ingested_at_us`:** `write_dead_letter_batch` serializes `env.batch` verbatim so reading it reproduces `decoded == env.batch`. Envelope fields (`producer_id`, `ingested_at_us`), `failure_stage`, and `error` live only in the in-memory `DeadLetterRecord` and are not persisted in the `.arrow` file.
     - **Any error dead-letters a batch, not only constraint errors:** `flush_buffer` catches *any* `Err` from `write_batches_in_tx` (including `Setup` or `Commit` failures, not only constraint errors), ignores `tx.rollback()` errors, and routes every failing replay batch to a dead-letter `.arrow` file.

---

## Multi-Run Benchmark Tables (`linux-devbox`, 5 Runs Each Way at `7adf335`)

Raw logs committed under `runs/linux/parallel_run_{1..5}.log` and `runs/linux/sequential_run_{1..5}.log`. All 10 tests acquire `TIMING_LOCK`.

### 1. Throughput & Speedup — Default Parallel (`cargo test --release -- --nocapture`, 5 runs, `linux-devbox`)

| Mode (`linux-devbox`, default parallel, 5 runs) | Flushes | Elapsed min / med / max | Throughput min / med / max | Flush p99 min / med / max *(equals max when flushes=5)* | Speedup vs. Mode (a) min / med / max |
|---|---:|---:|---:|---:|---:|
| (a) Uncoalesced `PositionalAppender` (`STANDARD`) | 500 | 4.170 / 4.709 / 4.737 s | 105,544 / 106,190 / 119,914 rows/s | 9.24 / 11.51 / 12.51 ms | 1.00x |
| (b) Coalesced `PositionalAppender` (`STANDARD`) | 5 | 0.489 / 0.496 / 0.501 s | 998,758 / 1,007,890 / 1,022,679 rows/s | 86.73 / 87.96 / 91.22 ms | **8.46x / 9.51x / 9.63x** |
| (c) Coalesced `ArrowSqlByName` (shuffled + metadata, `STANDARD`) | 5 | 0.931 / 0.993 / 1.000 s | 500,047 / 503,401 / 537,251 rows/s | 194.89 / 210.43 / 213.72 ms | **4.48x / 4.71x / 4.87x** *(vs. uncoalesced SQL: 4.79x / 4.83x / 4.89x)* |
| Supplemental: Uncoalesced `ArrowSqlByName` (`STANDARD`) | 500 | 4.459 / 4.800 / 4.885 s | 102,351 / 104,166 / 112,133 rows/s | 10.10 / 11.19 / 17.43 ms | — |
| (a) Uncoalesced `PositionalAppender` (`fsync_mode = FULL`) | 500 | 4.193 / 4.634 / 4.844 s | 103,221 / 107,895 / 119,246 rows/s | 9.54 / 11.16 / 12.24 ms | 1.00x (FULL baseline) |
| (b) Coalesced `PositionalAppender` (`fsync_mode = FULL`) | 5 | 0.477 / 0.486 / 0.509 s | 983,010 / 1,027,916 / 1,049,123 rows/s | 84.37 / 91.16 / 91.61 ms | **8.24x / 9.53x / 10.16x** (vs. FULL (a)) |
| Diagnostic: `Appender` + dynamic `add_column()` (shuffled) | 5 | — | 399,783 / 422,901 / 438,176 rows/s | — | — |
| Diagnostic: Zero-copy `RecordBatch::project()` + `PositionalAppender` (shuffled) | 5 | — | 1,050,613 / 1,095,021 / 1,137,361 rows/s | — | — |

### 2. Throughput & Speedup — Sequential (`cargo test --release -- --nocapture --test-threads=1`, 5 runs, `linux-devbox`)

| Mode (`linux-devbox`, `--test-threads=1`, 5 runs) | Flushes | Elapsed min / med / max | Throughput min / med / max | Flush p99 min / med / max *(equals max when flushes=5)* | Speedup vs. Mode (a) min / med / max |
|---|---:|---:|---:|---:|---:|
| (a) Uncoalesced `PositionalAppender` (`STANDARD`) | 500 | 4.666 / 4.785 / 4.991 s | 100,176 / 104,495 / 107,151 rows/s | 11.02 / 12.39 / 13.01 ms | 1.00x |
| (b) Coalesced `PositionalAppender` (`STANDARD`) | 5 | 0.497 / 0.509 / 0.520 s | 962,314 / 983,184 / 1,006,768 rows/s | 86.15 / 90.80 / 97.26 ms | **9.28x / 9.41x / 9.75x** |
| (c) Coalesced `ArrowSqlByName` (shuffled + metadata, `STANDARD`) | 5 | 0.968 / 0.989 / 1.057 s | 472,920 / 505,802 / 516,614 rows/s | 201.78 / 207.09 / 232.25 ms | **4.56x / 4.82x / 5.14x** *(vs. uncoalesced SQL: 4.73x / 4.87x / 4.97x)* |
| Supplemental: Uncoalesced `ArrowSqlByName` (`STANDARD`) | 500 | 4.696 / 4.820 / 5.144 s | 97,201 / 103,729 / 106,466 rows/s | 10.70 / 11.79 / 15.64 ms | — |
| (a) Uncoalesced `PositionalAppender` (`fsync_mode = FULL`) | 500 | 4.656 / 4.698 / 4.900 s | 102,045 / 106,428 / 107,383 rows/s | 11.06 / 11.87 / 17.09 ms | 1.00x (FULL baseline) |
| (b) Coalesced `PositionalAppender` (`fsync_mode = FULL`) | 5 | 0.485 / 0.495 / 0.508 s | 983,618 / 1,009,976 / 1,031,774 rows/s | 84.52 / 89.82 / 98.72 ms | **9.18x / 9.61x / 9.92x** (vs. FULL (a)) |
| Diagnostic: `Appender` + dynamic `add_column()` (shuffled) | 5 | — | 403,885 / 412,022 / 426,967 rows/s | — | — |
| Diagnostic: Zero-copy `RecordBatch::project()` + `PositionalAppender` (shuffled) | 5 | — | 959,196 / 1,015,891 / 1,071,762 rows/s | — | — |

### 3. On-Disk Sizes (500,000 rows, `linux-devbox`, range across all 10 runs at `7adf335`) `[measured]`

| Mode | Live `.duckdb` (open conn) | Live `.wal` range (open conn) | Final `.duckdb` / `.wal` (after close) |
|---|---:|---:|---:|
| Uncoalesced per-batch (Appender or ArrowSQL, `STANDARD` or `FULL`) | 1,585,152 B | 13,317,738 – 13,317,747 B | 2,633,728 B / 0 B |
| Coalesced 122,880 rows (Appender or ArrowSQL, `STANDARD` or `FULL`) | 2,109,440 B | 487,616 – 487,625 B | 3,944,448 B / 0 B |

### 4. Checkpoint Isolation vs. Backpressure (`linux-devbox`, 5 runs each way at `7adf335`) `[measured]`

| Test / Run mode (`linux-devbox`) | Rows written (min / med / max) | Peak depth (`tx.len()`) min / med / max | `FORCE CHECKPOINT;` min / med / max | Send p99 (overall) min / med / max | Max send latency min / med / max |
|---|---:|---:|---:|---:|---:|
| Isolation (`cap=4000`), default parallel | 1,062k / 1,077k / 1,204k | 1,005 / 1,020 / 1,147 | 800.78 / 831.61 / 948.87 ms | 0.0007 / 0.0007 / 0.0009 ms | 0.0009 / 0.0128 / 0.1291 ms |
| Isolation (`cap=4000`), `--test-threads=1` | 1,012k / 1,078k / 1,150k | 955 / 1,021 / 1,093 | 791.27 / 824.77 / 883.17 ms | 0.0008 / 0.0008 / 0.0061 ms | 0.0010 / 0.0016 / 0.0542 ms |
| Backpressure (`cap=16`), default parallel | 100k / 100k / 100k | 16 / 16 / 16 | 781.84 / 827.14 / 844.25 ms *(total pause: 973.73 / 1,014.88 / 1,045.75 ms)* | 30.23 / 32.10 / 34.05 ms | **958.61 / 999.71 / 1,033.49 ms** |
| Backpressure (`cap=16`), `--test-threads=1` | 100k / 100k / 100k | 16 / 16 / 16 | 814.94 / 823.63 / 825.75 ms *(total pause: 1,006.53 / 1,011.16 / 1,031.76 ms)* | 29.80 / 31.25 / 37.04 ms | **993.34 / 998.73 / 1,016.73 ms** |

### 5. Dead-Letter Isolation Matrix (`linux-devbox`, `7adf335`) `[measured]`

| Scenario | Coalesced `FailureStage` | Individual replay `FailureStage` | DB verification (`COUNT(*)`, `COUNT(DISTINCT event_id)`, `SUM(event_id)`) | `.arrow` round-trip |
|---|---|---|---|---|
| `PositionalAppender` + `CHECK (val >= 0)` (51k rows) | `Flush` | `Flush` | `50,000` / `50,000` / exact match (`0` poison rows) | Exact (`==`) |
| `PositionalAppender` + `NOT NULL` (51k rows) | `Flush` | `Flush` | `50,000` / `50,000` / exact match (`0` poison rows) | Exact (`==`) |
| `ArrowSqlByName` + `CHECK (val >= 0)` + shuffled cols (51k rows) | `Execute` | `Execute` | `50,000` / `50,000` / exact match (`0` poison rows) | Exact (`==`) |
| `ArrowSqlByName` + `NOT NULL` + shuffled cols (51k rows) | `Execute` | `Execute` | `50,000` / `50,000` / exact match (`0` poison rows) | Exact (`==`) |
| `PositionalAppender` 3 poisoned batches in 1 window (20k rows) | `Flush` | `Flush` (×3) | `17,000` / `17,000` / exact match (`0` poison rows) | 3 distinct files, each exact (`==`) |
| `PositionalAppender` > 204,800 rows: poison AFTER auto-flush (batch 210/216) | `Flush` | `Flush` | `215,000` / `215,000` / exact match | Exact (`==`) |
| `PositionalAppender` > 204,800 rows: poison BEFORE auto-flush (batch 100/216) | `AppendRecordBatch` | `Flush` | `215,000` / `215,000` / exact match | Exact (`==`) |
| `PositionalAppender` continuation window after recovery | `Flush` | `Flush` | Window 2 committed cleanly (`4,000` total rows) | Exact (`==`) |
| `PositionalAppender` *without* explicit `flush()` (drop gotcha) | — | — | Asserted `tx.commit().is_ok()` and `0` rows persisted | — |

---

## Local macOS results (manager)

All figures in this section are **measured (local macOS)** by the manager unless a line says otherwise.

- **Machine:** Apple M5 Pro, 18 logical cores, 64 GiB, macOS 26.4 (Darwin 25.4.0, arm64), APFS. Full capture in [`runs/macos/env.txt`](runs/macos/env.txt).
- **Toolchain:** `rustc 1.99.1`, `cargo 1.99.1`, Apple clang 17.0.0; the same `Cargo.lock` as the Linux runs (`--locked`).
- **Commit:** `d088df2`, whose code is identical to `7adf335` (`git diff 7adf335 d088df2 -- src tests Cargo.toml Cargo.lock` is empty).
- **Runs:** five with the prompt's command (`cargo test --release --locked -- --nocapture`, logs `runs/macos/parallel_run_{1..5}.log`) and five with `--test-threads=1` (`runs/macos/sequential_run_{1..5}.log`). All ten runs: **10 passed, 0 failed**.
- **Noise:** the machine was shared with other prototype sessions during the runs (load average 4 before, 21 after). Treat single-run differences of 10–20% as noise.
- **A discarded first attempt:** a first set of ten logs was thrown away. A scratch copy of the crate, used for the backlog experiment below, had shared this crate's `target/` directory, and Cargo linked its instrumented library into the test binary. The logs committed here were produced after `cargo clean --release -p p5_duckdb_sink` with the scratch copy deleted, and contain no instrumentation output.

### 1. Throughput and speed-up (500 batches × 1,000 rows)

Each cell is min / median / max over five runs.

| Mode | Throughput, default command (rows/s) | Throughput, `--test-threads=1` (rows/s) | Flush p50, default command | Speed-up vs mode (a), default command | Speed-up vs mode (a), `--test-threads=1` |
|---|---:|---:|---:|---:|---:|
| (a) Uncoalesced appender, `STANDARD` | 1,765,288 / 1,838,835 / 1,849,653 | 1,544,792 / 1,737,587 / 1,873,341 | 0.48 / 0.49 / 0.50 ms | 1.00x | 1.00x |
| (b) Coalesced appender, `STANDARD` | 5,413,672 / 5,566,400 / 5,666,929 | 4,966,635 / 5,537,329 / 5,771,342 | 14.68 / 15.10 / 15.14 ms | **2.94x / 3.01x / 3.18x** | **3.00x / 3.16x / 3.24x** |
| (c) Coalesced Arrow SQL `BY NAME`, `STANDARD` | 3,543,460 / 3,592,951 / 3,706,264 | 2,879,697 / 3,619,580 / 3,641,864 | 25.94 / 26.58 / 27.36 ms | 1.93x / 1.97x / 2.02x | 1.86x / 1.95x / 2.10x |
| Supplemental: uncoalesced Arrow SQL, `STANDARD` | 1,759,655 / 1,793,361 / 1,880,960 | 1,113,235 / 1,826,580 / 1,868,625 | 0.48 / 0.49 / 0.50 ms | — | — |
| (a) Uncoalesced appender, `FULL` | 190,692 / 201,781 / 223,296 | 205,923 / 216,343 / 224,311 | 4.09 / 4.87 / 4.99 ms | 1.00x (`FULL` baseline) | 1.00x (`FULL` baseline) |
| (b) Coalesced appender, `FULL` | 3,288,774 / 3,496,753 / 3,630,240 | 3,317,928 / 3,454,259 / 3,696,761 | 22.05 / 22.89 / 24.79 ms | **15.91x / 17.22x / 17.41x** | **15.63x / 15.97x / 16.48x** |
| Diagnostic: appender with `add_column()` on shuffled batches | 2,760,596 / 2,771,572 / 2,932,440 | 2,351,021 / 2,923,350 / 3,106,886 | — | — | — |
| Diagnostic: `RecordBatch::project()` then appender, shuffled batches | 5,143,252 / 6,001,098 / 6,085,915 | 5,143,524 / 5,808,724 / 6,168,327 | — | — | — |

Other speed-ups from the same runs: coalesced Arrow SQL against uncoalesced Arrow SQL was 1.97x / 2.00x / 2.01x (default command) and 1.95x / 1.99x / 3.21x (`--test-threads=1`); the coalesced appender against coalesced Arrow SQL was 1.50x / 1.54x / 1.60x and 1.51x / 1.55x / 1.72x.

Flush counts were 500 in every uncoalesced mode and 5 in every coalesced mode, in all ten runs. Live WAL sizes matched Linux: 13,317,736–13,317,746 B uncoalesced and 487,616–487,626 B coalesced.

### 2. Checkpoint isolation and backpressure

Each cell is min / median / max over five runs.

| Test and run mode | `FORCE CHECKPOINT` | Peak queue depth during it | Sends started during it | `send()` p99, all sends | `send()` max, all sends |
|---|---:|---:|---:|---:|---:|
| Isolation, capacity 4,000, default command | 235.71 / 240.28 / 245.07 ms | 254 / 258 / 268 | 236 / 241 / 245 | 0.0023 / 0.0028 / 0.0032 ms | 0.0035 / 0.0137 / 0.0159 ms |
| Isolation, capacity 4,000, `--test-threads=1` | 230.29 / 240.12 / 320.94 ms | 245 / 254 / 335 | 231 / 241 / 321 | 0.0021 / 0.0025 / 0.0041 ms | 0.0027 / 0.0043 / 0.0080 ms |

| Test and run mode | Flush 1 plus checkpoint | Peak queue depth | Longest `send()` | Pause remaining when that send began | `send()` p99 |
|---|---:|---:|---:|---:|---:|
| Backpressure, capacity 16, default command | 258.47 / 292.57 / 316.38 ms | 16 of 16 in all runs | **241.48 / 275.40 / 299.35 ms** | 241.47 / 275.39 / 299.34 ms | 4.79 / 4.89 / 5.54 ms |
| Backpressure, capacity 16, `--test-threads=1` | 259.57 / 293.52 / 307.58 ms | 16 of 16 in all runs | **242.59 / 276.72 / 290.60 ms** | 242.58 / 276.71 / 290.59 ms | 4.75 / 5.18 / 5.67 ms |

### 3. Dead-letter and failure-stage results

Identical to the Linux matrix in every run: the same failure stages (`Flush` for the appender below 204,800 rows and for a bad batch after the auto-flush point, `AppendRecordBatch` for a bad batch before it, `Execute` for Arrow SQL), the same row counts, three files for three bad batches, and `tx.commit()` returning `Ok(())` with zero rows when `flush()` is omitted. These are asserted by the tests, which passed in all ten runs. The slow-trickle test closed its windows in 4 flushes in all ten runs.

### 4. Where the two machines differ

| Figure | Remote Linux (`7adf335`, ten runs) | Local macOS (`d088df2`, ten runs) |
|---|---|---|
| Per-batch commit, `STANDARD` (flush p50) | 7.99–9.43 ms | 0.48–0.55 ms |
| Per-batch commit, `FULL` (flush p50) | 7.97–9.28 ms | 4.09–4.99 ms |
| Coalesced appender gain, `STANDARD` | 8.46x–9.75x | 2.94x–3.24x (3.21x–5.78x in five scratch runs under heavy load, section 5) |
| Coalesced appender gain, `FULL` | 8.24x–10.16x | 15.63x–17.41x |
| Coalesced Arrow SQL gain over uncoalesced appender | 4.48x–5.14x | 1.86x–2.10x |
| Coalesced appender over coalesced Arrow SQL | 1.89x–2.05x | 1.50x–1.72x |
| `FORCE CHECKPOINT` of about 32 MB | 791–949 ms | 230–321 ms |
| `send()` p99 with room in the channel | 0.0007–0.0061 ms | 0.0021–0.0041 ms |

- **The gain from coalescing follows the cost of one commit.** Read from the bundled DuckDB source (`duckdb/src/common/local_file_system.cpp`, `LocalFileSystem::FileSync`; `FsyncModeSetting` in `duckdb/src/include/duckdb/main/settings.hpp`): `fsync_mode` defaults to `STANDARD`, and `F_FULLFSYNC` is called only when it is `FULL`. The source comment there says that on macOS `fsync()` does not guarantee durability past a power failure and `F_FULLFSYNC` is required for that. Measured here, in the ten committed runs: switching to `FULL` raises the per-batch commit from about 0.5 ms to about 4 ms and the coalescing gain from about 3x to about 16x. Heavy load from other sessions also raises the default-mode commit cost, and the gain with it (section 5). On Linux the two modes measure the same, consistent with `F_FULLFSYNC` not existing there.
- **Not measured:** whether a default-mode commit on macOS survives power loss. The statement above about durability is DuckDB's own source comment, not a test.
- **The test passes on both machines either way**, because the prompt's benchmark test asserts row accuracy and prints the speed-up without asserting a bound.
- **The 20 ms pause the prompt asks for** is met on both machines by the checkpoint alone (230 ms at the least).

### 5. Figures from earlier commits, for the spread

Measured (local macOS) at earlier commits; these logs are in the manager's scratch directory and are not committed. The coalesced appender gain on `STANDARD` was 3.13x–4.20x at `3982283` (five runs) and 3.16x–3.25x at `7adf335` (three runs). On `FULL` it was 11.49x–13.22x at `3982283` and 16.63x–18.24x at `7adf335`. Before the shared lock serialised the tests (`6c5e884`, eleven runs) the `STANDARD` gain ranged 3.23x–4.78x. In the macOS runs listed in this file (the ten at `d088df2`, the one at `a6c79f8`, and the earlier-commit runs named in this paragraph), the `STANDARD` gain stayed below 5x, 4.78x at the highest, and the `FULL` gain stayed above 11x. That is a statement about those runs only. Where the load was recorded for them (the ten at `d088df2`), the one-minute load average was 4 before and 21 after. It does not hold under sustained heavier load, as the next paragraph shows.

**Under heavy load the `STANDARD` gain passed 5x.** Measured (local macOS) on 2026-12-18 in a scratch copy of `7adf335` built in its own `target/` directory, for collector request `p5-duckdb-sink-01`; the logs are in the manager's scratch directory and are not committed. The benchmark itself was unmodified. Five runs of `cargo test --release --locked -- --nocapture`, while other prototype sessions were building on the same machine:

| Run | Load average at start (1 min) | `STANDARD` per-batch appender (rows/s) | Its flush p50 | `STANDARD` coalesced appender (rows/s) | Gain |
|---|---:|---:|---:|---:|---:|
| 1 | 25.66 | 1,596,289 | 0.57 ms | 5,118,722 | 3.21x |
| 2 | 22.95 | 1,149,764 | 0.73 ms | 5,276,214 | 4.59x |
| 3 | 21.14 | 833,934 | 0.89 ms | 4,469,935 | 5.36x |
| 4 | 23.95 | 541,734 | 1.32 ms | 2,802,765 | 5.17x |
| 5 | 24.46 | 579,912 | 1.34 ms | 3,349,511 | 5.78x |

The per-batch commit slowed from 0.57 ms to 1.34 ms across the five runs and the gain rose with it, above 5x in three of the five. This fits the reading in section 4, that the gain follows what one commit costs. It also means the 2.94x–3.24x range above describes this machine when lightly loaded, not a ceiling for macOS at the default sync mode. In the same five runs the `FULL` gain was 11.73x–17.64x.

### 6. Backlog experiment on the coalescing deadline (review point D)

The reviewer found that crossbeam's `recv_deadline` tries to receive before it checks the deadline, so a queue that never empties could keep a window open past `max_wait` (read: `crossbeam-channel-0.5.17/src/flavors/array.rs`, `Channel::recv`). The builder added an explicit deadline check. Its new test, `test_coalescing_time_window_on_slow_trickle`, exercises the timeout path, which worked before the fix; it does not exercise a backlog.

The manager measured the backlog case in a scratch copy of the crate at `7adf335` (not committed): a producer sending 10-row batches in a tight loop for 600 ms, `max_wait = 50 ms`, a very large `max_rows`, and a line printed when each window closed. With the deadline check the first window closed at 50.0 ms in both runs. Without it the first window closed at 52.4 ms and 50.2 ms. So on this machine the extension did not reproduce beyond about 2 ms, and the check is harmless. No committed test would fail if the check were removed.

### 7. Run quoted from this machine

`cargo test --release --locked -- --nocapture` at `d088df2` on the Apple M5 Pro, from [`runs/macos/parallel_run_1.log`](runs/macos/parallel_run_1.log), complete:

```text
   Compiling p5_duckdb_sink v0.1.0 (<worktree>/prototypes/p5_duckdb_sink)
    Finished `release` profile [optimized] target(s) in 2.67s
     Running unittests src/lib.rs (target/release/deps/p5_duckdb_sink-86683001874f8d1a)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/pipeline_tests.rs (target/release/deps/pipeline_tests-82615574565224d1)

running 10 tests

=== Internal Flush Boundary (>204,800 rows: poison AFTER 204,800-row auto-flush (batch 210/216)) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[Flush] replay_stage=flush committed_rows=215000 db_count=215000 distinct_ids=215000 dead_letters=1

=== Internal Flush Boundary (>204,800 rows: poison BEFORE 204,800-row auto-flush (batch 100/216)) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[AppendRecordBatch] replay_stage=flush committed_rows=215000 db_count=215000 distinct_ids=215000 dead_letters=1
=== Implicit Drop Without Explicit flush() Gotcha ===
  tx.commit() returned: Ok(())
  rows persisted in DB: 0
test test_appender_rollback_atomicity_past_internal_flush_and_drop_gotcha ... ok

=== Checkpoint Pause Isolation (capacity=4000) ===
  batches sent / committed            = 316 / 316
  upstream send p50/p99/max           = 0.0001 ms / 0.0023 ms / 0.0159 ms
  peak channel depth (overall / cp)   = 259 / 259 (of 4000)
  duckdb flushes / checkpoints        = 10 / 1
  max flush duration                  = 23.34 ms
  max FORCE CHECKPOINT                = 235.71 ms
  sends during FORCE CHECKPOINT       = 236 (p99 = 0.0006 ms, max = 0.0159 ms)
test test_checkpoint_pause_isolation ... ok

=== Checkpoint Backpressure (undersized capacity=16) ===
  batches sent / committed            = 100 / 100
  peak channel depth                  = 16 / 16
  flush #1 / FORCE CHECKPOINT / total = 16.74 ms / 241.72 ms / 258.47 ms
  upstream send p50/p99/max           = 0.0001 ms / 4.89 ms / 241.48 ms
  sends blocked > 1 ms                = 2
  expected remaining pause at block   = 241.47 ms (observed max send = 241.48 ms)
test test_checkpoint_backpressure_when_channel_undersized ... ok

=== Diagnostic: Appender w/ Dynamic add_column() on Shuffled Schemas ===
  elapsed    = 0.171 s
  throughput = 2932440 rows/sec
  flushes    = 5
=== Diagnostic: Zero-Copy Rust RecordBatch::project() + PositionalAppender on Shuffled Schemas ===
  elapsed    = 0.082 s
  throughput = 6085915 rows/sec
  flushes    = 5
test test_appender_with_columns_shuffled_diagnostic ... ok

=== Benchmark: 500 batches x 1,000 rows (500,000 rows total) ===
[mode (a): uncoalesced per-batch commit (PositionalAppender)]
  elapsed       = 0.272 s
  throughput    = 1838133 rows/sec
  flushes       = 500
  flush p50/p99/max = 0.49 ms / 0.66 ms / 9.03 ms
  live  .duckdb / .wal = 1585152 bytes / 13317742 bytes
  final .duckdb / .wal = 2633728 bytes / 0 bytes
[mode (b): coalesced PositionalAppender (122,880 rows / 250ms)]
  elapsed       = 0.088 s
  throughput    = 5666929 rows/sec
  flushes       = 5
  flush p50/p99/max = 14.68 ms / 15.02 ms / 15.02 ms
  live  .duckdb / .wal = 2109440 bytes / 487626 bytes
  final .duckdb / .wal = 3944448 bytes / 0 bytes
[mode (c): coalesced ArrowSqlByName w/ shuffled columns + metadata (122,880 rows / 250ms)]
  elapsed       = 0.141 s
  throughput    = 3543460 rows/sec
  flushes       = 5
  flush p50/p99/max = 25.94 ms / 31.42 ms / 31.42 ms
  live  .duckdb / .wal = 2109440 bytes / 487620 bytes
  final .duckdb / .wal = 3944448 bytes / 0 bytes
[supplemental: uncoalesced per-batch commit (ArrowSqlByName)]
  elapsed       = 0.284 s
  throughput    = 1759655 rows/sec
  flushes       = 500
  flush p50/p99/max = 0.49 ms / 0.72 ms / 8.58 ms
  live  .duckdb / .wal = 1585152 bytes / 13317740 bytes
  final .duckdb / .wal = 2633728 bytes / 0 bytes
=== Speedup Summary ===
  coalesced PositionalAppender vs uncoalesced Appender : 3.08x
  coalesced ArrowSqlByName     vs uncoalesced Appender : 1.93x
  coalesced ArrowSqlByName     vs uncoalesced ArrowSQL : 2.01x
  coalesced PositionalAppender vs coalesced ArrowSQL   : 1.60x
test test_coalescing_and_backend_benchmark ... ok

=== Benchmark (fsync_mode = FULL): 500 batches x 1,000 rows (500,000 rows total) ===
[mode (a) [fsync_mode=FULL]: uncoalesced per-batch commit (PositionalAppender)]
  elapsed       = 2.478 s
  throughput    = 201781 rows/sec
  flushes       = 500
  flush p50/p99/max = 4.87 ms / 8.19 ms / 26.06 ms
  live  .duckdb / .wal = 1585152 bytes / 13317736 bytes
  final .duckdb / .wal = 2633728 bytes / 0 bytes
[mode (b) [fsync_mode=FULL]: coalesced PositionalAppender (122,880 rows / 250ms)]
  elapsed       = 0.144 s
  throughput    = 3475313 rows/sec
  flushes       = 5
  flush p50/p99/max = 22.89 ms / 22.91 ms / 22.91 ms
  live  .duckdb / .wal = 2109440 bytes / 487618 bytes
  final .duckdb / .wal = 3944448 bytes / 0 bytes
=== Speedup Summary (fsync_mode = FULL) ===
  coalesced PositionalAppender vs uncoalesced Appender : 17.22x
test test_coalescing_benchmark_fsync_full ... ok

=== Coalescing Time Window on Slow Trickle ===
  batches=8 rows=800 flushes=4 max_rows=10000000 max_wait=60ms
test test_coalescing_time_window_on_slow_trickle ... ok

=== Dead-Letter Isolation (3 poisoned batches in 1 window) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[Flush] batches_committed=17 rows_committed=17000 dead_letters=3
test test_dead_letter_multiple_poisoned_batches_in_one_window ... ok

=== Dead-Letter Isolation (PositionalAppender + NOT NULL) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[Flush] batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/var/folders/x3/_1vnt8qn6t35q6gngl9fn3s00000gn/T/.tmpSYe1gq/dead_letters/dead_letter_000001.arrow rows=1000 failure_stage=flush error=Failed to append: NOT NULL constraint failed: events.tag

=== Dead-Letter Isolation (ArrowSqlByName + CHECK (val >= 0) + shuffled columns) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[Execute] batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/var/folders/x3/_1vnt8qn6t35q6gngl9fn3s00000gn/T/.tmp086M2N/dead_letters/dead_letter_000001.arrow rows=1000 failure_stage=execute error=Constraint Error: CHECK constraint failed on table "events" with expression CHECK((val >= 0))

=== Dead-Letter Isolation (ArrowSqlByName + NOT NULL + shuffled columns) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[Execute] batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/var/folders/x3/_1vnt8qn6t35q6gngl9fn3s00000gn/T/.tmpyywRM0/dead_letters/dead_letter_000001.arrow rows=1000 failure_stage=execute error=Constraint Error: NOT NULL constraint failed: events.tag
test test_dead_letter_not_null_and_arrow_sql_and_continuation ... ok

=== Dead-Letter Isolation (PositionalAppender + CHECK (val >= 0)) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[Flush] batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/var/folders/x3/_1vnt8qn6t35q6gngl9fn3s00000gn/T/.tmpZxeP08/dead_letters/dead_letter_000001.arrow rows=1000 failure_stage=flush error=Failed to append: CHECK constraint failed on table "events" with expression CHECK((val >= 0))
test test_explicit_flush_dead_letter_isolation ... ok

test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.22s

   Doc-tests p5_duckdb_sink

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

Commits after `d088df2` change only this file and add `runs/macos/`.

**Rerun on the commit that added this section (`a6c79f8`), measured (local macOS):** `cargo test --release --locked -- --nocapture` gave **10 passed, 0 failed**; log in [`runs/macos/final_run_at_a6c79f8.log`](runs/macos/final_run_at_a6c79f8.log). In that run the coalesced appender gain was 3.18x on `STANDARD` and 15.31x on `FULL`, the `FORCE CHECKPOINT` took 240.42 ms, `send()` p99 was 0.0005 ms with capacity 4,000, and the longest `send()` with capacity 16 was 236.66 ms. The one commit after `a6c79f8` adds only that log and this paragraph, so it is the eleventh macOS run and is not part of the ten-run ranges above.

---

## Quoted Representative Test Output (`linux-devbox`, [`runs/linux/sequential_run_1.log`](runs/linux/sequential_run_1.log) at `7adf335`)

```text
    Finished `release` profile [optimized] target(s) in 0.12s
     Running unittests src/lib.rs (target/release/deps/p5_duckdb_sink-429497423b36cd1c)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/pipeline_tests.rs (target/release/deps/pipeline_tests-977273a06c74a65f)

running 10 tests
test test_appender_rollback_atomicity_past_internal_flush_and_drop_gotcha ... 
=== Internal Flush Boundary (>204,800 rows: poison AFTER 204,800-row auto-flush (batch 210/216)) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[Flush] replay_stage=flush committed_rows=215000 db_count=215000 distinct_ids=215000 dead_letters=1

=== Internal Flush Boundary (>204,800 rows: poison BEFORE 204,800-row auto-flush (batch 100/216)) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[AppendRecordBatch] replay_stage=flush committed_rows=215000 db_count=215000 distinct_ids=215000 dead_letters=1
=== Implicit Drop Without Explicit flush() Gotcha ===
  tx.commit() returned: Ok(())
  rows persisted in DB: 0
ok
test test_appender_with_columns_shuffled_diagnostic ... 
=== Diagnostic: Appender w/ Dynamic add_column() on Shuffled Schemas ===
  elapsed    = 1.171 s
  throughput = 426967 rows/sec
  flushes    = 5
=== Diagnostic: Zero-Copy Rust RecordBatch::project() + PositionalAppender on Shuffled Schemas ===
  elapsed    = 0.481 s
  throughput = 1038601 rows/sec
  flushes    = 5
ok
test test_checkpoint_backpressure_when_channel_undersized ... 
=== Checkpoint Backpressure (undersized capacity=16) ===
  batches sent / committed            = 100 / 100
  peak channel depth                  = 16 / 16
  flush #1 / FORCE CHECKPOINT / total = 206.00 ms / 825.75 ms / 1031.76 ms
  upstream send p50/p99/max           = 0.0001 ms / 30.18 ms / 1016.73 ms
  sends blocked > 1 ms                = 3
  expected remaining pause at block   = 1016.63 ms (observed max send = 1016.73 ms)
ok
test test_checkpoint_pause_isolation ... 
=== Checkpoint Pause Isolation (capacity=4000) ===
  batches sent / committed            = 1047 / 1047
  upstream send p50/p99/max           = 0.0004 ms / 0.0008 ms / 0.0011 ms
  peak channel depth (overall / cp)   = 990 / 990 (of 4000)
  duckdb flushes / checkpoints        = 33 / 1
  max flush duration                  = 164.76 ms
  max FORCE CHECKPOINT                = 824.77 ms
  sends during FORCE CHECKPOINT       = 825 (p99 = 0.0008 ms, max = 0.0010 ms)
ok
test test_coalescing_and_backend_benchmark ... 
=== Benchmark: 500 batches x 1,000 rows (500,000 rows total) ===
[mode (a): uncoalesced per-batch commit (PositionalAppender)]
  elapsed       = 4.991 s
  throughput    = 100176 rows/sec
  flushes       = 500
  flush p50/p99/max = 9.43 ms / 13.01 ms / 70.87 ms
  live  .duckdb / .wal = 1585152 bytes / 13317743 bytes
  final .duckdb / .wal = 2633728 bytes / 0 bytes
[mode (b): coalesced PositionalAppender (122,880 rows / 250ms)]
  elapsed       = 0.512 s
  throughput    = 976220 rows/sec
  flushes       = 5
  flush p50/p99/max = 82.77 ms / 97.26 ms / 97.26 ms
  live  .duckdb / .wal = 2109440 bytes / 487618 bytes
  final .duckdb / .wal = 3944448 bytes / 0 bytes
[mode (c): coalesced ArrowSqlByName w/ shuffled columns + metadata (122,880 rows / 250ms)]
  elapsed       = 0.972 s
  throughput    = 514563 rows/sec
  flushes       = 5
  flush p50/p99/max = 195.04 ms / 201.78 ms / 201.78 ms
  live  .duckdb / .wal = 2109440 bytes / 487616 bytes
  final .duckdb / .wal = 3944448 bytes / 0 bytes
[supplemental: uncoalesced per-batch commit (ArrowSqlByName)]
  elapsed       = 4.820 s
  throughput    = 103729 rows/sec
  flushes       = 500
  flush p50/p99/max = 9.20 ms / 11.12 ms / 65.72 ms
  live  .duckdb / .wal = 1585152 bytes / 13317741 bytes
  final .duckdb / .wal = 2633728 bytes / 0 bytes
=== Speedup Summary ===
  coalesced PositionalAppender vs uncoalesced Appender : 9.75x
  coalesced ArrowSqlByName     vs uncoalesced Appender : 5.14x
  coalesced ArrowSqlByName     vs uncoalesced ArrowSQL : 4.96x
  coalesced PositionalAppender vs coalesced ArrowSQL   : 1.90x
ok
test test_coalescing_benchmark_fsync_full ... 
=== Benchmark (fsync_mode = FULL): 500 batches x 1,000 rows (500,000 rows total) ===
[mode (a) [fsync_mode=FULL]: uncoalesced per-batch commit (PositionalAppender)]
  elapsed       = 4.900 s
  throughput    = 102045 rows/sec
  flushes       = 500
  flush p50/p99/max = 9.24 ms / 13.44 ms / 71.49 ms
  live  .duckdb / .wal = 1585152 bytes / 13317744 bytes
  final .duckdb / .wal = 2633728 bytes / 0 bytes
[mode (b) [fsync_mode=FULL]: coalesced PositionalAppender (122,880 rows / 250ms)]
  elapsed       = 0.494 s
  throughput    = 1011978 rows/sec
  flushes       = 5
  flush p50/p99/max = 78.36 ms / 87.10 ms / 87.10 ms
  live  .duckdb / .wal = 2109440 bytes / 487622 bytes
  final .duckdb / .wal = 3944448 bytes / 0 bytes
=== Speedup Summary (fsync_mode = FULL) ===
  coalesced PositionalAppender vs uncoalesced Appender : 9.92x
ok
test test_coalescing_time_window_on_slow_trickle ... 
=== Coalescing Time Window on Slow Trickle ===
  batches=8 rows=800 flushes=4 max_rows=10000000 max_wait=60ms
ok
test test_dead_letter_multiple_poisoned_batches_in_one_window ... 
=== Dead-Letter Isolation (3 poisoned batches in 1 window) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[Flush] batches_committed=17 rows_committed=17000 dead_letters=3
ok
test test_dead_letter_not_null_and_arrow_sql_and_continuation ... 
=== Dead-Letter Isolation (PositionalAppender + NOT NULL) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[Flush] batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/tmp/.tmpdxLRwo/dead_letters/dead_letter_000001.arrow rows=1000 failure_stage=flush error=Failed to append: NOT NULL constraint failed: events.tag

=== Dead-Letter Isolation (ArrowSqlByName + CHECK (val >= 0) + shuffled columns) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[Execute] batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/tmp/.tmpUSlqdn/dead_letters/dead_letter_000001.arrow rows=1000 failure_stage=execute error=Constraint Error: CHECK constraint failed on table "events" with expression CHECK((val >= 0))

=== Dead-Letter Isolation (ArrowSqlByName + NOT NULL + shuffled columns) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[Execute] batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/tmp/.tmpr4cPNC/dead_letters/dead_letter_000001.arrow rows=1000 failure_stage=execute error=Constraint Error: NOT NULL constraint failed: events.tag
ok
test test_explicit_flush_dead_letter_isolation ... 
=== Dead-Letter Isolation (PositionalAppender + CHECK (val >= 0)) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[Flush] batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/tmp/.tmpNxTpjY/dead_letters/dead_letter_000001.arrow rows=1000 failure_stage=flush error=Failed to append: CHECK constraint failed on table "events" with expression CHECK((val >= 0))
ok

test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 32.11s

   Doc-tests p5_duckdb_sink

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

---

## Deviations from the Prompt & Current `duckdb` API Differences

1. **`duckdb` `vtab-arrow` API changed from `arrow(?, ?)` raw pointers to safe `ArrowBatchRegistration` + `arrow(?)` `[read: duckdb-1.20001.0/src/vtab/arrow/mod.rs]`:**
   - The prompt guessed `arrow_recordbatch_to_query_params` with `FROM arrow(?, ?)` (from older `duckdb-rs` 1.x releases).
   - In `duckdb 1.20001.0` (DuckDB `v2.0.1`), `ArrowVTab` is registered once via `conn.register_table_function::<ArrowVTab>("arrow")?`, and batches are passed safely via `let reg = ArrowBatchRegistration::new(batch);` with a single `UBIGINT` token parameter:
     ```sql
     INSERT INTO events BY NAME SELECT *, ? AS producer_id, ? AS ingested_at_us FROM arrow(?)
     ```
     bound to `duckdb::params![env.producer_id.as_str(), env.ingested_at_us, &reg]`.
2. **`Appender::append_record_batch` takes `RecordBatch` by value, not `&RecordBatch` `[read: duckdb-1.20001.0/src/appender/arrow.rs]`:**
   - The current signature is `pub fn append_record_batch(&mut self, record_batch: RecordBatch) -> Result<()>`.
3. **Additional `arrow` dependency entry in `Cargo.toml` for Arrow IPC `[read: duckdb-1.20001.0/Cargo.toml]`:**
   - `duckdb 1.20001.0` depends on `arrow = { version = "60", default-features = false, features = ["prettyprint", "ffi"] }` (omitting `"ipc"`). Adding `arrow = { version = "60", default-features = false, features = ["ipc"] }` unifies features on the exact same `arrow 60.2.0` crate so `duckdb::arrow::ipc` works with zero version mismatch.
4. **Envelope metadata handling in `PositionalAppender`:**
   - `PositionalAppender` appends constant `StringArray` (`producer_id`) and `Int64Array` (`ingested_at_us`) columns to each payload `RecordBatch` so Modes (a), (b), and (c) populate the same 6-column `events` table.
5. **Additional configuration & companion tests added during review:**
   - Added `WriterConfig::checkpoint_policy`, `WriterConfig::checkpoint_threshold`, `WriterConfig::fsync_mode`, `FailureStage` tracking on `WriterStats` and `DeadLetterRecord`, and `TIMING_LOCK` serialization across `tests/pipeline_tests.rs`.
   - Kept the three prompt tests on default `fsync_mode` with their assertions intact, and added companion tests for undersized-channel backpressure, `fsync_mode = FULL`, slow-trickle `max_wait` window closing, 3 poisoned batches in one window, >204,800-row auto-flush rollback atomicity, implicit drop without `flush()`, and shuffled-schema Appender alternatives.

---

## Transect Repository Rules Audit (`unsafe` & Workspace Lints)

This standalone findings-only spike is exempt from the root workspace rules under the **maintainer ruling of 2026-12-18** (in the builder brief), not `AGENTS.md`. Auditing `prototypes/p5_duckdb_sink/src/` against root [`Cargo.toml`](../../Cargo.toml) (`[read: Cargo.toml]`):

- **`unsafe` code:** **NONE required.** `src/lib.rs` compiles cleanly with `#![forbid(unsafe_code)]`. Both `Appender::append_record_batch` and `ArrowVTab` / `ArrowBatchRegistration` in `duckdb 1.20001.0` expose safe Rust APIs (`duckdb` and `libduckdb-sys` use `unsafe` internally for FFI).
- **Manifest version:** Both root `Cargo.toml` and `prototypes/p5_duckdb_sink/Cargo.toml` are `0.1.0` (no version mismatch).
- **Items in this spike that root `Cargo.toml`'s production lint tables forbid:**
  - `clippy::expect_used` in library code (`src/writer.rs` on `thread::Builder::spawn`, and 3 `.expect(...)` calls in `src/synth.rs`).
  - `clippy::indexing_slicing` (`src/lib.rs`, `src/synth.rs`) and `clippy::integer_division_remainder_used` (`src/writer.rs`, `src/synth.rs`).
  - `clippy::exhaustive_enums`, `clippy::exhaustive_structs`, `clippy::missing_const_for_fn`, and `clippy::str_to_string` on public library types/helpers.
  - Missing per-dependency decision-0005 rationale notes in `Cargo.toml`.
  - Unparameterized SQL identifier/setting string formatting (`INSERT INTO {table}`, `SET checkpoint_threshold`, `SET fsync_mode` in `src/writer.rs`): production code must quote/validate identifiers and settings strictly.

---

## Untested Limitations

1. **Dead-letter file write failure mid-replay:** In `flush_buffer`, if `write_dead_letter_batch` returns an I/O error on a poisoned batch during individual replay, `?` aborts `run_writer` immediately and drops all remaining buffered batches in that window *after* earlier valid batches in the same replay loop have already been committed.
2. **Ignored rollback errors & indiscriminate error-to-replay routing:** `write_batches_in_tx` discards any error returned by `tx.rollback()` (`let _ = tx.rollback();`), and `flush_buffer` sends *every* `Err` — including `FailureStage::Setup` or `FailureStage::Commit` errors, not only constraint violations — into individual replay and dead-lettering.
3. **Dead-letter filename reuse and truncation:** Dead-letter filenames restart at `dead_letter_000001.arrow` (`stats.dead_letters.len() + 1` per writer start) and use `File::create`, which truncates existing files. Reusing the same `dead_letter_dir` across writer restarts overwrites earlier dead-letter files.
4. **Sustained arrival above the drain rate & multi-GB checkpoint cycles:** Only finite ~1 s pauses with a single 32 MB `FORCE CHECKPOINT;` and 500k-row bursts were tested; sustained overload above DuckDB's steady-state drain rate and multi-GB memory/WAL cycles were not tested.
5. **Process crash / power-loss durability:** Dead-letter `.arrow` files are not written via temp-file + `sync_all` + atomic rename, and crash recovery mid-WAL or mid-dead-letter write was not simulated.
6. **Complex / nested Arrow types, schema drift, and concurrent readers:** Only flat `Int64` and `Utf8` columns with a single writer connection were exercised; `Struct`, `List`, `Map`, `Decimal`, `Timestamp` timezones, `Dictionary`, missing/extra columns (`DEFAULT`s), and concurrent reader connections during `FORCE CHECKPOINT;` were not tested.

---

## Review findings and resolutions

Independent read-only review of `d6920c2`:

| Finding | Verdict | Resolution |
|---|---|---|
| **(A)** `run_benchmark_mode` checked only aggregates and 5 rows; needed full-row formula SQL verification, `flushes == 500` assertion in uncoalesced modes, coalesced flush count printed, and reuse in shuffled diagnostic | Valid | Added `verify_all_benchmark_rows` checking `COUNT(*)`, `COUNT(DISTINCT event_id)`, and `COUNT(*) FILTER (...)` against the exact generating formula for all 6 columns on every row; asserted `stats.flushes == 500` in uncoalesced modes; reused `verify_all_benchmark_rows` and printed flush counts in both halves of `test_appender_with_columns_shuffled_diagnostic` (`7adf335`). |
| **(B)** `test_checkpoint_pause_isolation` asserted `max(flush, checkpoint) > 20 ms` while measuring overlap only against `FORCE CHECKPOINT` | Valid | Changed assertion to check `max_checkpoint > Duration::from_millis(20)` directly and removed unused `max_duckdb_pause` (`7adf335`). |
| **(C)** `test_checkpoint_backpressure_when_channel_undersized` did not assert longest send started inside `[flush #1 start, checkpoint end]` or `expected_remaining_pause > 0` | Valid | Added explicit assertions that `max_sample.started_at >= flush1.started_at && max_sample.started_at <= cp.finished_at` and `expected_remaining_pause > Duration::ZERO` (`7adf335`). |
| **(D)** `crossbeam::Receiver::recv_deadline` receives before checking the deadline under backlog, extending windows past `max_wait`; no test proved slow trickle closes on `max_wait` | Valid | Added `if Instant::now() >= deadline { break; }` before `rx.recv_deadline(deadline)` in `src/writer.rs` and added `test_coalescing_time_window_on_slow_trickle` (`max_rows = 10_000_000`, `max_wait = 60 ms`, 8 batches × 40 ms -> 4 flushes across all 10 runs) (`7adf335`). |
| **(E)** No dead-letter case with 3 poisoned batches in a single window | Valid | Added `test_dead_letter_multiple_poisoned_batches_in_one_window` (3 poisoned batches mixing `CHECK` and `NOT NULL` in 1 window -> 3 distinct `.arrow` files each decoding verbatim, 17 valid batches committed once with exact `COUNT`, `COUNT(DISTINCT event_id)`, and `SUM(event_id)`) (`7adf335`). |
| **(F)** Missing `.arrow` decode/compare in >204,800-row windows and continuation case, and missing `commit_res.is_ok()` assertion in drop case | Valid | Added `.arrow` existence + verbatim `RecordBatch` decode/equality assertions in `verify_above_internal_flush_window` (both before and after auto-flush) and in the continuation test, and asserted `commit_res.is_ok()` in the implicit-drop test (`7adf335`). |
| **(G)** Untested dead-letter limitations missing from `FINDINGS.md` | Valid | Added explicit untested limitations covering mid-replay dead-letter write failure aborting remaining buffered batches, ignored `tx.rollback()` errors and all-error replay routing, and `dead_letter_000001.arrow` restart truncation. |
| **(H)** Overbroad `HELD completely` wording and Hypothesis 1 scope | Valid | Reworded Hypothesis 1 to *held for a finite pause while free capacity covers the arrivals during it; sustained arrival above the drain rate was not tested*, and narrowed the dead-letter verdict strictly to the tested cases. |
| **(I)** Causes needed exact `appender.hpp` citation, removal of unobserved exact count (`500 internal flushes`) and unretained earlier `371,036 rows/s` figure, and strict `[inferred]` tagging | Valid | Cited `duckdb/src/include/duckdb/main/appender.hpp` (`DEFAULT_FLUSH_COUNT = STANDARD_VECTOR_SIZE * 100ULL`) and `vector_size.hpp` (`2048U`); removed the unobserved `500` count and unretained `371,036 rows/s` number; tagged every non-measured/non-read cause `[inferred]`. |
| **(J)** Missing metric/label definitions for flush time, 5-sample p99, "during checkpoint", and benchmark clock start | Valid | Added a dedicated **Measurement & Label Definitions** subsection stating all four definitions explicitly. |
| **(K)** WAL sizes varied by a few bytes ("identical" inaccurate), `>1,000x` wording overstated max/tail ratios, and checkpoint row count needed exact reporting | Valid | Replaced "identical" with exact observed WAL byte ranges (`13,317,738–13,317,747 B` and `487,616–487,625 B`), removed the `>1,000x` claim, and reported exact checkpoint row counts (`1,012k–1,204k` rows across the 10 runs; `1,047,000` in quoted `sequential_run_1.log`). |
| **(L)** Raw Linux repeated-run logs and environment capture not committed or rerun on final code | Valid | Reran 5 default-parallel and 5 sequential runs on final code commit `7adf335` and committed all 10 raw logs plus `env.txt` under `prototypes/p5_duckdb_sink/runs/linux/`. |
| **(M)** Rules audit misattributed exemption to `AGENTS.md`, misnamed `integer_division_remainder_used`, and falsely claimed a version mismatch | Valid | Corrected exemption attribution to the maintainer ruling of 2026-12-18, cited `clippy::integer_division_remainder_used` from root `Cargo.toml`, and noted both manifests are `0.1.0` (no version mismatch). |
| **(N)** Replace inferred macOS paragraph with pointer to manager-owned `Local macOS results (manager)` section | Valid | Replaced the inferred macOS paragraph with a pointer to `## Local macOS results (manager)` and left that section for the manager to populate. |

### Who reviewed, and the manager's notes

- **First review (manager, Claude Fable 5.2, of `6c5e884`):** four points, all fixed at `d3bbe3f`. The checkpoint test's channel (capacity 4,000, at most 3,000 sends) could never fill, so a companion test with capacity 16 was added and the peak depth is printed. Which call raises the constraint error was assumed, so `FailureStage` was added and asserted. Timing tests overlapped other tests, so every test now takes one shared lock. The dead-letter checks gained distinct-count and sum assertions.
- **Second review (Codex `gpt-6-astra`, read-only and static, of `d6920c2`):** fifteen findings, with both hypotheses rated "partly supported by the tests as written". The manager checked them against the source, accepted them, and sent them to the builder as points (A) to (N) in the table above. Findings 1 to 3 of that review (a dead-letter write failure aborts the writer, rollback errors are ignored, a reused dead-letter directory overwrites files) were recorded under **Untested Limitations** and not fixed, because how a real sink should handle them is a design question this spike does not decide.
- **One finding rebutted in part.** The review said the continuation test does not prove the second window was sent after recovery, because it sleeps 120 ms instead of synchronising. The test asserts `flushes == 2` and `fallback_replays == 1`, and the writer handles windows one after another, so a merged window would fail the test. The sleep can make it fail on a slow machine; it cannot make it pass wrongly.
- **Point (D) is fixed in code but not covered by a test.** See **Local macOS results (manager)**, section 6: the slow-trickle test exercises the timeout path, and the backlog case did not reproduce on macOS beyond about 2 ms.
- **Not re-reviewed:** the fixes at `7adf335` were read by the manager and rerun on macOS; they were not sent back to a second reviewer.
