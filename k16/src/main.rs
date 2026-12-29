use duckdb::vtab::arrow::{ArrowBatchRegistration, ArrowVTab};
use duckdb::Connection;
use k16::{DynamicBatchBuilder, IngestError, batch_logical_bytes};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

// ============================================================================
// Deterministic PRNG, statistics, and RAII temp DB directory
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

struct Stats {
    min: f64,
    q1: f64,
    median: f64,
    q3: f64,
    max: f64,
    iqr: f64,
}

fn percentile_sorted(s: &[f64], p: f64) -> f64 {
    let n = s.len();
    if n == 1 {
        return s[0];
    }
    let idx = p * (n - 1) as f64;
    let lo = idx.floor() as usize;
    let hi = idx.ceil() as usize;
    let frac = idx - lo as f64;
    s[lo] * (1.0 - frac) + s[hi] * frac
}

fn stats_f64(vals: &[f64]) -> Stats {
    let mut s = vals.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let min = s[0];
    let max = s[s.len() - 1];
    let q1 = percentile_sorted(&s, 0.25);
    let median = percentile_sorted(&s, 0.50);
    let q3 = percentile_sorted(&s, 0.75);
    Stats {
        min,
        q1,
        median,
        q3,
        max,
        iqr: q3 - q1,
    }
}

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDbDir {
    dir: PathBuf,
    db_path: PathBuf,
}

impl TempDbDir {
    fn new(tag: &str) -> Self {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("k16_{tag}_{pid}_{seq}"));
        std::fs::create_dir_all(&dir).expect("create temp db dir");
        let db_path = dir.join("bench.duckdb");
        Self { dir, db_path }
    }
}

impl Drop for TempDbDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

// ============================================================================
// Part A: Throughput (100,000 rows, two 50,000-row batches -> DuckDB BY NAME)
// ============================================================================

#[derive(Serialize)]
struct PartARow<'a> {
    event_id: i64,
    ts_us: i64,
    user_id: i64,
    event_type: &'a str,
    region: &'a str,
    path: &'a str,
    status: i64,
    latency_ms: f64,
    ok: bool,
    bytes_out: i64,
}

struct PartAGroundTruth {
    row_count: i64,
    sum_event_id: i64,
    sum_bytes_out: i64,
    sum_status: i64,
    ok_true_count: i64,
    distinct_paths: i64,
}

fn generate_part_a_rows(num_rows: usize) -> (Vec<Vec<u8>>, PartAGroundTruth, f64) {
    const EVENT_TYPES: [&str; 8] = [
        "click",
        "purchase",
        "pageview",
        "checkout",
        "login",
        "logout",
        "search",
        "heartbeat",
    ];
    const REGIONS: [&str; 8] = [
        "us-east-1",
        "us-west-2",
        "eu-west-1",
        "eu-north-1",
        "ap-south-1",
        "ap-east-1",
        "ca-cent-1",
        "sa-east-1",
    ];
    const STATUSES: [i64; 6] = [200, 201, 204, 400, 404, 500];

    // Exactly 10,000 distinct paths of length 8..11 chars
    let paths: Vec<String> = (0..10_000)
        .map(|i| match i % 3 {
            0 => format!("/p/{i:05}"),      // 8 chars
            1 => format!("/api/v1/{i:04}"), // 12 chars (or 11)
            _ => format!("/item/{i:05}"),   // 11 chars
        })
        .collect();

    let mut rng = SplitMix64::new(0x16_A001);
    let mut encoded = Vec::with_capacity(num_rows);
    let mut total_bytes = 0usize;

    let mut sum_event_id: i64 = 0;
    let mut sum_bytes_out: i64 = 0;
    let mut sum_status: i64 = 0;
    let mut ok_true_count: i64 = 0;

    // Ensure every one of the 10,000 distinct paths appears (10 times each, shuffled).
    let mut path_indices: Vec<usize> = (0..num_rows).map(|i| i % 10_000).collect();
    for i in (1..num_rows).rev() {
        let j = rng.next_usize(i + 1);
        path_indices.swap(i, j);
    }

    for i in 0..num_rows {
        let event_id = (i as i64) + 1;
        let ts_us = 1_735_430_000_000_000i64 + (i as i64) * 100;
        let user_id = (rng.next_u64() % 1_000_000) as i64 + 1;
        let event_type = EVENT_TYPES[rng.next_usize(EVENT_TYPES.len())];
        let region = REGIONS[rng.next_usize(REGIONS.len())];
        let path = &paths[path_indices[i]];
        let status = STATUSES[rng.next_usize(STATUSES.len())];
        let latency_ms = ((rng.next_u64() % 50_000) as f64) * 0.01;
        let ok = status < 400;
        let bytes_out = (rng.next_u64() % 65_536) as i64 + 64;

        sum_event_id += event_id;
        sum_bytes_out += bytes_out;
        sum_status += status;
        if ok {
            ok_true_count += 1;
        }

        let row = PartARow {
            event_id,
            ts_us,
            user_id,
            event_type,
            region,
            path,
            status,
            latency_ms,
            ok,
            bytes_out,
        };
        let buf = rmp_serde::to_vec_named(&row).expect("encode part A row");
        total_bytes += buf.len();
        encoded.push(buf);
    }

    let mean_bytes = total_bytes as f64 / num_rows as f64;
    let gt = PartAGroundTruth {
        row_count: num_rows as i64,
        sum_event_id,
        sum_bytes_out,
        sum_status,
        ok_true_count,
        distinct_paths: 10_000,
    };
    (encoded, gt, mean_bytes)
}

