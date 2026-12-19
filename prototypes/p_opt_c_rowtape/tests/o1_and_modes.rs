//! O(1) column access microbenchmarks (per-kind breakdown M8, black_box(&view) M9),
//! column-count scaling 10 / 1,000 / 65,535 with value checks (R4), cold LLC-busting
//! arena random access (R9), duplicate-name behavior characterization (R6), Named Mode,
//! and SchemaDictionary tests.

use p_opt_c_rowtape::{
    ColumnDef, ColumnType, RowTapeBuilder, RowTapeView, SchemaDictionary, TapeError, TapeValue,
};
use std::hint::black_box;
use std::time::Instant;

fn build_row_with_prefix_size(prefix_str_len: usize) -> Vec<u8> {
    let prefix = "x".repeat(prefix_str_len);
    let mut buf = Vec::with_capacity(prefix_str_len * 7 + 512);
    let mut b = RowTapeBuilder::positional_in_vec(&mut buf, 9, 10, b"bench-meta").unwrap();
    for _ in 0..7 {
        b.put_str(&prefix).unwrap();
    }
    b.put_i64(777_777_777).unwrap(); // column 7: I64
    b.put_str("target-col-8").unwrap(); // column 8: Utf8
    b.put_bool(true).unwrap(); // column 9: BoolTrue (0 payload bytes)
    b.finish().unwrap();
    buf
}

fn build_wide_row(col_count: u16, with_offsets: bool) -> (Vec<u8>, i64) {
    let sentinel = 0x7777_0000i64 + i64::from(col_count);
    let mut buf = Vec::with_capacity(usize::from(col_count) * 16 + 64);
    let mut b = if with_offsets {
        RowTapeBuilder::positional_in_vec(&mut buf, 5, col_count, b"wide").unwrap()
    } else {
        RowTapeBuilder::positional_compact_in_vec(&mut buf, 5, col_count, b"wide").unwrap()
    };
    for c in 0..(col_count - 1) {
        // Mix zero-byte tags and 8-byte integers so compact skipping walks heterogeneous entries.
        match c % 3 {
            0 => b.put_i64(i64::from(c)).unwrap(),
            1 => b.put_bool(c % 2 == 0).unwrap(),
            _ => b.put_null().unwrap(),
        }
    }
    b.put_i64(sentinel).unwrap();
    b.finish().unwrap();
    (buf, sentinel)
}

fn measure_column_access_ns(
    frame: &[u8],
    indices: &[usize],
    iters: usize,
    runs: usize,
) -> Vec<f64> {
    let view = RowTapeView::parse(frame).unwrap();
    let mut results = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t0 = Instant::now();
        let mut acc = 0u64;
        for step in 0..iters {
            let v = black_box(&view);
            let col = black_box(indices[step % indices.len()]);
            match black_box(v.column(col).unwrap()) {
                TapeValue::Null => acc = acc.wrapping_add(1),
                TapeValue::Bool(b) => acc = acc.wrapping_add(b as u64),
                TapeValue::I64(n) | TapeValue::TimestampUs(n) => {
                    acc = acc.wrapping_add(n as u64);
                }
                TapeValue::F64(f) => acc = acc.wrapping_add(f.to_bits()),
                TapeValue::Utf8(s) => acc = acc.wrapping_add(s.len() as u64),
                TapeValue::Bytes(b) => acc = acc.wrapping_add(b.len() as u64),
            }
        }
        black_box(acc);
        results.push(t0.elapsed().as_nanos() as f64 / iters as f64);
    }
    results.sort_by(f64::total_cmp);
    results
}

fn measure_last_col_verified_ns(
    frame: &[u8],
    last_idx: usize,
    expected_sentinel: i64,
    iters: usize,
    runs: usize,
) -> Vec<f64> {
    let view = RowTapeView::parse(frame).unwrap();
    // Upfront correctness check before timing.
    assert_eq!(
        view.column(last_idx).unwrap(),
        TapeValue::I64(expected_sentinel),
        "last column {last_idx} decoded wrong value"
    );

    let mut results = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t0 = Instant::now();
        let mut matched: usize = 0;
        for _ in 0..iters {
            let v = black_box(&view);
            let col = black_box(last_idx);
            if black_box(v.column(col).unwrap()) == TapeValue::I64(expected_sentinel) {
                matched += 1;
            }
        }
        assert_eq!(
            matched, iters,
            "every timed read of col {last_idx} must match sentinel {expected_sentinel}"
        );
        results.push(t0.elapsed().as_nanos() as f64 / iters as f64);
    }
    results.sort_by(f64::total_cmp);
    results
}

