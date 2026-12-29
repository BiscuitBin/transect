# Experimental Results

All measurements below were run on the remote Linux environment:

- **Host:** Linux `6.18.65` x86_64 (`INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz`, 4 vCPUs, 15.6 GiB RAM, KVM full virtualization, 96 KiB L1d / 4 MiB L2 / 260 MiB L3 reported by `lscpu`, disk-backed `overlay` on `/tmp`).
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, release builds (`opt-level = 3`, `lto = "thin"`, `codegen-units = 1`), locked dependencies (`--locked`).
- **Mac runs:** Self-contained Apple Silicon commands are provided in `MAC.md` (`./k03/run.sh`, `./k16/run.sh`, `./k17/run.sh`) and were smoke-tested on Linux. Actual macOS runs are left to the coordinator.

Every number in this document cites its exact raw log file and line (`path:line`). All runs—including initial pre-warmup runs, diagnostics, and smoke runs with outliers—are reported.

---

## Card k03: Two ways of putting the same rows into DuckDB

### Answer
On this 4-vCPU Linux VM, adding rows as Arrow batches (`Appender::append_record_batch`) is substantially faster end-to-end than adding rows one at a time (`Appender::append_row`): **2.57× faster** with `rkyv` (median 137,703 vs 53,532 rows/s) and **1.76× faster** with `postcard` (median 93,592 vs 53,323 rows/s) in the main 50,000-row commit series. Under the second series (50,000 rows or 250 ms), time-triggered commits fire on every cell and the batch path remains **2.31× faster** with `rkyv` (123,705 vs 53,461 rows/s, 3–4 vs 7–8 commits) and **1.61× faster** with `postcard` (81,169 vs 50,374 rows/s, 4–5 vs 7–8 commits); the smaller `postcard` speedup reflects 5-thread-on-4-vCPU channel and allocator contention unmasked once DuckDB ingestion speeds up.

### Main Series Summary (commits at exact 50,000 and 100,000 rows; 15 interleaved rounds)

Wire payload averages: `rkyv` = `209.55` B/row, `postcard` = `145.46` B/row (`logs/k03/main.log:13`). Every run committed twice (`triggers=[rows:50000,rows:50000]`) and passed full aggregate + spot-row verification (`verified=true`, `logs/k03/main.log:36-123`).

| Cell | Runs | Median (rows/s) | Min | Q1 | Q3 | Max | IQR | Log line |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| `rkyv_row` | 15 | **53,532.30** | 51,208.04 | 52,215.83 | 56,777.22 | 58,580.20 | 4,561.38 | `logs/k03/main.log:125` |
| `rkyv_batch` | 15 | **137,702.91** | 103,535.02 | 111,720.00 | 147,613.60 | 203,553.59 | 35,893.60 | `logs/k03/main.log:126` |
| `postcard_row` | 15 | **53,322.80** | 50,099.54 | 51,325.22 | 54,548.41 | 56,722.34 | 3,223.19 | `logs/k03/main.log:127` |
| `postcard_batch` | 15 | **93,591.62** | 78,671.79 | 84,564.15 | 99,055.23 | 118,954.14 | 14,491.09 | `logs/k03/main.log:128` |

Batch-to-row throughput ratios (main series):

| Format | Ratio of medians | Round ratio median | Round ratio min | Round ratio max | Round ratio IQR | Log line |
|---|---:|---:|---:|---:|---:|---|
| `rkyv` | **2.5723** | 2.4572 | 1.8628 | 3.8915 | 0.5642 | `logs/k03/main.log:129` |
| `postcard` | **1.7552** | 1.8078 | 1.4183 | 2.1141 | 0.2517 | `logs/k03/main.log:130` |

Per-round main-series runs (`logs/k03/main.log`, all `commits=2`, `triggers=[rows:50000,rows:50000]`, `verified=true`):

| Round | Order | `rkyv_row` (rows/s) | `rkyv_batch` (rows/s) | `rkyv` B/R | `postcard_row` (rows/s) | `postcard_batch` (rows/s) | `postcard` B/R | Log lines |
|---:|---|---:|---:|---:|---:|---:|---:|---|
| 1 | `rr,rb,pr,pb` | 58,078.06 | 149,771.77 | 2.5788 | 51,430.20 | 85,750.51 | 1.6673 | `logs/k03/main.log:35-40` |
| 2 | `rb,rr,pb,pr` | 56,771.52 | 137,702.91 | 2.4256 | 53,322.80 | 97,054.56 | 1.8201 | `logs/k03/main.log:41-46` |
| 3 | `pr,pb,rr,rb` | 51,360.41 | 126,200.95 | 2.4572 | 53,677.40 | 100,093.69 | 1.8647 | `logs/k03/main.log:47-52` |
| 4 | `pb,pr,rb,rr` | 55,580.55 | 103,535.02 | 1.8628 | 53,369.31 | 98,016.78 | 1.8366 | `logs/k03/main.log:53-58` |
| 5 | `rr,pr,rb,pb` | 51,208.04 | 105,527.87 | 2.0608 | 53,289.03 | 86,216.66 | 1.6179 | `logs/k03/main.log:59-64` |
| 6 | `pb,rb,pr,rr` | 53,184.15 | 149,681.32 | 2.8144 | 50,916.08 | 94,061.08 | 1.8474 | `logs/k03/main.log:65-70` |
| 7 | `rb,pb,rr,pr` | 53,532.30 | 114,102.17 | 2.1315 | 56,722.34 | 102,543.36 | 1.8078 | `logs/k03/main.log:71-76` |
| 8 | `pr,rr,pb,rb` | 52,124.44 | 115,593.57 | 2.2176 | 51,452.51 | 78,671.79 | 1.5290 | `logs/k03/main.log:77-82` |
| 9 | `rr,rb,pr,pb` | 52,307.23 | 203,553.59 | 3.8915 | 55,210.05 | 108,521.16 | 1.9656 | `logs/k03/main.log:83-88` |
| 10 | `rb,rr,pb,pr` | 54,322.03 | 109,337.83 | 2.0128 | 56,266.62 | 118,954.14 | 2.1141 | `logs/k03/main.log:89-94` |
| 11 | `pr,pb,rr,rb` | 58,580.20 | 109,157.35 | 1.8634 | 51,220.24 | 83,406.19 | 1.6284 | `logs/k03/main.log:95-100` |
| 12 | `pb,pr,rb,rr` | 57,057.00 | 144,642.47 | 2.5351 | 53,886.77 | 85,722.10 | 1.5908 | `logs/k03/main.log:101-106` |
| 13 | `rr,pr,rb,pb` | 51,970.74 | 151,463.00 | 2.9144 | 56,433.83 | 80,039.99 | 1.4183 | `logs/k03/main.log:107-112` |
| 14 | `pb,rb,pr,rr` | 56,782.92 | 141,856.27 | 2.4982 | 50,720.52 | 79,855.16 | 1.5744 | `logs/k03/main.log:113-118` |
| 15 | `rb,pb,rr,pr` | 53,084.40 | 145,545.88 | 2.7418 | 50,099.54 | 93,591.62 | 1.8681 | `logs/k03/main.log:119-124` |

