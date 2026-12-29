use k17::{OwnedValue, RowRef, RowWriter, ValueRef};
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

// ============================================================================
// Counting global allocator (for Part A heap allocation measurement only;
// the packed row layout itself in k17::* uses #![forbid(unsafe_code)]).
// ============================================================================

struct CountingAlloc;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static REALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static DEALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if TRACKING.load(Ordering::Relaxed) {
            DEALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            REALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

#[derive(Debug, Clone, Copy)]
struct AllocSnapshot {
    allocs: u64,
    reallocs: u64,
    deallocs: u64,
    bytes: u64,
}

fn measure_allocs<F: FnOnce() -> u64>(f: F) -> (AllocSnapshot, u64) {
    ALLOC_COUNT.store(0, Ordering::SeqCst);
    REALLOC_COUNT.store(0, Ordering::SeqCst);
    DEALLOC_COUNT.store(0, Ordering::SeqCst);
    ALLOC_BYTES.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);
    let checksum = f();
    TRACKING.store(false, Ordering::SeqCst);
    let snap = AllocSnapshot {
        allocs: ALLOC_COUNT.load(Ordering::SeqCst),
        reallocs: REALLOC_COUNT.load(Ordering::SeqCst),
        deallocs: DEALLOC_COUNT.load(Ordering::SeqCst),
        bytes: ALLOC_BYTES.load(Ordering::SeqCst),
    };
    (snap, checksum)
}

// ============================================================================
// Deterministic PRNG (SplitMix64) & stats helpers
// ============================================================================

struct SplitMix64(u64);

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    #[inline]
    fn next_usize(&mut self, bound: usize) -> usize {
        (self.next_u64() as usize) % bound
    }
}

fn stats_f64(vals: &[f64]) -> (f64, f64, f64) {
    let mut s = vals.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let n = s.len();
    let min = s[0];
    let max = s[n - 1];
    let median = if n % 2 == 1 {
        s[n / 2]
    } else {
        0.5 * (s[n / 2 - 1] + s[n / 2])
    };
    (min, median, max)
}

const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";

#[inline]
fn write_hex_u32(dst: &mut [u8; 8], v: u32) {
    for i in 0..8 {
        let shift = (7 - i) * 4;
        dst[i] = HEX_LOWER[((v >> shift) & 0xf) as usize];
    }
}

#[inline]
fn parse_hex8(b: &[u8]) -> usize {
    let mut val: usize = 0;
    for &c in &b[..8] {
        let d = match c {
            b'0'..=b'9' => (c - b'0') as usize,
            b'a'..=b'f' => (c - b'a' + 10) as usize,
            b'A'..=b'F' => (c - b'A' + 10) as usize,
            _ => panic!("invalid hex byte: {c}"),
        };
        val = (val << 4) | d;
    }
    val
}

// ============================================================================
// Part A: Heap Allocations (100,000 distinct 10-column mixed rows, ~220 B/row)
// ============================================================================

struct PartASourceRow {
    c0_i64: i64,
    c1_i64: i64,
    c2_f64: f64,
    c3_opt_f64: Option<f64>,
    c4_ts: i64,
    c5_bool: bool,
    c6_str_range: (usize, usize),        // 16 B
    c7_str_range: (usize, usize),        // 28 B
    c8_opt_str_range: Option<(usize, usize)>, // 32 B (20% null)
    c9_bytes_range: (usize, usize),      // 30 B
}

struct PartADataset {
    rows: Vec<PartASourceRow>,
    str_arena: String,
    bytes_arena: Vec<u8>,
}

fn generate_part_a_dataset(num_rows: usize) -> PartADataset {
    let mut rng = SplitMix64::new(0xA17_0001);
    let mut rows = Vec::with_capacity(num_rows);
    let mut str_arena = String::with_capacity(num_rows * 76);
    let mut bytes_arena = Vec::with_capacity(num_rows * 30);

    let mut tmp = [0u8; 32];
    for i in 0..num_rows {
        let c0_i64 = i as i64 + 1;
        let c1_i64 = rng.next_u64() as i64;
        let c2_f64 = ((rng.next_u64() % 100_000) as f64) * 0.0125;
        let c3_opt_f64 = if i % 10 == 0 {
            None
        } else {
            Some(((rng.next_u64() % 10_000) as f64) * 0.001)
        };
        let c4_ts = 1_735_430_000_000_000i64 + (i as i64) * 1000;
        let c5_bool = (rng.next_u64() & 1) == 1;

        // c6: 16-byte ASCII string
        let s6_start = str_arena.len();
        let w1 = rng.next_u64();
        for j in 0..16 {
            tmp[j] = HEX_LOWER[((w1 >> ((j % 16) * 4)) & 0xf) as usize];
        }
        str_arena.push_str(std::str::from_utf8(&tmp[..16]).unwrap());
        let c6_str_range = (s6_start, str_arena.len());

        // c7: 28-byte ASCII string
        let s7_start = str_arena.len();
        let w2 = rng.next_u64();
        let w3 = rng.next_u64();
        for j in 0..16 {
            tmp[j] = HEX_LOWER[((w2 >> (j * 4)) & 0xf) as usize];
        }
        for j in 0..12 {
            tmp[16 + j] = HEX_LOWER[((w3 >> (j * 4)) & 0xf) as usize];
        }
        str_arena.push_str(std::str::from_utf8(&tmp[..28]).unwrap());
        let c7_str_range = (s7_start, str_arena.len());

        // c8: 32-byte ASCII string (20% null)
        let c8_opt_str_range = if i % 5 == 0 {
            None
        } else {
            let s8_start = str_arena.len();
            let hi = rng.next_u64();
            let lo = rng.next_u64();
            for j in 0..16 {
                tmp[j] = HEX_LOWER[((hi >> (j * 4)) & 0xf) as usize];
                tmp[16 + j] = HEX_LOWER[((lo >> (j * 4)) & 0xf) as usize];
            }
            str_arena.push_str(std::str::from_utf8(&tmp[..32]).unwrap());
            Some((s8_start, str_arena.len()))
        };

        // c9: 30-byte binary blob
        let b9_start = bytes_arena.len();
        let b1 = rng.next_u64().to_le_bytes();
        let b2 = rng.next_u64().to_le_bytes();
        let b3 = rng.next_u64().to_le_bytes();
        let b4 = rng.next_u64().to_le_bytes();
        bytes_arena.extend_from_slice(&b1);
        bytes_arena.extend_from_slice(&b2);
        bytes_arena.extend_from_slice(&b3);
        bytes_arena.extend_from_slice(&b4[..6]);
        let c9_bytes_range = (b9_start, bytes_arena.len());

        rows.push(PartASourceRow {
            c0_i64,
            c1_i64,
            c2_f64,
            c3_opt_f64,
            c4_ts,
            c5_bool,
            c6_str_range,
            c7_str_range,
            c8_opt_str_range,
            c9_bytes_range,
        });
    }

    PartADataset {
        rows,
        str_arena,
        bytes_arena,
    }
}

