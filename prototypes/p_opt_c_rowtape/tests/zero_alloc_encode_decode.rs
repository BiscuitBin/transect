//! Dedicated integration test binary for `test_zero_heap_alloc_streaming_encode_decode`.
//!
//! Kept in its own test binary with a single `#[test]` so the counting `#[global_allocator]`
//! observes zero cross-thread interference from other parallel tests.

use p_opt_c_rowtape::{RowTapeBuilder, RowTapeView, TapeError, TapeValue};
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

struct CountingAllocator;

static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static DEALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

// SAFETY: Delegates directly to `std::alloc::System` while atomically counting allocation calls.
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

/// Owned intermediate AST/struct representation used as the M15 baseline
/// (analogous to materializing a `Vec<OwnedValue>` before serialization).
enum OwnedValue {
    Null,
    Bool(bool),
    I64(i64),
    F64(f64),
    TimestampUs(i64),
    Utf8(String),
    Bytes(Vec<u8>),
}

const UNICODE_POOL: [&str; 8] = [
    "hello-ascii-worker-001",
    "日本語テキスト🚀🔥",
    "café naïve résumé — über",
    "",
    "a slightly longer telemetry event description with UTF-8 ✓ ß Ω λ",
    "🦀 Rust + PyO3 + napi-rs zero-copy RowTape",
    "Ελληνικά / Кириллица / العربية",
    "col7-target-payload-αβγδ-1234567890",
];

const BLOB_POOL: [&[u8]; 6] = [
    &[],
    &[0x00],
    &[0xde, 0xad, 0xbe, 0xef, 0x01, 0x02, 0x03, 0x04],
    &[0xff; 32],
    b"\x00\x01\x02binary\xff\xfe\xfdpayload\x80\x81",
    &[
        0x13, 0x37, 0x42, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff, 0x11, 0x22,
    ],
];

const FLOAT_POOL: [f64; 8] = [
    0.0,
    -0.0,
    1.5,
    -42.125,
    f64::MIN,
    f64::MAX,
    f64::MIN_POSITIVE / 2.0, // subnormal
    f64::NAN,
];

const META_BYTES: &[u8] = b"tenant=acme;v=1!";
const SCHEMA_ID: u32 = 42;
const COL_COUNT: u16 = 10;

#[inline]
fn encode_varied_row_streaming(scratch: &mut Vec<u8>, i: usize) -> usize {
    let col0 = (i as i64).wrapping_mul(1_000_003).wrapping_sub(50_000_000);
    let col2 = FLOAT_POOL[i % FLOAT_POOL.len()];
    let col3 = 1_700_000_000_000_000i64 + (i as i64) * 1_000;
    let col4 = UNICODE_POOL[i % UNICODE_POOL.len()];
    let col5 = BLOB_POOL[i % BLOB_POOL.len()];
    let col7 = UNICODE_POOL[(i + 7) % UNICODE_POOL.len()];

    let mut builder =
        RowTapeBuilder::positional_in_vec(scratch, SCHEMA_ID, COL_COUNT, META_BYTES).unwrap();
    builder.put_i64(col0).unwrap();
    match i % 3 {
        0 => builder.put_bool(true).unwrap(),
        1 => builder.put_bool(false).unwrap(),
        _ => builder.put_null().unwrap(),
    }
    builder.put_f64(col2).unwrap();
    builder.put_timestamp_us(col3).unwrap();
    builder.put_str(col4).unwrap();
    builder.put_bytes(col5).unwrap();
    if i % 4 == 0 {
        builder.put_null().unwrap();
    } else {
        builder.put_bool(i % 2 == 0).unwrap();
    }
    builder.put_str(col7).unwrap();
    if i % 5 == 0 {
        builder.put_null().unwrap();
    } else {
        builder.put_i64(-(i as i64)).unwrap();
    }
    if i % 7 == 0 {
        builder.put_null().unwrap();
    } else {
        builder
            .put_bytes(BLOB_POOL[(i + 3) % BLOB_POOL.len()])
            .unwrap();
    }
    builder.finish().unwrap()
}

