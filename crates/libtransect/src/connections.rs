//! The writer's side of its senders: it takes their rows onto its own queue, and tells each
//! what became of them.

use crate::{
    FailureKind, TableDefinition,
    counts::{RunCounts, TableCounts, WriterState},
    queue::{QueueSender, Row},
    sync::lock,
    wire::{
        Ack, PROTOCOL, TableDelta, ToSender, ToWriter, WireRow, broken, read_frame, write_frame,
    },
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, ErrorKind::InvalidData},
    path::Path,
    pin::{Pin, pin},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};
use tokio::{
    io::AsyncRead,
    net::{
        UnixListener, UnixStream,
        unix::{OwnedReadHalf, OwnedWriteHalf},
    },
    sync::{Notify, watch},
    task::JoinSet,
    time::{sleep, timeout},
};
use uuid::Uuid;

/// The wait after a connection that could not be accepted, for example because the process
/// has too many files open.
const ACCEPT_WAIT: Duration = Duration::from_millis(100);

/// How long a sender may take to make room for one message. A socket holds more than a
/// hundred, so one that has no room belongs to a run that does not read.
const TELL_WAIT: Duration = Duration::from_millis(200);

/// How long the writer waits for a sender once it is ending, over all its messages together,
/// in short steps. A sender closes its side as soon as it hears of that, so one that takes this
/// long is frozen or does not stop. However long the store takes over what it did send, that
/// is not held against it, but for a step.
const PATIENCE: usize = 50;
const STEP: Duration = Duration::from_millis(10);

/// How far the writer is with its senders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Open,
    /// They are to send no more, and are still read until they stop.
    Closing,
    /// They are being told things for the last time.
    Last,
}

/// What the consumer has of its senders. It has none until it listens for them.
#[derive(Debug, Default)]
pub(crate) struct Connections {
    /// The one task that accepts them, which has every task that reads from one and ends
    /// with the last of those.
    accepting: JoinSet<()>,
    /// Told of each stage, and when a count may have changed. Each connection has a receiver
    /// until it has said everything.
    progress: watch::Sender<Stage>,
    flush: Arc<Notify>,
}

/// What each connection is given.
#[derive(Clone, Debug)]
struct Desk {
    queue: QueueSender,
    state: Arc<WriterState>,
    max_row_size: usize,
    progress: watch::Receiver<Stage>,
    flush: Arc<Notify>,
    /// This run and those that are connected.
    runs: Arc<Mutex<BTreeSet<Uuid>>>,
}

impl Connections {
    /// Opens the socket, in the place of one that an earlier writer left: only for a run that
    /// has the root's lock. Without a socket the run is still the writer of its own rows.
    pub(crate) fn listen(
        &mut self,
        socket: &Path,
        queue: QueueSender,
        state: Arc<WriterState>,
        max_row_size: usize,
    ) {
        fs::remove_file(socket).ok();
        match UnixListener::bind(socket) {
            Ok(listener) => {
                let desk = Desk {
                    runs: Arc::new(Mutex::new([state.run.producer.run_id].into())),
                    queue,
                    state,
                    max_row_size,
                    progress: self.progress.subscribe(),
                    flush: Arc::clone(&self.flush),
                };
                self.accepting.spawn(accept(listener, desk));
            }
            Err(error) => state.connection_broken(&format!("no socket for other runs: {error}")),
        }
    }

    /// Waits until a sender wants its rows stored now.
    pub(crate) fn flush_asked(&self) -> impl Future<Output = ()> + use<> {
        let flush = Arc::clone(&self.flush);
        async move { flush.notified().await }
    }

    /// Has each sender told what has changed, once this task waits for something.
    pub(crate) fn acknowledge(&self) {
        self.progress.send_modify(|_| {});
    }

    /// Takes no other sender, and asks each one that is here to send no more.
    pub(crate) fn close(&self) {
        self.progress.send_replace(Stage::Closing);
    }

    /// Waits, after `close`, until every row that the senders sent is on the queue, except for
    /// senders that are given up. They can all still be told things. Safe to cancel.
    pub(crate) async fn read_to_the_end(&mut self) {
        while self.accepting.join_next().await.is_some() {}
    }

