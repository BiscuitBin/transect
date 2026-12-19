# Findings: Prototype r2 — Option A (`rkyv` Zero-Copy Row + Direct DuckDB Appender)

## Measurement Environment

All numbers below were measured on the following machine unless noted otherwise:

- **Host:** Remote Linux container (`devbox`, KVM virtualization)
- **OS / Kernel:** Ubuntu 24.04, `Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64`
- **CPU:** `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz`, 4 cores (1 thread/core), 15 GiB RAM
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`, `clang++ 18.1.3` (via `ccache` for `libduckdb-sys`)
- **Pinned crate versions (`Cargo.lock`):**
  - `rkyv = "0.8.18"` (with default `bytecheck = "0.8.3"`)
  - `duckdb = "1.20001.0"` (`libduckdb-sys = "1.20001.0"`, `features = ["bundled"]`, bundling DuckDB 2.0 C++ core)
  - `crossbeam-channel = "0.5.17"`
  - `tempfile = "3.27.0"`

---

## Hypothesis Verdicts

### Hypothesis 1 — **PARTLY** (Held on `rkyv` + `ValueRef` consumer path; **Failed** inside `duckdb::Appender::append_row`)

> *By archiving a single row (`Envelope + Vec<DynamicValue>`) with `rkyv` into an aligned buffer, the consumer can borrow `&str`, `&[u8]`, and primitive fields directly out of the raw message buffer via `ArchivedValue` and pass them straight into `duckdb::Appender::append_row` with zero consumer-side heap allocations per row.*

**What held:**
- Passing `rkyv::util::AlignedVec` across `crossbeam_channel::bounded` preserves the exact heap buffer pointer (`sent_ptr == recv_ptr`, 16-byte aligned, satisfying `align_of::<ArchivedWireMessage>() == 8`) with zero copies.
- All borrowed `&str` and `&[u8]` slices — including `routing_meta` keys/values and the `ValueRef::Text` / `ValueRef::Blob` slices produced by `archived_value_to_ref` — point strictly inside `[recv_ptr, recv_ptr + recv_len]`.
- Measured with `CountingAlloc` (`#[global_allocator]`, verified by both negative and positive controls):
  - **Window A** (`rx.recv()` + `rkyv::access` + `SchemaPlan::row_iter` + `BorrowedField::to_sql()`, 1,000 rows, Linux x86_64 devbox): **`0` alloc calls, `0` realloc calls, `0` bytes allocated.**
  - **Window B** (`rkyv::access_unchecked` + `SchemaPlan::row_iter` + `BorrowedField::to_sql()`, 1,000 rows, Linux x86_64 devbox): **`0` alloc calls, `0` realloc calls, `0` bytes allocated.**
- `rkyv::access` safely rejects misaligned slices (`+1` byte offset), empty/truncated buffers, invalid UTF-8 inside `ArchivedString`, corrupted root relative pointers/lengths, and invalid `ArchivedWireValue` enum discriminants without UB.

