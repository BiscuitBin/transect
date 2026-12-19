//! Round-2 tests addressing manager-round2.md items D1-D8 and E1-E15.

use bytes::Bytes;
use crossbeam_channel::bounded;
use p_opt_b_msgpack_compactor::{
    encode_frame_pairs, encode_row_pairs, i64_loses_precision_as_f64, run_single_table_consumer,
    scan_row_rmp, BorrowedRow, CompactorError, ConsumerConfig, DuckDbSink, FrameMetadata,
    RmpScanError, TableCompactor, WireValue,
};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::tempdir;

/// E1: Explicit nil into an existing column with a DEFAULT stores NULL (not the default!),
/// while a brand-new table whose first batch contains ONLY nil values falls back to VARCHAR
/// (pinned behavior).
#[test]
fn test_e1_nil_with_default_and_all_nil_new_table() {
    let mut sink = DuckDbSink::open_in_memory().unwrap();
    sink.conn()
        .execute_batch("CREATE TABLE t (id BIGINT, n BIGINT DEFAULT 99);")
        .unwrap();

    // Flush 1: {id: 1, n: nil} — `n` is explicitly nil in every row of this batch.
    // Must store NULL (NOT DEFAULT 99) and keep `n` as BIGINT!
    let mut c = TableCompactor::new("t", usize::MAX);
    c.push_row_bytes(
        &encode_row_pairs(&[("id", WireValue::Int(1)), ("n", WireValue::Null)]).unwrap(),
    )
    .unwrap();
    let b1 = c.finish_batch().unwrap().unwrap();
    let r1 = sink.flush_batch("t", &b1).unwrap();
    assert!(r1.altered_columns.is_empty());

    // Flush 2: {id: 2} omitting `n` completely — DuckDB SHOULD apply DEFAULT 99!
    c.push_row_bytes(&encode_row_pairs(&[("id", WireValue::Int(2))]).unwrap())
        .unwrap();
    let b2 = c.finish_batch().unwrap().unwrap();
    sink.flush_batch("t", &b2).unwrap();

    // Flush 3: mixed nil + typed value in one batch -> nil stays NULL, 7 stays 7.
    c.push_row_bytes(
        &encode_row_pairs(&[("id", WireValue::Int(3)), ("n", WireValue::Null)]).unwrap(),
    )
    .unwrap();
    c.push_row_bytes(
        &encode_row_pairs(&[("id", WireValue::Int(4)), ("n", WireValue::Int(7))]).unwrap(),
    )
    .unwrap();
    let b3 = c.finish_batch().unwrap().unwrap();
    sink.flush_batch("t", &b3).unwrap();

    // Flush 4: batch containing ONLY {n: nil} (all columns nil) -> n is NULL, id is NULL (no default).
    c.push_row_bytes(&encode_row_pairs(&[("n", WireValue::Null)]).unwrap())
        .unwrap();
    let b4 = c.finish_batch().unwrap().unwrap();
    sink.flush_batch("t", &b4).unwrap();

    let n_type: String = sink
        .conn()
        .query_row(
            "SELECT data_type FROM information_schema.columns \
             WHERE table_name = 't' AND column_name = 'n'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n_type, "BIGINT");

    let rows: Vec<(Option<i64>, Option<i64>)> = sink
        .conn()
        .prepare("SELECT id, n FROM t ORDER BY id NULLS LAST")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        rows,
        vec![
            (Some(1), None),     // explicit nil -> NULL, NOT default 99!
            (Some(2), Some(99)), // omitted column -> DEFAULT 99
            (Some(3), None),     // mixed batch explicit nil -> NULL
            (Some(4), Some(7)),  // mixed batch typed value -> 7
            (None, None),        // all-nil-only batch -> explicit n = NULL
        ]
    );

    // E1b (pinned limit): brand-new table whose VERY FIRST batch has ONLY nil columns
    // falls back to creating VARCHAR so rows are not lost; later `{n: 7}` casts to VARCHAR "7".
    let mut c2 = TableCompactor::new("t_all_nil_first", usize::MAX);
    c2.push_row_bytes(&encode_row_pairs(&[("n", WireValue::Null)]).unwrap())
        .unwrap();
    let bn1 = c2.finish_batch().unwrap().unwrap();
    let rn1 = sink.flush_batch("t_all_nil_first", &bn1).unwrap();
    assert!(rn1.created_table);
    c2.push_row_bytes(&encode_row_pairs(&[("n", WireValue::Int(7))]).unwrap())
        .unwrap();
    let bn2 = c2.finish_batch().unwrap().unwrap();
    sink.flush_batch("t_all_nil_first", &bn2).unwrap();

    let t2_type: String = sink
        .conn()
        .query_row(
            "SELECT data_type FROM information_schema.columns \
             WHERE table_name = 't_all_nil_first' AND column_name = 'n'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(t2_type, "VARCHAR");
    let t2_rows: Vec<Option<String>> = sink
        .conn()
        .prepare("SELECT n FROM t_all_nil_first")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(t2_rows, vec![None, Some("7".to_owned())]);

    println!("[E1] explicit nil preserves NULL over DEFAULT 99 ({rows:?}); nil-only new table pinned as VARCHAR ({t2_rows:?})");
}

/// E7: A batch consisting solely of empty maps `[0x80]` finalizes with `num_rows == N, num_columns == 0`,
/// flushes as `DEFAULT VALUES` into an existing table, and fails cleanly (preserving the batch) on a nonexistent table.
#[test]
fn test_e7_empty_map_batch() {
    let empty_map: &[u8] = &[0x80];
    let mut c = TableCompactor::new("t", usize::MAX);
    c.push_row_bytes(empty_map).unwrap();
    c.push_row_bytes(empty_map).unwrap();
    assert_eq!(c.row_count(), 2);

    let batch = c.finish_batch().unwrap().expect("non-empty 0-col batch");
    assert_eq!(batch.num_rows(), 2);
    assert_eq!(batch.num_columns(), 0);
    assert_eq!(c.row_count(), 0);

    let mut sink = DuckDbSink::open_in_memory().unwrap();
    // Nonexistent table: cannot create a 0-column table; returns Err and caller keeps `batch`.
    let err = sink.flush_batch("nonexistent", &batch).unwrap_err();
    assert!(
        err.to_string().contains("zero-column"),
        "unexpected error: {err}"
    );
    assert_eq!(batch.num_rows(), 2);

    // Existing table: inserts 2 rows using DEFAULT VALUES (or NULL if no default).
    sink.conn()
        .execute_batch("CREATE TABLE t (id BIGINT, tag VARCHAR DEFAULT 'dflt');")
        .unwrap();
    let r = sink.flush_batch("t", &batch).unwrap();
    assert_eq!(r.rows_inserted, 2);
    let rows: Vec<(Option<i64>, Option<String>)> = sink
        .conn()
        .prepare("SELECT id, tag FROM t")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        rows,
        vec![
            (None, Some("dflt".to_owned())),
            (None, Some("dflt".to_owned())),
        ]
    );
    println!("[E7] empty-map batch verified: 0-col 2-row batch preserved and flushed -> {rows:?}");
}

