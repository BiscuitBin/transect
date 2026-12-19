//! End-to-end DuckDB coalesced ingestion test:
//! 100,000 `RowTape` frames streamed over a bounded `crossbeam-channel` into a DuckDB writer
//! thread using `Appender::append_row` inside 50,000-row transactions to an on-disk `.duckdb` file.

use bytes::{Bytes, BytesMut};
use crossbeam_channel::bounded;
use duckdb::types::ValueRef;
use duckdb::Connection;
use p_opt_c_rowtape::{RowTapeBuilder, RowTapeView, TapeValue, append_row_tape};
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

#[test]
fn test_duckdb_coalesced_ingestion() {
    const TOTAL_ROWS: usize = 100_000;
    const TX_BATCH_SIZE: usize = 50_000;
    const CHANNEL_CAP: usize = 4096;
    const SCHEMA_ID: u32 = 101;
    const COL_COUNT: u16 = 8;

    let tmp_dir = tempdir().expect("create tempdir");
    let db_path = tmp_dir.path().join("rowtape_ingest.duckdb");

    // Verify zero-copy borrowing into `duckdb::types::ValueRef` on a sample frame first.
    {
        let mut sample_buf = BytesMut::with_capacity(256);
        let mut b = RowTapeBuilder::positional_in_bytes_mut(&mut sample_buf, SCHEMA_ID, 3, b"m")
            .unwrap();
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
            // Pull first frame of the next transaction batch; exit if channel closed.
            let first = match rx.recv() {
                Ok(frame) => frame,
                Err(_) => break,
            };

            let db_tx = conn.transaction().expect("begin duckdb transaction");
            let mut app = db_tx.appender("events").expect("create appender");
            let mut batch_rows: usize = 0;

            // Append first frame of batch.
            {
                let view = RowTapeView::parse(&first).expect("parse frame");
                append_row_tape(&mut app, &view).expect("append_row first");
                batch_rows += 1;
                rows_written += 1;
            }

            // Append remaining frames up to TX_BATCH_SIZE.
            while batch_rows < TX_BATCH_SIZE {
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
            db_tx.commit().expect("commit 50k-row transaction");
            tx_count += 1;
        }

        (rows_written, tx_count)
    });

    // Producer side: stream 100,000 RowTape frames and independently compute exact aggregates.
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

    // Allocate a reusable BytesMut slab; splitting frames off amortizes heap allocations.
    let mut slab = BytesMut::with_capacity(64 * 1024);

    for i in 0..TOTAL_ROWS {
        let row_id = (i as i64) + 1;
        let flag = match i % 5 {
            0 | 1 => Some(true),
            2 | 3 => Some(false),
            _ => None,
        };
        // Exact dyadic quarters (0.00, 0.25, 0.50, ...) so floating-point SUM has zero drift.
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

        // Producer-side independent aggregation.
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

        // Encode directly into BytesMut without constructing intermediate Rust Vec<Value>.
        let mut frame_buf = slab.split();
        let mut b = RowTapeBuilder::positional_in_bytes_mut(
            &mut frame_buf,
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

        let frozen: Bytes = frame_buf.freeze();
        tx.send(frozen).expect("send RowTape frame");

        if slab.capacity() < 512 {
            slab = BytesMut::with_capacity(64 * 1024);
        }
    }

    drop(tx);
    let (rows_written, tx_count) = consumer.join().expect("join DuckDB writer thread");
    let elapsed = start.elapsed();

    assert_eq!(rows_written, TOTAL_ROWS);
    assert_eq!(tx_count, TOTAL_ROWS / TX_BATCH_SIZE);

    // Re-open the on-disk `.duckdb` file from scratch to verify durable persistence and aggregates.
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
                CAST(SUM(octet_length(label)) AS BIGINT),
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

    // Spot-check an individual row round-tripped through DuckDB for exact column values.
    let (s_label, s_blob): (String, Vec<u8>) = verify_conn
        .query_row(
            "SELECT label, payload FROM events WHERE row_id = 3",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(s_label, "event-gamma-日本語");
    assert!(s_blob.is_empty());

    // Ensure `TapeValue` is exercised with borrowed ValueRef assertions as well.
    assert_eq!(
        TapeValue::TimestampUs(agg.min_ts_us).to_duckdb_value_ref(),
        ValueRef::Timestamp(duckdb::types::TimeUnit::Microsecond, agg.min_ts_us)
    );

    let db_file_size = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
    let secs = elapsed.as_secs_f64();
    let rows_per_sec = TOTAL_ROWS as f64 / secs;
    let wire_mb_per_sec = (agg.total_wire_bytes as f64 / (1024.0 * 1024.0)) / secs;

    println!("\n=== test_duckdb_coalesced_ingestion ===");
    println!(
        "Rows ingested: {TOTAL_ROWS} across {tx_count} transactions ({TX_BATCH_SIZE} rows/tx) via bounded channel (cap={CHANNEL_CAP})"
    );
    println!(
        "Wire bytes sent: {} bytes ({:.2} B/row)",
        agg.total_wire_bytes,
        agg.total_wire_bytes as f64 / TOTAL_ROWS as f64
    );
    println!("On-disk .duckdb size: {db_file_size} bytes");
    println!(
        "End-to-end wall time: {:.3} s | Throughput: {:.0} rows/sec ({:.2} MiB/sec wire)",
        secs, rows_per_sec, wire_mb_per_sec
    );
}
