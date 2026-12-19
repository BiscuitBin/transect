# Prototype r1 Findings: Head-to-Head Single-Row Wire Format Shootout

## Measurement Machine & Toolchain

Every measured number in this document was collected on the following machine unless explicitly noted otherwise:

- **Environment**: Remote Linux container (KVM full virtualization)
- **OS / Kernel**: Ubuntu 24.04.5 LTS (`Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64`)
- **CPU**: `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz` — 1 socket, **4 cores** (4 vCPUs, 1 thread/core)
- **Memory**: 15 GiB RAM
- **Rust toolchain**: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **C++ compiler (for bundled DuckDB)**: `clang++` / `clang` via `ccache` (`CXX="ccache clang++" CC="ccache clang"`, `-O3`)
- **Pinned crate versions (`Cargo.lock`)**: `duckdb 1.20001.0` (bundled DuckDB 2.0.1), `arrow 60.2.0` (`arrow-ipc 60.2.0`), `rkyv 0.8.18`, `postcard 1.2.0`, `rmp-serde 1.3.1`, `serde 1.0.230`, `crossbeam-channel 0.5.17`, `bytes 1.12.2`, `tempfile 3.27.0`

---

## Hypothesis Verdicts

### Hypothesis 1 — Wire Size Reduction (5x–12x vs `ArrowSingleRow`)
> *"All three row-oriented formats (`RkyvZeroCopy`, `PostcardPositional`, `MsgPackDynamic`) shrink per-message wire size by roughly 5x–12x compared to `ArrowSingleRow`."*

**Verdict: `held`** (exceeded 12x for `PostcardPositional` against full Arrow IPC streams; all three fall squarely inside 5x–12x even against the schema-elided RecordBatch-only Arrow baseline).

Each `ArrowSingleRow` message on the wire is a **32-byte binary metadata envelope prefix** (`producer_id: u32`, `schema_version: u16`, `ingested_ts_us: i64`, `table_name_len: u16`, 16-byte `table_name`) followed by a **full self-contained Arrow IPC stream** (`StreamWriter`: Schema message + 1-row RecordBatch message + 8-byte EOS marker; `Schema + EOS = 648 bytes`). Because a connection-scoped IPC stream could elide the repeated Schema + EOS message out-of-band, we also report a size-only diagnostic row (`ArrowRecordBatchOnly`, verified exact to the byte: `full == 32B env + 648B schema+EOS + RecordBatch`):

| Format | Mean Bytes/Msg (remote Linux KVM, 4 vCPU) | Shrink vs Full Arrow Stream (`2,222.4 B`) | Shrink vs Schema-Elided Arrow (`1,574.4 B`, 32B env + RecordBatch) | Total Queue Traffic (100k msgs) |
| :--- | ---: | ---: | ---: | ---: |
| `ArrowSingleRow` (32B env + full IPC stream) | 2,222.4 B | 1.00x | 0.71x | 211.94 MiB (222.24 MB) |
| `ArrowRecordBatchOnly` (size-only diag, schema+EOS=648B elided) | 1,574.4 B | 1.41x | 1.00x | 150.15 MiB (157.44 MB) |
| `ArrowRecordBatchOnlyRaw` (size-only diag, IPC RecordBatch alone, no env) | 1,542.4 B | — | — | 147.09 MiB (154.24 MB) |
| `MsgPackDynamic` (named map + envelope) | 314.1 B | **7.08x** | **5.01x** | 29.96 MiB (31.41 MB) |
| `RkyvZeroCopy` (aligned archive + envelope) | 217.6 B | **10.21x** | **7.24x** | 20.75 MiB (21.76 MB) |
| `PostcardPositional` (positional varint + envelope) | 146.5 B | **15.17x** | **10.75x** | 13.97 MiB (14.65 MB) |

Even when the 648-byte Arrow IPC schema+EOS overhead is completely elided, a single-row Arrow `RecordBatch` still requires **1,542.4 bytes raw / 1,574.4 bytes with envelope** due to Flatbuffers `RecordBatch` metadata and 64-byte buffer alignment padding across 10 columns' validity, offset, and value buffers. All three row-oriented formats deliver a **5.01x–10.75x** reduction against schema-elided Arrow and **7.08x–15.17x** against self-contained Arrow IPC streams.

