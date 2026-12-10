//! Decode JSON containers with the client's depth limit. Parse integer and
//! floating-point tokens separately so neither loses precision before storage.

use serde_json::{Deserializer, Error, Map, Number, Value};
use std::io;

type Result<T> = std::result::Result<T, Error>;

fn invalid(message: &'static str) -> Error {
    Error::io(io::Error::new(io::ErrorKind::InvalidData, message))
}

fn whitespace(input: &str) -> &str {
    input.trim_start_matches([' ', '\t', '\r', '\n'])
}

pub(super) fn compact(input: &str) -> Result<String> {
    let mut cursor = Cursor(whitespace(input));
    let value = cursor.value(128)?;
    if !cursor.0.is_empty() {
        return Err(invalid("trailing JSON characters"));
    }
    if value.is_null() {
        return Err(invalid("omit the column for a top-level null"));
    }
    Ok(value.to_string())
}

struct Cursor<'a>(&'a str);

impl Cursor<'_> {
    fn take(&mut self, c: char) -> bool {
        let Some(tail) = self.0.strip_prefix(c) else {
            return false;
        };
        self.0 = whitespace(tail);
        true
    }

    fn need(&mut self, c: char) -> Result<()> {
        if self.take(c) {
            Ok(())
        } else {
            Err(invalid("missing JSON separator"))
        }
    }

    fn value(&mut self, remaining: u8) -> Result<Value> {
        match self.0.as_bytes().first() {
            Some(b'[') => self.array(next_depth(remaining)?),
            Some(b'{') => self.object(next_depth(remaining)?),
            Some(b'-' | b'0'..=b'9') => self.number().map(Value::Number),
            _ => self.scalar(),
        }
    }

    fn scalar(&mut self) -> Result<Value> {
        let mut stream = Deserializer::from_str(self.0).into_iter::<Value>();
        let value = stream
            .next()
            .ok_or_else(|| invalid("missing JSON value"))??;
        self.0 = whitespace(self.0.get(stream.byte_offset()..).unwrap_or_default());
        Ok(value)
    }

    fn number(&mut self) -> Result<Number> {
        let tail = number_tail(self.0)?;
        let end = self.0.len() - tail.len();
        let token = self.0.get(..end).unwrap_or_default();
        self.0 = whitespace(tail);
        if token.contains(['e', 'E', '.']) {
            return token
                .parse::<f64>()
                .ok()
                .and_then(Number::from_f64)
                .ok_or_else(|| invalid("JSON float is outside the finite double range"));
        }
        token
            .parse::<i64>()
            .map(Number::from)
            .map_err(|_| invalid("JSON integer is outside the signed 64-bit range"))
    }

    fn members(
        &mut self,
        end: char,
        mut member: impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<()> {
        if self.take(end) {
            return Ok(());
        }
        loop {
            member(self)?;
            if self.take(end) {
                return Ok(());
            }
            self.need(',')?;
        }
    }

    fn array(&mut self, remaining: u8) -> Result<Value> {
        self.need('[')?;
        let mut items = Vec::new();
        self.members(']', |cursor| {
            items.push(cursor.value(remaining)?);
            Ok(())
        })?;
        Ok(Value::Array(items))
    }

    fn object(&mut self, remaining: u8) -> Result<Value> {
        self.need('{')?;
        let mut fields = Map::new();
        self.members('}', |cursor| {
            let Value::String(key) = cursor.scalar()? else {
                return Err(invalid("expected JSON object key"));
            };
            cursor.need(':')?;
            fields.insert(key, cursor.value(remaining)?);
            Ok(())
        })?;
        Ok(Value::Object(fields))
    }
}

fn next_depth(remaining: u8) -> Result<u8> {
    remaining
        .checked_sub(1)
        .ok_or_else(|| invalid("JSON nesting exceeds 128 containers"))
}

// Recognize the JSON number grammar before handing the exact token to the
// integer or float parser. A leading zero ends the integer part.
fn number_tail(input: &str) -> Result<&str> {
    let unsigned = input.strip_prefix('-').unwrap_or(input);
    let mut rest = match unsigned.strip_prefix('0') {
        Some(tail) => tail,
        None => after_digits(unsigned)?,
    };
    if let Some(fraction) = rest.strip_prefix('.') {
        rest = after_digits(fraction)?;
    }
    if let Some(exponent) = rest.strip_prefix(['e', 'E']) {
        rest = after_digits(exponent.strip_prefix(['+', '-']).unwrap_or(exponent))?;
    }
    Ok(rest)
}

fn after_digits(text: &str) -> Result<&str> {
    let tail = text.trim_start_matches(|c: char| c.is_ascii_digit());
    if tail.len() < text.len() {
        Ok(tail)
    } else {
        Err(invalid("missing JSON number digits"))
    }
}