fn verify_row_matches(row: RowRef<'_>, src: &PartASourceRow, ds: &PartADataset) -> u64 {
    assert_eq!(row.read_col(0).unwrap(), ValueRef::I64(src.c0_i64));
    assert_eq!(row.read_col(1).unwrap(), ValueRef::I64(src.c1_i64));
    assert_eq!(row.read_col(2).unwrap(), ValueRef::F64(src.c2_f64));
    match src.c3_opt_f64 {
        Some(v) => assert_eq!(row.read_col(3).unwrap(), ValueRef::F64(v)),
        None => assert_eq!(row.read_col(3).unwrap(), ValueRef::Null),
    }
    assert_eq!(row.read_col(4).unwrap(), ValueRef::Timestamp(src.c4_ts));
    assert_eq!(row.read_col(5).unwrap(), ValueRef::Bool(src.c5_bool));
    let s6 = &ds.str_arena[src.c6_str_range.0..src.c6_str_range.1];
    assert_eq!(row.read_col(6).unwrap(), ValueRef::Str(s6));
    let s7 = &ds.str_arena[src.c7_str_range.0..src.c7_str_range.1];
    assert_eq!(row.read_col(7).unwrap(), ValueRef::Str(s7));
    match src.c8_opt_str_range {
        Some((a, b)) => assert_eq!(row.read_col(8).unwrap(), ValueRef::Str(&ds.str_arena[a..b])),
        None => assert_eq!(row.read_col(8).unwrap(), ValueRef::Null),
    }
    let b9 = &ds.bytes_arena[src.c9_bytes_range.0..src.c9_bytes_range.1];
    assert_eq!(row.read_col(9).unwrap(), ValueRef::Bytes(b9));
    (src.c0_i64 as u64) ^ (row.total_len() as u64)
}