### Second Series Summary (commits at 50,000 rows or 250 ms; 5 interleaved rounds)

| Cell | Runs | Median (rows/s) | Min | Q1 | Q3 | Max | IQR | Commits (triggers) | Log line |
|---|---:|---:|---:|---:|---:|---:|---:|---|---|
| `rkyv_row` | 5 | **53,461.22** | 51,661.71 | 51,803.30 | 53,951.79 | 54,244.75 | 2,148.49 | 7–8 (6–7 `timer` + 1 `eof`) | `logs/k03/main.log:162` |
| `rkyv_batch` | 5 | **123,704.81** | 97,834.67 | 120,997.49 | 132,994.15 | 134,383.02 | 11,996.66 | 3–4 (2–3 `timer` + 1 `eof`) | `logs/k03/main.log:163` |
| `postcard_row` | 5 | **50,373.83** | 48,934.47 | 49,205.04 | 53,027.81 | 53,577.65 | 3,822.77 | 7–8 (6–7 `timer` + 1 `eof`) | `logs/k03/main.log:164` |
| `postcard_batch` | 5 | **81,169.45** | 80,304.62 | 80,846.85 | 94,513.76 | 101,840.16 | 13,666.92 | 4–5 (3–4 `timer` + 1 `eof`) | `logs/k03/main.log:165` |

Batch-to-row throughput ratios (second series):

| Format | Ratio of medians | Round ratio median | Round ratio min | Round ratio max | Round ratio IQR | Log line |
|---|---:|---:|---:|---:|---:|---|
| `rkyv` | **2.3139** | 2.3945 | 1.8300 | 2.4908 | 0.1160 | `logs/k03/main.log:166` |
| `postcard` | **1.6113** | 1.6049 | 1.4988 | 2.0697 | 0.4007 | `logs/k03/main.log:167` |

Per-round second-series runs (`logs/k03/main.log`, all `verified=true`):

| Round | Cell | Rows/s | Commits | Triggers (rows per commit) | Round B/R | Log line |
|---:|---|---:|---:|---|---:|---|
| 1 | `rkyv_row` | 54,244.75 | 7 | `timer:11520,13120,12096,12800,11904,12928; eof:25632` | — | `logs/k03/main.log:133` |
| 1 | `rkyv_batch` | 132,994.15 | 3 | `timer:22976,35328; eof:41696` | 2.4517 | `logs/k03/main.log:134,137` |
| 1 | `postcard_row` | 53,577.65 | 7 | `timer:13056,11776,11840,12800,11520,11328; eof:27680` | — | `logs/k03/main.log:135` |
| 1 | `postcard_batch` | 80,304.62 | 5 | `timer:19968,17920,19520,16896; eof:25696` | 1.4988 | `logs/k03/main.log:136,137` |
| 2 | `rkyv_batch` | 134,383.02 | 3 | `timer:30144,24832; eof:45024` | 2.4908 | `logs/k03/main.log:139,143` |
| 2 | `rkyv_row` | 53,951.79 | 7 | `timer:11264,13184,11392,12736,12096,13760; eof:25568` | — | `logs/k03/main.log:140` |
| 2 | `postcard_batch` | 81,169.45 | 5 | `timer:22912,14528,17280,20992; eof:24288` | 1.5307 | `logs/k03/main.log:141,143` |
| 2 | `postcard_row` | 53,027.81 | 7 | `timer:12928,11520,12992,11392,11904,11008; eof:28256` | — | `logs/k03/main.log:142` |
| 3 | `postcard_row` | 50,373.83 | 8 | `timer:11584,12288,11072,11520,11648,11328,11328; eof:19232` | — | `logs/k03/main.log:145` |
| 3 | `postcard_batch` | 80,846.85 | 5 | `timer:22656,20160,17600,19840; eof:19744` | 1.6049 | `logs/k03/main.log:146,149` |
| 3 | `rkyv_row` | 53,461.22 | 7 | `timer:12096,12672,11200,11456,11776,12288; eof:28512` | — | `logs/k03/main.log:147` |
| 3 | `rkyv_batch` | 97,834.67 | 4 | `timer:26304,21824,20992; eof:30880` | 1.8300 | `logs/k03/main.log:148,149` |
| 4 | `postcard_batch` | 101,840.16 | 4 | `timer:27968,15296,28032; eof:28704` | 2.0697 | `logs/k03/main.log:151,155` |
| 4 | `postcard_row` | 49,205.04 | 8 | `timer:12032,12160,11264,11840,11392,10368,11392; eof:19552` | — | `logs/k03/main.log:152` |
| 4 | `rkyv_batch` | 123,704.81 | 3 | `timer:40960,22144; eof:36896` | 2.3945 | `logs/k03/main.log:153,155` |
| 4 | `rkyv_row` | 51,661.71 | 8 | `timer:15360,13120,11584,10688,10944,10944,17984; eof:9376` | — | `logs/k03/main.log:154` |
| 5 | `rkyv_row` | 51,803.30 | 8 | `timer:12544,11648,11200,11584,12672,12160,19840; eof:8352` | — | `logs/k03/main.log:157` |
| 5 | `postcard_row` | 48,934.47 | 8 | `timer:12544,11008,11008,11328,11136,11392,10752; eof:20832` | — | `logs/k03/main.log:158` |
| 5 | `rkyv_batch` | 120,997.49 | 3 | `timer:30784,24896; eof:44320` | 2.3357 | `logs/k03/main.log:159,161` |
| 5 | `postcard_batch` | 94,513.76 | 4 | `timer:24448,22080,22080; eof:31392` | 1.9314 | `logs/k03/main.log:160,161` |

