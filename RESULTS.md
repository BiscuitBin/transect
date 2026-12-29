# Experimental Results

Host environment for all remote Linux runs: Linux `6.18.65` (`x86_64`, KVM VM), 4 cores (`Intel Xeon Platinum 8581C @ 2.10 GHz`), 15 GiB RAM, `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, CPython `3.12.16` (GIL enabled). Every number below cites its raw log file and 1-based line number.

---

## Card k06: Two ways of moving Arrow batches over a Unix socket

### Answers

- **Overall:** Which transport is faster **depends strongly on the Unix socket buffer size**. With a 4 MiB socket buffer request (granted 8 MiB on Linux) or at Linux's default socket buffer (~208 KiB), **Stream** reaches ~2,700–3,900 MB/s and beats **Descriptor** (~2,000–2,600 MB/s); with a 32 KiB request (granted 64 KiB), Stream drops to ~1,100–1,560 MB/s and **Descriptor wins decisively** (~2,100–2,640 MB/s).
- **Part A (Stream 4 MiB, Descriptor 32 KiB):** Stream won **16/20** like-for-like pairs in run 1 (`logs/k06/run1_main.log:64`) and **18/20** in the clean replication run (`logs/k06/run3_replication.log:64`). **39/40** cells were ≥ 1,000 MB/s in run 1 (`logs/k06/run1_main.log:64`) and **40/40** in run 3 (`logs/k06/run3_replication.log:64`).
- **Part B (Both 32 KiB):** Descriptor won **19/20** like-for-like pairs in run 1 (`logs/k06/run1_main.log:110`) and **19/20** in run 3 (`logs/k06/run3_replication.log:110`). **35/40** cells were ≥ 1,000 MB/s in run 1 (`logs/k06/run1_main.log:110`) and **38/40** in run 3 (`logs/k06/run3_replication.log:110`).
- **Part C (Stream at system default):** At Linux's default socket buffer (212,992 B granted on both ends), Stream reached cell medians of **2,690–3,322 MB/s** in run 1 (`logs/k06/run1_main.log:132-135`) and **3,051–3,492 MB/s** in run 3 (`logs/k06/run3_replication.log:132-135`), with **20/20** cells ≥ 1,000 MB/s in both runs (`logs/k06/run1_main.log:136`, `logs/k06/run3_replication.log:136`).

### Granted socket buffer sizes

Linux doubles requested `SO_SNDBUF`/`SO_RCVBUF` values (up to `2 * wmem_max`/`2 * rmem_max`, here `2 * 4,194,304 = 8,388,608` B) and returns the doubled value via `getsockopt`, with zero `setsockopt` errors on either end (`errs=none/none/none/none`):

| Condition | Requested | Producer `SO_SNDBUF` / `SO_RCVBUF` | Consumer `SO_SNDBUF` / `SO_RCVBUF` | Log line |
| --- | ---: | ---: | ---: | --- |
| Part A — Stream | 4,194,304 B (4 MiB) | 8,388,608 / 8,388,608 B | 8,388,608 / 8,388,608 B | `logs/k06/run1_main.log:20` |
| Part A — Descriptor | 32,768 B (32 KiB) | 65,536 / 65,536 B | 65,536 / 65,536 B | `logs/k06/run1_main.log:21` |
| Part B — Both | 32,768 B (32 KiB) | 65,536 / 65,536 B | 65,536 / 65,536 B | `logs/k06/run1_main.log:66-67` |
| Part C — Stream default | system default | 212,992 / 212,992 B | 212,992 / 212,992 B | `logs/k06/run1_main.log:112` |

### Summary by part and cell (MB/s = `10^6` column bytes/s)

| Part | Cell | Run 1 Stream med (min–max) | Run 1 Desc med (min–max) | Run 1 line | Run 3 Stream med (min–max) | Run 3 Desc med (min–max) | Run 3 line |
| --- | --- | ---: | ---: | --- | ---: | ---: | --- |
| A | `64KiB_stride` | 3180.191 (2443.204–3770.084) | 2003.504 (1894.439–2413.711) | `logs/k06/run1_main.log:60` | 3406.166 (1606.097–4207.675) | 2188.442 (1641.271–2277.822) | `logs/k06/run3_replication.log:60` |
| A | `64KiB_full` | 2717.995 (630.361–3490.527) | 2087.995 (1282.243–2124.623) | `logs/k06/run1_main.log:61` | 3355.213 (3265.784–3669.244) | 2132.544 (1426.938–2486.401) | `logs/k06/run3_replication.log:61` |
| A | `1MiB_stride` | 2113.234 (1173.495–4509.056) | 2527.695 (1883.685–2825.309) | `logs/k06/run1_main.log:62` | 3493.812 (3121.956–3817.986) | 2588.776 (2191.646–2693.122) | `logs/k06/run3_replication.log:62` |
| A | `1MiB_full` | 3884.690 (3430.322–3971.813) | 2146.227 (1212.973–3105.075) | `logs/k06/run1_main.log:63` | 3306.031 (2794.993–3916.895) | 2362.314 (1389.077–2962.795) | `logs/k06/run3_replication.log:63` |
| B | `64KiB_stride` | 1413.779 (779.212–1511.704) | 2111.061 (834.111–2589.878) | `logs/k06/run1_main.log:106` | 1398.179 (828.534–1724.417) | 2374.757 (2181.846–2842.182) | `logs/k06/run3_replication.log:106` |
| B | `64KiB_full` | 1470.265 (954.475–1547.853) | 2111.503 (1591.376–2228.613) | `logs/k06/run1_main.log:107` | 1560.737 (1449.164–1647.511) | 2127.929 (1925.996–2269.911) | `logs/k06/run3_replication.log:107` |
| B | `1MiB_stride` | 1123.394 (790.995–1419.123) | 2534.237 (2400.239–2608.836) | `logs/k06/run1_main.log:108` | 1382.359 (1352.084–1395.808) | 2446.470 (1850.328–2630.450) | `logs/k06/run3_replication.log:108` |
| B | `1MiB_full` | 1441.155 (1132.095–1555.054) | 2642.468 (2394.421–2862.845) | `logs/k06/run1_main.log:109` | 1440.951 (760.364–1468.852) | 2491.643 (1132.286–3412.841) | `logs/k06/run3_replication.log:109` |
| C | `64KiB_stride` | 2689.747 (1194.706–3280.479) | — | `logs/k06/run1_main.log:132` | 3180.160 (1853.236–3271.198) | — | `logs/k06/run3_replication.log:132` |
| C | `64KiB_full` | 3321.811 (3170.688–3490.300) | — | `logs/k06/run1_main.log:133` | 3212.724 (2239.975–3545.470) | — | `logs/k06/run3_replication.log:133` |
| C | `1MiB_stride` | 3315.815 (2718.202–4203.368) | — | `logs/k06/run1_main.log:134` | 3051.242 (1203.431–3492.350) | — | `logs/k06/run3_replication.log:134` |
| C | `1MiB_full` | 3296.516 (2053.779–3870.970) | — | `logs/k06/run1_main.log:135` | 3491.699 (3426.376–3919.385) | — | `logs/k06/run3_replication.log:135` |

### Per-cell, per-run throughput (every cell of every run)

#### Primary run (`logs/k06/run1_main.log`, commit `8d09ea8`)

| Part | Run | Cell | Stream MB/s (line) | Descriptor MB/s (line) | Pair winner |
| --- | ---: | --- | ---: | ---: | --- |
| A | 0 | `64KiB_stride` | 2443.204 (`:20`) | 2234.092 (`:21`) | stream |
| A | 0 | `64KiB_full` | 630.361 (`:23`) | 2114.402 (`:22`) | descriptor |
| A | 0 | `1MiB_stride` | 3757.357 (`:24`) | 2825.309 (`:25`) | stream |
| A | 0 | `1MiB_full` | 3889.876 (`:27`) | 3105.075 (`:26`) | stream |
| A | 1 | `64KiB_stride` | 3180.191 (`:29`) | 2413.711 (`:28`) | stream |
| A | 1 | `64KiB_full` | 3490.527 (`:30`) | 2053.342 (`:31`) | stream |
| A | 1 | `1MiB_stride` | 2113.234 (`:33`) | 2683.807 (`:32`) | descriptor |
| A | 1 | `1MiB_full` | 3971.813 (`:34`) | 3005.180 (`:35`) | stream |
| A | 2 | `64KiB_stride` | 3287.179 (`:36`) | 1960.596 (`:37`) | stream |
| A | 2 | `64KiB_full` | 2271.554 (`:39`) | 1282.243 (`:38`) | stream |
| A | 2 | `1MiB_stride` | 1245.187 (`:40`) | 2237.905 (`:41`) | descriptor |
| A | 2 | `1MiB_full` | 3884.690 (`:43`) | 1420.256 (`:42`) | stream |
| A | 3 | `64KiB_stride` | 3770.084 (`:45`) | 1894.439 (`:44`) | stream |
| A | 3 | `64KiB_full` | 2717.995 (`:46`) | 2124.623 (`:47`) | stream |
| A | 3 | `1MiB_stride` | 1173.495 (`:49`) | 2527.695 (`:48`) | descriptor |
| A | 3 | `1MiB_full` | 3430.322 (`:50`) | 1212.973 (`:51`) | stream |
| A | 4 | `64KiB_stride` | 3011.184 (`:52`) | 2003.504 (`:53`) | stream |
| A | 4 | `64KiB_full` | 3317.920 (`:55`) | 2087.995 (`:54`) | stream |
| A | 4 | `1MiB_stride` | 4509.056 (`:56`) | 1883.685 (`:57`) | stream |
| A | 4 | `1MiB_full` | 3531.079 (`:59`) | 2146.227 (`:58`) | stream |
| B | 0 | `64KiB_stride` | 1511.704 (`:66`) | 1595.543 (`:67`) | descriptor |
| B | 0 | `64KiB_full` | 1470.265 (`:69`) | 2164.720 (`:68`) | descriptor |
| B | 0 | `1MiB_stride` | 790.995 (`:70`) | 2400.239 (`:71`) | descriptor |
| B | 0 | `1MiB_full` | 1441.155 (`:73`) | 2862.845 (`:72`) | descriptor |
| B | 1 | `64KiB_stride` | 1445.075 (`:75`) | 2111.061 (`:74`) | descriptor |
| B | 1 | `64KiB_full` | 1197.573 (`:76`) | 2111.503 (`:77`) | descriptor |
| B | 1 | `1MiB_stride` | 1123.394 (`:79`) | 2608.836 (`:78`) | descriptor |
| B | 1 | `1MiB_full` | 1430.025 (`:80`) | 2769.906 (`:81`) | descriptor |
| B | 2 | `64KiB_stride` | 779.212 (`:82`) | 2589.878 (`:83`) | descriptor |
| B | 2 | `64KiB_full` | 1529.881 (`:85`) | 2228.613 (`:84`) | descriptor |
| B | 2 | `1MiB_stride` | 1037.541 (`:86`) | 2536.343 (`:87`) | descriptor |
| B | 2 | `1MiB_full` | 1132.095 (`:89`) | 2597.438 (`:88`) | descriptor |
| B | 3 | `64KiB_stride` | 1413.779 (`:91`) | 834.111 (`:90`) | stream |
| B | 3 | `64KiB_full` | 1547.853 (`:92`) | 1862.404 (`:93`) | descriptor |
| B | 3 | `1MiB_stride` | 1419.123 (`:95`) | 2534.237 (`:94`) | descriptor |
| B | 3 | `1MiB_full` | 1555.054 (`:96`) | 2642.468 (`:97`) | descriptor |
| B | 4 | `64KiB_stride` | 981.880 (`:98`) | 2328.587 (`:99`) | descriptor |
| B | 4 | `64KiB_full` | 954.475 (`:101`) | 1591.376 (`:100`) | descriptor |
| B | 4 | `1MiB_stride` | 1409.643 (`:102`) | 2506.407 (`:103`) | descriptor |
| B | 4 | `1MiB_full` | 1521.998 (`:105`) | 2394.421 (`:104`) | descriptor |
| C | 0 | `64KiB_stride` / `64KiB_full` / `1MiB_stride` / `1MiB_full` | 1194.706 (`:112`) / 3490.300 (`:113`) / 3315.815 (`:114`) / 3296.516 (`:115`) | — | — |
| C | 1 | `64KiB_stride` / `64KiB_full` / `1MiB_stride` / `1MiB_full` | 1496.134 (`:116`) / 3321.811 (`:117`) / 4203.368 (`:118`) / 2053.779 (`:119`) | — | — |
| C | 2 | `64KiB_stride` / `64KiB_full` / `1MiB_stride` / `1MiB_full` | 3280.479 (`:120`) / 3170.688 (`:121`) / 3246.211 (`:122`) / 3144.883 (`:123`) | — | — |
| C | 3 | `64KiB_stride` / `64KiB_full` / `1MiB_stride` / `1MiB_full` | 2689.747 (`:124`) / 3302.893 (`:125`) / 2718.202 (`:126`) / 3484.730 (`:127`) | — | — |
| C | 4 | `64KiB_stride` / `64KiB_full` / `1MiB_stride` / `1MiB_full` | 3107.744 (`:128`) / 3379.414 (`:129`) / 3955.217 (`:130`) / 3870.970 (`:131`) | — | — |

Totals in `logs/k06/run1_main.log`: Part A `stream_wins=16, desc_wins=4, cells>=1000=39/40` (`:64`); Part B `stream_wins=1, desc_wins=19, cells>=1000=35/40` (`:110`); Part C `cells>=1000=20/20` (`:136`). Overall cells ≥ 1,000 MB/s: **94/100**.

#### Replication run (`logs/k06/run3_replication.log`, commit `8d09ea8`)

| Part | Run | Cell | Stream MB/s (line) | Descriptor MB/s (line) | Pair winner |
| --- | ---: | --- | ---: | ---: | --- |
| A | 0 | `64KiB_stride` | 3334.548 (`:20`) | 2277.822 (`:21`) | stream |
| A | 0 | `64KiB_full` | 3355.213 (`:23`) | 2486.401 (`:22`) | stream |
| A | 0 | `1MiB_stride` | 3493.812 (`:24`) | 2588.776 (`:25`) | stream |
| A | 0 | `1MiB_full` | 2794.993 (`:27`) | 2962.795 (`:26`) | descriptor |
| A | 1 | `64KiB_stride` | 3406.166 (`:29`) | 2038.495 (`:28`) | stream |
| A | 1 | `64KiB_full` | 3669.244 (`:30`) | 2132.544 (`:31`) | stream |
| A | 1 | `1MiB_stride` | 3121.956 (`:33`) | 2191.646 (`:32`) | stream |
| A | 1 | `1MiB_full` | 3215.760 (`:34`) | 2324.896 (`:35`) | stream |
| A | 2 | `64KiB_stride` | 1606.097 (`:36`) | 2188.442 (`:37`) | descriptor |
| A | 2 | `64KiB_full` | 3265.784 (`:39`) | 2219.369 (`:38`) | stream |
| A | 2 | `1MiB_stride` | 3411.173 (`:40`) | 2673.428 (`:41`) | stream |
| A | 2 | `1MiB_full` | 3916.895 (`:43`) | 1389.077 (`:42`) | stream |
| A | 3 | `64KiB_stride` | 4207.675 (`:45`) | 1641.271 (`:44`) | stream |
| A | 3 | `64KiB_full` | 3325.178 (`:46`) | 1426.938 (`:47`) | stream |
| A | 3 | `1MiB_stride` | 3660.360 (`:49`) | 2552.181 (`:48`) | stream |
| A | 3 | `1MiB_full` | 3453.700 (`:50`) | 2362.314 (`:51`) | stream |
| A | 4 | `64KiB_stride` | 3591.843 (`:52`) | 2194.445 (`:53`) | stream |
| A | 4 | `64KiB_full` | 3499.089 (`:55`) | 1830.788 (`:54`) | stream |
| A | 4 | `1MiB_stride` | 3817.986 (`:56`) | 2693.122 (`:57`) | stream |
| A | 4 | `1MiB_full` | 3306.031 (`:59`) | 2826.688 (`:58`) | stream |
| B | 0 | `64KiB_stride` | 828.534 (`:66`) | 2374.757 (`:67`) | descriptor |
| B | 0 | `64KiB_full` | 1449.164 (`:69`) | 2079.233 (`:68`) | descriptor |
| B | 0 | `1MiB_stride` | 1395.808 (`:70`) | 2452.262 (`:71`) | descriptor |
| B | 0 | `1MiB_full` | 760.364 (`:73`) | 3412.841 (`:72`) | descriptor |
| B | 1 | `64KiB_stride` | 1378.580 (`:75`) | 2430.470 (`:74`) | descriptor |
| B | 1 | `64KiB_full` | 1461.939 (`:76`) | 1925.996 (`:77`) | descriptor |
| B | 1 | `1MiB_stride` | 1382.359 (`:79`) | 2349.518 (`:78`) | descriptor |
| B | 1 | `1MiB_full` | 1440.951 (`:80`) | 2491.643 (`:81`) | descriptor |
| B | 2 | `64KiB_stride` | 1408.263 (`:82`) | 2842.182 (`:83`) | descriptor |
| B | 2 | `64KiB_full` | 1560.737 (`:85`) | 2269.911 (`:84`) | descriptor |
| B | 2 | `1MiB_stride` | 1352.084 (`:86`) | 2446.470 (`:87`) | descriptor |
| B | 2 | `1MiB_full` | 1468.852 (`:89`) | 1132.286 (`:88`) | stream |
| B | 3 | `64KiB_stride` | 1724.417 (`:91`) | 2197.846 (`:90`) | descriptor |
| B | 3 | `64KiB_full` | 1643.046 (`:92`) | 2127.929 (`:93`) | descriptor |
| B | 3 | `1MiB_stride` | 1394.086 (`:95`) | 2630.450 (`:94`) | descriptor |
| B | 3 | `1MiB_full` | 1403.065 (`:96`) | 2305.253 (`:97`) | descriptor |
| B | 4 | `64KiB_stride` | 1398.179 (`:98`) | 2181.846 (`:99`) | descriptor |
| B | 4 | `64KiB_full` | 1647.511 (`:101`) | 2184.335 (`:100`) | descriptor |
| B | 4 | `1MiB_stride` | 1372.289 (`:102`) | 1850.328 (`:103`) | descriptor |
| B | 4 | `1MiB_full` | 1459.845 (`:105`) | 2591.344 (`:104`) | descriptor |
| C | 0 | `64KiB_stride` / `64KiB_full` / `1MiB_stride` / `1MiB_full` | 3058.605 (`:112`) / 3212.724 (`:113`) / 3292.687 (`:114`) / 3491.699 (`:115`) | — | — |
| C | 1 | `64KiB_stride` / `64KiB_full` / `1MiB_stride` / `1MiB_full` | 1853.236 (`:116`) / 3063.464 (`:117`) / 2913.097 (`:118`) / 3705.262 (`:119`) | — | — |
| C | 2 | `64KiB_stride` / `64KiB_full` / `1MiB_stride` / `1MiB_full` | 3180.160 (`:120`) / 3545.470 (`:121`) / 3492.350 (`:122`) / 3919.385 (`:123`) | — | — |
| C | 3 | `64KiB_stride` / `64KiB_full` / `1MiB_stride` / `1MiB_full` | 3271.198 (`:124`) / 3308.865 (`:125`) / 1203.431 (`:126`) / 3426.376 (`:127`) | — | — |
| C | 4 | `64KiB_stride` / `64KiB_full` / `1MiB_stride` / `1MiB_full` | 3207.164 (`:128`) / 2239.975 (`:129`) / 3051.242 (`:130`) / 3460.019 (`:131`) | — | — |

Totals in `logs/k06/run3_replication.log`: Part A `stream_wins=18, desc_wins=2, cells>=1000=40/40` (`:64`); Part B `stream_wins=1, desc_wins=19, cells>=1000=38/40` (`:110`); Part C `cells>=1000=20/20` (`:136`). Overall cells ≥ 1,000 MB/s: **98/100**.

### Controls and doubt checks (k06)

- **Control 1 (in-place decode vs copy):** Both Stream and Descriptor decoded `16/16` buffers strictly inside their receive/mmap regions, Descriptor called `munmap` `9/9` times (1 warmup + 8 batches), and the copying positive control (`StreamReader`) placed `0/2` buffers inside the source slice (`logs/k06/run1_main.log:14`, `logs/k06/run3_replication.log:14`).
- **Control 2 (checksum):** `full` (`15214217821341829120`) differed from `stride` (`663187480723847120`), and a 1-bit flip in row 100 changed `full` to `15214217821341829119` (`logs/k06/run1_main.log:15`). Every transfer's checksum matched its expected value.
- **Control 3 (sensitivity & ceiling):** Adding 2 ms sleep per 1 MiB batch dropped throughput to `407.784 MB/s` (`logs/k06/run1_main.log:16`) / `417.266 MB/s` (`logs/k06/run3_replication.log:16`); in-process encode+copy+decode+read ceiling was `6579.108 MB/s` (`logs/k06/run1_main.log:16`) / `6611.705 MB/s` (`logs/k06/run3_replication.log:16`).
- **Control 4 (`setsockopt`):** Requesting 32 KiB vs 4 MiB produced distinct granted sizes `(65536, 65536)` vs `(8388608, 8388608)` (`logs/k06/run1_main.log:17`).
- **Doubt checks (`logs/k06/run2_doubt_checks.log`):**
  - Pre-zeroing the Stream consumer buffer (`alloc_zeroed`) yielded `4171–4608 MB/s` (`:17-19`) vs `3392–3694 MB/s` for uninitialized `alloc` (`:14-16`), showing our default uninitialized `alloc` did not unfairly inflate Stream.
  - On Linux `memfd`, producer `write_all` (`2326–2508 MB/s` at `1MiB_stride`, `:26-28`) outperformed producer `mmap+memcpy+munmap` (`1354–1675 MB/s`, `:29-31`), confirming Descriptor used its faster Linux path.

### What could still make k06 wrong, choices left open, changes, and omissions

- **What could still make this wrong:** Runs occurred inside a 4-vCPU KVM VM with occasional host preemption outliers (e.g., `630.361 MB/s` at `logs/k06/run1_main.log:23`, `834.111 MB/s` at `logs/k06/run1_main.log:90`). macOS results will differ materially because Darwin's `shm_open` requires producer-side `mmap`+`munmap`, uses 16 KiB pages, and has different Unix socket buffer defaults/caps.
- **Choices left open by the card:** (1) Arrow IPC framing: self-contained `StreamWriter` per frame with `IpcWriteOptions` alignment `64` and `MetadataVersion::V5`; (2) `stride` read step: `256` rows (`256 * 16 B = 4,096 B` of combined column data, touching every 4 KiB page of both columns); (3) Linux `memfd` population via `write_all` (faster than producer `mmap` per `run2_doubt_checks.log`) vs macOS `shm_open` via `mmap`+`memcpy`+`munmap`; (4) Stream consumer uses uninitialized 64-byte-aligned `alloc` (overwritten by `read_exact` before exposure); (5) single-process monotonic timer on consumer bracketing a 1-byte `"G"` start token through drop of the last batch.
- **Changes after seeing data:** Added `logs/k06/run3_replication.log` to verify whether `run1_main.log`'s noisy `1MiB_stride` Stream runs in Part A were VM jitter (they were: `run3` gave consistent `3122–3818 MB/s`, median `3493.8 MB/s`).
- **What we did not do:** Did not run on macOS (Apple Silicon) directly (coordinator runs `./k06/run.sh`; verified compilation via `cargo check --target aarch64-apple-darwin`). Did not test cross-process `StreamDecoder` reuse (only per-frame self-contained streams).

---

## Card k09: Decoding an Arrow batch out of an iceoryx2 sample

### Answers

- **Part A (allocations & buffer locations):** Decoding the 1,311,304-byte Arrow IPC stream out of an `iceoryx2` sample with zero `unsafe` of our own (`bytes::Bytes::from_owner` + `Buffer::from` + `StreamDecoder::with_require_alignment(true)`) made **22 heap allocation calls totaling 1,563 bytes** (`0.1192%` of the stream length; **939 net live bytes** after 7 temporary deallocations of 624 bytes), and **all 4/4 column data buffers lay strictly inside the sample's shared-memory payload** (`logs/k09/run2_main.log:23-27`).
- **Part B (payload start addresses mod 64):** With default `payload_alignment`, `4,096`-byte and `2 MiB` max payloads produced remainder **`8` mod 64** on all 16 distinct slots (`[8, 8, ..., 8]`, `logs/k09/run2_main.log:71,105`), whereas an unrounded batch-sized max payload (`1,311,381` B, not a multiple of 64) rotated through **all eight multiples of 8 mod 64** (`[8, 32, 56, 16, 40, 0, 24, 48, 8, 32, 56, 16, 40, 0, 24, 48]`, `logs/k09/run2_main.log:88`). Explicitly setting `.payload_alignment(64)` on `[u8]` made all remainders `0`, but caused `iceoryx2` to align each individual `u8` element to 64 bytes (64× chunk stride blow-up: `262,208` B/slot for 4,096 B, `logs/k09/run2_main.log:173`).
- **Part C (pool exhaustion, recovery, and source citation):** With a static 3-slot pool (`override_sample_preallocation(|_| 3)`, `AllocationStrategy::Static`, `history_size=0`, `subscriber_max_buffer_size=2`, `subscriber_max_borrowed_samples=4`, `max_loaned_samples=1`), the 4th loan failed with **`LoanError::OutOfMemory`** while 3 decoded `RecordBatch`es were held (`logs/k09/run2_main.log:196,200,204`), stayed failed if a clone kept the batch alive (`:197,201,205`), and **immediately succeeded** after dropping the last reference to one batch (`:198,202,206`). From source: dropping the last `RecordBatch` runs `Sample::drop` (`iceoryx2-0.10.1/src/sample.rs:133-138`) → `Receiver::release_offset` (`iceoryx2-0.10.1/src/port/details/receiver.rs:167-182`, push at `:175`) → `completion_queue.push` (`iceoryx2-cal-0.10.1/src/zero_copy_connection/common.rs:1019-1040`, push at `:1026-1029`), and the slot actually returns to the publisher's `PoolAllocator` on the publisher's next `loan` (or `send`) when `Sender::allocate` (`iceoryx2-0.10.1/src/port/details/sender.rs:472-473`) calls `retrieve_returned_chunks` (`sender.rs:522-541`) → `reclaim` (`iceoryx2-cal-0.10.1/src/zero_copy_connection/common.rs:826-845`, pop at `:835`) → `release_chunk` (`sender.rs:547-553`) → `data_segment.deallocate_bucket` (`sender.rs:550`; `data_segment.rs:187-194`; `pool_allocator.rs:69-76`).

### Part A numbers (`logs/k09/run2_main.log`, commit `8185072`)

Batch: 32,768 rows × (`Int64`, `Float64`, `Utf8` 20-byte distinct strings), no nulls; column bytes = `1,310,724` B; Arrow IPC stream length = `1,311,304` B (`logs/k09/run2_main.log:14`).

| Trial / Check | Padding (offset) | Alloc calls (`alloc`/`zeroed`/`realloc`) | Total alloc bytes | Dealloc calls / bytes | Net live bytes | % of stream | Buffers inside sample | Log line |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Trial 0 (64B aligned) | 43 B (56) | 22 (`22/0/0`) | 1,563 | 7 / 624 | 939 | 0.1192% | 4/4 | `logs/k09/run2_main.log:27` |
| Trial 1 (64B aligned) | 43 B (56) | 22 (`22/0/0`) | 1,563 | 7 / 624 | 939 | 0.1192% | 4/4 | `logs/k09/run2_main.log:32` |
| Trial 2 (64B aligned) | 43 B (56) | 22 (`22/0/0`) | 1,563 | 7 / 624 | 939 | 0.1192% | 4/4 | `logs/k09/run2_main.log:37` |
| Trial 3 (64B aligned) | 43 B (56) | 22 (`22/0/0`) | 1,563 | 7 / 624 | 939 | 0.1192% | 4/4 | `logs/k09/run2_main.log:42` |
| Trial 4 (64B aligned) | 43 B (56) | 22 (`22/0/0`) | 1,563 | 7 / 624 | 939 | 0.1192% | 4/4 | `logs/k09/run2_main.log:47` |
| Doubt A5 (8B aligned) | 3 B (16) | 22 (`22/0/0`) | 1,563 | 7 / 624 | 939 | 0.1192% | 4/4 | `logs/k09/run2_main.log:52` |
| Doubt A6 (prebuilt decoder) | 43 B (56) | 22 (`22/0/0`) | 1,563 | 7 / 624 | 939 | 0.1192% | 4/4 | `logs/k09/run2_main.log:53` |

Per-buffer verification (Trial 0, `sample_start = 0x7f7fd02340c8`, `logs/k09/run2_main.log:23-26`):

| Column | Buffer | Pointer | Length (B) | Offset in sample | `ptr % 64` | Inside sample? | Log line |
| --- | --- | --- | ---: | ---: | ---: | --- | --- |
| `0 (i: Int64)` | values (`buf=0`) | `0x7f7fd0234300` | 262,144 | 568 | 0 | `true` | `logs/k09/run2_main.log:23` |
| `1 (f: Float64)` | values (`buf=0`) | `0x7f7fd0274300` | 262,144 | 262,712 | 0 | `true` | `logs/k09/run2_main.log:24` |
| `2 (s: Utf8)` | offsets (`buf=0`) | `0x7f7fd02b4300` | 131,076 | 524,856 | 0 | `true` | `logs/k09/run2_main.log:25` |
| `2 (s: Utf8)` | values (`buf=1`) | `0x7f7fd02d4340` | 655,360 | 655,992 | 0 | `true` | `logs/k09/run2_main.log:26` |

Replication via `./k09/run.sh` (`logs/k09/run3_runsh.log:27-53`) reproduced identical numbers (22 calls, 1,563 B, 939 net live B, 4/4 inside).

### Part B numbers (`logs/k09/run2_main.log`)

| Case (16 distinct held slots each) | Max payload (B) | `payload_alignment` | Slot stride (B) | Remainders mod 64 (slots 0..15) | Log line |
| --- | ---: | --- | ---: | --- | --- |
| `max_4096_default` (inst 0 & 1) | 4,096 | default (`None`) | 4,160 | `[8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8]` | `logs/k09/run2_main.log:71,122` |
| `max_batch_exact_default` (inst 0 & 1) | 1,311,381 | default (`None`) | 1,311,448 | `[8, 32, 56, 16, 40, 0, 24, 48, 8, 32, 56, 16, 40, 0, 24, 48]` | `logs/k09/run2_main.log:88,139` |
| `max_2mib_default` (inst 0 & 1) | 2,097,152 | default (`None`) | 2,097,216 | `[8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8]` | `logs/k09/run2_main.log:105,156` |
| Follow-up `max_4096_align64` | 4,096 | `Some(64)` | 262,208 | `[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]` | `logs/k09/run2_main.log:173` |
| Follow-up `max_128_align64` | 128 | `Some(64)` | 8,256 | `[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]` | `logs/k09/run2_main.log:190` |

Why: `iceoryx2` computes `chunk_layout` as `align(all_headers_len() + align(payload.size, payload.alignment) * N, max_alignment)` (`iceoryx2-0.10.1/src/service/static_config/message_type_details.rs:200-212`). With `Header` (48 B) + `UserHeader` (16 B) = 64 B and `PoolAllocator` base at `+8 mod 64`, slot 0 starts at `8 mod 64`, and subsequent slots shift by `stride % 64` (0 if `N` is a multiple of 64; 24 if `N = 1,311,381`).

### Part C numbers (`logs/k09/run2_main.log`)

Settings: `max_publishers=1`, `max_subscribers=1`, `history_size=0`, `subscriber_max_buffer_size=2`, `subscriber_max_borrowed_samples=4`, `enable_safe_overflow=false`, `publisher_max_loaned_samples=1`, worst-case pool `7`, `override_sample_preallocation(|_| 3)`, `max_slice=1,311,381` (`logs/k09/run2_main.log:192,195,199,203,207`).

| Mode / Run | Growth strategy | Outcome while held | Clone control (still held) | After dropping last ref | Log lines |
| --- | --- | --- | --- | --- | --- |
| Control: raw `Sample`s | `Static` | Failed after 3 held: `LoanError::OutOfMemory` | — | Next loan succeeded (`true`) | `logs/k09/run2_main.log:193-194` |
| Decoded `RecordBatch`es (run 0) | `Static` | Failed after 3 held: `LoanError::OutOfMemory` | Still failed (`OutOfMemory`) | Succeeded + end-to-end verified | `logs/k09/run2_main.log:196-198` |
| Decoded `RecordBatch`es (run 1) | `Static` | Failed after 3 held: `LoanError::OutOfMemory` | Still failed (`OutOfMemory`) | Succeeded + end-to-end verified | `logs/k09/run2_main.log:200-202` |
| Decoded `RecordBatch`es (run 2) | `Static` | Failed after 3 held: `LoanError::OutOfMemory` | Still failed (`OutOfMemory`) | Succeeded + end-to-end verified | `logs/k09/run2_main.log:204-206` |
| Doubt check: dynamic growth | `PowerOfTwo` | Pool grew past 3 slots; 5th loan succeeded, 5th `receive()` failed with `ReceiveError::ExceedsMaxBorrows` (4 held) | — | — | `logs/k09/run2_main.log:207-208` |

### Controls (k09)

- **Control A1 (empty window):** `0` calls, `0` bytes (`logs/k09/run2_main.log:15`).
- **Control A2 (deliberate 1 MiB `Vec`):** `1` call, `1,048,576` bytes (`logs/k09/run2_main.log:16`).
- **Control A3 (copying `StreamReader`):** `29` calls, `1,313,307` bytes (`1,311,595` net live B vs `1,311,304` B stream), `0/4` buffers inside sample (`logs/k09/run2_main.log:17-21`).
- **Control A4 (misaligned offset 13, 0 padding):** rejected by `with_require_alignment(true)` with `Invalid argument error: Misaligned buffers[0] in array of type Int64, offset from expected alignment of 8 by 3` (`logs/k09/run2_main.log:22`).
- **Control C1 (raw `Sample`s) & C2 (cloned `RecordBatch`):** proved exhaustion occurs at the exact same count (3) as raw samples and does not release while any clone keeps the `Buffer` alive (`logs/k09/run2_main.log:193-194,197,201,205`).

### All runs (including failed runs), changes after seeing data, choices, and omissions (k09)

- **Failed run (`logs/k09/run1_main.log`, exit code 101):** Parts A, B, and all 3 `Static` Part C runs passed cleanly (`:15-206`), then our `PowerOfTwo` doubt check panicked at `:209-210` with `recv: ExceedsMaxBorrows` because `PowerOfTwo` grew the 3-slot pool past `subscriber_max_borrowed_samples=4` instead of failing on `loan_slice_uninit`. Also revealed that `.payload_alignment(64)` on `1,311,381`-byte `[u8]` created `83,928,448`-byte slots (`:190`).
- **Changes after seeing data:** (1) Handled `subscriber.receive()` returning `Err(ExceedsMaxBorrows)` cleanly in the `PowerOfTwo` check instead of panicking; (2) replaced the 1.34 GiB `max_batch_exact_align64` follow-up check with `max_128_align64` (`8,256` B/slot) so macOS runs stay lightweight.
- **Choices left open by the card:** Used dynamic per-slot padding `(64 - ((payload_addr + 13) % 64)) % 64` (43 B when `payload_addr % 64 == 8`, giving offset 56) stored in both the 13-byte payload metadata and `UserHeader`, and tested 8-byte alignment (`pad=3`, offset 16) in Doubt A5 (also 4/4 zero-copy); used `override_sample_preallocation(|_| 3)` in Part C to make the pool genuinely smaller than `subscriber_max_borrowed_samples=4`; isolated `iceoryx2` `root_path` in `$TMPDIR`.
- **What could still make this wrong:** `CountingAlloc` counts all Rust heap allocations on the measuring thread inside `decode_sample_zero_unsafe` (`#[forbid(unsafe_code)]`), not OS page-table / mmap work (none occurs during decode since SHM is already mapped). Single-process pub/sub was used (both ports use `ipc_threadsafe::Service` over POSIX shared memory; cross-process virtual base addresses differ by whole pages, preserving mod-64 remainders).
- **What we did not do:** Did not run on macOS directly (coordinator runs `./k09/run.sh`).

