//! Dedicated single-test binary with a counting `#[global_allocator]` measuring:
//! - M2: producer-side channel hand-off allocations per frame (`BytesMut` slab split-after-write
//!       vs split-before-write contrast).
//! - M16: consumer-side Rust heap allocations per row inside `duckdb 1.20001.0`'s
//!        `Appender::append_row` (`append_row_tape`).

use bytes::{Bytes, BytesMut};
use duckdb::Connection;
use p_opt_c_rowtape::{RowTapeBuilder, RowTapeView, append_row_tape};
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

struct CountingAllocator;

static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static DEALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

// SAFETY: Delegates directly to `std::alloc::System` while atomically counting allocations.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        REALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(new_size, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        DEALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

#[derive(Copy, Clone, Debug)]
struct AllocSnapshot {
    allocs: usize,
    reallocs: usize,
    deallocs: usize,
    bytes: usize,
}

impl AllocSnapshot {
    fn now() -> Self {
        Self {
            allocs: ALLOC_CALLS.load(Ordering::SeqCst),
            reallocs: REALLOC_CALLS.load(Ordering::SeqCst),
            deallocs: DEALLOC_CALLS.load(Ordering::SeqCst),
            bytes: ALLOC_BYTES.load(Ordering::SeqCst),
        }
    }

    fn delta(self, after: Self) -> Self {
        Self {
            allocs: after.allocs.saturating_sub(self.allocs),
            reallocs: after.reallocs.saturating_sub(self.reallocs),
            deallocs: after.deallocs.saturating_sub(self.deallocs),
            bytes: after.bytes.saturating_sub(self.bytes),
        }
    }
}

const LABELS: [&str; 4] = [
    "event-alpha",
    "event-beta-🚀",
    "event-gamma-日本語",
    "event-delta-metrics-ok",
];
const TAGS: [&str; 3] = ["prod", "staging", "canary"];
const BLOBS: [&[u8]; 4] = [
    &[0x01, 0x02, 0x03, 0x04],
    &[0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff],
    &[],
    &[0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80],
];

fn encode_event_into_bytes_mut(buf: &mut BytesMut, i: usize) -> usize {
    let mut b = RowTapeBuilder::positional_in_bytes_mut(buf, 101, 8, b"src=prod").unwrap();
    b.put_i64((i as i64) + 1).unwrap();
    match i % 5 {
        0 | 1 => b.put_bool(true).unwrap(),
        2 | 3 => b.put_bool(false).unwrap(),
        _ => b.put_null().unwrap(),
    }
    b.put_f64(((i % 400) as f64) * 0.25).unwrap();
    b.put_timestamp_us(1_700_000_000_000_000i64 + (i as i64) * 500)
        .unwrap();
    b.put_str(LABELS[i % LABELS.len()]).unwrap();
    b.put_bytes(BLOBS[i % BLOBS.len()]).unwrap();
    if i % 4 == 0 {
        b.put_null().unwrap();
    } else {
        b.put_str(TAGS[i % TAGS.len()]).unwrap();
    }
    b.put_i64(((i as i64) % 997) - 500).unwrap();
    b.finish().unwrap()
}