fn run_part_a(num_runs: usize) {
    println!("=== PART A: THROUGHPUT ===");
    let num_rows = 100_000usize;
    let batch_size = 50_000usize;
    let (encoded_rows, gt, mean_bytes) = generate_part_a_rows(num_rows);
    println!(
        "part_a_meta: rows={} batch_size={} runs={} mean_encoded_bytes={:.3}",
        num_rows, batch_size, num_runs, mean_bytes
    );

    // Positive validation control: whole-row check must reject bad row with zero partial mutation
    {
        let mut b = DynamicBatchBuilder::new();
        for r in &encoded_rows[..10] {
            b.push_msgpack_row(r).unwrap();
        }
        // Build a row with 5 valid keys, then key 6 ("status") as a string instead of integer
        let mut bad_row = Vec::new();
        rmp::encode::write_map_len(&mut bad_row, 7).unwrap();
        rmp::encode::write_str(&mut bad_row, "event_id").unwrap();
        rmp::encode::write_sint(&mut bad_row, 999_999).unwrap();
        rmp::encode::write_str(&mut bad_row, "ts_us").unwrap();
        rmp::encode::write_sint(&mut bad_row, 123).unwrap();
        rmp::encode::write_str(&mut bad_row, "user_id").unwrap();
        rmp::encode::write_sint(&mut bad_row, 456).unwrap();
        rmp::encode::write_str(&mut bad_row, "event_type").unwrap();
        rmp::encode::write_str(&mut bad_row, "click").unwrap();
        rmp::encode::write_str(&mut bad_row, "region").unwrap();
        rmp::encode::write_str(&mut bad_row, "us-east-1").unwrap();
        rmp::encode::write_str(&mut bad_row, "status").unwrap();
        rmp::encode::write_str(&mut bad_row, "not-an-int").unwrap();
        rmp::encode::write_str(&mut bad_row, "ok").unwrap();
        rmp::encode::write_bool(&mut bad_row, true).unwrap();

        let err = b.push_msgpack_row(&bad_row).unwrap_err();
        let all_len_10 = b.column_lengths().iter().all(|(_, len)| *len == 10);
        assert!(matches!(err, IngestError::TypeMismatch { .. }));
        assert_eq!(b.row_count(), 10);
        assert!(all_len_10);
        println!(
            "control_a_pos_whole_row_check: rejected=true row_count_after={} all_cols_len_10={} err={:?}",
            b.row_count(),
            all_len_10,
            err.to_string()
        );
    }

    // Absent-DB control: decode + build two 50,000-row Arrow batches without DuckDB
    {
        let mut decode_rps = Vec::with_capacity(5);
        for run in 1..=5 {
            let t0 = Instant::now();
            let mut total_rows_built = 0usize;
            for chunk in encoded_rows.chunks(batch_size) {
                let mut builder = DynamicBatchBuilder::new();
                for buf in chunk {
                    builder.push_msgpack_row(buf).unwrap();
                }
                let batch = builder.finish().unwrap();
                total_rows_built += batch.num_rows();
                std::hint::black_box(batch);
            }
            let dt = t0.elapsed();
            assert_eq!(total_rows_built, num_rows);
            let rps = num_rows as f64 / dt.as_secs_f64();
            decode_rps.push(rps);
            println!(
                "control_a_neg_decode_only: run={} elapsed_ms={:.3} rows_per_sec={:.2}",
                run,
                dt.as_secs_f64() * 1000.0,
                rps
            );
        }
        let st = stats_f64(&decode_rps);
        println!(
            "control_a_neg_decode_only_summary: min={:.2} q1={:.2} median={:.2} q3={:.2} max={:.2} iqr={:.2}",
            st.min, st.q1, st.median, st.q3, st.max, st.iqr
        );
    }

    // Main Part A measurements: full decode + two 50k transactions via arrow(?) BY NAME + CHECKPOINT
    let mut rps_all = Vec::with_capacity(num_runs);
    for run in 1..=num_runs {
        let tmp = TempDbDir::new("part_a");
        let conn = Connection::open(&tmp.db_path).expect("open temp duckdb");
        conn.register_table_function::<ArrowVTab>("arrow")
            .expect("register arrow vtab");
        conn.execute_batch(
            "CREATE TABLE events (
                event_id BIGINT,
                ts_us BIGINT,
                user_id BIGINT,
                event_type VARCHAR,
                region VARCHAR,
                path VARCHAR,
                status BIGINT,
                latency_ms DOUBLE,
                ok BOOLEAN,
                bytes_out BIGINT
            );",
        )
        .expect("create events table");

        // Timed region begins
        let t0 = Instant::now();
        for chunk in encoded_rows.chunks(batch_size) {
            let mut builder = DynamicBatchBuilder::new();
            for buf in chunk {
                builder.push_msgpack_row(buf).expect("ingest row");
            }
            let batch = builder.finish().expect("finish batch");
            let reg = ArrowBatchRegistration::new(batch);
            conn.execute_batch("BEGIN TRANSACTION;").expect("begin tx");
            conn.execute(
                "INSERT INTO events BY NAME SELECT * FROM arrow(?)",
                [&reg],
            )
            .expect("insert arrow batch");
            conn.execute_batch("COMMIT;").expect("commit tx");
            drop(reg);
        }
        conn.execute_batch("CHECKPOINT;").expect("checkpoint");
        let dt = t0.elapsed();
        // Timed region ends

        // Verify exact row count and aggregate values outside the clock
        let (cnt, sum_eid, sum_bout, sum_st, ok_cnt, dist_p): (i64, i64, i64, i64, i64, i64) = conn
            .query_row(
                "SELECT COUNT(*), SUM(event_id), SUM(bytes_out), SUM(status),
                        SUM(CASE WHEN ok THEN 1 ELSE 0 END), COUNT(DISTINCT path)
                 FROM events",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .expect("verify query");
        assert_eq!(cnt, gt.row_count);
        assert_eq!(sum_eid, gt.sum_event_id);
        assert_eq!(sum_bout, gt.sum_bytes_out);
        assert_eq!(sum_st, gt.sum_status);
        assert_eq!(ok_cnt, gt.ok_true_count);
        assert_eq!(dist_p, gt.distinct_paths);

        drop(conn);
        drop(tmp);

        let rps = num_rows as f64 / dt.as_secs_f64();
        rps_all.push(rps);
        println!(
            "part_a_run: run={} elapsed_ms={:.3} rows_per_sec={:.2} verified_rows={}",
            run,
            dt.as_secs_f64() * 1000.0,
            rps,
            cnt
        );
    }

    let st = stats_f64(&rps_all);
    println!(
        "part_a_summary: runs={} min={:.2} q1={:.2} median={:.2} q3={:.2} max={:.2} iqr={:.2} mean_encoded_bytes={:.3}",
        num_runs, st.min, st.q1, st.median, st.q3, st.max, st.iqr, mean_bytes
    );
}

