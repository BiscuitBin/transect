//! End-to-end DuckDB coalesced ingestion tests:
//! - `test_duckdb_coalesced_ingestion`: 100,000 rows in 2 x 50,000-row transactions (prompt).
//! - `test_duckdb_coalesced_ingestion_2m_steady_state`: 2,000,000 rows in 40 x 50,000-row
//!   transactions for steady-state throughput (R10).
//! - `test_duckdb_appender_malformed_mid_batch_clean_skip`: malformed col 4 mid-batch recovery (M6).

use bytes::{Bytes, BytesMut};
use crossbeam_channel::bounded;
use duckdb::types::ValueRef;
use duckdb::Connection;
use p_opt_c_rowtape::{HEADER_LEN, RowTapeBuilder, RowTapeView, TapeValue, append_row_tape};
use std::thread;
use std::time::Instant;
use tempfile::tempdir;

#[derive(Debug, Default)]
struct ProducerAggregates {
    row_count: i64,
    row_id_sum: i128,
    true_count: i64,
    null_flag_count: i64,
    score_sum: f64,
    amount_sum: i128,
    non_null_tag_count: i64,
    total_blob_bytes: i64,
    total_label_bytes: i64,
    min_ts_us: i64,
    max_ts_us: i64,
    total_wire_bytes: u64,
}

