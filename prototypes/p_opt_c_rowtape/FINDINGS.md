# Prototype r4 findings — Option C: custom binary `RowTape` row format

A findings-only spike. Nothing here is adopted, and this branch is never merged.

A remote builder (agy Neon, `gemini-4-neon-high`) wrote the code, the tests and the first draft of this file. The manager (Claude Code, on macOS) ran every commit, reviewed the code, corrected one test and wrote this version.

Labels used below:

- **measured (local macOS)**: produced on the manager's machine; the output is in `manager-runs/`.
- **read**: taken from source code or a report, not run.

There is no *measured (remote Linux)* figure, because no test ran on Linux (section 2).

## 1. Verdicts

| Claim in the prompt | Verdict | Evidence |
|---|---|---|
| Streaming `put_*` calls into a reusable buffer eliminate intermediate `Vec<String>` / `Vec<Value>` allocations | **Held**, on the Rust side | 0 allocations over 100,000 varied rows, against 4.30 per row for an owned-values baseline. No real PyO3 or napi-rs boundary was tested. |
| O(1) random access to any column | **Held** with the offset table, in the column index | Reading the last column takes 3.2 to 3.8 ns at 10, 1,000 and 65,535 columns. Without the table: 8 ns, about 600 ns, about 40 µs. |
| Access in about 5 to 15 ns | **Partly** | In a hot loop: 3 to 4 ns for fixed-width, bool and bytes; 9 to 10 ns for strings up to 256 B; about 81 ns for a 4 KiB string. Cold reads fail the claim: 129 to 145 ns for an integer and 167 to 226 ns for a 34 B string. |
| Zero-copy reads | **Held** for the view; **not** for the DuckDB hand-off | `Utf8` and `Bytes` values point into the frame. The `duckdb` crate's `append_row` then allocates 4 to 5 times per row in Rust. |
| Malformed bytes return `Err` and never panic | **Held**, with two limits | 0 panics in 20,000 seeded mutants. Limits: 27.87% of bit-flipped frames are accepted with changed values, and accepting aliased offsets allowed a validation blow-up until `validate_strict` was added. |
| 100,000 frames through a bounded channel into DuckDB, exact counts | **Held** | Eleven SQL aggregates equal the producer's own. 1.37 to 1.51 million rows/s with the test running alone. |
| "Ultra-compact wire size" | **Partly** | A `Null` or bool takes 0 payload bytes but 5 wire bytes with the offset table. Framing is 36.8% of a 223 B row with the table and 23.0% of a 183 B row without. |

What matters most for the decision:

1. **DuckDB's row appender costs more than the wire format.** `Appender::append_row` with no RowTape takes 187 to 197 ns per row. Parsing and decoding RowTape adds about 70 to 100 ns. Encoding takes about 18 ns. Any single-row format that feeds this API meets the same floor.
2. **Strict validation makes the offset table redundant.** Every offset can then be derived from the tags and lengths. The table costs 4 bytes per column per row and buys only fast access to one column of a wide row.
3. **The FFI claim behind this option is untested.** The spike shows that the Rust side of such a loop need not allocate. It does not show what a Python or JavaScript loop would cost.

## 2. Machines

**Local macOS, the source of every figure.** Apple M5 Pro, 18 cores (6 performance, 12 efficiency), 64 GB, macOS 26.4, `rustc 1.99.1`. The machine was shared with other prototype spikes, so each run file records the load average before and after.

**Remote Linux: nothing ran.** The builder's container had 4 cores (Xeon, 2.30 GHz) and 15 GiB of memory (**read**, from the builder's report). The library links `duckdb` with the `bundled` feature, so every test binary waits for DuckDB's C++ build, which never finished:

- an unthrottled build ended in an environment restart, with memory exhaustion suspected;
- a `-j 2` build hit the 10-minute command limit;
- builds with `ccache` and `clang++` hit the same limit;
- a detached build was still compiling when the manager stopped the wait.

