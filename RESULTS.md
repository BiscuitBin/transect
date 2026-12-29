# Experiment Results

Environment for all remote Linux runs: `Linux devbox 6.18.65 x86_64`, `Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 cores, 15 GiB RAM, `rustc 1.99.1 (58cf8f9c3 2026-10-13)`. Every raw log was recorded via `scripts/run_logged.sh` and committed unedited under `logs/`.

---

## Card k07: alignment of Arrow data written by JavaScript, and a Node binding's lints

### Answers

- **Part A (start address multiple of 64, `addr % 64 == 0`):** Only **10 of the 27** decimal tables decode (Shape 1: 0/9, Shape 2: 5/9, Shape 3: 5/9) and **17 of the 27** are rejected, all with `Invalid argument error: Misaligned buffers[0] in array of type Decimal128(20, 2), offset from expected alignment of 16 by 8`. The non-decimal table (`no_decimal`) is **accepted** (1/1).
- **Part B (start address `+8` and `+1` mod 64):** At `+8` (`addr % 64 == 8`), **17 of the 27** decimal tables decode (Shape 1: 9/9, Shape 2: 4/9, Shape 3: 4/9) and **10** are rejected (the exact complement of Part A, with the same `Decimal128(20, 2)` 16-byte alignment error), while `no_decimal` is still **accepted** (1/1). At `+1` (`addr % 64 == 1`), **0 of 28** tables decode (0/27 decimal, 0/1 non-decimal); every table is rejected on its first fixed-width buffer (`Decimal128(20, 2)` for Shape 1, `Int32` for Shape 2, `Utf8` offsets for Shape 3 and `no_decimal`).
- **Zero-copy & source cause:** For every accepted table across A and B, **100% of decoded buffers lie inside the original input memory** (`out_of_range=0`, `zero_len=0`). `apache-arrow` JS `21.2.0` pads IPC message headers and body buffers only to **8 bytes** (`ipc/writer.mjs:180,185,303`), whereas `arrow-rs` `60.2.0` validates each fixed-width buffer's runtime address `buffer.as_ptr().align_offset(*alignment)` against `mem::align_of::<T>()` (`16` bytes for `Decimal128` via `i128`, `8` for `Float64`, `4` for `Int32` and `Utf8` offsets) in `arrow-data-60.2.0/src/data.rs:1027-1034`.
- **Part C (`napi =3.17.0` with `napi8` / no default features, `napi-derive =3.8.0`, trivial `#[napi]` function):** Does **not** compile under `forbid(unsafe_code)` (**3 errors**, all `error[E0453]: allow(unsafe_code) incompatible with previous forbid` from `$crate::__ctor_parse_impl` expanded by `#[napi]`). **Compiles cleanly** under `deny(unsafe_code)` (**0 errors**).

### Numbers and log citations

Primary clean-commit log: `logs/k07/04_clean_run.log` (commit `070a71f`, `dirty_files=0`). Initial runs before commit (`logs/k07/01_generate_streams.log`, `logs/k07/02_run_all.log`) produced identical results. Part C doubt checks: `logs/k07/03_part_c_doubt_checks.log`.

#### Parts A & B: Accepted / rejected counts by start address and shape

| Start offset (`addr % 64`) | Shape | Accepted | Rejected | Zero-copy (`out_of_range`) | Log citation |
|---|---|---:|---:|---|---|
| `0` (Part A) | Shape 1 (`Decimal128`) | 0 | 9 | n/a | `logs/k07/04_clean_run.log:63-71,150` |
| `0` (Part A) | Shape 2 (`Int32`, `Decimal128`) | 5 | 4 | 0 out of range (all 5) | `logs/k07/04_clean_run.log:72-80,151` |
| `0` (Part A) | Shape 3 (`Utf8`, `Decimal128`) | 5 | 4 | 0 out of range (all 5) | `logs/k07/04_clean_run.log:81-89,152` |
| `0` (Part A) | **27 decimal tables total** | **10** | **17** | 0 out of range (all 10) | `logs/k07/04_clean_run.log:154` |
| `0` (Part A) | `no_decimal` (`Utf8`, `Float64`, `Int32`) | 1 | 0 | 0 out of range (`in_range=7`) | `logs/k07/04_clean_run.log:90,153` |
| `8` (Part B) | Shape 1 (`Decimal128`) | 9 | 0 | 0 out of range (all 9) | `logs/k07/04_clean_run.log:91-99,156` |
| `8` (Part B) | Shape 2 (`Int32`, `Decimal128`) | 4 | 5 | 0 out of range (all 4) | `logs/k07/04_clean_run.log:100-108,157` |
| `8` (Part B) | Shape 3 (`Utf8`, `Decimal128`) | 4 | 5 | 0 out of range (all 4) | `logs/k07/04_clean_run.log:109-117,158` |
| `8` (Part B) | **27 decimal tables total** | **17** | **10** | 0 out of range (all 17) | `logs/k07/04_clean_run.log:160` |
| `8` (Part B) | `no_decimal` (`Utf8`, `Float64`, `Int32`) | 1 | 0 | 0 out of range (`in_range=7`) | `logs/k07/04_clean_run.log:118,159` |
| `1` (Part B) | Shape 1 (`Decimal128`) | 0 | 9 | n/a | `logs/k07/04_clean_run.log:119-127,162` |
| `1` (Part B) | Shape 2 (`Int32`, `Decimal128`) | 0 | 9 | n/a | `logs/k07/04_clean_run.log:128-136,163` |
| `1` (Part B) | Shape 3 (`Utf8`, `Decimal128`) | 0 | 9 | n/a | `logs/k07/04_clean_run.log:137-145,164` |
| `1` (Part B) | **27 decimal tables total** | **0** | **27** | n/a | `logs/k07/04_clean_run.log:166` |
| `1` (Part B) | `no_decimal` (`Utf8`, `Float64`, `Int32`) | 0 | 1 | n/a | `logs/k07/04_clean_run.log:146,165` |

