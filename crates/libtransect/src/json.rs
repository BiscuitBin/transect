//! The one serializer for every json value and every table definition.

use serde::{Deserialize, Deserializer, Serialize, de::Error as _};
use std::{collections::BTreeMap, fmt};

/// How deep the arrays and objects of a json value may nest. A host that converts its
/// own values counts the levels and stops at the first one past this: a value of its own
/// may nest without end, and a [`Json`] many thousands of levels deep overflows the stack
/// when it is dropped.
///
/// ```
/// use libtransect::{Json, JsonText, MAX_JSON_DEPTH};
/// let nested = |depth| (0..depth).fold(Json::Null, |inner, _| Json::Array(vec![inner]));
/// assert!(JsonText::new(&nested(MAX_JSON_DEPTH)).is_some());
/// assert!(JsonText::new(&nested(MAX_JSON_DEPTH + 1)).is_none());
/// ```
pub const MAX_JSON_DEPTH: usize = 128;

/// A json value, as a host builds it.
///
/// Its `Display` is the text the client stores, which is the same for equal values:
///
/// - an object's keys are in the order of their UTF-8 bytes, at every depth;
/// - there is no space between tokens, and only what JSON requires is escaped;
/// - a float has the fewest digits that read back as the same float, and always a
///   fraction or an exponent. It takes an exponent, written like `1e16` or `2.5e-7`,
///   from 1e16 up and below 1e-4, and never otherwise.
///
/// ```
/// use libtransect::Json;
/// let value = Json::Object([
///     ("n".to_owned(), Json::Float(1.0)),
///     ("a".to_owned(), Json::Array(vec![Json::Null, Json::Integer(-7)])),
/// ].into());
/// assert_eq!(value.to_string(), r#"{"a":[null,-7],"n":1.0}"#);
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Json {
    /// `null`. A column whose whole value is null is absent.
    Null,
    /// `true` or `false`.
    Boolean(bool),
    /// A signed 64-bit integer.
    Integer(i64),
    /// A float, which must be finite to be stored.
    Float(f64),
    /// Text.
    Text(String),
    /// An array, which keeps its order.
    Array(Vec<Self>),
    /// An object.
    Object(BTreeMap<String, Self>),
}

/// What is left to write, or to check, with the depth of each value.
enum Step<'a> {
    Value(&'a Json),
    Key(&'a str),
    Token(&'static str),
}

impl fmt::Display for Json {
    // It keeps a stack instead of calling itself: recursion fails the `metrics` gate.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut left = vec![Step::Value(self)];
        while let Some(step) = left.pop() {
            match step {
                Step::Token(token) => f.write_str(token)?,
                Step::Key(key) => {
                    write_text(f, key)?;
                    f.write_str(":")?;
                }
                Step::Value(value) => write_value(f, value, &mut left)?,
            }
        }
        Ok(())
    }
}

/// Writes a scalar or an opening bracket; what follows it goes on the stack, last first.
fn write_value<'a>(
    f: &mut fmt::Formatter<'_>,
    value: &'a Json,
    left: &mut Vec<Step<'a>>,
) -> fmt::Result {
    match value {
        Json::Null => f.write_str("null"),
        Json::Boolean(value) => write!(f, "{value}"),
        Json::Integer(value) => write!(f, "{value}"),
        // The standard library's `Debug` for a float is the form described above.
        Json::Float(value) => write!(f, "{value:?}"),
        Json::Text(value) => write_text(f, value),
        Json::Array(items) => {
            left.push(Step::Token("]"));
            for (index, item) in items.iter().enumerate().rev() {
                left.push(Step::Value(item));
                left.extend((index > 0).then_some(Step::Token(",")));
            }
            f.write_str("[")
        }
        Json::Object(members) => {
            left.push(Step::Token("}"));
            for (index, (key, member)) in members.iter().enumerate().rev() {
                left.extend([Step::Value(member), Step::Key(key)]);
                left.extend((index > 0).then_some(Step::Token(",")));
            }
            f.write_str("{")
        }
    }
}

