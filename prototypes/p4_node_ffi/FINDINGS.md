# Prototype 4 Findings: TypeScript / Node.js Raw Arrow IPC Borrow (`napi-rs`)

## Measurement Environment

Every measured number in this report was captured on the following remote Linux host:

- **Host / OS**: Remote Linux container/VM (`devbox`, Ubuntu 24.04), kernel `Linux 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64 GNU/Linux`
- **CPU**: `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz`, 4 vCPUs (`x86_64`)
- **Host `arrow_buffer::alloc::ALIGNMENT`**: `128` bytes (`1 << 7` on `x86_64`; `64` bytes / `1 << 6` on `aarch64` such as Apple Silicon)
- **Toolchains**: Node.js `v22.23.5`, npm `12.2.2`, `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Key pinned versions**: `napi 3.17.0`, `napi-derive 3.8.0`, `napi-build 2.7.0`, `arrow-ipc 60.2.0`, `arrow-array 60.2.0`, `arrow-buffer 60.2.0`, `arrow-data 60.2.0`, `bytes 1.12.2`, `crossbeam-channel 0.5.17`, `@napi-rs/cli 3.12.0`, `apache-arrow 21.2.0`, `vitest 5.1.2`, `typescript 7.1.2`

---

## Hypothesis Verdicts

**Overall hypothesis verdict: `partly`**

The practical FFI architecture works cleanly — synchronous zero-intermediate-conversion `&[u8]` borrowing in `napi-rs`, single-allocation 64-byte-aligned framing into `bytes::Bytes`, zero-copy decoding in `arrow-rs` with `StreamDecoder::with_require_alignment(true)` for `Utf8`/`Float64`/`Int32`, ~14–51 µs publish latency at ~103 KB, and sub-millisecond p95 event-loop lag under backpressure all **held**. However, the framing-alignment portion is **partly** held because of two empirical facts uncovered during testing:

1. `apache-arrow` JS `21.2.0` aligns internal IPC message headers and record-batch body buffers to **8 bytes, not 64 bytes**.
2. `arrow-ipc 60.2.0`'s `.with_require_alignment(true)` validates **Rust native element alignment** (`4` bytes for `Int32`/`Utf8` offsets, `8` bytes for `Float64`/`Int64`, `16` bytes for `Decimal128`), **not** 64-byte SIMD alignment.

### Per-Claim Breakdown

| # | Sub-hypothesis | Verdict | Summary of Evidence (remote Linux `x86_64`, 4 vCPUs, Xeon 8581C) |
|---|---|---|---|
| 1 | Borrow JS-serialized Arrow IPC `Uint8Array` directly in `napi-rs` as `&[u8]` with zero intermediate JS conversions | **held** | `napi 3.17.0` implements `FromNapiValue for &[u8]` directly via `napi_get_typedarray_info`, including non-zero `byteOffset` subarray views (`byteOffset = 3` and `5`). |
| 2 | Single-allocation 64-byte-aligned framing (`[header + meta + 0..63 pad + arrowIpc]`) enables zero-copy `arrow-rs` decode with `.with_require_alignment(true)` and zero Rust re-serialization | **partly** | Framing puts the Arrow IPC slice start at `addr % 64 == 0` across all metadata lengths (`0, 1, 7, 31, 48, 49, 64, 65`) and every decoded `Utf8`/`Float64`/`Int32` array buffer points directly inside the framed `bytes::Bytes` allocation (`allBuffersInFrame = true`, exact cell-by-cell fidelity). **Caveat**: `apache-arrow` JS `21.2.0` pads internal IPC buffers to 8 bytes (`bufferMods64 = [0,0,32,32,32,24,24]`, `allBuffersMod8 = true`, `allBuffersMod64 = false`), and `arrow-rs` only checks element alignment (≤ 8 B for tested types, not 64 B). Types needing 16-byte alignment (e.g. `Decimal128`) are not guaranteed to pass `with_require_alignment(true)` from `apache-arrow` JS even with 64-byte outer framing. |
| 3 | Sub-millisecond JS call overhead for `tryPublishIpcBytes` at ~100 KB (copy counted) | **held** | Over 2,000 accepted calls at **103,344 bytes** (2,950 rows): **mean 23.6 µs**, **p50 13.8 µs**, **p95 51.0 µs**, **p99 87.0 µs**, **max 321.0 µs** (~0.014 ms p50, ~0.051 ms p95 — ~20× below 1 ms). Full-queue rejected calls (100 calls): **p95 1.09 µs**, **max 11.80 µs**. |
| 4 | Bounded event-loop lag and non-blocking backpressure while publishing 2,000 × ~100 KB batches concurrently with 5 ms `setInterval` sampling | **held** | Over 2,000 batches (**197.1 MiB** total) in **485.7 ms** with bounded capacity `16` and **381** backpressure rejections: `setInterval(5 ms)` recorded **96** samples with **p50 0.07 ms**, **p95 0.57 ms**, **max 0.97 ms**; dedicated Rust OS thread decoded and verified **2,000 / 2,000** batches (`zeroCopyAligned = 2000`, `errors = 0`). |

---

## Quoted Test Output (`npm ci && npm test`)

Captured on remote Linux (`devbox`, `Linux 6.18.65 x86_64`, Intel Xeon Platinum 8581C, 4 vCPUs, Node `v22.23.5`, npm `12.2.2`, `rustc 1.99.1`) after deleting `node_modules/`, `index.js`, `index.d.ts`, and `*.node` and running `npm ci && npm test`:

```text
added 110 packages, and audited 111 packages in 3s