// ============================================================================
// Part B: Width scaling (5,001 rows, no DuckDB)
// ============================================================================

fn encode_int_map(pairs: &[(&str, i64)]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(pairs.len() * 12 + 8);
    rmp::encode::write_map_len(&mut buf, pairs.len() as u32).unwrap();
    for &(k, v) in pairs {
        rmp::encode::write_str(&mut buf, k).unwrap();
        rmp::encode::write_sint(&mut buf, v).unwrap();
    }
    buf
}

fn run_part_b_cell(label: &str, col_count: usize, pattern: &str, runs: usize) {
    let col_names: Vec<String> = (0..col_count).map(|c| format!("c{c:05}")).collect();
    let num_tail_rows = 5_000usize;

    // Row 0 has all N columns
    let row0_pairs: Vec<(&str, i64)> = col_names
        .iter()
        .enumerate()
        .map(|(i, name)| (name.as_str(), i as i64))
        .collect();
    let row0_buf = encode_int_map(&row0_pairs);

    // Rows 1..=5,000
    let mut rng = SplitMix64::new(0x16_B001 ^ (col_count as u64) ^ (pattern.len() as u64 * 17));
    let mut tail_rows: Vec<Vec<u8>> = Vec::with_capacity(num_tail_rows);

    for r in 0..num_tail_rows {
        let chosen: Vec<usize> = match pattern {
            "same4" => vec![0, 1, 2, 3],
            "rand4" => {
                // Choose 4 distinct column indices pseudo-randomly over 0..col_count
                let mut picked = [0usize; 4];
                let mut k = 0;
                while k < 4 {
                    let cand = rng.next_usize(col_count);
                    if !picked[..k].contains(&cand) {
                        picked[k] = cand;
                        k += 1;
                    }
                }
                picked.to_vec()
            }
            "all_dense" => (0..col_count).collect(),
            _ => panic!("unknown pattern {pattern}"),
        };
        let pairs: Vec<(&str, i64)> = chosen
            .iter()
            .enumerate()
            .map(|(j, &ci)| (col_names[ci].as_str(), (r * 100 + j) as i64))
            .collect();
        tail_rows.push(encode_int_map(&pairs));
    }

    let mut intake_ns_per_row = Vec::with_capacity(runs);
    let mut finish_ns_per_row = Vec::with_capacity(runs);
    let mut total_ns_per_row = Vec::with_capacity(runs);
    let mut last_alloc_mem = 0usize;
    let mut last_logical_mem = 0usize;

    for run in 1..=runs {
        let mut builder = DynamicBatchBuilder::new();
        let t_r0 = Instant::now();
        builder.push_msgpack_row(&row0_buf).unwrap();
        let row0_ns = t_r0.elapsed().as_nanos();

        let t_in = Instant::now();
        for buf in &tail_rows {
            builder.push_msgpack_row(buf).unwrap();
        }
        let intake_dt = t_in.elapsed();

        let t_fin = Instant::now();
        let batch = builder.finish().unwrap();
        let finish_dt = t_fin.elapsed();

        assert_eq!(batch.num_rows(), num_tail_rows + 1);
        assert_eq!(batch.num_columns(), col_count);

        let alloc_mem = batch.get_array_memory_size();
        let logical_mem = batch_logical_bytes(&batch);
        last_alloc_mem = alloc_mem;
        last_logical_mem = logical_mem;

        let in_ns = intake_dt.as_nanos() as f64 / num_tail_rows as f64;
        let fin_ns = finish_dt.as_nanos() as f64 / num_tail_rows as f64;
        let tot_ns = (intake_dt.as_nanos() + finish_dt.as_nanos()) as f64 / num_tail_rows as f64;
        intake_ns_per_row.push(in_ns);
        finish_ns_per_row.push(fin_ns);
        total_ns_per_row.push(tot_ns);

        println!(
            "{}: N={} pattern={} run={} row0_us={:.2} intake_ns_per_row={:.2} finish_ns_per_row={:.2} total_ns_per_row={:.2} alloc_bytes={} logical_bytes={}",
            label,
            col_count,
            pattern,
            run,
            row0_ns as f64 / 1000.0,
            in_ns,
            fin_ns,
            tot_ns,
            alloc_mem,
            logical_mem
        );
        drop(batch);
    }

    let st_in = stats_f64(&intake_ns_per_row);
    let st_fin = stats_f64(&finish_ns_per_row);
    let st_tot = stats_f64(&total_ns_per_row);
    println!(
        "{}_summary: N={} pattern={} intake_med={:.2} intake_min={:.2} intake_max={:.2} finish_med={:.2} finish_min={:.2} finish_max={:.2} total_med={:.2} total_min={:.2} total_max={:.2} alloc_bytes={} logical_bytes={}",
        label,
        col_count,
        pattern,
        st_in.median,
        st_in.min,
        st_in.max,
        st_fin.median,
        st_fin.min,
        st_fin.max,
        st_tot.median,
        st_tot.min,
        st_tot.max,
        last_alloc_mem,
        last_logical_mem
    );
}

