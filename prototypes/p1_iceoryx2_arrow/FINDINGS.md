# Prototype 1 Findings: Zero-Copy Arrow + Metadata over `iceoryx2`

## Measurement Environment

Every measurement and test output below was recorded on:

- **Host / virtualization:** Remote Linux container/VM (KVM full virtualization)
- **OS:** Ubuntu 24.04.5 LTS (`Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64`)
- **CPU:** Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz — 1 socket, 4 cores, 1 thread/core (4 vCPUs)
- **Rust toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Locked direct crates (`Cargo.lock`):**
  - `iceoryx2 = 0.10.1`
  - `arrow-array = 60.2.0`
  - `arrow-buffer = 60.2.0`
  - `arrow-ipc = 60.2.0`
  - `arrow-schema = 60.2.0`
  - `bytes = 1.12.2`

---

## Hypothesis Verdicts

### Overall Hypothesis: **HELD**

> *A consumer can decode an Arrow `RecordBatch` directly out of a loaned `iceoryx2` shared-memory `[u8]` sample with zero read-side payload allocation/copying (enforced via `require_alignment(true)`), keep the `RecordBatch` alive asynchronously via `bytes::Bytes::from_owner`, and automatically return the shared-memory slot to the pool the moment the `RecordBatch` is dropped.*

Broken down by component:

| # | Sub-hypothesis | Verdict | Key evidence & caveats |
|---|---|---|---|
| H1 | Zero-copy Arrow IPC decode directly out of a loaned `iceoryx2` `[u8]` SHM sample via `Buffer::from(Bytes::from_owner(..))` + `StreamDecoder::with_require_alignment(true)` | **Held** | All decoded column buffers (`Int64`, `Float64`, `Utf8` offsets + values, and null bitmaps) point strictly inside `[shm_start, shm_end)` on exact 64-byte boundaries (`ptr % 64 == 0`), both in-process (`sub_shm=[0x7faac320a0c8..0x7faac320a41c)`, `col0_ptr=0x7faac320a300`) and across separate OS processes (`child_sub_shm_base=0x7f6b2b8c50c8`, `child_col0=0x7f6b2b8c5300`). Negative test confirms a 1-byte misalignment is rejected by `require_alignment(true)` with `Invalid argument error: Misaligned buffers[0] in array of type Int64, offset from expected alignment of 8 by 1`, whereas `require_alignment(false)` silently heap-copies outside SHM. |
| H2 | Dynamic `0..63` byte padding calculated against `shm_base_addr` aligns `[arrow_offset..]` and decoded Arrow buffers to exact 64-byte boundaries on both sender and receiver | **Held** | Essential in practice: `iceoryx2` `[u8]` payload slices are **not** 64-byte aligned (`shm_start % 64 == 8` on slot 0, and `[8, 56, 40, 24, 8, 56, 40, 24]` across 8 concurrent slots in a static pool with `initial_max_slice_len = 1001`). Dynamic padding succeeded for all 128 consecutive metadata lengths `0..128` (exercising every padding `0..=63`) and across OS processes with distinct ASLR `mmap` base addresses (since OS `mmap` is page-aligned: 4 KiB on Linux x86_64, 16 KiB on Apple silicon macOS — both multiples of 64). See important caveats below on `require_alignment` granularity, `payload_alignment(64)`, and `StreamDecoder` trailing slack. |
| H3 | `RecordBatch` backed by `Bytes::from_owner(SampleOwner)` is `Send + 'static` (async/cross-thread safe) and returns the `iceoryx2` SHM slot immediately on drop | **Held** | With `subscriber_max_borrowed_samples(2)` and a 3rd sample already published, `subscriber.receive()` returns `Err(ReceiveError::ExceedsMaxBorrows)` while 2 `RecordBatch`es remain alive (in-process, on a separate worker thread via `mpsc`, and in a child OS process). Dropping 1 `RecordBatch` immediately invokes `Sample::drop` -> `release_offset`, allowing the 3rd sample to be received and decoded cleanly. `RecordBatch::clone()` and zero-copy `metadata: Bytes` slices share the same `Arc` and keep the SHM slot borrowed until the last handle drops. |

