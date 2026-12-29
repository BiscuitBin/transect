use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crossbeam_channel::{RecvTimeoutError, bounded};
use duckdb::arrow::array::{
    ArrayRef, BinaryBuilder, BooleanBuilder, Float64Builder, Int32Builder, Int64Builder,
    StringBuilder,
};
use duckdb::arrow::datatypes::{DataType, Field, Schema};
use duckdb::arrow::record_batch::RecordBatch;
use duckdb::{Connection, params};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

const TABLE_NAME: &str = "events_telemetry";
const SCHEMA_VERSION: u16 = 1;
const NUM_PRODUCERS: usize = 4;
const TOTAL_ROWS: usize = 100_000;
const ROWS_PER_PRODUCER: usize = TOTAL_ROWS / NUM_PRODUCERS;
const CHANNEL_CAPACITY: usize = 16_384;
const COMMIT_ROWS: usize = 50_000;
const COMMIT_INTERVAL: Duration = Duration::from_millis(250);
const RNG_SEED: u64 = 0x4B30_335F_5345_4544; // "K03_SEED"

const SERVICES: [&str; 8] = [
    "auth-svc-001",
    "bill-svc-002",
    "cart-svc-003",
    "feed-svc-004",
    "mail-svc-005",
    "note-svc-006",
    "push-svc-007",
    "srch-svc-008",
];

const ENDPOINTS: [&str; 8] = [
    "/api/v1/auth/session/refresh",
    "/api/v1/billing/invoice/list",
    "/api/v1/catalog/items/search",
    "/api/v1/checkout/order/apply",
    "/api/v1/messages/inbox/fetch",
    "/api/v1/profile/settings/put",
    "/api/v1/reports/metrics/dump",
    "/api/v1/workers/jobs/enqueue",
];

const STATUS_CODES: [i32; 8] = [200, 201, 204, 304, 400, 404, 500, 503];

const CREATE_TABLE_SQL: &str = "
CREATE TABLE events_telemetry (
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
);
";

static RUN_SEQ: AtomicU64 = AtomicU64::new(0);

mod fixed_bytes_24 {
    use serde::{Deserializer, Serializer, de};

    pub fn serialize<S: Serializer>(val: &[u8; 24], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(val)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<[u8; 24], D::Error> {
        struct Bytes24Visitor;
        impl<'de> de::Visitor<'de> for Bytes24Visitor {
            type Value = [u8; 24];

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a 24-byte slice")
            }

            fn visit_bytes<E: de::Error>(self, v: &[u8]) -> Result<Self::Value, E> {
                v.try_into().map_err(|_| E::invalid_length(v.len(), &self))
            }
        }
        deserializer.deserialize_bytes(Bytes24Visitor)
    }
}

mod borrowed_bytes_24 {
    use serde::{Deserializer, de};

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<&'de [u8], D::Error> {
        struct BorrowedBytes24Visitor;
        impl<'de> de::Visitor<'de> for BorrowedBytes24Visitor {
            type Value = &'de [u8];

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a borrowed 24-byte slice")
            }

            fn visit_borrowed_bytes<E: de::Error>(self, v: &'de [u8]) -> Result<Self::Value, E> {
                if v.len() == 24 {
                    Ok(v)
                } else {
                    Err(E::invalid_length(v.len(), &self))
                }
            }
        }
        deserializer.deserialize_bytes(BorrowedBytes24Visitor)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
struct Envelope {
    producer_id: u32,
    schema_version: u16,
    timestamp: i64,
    table_name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
struct EventRow {
    event_id: i64,
    user_id: i64,
    latency_ms: f64,
    score: Option<f64>,
    is_error: bool,
    status_code: i32,
    service: String,
    endpoint: String,
    trace_id: Option<String>,
    #[serde(with = "fixed_bytes_24")]
    payload_tag: [u8; 24],
}

#[derive(Clone, Debug, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
struct WireMessage {
    envelope: Envelope,
    row: EventRow,
}

#[derive(Debug, Deserialize)]
struct EnvelopeBorrow<'a> {
    producer_id: u32,
    schema_version: u16,
    timestamp: i64,
    #[serde(borrow)]
    table_name: &'a str,
}

#[derive(Debug, Deserialize)]
struct EventRowBorrow<'a> {
    event_id: i64,
    user_id: i64,
    latency_ms: f64,
    score: Option<f64>,
    is_error: bool,
    status_code: i32,
    #[serde(borrow)]
    service: &'a str,
    #[serde(borrow)]
    endpoint: &'a str,
    #[serde(borrow)]
    trace_id: Option<&'a str>,
    #[serde(with = "borrowed_bytes_24")]
    payload_tag: &'a [u8],
}

#[derive(Debug, Deserialize)]
struct WireMessageBorrow<'a> {
    #[serde(borrow)]
    envelope: EnvelopeBorrow<'a>,
    #[serde(borrow)]
    row: EventRowBorrow<'a>,
}

#[derive(Clone)]
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        mix64(self.state)
    }
}

/// Bijective 64-bit mixing function (SplitMix64 finalizer).
fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

struct ExpectedStats {
    row_count: i64,
    min_event_id: i64,
    max_event_id: i64,
    sum_event_id: i128,
    sum_user_id: i128,
    sum_latency_centis: i128,
    non_null_score_count: i64,
    sum_score_millis: i128,
    error_count: i64,
    sum_status_code: i128,
    distinct_services: i64,
    sum_service_bytes: i64,
    distinct_endpoints: i64,
    sum_endpoint_bytes: i64,
    non_null_trace_count: i64,
    trace_len: i64,
    payload_len: i64,
}

struct Dataset {
    per_producer: Vec<Vec<WireMessage>>,
    by_event_id: Vec<EventRow>,
    expected: ExpectedStats,
}

impl Dataset {
    fn generate(total_rows: usize) -> Self {
        assert_eq!(TABLE_NAME.len(), 16, "table name must be 16 chars");
        assert_eq!(
            total_rows % NUM_PRODUCERS,
            0,
            "total_rows must be divisible by NUM_PRODUCERS"
        );
        for s in SERVICES {
            assert_eq!(s.len(), 12, "service string must be 12 chars: {s}");
        }
        for e in ENDPOINTS {
            assert_eq!(e.len(), 28, "endpoint string must be 28 chars: {e}");
        }

        let per_prod = total_rows / NUM_PRODUCERS;
        let mut rng = SplitMix64::new(RNG_SEED ^ (total_rows as u64));
        let mut per_producer = Vec::with_capacity(NUM_PRODUCERS);
        let mut by_event_id = Vec::with_capacity(total_rows);

        let mut sum_event_id: i128 = 0;
        let mut sum_user_id: i128 = 0;
        let mut sum_latency_centis: i128 = 0;
        let mut non_null_score_count: i64 = 0;
        let mut sum_score_millis: i128 = 0;
        let mut error_count: i64 = 0;
        let mut sum_status_code: i128 = 0;
        let mut non_null_trace_count: i64 = 0;

        for p in 0..NUM_PRODUCERS {
            let mut msgs = Vec::with_capacity(per_prod);
            for i in 0..per_prod {
                let event_id = (p * per_prod + i) as i64;
                let user_id = (rng.next_u64() % 1_000_000 + 1) as i64;
                let latency_centis = (rng.next_u64() % 100_000) as i64;
                let latency_ms = (latency_centis as f64) / 100.0;

                let score = if i % 10 == 0 {
                    None
                } else {
                    let millis = (rng.next_u64() % 10_000) as i64;
                    non_null_score_count += 1;
                    sum_score_millis += i128::from(millis);
                    Some((millis as f64) / 1000.0)
                };

                let status_code = STATUS_CODES[(rng.next_u64() as usize) & 7];
                let is_error = status_code >= 500;
                let service = SERVICES[(rng.next_u64() as usize) & 7].to_string();
                let endpoint = ENDPOINTS[(rng.next_u64() as usize) & 7].to_string();

                let trace_id = if i % 5 == 0 {
                    None
                } else {
                    let hi = rng.next_u64();
                    let lo = mix64((event_id as u64).wrapping_add(0x1234_5678_9ABC_DEF0));
                    let hex = format!("{hi:016x}{lo:016x}");
                    debug_assert_eq!(hex.len(), 32);
                    non_null_trace_count += 1;
                    Some(hex)
                };

                let mut payload_tag = [0u8; 24];
                payload_tag[0..8].copy_from_slice(&rng.next_u64().to_le_bytes());
                payload_tag[8..16].copy_from_slice(&rng.next_u64().to_le_bytes());
                payload_tag[16..24].copy_from_slice(&rng.next_u64().to_le_bytes());

                sum_event_id += i128::from(event_id);
                sum_user_id += i128::from(user_id);
                sum_latency_centis += i128::from(latency_centis);
                if is_error {
                    error_count += 1;
                }
                sum_status_code += i128::from(status_code);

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
                by_event_id.push(row.clone());

                let envelope = Envelope {
                    producer_id: p as u32,
                    schema_version: SCHEMA_VERSION,
                    timestamp: 1_700_000_000_000_000 + event_id,
                    table_name: TABLE_NAME.to_string(),
                };
                msgs.push(WireMessage { envelope, row });
            }
            per_producer.push(msgs);
        }

        let expected = ExpectedStats {
            row_count: total_rows as i64,
            min_event_id: 0,
            max_event_id: (total_rows as i64) - 1,
            sum_event_id,
            sum_user_id,
            sum_latency_centis,
            non_null_score_count,
            sum_score_millis,
            error_count,
            sum_status_code,
            distinct_services: 8,
            sum_service_bytes: (total_rows as i64) * 12,
            distinct_endpoints: 8,
            sum_endpoint_bytes: (total_rows as i64) * 28,
            non_null_trace_count,
            trace_len: 32,
            payload_len: 24,
        };

        Self {
            per_producer,
            by_event_id,
            expected,
        }
    }