fn write_text(f: &mut fmt::Formatter<'_>, text: &str) -> fmt::Result {
    f.write_str("\"")?;
    // Whole pieces, because a text can be long: only the last character of one is escaped.
    for piece in text.split_inclusive(is_escaped) {
        f.write_str(piece.strip_suffix(is_escaped).unwrap_or(piece))?;
        match piece.chars().next_back() {
            Some('"') => f.write_str("\\\"")?,
            Some('\\') => f.write_str("\\\\")?,
            Some('\u{8}') => f.write_str("\\b")?,
            Some('\u{c}') => f.write_str("\\f")?,
            Some('\n') => f.write_str("\\n")?,
            Some('\r') => f.write_str("\\r")?,
            Some('\t') => f.write_str("\\t")?,
            Some(other @ '\0'..='\u{1f}') => write!(f, "\\u{:04x}", u32::from(other))?,
            _ => (),
        }
    }
    f.write_str("\"")
}

const fn is_escaped(character: char) -> bool {
    matches!(character, '"' | '\\' | '\0'..='\u{1f}')
}

/// A json value as the text that is stored, and whose bytes count towards the row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct JsonText(String);

impl JsonText {
    /// The text of a value, or `None` if the value does not fit a json column: a float
    /// in it is not finite, or it nests deeper than [`MAX_JSON_DEPTH`].
    ///
    /// ```
    /// use libtransect::{Json, JsonText};
    /// let text = JsonText::new(&Json::Text("é\n".to_owned())).unwrap();
    /// assert_eq!(text.as_str(), r#""é\n""#);
    /// assert!(JsonText::new(&Json::Float(f64::NAN)).is_none());
    /// ```
    #[must_use]
    pub fn new(value: &Json) -> Option<Self> {
        fits(value).then(|| Self(value.to_string()))
    }

    /// Stands for the text of a value that holds more than `limit` other values and characters
    /// of text, all together. Such a text is longer than `limit` bytes, so a host that knows it
    /// need not read the value to its end: its parts may be shared, and have no end of them.
    /// With [`Client::max_row_size`](crate::Client::max_row_size) for the limit, the write is
    /// refused as oversize, unless something else in it does not fit.
    ///
    /// ```
    /// assert_eq!(libtransect::JsonText::longer_than(10).as_str().len(), 12);
    /// ```
    #[must_use]
    pub fn longer_than(limit: usize) -> Self {
        Self(format!("\"{}\"", " ".repeat(limit)))
    }

    /// The text itself.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Takes any text that is json, without space around it: so `null` is written in one way
/// only. It comes from another process of the same client, and nothing checks that the rest
/// is in the one form too: the order of the keys, the space inside and how a number is written.
impl<'de> Deserialize<'de> for JsonText {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        // Read like this, a value may nest to any depth.
        let read: Result<serde::de::IgnoredAny, _> = serde_json::from_str(&text);
        read.map_err(D::Error::custom)?;
        if text.trim().len() != text.len() {
            return Err(D::Error::custom("there is space around it"));
        }
        Ok(Self(text))
    }
}

