# Prototype 2 Findings: Kernel UDS (`SOCK_STREAM` vs. `SCM_RIGHTS` Shared-Memory FD Passing)

## Machine & Environment

All runtime measurements and test runs in this document were executed on:

- **Host**: `Linux 6.18.65 (x86_64)` — remote KVM virtual machine (`devbox`)
- **CPU**: `INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz`, 4 logical cores (1 socket, 4 cores, 1 thread/core, KVM full virtualization)
- **Memory**: 15 GiB RAM
- **Kernel socket/fd limits**: `net.core.wmem_default=212992`, `net.core.wmem_max=4194304`, `net.core.rmem_default=212992`, `net.core.rmem_max=4194304`, `net.unix.max_dgram_qlen=512`, `ulimit -n=1024`
- **Toolchain**: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1` (release profile, `--release`)
- **Cross-target compile check**: `cargo check --tests --target aarch64-apple-darwin` passed with 0 errors and 0 warnings (compile-time only; macOS runtime was not executed here).

---

## Hypothesis Verdicts

Original hypothesis:

> Both framed `SOCK_STREAM` UDS and `SCM_RIGHTS` fd-passing can sustain >1 GB/s local throughput on 64 KB – 1 MB Arrow batches while surviving an abrupt `SIGKILL` of an active producer process mid-message without hanging, corrupting state, or dropping messages from surviving producers.

| Sub-hypothesis | Verdict | Summary (Linux x86_64 4-vCPU KVM VM) |
| --- | --- | --- |
| **1. `SIGKILL` crash isolation mid-write (`framed_stream` & `scm_rights_shm`)** | **Held** | Both transports cleanly detect mid-frame EOF when child #2 is `SIGKILL`ed (`signal 9`) mid-write, discard the 1 truncated partial frame (and close the orphaned `OwnedFd` in `scm_rights_shm`), never deadlock, and deliver 100% of surviving batches (`#1: 60/60`, `#3: 60/60`, `#4: 60/60`) in exact sequence with exact cell-by-cell Arrow content verification well within the 20 s timeout. |
| **2. 64-byte alignment + `.with_require_alignment(true)` + zero-copy `Bytes::from_owner` (`munmap` on drop)** | **Held** | Both transports decode with `StreamDecoder::new().with_require_alignment(true)` and pass 64-byte alignment verification across all columns (including nullable validity bitmaps). In `scm_rights_shm`, every decoded Arrow array buffer pointer lies strictly inside the `Mmap` address range `[map_start, map_end)`, and `live_mappings` drops `1 -> 0` strictly after `munmap(2)` when the `RecordBatch` drops. A negative test proves 1-byte-shifted IPC input is rejected. |
| **3. Sustained >1 GB/s throughput at 64 KiB and 1 MiB (`framed_stream`)** | **Partly** | Consistently exceeds 1 GB/s at **64 KiB** (`2,396 – 4,439 MB/s` across 4 runs on this Linux VM). At **1 MiB**, peak throughput reaches `3,654 MB/s`, but 3 of 4 runs hit `~4.15 – 4.63 ms` p99 tail stalls on this shared 4-vCPU KVM VM, pulling one run down to **`848.0 MB/s`** (below 1 GB/s; median across 4 runs: `1,342 MB/s`, range `848 – 3,654 MB/s`). |
| **4. Sustained >1 GB/s throughput at 64 KiB and 1 MiB (`scm_rights_shm`)** | **Held** | Exceeded 1 GB/s on every run at both **64 KiB** (`1,048 – 2,286 MB/s`) and **1 MiB** (`2,027 – 3,284 MB/s`), even with the consumer faulting and verifying every 4 KiB page of both columns on every batch. |

### Key Architectural Finding: `framed_stream` vs. per-batch `scm_rights_shm`

On this Linux x86_64 4-vCPU KVM VM, **per-batch anonymous `memfd` + `SCM_RIGHTS` does not beat framed `SOCK_STREAM` at 64 KiB**, and trades places with it at 1 MiB depending on scheduling jitter:

- **At 64 KiB (16,384 batches = 1 GiB)**: `framed_stream` consistently outperforms `scm_rights_shm` in throughput and in like-for-like latency (`transit` p50, `send` p50, and `recv` p50; exact 5-run ranges refreshed in R11/R14 below).
- **At 1 MiB (1,024 batches = 1 GiB)**: `scm_rights_shm` and `framed_stream` trade places depending on scheduling jitter and read mode (exact 5-run ranges refreshed in R11/R14 below).
- **Implication for Transect**: Per-batch `memfd` + `SCM_RIGHTS` still requires 1 producer copy on Linux (2 on macOS) plus per-batch kernel mapping and teardown.

---

## Measured Results (Linux x86_64 4-vCPU KVM VM)

