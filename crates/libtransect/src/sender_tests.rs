//! A sender against a writer that the test plays itself.

use super::*;
use crate::{
    Client, Column, ColumnType, Config, Confluence, FailureKind, Producer, Production, Run,
    RunDiagnostics, Table, TableDefinition, TableDiagnostics, Value, WriteOutcome, WriteValues,
    WriterStatus,
    support::Scratch,
    wire::{Ack, TableDelta},
};
use std::{net::Shutdown, path::PathBuf, time::Duration};
use tokio::{net::UnixListener, time::timeout};

const MIB: usize = 1024 * 1024;

/// A run that has not connected yet, and its two tables.
struct Setup {
    scratch: Scratch,
    confluence: Confluence,
    client: Client,
    tables: [Table; 2],
    run: Run,
}

fn setup() -> (Setup, Work) {
    let scratch = Scratch::new();
    let endpoint = "http://127.0.0.1:9";
    let settings = Production::new(scratch.path(), endpoint, Producer::new("tests"));
    let confluence = Confluence::new(Config {
        max_row_size: 20 * MIB,
        shutdown_timeout: Duration::from_secs(60),
        ..Config::default()
    })
    .unwrap();
    let tables = ["first", "second"].map(|name| {
        let columns = vec![Column::new("data", ColumnType::Bytes, true)];
        let definition = TableDefinition::time_series("ops", name, columns);
        confluence.declare(definition).unwrap()
    });
    let mut given = None;
    let start = |work| {
        given = Some(work);
        Ok(())
    };
    let run = confluence.establish_with(&settings, start).unwrap();
    let setup = Setup {
        scratch,
        client: confluence.get_client(None),
        confluence,
        tables,
        run,
    };
    (setup, given.unwrap())
}

impl Setup {
    fn latest(&self) -> RunDiagnostics {
        self.confluence.diagnostics().run.unwrap()
    }

    fn counts(&self) -> [TableDiagnostics; 2] {
        let tables = self.latest().tables;
        ["first", "second"].map(|name| tables[&("ops".to_owned(), name.to_owned())].clone())
    }

    fn lost(&self) -> [u64; 2] {
        self.counts()
            .map(|table| table.failed(FailureKind::StoreFailed))
    }
}

fn socket_of(setup: &Setup) -> PathBuf {
    setup.scratch.file("writer.sock")
}

fn listen(setup: &Setup) -> UnixListener {
    UnixListener::bind(socket_of(setup)).unwrap()
}

/// Writes a row of this many bytes to each of the tables named by their numbers.
fn write(setup: &Setup, tables: &[usize], size: usize) {
    for number in tables {
        let data = Value::Bytes(vec![0; size]);
        let row = WriteValues::Row([("data".to_owned(), data)].into());
        let outcome = setup.client.write(&setup.tables[*number], row, None);
        assert_eq!(outcome, WriteOutcome::Accepted);
    }
}

/// Does what a run does with one connection.
async fn send_on(socket: &Path, work: &mut Work) {
    let writer = connect(socket, work).await;
    send_rows(writer.unwrap(), work).await;
}

/// The writer's end of a connection.
struct Writer(UnixStream);

impl Writer {
    async fn accept(listener: &UnixListener) -> Self {
        let mut writer = Self(listener.accept().await.unwrap().0);
        let hello = writer.hear().await;
        assert!(matches!(hello, Some(ToWriter::Hello { protocol: 1, .. })));
        writer.say(&ToSender::Welcome).await;
        writer
    }

    async fn hear(&mut self) -> Option<ToWriter> {
        read_frame(&mut self.0).await.unwrap()
    }

    async fn say(&mut self, message: &ToSender) {
        write_frame(&mut self.0, message).await.unwrap();
    }

    async fn acknowledge(&mut self, confirmed_position: u64, tables: Vec<TableDelta>) {
        self.say(&ToSender::Ack(Ack {
            confirmed_position,
            tables,
        }))
        .await;
    }

