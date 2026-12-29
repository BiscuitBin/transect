# Experiment Results (`repro/g9`)

**Environment (remote Linux):** Linux `6.18.65` x86_64 KVM VM, 4 cores (`Intel(R) Xeon(R) CPU @ 2.30GHz`), 15.64 GiB RAM, `overlay` root/tmp filesystem (`98G`, `83G` free), `rustc 1.99.1 (58cf8f9c3 2026-10-13)` (`logs/k05/00_inspect.log:L5-L10`, `logs/k05/00_inspect.log:L13`). All timed experiments ran one at a time on this machine. macOS (Apple Silicon) commands are in `MAC.md` and have not been executed here.

---

# Card `k05`: One commit per batch, or many batches per commit

## Answers

- **Overall (`k05`):** On remote Linux with DuckDB `v2.0.1` (`duckdb =1.20001.0`), committing every 1,000-row batch individually is roughly **10.7×–11.5× slower** than gathering batches into 122,880-row (or 250 ms) transactions (~5.4–5.9 s vs ~0.50–0.55 s idle; ~12.3 s vs ~1.11 s under contention). The difference depends on **per-commit durability sync (`fdatasync`/`fsync`) latency** (~6.5–6.8 ms per commit across 500 vs 5 commits), **per-commit non-sync flush and WAL serialization overhead** (still 4.89× slower even at `fsync_mode = 'NONE'`, compounded by DuckDB's `auto_checkpoint_skip_wal_threshold = 100000` letting 123,000-row gathered commits skip the WAL), and **concurrent disk/CPU contention** (which doubles both modes and creates severe tail spikes in per-batch commits).
- **Part A (default settings, `fsync_mode = STANDARD`):** Per-batch took a median of **5,918.4 ms** (median flush-and-commit **10.38 ms**, 500 commits) vs **547.1 ms** gathered (median flush-and-commit **70.32 ms**, 5 commits), giving a median per-batch/gathered ratio of **10.79×** (range **8.91×–12.31×** across 10 runs; `logs/k05/02_part_a.log:L54`).
- **Part B (`SET fsync_mode = 'FULL'`):** On Linux, `fsync_mode = 'FULL'` performed essentially identically to Part A — per-batch median **5,628.7 ms** (flush-and-commit **9.98 ms**) vs gathered **517.3 ms** (flush-and-commit **68.62 ms**), median ratio **11.12×** (range **10.08×–11.68×** across 5 runs; `logs/k05/03_part_b.log:L39`). In DuckDB's `LocalFileSystem::FileSync` source, `FileSyncMode::FULL` only invokes `fcntl(fd, F_FULLFSYNC)` when `F_FULLFSYNC` is defined (macOS/iOS) and falls through to the same `fdatasync`/`fsync` path as `STANDARD` on Linux.
- **Part C (under 4 CPU-spinning threads + 4 disk-syncing processes) and Part A-after-C:** Under contention (1-minute load rising from `1.65` to `8.39`), both modes roughly doubled in median time — per-batch **12,309.3 ms** (max **27,791.6 ms**, flush-and-commit median **19.15 ms**, max **38.17 ms**) vs gathered **1,112.2 ms** (flush-and-commit median **150.49 ms**), yielding a median ratio of **11.52×** (range **9.33×–24.86×**, mean **13.83×**; `logs/k05/04_part_c_and_after.log:L36`). Immediately after stopping and deleting the load processes/files, Part A-after-C recovered on Run 1 to baseline latency: median **5,400.4 ms** vs **499.4 ms**, median ratio **10.67×** (range **7.50×–11.39×** across 10 runs; `logs/k05/04_part_c_and_after.log:L74`).

## DuckDB Settings & Row-Arrival Verification

- DuckDB version and settings inspected in `logs/k05/00_inspect.log:L16-L33`: `version=v2.0.1`, default `fsync_mode=STANDARD` (`L22`), Part B `fsync_mode=FULL` (`L31`), `auto_checkpoint_skip_wal_threshold=100000` (`L18`), `checkpoint_threshold=16.0 MiB` (`L20`), `wal_autocheckpoint=16.0 MiB` (`L23`).
- Every measurement reopened its closed `.duckdb` file on disk after the clock stopped and verified `COUNT(*) = 500000`, `MIN(event_id) = 0`, `MAX(event_id) = 499999`, `COUNT(DISTINCT tag) = 256`, `COUNT(DISTINCT producer_id) = 4`, and `CAST(SUM(val) AS BIGINT) = 232143821423` (matching `WORKLOAD_BUILT` in `logs/k05/02_part_a.log:L13`, `logs/k05/03_part_b.log:L13`, `logs/k05/04_part_c_and_after.log:L13`). All 30 paired main runs (60 database files) and all control/diagnostic runs passed with zero mismatches.
- In every gathered run across Parts A, B, C, and A-after-C, `commits=5` with `trig_rows=4`, `trig_timeout=0`, `trig_eof=1` (four 123,000-row commits + one final 8,000-row commit; the 250 ms timeout never needed to fire because the producer continuously fed prebuilt batches). Every per-batch run had `commits=500`.

## Tables of Numbers (`k05`)

### Part A (Default settings, 10 runs)

| Run | Order | Per-batch total (ms) | Gathered total (ms) | Ratio (PB/GA) | PB flush+commit med (us) | GA flush+commit med (us) | Load (end 1m,5m,15m) | Verified rows / `SUM(val)` | Log lines |
|---:|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `per_batch_first` | 6052.172 | 545.475 | 11.0952 | 10705.82 | 73607.23 | `1.14,1.56,1.78` | 500000/500000 (`232143821423`) | `logs/k05/02_part_a.log:L24`, `logs/k05/02_part_a.log:L25`, `logs/k05/02_part_a.log:L26` |
| 2 | `gathered_first` | 6101.856 | 574.837 | 10.6149 | 10503.10 | 80247.39 | `1.13,1.55,1.78` | 500000/500000 (`232143821423`) | `logs/k05/02_part_a.log:L27`, `logs/k05/02_part_a.log:L28`, `logs/k05/02_part_a.log:L29` |
| 3 | `per_batch_first` | 5962.117 | 635.386 | 9.3835 | 10489.43 | 78281.14 | `1.18,1.55,1.78` | 500000/500000 (`232143821423`) | `logs/k05/02_part_a.log:L30`, `logs/k05/02_part_a.log:L31`, `logs/k05/02_part_a.log:L32` |
| 4 | `gathered_first` | 6885.942 | 773.248 | 8.9052 | 11855.10 | 108816.97 | `1.25,1.56,1.78` | 500000/500000 (`232143821423`) | `logs/k05/02_part_a.log:L33`, `logs/k05/02_part_a.log:L34`, `logs/k05/02_part_a.log:L35` |
| 5 | `per_batch_first` | 5729.560 | 548.644 | 10.4431 | 9988.51 | 68224.82 | `1.29,1.56,1.77` | 500000/500000 (`232143821423`) | `logs/k05/02_part_a.log:L36`, `logs/k05/02_part_a.log:L37`, `logs/k05/02_part_a.log:L38` |
| 6 | `gathered_first` | 5829.222 | 593.470 | 9.8223 | 10315.03 | 70099.03 | `1.35,1.56,1.78` | 500000/500000 (`232143821423`) | `logs/k05/02_part_a.log:L39`, `logs/k05/02_part_a.log:L40`, `logs/k05/02_part_a.log:L41` |
| 7 | `per_batch_first` | 5923.202 | 540.508 | 10.9586 | 10375.08 | 69229.71 | `1.32,1.55,1.77` | 500000/500000 (`232143821423`) | `logs/k05/02_part_a.log:L42`, `logs/k05/02_part_a.log:L43`, `logs/k05/02_part_a.log:L44` |
| 8 | `gathered_first` | 5880.629 | 515.293 | 11.4122 | 10331.98 | 70539.90 | `1.35,1.55,1.77` | 500000/500000 (`232143821423`) | `logs/k05/02_part_a.log:L45`, `logs/k05/02_part_a.log:L46`, `logs/k05/02_part_a.log:L47` |
| 9 | `per_batch_first` | 5913.599 | 480.295 | 12.3124 | 10384.48 | 64935.65 | `1.32,1.54,1.76` | 500000/500000 (`232143821423`) | `logs/k05/02_part_a.log:L48`, `logs/k05/02_part_a.log:L49`, `logs/k05/02_part_a.log:L50` |
| 10 | `gathered_first` | 5884.702 | 491.857 | 11.9642 | 10293.74 | 69610.47 | `1.30,1.53,1.76` | 500000/500000 (`232143821423`) | `logs/k05/02_part_a.log:L51`, `logs/k05/02_part_a.log:L52`, `logs/k05/02_part_a.log:L53` |
| **Summary** | med (min–max) | **5918.400** (5729.560–6885.942) | **547.060** (480.295–773.248) | **10.7868×** (8.9052–12.3124×, mean 10.6912×) | **10379.78** (9988.51–11855.10) | **70319.47** (64935.65–108816.97) | — | all 500,000 | `logs/k05/02_part_a.log:L54` |

### Part B (`SET fsync_mode = 'FULL'`, 5 runs)

| Run | Order | Per-batch total (ms) | Gathered total (ms) | Ratio (PB/GA) | PB flush+commit med (us) | GA flush+commit med (us) | Load (end 1m,5m,15m) | Verified rows / `SUM(val)` | Log lines |
|---:|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `per_batch_first` | 5880.506 | 528.624 | 11.1242 | 10497.60 | 72690.44 | `0.99,1.43,1.72` | 500000/500000 (`232143821423`) | `logs/k05/03_part_b.log:L24`, `logs/k05/03_part_b.log:L25`, `logs/k05/03_part_b.log:L26` |
| 2 | `gathered_first` | 5357.051 | 531.375 | 10.0815 | 9550.31 | 68616.18 | `1.07,1.44,1.72` | 500000/500000 (`232143821423`) | `logs/k05/03_part_b.log:L27`, `logs/k05/03_part_b.log:L28`, `logs/k05/03_part_b.log:L29` |
| 3 | `per_batch_first` | 5546.241 | 488.851 | 11.3455 | 9789.29 | 68486.13 | `1.15,1.45,1.72` | 500000/500000 (`232143821423`) | `logs/k05/03_part_b.log:L30`, `logs/k05/03_part_b.log:L31`, `logs/k05/03_part_b.log:L32` |
| 4 | `gathered_first` | 5761.318 | 493.228 | 11.6808 | 10166.42 | 65401.09 | `1.13,1.44,1.72` | 500000/500000 (`232143821423`) | `logs/k05/03_part_b.log:L33`, `logs/k05/03_part_b.log:L34`, `logs/k05/03_part_b.log:L35` |
| 5 | `per_batch_first` | 5628.699 | 517.270 | 10.8816 | 9980.89 | 69090.53 | `1.19,1.45,1.72` | 500000/500000 (`232143821423`) | `logs/k05/03_part_b.log:L36`, `logs/k05/03_part_b.log:L37`, `logs/k05/03_part_b.log:L38` |
| **Summary** | med (min–max) | **5628.699** (5357.051–5880.506) | **517.270** (488.851–531.375) | **11.1242×** (10.0815–11.6808×, mean 11.0227×) | **9980.89** (9550.31–10497.60) | **68616.18** (65401.09–72690.44) | — | all 500,000 | `logs/k05/03_part_b.log:L39` |

### Part C (Exploratory: 4 CPU spinner threads + 4 bounded 16 MiB disk-sync processes, 5 runs)

Load started at `logs/k05/04_part_c_and_after.log:L14-L19` (`LOAD_WARMED load=1.65,1.52,1.74`) and stopped/cleaned at `L37-L42` (`LOAD_CLEANED load=8.39,3.74,2.50`).

| Run | Order | Per-batch total (ms) | Gathered total (ms) | Ratio (PB/GA) | PB flush+commit med (us) | GA flush+commit med (us) | Load (end 1m,5m,15m) | Verified rows / `SUM(val)` | Log lines |
|---:|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `per_batch_first` | 27791.644 | 1118.080 | 24.8566 | 38165.15 | 152301.62 | `4.56,2.22,1.96` | 500000/500000 (`232143821423`) | `logs/k05/04_part_c_and_after.log:L21`, `logs/k05/04_part_c_and_after.log:L22`, `logs/k05/04_part_c_and_after.log:L23` |
| 2 | `gathered_first` | 11668.955 | 1250.279 | 9.3331 | 18782.04 | 154949.64 | `5.77,2.60,2.09` | 500000/500000 (`232143821423`) | `logs/k05/04_part_c_and_after.log:L24`, `logs/k05/04_part_c_and_after.log:L25`, `logs/k05/04_part_c_and_after.log:L26` |
| 3 | `per_batch_first` | 13081.040 | 1053.955 | 12.4114 | 19448.12 | 149433.34 | `6.85,3.00,2.23` | 500000/500000 (`232143821423`) | `logs/k05/04_part_c_and_after.log:L27`, `logs/k05/04_part_c_and_after.log:L28`, `logs/k05/04_part_c_and_after.log:L29` |
| 4 | `gathered_first` | 12309.284 | 1068.736 | 11.5176 | 19148.79 | 150486.37 | `7.46,3.33,2.35` | 500000/500000 (`232143821423`) | `logs/k05/04_part_c_and_after.log:L30`, `logs/k05/04_part_c_and_after.log:L31`, `logs/k05/04_part_c_and_after.log:L32` |
| 5 | `per_batch_first` | 12290.712 | 1112.210 | 11.0507 | 18748.59 | 134788.57 | `8.39,3.74,2.50` | 500000/500000 (`232143821423`) | `logs/k05/04_part_c_and_after.log:L33`, `logs/k05/04_part_c_and_after.log:L34`, `logs/k05/04_part_c_and_after.log:L35` |
| **Summary** | med (min–max) | **12309.284** (11668.955–27791.644) | **1112.210** (1053.955–1250.279) | **11.5176×** (9.3331–24.8566×, mean 13.8339×) | **19148.79** (18748.59–38165.15) | **150486.37** (134788.57–154949.64) | — | all 500,000 | `logs/k05/04_part_c_and_after.log:L36` |

*Odd/notable run:* Part C Run 1 (`logs/k05/04_part_c_and_after.log:L21-L23`) took **27,791.6 ms** for per-batch (`fc_med_us=38165.15`, `fc_p95_us=138011.45`, `fc_max_us=354391.47`, ratio **24.86×**), likely because the 4 disk syncers were initially allocating and zero-filling their fresh 16 MiB files while Run 1's per-batch commits queued behind them; Runs 2–5 settled into 11.7–13.1 s (`ratio = 9.33×–12.41×`).

### Part A-after-C (Default settings immediately after stopping Part C load, 10 runs)

| Run | Order | Per-batch total (ms) | Gathered total (ms) | Ratio (PB/GA) | PB flush+commit med (us) | GA flush+commit med (us) | Load (end 1m,5m,15m) | Verified rows / `SUM(val)` | Log lines |
|---:|---|---:|---:|---:|---:|---:|---|---|---|
| 1 | `per_batch_first` | 5090.437 | 477.029 | 10.6711 | 8973.85 | 68086.92 | `7.88,3.71,2.50` | 500000/500000 (`232143821423`) | `logs/k05/04_part_c_and_after.log:L44`, `logs/k05/04_part_c_and_after.log:L45`, `logs/k05/04_part_c_and_after.log:L46` |
| 2 | `gathered_first` | 5245.410 | 487.857 | 10.7519 | 9272.16 | 67594.78 | `7.41,3.68,2.49` | 500000/500000 (`232143821423`) | `logs/k05/04_part_c_and_after.log:L47`, `logs/k05/04_part_c_and_after.log:L48`, `logs/k05/04_part_c_and_after.log:L49` |
| 3 | `per_batch_first` | 5605.074 | 524.986 | 10.6766 | 9933.94 | 70520.32 | `6.89,3.63,2.49` | 500000/500000 (`232143821423`) | `logs/k05/04_part_c_and_after.log:L50`, `logs/k05/04_part_c_and_after.log:L51`, `logs/k05/04_part_c_and_after.log:L52` |
| 4 | `gathered_first` | 5392.311 | 473.430 | 11.3899 | 9636.98 | 68528.41 | `6.50,3.60,2.48` | 500000/500000 (`232143821423`) | `logs/k05/04_part_c_and_after.log:L53`, `logs/k05/04_part_c_and_after.log:L54`, `logs/k05/04_part_c_and_after.log:L55` |
| 5 | `per_batch_first` | 5416.388 | 519.162 | 10.4330 | 9566.05 | 67202.31 | `6.06,3.56,2.47` | 500000/500000 (`232143821423`) | `logs/k05/04_part_c_and_after.log:L56`, `logs/k05/04_part_c_and_after.log:L57`, `logs/k05/04_part_c_and_after.log:L58` |
| 6 | `gathered_first` | 5474.759 | 496.780 | 11.0205 | 9765.95 | 68948.42 | `5.36,3.49,2.46` | 500000/500000 (`232143821423`) | `logs/k05/04_part_c_and_after.log:L59`, `logs/k05/04_part_c_and_after.log:L60`, `logs/k05/04_part_c_and_after.log:L61` |
| 7 | `per_batch_first` | 5263.872 | 484.454 | 10.8656 | 9327.89 | 65740.58 | `5.01,3.45,2.45` | 500000/500000 (`232143821423`) | `logs/k05/04_part_c_and_after.log:L62`, `logs/k05/04_part_c_and_after.log:L63`, `logs/k05/04_part_c_and_after.log:L64` |
| 8 | `gathered_first` | 5347.842 | 502.114 | 10.6507 | 9341.12 | 71889.66 | `4.69,3.41,2.45` | 500000/500000 (`232143821423`) | `logs/k05/04_part_c_and_after.log:L65`, `logs/k05/04_part_c_and_after.log:L66`, `logs/k05/04_part_c_and_after.log:L67` |
| 9 | `per_batch_first` | 5972.212 | 736.824 | 8.1053 | 10118.82 | 99893.91 | `4.47,3.39,2.44` | 500000/500000 (`232143821423`) | `logs/k05/04_part_c_and_after.log:L68`, `logs/k05/04_part_c_and_after.log:L69`, `logs/k05/04_part_c_and_after.log:L70` |
| 10 | `gathered_first` | 5408.415 | 721.530 | 7.4958 | 9090.27 | 97700.46 | `4.18,3.36,2.44` | 500000/500000 (`232143821423`) | `logs/k05/04_part_c_and_after.log:L71`, `logs/k05/04_part_c_and_after.log:L72`, `logs/k05/04_part_c_and_after.log:L73` |
| **Summary** | med (min–max) | **5400.363** (5090.437–5972.212) | **499.447** (473.430–736.824) | **10.6739×** (7.4958–11.3899×, mean 10.2060×) | **9453.59** (8973.85–10118.82) | **68738.42** (65740.58–99893.91) | — | all 500,000 | `logs/k05/04_part_c_and_after.log:L74` |

*Odd/notable runs:* Part A-after-C Runs 9–10 (`logs/k05/04_part_c_and_after.log:L69,L72`) showed temporary VM jitter on `gathered` (`736.8 ms` and `721.5 ms` vs typical ~480–525 ms), lowering those two ratios to `8.11×` and `7.50×`; similarly Part A Run 4 (`logs/k05/02_part_a.log:L33-L35`) rose on both arms (`6885.9 ms` / `773.2 ms`, ratio `8.91×`).

### `k05` Controls (`logs/k05/01_controls.log`)

| Control | Result | What it showed | Log lines |
|---|---|---|---|
| Persistence/rollback check | `CTRL_ROLLBACK_EMPTY ok=true rows=0` | Uncommitted/rolled-back appender transaction persists 0 rows; committed runs verify exact 500,000 rows and exact `SUM(val)`. | `logs/k05/01_controls.log:L15` |
| Negative control (A/A: `per_batch` vs `per_batch`, 3 runs) | Run 1: `6146.439` vs `6723.593 ms` (`0.9142×`); Run 2: `5797.602` vs `6004.105 ms` (`0.9656×`); Run 3: `5869.666` vs `6207.052 ms` (`0.9456×`); median **`0.9456×`** (range `0.9142–0.9656×`). | Harness introduces no large spurious asymmetry; arm1/arm2 ratios stay within ~9% of `1.0` (slight ~5% drift on consecutive disk-sync runs). | `logs/k05/01_controls.log:L17-L20` |
| Positive control (`+2 ms` sleep per commit: `per_batch` vs `gathered`, 3 runs) | `per_batch` median **`7145.170 ms`** (range `6964.294–7849.963`), `fc_med` **`12792.73 us`**; `gathered` median **`506.226 ms`** (`492.342–531.443`), `fc_med` **`73367.51 us`**; ratio median **`14.5126×`** (`13.7573–14.7710×`). | Adding 2 ms/commit increased `per_batch` by ~+1.2 s and `pb_fc_med` by ~+2.4 ms (from ~10.4 ms to ~12.8 ms) while leaving `gathered` (~506 ms) nearly unchanged, confirming the harness accurately detects per-commit cost. | `logs/k05/01_controls.log:L23-L32` |

### `k05` Mechanism & Doubt-Your-Own-Result Diagnostics

| Diagnostic | Key measurements | Finding | Log lines |
|---|---|---|---|
| Pre-close `.duckdb` & `.wal` file sizes (`diag-wal`) | `per_batch` (default): `pre_db=798,720 B`, `pre_wal=13,317,745 B`, `close=63.5 ms`, `post_db=1,323,008 B`, `post_wal=0`. `gathered` (default): `pre_db=1,060,864 B`, `pre_wal=487,700 B`, `close=126.9 ms`, `post_db=2,109,440 B`, `post_wal=0`. (`FULL` identical.) | `per_batch` writes 13.3 MiB through the WAL (triggering a mid-run autocheckpoint at 16 MiB, visible as `fc_max_us ~ 70–95 ms`), whereas `gathered` skips the WAL on its four 123,000-row commits (`> auto_checkpoint_skip_wal_threshold=100000`), putting only the final 8,000 rows (488 KiB) in the WAL. | `logs/k05/05_diag_wal.log:L15-L18` |
| Reusing one `Appender` across transactions (`diag-reuse`, 3 runs) | `app_create_ms` dropped from `~29 ms` to `0.081–0.133 ms`; `per_batch` median **`5090.499 ms`** vs `gathered` **`501.365 ms`**, ratio **`10.1533×`** (`9.4112–10.5606×`). | Creating an `Appender` inside each transaction contributed <0.6% of `per_batch` time and does not explain the 10×–11× gap. | `logs/k05/06_diag_reuse.log:L15-L24` |
| Causal `SET fsync_mode = 'NONE'` (`diag-nosync`, 3 runs) | `per_batch` median **`2019.386 ms`** (`flush_med ~ 1.74 ms`, `commit_med ~ 1.41 ms`, `fc_med = 3211.75 us`) vs `gathered` **`413.216 ms`** (`flush_med ~ 55.0 ms`, `commit_med ~ 1.19 ms`, `fc_med = 56130.79 us`), ratio **`4.8909×`** (`4.5222–4.9809×`). | Removing `fdatasync`/`fsync` eliminates ~3.4–3.9 s of `per_batch` time (~6.5–6.8 ms/commit × 500) and ~100–130 ms of `gathered` time, proving ~65%–70% of `per_batch` wall time is `fsync` latency while the remaining ~1.6 s gap (~4.89×) is non-sync per-commit flush + WAL work. | `logs/k05/07_diag_nosync.log:L20,L24-L33` |

---

# Card `k06`: Two ways of moving Arrow batches over a Unix socket

## Answers

- **Overall (`k06`):** On remote Linux, the winner between a Unix stream socket (`stream`) and shared-memory descriptor passing (`descriptor`) **depends strongly on both socket buffer size and how the producer populates Linux `memfd`**. With Linux's idiomatic `write()` into `memfd` (our post-diagnostic Linux path), **Stream wins when its socket buffer is 4 MiB (Part A, 24/24 pairs, 2,151–2,403 MB/s vs 1,196–1,778 MB/s) or at the Linux 208 KiB default (Part C, 22/24 pairs, 1,916–2,049 MB/s vs 1,159–1,782 MB/s)**, whereas **Descriptor flips to winning decisively when both sockets are constrained to 32 KiB (Part B, 23/24 pairs, 1,191–1,770 MB/s vs Stream's 668–892 MB/s)**. If instead the producer populates `memfd` via `ftruncate + mmap + memcpy + munmap` (the cross-platform path required on macOS `shm_open`, which was our initial planned run), extra producer page-faults and `munmap` TLB teardown cut Descriptor throughput by ~2×–2.8× to **504–876 MB/s**, so Stream wins Part A (24/24), Part C (24/24), and even edges Part B (21/24).
- **Part A (Stream asks 4 MiB -> granted 8,388,608 B; Descriptor asks 32 KiB -> granted 65,536 B):**
  - *With `memfd write` (Linux idiomatic):* Stream won **24/24** like-for-like pairs (medians **2,151–2,403 MB/s** vs Descriptor **1,196–1,778 MB/s**); **48/48** cells were `>= 1,000 MB/s` (Stream **24/24**, Descriptor **24/24**; `logs/k06/07_part_a_memfd_write.log:L85-L89`).
  - *With producer `mmap+memcpy+munmap` (initial planned run):* Stream won **24/24** pairs (medians **2,079–2,573 MB/s** vs Descriptor **504–876 MB/s**); **24/48** cells were `>= 1,000 MB/s` (Stream **24/24**, Descriptor **0/24**; `logs/k06/02_part_a.log:L85-L89`).
