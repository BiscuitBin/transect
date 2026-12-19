use bytes::Bytes;
use crossbeam_channel::bounded;
use p_opt_b_msgpack_compactor::{
    encode_frame_pairs, encode_frame_struct, encode_row_pairs, scan_row_rmp, BorrowedFrame,
    BorrowedRow, BorrowedValue, ColumnType, DuckDbSink, FrameMetadata, NaiveTableCompactor,
    RmpScanError, TableCompactor, WireValue, DEFAULT_FLUSH_THRESHOLD, MAX_EXACT_F64_INT,
};
use serde::Serialize;
use std::collections::HashMap;
use std::process::Command;
use std::thread;
use std::time::Instant;
use tempfile::tempdir;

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
    let _ = Command::new; // keep import used on Linux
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
/// and `&[u8]` value, plus verify edge cases that cannot be borrowed as `&str` (invalid UTF-8
/// `str` tags and nested MessagePack containers).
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

    // Frame segments must point inside the frame buffer.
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

    // Deserialize via rmp-serde and assert every borrowed slice is strictly within frame AND row_bytes.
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

    // Low-level `rmp::decode` scanner yields identical borrowed slices inside the same buffer.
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
    // Raw MessagePack: fixmap(1), fixstr(1) "x", fixstr(3) [0xff, 0xfe, 0x80]
    let invalid_utf8_val_buf: &[u8] = &[0x81, 0xa1, b'x', 0xa3, 0xff, 0xfe, 0x80];
    let serde_row = BorrowedRow::from_slice(invalid_utf8_val_buf)
        .expect("rmp-serde falls back to visit_borrowed_bytes for invalid-UTF-8 str values");
    match &serde_row.fields[0] {
        ("x", BorrowedValue::Bytes(raw)) => {
            assert_eq!(*raw, &[0xff, 0xfe, 0x80]);
            // Even in the fallback, rmp-serde still borrows the raw bytes zero-copy!
            assert_slice_within(invalid_utf8_val_buf, raw.as_ptr(), raw.len(), "invalid utf8 fallback bytes");
        }
        other => panic!("expected rmp-serde Bytes fallback, got {other:?}"),
    }
    // By contrast, low-level `rmp` scanner explicitly rejects invalid-UTF-8 str markers.
    assert!(matches!(
        scan_row_rmp(invalid_utf8_val_buf),
        Err(RmpScanError::InvalidUtf8(_))
    ));

    // Edge case B: MessagePack `str` MAP KEY with invalid UTF-8 fails in rmp-serde because
    // StrictBorrowedKey rejects visit_borrowed_bytes.
    // fixmap(1), fixstr(2) [0xff, 0xfe], fixpos(1)
    let invalid_utf8_key_buf: &[u8] = &[0x81, 0xa2, 0xff, 0xfe, 0x01];
    let key_err = BorrowedRow::from_slice(invalid_utf8_key_buf).unwrap_err();
    assert!(
        matches!(key_err, rmp_serde::decode::Error::Utf8Error(_)),
        "expected Utf8Error for invalid UTF-8 key, got {key_err:?}"
    );

    // Edge case C: Nested MessagePack array/map cannot be borrowed as flat primitive slice via serde;
    // our scanner falls back to allocating a JSON String.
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

