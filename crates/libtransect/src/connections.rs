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
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};
use tokio::{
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

/// What the consumer has of its senders. It has none until it listens for them.
#[derive(Debug, Default)]
pub(crate) struct Connections {
    /// The one task that accepts them, which has every task that reads from one.
    accepting: JoinSet<()>,
    /// Told when a count may have changed, with `true` for the last time. Each connection
    /// has a receiver until it has said everything.
    progress: watch::Sender<bool>,
    flush: Arc<Notify>,
}

/// What each connection is given.
#[derive(Clone, Debug)]
struct Desk {
    queue: QueueSender,
    state: Arc<WriterState>,
    max_row_size: usize,
    progress: watch::Receiver<bool>,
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
                let own_id = state.run.producer.run_id;
                let desk = Desk {
                    queue,
                    state,
                    max_row_size,
                    progress: self.progress.subscribe(),
                    flush: Arc::clone(&self.flush),
                    runs: Arc::new(Mutex::new([own_id].into())),
                };
                self.accepting.spawn(accept(listener, desk));
            }
            Err(error) => state.connection_broken(format!("no socket for other runs: {error}")),
        }
    }

    /// Waits until a sender wants its rows stored now.
    pub(crate) async fn flush_asked(&self) {
        self.flush.notified().await;
    }

    /// Has each sender told what has changed, once this task waits for something.
    pub(crate) fn acknowledge(&self) {
        self.progress.send_replace(false);
    }

    /// Takes neither another sender nor another row. The senders can still be told things.
    pub(crate) fn stop_reading(&mut self) {
        self.accepting.abort_all();
    }

    /// Ends every connection, once each sender has been told all there is.
    pub(crate) async fn end(&self) {
        self.progress.send_replace(true);
        self.progress.closed().await;
    }
}

async fn accept(listener: UnixListener, desk: Desk) {
    let mut reading = JoinSet::new();
    loop {
        match listener.accept().await {
            Ok((sender, _)) => {
                reading.spawn(serve(sender, desk.clone()));
            }
            Err(_) => sleep(ACCEPT_WAIT).await,
        }
        // Forgets those that have ended.
        while reading.try_join_next().is_some() {}
    }
}

/// Whatever goes wrong with one connection ends it and nothing else. A sender that just goes
/// away is nothing to tell the host.
async fn serve(sender: UnixStream, desk: Desk) {
    if let Err(error) = converse(sender, &desk).await
        && error.kind() == InvalidData
    {
        desk.state.connection_broken(error.to_string());
    }
}

#[expect(
    clippy::integer_division_remainder_used,
    reason = "tokio::select! expands to a `%` by its constant count of branches"
)]
async fn converse(mut sender: UnixStream, desk: &Desk) -> io::Result<()> {
    let Some(peer) = greet(&mut sender, desk).await? else {
        return Ok(());
    };
    let peer = Arc::new(peer);
    let (from, to) = sender.into_split();
    // It goes on when this task is stopped, and not when the sender is gone.
    let mut told = tokio::spawn(tell(to, Arc::clone(&peer), desk.progress.clone()));
    tokio::select! {
        read = take_rows(from, &peer, desk) => {
            told.abort();
            // One that breaks the protocol is still there, and counts its rows itself.
            if !read.as_ref().is_err_and(|error| error.kind() == InvalidData) {
                peer.leave();
            }
            read
        }
        Ok(Err(error)) = &mut told => Err(error),
    }
}

/// The run at the other end, if there is one that this writer understands.
async fn greet(sender: &mut UnixStream, desk: &Desk) -> io::Result<Option<Peer>> {
    match read_frame(sender).await? {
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

async fn take_rows(mut from: OwnedReadHalf, peer: &Peer, desk: &Desk) -> io::Result<()> {
    while let Some(message) = read_frame(&mut from).await? {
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

/// Tells a sender what became of its rows, whenever that has changed.
///
/// # Errors
///
/// The sender does not read it, although it is there.
async fn tell(
    mut to: OwnedWriteHalf,
    peer: Arc<Peer>,
    mut progress: watch::Receiver<bool>,
) -> io::Result<()> {
    let mut told = Told::default();
    loop {
        // An error means that the consumer has died.
        let last = progress.changed().await.is_err() || *progress.borrow_and_update();
        if let Some(ack) = peer.news(&mut told) {
            let rows_lost = ack.tables.iter().map(TableDelta::lost).sum();
            match timeout(TELL_WAIT, write_frame(&mut to, &ToSender::Ack(ack))).await {
                Ok(Ok(())) => {
                    peer.told_lost.fetch_add(rows_lost, Relaxed);
                }
                // It has gone. What it sent before that is still read.
                Ok(Err(_)) => {
                    peer.leave();
                    return Ok(());
                }
                Err(_) => return Err(broken("it does not read what it is told")),
            }
        }
        if last {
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
    /// How many lost rows it was told of.
    told_lost: AtomicU64,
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
            told_lost: AtomicU64::new(0),
            state: Arc::clone(&desk.state),
            runs: Arc::clone(&desk.runs),
        })
    }

    /// Notes that the sender has gone, as often as that shows. The losses it was not told of
    /// are the writer's to count, and so is what becomes of its rows from now on.
    fn leave(&self) {
        self.run.end();
        let tables = lock(&self.tables);
        let counts = |(number, table): (&u32, &Arc<_>)| counts_of(*number, table).lost();
        let lost = tables.iter().map(counts).sum();
        let untold = lost - self.told_lost.swap(lost, Relaxed);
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
    async fn untold(breaks_off: bool) -> u64 {
        let own = RunCounts::new(producer(RUN), Some(HostLog::new()));
        let state = Arc::new(WriterState::new(Arc::new(own)));
        let (sender, mut receiver) = queue(10, 1000);
        // Never told, as when the sender goes before its next turn.
        let (_progress, progress) = watch::channel(false);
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
        batch[0].lose(&state);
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
    async fn a_loss_that_a_gone_sender_was_not_told_of_is_the_writers() {
        assert_eq!(untold(false).await, 1);
        // This one is still there, and counts what it was not told of itself.
        assert_eq!(untold(true).await, 0);
    }
}
