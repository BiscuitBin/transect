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
- **Commit tested (code):** `6c5e884` on branch `prototype/p5-duckdb-sink`

---

## Hypothesis Verdicts

### Hypothesis 1 — **HELD**

> *Placing a bounded in-memory channel (`flume` or `crossbeam-channel`) between an upstream producer/drain thread and the DuckDB writer thread keeps upstream enqueue latency sub-millisecond even while DuckDB blocks for tens/hundreds of milliseconds on disk flushes and `CHECKPOINT`s.*

- **Measured on `linux-devbox` (Ubuntu 24.04.5 LTS, x86_64, 4-core Xeon @ 2.30 GHz, remote container):**
  - Sequential run (`cargo test --release -- --nocapture --test-threads=1`):
    - Max DuckDB flush duration: **`191.86 ms`**
    - Explicit `FORCE CHECKPOINT;` pause (32,000 rows × 1,024-byte high-entropy ASCII ≈ 32 MB): **`837.16 ms`** (> 40x above the 20 ms threshold)
    - Upstream batches sent concurrently *strictly inside* the `FORCE CHECKPOINT;` interval: **`837` batches** (1 batch/ms pacing)
    - Upstream `channel.send()` latency during `FORCE CHECKPOINT;`: **p99 = `0.0007 ms` (0.7 µs)**, **max = `0.0209 ms` (20.9 µs)**
    - Upstream `channel.send()` latency overall (`1,094` batches): **p50 = `0.0004 ms`**, **p99 = `0.0008 ms`**, **max = `0.0209 ms`** (> 1,000x below the `< 1 ms` bound)
  - Parallel run (`cargo test --release -- --nocapture`):
    - Explicit `FORCE CHECKPOINT;` pause: **`1,022.62 ms`**
    - Concurrent upstream sends during `FORCE CHECKPOINT;`: **`1,023` batches**
    - Upstream `channel.send()` latency overall (`1,332` batches): **p99 = `0.0008 ms`**, **max = `0.0744 ms`**; during checkpoint: **p99 = `0.0008 ms`**, **max = `0.0744 ms`**
- **Operational caveat:** Channel capacity must exceed `(upstream_batch_rate × max_checkpoint_pause)` (the test used capacity `4,000` for 1 batch/ms across a ~1 s pause). Once a bounded channel fills, `send()` intentionally blocks to exert backpressure.

### Hypothesis 2 — **PARTLY**

> *Coalescing small `RecordBatch`es (e.g., 1,000 rows) into bulk transactions (~122,880 rows or 250 ms window) yields a >5x throughput gain over per-batch commits, and calling explicit `appender.flush()` (or per-batch savepoints/isolation) reliably catches constraint violations so bad batches can be written to a dead-letter Arrow IPC file without losing valid batches in the stream.*

Why **partly** rather than unqualified **held**:

1. **Throughput (`>5x` gain): HELD decisively for `PositionalAppender`, BORDERLINE (~4.8x–5.1x) for `ArrowSqlByName` on 1,000-row batches (`linux-devbox`, sequential `--test-threads=1`):**
   - Coalesced `PositionalAppender` (`882,638`–`995,219` rows/sec) vs. uncoalesced per-batch `PositionalAppender` (`102,011`–`102,148` rows/sec): **`8.64x`–`9.76x`** speedup (and **`12.53x`** under parallel disk contention). Comfortably exceeds `>5x`, and shrinks live `.duckdb.wal` from **`13.32 MB`** to **`488 KB`** (~27x smaller).
   - Coalesced `ArrowSqlByName` with shuffled columns + injected SQL metadata (`493,101`–`508,186` rows/sec):
     - **`5.01x`–`5.06x`** vs. uncoalesced `ArrowSqlByName` (`98,385`–`100,518` rows/sec)
     - **`4.83x`–`4.98x`** vs. uncoalesced `PositionalAppender` (`102,011`–`102,148` rows/sec) in uncontended sequential runs (and **`6.03x`** under parallel run)
   - **Root cause of the ~1.8x–2.0x gap between `PositionalAppender` and `ArrowSqlByName`:** Even with `tx.prepare(&sql)` reused across a 123-batch coalesced transaction, DuckDB 2.0 re-binds prepared statements on every execution (`INSERT INTO events BY NAME ... FROM arrow(?)`), paying 500 SQL bind/plan/execute cycles for 1,000-row batches. Using `tx.execute(&sql, ...)` without `prepare` was even slower (`371,036` rows/sec, `3.52x` vs uncoalesced, measured in an earlier run on `linux-devbox`).
   - **High-value alternative discovered:** Performing zero-copy by-name column projection in Rust (`RecordBatch::project(&indices)`) into canonical table order before `PositionalAppender` achieved **`951,952`–`1,055,252` rows/sec (`~9.3x–10.3x` vs. uncoalesced)** on the exact same shuffled batches. By contrast, DuckDB 2.x's `Appender::clear_columns()` / `add_column()` dropped to **`403,819`–`407,456` rows/sec** because changing active columns forces an internal Appender flush on every schema transition.
