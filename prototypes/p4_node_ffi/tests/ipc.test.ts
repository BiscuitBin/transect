import { performance } from 'node:perf_hooks'
import { describe, expect, it } from 'vitest'
import * as arrow from 'apache-arrow'
import {
  MockQueue,
  arrowBufferAlignment,
  currentThreadId,
  decimal128Layout,
  intervalMonthDayNanoLayout,
  probeRawNapiSliceLen,
} from '../index.js'

const textEncoder = new TextEncoder()

// Asserted performance bounds (documented and justified in FINDINGS.md):
// 1. Hypothesis claims sub-millisecond JS call overhead at ~100 KB (copy counted):
//    - p50 < 0.5 ms, p95 < 1.0 ms (strictly sub-millisecond).
//    - max < 25 ms allows for occasional OS preemption / V8 GC / page-fault spikes
//      in shared containers and across macOS/Linux hosts while still catching stalls.
const PUBLISH_P50_BOUND_MS = 0.5
const PUBLISH_P95_BOUND_MS = 1.0
const PUBLISH_MAX_BOUND_MS = 25.0

// 2. Event-loop lag bounds under concurrent 2,000-batch (~100 KB) publishing with
//    backpressure and a 5 ms setInterval timer (sampled through stopConsumer + 1 tick):
//    - p95 < 15 ms: timer jitter + small synchronous burst stay well below interactive
//      frame / heartbeat budgets, proving no V8 stall.
//    - max < 50 ms: proves no deadlock or unbounded stall even under OS scheduling jitter.
const LAG_P95_BOUND_MS = 15.0
const LAG_MAX_BOUND_MS = 50.0

function percentile(sorted: ReadonlyArray<number>, p: number): number {
  if (sorted.length === 0) return 0
  const idx = Math.min(sorted.length - 1, Math.ceil((p / 100) * sorted.length) - 1)
  return sorted[Math.max(0, idx)]!
}

function summarizeMs(samplesMs: ReadonlyArray<number>): {
  mean: number
  p50: number
  p95: number
  p99: number
  max: number
  over1ms: number
} {
  const sorted = [...samplesMs].sort((a, b) => a - b)
  const mean = sorted.reduce((a, b) => a + b, 0) / Math.max(1, sorted.length)
  const over1ms = sorted.filter((v) => v >= 1.0).length
  return {
    mean,
    p50: percentile(sorted, 50),
    p95: percentile(sorted, 95),
    p99: percentile(sorted, 99),
    max: sorted[sorted.length - 1] ?? 0,
    over1ms,
  }
}

function buildFidelityTable(): {
  table: arrow.Table
  ipcBytes: Uint8Array
  expectedNames: Array<string | null>
  expectedScores: Array<number | null>
  expectedCounts: Array<number | null>
} {
  const expectedNames: Array<string | null> = [
    'alpha',
    null,
    'gamma-long-string-for-offset-test',
    'δelta-unicode-東京',
    '',
    null,
    'zeta',
  ]
  const expectedScores: Array<number | null> = [
    1.5,
    2.25,
    null,
    -42.125,
    0,
    null,
    3.141592653589793,
  ]
  const expectedCounts: Array<number | null> = [
    10,
    null,
    30,
    -40,
    0,
    2147483647,
    -2147483648,
  ]

  const nameBuilder = arrow.makeBuilder({ type: new arrow.Utf8(), nullValues: [null] })
  for (const v of expectedNames) nameBuilder.append(v)

  const scoreBuilder = arrow.makeBuilder({ type: new arrow.Float64(), nullValues: [null] })
  for (const v of expectedScores) scoreBuilder.append(v)

  const countBuilder = arrow.makeBuilder({ type: new arrow.Int32(), nullValues: [null] })
  for (const v of expectedCounts) countBuilder.append(v)

  const table = new arrow.Table({
    name: nameBuilder.finish().toVector(),
    score: scoreBuilder.finish().toVector(),
    count: countBuilder.finish().toVector(),
  })
  const ipcBytes = arrow.tableToIPC(table, 'stream')

  return { table, ipcBytes, expectedNames, expectedScores, expectedCounts }
}

function buildApprox100KbPayload(): { ipcBytes: Uint8Array; rowCount: number } {
  // ~2,950 rows of nullable Utf8 (~20 B avg) + Float64 (8 B) + Int32 (4 B) + offsets (4 B) + bitmaps
  // produces an Arrow IPC stream right around 102-104 KB (~100 KiB).
  const rowCount = 2950
  const nameBuilder = arrow.makeBuilder({ type: new arrow.Utf8(), nullValues: [null] })
  const scoreBuilder = arrow.makeBuilder({ type: new arrow.Float64(), nullValues: [null] })
  const countBuilder = arrow.makeBuilder({ type: new arrow.Int32(), nullValues: [null] })

  for (let i = 0; i < rowCount; i++) {
    nameBuilder.append(i % 13 === 0 ? null : `event-payload-${String(i).padStart(6, '0')}`)
    scoreBuilder.append(i % 17 === 0 ? null : i * 0.125 - 100.5)
    countBuilder.append(i % 19 === 0 ? null : i - 1300)
  }

  const table = new arrow.Table({
    name: nameBuilder.finish().toVector(),
    score: scoreBuilder.finish().toVector(),
    count: countBuilder.finish().toVector(),
  })
  const ipcBytes = arrow.tableToIPC(table, 'stream')
  return { ipcBytes, rowCount }
}

function makeMisalignedSubarray(src: Uint8Array, byteOffset: number): Uint8Array {
  const backing = new ArrayBuffer(src.byteLength + byteOffset + 16)
  const view = new Uint8Array(backing, byteOffset, src.byteLength)
  view.set(src)
  return view
}

async function waitForNextIntervalTick(
  getSampleCount: () => number,
  targetCount: number,
  timeoutMs = 500,
): Promise<void> {
  const deadline = performance.now() + timeoutMs
  while (getSampleCount() < targetCount && performance.now() < deadline) {
    await new Promise<void>((resolve) => setTimeout(resolve, 1))
  }
}