fn run_part_a() {
    println!("=== PART A: HEAP ALLOCATIONS ===");
    let num_rows = 100_000usize;
    let ds = generate_part_a_dataset(num_rows);

    // Measure average packed row size first (outside counter).
    let mut size_buf = Vec::with_capacity(4096);
    let mut total_packed_bytes: u64 = 0;
    for src in &ds.rows {
        let mut w = RowWriter::begin(&mut size_buf, 1, 10, b"").unwrap();
        w.push_i64(src.c0_i64).unwrap();
        w.push_i64(src.c1_i64).unwrap();
        w.push_f64(src.c2_f64).unwrap();
        match src.c3_opt_f64 {
            Some(v) => w.push_f64(v).unwrap(),
            None => w.push_null().unwrap(),
        }
        w.push_timestamp(src.c4_ts).unwrap();
        w.push_bool(src.c5_bool).unwrap();
        w.push_str(&ds.str_arena[src.c6_str_range.0..src.c6_str_range.1]).unwrap();
        w.push_str(&ds.str_arena[src.c7_str_range.0..src.c7_str_range.1]).unwrap();
        match src.c8_opt_str_range {
            Some((a, b)) => w.push_str(&ds.str_arena[a..b]).unwrap(),
            None => w.push_null().unwrap(),
        }
        w.push_bytes(&ds.bytes_arena[src.c9_bytes_range.0..src.c9_bytes_range.1]).unwrap();
        let bytes = w.finish().unwrap();
        total_packed_bytes += bytes.len() as u64;
    }
    println!(
        "part_a_meta: rows={} mean_packed_bytes={:.3}",
        num_rows,
        total_packed_bytes as f64 / num_rows as f64
    );

    // Control A-neg: empty arithmetic loop (must be 0 allocs, 0 reallocs)
    let (neg_snap, neg_chk) = measure_allocs(|| {
        let mut acc: u64 = 0;
        for i in 0..num_rows as u64 {
            acc = acc.wrapping_add(black_box(i).wrapping_mul(3));
        }
        black_box(acc)
    });
    println!(
        "control_a_neg_empty: iters={} allocs={} reallocs={} deallocs={} allocs_per_iter={:.6} reallocs_per_iter={:.6} chk={}",
        num_rows,
        neg_snap.allocs,
        neg_snap.reallocs,
        neg_snap.deallocs,
        neg_snap.allocs as f64 / num_rows as f64,
        neg_snap.reallocs as f64 / num_rows as f64,
        neg_chk
    );

    // Control A-pos: deliberate 1 alloc + 1 realloc per iteration
    let (pos_snap, pos_chk) = measure_allocs(|| {
        let mut acc: u64 = 0;
        for i in 0..num_rows {
            let mut v: Vec<u8> = Vec::with_capacity(black_box(8));
            black_box(&mut v);
            for b in 0..16u8 {
                v.push(b.wrapping_add(i as u8));
            }
            acc = acc.wrapping_add(black_box(v.as_ptr() as u64) ^ (v[15] as u64));
            black_box(&v);
        }
        black_box(acc)
    });
    println!(
        "control_a_pos_alloc_realloc: iters={} allocs={} reallocs={} deallocs={} allocs_per_iter={:.6} reallocs_per_iter={:.6} chk={}",
        num_rows,
        pos_snap.allocs,
        pos_snap.reallocs,
        pos_snap.deallocs,
        pos_snap.allocs as f64 / num_rows as f64,
        pos_snap.reallocs as f64 / num_rows as f64,
        pos_chk
    );

    // Repeat 3 runs to confirm deterministic exact counts
    for run in 1..=3 {
        let mut reused_buf = Vec::with_capacity(4096);
        let (packed_snap, packed_chk) = measure_allocs(|| {
            let mut acc: u64 = 0;
            for src in &ds.rows {
                let mut w = RowWriter::begin(&mut reused_buf, 1, 10, b"").unwrap();
                w.push_i64(src.c0_i64).unwrap();
                w.push_i64(src.c1_i64).unwrap();
                w.push_f64(src.c2_f64).unwrap();
                match src.c3_opt_f64 {
                    Some(v) => w.push_f64(v).unwrap(),
                    None => w.push_null().unwrap(),
                }
                w.push_timestamp(src.c4_ts).unwrap();
                w.push_bool(src.c5_bool).unwrap();
                w.push_str(&ds.str_arena[src.c6_str_range.0..src.c6_str_range.1]).unwrap();
                w.push_str(&ds.str_arena[src.c7_str_range.0..src.c7_str_range.1]).unwrap();
                match src.c8_opt_str_range {
                    Some((a, b)) => w.push_str(&ds.str_arena[a..b]).unwrap(),
                    None => w.push_null().unwrap(),
                }
                w.push_bytes(&ds.bytes_arena[src.c9_bytes_range.0..src.c9_bytes_range.1]).unwrap();
                let bytes = w.finish().unwrap();
                let row = RowRef::open(black_box(bytes)).unwrap();
                acc = acc.wrapping_add(verify_row_matches(row, src, &ds));
            }
            black_box(acc)
        });
        println!(
            "part_a_packed_reused: run={} rows={} allocs={} reallocs={} deallocs={} bytes={} allocs_per_row={:.6} reallocs_per_row={:.6} chk={}",
            run,
            num_rows,
            packed_snap.allocs,
            packed_snap.reallocs,
            packed_snap.deallocs,
            packed_snap.bytes,
            packed_snap.allocs as f64 / num_rows as f64,
            packed_snap.reallocs as f64 / num_rows as f64,
            packed_chk
        );

        // Owned-values comparison (pre-sized Vec::with_capacity(10))
        let mut reused_buf2 = Vec::with_capacity(4096);
        let (owned_cap_snap, owned_cap_chk) = measure_allocs(|| {
            let mut acc: u64 = 0;
            for src in &ds.rows {
                let mut vals = Vec::with_capacity(black_box(10));
                vals.push(OwnedValue::I64(src.c0_i64));
                vals.push(OwnedValue::I64(src.c1_i64));
                vals.push(OwnedValue::F64(src.c2_f64));
                vals.push(match src.c3_opt_f64 {
                    Some(v) => OwnedValue::F64(v),
                    None => OwnedValue::Null,
                });
                vals.push(OwnedValue::Timestamp(src.c4_ts));
                vals.push(OwnedValue::Bool(src.c5_bool));
                vals.push(OwnedValue::Str(String::from(
                    &ds.str_arena[src.c6_str_range.0..src.c6_str_range.1],
                )));
                vals.push(OwnedValue::Str(String::from(
                    &ds.str_arena[src.c7_str_range.0..src.c7_str_range.1],
                )));
                vals.push(match src.c8_opt_str_range {
                    Some((a, b)) => OwnedValue::Str(String::from(&ds.str_arena[a..b])),
                    None => OwnedValue::Null,
                });
                vals.push(OwnedValue::Bytes(
                    ds.bytes_arena[src.c9_bytes_range.0..src.c9_bytes_range.1].to_vec(),
                ));
                let vals = black_box(vals);

                let mut w = RowWriter::begin(&mut reused_buf2, 1, 10, b"").unwrap();
                for v in &vals {
                    w.push_owned(v).unwrap();
                }
                let bytes = w.finish().unwrap();
                let row = RowRef::open(black_box(bytes)).unwrap();
                acc = acc.wrapping_add(verify_row_matches(row, src, &ds));
            }
            black_box(acc)
        });
        assert_eq!(packed_chk, owned_cap_chk);
        println!(
            "part_a_owned_with_cap: run={} rows={} allocs={} reallocs={} deallocs={} bytes={} allocs_per_row={:.6} reallocs_per_row={:.6} chk={}",
            run,
            num_rows,
            owned_cap_snap.allocs,
            owned_cap_snap.reallocs,
            owned_cap_snap.deallocs,
            owned_cap_snap.bytes,
            owned_cap_snap.allocs as f64 / num_rows as f64,
            owned_cap_snap.reallocs as f64 / num_rows as f64,
            owned_cap_chk
        );

        // Owned-values comparison (growing Vec::new() to show reallocs too)
        let mut reused_buf3 = Vec::with_capacity(4096);
        let (owned_grow_snap, owned_grow_chk) = measure_allocs(|| {
            let mut acc: u64 = 0;
            for src in &ds.rows {
                let mut vals: Vec<OwnedValue> = black_box(Vec::new());
                vals.push(OwnedValue::I64(src.c0_i64));
                vals.push(OwnedValue::I64(src.c1_i64));
                vals.push(OwnedValue::F64(src.c2_f64));
                vals.push(match src.c3_opt_f64 {
                    Some(v) => OwnedValue::F64(v),
                    None => OwnedValue::Null,
                });
                vals.push(OwnedValue::Timestamp(src.c4_ts));
                vals.push(OwnedValue::Bool(src.c5_bool));
                vals.push(OwnedValue::Str(String::from(
                    &ds.str_arena[src.c6_str_range.0..src.c6_str_range.1],
                )));
                vals.push(OwnedValue::Str(String::from(
                    &ds.str_arena[src.c7_str_range.0..src.c7_str_range.1],
                )));
                vals.push(match src.c8_opt_str_range {
                    Some((a, b)) => OwnedValue::Str(String::from(&ds.str_arena[a..b])),
                    None => OwnedValue::Null,
                });
                vals.push(OwnedValue::Bytes(
                    ds.bytes_arena[src.c9_bytes_range.0..src.c9_bytes_range.1].to_vec(),
                ));
                let vals = black_box(vals);

                let mut w = RowWriter::begin(&mut reused_buf3, 1, 10, b"").unwrap();
                for v in &vals {
                    w.push_owned(v).unwrap();
                }
                let bytes = w.finish().unwrap();
                let row = RowRef::open(black_box(bytes)).unwrap();
                acc = acc.wrapping_add(verify_row_matches(row, src, &ds));
            }
            black_box(acc)
        });
        assert_eq!(packed_chk, owned_grow_chk);
        println!(
            "part_a_owned_vec_new: run={} rows={} allocs={} reallocs={} deallocs={} bytes={} allocs_per_row={:.6} reallocs_per_row={:.6} chk={}",
            run,
            num_rows,
            owned_grow_snap.allocs,
            owned_grow_snap.reallocs,
            owned_grow_snap.deallocs,
            owned_grow_snap.bytes,
            owned_grow_snap.allocs as f64 / num_rows as f64,
            owned_grow_snap.reallocs as f64 / num_rows as f64,
            owned_grow_chk
        );
    }
}

