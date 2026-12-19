# Prototype r3 Findings — Option B: Self-Describing MessagePack Rows + Consumer Columnar Compactor

**Crate:** `prototypes/p_opt_b_msgpack_compactor`  
**Code commit measured (final code):** `f961cb4` (prior round-1 numbers labelled with `445c3b3`)  
**Toolchain & pinned versions:** `rustc 1.99.1`, `cargo 1.99.1`, `duckdb 1.20001.0` (bundled DuckDB), `arrow 60.2.0` (via `duckdb::arrow`), `rmp 0.8.15`, `rmp-serde 1.3.1`, `indexmap 2.15.0`, `crossbeam-channel 0.5.17`, `bytes 1.12.2`, `serde 1.0.230`, `serde_json 1.0.157`.  
**Measurement machine (Builder Linux container):** Linux x86_64 (kernel `6.18.65`, KVM remote container), `Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 logical cores (4 cores × 1 thread).  
**`unsafe` code used:** **None (0 `unsafe` blocks anywhere in `src/` or `tests/`).** `rmp-serde` slice borrowing, `duckdb::vtab::arrow::ArrowBatchRegistration::new(RecordBatch)`, and safe Arrow builders required zero `unsafe`.

---

## Summary (manager)

This section and **Local macOS results (manager)** at the end were written by the spike's manager (Claude Code: Fable 5.2, with the last corrections and the round-3 probes' write-up by Opus 5.5), who read all the code and tests, reran every push on macOS, and probed the code for faults. The builder (remote Antigravity agent, `gemini-4-neon-high`) wrote the code, the tests and the rest of this file from its remote Linux runs. An independent reviewer (Codex `gpt-6-astra`, read-only, static) reviewed commit `445c3b3`; its report is `reviews/reviewer-astra-445c3b3.md`. The fixes made after that review (`3aede79` to `f961cb4`) were read and rerun by the manager only; no independent reviewer saw them.

Every figure is labelled with where it came from:

- **measured (remote Linux)**: the builder's runs at `f961cb4` on a 4-core Xeon KVM guest; raw logs in [`runs/linux/`](runs/linux/). The manager did not watch these runs. It recomputed every range in section 6.1 from the committed logs with [`runs/summarise.py`](runs/summarise.py) and they match.
- **measured (local macOS)**: the manager's runs at `4c51019` on an Apple M5 Pro; raw logs in [`runs/macos/`](runs/macos/). `4c51019` has the same `src/`, `tests/`, `Cargo.toml` and `Cargo.lock` as `f961cb4`; it adds only this file, the builder's round-2 reply and the Linux logs.
- **read**: taken from source, with the file named.

Each range is min / median / max. Throughput ranges pool 25 samples per mode (five test runs, each with five inner repetitions); other ranges are over the five test runs. "Default" is the prompt's command, `cargo test --release --locked -- --nocapture`; "single" adds `--test-threads=1`. All 32 tests (16 + 16) pass in all twenty runs, ten on each machine.

| Hypothesis | Verdict | Measured (remote Linux, 4-core Xeon guest) | Measured (local macOS, M5 Pro) |
|---|---|---|---|
| 1. Row payload of about 110–160 B | **Held for the row, not for the frame** (one 10-field row shape) | row 135 / 140.72 / 143 B; whole frame 175 / 183.41 / 187 B | identical (the bytes do not depend on the machine) |
| 1. Producers omit, reorder and add fields with no registration | **Held** for the cases tested (three producer threads, one table) | all assertions pass | all assertions pass |
| 2. A row costs O(present fields), not O(table columns): ingest call only, the same four columns every row, all N columns live in the batch | **Held** | 10,000-column / 10-column ingest ratio 0.81–1.10x | 0.96–1.11x |
| 2. Same, when each row's four fields fall anywhere in the table | **Failed** | ingest ratio 25.0–43.5x | 26.7–39.6x |
| 2. Same, counting the dense batch built at flush (all N columns live in the batch) | **Failed** | total ratio 27.7–40.5x (same four columns), 40.8–78.1x (spread); a 5,001-row, 10,000-column batch is 388.69 MiB | 29.9–41.3x and 48.5–76.3x; 388.69 MiB |
| 2. Thousands of mixed rows become one dense batch that flushes into DuckDB by `ADD COLUMN` and `INSERT BY NAME` | **Held** at tens of columns; end to end 100,000 rows | 274,427 / 303,659 / 311,736 rows/s (default) | 1,498,492 / 1,591,654 / 1,642,241 rows/s (default) |
| 2. Type conflicts are widened or fall back without dropping data | **Partly**: held for the prompt's 502-row case; behaviours that lose or change data remain, each pinned by a test | all assertions pass | all assertions pass |
| Zero-copy `&str` / `&[u8]` from the frame | **Held**, with no `unsafe` | pointer-range assertions pass | pointer-range assertions pass |

What qualifies each verdict:

- **Wire size.** 78 of the 140.72 bytes (55.4%) are the map header and the ten key names; the same row as a positional MessagePack array is 58 / 63.72 / 66 B. Being self-describing costs 77 B a row, 2.21 times the positional size, for this row shape. A row with longer names or fewer values would do worse; no other shape was measured.
- **O(present fields).** The watermark only defers the NULL fill. A dense Arrow batch holds a slot for every row of every column, so the bytes written are rows times columns wherever the fill happens: at the next value for that column, or at flush. With the same four columns every row the per-row call is flat (macOS, default threads: 115.7 / 117.2 / 122.2 ns at 10 columns, 117.4 / 119.8 / 128.0 ns at 10,000) and the cost lands in `finish_batch` (18.0 / 19.1 / 24.1 ms for 5,001 rows at 10,000 columns, same runs). The watermark is still cheaper than appending a NULL to every absent column on every row: 7.3–10.9 times at 10,000 columns on macOS and 22.0–43.5 times on Linux, on the same spread input. It changes the constant, not the order.
- **What N is in those rows.** A seed row makes all N columns live in the batch, so N is the number of columns *seen in that batch*, not the width of the DuckDB table. A column no row of the batch mentions costs the compactor nothing.
- **A narrow batch into an already-wide table still pays for the width, in DuckDB.** Probe (measured, local macOS, one run of three flushes per width, `reviews/manager-round3-probes-output-macos.txt`): a 5,000-row, four-column batch, flushed and checkpointed into an on-disk table of N `BIGINT` columns, took 2.7–5.2 ms at N = 10, 11.7–18.8 ms at 100, 87.1–174.2 ms at 1,000 and 984–1,771 ms at 10,000. The compactor's own cost stayed at 137–204 ns a row and the batch at 262,528 bytes at every width. The flush and the checkpoint were not timed apart.
- **Wide sparse tables.** Flushing one 5,001-row batch of 1,000 columns (four values a row, 38.98 MiB) into on-disk DuckDB with a checkpoint took 450.7–519.3 ms on Linux and 104.6–114.7 ms on macOS. The 10,000-column flush was not run.
- **Atomic rows.** The first cut streamed fields straight into the builders, and a row that failed half-way left its values to be read as part of the next row. Decoding and validating the whole row first costs 10.2–20.5% on Linux and 23.7–28.4% on macOS over the streaming path (per test run, both modes).
- **Throughput** was measured from frames encoded in advance and held in memory, on one thread, with the other prototype sessions loading the Mac. It is a ceiling for this row shape, not a system figure. The Arrow table function with `INSERT BY NAME` and the fixed-schema Arrow appender overlap on both machines; neither is shown to be faster.
- **Data that is lost or changed, as this prototype stands** (the main cases; section 2 has the rest, with their tests): one row that DuckDB cannot cast rejects its whole batch of up to 50,000 rows and stops the consumer; the text stored for a widened value depends on where the flush boundary fell (`42.0` against `42`, `9007199254740992.0` against `9007199254740993`); a field a row omits is stored as the column's `DEFAULT` when no row of its batch carries that field, and as `NULL` when another row does (probe, measured, local macOS: 99 against `NULL`; no test in the suite pins the second case); a user's `BIGINT` column is altered to `VARCHAR` by one arriving string; nested values go through JSON, where `NaN` and the infinities become `null`; producers' key spelling is folded to lower case; a new table whose first batch is all nil gets `VARCHAR` columns.
- **What the reviews changed.** The manager's probes found six faults in the first cut and eight more behaviours in the second; the independent reviewer found sixteen items, of which the manager ran eight and all eight reproduced. Section 2 lists each item as fixed or pinned by a test; one (the 2 GiB builder limit) is recorded and untested. The round files under `reviews/` have each item, the probe source and its output.

**What a product crate here would forbid.** No `unsafe` was needed (read: no `unsafe` token in `src/` or `tests/`). `src/` does use things the repository's lint rules reject (read, not linted): 14 `unwrap()` calls, direct slice indexing in the frame parser and scanner, integer division in the timestamp formatter and one `#[allow]`. All are avoidable in principle. `serde_json` was added with no decision note. Arrow's 32-bit string and binary builders panic past 2 GiB in one column of one batch (E13), and no lint would catch that.
 The prompt's API guesses were right about the crates and their features; the differences from the prompt are in section 5.

