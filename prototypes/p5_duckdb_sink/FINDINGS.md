# Prototype 5 Findings: Decoupled DuckDB Writer (`Appender` vs. `arrow()` SQL + Coalescing + Dead-Letter)

## Measurement Environment

All numbers in this document were measured on the following machine (remote Linux dev container):

- **Label:** `linux-devbox`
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
- **Code commit measured:** `3982283` on branch `prototype/p5-duckdb-sink` (with `TIMING_LOCK` serializing all tests so timing tests never overlap another test in the default parallel run)

Provenance tags used for stated causes throughout this document:
- **`[measured]`** — directly observed in benchmark or test runs on `linux-devbox`.
- **`[read: <path>]`** — directly verified by reading the pinned crate or bundled DuckDB `v2.0.1` source.
- **`[inferred]`** — deduced from measured behavior and/or read source, not independently isolated by profiling.

---

## Hypothesis Verdicts

### Hypothesis 1 — **HELD (bounded by `capacity >= rate × max_pause`)**

> *Placing a bounded in-memory channel (`flume` or `crossbeam-channel`) between an upstream producer/drain thread and the DuckDB writer thread keeps upstream enqueue latency sub-millisecond even while DuckDB blocks for tens/hundreds of milliseconds on disk flushes and `CHECKPOINT`s.*

- **Real operating limit (`capacity >= rate × max_pause`):** Isolation holds **only while the bounded channel has spare capacity to absorb every batch produced during the writer stall** (`flush + FORCE CHECKPOINT`). Once `tx.len()` reaches `CHANNEL_CAPACITY`, `channel.send()` blocks for the remaining duration of the pause `[measured]`.
- **When provisioned above `rate × max_pause` (`test_checkpoint_pause_isolation`, `capacity = 4,000`, rate `= 1 batch/ms`, `linux-devbox`, 5 runs each way at `3982283`) `[measured]`:**
  - Default parallel (`cargo test --release -- --nocapture`):
    - `FORCE CHECKPOINT;` pause: min `840.82 ms` / median **`849.94 ms`** / max `919.98 ms` (max flush `198.29 / 200.93 / 224.25 ms`).
    - Peak channel depth (`tx.len()`) during checkpoint: min `1,042` / median **`1,068`** / max `1,167` of `4,000` (matching `1 batch/ms × (~201 ms flush + ~850 ms checkpoint) ≈ 1,051`).
    - Concurrent sends strictly during `FORCE CHECKPOINT;`: `841 / 850 / 920` batches.
    - Upstream `channel.send()` p99 during checkpoint: min `0.0007 ms` / median **`0.0008 ms`** / max `0.0010 ms`; overall p99 `0.0008 / 0.0008 / 0.0010 ms`, max `0.0010 / 0.0057 / 0.0089 ms` (> 1,000x below `< 1 ms`).
  - Sequential (`--test-threads=1`):
    - `FORCE CHECKPOINT;` pause: min `804.43 ms` / median **`824.44 ms`** / max `853.84 ms` (max flush `166.40 / 174.88 / 191.69 ms`).
    - Peak channel depth (`tx.len()`) during checkpoint: min `983` / median **`1,017`** / max `1,023` of `4,000`.
    - Upstream `channel.send()` p99 during checkpoint: `0.0007 / 0.0008 / 0.0009 ms`; overall p99 `0.0008 / 0.0009 / 0.0010 ms`, max `0.0011 / 0.0014 / 0.0045 ms`.
- **When undersized below `rate × max_pause` (`test_checkpoint_backpressure_when_channel_undersized`, `capacity = 16`, rate `= 1 batch/ms`, `linux-devbox`, 5 runs each way at `3982283`) `[measured]`:**
  - Default parallel: channel filled to **`16 / 16`** in all 5 runs; total flush #1 + `FORCE CHECKPOINT;` pause `965.93 / 1,012.24 / 1,024.74 ms`; longest `channel.send()` blocked for **`954.98 / 997.53 / 1,024.82 ms`** (within `~0.1 ms` of the exact remaining pause until `FORCE CHECKPOINT;` returned: `954.91 / 997.39 / 1,024.72 ms`), pushing send p99 to `31.05 / 32.05 / 38.35 ms`.
  - Sequential: channel filled to **`16 / 16`** in all 5 runs; total pause `998.54 / 1,013.34 / 1,053.67 ms`; longest `channel.send()` blocked for **`984.40 / 996.76 / 1,040.61 ms`** (remaining pause `984.30 / 996.71 / 1,040.52 ms`), pushing send p99 to `31.22 / 32.14 / 39.41 ms`.

