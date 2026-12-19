# Prototype 2 Findings: Kernel UDS (`SOCK_STREAM` vs. `SCM_RIGHTS` Shared-Memory FD Passing)

## Machine & Environment

All runtime measurements and test runs in this document were executed on a remote Linux KVM virtual machine (**builder-measured, remote Linux VM**). Verbatim command output establishing the host environment:

```text
$ uname -a
Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC @1795419406 x86_64 x86_64 x86_64 GNU/Linux
$ lscpu | grep -E "Architecture|Model name|CPU\(s\):|Thread|Core|Socket|Hypervisor|Virtualization"
Architecture:                            x86_64
CPU(s):                                  4
Model name:                              INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz
Thread(s) per core:                      1
Core(s) per socket:                      4
Socket(s):                               1
Hypervisor vendor:                       KVM
Virtualization type:                     full
NUMA node0 CPU(s):                       0-3
$ free -h
               total        used        free      shared  buff/cache   available
Mem:            15Gi       629Mi        14Gi        14Mi       898Mi        15Gi
Swap:          8.0Gi          0B       8.0Gi
$ rustc --version && cargo --version
rustc 1.99.1 (58cf8f9c3 2026-10-13)
cargo 1.99.1 (5f94df478 2026-08-27)
$ head -n 1 /proc/sys/net/core/wmem_default /proc/sys/net/core/wmem_max /proc/sys/net/core/rmem_default /proc/sys/net/core/rmem_max /proc/sys/net/unix/max_dgram_qlen
==> /proc/sys/net/core/wmem_default <==
212992

==> /proc/sys/net/core/wmem_max <==
4194304

==> /proc/sys/net/core/rmem_default <==
212992

==> /proc/sys/net/core/rmem_max <==
4194304

==> /proc/sys/net/unix/max_dgram_qlen <==
512
$ ulimit -n
1024
$ cargo check --tests --target aarch64-apple-darwin
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.03s
```

- **Cross-target compile check**: `cargo check --tests --target aarch64-apple-darwin` passed with 0 errors and 0 warnings (compile-time only; macOS runtime was not executed here).

---

## Hypothesis Verdicts

Original hypothesis:

> Both framed `SOCK_STREAM` UDS and `SCM_RIGHTS` fd-passing can sustain >1 GB/s local throughput on 64 KB – 1 MB Arrow batches while surviving an abrupt `SIGKILL` of an active producer process mid-message without hanging, corrupting state, or dropping messages from surviving producers.

**Overall verdict (builder-measured, remote Linux VM, 5 full runs at `fa7947e`):** **Partly.** Crash isolation under `SIGKILL`, 64-byte alignment, and consumer-side zero-copy with automatic `munmap` **held** on 5/5 runs for both transports; the `>1 GB/s` sustained throughput claim **partly held** on this shared 4-vCPU KVM VM because 1 of 5 runs dipped below 1 GB/s on `scm_rights_shm` @ 64 KiB (`page_probe`: `676.6 MB/s`) and 1 of 5 runs dipped below 1 GB/s on `framed_stream` @ 64 KiB (`full_read`: `722.3 MB/s`).

### Functional Verdicts (Crash Isolation, Alignment, Consumer Zero-Copy & Producer Copies)

| Sub-hypothesis | Platform | Verdict | Evidence |
| --- | --- | --- | --- |
| **1. `SIGKILL` crash isolation (`framed_stream` & `scm_rights_shm`)** | Remote Linux VM *(builder-measured)* | **Held** *(5/5 runs)* | Paced round (all 5 runs): child #2 killed by `SIGKILL(9)` with in-flight partial bytes (`4,160 B` framed / `2,064 B` shm), 1 partial frame discarded, exact `0..60` (64 KiB) from `#1, #3, #4` with every survivor delivering `>= 58` post-kill batches (`send_ns > kill_ts_ns`), full `Schema` + value equality, all 4 sockets drained to EOF, `open_fds=(4->4)` under one 20 s deadline. Unpaced 20-round stress (100 rounds/transport across 5 runs): 0 hangs, 0 extra survivor frames, `min_post_kill_sends >= 6`, `open_fds=(4->4)`; `framed_stream` captured 1/20 unsynchronised partial-frame truncation (`365,440 B` on Run 3), `scm_rights_shm` 0/20 (expected for 36 B control message). |
| **1. `SIGKILL` crash isolation (`framed_stream` & `scm_rights_shm`)** | macOS Apple Silicon | **Not executed by builder** | Compile-checked via `cargo check --tests --target aarch64-apple-darwin` (0 errors, 0 warnings); includes non-Linux `shm_unlink` leak sweep and `/dev/fd` check. |
| **2. 64-byte alignment + `.with_require_alignment(true)` + consumer zero-copy `Bytes::from_owner` (`munmap` on drop)** | Remote Linux VM *(builder-measured)* | **Held** *(consumer decode only; 5/5 runs)* | Both transports decode with `StreamDecoder::new().with_require_alignment(true)` and pass 64-byte alignment checks across all columns (including nullable validity bitmaps). In `scm_rights_shm`, **zero-copy holds on the consumer decode side only**: every decoded Arrow buffer pointer lies strictly inside `[map_start, map_end)` and `live_mappings` transitions `1 -> 0` on `RecordBatch` drop. **Producer copies**: **1 copy on Linux** (`write(2)` into the memfd), **2 copies on macOS** (encode into scratch `Vec`, then copy into writable `mmap`). Sealed-memfd immutability under `mprotect` and kept producer fd is directly tested on Linux (`5/5` runs). |
| **2. 64-byte alignment + `.with_require_alignment(true)` + consumer zero-copy `Bytes::from_owner` (`munmap` on drop)** | macOS Apple Silicon | **Not executed by builder** | Compile-checked via `cargo check --tests --target aarch64-apple-darwin` (0 errors, 0 warnings); includes `shm_fd_mprotect_write_rejected` and `producer_kept_mapping_can_mutate_consumer_view`. |

### Sustained `>1 GB/s` Throughput Verdicts (per Platform, Read Mode, Transport, and Batch Size)

Every Linux number below is **builder-measured, remote Linux VM** across the 5 full verbatim runs at `fa7947e` (`1 GiB = 1,073,741,824 B` Arrow data/cell; decimal `1 GB/s = 1,000 MB/s`). Per-batch latency reports cross-process `transit` p50 and p99 (`send -> decoded batch` for `page_probe`; `send -> post-read` for `full_read`).

