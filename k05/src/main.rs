use std::env;
use std::fs::OpenOptions;
use std::hint::black_box;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::{RecvTimeoutError, bounded};
use duckdb::Connection;
use duckdb::arrow::array::{Int64Array, StringArray};
use duckdb::arrow::datatypes::{DataType, Field, Schema};
use duckdb::arrow::record_batch::RecordBatch;

const NUM_BATCHES: usize = 500;
const ROWS_PER_BATCH: usize = 1_000;
const TOTAL_ROWS: i64 = (NUM_BATCHES * ROWS_PER_BATCH) as i64;
const CHANNEL_CAP: usize = 64;
const GATHER_ROW_LIMIT: usize = 122_880;
const GATHER_TIMEOUT_MS: u64 = 250;

const CREATE_TABLE_SQL: &str = "\
CREATE TABLE events (
    event_id BIGINT NOT NULL,
    ts_us BIGINT NOT NULL,
    val BIGINT NOT NULL,
    tag VARCHAR NOT NULL,
    producer_id VARCHAR NOT NULL,
    ingested_at_us BIGINT NOT NULL
);";

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum WriteMode {
    PerBatch,
    Gathered,
}

impl WriteMode {
    fn as_str(self) -> &'static str {
        match self {
            WriteMode::PerBatch => "per_batch",
            WriteMode::Gathered => "gathered",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum FsyncSetting {
    Default,
    Full,
    None,
}

impl FsyncSetting {
    fn as_str(self) -> &'static str {
        match self {
            FsyncSetting::Default => "default",
            FsyncSetting::Full => "FULL",
            FsyncSetting::None => "NONE",
        }
    }
}

#[derive(Debug, Clone)]
struct ExpectedIntegrity {
    count: i64,
    min_id: i64,
    max_id: i64,
    distinct_tags: i64,
    distinct_producers: i64,
    sum_val: i64,
}

#[derive(Debug, Clone)]
struct Measurement {
    total_ms: f64,
    work_ms: f64,
    close_ms: f64,
    append_ms: f64,
    app_create_ms: f64,
    commits: usize,
    fc_median_us: f64,
    fc_p95_us: f64,
    fc_max_us: f64,
    flush_median_us: f64,
    commit_median_us: f64,
    trig_rows: usize,
    trig_timeout: usize,
    trig_eof: usize,
    verified_rows: i64,
    verified_sum_val: i64,
    load_before: [f64; 3],
    load_after: [f64; 3],
}

fn get_loadavg() -> [f64; 3] {
    let mut vals = [0.0f64; 3];
    let rc = unsafe { libc::getloadavg(vals.as_mut_ptr(), 3) };
    if rc == 3 {
        vals
    } else {
        [-1.0, -1.0, -1.0]
    }
}

fn fmt_load(l: [f64; 3]) -> String {
    format!("{:.2},{:.2},{:.2}", l[0], l[1], l[2])
}

fn build_batches() -> Result<(Vec<RecordBatch>, ExpectedIntegrity), String> {
    let schema = Arc::new(Schema::new(vec![
        Field::new("event_id", DataType::Int64, false),
        Field::new("ts_us", DataType::Int64, false),
        Field::new("val", DataType::Int64, false),
        Field::new("tag", DataType::Utf8, false),
        Field::new("producer_id", DataType::Utf8, false),
        Field::new("ingested_at_us", DataType::Int64, false),
    ]));

    let tags: Vec<String> = (0..256).map(|i| format!("tag_{i:06}")).collect();
    let producers: Vec<String> = (0..4).map(|i| format!("prod_{i:05}")).collect();
    for t in &tags {
        assert_eq!(t.len(), 10, "tag must be 10 characters");
    }
    for p in &producers {
        assert_eq!(p.len(), 10, "producer_id must be 10 characters");
    }

    let mut batches = Vec::with_capacity(NUM_BATCHES);
    let mut sum_val: i64 = 0;

    for b in 0..NUM_BATCHES {
        let mut event_ids = Vec::with_capacity(ROWS_PER_BATCH);
        let mut ts_us = Vec::with_capacity(ROWS_PER_BATCH);
        let mut vals = Vec::with_capacity(ROWS_PER_BATCH);
        let mut tag_col = Vec::with_capacity(ROWS_PER_BATCH);
        let mut prod_col = Vec::with_capacity(ROWS_PER_BATCH);
        let mut ingested = Vec::with_capacity(ROWS_PER_BATCH);

        let base = (b * ROWS_PER_BATCH) as i64;
        for r in 0..ROWS_PER_BATCH {
            let id = base + r as i64;
            let ts = 1_700_000_000_000_000i64 + id * 100;
            let val = (id * 7 + 13) % 1_000_003;
            sum_val += val;
            event_ids.push(id);
            ts_us.push(ts);
            vals.push(val);
            tag_col.push(tags[(id as usize) % 256].as_str());
            prod_col.push(producers[(id as usize) % 4].as_str());
            ingested.push(ts + 500);
        }

        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(Int64Array::from(event_ids)),
                Arc::new(Int64Array::from(ts_us)),
                Arc::new(Int64Array::from(vals)),
                Arc::new(StringArray::from(tag_col)),
                Arc::new(StringArray::from(prod_col)),
                Arc::new(Int64Array::from(ingested)),
            ],
        )
        .map_err(|e| format!("RecordBatch::try_new failed: {e}"))?;
        batches.push(batch);
    }

    let expected = ExpectedIntegrity {
        count: TOTAL_ROWS,
        min_id: 0,
        max_id: TOTAL_ROWS - 1,
        distinct_tags: 256,
        distinct_producers: 4,
        sum_val,
    };
    Ok((batches, expected))
}