#[test]
fn test_producer_and_consumer_alloc_profiles() {
    // Positive control on CountingAllocator.
    let p0 = AllocSnapshot::now();
    let probe = black_box(Box::new([9u8; 128]));
    let p1 = AllocSnapshot::now();
    drop(probe);
    assert!(p0.delta(p1).allocs >= 1, "counting allocator positive control failed");

    // ---- M2: Producer-side channel hand-off allocations (BytesMut slab) ----
    const M2_FRAMES: usize = 10_000;
    let mut slab = BytesMut::with_capacity(64 * 1024);
    let mut wire_bytes: usize = 0;

    let m2_before = AllocSnapshot::now();
    for i in 0..M2_FRAMES {
        if slab.capacity() < 512 {
            slab = BytesMut::with_capacity(64 * 1024);
        }
        wire_bytes += encode_event_into_bytes_mut(&mut slab, i);
        let frozen: Bytes = slab.split().freeze();
        black_box(&frozen);
        drop(frozen);
    }
    let m2_fixed = m2_before.delta(AllocSnapshot::now());
    let m2_fixed_per_frame = (m2_fixed.allocs + m2_fixed.reallocs) as f64 / M2_FRAMES as f64;

    // Contrast: buggy split-before-write pattern on 1,000 frames.
    const M2_BAD_FRAMES: usize = 1_000;
    let mut bad_slab = BytesMut::with_capacity(64 * 1024);
    let m2_bad_before = AllocSnapshot::now();
    for i in 0..M2_BAD_FRAMES {
        let mut frame_buf = bad_slab.split(); // empty split -> 0 capacity!
        let _ = encode_event_into_bytes_mut(&mut frame_buf, i);
        let frozen: Bytes = frame_buf.freeze();
        black_box(&frozen);
        drop(frozen);
    }
    let m2_bad = m2_bad_before.delta(AllocSnapshot::now());
    let m2_bad_per_frame = (m2_bad.allocs + m2_bad.reallocs) as f64 / M2_BAD_FRAMES as f64;

    // Fixed slab should amortize dramatically compared to per-frame allocation.
    assert!(
        m2_fixed_per_frame < 0.05,
        "expected fixed 64 KiB BytesMut slab to allocate < 0.05 times/frame, got {m2_fixed_per_frame:.4}"
    );

    // ---- M16: Consumer-side Rust allocations in `append_row_tape` / `Appender::append_row` ----
    const WARMUP_ROWS: usize = 100;
    const M16_ROWS: usize = 10_000;

    // Pre-encode all (WARMUP + M16) frames into a contiguous arena BEFORE counting.
    let mut arena: Vec<u8> = Vec::with_capacity((WARMUP_ROWS + M16_ROWS) * 160);
    let mut ranges: Vec<(usize, usize)> = Vec::with_capacity(WARMUP_ROWS + M16_ROWS);
    let mut tmp = BytesMut::with_capacity(512);
    for i in 0..(WARMUP_ROWS + M16_ROWS) {
        let len = encode_event_into_bytes_mut(&mut tmp, i);
        let start = arena.len();
        arena.extend_from_slice(&tmp[..len]);
        ranges.push((start, start + len));
    }

    let mut conn = Connection::open_in_memory().expect("open in-memory duckdb");
    conn.execute_batch(
        "CREATE TABLE events (
            row_id BIGINT NOT NULL,
            flag BOOLEAN,
            score DOUBLE,
            ts TIMESTAMP,
            label VARCHAR,
            payload BLOB,
            tag_opt VARCHAR,
            amount BIGINT
        );",
    )
    .expect("create table");

    let tx = conn.transaction().expect("begin tx");
    let mut app = tx.appender("events").expect("create appender");

    // Warm up DuckDB's appender outside the counted region.
    for &(start, end) in &ranges[..WARMUP_ROWS] {
        let view = RowTapeView::parse(&arena[start..end]).unwrap();
        append_row_tape(&mut app, &view).unwrap();
    }

    // Count Rust-side global allocations across 10,000 `append_row_tape` calls (single-threaded).
    let m16_t0 = Instant::now();
    let m16_before = AllocSnapshot::now();
    for &(start, end) in &ranges[WARMUP_ROWS..] {
        let view = RowTapeView::parse(&arena[start..end]).unwrap();
        append_row_tape(&mut app, &view).unwrap();
    }
    let m16_delta = m16_before.delta(AllocSnapshot::now());
    let m16_elapsed = m16_t0.elapsed();

    app.flush().expect("flush");
    drop(app);
    tx.commit().expect("commit");

    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, (WARMUP_ROWS + M16_ROWS) as i64);

    let m16_allocs_per_row = (m16_delta.allocs + m16_delta.reallocs) as f64 / M16_ROWS as f64;
    let m16_bytes_per_row = m16_delta.bytes as f64 / M16_ROWS as f64;
    let m16_ns_per_row = m16_elapsed.as_nanos() as f64 / M16_ROWS as f64;

    println!("\n=== test_producer_and_consumer_alloc_profiles (M2 & M16) ===");
    println!(
        "M2 Producer BytesMut slab (64 KiB, write-then-split, {M2_FRAMES} frames, {:.2} B/frame): allocs={}, reallocs={}, total={:.4} allocs/frame, {:.2} B/frame",
        wire_bytes as f64 / M2_FRAMES as f64,
        m2_fixed.allocs,
        m2_fixed.reallocs,
        m2_fixed_per_frame,
        m2_fixed.bytes as f64 / M2_FRAMES as f64
    );
    println!(
        "M2 Contrast (buggy split-before-write, {M2_BAD_FRAMES} frames): allocs={}, reallocs={}, total={:.4} allocs/frame",
        m2_bad.allocs, m2_bad.reallocs, m2_bad_per_frame
    );
    println!(
        "M16 Consumer append_row_tape (duckdb 1.20001.0, {M16_ROWS} rows, single thread): allocs={}, reallocs={}, deallocs={}, total={:.2} Rust allocs/row, {:.1} Rust B/row, {:.1} ns/row",
        m16_delta.allocs,
        m16_delta.reallocs,
        m16_delta.deallocs,
        m16_allocs_per_row,
        m16_bytes_per_row,
        m16_ns_per_row
    );
}