// ============================================================================
// Part B: Cached Single-Column Reads
// ============================================================================

#[inline(never)]
fn bench_b_noop(row: RowRef<'_>, col: usize, iters: u64) -> (Duration, u64) {
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..iters {
        let r = black_box(row);
        let c = black_box(col);
        acc = acc.wrapping_add((r.total_len() as u64) ^ (c as u64));
    }
    let dt = t0.elapsed();
    (dt, black_box(acc))
}

#[inline(never)]
fn bench_b_read_i64(row: RowRef<'_>, col: usize, iters: u64) -> (Duration, u64) {
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..iters {
        let r = black_box(row);
        let c = black_box(col);
        match r.read_col(c) {
            Ok(ValueRef::I64(v)) => acc = acc.wrapping_add(v as u64),
            other => panic!("unexpected value: {other:?}"),
        }
    }
    let dt = t0.elapsed();
    (dt, black_box(acc))
}

#[inline(never)]
fn bench_b_read_str(row: RowRef<'_>, col: usize, iters: u64) -> (Duration, u64) {
    let mut acc: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..iters {
        let r = black_box(row);
        let c = black_box(col);
        match r.read_col(c) {
            Ok(ValueRef::Str(s)) => {
                let b = s.as_bytes();
                acc = acc.wrapping_add(
                    (b.len() as u64) ^ (b[0] as u64) ^ (b[b.len() - 1] as u64),
                );
            }
            other => panic!("unexpected value: {other:?}"),
        }
    }
    let dt = t0.elapsed();
    (dt, black_box(acc))
}

fn build_i64_last_row(cols: u16, target_val: i64) -> Vec<u8> {
    let mut buf = Vec::with_capacity(16 + (cols as usize) * 13 + 64);
    let mut w = RowWriter::begin(&mut buf, 10, cols, b"").unwrap();
    for i in 0..cols as usize {
        if i == cols as usize - 1 {
            w.push_i64(target_val).unwrap();
        } else {
            w.push_i64(i as i64 * 17 + 3).unwrap();
        }
    }
    w.finish().unwrap();
    buf
}

fn build_str_last_row(str_len: usize) -> Vec<u8> {
    let mut s = String::with_capacity(str_len);
    for i in 0..str_len {
        let ch = b'a' + ((i * 7 + 3) % 26) as u8;
        s.push(ch as char);
    }
    let mut buf = Vec::with_capacity(256 + str_len);
    let mut w = RowWriter::begin(&mut buf, 11, 10, b"").unwrap();
    for i in 0..9 {
        w.push_i64(i * 100 + 1).unwrap();
    }
    w.push_str(&s).unwrap();
    w.finish().unwrap();
    buf
}

