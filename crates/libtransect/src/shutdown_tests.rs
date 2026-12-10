//! Exercise the elapsed shutdown budget with a worker that cannot return yet.
use super::*;

use crate::{LogRecord, ProducerSettings};
use std::{
    fs::{self, File, TryLockError},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

struct BlockingSink {
    entered: mpsc::Sender<LogRecord>,
    release: Mutex<mpsc::Receiver<()>>,
}

impl LogSink for BlockingSink {
    fn record(&self, record: LogRecord) {
        self.entered.send(record).unwrap();
        // Closing the sender also releases the worker on an assertion failure.
        let _ = self.release.lock().unwrap().recv();
    }
}

fn wait_for_release(claim: &File) {
    let limit = Instant::now() + Duration::from_secs(2);
    loop {
        match claim.try_lock() {
            Ok(()) => return,
            Err(TryLockError::WouldBlock) if Instant::now() < limit => {
                thread::park_timeout(Duration::from_millis(1));
            }
            other => panic!("worker retained claim or claim IO failed: {other:?}"),
        }
    }
}

#[test]
fn end_times_out_but_the_worker_keeps_its_claim_until_it_stops() {
    let (entered, in_sink) = mpsc::channel();
    let (unblock, release) = mpsc::channel();
    let sink = Arc::new(BlockingSink {
        entered,
        release: Mutex::new(release),
    });
    let config = Config {
        shutdown_timeout: Duration::from_millis(20),
        ..Config::default()
    };
    let c = Confluence::with_sink(config, sink).unwrap();
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let settings = Production::new(&root, "http://localhost", ProducerSettings::new("deadline"));
    let table = c
        .declare(TableDefinition::time_series("ops", "tests", vec![]))
        .unwrap();
    let run = c.establish(&settings).unwrap();
    let claim = File::open(root.join(run.id()).join("claim")).unwrap();

    // Bypass host validation to make the real appender reject a batch with one
    // surplus value. The writer reaches the log sink before the shutdown clock starts.
    let malformed = StoredRow {
        table: Arc::clone(&table.definition),
        position: 0,
        observed_time: 0,
        tenant: None,
        values: vec![Some(Value::Boolean(true))],
    };
    let queue = lock(&c.0.active).clone().unwrap();
    assert_eq!(queue.offer(malformed, 1), WriteOutcome::Accepted);
    assert_eq!(
        in_sink.recv_timeout(Duration::from_secs(2)).unwrap().event,
        "transect.store.failed"
    );

    let (finished, ended) = mpsc::channel();
    let closer = thread::spawn(move || finished.send(run.end()).unwrap());
    let result = ended.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(matches!(result, Err(Error::ShutdownTimeout)));
    closer.join().unwrap();
    assert!(matches!(claim.try_lock(), Err(TryLockError::WouldBlock)));
    assert_eq!(
        c.get_client().write(&table, BTreeMap::new()),
        WriteOutcome::DiscardedNotEstablished
    );

    unblock.send(()).unwrap();
    wait_for_release(&claim);
    fs::remove_dir_all(root).unwrap();
}