---

### Hypothesis 2 — CPU Time, End-to-End DuckDB Throughput, and Schema Drift
> *"`RkyvZeroCopy` and `PostcardPositional` achieve the lowest producer+consumer CPU time for known schemas, while `MsgPackDynamic` + consumer-side `ArrayBuilder` compaction comes within ~1.5x–2x of their end-to-end DuckDB commit throughput while supporting arbitrary per-row schema drift."*

**Verdict: `partly`** — the producer+isolated-decode CPU prediction held, **but end-to-end DuckDB ingestion throughput inverted the expected ordering**: `MsgPackDynamic` + `ArrayBuilder` compaction did not trail `RkyvZeroCopy` and `PostcardPositional` by 1.5x–2x; it **beat both of them by ~1.39x–1.48x** end-to-end (**73,233 rows/sec** vs **52,539** and **49,528 rows/sec** on this remote Linux KVM 4-vCPU container), and **schema drift with a fixed `MsgPackRowDe` struct has explicit limitations** documented below.

#### 1. Why the Isolated `Decode+Coalesce` Column Is Not Like-for-Like
- On isolated encode + decode CPU (remote Linux KVM, 4 vCPU, median of 3 runs over 100k rows):
  - `RkyvZeroCopy`: **357.8 ns** encode + **74.9 ns** decode = **432.7 ns/row**
  - `PostcardPositional`: **412.9 ns** encode + **78.8 ns** decode = **491.7 ns/row**
  - `MsgPackDynamic`: **680.1 ns** encode + **419.7 ns** decode+compact = **1,099.8 ns/row**
  - `ArrowSingleRow`: **12,446.1 ns** encode + **12,412.8 ns** decode+concat = **24,858.9 ns/row**
- However, isolated `Decode+Coalesce` includes **row-to-columnar compaction** for `ArrowSingleRow` (`concat_batches`) and `MsgPackDynamic` (`ArrayBuilder`s), whereas `RkyvZeroCopy` and `PostcardPositional` **defer row-to-columnar conversion into DuckDB's `Appender::append_row`**.
- The separate instrumented per-phase consumer breakdown (remote Linux KVM, 4 vCPU, default order) exposes the real cost:
  - `RkyvZeroCopy`: `242.5 ns/row` decode + **`3,789.3 ns/row` `Appender::append_row`** + `1,227.0 ns/row` commit = **`5,258.8 ns/row`** total consumer work.
  - `PostcardPositional`: `342.4 ns/row` decode + **`3,419.7 ns/row` `Appender::append_row`** + `1,238.3 ns/row` commit = **`5,000.4 ns/row`** total consumer work.
  - `MsgPackDynamic`: `1,267.2 ns/row` decode+`ArrayBuilder` + **`621.9 ns/row` `Appender::append_record_batch`** + `917.0 ns/row` commit = **`2,806.0 ns/row`** total consumer work.
  - `ArrowSingleRow`: `24,871.6 ns/row` IPC decode+`concat_batches` + **`860.3 ns/row` `Appender::append_record_batch`** + `1,753.4 ns/row` commit = **`27,485.4 ns/row`** total consumer work.
