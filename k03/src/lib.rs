use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

pub const TABLE_NAME: &str = "events_ingest_01"; // exact 16 characters
pub const SCHEMA_VERSION: u16 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct Envelope {
    pub producer_id: u32,
    pub schema_version: u16,
    pub timestamp: i64,
    pub table_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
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
    pub payload_tag: [u8; 24],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub struct WireMessage {
    pub envelope: Envelope,
    pub row: EventRow,
}

pub fn encode_rkyv(msg: &WireMessage) -> rkyv::util::AlignedVec {
    rkyv::to_bytes::<rkyv::rancor::Error>(msg).expect("rkyv encode")
}

pub fn access_rkyv(bytes: &[u8]) -> Result<&ArchivedWireMessage, rkyv::rancor::Error> {
    rkyv::access::<ArchivedWireMessage, rkyv::rancor::Error>(bytes)
}

pub fn encode_postcard(msg: &WireMessage) -> Vec<u8> {
    postcard::to_allocvec(msg).expect("postcard encode")
}

pub fn decode_postcard(bytes: &[u8]) -> Result<WireMessage, postcard::Error> {
    postcard::from_bytes::<WireMessage>(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_msg() -> WireMessage {
        WireMessage {
            envelope: Envelope {
                producer_id: 2,
                schema_version: SCHEMA_VERSION,
                timestamp: 1_735_430_000_000_000,
                table_name: TABLE_NAME.to_owned(),
            },
            row: EventRow {
                event_id: 42,
                user_id: 9001,
                latency_ms: 12.34,
                score: Some(0.875),
                is_error: false,
                status_code: 200,
                service: "svc_auth_001".to_owned(),
                endpoint: "/api/v1/resource/endpoint_01".to_owned(),
                trace_id: Some("0123456789abcdef0123456789abcdef".to_owned()),
                payload_tag: [0xAB; 24],
            },
        }
    }

    #[test]
    fn rkyv_validated_access_and_corruption_rejection() {
        let msg = sample_msg();
        let bytes = encode_rkyv(&msg);
        let archived = access_rkyv(&bytes).expect("valid rkyv");
        assert_eq!(archived.envelope.schema_version.to_native(), SCHEMA_VERSION);
        assert_eq!(archived.envelope.table_name.as_str(), TABLE_NAME);
        assert_eq!(archived.row.event_id.to_native(), 42);
        assert_eq!(archived.row.service.as_str(), "svc_auth_001");
        assert_eq!(
            archived.row.trace_id.as_ref().map(|s| s.as_str()),
            Some("0123456789abcdef0123456789abcdef")
        );
        assert_eq!(archived.row.payload_tag, [0xAB; 24]);

        // Corrupt a string byte to invalid UTF-8 to prove rkyv::access runs bytecheck validation
        let mut corrupted = bytes.clone();
        if let Some(pos) = corrupted
            .windows(12)
            .position(|w| w == b"svc_auth_001")
        {
            corrupted[pos] = 0xFF;
            assert!(access_rkyv(&corrupted).is_err());
        } else {
            panic!("could not find service bytes in rkyv buffer");
        }
    }

    #[test]
    fn postcard_roundtrip() {
        let msg = sample_msg();
        let bytes = encode_postcard(&msg);
        let decoded = decode_postcard(&bytes).expect("valid postcard");
        assert_eq!(decoded, msg);
    }
}