    /// Ends every connection, once each sender has been told all there is.
    pub(crate) async fn end(&self) {
        self.progress.send_replace(Stage::Last);
        self.progress.closed().await;
    }
}

#[expect(
    clippy::integer_division_remainder_used,
    reason = "tokio::select! expands to a `%` by its constant count of branches"
)]
async fn accept(listener: UnixListener, desk: Desk) {
    let mut reading = JoinSet::new();
    let mut progress = desk.progress.clone();
    loop {
        let accepted = tokio::select! {
            biased;
            _ = progress.wait_for(|stage| *stage != Stage::Open) => break,
            accepted = listener.accept() => accepted,
        };
        match accepted {
            Ok((sender, _)) => {
                reading.spawn(serve(sender, desk.clone()));
            }
            Err(_) => sleep(ACCEPT_WAIT).await,
        }
        // Forgets those that have ended.
        while reading.try_join_next().is_some() {}
    }
    // Whoever tries to connect from now on finds no writer.
    drop(listener);
    while reading.join_next().await.is_some() {}
}

/// Whatever goes wrong with one connection ends it and nothing else. A sender that just goes
/// away is nothing to tell the host.
async fn serve(sender: UnixStream, desk: Desk) {
    if let Err(error) = converse(sender, &desk).await
        && error.kind() == InvalidData
    {
        desk.state.connection_broken(&error.to_string());
    }
}

#[expect(
    clippy::integer_division_remainder_used,
    reason = "tokio::select! expands to a `%` by its constant count of branches"
)]
async fn converse(mut sender: UnixStream, desk: &Desk) -> io::Result<()> {
    let mut given_up = pin!(lose_patience(desk.progress.clone()));
    let Some(peer) = greet(&mut sender, desk, given_up.as_mut()).await? else {
        return Ok(());
    };
    let peer = Arc::new(peer);
    let (from, to) = sender.into_split();
    // It goes on when this task is stopped, and not when the sender is gone.
    let mut told = tokio::spawn(tell(to, Arc::clone(&peer), desk.progress.clone()));
    tokio::select! {
        read = take_rows(from, &peer, desk, given_up) => {
            if read.is_ok() && *desk.progress.borrow() != Stage::Open {
                // It sends no more, and is still to be told of its rows.
                return Ok(());
            }
            told.abort();
            // One that breaks the protocol is still there.
            peer.leave(!read.as_ref().is_err_and(|error| error.kind() == InvalidData));
            read
        }
        Ok(Err(error)) = &mut told => Err(error),
    }
}

/// Ends once a sender has had its time after the end of the writer was asked. That runs only
/// while this is waited for, but for the step it is in.
async fn lose_patience(mut progress: watch::Receiver<Stage>) {
    progress.wait_for(|stage| *stage != Stage::Open).await.ok();
    for _ in 0..PATIENCE {
        sleep(STEP).await;
    }
}

/// The next message, or nothing once the sender has closed its side or is given up.
#[expect(
    clippy::integer_division_remainder_used,
    reason = "tokio::select! expands to a `%` by its constant count of branches"
)]
async fn next_message(
    from: &mut (impl AsyncRead + Unpin),
    given_up: Pin<&mut impl Future<Output = ()>>,
) -> io::Result<Option<ToWriter>> {
    tokio::select! {
        biased;
        message = read_frame(from) => message,
        () = given_up => Ok(None),
    }
}

/// The run at the other end, if there is one that this writer understands.
async fn greet(
    sender: &mut UnixStream,
    desk: &Desk,
    given_up: Pin<&mut impl Future<Output = ()>>,
) -> io::Result<Option<Peer>> {
    match next_message(sender, given_up).await? {
        None => Ok(None),
        Some(ToWriter::Hello { protocol, .. }) if protocol != PROTOCOL => {
            let reason = format!("it speaks protocol {protocol}, and the writer {PROTOCOL}");
            let refusal = ToSender::Refuse {
                reason: reason.clone(),
            };
            write_frame(sender, &refusal).await?;
            Err(broken(reason))
        }
        Some(ToWriter::Hello { producer, .. }) if producer.is_valid() => {
            let peer = Peer::new(RunCounts::new(producer, None), desk)?;
            write_frame(sender, &ToSender::Welcome).await?;
            Ok(Some(peer))
        }
        Some(_) => Err(broken("it does not say who it is")),
    }
}