fn run_coalesced_ingestion(total_rows: usize, tx_batch_size: usize, banner: &str) {
    const CHANNEL_CAP: usize = 4096;
    const SCHEMA_ID: u32 = 101;
    const COL_COUNT: u16 = 8;

    let tmp_dir = tempdir().expect("create tempdir");
    let db_path = tmp_dir.path().join("rowtape_ingest.duckdb");

    // Verify zero-copy borrowing into `duckdb::types::ValueRef` on a sample frame first.
    {
        let mut sample_buf = BytesMut::with_capacity(256);
        let mut b =
            RowTapeBuilder::positional_in_bytes_mut(&mut sample_buf, SCHEMA_ID, 3, b"m").unwrap();
        b.put_str("borrowed-text-slice").unwrap();
        b.put_bytes(&[0xde, 0xad, 0xbe, 0xef]).unwrap();
        b.put_timestamp_us(1_700_000_000_000_000).unwrap();
        b.finish().unwrap();

        let frame = sample_buf.split().freeze();
        let range = frame.as_ptr_range();
        let view = RowTapeView::parse(&frame).unwrap();

        match view.column(0).unwrap().to_duckdb_value_ref() {
            ValueRef::Text(bytes) => {
                assert_eq!(bytes, b"borrowed-text-slice");
                assert!(
                    range.contains(&bytes.as_ptr()),
                    "ValueRef::Text must borrow directly from RowTape frame memory"
                );
            }
            other => panic!("expected ValueRef::Text, got {other:?}"),
        }
        match view.column(1).unwrap().to_duckdb_value_ref() {
            ValueRef::Blob(bytes) => {
                assert_eq!(bytes, &[0xde, 0xad, 0xbe, 0xef]);
                assert!(
                    range.contains(&bytes.as_ptr()),
                    "ValueRef::Blob must borrow directly from RowTape frame memory"
                );
            }
            other => panic!("expected ValueRef::Blob, got {other:?}"),
        }
    }

    let (tx, rx) = bounded::<Bytes>(CHANNEL_CAP);
    let db_path_writer = db_path.clone();

    let start = Instant::now();

    let consumer = thread::spawn(move || -> (usize, usize) {
        let mut conn = Connection::open(&db_path_writer).expect("open on-disk duckdb");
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
        .expect("create events table");

        let mut rows_written: usize = 0;
        let mut tx_count: usize = 0;

        loop {
            let first = match rx.recv() {
                Ok(frame) => frame,
                Err(_) => break,
            };

            let db_tx = conn.transaction().expect("begin duckdb transaction");
            let mut app = db_tx.appender("events").expect("create appender");
            let mut batch_rows: usize = 0;

            {
                let view = RowTapeView::parse(&first).expect("parse frame");
                append_row_tape(&mut app, &view).expect("append_row first");
                batch_rows += 1;
                rows_written += 1;
            }

            while batch_rows < tx_batch_size {
                match rx.recv() {
                    Ok(frame) => {
                        let view = RowTapeView::parse(&frame).expect("parse frame");
                        append_row_tape(&mut app, &view).expect("append_row");
                        batch_rows += 1;
                        rows_written += 1;
                    }
                    Err(_) => break,
                }
            }

            app.flush().expect("flush appender before commit");
            drop(app);
            db_tx.commit().expect("commit transaction");
            tx_count += 1;
        }

        (rows_written, tx_count)
    });

    let label_pool = [
        "event-alpha",
        "event-beta-🚀",
        "event-gamma-日本語",
        "event-delta-metrics-ok",
    ];
    let tag_pool = ["prod", "staging", "canary"];
    let blob_pool: [&[u8]; 4] = [
        &[0x01, 0x02, 0x03, 0x04],
        &[0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff],
        &[],
        &[0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80],
    ];

    let mut agg = ProducerAggregates {
        min_ts_us: i64::MAX,
        max_ts_us: i64::MIN,
        ..Default::default()
    };

    let mut slab = BytesMut::with_capacity(64 * 1024);

    for i in 0..total_rows {
        let row_id = (i as i64) + 1;
        let flag = match i % 5 {
            0 | 1 => Some(true),
            2 | 3 => Some(false),
            _ => None,
        };
        let score = ((i % 400) as f64) * 0.25;
        let ts_us = 1_700_000_000_000_000i64 + (i as i64) * 500;
        let label = label_pool[i % label_pool.len()];
        let blob = blob_pool[i % blob_pool.len()];
        let tag_opt = if i % 4 == 0 {
            None
        } else {
            Some(tag_pool[i % tag_pool.len()])
        };
        let amount = ((i as i64) % 997) - 500;

        agg.row_count += 1;
        agg.row_id_sum += i128::from(row_id);
        match flag {
            Some(true) => agg.true_count += 1,
            None => agg.null_flag_count += 1,
            Some(false) => {}
        }
        agg.score_sum += score;
        agg.amount_sum += i128::from(amount);
        if tag_opt.is_some() {
            agg.non_null_tag_count += 1;
        }
        agg.total_blob_bytes += blob.len() as i64;
        agg.total_label_bytes += label.len() as i64;
        agg.min_ts_us = agg.min_ts_us.min(ts_us);
        agg.max_ts_us = agg.max_ts_us.max(ts_us);

        if slab.capacity() < 512 {
            slab = BytesMut::with_capacity(64 * 1024);
        }

        let mut b = RowTapeBuilder::positional_in_bytes_mut(
            &mut slab,
            SCHEMA_ID,
            COL_COUNT,
            b"src=prod",
        )
        .unwrap();
        b.put_i64(row_id).unwrap();
        match flag {
            Some(v) => b.put_bool(v).unwrap(),
            None => b.put_null().unwrap(),
        }
        b.put_f64(score).unwrap();
        b.put_timestamp_us(ts_us).unwrap();
        b.put_str(label).unwrap();
        b.put_bytes(blob).unwrap();
        match tag_opt {
            Some(t) => b.put_str(t).unwrap(),
            None => b.put_null().unwrap(),
        }
        b.put_i64(amount).unwrap();
        let frame_len = b.finish().unwrap();
        agg.total_wire_bytes += frame_len as u64;

        let frozen: Bytes = slab.split().freeze();
        tx.send(frozen).expect("send RowTape frame");
    }

    drop(tx);
    let (rows_written, tx_count) = consumer.join().expect("join DuckDB writer thread");
    let elapsed = start.elapsed();

    assert_eq!(rows_written, total_rows);
    assert_eq!(tx_count, total_rows.div_ceil(tx_batch_size));

    let verify_conn = Connection::open(&db_path).expect("reopen on-disk duckdb");
    let (
        sql_count,
        sql_row_id_sum,
        sql_true_count,
        sql_null_flag_count,
        sql_score_sum,
        sql_amount_sum,
        sql_non_null_tag_count,
        sql_blob_bytes,
        sql_label_bytes,
        sql_min_ts_us,
        sql_max_ts_us,
    ): (i64, i128, i64, i64, f64, i128, i64, i64, i64, i64, i64) = verify_conn
        .query_row(
            "SELECT
                COUNT(*),
                CAST(SUM(row_id) AS HUGEINT),
                COUNT(*) FILTER (WHERE flag = TRUE),
                COUNT(*) FILTER (WHERE flag IS NULL),
                SUM(score),
                CAST(SUM(amount) AS HUGEINT),
                COUNT(tag_opt),
                CAST(SUM(octet_length(payload)) AS BIGINT),
                CAST(SUM(strlen(label)) AS BIGINT),
                MIN(epoch_us(ts)),
                MAX(epoch_us(ts))
             FROM events",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                    row.get(9)?,
                    row.get(10)?,
                ))
            },
        )
        .expect("query aggregates from DuckDB");

    assert_eq!(sql_count, agg.row_count);
    assert_eq!(sql_row_id_sum, agg.row_id_sum);
    assert_eq!(sql_true_count, agg.true_count);
    assert_eq!(sql_null_flag_count, agg.null_flag_count);
    assert_eq!(sql_score_sum.to_bits(), agg.score_sum.to_bits());
    assert_eq!(sql_amount_sum, agg.amount_sum);
    assert_eq!(sql_non_null_tag_count, agg.non_null_tag_count);
    assert_eq!(sql_blob_bytes, agg.total_blob_bytes);
    assert_eq!(sql_label_bytes, agg.total_label_bytes);
    assert_eq!(sql_min_ts_us, agg.min_ts_us);
    assert_eq!(sql_max_ts_us, agg.max_ts_us);

    // Spot-check both an empty-blob Unicode row (row_id=3) and a non-empty-blob row (row_id=2).
    let (s_label_3, s_blob_3): (String, Vec<u8>) = verify_conn
        .query_row(
            "SELECT label, payload FROM events WHERE row_id = 3",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(s_label_3, "event-gamma-日本語");
    assert!(s_blob_3.is_empty());

    let (s_label_2, s_blob_2): (String, Vec<u8>) = verify_conn
        .query_row(
            "SELECT label, payload FROM events WHERE row_id = 2",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(s_label_2, "event-beta-🚀");
    assert_eq!(s_blob_2, &[0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]);

    assert_eq!(
        TapeValue::TimestampUs(agg.min_ts_us).to_duckdb_value_ref(),
        ValueRef::Timestamp(duckdb::types::TimeUnit::Microsecond, agg.min_ts_us)
    );

    let db_file_size = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
    let secs = elapsed.as_secs_f64();
    let rows_per_sec = total_rows as f64 / secs;
    let wire_mb_per_sec = (agg.total_wire_bytes as f64 / (1024.0 * 1024.0)) / secs;

    println!("\n=== {banner} ===");
    println!(
        "Rows ingested: {total_rows} across {tx_count} transactions ({tx_batch_size} rows/tx) via bounded channel (cap={CHANNEL_CAP})"
    );
    println!(
        "Wire bytes sent: {} bytes ({:.2} B/row)",
        agg.total_wire_bytes,
        agg.total_wire_bytes as f64 / total_rows as f64
    );
    println!("On-disk .duckdb size: {db_file_size} bytes");
    println!(
        "End-to-end ({total_rows} rows): wall={secs:.3} s | Throughput: {rows_per_sec:.0} rows/sec ({wire_mb_per_sec:.2} MiB/sec wire)"
    );
}

#[test]
fn test_duckdb_coalesced_ingestion() {
    run_coalesced_ingestion(100_000, 50_000, "test_duckdb_coalesced_ingestion (100k rows)");
}

/// R10: Steady-state 2,000,000-row ingestion run across 40 x 50,000-row transactions so
/// startup overhead is amortized out of the throughput figure.
#[test]
fn test_duckdb_coalesced_ingestion_2m_steady_state() {
    run_coalesced_ingestion(
        2_000_000,
        50_000,
        "test_duckdb_coalesced_ingestion_2m_steady_state (2M rows, R10)",
    );
}

/// M6: Feeds a lazily-parsed frame whose column 4 is invalid UTF-8 between good frames on the
/// same DuckDB `Appender`, verifying DuckDB cleanly skips the malformed row.
#[test]
fn test_duckdb_appender_malformed_mid_batch_clean_skip() {
    fn encode_event_row(buf: &mut Vec<u8>, row_id: i64, label: &str) {
        let mut b = RowTapeBuilder::positional_in_vec(buf, 101, 8, b"m6").unwrap();
        b.put_i64(row_id).unwrap();
        b.put_bool(row_id % 2 == 0).unwrap();
        b.put_f64(row_id as f64 * 0.5).unwrap();
        b.put_timestamp_us(1_700_000_000_000_000 + row_id).unwrap();
        b.put_str(label).unwrap();
        b.put_bytes(&[0x01, 0x02]).unwrap();
        b.put_str("ok").unwrap();
        b.put_i64(row_id * 10).unwrap();
        b.finish().unwrap();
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

    let mut scratch = Vec::with_capacity(512);
    let tx = conn.transaction().expect("begin tx");
    let mut app = tx.appender("events").expect("create appender");

    for id in 1..=3 {
        encode_event_row(&mut scratch, id, &format!("good-{id}"));
        let view = RowTapeView::parse(&scratch).unwrap();
        append_row_tape(&mut app, &view).expect("good pre-row must append");
    }

    encode_event_row(&mut scratch, 4, "bad-utf8-row");
    let offsets_start = HEADER_LEN + 2 + 8;
    let payload_start = offsets_start + 8 * 4;
    let col4_off = u32::from_le_bytes(
        scratch[offsets_start + 4 * 4..offsets_start + 5 * 4]
            .try_into()
            .unwrap(),
    ) as usize;
    scratch[payload_start + col4_off + 4] = 0xFF;
    scratch[payload_start + col4_off + 5] = 0xFE;

    let bad_view = RowTapeView::parse(&scratch).expect("lazy parse succeeds on invalid UTF-8");
    let err = append_row_tape(&mut app, &bad_view).expect_err("malformed col 4 must fail append");

    for id in 5..=7 {
        encode_event_row(&mut scratch, id, &format!("good-{id}"));
        let view = RowTapeView::parse(&scratch).unwrap();
        append_row_tape(&mut app, &view).expect("good post-row must append cleanly");
    }

    app.flush().expect("flush appender cleanly");
    drop(app);
    tx.commit().expect("commit cleanly");

    let mut stmt = conn
        .prepare("SELECT row_id, flag, score, label, amount FROM events ORDER BY row_id")
        .unwrap();
    let rows: Vec<(i64, bool, f64, String, i64)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();

    assert_eq!(rows.len(), 6, "expected exactly 6 good rows (row 4 cleanly skipped)");
    let expected_ids = [1i64, 2, 3, 5, 6, 7];
    for (row, &exp_id) in rows.iter().zip(&expected_ids) {
        assert_eq!(row.0, exp_id);
        assert_eq!(row.1, exp_id % 2 == 0);
        assert_eq!(row.2, exp_id as f64 * 0.5);
        assert_eq!(row.3, format!("good-{exp_id}"));
        assert_eq!(row.4, exp_id * 10);
    }

    println!("\n=== test_duckdb_appender_malformed_mid_batch_clean_skip (M6) ===");
    println!("Malformed row 4 error returned: {err}");
    println!(
        "Result after flush + commit: clean skip confirmed; persisted row_ids={expected_ids:?} (0 shifted/partial rows)"
    );
}