fn run_part_b() {
    println!("=== PART B: FROM CACHE ===");
    // Warm up CPU frequency (P-state / turbo) before timing cache-hot microbenchmarks.
    {
        let mut w_acc: u64 = 1;
        let wt0 = Instant::now();
        while wt0.elapsed() < Duration::from_millis(500) {
            for _ in 0..100_000 {
                w_acc = w_acc.wrapping_mul(6364136223846793005).wrapping_add(1);
            }
            black_box(w_acc);
        }
        println!(
            "part_b_cpu_warmup: elapsed_ms={:.2} chk={}",
            wt0.elapsed().as_secs_f64() * 1000.0,
            black_box(w_acc)
        );
    }
    let runs = 10usize;
    let target_i64: i64 = 0x1234_5678_9abc_def0;

    let buf_c10 = build_i64_last_row(10, target_i64);
    let buf_c1000 = build_i64_last_row(1_000, target_i64);
    let buf_c65535 = build_i64_last_row(65_535, target_i64);
    let buf_str34 = build_str_last_row(34);
    let buf_str4k = build_str_last_row(4_096);
    let buf_str64k = build_str_last_row(65_536);

    let row_c10 = RowRef::open(&buf_c10).unwrap();
    let row_c1000 = RowRef::open(&buf_c1000).unwrap();
    let row_c65535 = RowRef::open(&buf_c65535).unwrap();
    let row_str34 = RowRef::open(&buf_str34).unwrap();
    let row_str4k = RowRef::open(&buf_str4k).unwrap();
    let row_str64k = RowRef::open(&buf_str64k).unwrap();

    println!(
        "part_b_row_sizes: c10={} c1000={} c65535={} str34={} str4k={} str64k={}",
        row_c10.total_len(),
        row_c1000.total_len(),
        row_c65535.total_len(),
        row_str34.total_len(),
        row_str4k.total_len(),
        row_str64k.total_len(),
    );

    let mut noop_vals = Vec::with_capacity(runs);
    let mut c10_vals = Vec::with_capacity(runs);
    let mut c1000_vals = Vec::with_capacity(runs);
    let mut c65535_vals = Vec::with_capacity(runs);
    let mut str34_vals = Vec::with_capacity(runs);
    let mut str4k_vals = Vec::with_capacity(runs);
    let mut str64k_vals = Vec::with_capacity(runs);

    let it_fast: u64 = 5_000_000;
    let it_4k: u64 = 500_000;
    let it_64k: u64 = 50_000;

    let exp_noop = ((row_c10.total_len() as u64) ^ 9u64).wrapping_mul(it_fast);
    let exp_i64 = (target_i64 as u64).wrapping_mul(it_fast);
    let str_sample = |row: RowRef<'_>, col: usize| -> u64 {
        match row.read_col(col).unwrap() {
            ValueRef::Str(s) => {
                let b = s.as_bytes();
                (b.len() as u64) ^ (b[0] as u64) ^ (b[b.len() - 1] as u64)
            }
            _ => unreachable!(),
        }
    };
    let exp_str34 = str_sample(row_str34, 9).wrapping_mul(it_fast);
    let exp_str4k = str_sample(row_str4k, 9).wrapping_mul(it_4k);
    let exp_str64k = str_sample(row_str64k, 9).wrapping_mul(it_64k);

    // Interleave all Part B cases within each round to avoid P-state drift between blocks.
    for run in 1..=runs {
        let (dt, chk) = bench_b_noop(row_c10, 9, it_fast);
        assert_eq!(chk, exp_noop);
        let ns = dt.as_nanos() as f64 / it_fast as f64;
        noop_vals.push(ns);
        println!(
            "control_b_neg_noop: run={} iters={} elapsed_ns={} ns_per_read={:.4} chk={}",
            run, it_fast, dt.as_nanos(), ns, chk
        );

        let (dt, chk) = bench_b_read_i64(row_c10, 9, it_fast);
        assert_eq!(chk, exp_i64);
        let ns = dt.as_nanos() as f64 / it_fast as f64;
        c10_vals.push(ns);
        println!(
            "part_b_i64_col10: run={} iters={} elapsed_ns={} ns_per_read={:.4} chk={}",
            run, it_fast, dt.as_nanos(), ns, chk
        );

        let (dt, chk) = bench_b_read_i64(row_c1000, 999, it_fast);
        assert_eq!(chk, exp_i64);
        let ns = dt.as_nanos() as f64 / it_fast as f64;
        c1000_vals.push(ns);
        println!(
            "part_b_i64_col1000: run={} iters={} elapsed_ns={} ns_per_read={:.4} chk={}",
            run, it_fast, dt.as_nanos(), ns, chk
        );

        let (dt, chk) = bench_b_read_i64(row_c65535, 65_534, it_fast);
        assert_eq!(chk, exp_i64);
        let ns = dt.as_nanos() as f64 / it_fast as f64;
        c65535_vals.push(ns);
        println!(
            "part_b_i64_col65535: run={} iters={} elapsed_ns={} ns_per_read={:.4} chk={}",
            run, it_fast, dt.as_nanos(), ns, chk
        );

        let (dt, chk) = bench_b_read_str(row_str34, 9, it_fast);
        assert_eq!(chk, exp_str34);
        let ns = dt.as_nanos() as f64 / it_fast as f64;
        str34_vals.push(ns);
        println!(
            "part_b_str_34b: run={} iters={} elapsed_ns={} ns_per_read={:.4} chk={}",
            run, it_fast, dt.as_nanos(), ns, chk
        );

        let (dt, chk) = bench_b_read_str(row_str4k, 9, it_4k);
        assert_eq!(chk, exp_str4k);
        let ns = dt.as_nanos() as f64 / it_4k as f64;
        str4k_vals.push(ns);
        println!(
            "part_b_str_4kib: run={} iters={} elapsed_ns={} ns_per_read={:.4} chk={}",
            run, it_4k, dt.as_nanos(), ns, chk
        );

        let (dt, chk) = bench_b_read_str(row_str64k, 9, it_64k);
        assert_eq!(chk, exp_str64k);
        let ns = dt.as_nanos() as f64 / it_64k as f64;
        str64k_vals.push(ns);
        println!(
            "part_b_control_b_pos_str_64kib: run={} iters={} elapsed_ns={} ns_per_read={:.4} chk={}",
            run, it_64k, dt.as_nanos(), ns, chk
        );
    }

    for (name, vals) in [
        ("control_b_neg_noop", &noop_vals),
        ("part_b_i64_col10", &c10_vals),
        ("part_b_i64_col1000", &c1000_vals),
        ("part_b_i64_col65535", &c65535_vals),
        ("part_b_str_34b", &str34_vals),
        ("part_b_str_4kib", &str4k_vals),
        ("part_b_control_b_pos_str_64kib", &str64k_vals),
    ] {
        let (min, med, max) = stats_f64(vals);
        println!(
            "{}_summary: min={:.4} median={:.4} max={:.4}",
            name, min, med, max
        );
    }

    // Control B-pos linearity check: 1x vs 2x iterations on i64_col10 and str_34b
    {
        let it1: u64 = 5_000_000;
        let it2: u64 = 10_000_000;
        let (dt1, chk1) = bench_b_read_i64(row_c10, 9, it1);
        let (dt2, chk2) = bench_b_read_i64(row_c10, 9, it2);
        assert_eq!(chk1, (target_i64 as u64).wrapping_mul(it1));
        assert_eq!(chk2, (target_i64 as u64).wrapping_mul(it2));
        println!(
            "control_b_pos_2x_i64: t1_ns={} t2_ns={} ratio={:.4}",
            dt1.as_nanos(),
            dt2.as_nanos(),
            dt2.as_nanos() as f64 / dt1.as_nanos() as f64
        );

        let (dts1, _) = bench_b_read_str(row_str34, 9, it1);
        let (dts2, _) = bench_b_read_str(row_str34, 9, it2);
        println!(
            "control_b_pos_2x_str34: t1_ns={} t2_ns={} ratio={:.4}",
            dts1.as_nanos(),
            dts2.as_nanos(),
            dts2.as_nanos() as f64 / dts1.as_nanos() as f64
        );
    }
}

// ============================================================================
// Part C: Not From Cache (256 MiB pseudo-random Hamiltonian cycle of 215-byte rows)
// ============================================================================
// 8-column row layout (exact fixed size = 215 bytes, every row distinct):
//   Header (16) + Meta (0) + Tags (8) + Offsets (32) = 56 bytes
//   Col 0: i64        (8B)      at row offset 56..64   -> next row index
//   Col 1: i64        (8B)      at row offset 64..72
//   Col 2: f64        (8B)      at row offset 72..80
//   Col 3: timestamp  (8B)      at row offset 80..88
//   Col 4: bool       (0B)      at row offset 88..88
//   Col 5: bytes(48B) (4+48=52) at row offset 88..140
//   Col 6: str(33B)   (4+33=37) at row offset 140..177
//   Col 7: str(34B)   (4+34=38) at row offset 177..215 (string payload at 181..215; first 8 chars = {:08x} next_idx)
// Total = 56 + 8 + 8 + 8 + 8 + 0 + 52 + 37 + 38 = 215 bytes.

const PART_C_ROW_SIZE: usize = 215;
const COL0_VAL_OFF: usize = 56;
const COL7_STR_BYTES_OFF: usize = 181;

struct RowSlab {
    slab: Vec<u8>,
    num_rows: usize,
    next_links: Vec<u32>,
}