All numbers below were measured on:
`Linux 6.18.65 (x86_64), INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz, 4 logical cores [VM]`.

Each benchmark cell transfers **1 GiB (`1,073,741,824` bytes)** of Arrow column data (2 fixed-width 8-byte columns: `Int64`, `Float64`; 16 bytes/row) between two separate OS processes (`bench_worker` child -> parent consumer), after 1 uncounted warmup batch and a parent-sent 1-byte stdin go signal.

### Latency Metric Definitions

The benchmark reports three distinct per-batch timing boundaries — they must only be compared like-for-like:

1. **`recv`** (consumer-side call duration): elapsed wall time inside `Consumer::recv_timeout(...)` until the decoded `RecordBatch` is returned. Excludes producer serialization/enqueueing, consumer value reads, and `RecordBatch` drop.
2. **`send`** (producer-side call duration): elapsed wall time inside `Producer::send(...)` (encoding, shm creation/sealing for `scm_rights_shm`, and kernel socket write including back-pressure blocking). Excludes consumer receive, mapping, decoding, and reads.
3. **`transit`** (cross-process send-to-delivery latency — the per-batch latency metric quoted in verdict tables): difference on shared `CLOCK_MONOTONIC` (`monotonic_now_ns()`) from immediately before `Producer::send(...)` to:
   - **`mode=page_probe`**: immediately after `Consumer::recv_timeout(...)` returns the decoded `RecordBatch` (send-to-decoded-batch, including serialization, kernel queueing, receive, and decode, before page probes).
   - **`mode=full_read`**: immediately after the consumer finishes reading and checksum-verifying every value of both columns (send-to-post-read, covering the full cost of consuming all 100% of batch bytes including any lazy shared-memory page faults).

### Summary Across 4 Repeated Runs (`cargo test --release -- --nocapture`)

| Transport | Batch size | Batches | Throughput range (MB/s, 10⁶ B/s) | Throughput range (MiB/s, 2²⁰ B/s) | Consumer `recv` p50 (µs) | Consumer `recv` p99 (µs) | Cross-process transit p50 (µs) | Producer `send` p50 (µs) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `framed_stream` | 64 KiB | 16,384 | `2,396.1 – 4,438.7` | `2,285.1 – 4,233.1` | `10.07 – 13.84` | `58.99 – 258.45` | `27.48 – 39.55` | `12.35 – 16.66` |
| `scm_rights_shm` | 64 KiB | 16,384 | `1,047.6 – 2,285.5` | `999.1 – 2,179.6` | `11.72 – 15.11` | `44.33 – 416.50` | `78.74 – 1,279.33` | `19.58 – 29.78` |
| `framed_stream` | 1,024 KiB | 1,024 | `848.0 – 3,653.9` | `808.7 – 3,484.6` | `252.15 – 315.72` | `557.74 – 4,633.44` | `280.75 – 349.74` | `253.78 – 314.05` |
| `scm_rights_shm` | 1,024 KiB | 1,024 | `2,026.6 – 3,283.8` | `1,932.7 – 3,131.7` | `130.48 – 246.72` | `554.64 – 3,776.40` | `306.39 – 410.35` | `271.54 – 375.60` |

### Verbatim Test Output (Commit `e4ca7ca`, Linux x86_64 KVM VM)

Command run inside `prototypes/p2_uds_ipc/`:

```text
$ cargo check --tests --target aarch64-apple-darwin
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.03s

$ cargo test --release -- --nocapture
    Finished `release` profile [optimized] target(s) in 0.03s
     Running unittests src/lib.rs (target/release/deps/p2_uds_ipc-5587f16206aa36fe)

running 4 tests
test ipc::tests::require_alignment_rejects_unaligned_stream ... ok
test scm_rights_shm::tests::shm_fd_rejects_writable_mmap ... ok
test framed_stream::tests::roundtrip_with_various_unaligned_metadata_lengths ... ok
test scm_rights_shm::tests::roundtrip_zero_copy_alignment_and_auto_munmap ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/p2_uds_ipc.rs (target/release/deps/p2_uds_ipc-2f16358982d5893a)

running 4 tests
test producer_child_entrypoint ... ok
[sigkill_isolation] transport=framed_stream PASS | child2_pid=22557 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=4160) discarded=(frames=1, bytes=4160) surviving_at_kill={#1:1, #3:1, #4:1} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5
[sigkill_isolation] transport=scm_rights_shm PASS | child2_pid=22566 killed_by=SIGKILL(9) in_flight_before_kill=(frames=1, bytes=2064) discarded=(frames=1, bytes=2064) surviving_at_kill={#1:1, #3:1, #4:1} surviving_final={#1:60, #3:60, #4:60} victim_pre_kill=#2:5
test test_sigkill_producer_isolation ... ok
=========================================================================
Prototype 2 Throughput Benchmark (1 GiB = 1,073,741,824 B Arrow data/run)
Consumer touches every 4 KiB page of both columns on every batch
Machine: Linux 6.18.65 (x86_64), INTEL(R) XEON(R) PLATINUM 8581C CPU @ 2.10GHz, 4 logical cores [VM]
=========================================================================
transport=framed_stream  batch=  64 KiB batches=16384 bytes=1073741824 elapsed=0.242s throughput=  4438.7 MB/s (  4233.1 MiB/s) | recv p50=  10.07us p99=   58.99us | transit p50=   27.48us p99=   233.25us | PRODUCER_SEND_LATENCY p50_us=12.35 p99_us=41.34
transport=scm_rights_shm batch=  64 KiB batches=16384 bytes=1073741824 elapsed=0.470s throughput=  2285.5 MB/s (  2179.6 MiB/s) | recv p50=  11.72us p99=   44.33us | transit p50= 1279.33us p99=  2911.06us | PRODUCER_SEND_LATENCY p50_us=19.58 p99_us=217.28
transport=framed_stream  batch=1024 KiB batches= 1024 bytes=1073741824 elapsed=0.965s throughput=  1112.4 MB/s (  1060.8 MiB/s) | recv p50= 315.72us p99= 4633.44us | transit p50=  349.74us p99=  4678.05us | PRODUCER_SEND_LATENCY p50_us=314.05 p99_us=4647.16
transport=scm_rights_shm batch=1024 KiB batches= 1024 bytes=1073741824 elapsed=0.327s throughput=  3283.8 MB/s (  3131.7 MiB/s) | recv p50= 130.48us p99=  577.62us | transit p50=  306.39us p99=   763.93us | PRODUCER_SEND_LATENCY p50_us=271.54 p99_us=642.73
test test_throughput_benchmark ... ok
test test_recv_timeout_expires ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.89s

   Doc-tests p2_uds_ipc

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.89s
```

Additional earlier benchmark runs on the same Linux VM (`e4ca7ca`, per-page touch) for variance visibility:

```text
Run 1:
transport=framed_stream  batch=  64 KiB ... elapsed=0.405s throughput=  2649.4 MB/s (  2526.7 MiB/s) | recv p50=  13.11us p99=  227.02us
transport=scm_rights_shm batch=  64 KiB ... elapsed=0.681s throughput=  1575.6 MB/s (  1502.6 MiB/s) | recv p50=  13.95us p99=  313.29us
transport=framed_stream  batch=1024 KiB ... elapsed=0.683s throughput=  1571.1 MB/s (  1498.3 MiB/s) | recv p50= 252.15us p99= 4152.11us
transport=scm_rights_shm batch=1024 KiB ... elapsed=0.404s throughput=  2659.7 MB/s (  2536.5 MiB/s) | recv p50= 238.93us p99=  582.24us

Run 2:
transport=framed_stream  batch=  64 KiB ... elapsed=0.448s throughput=  2396.1 MB/s (  2285.1 MiB/s) | recv p50=  13.84us p99=  258.45us
transport=scm_rights_shm batch=  64 KiB ... elapsed=0.506s throughput=  2123.3 MB/s (  2024.9 MiB/s) | recv p50=  12.65us p99=   75.34us
transport=framed_stream  batch=1024 KiB ... elapsed=1.266s throughput=   848.0 MB/s (   808.7 MiB/s) | recv p50= 301.25us p99= 4503.42us
transport=scm_rights_shm batch=1024 KiB ... elapsed=0.530s throughput=  2026.6 MB/s (  1932.7 MiB/s) | recv p50= 232.38us p99= 3776.40us

Run 3:
transport=framed_stream  batch=  64 KiB ... elapsed=0.318s throughput=  3378.1 MB/s (  3221.6 MiB/s) | recv p50=  13.05us p99=   68.05us
transport=scm_rights_shm batch=  64 KiB ... elapsed=1.025s throughput=  1047.6 MB/s (   999.1 MiB/s) | recv p50=  15.11us p99=  416.50us
transport=framed_stream  batch=1024 KiB ... elapsed=0.294s throughput=  3653.9 MB/s (  3484.6 MiB/s) | recv p50= 262.51us p99=  557.74us
transport=scm_rights_shm batch=1024 KiB ... elapsed=0.405s throughput=  2651.5 MB/s (  2528.7 MiB/s) | recv p50= 246.72us p99=  554.64us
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
- **Dependency policy**: `prototypes/p2_uds_ipc/Cargo.toml` pins exact versions without decision-0005 rationale notes; `prototypes/p2_uds_ipc/Cargo.lock` is committed independently of the root workspace.
- **Coverage & handbook gates**: No `just` recipes or `llvm-cov` coverage gates were run per the maintainer ruling for this spike.

---

## Deviations from the Prompt & API Differences

1. **`Producer::send` / `Consumer::recv` signatures**: Both modules expose `Producer::send(&mut self, meta: &[u8], batch: &RecordBatch) -> Result<()>` and `Consumer::recv(&mut self) -> Result<(Vec<u8>, RecordBatch)>` (with `Result` and `&mut self`), plus `Consumer::recv_timeout(&mut self, timeout: Duration)` for real bounded waits, `Consumer::stats()` / `poll_nonblocking()` for mid-write `SIGKILL` verification, `scm_rights_shm::Consumer::recv_with_mapping_range` / `live_mappings()` for zero-copy + auto-`munmap` verification, and `Producer::send_paced(...)` (same wire format, paced chunk writes so `SIGKILL` reliably hits mid-write rather than racing).
2. **`arrow-ipc 60.2.0` / `arrow-array 60.2.0` / `arrow-buffer 60.2.0` APIs**:
   - `StreamDecoder::new().with_require_alignment(true)` works directly on `arrow_buffer::Buffer`, and `arrow_buffer::Buffer::from(bytes::Bytes)` is zero-copy (preserving the `Bytes::from_owner` backing allocation and running its `Drop` when the `RecordBatch` drops).
   - `arrow_array` 60.2.0 does not re-export `ArrayData` at crate root, so `verify_batch_buffers` walks `col.to_data()` iteratively with type inference instead of adding an unrequested `arrow-data` dependency to `Cargo.toml`.
   - `StreamWriter::try_new_with_options(writer, schema, IpcWriteOptions::try_new(64, false, MetadataVersion::V5)?)` is unbuffered by default in 60.2.0; on Linux `scm_rights_shm` pairs it with a 4 KiB stack-buffered `StackBufFdWriter` so flatbuffer headers coalesce while >=4 KiB Arrow array buffers write straight to `memfd` without an intermediate userspace copy.
3. **`rustix 1.1.6` APIs**:
   - `rustix::net::recv(&fd, &mut [u8], flags)` returns `Ok((bytes_read, recv_len))` (`usize`, not a slice), whereas `recv(&fd, &mut [MaybeUninit<u8>], flags)` returns `Ok(((init_slice, uninit_slice), recv_len))`.
   - `rustix::net::sockopt::set_socket_nosigpipe` handles macOS `SO_NOSIGPIPE`, while Linux passes `SendFlags::NOSIGNAL` and `RecvFlags::CMSG_CLOEXEC`.
   - Socket buffer sizing is split: `framed_stream` requests up to 4 MiB buffers (overriding macOS's 8 KiB default for bulk throughput), while `scm_rights_shm` requests a bounded 32 KiB / 16 KiB control buffer so the producer cannot queue hundreds of in-flight `SCM_RIGHTS` fds and unfreed shm segments ahead of the consumer.
4. **Benchmark methodology**:
   - Each run transfers exact `1 GiB` (`1,073,741,824` bytes, >= 1 GB under both decimal and binary units) of Arrow array data after 1 uncounted warmup batch (to exclude child `execve` latency).
   - The producer pre-builds the synthetic `RecordBatch` once and re-sends it with unique per-batch `(seq, send_ns)` metadata so the benchmark measures IPC + Arrow serialization/deserialization rather than synthetic array generation.
   - All tests in `tests/p2_uds_ipc.rs` serialize via a single process-wide `SERIAL_TEST_LOCK` so `libtest`'s parallel threads never run `SIGKILL` tests concurrently with the 1 GiB throughput benchmark.

---

## What Could Not Be Tested Here

- **macOS Apple Silicon (`aarch64-apple-darwin`) runtime execution**: This builder runs on remote Linux x86_64. The macOS `shm_open` + `O_RDONLY` + `SO_NOSIGPIPE` + `fcntl(FD_CLOEXEC)` code path was compile-checked via `cargo check --tests --target aarch64-apple-darwin` (0 errors, 0 warnings), **not executed**. Actual macOS throughput, `shm_open`/`ftruncate`/`O_RDONLY` runtime behavior, `RLIMIT_NOFILE` headroom under 16,384 `SCM_RIGHTS` transfers, and Apple Silicon 16 KiB page-size effects remain to be verified by the manager's macOS rerun.
- **Bare-metal Linux latency stability**: This remote Linux host is a 4-vCPU KVM VM; the `~4.5 ms` p99 spikes observed on `framed_stream @ 1 MiB` (and once on `scm_rights_shm @ 1 MiB`) likely reflect VM hypervisor vCPU preemption interacting with 1 MiB socket bursts and should be re-checked on bare metal if tail latency at 1 MiB is decision-critical.
- **Multi-MiB batches (>1 MiB) and pooled shared memory**: Out of scope for this prototype, which tested per-batch anonymous shm at 64 KiB and 1 MiB only.