/// Prompt Test #1 + Manager Check #4:
/// 3 real concurrent producer threads pushing heterogeneous/reordered/sparse rows over
/// crossbeam-channel into a single consumer `TableCompactor`, flushed to on-disk DuckDB.
/// All expected SQL aggregates and spot rows are computed independently by the producers.
#[test]
fn test_heterogeneous_sparse_schema_union() {
    const ROWS_PER_PRODUCER: usize = 10_000;
    let (tx, rx) = bounded::<Bytes>(4096);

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

    // Consumer drains channel into TableCompactor.
    let mut compactor = TableCompactor::with_default_threshold("user_events");
    let mut seen_producers = [0usize; 4];
    for frame_buf in rx {
        let frame = BorrowedFrame::parse(&frame_buf).expect("parse frame");
        let meta = frame.decode_metadata().expect("decode metadata");
        seen_producers[meta.producer_id as usize] += 1;
        compactor.push_frame(&frame).expect("push frame");
    }

    let exp_a = handle_a.join().unwrap();
    let exp_b = handle_b.join().unwrap();
    let exp_c = handle_c.join().unwrap();
    assert_eq!(seen_producers[1], ROWS_PER_PRODUCER);
    assert_eq!(seen_producers[2], ROWS_PER_PRODUCER);
    assert_eq!(seen_producers[3], ROWS_PER_PRODUCER);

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

    let batch = compactor.finish_batch().unwrap().expect("non-empty batch");
    assert_eq!(batch.num_rows(), total_rows as usize);

    let dir = tempdir().unwrap();
    let db_path = dir.path().join("sparse_union.duckdb");
    let mut sink = DuckDbSink::open(&db_path).unwrap();
    let report = sink.flush_batch("user_events", batch).unwrap();
    assert!(report.created_table);
    assert_eq!(report.rows_inserted, 30_000);

    // Exact aggregate SQL assertions against independently computed producer totals.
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

    // Verify every spot-check row from all 3 producers.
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

    println!(
        "[sparse-union] 30,000 interleaved rows from 3 threads -> DuckDB OK: \
         col_a={got_cnt_a}, col_b={got_cnt_b} (sum={got_sum_b}), \
         col_c={got_cnt_c} (sum={got_sum_c}), col_d={got_cnt_d} (sum={got_sum_d})"
    );
}