    fn total_rows(&self) -> usize {
        self.by_event_id.len()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum WireFormat {
    Rkyv,
    PostcardOwned,
    PostcardBorrowed,
}

impl WireFormat {
    fn as_str(self) -> &'static str {
        match self {
            WireFormat::Rkyv => "rkyv",
            WireFormat::PostcardOwned => "postcard",
            WireFormat::PostcardBorrowed => "postcard_borrowed",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum IngestPath {
    Row,
    Batch,
}

impl IngestPath {
    fn as_str(self) -> &'static str {
        match self {
            IngestPath::Row => "row",
            IngestPath::Batch => "batch",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Cell {
    format: WireFormat,
    path: IngestPath,
}

impl Cell {
    fn label(self) -> String {
        format!("{}_{}", self.format.as_str(), self.path.as_str())
    }
}

#[derive(Clone, Copy, Debug)]
struct CommitPolicy {
    max_rows: usize,
    max_interval: Option<Duration>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommitTrigger {
    RowLimit,
    TimeLimit,
    Eof,
}

impl CommitTrigger {
    fn as_str(self) -> &'static str {
        match self {
            CommitTrigger::RowLimit => "row_limit",
            CommitTrigger::TimeLimit => "time_limit",
            CommitTrigger::Eof => "eof",
        }
    }
}

#[derive(Clone, Debug)]
struct CommitRecord {
    rows: usize,
    trigger: CommitTrigger,
}

#[derive(Clone, Copy, Debug)]
struct RunOptions {
    commit_policy: CommitPolicy,
    prealloc_builders: bool,
    reuse_appender: bool,
    inject_commit_delay: Option<Duration>,
    producer_pace_total: Option<Duration>,
    full_row_verify: bool,
}

struct RunOutcome {
    rows: usize,
    elapsed: Duration,
    rps: f64,
    commits: Vec<CommitRecord>,
    row_hash_xor: u64,
    full_scan_done: bool,
    envelope_checksum: u64,
}

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(tag: &str) -> Result<Self, String> {
        let seq = RUN_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = process::id();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = env::temp_dir().join(format!("k03_{tag}_{pid}_{nanos}_{seq}"));
        fs::create_dir_all(&dir).map_err(|e| format!("create temp dir {}: {e}", dir.display()))?;
        Ok(Self { path: dir })
    }

    fn db_path(&self) -> PathBuf {
        self.path.join("bench.duckdb")
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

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

struct ArrowBatchBuilders {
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

impl ArrowBatchBuilders {
    fn new(max_rows: usize, prealloc: bool) -> Self {
        if prealloc {
            Self {
                event_id: Int64Builder::with_capacity(max_rows),
                user_id: Int64Builder::with_capacity(max_rows),
                latency_ms: Float64Builder::with_capacity(max_rows),
                score: Float64Builder::with_capacity(max_rows),
                is_error: BooleanBuilder::with_capacity(max_rows),
                status_code: Int32Builder::with_capacity(max_rows),
                service: StringBuilder::with_capacity(max_rows, max_rows * 12),
                endpoint: StringBuilder::with_capacity(max_rows, max_rows * 28),
                trace_id: StringBuilder::with_capacity(max_rows, max_rows * 26),
                payload_tag: BinaryBuilder::with_capacity(max_rows, max_rows * 24),
            }
        } else {
            Self {
                event_id: Int64Builder::new(),
                user_id: Int64Builder::new(),
                latency_ms: Float64Builder::new(),
                score: Float64Builder::new(),
                is_error: BooleanBuilder::new(),
                status_code: Int32Builder::new(),
                service: StringBuilder::new(),
                endpoint: StringBuilder::new(),
                trace_id: StringBuilder::new(),
                payload_tag: BinaryBuilder::new(),
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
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

    fn finish(mut self, schema: &Arc<Schema>) -> Result<RecordBatch, String> {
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
        RecordBatch::try_new(schema.clone(), cols).map_err(|e| format!("RecordBatch::try_new: {e}"))
    }
}

#[inline]
fn check_envelope(
    producer_id: u32,
    schema_version: u16,
    timestamp: i64,
    table_name: &str,
    checksum: &mut u64,
) -> Result<(), String> {
    if schema_version != SCHEMA_VERSION
        || producer_id >= NUM_PRODUCERS as u32
        || table_name != TABLE_NAME
        || timestamp <= 0
    {
        return Err(format!(
            "invalid envelope: producer_id={producer_id} schema_version={schema_version} timestamp={timestamp} table_name={table_name}"
        ));
    }
    *checksum = checksum.wrapping_add((timestamp as u64) ^ u64::from(producer_id));
    Ok(())
}

enum EncodedMsg {
    Rkyv(rkyv::util::AlignedVec),
    Postcard(Vec<u8>),
}

#[inline]
fn append_msg_to_row_appender(
    format: WireFormat,
    msg: &EncodedMsg,
    app: &mut duckdb::Appender<'_>,
    env_checksum: &mut u64,
) -> Result<(), String> {
    match (format, msg) {
        (WireFormat::Rkyv, EncodedMsg::Rkyv(bytes)) => {
            let archived = rkyv::access::<ArchivedWireMessage, rkyv::rancor::Error>(bytes.as_slice())
                .map_err(|e| format!("rkyv::access failed: {e}"))?;
            check_envelope(
                archived.envelope.producer_id.to_native(),
                archived.envelope.schema_version.to_native(),
                archived.envelope.timestamp.to_native(),
                archived.envelope.table_name.as_str(),
                env_checksum,
            )?;
            let r = &archived.row;
            let event_id = r.event_id.to_native();
            let user_id = r.user_id.to_native();
            let latency_ms = r.latency_ms.to_native();
            let score = r.score.as_ref().map(|v| v.to_native());
            let is_error = r.is_error;
            let status_code = r.status_code.to_native();
            let service = r.service.as_str();
            let endpoint = r.endpoint.as_str();
            let trace_id = r.trace_id.as_deref();
            let payload_tag: &[u8] = r.payload_tag.as_slice();
            app.append_row(params![
                event_id,
                user_id,
                latency_ms,
                score,
                is_error,
                status_code,
                service,
                endpoint,
                trace_id,
                payload_tag
            ])
            .map_err(|e| format!("append_row (rkyv): {e}"))
        }
        (WireFormat::PostcardOwned, EncodedMsg::Postcard(bytes)) => {
            let decoded: WireMessage = postcard::from_bytes(bytes.as_slice())
                .map_err(|e| format!("postcard::from_bytes failed: {e}"))?;
            check_envelope(
                decoded.envelope.producer_id,
                decoded.envelope.schema_version,
                decoded.envelope.timestamp,
                decoded.envelope.table_name.as_str(),
                env_checksum,
            )?;
            let r = &decoded.row;
            let payload_tag: &[u8] = r.payload_tag.as_slice();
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
                payload_tag
            ])
            .map_err(|e| format!("append_row (postcard): {e}"))
        }
        (WireFormat::PostcardBorrowed, EncodedMsg::Postcard(bytes)) => {
            let decoded: WireMessageBorrow<'_> = postcard::from_bytes(bytes.as_slice())
                .map_err(|e| format!("postcard::from_bytes (borrowed) failed: {e}"))?;
            check_envelope(
                decoded.envelope.producer_id,
                decoded.envelope.schema_version,
                decoded.envelope.timestamp,
                decoded.envelope.table_name,
                env_checksum,
            )?;
            let r = &decoded.row;
            app.append_row(params![
                r.event_id,
                r.user_id,
                r.latency_ms,
                r.score,
                r.is_error,
                r.status_code,
                r.service,
                r.endpoint,
                r.trace_id,
                r.payload_tag
            ])
            .map_err(|e| format!("append_row (postcard_borrowed): {e}"))
        }
        _ => Err("mismatched wire format and encoded message".to_string()),
    }
}

#[inline]
fn append_msg_to_builders(
    format: WireFormat,
    msg: &EncodedMsg,
    builders: &mut ArrowBatchBuilders,
    env_checksum: &mut u64,
) -> Result<(), String> {
    match (format, msg) {
        (WireFormat::Rkyv, EncodedMsg::Rkyv(bytes)) => {
            let archived = rkyv::access::<ArchivedWireMessage, rkyv::rancor::Error>(bytes.as_slice())
                .map_err(|e| format!("rkyv::access failed: {e}"))?;
            check_envelope(
                archived.envelope.producer_id.to_native(),
                archived.envelope.schema_version.to_native(),
                archived.envelope.timestamp.to_native(),
                archived.envelope.table_name.as_str(),
                env_checksum,
            )?;
            let r = &archived.row;
            builders.push(
                r.event_id.to_native(),
                r.user_id.to_native(),
                r.latency_ms.to_native(),
                r.score.as_ref().map(|v| v.to_native()),
                r.is_error,
                r.status_code.to_native(),
                r.service.as_str(),
                r.endpoint.as_str(),
                r.trace_id.as_deref(),
                r.payload_tag.as_slice(),
            );
            Ok(())
        }
        (WireFormat::PostcardOwned, EncodedMsg::Postcard(bytes)) => {
            let decoded: WireMessage = postcard::from_bytes(bytes.as_slice())
                .map_err(|e| format!("postcard::from_bytes failed: {e}"))?;
            check_envelope(
                decoded.envelope.producer_id,
                decoded.envelope.schema_version,
                decoded.envelope.timestamp,
                decoded.envelope.table_name.as_str(),
                env_checksum,
            )?;
            let r = &decoded.row;
            builders.push(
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
            Ok(())
        }
        (WireFormat::PostcardBorrowed, EncodedMsg::Postcard(bytes)) => {
            let decoded: WireMessageBorrow<'_> = postcard::from_bytes(bytes.as_slice())
                .map_err(|e| format!("postcard::from_bytes (borrowed) failed: {e}"))?;
            check_envelope(
                decoded.envelope.producer_id,
                decoded.envelope.schema_version,
                decoded.envelope.timestamp,
                decoded.envelope.table_name,
                env_checksum,
            )?;
            let r = &decoded.row;
            builders.push(
                r.event_id,
                r.user_id,
                r.latency_ms,
                r.score,
                r.is_error,
                r.status_code,
                r.service,
                r.endpoint,
                r.trace_id,
                r.payload_tag,
            );
            Ok(())
        }
        _ => Err("mismatched wire format and encoded message".to_string()),
    }
}

fn verify_database(
    db_path: &Path,
    dataset: &Dataset,
    expected_row_hash: Option<u64>,
    full_row_verify: bool,
) -> Result<u64, String> {
    let conn =
        Connection::open(db_path).map_err(|e| format!("reopen {}: {e}", db_path.display()))?;
    let exp = &dataset.expected;

    let sql = "
        SELECT
            COUNT(*)::BIGINT,
            COUNT(DISTINCT event_id)::BIGINT,
            MIN(event_id)::BIGINT,
            MAX(event_id)::BIGINT,
            CAST(SUM(event_id) AS VARCHAR),
            CAST(SUM(user_id) AS VARCHAR),
            CAST(SUM(CAST(ROUND(latency_ms * 100.0) AS BIGINT)) AS VARCHAR),
            COUNT(score)::BIGINT,
            CAST(SUM(CAST(ROUND(score * 1000.0) AS BIGINT)) AS VARCHAR),
            SUM(CASE WHEN is_error THEN 1 ELSE 0 END)::BIGINT,
            CAST(SUM(status_code) AS VARCHAR),
            COUNT(DISTINCT service)::BIGINT,
            CAST(SUM(strlen(service)) AS BIGINT),
            COUNT(DISTINCT endpoint)::BIGINT,
            CAST(SUM(strlen(endpoint)) AS BIGINT),
            COUNT(trace_id)::BIGINT,
            COUNT(DISTINCT trace_id)::BIGINT,
            MIN(strlen(trace_id))::BIGINT,
            MAX(strlen(trace_id))::BIGINT,
            MIN(octet_length(payload_tag))::BIGINT,
            MAX(octet_length(payload_tag))::BIGINT,
            CAST(BIT_XOR(hash(
                event_id, user_id, latency_ms, score, is_error,
                status_code, service, endpoint, trace_id, payload_tag
            )) AS VARCHAR)
        FROM events_telemetry
    ";

    let row_hash_xor: u64 = conn
        .query_row(sql, [], |row| {
            let count: i64 = row.get(0)?;
            let distinct_event_id: i64 = row.get(1)?;
            let min_event_id: i64 = row.get(2)?;
            let max_event_id: i64 = row.get(3)?;
            let sum_event_id: String = row.get(4)?;
            let sum_user_id: String = row.get(5)?;
            let sum_latency_centis: String = row.get(6)?;
            let non_null_score: i64 = row.get(7)?;
            let sum_score_millis: String = row.get(8)?;
            let error_count: i64 = row.get(9)?;
            let sum_status_code: String = row.get(10)?;
            let distinct_service: i64 = row.get(11)?;
            let sum_service_bytes: i64 = row.get(12)?;
            let distinct_endpoint: i64 = row.get(13)?;
            let sum_endpoint_bytes: i64 = row.get(14)?;
            let non_null_trace: i64 = row.get(15)?;
            let distinct_trace: i64 = row.get(16)?;
            let min_trace_len: i64 = row.get(17)?;
            let max_trace_len: i64 = row.get(18)?;
            let min_payload_len: i64 = row.get(19)?;
            let max_payload_len: i64 = row.get(20)?;
            let row_hash_str: String = row.get(21)?;
            Ok((
                count,
                distinct_event_id,
                min_event_id,
                max_event_id,
                sum_event_id,
                sum_user_id,
                sum_latency_centis,
                non_null_score,
                sum_score_millis,
                error_count,
                sum_status_code,
                distinct_service,
                sum_service_bytes,
                distinct_endpoint,
                sum_endpoint_bytes,
                non_null_trace,
                distinct_trace,
                min_trace_len,
                max_trace_len,
                min_payload_len,
                max_payload_len,
                row_hash_str,
            ))
        })
        .map_err(|e| format!("verify SQL query failed: {e}"))
        .and_then(|t| {
            let parse_i128 = |s: &str, name: &str| {
                s.parse::<i128>()
                    .map_err(|e| format!("parse {name} '{s}': {e}"))
            };
            if t.0 != exp.row_count {
                return Err(format!("row_count mismatch: got {} expected {}", t.0, exp.row_count));
            }
            if t.1 != exp.row_count {
                return Err(format!(
                    "distinct_event_id mismatch: got {} expected {}",
                    t.1, exp.row_count
                ));
            }
            if t.2 != exp.min_event_id || t.3 != exp.max_event_id {
                return Err(format!(
                    "event_id range mismatch: got {}..={} expected {}..={}",
                    t.2, t.3, exp.min_event_id, exp.max_event_id
                ));
            }
            let sum_eid = parse_i128(&t.4, "sum_event_id")?;
            if sum_eid != exp.sum_event_id {
                return Err(format!("sum_event_id mismatch: got {sum_eid} expected {}", exp.sum_event_id));
            }
            let sum_uid = parse_i128(&t.5, "sum_user_id")?;
            if sum_uid != exp.sum_user_id {
                return Err(format!("sum_user_id mismatch: got {sum_uid} expected {}", exp.sum_user_id));
            }
            let sum_lat = parse_i128(&t.6, "sum_latency_centis")?;
            if sum_lat != exp.sum_latency_centis {
                return Err(format!(
                    "sum_latency_centis mismatch: got {sum_lat} expected {}",
                    exp.sum_latency_centis
                ));
            }
            if t.7 != exp.non_null_score_count {
                return Err(format!(
                    "non_null_score mismatch: got {} expected {}",
                    t.7, exp.non_null_score_count
                ));
            }
            let sum_sc = parse_i128(&t.8, "sum_score_millis")?;
            if sum_sc != exp.sum_score_millis {
                return Err(format!(
                    "sum_score_millis mismatch: got {sum_sc} expected {}",
                    exp.sum_score_millis
                ));
            }
            if t.9 != exp.error_count {
                return Err(format!("error_count mismatch: got {} expected {}", t.9, exp.error_count));
            }
            let sum_st = parse_i128(&t.10, "sum_status_code")?;
            if sum_st != exp.sum_status_code {
                return Err(format!(
                    "sum_status_code mismatch: got {sum_st} expected {}",
                    exp.sum_status_code
                ));
            }
            if t.11 != exp.distinct_services || t.12 != exp.sum_service_bytes {
                return Err(format!(
                    "service aggregate mismatch: distinct={} bytes={}",
                    t.11, t.12
                ));
            }
            if t.13 != exp.distinct_endpoints || t.14 != exp.sum_endpoint_bytes {
                return Err(format!(
                    "endpoint aggregate mismatch: distinct={} bytes={}",
                    t.13, t.14
                ));
            }
            if t.15 != exp.non_null_trace_count || t.16 != exp.non_null_trace_count {
                return Err(format!(
                    "trace_id count/distinct mismatch: count={} distinct={} expected={}",
                    t.15, t.16, exp.non_null_trace_count
                ));
            }
            if t.17 != exp.trace_len || t.18 != exp.trace_len {
                return Err(format!(
                    "trace_id length mismatch: min={} max={} expected={}",
                    t.17, t.18, exp.trace_len
                ));
            }
            if t.19 != exp.payload_len || t.20 != exp.payload_len {
                return Err(format!(
                    "payload_tag length mismatch: min={} max={} expected={}",
                    t.19, t.20, exp.payload_len
                ));
            }
            let hash_val = t
                .21
                .parse::<u64>()
                .map_err(|e| format!("parse row_hash '{}': {e}", t.21))?;
            if let Some(exp_hash) = expected_row_hash
                && hash_val != exp_hash
            {
                return Err(format!(
                    "row_hash_xor mismatch: got {hash_val} expected {exp_hash}"
                ));
            }
            Ok(hash_val)
        })?;

    if full_row_verify {
        let mut seen = vec![false; dataset.total_rows()];
        let mut stmt = conn
            .prepare(
                "SELECT event_id, user_id, latency_ms, score, is_error, status_code, \
                 service, endpoint, trace_id, payload_tag FROM events_telemetry",
            )
            .map_err(|e| format!("prepare full scan: {e}"))?;
        let mut rows = stmt.query([]).map_err(|e| format!("query full scan: {e}"))?;
        let mut scanned: usize = 0;
        while let Some(row) = rows.next().map_err(|e| format!("next row: {e}"))? {
            let event_id: i64 = row.get(0).map_err(|e| format!("col 0: {e}"))?;
            if event_id < 0 || (event_id as usize) >= dataset.total_rows() {
                return Err(format!("out-of-range event_id {event_id}"));
            }
            let idx = event_id as usize;
            if seen[idx] {
                return Err(format!("duplicate event_id {event_id}"));
            }
            seen[idx] = true;
            let expected = &dataset.by_event_id[idx];

            let user_id: i64 = row.get(1).map_err(|e| format!("col 1: {e}"))?;
            let latency_ms: f64 = row.get(2).map_err(|e| format!("col 2: {e}"))?;
            let score: Option<f64> = row.get(3).map_err(|e| format!("col 3: {e}"))?;
            let is_error: bool = row.get(4).map_err(|e| format!("col 4: {e}"))?;
            let status_code: i32 = row.get(5).map_err(|e| format!("col 5: {e}"))?;
            let service: String = row.get(6).map_err(|e| format!("col 6: {e}"))?;
            let endpoint: String = row.get(7).map_err(|e| format!("col 7: {e}"))?;
            let trace_id: Option<String> = row.get(8).map_err(|e| format!("col 8: {e}"))?;
            let payload_tag: Vec<u8> = row.get(9).map_err(|e| format!("col 9: {e}"))?;

            let score_eq = match (score, expected.score) {
                (Some(a), Some(b)) => a.to_bits() == b.to_bits(),
                (None, None) => true,
                _ => false,
            };
            if user_id != expected.user_id
                || latency_ms.to_bits() != expected.latency_ms.to_bits()
                || !score_eq
                || is_error != expected.is_error
                || status_code != expected.status_code
                || service != expected.service
                || endpoint != expected.endpoint
                || trace_id != expected.trace_id
                || payload_tag.as_slice() != expected.payload_tag.as_slice()
            {
                return Err(format!("row content mismatch at event_id={event_id}"));
            }
            scanned += 1;
        }
        if scanned != dataset.total_rows() {
            return Err(format!(
                "full scan count mismatch: scanned {scanned}, expected {}",
                dataset.total_rows()
            ));
        }
    }

    Ok(row_hash_xor)
}

fn run_single(
    dataset: &Dataset,
    cell: Cell,
    opts: RunOptions,
    expected_row_hash: Option<u64>,
    tag: &str,
) -> Result<RunOutcome, String> {
    let tmp = TempDirGuard::new(tag)?;
    let db_path = tmp.db_path();
    let mut conn =
        Connection::open(&db_path).map_err(|e| format!("open {}: {e}", db_path.display()))?;
    conn.execute_batch(CREATE_TABLE_SQL)
        .map_err(|e| format!("create table: {e}"))?;

    let (tx_chan, rx_chan) = bounded::<EncodedMsg>(CHANNEL_CAPACITY);
    let ready_barrier = Arc::new(Barrier::new(NUM_PRODUCERS + 1));
    let go_barrier = Arc::new(Barrier::new(NUM_PRODUCERS + 1));
    let schema = arrow_schema();

    let mut commits: Vec<CommitRecord> = Vec::new();
    let mut env_checksum: u64 = 0;

    let elapsed: Duration = thread::scope(|s| -> Result<Duration, String> {
        let mut handles = Vec::with_capacity(NUM_PRODUCERS);
        for p in 0..NUM_PRODUCERS {
            let producer_msgs = &dataset.per_producer[p];
            let tx_p = tx_chan.clone();
            let ready = Arc::clone(&ready_barrier);
            let go = Arc::clone(&go_barrier);
            let format = cell.format;
            let pace_total = opts.producer_pace_total;

            let handle = s.spawn(move || -> Result<(), String> {
                ready.wait();
                go.wait();

                let pace_start = Instant::now();
                let n = producer_msgs.len();
                for (idx, msg) in producer_msgs.iter().enumerate() {
                    if let Some(total_dur) = pace_total {
                        let target = total_dur.mul_f64((idx as f64) / (n.max(1) as f64));
                        let now_el = pace_start.elapsed();
                        if target > now_el {
                            thread::sleep(target - now_el);
                        }
                    }
                    let encoded = match format {
                        WireFormat::Rkyv => {
                            let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(msg)
                                .map_err(|e| format!("rkyv::to_bytes failed: {e}"))?;
                            EncodedMsg::Rkyv(bytes)
                        }
                        WireFormat::PostcardOwned | WireFormat::PostcardBorrowed => {
                            let bytes = postcard::to_stdvec(msg)
                                .map_err(|e| format!("postcard::to_stdvec failed: {e}"))?;
                            EncodedMsg::Postcard(bytes)
                        }
                    };
                    tx_p.send(encoded)
                        .map_err(|e| format!("channel send failed: {e}"))?;
                }
                Ok(())
            });
            handles.push(handle);
        }
        // Drop coordinator's copy of sender so consumer observes Disconnected when producers finish.
        drop(tx_chan);

        // Wait until all 4 producer threads are spawned and ready at the gate.
        ready_barrier.wait();
        let t0 = Instant::now();
        go_barrier.wait();

        if opts.reuse_appender {
            // Sensitivity mode: keep one Appender open across BEGIN TRANSACTION / COMMIT boundaries.
            let mut app = conn
                .appender(TABLE_NAME)
                .map_err(|e| format!("create reusable appender: {e}"))?;
            loop {
                let first_msg = match rx_chan.recv() {
                    Ok(m) => m,
                    Err(_) => break,
                };
                let deadline = opts.commit_policy.max_interval.map(|d| Instant::now() + d);
                conn.execute_batch("BEGIN TRANSACTION")
                    .map_err(|e| format!("BEGIN TRANSACTION: {e}"))?;

                let mut pending: usize = 0;
                let trigger: CommitTrigger;
                match cell.path {
                    IngestPath::Row => {
                        append_msg_to_row_appender(cell.format, &first_msg, &mut app, &mut env_checksum)?;
                        pending += 1;
                        loop {
                            if pending >= opts.commit_policy.max_rows {
                                trigger = CommitTrigger::RowLimit;
                                break;
                            }
                            if let Some(dl) = deadline {
                                if Instant::now() >= dl {
                                    trigger = CommitTrigger::TimeLimit;
                                    break;
                                }
                                match rx_chan.recv_deadline(dl) {
                                    Ok(msg) => {
                                        append_msg_to_row_appender(
                                            cell.format,
                                            &msg,
                                            &mut app,
                                            &mut env_checksum,
                                        )?;
                                        pending += 1;
                                    }
                                    Err(RecvTimeoutError::Timeout) => {
                                        trigger = CommitTrigger::TimeLimit;
                                        break;
                                    }
                                    Err(RecvTimeoutError::Disconnected) => {
                                        trigger = CommitTrigger::Eof;
                                        break;
                                    }
                                }
                            } else {
                                match rx_chan.recv() {
                                    Ok(msg) => {
                                        append_msg_to_row_appender(
                                            cell.format,
                                            &msg,
                                            &mut app,
                                            &mut env_checksum,
                                        )?;
                                        pending += 1;
                                    }
                                    Err(_) => {
                                        trigger = CommitTrigger::Eof;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    IngestPath::Batch => {
                        let mut builders =
                            ArrowBatchBuilders::new(opts.commit_policy.max_rows, opts.prealloc_builders);
                        append_msg_to_builders(cell.format, &first_msg, &mut builders, &mut env_checksum)?;
                        pending += 1;
                        loop {
                            if pending >= opts.commit_policy.max_rows {
                                trigger = CommitTrigger::RowLimit;
                                break;
                            }
                            if let Some(dl) = deadline {
                                if Instant::now() >= dl {
                                    trigger = CommitTrigger::TimeLimit;
                                    break;
                                }
                                match rx_chan.recv_deadline(dl) {
                                    Ok(msg) => {
                                        append_msg_to_builders(
                                            cell.format,
                                            &msg,
                                            &mut builders,
                                            &mut env_checksum,
                                        )?;
                                        pending += 1;
                                    }
                                    Err(RecvTimeoutError::Timeout) => {
                                        trigger = CommitTrigger::TimeLimit;
                                        break;
                                    }
                                    Err(RecvTimeoutError::Disconnected) => {
                                        trigger = CommitTrigger::Eof;
                                        break;
                                    }
                                }
                            } else {
                                match rx_chan.recv() {
                                    Ok(msg) => {
                                        append_msg_to_builders(
                                            cell.format,
                                            &msg,
                                            &mut builders,
                                            &mut env_checksum,
                                        )?;
                                        pending += 1;
                                    }
                                    Err(_) => {
                                        trigger = CommitTrigger::Eof;
                                        break;
                                    }
                                }
                            }
                        }
                        let batch = builders.finish(&schema)?;
                        app.append_record_batch(batch)
                            .map_err(|e| format!("append_record_batch (reuse): {e}"))?;
                    }
                }
                if let Some(delay) = opts.inject_commit_delay {
                    thread::sleep(delay);
                }
                app.flush().map_err(|e| format!("appender flush (reuse): {e}"))?;
                conn.execute_batch("COMMIT")
                    .map_err(|e| format!("COMMIT (reuse): {e}"))?;
                commits.push(CommitRecord {
                    rows: pending,
                    trigger,
                });
            }
            drop(app);
        } else {
            // Primary design: explicit transaction + per-transaction Appender on both paths.
            loop {
                let first_msg = match rx_chan.recv() {
                    Ok(m) => m,
                    Err(_) => break,
                };
                let deadline = opts.commit_policy.max_interval.map(|d| Instant::now() + d);
                let tx = conn
                    .transaction()
                    .map_err(|e| format!("begin transaction: {e}"))?;

                let mut pending: usize = 0;
                let trigger: CommitTrigger;
                match cell.path {
                    IngestPath::Row => {
                        let mut app = tx
                            .appender(TABLE_NAME)
                            .map_err(|e| format!("open appender (row): {e}"))?;
                        append_msg_to_row_appender(cell.format, &first_msg, &mut app, &mut env_checksum)?;
                        pending += 1;
                        loop {
                            if pending >= opts.commit_policy.max_rows {
                                trigger = CommitTrigger::RowLimit;
                                break;
                            }
                            if let Some(dl) = deadline {
                                if Instant::now() >= dl {
                                    trigger = CommitTrigger::TimeLimit;
                                    break;
                                }
                                match rx_chan.recv_deadline(dl) {
                                    Ok(msg) => {
                                        append_msg_to_row_appender(
                                            cell.format,
                                            &msg,
                                            &mut app,
                                            &mut env_checksum,
                                        )?;
                                        pending += 1;
                                    }
                                    Err(RecvTimeoutError::Timeout) => {
                                        trigger = CommitTrigger::TimeLimit;
                                        break;
                                    }
                                    Err(RecvTimeoutError::Disconnected) => {
                                        trigger = CommitTrigger::Eof;
                                        break;
                                    }
                                }
                            } else {
                                match rx_chan.recv() {
                                    Ok(msg) => {
                                        append_msg_to_row_appender(
                                            cell.format,
                                            &msg,
                                            &mut app,
                                            &mut env_checksum,
                                        )?;
                                        pending += 1;
                                    }
                                    Err(_) => {
                                        trigger = CommitTrigger::Eof;
                                        break;
                                    }
                                }
                            }
                        }
                        if let Some(delay) = opts.inject_commit_delay {
                            thread::sleep(delay);
                        }
                        app.flush().map_err(|e| format!("appender flush (row): {e}"))?;
                        drop(app);
                    }
                    IngestPath::Batch => {
                        let mut builders =
                            ArrowBatchBuilders::new(opts.commit_policy.max_rows, opts.prealloc_builders);
                        append_msg_to_builders(cell.format, &first_msg, &mut builders, &mut env_checksum)?;
                        pending += 1;
                        loop {
                            if pending >= opts.commit_policy.max_rows {
                                trigger = CommitTrigger::RowLimit;
                                break;
                            }
                            if let Some(dl) = deadline {
                                if Instant::now() >= dl {
                                    trigger = CommitTrigger::TimeLimit;
                                    break;
                                }
                                match rx_chan.recv_deadline(dl) {
                                    Ok(msg) => {
                                        append_msg_to_builders(
                                            cell.format,
                                            &msg,
                                            &mut builders,
                                            &mut env_checksum,
                                        )?;
                                        pending += 1;
                                    }
                                    Err(RecvTimeoutError::Timeout) => {
                                        trigger = CommitTrigger::TimeLimit;
                                        break;
                                    }
                                    Err(RecvTimeoutError::Disconnected) => {
                                        trigger = CommitTrigger::Eof;
                                        break;
                                    }
                                }
                            } else {
                                match rx_chan.recv() {
                                    Ok(msg) => {
                                        append_msg_to_builders(
                                            cell.format,
                                            &msg,
                                            &mut builders,
                                            &mut env_checksum,
                                        )?;
                                        pending += 1;
                                    }
                                    Err(_) => {
                                        trigger = CommitTrigger::Eof;
                                        break;
                                    }
                                }
                            }
                        }
                        if let Some(delay) = opts.inject_commit_delay {
                            thread::sleep(delay);
                        }
                        let batch = builders.finish(&schema)?;
                        let mut app = tx
                            .appender(TABLE_NAME)
                            .map_err(|e| format!("open appender (batch): {e}"))?;
                        app.append_record_batch(batch)
                            .map_err(|e| format!("append_record_batch: {e}"))?;
                        app.flush()
                            .map_err(|e| format!("appender flush (batch): {e}"))?;
                        drop(app);
                    }
                }
                tx.commit().map_err(|e| format!("commit transaction: {e}"))?;
                commits.push(CommitRecord {
                    rows: pending,
                    trigger,
                });
            }
        }

        // Stop the clock immediately after the last commit.
        let elapsed = t0.elapsed();

        for (p, h) in handles.into_iter().enumerate() {
            match h.join() {
                Ok(Ok(())) => {}
                Ok(Err(e)) => return Err(format!("producer {p} error: {e}")),
                Err(_) => return Err(format!("producer {p} panicked")),
            }
        }

        Ok(elapsed)
    })?;

    // Close writer connection and reopen from disk to verify durability and integrity.
    drop(conn);
    let row_hash_xor = verify_database(&db_path, dataset, expected_row_hash, opts.full_row_verify)?;

    let total_committed: usize = commits.iter().map(|c| c.rows).sum();
    if total_committed != dataset.total_rows() {
        return Err(format!(
            "committed row sum mismatch: {total_committed} != {}",
            dataset.total_rows()
        ));
    }

    let rps = (dataset.total_rows() as f64) / elapsed.as_secs_f64();
    Ok(RunOutcome {
        rows: dataset.total_rows(),
        elapsed,
        rps,
        commits,
        row_hash_xor,
        full_scan_done: opts.full_row_verify,
        envelope_checksum: env_checksum,
    })
}

fn run_decode_only(dataset: &Dataset, format: WireFormat) -> Result<(Duration, f64, u64), String> {
    let (tx_chan, rx_chan) = bounded::<EncodedMsg>(CHANNEL_CAPACITY);
    let ready_barrier = Arc::new(Barrier::new(NUM_PRODUCERS + 1));
    let go_barrier = Arc::new(Barrier::new(NUM_PRODUCERS + 1));

    let mut sink: u64 = 0;
    let mut env_checksum: u64 = 0;
    let mut received: usize = 0;

    let elapsed = thread::scope(|s| -> Result<Duration, String> {
        let mut handles = Vec::with_capacity(NUM_PRODUCERS);
        for p in 0..NUM_PRODUCERS {
            let producer_msgs = &dataset.per_producer[p];
            let tx_p = tx_chan.clone();
            let ready = Arc::clone(&ready_barrier);
            let go = Arc::clone(&go_barrier);
            handles.push(s.spawn(move || -> Result<(), String> {
                ready.wait();
                go.wait();
                for msg in producer_msgs {
                    let encoded = match format {
                        WireFormat::Rkyv => {
                            let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(msg)
                                .map_err(|e| format!("rkyv::to_bytes: {e}"))?;
                            EncodedMsg::Rkyv(bytes)
                        }
                        WireFormat::PostcardOwned | WireFormat::PostcardBorrowed => {
                            let bytes = postcard::to_stdvec(msg)
                                .map_err(|e| format!("postcard::to_stdvec: {e}"))?;
                            EncodedMsg::Postcard(bytes)
                        }
                    };
                    tx_p.send(encoded).map_err(|e| format!("send: {e}"))?;
                }
                Ok(())
            }));
        }
        drop(tx_chan);

        ready_barrier.wait();
        let t0 = Instant::now();
        go_barrier.wait();

        while let Ok(msg) = rx_chan.recv() {
            match (format, &msg) {
                (WireFormat::Rkyv, EncodedMsg::Rkyv(bytes)) => {
                    let archived =
                        rkyv::access::<ArchivedWireMessage, rkyv::rancor::Error>(bytes.as_slice())
                            .map_err(|e| format!("rkyv::access: {e}"))?;
                    check_envelope(
                        archived.envelope.producer_id.to_native(),
                        archived.envelope.schema_version.to_native(),
                        archived.envelope.timestamp.to_native(),
                        archived.envelope.table_name.as_str(),
                        &mut env_checksum,
                    )?;
                    let r = &archived.row;
                    sink = sink
                        .wrapping_add(r.event_id.to_native() as u64)
                        .wrapping_add(r.user_id.to_native() as u64)
                        .wrapping_add(r.latency_ms.to_native().to_bits())
                        .wrapping_add(r.score.as_ref().map_or(0, |v| v.to_native().to_bits()))
                        .wrapping_add(u64::from(r.is_error))
                        .wrapping_add(r.status_code.to_native() as u64)
                        .wrapping_add(r.service.len() as u64)
                        .wrapping_add(r.endpoint.len() as u64)
                        .wrapping_add(r.trace_id.as_deref().map_or(0, |s| s.len() as u64))
                        .wrapping_add(u64::from(r.payload_tag[0]));
                }
                (WireFormat::PostcardOwned, EncodedMsg::Postcard(bytes)) => {
                    let decoded: WireMessage = postcard::from_bytes(bytes.as_slice())
                        .map_err(|e| format!("postcard::from_bytes: {e}"))?;
                    check_envelope(
                        decoded.envelope.producer_id,
                        decoded.envelope.schema_version,
                        decoded.envelope.timestamp,
                        decoded.envelope.table_name.as_str(),
                        &mut env_checksum,
                    )?;
                    let r = &decoded.row;
                    sink = sink
                        .wrapping_add(r.event_id as u64)
                        .wrapping_add(r.user_id as u64)
                        .wrapping_add(r.latency_ms.to_bits())
                        .wrapping_add(r.score.map_or(0, f64::to_bits))
                        .wrapping_add(u64::from(r.is_error))
                        .wrapping_add(r.status_code as u64)
                        .wrapping_add(r.service.len() as u64)
                        .wrapping_add(r.endpoint.len() as u64)
                        .wrapping_add(r.trace_id.as_deref().map_or(0, |s| s.len() as u64))
                        .wrapping_add(u64::from(r.payload_tag[0]));
                }
                (WireFormat::PostcardBorrowed, EncodedMsg::Postcard(bytes)) => {
                    let decoded: WireMessageBorrow<'_> = postcard::from_bytes(bytes.as_slice())
                        .map_err(|e| format!("postcard::from_bytes borrowed: {e}"))?;
                    check_envelope(
                        decoded.envelope.producer_id,
                        decoded.envelope.schema_version,
                        decoded.envelope.timestamp,
                        decoded.envelope.table_name,
                        &mut env_checksum,
                    )?;
                    let r = &decoded.row;
                    sink = sink
                        .wrapping_add(r.event_id as u64)
                        .wrapping_add(r.user_id as u64)
                        .wrapping_add(r.latency_ms.to_bits())
                        .wrapping_add(r.score.map_or(0, f64::to_bits))
                        .wrapping_add(u64::from(r.is_error))
                        .wrapping_add(r.status_code as u64)
                        .wrapping_add(r.service.len() as u64)
                        .wrapping_add(r.endpoint.len() as u64)
                        .wrapping_add(r.trace_id.map_or(0, |s| s.len() as u64))
                        .wrapping_add(u64::from(r.payload_tag[0]));
                }
                _ => return Err("mismatched format in decode_only".to_string()),
            }
            received += 1;
        }
        let elapsed = t0.elapsed();

        for h in handles {
            h.join().map_err(|_| "producer panicked".to_string())??;
        }
        Ok(elapsed)
    })?;

    if received != dataset.total_rows() {
        return Err(format!("decode_only received {received} != {}", dataset.total_rows()));
    }
    let rps = (dataset.total_rows() as f64) / elapsed.as_secs_f64();
    Ok((elapsed, rps, std::hint::black_box(sink ^ env_checksum)))
}

fn format_triggers(commits: &[CommitRecord]) -> String {
    let parts: Vec<String> = commits
        .iter()
        .map(|c| format!("{}:{}", c.rows, c.trigger.as_str()))
        .collect();
    format!("[{}]", parts.join(","))
}

struct SummaryStats {
    n: usize,
    median: f64,
    q1: f64,
    q3: f64,
    iqr: f64,
    min: f64,
    max: f64,
    mean: f64,
    stdev: f64,
}

fn percentile_sorted(sorted: &[f64], p: f64) -> f64 {
    assert!(!sorted.is_empty());
    if sorted.len() == 1 {
        return sorted[0];
    }
    let idx = p * ((sorted.len() - 1) as f64);
    let lo = idx.floor() as usize;
    let hi = idx.ceil() as usize;
    let frac = idx - (lo as f64);
    sorted[lo] * (1.0 - frac) + sorted[hi] * frac
}

fn summarize(values: &[f64]) -> SummaryStats {
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let n = sorted.len();
    let median = percentile_sorted(&sorted, 0.5);
    let q1 = percentile_sorted(&sorted, 0.25);
    let q3 = percentile_sorted(&sorted, 0.75);
    let iqr = q3 - q1;
    let min = sorted[0];
    let max = sorted[n - 1];
    let mean = sorted.iter().sum::<f64>() / (n as f64);
    let var = if n > 1 {
        sorted.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / ((n - 1) as f64)
    } else {
        0.0
    };
    SummaryStats {
        n,
        median,
        q1,
        q3,
        iqr,
        min,
        max,
        mean,
        stdev: var.sqrt(),
    }
}

fn print_dataset_summary(dataset: &Dataset) {
    let mut rkyv_sizes = Vec::with_capacity(dataset.total_rows());
    let mut postcard_sizes = Vec::with_capacity(dataset.total_rows());
    for msgs in &dataset.per_producer {
        for msg in msgs {
            let rb = rkyv::to_bytes::<rkyv::rancor::Error>(msg).expect("rkyv size probe");
            let pb = postcard::to_stdvec(msg).expect("postcard size probe");
            rkyv_sizes.push(rb.len() as f64);
            postcard_sizes.push(pb.len() as f64);
        }
    }
    let rs = summarize(&rkyv_sizes);
    let ps = summarize(&postcard_sizes);
    let exp = &dataset.expected;
    println!("=== DATASET ===");
    println!(
        "DATASET rows={} producers={} rows_per_producer={} channel_cap={} table={} score_non_null={} ({:.1}% null) trace_non_null={} ({:.1}% null) errors={} ({:.1}%)",
        exp.row_count,
        NUM_PRODUCERS,
        ROWS_PER_PRODUCER,
        CHANNEL_CAPACITY,
        TABLE_NAME,
        exp.non_null_score_count,
        100.0 * ((exp.row_count - exp.non_null_score_count) as f64) / (exp.row_count as f64),
        exp.non_null_trace_count,
        100.0 * ((exp.row_count - exp.non_null_trace_count) as f64) / (exp.row_count as f64),
        exp.error_count,
        100.0 * (exp.error_count as f64) / (exp.row_count as f64),
    );
    println!(
        "WIRE_SIZES format=rkyv min_bytes={:.0} median_bytes={:.0} max_bytes={:.0} mean_bytes={:.2} total_bytes={:.0}",
        rs.min,
        rs.median,
        rs.max,
        rs.mean,
        rkyv_sizes.iter().sum::<f64>()
    );
    println!(
        "WIRE_SIZES format=postcard min_bytes={:.0} median_bytes={:.0} max_bytes={:.0} mean_bytes={:.2} total_bytes={:.0}",
        ps.min,
        ps.median,
        ps.max,
        ps.mean,
        postcard_sizes.iter().sum::<f64>()
    );
}

fn run_control_verifier_sensitivity() -> Result<bool, String> {
    println!("=== CONTROL D: VERIFIER SENSITIVITY ===");
    let small = Dataset::generate(1_000);
    let tmp = TempDirGuard::new("ctrl_verifier")?;
    let base_db = tmp.db_path();

    // Populate a valid 1,000-row DB directly via row appender.
    {
        let mut conn = Connection::open(&base_db).map_err(|e| format!("open: {e}"))?;
        conn.execute_batch(CREATE_TABLE_SQL)
            .map_err(|e| format!("create: {e}"))?;
        let tx = conn.transaction().map_err(|e| format!("tx: {e}"))?;
        let mut app = tx.appender(TABLE_NAME).map_err(|e| format!("app: {e}"))?;
        for r in &small.by_event_id {
            let tag: &[u8] = r.payload_tag.as_slice();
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
                tag
            ])
            .map_err(|e| format!("append: {e}"))?;
        }
        app.flush().map_err(|e| format!("flush: {e}"))?;
        drop(app);
        tx.commit().map_err(|e| format!("commit: {e}"))?;
        conn.execute_batch("CHECKPOINT;")
            .map_err(|e| format!("checkpoint: {e}"))?;
    }

    let baseline_hash = verify_database(&base_db, &small, None, true)?;
    println!("CONTROL_D baseline=PASS rows=1000 row_hash={baseline_hash}");

    let mutations: [(&str, &str); 4] = [
        ("delete_1_row", "DELETE FROM events_telemetry WHERE event_id = 42;"),
        (
            "null_1_score",
            "UPDATE events_telemetry SET score = NULL WHERE event_id = 1;",
        ),
        (
            "corrupt_1_trace_id",
            "UPDATE events_telemetry SET trace_id = 'ffffffffffffffffffffffffffffffff' WHERE event_id = 1;",
        ),
        (
            "corrupt_1_payload_byte",
            "UPDATE events_telemetry SET payload_tag = '\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00'::BLOB WHERE event_id = 7;",
        ),
    ];

    let mut all_caught = true;
    for (name, sql) in mutations {
        let mut_dir = TempDirGuard::new(&format!("ctrl_mut_{name}"))?;
        let mut_db = mut_dir.db_path();
        fs::copy(&base_db, &mut_db).map_err(|e| format!("copy db: {e}"))?;
        {
            let conn = Connection::open(&mut_db).map_err(|e| format!("open mut: {e}"))?;
            conn.execute_batch(sql)
                .map_err(|e| format!("mutate {name}: {e}"))?;
        }
        // Test BOTH SQL-only verifier (using baseline_hash) AND full row-by-row verifier.
        let sql_res = verify_database(&mut_db, &small, Some(baseline_hash), false);
        let full_res = verify_database(&mut_db, &small, None, true);
        let caught_sql = sql_res.is_err();
        let caught_full = full_res.is_err();
        println!(
            "CONTROL_D mutation={} sql_caught={} full_caught={} sql_err=\"{}\" full_err=\"{}\"",
            name,
            caught_sql,
            caught_full,
            sql_res.err().unwrap_or_default(),
            full_res.err().unwrap_or_default()
        );
        if !caught_sql || !caught_full {
            all_caught = false;
        }
    }
    println!(
        "CONTROL_D_SUMMARY status={}",
        if all_caught { "PASS" } else { "FAIL" }
    );
    Ok(all_caught)
}

fn run_control_aa(dataset: &Dataset, rounds: usize, expected_row_hash: &mut Option<u64>) -> Result<bool, String> {
    println!("=== CONTROL A: NEGATIVE A/A SYMMETRY ({rounds} ROUNDS) ===");
    let cell = Cell {
        format: WireFormat::Rkyv,
        path: IngestPath::Row,
    };
    let opts = RunOptions {
        commit_policy: CommitPolicy {
            max_rows: COMMIT_ROWS,
            max_interval: None,
        },
        prealloc_builders: true,
        reuse_appender: false,
        inject_commit_delay: None,
        producer_pace_total: None,
        full_row_verify: false,
    };

    let mut left_rps = Vec::with_capacity(rounds);
    let mut right_rps = Vec::with_capacity(rounds);
    let mut round_ratios = Vec::with_capacity(rounds);

    for r in 1..=rounds {
        let order = if r % 2 == 1 {
            ["aa_left", "aa_right"]
        } else {
            ["aa_right", "aa_left"]
        };
        let mut l_val = 0.0;
        let mut r_val = 0.0;
        for (pos, label) in order.iter().enumerate() {
            let mut run_opts = opts;
            if expected_row_hash.is_none() {
                run_opts.full_row_verify = true;
            }
            let out = run_single(dataset, cell, run_opts, *expected_row_hash, label)?;
            if expected_row_hash.is_none() {
                *expected_row_hash = Some(out.row_hash_xor);
            }
            println!(
                "RUN series=control_aa round={} pos={} cell={} rows={} elapsed_ms={:.3} rps={:.2} commits={} triggers={} verify=ok row_hash={} full_scan={} env_chk={}",
                r,
                pos + 1,
                label,
                out.rows,
                out.elapsed.as_secs_f64() * 1000.0,
                out.rps,
                out.commits.len(),
                format_triggers(&out.commits),
                out.row_hash_xor,
                if out.full_scan_done { "yes" } else { "no" },
                out.envelope_checksum
            );
            if *label == "aa_left" {
                l_val = out.rps;
            } else {
                r_val = out.rps;
            }
        }
        let ratio = r_val / l_val;
        left_rps.push(l_val);
        right_rps.push(r_val);
        round_ratios.push(ratio);
        println!(
            "CONTROL_A_ROUND round={} aa_left_rps={:.2} aa_right_rps={:.2} ratio_right_over_left={:.4}",
            r, l_val, r_val, ratio
        );
    }

    let ls = summarize(&left_rps);
    let rs = summarize(&right_rps);
    let rr = summarize(&round_ratios);
    let ratio_of_medians = rs.median / ls.median;
    let pass = (0.90..=1.10).contains(&ratio_of_medians);
    println!(
        "CONTROL_A_SUMMARY aa_left_median_rps={:.2} aa_right_median_rps={:.2} ratio_of_medians={:.4} round_ratio_median={:.4} round_ratio_min={:.4} round_ratio_max={:.4} status={}",
        ls.median,
        rs.median,
        ratio_of_medians,
        rr.median,
        rr.min,
        rr.max,
        if pass { "PASS" } else { "FAIL" }
    );
    Ok(pass)
}

fn run_control_delay(
    dataset: &Dataset,
    rounds: usize,
    expected_row_hash: Option<u64>,
) -> Result<bool, String> {
    println!("=== CONTROL B: POSITIVE INJECTED DELAY (+200ms x 2 COMMITS = +400ms, {rounds} ROUNDS) ===");
    let cell = Cell {
        format: WireFormat::Rkyv,
        path: IngestPath::Row,
    };
    let mut base_rps = Vec::with_capacity(rounds);
    let mut slow_rps = Vec::with_capacity(rounds);
    let mut base_ms = Vec::with_capacity(rounds);
    let mut slow_ms = Vec::with_capacity(rounds);
    let mut all_slower = true;

    for r in 1..=rounds {
        let order = if r % 2 == 1 {
            [("delay_base", None), ("delay_plus400ms", Some(Duration::from_millis(200)))]
        } else {
            [("delay_plus400ms", Some(Duration::from_millis(200))), ("delay_base", None)]
        };
        let mut b_rps = 0.0;
        let mut s_rps = 0.0;
        let mut b_ms = 0.0;
        let mut s_ms = 0.0;
        for (pos, (label, delay)) in order.iter().enumerate() {
            let opts = RunOptions {
                commit_policy: CommitPolicy {
                    max_rows: COMMIT_ROWS,
                    max_interval: None,
                },
                prealloc_builders: true,
                reuse_appender: false,
                inject_commit_delay: *delay,
                producer_pace_total: None,
                full_row_verify: false,
            };
            let out = run_single(dataset, cell, opts, expected_row_hash, label)?;
            let ms = out.elapsed.as_secs_f64() * 1000.0;
            println!(
                "RUN series=control_delay round={} pos={} cell={} rows={} elapsed_ms={:.3} rps={:.2} commits={} triggers={} verify=ok row_hash={} full_scan=no env_chk={}",
                r,
                pos + 1,
                label,
                out.rows,
                ms,
                out.rps,
                out.commits.len(),
                format_triggers(&out.commits),
                out.row_hash_xor,
                out.envelope_checksum
            );
            if delay.is_none() {
                b_rps = out.rps;
                b_ms = ms;
            } else {
                s_rps = out.rps;
                s_ms = ms;
            }
        }
        let delta_ms = s_ms - b_ms;
        let obs_ratio = s_rps / b_rps;
        let exp_ratio = b_ms / (b_ms + 400.0);
        if delta_ms <= 0.0 {
            all_slower = false;
        }
        base_rps.push(b_rps);
        slow_rps.push(s_rps);
        base_ms.push(b_ms);
        slow_ms.push(s_ms);
        println!(
            "CONTROL_B_ROUND round={} base_ms={:.3} slow_ms={:.3} delta_ms={:.3} obs_ratio_slow_over_base={:.4} expected_ratio={:.4}",
            r, b_ms, s_ms, delta_ms, obs_ratio, exp_ratio
        );
    }

    let bm = summarize(&base_ms);
    let sm = summarize(&slow_ms);
    let br = summarize(&base_rps);
    let sr = summarize(&slow_rps);
    let median_delta_ms = sm.median - bm.median;
    let obs_ratio_med = sr.median / br.median;
    let exp_ratio_med = bm.median / (bm.median + 400.0);
    let pass = all_slower && (320.0..=480.0).contains(&median_delta_ms);
    println!(
        "CONTROL_B_SUMMARY base_median_ms={:.3} slow_median_ms={:.3} median_delta_ms={:.3} obs_ratio_of_medians={:.4} expected_ratio={:.4} status={}",
        bm.median,
        sm.median,
        median_delta_ms,
        obs_ratio_med,
        exp_ratio_med,
        if pass { "PASS" } else { "FAIL" }
    );
    Ok(pass)
}

fn run_control_timer() -> Result<bool, String> {
    println!("=== CONTROL C: POSITIVE 250ms TIMER TRIGGER (1000 PACED ROWS OVER 600ms) ===");
    let small = Dataset::generate(1_000);
    let opts = RunOptions {
        commit_policy: CommitPolicy {
            max_rows: COMMIT_ROWS,
            max_interval: Some(COMMIT_INTERVAL),
        },
        prealloc_builders: true,
        reuse_appender: false,
        inject_commit_delay: None,
        producer_pace_total: Some(Duration::from_millis(600)),
        full_row_verify: true,
    };

    let cells = [
        Cell {
            format: WireFormat::Rkyv,
            path: IngestPath::Row,
        },
        Cell {
            format: WireFormat::Rkyv,
            path: IngestPath::Batch,
        },
    ];

    let mut all_pass = true;
    for (idx, cell) in cells.iter().enumerate() {
        let out = run_single(&small, *cell, opts, None, &format!("ctrl_timer_{}", cell.label()))?;
        let time_limit_commits = out
            .commits
            .iter()
            .filter(|c| c.trigger == CommitTrigger::TimeLimit)
            .count();
        println!(
            "RUN series=control_timer round=1 pos={} cell={} rows={} elapsed_ms={:.3} rps={:.2} commits={} time_limit_commits={} triggers={} verify=ok row_hash={} full_scan=yes",
            idx + 1,
            cell.label(),
            out.rows,
            out.elapsed.as_secs_f64() * 1000.0,
            out.rps,
            out.commits.len(),
            time_limit_commits,
            format_triggers(&out.commits),
            out.row_hash_xor
        );
        if time_limit_commits < 2 {
            all_pass = false;
        }
    }
    println!(
        "CONTROL_C_SUMMARY status={}",
        if all_pass { "PASS" } else { "FAIL" }
    );
    Ok(all_pass)
}

fn run_decode_only_diagnostic(dataset: &Dataset, rounds: usize) -> Result<(), String> {
    println!("=== DIAGNOSTIC: DECODE-ONLY CEILING (NO DUCKDB / NO ARROW, {rounds} ROUNDS) ===");
    let formats = [
        WireFormat::Rkyv,
        WireFormat::PostcardOwned,
        WireFormat::PostcardBorrowed,
    ];
    let mut by_fmt: BTreeMap<WireFormat, Vec<f64>> = BTreeMap::new();
    for r in 1..=rounds {
        for (pos, fmt) in formats.iter().enumerate() {
            let (el, rps, chk) = run_decode_only(dataset, *fmt)?;
            by_fmt.entry(*fmt).or_default().push(rps);
            println!(
                "DIAG_DECODE round={} pos={} format={} rows={} elapsed_ms={:.3} rps={:.2} chk={}",
                r,
                pos + 1,
                fmt.as_str(),
                dataset.total_rows(),
                el.as_secs_f64() * 1000.0,
                rps,
                chk
            );
        }
    }
    for fmt in formats {
        let st = summarize(&by_fmt[&fmt]);
        println!(
            "DIAG_DECODE_SUMMARY format={} n={} median_rps={:.2} q1={:.2} q3={:.2} iqr={:.2} min={:.2} max={:.2}",
            fmt.as_str(),
            st.n,
            st.median,
            st.q1,
            st.q3,
            st.iqr,
            st.min,
            st.max
        );
    }
    Ok(())
}

fn run_series(
    dataset: &Dataset,
    series_name: &str,
    commit_policy: CommitPolicy,
    warmup_rounds: usize,
    measured_rounds: usize,
    prealloc_builders: bool,
    reuse_appender: bool,
    formats: [WireFormat; 2],
    expected_row_hash: &mut Option<u64>,
) -> Result<(), String> {
    println!(
        "=== SERIES: {} (warmup={}, measured={}, max_rows={}, max_interval_ms={}, prealloc={}, reuse_appender={}) ===",
        series_name,
        warmup_rounds,
        measured_rounds,
        commit_policy.max_rows,
        commit_policy
            .max_interval
            .map_or_else(|| "none".to_string(), |d| d.as_millis().to_string()),
        prealloc_builders,
        reuse_appender
    );

    let f0_row = Cell {
        format: formats[0],
        path: IngestPath::Row,
    };
    let f0_batch = Cell {
        format: formats[0],
        path: IngestPath::Batch,
    };
    let f1_row = Cell {
        format: formats[1],
        path: IngestPath::Row,
    };
    let f1_batch = Cell {
        format: formats[1],
        path: IngestPath::Batch,
    };

    // Balanced 4x4 Latin square: every cell occupies positions 1..4 equally often,
    // and batch precedes row in half the rounds and follows row in the other half.
    let schedule: [[Cell; 4]; 4] = [
        [f0_row, f0_batch, f1_row, f1_batch],
        [f0_batch, f1_batch, f0_row, f1_row],
        [f1_batch, f1_row, f0_batch, f0_row],
        [f1_row, f0_row, f1_batch, f0_batch],
    ];

    for w in 1..=warmup_rounds {
        let order = schedule[(w - 1) % 4];
        for (pos, cell) in order.iter().enumerate() {
            let opts = RunOptions {
                commit_policy,
                prealloc_builders,
                reuse_appender,
                inject_commit_delay: None,
                producer_pace_total: None,
                full_row_verify: expected_row_hash.is_none(),
            };
            let out = run_single(
                dataset,
                *cell,
                opts,
                *expected_row_hash,
                &format!("{series_name}_w{w}_{}", cell.label()),
            )?;
            if expected_row_hash.is_none() {
                *expected_row_hash = Some(out.row_hash_xor);
            }
            println!(
                "RUN series={}_warmup round={} pos={} cell={} rows={} elapsed_ms={:.3} rps={:.2} commits={} triggers={} verify=ok row_hash={} full_scan={} env_chk={}",
                series_name,
                w,
                pos + 1,
                cell.label(),
                out.rows,
                out.elapsed.as_secs_f64() * 1000.0,
                out.rps,
                out.commits.len(),
                format_triggers(&out.commits),
                out.row_hash_xor,
                if out.full_scan_done { "yes" } else { "no" },
                out.envelope_checksum
            );
        }
    }

    let mut per_cell_rps: BTreeMap<Cell, Vec<f64>> = BTreeMap::new();
    let mut per_cell_commits: BTreeMap<Cell, Vec<usize>> = BTreeMap::new();
    let mut per_round_map: Vec<BTreeMap<Cell, f64>> = Vec::with_capacity(measured_rounds);

    for r in 1..=measured_rounds {
        let order = schedule[(r - 1) % 4];
        let mut round_rps = BTreeMap::new();
        for (pos, cell) in order.iter().enumerate() {
            let opts = RunOptions {
                commit_policy,
                prealloc_builders,
                reuse_appender,
                inject_commit_delay: None,
                producer_pace_total: None,
                // Full 100k row-by-row equality check on round 1 of every cell in this series.
                full_row_verify: r == 1,
            };
            let out = run_single(
                dataset,
                *cell,
                opts,
                *expected_row_hash,
                &format!("{series_name}_r{r}_{}", cell.label()),
            )?;
            if expected_row_hash.is_none() {
                *expected_row_hash = Some(out.row_hash_xor);
            }
            println!(
                "RUN series={} round={} pos={} cell={} rows={} elapsed_ms={:.3} rps={:.2} commits={} triggers={} verify=ok row_hash={} full_scan={} env_chk={}",
                series_name,
                r,
                pos + 1,
                cell.label(),
                out.rows,
                out.elapsed.as_secs_f64() * 1000.0,
                out.rps,
                out.commits.len(),
                format_triggers(&out.commits),
                out.row_hash_xor,
                if out.full_scan_done { "yes" } else { "no" },
                out.envelope_checksum
            );
            per_cell_rps.entry(*cell).or_default().push(out.rps);
            per_cell_commits
                .entry(*cell)
                .or_default()
                .push(out.commits.len());
            round_rps.insert(*cell, out.rps);
        }
        per_round_map.push(round_rps);
    }

    println!("--- SUMMARY: {series_name} ---");
    for cell in [f0_row, f0_batch, f1_row, f1_batch] {
        let st = summarize(&per_cell_rps[&cell]);
        let cs = &per_cell_commits[&cell];
        let c_min = cs.iter().copied().min().unwrap_or(0);
        let c_max = cs.iter().copied().max().unwrap_or(0);
        println!(
            "CELL_SUMMARY series={} cell={} n={} median_rps={:.2} q1={:.2} q3={:.2} iqr={:.2} min={:.2} max={:.2} mean={:.2} stdev={:.2} commits_min={} commits_max={}",
            series_name,
            cell.label(),
            st.n,
            st.median,
            st.q1,
            st.q3,
            st.iqr,
            st.min,
            st.max,
            st.mean,
            st.stdev,
            c_min,
            c_max
        );
    }

    for fmt in formats {
        let row_cell = Cell {
            format: fmt,
            path: IngestPath::Row,
        };
        let batch_cell = Cell {
            format: fmt,
            path: IngestPath::Batch,
        };
        let mut ratios = Vec::with_capacity(measured_rounds);
        for (idx, rmap) in per_round_map.iter().enumerate() {
            let r_rps = rmap[&row_cell];
            let b_rps = rmap[&batch_cell];
            let ratio = b_rps / r_rps;
            ratios.push(ratio);
            println!(
                "ROUND_RATIO series={} format={} round={} row_rps={:.2} batch_rps={:.2} batch_over_row={:.4}",
                series_name,
                fmt.as_str(),
                idx + 1,
                r_rps,
                b_rps,
                ratio
            );
        }
        let row_med = summarize(&per_cell_rps[&row_cell]).median;
        let batch_med = summarize(&per_cell_rps[&batch_cell]).median;
        let ratio_of_medians = batch_med / row_med;
        let rs = summarize(&ratios);
        println!(
            "RATIO_SUMMARY series={} format={} row_median_rps={:.2} batch_median_rps={:.2} ratio_of_medians={:.4} round_ratio_median={:.4} round_ratio_q1={:.4} round_ratio_q3={:.4} round_ratio_iqr={:.4} round_ratio_min={:.4} round_ratio_max={:.4}",
            series_name,
            fmt.as_str(),
            row_med,
            batch_med,
            ratio_of_medians,
            rs.median,
            rs.q1,
            rs.q3,
            rs.iqr,
            rs.min,
            rs.max
        );
    }

    Ok(())
}

fn run_sensitivity_suite(dataset: &Dataset) -> Result<(), String> {
    let mut expected_row_hash: Option<u64> = None;
    let main_policy = CommitPolicy {
        max_rows: COMMIT_ROWS,
        max_interval: None,
    };

    // 1. Borrowed vs owned postcard deserialization
    run_series(
        dataset,
        "sens_postcard_borrowed",
        main_policy,
        1,
        4,
        true,
        false,
        [WireFormat::PostcardOwned, WireFormat::PostcardBorrowed],
        &mut expected_row_hash,
    )?;

    // 2. Default-capacity Arrow builders (prealloc = false)
    run_series(
        dataset,
        "sens_builders_no_prealloc",
        main_policy,
        1,
        4,
        false,
        false,
        [WireFormat::Rkyv, WireFormat::PostcardOwned],
        &mut expected_row_hash,
    )?;

    // 3. Reusing a single Appender across COMMIT / BEGIN TRANSACTION boundaries
    println!("=== SENSITIVITY: REUSE SINGLE APPENDER ACROSS TRANSACTIONS ===");
    match run_series(
        dataset,
        "sens_reuse_appender",
        main_policy,
        1,
        4,
        true,
        true,
        [WireFormat::Rkyv, WireFormat::PostcardOwned],
        &mut expected_row_hash,
    ) {
        Ok(()) => println!("SENS_REUSE_APPENDER status=SUPPORTED"),
        Err(e) => println!("SENS_REUSE_APPENDER status=UNSUPPORTED error=\"{e}\""),
    }

    Ok(())
}

#[derive(Clone, Copy, Debug)]
enum Profile {
    Mac,
    Linux,
    Controls,
    Sensitivity,
}

fn parse_profile() -> Result<Profile, String> {
    let args: Vec<String> = env::args().collect();
    let mut profile = Profile::Mac;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--profile" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or_else(|| "missing value for --profile".to_string())?;
                profile = match val.as_str() {
                    "mac" => Profile::Mac,
                    "linux" => Profile::Linux,
                    "controls" => Profile::Controls,
                    "sensitivity" => Profile::Sensitivity,
                    other => return Err(format!("unknown profile: {other}")),
                };
            }
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }
    Ok(profile)
}

fn main() {
    let profile = match parse_profile() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: {e}");
            process::exit(2);
        }
    };

    let t_start = Instant::now();
    println!("PROFILE={profile:?}");
    let dataset = Dataset::generate(TOTAL_ROWS);
    print_dataset_summary(&dataset);

    let res: Result<(), String> = match profile {
        Profile::Mac | Profile::Linux => (|| {
            let (decode_rounds, main_rounds, second_rounds) = match profile {
                Profile::Mac => (2, 16, 8),
                Profile::Linux => (3, 8, 8),
                _ => unreachable!(),
            };
            let mut expected_row_hash: Option<u64> = None;

            let ctrl_d_ok = run_control_verifier_sensitivity()?;
            let ctrl_a_ok = run_control_aa(&dataset, 4, &mut expected_row_hash)?;
            let ctrl_b_ok = run_control_delay(&dataset, 4, expected_row_hash)?;
            let ctrl_c_ok = run_control_timer()?;
            println!(
                "ALL_CONTROLS ctrl_a={} ctrl_b={} ctrl_c={} ctrl_d={}",
                if ctrl_a_ok { "PASS" } else { "FAIL" },
                if ctrl_b_ok { "PASS" } else { "FAIL" },
                if ctrl_c_ok { "PASS" } else { "FAIL" },
                if ctrl_d_ok { "PASS" } else { "FAIL" },
            );

            run_decode_only_diagnostic(&dataset, decode_rounds)?;

            run_series(
                &dataset,
                "main",
                CommitPolicy {
                    max_rows: COMMIT_ROWS,
                    max_interval: None,
                },
                1,
                main_rounds,
                true,
                false,
                [WireFormat::Rkyv, WireFormat::PostcardOwned],
                &mut expected_row_hash,
            )?;

            run_series(
                &dataset,
                "second",
                CommitPolicy {
                    max_rows: COMMIT_ROWS,
                    max_interval: Some(COMMIT_INTERVAL),
                },
                1,
                second_rounds,
                true,
                false,
                [WireFormat::Rkyv, WireFormat::PostcardOwned],
                &mut expected_row_hash,
            )?;

            Ok(())
        })(),
        Profile::Controls => (|| {
            let mut expected_row_hash: Option<u64> = None;
            let ctrl_d_ok = run_control_verifier_sensitivity()?;
            let ctrl_a_ok = run_control_aa(&dataset, 4, &mut expected_row_hash)?;
            let ctrl_b_ok = run_control_delay(&dataset, 4, expected_row_hash)?;
            let ctrl_c_ok = run_control_timer()?;
            println!(
                "ALL_CONTROLS ctrl_a={} ctrl_b={} ctrl_c={} ctrl_d={}",
                if ctrl_a_ok { "PASS" } else { "FAIL" },
                if ctrl_b_ok { "PASS" } else { "FAIL" },
                if ctrl_c_ok { "PASS" } else { "FAIL" },
                if ctrl_d_ok { "PASS" } else { "FAIL" },
            );
            run_decode_only_diagnostic(&dataset, 3)?;
            Ok(())
        })(),
        Profile::Sensitivity => run_sensitivity_suite(&dataset),
    };

    println!(
        "TOTAL_WALL_SECS={:.3}",
        t_start.elapsed().as_secs_f64()
    );
    if let Err(e) = res {
        eprintln!("FATAL: {e}");
        process::exit(1);
    }
}
