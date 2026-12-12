use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

/// Severity supplied to the host's logger.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum LogLevel {
    /// A failure or loss requiring attention.
    Warning,
}

/// A structured record for the host's logging facility.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct LogRecord {
    /// Host logging level.
    pub level: LogLevel,
    /// Stable event identifier.
    pub event: &'static str,
    /// Human-readable description.
    pub message: String,
    /// Event attributes. Counts and file numbers remain numeric.
    pub fields: BTreeMap<String, serde_json::Value>,
}

/// Receives core log records. Implementations used by a language binding
/// should enqueue the record for its own thread to emit.
pub trait LogSink: Send + Sync {
    /// Accept an owned record. Called without a client or queue lock.
    fn record(&self, record: LogRecord);
}

pub(crate) struct Silent;
impl LogSink for Silent {
    fn record(&self, _record: LogRecord) {}
}

// A sink may call the core again or block indefinitely. Submitting while the
// accounting lock is held orders onset and total without calling host code.
// Runs which emit no warnings do not start a delivery thread.
pub(crate) struct LogDispatcher {
    sink: Arc<dyn LogSink>,
    delivery: OnceLock<Delivery>,
}

impl LogDispatcher {
    pub(crate) const fn new(sink: Arc<dyn LogSink>) -> Self {
        Self {
            sink,
            delivery: OnceLock::new(),
        }
    }

    pub(crate) fn enqueue(&self, records: impl IntoIterator<Item = LogRecord>) {
        let delivery = self.delivery.get_or_init(Delivery::new);
        if let Some(sender) = crate::queue::lock(&delivery.sender).as_ref() {
            for record in records {
                let _ = sender.send(record);
            }
        }
    }

    pub(crate) fn start(&self) {
        if let Some(delivery) = self.delivery.get() {
            delivery.start(&self.sink);
        }
    }

    #[cfg(test)]
    pub(crate) fn before_spawn(
        &self,
        hook: impl Fn() -> std::io::Result<()> + Send + Sync + 'static,
    ) {
        self.delivery.get_or_init(|| Delivery {
            before_spawn: Some(Box::new(hook)),
            ..Delivery::new()
        });
    }

    // The queue is sealed before flush. Closing the sender lets the worker
    // exit even while the confluence retains the last run's diagnostics.
    pub(crate) fn flush(&self, timeout: Duration) -> bool {
        let start = Instant::now();
        let Some(delivery) = self.delivery.get() else {
            return true;
        };
        crate::queue::lock(&delivery.sender).take();
        delivery.start(&self.sink) && delivery.done.wait(timeout.saturating_sub(start.elapsed()))
    }
}

struct Delivery {
    sender: Mutex<Option<mpsc::Sender<LogRecord>>>,
    receiver: Arc<Mutex<mpsc::Receiver<LogRecord>>>,
    started: Mutex<bool>,
    done: Arc<Completion>,
    #[cfg(test)]
    before_spawn: Option<Box<dyn Fn() -> std::io::Result<()> + Send + Sync>>,
}

impl Delivery {
    fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            sender: Mutex::new(Some(sender)),
            receiver: Arc::new(Mutex::new(receiver)),
            started: Mutex::new(false),
            done: Arc::default(),
            #[cfg(test)]
            before_spawn: None,
        }
    }

    fn start(&self, sink: &Arc<dyn LogSink>) -> bool {
        // A flush racing the first spawn must see its actual result.
        let mut started = crate::queue::lock(&self.started);
        if *started {
            return true;
        }
        // Keep the inbox if the OS cannot start a thread. The next record or
        // shutdown flush tries again with all queued records still in order.
        *started = self.spawn(sink).is_ok();
        *started
    }

    fn spawn(&self, sink: &Arc<dyn LogSink>) -> std::io::Result<std::thread::JoinHandle<()>> {
        #[cfg(test)]
        if let Some(hook) = &self.before_spawn {
            hook()?;
        }
        let inbox = Arc::clone(&self.receiver);
        let sink = Arc::clone(sink);
        let done = Arc::clone(&self.done);
        std::thread::Builder::new()
            .name("transect-log".into())
            .spawn(move || {
                deliver(&inbox, sink.as_ref());
                done.finish();
            })
    }
}