The same build took 2 minutes 16 seconds on the M5 Pro. The consequence is a finding in itself: a crate on bundled DuckDB could not be tested in this remote environment as it stands. The builder therefore wrote every test without running it, and the manager ran each push.

**Two ways to run the tests.** The prompt's command runs the tests inside each binary in parallel, so timing tests disturb each other. Figures are given for that command (*default*, 6 runs) and, where it matters, for `--test-threads=1` (*serial*, 5 runs).

## 3. What was built

- `SPEC.md`: the wire format. It has the prompt's 16-byte header, then metadata, one tag byte per column, an optional `u32` offset table and the packed values. Positional and Named Mode are both supported.
- `src/builder.rs`: `RowTapeBuilder`, writing into `&mut Vec<u8>`, a fixed `&mut [u8]` or `&mut BytesMut`.
- `src/view.rs`: `RowTapeView`. `parse` checks the header and section bounds. `column(k)` validates one column lazily. `validate_all` checks every column for memory safety. `validate_strict` also requires canonical packing.
- `src/duckdb_bridge.rs`: feeds a view to `Appender::append_row` as borrowed values.
- `src/schema.rs`: an in-process dictionary from `schema_id` to column names and types.
- Five test binaries with fourteen tests.

Dependencies are the prompt's four only: `bytes 1.12.2`, `crossbeam-channel 0.5.17`, `duckdb 1.20001.0` and `tempfile 3.27.0`. `Cargo.lock` still lists 160 packages, mostly brought by `duckdb`.

## 4. Measurements

All are **measured (local macOS)** at commit `4c80563`, the last commit that changes code or tests, at a load average of about 3. "Median range" is the lowest to highest per-run median. To reproduce a row: `python3 manager-runs/summarise.py 'manager-runs/4c80563-macos-run*.txt'`.

### 4.1 Allocations

Counted with a `#[global_allocator]`. The counts are the same in every run. The counted region covers building, finishing, parsing, `column(7)` and a bit-exact check of every column. It excludes creating the 4 KB scratch buffer and the static inputs. A positive control shows that the counter sees an allocation.

| Workload | Rows | Allocations and reallocations per row |
|---|---:|---:|
| Positional, 10 columns, one reused 4 KB `Vec<u8>` | 100,000 | 0 |
| Positional, 4 columns, fixed `&mut [u8]` | 10,000 | 0 |
| Named Mode, 4 columns | 10,000 | 0 |
| Baseline: owned `String` / `Vec<u8>` per cell, then encode | 100,000 | 4.30 |
| Channel hand-off: write into a `BytesMut` slab, then split | 10,000 | 0.0041 |
| Path A: RowTape view into `append_row` | 10,000 | 5.00 |
| Path B: eight constant values into `append_row`, no RowTape | 10,000 | 4.00 |
| Path C: iterator of eight constant values, no RowTape | 10,000 | 4.00 |
| Path D: as C, but the iterator's `size_hint` lower bound is 0 | 10,000 | 5.00 |

- Zero allocations needs a buffer that is already large enough. A larger row makes the `Vec` grow; the fixed slice returns `BufferTooSmall`.
- Paths A to D count Rust allocations only, not DuckDB's own C++ allocations. The `duckdb` crate builds three `Vec`s per row before it binds anything (**read**, `append_parameter_row` in `src/appender/mod.rs`).
- Path D against C isolates one review fix. An iterator that can stop early on an error cannot promise its length, so the crate's `collect()` grows once more per row. That adds 19 to 52 ns per row.

### 4.2 Encode and decode, ns per row

Ten varied columns with 16 B of metadata. Decode runs over 100,000 different frames. These are hot-loop throughput figures, not latencies.

| Operation | Default: min / median range / max | Serial: median range |
|---|---|---|
| Streaming encode | 17.57 / 18.25–19.78 / 22.82 | 18.07–18.56 |
| Owned-values baseline, build and encode | 88.12 / 91.20–103.91 / 137.14 | 92.21–94.56 |
| Decode all 10 columns | 60.08 / 61.67–66.74 / 77.38 | 62.88–65.63 |
| `parse_validated` (memory safety only) | 41.73 / 43.00–46.45 / 57.89 | 43.57–45.76 |
| `parse_strict` (canonical packing too) | 41.23 / 42.17–44.78 / 52.47 | 41.67–44.37 |