---

## Card k10: Handing Python data frames to Rust

### Answers

- **Part A (`pyarrow` → `pyo3_arrow::PyRecordBatch`):** **No column data is copied**, for either 8 rows or 1,000,000 rows, unsliced or sliced. Every unsliced buffer pointer matches Python's `col.buffers()` address identically (`6/6` exact matches), and every sliced buffer points into the exact same Python buffer memory (`0/6` outside; fixed-width value and offset pointers advance by `offset * elem_width` while validity bitmaps, `Utf8` values, and `Boolean` bits keep the exact base pointer with `offset`), with 100% matching values (`logs/k10/run3_main.log:21-172`).
- **Part B (`polars 2.2.0`):** A `polars.DataFrame` has **`__arrow_c_stream__` (`True`)** and **does not have `__arrow_c_array__` (`False`)** (`logs/k10/run3_main.log:174`), so Part A's `PyRecordBatch` function **refuses it** with `ValueError('Expected an object with dunder __arrow_c_array__')` (`logs/k10/run3_main.log:175`). Through `__arrow_c_stream__`:
  - **One-chunk frame:** **Not copied on the very first export** — `n_chunks()` stays `1`, RSS delta is `0` B, first export on 1,000,000 rows takes `166–186 µs` (without checksum), and concurrent Export #1 and Export #2 (with Export #1 held alive in Rust) see **100% identical buffer addresses** (`6/6` at 8 rows, `17/17` at 1,000,000 rows; `logs/k10/run3_main.log:181-188,332-350,408-426`).
  - **Two-chunk frame (`pl.concat([...], rechunk=False)`):** **Copied (rechunked in place) on the very first export** — `DataFrame.__arrow_c_stream__` mutates `df2` from **`2` chunks before export to `1` chunk after export** and yields **1 combined batch** (`logs/k10/run3_main.log:189,275,351,427`), allocating brand-new copied buffers for `Int64`, `Float64` validity & values, `Boolean`, and `Utf8View`'s 16-byte view array (`5` newly allocated buffers), while reusing `df_a` and `df_b`'s variadic `Utf8View` string data buffers zero-copy (`2` at 8 rows, `22` at 1M rows; `logs/k10/run3_main.log:198-205,304-331,380-407,456-483`). Subsequent exports of that same frame reuse the rechunked buffers zero-copy (`27/27` identical, `:303,379,455`).
