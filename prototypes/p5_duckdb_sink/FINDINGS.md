# Prototype 5 Findings: Decoupled DuckDB Writer (`Appender` vs. `arrow()` SQL + Coalescing + Dead-Letter)

## Measurement Environment

All Linux measurements in this document were captured on the following machine (remote Linux dev container), with raw logs and full environment capture committed under `runs/linux/`:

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

*(Reserved for manager's Apple Silicon macOS measurements.)*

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