2. **Dead-letter isolation & explicit `appender.flush()`: HELD completely (`linux-devbox`):**
   - Explicit `appender.flush()` before `tx.commit()` caught both `CHECK (val >= 0)` and `NOT NULL` constraint violations reliably.
   - `ArrowSqlByName` caught both `CHECK (val >= 0)` and `NOT NULL` violations reliably (including on shuffled schemas).
   - Rolling back a failed coalesced transaction (`conn.transaction()` -> `tx.rollback()`) was atomic even past DuckDB's internal 204,800-row Appender auto-flush boundary (`210,000` valid rows + 1 poisoned batch + `5,000` valid rows inside one 250k-row window -> rollback + individual replay produced `215,000` rows and `215,000` distinct `event_id`s, zero duplicates).
   - Individual replay quarantined the exact poisoned batch to a `.arrow` IPC file (verified `decoded == original`), committed all 50 valid sibling batches (`50,000` rows), and left the writer thread and connection healthy for subsequent coalescing windows.
   - **Critical gotcha verified empirically:** Dropping an `Appender` *without* calling explicit `appender.flush()?` silently discards the constraint error inside `duckdb_appender_destroy`, and **`tx.commit()` still returned `Ok(())` with `0` rows persisted** (silent data loss!).

---

## Summary of Measurements (`linux-devbox`: Ubuntu 24.04.5 LTS, x86_64, 4-core Xeon @ 2.30 GHz, remote container)

### 1. Throughput, Flush Latency & Disk Sizes (500 × 1,000 = 500,000 rows, sequential `--test-threads=1`)

| Mode (`linux-devbox`, `--test-threads=1`) | Elapsed | Throughput | Flushes | Flush p50 / p99 / max | Live `.duckdb` / `.wal` | Final `.duckdb` / `.wal` | Speedup vs. Mode (a) |
|---|---:|---:|---:|---:|---:|---:|---:|
| (a) Uncoalesced per-batch `PositionalAppender` | 4.895 s | 102,148 rows/s | 500 | 9.26 / 12.45 / 67.89 ms | 1,585,152 / 13,317,740 B | 2,633,728 / 0 B | 1.00x |
| (b) Coalesced `PositionalAppender` (122,880 rows / 250 ms) | 0.566 s | 882,638 rows/s | 5 | 81.60 / 111.93 / 111.93 ms | 2,109,440 / 487,616 B | 3,944,448 / 0 B | **8.64x** |
| (c) Coalesced `ArrowSqlByName` (shuffled + metadata, prepared) | 1.014 s | 493,101 rows/s | 5 | 206.02 / 214.68 / 214.68 ms | 2,109,440 / 487,619 B | 3,944,448 / 0 B | **4.83x** |
| Supplemental: Uncoalesced `ArrowSqlByName` | 5.082 s | 98,385 rows/s | 500 | 9.70 / 13.75 / 65.86 ms | 1,585,152 / 13,317,743 B | 2,633,728 / 0 B | 0.96x |
| Diagnostic: Coalesced `Appender` + dynamic `add_column()` (shuffled) | 1.227 s | 407,456 rows/s | 5 | — | — | — | 3.99x |
| Diagnostic: Coalesced zero-copy Rust `RecordBatch::project()` + `PositionalAppender` (shuffled) | 0.474 s | 1,055,252 rows/s | 5 | — | — | — | **10.33x** |

*Note on run-to-run variance on `linux-devbox` (`--test-threads=1` across two back-to-back runs): Mode (b) ranged `882,638`–`995,219` rows/s (`8.64x`–`9.76x` vs. Mode (a)); Mode (c) ranged `493,101`–`508,186` rows/s (`4.83x`–`4.98x` vs. Mode (a), `5.01x`–`5.06x` vs. uncoalesced `ArrowSqlByName`).*