- In `duckdb-rs 1.20001.0`, `Appender::append_row` allocates temporary `Vec`s (`params`, `values`, `containers`) on every row and executes per-column `ToSql` dispatch and C FFI calls (`duckdb_append_*` + `duckdb_appender_end_row`), costing **~3.4–3.8 µs/row** — roughly **5.5x–6.1x more** than `Appender::append_record_batch` (**~0.62 µs/row**), which converts 2,048-row columnar slices into `DataChunk`s in bulk. Flushing `MsgPackDynamic` via `ArrowVTab` (`INSERT INTO events SELECT * FROM arrow(?)`) achieved nearly identical throughput (**72,343 rows/sec** median vs **73,233 rows/sec** for `Appender::append_record_batch`).
- Consequently, the biggest E2E bottleneck for `RkyvZeroCopy` and `PostcardPositional` is **not** wire encoding/decoding—it is the row-at-a-time DuckDB `Appender::append_row` path. (Pairing `rkyv` or `postcard` with consumer-side `ArrayBuilder` compaction was outside this prompt's 4 runners and is noted under *What Could Not Be Tested*.)

#### 2. Platform Difference on Commit Count (5–16 Commits vs 2 Commits on Local macOS)
- On this remote 4-vCPU KVM container, 4 producer threads + 1 consumer thread (5 runnable threads on 4 vCPUs) spend **~10.7–15.1 µs/row** in `Channel Wait / Other` (bounded MPSC wakeups + KVM vCPU scheduling), stretching 100k-row wall times to **1.36–3.96 s**. Because each 50,000-row window exceeds the 250 ms transaction coalesce deadline, the consumer flushes **5–16 commits/run** (`MsgPackDynamic`: 5, `PostcardPositional`: 7, `RkyvZeroCopy`: 8, `ArrowSingleRow`: 13–16).
- On a local macOS rerun reported by the manager (`a1132e1`), the same code completed 100k rows fast enough to hit the 50,000-row cap cleanly with **2 commits/run for every format**. We intentionally left the 50,000-row / 250-ms coalescing policy untouched rather than tuning it away, and report the container platform difference directly.

#### 3. Execution-Order Sensitivity (`SHOOTOUT_ORDER`)
Running `SHOOTOUT_ORDER=reverse` (`["MsgPackDynamic", "PostcardPositional", "RkyvZeroCopy", "ArrowSingleRow"]`) produced virtually identical medians (within **0.3%–2.3%**) and the exact same format ranking on this remote Linux KVM 4-vCPU container:

| Format | Default Order E2E Median (rows/sec) | Reverse Order E2E Median (rows/sec) | Delta |
| :--- | ---: | ---: | ---: |
| `MsgPackDynamic` | 73,233 | 73,724 | +0.7% |
| `PostcardPositional` | 52,539 | 52,688 | +0.3% |
| `RkyvZeroCopy` | 49,528 | 50,301 | +1.6% |
| `ArrowSingleRow` | 25,281 | 25,860 | +2.3% |

#### 4. `MsgPackDynamic` Schema-Drift Semantics & Drifted 100k Diagnostic
- `MsgPackRowDe<'a>` is a **fixed Rust Serde struct** with `#[serde(default)]` on every column and `#[serde(borrow)]` on strings/bytes:
  - **Missing nullable columns** (`score`, `trace_id`): decode as `None` and append SQL `NULL` into the Arrow `Float64Builder` / `StringBuilder` (verified on Row 1 in `msgpack_dynamic_handles_per_row_schema_drift`).
  - **Missing `NOT NULL` columns** (e.g. `status_code`): because `MsgPackRowDe` uses `Option<T>` + `.unwrap_or_default()`, an omitted `NOT NULL` column **silently defaults to `0` / `false` / `""` / empty blob** rather than rejecting the row (explicitly asserted on Row 3: `status_code == 0`).
  - **Extra / unknown columns** (`extra_region`, `extra_retry_delays_ms`, `extra_cost_usd`, `extra_canary`): **silently ignored and dropped** by Serde; they are never persisted or added to the DuckDB `events` schema (explicitly asserted via `pragma_table_info('events')`).
  - **Column type changes** (e.g. sending string `"500"` for `status_code: i32`): **fail-fast decode error**—`rmp_serde::from_slice` returns `Err(rmp_serde::decode::Error::TypeMismatch(FixStr(3)))` (`"wrong msgpack marker FixStr(3)"`), with no silent coercion (explicitly asserted in `msgpack_dynamic_handles_per_row_schema_drift`).
- **Drifted 100k E2E diagnostic** (remote Linux KVM, 4 vCPU): 30,000 rows omit `score` and `trace_id` keys completely from the MessagePack map and 30,000 rows carry 2 extra unknown columns (`extra_region`, `extra_attempt`):
  - Wire size: `min=259 / mean=312.2 / p99=361` bytes, total `29.77 MiB (31.22 MB)`.
  - E2E throughput: **84,880 rows/sec** median (`runs=[122366, 84880, 74725]`, `commits=[3, 5, 5]`) in default run; **76,648 rows/sec** median (`runs=[76648, 77794, 73597]`, `commits=[5, 5, 5]`) in reverse run.
  - Verified DuckDB aggregates: `count(*)=100000`, `sum(event_id)=5000050000`, `count(trace_id)=60000` (vs 80,000 baseline), `count(score)=70000` (vs 90,000 baseline), `errors=5000`, `payload_bytes=2400000`.

#### 5. Zero-Copy Borrowing, `rkyv` Alignment, and `unsafe` Usage
- **Zero-copy pointer proof**: `zero_copy_borrowed_pointers_lie_inside_wire_buffer` encodes a canonical row with non-null `trace_id` and asserts that the decoded `&str` / `&[u8]` pointers for `table_name`, `service`, `endpoint`, `trace_id`, and `payload_tag` all lie strictly inside the original `Bytes` wire buffer for **`rkyv`**, **`postcard`**, and **`msgpack`**.
- **`rkyv` alignment caveat**: `rkyv::access::<ArchivedLogicalEvent, _>` requires the buffer pointer to be aligned to `align_of::<ArchivedLogicalEvent>()`. In this prototype, that alignment holds **only** because the producer's `rkyv::util::AlignedVec` is handed over in-process via `bytes::Bytes::from_owner(aligned)` without slicing or prefixing. Across a network/UDS/pipe byte stream—or if messages are concatenated into a shared `BytesMut` or prefixed with an unaligned frame header—`rkyv::access` will fail alignment checks unless the receiver copies into an `AlignedVec`, enforces aligned framing, or enables `rkyv`'s `unaligned` feature.
- **`unsafe` code**: **Zero `unsafe` blocks** were needed anywhere in `prototypes/p_row_format_shootout/` (`src/` and `tests/`).

---

## Quoted Verification Output

### Gate Command
The prompt gate command is:
```bash
cargo test --release -- --nocapture
```
*(On this 4-vCPU remote container, `CXX="ccache clang++" CC="ccache clang"` was passed in the environment so `libduckdb-sys`'s initial bundled C++ build of 143 DuckDB 2.0.1 unity files fits inside the 10-minute command timeout; no Cargo flags, features, or test flags were altered.)*

### Default Order (`SHOOTOUT_ORDER` unset — remote Linux KVM, 4 vCPU, Intel Xeon Platinum 8581C)
```text
$ CXX="ccache clang++" CC="ccache clang" cargo test --release -- --nocapture
   Compiling p_row_format_shootout v0.1.0 (/home/antigravity/BiscuitBin/transect/prototypes/p_row_format_shootout)
    Finished `release` profile [optimized] target(s) in 1.99s
     Running unittests src/lib.rs (target/release/deps/p_row_format_shootout-5fa0f89eb8f64c25)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/shootout.rs (target/release/deps/shootout-5d4bf55284904aef)

running 3 tests
test zero_copy_borrowed_pointers_lie_inside_wire_buffer ... ok
test msgpack_dynamic_handles_per_row_schema_drift ... ok

=== Head-to-Head Single-Row Wire Format Shootout (100,000 rows, 4 producers -> bounded MPSC(16384) -> 1 consumer -> on-disk DuckDB, 50k rows / 250ms tx coalescing) ===
Shootout order (SHOOTOUT_ORDER=<default>): ["ArrowSingleRow", "RkyvZeroCopy", "PostcardPositional", "MsgPackDynamic"]

| Format | Bytes/Msg (min / mean / p99) | Shrink vs Full Arrow | Shrink vs Schema-Elided Arrow | Queue Traffic (MiB / MB) | Producer Encode (ns/row) | Consumer Decode+Coalesce* (ns/row) | E2E DuckDB Throughput (rows/sec, median) | E2E Wall Time (ms, median) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `ArrowSingleRow` | 2216 / 2222.4 / 2280 | 1.00x | 0.71x | 211.94 MiB (222.24 MB) | 12446.1 | 12412.8 | 25281 | 3955.6 |
| `RkyvZeroCopy` | 192 / 217.6 / 224 | 10.21x | 7.24x | 20.75 MiB (21.76 MB) | 357.8 | 74.9 | 49528 | 2019.0 |
| `PostcardPositional` | 111 / 146.5 / 154 | 15.17x | 10.75x | 13.97 MiB (14.65 MB) | 412.9 | 78.8 | 52539 | 1903.4 |
| `MsgPackDynamic` | 276 / 314.1 / 323 | 7.08x | 5.01x | 29.96 MiB (31.41 MB) | 680.1 | 419.7 | 73233 | 1365.5 |
| `ArrowRecordBatchOnly` (size-only diag: 32B env + IPC RecordBatch, schema+EOS=648B elided) | 1568 / 1574.4 / 1632 | 1.41x | 1.00x | 150.15 MiB (157.44 MB) | — | — | — | — |
| `ArrowRecordBatchOnlyRaw` (size-only diag: IPC RecordBatch alone, no envelope) | 1536 / 1542.4 / 1600 | — | — | 147.09 MiB (154.24 MB) | — | — | — | — |
*Note: Isolated Consumer Decode+Coalesce includes row-to-columnar compaction for ArrowSingleRow (`concat_batches`) and MsgPackDynamic (`ArrayBuilder`s), whereas RkyvZeroCopy and PostcardPositional defer row-to-columnar conversion to DuckDB `Appender::append_row` (see separate per-phase breakdown below).

Per-run uninstrumented E2E breakdown (3 runs each, fresh on-disk TempDir DuckDB per run):
  - ArrowSingleRow    : runs=[25511, 21475, 25281] rows/sec (min=21475, median=25281, max=25511), commits/run=[13, 16, 13]
  - RkyvZeroCopy      : runs=[49809, 49528, 47427] rows/sec (min=47427, median=49528, max=49809), commits/run=[8, 8, 8]
  - PostcardPositional: runs=[52733, 52248, 52539] rows/sec (min=52248, median=52539, max=52733), commits/run=[7, 7, 7]
  - MsgPackDynamic    : runs=[72637, 73233, 77948] rows/sec (min=72637, median=73233, max=77948), commits/run=[5, 5, 5]
  - MsgPack(ArrowVTab): runs=[70319, 72343, 74124] rows/sec (median=72343), commits/run=[5, 5, 6]

=== Separate Instrumented Consumer Per-Phase Breakdown (ns/row, 1 instrumented run per format) ===
| Format | Decode/Stage (ns/row) | Append (ns/row) | Commit (ns/row) | Total Consumer Work (ns/row) | Channel Wait / Other (ns/row) | Instrumented Wall (ms) | Commits |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `ArrowSingleRow` | 24871.6 | 860.3 | 1753.4 | 27485.4 | 13566.4 | 4105.2 | 14 |
| `RkyvZeroCopy` | 242.5 | 3789.3 | 1227.0 | 5258.8 | 15145.1 | 2040.4 | 8 |
| `PostcardPositional` | 342.4 | 3419.7 | 1238.3 | 5000.4 | 15124.1 | 2012.4 | 8 |
| `MsgPackDynamic` | 1267.2 | 621.9 | 917.0 | 2806.0 | 10706.7 | 1351.3 | 5 |

=== MsgPackDynamic Drifted 100k Workload E2E Diagnostic ===
  Workload: 100000 rows (30000 rows omit score & trace_id keys, 30000 rows carry 2 extra unknown columns)
  Wire size: min=259 / mean=312.2 / p99=361 bytes, total=29.77 MiB (31.22 MB)
  E2E throughput: runs=[122366, 84880, 74725] rows/sec (median=84880), commits/run=[3, 5, 5]
  Verified DuckDB counts (drifted): count(*)=100000, sum(event_id)=5000050000, count(trace_id)=60000, count(score)=70000, errors=5000, payload_bytes=2400000

Correctness verified across all formats (+ ArrowVTab + Drifted100k): count(*)=100000, sum(event_id)=5000050000, count(trace_id)=80000, count(score)=90000, errors=5000, payload_bytes=2400000
test shootout_head_to_head_100k_rows ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 58.51s
```

### Reverse Order Check (`SHOOTOUT_ORDER=reverse` — remote Linux KVM, 4 vCPU, Intel Xeon Platinum 8581C)
```text
$ SHOOTOUT_ORDER=reverse CXX="ccache clang++" CC="ccache clang" cargo test --release -- --nocapture
Shootout order (SHOOTOUT_ORDER=reverse): ["MsgPackDynamic", "PostcardPositional", "RkyvZeroCopy", "ArrowSingleRow"]

| Format | Bytes/Msg (min / mean / p99) | Shrink vs Full Arrow | Shrink vs Schema-Elided Arrow | Queue Traffic (MiB / MB) | Producer Encode (ns/row) | Consumer Decode+Coalesce* (ns/row) | E2E DuckDB Throughput (rows/sec, median) | E2E Wall Time (ms, median) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `MsgPackDynamic` | 276 / 314.1 / 323 | 7.08x | 5.01x | 29.96 MiB (31.41 MB) | 688.9 | 423.8 | 73724 | 1356.4 |
| `PostcardPositional` | 111 / 146.5 / 154 | 15.17x | 10.75x | 13.97 MiB (14.65 MB) | 389.8 | 79.1 | 52688 | 1898.0 |
| `RkyvZeroCopy` | 192 / 217.6 / 224 | 10.21x | 7.24x | 20.75 MiB (21.76 MB) | 344.5 | 72.9 | 50301 | 1988.0 |
| `ArrowSingleRow` | 2216 / 2222.4 / 2280 | 1.00x | 0.71x | 211.94 MiB (222.24 MB) | 12393.3 | 12482.2 | 25860 | 3867.0 |

Per-run uninstrumented E2E breakdown (3 runs each, fresh on-disk TempDir DuckDB per run):
  - MsgPackDynamic    : runs=[68641, 74518, 73724] rows/sec (min=68641, median=73724, max=74518), commits/run=[6, 5, 5]
  - PostcardPositional: runs=[52688, 53958, 51698] rows/sec (min=51698, median=52688, max=53958), commits/run=[7, 7, 8]
  - RkyvZeroCopy      : runs=[50301, 50825, 50144] rows/sec (min=50144, median=50301, max=50825), commits/run=[8, 8, 8]
  - ArrowSingleRow    : runs=[21603, 25860, 30269] rows/sec (min=21603, median=25860, max=30269), commits/run=[16, 13, 11]
  - MsgPack(ArrowVTab): runs=[68973, 70439, 140780] rows/sec (median=70439), commits/run=[3, 6, 6]

=== Separate Instrumented Consumer Per-Phase Breakdown (ns/row, 1 instrumented run per format) ===
| Format | Decode/Stage (ns/row) | Append (ns/row) | Commit (ns/row) | Total Consumer Work (ns/row) | Channel Wait / Other (ns/row) | Instrumented Wall (ms) | Commits |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `MsgPackDynamic` | 790.4 | 590.8 | 631.0 | 2012.3 | 3190.9 | 520.3 | 3 |
| `PostcardPositional` | 335.0 | 3284.8 | 1633.5 | 5253.4 | 15452.3 | 2070.6 | 8 |
| `RkyvZeroCopy` | 245.5 | 3885.2 | 1168.4 | 5299.1 | 14952.3 | 2025.1 | 8 |
| `ArrowSingleRow` | 28612.6 | 862.9 | 1871.0 | 31346.4 | 12251.6 | 4359.8 | 15 |

=== MsgPackDynamic Drifted 100k Workload E2E Diagnostic ===
  Workload: 100000 rows (30000 rows omit score & trace_id keys, 30000 rows carry 2 extra unknown columns)
  Wire size: min=259 / mean=312.2 / p99=361 bytes, total=29.77 MiB (31.22 MB)
  E2E throughput: runs=[76648, 77794, 73597] rows/sec (median=76648), commits/run=[5, 5, 5]
  Verified DuckDB counts (drifted): count(*)=100000, sum(event_id)=5000050000, count(trace_id)=60000, count(score)=70000, errors=5000, payload_bytes=2400000

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 57.19s
```

---

## Deviations & Recorded Assumptions

1. **Direct `arrow = { version = "60", default-features = false, features = ["ipc"] }` dependency**:
   - The prompt suggested using `duckdb::arrow` re-exports for all Arrow types, including `arrow-ipc`.
   - In `duckdb 1.20001.0`, `duckdb` depends on `arrow = "60"` with `default-features = false, features = ["prettyprint", "ffi"]`, which does **not** enable `arrow`'s `ipc` feature.
   - Adding `arrow = { version = "60", default-features = false, features = ["ipc"] }` unifies cleanly onto the exact same `arrow 60.2.0` crate (verified via `cargo tree -p arrow-ipc -i`), exposing `duckdb::arrow::ipc` with zero duplicate Arrow crates.
2. **`ArrowSingleRow` envelope framing & schema-elided baseline**:
   - Per-row changing envelope fields (`producer_id`, `ingested_ts_us`) cannot live in `Schema::metadata` without breaking `concat_batches`'s identical-schema requirement. Instead, `ArrowSingleRow` writes a compact 32-byte little-endian binary envelope header (`u32 + u16 + i64 + u16 + 16B table_name`) followed by a full self-contained `StreamWriter` IPC stream (Schema + RecordBatch + EOS).
   - Added `ArrowRecordBatchOnly` and `ArrowRecordBatchOnlyRaw` size-only diagnostics to report Hypothesis 1 against both full-stream and schema-elided Arrow IPC baselines.
3. **Native binary encoding for `payload_tag` without extra crates**:
   - Default `serde` serializes `Vec<u8>` / `&[u8]` as a sequence of integer elements (`serialize_seq`), which would bloat MessagePack into a 24-element integer array and prevent `&[u8]` borrowing. Implemented minimal internal `serde_bytes_wire` and `serde_opt_bytes_wire` helpers (`serialize_bytes` / `visit_borrowed_bytes`) so both `postcard` and `rmp-serde` encode `payload_tag` as native binary and support zero-copy `&[u8]` borrowing.
4. **DuckDB `SUM(BIGINT)` return type**:
   - In DuckDB 2.0 (`duckdb 1.20001.0`), `SUM(BIGINT)` returns `HUGEINT` (`i128`). The verification query keeps the exact SQL `SELECT count(*), sum(event_id), count(trace_id) FROM events` and reads column 1 as `i128`.
5. **Channel capacity, fast-path receive, and test serialization**:
   - `CHANNEL_BOUND = 16_384` for the bounded `crossbeam_channel::<Bytes>`.
   - All four consumers share `recv_with_deadline` (`try_recv()` fast path with deadline checked every 256 rows and `recv_deadline` when empty) to avoid redundant per-row `clock_gettime` syscalls while strictly honoring the 50,000-row / 250-ms transaction coalesce window.
   - Tests in `tests/shootout.rs` acquire a shared `Mutex<()>` so running the exact prompt gate command `cargo test --release -- --nocapture` (default parallel test harness) never contends on CPU/IO or interleaves stdout.
6. **C++ compiler env for bundled DuckDB build on container**:
   - `libduckdb-sys 1.20001.0` compiles 143 DuckDB 2.0.1 C++ unity files under `bundled`. With default `g++ -O3` on 4 vCPUs this exceeded the remote runner's 10-minute command timeout; passing `CXX="ccache clang++" CC="ccache clang"` compiled the exact same bundled DuckDB release target cleanly without modifying `Cargo.toml` or `Cargo.lock`.

---

## What Could Not Be Tested

- **Cross-process / socket transport for `rkyv` alignment**: This harness passes `Bytes` over an in-process `crossbeam_channel` where `Bytes::from_owner(AlignedVec)` preserves alignment. The alignment/copy cost across UDS, pipes, or unaligned framing buffers was not measured here.
- **Unthrottled bare-metal / local NVMe commit scaling**: Because this remote 4-vCPU KVM container spent ~10–15 µs/row in channel/scheduler wait and hit the 250 ms coalesce timer 5–16 times per 100k rows (vs 2 commits/run on local macOS), peak unthrottled bare-metal saturation throughput could not be measured locally in this container.
- **True DDL-evolving dynamic schema drift**: `MsgPackDynamic` uses a fixed `MsgPackRowDe` struct with `#[serde(default)]` rather than dynamically inspecting `rmpv::Value` maps and issuing `ALTER TABLE` or type promotion; evaluating schema-evolution DDL overhead was outside this prototype's scope.
- **`RkyvZeroCopy` / `PostcardPositional` + `ArrayBuilder` compaction**: The prompt paired `rkyv` and `postcard` with `Appender::append_row` and `MsgPackDynamic` with `ArrayBuilder` + `append_record_batch`. Our instrumented phase breakdown strongly suggests that pairing `rkyv` or `postcard` with `ArrayBuilder` compaction would remove the ~3.4–3.8 µs/row `append_row` bottleneck and exceed `MsgPackDynamic`'s E2E throughput; that combination was not added here so the four runners stay strictly faithful to the prompt.