/// Manager Check #2:
/// Empirically measure compactor ingestion ns/row with present_fields = 4 held fixed
/// while total_table_columns grows: 10, 100, 1,000, 10,000.
/// Compares watermark `TableCompactor` against `NaiveTableCompactor` and reports
/// finalization cost separately.
#[test]
fn test_sparse_watermark_o_present_fields_scaling() {
    const PRESENT_FIELDS: usize = 4;
    const MEASURED_ROWS: usize = 5_000;
    const REPS: usize = 3;
    let col_counts = [10usize, 100, 1_000, 10_000];

    // Pre-encode MEASURED_ROWS 4-field rows referencing columns c_0..c_3.
    let sparse_rows: Vec<Vec<u8>> = (0..MEASURED_ROWS)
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

    println!("\n=== O(present_fields) Sparse Column Scaling Benchmark ({}) ===", machine_info());
    println!(
        "present_fields={PRESENT_FIELDS}, measured_rows={MEASURED_ROWS}, reps={REPS} (median reported)"
    );
    println!(
        "{:>10} | {:>16} | {:>16} | {:>16} | {:>16}",
        "total_cols",
        "watermark ns/row",
        "naive ns/row",
        "wm finalize ms",
        "naive finalize ms"
    );

    let mut wm_ns_by_cols = Vec::new();
    let mut naive_ns_by_cols = Vec::new();

    for &total_cols in &col_counts {
        // Build a single setup row introducing all `total_cols` columns so the compactor's
        // IndexMap already holds `total_cols` columns before steady-state measurement starts.
        let col_names: Vec<String> = (0..total_cols).map(|c| format!("c_{c}")).collect();
        let setup_pairs: Vec<(&str, WireValue<'_>)> = col_names
            .iter()
            .enumerate()
            .map(|(c, name)| {
                let v = match c {
                    2 => WireValue::Float(0.0),
                    3 => WireValue::Str("seed"),
                    _ => WireValue::Int(0),
                };
                (name.as_str(), v)
            })
            .collect();
        let setup_row = encode_row_pairs(&setup_pairs).unwrap();

        let mut wm_ingest_samples = Vec::with_capacity(REPS);
        let mut wm_finalize_samples = Vec::with_capacity(REPS);
        let mut naive_ingest_samples = Vec::with_capacity(REPS);
        let mut naive_finalize_samples = Vec::with_capacity(REPS);

        for _ in 0..REPS {
            // Watermark compactor
            let mut wm = TableCompactor::new("wide_tbl", usize::MAX);
            wm.push_row_bytes(&setup_row).unwrap();
            assert_eq!(wm.column_count(), total_cols);

            let t0 = Instant::now();
            for row in &sparse_rows {
                wm.push_row_bytes(row).unwrap();
            }
            let ingest_ns = t0.elapsed().as_nanos() as f64 / MEASURED_ROWS as f64;

            let tf0 = Instant::now();
            let batch_wm = wm.finish_batch().unwrap().unwrap();
            let fin_ms = tf0.elapsed().as_secs_f64() * 1_000.0;
            assert_eq!(batch_wm.num_rows(), MEASURED_ROWS + 1);
            assert_eq!(batch_wm.num_columns(), total_cols);

            wm_ingest_samples.push(ingest_ns);
            wm_finalize_samples.push(fin_ms);

            // Naive compactor (appends NULL to every absent column on every row)
            let mut naive = NaiveTableCompactor::new();
            naive.push_row_bytes(&setup_row).unwrap();
            assert_eq!(naive.columns.len(), total_cols);

            let t1 = Instant::now();
            for row in &sparse_rows {
                naive.push_row_bytes(row).unwrap();
            }
            let naive_ns = t1.elapsed().as_nanos() as f64 / MEASURED_ROWS as f64;

            let tf1 = Instant::now();
            let batch_naive = naive.finish_batch().unwrap().unwrap();
            let naive_fin_ms = tf1.elapsed().as_secs_f64() * 1_000.0;
            assert_eq!(batch_naive.num_rows(), MEASURED_ROWS + 1);
            assert_eq!(batch_naive.num_columns(), total_cols);

            naive_ingest_samples.push(naive_ns);
            naive_finalize_samples.push(naive_fin_ms);
        }

        let wm_med = median_f64(&wm_ingest_samples);
        let naive_med = median_f64(&naive_ingest_samples);
        let wm_fin_med = median_f64(&wm_finalize_samples);
        let naive_fin_med = median_f64(&naive_finalize_samples);

        println!(
            "{:>10} | {:>16.1} | {:>16.1} | {:>16.2} | {:>16.2}",
            total_cols, wm_med, naive_med, wm_fin_med, naive_fin_med
        );
        wm_ns_by_cols.push(wm_med);
        naive_ns_by_cols.push(naive_med);
    }

    let wm_ratio = wm_ns_by_cols.last().unwrap() / wm_ns_by_cols.first().unwrap();
    let naive_ratio = naive_ns_by_cols.last().unwrap() / naive_ns_by_cols.first().unwrap();
    println!(
        "Ratio (10,000 cols / 10 cols): watermark = {wm_ratio:.2}x (bound < 5.0x), \
         naive = {naive_ratio:.2}x (expected > 20.0x)"
    );

    // Bound justification: when table width grows 1,000x (10 -> 10,000 columns), an
    // O(present_fields) implementation only pays L1/L2/L3 cache-footprint overhead on the
    // 4 IndexMap hash lookups (~1.0x–2.5x), so < 5.0x is generous against machine jitter
    // while reliably catching any O(total_cols) loop (which scales > 100x).
    assert!(
        wm_ratio < 5.0,
        "watermark compactor ingest time scaled {wm_ratio:.2}x from 10 to 10,000 columns (expected < 5.0x)"
    );
    assert!(
        naive_ratio > 20.0,
        "naive compactor ingest time only scaled {naive_ratio:.2}x from 10 to 10,000 columns (expected > 20.0x)"
    );
}

/// Manager Check #3:
/// Exercises >1 flush against on-disk DuckDB:
///   (a) a column first appears in a later flush than the one that created the table,
///   (b) a later batch lacks a column the table already has,
///   (c) a type conflict arrives in a later flush after the column already exists in DuckDB
///       with the narrower type (`BIGINT -> DOUBLE` and `BIGINT -> VARCHAR`),
///   (d) a subsequent flush sends narrower types into the already-widened DuckDB columns.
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
    let r1 = sink.flush_batch("events_evolve", b1).unwrap();
    assert!(r1.created_table);
    assert_eq!(r1.rows_inserted, 1_000);

    // Flush 2 (ids 1000..2000):
    //   (a) introduces brand-new column `new_col_f2`
    //   (b) omits `only_in_flush1` completely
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
    let r2 = sink.flush_batch("events_evolve", b2).unwrap();
    assert!(!r2.created_table);
    assert_eq!(
        r2.added_columns,
        vec![("new_col_f2".to_owned(), "VARCHAR".to_owned())]
    );
    assert!(r2.altered_columns.is_empty());

    // Flush 3 (ids 2000..3000):
    //   (c) cross-flush type conflicts:
    //       - `metric` (BIGINT in DuckDB) arrives as Float64 -> ALTER COLUMN SET DATA TYPE DOUBLE
    //       - `tag` (BIGINT in DuckDB) arrives as Str -> ALTER COLUMN SET DATA TYPE VARCHAR
    //       - `only_in_flush1` still omitted, `new_col_f2` present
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
    let r3 = sink.flush_batch("events_evolve", b3).unwrap();
    assert_eq!(
        r3.altered_columns,
        vec![
            ("metric".to_owned(), "BIGINT".to_owned(), "DOUBLE".to_owned()),
            ("tag".to_owned(), "BIGINT".to_owned(), "VARCHAR".to_owned()),
        ]
    );

    // Flush 4 (ids 3000..3500):
    //   Narrower types arrive AFTER DuckDB widened `metric` to DOUBLE and `tag` to VARCHAR,
    //   while `only_in_flush1` reappears and `new_col_f2` is omitted.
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
    let r4 = sink.flush_batch("events_evolve", b4).unwrap();
    assert!(r4.added_columns.is_empty());
    assert!(r4.altered_columns.is_empty());
    assert_eq!(r4.rows_inserted, 500);

    // Verify DuckDB catalog column types after all 4 flushes.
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
            type_map.insert(r.get::<_, String>(0).unwrap(), r.get::<_, String>(1).unwrap());
        }
    }
    assert_eq!(type_map.get("id").map(String::as_str), Some("BIGINT"));
    assert_eq!(type_map.get("metric").map(String::as_str), Some("DOUBLE"));
    assert_eq!(type_map.get("tag").map(String::as_str), Some("VARCHAR"));
    assert_eq!(type_map.get("only_in_flush1").map(String::as_str), Some("VARCHAR"));
    assert_eq!(type_map.get("new_col_f2").map(String::as_str), Some("VARCHAR"));

    // Verify exact counts and per-flush NULL/value semantics via SQL.
    let (total_rows, cnt_f1, cnt_f2): (i64, i64, i64) = sink
        .conn()
        .query_row(
            "SELECT COUNT(*), COUNT(only_in_flush1), COUNT(new_col_f2) FROM events_evolve",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(total_rows, 3_500);
    assert_eq!(cnt_f1, 1_500); // Flush 1 (1000) + Flush 4 (500)
    assert_eq!(cnt_f2, 2_000); // Flush 2 (1000) + Flush 3 (1000)

    // Check every row across all 4 flushes!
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
         ADD COLUMN (new_col_f2), omitted column (only_in_flush1 -> NULL), \
         cross-flush ALTER COLUMN (metric BIGINT->DOUBLE, tag BIGINT->VARCHAR), \
         and post-widening narrower inserts all preserved exact row values."
    );
}