- **Part C (Time, two 8-byte columns, 100 / 1M / 10M rows):** Extraction time for `pyarrow` and `polars` 1-chunk is **`O(1)`** — ~`3.1–4.1 µs` on repeated exports and ~`4–10 µs` on first export when the code path is warm (or `58–115 µs` immediately after batch construction/`gc.collect()`), compared to **`83,051–84,043 µs`** to copy 10,000,000 rows (`logs/k10/run3_main.log:485-517`, `logs/k10/run4_doubt_checks.log:14-19`). In contrast, `polars` 2-chunk first export scales **`O(N)`** from **`178 µs`** (100 rows) to **`1,425 µs`** (1M rows) to **`17,788 µs`** (10M rows, max `50,197 µs`; `14,167 µs` in `run5`), then drops to **`3.97 µs`** on repeated exports after in-place rechunking (`logs/k10/run3_main.log:494-496,506-508,518-520`).

### Part A per-buffer table (`logs/k10/run3_main.log`, run 0)

| Case | Column (dtype) | Buffer | `py_offset` / `rust_offset` | Python ptr (size) | Rust ptr (len) | Delta (B) | Match status | Values | Log line |
| --- | --- | --- | --- | --- | --- | ---: | --- | --- | --- |
| 8 rows unsliced | `i (Int64)` | `data_0` | 0 / 0 | `0x383fa200280` (64) | `0x383fa200280` (64) | 0 | Exact match | Equal | `:22-23` |
| 8 rows unsliced | `f (Float64)` | `validity` | 0 / 0 (bit 0) | `0x383fa2002c0` (1) | `0x383fa2002c0` (1) | 0 | Exact match | Equal | `:24` |
| 8 rows unsliced | `f (Float64)` | `data_0` | 0 / 0 | `0x383fa200300` (64) | `0x383fa200300` (64) | 0 | Exact match | Equal | `:25-26` |
| 8 rows unsliced | `s (Utf8)` | `data_0` (offsets) | 0 / 0 | `0x383fa200340` (36) | `0x383fa200340` (36) | 0 | Exact match | Equal | `:28` |
| 8 rows unsliced | `s (Utf8)` | `data_1` (values) | 0 / 0 | `0x383fa220400` (264) | `0x383fa220400` (264) | 0 | Exact match | Equal | `:29-30` |
| 8 rows unsliced | `b (Boolean)` | `data_0` | 0 / 0 | `0x383fa200400` (1) | `0x383fa200400` (1) | 0 | Exact match | Equal | `:32-33` |
| 8 rows sliced `(2,4)` | `i (Int64)` | `data_0` | 2 / 0 | `0x383fa200280` (64) | `0x383fa200290` (32) | +16 | Same mem (`+2*8`) | Equal | `:36-37` |
| 8 rows sliced `(2,4)` | `f (Float64)` | `validity` | 2 / 0 (bit 2) | `0x383fa2002c0` (1) | `0x383fa2002c0` (1) | 0 | Exact match | Equal | `:38` |
| 8 rows sliced `(2,4)` | `f (Float64)` | `data_0` | 2 / 0 | `0x383fa200300` (64) | `0x383fa200310` (32) | +16 | Same mem (`+2*8`) | Equal | `:39-40` |
| 8 rows sliced `(2,4)` | `s (Utf8)` | `data_0` (offsets) | 2 / 0 | `0x383fa200340` (36) | `0x383fa200348` (20) | +8 | Same mem (`+2*4`) | Equal | `:42` |
| 8 rows sliced `(2,4)` | `s (Utf8)` | `data_1` (values) | 2 / 0 | `0x383fa220400` (264) | `0x383fa220400` (198) | 0 | Exact match | Equal | `:43-44` |
| 8 rows sliced `(2,4)` | `b (Boolean)` | `data_0` | 2 / 2 | `0x383fa200400` (1) | `0x383fa200400` (1) | 0 | Exact match | Equal | `:46-47` |
| 1M rows unsliced | `i` / `f` / `s` / `b` | all 6 bufs | 0 / 0 | exact match 6/6 | exact match 6/6 | 0 | 6/6 Exact match | FNV-64 match | `:49-62` |
| 1M rows sliced `(100k,500k)` | `i (Int64)` | `data_0` | 100k / 0 | `0x383fa270000` (8M) | `0x383fa333500` (4M) | +800,000 | Same mem (`+100k*8`) | FNV-64 match | `:64-65` |
| 1M rows sliced `(100k,500k)` | `f (Float64)` | `validity` | 100k / 0 (bit 100k) | `0x383faa40000` (125k) | `0x383faa40000` (75k) | 0 | Exact match | FNV-64 match | `:66` |
| 1M rows sliced `(100k,500k)` | `f (Float64)` | `data_0` | 100k / 0 | `0x383fae40000` (8M) | `0x383faf03500` (4M) | +800,000 | Same mem (`+100k*8`) | FNV-64 match | `:67-68` |
| 1M rows sliced `(100k,500k)` | `s (Utf8)` | `data_0` (offsets) | 100k / 0 | `0x383fb610000` (4M+4) | `0x383fb671a80` (2M+4) | +400,000 | Same mem (`+100k*4`) | FNV-64 match | `:70` |
| 1M rows sliced `(100k,500k)` | `s (Utf8)` | `data_1` (values) | 100k / 0 | `0x38402000000` (27M) | `0x38402000000` (16.2M) | 0 | Exact match | FNV-64 match | `:71-72` |
| 1M rows sliced `(100k,500k)` | `b (Boolean)` | `data_0` | 100k / 100k | `0x383faa60000` (125k) | `0x383faa60000` (75k) | 0 | Exact match | FNV-64 match | `:74-75` |

