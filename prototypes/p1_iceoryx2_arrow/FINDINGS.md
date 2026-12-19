# Prototype 1 Findings: Zero-Copy Arrow + Metadata over `iceoryx2`

## Manager's summary and local macOS verification

Written by the spike's manager after the builder finished. The builder (a remote agent on
Linux) wrote every other section. Where the two differ on a verdict, this section is the
manager's reading of the same evidence. Code under test: commit `bd1231f`. Nothing but this file
changed after that commit.

Each figure is labelled **measured (local macOS)** when the manager saw it produced on the
machine below, **measured (remote Linux)** when the builder reported it from its container
(the manager did not see those runs), or **read** when it comes from a crate's source.

- **Local machine:** macOS 26.4 (25E246), Darwin 25.4.0, Apple M5 Pro, arm64, 18 cores
  (6 + 12), 64 GiB, 16 KiB pages, `rustc 1.99.1`.
- **Remote machine:** as in "Measurement Environment" below (Ubuntu 24.04.5, x86_64,
  Xeon Platinum 8581C, 4 vCPUs, KVM).

### Verdict, clause by clause

**Overall: held in substance, on both platforms, with two clauses that hold only partly as
worded.** Zero-copy decode, 64-byte alignment and the `Bytes::from_owner` lifetime all work.
`require_alignment(true)` guards less than the hypothesis credits it with, and the slot reaches
the publisher's pool on the publisher's next loan or send, not at the moment of the drop. This
table supersedes the builder's "Overall Hypothesis: HELD" and its H3 "Held" further down.

| Clause of the hypothesis | Verdict | Basis |
|---|---|---|
| A consumer decodes a `RecordBatch` straight out of the loaned sample with no read-side payload copy or allocation | **Held** on both platforms | Every decoded buffer lies inside the subscriber's own mapping of the sample. Decoding a 1,311,304-byte payload allocated 1,572 heap bytes in 22 allocations, measured (local macOS) and measured (remote Linux), identical. |
| ...enforced via `require_alignment(true)` | **Partly** | The flag closes one copy path and the tests show both sides of it: a buffer misaligned for its type is rejected with the flag and silently copied to the heap without it (measured on both). It does not close the decoder's other copy path: a message body that arrives split across buffers is copied with the flag set (read: `arrow-ipc` `stream.rs:203`). That path is not reached here because each sample holds the whole message, which the allocation test confirms. The flag also checks each buffer's own type alignment (8 bytes for `Int64`), not 64 bytes (read: `arrow-data` `data.rs:1027`); the 64-byte guarantee comes from the receiver's explicit check `(shm_start + arrow_offset) % 64 == 0` and a writer alignment of 64. |
| 64-byte padding computed against the loaned slice's address | **Held** on both platforms | Needed, not optional: the payload starts at `addr % 64 == 8` and the remainder differs per slot (`[8, 56, 40, 24, ...]`), measured on both. The publisher and subscriber map the segment at different addresses even in one process; the remainder mod 64 is the same in every mapping seen. |
| The `RecordBatch` is kept alive through `bytes::Bytes::from_owner` and can cross threads | **Held** on both platforms | Compiles with no hand-written `unsafe`; a batch dropped on another thread releases its borrow. "Asynchronously" was tested as `Send + 'static` across threads and processes. No async runtime was used (the prompt allows no such dependency). |
| The slot returns to the pool the moment the `RecordBatch` is dropped | **Partly** | The subscriber's borrow is released at once, when the *last* owner drops: a clone of the batch or a non-empty metadata slice keeps it. The publisher's pool gets the slot back later, on the publisher's next loan or send (read: `iceoryx2` `sender.rs`; measured on both: a 3-slot pool refuses a 4th loan with `OutOfMemory`, then reuses the dropped sample's address). |

The two tests the prompt names assert what the prompt says. `test_zero_copy_pointer_and_alignment`
takes the address range from the subscriber's received sample before wrapping it, and
`test_sample_lifetime_reclamation` asserts `ReceiveError::ExceedsMaxBorrows` with the third
sample already published. Neither bound was loosened.

### Results on both platforms at `bd1231f`

