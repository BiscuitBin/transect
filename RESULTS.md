# Experimental Results

All measurements below were run on remote Linux (`Linux 6.18.65 x86_64`, 4 vCPUs `Intel Xeon Platinum 8581C @ 2.10 GHz`, 15.63 GiB RAM, `rustc 1.99.1 (58cf8f9c3 2026-10-13)`). Apple Silicon Mac runner commands for the coordinator are provided in `MAC.md`. Every number below cites its raw log file and line number(s).

---

## Card `k04`: Heap allocations on the way from a received row to DuckDB

**Visibility caveat:** The custom `#[global_allocator]` wraps `std::alloc::System` and counts only Rust heap allocations, reallocations, and deallocations (`logs/k04/run2.log:14`). DuckDB's internal C++ `malloc`/`new` allocations are not visible to Rust's global allocator and are excluded from these counts.

### Answers (1–2 sentences per part)

- **Part A (Reading):** Validated in-place `rkyv =0.8.18` access (`rkyv::access`) and borrowing all fields and all 7 values performs **0 Rust heap allocations, 0 reallocations, and 0 bytes per row** (`logs/k04/run2.log:19`). The same `0` count holds for 4, 8, and 10 columns (`logs/k04/run2.log:20-22`).
- **Part B (Appending):** Our own per-row glue work (`prep_only`: `rkyv::access` + building either the `ExactSizeIterator` or fixed-size array) performs **0 allocs, 0 reallocs, and 0 bytes per row**; every observed Rust allocation happens inside `duckdb::Appender::append_row` (`logs/k04/run2.log:23-70`). Inside `append_row`, every tested style makes **3 Rust heap allocations per row** plus **0 reallocs at 4 columns, 1 realloc at 7 and 8 columns, and 2 reallocs at 10 columns** (`logs/k04/run2.log:24-70`); `appender_params_from_iter` and fixed-size arrays have identical alloc/realloc counts, while bytes/row differ only if the iterator yields 64-byte `ToSqlOutput` by value (`816 B` alloc at 7 cols) rather than an 8-byte reference/wrapper (`424 B` alloc at 7 cols, matching fixed-size arrays).
- **Part C (Damaged bytes):** On the primary 232-byte archived 7-column message (1,856 single-bit flips, all 7 columns non-null), `rkyv::access` **rejected 492 flips (26.5%)**, **accepted 1,364 flips (73.5%)**, and in **780 of those accepted cases (42.0% of all flips; 57.2% of accepted)** some field read back with a different value (584 accepted flips read back identically) (`logs/k04/run2.log:72`). On a 216-byte message whose 7th column is `Null` (1,728 flips), 417 were rejected, 1,311 accepted, and 687 accepted with a different field value (`logs/k04/run2.log:73`).
- **Repeatability:** All **5 repeated runs** agreed **identically** on every single metric across all 57 measurements per run (`logs/k04/run2.log:16-330`).

### Numbers & Log Citations

#### Part A (3,000 counted rows after 300 warmup rows; all 5 runs identical)

| Columns | Allocs/row | Reallocs/row | Alloc B/row | Realloc new B/row | Log lines (`logs/k04/run2.log`) |
| --- | ---: | ---: | ---: | ---: | --- |
| 7 (primary) | 0.000000 | 0.000000 | 0.000 | 0.000 | `19, 103, 161, 219, 277` |
| 4 | 0.000000 | 0.000000 | 0.000 | 0.000 | `20, 104, 162, 220, 278` |
| 8 | 0.000000 | 0.000000 | 0.000 | 0.000 | `21, 105, 163, 221, 279` |
| 10 | 0.000000 | 0.000000 | 0.000 | 0.000 | `22, 106, 164, 222, 280` |

#### Part B (`Appender::append_row`, 3,000 counted rows after 300 warmup rows; all 5 runs identical)

For every case below, `prep_only` (our own per-row work) was `0` allocs, `0` reallocs, `0` B/row, and `append_only` matched `combined` identically (`logs/k04/run2.log:23-70` in run 1; repeated identically in runs 2–5). `ToSqlOutput` is 64 bytes, `BorrowedVal(&ArchivedRowValue)` is 8 bytes (`logs/k04/run2.log:13`). Every allocation was balanced by an equal deallocation (`tot_deallocs == tot_allocs`, `tot_dealloc_bytes == tot_alloc_bytes + realloc_delta`).

| Cols | Parameter style | Stage | Allocs/row | Reallocs/row | Alloc B/row | Realloc new B/row (delta B/row) | Per-row alloc/realloc sizes (`hist`) | Run 1 log line (`logs/k04/run2.log`) |
| ---: | --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| 4 | `iter_tosqloutput` | `prep_only` | 0 | 0 | 0 | 0 (0) | `[]` | `35` |
| 4 | `iter_tosqloutput` | `append_only` / `combined` | 3 | 0 | 576 | 0 (0) | `a:256, a:256, a:64` | `36, 37` |
| 4 | `array_tosqloutput` | `append_only` / `combined` | 3 | 0 | 352 | 0 (0) | `a:32, a:256, a:64` | `39, 40` |
| 4 | `iter_borrowedref` | `append_only` / `combined` | 3 | 0 | 352 | 0 (0) | `a:32, a:256, a:64` | `42, 43` |
| 4 | `array_borrowedref` | `append_only` / `combined` | 3 | 0 | 352 | 0 (0) | `a:32, a:256, a:64` | `45, 46` |
| **7** | **`iter_tosqloutput`** | `prep_only` | **0** | **0** | **0** | **0 (0)** | `[]` | `23` |
| **7** | **`iter_tosqloutput`** | `append_only` / `combined` | **3** | **1** | **816** | **512 (+256)** | `a:448, a:256->r:512, a:112` | `24, 25` |
| **7** | **`array_tosqloutput`** | `prep_only` | **0** | **0** | **0** | **0 (0)** | `[]` | `26` |
| **7** | **`array_tosqloutput`** | `append_only` / `combined` | **3** | **1** | **424** | **512 (+256)** | `a:56, a:256->r:512, a:112` | `27, 28` |
| **7** | **`iter_borrowedref`** | `append_only` / `combined` | **3** | **1** | **424** | **512 (+256)** | `a:56, a:256->r:512, a:112` | `30, 31` |
| **7** | **`array_borrowedref`** | `append_only` / `combined` | **3** | **1** | **424** | **512 (+256)** | `a:56, a:256->r:512, a:112` | `33, 34` |
| 8 | `iter_tosqloutput` | `append_only` / `combined` | 3 | 1 | 896 | 512 (+256) | `a:512, a:256->r:512, a:128` | `48, 49` |
| 8 | `array_tosqloutput` | `append_only` / `combined` | 3 | 1 | 448 | 512 (+256) | `a:64, a:256->r:512, a:128` | `51, 52` |
| 8 | `iter_borrowedref` / `array_borrowedref` | `append_only` / `combined` | 3 | 1 | 448 | 512 (+256) | `a:64, a:256->r:512, a:128` | `54, 55, 57, 58` |
| 10 | `iter_tosqloutput` | `append_only` / `combined` | 3 | 2 | 1056 | 1536 (+768) | `a:640, a:256->r:512->r:1024, a:160` | `60, 61` |
| 10 | `array_tosqloutput` | `append_only` / `combined` | 3 | 2 | 496 | 1536 (+768) | `a:80, a:256->r:512->r:1024, a:160` | `63, 64` |
| 10 | `iter_borrowedref` / `array_borrowedref` | `append_only` / `combined` | 3 | 2 | 496 | 1536 (+768) | `a:80, a:256->r:512->r:1024, a:160` | `66, 67, 69, 70` |

