# Builder reply — Round 2

Replies per item id against `reviews/manager-round2.md` and `reviews/reviewer-astra-445c3b3.md`.
Implemented in three tested pushes:
- Group 1 (small fixes): `3aede79`
- Group 2 (pins & fuzz): `92d2266`
- Group 3 (test evidence, D1/D8/E11, F1–F6): `f961cb4`
- Group 4 (`runs/linux/` 5+5 raw logs, `FINDINGS.md`, and this reply): final commit.

All 32 tests (16 in `tests/prototype_tests.rs` + 16 in `tests/round2_tests.rs`) pass 10/10 times (5 default threads + 5 `--test-threads=1`) on Linux x86_64 (`Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 logical cores) with zero compiler warnings.

---

## Section D — Manager's second probes

### D1. O(present_fields) test asserting only the favourable variant
- **Action:** Fixed (`f961cb4`).
- **Change:** `test_sparse_watermark_o_present_fields_scaling` in `tests/prototype_tests.rs` now prints all scaling ratios (`wm-hot ingest`, `wm-hot total*`, `wm-sprd ingest`, `wm-sprd total*`, `naive-hot ingest`, `naive-sprd ingest`) and asserts **both** the favourable hot-ingest bound (`wm-hot ingest < 5.0x`) **and** the `O(columns × rows)` total growth (`wm-hot total* > 10.0x` and `wm-sprd total* > 10.0x`), plus `naive-hot ingest > 20.0x`.
- **Measured on Linux (`f961cb4`, 5 runs each):** `wm-hot ingest` ~`1.00–1.05x`, `wm-hot total*` ~`35–40x`, `wm-sprd ingest` ~`40x`, `wm-sprd total*` ~`68–78x`.

### D2. Text parity with DuckDB is close, not exact
- **Action:** Pinned with fuzz test (`92d2266`) and reworded in `FINDINGS.md`.
- **Test:** `test_d2_varchar_formatter_parity_fuzz` in `tests/round2_tests.rs` runs all three parity fuzzes (20,002 blobs, 104,012 timestamps, 200,033 doubles) against DuckDB `CAST(... AS VARCHAR)`: asserts **0/20,002** blob mismatches and **0/102,012** timestamp mismatches for years `0001..=9999+`, asserts **2,000/2,000** BC (`< year 1`) timestamp mismatches (`-YYYY` vs `YYYY (BC)`), and prints + asserts the small nonzero double mismatch count (**39/200,033 = 0.019%** on Linux: sign-bit NaNs and 16–17-digit last-ulp ties).
- **Wording in `FINDINGS.md`:** A3 is explicitly stated as "fixed for the tested forms, not guaranteed" — widened double text and BC timestamps can still depend on where the flush boundary falls.

### D3. Compactor-created `TIMESTAMP` differs in-batch vs cross-flush
- **Action:** Pinned (`92d2266`) and added to `FINDINGS.md` policy table.
- **Rationale:** DuckDB's catalog cannot distinguish a user-created `TIMESTAMP` column (protected under A6) from a compactor-created `TIMESTAMP` column. Keeping `TIMESTAMP` outside `is_compactor_managed_type` preserves user `TIMESTAMP` columns on cross-flush conflicts, while in-batch promotion falls back to `VARCHAR`.
- **Test:** `test_d3_timestamp_in_batch_vs_cross_flush` in `tests/round2_tests.rs` pins both paths (in-batch promotes to `VARCHAR` with both rows; cross-flush preserves `TIMESTAMP` and rejects flush 2 with Conversion Error).

### D4. "User tables are never altered" holds only for types outside the six managed types
- **Action:** Pinned (`92d2266`) and reworded in `FINDINGS.md`.
- **Test:** `test_d4_user_table_managed_bigint_is_evolved` in `tests/round2_tests.rs` pins that a user-made `orders(id BIGINT, qty BIGINT, note VARCHAR)` receiving `qty = "many"` alters `qty` to `VARCHAR`.
- **Wording in `FINDINGS.md`:** Explicitly states `DuckDbSink` decides by DuckDB data type (the 6 managed types: `BOOLEAN`, `BIGINT`, `UBIGINT`, `DOUBLE`, `VARCHAR`, `BLOB`), not by who created the table.

### D5. One bad row in a flush costs its whole batch and stops the consumer
- **Action:** Pinned (`92d2266`) and documented in `FINDINGS.md`.
- **Test:** `test_d5_consumer_flush_failure_drops_batch_and_stops` in `tests/round2_tests.rs` reproduces probe 2.3 (5 good rows + 1 `SMALLINT` overflow in a 6-row batch, followed by 3 good frames): asserts `run_single_table_consumer` returns `Err`, 0 of 5 good rows are committed, and 3 frames remain unread in the channel.
- **Note:** Unlike malformed frames before flush (which E2 now rejects per-row), DuckDB cast/constraint errors at flush time have batch-level failure granularity (up to 50,000 rows); a production consumer would need bisecting, a dead-letter sink, or pre-flush validation against table constraints.

### D6. Names (`""` empty key, `userId` folding, `É`/`é` non-ASCII)
- **Action:** Fixed empty key rejection (`3aede79`); pinned `userId -> userid` and `É`/`é` distinctness.
- **Implementation:** `validate_row_keys` in `src/compactor.rs` now rejects `k.is_empty()` with `CompactorError::EmptyKeyInRow { row_index }` before mutating any builder (row fault, not batch fault).
- **Test:** `test_d6_key_names_empty_rejected_and_case_rules` in `tests/round2_tests.rs`.

### D7. Unbounded promotion log growth
- **Action:** Fixed (`3aede79`).
- **Implementation:** `TypePromotion` now carries `occurrences: usize`, `record_promotion` aggregates repeated `(column, from, to, lossless)` entries within a batch, and `TableCompactor::finish_batch` moves `self.promotions` into `self.last_batch_promotions` (leaving `self.promotions` empty), bounding memory to `O(columns)` per batch.
- **Test:** `test_d7_promotion_log_bounded_and_cleared_per_batch` in `tests/round2_tests.rs` (3 × 10,001-row batches -> `promotions().len() == 1` with `occurrences == 10_000` during each batch, `0` after each `finish_batch`).

### D8. Appender comparison was 1 run against 5
- **Action:** Fixed (`f961cb4`).
- **Change:** `test_compactor_throughput` now runs `Appender::append_record_batch + CHECKPOINT` 5 times per test run (just like `ArrowVTab BY NAME`), printing every run plus `min / median / max` and asserting all 10 columns.
- **Measured on Linux (`f961cb4`, 25 samples across 5 runs each):** `ArrowVTab` `274,427–311,736` (med `303,659 rows/s` default) / `282,760–316,272` (med `303,162` single-thread) vs `Appender` `258,762–300,105` (med `291,898` default) / `273,289–296,896` (med `288,454` single-thread) — overlapping ranges, medians within ~4–5%. Sentence in `FINDINGS.md` softened accordingly.

---

## Section E — Independent reviewer findings

### E1. Explicit nil into column with `DEFAULT`, and nil-only first batch
- **Action:** Fixed existing-column `DEFAULT` bug (`3aede79`); pinned nil-only new-table fallback.
- **Implementation:** `DuckDbSink::flush_batch` no longer drops existing all-null columns from `INSERT BY NAME`; instead it projects `CAST(NULL AS <existing_type>) AS "<original_name>"` (both in mixed batches and in all-nil-only batches), so DuckDB stores SQL `NULL` rather than applying column `DEFAULT`s while preserving column types. When a brand-new table's *very first* batch has zero typed columns (only nil columns), the fallback creates `VARCHAR` columns so rows are not lost (pinned and documented as a partial limit of A2).
- **Test:** `test_e1_nil_with_default_and_all_nil_new_table` in `tests/round2_tests.rs`.

### E2. Malformed frame in consumer discarding buffered rows
- **Action:** Fixed (`3aede79`).
- **Implementation:** `run_single_table_consumer` in `src/consumer.rs` now catches `BorrowedFrame::parse` errors and counts them in `stats.rows_rejected` instead of returning early via `?`, preserving already-buffered valid rows.
- **Test:** `test_e2_and_e11_malformed_frames_and_busy_timeout_flush` in `tests/round2_tests.rs` (plus D5 for DuckDB flush failures).

### E3. Large integer arriving after column is already `DOUBLE`
- **Action:** Fixed (`3aede79`).
- **Implementation:** In `DuckDbSink::flush_batch`, when `existing_norm == "DOUBLE"` and `incoming_ty == "BIGINT"`, the sink scans the incoming Arrow `Int64Array` with `i64_loses_precision_as_f64` and reports any precision-losing count in `FlushReport::lossy_widened_rows`.
- **Test:** `test_e3_and_e15_exact_precision_loss_both_orders` in `tests/round2_tests.rs`.

### E4. Nested JSON conversion (`NaN`/`Inf` -> `null`, duplicate nested map keys)
- **Action:** Pinned (`92d2266`) and wording corrected in `FINDINGS.md`.
- **Test:** `test_e4_nested_json_lossy_edges_pinned` in `tests/round2_tests.rs` asserts `[NaN, +inf, -inf] -> "[null,null,null]"` and `{k:1, k:2} -> "{\"k\":2}"`.

### E5. `test_a3_varchar_representation_parity` timestamp claim
- **Action:** Fixed (`92d2266`).
- **Change:** Removed the misleading standalone timestamp SQL check from `test_a3_varchar_representation_parity` and updated its doc comment; cross-flush `TIMESTAMP` behavior is now explicitly pinned in `test_d3_timestamp_in_batch_vs_cross_flush`.

### E6. Chained promotion (`Int64 -> Float64 -> VARCHAR`) boundary dependence
- **Action:** Pinned (`92d2266`) and documented in `FINDINGS.md`.
- **Test:** `test_e6_chained_promotion_boundary_dependence_pinned` in `tests/round2_tests.rs` asserts one-batch `("42.0", "9007199254740992.0")` vs two-flush `("42", "9007199254740993")`.

### E7. Batch made only of empty maps `[0x80]` losing rows
- **Action:** Fixed (`3aede79`).
- **Implementation:** `TableCompactor::finish_batch` (and `NaiveTableCompactor::finish_batch`) now builds zero-column batches via `RecordBatch::try_new_with_options(schema, arrays, &RecordBatchOptions::new().with_row_count(Some(total_rows)))` and resets `row_count` only after `RecordBatch` succeeds. `DuckDbSink::flush_batch` inserts `DEFAULT VALUES` into existing tables and returns a clear error (retaining `&RecordBatch`) if the table does not exist yet.
- **Test:** `test_e7_empty_map_batch` in `tests/round2_tests.rs`.

### E8. Trailing bytes after a complete MessagePack map
- **Action:** Fixed (`3aede79`).
- **Implementation:** Added `ensure_eof(&mut de)` in `src/scanner.rs` (probing the next marker via `deserialize_any(ExpectEofVisitor)` since `rmp_serde::Deserializer<ReadRefReader>` does not expose `into_inner()`), called in `BorrowedRow::from_slice` and `visit_row_fields`, plus `!slice.is_empty()` check (`RmpScanError::TrailingBytes`) in `scan_row_rmp`.
- **Test:** `test_e8_trailing_bytes_rejected` in `tests/round2_tests.rs`.

### E9. Failed `BEGIN` rolling back caller's open transaction
- **Action:** Fixed (`3aede79`).
- **Finding discovered during fix:** In `duckdb 1.20001.0`, `Connection::is_autocommit()` is a stub hardcoded to `true`, AND in DuckDB C++ (`client_context.cpp:1239-1247`) merely issuing a failing nested `BEGIN TRANSACTION` invalidates the caller's open transaction so their later `COMMIT` silently turns into `ROLLBACK`.
- **Implementation:** `DuckDbSink::flush_batch` probes `SELECT txid_current()` twice before `BEGIN TRANSACTION` (returning the same txid iff an explicit transaction is open, distinct txids in autocommit mode) and refuses cleanly before calling `BEGIN`, AND guards `ROLLBACK` with `if began_tx`.
- **Test:** `test_e9_failed_begin_preserves_callers_transaction` in `tests/round2_tests.rs` proves the caller's open transaction survives `flush_batch`'s `Err` and commits `[123]`.

### E10. Stale schema cache altering out-of-band user column
- **Action:** Fixed (`3aede79`).
- **Implementation:** On any cache miss for an existing table in `DuckDbSink::flush_batch`, `staged_schema` is refreshed from `information_schema.columns` before DDL runs.
- **Test:** `test_e10_schema_cache_refreshes_on_miss` in `tests/round2_tests.rs`.

### E11. Rejected rows postponing timeout flush + B1 latency bound
- **Action:** Fixed (`3aede79`, `f961cb4`).
- **Implementation:** Removed early `continue` on rejected rows/frames in `src/consumer.rs` so the deadline check runs on every loop iteration. Bounded `test_b1_timeout_flush_without_threshold` to `< 500ms` (for 80ms timeout) and added `test_e2_and_e11_malformed_frames_and_busy_timeout_flush` asserting `< 400ms` latency while continuously hammering the channel with rejected frames/rows (measured ~134–147ms on Linux).

### E12. Timestamp-96 boundary values
- **Action:** Pinned (`92d2266`) and documented in `FINDINGS.md`.
- **Test:** `test_e12_timestamp96_boundary_values_pinned` in `tests/round2_tests.rs` pins `sec=9_223_372_036_854, nsec=775_807_000 -> i64::MAX us -> DuckDB "infinity"` and `sec=-9_223_372_036_855, nsec=224_194_000 -> Ext(-1)` (intermediate multiply underflow).

### E13. Arrow 32-bit `StringBuilder`/`BinaryBuilder` 2 GiB offset overflow
- **Action:** Documented in `FINDINGS.md` under "Faults and limits that remain" (no 2 GiB test written, per instruction); noted byte-size flush threshold or `LargeStringBuilder`/`LargeBinaryBuilder` as the production fix.

### E15. Exact lossy integer detection (not flagging exact `2^53 + 2`)
- **Action:** Fixed (`3aede79`).
- **Implementation:** Added `i64_loses_precision_as_f64(v)` (`(v as f64) as i128 != i128::from(v)`) for in-batch and incoming-to-`DOUBLE` checks, and `WHERE col IS NOT NULL AND (col::DOUBLE::HUGEINT != col::HUGEINT)` for cross-flush `BIGINT -> DOUBLE`.
- **Tests:** `test_e3_and_e15_exact_precision_loss_both_orders`, `test_int64_above_2_pow_53_widening_precision_loss`, and `test_b8_cross_flush_bigint_to_double_and_alter_cost`.

---

## Section F — Test evidence and labels

- **F1:** `test_heterogeneous_sparse_schema_union` now asserts `flushes == 1` at threshold 50,000 and `flushes == 5` at threshold 7,000 (`f961cb4`).
- **F2:** `test_sparse_watermark_o_present_fields_scaling` now asserts exact values and NULL placement of `c_0` across all 5,001 rows in the spread batch at every width (`10, 100, 1_000, 10_000`), plus `SUM(c_0)` in DuckDB (`f961cb4`).
- **F3:** `test_int64_above_2_pow_53_widening_precision_loss` and `test_b8_cross_flush_bigint_to_double_and_alter_cost` now use explicit literals (`9_007_199_254_740_993`, `9_007_199_254_740_994`, `9_007_199_254_740_992`, `9_007_199_254_740_995`, `9_007_199_254_740_996`) instead of deriving both input and expectation from `MAX_EXACT_F64_INT`, and B8 part 2 asserts converted values (`MIN`/`MAX` on `t_dbl`, spot rows `0` and `999999` on `t_var`) (`3aede79`, `f961cb4`).
- **F4:** `test_a4_case_colliding_keys_fold_and_merge` now includes a pre-existing quoted `"ID" INTEGER` table (sink catalog case matching) and a 20-field (`> 16`) row with a case collision in the final field (exercising the `HashSet` branch of `validate_row_keys`) (`f961cb4`).
- **F5:** `test_compactor_throughput` now verifies generator-computed aggregates across all 10 columns (`event_id`, `ts_us`, `user_id`, `event_type`, `region`, `path`, `status`, `latency_ms`, `ok`, `bytes_out`) on every `ArrowVTab` and `Appender` run (`f961cb4`).
- **F6:** All `1024^2` memory/wire figures are labelled `MiB`; `12,101,632 B` is labelled as `sum of two 50k RecordBatches (11.54 MiB), peak single 50k batch = 5.77 MiB (6,050,816 B)`; sparse `tot*` is the median of per-rep `(ingest + finish_batch) / 5,001` batch rows; and `NaiveTableCompactor` is run on the exact same `spread_rows` (`nv-sprd`) for a matched-input comparison (`30.5–32.0×` median speedup at 10,000 cols on Linux) (`f961cb4`).

---

## Section G — `FINDINGS.md` and Linux raw logs
- Updated `FINDINGS.md` with: Hypothesis 2c changed to **PARTLY HELD**, new **Faults and limits that remain** table, reworded A3 and A6 claims, previous `445c3b3` Linux numbers retained with commit label, full `f961cb4` 5+5 Linux tables, and the empty `## Local macOS results (manager)` placeholder at the end.
- Committed all 10 raw Linux test logs under `runs/linux/` (`default-threads-run-{1..5}.txt` and `single-thread-run-{1..5}.txt`).
