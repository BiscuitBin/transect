//! The rows that share one transaction, and what every row of a table must agree on.

use crate::{
    TableDefinition,
    counts::{TableCounts, WriterState},
    queue::{QueueReceiver, Row},
};
use std::{collections::BTreeMap, sync::Arc, time::Duration};
use tokio::time::Instant;

/// The rows one batch holds at most.
const ROWS: usize = 4096;
/// The bytes of values with which a batch is full.
const BYTES: usize = 8 * 1024 * 1024;
/// How long a batch waits for rows of other threads and processes to share its commit,
/// which is what costs the most.
const WAIT: Duration = Duration::from_millis(100);

/// Rows on their way from the queue to the store, in the order they were taken.
#[derive(Debug, Default)]
pub(crate) struct Batch {
    pub(crate) rows: Vec<Row>,
    bytes: usize,
    /// When its first row has waited long enough.
    pub(crate) due: Option<Instant>,
}

impl Batch {
    /// Adds what is on the queue already until it is full, once its last rows were taken
    /// from there. Only its last row can pass its bytes.
    pub(crate) fn fill(&mut self, taken: usize, queue: &mut QueueReceiver) {
        let now = Instant::now();
        self.added(taken, now);
        let before = self.rows.len();
        let left = BYTES.saturating_sub(self.bytes);
        queue.fill(&mut self.rows, ROWS, left);
        self.added(self.rows.len().saturating_sub(before), now);
    }

    /// Notes that its last rows were added just now.
    fn added(&mut self, taken: usize, now: Instant) {
        let sizes = self.rows.iter().rev().take(taken).map(|row| row.size);
        self.bytes = sizes.fold(self.bytes, usize::saturating_add);
        self.due = self.due.or(Some(now + WAIT));
    }

    /// Whether to store it now. Once it is not to wait for another row, whatever it holds is
    /// due.
    pub(crate) fn is_due(&self, now: Instant, last: bool) -> bool {
        let full = self.rows.len() >= ROWS || self.bytes >= BYTES;
        full || (last && !self.rows.is_empty()) || self.due.is_some_and(|due| due <= now)
    }
}

/// The definition of each table, by namespace and name: the first that this writer met.
#[derive(Debug, Default)]
pub(crate) struct Definitions(BTreeMap<(String, String), Arc<TableDefinition>>);

impl Definitions {
    /// Leaves out, and counts as lost, each row of a table whose definition is not the
    /// first with its name: a file has one for each table.
    pub(crate) fn admit(&mut self, mut rows: Vec<Row>, state: &WriterState) -> Vec<Row> {
        // Most rows are of the same table as the one before.
        let mut last: Option<(Arc<TableCounts>, bool)> = None;
        rows.retain(|row| {
            let agrees = match &last {
                Some((table, agrees)) if Arc::ptr_eq(table, &row.table) => *agrees,
                _ => {
                    let agrees = self.agrees(&row.table.definition);
                    last = Some((Arc::clone(&row.table), agrees));
                    agrees
                }
            };
            if !agrees {
                row.lose(state);
            }
            agrees
        });
        rows
    }