*Note on disk sizes:* "Live" sizes were captured before closing `Connection`; "Final" sizes were captured after `drop(conn)` triggered DuckDB's close checkpoint (which flushes and removes `.duckdb.wal`). Uncoalesced mode left **`13.32 MB`** in the live WAL from 500 small commits, whereas both coalesced modes auto-checkpointed during the 4th 122,880-row flush and left only **`488 KB`** in the live WAL (and identical `3.94 MB` final `.duckdb` files).

### 2. Checkpoint Pause Isolation (`linux-devbox`)

| Run mode (`linux-devbox`) | Batches sent / committed | Max flush | `FORCE CHECKPOINT;` | Sends during checkpoint | Send p50 / p99 / max (all) | Send p99 / max (during checkpoint) |
|---|---:|---:|---:|---:|---:|---:|
| Sequential (`--test-threads=1`) | 1,094 / 1,094 | 191.86 ms | 837.16 ms | 837 | 0.0004 / 0.0008 / 0.0209 ms | 0.0007 / 0.0209 ms |
| Parallel (default `cargo test`) | 1,332 / 1,332 | 229.65 ms | 1,022.62 ms | 1,023 | 0.0005 / 0.0008 / 0.0744 ms | 0.0008 / 0.0744 ms |

### 3. Dead-Letter Isolation Matrix (`linux-devbox`)

| Scenario (51 batches × 1,000 rows in 1 coalesced window) | Flushes | Fallback replays | Valid committed | Dead-letter files | Exact `RecordBatch` round-trip | Observed DuckDB error |
|---|---:|---:|---:|---:|---|---|
| `PositionalAppender` + `CHECK (val >= 0)` | 1 | 1 | 50 (50,000 rows) | 1 | Yes (`==`) | `Failed to append: CHECK constraint failed on table "events" with expression CHECK((val >= 0))` |
| `PositionalAppender` + `NOT NULL` | 1 | 1 | 50 (50,000 rows) | 1 | Yes (`==`) | `Failed to append: NOT NULL constraint failed: events.tag` |
| `ArrowSqlByName` + `CHECK (val >= 0)` + shuffled cols | 1 | 1 | 50 (50,000 rows) | 1 | Yes (`==`) | `Constraint Error: CHECK constraint failed on table "events" with expression CHECK((val >= 0))` |
| `ArrowSqlByName` + `NOT NULL` + shuffled cols | 1 | 1 | 50 (50,000 rows) | 1 | Yes (`==`) | `Constraint Error: NOT NULL constraint failed: events.tag` |
| `PositionalAppender` past 204,800-row internal flush (210 valid + 1 poison + 5 valid) | 1 | 1 | 215 (215,000 rows; 215,000 distinct IDs) | 1 | Yes | Rolled back internally flushed rows cleanly; zero duplicates |
| `PositionalAppender` continuation window after recovery | 2 | 1 | 4 (4,000 rows) | 1 | Yes | Subsequent coalescing window committed cleanly |
| `PositionalAppender` *without* explicit `flush()` (drop gotcha) | — | — | 0 | — | — | `tx.commit()` returned `Ok(())`, 0 rows persisted (silent loss) |

---

## Quoted Test Output

### Run 1: Clean Sequential Measurements (`linux-devbox`, `cargo test --release -- --nocapture --test-threads=1`, commit `6c5e884`)

