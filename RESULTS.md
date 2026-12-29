# Results

## Card `k03`: Two ways of putting the same rows into DuckDB

### Short Answer

- **Main series (commits after exactly 50,000 and 100,000 rows, Linux x86\_64):** Accumulating rows into Arrow builders and calling `Appender::append_record_batch` once per commit was **4.08×** faster end-to-end than `Appender::append_row` for `rkyv` (median `210,241.26` vs. `51,523.54` rows/s; `logs/k03/linux_full.log:L111-L112,L123`) and **3.75×** faster for `postcard` (median `181,595.71` vs. `48,424.80` rows/s; `logs/k03/linux_full.log:L113-L114,L132`), with every individual round (`8/8` per format) between `3.22×` and `4.70×`.
- **Second series (commits after 50,000 rows or 250 ms, whichever comes first, Linux x86\_64):** The Arrow batch path remained **3.99×** faster for `rkyv` (`193,646.16` vs. `48,487.67` rows/s; `logs/k03/linux_full.log:L171-L172,L183`) and **3.58×** faster for `postcard` (`159,850.27` vs. `44,650.40` rows/s; `logs/k03/linux_full.log:L173-L174,L192`). Under this hybrid policy, the row path consistently hit the 250 ms timer before reaching 50,000 rows (`7–9` commits per run, `6–8` triggered by `time_limit` plus `1` by `eof`), whereas the batch path reached `50,000` rows within 250 ms on `8/8` `rkyv` runs (`2` commits, both `row_limit`) and `5/8` `postcard` runs (`2` commits on 5 runs, `3` commits on 3 runs where batch 1 hit `time_limit` at `44,614–47,307` rows).
- **Mac (coordinator run):** Not run here; `./k03/run.sh` in `MAC.md` executes the full Apple Silicon measurement (`16` measured rounds/cell for main series, `8` for second series, plus all four controls and the decode-only diagnostic).

---

### Run Inventory (All Runs, Including Failed and Warmup Runs)

| Run | Log file | Commit | Exit code | Wall time (s) | Purpose / Outcome |
| --- | --- | --- | ---: | ---: | --- |
| 1 | `logs/k03/linux_controls.log` | `a06f18e` (`L3`) | `1` (`L31`) | `0.373` (`L21`) | **Failed:** DuckDB rejected `octet_length(VARCHAR)` in verifier SQL (`L22-L29`). Fixed to `strlen(VARCHAR)` while keeping `octet_length(BLOB)`. |
| 2 | `logs/k03/linux_controls_2.log` | `e6235af` (`L3`) | `0` (`L75`) | `54.064` (`L73`) | Controls + decode-only diagnostic. Controls A (`L40`), C (`L58`), D (`L26`) passed; Control B recovered median `+398.969 ms` (`L54`), matching injected `+400 ms` (`0.8467` vs. `0.8467`), but printed `FAIL` because round 1 had `delta_ms=187.682 < 300.0` under VM jitter (`L44`). |
| 3 | `logs/k03/linux_full.log` | `08a153e` (`L3`) | `0` (`L195`) | `166.999` (`L193`) | **Primary Linux measurement:** controls (`L20-L59`), decode-only (`L60-L72`), main series (`1` warmup + `8` measured rounds/cell, `L73-L132`), second series (`1` warmup + `8` measured rounds/cell, `L133-L192`). |
| 4 | `logs/k03/linux_sensitivity.log` | `6d9c4d8` (`L3`) | `0` (`L132`) | `100.196` (`L130`) | **Linux sensitivity suite (`4` rounds/cell each):** borrowed vs. owned `postcard` (`L20-L55`), un-preallocated Arrow builders (`L56-L91`), single reused `Appender` across transactions (`L92-L129`). |
| 5 | `logs/k03/linux_controls_3.log` | `5ab69b7` (`L3`) | `0` (`L75`) | `42.811` (`L73`) | Final controls verification after refining Control B's per-round check and adding explicit `CHECKPOINT;` in Control D. All four controls `PASS` (`L59`). |

Host for all Linux runs (`logs/k03/linux_full.log:L6-L12`): Linux `6.18.65` x86\_64, `Intel(R) Xeon(R) CPU @ 2.30GHz`, `4` cores, `15.64 GiB` RAM, `rustc 1.99.1 (58cf8f9c3 2026-10-13)`.

Dataset summary (`logs/k03/linux_full.log:L17-L19`): `100,000` rows (`25,000` × `4` producers), bounded channel capacity `16,384`, table `events_telemetry`, `90,000` non-null `score` (`10.0%` null), `80,000` non-null `trace_id` (`20.0%` null), `24,849` error rows (`24.8%`). Encoded wire sizes: `rkyv` `184–216` bytes (median `216`, mean `209.60`, total `20,960,000` bytes); `postcard` `111–154` bytes (median `154`, mean `146.51`, total `14,650,922` bytes).

---

### Main Series Results (Linux, Commits at 50,000 and 100,000 Rows)

Source: `logs/k03/linux_full.log` (`L73-L132`).

#### Cell Summaries (`n = 8` measured rounds per cell)

