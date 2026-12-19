# Findings: Prototype r2 — Option A (`rkyv` Zero-Copy Row + Direct DuckDB Appender)

## Measurement Environments

1. **Remote Linux container (builder):**
   - **Host:** Remote Linux container (`devbox`, KVM virtualization)
   - **OS / Kernel:** Ubuntu 24.04, `Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64`
   - **CPU / RAM:** `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz`, 4 cores (1 thread/core), 15 GiB RAM
   - **Load average during 5 runs at `f11c1b1`:** `0.21, 0.47, 2.00`
   - **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`, `clang++ 18.1.3` (via `ccache` for `libduckdb-sys`)
2. **Local macOS (manager's machine, from `REVIEW-1.md`):**
   - **Label:** *measured (local macOS 26.4, Apple M5 Pro, 18 cores)*
   - **Runs recorded:** 6 runs at `ab39cc9` (load average about `39`) and 3 runs at `07c35de` (load average about `23`, shared machine); all 9 runs passed.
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
  - Calling `ffi::duckdb_append_*` + `ffi::duckdb_appender_end_row` directly from the same borrowed `ValueRef`s across 1,000 rows performs **`0` Rust alloc, `0` Rust realloc, `0 B`, `0` Rust dealloc** (measured on remote Linux x86_64). This proves the per-row Rust heap allocations are in the `duckdb-rs` wrapper, not inherent to `rkyv` or DuckDB's C appender API.

**What failed (why the end-to-end verdict is `partly`):**
- **Windows C1 & C2 (`duckdb::Appender::append_row` via `appender_params_from_iter` and stack `[BorrowedField; 7]`, 1,000 7-column rows, Rust `GlobalAlloc` only — DuckDB C++ allocations invisible):**
  - **`3` alloc (`424 B`) + `1` realloc (`512 B`) = `4` Rust heap allocation ops/row**, `3` deallocs/row — pinned by assertions in `tests/zero_alloc_and_validation.rs`, and identical byte-for-byte on both remote Linux x86_64 and local macOS M5 Pro.
  - Root cause in `duckdb-1.20001.0/src/appender/mod.rs:149-199` (`append_parameter_row`): every `AppenderParams` impl collects (1) `Vec<BorrowedField>` (`7 * 8 B = 56 B`), (2) `Result<Vec<ToSqlOutput>>` (`size_of == 64 B`, starts cap 4 = `256 B`, grows via `realloc` to cap 8 = `512 B` because `Result`'s `FromIterator` does not preserve the iterator lower bound), and (3) `Vec<Option<OwnedDuckValue>>` (`7 * 16 B = 112 B`). `56 + 256 + 112 = 424 B` alloc + `512 B` realloc.
  - Strings and blobs are still **not copied on the Rust side** (`ffi::duckdb_append_varchar_length` / `ffi::duckdb_append_blob` receive the borrowed `AlignedVec` pointers), though DuckDB's C++ side copies them into its chunk storage.
- **Window C3 (full `DuckDbConsumer::drain_validated`, N=100 vs N=1,000 on pre-filled channels, Rust `GlobalAlloc` only — DuckDB C++ allocations invisible):**
  - `N = 100`: `303` alloc (`42,420 B`), `100` realloc (`51,200 B`), `403` dealloc.
  - `N = 1,000`: `3,003` alloc (`424,020 B`), `1,000` realloc (`512,000 B`), `4,003` dealloc.
  - Exact decomposition: **once-per-drain** = `3` alloc (`20 B`), `3` dealloc (C string conversion for table/schema/catalog when opening the `Appender`); **per-row** = `3` alloc (`424 B`) + `1` realloc (`512 B`) inside `append_row`, plus `4` dealloc (`3` `append_row` `Vec`s + `1` drop of the producer's `AlignedVec`). `rx.recv()`, `schema_id` lookup, `rkyv::access`, `RowFieldIter`, and `appender.flush()` contribute `0` Rust allocations.

**Structural validation vs. integrity (bytecheck sweeps on 232-byte message, Linux x86_64, `access_validated` only):**
- **Aligned truncations** (end `-8..-128 B` and front `+8..+128 B`, keeping root 8-byte aligned): all rejected for content/bounds (`subtree pointer overran range`), not alignment.
- **Single-field root mutations:** mutating `values.len` alone (`7 -> 10000`) and mutating `values.ptr` (`RelPtr`) alone (`-65536`) are each rejected individually (`subtree pointer overran range`).
- **Sweep 7a (every prefix `0..232`):** `232 / 232` rejected (`0` accepted).
- **Sweep 7b (all `1,856` single-bit flips):** `490` rejected, **`1,366` accepted** (`782` silently changed a field value, `584` hit unused alignment padding); `0` crashes.
- **Sweep 7c (all `232` whole-byte flips `^= 0xFF`):** `111` rejected, **`121` accepted** (`48` silently changed a field value, `73` hit unused alignment padding); `0` crashes.
- **Takeaway:** `bytecheck` enforces memory safety and structural validity (preventing OOB pointers, invalid UTF-8, invalid enum tags), **not** data integrity; numeric, blob, and ASCII string mutations pass validation and require a checksum/MAC if integrity is needed.

---

### Hypothesis 2 — **HELD**

> *Schema additions (e.g., v1 rows have 5 fields, v2 rows append 2 new nullable fields) can be resolved on the consumer in O(1) per field using a `schema_id` table lookup that pads trailing `DuckDB Null` parameters during `append_row` without re-serializing older queued messages.*

- `SchemaRegistry::plan_for(schema_id)` performs O(1) dense slice indexing, and `SchemaPlan::row_iter` maps each table column in O(1) via `col_to_field[col_idx]` (`Some(field_idx)` -> `BorrowedField::Value`, `None` -> `BorrowedField::Null`).
- In `test_additive_schema_evolution_in_flight` (v1 = 5 columns, v2 = 7 columns, concurrent Producer 1 & Producer 2 on bounded channel capacity 32):
  - All 500 v1 `AlignedVec` buffers are serialized **before** Producer 2 creates or sends any v2 message.
  - Sentinel v1 row `10010` is enqueued directly behind `v2[0]` (`row_id = 20000`) **before** the consumer starts draining, and `stats.first_v1_row_id_after_alter == Some(10010)` proves it was appended *after* the `ALTER` without re-serialization.
  - `alter_episodes == 1`, `alter_statements == 2` (`v1_rows_before_alter = 10`, `v1_rows_after_alter = 490`, `v2_rows_appended = 500`).
  - Exact ordered `row_id` sequence (`10000..10499` then `20000..20499`) and every column value (`NULL` on v1 `extra_tag`/`extra_metric`, exact values on v2) verified via SQL read-back.
- **Controls (Items 13 & 14):**
  - Unpadded 5-value row appended to the 7-column table is refused by DuckDB: `Call to EndRow before all columns have been appended to!`.
  - Keeping an old 2-column `Appender` open across `ALTER TABLE ADD COLUMN`: the `ALTER` succeeds, appending a 2-column row returns `Ok(())` and then fails on `flush()` (`Failed to append: table "stale_test" has 3 columns but 2 values were supplied`), while appending a 3-column row fails immediately (`Too many appends for chunk!`). Flushing, dropping, and reopening the `Appender` is mandatory.
  - DuckDB 2.0 rejects multiple `ADD COLUMN` clauses in one statement: `Parser Error: Only one ALTER command per statement is supported`.
- **Reordered & mid-message additive schema v3 (Item 16):** `test_reordered_and_mid_message_schema_v3` interleaved v1, v2, and a reordered v3 whose new `priority BIGINT` column sits at field index 1 (not last). All 60 rows landed across `alter_episodes = 2`, `alter_statements = 3`, with exact ordered `row_id`s, `NULL` `priority` on v1/v2 rows, and exact values on v3 rows.

---

## Side-by-Side Measurements: Remote Linux x86_64 vs. Local macOS M5 Pro

Because machine load shifts absolute timings by ~15%+, all timings are reported as **ranges** across runs.

| Metric (benchmark = *access plus reading every field*) | Remote Linux x86_64 devbox (`f11c1b1`, 5 runs, load `0.21–0.47`) | Measured (local macOS 26.4, Apple M5 Pro, 18 cores), `ab39cc9` (6 runs, load ~39) | Measured (local macOS 26.4, Apple M5 Pro, 18 cores), `07c35de` (3 runs, load ~23) |
|---|---|---|---|
| Rust allocs/row, Windows A & B (read path, `GlobalAlloc` only) | `0` | `0` | `0` (A includes `rx.recv`) |
| Rust allocs/row, Windows C1 & C2 (`append_row`, `GlobalAlloc` only) | `3` alloc (`424 B`) + `1` realloc (`512 B`) | `3` alloc (`424 B`) + `1` realloc (`512 B`) | `3` alloc (`424 B`) + `1` realloc (`512 B`) |
| Rust allocs/row, Window C3 (`drain_validated`, `GlobalAlloc` only) | once: `3` alloc (`20 B`), `3` dealloc; per-row: `3` alloc + `1` realloc, `4` dealloc | not in `ab39cc9` | not in `07c35de` |
| Rust allocs/row, Window D (raw `duckdb::ffi` C appender, `GlobalAlloc` only) | `0` | not in `ab39cc9` | not in `07c35de` |
| Small corpus (~243 B/row): `rkyv::access` + read all fields (median ns/row) | `70.86–75.96` | `45.69–53.28` | `41.01–42.86` |
| Small corpus (~243 B/row): `access_unchecked` + read all fields (median ns/row) | `27.78–32.62` | `15.91–17.71` | `13.62–14.55` |
| Small corpus: validation overhead (median delta / ratio) | `+41.46 to +43.87 ns/row` (`2.31x–2.56x`) | `+29.13 to +35.57 ns/row` (`2.76x–3.05x`) | `+27.01 to +29.24 ns/row` (`2.93x–3.15x`) |
| Large corpus (1 KiB Str + 4 KiB Blob, ~5.3 KiB/row): `rkyv::access` + read all fields (median ns/row) | `170.67–221.08` | not in `ab39cc9` | not in `07c35de` |
| Large corpus (~5.3 KiB/row): `access_unchecked` + read all fields (median ns/row) | `92.94–118.78` | not in `ab39cc9` | not in `07c35de` |
| Large corpus: validation overhead (median delta / ratio) | `+77.72 to +102.30 ns/row` (`1.79x–1.86x`) | not in `ab39cc9` | not in `07c35de` |
| 100k-row file-backed DuckDB `append_row` + `flush` (ns/row) | `1,102.6–1,263.5` (`791k–907k rows/s`) | `550.7–1,786.9` (5 of 6 runs `550.7–601.0`) | `452.6–479.0` |
| Small-row validation delta as % of end-to-end append + flush | `3.4%–3.9%` | `1.8%–6.5%` (`4.9%–6.5%` excl. 1,786.9 outlier) | `5.9%–6.3%` |
| Evolution v1 rows before / after ALTER | `10 / 490` (deterministic sentinel `10010` queued behind `v2[0]`) | `25 / 475` (run 1) | `33 / 467`, `41 / 459`, `33 / 467` |

**Payload-size scaling note (Item 10):** Growing row payload ~22x (from ~243 B to 5,320 B by adding a 1 KiB UTF-8 string and a 4 KiB blob) increased `bytecheck` validation delta by only ~`+36 to +59 ns/row` (from `41.5–43.9 ns/row` to `77.7–102.3 ns/row`) on this x86_64 Xeon. `rkyv` validates the 1 KiB UTF-8 string with `simdutf8` (SIMD-accelerated) while the 4 KiB `ArchivedVec<u8>` blob only requires an O(1) bounds check because every byte is a valid `u8`.

---

## Review 1

Every numbered item from `REVIEW-1.md` and its disposition:

1. **Fixed (High — Windows C1 & C2 assertions):** Pinned exact per-row assertions for C1 and C2 in `tests/zero_alloc_and_validation.rs` (`alloc_calls == ALLOC_ROWS * 3`, `realloc_calls == ALLOC_ROWS`, `alloc_bytes == ALLOC_ROWS * 424`, `realloc_bytes == ALLOC_ROWS * 512`, matching Linux and macOS byte-for-byte) and printed the explicit verdict line stating Hypothesis 1 as stated through `Appender::append_row` is FALSE and HELD for the read path only. Verdict in `FINDINGS.md` remains `partly` with that split.
2. **Fixed (Medium — Window C3 around `drain_validated`):** Added Window C3 in `tests/zero_alloc_and_validation.rs` running `DuckDbConsumer::drain_validated` on pre-filled channels (producers joined, senders dropped) at `N = 100` and `N = 1,000`. Decomposed once-per-drain (`3` alloc / `20 B`, `3` dealloc from `conn.appender` CString setup) vs. per-row (`3` alloc / `424 B` + `1` realloc / `512 B` from `append_row`, plus `4` dealloc = 3 `append_row` `Vec`s + 1 drop of producer `AlignedVec`).
3. **Fixed (Wanted — Window D raw `duckdb::ffi` C appender):** Added Window D in `tests/zero_alloc_and_validation.rs` (explicitly labelled as a deviation beside `append_row`). Because `duckdb 1.20001.0`'s `Connection` does not expose its raw `ffi::duckdb_connection` handle (only `Connection::open_from_raw(duckdb_database)`), Window D opens a separate temporary database via `ffi::duckdb_open` + `ffi::duckdb_connect` + `ffi::duckdb_appender_create` and calls `ffi::duckdb_append_*` + `ffi::duckdb_appender_end_row` directly from the same borrowed `ValueRef`s. Measured Rust allocations: **`0` alloc, `0` realloc, `0 B`, `0` dealloc** across 1,000 rows (Rust `GlobalAlloc` only; C++ allocations invisible), with SQL read-back verifying all 1,016 rows committed. Requires 6 `unsafe` blocks/fns (`raw_ffi_append_value` + open/warmup/append/cleanup calls; listed in the `unsafe` inventory below).
4. **Recorded:** Every allocation figure in both test output and `FINDINGS.md` is explicitly labelled as Rust `GlobalAlloc` only, noting that bundled DuckDB's C++ allocations (including copying strings and blobs into its chunks) are invisible.
5. **Recorded (Alignment boundaries):** No change to the alignment test. Recorded plainly under *What Could Not Be Tested* that this proves in-process cross-thread `AlignedVec` transfer only — nothing about a second process, shared-memory mapping, socket receive buffer, or arbitrary-offset framing (where the receiver must place payload bytes at an 8-byte-aligned address itself), and that "trusted local SHM" was not built.
6. **Fixed (Medium — aligned truncations):** Added aligned end-truncations (`-8, -16, -24, -32, -64, -128 B`) and aligned front-truncations (`+8, +16, +24, +32, +64, +128 B`) in `tests/zero_alloc_and_validation.rs`, asserting 8-byte alignment of the slice/root and verifying all are refused for content/bounds (`subtree pointer overran range`).
7. **Fixed (Medium — exhaustive prefix, single-bit, and whole-byte sweeps):** Added sweeps 7a (232 prefixes: `232` rejected, `0` accepted), 7b (1,856 single-bit flips: `490` rejected, `1,366` accepted — `782` changed a value, `584` hit padding), and 7c (232 whole-byte flips `^= 0xFF`: `111` rejected, `121` accepted — `48` changed a value, `73` hit padding). Every accepted buffer was read completely and compared semantically against the original with `0` crashes; `access_unchecked` was never called on any mutated buffer.
8. **Settled at `07c35de`:** Named corruptions print their `rancor::BoxedError` cause; nothing further needed.
9. **Fixed (Low — individual root field mutations):** Located `ArchivedWireMessage.values` dynamically (`8` bytes: `4 B RelPtr + 4 B ArchivedUsize`, verified `len == 7`) and mutated `values.len` alone (`7 -> 10000`) and `values.ptr` alone (`-65536`). Both are individually rejected with `subtree pointer overran range`.
10. **Fixed (Low — alternating order, label, large-payload corpus):** Alternated validated-first and unchecked-first across 10 measured runs, relabelled figures as *access plus reading every field*, and added a 10,000-row large-payload corpus (1 KiB UTF-8 string + 4 KiB blob = 5,320 B/row) showing SIMD UTF-8 scaling (+36 to +59 ns/row extra validation delta for +5 KiB payload).
11. **Fixed (Medium — v1 serialized before ALTER and queued behind `v2[0]`):** `tests/schema_evolution.rs` now encodes all 500 v1 `AlignedVec` buffers before Producer 2 creates or sends any v2 message, seats `[v1[0..10], v2[0], v1[10]]` in the bounded FIFO channel before the consumer starts draining, and asserts `stats.first_v1_row_id_after_alter == Some(10010)`.
12. **Fixed (Medium — exact ordered `row_id` sequence):** Asserts `actual_row_ids == (10000..10500).chain(20000..20500)` (and similarly across v1/v2/v3 in `test_reordered_and_mid_message_schema_v3`) in addition to verifying every column value of every row.
13. **Fixed (Medium — episodes vs. statements & DuckDB multi-`ADD COLUMN` probe):** `ConsumerStats` now tracks and tests assert both `alter_episodes` (`1`) and `alter_statements` (`2`). Probed DuckDB 2.0 with `ALTER TABLE multi_add_probe ADD COLUMN a VARCHAR, ADD COLUMN b DOUBLE`: DuckDB rejects it with `Parser Error: Only one ALTER command per statement is supported`.
14. **Fixed (Controls — unpadded row & stale appender across ALTER):** Control 14a appends an unpadded 5-value row to the evolved 7-column table and asserts refusal (`Call to EndRow before all columns have been appended to!`). Control 14b keeps an old 2-column `Appender` open across `ALTER TABLE ADD COLUMN`: the `ALTER` succeeds, appending a 2-column row fails on `flush()` (`table "stale_test" has 3 columns but 2 values were supplied`), and appending a 3-column row fails immediately (`Too many appends for chunk!`).
15. **Fixed (Low — deadline on Producer 1's wait):** Added `ALTER_WAIT_DEADLINE = 10s` in `tests/schema_evolution.rs` so a lost `alter_completed` signal fails with a clear timeout panic instead of hanging.
16. **Fixed (Reordered & mid-message additive schema v3):** Added `test_reordered_and_mid_message_schema_v3` in `tests/schema_evolution.rs` with `schema_id = 3` reordering all columns and inserting new `priority BIGINT` at index 1 (not last), interleaved with v1 and v2 rows. Passed with `alter_episodes = 2`, `alter_statements = 3`, and exact read-back of all 60 rows.
17. **Fixed (partly — DDL before registry commit; multi-column partial migration recorded as limitation):** Split `SchemaRegistry::plan_activation` (read-only) and `SchemaRegistry::commit_activation` so `evolve_table` flushes and runs `ALTER TABLE` before mutating `SchemaRegistry`. A failed flush or failed first `ALTER` leaves `SchemaRegistry` untouched. Limitation retained: because DuckDB 2.0 rejects multi-column `ALTER TABLE` (Item 13), a failure on the 2nd `ADD COLUMN` statement still leaves DuckDB with column 1 already added while `SchemaRegistry` has not committed the new schema.
18. **Fixed (`SchemaRegistry::register_known_schema`):** Now returns `Result<(), SchemaError>` and rejects registering a different `SchemaDef` under an already-registered/active `schema_id` with `SchemaError::ConflictingRegistration { schema_id }` (identical re-registration is idempotent). Tested in `tests/schema_evolution.rs`.
19. **Recorded as limitation:** `SchemaRegistry` uses dense `Vec` indexing by `schema_id as usize` for O(1) unhashed lookup. An incoming message with an unknown `schema_id` performs only a bounds-checked `.get(...)` and cannot allocate, but calling `register_known_schema` with a very large `schema_id` (e.g. `u32::MAX`) would allocate a proportionally large vector.
20. **Recorded as limitation:** O(1) per field holds for compiled `SchemaPlan` lookup (`plan_for` + `row_iter`) on the hot path, not for one-time `plan_activation` / `commit_activation`, which scans columns by name in `O(cols^2)` once per newly encountered schema.
21. **Recorded as limitation:** The envelope fields (`producer_id`, `timestamp_us`, `routing_meta`) are read in the benchmark and `schema_id` drives `SchemaRegistry`, but only `values` columns are written to DuckDB in this prototype consumer.
22. **Fixed:** Full file-and-line `unsafe` inventory split by purpose is listed in the section below.

---

## Five-Run Spread (`cargo test --release --locked -- --nocapture`, Linux x86_64 devbox at `f11c1b1`, load `0.21–0.47`)

All 5 runs passed (`3 passed; 0 failed` across the two integration test binaries).

| Run | Small `access` med (ns/row) | Small `unchecked` med (ns/row) | Small delta / ratio | Large `access` med (ns/row) | Large `unchecked` med (ns/row) | Large delta / ratio | 100k DuckDB e2e (ns/row) | Small delta % of e2e |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 75.96 | 32.09 | +43.87 (2.37x) | 170.67 | 92.94 | +77.72 (1.84x) | 1,131.6 | 3.88% |
| 2 | 73.13 | 31.67 | +41.46 (2.31x) | 188.02 | 103.04 | +84.99 (1.82x) | 1,206.2 | 3.44% |
| 3 | 75.38 | 32.62 | +42.76 (2.31x) | 221.08 | 118.78 | +102.30 (1.86x) | 1,102.6 | 3.88% |
| 4 | 70.86 | 27.78 | +43.08 (2.55x) | 193.05 | 108.13 | +84.93 (1.79x) | 1,235.7 | 3.49% |
| 5 | 71.30 | 27.90 | +43.40 (2.56x) | 179.80 | 100.46 | +79.33 (1.79x) | 1,263.5 | 3.43% |
| **Range** | **70.86–75.96** | **27.78–32.62** | **+41.46 to +43.87 (2.31x–2.56x)** | **170.67–221.08** | **92.94–118.78** | **+77.72 to +102.30 (1.79x–1.86x)** | **1,102.6–1,263.5** | **3.4%–3.9%** |

Allocation counts (`Window A = 0`, `Window B = 0`, `Window C1 = C2 = 3 alloc 424 B + 1 realloc 512 B`, `Window C3 once = 3 alloc 20 B / per-row = 3 alloc + 1 realloc + 4 dealloc`, `Window D = 0`), corruption sweep counts (`232/232`, `490/1856`, `111/232`), and evolution counts (`v1_before = 10`, `v1_after = 490`, `first_v1_row_id_after_alter = Some(10010)`, `alter_episodes = 1`, `alter_statements = 2`) were identical across all 5 runs.

### Quoted Full Output (Run 1 of 5, Linux x86_64 devbox at `f11c1b1`)

```text
$ PATH="/usr/lib/ccache:$PATH" CC=clang CXX=clang++ cargo test --release --locked -- --nocapture
    Finished `release` profile [optimized] target(s) in 0.08s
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
=== Item 16: Reordered & Mid-Message New Column (schema_id=3) ===
  rows=60, alter_episodes=2, alter_statements=3, v1_before=5, v1_after=15, v2=20, v3=20
  exact row_id sequence + row-by-row values verified: 10000..10499 (500 v1) + 20000..20499 (500 v2)
  Control 14a (unpadded 5-value row on 7-col table) refused: Call to EndRow before all columns have been appended to!
  verified all 60 rows across v1, v2, and reordered v3 with mid-message `priority` column
  Control 14b (old Appender kept across ALTER): ALTER succeeded; append(2 cols)=Ok(()), flush=Some(Err(DuckDBFailure(Error { code: Unknown, extended_code: 1 }, Some("Failed to append: table \"stale_test\" has 3 columns but 2 values were supplied"))))
  Control 14b (old Appender kept across ALTER): append(3 cols to stale 2-col appender)=Err(DuckDBFailure(Error { code: Unknown, extended_code: 1 }, Some("Too many appends for chunk!")))