### Hypothesis 2 — **PARTLY (throughput half is platform- and `fsync_mode`-dependent; dead-letter & explicit `flush()` isolation HELD)**

> *Coalescing small `RecordBatch`es (e.g., 1,000 rows) into bulk transactions (~122,880 rows or 250 ms window) yields a >5x throughput gain over per-batch commits, and calling explicit `appender.flush()` (or per-batch savepoints/isolation) reliably catches constraint violations so bad batches can be written to a dead-letter Arrow IPC file without losing valid batches in the stream.*

1. **Throughput half (`>5x` gain) — platform-, backend-, and `fsync_mode`-dependent:**
   - **On `linux-devbox` (5 runs each way at `3982283`) `[measured]`:**
     - Coalesced `PositionalAppender` vs. uncoalesced per-batch `PositionalAppender` (default `fsync_mode = STANDARD`):
       - Default parallel: min `9.32x` / median **`9.58x`** / max `9.81x` (`983,173 / 999,535 / 1,013,551 rows/s` vs. `101,893 / 104,378 / 108,777 rows/s`).
       - Sequential (`--test-threads=1`): min `9.04x` / median **`9.21x`** / max `9.44x` (`964,311 / 974,898 / 994,489 rows/s` vs. `104,734 / 105,361 / 106,703 rows/s`).
       - Live `.duckdb.wal` shrunk from **`13.32 MB`** (500 uncoalesced commits) to **`488 KB`** (~27x smaller) `[measured]`.
     - Coalesced `PositionalAppender` vs. uncoalesced (`fsync_mode = FULL`, `test_coalescing_benchmark_fsync_full`):
       - Default parallel: min `9.42x` / median **`9.82x`** / max `10.04x`.
       - Sequential (`--test-threads=1`): min `9.16x` / median **`9.53x`** / max `9.66x`.
     - Coalesced `ArrowSqlByName` (shuffled columns + SQL-injected metadata, reused `tx.prepare` per transaction):
       - Vs. uncoalesced `PositionalAppender`: `4.41x / 4.58x / 4.98x` (parallel) and `4.66x / 4.70x / 4.90x` (sequential) — **below `5x` in all 10 runs on `linux-devbox`** (`460k–513k rows/s`) `[measured]`.
       - Vs. uncoalesced `ArrowSqlByName`: `4.53x / 4.94x / 5.26x` (parallel) and `4.56x / 4.84x / 5.13x` (sequential) — straddling `5x` `[measured]`.
   - **Why the throughput gain is platform- and `fsync_mode`-dependent:**
     - **`[read: duckdb/src/include/duckdb/main/settings.hpp (FsyncModeSetting)]`:** DuckDB `v2.0.1`'s `fsync_mode` setting defaults to `"STANDARD"` (`STANDARD`, `NONE`, or `FULL`); its description explicitly states `"FULL uses fullfsync on macOS."`
     - **`[read: duckdb/src/common/local_file_system.cpp (LocalFileSystem::FileSync)]`:** `#ifdef F_FULLFSYNC` only calls `::fcntl(fd, F_FULLFSYNC)` when `fsync_mode == FileSyncMode::FULL`. When `fsync_mode == STANDARD` (or when `F_FULLFSYNC` is not defined, as on Linux), Unix falls through to `::fdatasync(fd)` (under `DUCKDB_HAVE_FDATASYNC`) or `::fsync(fd)`.
     - **`[measured]` on `linux-devbox`:** `fsync_mode = FULL` (`9.42x–10.04x` parallel, `9.16x–9.66x` sequential) matches default `STANDARD` (`9.32x–9.81x` parallel, `9.04x–9.44x` sequential) within noise, confirming `STANDARD` and `FULL` take the same sync path on Linux.
     - **`[inferred]` for macOS:** Because macOS defines `F_FULLFSYNC` and plain `fsync` does not flush the drive write cache, default `STANDARD` per-batch commits on macOS avoid `F_FULLFSYNC` barriers and are substantially cheaper relative to coalesced transactions than on Linux; enabling `fsync_mode = FULL` forces `F_FULLFSYNC` per commit and is expected to widen the coalescing gain (macOS Apple M5 Pro figures for both default and `fsync_mode = FULL` will be appended by the manager after rerun).
   - **Why `ArrowSqlByName` is ~1.9x–2.1x slower than `PositionalAppender` on 1,000-row batches:**
     - **`[measured]`:** Coalesced `PositionalAppender` beat coalesced `ArrowSqlByName` by `1.92x / 2.05x / 2.15x` (parallel) and `1.91x / 1.92x / 2.02x` (sequential). Switching `ArrowSqlByName` from per-batch `tx.execute` (`371,036 rows/s` in an earlier single run) to reusing `tx.prepare` per transaction lifted it to `~494k–502k rows/s` `[measured]`.
     - **`[read: duckdb-1.20001.0/src/vtab/arrow/mod.rs]` & `[read: duckdb-1.20001.0/src/appender/arrow.rs]`:** Both backends convert Arrow slices through `record_batch_to_duckdb_data_chunk`.
     - **`[read: duckdb-1.20001.0/src/vtab/arrow/tests/registration.rs (test_prepared_statement_follows_registration_lifetime)]`:** DuckDB 2.0 re-binds a prepared statement on every execution.
     - **`[inferred]`:** Executing 500 separate `INSERT INTO ... BY NAME ... FROM arrow(?)` statements (123 per coalesced transaction) pays per-batch SQL re-binding, query planning, and `ArrowVTab` bind/init/scan overhead that `Appender` avoids.
   - **Shuffled-schema alternatives (`test_appender_with_columns_shuffled_diagnostic`, `linux-devbox`, 5 runs each way) `[measured]`:**
     - `Appender::clear_columns()` + `add_column()` on alternating shuffled schemas: `401,921 / 411,450 / 423,779 rows/s` (parallel), `415,476 / 419,385 / 427,492 rows/s` (sequential). **`[read: duckdb-1.20001.0/src/appender/mod.rs (Appender::add_column, Appender::clear_columns)]`:** Both methods flush pending buffered rows before changing the active column list. **`[inferred]`:** Rotating schemas on every batch triggered 500 internal flushes, causing the drop below `ArrowSqlByName`.
     - Zero-copy Rust `RecordBatch::project(&indices)` (by-name `Arc` column reorder) + `PositionalAppender`: **`1,028,212 / 1,078,369 / 1,128,604 rows/s`** (parallel), **`1,040,401 / 1,048,955 / 1,077,420 rows/s`** (sequential) — matching canonical `PositionalAppender` throughput while preserving shuffled-column resilience `[measured]`.