fn build_cycle_slab(num_rows: usize, seed: u64) -> RowSlab {
    let mut rng = SplitMix64::new(seed);
    let mut perm: Vec<u32> = (0..num_rows as u32).collect();
    for i in (1..num_rows).rev() {
        let j = rng.next_usize(i + 1);
        perm.swap(i, j);
    }
    let mut next_links = vec![0u32; num_rows];
    for i in 0..num_rows {
        next_links[perm[i] as usize] = perm[(i + 1) % num_rows];
    }

    // Verify single Hamiltonian cycle visiting every row once and returning to 0.
    let mut cur = 0usize;
    for step in 0..num_rows {
        cur = next_links[cur] as usize;
        if step + 1 < num_rows {
            assert_ne!(cur, 0, "cycle closed prematurely at step {}", step + 1);
        }
    }
    assert_eq!(cur, 0, "cycle did not return to 0 after num_rows steps");

    let mut slab = Vec::with_capacity(num_rows * PART_C_ROW_SIZE);
    let mut bytes48 = [0u8; 48];
    let mut str33_buf = [0u8; 33];
    let mut str34_buf = [0u8; 34];

    for idx in 0..num_rows {
        let next_idx = next_links[idx];
        let mut w = RowWriter::begin_appending(&mut slab, 20, 8, b"").unwrap();
        w.push_i64(next_idx as i64).unwrap();
        w.push_i64((idx as i64).wrapping_mul(6364136223846793005i64) ^ 0x55aa_55aa).unwrap();
        w.push_f64((idx as f64) * 0.125 + 1.0).unwrap();
        w.push_timestamp(1_735_430_000_000_000i64 + idx as i64).unwrap();
        w.push_bool((idx & 1) == 0).unwrap();

        for chunk in 0..6 {
            let v = rng.next_u64().to_le_bytes();
            bytes48[chunk * 8..(chunk + 1) * 8].copy_from_slice(&v);
        }
        w.push_bytes(&bytes48).unwrap();

        let a = rng.next_u64();
        let b = rng.next_u64();
        for j in 0..16 {
            str33_buf[j] = HEX_LOWER[((a >> (j * 4)) & 0xf) as usize];
            str33_buf[16 + j] = HEX_LOWER[((b >> (j * 4)) & 0xf) as usize];
        }
        str33_buf[32] = b'a' + (idx % 26) as u8;
        w.push_str(std::str::from_utf8(&str33_buf).unwrap()).unwrap();

        let mut hex8 = [0u8; 8];
        write_hex_u32(&mut hex8, next_idx);
        str34_buf[0..8].copy_from_slice(&hex8);
        let c = rng.next_u64();
        let d = rng.next_u64();
        for j in 0..16 {
            str34_buf[8 + j] = HEX_LOWER[((c >> (j * 4)) & 0xf) as usize];
        }
        for j in 0..10 {
            str34_buf[24 + j] = HEX_LOWER[((d >> (j * 4)) & 0xf) as usize];
        }
        w.push_str(std::str::from_utf8(&str34_buf).unwrap()).unwrap();

        let row_bytes = w.finish().unwrap();
        assert_eq!(row_bytes.len(), PART_C_ROW_SIZE);
    }

    // Sanity-check fixed offsets on row 0 and last row
    for &check_idx in &[0usize, num_rows - 1] {
        let off = check_idx * PART_C_ROW_SIZE;
        let row = RowRef::open(&slab[off..off + PART_C_ROW_SIZE]).unwrap();
        assert_eq!(
            row.read_col(0).unwrap(),
            ValueRef::I64(next_links[check_idx] as i64)
        );
        let raw_i64 = i64::from_le_bytes(
            slab[off + COL0_VAL_OFF..off + COL0_VAL_OFF + 8]
                .try_into()
                .unwrap(),
        );
        assert_eq!(raw_i64, next_links[check_idx] as i64);
        match row.read_col(7).unwrap() {
            ValueRef::Str(s) => {
                assert_eq!(s.len(), 34);
                assert_eq!(parse_hex8(s.as_bytes()), next_links[check_idx] as usize);
            }
            _ => unreachable!(),
        }
        let raw_hex = parse_hex8(&slab[off + COL7_STR_BYTES_OFF..off + COL7_STR_BYTES_OFF + 8]);
        assert_eq!(raw_hex, next_links[check_idx] as usize);
    }

    RowSlab {
        slab,
        num_rows,
        next_links,
    }
}

#[inline(never)]
fn walk_full_i64(slab: &[u8], start_idx: usize, steps: usize) -> (Duration, usize) {
    let mut cur = start_idx;
    let t0 = Instant::now();
    for _ in 0..steps {
        let off = cur * PART_C_ROW_SIZE;
        let row = RowRef::open(&slab[off..off + PART_C_ROW_SIZE]).unwrap();
        cur = match row.read_col(0) {
            Ok(ValueRef::I64(v)) => v as usize,
            other => panic!("unexpected col 0: {other:?}"),
        };
    }
    let dt = t0.elapsed();
    (dt, black_box(cur))
}

#[inline(never)]
fn walk_full_str34(slab: &[u8], start_idx: usize, steps: usize) -> (Duration, usize, u64) {
    let mut cur = start_idx;
    let mut tail_xor: u64 = 0;
    let t0 = Instant::now();
    for _ in 0..steps {
        let off = cur * PART_C_ROW_SIZE;
        let row = RowRef::open(&slab[off..off + PART_C_ROW_SIZE]).unwrap();
        match row.read_col(7) {
            Ok(ValueRef::Str(s)) => {
                let b = s.as_bytes();
                tail_xor ^= b[33] as u64;
                cur = parse_hex8(b);
            }
            other => panic!("unexpected col 7: {other:?}"),
        }
    }
    let dt = t0.elapsed();
    (dt, black_box(cur), black_box(tail_xor))
}

#[inline(never)]
fn walk_bare_i64(slab: &[u8], start_idx: usize, steps: usize) -> (Duration, usize) {
    let mut cur = start_idx;
    let t0 = Instant::now();
    for _ in 0..steps {
        let off = cur * PART_C_ROW_SIZE + COL0_VAL_OFF;
        cur = i64::from_le_bytes([
            slab[off],
            slab[off + 1],
            slab[off + 2],
            slab[off + 3],
            slab[off + 4],
            slab[off + 5],
            slab[off + 6],
            slab[off + 7],
        ]) as usize;
    }
    let dt = t0.elapsed();
    (dt, black_box(cur))
}