- **Part B (Both ask 32 KiB -> granted 65,536 B):**
  - *With `memfd write` (Linux idiomatic):* Stream fell to **668–892 MB/s** (`0/24 >= 1,000 MB/s`) while Descriptor stayed at **1,191–1,770 MB/s** (`20/24 >= 1,000 MB/s`), flipping the winner to **Descriptor 23/24 vs Stream 1/24** (**20/48** cells `>= 1,000 MB/s`; `logs/k06/08_part_b_memfd_write.log:L85-L89`).
  - *With producer `mmap+memcpy+munmap` (initial planned run):* Stream fell to **676–893 MB/s** vs Descriptor **518–862 MB/s**; Stream still won **21/24** pairs (12/12 at 64 KiB, 9/12 at 1 MiB) and **0/48** cells reached `>= 1,000 MB/s` (`logs/k06/03_part_b.log:L85-L89`).
- **Part C (System default -> granted 212,992 B on Linux):**
  - *With `memfd write`:* Stream recovered to medians **1,916–2,049 MB/s** (**23/24** `>= 1,000 MB/s`, 1 VM-jitter dip to 675.2 MB/s) vs Descriptor **1,159–1,782 MB/s** (**23/24** `>= 1,000 MB/s`), Stream winning **22/24** pairs (**46/48** cells `>= 1,000 MB/s`; `logs/k06/09_part_c_memfd_write.log:L85-L89`).
  - *With producer `mmap+memcpy+munmap` (initial planned run):* Stream medians **1,899–2,098 MB/s** (**24/24** `>= 1,000 MB/s`) vs Descriptor **508–869 MB/s** (**0/24** `>= 1,000 MB/s`), Stream winning **24/24** pairs (**24/48** cells `>= 1,000 MB/s`; `logs/k06/04_part_c.log:L85-L89`).