async fn take_rows(
    mut from: OwnedReadHalf,
    peer: &Peer,
    desk: &Desk,
    mut given_up: Pin<&mut impl Future<Output = ()>>,
) -> io::Result<()> {
    while let Some(message) = next_message(&mut from, given_up.as_mut()).await? {
        match message {
            ToWriter::Hello { .. } => return Err(broken("it says twice who it is")),
            ToWriter::Declare {
                table,
                namespace,
                name,
                definition,
            } => peer.declare(table, namespace, name, &definition)?,
            ToWriter::Rows { rows } => {
                for row in peer.check(rows, desk.max_row_size)? {
                    // A closed queue ends this task too, very soon.
                    desk.queue.send(row).await;
                }
            }
            ToWriter::Flush => desk.flush.notify_one(),
        }
    }
    Ok(())
}

/// Tells a sender what became of its rows, whenever that has changed, and that the writer is
/// ending.
///
/// # Errors
///
/// The sender does not read it, although it is there.
async fn tell(
    mut to: OwnedWriteHalf,
    peer: Arc<Peer>,
    mut progress: watch::Receiver<Stage>,
) -> io::Result<()> {
    let mut told = Told::default();
    let mut closing = Some(([0; 2], ToSender::Closing));
    loop {
        // An error means that the consumer has died.
        let changed = progress.changed().await;
        let stage = changed.map_or(Stage::Last, |()| *progress.borrow_and_update());
        let ack = peer
            .news(&mut told)
            .map(|ack| (total_lost(ack.tables.iter().copied()), ToSender::Ack(ack)));
        let closing = closing.take_if(|_| stage == Stage::Closing);
        for ([before, after], message) in ack.into_iter().chain(closing) {
            match timeout(TELL_WAIT, write_frame(&mut to, &message)).await {
                Ok(Ok(())) => {
                    peer.told_store_failed.fetch_add(before, Relaxed);
                    peer.told_after_store.fetch_add(after, Relaxed);
                }
                // It has gone. What it sent before that is still read.
                Ok(Err(_)) => {
                    peer.leave(true);
                    return Ok(());
                }
                Err(_) => {
                    peer.leave(false);
                    return Err(broken("it does not read what it is told"));
                }
            }
        }
        if stage == Stage::Last {
            return Ok(());
        }
    }
}

/// A run in another process, for as long as it is connected.
#[derive(Debug)]
struct Peer {
    run: Arc<RunCounts>,
    /// The tables it declared, by the numbers it gave them.
    tables: Mutex<BTreeMap<u32, Arc<TableCounts>>>,
    /// How many lost rows it was told of: those that were not stored, and those that were.
    told_store_failed: AtomicU64,
    told_after_store: AtomicU64,
    state: Arc<WriterState>,
    /// Where its run id is, for as long as it is here.
    runs: Arc<Mutex<BTreeSet<Uuid>>>,
}

/// The counts that a sender knows.
#[derive(Debug, Default)]
struct Told {
    confirmed_position: u64,
    tables: BTreeMap<u32, TableDelta>,
}

/// Nobody hears of the run's counts any more, so they must not change: what becomes of its
/// rows from now on is the writer's to count.
impl Drop for Peer {
    fn drop(&mut self) {
        self.run.end();
        lock(&self.runs).remove(&self.run.producer.run_id);
    }
}

