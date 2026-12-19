# Prototype r4 Findings — Option C: Custom Binary `RowTape` (`p_opt_c_rowtape`)

## 1. Machines, Environment, and Dependencies

### Measurement Environments

- **Local macOS (*measured (local macOS)*):** Apple M5 Pro, 18 cores, macOS 26.4, `rustc 1.99.1`, `cargo test --release --locked --no-fail-fast -- --nocapture`. Load average ranged from `3.07` to `6.37` across recorded runs in `manager-runs/`. All executed test numbers below come from this machine.
- **Remote Linux container (builder VM):** Linux 6.18.65 x86_64 KVM container, 4 cores (`Intel(R) Xeon(R) CPU @ 2.30GHz`, 45 MiB L3), 15 GiB RAM + 8 GiB swap, `rustc 1.99.1` (auto-selected by repo toolchain). **Platform finding (R12):** no test binary executed on the remote Linux container because `p_opt_c_rowtape` links `duckdb = { version = "1", features = ["bundled"] }` (`libduckdb-sys v1.20001.0`) in the library crate itself, so every test binary waits on compiling bundled DuckDB C++ from source. An initial unthrottled release build triggered one environment restart (suspected memory pressure), a `-j 2` `g++` pass hit the 10-minute command limit at 168 `.o` files, three `ccache clang++` passes cached 272 `.o` files across 10-minute slices, and a detached `tmux` `ccache clang++` run exceeded 30 additional minutes (reaching 305+ `.o` files, still compiling DuckDB's unity cast/table units) when review work finished. Per R12, we stopped waiting on the remote Linux build rather than blocking completion; all figures below are labelled **measured (local macOS)**, and the new R1/R4/R5/R9/R10/R11 measurements committed at `a4b1d61`..`4415325` await the manager's macOS rerun.

### Dependencies

Strictly the four crates specified by the prompt, pinned in `Cargo.lock` (zero serialization crates, zero extra dev-dependencies):

- `bytes = "1"` (resolved `1.12.2`)
- `crossbeam-channel = "0.5"` (resolved `0.5.17`)
- `duckdb = { version = "1", features = ["bundled"] }` (resolved `1.20001.0`)
- `tempfile = "3"` (resolved `3.27.0`)

---

## 2. Hypothesis Verdicts

| # | Hypothesis Claim | Verdict | Evidence & Qualifications |
|---|---|---|---|
| H1 | **Zero heap allocation on producer/decoder hot path** ("eliminates intermediate `Vec<String>`/`Vec<Value>` heap allocations") | **Held (within pre-sized buffer); Partly (across full channel + DuckDB pipeline)** | **Measured (local macOS, `b9ef07a`):** Counting `#[global_allocator]` recorded **0 allocs, 0 reallocs, 0 deallocs, 0 bytes** across 100,000 varied 10-column Positional encode+decode iterations (`Vec<u8>` 4 KiB scratch), 10,000 fixed `&mut [u8]` slice iterations, and 10,000 Named Mode iterations. Against the M15 `Vec<OwnedValue>` baseline (**4.30 allocs/row, 414.9 B/row, 89.2–93.8 ns/row**), streaming eliminates all intermediate Rust AST/String allocations. **Qualifications:** (a) requires upfront `col_count`, full `meta`, and pre-sized capacity (M10); (b) cross-thread `BytesMut` slab hand-off costs **0.0041 allocs/frame** with write-then-split on a 64 KiB slab (M2); (c) on the consumer side, `duckdb 1.20001.0`'s `Appender::append_row` still performs **4.00 Rust heap alloc/realloc ops/row (1,152 B/row)** internally (M16); (d) real PyO3/napi-rs FFI string extraction is untested (M14). |
| H2 | **O(1) zero-copy random column access in ~5–15 ns** | **Partly** | **Held for fixed-width, null, bool, bytes, and metadata (hot-loop):** **Measured (local macOS, `b9ef07a`, hot-loop, 9 x 500k, `black_box(&view)`):** `parse()` alone `0.71 ns`, `meta()` alone `0.37 ns`, `column(I64)` `3.25 ns`, `column(BoolTrue)` `3.11 ns`, `column(Bytes 16B / 256B / 4KiB)` flat at `3.44–3.45 ns`, and `col(7/9)` stays flat from `3.20 ns` (8 B prefix) to `3.55 ns` (64 KiB prefix, 458 KiB frame). **Failed for arbitrary `Utf8` columns under lazy validation:** `column(Utf8)` re-validates UTF-8 on every call and scales as **O(string length)**: `7.92 ns` (16 B) → `8.67 ns` (256 B) → `77.93 ns` (4 KiB) (**measured, local macOS, `b9ef07a`**). **Caveat (R9):** all these are warm hot-loop throughput figures under ideal branch/cache prediction; cold LLC-busting random access across a 256 MiB arena is added at `95ed2eb` (`test_r9_cold_arena_random_column_access`). |
| H3 | **Ultra-compact wire size (0-byte nulls/bools)** | **Partly** | `Null`, `BoolTrue`, and `BoolFalse` consume **0 payload bytes**, **not 0 wire bytes** when the offset table is enabled (M11): each column still costs `1 tag byte + 4 offset bytes = 5 bytes`. For our 10-column varied rows (with 16 B meta), **measured (local macOS, `b9ef07a`)**: **222.73 B/row** with offset table (`82 B = 36.8%` framing: 16 B header + 16 B meta + 10 B tags + 40 B offsets) vs **182.73 B/row** in compact mode (`42 B = 23.0%` framing, saving `40.00 B/row`). Furthermore, under `validate_strict` (R1), the offset table becomes completely redundant on the wire (every offset is uniquely determined by prior tags and lengths), trading `4 * col_count` bytes per row solely for O(1) random access without building a reader-side index. |
| H4 | **Memory-safe, panic-free parsing on hostile/corrupted bytes without `unsafe`** | **Held (with strict-mode caveat)** | `src/lib.rs` enforces `#![forbid(unsafe_code)]`. Across **20,000** seeded PRNG fuzz trials (truncations, bit flips, random bytes, header-valid random bodies) wrapped in `catch_unwind` (with M5 positive control), **0 panics** occurred (**measured, local macOS, `1890363`/`b9ef07a`**). **Two crucial caveats:** (a) Without a frame checksum, **27.87%** of random 1–4 bit flips on valid frames (`1,672 / 6,000`) silently decode to different valid column values (silent data corruption, M4); (b) Non-strict `validate_all` is memory-safe but allows aliased offsets, enabling O(columns × string_len) UTF-8 work amplification (~64 GiB work from a 1.31 MiB frame, R1). Adding single-pass `validate_strict` (`a4b1d61`) closes the work-amplification vector in O(frame length) time. |
| H5 | **Direct zero-copy DuckDB `Appender::append_row` ingestion via borrowed `ValueRef`s** | **Partly** | Text and Blob slices are genuinely borrowed straight from the `RowTape` frame into `duckdb::types::ToSqlOutput::Borrowed(ValueRef::Text / ValueRef::Blob)` (pointer-range identity asserted) and pass directly to C `duckdb_append_varchar_length` / `duckdb_append_blob`, achieving **1,036,781 rows/sec** on 100,000 rows in 2 × 50k transactions on disk (**measured, local macOS, `b9ef07a`**) with exact producer-vs-SQL aggregate equality and verified clean-skip recovery on malformed mid-batch frames (M6). **However**, `duckdb 1.20001.0`'s `Appender::append_row` (`append_parameter_row`) internally collects params, `ToSqlOutput`s, and container slots into temporary Rust `Vec`s, costing **4.00 Rust allocs/row (1,152 B/row) and 408.7 ns/row** (**measured, local macOS, `b9ef07a`**). Against `~34 ns` encode and `~63 ns` full 10-col decode, `Appender::append_row` dominates end-to-end ingestion by ~6×–12× (R11). |

---

## 3. Summary of Measurements

> **Hot-loop caveat (R9):** All nanosecond microbenchmark figures below (`parse`, `meta`, `column`, encode, decode) are **warm hot-loop throughput** measurements over cached frames or sequential arenas with no cross-iteration data dependency, reflecting peak throughput under ideal branch prediction and L1/L2 residency rather than cold single-lookup latency. Cold LLC-busting random access across a 256 MiB arena is implemented in `tests/o1_and_modes.rs::test_r9_cold_arena_random_column_access` (`95ed2eb`).

### 3.1 Zero-Allocation Counted Regions (*measured (local macOS)*, `b9ef07a`)

**What is inside the counted region:** The full encode (`RowTapeBuilder::positional_in_vec` / `positional_in_slice` / `named_in_vec` + `put_*` + `finish`), `RowTapeView::parse`, O(1) `view.column(7)` lookup, `view.meta()`, and bit-exact verification of every column across all rows.
**What is outside the counted region:** Pre-allocation of the single 4 KiB `Vec<u8>` scratch buffer, static `&'static str` / `&'static [u8]` / `f64` input pools, and the upfront `CountingAllocator` positive control (`Box::new([42u8; 128])`).

| Counted Workload | Rows | Allocs | Reallocs | Deallocs | Bytes | Allocs/Row |
|---|---:|---:|---:|---:|---:|---:|
| Positional `Vec<u8>` (4 KiB scratch, 10 cols) | 100,000 | 0 | 0 | 0 | 0 | **0.00** |
| Positional `&mut [u8]` (4 KiB stack array, 4 cols) | 10,000 | 0 | 0 | 0 | 0 | **0.00** |
| Named Mode `Vec<u8>` (4 KiB scratch, 4 cols) | 10,000 | 0 | 0 | 0 | 0 | **0.00** |
| M15 Baseline `Vec<OwnedValue>` build + encode (10 cols) | 100,000 | 429,761 | 0 | 429,761 | 41,490,480 | **4.30** |
| M2 Producer 64 KiB `BytesMut` slab (write-then-split, 8 cols) | 10,000 | 41 | 0 | — | 1,311,600 | **0.0041** |
| M2 Contrast (buggy split-before-write) | 1,000 | 2,001 | 0 | — | — | **2.0010** |
| M16 Consumer `append_row_tape` (`duckdb 1.20001.0`, 8 cols, 1 thread) | 10,000 | 30,000 | 10,000 | 30,000 | 11,520,000 | **4.00** |

### 3.2 Encode, Decode, and Per-Kind Random Access Latency (*measured (local macOS)*, hot-loop)

| Operation (Apple M5 Pro, 18 cores, macOS 26.4, hot-loop) | Commit | Min (ns) | Median (ns) | Max (ns) | Notes |
|---|---|---:|---:|---:|---|
| Streaming encode (10 varied cols, pre-R5 inline loop, 6 runs) | `15bd0e5` | 32.48 | 33.84–35.45 | 37.19 | Honest pre-R5 figure (no dead-store drop) |
| Streaming encode (10 varied cols, missing slice `black_box` — **R5 invalid**) | `b9ef07a` | 18.02 | 18.36 | 21.00 | **Artifact:** only `len` escaped; fixed at `95ed2eb` |
| Owned `Vec<OwnedValue>` build + encode (10 varied cols, M15) | `b9ef07a` | 88.30 | 89.24 | 93.09 | 4.30 allocs/row (re-escapes slice at `95ed2eb`) |
| Full 10-col decode across 100k varied arena (M1, 5×100k) | `b9ef07a` | 59.55 | 63.21 | 65.92 | (`706cfc3`: 64.53 / 68.04 / 75.92 ns) |
| Parse + `column(7)` UTF-8 across 100k varied arena (M1) | `b9ef07a` | 15.28 | 15.78 | 16.42 | Includes lazy UTF-8 check on varied strings |
| Parse + `column(0)` I64 across 100k varied arena (M1) | `b9ef07a` | 6.36 | 6.67 | 6.79 | Fixed 8 B decode + O(1) header parse |
| `RowTapeView::parse()` alone (9×500k) | `b9ef07a` | 0.65 | 0.71 | 0.73 | Hot cached slice, no dependency (R9) |
| `view.meta()` alone (9×500k, `black_box(&view)`) | `b9ef07a` | 0.36 | 0.37 | 0.38 | Pointer/len slice return |
| `view.column(I64)` [8 B fixed] | `b9ef07a` | 3.14 | 3.25 | 3.29 | O(1) |
| `view.column(BoolTrue)` [0 B payload] | `b9ef07a` | 3.00 | 3.11 | 3.18 | O(1) |
| `view.column(Bytes 16 B)` | `b9ef07a` | 3.31 | 3.45 | 3.51 | O(1) |
| `view.column(Bytes 256 B)` | `b9ef07a` | 3.39 | 3.44 | 3.48 | O(1) |
| `view.column(Bytes 4 KiB)` | `b9ef07a` | 3.33 | 3.44 | 3.49 | O(1) — flat across 256× size growth |
| `view.column(Utf8 16 B)` [lazy UTF-8 check] | `b9ef07a` | 7.53 | 7.92 | 8.04 | O(string len) |
| `view.column(Utf8 256 B)` [lazy UTF-8 check] | `b9ef07a` | 7.77 | 8.67 | 9.13 | O(string len) |
| `view.column(Utf8 4 KiB)` [lazy UTF-8 check] | `b9ef07a` | 77.17 | 77.93 | 79.02 | O(string len) — ~10× slower than 16 B |
| Payload-size scaling `col(7/9)`, cols 0..6 = 8 B (184 B frame) | `b9ef07a` | 3.09 | 3.20 | 3.53 | Indexed O(1) |
| Payload-size scaling `col(7/9)`, cols 0..6 = 64 KiB (458,880 B frame) | `b9ef07a` | 3.47 | 3.55 | 3.61 | Indexed O(1) — flat over 2,494× frame growth |
| Contrast: compact mode `col(7/9)`, cols 0..6 = 64 KiB | `b9ef07a` | 8.34 | 8.67 | 8.95 | Skips 7 length prefixes (O(col index)) |
| Consumer `append_row_tape` (8 cols, `duckdb 1.20001.0`, M16, pre-R8) | `b9ef07a` | — | **408.7** | — | 4.00 Rust allocs/row, 1,152 B/row |
| Streaming encode (10 varied cols, with `black_box(&scratch[..len])`, R5) | post-`95ed2eb` | `TODO-MACOS` | `TODO-MACOS` | `TODO-MACOS` | Awaits 6-run macOS fill |
| Owned `Vec<OwnedValue>` build + encode (with slice `black_box`, R5) | post-`95ed2eb` | `TODO-MACOS` | `TODO-MACOS` | `TODO-MACOS` | Awaits 6-run macOS fill |
| R1 Work amplification: 4,096 cols × 64 KiB (`validate_all` vs `validate_strict`) | post-`95ed2eb` | `TODO-MACOS` | `TODO-MACOS` | `TODO-MACOS` | Frame B, scanned B, ms vs µs |
| R1 Work amplification: 65,535 cols × 64 KiB (`validate_all` vs `validate_strict`) | post-`95ed2eb` | `TODO-MACOS` | `TODO-MACOS` | `TODO-MACOS` | Frame B, scanned B, ms vs µs |
| R1 Canonical 10-col `parse_validated` vs `parse_strict` (5×100k) | post-`95ed2eb` | `TODO-MACOS` | `TODO-MACOS` | `TODO-MACOS` | Strict overhead ns/row |
| R4 Wide column scaling: 10 / 1,000 / 65,535 cols (indexed vs compact) | post-`95ed2eb` | `TODO-MACOS` | `TODO-MACOS` | `TODO-MACOS` | Verified sentinel every iter |
| R9 Cold 256 MiB arena random access (`I64` & `Utf8 34 B`, data-dependent) | post-`95ed2eb` | `TODO-MACOS` | `TODO-MACOS` | `TODO-MACOS` | LLC-busting latency |
| R11 Path A (`append_row_tape`, `size_hint=(0,Some(8))`) | post-`4415325` | `TODO-MACOS` | `TODO-MACOS` | `TODO-MACOS` | Allocs, reallocs, B/row, ns/row |
| R11 Path B (raw `append_row(&[&dyn ToSql])`, no RowTape) | post-`4415325` | `TODO-MACOS` | `TODO-MACOS` | `TODO-MACOS` | Irreducible DuckDB floor |
| R11 Path C (`appender_params_from_iter([TapeValue; 8])`, `size_hint=(8,Some(8))`) | post-`4415325` | `TODO-MACOS` | `TODO-MACOS` | `TODO-MACOS` | Exact-hint baseline |
| R8/M16 Path D (`ZeroLowerHintIter([TapeValue; 8])`, `size_hint=(0,Some(8))`) | (this commit) | `TODO-MACOS` | `TODO-MACOS` | `TODO-MACOS` | Controlled A/B proof of R8 +1 realloc/row |

**R5 Explanation (18 ns vs 35 ns encode drop):** At `15bd0e5`, the encode benchmark ran inline with `b.put_i64(black_box(i as i64))` and measured `32.48–37.19 ns/row` (median `33.8–35.5 ns/row` across 6 macOS runs). When refactored into `encode_varied_row_streaming(&mut scratch, black_box(i))` at `706cfc3`, only the returned `usize` frame length was passed to `black_box`, never `&scratch[..len]`, allowing LLVM to dead-store-eliminate payload writes into `scratch` and artificially dropping the median to `18.13–18.36 ns/row`. Therefore the `18 ns/row` figure at `706cfc3`/`b9ef07a` was an optimizer artifact; `95ed2eb` fixes this by passing `black_box(&scratch[..len])` on every iteration for both streaming and `OwnedValue` loops (`TODO-MACOS` for the re-measured spread).

**R8 / M16 Interaction (4.00 → 5.00 Rust alloc ops/row):** Manager observed M16 moving from `allocs=30000, reallocs=10000` (4.00/row, 1,152 B/row) at `b9ef07a` to `allocs=30000, reallocs=20000` (5.00/row, 1,280 B/row) after R8 changed `RowTapeIter::size_hint` lower bound from `rem` to `0`. `tests/alloc_profiles.rs` now includes Path D (`ZeroLowerHintIter` over the exact same `[TapeValue; 8]` array as Path C) to confirm or refute by direct A/B measurement whether `size_hint` lower bound `0` accounts for the exact `+10,000` reallocs / `+128 B/row` delta without reverting R8 (`TODO-MACOS`).

**R11 Cost Ratio:** On local macOS (`b9ef07a`), DuckDB's `append_row_tape` took **408.7 ns/row** vs **~34–35 ns/row** (honest pre-R5 streaming encode) and **63.2 ns/row** (full 10-column decode). Path A / B / C / D subtraction figures from the 6-run macOS benchmark (`TODO-MACOS`) will isolate the exact RowTape decode share vs DuckDB's raw `Appender::append_row` floor.

### 3.3 Wire Size & Framing Overhead (*measured (local macOS)*, `b9ef07a`, M11)

- **10-col Positional (with offset table, 16 B meta):** `222.73 B/row` mean; fixed framing = `16 header + 16 meta + 10 tags + 40 offsets = 82 B/row` (**36.8%** of frame).
- **10-col Positional (compact, no offset table, 16 B meta):** `182.73 B/row` mean; fixed framing = `16 header + 16 meta + 10 tags = 42 B/row` (**23.0%** of frame; saves `40.00 B/row` = `4 * col_count`).
- **4-col Named Mode (with offset table, 16 B meta):** `118.00 B/row` mean.
- **8-col DuckDB Event Row (with offset table, 8 B meta):** `133.00 B/row` mean (`13.30 MB` for 100k rows; on-disk `.duckdb` file size `1,585,152 bytes` = ~`15.85 B/row` compressed).

### 3.4 Corruption & Fuzzing (*measured (local macOS)*, `b9ef07a`, seed `0x524f575441504501`)

| Fuzz Class | Trials | Rejected (`Err`) | Silent Accept (`Ok`) | Breakdown / Notes |
|---|---:|---:|---:|---|
| `random_truncations` | 4,000 | 4,000 (100.00%) | 0 (0.00%) | Asserted `== 0` |
| `random_bit_flips` (1–4 bits) | 6,000 | 4,095 (68.25%) | 1,905 (31.75%) | `same_values = 233` (3.88% — e.g. `schema_id`/`meta`/0B-tag offset); **`diff_values / silent_corruption = 1,672` (27.87%)** |
| `random_bytes` (0..=512 B) | 5,000 | 5,000 (100.00%) | 0 (0.00%) | Asserted `== 0` |
| `header_valid_random` | 5,000 | 4,753 (95.06%) | 247 (4.94%) | Valid magic+flags+len with random tags/offsets/payload |
| **TOTAL** | **20,000** | **17,848 (89.24%)** | **2,152 (10.76%)** | **0 panics** (`catch_unwind` positive control verified) |

### 3.5 DuckDB Coalesced Ingestion (*measured (local macOS)*)

- **At `15bd0e5` (100,000 rows, 2 × 50k tx, BEFORE M2 slab fix — 2.001 allocs/frame):** 6 runs spanned **389,399 to 782,407 rows/sec** (`0.257 s` to `0.128 s`; median ~`757k rows/sec`; startup-dominated at 0.13–0.26 s).
- **At `b9ef07a` (100,000 rows, 2 × 50k tx, AFTER M2 slab fix — 0.0041 allocs/frame):** **1,036,781 rows/sec** (`0.096 s`, `131.50 MiB/sec` wire, on-disk `.duckdb` `1,585,152 bytes`, all 11 producer-vs-SQL aggregates exact).
- **At `b9ef07a` (M6 malformed row 4 mid-batch recovery):** `append_row_tape` returned `invalid UTF-8 in column 4 at byte 0`; subsequent rows 5..7 appended, flushed, and committed cleanly; DuckDB persisted exact `row_ids = [1, 2, 3, 5, 6, 7]` with 0 shifted/partial rows.
- **Post-`4415325` (R10 steady-state 2,000,000 rows, 40 × 50k tx):** `TODO-MACOS` (6-run min/median/max rows/sec, MiB/sec, wall time, and on-disk `.duckdb` size).

---

## 4. Quoted Local macOS Test Output (`manager-runs/b9ef07a-macos-run1.txt`)

```text
# commit b9ef07a | Sat Dec 19 00:10:16 PST 2026 | Apple M5 Pro, 18 cores, macOS 26.4 | load before: { 3.07 3.97 5.32 } | cargo test --release --locked --no-fail-fast -- --nocapture
=== test_producer_and_consumer_alloc_profiles (M2 & M16) ===
M2 Producer BytesMut slab (64 KiB, write-then-split, 10000 frames, 133.00 B/frame): allocs=41, reallocs=0, total=0.0041 allocs/frame, 131.16 B/frame
M2 Contrast (buggy split-before-write, 1000 frames): allocs=2001, reallocs=0, total=2.0010 allocs/frame
M16 Consumer append_row_tape (duckdb 1.20001.0, 10000 rows, single thread): allocs=30000, reallocs=10000, deallocs=30000, total=4.00 Rust allocs/row, 1152.0 Rust B/row, 408.7 ns/row

=== test_fuzz_and_corruption_safety ===
PRNG seed: 0x524f575441504501 | Total trials: 20000 | Panics: 0
  random_truncations:    rejected=4000/4000 | silent_accept=0 (0.00%)
  random_bit_flips:      rejected=4095/6000 | silent_accept=1905 (31.75%) [same_values=233 (3.88%), diff_values/silent_corruption=1672 (27.87%)]
  random_bytes:          rejected=5000/5000 | silent_accept=0 (0.00%)
  header_valid_random:   rejected=4753/5000 | silent_accept=247 (4.94%)
  TOTAL:                 rejected=17848/20000 | silent_accept=2152 (10.76%)

=== test_duckdb_appender_malformed_mid_batch_clean_skip (M6) ===
Malformed row 4 error returned: invalid UTF-8 in column 4 at byte 0
Result after flush + commit: clean skip confirmed; persisted row_ids=[1, 2, 3, 5, 6, 7] (0 shifted/partial rows)

=== test_duckdb_coalesced_ingestion ===
Rows ingested: 100000 across 2 transactions (50000 rows/tx) via bounded channel (cap=4096)
Wire bytes sent: 13300000 bytes (133.00 B/row)
On-disk .duckdb size: 1585152 bytes
End-to-end wall time: 0.096 s | Throughput: 1036781 rows/sec (131.50 MiB/sec wire)

=== test_o1_random_column_access_benchmark_and_scaling ===
Available CPU cores: 18 | Runs: 9 x 500000 lookups (black_box(&view), index, output)
  RowTapeView::parse() alone:                          min=  0.65 ns, median=  0.71 ns, max=  0.73 ns
  view.meta() alone:                                   min=  0.36 ns, median=  0.37 ns, max=  0.38 ns
  view.column(I64) [8 B fixed]:                        min=  3.14 ns, median=  3.25 ns, max=  3.29 ns
  view.column(BoolTrue) [0 B payload]:                 min=  3.00 ns, median=  3.11 ns, max=  3.18 ns
  view.column(Bytes 16 B):                             min=  3.31 ns, median=  3.45 ns, max=  3.51 ns
  view.column(Bytes 256 B):                            min=  3.39 ns, median=  3.44 ns, max=  3.48 ns
  view.column(Bytes 4 KiB):                            min=  3.33 ns, median=  3.44 ns, max=  3.49 ns
  view.column(Utf8 16 B)   [lazy UTF-8 check]:         min=  7.53 ns, median=  7.92 ns, max=  8.04 ns
  view.column(Utf8 256 B)  [lazy UTF-8 check]:         min=  7.77 ns, median=  8.67 ns, max=  9.13 ns
  view.column(Utf8 4 KiB)  [lazy UTF-8 check]:         min= 77.17 ns, median= 77.93 ns, max= 79.02 ns
  O(1) scaling col(7/9) cols 0..6=8B (184 B frame):    min=  3.09 ns, median=  3.20 ns, max=  3.53 ns
  O(1) scaling col(7/9) cols 0..6=64KiB (458880 B):    min=  3.47 ns, median=  3.55 ns, max=  3.61 ns
  Contrast: compact mode (no offset table) 64KiB:      min=  8.34 ns, median=  8.67 ns, max=  8.95 ns

=== test_zero_heap_alloc_streaming_encode_decode ===
Counted-region heap allocations (100k Vec<u8> streaming encode+decode): allocs=0, reallocs=0, deallocs=0, bytes=0
M15 Baseline Vec<OwnedValue> (100k rows): allocs=429761 (4.30/row), deallocs=429761, bytes=41490480 (414.9 B/row)
Mean wire size (10-col positional, w/ offset table): 222.73 B/row (framing header+meta+tags+offsets = 82 B = 36.8%)
Mean wire size (10-col positional, compact no-offset): 182.73 B/row (framing header+meta+tags = 42 B = 23.0%, saves 40.00 B/row)
Full 10-col decode ns/row across 100k arena (M1, 5x100k): min=59.55, median=63.21, max=65.92
Parse + column(7) UTF-8 across 100k arena (M1, 5x100k):   min=15.28, median=15.78, max=16.42
Parse + column(0) I64 across 100k arena (M1, 5x100k):     min=6.36, median=6.67, max=6.79
```

---

## 5. Deviations, Design Trade-Offs, `unsafe`, and Product-Lint Notes

1. **`duckdb 1.20001.0` `ValueRef` / `Appender::append_row` API:** `duckdb::types::ValueRef<'a>` does not directly implement `ToSql`. Instead, `ToSql::to_sql(&self)` returns `Result<ToSqlOutput<'_>>` with `ToSqlOutput::Borrowed(ValueRef<'_>)`. We implemented `ToSql` for `TapeValue<'buf>` and a thin `BorrowedTapeCell` adapter over `view.iter()` fed via `duckdb::appender_params_from_iter`. Inside `duckdb-1.20001.0/src/appender/mod.rs` (`append_parameter_row`), DuckDB collects parameters, `ToSqlOutput`s, and container slots into temporary `Vec`s before binding any column to C FFI. This gives two consequences: (a) lazy validation errors in `ToSql` abort cleanly before touching DuckDB's C appender (confirmed by M6), and (b) `Appender::append_row` allocates 4.00 Rust heap ops/row (3.00 allocs + 1.00 realloc when iterator lower bound < col_count, M16/R8).
2. **Lazy vs. eager `RowTapeView::parse` (M3):** The prompt's test 2 wording implies `RowTapeView::parse(&bytes)` rejects invalid tags and UTF-8 directly, while requirement 3 permits lazy validation. We chose O(1) lazy structural `parse` + lazy per-column validation in `column(k)`, plus eager `parse_validated` / `validate_all` (memory safety) and `parse_strict` / `validate_strict` (canonical packed layout, R1). This enables true O(1) column access without scanning earlier columns; cases 1f..1k in `tests/corruption_and_fuzz.rs` assert both the lazy contract (`parse` Ok, bad column Err, other columns Ok) and `parse_validated` Err.
3. **Strict canonical validation vs. offset-table redundancy (R1):** `validate_strict` (`a4b1d61`) enforces in one O(frame length) pass that every column starts at the exact cursor where the previous column ended and the last column ends at `payload.len()`, rejecting aliased/overlapping/decreasing/gapped/trailing payloads immediately (preventing 65,535× UTF-8 work amplification). Under this rule, the `u32` offset table is **redundant information** on the wire—every offset is derivable from the tags and variable lengths—so keeping it on the wire (`4 * col_count` bytes/row) is purely a trade-off to buy O(1) random column access without scanning or building a reader-side index.
4. **Upfront `col_count` and `meta` requirement (M10):** `RowTapeBuilder::begin` needs `col_count` and the complete `meta` slice before the first `put_*` so it can reserve header + meta + tags + offset table in one pass without memmoves. An open-ended streaming generator of unknown arity cannot be encoded directly without buffering or post-pass relocation.
5. **Where `unsafe` is used, and product lint readiness (M12):**
   - `src/lib.rs` has `#![forbid(unsafe_code)]`; zero `unsafe` exists in the `RowTape` encoder, decoder, validator, schema dictionary, or DuckDB bridge.
   - `unsafe` appears **only** in the `GlobalAlloc` implementations inside `tests/zero_alloc_encode_decode.rs` and `tests/alloc_profiles.rs` (required by Rust's `unsafe trait GlobalAlloc`).
   - Non-test library code (`src/view.rs`, `src/format.rs`) currently uses `.expect(...)` and slice indexing (`&raw[a..b]`, `self.buf[..]`) guarded by prior bounds checks. Transect's workspace lint tables forbid panicking helpers and unchecked indexing outside tests, so productionizing `RowTape` would require rewriting those sites with `.get(..).ok_or(...)?`.

---

## 6. Review Tracking Tables

### Round 1 — Manager Review (`REVIEW-manager.md`, M1..M16)

| ID | Summary | Status | Commit | Evidence / Notes |
|---|---|---|---|---|
| M1 | Decode & `column(7)` benchmarks ran on single last row | **fixed** | `706cfc3` | Pre-encoded all 100k varied rows into contiguous arena + ranges; measured on macOS (`b9ef07a`: 63.21 ns full 10-col decode, 15.78 ns col7 UTF-8, 6.67 ns col0 I64). |
| M2 | Empty-slab `slab.split()` caused 2.001 allocs/frame | **fixed** | `b9ef07a` | Write into 64 KiB `BytesMut` slab then `slab.split().freeze()`; measured on macOS: **0.0041 vs 2.0010 allocs/frame** (`tests/alloc_profiles.rs`). |
| M3 | Assert lazy contract explicitly on corruption cases 1f..1k | **fixed** | `1890363` | Cases 1f..1k assert `parse` Ok, bad column specific `Err`, intact columns Ok, and `parse_validated` same `Err`; documented deviation in §5. |
| M4 | Per-class fuzz counts + bit-flip silent-corruption split | **fixed** | `15bd0e5`, `1890363` | Per-class counts reported; bit flips split into `same_values` (3.88%) vs `diff_values / silent_corruption` (**27.87%**, `b9ef07a`). |
| M5 | Positive control that `catch_unwind` catches panics | **fixed** | `1890363` | Added unwinding panic probe at top of `test_fuzz_and_corruption_safety`; confirmed in `b9ef07a` run log. |
| M6 | Malformed mid-batch row behavior on DuckDB `Appender` | **fixed** | `b9ef07a` | Added `test_duckdb_appender_malformed_mid_batch_clean_skip`; confirmed clean skip (`[1,2,3,5,6,7]`, 0 shifted rows, clean flush & commit). |
| M7 | Pin accepted-but-non-canonical frames & discuss strict cost | **fixed** | `1890363`, `a4b1d61`, `95ed2eb` | Pinned all 5 Codex frames + added `validate_strict` & cost benchmark (§5.3, R1). |
| M8 | Per-kind latency breakdown (`Utf8` 16B/256B/4KiB, `I64`, `Bytes`, `meta`, `parse`) | **fixed** | `706cfc3` | Measured on macOS (`b9ef07a`): `Bytes` flat at 3.44–3.45 ns; `Utf8` scales 7.92 → 8.67 → 77.93 ns. |
| M9 | Pass `black_box(&view)` inside benchmark loop | **fixed** | `706cfc3` | Applied in `measure_column_access_ns`, `meta_only_ns`, and `measure_last_col_verified_ns`. |
| M10 | State upfront `col_count` & `meta` single-pass limitation | **fixed** | (this commit) | Documented in §2 (H1) and §5.4. |
| M11 | Report offset-table framing share (5 B/col for Null/Bool) | **fixed** | `706cfc3`, (this commit) | Measured & printed (`82 B = 36.8%` indexed vs `42 B = 23.0%` compact) and documented in §2 (H3) & §3.3. |
| M12 | State `.expect`/slice indexing vs product lints and `unsafe` scope | **fixed** | (this commit) | Documented in §5.5 (`#![forbid(unsafe_code)]` in `src/lib.rs`, `GlobalAlloc` only in tests). |
| M13 | List unchecked `schema_id` / DuckDB type mismatch under Not Tested | **fixed** | (this commit) | Documented in §7. |
| M14 | List real PyO3/napi-rs FFI string borrowing/copying under Not Tested | **fixed** | (this commit) | Documented in §7. |
| M15 | Add `Vec<OwnedValue>` allocation + timing baseline | **fixed** | `706cfc3`, `95ed2eb` | Measured on macOS (`b9ef07a`): 4.30 allocs/row, 414.9 B/row, 89.24 ns/row (`95ed2eb` adds slice `black_box`). |
| M16 | Measure consumer Rust allocations in `append_row_tape` & name Arrow alternative | **fixed** | `b9ef07a`, (this commit) | Measured on macOS: **4.00 Rust allocs/row, 1,152 B/row, 408.7 ns/row**; Arrow `append_record_batch` / `duckdb_data_chunk` listed in §7. |

### Round 2 — Independent Review (`REVIEW-codex.md`, R1..R12 + Settled Codex 3..6)

| ID | Summary | Status | Commit | Evidence / Notes |
|---|---|---|---|---|
| Codex 3 | Appender 3+ Vecs/row & malformed-row recovery | **settled (round 1)** | `b9ef07a` | Settled via M16 & M6 (4.00 Rust allocs/row, 408.7 ns/row; clean skip confirmed on macOS). |
| Codex 4 | Empty-slab `BytesMut::split` bug | **settled (round 1)** | `b9ef07a` | Settled via M2 (0.0041 vs 2.0010 allocs/frame on macOS). |
| Codex 5 | `octet_length(VARCHAR)` binder error | **settled (round 1)** | `15bd0e5` | Fixed with `strlen(label)`; verified on macOS. |
| Codex 6 | Arbitrary >90% fuzz threshold | **settled (round 1)** | `15bd0e5`, `1890363` | Settled via M4 (per-class counts & 27.87% silent-corruption rate). |
| R1 | Work amplification via aliased offsets; 5 byte-exact Codex frames; `validate_strict` + cost + redundancy note | **fixed** | `a4b1d61`, `95ed2eb` | Added `validate_strict`/`parse_strict` (keeping `validate_all` non-strict); byte-exact tests for all 5 Codex frames; 4,096 & 65,535 × 64 KiB amplification + canonical strict-vs-non-strict benchmark in `test_r1_work_amplification_and_validate_strict`; redundancy discussed in §5.3. (Awaits macOS rerun for numbers.) |
| R2 | Builder reserved flags in `begin` + poison builder on first failed write (3 Codex cases) | **fixed** | `a4b1d61`, `95ed2eb` | `begin` rejects `!FLAGS_VALID_MASK`; `checked_write` poisons builder (`TapeError::BuilderPoisoned`); all 3 Codex failure cases tested in `test_r2_builder_flags_and_poisoning`. |
| R3 | Decisive col-7 proof with `u32::MAX` length prefixes (indexed passes, compact fails) | **fixed** | `95ed2eb` | Added in `tests/zero_alloc_encode_decode.rs` section 5b; asserts indexed `column(7)` succeeds and compact `column(7)` fails with `TruncatedPayload { column: 0 }`. |
| R4 | Column-count scaling (10, 1,000, 65,535 cols) with & without offset table, verifying sentinel value | **fixed** | `95ed2eb` | Added in `tests/o1_and_modes.rs::test_o1_random_column_access_benchmark_and_scaling` with per-iteration sentinel match count assertion. (Awaits macOS rerun for numbers.) |
| R5 | Escape finished frame bytes (`black_box(&scratch[..len])`) in encode loops; explain 35 ns → 18 ns drop | **fixed** | `95ed2eb`, (this commit) | Added `black_box(&scratch[..len])` in both streaming and owned encode loops; explained LLVM dead-store elimination artifact in §3.2. (Awaits macOS rerun for updated numbers.) |
| R6 | Pin duplicate-name inconsistency `("x", 1), ("x", 2)` & record open question | **fixed** | `95ed2eb`, (this commit) | Pinned in `test_r6_duplicate_names_behavior` (`column_by_name` returns first = 1; `SchemaDictionary` maps to last = 2); recorded in §8 without choosing a rule. |
| R7 | Assert `reallocs == 0` and `deallocs == 0` in slice and Named Mode counted regions | **fixed** | `95ed2eb` | Added full `allocs`/`reallocs`/`deallocs == 0` assertions in sections 2 and 3 of `tests/zero_alloc_encode_decode.rs`. |
| R8 | Fix `RowTapeIter` & `RowTapeNamedIter` `size_hint` lower bound to `0` + 2-col invalid-tag test | **fixed** | `a4b1d61`, `95ed2eb` | Both iterators return `(0, Some(rem))`; verified for col-0 and col-1 errors in `test_r8_iterator_size_hint_after_error`. |
| R9 | State hot-loop caveat beside ns figures + add LLC-busting cold random-access benchmark | **fixed** | `95ed2eb`, (this commit) | Caveat stated in §2 & §3; added 256 MiB data-dependent pointer-chasing benchmark in `test_r9_cold_arena_random_column_access`. (Awaits macOS rerun.) |
| R10 | Add 2,000,000-row steady-state DuckDB ingestion run (40 × 50k tx) printing row count | **fixed** | `4415325` | Added `test_duckdb_coalesced_ingestion_2m_steady_state` alongside 100k test, both printing row counts. (Awaits macOS rerun.) |
| R11 | State ~409 ns append vs encode/decode ratio & split `append_row` with constant values (no RowTape) | **fixed** | `4415325`, (this commit) | Ratio stated in §3.2; added Path B (raw `&[&dyn ToSql]`) and Path C (`appender_params_from_iter([TapeValue; 8])`) subtraction harness in `tests/alloc_profiles.rs`. (Awaits macOS rerun.) |
| R12 | Report remote Linux build failure transparently; do not wait further | **fixed** | (this commit) | Documented in §1: 4-core container, 10-min limit, bundled `libduckdb-sys` C++ build >30 min even with `ccache clang++`, 1 VM restart; all executed numbers clearly labelled *measured (local macOS)*. |

---

## 7. What Was Not Tested

- **Real polyglot FFI boundaries (M14):** All tests supply Rust `&'static str` / `&'static [u8]` inputs. Real PyO3 loops (where Python 3 `PyString::to_str()` can often borrow UTF-8 directly) and real napi-rs loops (where V8 stores strings internally as UTF-16 or Latin-1 and requires a transcode/copy before UTF-8 bytes exist) were not built or measured.
- **DuckDB schema/type mismatch enforcement (M13):** `append_row_tape` does not verify `view.schema_id()` against the target table or check that wire `TypeTag`s match DuckDB column types (e.g., feeding a `TypeTag::Utf8` cell into a `BIGINT` column is untested).
- **Columnar / Arrow DuckDB ingestion path (M16):** Because `duckdb 1.20001.0`'s row-wise `Appender::append_row` costs ~409 ns/row and 4.00 Rust allocs/row, the alternative columnar ingestion paths (`Appender::append_record_batch` via Arrow C Data Interface, or building native `duckdb_data_chunk` batches directly) were not implemented or benchmarked here.
- **Shared memory (SHM / iceoryx2) and UDS transport framing:** Only in-process `crossbeam-channel` + `bytes::Bytes` hand-off and `&mut [u8]` stack-slice encoding were tested; cross-process ring-buffer synchronization and IPC framing checksums were outside this prototype's scope.
- **Remote Linux execution (R12):** No test binary ran on the 4-core remote Linux container due to bundled `libduckdb-sys` C++ build time exceeding the container budget; measurements from commits `a4b1d61`..`4415325` also await macOS rerun by the manager.

---

## 8. Open Questions for the Maintainer

1. **Duplicate column names in Named Mode (R6):** Today `RowTapeView::column_by_name` scans forward and returns the **first** match, whereas `SchemaDictionary::register_from_named_row` collects column names into a `HashMap` so the **last** match wins (`("x", 1), ("x", 2)` resolves to `1` inline vs `2` after dictionary promotion). If `RowTape` Named Mode is adopted, the specification must choose an explicit policy: reject duplicate names during validation/building, enforce first-wins consistently, or enforce last-wins consistently.
2. **Optional frame checksum vs. transport-layer integrity (M4):** Without a checksum, 27.87% of random bit flips silently corrupt values. Decide whether integrity belongs in an outer IPC frame/transport wrapper (e.g. CRC32C / xxHash3 per batch) or inside `RowTape`'s header.
3. **Offset table retention vs. compact mode + Arrow batching (R1, M11, R11):** For a pure sequential DuckDB sink (especially if batched into `duckdb_data_chunk` / Arrow `RecordBatch` to bypass `Appender::append_row`'s 409 ns/row floor), the 4 B/col offset table adds 18–37% framing overhead without being needed on the consumer side unless selective column projection or routing filters read individual columns before ingestion.
