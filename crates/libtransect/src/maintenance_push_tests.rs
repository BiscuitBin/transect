use super::*;
use crate::{logging::Silent, queue::Shutdown, store::FileRows};
use std::{collections::BTreeMap, fs};

struct LogChannel(std::sync::mpsc::Sender<crate::LogRecord>);

impl crate::LogSink for LogChannel {
    fn record(&self, record: crate::LogRecord) {
        self.0.send(record).unwrap();
    }
}

fn attempt(m: &Maintenance) -> Attempt {
    let Work::Send(attempt) = m.next_push() else {
        panic!("expected a file in the push line")
    };
    attempt
}

#[test]
fn transient_local_push_failure_preserves_committed_rows_until_retry_confirms() {
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let own = Arc::new(Claim::create(&root).unwrap());
    let m = Maintenance::new(own.clone(), false, true, Arc::default());
    let cfg = Config::default();
    let q = Queue::new(&cfg, own.id.clone(), false, Arc::new(Silent));
    let table = Arc::new(crate::TableDefinition::time_series(
        "jobs",
        "events",
        vec![],
    ));
    q.open_table(&table);
    let path = own.file(1);
    let source = root.join("source.duckdb");
    let producer = crate::ProducerSettings::new("jobs").resolve().unwrap();
    let mut db = store::Store::open(&source, &own.id, 1, &producer).unwrap();
    db.write(&[store::StoredRow {
        table,
        position: 7,
        observed_time: 42,
        tenant: None,
        values: vec![],
    }])
    .unwrap();
    let rows = db.inventory();
    fs::copy(&source, &path).unwrap();
    fs::copy(
        source.with_added_extension("wal"),
        path.with_added_extension("wal"),
    )
    .unwrap();
    db.close().unwrap();
    let emfile = || io::Error::from_raw_os_error(24);
    m.with_location(&own.id, |files| files.defer(1, Some(rows), emfile()));
    let no_push = |_: &PushFile| panic!("a file awaiting WAL recovery was sent");
    attempt(&m).run(&m, &q, &cfg, no_push);
    m.line.end_wait();
    attempt(&m).run(&m, &q, &cfg, no_push);
    assert!(!path.with_added_extension("wal").exists());
    assert_eq!(store::count_rows(&path).unwrap(), 1);
    let bytes = fs::read(&path).unwrap();
    attempt(&m).run(&m, &q, &cfg, |_| Err(file_error::local(emfile())));
    let snapshot = q.snapshot();
    let p = snapshot.production.as_ref().unwrap();
    assert_eq!((p.push_failures, p.unreadable_databases), (2, 0));
    assert_eq!(
        snapshot
            .table("jobs", "events")
            .unwrap()
            .failures
            .lost_after_store,
        0
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
    m.line.end_wait();
    attempt(&m).run(&m, &q, &cfg, |_| Ok(Answer::Confirmed));
    let snapshot = q.snapshot();
    assert_eq!(snapshot.confirmed_position, 7);
    assert_eq!(snapshot.table("jobs", "events").unwrap().purged, 1);
    assert!(!path.exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn mark_closed_file_unreadable_is_disabled_while_closing_without_final_push() {
    for swept in [false, true] {
        let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
        let own = Arc::new(Claim::create(&root).unwrap());
        let m = Maintenance::new(own.clone(), swept, false, Arc::default());
        let (sink, logs) = std::sync::mpsc::channel();
        let queue = Queue::new(
            &Config::default(),
            own.id.clone(),
            false,
            Arc::new(LogChannel(sink)),
        );
        queue.open_table(&crate::TableDefinition::time_series(
            "jobs",
            "events",
            vec![],
        ));
        let claim = if swept {
            let other = Arc::new(Claim::create(&root).unwrap());
            assert!(m.register(other.clone()));
            other
        } else {
            own
        };
        m.with_location(&claim.id, |files| {
            files.seal(
                1,
                FileRows {
                    tables: BTreeMap::from([(("jobs".into(), "events".into()), 1)]),
                    highest: 1,
                },
            );
        });
        let attempt = attempt(&m);
        let limit = Duration::from_secs(5);
        let error = attempt
            .file
            .send(&Endpoint::parse("http://127.0.0.1:1").unwrap(), limit)
            .unwrap_err();
        assert!(file_error::unreadable(&error));
        fs::write(claim.file(1), b"retained").unwrap();
        m.shutdown.set(Shutdown::new(limit)).unwrap();
        let before = queue.snapshot();
        m.answer(
            &mut lock(&m.state),
            &queue,
            &attempt.file,
            Err(Failure::Push(error)),
        );
        assert_eq!(queue.snapshot(), before);
        assert!(queue.flush_logs(Shutdown::new(limit)));
        assert!(logs.try_recv().is_err());
        assert_eq!(fs::read(claim.file(1)).unwrap(), b"retained");
        assert_eq!(lock(&m.state).locations[&claim.id].files.ready(), Some(1));
        fs::remove_dir_all(root).unwrap();
    }
}

struct OpenFixture {
    root: std::path::PathBuf,
    claim: Arc<Claim>,
    maintenance: Arc<Maintenance>,
    queue: Queue,
    config: Config,
}

impl OpenFixture {
    fn new(swept: bool) -> Self {
        let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
        let own = Arc::new(Claim::create(&root).unwrap());
        let maintenance = Maintenance::new(own.clone(), swept, false, Arc::default());
        let config = Config::default();
        let queue = Queue::new(&config, own.id.clone(), false, Arc::new(Silent));
        let claim = if swept {
            let other = Arc::new(Claim::create(&root).unwrap());
            assert!(maintenance.register(other.clone()));
            other
        } else {
            own
        };
        fs::write(claim.file(1), b"pending").unwrap();
        Self {
            root,
            claim,
            maintenance,
            queue,
            config,
        }
    }

    fn defer(&self, rows: Option<FileRows>, error: io::Error) {
        self.maintenance
            .with_location(&self.claim.id, |files| files.defer(1, rows, error))
            .unwrap();
        attempt(&self.maintenance).run(&self.maintenance, &self.queue, &self.config, |_| {
            panic!("deferred file sent")
        });
        self.maintenance.line.end_wait();
    }

    fn answer(&self, answer: Result<Outcome, Failure>) -> LineAction {
        let attempt = attempt(&self.maintenance);
        let mut state = lock(&self.maintenance.state);
        self.maintenance
            .answer(&mut state, &self.queue, &attempt.file, answer)
    }

    fn counts(&self) -> (u64, u64) {
        let production = self.queue.snapshot().production.unwrap();
        (production.push_failures, production.unreadable_databases)
    }
}

impl Drop for OpenFixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

#[test]
fn independent_fixtures_can_push_while_another_has_a_request_in_flight() {
    let own = OpenFixture::new(false);
    let swept = OpenFixture::new(true);
    for fixture in [&own, &swept] {
        fixture
            .maintenance
            .with_location(&fixture.claim.id, |files| {
                files.seal(
                    1,
                    FileRows {
                        tables: BTreeMap::from([(("jobs".into(), "events".into()), 1)]),
                        highest: 1,
                    },
                );
            });
    }
    let _first = attempt(&own.maintenance);
    let _second = attempt(&swept.maintenance);
}

#[test]
fn unrecognised_open_errors_need_both_the_count_and_the_age_to_mark_unreadable() {
    for age_first in [false, true] {
        let f = OpenFixture::new(true);
        let unknown = || io::Error::other("unrecognised");
        f.defer(None, unknown());
        let default = OpenCheck::now();
        assert_eq!(
            (default.attempts, default.age),
            (5, Duration::from_secs(600))
        );
        let fail = |seconds| {
            Failure::Open(
                unknown(),
                OpenCheck {
                    now: default.now + Duration::from_secs(seconds),
                    ..default
                },
            )
        };
        // Deferral was attempt one. Even after ten minutes, four attempts are insufficient.
        let seconds = if age_first { 600 } else { 0 };
        for _ in 2..=4 {
            assert_eq!(f.answer(Err(fail(seconds))), LineAction::Backoff);
        }
        if !age_first {
            // Five attempts before ten minutes still leave the file queued.
            assert_eq!(f.answer(Err(fail(0))), LineAction::Backoff);
        }
        let retries = if age_first { 4 } else { 5 };
        assert_eq!(f.counts(), (retries, 0));
        assert!(f.claim.file(1).exists());
        assert_eq!(f.answer(Err(fail(600))), LineAction::Release);
        assert_eq!(f.counts(), (retries, 1));
        assert!(!f.claim.file(1).exists());
    }
}

#[test]
fn shortages_and_transfer_failures_never_exhaust_the_open_retry_bound() {
    for error in [
        || io::Error::from_raw_os_error(24),
        || io::Error::other("IO Error: Could not get working directory!"),
    ] {
        let f = OpenFixture::new(true);
        f.defer(None, error());
        let check = OpenCheck {
            attempts: 2,
            age: Duration::from_secs(1),
            now: Instant::now() + Duration::from_secs(30),
        };
        for _ in 0..6 {
            assert_eq!(
                f.answer(Err(Failure::Open(error(), check))),
                LineAction::Backoff
            );
        }
        assert_eq!(
            f.answer(Err(Failure::Open(io::Error::other("first unknown"), check))),
            LineAction::Backoff
        );
        assert_eq!(
            f.answer(Ok(Outcome::Recovered(Some(FileRows {
                tables: BTreeMap::from([(("jobs".into(), "events".into()), 1)]),
                highest: 1,
            })))),
            LineAction::Release
        );
        for _ in 0..6 {
            assert_eq!(
                f.answer(Err(Failure::Push(io::Error::other(
                    "unrecognised transfer error"
                )))),
                LineAction::Backoff
            );
        }
        assert_eq!(f.counts(), (14, 0));
        assert!(f.claim.file(1).exists());
    }
}

#[test]
fn finish_opening_sealed_file_applies_an_in_flight_recovery_while_closing() {
    let f = OpenFixture::new(false);
    f.defer(Some(FileRows::default()), io::Error::from_raw_os_error(24));
    let a = attempt(&f.maintenance);
    assert!(matches!(a.next, Ok(Next::Recover)));
    f.maintenance
        .shutdown
        .set(Shutdown::new(Duration::from_secs(5)))
        .unwrap();
    let before = f.queue.snapshot();
    f.maintenance.answer(
        &mut lock(&f.maintenance.state),
        &f.queue,
        &a.file,
        Ok(Outcome::Recovered(None)),
    );
    assert!(!f.claim.file(1).exists());
    assert_eq!(f.queue.snapshot(), before);
}

#[test]
fn mark_file_unreadable_applies_an_in_flight_inspection_while_closing() {
    let f = OpenFixture::new(true);
    f.defer(None, io::Error::from_raw_os_error(24));
    let a = attempt(&f.maintenance);
    assert!(matches!(a.next, Ok(Next::Inspect)));
    f.maintenance
        .shutdown
        .set(Shutdown::new(Duration::from_secs(5)))
        .unwrap();
    f.maintenance.answer(
        &mut lock(&f.maintenance.state),
        &f.queue,
        &a.file,
        Err(Failure::opening(file_error::invalid("unreadable"))),
    );
    assert_eq!(f.counts(), (1, 1));
    // A closing run with final push off cannot delete from a swept claim.
    assert!(f.claim.file(1).exists());
}