fn run_part_b() {
    println!("=== PART B: WIDTH SCALING ===");
    let runs = 5usize;

    // Negative control: N = 4 dense (zero missing columns, zero late null fills)
    run_part_b_cell("control_b_neg_n4_dense", 4, "all_dense", runs);

    // Positive control: all N columns present in every row (intake must scale linearly with N)
    for &n in &[10usize, 100, 1_000] {
        run_part_b_cell("control_b_pos_all_dense", n, "all_dense", runs);
    }

    // Main Part B cells: N = 10, 100, 1,000, 10,000 for both same4 and rand4
    for &n in &[10usize, 100, 1_000, 10_000] {
        run_part_b_cell("part_b", n, "same4", runs);
        run_part_b_cell("part_b", n, "rand4", runs);
    }
}

// ============================================================================
// Part C: One bad value overflowing SMALLINT
// ============================================================================

#[derive(Serialize)]
struct SmallRow {
    id: i64,
    val: i64,
}

fn build_small_batch(num_rows: usize, bad_row_idx: Option<usize>) -> duckdb::arrow::record_batch::RecordBatch {
    let mut b = DynamicBatchBuilder::new();
    for i in 0..num_rows {
        let val = if bad_row_idx == Some(i) {
            100_000i64
        } else {
            (i % 1000) as i64
        };
        let buf = rmp_serde::to_vec_named(&SmallRow { id: i as i64, val }).unwrap();
        b.push_msgpack_row(&buf).unwrap();
    }
    b.finish().unwrap()
}

