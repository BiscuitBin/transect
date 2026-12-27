use crate::JsonText;
use serde::{Deserialize, Serialize};

/// The type of a column.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ColumnType {
    /// `true` or `false`.
    Boolean,
    /// A signed 64-bit integer.
    Integer,
    /// A finite 64-bit float.
    Float,
    /// UTF-8 text.
    Text,
    /// Bytes.
    Bytes,
    /// An instant, in UTC to the microsecond.
    Timestamp,
    /// A json value, stored as its text.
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

/// One value of a row. A column that has none is left out.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[non_exhaustive]
pub enum Value {
    /// For a boolean column.
    Boolean(bool),
    /// For an integer column.
    Integer(i64),
    /// For a float column. One that is not finite does not fit.
    Float(f64),
    /// For a text column.
    Text(String),
    /// For a bytes column.
    Bytes(Vec<u8>),
    /// For a timestamp column: UTC microseconds since the Unix epoch.
    Timestamp(i64),
    /// For a json column. The text `null` counts as leaving the column out.
    Json(JsonText),
}

impl Value {
    /// How many bytes this value adds to the size of its row.
    ///
    /// ```
    /// use libtransect::Value;
    /// assert_eq!(Value::Integer(1).size(), 8);
    /// assert_eq!(Value::Text("é".to_owned()).size(), 2);
    /// ```
    #[must_use]
    pub fn size(&self) -> usize {
        match self {
            Self::Boolean(_) => 1,
            Self::Integer(_) | Self::Float(_) | Self::Timestamp(_) => 8,
            Self::Text(value) => value.len(),
            Self::Bytes(value) => value.len(),
            Self::Json(value) => value.as_str().len(),
        }
    }

    /// Whether the value can be stored in a column of this type. Nothing is converted.
    pub(crate) const fn fits(&self, column: ColumnType) -> bool {
        match (self, column) {
            (Self::Boolean(_), ColumnType::Boolean)
            | (Self::Integer(_), ColumnType::Integer)
            | (Self::Text(_), ColumnType::Text)
            | (Self::Bytes(_), ColumnType::Bytes)
            | (Self::Json(_), ColumnType::Json) => true,
            (Self::Float(value), ColumnType::Float) => value.is_finite(),
            // The store takes the two ends as minus and plus infinity.
            (Self::Timestamp(value), ColumnType::Timestamp) => {
                -i64::MAX < *value && *value < i64::MAX
            }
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
    use crate::Json;

    fn examples() -> [(Value, ColumnType, usize); 7] {
        let json = JsonText::new(&Json::Text("é".to_owned())).unwrap();
        [
            (Value::Boolean(false), ColumnType::Boolean, 1),
            (Value::Integer(i64::MIN), ColumnType::Integer, 8),
            (Value::Float(-0.0), ColumnType::Float, 8),
            (Value::Text("a\0é".to_owned()), ColumnType::Text, 4),
            (Value::Bytes(vec![0, 255, 0]), ColumnType::Bytes, 3),
            (Value::Timestamp(-1), ColumnType::Timestamp, 8),
            (Value::Json(json), ColumnType::Json, 4),
        ]
    }

    #[test]
    fn a_value_fits_its_own_type_and_no_other() {
        for (value, own, _) in examples() {
            for (_, column, _) in examples() {
                assert_eq!(value.fits(column), column == own, "{value:?} {column:?}");
            }
        }
    }

    #[test]
    fn a_float_fits_when_it_is_finite() {
        for (value, expected) in [
            (f64::MAX, true),
            (f64::NAN, false),
            (f64::INFINITY, false),
            (f64::NEG_INFINITY, false),
        ] {
            assert_eq!(Value::Float(value).fits(ColumnType::Float), expected);
        }
    }

    #[test]
    fn a_timestamp_fits_between_the_infinities_of_the_store() {
        for (value, expected) in [
            (i64::MIN, false),
            (i64::MIN + 1, false),
            (i64::MIN + 2, true),
            (i64::MAX - 1, true),
            (i64::MAX, false),
        ] {
            let fits = Value::Timestamp(value).fits(ColumnType::Timestamp);
            assert_eq!(fits, expected, "{value}");
        }
    }

    #[test]
    fn a_size_counts_the_bytes_of_the_value() {
        for (value, _, size) in examples() {
            assert_eq!(value.size(), size, "{value:?}");
        }
    }
}