impl Peer {
    /// The counts of a file's rows are kept by run id, so no two runs here can share one.
    fn new(run: RunCounts, desk: &Desk) -> io::Result<Self> {
        if !lock(&desk.runs).insert(run.producer.run_id) {
            return Err(broken("another run has its id"));
        }
        Ok(Self {
            run: Arc::new(run),
            tables: Mutex::default(),
            told_store_failed: AtomicU64::new(0),
            told_after_store: AtomicU64::new(0),
            state: Arc::clone(&desk.state),
            runs: Arc::clone(&desk.runs),
        })
    }

    /// Notes that the connection is over, as often as that shows. The losses that the sender
    /// was not told of are the writer's to count, and so is what becomes of its rows from now
    /// on. But one that has not `gone` counts each row itself that it does not know to be
    /// stored.
    fn leave(&self, gone: bool) {
        self.run.end();
        let tables = lock(&self.tables);
        let counts = tables
            .iter()
            .map(|(number, table)| counts_of(*number, table));
        let [before, after] = total_lost(counts);
        drop(tables);
        let mut untold = after - self.told_after_store.swap(after, Relaxed);
        if gone {
            untold += before - self.told_store_failed.swap(before, Relaxed);
        }
        self.state.swept_rows_lost.fetch_add(untold, Relaxed);
    }

    fn declare(
        &self,
        number: u32,
        namespace: String,
        name: String,
        definition: &str,
    ) -> io::Result<()> {
        let definition = TableDefinition::from_json_text(namespace, name, definition)
            .map_err(|error| broken(error.to_string()))?;
        let table = TableCounts::new(Arc::new(definition), Arc::clone(&self.run));
        let before = lock(&self.tables).insert(number, Arc::new(table));
        before.map_or(Ok(()), |_| Err(broken("it declares a table twice")))
    }

    /// The rows of one frame, if there is nothing wrong with any of them.
    fn check(&self, rows: Vec<WireRow>, max_size: usize) -> io::Result<Vec<Row>> {
        let tables = lock(&self.tables);
        let check = |row: WireRow| {
            let table = tables.get(&row.table);
            let table = table.ok_or_else(|| broken("it sends a row of no declared table"))?;
            row.into_row(table, max_size)
        };
        rows.into_iter().map(check).collect()
    }

    /// What has changed since the last call, if anything has.
    fn news(&self, told: &mut Told) -> Option<Ack> {
        let confirmed_position = self.run.positions().confirmed;
        let mut news = Vec::new();
        for (number, table) in &*lock(&self.tables) {
            let now = counts_of(*number, table);
            let before = told.tables.insert(*number, now).unwrap_or_default();
            let since = |now: u64, before: u64| now.saturating_sub(before);
            let delta = TableDelta {
                table: *number,
                stored: since(now.stored, before.stored),
                lost_store_failed: since(now.lost_store_failed, before.lost_store_failed),
                lost_after_store: since(now.lost_after_store, before.lost_after_store),
                purged: since(now.purged, before.purged),
            };
            let nothing = TableDelta {
                table: *number,
                ..TableDelta::default()
            };
            news.extend((delta != nothing).then_some(delta));
        }
        let changed = !news.is_empty() || confirmed_position != told.confirmed_position;
        told.confirmed_position = confirmed_position;
        changed.then_some(Ack {
            confirmed_position,
            tables: news,
        })
    }
}

/// The rows lost before they were stored, and after.
fn total_lost(tables: impl Iterator<Item = TableDelta>) -> [u64; 2] {
    tables.fold([0, 0], |[before, after], table| {
        [
            before.saturating_add(table.lost_store_failed),
            after.saturating_add(table.lost_after_store),
        ]
    })
}