fn cleanup_db_files(db_path: &Path) {
    let _ = std::fs::remove_file(db_path);
    let wal = PathBuf::from(format!("{}.wal", db_path.display()));
    let _ = std::fs::remove_file(&wal);
    let tmp = PathBuf::from(format!("{}.tmp", db_path.display()));
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::remove_file(&tmp);
}

fn inspect_duckdb_settings(dir: &Path, fsync: FsyncSetting) -> Result<(), String> {
    let db_path = dir.join(format!("inspect_{}.duckdb", fsync.as_str()));
    cleanup_db_files(&db_path);
    let conn = Connection::open(&db_path).map_err(|e| format!("open inspect db: {e}"))?;
    let ver: String = conn
        .query_row("SELECT version()", [], |r| r.get(0))
        .map_err(|e| format!("SELECT version(): {e}"))?;
    match fsync {
        FsyncSetting::Default => {}
        FsyncSetting::Full => {
            conn.execute_batch("SET fsync_mode = 'FULL'")
                .map_err(|e| format!("SET fsync_mode = 'FULL' failed: {e}"))?;
        }
        FsyncSetting::None => {
            conn.execute_batch("SET fsync_mode = 'NONE'")
                .map_err(|e| format!("SET fsync_mode = 'NONE' failed: {e}"))?;
        }
    }
    println!("DUCKDB_INSPECT fsync_req={} version={ver}", fsync.as_str());
    let mut stmt = conn
        .prepare(
            "SELECT name, value FROM duckdb_settings() \
             WHERE name LIKE '%sync%' OR name LIKE '%checkpoint%' OR name LIKE '%wal%' \
             ORDER BY name",
        )
        .map_err(|e| format!("prepare settings: {e}"))?;
    let rows = stmt
        .query_map([], |r| {
            let name: String = r.get(0)?;
            let val: String = r.get(1)?;
            Ok((name, val))
        })
        .map_err(|e| format!("query settings: {e}"))?;
    for row in rows {
        let (name, val) = row.map_err(|e| format!("row: {e}"))?;
        println!("DUCKDB_SETTING fsync_req={} {name}={val}", fsync.as_str());
    }
    conn.close().map_err(|(_, e)| format!("close inspect: {e}"))?;
    cleanup_db_files(&db_path);
    Ok(())
}

fn verify_db(db_path: &Path, expected: &ExpectedIntegrity) -> Result<(i64, i64), String> {
    let conn = Connection::open(db_path).map_err(|e| format!("reopen verify db: {e}"))?;
    let (count, min_id, max_id, d_tags, d_prods, sum_val): (i64, i64, i64, i64, i64, i64) = conn
        .query_row(
            "SELECT COUNT(*), MIN(event_id), MAX(event_id), \
             COUNT(DISTINCT tag), COUNT(DISTINCT producer_id), \
             CAST(SUM(val) AS BIGINT) FROM events",
            [],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .map_err(|e| format!("verify query failed: {e}"))?;
    conn.close().map_err(|(_, e)| format!("close verify: {e}"))?;

    if count != expected.count
        || min_id != expected.min_id
        || max_id != expected.max_id
        || d_tags != expected.distinct_tags
        || d_prods != expected.distinct_producers
        || sum_val != expected.sum_val
    {
        return Err(format!(
            "integrity mismatch: got count={count} min={min_id} max={max_id} tags={d_tags} prods={d_prods} sum={sum_val}; \
             expected count={} min={} max={} tags={} prods={} sum={}",
            expected.count,
            expected.min_id,
            expected.max_id,
            expected.distinct_tags,
            expected.distinct_producers,
            expected.sum_val,
        ));
    }
    Ok((count, sum_val))
}

fn percentile_us(vals: &[f64], pct: f64) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    let mut v = vals.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    if (pct - 50.0).abs() < 1e-9 && n % 2 == 0 {
        return (v[n / 2 - 1] + v[n / 2]) / 2.0;
    }
    let idx = ((pct / 100.0) * ((n - 1) as f64)).round() as usize;
    v[idx.min(n - 1)]
}

