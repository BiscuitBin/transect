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