### Additional / Odd Runs Reported
- **`logs/k03/run_sh_smoke.log`** (`./k03/run.sh --main-rounds 1 --second-rounds 1`, verifying the Mac script wrapper): Main round 1 gave `rkyv` B/R = `2.1195` (`101,898.51` vs `48,077.27` rows/s, lines 36–37, 40) and `postcard` B/R = `2.0311` (`101,828.18` vs `50,135.01`, lines 38–40). In the 1-round second series, `rkyv` B/R was `1.6522` (`85,845.94` vs `51,957.02`, lines 49–50, 53), while `postcard_batch` hit an outlier stall (`2033.981 ms`, `49,164.66` rows/s vs `postcard_row` `53,836.68`, B/R = `0.9132`, lines 51–53) despite only 5 commits (`4 timer + 1 eof`), indicating a ~1 s disk/scheduler stall during its final `eof` commit.

### Controls & Breakdown Diagnostic (`logs/k03/main.log:14-33`, `logs/k03/doubt_breakdown.log`)
- **Negative / absent-DB control (`control_neg_no_db`, `logs/k03/main.log:15-30`):** Medians without DuckDB were `579,620` rows/s (`rkyv_row`, line 18), `154,307` rows/s (`rkyv_batch`, line 22), `127,669` rows/s (`postcard_row`, line 26), and `137,388` rows/s (`postcard_batch`, line 30). Because `rkyv_batch` without DuckDB (648 ms) was surprisingly close to `rkyv_batch` with DuckDB (491–726 ms), we ran a dedicated decomposition (`logs/k03/doubt_breakdown.log`):
  - **Single-threaded pure stages (`logs/k03/doubt_breakdown.log:14-17`):**
    - `rkyv` encode = `29.338 ms`, validate/access = `5.063 ms`, validate/access + Arrow builders = `13.573 ms` (Arrow building alone = `8.5 ms`, line 14).
    - `postcard` encode = `47.438 ms`, deserialize = `11.530 ms`, deserialize + Arrow builders = `19.135 ms` (line 16).
    - Pure DuckDB `append_record_batch` (2 commits) = `887.445 ms` (`112,682.99` rows/s, line 15) vs pure DuckDB `append_row` (2 commits) = `1,930.350 ms` (`51,804.07` rows/s, line 17).
  - **Multi-threaded `no_db` re-check (`logs/k03/doubt_breakdown.log:18-37`):** Running 4 producer threads + 1 consumer thread on 4 vCPUs with `crossbeam_channel::bounded(16384)` produced wide bimodal swings (`rkyv_row`: `180–706 ms`; `rkyv_batch`: `294–750 ms`; `postcard_row`: `453–839 ms`; `postcard_batch`: `693–1,131 ms`). Thus the anomaly is explained by 5-thread-on-4-vCPU scheduler/channel contention plus cross-thread `glibc` `malloc`/`free` arena lock contention (especially severe for `postcard`, which allocates 4 heap `String`s per row on the consumer thread while 4 producers allocate buffers concurrently).
- **Positive commit-overhead control (`logs/k03/main.log:31-32`):** 5,000 rows in 1 commit took `36.296 ms` (`137,757.65` rows/s, line 31) vs 100 commits of 50 rows taking `785.132 ms` (`6,368.36` rows/s, **21.63× slowdown**, line 32; in smoke log `logs/k03/run_sh_smoke.log:31-32`, **37.24× slowdown**).
- **Positive timer-trigger control (`logs/k03/main.log:33`):** Pacing 4,000 rows over `556.107 ms` triggered `commits=3` with `timer_commits=2` (`triggers=[timer:2000,timer:1600,eof:400]`), confirming the 250 ms timer mechanism.
- **Data integrity:** Unit tests verified `rkyv::access` rejects corrupted UTF-8 bytes and `postcard` round-trips identically; every single benchmark run verified all 100,000 rows, column aggregates, null counts (`score` 10%, `trace_id` 20%), distinct counts (`service`=8, `endpoint`=8, `trace_id`=80,000), `octet_length(payload_tag)`=2,400,000, and exact field-by-field spot rows (`event_id` 1, 50,000, 100,000).

### What Could Still Make This Wrong
- **4-vCPU oversubscription on Linux:** 4 producers + 1 consumer = 5 active threads on 4 vCPUs, creating channel backpressure and `glibc` arena-lock convoys that depress `postcard_batch` and add high variance to `rkyv_batch` (IQR 35.9k rows/s). On an 8+ core Apple Silicon Mac with `libmalloc`, contention should be much lower and the `postcard` batch/row ratio may be closer to `rkyv`'s.
- **Disk/WAL jitter on shared virtualized `overlay` filesystem:** Individual commits occasionally spike (as seen in `logs/k03/run_sh_smoke.log:52` and round-to-round spread of `rkyv_batch` from 491 ms to 966 ms).
- **Encoding strategy:** Both formats used their standard allocating helpers (`rkyv::to_bytes` and `postcard::to_allocvec`) per message; pre-sized buffer pools or reusable `Arena`s would reduce allocator traffic for both formats.