#[inline(never)]
fn walk_bare_str34(slab: &[u8], start_idx: usize, steps: usize) -> (Duration, usize) {
    let mut cur = start_idx;
    let t0 = Instant::now();
    for _ in 0..steps {
        let off = cur * PART_C_ROW_SIZE + COL7_STR_BYTES_OFF;
        cur = parse_hex8(&slab[off..off + 8]);
    }
    let dt = t0.elapsed();
    (dt, black_box(cur))
}

#[inline(never)]
fn walk_seq_full_i64(slab: &[u8], num_rows: usize, start_idx: usize, steps: usize) -> (Duration, u64) {
    let mut acc: u64 = 0;
    let mut idx = start_idx;
    let t0 = Instant::now();
    for _ in 0..steps {
        let off = idx * PART_C_ROW_SIZE;
        let row = RowRef::open(&slab[off..off + PART_C_ROW_SIZE]).unwrap();
        match row.read_col(0) {
            Ok(ValueRef::I64(v)) => acc = acc.wrapping_add(v as u64),
            other => panic!("unexpected col 0: {other:?}"),
        }
        idx += 1;
        if idx == num_rows {
            idx = 0;
        }
    }
    let dt = t0.elapsed();
    (dt, black_box(acc))
}

fn expected_after_steps(next_links: &[u32], start: usize, steps: usize) -> usize {
    let mut cur = start;
    for _ in 0..steps {
        cur = next_links[cur] as usize;
    }
    cur
}

fn run_part_c_for_size(label: &str, target_mib: usize, passes: usize, steps_per_pass: usize, include_seq_control: bool) {
    let num_rows = (target_mib * 1024 * 1024) / PART_C_ROW_SIZE;
    let rs = build_cycle_slab(num_rows, 0xC17_0001u64 ^ (target_mib as u64));
    println!(
        "part_c_{}_meta: rows={} row_bytes={} total_bytes={} mib={:.3} passes={} steps_per_pass={}",
        label,
        rs.num_rows,
        PART_C_ROW_SIZE,
        rs.slab.len(),
        rs.slab.len() as f64 / (1024.0 * 1024.0),
        passes,
        steps_per_pass
    );

    // 1. Full open + read i64 (col 0)
    {
        let mut cur = 0usize;
        let mut vals = Vec::with_capacity(passes);
        for pass in 1..=passes {
            let expected = expected_after_steps(&rs.next_links, cur, steps_per_pass);
            let (dt, end_idx) = walk_full_i64(&rs.slab, cur, steps_per_pass);
            assert_eq!(end_idx, expected);
            cur = end_idx;
            let ns = dt.as_nanos() as f64 / steps_per_pass as f64;
            vals.push(ns);
            println!(
                "part_c_{}_full_i64: pass={} steps={} elapsed_ns={} ns_per_read={:.4} end_idx={}",
                label, pass, steps_per_pass, dt.as_nanos(), ns, cur
            );
        }
        let (min, med, max) = stats_f64(&vals);
        println!(
            "part_c_{}_full_i64_summary: min={:.4} median={:.4} max={:.4}",
            label, min, med, max
        );
    }

    // 2. Full open + read 34B string (col 7) + hex8 parse
    {
        let mut cur = 0usize;
        let mut vals = Vec::with_capacity(passes);
        for pass in 1..=passes {
            let expected = expected_after_steps(&rs.next_links, cur, steps_per_pass);
            let (dt, end_idx, tail_xor) = walk_full_str34(&rs.slab, cur, steps_per_pass);
            assert_eq!(end_idx, expected);
            cur = end_idx;
            let ns = dt.as_nanos() as f64 / steps_per_pass as f64;
            vals.push(ns);
            println!(
                "part_c_{}_full_str34: pass={} steps={} elapsed_ns={} ns_per_read={:.4} end_idx={} tail_xor={}",
                label, pass, steps_per_pass, dt.as_nanos(), ns, cur, tail_xor
            );
        }
        let (min, med, max) = stats_f64(&vals);
        println!(
            "part_c_{}_full_str34_summary: min={:.4} median={:.4} max={:.4}",
            label, min, med, max
        );
    }

    // 3. Bare 8-byte link walk (i64, without opening row)
    {
        let mut cur = 0usize;
        let mut vals = Vec::with_capacity(passes);
        for pass in 1..=passes {
            let expected = expected_after_steps(&rs.next_links, cur, steps_per_pass);
            let (dt, end_idx) = walk_bare_i64(&rs.slab, cur, steps_per_pass);
            assert_eq!(end_idx, expected);
            cur = end_idx;
            let ns = dt.as_nanos() as f64 / steps_per_pass as f64;
            vals.push(ns);
            println!(
                "part_c_{}_bare_i64: pass={} steps={} elapsed_ns={} ns_per_read={:.4} end_idx={}",
                label, pass, steps_per_pass, dt.as_nanos(), ns, cur
            );
        }
        let (min, med, max) = stats_f64(&vals);
        println!(
            "part_c_{}_bare_i64_summary: min={:.4} median={:.4} max={:.4}",
            label, min, med, max
        );
    }

    // 4. Bare 8-byte link walk (8 hex chars of col 7, without opening row)
    {
        let mut cur = 0usize;
        let mut vals = Vec::with_capacity(passes);
        for pass in 1..=passes {
            let expected = expected_after_steps(&rs.next_links, cur, steps_per_pass);
            let (dt, end_idx) = walk_bare_str34(&rs.slab, cur, steps_per_pass);
            assert_eq!(end_idx, expected);
            cur = end_idx;
            let ns = dt.as_nanos() as f64 / steps_per_pass as f64;
            vals.push(ns);
            println!(
                "part_c_{}_bare_str34: pass={} steps={} elapsed_ns={} ns_per_read={:.4} end_idx={}",
                label, pass, steps_per_pass, dt.as_nanos(), ns, cur
            );
        }
        let (min, med, max) = stats_f64(&vals);
        println!(
            "part_c_{}_bare_str34_summary: min={:.4} median={:.4} max={:.4}",
            label, min, med, max
        );
    }

    // 5. Optional sequential positive control (hardware prefetch + OoO allowed)
    if include_seq_control {
        let mut start = 0usize;
        let mut vals = Vec::with_capacity(passes);
        for pass in 1..=passes {
            let (dt, chk) = walk_seq_full_i64(&rs.slab, rs.num_rows, start, steps_per_pass);
            start = (start + steps_per_pass) % rs.num_rows;
            let ns = dt.as_nanos() as f64 / steps_per_pass as f64;
            vals.push(ns);
            println!(
                "control_c_pos_{}_seq_full_i64: pass={} steps={} elapsed_ns={} ns_per_read={:.4} chk={}",
                label, pass, steps_per_pass, dt.as_nanos(), ns, chk
            );
        }
        let (min, med, max) = stats_f64(&vals);
        println!(
            "control_c_pos_{}_seq_full_i64_summary: min={:.4} median={:.4} max={:.4}",
            label, min, med, max
        );
    }
}