#[inline]
fn build_and_encode_owned_baseline(scratch: &mut Vec<u8>, i: usize) -> usize {
    let col0 = (i as i64).wrapping_mul(1_000_003).wrapping_sub(50_000_000);
    let col1 = match i % 3 {
        0 => OwnedValue::Bool(true),
        1 => OwnedValue::Bool(false),
        _ => OwnedValue::Null,
    };
    let col2 = FLOAT_POOL[i % FLOAT_POOL.len()];
    let col3 = 1_700_000_000_000_000i64 + (i as i64) * 1_000;
    let col4 = UNICODE_POOL[i % UNICODE_POOL.len()];
    let col5 = BLOB_POOL[i % BLOB_POOL.len()];
    let col6 = if i % 4 == 0 {
        OwnedValue::Null
    } else {
        OwnedValue::Bool(i % 2 == 0)
    };
    let col7 = UNICODE_POOL[(i + 7) % UNICODE_POOL.len()];
    let col8 = if i % 5 == 0 {
        OwnedValue::Null
    } else {
        OwnedValue::I64(-(i as i64))
    };
    let col9 = if i % 7 == 0 {
        OwnedValue::Null
    } else {
        OwnedValue::Bytes(BLOB_POOL[(i + 3) % BLOB_POOL.len()].to_vec())
    };

    let row: Vec<OwnedValue> = vec![
        OwnedValue::I64(col0),
        col1,
        OwnedValue::F64(col2),
        OwnedValue::TimestampUs(col3),
        OwnedValue::Utf8(col4.to_owned()),
        OwnedValue::Bytes(col5.to_vec()),
        col6,
        OwnedValue::Utf8(col7.to_owned()),
        col8,
        col9,
    ];

    let mut builder =
        RowTapeBuilder::positional_in_vec(scratch, SCHEMA_ID, COL_COUNT, META_BYTES).unwrap();
    for cell in &row {
        match cell {
            OwnedValue::Null => builder.put_null().unwrap(),
            OwnedValue::Bool(v) => builder.put_bool(*v).unwrap(),
            OwnedValue::I64(v) => builder.put_i64(*v).unwrap(),
            OwnedValue::F64(v) => builder.put_f64(*v).unwrap(),
            OwnedValue::TimestampUs(v) => builder.put_timestamp_us(*v).unwrap(),
            OwnedValue::Utf8(s) => builder.put_str(s).unwrap(),
            OwnedValue::Bytes(b) => builder.put_bytes(b).unwrap(),
        }
    }
    builder.finish().unwrap()
}