### Choices Left Open by the Card
- Table name chosen as exact 16-character `"events_ingest_01"` (`k03/src/lib.rs:4`), matching the 16-char envelope field.
- Both paths open `BEGIN TRANSACTION` + fresh `Appender` per commit window and call `app.flush()`, `drop(app)`, `COMMIT` identically.
- Second series checks `Instant::now() >= deadline` every 64 received rows in addition to `rx.recv_deadline(deadline)` timeouts, avoiding syscall overhead on every row while keeping timer wake granularity < 1 ms under saturation.
- `payload_tag` represented as `[u8; 24]` (fixed 24 bytes in both `rkyv` and `postcard`) and mapped to Arrow `Binary` / DuckDB `BLOB`.

### Changes After Seeing Data
- Added `--diag-breakdown` to `k03/src/main.rs` (commit `80f065c`) after observing `control_neg_no_db` `rkyv_batch` (`154k` rows/s) running nearly as slowly as `rkyv_batch` with DuckDB (`138k` rows/s); the breakdown isolated pure single-threaded stages from 5-thread-on-4-vCPU contention.

### What Was Not Done
- Did not run on macOS Apple Silicon (coordinator runs `./k03/run.sh` from `MAC.md`).
- Did not test alternative Rust allocators (`mimalloc`/`jemalloc`) or pooled message buffers, as the card tests the standard crates directly.

---

## Card k16: Self-describing rows turned into columns

### Answer
- **Part A (Throughput):** On Linux, the single-threaded self-describing MessagePack-to-Arrow consumer inserting two 50,000-row batches via `INSERT INTO events BY NAME SELECT * FROM arrow(?)` in separate transactions followed by `CHECKPOINT` reached a median of **399,093 rows/s** (IQR `7,952` rows/s, min `385,749`, max `434,060` across 25 runs; mean encoded row size **140.514 bytes**). About 19% of wall time is MessagePack decode + Arrow building (`2.08M` rows/s standalone) and ~81% is DuckDB insertion and checkpointing.
- **Part B (Width scaling):** With late null-filling over 5,001 integer rows, touching the **same 4 columns** keeps intake nearly O(1) (`126.5 → 147.8 ns/row` from `N=10` to `N=10,000`) while deferring O(N) null backfilling to `finish()` (`4.05 → 36,586.78 ns/row`, total `129.3 → 36,736.8 ns/row`, finished memory `507 KB → 407.5 MB`). Spreading 4 columns **pseudo-randomly over all N** pushes null backfilling into intake (`186.8 → 28,992.2 ns/row`) plus remaining tails at finish (`1.27 → 24,016.5 ns/row`, total `188.1 → 53,008.7 ns/row`), and incremental builder growth inflates allocated memory to **1.40–1.64×** logical Arrow bytes (`567.9 MB` allocated vs `406.3 MB` logical at `N=10,000`).
- **Part C (One bad value):** Inserting a batch containing one `SMALLINT`-overflowing value (`100000`) leaves **0 rows** in the table for both **1,000 rows** and **50,000 rows** (and leaves pre-existing committed rows untouched), raising DuckDB's `Conversion Error: Type INT64 with value 100000 can't be cast because the value is out of range for the destination type INT16 when casting from source column val`—even if the enclosing transaction subsequently commits or runs in autocommit mode.

### Part A: Throughput (25 measurements; `logs/k16/main.log`)

Mean encoded MessagePack row size: **`140.514` bytes/row** (`logs/k16/main.log:14,47`).

| Statistic | Value (rows/s) | Log line |
|---|---:|---|
| Median (25 runs) | **399,093.42** | `logs/k16/main.log:47` |
| Q1 – Q3 (IQR) | 395,974.05 – 403,925.78 (**7,951.73**) | `logs/k16/main.log:47` |
| Min – Max | 385,748.84 – 434,059.77 | `logs/k16/main.log:47` |
| Control: decode + Arrow only (5 runs, median) | **2,082,993.28** (min 2,021,785.34, max 2,114,837.81, IQR 66,927.80) | `logs/k16/main.log:21` |
| Smoke verification (`./k16/run.sh --runs-a 1`) | 546,383.18 (`183.022 ms`, 1 run) | `logs/k16/run_sh_smoke.log:22` |

All 25 individual Part A runs (`logs/k16/main.log:22-46`, every run `verified_rows=100000`):

| Run | Elapsed (ms) | Rows/s | Log line | Run | Elapsed (ms) | Rows/s | Log line |
|---:|---:|---:|---|---:|---:|---:|---|
| 1 | 247.570 | 403,925.78 | `logs/k16/main.log:22` | 14 | 249.657 | 400,549.59 | `logs/k16/main.log:35` |
| 2 | 249.857 | 400,229.36 | `logs/k16/main.log:23` | 15 | 245.800 | 406,835.56 | `logs/k16/main.log:36` |
| 3 | 253.995 | 393,708.25 | `logs/k16/main.log:24` | 16 | 254.256 | 393,305.10 | `logs/k16/main.log:37` |
| 4 | 245.797 | 406,839.11 | `logs/k16/main.log:25` | 17 | 259.236 | 385,748.84 | `logs/k16/main.log:38` |
| 5 | 244.238 | 409,437.23 | `logs/k16/main.log:26` | 18 | 252.542 | 395,974.05 | `logs/k16/main.log:39` |
| 6 | 250.568 | 399,093.42 | `logs/k16/main.log:27` | 19 | 254.962 | 392,215.17 | `logs/k16/main.log:40` |
| 7 | 247.712 | 403,695.41 | `logs/k16/main.log:28` | 20 | 254.389 | 393,098.90 | `logs/k16/main.log:41` |
| 8 | 243.195 | 411,192.50 | `logs/k16/main.log:29` | 21 | 250.008 | 399,987.94 | `logs/k16/main.log:42` |
| 9 | 251.665 | 397,353.59 | `logs/k16/main.log:30` | 22 | 243.575 | 410,551.35 | `logs/k16/main.log:43` |
| 10 | 255.104 | 391,996.95 | `logs/k16/main.log:31` | 23 | 251.864 | 397,038.92 | `logs/k16/main.log:44` |
| 11 | 250.657 | 398,951.39 | `logs/k16/main.log:32` | 24 | 251.252 | 398,006.02 | `logs/k16/main.log:45` |
| 12 | 248.201 | 402,898.56 | `logs/k16/main.log:33` | 25 | 230.383 | 434,059.77 | `logs/k16/main.log:46` |
| 13 | 252.045 | 396,753.87 | `logs/k16/main.log:34` | | | | |

### Part B: Width Scaling (5,001 rows, no DuckDB, 5 runs per cell; `logs/k16/main.log`)

Times are ns per tail row (divided by 5,000 rows after Row 0 initializes all `N` columns). Both `RecordBatch::get_array_memory_size()` (`alloc_bytes`) and exact logical data+validity bytes (`logical_bytes`) are reported.

| N | Pattern | Intake med (min–max) ns/row | Finish med (min–max) ns/row | Total med (min–max) ns/row | Alloc bytes | Logical bytes | Log line |
|---:|---|---:|---:|---:|---:|---:|---|
| 4 (ctrl neg) | `all_dense` | 123.38 (121.02–155.19) | 0.38 (0.16–2.28) | 123.54 (121.40–157.46) | 262,528 | 160,032 | `logs/k16/main.log:54` |
| 10 (ctrl pos) | `all_dense` | 305.04 (293.77–399.76) | 1.34 (1.11–1.50) | 306.22 (295.11–401.25) | 656,320 | 400,080 | `logs/k16/main.log:60` |
| 100 (ctrl pos) | `all_dense` | 3,309.47 (3,237.46–3,778.98) | 12.11 (11.45–12.62) | 3,322.10 (3,248.91–3,791.15) | 6,563,200 | 4,000,800 | `logs/k16/main.log:66` |
| 1,000 (ctrl pos) | `all_dense` | 49,844.80 (49,583.79–50,436.00) | 102.45 (76.55–108.30) | 49,953.10 (49,675.82–50,541.79) | 65,632,000 | 40,008,000 | `logs/k16/main.log:72` |
| **10** | **`same4`** | **126.53** (121.31–144.39) | **4.05** (2.11–11.49) | **129.30** (125.37–154.77) | 506,992 | 403,836 | `logs/k16/main.log:78` |
| **10** | **`rand4`** | **186.80** (177.66–197.87) | **1.27** (0.98–1.52) | **188.08** (178.64–199.40) | 666,560 | 406,340 | `logs/k16/main.log:84` |
| **100** | **`same4`** | **136.15** (125.62–149.25) | **73.30** (58.12–115.49) | **222.55** (194.27–241.12) | 4,173,952 | 4,060,896 | `logs/k16/main.log:90` |
| **100** | **`rand4`** | **399.24** (373.78–420.97) | **11.42** (10.81–25.84) | **410.90** (384.92–446.81) | 6,665,600 | 4,063,400 | `logs/k16/main.log:96` |
| **1,000** | **`same4`** | **135.15** (134.53–144.01) | **790.92** (700.35–1,112.94) | **926.07** (834.88–1,249.84) | 40,843,552 | 40,631,496 | `logs/k16/main.log:102` |
| **1,000** | **`rand4`** | **4,261.20** (4,120.72–4,417.02) | **317.18** (310.08–342.68) | **4,584.64** (4,463.39–4,734.19) | 66,682,800 | 40,634,000 | `logs/k16/main.log:108` |
| **10,000** | **`same4`** | **147.80** (144.37–150.12) | **36,586.78** (36,163.22–39,983.31) | **36,736.82** (36,311.02–40,133.42) | 407,539,552 | 406,337,496 | `logs/k16/main.log:114` |
| **10,000** | **`rand4`** | **28,992.19** (28,480.50–37,442.62) | **24,016.53** (23,913.07–26,158.54) | **53,008.72** (52,458.73–63,601.16) | 567,882,696 | 406,340,000 | `logs/k16/main.log:120` |

### Part C: One Bad Value Overflowing `SMALLINT` (`logs/k16/main.log:121-137`)

Exact error string returned in every failing case:
`Conversion Error: Type INT64 with value 100000 can't be cast because the value is out of range for the destination type INT16 when casting from source column val`

