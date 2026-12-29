use crossbeam_channel::{RecvTimeoutError, bounded};
use duckdb::arrow::array::{
    ArrayRef, BinaryBuilder, BooleanBuilder, Float64Builder, Int32Builder, Int64Builder,
    StringBuilder,
};
use duckdb::arrow::datatypes::{DataType, Field, Schema};
use duckdb::arrow::record_batch::RecordBatch;
use duckdb::{Connection, params};
use k03::{
    Envelope, EventRow, SCHEMA_VERSION, TABLE_NAME, WireMessage, access_rkyv, decode_postcard,
    encode_postcard, encode_rkyv,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

// ============================================================================
// Constants, PRNG, Statistics, Temp DB Directory
// ============================================================================

const TOTAL_ROWS: usize = 100_000;
const NUM_PRODUCERS: usize = 4;
const CHANNEL_CAP: usize = 16_384;
const COMMIT_ROWS: usize = 50_000;
const COMMIT_INTERVAL: Duration = Duration::from_millis(250);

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
        let dir = std::env::temp_dir().join(format!("k03_{tag}_{pid}_{seq}"));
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
// Pre-generated Dataset & Ground Truth
// ============================================================================

struct GroundTruth {
    row_count: i64,
    sum_event_id: i64,
    sum_user_id: i64,
    sum_latency_x100: i64,
    score_non_null: i64,
    sum_score_x1000: i64,
    error_count: i64,
    sum_status_code: i64,
    distinct_services: i64,
    distinct_endpoints: i64,
    trace_non_null: i64,
    distinct_traces: i64,
    sum_payload_bytes: i64,
    spot_rows: Vec<EventRow>,
}

struct Dataset {
    /// 4 slices of 25,000 WireMessages, one per producer thread.
    producer_chunks: Arc<Vec<Vec<WireMessage>>>,
    gt: GroundTruth,
    mean_rkyv_bytes: f64,
    mean_postcard_bytes: f64,
}

fn generate_dataset(total_rows: usize) -> Dataset {
    // 8 strings of exact length 12
    const SERVICES: [&str; 8] = [
        "svc_auth_001",
        "svc_bill_002",
        "svc_cart_003",
        "svc_edge_004",
        "svc_feed_005",
        "svc_gate_006",
        "svc_mail_007",
        "svc_srch_008",
    ];
    // 8 strings of exact length 28
    const ENDPOINTS: [&str; 8] = [
        "/api/v1/auth/session/refresh",
        "/api/v1/billing/invoice/list",
        "/api/v1/cart/checkout/submit",
        "/api/v1/edge/routing/resolve",
        "/api/v1/feed/timeline/stream",
        "/api/v1/gateway/health/probe",
        "/api/v1/mailer/dispatch/send",
        "/api/v1/search/index/execute",
    ];
    for s in SERVICES {
        assert_eq!(s.len(), 12);
    }
    for e in ENDPOINTS {
        assert_eq!(e.len(), 28);
    }
    assert_eq!(TABLE_NAME.len(), 16);

    const STATUSES: [i32; 6] = [200, 201, 204, 400, 404, 500];

    let mut rng = SplitMix64::new(0x03_D001);

    // Build exact 10% null mask for score and exact 20% null mask for trace_id, shuffled.
    let mut score_is_null: Vec<bool> = (0..total_rows).map(|i| i % 10 == 0).collect();
    let mut trace_is_null: Vec<bool> = (0..total_rows).map(|i| i % 5 == 0).collect();
    for i in (1..total_rows).rev() {
        let j = rng.next_usize(i + 1);
        score_is_null.swap(i, j);
        let k = rng.next_usize(i + 1);
        trace_is_null.swap(i, k);
    }

    let per_prod = total_rows / NUM_PRODUCERS;
    assert_eq!(per_prod * NUM_PRODUCERS, total_rows);
    let mut chunks: Vec<Vec<WireMessage>> = (0..NUM_PRODUCERS)
        .map(|_| Vec::with_capacity(per_prod))
        .collect();

    let mut sum_event_id: i64 = 0;
    let mut sum_user_id: i64 = 0;
    let mut sum_latency_x100: i64 = 0;
    let mut score_non_null: i64 = 0;
    let mut sum_score_x1000: i64 = 0;
    let mut error_count: i64 = 0;
    let mut sum_status_code: i64 = 0;
    let mut trace_non_null: i64 = 0;
    let mut spot_rows: Vec<EventRow> = Vec::new();

    let mut total_rkyv_bytes: usize = 0;
    let mut total_postcard_bytes: usize = 0;

    for i in 0..total_rows {
        let prod_id = (i % NUM_PRODUCERS) as u32;
        let event_id = (i as i64) + 1;
        let user_id = (rng.next_u64() % 10_000_000) as i64 + 1;
        let lat_centis = (rng.next_u64() % 100_000) as i64 + 1;
        let latency_ms = (lat_centis as f64) * 0.01;
        let score = if score_is_null[i] {
            None
        } else {
            let s_millis = (rng.next_u64() % 10_000) as i64;
            score_non_null += 1;
            sum_score_x1000 += s_millis;
            Some((s_millis as f64) * 0.001)
        };
        let status_code = STATUSES[rng.next_usize(STATUSES.len())];
        let is_error = status_code >= 500;
        let service = SERVICES[rng.next_usize(SERVICES.len())].to_owned();
        let endpoint = ENDPOINTS[rng.next_usize(ENDPOINTS.len())].to_owned();

        // Unique 32-char lowercase hex trace_id in every non-null row
        let trace_id = if trace_is_null[i] {
            None
        } else {
            trace_non_null += 1;
            let hi = (event_id as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let lo = rng.next_u64();
            let s = format!("{hi:016x}{lo:016x}");
            debug_assert_eq!(s.len(), 32);
            Some(s)
        };

        let mut payload_tag = [0u8; 24];
        payload_tag[0..8].copy_from_slice(&rng.next_u64().to_le_bytes());
        payload_tag[8..16].copy_from_slice(&rng.next_u64().to_le_bytes());
        payload_tag[16..24].copy_from_slice(&rng.next_u64().to_le_bytes());

        sum_event_id += event_id;
        sum_user_id += user_id;
        sum_latency_x100 += lat_centis;
        if is_error {
            error_count += 1;
        }
        sum_status_code += status_code as i64;

        let row = EventRow {
            event_id,
            user_id,
            latency_ms,
            score,
            is_error,
            status_code,
            service,
            endpoint,
            trace_id,
            payload_tag,
        };
        if event_id == 1 || event_id == (total_rows as i64 / 2) || event_id == total_rows as i64 {
            spot_rows.push(row.clone());
        }

        let msg = WireMessage {
            envelope: Envelope {
                producer_id: prod_id,
                schema_version: SCHEMA_VERSION,
                timestamp: 1_735_430_000_000_000i64 + event_id * 100,
                table_name: TABLE_NAME.to_owned(),
            },
            row,
        };

        // Measure wire sizes on the first 2,000 rows to report mean encoded bytes
        if i < 2_000 {
            total_rkyv_bytes += encode_rkyv(&msg).len();
            total_postcard_bytes += encode_postcard(&msg).len();
        }

        chunks[prod_id as usize].push(msg);
    }

    let gt = GroundTruth {
        row_count: total_rows as i64,
        sum_event_id,
        sum_user_id,
        sum_latency_x100,
        score_non_null,
        sum_score_x1000,
        error_count,
        sum_status_code,
        distinct_services: 8,
        distinct_endpoints: 8,
        trace_non_null,
        distinct_traces: trace_non_null,
        sum_payload_bytes: (total_rows as i64) * 24,
        spot_rows,
    };

    Dataset {
        producer_chunks: Arc::new(chunks),
        gt,
        mean_rkyv_bytes: total_rkyv_bytes as f64 / 2_000.0,
        mean_postcard_bytes: total_postcard_bytes as f64 / 2_000.0,
    }
}

// ============================================================================
// Arrow Batch Builders for the Batch Path
// ============================================================================

fn arrow_schema() -> Arc<Schema> {
    Arc::new(Schema::new(vec![
        Field::new("event_id", DataType::Int64, false),
        Field::new("user_id", DataType::Int64, false),
        Field::new("latency_ms", DataType::Float64, false),
        Field::new("score", DataType::Float64, true),
        Field::new("is_error", DataType::Boolean, false),
        Field::new("status_code", DataType::Int32, false),
        Field::new("service", DataType::Utf8, false),
        Field::new("endpoint", DataType::Utf8, false),
        Field::new("trace_id", DataType::Utf8, true),
        Field::new("payload_tag", DataType::Binary, false),
    ]))
}

struct EventBatchBuilders {
    schema: Arc<Schema>,
    event_id: Int64Builder,
    user_id: Int64Builder,
    latency_ms: Float64Builder,
    score: Float64Builder,
    is_error: BooleanBuilder,
    status_code: Int32Builder,
    service: StringBuilder,
    endpoint: StringBuilder,
    trace_id: StringBuilder,
    payload_tag: BinaryBuilder,
}

impl EventBatchBuilders {
    fn new(schema: Arc<Schema>, cap: usize) -> Self {
        Self {
            schema,
            event_id: Int64Builder::with_capacity(cap),
            user_id: Int64Builder::with_capacity(cap),
            latency_ms: Float64Builder::with_capacity(cap),
            score: Float64Builder::with_capacity(cap),
            is_error: BooleanBuilder::with_capacity(cap),
            status_code: Int32Builder::with_capacity(cap),
            service: StringBuilder::with_capacity(cap, cap * 12),
            endpoint: StringBuilder::with_capacity(cap, cap * 28),
            trace_id: StringBuilder::with_capacity(cap, cap * 26),
            payload_tag: BinaryBuilder::with_capacity(cap, cap * 24),
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        event_id: i64,
        user_id: i64,
        latency_ms: f64,
        score: Option<f64>,
        is_error: bool,
        status_code: i32,
        service: &str,
        endpoint: &str,
        trace_id: Option<&str>,
        payload_tag: &[u8],
    ) {
        self.event_id.append_value(event_id);
        self.user_id.append_value(user_id);
        self.latency_ms.append_value(latency_ms);
        self.score.append_option(score);
        self.is_error.append_value(is_error);
        self.status_code.append_value(status_code);
        self.service.append_value(service);
        self.endpoint.append_value(endpoint);
        self.trace_id.append_option(trace_id);
        self.payload_tag.append_value(payload_tag);
    }

    fn finish(mut self) -> RecordBatch {
        let cols: Vec<ArrayRef> = vec![
            Arc::new(self.event_id.finish()),
            Arc::new(self.user_id.finish()),
            Arc::new(self.latency_ms.finish()),
            Arc::new(self.score.finish()),
            Arc::new(self.is_error.finish()),
            Arc::new(self.status_code.finish()),
            Arc::new(self.service.finish()),
            Arc::new(self.endpoint.finish()),
            Arc::new(self.trace_id.finish()),
            Arc::new(self.payload_tag.finish()),
        ];
        RecordBatch::try_new(self.schema, cols).expect("build RecordBatch")
    }
}

// ============================================================================
// Core Cell Execution
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WireFormat {
    Rkyv,
    Postcard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IngestPath {
    Row,
    Batch,
}

#[derive(Clone, Copy, Debug)]
enum CommitPolicy {
    ExactRows(usize),
    RowsOrTime { max_rows: usize, interval: Duration },
}

#[derive(Debug, Clone)]
struct CommitEvent {
    rows: usize,
    trigger: &'static str,
}

struct RunOutcome {
    elapsed: Duration,
    rows_ingested: usize,
    commits: Vec<CommitEvent>,
    verified: bool,
}

enum EncodedMsg {
    Rkyv(rkyv::util::AlignedVec),
    Postcard(Vec<u8>),
}

fn create_table(conn: &Connection) {
    let sql = format!(
        "CREATE TABLE {TABLE_NAME} (
            event_id BIGINT NOT NULL,
            user_id BIGINT NOT NULL,
            latency_ms DOUBLE NOT NULL,
            score DOUBLE,
            is_error BOOLEAN NOT NULL,
            status_code INTEGER NOT NULL,
            service VARCHAR NOT NULL,
            endpoint VARCHAR NOT NULL,
            trace_id VARCHAR,
            payload_tag BLOB NOT NULL
        );"
    );
    conn.execute_batch(&sql).expect("create table");
}

fn verify_db(conn: &Connection, gt: &GroundTruth) {
    let sql = format!(
        "SELECT
            COUNT(*),
            CAST(SUM(event_id) AS BIGINT),
            CAST(SUM(user_id) AS BIGINT),
            CAST(SUM(ROUND(latency_ms * 100.0)) AS BIGINT),
            COUNT(score),
            CAST(SUM(ROUND(score * 1000.0)) AS BIGINT),
            SUM(CASE WHEN is_error THEN 1 ELSE 0 END),
            CAST(SUM(status_code) AS BIGINT),
            COUNT(DISTINCT service),
            COUNT(DISTINCT endpoint),
            COUNT(trace_id),
            COUNT(DISTINCT trace_id),
            CAST(SUM(octet_length(payload_tag)) AS BIGINT)
         FROM {TABLE_NAME}"
    );
    let (
        cnt,
        sum_eid,
        sum_uid,
        sum_lat,
        sc_nn,
        sum_sc,
        err_cnt,
        sum_st,
        d_svc,
        d_ep,
        tr_nn,
        d_tr,
        sum_pl,
    ): (
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
    ) = conn
        .query_row(&sql, [], |r| {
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
                r.get(11)?,
                r.get(12)?,
            ))
        })
        .expect("aggregate verification query");

    assert_eq!(cnt, gt.row_count, "row_count mismatch");
    assert_eq!(sum_eid, gt.sum_event_id, "sum_event_id mismatch");
    assert_eq!(sum_uid, gt.sum_user_id, "sum_user_id mismatch");
    assert_eq!(sum_lat, gt.sum_latency_x100, "sum_latency mismatch");
    assert_eq!(sc_nn, gt.score_non_null, "score_non_null mismatch");
    assert_eq!(sum_sc, gt.sum_score_x1000, "sum_score mismatch");
    assert_eq!(err_cnt, gt.error_count, "error_count mismatch");
    assert_eq!(sum_st, gt.sum_status_code, "sum_status_code mismatch");
    assert_eq!(d_svc, gt.distinct_services, "distinct_services mismatch");
    assert_eq!(d_ep, gt.distinct_endpoints, "distinct_endpoints mismatch");
    assert_eq!(tr_nn, gt.trace_non_null, "trace_non_null mismatch");
    assert_eq!(d_tr, gt.distinct_traces, "distinct_traces mismatch");
    assert_eq!(sum_pl, gt.sum_payload_bytes, "sum_payload_bytes mismatch");

    // Exact field-by-field spot verification on first, middle, and last row
    for expected in &gt.spot_rows {
        let q = format!(
            "SELECT user_id, latency_ms, score, is_error, status_code, service, endpoint, trace_id, payload_tag
             FROM {TABLE_NAME} WHERE event_id = ?"
        );
        let (uid, lat, sc, is_err, st, svc, ep, tr, pl): (
            i64,
            f64,
            Option<f64>,
            bool,
            i32,
            String,
            String,
            Option<String>,
            Vec<u8>,
        ) = conn
            .query_row(&q, [expected.event_id], |r| {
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
                ))
            })
            .expect("spot row query");
        assert_eq!(uid, expected.user_id);
        assert!((lat - expected.latency_ms).abs() < 1e-9);
        match (sc, expected.score) {
            (Some(a), Some(b)) => assert!((a - b).abs() < 1e-9),
            (None, None) => {}
            _ => panic!("score nullness mismatch on event_id={}", expected.event_id),
        }
        assert_eq!(is_err, expected.is_error);
        assert_eq!(st, expected.status_code);
        assert_eq!(svc, expected.service);
        assert_eq!(ep, expected.endpoint);
        assert_eq!(tr, expected.trace_id);
        assert_eq!(pl.as_slice(), expected.payload_tag.as_slice());
    }
}

