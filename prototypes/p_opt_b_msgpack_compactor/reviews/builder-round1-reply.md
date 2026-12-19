# Builder reply — Round 1

Replies per item id against `reviews/manager-round1.md`, implemented in commit `2f4d059` (verified 16/16 passing on Linux x86_64 remote container, Intel Xeon @ 2.30 GHz, 4 logical cores, under both default test threads and `--test-threads=1`).

---

## Section A — Faults found by probes

### A1. Partial row corruption on mid-row error
- **Action:** Fixed (atomic rows are now the default).
- **Implementation:** `TableCompactor::push_row_bytes` in `src/compactor.rs` now decodes the entire row via `BorrowedRow::from_slice` and validates key uniqueness (including ASCII case-folded collisions via `validate_no_duplicate_keys`) *before* mutating any `DynamicColumnBuilder` or incrementing `row_count`. Once validated, all builder appends are infallible.
- **Cost measurement:** Retained `TableCompactor::push_row_bytes_unchecked_streaming` strictly as a benchmark baseline. On 100,000 10-field rows (Linux x86_64, 4 cores, median of 5 runs):
  - Default threads: atomic `1,291.4 ns/row` (`774,367 rows/s`) vs streaming `1,099.0 ns/row` (`909,943 rows/s`) -> **`+192.4 ns/row (+17.5%)`**.
  - `--test-threads=1`: atomic `1,405.4 ns/row` (`711,550 rows/s`) vs streaming `1,224.7 ns/row` (`816,503 rows/s`) -> **`+180.6 ns/row (+14.7%)`**.
- **Test:** `test_a1_atomic_row_rejection_no_leak` reproduces probe 1 (duplicate key `{a:666, a:667, id:1}`, case-colliding duplicate `{a:888, A:889, id:2}`, truncated EOF row, invalid-UTF-8 second key) and asserts in DuckDB that subsequent good rows `{id:3}` and `{id:5}` have `a IS NULL` with zero leaked values.

### A2. All-nil column in a batch demoting existing `BIGINT` to `VARCHAR`
- **Action:** Fixed.
- **Implementation:**
  - `DynamicColumnBuilder::finish_to_len` now emits Arrow `DataType::Null` (`NullArray`) for `TypedBuilder::NullOnly` instead of `DataType::Utf8`.
  - `DuckDbSink::flush_batch` filters `DataType::Null` columns out of the projected `RecordBatch` and records them in `FlushReport::skipped_null_columns`.
  - Policy for **existing column**: omitted from `INSERT ... BY NAME`, so DuckDB fills SQL `NULL` without altering the column's type.
  - Policy for **brand-new column**: deferred (not created in DuckDB until a batch brings a non-null typed value). If a table does not exist yet and *every* column in the first batch is all-nil, falls back to creating `VARCHAR` columns so rows are not lost; if the table already exists and *every* column in a later batch is all-nil, inserts `num_rows` NULL rows without altering any column type.
- **Test:** `test_a2_all_null_column_preserves_type` tests all three cases (existing `BIGINT` receiving all-nil batch stays `BIGINT`; brand-new `mystery` deferred in flush 1 then created as `BIGINT` in flush 3; all-nil-only batch into existing table).