---

## 1. Hypothesis Verdicts

### Hypothesis 1 — Compact self-describing MessagePack wire payloads (~110–160 B) with decoupled producers
**Verdict: PARTLY HELD** (scoped to the measured 10-field `BenchEvent` fixture)

- **What held:** Decoupled producers freely omit fields, reorder keys on the wire (verified: Producer B sends `ts` before `id`), introduce new columns on any row, and emit heterogeneous types with zero central schema registry. For our 10-field event row (`BenchEvent`), the **row-only** named MessagePack map is **135 / 140.72 / 143 B** (min / mean / max) — inside the prompt's 110–160 B target.
- **What did not hold / cost of self-description:**
  - Including the 16-byte frame header + 12-byte table name (`bench_events`) + compact MessagePack `FrameMetadata` (~14.7 B) pushes the **whole queued frame** to **175 / 183.41 / 187 B**, above 110–160 B.
  - Self-description accounts for more than half of the row bytes: **78 B (55.4%)** of the 140.72 B row is `1 B` map header + `77 B` repeated field names, while the 10 values average **62.72 B (44.6%)**. Encoding the exact same struct as a positional MessagePack array (`rmp_serde::to_vec`, no key names) is **58 / 63.72 / 66 B** — self-describing keys add **+77.00 B/row (2.21×)**.
  - Once compacted into Arrow columns (two 50,000-row batches), the **sum of both 50k `RecordBatch`es** is **11.54 MiB** (`12,101,632 B`; **peak single 50k batch = 5.77 MiB / `6,050,816 B`**), smaller than the 100,000-row wire payload (**13.42 MiB** row-only / **17.49 MiB** whole-frame) because repeated field names are eliminated in columnar form.

### Hypothesis 2 — Consumer `TableCompactor` into dense Arrow `RecordBatch`es + DuckDB schema evolution
Split into three parts:

#### 2a. Per-row ingest (`TableCompactor` with watermark NULL-backfilling)
**Verdict: PARTLY HELD** (holds for hot-column subsets; degrades when rows touch random columns across wide tables)

- When each row populates a fixed hot subset of 4 columns while `total_cols` grows 1,000× (`10 → 100 → 1,000 → 10,000` columns), watermark ingest stays flat: median across 5 runs on Linux (`f961cb4`) is **554.0 → 573.1 ns/row** (`1.03×` default threads; **549.9 → 579.5 ns/row**, `1.05×` on `--test-threads=1`), whereas `NaiveTableCompactor` degrades linearly (**693.4 → 450,362.8 ns/row** default; **716.2 → 446,669.4 ns/row** single-thread).
- When each row's 4 fields are spread pseudo-randomly across all `N` columns (`wm-sprd`), every revisit pays bulk `append_nulls(gap)` during ingest, pushing ingest from **673.1 ns/row** (10 cols) to **27,593.7 ns/row** (10,000 cols, ~41× growth). Compared like-for-like against `NaiveTableCompactor` on the **same spread input** (`nv-sprd`, **842,613.1 ns/row** at 10k cols), watermark spread ingest is still **~30.5×–32.0× faster** (bulk `memset` beats per-row branching), but it is **not** `O(present_fields)` once all columns are actively visited within one batch.
- On dense 10-field rows (100,000 rows, two 50k batches, Linux `f961cb4`, 25 samples across 5 runs each): atomic compaction-only median is **718,693 rows/s** (`1,391.4 ns/row`, default threads) and **712,036 rows/s** (`1,404.4 ns/row`, `--test-threads=1`). Making rows atomic (A1, preventing mid-row errors from leaking values into the next row) costs **+175.6 ns/row (+14.4%)** default / **+195.2 ns/row (+16.1%)** single-thread over the unsafe unchecked-streaming baseline.

#### 2b. Dense Arrow `RecordBatch` at flush
**Verdict: FAILED for very wide sparse tables; HELD for bounded-size, moderate-width tables**

- Finalizing a dense Arrow `RecordBatch` is **`O(columns × rows)` in time and memory**, regardless of watermark ingest:
  - At `10,000` columns × `5,001` rows (`f961cb4`, Linux 5-run median), `finish_batch()` alone takes **99.98 ms** (`wm-hot`), turning `573.1 ns/row` hot ingest into **20,568.5 ns/row** total (35.9× growth from 10 cols; `wm-sprd` total grows 70.1× to **47,346.9 ns/row**), and the dense `RecordBatch` uses **388.69 MiB** of RAM mostly for zero-filled NULL slots.
  - Flushing a 1,000-column × 5,001-row batch to on-disk DuckDB + `CHECKPOINT` takes **476.6 ms** median (`465.0–489.0 ms`, `38.98 MiB` batch), vs **45.6 ms** at 10 columns (`0.52 MiB` batch).
  - Additionally, Arrow's 32-bit `StringBuilder`/`BinaryBuilder` panics on `2 GiB` byte-offset overflow in a single column of one batch (E13), so a row-only flush threshold is insufficient without a byte budget.