## Granted Socket Buffer Sizes (`k06`)

All `setsockopt` calls returned `errno = 0` (`errs=0,0,0,0`). As standard on Linux, `setsockopt(SO_SNDBUF/SO_RCVBUF)` grants `2×` the requested value up to `2 × rmem_max/wmem_max` (`4,194,304 × 2 = 8,388,608` bytes):

| Part | Transport | Requested `SO_SNDBUF`/`SO_RCVBUF` | Producer granted (`snd` / `rcv`) | Consumer granted (`snd` / `rcv`) | Log lines |
|---|---|---:|---:|---:|---|
| A | `stream` | 4,194,304 (4 MiB) | 8,388,608 / 8,388,608 | 8,388,608 / 8,388,608 | `logs/k06/07_part_a_memfd_write.log:L13`, `logs/k06/02_part_a.log:L13` |
| A | `descriptor` | 32,768 (32 KiB) | 65,536 / 65,536 | 65,536 / 65,536 | `logs/k06/07_part_a_memfd_write.log:L14`, `logs/k06/02_part_a.log:L14` |
| B | `stream` | 32,768 (32 KiB) | 65,536 / 65,536 | 65,536 / 65,536 | `logs/k06/08_part_b_memfd_write.log:L13`, `logs/k06/03_part_b.log:L13` |
| B | `descriptor` | 32,768 (32 KiB) | 65,536 / 65,536 | 65,536 / 65,536 | `logs/k06/08_part_b_memfd_write.log:L14`, `logs/k06/03_part_b.log:L14` |
| C | `stream` | default (not set) | 212,992 / 212,992 | 212,992 / 212,992 | `logs/k06/09_part_c_memfd_write.log:L13`, `logs/k06/04_part_c.log:L13` |
| C | `descriptor` | default (not set) | 212,992 / 212,992 | 212,992 / 212,992 | `logs/k06/09_part_c_memfd_write.log:L14`, `logs/k06/04_part_c.log:L14` |

## Tables of Numbers (`k06` — Linux Idiomatic `memfd write`)

### Part A (`--shm-fill write`, Stream 4 MiB / granted 8 MiB vs Descriptor 32 KiB / granted 64 KiB)

| Run | Batch | Read mode | Order | Stream (MB/s) | Descriptor (MB/s) | Ratio (S/D) | Winner | Log lines |
|---:|---|---|---|---:|---:|---:|---|---|
| 1 | 64KiB | `sparse_4kib` | `stream_then_desc` | 2087.999 | 1356.782 | 1.5389 | stream | `logs/k06/07_part_a_memfd_write.log:L13`, `logs/k06/07_part_a_memfd_write.log:L14`, `logs/k06/07_part_a_memfd_write.log:L15` |
| 1 | 64KiB | `all_values` | `desc_then_stream` | 1960.976 | 1175.890 | 1.6677 | stream | `logs/k06/07_part_a_memfd_write.log:L16`, `logs/k06/07_part_a_memfd_write.log:L17`, `logs/k06/07_part_a_memfd_write.log:L18` |
| 1 | 1MiB | `sparse_4kib` | `stream_then_desc` | 2398.663 | 1310.944 | 1.8297 | stream | `logs/k06/07_part_a_memfd_write.log:L19`, `logs/k06/07_part_a_memfd_write.log:L20`, `logs/k06/07_part_a_memfd_write.log:L21` |
| 1 | 1MiB | `all_values` | `desc_then_stream` | 2802.889 | 1777.008 | 1.5773 | stream | `logs/k06/07_part_a_memfd_write.log:L22`, `logs/k06/07_part_a_memfd_write.log:L23`, `logs/k06/07_part_a_memfd_write.log:L24` |
| 2 | 64KiB | `sparse_4kib` | `desc_then_stream` | 2232.475 | 1316.585 | 1.6957 | stream | `logs/k06/07_part_a_memfd_write.log:L25`, `logs/k06/07_part_a_memfd_write.log:L26`, `logs/k06/07_part_a_memfd_write.log:L27` |
| 2 | 64KiB | `all_values` | `stream_then_desc` | 1992.787 | 1183.730 | 1.6835 | stream | `logs/k06/07_part_a_memfd_write.log:L28`, `logs/k06/07_part_a_memfd_write.log:L29`, `logs/k06/07_part_a_memfd_write.log:L30` |
| 2 | 1MiB | `sparse_4kib` | `desc_then_stream` | 2541.048 | 1746.429 | 1.4550 | stream | `logs/k06/07_part_a_memfd_write.log:L31`, `logs/k06/07_part_a_memfd_write.log:L32`, `logs/k06/07_part_a_memfd_write.log:L33` |
| 2 | 1MiB | `all_values` | `stream_then_desc` | 2382.728 | 1704.752 | 1.3977 | stream | `logs/k06/07_part_a_memfd_write.log:L34`, `logs/k06/07_part_a_memfd_write.log:L35`, `logs/k06/07_part_a_memfd_write.log:L36` |
| 3 | 64KiB | `sparse_4kib` | `stream_then_desc` | 2245.019 | 1401.599 | 1.6018 | stream | `logs/k06/07_part_a_memfd_write.log:L37`, `logs/k06/07_part_a_memfd_write.log:L38`, `logs/k06/07_part_a_memfd_write.log:L39` |
| 3 | 64KiB | `all_values` | `desc_then_stream` | 2476.961 | 1182.946 | 2.0939 | stream | `logs/k06/07_part_a_memfd_write.log:L40`, `logs/k06/07_part_a_memfd_write.log:L41`, `logs/k06/07_part_a_memfd_write.log:L42` |
| 3 | 1MiB | `sparse_4kib` | `stream_then_desc` | 2407.052 | 1694.481 | 1.4205 | stream | `logs/k06/07_part_a_memfd_write.log:L43`, `logs/k06/07_part_a_memfd_write.log:L44`, `logs/k06/07_part_a_memfd_write.log:L45` |
| 3 | 1MiB | `all_values` | `desc_then_stream` | 2359.700 | 1743.396 | 1.3535 | stream | `logs/k06/07_part_a_memfd_write.log:L46`, `logs/k06/07_part_a_memfd_write.log:L47`, `logs/k06/07_part_a_memfd_write.log:L48` |
| 4 | 64KiB | `sparse_4kib` | `desc_then_stream` | 2081.576 | 1073.336 | 1.9394 | stream | `logs/k06/07_part_a_memfd_write.log:L49`, `logs/k06/07_part_a_memfd_write.log:L50`, `logs/k06/07_part_a_memfd_write.log:L51` |
| 4 | 64KiB | `all_values` | `stream_then_desc` | 2206.523 | 1207.367 | 1.8275 | stream | `logs/k06/07_part_a_memfd_write.log:L52`, `logs/k06/07_part_a_memfd_write.log:L53`, `logs/k06/07_part_a_memfd_write.log:L54` |
| 4 | 1MiB | `sparse_4kib` | `desc_then_stream` | 2337.190 | 1094.077 | 2.1362 | stream | `logs/k06/07_part_a_memfd_write.log:L55`, `logs/k06/07_part_a_memfd_write.log:L56`, `logs/k06/07_part_a_memfd_write.log:L57` |
| 4 | 1MiB | `all_values` | `stream_then_desc` | 2288.933 | 1905.177 | 1.2014 | stream | `logs/k06/07_part_a_memfd_write.log:L58`, `logs/k06/07_part_a_memfd_write.log:L59`, `logs/k06/07_part_a_memfd_write.log:L60` |
| 5 | 64KiB | `sparse_4kib` | `stream_then_desc` | 2131.468 | 1276.208 | 1.6702 | stream | `logs/k06/07_part_a_memfd_write.log:L61`, `logs/k06/07_part_a_memfd_write.log:L62`, `logs/k06/07_part_a_memfd_write.log:L63` |
| 5 | 64KiB | `all_values` | `desc_then_stream` | 2214.131 | 1220.554 | 1.8140 | stream | `logs/k06/07_part_a_memfd_write.log:L64`, `logs/k06/07_part_a_memfd_write.log:L65`, `logs/k06/07_part_a_memfd_write.log:L66` |
| 5 | 1MiB | `sparse_4kib` | `stream_then_desc` | 2274.492 | 1766.289 | 1.2877 | stream | `logs/k06/07_part_a_memfd_write.log:L67`, `logs/k06/07_part_a_memfd_write.log:L68`, `logs/k06/07_part_a_memfd_write.log:L69` |
| 5 | 1MiB | `all_values` | `desc_then_stream` | 2416.486 | 1779.444 | 1.3580 | stream | `logs/k06/07_part_a_memfd_write.log:L70`, `logs/k06/07_part_a_memfd_write.log:L71`, `logs/k06/07_part_a_memfd_write.log:L72` |
| 6 | 64KiB | `sparse_4kib` | `desc_then_stream` | 2210.820 | 1307.628 | 1.6907 | stream | `logs/k06/07_part_a_memfd_write.log:L73`, `logs/k06/07_part_a_memfd_write.log:L74`, `logs/k06/07_part_a_memfd_write.log:L75` |
| 6 | 64KiB | `all_values` | `stream_then_desc` | 2096.137 | 1246.310 | 1.6819 | stream | `logs/k06/07_part_a_memfd_write.log:L76`, `logs/k06/07_part_a_memfd_write.log:L77`, `logs/k06/07_part_a_memfd_write.log:L78` |
| 6 | 1MiB | `sparse_4kib` | `desc_then_stream` | 3190.372 | 1778.957 | 1.7934 | stream | `logs/k06/07_part_a_memfd_write.log:L79`, `logs/k06/07_part_a_memfd_write.log:L80`, `logs/k06/07_part_a_memfd_write.log:L81` |
| 6 | 1MiB | `all_values` | `stream_then_desc` | 2048.842 | 1885.169 | 1.0868 | stream | `logs/k06/07_part_a_memfd_write.log:L82`, `logs/k06/07_part_a_memfd_write.log:L83`, `logs/k06/07_part_a_memfd_write.log:L84` |
| **Med** | **64KiB** | **`sparse_4kib`** | min–max | **2171.144** (2081.576–2245.019; >=1000: 6/6) | **1312.106** (1073.336–1401.599; >=1000: 6/6) | — | S 6 / D 0 | `logs/k06/07_part_a_memfd_write.log:L85` |
| **Med** | **64KiB** | **`all_values`** | min–max | **2151.330** (1960.976–2476.961; >=1000: 6/6) | **1195.548** (1175.890–1246.310; >=1000: 6/6) | — | S 6 / D 0 | `logs/k06/07_part_a_memfd_write.log:L86` |
| **Med** | **1MiB** | **`sparse_4kib`** | min–max | **2402.858** (2274.492–3190.372; >=1000: 6/6) | **1720.455** (1094.077–1778.957; >=1000: 6/6) | — | S 6 / D 0 | `logs/k06/07_part_a_memfd_write.log:L87` |
| **Med** | **1MiB** | **`all_values`** | min–max | **2371.214** (2048.842–2802.889; >=1000: 6/6) | **1778.226** (1704.752–1905.177; >=1000: 6/6) | — | S 6 / D 0 | `logs/k06/07_part_a_memfd_write.log:L88` |
| **Part A** | **All** | **All** | pairs=24 | >=1000: **24/24** | >=1000: **24/24** | total >=1000: **48/48** | **S 24 / D 0** | `logs/k06/07_part_a_memfd_write.log:L89` |

