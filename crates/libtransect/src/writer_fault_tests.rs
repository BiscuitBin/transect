use crate::*;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn start(timeout: Duration, listener: Option<&TcpListener>) -> (Confluence, Run, Table, PathBuf) {
    let c = Confluence::new(Config {
        shutdown_timeout: timeout,
        ..Config::default()
    })
    .unwrap();
    start_on(c, listener)
}

fn start_on(c: Confluence, listener: Option<&TcpListener>) -> (Confluence, Run, Table, PathBuf) {
    let table = c
        .declare(TableDefinition::keyed_state(
            "ops",
            "states",
            vec![Column::new("k", ColumnType::Integer, true)],
            vec!["k".into()],
        ))
        .unwrap();
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let endpoint = listener.map_or_else(
        || "http://localhost".into(),
        |l| format!("http://{}", l.local_addr().unwrap()),
    );
    let mut p = Production::new(&root, endpoint, ProducerSettings::new("faults"));
    p.final_push = Some(listener.is_some());
    let run = c.establish(&p).unwrap();
    (c, run, table, root)
}

fn write(c: &Confluence, table: &Table) -> WriteOutcome {
    let row = WriteValues::Keyed {
        key: BTreeMap::from([("k".into(), Value::Integer(7))]),
        values: BTreeMap::new(),
    };
    c.get_client().write_with(table, row, None)
}

fn until(mut ready: impl FnMut() -> bool) {
    let stop = Instant::now() + Duration::from_secs(3);
    while !ready() {
        assert!(Instant::now() < stop, "timed out waiting for worker");
        std::thread::park_timeout(Duration::from_millis(1));
    }
}

fn gate(
    run: &Run,
    finish: impl FnOnce() -> io::Result<()> + Send + 'static,
) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
    let (reached, entered) = mpsc::channel();
    let (release, until_release) = mpsc::channel();
    run.faults.inject(move || {
        reached.send(()).unwrap();
        until_release.recv_timeout(Duration::from_secs(3)).unwrap();
        finish()
    });
    (entered, release)
}

