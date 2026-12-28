//! What the fuzz targets call: the two places where the client reads what another process
//! wrote. It is there for `fuzz/` alone and is no part of the API: it can change or go in
//! any version.

use crate::{
    TableDefinition,
    wire::{ToWriter, read_frame},
};
use std::{
    pin::pin,
    task::{Context, Poll, Waker},
};

/// Decodes bytes and checks each row as the writer does, up to the first thing that is wrong.
/// The tables are declared already, each under its place here. Returns how many rows it checked:
/// the writer itself takes none of a frame with a wrong one. What it does with the other
/// messages is not part of this.
///
/// ```
/// // The length of this frame is over the limit.
/// assert_eq!(libtransect::fuzzing::rows_taken(&[0xff; 4], &[], 1), 0);
/// ```
#[must_use]
pub fn rows_taken(bytes: &[u8], tables: &[TableDefinition], max_row_size: usize) -> usize {
    let taking = pin!(take_rows(bytes, tables, max_row_size));
    match taking.poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(taken) => taken,
        // Bytes in memory are never waited for.
        Poll::Pending => 0,
    }
}

async fn take_rows(mut bytes: &[u8], tables: &[TableDefinition], max_row_size: usize) -> usize {
    let mut taken: usize = 0;
    while let Ok(Some(message)) = read_frame(&mut bytes).await {
        let ToWriter::Rows { rows } = message else {
            continue;
        };
        for row in rows {
            let place = usize::try_from(row.table).unwrap_or(usize::MAX);
            let table = tables.get(place);
            if table.is_none_or(|table| row.check(table, max_row_size).is_err()) {
                return taken;
            }
            taken = taken.saturating_add(1);
        }
    }
    taken
}

/// Reads the text of a definition as the writer does, and returns what it is written as
/// again, if it is one.
///
/// ```
/// assert_eq!(libtransect::fuzzing::definition_text("{}"), None);
/// ```
#[must_use]
pub fn definition_text(text: &str) -> Option<String> {
    let read = TableDefinition::from_json_text("ops".to_owned(), "events".to_owned(), text);
    // A second check must find nothing to put in another order.
    let again = read.and_then(TableDefinition::checked);
    again.ok().map(|definition| definition.to_json_text())
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;
    use crate::{Attribution, Column, ColumnType, Value, wire::WireRow};

    fn table() -> TableDefinition {
        let columns = vec![Column::new("n", ColumnType::Integer, true)];
        TableDefinition::time_series("ops", "events", columns)
    }

    fn row(table: u32, value: Value) -> WireRow {
        WireRow {
            table,
            position: 1,
            observed_micros: 0,
            attribution: Attribution::Untenanted,
            tenant: vec![],
            values: vec![Some(value)],
        }
    }

    fn frame(message: &ToWriter) -> Vec<u8> {
        let body = postcard::to_allocvec(message).unwrap();
        let length = u32::try_from(body.len()).unwrap();
        [&length.to_le_bytes()[..], &body].concat()
    }

    #[test]
    fn rows_are_taken_up_to_the_first_that_is_wrong() {
        let good = || row(0, Value::Integer(1));
        let frames = [
            frame(&ToWriter::Rows {
                rows: vec![good(), good()],
            }),
            frame(&ToWriter::Flush),
            frame(&ToWriter::Rows {
                rows: vec![good(), row(0, Value::Boolean(true)), good()],
            }),
        ];
        let bytes = frames.concat();
        let tables = [table()];
        assert_eq!(rows_taken(&bytes, &tables, 8), 3);
        assert_eq!(rows_taken(&bytes, &tables, 7), 0);
        assert_eq!(rows_taken(&bytes[..frames[0].len() + 2], &tables, 8), 2);
        let undeclared = frame(&ToWriter::Rows {
            rows: vec![row(1, Value::Integer(1))],
        });
        assert_eq!(rows_taken(&undeclared, &tables, 8), 0);
    }

    #[test]
    fn a_text_that_is_a_definition_is_written_as_it_was() {
        let text = table().to_json_text();
        assert_eq!(definition_text(&text), Some(text));
        assert_eq!(definition_text("{}"), None);
    }
}