#### Parts A & B: Exact list of rejected tables and messages

- **Offset `0` (`logs/k07/04_clean_run.log:155`, 17 tables):**
  - Shape 1 (9): `shape1_rows01`, `shape1_rows02`, `shape1_rows03`, `shape1_rows04`, `shape1_rows05`, `shape1_rows07`, `shape1_rows09`, `shape1_rows16`, `shape1_rows17` (`lines 63-71`)
  - Shape 2 (4): `shape2_rows03`, `shape2_rows04`, `shape2_rows07`, `shape2_rows16` (`lines 74,75,77,79`)
  - Shape 3 (4): `shape3_rows05`, `shape3_rows07`, `shape3_rows09`, `shape3_rows17` (`lines 85,86,87,89`)
  - Message (all 17): `Invalid argument error: Misaligned buffers[0] in array of type Decimal128(20, 2), offset from expected alignment of 16 by 8`
- **Offset `8` (`logs/k07/04_clean_run.log:161`, 10 tables):**
  - Shape 2 (5): `shape2_rows01`, `shape2_rows02`, `shape2_rows05`, `shape2_rows09`, `shape2_rows17` (`lines 100,101,104,106,108`)
  - Shape 3 (5): `shape3_rows01`, `shape3_rows02`, `shape3_rows03`, `shape3_rows04`, `shape3_rows16` (`lines 109-112,116`)
  - Message (all 10): `Invalid argument error: Misaligned buffers[0] in array of type Decimal128(20, 2), offset from expected alignment of 16 by 8`
- **Offset `1` (`logs/k07/04_clean_run.log:167`, all 28 tables):**
  - Shape 1 (9, `lines 119-127`): `Invalid argument error: Misaligned buffers[0] in array of type Decimal128(20, 2), offset from expected alignment of 16 by 7` (because `280 + 1 = 281`, `align_offset(16) = 7`, `min(7, 9) = 7`).
  - Shape 2 (9, `lines 128-136`): `Invalid argument error: Misaligned buffers[0] in array of type Int32, offset from expected alignment of 4 by 1`.
  - Shape 3 (9, `lines 137-145`) and `no_decimal` (1, `line 146`): `Invalid argument error: Misaligned buffers[0] in array of type Utf8, offset from expected alignment of 4 by 1`.
- **Stream hashes:** All 28 streams are committed under `k07/streams/` with SHA-256 hashes in `k07/streams/manifest.json` and logged in `logs/k07/01_generate_streams.log:12-39` and `logs/k07/04_clean_run.log:15-45` (freshly regenerated streams matched committed files byte-for-byte via `diff -r`).

#### Source locations of the alignment check (`arrow-* =60.2.0`)

- `arrow-ipc-60.2.0/src/reader/stream.rs:93-96` (`StreamDecoder::with_require_alignment`) stores `self.require_alignment`, and `stream.rs:251` passes `.with_require_alignment(self.require_alignment)` into `RecordBatchDecoder`.
- `arrow-ipc-60.2.0/src/reader.rs:292` (`RecordBatchDecoder::create_array_from_builder`) calls `builder.align_buffers(!self.require_alignment)`. When `require_alignment` is `true`, `align_buffers` is `false`, so `ArrayDataBuilder::build` (`arrow-data-60.2.0/src/data.rs:2476-2482`) skips `data.align_buffers()` (which would copy misaligned buffers, `data.rs:958-970`) and goes straight to `data.validate_data()?` (`data.rs:2481`).
- **The check itself:** `arrow-data-60.2.0/src/data.rs:1009-1035` (`ArrayData::validate_data`). For every `BufferSpec::FixedWidth { byte_width, alignment }` (`lines 1011-1014`), line **1027** checks `let align_offset = buffer.as_ptr().align_offset(*alignment);` against the **raw memory address of the buffer** (`buffer.as_ptr()`) and returns `ArrowError::InvalidArgumentError` on **lines 1028-1034** when `align_offset != 0`.
- **What `alignment` is checked against:** `arrow-data-60.2.0/src/data.rs:1991-2152` (`layout`, `DataTypeLayout::new_fixed_width<T>`, `DataTypeLayout::new_binary<T>`): `alignment: mem::align_of::<T>()` (`lines 2108, 2144`). Specifically:
  - `DataType::Decimal128(_, _)` (`data.rs:2031`) -> `i128` -> **16 bytes**.
  - `DataType::Float64` (`data.rs:2017`) -> `f64` -> **8 bytes**.
  - `DataType::Int32` (`data.rs:2009`) -> `i32` -> **4 bytes**.
  - `DataType::Utf8` (`data.rs:2046`) -> `new_binary::<i32>()` -> offsets buffer `i32` (**4 bytes**), values buffer `VariableWidth` (unchecked).
- **Why JS streams fail at offset 0:** `apache-arrow` `21.2.0` (`ipc/writer.mjs:180,185,303`) aligns both metadata prefixes and body buffers to **8 bytes**, not 16 or 64. For Shape 1, `body_start = 280` (`280 % 16 = 8`, `logs/k07/04_clean_run.log:174`), so `Decimal128` buffers sit at `8 mod 16` for all 9 row counts; in Shapes 2 and 3, the preceding `Int32`/`Utf8` padded lengths toggle the `Decimal128` buffer between `0 mod 16` and `8 mod 16` (`lines 201-253`).