fn counts_of(number: u32, table: &TableCounts) -> TableDelta {
    let counts = table.snapshot();
    TableDelta {
        table: number,
        stored: counts.stored,
        lost_store_failed: counts.failed(FailureKind::StoreFailed),
        lost_after_store: counts.failed(FailureKind::AfterStore),
        purged: counts.purged,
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
        Attribution, HostLog,
        queue::queue,
        support::{OTHER, RUN, producer},
    };

    fn hello() -> ToWriter {
        ToWriter::Hello {
            protocol: PROTOCOL,
            producer: producer(OTHER),
        }
    }

    /// Has a sender send one row, which is lost, and then go or break the protocol, before it
    /// is told anything. Returns how many rows the writer then counts itself.
    async fn untold(kind: FailureKind, breaks_off: bool) -> u64 {
        let own = RunCounts::new(producer(RUN), Some(HostLog::new()));
        let state = Arc::new(WriterState::new(Arc::new(own)));
        let (sender, mut receiver) = queue(10, 1000);
        // Never told, as when the sender goes before its next turn.
        let (_progress, progress) = watch::channel(Stage::Open);
        let desk = Desk {
            queue: sender,
            state: Arc::clone(&state),
            max_row_size: 1000,
            progress,
            flush: Arc::default(),
            runs: Arc::default(),
        };
        let (writer, mut peer) = UnixStream::pair().unwrap();
        let conversing = tokio::spawn(async move { converse(writer, &desk).await });
        let definition = TableDefinition::time_series("ops", "events", vec![]);
        let row = WireRow {
            table: 0,
            position: 1,
            observed_micros: 1,
            attribution: Attribution::Untenanted,
            tenant: vec![],
            values: vec![],
        };
        for message in [
            hello(),
            ToWriter::Declare {
                table: 0,
                namespace: "ops".to_owned(),
                name: "events".to_owned(),
                definition: definition.checked().unwrap().to_json_text(),
            },
            ToWriter::Rows { rows: vec![row] },
        ] {
            write_frame(&mut peer, &message).await.unwrap();
        }
        let mut batch = Vec::new();
        assert_eq!(receiver.take(&mut batch, 1).await, 1);
        batch[0].table.fail(kind, 1);
        assert_eq!(state.files().swept_rows_lost, 0);
        if breaks_off {
            write_frame(&mut peer, &hello()).await.unwrap();
        } else {
            drop(peer);
        }
        let ended = conversing.await.unwrap().map_err(|error| error.kind());
        assert_eq!(ended == Err(InvalidData), breaks_off);
        state.files().swept_rows_lost
    }

    #[tokio::test]
    async fn a_stored_row_whose_loss_a_sender_does_not_take_in_is_the_writers() {
        let own = Arc::new(RunCounts::new(producer(RUN), None));
        let (progress, changes) = watch::channel(Stage::Open);
        let desk = Desk {
            queue: queue(1, 1).0,
            state: Arc::new(WriterState::new(own)),
            max_row_size: 1,
            progress: changes.clone(),
            flush: Arc::default(),
            runs: Arc::default(),
        };
        let peer = Arc::new(Peer::new(RunCounts::new(producer(OTHER), None), &desk).unwrap());
        let definition = TableDefinition::time_series("ops", "events", vec![]);
        let definition = definition.checked().unwrap().to_json_text();
        let (namespace, name) = ("ops".to_owned(), "events".to_owned());
        peer.declare(0, namespace, name, &definition).unwrap();
        let table = Arc::clone(&lock(&peer.tables)[&0]);
        table.fail(FailureKind::StoreFailed, 1);
        table.fail(FailureKind::AfterStore, 2);
        // It is there, and its socket is full.
        let (writer, _sender) = UnixStream::pair().unwrap();
        while writer.try_write(&[0; 4096]).is_ok() {}
        progress.send_modify(|_| {});
        let told = tell(writer.into_split().1, Arc::clone(&peer), changes).await;
        assert_eq!(told.unwrap_err().kind(), InvalidData);
        assert_eq!(desk.state.files().swept_rows_lost, 2);
        assert_eq!(peer.run.phase(), crate::counts::Phase::Ended);
    }

    #[tokio::test]
    async fn a_loss_that_a_gone_sender_was_not_told_of_is_the_writers() {
        assert_eq!(untold(FailureKind::StoreFailed, false).await, 1);
        assert_eq!(untold(FailureKind::AfterStore, false).await, 1);
        // This one is still there, and counts the rows that it does not know to be stored.
        assert_eq!(untold(FailureKind::StoreFailed, true).await, 0);
        assert_eq!(untold(FailureKind::AfterStore, true).await, 1);
    }
}