/// E8: Trailing bytes after a complete MessagePack map (a second map or reserved byte 0xc1)
/// are rejected by `BorrowedRow::from_slice`, `scan_row_rmp`, and `TableCompactor::push_row_bytes`.
#[test]
fn test_e8_trailing_bytes_rejected() {
    // {a: 1} followed by {b: 2}
    let two_maps: &[u8] = &[0x81, 0xa1, b'a', 0x01, 0x81, 0xa1, b'b', 0x02];
    assert!(BorrowedRow::from_slice(two_maps).is_err());
    assert!(matches!(
        scan_row_rmp(two_maps),
        Err(RmpScanError::TrailingBytes(4))
    ));

    // {a: 1} followed by reserved MessagePack byte 0xc1
    let with_reserved: &[u8] = &[0x81, 0xa1, b'a', 0x01, 0xc1];
    assert!(BorrowedRow::from_slice(with_reserved).is_err());
    assert!(matches!(
        scan_row_rmp(with_reserved),
        Err(RmpScanError::TrailingBytes(1))
    ));

    let mut c = TableCompactor::new("t", usize::MAX);
    assert!(matches!(
        c.push_row_bytes(two_maps),
        Err(CompactorError::Decode(_))
    ));
    assert!(matches!(
        c.push_row_bytes(with_reserved),
        Err(CompactorError::Decode(_))
    ));
    assert!(c.push_row_bytes_unchecked_streaming(two_maps).is_err());
    assert_eq!(c.row_count(), 0);
    println!("[E8] trailing bytes after MessagePack map rejected across all decoders");
}