*Mechanism verified from `duckdb =1.20001.0` `src/appender/mod.rs:154-199`:* Inside `append_parameter_row`, (1) `params.into_iter().collect::<Vec<_>>()` allocates `K × size_of::<Item>()` once (`8K` for arrays / 8-byte `BorrowedVal`; `64K` for by-value `ToSqlOutput`), (2) `.map(ToSql::to_sql).collect::<Result<Vec<ToSqlOutput>>>()` grows through `TryShunt` (which yields `size_hint.0 == 0`), starting at capacity 4 (`256 B`) and doubling (`4 -> 8 -> 16`, causing 0 reallocs at `K=4`, 1 realloc to `512 B` at `K=7,8`, and 2 reallocs to `512 B` then `1024 B` at `K=10`), and (3) `prepare_owned_containers` allocates `Vec::with_capacity(K)` of `Option<OwnedDuckValue>` (`16K` bytes).

#### Part C (Single-bit flips; all 5 runs identical)

| Case | Message length (B) | Total flips (`8 × L`) | Rejected | Accepted | Accepted, different value (bits & `PartialEq` identical) | Accepted, same value | Log lines (`logs/k04/run2.log`) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `nonnull_row1` (primary, 7 non-null cols) | 232 | 1,856 | 492 | 1,364 | 780 | 584 | `72, 155, 213, 271, 329` |
| `null_row0` (secondary, col 7 `Null`) | 216 | 1,728 | 417 | 1,311 | 687 | 624 | `73, 156, 214, 272, 330` |

#### Doubt Checks (`logs/k04/run2.log:74-98`)