Runs 1 and 2 showed identical 6/6 zero-copy results (`logs/k10/run3_main.log:77-172`).

### Part B summary (`logs/k10/run3_main.log`)

| Frame | Rows | Run | Chunks before → after | Stream batches | 1st vs 2nd export match (held live) | New/copied vs source-matched bufs | 1st / 2nd export µs | RSS delta (B) | Log lines |
| --- | ---: | ---: | --- | ---: | ---: | --- | ---: | ---: | --- |
| 1-chunk | 8 | 0, 1, 2 | `1 → 1` | 1 | `6/6` (all 3 runs) | 0 copied (`pl.from_arrow` diag matched `i,f,b` + string data) | 66–100 / 23–41 | 0 | `:176-188,206-213,231-238` |
| 2-chunk | 8 | 0, 1, 2 | `2 → 1` | 1 (`[8]`) | `7/7` (all 3 runs) | **5 copied** (`i`, `f` val+data, `s` views, `b`), **2 matched** (`s` data from `df_a`/`df_b`) | 192–357 / 23–44 | +4k–143k | `:189-205,214-230,239-255` |
| 1-chunk | 1M | 0* | `1 → 1` | 1 | `17/17` | 0 copied (`to_arrow()` matched 4/17 because `to_arrow` casts `Utf8View→large_string`) | 44,622* / 181.8 | 0 | `:256-274` |
| 1-chunk | 1M | 1, 2 | `1 → 1` | 1 | `17/17` (both runs) | 0 copied | 166.0, 186.1 / 34.7, 50.1 | 0 | `:332-350,408-426` |
| 2-chunk | 1M | 0* | `2 → 1` | 1 (`[1M]`) | `27/27` | **5 copied** (`i`, `f` val+data, `s` views, `b`), **22 matched** (`s` variadic data: 11 `df_a`, 11 `df_b`) | 51,159* / 193.1 | +13,918,208 | `:275-331` |
| 2-chunk | 1M | 1, 2 | `2 → 1` | 1 (`[1M]`) | `27/27` (both runs) | **5 copied**, **22 matched** (11 `df_a`, 11 `df_b`) | 4,837, 6,158 / 62.0, 70.2 | +4k, +8,011,776 | `:351-407,427-483` |
| Doubt: 2-chunk numeric only | 1M | 0 | `2 → 1` | 1 | — | **2 copied** (`0/2` matched `df_a`/`df_b`) | 6,500.3 | — | `logs/k10/run4_doubt_checks.log:21` |

