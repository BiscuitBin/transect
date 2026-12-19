# Prototype r3 Findings — Option B: Self-Describing MessagePack Rows + Consumer Columnar Compactor

**Crate:** `prototypes/p_opt_b_msgpack_compactor`  
**Toolchain & pinned versions:** `rustc 1.99.1`, `cargo 1.99.1`, `duckdb 1.20001.0` (bundled DuckDB), `arrow 60.2.0` (via `duckdb::arrow`), `rmp 0.8.15`, `rmp-serde 1.3.1`, `indexmap 2.15.0`, `crossbeam-channel 0.5.17`, `bytes 1.12.2`, `serde 1.0.230`, `serde_json 1.0.157`.  
**Measurement machine (Builder Linux container):** Linux x86_64 (kernel `6.18.65`, KVM remote container), `Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 logical cores (4 cores × 1 thread).  
**Manager cross-check machine (from `reviews/manager-round1.md` on `d271fd4`):** macOS arm64, Apple M5 Pro, 18 logical cores (all 7 round-0 tests passed; round-1 tests pending manager rerun).  
**`unsafe` code used:** **None (0 `unsafe` blocks anywhere in `src/` or `tests/`).** `rmp-serde` slice borrowing, `duckdb::vtab::arrow::ArrowBatchRegistration::new(RecordBatch)`, and safe Arrow builders required zero `unsafe`.

---

## 1. Hypothesis Verdicts

### Hypothesis 1 — Compact self-describing MessagePack wire payloads (~110–160 B) with decoupled producers
**Verdict: PARTLY HELD**

- **What held:** Decoupled producers freely omit fields, reorder keys on the wire (verified: Producer B sends `ts` before `id`), introduce new columns on any row, and emit heterogeneous types with zero central schema registry. For our realistic 10-field event row (`BenchEvent`), the **row-only** named MessagePack map is **135 / 140.72 / 143 B** (min / mean / max) — squarely inside the prompt's 110–160 B target.
- **What did not hold / cost of self-description:**
  - Including the 16-byte frame header + 12-byte table name (`bench_events`) + compact MessagePack `FrameMetadata` (~14.7 B) pushes the **whole queued frame** to **175 / 183.41 / 187 B**, above the 110–160 B range.
  - Self-description is expensive per row: **78 B (55.4%)** of the 140.72 B row is `1 B` map header + `77 B` repeated field names, while the actual 10 values average **62.72 B (44.6%)**. Encoding the exact same struct as a positional MessagePack array (`rmp_serde::to_vec`, no key names) is **58 / 63.72 / 66 B** — meaning self-describing keys add **+77.00 B/row (2.21×)** over positional encoding.
  - Interestingly, once compacted into Arrow columns, the in-memory dense `RecordBatch` for 100,000 rows is **11.54 MB** (`12,101,632 B`), *smaller* than the row-only wire payload (**13.42 MB**) and whole-frame wire payload (**17.49 MB**) because repeated field names disappear in columnar form.

### Hypothesis 2 — Consumer `TableCompactor` into dense Arrow `RecordBatch`es + DuckDB schema evolution
Split into three distinct parts as requested:

#### 2a. Per-row ingest (`TableCompactor` with watermark NULL-backfilling)
**Verdict: PARTLY HELD (holds for hot-column subsets; degrades when rows touch random columns across wide tables)**

- When each row populates a fixed hot subset of 4 columns while `total_cols` grows 1,000× (`10 → 100 → 1,000 → 10,000` columns), watermark ingest stays flat: **531.0 → 543.5 ns/row** (`1.02×` default threads; `580.3 → 559.4 ns/row`, `0.96×` on `--test-threads=1`), whereas the naive per-row NULL loop degrades linearly from **669.7 → 561,794.6 ns/row** (`838.89×` default; `774.83×` single-threaded).
- **However**, when each row's 4 fields are spread pseudo-randomly across all `N` columns (`wm-sprd`), every revisit pays bulk `append_nulls(gap)` during ingest, pushing ingest from **641.0 ns/row** (10 cols) to **39,646.9 ns/row** (10,000 cols). It is still ~14× faster than naive at 10,000 cols (bulk `memset` beats per-row branching), but it is **not** `O(present_fields)` once all columns are actively visited across a batch.
- On dense 10-field rows (`100,000` rows, 2 × 50,000 batches), clean compaction-only throughput (single timer, includes frame parse + atomic decode/validate + Arrow build + `finish_batch`) is **774,367 rows/s** median (`1,291.4 ns/row`, default threads) and **711,550 rows/s** (`1,405.4 ns/row`, `--test-threads=1`). Making rows atomic (A1, preventing mid-row errors from leaking values into the next row) costs **+180.6 to +192.4 ns/row (+14.7% to +17.5%)** relative to the unsafe unchecked-streaming baseline (`909,943 rows/s` default / `816,503 rows/s` single-threaded).

#### 2b. Dense Arrow `RecordBatch` at flush
**Verdict: FAILED for very wide sparse tables; HELD for moderate-width tables**

- Finalizing a dense Arrow `RecordBatch` is fundamentally **`O(columns × rows)` in both time and memory**, regardless of watermark ingest:
  - At `10,000` columns × `5,001` rows, `finish_batch()` alone takes **198.09–229.35 ms** (**~40,000–46,000 ns/row** amortized — ~75× slower than the `543 ns/row` hot ingest!), and the resulting dense `RecordBatch` consumes **388.69 MB** of RAM mostly for zero-filled NULL slots (`8 B × 5,001 × 10,000 ≈ 400 MB`).
  - Flushing a 1,000-column × 5,001-row batch to on-disk DuckDB + `CHECKPOINT` takes **492.4–494.4 ms** (~10,000 rows/s, `38.98 MB` batch), vs **45.7–48.3 ms** at 10 columns (`0.52 MB` batch).
- **Architectural takeaway:** Watermark backfilling is a strong win for moderate schemas (tens to low hundreds of columns) and across flushes (where columns absent from an entire batch are never materialized in that batch's `TableCompactor` at all and are NULL-filled by DuckDB's `INSERT BY NAME`). It does **not** solve unboundedly wide sparse key-value schemas (1,000–10,000+ columns active in a single batch); those require a `MAP`/`JSON`/sharded representation rather than dense Arrow columns.

#### 2c. Schema evolution and commit throughput in DuckDB
**Verdict: HELD (with explicit operational caveats on cross-flush `ALTER COLUMN TYPE` and user-provided tables)**

- `ALTER TABLE ... ADD COLUMN IF NOT EXISTS` + `ALTER TABLE ... ALTER COLUMN ... SET DATA TYPE` + `INSERT INTO ... BY NAME SELECT ... FROM arrow(?)` work cleanly across multiple flushes on an on-disk DuckDB database, **inside a single `BEGIN TRANSACTION` ... `COMMIT` / `ROLLBACK` transaction** (verified in `test_b7_flush_failure_transaction_and_batch_retention`: when `INSERT` fails on a cast error, DuckDB rolls back the preceding `ALTER TABLE ADD COLUMN` atomically!).
- Full end-to-end throughput for 100,000 10-field rows (atomic compaction + two 50,000-row `ArrowVTab` `INSERT BY NAME` flushes + on-disk `CHECKPOINT`) is **305,814 rows/s** median (`327.0 ms`, default threads) and **300,638 rows/s** (`332.6 ms`, `--test-threads=1`) — slightly *faster* than fixed-schema `Appender::append_record_batch + CHECKPOINT` (**264,368–267,236 rows/s**, `374.2–378.3 ms`) while supporting arbitrary column subsets, column reordering, and casts!
- Cross-flush `ALTER COLUMN ... SET DATA TYPE` **rewrites the entire existing column on disk**: on 1,000,000 existing rows + `CHECKPOINT` (Linux x86_64 4 cores), `BIGINT → DOUBLE` took **71.5–89.7 ms** and `BIGINT → VARCHAR` took **237.6–301.0 ms**. On multi-hundred-million-row tables, cross-flush type widening would stall flushes noticeably.
- User-provided tables with types outside the compactor's inferred lattice (`INTEGER`, `SMALLINT`, `TIMESTAMP`, `DATE`, `UUID`, `DECIMAL`, etc.) must **never** be auto-rewritten to `VARCHAR` (A6); preserving their declared types and letting DuckDB cast (or atomically roll back the batch on cast failure) keeps user schemas intact.

---

## 2. Zero-Copy Borrowing Analysis (Manager Check #1)

Verified with explicit pointer-range assertions (`buf.as_ptr() .. buf.as_ptr() + buf.len()`) in `test_zero_copy_borrowing_and_edge_cases` and `test_a5_msgpack_ext_timestamp_and_unknown_ext`:

| Wire item | Borrowed zero-copy? | Details |
|---|---|---|
| `BorrowedFrame`: `table_name`, `metadata_bytes`, `row_bytes` | **Yes** | Sliced directly from `&[u8]` frame buffer after parsing the 16-byte header. |
| Valid UTF-8 map keys (`&'a str`) | **Yes** | `StrictBorrowedKey` implements *only* `visit_borrowed_str` (no `visit_str`/`visit_string`). |
| Valid UTF-8 string values (`&'a str`) | **Yes** | MessagePack strings are length-prefixed (`fixstr`/`str8`/`str16`/`str32`) with **no escape sequences**, so unlike JSON, strings with quotes, backslashes, newlines, or multibyte UTF-8 never require unescaping or copying. |
| Binary values (`&'a [u8]`) | **Yes** | `bin8`/`bin16`/`bin32` via `visit_borrowed_bytes`. |
| MessagePack `ext` payloads (`&'a [u8]`) | **Yes** | `rmp-serde` passes an `ExtDeserializer` yielding `(i8, &'de [u8])` zero-copy; unknown `ext` tags keep `data: &'a [u8]` inside the frame buffer, and timestamp `ext -1` decodes directly into an `i64` microsecond value. |
| Invalid UTF-8 inside a MessagePack `str` **value** | **Cannot be borrowed as `&str`** | Rust `&str` requires valid UTF-8. In `rmp-serde 1.3.1` (`src/decode.rs:351-361`), `read_str_data` runs `str::from_utf8(buf)` and on `Err` falls back to `visitor.visit_borrowed_bytes(buf)`. Because `BorrowedValueVisitor` accepts borrowed bytes, `rmp-serde` silently turns a corrupt `str` value into `BorrowedValue::Bytes(&'a [u8])` (still zero-copy, but type-shifted to `Bytes`!). By contrast, our low-level `scan_row_rmp` (`rmp::decode`) inspects raw markers and returns `Err(RmpScanError::InvalidUtf8(_))`. |
| Invalid UTF-8 inside a MessagePack `str` **map key** | **Rejected (`Utf8Error`)** | `StrictBorrowedKey` refuses `visit_borrowed_bytes`, so `rmp-serde` returns `Err(Error::Utf8Error(_))` and the row is rejected atomically. |
| Nested MessagePack arrays/maps | **No (allocates)** | Cannot be represented as a single flat `&[T]` slice via serde; deserialized to `BorrowedValue::NestedJson(String)` via `serde_json`. (A raw low-level `rmp` scanner could borrow the raw nested MessagePack sub-slice zero-copy if desired, at the cost of storing raw MessagePack bytes instead of JSON text.) |
| Streaming `io::Read` input (not `&[u8]`) | **No (allocates)** | `rmp-serde`'s `ReadReader` returns `Reference::Copied` into an internal buffer; zero-copy requires a contiguous `&[u8]` slice (such as `bytes::Bytes` from the channel). |
| Per-row `Vec<(&'a str, BorrowedValue<'a>)>` spine for atomic rows | **Spine allocates, payloads zero-copy** | Atomic validation (A1) materializes one small `Vec` of field tuples per row before appending into Arrow builders; all string/binary/ext payloads inside the `Vec` remain zero-copy borrows until copied once into the Arrow builder's contiguous value buffer. |

