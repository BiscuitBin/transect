# Research: comparing the storage candidates

This comparison serves ticket 39 at commit `28538e7` (2026-12-08 UTC). It runs no measurements (section 6 describes one small check of SQLite's behaviour), edits no specification, and puts a recommendation to the maintainer rather than making a decision.

**Since this was written:** on 2026-12-08 the maintainer chose Layout 4 with DuckDB, not SQLite. Ticket 39's hand-back gives the reasons. The text below is as it was reviewed, before any question was put.

## Summary

This report compares four local-storage candidates (bundled DuckDB, bundled SQLite in WAL mode, plain JSON Lines files, and Apache Arrow IPC streams alongside Feather) and four process layouts (ticket 39's three, and one that combines two of them), using arm64 macOS and arm64 Linux runs in research files 34 to 37.

The recommendation for the maintainer is **Layout 4** (each process writes to its own location and pushes it while it lives, and the parent pushes what finished and killed tasks left) paired with **bundled SQLite** (`rusqlite`, WAL mode, `synchronous = NORMAL`) and an operating-system claim lock on each location.

The strongest reason for it is MVP simplicity: one ACID file handles time series, keyed-state upserts, late declarations, and purges with no thread of its own, fast kill recovery, no second DuckDB beside the host's, and manageable builds across decision 0007's targets, without IPC. Finished and killed tasks' stored rows can still be pushed if the disk survives and a parent comes back.

The strongest case against it is that eight concurrent SQLite tasks took 623.42 ms on macOS, the slowest of the four engines, for an unrecorded cause, uncompressed stores use three times the disk of compressed files, keyed-state upserts are unmeasured, and WAL mode cannot run on NFS or share a file with Python's `sqlite3`. Layout 4 also needs every task to reach the collector, stores stay unpushed if no parent comes back, and no limit yet covers all the stores together. It was never measured as a whole, and section 5.4 lists guarantees its design must still give.

---

## 1. Comparability check

All four sets (research 34 DuckDB, 35 SQLite, 36 plain file, and 37 Arrow) ran on 2026-12-08 (UTC) under `/tmp/transect-storage-timing.lock` and `caffeinate -ims`.

### What was alike across all four sets

- All four sets followed `STORAGE-MEASUREMENTS.md` using CPython `3.11.18`, PyO3 `0.30.1` (`abi3-py311`), maturin `1.16.0`, Rust `1.99.1` (`58cf8f9c3`), release builds (`opt-level = 3`), shared run counts (30, 5, 3, 1, 20, 5, 1, and 30 per control), linear 95th percentiles, and parent `ru_maxrss` in binary MiB (1,048,576 bytes).
- All macOS runs used the same Apple M5 Pro (`Mac17,9`, 18 CPUs, 65,536 MiB memory, mains power, macOS 26.4, Darwin 25.4.0, APFS, Apple clang 17.0.0).
- All Linux runs used `python:3.11-bookworm` arm64 (Debian 12, glibc 2.36, kernel `6.12.76-linuxkit`, gcc and c++ 12.2.0, 18 CPUs, 7,934 MiB memory, no cgroup limits, ext4 volume) at `sha256:44a0a52367a650db49c0a09d2ecf3abf3940061538a3ec6ae456ba251bd3b149`.
- All four verified the same 100,000-row `task-1` fixture (19.07 MiB, SHA-256 `4d878d843fe00e70676c8a8be78162de18b9626df37cc2b1111722a9fdc1df20`) and 300,000-row fixture (57.40 MiB, SHA-256 `24e53cdc388590f639a4ec7658facbb3261a0cb7d637adebce8e8dfc0357e2fd`).

### Differences that could move a conclusion

- **DuckDB syncs at kill level:** DuckDB (`STANDARD`) calls `fsync` per commit at level 1 while the others do not (SQLite still syncs at each checkpoint), so synced comparisons belong at level 2.
- **Power-loss directory syncs differed:** Plain file and Arrow synced the store directory, DuckDB synced none, and none synced the parent. On macOS, SQLite kept two plain `fsync` calls: its sync of the store directory, which never asks for a full flush, and its switch to WAL mode, which ran before `fullfsync` was turned on.
- **Power-loss runs show cost only:** On 2026-12-08, the maintainer accepted level 2 as synced-commit cost rather than proof of survival.
- **Linux syncs ran inside Docker:** Linux `fsync` calls lack proof of flushing the Mac's drive.
- **Parsed fixtures hid store memory:** Holding 100,000 or 300,000 parsed rows in Python masked store memory below parse peaks in all four sets.
- **DuckDB read-back was unindexed:** Measurement 5 ran 101 unindexed queries for DuckDB, giving an upper limit only.
- **DuckDB's Linux build used four jobs:** An 18-job build hit an out-of-memory kill of `cc1plus` in 7,934 MiB, so DuckDB rebuilt with four jobs (3.9 busy CPUs).
- **Killed-task opens timed different work:** Open timed log replay (DuckDB, SQLite), last-line parsing (plain file), warm schema reads (Arrow stream), and failure (Feather).
- **Pre-run host load varied:** DuckDB started at 13.07, 16.92, and 12.10 load on macOS (49 seconds after its failed build) versus 3.41 to 7.92 for the others, and 5.25, 9.37, and 10.23 on Linux versus 4.26 to 6.40.
- **One Linux control failed the 20% check:** Linux `write` control 95th percentiles spread 24.45% over minimum (Inferred container jitter), so Linux 95th percentiles of times are not comparable between candidates.
- **Feather writes its footer only on close:** `FileReader` failed all 20 killed stores per platform without custom fallback code.

### Minor differences

- Only ticket 34 logged the container digest in-run; tickets 35 to 37 checked it afterwards via Docker CLI.
- Child launchers differed: Python `Popen` on macOS and C `tinyspawn` on Linux (tickets 35 and 36), `python -S spawner.py` at 9.5 MiB peak (ticket 37), and the Python driver below every child peak (ticket 34).
- Settings read-back ran on run 0 only in ticket 34 Measurement 1 (3.6 to 6.0 ms, median shift at most 1.3 ms) and every Measurement 5 run (6.7 to 7.1 ms macOS, 8.7 to 10.9 ms Linux), every Measurement 1 run in tickets 35 and 36, and post-write in ticket 37.
- Ticket 34 piped commit positions inside Measurement 1 write, rebuilt `Appender` per commit, and ran two later replicates without controls.
- Ticket 35 added macOS WAL default, two Measurement 2 probes, incremental auto-vacuum, and `synchronous = 2` for its same-file test.
- Ticket 36 reran Measurement 4 without controls, probed Measurement 2 twice, and ran slow and killed socket tests once each.
- Ticket 37 ran controls before and after measurements and verified its 5-minute store via an untimed replay.
- Build timers left out the crate downloads in all four tickets, Measurement 2 probes met paused or paced writers, tickets 36 and 37 saw unexplained import jumps after 100,000-row parsing, tickets 35 and 36 omitted minor host strings, and ticket 35 abbreviated fixture hashes.

### Controls within 20%

All control medians (macOS within 4.29%, Linux within 18.27%) and all peaks (within 0.12%) agree within 20%. The macOS 95th percentiles agree too.

The Linux `write` control's 95th percentile does not. It spreads 24.45% over minimum, from SQLite's 109.04 ms to 135.7 ms in Arrow's pre-run batch. Arrow's post-run batch gave 124.7 ms, which is 14.36% over SQLite.

**Not comparable: Linux 95th percentiles.** No Linux 95th percentile of a time in Section 2 may be compared between candidates. Those figures are the ones in brackets in the Linux rows, and they are not marked one by one. No conclusion in this report rests on them. Ticket 39 also allows a rerun by the ticket that owns the measurement, if the maintainer asks for one.

#### Control measurements (100,000 rows, 30 runs; median and 95th percentile)

| Control | DuckDB | SQLite | Plain file | Arrow (before) |
| --- | --- | --- | --- | --- |
| macOS parse whole process (ms) | 109.8 (120.8) | 105.38 (108.75) | 109.9 (116.0) | 105.7 (115.3) |
| macOS parse peak memory (MiB) | 101.3 (101.5) | 101.33 (101.46) | 101.3 (101.5) | 101.3 (101.3) |
| macOS write whole process (ms) | 108.9 (117.1) | 110.91 (121.20) | 110.7 (115.7) | 110.1 (114.0) |
| macOS write peak memory (MiB) | 101.7 (102.1) | 101.74 (101.97) | 101.7 (102.0) | 101.7 (101.9) |
| Linux parse whole process (ms) | 111.6 (115.4) | 102.88 (112.98) | 110.3 (121.4) | 118.2 (124.0) |
| Linux parse peak memory (MiB) | 93.39 (93.39) | 93.39 (93.47) | 93.4 (93.5) | 93.5 (93.5) |
| Linux write whole process (ms) | 120.8 (126.6) | 107.13 (109.04) | 116.2 (119.5) | 126.7 (135.7) |
| Linux write peak memory (MiB) | 93.82 (93.82) | 93.82 (93.82) | 93.8 (93.8) | 93.8 (93.9) |

Arrow post-run controls (included below) were 108.7 (114.3) ms and 101.3 (101.5) MiB for macOS parse, 112.1 (123.1) ms and 101.7 (102.2) MiB for macOS write, 112.0 (116.7) ms and 93.5 (93.5) MiB for Linux parse, and 117.2 (124.7) ms and 93.8 (93.9) MiB for Linux write.

#### Control spread arithmetic

| Metric | Minimum | Maximum | Difference | (Max − Min) / Min | (Max − Min) / Max | Within 20%? |
| --- | --- | --- | --- | --- | --- | --- |
| macOS parse median (ms) | 105.38 (SQLite) | 109.9 (Plain) | 4.52 | 4.29% | 4.11% | Yes |
| macOS parse 95th percentile (ms) | 108.75 (SQLite) | 120.8 (DuckDB) | 12.05 | 11.08% | 9.98% | Yes |
| macOS write median (ms) | 108.9 (DuckDB) | 112.1 (Arrow after) | 3.20 | 2.94% | 2.85% | Yes |
| macOS write 95th percentile (ms) | 114.0 (Arrow before) | 123.1 (Arrow after) | 9.10 | 7.98% | 7.39% | Yes |
| macOS parse peak (MiB) | 101.3 (three) | 101.33 (SQLite) | 0.03 | 0.03% | 0.03% | Yes |
| macOS write peak (MiB) | 101.7 (three) | 101.74 (SQLite) | 0.04 | 0.04% | 0.04% | Yes |
| Linux parse median (ms) | 102.88 (SQLite) | 118.2 (Arrow before) | 15.32 | 14.89% | 12.96% | Yes |
| Linux parse 95th percentile (ms) | 112.98 (SQLite) | 124.0 (Arrow before) | 11.02 | 9.75% | 8.89% | Yes |
| Linux write median (ms) | 107.13 (SQLite) | 126.7 (Arrow before) | 19.57 | 18.27% | 15.45% | Yes |
| Linux write 95th percentile (ms) | 109.04 (SQLite) | 135.7 (Arrow before) | 26.66 | **24.45%** | 19.65% | **No** |
| Linux parse peak (MiB) | 93.39 (DuckDB, SQLite) | 93.5 (Arrow) | 0.11 | 0.12% | 0.12% | Yes |
| Linux write peak (MiB) | 93.8 (Plain, Arrow) | 93.82 (DuckDB, SQLite) | 0.02 | 0.02% | 0.02% | Yes |

### Cells marked "Not comparable" (for the coordinator)

1. Power-loss `Open (ms)` (Measurement 1, all four, both platforms): directory syncs differed. `Whole process (ms)` in the same tables, and the power-loss store sums in Section 3, include that open, so they are not comparable either.
2. Long-run memory (Measurement 3, all four, both platforms): parsed fixtures hid store memory.
3. Killed-task `Longest open (ms)` (Measurement 4, all four, both platforms): different recovery work was timed.
4. DuckDB read time (Measurement 5, both platforms): 101 unindexed queries gave an upper limit only (fixable by a rerun). Its whole-process time includes that read, and its peak memory comes from the same queries, so neither is comparable.
5. DuckDB Linux clean build (Measurement 6, Linux): four jobs after an 18-job out-of-memory kill in 7,934 MiB. Its share of the 45-minute limit is calculated from that build, so it is not comparable either.
6. Linux 95th percentiles of times (Section 2, all four): the Linux `write` control's 95th percentiles spread 24.45% over minimum, which fails ticket 39's 20% check.

DuckDB's kill-level timings stay unmarked because they measure its safe default.

---

## 2. Side-by-side measurements

Sizes use binary MiB (byte-only sizes in ticket 36 and small-batch totals in ticket 37 are divided by 1,048,576; all other figures are verbatim from research 34 to 37). Thirty-run cells show `median (95th percentile)`. The Linux 95th percentiles of times are not comparable between candidates (Section 1). Arrow means IPC stream; Feather appears separately.

### 2.1 Measurement 1: Short task

At kill level, **DuckDB (`STANDARD`) syncs every commit** and the others sync no commit. SQLite still syncs at each checkpoint. Synced comparisons therefore belong at power-loss level (and SQLite's macOS WAL default). In the power-loss tables, `Open (ms)` is marked "Not comparable" cell by cell, and a note above each table covers `Whole process (ms)`, which includes it.

#### 1 row, kill level (30 runs)

| Metric | DuckDB | SQLite | Plain file | Arrow |
| --- | --- | --- | --- | --- |
| macOS Import (ms) | 1.78 (1.92) | 0.79 (1.01) | 0.77 (0.89) | 0.693 (0.778) |
| macOS Open (ms) | 9.30 (9.83) | 0.83 (1.20) | 0.08 (0.10) | 0.114 (0.133) |
| macOS Write (ms) | 1.66 (1.87) | 0.06 (0.08) | 0.04 (0.24) | 0.038 (0.041) |
| macOS Close (ms) | 1.39 (1.57) | 0.32 (0.46) | 0.031 (0.045) | 0.039 (0.044) |
| macOS Whole process (ms) | 36.01 (39.00) | 24.73 (27.75) | 18.3 (22.2) | 17.1 (17.6) |
| macOS Peak memory (MiB) | 45.38 (45.54) | 21.89 (21.96) | 18.1 (18.3) | 19.0 (19.1) |
| Linux Import (ms) | 0.94 (1.03) | 0.21 (0.31) | 0.23 (0.28) | 0.230 (0.268) |
| Linux Open (ms) | 12.13 (13.32) | 2.50 (3.78) | 0.02 (0.03) | 0.049 (0.059) |
| Linux Write (ms) | 2.48 (3.31) | 0.03 (0.04) | 0.02 (0.02) | 0.026 (0.036) |
| Linux Close (ms) | 3.66 (4.55) | 1.00 (1.76) | 0.001 (0.001) | 0.004 (0.005) |
| Linux Whole process (ms) | 38.34 (42.66) | 16.39 (18.38) | 11.0 (11.4) | 10.2 (11.5) |
| Linux Peak memory (MiB) | 44.07 (44.20) | 13.12 (13.12) | 10.0 (10.0) | 10.9 (10.9) |

#### 1,000 rows, 1,000 per commit, kill level (30 runs)

| Metric | DuckDB | SQLite | Plain file | Arrow |
| --- | --- | --- | --- | --- |
| macOS Import (ms) | 1.79 (1.91) | 0.84 (1.03) | 0.75 (0.89) | 0.705 (0.779) |
| macOS Open (ms) | 9.22 (10.00) | 0.83 (0.97) | 0.07 (0.10) | 0.122 (0.136) |
| macOS Write (ms) | 2.45 (2.60) | 0.68 (0.84) | 0.37 (0.41) | 0.178 (0.199) |
| macOS Close (ms) | 1.58 (1.74) | 0.49 (0.61) | 0.065 (0.071) | 0.078 (0.333) |
| macOS Whole process (ms) | 37.71 (39.63) | 25.35 (28.70) | 19.1 (21.7) | 18.5 (20.0) |
| macOS Peak memory (MiB) | 46.95 (47.06) | 23.06 (23.12) | 19.2 (19.5) | 20.0 (20.2) |
| Linux Import (ms) | 0.94 (1.04) | 0.24 (0.32) | 0.26 (0.34) | 0.251 (0.372) |
| Linux Open (ms) | 11.92 (13.27) | 2.54 (3.99) | 0.02 (0.03) | 0.049 (0.066) |
| Linux Write (ms) | 3.71 (4.02) | 0.52 (0.56) | 0.36 (0.44) | 0.174 (0.204) |
| Linux Close (ms) | 3.94 (5.52) | 1.33 (2.70) | 0.001 (0.001) | 0.005 (0.006) |
| Linux Whole process (ms) | 40.44 (46.24) | 18.66 (21.42) | 12.5 (12.9) | 11.2 (12.6) |
| Linux Peak memory (MiB) | 45.92 (46.11) | 14.39 (14.39) | 11.1 (11.1) | 12.1 (12.1) |

#### 100,000 rows, 1,000 per commit, kill level (30 runs)

| Metric | DuckDB | SQLite | Plain file | Arrow |
| --- | --- | --- | --- | --- |
| macOS Import (ms) | 2.02 (2.24) | 0.98 (1.04) | 1.99 (2.18) | 1.95 (2.09) |
| macOS Open (ms) | 9.49 (10.34) | 1.16 (1.22) | 0.10 (0.14) | 0.127 (0.141) |
| macOS Write (ms) | 151.8 (166.2) | 68.84 (71.22) | 32.30 (35.43) | 12.5 (13.2) |
| macOS Close (ms) | 5.25 (6.00) | 3.28 (3.59) | 0.116 (0.161) | 0.082 (0.120) |
| macOS Whole process (ms) | 281.6 (305.1) | 185.03 (188.98) | 143.4 (155.0) | 118.5 (124.9) |
| macOS Peak memory (MiB) | 137.8 (140.2) | 104.74 (104.84) | 102.6 (102.7) | 103.0 (103.1) |
| Linux Import (ms) | 1.12 (1.24) | 0.34 (0.38) | 0.40 (0.43) | 1.58 (1.72) |
| Linux Open (ms) | 14.78 (16.39) | 7.82 (8.94) | 0.03 (0.03) | 0.057 (0.076) |
| Linux Write (ms) | 267.5 (284.4) | 63.42 (64.75) | 27.56 (29.81) | 11.0 (11.5) |
| Linux Close (ms) | 9.67 (10.72) | 3.89 (4.90) | 0.002 (0.003) | 0.009 (0.014) |
| Linux Whole process (ms) | 422.8 (438.0) | 179.57 (184.06) | 140.4 (145.0) | 129.5 (135.4) |
| Linux Peak memory (MiB) | 148.5 (150.3) | 95.96 (95.96) | 94.2 (94.2) | 94.4 (94.4) |

#### 1 row, power-loss level (30 runs)

Not comparable: `Whole process (ms)` in this table includes the `Open (ms)` that is not comparable.

| Metric | DuckDB | SQLite | Plain file | Arrow |
| --- | --- | --- | --- | --- |
| macOS Import (ms) | 1.81 (1.91) | 0.79 (0.85) | 0.77 (0.87) | 0.693 (0.742) |
| macOS Open (ms) | Not comparable: 16.64 (18.01) | Not comparable: 7.23 (10.61) | Not comparable: 3.92 (4.30) | Not comparable: 4.08 (7.09) |
| macOS Write (ms) | 4.84 (5.90) | 3.08 (4.03) | 4.05 (4.57) | 3.86 (3.98) |
| macOS Close (ms) | 12.00 (12.93) | 6.17 (7.20) | 0.008 (0.011) | 3.50 (4.05) |
| macOS Whole process (ms) | 58.36 (63.36) | 39.93 (43.85) | 25.9 (28.1) | 28.6 (32.1) |
| macOS Peak memory (MiB) | 45.46 (45.79) | 21.90 (21.97) | 18.0 (18.2) | 19.0 (19.1) |
| Linux Import (ms) | 0.95 (1.05) | 0.24 (0.25) | 0.22 (0.25) | 0.218 (0.248) |
| Linux Open (ms) | Not comparable: 12.39 (12.96) | Not comparable: 2.83 (3.59) | Not comparable: 0.61 (0.68) | Not comparable: 0.727 (1.29) |
| Linux Write (ms) | 2.51 (2.82) | 0.43 (1.36) | 0.55 (1.57) | 0.404 (1.30) |
| Linux Close (ms) | 3.95 (5.05) | 0.57 (1.26) | 0.002 (0.005) | 0.357 (1.23) |
| Linux Whole process (ms) | 39.66 (44.13) | 18.64 (20.13) | 12.4 (13.1) | 11.3 (14.7) |
| Linux Peak memory (MiB) | 44.04 (44.20) | 13.12 (13.12) | 10.0 (10.0) | 10.9 (10.9) |

#### 1,000 rows, 1,000 per commit, power-loss level (30 runs)

Not comparable: `Whole process (ms)` in this table includes the `Open (ms)` that is not comparable.

| Metric | DuckDB | SQLite | Plain file | Arrow |
| --- | --- | --- | --- | --- |
| macOS Import (ms) | 1.82 (1.97) | 0.85 (1.00) | 0.67 (0.77) | 0.714 (0.776) |
| macOS Open (ms) | Not comparable: 16.61 (18.05) | Not comparable: 7.28 (7.92) | Not comparable: 3.63 (4.14) | Not comparable: 4.00 (5.14) |
| macOS Write (ms) | 6.04 (6.13) | 4.04 (4.16) | 4.03 (4.15) | 3.92 (4.05) |
| macOS Close (ms) | 12.70 (13.06) | 4.17 (6.14) | 0.006 (0.011) | 3.85 (4.13) |
| macOS Whole process (ms) | 60.15 (63.32) | 39.91 (43.28) | 24.8 (27.1) | 29.8 (33.5) |
| macOS Peak memory (MiB) | 46.92 (47.31) | 23.04 (23.20) | 19.2 (19.5) | 20.0 (20.2) |
| Linux Import (ms) | 0.98 (1.14) | 0.21 (0.29) | 0.25 (0.38) | 0.299 (0.457) |
| Linux Open (ms) | Not comparable: 12.51 (14.87) | Not comparable: 2.93 (4.66) | Not comparable: 0.62 (0.74) | Not comparable: 0.947 (1.22) |
| Linux Write (ms) | 3.84 (4.90) | 1.12 (1.26) | 1.06 (1.35) | 1.05 (1.29) |
| Linux Close (ms) | 3.98 (5.31) | 0.77 (1.35) | 0.003 (0.004) | 0.408 (1.48) |
| Linux Whole process (ms) | 42.16 (48.62) | 18.79 (20.08) | 13.8 (14.7) | 14.5 (18.5) |
| Linux Peak memory (MiB) | 45.92 (46.11) | 14.39 (14.39) | 10.9 (10.9) | 12.1 (12.1) |

#### 100,000 rows, 1,000 per commit, power-loss level (30 runs)

Not comparable: `Whole process (ms)` in this table includes the `Open (ms)` that is not comparable.

| Metric | DuckDB | SQLite | Plain file | Arrow |
| --- | --- | --- | --- | --- |
| macOS Import (ms) | 1.97 (2.17) | 1.00 (1.06) | 2.05 (2.30) | 1.97 (2.08) |
| macOS Open (ms) | Not comparable: 16.68 (18.20) | Not comparable: 9.06 (14.96) | Not comparable: 4.32 (4.68) | Not comparable: 5.44 (6.25) |
| macOS Write (ms) | 555.3 (574.4) | 451.98 (465.95) | 400.00 (416.41) | 401.8 (405.7) |
| macOS Close (ms) | 16.90 (17.27) | 8.24 (9.61) | 0.011 (0.018) | 3.58 (4.13) |
| macOS Whole process (ms) | 705.6 (734.1) | 582.19 (602.37) | 519.0 (538.8) | 517.8 (522.8) |
| macOS Peak memory (MiB) | 138.5 (141.2) | 104.76 (104.87) | 102.5 (102.7) | 103.1 (103.2) |
| Linux Import (ms) | 1.10 (1.34) | 0.35 (0.42) | 0.41 (0.43) | 1.51 (1.77) |
| Linux Open (ms) | Not comparable: 14.88 (16.06) | Not comparable: 8.19 (9.45) | Not comparable: 3.01 (3.17) | Not comparable: 3.16 (5.22) |
| Linux Write (ms) | 271.2 (344.3) | 104.62 (154.77) | 90.40 (96.76) | 74.2 (90.5) |
| Linux Close (ms) | 9.71 (12.93) | 2.87 (4.85) | 0.005 (0.006) | 0.349 (0.988) |
| Linux Whole process (ms) | 422.1 (542.4) | 219.92 (274.24) | 204.5 (210.9) | 194.7 (220.3) |
| Linux Peak memory (MiB) | 148.6 (150.8) | 95.96 (95.97) | 94.2 (94.2) | 94.4 (94.4) |

#### 1,000 rows, 1 per commit, kill level (5 runs)

| Metric | DuckDB | SQLite | Plain file | Arrow |
| --- | --- | --- | --- | --- |
| macOS Import (ms) | 1.74 | 0.81 | 0.67 | 0.717 |
| macOS Open (ms) | 9.08 | 0.75 | 0.07 | 0.128 |
| macOS Write (ms) | 262.2 | 8.64 | 1.62 | 5.13 |
| macOS Close (ms) | 1.75 | 0.38 | 0.067 | 0.116 |
| macOS Whole process (ms) | 297.4 | 33.37 | 19.6 | 23.9 |
| macOS Peak memory (MiB) | 47.44 | 22.84 | 19.1 | 20.3 |
| Linux Import (ms) | 0.96 | 0.21 | 0.25 | 0.389 |
| Linux Open (ms) | 13.00 | 4.93 | 0.03 | 0.056 |
| Linux Write (ms) | 806.8 | 6.73 | 0.58 | 3.64 |
| Linux Close (ms) | 4.65 | 1.09 | 0.001 | 0.009 |
| Linux Whole process (ms) | 848.7 | 26.86 | 12.9 | 16.4 |
| Linux Peak memory (MiB) | 50.38 | 13.97 | 10.8 | 11.8 |

#### 1,000 rows, 1 per commit, power-loss level (5 runs)

Not comparable: `Whole process (ms)` in this table includes the `Open (ms)` that is not comparable.

| Metric | DuckDB | SQLite | Plain file | Arrow |
| --- | --- | --- | --- | --- |
| macOS Import (ms) | 1.89 | 0.86 | 0.70 | 0.697 |
| macOS Open (ms) | Not comparable: 16.76 | Not comparable: 8.78 | Not comparable: 4.21 | Not comparable: 5.40 |
| macOS Write (ms) | 4,153.0 | 3,343.13 | 3,246.93 | 3,322 |
| macOS Close (ms) | 12.88 | 4.75 | 0.010 | 3.13 |
| macOS Whole process (ms) | 4,206.9 | 3,379.49 | 3,271.0 | 3,354 |
| macOS Peak memory (MiB) | 47.80 | 22.95 | 19.0 | 20.1 |
| Linux Import (ms) | 0.89 | 0.24 | 0.34 | 0.297 |
| Linux Open (ms) | Not comparable: 11.92 | Not comparable: 5.47 | Not comparable: 0.62 | Not comparable: 0.907 |
| Linux Write (ms) | 757.7 | 573.03 | 349.25 | 446.9 |
| Linux Close (ms) | 4.27 | 0.74 | 0.005 | 0.349 |
| Linux Whole process (ms) | 793.6 | 593.98 | 362.5 | 461.6 |
| Linux Peak memory (MiB) | 49.95 | 13.97 | 10.8 | 11.8 |

#### 100,000 rows, 10,000 per commit, kill level (5 runs)

| Metric | DuckDB | SQLite | Plain file | Arrow |
| --- | --- | --- | --- | --- |
| macOS Import (ms) | 2.00 | 0.99 | 0.93 | 0.930 |
| macOS Open (ms) | 9.38 | 0.92 | 0.08 | 0.132 |
| macOS Write (ms) | 118.3 | 71.33 | 34.24 | 8.66 |
| macOS Close (ms) | 0.96 | 2.29 | 0.111 | 0.079 |
| macOS Whole process (ms) | 246.6 | 187.38 | 153.1 | 114.9 |
| macOS Peak memory (MiB) | 146.0 | 104.58 | 102.7 | 103.1 |
| Linux Import (ms) | 1.05 | 0.35 | 1.59 | 0.401 |
| Linux Open (ms) | 13.34 | 4.88 | 0.05 | 0.056 |
| Linux Write (ms) | 160.6 | 59.51 | 28.95 | 12.0 |
| Linux Close (ms) | 3.30 | 3.06 | 0.002 | 0.009 |
| Linux Whole process (ms) | 298.5 | 172.01 | 145.1 | 126.6 |
| Linux Peak memory (MiB) | 165.7 | 95.95 | 94.2 | 94.4 |

#### 100,000 rows, 10,000 per commit, power-loss level (5 runs)

Not comparable: `Whole process (ms)` in this table includes the `Open (ms)` that is not comparable.

| Metric | DuckDB | SQLite | Plain file | Arrow |
| --- | --- | --- | --- | --- |
| macOS Import (ms) | 1.96 | 0.97 | 1.01 | 0.928 |
| macOS Open (ms) | Not comparable: 18.48 | Not comparable: 8.96 | Not comparable: 4.51 | Not comparable: 5.47 |
| macOS Write (ms) | 178.1 | 142.38 | 75.83 | 55.3 |
| macOS Close (ms) | 1.01 | 6.74 | 0.010 | 3.15 |
| macOS Whole process (ms) | 312.1 | 270.41 | 197.1 | 171.4 |
| macOS Peak memory (MiB) | 147.1 | 104.77 | 102.6 | 103.0 |
| Linux Import (ms) | 1.08 | 0.34 | 1.48 | 0.380 |
| Linux Open (ms) | Not comparable: 14.20 | Not comparable: 5.47 | Not comparable: 2.98 | Not comparable: 0.782 |
| Linux Write (ms) | 163.9 | 62.74 | 47.06 | 25.8 |
| Linux Close (ms) | 3.08 | 1.86 | 0.005 | 0.248 |
| Linux Whole process (ms) | 303.4 | 174.74 | 166.0 | 143.3 |
| Linux Peak memory (MiB) | 163.5 | 95.95 | 94.2 | 94.4 |

#### 100,000 rows, 1,000 per commit, zstd, kill level (5 runs)

| Metric | DuckDB | SQLite | Plain file | Arrow |
| --- | --- | --- | --- | --- |
| macOS Import (ms) | None | None | 1.94 | 1.91 |
| macOS Open (ms) | None | None | 0.11 | 0.135 |
| macOS Write (ms) | None | None | 71.47 | 46.7 |
| macOS Close (ms) | None | None | 0.271 | 0.278 |
| macOS Whole process (ms) | None | None | 178.3 | 155.2 |
| macOS Peak memory (MiB) | None | None | 102.7 | 102.8 |
| Linux Import (ms) | None | None | 0.44 | 1.46 |
| Linux Open (ms) | None | None | 0.03 | 0.055 |
| Linux Write (ms) | None | None | 78.24 | 53.4 |
| Linux Close (ms) | None | None | 0.002 | 0.010 |
| Linux Whole process (ms) | None | None | 193.0 | 166.4 |
| Linux Peak memory (MiB) | None | None | 94.2 | 94.4 |

#### Threads and disk left after exit (identical across platforms and levels)

| Metric | DuckDB | SQLite | Plain file | Arrow |
| --- | --- | --- | --- | --- |
| Most threads while open (count) | 90 | 1 | 1 | 1 |
| Disk left: 1 row (MiB) | 0.51 | 0.008 | 0.0003 | 0.002 |
| Disk left: 1,000 rows, 1,000 per commit (MiB) | 0.51 | 0.180 | 0.279 | 0.18 |
| Disk left: 1,000 rows, 1 per commit (MiB) | 0.51 | 0.180 | 0.279 | 1.53 |
| Disk left: 100,000 rows, 1,000 per commit (MiB) | 5.76 | 17.19 | 27.94 | 17.81 |
| Disk left: 100,000 rows, 10,000 per commit (MiB) | 5.51 | 17.19 | 27.94 | 17.73 |
| Disk left: 100,000 rows, zstd (MiB) | None | None | 5.75 | 5.71 |

Before closing, SQLite's WAL peaked at 3.93 MiB (1,000 single-row commits) and 4.07 to 5.26 MiB plus 0.03 MiB `-shm` (100,000 rows), while DuckDB held 1.60 MiB (1,000 per commit) and 0 MiB (10,000 per commit).

#### Extra short-task variants (100,000 rows, 1,000 per commit, kill level, 5 runs)

| Metric | DuckDB capped (1 thread, 128 MiB) | DuckDB `append_row` | SQLite WAL default (macOS) | Arrow Feather (`FileWriter`) |
| --- | --- | --- | --- | --- |
| macOS Import (ms) | 1.96 | 1.99 | 0.98 | 1.85 |
| macOS Open (ms) | 9.13 | 9.42 | 1.00 | 0.124 |
| macOS Write (ms) | 134.5 | 167.5 | 72.57 | 13.6 |
| macOS Close (ms) | 5.17 | 5.19 | 2.94 | 0.119 |
| macOS Whole process (ms) | 263.7 | 297.0 | 187.94 | 123.0 |
| macOS Peak memory (MiB) | 137.0 | 137.3 | 104.78 | 102.9 |
| Linux Import (ms) | 1.08 | 1.08 | Same as power-loss | 1.42 |
| Linux Open (ms) | 16.07 | 14.56 | Same as power-loss | 0.058 |
| Linux Write (ms) | 229.1 | 271.3 | Same as power-loss | 10.5 |
| Linux Close (ms) | 8.38 | 9.10 | Same as power-loss | 0.018 |
| Linux Whole process (ms) | 376.8 | 415.7 | Same as power-loss | 121.7 |
| Linux Peak memory (MiB) | 134.2 | 146.9 | Same as power-loss | 94.2 |
| Most threads while open (count) | 73 | 90 | 1 | 1 |
| Disk left after exit (MiB) | 5.76 | 5.76 | 17.19 | 17.81 |

### 2.2 Measurement 2: Several tasks at once (3 runs, kill level) and second opener

| Metric | DuckDB | SQLite | Plain file | Arrow |
| --- | --- | --- | --- | --- |
| macOS 1 task (ms) | 283.8 | 183.99 | 138.1 | 122.3 |
| macOS 4 tasks (ms) | 307.4 | 303.83 | 169.8 | 161.8 |
| macOS 8 tasks (ms) | 353.3 | 623.42 | 194.6 | 231.0 |
| Linux 1 task (ms) | 394.0 | 177.62 | 136.7 | 127.1 |
| Linux 4 tasks (ms) | 537.0 | 253.44 | 162.6 | 147.3 |
| Linux 8 tasks (ms) | 657.6 | 304.36 | 195.2 | 157.2 |

At eight tasks, per-task writes climbed to 390–448 ms for SQLite macOS (111–152 ms Linux) and 70.9–96.9 ms for Arrow macOS (12.2–14.6 ms Linux) for unrecorded macOS causes; DuckDB kept 90 threads and peaked at 139.8, 141.0, and 142.8 MiB macOS (148.3, 151.3, and 151.4 MiB Linux).

#### Second process opening an active store (no added lock file)

| Attempt | DuckDB | SQLite | Plain file | Arrow |
| --- | --- | --- | --- | --- |
| Write during active writer or transaction | Refused: `Could not set lock on file` | `database is locked` after timeout | Create fails; append interleaves | Create fails; append breaks `StreamReader` |
| Write between transactions | Refused | Succeeds | Append succeeds | Append corrupts stream |
| Read-only | Refused: `Could not set lock on file` | Reads 1,000 committed rows | Reads committed lines | Reads 50,000 committed rows |

DuckDB refused writes in 4.65 ms macOS (3.41 ms Linux) and reads in 4.18 ms (2.91 ms Linux); SQLite timed out in 5,201 ms macOS (5,198 ms Linux; immediate at zero timeout); plain-file append interleaved 1,000 rows while reads saw 51,000 paused or 4,000 macOS and 3,000 Linux paced rows; Arrow's append was overwritten.

### 2.3 Measurement 3: Long-lived process (5 minutes, 1 commit per second, kill level)

| Metric | DuckDB | SQLite (`auto_vacuum` off) | Plain file (rotation) | Arrow (rotation) |
| --- | --- | --- | --- | --- |
| macOS Median commit (ms) | 1.74 | 0.63 | 0.495 | 0.199 |
| macOS Longest commit (ms) | 57.84 | 15.42 | 2.217 | 1.42 |
| Linux Median commit (ms) | 7.87 | 1.71 | 1.102 | 0.444 |
| Linux Longest commit (ms) | 88.66 | 16.03 | 3.973 | 3.38 |
| Disk stops growing? | Not settled | Yes (from commit 120) | Yes (file deletion) | Yes (after 60 seconds) |
| Disk, largest 30-second sample (MiB) | 21.28 | 17.52 | 16.82 | 10.87 |
| Disk, last sample (MiB) | 11.48 | 17.52 | 16.82 | 10.68 (after close) |
| macOS Memory settles? | Not comparable | Not comparable | Not comparable | Not comparable |
| Linux Memory settles? | Not comparable | Not comparable | Not comparable | Not comparable |

- The largest samples held 60,000 rows for DuckDB, SQLite and plain file, and 61,000 for Arrow. No 30-second sample caught a store just before a removal.
- Plain file's size was also recorded after every commit. The most was 20,284,663 bytes (19.34 MiB), and the other three have no such figure.
- DuckDB sampled 9.51 MiB main plus 11.77 MiB log (8.01 MiB closed; calculated peak about 25.6 MiB); capped runs took 1.60 and 55.27 ms macOS (6.79 and 79.48 ms Linux).
- SQLite ended at 12.05 MiB main plus 5.44 MiB WAL; incremental auto-vacuum ran 0.67 and 25.71 ms macOS (1.80 and 19.53 ms Linux), ending at 10.34 MiB main plus 5.51 MiB WAL.
- Arrow allocated 12.54 MiB macOS and 10.88 MiB Linux at 61,000 rows (12.29 and 10.70 MiB at 60,000 rows; calculated 70,000-row peak about 12.5 MiB data and 14.3 MiB allocated macOS).
- While parsing 300,000 rows, before commit 1, the runs peaked between 264.3 and 277.7 MiB, DuckDB's capped runs included. Only DuckDB's default run on Linux later went above its parsing peak, from 266.9 to 269.8 MiB.

### 2.4 Measurement 4: Killed task (20 `SIGKILL` runs per platform, kill level)

| Metric | DuckDB | SQLite | Plain file | Arrow |
| --- | --- | --- | --- | --- |
| macOS Stores opened | 20 of 20 | 20 of 20 | 20 of 20 | 20 of 20 |
| macOS Held every row told | 20 of 20 | 20 of 20 | 20 of 20 | 20 of 20 |
| macOS Longest open (ms) | Not comparable: 32.81 | Not comparable: 1.54 | Not comparable: 0.109 | Not comparable: 0.073 |
| macOS Torn or partial tail | 0 of 20 | 0 of 20 | 0 of 20 | 12 of 20 |
| Linux Stores opened | 20 of 20 | 20 of 20 | 20 of 20 | 20 of 20 |
| Linux Held every row told | 20 of 20 | 20 of 20 | 20 of 20 | 20 of 20 |
| Linux Longest open (ms) | Not comparable: 49.62 | Not comparable: 1.36 | Not comparable: 0.088 | Not comparable: 0.053 |
| Linux Torn or partial tail | 0 of 20 | 0 of 20 | 3 of 20 | 0 of 20 |

Plain file's 3 torn Linux kills left 81, 83, and 124 torn bytes after 347 to 757 partial rows (full read 44.1 ms macOS, 40.5 ms Linux); Arrow's full read took 2.27 and 4.06 ms.

#### Arrow Feather after `SIGKILL` (ticket 37, 20 kills per platform)

| Metric | Feather via `FileReader` | Feather via custom `StreamReader` past 64-byte header |
| --- | --- | --- |
| macOS Opened and recovered | 0 of 20 | 20 of 20 |
| macOS Longest open (ms) | Not comparable: 0.062 | Not comparable: 0.092 |
| macOS Longest full read (ms) | Failed | 2.01 |
| Linux Opened and recovered | 0 of 20 | 20 of 20 |
| Linux Longest open (ms) | Not comparable: 0.014 | Not comparable: 0.061 |
| Linux Longest full read (ms) | Failed | 3.63 |

Custom Feather recovery hit 4 trailing errors on macOS and 1 on Linux while keeping every committed row.

### 2.5 Measurement 5: Reading 100,000 rows for a push (5 runs; medians)

DuckDB ran 101 unindexed queries (upper limit only), and its peak memory comes from those same queries, so that memory is not comparable. Its whole-process time includes that read, open (5.73 and 8.38 ms), and settings read-back (6.7 to 7.1 and 8.7 to 10.9 ms).

| Metric | DuckDB | SQLite | Plain file | Arrow |
| --- | --- | --- | --- | --- |
| macOS uncompressed — Read (ms) | Not comparable: 225.8 (upper limit; 101 unindexed queries) | 25.82 | 38.02 | 11.8 |
| macOS uncompressed — Whole process (ms) | Not comparable: 264.6 (includes the read) | 46.55 | 55.5 | 30.3 |
| macOS uncompressed — Peak memory (MiB) | Not comparable: 58.70 | 24.05 | 18.7 | 19.6 |
| Linux uncompressed — Read (ms) | Not comparable: 359.8 (upper limit; 101 unindexed queries) | 31.42 | 42.49 | 13.7 |
| Linux uncompressed — Whole process (ms) | Not comparable: 405.6 (includes the read) | 45.89 | 53.7 | 23.8 |
| Linux uncompressed — Peak memory (MiB) | Not comparable: 97.50 | 15.22 | 10.3 | 11.4 |
| macOS zstd — Read (ms) | None | None | 49.20 | 23.6 |
| macOS zstd — Whole process (ms) | None | None | 66.5 | 41.5 |
| macOS zstd — Peak memory (MiB) | None | None | 19.1 | 20.1 |
| Linux zstd — Read (ms) | None | None | 49.34 | 25.8 |
| Linux zstd — Whole process (ms) | None | None | 60.4 | 36.1 |
| Linux zstd — Peak memory (MiB) | None | None | 11.1 | 11.7 |

### 2.6 Measurement 6: Build cost (once per platform)

| Metric | DuckDB | SQLite | Plain file (with zstd) | Arrow (with zstd) |
| --- | --- | --- | --- | --- |
| macOS Clean build (ms) | 87,587 | 13,522 | 7,784 | 15,574 |
| macOS Share of 45-minute CI limit | 3.2% | 0.50% | 0.3% | 0.6% |
| macOS Wheel size (MiB) | 18.99 | 1.21 | 0.62 | 1.30 |
| macOS New crates used on this target (count) | 86 | 13 | Not reported | 35 |
| Linux Clean build (ms) | Not comparable: 396,655 (4 jobs after 18-job out-of-memory kill) | 24,992 | 6,504 | 14,093 |
| Linux Share of 45-minute CI limit | Not comparable: 14.7% (from the 4-job build) | 0.93% | 0.2% | 0.5% |
| Linux Wheel size (MiB) | 20.89 | 1.33 | 0.76 | 1.55 |
| Linux New crates used on this target (count) | 85 | 13 | Not reported | 34 |
| New crates in the whole lockfile (count) | Not reported | 17 | 17 | 60 |

- DuckDB's 86 and 85 are read as counts for one target, because they differ by platform (Inferred). Compare them with the other target counts, not with the lockfile counts.
- The shares of the 45-minute limit come from small modules built on an 18-CPU Mac. They do not predict a release build's time.
- Unpacked DuckDB modules weighed 64.1 MiB macOS and 63.0 MiB Linux, with 39 macOS and 38 Linux crates via mandatory `arrow` (of 91 and 90 beyond `pyo3`).
- SQLite compiled 13 new crates, plain file used 7 without zstd (10 for zstd), and Arrow compiled 35 macOS and 34 Linux (8 for zstd, plus two `syn` versions warning `deny.toml`).
- Difficult decision 0007 targets are both musl targets, `aarch64` C++17 cross-compilation, and deprecated `x86_64` macOS for DuckDB; musl and `aarch64` Linux (skipped by `rusqlite` CI) for SQLite; and none without zstd for plain file or Arrow (zstd adds C cross-compilation).

### 2.7 Ticket-specific extra measurements ("Also measure")

- **Two DuckDBs (ticket 34):** Beside `duckdb 1.2.2` and `1.5.6` on separate files, all 24 runs on each platform passed (`nm` macOS: `_PyInit__duckbench` only; Linux `LD_DEBUG`: zero cross-binds), peaking with the fixture at 169.0 and 169.2 MiB macOS and 219.3 and 219.4 MiB Linux with 110 threads beside `1.2.2` (173.4 and 173.6 MiB macOS, 264.5 and 263.7 MiB Linux, 127 threads beside `1.5.6`).
- **Two SQLites (ticket 35):** Separate files coexisted with Python `sqlite3` (`3.53.1` macOS, `3.40.1` Linux; macOS `nm`: `_PyInit_sqlite_spike` only; Linux unchecked), while on the same file, closing one copy's connection deleted `-wal` and `-shm`, let another process write during an open transaction, and silently lost that process's row 202, in all 4 cases on each platform. A lock cleared by the close is a likely cause (Inferred, not observed).
- **DuckDB space reclamation (ticket 34):** Its log hit 16.06 MiB and emptied at commit 91; deleting the oldest half left its 5.76 MiB main file unshrunk even after `VACUUM` and `CHECKPOINT`, while deleting all rows plus `CHECKPOINT` shrank it to 0.26 MiB.
- **SQLite space reclamation (ticket 35):** `VACUUM` plus checkpoint took 36.33 plus 0.83 ms macOS (29.81 plus 0.51 ms Linux), shrinking main from 12.05 to 10.32 MiB (12.50 MiB WAL peak); incremental steps took 4.13 ms median (10.51 ms longest) macOS and 8.89 ms median (10.73 ms longest) Linux.

#### One shared owner over a Unix socket (ticket 36; plain file, no sync, 5 runs)

| Metric | macOS | Linux |
| --- | --- | --- |
| 1 task, 1 row: import and connect (ms) | 0.77 | 0.25 |
| 1 task, 1 row: spawn to connected, less parsing (ms) | 15.1 | 9.0 |
| 1 task, 1 row: exit (ms) | 2.17 | 3.45 |
| 1 task, 1 row: throughput (rows per second) | 24,590 | 74,766 |
| 1 task, 100,000 rows: elapsed (ms) | 157.2 | 141.7 |
| 1 task, 100,000 rows: throughput (rows per second) | 2,096,136 | 3,568,948 |
| 4 tasks, 100,000 rows: elapsed (ms) | 202.7 | 190.4 |
| 4 tasks, 100,000 rows: throughput (rows per second) | 4,669,906 | 6,444,415 |
| 8 tasks, 100,000 rows: elapsed (ms) | 243.9 | 205.9 |
| 8 tasks, 100,000 rows: throughput (rows per second) | 6,889,603 | 10,341,390 |
| Slow parent (100 ms sleep): median send (ms) | 104.1 | 104.2 |
| Slow parent (100 ms sleep): longest send (ms) | 105.4 | 106.4 |

Even without parsing, syncing, or acknowledgements, the shared owner lagged Measurement 2's own-file times on both platforms. Killing the parent at the 5th send raised `BrokenPipeError` (95,000 unsent rows), kept 5,000 of 5,000 on macOS, and silently lost 234 sent rows on Linux (4,766 rows plus a 189-byte torn line).

#### Arrow small batches and dictionary encoding (ticket 37; 100,000 rows, kill level, 5 runs)

| Batch size and encoding | Disk size (MiB) | Overhead (bytes per row) | macOS write (ms) | Linux write (ms) |
| --- | --- | --- | --- | --- |
| 1 row per batch — plain | 152.59 | 1,600.0 | 489.3 | 355.0 |
| 1 row per batch — dictionary | 134.29 | 1,408.1 | 587.0 | 459.1 |
| 1,000 rows per batch — plain | 17.81 | 186.7 | 15.0 | 11.0 |
| 1,000 rows per batch — dictionary | 16.46 | 172.6 | 14.7 | 11.7 |
| 10,000 rows per batch — plain | 17.73 | 185.9 | 9.72 | 12.5 |
| 10,000 rows per batch — dictionary | 16.40 | 171.9 | 11.6 | 11.9 |

### What each measurement does not show

- **Keyed state (all rows):** Replacing a row by key was measured for no candidate despite ticket 38 keeping keyed state in the MVP; multi-table stores, late declarations, cold caches, and x86_64 Linux were also unmeasured.
- **Measurement 1:** Whole-process and peak figures include Python and parsing, power-loss tests synced-commit cost only, DuckDB rebuilt `Appender` per commit, and SQLite lacked secondary indexes.
- **Measurement 2:** Causes of the 8-task macOS slowdowns were unrecorded, and second openers met paused or paced writers.
- **Measurement 3:** Long-run memory is unsettled for all four, 30-second samples missed 70,000-row and 25.6 MiB peaks, no reader, sync, or zstd ran, and ticket 37 skipped reading timed files.
- **Measurement 4:** Kills kept the page cache alive, checked positions only, skipped zstd, and left Arrow tail truncation versus mid-file damage untested.
- **Measurement 5:** Reads ran from a warm cache with no concurrent writer, and DuckDB ran 101 unindexed queries.
- **Measurement 6:** Builds ran on an 18-CPU Mac on pre-fetched crates without pure-Rust (no-zstd), `x86_64` macOS, `aarch64` Linux, or musl builds.
- **Extra tests and controls:** Coexistence skipped `RTLD_GLOBAL`, DuckDB extensions, two DuckDBs on one file, and Linux SQLite exports; `VACUUM` skipped memory and temporary disk; the socket owner skipped parsing, syncing, and acknowledgements; controls skipped Rust conversion.

---

## 3. Cost to a short task, a multi-minute process, and the parent

Nothing is subtracted silently: raw totals stay in Section 2 beside `parse` controls and timed store sums (`import + open + write + close`, calculated from medians).

- **Outside the store:** Python start-up takes roughly 16 to 18 ms (18.0 to 19.0 MiB) on macOS and 10 to 11 ms (10.0 to 10.9 MiB) on Linux (Inferred from 1-row totals minus store sums).
- **Fixture parsing:** Parsing 100,000 rows takes 105.38 to 109.9 ms (101.3 MiB) on macOS and 102.88 to 118.2 ms (93.39 to 93.5 MiB) on Linux.
- **Short task, 1 row (kill level):** Store sums are 0.88 and 0.31 ms (Arrow), 0.92 and 0.27 ms (plain), 2.00 and 3.74 ms (SQLite; 0.008 MiB, 1 thread), and 14.13 and 19.21 ms (DuckDB while syncing; 0.51 MiB, 90 threads).
- **Short task, 100,000 rows (kill level):** Store sums are 14.66 and 12.65 ms (Arrow; zstd 49.02 and 54.93 ms), 34.51 and 27.99 ms (plain; zstd 73.79 and 78.71 ms), 74.26 and 75.47 ms (SQLite; macOS WAL default 77.49 ms), and 168.56 and 293.07 ms (DuckDB, which syncs every commit here while the others sync none; capped 150.76 and 254.63 ms, adding 36.5 and 55.1 MiB over parse versus 0.8 to 3.4 MiB for the others, Inferred).
- **Short task (power-loss level; the sums are not comparable between candidates, because they include `Open`):** macOS `F_FULLFSYNC` pushes 1-row sums to 8.75–35.29 ms, 100,000-row sums to 406–591 ms, and 1,000 single-row commits to 3,246.93–4,153.0 ms (breaking sub-second tasks), while 10,000-row commits drop macOS writes to 55.3–178.1 ms.
- **Multi-minute process:** Commit medians stay under 2 ms except DuckDB on Linux (7.87 ms, longest 88.66 ms), which syncs every commit while the others sync none; disk settles for all except DuckDB (unless a SQLite reader pins WAL), and memory is unsettled for all four.
- **Parent process:** Only bundled DuckDB was run beside `duckdb 1.2.2`, and no conflict was seen. The two copies together, with four Python threads, reached 110 threads and 67.7 to 126.0 MiB over parse (Inferred). Bundled DuckDB's share was not separated. `research/27` section 2.1 adds `~/.duckdb/`, 80%-memory, and `malloc_trim(0)` risks. 100,000-row reads take 11.8 to 42.49 ms for the other three against DuckDB's unindexed upper limit.

---

## 4. Background: rove's comparison

`BiscuitBin/rove` pull request 12 (`7a848c9d`) is background only. Writing single rows from Python (`executemany` for DuckDB), rove measured DuckDB at 1,000 to 1,200 rows per second and at least 477 MiB without its disk advantage, versus SQLite WAL at about 6,000 rows per second under 180 MiB (`STORAGE-MEASUREMENTS.md`). Rove stored web pages of 0.03 MiB or larger rather than 200-byte rows, skipped DuckDB's Rust `Appender` (about 659,000 rows per second macOS and 374,000 Linux here, calculated from Measurement 1 write medians, at 5.76 MiB), ran most cells once, and omitted multi-writer, start-up, exit, kill, plain-file, and Arrow tests.

---

## 5. Process layouts and storage engines

### What is the same in every layout

- **Clean exit today:** Nothing waits for the queues (`NothingWaitsAtTheEnd`). Rows still queued when a `with` block ends are discarded and counted as `lost_shutdown` in that process.
- **The batch in hand:** The wait for it will have a limit. The limit, and what becomes of an unfinished batch, the data writer and the claim, are undecided (open question 26).
- **Draining:** Whether the end of establish also waits for the queues is ticket 39 item 5, and it is undecided. No layout below assumes it.
- **`SIGTERM`:** By default it does not end a Python `with` block (ticket 39 item 5). Queued rows are then lost and nothing counts them (Inferred).
- **Totals in the log:** A process stopped by `SIGTERM` or `SIGKILL` never logs the totals that `OnsetThenTotal` promises for losses it had already counted (Inferred).
- **Rows pushed twice:** If a pusher dies after the collector accepts rows and before it records the confirmation, whoever next pushes that store sends them again (Inferred). In Layout 1 nobody pushes a dead task's store. `AtLeastOnce` allows a repeat only if each row keeps its run and its position.

### 5.1 Layout 1 — Each process owns a location and pushes its own rows

- **Ownership:** Each process owns its queue, data writer, location, and push loop.
- **Run identity:** Each task owns its `run.id` and positions (`NothingAcrossRuns`).
- **Table declarations:** Each task writes declarations into its own store.
- **Clean exit:** Queued rows follow the shared rule above. If the end of establish were to drain, the rows would go to the task's own store.
- **Stored rows at exit:** Rows stored since the last push are orphaned if the exit does not wait for a push, or if that wait runs out, even when the collector is up. Waiting for a push adds network delay, and does not help when the collector is down (Inferred).
- **`SIGTERM` exit:** Queued rows are lost uncounted, and stored rows that were not pushed are orphaned (Inferred).
- **Task killed (`SIGKILL`):** Pre-store rows drop uncounted (`KilledProcessLosesUncounted`), and stored rows stay orphaned (Inferred).
- **Parent dies and restarts:** Tasks keep pushing independently, while dead tasks' stores stay orphaned (Inferred).
- **Loss accounting:** Losses live in task `Diagnostics` (lost on exit or kill) and host logs (`OnsetThenTotal`; open question 22 logs totals only on clean exit; Inferred).
- **Write posture and open questions:** Writes preserve `NeverFailsNeverBlocks`; every process keeps a writer alive (open question 1) with one-process ownership per location (open question 17).

### 5.2 Layout 2 — Each process owns a private location under a shared root; the parent alone pushes

- **Ownership:** Each process owns its queue, data writer, and private location under a shared root; only the parent pushes and sweeps finished or dead task stores.
- **Run identity:** Each task owns its `run.id` and positions (`NothingAcrossRuns`), and the parent pushes each swept store under that `run.id` (Inferred).
- **The last position:** A hand-over carries `last_position`, the highest position assigned. The highest stored row does not give it when a task's last rows were lost. The parent can send it only if the task also stored it (Inferred). A killed task may not have stored its latest value. A clean exit needs it too, because queued rows are discarded then, and a data writer that has died cannot store it.
- **Table declarations:** Each task writes declarations into its private store, and the parent reads them on sweep with no cross-process conflicts (Inferred).
- **Clean exit:** Queued rows follow the shared rule above. If the end of establish were to drain, the rows would go to the task's own store, with no network wait. The parent can sweep the store once the task's claim is released (Inferred).
- **A task that runs for minutes:** Nobody pushes its store until it ends, unless live reading is added (Inferred).
  - None of its rows is confirmed while it runs, so none may be purged (`PurgedRowsWereConfirmed`).
  - Its store therefore keeps growing, and up to 8 such tasks can do this at once.
  - If its store reaches the size limit, its oldest stored rows are removed and counted, as open question 8 settles. They are lost even when the collector is healthy.
  - The size of the limit is undecided, so how many rows a task could write before this is not known.
- **`SIGTERM` exit:** Queued rows are lost uncounted. The operating system drops the claim lock, so the parent can sweep the stored rows (Inferred).
- **Task killed (`SIGKILL`):** Pre-store rows drop uncounted (`KilledProcessLosesUncounted`), while the operating system drops the claim lock so the parent recovers, pushes, and purges committed rows (Inferred).
- **Parent dies and restarts:** Tasks keep writing unaffected. If the disk outlives the parent, the restarted parent skips locked stores and sweeps dead ones (Inferred).
- **The dead parent's own store:** It holds rows too, and the restarted parent must push them under the old parent's `run.id` (Inferred). What establish does with such a store is open question 6.
- **The disk dies with the parent:** Stores that were finished but not yet swept are lost, and nothing counts their rows (Inferred). In Layout 1, rows that a finished task had already pushed would be safe.
- **Parent restarts while old tasks still run:** Because liveness uses a per-location operating-system claim lock rather than the old parent's process ID or child list, the new parent skips locked old tasks while sweeping dead stores, then sweeps each old task once it exits or dies (Inferred).
- **Two parents at once:** An old parent that is still shutting down can overlap with a new one. Each claims only its own location, and nothing here makes a parent claim a dead store before sweeping it. Both could push the same store, and one could delete it while the other reads it (Inferred).
- **A task that is starting:** If a task creates its store before it holds its claim, a sweeping parent sees a store with no lock. It could push or delete the store under the live task (Inferred).
- **The kind of lock matters:** The two usual kinds fail in different ways, and none was tested.
  - Closing any descriptor for a file cancels all of the process's POSIX `fcntl` locks on that file (`research/17` P11). A parent that checks its own lock file this way could drop its own claim (Inferred).
  - A child process that inherits an open `flock` descriptor keeps the lock after its parent dies. The dead parent's store would then look live until that child ends (Inferred).
- **Parent exits cleanly:** If it does not wait to sweep and push, finished tasks' rows stay on disk until another parent starts there (Inferred).
- **No parent ever comes back:** Finished and killed stores stay on disk with no process left to push or purge them (Inferred).
- **Total disk:** A limit on each store does not limit all of them together. While the collector is unreachable, each finished task leaves one more store (17.19 MiB for 100,000 rows in SQLite), so the total grows without limit (Inferred). Whether the limit covers one location or all of them is ticket 39 item 6, and it is undecided.
- **Rows removed from a dead task's store:** If a limit on all the stores makes the parent remove rows that were never confirmed, open question 8 says they are counted. The task's counters are gone, and the parent's `RunDiagnostics` describes only its own latest run, so there is nowhere to count them yet (Inferred).
- **Loss accounting:** Task-side losses follow Layout 1.
- **A store that cannot be opened:** The parent can log that it met one. It cannot say how many rows or which tables were inside, so those rows are lost uncounted (Inferred). The specification has no counter or `FailureKind` for such a store, and what happens to it is ticket 39 item 6.
- **Write posture and open questions:** Writes preserve `NeverFailsNeverBlocks` even if the parent stalls or dies; every process keeps a writer alive while only the parent pushes (open question 1), keeping one-process ownership per location (open question 17).

### 5.3 Layout 3 — One shared owner (the parent) receives rows over IPC, stores and pushes them

- **Ownership:** The parent owns writer, location, and push; tasks still need a queue and sender thread so writes never block on IPC (Inferred from ticket 36).
- **Run identity:** There are two choices. The parent folds its tasks into its own run, or it keeps a separate run for each task and carries each `run.id` over IPC (Inferred).
- **Table declarations:** Tasks forward their declarations over IPC, late ones included, under either choice (Inferred).
  - With one folded run, the parent must also resolve two tasks' conflicting definitions of a table (Inferred).
  - With a run for each task it need not, because each run keeps its own definitions (`NothingAcrossRuns`).
- **Clean exit:** Queued rows follow the shared rule above. If the end of establish were to drain, the rows would go to the parent. A send that returns does not show that the parent stored them (ticket 36). The shared owner was also slower than own plain files, even without acknowledgements, parsing or syncing.
- **`SIGTERM` exit:** Unsent rows are lost uncounted (Inferred).
- **Task killed (`SIGKILL`):** No per-task files remain, and queued or partial frames drop uncounted (`KilledProcessLosesUncounted`).
- **Parent dies and restarts:** Rows the parent had committed are still in its store, if the disk survives. Tasks hit `BrokenPipeError` (in ticket 36 the other 95,000 of 100,000 rows reached no file) and must reconnect (Inferred).
- **Rows sent but not stored:** On Linux, ticket 36 lost 234 rows that the task had sent without error. The parent had already received them, and the kill cut its write to the file, leaving a 189-byte torn line. They were not waiting in the socket. With smaller commits, whole commits could also be lost from the socket buffer, which was not tested.
- **What recovery needs:** Only acknowledgements and replay from the task can bring such rows back. The parent must then recognise a repeated row by its run and position, or it stores the row twice (Inferred).
- **Loss accounting:** Losses split across task and parent. Task `Diagnostics` vanishes on exit, and the parent's drops stay invisible to tasks (Inferred).
- **An uncounted loss in a live task:** Without acknowledgements, a parent's death loses rows that a living task wrote, and nothing counts them. `EveryLossIsCountedOnce` promises a count while the process lives, and `KilledProcessLosesUncounted` covers only the death of the process that wrote the row (Inferred).
- **Write posture:** A blocking socket breaks `NeverFailsNeverBlocks` (100 ms sleep blocked sends 104.1 and 104.2 ms) unless paired with a dropping task queue (Inferred).
- **Open questions 1 and 17:** Only the parent keeps a data writer (open question 1), reducing ownership to one parent per location (open question 17).

### 5.4 Layout 4 — Whoever holds a location's claim pushes it

This combines Layouts 1 and 2. The first review of this file showed that Layout 2 loses a long task's rows at the size limit even when the collector is healthy, and this layout answers that. Everything in this section is Inferred: no ticket measured or built it.

- **Ownership:** Each process owns its queue, data writer and location, and pushes its own rows while it lives. The parent also looks for locations whose owner has gone, takes the claim on each, and then pushes and deletes it.
- **One rule for both:** Only the process that holds a location's claim may open, push or purge it. No process reads another live process's store.
- **Run identity and declarations:** As in Layout 2. A swept store keeps its own `run.id`, positions and declarations.
- **A task under a second:** It may end before its first push. It leaves its rows to the parent and need not wait for the network, if a push in progress can be given up. Whether the end of establish also tries a push is ticket 40's question.
- **A task that runs for minutes:** Its rows are pushed, confirmed and purged as it runs. It loses rows at the size limit only if pushing falls behind or fails.
- **Task exit, `SIGTERM` and `SIGKILL`:** As in Layout 2, except that rows already confirmed are safe.
- **Releasing the claim:** A process must keep its claim until its data writer and its push loop have both stopped using the store. The design must guarantee that.
  - If the claim goes too early, the parent can delete the store under a live data writer, and rows are lost uncounted.
  - If the claim stays until the process ends, nobody can sweep the store before then.
  - The end of establish may return with the batch in hand unfinished, and what then becomes of the claim is open question 26.
- **Reading while writing:** The push loop reads the store while the data writer writes to it, which no ticket measured.
  - In SQLite a long read stops the WAL from being reused, so a read held open during a slow push lets the WAL grow.
  - If the claim were an `fcntl` lock on the database file itself, closing a connection could cancel it.
- **Parent dies first and restarts:** Live tasks keep storing and pushing. The new parent skips claimed locations and takes the rest, including the old parent's own.
- **Two parents at once:** The second cannot take a claim the first holds. This protects a store only if the claim lasts until the whole store is deleted, and if nobody can make a new lock file during the deletion. The design must guarantee both.
- **A deletion cut short:** A parent can die after deleting only some of a store's files. The rows were already confirmed, but the next parent may push some again or find a store it cannot open. The design must let it recognise what is left.
- **Parent exits cleanly:** If it does not wait to sweep and push, its own unconfirmed rows stay on disk until another parent starts there. So do those of tasks that have finished or finish later.
- **A task that is starting:** This is safe only if a location cannot be swept before its owner holds the claim. The design must guarantee that.
- **Rows pushed twice:** A process that dies after the collector confirms, and before it records that, causes a repeat with the same run and position. So does a clean exit, if the task never stored its confirmed position and the confirmed rows were not yet purged. `AtLeastOnce` allows both.
- **No parent comes back, or the disk dies with the parent:** As in Layout 2, for the rows not yet confirmed.
- **Loss accounting:** As in Layout 2.
- **Cost:** Every task needs the collector's address, any credentials, network access and a push loop. Up to nine processes may push at once. The push loop's cost to a short task was not measured.
- **Rule changes:** `PurgeRow` already lets a live process purge its own run. Sweeping a run whose process has gone needs new rules, as it does in Layout 2.
- **Write posture and open questions:** Writes preserve `NeverFailsNeverBlocks`. Every process keeps its own data writer alive (open question 1), and one process at a time holds each location (open question 17).

### 5.5 What each engine changes in each layout

Layout 4 asks of an engine what Layout 2 asks, except that no process needs to read another's live store. Each process does read its own store while writing to it.

`KilledProcessLosesUncounted` covers pre-storage loss only; stored-row survival depends on engine and durability level (`kill` survives `SIGKILL`; `power` adds heavy syncs without proving survival in Docker or without parent-directory syncs).

#### DuckDB

- In Layouts 1, 2 and 4, every task pays DuckDB's threads, a 0.51 MiB floor, high memory, and per-commit syncing. Its exclusive lock bars live Layout 2 reads. In Layout 4 that lock is no obstacle, and it refuses a second process while the store is open. Killed stores need version-sensitive read-write log replay (`research/27` section 8.1).
- The measured threads were 90 by default and 73 when capped, on 18 CPUs. `async_threads` stayed at its default of 72 in both, and that default is four for each CPU. A lower value was not tried, so 73 is not shown to be the fewest. A run with a lower `async_threads` would settle it.
- In Layout 3, DuckDB puts 90 threads beside `duckdb 1.2.2` in the parent (110 threads in all, `~/.duckdb/`, 80%-memory, and `malloc_trim(0)` risks; `RTLD_GLOBAL` and extensions untested).
- SQL upserts and ticket 38 types fit (unmeasured, Inferred), but decision 0007 is high risk (`research/27` section 4):
  - `x86_64` macOS is deprecated, to be dropped in 2.1.
  - PyPI has no musl wheel of `duckdb` 2.0.1. A musl wheel may not rely on an external `libstdc++` or `libgcc_s`, so they must be packed into the wheel or linked statically.
  - DuckDB's documentation says of musl builds that "for some workloads, the slowdown can be more than 5×". This workload was not measured on musl.
  - `aarch64` Linux needs a C++17 cross-compiler.
  - The Linux build ran out of memory with 18 compiler jobs in 7,934 MiB, and succeeded with four.

#### SQLite (`rusqlite`, WAL mode)

- SQLite adds no thread of its own (the one thread measured is Python's, Inferred), recovers from a kill through its WAL, and shares no code with `duckdb 1.2.2` (Inferred, not run beside it). Separate files coexist with Python `sqlite3`, while same-file use lost row 202 in all 4 cases on each platform (keep files private; Linux exports and `RTLD_GLOBAL` unverified).
- Because WAL allows a second writer between transactions, Layouts 2 and 4 need an operating-system claim lock (Inferred; `flock` and `fcntl` are not interchangeable, see 5.2); WAL permits read-only opens (long readers delay WAL reuse) and cannot run on NFS (`research/17` P11).
- SQLite best fits MVP keyed state via `PRIMARY KEY` upserts (`OneStoredValuePerSlot`) and `DELETE` by position in one ACID file (unmeasured, Inferred). Ticket 38's booleans and timestamps would be stored as integers and its JSON as text, with open question 21 deferred (Inferred), and section 6 notes a problem with `-0.0`; `NORMAL` avoids macOS `F_FULLFSYNC` stalls at the cost of power-cut durability.
- A plain upsert is not enough for keyed state.
  - The highest position must win, whatever order rows are stored in (`StoreSupersededKeyedRow`), so each replacement must compare positions (Inferred).
  - SQL treats two `NULL` values as different. Unattributed rows carry no tenant, so nullable tenant columns in the `PRIMARY KEY` would let one slot hold two rows (Inferred, not tested).
- `DELETE` lets SQLite reuse space, and does not shrink the file.
  - After a burst, only vacuuming gives the space back.
  - `VACUUM` raised all files from 17.52 to 22.85 MiB before its checkpoint, and can use a temporary file that was not counted.
  - The incremental vacuum step took a median of 4.13 ms on macOS and 8.89 ms on Linux after each removal.
- Decision 0007 is manageable (one C file via `cc`, 1.21 to 1.33 MiB wheels, 13 target crates), though `rusqlite` CI skips musl and `aarch64` Linux and `dlopen` assumes dynamic `musllinux_1_2` (Inferred).

#### Plain JSON Lines

- Plain JSON Lines brings the fastest build, no thread of its own, tiny 1-row overhead, the shortest 8-task time on macOS (194.6 ms; Arrow's was shortest on Linux), and no code shared with `duckdb` or `sqlite3` (Inferred).
- It lacks locking (Layouts 2 and 4 need a claim lock; appends interleave), lacks atomicity (3 of 20 Linux kills left torn lines and partial commits), and reclaims space only by file rotation.
- Keyed state requires custom framing, manifests, torn-tail recovery, compaction, and `bytes` encoding (Inferred), though without zstd it is the cleanest decision 0007 fit (7 pure-Rust crates; zstd adds C `zstd-sys`).

#### Arrow IPC (stream and Feather)

- Arrow gives the fastest 100,000-row writes and reads, no thread of its own, and no code shared with `duckdb` or `sqlite3` (Inferred), though single-row batches bloat 100,000 rows to 152.59 MiB.
- It lacks locking (Layouts 2 and 4 need a claim lock; appends corrupt `StreamReader`), `StreamReader` hit 12 of 20 macOS trailing errors while cleanly cut files look finished, and Feather `FileReader` failed on all 20 killed stores on each platform.
- Keyed state is a poor fit because files are append-only with one schema per file, forcing per-table files, manifests, and compaction (Inferred; ticket 38 types map cleanly, Inferred); the lockfile adds 60 crates with zstd included (two `syn` warn `deny.toml`). Of the 35 macOS and 34 Linux crates compiled, 8 come only with zstd, which adds C `zstd-sys`.

---

## 6. Recommendation to put to the maintainer

**Recommended pair (recommendation to put to the maintainer, not a decision):** **Layout 4** paired with **bundled SQLite** (`rusqlite`, WAL mode, `synchronous = NORMAL`) and an operating-system claim lock on each location.

The measurements separate the engines. They do not separate Layouts 2 and 4, which differ in what happens to a long task's rows. Layout 2 is the better choice if tasks cannot or should not reach the collector.

### Reasons traced to the tables

- **Simplest sufficient MVP:** One ACID file holds metadata, late declarations, time series, keyed upserts (`OneStoredValuePerSlot`), and purges without custom framing, manifests, or compaction (Inferred), and Measurement 3 disk levelled off at 17.50 to 17.52 MiB via `DELETE`. That run removed rows as it went, which a running task can do in Layout 4 and not in Layout 2. `DELETE` reuses space and does not shrink the file.
- **Low coordination, and stored rows recoverable when a parent returns:** Layout 4 avoids IPC and schema forwarding, need not wait for the network at exit, and preserves `NeverFailsNeverBlocks`. If the disk survives, a restarted parent can skip locked old tasks and sweep dead stores (Inferred). SQLite recovered 20 of 20 kills, with a longest open of 1.54 and 1.36 ms. Those times are not comparable with the other candidates', and the WAL files were at most 4.07 MiB.
- **Light on its host:** SQLite adds no thread of its own (Inferred) and 2.00 or 3.74 ms (0.008 MiB) for 1 row, avoiding DuckDB's extra memory, 0.51 MiB floor, and the risks of a second DuckDB. It also avoids DuckDB's threads: 90 in a task by default, measured on 18 CPUs. A lower `async_threads` was not tried and could reduce them.
- **Looks manageable for decision 0007 and CI:** SQLite built in 13.5 seconds macOS and 25.0 seconds Linux with 1.21 and 1.33 MiB wheels and 13 target crates. Those builds do not predict a release build's time. SQLite avoids DuckDB's `x86_64` macOS deprecation, its C++ runtime packaging and possible slowdown on musl, and its memory needs when building.
- **`synchronous = NORMAL` protects short tasks:** It survives `SIGKILL` (20 of 20) without macOS `F_FULLFSYNC` stalls (451.98 ms for 100,000 rows), while `FULL` plus `fullfsync` stays a pragma toggle (Inferred).

### The case against it

- **Slowest with eight tasks on macOS:** SQLite took 623.42 ms (cause unrecorded), against 353.3 for DuckDB, 231.0 for Arrow and 194.6 for plain file. On Linux it took 304.36 ms, behind Arrow (157.2) and plain file (195.2) and ahead of DuckDB (657.6).
- **Larger uncompressed disk:** 100,000-row SQLite takes 17.19 MiB versus 5.71 MiB (Arrow zstd), 5.75 MiB (plain zstd), and 5.76 MiB (DuckDB).
- **Space is not given back:** `DELETE` does not shrink the file, and `VACUUM` first raised all files from 17.52 to 22.85 MiB. Plain file and Arrow free space by removing a file.
- **Power cuts:** At `NORMAL`, a power cut can lose committed rows. The synced setting took 451.98 ms to write 100,000 rows on macOS, and 3,343.13 ms for 1,000 single-row commits.
- **Unmeasured keyed upserts:** Composite primary keys and a `position` index add unmeasured write work (Inferred).
- **Same-file `sqlite3` row loss and no NFS:** Host `sqlite3` on a Transect file silently lost a row (all 4 cases on each platform), Linux exports and `RTLD_GLOBAL` are unverified, and WAL cannot run on NFS (`research/17` P11).
- **Untested C cross-compilation and musl builds:** `rusqlite` CI skips `aarch64` glibc and both musl targets, while plain JSON Lines and Arrow, both without zstd, add no C.
- **Layout 4 was never measured:** No ticket ran writing, pushing, sweeping and locking together.
- **Every task pushes:** Each task needs the collector's address, any credentials and network access, and runs a push loop whose cost was not measured (Inferred).
- **The claim must be built with care:** It must protect a store while its task starts, while its task stops, and while a parent deletes it (section 5.4). The two usual kinds of lock each have a trap (section 5.2; Inferred).
- **A `REAL` column drops the sign of `-0.0`:** Ticket 38 says, as a Derived statement, that `-0.0` is kept as given. The author made a small check of behaviour on 2026-12-08 with Python's `sqlite3`. It read back `0.0` from a `REAL` column and `-0.0` from a column with no declared type. It was not a timing, it used SQLite 3.51.0 and not the bundled 3.54.1, and it was not run for the other engines. A different on-disk form could avoid the problem (Inferred).
- **Abandoned and unbounded disk:** Stores stay unpushed if no parent returns, and are lost if the disk dies with the parent. No limit yet covers all the stores together (Inferred).

### What would change this recommendation

- **A zero-C rule for musl or `aarch64` Linux** favors plain JSON Lines or Arrow, without zstd (Inferred).
- **Tight disk budgets or wire reuse (ticket 40)** favors Arrow IPC stream with zstd (Inferred).
- **Network or FUSE storage:** WAL does not work over a network filesystem, and DuckDB refuses to write where locks are unsupported. Plain file or Arrow might do, but only if that filesystem's locking, visibility and syncing suit them. With Cloud Storage FUSE's streaming writes, `fsync` does not finalize a file (`research/17`).
- **Tasks that cannot reach the collector**, or a wish for only one pushing process, favors Layout 2, with its cost to long tasks (Inferred).
- **No shared local directory** leaves Layout 1, which orphans a finished task's unpushed rows, or Layout 3 over IPC. Only a need to recover those rows forces Layout 3 (Inferred).

### Unasked facts about the first application this recommendation depends on

From ticket 39 item 1:
1. How long a task's exit may be delayed. Whether any of that time goes to draining the queue is item 5, and it is undecided.
2. What kills tasks (`SIGTERM`, which by default does not end a `with` block, versus `SIGKILL` or out-of-memory kills).
3. Whether the application runs in a container, which filesystem backs the store, and what disk budget applies.
4. Whether local disk outlives the parent when it dies and restarts, and whether a parent always comes back.

Surfaced by this comparison:
5. Whether a task process can reach the collector, and whether waiting until exit is acceptable for a multi-minute task's rows.
6. Expected write volume and key cardinality for keyed state tables (unmeasured for all candidates).
7. Whether stored rows must survive machine power loss (synced commits) or only process death (`SIGKILL`).
8. Whether the parent and its tasks share a local directory supporting POSIX locking on a non-network filesystem.
9. Whether the host uses Python's `sqlite3`, and how much memory and thread headroom remain beside `duckdb 1.2.2`.