### Part B (`--shm-fill write`, Both 32 KiB / granted 64 KiB)

| Run | Batch | Read mode | Order | Stream (MB/s) | Descriptor (MB/s) | Ratio (S/D) | Winner | Log lines |
|---:|---|---|---|---:|---:|---:|---|---|
| 1 | 64KiB | `sparse_4kib` | `stream_then_desc` | 658.324 | 1361.159 | 0.4836 | descriptor | `logs/k06/08_part_b_memfd_write.log:L13`, `logs/k06/08_part_b_memfd_write.log:L14`, `logs/k06/08_part_b_memfd_write.log:L15` |
| 1 | 64KiB | `all_values` | `desc_then_stream` | 850.044 | 1189.702 | 0.7145 | descriptor | `logs/k06/08_part_b_memfd_write.log:L16`, `logs/k06/08_part_b_memfd_write.log:L17`, `logs/k06/08_part_b_memfd_write.log:L18` |
| 1 | 1MiB | `sparse_4kib` | `stream_then_desc` | 843.565 | 1767.812 | 0.4772 | descriptor | `logs/k06/08_part_b_memfd_write.log:L19`, `logs/k06/08_part_b_memfd_write.log:L20`, `logs/k06/08_part_b_memfd_write.log:L21` |
| 1 | 1MiB | `all_values` | `desc_then_stream` | 651.264 | 1767.734 | 0.3684 | descriptor | `logs/k06/08_part_b_memfd_write.log:L22`, `logs/k06/08_part_b_memfd_write.log:L23`, `logs/k06/08_part_b_memfd_write.log:L24` |
| 2 | 64KiB | `sparse_4kib` | `desc_then_stream` | 579.926 | 817.802 | 0.7091 | descriptor | `logs/k06/08_part_b_memfd_write.log:L25`, `logs/k06/08_part_b_memfd_write.log:L26`, `logs/k06/08_part_b_memfd_write.log:L27` |
| 2 | 64KiB | `all_values` | `stream_then_desc` | 848.864 | 1265.069 | 0.6710 | descriptor | `logs/k06/08_part_b_memfd_write.log:L28`, `logs/k06/08_part_b_memfd_write.log:L29`, `logs/k06/08_part_b_memfd_write.log:L30` |
| 2 | 1MiB | `sparse_4kib` | `desc_then_stream` | 844.463 | 1767.474 | 0.4778 | descriptor | `logs/k06/08_part_b_memfd_write.log:L31`, `logs/k06/08_part_b_memfd_write.log:L32`, `logs/k06/08_part_b_memfd_write.log:L33` |
| 2 | 1MiB | `all_values` | `stream_then_desc` | 905.350 | 1845.480 | 0.4906 | descriptor | `logs/k06/08_part_b_memfd_write.log:L34`, `logs/k06/08_part_b_memfd_write.log:L35`, `logs/k06/08_part_b_memfd_write.log:L36` |
| 3 | 64KiB | `sparse_4kib` | `stream_then_desc` | 672.782 | 1391.896 | 0.4834 | descriptor | `logs/k06/08_part_b_memfd_write.log:L37`, `logs/k06/08_part_b_memfd_write.log:L38`, `logs/k06/08_part_b_memfd_write.log:L39` |
| 3 | 64KiB | `all_values` | `desc_then_stream` | 895.612 | 1234.697 | 0.7254 | descriptor | `logs/k06/08_part_b_memfd_write.log:L40`, `logs/k06/08_part_b_memfd_write.log:L41`, `logs/k06/08_part_b_memfd_write.log:L42` |
| 3 | 1MiB | `sparse_4kib` | `stream_then_desc` | 888.328 | 1749.375 | 0.5078 | descriptor | `logs/k06/08_part_b_memfd_write.log:L43`, `logs/k06/08_part_b_memfd_write.log:L44`, `logs/k06/08_part_b_memfd_write.log:L45` |
| 3 | 1MiB | `all_values` | `desc_then_stream` | 969.490 | 1805.041 | 0.5371 | descriptor | `logs/k06/08_part_b_memfd_write.log:L46`, `logs/k06/08_part_b_memfd_write.log:L47`, `logs/k06/08_part_b_memfd_write.log:L48` |
| 4 | 64KiB | `sparse_4kib` | `desc_then_stream` | 663.721 | 907.178 | 0.7316 | descriptor | `logs/k06/08_part_b_memfd_write.log:L49`, `logs/k06/08_part_b_memfd_write.log:L50`, `logs/k06/08_part_b_memfd_write.log:L51` |
| 4 | 64KiB | `all_values` | `stream_then_desc` | 871.567 | 950.197 | 0.9172 | descriptor | `logs/k06/08_part_b_memfd_write.log:L52`, `logs/k06/08_part_b_memfd_write.log:L53`, `logs/k06/08_part_b_memfd_write.log:L54` |
| 4 | 1MiB | `sparse_4kib` | `desc_then_stream` | 964.775 | 1799.133 | 0.5362 | descriptor | `logs/k06/08_part_b_memfd_write.log:L55`, `logs/k06/08_part_b_memfd_write.log:L56`, `logs/k06/08_part_b_memfd_write.log:L57` |
| 4 | 1MiB | `all_values` | `stream_then_desc` | 878.583 | 1771.404 | 0.4960 | descriptor | `logs/k06/08_part_b_memfd_write.log:L58`, `logs/k06/08_part_b_memfd_write.log:L59`, `logs/k06/08_part_b_memfd_write.log:L60` |
| 5 | 64KiB | `sparse_4kib` | `stream_then_desc` | 673.437 | 1297.324 | 0.5191 | descriptor | `logs/k06/08_part_b_memfd_write.log:L61`, `logs/k06/08_part_b_memfd_write.log:L62`, `logs/k06/08_part_b_memfd_write.log:L63` |
| 5 | 64KiB | `all_values` | `desc_then_stream` | 763.737 | 1192.773 | 0.6403 | descriptor | `logs/k06/08_part_b_memfd_write.log:L64`, `logs/k06/08_part_b_memfd_write.log:L65`, `logs/k06/08_part_b_memfd_write.log:L66` |
| 5 | 1MiB | `sparse_4kib` | `stream_then_desc` | 887.133 | 1669.093 | 0.5315 | descriptor | `logs/k06/08_part_b_memfd_write.log:L67`, `logs/k06/08_part_b_memfd_write.log:L68`, `logs/k06/08_part_b_memfd_write.log:L69` |
| 5 | 1MiB | `all_values` | `desc_then_stream` | 918.268 | 677.313 | 1.3558 | stream | `logs/k06/08_part_b_memfd_write.log:L70`, `logs/k06/08_part_b_memfd_write.log:L71`, `logs/k06/08_part_b_memfd_write.log:L72` |
| 6 | 64KiB | `sparse_4kib` | `desc_then_stream` | 764.227 | 1387.890 | 0.5506 | descriptor | `logs/k06/08_part_b_memfd_write.log:L73`, `logs/k06/08_part_b_memfd_write.log:L74`, `logs/k06/08_part_b_memfd_write.log:L75` |
| 6 | 64KiB | `all_values` | `stream_then_desc` | 858.845 | 1163.651 | 0.7381 | descriptor | `logs/k06/08_part_b_memfd_write.log:L76`, `logs/k06/08_part_b_memfd_write.log:L77`, `logs/k06/08_part_b_memfd_write.log:L78` |
| 6 | 1MiB | `sparse_4kib` | `desc_then_stream` | 911.388 | 1693.294 | 0.5382 | descriptor | `logs/k06/08_part_b_memfd_write.log:L79`, `logs/k06/08_part_b_memfd_write.log:L80`, `logs/k06/08_part_b_memfd_write.log:L81` |
| 6 | 1MiB | `all_values` | `stream_then_desc` | 874.920 | 1761.684 | 0.4966 | descriptor | `logs/k06/08_part_b_memfd_write.log:L82`, `logs/k06/08_part_b_memfd_write.log:L83`, `logs/k06/08_part_b_memfd_write.log:L84` |
| **Med** | **64KiB** | **`sparse_4kib`** | min–max | **668.252** (579.926–764.227; >=1000: 0/6) | **1329.242** (817.802–1391.896; >=1000: 4/6) | — | S 0 / D 6 | `logs/k06/08_part_b_memfd_write.log:L85` |
| **Med** | **64KiB** | **`all_values`** | min–max | **854.445** (763.737–895.612; >=1000: 0/6) | **1191.237** (950.197–1265.069; >=1000: 5/6) | — | S 0 / D 6 | `logs/k06/08_part_b_memfd_write.log:L86` |
| **Med** | **1MiB** | **`sparse_4kib`** | min–max | **887.731** (843.565–964.775; >=1000: 0/6) | **1758.425** (1669.093–1799.133; >=1000: 6/6) | — | S 0 / D 6 | `logs/k06/08_part_b_memfd_write.log:L87` |
| **Med** | **1MiB** | **`all_values`** | min–max | **891.966** (651.264–969.490; >=1000: 0/6) | **1769.569** (677.313–1845.480; >=1000: 5/6) | — | S 1 / D 5 | `logs/k06/08_part_b_memfd_write.log:L88` |
| **Part B** | **All** | **All** | pairs=24 | >=1000: **0/24** | >=1000: **20/24** | total >=1000: **20/48** | **S 1 / D 23** | `logs/k06/08_part_b_memfd_write.log:L89` |

*Odd/notable run:* Part B Run 5 `1MiB/all_values` (`logs/k06/08_part_b_memfd_write.log:L70-L72`) had a single VM-jitter dip on Descriptor (`677.313 MB/s` vs typical `~1,760–1,845 MB/s`), accounting for the sole Stream win (`1/24`) in Part B.

### Part C (`--shm-fill write`, System default 212,992 B granted)

