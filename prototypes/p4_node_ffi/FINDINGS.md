# Prototype 4 Findings: TypeScript / Node.js Raw Arrow IPC Borrow (`napi-rs`)

## Manager's summary: verdicts, with local macOS beside remote Linux

This section was written by the manager after rerunning everything locally. The sections after it are the builder's, and their numbers are remote Linux only.

Labels used here:

- **measured (remote Linux)**: the builder's run, quoted below. Ubuntu 24.04 container, `x86_64`, Intel Xeon Platinum 8581C, 4 vCPUs, Node 22.23.5, npm 12.2.2, Rust 1.99.1.
- **measured (local macOS)**: the manager's runs. macOS (Darwin 25.4.0), `arm64`, Apple M5 Pro, 18 cores, Node 26.5.1, npm 11.17.0, Rust 1.99.1. Ranges are over six runs of `npm test` at `165037f`; all six passed 7 of 7.
- **read**: taken from the source of a dependency, not measured.
- **builder-reported**: a number the builder states with no quoted output; not rerun.

### The result in one paragraph

Padding the frame so the Arrow IPC slice starts on a 64-byte address is neither necessary nor sufficient for `arrow-rs` to decode it in place with `with_require_alignment(true)`. It is not necessary: a slice starting 8 bytes past a 64-byte boundary decodes strictly and in place for `Utf8`, `Float64` and `Int32` (measured, both machines). It is not sufficient: a `Decimal128` column written by apache-arrow JS is rejected in 8 of 27 table shapes although the slice starts on a 64-byte address (measured, both machines, identical counts). The reason is that `arrow-rs` checks each buffer against the alignment of its Rust element type (4, 8 or 16), not against 64 (read, and measured from its error messages), while apache-arrow JS pads inside the stream to 8 (read, and measured from the buffer addresses). The borrow, the single payload copy, the call cost at 100 KB and the publish path's effect on the event loop all held. Shutting the consumer down did not: it blocks the JS thread.

### Verdict for each claim

| Claim of the hypothesis | Verdict | measured (remote Linux) | measured (local macOS, six runs) |
|---|---|---|---|
| 1. A JS `Uint8Array` is borrowed as `&[u8]` with no intermediate conversion | **Held, with a soundness hole to close.** That napi borrows rather than copies is *read* (`napi-3.17.0/src/bindgen_runtime/js_values/arraybuffer.rs:1507`); no test here could tell a borrow from a copy inside napi. | napi's own `&[u8]` accepts a view over a `SharedArrayBuffer`; the prototype's guard rejects it, and rejects a detached buffer, `Uint8ClampedArray` and `Int8Array`; a Node `Buffer` is accepted. Overwriting both JS buffers after the call leaves Rust's data intact. | The same, in every run. |
| 2. One copy into a 64-byte-aligned frame lets `arrow-rs` decode strictly with no re-encoding | **Partly.** Held for `Utf8`, `Float64`, `Int32` and one dictionary-encoded `Utf8` column. **False for `Decimal128`.** The 64-byte alignment itself does no work. | Slice at address mod 64 = 0 for metadata lengths 0, 1, 7, 31, 48, 49, 64, 65; every retained buffer inside the frame; buffer addresses mod 64 are `[0,0,32,32,32,24,24]`. `Decimal128`: 19 pass, 8 fail of 27. Host `ALIGNMENT` is 128. | Identical: same padding, same buffer residues, same 19 pass and 8 fail of 27. Host `ALIGNMENT` is 64. |
| 3. Sub-millisecond call overhead at about 100 KB, copy counted | **Held as a p95, not as a bound on every call.** | 103,344 bytes. Cold (every frame kept): p50 46.4 µs, p95 429.2 µs, max 1,105 µs, 1 of 2,000 over 1 ms. Warm: p50 14.2 µs, p95 23.4 µs, max 348 µs. With the consumer running: p50 10.2 µs, p95 31.1 µs, max 184 µs. | Cold: p50 7.5–10.9 µs, p95 16.1–262.3 µs, max 55 µs–13.1 ms, 0–21 of 2,000 over 1 ms. Warm: p50 1.5–1.8 µs, p95 1.8–13.6 µs, max 12.3–251 µs, none over 1 ms. With the consumer running: p50 1.5–2.2 µs, p95 3.1–10.8 µs, max 8.9–81.6 µs. |
| 4. A full queue returns `false` at once, and event-loop lag stays bounded under backpressure | **Partly.** The publish path held. The shutdown path blocks the JS thread. | Rejection on a full queue: p95 1.80 µs, max 3.98 µs. 2,000 batches, 197.1 MiB, queue of 16, sampled through shutdown: lag p95 0.42 ms, max 1.57 ms. Stopping the consumer while it works on one slow frame blocks the JS thread for 87.3 ms. | Rejection: p95 0.42–0.71 µs, max 0.83–11.2 µs. Lag p95 0.89–1.05 ms, max 0.92–2.59 ms. The same stop blocks for 88.9–93.1 ms. |

No test passes on one machine and fails on the other. The local machine is roughly four to nine times faster for a 100 KB call.

### What the local runs add to, or correct in, the builder's sections