19 packages are looking for funding
  run `npm fund` for details

found 0 vulnerabilities
npm notice run p4-node-ffi@0.1.0 test
npm notice run npm run build && npm run typecheck && vitest run
npm notice run p4-node-ffi@0.1.0 build
npm notice run napi build --platform --release --esm -- --locked
    Finished `release` profile [optimized] target(s) in 0.03s
npm notice run p4-node-ffi@0.1.0 typecheck
npm notice run tsc --noEmit

 RUN  v5.1.2 /home/antigravity/BiscuitBin/transect/prototypes/p4_node_ffi

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_js_arrow_to_rust_alignment_and_fidelity
[alignment] host arrow_buffer::alloc::ALIGNMENT=128 bytes, fidelity IPC payload=896 bytes
[alignment] case="1-byte odd" metaLen=1 pad=47 arrowSliceMod64=0 allInFrame=true allMod8=true allMod64=false checkedBuffers=7 bufferMods64=[0,0,32,32,32,24,24] zeroCopyAligned=true
[alignment] case="7-byte odd" metaLen=7 pad=41 arrowSliceMod64=0 allInFrame=true allMod8=true allMod64=false checkedBuffers=7 bufferMods64=[0,0,32,32,32,24,24] zeroCopyAligned=true
[alignment] case="31-byte odd" metaLen=31 pad=17 arrowSliceMod64=0 allInFrame=true allMod8=true allMod64=false checkedBuffers=7 bufferMods64=[0,0,32,32,32,24,24] zeroCopyAligned=true
[alignment] case="0-byte empty" metaLen=0 pad=48 arrowSliceMod64=0 allInFrame=true allMod8=true allMod64=false checkedBuffers=7 bufferMods64=[0,0,32,32,32,24,24] zeroCopyAligned=true
[alignment] case="48-byte exact boundary" metaLen=48 pad=0 arrowSliceMod64=0 allInFrame=true allMod8=true allMod64=false checkedBuffers=7 bufferMods64=[0,0,32,32,32,24,24] zeroCopyAligned=true
[alignment] case="49-byte max padding (63)" metaLen=49 pad=63 arrowSliceMod64=0 allInFrame=true allMod8=true allMod64=false checkedBuffers=7 bufferMods64=[0,0,32,32,32,24,24] zeroCopyAligned=true
[alignment] case="64-byte" metaLen=64 pad=48 arrowSliceMod64=0 allInFrame=true allMod8=true allMod64=false checkedBuffers=7 bufferMods64=[0,0,32,32,32,24,24] zeroCopyAligned=true
[alignment] case="65-byte" metaLen=65 pad=47 arrowSliceMod64=0 allInFrame=true allMod8=true allMod64=false checkedBuffers=7 bufferMods64=[0,0,32,32,32,24,24] zeroCopyAligned=true

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_negative_control_misaligned_ipc_fails_alignment_check
[negative-control +1B, requireAlignment=true] error="arrow-rs StreamDecoder error: Invalid argument error: Misaligned buffers[0] in array of type Utf8, offset from expected alignment of 4 by 1"
[negative-control +4B, requireAlignment=true] error="arrow-rs StreamDecoder error: Invalid argument error: Misaligned buffers[0] in array of type Float64, offset from expected alignment of 8 by 4"
[negative-control +1B, requireAlignment=false] arrowSliceMod64=1 allInFrame=false checkedBuffers=7 zeroCopyAligned=false
[negative-control +8B, requireAlignment=true] arrowSliceMod64=8 allInFrame=true allMod8=true allMod64=false zeroCopyAligned=false

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_publish_call_overhead_at_100kb
[publish-latency] calls=2000 payloadBytes=103344 rows=2950 mean=23.6us p50=13.8us p95=51.0us p99=87.0us max=321.0us (bounds: p50<0.5ms, p95<1ms, max<25ms)

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_backpressure_and_event_loop_lag
[backpressure-full] cap=8 rejectedCalls=100 p95=1.09us max=11.80us

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_backpressure_and_event_loop_lag
[event-loop-lag] published=2000 payloadBytes=103344 totalMB=197.1 elapsed=485.7ms backpressureRejects=381 lagSamples=96 lagP50=0.07ms lagP95=0.57ms lagMax=0.97ms (bounds: p95<15ms, max<50ms)
[event-loop-lag] under-load publish p50=10.1us p95=30.6us max=71.2us | mainThread=ThreadId(6) consumerThread="p4-loopback-consumer"(ThreadId(7)) decoded=2000 zeroCopyAligned=2000 allMod8=2000 allMod64=0 errors=0

  ✓ tests/ipc.test.ts (4 tests) 651ms
    ✓ Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment (4)
      ✓ test_backpressure_and_event_loop_lag 498ms

 Test Files  1 passed (1)
      Tests  4 passed (4)
   Start at  05:14:17
   Duration  988ms (tests 76%, transform 14%, import 10%)