test test_reordered_and_mid_message_schema_v3 ... ok
  Control 13 (single-statement multi-ADD COLUMN in DuckDB 2.0): Err(DuckDBFailure(Error { code: Unknown, extended_code: 1 }, Some("Parser Error: Only one ALTER command per statement is supported")))
  negative schema checks passed: schema error: unknown schema_id 99; schema error: schema_id 1 expects 5 values, got 4; schema_id 1 is already registered with a different definition
test test_additive_schema_evolution_in_flight ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s

     Running tests/zero_alloc_and_validation.rs (target/release/deps/zero_alloc_and_validation-507ad75eb342ed96)

running 1 test
=== 1. CountingAlloc Positive & Negative Controls (Rust GlobalAlloc only) ===
  negative control (no heap alloc): AllocSnapshot { alloc_calls: 0, alloc_bytes: 0, realloc_calls: 0, realloc_bytes: 0, dealloc_calls: 0 }
  positive control (Box<[u8; 256]>): AllocSnapshot { alloc_calls: 1, alloc_bytes: 256, realloc_calls: 0, realloc_bytes: 0, dealloc_calls: 0 }

=== 2. Alignment & Zero-Copy Pointer Provenance Across Queue ===
  align_of::<ArchivedWireMessage>() = 8, sent_ptr = 0x7f1a440018e0, recv_ptr = 0x7f1a440018e0, len = 232
  verified: all borrowed &str and &[u8] (and ValueRef::Text/Blob) pointers lie within [0x7f1a440018e0, 0x7f1a440019c8]
  misaligned slice (ptr=0x7f1a440019f1, mod 8 = 1) rejected: unaligned pointer: ptr 0x00007f1a44001ab9 unaligned for alignment 8

