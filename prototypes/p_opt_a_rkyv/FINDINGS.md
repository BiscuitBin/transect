# Findings: Prototype r2 — Option A (`rkyv` Zero-Copy Row + Direct DuckDB Appender)

## Measurement Environments

1. **Remote Linux container (builder):**
   - **Host:** Remote Linux container (`devbox`, KVM virtualization)
   - **OS / Kernel:** Ubuntu 24.04, `Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64`
   - **CPU / RAM:** `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz`, 4 cores (1 thread/core), 15 GiB RAM
   - **Load average during final 5 runs at `5547b41`:** `0.39, 0.19, 0.71`
   - **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`, `clang++ 18.1.3` (via `ccache` for `libduckdb-sys`)
2. **Local macOS (manager's machine, from `REVIEW-1.md` and `REVIEW-2.md`):**
   - **Label:** *measured (local macOS 26.4, Apple M5 Pro, 18 cores)*
   - **Runs recorded:** 6 runs at `ab39cc9` (load average about `39`), 3 runs at `07c35de` (load average about `23`), and 5 runs at `f11c1b1` (load average about `4.5`); all 14 runs passed.
3. **Pinned crate versions (`Cargo.lock`):**
   - `rkyv = "0.8.18"` (default `bytecheck = "0.8.3"`)
   - `duckdb = "1.20001.0"` (`libduckdb-sys = "1.20001.0"`, `features = ["bundled"]`, DuckDB 2.0 C++ core)
   - `crossbeam-channel = "0.5.17"`
   - `tempfile = "3.27.0"`

> **Allocator visibility note (applies to every allocation number in this document):** `CountingAlloc` (`#[global_allocator]`) measures **Rust global allocator operations only**. Bundled DuckDB's C++ allocations (`malloc`/`new`, including copying every `VARCHAR` and `BLOB` into DuckDB's own `DataChunk` vector buffers) are invisible to Rust's `GlobalAlloc`.

---

## Hypothesis Verdicts

### Hypothesis 1 — **PARTLY** (Held for `rkyv` zero-copy read + `ValueRef` borrow path; **Failed** through `duckdb::Appender::append_row`)

> *By archiving a single row (`Envelope + Vec<DynamicValue>`) with `rkyv` into an aligned buffer, the consumer can borrow `&str`, `&[u8]`, and primitive fields directly out of the raw message buffer via `ArchivedValue` and pass them straight into `duckdb::Appender::append_row` with zero consumer-side heap allocations per row.*

**What held:**
- **In-process alignment & zero-copy queue transfer:** Sending `rkyv::util::AlignedVec` over `crossbeam_channel::bounded` preserves the exact buffer address (`sent_ptr == recv_ptr`, 16-byte aligned, satisfying `align_of::<ArchivedWireMessage>() == 8`). Every borrowed `&str` and `&[u8]` (including `routing_meta` and `ValueRef::Text` / `ValueRef::Blob` from `archived_value_to_ref`) points strictly inside `[recv_ptr, recv_ptr + recv_len]`. A deliberately `+1`-byte misaligned slice is rejected by `rkyv::access` (`unaligned pointer`).
- **Consumer read + borrow path (Rust `GlobalAlloc` only):**
  - Window A (`rx.recv` + `rkyv::access` + `SchemaPlan::row_iter` + `BorrowedField::to_sql`, 1,000 rows): **`0` alloc, `0` realloc, `0 B`** (identical on remote Linux x86_64 and local macOS M5 Pro).
  - Window B (`rkyv::access_unchecked` + `SchemaPlan::row_iter` + `BorrowedField::to_sql`, 1,000 rows): **`0` alloc, `0` realloc, `0 B`** (identical on remote Linux x86_64 and local macOS M5 Pro).
- **Raw `duckdb::ffi` C appender comparison (Window D, labelled deviation beside `append_row`, Rust `GlobalAlloc` only — C++ allocations invisible):**
  - Calling `ffi::duckdb_append_*` + `ffi::duckdb_appender_end_row` directly from the same borrowed `ValueRef`s across 1,000 rows performs **`0` Rust alloc, `0` Rust realloc, `0 B`, `0` Rust dealloc** (identical on remote Linux x86_64 and local macOS M5 Pro). Full SQL read-back verified all 1,016 rows (`row_id` `0..1015`), all 7 columns, and all 339 explicit `WireValue::Null` rows (`seq % 3 == 0`) landing as SQL `NULL`. This proves the per-row Rust heap allocations are in the `duckdb-rs` wrapper, not inherent to `rkyv` or DuckDB's C appender API.