fn measure_op_ns<F: FnMut(usize) -> u64>(iters: usize, runs: usize, mut op: F) -> Vec<f64> {
    let mut results = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t0 = Instant::now();
        let mut acc = 0u64;
        for step in 0..iters {
            acc = acc.wrapping_add(black_box(op(step)));
        }
        black_box(acc);
        results.push(t0.elapsed().as_nanos() as f64 / iters as f64);
    }
    results.sort_by(f64::total_cmp);
    results
}

#[test]
fn test_o1_random_column_access_benchmark_and_scaling() {
    const ITERS: usize = 500_000;
    const RUNS: usize = 9;

    // 1. Mixed-type row with varying column indices (0..10), no optimizer elimination.
    let mut mixed_buf = Vec::with_capacity(1024);
    let mut b =
        RowTapeBuilder::positional_in_vec(&mut mixed_buf, 1, 10, b"meta-0123456789").unwrap();
    b.put_i64(1001).unwrap();
    b.put_bool(true).unwrap();
    b.put_bool(false).unwrap();
    b.put_null().unwrap();
    b.put_f64(123.456).unwrap();
    b.put_timestamp_us(1_700_000_000_000_000).unwrap();
    b.put_bytes(&[1, 2, 3, 4, 5, 6, 7, 8]).unwrap();
    b.put_i64(777_777).unwrap();
    b.put_str("short-utf8").unwrap();
    b.put_str("another-ascii-field").unwrap();
    b.finish().unwrap();

    // Verify expected values on mixed_buf before timing.
    {
        let mv = RowTapeView::parse(&mixed_buf).unwrap();
        assert_eq!(mv.column(0).unwrap(), TapeValue::I64(1001));
        assert_eq!(mv.column(7).unwrap(), TapeValue::I64(777_777));
        assert_eq!(mv.column(8).unwrap(), TapeValue::Utf8("short-utf8"));
    }

    let non_utf8_indices = [7, 0, 4, 5, 1, 3, 6, 2, 7, 5];
    let all_indices = [7, 0, 8, 4, 9, 5, 1, 3, 6, 2];

    let non_utf8_ns = measure_column_access_ns(&mixed_buf, &non_utf8_indices, ITERS, RUNS);
    let all_ns = measure_column_access_ns(&mixed_buf, &all_indices, ITERS, RUNS);

    // 2. M8 Per-kind breakdown.
    let s16 = "a".repeat(16);
    let s256 = "b".repeat(256);
    let s4096 = "c".repeat(4096);
    let b16 = vec![0xABu8; 16];
    let b256 = vec![0xCDu8; 256];
    let b4096 = vec![0xEFu8; 4096];

    let mut kind_buf = Vec::with_capacity(12 * 1024);
    let mut kb =
        RowTapeBuilder::positional_in_vec(&mut kind_buf, 2, 8, b"meta-16-bytes!!!").unwrap();
    kb.put_i64(42_000).unwrap(); // 0: I64
    kb.put_bool(true).unwrap(); // 1: BoolTrue
    kb.put_str(&s16).unwrap(); // 2: Utf8 16 B
    kb.put_str(&s256).unwrap(); // 3: Utf8 256 B
    kb.put_str(&s4096).unwrap(); // 4: Utf8 4 KiB
    kb.put_bytes(&b16).unwrap(); // 5: Bytes 16 B
    kb.put_bytes(&b256).unwrap(); // 6: Bytes 256 B
    kb.put_bytes(&b4096).unwrap(); // 7: Bytes 4 KiB
    kb.finish().unwrap();

    let parse_only_ns = measure_op_ns(ITERS, RUNS, |_| {
        let view = RowTapeView::parse(black_box(kind_buf.as_slice())).unwrap();
        view.col_count() as u64
    });

    let kind_view = RowTapeView::parse(&kind_buf).unwrap();
    assert_eq!(kind_view.column(0).unwrap(), TapeValue::I64(42_000));
    assert_eq!(kind_view.column(4).unwrap(), TapeValue::Utf8(s4096.as_str()));
    assert_eq!(kind_view.column(7).unwrap(), TapeValue::Bytes(b4096.as_slice()));

    let meta_only_ns = measure_op_ns(ITERS, RUNS, |_| {
        let v = black_box(&kind_view);
        v.meta().len() as u64
    });

    let i64_ns = measure_column_access_ns(&kind_buf, &[0], ITERS, RUNS);
    let bool_ns = measure_column_access_ns(&kind_buf, &[1], ITERS, RUNS);
    let utf8_16_ns = measure_column_access_ns(&kind_buf, &[2], ITERS, RUNS);
    let utf8_256_ns = measure_column_access_ns(&kind_buf, &[3], ITERS, RUNS);
    let utf8_4k_ns = measure_column_access_ns(&kind_buf, &[4], ITERS, RUNS);
    let bytes_16_ns = measure_column_access_ns(&kind_buf, &[5], ITERS, RUNS);
    let bytes_256_ns = measure_column_access_ns(&kind_buf, &[6], ITERS, RUNS);
    let bytes_4k_ns = measure_column_access_ns(&kind_buf, &[7], ITERS, RUNS);

    // 3. Preceding payload-byte scaling proof (cols 0..6 = 8B each vs 64 KiB each).
    let small_prefix_frame = build_row_with_prefix_size(8);
    let huge_prefix_frame = build_row_with_prefix_size(65_536);

    assert_eq!(
        RowTapeView::parse(&small_prefix_frame).unwrap().column(7).unwrap(),
        TapeValue::I64(777_777_777)
    );
    assert_eq!(
        RowTapeView::parse(&huge_prefix_frame).unwrap().column(7).unwrap(),
        TapeValue::I64(777_777_777)
    );

    let col7_small = measure_column_access_ns(&small_prefix_frame, &[7, 9, 7, 9], ITERS, RUNS);
    let col7_huge = measure_column_access_ns(&huge_prefix_frame, &[7, 9, 7, 9], ITERS, RUNS);

    // 4. R4: Column-count scaling across 10, 1,000, and 65,535 columns (indexed vs compact),
    // asserting the exact sentinel value read on every iteration.
    let (w10_idx, s10) = build_wide_row(10, true);
    let (w10_cmp, _) = build_wide_row(10, false);
    let (w1k_idx, s1k) = build_wide_row(1_000, true);
    let (w1k_cmp, _) = build_wide_row(1_000, false);
    let (w65k_idx, s65k) = build_wide_row(65_535, true);
    let (w65k_cmp, _) = build_wide_row(65_535, false);

    const WIDE_RUNS: usize = 5;
    let w10_idx_ns = measure_last_col_verified_ns(&w10_idx, 9, s10, 200_000, WIDE_RUNS);
    let w10_cmp_ns = measure_last_col_verified_ns(&w10_cmp, 9, s10, 200_000, WIDE_RUNS);
    let w1k_idx_ns = measure_last_col_verified_ns(&w1k_idx, 999, s1k, 200_000, WIDE_RUNS);
    let w1k_cmp_ns = measure_last_col_verified_ns(&w1k_cmp, 999, s1k, 20_000, WIDE_RUNS);
    let w65k_idx_ns = measure_last_col_verified_ns(&w65k_idx, 65_534, s65k, 200_000, WIDE_RUNS);
    let w65k_cmp_ns = measure_last_col_verified_ns(&w65k_cmp, 65_534, s65k, 1_000, WIDE_RUNS);

    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(0);

    let fmt_line = |label: &str, v: &[f64]| {
        let n = v.len();
        println!(
            "  {label:<54} min={:8.2} ns, median={:8.2} ns, max={:8.2} ns",
            v[0],
            v[n / 2],
            v[n - 1]
        );
    };

    println!("\n=== test_o1_random_column_access_benchmark_and_scaling ===");
    println!(
        "Available CPU cores: {cores} | Hot-loop runs: {RUNS} x {ITERS} (black_box(&view), index, output)"
    );
    fmt_line("RowTapeView::parse() alone:", &parse_only_ns);
    fmt_line("view.meta() alone:", &meta_only_ns);
    fmt_line("view.column(I64) [8 B fixed]:", &i64_ns);
    fmt_line("view.column(BoolTrue) [0 B payload]:", &bool_ns);
    fmt_line("view.column(Bytes 16 B):", &bytes_16_ns);
    fmt_line("view.column(Bytes 256 B):", &bytes_256_ns);
    fmt_line("view.column(Bytes 4 KiB):", &bytes_4k_ns);
    fmt_line("view.column(Utf8 16 B)   [lazy UTF-8 check]:", &utf8_16_ns);
    fmt_line("view.column(Utf8 256 B)  [lazy UTF-8 check]:", &utf8_256_ns);
    fmt_line("view.column(Utf8 4 KiB)  [lazy UTF-8 check]:", &utf8_4k_ns);
    fmt_line("Varying cols (non-UTF8: i64/f64/ts/bool/null/bytes):", &non_utf8_ns);
    fmt_line("Varying cols (incl. short lazy UTF-8):", &all_ns);
    fmt_line(
        &format!("Payload-size scaling col(7/9) 8B prefix ({} B):", small_prefix_frame.len()),
        &col7_small,
    );
    fmt_line(
        &format!("Payload-size scaling col(7/9) 64KiB prefix ({} B):", huge_prefix_frame.len()),
        &col7_huge,
    );
    println!("R4 Column-count scaling (reading last column, sentinel verified every iter, 5 runs):");
    fmt_line(
        &format!("  10 cols    indexed ({} B, 200k iters):", w10_idx.len()),
        &w10_idx_ns,
    );
    fmt_line(
        &format!("  10 cols    compact ({} B, 200k iters):", w10_cmp.len()),
        &w10_cmp_ns,
    );
    fmt_line(
        &format!("  1,000 cols indexed ({} B, 200k iters):", w1k_idx.len()),
        &w1k_idx_ns,
    );
    fmt_line(
        &format!("  1,000 cols compact ({} B, 20k iters):", w1k_cmp.len()),
        &w1k_cmp_ns,
    );
    fmt_line(
        &format!("  65,535 cols indexed ({} B, 200k iters):", w65k_idx.len()),
        &w65k_idx_ns,
    );
    fmt_line(
        &format!("  65,535 cols compact ({} B, 1k iters):", w65k_cmp.len()),
        &w65k_cmp_ns,
    );
}