```

---

## Alignment & Zero-Copy Analysis

### How `zeroCopyAligned` Is Computed (Never a Constant)

In `src/lib.rs` (`decode_and_verify_frame`), after popping `frame: bytes::Bytes` from the channel and slicing `arrow_bytes = frame.slice(arrow_offset..arrow_offset + arrow_len)`:

```rust
let zero_copy_aligned = buffer_preserved_ptr
    && arrow_slice_mod64 == 0
    && stats.checked_buffers > 0
    && stats.all_in_frame;
```

Where:
- `buffer_preserved_ptr`: checks `arrow_buf.as_ptr() as usize == arrow_bytes.as_ptr() as usize` and that `[arrow_start, arrow_end]` lies within `[frame_start, frame_end]`.
- `arrow_slice_mod64 == 0`: checks `(arrow_bytes.as_ptr() as usize) % 64 == 0` on the real memory address.
- `stats.checked_buffers > 0`: guarantees at least one non-empty Arrow buffer was inspected (so empty batches cannot pass vacuously).
- `stats.all_in_frame`: walks every decoded `RecordBatch`, every column `ArrayData` (recursively across `child_data()`), every non-empty `nulls()` validity bitmap, and every non-empty `buffers()` entry, asserting `ptr >= arrow_start && ptr + len <= arrow_end`.

### What `zeroCopyAligned === true` Proves — and What It Does NOT Prove

- **What it proves:**
  1. The framed Arrow IPC slice starts on an exact 64-byte memory address (`addr % 64 == 0`), regardless of metadata length or JS `Uint8Array.byteOffset`.
  2. `bytes::Bytes -> arrow_buffer::Buffer` ownership conversion and `StreamDecoder::decode` performed **zero buffer copies**: every decoded Arrow array buffer and null validity bitmap points directly into the framed `bytes::Bytes` allocation.
  3. `arrow-rs` accepted every buffer under `.with_require_alignment(true)` without error or reallocation.
- **What it does NOT prove:**
  1. It does **not** prove 64-byte alignment of every *individual* array buffer inside the Arrow IPC body. Inspection of `apache-arrow` `21.2.0` (`node_modules/apache-arrow/ipc/writer.mjs:180` `_writeMessage(message, alignment = 8)` and `visitor/vectorassembler.mjs:86` `(values.byteLength + 7) & ~7`) confirms `apache-arrow` JS pads IPC messages and body buffers to **8 bytes**, not 64 bytes. Empirically, `bufferMods64 = [0, 0, 32, 32, 32, 24, 24]`, so `allBuffersMod8 = true` while `allBuffersMod64 = false`.
  2. It does **not** prove zero copy across the JS/V8-to-Rust boundary. By design, `tryPublishIpcBytes` borrows V8's `Uint8Array` as `&[u8]` and performs **one** copy into the Rust-owned aligned `MutableBuffer` so V8 can immediately reclaim or mutate the `Uint8Array` after the synchronous call returns.
  3. It does **not** prove that `arrow-rs`'s `with_require_alignment(true)` enforces 64-byte alignment (see Negative Control 4 below).

### Negative Controls and What `arrow-rs` Really Requires

Four negative controls run the exact same fidelity payload through `tryPublishMisalignedIpcBytes` and `verifyNextBatch`:

1. **`+1B` misalignment, `requireAlignment = true`**: **Fails** with `arrow-rs StreamDecoder error: Invalid argument error: Misaligned buffers[0] in array of type Utf8, offset from expected alignment of 4 by 1`. Proves `with_require_alignment(true)` catches odd offsets.
2. **`+4B` misalignment, `requireAlignment = true`**: **Fails** with `arrow-rs StreamDecoder error: Invalid argument error: Misaligned buffers[0] in array of type Float64, offset from expected alignment of 8 by 4`. Proves `Utf8` offsets (align 4) passed at `+4B` and `Float64` (align 8) failed.
3. **`+1B` misalignment, `requireAlignment = false`**: **Succeeds**, with `arrowSliceMod64 = 1`, `allBuffersInFrame = false`, `zeroCopyAligned = false`. Proves that when `arrow-rs` falls back to `align_buffers()` and copies misaligned buffers onto the heap, our `allBuffersInFrame` pointer-range check detects the copy.
4. **`+8B` misalignment, `requireAlignment = true`**: **Succeeds in `arrow-rs`** (`allBuffersInFrame = true`, `allBuffersMod8 = true`, `allBuffersMod64 = false`), while `arrowSliceMod64 = 8` causes our computed `zeroCopyAligned` to report **`false`**.

**What `arrow-rs` (`arrow-ipc 60.2.0` / `arrow-data 60.2.0`) really requires:** `ArrayData::validate` checks `BufferSpec::FixedWidth { alignment }` — i.e., **Rust's native element alignment** (`4` for `Int32` and `Utf8` offsets, `8` for `Float64` / `Int64` / `LargeUtf8`, `16` for `Decimal128`, `1` for `Utf8` byte payloads and bitmaps). Because `apache-arrow` JS pads body buffers to 8 bytes:
- 64-byte (or even 8-byte) outer framing makes every `<= 8`-byte-aligned type decode zero-copy with `with_require_alignment(true)`.
- **Product risk**: Any 16-byte-aligned type (`Decimal128`, `IntervalMonthDayNano`) serialized by `apache-arrow` JS can land at `offset % 16 == 8` even when the outer IPC slice starts on a 64-byte boundary, which would fail `with_require_alignment(true)`. If Transect ever supports 16-byte-aligned Arrow types from JS, either the JS writer must pad to ≥ 16/64 bytes or Rust must permit `align_buffers` fallback for those buffers.

---

## Latency, Backpressure, Threading, and Asserted Bounds

### Per-Call `tryPublishIpcBytes` Latency (~100 KB, Copy Counted)

Measured on remote Linux (`devbox`, Intel Xeon Platinum 8581C, 4 vCPUs, Node `v22.23.5`) across 2,000 accepted calls (after 100 warmup calls) at `payloadBytes = 103,344` (`2,950` rows of nullable `Utf8`, `Float64`, `Int32`) with full single-allocation 64-byte framing and copy counted:

- **mean**: `23.6 µs` (`0.024 ms`)
- **p50**: `13.8 µs` (`0.014 ms`) — **asserted bound**: `< 0.5 ms`
- **p95**: `51.0 µs` (`0.051 ms`) — **asserted bound**: `< 1.0 ms` (directly asserts the hypothesis's sub-millisecond claim)
- **p99**: `87.0 µs` (`0.087 ms`)
- **max**: `321.0 µs` (`0.321 ms`) — **asserted bound**: `< 25.0 ms` (leaves headroom for occasional OS preemption, page faults, or V8 GC pauses on shared containers and across macOS/Linux hosts while still catching multi-tens-of-milliseconds stalls)

Rejected calls against a full bounded queue (`capacity = 8`, 100 calls) returned `false` in **p95 `1.09 µs`**, **max `11.80 µs`** because `tryPublishIpcBytes` short-circuits via `self.tx.is_full()` before allocating a 100 KB buffer (while still handling `TrySendError::Full` if a concurrent race occurs).

### Consumer Thread Choice and Event-Loop Lag

- **Which thread the consumer runs on and why**: The background consumer runs on a **dedicated Rust OS thread** spawned via `std::thread::Builder::new().name("p4-loopback-consumer").spawn(...)` (verified in test output: `mainThread=ThreadId(6)` vs `consumerThread="p4-loopback-consumer"(ThreadId(7))`).
  - It is **not** run on the Node.js V8/libuv main thread (which would directly compete with JS execution and cause event-loop lag).
  - It is **not** run on libuv's shared threadpool (`napi::Task` / `UV_THREADPOOL_SIZE = 4`), because a long-lived blocking `crossbeam_channel::Receiver::recv_timeout` loop would pin one of Node's shared I/O worker threads (`fs`, `dns`, `crypto`, `zlib`).
- **Backpressure and yielding behavior**:
  - In `test_backpressure_and_event_loop_lag`, the bounded queue has capacity `16` and the consumer decodes every batch with `StreamDecoder::with_require_alignment(true)` plus a `150 µs` simulated downstream flush delay so backpressure genuinely triggers (`backpressureRejects = 381` over `2,000` batches).
  - JS publishes bursts capped at `4` batches per event-loop turn, yielding via `setImmediate` between accepted bursts and `setTimeout(..., 1)` on backpressure.
  - Note from an earlier run before adding the 1 ms backoff: yielding with `setImmediate` on backpressure also kept timers responsive (`lagP95 = 0.12 ms`, `lagMax = 0.76 ms`), but spun through `289,097` rejected `setImmediate` retries in `484.7 ms`, burning one core. Switching backpressure retries to `setTimeout(..., 1)` reduced rejections to `381` while keeping total wall time (`485.7 ms`) and timer lag (`lagP95 = 0.57 ms`, `lagMax = 0.97 ms` over `96` samples) nearly unchanged.
- **Asserted event-loop lag bounds**:
  - **p95 `< 15.0 ms`**: proves `setInterval(5 ms)` stays well within typical interactive/heartbeat budgets and V8 is not stalled by FFI calls, while tolerating host timer coalescing across Linux containers and macOS (`5 ms` timers on macOS can see ~1–5 ms OS coalescing jitter).
  - **max `< 50.0 ms`**: proves no deadlock or unbounded stall occurs under sustained 197.1 MiB backpressure load while tolerating single-tick OS scheduler jitter.

---

## `unsafe` and Strict Product-Crate Compatibility Audit

Because `BiscuitBin/transect` enforces strict workspace lints (including `unsafe_code = "forbid"`, `clippy::pedantic`, `indexing_slicing`, `integer_division_remainder_used`, `exhaustive_structs`, and `disallowed_macros`), we audited `prototypes/p4_node_ffi` against those rules:

1. **Hand-written `unsafe` blocks in `src/lib.rs`**: **0**. All low-level operations stay behind safe crate abstractions:
   - JS `Uint8Array` borrowing: `napi 3.17.0` (`FromNapiValue for &[u8]`)
   - 64-byte+ aligned allocation: `arrow_buffer::MutableBuffer::try_with_capacity` (`ALIGNMENT` is `128` on `x86_64`, `64` on `aarch64`)
   - Zero-copy ownership transfer: `Buffer::from(MutableBuffer)` -> `bytes::Bytes::from(Buffer)` -> `Buffer::from(bytes::Bytes)`
2. **CRITICAL — `#![forbid(unsafe_code)]` (`-F unsafe-code`) FAILS with `napi-derive 3.8.0`**:
   - Running `cargo rustc -- -F unsafe-code` fails with **12 errors** of `error[E0453]: allow(unsafe_code) incompatible with previous forbid` on every `#[napi]` attribute, originating from `$crate::__ctor_parse_impl` (`napi-derive 3.8.0` / `ctor 1.0.15`).
   - Running `cargo rustc -- -D unsafe-code` (`#![deny(unsafe_code)]`) **passes cleanly with 0 warnings/errors**.
   - **Implication for `BiscuitBin/transect`**: Unlike `pyo3` in `crates/transectpy`, a future Node binding crate cannot inherit `workspace.lints.rust.unsafe_code = "forbid"` unchanged; it would require a crate-level override to `unsafe_code = "deny"` (backed by a decision record) while keeping `unsafe_code = "forbid"` in `libtransect` and `transect`.
