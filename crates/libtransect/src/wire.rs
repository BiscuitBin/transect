//! What a sender and the writer say to each other over the root's socket. Each message is
//! a frame: its length in four bytes, then its `postcard` encoding.

use crate::{
    Attribution, TableDefinition, Value,
    counts::TableCounts,
    producer::ProducerInfo,
    queue::Row,
    row::{fits_column, size_of},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    io::{self, ErrorKind::InvalidData},
    sync::Arc,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// The version of everything in this file. A writer refuses a sender with another one, so
/// `Hello` keeps its place and its first field in every version.
pub(crate) const PROTOCOL: u32 = 1;

/// The largest frame either side reads or writes.
pub(crate) const FRAME_LIMIT: usize = 16 * 1024 * 1024;

/// The bytes in one frame that a sender writes, at most, unless a single row has more.
pub(crate) const FRAME_BYTES: usize = 8 * 1024 * 1024;

/// What a sender says.
#[derive(Debug, Deserialize, PartialEq, Serialize)]
pub(crate) enum ToWriter {
    /// Who it is, first and once.
    Hello {
        protocol: u32,
        producer: ProducerInfo,
    },
    /// A table, before its first row. The number is the sender's own for this connection.
    Declare {
        table: u32,
        namespace: String,
        name: String,
        /// The JSON text that a database file holds too.
        definition: String,
    },
    Rows {
        rows: Vec<WireRow>,
    },
    /// Its run is ending, so what it sent is to be stored now.
    Flush,
}

/// What the writer says.
#[derive(Debug, Deserialize, PartialEq, Serialize)]
pub(crate) enum ToSender {
    /// The answer to `Hello`.
    Welcome,
    /// The other answer, after which the writer ends the connection.
    Refuse { reason: String },
    /// What became of rows of this connection.
    Ack(Ack),
    /// The writer's run is ending. The sender is to send no more and to close its side: the
    /// writer stores all that it sent before that, says so, and then ends the connection.
    Closing,
}

#[derive(Debug, Default, Deserialize, PartialEq, Serialize)]
pub(crate) struct Ack {
    /// The highest position of the sender's run that a receiver has confirmed.
    pub(crate) confirmed_position: u64,
    /// The tables with news.
    pub(crate) tables: Vec<TableDelta>,
}

/// How far the counts of one table have moved since the last `Ack`. The rows of one table
/// are stored or lost in the order they were sent.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub(crate) struct TableDelta {
    pub(crate) table: u32,
    pub(crate) stored: u64,
    pub(crate) lost_store_failed: u64,
    pub(crate) lost_after_store: u64,
    pub(crate) purged: u64,
}

impl TableDelta {
    /// The rows lost in either way.
    pub(crate) const fn lost(&self) -> u64 {
        self.lost_store_failed.saturating_add(self.lost_after_store)
    }
}

/// One row, whose table is the one declared under this number.
#[derive(Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct WireRow {
    pub(crate) table: u32,
    pub(crate) position: u64,
    pub(crate) observed_micros: i64,
    pub(crate) attribution: Attribution,
    pub(crate) tenant: Vec<Option<String>>,
    pub(crate) values: Vec<Option<Value>>,
}

impl WireRow {
    pub(crate) fn new(table: u32, row: Row) -> Self {
        Self {
            table,
            position: row.position,
            observed_micros: row.observed_micros,
            attribution: row.attribution,
            tenant: row.tenant,
            values: row.values,
        }
    }

    /// The row as the queue holds it. It comes from another process, so nothing about it
    /// is taken on trust.
    ///
    /// # Errors
    ///
    /// The row does not fit its table, or is larger than a row may be.
    pub(crate) fn into_row(self, table: &Arc<TableCounts>, max_size: usize) -> io::Result<Row> {
        let size = self.check(&table.definition, max_size)?;
        Ok(Row {
            table: Arc::clone(table),
            position: self.position,
            observed_micros: self.observed_micros,
            attribution: self.attribution,
            tenant: self.tenant,
            values: self.values,
            size,
        })
    }

