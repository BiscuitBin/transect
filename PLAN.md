# Experimental Plan

This plan covers cards `k03`, `k16`, and `k17`. It is committed and pushed before any experiment is compiled or executed.

## Common Methodology

- **Toolchain:** Rust 1.99.1 pinned via root `rust-toolchain.toml`.
- **Crate isolation:** Each card lives in its own directory (`k03/`, `k16/`, `k17/`) with its own `[workspace]` table in `Cargo.toml` and committed `Cargo.lock`. Exact crate versions use `=x.y.z`.
- **Logging:** Every run is executed via `scripts/run_logged.sh`, which records at the top: exact command, git commit, UTC/local date and time, OS and kernel, CPU model, core count, memory, start load average, and `rustc --version`; captures complete unedited stdout/stderr; and records at the bottom: exit code, end load average, and end timestamp. On Linux, outputs are saved verbatim under `logs/<card>/`.
- **Isolation:** Only one timing measurement runs at a time; no background compilation or unrelated CPU/IO work runs during measurements.
- **Mac compatibility:** Each card has a self-contained `./kXX/run.sh` referenced in `MAC.md` that uses only POSIX shell + Rust, builds with `--locked`, writes only under its own directory and the system temporary directory, removes temporary database files on exit, and prints full output to stdout within 10 minutes after compilation.
- **Summary statistics:** Every individual run is logged and reported. Medians, minimums, maximums, and interquartile ranges (IQR = Q3 − Q1, plus full range) are computed directly from raw run outputs.

---

## Card k03: Two ways of putting the same rows into DuckDB

### Question
With one consumer thread receiving encoded rows over a bounded channel from 4 producer threads and writing them to an on-disk DuckDB database, how does end-to-end throughput compare between adding rows one at a time (`Appender::append_row`) and adding them as Arrow batches (`Appender::append_record_batch`), when rows, wire format (`rkyv` or `postcard`), and commit points are identical?

### Crate Versions & Build
- `duckdb = "=1.20001.0"` with features `["bundled", "appender-arrow", "vtab-arrow"]`
- `rkyv = "=0.8.18"`
- `postcard = "=1.2.0"` (with `serde` `=1.0.x` exact pin recorded in `Cargo.lock`)
- `crossbeam-channel = "=0.5.17"`
- Release build (`cargo build --release --locked`). Default DuckDB settings (`Connection::open(&path)` with no custom pragmas).

### Design
1. **Table & Schema:** New on-disk database file in `std::env::temp_dir()` for every single measurement, deleted after verification. Table name `events_ingest_01` (16 characters, matching the envelope table name):
   ```sql
   CREATE TABLE events_ingest_01 (
       event_id BIGINT NOT NULL,
       user_id BIGINT NOT NULL,
       latency_ms DOUBLE NOT NULL,
       score DOUBLE,
       is_error BOOLEAN NOT NULL,
       status_code INTEGER NOT NULL,
       service VARCHAR NOT NULL,
       endpoint VARCHAR NOT NULL,
       trace_id VARCHAR,
       payload_tag BLOB NOT NULL
   )
   ```
   Arrow schema for the batch path: `Int64`, `Int64`, `Float64`, `Float64` (nullable), `Boolean`, `Int32`, `Utf8`, `Utf8`, `Utf8` (nullable), `Binary`.
2. **Pre-generated Dataset (before clock starts):**
   - 100,000 rows divided evenly across 4 producers (25,000 rows per producer, deterministic seeded PRNG).
   - `event_id`: unique `1..=100_000`.
   - `user_id`: deterministic pseudo-random `i64`.
   - `latency_ms`: deterministic pseudo-random positive `f64`.
   - `score`: `None` in exactly 10% of rows (`i % 10 == 0` shuffled across rows via deterministic PRNG), else `Some(f64)`.
   - `is_error`: deterministic `bool` (~5% true).
   - `status_code`: deterministic HTTP status `i32` (`200, 201, 204, 400, 404, 500`).
   - `service`: one of 8 fixed 12-byte ASCII strings.
   - `endpoint`: one of 8 fixed 28-byte ASCII strings.
   - `trace_id`: `None` in 20% of rows, otherwise a 32-character lowercase hex string unique to that row (`format!("{:016x}{:016x}", hi, lo)` derived from unique `event_id` mixed with SplitMix64).
   - `payload_tag`: 24 deterministic pseudo-random bytes.
   - **Envelope** on each message: `producer_id: u32`, `schema_version: u16` (`1`), `timestamp: i64`, `table_name: String` (16 chars: `"events_ingest_01"`).
