//! Four single-row wire format encoders and consumers.

pub mod arrow_ipc;
pub mod msgpack_fmt;
pub mod postcard_fmt;
pub mod rkyv_fmt;

/// Zero-copy serde byte-slice helper so `payload_tag` encodes as native binary
/// (not a sequence of integers) in both `postcard` and `rmp-serde` (MessagePack).
pub mod serde_bytes_wire {
    use serde::{Deserializer, Serializer};

    pub fn serialize<S>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_bytes(bytes)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<&'de [u8], D::Error>
    where
        D: Deserializer<'de>,
    {
        struct BorrowedBytesVisitor;

        impl<'de> serde::de::Visitor<'de> for BorrowedBytesVisitor {
            type Value = &'de [u8];

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("borrowed byte slice")
            }

            fn visit_borrowed_bytes<E>(self, v: &'de [u8]) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(v)
            }
        }

        deserializer.deserialize_bytes(BorrowedBytesVisitor)
    }
}

/// Zero-copy optional byte-slice deserializer for dynamic MessagePack rows
/// where `payload_tag` may be missing or null.
pub mod serde_opt_bytes_wire {
    use serde::Deserializer;

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<&'de [u8]>, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct OptBorrowedBytesVisitor;

        impl<'de> serde::de::Visitor<'de> for OptBorrowedBytesVisitor {
            type Value = Option<&'de [u8]>;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("optional borrowed byte slice")
            }

            fn visit_none<E>(self) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(None)
            }

            fn visit_unit<E>(self) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(None)
            }

            fn visit_some<D2>(self, deserializer: D2) -> Result<Self::Value, D2::Error>
            where
                D2: Deserializer<'de>,
            {
                super::serde_bytes_wire::deserialize(deserializer).map(Some)
            }

            fn visit_borrowed_bytes<E>(self, v: &'de [u8]) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                Ok(Some(v))
            }
        }

        deserializer.deserialize_option(OptBorrowedBytesVisitor)
    }
}