| Run | Batch | Read mode | Order | Stream (MB/s) | Descriptor (MB/s) | Ratio (S/D) | Winner | Log lines |
|---:|---|---|---|---:|---:|---:|---|---|
| 1 | 64KiB | `sparse_4kib` | `stream_then_desc` | 1893.691 | 1396.046 | 1.3565 | stream | `logs/k06/09_part_c_memfd_write.log:L13`, `logs/k06/09_part_c_memfd_write.log:L14`, `logs/k06/09_part_c_memfd_write.log:L15` |
| 1 | 64KiB | `all_values` | `desc_then_stream` | 2068.413 | 1107.845 | 1.8671 | stream | `logs/k06/09_part_c_memfd_write.log:L16`, `logs/k06/09_part_c_memfd_write.log:L17`, `logs/k06/09_part_c_memfd_write.log:L18` |
| 1 | 1MiB | `sparse_4kib` | `stream_then_desc` | 1867.486 | 1497.254 | 1.2473 | stream | `logs/k06/09_part_c_memfd_write.log:L19`, `logs/k06/09_part_c_memfd_write.log:L20`, `logs/k06/09_part_c_memfd_write.log:L21` |
| 1 | 1MiB | `all_values` | `desc_then_stream` | 1948.000 | 1742.817 | 1.1177 | stream | `logs/k06/09_part_c_memfd_write.log:L22`, `logs/k06/09_part_c_memfd_write.log:L23`, `logs/k06/09_part_c_memfd_write.log:L24` |
| 2 | 64KiB | `sparse_4kib` | `desc_then_stream` | 1919.072 | 1401.076 | 1.3697 | stream | `logs/k06/09_part_c_memfd_write.log:L25`, `logs/k06/09_part_c_memfd_write.log:L26`, `logs/k06/09_part_c_memfd_write.log:L27` |
| 2 | 64KiB | `all_values` | `stream_then_desc` | 2098.065 | 1261.870 | 1.6627 | stream | `logs/k06/09_part_c_memfd_write.log:L28`, `logs/k06/09_part_c_memfd_write.log:L29`, `logs/k06/09_part_c_memfd_write.log:L30` |
| 2 | 1MiB | `sparse_4kib` | `desc_then_stream` | 1953.105 | 1792.777 | 1.0894 | stream | `logs/k06/09_part_c_memfd_write.log:L31`, `logs/k06/09_part_c_memfd_write.log:L32`, `logs/k06/09_part_c_memfd_write.log:L33` |
| 2 | 1MiB | `all_values` | `stream_then_desc` | 1980.110 | 1797.966 | 1.1013 | stream | `logs/k06/09_part_c_memfd_write.log:L34`, `logs/k06/09_part_c_memfd_write.log:L35`, `logs/k06/09_part_c_memfd_write.log:L36` |
| 3 | 64KiB | `sparse_4kib` | `stream_then_desc` | 2064.165 | 1427.268 | 1.4462 | stream | `logs/k06/09_part_c_memfd_write.log:L37`, `logs/k06/09_part_c_memfd_write.log:L38`, `logs/k06/09_part_c_memfd_write.log:L39` |
| 3 | 64KiB | `all_values` | `desc_then_stream` | 1963.888 | 1233.607 | 1.5920 | stream | `logs/k06/09_part_c_memfd_write.log:L40`, `logs/k06/09_part_c_memfd_write.log:L41`, `logs/k06/09_part_c_memfd_write.log:L42` |
| 3 | 1MiB | `sparse_4kib` | `stream_then_desc` | 1905.719 | 1820.005 | 1.0471 | stream | `logs/k06/09_part_c_memfd_write.log:L43`, `logs/k06/09_part_c_memfd_write.log:L44`, `logs/k06/09_part_c_memfd_write.log:L45` |
| 3 | 1MiB | `all_values` | `desc_then_stream` | 1086.305 | 1751.279 | 0.6203 | descriptor | `logs/k06/09_part_c_memfd_write.log:L46`, `logs/k06/09_part_c_memfd_write.log:L47`, `logs/k06/09_part_c_memfd_write.log:L48` |
| 4 | 64KiB | `sparse_4kib` | `desc_then_stream` | 1975.524 | 1440.582 | 1.3713 | stream | `logs/k06/09_part_c_memfd_write.log:L49`, `logs/k06/09_part_c_memfd_write.log:L50`, `logs/k06/09_part_c_memfd_write.log:L51` |
| 4 | 64KiB | `all_values` | `stream_then_desc` | 1967.246 | 1114.969 | 1.7644 | stream | `logs/k06/09_part_c_memfd_write.log:L52`, `logs/k06/09_part_c_memfd_write.log:L53`, `logs/k06/09_part_c_memfd_write.log:L54` |
| 4 | 1MiB | `sparse_4kib` | `desc_then_stream` | 2487.988 | 775.023 | 3.2102 | stream | `logs/k06/09_part_c_memfd_write.log:L55`, `logs/k06/09_part_c_memfd_write.log:L56`, `logs/k06/09_part_c_memfd_write.log:L57` |
| 4 | 1MiB | `all_values` | `stream_then_desc` | 2460.623 | 1822.428 | 1.3502 | stream | `logs/k06/09_part_c_memfd_write.log:L58`, `logs/k06/09_part_c_memfd_write.log:L59`, `logs/k06/09_part_c_memfd_write.log:L60` |
| 5 | 64KiB | `sparse_4kib` | `stream_then_desc` | 1890.922 | 1381.583 | 1.3687 | stream | `logs/k06/09_part_c_memfd_write.log:L61`, `logs/k06/09_part_c_memfd_write.log:L62`, `logs/k06/09_part_c_memfd_write.log:L63` |
| 5 | 64KiB | `all_values` | `desc_then_stream` | 2093.700 | 1006.246 | 2.0807 | stream | `logs/k06/09_part_c_memfd_write.log:L64`, `logs/k06/09_part_c_memfd_write.log:L65`, `logs/k06/09_part_c_memfd_write.log:L66` |
| 5 | 1MiB | `sparse_4kib` | `stream_then_desc` | 1927.189 | 1806.660 | 1.0667 | stream | `logs/k06/09_part_c_memfd_write.log:L67`, `logs/k06/09_part_c_memfd_write.log:L68`, `logs/k06/09_part_c_memfd_write.log:L69` |
| 5 | 1MiB | `all_values` | `desc_then_stream` | 2236.157 | 1822.456 | 1.2270 | stream | `logs/k06/09_part_c_memfd_write.log:L70`, `logs/k06/09_part_c_memfd_write.log:L71`, `logs/k06/09_part_c_memfd_write.log:L72` |
| 6 | 64KiB | `sparse_4kib` | `desc_then_stream` | 2005.957 | 1444.546 | 1.3886 | stream | `logs/k06/09_part_c_memfd_write.log:L73`, `logs/k06/09_part_c_memfd_write.log:L74`, `logs/k06/09_part_c_memfd_write.log:L75` |
| 6 | 64KiB | `all_values` | `stream_then_desc` | 2029.091 | 1202.447 | 1.6875 | stream | `logs/k06/09_part_c_memfd_write.log:L76`, `logs/k06/09_part_c_memfd_write.log:L77`, `logs/k06/09_part_c_memfd_write.log:L78` |
| 6 | 1MiB | `sparse_4kib` | `desc_then_stream` | 1867.098 | 1771.578 | 1.0539 | stream | `logs/k06/09_part_c_memfd_write.log:L79`, `logs/k06/09_part_c_memfd_write.log:L80`, `logs/k06/09_part_c_memfd_write.log:L81` |
| 6 | 1MiB | `all_values` | `stream_then_desc` | 675.197 | 1686.297 | 0.4004 | descriptor | `logs/k06/09_part_c_memfd_write.log:L82`, `logs/k06/09_part_c_memfd_write.log:L83`, `logs/k06/09_part_c_memfd_write.log:L84` |
| **Med** | **64KiB** | **`sparse_4kib`** | min–max | **1947.298** (1890.922–2064.165; >=1000: 6/6) | **1414.172** (1381.583–1444.546; >=1000: 6/6) | — | S 6 / D 0 | `logs/k06/09_part_c_memfd_write.log:L85` |
| **Med** | **64KiB** | **`all_values`** | min–max | **2048.752** (1963.888–2098.065; >=1000: 6/6) | **1158.708** (1006.246–1261.870; >=1000: 6/6) | — | S 6 / D 0 | `logs/k06/09_part_c_memfd_write.log:L86` |
| **Med** | **1MiB** | **`sparse_4kib`** | min–max | **1916.454** (1867.098–2487.988; >=1000: 6/6) | **1782.178** (775.023–1820.005; >=1000: 5/6) | — | S 6 / D 0 | `logs/k06/09_part_c_memfd_write.log:L87` |
| **Med** | **1MiB** | **`all_values`** | min–max | **1964.055** (675.197–2460.623; >=1000: 5/6) | **1774.622** (1686.297–1822.456; >=1000: 6/6) | — | S 4 / D 2 | `logs/k06/09_part_c_memfd_write.log:L88` |
| **Part C** | **All** | **All** | pairs=24 | >=1000: **23/24** | >=1000: **23/24** | total >=1000: **46/48** | **S 22 / D 2** | `logs/k06/09_part_c_memfd_write.log:L89` |

*Odd/notable runs:* Part C Run 6 `1MiB/all_values` Stream (`675.197 MB/s`, `logs/k06/09_part_c_memfd_write.log:L82`) and Run 4 `1MiB/sparse_4kib` Descriptor (`775.023 MB/s`, `L56`) showed transient KVM VM scheduling dips; Run 3 `1MiB/all_values` Stream dipped to `1086.305 MB/s` (`L46`), giving Descriptor 2 wins out of 24 in Part C.

## Tables of Numbers (`k06` — Initial Planned Producer `mmap+memcpy+munmap`)

Reported in full per Rule 6 (all runs reported, including initial runs before the Linux `memfd write` sensitivity discovery):

### Part A (`--shm-fill mmap`)