3. **Wire Formats:**
   - `rkyv`: producers encode each message with `rkyv::to_bytes::<rancor::Error>(&msg)`. Consumer validates and reads in place with `rkyv::access::<ArchivedMessage, rancor::Error>(&bytes)`, checking envelope fields (`schema_version == 1`, `table_name.as_str() == "events_ingest_01"`) and borrowing strings/bytes directly without deserialising into owned Rust structs.
   - `postcard`: producers encode each message with `postcard::to_allocvec(&msg)`. Consumer deserialises with `postcard::from_bytes::<Message>(&bytes)` and checks envelope fields.
4. **Channel & Threading:**
   - 4 producer threads send encoded messages on one `crossbeam_channel::bounded(16_384)` channel to 1 consumer thread.
   - All 4 producer threads are spawned and wait on a synchronization barrier before timing starts. The timer starts (`Instant::now()`) immediately before releasing the start barrier, and stops immediately after the final `COMMIT` completes.
5. **Two Ingestion Paths:**
   - **Row path:** Inside an explicit `BEGIN TRANSACTION`, consumer creates/uses a DuckDB `Appender`, decodes each message and calls `appender.append_row(...)`. At each commit point: `appender.flush()`, drop appender (if required by borrow/transaction semantics; verified during implementation and kept identical on both paths), `COMMIT`, and open a fresh transaction for subsequent rows.
   - **Batch path:** Consumer decodes each message and appends fields into Arrow array builders (`Int64Builder`, `Float64Builder`, `BooleanBuilder`, `Int32Builder`, `StringBuilder`, `BinaryBuilder`). At each commit point: finish builders into one `RecordBatch`, call `appender.append_record_batch(batch)` once, `appender.flush()`, `COMMIT`.
6. **Two Commit Series:**
   - **Main series:** Commit after exactly 50,000 rows and 100,000 rows (2 commits per run).
   - **Second series:** Commit after 50,000 rows or 250 ms since the start of the run / last commit, whichever comes first (using `rx.recv_deadline(deadline)` so timeouts wake promptly), plus a final EOF commit if any rows remain when all producers close the channel. Every commit logs its row count and trigger (`rows`, `timer`, or `eof`).
7. **Interleaving & Order Variation:**
   - The 4 cells (`rkyv_row`, `rkyv_batch`, `postcard_row`, `postcard_batch`) are executed in rounds. Each round runs all 4 cells in a different balanced permutation (cycling through all 4 starting cells and varying internal order across rounds) to eliminate drift/ordering bias.
8. **Verification (after clock stops, every run):**
   - Query the DuckDB table for `COUNT(*)`, `SUM(event_id)`, `SUM(user_id)`, `COUNT(score)`, `COUNT(trace_id)`, `SUM(status_code)`, `SUM(CASE WHEN is_error THEN 1 ELSE 0 END)`, `SUM(octet_length(payload_tag))`, `SUM(length(service))`, `SUM(length(endpoint))`, plus a deterministic sample / aggregate float check, asserting exact agreement with pre-computed dataset ground truth.

### Repetitions
- **Main series:** 15 interleaved rounds (60 runs) on Mac; at least 5 interleaved rounds (aiming for 15 if runtime permits) on Linux.
- **Second series:** 5 interleaved rounds (20 runs) on both Mac and Linux.

### Interpreting Results
- **Batch/row ratio > 1.0** consistently across rounds (and median ratio > 1.0): Arrow batch ingestion (`append_record_batch`) achieves higher end-to-end throughput than `append_row` by that factor.
- **Batch/row ratio ≈ 1.0** (round ratios straddle 1.0 and IQRs overlap): negligible end-to-end difference; either per-row appender overhead is small relative to serialization/channel/commit work, or Arrow builder construction offsets it.
- **Batch/row ratio < 1.0** consistently across rounds: `append_row` is faster end-to-end (Arrow builder allocation/copying exceeds per-row appender overhead).
- Comparing `rkyv` vs `postcard` and main vs second series shows whether wire format or time-triggered commits change the batch/row ratio.