### A3. In-batch vs cross-flush `VARCHAR` text representation mismatch
- **Action:** Fixed (unified on DuckDB's `CAST(... AS VARCHAR)` conventions), with caveats documented in `FINDINGS.md`.
- **Implementation:** Added `format_blob_duckdb` (matching DuckDB's `src/common/types/blob.cpp` `IsRegularCharacter` + `\xHH` uppercase), `format_f64_duckdb` (`42.0` -> `"42.0"`, `1e21` -> `"1e+21"`, `nan`/`inf`/`-inf`/`-0.0`), and `format_timestamp_micros_duckdb` (`YYYY-MM-DD HH:MM:SS[.ffffff]` UTC) in `src/compactor.rs`, used both when draining an existing builder to `Utf8` and when appending into an already-`Utf8` column.
- **Caveat noted in `FINDINGS.md`:** Matching DuckDB's C++ float formatter in Rust works for standard values and scientific-notation thresholds (`1e-4..1e16`), but exact float-string parity across arbitrary edge values and future DuckDB versions remains inherently fragile if two engines format independently.
- **Test:** `test_a3_varchar_representation_parity` asserts byte-for-byte identical stored text across in-batch promotion and cross-flush `ALTER COLUMN SET DATA TYPE VARCHAR` for `42.0` (`"42.0"`), `b"\xde\xad"` (`"\\xDE\\xAD"`), `b"hi\\x"` (`"hi\\x5Cx"`), `true` (`"true"`), `1e21` (`"1e+21"`), and `TIMESTAMP` (`"2023-09-12 06:06:56"`).

### A4. Case-colliding keys (`id` vs `ID`)
- **Action:** Fixed with a single consistent policy across in-batch and cross-flush paths.
- **Policy:** Fold ASCII column keys to lowercase (`fold_column_key`, zero-alloc when already lowercase) in `TableCompactor`, reject two keys in the *same* row that collide after folding (`DuplicateKeyInRow`), and key `DuckDbSink::table_schemas` by `to_ascii_lowercase()` so cross-flush lookups match DuckDB's case-insensitive identifiers.
- **Test:** `test_a4_case_colliding_keys_fold_and_merge` asserts `{id:0}` + `{ID:1}` in one batch merges cleanly into 1 column, `{id:1, ID:2}` in one row is rejected atomically, and `id` (flush 1) + `ID` (flush 2) merges with `added_columns: []`.

### A5. MessagePack `ext` values (Timestamp ext `-1`)
- **Action:** Fixed.
- **Implementation:**
  - Implemented `BorrowedValueVisitor::visit_newtype_struct` in `src/scanner.rs` to decode `rmp-serde`'s `ExtDeserializer` `(i8, &[u8])` zero-copy, and matching `FixExt*`/`Ext*` decoding in `scan_row_rmp`.
  - Standard MessagePack Timestamp (`tag == -1`, 32/64/96-bit) decodes to `BorrowedValue::TimestampMicros(i64)` -> Arrow `Timestamp(Microsecond, None)` (`TimestampMicrosecondBuilder`) -> DuckDB `TIMESTAMP`. Sub-microsecond nanoseconds in 64/96-bit timestamps are truncated to microseconds (documented in `FINDINGS.md`).
  - Non-timestamp `ext` values borrow their payload zero-copy as `BorrowedValue::Ext { tag, data }` and store in `Utf8` as `"ext(<tag>,<duckdb_blob_str>)"`.
- **Test:** `test_a5_msgpack_ext_timestamp_and_unknown_ext` reproduces probe 5's exact bytes `[0x81, 0xa1, b't', 0xd6, 0xff, 0x65, 0x00, 0x00, 0x00]` plus timestamp64, timestamp96, and unknown ext tag 42 (asserting zero-copy pointer range inside buffer) and verifies DuckDB `TIMESTAMP` catalog type and exact UTC values.

### A6. User-provided table columns rewritten to `VARCHAR`
- **Action:** Fixed.
- **Implementation:** `DuckDbSink` now distinguishes compactor-managed core types (`BOOLEAN`, `BIGINT`, `UBIGINT`, `DOUBLE`, `VARCHAR`, `BLOB`) from user-declared / specialized DuckDB types (`INTEGER`, `SMALLINT`, `TINYINT`, `HUGEINT`, `FLOAT`, `TIMESTAMP`, `TIMESTAMPTZ`, `DATE`, `TIME`, `UUID`, `DECIMAL(...)`, etc.). Existing columns outside the managed set are **never** altered; `INSERT INTO ... BY NAME` casts incoming values into the user's column type (`CAST("col" AS <existing_type>)`). If DuckDB rejects a cast (e.g., `SMALLINT` overflow or invalid `TIMESTAMP` string), the flush returns `Err(...)` and rolls back the entire transaction atomically (neither the bad row nor sibling valid rows from that batch are committed; the user's schema is untouched).
- **Test:** `test_a6_user_provided_table_preserved_and_cast_errors` verifies probe 6's `(id INTEGER, seen_at TIMESTAMP, small SMALLINT)` table stays untouched across valid ISO-string and ext-timestamp inserts, and that `SMALLINT` overflow (`40_000`) and bad timestamp text (`"not-a-timestamp"`) fail cleanly and roll back the batch atomically.

---

## Section B — Tests and measurements

### B1. Timeout flush in a real consumer loop
- **Action:** Implemented `run_single_table_consumer` (`src/consumer.rs`) using `crossbeam_channel::Receiver::recv_timeout`.
- **Test:** `test_b1_timeout_flush_without_threshold` spawns a consumer with `flush_threshold = 50_000` and `flush_timeout = 80ms`, sends 17 rows while keeping the sender open, and asserts all 17 rows commit to on-disk DuckDB via `timeout_flushes == 1` (`threshold_flushes == 0`, `final_flushes == 0`).

### B2. Clean compaction-only timing + `RecordBatch` memory size
- **Action:** Updated `test_compactor_throughput` to measure compaction-only with a single `Instant::now()` around the entire 100,000-row loop (frame parse + decode/validate + Arrow append + `finish_batch` at 50k and 100k, no DuckDB, no per-row timer), and full end-to-end separately. Prints `RecordBatch::get_array_memory_size()` (`11.54 MB` / `12,101,632 B`) alongside wire bytes (`13.42 MB` row-only, `17.49 MB` whole-frame).

### B3. Shared `Mutex` for timing tests + both threading modes reported
- **Action:** Added `static TIMING_LOCK: Mutex<()>` held by `test_compactor_throughput`, `test_sparse_watermark_o_present_fields_scaling`, and `test_b8_cross_flush_bigint_to_double_and_alter_cost`. `FINDINGS.md` reports Linux measurements from both default threads and `--test-threads=1`.

### B4. O(present_fields) scaling benchmark improvements
- **Action:** Updated `test_sparse_watermark_o_present_fields_scaling` with:
  1. Untimed 1,000-row warm-up pass before measuring `10, 100, 1_000, 10_000` columns.
  2. Deterministic pseudo-random 4-columns-spread-across-N variant (`wm-sprd`) alongside `wm-hot` and `naive`.
  3. Amortized `total (ingest + finalise)` ns/row for all three variants, `RecordBatch` memory size (`0.52 MB` at 10 cols -> `388.69 MB` at 10,000 cols for 5,001 rows!), and DuckDB on-disk flush + `CHECKPOINT` time at 10 (`45.7 ms`), 100 (`99.1 ms`), and 1,000 columns (`494.4 ms`).
- **Conclusion in `FINDINGS.md`:** Stated plainly — watermark backfilling keeps *hot-subset per-row ingest* flat (`1.02x` across 1,000x width), but dense columnar finalization (`O(columns × rows)` memory and time) and spread-access backfill gaps dominate wide sparse batches.

### B5. Interleaving, wire key order, and multi-flush in Test 1
- **Action:** Updated `test_heterogeneous_sparse_schema_union` to assert `producer_switches >= 10` (measured 376–10,583 switches), assert Producer B's first key on the wire is `"ts"`, and run the full 30,000-row 3-thread scenario twice: at `flush_threshold = 50_000` (1 flush) and `flush_threshold = 7_000` (5 flushes), verifying identical exact SQL aggregates and spot rows.

### B6. Wire size split and positional MessagePack comparison
- **Action:** Updated `test_compactor_throughput` to print the exact row split (`1 B` map header + `77 B` key names = `55.4%`, values = `62.72 B` = `44.6%`) and the positional MessagePack array (`rmp_serde::to_vec`) size (`58 / 63.72 / 66 B` min/mean/max -> self-describing overhead `+77.00 B/row`, `2.21x`).

### B7. Transactional flush (`ALTER` + `INSERT`) and caller batch retention
- **Action:**
  - Changed `DuckDbSink::flush_batch` (and `flush_batch_via_appender`) to take `batch: &RecordBatch` so the caller retains ownership of the `RecordBatch` on failure.
  - Wrapped `CREATE`/`ALTER` + `INSERT` in `BEGIN TRANSACTION` ... `COMMIT` with `ROLLBACK` on error, committing `self.table_schemas` cache updates only after `COMMIT` succeeds.
- **Test:** `test_b7_flush_failure_transaction_and_batch_retention` proves that when a batch both adds a new column `extra_col` and fails `INSERT` on `SMALLINT` overflow, DuckDB rolls back the `ALTER TABLE ADD COLUMN` atomically (`extra_col_exists == 0`), existing rows remain untouched, the caller still owns the 2-row `RecordBatch`, and a subsequent valid flush adding `extra_col` succeeds cleanly.

### B8. Cross-flush `BIGINT -> DOUBLE` above 2^53 and 1M-row `ALTER COLUMN TYPE` cost
- **Action:**
  - `DuckDbSink::flush_batch` now queries `SELECT COUNT(*) FROM tbl WHERE col > 9007199254740992 OR col < -9007199254740992` before running `ALTER COLUMN ... SET DATA TYPE DOUBLE` and records any affected count in `FlushReport::lossy_widened_rows`.
- **Test:** `test_b8_cross_flush_bigint_to_double_and_alter_cost` asserts `lossy_widened_rows == [("val", 1)]` when widening a stored `2^53 + 1` row across flushes, and times `ALTER COLUMN ... SET DATA TYPE` + `CHECKPOINT` on 1,000,000 on-disk rows (`BIGINT -> DOUBLE`: `71.5–89.7 ms`; `BIGINT -> VARCHAR`: `237.6–301.0 ms` on Linux x86_64 4 cores).

---

## Section C — `FINDINGS.md`
Written at `prototypes/p_opt_b_msgpack_compactor/FINDINGS.md` covering all requested items: split verdicts for Hypothesis 1 and Hypothesis 2 (2a/2b/2c), type-conflict policy table and rejected alternatives, zero-copy audit, all measured numbers with machine label and both threading modes, verbatim quoted test outputs, deviations from the prompt, `unsafe` count (0), and untested scope.