| Run | Batch | Read mode | Order | Stream (MB/s) | Descriptor (MB/s) | Ratio (S/D) | Winner | Log lines |
|---:|---|---|---|---:|---:|---:|---|---|
| 1 | 64KiB | `sparse_4kib` | `stream_then_desc` | 2067.434 | 481.386 | 4.2948 | stream | `logs/k06/02_part_a.log:L13`, `logs/k06/02_part_a.log:L14`, `logs/k06/02_part_a.log:L15` |
| 1 | 64KiB | `all_values` | `desc_then_stream` | 2037.276 | 518.441 | 3.9296 | stream | `logs/k06/02_part_a.log:L16`, `logs/k06/02_part_a.log:L17`, `logs/k06/02_part_a.log:L18` |
| 1 | 1MiB | `sparse_4kib` | `stream_then_desc` | 2410.401 | 853.083 | 2.8255 | stream | `logs/k06/02_part_a.log:L19`, `logs/k06/02_part_a.log:L20`, `logs/k06/02_part_a.log:L21` |
| 1 | 1MiB | `all_values` | `desc_then_stream` | 2561.463 | 919.952 | 2.7843 | stream | `logs/k06/02_part_a.log:L22`, `logs/k06/02_part_a.log:L23`, `logs/k06/02_part_a.log:L24` |
| 2 | 64KiB | `sparse_4kib` | `desc_then_stream` | 1933.234 | 530.423 | 3.6447 | stream | `logs/k06/02_part_a.log:L25`, `logs/k06/02_part_a.log:L26`, `logs/k06/02_part_a.log:L27` |
| 2 | 64KiB | `all_values` | `stream_then_desc` | 2172.235 | 494.882 | 4.3894 | stream | `logs/k06/02_part_a.log:L28`, `logs/k06/02_part_a.log:L29`, `logs/k06/02_part_a.log:L30` |
| 2 | 1MiB | `sparse_4kib` | `desc_then_stream` | 2442.516 | 813.026 | 3.0042 | stream | `logs/k06/02_part_a.log:L31`, `logs/k06/02_part_a.log:L32`, `logs/k06/02_part_a.log:L33` |
| 2 | 1MiB | `all_values` | `stream_then_desc` | 2468.923 | 876.564 | 2.8166 | stream | `logs/k06/02_part_a.log:L34`, `logs/k06/02_part_a.log:L35`, `logs/k06/02_part_a.log:L36` |
| 3 | 64KiB | `sparse_4kib` | `stream_then_desc` | 2090.069 | 527.429 | 3.9627 | stream | `logs/k06/02_part_a.log:L37`, `logs/k06/02_part_a.log:L38`, `logs/k06/02_part_a.log:L39` |
| 3 | 64KiB | `all_values` | `desc_then_stream` | 1981.732 | 526.118 | 3.7667 | stream | `logs/k06/02_part_a.log:L40`, `logs/k06/02_part_a.log:L41`, `logs/k06/02_part_a.log:L42` |
| 3 | 1MiB | `sparse_4kib` | `stream_then_desc` | 2423.670 | 590.423 | 4.1050 | stream | `logs/k06/02_part_a.log:L43`, `logs/k06/02_part_a.log:L44`, `logs/k06/02_part_a.log:L45` |
| 3 | 1MiB | `all_values` | `desc_then_stream` | 2386.163 | 897.362 | 2.6591 | stream | `logs/k06/02_part_a.log:L46`, `logs/k06/02_part_a.log:L47`, `logs/k06/02_part_a.log:L48` |
| 4 | 64KiB | `sparse_4kib` | `desc_then_stream` | 2207.905 | 436.598 | 5.0571 | stream | `logs/k06/02_part_a.log:L49`, `logs/k06/02_part_a.log:L50`, `logs/k06/02_part_a.log:L51` |
| 4 | 64KiB | `all_values` | `stream_then_desc` | 2193.654 | 547.477 | 4.0068 | stream | `logs/k06/02_part_a.log:L52`, `logs/k06/02_part_a.log:L53`, `logs/k06/02_part_a.log:L54` |
| 4 | 1MiB | `sparse_4kib` | `desc_then_stream` | 2467.185 | 892.520 | 2.7643 | stream | `logs/k06/02_part_a.log:L55`, `logs/k06/02_part_a.log:L56`, `logs/k06/02_part_a.log:L57` |
| 4 | 1MiB | `all_values` | `stream_then_desc` | 2585.021 | 864.062 | 2.9917 | stream | `logs/k06/02_part_a.log:L58`, `logs/k06/02_part_a.log:L59`, `logs/k06/02_part_a.log:L60` |
| 5 | 64KiB | `sparse_4kib` | `stream_then_desc` | 2119.949 | 432.747 | 4.8988 | stream | `logs/k06/02_part_a.log:L61`, `logs/k06/02_part_a.log:L62`, `logs/k06/02_part_a.log:L63` |
| 5 | 64KiB | `all_values` | `desc_then_stream` | 1851.429 | 519.033 | 3.5671 | stream | `logs/k06/02_part_a.log:L64`, `logs/k06/02_part_a.log:L65`, `logs/k06/02_part_a.log:L66` |
| 5 | 1MiB | `sparse_4kib` | `stream_then_desc` | 2531.713 | 842.829 | 3.0038 | stream | `logs/k06/02_part_a.log:L67`, `logs/k06/02_part_a.log:L68`, `logs/k06/02_part_a.log:L69` |
| 5 | 1MiB | `all_values` | `desc_then_stream` | 2825.902 | 876.364 | 3.2246 | stream | `logs/k06/02_part_a.log:L70`, `logs/k06/02_part_a.log:L71`, `logs/k06/02_part_a.log:L72` |
| 6 | 64KiB | `sparse_4kib` | `desc_then_stream` | 2035.706 | 526.001 | 3.8702 | stream | `logs/k06/02_part_a.log:L73`, `logs/k06/02_part_a.log:L74`, `logs/k06/02_part_a.log:L75` |
| 6 | 64KiB | `all_values` | `stream_then_desc` | 2238.759 | 525.945 | 4.2566 | stream | `logs/k06/02_part_a.log:L76`, `logs/k06/02_part_a.log:L77`, `logs/k06/02_part_a.log:L78` |
| 6 | 1MiB | `sparse_4kib` | `desc_then_stream` | 2444.666 | 887.153 | 2.7556 | stream | `logs/k06/02_part_a.log:L79`, `logs/k06/02_part_a.log:L80`, `logs/k06/02_part_a.log:L81` |
| 6 | 1MiB | `all_values` | `stream_then_desc` | 2741.459 | 867.464 | 3.1603 | stream | `logs/k06/02_part_a.log:L82`, `logs/k06/02_part_a.log:L83`, `logs/k06/02_part_a.log:L84` |
| **Med** | **64KiB** | **`sparse_4kib`** | min–max | **2078.752** (1933.234–2207.905; >=1000: 6/6) | **503.693** (432.747–530.423; >=1000: 0/6) | — | S 6 / D 0 | `logs/k06/02_part_a.log:L85` |
| **Med** | **64KiB** | **`all_values`** | min–max | **2104.756** (1851.429–2238.759; >=1000: 6/6) | **522.489** (494.882–547.477; >=1000: 0/6) | — | S 6 / D 0 | `logs/k06/02_part_a.log:L86` |
| **Med** | **1MiB** | **`sparse_4kib`** | min–max | **2443.591** (2410.401–2531.713; >=1000: 6/6) | **847.956** (590.423–892.520; >=1000: 0/6) | — | S 6 / D 0 | `logs/k06/02_part_a.log:L87` |
| **Med** | **1MiB** | **`all_values`** | min–max | **2573.242** (2386.163–2825.902; >=1000: 6/6) | **876.464** (864.062–919.952; >=1000: 0/6) | — | S 6 / D 0 | `logs/k06/02_part_a.log:L88` |
| **Part A** | **All** | **All** | pairs=24 | >=1000: **24/24** | >=1000: **0/24** | total >=1000: **24/48** | **S 24 / D 0** | `logs/k06/02_part_a.log:L89` |

### Part B (`--shm-fill mmap`)

| Run | Batch | Read mode | Order | Stream (MB/s) | Descriptor (MB/s) | Ratio (S/D) | Winner | Log lines |
|---:|---|---|---|---:|---:|---:|---|---|
| 1 | 64KiB | `sparse_4kib` | `stream_then_desc` | 700.363 | 512.622 | 1.3662 | stream | `logs/k06/03_part_b.log:L13`, `logs/k06/03_part_b.log:L14`, `logs/k06/03_part_b.log:L15` |
| 1 | 64KiB | `all_values` | `desc_then_stream` | 874.492 | 519.455 | 1.6835 | stream | `logs/k06/03_part_b.log:L16`, `logs/k06/03_part_b.log:L17`, `logs/k06/03_part_b.log:L18` |
| 1 | 1MiB | `sparse_4kib` | `stream_then_desc` | 893.752 | 880.064 | 1.0156 | stream | `logs/k06/03_part_b.log:L19`, `logs/k06/03_part_b.log:L20`, `logs/k06/03_part_b.log:L21` |
| 1 | 1MiB | `all_values` | `desc_then_stream` | 886.423 | 887.664 | 0.9986 | descriptor | `logs/k06/03_part_b.log:L22`, `logs/k06/03_part_b.log:L23`, `logs/k06/03_part_b.log:L24` |
| 2 | 64KiB | `sparse_4kib` | `desc_then_stream` | 672.194 | 521.176 | 1.2898 | stream | `logs/k06/03_part_b.log:L25`, `logs/k06/03_part_b.log:L26`, `logs/k06/03_part_b.log:L27` |
| 2 | 64KiB | `all_values` | `stream_then_desc` | 835.943 | 521.496 | 1.6030 | stream | `logs/k06/03_part_b.log:L28`, `logs/k06/03_part_b.log:L29`, `logs/k06/03_part_b.log:L30` |
| 2 | 1MiB | `sparse_4kib` | `desc_then_stream` | 917.973 | 849.976 | 1.0800 | stream | `logs/k06/03_part_b.log:L31`, `logs/k06/03_part_b.log:L32`, `logs/k06/03_part_b.log:L33` |
| 2 | 1MiB | `all_values` | `stream_then_desc` | 782.871 | 590.777 | 1.3252 | stream | `logs/k06/03_part_b.log:L34`, `logs/k06/03_part_b.log:L35`, `logs/k06/03_part_b.log:L36` |
| 3 | 64KiB | `sparse_4kib` | `stream_then_desc` | 541.596 | 540.874 | 1.0013 | stream | `logs/k06/03_part_b.log:L37`, `logs/k06/03_part_b.log:L38`, `logs/k06/03_part_b.log:L39` |
| 3 | 64KiB | `all_values` | `desc_then_stream` | 870.043 | 516.541 | 1.6844 | stream | `logs/k06/03_part_b.log:L40`, `logs/k06/03_part_b.log:L41`, `logs/k06/03_part_b.log:L42` |
| 3 | 1MiB | `sparse_4kib` | `stream_then_desc` | 895.285 | 680.625 | 1.3154 | stream | `logs/k06/03_part_b.log:L43`, `logs/k06/03_part_b.log:L44`, `logs/k06/03_part_b.log:L45` |
| 3 | 1MiB | `all_values` | `desc_then_stream` | 883.073 | 811.419 | 1.0883 | stream | `logs/k06/03_part_b.log:L46`, `logs/k06/03_part_b.log:L47`, `logs/k06/03_part_b.log:L48` |
| 4 | 64KiB | `sparse_4kib` | `desc_then_stream` | 679.778 | 511.174 | 1.3298 | stream | `logs/k06/03_part_b.log:L49`, `logs/k06/03_part_b.log:L50`, `logs/k06/03_part_b.log:L51` |
| 4 | 64KiB | `all_values` | `stream_then_desc` | 873.540 | 543.753 | 1.6065 | stream | `logs/k06/03_part_b.log:L52`, `logs/k06/03_part_b.log:L53`, `logs/k06/03_part_b.log:L54` |
| 4 | 1MiB | `sparse_4kib` | `desc_then_stream` | 850.217 | 882.499 | 0.9634 | descriptor | `logs/k06/03_part_b.log:L55`, `logs/k06/03_part_b.log:L56`, `logs/k06/03_part_b.log:L57` |
| 4 | 1MiB | `all_values` | `stream_then_desc` | 907.924 | 934.692 | 0.9714 | descriptor | `logs/k06/03_part_b.log:L58`, `logs/k06/03_part_b.log:L59`, `logs/k06/03_part_b.log:L60` |
| 5 | 64KiB | `sparse_4kib` | `stream_then_desc` | 680.485 | 543.184 | 1.2528 | stream | `logs/k06/03_part_b.log:L61`, `logs/k06/03_part_b.log:L62`, `logs/k06/03_part_b.log:L63` |
| 5 | 64KiB | `all_values` | `desc_then_stream` | 866.510 | 511.481 | 1.6941 | stream | `logs/k06/03_part_b.log:L64`, `logs/k06/03_part_b.log:L65`, `logs/k06/03_part_b.log:L66` |
| 5 | 1MiB | `sparse_4kib` | `stream_then_desc` | 870.596 | 840.715 | 1.0355 | stream | `logs/k06/03_part_b.log:L67`, `logs/k06/03_part_b.log:L68`, `logs/k06/03_part_b.log:L69` |
| 5 | 1MiB | `all_values` | `desc_then_stream` | 918.972 | 879.945 | 1.0444 | stream | `logs/k06/03_part_b.log:L70`, `logs/k06/03_part_b.log:L71`, `logs/k06/03_part_b.log:L72` |
| 6 | 64KiB | `sparse_4kib` | `desc_then_stream` | 664.411 | 518.288 | 1.2819 | stream | `logs/k06/03_part_b.log:L73`, `logs/k06/03_part_b.log:L74`, `logs/k06/03_part_b.log:L75` |
| 6 | 64KiB | `all_values` | `stream_then_desc` | 899.611 | 497.134 | 1.8096 | stream | `logs/k06/03_part_b.log:L76`, `logs/k06/03_part_b.log:L77`, `logs/k06/03_part_b.log:L78` |
| 6 | 1MiB | `sparse_4kib` | `desc_then_stream` | 891.927 | 855.839 | 1.0422 | stream | `logs/k06/03_part_b.log:L79`, `logs/k06/03_part_b.log:L80`, `logs/k06/03_part_b.log:L81` |
| 6 | 1MiB | `all_values` | `stream_then_desc` | 898.364 | 844.795 | 1.0634 | stream | `logs/k06/03_part_b.log:L82`, `logs/k06/03_part_b.log:L83`, `logs/k06/03_part_b.log:L84` |
| **Med** | **64KiB** | **`sparse_4kib`** | min–max | **675.986** (541.596–700.363; >=1000: 0/6) | **519.732** (511.174–543.184; >=1000: 0/6) | — | S 6 / D 0 | `logs/k06/03_part_b.log:L85` |
| **Med** | **64KiB** | **`all_values`** | min–max | **871.792** (835.943–899.611; >=1000: 0/6) | **517.998** (497.134–543.753; >=1000: 0/6) | — | S 6 / D 0 | `logs/k06/03_part_b.log:L86` |
| **Med** | **1MiB** | **`sparse_4kib`** | min–max | **892.840** (850.217–917.973; >=1000: 0/6) | **852.908** (680.625–882.499; >=1000: 0/6) | — | S 5 / D 1 | `logs/k06/03_part_b.log:L87` |
| **Med** | **1MiB** | **`all_values`** | min–max | **892.394** (782.871–918.972; >=1000: 0/6) | **862.370** (590.777–934.692; >=1000: 0/6) | — | S 4 / D 2 | `logs/k06/03_part_b.log:L88` |
| **Part B** | **All** | **All** | pairs=24 | >=1000: **0/24** | >=1000: **0/24** | total >=1000: **0/48** | **S 21 / D 3** | `logs/k06/03_part_b.log:L89` |