### Controls
1. **Negative / absent-DB control (`no_db`):** Run the exact 4-producer + channel + consumer decode loop for `rkyv` and `postcard` (both bare decode and decode + Arrow `RecordBatch` build) *without* DuckDB. Outcome must show substantially higher throughput than DuckDB-backed runs, establishing the non-DB pipeline ceiling and proving the timer separates DB work from encode/decode work.
2. **Positive commit-overhead control (`many_commits`):** Insert 5,000 rows with 100 commits (every 50 rows) vs 1 commit (5,000 rows). Must show a large, unmistakable drop in throughput and exact commit count = 100 vs 1.
3. **Positive timer-trigger control (`paced_timer`):** For the second series, pace producers to emit rows over ~600 ms so the 250 ms timer *must* fire before 50,000 rows arrive. Must show ≥ 2 `timer`-triggered commits with < 50,000 rows each, proving the deadline logic works even if unthrottled runs finish within 250 ms.

### Doubt Checks
- Confirm whether `Appender` lifetime (one appender kept open across commits vs recreated per commit) affects either path, and ensure both paths handle appender/transaction lifecycle identically.
- Check whether disk filesystem caching / temp-dir mount type (`tmpfs` vs ext4/APFS) affects commit latency; log the temp-dir filesystem (`df -T` on Linux).
- Confirm that `rkyv` actually validates (`rkyv::access`, never `access_unchecked`) by including a unit test where a corrupted byte buffer fails validation.

---

## Card k16: Self-describing rows turned into columns

### Question
When a single-threaded consumer receives self-describing MessagePack map rows with unknown keys/types, dynamically builds Arrow batches with late null-filling and whole-row pre-validation, and inserts them into DuckDB via `INSERT INTO ... BY NAME SELECT * FROM arrow(...)`:
- **Part A:** What end-to-end throughput does it reach?
- **Part B:** How do intake cost, finish cost, and finished batch memory scale with column width `N` under fixed-4 vs pseudo-random-4 column sparsity?
- **Part C:** What happens to a table with a `SMALLINT` column when a batch of 1,000 or 50,000 rows contains one out-of-range value (`100000`)?

### Crate Versions & Build
- `duckdb = "=1.20001.0"` with features `["bundled", "appender-arrow", "vtab-arrow"]` (re-exporting `arrow` 60.2.0 via `duckdb::arrow`)
- `rmp-serde = "=1.3.1"`
- `rmp = "=0.8.15"`
- Release build (`cargo build --release --locked`). Single thread, no queue.

### Consumer Design (Self-Describing Dynamic Batch Builder)
- Each row is an independent `&[u8]` buffer holding a MessagePack map with UTF-8 string keys.
- **Whole-row validation before mutation (two-phase per row):**
  - *Phase 1 (Validate):* Stream-parse the MessagePack map using `rmp::decode` into a reused scratch `Vec<ParsedField<'a>>` (borrowing key `&str` and value `&str` slices directly from the row buffer). Verify: root is a map; every key is valid UTF-8; no duplicate keys within the same row; every value is one of `Null`, `Bool`, `Int64` (rejecting `u64 > i64::MAX`), `Float64`, or `Utf8`; no trailing bytes after the map; and every non-null value matches the established Arrow type of its column if that column already has a concrete type. If *any* check fails, return an error immediately without touching any Arrow builder or advancing `row_count`.
  - *Phase 2 (Append):* Only after Phase 1 succeeds, for each parsed field: look up or create the column builder on first sight (`Int64Builder`, `Float64Builder`, `BooleanBuilder`, `StringBuilder`, or deferred-null state if first seen as null); backfill any missing rows since `col.filled_len` using `append_nulls(row_count - col.filled_len)`; append the field value; update `col.filled_len = row_count + 1`. Increment `row_count`.
- **Finish:** For every column with `col.filled_len < row_count`, call `append_nulls(row_count - col.filled_len)`, finish all builders into `ArrayRef`s, and build `RecordBatch::try_new(Arc::new(schema), arrays)`.

