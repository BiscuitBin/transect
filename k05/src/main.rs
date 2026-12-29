use std::fs::{self, OpenOptions};
use std::hint::black_box;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use crossbeam_channel::{RecvTimeoutError, bounded};
use duckdb::Connection;
use duckdb::arrow::array::{ArrayRef, Int64Array, StringArray};
use duckdb::arrow::datatypes::{DataType, Field, Schema};
use duckdb::arrow::record_batch::RecordBatch;

const NUM_BATCHES: usize = 500;
const ROWS_PER_BATCH: usize = 1_000;
const TOTAL_ROWS: usize = NUM_BATCHES * ROWS_PER_BATCH;
const CHANNEL_CAP: usize = 64;
const GATHER_ROW_LIMIT: usize = 122_880;
const GATHER_TIME_LIMIT: Duration = Duration::from_millis(250);
const DISK_LOAD_PROCESSES: usize = 4;
const DISK_LOAD_FILE_BYTES: u64 = 16 * 1024 * 1024; // 16 MiB bounded per process
const DISK_LOAD_CHUNK_BYTES: usize = 64 * 1024; // 64 KiB per write+sync

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommitMode {
    PerBatch,
    Gathered,
}

impl CommitMode {
    fn as_str(self) -> &'static str {
        match self {
            CommitMode::PerBatch => "per_batch",
            CommitMode::Gathered => "gathered",
        }
    }
}

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let path = std::env::temp_dir().join(format!("{prefix}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("failed to create temp dir");
        Self { path }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

struct LoadGuard {
    children: Vec<Child>,
    files: Vec<PathBuf>,
}

impl LoadGuard {
    fn start(work_dir: &Path) -> Self {
        let exe = std::env::current_exe().expect("current_exe");
        let n_cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);

        let mut children = Vec::with_capacity(1 + DISK_LOAD_PROCESSES);
        let mut files = Vec::with_capacity(DISK_LOAD_PROCESSES);

        let cpu_child = Command::new(&exe)
            .arg("--load-cpu")
            .arg(n_cores.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("failed to spawn CPU load process");
        children.push(cpu_child);

        for idx in 0..DISK_LOAD_PROCESSES {
            let fpath = work_dir.join(format!("disk_load_{idx}.bin"));
            let disk_child = Command::new(&exe)
                .arg("--load-disk")
                .arg(&fpath)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("failed to spawn disk load process");
            children.push(disk_child);
            files.push(fpath);
        }

        // Brief spin-up so load processes are actively spinning and syncing before timing begins.
        std::thread::sleep(Duration::from_millis(500));

        Self { children, files }
    }

    fn stop(mut self) {
        self.cleanup();
    }

    fn cleanup(&mut self) {
        for child in &mut self.children {
            // Closing piped stdin signals clean shutdown; kill guarantees immediate stop.
            drop(child.stdin.take());
            let _ = child.kill();
            let _ = child.wait();
        }
        self.children.clear();
        for f in &self.files {
            let _ = fs::remove_file(f);
        }
        self.files.clear();
    }
}

impl Drop for LoadGuard {
    fn drop(&mut self) {
        self.cleanup();
    }
}

fn run_load_cpu_worker(threads: usize) -> ! {
    let stop = Arc::new(AtomicBool::new(false));
    let mut handles = Vec::with_capacity(threads);
    for t in 0..threads {
        let stop = Arc::clone(&stop);
        handles.push(std::thread::spawn(move || {
            let mut acc: u64 = 0x9e37_79b9_7f4a_7c15 ^ (t as u64);
            while !stop.load(Ordering::Relaxed) {
                for _ in 0..4096 {
                    acc = acc
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1_442_695_040_888_963_407);
                }
                black_box(acc);
            }
        }));
    }
    let mut buf = [0u8; 16];
    let mut stdin = std::io::stdin();
    while let Ok(n) = stdin.read(&mut buf) {
        if n == 0 {
            break;
        }
    }
    stop.store(true, Ordering::Relaxed);
    for h in handles {
        let _ = h.join();
    }
    std::process::exit(0);
}

fn run_load_disk_worker(path: &Path) -> ! {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_reader = Arc::clone(&stop);
    std::thread::spawn(move || {
        let mut buf = [0u8; 16];
        let mut stdin = std::io::stdin();
        while let Ok(n) = stdin.read(&mut buf) {
            if n == 0 {
                break;
            }
        }
        stop_reader.store(true, Ordering::Relaxed);
    });

    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)
        .expect("disk load open failed");
    let mut block = vec![0x5Au8; DISK_LOAD_CHUNK_BYTES];
    let mut offset: u64 = 0;
    let mut iter: u64 = 0;

    while !stop.load(Ordering::Relaxed) {
        if offset >= DISK_LOAD_FILE_BYTES {
            offset = 0;
            let _ = file.seek(SeekFrom::Start(0));
        }
        let b = (iter & 0xff) as u8;
        block[0] = b;
        block[DISK_LOAD_CHUNK_BYTES - 1] = b ^ 0xA5;
        if file.write_all(&block).is_err() {
            break;
        }
        if file.sync_all().is_err() {
            break;
        }
        offset += DISK_LOAD_CHUNK_BYTES as u64;
        iter = iter.wrapping_add(1);
    }
    drop(file);
    let _ = fs::remove_file(path);
    std::process::exit(0);
}

