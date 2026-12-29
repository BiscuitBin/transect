//! The one serializer for every json value and every table definition.

use serde::{Deserialize, Deserializer, Serialize, de::Error as _};
use std::{
    collections::{BTreeMap, TryReserveError},
    fmt, mem,
};

/// How deep the arrays and objects of a json value may nest. A host that converts its
/// own values stops where [`JsonWriter`] says so: a value of its own may nest without end,
/// and a [`Json`] many thousands of levels deep overflows the stack when it is dropped.
///
/// ```
/// use libtransect::{Json, JsonText, MAX_JSON_DEPTH};
/// let nested = |depth| (0..depth).fold(Json::Null, |inner, _| Json::Array(vec![inner]));
/// assert!(JsonText::new(&nested(MAX_JSON_DEPTH)).is_some());
/// assert!(JsonText::new(&nested(MAX_JSON_DEPTH + 1)).is_none());
/// ```
pub const MAX_JSON_DEPTH: usize = 128;

/// A json value, as a host builds it. [`JsonText`] is the text of it that the client stores.
/// A host with values of its own can write that text from them, without this: see
/// [`JsonText::write`].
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

/// What is left to write.
enum Step<'a> {
    Value(&'a Json),
    Member(&'a str, &'a Json),
    End,
}

impl Json {
    // It keeps a stack instead of calling itself: recursion fails the `metrics` gate.
    fn write(&self, to: &mut JsonWriter<'_>) {
        let mut left = vec![Step::Value(self)];
        while let Some(step) = left.pop() {
            match step {
                Step::Value(value) => value.write_part(to, &mut left),
                Step::Member(key, value) => {
                    to.key(key);
                    value.write_part(to, &mut left);
                }
                Step::End => to.end(),
            }
        }
    }

    /// Writes a scalar or an opening bracket; what follows it goes on the stack, last first.
    fn write_part<'a>(&'a self, to: &mut JsonWriter<'_>, left: &mut Vec<Step<'a>>) {
        match self {
            Self::Null => to.null(),
            Self::Boolean(value) => to.boolean(*value),
            Self::Integer(value) => to.integer(*value),
            Self::Float(value) => to.float(*value),
            Self::Text(value) => to.text(value),
            Self::Array(items) => {
                if to.start_array() {
                    left.push(Step::End);
                    left.extend(items.iter().rev().map(Step::Value));
                }
            }
            Self::Object(members) => {
                if to.start_object() {
                    left.push(Step::End);
                    let members = members.iter().rev();
                    left.extend(members.map(|(key, value)| Step::Member(key, value)));
                }
            }
        }
    }
}

/// Writes the text of one json value, part by part and in its order. [`JsonText::write`]
/// lends one.
///
/// It takes a value where one belongs: one in all, one after each key of an object, and any
/// number in an array. A call out of place, a float that is not finite or an array or object
/// past [`MAX_JSON_DEPTH`] spoils the text for good, and so does [`refuse`](Self::refuse).
/// Every call can still be made then, and none of them writes.
pub struct JsonWriter<'a> {
    text: jiter::JsonWriter<'a>,
    /// The arrays and objects that are open, the innermost last.
    open: Vec<Container>,
    /// Whether a value belongs here.
    wants_value: bool,
    fits: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Container {
    Array,
    Object,
}

impl fmt::Debug for JsonWriter<'_> {
    // Without the text: until it is finished, the bytes past it mean nothing.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JsonWriter")
            .field("open", &self.open)
            .field("fits", &self.fits)
            .finish_non_exhaustive()
    }
}

impl<'a> JsonWriter<'a> {
    fn new(text: &'a mut Vec<u8>) -> Self {
        Self {
            text: jiter::JsonWriter::new(text),
            open: Vec::new(),
            wants_value: true,
            fits: true,
        }
    }

    /// Whether the text is that of one whole value.
    fn finish(self) -> bool {
        self.text.finish();
        self.fits && self.open.is_empty() && !self.wants_value
    }

    /// Writes `null`.
    pub fn null(&mut self) {
        self.value(jiter::JsonWriter::write_null);
    }

    /// Writes `true` or `false`.
    pub fn boolean(&mut self, value: bool) {
        self.value(|text| text.write_bool(value));
    }

    /// Writes an integer.
    pub fn integer(&mut self, value: i64) {
        self.value(|text| text.write_i64(value));
    }

    /// Writes a float, which must be finite.
    pub fn float(&mut self, value: f64) {
        self.fits &= value.is_finite();
        self.value(|text| text.write_f64(value));
    }

