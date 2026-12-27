//! The rows that were sent on one connection and have not been acknowledged.

use crate::{
    FailureKind,
    counts::{Phase, TableCounts, WriterState},
    queue::Row,
    sync::lock,
    wire::{Ack, FRAME_BYTES, FRAME_LIMIT, ToWriter, WireRow, encoded_size},
};
use std::{
    collections::VecDeque,
    mem::take,
    sync::{Arc, Mutex},
};
use tokio::sync::Notify;

#[derive(Debug)]
pub(super) struct InFlight {
    state: Arc<WriterState>,
    /// The tables declared on this connection, each under its place here.
    tables: Mutex<Vec<Sent>>,
    acknowledged: Notify,
    /// Told when the writer wants no more rows.
    pub(super) closing: Notify,
}

#[derive(Debug)]
struct Sent {
    table: Arc<TableCounts>,
    /// Where its rows in flight stand in the run, in the order they were sent.
    positions: VecDeque<u64>,
}

impl InFlight {
    pub(super) fn new(state: &Arc<WriterState>) -> Self {
        Self {
            state: Arc::clone(state),
            tables: Mutex::default(),
            acknowledged: Notify::new(),
            closing: Notify::new(),
        }
    }

    /// Notes that these rows are about to be sent, and returns the messages that do it.
    pub(super) fn add(&self, rows: Vec<Row>) -> Vec<ToWriter> {
        let mut tables = lock(&self.tables);
        let mut messages = Vec::new();
        let mut frame = Vec::new();
        let mut bytes: usize = 0;
        for row in rows {
            let size = encoded_size(&row);
            if size > FRAME_LIMIT {
                // Sending it would end the connection, and cost the rows beside it too.
                row.lose(&self.state);
                continue;
            }
            let same = |sent: &Sent| Arc::ptr_eq(&sent.table, &row.table);
            let place = tables.iter().position(same);
            let place = place.unwrap_or(tables.len());
            let number = u32::try_from(place).unwrap_or(u32::MAX);
            if place == tables.len() {
                messages.push(declare(number, &row.table));
                tables.push(Sent {
                    table: Arc::clone(&row.table),
                    positions: VecDeque::new(),
                });
            }
            if let Some(sent) = tables.get_mut(place) {
                sent.positions.push_back(row.position);
            }
            if bytes > 0 && bytes.saturating_add(size) > FRAME_BYTES {
                messages.push(ToWriter::Rows {
                    rows: take(&mut frame),
                });
                bytes = 0;
            }
            bytes = bytes.saturating_add(size);
            frame.push(WireRow::new(number, row));
        }
        drop(tables);
        if !frame.is_empty() {
            messages.push(ToWriter::Rows { rows: frame });
        }
        messages
    }

    /// Counts what the writer says as if it had happened here.
    pub(super) fn acknowledge(&self, ack: &Ack) {
        let run = &self.state.run;
        let mut tables = lock(&self.tables);
        let mut stored: u64 = 0;
        for news in &ack.tables {
            let place = usize::try_from(news.table).unwrap_or(usize::MAX);
            let Some(Sent { table, positions }) = tables.get_mut(place) else {
                continue;
            };
            table.store(news.stored);
            table.fail(FailureKind::StoreFailed, news.lost_store_failed);
            table.fail(FailureKind::AfterStore, news.lost_after_store);
            table.purge(news.purged);
            stored = stored.saturating_add(news.stored);
            let rows = news.stored.saturating_add(news.lost_store_failed);
            let rows =
                usize::try_from(rows).map_or(positions.len(), |rows| rows.min(positions.len()));
            positions
                .drain(..rows)
                .for_each(|position| run.settle(position));
        }
        drop(tables);
        if stored > 0 {
            run.stored_now();
        }
        run.confirm_through(ack.confirmed_position);
        self.acknowledged.notify_one();
    }

    /// Waits until no row is in flight.
    pub(super) async fn settled(&self) {
        while !self.is_empty() {
            self.acknowledged.notified().await;
        }
    }

    fn is_empty(&self) -> bool {
        let tables = lock(&self.tables);
        tables.iter().all(|sent| sent.positions.is_empty())
    }
}

/// The connection has ended. While the run is in force its rows in flight are lost, and the
/// end of a run counts what it leaves itself.
impl Drop for InFlight {
    fn drop(&mut self) {
        let run = &self.state.run;
        if run.phase() != Phase::InForce {
            return;
        }
        for sent in take(&mut *lock(&self.tables)) {
            let rows = u64::try_from(sent.positions.len()).unwrap_or(u64::MAX);
            sent.table.fail(FailureKind::StoreFailed, rows);
            sent.positions
                .iter()
                .for_each(|position| run.settle(*position));
        }
    }
}

fn declare(number: u32, table: &TableCounts) -> ToWriter {
    let definition = &table.definition;
    ToWriter::Declare {
        table: number,
        namespace: definition.namespace.clone(),
        name: definition.name.clone(),
        definition: definition.to_json_text(),
    }
}