fn deliver(inbox: &Mutex<mpsc::Receiver<LogRecord>>, sink: &dyn LogSink) {
    for record in crate::queue::lock(inbox).iter() {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sink.record(record)));
    }
}

#[derive(Default)]
struct Completion {
    drained: Mutex<bool>,
    changed: Condvar,
}
impl Completion {
    fn finish(&self) {
        *crate::queue::lock(&self.drained) = true;
        self.changed.notify_all();
    }
    fn wait(&self, timeout: Duration) -> bool {
        let (done, _) = self
            .changed
            .wait_timeout_while(crate::queue::lock(&self.drained), timeout, |done| !*done)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *done
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;
    struct Blocking {
        seen: mpsc::Sender<LogRecord>,
        read: Mutex<mpsc::Receiver<()>>,
    }
    impl LogSink for Blocking {
        fn record(&self, record: LogRecord) {
            self.seen.send(record).unwrap();
            let _ = self
                .read
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(2));
        }
    }

    fn blocking_sink() -> (Arc<Blocking>, mpsc::Receiver<LogRecord>, mpsc::Sender<()>) {
        let (go, read) = mpsc::channel();
        let (seen, got) = mpsc::channel();
        (
            Arc::new(Blocking {
                seen,
                read: Mutex::new(read),
            }),
            got,
            go,
        )
    }

    #[test]
    fn failed_log_thread_start_returns_without_spending_the_shutdown_budget() {
        let logger = LogDispatcher::new(Arc::new(Silent));
        logger.before_spawn(|| Err(std::io::ErrorKind::WouldBlock.into()));
        logger.enqueue([LogRecord {
            level: LogLevel::Warning,
            event: "test.onset",
            message: "onset".into(),
            fields: BTreeMap::new(),
        }]);
        logger.start();
        let start = Instant::now();
        assert!(!logger.flush(Duration::from_secs(1)));
        assert!(start.elapsed() < Duration::from_millis(250));
    }

    #[test]
    fn a_blocked_sink_preserves_order_and_cannot_hold_the_shutdown_deadline() {
        let (sink, got, release) = blocking_sink();
        let logger = LogDispatcher::new(sink);
        logger.enqueue(["onset", "total"].map(|m| LogRecord {
            level: LogLevel::Warning,
            event: "test",
            message: m.into(),
            fields: BTreeMap::new(),
        }));
        logger.start();
        assert_eq!(
            got.recv_timeout(Duration::from_secs(2)).unwrap().message,
            "onset"
        );
        assert!(!logger.flush(Duration::ZERO));
        release.send(()).unwrap();
        assert_eq!(
            got.recv_timeout(Duration::from_secs(2)).unwrap().message,
            "total"
        );
        release.send(()).unwrap();
        assert!(logger.flush(Duration::from_secs(2)));
    }

    #[test]
    fn an_unresponsive_sink_allows_more_writes_and_run_end_respects_its_budget() {
        use crate::{Config, Confluence, Error, TableDefinition, WriteOutcome, WriteValues};
        let (sink, got, release) = blocking_sink();
        let config = Config {
            shutdown_timeout: Duration::from_millis(20),
            ..Config::default()
        };
        let c = Confluence::with_sink(config, sink).unwrap();
        let table = c
            .declare(TableDefinition::time_series("jobs", "tasks", vec![]))
            .unwrap();
        let client = c.get_client();
        let run = c.establish_fake(None).unwrap();
        let reject = || client.write_with(&table, WriteValues::Invalid, None);
        assert_eq!(reject(), WriteOutcome::RejectedInvalid);
        let onset = got.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(onset.event, "transect.loss.onset");
        assert_eq!(reject(), WriteOutcome::RejectedInvalid);
        let (send, outcome) = mpsc::channel();
        let worker = std::thread::spawn(move || send.send(run.end()).unwrap());
        assert!(matches!(
            outcome.recv_timeout(Duration::from_secs(1)).unwrap(),
            Err(Error::ShutdownTimeout)
        ));
        worker.join().unwrap();
        let finished = c.diagnostics();
        release.send(()).unwrap();
        let total = got.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(total.event, "transect.loss.total");
        assert_eq!(total.fields["count"], 2);
        release.send(()).unwrap();
        assert_eq!(c.diagnostics(), finished);
    }
}