3. **Other strict `transect` clippy lints triggered in this throwaway spike** (all straightforward to avoid in a product crate except macro-generated struct attributes):
   - `clippy::indexing_slicing` (14 indexing + 2 slicing sites on the 16-byte header / column arrays — replaceable with `.get(..)`).
   - `clippy::integer_division_remainder_used` / `arithmetic_side_effects` (9 sites using `%` for alignment math — replaceable with `.checked_rem()` or `& 63`).
   - `clippy::disallowed_macros` (`debug_assert!` in `frame_ipc_bytes` — replaceable with fallible `Result` checks).
   - `clippy::exhaustive_structs` (`#[napi(object)]` structs used as JS object shapes cannot trivially carry `#[non_exhaustive]` if constructed from JS; output-only result structs should be checked if adopted).
   - Standard pedantic lints (`cast_possible_truncation`, `missing_errors_doc`, `must_use_candidate`, `too_many_lines`, `excessive_nesting`, `struct_excessive_bools`, `manual_is_multiple_of`).

---

## Deviations from Prompt & Reversible Assumptions

1. **`StreamDecoder` instead of `StreamReader`**: The prompt mentioned `StreamReader / StreamDecoder` with `.with_require_alignment(true)`. In `arrow-ipc 60.2.0`, `StreamReader<R: Read>` has **no** `with_require_alignment` method because it reads from `std::io::Read` into newly allocated `MutableBuffer`s (always copying). `StreamDecoder` takes `&mut arrow_buffer::Buffer` (converted zero-copy from `bytes::Bytes`), exposes `.with_require_alignment(true)`, and slices record-batch bodies zero-copy.
2. **Direct `arrow-data = "60.2.0"` dependency**: Added alongside `arrow-array`, `arrow-buffer`, and `arrow-ipc` so `inspect_array_data` can name `arrow_data::ArrayData` returned by `Array::to_data()`. Already present transitively in `Cargo.lock` (adds zero extra crates).
3. **Required `napi-build = "2.7.0"` build dependency**: Added in `[build-dependencies]` with `build.rs` calling `napi_build::setup()` (required for macOS linker flags and cross-platform napi-rs builds).
4. **Class-scoped `MockQueue` API + test helpers**: Exposed `tryPublishIpcBytes` and `verifyNextBatch` as methods on `MockQueue` (rather than module-level globals) so tests have isolated bounded queues with different capacities; added `tryPublishMisalignedIpcBytes`, `startConsumer`, `stopConsumer`, `len`, `capacity`, `isFull`, `isEmpty`, `arrowBufferAlignment`, and `currentThreadId` for non-vacuous negative controls and thread/alignment observability.
5. **Fast-path full-queue check**: `tryPublishIpcBytes` checks `self.tx.is_full()` before allocating a 100 KB frame (still handling `TrySendError::Full` on race), avoiding wasted heap churn under sustained backpressure. Reversible in one line if callers ever wanted full allocation cost measured even on full queues.
6. **Generated JS/TS bindings gitignored**: `index.js`, `index.d.ts`, and `*.node` are generated by `npm run build` (`napi build --platform --release --esm -- --locked`) during `npm test` and listed in `prototypes/p4_node_ffi/.gitignore` so running `npm ci && npm test` on macOS Apple Silicon never dirties the worktree.
7. **Consumer pacing (`150 µs`) and 1 ms backpressure backoff**: Used in `test_backpressure_and_event_loop_lag` so bounded-queue backpressure reliably exercises `tryPublishIpcBytes === false` and produces ~95 `setInterval(5 ms)` samples without burning a full CPU core.