### Part Designs & Repetitions
- **Part A (Throughput):**
  - Pre-encode 100,000 rows as MessagePack maps (via `rmp_serde::to_vec_named`) before timing starts. Record exact mean encoded bytes/row.
  - 10 keys: `event_id, ts_us, user_id` (`i64`), `event_type, region, path` (strings of 5–12 chars; `path` has 10,000 distinct values), `status` (`i64`), `latency_ms` (`f64`), `ok` (`bool`), `bytes_out` (`i64`).
  - Before clock starts: open a new on-disk DuckDB file in temp dir and create the empty table (no indexes or constraints) with matching `BIGINT`, `DOUBLE`, `BOOLEAN`, `VARCHAR` columns.
  - Timed region: decode 50,000 rows into batch 1 -> `BEGIN TRANSACTION` -> `INSERT INTO events BY NAME SELECT * FROM arrow(...)` -> `COMMIT`; decode next 50,000 rows into batch 2 -> `BEGIN TRANSACTION` -> `INSERT INTO events BY NAME SELECT * FROM arrow(...)` -> `COMMIT`; `CHECKPOINT`.
  - Post-timing verification: assert `COUNT(*) == 100_000` and exact column sums/null-counts; delete temp DB file.
  - **Repetitions:** 25 measurements on both Mac and Linux (each on a fresh DB file).
- **Part B (Width):**
  - 5,001 pre-encoded MessagePack integer-map rows, no DuckDB. Row 0 contains all `N` columns (`c00000` .. `c{N-1}`); rows 1..5,000 each contain 4 distinct columns.
  - `N ∈ {10, 100, 1_000, 10_000}`.
  - Two patterns:
    1. `same4`: rows 1..5,000 always contain the same 4 columns (`c00000`..`c00003`).
    2. `rand4`: each of rows 1..5,000 contains 4 distinct columns chosen pseudo-randomly across `0..N`.
  - Timing: ingest Row 0 (logged separately to confirm schema-init cost), then time intake of the 5,000 four-column rows (`intake_ns`), then time finishing the batch (`finish_ns`). Report `intake_ns / 5000`, `finish_ns / 5000`, and `(intake_ns + finish_ns) / 5000`, plus finished batch memory via `RecordBatch::get_array_memory_size()` (and exact logical data+bitmap bytes for comparison). Drop batch between runs.
  - **Repetitions:** 5 runs per `(N, pattern)` cell (40 timed runs total).
- **Part C (One bad value):**
  - Fresh on-disk DB with table `small_items (id BIGINT, val SMALLINT)`.
  - Build a batch of `1,000` rows and a batch of `50,000` rows where all rows have valid `SMALLINT` values (`0..=1000`) except the last row (`index = len - 1`), which has `val = 100_000` (overflowing `i16::MAX = 32767`).
  - Insert exactly as in Part A (`BEGIN`, `INSERT INTO small_items BY NAME SELECT * FROM arrow(...)`, `COMMIT` if Ok else `ROLLBACK`, `CHECKPOINT`).
  - Record exact error string returned by DuckDB and `SELECT COUNT(*) FROM small_items` afterwards.
  - Also run supplementary checks (logged clearly as diagnostics): bad value at row 0 and at the middle row; autocommit (no explicit `BEGIN`/`COMMIT`); and starting with 10 pre-existing committed rows in the table.
  - **Repetitions:** 3 runs each for 1,000 and 50,000 rows to confirm deterministic behavior.

### Interpreting Results
- **Part A:** Quantifies achievable single-thread throughput (rows/s) of self-describing MessagePack -> Arrow -> DuckDB `BY NAME` insertion, and (via the decode-only control) shows what share is spent in MessagePack+Arrow vs DuckDB insertion+checkpoint.
- **Part B:** Reveals whether per-row cost is O(1) or O(N) during intake and finish for each access pattern:
  - Under `same4`, intake touches only 4 columns (expected near-constant in `N`) while finish backfills `(N - 4) × 5,000` nulls (expected linear in `N`).
  - Under `rand4`, late null-fills spread across intake as columns are revisited after average gaps of `~N/4`, so intake cost and cache/reallocation overhead may grow significantly with `N` while finish still fills remaining tails.
  - Finished memory shows the Arrow dense-columnar footprint scaling with `N × 5,001`.