    /// Its size, if nothing is wrong with it.
    pub(crate) fn check(&self, table: &TableDefinition, max_size: usize) -> io::Result<usize> {
        let size = size_of(&self.values, &self.tenant);
        if size > max_size {
            return Err(broken("a row is too large"));
        }
        if !self.fits(table) {
            return Err(broken("a row does not fit its table"));
        }
        Ok(size)
    }

    fn fits(&self, table: &TableDefinition) -> bool {
        let columns = &table.columns;
        let mut values = columns.iter().zip(&self.values);
        // The store keeps a position as a signed integer.
        (1..=i64::MAX.unsigned_abs()).contains(&self.position)
            && Value::Timestamp(self.observed_micros).fits(crate::ColumnType::Timestamp)
            && self.has_tenant_of(table)
            && self.values.len() == columns.len()
            && values.all(|(column, value)| fits_column(column, value.as_ref()))
    }

    fn has_tenant_of(&self, table: &TableDefinition) -> bool {
        let mut levels = self.tenant.iter().map(Option::as_deref);
        let marked = match self.attribution {
            Attribution::Attributed => {
                levels.all(|level| level.is_some_and(|text| !text.is_empty()))
            }
            Attribution::Unattributed => levels.all(|level| level.is_none()),
            Attribution::Untenanted => true,
        };
        let tenant_free = self.attribution == Attribution::Untenanted;
        marked
            && tenant_free == table.tenant_levels.is_none()
            && self.tenant.len() == table.levels().len()
    }
}

/// The bytes of a row in a frame at most: beside its values, whose bytes it counts already,
/// a few for the length and the type of each, and for the row itself.
pub(crate) const fn encoded_size(row: &Row) -> usize {
    let parts = row.values.len().saturating_add(row.tenant.len());
    let beside = parts.saturating_mul(8).saturating_add(48);
    row.size.saturating_add(beside)
}

/// An error for a message that breaks the protocol. Any other kind of error means that the
/// connection failed by itself.
pub(crate) fn broken(reason: impl Into<String>) -> io::Error {
    io::Error::new(InvalidData, reason.into())
}

pub(crate) async fn write_frame<T: Serialize>(
    to: &mut (impl AsyncWrite + Unpin),
    message: &T,
) -> io::Result<()> {
    let body = postcard::to_allocvec(message).map_err(io::Error::other)?;
    let length = Some(body.len()).filter(|length| *length <= FRAME_LIMIT);
    let length = length.and_then(|length| u32::try_from(length).ok());
    let length = length.ok_or_else(|| broken("a frame is too long to send"))?;
    to.write_u32_le(length).await?;
    to.write_all(&body).await
}

/// Reads one frame, or nothing if the other side closed the connection between two. Not
/// cancellation safe: it belongs in a task or a branch that is never polled again once it
/// is given up.
///
/// # Errors
///
/// `InvalidData` for a frame that is too long or does not decode.
pub(crate) async fn read_frame<T: DeserializeOwned>(
    from: &mut (impl AsyncRead + Unpin),
) -> io::Result<Option<T>> {
    let mut length = [0; 4];
    let read = from.read(&mut length).await?;
    if read == 0 {
        return Ok(None);
    }
    let rest = length.get_mut(read..).unwrap_or_default();
    from.read_exact(rest).await?;
    let length = u32::from_le_bytes(length);
    if usize::try_from(length).map_or(true, |length| length > FRAME_LIMIT) {
        return Err(broken("a frame is over the limit"));
    }
    // `take` lets the buffer grow as bytes arrive: a length alone never allocates.
    let mut body = Vec::new();
    let read = from.take(length.into()).read_to_end(&mut body).await?;
    if u32::try_from(read) != Ok(length) {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    let message = postcard::from_bytes(&body).map_err(|_| broken("a frame does not decode"))?;
    Ok(Some(message))
}

#[cfg(test)]
#[path = "wire_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
