//! TEMPORARY PROBE: the next milestone deletes this file.
//!
//! It proves that the building blocks of the one-writer client pass the repository's
//! gates, shaped as the client will use them: host threads push rows to one bounded
//! queue, and one consumer on one tokio thread stores them in a file and pushes it.
//! The store itself is real by now, in `store.rs`. The probe is not the client, and
//! nothing outside its own tests calls it.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs::{File, OpenOptions, TryLockError},
    future::pending,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError, mpsc as std_mpsc},
    thread,
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::{mpsc, watch},
    task::spawn_blocking,
    time::{Instant, sleep_until},
};
use uuid::Uuid;

/// The rows one batch holds at most.
const BATCH_ROWS: usize = 512;
/// How long a row waits for others to share its transaction.
const BATCH_WAIT: Duration = Duration::from_millis(20);
/// The largest frame either side reads.
const FRAME_LIMIT: u32 = 16 * 1024 * 1024;
/// The most of a receiver's answer that is read.
const ANSWER_LIMIT: usize = 64 * 1024;
const CONTENT_TYPE: &str = "application/vnd.transect.duckdb; version=1";

/// One row, as a host thread queues it and as a frame carries it.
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

// ------------------------------------------------------------- the host's side ---

/// The host's hold on the runtime thread.
#[derive(Debug)]
pub(crate) struct Run {
    rows: mpsc::Sender<Row>,
    /// `None` while the run lives, then the instant by which it must have ended.
    stop: watch::Sender<Option<Instant>>,
    /// In a mutex only because every host thread shares this struct.
    finished: Mutex<std_mpsc::Receiver<u64>>,
}

impl Run {
    pub(crate) fn start(path: PathBuf, capacity: usize) -> io::Result<Self> {
        let (rows, queue) = mpsc::channel(capacity);
        let (stop, stopping) = watch::channel(None);
        let (finish, finished) = std_mpsc::sync_channel(1);
        let consumer = Consumer::new(path, queue, stopping);
        thread::Builder::new()
            .name("transect".to_owned())
            .spawn(move || run_thread(consumer, &finish))?;
        Ok(Self {
            rows,
            stop,
            finished: Mutex::new(finished),
        })
    }

    /// Stops the run and waits at most `limit`: the rows it stored, or `None` if it
    /// had not finished by then.
    pub(crate) fn finish(self, limit: Duration) -> Option<u64> {
        self.stop.send_replace(Some(Instant::now() + limit));
        let finished = self.finished.into_inner();
        finished
            .unwrap_or_else(PoisonError::into_inner)
            .recv_timeout(limit)
            .ok()
    }
}

// ------------------------------------------------------------- the runtime thread ---

fn run_thread(consumer: Consumer, finish: &std_mpsc::SyncSender<u64>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .max_blocking_threads(2)
        .thread_name("transect-blocking")
        .build();
    if let Ok(runtime) = runtime {
        let stored = runtime.block_on(consume(consumer));
        // Never waits for a blocking call that is still running; dropping would.
        runtime.shutdown_background();
        // The host may have stopped waiting, which is not an error.
        finish.try_send(stored).ok();
    }
}

/// What the consumer woke for.
#[derive(Debug, PartialEq)]
enum Event {
    Stop,
    Rows,
    Due,
}

/// The one consumer. It owns all of its state, so there is no lock.
#[derive(Debug)]
struct Consumer {
    path: PathBuf,
    queue: mpsc::Receiver<Row>,
    stopping: watch::Receiver<Option<Instant>>,
    batch: Vec<Row>,
    due: Option<Instant>,
    stored: u64,
}

/// Integration: runs the turns, and holds no logic of its own.
async fn consume(mut consumer: Consumer) -> u64 {
    while consumer.turn().await {}
    consumer.stored
}

impl Consumer {
    const fn new(
        path: PathBuf,
        queue: mpsc::Receiver<Row>,
        stopping: watch::Receiver<Option<Instant>>,
    ) -> Self {
        Self {
            path,
            queue,
            stopping,
            batch: Vec::new(),
            due: None,
            stored: 0,
        }
    }

    /// Integration: waits for one event, then runs each step to its end. The wait is
    /// the only cancellation point. Returns whether there is another turn.
    async fn turn(&mut self) -> bool {
        let event = self.next_event().await;
        self.drain(&event).await;
        self.plan(&event);
        self.store_if_due(&event).await;
        event != Event::Stop
    }