```text
   Compiling p5_duckdb_sink v0.1.0 (/home/antigravity/BiscuitBin/transect/prototypes/p5_duckdb_sink)
    Finished `release` profile [optimized] target(s) in 4.01s
     Running unittests src/lib.rs (target/release/deps/p5_duckdb_sink-429497423b36cd1c)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/pipeline_tests.rs (target/release/deps/pipeline_tests-977273a06c74a65f)

running 6 tests
test test_appender_rollback_atomicity_past_internal_flush_and_drop_gotcha ... 
=== Internal Flush Boundary Rollback Atomicity (>204,800 rows) ===
  flushes=1 fallback_replays=1 committed_rows=215000 db_count=215000 distinct_ids=215000 dead_letters=1
=== Implicit Drop Without Explicit flush() Gotcha ===
  tx.commit() returned: Ok(())
  rows persisted in DB: 0
ok
test test_appender_with_columns_shuffled_diagnostic ... 
=== Diagnostic: Appender w/ Dynamic add_column() on Shuffled Schemas ===
  elapsed    = 1.227 s
  throughput = 407456 rows/sec
=== Diagnostic: Zero-Copy Rust RecordBatch::project() + PositionalAppender on Shuffled Schemas ===
  elapsed    = 0.474 s
  throughput = 1055252 rows/sec
ok
test test_checkpoint_pause_isolation ... 
=== Checkpoint Pause Isolation ===
  batches sent / committed            = 1094 / 1094
  upstream send p50/p99/max           = 0.0004 ms / 0.0008 ms / 0.0209 ms
  duckdb flushes / checkpoints        = 35 / 1
  max flush duration                  = 191.86 ms
  max FORCE CHECKPOINT                = 837.16 ms
  sends during FORCE CHECKPOINT       = 837 (p99 = 0.0007 ms, max = 0.0209 ms)
ok
test test_coalescing_and_backend_benchmark ... 
=== Benchmark: 500 batches x 1,000 rows (500,000 rows total) ===
[mode (a): uncoalesced per-batch commit (PositionalAppender)]
  elapsed       = 4.895 s
  throughput    = 102148 rows/sec
  flushes       = 500
  flush p50/p99/max = 9.26 ms / 12.45 ms / 67.89 ms
  live  .duckdb / .wal = 1585152 bytes / 13317740 bytes
  final .duckdb / .wal = 2633728 bytes / 0 bytes
[mode (b): coalesced PositionalAppender (122,880 rows / 250ms)]
  elapsed       = 0.566 s
  throughput    = 882638 rows/sec
  flushes       = 5
  flush p50/p99/max = 81.60 ms / 111.93 ms / 111.93 ms
  live  .duckdb / .wal = 2109440 bytes / 487616 bytes
  final .duckdb / .wal = 3944448 bytes / 0 bytes
[mode (c): coalesced ArrowSqlByName w/ shuffled columns + metadata (122,880 rows / 250ms)]
  elapsed       = 1.014 s
  throughput    = 493101 rows/sec
  flushes       = 5
  flush p50/p99/max = 206.02 ms / 214.68 ms / 214.68 ms
  live  .duckdb / .wal = 2109440 bytes / 487619 bytes
  final .duckdb / .wal = 3944448 bytes / 0 bytes
[supplemental: uncoalesced per-batch commit (ArrowSqlByName)]
  elapsed       = 5.082 s
  throughput    = 98385 rows/sec
  flushes       = 500
  flush p50/p99/max = 9.70 ms / 13.75 ms / 65.86 ms
  live  .duckdb / .wal = 1585152 bytes / 13317743 bytes
  final .duckdb / .wal = 2633728 bytes / 0 bytes
=== Speedup Summary ===
  coalesced PositionalAppender vs uncoalesced Appender : 8.64x
  coalesced ArrowSqlByName     vs uncoalesced Appender : 4.83x
  coalesced ArrowSqlByName     vs uncoalesced ArrowSQL : 5.01x
  coalesced PositionalAppender vs coalesced ArrowSQL   : 1.79x
ok
test test_dead_letter_not_null_and_arrow_sql_and_continuation ... 
=== Dead-Letter Isolation (PositionalAppender + NOT NULL) ===
  flushes=1 fallback_replays=1 batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/tmp/.tmp0onD1R/dead_letters/dead_letter_000001.arrow rows=1000 error=Failed to append: NOT NULL constraint failed: events.tag

=== Dead-Letter Isolation (ArrowSqlByName + CHECK (val >= 0) + shuffled columns) ===
  flushes=1 fallback_replays=1 batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/tmp/.tmpuYZD3o/dead_letters/dead_letter_000001.arrow rows=1000 error=Constraint Error: CHECK constraint failed on table "events" with expression CHECK((val >= 0))

=== Dead-Letter Isolation (ArrowSqlByName + NOT NULL + shuffled columns) ===
  flushes=1 fallback_replays=1 batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/tmp/.tmpiwEPhp/dead_letters/dead_letter_000001.arrow rows=1000 error=Constraint Error: NOT NULL constraint failed: events.tag
ok
test test_explicit_flush_dead_letter_isolation ... 
=== Dead-Letter Isolation (PositionalAppender + CHECK (val >= 0)) ===
  flushes=1 fallback_replays=1 batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/tmp/.tmpxNARpb/dead_letters/dead_letter_000001.arrow rows=1000 error=Failed to append: CHECK constraint failed on table "events" with expression CHECK((val >= 0))
ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 21.26s

   Doc-tests p5_duckdb_sink

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Run 2: Exact Prompt Command (`linux-devbox`, `cargo test --release -- --nocapture`, default parallel test threads)

```text
    Finished `release` profile [optimized] target(s) in 0.15s
     Running unittests src/lib.rs (target/release/deps/p5_duckdb_sink-429497423b36cd1c)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/pipeline_tests.rs (target/release/deps/pipeline_tests-977273a06c74a65f)