    fn agrees(&mut self, given: &Arc<TableDefinition>) -> bool {
        let name = (given.namespace.clone(), given.name.clone());
        let first = self.0.entry(name).or_insert_with(|| Arc::clone(given));
        Arc::ptr_eq(first, given) || first == given
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;
    use crate::{
        Column, ColumnType, FailureKind, HostLog, LogPhase,
        counts::RunCounts,
        queue::queue,
        support::{OTHER, RUN, producer, row, table_of},
    };

    fn events(column: ColumnType) -> TableDefinition {
        TableDefinition::time_series("ops", "events", vec![Column::new("n", column, false)])
    }

    /// A batch to which rows of these sizes were added one by one at an instant.
    fn batch(sizes: impl IntoIterator<Item = usize>, at: Instant) -> Batch {
        let table = table_of(RUN, &events(ColumnType::Integer));
        let mut batch = Batch::default();
        for size in sizes {
            let mut row = row(&table, 1, &[], vec![None]);
            row.size = size;
            batch.rows.push(row);
            batch.added(1, at);
        }
        batch
    }

    #[test]
    fn a_batch_is_due_when_its_first_row_has_waited() {
        let start = Instant::now();
        let mut waiting = batch([1], start);
        waiting.rows.extend(batch([1], start).rows);
        waiting.added(1, start + WAIT / 2);
        assert_eq!(waiting.due, Some(start + WAIT));
        assert!(!waiting.is_due(start + WAIT / 2, false));
        assert!(waiting.is_due(start + WAIT, false));
        // At the end nothing is waited for.
        assert!(waiting.is_due(start, true));
        assert!(!Batch::default().is_due(start + WAIT, true));
    }

    #[test]
    fn a_batch_is_due_when_it_is_full_of_rows_or_of_bytes() {
        let now = Instant::now();
        let mut rows = batch(std::iter::repeat_n(0, ROWS - 1), now);
        assert!(!rows.is_due(now, false));
        rows.rows.extend(batch([0], now).rows);
        assert!(rows.is_due(now, false));
        assert!(!batch([BYTES - 1], now).is_due(now, false));
        assert!(batch([BYTES - 1, 1], now).is_due(now, false));
    }

    /// What a batch takes from a queue that holds this many rows of one size.
    async fn filled(size: usize, rows: usize) -> Batch {
        let (sender, mut receiver) = queue(rows, 3 * BYTES);
        for row in batch(std::iter::repeat_n(size, rows), Instant::now()).rows {
            sender.send(row).await;
        }
        let mut batch = Batch::default();
        let taken = receiver.take(&mut batch.rows, 1).await;
        batch.fill(taken, &mut receiver);
        batch
    }

    #[tokio::test]
    async fn a_batch_takes_what_is_there_until_it_is_full() {
        const MIB: usize = 1024 * 1024;
        for (size, rows, expected) in [
            (MIB, 20, 8),
            // Only its last row passes the bytes.
            (MIB - 1, 20, 9),
            (0, ROWS + 1, ROWS),
        ] {
            let batch = filled(size, rows).await;
            assert_eq!((batch.rows.len(), batch.bytes), (expected, expected * size));
            assert!(batch.is_due(Instant::now(), false));
        }
        assert_eq!(filled(MIB, 3).await.rows.len(), 3);
    }

    #[test]
    fn the_first_definition_of_a_table_is_the_only_one() {
        let log = HostLog::new();
        let other = Arc::new(RunCounts::new(producer(OTHER), Some(log.clone())));
        let different = events(ColumnType::Text).checked().unwrap();
        let different = Arc::new(TableCounts::new(Arc::new(different), other));
        let first = table_of(RUN, &events(ColumnType::Integer));
        let same = table_of(OTHER, &events(ColumnType::Integer));
        let mut definitions = Definitions::default();
        // Also in a later batch.
        let rows = |tables: [&Arc<TableCounts>; 3]| {
            let mut position = 0;
            let rows = tables.map(|table| {
                position += 1;
                row(table, position, &[], vec![None])
            });
            Vec::from(rows)
        };
        let state = WriterState::new(Arc::clone(&first.run));
        let admitted = definitions.admit(rows([&first, &different, &same]), &state);
        let runs: Vec<_> = admitted
            .iter()
            .map(|row| row.table.run.producer.run_id)
            .collect();
        assert_eq!(runs, [RUN, OTHER]);
        let admitted = definitions.admit(rows([&different, &different, &different]), &state);
        assert!(admitted.is_empty());
        assert_eq!(state.files().swept_rows_lost, 0);

        let lost = |table: &TableCounts| table.snapshot().failed(FailureKind::StoreFailed);
        assert_eq!(
            [&first, &same, &different].map(|table| lost(table)),
            [0, 0, 4]
        );
        assert_eq!(different.run.positions().stored, 3);
        let onset = different.failure_record(FailureKind::StoreFailed, LogPhase::Onset, 1);
        assert_eq!(log.take(), [onset]);

        // Nobody hears of an ended run's counts any more, so the writer has these.
        different.run.end();
        let admitted = definitions.admit(rows([&different, &first, &different]), &state);
        assert_eq!((admitted.len(), lost(&different)), (1, 4));
        assert_eq!(state.files().swept_rows_lost, 2);
    }
}