- **Part C:** Directly answers whether DuckDB's `INSERT INTO ... BY NAME SELECT * FROM arrow(...)` is atomic on cast overflow (0 rows inserted for both 1,000 and 50,000 rows) or leaves partial chunks/rows (e.g., multiples of 2,048 rows) in the table, along with the exact error text.

### Controls
1. **Part A absent-DB control (`decode_only`):** Run the exact Part A decode + two 50,000-row Arrow batch builds without DuckDB. Must be significantly faster than full Part A and verify identical batch schemas/row counts.
2. **Part A positive validation control (`bad_row_atomic`):** Feed a row whose 6th key has a type mismatch (string in `status` integer column) after 10 valid rows. Must return a validation error AND leave all 10 builders at exact length 10 (zero partial mutation).
3. **Part B negative control (`N = 4` dense):** 4 columns total, every row has all 4 columns (0 missing columns -> zero late null filling). Must show minimal finish time and baseline intake cost.
4. **Part B positive control (`all_N` dense, `N = 10, 100, 1000`):** Every row has all `N` columns. Intake ns/row must scale clearly linearly (~10x per 10x `N`), while finish does zero null backfills.
5. **Part C negative control (`all_valid`):** Same 1,000-row and 50,000-row batches with all values fitting `SMALLINT`. Must succeed without error and leave exactly 1,000 and 50,000 rows in the table.
6. **Part C positive control (`bad_row_0`):** Bad value `100_000` placed at row 0. Must fail with an out-of-range conversion error.

### Doubt Checks
- Report both `RecordBatch::get_array_memory_size()` (allocated capacity, including builder growth slack) and exact logical bytes (used value + validity bytes) in Part B, so builder over-allocation doesn't mislead memory analysis.
- Verify Arrow `Int64` -> DuckDB `SMALLINT` conversion occurs inside DuckDB during `INSERT ... SELECT * FROM arrow(...)` (since MessagePack integers decode to Arrow `Int64`).
- Check whether column key order variation in MessagePack affects Part A (all rows in Part A use the same 10 keys, verified intact in DuckDB).

---

## Card k17: Reading single columns out of a packed row

### Question
For a custom little-endian packed binary row layout with a tag table and `u32` offset table (safe Rust only):
- **Part A:** How many Rust heap allocations and reallocations occur per row when writing into a reused buffer, opening, reading, and comparing, versus first building each row as a list of owned values (`Vec<OwnedValue>` with fresh `String`/`Vec<u8>`)?
- **Part B:** How long (ns/read) does it take to read one column from a single hot-in-cache row across column counts 10, 1,000, and 65,535 (`i64` in the last column) and for 34-byte and 4 KiB UTF-8 strings?
- **Part C:** How long (ns/read) does it take to open a row and read one column (`i64` first column, or 34-byte hex-linked string last column) when walking a pseudo-random cycle over 256 MiB of rows, compared against loading only the 8 link bytes without opening the row and against a cache-resident cycle?

### Layout Specification (own safe Rust code, `#![forbid(unsafe_code)]`)
Little-endian, no alignment padding:
- **Header (16 bytes):**
  - `0..2`: `magic: u16` (`0x4B37`)
  - `2..4`: `flags: u16` (`0`)
  - `4..8`: `schema_id: u32`
  - `8..10`: `column_count: u16` (`C`)
  - `10..12`: `metadata_len: u16` (`M`)
  - `12..16`: `total_len: u32` (`T`)
- **Metadata:** `M` bytes (`16 .. 16 + M`).
- **Tags:** `C` bytes (`16 + M .. 16 + M + C`), values: `0=Null, 1=True, 2=False, 3=I64, 4=F64, 5=Timestamp(i64), 6=Utf8Str, 7=Bytes`.
- **Offsets:** `4 * C` bytes (`16 + M + C .. 16 + M + 5*C`), each a little-endian `u32` relative to `values_start = 16 + M + 5*C`.
- **Values:** `values_start .. T`:
  - `Null`, `True`, `False`: 0 bytes.
  - `I64`, `F64`, `Timestamp`: 8 bytes LE.
  - `Utf8Str`, `Bytes`: 4-byte LE `u32` length followed by `len` payload bytes.