running 6 tests

=== Benchmark: 500 batches x 1,000 rows (500,000 rows total) ===

=== Diagnostic: Appender w/ Dynamic add_column() on Shuffled Schemas ===
  elapsed    = 1.323 s
  throughput = 377918 rows/sec
=== Diagnostic: Zero-Copy Rust RecordBatch::project() + PositionalAppender on Shuffled Schemas ===
  elapsed    = 0.601 s
  throughput = 832616 rows/sec
test test_appender_with_columns_shuffled_diagnostic ... ok

=== Dead-Letter Isolation (PositionalAppender + NOT NULL) ===
  flushes=1 fallback_replays=1 batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/tmp/.tmpH60tCG/dead_letters/dead_letter_000001.arrow rows=1000 error=Failed to append: NOT NULL constraint failed: events.tag

=== Checkpoint Pause Isolation ===
  batches sent / committed            = 1332 / 1332
  upstream send p50/p99/max           = 0.0005 ms / 0.0008 ms / 0.0744 ms
  duckdb flushes / checkpoints        = 42 / 1
  max flush duration                  = 229.65 ms
  max FORCE CHECKPOINT                = 1022.62 ms
  sends during FORCE CHECKPOINT       = 1023 (p99 = 0.0008 ms, max = 0.0744 ms)
test test_checkpoint_pause_isolation ... ok

=== Internal Flush Boundary Rollback Atomicity (>204,800 rows) ===
  flushes=1 fallback_replays=1 committed_rows=215000 db_count=215000 distinct_ids=215000 dead_letters=1
=== Implicit Drop Without Explicit flush() Gotcha ===
  tx.commit() returned: Ok(())
  rows persisted in DB: 0
test test_appender_rollback_atomicity_past_internal_flush_and_drop_gotcha ... ok

=== Dead-Letter Isolation (ArrowSqlByName + CHECK (val >= 0) + shuffled columns) ===
  flushes=1 fallback_replays=1 batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/tmp/.tmp0HbB7d/dead_letters/dead_letter_000001.arrow rows=1000 error=Constraint Error: CHECK constraint failed on table "events" with expression CHECK((val >= 0))

=== Dead-Letter Isolation (PositionalAppender + CHECK (val >= 0)) ===
  flushes=1 fallback_replays=1 batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/tmp/.tmpvVrXeK/dead_letters/dead_letter_000001.arrow rows=1000 error=Failed to append: CHECK constraint failed on table "events" with expression CHECK((val >= 0))
test test_explicit_flush_dead_letter_isolation ... ok

=== Dead-Letter Isolation (ArrowSqlByName + NOT NULL + shuffled columns) ===
  flushes=1 fallback_replays=1 batches_committed=50 rows_committed=50000 dead_letters=1
  dead_letter: path=/tmp/.tmpYYTBQq/dead_letters/dead_letter_000001.arrow rows=1000 error=Constraint Error: NOT NULL constraint failed: events.tag
test test_dead_letter_not_null_and_arrow_sql_and_continuation ... ok
[mode (a): uncoalesced per-batch commit (PositionalAppender)]
  elapsed       = 6.159 s
  throughput    = 81176 rows/sec
  flushes       = 500
  flush p50/p99/max = 10.26 ms / 35.49 ms / 86.49 ms
  live  .duckdb / .wal = 1585152 bytes / 13317743 bytes
  final .duckdb / .wal = 2633728 bytes / 0 bytes