| Platform | Read Mode | Transport | Batch size | Verdict | Runs >= 1 GB/s | Throughput (MB/s, 10⁶ B/s) | Per-batch `transit` p50 (µs) | Per-batch `transit` p99 (µs) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Remote Linux VM *(builder-measured)* | `page_probe` | `framed_stream` | 64 KiB | **Held** | 5/5 | `3,335.1 – 4,486.8` *(builder-measured, remote Linux VM)* | `29.14 – 35.73` | `136.34 – 1,667.51` |
| Remote Linux VM *(builder-measured)* | `page_probe` | `scm_rights_shm` | 64 KiB | **Partly (4/5 runs >= 1 GB/s)** | 4/5 | `676.6 – 2,243.7` *(builder-measured, remote Linux VM)* | `57.93 – 319.12` | `996.46 – 2,755.20` |
| Remote Linux VM *(builder-measured)* | `page_probe` | `framed_stream` | 1,024 KiB | **Held** | 5/5 | `3,286.1 – 3,997.2` *(builder-measured, remote Linux VM)* | `277.93 – 320.93` | `478.73 – 1,199.12` |
| Remote Linux VM *(builder-measured)* | `page_probe` | `scm_rights_shm` | 1,024 KiB | **Held** | 5/5 | `1,465.9 – 3,400.8` *(builder-measured, remote Linux VM)* | `319.31 – 365.21` | `536.45 – 4,609.33` |
| Remote Linux VM *(builder-measured)* | `full_read` | `framed_stream` | 64 KiB | **Partly (4/5 runs >= 1 GB/s)** | 4/5 | `722.3 – 4,514.1` *(builder-measured, remote Linux VM)* | `34.08 – 48.41` | `188.50 – 1,276.26` |
| Remote Linux VM *(builder-measured)* | `full_read` | `scm_rights_shm` | 64 KiB | **Held** | 5/5 | `1,550.1 – 2,056.3` *(builder-measured, remote Linux VM)* | `657.90 – 1,744.76` | `2,786.17 – 3,629.02` |
| Remote Linux VM *(builder-measured)* | `full_read` | `framed_stream` | 1,024 KiB | **Held** | 5/5 | `1,281.0 – 3,855.2` *(builder-measured, remote Linux VM)* | `322.41 – 360.33` | `491.03 – 4,897.44` |
| Remote Linux VM *(builder-measured)* | `full_read` | `scm_rights_shm` | 1,024 KiB | **Held** | 5/5 | `2,282.8 – 3,013.3` *(builder-measured, remote Linux VM)* | `487.48 – 512.81` | `777.09 – 4,656.48` |
| macOS Apple Silicon | `page_probe` & `full_read` | `framed_stream` & `scm_rights_shm` | 64 KiB & 1,024 KiB | **Not executed by builder** | — | Compile-checked only (`aarch64-apple-darwin`); runtime measured locally by manager | — | — |

### Key Architectural Finding: `framed_stream` vs. per-batch `scm_rights_shm`

On this remote Linux x86_64 4-vCPU KVM VM (builder-measured across 5 full runs at `fa7947e`), **per-batch anonymous `memfd` + `SCM_RIGHTS` does not beat framed `SOCK_STREAM` at 64 KiB**, and is comparable to or slower than `framed_stream` on un-preempted 1 MiB runs:

- **At 64 KiB (16,384 batches = 1 GiB)**: `framed_stream` outperforms `scm_rights_shm` on median/peak throughput and on like-for-like cross-process `transit` p50 latency in both `page_probe` (`29.14 – 35.73 µs` vs. `57.93 – 319.12 µs`) and `full_read` (`34.08 – 48.41 µs` vs. `657.90 – 1,744.76 µs`). *Inference (unmeasured here)*: per-batch `memfd_create` + `F_ADD_SEALS` + `SCM_RIGHTS` + `F_GET_SEALS` + `mmap` + lazy page faults + `munmap` likely costs more per 64 KiB batch than streaming 64 KiB over a UDS socket, and because `scm_rights_shm` queues many lightweight 36-byte control messages ahead of the consumer, queueing delay also inflates `transit` p50.
- **At 1 MiB (1,024 batches = 1 GiB)**: Both transports achieve multi-GB/s throughput in both `page_probe` (`framed_stream` `3,286.1 – 3,997.2 MB/s`, `transit` p50 `277.93 – 320.93 µs`; `scm_rights_shm` `1,465.9 – 3,400.8 MB/s`, `transit` p50 `319.31 – 365.21 µs`) and `full_read` (`framed_stream` `1,281.0 – 3,855.2 MB/s`, `transit` p50 `322.41 – 360.33 µs`; `scm_rights_shm` `2,282.8 – 3,013.3 MB/s`, `transit` p50 `487.48 – 512.81 µs`). *Inference (unmeasured here)*: the occasional multi-millisecond p99 spikes (`3.5 – 4.9 ms`) and single-run dips on both transports likely reflect hypervisor vCPU preemption on this shared 4-vCPU KVM VM rather than deterministic protocol bottlenecks.
- **Back-pressure counts control messages, not Arrow bytes**: In `scm_rights_shm`, each batch puts only a 16-byte header + metadata (20 bytes in the benchmark = 36 bytes total) + 1 `SCM_RIGHTS` fd onto the control socket, regardless of whether the backing shared memory is 64 KiB or 100 MiB. Kernel socket back-pressure therefore bounds the *count of queued control messages* (determined by the control socket buffer — effective `SO_SNDBUF=65536` / `SO_RCVBUF=65536` on this Linux VM — and kernel SCM_RIGHTS accounting), **not** total shared-memory bytes in flight. A slow consumer was not tested here.
- **Implication for Transect**: Per-batch `memfd` + `SCM_RIGHTS` still requires 1 producer copy on Linux (`write(2)` into the memfd) and 2 on macOS (encode into scratch `Vec`, then copy into the writable mapping), plus a per-batch `mmap` and `munmap` on the consumer. Larger batches might spread the per-batch overhead, but removing the producer's copy or the per-batch mapping requires a different design that this prototype did not test.

---

## Measured Results (builder-measured, remote Linux VM)

All numbers below were measured on `Linux 6.18.65 (x86_64), INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz, 4 logical cores [VM]` at commit `fa7947e`.

Each benchmark cell transfers **1 GiB (`1,073,741,824` bytes)** of Arrow column data (2 fixed-width 8-byte columns: `Int64`, `Float64`; 16 bytes/row) between two separate OS processes (`bench_worker` child -> parent consumer), after 1 uncounted warmup batch and a parent-sent 1-byte stdin `'G'` go signal. Effective socket buffers read back via `getsockopt` on this VM: `framed_stream` `SO_SNDBUF=8388608, SO_RCVBUF=8388608`; `scm_rights_shm` `SO_SNDBUF=65536, SO_RCVBUF=65536` (Linux returns `2x` requested up to `2 * net.core.{w,r}mem_max`).

### Latency Metric Definitions

The benchmark reports three distinct per-batch timing boundaries — they must only be compared like-for-like:

1. **`recv`** (consumer-side call duration): elapsed wall time inside `Consumer::recv_timeout(...)` until the decoded `RecordBatch` is returned. Excludes producer serialization/enqueueing, consumer value reads, and `RecordBatch` drop.
2. **`send`** (producer-side call duration): elapsed wall time inside `Producer::send(...)` (encoding, shm creation/sealing for `scm_rights_shm`, and kernel socket write including back-pressure blocking). Excludes consumer receive, mapping, decoding, and reads.
3. **`transit`** (cross-process send-to-delivery latency — the per-batch latency metric quoted in verdict tables): difference on shared `CLOCK_MONOTONIC` (`monotonic_now_ns()`) from immediately before `Producer::send(...)` to:
   - **`mode=page_probe`**: immediately after `Consumer::recv_timeout(...)` returns the decoded `RecordBatch` (send-to-decoded-batch, including serialization, kernel queueing, receive, and decode, before page probes).
   - **`mode=full_read`**: immediately after the consumer finishes reading and checksum-verifying every value of both columns (send-to-post-read, covering the full cost of consuming all 100% of batch bytes including any lazy shared-memory page faults).