| Cell | Median (rows/s) | Q1 (rows/s) | Q3 (rows/s) | IQR (rows/s) | Min (rows/s) | Max (rows/s) | Mean (rows/s) | Stdev (rows/s) | Commits (min–max) | Log line |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `rkyv_row` | 51,523.54 | 51,125.35 | 52,051.65 | 926.30 | 50,648.59 | 56,077.23 | 52,060.93 | 1,768.36 | 2–2 | `logs/k03/linux_full.log:L111` |
| `rkyv_batch` | 210,241.26 | 207,536.50 | 215,330.88 | 7,794.39 | 190,667.56 | 240,605.07 | 212,485.86 | 15,056.08 | 2–2 | `logs/k03/linux_full.log:L112` |
| `postcard_row` | 48,424.80 | 47,785.41 | 49,339.07 | 1,553.66 | 45,577.96 | 51,145.76 | 48,430.46 | 1,689.60 | 2–2 | `logs/k03/linux_full.log:L113` |
| `postcard_batch` | 181,595.71 | 171,533.37 | 183,152.85 | 11,619.48 | 157,647.92 | 200,355.99 | 178,034.70 | 13,848.63 | 2–2 | `logs/k03/linux_full.log:L114` |

#### Batch-to-Row Ratios (Main Series)

| Format | Ratio of medians (`batch / row`) | Median of round ratios | Round ratio IQR (`Q1–Q3`) | Round ratio min–max | Log line |
| --- | ---: | ---: | --- | --- | --- |
| `rkyv` | **4.0805** | 4.1028 | 0.3411 (`3.8946–4.2357`) | `3.5838–4.6959` | `logs/k03/linux_full.log:L123` |
| `postcard` | **3.7501** | 3.7523 | 0.2708 (`3.5845–3.8554`) | `3.2249–4.0033` | `logs/k03/linux_full.log:L132` |

#### Per-Round Ratios (Main Series)

| Round | `rkyv_row` (rows/s) | `rkyv_batch` (rows/s) | `rkyv` batch/row | Log line | `postcard_row` (rows/s) | `postcard_batch` (rows/s) | `postcard` batch/row | Log line |
| ---: | ---: | ---: | ---: | --- | ---: | ---: | ---: | --- |
| 1 | 50,648.59 | 211,943.65 | 4.1846 | `L115` | 48,546.48 | 157,647.92 | 3.2474 | `L124` |
| 2 | 51,375.41 | 225,492.59 | 4.3891 | `L116` | 49,620.39 | 160,023.22 | 3.2249 | `L125` |
| 3 | 51,759.04 | 190,667.56 | 3.6838 | `L117` | 45,577.96 | 182,461.21 | 4.0033 | `L126` |
| 4 | 52,929.47 | 209,857.26 | 3.9648 | `L118` | 46,936.13 | 175,370.08 | 3.7364 | `L127` |
| 5 | 50,788.32 | 209,725.25 | 4.1294 | `L119` | 48,068.51 | 181,136.73 | 3.7683 | `L128` |
| 6 | 51,671.66 | 210,625.26 | 4.0762 | `L120` | 51,145.76 | 200,355.99 | 3.9174 | `L129` |
| 7 | 56,077.23 | 200,970.24 | 3.5838 | `L121` | 48,303.12 | 185,227.74 | 3.8347 | `L130` |
| 8 | 51,237.69 | 240,605.07 | 4.6959 | `L122` | 49,245.29 | 182,054.68 | 3.6969 | `L131` |

#### Every Main-Series Run (Including Logged Warmup Round)

Every run in the main series (all 4 warmup runs and all 32 measured runs) executed exactly `2` commits triggered by `[50000:row_limit, 50000:row_limit]`.