---

## What Could Not Be Tested

- **macOS on Apple Silicon (`aarch64-apple-darwin`, Node 26, npm 11)**: This builder ran on remote Linux `x86_64` (Node `v22.23.5`, npm `12.2.2`), where `arrow_buffer::alloc::ALIGNMENT` is `128` rather than `64`. `package-lock.json` (`lockfileVersion: 3`) was verified to include `darwin-arm64` optional dependencies (`@typescript/typescript-darwin-arm64`, `@rolldown/binding-darwin-arm64`, `@napi-rs/*-darwin-arm64`, `lightningcss-darwin-arm64`), and `package.json` configures `aarch64-apple-darwin` in `napi.targets`, ready for manager verification on macOS.
- **`@uwdata/flechette`**: Only `apache-arrow 21.2.0` was tested; `@uwdata/flechette`'s IPC buffer alignment (8-byte vs 64-byte) was not measured.
- **16-byte-aligned Arrow types and compressed/dictionary IPC streams**: `Decimal128`, `IntervalMonthDayNano`, dictionary batches, and `LZ4`/`ZSTD` compressed IPC streams were not tested. As noted above, `Decimal128` from `apache-arrow` JS is expected to risk `with_require_alignment(true)` rejection due to 8-byte internal padding.
- **Node.js `worker_threads` concurrency**: Multiple JS worker threads publishing into one shared `MockQueue` concurrently were not benchmarked.
- **Real downstream I/O / DuckDB sink**: Replaced by the embedded `crossbeam-channel` + `StreamDecoder` loopback per the prototype scope.
