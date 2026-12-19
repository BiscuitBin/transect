//! O(1) column access microbenchmarks (per-kind breakdown M8, black_box(&view) M9),
//! scaling proof, Named Mode, and SchemaDictionary tests.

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
            // M9: pass `&view` itself through `black_box` inside the loop so the optimizer
            // cannot constant-fold its slice pointers or header fields across iterations.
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

    let non_utf8_indices = [7, 0, 4, 5, 1, 3, 6, 2, 7, 5];
    let all_indices = [7, 0, 8, 4, 9, 5, 1, 3, 6, 2];

    let non_utf8_ns = measure_column_access_ns(&mixed_buf, &non_utf8_indices, ITERS, RUNS);
    let all_ns = measure_column_access_ns(&mixed_buf, &all_indices, ITERS, RUNS);

    // 2. M8 Per-kind breakdown: parse alone, meta() alone, I64, Bytes (16B/256B/4KiB),
    // and Utf8 (16B/256B/4KiB) showing lazy UTF-8 re-validation scales as O(string len).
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

    // 3. O(1) scaling proof: compare column(7) access when columns 0..6 hold 8 B each (56 B total)
    // vs 65,536 B each (458,752 B total before column 7).
    let small_prefix_frame = build_row_with_prefix_size(8);
    let huge_prefix_frame = build_row_with_prefix_size(65_536);

    let col7_small = measure_column_access_ns(&small_prefix_frame, &[7, 9, 7, 9], ITERS, RUNS);
    let col7_huge = measure_column_access_ns(&huge_prefix_frame, &[7, 9, 7, 9], ITERS, RUNS);

    // Contrast: compact mode (no offset table) on the huge-prefix frame.
    let mut compact_huge = Vec::with_capacity(65_536 * 7 + 512);
    let big_str = "x".repeat(65_536);
    let mut bc =
        RowTapeBuilder::positional_compact_in_vec(&mut compact_huge, 9, 10, b"bench-meta").unwrap();
    for _ in 0..7 {
        bc.put_str(&big_str).unwrap();
    }
    bc.put_i64(777_777_777).unwrap();
    bc.put_str("target-col-8").unwrap();
    bc.put_bool(true).unwrap();
    bc.finish().unwrap();
    let col7_compact_huge = measure_column_access_ns(&compact_huge, &[7, 9, 7, 9], ITERS, RUNS);

    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(0);

    let fmt_line = |label: &str, v: &[f64]| {
        println!(
            "  {label:<52} min={:6.2} ns, median={:6.2} ns, max={:6.2} ns",
            v[0],
            v[RUNS / 2],
            v[RUNS - 1]
        );
    };

    println!("\n=== test_o1_random_column_access_benchmark_and_scaling ===");
    println!(
        "Available CPU cores: {cores} | Runs: {RUNS} x {ITERS} lookups (black_box(&view), index, output)"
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
        &format!("O(1) scaling col(7/9) cols 0..6=8B ({} B frame):", small_prefix_frame.len()),
        &col7_small,
    );
    fmt_line(
        &format!("O(1) scaling col(7/9) cols 0..6=64KiB ({} B):", huge_prefix_frame.len()),
        &col7_huge,
    );
    fmt_line("Contrast: compact mode (no offset table) 64KiB:", &col7_compact_huge);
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