- **Validation on `open(&[u8])`:** checks `len >= 16`, `magic == 0x4B37`, `flags == 0`, `total_len as usize == buf.len()`, and `16 + M + 5 * C <= total_len` (using `usize` arithmetic to prevent `u16`/`u32` overflow).
- **Validation on `read_col(k)`:** checks `k < C`, reads `tag[k]` (rejecting unknown tags > 7), reads `offset[k]`, checks offset and value length fit within `values` without overflow, and for `Utf8Str` validates UTF-8 via `std::str::from_utf8`, returning a borrowed `ValueRef<'a>`.
- **Zero `unsafe`:** The layout module (`src/row.rs`) enforces `#![forbid(unsafe_code)]`. Only the benchmark harness's `#[global_allocator]` counting wrapper (needed by Rust's `GlobalAlloc` trait for Part A) resides outside the layout module.

### Part Designs & Repetitions
- **Part A (Allocations):**
  - Pre-generate 100,000 distinct 10-column source rows (~220 bytes average packed size: 2 `i64`, 1 `f64`, 1 nullable `f64` [10% null], 1 `timestamp`, 1 `bool`, 3 strings [16B, 28B, 32B with 20% null], 1 `bytes` [30B] -> 66B header/tags/offsets + ~154B mean values = 220B) in flat pre-allocated source arenas before starting the allocation counter.
  - **Packed reused-buffer path:** Pre-allocate one `Vec<u8>` (capacity 4,096 B). Reset allocation counters. Loop 100,000 times: clear buffer, write all 10 fields one at a time via `RowWriter`, call `RowRef::open(&buf)`, read all 10 columns via `row.get(k)`, and compare every field against the source row. Read atomic `alloc_count` and `realloc_count`.
  - **Owned-values comparison path:** Reset counters. Loop 100,000 times: build `Vec<OwnedValue>` (`Vec::with_capacity(10)`) with a fresh `String::from(...)` for every non-null string and `Vec::from(...)` for every bytes field, then write from that list into the reused buffer, open, read, and compare all 10 columns. Read `alloc_count` and `realloc_count`. (Also run a variant using `Vec::new()` without `with_capacity` to show `realloc` counting in action.)
  - **Repetitions:** 3 runs of 100,000 rows to confirm deterministic exact counts.
- **Part B (From cache):**
  - Build 5 single rows and open each once before the timed loop:
    1. `i64_col10`: 10 columns, read last column (index 9, `i64`).
    2. `i64_col1000`: 1,000 columns, read last column (index 999, `i64`).
    3. `i64_col65535`: 65,535 columns, read last column (index 65,534, `i64`).
    4. `str_34b`: 10 columns, read last column (34-byte UTF-8 string).
    5. `str_4kib`: 10 columns, read last column (4,096-byte UTF-8 string).
  - Inside each timed loop, pass `std::hint::black_box(row)` and `std::hint::black_box(col_idx)` on every iteration, match the returned `ValueRef`, fold value/bytes into a checksum accumulator `acc`, and verify `black_box(acc)` equals the exact precomputed expected checksum after the loop.
  - Iteration counts: 5,000,000 reads/run for `i64_*` and `str_34b`; 500,000 reads/run for `str_4kib`.
  - **Repetitions:** 10 runs per case (report every run, min, median, max ns/read).