    /// Writes a text.
    pub fn text(&mut self, value: &str) {
        self.value(|text| text.write_str(value));
    }

    /// Writes the key of the next value of an object. An object's keys must come in the order
    /// of their UTF-8 bytes, each of them once, or equal values have different texts. Nothing
    /// checks that.
    pub fn key(&mut self, key: &str) {
        self.fits &= self.open.last() == Some(&Container::Object) && !self.wants_value;
        self.wants_value = true;
        self.put(|text| text.write_key(key));
    }

    /// Opens an array, whose values come next, and then [`end`](Self::end). `false` means that
    /// it is too deep: it is not open, and has no end.
    pub fn start_array(&mut self) -> bool {
        self.start(Container::Array)
    }

    /// Opens an object, whose keys and values come next, and then [`end`](Self::end). `false`
    /// means that it is too deep: it is not open, and has no end.
    pub fn start_object(&mut self) -> bool {
        self.start(Container::Object)
    }

    /// Closes the innermost array or object.
    pub fn end(&mut self) {
        match self.open.pop() {
            Some(Container::Array) => self.put(jiter::JsonWriter::end_array),
            Some(Container::Object) => {
                self.fits &= !self.wants_value;
                self.put(jiter::JsonWriter::end_object);
            }
            None => self.refuse(),
        }
        self.wants_value = self.in_array();
    }

    /// Says that the host's value is not json, so that it has no text.
    pub const fn refuse(&mut self) {
        self.fits = false;
    }

    fn start(&mut self, container: Container) -> bool {
        self.take_place();
        let opens = self.open.len() < MAX_JSON_DEPTH;
        self.fits &= opens;
        if opens {
            self.open.push(container);
            self.wants_value = container == Container::Array;
            self.put(|text| match container {
                Container::Array => text.start_array(),
                Container::Object => text.start_object(),
            });
        }
        opens
    }

    fn value(&mut self, write: impl FnOnce(&mut jiter::JsonWriter<'a>) -> Written) {
        self.take_place();
        self.put(write);
    }

    /// Takes the place of one value.
    fn take_place(&mut self) {
        let next = self.in_array();
        self.fits &= mem::replace(&mut self.wants_value, next);
    }

    fn in_array(&self) -> bool {
        self.open.last() == Some(&Container::Array)
    }

    /// After a failure to write, which is one to find memory, there must be no other call.
    fn put(&mut self, write: impl FnOnce(&mut jiter::JsonWriter<'a>) -> Written) {
        self.fits = self.fits && write(&mut self.text).is_ok();
    }
}

type Written = Result<(), TryReserveError>;

/// A json value as the text that is stored, and whose bytes count towards the row.
///
/// It is the same for equal values:
///
/// - an object's keys are in the order of their UTF-8 bytes, at every depth;
/// - there is no space between tokens, and only what JSON requires is escaped;
/// - a float has the fewest digits that read back as the same float, and always a
///   fraction or an exponent. It takes an exponent, written like `1e+16` or `2.5e-7`,
///   from 1e16 up and below 1e-5, and never otherwise.
///
/// ```
/// use libtransect::{Json, JsonText};
/// let value = Json::Object([
///     ("n".to_owned(), Json::Float(1.0)),
///     ("a".to_owned(), Json::Array(vec![Json::Null, Json::Integer(-7)])),
/// ].into());
/// assert_eq!(JsonText::new(&value).unwrap().as_str(), r#"{"a":[null,-7],"n":1.0}"#);
/// ```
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
        Self::write(|to| value.write(to))
    }

    /// The text of a value that a host writes from its own, without a [`Json`] between them.
    /// `None` if what it writes is not one value that fits: see [`JsonWriter`].
    ///
    /// ```
    /// use libtransect::JsonText;
    /// let text = JsonText::write(|to| {
    ///     to.start_object();
    ///     to.key("ids");
    ///     to.start_array();
    ///     (1..=3).for_each(|id| to.integer(id));
    ///     to.end();
    ///     to.end();
    /// });
    /// assert_eq!(text.unwrap().as_str(), r#"{"ids":[1,2,3]}"#);
    /// assert!(JsonText::write(|to| to.key("no object")).is_none());
    /// ```
    #[must_use]
    pub fn write(host: impl FnOnce(&mut JsonWriter<'_>)) -> Option<Self> {
        let mut text = Vec::new();
        let mut writer = JsonWriter::new(&mut text);
        host(&mut writer);
        let fits = writer.finish();
        fits.then(|| String::from_utf8(text).ok().map(Self))
            .flatten()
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

#[cfg(test)]
#[path = "json_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