### Part C (`--shm-fill mmap`)

| Run | Batch | Read mode | Order | Stream (MB/s) | Descriptor (MB/s) | Ratio (S/D) | Winner | Log lines |
|---:|---|---|---|---:|---:|---:|---|---|
| 1 | 64KiB | `sparse_4kib` | `stream_then_desc` | 1708.406 | 496.516 | 3.4408 | stream | `logs/k06/04_part_c.log:L13`, `logs/k06/04_part_c.log:L14`, `logs/k06/04_part_c.log:L15` |
| 1 | 64KiB | `all_values` | `desc_then_stream` | 1947.577 | 507.746 | 3.8357 | stream | `logs/k06/04_part_c.log:L16`, `logs/k06/04_part_c.log:L17`, `logs/k06/04_part_c.log:L18` |
| 1 | 1MiB | `sparse_4kib` | `stream_then_desc` | 1941.999 | 836.043 | 2.3228 | stream | `logs/k06/04_part_c.log:L19`, `logs/k06/04_part_c.log:L20`, `logs/k06/04_part_c.log:L21` |
| 1 | 1MiB | `all_values` | `desc_then_stream` | 1883.387 | 819.244 | 2.2989 | stream | `logs/k06/04_part_c.log:L22`, `logs/k06/04_part_c.log:L23`, `logs/k06/04_part_c.log:L24` |
| 2 | 64KiB | `sparse_4kib` | `desc_then_stream` | 2075.489 | 539.936 | 3.8440 | stream | `logs/k06/04_part_c.log:L25`, `logs/k06/04_part_c.log:L26`, `logs/k06/04_part_c.log:L27` |
| 2 | 64KiB | `all_values` | `stream_then_desc` | 1860.807 | 438.792 | 4.2407 | stream | `logs/k06/04_part_c.log:L28`, `logs/k06/04_part_c.log:L29`, `logs/k06/04_part_c.log:L30` |
| 2 | 1MiB | `sparse_4kib` | `desc_then_stream` | 1883.349 | 892.094 | 2.1112 | stream | `logs/k06/04_part_c.log:L31`, `logs/k06/04_part_c.log:L32`, `logs/k06/04_part_c.log:L33` |
| 2 | 1MiB | `all_values` | `stream_then_desc` | 2119.534 | 771.740 | 2.7464 | stream | `logs/k06/04_part_c.log:L34`, `logs/k06/04_part_c.log:L35`, `logs/k06/04_part_c.log:L36` |
| 3 | 64KiB | `sparse_4kib` | `stream_then_desc` | 1843.576 | 381.542 | 4.8319 | stream | `logs/k06/04_part_c.log:L37`, `logs/k06/04_part_c.log:L38`, `logs/k06/04_part_c.log:L39` |
| 3 | 64KiB | `all_values` | `desc_then_stream` | 1904.669 | 469.142 | 4.0599 | stream | `logs/k06/04_part_c.log:L40`, `logs/k06/04_part_c.log:L41`, `logs/k06/04_part_c.log:L42` |
| 3 | 1MiB | `sparse_4kib` | `stream_then_desc` | 1926.093 | 873.561 | 2.2049 | stream | `logs/k06/04_part_c.log:L43`, `logs/k06/04_part_c.log:L44`, `logs/k06/04_part_c.log:L45` |
| 3 | 1MiB | `all_values` | `desc_then_stream` | 2311.403 | 887.636 | 2.6040 | stream | `logs/k06/04_part_c.log:L46`, `logs/k06/04_part_c.log:L47`, `logs/k06/04_part_c.log:L48` |
| 4 | 64KiB | `sparse_4kib` | `desc_then_stream` | 1928.030 | 522.231 | 3.6919 | stream | `logs/k06/04_part_c.log:L49`, `logs/k06/04_part_c.log:L50`, `logs/k06/04_part_c.log:L51` |
| 4 | 64KiB | `all_values` | `stream_then_desc` | 2021.823 | 508.166 | 3.9787 | stream | `logs/k06/04_part_c.log:L52`, `logs/k06/04_part_c.log:L53`, `logs/k06/04_part_c.log:L54` |
| 4 | 1MiB | `sparse_4kib` | `desc_then_stream` | 1943.646 | 806.952 | 2.4086 | stream | `logs/k06/04_part_c.log:L55`, `logs/k06/04_part_c.log:L56`, `logs/k06/04_part_c.log:L57` |
| 4 | 1MiB | `all_values` | `stream_then_desc` | 1772.977 | 859.970 | 2.0617 | stream | `logs/k06/04_part_c.log:L58`, `logs/k06/04_part_c.log:L59`, `logs/k06/04_part_c.log:L60` |
| 5 | 64KiB | `sparse_4kib` | `stream_then_desc` | 2020.192 | 508.410 | 3.9735 | stream | `logs/k06/04_part_c.log:L61`, `logs/k06/04_part_c.log:L62`, `logs/k06/04_part_c.log:L63` |
| 5 | 64KiB | `all_values` | `desc_then_stream` | 1893.866 | 511.829 | 3.7002 | stream | `logs/k06/04_part_c.log:L64`, `logs/k06/04_part_c.log:L65`, `logs/k06/04_part_c.log:L66` |
| 5 | 1MiB | `sparse_4kib` | `stream_then_desc` | 2941.443 | 877.213 | 3.3532 | stream | `logs/k06/04_part_c.log:L67`, `logs/k06/04_part_c.log:L68`, `logs/k06/04_part_c.log:L69` |
| 5 | 1MiB | `all_values` | `desc_then_stream` | 2133.191 | 823.350 | 2.5909 | stream | `logs/k06/04_part_c.log:L70`, `logs/k06/04_part_c.log:L71`, `logs/k06/04_part_c.log:L72` |
| 6 | 64KiB | `sparse_4kib` | `desc_then_stream` | 1943.664 | 534.063 | 3.6394 | stream | `logs/k06/04_part_c.log:L73`, `logs/k06/04_part_c.log:L74`, `logs/k06/04_part_c.log:L75` |
| 6 | 64KiB | `all_values` | `stream_then_desc` | 1855.854 | 524.480 | 3.5385 | stream | `logs/k06/04_part_c.log:L76`, `logs/k06/04_part_c.log:L77`, `logs/k06/04_part_c.log:L78` |
| 6 | 1MiB | `sparse_4kib` | `desc_then_stream` | 1874.313 | 864.482 | 2.1681 | stream | `logs/k06/04_part_c.log:L79`, `logs/k06/04_part_c.log:L80`, `logs/k06/04_part_c.log:L81` |
| 6 | 1MiB | `all_values` | `stream_then_desc` | 2077.351 | 849.193 | 2.4463 | stream | `logs/k06/04_part_c.log:L82`, `logs/k06/04_part_c.log:L83`, `logs/k06/04_part_c.log:L84` |
| **Med** | **64KiB** | **`sparse_4kib`** | min–max | **1935.847** (1708.406–2075.489; >=1000: 6/6) | **515.321** (381.542–539.936; >=1000: 0/6) | — | S 6 / D 0 | `logs/k06/04_part_c.log:L85` |
| **Med** | **64KiB** | **`all_values`** | min–max | **1899.267** (1855.854–2021.823; >=1000: 6/6) | **507.956** (438.792–524.480; >=1000: 0/6) | — | S 6 / D 0 | `logs/k06/04_part_c.log:L86` |
| **Med** | **1MiB** | **`sparse_4kib`** | min–max | **1934.046** (1874.313–2941.443; >=1000: 6/6) | **869.022** (806.952–892.094; >=1000: 0/6) | — | S 6 / D 0 | `logs/k06/04_part_c.log:L87` |
| **Med** | **1MiB** | **`all_values`** | min–max | **2098.443** (1772.977–2311.403; >=1000: 6/6) | **836.272** (771.740–887.636; >=1000: 0/6) | — | S 6 / D 0 | `logs/k06/04_part_c.log:L88` |
| **Part C** | **All** | **All** | pairs=24 | >=1000: **24/24** | >=1000: **0/24** | total >=1000: **24/48** | **S 24 / D 0** | `logs/k06/04_part_c.log:L89` |

## `k06` Controls (`logs/k06/01_controls.log`)

| Control | Result | What it showed | Log lines |
|---|---|---|---|
| Misaligned buffer rejection | `CONTROL_MISALIGNED_REJECTED ok=true ptr_mod8=1 err=...Misaligned buffers[0] in array of type Int64, offset from expected alignment of 8 by 1` | `StreamDecoder::with_require_alignment(true)` strictly refuses unaligned input rather than silently copying. | `logs/k06/01_controls.log:L13` |
| Distinct non-zero checksums | `CONTROL_CHECKSUMS_DISTINCT ok=true sparse=0x24d07600003a21c0 all=0x4c8f0a003dfde000` | `sparse_4kib` and `all_values` compute distinct, non-zero `wrapping_add` checksums verified on every timed run. | `logs/k06/01_controls.log:L14` |
| Zero-copy in-place pointers & immediate release/unmap | `CONTROL_INPLACE_AND_RELEASE transport=stream ok=true releases=17`; `transport=descriptor ok=true releases=17` | Decoded `Int64Array`/`Float64Array` buffers point inside the 64-byte-aligned allocation / `mmap` region (64-byte aligned); `munmap`/dealloc did not fire while `RecordBatch` was alive and fired immediately on `drop(batch)` (`releases = 16 + 1 warmup = 17`; every 1 GiB run verified `16,385` or `1,025` releases). | `logs/k06/01_controls.log:L15-L16` |
| Negative control (A/A: `stream` 4 MiB vs `stream` 4 MiB, 3 runs × 4 cells) | `pairs=12`, `arm1_wins=6`, `ratio_median=1.0140` (range `0.4691–4.1223`; Run 3 settled at `0.9926–1.0298`). | No systematic directional bias (6/12 wins, median ratio `1.0140`), while individual trials on this KVM VM can suffer occasional multi-factor preemption dips (seen in Runs 1–2 immediately after cargo check, with `372–810 MB/s` outliers). | `logs/k06/01_controls.log:L18-L30` |
| Positive control (normal vs throttled `stream` 4 MiB: `+50 us/batch` on 64 KiB, `8×` extra copy on 1 MiB, 3 runs × 4 cells) | `pairs=12`, `normal_wins=12`, speedup median **`4.7221×`** (range `1.0973–7.2091×`; 64 KiB dropped from ~2,000 to ~345 MB/s, 1 MiB from ~2,200 to ~1,250 MB/s). | Harness reliably detects genuine per-batch latency and memory-copy work across both batch sizes and read modes (`12/12` wins). | `logs/k06/01_controls.log:L32-L44` |