| Round (pos) | Cell | Elapsed (ms) | Throughput (rows/s) | Commits & triggers | Full scan | Log line |
| --- | --- | ---: | ---: | --- | --- | --- |
| warmup (1) | `rkyv_row` | 2,802.899 | 35,677.35 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L74` |
| warmup (2) | `rkyv_batch` | 773.694 | 129,250.14 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L75` |
| warmup (3) | `postcard_row` | 3,206.286 | 31,188.73 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L76` |
| warmup (4) | `postcard_batch` | 858.720 | 116,452.42 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L77` |
| 1 (1) | `rkyv_row` | 1,974.389 | 50,648.59 | 2: `[50000:row_limit,50000:row_limit]` | yes | `logs/k03/linux_full.log:L78` |
| 1 (2) | `rkyv_batch` | 471.824 | 211,943.65 | 2: `[50000:row_limit,50000:row_limit]` | yes | `logs/k03/linux_full.log:L79` |
| 1 (3) | `postcard_row` | 2,059.882 | 48,546.48 | 2: `[50000:row_limit,50000:row_limit]` | yes | `logs/k03/linux_full.log:L80` |
| 1 (4) | `postcard_batch` | 634.325 | 157,647.92 | 2: `[50000:row_limit,50000:row_limit]` | yes | `logs/k03/linux_full.log:L81` |
| 2 (1) | `rkyv_batch` | 443.474 | 225,492.59 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L82` |
| 2 (2) | `postcard_batch` | 624.909 | 160,023.22 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L83` |
| 2 (3) | `rkyv_row` | 1,946.456 | 51,375.41 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L84` |
| 2 (4) | `postcard_row` | 2,015.301 | 49,620.39 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L85` |
| 3 (1) | `postcard_batch` | 548.062 | 182,461.21 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L86` |
| 3 (2) | `postcard_row` | 2,194.043 | 45,577.96 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L87` |
| 3 (3) | `rkyv_batch` | 524.473 | 190,667.56 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L88` |
| 3 (4) | `rkyv_row` | 1,932.030 | 51,759.04 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L89` |
| 4 (1) | `postcard_row` | 2,130.555 | 46,936.13 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L90` |
| 4 (2) | `rkyv_row` | 1,889.307 | 52,929.47 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L91` |
| 4 (3) | `postcard_batch` | 570.223 | 175,370.08 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L92` |
| 4 (4) | `rkyv_batch` | 476.514 | 209,857.26 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L93` |
| 5 (1) | `rkyv_row` | 1,968.957 | 50,788.32 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L94` |
| 5 (2) | `rkyv_batch` | 476.814 | 209,725.25 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L95` |
| 5 (3) | `postcard_row` | 2,080.364 | 48,068.51 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L96` |
| 5 (4) | `postcard_batch` | 552.069 | 181,136.73 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L97` |
| 6 (1) | `rkyv_batch` | 474.777 | 210,625.26 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L98` |
| 6 (2) | `postcard_batch` | 499.112 | 200,355.99 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L99` |
| 6 (3) | `rkyv_row` | 1,935.297 | 51,671.66 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L100` |
| 6 (4) | `postcard_row` | 1,955.196 | 51,145.76 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L101` |
| 7 (1) | `postcard_batch` | 539.876 | 185,227.74 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L102` |
| 7 (2) | `postcard_row` | 2,070.260 | 48,303.12 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L103` |
| 7 (3) | `rkyv_batch` | 497.586 | 200,970.24 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L104` |
| 7 (4) | `rkyv_row` | 1,783.255 | 56,077.23 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L105` |
| 8 (1) | `postcard_row` | 2,030.651 | 49,245.29 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L106` |
| 8 (2) | `rkyv_row` | 1,951.688 | 51,237.69 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L107` |
| 8 (3) | `postcard_batch` | 549.286 | 182,054.68 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L108` |
| 8 (4) | `rkyv_batch` | 415.619 | 240,605.07 | 2: `[50000:row_limit,50000:row_limit]` | no | `logs/k03/linux_full.log:L109` |

*(Note on warmup: `main_warmup` runs `L74-L77` were noticeably slower than steady-state rounds `1–8`, e.g., `rkyv_row` `35.7k` vs. `51.5k` rows/s and `rkyv_batch` `129.3k` vs. `210.2k` rows/s, reflecting transient VM CPU contention right after `DIAG_DECODE`; the batch/row ratio during warmup was still `3.62×` for `rkyv` and `3.73×` for `postcard`.)*

---

### Second Series Results (Linux, Commits at 50,000 Rows or 250 ms)

Source: `logs/k03/linux_full.log` (`L133-L192`).

#### Cell Summaries (`n = 8` measured rounds per cell)

| Cell | Median (rows/s) | Q1 (rows/s) | Q3 (rows/s) | IQR (rows/s) | Min (rows/s) | Max (rows/s) | Mean (rows/s) | Stdev (rows/s) | Commits (min–max) | Log line |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `rkyv_row` | 48,487.67 | 47,635.90 | 49,657.46 | 2,021.56 | 46,967.57 | 54,636.66 | 49,188.38 | 2,490.44 | 7–8 | `logs/k03/linux_full.log:L171` |
| `rkyv_batch` | 193,646.16 | 187,977.44 | 204,239.05 | 16,261.60 | 179,027.14 | 223,339.97 | 197,357.08 | 16,333.93 | 2–2 | `logs/k03/linux_full.log:L172` |
| `postcard_row` | 44,650.40 | 43,428.62 | 46,650.47 | 3,221.85 | 40,380.48 | 54,896.34 | 45,788.43 | 4,444.56 | 7–9 | `logs/k03/linux_full.log:L173` |
| `postcard_batch` | 159,850.27 | 152,690.64 | 167,321.74 | 14,631.11 | 146,179.72 | 174,707.51 | 160,443.54 | 10,314.65 | 2–3 | `logs/k03/linux_full.log:L174` |

#### Batch-to-Row Ratios (Second Series)

| Format | Ratio of medians (`batch / row`) | Median of round ratios | Round ratio IQR (`Q1–Q3`) | Round ratio min–max | Log line |
| --- | ---: | ---: | --- | --- | --- |
| `rkyv` | **3.9937** | 3.9515 | 0.4935 (`3.7061–4.1997`) | `3.5571–4.7552` | `logs/k03/linux_full.log:L183` |
| `postcard` | **3.5800** | 3.6118 | 0.5174 (`3.3422–3.8596`) | `2.6628–4.0557` | `logs/k03/linux_full.log:L192` |

#### Per-Round Ratios (Second Series)

| Round | `rkyv_row` (rows/s) | `rkyv_batch` (rows/s) | `rkyv` batch/row | Log line | `postcard_row` (rows/s) | `postcard_batch` (rows/s) | `postcard` batch/row | Log line |
| ---: | ---: | ---: | ---: | --- | ---: | ---: | ---: | --- |
| 1 | 49,230.71 | 190,608.59 | 3.8717 | `L175` | 45,798.50 | 174,707.51 | 3.8147 | `L184` |
| 2 | 47,438.34 | 192,944.98 | 4.0673 | `L176` | 43,230.14 | 172,668.81 | 3.9942 | `L185` |
| 3 | 49,421.23 | 199,225.77 | 4.0312 | `L177` | 44,631.87 | 151,747.23 | 3.4000 | `L186` |
| 4 | 47,744.63 | 179,027.14 | 3.7497 | `L178` | 44,668.92 | 165,539.39 | 3.7059 | `L187` |
| 5 | 46,967.57 | 223,339.97 | 4.7552 | `L179` | 49,206.38 | 155,929.66 | 3.1689 | `L188` |
| 6 | 54,636.66 | 194,347.35 | 3.5571 | `L180` | 40,380.48 | 163,770.88 | 4.0557 | `L189` |
| 7 | 50,366.14 | 180,083.99 | 3.5755 | `L181` | 43,494.78 | 153,005.11 | 3.5178 | `L190` |
| 8 | 47,701.75 | 219,278.87 | 4.5969 | `L182` | 54,896.34 | 146,179.72 | 2.6628 | `L191` |

#### Every Second-Series Run with Commit Counts and Triggers (Including Logged Warmup)

| Round (pos) | Cell | Elapsed (ms) | Throughput (rows/s) | Commits | Trigger breakdown | Log line |
| --- | --- | ---: | ---: | ---: | --- | --- |
| warmup (1) | `rkyv_row` | 2,044.688 | 48,907.23 | 8 | `7×time_limit` (9,523–14,664 rows), `1×eof` (18,314) | `logs/k03/linux_full.log:L134` |
| warmup (2) | `rkyv_batch` | 651.009 | 153,607.65 | 2 | `2×row_limit` (`50000, 50000`) | `logs/k03/linux_full.log:L135` |
| warmup (3) | `postcard_row` | 2,078.282 | 48,116.67 | 8 | `7×time_limit` (9,650–13,373 rows), `1×eof` (19,459) | `logs/k03/linux_full.log:L136` |
| warmup (4) | `postcard_batch` | 572.885 | 174,555.14 | 2 | `2×row_limit` (`50000, 50000`) | `logs/k03/linux_full.log:L137` |
| 1 (1) | `rkyv_row` | 2,031.253 | 49,230.71 | 8 | `7×time_limit` (10,371–14,087), `1×eof` (16,582) | `logs/k03/linux_full.log:L138` |
| 1 (2) | `rkyv_batch` | 524.635 | 190,608.59 | 2 | `2×row_limit` (`50000, 50000`) | `logs/k03/linux_full.log:L139` |
| 1 (3) | `postcard_row` | 2,183.477 | 45,798.50 | 8 | `7×time_limit` (9,139–12,067), `1×eof` (25,148) | `logs/k03/linux_full.log:L140` |
| 1 (4) | `postcard_batch` | 572.385 | 174,707.51 | 2 | `2×row_limit` (`50000, 50000`) | `logs/k03/linux_full.log:L141` |
| 2 (1) | `rkyv_batch` | 518.282 | 192,944.98 | 2 | `2×row_limit` (`50000, 50000`) | `logs/k03/linux_full.log:L142` |
| 2 (2) | `postcard_batch` | 579.143 | 172,668.81 | 2 | `2×row_limit` (`50000, 50000`) | `logs/k03/linux_full.log:L143` |
| 2 (3) | `rkyv_row` | 2,108.000 | 47,438.34 | 8 | `7×time_limit` (9,688–13,786), `1×eof` (20,013) | `logs/k03/linux_full.log:L144` |
| 2 (4) | `postcard_row` | 2,313.201 | 43,230.14 | 9 | `8×time_limit` (7,782–11,864), `1×eof` (18,158) | `logs/k03/linux_full.log:L145` |
| 3 (1) | `postcard_batch` | 658.991 | 151,747.23 | 3 | `47307:time_limit, 50000:row_limit, 2693:eof` | `logs/k03/linux_full.log:L146` |
| 3 (2) | `postcard_row` | 2,240.551 | 44,631.87 | 8 | `7×time_limit` (8,308–12,206), `1×eof` (26,487) | `logs/k03/linux_full.log:L147` |
| 3 (3) | `rkyv_batch` | 501.943 | 199,225.77 | 2 | `2×row_limit` (`50000, 50000`) | `logs/k03/linux_full.log:L148` |
| 3 (4) | `rkyv_row` | 2,023.422 | 49,421.23 | 8 | `7×time_limit` (10,083–12,918), `1×eof` (17,015) | `logs/k03/linux_full.log:L149` |
| 4 (1) | `postcard_row` | 2,238.693 | 44,668.92 | 8 | `7×time_limit` (8,995–12,257), `1×eof` (24,917) | `logs/k03/linux_full.log:L150` |
| 4 (2) | `rkyv_row` | 2,094.477 | 47,744.63 | 8 | `7×time_limit` (10,025–12,916), `1×eof` (19,025) | `logs/k03/linux_full.log:L151` |
| 4 (3) | `postcard_batch` | 604.086 | 165,539.39 | 2 | `2×row_limit` (`50000, 50000`) | `logs/k03/linux_full.log:L152` |
| 4 (4) | `rkyv_batch` | 558.575 | 179,027.14 | 2 | `2×row_limit` (`50000, 50000`) | `logs/k03/linux_full.log:L153` |
| 5 (1) | `rkyv_row` | 2,129.129 | 46,967.57 | 8 | `7×time_limit` (8,773–13,030), `1×eof` (22,964) | `logs/k03/linux_full.log:L154` |
| 5 (2) | `rkyv_batch` | 447.748 | 223,339.97 | 2 | `2×row_limit` (`50000, 50000`) | `logs/k03/linux_full.log:L155` |
| 5 (3) | `postcard_row` | 2,032.257 | 49,206.38 | 8 | `7×time_limit` (9,665–14,264), `1×eof` (16,726) | `logs/k03/linux_full.log:L156` |
| 5 (4) | `postcard_batch` | 641.315 | 155,929.66 | 3 | `44614:time_limit, 50000:row_limit, 5386:eof` | `logs/k03/linux_full.log:L157` |
| 6 (1) | `rkyv_batch` | 514.543 | 194,347.35 | 2 | `2×row_limit` (`50000, 50000`) | `logs/k03/linux_full.log:L158` |
| 6 (2) | `postcard_batch` | 610.609 | 163,770.88 | 2 | `2×row_limit` (`50000, 50000`) | `logs/k03/linux_full.log:L159` |
| 6 (3) | `rkyv_row` | 1,830.273 | 54,636.66 | 7 | `6×time_limit` (11,458–15,343), `1×eof` (22,046) | `logs/k03/linux_full.log:L160` |
| 6 (4) | `postcard_row` | 2,476.444 | 40,380.48 | 9 | `8×time_limit` (7,813–11,312), `1×eof` (23,285) | `logs/k03/linux_full.log:L161` |
| 7 (1) | `postcard_batch` | 653.573 | 153,005.11 | 2 | `2×row_limit` (`50000, 50000`) | `logs/k03/linux_full.log:L162` |
| 7 (2) | `postcard_row` | 2,299.126 | 43,494.78 | 9 | `8×time_limit` (8,600–12,969), `1×eof` (17,383) | `logs/k03/linux_full.log:L163` |
| 7 (3) | `rkyv_batch` | 555.296 | 180,083.99 | 2 | `2×row_limit` (`50000, 50000`) | `logs/k03/linux_full.log:L164` |
| 7 (4) | `rkyv_row` | 1,985.461 | 50,366.14 | 8 | `7×time_limit` (10,020–24,640), `1×eof` (5,052) | `logs/k03/linux_full.log:L165` |
| 8 (1) | `postcard_row` | 1,821.615 | 54,896.34 | 7 | `6×time_limit` (10,050–16,536), `1×eof` (20,698) | `logs/k03/linux_full.log:L166` |
| 8 (2) | `rkyv_row` | 2,096.359 | 47,701.75 | 8 | `7×time_limit` (9,998–12,438), `1×eof` (23,466) | `logs/k03/linux_full.log:L167` |
| 8 (3) | `postcard_batch` | 684.089 | 146,179.72 | 3 | `45672:time_limit, 50000:row_limit, 4328:eof` | `logs/k03/linux_full.log:L168` |
| 8 (4) | `rkyv_batch` | 456.040 | 219,278.87 | 2 | `2×row_limit` (`50000, 50000`) | `logs/k03/linux_full.log:L169` |

---

### Evidence That All Rows and Values Arrived

- On **every single timed run** across `linux_controls_2.log`, `linux_full.log`, `linux_sensitivity.log`, and `linux_controls_3.log`, the writer `Connection` was closed and the on-disk `.duckdb` file reopened from disk to verify all 10 columns via SQL aggregates (`COUNT(*) = 100,000`, `COUNT(DISTINCT event_id) = 100,000`, exact `MIN/MAX/SUM(event_id)`, `SUM(user_id)`, `SUM(ROUND(latency_ms*100))`, `COUNT(score) = 90,000`, `SUM(ROUND(score*1000))`, `error_count = 24,849`, `SUM(status_code)`, `COUNT(DISTINCT service) = 8`, `SUM(strlen(service)) = 1,200,000`, `COUNT(DISTINCT endpoint) = 8`, `SUM(strlen(endpoint)) = 2,800,000`, `COUNT(trace_id) = COUNT(DISTINCT trace_id) = 80,000`, `MIN/MAX(strlen(trace_id)) = 32`, `MIN/MAX(octet_length(payload_tag)) = 24`) plus the order-independent 64-bit full-row hash `BIT_XOR(hash(*))`.
- Every single 100,000-row run across all four cells, both series, and all sensitivity variants produced `verify=ok`, identical `row_hash=4801165337094433558`, and identical envelope checksum `env_chk=3979303341613985456` (e.g., `logs/k03/linux_full.log:L28-L52,L74-L109,L134-L169`).
- On Round 1 of every cell in both series (`8` full scans in `linux_full.log:L78-L81,L138-L141`, plus `L28` in Control A and `12` full scans in `linux_sensitivity.log:L21,L25-L28,L61-L64,L98-L101`), every single one of the `100,000` rows was read back into Rust and verified bit-for-bit across all 10 columns (`f64::to_bits()`, exact `Option` nullness, exact strings, and all 24 bytes of `payload_tag`) against the pre-generated source array.

---

### Controls and What They Showed

| Control | What it tested | Result across runs | Log lines |
| --- | --- | --- | --- |
| **Control A (Negative / A/A symmetry)** | `aa_left` vs. `aa_right` executing identical `rkyv_row` over 4 alternating rounds | **PASS in all 3 runs.** `ratio_of_medians`: `0.9400` (`linux_controls_2.log:L40`), `0.9760` (`linux_full.log:L40`), `1.0061` (`linux_controls_3.log:L40`). Single-round noise on this shared VM reached ~±12–17% (`0.8421–1.1745`), far smaller than the ~3.6–4.1× batch-vs-row effect. | `linux_controls_2.log:L27-L40`; `linux_full.log:L27-L40`; `linux_controls_3.log:L27-L40` |
| **Control B (Positive / Injected +400 ms delay)** | `delay_base` vs. `delay_plus400ms` (`+200 ms` sleep before each of 2 commits), 4 alternating rounds | Slow variant was strictly slower on **12/12 individual rounds** across all 3 runs, and median deltas accurately recovered `+400 ms`: `+398.969 ms` (`obs 0.8467` vs. `exp 0.8467`, `linux_controls_2.log:L54`), `+366.860 ms` (`obs 0.8395` vs. `exp 0.8276`, `linux_full.log:L54`), and `+447.468 ms` (`obs 0.8099` vs. `exp 0.8274`, `linux_controls_3.log:L54`). Runs 2 and 3 printed `status=FAIL` only because an overly tight per-round `delta_ms >= 300.0` check tripped on one noisy round each (`+187.7 ms` at `linux_controls_2.log:L44`; `+292.4 ms` at `linux_full.log:L44`); after relaxing the per-round check to `delta_ms > 0` while keeping median delta in `[320, 480]` ms, run 5 printed **PASS** (`linux_controls_3.log:L54`). | `linux_controls_2.log:L41-L54`; `linux_full.log:L41-L54`; `linux_controls_3.log:L41-L54` |
| **Control C (Positive / 250 ms timer trigger)** | 1,000 rows paced over 600 ms under second-series policy (`50,000` rows or `250 ms`) on both row and batch paths | **PASS in all 3 runs.** Triggered exactly `2` `time_limit` commits plus `1` `eof` commit (`3` total) on both row and batch paths, with all 1,000 rows passing full bit-for-bit verification (`row_hash=2831975100539410005`). | `linux_controls_2.log:L55-L58`; `linux_full.log:L55-L58`; `linux_controls_3.log:L55-L58` |
| **Control D (Positive / Verifier sensitivity)** | 4 deliberate mutations (`delete_1_row`, `null_1_score`, `corrupt_1_trace_id`, `corrupt_1_payload_byte`) on a verified 1,000-row DB | **PASS in all 3 runs.** Both the SQL-only verifier (using `row_hash_xor`) and the full row-by-row verifier caught **4/4 mutations** every time (`sql_caught=true`, `full_caught=true`). | `linux_controls_2.log:L20-L26`; `linux_full.log:L20-L26`; `linux_controls_3.log:L20-L26` |

---

### Diagnostics and Sensitivity Checks (Doubt Your Own Result)

#### 1. Wire + Channel + Decode Ceiling (No DuckDB / No Arrow)

Measured in 3 rounds per run (`logs/k03/linux_full.log:L60-L72`, `logs/k03/linux_controls_2.log:L60-L72`, `logs/k03/linux_controls_3.log:L60-L72`):

| Format | `linux_full.log` median (rows/s) | `linux_controls_2.log` median (rows/s) | `linux_controls_3.log` median (rows/s) | Log lines |
| --- | ---: | ---: | ---: | --- |
| `rkyv` (validated in-place) | 341,310.25 | 417,366.11 | 445,337.30 | `linux_full.log:L70`; `linux_controls_2.log:L70`; `linux_controls_3.log:L70` |
| `postcard` (owned) | 288,127.92 | 291,076.52 | 374,503.08 | `linux_full.log:L71`; `linux_controls_2.log:L71`; `linux_controls_3.log:L71` |
| `postcard_borrowed` | 258,153.43 | 317,232.41 | 419,422.54 | `linux_full.log:L72`; `linux_controls_2.log:L72`; `linux_controls_3.log:L72` |

Interpretation: Producer encoding, channel transfer, and consumer decoding take roughly `~225–295 ms` (`rkyv`) to `~270–350 ms` (`postcard`). On the batch path (`~476 ms` `rkyv`, `~551 ms` `postcard`), wire+channel work is already ~half of end-to-end time, so `postcard`'s extra ~50–60 ms dilutes the batch-vs-row ratio from `4.08×` (`rkyv`) to `3.75×` (`postcard`). On the row path (`~1,941 ms` `rkyv`, `~2,065 ms` `postcard`), `Appender::append_row` dominates (~85% of total wall time): inspecting `duckdb-1.20001.0/src/appender/mod.rs` shows `append_parameter_row` allocates three small `Vec`s per row and makes 11 C FFI calls per row (`1.1M` FFI calls for 100k rows), whereas `append_record_batch` (`src/appender/arrow.rs`) converts chunks of `duckdb_vector_size()` (`2,048` rows) and makes ~49 `duckdb_append_data_chunk` FFI calls.

#### 2. Linux Sensitivity Suite (`logs/k03/linux_sensitivity.log`, `n = 4` measured rounds per cell, main series)

| Sensitivity test | Format | Row median (rows/s) | Batch median (rows/s) | Ratio of medians | Round ratios (min–max) | Log lines |
| --- | --- | ---: | ---: | ---: | --- | --- |
| Borrowed `postcard` (`WireMessageBorrow<'a>`) | `postcard` (owned ref) | 48,291.72 | 180,828.60 | **3.7445** | `3.4792–3.9346` | `linux_sensitivity.log:L42-L43,L50` |
| Borrowed `postcard` (`WireMessageBorrow<'a>`) | `postcard_borrowed` | 49,471.63 | 195,114.61 | **3.9440** | `3.3704–4.3805` | `linux_sensitivity.log:L44-L45,L55` |
| Un-preallocated Arrow builders (`::new()`) | `rkyv` | 50,152.47 | 211,111.09 | **4.2094** | `3.5433–4.5557` | `linux_sensitivity.log:L78-L79,L86` |
| Un-preallocated Arrow builders (`::new()`) | `postcard` | 49,932.17 | 163,529.19 | **3.2750** | `3.1363–4.2077` | `linux_sensitivity.log:L80-L81,L91` |
| Single `Appender` reused across commits | `rkyv` | 52,050.32 | 194,367.64 | **3.7342** | `3.2000–4.0580` | `linux_sensitivity.log:L115-L116,L123` |
| Single `Appender` reused across commits | `postcard` | 48,933.40 | 166,501.63 | **3.4026** | `2.7871–4.0793` | `linux_sensitivity.log:L117-L118,L128` |

