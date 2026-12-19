# Review round 1 (at `da4b454`)

Two reviewers read the whole diff: the manager (Claude, local macOS arm64, Apple M5 Pro, 18 cores, Node 26.5.1, npm 11.17.0, Rust 1.99.1) and a read-only Codex reviewer (`gpt-6-astra`). The local `npm ci && npm test` passes 4 of 4 at `a4b0e36` and `da4b454`. No test is vacuous. Several claims are stronger than their evidence, and one hypothesis claim is now measured false for a class of types.

Builder: fix or rebut every item. For each, add a line to a new section `## Review round 1` at the end of `FINDINGS.md`: the item id, `fixed` or `rebutted`, and what changed or why not. Keep every new number labelled with the machine it was measured on. Do not write a macOS section: the manager adds the local macOS results after you are done. A measured failure is a valid result; do not bend a test to pass.

## Must fix

### R1. `Decimal128` fails the strict decode: measured, and absent from the tests

`FINDINGS.md` calls this an expected risk. The manager measured it on local macOS with the addon as built: the frame is correctly 64-byte aligned, and `verifyNextBatch(true)` still rejects a `Decimal128` column written by apache-arrow JS in 12 of 27 table shapes, for example one row with one leading `Int32` column:

```text
rows=1 lead=none  ipcBytes=312: PASS rows=1 types=[Decimal128(20, 2)] zeroCopyAligned=true bufferMods64=[32]
rows=1 lead=int32 ipcBytes=432: FAIL arrow-rs StreamDecoder error: Invalid argument error: Misaligned buffers[0] in array of type Decimal128(20, 2), offset from expected alignment of 16 by 8 | requireAlignment=false: rows=1 allInFrame=false zeroCopyAligned=false
rows=3 lead=int32 ipcBytes=472: PASS rows=3 types=[Int32,Decimal128(20, 2)] zeroCopyAligned=true bufferMods64=[16,32]
SUMMARY Decimal128 shapes: pass=15 fail=12 of 27
```

The shapes were rows in `[1, 2, 3, 4, 5, 7, 9, 16, 17]` crossed with a leading column of none, `Int32` or `Utf8`; the decimal column was `new arrow.Decimal(2, 20, 128)` with every fourth value null, each value appended as `new Uint32Array([i * 100 + 25, 0, 0, 0])`.

- Add a committed test that runs these shapes, prints the pass and fail counts, and asserts what is true: at least one shape is rejected with `expected alignment of 16`, the same payload decodes with `requireAlignment=false` and then reports `allBuffersInFrame === false` (a copy), and the no-leading-column shapes pass.
- Change the verdict for claim 2: for types whose Rust alignment is 16, the hypothesis is false as measured, whatever the outer padding is, because the writer pads inside the stream to 8.
- `FINDINGS.md:136` groups `IntervalMonthDayNano` with the 16-byte-aligned types. Codex reads its `repr(C)` fields in `arrow-buffer-60.2.0/src/interval.rs:56` as 16 bytes in size and 8 in alignment. Correct it, or measure it and say so.

### R2. `npm test` prints no numbers when an agent runs it

On the manager's machine `npm test` printed only the pass counts: vitest 5.1.2 chose a quiet reporter because `AI_AGENT` and `CLAUDECODE` are set in the environment. The numbers appeared with `npx vitest run --reporter=default --silent=false`. The prompt says the test prints p95 and max lag. Make `npm test` print the measurements in every environment (set the reporter and `silent` in the script or in a `vitest.config.ts`).

### R3. The lag belongs to the test's own yielding, and the shutdown stall is not sampled

- `tests/ipc.test.ts:360` caps a burst at four publishes and line 400 yields after every burst. The lag measured is the lag of that calling policy, not a property of the addon. Add a sweep that prints (and does not assert) p95 and max lag for burst limits of 1, 4, 64 and "until the queue is full", and say plainly in the findings what bounds the lag.
- The timer is cleared at line 414 before `stopConsumer()` at line 418, and `stopConsumer` joins the consumer thread synchronously on the JS thread (`src/lib.rs:580`); so does `Drop` (`src/lib.rs:383`). Keep sampling through `stopConsumer` and one further tick. Add one case with a single queued frame and `delayMicros = 100_000`, print the stall it causes, and record it: a synchronous join on the JS thread is exactly the kind of block the hypothesis is about.

### R4. The latency figure is the warm best case

