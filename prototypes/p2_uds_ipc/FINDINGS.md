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
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.02s
```

- **Cross-target compile check**: `cargo check --tests --target aarch64-apple-darwin` passed with 0 errors and 0 warnings at commit `33621cc` and again at commit `460bfdf` (which adds only the `#[cfg(target_os = "linux")]` `/proc` diagnostic for R16 and leaves macOS code, assertions, and the benchmark unchanged; compile-time only — macOS runtime was not executed here).

---

## Hypothesis Verdicts

Original hypothesis:

> Both framed `SOCK_STREAM` UDS and `SCM_RIGHTS` fd-passing can sustain >1 GB/s local throughput on 64 KB – 1 MB Arrow batches while surviving an abrupt `SIGKILL` of an active producer process mid-message without hanging, corrupting state, or dropping messages from surviving producers.

**Overall verdict (builder-measured, remote Linux VM, 5 full runs at `33621cc` + 5 diagnostic runs at `460bfdf`):** **Partly.** Crash isolation under `SIGKILL` (with the unpaced Linux `/proc` evidence split by transport below), 64-byte alignment (enforced by this crate's own pointer checks), and consumer-side zero-copy with automatic `munmap` **held** on 5/5 runs for both transports; the `>1 GB/s` sustained throughput claim **partly held** on this shared 4-vCPU KVM VM because 1 of 5 runs at `33621cc` dipped below 1 GB/s on `scm_rights_shm` @ 1 MiB (`page_probe`: `902.9 MB/s`), `framed_stream` @ 64 KiB (`full_read`: `755.6 MB/s`), and `framed_stream` @ 1 MiB (`full_read`: `931.7 MB/s`).

### Functional Verdicts (Crash Isolation, Alignment, Consumer Zero-Copy & Producer Copies)

| Sub-hypothesis | Platform | Verdict | Evidence |
| --- | --- | --- | --- |
| **1. `SIGKILL` crash isolation (`framed_stream` & `scm_rights_shm`)** | Remote Linux VM *(builder-measured)* | **Held** *(5/5 runs at `33621cc` & `460bfdf`; unpaced send-syscall proof holds for `framed_stream`, not `scm_rights_shm`)* | **Paced round** (5/5 runs at both `33621cc` and `460bfdf`): deterministic truncated frame (`4,160 B` framed / `2,064 B` shm), 1 partial frame discarded, exact `0..60` (64 KiB) from `#1, #3, #4` with every survivor delivering `>= 58` post-kill batches (`send_ns > kill_ts_ns`), full `Schema` + value equality, all 4 sockets drained to EOF, `open_fds=(4->4)` under one 20 s deadline. **Unpaced 20-round stress** (100 kills/transport across 5 runs at `460bfdf`, with a 3 ms consumer sleep after each pre-kill victim batch to induce back-pressure; see R16 section below): 0 hangs, 0 extra survivor frames, `min_post_kill_sends >= 6`, `open_fds=(4->4)`. For **`framed_stream`**, **`100/100` unpaced kills were measured inside `sendmsg` (`syscall 46`, `stat={S:100}`)**, with `0/100` partial frames at `460bfdf` (`1/100` at `365,440 B` at `33621cc`) and `453` complete victim frames delivered after `SIGKILL` (`3–7`/round). For **`scm_rights_shm`**, **`0/100` unpaced kills were measured inside a blocked send syscall** (`100/100` `running`, `stat={R:100}`), with `0/100` partial frames and `3,197` complete victim frames delivered after `SIGKILL` (`27–39`/round) — proving an actively running producer with a deep control-socket queue was killed without corrupting survivors or leaking fds, **not** that `SIGKILL` interrupted a blocked send syscall. |
| **1. `SIGKILL` crash isolation (`framed_stream` & `scm_rights_shm`)** | macOS Apple Silicon | **Not executed by builder** | Compile-checked via `cargo check --tests --target aarch64-apple-darwin` (0 errors, 0 warnings); includes non-Linux `shm_unlink` leak sweep and `/dev/fd` check. |
| **2. 64-byte alignment + `.with_require_alignment(true)` + consumer zero-copy `Bytes::from_owner` (`munmap` on drop)** | Remote Linux VM *(builder-measured)* | **Held** *(64-byte check is crate-enforced; zero-copy is consumer decode only; 5/5 runs)* | Both transports decode with `StreamDecoder::new().with_require_alignment(true)` and produce 64-byte aligned column buffers (including nullable validity bitmaps). **Alignment attribution (R15):** `StreamDecoder::new().with_require_alignment(true)` rejected a 1-byte shift (`require_alignment_rejects_unaligned_stream`) and **accepted** an 8-byte shift (`8 mod 64` for `Int64`/`Float64`, pinned by `require_alignment_accepts_8_mod_64_while_crate_rejects_it`); the **64-byte alignment property is enforced by this crate's own pointer checks** (`decode_single_batch_aligned` and `verify_batch_buffers`), not by Arrow's flag. **Zero-copy & producer copies:** in `scm_rights_shm`, **zero-copy holds on the consumer decode side only** (every decoded Arrow buffer pointer lies strictly inside `[map_start, map_end)`, and `live_mappings` transitions `1 -> 0` on `RecordBatch` drop); the producer copies **once on Linux** (`write(2)` into the memfd) and **twice on macOS** (encode into scratch `Vec`, then copy into writable `mmap`). Sealed-memfd immutability under `mprotect` and kept producer fd is directly tested on Linux (`5/5` runs). |
| **2. 64-byte alignment + `.with_require_alignment(true)` + consumer zero-copy `Bytes::from_owner` (`munmap` on drop)** | macOS Apple Silicon | **Not executed by builder** | Compile-checked via `cargo check --tests --target aarch64-apple-darwin` (0 errors, 0 warnings); includes `require_alignment_accepts_8_mod_64_while_crate_rejects_it`, `shm_fd_mprotect_write_rejected`, and `producer_kept_mapping_can_mutate_consumer_view`. |

### Sustained `>1 GB/s` Throughput Verdicts (per Platform, Read Mode, Transport, and Batch Size)

Every Linux number below is **builder-measured, remote Linux VM** across the 5 full verbatim runs at `33621cc` (`1 GiB = 1,073,741,824 B` Arrow data/cell; decimal `1 GB/s = 1,000 MB/s`). Per-batch latency reports cross-process `transit` p50 and p99 (`send -> decoded batch` for `page_probe`; `send -> post-read` for `full_read`).

| Platform | Read Mode | Transport | Batch size | Verdict | Runs >= 1 GB/s | Throughput (MB/s, 10⁶ B/s) | Per-batch `transit` p50 (µs) | Per-batch `transit` p99 (µs) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Remote Linux VM *(builder-measured)* | `page_probe` | `framed_stream` | 64 KiB | **Held** | 5/5 | `3,672.7 – 5,571.0` *(builder-measured, remote Linux VM)* | `25.77 – 388.45` | `125.21 – 859.19` |
| Remote Linux VM *(builder-measured)* | `page_probe` | `scm_rights_shm` | 64 KiB | **Held** | 5/5 | `2,177.7 – 2,495.3` *(builder-measured, remote Linux VM)* | `51.16 – 727.51` | `424.88 – 2,149.72` |
| Remote Linux VM *(builder-measured)* | `page_probe` | `framed_stream` | 1,024 KiB | **Held** | 5/5 | `3,550.4 – 4,260.6` *(builder-measured, remote Linux VM)* | `270.75 – 311.72` | `441.26 – 3,209.97` |
| Remote Linux VM *(builder-measured)* | `page_probe` | `scm_rights_shm` | 1,024 KiB | **Partly (4/5 runs >= 1 GB/s)** | 4/5 | `902.9 – 3,277.5` *(builder-measured, remote Linux VM)* | `321.59 – 374.01` | `595.18 – 4,492.79` |
| Remote Linux VM *(builder-measured)* | `full_read` | `framed_stream` | 64 KiB | **Partly (4/5 runs >= 1 GB/s)** | 4/5 | `755.6 – 4,524.5` *(builder-measured, remote Linux VM)* | `31.47 – 56.81` | `342.71 – 1,958.33` |
| Remote Linux VM *(builder-measured)* | `full_read` | `scm_rights_shm` | 64 KiB | **Held** | 5/5 | `1,505.9 – 2,461.8` *(builder-measured, remote Linux VM)* | `919.99 – 1,610.29` | `2,705.95 – 3,032.67` |
| Remote Linux VM *(builder-measured)* | `full_read` | `framed_stream` | 1,024 KiB | **Partly (4/5 runs >= 1 GB/s)** | 4/5 | `931.7 – 5,570.7` *(builder-measured, remote Linux VM)* | `250.69 – 355.78` | `426.26 – 3,906.05` |
| Remote Linux VM *(builder-measured)* | `full_read` | `scm_rights_shm` | 1,024 KiB | **Held** | 5/5 | `1,677.4 – 3,474.6` *(builder-measured, remote Linux VM)* | `429.26 – 500.10` | `642.93 – 4,438.05` |
| macOS Apple Silicon | `page_probe` & `full_read` | `framed_stream` & `scm_rights_shm` | 64 KiB & 1,024 KiB | **Not executed by builder** | — | Compile-checked only (`aarch64-apple-darwin`); runtime measured locally by manager | — | — |

### Key Architectural Finding: `framed_stream` vs. per-batch `scm_rights_shm`

On this remote Linux x86_64 4-vCPU KVM VM (builder-measured across 5 full runs at `33621cc`), **per-batch anonymous `memfd` + `SCM_RIGHTS` does not beat framed `SOCK_STREAM` at 64 KiB**, and is comparable to or slower than `framed_stream` on un-preempted 1 MiB runs:

- **At 64 KiB (16,384 batches = 1 GiB)**: `framed_stream` outperforms `scm_rights_shm` on peak/typical throughput and on like-for-like cross-process `transit` p50 latency in both `page_probe` (`25.77 – 388.45 µs` vs. `51.16 – 727.51 µs`) and `full_read` (`31.47 – 56.81 µs` vs. `919.99 – 1,610.29 µs`). *Inference (unmeasured here)*: per-batch `memfd_create` + `F_ADD_SEALS` + `SCM_RIGHTS` + `F_GET_SEALS` + `mmap` + lazy page faults + `munmap` likely costs more per 64 KiB batch than streaming 64 KiB over a UDS socket, and because `scm_rights_shm` queues many lightweight 36-byte control messages ahead of the consumer, queueing delay also inflates `transit` p50.
- **At 1 MiB (1,024 batches = 1 GiB)**: Both transports achieve multi-GB/s throughput on un-preempted runs in both `page_probe` (`framed_stream` `3,550.4 – 4,260.6 MB/s`, `transit` p50 `270.75 – 311.72 µs`; `scm_rights_shm` `902.9 – 3,277.5 MB/s`, `transit` p50 `321.59 – 374.01 µs`) and `full_read` (`framed_stream` `931.7 – 5,570.7 MB/s`, `transit` p50 `250.69 – 355.78 µs`; `scm_rights_shm` `1,677.4 – 3,474.6 MB/s`, `transit` p50 `429.26 – 500.10 µs`). *Inference (unmeasured here)*: the occasional multi-millisecond p99 spikes (`3.2 – 4.5 ms`) and single-run dips below 1 GB/s on both transports likely reflect hypervisor vCPU preemption on this shared 4-vCPU KVM VM rather than deterministic protocol bottlenecks.
- **Back-pressure counts control messages, not Arrow bytes**: In `scm_rights_shm`, each batch puts only a 16-byte header + metadata (20 bytes in the benchmark = 36 bytes total) + 1 `SCM_RIGHTS` fd onto the control socket, regardless of whether the backing shared memory is 64 KiB or 100 MiB. Kernel socket back-pressure therefore bounds the *count of queued control messages* (determined by the control socket buffer — effective `SO_SNDBUF=65536` / `SO_RCVBUF=65536` on this Linux VM — and kernel SCM_RIGHTS accounting), **not** total shared-memory bytes in flight. A slow consumer was not tested here.
- **Implication for Transect**: Per-batch `memfd` + `SCM_RIGHTS` still requires 1 producer copy on Linux (`write(2)` into the memfd) and 2 on macOS (encode into scratch `Vec`, then copy into the writable mapping), plus a per-batch `mmap` and `munmap` on the consumer. Larger batches might spread the per-batch overhead, but removing the producer's copy or the per-batch mapping requires a different design that this prototype did not test.

---

## Measured Results (builder-measured, remote Linux VM)

All numbers below were measured on `Linux 6.18.65 (x86_64), INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz, 4 logical cores [VM]` at commit `33621cc`.

Each benchmark cell transfers **1 GiB (`1,073,741,824` bytes)** of Arrow column data (2 fixed-width 8-byte columns: `Int64`, `Float64`; 16 bytes/row) between two separate OS processes (`bench_worker` child -> parent consumer), after 1 uncounted warmup batch and a parent-sent 1-byte stdin `'G'` go signal. Effective socket buffers read back via `getsockopt` on this VM: `framed_stream` `SO_SNDBUF=8388608, SO_RCVBUF=8388608`; `scm_rights_shm` `SO_SNDBUF=65536, SO_RCVBUF=65536` (Linux returns `2x` requested up to `2 * net.core.{w,r}mem_max`).

### Latency Metric Definitions

The benchmark reports three distinct per-batch timing boundaries — they must only be compared like-for-like:

1. **`recv`** (consumer-side call duration): elapsed wall time inside `Consumer::recv_timeout(...)` until the decoded `RecordBatch` is returned. Excludes producer serialization/enqueueing, consumer value reads, and `RecordBatch` drop.
2. **`send`** (producer-side call duration): elapsed wall time inside `Producer::send(...)` (encoding, shm creation/sealing for `scm_rights_shm`, and kernel socket write including back-pressure blocking). Excludes consumer receive, mapping, decoding, and reads.
3. **`transit`** (cross-process send-to-delivery latency — the per-batch latency metric quoted in verdict tables): difference on shared `CLOCK_MONOTONIC` (`monotonic_now_ns()`) from immediately before `Producer::send(...)` to:
   - **`mode=page_probe`**: immediately after `Consumer::recv_timeout(...)` returns the decoded `RecordBatch` (send-to-decoded-batch, including serialization, kernel queueing, receive, and decode, before page probes).
   - **`mode=full_read`**: immediately after the consumer finishes reading and checksum-verifying every value of both columns (send-to-post-read, covering the full cost of consuming all 100% of batch bytes including any lazy shared-memory page faults).

### Summary Across 5 Full Consecutive Runs (builder-measured, remote Linux VM, commit `33621cc`)

Every range below is derived exclusively from the 5 verbatim runs quoted in full immediately following this table.

| Mode | Transport | Batch size | Batches | Runs >= 1 GB/s | Throughput range (MB/s, 10⁶ B/s) | Throughput range (MiB/s, 2²⁰ B/s) | `transit` p50 (µs) | `transit` p99 (µs) | `recv` p50 (µs) | `recv` p99 (µs) | `send` p50 (µs) | `send` p99 (µs) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `page_probe` | `framed_stream` | 64 KiB | 16,384 | 5/5 | `3,672.7 – 5,571.0` | `3,502.6 – 5,312.9` | `25.77 – 388.45` | `125.21 – 859.19` | `8.63 – 12.20` | `50.77 – 68.47` | `9.31 – 14.94` | `34.09 – 48.03` |
| `page_probe` | `scm_rights_shm` | 64 KiB | 16,384 | 5/5 | `2,177.7 – 2,495.3` | `2,076.8 – 2,379.7` | `51.16 – 727.51` | `424.88 – 2,149.72` | `11.19 – 12.17` | `44.69 – 63.79` | `22.04 – 26.86` | `72.49 – 111.45` |
| `page_probe` | `framed_stream` | 1,024 KiB | 1,024 | 5/5 | `3,550.4 – 4,260.6` | `3,386.0 – 4,063.2` | `270.75 – 311.72` | `441.26 – 3,209.97` | `240.68 – 276.70` | `405.06 – 583.83` | `241.62 – 279.31` | `399.70 – 498.92` |
| `page_probe` | `scm_rights_shm` | 1,024 KiB | 1,024 | 4/5 | `902.9 – 3,277.5` | `861.0 – 3,125.7` | `321.59 – 374.01` | `595.18 – 4,492.79` | `193.56 – 250.39` | `431.73 – 4,236.05` | `299.48 – 343.31` | `521.00 – 4,320.47` |
| `full_read` | `framed_stream` | 64 KiB | 16,384 | 4/5 | `755.6 – 4,524.5` | `720.6 – 4,314.9` | `31.47 – 56.81` | `342.71 – 1,958.33` | `10.02 – 32.91` | `57.31 – 291.25` | `12.33 – 34.37` | `35.99 – 290.90` |
| `full_read` | `scm_rights_shm` | 64 KiB | 16,384 | 5/5 | `1,505.9 – 2,461.8` | `1,436.2 – 2,347.7` | `919.99 – 1,610.29` | `2,705.95 – 3,032.67` | `8.97 – 10.60` | `42.50 – 292.57` | `22.23 – 24.56` | `82.96 – 309.27` |
| `full_read` | `framed_stream` | 1,024 KiB | 1,024 | 4/5 | `931.7 – 5,570.7` | `888.6 – 5,312.6` | `250.69 – 355.78` | `426.26 – 3,906.05` | `122.89 – 274.50` | `337.03 – 3,903.59` | `145.39 – 303.13` | `354.46 – 3,831.58` |
| `full_read` | `scm_rights_shm` | 1,024 KiB | 1,024 | 5/5 | `1,677.4 – 3,474.6` | `1,599.7 – 3,313.7` | `429.26 – 500.10` | `642.93 – 4,438.05` | `101.56 – 134.47` | `297.24 – 4,043.44` | `289.81 – 342.21` | `477.48 – 4,232.11` |

### Verbatim Test Outputs (5 Full Runs, Commit `33621cc`, builder-measured, remote Linux VM)

#### Run 1

```text
$ cargo test --release -- --nocapture
   Compiling p2_uds_ipc v0.1.0 (/home/antigravity/BiscuitBin/transect/prototypes/p2_uds_ipc)
    Finished `release` profile [optimized] target(s) in 2.27s
     Running unittests src/lib.rs (target/release/deps/p2_uds_ipc-5587f16206aa36fe)

running 7 tests
test ipc::tests::require_alignment_accepts_8_mod_64_while_crate_rejects_it ... ok
test ipc::tests::require_alignment_rejects_unaligned_stream ... ok
test scm_rights_shm::tests::producer_kept_fd_cannot_mutate_sealed_memfd ... ok
test framed_stream::tests::roundtrip_with_various_unaligned_metadata_lengths ... ok
test scm_rights_shm::tests::shm_fd_mprotect_write_rejected ... ok
test scm_rights_shm::tests::roundtrip_zero_copy_alignment_and_auto_munmap ... ok
test scm_rights_shm::tests::shm_fd_rejects_writable_mmap ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/p2_uds_ipc.rs (target/release/deps/p2_uds_ipc-2f16358982d5893a)

running 4 tests
test producer_child_entrypoint ... ok
test test_recv_timeout_expires ... ok
=========================================================================
Prototype 2 Throughput Benchmark (1 GiB = 1,073,741,824 B Arrow data/run)
Machine: Linux 6.18.65 (x86_64), INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz, 4 logical cores [VM]
=========================================================================
--- Mode: page_probe (1 row per 4 KiB page + final row; transit = send -> decoded batch) ---
effective_sockbuf transport=framed_stream  producer(SO_SNDBUF=8388608, SO_RCVBUF=8388608) consumer(SO_SNDBUF=8388608, SO_RCVBUF=8388608)
mode=page_probe transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.193s producer_elapsed=0.192s throughput=  5571.0 MB/s (  5312.9 MiB/s) | recv p50=   8.63us p99=   68.47us | transit p50=  388.45us p99=   859.19us | send p50=   9.31us p99=   48.03us
effective_sockbuf transport=scm_rights_shm producer(SO_SNDBUF=65536, SO_RCVBUF=65536) consumer(SO_SNDBUF=65536, SO_RCVBUF=65536)
mode=page_probe transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.484s producer_elapsed=0.483s throughput=  2220.7 MB/s (  2117.8 MiB/s) | recv p50=  11.28us p99=   57.33us | transit p50=  582.36us p99=  2104.39us | send p50=  23.18us p99=  101.49us
mode=page_probe transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.302s producer_elapsed=0.302s throughput=  3550.4 MB/s (  3386.0 MiB/s) | recv p50= 276.70us p99=  509.81us | transit p50=  311.72us p99=   555.93us | send p50= 277.38us p99=  498.92us
mode=page_probe transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=1.189s producer_elapsed=1.189s throughput=   902.9 MB/s (   861.0 MiB/s) | recv p50= 250.39us p99= 3875.51us | transit p50=  374.01us p99=  4027.60us | send p50= 343.31us p99= 3935.25us
--- Mode: full_read (wrapping sum over every value; transit = send -> post-read) ---
mode=full_read  transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=1.421s producer_elapsed=1.421s throughput=   755.6 MB/s (   720.6 MiB/s) | recv p50=  32.91us p99=  291.25us | transit p50=   54.08us p99=   655.23us | send p50=  34.37us p99=  290.90us
mode=full_read  transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.713s producer_elapsed=0.712s throughput=  1505.9 MB/s (  1436.2 MiB/s) | recv p50=  10.02us p99=  292.57us | transit p50=  919.99us p99=  2863.70us | send p50=  24.03us p99=  305.35us
mode=full_read  transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.274s producer_elapsed=0.274s throughput=  3915.6 MB/s (  3734.2 MiB/s) | recv p50= 231.91us p99=  394.27us | transit p50=  313.08us p99=   544.52us | send p50= 259.72us p99=  359.60us
mode=full_read  transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.519s producer_elapsed=0.519s throughput=  2067.2 MB/s (  1971.4 MiB/s) | recv p50= 134.47us p99= 3309.12us | transit p50=  500.10us p99=  3655.08us | send p50= 342.21us p99= 3432.58us
test test_throughput_benchmark ... ok
[sigkill_isolation] transport=framed_stream PASS | child2_pid=65901 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=4160) discarded=(frames=1, bytes=4160) surviving_at_kill={#1:2, #3:1, #4:1} post_kill_sends={#1:58, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=framed_stream PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=210 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
[sigkill_isolation] transport=scm_rights_shm PASS | child2_pid=66081 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=2064) discarded=(frames=1, bytes=2064) surviving_at_kill={#1:1, #3:1, #4:0} post_kill_sends={#1:59, #3:59, #4:60} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=scm_rights_shm PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:7, #3:7, #4:7} total_victim_batches_verified=778 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
test test_sigkill_producer_isolation ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 9.56s

   Doc-tests p2_uds_ipc

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### Run 2

```text
$ cargo test --release -- --nocapture
    Finished `release` profile [optimized] target(s) in 0.02s
     Running unittests src/lib.rs (target/release/deps/p2_uds_ipc-5587f16206aa36fe)

running 7 tests
test ipc::tests::require_alignment_rejects_unaligned_stream ... ok
test ipc::tests::require_alignment_accepts_8_mod_64_while_crate_rejects_it ... ok
test scm_rights_shm::tests::producer_kept_fd_cannot_mutate_sealed_memfd ... ok
test framed_stream::tests::roundtrip_with_various_unaligned_metadata_lengths ... ok
test scm_rights_shm::tests::shm_fd_mprotect_write_rejected ... ok
test scm_rights_shm::tests::roundtrip_zero_copy_alignment_and_auto_munmap ... ok
test scm_rights_shm::tests::shm_fd_rejects_writable_mmap ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/p2_uds_ipc.rs (target/release/deps/p2_uds_ipc-2f16358982d5893a)

running 4 tests
test producer_child_entrypoint ... ok
test test_recv_timeout_expires ... ok
[sigkill_isolation] transport=framed_stream PASS | child2_pid=66272 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=4160) discarded=(frames=1, bytes=4160) surviving_at_kill={#1:1, #3:1, #4:1} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=framed_stream PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=210 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
[sigkill_isolation] transport=scm_rights_shm PASS | child2_pid=66441 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=2064) discarded=(frames=1, bytes=2064) surviving_at_kill={#1:1, #3:1, #4:0} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=scm_rights_shm PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=752 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
test test_sigkill_producer_isolation ... ok
=========================================================================
Prototype 2 Throughput Benchmark (1 GiB = 1,073,741,824 B Arrow data/run)
Machine: Linux 6.18.65 (x86_64), INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz, 4 logical cores [VM]
=========================================================================
--- Mode: page_probe (1 row per 4 KiB page + final row; transit = send -> decoded batch) ---
effective_sockbuf transport=framed_stream  producer(SO_SNDBUF=8388608, SO_RCVBUF=8388608) consumer(SO_SNDBUF=8388608, SO_RCVBUF=8388608)
mode=page_probe transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.275s producer_elapsed=0.275s throughput=  3907.7 MB/s (  3726.7 MiB/s) | recv p50=  11.49us p99=   59.69us | transit p50=   30.94us p99=   284.94us | send p50=  14.60us p99=   44.36us
effective_sockbuf transport=scm_rights_shm producer(SO_SNDBUF=65536, SO_RCVBUF=65536) consumer(SO_SNDBUF=65536, SO_RCVBUF=65536)
mode=page_probe transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.452s producer_elapsed=0.452s throughput=  2373.6 MB/s (  2263.7 MiB/s) | recv p50=  11.56us p99=   55.55us | transit p50=  139.76us p99=   674.47us | send p50=  24.29us p99=  101.41us
mode=page_probe transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.293s producer_elapsed=0.293s throughput=  3658.8 MB/s (  3489.3 MiB/s) | recv p50= 276.12us p99=  490.88us | transit p50=  304.67us p99=   511.94us | send p50= 279.31us p99=  478.20us
mode=page_probe transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.746s producer_elapsed=0.746s throughput=  1439.6 MB/s (  1372.9 MiB/s) | recv p50= 236.92us p99= 4236.05us | transit p50=  366.95us p99=  4492.79us | send p50= 340.66us p99= 4320.47us
--- Mode: full_read (wrapping sum over every value; transit = send -> post-read) ---
mode=full_read  transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.287s producer_elapsed=0.287s throughput=  3736.2 MB/s (  3563.1 MiB/s) | recv p50=  11.95us p99=   60.70us | transit p50=   32.29us p99=   375.56us | send p50=  14.79us p99=   42.26us
mode=full_read  transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.523s producer_elapsed=0.522s throughput=  2051.9 MB/s (  1956.8 MiB/s) | recv p50=   9.76us p99=   45.30us | transit p50= 1610.29us p99=  2970.99us | send p50=  24.52us p99=   97.07us
mode=full_read  transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.193s producer_elapsed=0.192s throughput=  5570.7 MB/s (  5312.6 MiB/s) | recv p50= 122.89us p99=  376.31us | transit p50=  250.69us p99=   683.01us | send p50= 145.39us p99=  440.64us
mode=full_read  transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.314s producer_elapsed=0.314s throughput=  3416.7 MB/s (  3258.5 MiB/s) | recv p50= 101.98us p99=  313.03us | transit p50=  457.11us p99=   642.93us | send p50= 302.21us p99=  480.74us
test test_throughput_benchmark ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.45s

   Doc-tests p2_uds_ipc

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### Run 3

```text
$ cargo test --release -- --nocapture
    Finished `release` profile [optimized] target(s) in 0.02s
     Running unittests src/lib.rs (target/release/deps/p2_uds_ipc-5587f16206aa36fe)

running 7 tests
test ipc::tests::require_alignment_rejects_unaligned_stream ... ok
test ipc::tests::require_alignment_accepts_8_mod_64_while_crate_rejects_it ... ok
test scm_rights_shm::tests::producer_kept_fd_cannot_mutate_sealed_memfd ... ok
test framed_stream::tests::roundtrip_with_various_unaligned_metadata_lengths ... ok
test scm_rights_shm::tests::shm_fd_mprotect_write_rejected ... ok
test scm_rights_shm::tests::shm_fd_rejects_writable_mmap ... ok
test scm_rights_shm::tests::roundtrip_zero_copy_alignment_and_auto_munmap ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/p2_uds_ipc.rs (target/release/deps/p2_uds_ipc-2f16358982d5893a)

running 4 tests
test producer_child_entrypoint ... ok
test test_recv_timeout_expires ... ok
=========================================================================
Prototype 2 Throughput Benchmark (1 GiB = 1,073,741,824 B Arrow data/run)
Machine: Linux 6.18.65 (x86_64), INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz, 4 logical cores [VM]
=========================================================================
--- Mode: page_probe (1 row per 4 KiB page + final row; transit = send -> decoded batch) ---
effective_sockbuf transport=framed_stream  producer(SO_SNDBUF=8388608, SO_RCVBUF=8388608) consumer(SO_SNDBUF=8388608, SO_RCVBUF=8388608)
mode=page_probe transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.253s producer_elapsed=0.253s throughput=  4238.4 MB/s (  4042.0 MiB/s) | recv p50=  10.89us p99=   50.77us | transit p50=   25.77us p99=   169.78us | send p50=  13.50us p99=   34.09us
effective_sockbuf transport=scm_rights_shm producer(SO_SNDBUF=65536, SO_RCVBUF=65536) consumer(SO_SNDBUF=65536, SO_RCVBUF=65536)
mode=page_probe transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.493s producer_elapsed=0.493s throughput=  2177.7 MB/s (  2076.8 MiB/s) | recv p50=  12.17us p99=   63.79us | transit p50=   51.16us p99=  1882.45us | send p50=  26.86us p99=   74.05us
mode=page_probe transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.256s producer_elapsed=0.256s throughput=  4192.1 MB/s (  3997.9 MiB/s) | recv p50= 246.54us p99=  441.12us | transit p50=  276.28us p99=   505.41us | send p50= 247.95us p99=  417.08us
mode=page_probe transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.328s producer_elapsed=0.327s throughput=  3277.5 MB/s (  3125.7 MiB/s) | recv p50= 193.56us p99=  436.67us | transit p50=  321.59us p99=  2429.80us | send p50= 299.48us p99=  521.00us
--- Mode: full_read (wrapping sum over every value; transit = send -> post-read) ---
mode=full_read  transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.280s producer_elapsed=0.280s throughput=  3835.2 MB/s (  3657.6 MiB/s) | recv p50=  10.84us p99=   66.52us | transit p50=   31.47us p99=   342.71us | send p50=  14.96us p99=   50.82us
mode=full_read  transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.436s producer_elapsed=0.435s throughput=  2461.8 MB/s (  2347.7 MiB/s) | recv p50=   8.97us p99=   42.50us | transit p50= 1249.93us p99=  2705.95us | send p50=  22.23us p99=   82.96us
mode=full_read  transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=1.152s producer_elapsed=1.152s throughput=   931.7 MB/s (   888.6 MiB/s) | recv p50= 274.50us p99= 3903.59us | transit p50=  355.78us p99=  3906.05us | send p50= 303.13us p99= 3831.58us
mode=full_read  transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.309s producer_elapsed=0.309s throughput=  3474.6 MB/s (  3313.7 MiB/s) | recv p50= 102.81us p99=  297.24us | transit p50=  429.26us p99=   677.15us | send p50= 289.81us p99=  477.48us
test test_throughput_benchmark ... ok
[sigkill_isolation] transport=framed_stream PASS | child2_pid=66668 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=4160) discarded=(frames=1, bytes=4160) surviving_at_kill={#1:2, #3:1, #4:1} post_kill_sends={#1:58, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=framed_stream PASS | rounds=20 kills_with_partial_frame=1/20 truncated_bytes=(min=365440 max=365440) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=209 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
[sigkill_isolation] transport=scm_rights_shm PASS | child2_pid=66837 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=2064) discarded=(frames=1, bytes=2064) surviving_at_kill={#1:1, #3:1, #4:0} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=scm_rights_shm PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:7, #3:6, #4:7} total_victim_batches_verified=755 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
test test_sigkill_producer_isolation ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.85s

   Doc-tests p2_uds_ipc

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### Run 4

```text
$ cargo test --release -- --nocapture
    Finished `release` profile [optimized] target(s) in 0.02s
     Running unittests src/lib.rs (target/release/deps/p2_uds_ipc-5587f16206aa36fe)

running 7 tests
test ipc::tests::require_alignment_rejects_unaligned_stream ... ok
test ipc::tests::require_alignment_accepts_8_mod_64_while_crate_rejects_it ... ok
test scm_rights_shm::tests::producer_kept_fd_cannot_mutate_sealed_memfd ... ok
test framed_stream::tests::roundtrip_with_various_unaligned_metadata_lengths ... ok
test scm_rights_shm::tests::shm_fd_mprotect_write_rejected ... ok
test scm_rights_shm::tests::shm_fd_rejects_writable_mmap ... ok
test scm_rights_shm::tests::roundtrip_zero_copy_alignment_and_auto_munmap ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/p2_uds_ipc.rs (target/release/deps/p2_uds_ipc-2f16358982d5893a)

running 4 tests
test producer_child_entrypoint ... ok
test test_recv_timeout_expires ... ok
=========================================================================
Prototype 2 Throughput Benchmark (1 GiB = 1,073,741,824 B Arrow data/run)
Machine: Linux 6.18.65 (x86_64), INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz, 4 logical cores [VM]
=========================================================================
--- Mode: page_probe (1 row per 4 KiB page + final row; transit = send -> decoded batch) ---
effective_sockbuf transport=framed_stream  producer(SO_SNDBUF=8388608, SO_RCVBUF=8388608) consumer(SO_SNDBUF=8388608, SO_RCVBUF=8388608)
mode=page_probe transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.277s producer_elapsed=0.276s throughput=  3882.8 MB/s (  3703.0 MiB/s) | recv p50=  11.98us p99=   61.38us | transit p50=   29.50us p99=   234.01us | send p50=  14.26us p99=   39.83us
effective_sockbuf transport=scm_rights_shm producer(SO_SNDBUF=65536, SO_RCVBUF=65536) consumer(SO_SNDBUF=65536, SO_RCVBUF=65536)
mode=page_probe transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.430s producer_elapsed=0.429s throughput=  2495.3 MB/s (  2379.7 MiB/s) | recv p50=  11.19us p99=   44.69us | transit p50=  727.51us p99=  2149.72us | send p50=  22.04us p99=  111.45us
mode=page_probe transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.272s producer_elapsed=0.272s throughput=  3940.9 MB/s (  3758.4 MiB/s) | recv p50= 261.36us p99=  405.06us | transit p50=  287.07us p99=   441.26us | send p50= 263.68us p99=  399.70us
mode=page_probe transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.353s producer_elapsed=0.352s throughput=  3044.0 MB/s (  2903.0 MiB/s) | recv p50= 220.82us p99=  431.73us | transit p50=  352.51us p99=   595.18us | send p50= 329.35us p99=  550.06us
--- Mode: full_read (wrapping sum over every value; transit = send -> post-read) ---
mode=full_read  transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.237s producer_elapsed=0.237s throughput=  4524.5 MB/s (  4314.9 MiB/s) | recv p50=  10.02us p99=   66.05us | transit p50=   54.63us p99=  1958.33us | send p50=  12.33us p99=   35.99us
mode=full_read  transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.493s producer_elapsed=0.491s throughput=  2179.4 MB/s (  2078.4 MiB/s) | recv p50=   9.87us p99=   45.23us | transit p50= 1300.75us p99=  3032.67us | send p50=  24.07us p99=  103.14us
mode=full_read  transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.234s producer_elapsed=0.234s throughput=  4589.6 MB/s (  4377.0 MiB/s) | recv p50= 190.26us p99=  337.03us | transit p50=  264.73us p99=   426.26us | send p50= 213.19us p99=  354.46us
mode=full_read  transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.640s producer_elapsed=0.640s throughput=  1677.4 MB/s (  1599.7 MiB/s) | recv p50= 101.56us p99= 4043.44us | transit p50=  483.92us p99=  4438.05us | send p50= 310.62us p99= 4232.11us
test test_throughput_benchmark ... ok
[sigkill_isolation] transport=framed_stream PASS | child2_pid=67044 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=4160) discarded=(frames=1, bytes=4160) surviving_at_kill={#1:2, #3:1, #4:1} post_kill_sends={#1:58, #3:59, #4:58} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=framed_stream PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=209 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
[sigkill_isolation] transport=scm_rights_shm PASS | child2_pid=67214 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=2064) discarded=(frames=1, bytes=2064) surviving_at_kill={#1:1, #3:1, #4:0} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=scm_rights_shm PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:7, #3:7, #4:7} total_victim_batches_verified=783 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
test test_sigkill_producer_isolation ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.44s

   Doc-tests p2_uds_ipc

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

#### Run 5

```text
$ cargo test --release -- --nocapture
    Finished `release` profile [optimized] target(s) in 0.02s
     Running unittests src/lib.rs (target/release/deps/p2_uds_ipc-5587f16206aa36fe)

running 7 tests
test ipc::tests::require_alignment_rejects_unaligned_stream ... ok
test ipc::tests::require_alignment_accepts_8_mod_64_while_crate_rejects_it ... ok
test scm_rights_shm::tests::producer_kept_fd_cannot_mutate_sealed_memfd ... ok
test framed_stream::tests::roundtrip_with_various_unaligned_metadata_lengths ... ok
test scm_rights_shm::tests::shm_fd_mprotect_write_rejected ... ok
test scm_rights_shm::tests::shm_fd_rejects_writable_mmap ... ok
test scm_rights_shm::tests::roundtrip_zero_copy_alignment_and_auto_munmap ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/p2_uds_ipc.rs (target/release/deps/p2_uds_ipc-2f16358982d5893a)

running 4 tests
test producer_child_entrypoint ... ok
test test_recv_timeout_expires ... ok
=========================================================================
Prototype 2 Throughput Benchmark (1 GiB = 1,073,741,824 B Arrow data/run)
Machine: Linux 6.18.65 (x86_64), INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz, 4 logical cores [VM]
=========================================================================
--- Mode: page_probe (1 row per 4 KiB page + final row; transit = send -> decoded batch) ---
effective_sockbuf transport=framed_stream  producer(SO_SNDBUF=8388608, SO_RCVBUF=8388608) consumer(SO_SNDBUF=8388608, SO_RCVBUF=8388608)
mode=page_probe transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.292s producer_elapsed=0.292s throughput=  3672.7 MB/s (  3502.6 MiB/s) | recv p50=  12.20us p99=   58.84us | transit p50=   27.96us p99=   125.21us | send p50=  14.94us p99=   41.96us
effective_sockbuf transport=scm_rights_shm producer(SO_SNDBUF=65536, SO_RCVBUF=65536) consumer(SO_SNDBUF=65536, SO_RCVBUF=65536)
mode=page_probe transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.433s producer_elapsed=0.432s throughput=  2482.0 MB/s (  2367.0 MiB/s) | recv p50=  11.58us p99=   50.44us | transit p50=   63.90us p99=   424.88us | send p50=  23.57us p99=   72.49us
mode=page_probe transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.252s producer_elapsed=0.252s throughput=  4260.6 MB/s (  4063.2 MiB/s) | recv p50= 240.68us p99=  583.83us | transit p50=  270.75us p99=  3209.97us | send p50= 241.62us p99=  406.01us
mode=page_probe transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.367s producer_elapsed=0.367s throughput=  2926.2 MB/s (  2790.6 MiB/s) | recv p50= 232.07us p99=  508.71us | transit p50=  371.66us p99=   788.15us | send p50= 340.00us p99=  558.11us
--- Mode: full_read (wrapping sum over every value; transit = send -> post-read) ---
mode=full_read  transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.249s producer_elapsed=0.249s throughput=  4311.0 MB/s (  4111.3 MiB/s) | recv p50=  10.48us p99=   57.31us | transit p50=   56.81us p99=   638.27us | send p50=  13.28us p99=   45.00us
mode=full_read  transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 parent_elapsed=0.684s producer_elapsed=0.684s throughput=  1569.2 MB/s (  1496.5 MiB/s) | recv p50=  10.60us p99=  290.11us | transit p50= 1050.28us p99=  2746.60us | send p50=  24.56us p99=  309.27us
mode=full_read  transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.296s producer_elapsed=0.296s throughput=  3626.1 MB/s (  3458.1 MiB/s) | recv p50= 256.11us p99=  501.67us | transit p50=  335.58us p99=   641.83us | send p50= 283.26us p99=  519.14us
mode=full_read  transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 parent_elapsed=0.346s producer_elapsed=0.345s throughput=  3107.4 MB/s (  2963.5 MiB/s) | recv p50= 115.16us p99=  492.18us | transit p50=  482.61us p99=   817.98us | send p50= 317.11us p99=  613.30us
test test_throughput_benchmark ... ok
[sigkill_isolation] transport=framed_stream PASS | child2_pid=67421 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=4160) discarded=(frames=1, bytes=4160) surviving_at_kill={#1:2, #3:1, #4:1} post_kill_sends={#1:58, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=framed_stream PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=210 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
[sigkill_isolation] transport=scm_rights_shm PASS | child2_pid=67590 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=2064) discarded=(frames=1, bytes=2064) surviving_at_kill={#1:1, #3:1, #4:0} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=scm_rights_shm PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=771 shm_names_unlinked=n/a (memfd) open_fds=(4->4)
test test_sigkill_producer_isolation ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.25s

   Doc-tests p2_uds_ipc

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Linux Unpaced `SIGKILL` Diagnostic (R16, Commit `460bfdf`, builder-measured, remote Linux VM)

Commit `460bfdf` changes **only** a `#[cfg(target_os = "linux")]` diagnostic inside `run_sigkill_unpaced_rounds` (`tests/p2_uds_ipc.rs`): immediately before `kill_process(pid, Signal::KILL)` it reads the victim's producer thread `/proc/<pid>/task/<tid>/syscall` and `/proc/<pid>/task/<tid>/stat`, tallies `sendmsg`/`sendto`/`write`, `running`, `other`, and `stat` states across the 20 rounds, and counts complete victim frames delivered after the kill. It changes **no assertions, nothing in the benchmark, and nothing compiled on macOS** (`cargo check --tests --target aarch64-apple-darwin` passed with 0 errors and 0 warnings at `460bfdf`).

- **Consumer 3 ms sleep in `run_sigkill_unpaced_rounds` (previously undisclosed):** After decoding each victim #2 batch prior to `SIGKILL`, the parent consumer calls `std::thread::sleep(Duration::from_millis(3))` (`tests/p2_uds_ipc.rs:1467-1469`, `:1278-1280` at `33621cc`). This was added to simulate ~3 ms of consumer sink work per 1.32 MiB batch so that the unpaced victim naturally fills the kernel UDS socket buffer and enters blocking back-pressure inside `sendmsg` rather than racing an empty zero-work sink.
- **Note on `/proc` thread selection (Measured):** Because `libtest` executes `producer_child_entrypoint` on a dedicated test worker thread (`comm = producer_child_`) while the process's main thread (`TID == PID`) sleeps in `futex` (`syscall 202`), reading `/proc/<pid>/syscall` alone saw `20/20` kills in `futex(202)`. Commit `460bfdf` resolves the producer thread under `/proc/<pid>/task/<tid>/{syscall,stat}` (preferring `comm` starting with `producer_child`).

#### 100-Kill Summary Across 5 Runs at `460bfdf` (builder-measured, remote Linux VM)

| Transport | Unpaced kills | Inside send syscall (`sendmsg`/`sendto`/`write`) | `running` (`/proc/.../syscall`) | `other` | `/proc/.../stat` | Kills with partial frame | Complete victim frames after kill |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `framed_stream` | 100 (5 × 20) | **100/100** (`sendmsg=100`, `sendto=0`, `write=0`) | 0/100 | 0/100 | `{S:100}` | 0/100 *(1/100 at `365,440 B` at `33621cc`)* | **453** (`90–91` per 20-round run; `3–7`/round) |
| `scm_rights_shm` | 100 (5 × 20) | **0/100** (`sendmsg=0`, `sendto=0`, `write=0`) | **100/100** | 0/100 | `{R:100}` | 0/100 | **3,197** (`627–647` per 20-round run; `27–39`/round) |

#### Why Linux Shows Almost No Partial Frames vs. macOS

- **Measured (`460bfdf`, remote Linux VM):** On `framed_stream`, **100/100** unpaced kills found child #2's producer thread sleeping (`stat=S`) inside `sendmsg` (`syscall 46`), yet **0/100** kills at `460bfdf` (and **1/100** at `365,440` B at `33621cc`) left a partial frame, while **3–7 complete victim frames** (`453` across 100 rounds, after `119` pre-kill frames per 20-round run) arrived after `SIGKILL`.
- **Measured (reproducible standalone Linux `6.18.65` `AF_UNIX`/`SOCK_STREAM` probe, quoted verbatim below):** With `SO_SNDBUF = 8,388,608` (4 MiB requested, doubled by Linux) and `F = 1,319,624`-byte frames (`sendmsg`), the sender fills `8,283,184` bytes (`6` complete frames + `365,440` partial bytes of frame 6) and blocks in `sendmsg` (`syscall 46`, `/proc/<pid>/wchan = sock_alloc_send_pskb`). After the receiver drains `1`, `2`, `3`, or `4` frames (dropping `FIONREAD` to `6,963,560 .. 3,004,688`, still holding the `365,440`-byte partial tail), the sender stays asleep in `sock_alloc_send_pskb` and does not wake until `5` frames are drained. Sending `SIGKILL` in that `1..4`-reads window causes `FIONREAD` to jump immediately upward by `954,184` bytes — e.g., from `6,963,560` (`5f + 365,440p`) before `SIGKILL` to `7,917,744` (`6f + 0p`) after `SIGKILL` — completing frame 6 in-kernel without `sendmsg` returning to userspace. Only when `SIGKILL` arrives immediately after a saturation refill (`reads=0` or `reads=5`, with `FIONREAD = 8,283,184` before kill) does `365,440` partial bytes remain.

```text
$ python3 -c '
import array, fcntl, os, signal, socket, termios, time
F = 1319624
def fionread(s):
    buf = array.array("i", [0])
    fcntl.ioctl(s, termios.FIONREAD, buf)
    return buf[0]
for reads in (0, 1, 2, 3, 4, 5):
    s1, s2 = socket.socketpair(socket.AF_UNIX, socket.SOCK_STREAM)
    for s in (s1, s2):
        s.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, 4*1024*1024)
        s.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4*1024*1024)
    pid = os.fork()
    if pid == 0:
        s2.close()
        frame = b"x" * F
        for _ in range(30):
            s1.sendmsg([frame])
        os._exit(0)
    s1.close()
    time.sleep(0.02)
    for _ in range(reads):
        rem = F
        while rem > 0:
            rem -= len(s2.recv(rem))
        time.sleep(0.003)
    time.sleep(0.005)
    before = fionread(s2)
    sc = open(f"/proc/{pid}/syscall").read().split()[0]
    wchan = open(f"/proc/{pid}/wchan").read().strip()
    os.kill(pid, signal.SIGKILL)
    os.waitpid(pid, 0)
    after = fionread(s2)
    print(f"reads={reads}: sc={sc} wchan={wchan} fionread_before={before} ({before//F}f+{before%F}p) -> fionread_after_kill={after} ({after//F}f+{after%F}p)")
    s2.close()
'
reads=0: sc=46 wchan=sock_alloc_send_pskb fionread_before=8283184 (6f+365440p) -> fionread_after_kill=8283184 (6f+365440p)
reads=1: sc=46 wchan=sock_alloc_send_pskb fionread_before=6963560 (5f+365440p) -> fionread_after_kill=7917744 (6f+0p)
reads=2: sc=46 wchan=sock_alloc_send_pskb fionread_before=5643936 (4f+365440p) -> fionread_after_kill=6598120 (5f+0p)
reads=3: sc=46 wchan=sock_alloc_send_pskb fionread_before=4324312 (3f+365440p) -> fionread_after_kill=5278496 (4f+0p)
reads=4: sc=46 wchan=sock_alloc_send_pskb fionread_before=3004688 (2f+365440p) -> fionread_after_kill=3958872 (3f+0p)
reads=5: sc=46 wchan=sock_alloc_send_pskb fionread_before=8283184 (6f+365440p) -> fionread_after_kill=8283184 (6f+365440p)
```

- **Inferred (Linux kernel mechanism, not kernel-source-verified for this build):** Linux `AF_UNIX` `unix_write_space` wake-up hysteresis does not wake a sender sleeping in `sock_wait_for_wmem` until `sk_wmem_alloc < sk_sndbuf / 2`, so draining `1..4` frames frees `>= 1` full frame of buffer headroom below `sk_sndbuf` (`8,388,608` B) while leaving the sender asleep mid-frame. When `SIGKILL` wakes `sock_wait_for_wmem` inside `sock_alloc_send_pskb`, the wakeup loop re-checks `sk_wmem_alloc < sk_sndbuf` before `signal_pending(current)`, so `unix_stream_sendmsg` copies the remaining `954,184` bytes of the in-progress frame into the peer's receive queue and only terminates the task on syscall exit — leaving `0` partial bytes and `3..6` kernel-queued frames (plus up to `1` already popped into `Consumer::ready`, matching the measured `min=3, max=7` complete post-kill frames). In `run_sigkill_unpaced_rounds`, the consumer reads `4..6` victim frames (plus typically `1` more during `jitter_us`, `119` across 20 rounds) separated by 3 ms sleeps, so `SIGKILL` almost always lands in that drained-but-unwoken window and only rarely lands immediately after a saturation refill (`1/100` at `33621cc`, `0/100` at `460bfdf`), which produces the exact `365,440`-byte truncation.
- **Inferred (contrast with manager's macOS result of `97/100` partial frames at `235,432` B):** `4,194,304 - 3 * 1,319,624 = 235,432` bytes exactly matches a `4 MiB` macOS `SO_SNDBUF` holding `3` complete frames plus `235,432` bytes of the 4th. Why macOS preserves that `235,432`-byte partial frame on `97/100` kills — whether XNU wakes the blocked writer after every drained frame (re-filling to `3f + 235,432p` during the 3 ms consumer sleep) and/or checks pending `SIGKILL` before copying further bytes — is **inferred** (not probed on macOS by this builder).
- **Measured + Inferred (`scm_rights_shm` on Linux):** **Measured** at `460bfdf`: `0/100` kills were observed inside a blocked send syscall, `100/100` were `running` (`stat={R:100}`), `0/100` left a partial frame, and `27–39` complete victim frames (`3,197` across 100 rounds) arrived after `SIGKILL`. **Measured from code and counts:** `run_sigkill_unpaced_victim` pre-builds `32` batches (`tests/p2_uds_ipc.rs:334`) and each `scm_rights_shm` frame puts only `36` bytes + `1` fd on the `65,536`-byte control socket, so during the consumer's pre-kill 3 ms sleeps the victim queues `27–39` complete 1.32 MiB `memfd` batches (`~35–51 MiB`) without blocking on the control socket. **Inferred:** at `SIGKILL`, the victim is executing on CPU past the 32 pre-built batches (building fresh arrays, encoding Arrow IPC, calling non-blocked `write(2)` into a `memfd`, sealing, or sending an atomic 36-byte `sendmsg`); on Linux, `/proc/.../syscall` reports `"running"` for any task currently executing on a CPU (whether in user space or non-blocked kernel code), so `/proc` cannot separate user-space work from an unblocked `memfd` `write(2)`.

#### Verbatim `[sigkill_isolation]` and `[sigkill_unpaced]` Lines (5 Runs, Commit `460bfdf`, builder-measured, remote Linux VM)

Only the `[sigkill_isolation]` and `[sigkill_unpaced]` lines from five consecutive runs of `cargo test --release -- --nocapture` at commit `460bfdf` (commit `460bfdf` changes only the Linux-only diagnostic above; the five full benchmark runs at `33621cc` remain verbatim above):

```text
=== Run 1 (commit 460bfdf) ===
[sigkill_isolation] transport=framed_stream PASS | child2_pid=86766 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=4160) discarded=(frames=1, bytes=4160) surviving_at_kill={#1:2, #3:1, #4:1} post_kill_sends={#1:58, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=framed_stream PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:7, #3:7, #4:7} total_victim_batches_verified=209 shm_names_unlinked=n/a (memfd) open_fds=(4->4) proc_at_kill=(send_syscall=20[sendmsg=20,sendto=0,write=0] running=0 other=0 stat={S:20}) victim_frames_after_kill=90(min=3,max=7)
[sigkill_isolation] transport=scm_rights_shm PASS | child2_pid=86935 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=2064) discarded=(frames=1, bytes=2064) surviving_at_kill={#1:1, #3:1, #4:1} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=scm_rights_shm PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:7, #3:6, #4:7} total_victim_batches_verified=766 shm_names_unlinked=n/a (memfd) open_fds=(4->4) proc_at_kill=(send_syscall=0[sendmsg=0,sendto=0,write=0] running=20 other=0 stat={R:20}) victim_frames_after_kill=647(min=28,max=39)

=== Run 2 (commit 460bfdf) ===
[sigkill_isolation] transport=framed_stream PASS | child2_pid=87127 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=4160) discarded=(frames=1, bytes=4160) surviving_at_kill={#1:2, #3:1, #4:1} post_kill_sends={#1:58, #3:59, #4:58} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=framed_stream PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=209 shm_names_unlinked=n/a (memfd) open_fds=(4->4) proc_at_kill=(send_syscall=20[sendmsg=20,sendto=0,write=0] running=0 other=0 stat={S:20}) victim_frames_after_kill=90(min=3,max=7)
[sigkill_isolation] transport=scm_rights_shm PASS | child2_pid=87313 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=2064) discarded=(frames=1, bytes=2064) surviving_at_kill={#1:1, #3:0, #4:0} post_kill_sends={#1:59, #3:59, #4:60} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=scm_rights_shm PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:7, #3:7, #4:7} total_victim_batches_verified=758 shm_names_unlinked=n/a (memfd) open_fds=(4->4) proc_at_kill=(send_syscall=0[sendmsg=0,sendto=0,write=0] running=20 other=0 stat={R:20}) victim_frames_after_kill=639(min=28,max=37)

=== Run 3 (commit 460bfdf) ===
[sigkill_isolation] transport=framed_stream PASS | child2_pid=87527 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=4160) discarded=(frames=1, bytes=4160) surviving_at_kill={#1:2, #3:1, #4:1} post_kill_sends={#1:58, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=framed_stream PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=210 shm_names_unlinked=n/a (memfd) open_fds=(4->4) proc_at_kill=(send_syscall=20[sendmsg=20,sendto=0,write=0] running=0 other=0 stat={S:20}) victim_frames_after_kill=91(min=3,max=7)
[sigkill_isolation] transport=scm_rights_shm PASS | child2_pid=87702 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=2064) discarded=(frames=1, bytes=2064) surviving_at_kill={#1:1, #3:1, #4:0} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=scm_rights_shm PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:7, #3:7, #4:7} total_victim_batches_verified=746 shm_names_unlinked=n/a (memfd) open_fds=(4->4) proc_at_kill=(send_syscall=0[sendmsg=0,sendto=0,write=0] running=20 other=0 stat={R:20}) victim_frames_after_kill=627(min=27,max=38)

=== Run 4 (commit 460bfdf) ===
[sigkill_isolation] transport=framed_stream PASS | child2_pid=87942 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=4160) discarded=(frames=1, bytes=4160) surviving_at_kill={#1:2, #3:1, #4:1} post_kill_sends={#1:58, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=framed_stream PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=210 shm_names_unlinked=n/a (memfd) open_fds=(4->4) proc_at_kill=(send_syscall=20[sendmsg=20,sendto=0,write=0] running=0 other=0 stat={S:20}) victim_frames_after_kill=91(min=3,max=7)
[sigkill_isolation] transport=scm_rights_shm PASS | child2_pid=88111 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=2064) discarded=(frames=1, bytes=2064) surviving_at_kill={#1:1, #3:1, #4:0} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=scm_rights_shm PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:7, #3:7, #4:7} total_victim_batches_verified=758 shm_names_unlinked=n/a (memfd) open_fds=(4->4) proc_at_kill=(send_syscall=0[sendmsg=0,sendto=0,write=0] running=20 other=0 stat={R:20}) victim_frames_after_kill=639(min=28,max=38)

=== Run 5 (commit 460bfdf) ===
[sigkill_isolation] transport=framed_stream PASS | child2_pid=88309 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=4160) discarded=(frames=1, bytes=4160) surviving_at_kill={#1:1, #3:1, #4:1} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=framed_stream PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:8, #3:7, #4:7} total_victim_batches_verified=210 shm_names_unlinked=n/a (memfd) open_fds=(4->4) proc_at_kill=(send_syscall=20[sendmsg=20,sendto=0,write=0] running=0 other=0 stat={S:20}) victim_frames_after_kill=91(min=3,max=7)
[sigkill_isolation] transport=scm_rights_shm PASS | child2_pid=88478 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=2064) discarded=(frames=1, bytes=2064) surviving_at_kill={#1:1, #3:1, #4:0} post_kill_sends={#1:59, #3:59, #4:59} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5 open_fds=(4->4)
[sigkill_unpaced] transport=scm_rights_shm PASS | rounds=20 kills_with_partial_frame=0/20 truncated_bytes=(none) min_post_kill_sends={#1:7, #3:7, #4:7} total_victim_batches_verified=764 shm_names_unlinked=n/a (memfd) open_fds=(4->4) proc_at_kill=(send_syscall=0[sendmsg=0,sendto=0,write=0] running=20 other=0 stat={R:20}) victim_frames_after_kill=645(min=27,max=39)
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
   - **Important API finding (R15):** `StreamDecoder::new().with_require_alignment(true)` rejects a 1-byte shift (`require_alignment_rejects_unaligned_stream`) but accepts an `8 mod 64` shift on `Int64`/`Float64` (`require_alignment_accepts_8_mod_64_while_crate_rejects_it`, inferring native element alignment rather than 64 bytes). The 64-byte alignment invariant is enforced by this crate's own `base_ptr % 64` guard in `decode_single_batch_aligned` and per-buffer check in `verify_batch_buffers`.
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
- **Bare-metal Linux latency stability**: This remote Linux host is a 4-vCPU KVM VM. *Inference (unmeasured here)*: the multi-millisecond p99 spikes (`3.2 – 4.5 ms`) and single-run throughput dips observed on both transports likely reflect hypervisor vCPU preemption rather than deterministic protocol bottlenecks and should be re-checked on bare metal if tail latency is decision-critical.
- **Multi-MiB batches (>1 MiB) and pooled shared memory**: Out of scope for this prototype, which tested per-batch anonymous shm at 64 KiB and 1 MiB only.