- Streaming is about five times faster than the owned-values baseline.
- Strict validation has no measurable extra cost on ordinary rows.
- **Encode time depends on how the calling loop compiles.** The same row encode, written inline in a large test function, takes about 37 ns instead of 18. Making the compiler keep the frame bytes changes neither figure, so dropped writes do not explain it (`manager-runs/r5-inline-loop-experiment-macos.txt`). The cause was not established. Treat encode as 18 to 38 ns.

### 4.3 Column access in a hot loop, ns

The view is already parsed and the data is in cache. Reads overlap in the processor, so these are throughput figures.

| Read | Default: min / median range / max |
|---|---|
| `column(I64)` | 3.17 / 3.20–3.78 / 3.82 |
| `column(BoolTrue)` | 3.03 / 3.05–3.17 / 3.24 |
| `column(Bytes)`, 4 KiB | 3.25 / 3.35–3.51 / 3.96 |
| `column(Utf8)`, 16 B | 8.62 / 8.67–9.63 / 10.54 |
| `column(Utf8)`, 256 B | 8.34 / 8.64–10.07 / 11.25 |
| `column(Utf8)`, 4 KiB | 78.18 / 80.91–82.84 / 89.56 |
| `meta()` | 0.34 / 0.37–0.38 / 0.44 |

A string read is O(string length), because lazy validation checks the UTF-8 again on every call.

### 4.4 Is access O(1) in the column index?

Yes, with the offset table. Two assertions and one timing support this:

1. With invalid UTF-8 in columns 0..6, `column(7)` still reads correctly.
2. With the length prefixes of columns 0..6 set to `u32::MAX`, `column(7)` still reads correctly. Without the table, the same damage makes it fail. This rules out a reader that skips earlier columns by length.
3. Time to read the last column, with the value checked each time:

| Columns | With offset table, ns | Without, ns |
|---:|---|---|
| 10 | 3.37–3.51 | 7.93–8.39 |
| 1,000 | 3.30–3.80 | 544–632 |
| 65,535 | 3.24–3.50 | 38,435–44,907 |

### 4.5 Cold access, ns

Random reads across 1,248,537 frames in 256 MiB, where each position depends on the value just read:

| Read | Default: min / median range / max | Serial: median range |
|---|---|---|
| `parse` + integer column | 128.62 / 129.16–144.82 / 209.08 | 129.29–169.15 |
| `parse` + 34 B string column | 158.14 / 166.92–225.53 / 241.13 | 173.88–208.37 |

**Earlier figures of 43 to 46 ns and 73 to 80 ns for this test are wrong.** The compiler could replace the loaded value with an index it already knew, so the reads were not dependent. The manager found and fixed this at `4c80563`. Run files from earlier commits still contain the wrong lines.

Much of the cold cost is probably the memory access itself, which any format would pay. That share was not measured separately.

### 4.6 Wire size

| Row | Mean bytes | Framing |
|---|---:|---|
| 10 columns, offset table, 16 B metadata | 222.73 | 82 B (36.8%) |
| The same without the table | 182.73 | 42 B (23.0%) |
| 4 columns, Named Mode, offset table | 118.00 | not computed |
| 8 columns, offset table (the DuckDB test) | 133.00 | not computed |

### 4.7 Corruption

20,000 seeded mutants, with every read inside `catch_unwind`: **0 panics**. Hand-picked cases each assert the specific error. They cover truncated headers, bad magic, bad flags, bad lengths, bad tags, bad offsets and invalid UTF-8.