fn commit_row_window<'c>(
    conn: &'c Option<Connection>,
    appender: &mut Option<duckdb::Appender<'c>>,
    active_tx: &mut bool,
    batch_rows: &mut usize,
    trigger: &'static str,
    commits: &mut Vec<CommitEvent>,
) {
    if *batch_rows == 0 {
        return;
    }
    if let Some(c) = conn {
        if let Some(mut app) = appender.take() {
            app.flush().expect("row appender flush");
            drop(app);
        }
        if *active_tx {
            c.execute_batch("COMMIT;").expect("row commit");
            *active_tx = false;
        }
    }
    commits.push(CommitEvent {
        rows: *batch_rows,
        trigger,
    });
    *batch_rows = 0;
}

fn commit_batch_window(
    conn: &Option<Connection>,
    builders: &mut Option<EventBatchBuilders>,
    batch_rows: &mut usize,
    trigger: &'static str,
    commits: &mut Vec<CommitEvent>,
    no_db_checksum: &mut u64,
) {
    if *batch_rows == 0 {
        return;
    }
    let batch = builders
        .take()
        .expect("builders initialized when batch_rows > 0")
        .finish();
    assert_eq!(batch.num_rows(), *batch_rows);
    if let Some(c) = conn {
        c.execute_batch("BEGIN TRANSACTION;").expect("batch begin");
        {
            let mut app = c.appender(TABLE_NAME).expect("batch appender");
            app.append_record_batch(batch)
                .expect("append_record_batch");
            app.flush().expect("batch appender flush");
        }
        c.execute_batch("COMMIT;").expect("batch commit");
    } else {
        *no_db_checksum =
            no_db_checksum.wrapping_add(std::hint::black_box(batch.num_rows()) as u64);
    }
    commits.push(CommitEvent {
        rows: *batch_rows,
        trigger,
    });
    *batch_rows = 0;
}