| Case | Rows | Bad row index | Mode | Pre-existing rows | Count afterwards | Result | Log line |
|---|---:|---|---|---:|---:|---|---|
| Control neg (`all_valid`) | 1,000 | `None` | `tx_rollback` | 0 | **1,000** | `Ok(1000)` | `logs/k16/main.log:122` |
| Control neg (`all_valid`) | 50,000 | `None` | `tx_rollback` | 0 | **50,000** | `Ok(50000)` | `logs/k16/main.log:123` |
| Control pos (`bad_row0`) | 1,000 | `Some(0)` | `tx_rollback` | 0 | **0** | `Err(Conversion Error...)` | `logs/k16/main.log:124` |
| Control pos (`bad_row0`) | 50,000 | `Some(0)` | `tx_rollback` | 0 | **0** | `Err(Conversion Error...)` | `logs/k16/main.log:125` |
| **Main (3 runs)** | **1,000** | `Some(999)` | `tx_rollback` | 0 | **0** (all 3 runs) | `Err(Conversion Error...)` | `logs/k16/main.log:126,128,130` |
| **Main (3 runs)** | **50,000** | `Some(49999)` | `tx_rollback` | 0 | **0** (all 3 runs) | `Err(Conversion Error...)` | `logs/k16/main.log:127,129,131` |
| Doubt: middle row | 50,000 | `Some(25000)` | `tx_rollback` | 0 | **0** | `Err(Conversion Error...)` | `logs/k16/main.log:132` |
| Doubt: `COMMIT` after err | 1,000 | `Some(999)` | `tx_try_commit` | 0 | **0** (`commit=Ok`) | `Err(Conversion Error...)` | `logs/k16/main.log:133` |
| Doubt: `COMMIT` after err | 50,000 | `Some(49999)` | `tx_try_commit` | 0 | **0** (`commit=Ok`) | `Err(Conversion Error...)` | `logs/k16/main.log:134` |
| Doubt: autocommit | 1,000 | `Some(999)` | `autocommit` | 0 | **0** | `Err(Conversion Error...)` | `logs/k16/main.log:135` |
| Doubt: autocommit | 50,000 | `Some(49999)` | `autocommit` | 0 | **0** | `Err(Conversion Error...)` | `logs/k16/main.log:136` |
| Doubt: pre-existing rows | 50,000 | `Some(49999)` | `tx_rollback` | 10 | **10** | `Err(Conversion Error...)` | `logs/k16/main.log:137` |