/// R9: Cold-ish LLC-busting random column access across a ~256 MiB arena using
/// data-dependent pointer-chasing indices so out-of-order execution cannot prefetch
/// future frames in parallel.
#[test]
fn test_r9_cold_arena_random_column_access() {
    const TARGET_ARENA_BYTES: usize = 256 * 1024 * 1024; // 256 MiB (> LLC on M5 Pro & Xeon)
    const LOOKUPS_PER_RUN: usize = 200_000;
    const RUNS: usize = 5;

    let mut scratch = Vec::with_capacity(512);
    let mut b = RowTapeBuilder::positional_in_vec(&mut scratch, 1, 8, b"cold-arena-meta!").unwrap();
    b.put_i64(0).unwrap();
    b.put_bool(true).unwrap();
    b.put_f64(1.25).unwrap();
    b.put_timestamp_us(1_700_000_000_000_000).unwrap();
    b.put_str("padding-column-4-xxxxxxxxxxxxxxxxxxxxxxxx").unwrap();
    b.put_bytes(&[0x55; 32]).unwrap();
    b.put_null().unwrap();
    b.put_str("target-col-7-utf8-0123456789abcdef").unwrap();
    let frame_len = b.finish().unwrap();

    let frame_count = TARGET_ARENA_BYTES / frame_len;
    let total_bytes = frame_count * frame_len;
    let mut arena = vec![0u8; total_bytes];

    // Write distinct `col0 = frame_idx` into each frame so every lookup is verifiable.
    // Also overwrite the first 8 bytes of column 7 with `idx` in hex, so the byte loaded from
    // the string differs per frame and cannot be predicted from the previous read.
    const COL7: &[u8] = b"target-col-7-utf8-0123456789abcdef";
    let col0_payload_offset = 16 + 16 + 8 + 8 * 4;
    let col7_text_offset = scratch
        .windows(COL7.len())
        .position(|w| w == COL7)
        .expect("column 7 text present in the template frame");
    for idx in 0..frame_count {
        let base = idx * frame_len;
        arena[base..base + frame_len].copy_from_slice(&scratch[..frame_len]);
        arena[base + col0_payload_offset..base + col0_payload_offset + 8]
            .copy_from_slice(&(idx as i64).to_le_bytes());
        arena[base + col7_text_offset..base + col7_text_offset + 8]
            .copy_from_slice(format!("{idx:08x}").as_bytes());
    }

    // Sanity check a sample frame.
    {
        let sample_idx = frame_count / 2;
        let v = RowTapeView::parse(&arena[sample_idx * frame_len..(sample_idx + 1) * frame_len])
            .unwrap();
        assert_eq!(v.column(0).unwrap(), TapeValue::I64(sample_idx as i64));
        assert_eq!(
            v.column(7).unwrap(),
            TapeValue::Utf8(&format!("{sample_idx:08x}ol-7-utf8-0123456789abcdef"))
        );
    }

    // Dependent SplitMix64 step mixes the previously loaded value into the next frame index.
    #[inline]
    fn next_idx(state: u64, dep: u64, bound: usize) -> (u64, usize) {
        let s = state.wrapping_add(0x9e37_79b9_7f4a_7c15) ^ dep;
        let mut z = s;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (s, (z as usize) % bound)
    }

    let mut cold_i64_ns = Vec::with_capacity(RUNS);
    let mut cold_utf8_ns = Vec::with_capacity(RUNS);

    for run in 0..RUNS {
        // Cold parse + column(0) I64 with data dependency on loaded i64.
        let mut state = 0x1234_5678_9abc_def0u64.wrapping_add(run as u64);
        let mut dep = 0u64;
        let t0 = Instant::now();
        for _ in 0..LOOKUPS_PER_RUN {
            let (ns, idx) = next_idx(state, dep, frame_count);
            state = ns;
            let base = idx * frame_len;
            let frame = black_box(&arena[base..base + frame_len]);
            let view = RowTapeView::parse(frame).unwrap();
            let TapeValue::I64(v) = black_box(view.column(black_box(0)).unwrap()) else {
                panic!("expected I64");
            };
            // Opaque copy: after `assert_eq!(v, idx)` the compiler may replace `v` with `idx`,
            // which would remove the dependency on the load and let the reads overlap.
            let dep_v = black_box(v);
            assert_eq!(v, idx as i64);
            dep = dep_v as u64;
        }
        black_box(dep);
        cold_i64_ns.push(t0.elapsed().as_nanos() as f64 / LOOKUPS_PER_RUN as f64);

        // Cold parse + column(7) Utf8 (34 B) with data dependency on loaded byte.
        let mut state = 0xfedc_ba98_7654_3210u64.wrapping_add(run as u64);
        let mut dep = 0u64;
        let t1 = Instant::now();
        for _ in 0..LOOKUPS_PER_RUN {
            let (ns, idx) = next_idx(state, dep, frame_count);
            state = ns;
            let base = idx * frame_len;
            let frame = black_box(&arena[base..base + frame_len]);
            let view = RowTapeView::parse(frame).unwrap();
            let TapeValue::Utf8(s) = black_box(view.column(black_box(7)).unwrap()) else {
                panic!("expected Utf8");
            };
            let head: [u8; 8] = s.as_bytes()[..8].try_into().unwrap();
            dep = black_box(u64::from_le_bytes(head));
        }
        black_box(dep);
        cold_utf8_ns.push(t1.elapsed().as_nanos() as f64 / LOOKUPS_PER_RUN as f64);
    }

    cold_i64_ns.sort_by(f64::total_cmp);
    cold_utf8_ns.sort_by(f64::total_cmp);

    println!("\n=== test_r9_cold_arena_random_column_access ===");
    println!(
        "Cold arena: {:.1} MiB ({frame_count} frames x {frame_len} B) | {RUNS} runs x {LOOKUPS_PER_RUN} data-dependent random lookups",
        total_bytes as f64 / (1024.0 * 1024.0)
    );
    println!(
        "  Cold parse + column(0) I64:       min={:6.2} ns, median={:6.2} ns, max={:6.2} ns",
        cold_i64_ns[0],
        cold_i64_ns[RUNS / 2],
        cold_i64_ns[RUNS - 1]
    );
    println!(
        "  Cold parse + column(7) Utf8 34 B: min={:6.2} ns, median={:6.2} ns, max={:6.2} ns",
        cold_utf8_ns[0],
        cold_utf8_ns[RUNS / 2],
        cold_utf8_ns[RUNS - 1]
    );
}