[mode (b): coalesced PositionalAppender (122,880 rows / 250ms)]
  elapsed       = 0.491 s
  throughput    = 1017339 rows/sec
  flushes       = 5
  flush p50/p99/max = 80.62 ms / 82.52 ms / 82.52 ms
  live  .duckdb / .wal = 2109440 bytes / 487619 bytes
  final .duckdb / .wal = 3944448 bytes / 0 bytes
[mode (c): coalesced ArrowSqlByName w/ shuffled columns + metadata (122,880 rows / 250ms)]
  elapsed       = 1.021 s
  throughput    = 489611 rows/sec
  flushes       = 5
  flush p50/p99/max = 201.89 ms / 215.24 ms / 215.24 ms
  live  .duckdb / .wal = 2109440 bytes / 487618 bytes
  final .duckdb / .wal = 3944448 bytes / 0 bytes
[supplemental: uncoalesced per-batch commit (ArrowSqlByName)]
  elapsed       = 5.062 s
  throughput    = 98767 rows/sec
  flushes       = 500
  flush p50/p99/max = 9.47 ms / 13.62 ms / 69.35 ms
  live  .duckdb / .wal = 1585152 bytes / 13317742 bytes
  final .duckdb / .wal = 2633728 bytes / 0 bytes
=== Speedup Summary ===
  coalesced PositionalAppender vs uncoalesced Appender : 12.53x
  coalesced ArrowSqlByName     vs uncoalesced Appender : 6.03x
  coalesced ArrowSqlByName     vs uncoalesced ArrowSQL : 4.96x
  coalesced PositionalAppender vs coalesced ArrowSQL   : 2.08x
test test_coalescing_and_backend_benchmark ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 13.16s
```

---

## Deviations from the Prompt & Current `duckdb` API Differences

1. **`duckdb` `vtab-arrow` API changed from `arrow(?, ?)` raw pointers to safe `ArrowBatchRegistration` + `arrow(?)`:**
   - The prompt guessed `arrow_recordbatch_to_query_params` with `FROM arrow(?, ?)` (from older `duckdb-rs` 1.x releases).
   - In `duckdb 1.20001.0` (DuckDB `v2.0.1`), `ArrowVTab` is registered once via `conn.register_table_function::<ArrowVTab>("arrow")?`, and batches are passed safely via `let reg = ArrowBatchRegistration::new(batch);` with a **single** `UBIGINT` token parameter:
     ```sql
     INSERT INTO events BY NAME SELECT *, ? AS producer_id, ? AS ingested_at_us FROM arrow(?)
     ```
     bound to `duckdb::params![env.producer_id.as_str(), env.ingested_at_us, &reg]`.
   - `ArrowBatchRegistration` uses a process-global token registry with RAII drop cleanup, eliminating raw pointer casts and `unsafe` entirely.
2. **`Appender::append_record_batch` takes `RecordBatch` by value, not `&RecordBatch`:**
   - In `duckdb 1.20001.0`, the signature is `pub fn append_record_batch(&mut self, record_batch: RecordBatch) -> Result<()>`. Cloning a `RecordBatch` is O(1) (`Arc` refcount increments).
3. **Additional `arrow` dependency entry in `Cargo.toml` for Arrow IPC:**
   - The prompt listed only `duckdb`, `crossbeam-channel`, and `tempfile` and asked to use `duckdb::arrow` directly.
   - However, `duckdb 1.20001.0` depends on `arrow = { version = "60", default-features = false, features = ["prettyprint", "ffi"] }`, omitting `"ipc"`.
   - Adding `arrow = { version = "60", default-features = false, features = ["ipc"] }` relies on Cargo feature unification on the exact same `arrow 60.2.0` crate so `duckdb::arrow::ipc::{writer::FileWriter, reader::FileReader}` works with zero version mismatch.
4. **Envelope metadata handling in `PositionalAppender`:**
   - To make Modes (a), (b), and (c) write the exact same 6-column `events` table for an apples-to-apples throughput and on-disk size comparison, `PositionalAppender` appends constant `StringArray` (`producer_id`) and `Int64Array` (`ingested_at_us`) columns to each payload `RecordBatch` before `append_record_batch`.
5. **Explicit `FORCE CHECKPOINT;` trigger and overlap verification in `test_checkpoint_pause_isolation`:**
   - The bounded channel carries `EnvelopeBatch` directly (`crossbeam_channel::bounded::<EnvelopeBatch>`). Rather than adding a wrapper enum, `WriterConfig` accepts an optional `CheckpointPolicy` (`every_n_flushes`, `max_checkpoints`, `completed_counter`) and `checkpoint_threshold = Some("1GB")` so the writer executes an explicit `FORCE CHECKPOINT;` after flush #1 (~32 MB of high-entropy random ASCII strings).
   - An initial version of the test sent only 250 batches (250 ms) while flush #1 took 397 ms, causing `FORCE CHECKPOINT;` to run *after* the producer had already finished (`0` overlapping sends). We fixed this by keeping the paced producer running until `>= 250` batches are sent **and** `FORCE CHECKPOINT;` has completed, and asserted strictly concurrent overlap (`sends_during_checkpoint > 0`) as well as `< 1 ms` p99 enqueue latency both overall and during the checkpoint window.
6. **Additional tests beyond the 3 prompt tests:**
   - Added `test_dead_letter_not_null_and_arrow_sql_and_continuation`, `test_appender_rollback_atomicity_past_internal_flush_and_drop_gotcha`, and `test_appender_with_columns_shuffled_diagnostic` to validate `NOT NULL` + `ArrowSqlByName` dead-lettering, post-recovery continuation, >204,800-row internal-flush rollback atomicity, the silent-drop gotcha when `flush()` is omitted, and shuffled-schema alternatives.

---

## Transect Repository Rules Audit (`unsafe` & Workspace Lints)

Although this standalone spike is exempt from the root workspace rules, we audited `prototypes/p5_duckdb_sink/src/` against `transect`'s `AGENTS.md` invariants:

- **`unsafe` code:** **NONE required.** `src/lib.rs` compiles cleanly with `#![forbid(unsafe_code)]`. Both `Appender::append_record_batch` and `ArrowVTab` / `ArrowBatchRegistration` in `duckdb 1.20001.0` expose completely safe Rust APIs. (Note: `duckdb` and `libduckdb-sys` use `unsafe` internally for FFI.)
- **Things in this spike that `transect`'s production lint tables forbid:**
  - `.expect(...)` in library code (`src/writer.rs:140` on `thread::Builder::spawn`, and 3 `.expect(...)` calls in test-helper module `src/synth.rs`). Production code would propagate errors via `Result` and keep synthetic generators under `#[cfg(test)]`.
  - Unchecked slice indexing (`src/lib.rs:34`, `src/synth.rs:157`) and `%` / integer arithmetic (`src/writer.rs:212`, `src/synth.rs`) which `clippy::indexing_slicing` / `clippy::arithmetic_side_effects` / `clippy::integer_division` reject outside tests.
  - Missing per-dependency decision-0005 rationale notes and workspace version alignment (`0.1.0` standalone vs. root workspace).
  - Unparameterized SQL table identifier interpolation (`format!("INSERT INTO {table} BY NAME ...")` in `src/writer.rs:344`): production code must quote/validate table identifiers safely.