### Controls and What They Showed
- **Whole-row validation control (`logs/k16/main.log:15`):** A row with 5 valid keys followed by a type conflict (`status` as string) was rejected with `row_count_after=10` and `all_cols_len_10=true`, proving zero partial mutation of builders.
- **Part A absent-DB control (`logs/k16/main.log:16-21`):** Decode + Arrow batch building alone ran at `2,082,993` rows/s (~48 ms vs ~251 ms full), cleanly separating MessagePack/Arrow work from DuckDB insertion/checkpointing.
- **Part B negative (`N=4 dense`, line 54) and positive (`all_dense` `N=10,100,1000`, lines 60, 66, 72) controls:** Confirmed `0.38 ns/row` finish cost when no nulls are missing, and clear linear-to-superlinear intake scaling (`305 → 3,309 → 49,845 ns/row`) when all `N` columns appear in every row.
- **Part C controls (`logs/k16/main.log:122-125`):** Confirmed valid batches insert exact `1,000` and `50,000` rows, while row-0 overflow triggers the identical conversion error and leaves `0` rows.

### What Could Still Make This Wrong
- **Builder initial capacity (`Int64Builder::new()` defaults to 1,024 elements):** Starting with smaller capacity (e.g., 16) would reduce initial Row-0 memory (`row0_us` was `7–15 ms` for `N=10,000`), though finished capacity for 5,001 rows still reaches `5,001` (`same4`) or `8,192` (`rand4`).
- **Two-pass UTF-8 check on string values:** `DynamicBatchBuilder` validates UTF-8 in Phase 1 and calls safe `std::str::from_utf8` again in Phase 2 to keep zero `unsafe`; for Part A's 5–12 char strings this is tiny (~2 ns/string), as confirmed by the `2.08M` rows/s decode-only rate.
- **Resolved `arrow` patch version:** `duckdb =1.20001.0` resolved `arrow =60.3.0` (semver-compatible patch above the 60.2.0 noted in the card).

### Choices Left Open by the Card
- Part A runs one `CHECKPOINT` after both 50,000-row transactions commit (matching "two batches of 50,000 rows, each inserted ... in its own transaction, then `CHECKPOINT`").
- Part B excludes Row 0 (schema setup with all `N` columns) from the 5,000-row intake timer and logs `row0_us` separately on every line.
- Part C places the bad value (`100000`) at the final row (`999` / `49,999`) so preceding 2,048-row DuckDB `DataChunk`s are processed first, plus checks row 0 and row 25,000.

### Changes After Seeing Data
- None after running `k16`; all Part A, B, C runs and controls matched `PLAN.md`.

### What Was Not Done
- Did not run on macOS Apple Silicon (coordinator runs `./k16/run.sh` from `MAC.md`).

---

## Card k17: Reading single columns out of a packed row

### Answer
- **Part A (Allocations):** Writing 100,000 distinct 10-column mixed rows (mean `220.000` B/row) one field at a time into one reused buffer, opening each, and reading/comparing all columns takes **0 heap allocations and 0 reallocations per row**, versus **4.80 allocs/row and 0 reallocs/row** when first building a pre-sized `Vec<OwnedValue>` with fresh `String`/`Vec<u8>` fields (or **4.80 allocs/row and 2.00 reallocs/row** with `Vec::new()`).
- **Part B (From cache):** Reading an `i64` in the last column from a hot-in-cache opened row is strictly O(1) at **~2.94–2.96 ns/read** across 10, 1,000, and 65,535 columns (interleaved medians); reading and UTF-8-validating a 34-byte string takes **12.12 ns/read**, and a 4 KiB string takes **95.26 ns/read** (scaling linearly with string length to `1,521 ns/read` at 64 KiB, proving the optimiser neither hoisted nor removed reads).
- **Part C (Not from cache):** Walking a 256 MiB pseudo-random cycle of 215-byte rows takes **246.97 ns/read** for open + `i64` (col 0) vs **223.09 ns/read** for the bare 8-byte link (+23.9 ns overhead, since header/tags/offsets/col 0 sit in adjacent cache lines), and **383.13 ns/read** for open + 34-byte hex string (col 7) vs **264.44 ns/read** for the bare 8-byte hex link (+118.7 ns overhead from a second dependent cache-line miss ~180 bytes later plus UTF-8 validation); on a 64-row (13.4 KiB) cache-resident cycle, the same full reads take **8.07 ns** (`i64`) and **30.75 ns** (`str34`).

### Part A: Heap Allocations (100,000 rows, mean `220.000` B/row; `logs/k17/interleaved.log:14-25`)

Counts were identical across all 3 runs in every `k17` log (`logs/k17/main.log:14-25`, `logs/k17/main_warmed.log:14-25`, `logs/k17/interleaved.log:14-25`, `logs/k17/run_sh_smoke.log:14-25`).

| Variant | Rows | Total allocs | Total reallocs | Allocs/row | Reallocs/row | Allocated bytes | Log line |
|---|---:|---:|---:|---:|---:|---:|---|
| Control neg (`empty_loop`) | 100,000 | 0 | 0 | **0.000000** | **0.000000** | 0 | `logs/k17/interleaved.log:15` |
| Control pos (`alloc + realloc`) | 100,000 | 100,000 | 100,000 | **1.000000** | **1.000000** | — | `logs/k17/interleaved.log:16` |
| **Packed reused buffer** (runs 1–3) | 100,000 | **0** | **0** | **0.000000** | **0.000000** | **0** | `logs/k17/interleaved.log:17,20,23` |
| **Owned list (`Vec::with_capacity(10)`)** (runs 1–3) | 100,000 | **480,000** | **0** | **4.800000** | **0.000000** | 41,960,000 | `logs/k17/interleaved.log:18,21,24` |
| **Owned list (`Vec::new()`)** (runs 1–3) | 100,000 | **480,000** | **200,000** | **4.800000** | **2.000000** | 99,560,000 | `logs/k17/interleaved.log:19,22,25` |