- **Architectural takeaway:** Watermark backfilling works well for moderate schemas (tens to low hundreds of columns) and across flushes (columns absent from an entire batch are not materialized in that batch's `TableCompactor` and are filled by DuckDB's `INSERT BY NAME`; that fill is not free, see the manager's narrow-batch probe in the summary). Truly sparse wide tables (1,000–10,000+ active columns per batch) need a `MAP`/JSON/sharded layout instead of dense Arrow columns.

#### 2c. Schema evolution and commit throughput in DuckDB
**Verdict: PARTLY HELD** (downgraded from round-1 `HELD` per manager & reviewer findings)

- **What held:**
  - `ALTER TABLE ... ADD COLUMN IF NOT EXISTS`, `ALTER TABLE ... ALTER COLUMN ... SET DATA TYPE`, and `INSERT INTO ... BY NAME SELECT ... FROM arrow(?)` execute inside a single `BEGIN TRANSACTION` ... `COMMIT` / `ROLLBACK` transaction on on-disk DuckDB. When `INSERT` fails on a cast error, DuckDB atomically rolls back any preceding `ALTER TABLE ADD COLUMN` (`test_b7_flush_failure_transaction_and_batch_retention`).
  - Full end-to-end throughput for 100,000 10-field rows on on-disk DuckDB + `CHECKPOINT` (`f961cb4`, Linux 25 samples across 5 runs) is **303,659 rows/s** median (`274,427–311,736`, default threads) and **303,162 rows/s** (`282,760–316,272`, `--test-threads=1`). This is **comparable to** fixed-schema `Appender::append_record_batch + CHECKPOINT` (**291,898 rows/s** median / `258,762–300,105` default; **288,454** / `273,289–296,896` single-thread — overlapping ranges, medians within ~4–5%), while supporting column omission, reordering, and casts.
- **What did not hold / concrete limits (contradicting any blanket "never drops data / lossless" reading):**
  - **Batch-level failure granularity in the consumer (D5):** A single row overflowing a `SMALLINT` column or failing a `TIMESTAMP` cast rolls back the entire batch (up to 50,000 rows), stops `run_single_table_consumer`, drops that batch inside the consumer, and leaves subsequent frames unread. A production consumer needs bisecting, a dead-letter path, or pre-flush validation against table constraints.
  - **Flush-boundary dependence of `VARCHAR` fallback text (D2, E6):** Chained promotions (`Int64 → Float64 → VARCHAR`) produce `"42.0"` / `"9007199254740992.0"` inside one batch vs `"42"` / `"9007199254740993"` across a flush boundary; and Rust vs DuckDB float formatting still diverges on 0.019% of doubles (sign-bit NaNs and rare 16–17-digit ties) and on all BC (`< year 1`) timestamps.
  - **Schema ownership ambiguity (D3, D4):** DuckDB's catalog does not record whether a column was declared by the user or inferred by the compactor. `DuckDbSink` decides solely by DuckDB column type (the 6 managed types `BOOLEAN`, `BIGINT`, `UBIGINT`, `DOUBLE`, `VARCHAR`, `BLOB`): user-declared `BIGINT` columns *are* altered to `VARCHAR` on string input (D4), while compactor-created `TIMESTAMP` columns are *not* altered across flushes even though in-batch `TIMESTAMP` promotes to `VARCHAR` (D3).
  - **Nil-only brand-new table (E1b):** A brand-new table whose *very first* batch contains only nil columns falls back to `VARCHAR`, so a later integer batch stores text (`"7"`).
  - **Cross-flush `ALTER COLUMN TYPE` rewrite cost (B8):** Rewriting 1,000,000 on-disk rows + `CHECKPOINT` on Linux (`f961cb4`, 5 runs) took **77.8 ms** (`73.5–92.7 ms`, default) / **65.4 ms** (`59.4–67.5 ms`, single-thread) for `BIGINT → DOUBLE`, and **230.0 ms** (`213.5–255.4 ms`, default) / **223.5 ms** (`221.8–240.3 ms`, single-thread) for `BIGINT → VARCHAR`. On very large tables, cross-flush type widening stalls flushes linearly with table size.

---

## 2. Faults and Limits That Remain

Summary of every fault/limit identified across Round 1 and Round 2, whether it was fixed or pinned, and the asserting test that demonstrates it:

| ID | What happens | Status | Asserting test |
|---|---|---|---|
| **A1** | Mid-row error previously leaked earlier fields into the next row | **Fixed** (atomic decode + validate; `+14–16%` overhead) | `test_a1_atomic_row_rejection_no_leak` |
| **A2 / E1a** | Explicit all-nil batch into existing column previously demoted `BIGINT → VARCHAR` or triggered `DEFAULT` | **Fixed** (emits `DataType::Null`, projects `CAST(NULL AS <ty>)`) | `test_a2_all_null_column_preserves_type`, `test_e1_nil_with_default_and_all_nil_new_table` |
| **E1b** | Brand-new table whose *very first* batch has only nil columns creates `VARCHAR` so later ints become text | **Pinned limit** | `test_e1_nil_with_default_and_all_nil_new_table` |
| **G1** | A field omitted by a row is stored as the column's `DEFAULT` if no row in the batch has the field, but as `NULL` if another row does, so the value depends on the flush boundary | **Unfixed, found by the manager after the builder finished** | None in the suite for the mixed batch; `reviews/manager-round3-probes.rs.txt` shows it (`test_e1_nil_with_default_and_all_nil_new_table` pins only the batch where no row has the field) |
| **A3 / D2** | Rust vs DuckDB `VARCHAR` formatting matches 100% on blobs & year `>= 1` timestamps, but differs on 0.019% of doubles (sign-bit NaNs, 16–17 digit ties) and 100% of BC (`< year 1`) timestamps | **Fixed for tested forms, not guaranteed (pinned)** | `test_a3_varchar_representation_parity`, `test_d2_varchar_formatter_parity_fuzz` |
| **E6** | Chained `Int64 → Float64 → VARCHAR` stores `"42.0"` / `"9007199254740992.0"` in one batch vs `"42"` / `"9007199254740993"` across a flush boundary | **Pinned limit** | `test_e6_chained_promotion_boundary_dependence_pinned` |
| **A4 / D6** | ASCII case folding merges `id`/`ID` and loses producer spelling (`userId → userid`); non-ASCII `É`/`é` stay distinct; empty key `""` rejected at row ingest | **Empty key fixed; folding & non-ASCII pinned** | `test_a4_case_colliding_keys_fold_and_merge`, `test_d6_key_names_empty_rejected_and_case_rules` |
| **A5 / E12** | MessagePack `ext -1` decodes to `TIMESTAMP` (microseconds; sub-µs truncated); `ts96` `i64::MAX` µs renders as DuckDB `infinity`; `ts96` near `i64::MIN` underflows intermediate multiply and falls back to `Ext(-1)` | **Fixed for normal range; boundaries pinned** | `test_a5_msgpack_ext_timestamp_and_unknown_ext`, `test_e12_timestamp96_boundary_values_pinned` |
| **A6 / D3 / D4** | Protection against `ALTER COLUMN` is by DuckDB type (outside the 6 managed types), NOT by table creator: user `BIGINT` *is* evolved to `VARCHAR` (D4), while compactor-created `TIMESTAMP` is *not* evolved across flushes (D3) | **Pinned** | `test_a6_user_provided_table_preserved_and_cast_errors`, `test_d3_timestamp_in_batch_vs_cross_flush`, `test_d4_user_table_managed_bigint_is_evolved` |
| **D5** | One bad row failing a DuckDB cast at flush rolls back & drops the whole batch (up to 50k rows) and stops `run_single_table_consumer`, leaving unread frames in the channel | **Pinned limit** | `test_d5_consumer_flush_failure_drops_batch_and_stops` |
| **D7** | Promotion log previously grew unboundedly (`O(rows)`) across batches | **Fixed** (aggregated per `(col, from, to, lossless)` with `occurrences`; cleared at `finish_batch`) | `test_d7_promotion_log_bounded_and_cleared_per_batch` |
| **E2 / E11** | Malformed frames previously aborted consumer; rejected rows postponed timeout flush | **Fixed** (per-row rejection; deadline checked every iteration) | `test_e2_and_e11_malformed_frames_and_busy_timeout_flush`, `test_b1_timeout_flush_without_threshold` |
| **E3 / E15** | `DOUBLE`-first then large `BIGINT` went unreported; `\|v\| > 2^53` falsely flagged exact `2^53 + 2` | **Fixed** (exact round-trip check in both arrival orders) | `test_e3_and_e15_exact_precision_loss_both_orders`, `test_int64_above_2_pow_53_widening_precision_loss`, `test_b8_cross_flush_bigint_to_double_and_alter_cost` |
| **E4** | Nested MessagePack `[NaN, +inf, -inf]` becomes JSON `[null,null,null]`; duplicate nested map keys keep last value | **Pinned limit** | `test_e4_nested_json_lossy_edges_pinned` |
| **E7** | Batch of only empty maps `[0x80]` previously failed `finish_batch` and lost row count | **Fixed** (`RecordBatchOptions::with_row_count`; `DEFAULT VALUES` on existing table, clear error on nonexistent table) | `test_e7_empty_map_batch` |
| **E8** | Trailing bytes after a complete MessagePack map were previously ignored | **Fixed** (`ensure_eof` / `TrailingBytes` across all decoders) | `test_e8_trailing_bytes_rejected` |
| **E9** | Failed nested `BEGIN` previously rolled back (and in DuckDB C++ invalidated) caller's open transaction; `duckdb 1.20001.0` `is_autocommit()` is hardcoded `true` | **Fixed** (`txid_current()` double-read guard before `BEGIN`, plus `began_tx` guard on `ROLLBACK`) | `test_e9_failed_begin_preserves_callers_transaction` |
| **E10** | Out-of-band `ALTER TABLE` left sink schema cache stale and altered user columns | **Fixed** (catalog refresh on cache miss) | `test_e10_schema_cache_refreshes_on_miss` |
| **E13** | `StringBuilder`/`BinaryBuilder` use 32-bit offsets: `2 GiB` of string/binary bytes in one column of one batch panics inside Arrow before row-count threshold | **Unfixed design limit** (needs byte-size flush threshold or `LargeStringBuilder`/`LargeBinaryBuilder`) | Not tested (2 GiB allocation omitted by instruction) |

---

## 3. Zero-Copy Borrowing Analysis (Manager Check #1)

Verified with explicit pointer-range assertions (`buf.as_ptr() .. buf.as_ptr() + buf.len()`) in `test_zero_copy_borrowing_and_edge_cases` and `test_a5_msgpack_ext_timestamp_and_unknown_ext`:

| Wire item | Borrowed zero-copy? | Details |
|---|---|---|
| `BorrowedFrame`: `table_name`, `metadata_bytes`, `row_bytes` | **Yes** | Sliced directly from `&[u8]` frame buffer after parsing the 16-byte header. |
| Valid UTF-8 map keys (`&'a str`) | **Yes** | `StrictBorrowedKey` implements *only* `visit_borrowed_str`. |
| Valid UTF-8 string values (`&'a str`) | **Yes** | MessagePack strings are length-prefixed with **no escape sequences**, so quotes, backslashes, newlines, and multibyte UTF-8 never force unescaping or copying. |
| Binary values (`&'a [u8]`) & unknown `ext` payloads (`&'a [u8]`) | **Yes** | Borrowed directly via `visit_borrowed_bytes`. |
| Invalid UTF-8 inside a MessagePack `str` **value** | **Cannot be borrowed as `&str`** | Rust `&str` requires UTF-8. In `rmp-serde 1.3.1` (`src/decode.rs:351-361`), `read_str_data` falls back to `visit_borrowed_bytes(buf)` — still zero-copy, but type-shifted to `BorrowedValue::Bytes`. Our low-level `scan_row_rmp` (`rmp::decode`) inspects raw markers and returns `Err(RmpScanError::InvalidUtf8(_))`. |
| Invalid UTF-8 inside a MessagePack `str` **map key** | **Rejected (`Utf8Error`)** | `StrictBorrowedKey` rejects `visit_borrowed_bytes`; row rejected atomically. |
| Nested MessagePack arrays/maps | **No (allocates, lossy on non-finite floats / dup keys)** | Deserialized via `serde_json::Value` into `NestedJson(String)` (see E4). |
| Per-row `Vec<(&'a str, BorrowedValue<'a>)>` spine (A1) | **Spine allocates; payloads zero-copy** | Enables atomic validation before builder mutation (`+14–16%` over unsafe streaming); string/binary payloads are copied once into Arrow builder buffers. |

---

## 4. Type-Conflict & Schema Evolution Policy

### Policy Table

| Existing Type (`from`) | Incoming Value | Resulting Type | Lossless? | Fallback Text Form |
|---|---|---|---|---|
| `NullOnly` (all-nil so far) | Any typed `T` | `T` | Yes | N/A (existing all-nil column projects `CAST(NULL AS <ty>)`; new all-nil column deferred unless entire first batch of a new table is nil-only, which creates `VARCHAR` — E1b) |
| `Int64` (`BIGINT`) | `Float64` (`DOUBLE`) | `Float64` (`DOUBLE`) | **Exact iff `(v as f64) as i128 == i128::from(v)`** (always exact for `\|v\| <= 2^53`, plus even/aligned powers above `2^53`) | N/A; actual precision-losing count reported in both `TypePromotion` (in-batch) and `FlushReport::lossy_widened_rows` (both cross-flush orders, E3/E15) |
| `Float64` (`DOUBLE`) | `Int64` (`BIGINT`) | `Float64` (`DOUBLE`) | **Exact iff `(v as f64) as i128 == i128::from(v)`** | N/A; precision-losing count reported both in-batch and cross-flush (E3/E15) |
| `Int64` / `UInt64` | Incompatible managed type (`Str`, `Bool`, `Bytes`, `UInt64`/`Int64`, etc.) | `Utf8` (`VARCHAR`) | Yes (exact decimal text) | Decimal digits (`"42"`, `"18446744073709551615"`) |
| `Float64` (`DOUBLE`) | Incompatible managed type | `Utf8` (`VARCHAR`) | **Close, not guaranteed** (D2, E6) | DuckDB-aligned (`42.0`, `1e+21`, `nan`/`inf`/`-inf`/`-0.0`); 0.019% fuzz divergence on sign-bit NaNs & 16–17-digit last-ulp ties |
| `Boolean` (`BOOLEAN`) | Incompatible managed type | `Utf8` (`VARCHAR`) | Yes | `"true"` / `"false"` |
| `Binary` (`BLOB`) | Incompatible managed type | `Utf8` (`VARCHAR`) | Yes (0/20,002 fuzz mismatches) | DuckDB `Blob::ToString`: printable ASCII `32..=126` (except `\`, `'`, `"`) verbatim, else `\xHH` uppercase |
| `TimestampMicros` (`TIMESTAMP`) — **in-batch** | Incompatible (e.g. `Str`) | `Utf8` (`VARCHAR`) | Yes for years `>= 1` to µs precision (sub-µs truncated; BC years differ from DuckDB `(BC)`) | `"YYYY-MM-DD HH:MM:SS[.ffffff]"` UTC |
| `TIMESTAMP` — **cross-flush** (D3) | Incompatible (e.g. `"yesterday"`) | **Preserved (`TIMESTAMP`) — batch fails & rolls back** | N/A | DuckDB attempts `CAST(col AS TIMESTAMP)`; valid ISO strings insert, invalid strings reject the batch |
| Existing column of any type **outside the 6 managed types** (`INTEGER`, `SMALLINT`, `TIMESTAMP`, `DATE`, `UUID`, `DECIMAL`, etc.) | Any incoming type | **Preserved (never altered)** | N/A | DuckDB casts into the declared type or rolls back the batch; note user-made columns whose type *is* one of the 6 managed types (e.g. `BIGINT`) **are** evolved (D4) |
| SQL `NULL` in any widening | Any | Remains SQL `NULL` | Yes | Never stringified to `"null"` |

### Alternatives Considered & Rejected
1. **`DECIMAL(38, s)` for `Int64 + Float64`:** Fixed scale cannot represent arbitrary float exponents (`1e21`, `NaN`, `Inf`).
2. **Always promote `Int64 + Float64` to `VARCHAR` when precision is lost:** Breaks numeric SQL aggregations (`SUM`, `AVG`); keeping `DOUBLE` + exact loss telemetry fits analytics better.
3. **DuckDB `UNION(...)` columns:** Poor Arrow interop and awkward SQL (`union_extract`).
4. **Split typed sibling columns (`metric__i64`, `metric__f64`, `metric__str`):** Avoids `ALTER COLUMN` rewrites and flush-boundary text drift, at the cost of column explosion and requiring a view layer; worth reconsidering for 100M+ row tables.
5. **JSON-encoding strings (`"\"hello\""`) in `VARCHAR` fallback:** Distinguishes `"42"` from `42` but breaks ergonomic SQL predicates (`WHERE col = 'foo'`).

---

## 5. Deviations from the Prompt (and Why)

1. **16-byte frame header layout (`src/wire.rs`):** `magic: [u8; 4] = *b"TRB0"`, `version: u16 = 1`, `flags: u16 = 0`, `table_name_len: u32`, `meta_len: u32` (little-endian).
2. **Added `serde_json = "1"`:** Serializes nested MessagePack arrays/maps into `NestedJson(String)` (with lossy limits pinned in E4).
3. **Used `ArrowVTab` (`ArrowBatchRegistration::new` + `INSERT INTO ... BY NAME SELECT ... FROM arrow(?)`) instead of `Appender::append_record_batch`:** `Appender` requires exact positional column equality with the target table, breaking column omission/reordering/casts. `duckdb 1.20001.0`'s safe token-based `ArrowBatchRegistration` supports `INSERT BY NAME` and achieves throughput comparable to fixed-schema `Appender`.
4. **`arrow 60.2.0` / `duckdb 1.20001.0` API findings:** `ArrayBuilder` trait import required for `.len()`; `rmp_serde::Deserializer<ReadRefReader>` lacks `into_inner()` so trailing-byte detection uses `deserialize_any(ExpectEofVisitor)`; `duckdb::Connection::is_autocommit()` is a stub hardcoded `true` so open caller transactions are detected via two `SELECT txid_current()` calls (E9).
5. **Atomic row validation (A1), ASCII case folding (A4), empty-key rejection (D6), `DataType::Null` typed-NULL projection (A2/E1), bounded `promotions` (D7), transactional `&RecordBatch` flush (B7), and `run_single_table_consumer` with `recv_timeout` (B1/E2/E11).**

---

## 6. Measured Linux Results

**Machine:** Linux x86_64 remote container (`6.18.65`), `Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 logical cores, `rustc 1.99.1`, `--release --locked`.

### 6.1 Final Commit `f961cb4` — 5 Runs Default Threads + 5 Runs `--test-threads=1`

Raw logs committed under `runs/linux/`:
- `runs/linux/default-threads-run-{1..5}.txt` (5 × 5 = 25 inner throughput samples)
- `runs/linux/single-thread-run-{1..5}.txt` (5 × 5 = 25 inner throughput samples)

#### Wire Size & Memory (10-field `BenchEvent`, 100,000 rows, commit `f961cb4`)
- Row-only named MessagePack map: **135 / 140.72 / 143 B** (min / mean / max; total **13.42 MiB** = `14,072,233 B`)
  - Split: `1 B` map header + `77 B` key names (**55.4%**) + `62.72 B` values (**44.6%**)
- Positional MessagePack array (`rmp_serde::to_vec`, no key names): **58 / 63.72 / 66 B** (self-describing overhead **+77.00 B/row**, **2.21×**)
- Whole 16B-framed message (16B hdr + 12B table + meta + row): **175 / 183.41 / 187 B** (total **17.49 MiB** = `18,340,777 B`)
- Arrow `RecordBatch` `get_array_memory_size`: **sum of two 50k batches = 11.54 MiB** (`12,101,632 B`); **peak single 50k batch = 5.77 MiB** (`6,050,816 B`)

#### Throughput & 1M-Row `ALTER COLUMN` (commit `f961cb4`, aggregated across `runs/linux/`)

| Metric (Linux x86_64, Xeon 2.30 GHz, 4 cores, commit `f961cb4`) | Default threads (5 files) | `--test-threads=1` (5 files) |
|---|---|---|
| 100k compaction-only, atomic (min / med / max rows/s, n=25) | `445,451 / 718,693 / 735,067` (med `1,391.4 ns/r`) | `667,480 / 712,036 / 737,698` (med `1,404.4 ns/r`) |
| 100k compaction-only, unchecked streaming (min / med / max rows/s, n=25) | `494,120 / 822,502 / 848,176` (med `1,215.8 ns/r`; atomic `+14.4%`) | `692,024 / 827,002 / 840,319` (med `1,209.2 ns/r`; atomic `+16.1%`) |
| 100k end-to-end `ArrowVTab BY NAME` + `CHECKPOINT` (min / med / max rows/s, n=25) | `274,427 / 303,659 / 311,736` | `282,760 / 303,162 / 316,272` |
| 100k end-to-end fixed-schema `Appender` + `CHECKPOINT` (min / med / max rows/s, n=25) | `258,762 / 291,898 / 300,105` | `273,289 / 288,454 / 296,896` |
| 1,000,000-row on-disk `ALTER COLUMN BIGINT→DOUBLE` + `CHECKPOINT` (n=5) | `73.5 / 77.8 / 92.7 ms` | `59.4 / 65.4 / 67.5 ms` |
| 1,000,000-row on-disk `ALTER COLUMN BIGINT→VARCHAR` + `CHECKPOINT` (n=5) | `213.5 / 230.0 / 255.4 ms` | `221.8 / 223.5 / 240.3 ms` |

#### Sparse Column Scaling (commit `f961cb4`, 5-run medians across `runs/linux/`, 4 present fields, 5,000 measured rows + 1 seed row = 5,001 batch rows)

**Default threads (5-run medians):**

| cols | wm-hot ns/r | wm-hot fin | wm-hot tot* | wm-sprd ns/r | sprd fin | wm-sprd tot* | nv-hot ns/r | nv-sprd ns/r | batch MiB | ddb flush (med, range) |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 10 | 554.0 | 0.08 ms | 573.0 | 673.1 | 0.01 ms | 675.3 | 693.4 | 757.2 | 0.52 MiB | 45.6 ms (43.7–50.0) |
| 100 | 563.4 | 0.84 ms | 729.8 | 1,302.5 | 0.09 ms | 1,325.5 | 2,569.3 | 2,877.0 | 4.01 MiB | 92.1 ms (90.4–105.7) |
| 1,000 | 566.2 | 9.20 ms | 2,425.1 | 6,040.1 | 3.09 ms | 6,657.9 | 24,610.1 | 30,116.2 | 38.98 MiB | 476.6 ms (465.0–489.0) |
| 10,000 | 573.1 | 99.98 ms | 20,568.5 | 27,593.7 | 99.42 ms | 47,346.9 | 450,362.8 | 842,613.1 | 388.69 MiB | skipped* |

**`--test-threads=1` (5-run medians):**

| cols | wm-hot ns/r | wm-hot fin | wm-hot tot* | wm-sprd ns/r | sprd fin | wm-sprd tot* | nv-hot ns/r | nv-sprd ns/r | batch MiB | ddb flush (med, range) |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 10 | 549.9 | 0.09 ms | 564.3 | 668.0 | 0.01 ms | 669.9 | 716.2 | 814.3 | 0.52 MiB | 47.3 ms (44.2–49.9) |
| 100 | 576.1 | 0.89 ms | 755.0 | 1,344.9 | 0.10 ms | 1,364.6 | 2,908.0 | 2,881.8 | 4.01 MiB | 92.6 ms (90.8–94.7) |
| 1,000 | 575.5 | 8.44 ms | 2,243.2 | 5,825.4 | 3.12 ms | 6,453.3 | 26,605.5 | 30,002.7 | 38.98 MiB | 473.2 ms (450.7–519.3) |
| 10,000 | 579.5 | 99.93 ms | 20,561.3 | 26,350.8 | 91.85 ms | 46,245.1 | 446,669.4 | 843,093.0 | 388.69 MiB | skipped* |

`tot*` = per-rep median of `(5,000-row ingest + finish_batch) / 5,001 batch rows` (seed row push excluded from ingest). Like-for-like spread ingest speedup at 10,000 columns (`nv-sprd / wm-sprd`): **30.5×** (default threads) / **32.0×** (`--test-threads=1`).

### 6.2 Historical Baseline — Round-1 Commit `445c3b3` (retained for comparison)

Measured on the same Linux x86_64 4-core container at commit `445c3b3` (single run each mode; note `445c3b3` preceded E8 trailing-byte check and D6 empty-key check):
- Atomic compaction-only (5 inner runs): default `750,923 / 774,367 / 780,251 rows/s` (`1,291.4 ns/r`); `--test-threads=1` `696,535 / 711,550 / 718,377 rows/s` (`1,405.4 ns/r`).
- `ArrowVTab BY NAME` end-to-end (5 inner runs): default `297,807 / 305,814 / 313,344 rows/s`; `--test-threads=1` `297,387 / 300,638 / 307,063 rows/s`.
- Single `Appender` run at `445c3b3`: default `264,368 rows/s` (`378.3 ms`); `--test-threads=1` `267,236 rows/s` (`374.2 ms`).
- 1M-row `ALTER COLUMN` at `445c3b3`: default `89.7 ms` (`DOUBLE`) / `301.0 ms` (`VARCHAR`); `--test-threads=1` `71.5 ms` / `237.6 ms`.

---

## 7. What Could Not Be Tested / Open Limits

- **10,000-column DuckDB flush:** Skipped in `test_sparse_watermark_o_present_fields_scaling` to keep automated test runtime reasonable; 10, 100, and 1,000 columns are flushed and checkpointed to on-disk DuckDB.
- **2 GiB single-column string/binary overflow (E13):** Documented from Arrow source (`StringBuilder`/`BinaryBuilder` 32-bit offsets); intentionally not allocated in unit tests.
- **Multi-table routing & bounded-channel backpressure:** Tested single-table multi-producer ingestion and timeout flushing; multi-table demultiplexing under global memory budgets was out of scope.
- **Sub-microsecond timestamp precision:** MessagePack `timestamp64`/`timestamp96` nanoseconds truncate to microseconds to match DuckDB `TIMESTAMP`.
- **Crash recovery / `SIGKILL` WAL durability** and **concurrent reader contention during 1M-row `ALTER COLUMN TYPE`** were not tested.

---

## Local macOS results (manager)

Written by the manager. Machine: Apple M5 Pro, 18 logical cores, 64 GiB, macOS 26.4, APFS; `rustc 1.99.1`, `cargo 1.99.1` (the repository's pin); commit `4c51019`. Five runs with the prompt's command and five with `--test-threads=1`, on 2026-12-19. The machine was shared with the other prototype sessions: load average 5.7 at the start and 5.5 at the end ([`runs/macos/env.txt`](runs/macos/env.txt)). Raw logs: `runs/macos/parallel_run_{1..5}.log` and `runs/macos/sequential_run_{1..5}.log`; the ranges below are in [`runs/macos/summary.txt`](runs/macos/summary.txt), produced by [`runs/summarise.py`](runs/summarise.py).

**Result:** 32 of 32 tests pass in all ten runs. No test of the final code passes on one machine and fails on the other. The first full cut (`cd58cb0`) was pushed before the builder had compiled it and did not compile on macOS, for two reasons: the `ArrayBuilder` trait was not in scope, and one line needed a type annotation. It was never compiled on Linux, so that is not a platform difference.

### Wire size and memory (measured, local macOS; deterministic, equal to Linux)

- Row-only named map 135 / 140.72 / 143 B; positional array 58 / 63.72 / 66 B; whole frame 175 / 183.41 / 187 B.
- 100,000 rows: 13.42 MiB of row bytes, 17.49 MiB of frames; the two 50,000-row Arrow batches total 11.54 MiB (5.77 MiB each).

### Throughput, 100,000 ten-field rows (measured, local macOS, `4c51019`; min / median / max, n = 25 per cell)

| Metric | Default threads | `--test-threads=1` |
|---|---|---|
| Compaction only, atomic rows (rows/s) | 2,907,216 / 3,121,034 / 3,200,559 (320.4 ns/row median) | 2,905,059 / 3,102,210 / 3,152,370 (322.4 ns/row) |
| Compaction only, streaming baseline (rows/s) | 3,740,054 / 3,963,647 / 4,080,821 (252.3 ns/row) | 3,679,627 / 3,961,017 / 4,031,026 (252.5 ns/row) |
| Cost of atomic rows, per test run (n = 5) | +25.5 / +25.9 / +27.1 % | +23.7 / +27.6 / +28.4 % |
| End to end, Arrow table function + `BY NAME` + checkpoint (rows/s) | 1,498,492 / 1,591,654 / 1,642,241 | 1,442,591 / 1,591,825 / 1,640,285 |
| End to end, fixed-schema Arrow appender + checkpoint (rows/s) | 1,484,445 / 1,562,534 / 1,622,050 | 1,446,110 / 1,547,471 / 1,586,825 |
| `ALTER COLUMN` on 1,000,000 stored rows + checkpoint, `BIGINT` to `DOUBLE` (ms, n = 5) | 7.1 / 7.1 / 7.3 | 7.0 / 7.3 / 7.6 |
| Same, `BIGINT` to `VARCHAR` (ms, n = 5) | 31.9 / 33.4 / 34.2 | 30.6 / 32.2 / 34.3 |
| Timeout flush under a stream of rejected frames, 80 ms timeout (ms, n = 5) | 102.0 / 102.2 / 138.8 | 87.9 / 88.9 / 90.1 |

"Compaction only" is one timer around frame parse, decode, validation, Arrow append and both `finish_batch` calls. "End to end" adds two flushes into a fresh on-disk database and a `CHECKPOINT`.

### Cost per row against table width (measured, local macOS, `4c51019`, `--test-threads=1`; four present fields, 5,000 measured rows; min / median / max over five runs)

| Columns | Watermark, same four columns: ingest ns/row | its total ns/row (ingest + `finish_batch`) | Watermark, spread: ingest ns/row | its total ns/row | Every-column NULL append, spread: ingest ns/row | Batch | DuckDB flush + checkpoint |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 10 | 113.8 / 115.6 / 120.2 | 114.5 / 116.3 / 121.1 | 192.9 / 194.5 / 208.2 | 193.2 / 194.8 / 208.4 | 185.6 / 192.8 / 203.5 | 0.52 MiB | 4.1 / 4.2 / 4.4 ms |
| 100 | 112.3 / 116.1 / 119.1 | 126.7 / 128.7 / 132.6 | 268.9 / 275.1 / 292.8 | 271.8 / 278.1 / 295.7 | 545.9 / 555.7 / 569.3 | 4.01 MiB | 14.9 / 15.1 / 15.4 ms |
| 1,000 | 109.0 / 114.6 / 120.1 | 335.8 / 366.4 / 491.7 | 1,419.3 / 1,464.4 / 1,875.1 | 1,508.1 / 1,558.1 / 1,969.5 | 4,990.3 / 5,114.1 / 5,530.8 | 38.98 MiB | 104.6 / 110.3 / 114.6 ms |
| 10,000 | 114.8 / 117.1 / 121.7 | 3,566.1 / 3,854.6 / 4,456.3 | 6,563.3 / 6,977.0 / 7,235.3 | 12,065.8 / 13,026.3 / 13,770.2 | 55,044.8 / 57,307.8 / 57,739.8 | 388.69 MiB | not run |

Ratios of the 10,000-column figure to the 10-column figure, per run (min / median / max; default threads, then single):

- watermark, same four columns, ingest: 0.96 / 1.02 / 1.11 and 0.97 / 1.01 / 1.06
- watermark, same four columns, total: 29.91 / 32.98 / 41.33 and 30.59 / 32.90 / 38.37
- watermark, spread, ingest: 26.72 / 32.26 / 39.63 and 33.52 / 35.31 / 37.50
- watermark, spread, total: 48.52 / 60.93 / 76.31 and 61.95 / 64.72 / 71.27
- every-column append, spread, ingest: 265.44 / 297.10 / 307.63 and 282.68 / 298.19 / 302.22

### Final-commit run (measured, local macOS)

The prompt's command at `32587d5`, whose `src/`, `tests/`, `Cargo.toml` and `Cargo.lock` are identical to `f961cb4` and `4c51019`. The commit that adds this quotation changes only this file, `reviews/` and `runs/`. Full log: [`runs/macos/final_run_at_32587d5.log`](runs/macos/final_run_at_32587d5.log). Excerpt, in log order:

```text
# commit 32587d5 | cargo test --release --locked -- --nocapture | rustc 1.99.1 (58cf8f9c3 2026-10-13) | Sat Dec 19 01:15:10 PST 2026 |  1:15  up 259 days,  2:47, 142 users, load averages: 3.00 3.84 4.94
[zero-copy] verified pointer bounds for BorrowedFrame, BorrowedRow (rmp-serde), scan_row_rmp (rmp), invalid-UTF-8 str fallback -> Bytes, invalid-UTF-8 key -> Utf8Error, and nested container -> allocating JSON String
[type-promotion] verified all 502 rows in DuckDB: metric=DOUBLE, another_col=VARCHAR
[sparse-union threshold=50000] 30,000 interleaved rows (17315 producer switches, 1 flush(es)) -> DuckDB OK: col_a=20000, col_b=10000 (sum=144985000), col_c=10000 (sum=24997500), col_d=200 (sum=20100)
[multi-flush] 4 flushes (3,500 rows) verified on disk: ADD COLUMN, omitted column -> NULL, cross-flush ALTER COLUMN, post-widening narrower inserts.
[sparse-union threshold=7000] 30,000 interleaved rows (18077 producer switches, 5 flush(es)) -> DuckDB OK: col_a=20000, col_b=10000 (sum=144985000), col_c=10000 (sum=24997500), col_d=200 (sum=20100)
Wire size (row-only named msgpack map):  min=135 B, mean=140.72 B, max=143 B
  row split (B6): map_hdr=1 B + key_names=77 B (55.4%) + values=62.72 B (44.6%)
Wire size (positional msgpack array):    min=58 B, mean=63.72 B, max=66 B (self-describing cost = +77.00 B/row, 2.21x)
Wire size (whole 16B-framed message):    min=175 B, mean=183.41 B, max=187 B
  atomic (default): min=2806315, median=3031095, max=3087925 rows/s (median 329.9 ns/row)
  unchecked-streaming (A1 baseline): median 3868915 rows/s (258.5 ns/row) -> atomic overhead = +71.4 ns/row (+27.6%)
End-to-end summary (5 runs, ArrowVTab BY NAME + CHECKPOINT): min=1524436, median=1528621, max=1543017 rows/s
Appender summary (5 runs, fixed-schema Appender + CHECKPOINT): min=1481934, median=1509896, max=1522100 rows/s
Scaling ratios (10,000 cols / 10 cols, D1): wm-hot ingest=0.94x (<5x) | wm-hot total*=31.17x (>10x) | wm-sprd ingest=53.43x | wm-sprd total*=104.77x (>10x) | naive-hot ingest=379.90x (>20x) | naive-sprd ingest=279.06x | like-for-like spread ingest speedup at 10k cols = 5.1x
[D2 fuzz] blobs: 0/20002 mismatches | timestamps (year>=1): 0/102012, BC (<year 1): 2000/2000 | doubles: 39/200033 (0.019%)
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.32s
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s
```

This eleventh macOS run is not pooled into the ranges above, and three of its figures fall outside them: one compaction sample at 2,806,315 rows/s (pooled minimum 2,907,216, default), the spread ingest ratio at 53.43x (pooled 26.72–39.63) and the spread total ratio at 104.77x (pooled 48.52–76.31). Read the pooled ranges as what ten runs showed, not as bounds. No verdict changes: the spread ratios are worse here, and they already failed.

### Differences between the machines

- **Speed.** The Mac is about 4.3 times the Linux guest on compaction (3.12 M against 0.72 M rows/s, default medians) and about 5.2 times end to end (1.59 M against 0.30 M). The Linux guest has 4 cores and an overlay filesystem; the comparison says nothing about Linux as such.
- **Cost of atomic rows.** About 68 ns a row on the Mac (320.4 against 252.3, default medians) and about 176 ns on Linux (1,391.4 against 1,215.8), which is 24–28% and 10–21% of each machine's streaming path.
- **Watermark against every-column append, same spread input, 10,000 columns.** 7.3–10.9 times on the Mac and 22.0–43.5 times on Linux. On the Mac the every-column variant costs about the same on spread and on fixed columns (about 57,000 ns/row); on Linux the spread input costs it nearly twice as much (about 843,000 against 447,000 ns/row).
- **Shape.** The ratios against table width agree: flat for the fixed four columns' ingest, 25–44 times for spread ingest, and 28–78 times once the batch is finalised, on both machines.
- **`ALTER COLUMN` on 1,000,000 rows.** 7.0–7.6 ms and 30.6–34.3 ms on the Mac; 59.4–92.7 ms and 213.5–255.4 ms on Linux.

### What the manager checked beyond rerunning

- **Probes** (measured, local macOS; source and output under `reviews/`): six faults in the first cut (`manager-round1.md`), eight further behaviours in the second (`manager-round2.md`), and eight of the independent reviewer's findings run and reproduced (`manager-round2-reviewer-checks-output-macos.txt`).
- **Parity fuzz** (measured, local macOS): the Rust text formatters against DuckDB's own cast: blobs 0 mismatches of 20,002; timestamps 0 of 102,012 from year 1 on and 2,000 of 2,000 before year 1; doubles 39 of 200,033. It is now `test_d2_varchar_formatter_parity_fuzz`.
- **Round-3 probes** (measured, local macOS, on `32587d5`'s `src/`): the omitted-field default (G1) and the narrow batch into a wide table (`manager-round3-probes-output-macos.txt`).
- **Tests read for vacuity.** Every test was read. Expected SQL values come from the generators, not from the compactor; the zero-copy test asserts pointer ranges; the scaling test asserts the unfavourable ratios as well as the favourable one; the throughput test checks an aggregate of all ten columns on every run.
- **Claims read in source.** `duckdb 1.20001.0`'s `Connection::is_autocommit()` returns `true` unconditionally (read: `duckdb-1.20001.0/src/inner_connection.rs:264`), which is why the sink detects an open transaction with two `txid_current()` reads. The 2 GiB limit of the 32-bit string and binary builders (E13) was read by the reviewer and not run by anyone.
- **A toolchain trap, recorded because it nearly put wrong numbers here.** A first set of ten macOS runs went through a helper script whose shell found a different `cargo` (1.96.0) ahead of the repository's pinned 1.99.1 and rebuilt everything with it. Those logs were discarded and the runs redone; `runs/macos/env.txt` records the toolchain.

### Not known after this spike

- Throughput through the channel with producers running, with several tables, or with backpressure: the benchmark feeds pre-encoded frames from memory on one thread.
- Peak resident memory during `finish_batch`; only the finished batch was sized.
- The flush into DuckDB of a batch with 10,000 live columns (only a four-column batch was flushed into a table that wide), and `ALTER COLUMN` on tables far above a million rows.
- Row sizes for any shape other than the one ten-field row, and what producers in other languages emit (32-bit floats, `str8` keys, legacy raw strings).
- Behaviour on a crash between flushes, and with readers on the database during an `ALTER`.
- Numbers on an unloaded machine: every macOS figure was taken with other agents running.