/// Prompt Test #2 + Manager Check #5:
/// 500 rows with `metric = 42` (i64), row #501 with `metric = 42.75` (f64),
/// row #502 where `another_col` switches from int to string.
/// Asserts EVERY SINGLE ONE of the 502 rows via SQL in DuckDB.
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

    // Row #501: metric switches Int64 -> Float64
    let row501 = encode_row_pairs(&[
        ("row_id", WireValue::Int(501)),
        ("metric", WireValue::Float(42.75)),
        ("another_col", WireValue::Int(5010)),
    ])
    .unwrap();
    compactor.push_row_bytes(&row501).unwrap();

    // Row #502: metric receives an Int64 after promotion to Float64, and another_col switches Int64 -> Str
    let row502 = encode_row_pairs(&[
        ("row_id", WireValue::Int(502)),
        ("metric", WireValue::Int(43)),
        ("another_col", WireValue::Str("switched_to_string")),
    ])
    .unwrap();
    compactor.push_row_bytes(&row502).unwrap();

    // Verify promotion audit log.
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
    sink.flush_batch("metrics", batch).unwrap();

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

    // Verify EVERY SINGLE ROW (1..=502) in DuckDB.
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
                assert_eq!(metric, 42.0, "row {row_id} metric mismatch");
                assert_eq!(another, (row_id * 10).to_string(), "row {row_id} another_col mismatch");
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
        "[type-promotion] verified all 502 rows in DuckDB: metric=DOUBLE (42.0 x500, 42.75, 43.0), \
         another_col=VARCHAR (10..5010, 'switched_to_string')"
    );
}