#### Part C: `napi =3.17.0` + `napi-derive =3.8.0` under `unsafe_code` lints

| Lint level | Compiles? | Errors | Log citation |
|---|---|---:|---|
| `#![forbid(unsafe_code)]` (`cargo check`) | **No** | 3 | `logs/k07/04_clean_run.log:263-278` |
| `#![deny(unsafe_code)]` (`cargo check`) | **Yes** | 0 | `logs/k07/04_clean_run.log:279-282` |
| `#![forbid(unsafe_code)]` (`cargo build --lib`) | **No** | 3 | `logs/k07/03_part_c_doubt_checks.log:37-52` |
| `#![deny(unsafe_code)]` (`cargo build --lib`) | **Yes** | 0 | `logs/k07/03_part_c_doubt_checks.log:53-56` |
| `cargo rustc --lib -- -F unsafe_code` | **No** | 3 | `logs/k07/03_part_c_doubt_checks.log:71-84` |
| `cargo rustc --lib -- -D unsafe_code` | **Yes** | 0 | `logs/k07/03_part_c_doubt_checks.log:85-88` |

First error under `forbid(unsafe_code)` (`logs/k07/04_clean_run.log:265-277`; `--message-format=json` in `logs/k07/03_part_c_doubt_checks.log:59-61` confirms all 3 errors are identical `E0453` diagnostics emitted by `ctor`'s `#[allow(unsafe_code)]` attributes inside `$crate::__ctor_parse_impl`):

```text
error[E0453]: allow(unsafe_code) incompatible with previous forbid
 --> src/lib.rs:6:1
  |
1 | #![cfg_attr(feature = "lint-forbid", forbid(unsafe_code))]
  |                                             ----------- `forbid` level set here
...
6 | #[napi]
  | ^^^^^^^ overruled by previous forbid
  |
  = note: this error originates in the macro `$crate::__ctor_parse_impl` which comes from the expansion of the attribute macro `napi` (in Nightly builds, run with -Z macro-backtrace for more info)

For more information about this error, try `rustc --explain E0453`.
error: could not compile `k07_napi_lint` (lib) due to 3 previous errors
```

### Controls and what they showed

- **Parts A & B negative control (`with_require_alignment(false)`):** All **84/84** cases (28 tables × 3 offsets) decoded cleanly and passed full value/null verification (`logs/k07/04_clean_run.log:54`), proving every JS stream is valid Arrow IPC and rejections in A/B are caused solely by alignment enforcement.
- **Parts A & B positive control (Rust `StreamWriter`, Shape 2, 5 rows):** Accepted zero-copy at offset `0` (`in_range=3, out_of_range=0`, `line 58`), rejected at offset `8` on `Decimal128(20, 2)` (`line 59`), and rejected at offset `1` on `Int32` (`line 60`), proving our custom allocation wrapper places bytes at the exact chosen address mod 64 and `with_require_alignment(true)` enforces alignment against it.
- **Doubt checks (Parts A & B):** Second independent heap allocation had `0` mismatches (`line 147`); `Buffer::slice_with_length` vs `Buffer::from_custom_allocation` had `0` differences across all 84 cases (`line 170`).
- **Part C negative control (no lint):** Compiled with `exit_code=0`, 0 errors (`logs/k07/04_clean_run.log:259-262`).
- **Part C positive controls (`deliberate-unsafe` adding `unsafe { 0 }` in user code):** Failed under `forbid(unsafe_code)` with **4 errors** (the 3 macro `E0453` errors + 1 `usage of an unsafe block`, `lines 283-319`, JSON at `03_part_c_doubt_checks.log:64-67`) and failed under `deny(unsafe_code)` with **1 error** (`usage of an unsafe block`, `lines 320-344`, JSON at `03_part_c_doubt_checks.log:69`), proving both lint levels were active and enforced.

### What could still make this wrong

- **Platform ABI alignment of `i128`:** On `x86_64-unknown-linux-gnu` and `aarch64-apple-darwin` under Rust 1.99.1, `align_of::<i128>()` is 16; on architectures where `align_of::<i128>()` differs (none of the target platforms here), acceptance would differ.
- **Part C `#[napi]` item variety:** Only a trivial free function `pub fn add_one(x: i32) -> i32` was tested, as specified. Other `#[napi]` constructs (structs, classes, async functions, `#[module_exports]`, or `compat-mode`) could expand differently under `deny(unsafe_code)`. Also, `k07_napi_lint` was verified on Linux (`x86_64`) where `ctor` selects its ELF `.init_array` macro arm; macOS (`Mach-O`) expands a different `ctor` arm, which the coordinator's Mac run will verify directly.

### Choices the card left open

- `no_decimal` table contents: 5 rows of `s: Utf8` (`["row-0", null, "row-2", "row-3", null]`), `f: Float64` (`[1.5, 2.5, null, 4.5, 5.5]`), `i: Int32` (`[10, null, 30, 40, 50]`).
- Field names for the 27 decimal tables: `dec` (Shape 1), `idx` + `dec` (Shape 2), `label` + `dec` (Shape 3). (Changing field name lengths changes FlatBuffers `Schema`/`RecordBatch` metadata size by multiples of 8 bytes, which could shift `body_start % 16` by 8 — flipping which shapes/row-counts pass at offset 0 vs offset 8, though the underlying 8-vs-16 byte alignment mismatch holds regardless.)
- Passing bytes from Node to Rust via committed `.ipc` files in `k07/streams/` (and regenerated in `$TMPDIR` during `./k07/run.sh`) and wrapping them via `Buffer::from_custom_allocation` (cross-checked against `Buffer::slice_with_length`).
- Rust edition `2024` for `k07/napi_lint` (default in Rust 1.99.1; also verified `edition = "2021"` and `[lints.rust]` gave identical results).

### Changes after seeing data

- After observing `cargo check --features lint-forbid` print 1 human error block while reporting `due to 3 previous errors` and `lint-deny` pass cleanly, added a logged doubt-check run (`logs/k07/03_part_c_doubt_checks.log`) covering `cargo build --lib`, `--message-format=json` (confirming all 3 errors are `E0453`), and `cargo rustc --lib -- -F/-D unsafe_code`, plus verified `edition = "2021"` and `[lints.rust]` in a scratch copy.
- Ran an additional clean-commit verification (`logs/k07/04_clean_run.log`) after committing `k07/` so the primary log has `dirty_files=0`. All earlier logs (`01`–`03`) are retained and committed.

### What we did not do

- Did not test `Decimal256`, `FixedSizeBinary`, or IPC compression/file format (only IPC stream format and the specified types).
- Did not execute `k07/run.sh` on macOS (Apple silicon); prepared `./k07/run.sh` in `MAC.md` for the coordinator.

---

## Card k12: stopping a group of tasks when one fails

### Answers

- **Part A (`JoinSet::shutdown().await`):** Shutdown returns in ~32 ms from task release (error: min `31.012 ms`, median `31.979 ms`, max `32.385 ms`; panic: min `30.938 ms`, median `32.041 ms`, max `32.463 ms` — i.e., ~1–2 ms after the 30 ms failing task fires). **0 guards** remain held when `shutdown().await` returns in all 100 runs (50 error + 50 panic), and **none** of the four sleeping tasks ran to its end (`0/200` task-runs).
- **Part B (dropping `JoinSet` without awaiting `shutdown()`):** Some guard was still held immediately after `drop(set)` in **350/350 error trials** (all 4 remaining guards still held in every trial) and **350/350 panic trials** (4 held in 349 trials, 3 held in 1 trial). The guards reach zero asynchronously on the worker threads after a short sub-millisecond delay when the parent yields immediately (error: min `0.0683 ms`, median `0.1190 ms`, max `0.7938 ms`; panic: min `0.0269 ms`, median `0.1146 ms`, max `1.1486 ms`), or after > 2 ms if the parent keeps a worker thread busy synchronously for 2 ms after `drop(set)`.
- **Part C (further task started with plain `tokio::spawn`):** The further task was **still running when `JoinSet::shutdown().await` returned in 60/60 runs** (30/30 error, 30/30 panic), even though all 5 `JoinSet` guards had already dropped (`0` held). It continued running to completion (all 10 × 50 ms sleeps) for **median `480.582 ms`** (min `478.313 ms`, max `483.614 ms`) after shutdown in error runs and **median `481.078 ms`** (min `479.327 ms`, max `485.037 ms`) in panic runs.

### Numbers and log citations

All runs in `logs/k12/01_run_all.log` (commit `0660ccf`, `dirty_files=0`, `debug_assertions=true`, `multi_thread worker_threads=2`, `lines 1-16`).

| Part / Variant | Runs / Trials | Metric | Value | Log citation |
|---|---:|---|---|---|
| Part A (error) | 50 | Release-to-shutdown time (min / median / max) | `31.012` / `31.979` / `32.385` ms | `logs/k12/01_run_all.log:83` |
| Part A (error) | 50 | Guards held at return; workers completed | `0` (max `0`); `0` | `logs/k12/01_run_all.log:83` |
| Part A (panic) | 50 | Release-to-shutdown time (min / median / max) | `30.938` / `32.041` / `32.463` ms | `logs/k12/01_run_all.log:134` |
| Part A (panic) | 50 | Guards held at return; workers completed | `0` (max `0`); `0` | `logs/k12/01_run_all.log:134` |
| Part B (error) | 350 | Trials with guard held right after `drop(set)` | `350 / 350` (`[0,0,0,0,350,0]`, all 4 held) | `logs/k12/01_run_all.log:487` |
| Part B (error) | 350 | Delay until count == 0 (min / median / max) | `0.0683` / `0.1190` / `0.7938` ms (`68.3` / `119.0` / `793.8` µs) | `logs/k12/01_run_all.log:487-488` |
| Part B (panic) | 350 | Trials with guard held right after `drop(set)` | `350 / 350` (`[0,0,0,1,349,0]`; trial 106 had `3` held) | `logs/k12/01_run_all.log:594,839` |
| Part B (panic) | 350 | Delay until count == 0 (min / median / max) | `0.0269` / `0.1146` / `1.1486` ms (`26.9` / `114.6` / `1148.6` µs) | `logs/k12/01_run_all.log:839-840` |
| Part C (error) | 30 | Release-to-shutdown time (min / median / max) | `30.901` / `32.129` / `32.845` ms (`joinset_held=0`) | `logs/k12/01_run_all.log:873` |
| Part C (error) | 30 | Detached task still running; completed | `30 / 30` running; `30 / 30` completed | `logs/k12/01_run_all.log:873` |
| Part C (error) | 30 | Detached time after shutdown (min / median / max) | `478.313` / `480.582` / `483.614` ms | `logs/k12/01_run_all.log:873` |
| Part C (panic) | 30 | Release-to-shutdown time (min / median / max) | `31.103` / `32.061` / `32.581` ms (`joinset_held=0`) | `logs/k12/01_run_all.log:904` |
| Part C (panic) | 30 | Detached task still running; completed | `30 / 30` running; `30 / 30` completed | `logs/k12/01_run_all.log:904` |
| Part C (panic) | 30 | Detached time after shutdown (min / median / max) | `479.327` / `481.078` / `485.037` ms | `logs/k12/01_run_all.log:904` |
| Doubt check 1 | 30 | Part B (error) with parent on worker (`tokio::spawn`) | `30 / 30` held; delay `29.8` / `31.8` / `63.7` µs | `logs/k12/01_run_all.log:907` |
| Doubt check 2 | 30 | Part B (error) on worker + 2 ms CPU spin after drop | `30 / 30` held; delay `2024.2` / `2034.4` / `3965.1` µs | `logs/k12/01_run_all.log:908` |
| Doubt check 3a | 10 | Part A (panic) with unmodified default panic hook | `30.963` / `32.093` / `32.273` ms; `sum_held=0` | `logs/k12/01_run_all.log:940` |
| Doubt check 3b | 20 | Part B (panic) with unmodified default panic hook | `20 / 20` held; delay `96.7` / `108.2` / `307.1` µs | `logs/k12/01_run_all.log:1001` |

Notable odd/edge observation reported per Rule 6: in Part B panic trial 106 (`logs/k12/01_run_all.log:594`), `held_after_drop=3` (all other 699 Part B trials had `held_after_drop=4`), showing that one of the four aborted tasks was already dropped concurrently by a worker thread before the main thread's `held.load(SeqCst)` completed, while the remaining three dropped `93.4 µs` later.

### Controls and what they showed

- **Control 1 (absent — no early failure, 3 runs):** Elapsed `512.378`–`514.403 ms`, `completed_workers=4`, `held_after=0` (`logs/k12/01_run_all.log:19-21`), proving the 4 workers genuinely sleep 10 × 50 ms (~513 ms) when not stopped.
- **Control 2 (present — extra parent guard held across shutdown, dropped 20 ms later, 3 runs):** `held_after_shutdown=1` and `delay_to_zero_ms=21.415`–`21.497 ms` (`lines 22-24`), proving the guard counter and `zero_at_nanos` delay measurement detect a held guard and time its release accurately.
- **Control 3a (present — worker 0 does 80 ms blocking `std::thread::sleep`, `shutdown().await`, 3 runs):** `shutdown_ms=80.611`–`80.683 ms`, `held_after_shutdown=0` (`lines 25-27`), proving `shutdown().await` genuinely waits for an un-abortable running task to reach an await/drop point.
- **Control 3b (present — worker 0 does 80 ms blocking `std::thread::sleep`, `drop(set)`, 3 runs):** `held_after_drop=4`, `delay_ms=48.730`–`49.688 ms` (`lines 28-30`), proving Part B detects tasks still running after `drop(set)` (~50 ms remaining after the 30 ms failing task errors).

### What could still make this wrong

- **Parent thread vs worker thread scheduling in Part B:** On `rt.block_on`, the parent runs on the calling thread rather than one of the 2 worker threads. Doubt checks 1 and 2 (`lines 907-908`) tested running the parent inside `tokio::spawn` (on one of the 2 workers): `held_after_drop > 0` remained 30/30, and when the parent did 2 ms of synchronous work before yielding, guard-drop delay stretched to `2.02–3.97 ms` because aborted tasks queued on that worker waited for it to yield.
- **Single-runtime reuse across trials:** All trials shared one 2-worker Tokio runtime (waiting until `held == 0` and detached `held == 0` between trials). Creating a fresh runtime per trial was not tested, though each trial asserted clean guard counts before starting and finishing.
- **Timer granularity:** Tokio's 1 ms timer wheel adds ~1–2 ms to the 30 ms and 10 × 50 ms sleeps (so 30 ms measures ~31–32.5 ms and 10 × 50 ms measures ~513 ms, giving ~481 ms remaining in Part C).

### Choices the card left open

- Repetitions chosen: 50 runs each (error/panic) for Part A, 350 trials each for Part B, 30 runs each for Part C.
- Task release synchronization: `ready` counter + `watch::channel(false)` so all 5 tasks hold guards before any starts sleeping; in Part C, a `FirstPollSignal` wrapper around the detached task's first `sleep(50ms)` guarantees it holds its guard and has polled its first sleep before the 5 JoinSet tasks are released (`detached_lead_ms` was < 0.2 ms).
- Panic hook: suppressed noisy stderr output only for `"k12_intentional_panic"` in the main sweeps, then ran Doubt check 3 with the unmodified default panic hook (`lines 940, 1001`) showing matching behavior.
- Part B delay measurement: recorded inside `Guard::drop` when `held` transitions `1 -> 0` (nanosecond precision via `Instant`), avoiding polling-loop quantization.

### Changes after seeing data

- None. All runs followed `PLAN.md` unchanged.

### What we did not do

- Did not test release builds or different worker thread counts (the card specifies debug build and 2 worker threads).
- Did not execute `./k12/run.sh` on macOS (Apple silicon); listed in `MAC.md` for the coordinator.

---

## Card k13: many futures on one task, joined until the first error

### Answers

- **Part A (10 stack-borrowing futures, 40 ms sleep):** **Yes, they run concurrently (overlap) on the single thread** in both feature modes: total join time is ~41 ms (vs ~413 ms sequential), with `max_active = 10` and `max_start_ms < 0.23 ms << min_end_ms > 40.4 ms` on all 20/20 runs in both modes.
  - Default features: min `40.612 ms`, median `41.421 ms`, max `41.743 ms`.
  - `alloc` only: min `40.630 ms`, median `41.605 ms`, max `42.250 ms`.
- **Part B (10 futures with guards, index 3 errors after 10 ms, rest sleep 300 ms):** Identical in both feature modes.
  - **Pinned join awaited by reference (`(&mut join).await`):** drop count is **`1`** when the error arrives (only the failing future `[3]` dropped), and rises to **`10`** only when the `TryJoin` future itself is destroyed (`[3, 0, 1, 2, 4, 5, 6, 7, 8, 9]`).
  - **Plain `futures.try_join().await`:** drop count is **`10`** immediately after `.await` returns (even before the statement's semicolon in `(futures.try_join().await, drop_count.get())`), because `.await` consumes and drops the temporary `TryJoin` future before yielding its result.
- **Part C (source audit of `Arc` / `Mutex` + heap allocation counts):**
  - `futures-concurrency 7.7.1` `Vec` `try_join` with **default features (`std`)**: **`Arc`: YES** (`1 + n` = 11 `Arc`s for `n=10`), **`Mutex`: YES** (`1` `std::sync::Mutex<ReadinessVec>`). Measured: **14 heap allocations (656 bytes)** per 10-future join.
  - `futures-concurrency 7.7.1` `Vec` `try_join` with **`alloc` only**: **`Arc`: NO**, **`Mutex`: NO**. Measured: **1 heap allocation (80 bytes)** per 10-future join (the output `Vec` only).
  - `tokio 1.54.2` **current-thread runtime**: **`Arc`: YES** and **`Mutex`: YES** (created once at runtime construction for `Arc<Handle>`, `ParkThread`, `BlockingPool`, `Inject`, `OwnedTasks`, `Notify`; not per join).
  - `tokio 1.54.2` **timer**: the timer **driver** (created once with the runtime) creates **`Mutex`: YES** (`Mutex<InnerState>` protecting the timing wheel, locked on register/cancel/fire) and **`Arc`: NO** of its own (stored by value inside `driver::Handle` in the runtime's `Arc<Handle>`). Individual `tokio::time::sleep` / `TimerEntry` instances create **neither** a new `Arc` nor a new `Mutex` (**0 extra heap allocations** per join in all tests), though each clones the runtime's existing `Arc<Handle>` and locks the driver's `Mutex` on register/drop.
- **Part D (10 futures ready 5 ms apart, poll counts):**
  - **Default features (`std`):** **`[2, 2, 2, 2, 2, 2, 2, 2, 2, 2]`** (total `20` polls) in all 10/10 runs (per-future `InlineWakerVec` + `FixedBitSet` polls only woken futures).
  - **`alloc` only:** **`[2, 3, 4, 5, 6, 7, 8, 9, 10, 11]`** (total `65` polls) in all 10/10 runs (`no_std::WakerVec` passes the parent waker directly and re-polls every remaining pending future on every wakeup).

### Numbers and log citations

All runtime measurements in `logs/k13/01_run_all.log` (commit `1529c09`, `dirty_files=0`, `debug_assertions=true`, `current_thread`, no `tokio::spawn`). Feature-tree proofs at `logs/k13/01_run_all.log:12-23` (`default` includes `std` + `alloc`) and `133-136` (`alloc` only).

| Part | Mode | Runs | Result | Log citation |
|---|---|---:|---|---|
| Part A | `default` | 20 | `min=40.612 ms`, `median=41.421 ms`, `max=41.743 ms`; `min_max_active=10`, `all_overlapped=true` (`max_start<=0.072`, `min_end>=40.586`) | `logs/k13/01_run_all.log:46-66` |
| Part A | `alloc_only` | 20 | `min=40.630 ms`, `median=41.605 ms`, `max=42.250 ms`; `min_max_active=10`, `all_overlapped=true` (`max_start<=0.225`, `min_end>=40.428`) | `logs/k13/01_run_all.log:159-179` |
| Part B (pinned ref) | `default` | 10 | `drops_on_error=1` (`[3]`), `drops_after_destroy=10` (`[3,0,1,2,4,5,6,7,8,9]`) in all 10 runs | `logs/k13/01_run_all.log:69-78` |
| Part B (plain `.await`) | `default` | 10 | `drops_before_semi=10`, `drops_after_semi=10`, `drops_after_plain_stmt=10` in all 10 runs | `logs/k13/01_run_all.log:79-88` |
| Part B (pinned ref) | `alloc_only` | 10 | `drops_on_error=1` (`[3]`), `drops_after_destroy=10` (`[3,0,1,2,4,5,6,7,8,9]`) in all 10 runs | `logs/k13/01_run_all.log:182-191` |
| Part B (plain `.await`) | `alloc_only` | 10 | `drops_before_semi=10`, `drops_after_semi=10`, `drops_after_plain_stmt=10` in all 10 runs | `logs/k13/01_run_all.log:192-201` |
| Part B doubt (`fail_idx=2`) | both | 1 each | Pinned: `1` (`[2]`) -> `10`; Plain: `10` | `logs/k13/01_run_all.log:89-90,202-203` |
| Part C alloc (`ready10` / `yield10` / `tokio_sleep10`) | `default` | 1 cold + 5 warm each | **`allocs=14, reallocs=0, deallocs=14, bytes=656`** on every run (cold & warm); `+1` alloc (`15` / `816 B`) if input `Vec` included | `logs/k13/01_run_all.log:93-111` |
| Part C alloc (`ready10` / `yield10` / `tokio_sleep10`) | `alloc_only` | 1 cold + 5 warm each | **`allocs=1, reallocs=0, deallocs=1, bytes=80`** on every run (cold & warm); `+1` alloc (`2` / `240 B`) if input `Vec` included | `logs/k13/01_run_all.log:206-224` |
| Part D (5 ms spacing) | `default` | 10 | `[2, 2, 2, 2, 2, 2, 2, 2, 2, 2]` (total `20`) on all 10 runs | `logs/k13/01_run_all.log:114-123` |
| Part D (5 ms spacing) | `alloc_only` | 10 | `[2, 3, 4, 5, 6, 7, 8, 9, 10, 11]` (total `65`) on all 10 runs | `logs/k13/01_run_all.log:227-236` |
| Part D doubt (20 ms & deterministic) | `default` | 3 + 3 | `[2, 2, 2, 2, 2, 2, 2, 2, 2, 2]` (total `20`) on all 6 runs | `logs/k13/01_run_all.log:126-131` |
| Part D doubt (20 ms & deterministic) | `alloc_only` | 3 + 3 | `[2, 3, 4, 5, 6, 7, 8, 9, 10, 11]` (total `65`) on all 6 runs | `logs/k13/01_run_all.log:239-244` |

#### Part C: Source citations (`futures-concurrency =7.7.1` and `tokio =1.54.2`)

| Component | Creates `Arc`? | Creates `Mutex`? | Source citations (file and line) |
|---|---|---|---|
| `futures-concurrency 7.7.1` `Vec::try_join` (`default` / `std`) | **Yes** (`1 + n` per join) | **Yes** (`1` per join) | Feature dispatch: `src/utils/wakers/vec/mod.rs:3-17`. `TryJoin::new` calls `WakerVec::new(len)`: `src/future/try_join/vec.rs:56`. `WakerVec::new` creates `Arc::new(Mutex::new(ReadinessVec::new(len)))` (`src/utils/wakers/vec/waker_vec.rs:6,13,25`) and `len` instances of `Arc::new(InlineWakerVec::new(i, readiness.clone())).into()` (`waker_vec.rs:26-28`, `src/utils/wakers/vec/waker.rs:1-31`). Locked on poll (`try_join/vec.rs:100,156` -> `waker_vec.rs:37-39`) and wake (`waker.rs:23`). Allocation breakdown for `n=10`, `Output=usize`: `OutputVec` (`src/utils/output/vec.rs:16`, 80 B) + `FixedBitSet` (`readiness_vec.rs:20`, 8 B) + `Arc<Mutex<ReadinessVec>>` (88 B) + `Vec<Waker>` (160 B) + 10 × `Arc<InlineWakerVec>` (320 B) = **14 allocs, 656 bytes** (`PollVec` stays inline in `SmallVec<[PollState; 22]>` at `src/utils/poll_state/vec.rs:27-30`; `FutureVec` reuses the input `Vec` at `src/utils/futures/vec.rs:17-23`). |
| `futures-concurrency 7.7.1` `Vec::try_join` (`alloc` only) | **No** | **No** | Feature dispatch: `src/utils/wakers/vec/mod.rs:1-2,10-11`. `no_std::WakerVec` stores `ReadinessVec { parent_waker: Option<Waker> }` inline with no `Arc`, no `Mutex`, and no heap allocation (`src/utils/wakers/vec/no_std.rs:5-12,53-98`); `get()` returns `parent_waker()` directly (`line 90`) and `clear_ready()`/`any_ready()` always return `true` (`lines 23-30`). Only `OutputVec::uninit(10)` allocates (**1 alloc, 80 bytes**). |
| `tokio 1.54.2` current-thread runtime | **Yes** (at runtime creation) | **Yes** (at runtime creation) | `CurrentThread::new` creates `Arc::new(Handle { ... })` (`src/runtime/scheduler/current_thread/mod.rs:158-181`), `Inject::new()` with `Mutex::new(synced)` (`mod.rs:169`, `src/runtime/scheduler/inject.rs:26,35`), `OwnedTasks::new(1)` with `Box<[Mutex<LinkedList<_>>]>` (`mod.rs:170`, `src/util/sharded_list.rs:16,49`), and `Notify::new()` with `Mutex<LinkedList<Waiter>>` (`mod.rs:35,194`, `src/sync/notify.rs:211`). `Driver::new` -> `ParkThread::new()` (with `rt`+`time`, no IO driver) creates `Arc::new(Inner { mutex: Mutex::new(()), ... })` (`src/runtime/driver.rs:230`, `src/runtime/park.rs:23,49-51`). `build_current_thread_runtime_components` creates `BlockingPool` with `Arc::new(Inner { ... })` and `Mutex::new(LockedInner { ... })` (`src/runtime/builder.rs:1769`, `src/runtime/blocking/pool.rs:114,294,591`). All `crate::loom::sync::Mutex` wrap `std::sync::Mutex` (`src/loom/std/mutex.rs:6-13`). `block_on` reuses `Arc<Handle>` via `Handle::waker_ref` without allocating (`current_thread/mod.rs:846`). |
| `tokio 1.54.2` timer (driver & `Sleep` / `TimerEntry`) | **Driver: No** (stored by value in runtime's `Arc<Handle>`). **Per `Sleep`: No** (clones existing `Arc<Handle>`). | **Driver: Yes** (`1` `Mutex<InnerState>` at runtime creation, locked per register/cancel/fire). **Per `Sleep`: No**. | `build_current_thread_runtime_components` sets `TimerFlavor::Traditional` (`src/runtime/builder.rs:1765`) -> `driver::create_time_driver` (`src/runtime/driver.rs:328`) -> `time::Driver::new` creates `Inner::Traditional { state: Mutex::new(InnerState { next_wake: None, wheel: wheel::Wheel::new() }), ... }` (`src/runtime/time/mod.rs:98,148-160`). `time::Handle` (`src/runtime/time/handle.rs:5-8`) holds `TimeSource` and `Inner` by value inside `driver::Handle` (`driver.rs:30,62`), which lives in `Arc<current_thread::Handle>`. Locked in `park_internal` (`time/mod.rs:215`), `process_at_time` (`299,324`), `clear_entry` (`382`), and `reregister` (`407`). Each `Sleep` / `TimerEntry` stores `TimerShared` + `StateCell` (`AtomicU64` + `AtomicWaker`) inline in the pinned future (`src/time/sleep.rs:221-227,287-292`, `src/runtime/time/entry.rs:90-101,286-297,473-478`) with **0 heap allocations** (confirmed by `part_c_alloc_tokio_sleep10` matching `ready10` and `yield10` exactly). (`Clock` holds a `Mutex` only under `cfg_test_util!`, `src/time/clock.rs:20-22,30-68`, which is disabled here.) |

Also note the exact source explanation for Part B: in `futures-concurrency-7.7.1/src/future/try_join/vec.rs:138-151`, on `Err(err)` `TryJoin::poll` sets `*this.consumed = true`, drops **only** the failing future `i` (`ManuallyDrop::drop`, line `148`), and immediately returns `Poll::Ready(Err(err))` (line `150`); the remaining pending futures are dropped only in `PinnedDrop::drop` (`lines 187-203`, loop at `lines 198-202`) when `TryJoin` itself is dropped.

### Controls and what they showed

- **Part A negative control (sequential `for f in futures { f.await?; }`, 3 runs per mode):** `412.647`–`414.358 ms` (`default`, `logs/k13/01_run_all.log:38-40`) and `410.491`–`413.122 ms` (`alloc_only`, `lines 151-153`), `max_active=1`, confirming each future really sleeps 40 ms and sequential execution does not overlap.
- **Part A positive control (`tokio::join!` pair, 3 runs per mode):** `41.350`–`41.687 ms` (`default`, `lines 41-43`) and `41.326`–`41.650 ms` (`alloc_only`, `lines 154-156`), `max_active=2`, confirming our overlap instrumentation detects concurrency independently of `futures-concurrency`.
- **Part B controls (`control_b_guards`):** `before_drop=0`, `after_vec_drop=10`, `after_single_drop=11` (`lines 35, 148`), confirming futures own their guards before joining and every drop is counted.
- **Part C allocator controls:** Absent control recorded `allocs=0 reallocs=0 deallocs=0 bytes=0` (`lines 33, 146`); present control (`Box::new([0u8; 64])`) recorded `allocs=1 reallocs=0 deallocs=1 bytes=64` (`lines 34, 147`).
- **Part D controls:** 10 immediately-ready futures recorded `[1, 1, 1, 1, 1, 1, 1, 1, 1, 1]` (`lines 36, 149`); a single future yielding `Pending` 3 times recorded `[4]` (`lines 37, 150`).

### What could still make this wrong

- **Large `Vec` sizes (> 22 futures):** For `n <= 22` on 64-bit platforms, `PollVec`'s `SmallVec<[PollState; 22]>` (`src/utils/poll_state/vec.rs:27-30`) stays inline with 0 heap allocations; for `n > 22`, `PollVec` spills onto the heap (+1 allocation in both `default` and `alloc`-only modes).
- **Tokio with `net`/IO driver enabled:** In `k13`, `tokio` was configured with `features = ["rt", "time", "macros"]` (so `ParkThread` was used rather than mio/epoll/kqueue IO driver). Enabling `net` would add the IO driver's own `Arc`/`Mutex` structures at runtime startup, while still not adding per-`Sleep` `Arc`/`Mutex` allocations.
- **Timer coalescing in Part D:** Under heavy system load, two 5 ms timers could expire in the same tick and reduce poll counts in `alloc`-only mode. Both our 20 ms spacing check and our deterministic timer-free driver (`logs/k13/01_run_all.log:126-131,239-244`) confirmed the exact `[2; 10]` vs `[2, 3, ..., 11]` patterns.

### Choices the card left open

- "number 3" in Part B interpreted as 0-indexed `idx == 3` (4th element), with a doubt check on 1-based 3rd (`idx == 2`) showing identical counts (`1` on error, `10` on join destruction).
- Part D spacing implemented as `(idx + 1) * 5 ms` (`5, 10, ..., 50 ms`) so all 10 futures start pending and become ready 5 ms apart.
- Repetitions: 20 runs for Part A, 10 runs for Part B, 1 cold + 5 warm runs per regime for Part C allocation counting, 10 runs at 5 ms + 3 at 20 ms + 3 deterministic for Part D.
- Feature switching implemented via `k13/Cargo.toml` default feature `fc-default = ["futures-concurrency/default"]` vs `--no-default-features` (`alloc` only), verified by `cargo tree -e features` in the raw log.

### Changes after seeing data

- None after seeing data. (During implementation, before running any experiment, `"macros"` was added to `tokio`'s features in `k13/Cargo.toml` so Part A's positive control could use independent `tokio::join!` as stated in `PLAN.md`.)

### What we did not do

- Did not test `futures-concurrency`'s array or tuple `try_join` implementations (only `Vec`, as asked).
- Did not execute `./k13/run.sh` on macOS (Apple silicon); listed in `MAC.md` for the coordinator.