fn read_load_average() -> String {
    #[cfg(target_os = "linux")]
    {
        fs::read_to_string("/proc/loadavg")
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "unknown".to_string())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("sysctl")
            .args(["-n", "vm.loadavg"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| "unknown".to_string())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        "unknown".to_string()
    }
}

fn median(values: &[f64]) -> f64 {
    assert!(!values.is_empty());
    let mut s = values.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let n = s.len();
    if n % 2 == 1 {
        s[n / 2]
    } else {
        0.5 * (s[n / 2 - 1] + s[n / 2])
    }
}

fn build_batches(num_batches: usize, rows_per_batch: usize) -> Vec<RecordBatch> {
    let schema = Arc::new(Schema::new(vec![
        Field::new("event_id", DataType::Int64, false),
        Field::new("ts_us", DataType::Int64, false),
        Field::new("val", DataType::Int64, false),
        Field::new("tag", DataType::Utf8, false),
        Field::new("producer_id", DataType::Utf8, false),
        Field::new("ingested_at_us", DataType::Int64, false),
    ]));

    let tags_pool: Vec<String> = (0..256).map(|i| format!("tag_{i:06}")).collect();
    let producers_pool: Vec<String> = (0..4).map(|i| format!("prod_{i:05}")).collect();
    for t in &tags_pool {
        assert_eq!(t.len(), 10);
    }
    for p in &producers_pool {
        assert_eq!(p.len(), 10);
    }

    let mut batches = Vec::with_capacity(num_batches);
    let mut global_row: usize = 0;
    for _ in 0..num_batches {
        let mut event_ids = Vec::with_capacity(rows_per_batch);
        let mut ts_us = Vec::with_capacity(rows_per_batch);
        let mut vals = Vec::with_capacity(rows_per_batch);
        let mut tags = Vec::with_capacity(rows_per_batch);
        let mut producers = Vec::with_capacity(rows_per_batch);
        let mut ingested = Vec::with_capacity(rows_per_batch);

        for _ in 0..rows_per_batch {
            let eid = global_row as i64;
            let ts = 1_700_000_000_000_000i64 + eid;
            let v = (eid.wrapping_mul(31).wrapping_add(17)) % 100_000;
            event_ids.push(eid);
            ts_us.push(ts);
            vals.push(v);
            tags.push(tags_pool[global_row % 256].as_str());
            producers.push(producers_pool[global_row % 4].as_str());
            ingested.push(ts + 500);
            global_row += 1;
        }

        let batch = RecordBatch::try_new(
            Arc::clone(&schema),
            vec![
                Arc::new(Int64Array::from(event_ids)) as ArrayRef,
                Arc::new(Int64Array::from(ts_us)) as ArrayRef,
                Arc::new(Int64Array::from(vals)) as ArrayRef,
                Arc::new(StringArray::from(tags)) as ArrayRef,
                Arc::new(StringArray::from(producers)) as ArrayRef,
                Arc::new(Int64Array::from(ingested)) as ArrayRef,
            ],
        )
        .expect("failed to build RecordBatch");
        batches.push(batch);
    }
    batches
}