#[test]
fn fail_batch_lose_row_to_store_failure_and_recover() {
    let (c, run, t, root) = start(Duration::from_secs(2), None);
    run.faults.inject(|| Err(io::Error::other("failed batch")));
    assert_eq!(write(&c, &t), WriteOutcome::Accepted);
    until(|| {
        c.diagnostics()
            .run
            .unwrap()
            .production
            .unwrap()
            .writer_status
            == WriterStatus::Failing
    });
    assert_eq!(write(&c, &t), WriteOutcome::Accepted);
    until(|| {
        c.diagnostics()
            .run
            .unwrap()
            .production
            .unwrap()
            .writer_status
            == WriterStatus::Running
    });
    let file = root.join(run.id()).join("00000001.duckdb");
    run.end().unwrap();
    let snapshot = c.diagnostics().run.unwrap();
    let c = snapshot.table("ops", "states").unwrap();
    assert_eq!(
        (c.accepted, c.stored, c.failures.lost_store_failed),
        (2, 1, 1)
    );
    assert_eq!(
        snapshot.production.unwrap().local_database_size,
        fs::metadata(file).unwrap().len()
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn data_writer_dies_unexpectedly_discards_later_writes_and_seals_its_file() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let (c, run, t, root) = start(Duration::from_millis(250), Some(&listener));
    assert_eq!(write(&c, &t), WriteOutcome::Accepted);
    until(|| c.diagnostics().run.unwrap().stored_position == 1);
    let (entered, release) = gate(&run, || panic!("storage panic"));
    assert_eq!(write(&c, &t), WriteOutcome::Accepted);
    entered.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(write(&c, &t), WriteOutcome::Accepted);
    release.send(()).unwrap();
    until(|| {
        c.diagnostics()
            .run
            .unwrap()
            .production
            .unwrap()
            .writer_status
            == WriterStatus::Stopped
    });
    assert_eq!(write(&c, &t), WriteOutcome::DiscardedWriterStopped);
    let file = root.join(run.id()).join("00000001.duckdb");
    until(|| !file.with_added_extension("wal").exists());
    // An ordinary transport failure leaves the sealed file, proving hand-over
    // remained available after the data writer stopped taking batches.
    drop(listener);
    assert!(matches!(run.end(), Err(Error::ShutdownTimeout)));
    assert_eq!(store::count_rows(&file).unwrap(), 1);
    let snapshot = c.diagnostics().run.unwrap();
    assert!(snapshot.production.as_ref().unwrap().push_failures >= 1);
    let counts = snapshot.table("ops", "states").unwrap();
    assert_eq!(
        (
            counts.accepted,
            counts.stored,
            counts.failures.lost_store_failed
        ),
        (3, 1, 2)
    );
    fs::remove_dir_all(root).unwrap();
}

struct Capture(mpsc::Sender<LogRecord>);

impl LogSink for Capture {
    fn record(&self, record: LogRecord) {
        self.0.send(record).unwrap();
    }
}

#[test]
fn final_seal_panic_reports_stopped_writer_and_end_returns_normally() {
    let (logs, received) = mpsc::channel();
    let c = Confluence::with_sink(Config::default(), std::sync::Arc::new(Capture(logs))).unwrap();
    let (c, run, t, root) = start_on(c, None);
    assert_eq!(write(&c, &t), WriteOutcome::Accepted);
    until(|| c.diagnostics().run.unwrap().stored_position == 1);
    let id = run.id().to_owned();
    run.faults.before_close(|_| panic!("close panic"));
    run.end().unwrap();
    let warning = received.try_recv().unwrap();
    assert_eq!(warning.event, "transect.writer.stopped");
    assert_eq!(warning.fields["source_run_id"], id);
    let snapshot = c.diagnostics().run.unwrap();
    let counts = snapshot.table("ops", "states").unwrap();
    assert_eq!((counts.stored, counts.failures.lost_store_failed), (1, 0));
    assert_eq!(
        snapshot.production.unwrap().writer_status,
        WriterStatus::Stopped
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn panics_in_both_batch_and_close_log_the_writer_stop_once() {
    let (logs, received) = mpsc::channel();
    let c = Confluence::with_sink(Config::default(), std::sync::Arc::new(Capture(logs))).unwrap();
    let (c, run, t, root) = start_on(c, None);
    run.faults.inject(|| panic!("store panic"));
    run.faults.before_close(|_| panic!("close panic"));
    assert_eq!(write(&c, &t), WriteOutcome::Accepted);
    run.end().unwrap();
    let stopped = received
        .try_iter()
        .filter(|record| record.event == "transect.writer.stopped")
        .count();
    assert_eq!(stopped, 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn batch_panic_counts_the_loss_and_end_returns_normally() {
    let (c, run, t, root) = start(Duration::from_secs(2), None);
    run.faults.inject(|| panic!("store panic"));
    assert_eq!(write(&c, &t), WriteOutcome::Accepted);
    run.end().unwrap();
    let snapshot = c.diagnostics().run.unwrap();
    assert_eq!(
        snapshot
            .table("ops", "states")
            .unwrap()
            .failures
            .lost_store_failed,
        1
    );
    assert_eq!(
        snapshot.production.unwrap().writer_status,
        WriterStatus::Stopped
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn stuck_batch_lands_late_replacing_its_keyed_slot() {
    late(true);
}

#[test]
fn stuck_batch_fails_late_preserving_the_earlier_keyed_slot() {
    late(false);
}

fn late(lands: bool) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let (c, run, t, root) = start(Duration::from_millis(25), Some(&listener));
    let location = root.join(run.id());
    let claim = File::open(location.join("claim")).unwrap();
    assert_eq!(write(&c, &t), WriteOutcome::Accepted);
    until(|| c.diagnostics().run.unwrap().stored_position == 1);
    let (entered, release) = gate(&run, move || {
        if lands {
            Ok(())
        } else {
            Err(io::Error::other("late failure"))
        }
    });
    assert_eq!(write(&c, &t), WriteOutcome::Accepted);
    entered.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(write(&c, &t), WriteOutcome::Accepted);
    assert!(matches!(run.end(), Err(Error::ShutdownTimeout)));
    let ended = c.diagnostics();
    let counters = ended.run.as_ref().unwrap().table("ops", "states").unwrap();
    assert_eq!(
        (
            counters.accepted,
            counters.stored,
            counters.failures.lost_shutdown
        ),
        (3, 1, 2)
    );
    assert!(matches!(
        claim.try_lock(),
        Err(fs::TryLockError::WouldBlock)
    ));
    release.send(()).unwrap();
    until(|| claim.try_lock().is_ok());
    assert_eq!(c.diagnostics(), ended);
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    let file = location.join("00000001.duckdb");
    assert_eq!(store::count_rows(&file).unwrap(), 1);
    let db = store::connection(&file, duckdb::AccessMode::ReadOnly).unwrap();
    let highest: i64 = db
        .query_row("SELECT _transect_position FROM ops.states", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(highest, if lands { 2 } else { 1 });
    drop(db);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn active_snapshot_reports_open_file_and_wal_before_first_batch_finishes() {
    let (c, run, t, root) = start(Duration::from_secs(2), None);
    let file = root.join(run.id()).join("00000001.duckdb");
    let (entered, release) = gate(&run, || Ok(()));
    assert_eq!(write(&c, &t), WriteOutcome::Accepted);
    entered.recv_timeout(Duration::from_secs(2)).unwrap();
    let snapshot = c.diagnostics().run.unwrap();
    assert_eq!(snapshot.table("ops", "states").unwrap().stored, 0);
    let size = fs::metadata(&file).unwrap().len()
        + fs::metadata(file.with_added_extension("wal"))
            .unwrap()
            .len();
    assert_eq!(snapshot.production.unwrap().local_database_size, size);
    assert!(size > 0);
    release.send(()).unwrap();
    run.end().unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn fail_close_open_file_detaches_it_and_final_push_recovers_under_claim() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let (c, run, t, root) = start(Duration::from_millis(250), Some(&listener));
    let location = root.join(run.id());
    let claim = File::open(location.join("claim")).unwrap();
    run.faults.before_close(move |db| {
        assert!(matches!(
            claim.try_lock(),
            Err(fs::TryLockError::WouldBlock)
        ));
        // DuckDB refuses CHECKPOINT while the connection has uncommitted writes.
        db.execute_batch("BEGIN TRANSACTION; CREATE TABLE pending_close (n BIGINT)")
            .unwrap();
    });
    assert_eq!(write(&c, &t), WriteOutcome::Accepted);
    drop(listener);
    assert!(matches!(run.end(), Err(Error::ShutdownTimeout)));
    let snapshot = c.diagnostics().run.unwrap();
    let prod = snapshot.production.unwrap();
    assert_eq!(prod.unreadable_databases, 0);
    assert!(prod.push_failures >= 1);
    assert_eq!(
        store::count_rows(&location.join("00000001.duckdb")).unwrap(),
        1
    );
    fs::remove_dir_all(root).unwrap();
}