async function runLagWorkload(opts: {
  targetBatches: number
  boundedCap: number
  burstLimit: number
  consumerDelayMicros: number
  intervalMs: number
  metaBytes: Uint8Array
  ipcBytes: Uint8Array
}): Promise<{
  elapsedMs: number
  backpressureRejects: number
  preStopLagSamplesMs: Array<number>
  allLagSamplesMs: Array<number>
  stopConsumerMs: number
  acceptedCallLatenciesMs: Array<number>
  stats: ReturnType<MockQueue['stopConsumer']>
}> {
  const queue = new MockQueue(opts.boundedCap)
  queue.startConsumer(opts.consumerDelayMicros)

  const allLagSamplesMs: Array<number> = []
  let lastTick = performance.now()
  const timer = setInterval(() => {
    const now = performance.now()
    const elapsed = now - lastTick
    lastTick = now
    allLagSamplesMs.push(Math.max(0, elapsed - opts.intervalMs))
  }, opts.intervalMs)

  const startMs = performance.now()
  let published = 0
  let backpressureRejects = 0
  const acceptedCallLatenciesMs: Array<number> = []
  let preStopLagSamplesMs: Array<number> = []
  let stopConsumerMs = 0
  let stats: ReturnType<MockQueue['stopConsumer']>

  try {
    while (published < opts.targetBatches) {
      let burstSent = 0
      let hitBackpressure = false
      while (published < opts.targetBatches && burstSent < opts.burstLimit) {
        const t0 = process.hrtime.bigint()
        const accepted = queue.tryPublishIpcBytes(opts.metaBytes, opts.ipcBytes)
        const dtMs = Number(process.hrtime.bigint() - t0) / 1e6
        if (accepted) {
          published += 1
          burstSent += 1
          acceptedCallLatenciesMs.push(dtMs)
        } else {
          backpressureRejects += 1
          hitBackpressure = true
          break
        }
      }
      if (hitBackpressure) {
        await new Promise<void>((resolve) => setTimeout(resolve, 1))
      } else {
        await new Promise<void>((resolve) => setImmediate(resolve))
      }
    }

    while (!queue.isEmpty()) {
      await new Promise<void>((resolve) => setTimeout(resolve, 1))
    }

    preStopLagSamplesMs = [...allLagSamplesMs]
    const samplesBeforeStop = allLagSamplesMs.length

    // Keep sampling THROUGH synchronous stopConsumer() and at least one further timer tick (R3)
    const stopT0 = performance.now()
    stats = queue.stopConsumer()
    stopConsumerMs = performance.now() - stopT0

    await waitForNextIntervalTick(() => allLagSamplesMs.length, samplesBeforeStop + 1)
  } finally {
    clearInterval(timer)
  }

  const elapsedMs = performance.now() - startMs
  return {
    elapsedMs,
    backpressureRejects,
    preStopLagSamplesMs,
    allLagSamplesMs,
    stopConsumerMs,
    acceptedCallLatenciesMs,
    stats,
  }
}