=== 3. Corruption, Aligned Truncations & Exhaustive Sweeps (No access_unchecked) ===
  empty slice rejected: subtree pointer overran range: ptr 0x0000000000000001 size 32 in range 0x0000000000000001..0x0000000000000001
  1-byte slice rejected: subtree pointer overran range: ptr 0x00007f1a440018e0 size 32 in range 0x00007f1a440018e0..0x00007f1a440018e1
  half-truncated slice (len/2) rejected: unaligned pointer: ptr 0x00007f1a44001934 unaligned for alignment 8
  len-1 truncated slice rejected: unaligned pointer: ptr 0x00007f1a440019a7 unaligned for alignment 8
  aligned end-truncation (-8 B) rejected: subtree pointer overran range: ptr 0x00007f1a6eaf89da size 6463376 in range 0x00007f1a440018e0..0x00007f1a440019a0
  aligned end-truncation (-16 B) rejected: subtree pointer overran range: ptr 0x00007f1a440019af size 16 in range 0x00007f1a440018e0..0x00007f1a44001998
  aligned end-truncation (-24 B) rejected: subtree pointer overran range: ptr 0x00007f1a440019a0 size 0 in range 0x00007f1a440018e0..0x00007f1a44001990
  aligned end-truncation (-32 B) rejected: subtree pointer overran range: ptr 0x00007f1a44001998 size 0 in range 0x00007f1a440018e0..0x00007f1a44001988
  aligned end-truncation (-64 B) rejected: subtree pointer overran range: ptr 0x00007f1a4400197c size 2352 in range 0x00007f1a440018e0..0x00007f1a44001968
  aligned end-truncation (-128 B) rejected: subtree pointer overran range: ptr 0x00007f1a4400193a size 0 in range 0x00007f1a440018e0..0x00007f1a44001928
  aligned front-truncation (+8 B) rejected: subtree pointer overran range: ptr 0x00007f1a440018e0 size 16 in range 0x00007f1a440018e8..0x00007f1a440018fc
  aligned front-truncation (+16 B) rejected: subtree pointer overran range: ptr 0x00007f1a440018e0 size 16 in range 0x00007f1a440018f0..0x00007f1a440018fc
  aligned front-truncation (+24 B) rejected: subtree pointer overran range: ptr 0x00007f1a440018e0 size 16 in range 0x00007f1a440018f8..0x00007f1a440018fc
  aligned front-truncation (+32 B) rejected: subtree pointer overran range: ptr 0x00007f1a440018fc size 32 in range 0x00007f1a44001900..0x00007f1a440019a8
  aligned front-truncation (+64 B) rejected: subtree pointer overran range: ptr 0x00007f1a440018fc size 32 in range 0x00007f1a44001920..0x00007f1a440019a8
  aligned front-truncation (+128 B) rejected: subtree pointer overran range: ptr 0x00007f1a440018fc size 32 in range 0x00007f1a44001960..0x00007f1a440019a8
  invalid UTF-8 inside ArchivedString rejected: invalid UTF-8
  root values.len mutated alone (7 -> 10000) rejected: subtree pointer overran range: ptr 0x00007f1a44001b48 size 160000 in range 0x00007f1a44001b2c..0x00007f1a44001bb8
  root values.ptr (RelPtr) mutated alone (-65536) rejected: subtree pointer overran range: ptr 0x00007f1a43ff1c58 size 112 in range 0x00007f1a44001c3c..0x00007f1a44001cc8
  corrupted ArchivedWireValue enum discriminant rejected: invalid discriminant '254' for enum 'ArchivedWireValue'
  sweep 7a (every prefix 0..232): total=232, rejected=232, accepted=0, accepted_with_changed_value=0
  sweep 7b (single-bit flips): total=1856, rejected=490, accepted=1366 (changed_value=782, unchanged_padding=584)
  sweep 7c (whole-byte flips ^= 0xFF): total=232, rejected=111, accepted=121 (changed_value=48, unchanged_padding=73)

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