| Class | Trials | Accepted by `validate_all` | Accepted by `validate_strict` |
|---|---:|---:|---:|
| Truncations | 4,000 | 0 | 0 |
| 1 to 4 flipped bits in a valid frame | 6,000 | 1,905 (31.75%) | 1,773 (29.55%) |
| …of which the values changed | | **1,672 (27.87%)** | **1,551 (25.85%)** |
| Random bytes | 5,000 | 0 | 0 |
| Valid header, random body | 5,000 | 247 (4.94%) | 0 |

The format has no checksum, so strict validation barely reduces silent corruption. The strict column comes from a temporary copy of the test (`manager-runs/cold-dependency-and-strict-fuzz-experiments-macos.txt`); the committed test counts `validate_all` only.

### 4.8 Aliased offsets

`validate_all` accepts frames whose columns share, overlap or skip payload bytes. A small frame can therefore demand a great deal of work, with every string column pointing at one 64 KiB string:

| Columns | Frame | Bytes scanned | `validate_all` | `validate_strict` |
|---:|---:|---:|---|---|
| 4,096 | 86 KB | 268 MB (3,120×) | 4.04–4.18 ms | rejected in about 1 µs |
| 65,535 | 393 KB | 4.29 GB (10,922×) | 61.9–66.6 ms | rejected in 1.0–2.9 µs |

`validate_strict` was added in response. It rejects these frames and the reviewer's five small non-canonical ones. `validate_all` stays only so the difference can be measured.

### 4.9 DuckDB ingestion

The producer sends frames over a bounded channel (capacity 4,096) to a writer thread, which uses `append_row` in 50,000-row transactions on an on-disk file. The timer includes opening the database and creating the table. The file is then reopened and checked.

| Rows | Default, rows/s | Serial, rows/s |
|---:|---|---|
| 100,000 | 606,089–1,229,003 | 1,368,094–1,513,234 |
| 2,000,000 | 1,463,975–1,544,576 | 1,561,677–1,612,459 |

The 100,000-row run lasts about 70 ms alone, so prefer the 2,000,000-row figure. Under heavy load (load average 37 to 60) an earlier set fell to 369,203 and 708,935 rows/s.

Where the consumer's time goes, on one thread with an in-memory database:

| Path | Default: min / median range / max, ns per row |
|---|---|
| A: RowTape into `append_row` | 261.0 / 276.8–293.4 / 364.0 |
| B: `append_row` alone, constant values | 180.1 / 186.5–197.3 / 209.2 |
| C: constant values through an iterator | 150.1 / 162.5–185.0 / 294.0 |
| D: as C, with `size_hint` lower bound 0 | 183.7 / 190.8–224.6 / 226.5 |

Over the eleven runs, B is 65 to 74% of A, and A minus D is 68 to 101 ns.

**A malformed row is skipped cleanly.** With invalid UTF-8 in one column of a frame sent between good ones, `append_row` returns the error and the table holds exactly the six good rows. This works because the crate converts every cell before it binds any (**read**), so it depends on this crate version.

## 5. Deviations from the prompt

1. `parse` does not reject bad tags or bad UTF-8; `column(k)`, `parse_validated` and `parse_strict` do. The prompt's requirement 3 allows lazy validation, while its test 2 names `parse`. The test asserts both halves.
2. The builder is generic over its output (`RowTapeBuilder<'buf, S>`). It adds `put_timestamp_us` and the `put_named_*` methods, which the prompt's list lacks.
3. `ValueRef` does not implement `ToSql` in `duckdb 1.20001.0`. The bridge returns `ToSqlOutput::Borrowed(ValueRef)` instead.
4. `octet_length` does not accept `VARCHAR` in this DuckDB, so the check uses `strlen`.
5. Eleven tests were added to the prompt's three.
6. Timings are printed and never asserted.

## 6. Design facts the tests exposed

