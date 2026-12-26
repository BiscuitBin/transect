//! TEMPORARY PROBE: a later milestone deletes this file.
//!
//! It keeps the dependencies in use whose real code is not written yet: the frames between
//! a sender and the writer. It shows how to use them inside the repository's gates. Nothing
//! outside its own tests calls it.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::io;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use uuid::Uuid;

/// The largest frame either side reads.
const FRAME_LIMIT: u32 = 16 * 1024 * 1024;

/// One row, as a frame carries it.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct Row {
    pub(crate) run_id: Uuid,
    pub(crate) position: i64,
    pub(crate) observed_micros: i64,
    pub(crate) label: Option<String>,
    pub(crate) payload: Vec<u8>,
    pub(crate) score: f64,
    pub(crate) done: bool,
}

// ------------------------------------------------------------- the frames ---

/// Who a sender is, the first thing it says.
#[derive(Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct Producer {
    pub(crate) run_id: Uuid,
    pub(crate) host: String,
    pub(crate) pid: u32,
}

/// What a sender says.
#[derive(Debug, Deserialize, PartialEq, Serialize)]
pub(crate) enum Message {
    Hello { protocol: u32, producer: Producer },
    Rows(Vec<Row>),
}

/// Writes one frame: its length, then its `postcard` encoding.
pub(crate) async fn write_frame<W, T>(to: &mut W, message: &T) -> io::Result<()>
where
    W: AsyncWrite + Unpin,
    T: Serialize,
{
    let body = postcard::to_allocvec(message).map_err(io::Error::other)?;
    let length = u32::try_from(body.len())
        .ok()
        .filter(|length| *length <= FRAME_LIMIT)
        .ok_or_else(|| invalid("the frame is too long to send"))?;
    to.write_u32_le(length).await?;
    to.write_all(&body).await?;
    to.flush().await
}

/// Reads one frame. Not cancellation safe: it belongs in a task of its own, never in
/// a `select!` branch.
pub(crate) async fn read_frame<R, T>(from: &mut R) -> io::Result<T>
where
    R: AsyncRead + Unpin,
    T: DeserializeOwned,
{
    let length = from.read_u32_le().await?;
    if length > FRAME_LIMIT {
        return Err(invalid("the frame is over the limit"));
    }
    // `take` grows the buffer as bytes arrive: a length alone never allocates.
    let mut body = Vec::new();
    let read = from.take(u64::from(length)).read_to_end(&mut body).await?;
    if u32::try_from(read).ok() != Some(length) {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    postcard::from_bytes(&body).map_err(|_| invalid("the frame does not decode"))
}

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

#[cfg(test)]
#[path = "probe_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