fn fits(value: &Json) -> bool {
    let mut left = vec![(value, 0_usize)];
    while let Some((value, depth)) = left.pop() {
        let inside = depth.saturating_add(1);
        match value {
            Json::Float(value) if !value.is_finite() => return false,
            Json::Array(_) | Json::Object(_) if inside > MAX_JSON_DEPTH => return false,
            Json::Array(items) => left.extend(items.iter().map(|item| (item, inside))),
            Json::Object(members) => {
                left.extend(members.values().map(|member| (member, inside)));
            }
            _ => (),
        }
    }
    true
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;

    fn text(value: &str) -> Json {
        Json::Text(value.to_owned())
    }

    fn object<const N: usize>(members: [(&str, Json); N]) -> Json {
        Json::Object(
            members
                .into_iter()
                .map(|(key, member)| (key.to_owned(), member))
                .collect(),
        )
    }

    #[test]
    fn keys_are_sorted_at_every_depth_and_arrays_keep_their_order() {
        let inner = object([("z", Json::Integer(1)), ("é", Json::Null), ("B", text(""))]);
        let value = object([
            (
                "b",
                Json::Array(vec![Json::Boolean(true), inner, text("a")]),
            ),
            ("a", object([])),
            ("", Json::Array(vec![])),
        ]);
        assert_eq!(
            value.to_string(),
            r#"{"":[],"a":{},"b":[true,{"B":"","z":1,"é":null},"a"]}"#
        );
    }

    #[test]
    fn a_string_escapes_only_what_json_requires() {
        assert_eq!(
            text("\0\u{1}\u{8}\t\n\u{b}\u{c}\r\u{1f} \"\\/\u{7f}é\u{2028}😀").to_string(),
            "\"\\u0000\\u0001\\b\\t\\n\\u000b\\f\\r\\u001f \\\"\\\\/\u{7f}é\u{2028}😀\""
        );
        assert_eq!(object([("\n", Json::Null)]).to_string(), r#"{"\n":null}"#);
    }

    #[test]
    fn integers_are_plain_decimals_to_the_ends_of_64_bits() {
        assert_eq!(Json::Integer(i64::MIN).to_string(), "-9223372036854775808");
        assert_eq!(Json::Integer(i64::MAX).to_string(), "9223372036854775807");
    }

    #[test]
    fn floats_have_one_shortest_form_that_stays_a_float() {
        for (value, expected) in [
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (1.0, "1.0"),
            (0.1, "0.1"),
            (-2.5, "-2.5"),
            (0.1 + 0.2, "0.30000000000000004"),
            (0.0001, "0.0001"),
            (0.000_01, "1e-5"),
            (2.5e-7, "2.5e-7"),
            (9_007_199_254_740_992.0, "9007199254740992.0"),
            (1e16, "1e16"),
            (1.5e300, "1.5e300"),
            (f64::MAX, "1.7976931348623157e308"),
            (f64::from_bits(1), "5e-324"),
        ] {
            let written = Json::Float(value).to_string();
            assert_eq!(written, expected);
            // A reader takes it for a float, and the same one.
            let read: serde_json::Value = serde_json::from_str(&written).unwrap();
            assert!(read.is_f64(), "{written}");
            assert_eq!(read.as_f64().unwrap().to_bits(), value.to_bits());
        }
    }

    #[test]
    fn a_value_that_is_not_finite_at_any_depth_does_not_fit() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let nested = object([("a", Json::Array(vec![Json::Null, Json::Float(value)]))]);
            assert_eq!(JsonText::new(&nested), None);
        }
    }

    #[test]
    fn values_nest_to_the_limit_and_no_deeper() {
        let nested = |depth| (0..depth).fold(Json::Null, |inner, _| object([("v", inner)]));
        let deepest = nested(MAX_JSON_DEPTH);
        assert_eq!(
            JsonText::new(&deepest).unwrap().as_str(),
            deepest.to_string()
        );
        assert_eq!(JsonText::new(&nested(MAX_JSON_DEPTH + 1)), None);
        assert_eq!(JsonText::new(&Json::Array(vec![deepest])), None);
    }

    #[test]
    fn a_parser_reads_back_what_was_written() {
        let value = object([
            (
                "k\"\\\u{1}",
                Json::Array(vec![Json::Null, Json::Boolean(false)]),
            ),
            (
                "n",
                object([("x", Json::Float(1e-9)), ("y", text("\u{85}"))]),
            ),
        ]);
        let read: serde_json::Value = serde_json::from_str(&value.to_string()).unwrap();
        assert_eq!(
            read,
            serde_json::json!({"k\"\\\u{1}": [null, false], "n": {"x": 1e-9, "y": "\u{85}"}})
        );
    }
}
