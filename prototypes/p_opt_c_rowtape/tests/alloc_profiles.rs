//! Dedicated single-test binary with a counting `#[global_allocator]` measuring:
//! - M2: producer-side channel hand-off allocations per frame (`BytesMut` slab split-after-write
//!       vs split-before-write contrast).
//! - M16: consumer-side Rust heap allocations per row inside `duckdb 1.20001.0`'s
//!        `Appender::append_row` (`append_row_tape`).
//! - R11: decomposition of `append_row_tape` cost vs raw `Appender::append_row` with constant
//!        values (no RowTape at all), so the RowTape decode share is a measured subtraction.

use bytes::{Bytes, BytesMut};
use duckdb::types::{TimeUnit, ToSqlOutput, ValueRef};
use duckdb::{Connection, ToSql, appender_params_from_iter};
use p_opt_c_rowtape::{RowTapeBuilder, RowTapeView, TapeValue, append_row_tape};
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

fn create_events_table(conn: &Connection) {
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
}

#[test]
fn test_producer_and_consumer_alloc_profiles() {
    // Positive control on CountingAllocator.
    let p0 = AllocSnapshot::now();
    let probe = black_box(Box::new([9u8; 128]));
    let p1 = AllocSnapshot::now();
    drop(probe);
    assert!(
        p0.delta(p1).allocs >= 1,
        "counting allocator positive control failed"
    );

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

    const M2_BAD_FRAMES: usize = 1_000;
    let mut bad_slab = BytesMut::with_capacity(64 * 1024);
    let m2_bad_before = AllocSnapshot::now();
    for i in 0..M2_BAD_FRAMES {
        let mut frame_buf = bad_slab.split();
        let _ = encode_event_into_bytes_mut(&mut frame_buf, i);
        let frozen: Bytes = frame_buf.freeze();
        black_box(&frozen);
        drop(frozen);
    }
    let m2_bad = m2_bad_before.delta(AllocSnapshot::now());
    let m2_bad_per_frame = (m2_bad.allocs + m2_bad.reallocs) as f64 / M2_BAD_FRAMES as f64;

    assert!(
        m2_fixed_per_frame < 0.05,
        "expected fixed 64 KiB BytesMut slab to allocate < 0.05 times/frame, got {m2_fixed_per_frame:.4}"
    );

    // ---- M16 & R11: Consumer-side DuckDB append_row allocations & timing breakdown ----
    const WARMUP_ROWS: usize = 100;
    const MEASURED_ROWS: usize = 10_000;
    const TIMING_RUNS: usize = 5;

    // Pre-encode all frames into a contiguous arena BEFORE counting.
    let mut arena: Vec<u8> = Vec::with_capacity((WARMUP_ROWS + MEASURED_ROWS) * 160);
    let mut ranges: Vec<(usize, usize)> = Vec::with_capacity(WARMUP_ROWS + MEASURED_ROWS);
    let mut tmp = BytesMut::with_capacity(512);
    for i in 0..(WARMUP_ROWS + MEASURED_ROWS) {
        let len = encode_event_into_bytes_mut(&mut tmp, i);
        let start = arena.len();
        arena.extend_from_slice(&tmp[..len]);
        ranges.push((start, start + len));
    }

    // Path A: `append_row_tape` (RowTape parse + decode + appender_params_from_iter).
    let mut path_a_ns = Vec::with_capacity(TIMING_RUNS);
    let mut path_a_alloc = AllocSnapshot {
        allocs: 0,
        reallocs: 0,
        deallocs: 0,
        bytes: 0,
    };
    for run in 0..TIMING_RUNS {
        let mut conn = Connection::open_in_memory().unwrap();
        create_events_table(&conn);
        let tx = conn.transaction().unwrap();
        let mut app = tx.appender("events").unwrap();

        for &(start, end) in &ranges[..WARMUP_ROWS] {
            let view = RowTapeView::parse(&arena[start..end]).unwrap();
            append_row_tape(&mut app, &view).unwrap();
        }

        let before = AllocSnapshot::now();
        let t0 = Instant::now();
        for &(start, end) in &ranges[WARMUP_ROWS..] {
            let view = RowTapeView::parse(black_box(&arena[start..end])).unwrap();
            append_row_tape(&mut app, &view).unwrap();
        }
        let elapsed = t0.elapsed();
        let delta = before.delta(AllocSnapshot::now());
        if run == 0 {
            path_a_alloc = delta;
        }
        path_a_ns.push(elapsed.as_nanos() as f64 / MEASURED_ROWS as f64);

        app.flush().unwrap();
        drop(app);
        tx.commit().unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, (WARMUP_ROWS + MEASURED_ROWS) as i64);
    }

    // Path B (R11): Raw `Appender::append_row` with 8 constant values via `&[&dyn ToSql]`
    // (NO RowTape parse/decode and NO iterator collection).
    let c_id: i64 = 1;
    let c_flag: bool = true;
    let c_score: f64 = 12.5;
    let c_ts = ToSqlOutput::Borrowed(ValueRef::Timestamp(
        TimeUnit::Microsecond,
        1_700_000_000_000_000i64,
    ));
    let c_label: &str = "event-alpha";
    let c_blob: &[u8] = &[0x01, 0x02, 0x03, 0x04];
    let c_tag: &str = "prod";
    let c_amount: i64 = 42;
    let const_slice: [&dyn ToSql; 8] = [
        &c_id, &c_flag, &c_score, &c_ts, &c_label, &c_blob, &c_tag, &c_amount,
    ];

    let mut path_b_ns = Vec::with_capacity(TIMING_RUNS);
    let mut path_b_alloc = AllocSnapshot {
        allocs: 0,
        reallocs: 0,
        deallocs: 0,
        bytes: 0,
    };
    for run in 0..TIMING_RUNS {
        let mut conn = Connection::open_in_memory().unwrap();
        create_events_table(&conn);
        let tx = conn.transaction().unwrap();
        let mut app = tx.appender("events").unwrap();

        for _ in 0..WARMUP_ROWS {
            app.append_row(&const_slice[..]).unwrap();
        }

        let before = AllocSnapshot::now();
        let t0 = Instant::now();
        for _ in 0..MEASURED_ROWS {
            app.append_row(black_box(&const_slice[..])).unwrap();
        }
        let elapsed = t0.elapsed();
        let delta = before.delta(AllocSnapshot::now());
        if run == 0 {
            path_b_alloc = delta;
        }
        path_b_ns.push(elapsed.as_nanos() as f64 / MEASURED_ROWS as f64);

        app.flush().unwrap();
        drop(app);
        tx.commit().unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, (WARMUP_ROWS + MEASURED_ROWS) as i64);
    }

    // Path C (R11): `Appender::append_row(appender_params_from_iter(...))` over a pre-built
    // constant `[TapeValue; 8]` array (isolates iterator overhead vs RowTape parse/decode).
    let const_tape_vals: [TapeValue<'static>; 8] = [
        TapeValue::I64(1),
        TapeValue::Bool(true),
        TapeValue::F64(12.5),
        TapeValue::TimestampUs(1_700_000_000_000_000),
        TapeValue::Utf8("event-alpha"),
        TapeValue::Bytes(&[0x01, 0x02, 0x03, 0x04]),
        TapeValue::Utf8("prod"),
        TapeValue::I64(42),
    ];

    let mut path_c_ns = Vec::with_capacity(TIMING_RUNS);
    let mut path_c_alloc = AllocSnapshot {
        allocs: 0,
        reallocs: 0,
        deallocs: 0,
        bytes: 0,
    };
    for run in 0..TIMING_RUNS {
        let mut conn = Connection::open_in_memory().unwrap();
        create_events_table(&conn);
        let tx = conn.transaction().unwrap();
        let mut app = tx.appender("events").unwrap();

        for _ in 0..WARMUP_ROWS {
            app.append_row(appender_params_from_iter(const_tape_vals))
                .unwrap();
        }

        let before = AllocSnapshot::now();
        let t0 = Instant::now();
        for _ in 0..MEASURED_ROWS {
            app.append_row(appender_params_from_iter(black_box(const_tape_vals)))
                .unwrap();
        }
        let elapsed = t0.elapsed();
        let delta = before.delta(AllocSnapshot::now());
        if run == 0 {
            path_c_alloc = delta;
        }
        path_c_ns.push(elapsed.as_nanos() as f64 / MEASURED_ROWS as f64);

        app.flush().unwrap();
        drop(app);
        tx.commit().unwrap();
    }

    // Path D (R8/M16 controlled A/B): identical `[TapeValue; 8]` array as Path C, wrapped ONLY
    // in an iterator adapter that overrides `size_hint()` lower bound to `0` (`(0, Some(rem))`).
    // Comparing Path D against Path C experimentally isolates whether `RowTapeIter`'s R8
    // `size_hint = (0, Some(rem))` causes `duckdb`'s `collect::<Vec<_>>()` to perform +1 realloc/row.
    struct ZeroLowerHintIter<I>(I);
    impl<I: Iterator> Iterator for ZeroLowerHintIter<I> {
        type Item = I::Item;
        #[inline]
        fn next(&mut self) -> Option<Self::Item> {
            self.0.next()
        }
        #[inline]
        fn size_hint(&self) -> (usize, Option<usize>) {
            (0, self.0.size_hint().1)
        }
    }

    let mut path_d_ns = Vec::with_capacity(TIMING_RUNS);
    let mut path_d_alloc = AllocSnapshot {
        allocs: 0,
        reallocs: 0,
        deallocs: 0,
        bytes: 0,
    };
    for run in 0..TIMING_RUNS {
        let mut conn = Connection::open_in_memory().unwrap();
        create_events_table(&conn);
        let tx = conn.transaction().unwrap();
        let mut app = tx.appender("events").unwrap();

        for _ in 0..WARMUP_ROWS {
            app.append_row(appender_params_from_iter(ZeroLowerHintIter(
                const_tape_vals.into_iter(),
            )))
            .unwrap();
        }

        let before = AllocSnapshot::now();
        let t0 = Instant::now();
        for _ in 0..MEASURED_ROWS {
            app.append_row(appender_params_from_iter(ZeroLowerHintIter(
                black_box(const_tape_vals).into_iter(),
            )))
            .unwrap();
        }
        let elapsed = t0.elapsed();
        let delta = before.delta(AllocSnapshot::now());
        if run == 0 {
            path_d_alloc = delta;
        }
        path_d_ns.push(elapsed.as_nanos() as f64 / MEASURED_ROWS as f64);

        app.flush().unwrap();
        drop(app);
        tx.commit().unwrap();
    }

    path_a_ns.sort_by(f64::total_cmp);
    path_b_ns.sort_by(f64::total_cmp);
    path_c_ns.sort_by(f64::total_cmp);
    path_d_ns.sort_by(f64::total_cmp);

    let a_med = path_a_ns[TIMING_RUNS / 2];
    let b_med = path_b_ns[TIMING_RUNS / 2];
    let c_med = path_c_ns[TIMING_RUNS / 2];
    let d_med = path_d_ns[TIMING_RUNS / 2];

    println!("\n=== test_producer_and_consumer_alloc_profiles (M2, M16, R8 & R11) ===");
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
        "M16/R11 Path A — append_row_tape (RowTape + iter, size_hint=(0,Some(8)), {MEASURED_ROWS} rows x {TIMING_RUNS} runs): allocs={}, reallocs={}, total={:.2} Rust allocs/row ({:.1} B/row) | min={:.1}, median={:.1}, max={:.1} ns/row",
        path_a_alloc.allocs,
        path_a_alloc.reallocs,
        (path_a_alloc.allocs + path_a_alloc.reallocs) as f64 / MEASURED_ROWS as f64,
        path_a_alloc.bytes as f64 / MEASURED_ROWS as f64,
        path_a_ns[0],
        a_med,
        path_a_ns[TIMING_RUNS - 1]
    );
    println!(
        "R11 Path B — raw append_row(&[&dyn ToSql], NO RowTape, {MEASURED_ROWS} rows x {TIMING_RUNS} runs): allocs={}, reallocs={}, total={:.2} Rust allocs/row ({:.1} B/row) | min={:.1}, median={:.1}, max={:.1} ns/row",
        path_b_alloc.allocs,
        path_b_alloc.reallocs,
        (path_b_alloc.allocs + path_b_alloc.reallocs) as f64 / MEASURED_ROWS as f64,
        path_b_alloc.bytes as f64 / MEASURED_ROWS as f64,
        path_b_ns[0],
        b_med,
        path_b_ns[TIMING_RUNS - 1]
    );
    println!(
        "R11 Path C — appender_params_from_iter([TapeValue; 8], size_hint=(8,Some(8))): allocs={}, reallocs={}, total={:.2} Rust allocs/row ({:.1} B/row) | min={:.1}, median={:.1}, max={:.1} ns/row",
        path_c_alloc.allocs,
        path_c_alloc.reallocs,
        (path_c_alloc.allocs + path_c_alloc.reallocs) as f64 / MEASURED_ROWS as f64,
        path_c_alloc.bytes as f64 / MEASURED_ROWS as f64,
        path_c_ns[0],
        c_med,
        path_c_ns[TIMING_RUNS - 1]
    );
    println!(
        "R8/M16 Path D — ZeroLowerHintIter([TapeValue; 8], size_hint=(0,Some(8))):      allocs={}, reallocs={}, total={:.2} Rust allocs/row ({:.1} B/row) | min={:.1}, median={:.1}, max={:.1} ns/row",
        path_d_alloc.allocs,
        path_d_alloc.reallocs,
        (path_d_alloc.allocs + path_d_alloc.reallocs) as f64 / MEASURED_ROWS as f64,
        path_d_alloc.bytes as f64 / MEASURED_ROWS as f64,
        path_d_ns[0],
        d_med,
        path_d_ns[TIMING_RUNS - 1]
    );
    println!(
        "R8 A/B delta (Path D - Path C): {:+} allocs, {:+} reallocs ({:+.2} ops/row, {:+.1} B/row, {:+.1} ns/row)",
        path_d_alloc.allocs as isize - path_c_alloc.allocs as isize,
        path_d_alloc.reallocs as isize - path_c_alloc.reallocs as isize,
        ((path_d_alloc.allocs + path_d_alloc.reallocs) as f64
            - (path_c_alloc.allocs + path_c_alloc.reallocs) as f64)
            / MEASURED_ROWS as f64,
        (path_d_alloc.bytes as f64 - path_c_alloc.bytes as f64) / MEASURED_ROWS as f64,
        d_med - c_med
    );
    println!(
        "R11 Attribution at median: DuckDB raw append_row floor (B) = {:.1} ns ({:.1}%), RowTape parse+decode over D (A - D) = {:.1} ns ({:.1}%), total RowTape+iter over raw slice (A - B) = {:.1} ns ({:.1}%)",
        b_med,
        100.0 * b_med / a_med,
        a_med - d_med,
        100.0 * (a_med - d_med) / a_med,
        a_med - b_med,
        100.0 * (a_med - b_med) / a_med
    );
}
