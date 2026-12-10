//! HTTP response framing and file identity checks.

use super::Answer;
use std::io::{self, BufRead, BufReader, Read};

const MAX_BODY: usize = 64 * 1024;
const MAX_HEADERS: usize = 64 * 1024;

// Check a full close-delimited body for its terminator without consuming
// another byte. The socket implements this with MSG_PEEK through TcpStream.
pub(super) trait ResponseStream: Read {
    fn at_eof(&mut self) -> io::Result<bool>;
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid receiver response")
}

// Bound metadata too, including all provisional responses and trailers.
fn line(reader: &mut impl BufRead, remaining: &mut usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let used = reader
        .take(*remaining as u64)
        .read_until(b'\n', &mut bytes)?;
    *remaining -= used;
    if !bytes.ends_with(b"\r\n") {
        return Err(invalid());
    }
    bytes.truncate(used.saturating_sub(2));
    Ok(bytes)
}

fn status(line: &[u8]) -> io::Result<u16> {
    let mut parts = line.splitn(3, |&b| b == b' ');
    if !matches!(parts.next(), Some(b"HTTP/1.0" | b"HTTP/1.1")) {
        return Err(invalid());
    }
    let digits = parts
        .next()
        .filter(|s| s.len() == 3 && s.iter().all(u8::is_ascii_digit))
        .ok_or_else(invalid)?;
    std::str::from_utf8(digits)
        .map_err(|_| invalid())?
        .parse()
        .map_err(|_| invalid())
}

#[derive(Default)]
enum Framing {
    #[default]
    UntilEof,
    Fixed(usize),
    Chunked,
}

impl Framing {
    fn add_header(&mut self, field: &[u8]) -> io::Result<()> {
        let mut parts = field.splitn(2, |&b| b == b':');
        let name = parts.next().ok_or_else(invalid)?;
        let value = parts.next().ok_or_else(invalid)?;
        if name.is_empty()
            || !name
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(b))
        {
            return Err(invalid());
        }
        let value = value.trim_ascii();
        if name.eq_ignore_ascii_case(b"content-length") {
            let length = bounded_number(value, 10)?;
            if !matches!(self, Self::UntilEof) {
                return Err(invalid());
            }
            *self = Self::Fixed(length);
        } else if name.eq_ignore_ascii_case(b"transfer-encoding") {
            if !matches!(self, Self::UntilEof) || !value.eq_ignore_ascii_case(b"chunked") {
                return Err(invalid());
            }
            *self = Self::Chunked;
        }
        Ok(())
    }

    fn read(reader: &mut impl BufRead, budget: &mut usize) -> io::Result<Self> {
        let mut framing = Self::UntilEof;
        loop {
            let field = line(reader, budget)?;
            if field.is_empty() {
                return Ok(framing);
            }
            framing.add_header(&field)?;
        }
    }

    fn body(
        &self,
        reader: &mut BufReader<&mut impl ResponseStream>,
        budget: &mut usize,
    ) -> io::Result<Vec<u8>> {
        let mut body = Vec::new();
        match *self {
            Self::Chunked => read_chunks(reader, &mut body, budget)?,
            Self::Fixed(n) => append_exact(reader, &mut body, n)?,
            Self::UntilEof => {
                body.extend_from_slice(reader.buffer());
                reader.consume(body.len());
                let remaining = MAX_BODY.checked_sub(body.len()).ok_or_else(invalid)?;
                let raw = reader.get_mut();
                raw.take(remaining as u64).read_to_end(&mut body)?;
                if body.len() == MAX_BODY && !raw.at_eof()? {
                    return Err(invalid());
                }
            }
        }
        Ok(body)
    }
}

fn bounded_number(value: &[u8], radix: u32) -> io::Result<usize> {
    let digits = std::str::from_utf8(value).map_err(|_| invalid())?;
    if digits.starts_with('+') {
        return Err(invalid());
    }
    usize::from_str_radix(digits, radix)
        .ok()
        .filter(|&n| n <= MAX_BODY)
        .ok_or_else(invalid)
}

fn append_exact(reader: &mut impl Read, body: &mut Vec<u8>, size: usize) -> io::Result<()> {
    let start = body.len();
    let end = start
        .checked_add(size)
        .filter(|&n| n <= MAX_BODY)
        .ok_or_else(invalid)?;
    body.resize(end, 0);
    reader.read_exact(body.get_mut(start..).ok_or_else(invalid)?)
}

fn read_chunks(
    reader: &mut impl BufRead,
    body: &mut Vec<u8>,
    budget: &mut usize,
) -> io::Result<()> {
    loop {
        let size_line = line(reader, budget)?;
        let mut pieces = size_line.splitn(2, |&b| b == b';');
        let mut digits = pieces.next().ok_or_else(invalid)?;
        if pieces.next().is_some() {
            let end = digits
                .iter()
                .rposition(|b| !matches!(b, b' ' | b'\t'))
                .map_or(0, |i| i + 1);
            digits = digits.get(..end).ok_or_else(invalid)?;
        }
        let size = bounded_number(digits, 16)?;
        if size == 0 {
            Framing::read(reader, budget)?;
            return Ok(());
        }
        append_exact(reader, body, size)?;
        *budget = budget.checked_sub(2).ok_or_else(invalid)?;
        let mut separator = [0; 2];
        reader.read_exact(&mut separator)?;
        if separator != *b"\r\n" {
            return Err(invalid());
        }
    }
}

pub(super) fn read_answer(
    stream: &mut impl ResponseStream,
    run_id: &str,
    file: u64,
) -> io::Result<Answer> {
    let mut reader = BufReader::new(stream);
    let mut budget = MAX_HEADERS;
    loop {
        let code = status(&line(&mut reader, &mut budget)?)?;
        let framing = Framing::read(&mut reader, &mut budget)?;
        match code {
            100 | 102..=199 => {}
            200 | 422 => {
                return classify(code, &framing.body(&mut reader, &mut budget)?, run_id, file);
            }
            _ => return Err(io::Error::other(format!("receiver returned HTTP {code}"))),
        }
    }
}

fn classify(status: u16, body: &[u8], run_id: &str, file: u64) -> io::Result<Answer> {
    let value: serde_json::Value = serde_json::from_slice(body)?;
    if value.get("run_id").and_then(serde_json::Value::as_str) != Some(run_id)
        || value.get("file").and_then(serde_json::Value::as_u64) != Some(file)
    {
        return Err(invalid());
    }
    match status {
        200 if value.get("confirmed").and_then(serde_json::Value::as_bool) == Some(true) => {
            Ok(Answer::Confirmed)
        }
        422 if value.get("refused").and_then(serde_json::Value::as_bool) == Some(true) => {
            let reason = value
                .get("reason")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(invalid)?;
            Ok(Answer::Refused(reason.to_owned()))
        }
        _ => Err(invalid()),
    }
}