### Summary Across 5 Full Consecutive Runs (builder-measured, remote Linux VM, commit `fa7947e`)

Every range below is derived exclusively from the 5 verbatim runs quoted in full immediately following this table.

| Mode | Transport | Batch size | Batches | Runs >= 1 GB/s | Throughput range (MB/s, 10⁶ B/s) | Throughput range (MiB/s, 2²⁰ B/s) | `transit` p50 (µs) | `transit` p99 (µs) | `recv` p50 (µs) | `recv` p99 (µs) | `send` p50 (µs) | `send` p99 (µs) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `page_probe` | `framed_stream` | 64 KiB | 16,384 | 5/5 | `3,335.1 – 4,486.8` | `3,180.6 – 4,278.9` | `29.14 – 35.73` | `136.34 – 1,667.51` | `10.97 – 12.80` | `61.97 – 73.35` | `13.18 – 15.92` | `34.64 – 48.21` |
| `page_probe` | `scm_rights_shm` | 64 KiB | 16,384 | 4/5 | `676.6 – 2,243.7` | `645.3 – 2,139.8` | `57.93 – 319.12` | `996.46 – 2,755.20` | `12.07 – 13.84` | `54.99 – 375.32` | `24.86 – 30.73` | `82.50 – 353.05` |
| `page_probe` | `framed_stream` | 1,024 KiB | 1,024 | 5/5 | `3,286.1 – 3,997.2` | `3,133.9 – 3,812.1` | `277.93 – 320.93` | `478.73 – 1,199.12` | `249.71 – 291.79` | `452.98 – 1,168.77` | `252.39 – 295.22` | `435.87 – 1,175.37` |
| `page_probe` | `scm_rights_shm` | 1,024 KiB | 1,024 | 5/5 | `1,465.9 – 3,400.8` | `1,398.0 – 3,243.2` | `319.31 – 365.21` | `536.45 – 4,609.33` | `184.25 – 222.24` | `384.83 – 4,406.69` | `296.22 – 335.48` | `500.83 – 4,497.56` |
| `full_read` | `framed_stream` | 64 KiB | 16,384 | 4/5 | `722.3 – 4,514.1` | `688.8 – 4,305.0` | `34.08 – 48.41` | `188.50 – 1,276.26` | `10.61 – 15.63` | `57.46 – 324.89` | `13.24 – 19.07` | `32.84 – 328.15` |
| `full_read` | `scm_rights_shm` | 64 KiB | 16,384 | 5/5 | `1,550.1 – 2,056.3` | `1,478.3 – 1,961.0` | `657.90 – 1,744.76` | `2,786.17 – 3,629.02` | `10.11 – 11.06` | `49.15 – 303.97` | `24.14 – 25.00` | `87.40 – 323.63` |
| `full_read` | `framed_stream` | 1,024 KiB | 1,024 | 5/5 | `1,281.0 – 3,855.2` | `1,221.6 – 3,676.6` | `322.41 – 360.33` | `491.03 – 4,897.44` | `234.80 – 275.77` | `388.86 – 4,651.15` | `262.91 – 304.65` | `384.93 – 4,760.18` |
| `full_read` | `scm_rights_shm` | 1,024 KiB | 1,024 | 5/5 | `2,282.8 – 3,013.3` | `2,177.0 – 2,873.7` | `487.48 – 512.81` | `777.09 – 4,656.48` | `116.79 – 138.26` | `289.06 – 4,141.48` | `335.92 – 347.23` | `536.91 – 4,405.21` |

### Verbatim Test Outputs (5 Full Runs, Commit `fa7947e`, builder-measured, remote Linux VM)

#### Run 1

```text
$ cargo test --release -- --nocapture
    Finished `release` profile [optimized] target(s) in 0.03s
     Running unittests src/lib.rs (target/release/deps/p2_uds_ipc-5587f16206aa36fe)

running 6 tests
test ipc::tests::require_alignment_rejects_unaligned_stream ... ok
test scm_rights_shm::tests::producer_kept_fd_cannot_mutate_sealed_memfd ... ok
test scm_rights_shm::tests::shm_fd_mprotect_write_rejected ... ok
test scm_rights_shm::tests::roundtrip_zero_copy_alignment_and_auto_munmap ... ok
test scm_rights_shm::tests::shm_fd_rejects_writable_mmap ... ok
test framed_stream::tests::roundtrip_with_various_unaligned_metadata_lengths ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/p2_uds_ipc.rs (target/release/deps/p2_uds_ipc-2f16358982d5893a)

running 4 tests
test producer_child_entrypoint ... ok
[sigkill_isolation] transport=framed_stream PASS | child2_pid=56174 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=4160) discarded=(frames=1, bytes=4160) surviving_at_kill={#1:1, #3:1, #4:2} post_kill_sends={#1:59, #3:58, #4:58} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=framed_stream PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=210 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
[sigkill_isolation] transport=scm_rights_shm PASS | child2_pid=56343 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=2064) discarded=(frames=1, bytes=2064) surviving_at_kill={#1:1, #3:1, #4:1} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=scm_rights_shm PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:7, #3:6, #4:6} total_victim_batches_verified=744 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
test test_sigkill_producer_isolation ... ok
test test_recv_timeout_expires ... ok
=========================================================================
Prototype 2 Throughput Benchmark (1 GiB = 1,073,741,824 B Arrow data/run)
Machine: Linux 6.18.65 (x86_64), INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz, 4 logical cores [VM]
=========================================================================
--- Mode: page_probe (1 row per 4 KiB page + final row; transit = send -> decoded batch) ---
effective_sockbuf transport=framed_stream  producer(SO_SNDBUF=8388608, SO_RCVBUF=8388608) consumer(SO_SNDBUF=8388608, SO_RCVBUF=8388608)
mode=page_probe transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.259s producer_elapsed=0.259s throughput=  4145.8 MB/s (  3953.7 MiB/s) | recv p50=  11.24us p99=   63.16us | transit p50=   33.14us p99=   933.21us | send p50=  13.57us p99=   36.96us
effective_sockbuf transport=scm_rights_shm producer(SO_SNDBUF=65536, SO_RCVBUF=65536) consumer(SO_SNDBUF=65536, SO_RCVBUF=65536)
mode=page_probe transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=1.587s producer_elapsed=1.587s throughput=   676.6 MB/s (   645.3 MiB/s) | recv p50=  13.84us p99=  375.32us | transit p50=  257.42us p99=  2361.00us | send p50=  30.73us p99=  353.05us
mode=page_probe transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.327s producer_elapsed=0.327s throughput=  3286.1 MB/s (  3133.9 MiB/s) | recv p50= 268.01us p99= 1168.77us | transit p50=  295.39us p99=  1199.12us | send p50= 269.93us p99= 1175.37us
mode=page_probe transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.387s producer_elapsed=0.387s throughput=  2772.3 MB/s (  2643.9 MiB/s) | recv p50= 208.99us p99= 3385.76us | transit p50=  330.26us p99=  3561.83us | send p50= 308.92us p99= 3506.85us
--- Mode: full_read (wrapping sum over every value; transit = send -> post-read) ---
mode=full_read  transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=1.487s producer_elapsed=1.486s throughput=   722.3 MB/s (   688.8 MiB/s) | recv p50=  15.63us p99=  324.89us | transit p50=   48.41us p99=   353.64us | send p50=  19.07us p99=  328.15us
mode=full_read  transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.693s producer_elapsed=0.692s throughput=  1550.1 MB/s (  1478.3 MiB/s) | recv p50=  10.20us p99=  303.97us | transit p50=  657.90us p99=  2786.17us | send p50=  24.60us p99=  323.63us
mode=full_read  transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.398s producer_elapsed=0.398s throughput=  2696.8 MB/s (  2571.9 MiB/s) | recv p50= 275.77us p99= 3949.89us | transit p50=  360.33us p99=  4053.43us | send p50= 304.65us p99= 3989.67us
mode=full_read  transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.358s producer_elapsed=0.358s throughput=  2998.2 MB/s (  2859.3 MiB/s) | recv p50= 126.57us p99=  305.62us | transit p50=  496.68us p99=  3020.72us | send p50= 338.63us p99=  536.91us
test test_throughput_benchmark ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 9.99s

   Doc-tests p2_uds_ipc

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### Run 2

```text
$ cargo test --release -- --nocapture
    Finished `release` profile [optimized] target(s) in 0.03s
     Running unittests src/lib.rs (target/release/deps/p2_uds_ipc-5587f16206aa36fe)