/// Companion to Manager Check #5: empirically demonstrates what happens when an `i64`
/// above 2^53 (`9_007_199_254_740_993`) is widened to `Float64` (`DOUBLE`).
#[test]
fn test_int64_above_2_pow_53_widening_precision_loss() {
    let exact_plus_one: i64 = MAX_EXACT_F64_INT + 1; // 9_007_199_254_740_993
    let mut compactor = TableCompactor::with_default_threshold("big_ints");

    let r0 = encode_row_pairs(&[
        ("id", WireValue::Int(0)),
        ("val", WireValue::Int(exact_plus_one)),
    ])
    .unwrap();
    let r1 = encode_row_pairs(&[
        ("id", WireValue::Int(1)),
        ("val", WireValue::Float(1.5)),
    ])
    .unwrap();
    let r2 = encode_row_pairs(&[
        ("id", WireValue::Int(2)),
        ("val", WireValue::Int(exact_plus_one + 2)), // 2^53 + 3 -> rounds to 2^53 + 4
    ])
    .unwrap();

    compactor.push_row_bytes(&r0).unwrap();
    compactor.push_row_bytes(&r1).unwrap();
    compactor.push_row_bytes(&r2).unwrap();

    // Both the backfill widening (row 1) and the subsequent large i64 (row 2) are flagged lossy.
    assert_eq!(compactor.promotions().len(), 2);
    assert!(!compactor.promotions()[0].lossless);
    assert!(!compactor.promotions()[1].lossless);

    let batch = compactor.finish_batch().unwrap().unwrap();
    let mut sink = DuckDbSink::open_in_memory().unwrap();
    sink.flush_batch("big_ints", batch).unwrap();

    let v0: f64 = sink
        .conn()
        .query_row("SELECT val FROM big_ints WHERE id = 0", [], |r| r.get(0))
        .unwrap();
    let v2: f64 = sink
        .conn()
        .query_row("SELECT val FROM big_ints WHERE id = 2", [], |r| r.get(0))
        .unwrap();

    // IEEE-754 double rounds 2^53 + 1 down to 2^53 (ties-to-even), losing 1.
    assert_eq!(v0 as i64, MAX_EXACT_F64_INT);
    assert_ne!(v0 as i64, exact_plus_one);
    // 2^53 + 3 rounds up to 2^53 + 4 (ties-to-even).
    assert_eq!(v2 as i64, MAX_EXACT_F64_INT + 4);

    println!(
        "[i64>2^53] exact={exact_plus_one} -> stored in DOUBLE as {:.0} (loss = {}), \
         promotions flagged lossless=false: {:?}",
        v0,
        exact_plus_one - (v0 as i64),
        compactor.promotions()
    );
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

/// Prompt Test #3 + Manager Checks #6 & #7:
/// 100,000 10-field MessagePack rows through the compactor into on-disk DuckDB.
/// Prints honest row-only and whole-frame wire sizes (min/mean/max), machine info,
/// and 5 repeated runs with min/median/max for compaction rows/sec and full commit-to-DuckDB
/// rows/sec (plus an Appender comparison run).
#[test]
fn test_compactor_throughput() {
    const TOTAL_ROWS: usize = 100_000;
    const RUNS: usize = 5;
    let event_types = ["page_view", "click", "purchase", "search"];
    let regions = ["us-east-1", "eu-west-1", "ap-south-1"];
    let statuses = [200i64, 201, 404, 500];

    let mut frames: Vec<Bytes> = Vec::with_capacity(TOTAL_ROWS);
    let mut row_sizes: Vec<usize> = Vec::with_capacity(TOTAL_ROWS);
    let mut frame_sizes: Vec<usize> = Vec::with_capacity(TOTAL_ROWS);
    let mut expected_sum_event_id: i64 = 0;

    for i in 0..TOTAL_ROWS {
        let event_id = 1_000_000 + i as i64;
        let ts_us = 1_700_000_000_000_000 + (i as i64) * 100;
        let status = statuses[i % statuses.len()];
        let ev = BenchEvent {
            event_id,
            ts_us,
            user_id: 10_000 + (i % 50_000) as i64,
            event_type: event_types[i % event_types.len()],
            region: regions[i % regions.len()],
            path: format!("/items/{}", i % 10_000),
            status,
            latency_ms: 12.5 + (i % 250) as f64 * 0.25,
            ok: status < 400,
            bytes_out: 512 + (i % 4096) as i64,
        };
        let meta = FrameMetadata::new(1, i as u64, ts_us);
        let (frame, row_len) = encode_frame_struct("bench_events", &meta, &ev).unwrap();
        row_sizes.push(row_len);
        frame_sizes.push(frame.len());
        frames.push(frame);
        expected_sum_event_id += event_id;
    }

    let row_min = *row_sizes.iter().min().unwrap();
    let row_max = *row_sizes.iter().max().unwrap();
    let row_mean = row_sizes.iter().sum::<usize>() as f64 / TOTAL_ROWS as f64;
    let frame_min = *frame_sizes.iter().min().unwrap();
    let frame_max = *frame_sizes.iter().max().unwrap();
    let frame_mean = frame_sizes.iter().sum::<usize>() as f64 / TOTAL_ROWS as f64;

    println!("\n=== Throughput & Wire-Size Benchmark ({}) ===", machine_info());
    println!(
        "10-field row schema: event_id(i64), ts_us(i64), user_id(i64), event_type(str), \
         region(str), path(str), status(i64), latency_ms(f64), ok(bool), bytes_out(i64)"
    );
    println!(
        "Wire size (row-only msgpack): min={row_min} B, mean={row_mean:.2} B, max={row_max} B"
    );
    println!(
        "Wire size (whole frame = 16B hdr + 12B table + meta_msgpack + row): \
         min={frame_min} B, mean={frame_mean:.2} B, max={frame_max} B"
    );
    println!(
        "DuckDB ingest path: ArrowVTab (`INSERT INTO bench_events BY NAME SELECT * FROM arrow(?)`), \
         flush_threshold={DEFAULT_FLUSH_THRESHOLD} (2 flushes per 100k run), on-disk DB"
    );

    let mut compact_rps = Vec::with_capacity(RUNS);
    let mut total_rps = Vec::with_capacity(RUNS);
    let mut duckdb_only_rps = Vec::with_capacity(RUNS);

    for run in 1..=RUNS {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join(format!("bench_run_{run}.duckdb"));
        let mut sink = DuckDbSink::open(&db_path).unwrap();
        let mut compactor = TableCompactor::with_default_threshold("bench_events");

        let mut compact_elapsed = std::time::Duration::ZERO;
        let mut duckdb_elapsed = std::time::Duration::ZERO;
        let mut flushes = 0usize;

        let t_total_start = Instant::now();
        for frame_buf in &frames {
            let tc0 = Instant::now();
            let frame = BorrowedFrame::parse(frame_buf).unwrap();
            compactor.push_frame(&frame).unwrap();
            if compactor.should_flush() {
                let batch = compactor.finish_batch().unwrap().unwrap();
                compact_elapsed += tc0.elapsed();

                let td0 = Instant::now();
                sink.flush_batch("bench_events", batch).unwrap();
                duckdb_elapsed += td0.elapsed();
                flushes += 1;
            } else {
                compact_elapsed += tc0.elapsed();
            }
        }
        if compactor.row_count() > 0 {
            let tc0 = Instant::now();
            let batch = compactor.finish_batch().unwrap().unwrap();
            compact_elapsed += tc0.elapsed();

            let td0 = Instant::now();
            sink.flush_batch("bench_events", batch).unwrap();
            duckdb_elapsed += td0.elapsed();
            flushes += 1;
        }
        // Force on-disk checkpoint so disk durability is included in full commit timing.
        let td_ckpt = Instant::now();
        sink.conn().execute_batch("CHECKPOINT").unwrap();
        duckdb_elapsed += td_ckpt.elapsed();
        let total_elapsed = t_total_start.elapsed();

        let (cnt, sum_id): (i64, i64) = sink
            .conn()
            .query_row(
                "SELECT COUNT(*), SUM(event_id)::BIGINT FROM bench_events",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(cnt, TOTAL_ROWS as i64);
        assert_eq!(sum_id, expected_sum_event_id);
        assert_eq!(flushes, 2);

        let c_rps = TOTAL_ROWS as f64 / compact_elapsed.as_secs_f64();
        let d_rps = TOTAL_ROWS as f64 / duckdb_elapsed.as_secs_f64();
        let t_rps = TOTAL_ROWS as f64 / total_elapsed.as_secs_f64();
        compact_rps.push(c_rps);
        duckdb_only_rps.push(d_rps);
        total_rps.push(t_rps);

        println!(
            "  run {run}/{RUNS}: compact={:.1} ms ({:.0} rows/s) | \
             duckdb_commit+ckpt={:.1} ms ({:.0} rows/s) | \
             full_end_to_end={:.1} ms ({:.0} rows/s)",
            compact_elapsed.as_secs_f64() * 1_000.0,
            c_rps,
            duckdb_elapsed.as_secs_f64() * 1_000.0,
            d_rps,
            total_elapsed.as_secs_f64() * 1_000.0,
            t_rps,
        );
    }

    let c_min = compact_rps.iter().copied().reduce(f64::min).unwrap();
    let c_med = median_f64(&compact_rps);
    let c_max = compact_rps.iter().copied().reduce(f64::max).unwrap();
    let t_min = total_rps.iter().copied().reduce(f64::min).unwrap();
    let t_med = median_f64(&total_rps);
    let t_max = total_rps.iter().copied().reduce(f64::max).unwrap();

    println!(
        "Summary (5 runs, ArrowVTab BY NAME): \
         compaction rows/s min={c_min:.0}, median={c_med:.0}, max={c_max:.0} | \
         full commit-to-DuckDB rows/s min={t_min:.0}, median={t_med:.0}, max={t_max:.0}"
    );

    // Bonus single comparison run: DuckDB Appender::append_record_batch (fixed schema only).
    {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("bench_appender.duckdb");
        let mut sink = DuckDbSink::open(&db_path).unwrap();
        let mut compactor = TableCompactor::with_default_threshold("bench_events");

        let t0 = Instant::now();
        let mut duckdb_elapsed = std::time::Duration::ZERO;
        for frame_buf in &frames {
            let frame = BorrowedFrame::parse(frame_buf).unwrap();
            compactor.push_frame(&frame).unwrap();
            if compactor.should_flush() {
                let batch = compactor.finish_batch().unwrap().unwrap();
                let td0 = Instant::now();
                sink.flush_batch_via_appender("bench_events", batch).unwrap();
                duckdb_elapsed += td0.elapsed();
            }
        }
        let td_ckpt = Instant::now();
        sink.conn().execute_batch("CHECKPOINT").unwrap();
        duckdb_elapsed += td_ckpt.elapsed();
        let total_elapsed = t0.elapsed();

        let cnt: i64 = sink
            .conn()
            .query_row("SELECT COUNT(*) FROM bench_events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(cnt, TOTAL_ROWS as i64);
        println!(
            "Comparison (fixed-schema Appender::append_record_batch, 1 run): \
             duckdb_commit+ckpt={:.1} ms ({:.0} rows/s) | \
             full_end_to_end={:.1} ms ({:.0} rows/s)",
            duckdb_elapsed.as_secs_f64() * 1_000.0,
            TOTAL_ROWS as f64 / duckdb_elapsed.as_secs_f64(),
            total_elapsed.as_secs_f64() * 1_000.0,
            TOTAL_ROWS as f64 / total_elapsed.as_secs_f64(),
        );
    }
}