**What failed (why the end-to-end verdict is `partly`):**
- **Windows C1 & C2 (`duckdb::Appender::append_row` via `appender_params_from_iter` and stack `[BorrowedField; 7]`, 1,000 7-column rows, Rust `GlobalAlloc` only — DuckDB C++ allocations invisible):**
  - **`3` alloc (`424 B`) + `1` realloc (`512 B` new requested size) = `4` Rust heap allocation ops/row**, `3` deallocs/row — pinned by assertions in `tests/zero_alloc_and_validation.rs`, and identical byte-for-byte on both remote Linux x86_64 and local macOS M5 Pro.
  - Root cause in `duckdb-1.20001.0/src/appender/mod.rs:149-199` (`append_parameter_row`): every `AppenderParams` impl collects (1) `Vec<BorrowedField>` (`7 * 8 B = 56 B`), (2) `Result<Vec<ToSqlOutput>>` (`size_of == 64 B`, starts cap 4 = `256 B`, grows via `realloc` to cap 8 = **`512 B` new requested size of the grown `Vec`**, not an extra `512 B` on top of the `256 B`, because `Result`'s `FromIterator` does not preserve the iterator lower bound), and (3) `Vec<Option<OwnedDuckValue>>` (`7 * 16 B = 112 B`). Initial `alloc_bytes` sum: `56 + 256 + 112 = 424 B`; `realloc_bytes` records the `512 B` new requested size.
  - Strings and blobs are still **not copied on the Rust side** (`ffi::duckdb_append_varchar_length` / `ffi::duckdb_append_blob` receive the borrowed `AlignedVec` pointers), though DuckDB's C++ side copies them into its chunk storage.
- **Window C3 (full `DuckDbConsumer::drain_validated`, N=100 vs N=1,000 on pre-filled channels, Rust `GlobalAlloc` only — DuckDB C++ allocations invisible):**
  - Pinned by exact whole-formula assertions at both `N = 100` and `N = 1,000`:
    - `alloc_calls == 3N + 3` (`303` at `N=100`, `3,003` at `N=1,000`)
    - `alloc_bytes == 424N + 20` (`42,420 B` at `N=100`, `424,020 B` at `N=1,000`)
    - `realloc_calls == N` (`100` at `N=100`, `1,000` at `N=1,000`)
    - `realloc_bytes == 512N` (`51,200 B` at `N=100`, `512,000 B` at `N=1,000`; new requested size of each grown `Vec`)
    - `dealloc_calls == 4N + 3` (`403` at `N=100`, `4,003` at `N=1,000`)
  - Exact decomposition: **once-per-drain** = `3` alloc (`20 B`), `3` dealloc (table C string, schema C string, and `DatabaseName::Main.to_string()`; catalog is `None`); **per-row** = `3` alloc (`424 B`) + `1` realloc (`512 B` new requested size) inside `append_row`, plus `4` dealloc (`3` `append_row` `Vec`s + `1` drop of the producer's `AlignedVec`). `rx.recv()`, `schema_id` lookup, `rkyv::access`, `RowFieldIter`, and `appender.flush()` contribute `0` Rust allocations.

**Structural validation vs. integrity (bytecheck sweeps on 232-byte message, identical on Linux x86_64 and macOS M5 Pro, `access_validated` only):**
- **Aligned truncations** (end `-8..-128 B` and front `+8..+128 B`, keeping root 8-byte aligned): all rejected for content/bounds (`subtree pointer overran range`), not alignment.
- **Single-field root mutations:** mutating `values.len` alone (`7 -> 10000`) and mutating `values.ptr` (`RelPtr`) alone (`-65536`) are each rejected individually (`subtree pointer overran range`).
- **Sweep 7a (every prefix `0..232`):** `232 / 232` rejected (`0` accepted) — pinned by assertions.
- **Sweep 7b (all `1,856` single-bit flips):** `490` rejected, **`1,366` accepted** (`782` changed a field value; `584` accepted, no field value changed — e.g., alignment padding and unused inline-string bytes); every field touched and compared with `0` crashes — pinned by assertions.
- **Sweep 7c (all `232` whole-byte flips `^= 0xFF`):** `111` rejected, **`121` accepted** (`48` changed a field value; `73` accepted, no field value changed); every field touched and compared with `0` crashes — pinned by assertions.
- **Takeaway:** `bytecheck` enforces memory safety and structural validity (preventing OOB pointers, invalid UTF-8, invalid enum tags), **not** data integrity; numeric, blob, and ASCII string mutations pass validation and require a checksum/MAC if integrity is needed.

---

### Hypothesis 2 — **HELD**

> *Schema additions (e.g., v1 rows have 5 fields, v2 rows append 2 new nullable fields) can be resolved on the consumer in O(1) per field using a `schema_id` table lookup that pads trailing `DuckDB Null` parameters during `append_row` without re-serializing older queued messages.*

- `SchemaRegistry::plan_for(schema_id)` performs O(1) dense slice indexing, and `SchemaPlan::row_iter` maps each table column in O(1) via `col_to_field[col_idx]` (`Some(field_idx)` -> `BorrowedField::Value`, `None` -> `BorrowedField::Null`).
- In `test_additive_schema_evolution_in_flight` (v1 = 5 columns, v2 = 7 columns, concurrent Producer 1 & Producer 2 on bounded channel capacity 32):
  - All 500 v1 `AlignedVec` buffers are serialized **before** any v2 message is created or sent.
  - Main thread seeds `[v1[0..10], v2[0], v1[10]]` directly into the channel before spawning producers (single concurrent barrier, no start-up deadlock risk), and `stats.first_v1_row_id_after_alter == Some(10010)` proves the pre-serialized sentinel v1 row queued behind `v2[0]` was appended *after* the `ALTER` without re-serialization.
  - `alter_episodes == 1`, `alter_statements == 2` (`v1_rows_before_alter = 10`, `v1_rows_after_alter = 490`, `v2_rows_appended = 500`).
  - Exact ordered `row_id` sequence (`10000..10499` then `20000..20499`) and every column value (`NULL` on v1 `extra_tag`/`extra_metric`, exact values on v2) verified via SQL read-back.
- **Controls (Review 1 Items 13 & 14; Review 2 Items 3 & 5 — all asserted):**
  - **Control 14a:** Unpadded 5-value row appended to the 7-column table is refused by DuckDB: `Call to EndRow before all columns have been appended to!`.
  - **Control 14b:** Keeping an old 2-column `Appender` open across `ALTER TABLE ADD COLUMN`: the `ALTER` succeeds, appending a 2-column row returns `Ok(())` and then fails on `flush()` (`Failed to append: table "stale_test" has 3 columns but 2 values were supplied`), while appending a 3-column row fails immediately (`Too many appends for chunk!`). Flushing, dropping, and reopening the `Appender` is mandatory.
  - **Control 13:** DuckDB 2.0 rejects multiple `ADD COLUMN` clauses in one statement: `Parser Error: Only one ALTER command per statement is supported`.
  - **Controls 3a–3d (transactional multi-column `ALTER TABLE` atomicity):**
    - `BEGIN TRANSACTION` -> `ADD COLUMN c1 VARCHAR` -> failing duplicate `ADD COLUMN id BIGINT` (`Catalog Error: Column with name "id" already exists!`) -> `ROLLBACK` restores the table to `[("id", "BIGINT")]` (`c1` is rolled back cleanly).
    - `BEGIN TRANSACTION` -> `ADD COLUMN c1 VARCHAR` -> `ADD COLUMN c2 DOUBLE` -> `COMMIT` leaves all 3 columns `[("id", "BIGINT"), ("c1", "VARCHAR"), ("c2", "DOUBLE")]` present.
    - Open `Appender` coexistence: `BEGIN TRANSACTION` and `ALTER TABLE ... ADD COLUMN` both return `Ok(())` on the same connection while an `Appender` is open (the consumer still flushes and drops the `Appender` before `BEGIN` so buffered rows are flushed and the reopened `Appender` picks up the evolved schema).
    - `evolve_table` in `src/consumer.rs` now wraps its `ALTER TABLE` statements in `BEGIN TRANSACTION` ... `COMMIT` with `ROLLBACK` on any statement error; Control 3d verifies end-to-end that when a 2nd `ADD COLUMN` fails (`NONEXISTENT_SQL_TYPE`), both the DuckDB table and `SchemaRegistry` remain cleanly at 5 columns.
- **Reordered & mid-message additive schema v3 (Review 1 Item 16; Review 2 Item 2b):** `test_reordered_and_mid_message_schema_v3` interleaved v1, v2, and a reordered v3 whose new `priority BIGINT` column sits at field index 1 (not last). All 60 rows landed across `alter_episodes = 2`, `alter_statements = 3`, with exact ordered `row_id`s and all 8 columns (including `is_active`, `event_ts`, and `payload` for v1, v2, and v3) verified on read-back.

---

## Side-by-Side Measurements: Remote Linux x86_64 vs. Local macOS M5 Pro

Because machine load shifts absolute timings by ~15%+, all timings are reported as **ranges** across runs. Note that `read_all_fields_black_box` reads only the **first and last byte** of each string/blob payload on both paths, so the large-corpus numbers measure validation cost relative to fixed field access rather than full-payload traversal cost.

| Metric (benchmark = *access plus reading every field*) | Remote Linux x86_64 devbox (`5547b41`, 5 runs, load `0.39`) | Measured (local macOS 26.4, Apple M5 Pro, 18 cores), `f11c1b1` (5 runs, load ~4.5) | Measured (local macOS 26.4, Apple M5 Pro, 18 cores), `07c35de` (3 runs, load ~23) | Measured (local macOS 26.4, Apple M5 Pro, 18 cores), `ab39cc9` (6 runs, load ~39) |
|---|---|---|---|---|
| Rust allocs/row, Windows A & B (read path, `GlobalAlloc` only) | `0` | `0` | `0` | `0` |
| Rust allocs/row, Windows C1 & C2 (`append_row`, `GlobalAlloc` only) | `3` alloc (`424 B`) + `1` realloc (`512 B` new size) | `3` alloc (`424 B`) + `1` realloc (`512 B` new size) | `3` alloc (`424 B`) + `1` realloc (`512 B` new size) | `3` alloc (`424 B`) + `1` realloc (`512 B` new size) |
| Rust allocs/row, Window C3 (`drain_validated`, `GlobalAlloc` only) | `3N+3` alloc (`424N+20 B`), `N` realloc (`512N B`), `4N+3` dealloc | identical | not in `07c35de` | not in `ab39cc9` |
| Rust allocs/row, Window D (raw `duckdb::ffi` C appender, `GlobalAlloc` only) | `0` | `0` | not in `07c35de` | not in `ab39cc9` |
| Small corpus (~243 B/row): `rkyv::access` + read all fields (median ns/row) | `73.99–79.86` | `35.05–35.95` | `41.01–42.86` | `45.69–53.28` |
| Small corpus (~243 B/row): `access_unchecked` + read all fields (median ns/row) | `25.98–28.94` | `11.16–11.77` | `13.62–14.55` | `15.91–17.71` |
| Small corpus: validation overhead (median delta / ratio) | `+47.13 to +51.33 ns/row` (`2.75x–2.93x`) | `+23.56 to +24.51 ns/row` (`3.04x–3.20x`) | `+27.01 to +29.24 ns/row` (`2.93x–3.15x`) | `+29.13 to +35.57 ns/row` (`2.76x–3.05x`) |
| Large corpus (1 KiB Str + 4 KiB Blob, ~5.3 KiB/row): `rkyv::access` + read all fields (median ns/row) | `146.23–161.58` | `142.71–200.24` | not in `07c35de` | not in `ab39cc9` |
| Large corpus (~5.3 KiB/row): `access_unchecked` + read all fields (median ns/row) | `75.00–88.24` | `26.33–32.89` | not in `07c35de` | not in `ab39cc9` |
| Large corpus: validation overhead (median delta / ratio) | `+65.14 to +76.26 ns/row` (`1.80x–1.98x`) | `+110.10 to +167.35 ns/row` (`4.38x–6.36x`) | not in `07c35de` | not in `ab39cc9` |
| 100k-row file-backed DuckDB `append_row` + `flush` (ns/row) | `1,033.0–1,069.2` (`935k–968k rows/s`) | `360.2–385.7` | `452.6–479.0` | `550.7–1,786.9` (5 of 6 `550.7–601.0`) |
| Small-row validation delta as % of end-to-end append + flush | `4.5%–4.9%` | `6.1%–6.8%` | `5.9%–6.3%` | `1.8%–6.5%` (`4.9%–6.5%` excl. outlier) |
| Evolution v1 rows before / after ALTER | `10 / 490` (sentinel `10010` queued behind `v2[0]`) | `10 / 490` (identical) | `33 / 467`, `41 / 459`, `33 / 467` | `25 / 475` (run 1) |

**Payload-size & platform scaling notes (Review 2 Items 7 & 8):**
- `bytecheck 0.8.3` uses the `simdutf8` crate for UTF-8 validation of the 1 KiB `ArchivedString` (nothing here measured which backend `simdutf8 0.1.5` selected; on x86_64 without `std` runtime detection or a `target-cpu` flag it selects its fallback), while the 4 KiB `ArchivedVec<u8>` blob only requires an O(1) bounds check because every byte is a valid `u8`.
- **Platform difference (cause not determined):** On the large corpus (~5.3 KiB/row, 53 MB working set), `access_unchecked` median is `26.33–32.89 ns/row` on local macOS M5 Pro vs. `75.00–88.24 ns/row` on the remote Linux Xeon devbox (and `92.94–118.78 ns/row` at `f11c1b1`), giving a validated/unchecked ratio of `4.38x–6.36x` on macOS M5 Pro vs. `1.80x–1.98x` on the Linux devbox. Because `read_all_fields_black_box` touches only the first and last byte of each payload, the cause of this platform difference (e.g. cache hierarchy / memory latency on a 53 MB corpus vs. `simdutf8` backend differences) was not determined.

---

## Review 1

Every numbered item from `REVIEW-1.md` and its disposition:

1. **Fixed (High — Windows C1 & C2 assertions):** Pinned exact per-row assertions for C1 and C2 in `tests/zero_alloc_and_validation.rs` (`alloc_calls == ALLOC_ROWS * 3`, `realloc_calls == ALLOC_ROWS`, `alloc_bytes == ALLOC_ROWS * 424`, `realloc_bytes == ALLOC_ROWS * 512`) and printed the explicit split verdict line.
2. **Fixed (Medium — Window C3 around `drain_validated`):** Added Window C3 running `DuckDbConsumer::drain_validated` on pre-filled channels at `N = 100` and `N = 1,000` (tightened to exact whole-formula assertions in Review 2 Item 1).
3. **Fixed (Wanted — Window D raw `duckdb::ffi` C appender):** Added Window D (labelled deviation beside `append_row`) opening a separate temp DB via `ffi::duckdb_open` + `duckdb_connect` + `duckdb_appender_create` because `duckdb::Connection` does not expose `ffi::duckdb_connection`. Measured `0` Rust allocations across 1,000 rows (Rust `GlobalAlloc` only; C++ allocations invisible), with full row-by-row SQL read-back added in Review 2 Item 2.
4. **Recorded:** Every allocation figure is explicitly labelled as Rust `GlobalAlloc` only (bundled DuckDB C++ allocations, including string/blob copies into chunks, are invisible).
5. **Recorded (Alignment boundaries):** Recorded plainly under *What Could Not Be Tested* that this proves in-process `AlignedVec` transfer only (no second process, SHM mapping, socket buffer, or arbitrary-offset framing; "trusted local SHM" was not built).
6. **Fixed (Medium — aligned truncations):** Added aligned end-truncations (`-8..-128 B`) and front-truncations (`+8..+128 B`), all refused for content/bounds (`subtree pointer overran range`).
7. **Fixed (Medium — exhaustive prefix, single-bit, and whole-byte sweeps):** Added sweeps 7a (`232/232` rejected), 7b (`490` rejected, `782` changed value, `584` accepted with no field value changed), and 7c (`111` rejected, `48` changed value, `73` accepted with no field value changed); every field touched and compared with `0` crashes, `access_unchecked` never called. Counts pinned in Review 2 Item 6.
8. **Settled at `07c35de`:** Named corruptions print `rancor::BoxedError` causes.
9. **Fixed (Low — individual root field mutations):** Mutated `values.len` alone and `values.ptr` alone; both individually rejected with `subtree pointer overran range`.
10. **Fixed (Low — alternating order, label, large-payload corpus):** Alternated validated/unchecked order over 10 measured runs, labelled *access plus reading every field*, and added the 10k-row large-payload corpus (1 KiB Str + 4 KiB Blob).
11. **Fixed (Medium — v1 serialized before ALTER and queued behind `v2[0]`):** All 500 v1 buffers pre-encoded before any v2 message; sentinel `10010` seated behind `v2[0]` before draining; asserted `stats.first_v1_row_id_after_alter == Some(10010)`.
12. **Fixed (Medium — exact ordered `row_id` sequence):** Asserted `actual_row_ids == (10000..10500).chain(20000..20500)` and every column value of every row.
13. **Fixed (Medium — episodes vs. statements & multi-`ADD COLUMN` probe):** Tracked and asserted both `alter_episodes = 1` and `alter_statements = 2`; asserted DuckDB 2.0 rejects single-statement multi-`ADD COLUMN` (`Parser Error: Only one ALTER command per statement is supported`).
14. **Fixed (Controls — unpadded row & stale appender across ALTER):** Control 14a asserts refusal of an unpadded 5-value row; Control 14b asserts stale-appender flush failure on 2-column append and immediate failure on 3-column append.
15. **Fixed (Low — deadline on Producer 1's wait):** Added `ALTER_WAIT_DEADLINE = 10s`.
16. **Fixed (Reordered & mid-message additive schema v3):** Added `test_reordered_and_mid_message_schema_v3` verifying all 60 rows and all 8 columns across v1, v2, and reordered v3 with mid-message `priority BIGINT`.
17. **Fixed (fully resolved in Review 2 Item 3):** Split `SchemaRegistry::plan_activation` / `commit_activation` (Review 1) and wrapped `evolve_table`'s `ALTER TABLE` statements in an explicit `BEGIN TRANSACTION` ... `COMMIT` with `ROLLBACK` on failure (Review 2 Item 3), making multi-column evolution atomic in both DuckDB and `SchemaRegistry` (verified end-to-end by Control 3d).
18. **Fixed (`SchemaRegistry::register_known_schema`):** Rejects conflicting definitions under an already-registered/active `schema_id` with `SchemaError::ConflictingRegistration`.
19. **Recorded as limitation:** Dense `Vec` indexed by `schema_id as usize` means registering a very large `schema_id` allocates a proportionally large table (incoming messages with unknown ids do only a bounds-checked `.get(...)` and cannot allocate).
20. **Recorded as limitation:** O(1) per field holds for compiled `SchemaPlan` lookup (`plan_for` + `row_iter`), not for one-time `plan_activation` (scans columns by name in `O(cols^2)`) or `commit_activation` (also walks every active plan to pad it, scaling with active schema count as well as column count).
21. **Recorded as limitation:** Envelope fields (`producer_id`, `timestamp_us`, `routing_meta`) are read in the benchmark and `schema_id` drives `SchemaRegistry`, while only `values` columns are written to DuckDB in this prototype consumer.
22. **Fixed:** File-and-line `unsafe` inventory split by purpose is listed below.

---

## Review 2

Every numbered item from `REVIEW-2.md` and its disposition:

1. **Fixed (Medium — Window C3 whole-formula assertions):** Replaced integer-divided slope checks in `tests/zero_alloc_and_validation.rs` with exact assertions on both `N = 100` and `N = 1,000` snapshots: `alloc_calls == 3N + 3`, `alloc_bytes == 424N + 20`, `realloc_calls == N`, `realloc_bytes == 512N`, `dealloc_calls == 4N + 3`.
2. **Fixed (Medium — full read-back in Window D and v3 test):**
   - Window D in `tests/zero_alloc_and_validation.rs` now reads back all 1,016 rows (`row_id` `0..1015`), compares all 7 columns against what was sent, and asserts all 339 rows with `seq % 3 == 0` (explicit `WireValue::Null`, not schema padding) read back as SQL `NULL` while the rest read back as `"non_null_note"`.
   - `test_reordered_and_mid_message_schema_v3` in `tests/schema_evolution.rs` now compares `is_active`, `event_ts`, and `payload` (all 8 columns) for v1 and v2 rows as well as v3 rows.
3. **Fixed (Medium — measured transactional multi-column `ALTER TABLE` and made `evolve_table` atomic):** Added Controls 3a–3d in `tests/schema_evolution.rs`. Measured in DuckDB 2.0:
   - Control 3a (rollback): `BEGIN`, valid `ADD COLUMN c1 VARCHAR`, failing duplicate `ADD COLUMN id BIGINT`, `ROLLBACK` -> `PRAGMA table_info` returns `[("id", "BIGINT")]` (`c1` is undone cleanly).
   - Control 3b (commit): `BEGIN`, two `ADD COLUMN`s, `COMMIT` -> all 3 columns present.
   - Control 3c (coexistence): `BEGIN` and `ALTER TABLE` both return `Ok(())` while an `Appender` is open on the same connection (the consumer still flushes and drops the `Appender` before `BEGIN` so buffered rows flush and the reopened `Appender` picks up the new schema).
   - Wrapped `evolve_table`'s `ALTER TABLE` loop in `src/consumer.rs` inside `BEGIN TRANSACTION` ... `COMMIT` with `ROLLBACK` on any statement error; Control 3d verifies end-to-end that a failing 2nd `ADD COLUMN` leaves both DuckDB and `SchemaRegistry` at 5 columns. Corrected the two inaccurate passages in `FINDINGS.md` (the earlier partial migration was due to autocommitted statements, not DuckDB lacking transactional DDL).
4. **Fixed (Low — start-up barrier deadlock risk):** In `tests/schema_evolution.rs`, `[v1[0..10], v2[0], v1[10]]` are now seeded directly from the main thread before spawning producers, leaving a single 2-party `concurrent_barrier` whose `.wait()` is the very first line of each producer thread (nothing fallible runs before it).
5. **Fixed (Low — assert Controls 14b and 13):** Added explicit assertions in `tests/schema_evolution.rs` verifying Control 14b's stale-appender flush error (`"has 3 columns but 2 values were supplied"`), 3-column append error (`"Too many appends for chunk"`), and Control 13's parser refusal (`"Parser Error: Only one ALTER command per statement is supported"`).
6. **Fixed (Low — pin sweep counts):** Added explicit assertions in `tests/zero_alloc_and_validation.rs` for all three sweeps: prefix (`232/232` rejected, `0` accepted), single-bit flips (`490` rejected, `782` changed value, `584` no field value changed), and whole-byte flips (`111` rejected, `48` changed value, `73` no field value changed).
7. **Fixed (FINDINGS.md wording & precision corrections):**
   - Replaced "SIMD-accelerated" / "SIMD UTF-8 scaling" with "uses the `simdutf8` crate" (noting `simdutf8 0.1.5` backend selection on x86_64 was not measured) and stated that the benchmark touches only the first and last byte of each payload on both paths.
   - Replaced "unchanged padding" / "hit padding" with "accepted, no field value changed" (in both `tests/zero_alloc_and_validation.rs` and `FINDINGS.md`) and replaced "read completely" with "every field touched and compared".
   - Corrected the 3 once-per-drain allocations (`20 B`) attribution to table C string, schema C string, and `DatabaseName::Main.to_string()` (catalog is `None`).
   - Noted `commit_activation` also walks every active plan to pad it.
   - Clarified `512 B` `realloc_bytes` is the new requested size of the grown `Vec`, not an extra `512 B` on top of `256 B`.
8. **Fixed (Side-by-side table & platform difference):** Added the manager's 5 runs at `f11c1b1` (*local macOS 26.4, Apple M5 Pro, 18 cores, load ~4.5*) to the side-by-side table and recorded the large-corpus unchecked difference (`26.33–32.89 ns/row` on macOS M5 Pro, ratio `4.38x–6.36x`, vs. `75.00–88.24 ns/row` on the Linux Xeon devbox at `5547b41`, ratio `1.80x–1.98x`) as a platform difference whose cause was not determined.

---

## Five-Run Spread (`cargo test --release --locked -- --nocapture`, Linux x86_64 devbox at `5547b41`, load `0.39, 0.19, 0.71`)

All 5 runs passed (`3 passed; 0 failed` across the two integration test binaries).

| Run | Small `access` med (ns/row) | Small `unchecked` med (ns/row) | Small delta / ratio | Large `access` med (ns/row) | Large `unchecked` med (ns/row) | Large delta / ratio | 100k DuckDB e2e (ns/row) | Small delta % of e2e |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 73.99 | 26.86 | +47.13 (2.75x) | 161.58 | 88.24 | +73.33 (1.83x) | 1,042.4 | 4.52% |
| 2 | 77.88 | 26.55 | +51.33 (2.93x) | 147.69 | 81.08 | +66.61 (1.82x) | 1,046.0 | 4.91% |
| 3 | 79.86 | 28.94 | +50.92 (2.76x) | 154.07 | 77.80 | +76.26 (1.98x) | 1,069.2 | 4.76% |
| 4 | 75.21 | 25.98 | +49.23 (2.89x) | 146.23 | 75.00 | +71.23 (1.95x) | 1,059.5 | 4.65% |
| 5 | 76.93 | 26.73 | +50.20 (2.88x) | 146.90 | 81.76 | +65.14 (1.80x) | 1,033.0 | 4.86% |
| **Range** | **73.99–79.86** | **25.98–28.94** | **+47.13 to +51.33 (2.75x–2.93x)** | **146.23–161.58** | **75.00–88.24** | **+65.14 to +76.26 (1.80x–1.98x)** | **1,033.0–1,069.2** | **4.5%–4.9%** |

Allocation counts, sweep counts, and evolution counts were identical across all 5 runs and asserted by the test suite.

### Quoted Full Output (Run 1 of 5, final code commit `5547b41`, Linux x86_64 devbox)

```text
$ PATH="/usr/lib/ccache:$PATH" CC=clang CXX=clang++ cargo test --release --locked -- --nocapture
    Finished `release` profile [optimized] target(s) in 0.07s
     Running unittests src/lib.rs (target/release/deps/p_opt_a_rkyv-4b8eae1c915dd76c)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/schema_evolution.rs (target/release/deps/schema_evolution-352fd149d7ed5206)

running 2 tests
=== Additive Schema Evolution Stats ===
  total rows_appended          = 1000
  alter_episodes               = 1
  alter_statements             = 2
  v1_rows_before_alter         = 10
  v1_rows_after_alter          = 490
  first_v1_row_id_after_alter  = Some(10010) (sentinel pre-serialized & queued behind v2[0]: 10010)
  v2_rows_appended             = 500
  evolved DuckDB columns       = [("row_id", "BIGINT"), ("is_active", "BOOLEAN"), ("event_ts", "TIMESTAMP"), ("label", "VARCHAR"), ("payload", "BLOB"), ("extra_tag", "VARCHAR"), ("extra_metric", "DOUBLE")]
  SQL verification: total=1000, v1_with_nulls=500, v2_with_values=500
  exact row_id sequence + row-by-row values verified: 10000..10499 (500 v1) + 20000..20499 (500 v2)
  Control 14a (unpadded 5-value row on 7-col table) refused: Call to EndRow before all columns have been appended to!
=== Item 16: Reordered & Mid-Message New Column (schema_id=3) ===
  rows=60, alter_episodes=2, alter_statements=3, v1_before=5, v1_after=15, v2=20, v3=20
  verified all 60 rows (all 8 columns) across v1, v2, and reordered v3 with mid-message `priority` column
  Control 14b (old Appender kept across ALTER): ALTER succeeded; append(2 cols)=Ok(()), flush refused: Failed to append: table "stale_test" has 3 columns but 2 values were supplied
  Control 14b (old Appender kept across ALTER): append(3 cols to stale 2-col appender) refused: Too many appends for chunk!
  Control 13 (single-statement multi-ADD COLUMN in DuckDB 2.0) refused: Parser Error: Only one ALTER command per statement is supported
test test_reordered_and_mid_message_schema_v3 ... ok
  Control 3a (tx ALTER rollback): second ALTER failed with `Catalog Error: Column with name "id" already exists!`; columns after ROLLBACK = [("id", "BIGINT")]
  Control 3b (tx ALTER commit): columns after COMMIT = [("id", "BIGINT"), ("c1", "VARCHAR"), ("c2", "DOUBLE")]
  Control 3c (open Appender + BEGIN/ALTER on same connection): BEGIN=Ok(()), ALTER=Ok(()) (consumer still flushes & drops Appender before BEGIN so buffered rows flush and reopened Appender sees evolved columns)
  Control 3d (consumer transactional rollback on 2nd ADD COLUMN failure): refused with `duckdb error: Catalog Error: Type with name NONEXISTENT_SQL_TYPE does not exist!
Did you mean "time_ns"?

LINE 1: ALTER TABLE events ADD COLUMN bad_col NONEXISTENT_SQL_TYPE
                                              ^^^^^^^^^^^^^^^^^^^^`; DuckDB table and SchemaRegistry both remain at 5 columns
  negative schema checks passed: schema error: unknown schema_id 99; schema error: schema_id 1 expects 5 values, got 4; schema_id 1 is already registered with a different definition
test test_additive_schema_evolution_in_flight ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s

     Running tests/zero_alloc_and_validation.rs (target/release/deps/zero_alloc_and_validation-507ad75eb342ed96)

running 1 test
=== 1. CountingAlloc Positive & Negative Controls (Rust GlobalAlloc only) ===
  negative control (no heap alloc): AllocSnapshot { alloc_calls: 0, alloc_bytes: 0, realloc_calls: 0, realloc_bytes: 0, dealloc_calls: 0 }
  positive control (Box<[u8; 256]>): AllocSnapshot { alloc_calls: 1, alloc_bytes: 256, realloc_calls: 0, realloc_bytes: 0, dealloc_calls: 0 }

=== 2. Alignment & Zero-Copy Pointer Provenance Across Queue ===
  align_of::<ArchivedWireMessage>() = 8, sent_ptr = 0x7f741c0018e0, recv_ptr = 0x7f741c0018e0, len = 232
  verified: all borrowed &str and &[u8] (and ValueRef::Text/Blob) pointers lie within [0x7f741c0018e0, 0x7f741c0019c8]
  misaligned slice (ptr=0x7f741c0019f1, mod 8 = 1) rejected: unaligned pointer: ptr 0x00007f741c001ab9 unaligned for alignment 8

=== 3. Corruption, Aligned Truncations & Exhaustive Sweeps (No access_unchecked) ===
  empty slice rejected: subtree pointer overran range: ptr 0x0000000000000001 size 32 in range 0x0000000000000001..0x0000000000000001
  1-byte slice rejected: subtree pointer overran range: ptr 0x00007f741c0018e0 size 32 in range 0x00007f741c0018e0..0x00007f741c0018e1
  half-truncated slice (len/2) rejected: unaligned pointer: ptr 0x00007f741c001934 unaligned for alignment 8
  len-1 truncated slice rejected: unaligned pointer: ptr 0x00007f741c0019a7 unaligned for alignment 8
  aligned end-truncation (-8 B) rejected: subtree pointer overran range: ptr 0x00007f7446af89da size 6463376 in range 0x00007f741c0018e0..0x00007f741c0019a0
  aligned end-truncation (-16 B) rejected: subtree pointer overran range: ptr 0x00007f741c0019af size 16 in range 0x00007f741c0018e0..0x00007f741c001998
  aligned end-truncation (-24 B) rejected: subtree pointer overran range: ptr 0x00007f741c0019a0 size 0 in range 0x00007f741c0018e0..0x00007f741c001990
  aligned end-truncation (-32 B) rejected: subtree pointer overran range: ptr 0x00007f741c001998 size 0 in range 0x00007f741c0018e0..0x00007f741c001988
  aligned end-truncation (-64 B) rejected: subtree pointer overran range: ptr 0x00007f741c00197c size 2352 in range 0x00007f741c0018e0..0x00007f741c001968
  aligned end-truncation (-128 B) rejected: subtree pointer overran range: ptr 0x00007f741c00193a size 0 in range 0x00007f741c0018e0..0x00007f741c001928
  aligned front-truncation (+8 B) rejected: subtree pointer overran range: ptr 0x00007f741c0018e0 size 16 in range 0x00007f741c0018e8..0x00007f741c0018fc
  aligned front-truncation (+16 B) rejected: subtree pointer overran range: ptr 0x00007f741c0018e0 size 16 in range 0x00007f741c0018f0..0x00007f741c0018fc
  aligned front-truncation (+24 B) rejected: subtree pointer overran range: ptr 0x00007f741c0018e0 size 16 in range 0x00007f741c0018f8..0x00007f741c0018fc
  aligned front-truncation (+32 B) rejected: subtree pointer overran range: ptr 0x00007f741c0018fc size 32 in range 0x00007f741c001900..0x00007f741c0019a8
  aligned front-truncation (+64 B) rejected: subtree pointer overran range: ptr 0x00007f741c0018fc size 32 in range 0x00007f741c001920..0x00007f741c0019a8
  aligned front-truncation (+128 B) rejected: subtree pointer overran range: ptr 0x00007f741c0018fc size 32 in range 0x00007f741c001960..0x00007f741c0019a8
  invalid UTF-8 inside ArchivedString rejected: invalid UTF-8
  root values.len mutated alone (7 -> 10000) rejected: subtree pointer overran range: ptr 0x00007f741c001b48 size 160000 in range 0x00007f741c001b2c..0x00007f741c001bb8
  root values.ptr (RelPtr) mutated alone (-65536) rejected: subtree pointer overran range: ptr 0x00007f741bff1c58 size 112 in range 0x00007f741c001c3c..0x00007f741c001cc8
  corrupted ArchivedWireValue enum discriminant rejected: invalid discriminant '254' for enum 'ArchivedWireValue'
  sweep 7a (every prefix 0..232): total=232, rejected=232, accepted=0, accepted_with_changed_value=0
  sweep 7b (single-bit flips): total=1856, rejected=490, accepted=1366 (changed_value=782, no_field_value_changed=584)
  sweep 7c (whole-byte flips ^= 0xFF): total=232, rejected=111, accepted=121 (changed_value=48, no_field_value_changed=73)

=== 4. Measured Consumer-Side Rust Heap Allocations Per Row ===
  (NOTE: Rust GlobalAlloc only; bundled DuckDB C++ malloc/new, including its copy of strings/blobs into DataChunks, is NOT visible to Rust GlobalAlloc.)
  Window A (rx.recv + rkyv::access + SchemaPlan::row_iter + BorrowedField::to_sql, 1000 rows, Rust GlobalAlloc only): alloc_calls=0, alloc_bytes=0, realloc_calls=0, dealloc_calls=0
  Window B (rkyv::access_unchecked + SchemaPlan::row_iter + BorrowedField::to_sql, 1000 rows, Rust GlobalAlloc only): alloc_calls=0, alloc_bytes=0, realloc_calls=0, dealloc_calls=0
  type sizes for Window C accounting: size_of::<BorrowedField>()=8, size_of::<ToSqlOutput>()=64
  Window C1 (rkyv::access -> duckdb::Appender::append_row(appender_params_from_iter), 1000 rows, Rust GlobalAlloc only):
    alloc_calls=3000 (3.00/row), realloc_calls=1000 (1.00/row), alloc_bytes=424000 (424.0 B/row), realloc_bytes=512000 (512.0 B/row), dealloc_calls=3000
  Window C2 (comparison: rkyv::access -> duckdb::Appender::append_row([BorrowedField; 7]), 1000 rows, Rust GlobalAlloc only):
    alloc_calls=3000 (3.00/row), realloc_calls=1000 (1.00/row), alloc_bytes=424000 (424.0 B/row), realloc_bytes=512000 (512.0 B/row), dealloc_calls=3000
  HYPOTHESIS 1 VERDICT: FALSE as stated through duckdb::Appender::append_row (3 alloc + 1 realloc Rust ops/row); HELD for the rkyv zero-copy read + ValueRef borrow path only (0 Rust allocs/row).
  Window C3 (full DuckDbConsumer::drain_validated incl. appender open, rx.recv, schema_id lookup, append_row, AlignedVec drop, flush; Rust GlobalAlloc only):
    N=100:  alloc_calls=303, realloc_calls=100, alloc_bytes=42420, realloc_bytes=51200, dealloc_calls=403
    N=1000: alloc_calls=3003, realloc_calls=1000, alloc_bytes=424020, realloc_bytes=512000, dealloc_calls=4003
    decomposed: once-per-drain = 3 alloc (20 B), 3 dealloc; per-row = 3 alloc + 1 realloc, 4 dealloc (3 append_row Vecs + 1 producer AlignedVec drop)
  Window D (DEVIATION — raw duckdb::ffi C appender bypassing duckdb-rs wrapper, 1000 rows, Rust GlobalAlloc only — C++ allocations invisible):
    alloc_calls=0, realloc_calls=0, alloc_bytes=0, realloc_bytes=0, dealloc_calls=0
    Window D read-back verified: all 1016 rows (row_id 0..1015), all 7 columns exact, 339 explicit WireValue::Null rows read back as SQL NULL

=== 5. Benchmark: Access Plus Reading Every Field (Alternating Order) ===
  [small (~243 B/row)] corpus: 100000 distinct AlignedVec messages, total=24266656 B (avg 242.7 B/row), alternating order
  [small (~243 B/row)] rkyv::access + read all fields (10 runs x 100000 rows): min=72.92, median=73.99, mean=74.55, max=77.76, stddev=1.62 ns/row
    per-run ns/row: ["73.90", "74.32", "73.38", "72.92", "77.62", "73.48", "74.23", "73.82", "77.76", "74.07"]
  [small (~243 B/row)] rkyv::access_unchecked + read all fields (10 runs x 100000 rows): min=25.97, median=26.86, mean=26.83, max=27.91, stddev=0.66 ns/row
    per-run ns/row: ["27.38", "27.91", "26.04", "27.38", "27.51", "25.97", "26.18", "26.21", "26.86", "26.85"]
  [small (~243 B/row)] validation overhead (median delta): +47.13 ns/row (2.75x)
  [large (1 KiB Str + 4 KiB Blob, ~5.3 KiB/row)] corpus: 10000 distinct AlignedVec messages, total=53200000 B (avg 5320.0 B/row), alternating order
  [large (1 KiB Str + 4 KiB Blob, ~5.3 KiB/row)] rkyv::access + read all fields (10 runs x 10000 rows): min=154.66, median=161.58, mean=172.91, max=247.74, stddev=26.63 ns/row
    per-run ns/row: ["247.74", "183.39", "158.52", "175.86", "155.72", "156.96", "164.64", "154.66", "173.39", "158.26"]
  [large (1 KiB Str + 4 KiB Blob, ~5.3 KiB/row)] rkyv::access_unchecked + read all fields (10 runs x 10000 rows): min=68.31, median=88.24, mean=85.39, max=96.73, stddev=8.24 ns/row
    per-run ns/row: ["90.48", "96.73", "92.10", "90.24", "77.43", "86.25", "77.11", "84.31", "90.92", "68.31"]
  [large (1 KiB Str + 4 KiB Blob, ~5.3 KiB/row)] validation overhead (median delta): +73.33 ns/row (1.83x)

=== 6. Context: 100,000-Row End-to-End DuckDB Appender Throughput ===
  100,000 rows (rkyv::access + DuckDB Appender::append_row + flush, file-backed): 104.24 ms (1042.4 ns/row, 959306 rows/sec)
test test_zero_allocation_archived_read_and_validation ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.69s

   Doc-tests p_opt_a_rkyv

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

---

## Exact Inventory of `unsafe` Usage (at commit `5547b41`)

### A. Required by the prompt's design (trusted `rkyv::access_unchecked` path)

- `src/wire.rs:55,57` — `pub unsafe fn access_trusted` calling `unsafe { rkyv::access_unchecked::<ArchivedWireMessage>(bytes) }`.
- `src/consumer.rs:139,149,163` — `pub unsafe fn drain_with_mode` dispatching `AccessMode::TrustedUnchecked` to `unsafe { access_trusted(&buf) }`, plus `drain_validated` calling `drain_with_mode` with `AccessMode::Validated` (which never enters the unchecked branch).
- `tests/zero_alloc_and_validation.rs:400,880` — two `unsafe { access_trusted(...) }` call sites (benchmark loop and Window B), both exclusively over valid `AlignedVec` buffers produced by `encode_message`.

> Note: A production consumer using validated `rkyv::access` alone needs **zero** `unsafe` on the `rkyv` read path.

### B. Required only by Window D's raw C FFI comparison (Review 1 Item 3 deviation)

- `tests/zero_alloc_and_validation.rs:340,343` — `unsafe fn raw_ffi_append_value` dispatching `ValueRef` directly to `duckdb::ffi::duckdb_append_*`.
- `tests/zero_alloc_and_validation.rs:1087,1115,1132,1146` — raw `duckdb::ffi` lifecycle calls (`duckdb_open`, `duckdb_connect`, `duckdb_query`, `duckdb_appender_create`, warmup/measured `raw_ffi_append_value` + `duckdb_appender_end_row`, `duckdb_appender_flush`, `duckdb_appender_destroy`, `duckdb_disconnect`, `duckdb_close`).

### C. Required only by the test's counting global allocator

- `tests/zero_alloc_and_validation.rs:98,99,101,109,111,119,121,129,134` — `unsafe impl GlobalAlloc for CountingAlloc` delegating `alloc`, `alloc_zeroed`, `realloc`, and `dealloc` to `std::alloc::System`.

### D. Zero `unsafe`

- `src/schema.rs`: **0 `unsafe` blocks.**
- `tests/schema_evolution.rs`: **0 `unsafe` blocks.**

---

## Deviations & Recorded Assumptions

1. **v1 schema column count ("5 fields" vs. "4 columns"):** Chose **5 columns** for v1 (`row_id BIGINT`, `is_active BOOLEAN`, `event_ts TIMESTAMP`, `label VARCHAR`, `payload BLOB`) and **7 columns** for v2 (`+ extra_tag VARCHAR, extra_metric DOUBLE`) so all 7 `WireValue` variants are exercised end-to-end into DuckDB and verified on read-back.
2. **`rkyv::rancor::Error` vs. `rkyv::rancor::BoxedError` in `--release`:** Hot paths use `rkyv::rancor::Error` as requested; named corruption/misalignment tests additionally call `rkyv::access::<ArchivedWireMessage, rkyv::rancor::BoxedError>` to print human-readable `bytecheck` failure diagnostics in release mode.
3. **Window D (raw `duckdb::ffi` C appender):** Added beside (not replacing) `Appender::append_row` per Review 1 Item 3 to isolate whether per-row Rust allocations were inherent or introduced by `duckdb-rs`. Opened a separate DB via `ffi::duckdb_open` because `duckdb::Connection` does not expose its raw `ffi::duckdb_connection`.
4. **Separate integration test binaries:** `tests/zero_alloc_and_validation.rs` is its own single-test binary with `#[global_allocator]` so concurrent producer threads from `tests/schema_evolution.rs` cannot perturb the counter.
5. **Compiler used on remote Linux devbox:** Compiled bundled DuckDB 2.0 (`libduckdb-sys 1.20001.0`, 305 unity `.cpp` files) using `CC=clang CXX=clang++` behind `/usr/lib/ccache` because default `g++ 13.3.0 -O3` exceeded the remote VM's 10-minute command timeout. `Cargo.toml` and `Cargo.lock` require no special environment variables.

---

## What Could Not Be Tested

- **Bundled DuckDB C++ internal allocations:** Rust's `#[global_allocator]` cannot observe `malloc`/`new` inside `libduckdb-sys` (including DuckDB's internal copy of every appended string and blob into its `DataChunk` vector buffers).
- **Cross-process shared memory / socket framing ("trusted local SHM"):** Only in-process cross-thread transfer of `rkyv::util::AlignedVec` over `crossbeam-channel` was tested. This shows nothing about a second process, a `mmap`/POSIX shared-memory ring buffer, a socket receive buffer, or a framed stream whose payload starts at an arbitrary offset (in all of which the receiver must place payload bytes at an 8-byte-aligned address itself).
- **Root cause of the large-corpus unchecked platform gap:** Local macOS M5 Pro measured `26.33–32.89 ns/row` vs. `75.00–88.24 ns/row` on the remote Linux Xeon devbox on the 53 MB large-payload corpus; profiling the hardware/backend cause was outside the scope of this prototype.