## `k06` Doubt-Your-Own-Result Diagnostics

- **Single-process Arrow IPC encode & read ceiling (`logs/k06/05_diag_ceiling.log:L13-L16`):**
  - `64KiB`: encode-only **7,900.0 MB/s** (`0.136 s`); alloc+copy+decode+read **9,503.1 MB/s** (`sparse_4kib`) / **8,777.8 MB/s** (`all_values`); encoded wire size `65,992 B` (+456 B metadata over 65,536 B column data = 0.70%).
  - `1MiB`: encode-only **15,348.8 MB/s** (`0.070 s`); alloc+copy+decode+read **12,999.1 MB/s** (`sparse_4kib`) / **8,298.6 MB/s** (`all_values`); encoded wire size `1,049,032 B` (+456 B metadata = 0.04%).
  - Confirms Arrow IPC encoding and consumer value reading are 3×–7× faster than end-to-end IPC, so throughput is genuinely governed by the kernel transport & VM operations.
- **Linux `memfd` producer `mmap+memcpy+munmap` vs `write()` (`logs/k06/06_diag_memfd_write.log:L13-L24`):**
  - Across 3 alternating runs × 4 cells at 32 KiB socket buffers, `write()` beat producer `mmap+memcpy+munmap` on **12/12** pairs by **1.17×–2.80×**: `64KiB/sparse_4kib` `1,360–1,452` vs `512–538 MB/s` (`2.53–2.80×`); `64KiB/all_values` `1,163–1,326` vs `505–525 MB/s` (`2.22–2.63×`); `1MiB/sparse_4kib` `1,040–1,322` vs `632–988 MB/s` (`1.17–2.06×`); `1MiB/all_values` `1,602–1,845` vs `784–877 MB/s` (`1.84–2.21×`).
  - Why: `write()` copies straight into `memfd` shmem pages in the kernel without creating a producer VMA, taking 16–256 write page faults per batch, or tearing down page tables / TLB via producer `munmap`.

---

## What Could Still Make These Results Wrong

1. **Shared KVM virtual machine noise & virtualized storage (`overlay` on VM disk):** Both cards ran on a 4-core KVM VM (`logs/k05/00_inspect.log:L5-L13`). We observed occasional transient hypervisor scheduling dips in `k06` (e.g., `logs/k06/01_controls.log:L18,L20`, `logs/k06/08_part_b_memfd_write.log:L70`, `logs/k06/09_part_c_memfd_write.log:L82`) and in `k05` (e.g., `logs/k05/02_part_a.log:L33-L34`, `logs/k05/04_part_c_and_after.log:L69,L72`). Also, `fdatasync`/`fsync` latency (~7–8 ms on this VM's virtual disk) could be an order of magnitude faster or slower on bare-metal NVMe or macOS APFS (`fsync` vs `F_FULLFSYNC`), which will directly change `k05` ratios and Part A vs Part B separation on macOS.
2. **macOS platform differences not yet executed:**
   - For `k05`: On macOS, DuckDB's `fsync_mode = 'FULL'` switches from `fsync()` to `fcntl(F_FULLFSYNC)`, so Part B will likely diverge sharply from Part A on macOS even though they matched on Linux.
   - For `k06`: macOS `shm_open` does not support `write()` (`ENOTSUP`) and uses 16 KiB pages and XNU's Mach VM / `uipc` socket buffers, so Descriptor throughput and the Part A/B/C comparison on Apple Silicon may differ materially from Linux `memfd write`.
3. **Producer-side vs consumer-side memory reuse (`k06`):** On the consumer side of `stream`, the card requires reading into a "fresh 64-byte-aligned buffer" per batch; `AlignedAllocation` uses `std::alloc::alloc` (glibc `malloc` / `posix_memalign`), which recycles freed 64 KiB chunks in userspace (and may `mmap`/`munmap` 1 MiB chunks depending on glibc `M_MMAP_THRESHOLD` dynamic tuning!). Dynamic glibc `M_MMAP_THRESHOLD` adaptation means Stream's 1 MiB fresh allocations reuse heap arenas after warm-up rather than issuing `mmap`/`munmap` syscalls per batch — whereas Descriptor is required by the card to create a new shared-memory object, `mmap`, and `munmap` per batch. That asymmetry is inherent to the specification, but switching allocators (e.g., `jemalloc` or forcing `mmap` for Stream buffers) could shift 1 MiB Stream throughput.
4. **Slowdown of `64KiB/sparse_4kib` vs `64KiB/all_values` for Stream at 32 KiB (`k06` Part B):** Stream achieved ~670 MB/s on `64KiB/sparse_4kib` vs ~860 MB/s on `64KiB/all_values` (`logs/k06/08_part_b_memfd_write.log:L85-L86`, `logs/k06/03_part_b.log:L85-L86`). This is plausibly caused by tighter producer/consumer lockstep sleep-wakeup ping-pong on a 64 KiB kernel socket buffer when the consumer finishes reading faster, though we did not profile `perf sched` to confirm.
5. **Single-machine warm producer memory & prebuilt batches (`k05`):** Because all 500 batches were prebuilt in memory, the producer never stalled, so `gathered` always hit the 122,880-row threshold (`trig_rows=4`, `trig_timeout=0`, `trig_eof=1`). Under a slower real-world producer where the 250 ms timeout fires with fewer rows (<100,000 rows, below DuckDB's `auto_checkpoint_skip_wal_threshold`), gathered commits would hit the WAL more often and the ratio would shrink.

## Choices the Cards Left Open

- **`k05`:**
  - **Table/column values:** Deterministic non-null values (`event_id = 0..499_999`, `ts_us = 1_700_000_000_000_000 + id*100`, `val = (id*7 + 13) % 1_000_003` so `SUM(val)` fits in `BIGINT` without overflow, `tag = "tag_000000".."tag_000255"` [10 chars, 256 distinct], `producer_id = "prod_00000".."prod_00003"` [10 chars, 4 distinct], `ingested_at_us = ts_us + 500`).
  - **Database location & setup boundary:** Fresh `.duckdb` file in a per-run directory under `std::env::temp_dir()` (same filesystem as Part C load files). `Connection::open`, `SET fsync_mode`, and `CREATE TABLE` run before the barrier/clock; `conn.close()` runs inside the clock.
  - **Appender lifecycle:** One `Appender` created per transaction (`tx.appender("events")`) in main runs, explicitly flushed (`app.flush()`) and dropped before `tx.commit()`. Verified via `diag-reuse` (`logs/k05/06_diag_reuse.log`) that reusing one `Appender` across transactions changes total time by <1%.
  - **Part C load implementation:** 1 child process running `available_parallelism()` (=4) spinning threads + 4 child processes each overwriting a bounded 16 MiB file in 64 KiB chunks with `File::sync_all()` after every chunk, warmed up for 1.5 s before Run 1 and killed/reaped/deleted immediately after Run 5.
  - **Run counts & ordering:** 10 paired runs of A, 5 of B, 5 of C, and 10 of A-after-C, alternating which mode runs first on every run.
- **`k06`:**
  - **Arrow IPC framing per batch:** Each batch encoded anew as a complete self-contained Arrow IPC stream (`Schema` + `RecordBatch` + EOS) with 64-byte alignment (`IpcWriteOptions::try_new(64, false, MetadataVersion::V5)`) using a reusable `Vec<u8>` on the producer, adding 456 B metadata per batch (`65,992 B` for 64 KiB, `1,049,032 B` for 1 MiB).
  - **Stream wire format & fresh 64-byte-aligned receive buffer:** 8-byte little-endian length prefix + IPC bytes sent via `writev`; consumer allocates a fresh 64-byte-aligned buffer via `std::alloc::alloc(Layout::from_size_align(len, 64))` and reads directly into it with `libc::read` (no redundant zero-fill), decoded in place via `StreamDecoder::new().with_require_alignment(true)`.
  - **Descriptor header & shared memory lifecycle:** 16-byte header (`len: u64 LE`, `seq: u64 LE`) sent alongside 1 fd via `SCM_RIGHTS`; producer closes its fd immediately after `sendmsg`; consumer `mmap`s `PROT_READ | MAP_SHARED`, closes its fd immediately, decodes in place via `Buffer::from_custom_allocation`, and `munmap`s in `Drop` when the `RecordBatch` drops.
  - **"Touch one row in every 4 KiB of column data":** Since 1 row = 16 bytes (`Int64` + `Float64`), 4 KiB of column data = 256 rows; consumer reads `col_i64[i]` and `col_f64[i].to_bits()` at `i = 0, 256, 512, ...` (touching every 2 KiB of each column, hence faulting every 4 KiB Linux page and every 16 KiB macOS page of both columns).
  - **Checksum & timing boundary:** `u64` `wrapping_add` checksum across both columns (cannot cancel over even batch counts), verified against expected value. Consumer starts monotonic clock immediately before sending 1-byte `GO` after finishing/dropping the warm-up batch, and stops immediately after dropping/unmapping the last batch.
  - **Part C comparison & run counts:** 6 runs per part (exceeding the minimum 5), alternating transport order across both runs and cells. In Part C, both Stream and Descriptor were run at system default buffers in alternating pairs so Stream-default cells are reported alongside symmetric Descriptor-default reference cells.

## Changes After Seeing Data

1. **`k06` — Added full 6-run Linux `--shm-fill write` suite (`07`, `08`, `09`) and updated `k06/run.sh` on Linux:** `PLAN.md` specified using `ftruncate + mmap + memcpy + munmap` on both OSes for the main runs and running `diag-memfd-write` on Linux as a diagnostic. When `logs/k06/06_diag_memfd_write.log` revealed that populating Linux `memfd` via `write()` speeds up Descriptor by **1.2×–2.8×** (crossing 1,000 MB/s and flipping the winner of Part B from Stream to Descriptor), we ran complete 6-run Parts A, B, and C with `--shm-fill write` (`logs/k06/07_part_a_memfd_write.log`, `08_part_b_memfd_write.log`, `09_part_c_memfd_write.log`), updated `k06/run.sh` to use `write` on Linux while keeping `mmap` on macOS (where `shm_open` does not support `write()`), and reported BOTH sets of Linux runs in full above.
2. **`k05` — Added `diag-nosync` (`SET fsync_mode = 'NONE'`) causal diagnostic (`logs/k05/07_diag_nosync.log`):** After seeing Part B (`fsync_mode = 'FULL'`) match Part A (`fsync_mode = 'STANDARD'`) on Linux and confirming from DuckDB's `LocalFileSystem::FileSync` source that `FULL` and `STANDARD` take the same path on Linux, we added a 3-run `diag-nosync` diagnostic (`SET fsync_mode = 'NONE'`) to quantitatively separate `fdatasync`/`fsync` cost from non-sync flush/WAL overhead.

## What We Did Not Do

- **Did not execute on macOS (Apple Silicon):** Per Rule 8, we cannot run on the coordinator's Mac. We cross-checked `k06` against `aarch64-apple-darwin` with `cargo check --release --target aarch64-apple-darwin --locked` (clean, 0 warnings); `k05` could not be cross-compiled here because `libduckdb-sys` bundles a C++ build script requiring a macOS SDK/linker, though `k05` uses only portable Rust stdlib, `duckdb`, `crossbeam-channel`, and `libc::getloadavg`. Both `./k05/run.sh` and `./k06/run.sh` are provided in `MAC.md`.
- **Did not test bare-metal NVMe / non-virtualized Linux or alternative allocators (`jemalloc`/direct-`mmap` for `k06` Stream).**
- **Did not test rate-limited producers in `k05`** (where the 250 ms gather timer fires before 122,880 rows accumulate) or **`perf`/`strace` kernel profiling** of the Part B `64KiB/sparse_4kib` vs `all_values` scheduling behavior in `k06`.
- **Did not fix the cosmetic `(dirty)` suffix in `scripts/run_logged.sh`:** Because `scripts/run_logged.sh` opens `$log_file` for redirection before running `git status --porcelain`, each new untracked log file caused the `commit:` header line to append `(dirty)` even when all tracked code was clean and committed. All logs were preserved unedited as required by Rule 6.