fn measure_once(
    db_path: &Path,
    batches_template: &[RecordBatch],
    expected: &ExpectedIntegrity,
    mode: WriteMode,
    fsync: FsyncSetting,
    inject_commit_sleep_ms: u64,
    reuse_appender: bool,
) -> Result<Measurement, String> {
    cleanup_db_files(db_path);
    let load_before = get_loadavg();

    // Clone RecordBatch handles (Arc clones) before timing starts.
    let producer_batches: Vec<RecordBatch> = batches_template.to_vec();

    // Open fresh DB, create schema, apply settings BEFORE clock starts.
    let mut conn = Connection::open(db_path).map_err(|e| format!("Connection::open: {e}"))?;
    match fsync {
        FsyncSetting::Default => {}
        FsyncSetting::Full => {
            conn.execute_batch("SET fsync_mode = 'FULL'")
                .map_err(|e| format!("SET fsync_mode = 'FULL': {e}"))?;
        }
        FsyncSetting::None => {
            conn.execute_batch("SET fsync_mode = 'NONE'")
                .map_err(|e| format!("SET fsync_mode = 'NONE': {e}"))?;
        }
    }
    conn.execute_batch(CREATE_TABLE_SQL)
        .map_err(|e| format!("CREATE TABLE: {e}"))?;

    let (tx_chan, rx_chan) = bounded::<RecordBatch>(CHANNEL_CAP);
    let barrier = Arc::new(Barrier::new(2));
    let b_prod = barrier.clone();

    let prod_handle = thread::spawn(move || -> Result<(), String> {
        b_prod.wait();
        for batch in producer_batches {
            tx_chan
                .send(batch)
                .map_err(|e| format!("channel send failed: {e}"))?;
        }
        drop(tx_chan);
        Ok(())
    });

    // Synchronize writer and producer, then start clock immediately.
    barrier.wait();
    let t_total_start = Instant::now();

    let mut flush_commit_us: Vec<f64> = Vec::with_capacity(NUM_BATCHES);
    let mut flush_only_us: Vec<f64> = Vec::with_capacity(NUM_BATCHES);
    let mut commit_only_us: Vec<f64> = Vec::with_capacity(NUM_BATCHES);
    let mut append_ns: u128 = 0;
    let mut app_create_ns: u128 = 0;
    let mut commits: usize = 0;
    let mut trig_rows: usize = 0;
    let mut trig_timeout: usize = 0;
    let mut trig_eof: usize = 0;

    if reuse_appender {
        // Diagnostic-only mode to test whether reusing an Appender across explicit transactions works and alters timing.
        let t_a0 = Instant::now();
        let mut app = conn
            .appender("events")
            .map_err(|e| format!("reuse appender: {e}"))?;
        app_create_ns += t_a0.elapsed().as_nanos();
        match mode {
            WriteMode::PerBatch => {
                while let Ok(batch) = rx_chan.recv() {
                    conn.execute_batch("BEGIN TRANSACTION")
                        .map_err(|e| format!("BEGIN: {e}"))?;
                    let t_ap = Instant::now();
                    app.append_record_batch(batch)
                        .map_err(|e| format!("append_record_batch: {e}"))?;
                    append_ns += t_ap.elapsed().as_nanos();
                    let t_fc = Instant::now();
                    app.flush().map_err(|e| format!("flush: {e}"))?;
                    let f_dur = t_fc.elapsed();
                    if inject_commit_sleep_ms > 0 {
                        thread::sleep(Duration::from_millis(inject_commit_sleep_ms));
                    }
                    let t_c = Instant::now();
                    conn.execute_batch("COMMIT")
                        .map_err(|e| format!("COMMIT: {e}"))?;
                    let c_dur = t_c.elapsed();
                    let fc_dur = t_fc.elapsed();
                    flush_commit_us.push(fc_dur.as_secs_f64() * 1_000_000.0);
                    flush_only_us.push(f_dur.as_secs_f64() * 1_000_000.0);
                    commit_only_us.push(c_dur.as_secs_f64() * 1_000_000.0);
                    commits += 1;
                }
            }
            WriteMode::Gathered => {
                let mut closed = false;
                let mut group = Vec::with_capacity(128);
                while !closed {
                    let first = match rx_chan.recv() {
                        Ok(b) => b,
                        Err(_) => break,
                    };
                    let deadline = Instant::now() + Duration::from_millis(GATHER_TIMEOUT_MS);
                    let mut rows = first.num_rows();
                    group.clear();
                    group.push(first);
                    let mut hit_timeout = false;
                    while rows < GATHER_ROW_LIMIT {
                        match rx_chan.recv_deadline(deadline) {
                            Ok(b) => {
                                rows += b.num_rows();
                                group.push(b);
                            }
                            Err(RecvTimeoutError::Timeout) => {
                                hit_timeout = true;
                                break;
                            }
                            Err(RecvTimeoutError::Disconnected) => {
                                closed = true;
                                break;
                            }
                        }
                    }
                    if rows >= GATHER_ROW_LIMIT {
                        trig_rows += 1;
                    } else if hit_timeout {
                        trig_timeout += 1;
                    } else {
                        trig_eof += 1;
                    }
                    conn.execute_batch("BEGIN TRANSACTION")
                        .map_err(|e| format!("BEGIN: {e}"))?;
                    let t_ap = Instant::now();
                    for batch in group.drain(..) {
                        app.append_record_batch(batch)
                            .map_err(|e| format!("append_record_batch: {e}"))?;
                    }
                    append_ns += t_ap.elapsed().as_nanos();
                    let t_fc = Instant::now();
                    app.flush().map_err(|e| format!("flush: {e}"))?;
                    let f_dur = t_fc.elapsed();
                    if inject_commit_sleep_ms > 0 {
                        thread::sleep(Duration::from_millis(inject_commit_sleep_ms));
                    }
                    let t_c = Instant::now();
                    conn.execute_batch("COMMIT")
                        .map_err(|e| format!("COMMIT: {e}"))?;
                    let c_dur = t_c.elapsed();
                    let fc_dur = t_fc.elapsed();
                    flush_commit_us.push(fc_dur.as_secs_f64() * 1_000_000.0);
                    flush_only_us.push(f_dur.as_secs_f64() * 1_000_000.0);
                    commit_only_us.push(c_dur.as_secs_f64() * 1_000_000.0);
                    commits += 1;
                }
            }
        }
        drop(app);
    } else {
        match mode {
            WriteMode::PerBatch => {
                while let Ok(batch) = rx_chan.recv() {
                    let tx = conn.transaction().map_err(|e| format!("BEGIN: {e}"))?;
                    let t_a0 = Instant::now();
                    let mut app = tx
                        .appender("events")
                        .map_err(|e| format!("appender: {e}"))?;
                    app_create_ns += t_a0.elapsed().as_nanos();
                    let t_ap = Instant::now();
                    app.append_record_batch(batch)
                        .map_err(|e| format!("append_record_batch: {e}"))?;
                    append_ns += t_ap.elapsed().as_nanos();
                    let t_fc = Instant::now();
                    app.flush().map_err(|e| format!("flush: {e}"))?;
                    let f_dur = t_fc.elapsed();
                    drop(app);
                    if inject_commit_sleep_ms > 0 {
                        thread::sleep(Duration::from_millis(inject_commit_sleep_ms));
                    }
                    let t_c = Instant::now();
                    tx.commit().map_err(|e| format!("COMMIT: {e}"))?;
                    let c_dur = t_c.elapsed();
                    let fc_dur = t_fc.elapsed();
                    flush_commit_us.push(fc_dur.as_secs_f64() * 1_000_000.0);
                    flush_only_us.push(f_dur.as_secs_f64() * 1_000_000.0);
                    commit_only_us.push(c_dur.as_secs_f64() * 1_000_000.0);
                    commits += 1;
                }
            }
            WriteMode::Gathered => {
                let mut closed = false;
                let mut group: Vec<RecordBatch> = Vec::with_capacity(128);
                while !closed {
                    let first = match rx_chan.recv() {
                        Ok(b) => b,
                        Err(_) => break,
                    };
                    let deadline = Instant::now() + Duration::from_millis(GATHER_TIMEOUT_MS);
                    let mut rows = first.num_rows();
                    group.clear();
                    group.push(first);
                    let mut hit_timeout = false;
                    while rows < GATHER_ROW_LIMIT {
                        match rx_chan.recv_deadline(deadline) {
                            Ok(b) => {
                                rows += b.num_rows();
                                group.push(b);
                            }
                            Err(RecvTimeoutError::Timeout) => {
                                hit_timeout = true;
                                break;
                            }
                            Err(RecvTimeoutError::Disconnected) => {
                                closed = true;
                                break;
                            }
                        }
                    }
                    if rows >= GATHER_ROW_LIMIT {
                        trig_rows += 1;
                    } else if hit_timeout {
                        trig_timeout += 1;
                    } else {
                        trig_eof += 1;
                    }

                    let tx = conn.transaction().map_err(|e| format!("BEGIN: {e}"))?;
                    let t_a0 = Instant::now();
                    let mut app = tx
                        .appender("events")
                        .map_err(|e| format!("appender: {e}"))?;
                    app_create_ns += t_a0.elapsed().as_nanos();
                    let t_ap = Instant::now();
                    for batch in group.drain(..) {
                        app.append_record_batch(batch)
                            .map_err(|e| format!("append_record_batch: {e}"))?;
                    }
                    append_ns += t_ap.elapsed().as_nanos();
                    let t_fc = Instant::now();
                    app.flush().map_err(|e| format!("flush: {e}"))?;
                    let f_dur = t_fc.elapsed();
                    drop(app);
                    if inject_commit_sleep_ms > 0 {
                        thread::sleep(Duration::from_millis(inject_commit_sleep_ms));
                    }
                    let t_c = Instant::now();
                    tx.commit().map_err(|e| format!("COMMIT: {e}"))?;
                    let c_dur = t_c.elapsed();
                    let fc_dur = t_fc.elapsed();
                    flush_commit_us.push(fc_dur.as_secs_f64() * 1_000_000.0);
                    flush_only_us.push(f_dur.as_secs_f64() * 1_000_000.0);
                    commit_only_us.push(c_dur.as_secs_f64() * 1_000_000.0);
                    commits += 1;
                }
            }
        }
    }

    let work_ms = t_total_start.elapsed().as_secs_f64() * 1000.0;
    let t_close = Instant::now();
    conn.close().map_err(|(_, e)| format!("conn.close(): {e}"))?;
    let close_ms = t_close.elapsed().as_secs_f64() * 1000.0;
    let total_ms = t_total_start.elapsed().as_secs_f64() * 1000.0;

    prod_handle
        .join()
        .map_err(|_| "producer thread panicked".to_string())??;

    let load_after = get_loadavg();
    let (verified_rows, verified_sum_val) = verify_db(db_path, expected)?;
    cleanup_db_files(db_path);

    let fc_max_us = flush_commit_us
        .iter()
        .copied()
        .fold(0.0f64, |a, b| a.max(b));

    Ok(Measurement {
        total_ms,
        work_ms,
        close_ms,
        append_ms: (append_ns as f64) / 1_000_000.0,
        app_create_ms: (app_create_ns as f64) / 1_000_000.0,
        commits,
        fc_median_us: percentile_us(&flush_commit_us, 50.0),
        fc_p95_us: percentile_us(&flush_commit_us, 95.0),
        fc_max_us,
        flush_median_us: percentile_us(&flush_only_us, 50.0),
        commit_median_us: percentile_us(&commit_only_us, 50.0),
        trig_rows,
        trig_timeout,
        trig_eof,
        verified_rows,
        verified_sum_val,
        load_before,
        load_after,
    })
}

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Result<Self, String> {
        let base = env::temp_dir();
        let pid = std::process::id();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = base.join(format!("{prefix}_{pid}_{}", nanos % 1_000_000_000));
        std::fs::create_dir_all(&path)
            .map_err(|e| format!("create_dir_all {:?}: {e}", path))?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

struct LoadGuard {
    children: Vec<Child>,
    files: Vec<PathBuf>,
}

impl LoadGuard {
    fn start(exe: &Path, work_dir: &Path) -> Result<Self, String> {
        let cores = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let mut children = Vec::with_capacity(5);
        let mut files = Vec::with_capacity(4);

        let cpu_child = Command::new(exe)
            .args(["--worker-cpu", "--threads", &cores.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("spawn cpu worker: {e}"))?;
        println!("LOAD_START kind=cpu_spinner pid={} threads={cores}", cpu_child.id());
        children.push(cpu_child);

        for i in 0..4 {
            let file_path = work_dir.join(format!("load_sync_{i}.bin"));
            let disk_child = Command::new(exe)
                .args([
                    "--worker-disk",
                    "--file",
                    &file_path.to_string_lossy(),
                    "--size-mb",
                    "16",
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("spawn disk worker {i}: {e}"))?;
            println!(
                "LOAD_START kind=disk_syncer idx={i} pid={} file={} bound_mb=16",
                disk_child.id(),
                file_path.display()
            );
            children.push(disk_child);
            files.push(file_path);
        }

        // Allow load processes to ramp up CPU and disk queues before Run 1 starts.
        thread::sleep(Duration::from_millis(1500));
        println!("LOAD_WARMED load={}", fmt_load(get_loadavg()));
        Ok(Self { children, files })
    }

    fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        for child in &mut self.children {
            let pid = child.id();
            let _ = child.kill();
            let _ = child.wait();
            println!("LOAD_STOP pid={pid}");
        }
        self.children.clear();
        for f in &self.files {
            let _ = std::fs::remove_file(f);
        }
        self.files.clear();
        println!("LOAD_CLEANED load={}", fmt_load(get_loadavg()));
    }
}

impl Drop for LoadGuard {
    fn drop(&mut self) {
        if !self.children.is_empty() || !self.files.is_empty() {
            self.stop_inner();
        }
    }
}

fn worker_cpu(threads: usize) {
    let mut handles = Vec::with_capacity(threads);
    for tid in 0..threads {
        handles.push(thread::spawn(move || {
            let mut x: u64 = (tid as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(1);
            loop {
                for _ in 0..10_000 {
                    x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    x ^= x >> 33;
                }
                black_box(x);
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
}

fn worker_disk(file_path: &Path, size_mb: usize) -> Result<(), String> {
    let max_bytes = (size_mb as u64) * 1024 * 1024;
    let chunk_size = 64 * 1024;
    let mut buf = vec![0x5Au8; chunk_size];
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .read(true)
        .write(true)
        .open(file_path)
        .map_err(|e| format!("open disk load file {:?}: {e}", file_path))?;

    let mut pos: u64 = 0;
    let mut iter: u64 = 0;
    loop {
        if pos >= max_bytes {
            file.seek(SeekFrom::Start(0))
                .map_err(|e| format!("seek 0: {e}"))?;
            pos = 0;
        }
        buf[0..8].copy_from_slice(&iter.to_le_bytes());
        file.write_all(&buf).map_err(|e| format!("write_all: {e}"))?;
        file.sync_all().map_err(|e| format!("sync_all: {e}"))?;
        pos += chunk_size as u64;
        iter = iter.wrapping_add(1);
    }
}

fn summarize(vals: &[f64]) -> (f64, f64, f64, f64) {
    let mut v = vals.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    let med = if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    };
    let mean = v.iter().sum::<f64>() / (n as f64);
    (v[0], med, v[n - 1], mean)
}

fn print_measurement(part: &str, run: usize, order: &str, mode: WriteMode, m: &Measurement) {
    println!(
        "RUN part={part} run={run} mode={} order={order} total_ms={:.3} work_ms={:.3} close_ms={:.3} append_ms={:.3} app_create_ms={:.3} commits={} fc_med_us={:.2} fc_p95_us={:.2} fc_max_us={:.2} flush_med_us={:.2} commit_med_us={:.2} trig_rows={} trig_timeout={} trig_eof={} verified_rows={} verified_sum={} load_before={} load_after={}",
        mode.as_str(),
        m.total_ms,
        m.work_ms,
        m.close_ms,
        m.append_ms,
        m.app_create_ms,
        m.commits,
        m.fc_median_us,
        m.fc_p95_us,
        m.fc_max_us,
        m.flush_median_us,
        m.commit_median_us,
        m.trig_rows,
        m.trig_timeout,
        m.trig_eof,
        m.verified_rows,
        m.verified_sum_val,
        fmt_load(m.load_before),
        fmt_load(m.load_after),
    );
}

fn run_paired_part(
    part: &str,
    runs: usize,
    dir: &Path,
    batches: &[RecordBatch],
    expected: &ExpectedIntegrity,
    fsync: FsyncSetting,
    inject_commit_sleep_ms: u64,
    reuse_appender: bool,
) -> Result<(), String> {
    println!(
        "=== PART {part} (runs={runs} fsync={} inject_sleep_ms={inject_commit_sleep_ms} reuse_appender={reuse_appender}) ===",
        fsync.as_str()
    );
    let mut pb_totals = Vec::with_capacity(runs);
    let mut ga_totals = Vec::with_capacity(runs);
    let mut pb_fcs = Vec::with_capacity(runs);
    let mut ga_fcs = Vec::with_capacity(runs);
    let mut ratios = Vec::with_capacity(runs);

    for run in 1..=runs {
        let pb_first = run % 2 == 1;
        let order = if pb_first {
            "per_batch_first"
        } else {
            "gathered_first"
        };
        let pb_path = dir.join(format!("{part}_r{run}_pb.duckdb"));
        let ga_path = dir.join(format!("{part}_r{run}_ga.duckdb"));
        let (pb, ga) = if pb_first {
            let a = measure_once(
                &pb_path,
                batches,
                expected,
                WriteMode::PerBatch,
                fsync,
                inject_commit_sleep_ms,
                reuse_appender,
            )?;
            let b = measure_once(
                &ga_path,
                batches,
                expected,
                WriteMode::Gathered,
                fsync,
                inject_commit_sleep_ms,
                reuse_appender,
            )?;
            (a, b)
        } else {
            let b = measure_once(
                &ga_path,
                batches,
                expected,
                WriteMode::Gathered,
                fsync,
                inject_commit_sleep_ms,
                reuse_appender,
            )?;
            let a = measure_once(
                &pb_path,
                batches,
                expected,
                WriteMode::PerBatch,
                fsync,
                inject_commit_sleep_ms,
                reuse_appender,
            )?;
            (a, b)
        };

        print_measurement(part, run, order, WriteMode::PerBatch, &pb);
        print_measurement(part, run, order, WriteMode::Gathered, &ga);
        let ratio = pb.total_ms / ga.total_ms;
        println!(
            "PAIR part={part} run={run} order={order} pb_total_ms={:.3} ga_total_ms={:.3} ratio_pb_over_ga={:.4} pb_fc_med_us={:.2} ga_fc_med_us={:.2} load_end={}",
            pb.total_ms,
            ga.total_ms,
            ratio,
            pb.fc_median_us,
            ga.fc_median_us,
            fmt_load(get_loadavg()),
        );
        pb_totals.push(pb.total_ms);
        ga_totals.push(ga.total_ms);
        pb_fcs.push(pb.fc_median_us);
        ga_fcs.push(ga.fc_median_us);
        ratios.push(ratio);
    }

    let (pb_min, pb_med, pb_max, pb_mean) = summarize(&pb_totals);
    let (ga_min, ga_med, ga_max, ga_mean) = summarize(&ga_totals);
    let (pfc_min, pfc_med, pfc_max, _) = summarize(&pb_fcs);
    let (gfc_min, gfc_med, gfc_max, _) = summarize(&ga_fcs);
    let (r_min, r_med, r_max, r_mean) = summarize(&ratios);
    println!(
        "SUMMARY part={part} runs={runs} pb_total_ms_med={pb_med:.3} pb_total_ms_min={pb_min:.3} pb_total_ms_max={pb_max:.3} pb_total_ms_mean={pb_mean:.3} ga_total_ms_med={ga_med:.3} ga_total_ms_min={ga_min:.3} ga_total_ms_max={ga_max:.3} ga_total_ms_mean={ga_mean:.3} pb_fc_med_us_med={pfc_med:.2} pb_fc_med_us_min={pfc_min:.2} pb_fc_med_us_max={pfc_max:.2} ga_fc_med_us_med={gfc_med:.2} ga_fc_med_us_min={gfc_min:.2} ga_fc_med_us_max={gfc_max:.2} ratio_med={r_med:.4} ratio_min={r_min:.4} ratio_max={r_max:.4} ratio_mean={r_mean:.4}"
    );
    Ok(())
}

fn run_controls(dir: &Path, batches: &[RecordBatch], expected: &ExpectedIntegrity, runs: usize) -> Result<(), String> {
    println!("=== PERSISTENCE INTEGRITY CONTROL ===");
    let empty_path = dir.join("ctrl_empty.duckdb");
    cleanup_db_files(&empty_path);
    {
        let mut conn = Connection::open(&empty_path).map_err(|e| format!("open empty: {e}"))?;
        conn.execute_batch(CREATE_TABLE_SQL).map_err(|e| format!("ddl: {e}"))?;
        // Deliberate rolled-back transaction must leave 0 rows.
        {
            let tx = conn.transaction().map_err(|e| format!("tx: {e}"))?;
            let mut app = tx.appender("events").map_err(|e| format!("app: {e}"))?;
            app.append_record_batch(batches[0].clone()).map_err(|e| format!("append: {e}"))?;
            app.flush().map_err(|e| format!("flush: {e}"))?;
            drop(app);
            // drop tx without commit -> rollback
        }
        conn.close().map_err(|(_, e)| format!("close: {e}"))?;
    }
    {
        let conn = Connection::open(&empty_path).map_err(|e| format!("reopen empty: {e}"))?;
        let cnt: i64 = conn
            .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
            .map_err(|e| format!("count empty: {e}"))?;
        conn.close().map_err(|(_, e)| format!("close empty2: {e}"))?;
        if cnt != 0 {
            return Err(format!("rollback control failed: expected 0 rows, got {cnt}"));
        }
        println!("CTRL_ROLLBACK_EMPTY ok=true rows={cnt}");
    }
    cleanup_db_files(&empty_path);

    println!("=== NEGATIVE CONTROL (A/A: per_batch vs per_batch, default settings) ===");
    let mut aa_ratios = Vec::with_capacity(runs);
    for run in 1..=runs {
        let p1 = dir.join(format!("neg_r{run}_a1.duckdb"));
        let p2 = dir.join(format!("neg_r{run}_a2.duckdb"));
        let a1 = measure_once(&p1, batches, expected, WriteMode::PerBatch, FsyncSetting::Default, 0, false)?;
        let a2 = measure_once(&p2, batches, expected, WriteMode::PerBatch, FsyncSetting::Default, 0, false)?;
        let ratio = a1.total_ms / a2.total_ms;
        aa_ratios.push(ratio);
        println!(
            "NEG_CTRL run={run} arm1_ms={:.3} arm2_ms={:.3} ratio={:.4} arm1_fc_med_us={:.2} arm2_fc_med_us={:.2} load_end={}",
            a1.total_ms,
            a2.total_ms,
            ratio,
            a1.fc_median_us,
            a2.fc_median_us,
            fmt_load(get_loadavg()),
        );
    }
    let (r_min, r_med, r_max, r_mean) = summarize(&aa_ratios);
    println!("NEG_CTRL_SUMMARY runs={runs} ratio_min={r_min:.4} ratio_med={r_med:.4} ratio_max={r_max:.4} ratio_mean={r_mean:.4}");

    println!("=== POSITIVE CONTROL (synthetic +2ms/commit: per_batch vs gathered) ===");
    run_paired_part("POS_CTRL", runs, dir, batches, expected, FsyncSetting::Default, 2, false)?;
    Ok(())
}

fn run_diag_wal_sizes(dir: &Path, batches: &[RecordBatch], expected: &ExpectedIntegrity) -> Result<(), String> {
    println!("=== DIAGNOSTIC: PRE-CLOSE DB & WAL FILE SIZES (Part A & Part B) ===");
    for &fsync in &[FsyncSetting::Default, FsyncSetting::Full] {
        for &mode in &[WriteMode::PerBatch, WriteMode::Gathered] {
            let db_path = dir.join(format!("diag_wal_{}_{}.duckdb", fsync.as_str(), mode.as_str()));
            cleanup_db_files(&db_path);
            let mut conn = Connection::open(&db_path).map_err(|e| format!("open: {e}"))?;
            if fsync == FsyncSetting::Full {
                conn.execute_batch("SET fsync_mode = 'FULL'")
                    .map_err(|e| format!("set fsync: {e}"))?;
            }
            conn.execute_batch(CREATE_TABLE_SQL).map_err(|e| format!("ddl: {e}"))?;

            let mut commits = 0usize;
            match mode {
                WriteMode::PerBatch => {
                    for b in batches {
                        let tx = conn.transaction().map_err(|e| format!("tx: {e}"))?;
                        let mut app = tx.appender("events").map_err(|e| format!("app: {e}"))?;
                        app.append_record_batch(b.clone()).map_err(|e| format!("append: {e}"))?;
                        app.flush().map_err(|e| format!("flush: {e}"))?;
                        drop(app);
                        tx.commit().map_err(|e| format!("commit: {e}"))?;
                        commits += 1;
                    }
                }
                WriteMode::Gathered => {
                    let mut idx = 0usize;
                    while idx < batches.len() {
                        let mut rows = 0usize;
                        let start = idx;
                        while idx < batches.len() && rows < GATHER_ROW_LIMIT {
                            rows += batches[idx].num_rows();
                            idx += 1;
                        }
                        let tx = conn.transaction().map_err(|e| format!("tx: {e}"))?;
                        let mut app = tx.appender("events").map_err(|e| format!("app: {e}"))?;
                        for b in &batches[start..idx] {
                            app.append_record_batch(b.clone()).map_err(|e| format!("append: {e}"))?;
                        }
                        app.flush().map_err(|e| format!("flush: {e}"))?;
                        drop(app);
                        tx.commit().map_err(|e| format!("commit: {e}"))?;
                        commits += 1;
                    }
                }
            }
            let wal_path = PathBuf::from(format!("{}.wal", db_path.display()));
            let pre_db_bytes = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
            let pre_wal_bytes = std::fs::metadata(&wal_path).map(|m| m.len()).unwrap_or(0);
            let t_close = Instant::now();
            conn.close().map_err(|(_, e)| format!("close: {e}"))?;
            let close_ms = t_close.elapsed().as_secs_f64() * 1000.0;
            let post_db_bytes = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
            let post_wal_bytes = std::fs::metadata(&wal_path).map(|m| m.len()).unwrap_or(0);
            let (rows, _) = verify_db(&db_path, expected)?;
            cleanup_db_files(&db_path);
            println!(
                "DIAG_WAL fsync={} mode={} commits={} pre_db_bytes={} pre_wal_bytes={} close_ms={:.3} post_db_bytes={} post_wal_bytes={} verified_rows={}",
                fsync.as_str(),
                mode.as_str(),
                commits,
                pre_db_bytes,
                pre_wal_bytes,
                close_ms,
                post_db_bytes,
                post_wal_bytes,
                rows
            );
        }
    }
    Ok(())
}

fn parse_flag_val<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let mut i = 0;
    while i + 1 < args.len() {
        if args[i] == name {
            return Some(args[i + 1].as_str());
        }
        i += 1;
    }
    None
}

fn main() {
    if let Err(e) = real_main() {
        eprintln!("ERROR: {e}");
        std::process::exit(1);
    }
}

fn real_main() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        return Err(
            "usage: k05 <inspect|controls|part-a|part-b|part-c-and-after|diag-wal|diag-reuse|all|--worker-cpu|--worker-disk>"
                .to_string(),
        );
    }

    match args[1].as_str() {
        "--worker-cpu" => {
            let threads: usize = parse_flag_val(&args, "--threads")
                .unwrap_or("4")
                .parse()
                .map_err(|e| format!("{e}"))?;
            worker_cpu(threads);
            return Ok(());
        }
        "--worker-disk" => {
            let file = PathBuf::from(
                parse_flag_val(&args, "--file").ok_or("missing --file")?,
            );
            let size_mb: usize = parse_flag_val(&args, "--size-mb")
                .unwrap_or("16")
                .parse()
                .map_err(|e| format!("{e}"))?;
            return worker_disk(&file, size_mb);
        }
        _ => {}
    }

    let exe = env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let work_dir = TempDirGuard::new("k05_work")?;
    println!("WORK_DIR path={}", work_dir.path().display());

    let t_build = Instant::now();
    let (batches, expected) = build_batches()?;
    println!(
        "WORKLOAD_BUILT batches={} rows_per_batch={} total_rows={} expected_sum_val={} build_ms={:.2}",
        batches.len(),
        ROWS_PER_BATCH,
        expected.count,
        expected.sum_val,
        t_build.elapsed().as_secs_f64() * 1000.0
    );

    match args[1].as_str() {
        "inspect" => {
            inspect_duckdb_settings(work_dir.path(), FsyncSetting::Default)?;
            inspect_duckdb_settings(work_dir.path(), FsyncSetting::Full)?;
            Ok(())
        }
        "controls" => {
            let runs: usize = parse_flag_val(&args, "--runs")
                .unwrap_or("3")
                .parse()
                .map_err(|e| format!("{e}"))?;
            run_controls(work_dir.path(), &batches, &expected, runs)
        }
        "part-a" => {
            let runs: usize = parse_flag_val(&args, "--runs")
                .unwrap_or("10")
                .parse()
                .map_err(|e| format!("{e}"))?;
            inspect_duckdb_settings(work_dir.path(), FsyncSetting::Default)?;
            run_paired_part("A", runs, work_dir.path(), &batches, &expected, FsyncSetting::Default, 0, false)
        }
        "part-b" => {
            let runs: usize = parse_flag_val(&args, "--runs")
                .unwrap_or("5")
                .parse()
                .map_err(|e| format!("{e}"))?;
            inspect_duckdb_settings(work_dir.path(), FsyncSetting::Full)?;
            run_paired_part("B", runs, work_dir.path(), &batches, &expected, FsyncSetting::Full, 0, false)
        }
        "part-c-and-after" => {
            let runs_c: usize = parse_flag_val(&args, "--runs-c")
                .unwrap_or("5")
                .parse()
                .map_err(|e| format!("{e}"))?;
            let runs_after: usize = parse_flag_val(&args, "--runs-after")
                .unwrap_or("10")
                .parse()
                .map_err(|e| format!("{e}"))?;
            let load = LoadGuard::start(&exe, work_dir.path())?;
            let c_res = run_paired_part("C", runs_c, work_dir.path(), &batches, &expected, FsyncSetting::Default, 0, false);
            load.stop();
            c_res?;
            run_paired_part("A_after_C", runs_after, work_dir.path(), &batches, &expected, FsyncSetting::Default, 0, false)
        }
        "diag-wal" => run_diag_wal_sizes(work_dir.path(), &batches, &expected),
        "diag-reuse" => {
            let runs: usize = parse_flag_val(&args, "--runs")
                .unwrap_or("3")
                .parse()
                .map_err(|e| format!("{e}"))?;
            run_paired_part("DIAG_REUSE_A", runs, work_dir.path(), &batches, &expected, FsyncSetting::Default, 0, true)
        }
        "diag-nosync" => {
            let runs: usize = parse_flag_val(&args, "--runs")
                .unwrap_or("3")
                .parse()
                .map_err(|e| format!("{e}"))?;
            inspect_duckdb_settings(work_dir.path(), FsyncSetting::None)?;
            run_paired_part("DIAG_NOSYNC", runs, work_dir.path(), &batches, &expected, FsyncSetting::None, 0, false)
        }
        "all" => {
            inspect_duckdb_settings(work_dir.path(), FsyncSetting::Default)?;
            inspect_duckdb_settings(work_dir.path(), FsyncSetting::Full)?;
            run_controls(work_dir.path(), &batches, &expected, 3)?;
            run_paired_part("A", 10, work_dir.path(), &batches, &expected, FsyncSetting::Default, 0, false)?;
            run_paired_part("B", 5, work_dir.path(), &batches, &expected, FsyncSetting::Full, 0, false)?;
            let load = LoadGuard::start(&exe, work_dir.path())?;
            let c_res = run_paired_part("C", 5, work_dir.path(), &batches, &expected, FsyncSetting::Default, 0, false);
            load.stop();
            c_res?;
            run_paired_part("A_after_C", 10, work_dir.path(), &batches, &expected, FsyncSetting::Default, 0, false)?;
            run_diag_wal_sizes(work_dir.path(), &batches, &expected)?;
            Ok(())
        }
        other => Err(format!("unknown subcommand: {other}")),
    }
}
