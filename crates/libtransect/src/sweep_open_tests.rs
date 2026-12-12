use super::*;
use crate::{Config, logging::Silent, queue::Shutdown, session::Session, store};
use std::{
    fs,
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};

#[test]
fn an_uninspected_swept_file_protects_newer_files_in_its_run_and_later_runs() {
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let own = Arc::new(Claim::create(&root).unwrap());
    let mut leftovers = [0, 1].map(|_| Arc::new(Claim::create(&root).unwrap()));
    leftovers.sort_by(|a, b| a.id.cmp(&b.id));
    let [older, newer] = leftovers;
    let m = Maintenance::new(own.clone(), true, true, Arc::default());
    let queue = Queue::new(&Config::default(), own.id.clone(), false, Arc::new(Silent));
    assert!(m.register(older.clone()));
    assert!(m.register(newer.clone()));
    fs::write(older.file(1), [1; 16]).unwrap();
    m.inspect_swept_using(&queue, &older, 1, |_| Err(io::Error::from_raw_os_error(24)));
    for (claim, number) in [(&older, 2), (&newer, 1)] {
        fs::write(claim.file(number), [2; 16]).unwrap();
        m.with_location(&claim.id, |files| {
            files.seal(
                number,
                FileRows {
                    tables: std::collections::BTreeMap::from([(
                        ("jobs".into(), "events".into()),
                        1,
                    )]),
                    highest: 1,
                },
            );
        })
        .unwrap();
    }
    m.enforce_root(&queue, &root, 0);
    assert!(older.file(1).exists());
    assert!(older.file(2).exists());
    assert!(newer.file(1).exists());
    assert_eq!(queue.snapshot().production.unwrap().swept_rows_lost, 0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn ignore_late_open_success_and_late_unreadable_hold_the_claim_until_the_worker_returns() {
    for succeeds in [false, true] {
        late_open(succeeds);
    }
}

fn late_open(succeeds: bool) {
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let own = Arc::new(Claim::create(&root).unwrap());
    let claim = Arc::new(Claim::create(&root).unwrap());
    let m = Maintenance::new(own.clone(), true, false, Arc::default());
    let session = Session::new(
        &Config::default(),
        Arc::new(Silent),
        own.id.clone(),
        Some(m.clone()),
    );
    let file = claim.file(1);
    fs::write(&file, b"unclosed").unwrap();
    assert!(m.register(Arc::clone(&claim)));
    let (started, opening) = mpsc::channel();
    let (unblock, paused) = mpsc::channel();
    let held = fs::File::open(claim.path.join("claim")).unwrap();
    let limit = Duration::from_secs(1);
    let reader = {
        let m = Arc::clone(&m);
        let session = Arc::clone(&session);
        thread::spawn(move || {
            m.inspect_swept_using(&session.queue, &claim, 1, |_| {
                started.send(()).unwrap();
                paused.recv_timeout(limit).unwrap();
                succeeds
                    .then(FileRows::default)
                    .ok_or_else(|| io::Error::other("torn"))
            });
        })
    };
    opening.recv_timeout(limit).unwrap();
    m.writer_finished(own);
    m.close(&session, Shutdown::new(limit)).unwrap();
    assert!(held.try_lock().is_err());
    let original = session.snapshot();
    unblock.send(()).unwrap();
    reader.join().unwrap();
    held.try_lock().unwrap();
    assert_eq!(session.snapshot(), original);
    assert!(file.exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn root_pressure_rechecks_when_a_concurrent_confirmation_reclaims_enough_space() {
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let own = Arc::new(Claim::create(&root).unwrap());
    let claim = Arc::new(Claim::create(&root).unwrap());
    let m = Maintenance::new(own.clone(), true, true, Arc::default());
    let queue = Queue::new(&Config::default(), own.id.clone(), false, Arc::new(Silent));
    assert!(m.register(claim.clone()));
    let rows = || FileRows {
        tables: std::collections::BTreeMap::from([(("jobs".into(), "events".into()), 1)]),
        highest: 1,
    };
    for n in [1, 2] {
        fs::write(claim.file(n), [7; 16]).unwrap();
        m.with_location(&claim.id, |files| files.seal(n, rows()))
            .unwrap();
    }
    let mut confirming = true;
    m.enforce_root_measuring(&queue, 16, || {
        let bytes = root_bytes(&root);
        if std::mem::take(&mut confirming) {
            m.with_location(&claim.id, |files| {
                let ctx = FileContext {
                    claim: &claim,
                    queue: &queue,
                    swept: true,
                };
                assert!(files.begin(1).is_some());
                files.answered(1, crate::push::Answer::Confirmed, &ctx);
                assert!(files.delete_finished(&ctx));
            })
            .unwrap();
        }
        bytes
    });
    assert!(claim.file(2).exists());
    assert_eq!(queue.snapshot().production.unwrap().swept_rows_lost, 0);

    // A frequent retry wake with no delete must still let pressure make progress.
    let mut samples = 0;
    m.enforce_root_measuring(&queue, 0, || {
        samples += 1;
        assert!(samples <= 2);
        m.with_location(&claim.id, |_| ());
        root_bytes(&root)
    });
    assert!(!claim.file(2).exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn transient_swept_inspection_error_keeps_file_for_retry() {
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let own = Arc::new(Claim::create(&root).unwrap());
    let claim = Arc::new(Claim::create(&root).unwrap());
    let m = Maintenance::new(own.clone(), true, true, Arc::default());
    let config = Config {
        retry_initial_wait: Duration::from_millis(1),
        ..Config::default()
    };
    let session = Session::new(&config, Arc::new(Silent), own.id.clone(), Some(m.clone()));
    let queue = &session.queue;
    let path = claim.file(1);
    drop(store::connection(&path, duckdb::AccessMode::ReadWrite).unwrap());
    let bytes = fs::read(&path).unwrap();
    assert!(m.register(claim.clone()));
    m.inspect_swept_using(queue, &claim, 1, |_| Err(io::Error::from_raw_os_error(24)));
    m.enforce_root(queue, &root, 0);
    assert_eq!(queue.snapshot().production.unwrap().unreadable_databases, 0);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(
        m.with_location(&claim.id, |files| files.ready()),
        Some(Some(1))
    );
    // A clean retry identifies the empty database. Sending it to the dead
    // endpoint would keep the run waiting until shutdown expired.
    m.writer_finished(own);
    m.after_scan(true, Duration::ZERO);
    let endpoint = crate::push::Endpoint::parse("http://127.0.0.1:1").unwrap();
    thread::scope(|scope| {
        scope.spawn(|| m.push_files(queue, &endpoint, &config));
        m.close(&session, Shutdown::new(Duration::from_secs(2)))
            .unwrap();
    });
    let snapshot = queue.snapshot().production.unwrap();
    assert_eq!(
        (snapshot.push_failures, snapshot.unreadable_databases),
        (1, 0)
    );
    assert!(!path.exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn initial_swept_inspection_finishes_while_closing_without_final_push() {
    for readable in [true, false] {
        let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
        let own = Arc::new(Claim::create(&root).unwrap());
        let claim = Arc::new(Claim::create(&root).unwrap());
        let m = Maintenance::new(own.clone(), true, false, Arc::default());
        let q = Queue::new(&Config::default(), own.id.clone(), false, Arc::new(Silent));
        assert!(m.register(claim.clone()));
        fs::write(claim.file(1), [7]).unwrap();
        m.inspect_swept_using(&q, &claim, 1, |_| {
            m.shutdown
                .set(Shutdown::new(Duration::from_secs(5)))
                .unwrap();
            if readable {
                Ok(FileRows {
                    tables: std::collections::BTreeMap::from([(
                        ("jobs".into(), "events".into()),
                        3,
                    )]),
                    highest: 3,
                })
            } else {
                Err(file_error::invalid("unreadable"))
            }
        });
        assert_eq!(
            q.snapshot().production.unwrap().unreadable_databases,
            u64::from(!readable)
        );
        assert_eq!(
            lock(&m.state).locations[&claim.id].files.ready(),
            readable.then_some(1)
        );
        assert!(claim.file(1).exists());
        fs::remove_dir_all(root).unwrap();
    }
}