describe('Prototype 4: napi-rs raw Arrow IPC borrow & 64-byte alignment', () => {
  it('test_js_arrow_to_rust_alignment_and_fidelity', () => {
    const { ipcBytes, expectedNames, expectedScores, expectedCounts } = buildFidelityTable()
    const queue = new MockQueue(16)

    // Odd lengths mandated by prompt (1, 7, 31) plus 64-byte boundary edge cases (0, 48, 49, 64, 65)
    // Header is 16 bytes, so metaLen=48 hits exact 64-byte boundary (padding=0) and metaLen=49 needs padding=63.
    const metaCases = [
      { label: '1-byte odd', meta: 'a' },
      { label: '7-byte odd', meta: 'meta-07' },
      { label: '31-byte odd', meta: 'metadata-length-thirty-one-byte' },
      { label: '0-byte empty', meta: '' },
      { label: '48-byte exact boundary', meta: 'x'.repeat(48) },
      { label: '49-byte max padding (63)', meta: 'y'.repeat(49) },
      { label: '64-byte', meta: 'z'.repeat(64) },
      { label: '65-byte', meta: 'w'.repeat(65) },
    ]

    expect(arrowBufferAlignment() % 64).toBe(0)
    console.log(
      `[alignment] host arrow_buffer::alloc::ALIGNMENT=${arrowBufferAlignment()} bytes, ` +
        `fidelity IPC payload=${ipcBytes.byteLength} bytes`,
    )

    for (const { label, meta } of metaCases) {
      const metaBytes = textEncoder.encode(meta)
      expect(queue.tryPublishIpcBytes(metaBytes, ipcBytes)).toBe(true)

      const res = queue.verifyNextBatch()
      const expectedPad = (64 - ((16 + metaBytes.byteLength) % 64)) % 64

      console.log(
        `[alignment] case="${label}" metaLen=${metaBytes.byteLength} pad=${res.paddingBytes} ` +
          `arrowSliceMod64=${res.arrowSliceMod64} allInFrame=${res.allBuffersInFrame} ` +
          `allMod8=${res.allBuffersMod8} allMod64=${res.allBuffersMod64} ` +
          `checkedBuffers=${res.checkedBufferCount} bufferMods64=[${res.bufferAddrsMod64.join(',')}] ` +
          `zeroCopyAligned=${res.zeroCopyAligned}`,
      )

      expect(res.metaUtf8).toBe(meta)
      expect(res.rowCount).toBe(expectedNames.length)
      expect(res.batchCount).toBe(1)
      expect(res.paddingBytes).toBe(expectedPad)
      expect(res.arrowSliceMod64).toBe(0)
      expect(res.allBuffersInFrame).toBe(true)
      expect(res.allBuffersMod8).toBe(true)
      expect(res.checkedBufferCount).toBeGreaterThan(0)
      expect(res.zeroCopyAligned).toBe(true)

      // Exact schema and value fidelity across nullable Utf8, Float64, Int32
      expect(res.columnNames).toEqual(['name', 'score', 'count'])
      expect(res.columnTypes).toEqual(['Utf8', 'Float64', 'Int32'])
      expect(res.nullCounts).toEqual([2, 2, 1])
      expect(res.columnValues[0]).toEqual(expectedNames)
      expect(res.columnValues[1]).toEqual(
        expectedScores.map((v) => (v === null ? null : String(v))),
      )
      expect(res.columnValues[2]).toEqual(
        expectedCounts.map((v) => (v === null ? null : String(v))),
      )
    }

    // Verify non-zero-byteOffset JS Uint8Array subarray views (e.g., slab-pooled Buffers)
    const offsetMeta = makeMisalignedSubarray(textEncoder.encode('sub-007'), 5)
    const offsetIpc = makeMisalignedSubarray(ipcBytes, 3)
    expect(offsetMeta.byteOffset).toBe(5)
    expect(offsetIpc.byteOffset).toBe(3)
    expect(queue.tryPublishIpcBytes(offsetMeta, offsetIpc)).toBe(true)
    const subRes = queue.verifyNextBatch()
    expect(subRes.metaUtf8).toBe('sub-007')
    expect(subRes.rowCount).toBe(expectedNames.length)
    expect(subRes.arrowSliceMod64).toBe(0)
    expect(subRes.allBuffersInFrame).toBe(true)
    expect(subRes.zeroCopyAligned).toBe(true)
    expect(subRes.columnValues[0]).toEqual(expectedNames)

    // R6: Direct proof that Rust owns a copy when tryPublishIpcBytes returns:
    // mutate both JS buffers in place immediately after publish, then verify original data returns.
    const mutableMeta = new Uint8Array(textEncoder.encode('immutable-after-publish'))
    const mutableIpc = new Uint8Array(ipcBytes)
    expect(queue.tryPublishIpcBytes(mutableMeta, mutableIpc)).toBe(true)
    mutableMeta.fill(0x58) // overwrite with 'X'
    mutableIpc.fill(0x00) // zero entire Arrow IPC payload
    const postMutRes = queue.verifyNextBatch()
    expect(postMutRes.metaUtf8).toBe('immutable-after-publish')
    expect(postMutRes.rowCount).toBe(expectedNames.length)
    expect(postMutRes.zeroCopyAligned).toBe(true)
    expect(postMutRes.columnValues[0]).toEqual(expectedNames)
    expect(postMutRes.columnValues[1]).toEqual(
      expectedScores.map((v) => (v === null ? null : String(v))),
    )
    expect(postMutRes.columnValues[2]).toEqual(
      expectedCounts.map((v) => (v === null ? null : String(v))),
    )
    console.log('[copy-proof] JS buffers overwritten in place after publish; Rust retained exact metadata and values')

    // R6: Arbitrary non-UTF-8 metadata containing 0xff:
    // publishing accepts arbitrary bytes; verifyNextBatch (metaUtf8: string) rejects non-UTF-8;
    // verifyNextBatchRawMeta preserves and returns exact bytes.
    const binaryMeta = new Uint8Array([0x61, 0xff, 0x62])
    expect(queue.tryPublishIpcBytes(binaryMeta, ipcBytes)).toBe(true)
    let nonUtf8Err = ''
    try {
      queue.verifyNextBatch()
    } catch (err) {
      nonUtf8Err = err instanceof Error ? err.message : String(err)
    }
    console.log(`[binary-meta] verifyNextBatch(0xff) error="${nonUtf8Err}"`)
    expect(nonUtf8Err).toMatch(/metadata is not valid UTF-8/i)

    expect(queue.tryPublishIpcBytes(binaryMeta, ipcBytes)).toBe(true)
    const rawMetaRes = queue.verifyNextBatchRawMeta()
    expect(Array.from(rawMetaRes.metaBytes)).toEqual([0x61, 0xff, 0x62])
    expect(rawMetaRes.metaUtf8).toBeUndefined()
    expect(rawMetaRes.rowCount).toBe(expectedNames.length)
    expect(rawMetaRes.zeroCopyAligned).toBe(true)
    console.log(
      `[binary-meta] verifyNextBatchRawMeta bytes=[${Array.from(rawMetaRes.metaBytes).join(',')}] ` +
        `zeroCopyAligned=${rawMetaRes.zeroCopyAligned}`,
    )

    // R7: Dictionary-encoded Utf8 column (apache-arrow JS Dictionary<Int32, Utf8>)
    const expectedColors: Array<string | null> = [
      'red',
      'blue',
      null,
      'red',
      'green',
      'blue',
      'red',
    ]
    const dictBuilder = arrow.makeBuilder({
      type: new arrow.Dictionary(new arrow.Utf8(), new arrow.Int32()),
      nullValues: [null],
    })
    for (const c of expectedColors) dictBuilder.append(c)
    const dictTable = new arrow.Table({ color: dictBuilder.finish().toVector() })
    const dictIpc = arrow.tableToIPC(dictTable, 'stream')

    expect(queue.tryPublishIpcBytes(textEncoder.encode('dict-utf8'), dictIpc)).toBe(true)
    const dictRes = queue.verifyNextBatch(true)
    console.log(
      `[dictionary-utf8] ipcBytes=${dictIpc.byteLength} types=[${dictRes.columnTypes.join(',')}] ` +
        `rows=${dictRes.rowCount} allInFrame=${dictRes.allBuffersInFrame} ` +
        `allMod8=${dictRes.allBuffersMod8} allMod64=${dictRes.allBuffersMod64} ` +
        `checkedBuffers=${dictRes.checkedBufferCount} bufferMods64=[${dictRes.bufferAddrsMod64.join(',')}] ` +
        `zeroCopyAligned=${dictRes.zeroCopyAligned}`,
    )
    expect(dictRes.rowCount).toBe(expectedColors.length)
    expect(dictRes.zeroCopyAligned).toBe(true)
    expect(dictRes.allBuffersInFrame).toBe(true)
    expect(dictRes.allBuffersMod8).toBe(true)
    expect(dictRes.columnValues[0]).toEqual(expectedColors)
  })

  it('test_decimal128_alignment_and_interval_layout', () => {
    // R1: Verify Rust layout of IntervalMonthDayNano (size=16, align=8) vs Decimal128 (size=16, align=16)
    const intervalLayout = intervalMonthDayNanoLayout()
    const decLayout = decimal128Layout()
    console.log(
      `[type-layouts] IntervalMonthDayNano={size:${intervalLayout.size}, align:${intervalLayout.align}} ` +
        `Decimal128={size:${decLayout.size}, align:${decLayout.align}}`,
    )
    expect(intervalLayout).toEqual({ size: 16, align: 8 })
    expect(decLayout).toEqual({ size: 16, align: 16 })

    // R1: Measure the 27 Decimal128 table shapes produced by apache-arrow JS
    const rowCounts = [1, 2, 3, 4, 5, 7, 9, 16, 17] as const
    const leads = ['none', 'int32', 'utf8'] as const
    const metaBytes = textEncoder.encode('dec128')
    const queue = new MockQueue(8)

    let passCount = 0
    let failCount = 0
    let noLeadPassCount = 0
    let loggedExampleFail = false

    for (const rows of rowCounts) {
      for (const lead of leads) {
        const decBuilder = arrow.makeBuilder({
          type: new arrow.Decimal(2, 20, 128),
          nullValues: [null],
        })
        for (let i = 0; i < rows; i++) {
          decBuilder.append((i + 1) % 4 === 0 ? null : new Uint32Array([i * 100 + 25, 0, 0, 0]))
        }

        let table: arrow.Table
        if (lead === 'none') {
          table = new arrow.Table({ amount: decBuilder.finish().toVector() })
        } else if (lead === 'int32') {
          const i32Builder = arrow.makeBuilder({ type: new arrow.Int32(), nullValues: [null] })
          for (let i = 0; i < rows; i++) i32Builder.append(i)
          table = new arrow.Table({
            id: i32Builder.finish().toVector(),
            amount: decBuilder.finish().toVector(),
          })
        } else {
          const sBuilder = arrow.makeBuilder({ type: new arrow.Utf8(), nullValues: [null] })
          for (let i = 0; i < rows; i++) sBuilder.append(`row-${i}`)
          table = new arrow.Table({
            label: sBuilder.finish().toVector(),
            amount: decBuilder.finish().toVector(),
          })
        }

        const ipcBytes = arrow.tableToIPC(table, 'stream')
        expect(queue.tryPublishIpcBytes(metaBytes, ipcBytes)).toBe(true)

        try {
          const res = queue.verifyNextBatch(true)
          passCount += 1
          if (lead === 'none') noLeadPassCount += 1
          expect(res.rowCount).toBe(rows)
          expect(res.arrowSliceMod64).toBe(0)
          expect(res.zeroCopyAligned).toBe(true)
          if ((rows === 1 && lead === 'none') || (rows === 3 && lead === 'int32')) {
            console.log(
              `[decimal128] rows=${rows} lead=${lead} ipcBytes=${ipcBytes.byteLength}: PASS ` +
                `types=[${res.columnTypes.join(',')}] zeroCopyAligned=${res.zeroCopyAligned} ` +
                `bufferMods64=[${res.bufferAddrsMod64.join(',')}]`,
            )
          }
        } catch (err) {
          failCount += 1
          const msg = err instanceof Error ? err.message : String(err)
          expect(msg).toMatch(/expected alignment of 16/i)

          // Same payload with requireAlignment=false must decode via copy (allBuffersInFrame === false)
          expect(queue.tryPublishIpcBytes(metaBytes, ipcBytes)).toBe(true)
          const fallback = queue.verifyNextBatch(false)
          expect(fallback.rowCount).toBe(rows)
          expect(fallback.arrowSliceMod64).toBe(0)
          expect(fallback.allBuffersInFrame).toBe(false)
          expect(fallback.zeroCopyAligned).toBe(false)

          if (!loggedExampleFail || (rows === 1 && lead === 'int32')) {
            loggedExampleFail = true
            console.log(
              `[decimal128] rows=${rows} lead=${lead} ipcBytes=${ipcBytes.byteLength}: FAIL ${msg} | ` +
                `requireAlignment=false: rows=${fallback.rowCount} allInFrame=${fallback.allBuffersInFrame} ` +
                `zeroCopyAligned=${fallback.zeroCopyAligned}`,
            )
          }
        }
      }
    }

    console.log(
      `[decimal128] SUMMARY Decimal128 shapes: pass=${passCount} fail=${failCount} of ${rowCounts.length * leads.length} ` +
        `(no-lead pass=${noLeadPassCount}/${rowCounts.length})`,
    )
    expect(passCount + failCount).toBe(rowCounts.length * leads.length)
    expect(failCount).toBeGreaterThan(0)
    expect(noLeadPassCount).toBe(rowCounts.length)
  })

  it('test_negative_control_misaligned_ipc_fails_alignment_check', () => {
    const { ipcBytes, expectedNames } = buildFidelityTable()
    const metaBytes = textEncoder.encode('negctrl')
    const queue = new MockQueue(8)

    // Negative control 1: +1 byte past 64-byte boundary -> violates 4-byte & 8-byte alignment.
    expect(queue.tryPublishMisalignedIpcBytes(metaBytes, ipcBytes, 1)).toBe(true)
    let err1Message = ''
    try {
      queue.verifyNextBatch(true)
    } catch (err) {
      err1Message = err instanceof Error ? err.message : String(err)
    }
    console.log(`[negative-control +1B, requireAlignment=true] error="${err1Message}"`)
    expect(err1Message).toMatch(/Misaligned buffers/i)

    // Negative control 2: +4 bytes past 64-byte boundary -> Float64 (align 8) fails.
    expect(queue.tryPublishMisalignedIpcBytes(metaBytes, ipcBytes, 4)).toBe(true)
    let err4Message = ''
    try {
      queue.verifyNextBatch(true)
    } catch (err) {
      err4Message = err instanceof Error ? err.message : String(err)
    }
    console.log(`[negative-control +4B, requireAlignment=true] error="${err4Message}"`)
    expect(err4Message).toMatch(/Misaligned buffers.*Float64.*expected alignment of 8/i)

    // Negative control 3: +1 byte with requireAlignment=false -> arrow-rs copies via align_buffers(),
    // proving our allBuffersInFrame pointer-range check detects copies.
    expect(queue.tryPublishMisalignedIpcBytes(metaBytes, ipcBytes, 1)).toBe(true)
    const fallbackRes = queue.verifyNextBatch(false)
    console.log(
      `[negative-control +1B, requireAlignment=false] arrowSliceMod64=${fallbackRes.arrowSliceMod64} ` +
        `allInFrame=${fallbackRes.allBuffersInFrame} checkedBuffers=${fallbackRes.checkedBufferCount} ` +
        `zeroCopyAligned=${fallbackRes.zeroCopyAligned}`,
    )
    expect(fallbackRes.rowCount).toBe(expectedNames.length)
    expect(fallbackRes.arrowSliceMod64).toBe(1)
    expect(fallbackRes.allBuffersInFrame).toBe(false)
    expect(fallbackRes.zeroCopyAligned).toBe(false)

    // Negative control 4: +8 bytes past 64-byte boundary -> arrow-rs with_require_alignment(true)
    // SUCCEEDS because arrow-rs enforces Rust element alignment (<= 8 bytes here), NOT 64-byte alignment;
    // our explicit arrowSliceMod64 == 0 check catches it (zeroCopyAligned=false).
    expect(queue.tryPublishMisalignedIpcBytes(metaBytes, ipcBytes, 8)).toBe(true)
    const mod8Res = queue.verifyNextBatch(true)
    console.log(
      `[negative-control +8B, requireAlignment=true] arrowSliceMod64=${mod8Res.arrowSliceMod64} ` +
        `allInFrame=${mod8Res.allBuffersInFrame} allMod8=${mod8Res.allBuffersMod8} ` +
        `allMod64=${mod8Res.allBuffersMod64} zeroCopyAligned=${mod8Res.zeroCopyAligned}`,
    )
    expect(mod8Res.rowCount).toBe(expectedNames.length)
    expect(mod8Res.arrowSliceMod64).toBe(8)
    expect(mod8Res.allBuffersInFrame).toBe(true)
    expect(mod8Res.allBuffersMod8).toBe(true)
    expect(mod8Res.allBuffersMod64).toBe(false)
    expect(mod8Res.zeroCopyAligned).toBe(false)
  })

  it('test_typed_array_and_shared_array_buffer_guards', () => {
    // R5: Verify upstream napi &[u8] accepts SharedArrayBuffer, while UnsharedUint8Slice rejects it
    // before any Rust &[u8] slice exists; verify Buffer is accepted and Uint8ClampedArray/Int8Array rejected.
    const { ipcBytes, expectedNames } = buildFidelityTable()
    const normalMeta = textEncoder.encode('guard-ok')
    const queue = new MockQueue(8)

    const sabMetaBacking = new SharedArrayBuffer(normalMeta.byteLength)
    const sabMeta = new Uint8Array(sabMetaBacking)
    sabMeta.set(normalMeta)

    const sabIpcBacking = new SharedArrayBuffer(ipcBytes.byteLength)
    const sabIpc = new Uint8Array(sabIpcBacking)
    sabIpc.set(ipcBytes)

    // Confirm upstream napi 3.17.0 FromNapiValue for &[u8] accepts SharedArrayBuffer (the hole we close)
    const upstreamAcceptedLen = probeRawNapiSliceLen(sabMeta)
    expect(upstreamAcceptedLen).toBe(normalMeta.byteLength)

    // MockQueue::tryPublishIpcBytes MUST reject SharedArrayBuffer for both meta and arrowIpc
    let sabMetaErr = ''
    try {
      queue.tryPublishIpcBytes(sabMeta, ipcBytes)
    } catch (err) {
      sabMetaErr = err instanceof Error ? err.message : String(err)
    }
    expect(sabMetaErr).toMatch(/SharedArrayBuffer/i)

    let sabIpcErr = ''
    try {
      queue.tryPublishIpcBytes(normalMeta, sabIpc)
    } catch (err) {
      sabIpcErr = err instanceof Error ? err.message : String(err)
    }
    expect(sabIpcErr).toMatch(/SharedArrayBuffer/i)

    // Node Buffer backed by SharedArrayBuffer is also rejected
    const sabNodeBuf = Buffer.from(sabMetaBacking)
    expect(() => queue.tryPublishIpcBytes(sabNodeBuf, ipcBytes)).toThrow(/SharedArrayBuffer/i)

    // Detached ArrayBuffer-backed Uint8Array is rejected
    const detachable = new ArrayBuffer(16)
    const detachedView = new Uint8Array(detachable)
    detachable.transfer()
    let detachedErr = ''
    try {
      queue.tryPublishIpcBytes(detachedView, ipcBytes)
    } catch (err) {
      detachedErr = err instanceof Error ? err.message : String(err)
    }
    expect(detachedErr).toMatch(/Detached ArrayBuffer/i)

    // Normal Node Buffer is accepted (subclass of Uint8Array backed by regular ArrayBuffer)
    const nodeMetaBuf = Buffer.from('node-buffer-meta', 'utf8')
    const nodeIpcBuf = Buffer.from(ipcBytes)
    expect(queue.tryPublishIpcBytes(nodeMetaBuf, nodeIpcBuf)).toBe(true)
    const bufRes = queue.verifyNextBatch(true)
    expect(bufRes.metaUtf8).toBe('node-buffer-meta')
    expect(bufRes.rowCount).toBe(expectedNames.length)
    expect(bufRes.zeroCopyAligned).toBe(true)

    // Uint8ClampedArray and Int8Array are rejected for both arguments
    const clamped = new Uint8ClampedArray(normalMeta)
    const signed = new Int8Array(normalMeta.byteLength)
    expect(() =>
      queue.tryPublishIpcBytes(clamped as unknown as Uint8Array, ipcBytes),
    ).toThrow(/Expected Uint8Array/i)
    expect(() =>
      queue.tryPublishIpcBytes(normalMeta, clamped as unknown as Uint8Array),
    ).toThrow(/Expected Uint8Array/i)
    expect(() =>
      queue.tryPublishIpcBytes(signed as unknown as Uint8Array, ipcBytes),
    ).toThrow(/Expected Uint8Array/i)
    expect(() =>
      queue.tryPublishIpcBytes(normalMeta, signed as unknown as Uint8Array),
    ).toThrow(/Expected Uint8Array/i)

    console.log(
      `[type-guards] upstream &[u8] accepted SharedArrayBuffer (len=${upstreamAcceptedLen}) | ` +
        `tryPublishIpcBytes rejected SharedArrayBuffer (meta="${sabMetaErr}", arrowIpc="${sabIpcErr}"), ` +
        `rejected detached ArrayBuffer ("${detachedErr}"), accepted Node Buffer, ` +
        `rejected Uint8ClampedArray & Int8Array`,
    )
  })

  it('test_publish_call_overhead_at_100kb', () => {
    const { ipcBytes, rowCount } = buildApprox100KbPayload()
    expect(ipcBytes.byteLength).toBeGreaterThanOrEqual(100_000)
    expect(ipcBytes.byteLength).toBeLessThanOrEqual(120_000)

    const metaBytes = textEncoder.encode('bench-meta-31-bytes-odd-length!')
    const totalCalls = 2000

    // R4 Part A: Cold timing — frames held in queue (never freed during timing), no warmup on this queue
    const coldQueue = new MockQueue(totalCalls + 16)
    const coldLatenciesMs: Array<number> = []
    for (let i = 0; i < totalCalls; i++) {
      const t0 = process.hrtime.bigint()
      const ok = coldQueue.tryPublishIpcBytes(metaBytes, ipcBytes)
      const dtNs = Number(process.hrtime.bigint() - t0)
      expect(ok).toBe(true)
      coldLatenciesMs.push(dtNs / 1e6)
    }
    coldQueue.startConsumer(0)
    const coldDrain = coldQueue.stopConsumer()
    expect(coldDrain.batchesProcessed).toBe(totalCalls)
    expect(coldDrain.zeroCopyAlignedCount).toBe(totalCalls)
    expect(coldDrain.errorCount).toBe(0)
    expect(coldDrain.totalRows).toBe(totalCalls * rowCount)

    const coldStats = summarizeMs(coldLatenciesMs)
    console.log(
      `[publish-latency-cold] calls=${totalCalls} payloadBytes=${ipcBytes.byteLength} rows=${rowCount} ` +
        `mean=${(coldStats.mean * 1000).toFixed(1)}us p50=${(coldStats.p50 * 1000).toFixed(1)}us ` +
        `p95=${(coldStats.p95 * 1000).toFixed(1)}us p99=${(coldStats.p99 * 1000).toFixed(1)}us ` +
        `max=${(coldStats.max * 1000).toFixed(1)}us over1ms=${coldStats.over1ms}/${totalCalls} ` +
        `(bounds: p50<${PUBLISH_P95_BOUND_MS}ms, p95<${PUBLISH_P95_BOUND_MS}ms, max<${PUBLISH_MAX_BOUND_MS}ms)`,
    )
    expect(coldStats.p50).toBeLessThan(PUBLISH_P95_BOUND_MS)
    expect(coldStats.p95).toBeLessThan(PUBLISH_P95_BOUND_MS)
    expect(coldStats.max).toBeLessThan(PUBLISH_MAX_BOUND_MS)

    // R4 Part B: Warm timing — warmup + drained rounds reusing allocator pages
    const chunkSize = 500
    const rounds = 4
    const warmQueue = new MockQueue(chunkSize + 16)
    for (let i = 0; i < 100; i++) {
      expect(warmQueue.tryPublishIpcBytes(metaBytes, ipcBytes)).toBe(true)
    }
    warmQueue.startConsumer(0)
    const warmupStats = warmQueue.stopConsumer()
    expect(warmupStats.batchesProcessed).toBe(100)
    expect(warmupStats.errorCount).toBe(0)

    const warmLatenciesMs: Array<number> = []
    let verifiedBatches = 0
    for (let r = 0; r < rounds; r++) {
      for (let i = 0; i < chunkSize; i++) {
        const t0 = process.hrtime.bigint()
        const ok = warmQueue.tryPublishIpcBytes(metaBytes, ipcBytes)
        const dtNs = Number(process.hrtime.bigint() - t0)
        expect(ok).toBe(true)
        warmLatenciesMs.push(dtNs / 1e6)
      }
      warmQueue.startConsumer(0)
      const drainStats = warmQueue.stopConsumer()
      expect(drainStats.batchesProcessed).toBe(chunkSize)
      expect(drainStats.zeroCopyAlignedCount).toBe(chunkSize)
      expect(drainStats.errorCount).toBe(0)
      expect(drainStats.totalRows).toBe(chunkSize * rowCount)
      verifiedBatches += drainStats.batchesProcessed
    }

    expect(verifiedBatches).toBe(totalCalls)
    const warmStats = summarizeMs(warmLatenciesMs)
    console.log(
      `[publish-latency-warm] calls=${totalCalls} payloadBytes=${ipcBytes.byteLength} rows=${rowCount} ` +
        `mean=${(warmStats.mean * 1000).toFixed(1)}us p50=${(warmStats.p50 * 1000).toFixed(1)}us ` +
        `p95=${(warmStats.p95 * 1000).toFixed(1)}us p99=${(warmStats.p99 * 1000).toFixed(1)}us ` +
        `max=${(warmStats.max * 1000).toFixed(1)}us over1ms=${warmStats.over1ms}/${totalCalls} ` +
        `(bounds: p50<${PUBLISH_P50_BOUND_MS}ms, p95<${PUBLISH_P95_BOUND_MS}ms, max<${PUBLISH_MAX_BOUND_MS}ms)`,
    )
    expect(warmStats.p50).toBeLessThan(PUBLISH_P50_BOUND_MS)
    expect(warmStats.p95).toBeLessThan(PUBLISH_P95_BOUND_MS)
    expect(warmStats.max).toBeLessThan(PUBLISH_MAX_BOUND_MS)

    // R4 Part C: Payload-size sweep (printed, not asserted) — 8 B, 1 KB, 100 KB, 1 MB, 8 MB
    const sweepCases = [
      { label: '8B', bytes: 8, coldCalls: 500, warmCalls: 500 },
      { label: '1KB', bytes: 1024, coldCalls: 500, warmCalls: 500 },
      { label: '100KB', bytes: 102_400, coldCalls: 200, warmCalls: 200 },
      { label: '1MB', bytes: 1_048_576, coldCalls: 64, warmCalls: 64 },
      { label: '8MB', bytes: 8_388_608, coldCalls: 16, warmCalls: 16 },
    ] as const

    for (const sc of sweepCases) {
      const payload = new Uint8Array(sc.bytes)
      payload.fill(0x2a)

      // Cold: hold all frames during timing so each call gets fresh memory
      const qCold = new MockQueue(sc.coldCalls + 4)
      const cTimes: Array<number> = []
      for (let i = 0; i < sc.coldCalls; i++) {
        const t0 = process.hrtime.bigint()
        const ok = qCold.tryPublishIpcBytes(metaBytes, payload)
        const dtMs = Number(process.hrtime.bigint() - t0) / 1e6
        expect(ok).toBe(true)
        cTimes.push(dtMs)
      }
      expect(qCold.drainRaw()).toBe(sc.coldCalls)
      const cs = summarizeMs(cTimes)

      // Warm: single-slot drain each call so allocator reuses hot pages
      const qWarm = new MockQueue(4)
      for (let i = 0; i < 8; i++) {
        expect(qWarm.tryPublishIpcBytes(metaBytes, payload)).toBe(true)
        qWarm.drainRaw()
      }
      const wTimes: Array<number> = []
      for (let i = 0; i < sc.warmCalls; i++) {
        const t0 = process.hrtime.bigint()
        const ok = qWarm.tryPublishIpcBytes(metaBytes, payload)
        const dtMs = Number(process.hrtime.bigint() - t0) / 1e6
        expect(ok).toBe(true)
        wTimes.push(dtMs)
        qWarm.drainRaw()
      }
      const ws = summarizeMs(wTimes)

      console.log(
        `[size-sweep] size=${sc.label} (${sc.bytes} B) | ` +
          `cold(n=${sc.coldCalls}): p50=${(cs.p50 * 1000).toFixed(1)}us p95=${(cs.p95 * 1000).toFixed(1)}us max=${(cs.max * 1000).toFixed(1)}us over1ms=${cs.over1ms} | ` +
          `warm(n=${sc.warmCalls}): p50=${(ws.p50 * 1000).toFixed(1)}us p95=${(ws.p95 * 1000).toFixed(1)}us max=${(ws.max * 1000).toFixed(1)}us over1ms=${ws.over1ms}`,
      )
    }
  })

  it('test_backpressure_and_event_loop_lag', async () => {
    const { ipcBytes, rowCount } = buildApprox100KbPayload()
    const metaBytes = textEncoder.encode('lag-test-meta-7')

    // Part A: Deterministic full-queue backpressure (no consumer running)
    const fullQueueCap = 8
    const fullQueue = new MockQueue(fullQueueCap)
    for (let i = 0; i < fullQueueCap; i++) {
      expect(fullQueue.tryPublishIpcBytes(metaBytes, ipcBytes)).toBe(true)
    }
    expect(fullQueue.isFull()).toBe(true)
    expect(fullQueue.len()).toBe(fullQueueCap)

    const rejectLatenciesUs: Array<number> = []
    for (let i = 0; i < 100; i++) {
      const t0 = process.hrtime.bigint()
      const accepted = fullQueue.tryPublishIpcBytes(metaBytes, ipcBytes)
      const dtUs = Number(process.hrtime.bigint() - t0) / 1e3
      expect(accepted).toBe(false)
      rejectLatenciesUs.push(dtUs)
    }
    rejectLatenciesUs.sort((a, b) => a - b)
    const rejectMaxUs = rejectLatenciesUs[rejectLatenciesUs.length - 1]!
    const rejectP95Us = percentile(rejectLatenciesUs, 95)
    console.log(
      `[backpressure-full] cap=${fullQueueCap} rejectedCalls=100 ` +
        `p95=${rejectP95Us.toFixed(2)}us max=${rejectMaxUs.toFixed(2)}us`,
    )
    expect(rejectP95Us).toBeLessThan(1000)

    const popped = fullQueue.verifyNextBatch()
    expect(popped.zeroCopyAligned).toBe(true)
    expect(popped.rowCount).toBe(rowCount)
    expect(fullQueue.isFull()).toBe(false)
    expect(fullQueue.tryPublishIpcBytes(metaBytes, ipcBytes)).toBe(true)

    // Part B: 2,000 batches (~100 KB each) with dedicated Rust OS thread consumer & 5 ms timer drift,
    // kept active THROUGH stopConsumer() and one further tick (R3 + R4).
    const targetBatches = 2000
    const boundedCap = 16
    const burstLimitPerTurn = 4
    const consumerDelayMicros = 150
    const intervalMs = 5
    const mainThreadId = currentThreadId()

    const run = await runLagWorkload({
      targetBatches,
      boundedCap,
      burstLimit: burstLimitPerTurn,
      consumerDelayMicros,
      intervalMs,
      metaBytes,
      ipcBytes,
    })

    const preStopLag = summarizeMs(run.preStopLagSamplesMs)
    const allLag = summarizeMs(run.allLagSamplesMs)
    const callStats = summarizeMs(run.acceptedCallLatenciesMs)

    console.log(
      `[event-loop-lag] published=${targetBatches} payloadBytes=${ipcBytes.byteLength} ` +
        `totalMB=${((targetBatches * ipcBytes.byteLength) / (1024 * 1024)).toFixed(1)} ` +
        `elapsed=${run.elapsedMs.toFixed(1)}ms backpressureRejects=${run.backpressureRejects} ` +
        `preStop(n=${run.preStopLagSamplesMs.length}: p95=${preStopLag.p95.toFixed(2)}ms max=${preStopLag.max.toFixed(2)}ms) ` +
        `withStop(n=${run.allLagSamplesMs.length}: p50=${allLag.p50.toFixed(2)}ms p95=${allLag.p95.toFixed(2)}ms max=${allLag.max.toFixed(2)}ms stopConsumer=${run.stopConsumerMs.toFixed(2)}ms) ` +
        `(bounds: p95<${LAG_P95_BOUND_MS}ms, max<${LAG_MAX_BOUND_MS}ms)`,
    )
    console.log(
      `[event-loop-lag] under-load publish p50=${(callStats.p50 * 1000).toFixed(1)}us ` +
        `p95=${(callStats.p95 * 1000).toFixed(1)}us max=${(callStats.max * 1000).toFixed(1)}us ` +
        `over1ms=${callStats.over1ms}/${targetBatches} (bound: p95<${PUBLISH_P95_BOUND_MS}ms) | ` +
        `mainThread=${mainThreadId} consumerThread="${run.stats.consumerThreadName}"(${run.stats.consumerThreadId}) ` +
        `decoded=${run.stats.batchesProcessed} zeroCopyAligned=${run.stats.zeroCopyAlignedCount} ` +
        `allMod8=${run.stats.allBuffersMod8Count} allMod64=${run.stats.allBuffersMod64Count} errors=${run.stats.errorCount}`,
    )

    expect(run.stats.consumerThreadName).toBe('p4-loopback-consumer')
    expect(run.stats.consumerThreadId).not.toBe(mainThreadId)
    expect(run.stats.batchesProcessed).toBe(targetBatches)
    expect(run.stats.totalRows).toBe(targetBatches * rowCount)
    expect(run.stats.zeroCopyAlignedCount).toBe(targetBatches)
    expect(run.stats.allBuffersMod8Count).toBe(targetBatches)
    expect(run.stats.errorCount).toBe(0)
    expect(run.stats.firstError).toBeUndefined()
    expect(run.backpressureRejects).toBeGreaterThan(0)
    expect(run.allLagSamplesMs.length).toBeGreaterThanOrEqual(20)
    expect(run.allLagSamplesMs.length).toBeGreaterThan(run.preStopLagSamplesMs.length)
    expect(allLag.p95).toBeLessThan(LAG_P95_BOUND_MS)
    expect(allLag.max).toBeLessThan(LAG_MAX_BOUND_MS)
    // R4: Assert accepted-call p95 measured while the consumer is actively running
    expect(callStats.p95).toBeLessThan(PUBLISH_P95_BOUND_MS)

    // Part C (R3): Burst-limit sweep (printed, not asserted): 1, 4, 64, and "until-full"
    const burstSweep: Array<{ label: string; burstLimit: number }> = [
      { label: '1', burstLimit: 1 },
      { label: '4', burstLimit: 4 },
      { label: '64', burstLimit: 64 },
      { label: 'until-full', burstLimit: Number.POSITIVE_INFINITY },
    ]
    for (const item of burstSweep) {
      const sRun = await runLagWorkload({
        targetBatches: 1000,
        boundedCap,
        burstLimit: item.burstLimit,
        consumerDelayMicros,
        intervalMs,
        metaBytes,
        ipcBytes,
      })
      const sLag = summarizeMs(sRun.allLagSamplesMs)
      const sCall = summarizeMs(sRun.acceptedCallLatenciesMs)
      expect(sRun.stats.batchesProcessed).toBe(1000)
      expect(sRun.stats.errorCount).toBe(0)
      console.log(
        `[burst-sweep] burstLimit=${item.label} batches=1000 elapsed=${sRun.elapsedMs.toFixed(1)}ms ` +
          `rejects=${sRun.backpressureRejects} lagSamples=${sRun.allLagSamplesMs.length} ` +
          `lagP95=${sLag.p95.toFixed(2)}ms lagMax=${sLag.max.toFixed(2)}ms ` +
          `stopConsumer=${sRun.stopConsumerMs.toFixed(2)}ms publishP95=${(sCall.p95 * 1000).toFixed(1)}us`,
      )
    }
  })

  it('test_shutdown_join_stall_on_js_thread', async () => {
    // R3: Measure the event-loop stall caused by stopConsumer()'s synchronous JoinHandle::join()
    // when a single queued frame takes delayMicros = 100_000 (100 ms) on the consumer thread.
    const { ipcBytes } = buildFidelityTable()
    const metaBytes = textEncoder.encode('stall')
    const intervalMs = 5
    const delayMicros = 100_000

    const queue = new MockQueue(4)
    queue.startConsumer(delayMicros)

    const lagSamplesMs: Array<number> = []
    let lastTick = performance.now()
    const timer = setInterval(() => {
      const now = performance.now()
      const elapsed = now - lastTick
      lastTick = now
      lagSamplesMs.push(Math.max(0, elapsed - intervalMs))
    }, intervalMs)

    let stopDurationMs = 0
    let stats: ReturnType<MockQueue['stopConsumer']>

    try {
      expect(queue.tryPublishIpcBytes(metaBytes, ipcBytes)).toBe(true)
      // Wait briefly so the consumer pops the frame and enters its 100 ms sleep
      await new Promise<void>((resolve) => setTimeout(resolve, 15))
      expect(queue.isEmpty()).toBe(true)

      const beforeStopSamples = lagSamplesMs.length
      const t0 = performance.now()
      stats = queue.stopConsumer()
      stopDurationMs = performance.now() - t0

      await waitForNextIntervalTick(() => lagSamplesMs.length, beforeStopSamples + 1)
    } finally {
      clearInterval(timer)
    }

    const lagStats = summarizeMs(lagSamplesMs)
    console.log(
      `[shutdown-stall] queuedFrames=1 delayMicros=${delayMicros} ` +
        `stopConsumerMs=${stopDurationMs.toFixed(2)}ms lagSamples=${lagSamplesMs.length} ` +
        `lagP95=${lagStats.p95.toFixed(2)}ms lagMax=${lagStats.max.toFixed(2)}ms ` +
        `decoded=${stats.batchesProcessed}`,
    )

    expect(stats.batchesProcessed).toBe(1)
    expect(stats.errorCount).toBe(0)
    // Assert the stall is real (not masked): synchronous join blocks the V8 thread for the remaining sleep
    expect(stopDurationMs).toBeGreaterThanOrEqual(50)
    expect(lagStats.max).toBeGreaterThanOrEqual(50)
  })
})