---

## Key Technical Discoveries (Relevant to Transect Design)

1. **`iceoryx2` maps SHM at different virtual addresses per port, even in the same process.**
   In `test_zero_copy_pointer_and_alignment`, the publisher saw `pub_shm_base = 0x7faac32180c8` while the subscriber in the same process saw `sub_shm = 0x7faac320a0c8`. Both share the same offset modulo page size (`mod 64 == 8`), so `shm_base_addr + arrow_offset` preserves 64-byte alignment across ports and across OS processes (`0x7faac32960c8` vs `0x7f6b2b8c50c8`), but pointer containment checks must always compare against the **subscriber's** received sample address range.

2. **Do NOT replace dynamic padding with `iceoryx2`'s `.payload_alignment(Alignment::new(64))` on `[u8]`.**
   In `iceoryx2 0.10.1` (`src/service/static_config/message_type_details.rs:200-212`), `MessageTypeDetails::chunk_layout` computes:
   ```rust
   self.all_headers_len() + align(self.payload.size, self.payload.alignment) * number_of_elements
   ```
   For `[u8]` (`size = 1`), raising `payload.alignment` to `64` makes `align(1, 64) * n = 64 * n` — a **64× memory blowup** on every slice loan! Dynamic `0..=63` padding inside a default-aligned `[u8]` slice costs at most 63 bytes total per sample.

3. **`PoolAllocator` slots in the same segment have different `shm_base % 64` remainders.**
   Because `chunk_layout` only aligns chunk stride to `max_alignment` (8 bytes for `Header`/`EnvelopeHeader`/`[u8]`), holding 8 concurrent samples in a static pool with `initial_max_slice_len = 1001` yielded `shm_start % 64 = [8, 56, 40, 24, 8, 56, 40, 24]` and required 4 different dynamic paddings `[43, 59, 11, 27, ...]` for the same 13-byte metadata. Padding must therefore be computed per loaned sample against its actual runtime `as_ptr() as usize`.

4. **`arrow_ipc`'s `.with_require_alignment(true)` checks element-type alignment, not 64-byte alignment.**
   In `arrow-data 60.2.0` (`src/data.rs:1027`), `ArrayData::validate()` checks `buffer.as_ptr().align_offset(*alignment)` where `*alignment` is the element type's alignment (8 for `Int64`/`Float64`, 4 for `Utf8` offsets, 1 for `Utf8` values and bitmaps). Guaranteeing 64-byte SIMD alignment requires **both** checking `(shm_start + arrow_offset) % 64 == 0` on the subscriber and encoding with `IpcWriteOptions::try_new(64, false, MetadataVersion::V5)` (which is `arrow-ipc 60.2.0`'s default).

