//! Canonical 10-column event workload and 32-byte metadata envelope.

use rkyv::{Archive, Serialize as RkyvSerialize};

pub const TOTAL_ROWS: usize = 100_000;
pub const NUM_PRODUCERS: usize = 4;
pub const CHANNEL_BOUND: usize = 16_384;
pub const COMMIT_WINDOW_ROWS: usize = 50_000;
pub const COMMIT_WINDOW_MS: u64 = 250;
pub const TABLE_NAME: &str = "analytics_events"; // 16 chars

const SERVICES: [&str; 8] = [
    "checkout-api",
    "billing-core",
    "auth-gateway",
    "search-index",
    "order-router",
    "ledger-store",
    "notify-queue",
    "profile-edge",
];

const ENDPOINTS: [&str; 8] = [
    "/api/v2/orders/checkout/init",
    "/api/v2/billing/invoice/sync",
    "/api/v2/auth/session/refresh",
    "/api/v2/search/catalog/query",
    "/api/v2/orders/status/lookup",
    "/api/v2/ledger/entries/write",
    "/api/v2/notify/dispatch/send",
    "/api/v2/profile/prefs/update",
];

#[derive(Debug, Clone, PartialEq, Archive, RkyvSerialize)]
pub struct Envelope {
    pub producer_id: u32,
    pub schema_version: u16,
    pub ingested_ts_us: i64,
    pub table_name: String,
}

#[derive(Debug, Clone, PartialEq, Archive, RkyvSerialize)]
pub struct EventRow {
    pub event_id: i64,
    pub user_id: i64,
    pub latency_ms: f64,
    pub score: Option<f64>,
    pub is_error: bool,
    pub status_code: i32,
    pub service: String,
    pub endpoint: String,
    pub trace_id: Option<String>,
    pub payload_tag: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Archive, RkyvSerialize)]
pub struct LogicalEvent {
    pub envelope: Envelope,
    pub row: EventRow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpectedStats {
    pub row_count: i64,
    pub sum_event_id: i128,
    pub count_trace_id: i64,
    pub count_score: i64,
    pub error_count: i64,
    pub sum_payload_bytes: i64,
    pub envelope_checksum: u64,
}

#[inline]
pub fn fold_envelope_checksum(
    acc: u64,
    producer_id: u32,
    schema_version: u16,
    ingested_ts_us: i64,
    table_name: &str,
) -> u64 {
    let tag = (producer_id as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ ((schema_version as u64) << 48)
        ^ (ingested_ts_us as u64)
        ^ (table_name.len() as u64);
    acc.wrapping_add(tag)
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

pub fn generate_event(global_idx: usize, producer_id: u32) -> LogicalEvent {
    let idx = global_idx as u64;
    let event_id = (global_idx as i64) + 1;
    let user_id = 10_000 + ((global_idx as i64 * 7_919) % 500_000);
    let latency_ms = 1.25 + ((global_idx % 10_000) as f64) * 0.037;
    let score = if global_idx % 10 == 0 {
        None
    } else {
        Some(((global_idx % 1_000) as f64) / 1_000.0)
    };
    let is_error = global_idx % 20 == 0;
    let status_code = if is_error {
        500 + (global_idx % 4) as i32
    } else {
        200
    };
    let service = SERVICES[global_idx % SERVICES.len()].to_owned();
    let endpoint = ENDPOINTS[(global_idx / SERVICES.len()) % ENDPOINTS.len()].to_owned();

    // 20% null trace_id; non-null is 32-char hex string.
    let trace_id = if global_idx % 5 == 0 {
        None
    } else {
        let h1 = splitmix64(idx.wrapping_mul(2).wrapping_add(1));
        let h2 = splitmix64(idx.wrapping_mul(2).wrapping_add(2));
        Some(format!("{h1:016x}{h2:016x}"))
    };

    // 24-byte deterministic payload_tag.
    let p0 = splitmix64(idx ^ 0xA5A5_A5A5_A5A5_A5A5).to_le_bytes();
    let p1 = splitmix64(idx ^ 0x5A5A_5A5A_5A5A_5A5A).to_le_bytes();
    let p2 = splitmix64(idx ^ 0x1234_5678_9ABC_DEF0).to_le_bytes();
    let mut payload_tag = Vec::with_capacity(24);
    payload_tag.extend_from_slice(&p0);
    payload_tag.extend_from_slice(&p1);
    payload_tag.extend_from_slice(&p2);

    let envelope = Envelope {
        producer_id,
        schema_version: 1 + (global_idx % 3) as u16,
        ingested_ts_us: 1_735_689_600_000_000_i64 + (global_idx as i64) * 17,
        table_name: TABLE_NAME.to_owned(),
    };

    LogicalEvent {
        envelope,
        row: EventRow {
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
        },
    }
}

/// Deterministically generates `total_rows` events partitioned across `num_producers`.
pub fn generate_workload(
    total_rows: usize,
    num_producers: usize,
) -> (Vec<Vec<LogicalEvent>>, ExpectedStats) {
    assert!(num_producers > 0);
    let base = total_rows / num_producers;
    let rem = total_rows % num_producers;

    let mut shards = Vec::with_capacity(num_producers);
    let mut global_idx = 0usize;

    let mut sum_event_id: i128 = 0;
    let mut count_trace_id: i64 = 0;
    let mut count_score: i64 = 0;
    let mut error_count: i64 = 0;
    let mut sum_payload_bytes: i64 = 0;
    let mut envelope_checksum: u64 = 0;

    for producer_id in 0..num_producers {
        let count = base + usize::from(producer_id < rem);
        let mut shard = Vec::with_capacity(count);
        for _ in 0..count {
            let ev = generate_event(global_idx, producer_id as u32);
            sum_event_id += i128::from(ev.row.event_id);
            if ev.row.trace_id.is_some() {
                count_trace_id += 1;
            }
            if ev.row.score.is_some() {
                count_score += 1;
            }
            if ev.row.is_error {
                error_count += 1;
            }
            sum_payload_bytes += ev.row.payload_tag.len() as i64;
            envelope_checksum = fold_envelope_checksum(
                envelope_checksum,
                ev.envelope.producer_id,
                ev.envelope.schema_version,
                ev.envelope.ingested_ts_us,
                &ev.envelope.table_name,
            );
            shard.push(ev);
            global_idx += 1;
        }
        shards.push(shard);
    }

    let expected = ExpectedStats {
        row_count: total_rows as i64,
        sum_event_id,
        count_trace_id,
        count_score,
        error_count,
        sum_payload_bytes,
        envelope_checksum,
    };

    (shards, expected)
}