---

## What Could Not Be Tested Here

1. **macOS (Apple Silicon) APFS / `F_FULLFSYNC` and NVMe characteristics:** This builder ran in a remote Linux x86_64 KVM container on `overlayfs`. Both the uncoalesced-vs-coalesced speedup ratio (which depends heavily on per-commit fsync latency) and the absolute `FORCE CHECKPOINT;` duration on Apple Silicon NVMe must be confirmed when the manager reruns `cargo test --release -- --nocapture` on macOS.
2. **Sustained multi-GB ingestion / repeated checkpoint cycles & backpressure behavior:** Only a single 32 MB `FORCE CHECKPOINT;` and 500k-row bursts were tested; long-running memory/WAL stability and bounded-channel full-queue backpressure policies (block vs. drop vs. spill) were not exercised.
3. **Process crash / power-loss durability mid-WAL or mid-dead-letter IPC write:** Dead-letter files are written directly via `File::create` (not temp-file + `sync_all` + atomic rename), and abrupt process termination mid-transaction was not simulated.
4. **Complex / nested Arrow types and schema evolution:** Only flat `Int64` and `Utf8` columns were tested; `Struct`, `List`, `Map`, `Decimal`, `Timestamp` timezones, `Dictionary`, and missing/extra columns (defaults / schema drift) were not exercised across `PositionalAppender` vs. `ArrowSqlByName`.
5. **Concurrent reader connections during `FORCE CHECKPOINT;`:** Only a single writer connection was active during ingestion; concurrent read queries on a second `Connection` during checkpoints were not tested.