- **Not open-ended streaming.** The builder needs the column count and all the metadata before the first value.
- **A failed write must poison the builder.** As first written, `finish` could succeed after a failed write and produce a frame that the reader rejects or misreads. Fixed at `a4b1d61`.
- **Duplicate names are read inconsistently.** `column_by_name` returns the first match; the schema dictionary keeps the last. A test pins this, and the rule is left open.
- **The bridge checks neither `schema_id` nor column types** against the table.
- **`unsafe`:** none in the crate, which sets `#![forbid(unsafe_code)]`. The counting allocators in two test files need it.
- **Product lints:** `src/view.rs` has 7 `.expect(…)` calls, and the crate slices by index behind bounds checks. The product's lint tables reject both.

## 7. Not tested

- A real PyO3 or napi-rs boundary.
- Linux, x86_64 or any second machine.
- Shared memory, or any transport between processes.
- DuckDB's columnar paths (Arrow batches or data chunks), which avoid the per-row appender. This is the most useful next measurement.
- A frame whose types do not match the DuckDB table.
- Named Mode speed.
- Any other wire format beside this one.
- A coverage-guided fuzzer.

## 8. Open questions for the maintainer

1. Does integrity checking belong in the row format or in the transport around it?
2. Is the offset table worth 4 bytes per column per row for a sink that reads every column?
3. What is the rule for duplicate names in Named Mode?
4. Should single-row formats be judged through `Appender::append_row`, when the appender is about two thirds of the consumer's cost?

## 9. Review record

Round 1 was the manager's own read (`REVIEW-manager.md`, M1 to M16). Round 2 was an independent read-only review by Codex `gpt-6-astra` on `bf4e0a3` (`REVIEW-codex.md`, R1 to R12, with its full answer). The Codex review found no input that makes the reader panic. No second reviewer has seen the code added after `bf4e0a3`; the manager read the source changes and most of the later tests.

Two tests failed on their first run, at `bf4e0a3`. One had an arbitrary "more than 90% rejected" bar (89.24% were). The other used `octet_length` on a `VARCHAR`. Both were test defects, fixed at `15bd0e5`.

| Item | Finding | Outcome | Commit |
|---|---|---|---|
| M1 | Decode timing reused one frame | fixed | `706cfc3` |
| M2 | Producer split an empty slab: 2.001 allocations per frame | fixed: 0.0041 | `b9ef07a` |
| M3 | Lazy contract not asserted | fixed | `1890363` |
| M4 | One pooled fuzz figure | fixed: per class | `15bd0e5`, `1890363` |
| M5 | No control for `catch_unwind` | fixed | `1890363` |
| M6 | Appender state after a bad row unknown | fixed: clean skip | `b9ef07a` |
| M7 | Non-canonical frames accepted | fixed with R1 | `1890363`, `a4b1d61` |
| M8, M9 | One access figure; view visible to the optimiser | fixed | `706cfc3` |
| M10–M14 | Design limits and untested areas | stated in sections 6 and 7 | this file |
| M15 | No baseline | fixed | `706cfc3` |
| M16 | Appender allocations unmeasured | fixed | `b9ef07a` |
| R1 | Aliased offsets multiply validation work | fixed: `validate_strict` | `a4b1d61`, `95ed2eb` |
| R2 | Builder could finish a broken frame | fixed | `a4b1d61`, `95ed2eb` |
| R3 | Column-7 proof too weak | fixed: `u32::MAX` lengths | `95ed2eb` |
| R4 | Scaling never varied the column count | fixed | `95ed2eb` |
| R5 | Encode timing might drop writes | refuted by measurement | `95ed2eb` |
| R6 | Duplicate names | pinned; open question 3 | `95ed2eb` |
| R7 | Two regions did not assert reallocations | fixed | `95ed2eb` |
| R8 | Iterator `size_hint` promised too much | fixed; costs one reallocation per row | `a4b1d61`, `6a3a5f9` |
| R9 | No cold-access figure | added, then corrected (section 4.5) | `95ed2eb`, `4c80563` |
| R10 | DuckDB run too short | fixed: 2,000,000 rows | `4415325` |
| R11 | Appender cost not separated | fixed: paths A to D | `4415325`, `6a3a5f9` |
| R12 | No Linux run | stated in section 2 | this file |