=== 5. Benchmark: Access Plus Reading Every Field (Alternating Order) ===
  [small (~243 B/row)] corpus: 100000 distinct AlignedVec messages, total=24266656 B (avg 242.7 B/row), alternating order
  [small (~243 B/row)] rkyv::access + read all fields (10 runs x 100000 rows): min=69.64, median=75.96, mean=79.48, max=118.67, stddev=13.60 ns/row
    per-run ns/row: ["79.85", "76.36", "75.56", "118.67", "80.14", "72.60", "79.98", "70.40", "71.61", "69.64"]
  [small (~243 B/row)] rkyv::access_unchecked + read all fields (10 runs x 100000 rows): min=23.48, median=32.09, mean=32.58, max=46.75, stddev=6.58 ns/row
    per-run ns/row: ["46.75", "35.70", "34.87", "28.07", "39.04", "32.45", "31.74", "25.00", "28.75", "23.48"]
  [small (~243 B/row)] validation overhead (median delta): +43.87 ns/row (2.37x)
  [large (1 KiB Str + 4 KiB Blob, ~5.3 KiB/row)] corpus: 10000 distinct AlignedVec messages, total=53200000 B (avg 5320.0 B/row), alternating order
  [large (1 KiB Str + 4 KiB Blob, ~5.3 KiB/row)] rkyv::access + read all fields (10 runs x 10000 rows): min=154.40, median=170.67, mean=204.37, max=361.11, stddev=66.08 ns/row
    per-run ns/row: ["361.11", "282.07", "244.21", "182.92", "167.72", "155.42", "167.54", "173.62", "154.70", "154.40"]
  [large (1 KiB Str + 4 KiB Blob, ~5.3 KiB/row)] rkyv::access_unchecked + read all fields (10 runs x 10000 rows): min=71.21, median=92.94, mean=93.50, max=104.02, stddev=9.18 ns/row
    per-run ns/row: ["103.57", "100.10", "100.52", "89.13", "93.62", "71.21", "90.07", "92.27", "90.51", "104.02"]
  [large (1 KiB Str + 4 KiB Blob, ~5.3 KiB/row)] validation overhead (median delta): +77.72 ns/row (1.84x)