#[test]
fn test_zero_heap_alloc_streaming_encode_decode() {
    // Positive control: prove the counting global allocator actually intercepts heap allocations.
    let probe_before = AllocSnapshot::now();
    let probe = black_box(Box::new([42u8; 128]));
    let probe_after_alloc = AllocSnapshot::now();
    drop(probe);
    let probe_after_drop = AllocSnapshot::now();
    let probe_delta = probe_before.delta(probe_after_alloc);
    assert!(
        probe_delta.allocs >= 1 && probe_delta.bytes >= 128,
        "counting allocator positive control failed: {probe_delta:?}"
    );
    assert!(
        probe_after_alloc.delta(probe_after_drop).deallocs >= 1,
        "counting allocator dealloc positive control failed"
    );

    const ROWS: usize = 100_000;

    // Pre-allocate the single 4 KB scratch buffer BEFORE the counted region.
    let mut scratch: Vec<u8> = Vec::with_capacity(4096);
    let mut stack_buf = [0u8; 4096];

    // ---- 1. Counted 100,000-row encode + decode + O(1) column(7) + bit-exact round-trip ----
    let mut total_bytes_offset_table: u64 = 0;
    let before_counted = AllocSnapshot::now();

    for i in 0..ROWS {
        let col0 = (i as i64).wrapping_mul(1_000_003).wrapping_sub(50_000_000);
        let col1 = match i % 3 {
            0 => TapeValue::Bool(true),
            1 => TapeValue::Bool(false),
            _ => TapeValue::Null,
        };
        let col2 = FLOAT_POOL[i % FLOAT_POOL.len()];
        let col3 = 1_700_000_000_000_000i64 + (i as i64) * 1_000;
        let col4 = UNICODE_POOL[i % UNICODE_POOL.len()];
        let col5 = BLOB_POOL[i % BLOB_POOL.len()];
        let col6 = if i % 4 == 0 {
            TapeValue::Null
        } else {
            TapeValue::Bool(i % 2 == 0)
        };
        let col7 = UNICODE_POOL[(i + 7) % UNICODE_POOL.len()];
        let col8 = if i % 5 == 0 {
            TapeValue::Null
        } else {
            TapeValue::I64(-(i as i64))
        };
        let col9 = if i % 7 == 0 {
            TapeValue::Null
        } else {
            TapeValue::Bytes(BLOB_POOL[(i + 3) % BLOB_POOL.len()])
        };

        let written = encode_varied_row_streaming(&mut scratch, i);
        total_bytes_offset_table += written as u64;

        let view = RowTapeView::parse(&scratch).unwrap();
        assert_eq!(view.schema_id(), SCHEMA_ID);
        assert_eq!(view.col_count(), usize::from(COL_COUNT));
        assert_eq!(view.meta(), META_BYTES);

        // O(1) random access to column 7 BEFORE reading columns 0..6.
        let v7 = view.column(7).unwrap();
        assert!(v7.bit_eq(&TapeValue::Utf8(col7)));

        // Bit-exact verification of every column.
        let expected: [TapeValue<'_>; 10] = [
            TapeValue::I64(col0),
            col1,
            TapeValue::F64(col2),
            TapeValue::TimestampUs(col3),
            TapeValue::Utf8(col4),
            TapeValue::Bytes(col5),
            col6,
            TapeValue::Utf8(col7),
            col8,
            col9,
        ];
        for (col_idx, exp) in expected.iter().enumerate() {
            let got = view.column(col_idx).unwrap();
            assert!(
                got.bit_eq(exp),
                "row {i} col {col_idx} mismatch: got {got:?}, expected {exp:?}"
            );
        }
    }

    let after_counted = AllocSnapshot::now();
    let delta_vec = before_counted.delta(after_counted);
    assert_eq!(
        delta_vec.allocs, 0,
        "expected 0 heap allocations during 100k Vec scratch encode+decode loop, got {delta_vec:?}"
    );
    assert_eq!(
        delta_vec.reallocs, 0,
        "expected 0 reallocs during 100k Vec scratch encode+decode loop, got {delta_vec:?}"
    );
    assert_eq!(
        delta_vec.deallocs, 0,
        "expected 0 deallocs during 100k Vec scratch encode+decode loop, got {delta_vec:?}"
    );

    // ---- 2. Counted fixed `&mut [u8]` slice (SHM-style) encode + decode ----
    let before_slice = AllocSnapshot::now();
    for i in 0..10_000usize {
        let mut b =
            RowTapeBuilder::positional_in_slice(&mut stack_buf, SCHEMA_ID, 4, META_BYTES).unwrap();
        b.put_i64(i as i64).unwrap();
        b.put_bool(i % 2 == 0).unwrap();
        b.put_str(UNICODE_POOL[i % UNICODE_POOL.len()]).unwrap();
        b.put_null().unwrap();
        let frame = b.finish_slice().unwrap();
        let view = RowTapeView::parse(frame).unwrap();
        assert!(
            view.column(2)
                .unwrap()
                .bit_eq(&TapeValue::Utf8(UNICODE_POOL[i % UNICODE_POOL.len()]))
        );
    }
    let delta_slice = before_slice.delta(AllocSnapshot::now());
    assert_eq!(
        delta_slice.allocs, 0,
        "expected 0 heap allocations for &mut [u8] slice sink, got {delta_slice:?}"
    );
    assert_eq!(
        delta_slice.reallocs, 0,
        "expected 0 reallocs for &mut [u8] slice sink, got {delta_slice:?}"
    );
    assert_eq!(
        delta_slice.deallocs, 0,
        "expected 0 deallocs for &mut [u8] slice sink, got {delta_slice:?}"
    );

    // ---- 3. Counted Named Mode encode + decode ----
    let mut total_bytes_named: u64 = 0;
    let before_named = AllocSnapshot::now();
    for i in 0..10_000usize {
        let mut b = RowTapeBuilder::named_in_vec(&mut scratch, 0, 4, META_BYTES).unwrap();
        b.put_named_i64("id", i as i64).unwrap();
        b.put_named_bool("ok", i % 2 == 0).unwrap();
        b.put_named_str("msg", UNICODE_POOL[i % UNICODE_POOL.len()])
            .unwrap();
        b.put_named_null("opt").unwrap();
        let n = b.finish().unwrap();
        total_bytes_named += n as u64;
        let view = RowTapeView::parse(&scratch).unwrap();
        assert_eq!(
            view.named_column(2).unwrap(),
            ("msg", TapeValue::Utf8(UNICODE_POOL[i % UNICODE_POOL.len()]))
        );
    }
    let delta_named = before_named.delta(AllocSnapshot::now());
    assert_eq!(
        delta_named.allocs, 0,
        "expected 0 heap allocations for Named Mode encode+decode, got {delta_named:?}"
    );
    assert_eq!(
        delta_named.reallocs, 0,
        "expected 0 reallocs for Named Mode encode+decode, got {delta_named:?}"
    );
    assert_eq!(
        delta_named.deallocs, 0,
        "expected 0 deallocs for Named Mode encode+decode, got {delta_named:?}"
    );

    // ---- 4. Compact mode (no offset table) size comparison ----
    let mut total_bytes_compact: u64 = 0;
    for i in 0..ROWS {
        let mut b = RowTapeBuilder::positional_compact_in_vec(
            &mut scratch,
            SCHEMA_ID,
            COL_COUNT,
            META_BYTES,
        )
        .unwrap();
        b.put_i64(i as i64).unwrap();
        match i % 3 {
            0 => b.put_bool(true).unwrap(),
            1 => b.put_bool(false).unwrap(),
            _ => b.put_null().unwrap(),
        }
        b.put_f64(FLOAT_POOL[i % FLOAT_POOL.len()]).unwrap();
        b.put_timestamp_us(1_700_000_000_000_000i64 + i as i64)
            .unwrap();
        b.put_str(UNICODE_POOL[i % UNICODE_POOL.len()]).unwrap();
        b.put_bytes(BLOB_POOL[i % BLOB_POOL.len()]).unwrap();
        if i % 4 == 0 {
            b.put_null().unwrap();
        } else {
            b.put_bool(i % 2 == 0).unwrap();
        }
        b.put_str(UNICODE_POOL[(i + 7) % UNICODE_POOL.len()])
            .unwrap();
        if i % 5 == 0 {
            b.put_null().unwrap();
        } else {
            b.put_i64(-(i as i64)).unwrap();
        }
        if i % 7 == 0 {
            b.put_null().unwrap();
        } else {
            b.put_bytes(BLOB_POOL[(i + 3) % BLOB_POOL.len()]).unwrap();
        }
        total_bytes_compact += b.finish().unwrap() as u64;
    }

    // ---- 5. Proof that O(1) view.column(7) does NOT touch columns 0..6 (incl. R3 u32::MAX proof) ----
    // 5a. Invalid UTF-8 in cols 0..6: proves UTF-8 is not validated for earlier columns.
    let mut b =
        RowTapeBuilder::positional_in_vec(&mut scratch, SCHEMA_ID, 10, META_BYTES).unwrap();
    for _ in 0..7 {
        b.put_str("AAAAAAAA").unwrap();
    }
    b.put_str("col7-untouched-🚀").unwrap();
    b.put_i64(999).unwrap();
    b.put_bool(true).unwrap();
    b.finish().unwrap();

    let payload_start_idx = 16 + META_BYTES.len() + 10 + 10 * 4;
    let mut corrupted_utf8 = scratch.clone();
    let mut cursor = payload_start_idx;
    for _ in 0..7 {
        corrupted_utf8[cursor + 4..cursor + 12].fill(0xFF);
        cursor += 12;
    }
    let lazy_view =
        RowTapeView::parse(&corrupted_utf8).expect("O(1) parse skips payload validation");
    assert_eq!(
        lazy_view
            .column(7)
            .expect("column 7 must succeed without touching 0..6"),
        TapeValue::Utf8("col7-untouched-🚀")
    );
    assert_eq!(lazy_view.column(8).unwrap(), TapeValue::I64(999));
    for c in 0..7 {
        assert!(
            matches!(lazy_view.column(c), Err(TapeError::InvalidUtf8 { column, .. }) if column == c),
            "expected InvalidUtf8 for corrupted column {c}"
        );
    }

    // 5b. R3 decisive proof: corrupt length prefixes of columns 0..6 to u32::MAX.
    // Indexed mode MUST still read column 7 directly via offset table; compact mode MUST fail
    // because sequential skipping reads column 0's length prefix.
    let mut corrupted_lens_idx = scratch.clone();
    let mut cursor = payload_start_idx;
    for _ in 0..7 {
        corrupted_lens_idx[cursor..cursor + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        cursor += 12;
    }
    let idx_view = RowTapeView::parse(&corrupted_lens_idx).unwrap();
    assert_eq!(
        idx_view
            .column(7)
            .expect("indexed column(7) must bypass u32::MAX length prefixes in cols 0..6"),
        TapeValue::Utf8("col7-untouched-🚀")
    );
    for c in 0..7 {
        assert!(
            matches!(idx_view.column(c), Err(TapeError::TruncatedPayload { column, .. }) if column == c),
            "expected TruncatedPayload for u32::MAX length at column {c}"
        );
    }

    let mut compact_scratch = Vec::with_capacity(512);
    let mut bc = RowTapeBuilder::positional_compact_in_vec(
        &mut compact_scratch,
        SCHEMA_ID,
        10,
        META_BYTES,
    )
    .unwrap();
    for _ in 0..7 {
        bc.put_str("AAAAAAAA").unwrap();
    }
    bc.put_str("col7-untouched-🚀").unwrap();
    bc.put_i64(999).unwrap();
    bc.put_bool(true).unwrap();
    bc.finish().unwrap();

    let payload_start_compact = 16 + META_BYTES.len() + 10;
    let mut cursor = payload_start_compact;
    for _ in 0..7 {
        compact_scratch[cursor..cursor + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        cursor += 12;
    }
    let compact_view = RowTapeView::parse(&compact_scratch).unwrap();
    assert!(
        matches!(
            compact_view.column(7),
            Err(TapeError::TruncatedPayload { column: 0, .. })
        ),
        "compact column(7) must fail when skipping corrupted col 0 length prefix"
    );

    // ---- 6. M15 Baseline: Vec<OwnedValue> construction + encode allocation & timing ----
    let before_owned = AllocSnapshot::now();
    let mut owned_sink_acc = 0usize;
    for i in 0..ROWS {
        let len = build_and_encode_owned_baseline(&mut scratch, black_box(i));
        let bytes = black_box(&scratch[..len]);
        owned_sink_acc ^= bytes.len();
    }
    black_box(owned_sink_acc);
    let delta_owned = before_owned.delta(AllocSnapshot::now());
    assert!(
        delta_owned.allocs > ROWS,
        "expected Vec<OwnedValue> baseline to allocate >1 time per row, got {delta_owned:?}"
    );

    // ---- 7. M1 & R5 Fix: Pre-encode ALL 100,000 varied rows into an arena; black_box finished frame bytes ----
    let mut arena: Vec<u8> = Vec::with_capacity(total_bytes_offset_table as usize);
    let mut ranges: Vec<(usize, usize)> = Vec::with_capacity(ROWS);
    for i in 0..ROWS {
        let len = encode_varied_row_streaming(&mut scratch, i);
        let start = arena.len();
        arena.extend_from_slice(&scratch[..len]);
        ranges.push((start, start + len));
    }

    const TIMING_RUNS: usize = 5;
    let mut encode_stream_ns = Vec::with_capacity(TIMING_RUNS);
    let mut encode_owned_ns = Vec::with_capacity(TIMING_RUNS);
    let mut decode_all_ns = Vec::with_capacity(TIMING_RUNS);
    let mut col7_varied_ns = Vec::with_capacity(TIMING_RUNS);
    let mut col0_varied_ns = Vec::with_capacity(TIMING_RUNS);

    for _ in 0..TIMING_RUNS {
        // Streaming RowTapeBuilder encode across 100k varied rows (R5: black_box finished slice).
        let t0 = Instant::now();
        let mut sink_acc = 0usize;
        for i in 0..ROWS {
            let len = encode_varied_row_streaming(&mut scratch, black_box(i));
            let frame = black_box(&scratch[..len]);
            sink_acc ^= frame.len();
        }
        black_box(sink_acc);
        encode_stream_ns.push(t0.elapsed().as_nanos() as f64 / ROWS as f64);

        // Owned Vec<OwnedValue> build + encode across 100k varied rows (M15 & R5).
        let t_own = Instant::now();
        let mut own_acc = 0usize;
        for i in 0..ROWS {
            let len = build_and_encode_owned_baseline(&mut scratch, black_box(i));
            let frame = black_box(&scratch[..len]);
            own_acc ^= frame.len();
        }
        black_box(own_acc);
        encode_owned_ns.push(t_own.elapsed().as_nanos() as f64 / ROWS as f64);

        // Full 10-col decode across ALL 100k varied frames in the arena (M1).
        let t1 = Instant::now();
        let mut decode_acc = 0u64;
        for &(start, end) in &ranges {
            let frame = black_box(&arena[start..end]);
            let view = RowTapeView::parse(frame).unwrap();
            for c in 0..usize::from(COL_COUNT) {
                match black_box(view.column(c).unwrap()) {
                    TapeValue::Null => decode_acc = decode_acc.wrapping_add(1),
                    TapeValue::Bool(b) => decode_acc = decode_acc.wrapping_add(b as u64),
                    TapeValue::I64(v) | TapeValue::TimestampUs(v) => {
                        decode_acc = decode_acc.wrapping_add(v as u64)
                    }
                    TapeValue::F64(f) => decode_acc = decode_acc.wrapping_add(f.to_bits()),
                    TapeValue::Utf8(s) => decode_acc = decode_acc.wrapping_add(s.len() as u64),
                    TapeValue::Bytes(b) => decode_acc = decode_acc.wrapping_add(b.len() as u64),
                }
            }
        }
        black_box(decode_acc);
        decode_all_ns.push(t1.elapsed().as_nanos() as f64 / ROWS as f64);

        // Parse + O(1) column(7) (varied UTF-8 strings) across ALL 100k varied frames (M1).
        let t2 = Instant::now();
        let mut col7_acc = 0usize;
        for &(start, end) in &ranges {
            let frame = black_box(&arena[start..end]);
            let view = RowTapeView::parse(frame).unwrap();
            if let TapeValue::Utf8(s) = black_box(view.column(black_box(7)).unwrap()) {
                col7_acc = col7_acc.wrapping_add(s.len());
            }
        }
        black_box(col7_acc);
        col7_varied_ns.push(t2.elapsed().as_nanos() as f64 / ROWS as f64);

        // Parse + O(1) column(0) (fixed I64) across ALL 100k varied frames.
        let t3 = Instant::now();
        let mut col0_acc = 0i64;
        for &(start, end) in &ranges {
            let frame = black_box(&arena[start..end]);
            let view = RowTapeView::parse(frame).unwrap();
            if let TapeValue::I64(v) = black_box(view.column(black_box(0)).unwrap()) {
                col0_acc = col0_acc.wrapping_add(v);
            }
        }
        black_box(col0_acc);
        col0_varied_ns.push(t3.elapsed().as_nanos() as f64 / ROWS as f64);
    }

    encode_stream_ns.sort_by(f64::total_cmp);
    encode_owned_ns.sort_by(f64::total_cmp);
    decode_all_ns.sort_by(f64::total_cmp);
    col7_varied_ns.sort_by(f64::total_cmp);
    col0_varied_ns.sort_by(f64::total_cmp);

    let mean_bytes = total_bytes_offset_table as f64 / ROWS as f64;
    let mean_compact_bytes = total_bytes_compact as f64 / ROWS as f64;
    let mean_named_bytes = total_bytes_named as f64 / 10_000.0;
    let overhead_offset_bytes = (16 + META_BYTES.len() + usize::from(COL_COUNT) + usize::from(COL_COUNT) * 4) as f64;
    let overhead_compact_bytes = (16 + META_BYTES.len() + usize::from(COL_COUNT)) as f64;

    println!("\n=== test_zero_heap_alloc_streaming_encode_decode ===");
    println!(
        "Rows tested: {ROWS} (10 columns, 16-byte meta, mixed nulls/bools/i64/f64/ts/utf8/bytes)"
    );
    println!(
        "Counted-region heap allocations (100k Vec<u8> streaming encode+decode): allocs={}, reallocs={}, deallocs={}, bytes={}",
        delta_vec.allocs, delta_vec.reallocs, delta_vec.deallocs, delta_vec.bytes
    );
    println!(
        "Counted-region heap allocations (10k &mut [u8] encode+decode): allocs={}, reallocs={}, deallocs={}",
        delta_slice.allocs, delta_slice.reallocs, delta_slice.deallocs
    );
    println!(
        "Counted-region heap allocations (10k Named Mode encode+decode): allocs={}, reallocs={}, deallocs={}",
        delta_named.allocs, delta_named.reallocs, delta_named.deallocs
    );
    println!(
        "M15 Baseline Vec<OwnedValue> (100k rows): allocs={} ({:.2}/row), deallocs={}, bytes={} ({:.1} B/row)",
        delta_owned.allocs,
        delta_owned.allocs as f64 / ROWS as f64,
        delta_owned.deallocs,
        delta_owned.bytes,
        delta_owned.bytes as f64 / ROWS as f64
    );
    println!(
        "Mean wire size (10-col positional, w/ offset table): {:.2} B/row (framing header+meta+tags+offsets = {:.0} B = {:.1}%)",
        mean_bytes,
        overhead_offset_bytes,
        100.0 * overhead_offset_bytes / mean_bytes
    );
    println!(
        "Mean wire size (10-col positional, compact no-offset): {:.2} B/row (framing header+meta+tags = {:.0} B = {:.1}%, saves {:.2} B/row)",
        mean_compact_bytes,
        overhead_compact_bytes,
        100.0 * overhead_compact_bytes / mean_compact_bytes,
        mean_bytes - mean_compact_bytes
    );
    println!("Mean wire size (4-col named mode, w/ offset table):  {mean_named_bytes:.2} B/row");
    println!(
        "Streaming encode ns/row (5 runs x 100k varied):         min={:.2}, median={:.2}, max={:.2}",
        encode_stream_ns[0],
        encode_stream_ns[TIMING_RUNS / 2],
        encode_stream_ns[TIMING_RUNS - 1]
    );
    println!(
        "Owned Vec<OwnedValue> build+encode ns/row (M15, 5x100k): min={:.2}, median={:.2}, max={:.2} ({:.2}x slower at median)",
        encode_owned_ns[0],
        encode_owned_ns[TIMING_RUNS / 2],
        encode_owned_ns[TIMING_RUNS - 1],
        encode_owned_ns[TIMING_RUNS / 2] / encode_stream_ns[TIMING_RUNS / 2]
    );
    println!(
        "Full 10-col decode ns/row across 100k arena (M1, 5x100k): min={:.2}, median={:.2}, max={:.2}",
        decode_all_ns[0],
        decode_all_ns[TIMING_RUNS / 2],
        decode_all_ns[TIMING_RUNS - 1]
    );
    println!(
        "Parse + column(7) UTF-8 across 100k arena (M1, 5x100k):   min={:.2}, median={:.2}, max={:.2}",
        col7_varied_ns[0],
        col7_varied_ns[TIMING_RUNS / 2],
        col7_varied_ns[TIMING_RUNS - 1]
    );
    println!(
        "Parse + column(0) I64 across 100k arena (M1, 5x100k):     min={:.2}, median={:.2}, max={:.2}",
        col0_varied_ns[0],
        col0_varied_ns[TIMING_RUNS / 2],
        col0_varied_ns[TIMING_RUNS - 1]
    );
}