2. **Dead-letter & explicit `flush()` half — HELD completely (`linux-devbox`) `[measured]`:**
   - Explicit `FailureStage` instrumentation proved which exact DuckDB call raised every constraint violation rather than assuming it:
     - `PositionalAppender` (51,000 rows < 204,800 internal auto-flush threshold), both `CHECK (val >= 0)` and `NOT NULL`: coalesced failure raised at **`FailureStage::Flush`**; individual 1,000-row replay failure raised at **`FailureStage::Flush`** `[measured]`.
     - `PositionalAppender` (> 204,800-row window, 216,000 rows total, `max_rows = 250,000`):
       - Poison at batch 210/216 (*after* DuckDB's internal ~204,800-row auto-flush): coalesced failure raised at **`FailureStage::Flush`**, replay failure raised at **`FailureStage::Flush`**, `tx.rollback()` reverted all internally-flushed rows cleanly (`COUNT(*) = COUNT(DISTINCT event_id) = 215,000` and exact `SUM(event_id)`) `[measured]`.
       - Poison at batch 100/216 (*before* DuckDB's internal ~204,800-row auto-flush): coalesced failure raised at **`FailureStage::AppendRecordBatch`** when DuckDB's internal auto-flush triggered around row 204,800, while individual 1,000-row replay caught it at **`FailureStage::Flush`**; `tx.rollback()` and replay again yielded `COUNT(*) = COUNT(DISTINCT event_id) = 215,000` and exact `SUM(event_id)` `[measured]`.
     - `ArrowSqlByName` (shuffled columns), both `CHECK (val >= 0)` and `NOT NULL`: coalesced failure raised at **`FailureStage::Execute`**; individual replay failure raised at **`FailureStage::Execute`** `[measured]`.
   - **Silent data loss without explicit `flush()`:** **`[read: duckdb-1.20001.0/src/appender/mod.rs (Appender::flush, Drop for Appender)]`:** `Drop` calls `duckdb_appender_destroy` and discards flush errors. **`[measured]`:** Appending a 100-row poisoned batch, dropping the `Appender` without calling `flush()`, and calling `tx.commit()` caused `tx.commit()` to return **`Ok(())`** with **`0` rows persisted**.
   - **Important design caveats of this prototype's dead-letter implementation:**
     - **Envelope metadata is dropped from `.arrow` files:** `write_dead_letter_batch` writes `env.batch` verbatim so reading the `.arrow` IPC file reproduces `decoded == env.batch` exactly. As a result, **`producer_id` and `ingested_at_us` (plus `failure_stage` and `error`) are NOT persisted in the `.arrow` file** — they exist only on the in-memory `DeadLetterRecord`. A production sink would need to attach them (e.g., IPC schema/custom metadata, appended columns, or a sidecar manifest).
     - **Any error dead-letters a batch, not only constraint errors:** `flush_buffer` catches *any* `Err` from `write_batches_in_tx` (whether `CHECK`/`NOT NULL`, schema/type conversion error, disk-full / `IOException`, or fatal `fsync` error) and routes batches that fail replay to dead-letter `.arrow` files. A production sink must classify permanent data/constraint errors separately from transient/infrastructure errors so healthy batches are not mis-quarantined during disk/IO outages.

---

## Multi-Run Benchmark Tables (`linux-devbox`, 5 Runs Each Way at `3982283`)

All tests in `tests/pipeline_tests.rs` acquire `TIMING_LOCK`, so default-parallel runs never overlap benchmark or checkpoint tests with another test.

### 1. Throughput & Speedup — Default Parallel (`cargo test --release -- --nocapture`, 5 runs, `linux-devbox`)

| Mode (`linux-devbox`, default parallel, 5 runs) | Elapsed min / med / max | Throughput min / med / max | Flush p99 min / med / max | Speedup vs. Mode (a) min / med / max |
|---|---:|---:|---:|---:|
| (a) Uncoalesced `PositionalAppender` (`STANDARD`) | 4.597 / 4.790 / 4.907 s | 101,893 / 104,378 / 108,777 rows/s | 10.47 / 10.91 / 10.97 ms | 1.00x |
| (b) Coalesced `PositionalAppender` (`STANDARD`) | 0.493 / 0.500 / 0.509 s | 983,173 / 999,535 / 1,013,551 rows/s | 87.38 / 90.29 / 94.82 ms | **9.32x / 9.58x / 9.81x** |
| (c) Coalesced `ArrowSqlByName` (shuffled + metadata, `STANDARD`) | 0.978 / 1.011 / 1.086 s | 460,334 / 494,318 / 511,158 rows/s | 206.38 / 213.54 / 231.23 ms | **4.41x / 4.58x / 4.98x** *(vs. uncoalesced SQL: 4.53x / 4.94x / 5.26x)* |
| Supplemental: Uncoalesced `ArrowSqlByName` (`STANDARD`) | 4.907 / 4.994 / 5.201 s | 96,142 / 100,122 / 101,888 rows/s | 11.18 / 11.78 / 13.28 ms | — |
| (a) Uncoalesced `PositionalAppender` (`fsync_mode = FULL`) | 4.782 / 4.940 / 5.149 s | 97,101 / 101,222 / 104,554 rows/s | 11.32 / 12.11 / 13.10 ms | 1.00x (FULL baseline) |
| (b) Coalesced `PositionalAppender` (`fsync_mode = FULL`) | 0.485 / 0.508 / 0.524 s | 953,937 / 984,657 / 1,030,918 rows/s | 84.62 / 87.13 / 92.83 ms | **9.42x / 9.82x / 10.04x** (vs. FULL (a)) |
| Diagnostic: `Appender` + dynamic `add_column()` (shuffled) | — | 401,921 / 411,450 / 423,779 rows/s | — | — |
| Diagnostic: Zero-copy `RecordBatch::project()` + `PositionalAppender` (shuffled) | — | 1,028,212 / 1,078,369 / 1,128,604 rows/s | — | — |

### 2. Throughput & Speedup — Sequential (`cargo test --release -- --nocapture --test-threads=1`, 5 runs, `linux-devbox`)

| Mode (`linux-devbox`, `--test-threads=1`, 5 runs) | Elapsed min / med / max | Throughput min / med / max | Flush p99 min / med / max | Speedup vs. Mode (a) min / med / max |
|---|---:|---:|---:|---:|
| (a) Uncoalesced `PositionalAppender` (`STANDARD`) | 4.686 / 4.746 / 4.774 s | 104,734 / 105,361 / 106,703 rows/s | 12.00 / 12.61 / 13.38 ms | 1.00x |
| (b) Coalesced `PositionalAppender` (`STANDARD`) | 0.503 / 0.513 / 0.519 s | 964,311 / 974,898 / 994,489 rows/s | 89.16 / 93.61 / 105.06 ms | **9.04x / 9.21x / 9.44x** |
| (c) Coalesced `ArrowSqlByName` (shuffled + metadata, `STANDARD`) | 0.974 / 0.996 / 1.014 s | 493,233 / 501,863 / 513,189 rows/s | 203.04 / 210.40 / 216.68 ms | **4.66x / 4.70x / 4.90x** *(vs. uncoalesced SQL: 4.56x / 4.84x / 5.13x)* |
| Supplemental: Uncoalesced `ArrowSqlByName` (`STANDARD`) | 4.625 / 4.865 / 4.996 s | 100,084 / 102,770 / 108,118 rows/s | 11.33 / 11.57 / 12.18 ms | — |
| (a) Uncoalesced `PositionalAppender` (`fsync_mode = FULL`) | 4.629 / 4.688 / 4.876 s | 102,539 / 106,654 / 108,025 rows/s | 10.19 / 10.64 / 11.20 ms | 1.00x (FULL baseline) |
| (b) Coalesced `PositionalAppender` (`fsync_mode = FULL`) | 0.488 / 0.505 / 0.506 s | 987,459 / 990,404 / 1,024,762 rows/s | 82.42 / 86.28 / 87.82 ms | **9.16x / 9.53x / 9.66x** (vs. FULL (a)) |
| Diagnostic: `Appender` + dynamic `add_column()` (shuffled) | — | 415,476 / 419,385 / 427,492 rows/s | — | — |
| Diagnostic: Zero-copy `RecordBatch::project()` + `PositionalAppender` (shuffled) | — | 1,040,401 / 1,048,955 / 1,077,420 rows/s | — | — |

### 3. On-Disk Sizes (500,000 rows, `linux-devbox`, identical across runs) `[measured]`

| Mode | Live `.duckdb` / `.wal` (open conn) | Final `.duckdb` / `.wal` (after close) |
|---|---:|---:|
| Uncoalesced per-batch (Appender or ArrowSQL, `STANDARD` or `FULL`) | 1,585,152 B / 13,317,743 B | 2,633,728 B / 0 B |
| Coalesced 122,880 rows (Appender or ArrowSQL, `STANDARD` or `FULL`) | 2,109,440 B / 487,619 B | 3,944,448 B / 0 B |

### 4. Checkpoint Isolation vs. Backpressure (`linux-devbox`, 5 runs each way at `3982283`) `[measured]`

| Test / Run mode (`linux-devbox`) | Peak depth (`tx.len()`) min / med / max | `FORCE CHECKPOINT;` min / med / max | Send p99 (overall) min / med / max | Max send latency min / med / max |
|---|---:|---:|---:|---:|
| Isolation (`cap=4000`), default parallel | 1,042 / 1,068 / 1,167 | 840.82 / 849.94 / 919.98 ms | 0.0008 / 0.0008 / 0.0010 ms | 0.0010 / 0.0057 / 0.0089 ms |
| Isolation (`cap=4000`), `--test-threads=1` | 983 / 1,017 / 1,023 | 804.43 / 824.44 / 853.84 ms | 0.0008 / 0.0009 / 0.0010 ms | 0.0011 / 0.0014 / 0.0045 ms |
| Backpressure (`cap=16`), default parallel | 16 / 16 / 16 | 795.41 / 812.79 / 833.00 ms *(total pause: 965.93 / 1,012.24 / 1,024.74 ms)* | 31.05 / 32.05 / 38.35 ms | **954.98 / 997.53 / 1,024.82 ms** |
| Backpressure (`cap=16`), `--test-threads=1` | 16 / 16 / 16 | 806.99 / 821.46 / 857.96 ms *(total pause: 998.54 / 1,013.34 / 1,053.67 ms)* | 31.22 / 32.14 / 39.41 ms | **984.40 / 996.76 / 1,040.61 ms** |

### 5. Dead-Letter Isolation Matrix (`linux-devbox`, `3982283`) `[measured]`

| Scenario | Coalesced `FailureStage` | Individual replay `FailureStage` | DB verification (`COUNT(*)`, `COUNT(DISTINCT event_id)`, `SUM(event_id)`) | `.arrow` round-trip |
|---|---|---|---|---|
| `PositionalAppender` + `CHECK (val >= 0)` (51k rows) | `Flush` | `Flush` | `50,000` / `50,000` / exact match (`0` poison rows) | Exact (`==`) |
| `PositionalAppender` + `NOT NULL` (51k rows) | `Flush` | `Flush` | `50,000` / `50,000` / exact match (`0` poison rows) | Exact (`==`) |
| `ArrowSqlByName` + `CHECK (val >= 0)` + shuffled cols (51k rows) | `Execute` | `Execute` | `50,000` / `50,000` / exact match (`0` poison rows) | Exact (`==`) |
| `ArrowSqlByName` + `NOT NULL` + shuffled cols (51k rows) | `Execute` | `Execute` | `50,000` / `50,000` / exact match (`0` poison rows) | Exact (`==`) |
| `PositionalAppender` > 204,800 rows: poison AFTER auto-flush (batch 210/216) | `Flush` | `Flush` | `215,000` / `215,000` / exact match | Exact (`==`) |
| `PositionalAppender` > 204,800 rows: poison BEFORE auto-flush (batch 100/216) | `AppendRecordBatch` | `Flush` | `215,000` / `215,000` / exact match | Exact (`==`) |
| `PositionalAppender` continuation window after recovery | `Flush` | `Flush` | Window 2 committed cleanly (`4,000` total rows) | Exact (`==`) |
| `PositionalAppender` *without* explicit `flush()` (drop gotcha) | — | — | `tx.commit()` returned `Ok(())`, `0` rows persisted | — |

---

## Quoted Representative Test Output (`linux-devbox`, `cargo test --release -- --nocapture --test-threads=1`, Run 1 of 5 at `3982283`)

```text
    Finished `release` profile [optimized] target(s) in 0.12s
     Running unittests src/lib.rs (target/release/deps/p5_duckdb_sink-429497423b36cd1c)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/pipeline_tests.rs (target/release/deps/pipeline_tests-977273a06c74a65f)

running 8 tests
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
  elapsed    = 1.188 s
  throughput = 420818 rows/sec
=== Diagnostic: Zero-Copy Rust RecordBatch::project() + PositionalAppender on Shuffled Schemas ===
  elapsed    = 0.477 s
  throughput = 1048383 rows/sec
ok
test test_checkpoint_backpressure_when_channel_undersized ... 
=== Checkpoint Backpressure (undersized capacity=16) ===
  batches sent / committed            = 100 / 100
  peak channel depth                  = 16 / 16
  flush #1 / FORCE CHECKPOINT / total = 195.71 ms / 857.96 ms / 1053.67 ms
  upstream send p50/p99/max           = 0.0000 ms / 31.22 ms / 1040.61 ms
  sends blocked > 1 ms                = 3
  expected remaining pause at block   = 1040.52 ms (observed max send = 1040.61 ms)
ok
test test_checkpoint_pause_isolation ... 
=== Checkpoint Pause Isolation (capacity=4000) ===
  batches sent / committed            = 1080 / 1080
  upstream send p50/p99/max           = 0.0004 ms / 0.0008 ms / 0.0011 ms
  peak channel depth (overall / cp)   = 1023 / 1023 (of 4000)
  duckdb flushes / checkpoints        = 34 / 1
  max flush duration                  = 166.40 ms
  max FORCE CHECKPOINT                = 853.84 ms
  sends during FORCE CHECKPOINT       = 854 (p99 = 0.0007 ms, max = 0.0008 ms)
ok
test test_coalescing_and_backend_benchmark ... 
=== Benchmark: 500 batches x 1,000 rows (500,000 rows total) ===
[mode (a): uncoalesced per-batch commit (PositionalAppender)]
  elapsed       = 4.766 s
  throughput    = 104900 rows/sec
  flushes       = 500
  flush p50/p99/max = 9.03 ms / 13.34 ms / 61.26 ms
  live  .duckdb / .wal = 1585152 bytes / 13317744 bytes
  final .duckdb / .wal = 2633728 bytes / 0 bytes
[mode (b): coalesced PositionalAppender (122,880 rows / 250ms)]
  elapsed       = 0.518 s
  throughput    = 966026 rows/sec
  flushes       = 5
  flush p50/p99/max = 80.39 ms / 94.86 ms / 94.86 ms
  live  .duckdb / .wal = 2109440 bytes / 487619 bytes
  final .duckdb / .wal = 3944448 bytes / 0 bytes
[mode (c): coalesced ArrowSqlByName w/ shuffled columns + metadata (122,880 rows / 250ms)]
  elapsed       = 0.989 s
  throughput    = 505341 rows/sec
  flushes       = 5
  flush p50/p99/max = 201.94 ms / 209.23 ms / 209.23 ms
  live  .duckdb / .wal = 2109440 bytes / 487619 bytes
  final .duckdb / .wal = 3944448 bytes / 0 bytes
[supplemental: uncoalesced per-batch commit (ArrowSqlByName)]
  elapsed       = 4.865 s
  throughput    = 102770 rows/sec
  flushes       = 500
  flush p50/p99/max = 9.36 ms / 11.57 ms / 64.78 ms
  live  .duckdb / .wal = 1585152 bytes / 13317743 bytes
  final .duckdb / .wal = 2633728 bytes / 0 bytes
=== Speedup Summary ===
  coalesced PositionalAppender vs uncoalesced Appender : 9.21x
  coalesced ArrowSqlByName     vs uncoalesced Appender : 4.82x
  coalesced ArrowSqlByName     vs uncoalesced ArrowSQL : 4.92x
  coalesced PositionalAppender vs coalesced ArrowSQL   : 1.91x
ok
test test_coalescing_benchmark_fsync_full ... 
=== Benchmark (fsync_mode = FULL): 500 batches x 1,000 rows (500,000 rows total) ===
[mode (a) [fsync_mode=FULL]: uncoalesced per-batch commit (PositionalAppender)]
  elapsed       = 4.672 s
  throughput    = 107021 rows/sec
  flushes       = 500
  flush p50/p99/max = 8.95 ms / 10.90 ms / 72.57 ms
  live  .duckdb / .wal = 1585152 bytes / 13317743 bytes
  final .duckdb / .wal = 2633728 bytes / 0 bytes
[mode (b) [fsync_mode=FULL]: coalesced PositionalAppender (122,880 rows / 250ms)]
  elapsed       = 0.490 s
  throughput    = 1020118 rows/sec
  flushes       = 5
  flush p50/p99/max = 79.53 ms / 86.94 ms / 86.94 ms
  live  .duckdb / .wal = 2109440 bytes / 487620 bytes
  final .duckdb / .wal = 3944448 bytes / 0 bytes
=== Speedup Summary (fsync_mode = FULL) ===
  coalesced PositionalAppender vs uncoalesced Appender : 9.53x
ok
test test_dead_letter_not_null_and_arrow_sql_and_continuation ... 
=== Dead-Letter Isolation (PositionalAppender + NOT NULL) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[Flush] batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/tmp/.tmpBuPuny/dead_letters/dead_letter_000001.arrow rows=1000 failure_stage=flush error=Failed to append: NOT NULL constraint failed: events.tag

=== Dead-Letter Isolation (ArrowSqlByName + CHECK (val >= 0) + shuffled columns) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[Execute] batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/tmp/.tmpNMbdap/dead_letters/dead_letter_000001.arrow rows=1000 failure_stage=execute error=Constraint Error: CHECK constraint failed on table "events" with expression CHECK((val >= 0))

=== Dead-Letter Isolation (ArrowSqlByName + NOT NULL + shuffled columns) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[Execute] batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/tmp/.tmprFltFy/dead_letters/dead_letter_000001.arrow rows=1000 failure_stage=execute error=Constraint Error: NOT NULL constraint failed: events.tag
ok
test test_explicit_flush_dead_letter_isolation ... 
=== Dead-Letter Isolation (PositionalAppender + CHECK (val >= 0)) ===
  flushes=1 fallback_replays=1 coalesced_failure_stages=[Flush] batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/tmp/.tmpMHsAw2/dead_letters/dead_letter_000001.arrow rows=1000 failure_stage=flush error=Failed to append: CHECK constraint failed on table "events" with expression CHECK((val >= 0))
ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 30.45s

   Doc-tests p5_duckdb_sink

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

---

## Deviations from the Prompt & Current `duckdb` API Differences

1. **`duckdb` `vtab-arrow` API changed from `arrow(?, ?)` raw pointers to safe `ArrowBatchRegistration` + `arrow(?)` `[read: duckdb-1.20001.0/src/vtab/arrow/mod.rs]`:**
   - The prompt guessed `arrow_recordbatch_to_query_params` with `FROM arrow(?, ?)` (from older `duckdb-rs` 1.x releases).
   - In `duckdb 1.20001.0` (DuckDB `v2.0.1`), `ArrowVTab` is registered once via `conn.register_table_function::<ArrowVTab>("arrow")?`, and batches are passed safely via `let reg = ArrowBatchRegistration::new(batch);` with a **single** `UBIGINT` token parameter:
     ```sql
     INSERT INTO events BY NAME SELECT *, ? AS producer_id, ? AS ingested_at_us FROM arrow(?)
     ```
     bound to `duckdb::params![env.producer_id.as_str(), env.ingested_at_us, &reg]`.
2. **`Appender::append_record_batch` takes `RecordBatch` by value, not `&RecordBatch` `[read: duckdb-1.20001.0/src/appender/arrow.rs]`:**
   - The current signature is `pub fn append_record_batch(&mut self, record_batch: RecordBatch) -> Result<()>`.
3. **Additional `arrow` dependency entry in `Cargo.toml` for Arrow IPC `[read: duckdb-1.20001.0/Cargo.toml]`:**
   - The prompt listed only `duckdb`, `crossbeam-channel`, and `tempfile` and asked to use `duckdb::arrow` directly.
   - Because `duckdb 1.20001.0` depends on `arrow = { version = "60", default-features = false, features = ["prettyprint", "ffi"] }` (omitting `"ipc"`), `Cargo.toml` adds `arrow = { version = "60", default-features = false, features = ["ipc"] }` to unify features on the exact same `arrow 60.2.0` crate so `duckdb::arrow::ipc` works with zero version mismatch.
4. **Envelope metadata handling in `PositionalAppender`:**
   - To make Modes (a), (b), and (c) populate the exact same 6-column `events` table, `PositionalAppender` appends constant `StringArray` (`producer_id`) and `Int64Array` (`ingested_at_us`) columns to each payload `RecordBatch` before `append_record_batch`.
5. **Additional configuration & tests requested during review:**
   - Added `WriterConfig::checkpoint_policy`, `WriterConfig::checkpoint_threshold`, `WriterConfig::fsync_mode`, `FailureStage` tracking on `WriterStats` and `DeadLetterRecord`, and `TIMING_LOCK` serialization across `tests/pipeline_tests.rs`.
   - Added companion tests `test_checkpoint_backpressure_when_channel_undersized`, `test_coalescing_benchmark_fsync_full`, `test_dead_letter_not_null_and_arrow_sql_and_continuation`, `test_appender_rollback_atomicity_past_internal_flush_and_drop_gotcha`, and `test_appender_with_columns_shuffled_diagnostic` while keeping all three prompt tests and their assertions intact on DuckDB's default `fsync_mode`.

---

## Transect Repository Rules Audit (`unsafe` & Workspace Lints)

Although this standalone spike is exempt from the root workspace rules, `prototypes/p5_duckdb_sink/src/` was audited against `transect`'s `AGENTS.md` invariants:

- **`unsafe` code:** **NONE required.** `src/lib.rs` compiles cleanly with `#![forbid(unsafe_code)]`. Both `Appender::append_record_batch` and `ArrowVTab` / `ArrowBatchRegistration` in `duckdb 1.20001.0` expose safe Rust APIs (`duckdb` and `libduckdb-sys` use `unsafe` internally for FFI).
- **Items in this spike that `transect`'s production lint tables forbid:**
  - `.expect(...)` in library code (`src/writer.rs` on `thread::Builder::spawn`, and 3 `.expect(...)` calls in `src/synth.rs`). Production code would propagate `Result` and keep synthetic generators under `#[cfg(test)]`.
  - Unchecked slice indexing (`src/lib.rs`, `src/synth.rs`) and `%` / integer arithmetic (`src/writer.rs`, `src/synth.rs`) rejected by `clippy::indexing_slicing` / `clippy::arithmetic_side_effects` / `clippy::integer_division` outside tests.
  - Missing per-dependency decision-0005 rationale notes and standalone version (`0.1.0`) vs. root workspace version.
  - Unparameterized SQL identifier interpolation (`format!("INSERT INTO {table} BY NAME ...")` and `SET checkpoint_threshold` / `SET fsync_mode` string formatting in `src/writer.rs`): production code must validate/quote identifiers and enum values strictly.

---

## What Could Not Be Tested Here

1. **macOS (Apple Silicon) measurements for both default `fsync_mode = STANDARD` and `fsync_mode = FULL`:** This builder ran in a remote Linux x86_64 KVM container on `overlayfs`, where `F_FULLFSYNC` is not defined. The manager will append the Apple Silicon macOS figures after `DONE`.
2. **Sustained multi-GB ingestion & repeated checkpoint cycles:** Only single 32 MB `FORCE CHECKPOINT;` pauses and 500k-row bursts were measured.
3. **Process crash / power-loss durability mid-WAL or mid-dead-letter write:** Dead-letter `.arrow` files are written directly via `File::create` (not temp-file + `sync_all` + atomic rename), and abrupt crash recovery was not simulated.
4. **Complex / nested Arrow types and schema drift:** Only flat `Int64` and `Utf8` columns were tested; `Struct`, `List`, `Map`, `Decimal`, `Timestamp` timezones, `Dictionary`, and missing/extra columns (table `DEFAULT`s / schema evolution) were not exercised.
5. **Concurrent reader connections during `FORCE CHECKPOINT;`:** Only a single writer connection was active during ingestion.