#[test]
fn test_named_mode_schema_dictionary_and_slice_bounds() {
    // 1. Named Mode round-trip + lookup by name + promotion to SchemaDictionary.
    let mut buf = Vec::with_capacity(512);
    let mut b = RowTapeBuilder::named_in_vec(&mut buf, 0, 5, b"adhoc").unwrap();
    b.put_named_i64("event_id", 9001).unwrap();
    b.put_named_bool("ok", false).unwrap();
    b.put_named_f64("latency_ms", 12.75).unwrap();
    b.put_named_str("region", "us-west-2").unwrap();
    b.put_named_null("error").unwrap();
    b.finish().unwrap();

    let view = RowTapeView::parse_validated(&buf).unwrap();
    assert!(view.is_named());
    assert_eq!(view.meta(), b"adhoc");
    assert_eq!(
        view.column_by_name("region").unwrap(),
        Some(TapeValue::Utf8("us-west-2"))
    );
    assert_eq!(
        view.column_by_name("error").unwrap(),
        Some(TapeValue::Null)
    );
    assert_eq!(view.column_by_name("missing").unwrap(), None);

    let mut dict = SchemaDictionary::new();
    let schema_id = dict.register_from_named_row("api_events", &view).unwrap();
    let schema = dict.get(schema_id).unwrap();
    assert_eq!(schema.table_name, "api_events");
    assert_eq!(schema.col_count(), 5);
    assert_eq!(schema.index_of("region"), Some(3));
    assert_eq!(schema.columns[0].col_type, ColumnType::I64);
    assert_eq!(schema.columns[4].col_type, ColumnType::Any);

    // Explicit registration + Positional Mode resolution through SchemaDictionary.
    let explicit_id = dict.register(
        "metrics",
        vec![
            ColumnDef::new("host", ColumnType::Utf8, false),
            ColumnDef::new("cpu", ColumnType::F64, false),
        ],
    );
    let mut pos_buf = Vec::with_capacity(256);
    let mut pb = RowTapeBuilder::positional_in_vec(&mut pos_buf, explicit_id, 2, &[]).unwrap();
    pb.put_str("node-07").unwrap();
    pb.put_f64(0.875).unwrap();
    pb.finish().unwrap();

    let pos_view = RowTapeView::parse_validated(&pos_buf).unwrap();
    let resolved = dict.get(pos_view.schema_id()).unwrap();
    let host_idx = resolved.index_of("host").unwrap();
    let cpu_idx = resolved.index_of("cpu").unwrap();
    assert_eq!(
        pos_view.column(host_idx).unwrap(),
        TapeValue::Utf8("node-07")
    );
    assert_eq!(pos_view.column(cpu_idx).unwrap(), TapeValue::F64(0.875));

    // Mode mismatch safety checks.
    assert!(matches!(
        pos_view.named_column(0),
        Err(TapeError::ModeMismatch {
            expected_named: true,
            actual_named: false
        })
    ));

    // Fixed slice BufferTooSmall safety check.
    let mut tiny = [0u8; 20];
    let err = RowTapeBuilder::positional_in_slice(&mut tiny, 1, 4, &[]).err();
    assert!(matches!(err, Some(TapeError::BufferTooSmall { .. })));

    // Incomplete row & too many columns safety checks.
    let mut b_inc = RowTapeBuilder::positional_in_vec(&mut pos_buf, 1, 2, &[]).unwrap();
    b_inc.put_i64(1).unwrap();
    assert!(matches!(
        b_inc.finish(),
        Err(TapeError::IncompleteRow {
            written: 1,
            expected: 2
        })
    ));

    let mut b_over = RowTapeBuilder::positional_in_vec(&mut pos_buf, 1, 1, &[]).unwrap();
    b_over.put_null().unwrap();
    assert!(matches!(
        b_over.put_null(),
        Err(TapeError::TooManyColumns { max_cols: 1 })
    ));
}