\* On `run=0` of Part B, `include_checksum=True` ran an FNV-1a pass over all 1M rows inside the `t0..t1` timer; `run=1` and `run=2` ran with `include_checksum=False`.

### Part C timing table (medians and spread in µs, 10 new batches/size, 10 repeats/batch)

From primary run `logs/k10/run3_main.log` (and warm-path doubt check `logs/k10/run4_doubt_checks.log`):

| Kind | 100 rows med (IQR; min–max) µs | 1,000,000 rows med (IQR; min–max) µs | 10,000,000 rows med (IQR; min–max) µs | Log lines (`run3_main.log`) |
| --- | ---: | ---: | ---: | --- |
| `pyarrow` first (cold after build/GC) | 57.508 (7.173; 52.794–79.780) | 80.249 (13.199; 61.182–89.511) | 96.350 (32.155; 88.893–126.531) | `:485, :497, :509` |
| `pyarrow` first (warm path, `run4`) | 3.976 | 4.274 | 5.319 | `run4_doubt_checks.log:14,16,18` |
| `pyarrow` repeat (all 100 calls) | 3.664 (0.575; 3.301–38.869) | 3.503 (0.400; 3.185–9.093) | 3.142 (0.792; 2.587–37.691) | `:486, :498, :510` |
| `pyarrow` copy in Rust (`to_vec`) | 6.768 (1.396; 6.507–8.856) | 5,026.398 (395.509; 4,808.2–5,770.3) | 83,050.932 (2,494.9; 81,678.6–86,784.3) | `:488, :500, :512` |
| `pyarrow` copy in Python (`bytes`) | 19.711 (2.293; 17.206–29.018) | 5,222.213 (175.235; 5,085.2–5,711.6) | 80,494.842 (1,028.5; 79,613.1–84,732.2) | `:489, :501, :513` |
| `polars` 1-chunk first (cold) | 66.266 (26.616; 53.863–99.203) | 63.634 (26.591; 56.261–126.621) | 114.570 (18.576; 93.742–168.761) | `:490, :502, :514` |
| `polars` 1-chunk first (warm path, `run4`) | 7.357 | 7.063 | 9.662 | `run4_doubt_checks.log:15,17,19` |
| `polars` 1-chunk repeat (all 100) | 4.088 (0.571; 3.744–48.756) | 3.947 (0.217; 3.612–6.324) | 3.744 (0.664; 3.064–7.081) | `:491, :503, :515` |
| `polars` 1-chunk copy in Rust | 6.989 (0.415; 6.567–7.801) | 1,445.441 (120.934; 1,361.5–4,941.8) | 84,042.968 (2,846.1; 81,374.4–86,106.6) | `:493, :505, :517` |
| `polars` 2-chunk first (`rechunk=False`) | 178.047 (127.039; 108.7–354.3) | 1,424.659 (168.218; 1,129.7–5,023.9) | 17,787.900 (33,904.0; 13,866.8–50,197.0) | `:494, :506, :518` |
| `polars` 2-chunk repeat (all 100) | 4.114 (1.371; 3.619–19.376) | 3.808 (0.719; 2.948–18.931) | 3.973 (0.479; 2.962–35.263) | `:495, :507, :519` |

