# Prototype r1 Findings: Head-to-Head Single-Row Wire Format Shootout

## Measurement Machine & Toolchain (Reported by Builder)

*(Provenance note: the machine details, `cargo tree` unification check, and initial `g++` build-timeout note below are reported by the builder from separate shell commands and are not printed inside the quoted `cargo test` output; `Bundled DuckDB version (SELECT version()): v2.0.1` is measured and printed inside the quoted test output.)*

Every measured number in this document outside `## Verdict summary`, `## Local macOS results` and the manager's later sections was collected by the builder on the following machine. The manager's sections name their machine for each figure:

- **Environment**: Remote Linux container (KVM full virtualization)
- **OS / Kernel**: Ubuntu 24.04.5 LTS (`Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64`)
- **CPU**: `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz` — 1 socket, **4 cores** (4 vCPUs, 1 thread/core)
- **Memory**: 15 GiB RAM
- **Rust toolchain**: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **C++ compiler (for bundled DuckDB)**: `clang++` / `clang` via `ccache` (`CXX="ccache clang++" CC="ccache clang"`, `-O3`)
- **Bundled DuckDB runtime (`SELECT version()`, measured in test output)**: `v2.0.1`
- **Pinned crate versions (`Cargo.lock`)**: `duckdb 1.20001.0`, `arrow 60.2.0` (`arrow-ipc 60.2.0`), `rkyv 0.8.18`, `postcard 1.2.0`, `rmp-serde 1.3.1`, `serde 1.0.230`, `crossbeam-channel 0.5.17`, `bytes 1.12.2`, `tempfile 3.27.0`

---

## Verdict summary (manager, both machines)

Written by the manager after rerunning the prompt's test command locally. "Remote" is the builder's 4-vCPU Linux container above; "local" is the manager's Apple M5 Pro described under `## Local macOS results`. Every figure is measured unless it says read. Local ranges cover 15 invocations. The builder's section below words hypothesis 2 as `partly`; rows 2a to 2c are the same finding split into its three claims.

| Hypothesis | Verdict | Basis |
| :--- | :--- | :--- |
| 1. Row formats shrink the message 5x-12x against `ArrowSingleRow` | **Held against the baseline the prompt names; not against a tuned Arrow baseline** | Sizes are deterministic and byte-identical on both machines. Against the self-contained 64-byte-aligned stream (2,222.4 B): MsgPack 7.08x, rkyv 10.21x, postcard 15.17x (postcard is above the range). Against an 8-byte-aligned, schema-elided Arrow batch (852.0 B): 2.71x, 3.92x and 5.82x. |
| 2a. rkyv and postcard have the lowest producer+consumer time for a known schema | **Held**, as single-thread elapsed time; CPU time was not measured | Encode + isolated decode, ns/row. Local: rkyv 142-152, postcard 174-212, MsgPack 477-556, Arrow 7,554-7,825. Remote: 401-409, 435-466, 1,170-1,225 and 22,636-23,364. With the same `ArrayBuilder` compaction for all three, the rkyv and postcard decodes are still 3.4x-6.7x faster than MsgPack's locally and 4.0x-6.1x remotely. |
| 2b. MsgPack + `ArrayBuilder` comes within about 1.5x-2x of their end-to-end throughput | **Held** | As the prompt pairs them (`append_row` for rkyv and postcard), MsgPack is *ahead*: 1.11x-1.26x local, 1.41x-1.64x remote. In this harness that goes with the DuckDB write path, not the wire format. On a matched write path MsgPack trails `Rkyv+ArrayBuilder` by 1.82x-2.09x local (1.70x-1.78x remote) and `Postcard+ArrayBuilder` by 1.64x-1.80x local (1.22x-1.28x remote). |
| 2c. ...while supporting arbitrary per-row schema drift | **Not shown** | What is implemented and tested is missing-key and unknown-key tolerance for a fixed ten-column schema. Extra columns are dropped, a missing NOT NULL column silently becomes 0 or empty, a type change fails the decode. The drifted 100k run costs MsgPack nothing measurable (local 1.24M-1.49M rows/s drifted against 1.24M-1.47M undrifted). |

Three things a reader should not take from the scoreboard:

- **The end-to-end ranking of the four prompt runners is a ranking of DuckDB write paths.** `Appender::append_row` costs 394-454 ns/row locally (2,985-3,572 remote) against 141-190 ns/row (501-614 remote) for one `append_record_batch` per window in the three `ArrayBuilder` runners (`ArrowSingleRow`'s batch append: 145-158 local, 761-779 remote). The two diagnostic runners exist to remove that confound; they are outside the prompt's four.
- **For every runner but `ArrowSingleRow`, the remote end-to-end figures are dominated by time no phase accounts for** (6-15 us/row of a 7.7-21 us/row total in the instrumented runs; for `ArrowSingleRow` the decode, 23-26 us/row, is the larger part). Why is an inference, not a measurement. Locally that residual is 0.07-0.42 us/row for the row formats. Across the four prompt runners and the two matched-path diagnostics, the two machines agree on every end-to-end ordering except rkyv against postcard on the `append_row` path (postcard ahead remotely; locally the ratio is 0.97x-1.08x, inside the run-to-run spread). The `MsgPack(ArrowVTab)` diagnostic is the other difference: it leads the Appender path locally (median of all runs 1.46M against 1.36M rows/s) and does not remotely (80.3k against 83.0k, then 80.9k against 75.2k).
- **The tests assert function, not either hypothesis.** A passing run proves round-trips, stored rows, coalescing branches and borrowing; the verdicts above are read off the printed tables.

---

## Hypothesis Verdicts

*(Note: the automated tests in `tests/shootout.rs` assert functional correctness—exact round-trips, aggregate and 10-column row-level DB equality, coalescing branches, fixed-schema drift/error handling, and zero-copy pointer containment—not either performance hypothesis.)*

### Hypothesis 1 — Wire Size Reduction (5x–12x vs `ArrowSingleRow`)
> *"All three row-oriented formats (`RkyvZeroCopy`, `PostcardPositional`, `MsgPackDynamic`) shrink per-message wire size by roughly 5x–12x compared to `ArrowSingleRow`."*

**Verdict: `held` for the measured default Arrow configuration (`ArrowSingleRow`, self-contained IPC stream, default 64-byte alignment); sensitivity to schema elision and 8-byte alignment is reported below.**

Each `ArrowSingleRow` message on the wire is a **32-byte binary metadata envelope prefix** (`producer_id: u32`, `schema_version: u16`, `ingested_ts_us: i64`, `table_name_len: u16`, 16-byte `table_name`) followed by a **full self-contained Arrow IPC stream** (`StreamWriter::try_new` -> `IpcWriteOptions::default()`, alignment = 64 bytes: Schema message + 1-row RecordBatch message + 8-byte EOS marker; `Schema + EOS = 648 bytes` at `align=64`, `632 bytes` at `align=8`). Because a connection-scoped or tighter-aligned Arrow IPC framing can elide the repeated Schema + EOS message and/or lower alignment to 8 bytes (`IpcWriteOptions::try_new(8, false, MetadataVersion::V5)`), we report exact size-only diagnostics for all four Arrow baselines (verified byte-exact on the first 100 rows: `full == 32B env + schema_plus_eos + record_batch_only`):

| Format / Diagnostic Baseline | Mean Bytes/Msg (remote Linux KVM, 4 vCPU) | Shrink vs 64B Full (`2,222.4 B`) | Shrink vs 64B Schema-Elided (`1,574.4 B`) | Shrink vs 8B Full (`1,484.0 B`) | Shrink vs 8B Schema-Elided (`852.0 B`) | Total Queue Traffic (100k msgs) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `ArrowSingleRow` (align=64, 32B env + full IPC stream) | 2,222.4 B | 1.00x | 0.71x | 0.67x | 0.38x | 211.94 MiB (222.24 MB) |
| `ArrowRecordBatchOnly` (diag: align=64, 32B env + RecordBatch) | 1,574.4 B | 1.41x | 1.00x | 0.94x | 0.54x | 150.15 MiB (157.44 MB) |
| `ArrowRecordBatchOnlyRaw` (diag: align=64, RecordBatch alone, no env) | 1,542.4 B | — | — | — | — | 147.09 MiB (154.24 MB) |
| `ArrowSingleRowAlign8` (diag: align=8, 32B env + full IPC stream) | 1,484.0 B | 1.50x | 1.06x | 1.00x | 0.57x | 141.53 MiB (148.40 MB) |
| `ArrowRecordBatchOnlyAlign8` (diag: align=8, 32B env + RecordBatch) | 852.0 B | 2.61x | 1.85x | 1.74x | 1.00x | 81.25 MiB (85.20 MB) |
| `ArrowRecordBatchOnlyAlign8Raw` (diag: align=8, RecordBatch alone, no env) | 820.0 B | — | — | — | — | 78.20 MiB (82.00 MB) |
| `MsgPackDynamic` (named map + envelope) | 314.1 B | **7.08x** | **5.01x** | **4.72x** | **2.71x** | 29.96 MiB (31.41 MB) |
| `RkyvZeroCopy` (aligned archive + envelope) | 217.6 B | **10.21x** | **7.24x** | **6.82x** | **3.92x** | 20.75 MiB (21.76 MB) |
| `PostcardPositional` (positional varint + envelope) | 146.5 B | **15.17x** | **10.75x** | **10.13x** | **5.82x** | 13.97 MiB (14.65 MB) |

- At default 64-byte alignment, a single-row Arrow IPC `RecordBatch` uses, in this configuration, **1,542.4 bytes raw / 1,574.4 bytes with the 32-byte envelope** (and **2,222.4 bytes** as a self-contained stream). Against both 64-byte baselines, all three row formats shrink by **5.01x–10.75x** (schema-elided) and **7.08x–15.17x** (full stream, with `PostcardPositional` exceeding 12x).
- Lowering Arrow IPC alignment to 8 bytes cuts nearly half of the `RecordBatch` message (framing and metadata included) (`1,542.4 B -> 820.0 B` raw; `852.0 B` with envelope; `1,484.0 B` full stream). Against `ArrowSingleRowAlign8` (full), `RkyvZeroCopy` (**6.82x**) and `PostcardPositional` (**10.13x**) stay within 5x–12x while `MsgPackDynamic` is **4.72x**; against `ArrowRecordBatchOnlyAlign8` (both schema elided and 8-byte aligned), only `PostcardPositional` (**5.82x**) remains above 5x, while `RkyvZeroCopy` is **3.92x** and `MsgPackDynamic` is **2.71x**.

---

### Hypothesis 2 — Single-Thread Encode/Decode Elapsed Time, End-to-End Throughput, and Fixed-Schema Tolerance
> *"`RkyvZeroCopy` and `PostcardPositional` achieve the lowest producer+consumer CPU time for known schemas, while `MsgPackDynamic` + consumer-side `ArrayBuilder` compaction comes within ~1.5x–2x of their end-to-end DuckDB commit throughput while supporting arbitrary per-row schema drift."*

**Verdict: `partly`** — broken into three separate observations plus the fixed-schema drift caveat:

#### (a) Isolated Encode and Decode Figures (Single-Thread Elapsed Time, Not CPU Time; Decode Column Not Like-for-Like)
- The isolated `Producer Encode` and `Consumer Decode+Coalesce` metrics measure **single-thread elapsed wall time** (`Instant::now()`), not kernel/user CPU time.
- On the default-order run (remote Linux KVM, 4 vCPU, median of 3 runs over 100k rows):
  - `RkyvZeroCopy`: **357.1 ns/row** encode, **52.0 ns/row** isolated decode (access only, no columnar compaction).
  - `PostcardPositional`: **377.2 ns/row** encode, **88.5 ns/row** isolated decode (borrowed decode only, no columnar compaction).
  - `MsgPackDynamic`: **692.9 ns/row** encode, **477.0 ns/row** isolated decode+`ArrayBuilder` compaction.
  - `ArrowSingleRow`: **11,659.3 ns/row** encode, **11,704.4 ns/row** isolated IPC decode+`concat_batches`.
- The isolated `Consumer Decode+Coalesce` column is **not like-for-like** across the four prompt runners: `ArrowSingleRow` and `MsgPackDynamic` perform row-to-columnar compaction inside that column, whereas `RkyvZeroCopy` and `PostcardPositional` defer row-to-columnar conversion to DuckDB's `Appender::append_row`.
- When `Rkyv` and `Postcard` are given the **same `ArrowRowCompactor`** (matched-write-path diagnostics below), their isolated decode+compact single-thread elapsed times are **87.1 ns/row** (`Rkyv+ArrayBuilder`) and **118.3 ns/row** (`Postcard+ArrayBuilder`) in default order (**80.7 ns/row** and **122.7 ns/row** in reverse order) — **4.0x–6.1x faster** than `MsgPackDynamic`'s **477.0 ns/row** (**492.7 ns/row** reverse).

#### (b) Observed End-to-End Ordering of the Four Prompt Pipelines
On this remote Linux KVM 4-vCPU container (3 uninstrumented runs per format, fresh on-disk TempDir DuckDB per run):
- **Default order** (`ArrowSingleRow, RkyvZeroCopy, PostcardPositional, MsgPackDynamic`):
  1. `MsgPackDynamic`: **82,967 rows/sec** median (`1,205.3 ms`)
  2. `PostcardPositional`: **53,538 rows/sec** median (`1,867.8 ms`)
  3. `RkyvZeroCopy`: **50,568 rows/sec** median (`1,977.5 ms`)
  4. `ArrowSingleRow`: **23,246 rows/sec** median (`4,301.8 ms`)
  *(Diagnostic: `MsgPack(ArrowVTab)` achieved **80,302 rows/sec** median default / **80,865 rows/sec** reverse with `ArrowVTab` registered before the start gate.)*
- **Reverse order** (`SHOOTOUT_ORDER=reverse`: `MsgPackDynamic, PostcardPositional, RkyvZeroCopy, ArrowSingleRow`):
  1. `MsgPackDynamic`: **75,226 rows/sec** median (`1,329.3 ms`)
  2. `PostcardPositional`: **53,400 rows/sec** median (`1,872.7 ms`)
  3. `RkyvZeroCopy`: **51,032 rows/sec** median (`1,959.5 ms`)
  4. `ArrowSingleRow`: **25,401 rows/sec** median (`3,936.8 ms`)

#### (c) "Within 1.5x–2x" and Isolating the Wire Formats via Matched-Write-Path Diagnostics
- Against the prompt's `RkyvZeroCopy` and `PostcardPositional` pipelines (`Appender::append_row`), `MsgPackDynamic` meets the "within 1.5x–2x" bar by being **ahead** (**1.41x–1.64x faster**). In this harness that inversion goes with the **DuckDB write path**, not the wire format: the matched-path diagnostics below change only the write path for rkyv and postcard, and the ordering reverses.
- **Source reading vs measurement on `append_row`**:
  - *Read in source* (`duckdb-1.20001.0/src/appender/mod.rs:149-178`): `Appender::append_parameter_row` collects `params`, `values`, and `containers` into `Vec`s per row, binds each parameter via FFI, and calls `duckdb_appender_end_row`.
  - *Measured* (separate instrumented runs, default order, remote Linux KVM 4 vCPU, clock bracket calibration `61.9 ns/bracket` = `~61.9 ns/row` for 2-read runners and `~123.7 ns/row` for 4-read runners): `Append` is the **largest named work phase** for `RkyvZeroCopy` (**3,214.1 ns/row**) and `PostcardPositional` (**2,984.7 ns/row**), compared with **613.9 ns/row** for `MsgPackDynamic`'s `Appender::append_record_batch` (**577.5 ns/row** for `Rkyv+ArrayBuilder`, **544.6 ns/row** for `Postcard+ArrayBuilder`).
- **Matched-write-path diagnostics** (outside the prompt's four runners, pushing decoded fields into the identical `ArrowRowCompactor` and flushing via `Appender::append_record_batch`) hold the write path constant, so the decode is what differs between the three. (Two limits: the diagnostics always run after the four prompt runners, in a fixed order that `SHOOTOUT_ORDER` does not change; and on this container a faster runner also takes fewer deadline commits, which widens end-to-end gaps.)

| Matched-Path Runner (shared `ArrowRowCompactor` + `append_record_batch`) | Isolated Decode+Compact (default / reverse, ns/row) | E2E Median Throughput (default / reverse, rows/sec) | Instrumented Total Consumer Work (default / reverse, ns/row) | Ratio vs `MsgPackDynamic` E2E (default / reverse) |
| :--- | ---: | ---: | ---: | ---: |
| `Rkyv+ArrayBuilder` (diag) | 87.1 / 80.7 | **140,974** / **134,009** | 1,662.4 / 1,415.5 | **1.70x** / **1.78x** faster |
| `Postcard+ArrayBuilder` (diag) | 118.3 / 122.7 | **100,900** / **96,158** | 2,072.8 / 1,719.9 | **1.22x** / **1.28x** faster |
| `MsgPackDynamic` (prompt) | 477.0 / 492.7 | **82,967** / **75,226** | 2,898.9 / 2,885.2 | 1.00x / 1.00x |

- On the matched write path, `Rkyv+ArrayBuilder` (**140,974 r/s** default; **2.79x** faster than `RkyvZeroCopy`) and `Postcard+ArrayBuilder` (**100,900 r/s** default; **1.88x** faster than `PostcardPositional`) both clearly outperform `MsgPackDynamic`, while `MsgPackDynamic` remains within **1.22x–1.78x** of their E2E DuckDB throughput (matching the hypothesized ~1.5x–2x band even on a level write path).

#### (d) Missing-Key and Unknown-Key Tolerance for a Fixed Schema (`MsgPackDynamic`)
- What `MsgPackDynamic` implements here is **missing-key and unknown-key tolerance for a fixed schema** (`MsgPackRowDe<'a>`, a fixed Rust Serde struct with `#[serde(default)]` on every column and `#[serde(borrow)]` on strings/bytes):
  - **Missing nullable columns** (`score`, `trace_id`): decode as `None` and store SQL `NULL` (asserted on Row 1).
  - **Missing `NOT NULL` columns** (e.g. `status_code`): silently default to `0` / `false` / `""` / empty blob via `.unwrap_or_default()` (asserted on Row 3: `status_code == 0`).
  - **Unknown / extra columns**: silently ignored and dropped by Serde, never stored in DuckDB (asserted via `pragma_table_info('events')`).
  - **Type change on a known column** (string `"500"` for `status_code: i32`): fails decode immediately with `rmp_serde::decode::Error::TypeMismatch(_)` whose formatted message is `"wrong msgpack marker FixStr(3)"` (both asserted in `msgpack_dynamic_handles_per_row_schema_drift`).
- **Not shown**: keeping/storing new columns, type promotion, DDL schema evolution (`ALTER TABLE`), or recovery after a bad row in a live stream.
- **Drifted 100k E2E diagnostic** (30,000 rows omit `score` and `trace_id` keys; 30,000 rows carry 2 extra unknown columns): wire mean **312.2 B/msg** (`29.77 MiB` / `31.22 MB`), E2E median **67,997 rows/sec** (default run; `runs=[67997, 75819, 67383]`) and **70,933 rows/sec** (reverse run; `runs=[70933, 61519, 75466]`), verified with both aggregates and an untimed 10-column row-level scan (`count(trace_id)=60000`, `count(score)=70000`).

---

## Coalescing Behavior, Flush Reasons, and Unaccounted Elapsed Time

- **Deadline check cadence & write placement**:
  - On a non-empty queue, `recv_with_deadline` checks `Instant::now() >= deadline` every 256 rows (and calls `rx.recv_deadline(deadline)` immediately whenever the queue is empty).
  - `RkyvZeroCopy` and `PostcardPositional` call `Appender::append_row` **inside** the collection window, so per-row append time counts toward the 250 ms window deadline before `tx.commit()`.
  - `ArrowSingleRow`, `MsgPackDynamic`, `Rkyv+ArrayBuilder`, and `Postcard+ArrayBuilder` stage/compact during the collection window and call `Appender::append_record_batch` **after** the window closes.
- **Unaccounted elapsed time (subtraction residual) & commit counts on this container**:
  - In the instrumented phase tables, `Unaccounted elapsed (ns/row)` is the subtraction `total_wall_ns - (decode_stage_ns + append_ns + commit_ns)`, **not** a directly measured channel wait.
  - Scoped to the default-order instrumented table: `Unaccounted elapsed` spans **11,915.1–15,150.9 ns/row** across the four prompt runners (**8,562.9–9,626.9 ns/row** for `Rkyv+ArrayBuilder` / `Postcard+ArrayBuilder`), with **6–13 commits** for the prompt four (**4 commits** for the two matched-path diagnostics; predominantly `deadline` flushes plus 1 final `disc` flush).
  - Scoped to the reverse-order instrumented table: `Unaccounted elapsed` spans **12,077.4–15,210.1 ns/row** across the four prompt runners (**6,245.9–9,540.9 ns/row** for `Rkyv+ArrayBuilder` / `Postcard+ArrayBuilder`), with **6–14 commits** for the prompt four and **3–4 commits** for the two matched-path diagnostics (`Rkyv+ArrayBuilder` hit `cap=1,deadline=1,disc=1`).
  - *Inference (not directly profiled)*: because this remote KVM container has 4 vCPUs shared by 5 active threads (4 producers + 1 consumer), scheduler preemption, bounded MPSC wakeups, and container CPU/IO scheduling likely account for most of that unaccounted residual and cause most 50,000-row windows to hit the 250 ms deadline here.

---

## Zero-Copy Borrowing, `rkyv` Alignment, and `unsafe`

- **Zero-copy pointer check**: `zero_copy_borrowed_pointers_lie_inside_wire_buffer` asserts that borrowed `&str` and `&[u8]` pointers (`table_name`, `service`, `endpoint`, `trace_id`, `payload_tag`) lie strictly inside the wire `Bytes` buffer for `rkyv`, `postcard`, and `msgpack`.
- **`rkyv` alignment**: `rkyv::access::<ArchivedLogicalEvent, _>` requires `align_of::<ArchivedLogicalEvent>()` alignment. In this prototype that alignment holds **only** because the producer hands over its `rkyv::util::AlignedVec` in-process via `bytes::Bytes::from_owner(aligned)` without slicing or prefixing. A socket, pipe, or UDS transport does not by itself misalign a buffer, but it does **not guarantee** alignment; to guarantee `rkyv::access` over a byte transport, either the receiver copies into an aligned buffer / uses aligned framing, or **both producer and consumer** share `rkyv`'s `unaligned` wire-format feature (which is a format choice shared by both ends, not a receiver-side fix).
- **`unsafe` code**: **Zero `unsafe` blocks** were needed anywhere in `prototypes/p_row_format_shootout/` (`src/` and `tests/`, verified via `rg -n "\bunsafe\b" src/ tests/`).

---

## Quoted Verification Output

### Gate Command
The prompt gate command is:
```bash
cargo test --release -- --nocapture
```
*(Builder note: on this 4-vCPU remote container, `CXX="ccache clang++" CC="ccache clang"` was passed in the environment so `libduckdb-sys`'s initial bundled C++ build of 143 DuckDB 2.0.1 unity files fits within the remote runner's 10-minute command timeout; no Cargo flags, features, or test flags were altered.)*

### Default Order (`SHOOTOUT_ORDER` unset — commit `4cd3060`, remote Linux KVM, 4 vCPU, Intel Xeon Platinum 8581C)
```text
$ CXX="ccache clang++" CC="ccache clang" cargo test --release -- --nocapture
   Compiling p_row_format_shootout v0.1.0 (/home/antigravity/BiscuitBin/transect/prototypes/p_row_format_shootout)
    Finished `release` profile [optimized] target(s) in 2.46s
     Running unittests src/lib.rs (target/release/deps/p_row_format_shootout-5fa0f89eb8f64c25)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/shootout.rs (target/release/deps/shootout-5d4bf55284904aef)

running 7 tests
test coalescing_deadline_flush_all_consumers ... ok
test roundtrip_all_100k_events_all_formats ... ok
test shootout_order_requires_exact_permutation ... ok
test zero_copy_borrowed_pointers_lie_inside_wire_buffer ... ok
test coalescing_partial_final_window_all_consumers ... ok
test msgpack_dynamic_handles_per_row_schema_drift ... ok

=== Head-to-Head Single-Row Wire Format Shootout (100,000 rows, 4 producers -> bounded MPSC(16384) -> 1 consumer -> on-disk DuckDB, 50k rows / 250ms tx coalescing) ===
Bundled DuckDB version (SELECT version()): v2.0.1
Shootout order (SHOOTOUT_ORDER=<default>): ["ArrowSingleRow", "RkyvZeroCopy", "PostcardPositional", "MsgPackDynamic"]
Arrow IPC Schema+EOS sizes: align=64 -> 648 bytes; align=8 -> 632 bytes

| Format | Bytes/Msg (min / mean / p99) | Shrink vs 64B Full / Elided | Shrink vs 8B Full / Elided | Queue Traffic (MiB / MB) | Producer Encode (ns/row) | Consumer Decode+Coalesce* (ns/row) | E2E DuckDB Throughput (rows/sec, median) | E2E Wall Time (ms, median) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `ArrowSingleRow` | 2216 / 2222.4 / 2280 | 1.00x / 0.71x | 0.67x / 0.38x | 211.94 MiB (222.24 MB) | 11659.3 | 11704.4 | 23246 | 4301.8 |
| `RkyvZeroCopy` | 192 / 217.6 / 224 | 10.21x / 7.24x | 6.82x / 3.92x | 20.75 MiB (21.76 MB) | 357.1 | 52.0 | 50568 | 1977.5 |
| `PostcardPositional` | 111 / 146.5 / 154 | 15.17x / 10.75x | 10.13x / 5.82x | 13.97 MiB (14.65 MB) | 377.2 | 88.5 | 53538 | 1867.8 |
| `MsgPackDynamic` | 276 / 314.1 / 323 | 7.08x / 5.01x | 4.72x / 2.71x | 29.96 MiB (31.41 MB) | 692.9 | 477.0 | 82967 | 1205.3 |
| `ArrowRecordBatchOnly (diag: align=64, 32B env + IPC RecordBatch, schema+EOS elided)` | 1568 / 1574.4 / 1632 | 1.41x / 1.00x | 0.94x / 0.54x | 150.15 MiB (157.44 MB) | — | — | — | — |
| `ArrowRecordBatchOnlyRaw (diag: align=64, IPC RecordBatch alone, no env)` | 1536 / 1542.4 / 1600 | — | — | 147.09 MiB (154.24 MB) | — | — | — | — |
| `ArrowSingleRowAlign8 (diag: align=8, 32B env + full IPC stream)` | 1464 / 1484.0 / 1488 | 1.50x / 1.06x | 1.00x / 0.57x | 141.53 MiB (148.40 MB) | — | — | — | — |
| `ArrowRecordBatchOnlyAlign8 (diag: align=8, 32B env + IPC RecordBatch, schema+EOS elided)` | 832 / 852.0 / 856 | 2.61x / 1.85x | 1.74x / 1.00x | 81.25 MiB (85.20 MB) | — | — | — | — |
| `ArrowRecordBatchOnlyAlign8Raw (diag: align=8, IPC RecordBatch alone, no env)` | 800 / 820.0 / 824 | — | — | 78.20 MiB (82.00 MB) | — | — | — | — |
*Note: Isolated Consumer Decode+Coalesce is single-thread elapsed time and is NOT like-for-like across formats: ArrowSingleRow (`concat_batches`) and MsgPackDynamic (`ArrayBuilder`s) include row-to-columnar conversion, whereas RkyvZeroCopy and PostcardPositional defer row-to-columnar conversion to DuckDB `Appender::append_row` (see Matched-Write-Path Diagnostics and Separate Instrumented Breakdown below).

Per-run uninstrumented E2E breakdown (3 runs each, execution order, fresh on-disk TempDir DuckDB per run):
  - ArrowSingleRow    : median=23246 r/s (min=21357, max=24635) | runs: [23246 r/s (15 commits: cap=0,deadline=14,disc=1), 24635 r/s (14 commits: cap=0,deadline=13,disc=1), 21357 r/s (16 commits: cap=0,deadline=15,disc=1)]
  - RkyvZeroCopy      : median=50568 r/s (min=48865, max=54687) | runs: [54687 r/s (7 commits: cap=0,deadline=6,disc=1), 50568 r/s (8 commits: cap=0,deadline=7,disc=1), 48865 r/s (8 commits: cap=0,deadline=7,disc=1)]
  - PostcardPositional: median=53538 r/s (min=52707, max=54885) | runs: [52707 r/s (7 commits: cap=0,deadline=6,disc=1), 53538 r/s (7 commits: cap=0,deadline=6,disc=1), 54885 r/s (7 commits: cap=0,deadline=6,disc=1)]
  - MsgPackDynamic    : median=82967 r/s (min=69671, max=84504) | runs: [82967 r/s (5 commits: cap=0,deadline=4,disc=1), 69671 r/s (5 commits: cap=0,deadline=4,disc=1), 84504 r/s (5 commits: cap=0,deadline=4,disc=1)]
  - MsgPack(ArrowVTab): median=80302 r/s | runs: [80302 r/s (5 commits: cap=0,deadline=4,disc=1), 66609 r/s (6 commits: cap=0,deadline=5,disc=1), 80599 r/s (5 commits: cap=0,deadline=4,disc=1)]

=== Matched-Write-Path Diagnostics (outside the prompt's 4 runners: shared ArrowRowCompactor + Appender::append_record_batch) ===
| Diagnostic Runner | Isolated Decode+Compact (ns/row) | E2E DuckDB Throughput (rows/sec, median) | E2E Wall Time (ms, median) | Per-run Samples (execution order) |
| :--- | ---: | ---: | ---: | :--- |
| `Rkyv+ArrayBuilder` | 87.1 | 140974 | 709.3 | 183258 r/s (3 commits: cap=1,deadline=1,disc=1), 117692 r/s (3 commits: cap=0,deadline=2,disc=1), 140974 r/s (3 commits: cap=0,deadline=2,disc=1) |
| `Postcard+ArrayBuilder` | 118.3 | 100900 | 991.1 | 113419 r/s (4 commits: cap=0,deadline=3,disc=1), 92007 r/s (4 commits: cap=0,deadline=3,disc=1), 100900 r/s (4 commits: cap=0,deadline=3,disc=1) |

=== Separate Instrumented Consumer Per-Phase Breakdown (ns/row, 1 instrumented run per runner) ===
Host empty timed-bracket calibration (100k iters, 2 clock reads): 61.9 ns/bracket (=> ~61.9 ns/row for 2-read runners, ~123.7 ns/row for 4-read runners)
| Runner | Clock Reads/Row | Decode/Stage (ns/row) | Append (ns/row) | Commit (ns/row) | Total Consumer Work (ns/row) | Unaccounted elapsed (ns/row) | Instrumented Wall (ms) | Commits (Flush Reasons) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :--- |
| `ArrowSingleRow` | 2 | 22809.8 | 761.1 | 1667.6 | 25238.5 | 11915.1 | 3715.4 | 13 (cap=0,deadline=12,disc=1) |
| `RkyvZeroCopy` | 4 | 228.5 | 3214.1 | 1035.5 | 4478.1 | 14049.4 | 1852.8 | 7 (cap=0,deadline=6,disc=1) |
| `PostcardPositional` | 4 | 307.7 | 2984.7 | 1114.3 | 4406.7 | 15150.9 | 1955.8 | 8 (cap=0,deadline=7,disc=1) |
| `MsgPackDynamic` | 2 | 1362.7 | 613.9 | 922.3 | 2898.9 | 12537.5 | 1543.6 | 6 (cap=0,deadline=5,disc=1) |
| `Rkyv+ArrayBuilder` | 2 | 323.3 | 577.5 | 761.7 | 1662.4 | 9626.9 | 1128.9 | 4 (cap=0,deadline=3,disc=1) |
| `Postcard+ArrayBuilder` | 2 | 368.7 | 544.6 | 1159.5 | 2072.8 | 8562.9 | 1063.6 | 4 (cap=0,deadline=3,disc=1) |

=== MsgPackDynamic Fixed-Schema Missing/Extra-Key 100k E2E Diagnostic ===
  Workload: 100000 rows (30000 rows omit score & trace_id keys, 30000 rows carry 2 extra unknown columns)
  Wire size: min=259 / mean=312.2 / p99=361 bytes, total=29.77 MiB (31.22 MB)
  E2E throughput: median=67997 r/s | runs: [67997 r/s (6 commits: cap=0,deadline=5,disc=1), 75819 r/s (5 commits: cap=0,deadline=4,disc=1), 67383 r/s (6 commits: cap=0,deadline=5,disc=1)]

Baseline correctness verified (aggregates + untimed 10-column row-level scan for all 4 prompt runners + ArrowVTab + Rkyv+ArrayBuilder + Postcard+ArrayBuilder): count(*)=100000, sum(event_id)=5000050000, count(trace_id)=80000, count(score)=90000, errors=5000, payload_bytes=2400000
Drifted100k correctness verified (aggregates + untimed 10-column row-level scan for MsgPackDynamic): count(*)=100000, sum(event_id)=5000050000, count(trace_id)=60000, count(score)=70000, errors=5000, payload_bytes=2400000
test shootout_head_to_head_100k_rows ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 73.26s
```

### Reverse Order Check (`SHOOTOUT_ORDER=reverse` — commit `4cd3060`, remote Linux KVM, 4 vCPU, Intel Xeon Platinum 8581C)
```text
$ SHOOTOUT_ORDER=reverse CXX="ccache clang++" CC="ccache clang" cargo test --release -- --nocapture
Bundled DuckDB version (SELECT version()): v2.0.1
Shootout order (SHOOTOUT_ORDER=reverse): ["MsgPackDynamic", "PostcardPositional", "RkyvZeroCopy", "ArrowSingleRow"]
Arrow IPC Schema+EOS sizes: align=64 -> 648 bytes; align=8 -> 632 bytes

| Format | Bytes/Msg (min / mean / p99) | Shrink vs 64B Full / Elided | Shrink vs 8B Full / Elided | Queue Traffic (MiB / MB) | Producer Encode (ns/row) | Consumer Decode+Coalesce* (ns/row) | E2E DuckDB Throughput (rows/sec, median) | E2E Wall Time (ms, median) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `MsgPackDynamic` | 276 / 314.1 / 323 | 7.08x / 5.01x | 4.72x / 2.71x | 29.96 MiB (31.41 MB) | 731.9 | 492.7 | 75226 | 1329.3 |
| `PostcardPositional` | 111 / 146.5 / 154 | 15.17x / 10.75x | 10.13x / 5.82x | 13.97 MiB (14.65 MB) | 344.4 | 91.0 | 53400 | 1872.7 |
| `RkyvZeroCopy` | 192 / 217.6 / 224 | 10.21x / 7.24x | 6.82x / 3.92x | 20.75 MiB (21.76 MB) | 348.1 | 52.9 | 51032 | 1959.5 |
| `ArrowSingleRow` | 2216 / 2222.4 / 2280 | 1.00x / 0.71x | 0.67x / 0.38x | 211.94 MiB (222.24 MB) | 11472.1 | 11164.2 | 25401 | 3936.8 |

Per-run uninstrumented E2E breakdown (3 runs each, execution order, fresh on-disk TempDir DuckDB per run):
  - MsgPackDynamic    : median=75226 r/s (min=69267, max=95181) | runs: [69267 r/s (6 commits: cap=0,deadline=5,disc=1), 75226 r/s (5 commits: cap=0,deadline=4,disc=1), 95181 r/s (4 commits: cap=0,deadline=3,disc=1)]
  - PostcardPositional: median=53400 r/s (min=52066, max=54487) | runs: [53400 r/s (7 commits: cap=0,deadline=6,disc=1), 54487 r/s (7 commits: cap=0,deadline=6,disc=1), 52066 r/s (8 commits: cap=0,deadline=7,disc=1)]
  - RkyvZeroCopy      : median=51032 r/s (min=48370, max=54830) | runs: [51032 r/s (8 commits: cap=0,deadline=7,disc=1), 48370 r/s (8 commits: cap=0,deadline=7,disc=1), 54830 r/s (7 commits: cap=0,deadline=6,disc=1)]
  - ArrowSingleRow    : median=25401 r/s (min=24454, max=26355) | runs: [24454 r/s (14 commits: cap=0,deadline=13,disc=1), 25401 r/s (14 commits: cap=0,deadline=13,disc=1), 26355 r/s (13 commits: cap=0,deadline=12,disc=1)]
  - MsgPack(ArrowVTab): median=80865 r/s | runs: [82301 r/s (5 commits: cap=0,deadline=4,disc=1), 80865 r/s (5 commits: cap=0,deadline=4,disc=1), 73293 r/s (5 commits: cap=0,deadline=4,disc=1)]

=== Matched-Write-Path Diagnostics (outside the prompt's 4 runners: shared ArrowRowCompactor + Appender::append_record_batch) ===
| Diagnostic Runner | Isolated Decode+Compact (ns/row) | E2E DuckDB Throughput (rows/sec, median) | E2E Wall Time (ms, median) | Per-run Samples (execution order) |
| :--- | ---: | ---: | ---: | :--- |
| `Rkyv+ArrayBuilder` | 80.7 | 134009 | 746.2 | 134009 r/s (3 commits: cap=0,deadline=2,disc=1), 126763 r/s (3 commits: cap=0,deadline=2,disc=1), 151372 r/s (3 commits: cap=0,deadline=2,disc=1) |
| `Postcard+ArrayBuilder` | 122.7 | 96158 | 1040.0 | 94995 r/s (4 commits: cap=0,deadline=3,disc=1), 103154 r/s (4 commits: cap=0,deadline=3,disc=1), 96158 r/s (4 commits: cap=0,deadline=3,disc=1) |

=== Separate Instrumented Consumer Per-Phase Breakdown (ns/row, 1 instrumented run per runner) ===
Host empty timed-bracket calibration (100k iters, 2 clock reads): 74.6 ns/bracket (=> ~74.6 ns/row for 2-read runners, ~149.2 ns/row for 4-read runners)
| Runner | Clock Reads/Row | Decode/Stage (ns/row) | Append (ns/row) | Commit (ns/row) | Total Consumer Work (ns/row) | Unaccounted elapsed (ns/row) | Instrumented Wall (ms) | Commits (Flush Reasons) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :--- |
| `MsgPackDynamic` | 2 | 1316.0 | 598.8 | 970.5 | 2885.2 | 12345.2 | 1523.0 | 6 (cap=0,deadline=5,disc=1) |
| `PostcardPositional` | 4 | 313.6 | 3045.9 | 1104.2 | 4463.8 | 15210.1 | 1967.4 | 8 (cap=0,deadline=7,disc=1) |
| `RkyvZeroCopy` | 4 | 229.8 | 3571.5 | 1153.5 | 4954.7 | 14139.8 | 1909.5 | 7 (cap=0,deadline=6,disc=1) |
| `ArrowSingleRow` | 2 | 26003.9 | 778.8 | 1731.6 | 28514.2 | 12077.4 | 4059.2 | 14 (cap=0,deadline=13,disc=1) |
| `Rkyv+ArrayBuilder` | 2 | 307.5 | 500.8 | 607.3 | 1415.5 | 6245.9 | 766.1 | 3 (cap=1,deadline=1,disc=1) |
| `Postcard+ArrayBuilder` | 2 | 427.0 | 573.7 | 719.2 | 1719.9 | 9540.9 | 1126.1 | 4 (cap=0,deadline=3,disc=1) |

=== MsgPackDynamic Fixed-Schema Missing/Extra-Key 100k E2E Diagnostic ===
  Workload: 100000 rows (30000 rows omit score & trace_id keys, 30000 rows carry 2 extra unknown columns)
  Wire size: min=259 / mean=312.2 / p99=361 bytes, total=29.77 MiB (31.22 MB)
  E2E throughput: median=70933 r/s | runs: [70933 r/s (6 commits: cap=0,deadline=5,disc=1), 61519 r/s (6 commits: cap=0,deadline=5,disc=1), 75466 r/s (5 commits: cap=0,deadline=4,disc=1)]

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 71.62s
```

---

## Local macOS results (manager)

**Machine**: Apple M5 Pro, 18 cores (`hw.perflevel0.physicalcpu` 6, `hw.perflevel1.physicalcpu` 12), 64 GiB RAM, macOS 26.4 (25E246), APFS on the internal SSD (the `tempfile` databases land there), `rustc 1.99.1 (58cf8f9c3 2026-10-13)` through the repository's `rust-toolchain.toml` (the only compiler recorded in `target/.rustc_info.json`; bundled DuckDB was compiled once, before the first run), the system C++ compiler for bundled DuckDB with no `CXX` override. The machine was shared with other agents' prototype runs: 1-minute load average 3.9-5.7 at the start of each invocation. Each invocation's log records `uptime` before and after.

**What was run**: the prompt's command with `--locked` added by the manager so the committed `Cargo.lock` is what runs: `cargo test --release --locked -- --nocapture`, inside `prototypes/p_row_format_shootout/`.

| Commit | What it is | Invocations (default / reverse order) | Result |
| :--- | :--- | ---: | :--- |
| `a1132e1` | first four pipelines | 3 / 0 | 3 of 3 passed (2 tests) |
| `1a31bdd` | after the manager's first asks | 5 / 3 | 8 of 8 passed (3 tests) |
| `4cd3060` | after the 24-item review; the final benchmark code | 3 / 1 | 4 of 4 passed (7 tests) |
| `d51a232` | `FINDINGS.md` only | 5 / 2 | 7 of 7 passed (7 tests) |
| `cfedf39` | final code commit: two test additions, `src/` unchanged since `4cd3060` | 3 / 1 | 4 of 4 passed (8 tests) |

The ranges below pool the 15 invocations on `4cd3060`, `d51a232` and `cfedf39`, which share one `src/` (`git diff 4cd3060..cfedf39 -- src Cargo.toml Cargo.lock` is empty). Each invocation makes 3 end-to-end runs per runner, so "all runs" is 45 runs. All figures in this section are *measured (local macOS)*.

| Runner | Encode (ns/row) | Isolated decode (ns/row) | E2E rows/sec, median of each invocation | E2E rows/sec, all 45 runs | Commits per run |
| :--- | ---: | ---: | ---: | ---: | ---: |
| `ArrowSingleRow` | 3,962-4,183 | 3,571-3,731 (with `concat_batches`) | 187,702-202,473 | 181,636-202,601 | 2 |
| `RkyvZeroCopy` | 126-137 | 14.7-16.3 (access only) | 1,062,451-1,202,849 | 996,480-1,220,679 | 2 |
| `PostcardPositional` | 138-175 | 36.1-40.1 (decode only) | 1,045,370-1,142,798 | 1,015,030-1,167,529 | 2 |
| `MsgPackDynamic` | 273-334 | 201-222 (with `ArrayBuilder`) | 1,298,271-1,402,021 | 1,239,089-1,470,528 | 2 |
| `Rkyv+ArrayBuilder` (diagnostic) | as rkyv | 31.0-37.3 (with `ArrayBuilder`) | 2,463,540-2,831,391 | 2,004,247-2,855,718 | 2 |
| `Postcard+ArrayBuilder` (diagnostic) | as postcard | 52.9-60.2 (with `ArrayBuilder`) | 2,173,204-2,478,248 | 1,582,585-2,516,720 | 2 |
| `MsgPack(ArrowVTab)` (diagnostic) | as MsgPack | - | - | 1,356,430-1,593,566 | 2 |
| MsgPack, drifted 100k (diagnostic) | - | - | - | 1,241,256-1,489,140 | 2 |

Ratios of the per-invocation medians, each taken within one invocation so both sides saw the same load:

| Ratio | Range over 15 invocations | Median |
| :--- | ---: | ---: |
| `MsgPackDynamic` over `RkyvZeroCopy` (prompt runners) | 1.11x-1.24x | 1.17x |
| `MsgPackDynamic` over `PostcardPositional` (prompt runners) | 1.16x-1.26x | 1.22x |
| `Rkyv+ArrayBuilder` over `MsgPackDynamic` (matched write path) | 1.82x-2.09x | 2.01x |
| `Postcard+ArrayBuilder` over `MsgPackDynamic` (matched write path) | 1.64x-1.80x | 1.69x |
| `Rkyv+ArrayBuilder` over `RkyvZeroCopy` (same wire format, other write path) | 2.07x-2.59x | 2.34x |
| `Postcard+ArrayBuilder` over `PostcardPositional` (same wire format, other write path) | 2.00x-2.21x | 2.07x |
| `RkyvZeroCopy` over `PostcardPositional` (prompt runners) | 0.97x-1.08x | 1.05x |
| Isolated decode+compact, `MsgPackDynamic` over `Rkyv+ArrayBuilder` | 5.75x-6.67x | 6.34x |
| Isolated decode+compact, `MsgPackDynamic` over `Postcard+ArrayBuilder` | 3.41x-3.89x | 3.68x |

Instrumented consumer phases, one instrumented run per runner per invocation (ns/row, range over 15). The empty timed bracket measured 30.2-34.6 ns here, so a 4-read runner carries about 62 ns/row of timer cost and a 2-read runner about 31; the decode figures of the row formats are of that size, so read them from the isolated column above, not from here:

| Runner | Clock reads/row | Decode/stage | Append | Commit | Unaccounted elapsed |
| :--- | ---: | ---: | ---: | ---: | ---: |
| `ArrowSingleRow` | 2 | 3,424-3,851 | 145-158 | 128-157 | 1,118-1,292 |
| `RkyvZeroCopy` | 4 | 24.4-28.6 | 397-450 | 126-148 | 330-397 |
| `PostcardPositional` | 4 | 50.8-56.0 | 394-454 | 124-151 | 335-421 |
| `MsgPackDynamic` | 2 | 225-243 | 143-186 | 124-170 | 146-285 |
| `Rkyv+ArrayBuilder` | 2 | 33.0-49.9 | 143-190 | 123-150 | 76.9-115 |
| `Postcard+ArrayBuilder` | 2 | 62.6-75.8 | 141-164 | 120-137 | 69.4-149 |

Within one invocation `append_row` (either row format) cost 2.2x-3.1x the `MsgPackDynamic` batch append, median 2.7x.

Wire sizes, the Arrow size diagnostics and `SELECT version()` (`v2.0.1`) are identical to the remote output.

### Where the two machines differ

- **Commits per run.** Locally every runner, in all 45 runs, flushed exactly twice on the row cap (`cap=2,deadline=0,disc=0`). Remotely no prompt runner ever reached the cap: 4-16 commits per run, all but the last on the 250 ms deadline. So on a fast machine the 100k benchmark never takes the deadline or partial-window branch; only the three `coalescing_*` tests do. On the slow one the benchmark is a deadline-flush benchmark, and a faster runner also commits less often.
- **Absolute throughput.** Local is about 8x remote for `ArrowSingleRow` and 16x-24x for the others. The two sets of numbers are comparable in ordering, not in size.
- **Cost of the `append_row` path.** About 2.7x a batch append locally, about 5x-6x remotely.
- **Where the time goes.** The unaccounted residual is the largest single item for every non-Arrow runner remotely (6-15 us/row) and a minority locally (0.07-0.42 us/row).
- **Postcard on the matched path.** `Postcard+ArrayBuilder` leads MsgPack by 1.64x-1.80x locally and 1.22x-1.28x remotely.
- **rkyv against postcard on the `append_row` path.** Postcard is slightly ahead remotely (1.05x-1.06x); locally neither leads consistently.

Nothing passed on one machine and failed on the other.

### Quoted local output, commit `cfedf39`

Run 2 of 3 in default order on the final code commit (`ai_tmp/proto/local-runs/cfedf39-run2.log` in the manager's worktree; 1-minute load average 4.73 before). Commits after `cfedf39` touch only `FINDINGS.md`.

```text
$ cargo test --release --locked -- --nocapture
     Running tests/shootout.rs (target/release/deps/shootout-f1d0828d4eef2c13)

running 8 tests
test shootout_order_requires_exact_permutation ... ok
test zero_copy_borrowed_pointers_lie_inside_wire_buffer ... ok
test coalescing_busy_queue_deadline_check_all_consumers ... ok
test coalescing_deadline_flush_all_consumers ... ok
test coalescing_partial_final_window_all_consumers ... ok
test msgpack_dynamic_handles_per_row_schema_drift ... ok
test roundtrip_all_100k_events_all_formats ... ok

=== Head-to-Head Single-Row Wire Format Shootout (100,000 rows, 4 producers -> bounded MPSC(16384) -> 1 consumer -> on-disk DuckDB, 50k rows / 250ms tx coalescing) ===
Bundled DuckDB version (SELECT version()): v2.0.1
Shootout order (SHOOTOUT_ORDER=<default>): ["ArrowSingleRow", "RkyvZeroCopy", "PostcardPositional", "MsgPackDynamic"]
Arrow IPC Schema+EOS sizes: align=64 -> 648 bytes; align=8 -> 632 bytes

| Format | Bytes/Msg (min / mean / p99) | Shrink vs 64B Full / Elided | Shrink vs 8B Full / Elided | Queue Traffic (MiB / MB) | Producer Encode (ns/row) | Consumer Decode+Coalesce* (ns/row) | E2E DuckDB Throughput (rows/sec, median) | E2E Wall Time (ms, median) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `ArrowSingleRow` | 2216 / 2222.4 / 2280 | 1.00x / 0.71x | 0.67x / 0.38x | 211.94 MiB (222.24 MB) | 4050.7 | 3660.9 | 197124 | 507.3 |
| `RkyvZeroCopy` | 192 / 217.6 / 224 | 10.21x / 7.24x | 6.82x / 3.92x | 20.75 MiB (21.76 MB) | 130.2 | 15.9 | 1189367 | 84.1 |
| `PostcardPositional` | 111 / 146.5 / 154 | 15.17x / 10.75x | 10.13x / 5.82x | 13.97 MiB (14.65 MB) | 141.8 | 37.1 | 1117164 | 89.5 |
| `MsgPackDynamic` | 276 / 314.1 / 323 | 7.08x / 5.01x | 4.72x / 2.71x | 29.96 MiB (31.41 MB) | 285.3 | 206.6 | 1367341 | 73.1 |
| `ArrowRecordBatchOnly (diag: align=64, 32B env + IPC RecordBatch, schema+EOS elided)` | 1568 / 1574.4 / 1632 | 1.41x / 1.00x | 0.94x / 0.54x | 150.15 MiB (157.44 MB) | — | — | — | — |
| `ArrowRecordBatchOnlyRaw (diag: align=64, IPC RecordBatch alone, no env)` | 1536 / 1542.4 / 1600 | — | — | 147.09 MiB (154.24 MB) | — | — | — | — |
| `ArrowSingleRowAlign8 (diag: align=8, 32B env + full IPC stream)` | 1464 / 1484.0 / 1488 | 1.50x / 1.06x | 1.00x / 0.57x | 141.53 MiB (148.40 MB) | — | — | — | — |
| `ArrowRecordBatchOnlyAlign8 (diag: align=8, 32B env + IPC RecordBatch, schema+EOS elided)` | 832 / 852.0 / 856 | 2.61x / 1.85x | 1.74x / 1.00x | 81.25 MiB (85.20 MB) | — | — | — | — |
| `ArrowRecordBatchOnlyAlign8Raw (diag: align=8, IPC RecordBatch alone, no env)` | 800 / 820.0 / 824 | — | — | 78.20 MiB (82.00 MB) | — | — | — | — |
*Note: Isolated Consumer Decode+Coalesce is single-thread elapsed time and is NOT like-for-like across formats: ArrowSingleRow (`concat_batches`) and MsgPackDynamic (`ArrayBuilder`s) include row-to-columnar conversion, whereas RkyvZeroCopy and PostcardPositional defer row-to-columnar conversion to DuckDB `Appender::append_row` (see Matched-Write-Path Diagnostics and Separate Instrumented Breakdown below).

Per-run uninstrumented E2E breakdown (3 runs each, execution order, fresh on-disk TempDir DuckDB per run):
  - ArrowSingleRow    : median=197124 r/s (min=191911, max=199635) | runs: [197124 r/s (2 commits: cap=2,deadline=0,disc=0), 191911 r/s (2 commits: cap=2,deadline=0,disc=0), 199635 r/s (2 commits: cap=2,deadline=0,disc=0)]
  - RkyvZeroCopy      : median=1189367 r/s (min=1185442, max=1220679) | runs: [1189367 r/s (2 commits: cap=2,deadline=0,disc=0), 1220679 r/s (2 commits: cap=2,deadline=0,disc=0), 1185442 r/s (2 commits: cap=2,deadline=0,disc=0)]
  - PostcardPositional: median=1117164 r/s (min=1064185, max=1122536) | runs: [1064185 r/s (2 commits: cap=2,deadline=0,disc=0), 1122536 r/s (2 commits: cap=2,deadline=0,disc=0), 1117164 r/s (2 commits: cap=2,deadline=0,disc=0)]
  - MsgPackDynamic    : median=1367341 r/s (min=1356801, max=1470528) | runs: [1356801 r/s (2 commits: cap=2,deadline=0,disc=0), 1367341 r/s (2 commits: cap=2,deadline=0,disc=0), 1470528 r/s (2 commits: cap=2,deadline=0,disc=0)]
  - MsgPack(ArrowVTab): median=1562497 r/s | runs: [1556072 r/s (2 commits: cap=2,deadline=0,disc=0), 1578651 r/s (2 commits: cap=2,deadline=0,disc=0), 1562497 r/s (2 commits: cap=2,deadline=0,disc=0)]

=== Matched-Write-Path Diagnostics (outside the prompt's 4 runners: shared ArrowRowCompactor + Appender::append_record_batch) ===
| Diagnostic Runner | Isolated Decode+Compact (ns/row) | E2E DuckDB Throughput (rows/sec, median) | E2E Wall Time (ms, median) | Per-run Samples (execution order) |
| :--- | ---: | ---: | ---: | :--- |
| `Rkyv+ArrayBuilder` | 31.0 | 2780951 | 36.0 | 2775311 r/s (2 commits: cap=2,deadline=0,disc=0), 2841912 r/s (2 commits: cap=2,deadline=0,disc=0), 2780951 r/s (2 commits: cap=2,deadline=0,disc=0) |
| `Postcard+ArrayBuilder` | 54.5 | 2246556 | 44.5 | 2265947 r/s (2 commits: cap=2,deadline=0,disc=0), 2246556 r/s (2 commits: cap=2,deadline=0,disc=0), 2227643 r/s (2 commits: cap=2,deadline=0,disc=0) |

=== Separate Instrumented Consumer Per-Phase Breakdown (ns/row, 1 instrumented run per runner) ===
Host empty timed-bracket calibration (100k iters, 2 clock reads): 31.4 ns/bracket (=> ~31.4 ns/row for 2-read runners, ~62.8 ns/row for 4-read runners)
| Runner | Clock Reads/Row | Decode/Stage (ns/row) | Append (ns/row) | Commit (ns/row) | Total Consumer Work (ns/row) | Unaccounted elapsed (ns/row) | Instrumented Wall (ms) | Commits (Flush Reasons) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :--- |
| `ArrowSingleRow` | 2 | 3463.1 | 146.3 | 135.2 | 3744.6 | 1246.9 | 499.2 | 2 (cap=2,deadline=0,disc=0) |
| `RkyvZeroCopy` | 4 | 25.1 | 400.7 | 127.5 | 553.3 | 372.3 | 92.6 | 2 (cap=2,deadline=0,disc=0) |
| `PostcardPositional` | 4 | 52.1 | 400.8 | 129.6 | 582.5 | 381.6 | 96.4 | 2 (cap=2,deadline=0,disc=0) |
| `MsgPackDynamic` | 2 | 232.8 | 151.7 | 146.5 | 531.1 | 228.5 | 76.0 | 2 (cap=2,deadline=0,disc=0) |
| `Rkyv+ArrayBuilder` | 2 | 33.1 | 150.7 | 127.6 | 311.4 | 95.3 | 40.7 | 2 (cap=2,deadline=0,disc=0) |
| `Postcard+ArrayBuilder` | 2 | 62.6 | 144.7 | 125.0 | 332.3 | 139.8 | 47.2 | 2 (cap=2,deadline=0,disc=0) |

=== MsgPackDynamic Fixed-Schema Missing/Extra-Key 100k E2E Diagnostic ===
  Workload: 100000 rows (30000 rows omit score & trace_id keys, 30000 rows carry 2 extra unknown columns)
  Wire size: min=259 / mean=312.2 / p99=361 bytes, total=29.77 MiB (31.22 MB)
  E2E throughput: median=1438144 r/s | runs: [1438144 r/s (2 commits: cap=2,deadline=0,disc=0), 1419038 r/s (2 commits: cap=2,deadline=0,disc=0), 1443509 r/s (2 commits: cap=2,deadline=0,disc=0)]

Baseline correctness verified (aggregates + untimed 10-column row-level scan for all 4 prompt runners + ArrowVTab + Rkyv+ArrayBuilder + Postcard+ArrayBuilder): count(*)=100000, sum(event_id)=5000050000, count(trace_id)=80000, count(score)=90000, errors=5000, payload_bytes=2400000
Drifted100k correctness verified (aggregates + untimed 10-column row-level scan for MsgPackDynamic): count(*)=100000, sum(event_id)=5000050000, count(trace_id)=60000, count(score)=70000, errors=5000, payload_bytes=2400000
test shootout_head_to_head_100k_rows ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.09s
```

---

## Constructs the product crates forbid (manager)

The repository's invariants bind the product crates, not this directory, but what the prototype needed is itself a finding:

- **`unsafe`: none.** No `unsafe` block in `src/` or `tests/` (checked by the manager: `grep -rn unsafe src tests` has no match). Validated `rkyv::access` needs none. `rkyv::access_unchecked`, which skips validation, is `unsafe`; it was not used and its speed was not measured.
- **Lints the product rejects are used throughout the library code**, not only in tests: `expect` and `unwrap`, `assert!` and `assert_eq!`, `panic!` (in `resolve_shootout_order`), slice indexing, `as` casts, and one `#[allow(clippy::too_many_arguments)]` where the product requires `#[expect(..., reason = "...")]`. None is needed by a wire format itself; a product implementation would return errors instead. A malformed message panics the consumer here.
- **Dependencies**: `duckdb` and eight more direct dependencies, each of which would need a decision note under the product's rules: `arrow` (only to turn on its `ipc` feature), `rkyv`, `postcard`, `rmp-serde`, `serde`, `crossbeam-channel`, `bytes` and `tempfile`.

---

## Deviations & Recorded Assumptions

1. **Direct `arrow = { version = "60", default-features = false, features = ["ipc"] }` dependency**:
   - In `duckdb 1.20001.0`, `duckdb` depends on `arrow = "60"` with `default-features = false, features = ["prettyprint", "ffi"]`, omitting `ipc`. Adding `arrow = { version = "60", default-features = false, features = ["ipc"] }` unifies cleanly onto the exact same `arrow 60.2.0` crate (reported by builder from `cargo tree -p arrow-ipc -i`), exposing `duckdb::arrow::ipc` without duplicate Arrow versions.
2. **`ArrowSingleRow` envelope prefix & alignment diagnostics**:
   - `ArrowSingleRow` writes a 32-byte little-endian binary envelope prefix (`u32 + u16 + i64 + u16 + 16B table_name`) followed by a full self-contained `StreamWriter` IPC stream (Schema + RecordBatch + EOS) so per-row metadata stays uniform across formats without stringifying metadata into Arrow schemas.
   - Added size-only diagnostic rows for schema-elided `align=64` and for both full and schema-elided `align=8` IPC messages.
3. **Native binary encoding for `payload_tag` without extra crates**:
   - Default `serde` serializes `Vec<u8>`/`&[u8]` via `serialize_seq`, which would encode `payload_tag` as a 24-element MessagePack integer array and prevent `&[u8]` borrowing. Minimal internal `serde_bytes_wire` and `serde_opt_bytes_wire` helpers encode native binary and enable zero-copy `&[u8]` borrowing in `postcard` and `rmp-serde`.
4. **DuckDB `SUM(BIGINT)` return type**:
   - DuckDB `v2.0.1` returns `HUGEINT` (`i128`) for `SUM(BIGINT)`; the verification query preserves the prompt's exact SQL `SELECT count(*), sum(event_id), count(trace_id) FROM events` and reads column 1 as `i128`.
5. **Channel capacity, fast-path receive, and test mutex**:
   - `CHANNEL_BOUND = 16_384` for the bounded `crossbeam_channel::<Bytes>`.
   - All consumers share `recv_with_deadline` (`try_recv()` fast path with deadline checked every 256 rows and `recv_deadline` when empty).
   - `TEST_SERIAL_LOCK` in `tests/shootout.rs` stops the tests that acquire it from overlapping each other under `cargo test`'s parallel runner, nothing more.
6. **C++ compiler env for bundled DuckDB build (reported by builder)**:
   - Default `g++ -O3` compilation of `libduckdb-sys 1.20001.0`'s 143 bundled DuckDB C++ unity files exceeded the remote runner's 10-minute per-command timeout; passing `CXX="ccache clang++" CC="ccache clang"` compiled the exact same bundled DuckDB release target without changing `Cargo.toml` or `Cargo.lock`.

---

## What Could Not Be Tested

- **Cross-process / socket transport for `rkyv`**: this harness passes `Bytes` in-process via `crossbeam_channel` where `Bytes::from_owner(AlignedVec)` preserves alignment; transport copy/framing costs or `rkyv`'s `unaligned` wire feature across sockets/UDS were not measured here.
- **Bare-metal / unthrottled local NVMe commit scaling**: on this remote 4-vCPU KVM container, 5 threads share 4 vCPUs and windows flushed on the 250 ms deadline 3–15 times per 100k rows for the four prompt runners (1–3 times for the two matched-path diagnostics).
- **True DDL-evolving dynamic schema drift**: keeping extra columns, type promotion, `ALTER TABLE` schema evolution, and recovering after a malformed row were not implemented or measured.

### Still unknown (manager)

- **CPU time.** Every timing is elapsed time. Thread CPU time was never measured, so hypothesis 2a is held only in that sense.
- **Order effects on the two matched-path diagnostics.** They always run after the four prompt runners, rkyv then postcard. The four prompt runners were measured in both orders on both machines and did not change rank.
- **Other shapes of the workload.** One row shape (10 columns, about 150-320 bytes encoded), one producer count (4), one queue bound (16,384), one row count (100,000, exactly two full windows), one fresh database per run. Wider rows, more producers, a long-lived database and sustained ingest were not tried.
- **A tuned Arrow runner end to end.** The 8-byte-aligned and schema-elided Arrow figures are sizes only; no such runner was queued, decoded or timed.
- **rkyv across a process boundary.** Alignment holds here because an `AlignedVec` is handed over in-process. The cost of an aligned copy or of the `unaligned` format on a socket was not measured.
- **Real schema drift.** Keeping new columns, type promotion and recovery after a bad row are not implemented.
- **Why the remote residual is 6-15 us/row.** The scheduling explanation is an inference.
- **A truly idle machine.** Both machines were shared: the remote container has 4 vCPUs for 5 threads, and the local one carried a load average of 4-6 from other work.

---

## Review of 1a31bdd

1. **fixed** — Added `Rkyv+ArrayBuilder` and `Postcard+ArrayBuilder` matched-write-path diagnostic runners sharing `ArrowRowCompactor` + `Appender::append_record_batch` (isolated decode+compact, 3 E2E runs, commits/flush reasons, instrumented phase rows, and untimed 10-column row-level checks), leaving the four prompt runners unchanged.
2. **fixed** — Added `IpcWriteOptions::try_new(8, false, MetadataVersion::V5)` size-only rows for 8-byte-aligned full stream (`1,484.0 B`) and schema-elided `RecordBatch` (`852.0 B` with envelope / `820.0 B` raw), with shrink ratios reported against all four Arrow baselines.
3. **fixed** — Replaced the single barrier with a two-barrier start gate (`ready_barrier` -> consumer records `Instant::now()` -> `go_barrier`) across `run_e2e_once`, `run_instrumented_phase_breakdown`, matched-path diagnostics, and `run_msgpack_drifted_100k_diagnostic`.
4. **fixed** — Updated `parse_shootout_order` to enforce an exact 4-format permutation (rejecting missing or duplicate entries) and added `shootout_order_requires_exact_permutation`.
5. **fixed** — Added untimed `verify_all_rows_exact` / `verify_all_rows_exact_drifted` scanning all 10 columns ordered by `event_id` (bit-exact floats) once per runner outside any timer.
6. **fixed** — Added untimed `roundtrip_all_100k_events_all_formats` asserting `decode(encode(event))` matches every envelope field and every row column across all 100,000 events for all four formats.
7. **fixed** — Added `coalescing_partial_final_window_all_consumers` (257 rows, 100-row cap -> 2 cap + 1 partial disconnect) and `coalescing_deadline_flush_all_consumers` (40 rows -> 350 ms pause -> 40 rows -> >=2 commits, >=1 deadline flush, zero row loss) covering all four prompt consumers plus both compacted diagnostics.
8. **fixed** — Added `FlushReasons { row_cap, deadline, disconnect }` printed beside commits on every run, and documented the 256-row deadline check cadence and inside-window vs after-window append placement in `FINDINGS.md`.
9. **fixed** — Added `calibrate_empty_timed_bracket_ns(100_000)` printed with per-runner clock-read counts above the phase table (`61.9 ns/bracket` default, `74.6 ns/bracket` reverse), and renamed `Channel Wait / Other` to `Unaccounted elapsed`.
10. **fixed** — Stored paired `E2eRunSample`s printed in execution order so `MsgPack(ArrowVTab)` throughput and commits stay paired 1-to-1, and moved `register_table_function::<ArrowVTab>("arrow")` into DB setup before the start gate for both uninstrumented and instrumented paths.
11. **fixed** — Split closing verification output into separate, unambiguous `Baseline correctness verified` and `Drifted100k correctness verified` lines.
12. **fixed** — Asserted both `matches!(err, rmp_serde::decode::Error::TypeMismatch(_))` and exact `err.to_string() == "wrong msgpack marker FixStr(3)"` in `msgpack_dynamic_handles_per_row_schema_drift`.
13. **fixed** — Queried `SELECT version()` from DuckDB once and printed `Bundled DuckDB version (SELECT version()): v2.0.1` in the test output.
14. **fixed** — Qualified Hypothesis 1 verdict to the measured default 64-byte self-contained Arrow configuration alongside 64B schema-elided and 8B full/schema-elided rows, and replaced "still requires 1,542.4 bytes" with "uses, in this configuration".
15. **fixed** — Split Hypothesis 2 into single-thread elapsed time / non-like-for-like decode, prompt-pipeline E2E ordering, and matched-path format comparison, and stated that tests assert function rather than either hypothesis.
16. **fixed** — Renamed the MsgPack capability to "missing-key and unknown-key tolerance for a fixed schema" and listed what is not shown (keeping new columns, type promotion, schema evolution, recovery after a bad row).
17. **fixed** — Separated source reading of `duckdb-1.20001.0/src/appender/mod.rs:149-178` from measured `append_row` vs `append_record_batch` timings, and replaced "biggest bottleneck" with "largest named work phase".
18. **fixed** — Labeled `Unaccounted elapsed` as a subtraction residual, labeled the wakeup/vCPU explanation as an inference, and scoped each quoted range strictly to its exact table.
19. **fixed** — Removed the inaccurate claim that `concat_batches` requires identical schemas while retaining the 32-byte envelope-prefix framing choice.
20. **fixed** — Clarified that sockets/pipes do not misalign buffers by themselves (they simply do not guarantee alignment) and that `rkyv`'s `unaligned` feature is a wire-format choice shared by both ends.
21. **fixed** — Removed the local macOS comparison sentence against `a1132e1` and left `## Local macOS results` to the manager.
22. **fixed** — Narrowed the `TEST_SERIAL_LOCK` description to stopping the tests that acquire it from overlapping each other, nothing more.
23. **fixed** — Marked the machine description, `g++` timeout history, and `cargo tree` check explicitly as reported by the builder (not printed inside the quoted test output).
24. **fixed** — Replaced the earlier prediction about batched `rkyv`/`postcard` with the measured results of `Rkyv+ArrayBuilder` (`140,974 r/s` default / `134,009 r/s` reverse) and `Postcard+ArrayBuilder` (`100,900 r/s` default / `96,158 r/s` reverse).

---

## Reviews and who made them (manager)

| Review | Reviewer | Scope | Where |
| :--- | :--- | :--- | :--- |
| Manager's read of `a1132e1` | Claude Fable 5.2 (manager) | whole diff; six asks typed to the builder | answered in `1a31bdd` |
| First independent review | Codex `gpt-6-astra`, read-only, ran no code | `1a31bdd`: fairness, vacuous tests, both verdicts | merged with the manager's own points into the 24 items of `REVIEW-1a31bdd.md`; resolutions in `## Review of 1a31bdd` above (builder: Gemini Neon, high) |
| Second independent pass | Codex `gpt-6-astra`, read-only, ran no code | `d51a232`: were the 24 fixed, can the new tests pass vacuously, are the matched-path runners like for like, does the prose match the quoted output | below |

The manager checked these reviewer claims against source before passing them on: `IpcWriteOptions::default()` has alignment 64 and accepts 8, 16 and 32 (`arrow-ipc-60.2.0/src/writer.rs`); `concat_batches` ignores the input batches' schemas (`arrow-select-60.2.0/src/concat.rs`); `append_row` collects three `Vec`s per row (`duckdb-1.20001.0/src/appender/mod.rs:149-178`).

### Second pass on `d51a232`: findings

The reviewer confirmed 23 of the 24 items fixed, that all four headline consumers delegate to the `_with_window` functions the tests exercise, that `verify_all_rows_exact` cannot truncate its comparison, and that the matched-path runners use the same compactor, window policy, flush sequence and start gate as `MsgPackDynamic`. Its verdicts: hypothesis 1 "yes, approximately" as qualified; hypothesis 2 "partly" is supported, the chief limit being that CPU time was never measured.

| # | Finding | Verdict | Resolution (all by the manager, with the builder idle at `DONE d51a232`) |
| ---: | :--- | :--- | :--- |
| 1 | Item 18 only partly fixed: "3-16 deadline flushes" should be 3-15 for the prompt runners | accepted | Text corrected under `## What Could Not Be Tested`. |
| 2 | "3.9x-5.5x" should be 4.0x-6.1x | accepted | Text corrected in hypothesis 2 (a). |
| 3 | `roundtrip_all_100k_events_all_formats` has no count assertion, so a shortened workload would pass | accepted | `assert_eq!(checked, TOTAL_ROWS)` added in `cfedf39`. |
| 4 | The deadline test never reaches the 256-row busy-queue check; removing that check would go unnoticed | accepted | `coalescing_busy_queue_deadline_check_all_consumers` added in `cfedf39`: 1,000 queued messages, 0 ms window, expects exactly 3 deadline flushes and 1 disconnect flush for all six consumers. The manager disabled the check locally and saw the test fail (`commits` 1, expected 4), then restored the source. |
| 5 | "Reflects the write path, not the wire formats" and "isolate the wire formats" overstate causal isolation | accepted | Both sentences reworded, with the two limits stated. |
| 6 | Matched-path diagnostics always run last in a fixed order | accepted, not fixed | Recorded under `### Still unknown`. |
| 7 | "1,542.4 -> 820 bytes" is the whole RecordBatch message, not its body | accepted | Text corrected in hypothesis 1. |
| 8 | The pause in the deadline test is uncoordinated and could fail under extreme scheduling | accepted, not fixed | The pause is 350 ms against a 250 ms window. It passed in all 15 full local invocations that contain it; the builder reports the same for its remote runs. |

The two tests the manager added in `cfedf39` were also run on Linux: at the manager's request the builder pulled and ran the gate once at `cf5d3ec` on the remote container and reported `test result: ok. 8 passed; 0 failed`, finished in 76.41 s, with `coalescing_busy_queue_deadline_check_all_consumers ... ok` (read from the builder's pane; that run's table is not quoted here, and the remote figures above remain those of `4cd3060`).

One further observation by the manager: every test but two takes one mutex and unwraps it, so the first failing test poisons the lock and the others fail after it. Read only the first failure.