| What | Remote Linux x86_64 | Local macOS arm64 |
|---|---|---|
| `cargo test --locked -- --nocapture` (debug) | 12 passed, 1 ignored; integration 1 passed (builder's run) | 12 passed, 1 ignored; integration 1 passed |
| `cargo test --locked --release -- --nocapture` | same counts (builder's run) | same counts |
| Repeat runs, default parallel threads | 5 of 5 passed (builder's run) | 10 of 10 passed |
| Heap allocated by `decode_envelope` for a 1,311,304-byte payload | 1,572 bytes, 22 allocations | 1,572 bytes, 22 allocations |
| Payload start `% 64`, slot 0 | 8 | 8 |
| Slot stride for `slice_len = 1024`, default vs `payload_alignment(64)` | 1,088 B vs 65,600 B (60.3×) | 1,088 B vs 65,600 B (60.3×) |
| Data segment size, default vs `payload_alignment(64)` | 8,886 B vs 525,038 B (59.1×) | not measured (the test reads `/dev/shm`, which macOS lacks) |
| Round trip, 1,000 rows / 36,552 B, debug | 589.0 µs | 355.7 µs |
| Round trip, 1,000 rows / 36,552 B, release | 17.8 µs (1,957 MiB/s) | 19.5 µs (1,791 MiB/s); 17.2 µs at `39e9603` |
| Left behind after the runs | only the 16-byte `global_mgmt` segment in `/dev/shm`; nothing under `/tmp/iceoryx2` (builder's listing) | only `global_mgmt`'s 37-byte state file in `/tmp`; nothing under `/tmp/iceoryx2` |

The round-trip figure is a smoke test, not a benchmark: 200 iterations in one thread, about
4 ms in total in release, and it includes the test's own equality and pointer assertions and
the writer's two passes over the batch.

No test passed on one platform and failed on the other.

On macOS `iceoryx2` has no `/dev/shm`: each shared-memory object is tracked by a
`<name>.shm_state` file in `/tmp` (read: `iceoryx2-pal-posix` `macos/mman.rs` and
`macos/settings.rs`). After every local run listed here the only such file was
`iox2_..._node.0_10_1.global_mgmt.shm_state`, created by the first run: the same
`global_mgmt` object that persists on Linux. No data-segment state file remained. This is
after clean exits only. Other spikes were running on the same machine and may share
`/tmp/iceoryx2`; nothing of theirs was seen there either.

### Checks that the tests can fail

The manager broke the code in a scratch copy of `bd1231f` (never committed) and reran the
suite on macOS:

- `production_stream_decoder()` changed to `with_require_alignment(false)`: exactly one test
  failed, `test_misaligned_offset_rejected_by_require_alignment`.
- `decode_envelope` changed to copy the payload to the heap (`Bytes::copy_from_slice`) and
  drop the sample: 9 of 12 unit tests failed, including both tests the prompt names, and the
  allocation test failed with 1,312,896 bytes allocated against its 65,536-byte limit.

An independent read-only reviewer (Codex, `gpt-6-astra`) reviewed `39e9603` for tests that
could pass vacuously. Its findings (R1 to R7 and R10) and the manager's own (R8 and R9) are
under "Review round 1"; the builder accepted and fixed all ten in `bd1231f`. The independent
review covered `39e9603` only: `bd1231f` had the manager's read of the whole diff and the
checks above, not a second independent review.

### What the prototype needed that the product forbids

- **`unsafe`:** none hand-written in `src/lib.rs`, which carries `#![forbid(unsafe_code)]`.
  `#[derive(ZeroCopySend)]` expands to an `unsafe impl`, which `forbid` lets through because
  it comes from a derive macro. The allocation test (`tests/zero_copy_alloc.rs`) has a
  hand-written `unsafe impl GlobalAlloc`; counting allocations cannot be done without one.
  `iceoryx2` itself is built on `unsafe`.
- **Panic family and indexing:** the library code uses `expect`, slice indexing and `as`
  casts, which the product's lint tables reject. Nothing was done to conform.
- **Dependencies:** six direct, none with a decision note, and 133 in the lock, including
  `bindgen` as a build dependency of `iceoryx2-pal-posix` that is compiled but only run for
  QNX (read: its `build.rs`). The macOS build compiled `bindgen`, `clang-sys` and `cc` and needed no install beyond what this machine already had (the Rust toolchain and Apple's command-line tools); whether it builds without Apple's tools was not tested.

### Differences from the prompt

Listed in full under "Deviations from Prompt". The ones that bear on a design:

1. **No reader in `arrow_ipc::reader` takes a buffer except the decoders.** `StreamReader` and
   `FileReader` copy through `std::io::Read`; the prototype uses `StreamDecoder`.
2. **The loan is sized before its address is known,** so each sample over-reserves 63 bytes
   and carries up to 63 bytes of slack after the Arrow stream. `iceoryx2` 0.10.1 has no
   call to shrink a loan. The decoder is fed the batch and then exactly the 8-byte
   end-of-stream marker, because draining the slack fails with `Unexpected EOS`. A length
   field in the header would remove the special case; the prompt's four-field header was kept.
3. **The writer serialises each batch twice,** once into a counting sink to learn the length
   and once into the loan, to avoid an intermediate buffer without `unsafe`.
4. **`max_borrowed_samples` is a service setting** (`subscriber_max_borrowed_samples` on the
   service builder), not a subscriber one.
5. **The command adds `--locked`** to the prompt's `cargo test -- --nocapture`.

### A warning in the local runs

A one-line `iceoryx2` warning, `No config file was loaded, a config with default values will
be used`, appeared in 3 of the 5 saved local runs. It is not in the builder's quoted Linux
runs, which may only mean they did not capture it. Every node in the tests is built with an
explicit `Config`, and the builder's deviation 5 says that prevents this warning; on macOS it
does not always. `iceoryx2` falls back to the global configuration in two places (read:
`node/mod.rs:625`, in dead-node cleanup when there are no node details, and `node/mod.rs:1594`,
when a node is built without a config, which these tests never do). Which path printed it was
not established. The tests pass either way.

### Not tested, still unknown

- **A killed process.** No test kills a publisher or subscriber while a batch is borrowed, so
  stale-service cleanup and whether a dead subscriber's slots return to the pool are unknown
  on both platforms.
- **A slow consumer against a small pool.** The 3-slot test shows the publisher gets
  `OutOfMemory` when consumers hold every slot. What a producer should do then was not explored.
- **Cost on the write side.** The double serialisation and `loan_slice`'s zero fill were not
  measured, and no payload above about 1.25 MiB was sent.
- **More than one subscriber or publisher,** dictionary-encoded or compressed batches, and a
  stream split across samples (the decoder copies a partial body: read, `stream.rs:203`).
- **Consumers in other languages** holding the batch.
- **Segment size under `payload_alignment(64)` on macOS** (the stride was measured; the file
  size was not).

### Local macOS output at `bd1231f` (debug, `cargo test --locked -- --nocapture`)

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.90s
     Running unittests src/lib.rs (target/debug/deps/p1_iceoryx2_arrow-0574fab45df20bde)

running 13 tests
test tests::cross_process_subscriber_helper ... ignored, invoked as a child process by test_cross_process_zero_copy_alignment_and_reclamation
[test_stream_decoder_trailing_slack_quirk] confirmed: with padding=56 and trailing_slack=7 bytes after EOS, draining unsliced [arrow_offset..] returns ArrowError::IpcError("Unexpected EOS")
[test_pool_slots_with_non_64b_stride_alignment] 8 concurrent slots with initial_max_slice_len=1001 produced shm_start % 64=[8, 56, 40, 24, 8, 56, 40, 24], paddings=[43, 59, 11, 27, 43, 59, 11, 27]; all decoded zero-copy on 64B boundaries
[test_record_batch_clone_and_metadata_retain_loan] verified owner retention across RecordBatch::clone() and nonempty metadata Bytes, and confirmed empty metadata Bytes holds no owner
[test_publisher_pool_reclamation_on_next_loan] 3-slot static pool hit LoanError::OutOfMemory with 2 held + 1 queued; after dropping batch 1 (pub_addr=0x10ade80c8), next loan succeeded at identical pub_addr=0x10ade80c8
[test_cross_thread_send_and_async_reclamation] RecordBatch sent across threads and reclaimed cleanly upon remote-thread drop
[test_payload_alignment_64_aligns_base_and_inflates_segment] slice_len=1024 slots=8: all 8 align64 subscriber payload starts 64B-aligned; slot_stride: default=1088B align64=65600B ratio=60.3x
[test_zero_copy_pointer_and_alignment] pub_shm_base=0x1067740c8 (mod 64=8), sub_shm=[0x1064100c8..0x10641041c) (len=852, mod 64=8), meta_len=13, padding=43, arrow_offset=56, arrow_ipc_len=776, col0_ptr=0x106410300 (offset=568, mod 64=0)
[test_misaligned_offset_rejected_by_require_alignment] production_stream_decoder() rejected with: arrow error: Invalid argument error: Misaligned buffers[0] in array of type Int64, offset from expected alignment of 8 by 1; control require_alignment(false) heap-copied to 0xa6d8948c0 outside SHM [0x10646c0c8..0x10646c450); decode_envelope rejected mod-64==8 with: unaligned Arrow IPC start: shm_start=0x10646c0c8 + arrow_offset=64 has mod 64 == 8
[test_sample_lifetime_reclamation] verified ExceedsMaxBorrows at 2/2 live RecordBatches, immediate reclamation on drop, and clean decode of batches 3 & 4
test tests::test_pool_slots_with_non_64b_stride_alignment ... ok
test tests::test_stream_decoder_trailing_slack_quirk ... ok
test tests::test_cross_thread_send_and_async_reclamation ... ok
test tests::test_record_batch_clone_and_metadata_retain_loan ... ok
test tests::test_publisher_pool_reclamation_on_next_loan ... ok
test tests::test_zero_copy_pointer_and_alignment ... ok
test tests::test_payload_alignment_64_aligns_base_and_inflates_segment ... 0 [W] "Config::global_config()" 
| No config file was loaded, a config with default values will be used. 
ok
[test_varying_metadata_lengths_0_to_127] all 128 meta lengths (all paddings 0..=63) decoded zero-copy with 64-byte aligned buffers (including null bitmaps); observed shm_start % 64 values: [8]
test tests::test_misaligned_offset_rejected_by_require_alignment ... ok
test tests::test_sample_lifetime_reclamation ... ok
test tests::test_varying_metadata_lengths_0_to_127 ... ok
[test_cross_process_zero_copy_alignment_and_reclamation] parent_pub_shm_base=0x10641c0c8 (mod 64=8), CHILD_OK child_pid=52495 child_sub_shm_base=0x1020440c8 (mod 64=8) child_col0=0x102044300 (mod 64=0)
test tests::test_cross_process_zero_copy_alignment_and_reclamation ... ok
[test_roundtrip_smoke_metrics] profile=debug iters=200 rows_per_batch=1000 arrow_ipc_bytes=36552 total_ms=71.14 avg_us_per_roundtrip=355.7 ipc_throughput_mib_s=98.0
test tests::test_roundtrip_smoke_metrics ... ok

test result: ok. 12 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.11s

     Running tests/zero_copy_alloc.rs (target/debug/deps/zero_copy_alloc-214f4476b0920efe)

running 1 test
[test_decode_one_mib_batch_allocates_no_payload_copy] profile=debug rows=32768 arrow_ipc_bytes=1311304 decode_alloc_calls=22 decode_alloc_bytes=1572 decode_realloc_calls=0 decode_realloc_bytes=0 decode_total_bytes=1572 (control_128k_bytes=131072)
test test_decode_one_mib_batch_allocates_no_payload_copy ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

   Doc-tests p1_iceoryx2_arrow

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

```

---

## Measurement Environment

Every measurement and test output in the builder's sections, from here down, was recorded on:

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

### Overall Hypothesis: **HELD** (with exact reclamation timing clarified under H3)

This heading and the table below are the builder's verdicts. The manager's table at the top supersedes them where they differ: it marks the `require_alignment(true)` clause and the reclamation clause "partly".

> *A consumer can decode an Arrow `RecordBatch` directly out of a loaned `iceoryx2` shared-memory `[u8]` sample with zero read-side payload allocation/copying (enforced via `require_alignment(true)`), keep the `RecordBatch` alive asynchronously via `bytes::Bytes::from_owner`, and automatically return the shared-memory slot to the pool the moment the `RecordBatch` is dropped.*

Broken down by component:

| # | Sub-hypothesis | Verdict | Key evidence & caveats |
|---|---|---|---|
| H1 | Zero-copy Arrow IPC decode directly out of a loaned `iceoryx2` `[u8]` SHM sample via `Buffer::from(Bytes::from_owner(..))` + `StreamDecoder::with_require_alignment(true)`, with zero read-side payload allocation | **Held** | All decoded column buffers (`Int64`, `Float64`, `Utf8` offsets + values, and null bitmaps) point strictly inside `[shm_start, shm_end)` on exact 64-byte boundaries (`ptr % 64 == 0`), both in-process (`sub_shm=[0x7f91317220c8..0x7f913172241c)`, `col0_ptr=0x7f9131722300`) and across separate OS processes (`child_sub_shm_base=0x7fcb2b5650c8`, `child_col0=0x7fcb2b565300`). A counting `#[global_allocator]` integration test (`tests/zero_copy_alloc.rs`) decoding a `1,311,304`-byte (~1.25 MiB) Arrow IPC batch measured `1,572` total heap bytes (`22` allocations, `0` reallocs) during `decode_envelope` in both debug and release (vs `131,072` bytes on a 128 KiB control allocation), proving no payload copy occurs. Negative test exercises `production_stream_decoder()` directly and confirms a 1-byte misalignment fails with `Invalid argument error: Misaligned buffers[0] in array of type Int64, offset from expected alignment of 8 by 1`, whereas `with_require_alignment(false)` silently heap-copies outside SHM. Caveat: `StreamDecoder::decode` (`arrow-ipc-60.2.0/src/reader/stream.rs:203-219`) takes the zero-copy `buffer.slice_with_length(0, body_length)` branch only when `self.buf.is_empty() && buffer.len() >= body_length`; a partial/split body across multiple `Buffer`s would copy into `self.buf` (our single-sample framing always supplies the full message in one contiguous `Buffer`). |
| H2 | Dynamic `0..63` byte padding calculated against `shm_base_addr` aligns `[arrow_offset..]` and decoded Arrow buffers to exact 64-byte boundaries on both sender and receiver | **Held** | Essential in practice: `iceoryx2` `[u8]` payload slices are **not** 64-byte aligned (`shm_start % 64 == 8` on slot 0, and `[8, 56, 40, 24, 8, 56, 40, 24]` across 8 concurrent slots in a static pool with `initial_max_slice_len = 1001`). Dynamic padding succeeded for all 128 consecutive metadata lengths `0..128` (exercising every padding `0..=63`) and across OS processes with distinct ASLR `mmap` base addresses (since OS `mmap` is page-aligned: 4 KiB on Linux x86_64, 16 KiB on Apple silicon macOS — both multiples of 64). See caveats below on `require_alignment` granularity, `payload_alignment(64)`, and `StreamDecoder` trailing slack. |
| H3 | `RecordBatch` backed by `Bytes::from_owner(SampleOwner)` is `Send + 'static` (async/cross-thread safe), releases the subscriber borrow immediately on drop, and returns the chunk to the publisher pool on the publisher's next operation | **Held** (exact mechanism clarified) | Dropping a `RecordBatch` immediately drops `SampleOwner` -> `Sample::drop` -> `Receiver::release_offset`, which immediately decrements the subscriber's borrow count and pushes the chunk offset onto the return/completion channel. With `subscriber_max_borrowed_samples(2)` and a 3rd sample already published, `subscriber.receive()` returns `Err(ReceiveError::ExceedsMaxBorrows)` while 2 `RecordBatch`es remain alive (in-process, on a separate worker thread via `mpsc`, and in a child OS process), and dropping 1 `RecordBatch` immediately unblocks the 3rd receive. On the publisher side, the chunk is **not** returned to the publisher's allocator synchronously inside `Sample::drop`; instead `Sender::retrieve_returned_chunks()` (`iceoryx2-0.10.1/src/port/details/sender.rs:398,407,473,522`) drains the completion queue and deallocates the bucket on the publisher's next loan/send. Verified directly in `test_publisher_pool_reclamation_on_next_loan`: a 3-slot static pool (`override_sample_preallocation(\|_\| 3)`) with 2 held batches + 1 queued fails a 4th loan with `LoanError::OutOfMemory`, and after dropping batch 1 the publisher's next loan reclaims and lands at batch 1's exact publisher-side address (`0x7f91322100c8` debug / `0x7fdad89090c8` release). |

---

## Key Technical Discoveries (Relevant to Transect Design)

1. **`iceoryx2` maps SHM at different virtual addresses per port, even in the same process.**
   In `test_zero_copy_pointer_and_alignment`, the publisher saw `pub_shm_base = 0x7f913172c0c8` while the subscriber in the same process saw `sub_shm = 0x7f91317220c8`. Both share the same offset modulo page size (`mod 64 == 8`), so `shm_base_addr + arrow_offset` preserves 64-byte alignment across ports and across OS processes (`0x7f91317520c8` vs `0x7fcb2b5650c8`), but pointer containment checks must always compare against the **subscriber's** received sample address range.

2. **Do NOT replace dynamic padding with `iceoryx2`'s `.payload_alignment(Alignment::new(64))` on `[u8]`.**
   Read from the locked `iceoryx2 0.10.1` source (`src/service/static_config/message_type_details.rs:200-212`), `MessageTypeDetails::chunk_layout` computes:
   ```rust
   self.all_headers_len() + align(self.payload.size, self.payload.alignment) * number_of_elements
   ```
   For `[u8]` (`size = 1`), setting `.payload_alignment(Alignment::new(64))` reserves **64 bytes per payload byte (headers excluded)** (`align(1, 64) * slice_len = 64 * slice_len`). Verified empirically in `test_payload_alignment_64_aligns_base_and_inflates_segment` (`slice_len = 1024`, `slots = 8`, static pool): all 8 held subscriber payload starts were indeed 64-byte aligned, but slot stride jumped from `1,088 B` to `65,600 B` (`60.3×`), and the Linux `/dev/shm` `.data` segment grew from `8,886 B` to `525,038 B` (`59.1×`). By contrast, dynamic `0..=63` padding inside a default-aligned `[u8]` slice costs at most 63 bytes total per sample.

3. **`PoolAllocator` slots in the same segment have different `shm_base % 64` remainders.**
   Because `chunk_layout` only aligns chunk stride to `max_alignment` (8 bytes for `Header`/`EnvelopeHeader`/`[u8]`), holding 8 concurrent samples in a static pool with `initial_max_slice_len = 1001` yielded `shm_start % 64 = [8, 56, 40, 24, 8, 56, 40, 24]` and required 4 different dynamic paddings `[43, 59, 11, 27, ...]` for the same 13-byte metadata. Padding must therefore be computed per loaned sample against its actual runtime `as_ptr() as usize`.

4. **`arrow_ipc`'s `.with_require_alignment(true)` checks element-type alignment, not 64-byte alignment.**
   In `arrow-data 60.2.0` (`src/data.rs:1027`), `ArrayData::validate()` checks `buffer.as_ptr().align_offset(*alignment)` where `*alignment` is the element type's alignment (8 for `Int64`/`Float64`, 4 for `Utf8` offsets, 1 for `Utf8` values and bitmaps). Guaranteeing 64-byte SIMD alignment requires **both** checking `(shm_start + arrow_offset) % 64 == 0` on the subscriber (verified in `test_misaligned_offset_rejected_by_require_alignment` sample 3 where mod-64 == 8 is rejected by `decode_envelope`) and encoding with `IpcWriteOptions::try_new(64, false, MetadataVersion::V5)` (which is `arrow-ipc 60.2.0`'s default).

5. **Over-loaning by 63 bytes + `StreamDecoder` trailing slack quirk & partial-body copy path.**
   - `iceoryx2 0.10.1` provides no public API on `SampleMut` or `SampleMutUninit` to shrink `header.number_of_elements` after inspecting `shm_base_addr`. Because `padding` is only known after loaning, reserving `meta_len + 63 + arrow_ipc_len` leaves `0..=63` trailing zero bytes after the Arrow IPC 8-byte EOS marker (`[0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0]`).
   - Calling `StreamDecoder::decode(&mut arrow_buf)` once returns `Ok(Some(batch))` cleanly, leaving `arrow_buf` positioned right at the 8-byte EOS marker. However, draining `[arrow_offset..]` to empty in a loop fails on the trailing zero bytes with `ArrowError::IpcError("Unexpected EOS")` (verified in `test_stream_decoder_trailing_slack_quirk`).
   - In this prototype (keeping the prompt's exact 4-field `EnvelopeHeader`), `decode_ipc_buffer` slices only the 8-byte EOS marker to finish the stream cleanly. For production Transect, adding `arrow_len: u32` to `EnvelopeHeader` would allow exact `[arrow_offset .. arrow_offset + arrow_len]` slicing and support multi-batch IPC streams without special EOS handling.
   - Note also (`arrow-ipc-60.2.0/src/reader/stream.rs:203-219`): `StreamDecoder::decode` only takes the zero-copy `buffer.slice_with_length(0, body_length)` branch when `self.buf.is_empty() && buffer.len() >= body_length`. Any caller feeding partial/chunked `Buffer` slices will fall into the `else` branch that copies into `StreamDecoder`'s internal `MutableBuffer` (`self.buf`).

6. **SHM loan retention by nonempty `Bytes` slices and `RecordBatch` clones.**
   `Bytes::from_owner(SampleOwner)` keeps the `iceoryx2` loan alive until every **nonempty** `Bytes` slice and `arrow_buffer::Buffer` clone referencing the **same underlying `Bytes` owner** drops. This includes both `RecordBatch::clone()` and any **nonempty** zero-copy `metadata: Bytes` slice taken from the same `Bytes`. Conversely, an empty slice (`Bytes::slice(..0)`) returns `Bytes::new_empty_with_ptr(...)` (`bytes-1.12.2/src/bytes.rs:373-378`) holding **no owner**, so keeping zero-length `metadata: Bytes` alive does not retain an SHM borrow. Both behaviors are verified in `test_record_batch_clone_and_metadata_retain_loan`.

7. **Clean SHM teardown on normal exit (Linux evidence).**
   Captured immediately before and after `cargo test --locked -- --nocapture` on Ubuntu 24.04.5 LTS:
   - Before:
     ```text
     /dev/shm:
     total 4
     drwxrwxrwt  2 root        root          60 Dec 19 05:40 .
     drwxr-xr-x 11 root        root        2820 Dec 19 01:45 ..
     -rw-rw-rw-  1 antigravity antigravity   16 Dec 19 05:12 iox2_9204dd183d1c4d8e1ff592a30766ffa6765aa8b5_node.0_10_1.global_mgmt

     /tmp/iceoryx2/nodes:
     total 8
     drwxr-x--- 2 antigravity antigravity 4096 Dec 19 05:40 .
     drwxr-x--- 4 antigravity antigravity 4096 Dec 19 05:12 ..

     /tmp/iceoryx2/services:
     total 8
     drwxr-x--- 2 antigravity antigravity 4096 Dec 19 05:40 .
     drwxr-x--- 4 antigravity antigravity 4096 Dec 19 05:12 ..
     ```
   - After:
     ```text
     /dev/shm:
     total 4
     drwxrwxrwt  2 root        root          60 Dec 19 05:41 .
     drwxr-xr-x 11 root        root        2820 Dec 19 01:45 ..
     -rw-rw-rw-  1 antigravity antigravity   16 Dec 19 05:12 iox2_9204dd183d1c4d8e1ff592a30766ffa6765aa8b5_node.0_10_1.global_mgmt

     /tmp/iceoryx2/nodes:
     total 8
     drwxr-x--- 2 antigravity antigravity 4096 Dec 19 05:41 .
     drwxr-x--- 4 antigravity antigravity 4096 Dec 19 05:12 ..

     /tmp/iceoryx2/services:
     total 8
     drwxr-x--- 2 antigravity antigravity 4096 Dec 19 05:41 .
     drwxr-x--- 4 antigravity antigravity 4096 Dec 19 05:12 ..
     ```
   Only `iceoryx2`'s 16-byte `global_mgmt` segment persisted in `/dev/shm`; zero data segments, node files, or service files leaked.

---

## `unsafe` and Dependency Audit

### `unsafe` blocks and `unsafe impl`s

- **Direct `unsafe` in library code (`src/lib.rs`):** **0**
  - `#![forbid(unsafe_code)]` is enabled at the crate root of `src/lib.rs` and verified with `cargo rustc --locked --lib -- -F unsafe-code`.
- **External proc-macro-expanded `unsafe` in library code (`src/lib.rs`):** **1 derive macro (`#[derive(ZeroCopySend)]` on `EnvelopeHeader`)**
  - `iceoryx2::prelude::ZeroCopySend` (from `iceoryx2-bb-derive-macros 0.10.1`) expands to `unsafe impl ZeroCopySend for EnvelopeHeader` and `unsafe fn type_name() -> &'static str`.
  - Under `rustc 1.99.1`, `#![forbid(unsafe_code)]` permits `unsafe` emitted from an external proc-macro crate (the same mechanism Transect's `crates/transectpy` relies on for `pyo3`).
  - If even proc-macro-emitted `unsafe` were unacceptable, `iceoryx2-bb-elementary-traits 0.10.1` already provides `unsafe impl<T: ZeroCopySend, const N: usize> ZeroCopySend for [T; N]`, so `[u32; 4]` could serve as a raw `user_header` without invoking any derive macro.
- **Test-only `unsafe` in integration test (`tests/zero_copy_alloc.rs`):** **1 `unsafe impl GlobalAlloc` + 4 `unsafe` delegation blocks**
  - `tests/zero_copy_alloc.rs` installs a counting `#[global_allocator]` (`unsafe impl GlobalAlloc for CountingAllocator`) with 4 `unsafe` blocks forwarding `alloc`, `alloc_zeroed`, `dealloc`, and `realloc` to `std::alloc::System`. This `unsafe` exists solely to measure heap allocations during `decode_envelope` and is not part of library code.
- **Write-side `unsafe` trade-off noted:**
  - Using `publisher.loan_slice(loan_len)` avoids `unsafe` completely, at the cost of `iceoryx2` zero-initializing `loan_len` bytes before `StreamWriter` overwrites the Arrow IPC region.
  - Avoiding that redundant zero-fill via `publisher.loan_slice_uninit(loan_len)` would require **1 `unsafe` block** (`unsafe { sample.assume_init() }`) after manually initializing metadata, padding, Arrow IPC bytes, and trailing slack bytes.

### Dependencies beyond those named in the prompt

- **Direct dependencies beyond prompt list:** **0**
  - `Cargo.toml` lists only the six crates specified in the prompt: `arrow-array`, `arrow-buffer`, `arrow-ipc`, `arrow-schema`, `bytes`, `iceoryx2`.
- **Transitive dependency inventory (`Cargo.lock`):**
  - `Cargo.lock` contains **133 dependencies plus the root package** (`134` `[[package]]` entries total).
  - `iceoryx2-pal-posix 0.10.1` lists `bindgen 0.72.1` (pulling `clang-sys 1.9.1`, `cexpr`, etc.) and `cc 1.15.0` as unconditional `[build-dependencies]` because its `build.rs` has `use bindgen as _; use cc as _;`. However, `iceoryx2-pal-posix-0.10.1/build.rs:17-43` only runs `bindgen` for `target_os = "nto"` (QNX); Linux and macOS use `platform_binding = "libc"`, so neither `libclang` nor C headers are executed at build time on Linux or macOS (only the Rust build-dependency crates are compiled).

---

## Deviations from Prompt & API Differences in Locked Crates

1. **`subscriber_max_borrowed_samples(2)` on service builder (not subscriber builder):**
   The prompt wrote *"Configure the subscriber service with `max_borrowed_samples = 2`"*. In `iceoryx2 0.10.1`, this is `publish_subscribe::Builder::subscriber_max_borrowed_samples(2)` on the service builder (`PortFactorySubscriber` has only `buffer_size`, `history_request`, `name`, and `set_degradation_handler`). We also explicitly set `subscriber_max_buffer_size` and `enable_safe_overflow(false)` so queued samples are never silently overwritten.
2. **`arrow_ipc::reader::StreamDecoder` instead of `StreamReader` / `FileReader`:**
   In `arrow-ipc 60.2.0`, `StreamReader<R: Read>` copies bytes out of `std::io::Read` into a `Vec<u8>`. The zero-copy `arrow_buffer::Buffer`-native reader with `.with_require_alignment(true)` is `arrow_ipc::reader::StreamDecoder::new().with_require_alignment(true)` with `decode(&mut Buffer)`, factored into `production_stream_decoder()` so tests exercise the exact production decoder configuration.
3. **`EnvelopeHeader` trait bounds in `iceoryx2 0.10.1`:**
   `user_header::<EnvelopeHeader>()` and `Publisher::loan_slice()` require `Default + Debug + ZeroCopySend`, so `EnvelopeHeader` derives `Debug, Default, Clone, Copy, PartialEq, Eq, ZeroCopySend` and sets `#[type_name("p1_iceoryx2_arrow::EnvelopeHeader")]` for cross-process type-name stability.
4. **Two-pass write-side sizing (`CountingWriter`) + `loan_slice`:**
   To write uncompressed Arrow IPC directly into the loaned SHM slice without allocating an intermediate `Vec<u8>` copy of the payload (and without `unsafe`), `measure_arrow_ipc_len` first counts bytes via a no-op `Write` sink, then `publish_envelope` loans `meta_len + 63 + arrow_ipc_len` via `loan_slice` and writes directly into `&mut payload[arrow_offset..arrow_offset + arrow_ipc_len]`.
5. **Explicit `Config::default()` and `SignalHandlingMode::Disabled` on `NodeBuilder`:**
   Prevents `iceoryx2` from reading host-dependent `/etc/iceoryx2` config files (or emitting `No config file was loaded` warnings) and avoids installing process-wide POSIX signal handlers across parallel test threads.
6. **Additional tests beyond the two required tests:**
   Added 10 companion unit tests plus 1 integration test covering: publisher static-pool exhaustion and reuse (`test_publisher_pool_reclamation_on_next_loan`), `payload_alignment(64)` alignment + stride/segment cost (`test_payload_alignment_64_aligns_base_and_inflates_segment`), counting `#[global_allocator]` on a ~1.25 MiB batch (`tests/zero_copy_alloc.rs`), cross-thread `Send + 'static` reclamation, timeout-bounded cross-process OS IPC, negative misalignment rejection against `production_stream_decoder()` and `decode_envelope`, full metadata-length sweep `0..128`, non-64B-stride pool slot remainders, `RecordBatch::clone()` & nonempty/empty `metadata: Bytes` owner retention, `StreamDecoder` trailing-slack behavior, and round-trip smoke metrics.

---

## Verbatim Test Output

### Debug profile (`cargo test --locked -- --nocapture`)

Measured on Ubuntu 24.04.5 LTS / Linux 6.18.65 x86_64, Intel Xeon Platinum 8581C (4 cores, KVM container/VM), `rustc 1.99.1`, **debug** profile:

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.69s
     Running unittests src/lib.rs (target/debug/deps/p1_iceoryx2_arrow-f6792902c3b3fafa)

running 13 tests
test tests::cross_process_subscriber_helper ... ignored, invoked as a child process by test_cross_process_zero_copy_alignment_and_reclamation
[test_misaligned_offset_rejected_by_require_alignment] production_stream_decoder() rejected with: arrow error: Invalid argument error: Misaligned buffers[0] in array of type Int64, offset from expected alignment of 8 by 1; control require_alignment(false) heap-copied to 0x7f912c019100 outside SHM [0x7f91313f50c8..0x7f91313f5450); decode_envelope rejected mod-64==8 with: unaligned Arrow IPC start: shm_start=0x7f91313f50c8 + arrow_offset=64 has mod 64 == 8
test tests::test_misaligned_offset_rejected_by_require_alignment ... ok
[test_cross_thread_send_and_async_reclamation] RecordBatch sent across threads and reclaimed cleanly upon remote-thread drop
test tests::test_cross_thread_send_and_async_reclamation ... ok
[test_payload_alignment_64_aligns_base_and_inflates_segment] slice_len=1024 slots=8: all 8 align64 subscriber payload starts 64B-aligned; slot_stride: default=1088B align64=65600B ratio=60.3x, linux_dev_shm_bytes: default=8886 align64=525038 ratio=59.1x
test tests::test_payload_alignment_64_aligns_base_and_inflates_segment ... ok
[test_cross_process_zero_copy_alignment_and_reclamation] parent_pub_shm_base=0x7f91317520c8 (mod 64=8), CHILD_OK child_pid=36164 child_sub_shm_base=0x7fcb2b5650c8 (mod 64=8) child_col0=0x7fcb2b565300 (mod 64=0)
test tests::test_cross_process_zero_copy_alignment_and_reclamation ... ok
[test_pool_slots_with_non_64b_stride_alignment] 8 concurrent slots with initial_max_slice_len=1001 produced shm_start % 64=[8, 56, 40, 24, 8, 56, 40, 24], paddings=[43, 59, 11, 27, 43, 59, 11, 27]; all decoded zero-copy on 64B boundaries
[test_publisher_pool_reclamation_on_next_loan] 3-slot static pool hit LoanError::OutOfMemory with 2 held + 1 queued; after dropping batch 1 (pub_addr=0x7f91322100c8), next loan succeeded at identical pub_addr=0x7f91322100c8
test tests::test_pool_slots_with_non_64b_stride_alignment ... ok
test tests::test_publisher_pool_reclamation_on_next_loan ... ok
[test_record_batch_clone_and_metadata_retain_loan] verified owner retention across RecordBatch::clone() and nonempty metadata Bytes, and confirmed empty metadata Bytes holds no owner
test tests::test_record_batch_clone_and_metadata_retain_loan ... ok
[test_sample_lifetime_reclamation] verified ExceedsMaxBorrows at 2/2 live RecordBatches, immediate reclamation on drop, and clean decode of batches 3 & 4
[test_stream_decoder_trailing_slack_quirk] confirmed: with padding=56 and trailing_slack=7 bytes after EOS, draining unsliced [arrow_offset..] returns ArrowError::IpcError("Unexpected EOS")
test tests::test_sample_lifetime_reclamation ... ok
test tests::test_stream_decoder_trailing_slack_quirk ... ok
[test_zero_copy_pointer_and_alignment] pub_shm_base=0x7f913172c0c8 (mod 64=8), sub_shm=[0x7f91317220c8..0x7f913172241c) (len=852, mod 64=8), meta_len=13, padding=43, arrow_offset=56, arrow_ipc_len=776, col0_ptr=0x7f9131722300 (offset=568, mod 64=0)
test tests::test_zero_copy_pointer_and_alignment ... ok
[test_varying_metadata_lengths_0_to_127] all 128 meta lengths (all paddings 0..=63) decoded zero-copy with 64-byte aligned buffers (including null bitmaps); observed shm_start % 64 values: [8]
[test_roundtrip_smoke_metrics] profile=debug iters=200 rows_per_batch=1000 arrow_ipc_bytes=36552 total_ms=117.80 avg_us_per_roundtrip=589.0 ipc_throughput_mib_s=59.2
test tests::test_varying_metadata_lengths_0_to_127 ... ok
test tests::test_roundtrip_smoke_metrics ... ok

test result: ok. 12 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.33s

     Running tests/zero_copy_alloc.rs (target/debug/deps/zero_copy_alloc-de4f67162ac3a504)

running 1 test
[test_decode_one_mib_batch_allocates_no_payload_copy] profile=debug rows=32768 arrow_ipc_bytes=1311304 decode_alloc_calls=22 decode_alloc_bytes=1572 decode_realloc_calls=0 decode_realloc_bytes=0 decode_total_bytes=1572 (control_128k_bytes=131072)
test test_decode_one_mib_batch_allocates_no_payload_copy ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
```

### Release profile (`cargo test --locked --release -- --nocapture`)

Measured on Ubuntu 24.04.5 LTS / Linux 6.18.65 x86_64, Intel Xeon Platinum 8581C (4 cores, KVM container/VM), `rustc 1.99.1`, **release** profile:

```text
    Finished `release` profile [optimized] target(s) in 12.03s
     Running unittests src/lib.rs (target/release/deps/p1_iceoryx2_arrow-192c1b7bf4b7f388)

running 13 tests
test tests::cross_process_subscriber_helper ... ignored, invoked as a child process by test_cross_process_zero_copy_alignment_and_reclamation
[test_cross_thread_send_and_async_reclamation] RecordBatch sent across threads and reclaimed cleanly upon remote-thread drop
test tests::test_cross_thread_send_and_async_reclamation ... ok
[test_misaligned_offset_rejected_by_require_alignment] production_stream_decoder() rejected with: arrow error: Invalid argument error: Misaligned buffers[0] in array of type Int64, offset from expected alignment of 8 by 1; control require_alignment(false) heap-copied to 0x7fdacc019380 outside SHM [0x7fdad88f40c8..0x7fdad88f4450); decode_envelope rejected mod-64==8 with: unaligned Arrow IPC start: shm_start=0x7fdad88f40c8 + arrow_offset=64 has mod 64 == 8
test tests::test_misaligned_offset_rejected_by_require_alignment ... ok
[test_cross_process_zero_copy_alignment_and_reclamation] parent_pub_shm_base=0x7fdad88aa0c8 (mod 64=8), CHILD_OK child_pid=36869 child_sub_shm_base=0x7feb9d6c70c8 (mod 64=8) child_col0=0x7feb9d6c7300 (mod 64=0)
test tests::test_cross_process_zero_copy_alignment_and_reclamation ... ok
[test_payload_alignment_64_aligns_base_and_inflates_segment] slice_len=1024 slots=8: all 8 align64 subscriber payload starts 64B-aligned; slot_stride: default=1088B align64=65600B ratio=60.3x, linux_dev_shm_bytes: default=8886 align64=525038 ratio=59.1x
test tests::test_payload_alignment_64_aligns_base_and_inflates_segment ... ok
[test_publisher_pool_reclamation_on_next_loan] 3-slot static pool hit LoanError::OutOfMemory with 2 held + 1 queued; after dropping batch 1 (pub_addr=0x7fdad89090c8), next loan succeeded at identical pub_addr=0x7fdad89090c8
[test_pool_slots_with_non_64b_stride_alignment] 8 concurrent slots with initial_max_slice_len=1001 produced shm_start % 64=[8, 56, 40, 24, 8, 56, 40, 24], paddings=[43, 59, 11, 27, 43, 59, 11, 27]; all decoded zero-copy on 64B boundaries
test tests::test_publisher_pool_reclamation_on_next_loan ... ok
test tests::test_pool_slots_with_non_64b_stride_alignment ... ok
[test_record_batch_clone_and_metadata_retain_loan] verified owner retention across RecordBatch::clone() and nonempty metadata Bytes, and confirmed empty metadata Bytes holds no owner
test tests::test_record_batch_clone_and_metadata_retain_loan ... ok
[test_roundtrip_smoke_metrics] profile=release iters=200 rows_per_batch=1000 arrow_ipc_bytes=36552 total_ms=3.56 avg_us_per_roundtrip=17.8 ipc_throughput_mib_s=1957.0
test tests::test_roundtrip_smoke_metrics ... ok
[test_stream_decoder_trailing_slack_quirk] confirmed: with padding=56 and trailing_slack=7 bytes after EOS, draining unsliced [arrow_offset..] returns ArrowError::IpcError("Unexpected EOS")
test tests::test_stream_decoder_trailing_slack_quirk ... ok
[test_sample_lifetime_reclamation] verified ExceedsMaxBorrows at 2/2 live RecordBatches, immediate reclamation on drop, and clean decode of batches 3 & 4
test tests::test_sample_lifetime_reclamation ... ok
[test_varying_metadata_lengths_0_to_127] all 128 meta lengths (all paddings 0..=63) decoded zero-copy with 64-byte aligned buffers (including null bitmaps); observed shm_start % 64 values: [8]
test tests::test_varying_metadata_lengths_0_to_127 ... ok
[test_zero_copy_pointer_and_alignment] pub_shm_base=0x7fdad88fc0c8 (mod 64=8), sub_shm=[0x7fdad88f50c8..0x7fdad88f541c) (len=852, mod 64=8), meta_len=13, padding=43, arrow_offset=56, arrow_ipc_len=776, col0_ptr=0x7fdad88f5300 (offset=568, mod 64=0)
test tests::test_zero_copy_pointer_and_alignment ... ok

test result: ok. 12 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.22s

     Running tests/zero_copy_alloc.rs (target/release/deps/zero_copy_alloc-f6deafacab90c01e)

running 1 test
[test_decode_one_mib_batch_allocates_no_payload_copy] profile=release rows=32768 arrow_ipc_bytes=1311304 decode_alloc_calls=22 decode_alloc_bytes=1572 decode_realloc_calls=0 decode_realloc_bytes=0 decode_total_bytes=1572 (control_128k_bytes=131072)
test test_decode_one_mib_batch_allocates_no_payload_copy ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
```

### Additional Verification Summary (same Linux x86_64 machine)

- **Parallel repeatability:** 5 consecutive runs of `cargo test --locked --quiet` (default parallel test threads) all passed (`12` unit + `1` integration) in `0.27s–0.33s` (unit) + `0.06s` (integration) per run with zero collisions or flakiness.
- **Lint & formatting:** `cargo fmt --check`, `cargo clippy --locked --lib -- -D warnings`, and `cargo rustc --locked --lib -- -F unsafe-code` all exited `0`.
- **Smoke metrics (200 round-trips × 1,000 rows, 36,552 B Arrow IPC per batch, single-threaded, Ubuntu 24.04.5 LTS / Xeon 8581C 4-core VM):**
  - Debug: `589.0 µs/round-trip` (`59.2 MiB/s`)
  - Release: `17.8 µs/round-trip` (`1,957.0 MiB/s`), inclusive of `CountingWriter` pass, `loan_slice` zero-init, direct `StreamWriter` write, `iceoryx2` send/receive, zero-copy `StreamDecoder` decode, full `RecordBatch` / metadata / header equality checks, and pointer/alignment assertions.
- **1 MiB read-side allocation proof (`tests/zero_copy_alloc.rs`, same Linux x86_64 VM):**
  - Debug & Release: `1,572` total heap bytes (`22` allocs, `0` reallocs) during `decode_envelope` of a `1,311,304`-byte (~1.25 MiB) Arrow IPC batch (vs `131,072` bytes on the 128 KiB control allocation).

---

## What Could Not Be Tested

1. **macOS on Apple silicon (ARM64, 16 KiB pages, Darwin `shm_open` / `ShmFdTranslator` emulation):**
   This builder ran exclusively on x86_64 Linux. The manager reran the suite on macOS arm64: see "Manager's summary and local macOS verification" at the top.
2. **Multi-MiB write-side `loan_slice` zero-fill overhead vs `loan_slice_uninit`:**
   Tested payloads reached ~1.25 MiB for read-side allocation testing and 36.5 KiB for round-trip metrics. Comparing `loan_slice` pre-zeroing against `loan_slice_uninit` + `unsafe { assume_init() }` on multi-MiB payloads remains to be benchmarked if write-side zero-fill becomes a hotspot.
3. **Crash recovery and stale SHM cleanup:**
   Only clean process exits were tested; `SIGKILL` of a publisher/subscriber mid-borrow and `Node::cleanup_dead_nodes` recovery were outside P1 scope.
4. **Dictionary-encoded or compressed Arrow IPC batches:**
   The prompt specifies uncompressed Arrow IPC. Compressed IPC requires decompression allocation (breaking read-side zero-copy), and dictionary batches are retained in `StreamDecoder`'s internal dictionary map until the decoder is dropped.
5. **Cross-language consumers (Python / Node / DuckDB) holding `RecordBatch` lifetimes:**
   Out of scope for P1 (deferred to later prototypes).

---

## Review round 1

| ID | Finding | Verdict | Resolution |
|---|---|---|---|
| **R1** (high) | H3 conflated subscriber borrow release with publisher-pool reclamation: `Sample::drop` only pushes the offset to the completion queue and the publisher reclaims on its next loan/send (`iceoryx2` `src/port/details/sender.rs:472,522`). | **Valid** | Verified in `iceoryx2-0.10.1/src/port/details/sender.rs` (`deliver_offset` L398/407, `allocate` L473, `retrieve_returned_chunks` L522). Added `test_publisher_pool_reclamation_on_next_loan` with `AllocationStrategy::Static` and `override_sample_preallocation(\|_\| 3)`: holding 2 batches + queueing a 3rd makes a 4th loan fail with `LoanError::OutOfMemory`; dropping batch 1 allows the publisher's next loan to succeed at batch 1's exact publisher-side address (`0x7f91322100c8` debug / `0x7fdad89090c8` release). Reworded H3 to distinguish immediate subscriber borrow release from publisher-side reclamation on next loan/send. |
| **R2** (medium) | Negative alignment test constructed its own `StreamDecoder`, so flipping `decode_envelope` to `with_require_alignment(false)` would leave the test suite green. | **Valid** | Extracted `production_stream_decoder()` and `decode_ipc_buffer()` in `src/lib.rs`, used them in `decode_envelope()`, and updated `test_misaligned_offset_rejected_by_require_alignment` to run the rejecting case through `production_stream_decoder()` + `decode_ipc_buffer()` while keeping `with_require_alignment(false)` as the heap-copying control (and adding a 3rd sample with mod-64 == 8 rejected by `decode_envelope`'s 64-byte guard). |
| **R3** (medium) | `FINDINGS.md` claimed `iceoryx2-pal-posix` requires `libclang` and Xcode SDK headers via `bindgen` on Linux/macOS, whereas `build.rs` runs `bindgen` only on `target_os = "nto"` (QNX) and uses `libc` on Linux/macOS. | **Valid** | Confirmed in `iceoryx2-pal-posix-0.10.1/build.rs:17-43` and `Cargo.toml`. Dropped the `libclang` and Xcode-headers claims from the dependency audit and "What Could Not Be Tested"; kept the build-dependency inventory noting `bindgen 0.72.1`, `clang-sys 1.9.1`, and `cc 1.15.0` remain unconditional `[build-dependencies]` due to `use bindgen as _; use cc as _;` in `build.rs`. |
| **R4** (low) | `test_roundtrip_smoke_metrics` checked only `num_rows()` rather than full batch equality, metadata, and `schema_id`. | **Valid** | Updated `test_roundtrip_smoke_metrics` to assert `env.batch == batch`, `env.metadata.as_ref() == metadata`, `env.header.producer_id == 1`, and `env.header.schema_id == i as u32` on every iteration, and updated the quoted debug/release metrics accordingly. |
| **R5** (low) | Discovery 6 omitted that an empty `Bytes` slice holds no owner (`bytes.rs:373-378`) and referred to "same `Arc`" instead of the same underlying `Bytes` owner. | **Valid** | Confirmed in `bytes-1.12.2/src/bytes.rs:373-378`. Reworded Discovery 6 to specify **nonempty** `Bytes` slices and **same underlying `Bytes` owner**, and added a zero-length metadata (`b""`) assertion in `test_record_batch_clone_and_metadata_retain_loan` proving an empty `metadata: Bytes` holds no owner and does not block subsequent borrows. |
| **R6** (low) | Discovery 7's clean teardown claim had no quoted evidence. | **Valid** | Captured and quoted verbatim before/after `ls -la /tmp/iceoryx2/nodes /tmp/iceoryx2/services /dev/shm` output around `cargo test --locked -- --nocapture` in Discovery 7. |
| **R7** (low) | `test_cross_process_zero_copy_alignment_and_reclamation` could hang on stdout reads or `child.wait()`. | **Valid** | Bounded the `CHILD_READY` handshake, `CHILD_OK` completion read (via a stdout line-reader thread + `mpsc::Receiver::recv_timeout`), and `child.try_wait()` exit loop under a shared 10-second deadline that calls `child.kill()` and reaps the child on expiry. |
| **R8** | Discovery 2 did not label the `payload_alignment(64)` cost as read from source, did not clarify "64 bytes reserved per payload byte (headers excluded)", and lacked an empirical test/measurement. | **Valid** | Reworded Discovery 2 as read from `iceoryx2-0.10.1/src/service/static_config/message_type_details.rs:200-212` ("64 bytes per payload byte (headers excluded)"). Added `test_payload_alignment_64_aligns_base_and_inflates_segment` verifying all 8 held subscriber payload starts are 64-byte aligned under `payload_alignment(Alignment::new(64))` and measuring slot stride (`1,088 B` -> `65,600 B`, `60.3×`) and Linux `/dev/shm` `.data` segment size (`8,886 B` -> `525,038 B`, `59.1×`) for `slice_len = 1024`, `slots = 8`. |
| **R9** | Pointer containment alone does not prove zero read-side payload heap allocation; also `StreamDecoder` has a copying partial-body branch (`arrow-ipc` `src/reader/stream.rs:203`). | **Valid** | Added `tests/zero_copy_alloc.rs` with a lock-free counting `#[global_allocator]` (`unsafe impl GlobalAlloc`) decoding a `1,311,304`-byte (~1.25 MiB) batch and asserting `< 64 KiB` heap allocation during `decode_envelope` (measured `1,572 B` across `22` allocs / `0` reallocs in both debug and release, with a 128 KiB control allocation confirming the counter works). Recorded the test-only `unsafe impl GlobalAlloc` in the `unsafe` audit and documented `StreamDecoder`'s partial-body copying branch (`arrow-ipc-60.2.0/src/reader/stream.rs:203-219`) in H1 and Discovery 5. |
| **R10** | `Cargo.lock` count wording ("133 packages") was ambiguous vs total entries (`134`). | **Valid** | Updated the dependency audit to state **133 dependencies plus the root package** (`134` `[[package]]` entries in `Cargo.lock`). |