Replication via `./k10/run.sh` (`logs/k10/run5_runsh.log:506-541`) reproduced every pattern: at 10M rows, `pyarrow_first = 84.724 µs` (`:530`), `polars_1chunk_first = 113.415 µs` (`:535`), `polars_2chunk_first = 14,167.227 µs` (`:539`, IQR `582.1 µs`), all repeats `3.58–3.93 µs` (`:531,536,540`), and explicit copy `87,504–95,931 µs` (`:533,538`).

### Controls (k10)

- **Control 1 (Rust copy address positive control):** Explicitly copying buffers with `.to_vec()` matched `0/6` Python buffer addresses (`logs/k10/run3_main.log:15`).
- **Control 2 (Python zero-copy view negative control):** `b.slice(0, b.num_rows)` matched `6/6` buffer addresses (`logs/k10/run3_main.log:16`).
- **Control 3 & 4 (timing `O(1)` vs `O(N)`):** `noop_pyany` stayed flat at `0.135`, `0.157`, `0.121 µs` across 100 / 1M / 10M rows, while `copy_record_batch_bytes` scaled linearly from `4.088 µs` to `1,422.188 µs` to `84,781.294 µs` (`logs/k10/run3_main.log:17-19`).

### All runs (including failed runs), changes after seeing data, choices, and omissions (k10)