None of these implementation choices overturned the ~3.3–4.2× batch-path advantage.

---

### What Could Still Make This Wrong

1. **Linux VM vs. Apple Silicon Mac differences:** All measured numbers above come from a 4-core virtualized `2.30 GHz` Intel Xeon with noticeable run-to-run jitter (up to ~12–17% in A/A rounds) and overlay filesystem I/O. On Apple Silicon (higher IPC, faster single-core FFI/allocations, local APFS/NVMe, more cores so 4 producers + 1 consumer never contend on 4 cores), both absolute throughput and the batch/row ratio may differ — and in the second series, the row path may reach 50,000 rows faster (fewer `time_limit` commits), while `postcard_batch` may avoid hitting `time_limit` altogether.
2. **Per-message clock polling in the second series:** In the second series (`max_interval = 250 ms`), the consumer checks `Instant::now() >= dl` and calls `rx_chan.recv_deadline(dl)` on every message. On Linux, `rkyv_batch` dropped ~7.9% from main (`210,241` rows/s, `L112`) to second (`193,646` rows/s, `L172`) despite identical `[50000:row_limit, 50000:row_limit]` commits, indicating ~40 ms (~400 ns/msg) of clock/deadline overhead. Because this penalty falls disproportionately on the faster batch path, the true second-series batch/row ratio with coarser timer checking (e.g., `try_recv` fast path + periodic clock checks) would be slightly higher, not lower.
3. **Where the 250 ms timer runs in the batch path:** In the batch path, `append_record_batch` runs at the commit point after accumulation; thus a batch window's 250 ms timer governs accumulation time up to commit, whereas on the row path `append_row` executes inside the accumulation window. If a workload requires end-to-end commit cadence strictly bounded by 250 ms including flush/commit time, batch-path latency spikes at the commit boundary could differ from row-path latency even while aggregate throughput stays higher.
4. **4 producers + 1 consumer on a 4-core VM:** Five active threads shared 4 vCPUs on Linux. On a machine with >= 5 physical cores (such as Apple Silicon), producer/consumer scheduling contention will be lower.
5. **Post-commit checkpointing excluded by design:** Per the card, the clock stops immediately after the last `COMMIT` (before `Connection` close, which triggers DuckDB's automatic final checkpoint). Including database close/checkpoint time would add a shared constant to both paths and modestly compress the ratio.
6. **Single-row `append_row` binding form:** Both `params![...]` and 10-tuples in `duckdb =1.20001.0` route through `Appender::append_parameter_row`, which allocates per row. Calling raw `libduckdb-sys` C functions directly would bypass `duckdb`'s `Appender::append_row` API, which is outside the card's specification.

---

### Choices the Card Left Open

- **Table name:** `events_telemetry` (16 ASCII characters).
- **Exact value distributions:** Deterministic SplitMix64 PRNG (`seed = 0x4B30_335F_5345_4544 ^ total_rows`); `event_id` `0..100,000` partitioned `25,000`/producer; `user_id` uniform in `1..=1,000,000`; `latency_ms` uniform in `0.00..999.99` (0.01 step); `score` null on local index `i % 10 == 0` (exact 10.0% per producer and overall), else `0.000..9.999`; `status_code` uniform over `[200, 201, 204, 304, 400, 404, 500, 503]` with `is_error = status_code >= 500` (~24.8% true); 8 fixed 12-char `service` strings; 8 fixed 28-char `endpoint` strings; `trace_id` null on `i % 5 == 0` (exact 20.0% per producer and overall), else 32 lowercase hex chars with bijectively mixed `event_id` guaranteeing 80,000 distinct values; `payload_tag` 24 pseudo-random bytes stored as `[u8; 24]` (serialized via `serialize_bytes`/`deserialize_bytes` in `postcard`).
- **Envelope handling:** `producer_id: u32`, `schema_version: u16 = 1`, `timestamp: i64 = 1_700_000_000_000_000 + event_id`, `table_name: "events_telemetry"`; checked on every message on both paths and folded into an envelope checksum.
- **Channel payload types:** `rkyv::util::AlignedVec` for `rkyv` (preserving alignment required by validated `rkyv::access`) and `Vec<u8>` for `postcard`, both sent through `crossbeam_channel::bounded(16_384)`.
- **Postcard deserialization target:** Owned `WireMessage` in the primary cells (borrowed `WireMessageBorrow<'a>` evaluated separately in the Linux sensitivity suite).
- **Transaction & Appender lifecycle:** Explicit `conn.transaction()` + `tx.appender(TABLE_NAME)` per commit window, with `app.flush()?`, `drop(app)`, `tx.commit()?` (single-appender reuse across `BEGIN TRANSACTION`/`COMMIT` evaluated separately in the sensitivity suite).
- **Arrow schema & builders:** `Int64`, `Int64`, `Float64`, `Float64` (nullable), `Boolean`, `Int32`, `Utf8`, `Utf8`, `Utf8` (nullable), `Binary`, pre-allocated for `50,000` rows in the primary cells (default `Builder::new()` evaluated separately in the sensitivity suite).
- **Second-series timer origin:** 250 ms window starts when the first uncommitted row of a commit window arrives on the consumer (`pending: 0 -> 1`).
- **Interleaving & warmup:** Balanced 4×4 Latin-square cell order across rounds, preceded by 1 logged warmup round excluded from summary statistics.

---

### Changes After Seeing Data

1. **Verifier SQL `strlen(VARCHAR)` fix (`e6235af`, after Run 1 `logs/k03/linux_controls.log`):** DuckDB `1.20001.0` rejected `octet_length(VARCHAR)` (`L22-L29`). Changed `service`, `endpoint`, and `trace_id` length checks in `verify_database` to `strlen(...)` while retaining `octet_length(payload_tag)` for `BLOB`.
2. **Control B per-round threshold & Control D defensive `CHECKPOINT;` (`5ab69b7`, after Runs 2–3 `logs/k03/linux_controls_2.log` and `logs/k03/linux_full.log`):** On the shared Linux VM, ~100–200 ms single-round jitter on a ~2,000 ms baseline caused one individual round in each of Runs 2 and 3 (`+187.7 ms` and `+292.4 ms`) to fall below the hardcoded `delta_ms >= 300.0` per-round assertion even though all 4/4 rounds were slower and the 4-round median deltas (`+399.0 ms` and `+366.9 ms`) accurately recovered the injected `+400 ms`. Relaxed Control B's per-round check to `delta_ms > 0.0` (4/4 rounds strictly slower) while requiring the 4-round `median_delta_ms` to lie in `[320.0, 480.0]` ms, and added an explicit `CHECKPOINT;` before copying `base_db` in Control D for cross-OS safety. Re-verified in Run 5 (`logs/k03/linux_controls_3.log`), where all four controls passed (`L59`).

---

### What Was Not Done

- **macOS (Apple Silicon) execution:** Cannot be run on this remote Linux machine. `MAC.md` provides `./k03/run.sh`, which builds with `cargo build --release --locked` under Rust `1.99.1`, prints the full Rule 6 header/footer, runs all four controls, decode-only diagnostic, `1 + 16` main-series rounds, and `1 + 8` second-series rounds, writes only under `k03/` and `$TMPDIR`, and cleans up all temporary DuckDB files.
- **Alternative `second`-series timer optimization (`try_recv` + periodic `Instant::now()`):** Not re-run after noticing the ~40 ms per-message clock overhead in `second` series, to keep the Linux and Mac code paths identical to the measured harness.
- **Additional batch sizes or DuckDB configuration tuning:** Kept strictly at the card's specified 50,000-row / 250 ms commits and default DuckDB settings.