fn test_part_c_case(
    label: &str,
    num_rows: usize,
    bad_idx: Option<usize>,
    mode: &str,
    preexisting_rows: usize,
    run: usize,
) {
    let tmp = TempDbDir::new("part_c");
    let conn = Connection::open(&tmp.db_path).expect("open temp duckdb");
    conn.register_table_function::<ArrowVTab>("arrow")
        .expect("register arrow vtab");
    conn.execute_batch("CREATE TABLE small_items (id BIGINT, val SMALLINT);")
        .expect("create small_items");

    if preexisting_rows > 0 {
        let pre_batch = build_small_batch(preexisting_rows, None);
        let reg = ArrowBatchRegistration::new(pre_batch);
        conn.execute_batch("BEGIN TRANSACTION;").unwrap();
        conn.execute(
            "INSERT INTO small_items BY NAME SELECT * FROM arrow(?)",
            [&reg],
        )
        .unwrap();
        conn.execute_batch("COMMIT;").unwrap();
        drop(reg);
    }

    let batch = build_small_batch(num_rows, bad_idx);
    let reg = ArrowBatchRegistration::new(batch);

    let (insert_result, post_tx_status) = match mode {
        "tx_rollback" => {
            conn.execute_batch("BEGIN TRANSACTION;").unwrap();
            let res = conn.execute(
                "INSERT INTO small_items BY NAME SELECT * FROM arrow(?)",
                [&reg],
            );
            let post = match &res {
                Ok(_) => format!("{:?}", conn.execute_batch("COMMIT;")),
                Err(_) => format!("rollback={:?}", conn.execute_batch("ROLLBACK;")),
            };
            (res, post)
        }
        "tx_try_commit" => {
            conn.execute_batch("BEGIN TRANSACTION;").unwrap();
            let res = conn.execute(
                "INSERT INTO small_items BY NAME SELECT * FROM arrow(?)",
                [&reg],
            );
            let commit_res = conn.execute_batch("COMMIT;");
            let post = if commit_res.is_err() {
                let rb = conn.execute_batch("ROLLBACK;");
                format!("commit_err={:?} rollback={:?}", commit_res, rb)
            } else {
                "commit=Ok(())".to_owned()
            };
            (res, post)
        }
        "autocommit" => {
            let res = conn.execute(
                "INSERT INTO small_items BY NAME SELECT * FROM arrow(?)",
                [&reg],
            );
            (res, "autocommit".to_owned())
        }
        _ => panic!("unknown mode {mode}"),
    };
    drop(reg);

    let chk_res = conn.execute_batch("CHECKPOINT;");
    let count_after: i64 = conn
        .query_row("SELECT COUNT(*) FROM small_items", [], |r| r.get(0))
        .expect("count after");

    let err_str = match &insert_result {
        Ok(n) => format!("Ok({n})"),
        Err(e) => format!("Err({e})"),
    };
    println!(
        "{}: run={} rows={} bad_idx={:?} mode={} pre={} count_after={} post_tx=[{}] checkpoint={:?} result=[{}]",
        label,
        run,
        num_rows,
        bad_idx,
        mode,
        preexisting_rows,
        count_after,
        post_tx_status,
        chk_res,
        err_str.replace('\n', " | ")
    );
}

