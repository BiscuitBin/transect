use bytes::Bytes;
use crossbeam_channel::bounded;
use p_opt_b_msgpack_compactor::{
    encode_frame_pairs, encode_frame_struct, encode_row_pairs, run_single_table_consumer,
    scan_row_rmp, BorrowedFrame, BorrowedRow, BorrowedValue, ColumnType, CompactorError,
    ConsumerConfig, DuckDbSink, FrameMetadata, NaiveTableCompactor, RmpScanError, TableCompactor,
    WireValue, DEFAULT_FLUSH_THRESHOLD,
};
use serde::Serialize;
use std::collections::HashMap;
#[cfg(target_os = "macos")]
use std::process::Command;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};
use tempfile::tempdir;

/// Shared lock held by every test that measures wall-clock timings or prints benchmark tables
/// so timings and output lines never overlap under default parallel test execution (B3).
static TIMING_LOCK: Mutex<()> = Mutex::new(());

fn assert_slice_within(outer: &[u8], inner_ptr: *const u8, inner_len: usize, label: &str) {
    let outer_start = outer.as_ptr() as usize;
    let outer_end = outer_start + outer.len();
    let inner_start = inner_ptr as usize;
    let inner_end = inner_start + inner_len;
    assert!(
        inner_start >= outer_start && inner_end <= outer_end,
        "{label}: slice [{inner_start:#x}..{inner_end:#x}] is NOT inside buffer [{outer_start:#x}..{outer_end:#x}]"
    );
}

fn machine_info() -> String {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(0);
    let cpu = detect_cpu_model().unwrap_or_else(|| "unknown CPU".to_owned());
    format!("{os}/{arch}, CPU: {cpu}, logical cores: {cores}")
}

fn detect_cpu_model() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(cpuinfo) = std::fs::read_to_string("/proc/cpuinfo") {
            for line in cpuinfo.lines() {
                if let Some(rest) = line.strip_prefix("model name") {
                    if let Some((_, val)) = rest.split_once(':') {
                        let trimmed = val.trim();
                        if !trimmed.is_empty() {
                            return Some(trimmed.to_owned());
                        }
                    }
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = Command::new("sysctl")
            .args(["-n", "machdep.cpu.brand_string"])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
    }
    None
}

fn median_f64(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let n = sorted.len();
    if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    }
}

/// Manager check #1: Assert zero-copy pointer ranges for every `&str` key, `&str` value,
/// `&[u8]` value, and unknown `ext` payload, plus verify edge cases that cannot be borrowed
/// as `&str` (invalid UTF-8 `str` tags and nested MessagePack containers).
#[test]
fn test_zero_copy_borrowing_and_edge_cases() {
    let payload_bytes: &[u8] = &[0x00, 0xde, 0xad, 0xbe, 0xef, 0xff, 0x42];
    let tricky_str = "quotes \"here\", backslashes \\n\\t, unicode 日本語 🚀";
    let meta = FrameMetadata::new(7, 99, 1_700_000_000_123_456);

    let frame = encode_frame_pairs(
        "zero_copy_tbl",
        &meta,
        &[
            ("k_str", WireValue::Str(tricky_str)),
            ("k_bin", WireValue::Bytes(payload_bytes)),
            ("k_int", WireValue::Int(-123456)),
            ("k_flt", WireValue::Float(3.5)),
            ("k_bool", WireValue::Bool(true)),
            ("k_null", WireValue::Null),
        ],
    )
    .expect("encode frame");

    let parsed = BorrowedFrame::parse(&frame).expect("parse frame");
    assert_eq!(parsed.table_name, "zero_copy_tbl");
    assert_eq!(parsed.decode_metadata().unwrap(), meta);

    assert_slice_within(
        &frame,
        parsed.table_name.as_ptr(),
        parsed.table_name.len(),
        "frame.table_name",
    );
    assert_slice_within(
        &frame,
        parsed.metadata_bytes.as_ptr(),
        parsed.metadata_bytes.len(),
        "frame.metadata_bytes",
    );
    assert_slice_within(
        &frame,
        parsed.row_bytes.as_ptr(),
        parsed.row_bytes.len(),
        "frame.row_bytes",
    );

    let row = BorrowedRow::from_slice(parsed.row_bytes).expect("rmp-serde zero-copy decode");
    assert_eq!(row.fields.len(), 6);
    for (k, v) in &row.fields {
        assert_slice_within(parsed.row_bytes, k.as_ptr(), k.len(), &format!("key '{k}' in row_bytes"));
        assert_slice_within(&frame, k.as_ptr(), k.len(), &format!("key '{k}' in frame"));
        match v {
            BorrowedValue::Str(s) => {
                assert_slice_within(parsed.row_bytes, s.as_ptr(), s.len(), &format!("str value for '{k}'"));
                assert_slice_within(&frame, s.as_ptr(), s.len(), &format!("str value for '{k}' in frame"));
            }
            BorrowedValue::Bytes(b) => {
                assert_slice_within(parsed.row_bytes, b.as_ptr(), b.len(), &format!("bytes value for '{k}'"));
                assert_slice_within(&frame, b.as_ptr(), b.len(), &format!("bytes value for '{k}' in frame"));
            }
            _ => {}
        }
    }
    assert_eq!(row.fields[0], ("k_str", BorrowedValue::Str(tricky_str)));
    assert_eq!(row.fields[1], ("k_bin", BorrowedValue::Bytes(payload_bytes)));

    let rmp_row = scan_row_rmp(parsed.row_bytes).expect("rmp low-level decode");
    assert_eq!(rmp_row, row);
    for (k, v) in &rmp_row.fields {
        assert_slice_within(&frame, k.as_ptr(), k.len(), "rmp key");
        match v {
            BorrowedValue::Str(s) => assert_slice_within(&frame, s.as_ptr(), s.len(), "rmp str"),
            BorrowedValue::Bytes(b) => assert_slice_within(&frame, b.as_ptr(), b.len(), "rmp bytes"),
            _ => {}
        }
    }

    // Edge case A: MessagePack `str` value with INVALID UTF-8 bytes ([0xff, 0xfe, 0x80]).
    let invalid_utf8_val_buf: &[u8] = &[0x81, 0xa1, b'x', 0xa3, 0xff, 0xfe, 0x80];
    let serde_row = BorrowedRow::from_slice(invalid_utf8_val_buf)
        .expect("rmp-serde falls back to visit_borrowed_bytes for invalid-UTF-8 str values");
    match &serde_row.fields[0] {
        ("x", BorrowedValue::Bytes(raw)) => {
            assert_eq!(*raw, &[0xff, 0xfe, 0x80]);
            assert_slice_within(
                invalid_utf8_val_buf,
                raw.as_ptr(),
                raw.len(),
                "invalid utf8 fallback bytes",
            );
        }
        other => panic!("expected rmp-serde Bytes fallback, got {other:?}"),
    }
    assert!(matches!(
        scan_row_rmp(invalid_utf8_val_buf),
        Err(RmpScanError::InvalidUtf8(_))
    ));

    // Edge case B: MessagePack `str` MAP KEY with invalid UTF-8 fails with Utf8Error.
    let invalid_utf8_key_buf: &[u8] = &[0x81, 0xa2, 0xff, 0xfe, 0x01];
    let key_err = BorrowedRow::from_slice(invalid_utf8_key_buf).unwrap_err();
    assert!(
        matches!(key_err, rmp_serde::decode::Error::Utf8Error(_)),
        "expected Utf8Error for invalid UTF-8 key, got {key_err:?}"
    );

    // Edge case C: Nested MessagePack array/map allocates JSON String (cannot borrow flat slice).
    #[derive(Serialize)]
    struct NestedRow {
        id: i64,
        tags: Vec<&'static str>,
    }
    let nested_bytes = rmp_serde::to_vec_named(&NestedRow {
        id: 7,
        tags: vec!["alpha", "beta"],
    })
    .unwrap();
    let nested_row = BorrowedRow::from_slice(&nested_bytes).unwrap();
    assert_eq!(
        nested_row.fields[1],
        ("tags", BorrowedValue::NestedJson("[\"alpha\",\"beta\"]".to_owned()))
    );

    println!(
        "[zero-copy] verified pointer bounds for BorrowedFrame, BorrowedRow (rmp-serde), \
         scan_row_rmp (rmp), invalid-UTF-8 str fallback -> Bytes, invalid-UTF-8 key -> Utf8Error, \
         and nested container -> allocating JSON String"
    );
}

#[derive(Debug, Default)]
struct ProducerExpected {
    rows: i64,
    sum_id: i64,
    sum_ts: i64,
    count_col_a: i64,
    count_col_b: i64,
    sum_col_b: i64,
    count_col_c: i64,
    sum_col_c: f64,
    count_col_d: i64,
    sum_col_d: i64,
    spot_rows: Vec<(i64, i64, Option<String>, Option<i64>, Option<f64>, Option<i64>)>,
}