`tests/ipc.test.ts:268` warms up, reuses one source buffer, and drains between rounds, so later rounds reuse freed pages; no consumer runs during the timed calls. The manager's independent scratch timing on local macOS, publishing 103,344 bytes into a queue that holds every frame (fresh memory each call): mean 34.1 µs and 41.8 µs in a first process, 9.4 µs and 8.3 µs in a second, against the test's p50 of 1.6 µs on the same machine; an 8-byte payload costs about 220–240 ns a call. All of it is far below 1 ms, but the headline number should say which case it is.

- Report cold (frames held, never freed during timing) and warm (as now) separately, both printed.
- Add a payload-size sweep, printed and not asserted: 8 B, 1 KB, 100 KB, 1 MB, 8 MB, with p50, p95 and max, so the findings can say at what size the sub-millisecond claim stops holding.
- The assertions at `tests/ipc.test.ts:315` allow 100 of 2,000 calls to exceed 1 ms. Print how many calls exceeded 1 ms, and assert a bound on the accepted-call p95 measured while the consumer is running (it is only printed, at line 439).

### R5. A `SharedArrayBuffer`-backed view is borrowed as `&[u8]`

`napi-3.17.0/src/bindgen_runtime/js_values/arraybuffer.rs:1507` checks only the typed-array kind, then builds the slice with `slice::from_raw_parts`. Nothing rejects a `Uint8Array` over a `SharedArrayBuffer`, which a worker thread can write while Rust holds `&[u8]`: a data race that the immediate copy does not cure. Add a test that passes a `SharedArrayBuffer`-backed `Uint8Array` for each argument and records what happens (accepted or rejected). If it is accepted, either reject shared backing stores before a Rust slice exists, or record it as a soundness hole a product binding must close, with the cheapest way you found. Also record, from a test, that a Node `Buffer` is accepted and a `Uint8ClampedArray` or `Int8Array` is rejected.

### R6. Nothing proves the copy, and "arbitrary metadata" is UTF-8 only

- The tests never change the JS buffers after publishing. Publish, then overwrite both `meta` and `arrowIpc` in place, then verify: the original metadata and values must come back. That is the direct proof that Rust owns a copy when the call returns.
- `src/lib.rs:266` rejects metadata that is not UTF-8 when the frame is consumed, although publishing accepts any bytes. The prompt says arbitrary metadata, and its own `verifyNextBatch` returns `metaUtf8`. Add a test that publishes metadata containing `0xff` and asserts what happens, and record the limitation (or return the bytes as well).

### R7. Statements in `FINDINGS.md` that are wrong or stronger than their evidence

- `FINDINGS.md:19` and the table say "single allocation". Codex counts at least three allocations for each accepted publish: the payload buffer, the `Arc` in `arrow-buffer-60.2.0/src/buffer/immutable.rs:541`, and the owner `Box` in `bytes-1.12.2/src/bytes.rs:273` (`Bytes::from_owner`). Say "one payload allocation and one payload copy", or count allocations and report the number.
- `FINDINGS.md:118` says the decode "performed zero buffer copies". `zeroCopyAligned` proves that every buffer the decoded batches retain lies inside the frame, no more. Codex's counter-example: a dictionary delta is concatenated (`arrow-ipc-60.2.0/src/reader.rs:896`), and a later dictionary replacement can drop the copied data and leave the flag true; a `Null` column or an empty batch gives false with no copy. Narrow the wording. Add one dictionary-encoded `Utf8` column case (apache-arrow JS writes these readily) and report whether it decodes strictly and in-frame.
- `FINDINGS.md:135` says every type aligned to 8 or less decodes zero-copy; only `Utf8`, `Float64` and `Int32` were tested. Say so.
- The alignment is a property of the allocation, not of the frame's bytes. Say in the findings that the result is in-process only: a frame copied into a ring slot, a socket buffer or a file mapping keeps the alignment only if the destination has the same residue modulo 64 as the source, and the `+1` and `+8` controls already show what a shifted destination does.
- Compressed IPC is not merely untested: `Cargo.toml` enables neither `lz4` nor `zstd` in `arrow-ipc`. Say so.
- `FINDINGS.md:158` (the libuv pool), `FINDINGS.md:162` ("burning one core") and `FINDINGS.md:164` (macOS timer coalescing of 1 to 5 ms) are reasoning, not measurements. Label them as read or inferred. The manager's local macOS run shows lag p95 0.28 ms and max 1.21 ms, so the macOS figure quoted is not supported.
- `FINDINGS.md:183` counts nine `%` sites; Codex counts eight executable ones, the ninth being inside an error string.

## Not asked for

- `@uwdata/flechette` stays untested; leave it under "What could not be tested".
- No real socket or second process is needed.

## When done

`npm ci && npm test` passes on your machine, the output in `FINDINGS.md` is quoted again from the final commit, and you print `PUSHED <sha>` then `DONE <sha>`.
