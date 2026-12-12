#[path = "value_json.rs"]
mod json;

/// Logical type declared for a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ColumnType {
    /// One truth value.
    Boolean,
    /// Signed 64-bit integer.
    Integer,
    /// Finite double.
    Float,
    /// UTF-8 text, including embedded NUL.
    Text,
    /// Arbitrary octets.
    Bytes,
    /// UTC microseconds since the Unix epoch.
    Timestamp,
    /// Compact UTF-8 JSON.
    Json,
}

impl ColumnType {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Boolean => "boolean",
            Self::Integer => "integer",
            Self::Float => "float",
            Self::Text => "text",
            Self::Bytes => "bytes",
            Self::Timestamp => "timestamp",
            Self::Json => "json",
        }
    }
}

/// A JSON value encoded once, for both size accounting and storage.
///
/// ```
/// let text = libtransect::CompactJson::parse(r#"[ "é", 1 ]"#)?;
/// assert_eq!(text.as_str(), r#"["é",1]"#);
/// # Ok::<(), serde_json::Error>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompactJson(String);

impl CompactJson {
    /// Parse and encode JSON without inter-token whitespace.
    ///
    /// # Errors
    /// Rejects invalid JSON, integer tokens outside the signed 64-bit range,
    /// non-finite numbers, and nesting beyond 128 containers. A top-level
    /// null omits a JSON column when the row is prepared.
    pub fn parse(input: &str) -> Result<Self, serde_json::Error> {
        json::compact(input).map(Self)
    }

    /// The exact text stored in the file.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One supplied column value. A missing optional column is represented by omission.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Value {
    /// Boolean value.
    Boolean(bool),
    /// Signed integer.
    Integer(i64),
    /// Finite floating-point value.
    Float(f64),
    /// UTF-8 text.
    Text(String),
    /// Binary data.
    Bytes(Vec<u8>),
    /// UTC microseconds since the Unix epoch.
    Timestamp(i64),
    /// Parsed, compact JSON text.
    Json(CompactJson),
    /// A host-validated JSON value whose compact encoding exceeds this confluence's row limit.
    /// A host can supply this in place of materializing the text. Other columns and the
    /// tenant still undergo ordinary validation before the row is refused.
    OversizeJson,
}

impl Value {
    /// Number of value bytes charged to this row.
    #[must_use]
    pub fn size_bytes(&self) -> usize {
        match self {
            Self::Boolean(_) => 1,
            Self::Integer(_) | Self::Float(_) | Self::Timestamp(_) => 8,
            Self::Text(s) => s.len(),
            Self::Bytes(b) => b.len(),
            Self::Json(j) => j.as_str().len(),
            Self::OversizeJson => usize::MAX,
        }
    }

    pub(crate) const fn fits(&self, ty: ColumnType) -> bool {
        match (self, ty) {
            (Self::Boolean(_), ColumnType::Boolean)
            | (Self::Integer(_), ColumnType::Integer)
            | (Self::Text(_), ColumnType::Text)
            | (Self::Bytes(_), ColumnType::Bytes)
            | (Self::Json(_) | Self::OversizeJson, ColumnType::Json) => true,
            (Self::Float(f), ColumnType::Float) => f.is_finite(),
            (Self::Timestamp(t), ColumnType::Timestamp) => *t != i64::MIN + 1 && *t != i64::MAX,
            _ => false,
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;
    #[test]
    fn sizes_count_only_stored_value_bytes() {
        let json = CompactJson::parse(" { \"v\" : \"é\" } ").unwrap();
        assert_eq!(json.as_str(), "{\"v\":\"é\"}");
        for (v, size) in [
            (Value::Boolean(false), 1),
            (Value::Integer(4), 8),
            (Value::Float(-0.0), 8),
            (Value::Text("a\0é".into()), 4),
            (Value::Bytes(vec![0; 3]), 3),
            (Value::Timestamp(-1), 8),
            (Value::Json(json), 10),
            (Value::OversizeJson, usize::MAX),
        ] {
            assert_eq!(v.size_bytes(), size);
        }
        assert!(CompactJson::parse("{").is_err());
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod json_tests {
    use super::*;

    fn nest_array(depth: usize) -> String {
        format!("{}0{}", "[".repeat(depth), "]".repeat(depth))
    }

    #[test]
    fn json_depth_allows_128_containers_and_rejects_129() {
        for depth in [1, 127, 128] {
            let input = nest_array(depth);
            assert_eq!(CompactJson::parse(&input).unwrap().as_str(), input);
        }
        assert!(CompactJson::parse(&nest_array(129)).is_err());
        let input = format!("{}0{}", "{\"v\":".repeat(128), "}".repeat(128));
        assert_eq!(CompactJson::parse(&input).unwrap().as_str(), input);
    }

    #[test]
    fn reject_out_of_range_json_integers_before_the_parser_can_round_them() {
        for token in [
            "9223372036854775808",
            "-9223372036854775809",
            "18446744073709551616",
            "-123456789012345678901234567890",
            "1e9999",
        ] {
            let input = format!("{{\"nested\":[{token}]}}");
            assert!(CompactJson::parse(&input).is_err(), "{token}");
        }
        for token in [
            "-9223372036854775808",
            "9223372036854775807",
            "1.84e19",
            "1.0",
            "false",
            r#""x\u00e9""#,
        ] {
            assert!(CompactJson::parse(token).is_ok(), "{token}");
        }
    }

    #[test]
    fn finite_json_float_preserves_its_nearest_binary64_value() {
        for token in [
            "2.0030397744267762e-253",
            "1.7976931348623157e308",
            "4.9406564584124654e-324",
            "-1e-9999",
            "-0.0",
        ] {
            let actual = CompactJson::parse(token).unwrap();
            assert_eq!(
                actual.as_str().parse::<f64>().unwrap().to_bits(),
                token.parse::<f64>().unwrap().to_bits(),
                "{token}"
            );
        }
    }

    #[test]
    fn compact_json_preserves_nested_null_and_literal_strings() {
        assert_eq!(CompactJson::parse("null").unwrap().as_str(), "null");
        let input =
            r#" { "\u00e9": [null, "9223372036854775808", "escaped\"-1234567890123456789012"] } "#;
        assert_eq!(
            CompactJson::parse(input).unwrap().as_str(),
            r#"{"é":[null,"9223372036854775808","escaped\"-1234567890123456789012"]}"#
        );
    }

    #[test]
    fn reject_malformed_json_around_the_outermost_container() {
        for text in [
            "[",
            "{",
            "[1",
            "[1,]",
            "{\"a\":1,}",
            "[1,2] x",
            "{false:0}",
            "{\"a\" 0}",
            "{\"a\": }",
            "[1 2]",
            "[\u{b}]",
            "1 2",
            "\u{c} {}",
            "{\"a\":01}",
            "NaN",
            "[-]",
            "[-01]",
            "[1e]",
            "[1E+]",
            "[1.E0]",
            "[.5]",
            "[1}",
        ] {
            assert!(CompactJson::parse(text).is_err(), "{text:?}");
        }
        assert_eq!(CompactJson::parse(" {}\n").unwrap().as_str(), "{}");
        assert_eq!(CompactJson::parse("[ ]").unwrap().as_str(), "[]");
    }
}