=== 6. Context: 100,000-Row End-to-End DuckDB Appender Throughput ===
  100,000 rows (rkyv::access + DuckDB Appender::append_row + flush, file-backed): 113.16 ms (1131.6 ns/row, 883671 rows/sec)
test test_zero_allocation_archived_read_and_validation ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.73s

   Doc-tests p_opt_a_rkyv

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

---

## Exact Inventory of `unsafe` Usage (Item 22)

### A. Required by the prompt's design (trusted `rkyv::access_unchecked` path)

- `src/wire.rs:55,57` — `pub unsafe fn access_trusted` calling `unsafe { rkyv::access_unchecked::<ArchivedWireMessage>(bytes) }`.
- `src/consumer.rs:139,149,163` — `pub unsafe fn drain_with_mode` dispatching `AccessMode::TrustedUnchecked` to `unsafe { access_trusted(&buf) }`, plus `drain_validated` calling `drain_with_mode` with `AccessMode::Validated` (which never enters the unchecked branch).
- `tests/zero_alloc_and_validation.rs:400,870` — two `unsafe { access_trusted(...) }` call sites (benchmark loop and Window B), both exclusively over valid `AlignedVec` buffers produced by `encode_message`.

> Note: A production consumer using validated `rkyv::access` alone needs **zero** `unsafe` on the `rkyv` read path.

### B. Required only by Window D's raw C FFI comparison (Review 1 Item 3 deviation)

- `tests/zero_alloc_and_validation.rs:340,343` — `unsafe fn raw_ffi_append_value` dispatching `ValueRef` directly to `duckdb::ffi::duckdb_append_*`.
- `tests/zero_alloc_and_validation.rs:1070,1098,1115,1129` — raw `duckdb::ffi` lifecycle calls (`duckdb_open`, `duckdb_connect`, `duckdb_query`, `duckdb_appender_create`, warmup/measured `raw_ffi_append_value` + `duckdb_appender_end_row`, `duckdb_appender_flush`, `duckdb_appender_destroy`, `duckdb_disconnect`, `duckdb_close`).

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
- **Atomic multi-column DDL rollback:** Because DuckDB 2.0 rejects multiple `ADD COLUMN` clauses in one `ALTER TABLE` statement, a failure on the 2nd column of a multi-column schema evolution leaves column 1 already added in DuckDB even though `SchemaRegistry` does not commit the new plan until all statements succeed.