The manager changed two conclusions in the builder's draft: the 18 ns encode figure is not an optimiser artefact (section 4.2), and the cold figures were wrong (section 4.5).

## 10. Test output on `4c80563`

Command: `cargo test --release --locked --no-fail-fast -- --nocapture`. This is the first of six default runs, without compile lines, blank lines and empty test sections. The `panicked` line is the `catch_unwind` positive control.

```text
# commit 4c80563 | Sat Dec 19 01:15:49 PST 2026 | Apple M5 Pro, 18 cores, macOS 26.4, rustc 1.99.1 (58cf8f9c3 2026-10-13) | load before: { 3.14 3.79 4.87 } | cargo test --release --locked --no-fail-fast -- --nocapture 
     Running tests/alloc_profiles.rs (target/release/deps/alloc_profiles-c8b29c0cfca283b3)
=== test_producer_and_consumer_alloc_profiles (M2, M16, R8 & R11) ===
M2 Producer BytesMut slab (64 KiB, write-then-split, 10000 frames, 133.00 B/frame): allocs=41, reallocs=0, total=0.0041 allocs/frame, 131.16 B/frame
M2 Contrast (buggy split-before-write, 1000 frames): allocs=2001, reallocs=0, total=2.0010 allocs/frame
M16/R11 Path A — append_row_tape (RowTape + iter, size_hint=(0,Some(8)), 10000 rows x 5 runs): allocs=30000, reallocs=20000, total=5.00 Rust allocs/row (1280.0 B/row) | min=274.4, median=277.4, max=364.0 ns/row
R11 Path B — raw append_row(&[&dyn ToSql], NO RowTape, 10000 rows x 5 runs): allocs=30000, reallocs=10000, total=4.00 Rust allocs/row (960.0 B/row) | min=189.3, median=197.3, max=204.1 ns/row
R11 Path C — appender_params_from_iter([TapeValue; 8], size_hint=(8,Some(8))): allocs=30000, reallocs=10000, total=4.00 Rust allocs/row (1088.0 B/row) | min=159.7, median=165.0, max=176.5 ns/row
R8/M16 Path D — ZeroLowerHintIter([TapeValue; 8], size_hint=(0,Some(8))):      allocs=30000, reallocs=20000, total=5.00 Rust allocs/row (1184.0 B/row) | min=194.5, median=196.6, max=205.5 ns/row
R8 A/B delta (Path D - Path C): +0 allocs, +10000 reallocs (+1.00 ops/row, +96.0 B/row, +31.5 ns/row)
R11 Attribution at median: DuckDB raw append_row floor (B) = 197.3 ns (71.1%), RowTape parse+decode over D (A - D) = 80.8 ns (29.1%), total RowTape+iter over raw slice (A - B) = 80.0 ns (28.9%)
test test_producer_and_consumer_alloc_profiles ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.27s
     Running tests/corruption_and_fuzz.rs (target/release/deps/corruption_and_fuzz-c7d9b7cc8e8edbe6)
test test_non_canonical_accepted_frames ... ok
=== test_r1_work_amplification_and_validate_strict ===
test test_r2_builder_flags_and_poisoning ... ok
test test_r8_iterator_size_hint_after_error ... ok
thread 'test_fuzz_and_corruption_safety' (766537811) panicked at tests/corruption_and_fuzz.rs:180:9:
catch_unwind positive control
=== test_fuzz_and_corruption_safety ===
PRNG seed: 0x524f575441504501 | Total trials: 20000 | Panics: 0
  random_truncations:    rejected=4000/4000 | silent_accept=0 (0.00%)
  random_bit_flips:      rejected=4095/6000 | silent_accept=1905 (31.75%) [same_values=233 (3.88%), diff_values/silent_corruption=1672 (27.87%)]
  random_bytes:          rejected=5000/5000 | silent_accept=0 (0.00%)
  header_valid_random:   rejected=4753/5000 | silent_accept=247 (4.94%)
  TOTAL:                 rejected=17848/20000 | silent_accept=2152 (10.76%)
test test_fuzz_and_corruption_safety ... ok
Aliased UTF-8 (4096 cols -> 1x 64 KiB str): frame=86036 B, validate_all scanned=268435456 B (3120x amp) in 4.11 ms | validate_strict rejected in 1.04 us
Aliased UTF-8 (65535 cols -> 1x 64 KiB str): frame=393231 B, validate_all scanned=4294901760 B (10922x amp) in 65.42 ms | validate_strict rejected in 1.17 us
Canonical 10-col rows (5 runs x 100k): parse_validated min=43.54, median=46.45, max=56.26 ns/row | parse_strict min=44.43, median=44.78, max=52.47 ns/row
test test_r1_work_amplification_and_validate_strict ... ok
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s
     Running tests/duckdb_ingestion.rs (target/release/deps/duckdb_ingestion-673e21ad56dac0a2)
=== test_duckdb_appender_malformed_mid_batch_clean_skip (M6) ===
Malformed row 4 error returned: invalid UTF-8 in column 4 at byte 0
Result after flush + commit: clean skip confirmed; persisted row_ids=[1, 2, 3, 5, 6, 7] (0 shifted/partial rows)
test test_duckdb_appender_malformed_mid_batch_clean_skip ... ok
=== test_duckdb_coalesced_ingestion (100k rows) ===
Rows ingested: 100000 across 2 transactions (50000 rows/tx) via bounded channel (cap=4096)
Wire bytes sent: 13300000 bytes (133.00 B/row)
On-disk .duckdb size: 1585152 bytes
End-to-end (100000 rows): wall=0.165 s | Throughput: 606089 rows/sec (76.88 MiB/sec wire)
test test_duckdb_coalesced_ingestion ... ok
=== test_duckdb_coalesced_ingestion_2m_steady_state (2M rows, R10) ===
Rows ingested: 2000000 across 40 transactions (50000 rows/tx) via bounded channel (cap=4096)
Wire bytes sent: 266000000 bytes (133.00 B/row)
On-disk .duckdb size: 24391680 bytes
End-to-end (2000000 rows): wall=1.366 s | Throughput: 1463975 rows/sec (185.69 MiB/sec wire)
test test_duckdb_coalesced_ingestion_2m_steady_state ... ok
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.38s
     Running tests/o1_and_modes.rs (target/release/deps/o1_and_modes-bfa4fa0708b3a019)
test test_r6_duplicate_names_behavior ... ok
test test_named_mode_schema_dictionary_and_slice_bounds ... ok
=== test_r9_cold_arena_random_column_access ===
Cold arena: 256.0 MiB (1248537 frames x 215 B) | 5 runs x 200000 data-dependent random lookups
  Cold parse + column(0) I64:       min=130.85 ns, median=133.31 ns, max=197.23 ns
  Cold parse + column(7) Utf8 34 B: min=178.65 ns, median=212.94 ns, max=214.62 ns
test test_r9_cold_arena_random_column_access ... ok
=== test_o1_random_column_access_benchmark_and_scaling ===
Available CPU cores: 18 | Hot-loop runs: 9 x 500000 (black_box(&view), index, output)
  RowTapeView::parse() alone:                            min=    0.71 ns, median=    0.72 ns, max=    0.82 ns
  view.meta() alone:                                     min=    0.34 ns, median=    0.37 ns, max=    0.38 ns
  view.column(I64) [8 B fixed]:                          min=    3.24 ns, median=    3.26 ns, max=    3.31 ns
  view.column(BoolTrue) [0 B payload]:                   min=    3.05 ns, median=    3.07 ns, max=    3.10 ns
  view.column(Bytes 16 B):                               min=    3.19 ns, median=    3.37 ns, max=    3.43 ns
  view.column(Bytes 256 B):                              min=    3.22 ns, median=    3.41 ns, max=    3.43 ns
  view.column(Bytes 4 KiB):                              min=    3.25 ns, median=    3.35 ns, max=    3.43 ns
  view.column(Utf8 16 B)   [lazy UTF-8 check]:           min=    8.71 ns, median=    9.28 ns, max=    9.71 ns
  view.column(Utf8 256 B)  [lazy UTF-8 check]:           min=    8.34 ns, median=    8.64 ns, max=    8.73 ns
  view.column(Utf8 4 KiB)  [lazy UTF-8 check]:           min=   78.33 ns, median=   80.96 ns, max=   82.13 ns
  Varying cols (non-UTF8: i64/f64/ts/bool/null/bytes):   min=    3.33 ns, median=    3.92 ns, max=    4.01 ns
  Varying cols (incl. short lazy UTF-8):                 min=    3.86 ns, median=    4.44 ns, max=    4.52 ns
  Payload-size scaling col(7/9) 8B prefix (184 B):       min=    2.99 ns, median=    3.08 ns, max=    3.24 ns
  Payload-size scaling col(7/9) 64KiB prefix (458880 B): min=    3.02 ns, median=    3.22 ns, max=    3.24 ns
R4 Column-count scaling (reading last column, sentinel verified every iter, 5 runs):
    10 cols    indexed (102 B, 200k iters):              min=    3.32 ns, median=    3.37 ns, max=    3.43 ns
    10 cols    compact (62 B, 200k iters):               min=    8.29 ns, median=    8.39 ns, max=    8.68 ns
    1,000 cols indexed (7692 B, 200k iters):             min=    3.39 ns, median=    3.41 ns, max=    3.41 ns
    1,000 cols compact (3692 B, 20k iters):              min=  596.02 ns, median=  618.03 ns, max=  691.80 ns
    65,535 cols indexed (502463 B, 200k iters):          min=    3.17 ns, median=    3.24 ns, max=    3.40 ns
    65,535 cols compact (240323 B, 1k iters):            min=35977.25 ns, median=39133.75 ns, max=39454.00 ns
test test_o1_random_column_access_benchmark_and_scaling ... ok
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.86s
     Running tests/zero_alloc_encode_decode.rs (target/release/deps/zero_alloc_encode_decode-ca201d61fd8170c0)
=== test_zero_heap_alloc_streaming_encode_decode ===
Rows tested: 100000 (10 columns, 16-byte meta, mixed nulls/bools/i64/f64/ts/utf8/bytes)
Counted-region heap allocations (100k Vec<u8> streaming encode+decode): allocs=0, reallocs=0, deallocs=0, bytes=0
Counted-region heap allocations (10k &mut [u8] encode+decode): allocs=0, reallocs=0, deallocs=0
Counted-region heap allocations (10k Named Mode encode+decode): allocs=0, reallocs=0, deallocs=0
M15 Baseline Vec<OwnedValue> (100k rows): allocs=429761 (4.30/row), deallocs=429761, bytes=41490480 (414.9 B/row)
Mean wire size (10-col positional, w/ offset table): 222.73 B/row (framing header+meta+tags+offsets = 82 B = 36.8%)
Mean wire size (10-col positional, compact no-offset): 182.73 B/row (framing header+meta+tags = 42 B = 23.0%, saves 40.00 B/row)
Mean wire size (4-col named mode, w/ offset table):  118.00 B/row
Streaming encode ns/row (5 runs x 100k varied):         min=18.35, median=19.78, max=22.82
Owned Vec<OwnedValue> build+encode ns/row (M15, 5x100k): min=93.87, median=96.76, max=137.14 (4.89x slower at median)
Full 10-col decode ns/row across 100k arena (M1, 5x100k): min=63.51, median=64.81, max=76.42
Parse + column(7) UTF-8 across 100k arena (M1, 5x100k):   min=15.95, median=16.24, max=17.28
Parse + column(0) I64 across 100k arena (M1, 5x100k):     min=6.66, median=6.70, max=7.20
test test_zero_heap_alloc_streaming_encode_decode ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s
# exit 0 | Sat Dec 19 01:15:52 PST 2026 | load after: { 3.14 3.79 4.87 }
```