- **`DOUBT_N1002` (1,002 rows, below DuckDB's 2,048-row DataChunk boundary) vs 3,000 rows:** Identical per-row counts and histograms (`3` allocs, `1` realloc, `816 B` / `424 B` alloc, `512 B` realloc-new; `logs/k04/run2.log:75-86`), ruling out amortized chunk-boundary Rust allocations.
- **`DOUBT_ONDISK` (on-disk temp DuckDB file vs in-memory):** Identical per-row counts and histograms (`logs/k04/run2.log:87-98`).

### Controls (`logs/k04/run2.log`)

- **Negative allocator control (`neg_stack_read`):** `0` allocs, `0` reallocs, `0` B across 3,000 rows in all 5 runs (`logs/k04/run2.log:16, 100, 158, 216, 274`).
- **Positive allocator control — alloc (`pos_alloc_64b`):** Exactly `1.000000` alloc/row, `0` reallocs, `64.000` B/row (`hist=[a:64x3000]`) in all 5 runs (`logs/k04/run2.log:17, 101, 159, 217, 275`).
- **Positive allocator control — realloc (`pos_realloc_16_to_64b`):** Exactly `1.000000` alloc/row (`16 B`), `1.000000` realloc/row (`64 B` new, `+48 B` delta; `hist=[a:16x3000,r:64x3000]`) in all 5 runs (`logs/k04/run2.log:18, 102, 160, 218, 276`).
- **Part C controls:** Unmodified message accepted with 0 field diffs; overwriting first byte of `"prod"` with invalid UTF-8 `0x80` rejected; flipping LSB of `producer_id` accepted with differing `producer_id` (`logs/k04/run2.log:71`).

### Failed / Odd Runs Reported

- **`logs/k04/run1.log` (exit code 101, `logs/k04/run1.log:72-76`):** Parts A and B completed with the exact same allocation counts as `run2.log` (`logs/k04/run1.log:16-70`), then panicked on our initial Part C positive-reject control (`assert!(bad_utf8_res.is_err())`) because we overwrote byte 0 of the 4-byte inline string `"prod"` with `0xFF`. Inspection of `rkyv =0.8.18` (`src/string/repr.rs:185`) showed `rkyv` uses `0xFF` as its inline-string terminator sentinel, so writing `0xFF` at byte 0 legally turned `"prod"` into the valid empty inline string `""`. Replacing the test byte with `0x80` (a lone UTF-8 continuation byte) resolved the control bug in `run2.log`.

### What Could Still Make `k04` Wrong

- DuckDB's C++ allocations (`malloc`/`new`) are invisible to `#[global_allocator]`; total process allocation traffic includes C++ buffer/vector work not measured here.
- Different struct field orderings, enum variants, string lengths (inline `<= 8 B` vs out-of-line `> 8 B`), or `rkyv` feature flags (e.g., `unaligned`, `pointer_width_16`) would change message length `L`, padding byte counts, and Part C's flip breakdown.
- Using an iterator without an accurate `size_hint` (not `ExactSizeIterator`) would add reallocations to the first `Vec` inside `append_parameter_row`; our test specifically followed the card's "iterator that knows its length".

### Choices Left Open by `k04`

- Exact field values and tag strings (`("env", "prod")`, `("region", "us-east-1")`), message field order (`producer_id, schema_id, timestamp, tags, values`), `AlignedVec<16>` storage, 300 warmup rows and 3,000 counted rows (exact 1/3 nulls via `row_idx % 3 == 0`).
- Schemas for 4, 8, and 10 columns (4: `BIGINT, BOOLEAN, DOUBLE, VARCHAR(19)`; 8: 7-col + `BIGINT`; 10: 7-col + `BIGINT, VARCHAR(19), DOUBLE`).
- Tested both DuckDB's built-in `ToSqlOutput::Borrowed(ValueRef)` (64 B) and an 8-byte `BorrowedVal(&ArchivedRowValue)` `ToSql` wrapper so by-value vs pointer-sized iterator item effects are both exposed.
- Selected row 1 (all 7 columns non-null) as the primary Part C message and row 0 (col 7 `Null`) as a secondary check.

### Changes After Seeing Data (`k04`)

- Updated `k04/src/main.rs` after `run1.log` failed on the `0xFF` inline-string sentinel control to use `0x80` instead, and added `tot_dealloc_bytes` logging (eliminating a dead-code warning and verifying balanced frees).

### What We Did Not Do (`k04`)

- Did not run on macOS Apple Silicon (coordinator runs `./k04/run.sh` from `MAC.md`).
- Did not intercept libc `malloc`/`free` to count DuckDB's internal C++ allocations.
- Did not test multi-bit corruption or DuckDB container column types (`LIST`/`STRUCT`/`MAP`, which take `prepare_owned_containers`'s owned branch).

---

## Card `k05`: One commit per batch, or many batches per commit

### Answers (1–2 sentences per part)

- **Part A (Default settings, `fsync_mode=STANDARD`):** Gathering batches into larger commits (5 commits: four 123k-row + one 8k-row) is **13.50× faster** (median total `299.1 ms` vs `3,997.2 ms`; ratio spread `12.86×–14.38×` across 10 paired runs) than committing every batch individually (500 commits) (`logs/k05/run1.log:31-61`).
- **Part B (`SET fsync_mode = 'FULL'`):** On Linux, `FULL` is indistinguishable from default `STANDARD` (**13.44×** median ratio, spread `12.68×–14.95×`; median total `291.4 ms` gathered vs `3,979.0 ms` per-batch across 5 runs) (`logs/k05/run1.log:63-78`), because DuckDB's `LocalFileSystem::FileSync` only uses `fcntl(F_FULLFSYNC)` when `F_FULLFSYNC` is defined (macOS/iOS) and otherwise executes the same `fdatasync`/`fsync` path on Linux.
- **Part C (Exploratory, under 4 spinning CPU threads + 4 disk-syncing processes) & Post-C Part A:** Contention slowed per-batch total time by 1.57× (median `6,268.0 ms`, `fc_median` rising `7.21 -> 11.29 ms`) and slowed the more CPU/bulk-write-bound gathered mode by 2.10× (median `629.4 ms`), leaving gathered **10.26× faster** (spread `9.50×–11.77×` across 5 runs) (`logs/k05/run1.log:80-96`). Immediately after stopping load, Post-C Part A recovered to a median ratio of **13.34×** (`4,096.0 ms` vs `314.9 ms`, spread `12.96×–14.15×` across 5 runs, including one transient storage stall in run 5) (`logs/k05/run1.log:99-114`).
- **What the difference depends on:** Causal isolation via `SET fsync_mode = 'NONE'` (`logs/k05/doubt_fsync_none.log:25-34`) shows that **~73% of per-batch total time (~2.93 s; ~5.44 ms/commit × 500)** is per-commit `fdatasync`/`fsync` latency, while the remaining **5.14× gap** (`1,065.6 ms` vs `207.2 ms` even with zero fsync) comes from 500 small appender flushes + 500 WAL appends (`wal_pre = 13.32 MiB`) versus gathered commits exceeding `auto_checkpoint_skip_wal_threshold = 100000` (`logs/k05/run1.log:16`, bypassing WAL for its four 123k-row commits; `wal_pre = 488 KiB`).

### Numbers & Log Citations

#### Summary across Parts (`logs/k05/run1.log` & `logs/k05/doubt_fsync_none.log`)

| Series | Runs | `fsync_mode` | Per-batch total median [min, max] (ms) | Gathered total median [min, max] (ms) | Ratio `pb/g` median [min, max] | Per-batch `fc_med` median (ms) | Gathered `fc_med` median (ms) | Summary log line |
| --- | ---: | --- | --- | --- | --- | ---: | ---: | --- |
| Part A (default) | 10 | `STANDARD` | `3997.2 [3919.4, 4142.3]` | `299.1 [277.5, 309.7]` | `13.50 [12.86, 14.38]` | `7.205` | `40.838` | `logs/k05/run1.log:61` |
| Part B (`FULL`) | 5 | `FULL` | `3979.0 [3917.0, 4030.2]` | `291.4 [267.6, 317.7]` | `13.44 [12.68, 14.95]` | `7.210` | `37.876` | `logs/k05/run1.log:78` |
| Part C (under load) | 5 | `STANDARD` | `6268.0 [6004.9, 6661.6]` | `629.4 [510.3, 660.0]` | `10.26 [9.50, 11.77]` | `11.292` | `82.787` | `logs/k05/run1.log:96` |
| Post-C Part A | 5 | `STANDARD` | `4096.0 [3904.2, 6169.6]` | `314.9 [292.4, 436.0]` | `13.34 [12.96, 14.15]` | `7.389` | `43.856` | `logs/k05/run1.log:114` |
| Doubt (`NONE`) | 3 | `NONE` | `1065.6 [1049.2, 1167.9]` | `207.2 [206.8, 220.0]` | `5.14 [5.07, 5.31]` | `1.666` | `26.410` | `logs/k05/doubt_fsync_none.log:34` |

#### Per-Run Table (`logs/k05/run1.log` — every run verified `rows=500000, min_id=0, max_id=499999, d_tags=256, d_prods=4` after closing and reopening the DB file)

| Part & Run | Order | PB total (ms) | PB `fc_med` (ms) | G total (ms) | G `fc_med` (ms) | Ratio `pb/g` | Load avg (PB / G, 1m 5m 15m) | Log lines (`logs/k05/run1.log`) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- | --- |
| A run 1 | `pb_first` | 3945.821 | 7.1530 | 284.531 | 38.1692 | 13.8678 | `0.71 2.15 2.88` / `0.81 2.15 2.87` | `31, 32, 33` |
| A run 2 | `g_first` | 4104.283 | 7.4700 | 309.653 | 41.6914 | 13.2545 | `0.81 2.15 2.87` / `0.81 2.15 2.87` | `34, 35, 36` |
| A run 3 | `pb_first` | 4068.252 | 7.3908 | 294.169 | 38.6528 | 13.8296 | `0.91 2.15 2.87` / `1.00 2.14 2.86` | `37, 38, 39` |
| A run 4 | `g_first` | 4142.317 | 7.4165 | 305.097 | 42.6429 | 13.5770 | `1.00 2.14 2.86` / `1.00 2.14 2.86` | `40, 41, 42` |
| A run 5 | `pb_first` | 4045.249 | 7.2009 | 308.983 | 43.4580 | 13.0921 | `1.00 2.14 2.86` / `1.16 2.16 2.86` | `43, 44, 45` |
| A run 6 | `g_first` | 3919.433 | 7.0800 | 304.676 | 42.8530 | 12.8643 | `1.16 2.16 2.86` / `1.16 2.16 2.86` | `46, 47, 48` |
| A run 7 | `pb_first` | 3933.647 | 7.0938 | 299.840 | 39.9843 | 13.1192 | `1.38 2.19 2.87` / `1.43 2.19 2.87` | `49, 50, 51` |
| A run 8 | `g_first` | 3942.599 | 7.1069 | 285.643 | 37.6623 | 13.8025 | `1.43 2.19 2.87` / `1.43 2.19 2.87` | `52, 53, 54` |
| A run 9 | `pb_first` | 4004.974 | 7.2097 | 298.412 | 42.2383 | 13.4210 | `1.40 2.17 2.86` / `1.45 2.16 2.85` | `55, 56, 57` |
| A run 10 | `g_first` | 3989.502 | 7.2313 | 277.492 | 37.0876 | 14.3770 | `1.45 2.16 2.85` / `1.45 2.16 2.85` | `58, 59, 60` |
| B run 1 | `pb_first` | 3979.033 | 7.1532 | 306.647 | 43.9966 | 12.9760 | `1.49 2.16 2.85` / `1.53 2.16 2.84` | `63, 64, 65` |
| B run 2 | `g_first` | 3971.351 | 7.2100 | 273.857 | 37.8758 | 14.5015 | `1.53 2.16 2.84` / `1.53 2.16 2.84` | `66, 67, 68` |
| B run 3 | `pb_first` | 3917.016 | 7.1531 | 291.419 | 37.8237 | 13.4412 | `1.53 2.16 2.84` / `1.49 2.14 2.83` | `69, 70, 71` |
| B run 4 | `g_first` | 4002.043 | 7.2717 | 267.628 | 36.0132 | 14.9538 | `1.49 2.14 2.83` / `1.49 2.14 2.83` | `72, 73, 74` |
| B run 5 | `pb_first` | 4030.163 | 7.2314 | 317.744 | 41.9821 | 12.6837 | `1.45 2.12 2.82` / `1.49 2.12 2.82` | `75, 76, 77` |
| C run 1 | `pb_first` | 6457.014 | 11.2917 | 629.392 | 78.8089 | 10.2591 | `1.49 2.12 2.82` / `2.26 2.26 2.86` | `81, 82, 83` |
| C run 2 | `g_first` | 6661.558 | 11.5317 | 642.048 | 90.9205 | 10.3755 | `2.88 2.39 2.90` / `2.88 2.39 2.90` | `84, 85, 86` |
| C run 3 | `pb_first` | 6055.943 | 10.5242 | 620.734 | 82.7870 | 9.7561 | `3.77 2.59 2.96` / `4.27 2.71 3.00` | `87, 88, 89` |
| C run 4 | `g_first` | 6268.035 | 11.5558 | 660.023 | 91.8025 | 9.4967 | `4.81 2.85 3.04` / `4.27 2.71 3.00` | `90, 91, 92` |
| C run 5 | `pb_first` | 6004.855 | 10.9492 | 510.280 | 73.3063 | 11.7678 | `5.22 2.97 3.08` / `5.69 3.10 3.12` | `93, 94, 95` |
| A-post run 1 | `pb_first` | 3904.189 | 7.1317 | 294.819 | 40.4765 | 13.2427 | `5.69 3.10 3.12` / `5.31 3.07 3.11` | `99, 100, 101` |
| A-post run 2 | `g_first` | 4047.222 | 7.2683 | 292.380 | 36.9423 | 13.8423 | `5.31 3.07 3.11` / `5.31 3.07 3.11` | `102, 103, 104` |
| A-post run 3 | `pb_first` | 4095.974 | 7.3888 | 316.082 | 46.0323 | 12.9586 | `5.04 3.05 3.10` / `4.80 3.03 3.10` | `105, 106, 107` |
| A-post run 4 | `g_first` | 4200.939 | 7.4273 | 314.906 | 43.8560 | 13.3403 | `4.80 3.03 3.10` / `4.80 3.03 3.10` | `108, 109, 110` |
| A-post run 5* | `pb_first` | 6169.561 | 7.3945 | 436.016 | 67.2619 | 14.1499 | `4.58 3.01 3.09` / `4.29 2.98 3.08` | `111, 112, 113` |

*\*Odd run noted:* In `PART_A_POST_C run=5` (`logs/k05/run1.log:111-113`), median per-batch `fc_median_ms` remained normal (`7.3945 ms`), while `fc_sum_ms` jumped to `5,122.0 ms` and `close_ms` spiked to `832.3 ms` (vs `46–56 ms` in all other runs), and gathered `commit_med_ms` spiked to `39.5 ms` — characteristic of a brief VM host storage I/O stall during that run.

#### Phase Breakdown & Evidence That All Rows Arrived

- **Row arrival verification:** Every measurement closed `Connection`, reopened the database file fresh from disk, and asserted `SELECT COUNT(*), MIN(event_id), MAX(event_id), COUNT(DISTINCT tag), COUNT(DISTINCT producer_id) FROM events` returned `(500000, 0, 499999, 256, 4)` (`logs/k05/run1.log:31-112`, `logs/k05/doubt_fsync_none.log:25-32`).
- **Typical phase breakdown (Part A run 1, `logs/k05/run1.log:31-32`):**
  - Per-batch (500 commits): `append_sum = 66.6 ms`, `flush_med = 1.131 ms`, `commit_med = 6.019 ms`, `fc_sum = 3,690.2 ms` (93.5% of total), `close = 46.5 ms`; `db_pre = 1.32 MB`, `wal_pre = 13.32 MB`, `db_post = 2.11 MB`, `wal_post = 0`.
  - Gathered (5 commits): `append_sum = 42.4 ms`, `flush_med = 26.613 ms`, `commit_med = 11.556 ms`, `fc_sum = 171.2 ms` (60.2% of total), `close = 68.5 ms`; `db_pre = 2.11 MB`, `wal_pre = 487.7 KB`, `db_post = 3.94 MB`, `wal_post = 0`.
- **Causal doubt check (`SET fsync_mode = 'NONE'`, `logs/k05/doubt_fsync_none.log:25-34`):**
  - Run 1: PB `1,167.9 ms` (`fc_med = 1.831 ms`, `commit_med = 0.676 ms`) vs G `220.0 ms` (`fc_med = 28.636 ms`, `commit_med = 0.415 ms`), ratio `5.3080` (`L25-27`).
  - Run 2: PB `1,065.6 ms` (`fc_med = 1.666 ms`, `commit_med = 0.620 ms`) vs G `207.2 ms` (`fc_med = 25.536 ms`, `commit_med = 0.351 ms`), ratio `5.1435` (`L28-30`).
  - Run 3: PB `1,049.2 ms` (`fc_med = 1.637 ms`, `commit_med = 0.615 ms`) vs G `206.8 ms` (`fc_med = 26.410 ms`, `commit_med = 0.352 ms`), ratio `5.0744` (`L31-33`).

### Controls (`logs/k05/run1.log:25-29`)

- **Negative control (`CONTROL_NEG`, gathered vs gathered, 3 pairs):** Ratios `1.0114`, `1.0762`, `0.9590` (`5` vs `5` commits; `logs/k05/run1.log:25-27`), confirming no systematic slot bias and ~±6% run-to-run variance.
- **Positive control (`CONTROL_POS`, 50 batches + 2 ms explicit delay per commit, 2 pairs):** Per-batch (50 commits) took `526.2 ms` / `506.6 ms` (`fc_med = 9.31 / 9.06 ms`) vs Gathered (1 commit) `77.3 ms` / `73.8 ms`, difference `449.0 / 432.7 ms` (ratio `6.81× / 6.86×`; `logs/k05/run1.log:28-29`), confirming the harness cleanly resolves per-transaction latency.

### What Could Still Make `k05` Wrong

- Remote Linux ran inside a VM (`overlay` filesystem over virtualized storage); physical NVMe / APFS on Apple Silicon Mac will have different absolute `fsync` and `F_FULLFSYNC` latencies — especially in Part B (`FULL`), which is a no-op difference on Linux but activates `fcntl(F_FULLFSYNC)` on macOS.
- Creating a fresh `Appender` per transaction inside `BEGIN TRANSACTION` vs reusing one appender could differ slightly, though total `append_sum` (including all 500 appender opens + Arrow conversions) was only `67 ms` vs `42 ms` gathered (~`25 ms` total difference out of `~3,700 ms`).
- Because the 500 batches are pre-built in memory and pushed continuously without producer pacing, Gathered always hit the 122,880-row threshold (5 commits) rather than the 250 ms timer; a slow producer that triggers the 250 ms timeout would produce more, smaller commits.
- During `PART_A_POST_C`, the Linux 1-minute load average decayed gradually from `5.69` to `4.29` even though active runnable tasks immediately dropped to `1/98` after `LoadGuard::stop()` (`logs/k05/run1.log:97-112`).

### Choices Left Open by `k05`

- Table creation (`CREATE TABLE`) and `SET fsync_mode` happen before the timer starts; timer runs from synchronized producer/writer barrier release until after final `COMMIT` and `conn.close()`.
- Pre-built `RecordBatch`es are cloned via cheap Arrow `Arc` refcount increments before each run's timer starts.
- Gathered flushes at `>= 122,880` rows (123 batches = 123,000 rows per full commit, yielding 4 commits of 123,000 rows + 1 commit of 8,000 rows = 5 commits).
- Part C load: 1 child process with `available_parallelism()` (4) spinning threads + 4 child processes each writing 64 KiB blocks to a bounded 16 MiB file in the same `$TMPDIR` directory and calling `File::sync_all()` after each write, all stopped and deleted via RAII guard before Post-C Part A (5 runs).

### Changes After Seeing Data (`k05`)

- After `run1.log` showed Part A (`STANDARD`) and Part B (`FULL`) were identical on Linux and `local_file_system.cpp` confirmed `F_FULLFSYNC` is macOS-only, added an optional `--doubt-fsync-none <N>` flag (default 0, leaving `./k05/run.sh` unchanged) and ran `logs/k05/doubt_fsync_none.log` to directly measure non-fsync overhead on Linux.

### What We Did Not Do (`k05`)

- Did not run on macOS Apple Silicon (coordinator runs `./k05/run.sh` from `MAC.md`, which will reveal the macOS `STANDARD` vs `FULL` `F_FULLFSYNC` gap).
- Did not test a throttled/slow producer that triggers Gathered's 250 ms time limit instead of the 122,880-row limit.

---

## Card `k14`: A small actor beside CPU work

### Answers (1–2 sentences per part)

- **Part A (`N = 8`, probe on `block_on` thread):** Keeping CPU bursts in a 2-thread **`rayon` pool** kept ping RTTs at **`Idle` levels or slightly faster** (median `p50 = 0.059 ms`, `p99 = 0.190 ms`, `max = 0.11–2.41 ms`, `max_concurrent = 2`), whereas **`Inline`** CPU work starved the 2 Tokio workers and drove ping RTTs to multiples of the 40 ms burst (median `p50 = 38.8 ms`, `p99 = 140.0 ms`, `max = 160.0 ms`, `max_concurrent = 2`) (`logs/k14/run1.log:21-60`). **`Blocking`** (`spawn_blocking`) ran all 8 bursts concurrently (`max_concurrent = 8`), keeping `p50` tiny (`0.010 ms`) while OS scheduler preemption on 4 cores pushed `p99` to `3.8–8.0 ms` and `max` to `4.0–12.0 ms` (`logs/k14/run1.log:23-59`).
- **Part B (`N = 256`, probe on `block_on` thread):** Unbounded **`Blocking`** spawned up to 84–256 simultaneous spinning OS threads on 4 cores, driving ping `p99` to `4.3–115.9 ms` (`max` up to `204.0 ms`) with `drain = 40–263 ms`, while **`Gated`** (`Semaphore(2)` + `spawn_blocking`) capped concurrency at `2`, kept ping `p99` at `0.09–2.19 ms` (`med 0.22 ms`), and drained in **`18.2–36.0 ms`** (`med 25.1 ms`, less than one burst) (`logs/k14/run1.log:62-90`). **`Pool`** (ungated submission to 2-thread `rayon`) matched `Gated`'s low ping RTT (`p99 = 0.07–0.47 ms`, `max_concurrent = 2`), **but took `5,091–5,109 ms` (> 5.09 s) to drain** all ~256 already-queued 40 ms bursts (`logs/k14/run1.log:64-91`).
- **Part C (`N = 8`, `Inline`, probe spawned onto the runtime):** Spawning the probe onto the starved 2-worker runtime made measured ping RTT look deceptively tiny (`p50 = 0.0035–0.0049 ms`, `p99 = 0.0060–0.0081 ms`, `max = 0.0068–0.0191 ms`), **because the starvation moved entirely into the probe's 5 ms sleeps** (lateness `p99 = 195.03–195.23 ms`, with individual sleeps delayed in discrete `40k − 5 ms` multiples: `35, 75, 115, 155, 195 ms`), after which Tokio's LIFO slot bounced ping and reply immediately on the freshly freed worker (`logs/k14/run1.log:93-102`).

### Numbers & Log Citations (`logs/k14/run1.log`)

#### Summary Across Runs

| Part & Mode | Runs | `p50` ms med [min, max] | `p95` ms med [min, max] | `p99` ms med [min, max] | `max` ms med [min, max] | `max_concurrent` [min, max] | Drain ms med [min, max] / Sleep late `p99` ms | Log lines |
| --- | ---: | --- | --- | --- | --- | --- | --- | --- |
| A `idle` (`N=0`) | 10 | `0.127 [0.114, 0.145]` | `0.221 [0.178, 0.248]` | `0.272 [0.200, 0.305]` | `0.326 [0.226, 0.815]` | `[0, 0]` | sleep `p99`: `1.47 [1.38, 1.86]` | `21,25,29,33,37,41,45,49,53,57` |
| A `inline` (`N=8`) | 10 | `38.78 [1.58, 40.01]` | `79.98 [38.43, 80.07]` | `139.98 [38.83, 160.04]` | `159.98 [159.74, 160.27]` | `[2, 2]` | sleep `p99`: `155.0 [153.9, 155.8]` | `22,26,30,34,38,42,46,50,54,58` |
| A `blocking` (`N=8`) | 10 | `0.010 [0.005, 0.018]` | `2.84 [0.04, 3.97]` | `4.01 [3.80, 8.00]` | `4.63 [3.96, 11.99]` | `[8, 8]` | sleep `p99`: `6.99 [4.90, 14.71]` | `23,27,31,35,39,43,47,51,55,59` |
| A `pool` (`N=8`) | 10 | `0.059 [0.013, 0.073]` | `0.160 [0.070, 0.175]` | `0.190 [0.084, 0.250]` | `0.238 [0.105, 2.409]` | `[2, 2]` | sleep `p99`: `1.54 [1.41, 5.31]` | `24,28,32,36,40,44,48,52,56,60` |
| B `blocking` (`N=256`) | 10 | `0.005 [0.004, 7.992]` | `6.01 [4.01, 68.00]` | `31.90 [4.33, 115.93]` | `71.14 [8.38, 204.00]` | `[84, 256]` | drain: `126.2 [40.1, 262.8]` | `62,65,68,71,74,77,80,83,86,89` |
| B `gated` (`N=256`) | 10 | `0.053 [0.013, 0.075]` | `0.164 [0.038, 0.184]` | `0.222 [0.090, 2.191]` | `0.306 [0.157, 4.413]` | `[2, 2]` | drain: `25.1 [18.2, 36.0]` | `63,66,69,72,75,78,81,84,87,90` |
| B `pool` (`N=256`) | 10 | `0.063 [0.016, 0.084]` | `0.158 [0.061, 0.214]` | `0.213 [0.072, 0.466]` | `0.325 [0.154, 3.709]` | `[2, 2]` | drain: `5097.8 [5091.4, 5109.1]` | `64,67,70,73,76,79,82,85,88,91` |
| C `inline_spawned` (`N=8`) | 5 | `0.0040 [0.0035, 0.0049]` | `0.0059 [0.0050, 0.0063]` | `0.0066 [0.0060, 0.0081]` | `0.0074 [0.0068, 0.0191]` | `[2, 2]` | sleep `p99`: `195.04 [195.03, 195.23]` | `93,95,97,99,101` |
| Doubt A `inline` (`std::thread::sleep`) | 3 | `34.90 [34.90, 34.90]` | `75.04 [74.97, 75.48]` | `154.85 [114.89, 154.85]` | `159.84 [159.84, 159.86]` | `[2, 2]` | sleep `p99`: `0.28 [0.19, 3.81]` | `104,105,106` |

#### Per-Run Tables (`logs/k14/run1.log`)

**Part A (`N = 8`, probe on `block_on` thread):**

| Run | Mode | `p50` (ms) | `p95` (ms) | `p99` (ms) | `max` (ms) | `max_conc` | Line |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | `idle` / `inline` / `blocking` / `pool` | `0.114` / `38.73` / `0.005` / `0.054` | `0.178` / `80.04` / `0.066` / `0.136` | `0.200` / `160.04` / `3.848` / `0.178` | `0.226` / `160.08` / `4.004` / `0.192` | `0`/`2`/`8`/`2` | `21-24` |
| 2 | `idle` / `inline` / `blocking` / `pool` | `0.134` / `39.89` / `0.016` / `0.072` | `0.241` / `80.02` / `1.937` / `0.162` | `0.305` / `159.99` / `4.038` / `0.201` | `0.324` / `160.02` / `4.567` / `2.409` | `0`/`2`/`8`/`2` | `25-28` |
| 3 | `idle` / `inline` / `blocking` / `pool` | `0.145` / `3.648` / `0.005` / `0.056` | `0.248` / `38.43` / `1.906` / `0.161` | `0.265` / `76.32` / `7.999` / `0.241` | `0.318` / `159.87` / `11.99` / `0.246` | `0`/`2`/`8`/`2` | `29-32` |
| 4 | `idle` / `inline` / `blocking` / `pool` | `0.117` / `38.82` / `0.012` / `0.061` | `0.216` / `80.06` / `3.966` / `0.160` | `0.276` / `120.08` / `4.285` / `0.230` | `0.815` / `159.85` / `4.695` / `0.254` | `0`/`2`/`8`/`2` | `33-36` |
| 5 | `idle` / `inline` / `blocking` / `pool` | `0.136` / `40.01` / `0.009` / `0.069` | `0.225` / `80.04` / `0.044` / `0.161` | `0.280` / `159.97` / `3.796` / `0.195` | `0.458` / `160.02` / `3.959` / `0.335` | `0`/`2`/`8`/`2` | `37-40` |
| 6 | `idle` / `inline` / `blocking` / `pool` | `0.127` / `1.578` / `0.012` / `0.013` | `0.218` / `38.76` / `3.944` / `0.070` | `0.243` / `38.83` / `4.021` / `0.084` | `0.255` / `159.74` / `4.835` / `0.105` | `0`/`2`/`8`/`2` | `41-44` |
| 7 | `idle` / `inline` / `blocking` / `pool` | `0.125` / `39.95` / `0.005` / `0.066` | `0.240` / `80.07` / `1.887` / `0.175` | `0.276` / `120.11` / `3.994` / `0.185` | `0.420` / `159.81` / `4.023` / `0.201` | `0`/`2`/`8`/`2` | `45-48` |
| 8 | `idle` / `inline` / `blocking` / `pool` | `0.127` / `38.40` / `0.017` / `0.073` | `0.199` / `79.95` / `3.893` / `0.171` | `0.276` / `159.86` / `3.991` / `0.250` | `0.328` / `160.03` / `4.017` / `0.260` | `0`/`2`/`8`/`2` | `49-52` |
| 9 | `idle` / `inline` / `blocking` / `pool` | `0.126` / `38.86` / `0.018` / `0.050` | `0.227` / `79.94` / `3.973` / `0.155` | `0.268` / `159.87` / `5.881` / `0.185` | `0.399` / `160.27` / `5.888` / `0.230` | `0`/`2`/`8`/`2` | `53-56` |
| 10 | `idle` / `inline` / `blocking` / `pool` | `0.128` / `2.644` / `0.005` / `0.056` | `0.203` / `38.43` / `3.739` / `0.129` | `0.246` / `42.76` / `3.994` / `0.162` | `0.277` / `159.95` / `5.873` / `0.206` | `0`/`2`/`8`/`2` | `57-60` |

**Part B (`N = 256`, probe on `block_on` thread):**

| Run | `blocking` `p50`/`p95`/`p99`/`max` (ms) [conc, drain ms] | `gated` `p50`/`p95`/`p99`/`max` (ms) [conc, drain ms] | `pool` `p50`/`p95`/`p99`/`max` (ms) [conc, drain ms] | Lines |
| ---: | --- | --- | --- | ---: |
| 1 | `0.006`/`12.49`/`44.00`/`176.6` [256, `128.1`] | `0.054`/`0.178`/`0.220`/`0.289` [2, `18.2`] | `0.073`/`0.184`/`0.235`/`0.254` [2, `5098.0`] | `62-64` |
| 2 | `0.004`/`4.006`/`4.331`/`14.14` [84, `262.8`] | `0.032`/`0.177`/`0.208`/`0.324` [2, `27.6`] | `0.084`/`0.195`/`0.213`/`0.447` [2, `5095.6`] | `65-67` |
| 3 | `7.992`/`68.00`/`115.9`/`141.7` [256, `92.2`] | `0.056`/`0.179`/`0.312`/`0.831` [2, `29.7`] | `0.054`/`0.155`/`0.191`/`0.236` [2, `5101.7`] | `68-70` |
| 4 | `0.005`/`4.016`/`8.687`/`35.70` [125, `216.7`] | `0.075`/`0.184`/`0.225`/`0.226` [2, `25.6`] | `0.042`/`0.122`/`0.179`/`0.729` [2, `5097.0`] | `71-73` |
| 5 | `0.004`/`4.026`/`24.03`/`86.27` [245, `56.1`] | `0.014`/`0.083`/`0.090`/`0.157` [2, `36.0`] | `0.067`/`0.148`/`0.215`/`0.396` [2, `5101.7`] | `74-76` |
| 6 | `0.006`/`7.988`/`39.77`/`107.2` [256, `56.0`] | `0.052`/`0.158`/`0.208`/`0.241` [2, `24.5`] | `0.042`/`0.145`/`0.203`/`0.220` [2, `5103.6`] | `77-79` |
| 7 | `0.008`/`14.30`/`88.00`/`204.0` [256, `124.2`] | `0.014`/`0.095`/`2.191`/`2.879` [2, `25.7`] | `0.058`/`0.161`/`0.466`/`0.485` [2, `5091.4`] | `80-82` |
| 8 | `0.005`/`36.08`/`51.84`/`56.01` [256, `40.1`] | `0.055`/`0.152`/`0.181`/`0.779` [2, `22.5`] | `0.079`/`0.176`/`0.212`/`0.231` [2, `5097.6`] | `83-85` |
| 9 | `0.004`/`4.009`/`8.265`/`8.380` [125, `220.5`] | `0.013`/`0.038`/`0.697`/`4.413` [2, `24.6`] | `0.069`/`0.214`/`0.269`/`3.709` [2, `5096.8`] | `86-88` |
| 10 | `0.004`/`4.009`/`8.001`/`11.99` [151, `172.4`] | `0.072`/`0.171`/`0.235`/`0.247` [2, `19.2`] | `0.016`/`0.061`/`0.072`/`0.154` [2, `5109.1`] | `89-91` |

**Part C (`N = 8`, `Inline`, spawned probe — all 99 individual sleep lateness values recorded on lines `94, 96, 98, 100, 102`):**

| Run | Ping `p50` (ms) | Ping `p95` (ms) | Ping `p99` (ms) | Ping `max` (ms) | `max_conc` | Sleep late `p50` (ms) | Sleep late `p95` (ms) | Sleep late `p99` (ms) | Sleep late `max` (ms) | Log lines |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 0.0039 | 0.0060 | 0.0072 | 0.0074 | 2 | 114.4956 | 195.0296 | 195.0367 | 195.0367 | `93, 94` |
| 2 | 0.0035 | 0.0050 | 0.0081 | 0.0099 | 2 | 114.9291 | 195.0194 | 195.0260 | 195.0260 | `95, 96` |
| 3 | 0.0043 | 0.0059 | 0.0060 | 0.0073 | 2 | 155.0453 | 195.0247 | 195.0371 | 195.0371 | `97, 98` |
| 4 | 0.0040 | 0.0059 | 0.0063 | 0.0191 | 2 | 155.4751 | 195.0259 | 195.2323 | 195.2323 | `99, 100` |
| 5 | 0.0049 | 0.0063 | 0.0066 | 0.0068 | 2 | 155.1634 | 195.0272 | 195.0867 | 195.0867 | `101, 102` |

### Controls (`logs/k14/run1.log:15-19`)

- **Negative RTT (`neg_rtt_idle`):** `p50 = 0.118 ms`, `p99 = 0.325 ms`, `max = 2.588 ms`, `max_concurrent = 0` (`L15`).
- **Positive RTT (`pos_rtt_15ms_actor`, 15 ms spin inside actor):** `p50 = 15.15 ms`, `p99 = 15.24 ms`, `max = 15.24 ms` (`L16`), confirming RTT instrumentation tracks actor latency accurately.
- **Positive burst duration & concurrency (`pos_burst_4threads`, 4 barrier-synced OS threads):** `max_concurrent = 4`, `bursts_completed = 4`, `min_burst_ms = 40.0000`, `max_burst_ms = 40.0000` (`L17`), confirming the 40 ms spin loop was not optimized away and concurrency counting is exact.
- **Negative sleep lateness (`neg_sleep_spawned_idle`):** `sleep_late_p99 = 1.382 ms` (`L18`).
- **Positive sleep lateness (`pos_sleep_1worker_inline`, 1-worker runtime with 1 inline 40 ms spinner):** `sleep_late_p99 = 75.032 ms` while `rtt_p99 = 0.0040 ms` (`L19`), independently reproducing and validating the Part C starvation/LIFO-slot detection.

### Doubt Checks & Subtlety Found (`logs/k14/run1.log:22-58, 104-106`)

- **Timer-driver coupling on `block_on` (`DOUBT_STD_SLEEP`):** In Part A `inline`, using `tokio::time::sleep(5ms).await` inside `rt.block_on(...)` caused the `block_on` thread's own 5 ms sleep to return `154–156 ms` late (`sleep_late_p99_ms`, `L22,26,30,34,38,42,46,50,54,58`) because Tokio's timer driver is turned by the starved worker threads. In 3 of 10 runs (`run=3, 6, 10`, `L30,42,58`), waking in phase with a finishing worker lowered `p50` to `1.58–3.65 ms` (though `max` remained `159.7–160.0 ms`). Replacing `tokio::time::sleep` with `std::thread::sleep(5ms)` on the `block_on` thread (`DOUBT_STD_SLEEP`, `L104-106`) restored accurate 5 ms pacing (`sleep_late_p99 = 0.19–3.81 ms`) and produced tight, consistent inline RTTs across all 3 runs (`p50 = 34.90 ms`, `p95 = 75.0 ms`, `p99 = 114.9–154.9 ms`, `max = 159.8 ms`).
- **Burst integrity:** Across all non-idle runs, `min_burst_ms` was always `40.000 ms` (`logs/k14/run1.log:22-101`). In Part B `blocking`, OS CFS contention across 84–256 spinning threads on 4 cores stretched `max_burst_ms` up to `700.0 ms` (`L68`).

### What Could Still Make `k14` Wrong

- Core count matters for `Blocking` and `Pool`: this Linux VM has 4 vCPUs, so 2 Tokio workers + 2 rayon/gated threads fit without CPU oversubscription (`2 + 2 = 4`), while `Blocking` with `N = 8` (2× cores) and `N = 256` (64× cores) heavily oversubscribed the CPU. On an Apple Silicon Mac with more cores (8–16), `Part A Blocking (N=8)` may experience far less OS preemption than on 4 cores, whereas `Part B Blocking (N=256)` will still heavily oversubscribe.
- Because `k14` Part A/B uses `tokio::time::sleep(5ms)` in `rt.block_on`, `Inline` mode couples the probe's inter-ping sleep to Tokio's starved timer wheel (documented above alongside the `std::thread::sleep` doubt check).
- In `Part B Pool`, drain time (`~5.1 s`) directly reflects that submitted bursts run to completion rather than polling a cancellation flag mid-queue.

### Choices Left Open by `k14`

- `mpsc` channel buffer capacity = 16 (pings are strictly sequential, so at most 1 ping is in flight).
- 99 inter-ping sleeps between 100 pings (`sleep_late = actual_ms - 5.0`); nearest-rank percentile formula `x[ceil(p/100 * n) - 1]`.
- Fresh Tokio runtime (2 workers) and fresh `rayon` pool (2 threads) per mode per run, dropped cleanly before the next case.
- Probe waits briefly until load tasks have entered and `>= 2` bursts have started before sending ping 0; submitted `cpu_burst` closures run their full 40 ms without internal cancellation (matching the card's distinction that `Gated` checks post-probe stop after acquiring its permit and before submitting).

### Changes After Seeing Data (`k14`)

- None; the planned design and doubt checks ran cleanly on the first attempt (`logs/k14/run1.log`).

### What We Did Not Do (`k14`)

- Did not run on macOS Apple Silicon (coordinator runs `./k14/run.sh` from `MAC.md`).
- Did not vary Tokio's `max_blocking_threads` (left at default 512) or test a separate `tokio::time::sleep` vs `std::thread::sleep` comparison for Part B.