struct Measurement {
    total_ms: f64,
    commits: usize,
    fc_median_ms: f64,
    fc_sum_ms: f64,
    flush_median_ms: f64,
    commit_median_ms: f64,
    append_sum_ms: f64,
    close_ms: f64,
    verified_rows: i64,
    verified_min_id: i64,
    verified_max_id: i64,
    verified_tags: i64,
    verified_producers: i64,
    fsync_setting: String,
    db_bytes_pre_close: u64,
    wal_bytes_pre_close: u64,
    db_bytes_post_close: u64,
    wal_bytes_post_close: u64,
}

fn file_size_or_zero(p: &Path) -> u64 {
    fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

fn wal_path_for(db_path: &Path) -> PathBuf {
    let mut s = db_path.as_os_str().to_os_string();
    s.push(".wal");
    PathBuf::from(s)
}

fn remove_db_files(db_path: &Path) {
    let _ = fs::remove_file(db_path);
    let _ = fs::remove_file(wal_path_for(db_path));
}

fn run_single_measurement(
    db_path: &Path,
    batches_template: &[RecordBatch],
    mode: CommitMode,
    fsync_mode_override: Option<&str>,
    extra_commit_delay: Option<Duration>,
    expected_rows: usize,
    expected_distinct_tags: i64,
    expected_distinct_producers: i64,
) -> Measurement {
    remove_db_files(db_path);
    let wal_path = wal_path_for(db_path);

    let conn = Connection::open(db_path).expect("failed to open DuckDB file");
    conn.execute_batch(
        "CREATE TABLE events (
            event_id BIGINT NOT NULL,
            ts_us BIGINT NOT NULL,
            val BIGINT NOT NULL,
            tag VARCHAR NOT NULL,
            producer_id VARCHAR NOT NULL,
            ingested_at_us BIGINT NOT NULL
        )",
    )
    .expect("CREATE TABLE failed");

    if let Some(m) = fsync_mode_override {
        conn.execute_batch(&format!("SET fsync_mode = '{m}'"))
            .expect("SET fsync_mode failed");
    }

    let fsync_setting: String = conn
        .query_row("SELECT current_setting('fsync_mode')::VARCHAR", [], |r| r.get(0))
        .unwrap_or_else(|e| format!("ERR({e})"));

    // Clone Arc handles to the pre-built batches before clock starts.
    let producer_batches: Vec<RecordBatch> = batches_template.to_vec();

    let (tx, rx) = bounded::<RecordBatch>(CHANNEL_CAP);
    let start_barrier = Arc::new(Barrier::new(3));

    let b_prod = Arc::clone(&start_barrier);
    let producer_handle = std::thread::spawn(move || {
        b_prod.wait();
        for batch in producer_batches {
            tx.send(batch).expect("channel send failed");
        }
        drop(tx);
    });

    let b_writ = Arc::clone(&start_barrier);
    let db_path_w = db_path.to_path_buf();
    let wal_path_w = wal_path.clone();
    let writer_handle = std::thread::spawn(move || {
        b_writ.wait();

        let mut fc_times_ms = Vec::with_capacity(NUM_BATCHES);
        let mut flush_times_ms = Vec::with_capacity(NUM_BATCHES);
        let mut commit_times_ms = Vec::with_capacity(NUM_BATCHES);
        let mut append_sum_ms = 0.0f64;

        let mut execute_tx = |conn: &Connection, pending: &mut Vec<RecordBatch>| {
            conn.execute_batch("BEGIN TRANSACTION")
                .expect("BEGIN TRANSACTION failed");
            let t_app = Instant::now();
            let mut app = conn.appender("events").expect("open appender failed");
            for batch in pending.drain(..) {
                app.append_record_batch(batch)
                    .expect("append_record_batch failed");
            }
            append_sum_ms += t_app.elapsed().as_secs_f64() * 1000.0;

            let t_fc = Instant::now();
            app.flush().expect("appender flush failed");
            drop(app);
            let flush_ms = t_fc.elapsed().as_secs_f64() * 1000.0;

            if let Some(d) = extra_commit_delay {
                std::thread::sleep(d);
            }

            let t_c = Instant::now();
            conn.execute_batch("COMMIT").expect("COMMIT failed");
            let commit_ms = t_c.elapsed().as_secs_f64() * 1000.0;
            let fc_ms = t_fc.elapsed().as_secs_f64() * 1000.0;

            flush_times_ms.push(flush_ms);
            commit_times_ms.push(commit_ms);
            fc_times_ms.push(fc_ms);
        };

        match mode {
            CommitMode::PerBatch => {
                let mut single = Vec::with_capacity(1);
                while let Ok(batch) = rx.recv() {
                    single.push(batch);
                    execute_tx(&conn, &mut single);
                }
            }
            CommitMode::Gathered => {
                let mut pending = Vec::with_capacity(128);
                while let Ok(first) = rx.recv() {
                    let first_at = Instant::now();
                    let mut rows = first.num_rows();
                    pending.clear();
                    pending.push(first);
                    while rows < GATHER_ROW_LIMIT {
                        let elapsed = first_at.elapsed();
                        if elapsed >= GATHER_TIME_LIMIT {
                            break;
                        }
                        let rem = GATHER_TIME_LIMIT - elapsed;
                        match rx.recv_timeout(rem) {
                            Ok(b) => {
                                rows += b.num_rows();
                                pending.push(b);
                            }
                            Err(RecvTimeoutError::Timeout)
                            | Err(RecvTimeoutError::Disconnected) => break,
                        }
                    }
                    execute_tx(&conn, &mut pending);
                }
            }
        }

        let db_pre = file_size_or_zero(&db_path_w);
        let wal_pre = file_size_or_zero(&wal_path_w);

        let t_close = Instant::now();
        conn.close().expect("DuckDB close failed");
        let close_ms = t_close.elapsed().as_secs_f64() * 1000.0;

        let db_post = file_size_or_zero(&db_path_w);
        let wal_post = file_size_or_zero(&wal_path_w);

        (
            fc_times_ms,
            flush_times_ms,
            commit_times_ms,
            append_sum_ms,
            close_ms,
            db_pre,
            wal_pre,
            db_post,
            wal_post,
        )
    });

    // Release producer and writer simultaneously and start wall clock.
    start_barrier.wait();
    let t0 = Instant::now();

    producer_handle.join().expect("producer thread panicked");
    let (
        fc_times_ms,
        flush_times_ms,
        commit_times_ms,
        append_sum_ms,
        close_ms,
        db_bytes_pre_close,
        wal_bytes_pre_close,
        db_bytes_post_close,
        wal_bytes_post_close,
    ) = writer_handle.join().expect("writer thread panicked");
    let total_ms = t0.elapsed().as_secs_f64() * 1000.0;

    // Verify all rows arrived intact after closing and reopening the database file.
    let verify_conn = Connection::open(db_path).expect("reopen DB for verification failed");
    let (cnt, min_id, max_id, d_tags, d_prods): (i64, i64, i64, i64, i64) = verify_conn
        .query_row(
            "SELECT COUNT(*), MIN(event_id), MAX(event_id), COUNT(DISTINCT tag), COUNT(DISTINCT producer_id) FROM events",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .expect("verification query failed");
    verify_conn.close().expect("verify conn close failed");
    remove_db_files(db_path);

    assert_eq!(cnt as usize, expected_rows, "row count mismatch");
    assert_eq!(min_id, 0, "min event_id mismatch");
    assert_eq!(max_id, (expected_rows - 1) as i64, "max event_id mismatch");
    assert_eq!(d_tags, expected_distinct_tags, "distinct tags mismatch");
    assert_eq!(
        d_prods, expected_distinct_producers,
        "distinct producers mismatch"
    );

    let commits = fc_times_ms.len();
    let fc_sum_ms: f64 = fc_times_ms.iter().sum();

    Measurement {
        total_ms,
        commits,
        fc_median_ms: median(&fc_times_ms),
        fc_sum_ms,
        flush_median_ms: median(&flush_times_ms),
        commit_median_ms: median(&commit_times_ms),
        append_sum_ms,
        close_ms,
        verified_rows: cnt,
        verified_min_id: min_id,
        verified_max_id: max_id,
        verified_tags: d_tags,
        verified_producers: d_prods,
        fsync_setting,
        db_bytes_pre_close,
        wal_bytes_pre_close,
        db_bytes_post_close,
        wal_bytes_post_close,
    }
}

fn print_measurement(tag: &str, run: usize, order: &str, mode: CommitMode, m: &Measurement, load: &str) {
    println!(
        "{tag} run={run} order={order} mode={} fsync_mode={} total_ms={:.3} commits={} fc_median_ms={:.4} fc_sum_ms={:.3} flush_med_ms={:.4} commit_med_ms={:.4} append_sum_ms={:.3} close_ms={:.3} rows={} min_id={} max_id={} d_tags={} d_prods={} db_pre={} wal_pre={} db_post={} wal_post={} load=\"{load}\"",
        mode.as_str(),
        m.fsync_setting,
        m.total_ms,
        m.commits,
        m.fc_median_ms,
        m.fc_sum_ms,
        m.flush_median_ms,
        m.commit_median_ms,
        m.append_sum_ms,
        m.close_ms,
        m.verified_rows,
        m.verified_min_id,
        m.verified_max_id,
        m.verified_tags,
        m.verified_producers,
        m.db_bytes_pre_close,
        m.wal_bytes_pre_close,
        m.db_bytes_post_close,
        m.wal_bytes_post_close,
    );
}

fn dump_duckdb_sync_settings(work_dir: &Path) {
    let p = work_dir.join("settings_probe.duckdb");
    remove_db_files(&p);
    let conn = Connection::open(&p).expect("open settings probe db");
    let mut stmt = conn
        .prepare(
            "SELECT name, value FROM duckdb_settings() WHERE name LIKE '%sync%' OR name LIKE '%wal%' OR name LIKE '%checkpoint%' ORDER BY name",
        )
        .expect("prepare duckdb_settings");
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .expect("query duckdb_settings");
    println!("=== DUCKDB SYNC/WAL/CHECKPOINT SETTINGS (default) ===");
    for row in rows {
        let (k, v) = row.expect("read setting");
        println!("SETTING {k}={v}");
    }
    drop(stmt);
    conn.close().expect("close settings probe");
    remove_db_files(&p);
}

fn run_paired_series(
    tag: &str,
    runs: usize,
    fsync_mode_override: Option<&str>,
    batches: &[RecordBatch],
    work_dir: &Path,
) {
    let mut ratios = Vec::with_capacity(runs);
    let mut pb_totals = Vec::with_capacity(runs);
    let mut g_totals = Vec::with_capacity(runs);
    let mut pb_fc_meds = Vec::with_capacity(runs);
    let mut g_fc_meds = Vec::with_capacity(runs);

    for run in 1..=runs {
        let pb_first = run % 2 == 1;
        let order = if pb_first { "pb_first" } else { "g_first" };
        let db_pb = work_dir.join(format!("{tag}_r{run}_pb.duckdb"));
        let db_g = work_dir.join(format!("{tag}_r{run}_g.duckdb"));

        let (m_pb, m_g) = if pb_first {
            let load1 = read_load_average();
            let pb = run_single_measurement(
                &db_pb,
                batches,
                CommitMode::PerBatch,
                fsync_mode_override,
                None,
                TOTAL_ROWS,
                256,
                4,
            );
            print_measurement(tag, run, order, CommitMode::PerBatch, &pb, &load1);

            let load2 = read_load_average();
            let g = run_single_measurement(
                &db_g,
                batches,
                CommitMode::Gathered,
                fsync_mode_override,
                None,
                TOTAL_ROWS,
                256,
                4,
            );
            print_measurement(tag, run, order, CommitMode::Gathered, &g, &load2);
            (pb, g)
        } else {
            let load1 = read_load_average();
            let g = run_single_measurement(
                &db_g,
                batches,
                CommitMode::Gathered,
                fsync_mode_override,
                None,
                TOTAL_ROWS,
                256,
                4,
            );
            print_measurement(tag, run, order, CommitMode::Gathered, &g, &load1);

            let load2 = read_load_average();
            let pb = run_single_measurement(
                &db_pb,
                batches,
                CommitMode::PerBatch,
                fsync_mode_override,
                None,
                TOTAL_ROWS,
                256,
                4,
            );
            print_measurement(tag, run, order, CommitMode::PerBatch, &pb, &load2);
            (pb, g)
        };

        let ratio = m_pb.total_ms / m_g.total_ms;
        ratios.push(ratio);
        pb_totals.push(m_pb.total_ms);
        g_totals.push(m_g.total_ms);
        pb_fc_meds.push(m_pb.fc_median_ms);
        g_fc_meds.push(m_g.fc_median_ms);
        println!(
            "{tag}_PAIR run={run} order={order} pb_total_ms={:.3} g_total_ms={:.3} ratio_pb_over_g={:.4} pb_fc_med_ms={:.4} g_fc_med_ms={:.4}",
            m_pb.total_ms, m_g.total_ms, ratio, m_pb.fc_median_ms, m_g.fc_median_ms
        );
    }

    let r_min = ratios.iter().copied().fold(f64::INFINITY, f64::min);
    let r_max = ratios.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let r_med = median(&ratios);
    println!(
        "{tag}_SUMMARY runs={runs} pb_total_med_ms={:.3} g_total_med_ms={:.3} ratio_med={:.4} ratio_min={:.4} ratio_max={:.4} pb_fc_med_of_med_ms={:.4} g_fc_med_of_med_ms={:.4}",
        median(&pb_totals),
        median(&g_totals),
        r_med,
        r_min,
        r_max,
        median(&pb_fc_meds),
        median(&g_fc_meds),
    );
}

fn run_controls(batches_full: &[RecordBatch], work_dir: &Path) {
    println!("=== CONTROLS ===");
    // Negative control: 3 paired runs of gathered vs gathered (same mode, ratio ~ 1.0)
    for run in 1..=3 {
        let db1 = work_dir.join(format!("ctrl_neg_r{run}_a.duckdb"));
        let db2 = work_dir.join(format!("ctrl_neg_r{run}_b.duckdb"));
        let load1 = read_load_average();
        let m1 = run_single_measurement(
            &db1,
            batches_full,
            CommitMode::Gathered,
            None,
            None,
            TOTAL_ROWS,
            256,
            4,
        );
        let load2 = read_load_average();
        let m2 = run_single_measurement(
            &db2,
            batches_full,
            CommitMode::Gathered,
            None,
            None,
            TOTAL_ROWS,
            256,
            4,
        );
        let ratio = m1.total_ms / m2.total_ms;
        println!(
            "CONTROL_NEG run={run} g1_total_ms={:.3} g2_total_ms={:.3} ratio={:.4} g1_commits={} g2_commits={} load1=\"{load1}\" load2=\"{load2}\"",
            m1.total_ms, m2.total_ms, ratio, m1.commits, m2.commits
        );
        assert_eq!(m1.commits, m2.commits);
    }

    // Positive control: 50-batch mini workload with 2 ms sleep per commit (50 commits vs 1 commit)
    let mini_batches = &batches_full[..50];
    let mini_rows = 50 * ROWS_PER_BATCH;
    for run in 1..=2 {
        let db_pb = work_dir.join(format!("ctrl_pos_r{run}_pb.duckdb"));
        let db_g = work_dir.join(format!("ctrl_pos_r{run}_g.duckdb"));
        let m_pb = run_single_measurement(
            &db_pb,
            mini_batches,
            CommitMode::PerBatch,
            None,
            Some(Duration::from_millis(2)),
            mini_rows,
            256,
            4,
        );
        let m_g = run_single_measurement(
            &db_g,
            mini_batches,
            CommitMode::Gathered,
            None,
            Some(Duration::from_millis(2)),
            mini_rows,
            256,
            4,
        );
        let diff_ms = m_pb.total_ms - m_g.total_ms;
        println!(
            "CONTROL_POS run={run} pb_total_ms={:.3} g_total_ms={:.3} diff_ms={:.3} ratio={:.4} pb_commits={} g_commits={} pb_fc_med_ms={:.4} g_fc_med_ms={:.4}",
            m_pb.total_ms,
            m_g.total_ms,
            diff_ms,
            m_pb.total_ms / m_g.total_ms,
            m_pb.commits,
            m_g.commits,
            m_pb.fc_median_ms,
            m_g.fc_median_ms,
        );
        assert_eq!(m_pb.commits, 50);
        assert_eq!(m_g.commits, 1);
        assert!(m_pb.fc_median_ms >= 2.0, "positive control fc median must be >= 2 ms");
        assert!(diff_ms >= 90.0, "positive control pb must exceed g by >= 90 ms");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--load-cpu" {
        let threads: usize = args[2].parse().expect("invalid thread count");
        run_load_cpu_worker(threads);
    }
    if args.len() >= 3 && args[1] == "--load-disk" {
        run_load_disk_worker(Path::new(&args[2]));
    }

    let mut runs_a: usize = 10;
    let mut runs_b: usize = 5;
    let mut runs_c: usize = 5;
    let mut runs_a_post: usize = 5;
    let mut doubt_fsync_none: usize = 0;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--runs-a" => {
                i += 1;
                runs_a = args[i].parse().expect("invalid --runs-a");
            }
            "--runs-b" => {
                i += 1;
                runs_b = args[i].parse().expect("invalid --runs-b");
            }
            "--runs-c" => {
                i += 1;
                runs_c = args[i].parse().expect("invalid --runs-c");
            }
            "--runs-a-post" => {
                i += 1;
                runs_a_post = args[i].parse().expect("invalid --runs-a-post");
            }
            "--doubt-fsync-none" => {
                i += 1;
                doubt_fsync_none = args[i].parse().expect("invalid --doubt-fsync-none");
            }
            other => {
                eprintln!("Unknown arg: {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }

    let work_dir = TempDirGuard::new("k05_work");
    let n_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    println!(
        "CONFIG batches={NUM_BATCHES} rows_per_batch={ROWS_PER_BATCH} total_rows={TOTAL_ROWS} channel_cap={CHANNEL_CAP} gather_rows={GATHER_ROW_LIMIT} gather_ms={} cores={n_cores} disk_load_procs={DISK_LOAD_PROCESSES} disk_load_file_mib={} runs_a={runs_a} runs_b={runs_b} runs_c={runs_c} runs_a_post={runs_a_post} doubt_fsync_none={doubt_fsync_none} work_dir={}",
        GATHER_TIME_LIMIT.as_millis(),
        DISK_LOAD_FILE_BYTES / (1024 * 1024),
        work_dir.path.display()
    );

    dump_duckdb_sync_settings(&work_dir.path);

    let t_build = Instant::now();
    let batches = build_batches(NUM_BATCHES, ROWS_PER_BATCH);
    println!(
        "PREP built_batches={} total_rows={} build_ms={:.3}",
        batches.len(),
        TOTAL_ROWS,
        t_build.elapsed().as_secs_f64() * 1000.0
    );

    if doubt_fsync_none > 0 {
        println!("=== DOUBT CHECK (SET fsync_mode = 'NONE') ===");
        run_paired_series("DOUBT_FSYNC_NONE", doubt_fsync_none, Some("NONE"), &batches, &work_dir.path);
        return;
    }

    run_controls(&batches, &work_dir.path);

    println!("=== PART A (default DuckDB settings) ===");
    run_paired_series("PART_A", runs_a, None, &batches, &work_dir.path);

    println!("=== PART B (SET fsync_mode = 'FULL') ===");
    run_paired_series("PART_B", runs_b, Some("FULL"), &batches, &work_dir.path);

    println!("=== PART C (default settings under CPU + 4 disk-sync load processes) ===");
    {
        let load = LoadGuard::start(&work_dir.path);
        println!(
            "PART_C_LOAD_STARTED cpu_threads={n_cores} disk_procs={DISK_LOAD_PROCESSES} load_now=\"{}\"",
            read_load_average()
        );
        run_paired_series("PART_C", runs_c, None, &batches, &work_dir.path);
        load.stop();
        println!(
            "PART_C_LOAD_STOPPED load_now=\"{}\"",
            read_load_average()
        );
    }

    println!("=== PART A POST-C (immediately after stopping Part C load) ===");
    run_paired_series("PART_A_POST_C", runs_a_post, None, &batches, &work_dir.path);
}