/// R6: Pins today's duplicate-name behavior in Named Mode vs SchemaDictionary promotion
/// without choosing a product duplicate-name policy (recorded as an open question).
#[test]
fn test_r6_duplicate_names_behavior() {
    let mut buf = Vec::with_capacity(128);
    let mut b = RowTapeBuilder::named_in_vec(&mut buf, 0, 2, &[]).unwrap();
    b.put_named_i64("x", 1).unwrap();
    b.put_named_i64("x", 2).unwrap();
    b.finish().unwrap();

    let view = RowTapeView::parse_strict(&buf).unwrap();
    assert_eq!(view.named_column(0).unwrap(), ("x", TapeValue::I64(1)));
    assert_eq!(view.named_column(1).unwrap(), ("x", TapeValue::I64(2)));

    // Inline `column_by_name` scans forward and returns the FIRST match (`1`).
    assert_eq!(view.column_by_name("x").unwrap(), Some(TapeValue::I64(1)));

    // `SchemaDictionary::register_from_named_row` collects into a HashMap, so the LAST key wins (`index 1` -> `2`).
    let mut dict = SchemaDictionary::new();
    let sid = dict.register_from_named_row("dup_tbl", &view).unwrap();
    let schema = dict.get(sid).unwrap();
    assert_eq!(schema.columns.len(), 2);
    assert_eq!(schema.index_of("x"), Some(1));
    assert_eq!(
        view.column(schema.index_of("x").unwrap()).unwrap(),
        TapeValue::I64(2)
    );
}