fn run_part_c() {
    println!("=== PART C: ONE BAD VALUE (SMALLINT OVERFLOW) ===");

    // Negative control: all valid values (must succeed with exact row count)
    test_part_c_case("control_c_neg_all_valid", 1_000, None, "tx_rollback", 0, 1);
    test_part_c_case("control_c_neg_all_valid", 50_000, None, "tx_rollback", 0, 1);

    // Positive control: bad value at row 0 (must fail)
    test_part_c_case("control_c_pos_bad_row0", 1_000, Some(0), "tx_rollback", 0, 1);
    test_part_c_case("control_c_pos_bad_row0", 50_000, Some(0), "tx_rollback", 0, 1);

    // Main Part C: bad value at the very last row (after all preceding chunks), 3 reps each
    for run in 1..=3 {
        test_part_c_case("part_c_main", 1_000, Some(999), "tx_rollback", 0, run);
        test_part_c_case("part_c_main", 50_000, Some(49_999), "tx_rollback", 0, run);
    }

    // Diagnostic / doubt checks: middle row, try-commit after error, autocommit, pre-existing rows
    test_part_c_case("doubt_c_mid", 50_000, Some(25_000), "tx_rollback", 0, 1);
    test_part_c_case("doubt_c_try_commit", 1_000, Some(999), "tx_try_commit", 0, 1);
    test_part_c_case("doubt_c_try_commit", 50_000, Some(49_999), "tx_try_commit", 0, 1);
    test_part_c_case("doubt_c_autocommit", 1_000, Some(999), "autocommit", 0, 1);
    test_part_c_case("doubt_c_autocommit", 50_000, Some(49_999), "autocommit", 0, 1);
    test_part_c_case("doubt_c_preexisting", 50_000, Some(49_999), "tx_rollback", 10, 1);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let runs_a: usize = args
        .windows(2)
        .find(|w| w[0] == "--runs-a")
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(25);
    let only_b = args.iter().any(|a| a == "--only-b");

    if only_b {
        run_part_b();
        return;
    }

    run_part_a(runs_a);
    run_part_b();
    run_part_c();
}