fn run_sparse_schema_union_with_threshold(flush_threshold: usize, expected_flushes: usize) {
    const ROWS_PER_PRODUCER: usize = 10_000;
    let (tx, rx) = bounded::<Bytes>(256);

    // Producer A: {id, ts, col_a}
    let tx_a = tx.clone();
    let handle_a = thread::spawn(move || {
        let mut exp = ProducerExpected::default();
        for i in 0..ROWS_PER_PRODUCER {
            let id = 100_000 + i as i64;
            let ts = 1_700_000_000_000 + (i as i64) * 10;
            let col_a = format!("a_val_{}", i % 100);
            let meta = FrameMetadata::new(1, i as u64, ts);
            let frame = encode_frame_pairs(
                "user_events",
                &meta,
                &[
                    ("id", WireValue::Int(id)),
                    ("ts", WireValue::Int(ts)),
                    ("col_a", WireValue::Str(&col_a)),
                ],
            )
            .expect("encode producer A");
            tx_a.send(frame).expect("send A");
            if i % 64 == 0 {
                thread::yield_now();
            }

            exp.rows += 1;
            exp.sum_id += id;
            exp.sum_ts += ts;
            exp.count_col_a += 1;
            if i == 0 || i == 5_000 || i == ROWS_PER_PRODUCER - 1 {
                exp.spot_rows
                    .push((id, ts, Some(col_a), None, None, None));
            }
        }
        exp
    });

    // Producer B: {ts, id, col_b, col_c} (reordered keys + new columns)
    let tx_b = tx.clone();
    let handle_b = thread::spawn(move || {
        let mut exp = ProducerExpected::default();
        for i in 0..ROWS_PER_PRODUCER {
            let id = 200_000 + i as i64;
            let ts = 1_700_100_000_000 + (i as i64) * 10;
            let col_b = (i as i64) * 3 - 500;
            let col_c = (i as f64) * 0.5;
            let meta = FrameMetadata::new(2, i as u64, ts);
            let frame = encode_frame_pairs(
                "user_events",
                &meta,
                &[
                    ("ts", WireValue::Int(ts)),
                    ("id", WireValue::Int(id)),
                    ("col_b", WireValue::Int(col_b)),
                    ("col_c", WireValue::Float(col_c)),
                ],
            )
            .expect("encode producer B");
            tx_b.send(frame).expect("send B");
            if i % 64 == 0 {
                thread::yield_now();
            }

            exp.rows += 1;
            exp.sum_id += id;
            exp.sum_ts += ts;
            exp.count_col_b += 1;
            exp.sum_col_b += col_b;
            exp.count_col_c += 1;
            exp.sum_col_c += col_c;
            if i == 0 || i == 4_242 || i == ROWS_PER_PRODUCER - 1 {
                exp.spot_rows
                    .push((id, ts, None, Some(col_b), Some(col_c), None));
            }
        }
        exp
    });

    // Producer C: {id, ts, col_a, [col_d every 50th row]}
    let tx_c = tx.clone();
    let handle_c = thread::spawn(move || {
        let mut exp = ProducerExpected::default();
        for i in 0..ROWS_PER_PRODUCER {
            let id = 300_000 + i as i64;
            let ts = 1_700_200_000_000 + (i as i64) * 10;
            let col_a = format!("c_val_{}", i % 50);
            let meta = FrameMetadata::new(3, i as u64, ts);

            let col_d_opt = if i % 50 == 0 {
                Some((i / 50) as i64 + 1)
            } else {
                None
            };
            let frame = if let Some(d) = col_d_opt {
                encode_frame_pairs(
                    "user_events",
                    &meta,
                    &[
                        ("id", WireValue::Int(id)),
                        ("ts", WireValue::Int(ts)),
                        ("col_a", WireValue::Str(&col_a)),
                        ("col_d", WireValue::Int(d)),
                    ],
                )
                .expect("encode producer C with col_d")
            } else {
                encode_frame_pairs(
                    "user_events",
                    &meta,
                    &[
                        ("id", WireValue::Int(id)),
                        ("ts", WireValue::Int(ts)),
                        ("col_a", WireValue::Str(&col_a)),
                    ],
                )
                .expect("encode producer C")
            };
            tx_c.send(frame).expect("send C");
            if i % 64 == 0 {
                thread::yield_now();
            }

            exp.rows += 1;
            exp.sum_id += id;
            exp.sum_ts += ts;
            exp.count_col_a += 1;
            if let Some(d) = col_d_opt {
                exp.count_col_d += 1;
                exp.sum_col_d += d;
            }
            if i == 0 || i == 1 || i == 5_000 || i == 9_950 || i == ROWS_PER_PRODUCER - 1 {
                exp.spot_rows
                    .push((id, ts, Some(col_a), None, None, col_d_opt));
            }
        }
        exp
    });

    drop(tx);

    let dir = tempdir().unwrap();
    let db_path = dir
        .path()
        .join(format!("sparse_union_thr_{flush_threshold}.duckdb"));
    let mut sink = DuckDbSink::open(&db_path).unwrap();
    let mut compactor = TableCompactor::new("user_events", flush_threshold);

    let mut seen_producers = [0usize; 4];
    let mut last_producer: Option<u32> = None;
    let mut producer_switches: usize = 0;
    let mut verified_b_wire_order = false;
    let mut flushes: usize = 0;

    for frame_buf in rx {
        let frame = BorrowedFrame::parse(&frame_buf).expect("parse frame");
        let meta = frame.decode_metadata().expect("decode metadata");
        if let Some(prev) = last_producer {
            if prev != meta.producer_id {
                producer_switches += 1;
            }
        }
        last_producer = Some(meta.producer_id);
        seen_producers[meta.producer_id as usize] += 1;

        // B5: Assert on the wire that Producer B's first map key is `ts` (reordered).
        if meta.producer_id == 2 && !verified_b_wire_order {
            let b_row = BorrowedRow::from_slice(frame.row_bytes).unwrap();
            assert_eq!(
                b_row.fields[0].0, "ts",
                "Producer B first wire key must be 'ts'"
            );
            assert_eq!(b_row.fields[1].0, "id");
            verified_b_wire_order = true;
        }

        compactor.push_frame(&frame).expect("push frame");
        if compactor.should_flush() {
            let batch = compactor.finish_batch().unwrap().unwrap();
            sink.flush_batch("user_events", &batch).unwrap();
            flushes += 1;
        }
    }
    if let Some(batch) = compactor.finish_batch().unwrap() {
        sink.flush_batch("user_events", &batch).unwrap();
        flushes += 1;
    }

    let exp_a = handle_a.join().unwrap();
    let exp_b = handle_b.join().unwrap();
    let exp_c = handle_c.join().unwrap();
    assert_eq!(seen_producers[1], ROWS_PER_PRODUCER);
    assert_eq!(seen_producers[2], ROWS_PER_PRODUCER);
    assert_eq!(seen_producers[3], ROWS_PER_PRODUCER);
    assert!(verified_b_wire_order);
    // B5: Prove producers actually interleaved in arrival order (not 3 contiguous blocks).
    assert!(
        producer_switches >= 10,
        "expected genuine producer interleaving (>= 10 switches), got {producer_switches}"
    );

    let total_rows = exp_a.rows + exp_b.rows + exp_c.rows;
    let total_sum_id = exp_a.sum_id + exp_b.sum_id + exp_c.sum_id;
    let total_sum_ts = exp_a.sum_ts + exp_b.sum_ts + exp_c.sum_ts;
    let total_count_a = exp_a.count_col_a + exp_b.count_col_a + exp_c.count_col_a;
    let total_count_b = exp_a.count_col_b + exp_b.count_col_b + exp_c.count_col_b;
    let total_sum_b = exp_a.sum_col_b + exp_b.sum_col_b + exp_c.sum_col_b;
    let total_count_c = exp_a.count_col_c + exp_b.count_col_c + exp_c.count_col_c;
    let total_sum_c = exp_a.sum_col_c + exp_b.sum_col_c + exp_c.sum_col_c;
    let total_count_d = exp_a.count_col_d + exp_b.count_col_d + exp_c.count_col_d;
    let total_sum_d = exp_a.sum_col_d + exp_b.sum_col_d + exp_c.sum_col_d;

    let (
        got_rows,
        got_sum_id,
        got_sum_ts,
        got_cnt_a,
        got_cnt_b,
        got_sum_b,
        got_cnt_c,
        got_sum_c,
        got_cnt_d,
        got_sum_d,
    ): (i64, i64, i64, i64, i64, i64, i64, f64, i64, i64) = sink
        .conn()
        .query_row(
            "SELECT COUNT(*), SUM(id)::BIGINT, SUM(ts)::BIGINT, \
                    COUNT(col_a), COUNT(col_b), SUM(col_b)::BIGINT, \
                    COUNT(col_c), SUM(col_c), \
                    COUNT(col_d), SUM(col_d)::BIGINT \
             FROM user_events",
            [],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                ))
            },
        )
        .unwrap();

    assert_eq!(got_rows, total_rows);
    assert_eq!(got_sum_id, total_sum_id);
    assert_eq!(got_sum_ts, total_sum_ts);
    assert_eq!(got_cnt_a, total_count_a);
    assert_eq!(got_cnt_b, total_count_b);
    assert_eq!(got_sum_b, total_sum_b);
    assert_eq!(got_cnt_c, total_count_c);
    assert!((got_sum_c - total_sum_c).abs() < 1e-6);
    assert_eq!(got_cnt_d, total_count_d);
    assert_eq!(got_sum_d, total_sum_d);

    let mut stmt = sink
        .conn()
        .prepare("SELECT ts, col_a, col_b, col_c, col_d FROM user_events WHERE id = ?")
        .unwrap();
    for (id, exp_ts, exp_ca, exp_cb, exp_cc, exp_cd) in exp_a
        .spot_rows
        .into_iter()
        .chain(exp_b.spot_rows)
        .chain(exp_c.spot_rows)
    {
        let (ts, ca, cb, cc, cd): (i64, Option<String>, Option<i64>, Option<f64>, Option<i64>) =
            stmt.query_row([id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .unwrap();
        assert_eq!(ts, exp_ts, "ts mismatch for id={id}");
        assert_eq!(ca, exp_ca, "col_a mismatch for id={id}");
        assert_eq!(cb, exp_cb, "col_b mismatch for id={id}");
        assert_eq!(cc, exp_cc, "col_c mismatch for id={id}");
        assert_eq!(cd, exp_cd, "col_d mismatch for id={id}");
    }

    assert_eq!(
        flushes, expected_flushes,
        "expected {expected_flushes} flush(es) at threshold {flush_threshold}, got {flushes}"
    );
    println!(
        "[sparse-union threshold={flush_threshold}] 30,000 interleaved rows ({producer_switches} producer switches, \
         {flushes} flush(es)) -> DuckDB OK: col_a={got_cnt_a}, col_b={got_cnt_b} (sum={got_sum_b}), \
         col_c={got_cnt_c} (sum={got_sum_c}), col_d={got_cnt_d} (sum={got_sum_d})"
    );
}

/// Prompt Test #1 + Manager Checks #4, B5, & F1:
/// Runs the 3-thread concurrent schema-union scenario BOTH at the default 50,000-row threshold
/// (asserted 1 flush) and at a 7,000-row threshold (asserted 5 flushes), proving interleaving,
/// Producer B wire key ordering, and exact multi-flush parity.
#[test]
fn test_heterogeneous_sparse_schema_union() {
    run_sparse_schema_union_with_threshold(DEFAULT_FLUSH_THRESHOLD, 1);
    run_sparse_schema_union_with_threshold(7_000, 5);
}

/// Manager Check #2 + B3 + B4 + D1 + F2 + F6:
/// Warm-up pass + scaling across 10, 100, 1,000, 10,000 columns with 4 present fields per row:
///   1. Watermark compactor (hot 4 columns)
///   2. Watermark compactor (pseudo-random 4 columns spread across all N columns)
///   3. Naive compactor on hot 4 columns AND on spread 4 columns (like-for-like, F6)
/// Asserts exact value and NULL placement of column `c_0` in the spread batch (F2),
/// prints per-rep median totals over all 5,001 rows with MiB units (F6),
/// and asserts all 4 scaling ratios (D1): hot ingest < 5x, both watermark totals > 10x,
/// and naive hot ingest > 20x.
#[test]
fn test_sparse_watermark_o_present_fields_scaling() {
    use duckdb::arrow::array::{Array, Int64Array};

    let _guard = TIMING_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    const PRESENT_FIELDS: usize = 4;
    const MEASURED_ROWS: usize = 5_000;
    const TOTAL_BATCH_ROWS: usize = MEASURED_ROWS + 1; // 1 seed row + 5,000 sparse rows
    const REPS: usize = 3;
    let col_counts = [10usize, 100, 1_000, 10_000];

    let hot_rows: Vec<Vec<u8>> = (0..MEASURED_ROWS)
        .map(|i| {
            encode_row_pairs(&[
                ("c_0", WireValue::Int(i as i64)),
                ("c_1", WireValue::Int((i * 7) as i64)),
                ("c_2", WireValue::Float(i as f64 * 0.25)),
                ("c_3", WireValue::Str("hot_field")),
            ])
            .unwrap()
        })
        .collect();

    // Untimed warm-up pass (B4.1).
    {
        let mut warm = TableCompactor::new("warmup", usize::MAX);
        for row in hot_rows.iter().take(1_000) {
            warm.push_row_bytes(row).unwrap();
        }
        let _ = warm.finish_batch().unwrap();
    }

    println!(
        "\n=== O(present_fields) Sparse Column Scaling Benchmark ({}) ===",
        machine_info()
    );
    println!(
        "present_fields={PRESENT_FIELDS}, measured_rows={MEASURED_ROWS}, batch_rows={TOTAL_BATCH_ROWS} (1 seed + 5000 sparse), reps={REPS} (median of per-rep metrics)"
    );
    println!(
        "{:>6} | {:>11} | {:>9} | {:>11} | {:>12} | {:>9} | {:>12} | {:>11} | {:>11} | {:>10} | {:>10}",
        "cols",
        "wm-hot ns/r",
        "wm-hot fin",
        "wm-hot tot*",
        "wm-sprd ns/r",
        "sprd fin",
        "wm-sprd tot*",
        "nv-hot ns/r",
        "nv-sprd ns",
        "batch MiB",
        "ddb flush"
    );

    let mut wm_hot_ing_by_cols = Vec::new();
    let mut wm_hot_tot_by_cols = Vec::new();
    let mut wm_sprd_ing_by_cols = Vec::new();
    let mut wm_sprd_tot_by_cols = Vec::new();
    let mut nv_hot_ing_by_cols = Vec::new();
    let mut nv_sprd_ing_by_cols = Vec::new();

    for &total_cols in &col_counts {
        let col_names: Vec<String> = (0..total_cols).map(|c| format!("c_{c}")).collect();
        let setup_pairs: Vec<(&str, WireValue<'_>)> = col_names
            .iter()
            .enumerate()
            .map(|(c, name)| {
                let v = match c {
                    2 => WireValue::Float(0.0),
                    3 => WireValue::Str("seed"),
                    _ => WireValue::Int(-1),
                };
                (name.as_str(), v)
            })
            .collect();
        let setup_row = encode_row_pairs(&setup_pairs).unwrap();

        // Deterministic pseudo-random 4 distinct columns spread across 0..total_cols (B4.2).
        // Record expected values/NULLs of `c_0` across all 5,001 rows for F2 verification!
        let mut expected_c0: Vec<Option<i64>> = Vec::with_capacity(TOTAL_BATCH_ROWS);
        expected_c0.push(Some(-1)); // seed row 0 has c_0 = -1

        let mut rng_state: u64 = 0x9e37_79b9_7f4a_7c15 ^ (total_cols as u64);
        let spread_rows: Vec<Vec<u8>> = (0..MEASURED_ROWS)
            .map(|i| {
                let mut picked = [0usize; PRESENT_FIELDS];
                let mut count = 0;
                while count < PRESENT_FIELDS {
                    rng_state ^= rng_state << 13;
                    rng_state ^= rng_state >> 7;
                    rng_state ^= rng_state << 17;
                    let idx = (rng_state as usize) % total_cols;
                    if !picked[..count].contains(&idx) {
                        picked[count] = idx;
                        count += 1;
                    }
                }
                if picked.contains(&0) {
                    expected_c0.push(Some(i as i64));
                } else {
                    expected_c0.push(None);
                }
                let pairs: Vec<(&str, WireValue<'_>)> = picked
                    .iter()
                    .map(|&idx| {
                        let v = match idx {
                            2 => WireValue::Float(i as f64 * 0.25),
                            3 => WireValue::Str("spread_val"),
                            _ => WireValue::Int(i as i64),
                        };
                        (col_names[idx].as_str(), v)
                    })
                    .collect();
                encode_row_pairs(&pairs).unwrap()
            })
            .collect();

        let mut wm_hot_ingest = Vec::with_capacity(REPS);
        let mut wm_hot_fin = Vec::with_capacity(REPS);
        let mut wm_hot_tot = Vec::with_capacity(REPS);
        let mut wm_sprd_ingest = Vec::with_capacity(REPS);
        let mut wm_sprd_fin = Vec::with_capacity(REPS);
        let mut wm_sprd_tot = Vec::with_capacity(REPS);
        let mut nv_hot_ingest = Vec::with_capacity(REPS);
        let mut nv_sprd_ingest = Vec::with_capacity(REPS);
        let mut batch_mem_bytes = 0usize;
        let mut last_wide_batch = None;

        for rep in 0..REPS {
            // 1. Watermark compactor (hot 4 columns)
            let mut wm = TableCompactor::new("wide_tbl", usize::MAX);
            wm.push_row_bytes(&setup_row).unwrap();
            assert_eq!(wm.column_count(), total_cols);

            let t0 = Instant::now();
            for row in &hot_rows {
                wm.push_row_bytes(row).unwrap();
            }
            let ing_dur = t0.elapsed();

            let tf0 = Instant::now();
            let b_wm = wm.finish_batch().unwrap().unwrap();
            let fin_dur = tf0.elapsed();
            assert_eq!(b_wm.num_rows(), TOTAL_BATCH_ROWS);
            assert_eq!(b_wm.num_columns(), total_cols);
            batch_mem_bytes = b_wm.get_array_memory_size();
            last_wide_batch = Some(b_wm);

            wm_hot_ingest.push(ing_dur.as_nanos() as f64 / MEASURED_ROWS as f64);
            wm_hot_fin.push(fin_dur.as_secs_f64() * 1_000.0);
            wm_hot_tot.push((ing_dur + fin_dur).as_nanos() as f64 / TOTAL_BATCH_ROWS as f64);

            // 2. Watermark compactor (spread 4 columns across all N)
            let mut wm_s = TableCompactor::new("wide_tbl_spread", usize::MAX);
            wm_s.push_row_bytes(&setup_row).unwrap();

            let ts0 = Instant::now();
            for row in &spread_rows {
                wm_s.push_row_bytes(row).unwrap();
            }
            let s_ing_dur = ts0.elapsed();

            let tsf0 = Instant::now();
            let b_sprd = wm_s.finish_batch().unwrap().unwrap();
            let s_fin_dur = tsf0.elapsed();
            assert_eq!(b_sprd.num_rows(), TOTAL_BATCH_ROWS);
            assert_eq!(b_sprd.num_columns(), total_cols);

            // F2: Assert exact values and NULL placement of `c_0` across all 5,001 rows!
            if rep == 0 {
                let c0_arr = b_sprd
                    .column(0)
                    .as_any()
                    .downcast_ref::<Int64Array>()
                    .expect("c_0 must be Int64Array");
                assert_eq!(c0_arr.len(), TOTAL_BATCH_ROWS);
                let mut present_cnt = 0usize;
                let mut null_cnt = 0usize;
                for (row_i, exp) in expected_c0.iter().enumerate() {
                    match exp {
                        Some(v) => {
                            assert!(
                                !c0_arr.is_null(row_i),
                                "cols={total_cols} row={row_i}: expected {v}, got NULL"
                            );
                            assert_eq!(c0_arr.value(row_i), *v);
                            present_cnt += 1;
                        }
                        None => {
                            assert!(
                                c0_arr.is_null(row_i),
                                "cols={total_cols} row={row_i}: expected NULL, got {}",
                                c0_arr.value(row_i)
                            );
                            null_cnt += 1;
                        }
                    }
                }
                assert!(present_cnt >= 2, "c_0 should appear in seed + at least 1 spread row");
                assert!(null_cnt > 0, "c_0 should have absent NULL gaps");
            }

            wm_sprd_ingest.push(s_ing_dur.as_nanos() as f64 / MEASURED_ROWS as f64);
            wm_sprd_fin.push(s_fin_dur.as_secs_f64() * 1_000.0);
            wm_sprd_tot.push((s_ing_dur + s_fin_dur).as_nanos() as f64 / TOTAL_BATCH_ROWS as f64);

            // 3. Naive compactor on hot 4 columns
            let mut naive_h = NaiveTableCompactor::new();
            naive_h.push_row_bytes(&setup_row).unwrap();
            let t1 = Instant::now();
            for row in &hot_rows {
                naive_h.push_row_bytes(row).unwrap();
            }
            let nh_dur = t1.elapsed();
            let b_nh = naive_h.finish_batch().unwrap().unwrap();
            assert_eq!(b_nh.num_rows(), TOTAL_BATCH_ROWS);
            nv_hot_ingest.push(nh_dur.as_nanos() as f64 / MEASURED_ROWS as f64);

            // 4. Naive compactor on spread 4 columns (F6: like-for-like against wm-sprd)
            let mut naive_s = NaiveTableCompactor::new();
            naive_s.push_row_bytes(&setup_row).unwrap();
            let t2 = Instant::now();
            for row in &spread_rows {
                naive_s.push_row_bytes(row).unwrap();
            }
            let ns_dur = t2.elapsed();
            let b_ns = naive_s.finish_batch().unwrap().unwrap();
            assert_eq!(b_ns.num_rows(), TOTAL_BATCH_ROWS);
            nv_sprd_ingest.push(ns_dur.as_nanos() as f64 / MEASURED_ROWS as f64);
        }

        let ddb_flush_str = if total_cols <= 1_000 {
            let dir = tempdir().unwrap();
            let mut sink = DuckDbSink::open(dir.path().join("wide.duckdb")).unwrap();
            let batch = last_wide_batch.as_ref().unwrap();
            let td0 = Instant::now();
            sink.flush_batch("wide_tbl", batch).unwrap();
            sink.conn().execute_batch("CHECKPOINT").unwrap();
            let ms = td0.elapsed().as_secs_f64() * 1_000.0;
            let (cnt, sum_c0): (i64, i64) = sink
                .conn()
                .query_row("SELECT COUNT(*), SUM(c_0)::BIGINT FROM wide_tbl", [], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .unwrap();
            assert_eq!(cnt, TOTAL_BATCH_ROWS as i64);
            let exp_sum_c0: i64 = -1 + (0..MEASURED_ROWS as i64).sum::<i64>();
            assert_eq!(sum_c0, exp_sum_c0);
            format!("{ms:.1} ms")
        } else {
            "skipped*".to_owned()
        };

        let wm_h_ing = median_f64(&wm_hot_ingest);
        let wm_h_f = median_f64(&wm_hot_fin);
        let wm_h_tot = median_f64(&wm_hot_tot);
        let wm_s_ing = median_f64(&wm_sprd_ingest);
        let wm_s_f = median_f64(&wm_sprd_fin);
        let wm_s_tot = median_f64(&wm_sprd_tot);
        let nv_h_ing = median_f64(&nv_hot_ingest);
        let nv_s_ing = median_f64(&nv_sprd_ingest);

        println!(
            "{:>6} | {:>11.1} | {:>6.2} ms | {:>11.1} | {:>12.1} | {:>6.2} ms | {:>12.1} | {:>11.1} | {:>11.1} | {:>6.2} MiB | {:>10}",
            total_cols,
            wm_h_ing,
            wm_h_f,
            wm_h_tot,
            wm_s_ing,
            wm_s_f,
            wm_s_tot,
            nv_h_ing,
            nv_s_ing,
            batch_mem_bytes as f64 / (1024.0 * 1024.0),
            ddb_flush_str
        );
        wm_hot_ing_by_cols.push(wm_h_ing);
        wm_hot_tot_by_cols.push(wm_h_tot);
        wm_sprd_ing_by_cols.push(wm_s_ing);
        wm_sprd_tot_by_cols.push(wm_s_tot);
        nv_hot_ing_by_cols.push(nv_h_ing);
        nv_sprd_ing_by_cols.push(nv_s_ing);
    }

    let r_wm_hot_ing = wm_hot_ing_by_cols.last().unwrap() / wm_hot_ing_by_cols.first().unwrap();
    let r_wm_hot_tot = wm_hot_tot_by_cols.last().unwrap() / wm_hot_tot_by_cols.first().unwrap();
    let r_wm_sprd_ing = wm_sprd_ing_by_cols.last().unwrap() / wm_sprd_ing_by_cols.first().unwrap();
    let r_wm_sprd_tot = wm_sprd_tot_by_cols.last().unwrap() / wm_sprd_tot_by_cols.first().unwrap();
    let r_nv_hot_ing = nv_hot_ing_by_cols.last().unwrap() / nv_hot_ing_by_cols.first().unwrap();
    let r_nv_sprd_ing = nv_sprd_ing_by_cols.last().unwrap() / nv_sprd_ing_by_cols.first().unwrap();
    let sprd_speedup_10k = nv_sprd_ing_by_cols.last().unwrap() / wm_sprd_ing_by_cols.last().unwrap();

    println!(
        "Scaling ratios (10,000 cols / 10 cols, D1): \
         wm-hot ingest={r_wm_hot_ing:.2}x (<5x) | wm-hot total*={r_wm_hot_tot:.2}x (>10x) | \
         wm-sprd ingest={r_wm_sprd_ing:.2}x | wm-sprd total*={r_wm_sprd_tot:.2}x (>10x) | \
         naive-hot ingest={r_nv_hot_ing:.2}x (>20x) | naive-sprd ingest={r_nv_sprd_ing:.2}x | \
         like-for-like spread ingest speedup at 10k cols = {sprd_speedup_10k:.1}x"
    );
    println!(
        "(*tot = per-rep median of (5,000-row ingest + finish_batch) / 5,001 batch rows; seed row push excluded from ingest.)"
    );

    // D1: Assert BOTH the favourable hot-ingest bound AND the O(columns*rows) total growth!
    assert!(
        r_wm_hot_ing < 5.0,
        "watermark-hot ingest scaled {r_wm_hot_ing:.2}x (expected < 5.0x)"
    );
    assert!(
        r_wm_hot_tot > 10.0,
        "watermark-hot total (ingest+finalize) only scaled {r_wm_hot_tot:.2}x (expected > 10.0x due to O(cols*rows) finalize)"
    );
    assert!(
        r_wm_sprd_tot > 10.0,
        "watermark-spread total (ingest+finalize) only scaled {r_wm_sprd_tot:.2}x (expected > 10.0x)"
    );
    assert!(
        r_nv_hot_ing > 20.0,
        "naive-hot ingest only scaled {r_nv_hot_ing:.2}x (expected > 20.0x)"
    );
}

/// Manager Check #3: Multi-flush schema evolution against on-disk DuckDB.
#[test]
fn test_multi_flush_schema_evolution() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("multi_flush.duckdb");
    let mut sink = DuckDbSink::open(&db_path).unwrap();
    let mut compactor = TableCompactor::new("events_evolve", 1_000);

    // Flush 1 (ids 0..1000): {id: i64, metric: i64, tag: i64, only_in_flush1: str}
    for i in 0..1_000i64 {
        let row = encode_row_pairs(&[
            ("id", WireValue::Int(i)),
            ("metric", WireValue::Int(i * 2)),
            ("tag", WireValue::Int(1000 + i)),
            ("only_in_flush1", WireValue::Str("f1_present")),
        ])
        .unwrap();
        compactor.push_row_bytes(&row).unwrap();
    }
    assert!(compactor.should_flush());
    let b1 = compactor.finish_batch().unwrap().unwrap();
    let r1 = sink.flush_batch("events_evolve", &b1).unwrap();
    assert!(r1.created_table);
    assert_eq!(r1.rows_inserted, 1_000);

    // Flush 2 (ids 1000..2000): (a) new column `new_col_f2`, (b) omits `only_in_flush1`
    for i in 1_000..2_000i64 {
        let label = format!("f2_{i}");
        let row = encode_row_pairs(&[
            ("id", WireValue::Int(i)),
            ("metric", WireValue::Int(i * 2)),
            ("tag", WireValue::Int(1000 + i)),
            ("new_col_f2", WireValue::Str(&label)),
        ])
        .unwrap();
        compactor.push_row_bytes(&row).unwrap();
    }
    assert!(compactor.should_flush());
    let b2 = compactor.finish_batch().unwrap().unwrap();
    let r2 = sink.flush_batch("events_evolve", &b2).unwrap();
    assert!(!r2.created_table);
    assert_eq!(
        r2.added_columns,
        vec![("new_col_f2".to_owned(), "VARCHAR".to_owned())]
    );
    assert!(r2.altered_columns.is_empty());

    // Flush 3 (ids 2000..3000): (c) cross-flush type conflicts: metric->DOUBLE, tag->VARCHAR
    for i in 2_000..3_000i64 {
        let tag_s = format!("str_tag_{i}");
        let f2_s = format!("f3_{i}");
        let row = encode_row_pairs(&[
            ("id", WireValue::Int(i)),
            ("metric", WireValue::Float(i as f64 + 0.25)),
            ("tag", WireValue::Str(&tag_s)),
            ("new_col_f2", WireValue::Str(&f2_s)),
        ])
        .unwrap();
        compactor.push_row_bytes(&row).unwrap();
    }
    assert!(compactor.should_flush());
    let b3 = compactor.finish_batch().unwrap().unwrap();
    let r3 = sink.flush_batch("events_evolve", &b3).unwrap();
    assert_eq!(
        r3.altered_columns,
        vec![
            ("metric".to_owned(), "BIGINT".to_owned(), "DOUBLE".to_owned()),
            ("tag".to_owned(), "BIGINT".to_owned(), "VARCHAR".to_owned()),
        ]
    );
    assert!(r3.lossy_widened_rows.is_empty());

    // Flush 4 (ids 3000..3500): narrower types arrive AFTER widening, `only_in_flush1` returns
    for i in 3_000..3_500i64 {
        let row = encode_row_pairs(&[
            ("id", WireValue::Int(i)),
            ("metric", WireValue::Int(i * 2)),
            ("tag", WireValue::Int(1000 + i)),
            ("only_in_flush1", WireValue::Str("f4_returned")),
        ])
        .unwrap();
        compactor.push_row_bytes(&row).unwrap();
    }
    let b4 = compactor.finish_batch().unwrap().unwrap();
    let r4 = sink.flush_batch("events_evolve", &b4).unwrap();
    assert!(r4.added_columns.is_empty());
    assert!(r4.altered_columns.is_empty());
    assert_eq!(r4.rows_inserted, 500);

    let mut type_map = HashMap::new();
    {
        let mut stmt = sink
            .conn()
            .prepare(
                "SELECT column_name, data_type FROM information_schema.columns \
                 WHERE table_name = 'events_evolve'",
            )
            .unwrap();
        let mut rows = stmt.query([]).unwrap();
        while let Some(r) = rows.next().unwrap() {
            type_map.insert(
                r.get::<_, String>(0).unwrap(),
                r.get::<_, String>(1).unwrap(),
            );
        }
    }
    assert_eq!(type_map.get("id").map(String::as_str), Some("BIGINT"));
    assert_eq!(type_map.get("metric").map(String::as_str), Some("DOUBLE"));
    assert_eq!(type_map.get("tag").map(String::as_str), Some("VARCHAR"));
    assert_eq!(
        type_map.get("only_in_flush1").map(String::as_str),
        Some("VARCHAR")
    );
    assert_eq!(
        type_map.get("new_col_f2").map(String::as_str),
        Some("VARCHAR")
    );

    let (total_rows, cnt_f1, cnt_f2): (i64, i64, i64) = sink
        .conn()
        .query_row(
            "SELECT COUNT(*), COUNT(only_in_flush1), COUNT(new_col_f2) FROM events_evolve",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(total_rows, 3_500);
    assert_eq!(cnt_f1, 1_500);
    assert_eq!(cnt_f2, 2_000);

    let mut stmt = sink
        .conn()
        .prepare(
            "SELECT id, metric, tag, only_in_flush1, new_col_f2 \
             FROM events_evolve ORDER BY id",
        )
        .unwrap();
    let mut rows = stmt.query([]).unwrap();
    let mut expected_id = 0i64;
    while let Some(r) = rows.next().unwrap() {
        let id: i64 = r.get(0).unwrap();
        let metric: f64 = r.get(1).unwrap();
        let tag: String = r.get(2).unwrap();
        let f1: Option<String> = r.get(3).unwrap();
        let f2: Option<String> = r.get(4).unwrap();
        assert_eq!(id, expected_id);

        if id < 1_000 {
            assert_eq!(metric, (id * 2) as f64);
            assert_eq!(tag, (1000 + id).to_string());
            assert_eq!(f1.as_deref(), Some("f1_present"));
            assert_eq!(f2, None);
        } else if id < 2_000 {
            assert_eq!(metric, (id * 2) as f64);
            assert_eq!(tag, (1000 + id).to_string());
            assert_eq!(f1, None);
            assert_eq!(f2.as_deref(), Some(format!("f2_{id}").as_str()));
        } else if id < 3_000 {
            assert_eq!(metric, id as f64 + 0.25);
            assert_eq!(tag, format!("str_tag_{id}"));
            assert_eq!(f1, None);
            assert_eq!(f2.as_deref(), Some(format!("f3_{id}").as_str()));
        } else {
            assert_eq!(metric, (id * 2) as f64);
            assert_eq!(tag, (1000 + id).to_string());
            assert_eq!(f1.as_deref(), Some("f4_returned"));
            assert_eq!(f2, None);
        }
        expected_id += 1;
    }
    assert_eq!(expected_id, 3_500);

    println!(
        "[multi-flush] 4 flushes (3,500 rows) verified on disk: \
         ADD COLUMN, omitted column -> NULL, cross-flush ALTER COLUMN, post-widening narrower inserts."
    );
}

/// Prompt Test #2 + Manager Check #5: Every single one of the 502 rows checked via SQL.
#[test]
fn test_type_conflict_promotion() {
    let mut compactor = TableCompactor::with_default_threshold("metrics");

    for i in 1..=500i64 {
        let row = encode_row_pairs(&[
            ("row_id", WireValue::Int(i)),
            ("metric", WireValue::Int(42)),
            ("another_col", WireValue::Int(i * 10)),
        ])
        .unwrap();
        compactor.push_row_bytes(&row).unwrap();
    }

    let row501 = encode_row_pairs(&[
        ("row_id", WireValue::Int(501)),
        ("metric", WireValue::Float(42.75)),
        ("another_col", WireValue::Int(5010)),
    ])
    .unwrap();
    compactor.push_row_bytes(&row501).unwrap();

    let row502 = encode_row_pairs(&[
        ("row_id", WireValue::Int(502)),
        ("metric", WireValue::Int(43)),
        ("another_col", WireValue::Str("switched_to_string")),
    ])
    .unwrap();
    compactor.push_row_bytes(&row502).unwrap();

    assert_eq!(compactor.promotions().len(), 2);
    assert_eq!(compactor.promotions()[0].column, "metric");
    assert_eq!(compactor.promotions()[0].from, ColumnType::Int64);
    assert_eq!(compactor.promotions()[0].to, ColumnType::Float64);
    assert!(compactor.promotions()[0].lossless);
    assert_eq!(compactor.promotions()[1].column, "another_col");
    assert_eq!(compactor.promotions()[1].from, ColumnType::Int64);
    assert_eq!(compactor.promotions()[1].to, ColumnType::Utf8);
    assert!(compactor.promotions()[1].lossless);

    let batch = compactor.finish_batch().unwrap().unwrap();
    let dir = tempdir().unwrap();
    let mut sink = DuckDbSink::open(dir.path().join("promotion.duckdb")).unwrap();
    sink.flush_batch("metrics", &batch).unwrap();

    let count: i64 = sink
        .conn()
        .query_row("SELECT COUNT(*) FROM metrics", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 502);

    let metric_type: String = sink
        .conn()
        .query_row(
            "SELECT data_type FROM information_schema.columns \
             WHERE table_name = 'metrics' AND column_name = 'metric'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let another_type: String = sink
        .conn()
        .query_row(
            "SELECT data_type FROM information_schema.columns \
             WHERE table_name = 'metrics' AND column_name = 'another_col'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(metric_type, "DOUBLE");
    assert_eq!(another_type, "VARCHAR");

    let mut stmt = sink
        .conn()
        .prepare("SELECT row_id, metric, another_col FROM metrics ORDER BY row_id")
        .unwrap();
    let mut rows = stmt.query([]).unwrap();
    let mut expected_id = 1i64;
    while let Some(r) = rows.next().unwrap() {
        let row_id: i64 = r.get(0).unwrap();
        let metric: f64 = r.get(1).unwrap();
        let another: String = r.get(2).unwrap();
        assert_eq!(row_id, expected_id);
        match row_id {
            1..=500 => {
                assert_eq!(metric, 42.0);
                assert_eq!(another, (row_id * 10).to_string());
            }
            501 => {
                assert_eq!(metric, 42.75);
                assert_eq!(another, "5010");
            }
            502 => {
                assert_eq!(metric, 43.0);
                assert_eq!(another, "switched_to_string");
            }
            _ => panic!("unexpected row_id {row_id}"),
        }
        expected_id += 1;
    }
    assert_eq!(expected_id, 503);

    println!(
        "[type-promotion] verified all 502 rows in DuckDB: metric=DOUBLE, another_col=VARCHAR"
    );
}

/// Companion to Manager Check #5 + D7 + E15 + F3:
/// Uses explicit literals (not derived from MAX_EXACT_F64_INT) to prove that
/// 9007199254740993 (2^53+1) rounds to 9007199254740992, 9007199254740995 (2^53+3)
/// rounds to 9007199254740996, and exact 9007199254740994 (2^53+2) is NOT counted lossy.
#[test]
fn test_int64_above_2_pow_53_widening_precision_loss() {
    let mut compactor = TableCompactor::with_default_threshold("big_ints");

    compactor
        .push_row_bytes(
            &encode_row_pairs(&[
                ("id", WireValue::Int(0)),
                ("val", WireValue::Int(9_007_199_254_740_993)), // 2^53 + 1 -> rounds to 9007199254740992
            ])
            .unwrap(),
        )
        .unwrap();
    compactor
        .push_row_bytes(
            &encode_row_pairs(&[
                ("id", WireValue::Int(1)),
                ("val", WireValue::Int(9_007_199_254_740_994)), // 2^53 + 2 -> exact in f64!
            ])
            .unwrap(),
        )
        .unwrap();
    compactor
        .push_row_bytes(
            &encode_row_pairs(&[("id", WireValue::Int(2)), ("val", WireValue::Float(1.5))])
                .unwrap(),
        )
        .unwrap();
    compactor
        .push_row_bytes(
            &encode_row_pairs(&[
                ("id", WireValue::Int(3)),
                ("val", WireValue::Int(9_007_199_254_740_995)), // 2^53 + 3 -> rounds to 9007199254740996
            ])
            .unwrap(),
        )
        .unwrap();

    // Aggregated into 1 bounded promotion record (D7) with occurrences == 2 (rows 0 and 3 only;
    // row 1's 9007199254740994 is exact in f64 and NOT counted lossy, E15).
    assert_eq!(compactor.promotions().len(), 1);
    assert!(!compactor.promotions()[0].lossless);
    assert_eq!(compactor.promotions()[0].occurrences, 2);

    let batch = compactor.finish_batch().unwrap().unwrap();
    let mut sink = DuckDbSink::open_in_memory().unwrap();
    sink.flush_batch("big_ints", &batch).unwrap();

    let v0: f64 = sink
        .conn()
        .query_row("SELECT val FROM big_ints WHERE id = 0", [], |r| r.get(0))
        .unwrap();
    let v1: f64 = sink
        .conn()
        .query_row("SELECT val FROM big_ints WHERE id = 1", [], |r| r.get(0))
        .unwrap();
    let v3: f64 = sink
        .conn()
        .query_row("SELECT val FROM big_ints WHERE id = 3", [], |r| r.get(0))
        .unwrap();
    assert_eq!(v0 as i64, 9_007_199_254_740_992);
    assert_eq!(v1 as i64, 9_007_199_254_740_994);
    assert_eq!(v3 as i64, 9_007_199_254_740_996);

    println!(
        "[i64>2^53] 9007199254740993 -> {:.0} (lossy), 9007199254740994 -> {:.0} (exact), \
         9007199254740995 -> {:.0} (lossy); occurrences=2",
        v0, v1, v3
    );
}

/// Round-1 A1: Atomic row rejection — no field from a rejected row ever leaks into the next row.
#[test]
fn test_a1_atomic_row_rejection_no_leak() {
    let mut c = TableCompactor::new("t", usize::MAX);
    let r0 = encode_row_pairs(&[("id", WireValue::Int(0)), ("a", WireValue::Int(10))]).unwrap();
    c.push_row_bytes(&r0).unwrap();

    // Duplicate key mid-row (probe 1 case 1)
    let bad_dup = encode_row_pairs(&[
        ("a", WireValue::Int(666)),
        ("a", WireValue::Int(667)),
        ("id", WireValue::Int(1)),
    ])
    .unwrap();
    assert!(matches!(
        c.push_row_bytes(&bad_dup),
        Err(CompactorError::DuplicateKeyInRow { .. })
    ));
    assert_eq!(c.row_count(), 1);

    // Case-colliding duplicate key mid-row
    let bad_case_dup = encode_row_pairs(&[
        ("a", WireValue::Int(888)),
        ("A", WireValue::Int(889)),
        ("id", WireValue::Int(2)),
    ])
    .unwrap();
    assert!(matches!(
        c.push_row_bytes(&bad_case_dup),
        Err(CompactorError::DuplicateKeyInRow { .. })
    ));
    assert_eq!(c.row_count(), 1);

    // Good row without `a`
    let good1 = encode_row_pairs(&[("id", WireValue::Int(3))]).unwrap();
    c.push_row_bytes(&good1).unwrap();

    // Truncated row mid-map (probe 1 case 2)
    let mut trunc =
        encode_row_pairs(&[("a", WireValue::Int(777)), ("id", WireValue::Int(4))]).unwrap();
    trunc.truncate(trunc.len() - 3);
    assert!(matches!(
        c.push_row_bytes(&trunc),
        Err(CompactorError::Decode(_))
    ));
    assert_eq!(c.row_count(), 2);

    // Row with valid first field and invalid-UTF-8 second key
    // fixmap(2), fixstr(1) "a", fixpos(99), fixstr(2) [0xff, 0xfe], fixpos(1)
    let bad_utf8_key: &[u8] = &[0x82, 0xa1, b'a', 99, 0xa2, 0xff, 0xfe, 0x01];
    assert!(matches!(
        c.push_row_bytes(bad_utf8_key),
        Err(CompactorError::Decode(_))
    ));
    assert_eq!(c.row_count(), 2);

    // Second good row without `a`
    let good2 = encode_row_pairs(&[("id", WireValue::Int(5))]).unwrap();
    c.push_row_bytes(&good2).unwrap();
    assert_eq!(c.row_count(), 3);

    let batch = c.finish_batch().unwrap().unwrap();
    let mut sink = DuckDbSink::open_in_memory().unwrap();
    sink.flush_batch("t", &batch).unwrap();

    let mut stmt = sink
        .conn()
        .prepare("SELECT id, a FROM t ORDER BY id")
        .unwrap();
    let got: Vec<(i64, Option<i64>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(got, vec![(0, Some(10)), (3, None), (5, None)]);
    println!("[A1] atomic row rejection verified: 4 malformed rows leaked 0 values -> {got:?}");
}

/// Round-1 A2: An all-nil column in a batch never demotes an existing BIGINT column,
/// and a brand-new all-nil column is deferred until a typed value arrives.
#[test]
fn test_a2_all_null_column_preserves_type() {
    let mut sink = DuckDbSink::open_in_memory().unwrap();
    let mut c = TableCompactor::new("t", usize::MAX);

    // Flush 1: `n` is BIGINT, `mystery` is all-nil (brand new -> deferred).
    for i in 0..3 {
        c.push_row_bytes(
            &encode_row_pairs(&[
                ("id", WireValue::Int(i)),
                ("n", WireValue::Int(i * 100)),
                ("mystery", WireValue::Null),
            ])
            .unwrap(),
        )
        .unwrap();
    }
    let b1 = c.finish_batch().unwrap().unwrap();
    let r1 = sink.flush_batch("t", &b1).unwrap();
    assert!(r1.created_table);
    assert_eq!(r1.skipped_null_columns, vec!["mystery"]);

    // Verify `mystery` was NOT prematurely created as VARCHAR.
    let mystery_exists: i64 = sink
        .conn()
        .query_row(
            "SELECT COUNT(*) FROM information_schema.columns \
             WHERE table_name = 't' AND column_name = 'mystery'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(mystery_exists, 0);

    // Flush 2: `n` is explicit nil in EVERY row -> must NOT demote `n` from BIGINT!
    for i in 3..5 {
        c.push_row_bytes(
            &encode_row_pairs(&[("id", WireValue::Int(i)), ("n", WireValue::Null)]).unwrap(),
        )
        .unwrap();
    }
    let b2 = c.finish_batch().unwrap().unwrap();
    let r2 = sink.flush_batch("t", &b2).unwrap();
    assert!(r2.altered_columns.is_empty());
    assert_eq!(r2.skipped_null_columns, vec!["n"]);

    // Flush 3: `mystery` finally arrives with BIGINT values -> created as BIGINT!
    c.push_row_bytes(
        &encode_row_pairs(&[
            ("id", WireValue::Int(5)),
            ("n", WireValue::Int(500)),
            ("mystery", WireValue::Int(42)),
        ])
        .unwrap(),
    )
    .unwrap();
    let b3 = c.finish_batch().unwrap().unwrap();
    let r3 = sink.flush_batch("t", &b3).unwrap();
    assert_eq!(
        r3.added_columns,
        vec![("mystery".to_owned(), "BIGINT".to_owned())]
    );

    // Flush 4: batch where EVERY column is nil -> inserts NULL row without altering any type!
    c.push_row_bytes(&encode_row_pairs(&[("n", WireValue::Null)]).unwrap())
        .unwrap();
    let b4 = c.finish_batch().unwrap().unwrap();
    let r4 = sink.flush_batch("t", &b4).unwrap();
    assert!(r4.altered_columns.is_empty());
    assert_eq!(r4.rows_inserted, 1);

    let n_type: String = sink
        .conn()
        .query_row(
            "SELECT data_type FROM information_schema.columns \
             WHERE table_name = 't' AND column_name = 'n'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let m_type: String = sink
        .conn()
        .query_row(
            "SELECT data_type FROM information_schema.columns \
             WHERE table_name = 't' AND column_name = 'mystery'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n_type, "BIGINT");
    assert_eq!(m_type, "BIGINT");

    let mut stmt = sink
        .conn()
        .prepare("SELECT id, n, mystery FROM t ORDER BY id NULLS LAST")
        .unwrap();
    let got: Vec<(Option<i64>, Option<i64>, Option<i64>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        got,
        vec![
            (Some(0), Some(0), None),
            (Some(1), Some(100), None),
            (Some(2), Some(200), None),
            (Some(3), None, None),
            (Some(4), None, None),
            (Some(5), Some(500), Some(42)),
            (None, None, None),
        ]
    );
    println!("[A2] all-null columns preserved BIGINT and deferred new column creation until typed: {got:?}");
}

/// Round-1 A3 (updated per Round-2 E5 & D2):
/// Verifies identical VARCHAR text for tested DOUBLE, BLOB, and BOOLEAN values whether
/// promoted inside one batch or across flushes via DuckDB `ALTER COLUMN SET DATA TYPE VARCHAR`.
/// Note: cross-flush TIMESTAMP behavior is pinned separately in `test_d3_timestamp_in_batch_vs_cross_flush`,
/// and broader float/BC-timestamp divergences are pinned in `test_d2_varchar_formatter_parity_fuzz`
/// and `test_e6_chained_promotion_boundary_dependence_pinned`.
#[test]
fn test_a3_varchar_representation_parity() {
    let mut sink = DuckDbSink::open_in_memory().unwrap();

    let row0 = encode_row_pairs(&[
        ("id", WireValue::Int(0)),
        ("f", WireValue::Float(42.0)),
        ("b", WireValue::Bytes(&[0xde, 0xad])),
        ("b_txt", WireValue::Bytes(b"hi\\x")),
        ("o", WireValue::Bool(true)),
        ("g", WireValue::Float(1e21)),
    ])
    .unwrap();
    let row1 = encode_row_pairs(&[
        ("id", WireValue::Int(1)),
        ("f", WireValue::Str("s")),
        ("b", WireValue::Str("s")),
        ("b_txt", WireValue::Str("s")),
        ("o", WireValue::Str("s")),
        ("g", WireValue::Str("s")),
    ])
    .unwrap();

    // Path 1: in-batch promotion
    let mut c_inb = TableCompactor::new("inb", usize::MAX);
    c_inb.push_row_bytes(&row0).unwrap();
    c_inb.push_row_bytes(&row1).unwrap();
    let b_inb = c_inb.finish_batch().unwrap().unwrap();
    sink.flush_batch("inb", &b_inb).unwrap();

    // Path 2: cross-flush promotion
    let mut c_xfl = TableCompactor::new("xfl", usize::MAX);
    c_xfl.push_row_bytes(&row0).unwrap();
    let bx1 = c_xfl.finish_batch().unwrap().unwrap();
    sink.flush_batch("xfl", &bx1).unwrap();
    c_xfl.push_row_bytes(&row1).unwrap();
    let bx2 = c_xfl.finish_batch().unwrap().unwrap();
    sink.flush_batch("xfl", &bx2).unwrap();

    let inb_row0: (String, String, String, String, String) = sink
        .conn()
        .query_row("SELECT f, b, b_txt, o, g FROM inb WHERE id = 0", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .unwrap();
    let xfl_row0: (String, String, String, String, String) = sink
        .conn()
        .query_row("SELECT f, b, b_txt, o, g FROM xfl WHERE id = 0", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .unwrap();

    assert_eq!(inb_row0, xfl_row0);
    assert_eq!(inb_row0.0, "42.0");
    assert_eq!(inb_row0.1, "\\xDE\\xAD");
    assert_eq!(inb_row0.2, "hi\\x5Cx");
    assert_eq!(inb_row0.3, "true");
    assert_eq!(inb_row0.4, "1e+21");

    println!("[A3] in-batch vs cross-flush VARCHAR parity verified for tested DOUBLE/BLOB/BOOLEAN: {inb_row0:?}");
}

/// Round-1 A4: Case-colliding keys (`id` and `ID`) fold to ASCII lowercase everywhere
/// (in-batch merge, cross-flush merge with empty `added_columns`, same-row atomic rejection).
#[test]
fn test_a4_case_colliding_keys_fold_and_merge() {
    let mut sink = DuckDbSink::open_in_memory().unwrap();

    // Case 1: `id` and `ID` in one batch merge into a single `id` column.
    let mut c1 = TableCompactor::new("cc1", usize::MAX);
    c1.push_row_bytes(&encode_row_pairs(&[("id", WireValue::Int(0))]).unwrap())
        .unwrap();
    c1.push_row_bytes(&encode_row_pairs(&[("ID", WireValue::Int(1))]).unwrap())
        .unwrap();
    // Same-row `{id, ID}` is rejected atomically.
    assert!(matches!(
        c1.push_row_bytes(
            &encode_row_pairs(&[("id", WireValue::Int(9)), ("ID", WireValue::Int(10))]).unwrap()
        ),
        Err(CompactorError::DuplicateKeyInRow { .. })
    ));
    let b1 = c1.finish_batch().unwrap().unwrap();
    assert_eq!(b1.num_columns(), 1);
    assert_eq!(b1.num_rows(), 2);
    sink.flush_batch("cc1", &b1).unwrap();
    let got1: Vec<i64> = sink
        .conn()
        .prepare("SELECT id FROM cc1 ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(got1, vec![0, 1]);

    // Case 2: `id` in flush 1 and `ID` in flush 2 merge without a bogus `added_columns` entry.
    let mut c2 = TableCompactor::new("cc2", usize::MAX);
    c2.push_row_bytes(&encode_row_pairs(&[("id", WireValue::Int(0))]).unwrap())
        .unwrap();
    let bf1 = c2.finish_batch().unwrap().unwrap();
    let rf1 = sink.flush_batch("cc2", &bf1).unwrap();
    assert!(rf1.created_table);

    c2.push_row_bytes(&encode_row_pairs(&[("ID", WireValue::Int(1))]).unwrap())
        .unwrap();
    let bf2 = c2.finish_batch().unwrap().unwrap();
    let rf2 = sink.flush_batch("cc2", &bf2).unwrap();
    assert!(
        rf2.added_columns.is_empty(),
        "expected no bogus added_columns on case-folded key, got {:?}",
        rf2.added_columns
    );
    let got2: Vec<i64> = sink
        .conn()
        .prepare("SELECT id FROM cc2 ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(got2, vec![0, 1]);

    // Case 3 (F4): Pre-existing table with quoted uppercase `"ID" INTEGER` column;
    // flushing lowercase `id` exercises sink catalog case matching (`"id" AS "ID"`).
    sink.conn()
        .execute_batch("CREATE TABLE cc3 (\"ID\" INTEGER, val BIGINT); INSERT INTO cc3 VALUES (10, 100);")
        .unwrap();
    let mut c3 = TableCompactor::new("cc3", usize::MAX);
    c3.push_row_bytes(
        &encode_row_pairs(&[("id", WireValue::Int(20)), ("val", WireValue::Int(200))]).unwrap(),
    )
    .unwrap();
    let b3 = c3.finish_batch().unwrap().unwrap();
    let r3 = sink.flush_batch("cc3", &b3).unwrap();
    assert!(r3.added_columns.is_empty());
    assert!(r3.altered_columns.is_empty());
    let got3: Vec<(i32, i64)> = sink
        .conn()
        .prepare("SELECT \"ID\", val FROM cc3 ORDER BY \"ID\"")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(got3, vec![(10, 100), (20, 200)]);

    // Case 4 (F4): Row with > 16 fields (20 fields) whose last key collides by case with field 0,
    // exercising the HashSet branch of `validate_row_keys`.
    let mut wide_names: Vec<String> = (0..19).map(|i| format!("field_{i}")).collect();
    wide_names.push("FIELD_0".to_owned());
    let wide_pairs: Vec<(&str, WireValue<'_>)> = wide_names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), WireValue::Int(i as i64)))
        .collect();
    let wide_dup_row = encode_row_pairs(&wide_pairs).unwrap();
    let mut c4 = TableCompactor::new("cc4", usize::MAX);
    assert!(matches!(
        c4.push_row_bytes(&wide_dup_row),
        Err(CompactorError::DuplicateKeyInRow { ref column, row_index: 0 }) if column == "field_0"
    ));
    assert_eq!(c4.row_count(), 0);
    assert_eq!(c4.column_count(), 0);

    println!("[A4] case-folding policy verified across in-batch, cross-flush, pre-existing quoted \"ID\", and >16-field HashSet rejection");
}

/// Round-1 A5: MessagePack ext timestamp (ext -1 in 32/64/96-bit formats) decodes to Arrow
/// `Timestamp(Microsecond, None)` -> DuckDB `TIMESTAMP`, and unknown ext payloads borrow zero-copy.
#[test]
fn test_a5_msgpack_ext_timestamp_and_unknown_ext() {
    // Exact bytes from manager probe 5: fixmap(1) "t" => fixext4 type -1 (timestamp32 = 0x65000000 = 1694498816s)
    let ts32_buf: &[u8] = &[0x81, 0xa1, b't', 0xd6, 0xff, 0x65, 0x00, 0x00, 0x00];
    let r_serde = BorrowedRow::from_slice(ts32_buf).unwrap();
    let r_rmp = scan_row_rmp(ts32_buf).unwrap();
    assert_eq!(r_serde, r_rmp);
    assert_eq!(
        r_serde.fields,
        vec![("t", BorrowedValue::TimestampMicros(0x6500_0000_i64 * 1_000_000))]
    );

    // Timestamp 64: sec = 1_700_000_000, nsec = 123_456_000 (123_456 us)
    let ts64_val: u64 = (123_456_000u64 << 34) | 1_700_000_000u64;
    let mut ts64_buf = vec![0x81, 0xa1, b't', 0xd7, 0xff];
    ts64_buf.extend_from_slice(&ts64_val.to_be_bytes());

    // Timestamp 96: sec = -86_400 (1969-12-31 00:00:00), nsec = 500_000_000 (500_000 us)
    let mut ts96_buf = vec![0x81, 0xa1, b't', 0xc7, 12, 0xff];
    ts96_buf.extend_from_slice(&500_000_000u32.to_be_bytes());
    ts96_buf.extend_from_slice(&(-86_400i64).to_be_bytes());

    // Unknown ext tag 42 with 4-byte payload [0xca, 0xfe, 0xba, 0xbe] -> zero-copy borrow!
    let ext_unknown_buf: &[u8] = &[0x81, 0xa1, b'x', 0xd6, 42, 0xca, 0xfe, 0xba, 0xbe];
    let ext_row = BorrowedRow::from_slice(ext_unknown_buf).unwrap();
    match &ext_row.fields[0] {
        ("x", BorrowedValue::Ext { tag: 42, data }) => {
            assert_eq!(*data, &[0xca, 0xfe, 0xba, 0xbe]);
            assert_slice_within(ext_unknown_buf, data.as_ptr(), data.len(), "ext payload");
        }
        other => panic!("expected zero-copy Ext(42), got {other:?}"),
    }

    let mut c = TableCompactor::new("ts_tbl", usize::MAX);
    c.push_row_bytes(ts32_buf).unwrap();
    c.push_row_bytes(&ts64_buf).unwrap();
    c.push_row_bytes(&ts96_buf).unwrap();
    c.push_row_bytes(ext_unknown_buf).unwrap();
    let batch = c.finish_batch().unwrap().unwrap();

    let mut sink = DuckDbSink::open_in_memory().unwrap();
    sink.flush_batch("ts_tbl", &batch).unwrap();

    let t_type: String = sink
        .conn()
        .query_row(
            "SELECT data_type FROM information_schema.columns \
             WHERE table_name = 'ts_tbl' AND column_name = 't'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(t_type, "TIMESTAMP");

    let got: Vec<(Option<String>, Option<String>)> = sink
        .conn()
        .prepare("SELECT t::VARCHAR, x FROM ts_tbl")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        got,
        vec![
            (Some("2023-09-12 06:06:56".to_owned()), None),
            (Some("2023-11-14 22:13:20.123456".to_owned()), None),
            (Some("1969-12-31 00:00:00.5".to_owned()), None),
            (None, Some("ext(42,\\xCA\\xFE\\xBA\\xBE)".to_owned())),
        ]
    );
    println!("[A5] MessagePack ext -1 (ts32/ts64/ts96) -> DuckDB TIMESTAMP & unknown ext zero-copy OK: {got:?}");
}

/// Round-1 A6: User-provided table columns (`INTEGER`, `TIMESTAMP`, `SMALLINT`) are NEVER
/// rewritten to `VARCHAR`. Valid casts insert cleanly; invalid casts (overflow into `SMALLINT`,
/// non-timestamp text into `TIMESTAMP`) return an error and roll back the batch atomically.
#[test]
fn test_a6_user_provided_table_preserved_and_cast_errors() {
    let mut sink = DuckDbSink::open_in_memory().unwrap();
    sink.conn()
        .execute_batch(
            "CREATE TABLE u (id INTEGER, seen_at TIMESTAMP, small SMALLINT); \
             INSERT INTO u VALUES (1, TIMESTAMP '2026-01-01 00:00:00', 7);",
        )
        .unwrap();

    // Batch 1: valid values matching/castable into user table (including ISO string -> TIMESTAMP and ext -1 -> TIMESTAMP).
    let mut c = TableCompactor::new("u", usize::MAX);
    c.push_row_bytes(
        &encode_row_pairs(&[
            ("id", WireValue::Int(2)),
            ("seen_at", WireValue::Str("2026-01-02 03:04:05")),
            ("small", WireValue::Int(8)),
        ])
        .unwrap(),
    )
    .unwrap();
    let b1 = c.finish_batch().unwrap().unwrap();
    let r1 = sink.flush_batch("u", &b1).unwrap();
    assert!(r1.altered_columns.is_empty());

    // Batch 2: raw MessagePack ext -1 timestamp directly into user TIMESTAMP column!
    let mut row_ext = Vec::new();
    rmp::encode::write_map_len(&mut row_ext, 3).unwrap();
    rmp::encode::write_str(&mut row_ext, "id").unwrap();
    rmp::encode::write_sint(&mut row_ext, 3).unwrap();
    rmp::encode::write_str(&mut row_ext, "seen_at").unwrap();
    row_ext.extend_from_slice(&[0xd6, 0xff, 0x65, 0x00, 0x00, 0x00]);
    rmp::encode::write_str(&mut row_ext, "small").unwrap();
    rmp::encode::write_sint(&mut row_ext, 9).unwrap();
    c.push_row_bytes(&row_ext).unwrap();
    let b2 = c.finish_batch().unwrap().unwrap();
    let r2 = sink.flush_batch("u", &b2).unwrap();
    assert!(r2.altered_columns.is_empty());

    // Batch 3: 1 valid row + 1 SMALLINT overflow row (40_000 > 32_767) -> fails & rolls back whole batch!
    c.push_row_bytes(
        &encode_row_pairs(&[
            ("id", WireValue::Int(4)),
            ("seen_at", WireValue::Str("2026-01-03 00:00:00")),
            ("small", WireValue::Int(10)),
        ])
        .unwrap(),
    )
    .unwrap();
    c.push_row_bytes(
        &encode_row_pairs(&[
            ("id", WireValue::Int(5)),
            ("seen_at", WireValue::Str("2026-01-04 00:00:00")),
            ("small", WireValue::Int(40_000)),
        ])
        .unwrap(),
    )
    .unwrap();
    let b3 = c.finish_batch().unwrap().unwrap();
    let err_overflow = sink.flush_batch("u", &b3).unwrap_err();
    println!("[A6] SMALLINT overflow error (expected): {err_overflow}");

    // Batch 4: bad text into TIMESTAMP -> fails & rolls back whole batch!
    c.push_row_bytes(
        &encode_row_pairs(&[
            ("id", WireValue::Int(6)),
            ("seen_at", WireValue::Str("not-a-timestamp")),
            ("small", WireValue::Int(11)),
        ])
        .unwrap(),
    )
    .unwrap();
    let b4 = c.finish_batch().unwrap().unwrap();
    let err_ts = sink.flush_batch("u", &b4).unwrap_err();
    println!("[A6] invalid TIMESTAMP cast error (expected): {err_ts}");

    // User column types MUST remain untouched!
    let col_types: Vec<(String, String)> = sink
        .conn()
        .prepare(
            "SELECT column_name, data_type FROM information_schema.columns \
             WHERE table_name = 'u' ORDER BY ordinal_position",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        col_types,
        vec![
            ("id".to_owned(), "INTEGER".to_owned()),
            ("seen_at".to_owned(), "TIMESTAMP".to_owned()),
            ("small".to_owned(), "SMALLINT".to_owned()),
        ]
    );

    // Only rows 1, 2, 3 exist (row 4 from the failed batch 3 was rolled back with row 5).
    let rows_got: Vec<(i32, String, i16)> = sink
        .conn()
        .prepare("SELECT id, seen_at::VARCHAR, small FROM u ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        rows_got,
        vec![
            (1, "2026-01-01 00:00:00".to_owned(), 7),
            (2, "2026-01-02 03:04:05".to_owned(), 8),
            (3, "2023-09-12 06:06:56".to_owned(), 9),
        ]
    );
    println!("[A6] user-provided table schema preserved and failed batches rolled back cleanly: {rows_got:?}");
}

/// Round-1 B1: Real channel-driven consumer loop flushes buffered rows via timeout
/// even when row_count < flush_threshold and the producer never disconnects.
#[test]
fn test_b1_timeout_flush_without_threshold() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("timeout_flush.duckdb");
    let (tx, rx) = bounded::<Bytes>(64);
    let (flush_tx, flush_rx) = bounded::<usize>(8);

    let db_path_consumer = db_path.clone();
    let consumer = thread::spawn(move || {
        let mut sink = DuckDbSink::open(&db_path_consumer).unwrap();
        let cfg = ConsumerConfig {
            flush_threshold: DEFAULT_FLUSH_THRESHOLD, // 50,000
            flush_timeout: Duration::from_millis(80),
        };
        let stats = run_single_table_consumer("timeout_events", &rx, &mut sink, cfg, |report| {
            let _ = flush_tx.send(report.rows_inserted);
        })
        .unwrap();
        (sink, stats)
    });

    // Send only 17 rows (far below 50,000) and KEEP `tx` alive!
    let sent_at = Instant::now();
    for i in 0..17i64 {
        let meta = FrameMetadata::new(1, i as u64, 1_700_000_000 + i);
        let frame = encode_frame_pairs(
            "timeout_events",
            &meta,
            &[("id", WireValue::Int(i)), ("v", WireValue::Int(i * 10))],
        )
        .unwrap();
        tx.send(frame).unwrap();
    }

    // Wait for the timeout flush notification WITHOUT dropping `tx`, bounded near the 80ms timeout (E11).
    let flushed_rows = flush_rx
        .recv_timeout(Duration::from_millis(500))
        .expect("expected timeout flush within 500ms while sender is still open");
    let flush_latency = sent_at.elapsed();
    assert_eq!(flushed_rows, 17);
    assert!(
        flush_latency < Duration::from_millis(500),
        "timeout flush latency {:?} exceeded 500ms bound for 80ms timeout",
        flush_latency
    );

    // Now close channel and inspect consumer stats & DuckDB contents.
    drop(tx);
    let (sink, stats) = consumer.join().unwrap();
    assert_eq!(stats.rows_ingested, 17);
    assert_eq!(stats.threshold_flushes, 0);
    assert_eq!(stats.timeout_flushes, 1);
    assert_eq!(stats.final_flushes, 0);

    let (cnt, sum_v): (i64, i64) = sink
        .conn()
        .query_row(
            "SELECT COUNT(*), SUM(v)::BIGINT FROM timeout_events",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(cnt, 17);
    assert_eq!(sum_v, (0..17i64).map(|i| i * 10).sum::<i64>());

    println!("[B1] timeout flush verified: 17 rows committed after 80ms timeout with sender still open ({stats:?})");
}

/// Round-1 B7: Multi-statement flush (`ALTER TABLE ADD COLUMN` + `INSERT`) runs in a single
/// DuckDB transaction, and the caller retains `&RecordBatch` ownership when `flush_batch` fails.
#[test]
fn test_b7_flush_failure_transaction_and_batch_retention() {
    let mut sink = DuckDbSink::open_in_memory().unwrap();
    sink.conn()
        .execute_batch("CREATE TABLE tx_tbl (id INTEGER, small SMALLINT); INSERT INTO tx_tbl VALUES (1, 5);")
        .unwrap();

    // Build a 2-row batch that BOTH adds a brand-new column `extra_col` AND triggers a
    // SMALLINT overflow on row 2.
    let mut c = TableCompactor::new("tx_tbl", usize::MAX);
    c.push_row_bytes(
        &encode_row_pairs(&[
            ("id", WireValue::Int(2)),
            ("small", WireValue::Int(6)),
            ("extra_col", WireValue::Str("hello")),
        ])
        .unwrap(),
    )
    .unwrap();
    c.push_row_bytes(
        &encode_row_pairs(&[
            ("id", WireValue::Int(3)),
            ("small", WireValue::Int(99_999)), // overflows SMALLINT!
            ("extra_col", WireValue::Str("boom")),
        ])
        .unwrap(),
    )
    .unwrap();
    let batch = c.finish_batch().unwrap().unwrap();
    assert_eq!(batch.num_rows(), 2);

    // Flush fails: caller STILL holds `batch` because `flush_batch` borrows `&RecordBatch`!
    let err = sink.flush_batch("tx_tbl", &batch).unwrap_err();
    assert_eq!(batch.num_rows(), 2, "caller retained batch after failed flush");
    assert_eq!(batch.num_columns(), 3);

    // Verify whether the preceding `ALTER TABLE ADD COLUMN extra_col` was rolled back too!
    let extra_col_exists: i64 = sink
        .conn()
        .query_row(
            "SELECT COUNT(*) FROM information_schema.columns \
             WHERE table_name = 'tx_tbl' AND column_name = 'extra_col'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let row_cnt: i64 = sink
        .conn()
        .query_row("SELECT COUNT(*) FROM tx_tbl", [], |r| r.get(0))
        .unwrap();
    assert_eq!(row_cnt, 1, "existing rows intact and failed batch rolled back");
    assert_eq!(
        extra_col_exists, 0,
        "ALTER TABLE ADD COLUMN rolled back atomically with failed INSERT"
    );

    // Prove the sink's internal schema cache wasn't poisoned: a subsequent valid batch
    // adding `extra_col` succeeds cleanly!
    c.push_row_bytes(
        &encode_row_pairs(&[
            ("id", WireValue::Int(4)),
            ("small", WireValue::Int(7)),
            ("extra_col", WireValue::Str("recovered")),
        ])
        .unwrap(),
    )
    .unwrap();
    let good_batch = c.finish_batch().unwrap().unwrap();
    let report = sink.flush_batch("tx_tbl", &good_batch).unwrap();
    assert_eq!(
        report.added_columns,
        vec![("extra_col".to_owned(), "VARCHAR".to_owned())]
    );
    let final_cnt: i64 = sink
        .conn()
        .query_row("SELECT COUNT(*) FROM tx_tbl", [], |r| r.get(0))
        .unwrap();
    assert_eq!(final_cnt, 2);

    println!(
        "[B7] transactional DDL+DML rollback & batch retention verified (err: {err}); \
         ALTER TABLE was rolled back, caller retained 2-row batch, subsequent flush succeeded."
    );
}

/// Round-1 B8: Cross-flush `BIGINT -> DOUBLE` detects stored rows > 2^53 in `FlushReport`,
/// AND measures the rewrite time of `ALTER COLUMN ... SET DATA TYPE` on a 1,000,000-row on-disk table.
#[test]
fn test_b8_cross_flush_bigint_to_double_and_alter_cost() {
    let _guard = TIMING_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempdir().unwrap();

    // Part 1: Cross-flush precision loss detection using explicit literals (F3, E15).
    {
        let mut sink = DuckDbSink::open(dir.path().join("cross_loss.duckdb")).unwrap();
        let mut c = TableCompactor::new("big", usize::MAX);
        c.push_row_bytes(
            &encode_row_pairs(&[
                ("id", WireValue::Int(0)),
                ("val", WireValue::Int(9_007_199_254_740_993)), // 2^53 + 1 -> lossy
            ])
            .unwrap(),
        )
        .unwrap();
        c.push_row_bytes(
            &encode_row_pairs(&[
                ("id", WireValue::Int(1)),
                ("val", WireValue::Int(9_007_199_254_740_994)), // 2^53 + 2 -> exact in f64
            ])
            .unwrap(),
        )
        .unwrap();
        let b1 = c.finish_batch().unwrap().unwrap();
        sink.flush_batch("big", &b1).unwrap();

        c.push_row_bytes(
            &encode_row_pairs(&[("id", WireValue::Int(2)), ("val", WireValue::Float(1.5))])
                .unwrap(),
        )
        .unwrap();
        let b2 = c.finish_batch().unwrap().unwrap();
        let r2 = sink.flush_batch("big", &b2).unwrap();

        assert_eq!(
            r2.altered_columns,
            vec![("val".to_owned(), "BIGINT".to_owned(), "DOUBLE".to_owned())]
        );
        assert_eq!(
            r2.lossy_widened_rows,
            vec![("val".to_owned(), 1)],
            "expected cross-flush BIGINT->DOUBLE to flag only the 1 truly lossy row (9007199254740993)"
        );

        let v0: f64 = sink
            .conn()
            .query_row("SELECT val FROM big WHERE id = 0", [], |r| r.get(0))
            .unwrap();
        let v1: f64 = sink
            .conn()
            .query_row("SELECT val FROM big WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v0 as i64, 9_007_199_254_740_992);
        assert_eq!(v1 as i64, 9_007_199_254_740_994);
        println!(
            "[B8 part 1] cross-flush BIGINT->DOUBLE flagged lossy_widened_rows={:?}; \
             stored 9007199254740993 -> {:.0}, 9007199254740994 -> {:.0} (exact)",
            r2.lossy_widened_rows, v0, v1
        );
    }

    // Part 2: Measure `ALTER COLUMN ... SET DATA TYPE` rewrite cost on 1,000,000 on-disk rows.
    {
        let sink = DuckDbSink::open(dir.path().join("alter_1m.duckdb")).unwrap();
        sink.conn()
            .execute_batch(
                "CREATE TABLE t_dbl AS SELECT i::BIGINT AS id, (i * 3)::BIGINT AS metric FROM range(1000000) t(i); \
                 CREATE TABLE t_var AS SELECT i::BIGINT AS id, (i * 3)::BIGINT AS metric FROM range(1000000) t(i); \
                 CHECKPOINT;",
            )
            .unwrap();

        let t0 = Instant::now();
        sink.conn()
            .execute_batch(
                "ALTER TABLE t_dbl ALTER COLUMN metric SET DATA TYPE DOUBLE; CHECKPOINT;",
            )
            .unwrap();
        let alter_dbl_ms = t0.elapsed().as_secs_f64() * 1_000.0;

        let t1 = Instant::now();
        sink.conn()
            .execute_batch(
                "ALTER TABLE t_var ALTER COLUMN metric SET DATA TYPE VARCHAR; CHECKPOINT;",
            )
            .unwrap();
        let alter_var_ms = t1.elapsed().as_secs_f64() * 1_000.0;

        let (cnt_dbl, min_dbl, max_dbl): (i64, f64, f64) = sink
            .conn()
            .query_row(
                "SELECT COUNT(*), MIN(metric), MAX(metric) FROM t_dbl",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        let (cnt_var, first_var, last_var): (i64, String, String) = sink
            .conn()
            .query_row(
                "SELECT COUNT(*), \
                        (SELECT metric FROM t_var WHERE id = 0), \
                        (SELECT metric FROM t_var WHERE id = 999999) \
                 FROM t_var",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(cnt_dbl, 1_000_000);
        assert_eq!(min_dbl, 0.0);
        assert_eq!(max_dbl, 2_999_997.0);
        assert_eq!(cnt_var, 1_000_000);
        assert_eq!(first_var, "0");
        assert_eq!(last_var, "2999997");

        println!(
            "[B8 part 2 ({})] 1,000,000-row on-disk ALTER COLUMN + CHECKPOINT: \
             BIGINT->DOUBLE = {alter_dbl_ms:.1} ms | BIGINT->VARCHAR = {alter_var_ms:.1} ms",
            machine_info()
        );
    }
}

#[derive(Serialize)]
struct BenchEvent<'a> {
    event_id: i64,
    ts_us: i64,
    user_id: i64,
    event_type: &'a str,
    region: &'a str,
    path: String,
    status: i64,
    latency_ms: f64,
    ok: bool,
    bytes_out: i64,
}

/// Prompt Test #3 + Manager Checks #6, #7, A1, B2, B3, B6, D8, F5, F6:
/// - Honest wire size breakdown: row-only named map, key-names vs values split,
///   positional MessagePack array (`rmp_serde::to_vec`), and whole 16B-framed message.
/// - Clean compaction-only pass (single `Instant::now()` around 100k rows), both atomic and streaming.
/// - `RecordBatch::get_array_memory_size()` explicitly reported as sum of two 50k batches + peak single batch (MiB).
/// - 5 repeated on-disk DuckDB + CHECKPOINT runs for BOTH `ArrowVTab BY NAME` AND `Appender` (D8),
///   asserting generator-computed aggregates across ALL 10 columns on every run (F5).
#[test]
fn test_compactor_throughput() {
    let _guard = TIMING_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    const TOTAL_ROWS: usize = 100_000;
    const RUNS: usize = 5;
    let event_types = ["page_view", "click", "purchase", "search"];
    let regions = ["us-east-1", "eu-west-1", "ap-south-1"];
    let statuses = [200i64, 201, 404, 500];

    let mut frames: Vec<Bytes> = Vec::with_capacity(TOTAL_ROWS);
    let mut row_sizes: Vec<usize> = Vec::with_capacity(TOTAL_ROWS);
    let mut frame_sizes: Vec<usize> = Vec::with_capacity(TOTAL_ROWS);
    let mut pos_sizes: Vec<usize> = Vec::with_capacity(TOTAL_ROWS);

    // Independently computed generator aggregates across ALL 10 columns (F5).
    let mut exp_sum_event_id: i64 = 0;
    let mut exp_sum_ts_us: i128 = 0;
    let mut exp_sum_user_id: i64 = 0;
    let mut exp_cnt_purchase: i64 = 0;
    let mut exp_cnt_us_east: i64 = 0;
    let mut exp_sum_status: i64 = 0;
    let mut exp_sum_latency: f64 = 0.0;
    let mut exp_cnt_ok: i64 = 0;
    let mut exp_sum_bytes_out: i64 = 0;
    let exp_distinct_paths: i64 = 10_000;

    let key_names = [
        "event_id",
        "ts_us",
        "user_id",
        "event_type",
        "region",
        "path",
        "status",
        "latency_ms",
        "ok",
        "bytes_out",
    ];
    let map_header_bytes = 1usize; // fixmap(10)
    let keys_encoded_bytes: usize = key_names.iter().map(|k| 1 + k.len()).sum();

    for i in 0..TOTAL_ROWS {
        let event_id = 1_000_000 + i as i64;
        let ts_us = 1_700_000_000_000_000 + (i as i64) * 100;
        let user_id = 10_000 + (i % 50_000) as i64;
        let event_type = event_types[i % event_types.len()];
        let region = regions[i % regions.len()];
        let status = statuses[i % statuses.len()];
        let latency_ms = 12.5 + (i % 250) as f64 * 0.25;
        let ok = status < 400;
        let bytes_out = 512 + (i % 4096) as i64;
        let ev = BenchEvent {
            event_id,
            ts_us,
            user_id,
            event_type,
            region,
            path: format!("/items/{}", i % 10_000),
            status,
            latency_ms,
            ok,
            bytes_out,
        };
        let meta = FrameMetadata::new(1, i as u64, ts_us);
        let (frame, row_len) = encode_frame_struct("bench_events", &meta, &ev).unwrap();
        let pos_len = rmp_serde::to_vec(&ev).unwrap().len();
        row_sizes.push(row_len);
        frame_sizes.push(frame.len());
        pos_sizes.push(pos_len);
        frames.push(frame);

        exp_sum_event_id += event_id;
        exp_sum_ts_us += i128::from(ts_us);
        exp_sum_user_id += user_id;
        if event_type == "purchase" {
            exp_cnt_purchase += 1;
        }
        if region == "us-east-1" {
            exp_cnt_us_east += 1;
        }
        exp_sum_status += status;
        exp_sum_latency += latency_ms;
        if ok {
            exp_cnt_ok += 1;
        }
        exp_sum_bytes_out += bytes_out;
    }

    let verify_all_10_columns = |sink: &DuckDbSink| {
        let (
            cnt,
            sum_id,
            sum_ts_str,
            sum_uid,
            cnt_purch,
            cnt_useast,
            dist_paths,
            sum_status,
            sum_lat,
            cnt_ok,
            sum_bytes,
        ): (i64, i64, String, i64, i64, i64, i64, i64, f64, i64, i64) = sink
            .conn()
            .query_row(
                "SELECT COUNT(*), \
                        SUM(event_id)::BIGINT, \
                        SUM(ts_us)::HUGEINT::VARCHAR, \
                        SUM(user_id)::BIGINT, \
                        COUNT(*) FILTER (WHERE event_type = 'purchase'), \
                        COUNT(*) FILTER (WHERE region = 'us-east-1'), \
                        COUNT(DISTINCT path), \
                        SUM(status)::BIGINT, \
                        SUM(latency_ms), \
                        COUNT(*) FILTER (WHERE ok), \
                        SUM(bytes_out)::BIGINT \
                 FROM bench_events",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                        r.get(10)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(cnt, TOTAL_ROWS as i64);
        assert_eq!(sum_id, exp_sum_event_id);
        assert_eq!(sum_ts_str, exp_sum_ts_us.to_string());
        assert_eq!(sum_uid, exp_sum_user_id);
        assert_eq!(cnt_purch, exp_cnt_purchase);
        assert_eq!(cnt_useast, exp_cnt_us_east);
        assert_eq!(dist_paths, exp_distinct_paths);
        assert_eq!(sum_status, exp_sum_status);
        assert!((sum_lat - exp_sum_latency).abs() < 1e-3);
        assert_eq!(cnt_ok, exp_cnt_ok);
        assert_eq!(sum_bytes, exp_sum_bytes_out);
    };

    let row_min = *row_sizes.iter().min().unwrap();
    let row_max = *row_sizes.iter().max().unwrap();
    let row_total: usize = row_sizes.iter().sum();
    let row_mean = row_total as f64 / TOTAL_ROWS as f64;
    let frame_min = *frame_sizes.iter().min().unwrap();
    let frame_max = *frame_sizes.iter().max().unwrap();
    let frame_total: usize = frame_sizes.iter().sum();
    let frame_mean = frame_total as f64 / TOTAL_ROWS as f64;
    let pos_min = *pos_sizes.iter().min().unwrap();
    let pos_max = *pos_sizes.iter().max().unwrap();
    let pos_mean = pos_sizes.iter().sum::<usize>() as f64 / TOTAL_ROWS as f64;
    let values_mean = row_mean - (map_header_bytes + keys_encoded_bytes) as f64;

    println!("\n=== Throughput & Wire-Size Benchmark ({}) ===", machine_info());
    println!(
        "10-field row schema: event_id(i64), ts_us(i64), user_id(i64), event_type(str), \
         region(str), path(str), status(i64), latency_ms(f64), ok(bool), bytes_out(i64)"
    );
    println!(
        "Wire size (row-only named msgpack map):  min={row_min} B, mean={row_mean:.2} B, max={row_max} B"
    );
    println!(
        "  row split (B6): map_hdr={map_header_bytes} B + key_names={keys_encoded_bytes} B \
         ({:.1}%) + values={values_mean:.2} B ({:.1}%)",
        (map_header_bytes + keys_encoded_bytes) as f64 * 100.0 / row_mean,
        values_mean * 100.0 / row_mean
    );
    println!(
        "Wire size (positional msgpack array):    min={pos_min} B, mean={pos_mean:.2} B, max={pos_max} B \
         (self-describing cost = +{:.2} B/row, {:.2}x)",
        row_mean - pos_mean,
        row_mean / pos_mean
    );
    println!(
        "Wire size (whole 16B-framed message):    min={frame_min} B, mean={frame_mean:.2} B, max={frame_max} B"
    );

    // Warm-up pass
    {
        let mut compactor = TableCompactor::with_default_threshold("bench_events");
        for f in frames.iter().take(5_000) {
            let parsed = BorrowedFrame::parse(f).unwrap();
            compactor.push_frame(&parsed).unwrap();
        }
        let _ = compactor.finish_batch().unwrap();
    }

    // B2 + A1: Clean compaction-only passes (ONE Instant::now() around the entire 100,000-row loop).
    let mut atomic_compact_rps = Vec::with_capacity(RUNS);
    let mut atomic_compact_ns = Vec::with_capacity(RUNS);
    let mut streaming_compact_rps = Vec::with_capacity(RUNS);
    let mut streaming_compact_ns = Vec::with_capacity(RUNS);
    let mut sum_two_batches_mem_bytes = 0usize;
    let mut peak_single_batch_mem_bytes = 0usize;

    for run in 1..=RUNS {
        let mut compactor = TableCompactor::with_default_threshold("bench_events");
        let mut batch_mem_sum = 0usize;
        let mut batch_mem_peak = 0usize;
        let t0 = Instant::now();
        for frame_buf in &frames {
            let parsed = BorrowedFrame::parse(frame_buf).unwrap();
            compactor.push_frame(&parsed).unwrap();
            if compactor.should_flush() {
                let batch = compactor.finish_batch().unwrap().unwrap();
                let m = batch.get_array_memory_size();
                batch_mem_sum += m;
                batch_mem_peak = batch_mem_peak.max(m);
            }
        }
        let elapsed = t0.elapsed();
        sum_two_batches_mem_bytes = batch_mem_sum;
        peak_single_batch_mem_bytes = batch_mem_peak;
        let rps = TOTAL_ROWS as f64 / elapsed.as_secs_f64();
        let nspr = elapsed.as_nanos() as f64 / TOTAL_ROWS as f64;
        atomic_compact_rps.push(rps);
        atomic_compact_ns.push(nspr);

        let mut s_comp = TableCompactor::with_default_threshold("bench_events");
        let ts0 = Instant::now();
        for frame_buf in &frames {
            let parsed = BorrowedFrame::parse(frame_buf).unwrap();
            s_comp
                .push_row_bytes_unchecked_streaming(parsed.row_bytes)
                .unwrap();
            if s_comp.should_flush() {
                let _ = s_comp.finish_batch().unwrap().unwrap();
            }
        }
        let s_elapsed = ts0.elapsed();
        let s_rps = TOTAL_ROWS as f64 / s_elapsed.as_secs_f64();
        let s_nspr = s_elapsed.as_nanos() as f64 / TOTAL_ROWS as f64;
        streaming_compact_rps.push(s_rps);
        streaming_compact_ns.push(s_nspr);

        println!(
            "  compaction-only run {run}/{RUNS}: atomic={:.1} ms ({rps:.0} rows/s, {nspr:.1} ns/row) | \
             unchecked-streaming={:.1} ms ({s_rps:.0} rows/s, {s_nspr:.1} ns/row)",
            elapsed.as_secs_f64() * 1_000.0,
            s_elapsed.as_secs_f64() * 1_000.0,
        );
    }

    let c_min = atomic_compact_rps.iter().copied().reduce(f64::min).unwrap();
    let c_med = median_f64(&atomic_compact_rps);
    let c_max = atomic_compact_rps.iter().copied().reduce(f64::max).unwrap();
    let a_ns_med = median_f64(&atomic_compact_ns);
    let s_ns_med = median_f64(&streaming_compact_ns);
    println!(
        "Compaction-only summary (5 runs, single timer, includes frame parse + decode + Arrow build + finish_batch):"
    );
    println!(
        "  atomic (default): min={c_min:.0}, median={c_med:.0}, max={c_max:.0} rows/s (median {a_ns_med:.1} ns/row)"
    );
    println!(
        "  unchecked-streaming (A1 baseline): median {:.0} rows/s ({s_ns_med:.1} ns/row) -> atomic overhead = {:+.1} ns/row ({:+.1}%)",
        median_f64(&streaming_compact_rps),
        a_ns_med - s_ns_med,
        (a_ns_med - s_ns_med) * 100.0 / s_ns_med
    );
    println!(
        "Memory vs wire for 100,000 rows (B2, F6): \
         sum of two 50k RecordBatches = {:.2} MiB ({sum_two_batches_mem_bytes} B), \
         peak single 50k batch = {:.2} MiB ({peak_single_batch_mem_bytes} B) | \
         wire row-only = {:.2} MiB ({row_total} B) | wire whole-frame = {:.2} MiB ({frame_total} B)",
        sum_two_batches_mem_bytes as f64 / (1024.0 * 1024.0),
        peak_single_batch_mem_bytes as f64 / (1024.0 * 1024.0),
        row_total as f64 / (1024.0 * 1024.0),
        frame_total as f64 / (1024.0 * 1024.0),
    );

    // 5 full end-to-end runs: ArrowVTab BY NAME + CHECKPOINT (F5 asserts all 10 columns).
    let mut e2e_rps = Vec::with_capacity(RUNS);
    for run in 1..=RUNS {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join(format!("bench_run_{run}.duckdb"));
        let mut sink = DuckDbSink::open(&db_path).unwrap();
        let mut compactor = TableCompactor::with_default_threshold("bench_events");

        let t0 = Instant::now();
        let mut flushes = 0usize;
        for frame_buf in &frames {
            let parsed = BorrowedFrame::parse(frame_buf).unwrap();
            compactor.push_frame(&parsed).unwrap();
            if compactor.should_flush() {
                let batch = compactor.finish_batch().unwrap().unwrap();
                sink.flush_batch("bench_events", &batch).unwrap();
                flushes += 1;
            }
        }
        if let Some(batch) = compactor.finish_batch().unwrap() {
            sink.flush_batch("bench_events", &batch).unwrap();
            flushes += 1;
        }
        sink.conn().execute_batch("CHECKPOINT").unwrap();
        let elapsed = t0.elapsed();

        assert_eq!(flushes, 2);
        verify_all_10_columns(&sink);

        let rps = TOTAL_ROWS as f64 / elapsed.as_secs_f64();
        e2e_rps.push(rps);
        println!(
            "  end-to-end run {run}/{RUNS} (ArrowVTab BY NAME + CHECKPOINT): {:.1} ms ({rps:.0} rows/s)",
            elapsed.as_secs_f64() * 1_000.0
        );
    }

    let t_min = e2e_rps.iter().copied().reduce(f64::min).unwrap();
    let t_med = median_f64(&e2e_rps);
    let t_max = e2e_rps.iter().copied().reduce(f64::max).unwrap();
    println!(
        "End-to-end summary (5 runs, ArrowVTab BY NAME + CHECKPOINT): \
         min={t_min:.0}, median={t_med:.0}, max={t_max:.0} rows/s"
    );

    // D8 + F5: 5 full end-to-end runs with fixed-schema Appender::append_record_batch + CHECKPOINT.
    let mut app_rps = Vec::with_capacity(RUNS);
    for run in 1..=RUNS {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join(format!("bench_appender_{run}.duckdb"));
        let mut sink = DuckDbSink::open(&db_path).unwrap();
        let mut compactor = TableCompactor::with_default_threshold("bench_events");

        let t0 = Instant::now();
        for frame_buf in &frames {
            let parsed = BorrowedFrame::parse(frame_buf).unwrap();
            compactor.push_frame(&parsed).unwrap();
            if compactor.should_flush() {
                let batch = compactor.finish_batch().unwrap().unwrap();
                sink.flush_batch_via_appender("bench_events", &batch).unwrap();
            }
        }
        sink.conn().execute_batch("CHECKPOINT").unwrap();
        let elapsed = t0.elapsed();

        verify_all_10_columns(&sink);

        let rps = TOTAL_ROWS as f64 / elapsed.as_secs_f64();
        app_rps.push(rps);
        println!(
            "  appender run {run}/{RUNS} (fixed-schema Appender + CHECKPOINT): {:.1} ms ({rps:.0} rows/s)",
            elapsed.as_secs_f64() * 1_000.0
        );
    }
    let a_min = app_rps.iter().copied().reduce(f64::min).unwrap();
    let a_med = median_f64(&app_rps);
    let a_max = app_rps.iter().copied().reduce(f64::max).unwrap();
    println!(
        "Appender summary (5 runs, fixed-schema Appender + CHECKPOINT): \
         min={a_min:.0}, median={a_med:.0}, max={a_max:.0} rows/s"
    );
}