### Part B: From Cache (10 interleaved runs after 500 ms CPU warmup; `logs/k17/interleaved.log`)

Row byte sizes: `c10=146`, `c1000=13016`, `c65535=851971`, `str34=176`, `str4k=4238`, `str64k=65678` (`logs/k17/interleaved.log:28`).

| Case | Iters/run | Min (ns/read) | Median (ns/read) | Max (ns/read) | Log line (primary interleaved) | Pre-warmup (`main.log`) med | `run.sh` smoke med |
|---|---:|---:|---:|---:|---|---:|---:|
| Control neg (`noop` harness) | 5,000,000 | 0.7680 | **0.8503** | 1.0011 | `logs/k17/interleaved.log:99` | 0.7196 (`main.log:38`) | 0.9324 (`run_sh_smoke.log:99`) |
| **`i64` last col (10 cols)** | 5,000,000 | 2.7706 | **2.9569** | 4.2177 | `logs/k17/interleaved.log:100` | 3.4527 (`main.log:49`) | 3.3410 (`run_sh_smoke.log:100`) |
| **`i64` last col (1,000 cols)** | 5,000,000 | 2.7287 | **2.9429** | 3.3525 | `logs/k17/interleaved.log:101` | 3.3575 (`main.log:60`) | 3.3675 (`run_sh_smoke.log:101`) |
| **`i64` last col (65,535 cols)** | 5,000,000 | 2.7676 | **2.9410** | 3.3545 | `logs/k17/interleaved.log:102` | 3.3405 (`main.log:71`) | 3.4462 (`run_sh_smoke.log:102`) |
| **`str` 34 B** | 5,000,000 | 11.5382 | **12.1223** | 13.1182 | `logs/k17/interleaved.log:103` | 13.2369 (`main.log:82`) | 13.6673 (`run_sh_smoke.log:103`) |
| **`str` 4 KiB** | 500,000 | 87.9185 | **95.2600** | 108.6499 | `logs/k17/interleaved.log:104` | 86.9353 (`main.log:93`) | 108.3225 (`run_sh_smoke.log:104`) |
| Control pos (`str` 64 KiB) | 50,000 | 1,425.6572 | **1,521.1194** | 1,796.7057 | `logs/k17/interleaved.log:105` | 1,357.7509 (`main.log:104`) | 1,733.2996 (`run_sh_smoke.log:105`) |

All other `k17` runs also recorded in full:
- `logs/k17/main.log` (initial non-interleaved run without warmup; showed a ~1.3× P-state clock ramp at `str_4kib` runs 1–5: `112.28 → 109.90 → 109.69 → 95.54 → 85.89 ns`, lines 83–87).
- `logs/k17/main_warmed.log` (non-interleaved run with 500 ms warmup; still showed mid-run P-state shift between blocks: `i64_col10` `3.45 ns` line 50 vs `i64_col65535` `2.76 ns` line 72, motivating interleaving).

### Part C: Not From Cache (256 MiB = 1,248,537 × 215 B rows; 6 passes × 200,000 reads; `logs/k17/interleaved.log`)

| Walk | Working set | Min (ns/read) | Median (ns/read) | Max (ns/read) | Log line (interleaved) | `main.log` med | `run_sh_smoke.log` med |
|---|---|---:|---:|---:|---|---:|---:|
| **`full_i64` (open + col 0)** | 256 MiB | 243.6784 | **246.9692** | 253.6878 | `logs/k17/interleaved.log:116` | 249.7095 (`main.log:115`) | 267.8313 (`run_sh_smoke.log:116`) |
| **`full_str34` (open + col 7 + hex8)** | 256 MiB | 380.4461 | **383.1310** | 384.2662 | `logs/k17/interleaved.log:123` | 385.9283 (`main.log:122`) | 416.8815 (`run_sh_smoke.log:123`) |
| **`bare_i64` (8 B link only)** | 256 MiB | 221.5596 | **223.0927** | 238.8138 | `logs/k17/interleaved.log:130` | 237.6488 (`main.log:129`) | 246.4684 (`run_sh_smoke.log:130`) |
| **`bare_str34` (8 B hex only)** | 256 MiB | 245.1766 | **264.4353** | 309.7758 | `logs/k17/interleaved.log:137` | 258.4793 (`main.log:136`) | 259.2075 (`run_sh_smoke.log:137`) |
| Control pos (`seq_full_i64`) | 256 MiB | 31.3595 | **32.2606** | 33.1495 | `logs/k17/interleaved.log:144` | 31.8209 (`main.log:143`) | 32.2812 (`run_sh_smoke.log:144`) |
| **Cached `full_i64`** | 13.4 KiB (64 rows) | 7.9749 | **8.0714** | 8.1614 | `logs/k17/interleaved.log:152` | 8.0140 (`main.log:151`) | 8.0193 (`run_sh_smoke.log:152`) |
| **Cached `full_str34`** | 13.4 KiB (64 rows) | 30.4539 | **30.7499** | 31.0018 | `logs/k17/interleaved.log:159` | 30.6918 (`main.log:158`) | 30.5356 (`run_sh_smoke.log:159`) |
| Cached `bare_i64` (ref) | 13.4 KiB (64 rows) | 6.6397 | **6.7621** | 6.8370 | `logs/k17/interleaved.log:166` | 6.7011 (`main.log:165`) | 6.7390 (`run_sh_smoke.log:166`) |
| Cached `bare_str34` (ref) | 13.4 KiB (64 rows) | 8.4673 | **8.6228** | 8.6669 | `logs/k17/interleaved.log:173` | 8.6614 (`main.log:172`) | 8.7084 (`run_sh_smoke.log:173`) |

