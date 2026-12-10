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
    /// Returns a parsing error for invalid input.
    pub fn parse(input: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str::<serde_json::Value>(input).map(|v| Self(v.to_string()))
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
        }
    }

    pub(crate) const fn fits(&self, ty: ColumnType) -> bool {
        match (self, ty) {
            (Self::Boolean(_), ColumnType::Boolean)
            | (Self::Integer(_), ColumnType::Integer)
            | (Self::Text(_), ColumnType::Text)
            | (Self::Bytes(_), ColumnType::Bytes)
            | (Self::Json(_), ColumnType::Json) => true,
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
        ] {
            assert_eq!(v.size_bytes(), size);
        }
        assert!(CompactJson::parse("{").is_err());
    }
}
