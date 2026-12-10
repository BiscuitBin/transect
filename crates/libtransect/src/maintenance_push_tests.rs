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
    let m = Maintenance::new(own.clone(), false, true);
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
    push_line::end_wait();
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
    push_line::end_wait();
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
        let m = Maintenance::new(own.clone(), swept, false);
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
        m.answer(&queue, &attempt.file, Err(error));
        assert_eq!(queue.snapshot(), before);
        assert!(queue.flush_logs(Shutdown::new(limit)));
        assert!(logs.try_recv().is_err());
        assert_eq!(fs::read(claim.file(1)).unwrap(), b"retained");
        assert_eq!(lock(&m.state).locations[&claim.id].files.ready(), Some(1));
        fs::remove_dir_all(root).unwrap();
    }
}