/// E9: A failed `BEGIN TRANSACTION` inside `flush_batch` does NOT roll back a caller's
/// already-open transaction on `sink.conn()`.
#[test]
fn test_e9_failed_begin_preserves_callers_transaction() {
    let mut sink = DuckDbSink::open_in_memory().unwrap();
    sink.conn()
        .execute_batch("CREATE TABLE t (id BIGINT);")
        .unwrap();

    // Caller opens a transaction and inserts 123.
    sink.conn()
        .execute_batch("BEGIN TRANSACTION; INSERT INTO t VALUES (123);")
        .unwrap();

    let mut c = TableCompactor::new("t", usize::MAX);
    c.push_row_bytes(&encode_row_pairs(&[("id", WireValue::Int(456))]).unwrap())
        .unwrap();
    let batch = c.finish_batch().unwrap().unwrap();

    let err = sink.flush_batch("t", &batch).unwrap_err();
    assert!(
        err.to_string().contains("transaction"),
        "expected nested transaction error, got {err}"
    );

    // Caller's transaction MUST still be active and committable!
    sink.conn().execute_batch("COMMIT;").unwrap();
    let ids: Vec<i64> = sink
        .conn()
        .prepare("SELECT id FROM t ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(ids, vec![123]);
    println!("[E9] failed BEGIN preserved caller's open transaction and COMMITted {ids:?}");
}

/// D6: Empty key `""` is rejected atomically at `push_row_bytes` (row fault, not batch fault);
/// mixed-case `userId` folds to `userid` and non-ASCII `É`/`é` remain distinct columns.
#[test]
fn test_d6_key_names_empty_rejected_and_case_rules() {
    let mut c = TableCompactor::new("n", usize::MAX);
    c.push_row_bytes(
        &encode_row_pairs(&[
            ("userId", WireValue::Int(1)),
            ("É", WireValue::Int(10)),
            ("we\"ird", WireValue::Int(20)),
        ])
        .unwrap(),
    )
    .unwrap();
    c.push_row_bytes(&encode_row_pairs(&[("é", WireValue::Int(30))]).unwrap())
        .unwrap();

    // Empty key "" is rejected atomically at push_row_bytes without corrupting row_count or builders!
    let empty_key_row =
        encode_row_pairs(&[("userId", WireValue::Int(999)), ("", WireValue::Int(0))]).unwrap();
    assert!(matches!(
        c.push_row_bytes(&empty_key_row),
        Err(CompactorError::EmptyKeyInRow { row_index: 2 })
    ));
    assert_eq!(c.row_count(), 2);

    let batch = c.finish_batch().unwrap().unwrap();
    let mut sink = DuckDbSink::open_in_memory().unwrap();
    sink.flush_batch("n", &batch).unwrap();

    let cols: Vec<String> = sink
        .conn()
        .prepare(
            "SELECT column_name FROM information_schema.columns \
             WHERE table_name = 'n' ORDER BY ordinal_position",
        )
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(cols, vec!["userid", "É", "we\"ird", "é"]);
    println!("[D6] empty key rejected at ingest; column names verified: {cols:?}");
}

/// D7: The promotion log stays bounded O(columns) inside a batch via `occurrences` aggregation
/// and clears on `finish_batch` (moving into `last_batch_promotions`).
#[test]
fn test_d7_promotion_log_bounded_and_cleared_per_batch() {
    let mut c = TableCompactor::new("m", usize::MAX);
    let r_flt = encode_row_pairs(&[("x", WireValue::Float(1.5))]).unwrap();
    let r_big = encode_row_pairs(&[("x", WireValue::Int(9_007_199_254_740_993))]).unwrap();

    for batch_num in 0..3 {
        c.push_row_bytes(&r_flt).unwrap();
        for _ in 0..10_000 {
            c.push_row_bytes(&r_big).unwrap();
        }
        // Aggregated to 1 entry with occurrences == 10_000 (not 10_000 entries!).
        assert_eq!(c.promotions().len(), 1);
        assert_eq!(c.promotions()[0].occurrences, 10_000);
        assert!(!c.promotions()[0].lossless);

        let batch = c.finish_batch().unwrap().unwrap();
        assert_eq!(batch.num_rows(), 10_001);
        // Active promotions cleared after finish_batch!
        assert_eq!(c.promotions().len(), 0);
        assert_eq!(c.last_batch_promotions().len(), 1);
        assert_eq!(c.last_batch_promotions()[0].occurrences, 10_000);
        let _ = batch_num;
    }
    println!("[D7] promotion log stayed at 1 aggregated entry per batch and cleared to 0 on finish_batch across 3 x 10,001-row batches");
}

/// E10: Out-of-band `ALTER TABLE` by the user after the sink cached the schema is picked up
/// on cache miss, so the sink does NOT record a bogus `BIGINT` or alter the user's `SMALLINT`.
#[test]
fn test_e10_schema_cache_refreshes_on_miss() {
    let mut sink = DuckDbSink::open_in_memory().unwrap();
    sink.conn()
        .execute_batch("CREATE TABLE t (id INTEGER);")
        .unwrap();

    let mut c = TableCompactor::new("t", usize::MAX);
    c.push_row_bytes(&encode_row_pairs(&[("id", WireValue::Int(1))]).unwrap())
        .unwrap();
    let b1 = c.finish_batch().unwrap().unwrap();
    sink.flush_batch("t", &b1).unwrap();

    // User alters the table out-of-band on the same connection.
    sink.conn()
        .execute_batch("ALTER TABLE t ADD COLUMN n SMALLINT;")
        .unwrap();

    // Flush {id: 2, n: 1}: cache misses `n` -> refreshes catalog -> sees existing `SMALLINT`!
    c.push_row_bytes(
        &encode_row_pairs(&[("id", WireValue::Int(2)), ("n", WireValue::Int(1))]).unwrap(),
    )
    .unwrap();
    let b2 = c.finish_batch().unwrap().unwrap();
    let r2 = sink.flush_batch("t", &b2).unwrap();
    assert!(
        r2.added_columns.is_empty(),
        "must not report bogus added_columns when column was added out-of-band"
    );

    // Flush {id: 3, n: 1.25}: sink knows `n` is user SMALLINT, so it MUST NOT alter `n` to DOUBLE!
    c.push_row_bytes(
        &encode_row_pairs(&[("id", WireValue::Int(3)), ("n", WireValue::Float(1.25))]).unwrap(),
    )
    .unwrap();
    let b3 = c.finish_batch().unwrap().unwrap();
    let r3 = sink.flush_batch("t", &b3).unwrap();
    assert!(r3.altered_columns.is_empty());

    let n_type: String = sink
        .conn()
        .query_row(
            "SELECT data_type FROM information_schema.columns \
             WHERE table_name = 't' AND column_name = 'n'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n_type, "SMALLINT");
    println!("[E10] out-of-band ALTER TABLE detected on cache miss; user SMALLINT preserved");
}

/// E3 & E15: Exact integer-to-f64 loss detection in BOTH arrival orders (`BIGINT -> DOUBLE`
/// and `DOUBLE -> BIGINT`), distinguishing truly lossy `9007199254740993` (`2^53+1`) from
/// exact `9007199254740994` (`2^53+2`).
#[test]
fn test_e3_and_e15_exact_precision_loss_both_orders() {
    assert!(!i64_loses_precision_as_f64(9_007_199_254_740_992)); // 2^53 (exact)
    assert!(i64_loses_precision_as_f64(9_007_199_254_740_993)); // 2^53 + 1 (lossy)
    assert!(!i64_loses_precision_as_f64(9_007_199_254_740_994)); // 2^53 + 2 (exact!)
    assert!(i64_loses_precision_as_f64(i64::MAX)); // 2^63 - 1 (lossy)
    assert!(!i64_loses_precision_as_f64(i64::MIN)); // -2^63 (exact!)

    let mut sink = DuckDbSink::open_in_memory().unwrap();
    let mut c = TableCompactor::new("dbl_first", usize::MAX);

    // Order A (E3): DOUBLE first, then BIGINT batch with 1 exact (2^53+2) and 1 lossy (2^53+1).
    c.push_row_bytes(
        &encode_row_pairs(&[("id", WireValue::Int(0)), ("x", WireValue::Float(1.5))]).unwrap(),
    )
    .unwrap();
    let b1 = c.finish_batch().unwrap().unwrap();
    sink.flush_batch("dbl_first", &b1).unwrap();

    c.push_row_bytes(
        &encode_row_pairs(&[
            ("id", WireValue::Int(1)),
            ("x", WireValue::Int(9_007_199_254_740_994)), // exact!
        ])
        .unwrap(),
    )
    .unwrap();
    c.push_row_bytes(
        &encode_row_pairs(&[
            ("id", WireValue::Int(2)),
            ("x", WireValue::Int(9_007_199_254_740_993)), // lossy!
        ])
        .unwrap(),
    )
    .unwrap();
    let b2 = c.finish_batch().unwrap().unwrap();
    let r2 = sink.flush_batch("dbl_first", &b2).unwrap();
    // Only the 1 truly lossy value (2^53+1) is counted, NOT 2^53+2!
    assert_eq!(r2.lossy_widened_rows, vec![("x".to_owned(), 1)]);

    let got: Vec<(i64, i64)> = sink
        .conn()
        .prepare("SELECT id, x::BIGINT FROM dbl_first WHERE id >= 1 ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        got,
        vec![
            (1, 9_007_199_254_740_994),
            (2, 9_007_199_254_740_992),
        ]
    );

    // Order B (BIGINT first with both 2^53+2 and 2^53+1, then DOUBLE): also counts exactly 1!
    let mut c2 = TableCompactor::new("int_first", usize::MAX);
    c2.push_row_bytes(
        &encode_row_pairs(&[
            ("id", WireValue::Int(1)),
            ("x", WireValue::Int(9_007_199_254_740_994)),
        ])
        .unwrap(),
    )
    .unwrap();
    c2.push_row_bytes(
        &encode_row_pairs(&[
            ("id", WireValue::Int(2)),
            ("x", WireValue::Int(9_007_199_254_740_993)),
        ])
        .unwrap(),
    )
    .unwrap();
    let bi1 = c2.finish_batch().unwrap().unwrap();
    sink.flush_batch("int_first", &bi1).unwrap();

    c2.push_row_bytes(
        &encode_row_pairs(&[("id", WireValue::Int(3)), ("x", WireValue::Float(1.5))]).unwrap(),
    )
    .unwrap();
    let bi2 = c2.finish_batch().unwrap().unwrap();
    let ri2 = sink.flush_batch("int_first", &bi2).unwrap();
    assert_eq!(ri2.lossy_widened_rows, vec![("x".to_owned(), 1)]);

    println!("[E3/E15] exact loss detection verified in both arrival orders (count=1, excluding exact 9007199254740994)");
}

/// E2 & E11: Malformed frames do NOT abort the consumer or discard buffered rows, and a steady
/// stream of rejected rows/frames does NOT postpone the timeout flush of buffered valid rows.
#[test]
fn test_e2_and_e11_malformed_frames_and_busy_timeout_flush() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("busy_timeout.duckdb");
    let (tx, rx) = bounded::<Bytes>(256);
    let (flush_tx, flush_rx) = bounded::<(usize, Instant)>(8);

    let db_path_c = db_path.clone();
    let consumer = thread::spawn(move || {
        let mut sink = DuckDbSink::open(&db_path_c).unwrap();
        let cfg = ConsumerConfig {
            flush_threshold: 50_000,
            flush_timeout: Duration::from_millis(80),
        };
        let stats = run_single_table_consumer("t", &rx, &mut sink, cfg, |report| {
            let _ = flush_tx.send((report.rows_inserted, Instant::now()));
        })
        .unwrap();
        (sink, stats)
    });

    // Send 1 valid row, then immediately hammer the channel with malformed frames & duplicate-key rows!
    let start = Instant::now();
    let meta = FrameMetadata::new(1, 0, 1_700_000_000);
    tx.send(encode_frame_pairs("t", &meta, &[("id", WireValue::Int(42))]).unwrap())
        .unwrap();

    let bad_dup_frame = encode_frame_pairs(
        "t",
        &meta,
        &[("id", WireValue::Int(1)), ("id", WireValue::Int(2))],
    )
    .unwrap();
    let bad_hdr_frame = Bytes::from_static(b"bad");

    // Pump rejected traffic every 5ms until the timeout flush arrives (or 500ms cap).
    let mut flushed = None;
    let mut sent_bad = 0usize;
    while start.elapsed() < Duration::from_millis(500) {
        if let Ok(item) = flush_rx.try_recv() {
            flushed = Some(item);
            break;
        }
        let _ = tx.try_send(if sent_bad % 2 == 0 {
            bad_hdr_frame.clone()
        } else {
            bad_dup_frame.clone()
        });
        sent_bad += 1;
        thread::sleep(Duration::from_millis(5));
    }

    let (rows_flushed, flushed_at) =
        flushed.expect("valid row must flush via timeout even under continuous rejected traffic");
    let latency = flushed_at.duration_since(start);
    assert_eq!(rows_flushed, 1);
    assert!(
        latency < Duration::from_millis(400),
        "timeout flush latency {:?} exceeded 400ms bound (configured 80ms)",
        latency
    );

    drop(tx);
    let (sink, stats) = consumer.join().unwrap();
    assert_eq!(stats.rows_ingested, 1);
    assert!(stats.rows_rejected > 0);
    assert_eq!(stats.timeout_flushes, 1);

    let got: i64 = sink
        .conn()
        .query_row("SELECT id FROM t", [], |r| r.get(0))
        .unwrap();
    assert_eq!(got, 42);
    println!(
        "[E2/E11] valid row flushed in {:?} (80ms target) despite {} rejected frames/rows ({stats:?})",
        latency, stats.rows_rejected
    );
}

/// D2: Parity fuzz comparing Rust VARCHAR formatters against DuckDB `CAST(... AS VARCHAR)`.
/// Asserts 0 mismatches for blobs (20,002) and year 0001..=9999+ timestamps (102,012),
/// and pins the known mismatches on pre-year-1 BC timestamps and rare doubles (sign-bit NaNs
/// and 16-17 digit last-ulp ties).
#[test]
fn test_d2_varchar_formatter_parity_fuzz() {
    use duckdb::Connection;
    use p_opt_b_msgpack_compactor::{
        format_blob_duckdb, format_f64_duckdb, format_timestamp_micros_duckdb,
    };

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    let conn = Connection::open_in_memory().unwrap();

    // 1. Blobs: exact parity across 20,002 values including all 256 byte values.
    conn.execute_batch("CREATE TABLE fb (v BLOB)").unwrap();
    let mut rng_b = Rng(0x0bad_cafe_dead_beef);
    let mut b_vals: Vec<Vec<u8>> = vec![vec![], (0u8..=255).collect()];
    for _ in 0..20_000 {
        let len = (rng_b.next() % 24) as usize;
        b_vals.push((0..len).map(|_| rng_b.next() as u8).collect());
    }
    {
        let mut app = conn.appender("fb").unwrap();
        for v in &b_vals {
            app.append_row([v.as_slice()]).unwrap();
        }
        app.flush().unwrap();
    }
    let mut blob_bad = 0usize;
    {
        let mut stmt = conn.prepare("SELECT v, v::VARCHAR FROM fb").unwrap();
        let mut rows = stmt.query([]).unwrap();
        while let Some(r) = rows.next().unwrap() {
            let v: Vec<u8> = r.get(0).unwrap();
            let d: String = r.get(1).unwrap();
            if format_blob_duckdb(&v) != d {
                blob_bad += 1;
            }
        }
    }
    assert_eq!(blob_bad, 0, "blob formatter must match DuckDB 100%");

    // 2. Timestamps: exact parity for years 0001..=9999 and >= 10000; BC years (< 0001) differ.
    conn.execute_batch("CREATE TABLE ft (us BIGINT)").unwrap();
    let mut rng_t = Rng(0xfeed_beef_1234_5677);
    let lo: i64 = -62_135_596_800_000_000; // 0001-01-01 00:00:00
    let hi: i64 = 253_402_300_799_999_999; // 9999-12-31 23:59:59.999999
    let mut t_vals: Vec<i64> = vec![
        0,
        1,
        -1,
        999_999,
        1_000_000,
        -1_000_000,
        lo,
        hi,
        951_782_400_000_000,
        -86_400_000_000,
        1_700_000_000_123_456,
        1_700_000_000_100_000,
    ];
    for _ in 0..100_000 {
        let span = (hi - lo) as u64;
        t_vals.push(lo + (rng_t.next() % span) as i64);
    }
    for _ in 0..2_000 {
        t_vals.push(hi + (rng_t.next() % 1_000_000_000_000_000_000) as i64);
    }
    for _ in 0..2_000 {
        t_vals.push(lo - 1 - (rng_t.next() % 1_000_000_000_000_000_000) as i64);
    }
    {
        let mut app = conn.appender("ft").unwrap();
        for v in &t_vals {
            app.append_row([*v]).unwrap();
        }
        app.flush().unwrap();
    }
    let (mut ce_bad, mut bc_bad) = (0usize, 0usize);
    {
        let mut stmt = conn
            .prepare("SELECT us, try(make_timestamp(us)::VARCHAR) FROM ft")
            .unwrap();
        let mut rows = stmt.query([]).unwrap();
        while let Some(r) = rows.next().unwrap() {
            let us: i64 = r.get(0).unwrap();
            let d: Option<String> = r.get(1).unwrap();
            if let Some(d) = d {
                if format_timestamp_micros_duckdb(us) != d {
                    if us >= lo {
                        ce_bad += 1;
                    } else {
                        bc_bad += 1;
                    }
                }
            }
        }
    }
    assert_eq!(ce_bad, 0, "year >= 0001 timestamps must match DuckDB 100%");
    assert_eq!(bc_bad, 2_000, "all 2,000 BC timestamps differ due to '(BC)' formatting");

    // 3. Doubles: close, not exact (sign-bit NaNs and rare 16-17 digit ties differ).
    conn.execute_batch("CREATE TABLE ff (v DOUBLE)").unwrap();
    let mut rng_f = Rng(0x1234_5678_9abc_def1);
    let mut f_vals: Vec<f64> = vec![
        0.0,
        -0.0,
        1.0,
        -1.0,
        42.0,
        0.1,
        0.5,
        1e15,
        1e16,
        1e17,
        9.999_999_999_999_998e15,
        1e-4,
        1e-5,
        9.9999e-5,
        1.5e21,
        123_456_789_012_345_680.0,
        1e22,
        1e23,
        5e-324,
        f64::MAX,
        f64::MIN_POSITIVE,
        0.30000000000000004,
        1e100,
        1.7976931348623157e308,
        100000.0,
        1e7,
        12345678.9,
        0.001,
        0.0001234,
        2.5e-7,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    for _ in 0..60_000 {
        f_vals.push(f64::from_bits(rng_f.next()));
    }
    for _ in 0..60_000 {
        let m = (rng_f.next() % 2_000_000) as f64 - 1_000_000.0;
        let d = 10f64.powi((rng_f.next() % 9) as i32);
        f_vals.push(m / d);
    }
    for _ in 0..40_000 {
        let e = (rng_f.next() % 60) as i32 - 30;
        let m = (rng_f.next() % 100_000) as f64 / 1000.0;
        f_vals.push(m * 10f64.powi(e));
    }
    for _ in 0..40_000 {
        f_vals.push((rng_f.next() as i64 >> (rng_f.next() % 60)) as f64);
    }
    {
        let mut app = conn.appender("ff").unwrap();
        for v in &f_vals {
            app.append_row([*v]).unwrap();
        }
        app.flush().unwrap();
    }
    let (mut f_total, mut f_bad) = (0usize, 0usize);
    {
        let mut stmt = conn.prepare("SELECT v, v::VARCHAR FROM ff").unwrap();
        let mut rows = stmt.query([]).unwrap();
        while let Some(r) = rows.next().unwrap() {
            let v: f64 = r.get(0).unwrap();
            let d: String = r.get(1).unwrap();
            f_total += 1;
            if format_f64_duckdb(v) != d {
                f_bad += 1;
            }
        }
    }
    assert!(
        f_bad > 0 && f_bad < 200,
        "expected a small nonzero mismatch count for doubles (sign-bit NaNs + 16-17 digit ties), got {f_bad}"
    );
    println!(
        "[D2 fuzz] blobs: 0/{} mismatches | timestamps (year>=1): 0/102012, BC (<year 1): {bc_bad}/2000 | \
         doubles: {f_bad}/{f_total} ({:.3}%)",
        b_vals.len(),
        f_bad as f64 * 100.0 / f_total as f64
    );
}

/// D3 / E5 (pinned): A compactor-created `TIMESTAMP` column promotes to `VARCHAR` in-batch,
/// but is preserved (NOT rewritten to `VARCHAR`) across flushes because `TIMESTAMP` is outside
/// the 6 managed types (protecting user-declared `TIMESTAMP` columns like A6).
#[test]
fn test_d3_timestamp_in_batch_vs_cross_flush() {
    let mut sink = DuckDbSink::open_in_memory().unwrap();
    let mut row_ts = Vec::new();
    rmp::encode::write_map_len(&mut row_ts, 2).unwrap();
    rmp::encode::write_str(&mut row_ts, "id").unwrap();
    rmp::encode::write_sint(&mut row_ts, 0).unwrap();
    rmp::encode::write_str(&mut row_ts, "at").unwrap();
    row_ts.extend_from_slice(&[0xd6, 0xff, 0x65, 0x00, 0x00, 0x00]); // 2023-09-12 06:06:56

    let row_str =
        encode_row_pairs(&[("id", WireValue::Int(1)), ("at", WireValue::Str("yesterday"))])
            .unwrap();
    let row_iso = encode_row_pairs(&[
        ("id", WireValue::Int(2)),
        ("at", WireValue::Str("2026-01-01 00:00:00")),
    ])
    .unwrap();

    // In-batch: promotes TIMESTAMP -> VARCHAR holding both rows.
    let mut c_inb = TableCompactor::new("inb_ts", usize::MAX);
    c_inb.push_row_bytes(&row_ts).unwrap();
    c_inb.push_row_bytes(&row_str).unwrap();
    let b_inb = c_inb.finish_batch().unwrap().unwrap();
    sink.flush_batch("inb_ts", &b_inb).unwrap();
    let inb_rows: Vec<(i64, String)> = sink
        .conn()
        .prepare("SELECT id, \"at\" FROM inb_ts ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        inb_rows,
        vec![
            (0, "2023-09-12 06:06:56".to_owned()),
            (1, "yesterday".to_owned()),
        ]
    );

    // Cross-flush: flush 1 creates `at TIMESTAMP`; flush 2 with a valid ISO string + `"yesterday"`
    // fails DuckDB CAST and rolls back flush 2, preserving `at TIMESTAMP` and row 0.
    let mut c_xfl = TableCompactor::new("xfl_ts", usize::MAX);
    c_xfl.push_row_bytes(&row_ts).unwrap();
    let bx1 = c_xfl.finish_batch().unwrap().unwrap();
    sink.flush_batch("xfl_ts", &bx1).unwrap();

    c_xfl.push_row_bytes(&row_iso).unwrap();
    c_xfl.push_row_bytes(&row_str).unwrap();
    let bx2 = c_xfl.finish_batch().unwrap().unwrap();
    let err = sink.flush_batch("xfl_ts", &bx2).unwrap_err();
    assert!(err.to_string().contains("invalid timestamp"));

    let col_ty: String = sink
        .conn()
        .query_row(
            "SELECT data_type FROM information_schema.columns \
             WHERE table_name = 'xfl_ts' AND column_name = 'at'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let cnt: i64 = sink
        .conn()
        .query_row("SELECT COUNT(*) FROM xfl_ts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(col_ty, "TIMESTAMP");
    assert_eq!(cnt, 1);
    println!("[D3] pinned TIMESTAMP divergence: in-batch -> VARCHAR ({inb_rows:?}); cross-flush -> preserved TIMESTAMP, rejected '{err}'");
}

/// D4 (pinned): `DuckDbSink` decides whether to evolve a column by its DuckDB data type
/// (the 6 managed types), NOT by who created the table — so a user-made `BIGINT` column
/// receiving a string IS altered to `VARCHAR`.
#[test]
fn test_d4_user_table_managed_bigint_is_evolved() {
    let mut sink = DuckDbSink::open_in_memory().unwrap();
    sink.conn()
        .execute_batch(
            "CREATE TABLE orders (id BIGINT, qty BIGINT, note VARCHAR); \
             INSERT INTO orders VALUES (1, 5, 'x');",
        )
        .unwrap();

    let mut c = TableCompactor::new("orders", usize::MAX);
    c.push_row_bytes(
        &encode_row_pairs(&[("id", WireValue::Int(2)), ("qty", WireValue::Str("many"))]).unwrap(),
    )
    .unwrap();
    let batch = c.finish_batch().unwrap().unwrap();
    let report = sink.flush_batch("orders", &batch).unwrap();
    assert_eq!(
        report.altered_columns,
        vec![("qty".to_owned(), "BIGINT".to_owned(), "VARCHAR".to_owned())]
    );

    let qty_ty: String = sink
        .conn()
        .query_row(
            "SELECT data_type FROM information_schema.columns \
             WHERE table_name = 'orders' AND column_name = 'qty'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(qty_ty, "VARCHAR");
    println!("[D4] pinned: user-created BIGINT column `qty` evolved to VARCHAR on string input");
}

/// D5 (pinned): Inside `run_single_table_consumer`, a DuckDB flush failure (1 overflowing row
/// in a 6-row batch) rolls back all 6 rows, drops that batch, returns `Err`, and leaves
/// remaining queued frames unread in the channel (batch-level failure granularity).
#[test]
fn test_d5_consumer_flush_failure_drops_batch_and_stops() {
    let mut sink = DuckDbSink::open_in_memory().unwrap();
    sink.conn()
        .execute_batch("CREATE TABLE u (id INTEGER, small SMALLINT);")
        .unwrap();

    let (tx, rx) = bounded::<Bytes>(32);
    let meta = FrameMetadata::new(1, 0, 1_700_000_000);
    // 5 good rows + 1 overflow row = first batch of 6
    for i in 0..5i64 {
        tx.send(
            encode_frame_pairs("u", &meta, &[("id", WireValue::Int(i)), ("small", WireValue::Int(i))])
                .unwrap(),
        )
        .unwrap();
    }
    tx.send(
        encode_frame_pairs(
            "u",
            &meta,
            &[("id", WireValue::Int(5)), ("small", WireValue::Int(99_999))],
        )
        .unwrap(),
    )
    .unwrap();
    // 3 more good rows queued behind it
    for i in 6..9i64 {
        tx.send(
            encode_frame_pairs("u", &meta, &[("id", WireValue::Int(i)), ("small", WireValue::Int(i))])
                .unwrap(),
        )
        .unwrap();
    }
    drop(tx);

    let cfg = ConsumerConfig {
        flush_threshold: 6,
        flush_timeout: Duration::from_secs(5),
    };
    let err = run_single_table_consumer("u", &rx, &mut sink, cfg, |_| {}).unwrap_err();
    assert!(err.contains("out of range"));

    let cnt: i64 = sink
        .conn()
        .query_row("SELECT COUNT(*) FROM u", [], |r| r.get(0))
        .unwrap();
    assert_eq!(cnt, 0, "all 5 good rows in the failing batch were rolled back and dropped");
    assert_eq!(rx.len(), 3, "3 subsequent frames remained unread in the channel");
    println!("[D5] pinned consumer batch-granularity failure: 0 rows committed, 3 frames unread, err={err}");
}

/// E4 (pinned): Nested MessagePack arrays/maps serialized via `serde_json::Value` turn
/// non-finite floats into JSON `null` and keep only the last value for duplicate nested map keys.
#[test]
fn test_e4_nested_json_lossy_edges_pinned() {
    // {x: [NaN, +inf, -inf]}
    let mut buf1 = Vec::new();
    rmp::encode::write_map_len(&mut buf1, 1).unwrap();
    rmp::encode::write_str(&mut buf1, "x").unwrap();
    rmp::encode::write_array_len(&mut buf1, 3).unwrap();
    rmp::encode::write_f64(&mut buf1, f64::NAN).unwrap();
    rmp::encode::write_f64(&mut buf1, f64::INFINITY).unwrap();
    rmp::encode::write_f64(&mut buf1, f64::NEG_INFINITY).unwrap();

    let r1 = BorrowedRow::from_slice(&buf1).unwrap();
    assert_eq!(
        r1.fields,
        vec![(
            "x",
            p_opt_b_msgpack_compactor::BorrowedValue::NestedJson("[null,null,null]".to_owned())
        )]
    );

    // {x: {k: 1, k: 2}}
    let mut buf2 = Vec::new();
    rmp::encode::write_map_len(&mut buf2, 1).unwrap();
    rmp::encode::write_str(&mut buf2, "x").unwrap();
    rmp::encode::write_map_len(&mut buf2, 2).unwrap();
    rmp::encode::write_str(&mut buf2, "k").unwrap();
    rmp::encode::write_sint(&mut buf2, 1).unwrap();
    rmp::encode::write_str(&mut buf2, "k").unwrap();
    rmp::encode::write_sint(&mut buf2, 2).unwrap();

    let r2 = BorrowedRow::from_slice(&buf2).unwrap();
    assert_eq!(
        r2.fields,
        vec![(
            "x",
            p_opt_b_msgpack_compactor::BorrowedValue::NestedJson("{\"k\":2}".to_owned())
        )]
    );
    println!("[E4] pinned nested JSON limits: non-finite floats -> [null,null,null], duplicate nested key -> last-wins");
}

/// E6 (pinned): A chained promotion (`Int64 -> Float64 -> VARCHAR`) depends on where the flush
/// boundary falls: one batch turns `42 -> 42.0 -> "42.0"` and `9007199254740993 -> "9007199254740992.0"`,
/// whereas flushing after row 0 lets DuckDB cast `BIGINT` directly to `"42"` and `"9007199254740993"`.
#[test]
fn test_e6_chained_promotion_boundary_dependence_pinned() {
    let mut sink = DuckDbSink::open_in_memory().unwrap();
    let r0 = encode_row_pairs(&[
        ("id", WireValue::Int(0)),
        ("x", WireValue::Int(42)),
        ("y", WireValue::Int(9_007_199_254_740_993)),
    ])
    .unwrap();
    let r1 = encode_row_pairs(&[
        ("id", WireValue::Int(1)),
        ("x", WireValue::Float(1.5)),
        ("y", WireValue::Float(1.5)),
    ])
    .unwrap();
    let r2 = encode_row_pairs(&[
        ("id", WireValue::Int(2)),
        ("x", WireValue::Str("s")),
        ("y", WireValue::Str("s")),
    ])
    .unwrap();

    // One batch
    let mut c1 = TableCompactor::new("one", usize::MAX);
    c1.push_row_bytes(&r0).unwrap();
    c1.push_row_bytes(&r1).unwrap();
    c1.push_row_bytes(&r2).unwrap();
    let b1 = c1.finish_batch().unwrap().unwrap();
    sink.flush_batch("one", &b1).unwrap();

    // Flush after row 0
    let mut c2 = TableCompactor::new("two", usize::MAX);
    c2.push_row_bytes(&r0).unwrap();
    let b2a = c2.finish_batch().unwrap().unwrap();
    sink.flush_batch("two", &b2a).unwrap();
    c2.push_row_bytes(&r1).unwrap();
    c2.push_row_bytes(&r2).unwrap();
    let b2b = c2.finish_batch().unwrap().unwrap();
    sink.flush_batch("two", &b2b).unwrap();

    let one0: (String, String) = sink
        .conn()
        .query_row("SELECT x, y FROM one WHERE id = 0", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    let two0: (String, String) = sink
        .conn()
        .query_row("SELECT x, y FROM two WHERE id = 0", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();

    assert_eq!(one0, ("42.0".to_owned(), "9007199254740992.0".to_owned()));
    assert_eq!(two0, ("42".to_owned(), "9007199254740993".to_owned()));
    println!("[E6] pinned chained promotion boundary dependence: one-batch={one0:?} vs two-flush={two0:?}");
}

/// E12 (pinned): MessagePack timestamp96 boundary values:
/// - `sec = 9_223_372_036_854, nsec = 775_807_000` -> `i64::MAX` micros, which DuckDB reads as `infinity`.
/// - `sec = -9_223_372_036_855, nsec = 224_194_000` -> intermediate `checked_mul` underflows and falls back to `Ext`.
#[test]
fn test_e12_timestamp96_boundary_values_pinned() {
    use p_opt_b_msgpack_compactor::BorrowedValue;

    // Boundary 1: maps to i64::MAX microseconds -> DuckDB TIMESTAMP renders as "infinity".
    let mut b_max = vec![0x81, 0xa1, b't', 0xc7, 12, 0xff];
    b_max.extend_from_slice(&775_807_000u32.to_be_bytes());
    b_max.extend_from_slice(&9_223_372_036_854i64.to_be_bytes());
    let row_max = BorrowedRow::from_slice(&b_max).unwrap();
    assert_eq!(row_max.fields, vec![("t", BorrowedValue::TimestampMicros(i64::MAX))]);

    let mut c = TableCompactor::new("ts_edge", usize::MAX);
    c.push_row_bytes(&b_max).unwrap();
    let batch = c.finish_batch().unwrap().unwrap();
    let mut sink = DuckDbSink::open_in_memory().unwrap();
    sink.flush_batch("ts_edge", &batch).unwrap();
    let rendered: String = sink
        .conn()
        .query_row("SELECT t::VARCHAR FROM ts_edge", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rendered, "infinity");

    // Boundary 2: intermediate sec * 1_000_000 underflows i64 before adding nsec/1000,
    // so decoder falls back to unknown `Ext { tag: -1, .. }`.
    let mut b_min = vec![0x81, 0xa1, b't', 0xc7, 12, 0xff];
    b_min.extend_from_slice(&224_194_000u32.to_be_bytes());
    b_min.extend_from_slice(&(-9_223_372_036_855i64).to_be_bytes());
    let row_min = BorrowedRow::from_slice(&b_min).unwrap();
    assert!(matches!(
        row_min.fields.as_slice(),
        [("t", BorrowedValue::Ext { tag: -1, data })] if data.len() == 12
    ));
    println!("[E12] pinned timestamp96 boundaries: i64::MAX us -> DuckDB '{rendered}', underflow -> Ext(-1)");
}