- **Part C (Not from cache):**
  - Allocate a single contiguous 256 MiB slab (`1,248,537` rows × exact `215` bytes/row = `268,435,455` bytes ≈ 256.0 MiB). Every row has 8 columns (56B header/tags/offsets + 159B values = 215B) with distinct per-row values:
    - Col 0: `i64` (offset 56..64) = next row index in the single Hamiltonian cycle.
    - Col 1: `i64`, Col 2: `f64`, Col 3: `timestamp`, Col 4: `bool` (0B), Col 5: `bytes` (48B), Col 6: `string` (33B).
    - Col 7: 34-byte UTF-8 string (bytes at offset 181..215) whose first 8 ASCII characters are `{:08x}` of the next row index, followed by 26 distinct per-row characters.
  - Construct a single pseudo-random Hamiltonian cycle through all `1,248,537` rows via seeded Fisher-Yates permutation and verify cycle length == `1,248,537` before timing.
  - **Six walks** (200,000 reads per pass, **6 passes** each — total 1,200,000 reads < 1,248,537 rows so every pass continues where the previous stopped without revisiting any row across all 6 passes):
    1. `full_i64_256m`: `RowRef::open(&slab[idx*215..(idx+1)*215])` + `read(0)` -> `next_idx`.
    2. `full_str34_256m`: `RowRef::open(...)` + `read(7)` + parse first 8 hex chars -> `next_idx`.
    3. `bare_i64_256m`: load only the 8 bytes at `slab[idx*215 + 56 .. +64]` without opening row -> `next_idx`.
    4. `bare_str34_256m`: load only the 8 bytes at `slab[idx*215 + 181 .. +189]` without opening row + parse 8 hex chars -> `next_idx`.
    5. `full_i64_cached`: same full open+read walk over a 64-row (13.4 KiB, L1d-resident) pseudo-random cycle.
    6. `full_str34_cached`: same full open+read+hex-parse walk over the 64-row cycle.
  - Verify final cursor index matches an independently computed reference walk so no read can be skipped.
  - **Repetitions:** 6 passes of 200,000 reads per walk (≥ 5 required; report all passes, min, median, max ns/read).

### Interpreting Results
- **Part A:** Quantifies exact heap allocation and reallocation elimination (expected 0/0 for reused-buffer packed rows vs several allocs/row for owned-value construction).
- **Part B:** Shows whether column access via the offset table is O(1) across 10 / 1,000 / 65,535 columns in cache, and quantifies per-read UTF-8 validation cost for 34 B vs 4 KiB strings.
- **Part C:** Isolates row-open + column-read + UTF-8 cost versus pure memory-chasing latency (`full_*_256m` vs `bare_*_256m`) and cache-hit vs out-of-cache latency (`*_256m` vs `*_cached`).

### Controls
1. **Part A negative control (`empty_loop`):** Counted loop doing pure `black_box` arithmetic -> must report 0 allocs and 0 reallocs.
2. **Part A positive control (`deliberate_alloc_realloc`):** Counted loop allocating `Vec::<u8>::with_capacity(8)` and pushing 16 bytes (via `black_box`) per iteration -> must report exactly 1.00 alloc/iter and 1.00 realloc/iter.
3. **Part B negative control (`harness_noop`):** Timed loop with `black_box(row)` and `black_box(col_idx)` without calling `row.get` -> establishes loop overhead floor.
4. **Part B positive controls (anti-optimisation proof):**
   - `str_64kib` (65,536-byte string): must take dramatically longer per read than `str_4kib`, which must take longer than `str_34b` — impossible if UTF-8 validation were hoisted out of the loop.
   - `2x_iters` check on `i64_col10` and `str_34b`: doubling iteration count must ~double total wall time (~2.0×), proving the loop body was not removed or collapsed.
5. **Part C negative control (`*_cached`, 64 rows = 13.4 KiB):** Cache-resident cycle where DRAM/L3 misses are absent.
6. **Part C positive control (`seq_256m`):** Sequential walk (`idx = 0, 1, 2, ...`) reading the same 256 MiB rows via `RowRef::open` + `read(0)` -> hardware prefetching and out-of-order execution can overlap reads, so `seq_256m` must be substantially faster than the random pointer-chase `full_i64_256m`, proving the cycle genuinely prevents read overlap.

### Doubt Checks
- **Linux L3 cache size (260 MiB on this Xeon Platinum 8581C):** Because 256 MiB is slightly smaller than this VM's reported 260 MiB L3 cache, 256 MiB on Linux may measure L3 latency rather than DRAM latency! We will run a supplementary **512 MiB** walk on Linux (invoked explicitly via a flag, separate from the standard 256 MiB measurement and Mac run) to test whether 256 MiB is L3-resident vs DRAM-resident on this Linux host.
- **Disassembly spot-check (Linux):** Inspect compiled release assembly of the Part B benchmark functions (`objdump -d`) to confirm header/tag/offset loads and `str::from_utf8` remain inside the loop.
- **Row-size alignment:** Because 215 bytes is odd (coprime to 64-byte cache lines), rows start uniformly across all cache-line offsets, avoiding pathological cache-set conflicts.