fn run_part_c(extra_dram_check: bool) {
    println!("=== PART C: NOT FROM CACHE ===");
    let passes = 6usize;
    let steps_per_pass = 200_000usize;

    // Standard 256 MiB slab + sequential anti-prefetch control
    run_part_c_for_size("256m", 256, passes, steps_per_pass, true);

    // Cache-resident cycle (64 rows * 215 bytes = 13,760 bytes = 13.4 KiB, fits in L1d)
    let small_rows = 64usize;
    let rs_small = build_cycle_slab(small_rows, 0xC17_5555);
    println!(
        "part_c_cached_meta: rows={} row_bytes={} total_bytes={} kib={:.3} passes={} steps_per_pass={}",
        rs_small.num_rows,
        PART_C_ROW_SIZE,
        rs_small.slab.len(),
        rs_small.slab.len() as f64 / 1024.0,
        passes,
        steps_per_pass
    );

    // Cached full_i64
    {
        let mut cur = 0usize;
        let mut vals = Vec::with_capacity(passes);
        for pass in 1..=passes {
            let expected = expected_after_steps(&rs_small.next_links, cur, steps_per_pass);
            let (dt, end_idx) = walk_full_i64(&rs_small.slab, cur, steps_per_pass);
            assert_eq!(end_idx, expected);
            cur = end_idx;
            let ns = dt.as_nanos() as f64 / steps_per_pass as f64;
            vals.push(ns);
            println!(
                "part_c_cached_full_i64: pass={} steps={} elapsed_ns={} ns_per_read={:.4} end_idx={}",
                pass, steps_per_pass, dt.as_nanos(), ns, cur
            );
        }
        let (min, med, max) = stats_f64(&vals);
        println!(
            "part_c_cached_full_i64_summary: min={:.4} median={:.4} max={:.4}",
            min, med, max
        );
    }

    // Cached full_str34
    {
        let mut cur = 0usize;
        let mut vals = Vec::with_capacity(passes);
        for pass in 1..=passes {
            let expected = expected_after_steps(&rs_small.next_links, cur, steps_per_pass);
            let (dt, end_idx, tail_xor) = walk_full_str34(&rs_small.slab, cur, steps_per_pass);
            assert_eq!(end_idx, expected);
            cur = end_idx;
            let ns = dt.as_nanos() as f64 / steps_per_pass as f64;
            vals.push(ns);
            println!(
                "part_c_cached_full_str34: pass={} steps={} elapsed_ns={} ns_per_read={:.4} end_idx={} tail_xor={}",
                pass, steps_per_pass, dt.as_nanos(), ns, cur, tail_xor
            );
        }
        let (min, med, max) = stats_f64(&vals);
        println!(
            "part_c_cached_full_str34_summary: min={:.4} median={:.4} max={:.4}",
            min, med, max
        );
    }

    // Cached bare_i64 and bare_str34 for reference
    {
        let mut cur = 0usize;
        let mut vals = Vec::with_capacity(passes);
        for pass in 1..=passes {
            let expected = expected_after_steps(&rs_small.next_links, cur, steps_per_pass);
            let (dt, end_idx) = walk_bare_i64(&rs_small.slab, cur, steps_per_pass);
            assert_eq!(end_idx, expected);
            cur = end_idx;
            let ns = dt.as_nanos() as f64 / steps_per_pass as f64;
            vals.push(ns);
            println!(
                "part_c_cached_bare_i64: pass={} steps={} elapsed_ns={} ns_per_read={:.4} end_idx={}",
                pass, steps_per_pass, dt.as_nanos(), ns, cur
            );
        }
        let (min, med, max) = stats_f64(&vals);
        println!(
            "part_c_cached_bare_i64_summary: min={:.4} median={:.4} max={:.4}",
            min, med, max
        );
    }
    {
        let mut cur = 0usize;
        let mut vals = Vec::with_capacity(passes);
        for pass in 1..=passes {
            let expected = expected_after_steps(&rs_small.next_links, cur, steps_per_pass);
            let (dt, end_idx) = walk_bare_str34(&rs_small.slab, cur, steps_per_pass);
            assert_eq!(end_idx, expected);
            cur = end_idx;
            let ns = dt.as_nanos() as f64 / steps_per_pass as f64;
            vals.push(ns);
            println!(
                "part_c_cached_bare_str34: pass={} steps={} elapsed_ns={} ns_per_read={:.4} end_idx={}",
                pass, steps_per_pass, dt.as_nanos(), ns, cur
            );
        }
        let (min, med, max) = stats_f64(&vals);
        println!(
            "part_c_cached_bare_str34_summary: min={:.4} median={:.4} max={:.4}",
            min, med, max
        );
    }

    if extra_dram_check {
        println!("=== PART C DOUBT CHECK: LARGER WORKING SETS (L3 vs DRAM) ===");
        run_part_c_for_size("512m", 512, passes, steps_per_pass, false);
        run_part_c_for_size("1024m", 1024, passes, steps_per_pass, false);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let extra_dram = args.iter().any(|a| a == "--extra-dram");
    let only_dram = args.iter().any(|a| a == "--only-extra-dram");

    if only_dram {
        println!("=== PART C DOUBT CHECK: LARGER WORKING SETS (L3 vs DRAM) ===");
        run_part_c_for_size("512m", 512, 6, 200_000, false);
        run_part_c_for_size("1024m", 1024, 6, 200_000, false);
        return;
    }

    run_part_a();
    run_part_b();
    run_part_c(extra_dram);
}