Supplementary Linux L3-vs-DRAM doubt check (`logs/k17/doubt_dram.log`, testing larger working sets because this Xeon reports a 260 MiB L3):

| Working set | `bare_i64` med | `full_i64` med | `bare_str34` med | `full_str34` med | Log lines |
|---|---:|---:|---:|---:|---|
| 256 MiB (`interleaved.log`) | 223.09 | 246.97 (+23.9) | 264.44 | 383.13 (+118.7) | `logs/k17/interleaved.log:116,123,130,137` |
| 512 MiB (`doubt_dram.log`) | 275.75 | 284.56 (+8.8) | 291.03 | 415.88 (+124.8) | `logs/k17/doubt_dram.log:21,28,35,42` |
| 1,024 MiB (`doubt_dram.log`) | 295.03 | 335.80 (+40.8) | 334.51 | 492.75 (+158.2) | `logs/k17/doubt_dram.log:50,57,64,71` |

### Controls and Proof Against Optimiser Removal / Hoisting
- **Part A allocator controls (`logs/k17/interleaved.log:15-16`):** Empty loop recorded `0` allocs / `0` reallocs; deliberate 1-alloc + 1-realloc loop recorded exact `1.000000` alloc/iter and `1.000000` realloc/iter.
- **Part B optimiser controls:**
  - `str_64kib` (`1,521.12 ns/read`, `logs/k17/interleaved.log:105`) is **15.97×** `str_4kib` (`95.26 ns/read`, line 104) for 16× the bytes, which is impossible if UTF-8 validation were hoisted out of the loop.
  - 2× iteration-count linearity check (`logs/k17/interleaved.log:106-107`): `i64` ratio = `1.9995`, `str34` ratio = `1.9769`.
  - Release disassembly (`logs/k17/doubt_disasm.log:112,213`) shows `call <k17::RowRef>::read_col` executed inside the loop body on every iteration of both `bench_b_read_i64` and `bench_b_read_str`, with `RowRef` and `col` reloaded through the `black_box` stack barrier every iteration.
  - `noop` loop floor (`0.85 ns/read`, line 99) confirms the read times (`2.94–95.26 ns`) are genuine `read_col` work, not harness noise.
- **Part C memory-hierarchy controls:**
  - Sequential walk over the exact same 256 MiB rows (`control_c_pos_256m_seq_full_i64`, `logs/k17/interleaved.log:144`) ran at **32.26 ns/read** (7.7× faster than random pointer-chasing `246.97 ns/read`), proving the Hamiltonian cycle defeated hardware prefetching and out-of-order overlap.
  - Cache-resident 64-row (13.4 KiB) cycle ran at `8.07 ns/read` (`i64`, line 152) and `30.75 ns/read` (`str34`, line 159), 30× and 12.5× faster than 256 MiB.
  - Every pass verified `end_idx` against an independently walked reference cycle.

### What Could Still Make This Wrong
- **VM frequency scaling & hypervisor TLB/EPT cost:** On this KVM Xeon VM, CPU P-state shifts move microbenchmarks by ~20–30% across invocations (compare `interleaved.log` `i64_col10 = 2.96 ns` vs `run_sh_smoke.log` `3.34 ns`), and 4 KiB pages on KVM incur nested EPT page-table walks on every random hop (explaining why even 256 MiB bare pointer-chasing is ~223–238 ns despite a 260 MiB host L3). Bare-metal Apple Silicon will show different absolute latencies (and no EPT overhead).
- **Part B `black_box(row)` by value:** Passing 48-byte `RowRef` through `black_box` adds ~0.85 ns of stack-copy harness overhead (measured directly by `control_b_neg_noop`) and prevents `read_col` from inlining across the barrier; inlined callers could save ~0.8–1.5 ns on `i64` reads.

### Choices Left Open by the Card
- Magic constant `0x4B37`, `flags = 0`, 0-byte metadata in Parts A/B/C (metadata parsing and validation are verified in unit tests in `k17/src/lib.rs`).
- Part A 10-column schema chosen to match ~220 B mean packed size (`220.000` B exact: 2 `i64`, 1 `f64`, 1 nullable `f64` [10% null], 1 `timestamp`, 1 `bool`, 3 strings [16 B, 28 B, 32 B with 20% null], 1 `bytes` [30 B]). Both `Vec::with_capacity(10)` (0 reallocs) and `Vec::new()` (2 reallocs/row) owned-list baselines were measured.
- Part C uses fixed 215-byte 8-column rows (every row containing distinct data) so the bare-8-byte walk loads only the 8 link bytes without an auxiliary row-offset table (which would add a second pointer-chase miss). 6 passes × 200,000 = 1,200,000 < 1,248,537 rows, so no row repeats across the 6 passes.
- `#![forbid(unsafe_code)]` is enforced on the entire packed-row library crate (`k17/src/lib.rs`); only the benchmark harness's `#[global_allocator]` counter in `k17/src/main.rs` uses the required `unsafe impl GlobalAlloc`.

### Changes After Seeing Data
1. **Added 500 ms CPU warmup before Part B** (commit `04dc582`) after observing a ~1.3× P-state clock step mid-way through `str_4kib` in `logs/k17/main.log:83-87`.
2. **Interleaved Part B cases round-by-round** (commit `481c287`) after `logs/k17/main_warmed.log:50-72` showed P-state shifts still occurred between consecutive 10-run blocks, which artificially made `col65535` appear faster than `col10`; interleaving eliminated the block artifact (`2.9569`, `2.9429`, `2.9410 ns`).
3. **Ran 512 MiB and 1,024 MiB working-set doubt check** (`logs/k17/doubt_dram.log`) because `lscpu` reported a 260 MiB L3 cache on this Xeon host.

### What Was Not Done
- Did not run on macOS Apple Silicon (coordinator runs `./k17/run.sh` from `MAC.md`).
- Did not test huge-pages (`2 MiB` / `MAP_HUGETLB`) to separate TLB walk time from DRAM latency in Part C.