1. **An 8-byte shift flips every `Decimal128` shape** (measured, local macOS, manager's scratch script, not committed). With the same 27 tables as the committed test, each one decodes strictly at exactly one of the two starts: 19 only when the slice starts at address mod 16 = 0, and the other 8 only when it starts at mod 16 = 8; none at both, none at neither. So the builder's phrase that the failure holds "regardless of" outer padding is too strong. What is true: no fixed outer alignment works for every payload, because the residue a payload needs depends on its own layout (column order, field names, row count). A table with two such columns needing different residues would decode at neither; that is inferred, not tested.
2. **12 of 27 against 8 of 27.** `reviews/round-1.md` reports 12 of 27 failing. That was the manager's first scratch script, which used a different column name, different leading values and different null positions. The committed test gives 8 of 27 on both machines. It is the same effect; the count depends on the tables chosen.
3. **The size sweep's "cold" column is not cold at 100 KB and 1 MB.** Locally cold equals warm there (100 KB: p50 1.5–1.8 µs against 1.4–1.5 µs; 1 MB: p50 12.5–15.8 µs against 12.3–14.8 µs), because the sweep runs after the 2,000-frame test has freed its memory to the allocator. The builder notes the same for 100 KB on Linux. The only cold 100 KB figures are those of the dedicated cold test in the table above. That sub-millisecond calls hold cold at 1 MB is therefore not established on either machine. At 8 MB the sweep has 16 calls, so its p95 is its maximum: local cold p50 0.71–1.41 ms with a worst call of 0.91–17.0 ms, warm p50 121–176 µs.
4. **Cold calls are not bounded by 1 ms.** In two of the six local runs more than ten of the 2,000 cold calls exceeded 1 ms (13 and 21), and the worst call took 13.1 ms. The test asserts p95 under 1 ms and a maximum under 25 ms, and that is all it shows. On remote Linux the margin on the cold p95 is thin (429 µs measured, and a builder-reported p50 as high as 386.8 µs in other runs), so that assertion may fail there on a loaded host. It did not fail in any run seen.
5. **The burst sweep does not show what bounds the lag.** Lag is flat across burst limits of 1, 4, 64 and "until full" on both machines (local p95 0.75–1.13 ms in 22 of the 24 sweep runs; the other two, 2.64 ms and 3.96 ms, follow no burst limit). With a queue of 16 and a call that takes microseconds, no burst can run for long whatever the limit. The builder's statement that the caller's burst and yield policy bounds the lag, with its formula, is inferred. What was shown: a caller that yields, a queue of 16, 100 KB payloads. What was not: a caller that does not yield, a larger queue, or payloads of megabytes, where a single call already costs about a millisecond.
6. **Local lag differs between commits, unexplained.** One local run at `a4b0e36` gave lag p95 0.28 ms and max 1.21 ms; six at `165037f` gave p95 0.89–1.05 ms, before and after the shutdown is included. The median stays at 0.00–0.02 ms. The cause was not investigated.
7. **Counts under the `unsafe` lint, local.** At `a4b0e36`, before the `SharedArrayBuffer` guard, the crate had no `unsafe` of its own, compiled with `-D unsafe-code`, and failed with `-F unsafe-code` on the `#[napi]` expansion alone (12 errors). At `165037f`, `-D unsafe-code` fails on the guard's 7 sites (2 `unsafe` methods, 5 blocks), and `-F unsafe-code` shows 14 distinct sites, those 7 and 7 `E0453` errors (one on each of the five exported functions, the class and its `impl` block; none on the four `#[napi(object)]` structs), while rustc's total reads 28, which was not explained. The builder reports 15 on Linux. The conclusion is the same on either count: a Node binding built on napi-rs cannot compile under `unsafe_code = "forbid"`, which the repository's workspace sets, and closing the shared-memory hole takes hand-written `unsafe` unless napi changes upstream.
8. **Before round 1, `npm test` printed no measurements here.** vitest 5.1.2 chose a quiet reporter because the manager's shell sets `AI_AGENT` and `CLAUDECODE`. Fixed at `9226637`; every run quoted here printed them.
9. **Builder-reported, not rerun:** the range of cold p50 "across runs" (46.4–386.8 µs), the 289,097 `setImmediate` retries of an earlier run, and the clippy lint counts.
10. **The independent timing check** (measured, local macOS, manager's scratch script at `a4b0e36`): publishing 103,344 bytes into a queue that keeps every frame took a mean of 8.3–41.8 µs a call over four batches in two processes, and an 8-byte payload about 0.22–0.24 µs a call. This is consistent with the cold test and puts the cost of crossing into Rust, allocating and sending at about a quarter of a microsecond.

### Review

A read-only Codex reviewer (`gpt-6-astra`) and the manager reviewed the prototype at `da4b454`. No test was found vacuous; nine findings said a claim was stronger than its evidence or a case was untested. They are in `reviews/round-1.md` as R1 to R7, and the builder's dispositions are under "Review round 1" at the end of this file. The manager read the whole of the round-1 change and reran it; no second independent reviewer read it.

### Still unknown

- Whether `@uwdata/flechette` pads inside the stream to 8 or to more. Untested.
- Any transport out of the process. The alignment is a property of the address the frame lands at, so a real ring, socket or mapped file must give the receiver's buffer the residue the payload needs.
- `Utf8View` and `BinaryView` (16-byte alignment, read), dictionary deltas, compressed streams (the `lz4` and `zstd` features are off), and a table with two 16-byte-aligned columns.
- A cold call at 1 MB, a caller that does not yield, and several JS worker threads publishing to one queue.
- What an asynchronous shutdown costs. The prototype only shows that the synchronous one blocks.
- Windows, Linux on `arm64` and macOS on `x86_64`.

### Local test output (measured, local macOS)

`npm ci && npm test` in `prototypes/p4_node_ffi/` at `165037f`, the first of the six runs, with the compiler's per-crate lines removed. Commits after `165037f` change Markdown only.

```text
$ npm ci

found 0 vulnerabilities
npm warn allow-scripts 1 package has install scripts not yet covered by allowScripts:
npm warn allow-scripts   fsevents@2.3.3 (install: (install scripts present))
npm warn allow-scripts
npm warn allow-scripts Run `npm approve-scripts --allow-scripts-pending` to review, or `npm approve-scripts <pkg>` to allow.
$ npm test

> p4-node-ffi@0.1.0 test
> npm run build && npm run typecheck && vitest run --reporter=default --silent=false


> p4-node-ffi@0.1.0 build
> napi build --platform --release --esm -- --locked

    Finished `release` profile [optimized] target(s) in 0.95s

> p4-node-ffi@0.1.0 typecheck
> tsc --noEmit


 RUN  v5.1.2 <worktree>/prototypes/p4_node_ffi

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_js_arrow_to_rust_alignment_and_fidelity
[alignment] host arrow_buffer::alloc::ALIGNMENT=64 bytes, fidelity IPC payload=896 bytes
[alignment] case="1-byte odd" metaLen=1 pad=47 arrowSliceMod64=0 allInFrame=true allMod8=true allMod64=false checkedBuffers=7 bufferMods64=[0,0,32,32,32,24,24] zeroCopyAligned=true
[alignment] case="7-byte odd" metaLen=7 pad=41 arrowSliceMod64=0 allInFrame=true allMod8=true allMod64=false checkedBuffers=7 bufferMods64=[0,0,32,32,32,24,24] zeroCopyAligned=true
[alignment] case="31-byte odd" metaLen=31 pad=17 arrowSliceMod64=0 allInFrame=true allMod8=true allMod64=false checkedBuffers=7 bufferMods64=[0,0,32,32,32,24,24] zeroCopyAligned=true
[alignment] case="0-byte empty" metaLen=0 pad=48 arrowSliceMod64=0 allInFrame=true allMod8=true allMod64=false checkedBuffers=7 bufferMods64=[0,0,32,32,32,24,24] zeroCopyAligned=true
[alignment] case="48-byte exact boundary" metaLen=48 pad=0 arrowSliceMod64=0 allInFrame=true allMod8=true allMod64=false checkedBuffers=7 bufferMods64=[0,0,32,32,32,24,24] zeroCopyAligned=true
[alignment] case="49-byte max padding (63)" metaLen=49 pad=63 arrowSliceMod64=0 allInFrame=true allMod8=true allMod64=false checkedBuffers=7 bufferMods64=[0,0,32,32,32,24,24] zeroCopyAligned=true
[alignment] case="64-byte" metaLen=64 pad=48 arrowSliceMod64=0 allInFrame=true allMod8=true allMod64=false checkedBuffers=7 bufferMods64=[0,0,32,32,32,24,24] zeroCopyAligned=true
[alignment] case="65-byte" metaLen=65 pad=47 arrowSliceMod64=0 allInFrame=true allMod8=true allMod64=false checkedBuffers=7 bufferMods64=[0,0,32,32,32,24,24] zeroCopyAligned=true
[copy-proof] JS buffers overwritten in place after publish; Rust retained exact metadata and values
[binary-meta] verifyNextBatch(0xff) error="metadata is not valid UTF-8: invalid utf-8 sequence of 1 bytes from index 1"
[binary-meta] verifyNextBatchRawMeta bytes=[97,255,98] zeroCopyAligned=true
[dictionary-utf8] ipcBytes=624 types=[Dictionary(Int32, Utf8)] rows=7 allInFrame=true allMod8=true allMod64=false checkedBuffers=4 bufferMods64=[8,8,24,40] zeroCopyAligned=true

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_decimal128_alignment_and_interval_layout
[type-layouts] IntervalMonthDayNano={size:16, align:8} Decimal128={size:16, align:16}
[decimal128] rows=1 lead=none ipcBytes=312: PASS types=[Decimal128(20, 2)] zeroCopyAligned=true bufferMods64=[32]
[decimal128] rows=3 lead=int32 ipcBytes=464: FAIL arrow-rs StreamDecoder error: Invalid argument error: Misaligned buffers[0] in array of type Decimal128(20, 2), offset from expected alignment of 16 by 8 | requireAlignment=false: rows=3 allInFrame=false zeroCopyAligned=false
[decimal128] SUMMARY Decimal128 shapes: pass=19 fail=8 of 27 (no-lead pass=9/9)

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_negative_control_misaligned_ipc_fails_alignment_check
[negative-control +1B, requireAlignment=true] error="arrow-rs StreamDecoder error: Invalid argument error: Misaligned buffers[0] in array of type Utf8, offset from expected alignment of 4 by 1"
[negative-control +4B, requireAlignment=true] error="arrow-rs StreamDecoder error: Invalid argument error: Misaligned buffers[0] in array of type Float64, offset from expected alignment of 8 by 4"
[negative-control +1B, requireAlignment=false] arrowSliceMod64=1 allInFrame=false checkedBuffers=7 zeroCopyAligned=false
[negative-control +8B, requireAlignment=true] arrowSliceMod64=8 allInFrame=true allMod8=true allMod64=false zeroCopyAligned=false

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_typed_array_and_shared_array_buffer_guards
[type-guards] upstream &[u8] accepted SharedArrayBuffer (len=8) | tryPublishIpcBytes rejected SharedArrayBuffer (meta="SharedArrayBuffer-backed Uint8Array is not allowed", arrowIpc="SharedArrayBuffer-backed Uint8Array is not allowed"), rejected detached ArrayBuffer ("Detached ArrayBuffer-backed Uint8Array is not allowed"), accepted Node Buffer, rejected Uint8ClampedArray & Int8Array

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_publish_call_overhead_at_100kb
[publish-latency-cold] calls=2000 payloadBytes=103344 rows=2950 mean=47.0us p50=9.2us p95=214.7us p99=416.1us max=1054.3us over1ms=2/2000 (bounds: p50<1ms, p95<1ms, max<25ms)
[publish-latency-warm] calls=2000 payloadBytes=103344 rows=2950 mean=1.7us p50=1.5us p95=2.0us p99=5.5us max=17.8us over1ms=0/2000 (bounds: p50<0.5ms, p95<1ms, max<25ms)
[size-sweep] size=8B (8 B) | cold(n=500): p50=0.3us p95=0.4us max=4.8us over1ms=0 | warm(n=500): p50=0.3us p95=0.3us max=3.0us over1ms=0
[size-sweep] size=1KB (1024 B) | cold(n=500): p50=0.3us p95=1.3us max=2.8us over1ms=0 | warm(n=500): p50=0.3us p95=0.3us max=0.5us over1ms=0
[size-sweep] size=100KB (102400 B) | cold(n=200): p50=1.5us p95=1.8us max=4.8us over1ms=0 | warm(n=200): p50=1.4us p95=1.7us max=2.0us over1ms=0
[size-sweep] size=1MB (1048576 B) | cold(n=64): p50=12.5us p95=13.7us max=22.1us over1ms=0 | warm(n=64): p50=12.3us p95=13.0us max=13.4us over1ms=0
[size-sweep] size=8MB (8388608 B) | cold(n=16): p50=780.4us p95=6868.0us max=6868.0us over1ms=6 | warm(n=16): p50=126.8us p95=134.8us max=134.8us over1ms=0

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_backpressure_and_event_loop_lag
[backpressure-full] cap=8 rejectedCalls=100 p95=0.42us max=0.83us

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_backpressure_and_event_loop_lag
[event-loop-lag] published=2000 payloadBytes=103344 totalMB=197.1 elapsed=403.7ms backpressureRejects=343 preStop(n=78: p95=0.90ms max=0.92ms) withStop(n=79: p50=0.00ms p95=0.91ms max=1.10ms stopConsumer=2.45ms) (bounds: p95<15ms, max<50ms)
[event-loop-lag] under-load publish p50=1.7us p95=3.1us max=8.9us over1ms=0/2000 (bound: p95<1ms) | mainThread=ThreadId(7) consumerThread="p4-loopback-consumer"(ThreadId(8)) decoded=2000 zeroCopyAligned=2000 allMod8=2000 allMod64=0 errors=0

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_backpressure_and_event_loop_lag
[burst-sweep] burstLimit=1 batches=1000 elapsed=204.9ms rejects=161 lagSamples=40 lagP95=1.11ms lagMax=2.42ms stopConsumer=2.55ms publishP95=3.8us

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_backpressure_and_event_loop_lag
[burst-sweep] burstLimit=4 batches=1000 elapsed=208.4ms rejects=174 lagSamples=41 lagP95=0.88ms lagMax=0.88ms stopConsumer=2.64ms publishP95=4.1us

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_backpressure_and_event_loop_lag
[burst-sweep] burstLimit=64 batches=1000 elapsed=205.9ms rejects=181 lagSamples=41 lagP95=0.82ms lagMax=0.85ms stopConsumer=2.35ms publishP95=4.3us

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_backpressure_and_event_loop_lag
[burst-sweep] burstLimit=until-full batches=1000 elapsed=204.8ms rejects=175 lagSamples=40 lagP95=0.79ms lagMax=0.96ms stopConsumer=2.44ms publishP95=3.8us

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_shutdown_join_stall_on_js_thread
[shutdown-stall] queuedFrames=1 delayMicros=100000 stopConsumerMs=88.86ms lagSamples=3 lagP95=88.48ms lagMax=88.48ms decoded=1

 ✓ tests/ipc.test.ts (7 tests) 1582ms
   ✓ Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment (7)
     ✓ test_backpressure_and_event_loop_lag 1233ms

 Test Files  1 passed (1)
      Tests  7 passed (7)
   Start at  21:42:31
   Duration  1.93s (tests 85%, import 13%, transform 2%)

exit: 0
```

---

## Measurement Environment

Every measured number from here to the end of this report was captured by the builder on the following remote Linux host. The manager's local macOS results are in the summary above.

- **Host / OS**: Remote Linux container/VM (`devbox`, Ubuntu 24.04), kernel `Linux 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64 GNU/Linux`
- **CPU**: `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz`, 4 vCPUs (`x86_64`), 16 GiB RAM
- **Host `arrow_buffer::alloc::ALIGNMENT`**: `128` bytes (`1 << 7` on `x86_64`; `64` bytes / `1 << 6` on `aarch64` per `arrow-buffer-60.2.0/src/alloc/alignment.rs`)
- **Toolchains**: Node.js `v22.23.5`, npm `12.2.2`, `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Key pinned versions**: `napi 3.17.0`, `napi-derive 3.8.0`, `napi-build 2.7.0`, `arrow-ipc 60.2.0`, `arrow-array 60.2.0`, `arrow-buffer 60.2.0`, `arrow-data 60.2.0`, `bytes 1.12.2`, `crossbeam-channel 0.5.17`, `@napi-rs/cli 3.12.0`, `apache-arrow 21.2.0`, `vitest 5.1.2`, `typescript 7.1.2`

---

## Hypothesis Verdicts

**Overall hypothesis verdict: `partly`**

Borrowing a JS-serialized Arrow IPC `Uint8Array` synchronously in `napi-rs`, performing one payload allocation and one payload copy into a 64-byte-aligned framed `bytes::Bytes`, decoding in-frame with `StreamDecoder::with_require_alignment(true)` for the tested ≤ 8-byte-aligned types (`Utf8`, `Float64`, `Int32`, `Dictionary<Int32, Utf8>`), sustaining sub-millisecond per-call publish latency at ~100 KB (both cold and warm), and keeping event-loop lag bounded while publishing with a yielding JS policy all **held**.

However, **three material parts failed or required narrowing**:
1. **16-byte-aligned Arrow types (`Decimal128`) fail `.with_require_alignment(true)` as measured**, although the outer frame is 64-byte aligned, because `apache-arrow` JS `21.2.0` aligns internal IPC message headers and body buffers to **8 bytes**, not 64 bytes (`pass = 19`, `fail = 8` of 27 shapes on remote Linux; all failed shapes reject with `expected alignment of 16 by 8` and require a copy under `requireAlignment = false`).
2. **Event-loop safety breaks on synchronous thread shutdown**: `stopConsumer()` (and `Drop`) calls `JoinHandle::join()` synchronously on the V8 thread, stalling the event loop by `87.29 ms` (`lagMax = 87.89 ms`) when one queued frame takes `100 ms` on the consumer thread.
3. **Upstream `napi 3.17.0`'s `&[u8]` accepts `SharedArrayBuffer`**: borrowing via built-in `&[u8]` without checking `napi_is_arraybuffer` permits a concurrent JS worker data race; closing this hole required a small `unsafe` `FromNapiValue` guard (`UnsharedUint8Slice`).

### Per-Claim Breakdown

| # | Sub-hypothesis | Verdict | Summary of Evidence (remote Linux `x86_64`, Xeon 8581C, 4 vCPUs, Node `v22.23.5`) |
|---|---|---|---|
| 1 | Borrow JS-serialized Arrow IPC `Uint8Array` directly in `napi-rs` as `&[u8]` with zero intermediate JS conversions | **held** (with `SharedArrayBuffer` guard) | `UnsharedUint8Slice` calls `napi_get_typedarray_info`, `napi_is_arraybuffer`, and `napi_is_detached_arraybuffer` before constructing `&[u8]`. Accepts `Uint8Array` (including odd `byteOffset = 3, 5` subarrays) and Node `Buffer`; rejects `SharedArrayBuffer`, detached `ArrayBuffer`, `Uint8ClampedArray`, and `Int8Array`. Post-publish in-place overwrite of both JS buffers proves Rust owns its copy before return. |
| 2 | 64-byte-aligned framing (`[header + meta + 0..63 pad + arrowIpc]`) lets `arrow-rs` decode downstream with `.with_require_alignment(true)` without Rust re-serialization | **partly** (**failed** for 16-byte-aligned types; **held** for tested ≤ 8-byte types) | Outer framing places `arrowIpc` at `addr % 64 == 0` for all tested metadata lengths (`0, 1, 7, 31, 48, 49, 64, 65`). For tested types with Rust alignment ≤ 8 bytes (`Utf8`, `Float64`, `Int32`, `Dictionary<Int32, Utf8>`), `StreamDecoder::with_require_alignment(true)` succeeds with all retained buffers inside the framed allocation (`allBuffersInFrame = true`, `allBuffersMod8 = true`, `allBuffersMod64 = false`) and exact cell-by-cell fidelity. **Failed for 16-byte-aligned `Decimal128(20, 2)`**: `8 of 27` table shapes fail with `Misaligned buffers[0] ... expected alignment of 16 by 8` despite `arrowSliceMod64 == 0`, because `apache-arrow` JS `21.2.0` aligns internal headers and body buffers to 8 bytes. Also note alignment is **in-process only** (depends on the allocation's virtual address, not frame bytes). |
| 3 | Sub-millisecond JS call overhead for `tryPublishIpcBytes` at ~100 KB (copy counted) | **held** at 100 KB (breaks between 1 MiB and 8 MiB cold) | At **103,344 B** (2,950 rows, 2,000 calls): **cold** (all 2,000 frames held live, never freed during timing) `p50 = 46.4 µs`, `p95 = 429.2 µs`, `max = 1105.3 µs`, `over1ms = 1/2000`; **warm** (drained rounds reusing pages) `p50 = 14.2 µs`, `p95 = 23.4 µs`, `max = 348.4 µs`, `over1ms = 0/2000`; **under concurrent consumer load** `p50 = 10.2 µs`, `p95 = 31.1 µs`, `max = 183.7 µs`, `over1ms = 0/2000`. Payload-size sweep: sub-millisecond holds through `1 MiB` (`cold p95 = 206.3 µs`), **fails at `8 MiB` cold** (`p50 = 1156.1 µs`, `p95 = 1281.1 µs`, `over1ms = 16/16`). Full-queue rejection (100 calls): `p95 = 1.80 µs`, `max = 3.98 µs`. |
| 4 | Bounded event-loop lag and non-blocking backpressure under load (2,000 × ~100 KB batches, 5 ms `setInterval` drift) | **partly** (publish path **held**; sync shutdown join **failed**) | Across 2,000 batches (**197.1 MiB** total, `boundedCap = 16`, `burstLimit = 4`, `370` backpressure rejections, `488.6 ms` elapsed), `setInterval(5 ms)` recorded `preStop` (`n = 94`): `p95 = 0.41 ms`, `max = 0.50 ms`; `withStop` (`n = 95`, sampled through `stopConsumer()` + 1 further tick): `p95 = 0.42 ms`, `max = 1.57 ms` (`stopConsumer = 2.50 ms`). Burst sweep (`1, 4, 64, until-full`) stayed at `lagP95 = 0.31–0.94 ms`, `lagMax = 0.46–1.04 ms`. **However**, a single queued frame with `delayMicros = 100_000` stalled `stopConsumer()` for `87.29 ms` (`lagMax = 87.89 ms`), proving synchronous `JoinHandle::join()` on the JS thread violates non-blocking guarantees. |

---

## Quoted Test Output (`npm ci && AI_AGENT=1 CLAUDECODE=1 npm test`)

Captured on remote Linux (`devbox`, `Linux 6.18.65 x86_64`, Intel Xeon Platinum 8581C, 4 vCPUs, Node `v22.23.5`, npm `12.2.2`, `rustc 1.99.1`) after deleting `node_modules/`, `index.js`, `index.d.ts`, and `*.node` and running `npm ci && AI_AGENT=1 CLAUDECODE=1 npm test` at commit `9226637`:

```text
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
[copy-proof] JS buffers overwritten in place after publish; Rust retained exact metadata and values
[binary-meta] verifyNextBatch(0xff) error="metadata is not valid UTF-8: invalid utf-8 sequence of 1 bytes from index 1"
[binary-meta] verifyNextBatchRawMeta bytes=[97,255,98] zeroCopyAligned=true
[dictionary-utf8] ipcBytes=624 types=[Dictionary(Int32, Utf8)] rows=7 allInFrame=true allMod8=true allMod64=false checkedBuffers=4 bufferMods64=[8,8,24,40] zeroCopyAligned=true

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_decimal128_alignment_and_interval_layout
[type-layouts] IntervalMonthDayNano={size:16, align:8} Decimal128={size:16, align:16}
[decimal128] rows=1 lead=none ipcBytes=312: PASS types=[Decimal128(20, 2)] zeroCopyAligned=true bufferMods64=[32]
[decimal128] rows=3 lead=int32 ipcBytes=464: FAIL arrow-rs StreamDecoder error: Invalid argument error: Misaligned buffers[0] in array of type Decimal128(20, 2), offset from expected alignment of 16 by 8 | requireAlignment=false: rows=3 allInFrame=false zeroCopyAligned=false
[decimal128] SUMMARY Decimal128 shapes: pass=19 fail=8 of 27 (no-lead pass=9/9)

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_negative_control_misaligned_ipc_fails_alignment_check
[negative-control +1B, requireAlignment=true] error="arrow-rs StreamDecoder error: Invalid argument error: Misaligned buffers[0] in array of type Utf8, offset from expected alignment of 4 by 1"
[negative-control +4B, requireAlignment=true] error="arrow-rs StreamDecoder error: Invalid argument error: Misaligned buffers[0] in array of type Float64, offset from expected alignment of 8 by 4"
[negative-control +1B, requireAlignment=false] arrowSliceMod64=1 allInFrame=false checkedBuffers=7 zeroCopyAligned=false
[negative-control +8B, requireAlignment=true] arrowSliceMod64=8 allInFrame=true allMod8=true allMod64=false zeroCopyAligned=false

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_typed_array_and_shared_array_buffer_guards
[type-guards] upstream &[u8] accepted SharedArrayBuffer (len=8) | tryPublishIpcBytes rejected SharedArrayBuffer (meta="SharedArrayBuffer-backed Uint8Array is not allowed", arrowIpc="SharedArrayBuffer-backed Uint8Array is not allowed"), rejected detached ArrayBuffer ("Detached ArrayBuffer-backed Uint8Array is not allowed"), accepted Node Buffer, rejected Uint8ClampedArray & Int8Array

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_publish_call_overhead_at_100kb
[publish-latency-cold] calls=2000 payloadBytes=103344 rows=2950 mean=117.5us p50=46.4us p95=429.2us p99=477.2us max=1105.3us over1ms=1/2000 (bounds: p50<1ms, p95<1ms, max<25ms)
[publish-latency-warm] calls=2000 payloadBytes=103344 rows=2950 mean=16.4us p50=14.2us p95=23.4us p99=63.2us max=348.4us over1ms=0/2000 (bounds: p50<0.5ms, p95<1ms, max<25ms)
[size-sweep] size=8B (8 B) | cold(n=500): p50=0.9us p95=1.5us max=29.3us over1ms=0 | warm(n=500): p50=0.6us p95=0.8us max=2.7us over1ms=0
[size-sweep] size=1KB (1024 B) | cold(n=500): p50=1.0us p95=1.7us max=20.7us over1ms=0 | warm(n=500): p50=0.6us p95=0.9us max=32.0us over1ms=0
[size-sweep] size=100KB (102400 B) | cold(n=200): p50=13.3us p95=16.7us max=104.5us over1ms=0 | warm(n=200): p50=2.8us p95=3.1us max=43.7us over1ms=0
[size-sweep] size=1MB (1048576 B) | cold(n=64): p50=126.0us p95=206.3us max=249.7us over1ms=0 | warm(n=64): p50=41.9us p95=93.6us max=129.5us over1ms=0
[size-sweep] size=8MB (8388608 B) | cold(n=16): p50=1156.1us p95=1281.1us max=1281.1us over1ms=16 | warm(n=16): p50=703.2us p95=764.9us max=764.9us over1ms=0

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_backpressure_and_event_loop_lag
[backpressure-full] cap=8 rejectedCalls=100 p95=1.80us max=3.98us

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_backpressure_and_event_loop_lag
[event-loop-lag] published=2000 payloadBytes=103344 totalMB=197.1 elapsed=488.6ms backpressureRejects=370 preStop(n=94: p95=0.41ms max=0.50ms) withStop(n=95: p50=0.18ms p95=0.42ms max=1.57ms stopConsumer=2.50ms) (bounds: p95<15ms, max<50ms)
[event-loop-lag] under-load publish p50=10.2us p95=31.1us max=183.7us over1ms=0/2000 (bound: p95<1ms) | mainThread=ThreadId(7) consumerThread="p4-loopback-consumer"(ThreadId(8)) decoded=2000 zeroCopyAligned=2000 allMod8=2000 allMod64=0 errors=0

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_backpressure_and_event_loop_lag
[burst-sweep] burstLimit=1 batches=1000 elapsed=248.0ms rejects=183 lagSamples=48 lagP95=0.43ms lagMax=0.46ms stopConsumer=2.06ms publishP95=32.2us

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_backpressure_and_event_loop_lag
[burst-sweep] burstLimit=4 batches=1000 elapsed=246.2ms rejects=180 lagSamples=48 lagP95=0.38ms lagMax=0.47ms stopConsumer=2.58ms publishP95=30.4us

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_backpressure_and_event_loop_lag
[burst-sweep] burstLimit=64 batches=1000 elapsed=247.5ms rejects=189 lagSamples=49 lagP95=0.31ms lagMax=0.92ms stopConsumer=1.67ms publishP95=30.1us

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_backpressure_and_event_loop_lag
[burst-sweep] burstLimit=until-full batches=1000 elapsed=248.8ms rejects=193 lagSamples=48 lagP95=0.94ms lagMax=1.04ms stopConsumer=1.65ms publishP95=29.4us

stdout | tests/ipc.test.ts > Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment > test_shutdown_join_stall_on_js_thread
[shutdown-stall] queuedFrames=1 delayMicros=100000 stopConsumerMs=87.29ms lagSamples=3 lagP95=87.89ms lagMax=87.89ms decoded=1

 ✓ tests/ipc.test.ts (7 tests) 2151ms
   ✓ Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment (7)
     ✓ test_publish_call_overhead_at_100kb 515ms
     ✓ test_backpressure_and_event_loop_lag 1494ms

 Test Files  1 passed (1)
      Tests  7 passed (7)
   Start at  05:38:49
   Duration  2.49s (tests 91%, transform 6%, import 3%)
```

---

## Alignment & Zero-Copy Analysis

### Allocations per Accepted Publish

Each accepted `tryPublishIpcBytes` call performs **one payload allocation and one payload copy**, plus two small control-block allocations (at least **3 heap allocations** total, read from crate sources):
1. One aligned payload allocation (`MutableBuffer::try_with_capacity`), into which header, metadata, padding, and `arrowIpc` are copied once.
2. One `Arc<arrow_buffer::Bytes>` allocation inside `arrow_buffer::Buffer::from(Bytes)` (`arrow-buffer-60.2.0/src/buffer/immutable.rs:541`).
3. One `Box<Owned<Buffer>>` allocation inside `bytes::Bytes::from_owner` (`bytes-1.12.2/src/bytes.rs:273`).

### How `zeroCopyAligned` Is Computed (Never a Constant)

In `src/lib.rs` (`decode_frame_core`), after popping `frame: bytes::Bytes` from the channel and slicing `arrow_bytes = frame.slice(arrow_offset..arrow_offset + arrow_len)`:

```rust
let zero_copy_aligned = buffer_preserved_ptr
    && arrow_slice_mod64 == 0
    && stats.checked_buffers > 0
    && stats.all_in_frame;
```

Where:
- `buffer_preserved_ptr`: checks `arrow_buf.as_ptr() as usize == arrow_bytes.as_ptr() as usize` and that `[arrow_start, arrow_end]` lies within `[frame_start, frame_end]`.
- `arrow_slice_mod64 == 0`: checks `(arrow_bytes.as_ptr() as usize) % 64 == 0` on the real memory address.
- `stats.checked_buffers > 0`: guarantees at least one non-empty Arrow buffer was inspected (so empty batches or bufferless `Null` columns cannot pass vacuously).
- `stats.all_in_frame`: walks every decoded `RecordBatch`, every column `ArrayData` (recursively across `child_data()`), every non-empty `nulls()` validity bitmap, and every non-empty `buffers()` entry, checking `ptr >= arrow_start && ptr + len <= arrow_end`.

### What `zeroCopyAligned === true` Proves — and What It Does NOT Prove

- **What it proves:**
  1. The framed Arrow IPC slice starts on an exact 64-byte memory address (`addr % 64 == 0`), regardless of metadata length or JS `Uint8Array.byteOffset`.
  2. Every non-empty buffer **retained by the decoded `RecordBatch`es** (column value/offset buffers, validity bitmaps, and dictionary child buffers) points directly within `[arrow_start, arrow_end)` of the framed `bytes::Bytes` allocation.
  3. `arrow-rs` accepted every buffer under `.with_require_alignment(true)` without error or reallocation.
- **What it does NOT prove:**
  1. It does **not** prove that zero intermediate allocations or copies occurred anywhere during decode. For example, `arrow-ipc-60.2.0/src/reader.rs:896` concatenates delta dictionaries via `concat::concat`, and a subsequent non-delta dictionary replacement could drop the concatenated copy while leaving `zeroCopyAligned === true`; conversely, a `Null`-only column or empty batch yields `checked_buffers == 0` and reports `zeroCopyAligned === false` even though no copy happened. (Our single-batch `Dictionary<Int32, Utf8>` test had no delta batches and decoded strictly in-frame: `checkedBuffers = 4`, `bufferMods64 = [8, 8, 24, 40]`, `allInFrame = true`, `zeroCopyAligned = true`.)
  2. It does **not** prove 64-byte alignment of every *individual* array buffer inside the Arrow IPC body. `apache-arrow` JS `21.2.0` (`node_modules/apache-arrow/ipc/writer.mjs:180` `_writeMessage(message, alignment = 8)` and `visitor/vectorassembler.mjs:86` `(values.byteLength + 7) & ~7`) pads IPC headers and body buffers to **8 bytes**, not 64 bytes (`bufferMods64 = [0, 0, 32, 32, 32, 24, 24]` for our 3-column table, `[8, 8, 24, 40]` for `Dictionary<Int32, Utf8>`).
  3. It does **not** prove zero copy across the JS/V8-to-Rust boundary. By design, `tryPublishIpcBytes` borrows V8's `Uint8Array` and performs one payload copy into Rust-owned memory so V8 can mutate or reclaim the JS buffer immediately after return (verified directly by overwriting both JS buffers in place after publish).
  4. It does **not** prove that `arrow-rs`'s `with_require_alignment(true)` enforces 64-byte alignment (see Negative Control 4 below).
  5. **In-process only**: 64-byte alignment is a property of the **allocation's virtual address**, not of the frame's bytes. Copying the framed bytes into a ring slot, UDS socket buffer, or file mapping preserves alignment **only** if the destination starts at the same residue modulo 64 as the source; the `+1B`, `+4B`, and `+8B` negative controls show what happens when a destination shifts the residue.

### Negative Controls, `Decimal128` Failure, and What `arrow-rs` Really Requires

Four negative controls run the fidelity payload (`Utf8`, `Float64`, `Int32`) through `tryPublishMisalignedIpcBytes` and `verifyNextBatch`:

1. **`+1B` misalignment, `requireAlignment = true`**: **Fails** with `Invalid argument error: Misaligned buffers[0] in array of type Utf8, offset from expected alignment of 4 by 1`.
2. **`+4B` misalignment, `requireAlignment = true`**: **Fails** with `Invalid argument error: Misaligned buffers[0] in array of type Float64, offset from expected alignment of 8 by 4`.
3. **`+1B` misalignment, `requireAlignment = false`**: **Succeeds**, with `arrowSliceMod64 = 1`, `allBuffersInFrame = false`, `zeroCopyAligned = false` — proving our pointer-range check detects `arrow-rs`'s `align_buffers()` copy fallback.
4. **`+8B` misalignment, `requireAlignment = true`**: **Succeeds in `arrow-rs`** (`allBuffersInFrame = true`, `allBuffersMod8 = true`, `allBuffersMod64 = false`), while `arrowSliceMod64 = 8` makes our computed `zeroCopyAligned` return **`false`**.

**What `arrow-rs` (`arrow-ipc 60.2.0` / `arrow-data 60.2.0`) really requires:** `ArrayData::validate` checks `BufferSpec::FixedWidth { alignment }` — Rust's native element alignment (`mem::align_of::<T>()`):
- `4` bytes for `Int32` and `Utf8` offsets (`i32`)
- `8` bytes for `Float64`, `Int64`, `LargeUtf8` offsets, and `IntervalMonthDayNano` (verified in Rust: `size = 16`, `align = 8`, matching `#[repr(C)] { months: i32, days: i32, nanoseconds: i64 }` at `arrow-buffer-60.2.0/src/interval.rs:56`)
- `16` bytes for `Decimal128` (`i128`, verified in Rust: `size = 16`, `align = 16`) and view types (`BinaryView` / `Utf8View` using `align_of::<u128>()` per `arrow-data-60.2.0/src/data.rs:2159`, read from source and untested)

**Measured `Decimal128` failure (`test_decimal128_alignment_and_interval_layout`, remote Linux `x86_64`)**:
- Tested 27 table shapes: `rows in [1, 2, 3, 4, 5, 7, 9, 16, 17]` × leading column in `['none', 'int32', 'utf8']`, with `new arrow.Decimal(2, 20, 128)` (every 4th value null, `(i + 1) % 4 === 0`).
- Result: **`pass = 19`, `fail = 8` of 27** (`no-lead pass = 9/9`). Even though the outer frame was 64-byte aligned (`arrowSliceMod64 = 0`), shapes with a leading column caused `apache-arrow` JS's 8-byte internal padding to land the `Decimal128` values buffer at `addr % 16 == 8` (for example `rows = 3, lead = int32`: `FAIL ... Misaligned buffers[0] in array of type Decimal128(20, 2), offset from expected alignment of 16 by 8`).
- Re-decoding every failed payload with `requireAlignment = false` succeeded with `allBuffersInFrame = false` (`zeroCopyAligned = false`), proving `arrow-rs` had to copy the buffer.
- Note that because `apache-arrow` JS pads both FlatBuffer metadata messages and body buffers to 8 bytes, even small changes in schema field names or nullability can flip a `Decimal128` buffer between `mod 16 == 0` and `mod 16 == 8`.
- **Tested type scope**: Only `Utf8`, `Float64`, `Int32`, `Dictionary<Int32, Utf8>`, and `Decimal128(20, 2)` were tested in this prototype.

---

## Latency, Backpressure, Threading, and Asserted Bounds

### Per-Call `tryPublishIpcBytes` Latency (Remote Linux `x86_64`, Xeon 8581C, 4 vCPUs, Node `v22.23.5`)

Measured with `process.hrtime.bigint()`, including the `UnsharedUint8Slice` backing-buffer checks, 64-byte-aligned `MutableBuffer` allocation, payload copy, and `crossbeam-channel` `try_send`:

- **Cold 103,344 B (`2,950` rows, `2,000` calls, all frames held live — never freed during timing, no warmup)**:
  - `mean = 117.5 µs`, `p50 = 46.4 µs`, `p95 = 429.2 µs`, `p99 = 477.2 µs`, `max = 1105.3 µs`, `over1ms = 1/2000`
  - Asserted bounds: `p50 < 1.0 ms`, `p95 < 1.0 ms`, `max < 25.0 ms`
  - Note: Cold latency on first touch is dominated by Linux kernel minor page faults / zero-fill when allocating ~206 MiB of untouched virtual pages (we observed `p50` varying from `46.4 µs` to `386.8 µs` across runs depending on freshly faulted vs glibc-cached pages).
- **Warm 103,344 B (`2,950` rows, `2,000` calls across 4 drained rounds after 100 warmup calls)**:
  - `mean = 16.4 µs`, `p50 = 14.2 µs`, `p95 = 23.4 µs`, `p99 = 63.2 µs`, `max = 348.4 µs`, `over1ms = 0/2000`
  - Asserted bounds: `p50 < 0.5 ms`, `p95 < 1.0 ms`, `max < 25.0 ms`
- **Under concurrent consumer load (103,344 B, `2,000` accepted calls while `p4-loopback-consumer` drains & decodes)**:
  - `p50 = 10.2 µs`, `p95 = 31.1 µs`, `max = 183.7 µs`, `over1ms = 0/2000`
  - Asserted bound: `p95 < 1.0 ms`
- **Full-queue rejection (`capacity = 8`, 100 calls)**:
  - `p95 = 1.80 µs`, `max = 3.98 µs` (short-circuits via `self.tx.is_full()` before allocating)

#### Payload-Size Sweep (Printed, Not Asserted — Remote Linux `x86_64`)

Note: This sweep runs after the 206 MiB cold test above has freed its pages back to glibc's heap, so `100 KB` cold here hits glibc-cached memory (`p50 = 13.3 µs`) rather than OS first-touch faults (`p50 = 46.4–386.8 µs` above); `8 MiB` allocations cross glibc's `mmap` threshold and hit fresh kernel pages.

| Payload Size | Cold (`n`) `p50` | Cold `p95` | Cold `max` | Cold `> 1 ms` | Warm (`n`) `p50` | Warm `p95` | Warm `max` | Warm `> 1 ms` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `8 B` | `0.9 µs` (`500`) | `1.5 µs` | `29.3 µs` | `0` | `0.6 µs` (`500`) | `0.8 µs` | `2.7 µs` | `0` |
| `1 KB` (`1,024 B`) | `1.0 µs` (`500`) | `1.7 µs` | `20.7 µs` | `0` | `0.6 µs` (`500`) | `0.9 µs` | `32.0 µs` | `0` |
| `100 KB` (`102,400 B`) | `13.3 µs` (`200`) | `16.7 µs` | `104.5 µs` | `0` | `2.8 µs` (`200`) | `3.1 µs` | `43.7 µs` | `0` |
| `1 MB` (`1,048,576 B`) | `126.0 µs` (`64`) | `206.3 µs` | `249.7 µs` | `0` | `41.9 µs` (`64`) | `93.6 µs` | `129.5 µs` | `0` |
| `8 MB` (`8,388,608 B`) | **`1156.1 µs`** (`16`) | **`1281.1 µs`** | **`1281.1 µs`** | **`16/16`** | `703.2 µs` (`16`) | `764.9 µs` | `764.9 µs` | `0` |

**Where sub-millisecond stops holding on this machine**: Sub-millisecond overhead holds through `1 MiB` (both cold and warm) and **breaks between `1 MiB` and `8 MiB`** on cold allocations (`1.16–1.28 ms` at `8 MiB`), with warm `8 MiB` copies approaching `1 ms` (`0.70–0.76 ms`).

### Consumer Thread Choice, Burst Sweep, and Shutdown-Join Stall

- **Consumer thread**: Dedicated Rust OS thread (`std::thread::Builder::new().name("p4-loopback-consumer").spawn(...)`), verified by `mainThread = ThreadId(7)` vs `consumerThread = ThreadId(8)`.
  - *Inferred from Node.js/libuv architecture (not separately benchmarked here)*: running on a dedicated OS thread avoids competing on the single V8 main thread and avoids pinning one of libuv's default 4 shared threadpool workers (`UV_THREADPOOL_SIZE = 4`) with a long-lived blocking `recv_timeout` loop.
- **What bounds event-loop lag**: Because `tryPublishIpcBytes` is synchronous and non-blocking (~10–31 µs per ~100 KB accepted call), event-loop lag during publishing is bounded by **the JS caller's own burst/yield policy** (`min(burstLimit, queueCapacity) × per_call_publish_time` plus V8 GC and OS timer jitter), **not** by a property of the addon alone.
  - Burst-limit sweep (`1,000` × `103,344 B` batches, `boundedCap = 16`, `consumerDelayMicros = 150`, sampled through `stopConsumer()` + 1 further tick on remote Linux `x86_64`):
    - `burstLimit = 1`: `lagP95 = 0.43 ms`, `lagMax = 0.46 ms`, `stopConsumer = 2.06 ms`
    - `burstLimit = 4`: `lagP95 = 0.38 ms`, `lagMax = 0.47 ms`, `stopConsumer = 2.58 ms`
    - `burstLimit = 64`: `lagP95 = 0.31 ms`, `lagMax = 0.92 ms`, `stopConsumer = 1.67 ms`
    - `burstLimit = until-full` (capped by `boundedCap = 16`): `lagP95 = 0.94 ms`, `lagMax = 1.04 ms`, `stopConsumer = 1.65 ms`
  - *Inferred from retry counts*: yielding via `setImmediate` on backpressure in an earlier run produced `289,097` rejected retries in `484.7 ms`, whereas yielding via `setTimeout(..., 1)` reduced rejections to `370` in `488.6 ms` with comparable lag (`p95 = 0.42 ms`, `max = 1.57 ms`).
- **Measured shutdown stall (`test_shutdown_join_stall_on_js_thread`)**:
  - Keeping `setInterval(5 ms)` active through `stopConsumer()` + 1 further tick in the 2,000-batch run already raised `max` lag from `0.50 ms` (`preStop`) to `1.57 ms` (`withStop`, `stopConsumer = 2.50 ms` waiting for `recv_timeout(2 ms)`).
  - With **1 queued frame** and `delayMicros = 100_000` (100 ms), `stopConsumer()` blocked the V8 thread for **`87.29 ms`** and pushed `setInterval(5 ms)` lag to **`lagP95 = 87.89 ms`, `lagMax = 87.89 ms`**. `Drop` performs the same synchronous `JoinHandle::join()`.
  - **Product takeaway**: A production Node binding must expose an asynchronous shutdown (`napi::Task` / `AsyncTask` returning a `Promise`) and must not synchronously join a worker thread on the V8 thread or in `Drop`.
- **Asserted event-loop lag bounds** (`p95 < 15.0 ms`, `max < 50.0 ms`): Prove no deadlock or unbounded stall under sustained 197.1 MiB backpressure load (including normal empty-queue shutdown) while leaving margin for OS scheduling jitter across host environments.

---

## `unsafe` and Strict Product-Crate Compatibility Audit

Audited `prototypes/p4_node_ffi/src/lib.rs` against `BiscuitBin/transect`'s root `Cargo.toml` lints:

1. **Hand-written `unsafe` required to close the `SharedArrayBuffer` hole (`UnsharedUint8Slice`)**:
   - Upstream `napi 3.17.0`'s `FromNapiValue for &[u8]` (`napi-3.17.0/src/bindgen_runtime/js_values/arraybuffer.rs:1507`) checks only `TypedarrayType::uint8_array` and calls `slice::from_raw_parts`, accepting a `SharedArrayBuffer`-backed `Uint8Array` (verified by `probeRawNapiSliceLen` returning `8`). Because a JS worker thread can write to a `SharedArrayBuffer` concurrently while Rust holds `&[u8]`, that is a data-race soundness hole.
   - Closing it in `UnsharedUint8Slice` (`src/lib.rs:52-150`) uses **2 `unsafe fn` trait implementations** (`ValidateNapiValue::validate`, `FromNapiValue::from_napi_value`) and **5 `unsafe` blocks** (`napi_is_typedarray`, `napi_get_typedarray_info`, `napi_is_arraybuffer`, `napi_is_detached_arraybuffer`, `slice::from_raw_parts`). Cost on an 8-byte warm publish including framing and channel send is `0.6 µs` (`600 ns`).
   - Running `cargo rustc -- -D unsafe-code` fails on those exact **7 sites** (before adding `UnsharedUint8Slice`, `cargo rustc -- -D unsafe-code` passed with 0 errors because framing and zero-copy `Buffer <-> bytes::Bytes` needed 0 hand-written `unsafe` blocks).
2. **`#![forbid(unsafe_code)]` (`-F unsafe-code`) fails with `napi-derive 3.8.0`**:
   - Running `cargo rustc -- -F unsafe-code` fails with **15 errors** (our 7 sites in `UnsharedUint8Slice` plus **8 `E0453: allow(unsafe_code) incompatible with previous forbid`** errors emitted by `#[napi]` via `ctor 1.0.15`'s `$crate::__ctor_parse_impl`). Even with zero hand-written `unsafe`, `napi-derive 3.8.0` cannot compile under `workspace.lints.rust.unsafe_code = "forbid"`.
   - **Implication for `BiscuitBin/transect`**: Unlike `pyo3` in `crates/transectpy`, a product Node binding crate cannot inherit `unsafe_code = "forbid"` unchanged; it would require a crate-level override (`unsafe_code = "deny"` with narrowly scoped `#[expect(unsafe_code, reason = "...")]` on the `SharedArrayBuffer` guard, or an upstream fix in `napi` for `SharedArrayBuffer`), while keeping `unsafe_code = "forbid"` in `libtransect` and `transect`.
3. **Other strict `transect` clippy lints triggered in this spike** (verified with `cargo clippy --lib`):
   - `clippy::indexing_slicing`: **14 indexing** and **2 slicing** warnings (header bytes / column indexing — replaceable with `.get(..)`).
   - `clippy::integer_division_remainder_used`: **8 executable `%` sites** (lines `262, 265, 269, 316, 317, 343, 346, 461`; replaceable with `.checked_rem()` or `& 63`).
   - `clippy::disallowed_macros`: `debug_assert!` in `frame_ipc_bytes` (replaceable with fallible `Result` checks).
   - `clippy::exhaustive_structs`: `#[napi(object)]` JS-facing structs.
   - Standard pedantic lints (`cast_possible_truncation`, `missing_errors_doc`, `must_use_candidate`, `too_many_lines`, `excessive_nesting`, `struct_excessive_bools`, `manual_is_multiple_of`).

---

## Deviations from Prompt & Reversible Assumptions

1. **`StreamDecoder` instead of `StreamReader`**: In `arrow-ipc 60.2.0`, `StreamReader<R: Read>` has no `with_require_alignment` method and copies from `io::Read` into new `MutableBuffer`s. `StreamDecoder` operates on `&mut arrow_buffer::Buffer` (converted without copying payload bytes from `bytes::Bytes`), exposes `.with_require_alignment(true)`, and slices record-batch bodies in-frame.
2. **`UnsharedUint8Slice` instead of raw `&[u8]`**: Rejects `SharedArrayBuffer` and detached `ArrayBuffer` backing stores before creating `&[u8]` while preserving the exact `Uint8Array` TypeScript signature via `#[napi(ts_arg_type = "Uint8Array")]`.
3. **Direct `arrow-data = "60.2.0"` dependency + `napi-build = "2.7.0"` build dependency**: `arrow-data` was already transitively in `Cargo.lock` and is needed to name `arrow_data::ArrayData`; `napi-build` + `build.rs` is required for cross-platform napi-rs linking (including macOS).
4. **Class-scoped `MockQueue` API + raw metadata / test helpers**: `tryPublishIpcBytes` and `verifyNextBatch` live on `MockQueue` for per-test isolation. `verifyNextBatch()` preserves the prompt's `{ metaUtf8: string, rowCount: number, zeroCopyAligned: boolean }` shape (and therefore rejects non-UTF-8 `0xff` metadata at verify time), while `verifyNextBatchRawMeta()` returns raw `metaBytes: Uint8Array` + optional `metaUtf8` to verify arbitrary binary metadata round-trips intact. Additional helpers (`tryPublishMisalignedIpcBytes`, `drainRaw`, `startConsumer`, `stopConsumer`, `arrowBufferAlignment`, `currentThreadId`, `intervalMonthDayNanoLayout`, `decimal128Layout`, `probeRawNapiSliceLen`) support negative controls and sweeps.
5. **Fast-path full-queue check**: `tryPublishIpcBytes` checks `self.tx.is_full()` before allocating a frame (still handling `TrySendError::Full` on race).
6. **Generated JS/TS bindings gitignored & reporter pinned**: `index.js`, `index.d.ts`, and `*.node` are generated during `npm test` (`napi build --platform --release --esm -- --locked`) and gitignored so host runs leave a clean git tree; `vitest.config.ts` and `package.json` force `--reporter=default --silent=false` so measurements print even under `AI_AGENT` / `CLAUDECODE`.
7. **Consumer pacing (`150 µs`) and 1 ms backpressure backoff**: Used in `test_backpressure_and_event_loop_lag` so bounded-queue backpressure reliably triggers and yields ~95 `setInterval(5 ms)` samples.

---

## What Could Not Be Tested

- **Other host architectures / Node 26 / npm 11**: Measured only on remote Linux `x86_64` (Node `v22.23.5`, npm `12.2.2`, `arrow_buffer::alloc::ALIGNMENT = 128`). `package-lock.json` (`lockfileVersion: 3`) includes `darwin-arm64` optional dependencies and `package.json` configures `aarch64-apple-darwin` in `napi.targets` for cross-platform reruns.
- **`@uwdata/flechette`**: Only `apache-arrow 21.2.0` was tested; `@uwdata/flechette`'s internal IPC buffer alignment was not measured.
- **Compressed IPC (`LZ4` / `ZSTD`), `Utf8View`/`BinaryView`, and delta dictionary batches**: `Cargo.toml` enables **neither** `lz4` nor `zstd` features on `arrow-ipc`, so compressed IPC is disabled at compile time as well as untested; multi-batch delta dictionaries and `Utf8View`/`BinaryView` (`align_of::<u128>() == 16`) were not tested.
- **Multi-threaded JS (`worker_threads`) concurrency** and **real out-of-process transport / DuckDB sinks**.

---

## Review round 1

- **R1** — `fixed`: Added `test_decimal128_alignment_and_interval_layout` running all 27 `Decimal128(20, 2)` shapes (`pass = 19`, `fail = 8` of 27 on remote Linux `x86_64`, `no-lead pass = 9/9`), asserting `expected alignment of 16` failures and `allBuffersInFrame === false` copy fallback under `requireAlignment = false`; updated Claim 2 verdict to state failure for 16-byte-aligned types; verified and corrected `IntervalMonthDayNano` layout (`size = 16`, `align = 8`).
- **R2** — `fixed`: Added `vitest.config.ts` (`reporters: ['default'], silent: false`) and `--reporter=default --silent=false` to `package.json`'s `test` script; verified full measurement stdout prints with `AI_AGENT=1 CLAUDECODE=1 npm test`.
- **R3** — `fixed`: Added the unasserted burst-limit sweep (`1`, `4`, `64`, `until-full`) and stated plainly that JS's burst/yield policy bounds publish-phase lag; kept `setInterval(5 ms)` active through `stopConsumer()` plus one further tick; added `test_shutdown_join_stall_on_js_thread` (1 queued frame, `delayMicros = 100_000`) measuring an `87.29 ms` `stopConsumer()` block / `87.89 ms` max lag on remote Linux `x86_64` and recorded synchronous join in `stopConsumer()` / `Drop` as a blocking defect a product binding must fix asynchronously.
- **R4** — `fixed`: Split 103,344 B latency reporting into cold (all 2,000 frames held live: `p50 = 46.4 µs`, `p95 = 429.2 µs`, `max = 1105.3 µs`, `over1ms = 1/2000`) and warm (`p50 = 14.2 µs`, `p95 = 23.4 µs`, `max = 348.4 µs`, `over1ms = 0/2000`); added the unasserted payload-size sweep (`8 B` to `8 MB`) identifying cold sub-millisecond breakdown between `1 MiB` and `8 MiB`; printed `over1ms` counts everywhere; asserted `< 1.0 ms` on under-load accepted-call `p95` (`31.1 µs`).
- **R5** — `fixed`: Added `test_typed_array_and_shared_array_buffer_guards` proving upstream `napi 3.17.0` `&[u8]` accepts `SharedArrayBuffer`, closed the hole in `UnsharedUint8Slice` via `napi_is_arraybuffer` + `napi_is_detached_arraybuffer` before `slice::from_raw_parts` (recording the 7 `unsafe` sites and `0.6 µs` 8-byte call cost), and tested Node `Buffer` acceptance plus `Uint8ClampedArray` / `Int8Array` rejection.
- **R6** — `fixed`: Added an in-place mutation test overwriting both JS `meta` and `arrowIpc` immediately after publish to prove Rust owns its copy; added a `0xff` binary metadata test asserting `verifyNextBatch()` rejects non-UTF-8 (documenting the `metaUtf8: string` limitation) while `verifyNextBatchRawMeta()` recovers `[97, 255, 98]` intact alongside `zeroCopyAligned = true`.
- **R7** — `fixed`: Replaced "single allocation" with "one payload allocation and one payload copy" and counted all 3 heap allocations per publish (`MutableBuffer`, `Arc`, `Box`); narrowed `zeroCopyAligned` claims (noting delta-dictionary concat and bufferless/empty-batch edge cases) and added a `Dictionary<Int32, Utf8>` test (`allInFrame = true`, `zeroCopyAligned = true`); restricted type claims to the tested types; noted 64-byte alignment is in-process only; noted `lz4`/`zstd` features are not enabled in `Cargo.toml`; labelled libuv/spin reasoning as inferred and removed the unsupported macOS timer-coalescing claim; corrected the executable `%` count to `8` via `clippy::integer_division_remainder_used`.