    /// Operation: the select, and nothing else. Every branch is cancellation safe.
    #[expect(
        clippy::integer_division_remainder_used,
        reason = "tokio::select! expands to a `%` by its constant count of branches"
    )]
    async fn next_event(&mut self) -> Event {
        // A full batch waits for nothing. This also keeps `recv_many` from a limit of
        // zero, at which it returns 0 at once, as it does for a closed queue.
        let room = BATCH_ROWS.saturating_sub(self.batch.len());
        if room == 0 {
            return Event::Due;
        }
        let due = self.due;
        tokio::select! {
            biased;
            // An error means that the host's side is gone, which also ends the run.
            _ = self.stopping.wait_for(Option::is_some) => Event::Stop,
            () = sleep_or_never(due) => Event::Due,
            taken = self.queue.recv_many(&mut self.batch, room) => match taken {
                0 => Event::Stop,
                _ => Event::Rows,
            },
        }
    }

    /// Operation: at the end, takes everything that was queued before the close.
    async fn drain(&mut self, event: &Event) {
        if *event == Event::Stop {
            self.queue.close();
            while self.queue.recv_many(&mut self.batch, BATCH_ROWS).await > 0 {}
        }
    }

    /// Operation: a batch is due a fixed wait after its first row.
    fn plan(&mut self, event: &Event) {
        if *event == Event::Rows && self.due.is_none() {
            self.due = Some(Instant::now() + BATCH_WAIT);
        }
    }

    /// Operation: hands the batch to a blocking thread, and gives up on it at the
    /// run's limit instead of waiting for it.
    async fn store_if_due(&mut self, event: &Event) {
        if *event == Event::Rows || self.batch.is_empty() {
            return;
        }
        let batch = std::mem::take(&mut self.batch);
        let path = self.path.clone();
        self.due = None;
        let storing = spawn_blocking(move || store_batch(&path, &batch));
        if let Some(Ok(Ok(stored))) = within_limit(&mut self.stopping, storing).await {
            self.stored = self.stored.saturating_add(stored);
        }
    }
}

/// Sleeps until an instant, or forever without one, so that a `select!` branch needs
/// no `if` guard and no made-up far instant.
async fn sleep_or_never(due: Option<Instant>) {
    match due {
        Some(at) => sleep_until(at).await,
        None => pending().await,
    }
}

/// The work's output, or `None` if the run's limit passes first. It watches for the
/// limit while the work runs: a stop can be asked for after the work has begun.
#[expect(
    clippy::integer_division_remainder_used,
    reason = "tokio::select! expands to a `%` by its constant count of branches"
)]
async fn within_limit<F: Future>(
    stopping: &mut watch::Receiver<Option<Instant>>,
    work: F,
) -> Option<F::Output> {
    tokio::select! {
        biased;
        output = work => Some(output),
        () = limit_passed(stopping) => None,
    }
}

/// Waits for the run's limit to be set and then to pass, or forever if the host let go
/// of the run without one.
async fn limit_passed(stopping: &mut watch::Receiver<Option<Instant>>) {
    let limit = stopping.wait_for(Option::is_some).await;
    let limit = limit.ok().and_then(|limit| *limit);
    sleep_or_never(limit).await;
}

/// A random wait of between half of `bound` and all of it.
pub(crate) fn jittered(bound: Duration) -> Duration {
    bound.mul_f64(fastrand::f64().mul_add(0.5, 0.5))
}

// ------------------------------------------------------------- the blocking step ---

/// Stands for the real store: adds the position of each row to the file.
fn store_batch(path: &Path, batch: &[Row]) -> io::Result<u64> {
    let positions = batch.iter().map(|row| format!("{}\n", row.position));
    let positions: Vec<_> = positions.collect();
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(positions.concat().as_bytes())?;
    Ok(u64::try_from(batch.len()).unwrap_or(u64::MAX))
}

// ------------------------------------------------------------- the lock ---

/// The root's lock, held until the file is dropped, or `None` if another holder has it.
pub(crate) fn try_lock(path: &Path) -> io::Result<Option<File>> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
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

// ------------------------------------------------------------- the push ---

/// The receiver's answer that confirms a file.
#[derive(Debug, Deserialize, PartialEq)]
pub(crate) struct Confirmation {
    pub(crate) confirmed: bool,
    pub(crate) run_id: Uuid,
    pub(crate) file: u64,
}

/// A client that takes no proxy from the environment, follows no redirect and keeps
/// no idle connection between files.
pub(crate) fn http_client(timeout: Duration) -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .pool_max_idle_per_host(0)
        .timeout(timeout)
        .build()
}

/// Integration: one whole push, from the closed file to the parsed answer.
pub(crate) async fn push(
    client: &reqwest::Client,
    url: &str,
    path: &Path,
) -> io::Result<(u16, Option<Confirmation>)> {
    let file = tokio::fs::read(path).await?;
    let answer = client
        .put(url)
        .header(reqwest::header::CONTENT_TYPE, CONTENT_TYPE)
        .body(file)
        .send()
        .await
        .map_err(io::Error::other)?;
    let status = answer.status().as_u16();
    let body = read_answer(answer).await.map_err(io::Error::other)?;
    Ok((status, serde_json::from_slice(&body).ok()))
}

/// Operation: reads chunks until the limit, and never the rest.
async fn read_answer(mut answer: reqwest::Response) -> reqwest::Result<Vec<u8>> {
    let mut body = Vec::new();
    while body.len() < ANSWER_LIMIT
        && let Some(chunk) = answer.chunk().await?
    {
        body.extend_from_slice(&chunk);
    }
    body.truncate(ANSWER_LIMIT);
    Ok(body)
}

#[cfg(test)]
#[path = "probe_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