5. **Over-loaning by 63 bytes + `StreamDecoder` trailing slack quirk.**
   `iceoryx2 0.10.1` provides no public API on `SampleMut` or `SampleMutUninit` to shrink `header.number_of_elements` after inspecting `shm_base_addr`. Because `padding` is only known after loaning, reserving `meta_len + 63 + arrow_ipc_len` leaves `0..=63` trailing zero bytes after the Arrow IPC 8-byte EOS marker (`[0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0]`).
   - Calling `StreamDecoder::decode(&mut arrow_buf)` once returns `Ok(Some(batch))` cleanly, leaving `arrow_buf` positioned right at the 8-byte EOS marker.
   - However, draining `[arrow_offset..]` to empty in a loop fails on the trailing zero bytes with `ArrowError::IpcError("Unexpected EOS")` (verified in `test_stream_decoder_trailing_slack_quirk`).
   - In this prototype (keeping the prompt's exact 4-field `EnvelopeHeader`), `decode_envelope` slices only the 8-byte EOS marker to finish the stream cleanly. For production Transect, adding `arrow_len: u32` to `EnvelopeHeader` would allow exact `[arrow_offset .. arrow_offset + arrow_len]` slicing and support multi-batch IPC streams without special EOS handling.

6. **SHM loan retention by shared `Bytes` / `Arc` clones.**
   `Bytes::from_owner(SampleOwner)` keeps the `iceoryx2` loan alive until **every** `Bytes` slice and `arrow_buffer::Buffer` clone drops. This includes both `RecordBatch::clone()` and any zero-copy `metadata: Bytes` slice taken from the same `Bytes` (verified in `test_record_batch_clone_and_metadata_retain_loan`). Downstream consumers that want SHM slots tied strictly to `RecordBatch` must drop or copy out small metadata before retaining batches.

7. **Clean SHM teardown on normal exit.**
   After running the full suite (including the cross-process test and 5× parallel repeats), `/tmp/iceoryx2/nodes` and `/tmp/iceoryx2/services` were empty, and `/dev/shm` contained only `iceoryx2`'s 16-byte `global_mgmt` segment (zero leaked data segments).

---

## `unsafe` and Dependency Audit

### `unsafe` blocks and `unsafe impl`s

- **Direct `unsafe` blocks or `unsafe impl`s in `prototypes/p1_iceoryx2_arrow/src/lib.rs`:** **0**
  - `#![forbid(unsafe_code)]` is enabled at the crate root and passes both `cargo test --locked` and `cargo rustc --locked --lib -- -F unsafe-code`.
- **External proc-macro-expanded `unsafe`:** **1 derive macro (`#[derive(ZeroCopySend)]` on `EnvelopeHeader`)**
  - `iceoryx2::prelude::ZeroCopySend` (from `iceoryx2-bb-derive-macros 0.10.1`) expands to `unsafe impl ZeroCopySend for EnvelopeHeader` and `unsafe fn type_name() -> &'static str`.
  - Under `rustc 1.99.1`, `#![forbid(unsafe_code)]` permits `unsafe` emitted from an external proc-macro crate (the same mechanism Transect's `crates/transectpy` already relies on for `pyo3`).
  - If even proc-macro-emitted `unsafe` were unacceptable, `iceoryx2-bb-elementary-traits 0.10.1` already provides `unsafe impl<T: ZeroCopySend, const N: usize> ZeroCopySend for [T; N]`, so `[u32; 4]` could serve as a raw `user_header` without invoking any derive macro.
- **Write-side `unsafe` trade-off noted:**
  - Using `publisher.loan_slice(loan_len)` avoids `unsafe` completely, at the cost of `iceoryx2` zero-initializing `loan_len` bytes before `StreamWriter` overwrites the Arrow IPC region.
  - Avoiding that redundant zero-fill via `publisher.loan_slice_uninit(loan_len)` would require **1 `unsafe` block** (`unsafe { sample.assume_init() }`) after manually initializing metadata, padding, Arrow IPC bytes, and trailing slack bytes.

### Dependencies beyond those named in the prompt

- **Direct dependencies beyond prompt list:** **0**
  - `Cargo.toml` lists only the six crates specified in the prompt: `arrow-array`, `arrow-buffer`, `arrow-ipc`, `arrow-schema`, `bytes`, `iceoryx2`.
- **Notable transitive build-time dependencies (finding for Transect's build/toolchain policy):**
  - The locked dependency graph contains **133 packages**.
  - `iceoryx2 0.10.1` depends on `iceoryx2-pal-posix 0.10.1`, whose build script depends on `bindgen 0.72.1`, `clang-sys 1.9.1`, and `cc 1.15.0` — meaning compiling `iceoryx2` requires a C toolchain and `libclang` available in the build environment.

---

## Deviations from Prompt & API Differences in Locked Crates

1. **`subscriber_max_borrowed_samples(2)` on service builder (not subscriber builder):**
   The prompt wrote *"Configure the subscriber service with `max_borrowed_samples = 2`"*. In `iceoryx2 0.10.1`, this is `publish_subscribe::Builder::subscriber_max_borrowed_samples(2)` on the service builder (`PortFactorySubscriber` has only `buffer_size`, `history_request`, `name`, and `set_degradation_handler`). We also explicitly set `subscriber_max_buffer_size(4)` and `enable_safe_overflow(false)` so the 3rd published sample stays queued rather than overflowing.
2. **`arrow_ipc::reader::StreamDecoder` instead of `StreamReader` / `FileReader`:**
   In `arrow-ipc 60.2.0`, `StreamReader<R: Read>` copies bytes out of `std::io::Read` into a `Vec<u8>`. The zero-copy `arrow_buffer::Buffer`-native reader with `.with_require_alignment(true)` is `arrow_ipc::reader::StreamDecoder::new().with_require_alignment(true)` with `decode(&mut Buffer)`.
3. **`EnvelopeHeader` trait bounds in `iceoryx2 0.10.1`:**
   `user_header::<EnvelopeHeader>()` and `Publisher::loan_slice()` require `Default + Debug + ZeroCopySend`, so `EnvelopeHeader` derives `Debug, Default, Clone, Copy, PartialEq, Eq, ZeroCopySend` and sets `#[type_name("p1_iceoryx2_arrow::EnvelopeHeader")]` for cross-process type-name stability.
4. **Two-pass write-side sizing (`CountingWriter`) + `loan_slice`:**
   To write uncompressed Arrow IPC directly into the loaned SHM slice without allocating an intermediate `Vec<u8>` copy of the payload (and without `unsafe`), `measure_arrow_ipc_len` first counts bytes via a no-op `Write` sink, then `publish_envelope` loans `meta_len + 63 + arrow_ipc_len` via `loan_slice` and writes directly into `&mut payload[arrow_offset..arrow_offset + arrow_ipc_len]`.
5. **Explicit `Config::default()` and `SignalHandlingMode::Disabled` on `NodeBuilder`:**
   Prevents `iceoryx2` from reading host-dependent `/etc/iceoryx2` config files (or emitting `No config file was loaded` warnings) and avoids installing process-wide POSIX signal handlers across parallel test threads.
6. **Additional tests beyond the two required tests:**
   Added 8 companion tests covering cross-thread `Send + 'static` reclamation, cross-process OS IPC (`Command::new(current_exe())`), negative misalignment rejection (`require_alignment(true)` vs `false`), full metadata-length sweep `0..128`, non-64B-stride pool slot remainders, `RecordBatch::clone()` & `metadata: Bytes` refcount retention, `StreamDecoder` trailing-slack behavior, and round-trip throughput smoke metrics.

---

## Verbatim Test Output

### Debug profile (`cargo test --locked -- --nocapture`)

Measured on Ubuntu 24.04.5 LTS / Linux 6.18.65 x86_64, Intel Xeon Platinum 8581C (4 cores, KVM container/VM), `rustc 1.99.1`, **debug** profile:

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.08s
     Running unittests src/lib.rs (target/debug/deps/p1_iceoryx2_arrow-f6792902c3b3fafa)

running 11 tests
test tests::cross_process_subscriber_helper ... ignored, invoked as a child process by test_cross_process_zero_copy_alignment_and_reclamation
[test_pool_slots_with_non_64b_stride_alignment] 8 concurrent slots with initial_max_slice_len=1001 produced shm_start % 64=[8, 56, 40, 24, 8, 56, 40, 24], paddings=[43, 59, 11, 27, 43, 59, 11, 27]; all decoded zero-copy on 64B boundaries
[test_misaligned_offset_rejected_by_require_alignment] require_alignment(true) rejected with: Invalid argument error: Misaligned buffers[0] in array of type Int64, offset from expected alignment of 8 by 1; require_alignment(false) heap-copied to 0x7faaac019380 outside SHM [0x7faac2f97108..0x7faac2f97450)
test tests::test_pool_slots_with_non_64b_stride_alignment ... ok
[test_cross_thread_send_and_async_reclamation] RecordBatch sent across threads and reclaimed cleanly upon remote-thread drop
test tests::test_misaligned_offset_rejected_by_require_alignment ... ok
test tests::test_cross_thread_send_and_async_reclamation ... ok
[test_cross_process_zero_copy_alignment_and_reclamation] parent_pub_shm_base=0x7faac32960c8 (mod 64=8), CHILD_OK child_pid=28164 child_sub_shm_base=0x7f6b2b8c50c8 (mod 64=8) child_col0=0x7f6b2b8c5300 (mod 64=0)
test tests::test_cross_process_zero_copy_alignment_and_reclamation ... ok
[test_sample_lifetime_reclamation] verified ExceedsMaxBorrows at 2/2 live RecordBatches, immediate reclamation on drop, and clean decode of batches 3 & 4
test tests::test_sample_lifetime_reclamation ... ok
[test_record_batch_clone_and_metadata_retain_loan] verified Arc refcount retention across RecordBatch::clone() and zero-copy metadata Bytes slice
test tests::test_record_batch_clone_and_metadata_retain_loan ... ok
[test_stream_decoder_trailing_slack_quirk] confirmed: with padding=56 and trailing_slack=7 bytes after EOS, draining unsliced [arrow_offset..] returns ArrowError::IpcError("Unexpected EOS")
test tests::test_stream_decoder_trailing_slack_quirk ... ok
[test_zero_copy_pointer_and_alignment] pub_shm_base=0x7faac32180c8 (mod 64=8), sub_shm=[0x7faac320a0c8..0x7faac320a41c) (len=852, mod 64=8), meta_len=13, padding=43, arrow_offset=56, arrow_ipc_len=776, col0_ptr=0x7faac320a300 (offset=568, mod 64=0)
test tests::test_zero_copy_pointer_and_alignment ... ok
[test_varying_metadata_lengths_0_to_127] all 128 meta lengths (all paddings 0..=63) decoded zero-copy with 64-byte aligned buffers (including null bitmaps); observed shm_start % 64 values: [8]
test tests::test_varying_metadata_lengths_0_to_127 ... ok
[test_roundtrip_smoke_metrics] profile=debug iters=200 rows_per_batch=1000 arrow_ipc_bytes=36552 total_ms=107.04 avg_us_per_roundtrip=535.2 ipc_throughput_mib_s=65.1
test tests::test_roundtrip_smoke_metrics ... ok

test result: ok. 10 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.23s
```

### Release profile (`cargo test --locked --release -- --nocapture`)

Measured on Ubuntu 24.04.5 LTS / Linux 6.18.65 x86_64, Intel Xeon Platinum 8581C (4 cores, KVM container/VM), `rustc 1.99.1`, **release** profile:

```text
    Finished `release` profile [optimized] target(s) in 52.33s
     Running unittests src/lib.rs (target/release/deps/p1_iceoryx2_arrow-192c1b7bf4b7f388)

running 11 tests
test tests::cross_process_subscriber_helper ... ignored, invoked as a child process by test_cross_process_zero_copy_alignment_and_reclamation
[test_misaligned_offset_rejected_by_require_alignment] require_alignment(true) rejected with: Invalid argument error: Misaligned buffers[0] in array of type Int64, offset from expected alignment of 8 by 1; require_alignment(false) heap-copied to 0x7f148c018e80 outside SHM [0x7f1498b18108..0x7f1498b18450)
test tests::test_misaligned_offset_rejected_by_require_alignment ... ok
[test_pool_slots_with_non_64b_stride_alignment] 8 concurrent slots with initial_max_slice_len=1001 produced shm_start % 64=[8, 56, 40, 24, 8, 56, 40, 24], paddings=[43, 59, 11, 27, 43, 59, 11, 27]; all decoded zero-copy on 64B boundaries
[test_cross_thread_send_and_async_reclamation] RecordBatch sent across threads and reclaimed cleanly upon remote-thread drop
test tests::test_pool_slots_with_non_64b_stride_alignment ... ok
test tests::test_cross_thread_send_and_async_reclamation ... ok
[test_cross_process_zero_copy_alignment_and_reclamation] parent_pub_shm_base=0x7f1498c280c8 (mod 64=8), CHILD_OK child_pid=25948 child_sub_shm_base=0x7f6123fcb0c8 (mod 64=8) child_col0=0x7f6123fcb300 (mod 64=0)
test tests::test_cross_process_zero_copy_alignment_and_reclamation ... ok
[test_record_batch_clone_and_metadata_retain_loan] verified Arc refcount retention across RecordBatch::clone() and zero-copy metadata Bytes slice
test tests::test_record_batch_clone_and_metadata_retain_loan ... ok
[test_sample_lifetime_reclamation] verified ExceedsMaxBorrows at 2/2 live RecordBatches, immediate reclamation on drop, and clean decode of batches 3 & 4
test tests::test_sample_lifetime_reclamation ... ok
[test_roundtrip_smoke_metrics] profile=release iters=200 rows_per_batch=1000 arrow_ipc_bytes=36552 total_ms=2.88 avg_us_per_roundtrip=14.4 ipc_throughput_mib_s=2420.0
test tests::test_roundtrip_smoke_metrics ... ok
[test_stream_decoder_trailing_slack_quirk] confirmed: with padding=56 and trailing_slack=7 bytes after EOS, draining unsliced [arrow_offset..] returns ArrowError::IpcError("Unexpected EOS")
test tests::test_stream_decoder_trailing_slack_quirk ... ok
[test_varying_metadata_lengths_0_to_127] all 128 meta lengths (all paddings 0..=63) decoded zero-copy with 64-byte aligned buffers (including null bitmaps); observed shm_start % 64 values: [8]
test tests::test_varying_metadata_lengths_0_to_127 ... ok
[test_zero_copy_pointer_and_alignment] pub_shm_base=0x7f1498ccf0c8 (mod 64=8), sub_shm=[0x7f1498cc80c8..0x7f1498cc841c) (len=852, mod 64=8), meta_len=13, padding=43, arrow_offset=56, arrow_ipc_len=776, col0_ptr=0x7f1498cc8300 (offset=568, mod 64=0)
test tests::test_zero_copy_pointer_and_alignment ... ok

test result: ok. 10 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.14s
```

### Additional Verification Summary (same Linux x86_64 machine)

- **Parallel repeatability:** 5 consecutive runs of `cargo test --locked --quiet` (default parallel test threads) all passed in `0.21s–0.40s` per run with zero collisions or flakiness.
- **Lint & formatting:** `cargo fmt --check`, `cargo clippy --locked --lib -- -D warnings`, and `cargo rustc --locked --lib -- -F unsafe-code` all exited `0`.
- **Smoke metrics (200 round-trips × 1,000 rows, 36,552 B Arrow IPC per batch, single-threaded, Ubuntu 24.04.5 LTS / Xeon 8581C 4-core VM):**
  - Debug: `535.2 µs/round-trip` (`65.1 MiB/s`)
  - Release: `14.4 µs/round-trip` (`2,420.0 MiB/s`), inclusive of `CountingWriter` pass, `loan_slice` zero-init, direct `StreamWriter` write, `iceoryx2` send/receive, zero-copy `StreamDecoder` decode, and pointer/alignment assertions.

---

## What Could Not Be Tested

1. **macOS on Apple silicon (ARM64, 16 KiB pages, Darwin `shm_open` / `ShmFdTranslator` emulation):**
   This build ran exclusively on x86_64 Linux. Compiling `iceoryx2-pal-posix` via `bindgen` against Xcode SDK headers, macOS SHM behavior under parallel tests, and Apple silicon throughput require the manager's macOS rerun (`cargo test --locked -- --nocapture`).
2. **Large multi-MiB batches and `loan_slice` zero-fill overhead vs `loan_slice_uninit`:**
   Tested payloads were 776 B to 36.5 KiB. For multi-MiB batches, `loan_slice`'s pre-zeroing could become a measurable write-side cost compared to `loan_slice_uninit` + `unsafe { assume_init() }`.
3. **Crash recovery and stale SHM cleanup:**
   Only clean process exits were tested; `SIGKILL` of a publisher/subscriber mid-borrow and `Node::cleanup_dead_nodes` recovery were outside P1 scope.
4. **Dictionary-encoded or compressed Arrow IPC batches:**
   The prompt specifies uncompressed Arrow IPC. Compressed IPC requires decompression allocation (breaking read-side zero-copy), and dictionary batches are retained in `StreamDecoder`'s internal dictionary map until the decoder is dropped.
5. **Cross-language consumers (Python / Node / DuckDB) holding `RecordBatch` lifetimes:**
   Out of scope for P1 (deferred to later prototypes).