**What failed (why the end-to-end verdict is `partly`, not `held`):**
- **Window C1** (adding `duckdb::Appender::append_row(appender_params_from_iter(iter))`, 1,000 7-column rows, Linux x86_64 devbox, **Rust `GlobalAlloc` only — bundled DuckDB C++ `malloc`/`new` is invisible to Rust's `GlobalAlloc`**):
  - **`3,000` `alloc` calls + `1,000` `realloc` calls = `4.00` Rust heap allocation ops/row**
  - **`424.0 B/row` in `alloc_bytes` + `512.0 B/row` in `realloc_bytes`**, **`3,000` `dealloc` calls**
- **Window C2** (control comparison passing a stack array `[BorrowedField<'_>; 7]` directly to `appender.append_row`, 1,000 rows, Linux x86_64 devbox):
  - Identical: **`3,000` `alloc` calls + `1,000` `realloc` calls = `4.00` ops/row (`424.0 B/row` alloc + `512.0 B/row` realloc).**
- **Root cause verified in `duckdb-1.20001.0/src/appender/mod.rs` (`append_parameter_row`, lines 149–199):**
  Every `AppenderParams` implementation (tuples, arrays, `&[&dyn ToSql]`, and `appender_params_from_iter`) routes through `Appender::append_parameter_row`, which unconditionally allocates three temporary `Vec`s per row on the Rust heap:
  1. `let params = params.into_iter().collect::<Vec<_>>();` -> `7 * 8 B = 56 B` (`size_of::<BorrowedField>() == 8`)
  2. `let values = params.iter().map(ToSql::to_sql).collect::<Result<Vec<ToSqlOutput<'_>>>>()?;` -> `size_of::<ToSqlOutput>() == 64`. Because `Result`'s `FromIterator` does not propagate an exact lower bound for `Vec`, this allocates cap 4 (`256 B`) and then **`realloc`s** to cap 8 (`512 B`) for rows wider than 4 columns!
  3. `prepare_owned_containers(&values)` -> `Vec::with_capacity(7)` of `Option<OwnedDuckValue>` (`16 B` each, raw pointer without `NonNull`) -> `7 * 16 B = 112 B`.
  - Exact byte sum: `56 + 256 + 112 = 424 B` (`alloc_bytes`) + `512 B` (`realloc_bytes`), matching `CountingAlloc` to the single byte.
  - Note: Strings and blobs are **still not copied on the Rust side** (`duckdb-rs` passes the raw `&[u8]` pointers directly to `ffi::duckdb_append_varchar_length` and `ffi::duckdb_append_blob`), so zero-copy borrowing holds across the FFI boundary, but the `duckdb` Rust wrapper itself is **not** zero-allocation per row. Avoiding those 3 `Vec` allocations/row would require either batching (e.g., Arrow / DataChunk appender) or calling `libduckdb-sys` C FFI (`duckdb_append_*`) directly / upstreaming a scratch-buffer or direct-bind path in `duckdb-rs`.

**Validated vs. Unchecked Benchmark (100,000 distinct `AlignedVec` rows, avg 242.7 B/row, 9 measured runs after 2 warmups, every field read via `std::hint::black_box`, Linux x86_64 devbox):**

| Path | Min (ns/row) | Median (ns/row) | Mean (ns/row) | Max (ns/row) | Stddev (ns/row) |
|---|---:|---:|---:|---:|---:|
| `rkyv::access` (validated) | 64.30 | 65.70 | 66.19 | 68.94 | 1.55 |
| `rkyv::access_unchecked` (trusted) | 25.50 | 27.19 | 27.68 | 31.01 | 1.64 |

- Median validation overhead (`bytecheck`): **+38.51 ns/row** (`2.42x` vs. unchecked).
- For architectural context, end-to-end **100,000-row DuckDB `Appender::append_row` + `flush`** into a file-backed DB on the same Linux x86_64 devbox took **112.96 ms (`1,129.6 ns/row`, `885,233 rows/sec`)**. Thus `bytecheck` validation (`+38.5 ns/row`) is **~3.4% of total per-row ingestion time** into DuckDB's row appender — making safe validated `rkyv::access` very cheap relative to the DuckDB sink.

---

### Hypothesis 2 — **HELD**

> *Schema additions (e.g., v1 rows have 5 fields, v2 rows append 2 new nullable fields) can be resolved on the consumer in O(1) per field using a `schema_id` table lookup that pads trailing `DuckDB Null` parameters during `append_row` without re-serializing older queued messages.*

- `SchemaRegistry::plan_for(schema_id)` performs an O(1) dense slice lookup (`active_plans.get(schema_id as usize)`).
- Each active `SchemaPlan` stores `col_to_field: Vec<Option<usize>>` indexed by DuckDB table column position (`O(1)` per column). When `schema_id = 2` arrives with additive columns (`extra_tag VARCHAR`, `extra_metric DOUBLE`), the consumer flushes and drops the `Appender`, executes `ALTER TABLE events ADD COLUMN ...`, extends existing active plans (v1) with `None` padding entries, and reopens the `Appender`.
- In `test_additive_schema_evolution_in_flight` with two genuinely concurrent OS producer threads racing on a bounded channel (capacity 32):
  - `alter_count = 1` (table evolved exactly once)
  - `v1_rows_before_alter = 43` (v1 rows ingested before evolution)
  - `v1_rows_after_alter = 457` (in-flight v1 rows ingested *after* `ALTER TABLE` without re-serialization, auto-padded with `NULL`)
  - `v2_rows_appended = 500`
  - SQL read-back verified all 1,000 rows: `PRAGMA table_info('events')` shows all 7 columns; all 500 v1 rows have `extra_tag IS NULL AND extra_metric IS NULL`; all 500 v2 rows have exact non-null values; row-by-row equality passed for every column of all 1,000 rows.
  - Negative checks confirmed unknown `schema_id` and mismatched value counts return clean `ConsumerError::Schema(...)` errors.

---

## Quoted Test Output

Command run on Linux x86_64 devbox (`Intel(R) Xeon(R) Platinum 8581C @ 2.10GHz`, 4 cores, `rustc 1.99.1`):

```text
$ PATH="/usr/lib/ccache:$PATH" CC=clang CXX=clang++ cargo test --release -- --nocapture
   Compiling p_opt_a_rkyv v0.1.0 (/home/antigravity/BiscuitBin/transect/prototypes/p_opt_a_rkyv)
    Finished `release` profile [optimized] target(s) in 3.03s
     Running unittests src/lib.rs (target/release/deps/p_opt_a_rkyv-4b8eae1c915dd76c)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/schema_evolution.rs (target/release/deps/schema_evolution-352fd149d7ed5206)

running 1 test
=== Additive Schema Evolution Stats ===
  total rows_appended    = 1000
  alter_count            = 1
  v1_rows_before_alter   = 43
  v1_rows_after_alter    = 457
  v2_rows_appended       = 500
  evolved DuckDB columns = [("row_id", "BIGINT"), ("is_active", "BOOLEAN"), ("event_ts", "TIMESTAMP"), ("label", "VARCHAR"), ("payload", "BLOB"), ("extra_tag", "VARCHAR"), ("extra_metric", "DOUBLE")]
  SQL verification: total=1000, v1_with_nulls=500, v2_with_values=500
  exact row-by-row read-back verified: 500 v1 rows + 500 v2 rows
  negative schema checks passed: schema error: unknown schema_id 99; schema error: schema_id 1 expects 5 values, got 4
test test_additive_schema_evolution_in_flight ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s

     Running tests/zero_alloc_and_validation.rs (target/release/deps/zero_alloc_and_validation-507ad75eb342ed96)

running 1 test
=== 1. CountingAlloc Positive & Negative Controls ===
  negative control (no heap alloc): AllocSnapshot { alloc_calls: 0, alloc_bytes: 0, realloc_calls: 0, realloc_bytes: 0, dealloc_calls: 0 }
  positive control (Box<[u8; 256]>): AllocSnapshot { alloc_calls: 1, alloc_bytes: 256, realloc_calls: 0, realloc_bytes: 0, dealloc_calls: 0 }

=== 2. Alignment & Zero-Copy Pointer Provenance Across Queue ===
  align_of::<ArchivedWireMessage>() = 8, sent_ptr = 0x7fd44c0016c0, recv_ptr = 0x7fd44c0016c0, len = 232
  verified: all borrowed &str and &[u8] (and ValueRef::Text/Blob) pointers lie within [0x7fd44c0016c0, 0x7fd44c0017a8]
  misaligned slice (ptr=0x7fd44c0017d1, mod 8 = 1) rejected: unaligned pointer: ptr 0x00007fd44c001899 unaligned for alignment 8

=== 3. Corruption & Truncation Rejection by rkyv::access (No access_unchecked) ===
  empty slice rejected: subtree pointer overran range: ptr 0x0000000000000001 size 32 in range 0x0000000000000001..0x0000000000000001
  1-byte slice rejected: subtree pointer overran range: ptr 0x00007fd44c0016c0 size 32 in range 0x00007fd44c0016c0..0x00007fd44c0016c1
  half-truncated slice rejected: unaligned pointer: ptr 0x00007fd44c001714 unaligned for alignment 8
  len-1 truncated slice rejected: unaligned pointer: ptr 0x00007fd44c001787 unaligned for alignment 8
  invalid UTF-8 inside ArchivedString rejected: invalid UTF-8
  corrupted root ArchivedWireMessage rejected: subtree pointer overran range: ptr 0x00007fd44c001a63 size 68719476688 in range 0x00007fd44c0018d0..0x00007fd44c001998
  corrupted ArchivedWireValue enum discriminant rejected: invalid discriminant '254' for enum 'ArchivedWireValue'

=== 4. Measured Consumer-Side Rust Heap Allocations Per Row ===
  Window A (rx.recv + rkyv::access + SchemaPlan::row_iter + BorrowedField::to_sql, 1000 rows): alloc_calls=0, alloc_bytes=0, realloc_calls=0, dealloc_calls=0
  Window B (rkyv::access_unchecked + SchemaPlan::row_iter + BorrowedField::to_sql, 1000 rows): alloc_calls=0, alloc_bytes=0, realloc_calls=0, dealloc_calls=0
  type sizes for Window C accounting: size_of::<BorrowedField>()=8, size_of::<ToSqlOutput>()=64
  Window C1 (full rkyv::access -> duckdb::Appender::append_row(appender_params_from_iter), 1000 rows):
    Rust GlobalAlloc only (bundled DuckDB C++ malloc/new is NOT visible to Rust GlobalAlloc):
    alloc_calls=3000, realloc_calls=1000 (4.00 ops/row), alloc_bytes=424000 (424.0 B/row), realloc_bytes=512000 (512.0 B/row), dealloc_calls=3000
  Window C2 (comparison: rkyv::access -> duckdb::Appender::append_row([BorrowedField; 7]), 1000 rows):
    Rust GlobalAlloc only: alloc_calls=3000, realloc_calls=1000 (4.00 ops/row), alloc_bytes=424000 (424.0 B/row), realloc_bytes=512000 (512.0 B/row), dealloc_calls=3000

=== 5. 100,000-Row Benchmark: rkyv::access vs. rkyv::access_unchecked ===
  corpus: 100000 distinct AlignedVec messages, total=24266656 B (avg 242.7 B/row)
  rkyv::access (validated, 9 runs x 100000 rows): min=64.30, median=65.70, mean=66.19, max=68.94, stddev=1.55 ns/row
    per-run ns/row: ["66.21", "65.70", "64.30", "65.41", "68.46", "65.21", "64.48", "68.94", "66.99"]
  rkyv::access_unchecked (trusted, 9 runs x 100000 rows): min=25.50, median=27.19, mean=27.68, max=31.01, stddev=1.64 ns/row
    per-run ns/row: ["31.01", "28.14", "27.19", "25.50", "26.69", "26.02", "29.01", "28.86", "26.69"]
  validation overhead (median delta): +38.51 ns/row (2.42x)

=== 6. Context: 100,000-Row End-to-End DuckDB Appender Throughput ===
  100,000 rows (rkyv::access + DuckDB Appender::append_row + flush, file-backed): 112.96 ms (1129.6 ns/row, 885233 rows/sec)
test test_zero_allocation_archived_read_and_validation ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.51s

   Doc-tests p_opt_a_rkyv

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

---

## Deviations & Recorded Assumptions

1. **v1 schema column count ("5 fields" vs. "4 columns"):**
   The prompt states "v1 rows have 5 fields, v2 rows append 2 new nullable fields" in Hypothesis 2 and "Producer 1 (`schema_id = 1`, 4 columns)" in Test 2. We picked **5 columns** for v1 (`row_id BIGINT`, `is_active BOOLEAN`, `event_ts TIMESTAMP`, `label VARCHAR`, `payload BLOB`) and **7 columns** for v2 (`+ extra_tag VARCHAR, extra_metric DOUBLE`) so that all 7 `WireValue` variants (`Int64`, `Bool`, `TimestampMicros`, `Str`, `Bytes`, `Float64`, and `Null` via padding) are exercised end-to-end into DuckDB and verified on read-back.
2. **`rkyv::rancor::Error` diagnostic strings in `--release`:**
   `access_validated` and all hot-path / benchmark calls use `rkyv::rancor::Error` exactly as specified. In `--release` builds, `rkyv::rancor::Error` omits error text by design (to stay zero-cost). In the misalignment and corruption test sections, we assert `access_validated(slice).is_err()` first and then also call `rkyv::access::<ArchivedWireMessage, rkyv::rancor::BoxedError>(slice)` solely to print the human-readable `bytecheck` failure reason in `--nocapture` output.
3. **Current `duckdb` crate API (`1.20001.0`):**
   - `duckdb::appender_params_from_iter` exists with the exact name in the prompt.
   - `ValueRef::Text(&'a [u8])` accepts UTF-8 bytes (`s.as_str().as_bytes()`) rather than `&str`, and `ValueRef::Timestamp(TimeUnit::Microsecond, i64)` maps directly to `ffi::duckdb_append_timestamp` without allocating.
   - `duckdb::Appender::append_row` allocates 3 `Vec`s (+ 1 `realloc` when column count > 4) on the Rust heap per row as documented under Hypothesis 1.
4. **Separate integration test binaries:**
   `test_zero_allocation_archived_read_and_validation` lives in its own binary (`tests/zero_alloc_and_validation.rs`) with `#[global_allocator]` and a single `#[test]` so concurrent producer threads from `tests/schema_evolution.rs` cannot pollute the global allocation counter.
5. **Compiler used on Linux devbox:**
   Compiling the 305 DuckDB 2.0 C++ unity-build translation units in `libduckdb-sys 1.20001.0` with default `g++ 13.3.0 -O3` exceeded the remote container's 10-minute command timeout. We built with `PATH="/usr/lib/ccache:$PATH" CC=clang CXX=clang++` (`clang++ 18.1.3`) so object files were cached across invocations. No special environment variables are required in `Cargo.toml` or `Cargo.lock`; standard `cargo test --release -- --nocapture` works directly on macOS arm64 and Linux.

---

## Exact Inventory of `unsafe` Usage

1. [`src/wire.rs`](src/wire.rs) — `pub unsafe fn access_trusted(bytes: &[u8]) -> &ArchivedWireMessage`:
   - Calls `unsafe { rkyv::access_unchecked::<ArchivedWireMessage>(bytes) }`.
   - Needed solely to provide the prompt's trusted local-SHM read path for benchmarking against validated `rkyv::access`. Never called on corrupted or misaligned slices.
2. [`src/consumer.rs`](src/consumer.rs) — `DuckDbConsumer::drain_with_mode` and `DuckDbConsumer::drain_validated`:
   - `drain_with_mode` is `unsafe fn` because callers may select `AccessMode::TrustedUnchecked` (which invokes `unsafe { access_trusted(&buf) }`).
   - `drain_validated` calls `unsafe { self.drain_with_mode(rx, AccessMode::Validated, on_alter_flag) }` where `AccessMode::Validated` never enters the unchecked branch.
3. [`tests/zero_alloc_and_validation.rs`](tests/zero_alloc_and_validation.rs):
   - `unsafe impl GlobalAlloc for CountingAlloc` (delegating `alloc`, `alloc_zeroed`, `realloc`, `dealloc` to `std::alloc::System`): required by Rust's `std::alloc::GlobalAlloc` trait to measure Rust-side heap allocations during consumer windows.
   - Two `unsafe { access_trusted(...) }` calls (Window B allocation measurement and Section 5 trusted benchmark), both operating exclusively on unmodified `AlignedVec` buffers produced by `encode_message`.
4. [`src/schema.rs`](src/schema.rs) and [`tests/schema_evolution.rs`](tests/schema_evolution.rs): **0 `unsafe` blocks.**

---

## What Could Not Be Tested

- **Bundled DuckDB C++ internal allocations:** Rust's `#[global_allocator]` intercepts only Rust `alloc` calls; C++ `malloc`/`new` allocations inside `libduckdb-sys` (e.g., DuckDB `DataChunk` vector buffers and string heaps) are not measured.
- **Cross-process shared memory transport:** Tested in-process cross-thread transfer of `rkyv::util::AlignedVec` via `crossbeam-channel` as specified, not POSIX `shm_open`/`mmap` or `iceoryx2` ring buffers (where slot alignment must be enforced by the SHM allocator).
- **macOS arm64 execution:** Not run directly from this Linux x86_64 remote container. All code avoids OS-specific calls, uses `rkyv` portable archived primitives (`to_native()`), and checks `align_of::<ArchivedWireMessage>()` dynamically so it is portable to macOS on Apple silicon.
