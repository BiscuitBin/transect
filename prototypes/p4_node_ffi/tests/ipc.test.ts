import { performance } from 'node:perf_hooks'
import { describe, expect, it } from 'vitest'
import * as arrow from 'apache-arrow'
import {
  MockQueue,
  arrowBufferAlignment,
  currentThreadId,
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
//    backpressure and a 5 ms setInterval timer:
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

    // Also verify non-zero-byteOffset JS Uint8Array subarray views (e.g., slab-pooled Buffers)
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
  })

  it('test_negative_control_misaligned_ipc_fails_alignment_check', () => {
    const { ipcBytes, expectedNames } = buildFidelityTable()
    const metaBytes = textEncoder.encode('negctrl')
    const queue = new MockQueue(8)

    // Negative control 1: +1 byte past 64-byte boundary -> violates 4-byte & 8-byte alignment.
    // StreamDecoder::with_require_alignment(true) MUST reject with Misaligned buffers error.
    expect(queue.tryPublishMisalignedIpcBytes(metaBytes, ipcBytes, 1)).toBe(true)
    let err1Message = ''
    try {
      queue.verifyNextBatch(true)
    } catch (err) {
      err1Message = err instanceof Error ? err.message : String(err)
    }
    console.log(`[negative-control +1B, requireAlignment=true] error="${err1Message}"`)
    expect(err1Message).toMatch(/Misaligned buffers/i)

    // Negative control 2: +4 bytes past 64-byte boundary -> Int32/Utf8 offsets (align 4) pass,
    // but Float64 (align 8) MUST fail StreamDecoder::with_require_alignment(true).
    expect(queue.tryPublishMisalignedIpcBytes(metaBytes, ipcBytes, 4)).toBe(true)
    let err4Message = ''
    try {
      queue.verifyNextBatch(true)
    } catch (err) {
      err4Message = err instanceof Error ? err.message : String(err)
    }
    console.log(`[negative-control +4B, requireAlignment=true] error="${err4Message}"`)
    expect(err4Message).toMatch(/Misaligned buffers.*Float64.*expected alignment of 8/i)

    // Negative control 3: +1 byte with requireAlignment=false -> arrow-rs silently copies misaligned
    // buffers via align_buffers(), proving our allBuffersInFrame pointer-range check detects copies.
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
    // SUCCEEDS because arrow-rs enforces Rust element alignment (<= 8 bytes for Utf8/Int32/Float64),
    // NOT 64-byte SIMD alignment; our explicit arrowSliceMod64 == 0 check catches it (zeroCopyAligned=false).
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

  it('test_publish_call_overhead_at_100kb', () => {
    const { ipcBytes, rowCount } = buildApprox100KbPayload()
    expect(ipcBytes.byteLength).toBeGreaterThanOrEqual(100_000)
    expect(ipcBytes.byteLength).toBeLessThanOrEqual(120_000)

    const metaBytes = textEncoder.encode('bench-meta-31-bytes-odd-length!')
    const chunkSize = 500
    const rounds = 4
    const totalCalls = chunkSize * rounds
    const queue = new MockQueue(chunkSize + 16)

    // Warmup 100 accepted calls (not recorded)
    for (let i = 0; i < 100; i++) {
      expect(queue.tryPublishIpcBytes(metaBytes, ipcBytes)).toBe(true)
    }
    queue.startConsumer(0)
    const warmupStats = queue.stopConsumer()
    expect(warmupStats.batchesProcessed).toBe(100)
    expect(warmupStats.errorCount).toBe(0)

    // Measure 2,000 accepted tryPublishIpcBytes calls with the full ~100 KB aligned copy counted
    const latenciesMs: Array<number> = []
    let verifiedBatches = 0

    for (let r = 0; r < rounds; r++) {
      for (let i = 0; i < chunkSize; i++) {
        const t0 = process.hrtime.bigint()
        const ok = queue.tryPublishIpcBytes(metaBytes, ipcBytes)
        const dtNs = Number(process.hrtime.bigint() - t0)
        expect(ok).toBe(true)
        latenciesMs.push(dtNs / 1e6)
      }
      queue.startConsumer(0)
      const drainStats = queue.stopConsumer()
      expect(drainStats.batchesProcessed).toBe(chunkSize)
      expect(drainStats.zeroCopyAlignedCount).toBe(chunkSize)
      expect(drainStats.errorCount).toBe(0)
      expect(drainStats.totalRows).toBe(chunkSize * rowCount)
      verifiedBatches += drainStats.batchesProcessed
    }

    expect(verifiedBatches).toBe(totalCalls)
    latenciesMs.sort((a, b) => a - b)

    const p50 = percentile(latenciesMs, 50)
    const p95 = percentile(latenciesMs, 95)
    const p99 = percentile(latenciesMs, 99)
    const max = latenciesMs[latenciesMs.length - 1]!
    const mean = latenciesMs.reduce((a, b) => a + b, 0) / latenciesMs.length

    console.log(
      `[publish-latency] calls=${totalCalls} payloadBytes=${ipcBytes.byteLength} rows=${rowCount} ` +
        `mean=${(mean * 1000).toFixed(1)}us p50=${(p50 * 1000).toFixed(1)}us ` +
        `p95=${(p95 * 1000).toFixed(1)}us p99=${(p99 * 1000).toFixed(1)}us ` +
        `max=${(max * 1000).toFixed(1)}us ` +
        `(bounds: p50<${PUBLISH_P50_BOUND_MS}ms, p95<${PUBLISH_P95_BOUND_MS}ms, max<${PUBLISH_MAX_BOUND_MS}ms)`,
    )

    expect(p50).toBeLessThan(PUBLISH_P50_BOUND_MS)
    expect(p95).toBeLessThan(PUBLISH_P95_BOUND_MS)
    expect(max).toBeLessThan(PUBLISH_MAX_BOUND_MS)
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

    // Popping one item immediately opens capacity again
    const popped = fullQueue.verifyNextBatch()
    expect(popped.zeroCopyAligned).toBe(true)
    expect(popped.rowCount).toBe(rowCount)
    expect(fullQueue.isFull()).toBe(false)
    expect(fullQueue.tryPublishIpcBytes(metaBytes, ipcBytes)).toBe(true)

    // Part B: 2,000 batches (~100 KB each) with dedicated Rust OS thread consumer & 5 ms timer drift
    const targetBatches = 2000
    const boundedCap = 16
    const burstLimitPerTurn = 4
    const consumerDelayMicros = 150
    const intervalMs = 5

    const mainThreadId = currentThreadId()
    const queue = new MockQueue(boundedCap)
    queue.startConsumer(consumerDelayMicros)

    const lagSamplesMs: Array<number> = []
    let lastTick = performance.now()
    const timer = setInterval(() => {
      const now = performance.now()
      const elapsed = now - lastTick
      lastTick = now
      lagSamplesMs.push(Math.max(0, elapsed - intervalMs))
    }, intervalMs)

    const startMs = performance.now()
    let published = 0
    let backpressureRejects = 0
    const acceptedCallLatenciesMs: Array<number> = []

    try {
      while (published < targetBatches) {
        let burstSent = 0
        let hitBackpressure = false
        while (published < targetBatches && burstSent < burstLimitPerTurn) {
          const t0 = process.hrtime.bigint()
          const accepted = queue.tryPublishIpcBytes(metaBytes, ipcBytes)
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
        // On backpressure, yield briefly via setTimeout(1) so the event loop stays idle instead
        // of hot-spinning; on accepted bursts, yield via setImmediate so libuv timers still fire.
        if (hitBackpressure) {
          await new Promise<void>((resolve) => setTimeout(resolve, 1))
        } else {
          await new Promise<void>((resolve) => setImmediate(resolve))
        }
      }

      // Let the background thread drain any remaining queued items while timer sampling stays active
      while (!queue.isEmpty()) {
        await new Promise<void>((resolve) => setTimeout(resolve, 1))
      }
    } finally {
      clearInterval(timer)
    }

    const elapsedMs = performance.now() - startMs
    const stats = queue.stopConsumer()

    lagSamplesMs.sort((a, b) => a - b)
    acceptedCallLatenciesMs.sort((a, b) => a - b)

    const lagP50 = percentile(lagSamplesMs, 50)
    const lagP95 = percentile(lagSamplesMs, 95)
    const lagMax = lagSamplesMs[lagSamplesMs.length - 1] ?? 0

    const callP50Us = percentile(acceptedCallLatenciesMs, 50) * 1000
    const callP95Us = percentile(acceptedCallLatenciesMs, 95) * 1000
    const callMaxUs = (acceptedCallLatenciesMs[acceptedCallLatenciesMs.length - 1] ?? 0) * 1000

    console.log(
      `[event-loop-lag] published=${published} payloadBytes=${ipcBytes.byteLength} ` +
        `totalMB=${((published * ipcBytes.byteLength) / (1024 * 1024)).toFixed(1)} ` +
        `elapsed=${elapsedMs.toFixed(1)}ms backpressureRejects=${backpressureRejects} ` +
        `lagSamples=${lagSamplesMs.length} lagP50=${lagP50.toFixed(2)}ms ` +
        `lagP95=${lagP95.toFixed(2)}ms lagMax=${lagMax.toFixed(2)}ms ` +
        `(bounds: p95<${LAG_P95_BOUND_MS}ms, max<${LAG_MAX_BOUND_MS}ms)`,
    )
    console.log(
      `[event-loop-lag] under-load publish p50=${callP50Us.toFixed(1)}us ` +
        `p95=${callP95Us.toFixed(1)}us max=${callMaxUs.toFixed(1)}us | ` +
        `mainThread=${mainThreadId} consumerThread="${stats.consumerThreadName}"(${stats.consumerThreadId}) ` +
        `decoded=${stats.batchesProcessed} zeroCopyAligned=${stats.zeroCopyAlignedCount} ` +
        `allMod8=${stats.allBuffersMod8Count} allMod64=${stats.allBuffersMod64Count} errors=${stats.errorCount}`,
    )

    expect(stats.consumerThreadName).toBe('p4-loopback-consumer')
    expect(stats.consumerThreadId).not.toBe(mainThreadId)
    expect(stats.batchesProcessed).toBe(targetBatches)
    expect(stats.totalRows).toBe(targetBatches * rowCount)
    expect(stats.zeroCopyAlignedCount).toBe(targetBatches)
    expect(stats.allBuffersMod8Count).toBe(targetBatches)
    expect(stats.errorCount).toBe(0)
    expect(stats.firstError).toBeUndefined()
    expect(backpressureRejects).toBeGreaterThan(0)
    expect(lagSamplesMs.length).toBeGreaterThanOrEqual(20)
    expect(lagP95).toBeLessThan(LAG_P95_BOUND_MS)
    expect(lagMax).toBeLessThan(LAG_MAX_BOUND_MS)
  })
})