- **Failed run 1 (`logs/k10/run1_main.log`, exit code 1):** Controls, Part A, and Part B 1-chunk passed; Part B 2-chunk tripped our assertion `buffer count mismatch: 10 vs 9` (`:209`) because Polars rechunked `df2` in place and combined `df_a` + `df_b`'s `Utf8View` variadic string buffers (2 data buffers in `df2` vs 1 in `df_a`).
- **Failed run 2 (`logs/k10/run2_main.log`, exit code 1):** Fixed the 2-chunk buffer check (which immediately revealed `matched_source_bufs=2, new_copied_bufs=5`, `:205,230,255`), then failed building the 1M-row Polars frame (`TypeError: passing Expr objects to the DataFrame constructor is not supported`, `:275`).
- **Clean runs:** `logs/k10/run3_main.log` (exit 0), `logs/k10/run4_doubt_checks.log` (exit 0), and `logs/k10/run5_runsh.log` (exit 0, testing `./k10/run.sh`).
- **Changes after seeing data:** (1) Replaced equal-length buffer assertion in 2-chunk comparison with per-column set-membership lookup against `df_a` and `df_b`; (2) fixed `build_pl_frame(1_000_000)` to evaluate expressions via `pl.DataFrame({"idx": idx}).select(...)`; (3) added `rust_bit_offset` logging in Part A and `to_arrow_types` logging in Part B; (4) added `k10/doubt_checks.py` (`run4_doubt_checks.log`) after observing 57–115 µs cold first exports vs 3.5 µs repeats, proving the gap was cold cache/code after batch construction+GC rather than per-batch copying.
- **Choices left open by the card:** Built with `maturin develop --release` (not debug) so Rust extraction and copy times reflect optimized code; used `pa.string()` (`Utf8`) in Part A and native `pl.String` (`Utf8View`) in Part B; used `n = 10` new batches per size in Part C (above the minimum 5); compared both `pyarrow` and `polars` (1-chunk and 2-chunk) in Part C; used `bytearray` + `pa.py_buffer` for fast 10M-row `pyarrow` batch construction in Part C so every physical page is backed and committed.
- **What could still make this wrong:** Polars's `rechunk` copy at 1M/10M rows uses Polars's internal Rayon thread pool (multithreaded copy: ~14–18 ms vs ~84 ms single-threaded Rust `to_vec`), which is why 2-chunk first export was faster than single-threaded copy yet still ~150× slower than 1-chunk zero-copy export. Also, `maturin develop` without `--release` would add debug overhead to `pyo3-arrow` extraction.
- **What we did not do:** Did not run on macOS directly (coordinator runs `./k10/run.sh`). Did not test `polars` with `pl.String` explicitly cast to `LargeUtf8` before export or `requested_schema` negotiation via `__arrow_c_stream__(requested_schema=...)`.