running 6 tests
test ipc::tests::require_alignment_rejects_unaligned_stream ... ok
test framed_stream::tests::roundtrip_with_various_unaligned_metadata_lengths ... ok
test scm_rights_shm::tests::roundtrip_zero_copy_alignment_and_auto_munmap ... ok
test scm_rights_shm::tests::producer_kept_fd_cannot_mutate_sealed_memfd ... ok
test scm_rights_shm::tests::shm_fd_mprotect_write_rejected ... ok
test scm_rights_shm::tests::shm_fd_rejects_writable_mmap ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/p2_uds_ipc.rs (target/release/deps/p2_uds_ipc-2f16358982d5893a)

running 4 tests
test producer_child_entrypoint ... ok
[sigkill_isolation] transport=framed_stream PASS | child2_pid=56561 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=4160) discarded=(frames=1, bytes=4160) surviving_at_kill={#1:1, #3:0, #4:1} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=framed_stream PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=205 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
[sigkill_isolation] transport=scm_rights_shm PASS | child2_pid=56730 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=2064) discarded=(frames=1, bytes=2064) surviving_at_kill={#1:1, #3:1, #4:1} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=scm_rights_shm PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:7, #3:7, #4:7} total_victim_batches_verified=743 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
test test_sigkill_producer_isolation ... ok
test test_recv_timeout_expires ... ok
=========================================================================
Prototype 2 Throughput Benchmark (1 GiB = 1,073,741,824 B Arrow data/run)
Machine: Linux 6.18.65 (x86_64), INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz, 4 logical cores [VM]
=========================================================================
--- Mode: page_probe (1 row per 4 KiB page + final row; transit = send -> decoded batch) ---
effective_sockbuf transport=framed_stream  producer(SO_SNDBUF=8388608, SO_RCVBUF=8388608) consumer(SO_SNDBUF=8388608, SO_RCVBUF=8388608)
mode=page_probe transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.322s producer_elapsed=0.322s throughput=  3335.1 MB/s (  3180.6 MiB/s) | recv p50=  12.80us p99=   61.97us | transit p50=   29.14us p99=  1667.51us | send p50=  15.92us p99=   48.21us
effective_sockbuf transport=scm_rights_shm producer(SO_SNDBUF=65536, SO_RCVBUF=65536) consumer(SO_SNDBUF=65536, SO_RCVBUF=65536)
mode=page_probe transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.513s producer_elapsed=0.513s throughput=  2092.1 MB/s (  1995.2 MiB/s) | recv p50=  12.46us p99=   63.72us | transit p50=   57.93us p99=  1096.46us | send p50=  27.28us p99=   82.50us
mode=page_probe transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.299s producer_elapsed=0.299s throughput=  3587.8 MB/s (  3421.6 MiB/s) | recv p50= 280.98us p99=  452.98us | transit p50=  307.57us p99=   478.73us | send p50= 282.73us p99=  435.87us
mode=page_probe transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.732s producer_elapsed=0.732s throughput=  1465.9 MB/s (  1398.0 MiB/s) | recv p50= 222.24us p99= 4406.69us | transit p50=  365.21us p99=  4609.33us | send p50= 335.48us p99= 4497.56us
--- Mode: full_read (wrapping sum over every value; transit = send -> post-read) ---
mode=full_read  transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.752s producer_elapsed=0.751s throughput=  1428.5 MB/s (  1362.3 MiB/s) | recv p50=  12.46us p99=  316.91us | transit p50=   34.73us p99=   379.69us | send p50=  15.09us p99=  317.08us
mode=full_read  transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.524s producer_elapsed=0.522s throughput=  2050.7 MB/s (  1955.7 MiB/s) | recv p50=  10.11us p99=   52.86us | transit p50= 1141.48us p99=  2806.98us | send p50=  24.14us p99=  137.31us
mode=full_read  transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.341s producer_elapsed=0.341s throughput=  3152.2 MB/s (  3006.1 MiB/s) | recv p50= 271.00us p99=  938.82us | transit p50=  346.42us p99=  1126.33us | send p50= 297.99us p99= 1035.57us
mode=full_read  transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.356s producer_elapsed=0.356s throughput=  3013.3 MB/s (  2873.7 MiB/s) | recv p50= 138.26us p99=  307.18us | transit p50=  487.48us p99=   838.13us | send p50= 335.92us p99=  556.76us
test test_throughput_benchmark ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.51s

   Doc-tests p2_uds_ipc

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### Run 3

```text
$ cargo test --release -- --nocapture
    Finished `release` profile [optimized] target(s) in 0.02s
     Running unittests src/lib.rs (target/release/deps/p2_uds_ipc-5587f16206aa36fe)

running 6 tests
test ipc::tests::require_alignment_rejects_unaligned_stream ... ok
test framed_stream::tests::roundtrip_with_various_unaligned_metadata_lengths ... ok
test scm_rights_shm::tests::producer_kept_fd_cannot_mutate_sealed_memfd ... ok
test scm_rights_shm::tests::shm_fd_mprotect_write_rejected ... ok
test scm_rights_shm::tests::shm_fd_rejects_writable_mmap ... ok
test scm_rights_shm::tests::roundtrip_zero_copy_alignment_and_auto_munmap ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/p2_uds_ipc.rs (target/release/deps/p2_uds_ipc-2f16358982d5893a)

running 4 tests
test producer_child_entrypoint ... ok
[sigkill_isolation] transport=framed_stream PASS | child2_pid=56940 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=4160) discarded=(frames=1, bytes=4160) surviving_at_kill={#1:1, #3:0, #4:0} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=framed_stream PASS | rounds=20 kills_with_partial_frame=1/20 truncated_bytes=(min=365440 max=365440) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=209 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
[sigkill_isolation] transport=scm_rights_shm PASS | child2_pid=57109 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=2064) discarded=(frames=1, bytes=2064) surviving_at_kill={#1:1, #3:1, #4:1} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=scm_rights_shm PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:7, #3:6, #4:7} total_victim_batches_verified=747 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
test test_sigkill_producer_isolation ... ok
=========================================================================
Prototype 2 Throughput Benchmark (1 GiB = 1,073,741,824 B Arrow data/run)
Machine: Linux 6.18.65 (x86_64), INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz, 4 logical cores [VM]
=========================================================================
--- Mode: page_probe (1 row per 4 KiB page + final row; transit = send -> decoded batch) ---
effective_sockbuf transport=framed_stream  producer(SO_SNDBUF=8388608, SO_RCVBUF=8388608) consumer(SO_SNDBUF=8388608, SO_RCVBUF=8388608)
mode=page_probe transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.290s producer_elapsed=0.290s throughput=  3706.8 MB/s (  3535.1 MiB/s) | recv p50=  12.61us p99=   62.36us | transit p50=   29.44us p99=   136.34us | send p50=  14.81us p99=   41.45us
effective_sockbuf transport=scm_rights_shm producer(SO_SNDBUF=65536, SO_RCVBUF=65536) consumer(SO_SNDBUF=65536, SO_RCVBUF=65536)
mode=page_probe transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.499s producer_elapsed=0.499s throughput=  2152.4 MB/s (  2052.7 MiB/s) | recv p50=  12.48us p99=   57.34us | transit p50=   61.95us p99=   996.46us | send p50=  26.46us p99=   83.90us
mode=page_probe transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.312s producer_elapsed=0.312s throughput=  3443.3 MB/s (  3283.8 MiB/s) | recv p50= 291.79us p99=  494.06us | transit p50=  320.93us p99=  1013.30us | send p50= 295.22us p99=  487.60us
mode=page_probe transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.337s producer_elapsed=0.336s throughput=  3190.8 MB/s (  3043.0 MiB/s) | recv p50= 195.40us p99=  398.05us | transit p50=  337.96us p99=   551.52us | send p50= 314.24us p99=  519.16us
--- Mode: full_read (wrapping sum over every value; transit = send -> post-read) ---
mode=full_read  transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.238s producer_elapsed=0.238s throughput=  4514.1 MB/s (  4305.0 MiB/s) | recv p50=  10.61us p99=   57.46us | transit p50=   34.38us p99=   188.50us | send p50=  13.24us p99=   32.84us
mode=full_read  transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.616s producer_elapsed=0.614s throughput=  1742.0 MB/s (  1661.3 MiB/s) | recv p50=  10.62us p99=  274.35us | transit p50= 1418.30us p99=  3554.24us | send p50=  24.41us p99=  308.43us
mode=full_read  transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.279s producer_elapsed=0.278s throughput=  3855.2 MB/s (  3676.6 MiB/s) | recv p50= 234.80us p99=  455.39us | transit p50=  322.41us p99=   601.02us | send p50= 262.91us p99=  454.34us
mode=full_read  transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.470s producer_elapsed=0.470s throughput=  2282.8 MB/s (  2177.0 MiB/s) | recv p50= 122.42us p99= 4141.48us | transit p50=  505.02us p99=  4656.48us | send p50= 340.31us p99= 4405.21us
test test_throughput_benchmark ... ok
test test_recv_timeout_expires ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.60s

   Doc-tests p2_uds_ipc

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### Run 4

```text
$ cargo test --release -- --nocapture
    Finished `release` profile [optimized] target(s) in 0.03s
     Running unittests src/lib.rs (target/release/deps/p2_uds_ipc-5587f16206aa36fe)

running 6 tests
test ipc::tests::require_alignment_rejects_unaligned_stream ... ok
test scm_rights_shm::tests::producer_kept_fd_cannot_mutate_sealed_memfd ... ok
test scm_rights_shm::tests::roundtrip_zero_copy_alignment_and_auto_munmap ... ok
test framed_stream::tests::roundtrip_with_various_unaligned_metadata_lengths ... ok
test scm_rights_shm::tests::shm_fd_mprotect_write_rejected ... ok
test scm_rights_shm::tests::shm_fd_rejects_writable_mmap ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/p2_uds_ipc.rs (target/release/deps/p2_uds_ipc-2f16358982d5893a)

running 4 tests
test producer_child_entrypoint ... ok
[sigkill_isolation] transport=framed_stream PASS | child2_pid=57315 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=4160) discarded=(frames=1, bytes=4160) surviving_at_kill={#1:1, #3:1, #4:1} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=framed_stream PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=210 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
[sigkill_isolation] transport=scm_rights_shm PASS | child2_pid=57484 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=2064) discarded=(frames=1, bytes=2064) surviving_at_kill={#1:1, #3:1, #4:1} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=scm_rights_shm PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=737 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
test test_sigkill_producer_isolation ... ok
test test_recv_timeout_expires ... ok
=========================================================================
Prototype 2 Throughput Benchmark (1 GiB = 1,073,741,824 B Arrow data/run)
Machine: Linux 6.18.65 (x86_64), INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz, 4 logical cores [VM]
=========================================================================
--- Mode: page_probe (1 row per 4 KiB page + final row; transit = send -> decoded batch) ---
effective_sockbuf transport=framed_stream  producer(SO_SNDBUF=8388608, SO_RCVBUF=8388608) consumer(SO_SNDBUF=8388608, SO_RCVBUF=8388608)
mode=page_probe transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.300s producer_elapsed=0.300s throughput=  3575.7 MB/s (  3410.0 MiB/s) | recv p50=  12.18us p99=   73.35us | transit p50=   35.73us p99=  1187.01us | send p50=  14.75us p99=   43.53us
effective_sockbuf transport=scm_rights_shm producer(SO_SNDBUF=65536, SO_RCVBUF=65536) consumer(SO_SNDBUF=65536, SO_RCVBUF=65536)
mode=page_probe transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.479s producer_elapsed=0.478s throughput=  2243.7 MB/s (  2139.8 MiB/s) | recv p50=  12.07us p99=   54.99us | transit p50=  319.12us p99=  2755.20us | send p50=  24.86us p99=  100.11us
mode=page_probe transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.293s producer_elapsed=0.292s throughput=  3669.5 MB/s (  3499.5 MiB/s) | recv p50= 273.56us p99=  518.51us | transit p50=  304.56us p99=   747.04us | send p50= 275.33us p99=  524.04us
mode=page_probe transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.346s producer_elapsed=0.346s throughput=  3100.9 MB/s (  2957.2 MiB/s) | recv p50= 209.32us p99=  449.53us | transit p50=  345.19us p99=   602.11us | send p50= 323.47us p99=  556.83us
--- Mode: full_read (wrapping sum over every value; transit = send -> post-read) ---
mode=full_read  transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.332s producer_elapsed=0.332s throughput=  3232.7 MB/s (  3083.0 MiB/s) | recv p50=  12.01us p99=  118.11us | transit p50=   34.08us p99=   258.48us | send p50=  14.82us p99=   85.43us
mode=full_read  transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.522s producer_elapsed=0.521s throughput=  2056.3 MB/s (  1961.0 MiB/s) | recv p50=  10.63us p99=   49.96us | transit p50= 1109.10us p99=  3629.02us | send p50=  25.00us p99=  102.11us
mode=full_read  transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.838s producer_elapsed=0.838s throughput=  1281.0 MB/s (  1221.6 MiB/s) | recv p50= 270.66us p99= 4651.15us | transit p50=  350.43us p99=  4897.44us | send p50= 294.66us p99= 4760.18us
mode=full_read  transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.372s producer_elapsed=0.372s throughput=  2887.2 MB/s (  2753.4 MiB/s) | recv p50= 132.52us p99=  366.05us | transit p50=  512.81us p99=   777.09us | send p50= 347.23us p99=  550.15us
test test_throughput_benchmark ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.20s

   Doc-tests p2_uds_ipc

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### Run 5

```text
$ cargo test --release -- --nocapture
    Finished `release` profile [optimized] target(s) in 0.03s
     Running unittests src/lib.rs (target/release/deps/p2_uds_ipc-5587f16206aa36fe)

running 6 tests
test ipc::tests::require_alignment_rejects_unaligned_stream ... ok
test scm_rights_shm::tests::roundtrip_zero_copy_alignment_and_auto_munmap ... ok
test framed_stream::tests::roundtrip_with_various_unaligned_metadata_lengths ... ok
test scm_rights_shm::tests::producer_kept_fd_cannot_mutate_sealed_memfd ... ok
test scm_rights_shm::tests::shm_fd_rejects_writable_mmap ... ok
test scm_rights_shm::tests::shm_fd_mprotect_write_rejected ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/p2_uds_ipc.rs (target/release/deps/p2_uds_ipc-2f16358982d5893a)

running 4 tests
test producer_child_entrypoint ... ok
[sigkill_isolation] transport=framed_stream PASS | child2_pid=57690 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=4160) discarded=(frames=1, bytes=4160) surviving_at_kill={#1:1, #3:2, #4:1} post_kill_sends={#1:58, #3:58, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=framed_stream PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=210 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
[sigkill_isolation] transport=scm_rights_shm PASS | child2_pid=57859 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=2064) discarded=(frames=1, bytes=2064) surviving_at_kill={#1:1, #3:1, #4:0} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=scm_rights_shm PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=743 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
test test_sigkill_producer_isolation ... ok
=========================================================================
Prototype 2 Throughput Benchmark (1 GiB = 1,073,741,824 B Arrow data/run)
Machine: Linux 6.18.65 (x86_64), INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz, 4 logical cores [VM]
=========================================================================
--- Mode: page_probe (1 row per 4 KiB page + final row; transit = send -> decoded batch) ---
effective_sockbuf transport=framed_stream  producer(SO_SNDBUF=8388608, SO_RCVBUF=8388608) consumer(SO_SNDBUF=8388608, SO_RCVBUF=8388608)
mode=page_probe transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.239s producer_elapsed=0.239s throughput=  4486.8 MB/s (  4278.9 MiB/s) | recv p50=  10.97us p99=   64.20us | transit p50=   34.61us p99=   345.67us | send p50=  13.18us p99=   34.64us
effective_sockbuf transport=scm_rights_shm producer(SO_SNDBUF=65536, SO_RCVBUF=65536) consumer(SO_SNDBUF=65536, SO_RCVBUF=65536)
mode=page_probe transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.504s producer_elapsed=0.503s throughput=  2130.9 MB/s (  2032.2 MiB/s) | recv p50=  12.72us p99=   73.55us | transit p50=  133.29us p99=  2655.08us | send p50=  26.45us p99=  121.42us
mode=page_probe transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.269s producer_elapsed=0.269s throughput=  3997.2 MB/s (  3812.1 MiB/s) | recv p50= 249.71us p99=  456.42us | transit p50=  277.93us p99=   482.38us | send p50= 252.39us p99=  435.99us
mode=page_probe transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.316s producer_elapsed=0.316s throughput=  3400.8 MB/s (  3243.2 MiB/s) | recv p50= 184.25us p99=  384.83us | transit p50=  319.31us p99=   536.45us | send p50= 296.22us p99=  500.83us
--- Mode: full_read (wrapping sum over every value; transit = send -> post-read) ---
mode=full_read  transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.387s producer_elapsed=0.386s throughput=  2778.1 MB/s (  2649.4 MiB/s) | recv p50=  11.08us p99=  168.88us | transit p50=   47.16us p99=  1276.26us | send p50=  13.79us p99=  170.49us
mode=full_read  transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.545s producer_elapsed=0.543s throughput=  1971.6 MB/s (  1880.3 MiB/s) | recv p50=  11.06us p99=   49.15us | transit p50= 1744.76us p99=  2963.43us | send p50=  24.71us p99=   87.40us
mode=full_read  transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.291s producer_elapsed=0.291s throughput=  3689.6 MB/s (  3518.7 MiB/s) | recv p50= 251.68us p99=  388.86us | transit p50=  335.95us p99=   491.03us | send p50= 280.49us p99=  384.93us
mode=full_read  transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.358s producer_elapsed=0.358s throughput=  2999.0 MB/s (  2860.1 MiB/s) | recv p50= 116.79us p99=  289.06us | transit p50=  500.45us p99=   976.04us | send p50= 336.47us p99=  572.92us
test test_throughput_benchmark ... ok
test test_recv_timeout_expires ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.36s

   Doc-tests p2_uds_ipc

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

---

## macOS Read-Only Protection: What It Does and Does Not Guarantee

macOS (XNU) has neither `memfd_create(2)` nor `F_ADD_SEALS`/`F_GET_SEALS`. On `#[cfg(not(target_os = "linux"))]`, `scm_rights_shm` implements the POSIX `shm_open` fallback:

1. Encode Arrow IPC into reusable scratch memory to obtain exact `payload_len`.
2. Create an exclusive POSIX shared-memory object (`shm_open(name, O_CREAT | O_EXCL | O_RDWR, 0600)`) with a short name (`"/p2_<pid_hex>_<seq_hex>"`, formatted by `scm_rights_shm::shm_object_name`, kept `<= 31` bytes because of macOS's `PSHMNAMLEN = 31` limit — **read** from Apple Darwin `bsd/sys/posix_shm.h` / `shm_open(2)` man page, not independently probed by a test here).
3. Size it once via `ftruncate(&rw_fd, payload_len)` (**read** from Apple XNU `bsd/kern/posix_shm.c` (`pshm_truncate`): XNU rejects a second `ftruncate` on a POSIX shm object with `EINVAL` and rounds `st_size` up to the host page size — not directly tested by a dedicated unit test in this crate).
4. Open a second read-only descriptor (`ro_fd = shm_open(name, O_RDONLY, 0)`), then immediately call `shm_unlink(name)` so the object becomes anonymous.
5. Map `rw_fd` writable via `MmapOptions::new().len(payload_len).map_mut(&rw_fd)` (chosen because XNU `pshm_ops` rejects `write(2)` with `ENOTSUP` — **read** from Apple XNU `bsd/kern/posix_shm.c` `pshm_ops`, not directly tested by a unit test in this crate), copy the Arrow IPC bytes, explicitly drop `mmap_mut` (`munmap`), and close `rw_fd`.
6. Send `ro_fd` over UDS `SCM_RIGHTS` (with `SO_NOSIGPIPE` enabled on the socket, and consumer explicitly setting `FD_CLOEXEC` because macOS lacks `MSG_CMSG_CLOEXEC`).
7. On the consumer, verify `fstat(&ro_fd).st_size >= payload_len`, map exact `payload_len` bytes read-only via `MmapOptions::new().len(payload_len).map(&ro_fd)`, close `ro_fd` immediately (to stay under macOS's low default soft `RLIMIT_NOFILE = 256` — **read** from Apple `getrlimit(2)` / `launchd` defaults, not directly queried in tests), wrap in `Bytes::from_owner(OwnedMmap)`, and enforce the exact same `.with_require_alignment(true)` + 64-byte pointer + zero-copy range checks as Linux.

**What this DOES guarantee on macOS (and what is tested vs. read):**
- Once `shm_unlink` completes, no other process can open the segment by name.
- **Tested on both Linux and macOS** (compiled for `aarch64-apple-darwin`; executed on Linux here and on macOS by the manager):
  - `shm_fd_rejects_writable_mmap` verifies that `MmapOptions::map_mut(&frame.fd)` on the received fd fails.
  - `shm_fd_mprotect_write_rejected` maps the received fd read-only and verifies that `Mmap::make_mut` (`mprotect(PROT_READ | PROT_WRITE)`) fails with `PermissionDenied` (`EACCES`/`EPERM`).
- **Read, not tested here**: XNU rejecting a second `ftruncate` (`EINVAL`) in `bsd/kern/posix_shm.c` (`pshm_truncate`), `write(2)` returning `ENOTSUP` (`pshm_ops`), `PSHMNAMLEN = 31` (`bsd/sys/posix_shm.h`), and default soft `RLIMIT_NOFILE = 256` (`getrlimit(2)`).
- **Producer-discipline only**: A cooperative producer following `scm_rights_shm::Producer` unmaps `mmap_mut` and closes `rw_fd` before sending `ro_fd`, so *that* producer retains no writable handle. Nothing in the kernel enforces that discipline against a buggy or adversarial producer.

**What this DOES NOT guarantee on macOS (unlike Linux `memfd` seals):**
- **No kernel-enforced cross-process write seal (directly tested per platform)**:
  - On **Linux**, `producer_kept_fd_cannot_mutate_sealed_memfd` (executed and passing here) proves that even if the producer keeps its original `memfd` open after sending it, `write(2)` (`EPERM`), `ftruncate(2)` (`EPERM`), and `MmapOptions::map_mut` (`PermissionDenied`) all fail and the consumer's mapped bytes remain unchanged.
  - On **macOS**, `producer_kept_mapping_can_mutate_consumer_view` (`#[cfg(target_os = "macos")]`, compile-checked for `aarch64-apple-darwin` here; executed on macOS by the manager) proves the opposite: a producer that keeps its writable mapping after sending `ro_fd` can write `0x42` over `0x11` and the consumer's already-established read-only mapping immediately observes `0x42` (concurrent mutation behind immutable Rust `&[u8]` / Arrow `Buffer` references would be Undefined Behavior).
- **No consumer-side immutability verification**: macOS has no `F_GET_SEALS` equivalent; `memmap2::MmapOptions::map_if_safe()` returns `MapIfSafeError::NotSupported`, so the consumer must trust producer protocol discipline.
- **Unmeasured global-namespace window**: Between `shm_open(O_CREAT)` and `shm_unlink()`, the name exists in the global POSIX shm namespace. The duration of this window is **not measured** here, and scheduler preemption of the producer between those two syscalls widens it arbitrarily. If a producer is `SIGKILL`ed before `shm_unlink()`, that named shm entry leaks in the kernel until explicitly unlinked or rebooted (the unpaced SIGKILL test on non-Linux actively sweeps and counts any leaked `/p2_<pid>_<seq>` names via `shm_unlink`). Linux `memfd_create` has no name in any namespace and cannot leak a name on `SIGKILL`.

---

## Inventory of `unsafe` and Product-Crate Invariant Deviations

The product crates (`crates/libtransect`, `crates/transect`, `crates/transectpy`) enforce `#![forbid(unsafe_code)]`, Clippy pedantic + panic/indexing/division bans, >=90% line coverage, and decision-0005 dependency notes. Every deviation in this throwaway spike is listed below:

### Every `unsafe` block in `prototypes/p2_uds_ipc/`

| Location | Platform | Why it exists | Can product crates eliminate it? |
| --- | --- | --- | --- |
| `src/framed_stream.rs:531` (`slice::from_raw_parts_mut` into spare `MaybeUninit<u8>` capacity of `MutableBuffer`) & `src/framed_stream.rs:548` (`MutableBuffer::set_len`) | Linux & macOS | Avoids zero-initializing 64 KiB – 1 MiB of `MutableBuffer` before `rustix::net::recv` overwrites every byte. | **Yes.** Replace with `MutableBuffer::from_len_zeroed(total_len)` (zero `unsafe`, at the cost of zeroing memory before `recv`). |
| `src/scm_rights_shm.rs:344` (`MmapOptions::map_mut(&rw_fd)`) | macOS / non-Linux only | Populates the POSIX `shm_open` object via writable `mmap` because XNU `pshm_ops` rejects `write(2)` with `ENOTSUP` (read from XNU `bsd/kern/posix_shm.c`). | **No** for POSIX `shm_open` on macOS (unless using an unlinked regular file in `$TMPDIR`, which loses pure-memory guarantee). **Zero `unsafe` on Linux**, which writes to `memfd` via safe `rustix::io::write`. |
| `src/scm_rights_shm.rs:779` (`MmapOptions::map(fd)`) | macOS / non-Linux only | macOS has no `F_GET_SEALS`, so `memmap2::MmapOptions::map_if_safe()` returns `NotSupported`. | **No** for zero-copy `mmap` on macOS. **Zero `unsafe` on Linux**, where `memmap2 0.9.12`'s safe `MmapOptions::map_if_safe()` kernel-verifies `F_SEAL_WRITE \| F_SEAL_SHRINK` + file size. |
| `src/scm_rights_shm.rs:989` (`MmapOptions::map_mut(&frame.fd)` in `#[cfg(test)]` `shm_fd_rejects_writable_mmap`) | Linux & macOS (unit test only) | Negative test asserting the kernel rejects a writable mapping of the received fd. | Test-only. |
| `src/scm_rights_shm.rs:1088` (`MmapOptions::map_mut(&kept_fd)` in `#[cfg(test)]` `producer_kept_fd_cannot_mutate_sealed_memfd`) | Linux (unit test only) | Negative test asserting a producer's kept sealed memfd cannot be mapped writable. | Test-only. |
| `src/scm_rights_shm.rs:1132, 1146, 1151, 1154` (`map_mut` + `read_volatile`/`write_volatile` in `#[cfg(test)]` `producer_kept_mapping_can_mutate_consumer_view`) | macOS (unit test only) | Demonstrates that a macOS producer retaining its writable mapping mutates the consumer's already-mapped read-only view live. | Test-only. |

**Important finding for `#![forbid(unsafe_code)]`**: Using `rustix 1.1.6` (safe `sendmsg`/`recvmsg` + `memfd_create` + `fcntl_add_seals`) together with `memmap2 0.9.12`'s safe `MmapOptions::map_if_safe()`, the **entire Linux `scm_rights_shm` library path compiles with zero `unsafe` blocks**. By contrast, `scm_rights_shm` on macOS inherently requires `unsafe` (2 library blocks) and lacks kernel-verified immutability.

### Other product-crate rules not enforced in this spike

- **Clippy pedantic / panic bans**: `src/framed_stream.rs`, `src/scm_rights_shm.rs`, `src/ipc.rs`, and `src/socket_util.rs` do not enable the workspace lint table and use `.unwrap()` on fixed-length `try_into()` header slices, `unreachable!()`, slice indexing, integer modulo/division, and `as` casts. All are trivial to convert to fallible/checked expressions if promoted to product code.
- **Dependency policy**: `prototypes/p2_uds_ipc/Cargo.toml` specifies compatible SemVer ranges (without decision-0005 rationale notes), while `prototypes/p2_uds_ipc/Cargo.lock` holds the exact pinned resolution independently of the root workspace.
- **Coverage & handbook gates**: No `just` recipes or `llvm-cov` coverage gates were run per the maintainer ruling for this spike.

---

## Deviations from the Prompt & API Differences

1. **`Producer::send` / `Consumer::recv` signatures**: Both modules expose `Producer::send(&mut self, meta: &[u8], batch: &RecordBatch) -> Result<()>` and `Consumer::recv(&mut self) -> Result<(Vec<u8>, RecordBatch)>` (with `Result` and `&mut self`), plus `Consumer::recv_timeout(&mut self, timeout: Duration)` for real bounded waits, `Consumer::stats()` / `poll_nonblocking()` / `has_ready_frames()` for mid-write `SIGKILL` and EOF-drain verification, `scm_rights_shm::Consumer::recv_with_mapping_range` / `live_mappings()` for zero-copy + auto-`munmap` verification, and `Producer::send_paced(...)` (same wire format, paced chunk writes for deterministic truncated-frame coverage alongside the unpaced 20-round kill loop).
2. **`arrow-ipc 60.2.0` / `arrow-array 60.2.0` / `arrow-buffer 60.2.0` APIs**:
   - `StreamDecoder::new().with_require_alignment(true)` works directly on `arrow_buffer::Buffer`, and `arrow_buffer::Buffer::from(bytes::Bytes)` is zero-copy (preserving the `Bytes::from_owner` backing allocation and running its `Drop` when the `RecordBatch` drops).
   - `arrow_array` 60.2.0 does not re-export `ArrayData` at crate root, so `verify_batch_buffers` walks `col.to_data()` iteratively with type inference instead of adding an unrequested `arrow-data` dependency to `Cargo.toml`.
   - `StreamWriter::try_new_with_options(writer, schema, IpcWriteOptions::try_new(64, false, MetadataVersion::V5)?)` is unbuffered by default in 60.2.0; on Linux `scm_rights_shm` pairs it with a 4 KiB stack-buffered `StackBufFdWriter` so flatbuffer headers coalesce while >=4 KiB Arrow array buffers write straight to `memfd` without an intermediate userspace copy.
3. **`rustix 1.1.6` APIs**:
   - `rustix::net::recv(&fd, &mut [u8], flags)` returns `Ok((bytes_read, recv_len))` (`usize`, not a slice), whereas `recv(&fd, &mut [MaybeUninit<u8>], flags)` returns `Ok(((init_slice, uninit_slice), recv_len))`.
   - `rustix::net::sockopt::set_socket_nosigpipe` handles macOS `SO_NOSIGPIPE`, while Linux passes `SendFlags::NOSIGNAL` and `RecvFlags::CMSG_CLOEXEC`.
   - Socket buffer sizing is split: `framed_stream` requests up to 4 MiB buffers (overriding macOS's 8 KiB default for bulk throughput), while `scm_rights_shm` requests a bounded 32 KiB / 16 KiB control buffer. Both sides read back effective `SO_SNDBUF`/`SO_RCVBUF` via `getsockopt`.
4. **Benchmark methodology**:
   - Each run transfers exact `1 GiB` (`1,073,741,824` bytes, >= 1 GB under both decimal and binary units) of Arrow array data after 1 uncounted warmup batch and a 1-byte stdin `'G'` go signal from the parent after starting the parent timer.
   - Both `mode=page_probe` (1 row per 4 KiB page + final row) and `mode=full_read` (wrapping sum over every value of both columns) are run and reported.
   - All tests in `tests/p2_uds_ipc.rs` serialize via a single process-wide `SERIAL_TEST_LOCK` so `libtest`'s parallel threads never run `SIGKILL` tests concurrently with the 1 GiB throughput benchmark.

---

## What Could Not Be Tested Here

- **macOS Apple Silicon (`aarch64-apple-darwin`) runtime execution**: This builder runs on remote Linux x86_64. The macOS `shm_open` + `O_RDONLY` + `SO_NOSIGPIPE` + `fcntl(FD_CLOEXEC)` code path (including `producer_kept_mapping_can_mutate_consumer_view`) was compile-checked via `cargo check --tests --target aarch64-apple-darwin` (0 errors, 0 warnings), **not executed**. Actual macOS throughput, `shm_open`/`ftruncate`/`O_RDONLY` runtime behavior, `RLIMIT_NOFILE` headroom under 16,384 `SCM_RIGHTS` transfers, and Apple Silicon page-size effects remain to be verified by the manager's macOS rerun.
- **Slow consumer / memory back-pressure on `scm_rights_shm`**: Because `scm_rights_shm` back-pressure counts 36-byte control messages (and kernel fd accounting) rather than Arrow payload bytes, a slow or stalled consumer can accumulate many large in-flight shared-memory objects up to the control socket's message limit. Slow-consumer memory pressure and application-level byte budgets were not tested.
- **Multi-producer throughput and fresh (non-reused) benchmark batches**: `test_throughput_benchmark` runs a single producer re-sending one pre-built `RecordBatch` (hot in producer caches, with fresh per-batch metadata) to an immediately draining consumer. Contended multi-producer throughput and freshly constructed/cold-cache batches were not tested.
- **Bare-metal Linux latency stability**: This remote Linux host is a 4-vCPU KVM VM. *Inference (unmeasured here)*: the multi-millisecond p99 spikes (`3.5 – 4.9 ms`) and single-run throughput dips observed on both transports likely reflect hypervisor vCPU preemption rather than deterministic protocol bottlenecks and should be re-checked on bare metal if tail latency is decision-critical.
- **Multi-MiB batches (>1 MiB) and pooled shared memory**: Out of scope for this prototype, which tested per-batch anonymous shm at 64 KiB and 1 MiB only.