fn run_cell(
    ds: &Dataset,
    fmt: WireFormat,
    path: IngestPath,
    policy: CommitPolicy,
    use_db: bool,
    pace_every_rows: Option<(usize, Duration)>,
    limit_per_producer: Option<usize>,
) -> RunOutcome {
    let tmp = if use_db {
        Some(TempDbDir::new("cell"))
    } else {
        None
    };
    let conn = tmp.as_ref().map(|t| {
        let c = Connection::open(&t.db_path).expect("open temp duckdb");
        create_table(&c);
        c
    });

    let (tx, rx) = bounded::<EncodedMsg>(CHANNEL_CAP);
    let ready_barrier = Arc::new(Barrier::new(NUM_PRODUCERS + 1));
    let go_barrier = Arc::new(Barrier::new(NUM_PRODUCERS + 1));

    let mut handles = Vec::with_capacity(NUM_PRODUCERS);
    for prod_idx in 0..NUM_PRODUCERS {
        let chunks = Arc::clone(&ds.producer_chunks);
        let tx_p = tx.clone();
        let rb = Arc::clone(&ready_barrier);
        let gb = Arc::clone(&go_barrier);
        handles.push(thread::spawn(move || {
            let slice = &chunks[prod_idx];
            let count = limit_per_producer.unwrap_or(slice.len()).min(slice.len());
            rb.wait();
            gb.wait();
            for (idx, msg) in slice[..count].iter().enumerate() {
                if let Some((every, pause)) = pace_every_rows {
                    if idx > 0 && idx % every == 0 {
                        thread::sleep(pause);
                    }
                }
                let encoded = match fmt {
                    WireFormat::Rkyv => EncodedMsg::Rkyv(encode_rkyv(msg)),
                    WireFormat::Postcard => EncodedMsg::Postcard(encode_postcard(msg)),
                };
                tx_p.send(encoded).expect("send encoded msg");
            }
        }));
    }
    drop(tx);

    // Wait until all 4 producer threads are spawned and ready, then start clock before releasing them.
    ready_barrier.wait();
    let t0 = Instant::now();
    go_barrier.wait();

    let mut commits: Vec<CommitEvent> = Vec::new();
    let mut rows_ingested: usize = 0;
    let mut batch_rows: usize = 0;
    let mut no_db_checksum: u64 = 0;

    let (max_rows, maybe_interval) = match policy {
        CommitPolicy::ExactRows(n) => (n, None),
        CommitPolicy::RowsOrTime { max_rows, interval } => (max_rows, Some(interval)),
    };
    let mut deadline = maybe_interval.map(|iv| Instant::now() + iv);

    match path {
        IngestPath::Row => {
            let mut active_tx = false;
            let mut appender: Option<duckdb::Appender<'_>> = None;

            loop {
                let recv_res = match deadline {
                    Some(dl) => rx.recv_deadline(dl),
                    None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };

                match recv_res {
                    Ok(msg) => {
                        if batch_rows == 0 {
                            if let Some(c) = &conn {
                                c.execute_batch("BEGIN TRANSACTION;").expect("row begin");
                                active_tx = true;
                                appender = Some(c.appender(TABLE_NAME).expect("row appender"));
                            }
                        }

                        match msg {
                            EncodedMsg::Rkyv(bytes) => {
                                let arch = access_rkyv(&bytes).expect("rkyv validate");
                                assert_eq!(arch.envelope.schema_version.to_native(), SCHEMA_VERSION);
                                assert_eq!(arch.envelope.table_name.as_str(), TABLE_NAME);
                                let eid = arch.row.event_id.to_native();
                                let uid = arch.row.user_id.to_native();
                                let lat = arch.row.latency_ms.to_native();
                                let sc = arch.row.score.as_ref().map(|v| v.to_native());
                                let is_err = arch.row.is_error;
                                let st = arch.row.status_code.to_native();
                                let svc = arch.row.service.as_str();
                                let ep = arch.row.endpoint.as_str();
                                let tr = arch.row.trace_id.as_ref().map(|s| s.as_str());
                                let pl = arch.row.payload_tag.as_slice();
                                if let Some(app) = appender.as_mut() {
                                    app.append_row(params![
                                        eid, uid, lat, sc, is_err, st, svc, ep, tr, pl
                                    ])
                                    .expect("append_row rkyv");
                                } else {
                                    no_db_checksum = no_db_checksum.wrapping_add(
                                        eid as u64 ^ (svc.len() as u64) ^ (pl[0] as u64),
                                    );
                                }
                            }
                            EncodedMsg::Postcard(bytes) => {
                                let decoded = decode_postcard(&bytes).expect("postcard decode");
                                assert_eq!(decoded.envelope.schema_version, SCHEMA_VERSION);
                                assert_eq!(decoded.envelope.table_name, TABLE_NAME);
                                let r = &decoded.row;
                                if let Some(app) = appender.as_mut() {
                                    app.append_row(params![
                                        r.event_id,
                                        r.user_id,
                                        r.latency_ms,
                                        r.score,
                                        r.is_error,
                                        r.status_code,
                                        r.service.as_str(),
                                        r.endpoint.as_str(),
                                        r.trace_id.as_deref(),
                                        r.payload_tag.as_slice()
                                    ])
                                    .expect("append_row postcard");
                                } else {
                                    no_db_checksum = no_db_checksum.wrapping_add(
                                        r.event_id as u64
                                            ^ (r.service.len() as u64)
                                            ^ (r.payload_tag[0] as u64),
                                    );
                                }
                            }
                        }

                        rows_ingested += 1;
                        batch_rows += 1;

                        if batch_rows >= max_rows {
                            commit_row_window(
                                &conn,
                                &mut appender,
                                &mut active_tx,
                                &mut batch_rows,
                                "rows",
                                &mut commits,
                            );
                            if let Some(iv) = maybe_interval {
                                deadline = Some(Instant::now() + iv);
                            }
                        } else if let Some(dl) = deadline {
                            if (batch_rows & 63) == 0 && Instant::now() >= dl {
                                commit_row_window(
                                    &conn,
                                    &mut appender,
                                    &mut active_tx,
                                    &mut batch_rows,
                                    "timer",
                                    &mut commits,
                                );
                                deadline = Some(Instant::now() + maybe_interval.unwrap());
                            }
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        if batch_rows > 0 {
                            commit_row_window(
                                &conn,
                                &mut appender,
                                &mut active_tx,
                                &mut batch_rows,
                                "timer",
                                &mut commits,
                            );
                        }
                        if let Some(iv) = maybe_interval {
                            deadline = Some(Instant::now() + iv);
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => {
                        if batch_rows > 0 {
                            commit_row_window(
                                &conn,
                                &mut appender,
                                &mut active_tx,
                                &mut batch_rows,
                                "eof",
                                &mut commits,
                            );
                        }
                        break;
                    }
                }
            }
        }
        IngestPath::Batch => {
            let schema = arrow_schema();
            let init_cap = max_rows.min(COMMIT_ROWS);
            let mut builders: Option<EventBatchBuilders> = None;

            loop {
                let recv_res = match deadline {
                    Some(dl) => rx.recv_deadline(dl),
                    None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };

                match recv_res {
                    Ok(msg) => {
                        let b = builders
                            .get_or_insert_with(|| EventBatchBuilders::new(Arc::clone(&schema), init_cap));

                        match msg {
                            EncodedMsg::Rkyv(bytes) => {
                                let arch = access_rkyv(&bytes).expect("rkyv validate");
                                assert_eq!(arch.envelope.schema_version.to_native(), SCHEMA_VERSION);
                                assert_eq!(arch.envelope.table_name.as_str(), TABLE_NAME);
                                b.push(
                                    arch.row.event_id.to_native(),
                                    arch.row.user_id.to_native(),
                                    arch.row.latency_ms.to_native(),
                                    arch.row.score.as_ref().map(|v| v.to_native()),
                                    arch.row.is_error,
                                    arch.row.status_code.to_native(),
                                    arch.row.service.as_str(),
                                    arch.row.endpoint.as_str(),
                                    arch.row.trace_id.as_ref().map(|s| s.as_str()),
                                    arch.row.payload_tag.as_slice(),
                                );
                            }
                            EncodedMsg::Postcard(bytes) => {
                                let decoded = decode_postcard(&bytes).expect("postcard decode");
                                assert_eq!(decoded.envelope.schema_version, SCHEMA_VERSION);
                                assert_eq!(decoded.envelope.table_name, TABLE_NAME);
                                let r = &decoded.row;
                                b.push(
                                    r.event_id,
                                    r.user_id,
                                    r.latency_ms,
                                    r.score,
                                    r.is_error,
                                    r.status_code,
                                    r.service.as_str(),
                                    r.endpoint.as_str(),
                                    r.trace_id.as_deref(),
                                    r.payload_tag.as_slice(),
                                );
                            }
                        }

                        rows_ingested += 1;
                        batch_rows += 1;

                        if batch_rows >= max_rows {
                            commit_batch_window(
                                &conn,
                                &mut builders,
                                &mut batch_rows,
                                "rows",
                                &mut commits,
                                &mut no_db_checksum,
                            );
                            if let Some(iv) = maybe_interval {
                                deadline = Some(Instant::now() + iv);
                            }
                        } else if let Some(dl) = deadline {
                            if (batch_rows & 63) == 0 && Instant::now() >= dl {
                                commit_batch_window(
                                    &conn,
                                    &mut builders,
                                    &mut batch_rows,
                                    "timer",
                                    &mut commits,
                                    &mut no_db_checksum,
                                );
                                deadline = Some(Instant::now() + maybe_interval.unwrap());
                            }
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        if batch_rows > 0 {
                            commit_batch_window(
                                &conn,
                                &mut builders,
                                &mut batch_rows,
                                "timer",
                                &mut commits,
                                &mut no_db_checksum,
                            );
                        }
                        if let Some(iv) = maybe_interval {
                            deadline = Some(Instant::now() + iv);
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => {
                        if batch_rows > 0 {
                            commit_batch_window(
                                &conn,
                                &mut builders,
                                &mut batch_rows,
                                "eof",
                                &mut commits,
                                &mut no_db_checksum,
                            );
                        }
                        break;
                    }
                }
            }
        }
    }

    let elapsed = t0.elapsed();
    std::hint::black_box(no_db_checksum);

    for h in handles {
        h.join().expect("join producer");
    }

    let verified = if let Some(c) = &conn {
        if limit_per_producer.is_none() {
            verify_db(c, &ds.gt);
            true
        } else {
            let cnt: i64 = c
                .query_row(&format!("SELECT COUNT(*) FROM {TABLE_NAME}"), [], |r| r.get(0))
                .expect("count query");
            assert_eq!(cnt as usize, rows_ingested);
            true
        }
    } else {
        false
    };

    drop(conn);
    drop(tmp);

    RunOutcome {
        elapsed,
        rows_ingested,
        commits,
        verified,
    }
}

fn format_commits(commits: &[CommitEvent]) -> String {
    commits
        .iter()
        .map(|c| format!("{}:{}", c.trigger, c.rows))
        .collect::<Vec<_>>()
        .join(",")
}

#[derive(Clone, Copy)]
struct CellSpec {
    name: &'static str,
    fmt: WireFormat,
    path: IngestPath,
}

const CELLS: [CellSpec; 4] = [
    CellSpec {
        name: "rkyv_row",
        fmt: WireFormat::Rkyv,
        path: IngestPath::Row,
    },
    CellSpec {
        name: "rkyv_batch",
        fmt: WireFormat::Rkyv,
        path: IngestPath::Batch,
    },
    CellSpec {
        name: "postcard_row",
        fmt: WireFormat::Postcard,
        path: IngestPath::Row,
    },
    CellSpec {
        name: "postcard_batch",
        fmt: WireFormat::Postcard,
        path: IngestPath::Batch,
    },
];

/// Balanced permutations of the 4 cells so every cell appears equally across
/// positions 0..3 and row/batch relative order alternates cleanly.
const PERMUTATIONS: [[usize; 4]; 8] = [
    [0, 1, 2, 3],
    [1, 0, 3, 2],
    [2, 3, 0, 1],
    [3, 2, 1, 0],
    [0, 2, 1, 3],
    [3, 1, 2, 0],
    [1, 3, 0, 2],
    [2, 0, 3, 1],
];

fn run_series(series_name: &str, ds: &Dataset, policy: CommitPolicy, rounds: usize) {
    println!("=== SERIES: {} (rounds={}) ===", series_name, rounds);

    let mut rps_by_cell: [Vec<f64>; 4] = [
        Vec::with_capacity(rounds),
        Vec::with_capacity(rounds),
        Vec::with_capacity(rounds),
        Vec::with_capacity(rounds),
    ];
    let mut rkyv_ratios = Vec::with_capacity(rounds);
    let mut postcard_ratios = Vec::with_capacity(rounds);

    for round in 0..rounds {
        let perm = PERMUTATIONS[round % PERMUTATIONS.len()];
        let order_names: Vec<&str> = perm.iter().map(|&i| CELLS[i].name).collect();
        println!(
            "series_{}_round_order: round={} order={}",
            series_name,
            round + 1,
            order_names.join(",")
        );

        let mut round_rps = [0.0f64; 4];
        for &cell_idx in &perm {
            let cell = CELLS[cell_idx];
            let out = run_cell(ds, cell.fmt, cell.path, policy, true, None, None);
            assert_eq!(out.rows_ingested, TOTAL_ROWS);
            assert!(out.verified);
            let rps = out.rows_ingested as f64 / out.elapsed.as_secs_f64();
            round_rps[cell_idx] = rps;
            rps_by_cell[cell_idx].push(rps);
            println!(
                "series_{}_run: round={} cell={} elapsed_ms={:.3} rows_per_sec={:.2} commits={} triggers=[{}] verified={}",
                series_name,
                round + 1,
                cell.name,
                out.elapsed.as_secs_f64() * 1000.0,
                rps,
                out.commits.len(),
                format_commits(&out.commits),
                out.verified
            );
        }

        let rkyv_ratio = round_rps[1] / round_rps[0];
        let postcard_ratio = round_rps[3] / round_rps[2];
        rkyv_ratios.push(rkyv_ratio);
        postcard_ratios.push(postcard_ratio);
        println!(
            "series_{}_round_ratio: round={} rkyv_batch_over_row={:.4} postcard_batch_over_row={:.4}",
            series_name,
            round + 1,
            rkyv_ratio,
            postcard_ratio
        );
    }

    let mut medians = [0.0f64; 4];
    for (idx, cell) in CELLS.iter().enumerate() {
        let st = stats_f64(&rps_by_cell[idx]);
        medians[idx] = st.median;
        println!(
            "series_{}_summary: cell={} runs={} min={:.2} q1={:.2} median={:.2} q3={:.2} max={:.2} iqr={:.2}",
            series_name, cell.name, rounds, st.min, st.q1, st.median, st.q3, st.max, st.iqr
        );
    }

    let rkyv_r_st = stats_f64(&rkyv_ratios);
    let post_r_st = stats_f64(&postcard_ratios);
    println!(
        "series_{}_ratio_summary: format=rkyv ratio_of_medians={:.4} round_ratio_min={:.4} round_ratio_med={:.4} round_ratio_max={:.4} round_ratio_iqr={:.4}",
        series_name,
        medians[1] / medians[0],
        rkyv_r_st.min,
        rkyv_r_st.median,
        rkyv_r_st.max,
        rkyv_r_st.iqr
    );
    println!(
        "series_{}_ratio_summary: format=postcard ratio_of_medians={:.4} round_ratio_min={:.4} round_ratio_med={:.4} round_ratio_max={:.4} round_ratio_iqr={:.4}",
        series_name,
        medians[3] / medians[2],
        post_r_st.min,
        post_r_st.median,
        post_r_st.max,
        post_r_st.iqr
    );
}

fn run_controls(ds: &Dataset) {
    println!("=== CONTROLS ===");

    // Control 1 (Negative / absent-DB): encode + channel + decode (+ Arrow build) with no DuckDB
    for cell in CELLS {
        let mut rps_list = Vec::with_capacity(3);
        for run in 1..=3 {
            let out = run_cell(
                ds,
                cell.fmt,
                cell.path,
                CommitPolicy::ExactRows(COMMIT_ROWS),
                false,
                None,
                None,
            );
            assert_eq!(out.rows_ingested, TOTAL_ROWS);
            let rps = out.rows_ingested as f64 / out.elapsed.as_secs_f64();
            rps_list.push(rps);
            println!(
                "control_neg_no_db: cell={} run={} elapsed_ms={:.3} rows_per_sec={:.2}",
                cell.name,
                run,
                out.elapsed.as_secs_f64() * 1000.0,
                rps
            );
        }
        let st = stats_f64(&rps_list);
        println!(
            "control_neg_no_db_summary: cell={} min={:.2} median={:.2} max={:.2}",
            cell.name, st.min, st.median, st.max
        );
    }

    // Control 2 (Positive commit overhead): 5,000 rows committed as 1x5000 vs 100x50
    {
        let out_1 = run_cell(
            ds,
            WireFormat::Rkyv,
            IngestPath::Batch,
            CommitPolicy::ExactRows(5_000),
            true,
            None,
            Some(1_250), // 4 * 1,250 = 5,000 rows
        );
        let rps_1 = out_1.rows_ingested as f64 / out_1.elapsed.as_secs_f64();
        println!(
            "control_pos_commit_1x5000: rows={} commits={} elapsed_ms={:.3} rows_per_sec={:.2} triggers=[{}]",
            out_1.rows_ingested,
            out_1.commits.len(),
            out_1.elapsed.as_secs_f64() * 1000.0,
            rps_1,
            format_commits(&out_1.commits)
        );

        let out_100 = run_cell(
            ds,
            WireFormat::Rkyv,
            IngestPath::Batch,
            CommitPolicy::ExactRows(50),
            true,
            None,
            Some(1_250),
        );
        let rps_100 = out_100.rows_ingested as f64 / out_100.elapsed.as_secs_f64();
        println!(
            "control_pos_commit_100x50: rows={} commits={} elapsed_ms={:.3} rows_per_sec={:.2} slowdown={:.2}x",
            out_100.rows_ingested,
            out_100.commits.len(),
            out_100.elapsed.as_secs_f64() * 1000.0,
            rps_100,
            rps_1 / rps_100
        );
    }

    // Control 3 (Positive timer trigger): pace 4,000 rows over ~600ms so 250ms timer MUST fire
    {
        // Each producer sends 1,000 rows, sleeping 60ms every 100 rows => ~600ms total
        let out = run_cell(
            ds,
            WireFormat::Rkyv,
            IngestPath::Batch,
            CommitPolicy::RowsOrTime {
                max_rows: COMMIT_ROWS,
                interval: COMMIT_INTERVAL,
            },
            true,
            Some((100, Duration::from_millis(60))),
            Some(1_000),
        );
        let timer_commits = out.commits.iter().filter(|c| c.trigger == "timer").count();
        assert!(
            timer_commits >= 2,
            "expected >= 2 timer-triggered commits in paced control, got {timer_commits}"
        );
        println!(
            "control_pos_paced_timer: rows={} elapsed_ms={:.3} commits={} timer_commits={} triggers=[{}]",
            out.rows_ingested,
            out.elapsed.as_secs_f64() * 1000.0,
            out.commits.len(),
            timer_commits,
            format_commits(&out.commits)
        );
    }
}

fn run_diag_breakdown(ds: &Dataset) {
    println!("=== DIAG BREAKDOWN (100,000 ROWS) ===");
    let all_msgs: Vec<&WireMessage> = ds
        .producer_chunks
        .iter()
        .flat_map(|c| c.iter())
        .collect();
    assert_eq!(all_msgs.len(), TOTAL_ROWS);

    // 1. Single-thread encode + decode only (no channel, no Arrow, no DB)
    {
        let t0 = Instant::now();
        let encoded: Vec<_> = all_msgs.iter().map(|m| encode_rkyv(m)).collect();
        let t_enc = t0.elapsed();

        let t1 = Instant::now();
        let mut chk: u64 = 0;
        for b in &encoded {
            let a = access_rkyv(b).unwrap();
            chk = chk.wrapping_add(a.row.event_id.to_native() as u64);
        }
        let t_dec = t1.elapsed();
        std::hint::black_box(chk);

        let t2 = Instant::now();
        let schema = arrow_schema();
        let mut batches = Vec::new();
        for chunk in encoded.chunks(COMMIT_ROWS) {
            let mut b = EventBatchBuilders::new(Arc::clone(&schema), COMMIT_ROWS);
            for bytes in chunk {
                let arch = access_rkyv(bytes).unwrap();
                b.push(
                    arch.row.event_id.to_native(),
                    arch.row.user_id.to_native(),
                    arch.row.latency_ms.to_native(),
                    arch.row.score.as_ref().map(|v| v.to_native()),
                    arch.row.is_error,
                    arch.row.status_code.to_native(),
                    arch.row.service.as_str(),
                    arch.row.endpoint.as_str(),
                    arch.row.trace_id.as_ref().map(|s| s.as_str()),
                    arch.row.payload_tag.as_slice(),
                );
            }
            batches.push(b.finish());
        }
        let t_arrow = t2.elapsed();

        println!(
            "diag_st_rkyv: enc_ms={:.3} dec_only_ms={:.3} dec_plus_arrow_ms={:.3}",
            t_enc.as_secs_f64() * 1000.0,
            t_dec.as_secs_f64() * 1000.0,
            t_arrow.as_secs_f64() * 1000.0
        );

        // DuckDB append_record_batch only (prebuilt Arrow batches, 2 commits)
        let tmp = TempDbDir::new("diag_batch");
        let conn = Connection::open(&tmp.db_path).unwrap();
        create_table(&conn);
        let t3 = Instant::now();
        for batch in batches {
            conn.execute_batch("BEGIN TRANSACTION;").unwrap();
            {
                let mut app = conn.appender(TABLE_NAME).unwrap();
                app.append_record_batch(batch).unwrap();
                app.flush().unwrap();
            }
            conn.execute_batch("COMMIT;").unwrap();
        }
        let t_db_batch = t3.elapsed();
        verify_db(&conn, &ds.gt);
        println!(
            "diag_st_duckdb_batch_only: elapsed_ms={:.3} rows_per_sec={:.2}",
            t_db_batch.as_secs_f64() * 1000.0,
            TOTAL_ROWS as f64 / t_db_batch.as_secs_f64()
        );
    }

    // 2. Single-thread postcard encode + decode + Arrow + DuckDB append_row only
    {
        let t0 = Instant::now();
        let encoded: Vec<_> = all_msgs.iter().map(|m| encode_postcard(m)).collect();
        let t_enc = t0.elapsed();

        let t1 = Instant::now();
        let mut chk: u64 = 0;
        for b in &encoded {
            let m = decode_postcard(b).unwrap();
            chk = chk.wrapping_add(m.row.event_id as u64);
        }
        let t_dec = t1.elapsed();
        std::hint::black_box(chk);

        let t2 = Instant::now();
        let schema = arrow_schema();
        for chunk in encoded.chunks(COMMIT_ROWS) {
            let mut b = EventBatchBuilders::new(Arc::clone(&schema), COMMIT_ROWS);
            for bytes in chunk {
                let m = decode_postcard(bytes).unwrap();
                let r = &m.row;
                b.push(
                    r.event_id,
                    r.user_id,
                    r.latency_ms,
                    r.score,
                    r.is_error,
                    r.status_code,
                    r.service.as_str(),
                    r.endpoint.as_str(),
                    r.trace_id.as_deref(),
                    r.payload_tag.as_slice(),
                );
            }
            std::hint::black_box(b.finish());
        }
        let t_arrow = t2.elapsed();

        println!(
            "diag_st_postcard: enc_ms={:.3} dec_only_ms={:.3} dec_plus_arrow_ms={:.3}",
            t_enc.as_secs_f64() * 1000.0,
            t_dec.as_secs_f64() * 1000.0,
            t_arrow.as_secs_f64() * 1000.0
        );

        // DuckDB append_row only (direct from in-memory WireMessages, 2 commits)
        let tmp = TempDbDir::new("diag_row");
        let conn = Connection::open(&tmp.db_path).unwrap();
        create_table(&conn);
        let t3 = Instant::now();
        for chunk in all_msgs.chunks(COMMIT_ROWS) {
            conn.execute_batch("BEGIN TRANSACTION;").unwrap();
            {
                let mut app = conn.appender(TABLE_NAME).unwrap();
                for msg in chunk {
                    let r = &msg.row;
                    app.append_row(params![
                        r.event_id,
                        r.user_id,
                        r.latency_ms,
                        r.score,
                        r.is_error,
                        r.status_code,
                        r.service.as_str(),
                        r.endpoint.as_str(),
                        r.trace_id.as_deref(),
                        r.payload_tag.as_slice()
                    ])
                    .unwrap();
                }
                app.flush().unwrap();
            }
            conn.execute_batch("COMMIT;").unwrap();
        }
        let t_db_row = t3.elapsed();
        verify_db(&conn, &ds.gt);
        println!(
            "diag_st_duckdb_row_only: elapsed_ms={:.3} rows_per_sec={:.2}",
            t_db_row.as_secs_f64() * 1000.0,
            TOTAL_ROWS as f64 / t_db_row.as_secs_f64()
        );
    }

    // 3. Re-check no_db multi-threaded 5 times per cell to see variance & channel contention
    for cell in CELLS {
        for run in 1..=5 {
            let out = run_cell(
                ds,
                cell.fmt,
                cell.path,
                CommitPolicy::ExactRows(COMMIT_ROWS),
                false,
                None,
                None,
            );
            println!(
                "diag_mt_no_db: cell={} run={} elapsed_ms={:.3} rows_per_sec={:.2}",
                cell.name,
                run,
                out.elapsed.as_secs_f64() * 1000.0,
                out.rows_ingested as f64 / out.elapsed.as_secs_f64()
            );
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--diag-breakdown") {
        let ds = generate_dataset(TOTAL_ROWS);
        run_diag_breakdown(&ds);
        return;
    }
    let main_rounds: usize = args
        .windows(2)
        .find(|w| w[0] == "--main-rounds")
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(15);
    let second_rounds: usize = args
        .windows(2)
        .find(|w| w[0] == "--second-rounds")
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(5);

    let ds = generate_dataset(TOTAL_ROWS);
    println!(
        "k03_meta: rows={} producers={} channel_cap={} main_rounds={} second_rounds={} mean_rkyv_bytes={:.2} mean_postcard_bytes={:.2} temp_dir={}",
        TOTAL_ROWS,
        NUM_PRODUCERS,
        CHANNEL_CAP,
        main_rounds,
        second_rounds,
        ds.mean_rkyv_bytes,
        ds.mean_postcard_bytes,
        std::env::temp_dir().display()
    );

    run_controls(&ds);
    run_series("main", &ds, CommitPolicy::ExactRows(COMMIT_ROWS), main_rounds);
    run_series(
        "second",
        &ds,
        CommitPolicy::RowsOrTime {
            max_rows: COMMIT_ROWS,
            interval: COMMIT_INTERVAL,
        },
        second_rounds,
    );
}