---

## 3. Type-Conflict & Schema Evolution Policy

### Chosen Policy Table

| Existing Type (`from`) | Incoming Value (`to` trigger) | Resulting Type | Lossless? | Fallback Text Form (matches DuckDB `CAST(... AS VARCHAR)`) |
|---|---|---|---|---|
| `NullOnly` (all-nil so far) | Any typed value `T` | `T` | Yes | N/A (deferred; all-nil batch emits `DataType::Null`, never alters existing column, defers new column creation until typed) |
| `Int64` (`BIGINT`) | `Float64` (`DOUBLE`) | `Float64` (`DOUBLE`) | **Only for `\|v\| <= 2^53`** (`9,007,199,254,740,992`) | N/A; both in-batch (`TypePromotion.lossless = false`) and cross-flush (`FlushReport.lossy_widened_rows`) explicitly detect and report rows exceeding `2^53` |
| `Float64` (`DOUBLE`) | `Int64` (`BIGINT`) | `Float64` (`DOUBLE`) | **Only for `\|v\| <= 2^53`** | N/A; in-batch flags `TypePromotion.lossless = false` if `\|v\| > 2^53` |
| `Int64` (`BIGINT`) | `UInt64` (`UBIGINT`) (or vice-versa) | `Utf8` (`VARCHAR`) | Yes (exact decimal text) | Decimal digits (`"-5"`, `"18446744073709551615"`) |
| `Int64` / `UInt64` | `Str`, `Bool`, `Bytes`, `Timestamp`, `NestedJson`, `Ext` | `Utf8` (`VARCHAR`) | Yes (text representation) | Decimal digits (`"42"`) |
| `Float64` (`DOUBLE`) | `Str`, `Bool`, `Bytes`, `Timestamp`, `NestedJson`, `Ext` | `Utf8` (`VARCHAR`) | Mostly (shortest round-trip float text) | DuckDB-aligned: `42.0` -> `"42.0"`, `1e21` -> `"1e+21"`, `nan`/`inf`/`-inf`/`-0.0` |
| `Boolean` (`BOOLEAN`) | Any non-Boolean | `Utf8` (`VARCHAR`) | Yes | `"true"` / `"false"` |
| `Binary` (`BLOB`) | Any non-Binary | `Utf8` (`VARCHAR`) | Yes (reversible via DuckDB blob escape) | DuckDB `Blob::ToString`: printable ASCII (`32..=126` except `\`, `'`, `"`) verbatim, else `\xHH` uppercase (e.g., `b"\xde\xad"` -> `\xDE\xAD`) |
| `TimestampMicros` (`TIMESTAMP`) | Incompatible (in-batch) | `Utf8` (`VARCHAR`) | Yes (to microsecond precision) | `"YYYY-MM-DD HH:MM:SS[.ffffff]"` UTC |
| `Utf8` (`VARCHAR`) | Any primitive | `Utf8` (`VARCHAR`) | Yes | Formatted with the same DuckDB-aligned rules above; raw strings stored unquoted |
| Any user-declared DuckDB type (`INTEGER`, `SMALLINT`, `TIMESTAMP`, `DATE`, `UUID`, `DECIMAL`, etc.) | Any incoming type | **Preserved (never altered)** | N/A | DuckDB attempts `CAST(col AS <user_type>)`; on failure, entire flush transaction rolls back atomically and caller keeps `&RecordBatch` |
| SQL `NULL` in any widening | Any | Remains SQL `NULL` | Yes | Never stringified to `"null"` |

### What happens to `i64` above `2^53` widened to `Float64`
IEEE-754 `f64` has a 53-bit significand, so integers with `|v| > 9_007_199_254_740_992` (`2^53`) cannot be represented exactly. Both `test_int64_above_2_pow_53_widening_precision_loss` (in-batch) and `test_b8_cross_flush_bigint_to_double_and_alter_cost` (cross-flush) verify that `9_007_199_254_740_993` (`2^53 + 1`) rounds to `9_007_199_254_740_992.0` (loss of `1`), and `2^53 + 3` rounds to `2^53 + 4`. Both paths detect and record this explicitly (`TypePromotion { lossless: false }` in-batch; `FlushReport::lossy_widened_rows` cross-flush via a pre-`ALTER` range count query).

### Alternatives Considered & Rejected
1. **Promote `Int64 + Float64` to `DECIMAL(38, s)` instead of `DOUBLE`:** Preserves large integers, but fixed scale `s` cannot represent arbitrary floating-point exponents (`1e21`, `1e-9`, `NaN`, `Inf`) and forces choosing a scale up front.
2. **Promote `Int64 + Float64` directly to `VARCHAR` whenever `|v| > 2^53`:** Avoids precision loss, but breaks numeric SQL aggregations (`SUM`, `AVG`, `<`) on metric columns. Keeping `DOUBLE` + explicit lossy telemetry matches analytics expectations; a production system could add a strict config knob to fall back to `VARCHAR` or refuse lossy casts.
3. **DuckDB `UNION(...)` column types:** Preserves distinct types per row without stringification, but Arrow/DuckDB `ArrowVTab` interop and downstream SQL ergonomics (every query needs `union_extract`) are poor for general analytics tables.
4. **Split typed sibling columns (`metric__i64`, `metric__f64`, `metric__str`):** Completely lossless and avoids `ALTER COLUMN TYPE` table rewrites, at the cost of column explosion and breaking `SELECT metric` queries without a view layer. Worth considering if cross-flush `ALTER COLUMN` rewrite pauses on 100M+ row tables become unacceptable.
5. **JSON-encode strings (`"\"hello\""`) in the `VARCHAR` fallback column:** Makes `"42"` vs `42` distinguishable, but makes normal string values awkward in SQL (`WHERE col = '"foo"'`). Unquoted `VARCHAR` is cleaner for SQL users, accepting that `"42"` and `42` coalesce once a column degrades to `VARCHAR`.
6. **Caveat on A3 float formatting parity:** Matching DuckDB's C++ `duckdb_fmt` output in Rust (`format_f64_duckdb`) gives exact parity on common floats (`42.0`, `42.75`, `1e21`, `nan`, `inf`), but relying on two independent formatters to stay byte-identical across every float edge case and future DuckDB releases is inherently fragile. True guarantee would require routing in-batch `VARCHAR` fallback formatting through DuckDB or storing JSON/canonical text via `ALTER ... USING`.

---

## 4. Deviations from the Prompt (and Why)

1. **16-byte frame header layout (`src/wire.rs`):** The prompt specified `[fixed 16-byte header (table_name_len, meta_len) | table_name | metadata_msgpack | row_msgpack_map]`. We filled the 16 bytes as: `magic: [u8; 4] = *b"TRB0"`, `version: u16 = 1`, `flags: u16 = 0`, `table_name_len: u32`, `meta_len: u32` (all little-endian).
2. **Added dependency `serde_json = "1"`:** Used solely to serialize nested MessagePack arrays/maps into JSON text (`BorrowedValue::NestedJson`) so nested producer payloads do not crash the compactor.
3. **Used `ArrowVTab` (`ArrowBatchRegistration`) instead of `Appender::append_record_batch`:** `duckdb::Appender::append_record_batch` requires the `RecordBatch` to have the exact same column count and positional order as the target DuckDB table, making it incompatible with `INSERT ... BY NAME` when later batches omit columns or reorder them. `duckdb 1.20001.0` provides the safe token-based `ArrowBatchRegistration::new(batch)` + `INSERT INTO "tbl" BY NAME SELECT ... FROM arrow(?)` table function (replacing older unsafe raw-pointer FFI APIs), which supports arbitrary subsets/reordering/casts AND measured faster than `Appender` in our 100k-row benchmark (`327 ms` vs `378 ms`).
4. **`arrow 60.2.0` trait import:** `duckdb 1.20001.0` re-exports `arrow 60.2.0`, where `.len()` on builders requires `use duckdb::arrow::array::ArrayBuilder;`.
5. **Atomic row validation by default (A1):** Added whole-row decode + case-folded duplicate key validation before mutating Arrow builders (instead of direct streaming into builders) so malformed/truncated rows never corrupt subsequent rows.
6. **ASCII case folding (A4) & deferred `DataType::Null` (A2):** Folded column keys to ASCII lowercase to match DuckDB's case-insensitive catalog, and emitted `DataType::Null` for all-nil columns so nil-only batches never demote or prematurely type DuckDB columns.
7. **Transactional `&RecordBatch` flush (B7):** Changed `flush_batch` to borrow `&RecordBatch` (so callers keep the batch on error) and wrapped DDL + `INSERT` in `BEGIN TRANSACTION` ... `COMMIT` / `ROLLBACK`.

---

## 5. Measured Results & Verbatim Test Output

All numbers below were measured on:  
**Linux x86_64 remote container (`6.18.65`), `Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 logical cores, `rustc 1.99.1`, `--release --locked`.**

### Summary Table (Default Parallel Threads vs `--test-threads=1`)

| Metric (Linux x86_64, Xeon 2.30 GHz, 4 cores) | Default threads | `--test-threads=1` |
|---|---|---|
| 10-field row-only named msgpack (min / mean / max) | `135 / 140.72 / 143 B` | `135 / 140.72 / 143 B` |
| 10-field row split: map hdr + keys / values | `1 B + 77 B (55.4%) / 62.72 B (44.6%)` | `1 B + 77 B (55.4%) / 62.72 B (44.6%)` |
| 10-field positional msgpack array (min / mean / max) | `58 / 63.72 / 66 B` (`+77 B`, `2.21×` self-desc.) | `58 / 63.72 / 66 B` (`+77 B`, `2.21×` self-desc.) |
| 10-field whole 16B-framed message (min / mean / max) | `175 / 183.41 / 187 B` | `175 / 183.41 / 187 B` |
| 100k rows `RecordBatch` RAM vs wire (row / frame) | `11.54 MB` vs `13.42 MB` / `17.49 MB` | `11.54 MB` vs `13.42 MB` / `17.49 MB` |
| 100k compaction-only, atomic (min / med / max rows/s) | `750,923 / 774,367 / 780,251` (`1,291.4 ns/r`) | `696,535 / 711,550 / 718,377` (`1,405.4 ns/r`) |
| 100k compaction-only, unchecked streaming (med rows/s) | `909,943` (`1,099.0 ns/r`; atomic `+17.5%`) | `816,503` (`1,224.7 ns/r`; atomic `+14.7%`) |
| 100k end-to-end on-disk `ArrowVTab` + `CHECKPOINT` (min / med / max) | `297,807 / 305,814 / 313,344 rows/s` | `297,387 / 300,638 / 307,063 rows/s` |
| 100k end-to-end fixed-schema `Appender` + `CHECKPOINT` (1 run) | `264,368 rows/s` (`378.3 ms`) | `267,236 rows/s` (`374.2 ms`) |
| Sparse ingest ratio `10,000 / 10` cols (wm-hot vs naive) | `1.02×` vs `838.89×` | `0.96×` vs `774.83×` |
| Sparse 10,000 cols × 5,001 rows `finish_batch` & batch RAM | `198.09 ms` (`40,161 ns/r` tot), `388.69 MB` | `229.35 ms` (`46,430 ns/r` tot), `388.69 MB` |
| Sparse 1,000 cols × 5,001 rows DuckDB flush + `CHECKPOINT` | `494.4 ms` (`38.98 MB` batch) | `492.4 ms` (`38.98 MB` batch) |
| 1,000,000-row on-disk `ALTER COLUMN` + `CHECKPOINT` (`BIGINT→DOUBLE` / `→VARCHAR`) | `89.7 ms` / `301.0 ms` | `71.5 ms` / `237.6 ms` |

### Verbatim Output — `cargo test --release --locked -- --nocapture` (default threads, Linux x86_64 4 cores)

```text
[A5] MessagePack ext -1 (ts32/ts64/ts96) -> DuckDB TIMESTAMP & unknown ext zero-copy OK: [(Some("2023-09-12 06:06:56"), None), (Some("2023-11-14 22:13:20.123456"), None), (Some("1969-12-31 00:00:00.5"), None), (None, Some("ext(42,\\xCA\\xFE\\xBA\\xBE)"))]
[A6] SMALLINT overflow error (expected): duckdb error: Conversion Error: Type INT64 with value 40000 can't be cast because the value is out of range for the destination type INT16 when casting from source column small
[A6] invalid TIMESTAMP cast error (expected): duckdb error: Conversion Error: invalid timestamp field format: "not-a-timestamp", expected format is (YYYY-MM-DD HH:MM[:SS[.US]][±HH[:MM[:SS]]| ZONE]) when casting from source column seen_at
[A6] user-provided table schema preserved and failed batches rolled back cleanly: [(1, "2026-01-01 00:00:00", 7), (2, "2026-01-02 03:04:05", 8), (3, "2023-09-12 06:06:56", 9)]
[B7] transactional DDL+DML rollback & batch retention verified (...); ALTER TABLE was rolled back, caller retained 2-row batch, subsequent flush succeeded.
[B8 part 1] cross-flush BIGINT->DOUBLE flagged lossy_widened_rows=[("val", 1)]; stored 9007199254740993 -> 9007199254740992
[B1] timeout flush verified: 17 rows committed after 80ms timeout with sender still open (ConsumerStats { rows_ingested: 17, rows_rejected: 0, threshold_flushes: 0, timeout_flushes: 1, final_flushes: 0 })
[sparse-union threshold=50000] 30,000 interleaved rows (376 producer switches, 1 flush(es)) -> DuckDB OK: col_a=20000, col_b=10000 (sum=144985000), col_c=10000 (sum=24997500), col_d=200 (sum=20100)
[A3] in-batch vs cross-flush VARCHAR parity verified: ("42.0", "\\xDE\\xAD", "hi\\x5Cx", "true", "1e+21", "2023-09-12 06:06:56")
[sparse-union threshold=7000] 30,000 interleaved rows (2770 producer switches, 5 flush(es)) -> DuckDB OK: col_a=20000, col_b=10000 (sum=144985000), col_c=10000 (sum=24997500), col_d=200 (sum=20100)
[i64>2^53] exact=9007199254740993 -> DOUBLE 9007199254740992 (loss=1), flagged lossless=false
[multi-flush] 4 flushes (3,500 rows) verified on disk: ADD COLUMN, omitted column -> NULL, cross-flush ALTER COLUMN, post-widening narrower inserts.
[B8 part 2 (linux/x86_64, CPU: Intel(R) Xeon(R) CPU @ 2.30GHz, logical cores: 4)] 1,000,000-row on-disk ALTER COLUMN + CHECKPOINT: BIGINT->DOUBLE = 89.7 ms | BIGINT->VARCHAR = 301.0 ms
[zero-copy] verified pointer bounds for BorrowedFrame, BorrowedRow (rmp-serde), scan_row_rmp (rmp), invalid-UTF-8 str fallback -> Bytes, invalid-UTF-8 key -> Utf8Error, and nested container -> allocating JSON String
[type-promotion] verified all 502 rows in DuckDB: metric=DOUBLE, another_col=VARCHAR

=== Throughput & Wire-Size Benchmark (linux/x86_64, CPU: Intel(R) Xeon(R) CPU @ 2.30GHz, logical cores: 4) ===
10-field row schema: event_id(i64), ts_us(i64), user_id(i64), event_type(str), region(str), path(str), status(i64), latency_ms(f64), ok(bool), bytes_out(i64)
Wire size (row-only named msgpack map):  min=135 B, mean=140.72 B, max=143 B
  row split (B6): map_hdr=1 B + key_names=77 B (55.4%) + values=62.72 B (44.6%)
Wire size (positional msgpack array):    min=58 B, mean=63.72 B, max=66 B (self-describing cost = +77.00 B/row, 2.21x)
Wire size (whole 16B-framed message):    min=175 B, mean=183.41 B, max=187 B
  compaction-only run 1/5: atomic=133.2 ms (750923 rows/s, 1331.7 ns/row) | unchecked-streaming=110.1 ms (907960 rows/s, 1101.4 ns/row)
  compaction-only run 2/5: atomic=128.4 ms (778947 rows/s, 1283.8 ns/row) | unchecked-streaming=109.9 ms (909943 rows/s, 1099.0 ns/row)
  compaction-only run 3/5: atomic=129.1 ms (774367 rows/s, 1291.4 ns/row) | unchecked-streaming=112.4 ms (889737 rows/s, 1123.9 ns/row)
  compaction-only run 4/5: atomic=129.7 ms (771143 rows/s, 1296.8 ns/row) | unchecked-streaming=109.0 ms (917782 rows/s, 1089.6 ns/row)
  compaction-only run 5/5: atomic=128.2 ms (780251 rows/s, 1281.6 ns/row) | unchecked-streaming=108.8 ms (918714 rows/s, 1088.5 ns/row)
Compaction-only summary (5 runs, single timer, includes frame parse + decode + Arrow build + finish_batch):
  atomic (default): min=750923, median=774367, max=780251 rows/s (median 1291.4 ns/row)
  unchecked-streaming (A1 baseline): median 909943 rows/s (1099.0 ns/row) -> atomic overhead = +192.4 ns/row (+17.5%)
Memory vs wire for 100,000 rows (B2): RecordBatch get_array_memory_size = 11.54 MB (12101632 B) | wire row-only = 13.42 MB (14072233 B) | wire whole-frame = 17.49 MB (18340777 B)
  end-to-end run 1/5 (atomic compact + ArrowVTab BY NAME + CHECKPOINT): 335.0 ms (298480 rows/s)
  end-to-end run 2/5 (atomic compact + ArrowVTab BY NAME + CHECKPOINT): 327.0 ms (305814 rows/s)
  end-to-end run 3/5 (atomic compact + ArrowVTab BY NAME + CHECKPOINT): 335.8 ms (297807 rows/s)
  end-to-end run 4/5 (atomic compact + ArrowVTab BY NAME + CHECKPOINT): 322.3 ms (310292 rows/s)
  end-to-end run 5/5 (atomic compact + ArrowVTab BY NAME + CHECKPOINT): 319.1 ms (313344 rows/s)
End-to-end summary (5 runs, on-disk DuckDB + CHECKPOINT): min=297807, median=305814, max=313344 rows/s
Comparison (fixed-schema Appender::append_record_batch + CHECKPOINT, 1 run): 378.3 ms (264368 rows/s)

=== O(present_fields) Sparse Column Scaling Benchmark (linux/x86_64, CPU: Intel(R) Xeon(R) CPU @ 2.30GHz, logical cores: 4) ===
present_fields=4, measured_rows=5000, reps=3 (median reported, after warm-up)
  cols |  wm-hot ns/r | wm-hot fin |   wm-hot tot |  wm-sprd ns/r |   sprd fin |   wm-sprd tot |   naive ns/r |    naive tot |  batch MB |  ddb flush
    10 |        531.0 |    0.08 ms |        547.8 |         641.0 |    0.01 ms |         643.5 |        669.7 |        672.0 |   0.52 MB |    45.7 ms
   100 |        548.2 |    0.95 ms |        737.3 |        1298.8 |    0.09 ms |        1317.7 |       2966.8 |       2985.6 |   4.01 MB |    99.1 ms
  1000 |        571.0 |    8.96 ms |       2363.0 |        5940.2 |    3.11 ms |        6562.4 |      30231.5 |      30491.2 |  38.98 MB |   494.4 ms
 10000 |        543.5 |  198.09 ms |      40161.2 |       39646.9 |  169.02 ms |       73451.0 |     561794.6 |     564284.2 | 388.69 MB |   skipped*
Ingest ratio (10,000 cols / 10 cols): watermark-hot = 1.02x (bound < 5.0x), naive = 838.89x (expected > 20.0x).

test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 16.94s
```

### Verbatim Output — `cargo test --release --locked -- --test-threads=1 --nocapture` (Linux x86_64 4 cores)

```text
[B8 part 2 (linux/x86_64, CPU: Intel(R) Xeon(R) CPU @ 2.30GHz, logical cores: 4)] 1,000,000-row on-disk ALTER COLUMN + CHECKPOINT: BIGINT->DOUBLE = 71.5 ms | BIGINT->VARCHAR = 237.6 ms

=== Throughput & Wire-Size Benchmark (linux/x86_64, CPU: Intel(R) Xeon(R) CPU @ 2.30GHz, logical cores: 4) ===
  compaction-only run 1/5: atomic=140.5 ms (711550 rows/s, 1405.4 ns/row) | unchecked-streaming=118.8 ms (841651 rows/s, 1188.1 ns/row)
  compaction-only run 2/5: atomic=142.9 ms (699717 rows/s, 1429.1 ns/row) | unchecked-streaming=123.7 ms (808158 rows/s, 1237.4 ns/row)
  compaction-only run 3/5: atomic=139.2 ms (718377 rows/s, 1392.0 ns/row) | unchecked-streaming=123.2 ms (811724 rows/s, 1231.9 ns/row)
  compaction-only run 4/5: atomic=143.6 ms (696535 rows/s, 1435.7 ns/row) | unchecked-streaming=122.5 ms (816503 rows/s, 1224.7 ns/row)
  compaction-only run 5/5: atomic=139.7 ms (715585 rows/s, 1397.5 ns/row) | unchecked-streaming=121.2 ms (825244 rows/s, 1211.8 ns/row)
Compaction-only summary (5 runs, single timer, includes frame parse + decode + Arrow build + finish_batch):
  atomic (default): min=696535, median=711550, max=718377 rows/s (median 1405.4 ns/row)
  unchecked-streaming (A1 baseline): median 816503 rows/s (1224.7 ns/row) -> atomic overhead = +180.6 ns/row (+14.7%)
  end-to-end run 1/5: 331.6 ms (301542 rows/s)
  end-to-end run 2/5: 332.6 ms (300638 rows/s)
  end-to-end run 3/5: 325.7 ms (307063 rows/s)
  end-to-end run 4/5: 332.7 ms (300613 rows/s)
  end-to-end run 5/5: 336.3 ms (297387 rows/s)
End-to-end summary (5 runs, on-disk DuckDB + CHECKPOINT): min=297387, median=300638, max=307063 rows/s
Comparison (fixed-schema Appender::append_record_batch + CHECKPOINT, 1 run): 374.2 ms (267236 rows/s)

=== O(present_fields) Sparse Column Scaling Benchmark (linux/x86_64, CPU: Intel(R) Xeon(R) CPU @ 2.30GHz, logical cores: 4) ===
  cols |  wm-hot ns/r | wm-hot fin |   wm-hot tot |  wm-sprd ns/r |   sprd fin |   wm-sprd tot |   naive ns/r |    naive tot |  batch MB |  ddb flush
    10 |        580.3 |    0.13 ms |        605.6 |         699.9 |    0.02 ms |         703.4 |        708.8 |        712.0 |   0.52 MB |    48.3 ms
   100 |        594.8 |    0.99 ms |        792.0 |        2040.0 |    0.16 ms |        2071.1 |       3015.9 |       3033.2 |   4.01 MB |    97.1 ms
  1000 |        572.8 |   14.69 ms |       3511.0 |        8103.7 |    4.68 ms |        9040.5 |      31785.0 |      32030.9 |  38.98 MB |   492.4 ms
 10000 |        559.4 |  229.35 ms |      46429.5 |       40449.9 |  165.55 ms |       73560.9 |     549214.8 |     551579.2 | 388.69 MB |   skipped*
Ingest ratio (10,000 cols / 10 cols): watermark-hot = 0.96x (bound < 5.0x), naive = 774.83x (expected > 20.0x).

test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 17.96s
```

---

## 6. What Could Not Be Tested / Open Limits

- **macOS arm64 round-1 numbers:** This remote container is Linux x86_64; Apple Silicon timings for the final 16-test suite will be observed when the manager reruns `cargo test --release --locked -- --nocapture`.
- **10,000-column DuckDB flush:** Skipped in `test_sparse_watermark_o_present_fields_scaling` to keep test runtime reasonable; 10, 100, and 1,000 columns are flushed and checkpointed to on-disk DuckDB.
- **Multi-table routing and bounded-channel backpressure:** Tested single-table multi-producer ingestion (`user_events`) and timeout flushing (`timeout_events`); multi-table demultiplexing across dozens of concurrent tables with memory budgets was out of scope for this spike.
- **Sub-microsecond timestamp precision:** MessagePack `timestamp64`/`timestamp96` support nanosecond precision, which we truncate to microseconds to match DuckDB's standard `TIMESTAMP` type (using `TIMESTAMP_NS` would preserve nanoseconds if required).
- **Non-ASCII column identifier case folding & SQL injection stress:** Case folding uses ASCII lowercase (`to_ascii_lowercase()`); SQL identifiers are double-quote escaped (`quote_ident`), though adversarial Unicode identifier edge cases were not fuzzed.
- **Crash recovery / power-loss durability:** `CHECKPOINT` durability was exercised normally; abrupt `SIGKILL` recovery was not tested.
- **Concurrent readers during `ALTER COLUMN TYPE`:** DuckDB single-process writer + concurrent reader contention during a 1M-row column rewrite was not measured.