    /// The tables and the positions of the rows in the next frame.
    async fn rows(&mut self) -> Vec<(u32, u64)> {
        match self.hear().await {
            Some(ToWriter::Rows { rows }) => {
                rows.iter().map(|row| (row.table, row.position)).collect()
            }
            other => panic!("{other:?}"),
        }
    }

    async fn declared(&mut self, number: u32, name: &str) {
        match self.hear().await {
            Some(ToWriter::Declare {
                table, name: given, ..
            }) => {
                assert_eq!((table, given.as_str()), (number, name));
            }
            other => panic!("{other:?}"),
        }
    }
}

const fn stored(table: u32, stored: u64) -> TableDelta {
    TableDelta {
        table,
        stored,
        lost_store_failed: 0,
        lost_after_store: 0,
        purged: 0,
    }
}

/// Runs both sides of a connection, and fails if they do not come to an end.
async fn together<R, W>(run: impl Future<Output = R>, writer: impl Future<Output = W>) -> (R, W) {
    let both = async { tokio::join!(run, writer) };
    timeout(Duration::from_secs(30), both).await.unwrap()
}

async fn until(holds: impl Fn() -> bool) {
    while !holds() {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

#[tokio::test]
async fn a_run_declares_each_table_once_and_counts_what_it_is_told() {
    let (setup, mut work) = setup();
    let listener = listen(&setup);
    // The second table is the first that has a row.
    write(&setup, &[1, 0, 1, 0], 1);
    let writer = async {
        let mut writer = Writer::accept(&listener).await;
        writer.declared(0, "second").await;
        writer.declared(1, "first").await;
        assert_eq!(writer.rows().await, [(0, 1), (1, 2), (0, 3), (1, 4)]);
        let latest = setup.latest();
        assert_eq!((latest.stored_position, latest.last_position), (0, 4));

        // The rows of one table can be settled before older ones of another.
        writer.acknowledge(0, vec![stored(1, 2)]).await;
        until(|| setup.counts()[0].stored == 2).await;
        assert_eq!(setup.latest().stored_position, 0);
        let refused = TableDelta {
            lost_store_failed: 1,
            ..stored(0, 1)
        };
        writer.acknowledge(0, vec![refused]).await;
        until(|| setup.latest().stored_position == 4).await;
        assert_eq!(setup.lost(), [0, 1]);
        assert!(setup.latest().last_store_at.is_some());

        let later = TableDelta {
            lost_after_store: 1,
            purged: 1,
            ..stored(1, 0)
        };
        // News of a table that was never declared means nothing.
        writer.acknowledge(4, vec![later, stored(9, 1)]).await;
        until(|| setup.latest().confirmed_position == 4).await;
        let first = &setup.counts()[0];
        assert_eq!((first.stored, first.purged), (2, 1));
        assert_eq!(first.failed(FailureKind::AfterStore), 1);
        write(&setup, &[0], 1);
        assert_eq!(writer.rows().await, [(1, 5)]);
        let failed = TableDelta {
            lost_store_failed: 1,
            ..stored(1, 0)
        };
        writer.acknowledge(4, vec![failed]).await;
        until(|| setup.latest().stored_position == 5).await;
        // Whether the writer can store is the writer's to say.
        let production = setup.latest().production.unwrap();
        assert_eq!(production.writer_status, WriterStatus::Running);
    };
    let socket = socket_of(&setup);
    together(send_on(&socket, &mut work), writer).await;
    assert_eq!(setup.lost(), [1, 1]);
    assert_eq!(setup.counts().map(|table| table.stored), [2, 1]);
}

#[tokio::test]
async fn news_of_a_loss_alone_is_not_the_time_of_a_store() {
    let (setup, mut work) = setup();
    let listener = listen(&setup);
    write(&setup, &[0], 1);
    let writer = async {
        let mut writer = Writer::accept(&listener).await;
        writer.declared(0, "first").await;
        assert_eq!(writer.rows().await, [(0, 1)]);
        let failed = TableDelta {
            lost_store_failed: 1,
            ..stored(0, 0)
        };
        writer.acknowledge(0, vec![failed]).await;
        until(|| setup.latest().stored_position == 1).await;
        assert_eq!(setup.latest().last_store_at, None);
    };
    let socket = socket_of(&setup);
    together(send_on(&socket, &mut work), writer).await;
}

#[tokio::test]
async fn the_end_of_a_run_sends_what_is_left_and_waits_for_the_answer() {
    let (setup, mut work) = setup();
    let (listener, socket) = (listen(&setup), socket_of(&setup));
    write(&setup, &[0, 1], 1);
    let ending = std::thread::spawn(move || setup.run.end());
    let writer = async {
        let mut writer = Writer::accept(&listener).await;
        writer.declared(0, "first").await;
        writer.declared(1, "second").await;
        assert_eq!(writer.rows().await, [(0, 1), (1, 2)]);
        assert_eq!(writer.hear().await, Some(ToWriter::Flush));
        writer.acknowledge(0, vec![stored(0, 1)]).await;
        let of_first = || {
            let tables = setup.confluence.diagnostics().run.unwrap().tables;
            tables[&("ops".to_owned(), "first".to_owned())].stored
        };
        until(|| of_first() == 1).await;
        // The second table has no answer yet, so the connection stays.
        let next = timeout(Duration::from_millis(50), writer.hear()).await;
        assert!(next.is_err());
        writer.acknowledge(0, vec![stored(1, 1)]).await;
        // Nothing follows the flush but the end of the connection.
        assert_eq!(writer.hear().await, None);
    };
    together(send_on(&socket, &mut work), writer).await;
    drop(work);
    ending.join().unwrap();
    let tables = setup.confluence.diagnostics().run.unwrap().tables;
    let lost = |table: &TableDiagnostics| table.failed(FailureKind::Shutdown);
    assert!(
        tables
            .values()
            .all(|table| (table.stored, lost(table)) == (1, 0))
    );
}

#[tokio::test]
async fn what_was_sent_and_not_acknowledged_is_lost_with_the_connection() {
    let (setup, mut work) = setup();
    let (listener, socket) = (listen(&setup), socket_of(&setup));
    write(&setup, &[0, 0, 0, 1], 1);
    let writer = async {
        let mut writer = Writer::accept(&listener).await;
        writer.declared(0, "first").await;
        writer.declared(1, "second").await;
        assert_eq!(writer.rows().await.len(), 4);
        // What it says last still counts.
        writer.acknowledge(0, vec![stored(0, 1)]).await;
    };
    together(send_on(&socket, &mut work), writer).await;
    assert_eq!(setup.counts().map(|table| table.stored), [1, 0]);
    assert_eq!(setup.lost(), [2, 1]);
    assert_eq!(setup.latest().stored_position, 4);

    // A row that was not sent waits for the next writer. A connection that ends in the end
    // of the run leaves its rows to the end's own count.
    write(&setup, &[1], 1);
    let ending = std::thread::spawn(move || setup.run.end());
    let writer = async {
        let mut writer = Writer::accept(&listener).await;
        writer.declared(0, "second").await;
        assert_eq!(writer.rows().await, [(0, 5)]);
        assert_eq!(writer.hear().await, Some(ToWriter::Flush));
    };
    together(send_on(&socket, &mut work), writer).await;
    drop(work);
    ending.join().unwrap();
    let tables = setup.confluence.diagnostics().run.unwrap().tables;
    let second = &tables[&("ops".to_owned(), "second".to_owned())];
    let failed = [FailureKind::StoreFailed, FailureKind::Shutdown];
    assert_eq!(failed.map(|kind| second.failed(kind)), [1, 1]);
}

/// Has a run with five large rows meet a writer that is ending already. The writer says so
/// before it reads the first frame, which the socket cannot hold. Then it finds the rows that
/// were under way, and the end of what the run sends.
async fn say_closing(listener: &UnixListener) -> Writer {
    let mut writer = Writer::accept(listener).await;
    writer.declared(0, "first").await;
    writer.say(&ToSender::Closing).await;
    assert_eq!(writer.rows().await, [(0, 1), (0, 2)]);
    assert_eq!(writer.rows().await, [(0, 3)]);
    assert_eq!(writer.hear().await, None);
    writer
}

#[tokio::test]
async fn a_writer_that_is_ending_gets_no_more_rows_and_costs_none() {
    let (setup, mut work) = setup();
    let (listener, socket) = (listen(&setup), socket_of(&setup));
    write(&setup, &[0; 5], 3 * MIB);
    let writer = async {
        let mut writer = say_closing(&listener).await;
        writer.acknowledge(0, vec![stored(0, 3)]).await;
        until(|| setup.latest().stored_position == 3).await;
        // Nothing is in flight now, and the run still listens.
        writer.acknowledge(3, vec![]).await;
        until(|| setup.latest().confirmed_position == 3).await;
    };
    together(send_on(&socket, &mut work), writer).await;
    assert_eq!(setup.lost(), [0, 0]);
    assert_eq!(setup.counts()[0].queued_now, 2);

    let next = async {
        let mut writer = Writer::accept(&listener).await;
        writer.declared(0, "first").await;
        assert_eq!(writer.rows().await, [(0, 4), (0, 5)]);
        writer.acknowledge(0, vec![stored(0, 2)]).await;
    };
    together(send_on(&socket, &mut work), next).await;
    assert_eq!(setup.lost(), [0, 0]);
    assert_eq!(setup.counts()[0].stored, 5);
}

/// The same for a run that has sent all it had, because it is ending too.
async fn say_closing_after_the_flush(listener: &UnixListener) -> Writer {
    let mut writer = Writer::accept(listener).await;
    writer.declared(0, "first").await;
    assert_eq!(writer.rows().await, [(0, 1), (0, 2)]);
    assert_eq!(writer.rows().await, [(0, 3)]);
    assert_eq!(writer.hear().await, Some(ToWriter::Flush));
    writer.say(&ToSender::Closing).await;
    writer
}

/// Has a run that is ending, with this many large rows, meet such a writer, which stores three
/// of them and keeps the connection open. Returns how many rows are lost in the end.
async fn lost_when_both_end(
    rows: usize,
    writer: impl AsyncFn(&UnixListener) -> Writer,
) -> [u64; 2] {
    let (setup, mut work) = setup();
    let (listener, socket) = (listen(&setup), socket_of(&setup));
    write(&setup, &vec![0; rows], 3 * MIB);
    let ending = std::thread::spawn(move || setup.run.end());
    until(|| work.stopping.is_asked()).await;
    let writer = async {
        let mut writer = writer(&listener).await;
        writer.acknowledge(0, vec![stored(0, 3)]).await;
        writer
    };
    // The run does not wait for the writer to end the connection.
    let ((), _writer) = together(send_on(&socket, &mut work), writer).await;
    drop(work);
    ending.join().unwrap();
    let tables = setup.confluence.diagnostics().run.unwrap().tables;
    let first = &tables[&("ops".to_owned(), "first".to_owned())];
    assert_eq!(first.stored, 3);
    [FailureKind::StoreFailed, FailureKind::Shutdown].map(|kind| first.failed(kind))
}

#[tokio::test]
async fn a_run_that_ends_with_its_writer_leaves_when_what_it_sent_is_settled() {
    let all_sent = lost_when_both_end(3, say_closing_after_the_flush).await;
    assert_eq!(all_sent, [0, 0]);
    // Two rows are still on the queue. Here there is no other writer for them.
    let two_left = lost_when_both_end(5, say_closing).await;
    assert_eq!(two_left, [0, 2]);
}

#[tokio::test]
async fn a_run_that_can_send_no_more_still_hears_its_writer_out() {
    let (setup, mut work) = setup();
    let (listener, socket) = (listen(&setup), socket_of(&setup));
    write(&setup, &[0], 1);
    let writer = async {
        let mut writer = Writer::accept(&listener).await;
        writer.declared(0, "first").await;
        assert_eq!(writer.rows().await, [(0, 1)]);
        // From here on every write of the run fails.
        let stream = writer.0.into_std().unwrap();
        stream.shutdown(Shutdown::Read).unwrap();
        let mut writer = Writer(UnixStream::from_std(stream).unwrap());
        write(&setup, &[0], 1);
        until(|| setup.counts()[0].queued_now == 0).await;
        writer.acknowledge(0, vec![stored(0, 1)]).await;
        until(|| setup.counts()[0].stored == 1).await;
        assert_eq!(setup.lost(), [0, 0]);
    };
    together(send_on(&socket, &mut work), writer).await;
    assert_eq!(setup.lost(), [1, 0]);
}

#[tokio::test]
async fn rows_are_sent_in_frames_of_so_many() {
    let (setup, mut work) = setup();
    let listener = listen(&setup);
    write(&setup, &[0; 600], 1);
    let writer = async {
        let mut writer = Writer::accept(&listener).await;
        writer.declared(0, "first").await;
        assert_eq!(writer.rows().await.len(), 512);
        assert_eq!(writer.rows().await.len(), 88);
    };
    let socket = socket_of(&setup);
    together(send_on(&socket, &mut work), writer).await;
}

#[tokio::test]
async fn rows_are_sent_in_frames_of_so_many_bytes() {
    let (setup, mut work) = setup();
    let listener = listen(&setup);
    // Two of these fill a frame to the last byte. A row of this table is taken to have 56
    // bytes beside its values.
    write(&setup, &[0; 3], 4 * MIB - 56);
    write(&setup, &[0], 9 * MIB);
    // No frame can hold this one, and the others do not suffer for it.
    write(&setup, &[0], 17 * MIB);
    // The largest that is sent.
    write(&setup, &[0], 16 * MIB - 56);
    write(&setup, &[0; 2], 1);
    let writer = async {
        let mut writer = Writer::accept(&listener).await;
        writer.declared(0, "first").await;
        let mut sizes = Vec::new();
        for _ in 0..5 {
            sizes.push(writer.rows().await.len());
        }
        assert_eq!(sizes, [2, 1, 1, 1, 2]);
        assert_eq!(setup.lost(), [1, 0]);
    };
    let socket = socket_of(&setup);
    together(send_on(&socket, &mut work), writer).await;
}

#[tokio::test]
async fn a_frame_has_room_for_many_values_that_are_absent() {
    let (setup, mut work) = setup();
    let listener = listen(&setup);
    let columns = (0..12_000).map(|n| Column::new(format!("c{n}"), ColumnType::Boolean, false));
    let wide = TableDefinition::time_series("ops", "wide", columns.collect());
    let wide = setup.confluence.declare(wide).unwrap();
    for _ in 0..100 {
        let row = WriteValues::Row([].into());
        let outcome = setup.client.write(&wide, row, None);
        assert_eq!(outcome, WriteOutcome::Accepted);
    }
    let writer = async {
        let mut writer = Writer::accept(&listener).await;
        writer.declared(0, "wide").await;
        // They have no bytes of values, and count all the same.
        assert_eq!(writer.rows().await.len(), 87);
        assert_eq!(writer.rows().await.len(), 13);
    };
    let socket = socket_of(&setup);
    together(send_on(&socket, &mut work), writer).await;
}

#[tokio::test]
async fn a_refusal_is_no_connection_and_is_logged_once() {
    let (setup, work) = setup();
    let socket = socket_of(&setup);
    assert!(connect(&socket, &work).await.is_none());
    let listener = listen(&setup);
    for _ in 0..2 {
        let writer = async {
            let mut writer = Writer(listener.accept().await.unwrap().0);
            writer.hear().await;
            let reason = "on purpose".to_owned();
            writer.say(&ToSender::Refuse { reason }).await;
        };
        let (connected, ()) = together(connect(&socket, &work), writer).await;
        assert!(connected.is_none());
    }
    // One that goes without a word is not worth a record.
    let writer = async { drop(listener.accept().await) };
    let (connected, ()) = together(connect(&socket, &work), writer).await;
    assert!(connected.is_none());
    let records = setup.confluence.host_log().take();
    let messages: Vec<_> = records.iter().map(ToString::to_string).collect();
    let expected = "transect: a connection to another run failed: \
        the writer refused this run: on purpose";
    assert_eq!(messages, [expected]);
    // The run's end does not wait for a thread that it does not have.
    drop(work);
}
