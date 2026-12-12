use super::*;
use crate::{Confluence, ProducerSettings, TableDefinition, WriteOutcome};
use std::{collections::BTreeMap, fs, time::Duration};

#[test]
fn age_begins_on_first_success_and_spreads_independently_for_each_file() {
    let mut clock = Rotation::default();
    let first = Instant::now();
    let max_age = Duration::from_secs(10);
    assert_eq!(clock.at, None);
    clock.stored(first, max_age, || 0.0);
    assert_eq!(clock.at, Some(first + Duration::from_secs(8)));
    clock.stored(first + Duration::from_secs(2), max_age, || 1.0);
    assert_eq!(clock.at, Some(first + Duration::from_secs(8)));
    let mut next = Rotation::default();
    next.stored(first, max_age, || 1.0);
    assert_eq!(next.at, Some(first + Duration::from_secs(12)));
    let mut enormous = Rotation::default();
    enormous.stored(first, Duration::MAX, || 1.0);
    assert_eq!(enormous.at, None);
}

fn start(config: Config) -> (Confluence, crate::Run, crate::Table, std::path::PathBuf) {
    start_at(config, "http://127.0.0.1:1")
}

fn start_at(
    config: Config,
    endpoint: &str,
) -> (Confluence, crate::Run, crate::Table, std::path::PathBuf) {
    let c = Confluence::new(config).unwrap();
    let table = c
        .declare(TableDefinition::time_series("jobs", "ticks", vec![]))
        .unwrap();
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let mut p = Production::new(&root, endpoint, ProducerSettings::new("rotation"));
    p.final_push = Some(false);
    p.sweep = false;
    let run = c.establish(&p).unwrap();
    (c, run, table, root)
}

fn until(mut done: impl FnMut() -> bool) {
    let stop = Instant::now() + Duration::from_secs(3);
    while !done() {
        assert!(Instant::now() < stop);
        std::thread::yield_now();
    }
}

#[test]
fn real_file_bytes_rotate_number_and_position_increase_across_files() {
    let (c, run, table, root) = start(Config {
        file_max_size: 1,
        ..Config::default()
    });
    let path = root.join(run.id());
    for number in 1..=3 {
        assert_eq!(
            c.get_client().write(&table, BTreeMap::new()),
            WriteOutcome::Accepted
        );
        let file = path.join(format!("{number:08}.duckdb"));
        until(|| {
            file.exists()
                && c.diagnostics().run.unwrap().stored_position == number
                && !file.with_added_extension("wal").exists()
        });
    }
    run.end().unwrap();
    for number in 1..=3i64 {
        let db = store::connection(
            &path.join(format!("{number:08}.duckdb")),
            duckdb::AccessMode::ReadOnly,
        )
        .unwrap();
        let row: (i64, i64) = db
            .query_row(
                "SELECT file_number, _transect_position FROM transect.file, jobs.ticks",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(row, (number, number));
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn over_run_limit_closes_only_open_file_and_counts_lost_rows() {
    let (c, run, table, root) = start(Config {
        run_disk_limit: 1,
        ..Config::default()
    });
    let file = root.join(run.id()).join("00000001.duckdb");
    assert_eq!(
        c.get_client().write(&table, BTreeMap::new()),
        WriteOutcome::Accepted
    );
    until(|| {
        c.diagnostics()
            .run
            .unwrap()
            .table("jobs", "ticks")
            .unwrap()
            .failures
            .lost_after_store
            == 1
    });
    assert!(!file.exists());
    run.end().unwrap();
    assert_eq!(
        c.diagnostics()
            .run
            .unwrap()
            .production
            .unwrap()
            .local_database_size,
        0
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn file_rotates_by_age_while_no_new_batch_is_arriving() {
    let (c, run, table, root) = start(Config {
        file_max_age: Duration::from_millis(5),
        ..Config::default()
    });
    let file = root.join(run.id()).join("00000001.duckdb");
    assert_eq!(
        c.get_client().write(&table, BTreeMap::new()),
        WriteOutcome::Accepted
    );
    until(|| {
        file.exists()
            && c.diagnostics().run.unwrap().stored_position == 1
            && !file.with_added_extension("wal").exists()
    });
    assert_eq!(
        c.get_client().write(&table, BTreeMap::new()),
        WriteOutcome::Accepted
    );
    run.end().unwrap();
    assert_eq!(store::count_rows(&file).unwrap(), 1);
    assert_eq!(
        store::count_rows(&file.with_file_name("00000002.duckdb")).unwrap(),
        1
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn failed_open_does_not_strand_the_file_number_or_later_rows() {
    check_failed_open(|_, path| fs::write(path, b"not a database").unwrap());
}

#[test]
fn failed_initialization_removes_the_empty_file_without_a_push_failure() {
    check_failed_open(|run, path| {
        let path = path.to_owned();
        run.faults.after_open(move || {
            assert!(path.is_file());
            Err(io::ErrorKind::StorageFull.into())
        });
    });
}

fn check_failed_open(setup: impl FnOnce(&crate::Run, &std::path::Path)) {
    let (c, run, table, root) = start(Config::default());
    let location = root.join(run.id());
    let broken = location.join("00000001.duckdb");
    setup(&run, &broken);
    assert_eq!(
        c.get_client().write(&table, BTreeMap::new()),
        WriteOutcome::Accepted
    );
    until(|| {
        c.diagnostics()
            .run
            .unwrap()
            .table("jobs", "ticks")
            .unwrap()
            .failures
            .lost_store_failed
            == 1
    });
    assert_eq!(
        c.get_client().write(&table, BTreeMap::new()),
        WriteOutcome::Accepted
    );
    run.end().unwrap();
    let diagnostics = c.diagnostics().run.unwrap().production.unwrap();
    assert_eq!(diagnostics.unreadable_databases, 0);
    assert_eq!(diagnostics.push_failures, 0);
    assert!(!broken.exists());
    assert!(!broken.with_added_extension("wal").exists());
    assert_eq!(
        store::count_rows(&location.join("00000002.duckdb")).unwrap(),
        1
    );
    fs::remove_dir_all(root).unwrap();
}

fn sealed_file_size() -> u64 {
    let (c, run, table, root) = start(Config::default());
    let path = root.join(run.id()).join("00000001.duckdb");
    assert_eq!(
        c.get_client().write(&table, BTreeMap::new()),
        WriteOutcome::Accepted
    );
    run.end().unwrap();
    let bytes = fs::metadata(path).unwrap().len();
    fs::remove_dir_all(root).unwrap();
    bytes
}

#[test]
fn run_disk_pressure_passes_over_an_ongoing_push_while_writes_continue() {
    use std::net::TcpListener;
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let size = sealed_file_size();
    let config = Config {
        file_max_size: 1,
        run_disk_limit: size + size.checked_div(2).unwrap(),
        ..Config::default()
    };
    let (c, run, table, root) = start_at(
        config,
        &format!("http://{}", listener.local_addr().unwrap()),
    );
    let path = root.join(run.id());
    let first = path.join("00000001.duckdb");
    let claim = fs::File::open(path.join("claim")).unwrap();
    let write = || c.get_client().write(&table, BTreeMap::new());
    assert_eq!(write(), WriteOutcome::Accepted);
    let mut peer = None;
    until(|| {
        peer = listener.accept().ok();
        peer.is_some()
    });
    for n in [2, 3] {
        assert_eq!(write(), WriteOutcome::Accepted);
        until(|| {
            c.diagnostics()
                .run
                .unwrap()
                .table("jobs", "ticks")
                .unwrap()
                .failures
                .lost_after_store
                == n - 1
        });
        assert!(first.is_file());
        assert!(!path.join(format!("{n:08}.duckdb")).exists());
    }
    run.end().unwrap();
    drop(peer);
    until(|| claim.try_lock().is_ok());
    let snapshot = c.diagnostics().run.unwrap();
    let counts = snapshot.table("jobs", "ticks").unwrap();
    assert_eq!(
        (
            counts.stored,
            counts.failures.lost_after_store,
            counts.purged
        ),
        (3, 2, 0)
    );
    assert_eq!(store::count_rows(&first).unwrap(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn default_batch_holds_eight_mib_of_values_or_one_larger_row() {
    const MIB: usize = 1024 * 1024;
    let config = Config {
        max_row_size: 9 * MIB,
        ..Config::default()
    };
    let queue = Queue::new(
        &config,
        "run".into(),
        false,
        Arc::new(crate::logging::Silent),
    );
    let table = Arc::new(TableDefinition::time_series(
        "jobs",
        "chunks",
        vec![crate::Column::new("data", crate::ColumnType::Bytes, true)],
    ));
    for size in [4 * MIB, 4 * MIB, 1, 9 * MIB, 1] {
        let data = crate::Value::Bytes(vec![0; size]);
        let bytes = data.size_bytes();
        let row = StoredRow {
            table: Arc::clone(&table),
            position: 0,
            observed_time: 0,
            tenant: None,
            values: vec![Some(data)],
        };
        assert_eq!(queue.offer(row, bytes, false), WriteOutcome::Accepted);
    }
    for (rows, bytes) in [(2, 8 * MIB), (1, 1), (1, 9 * MIB), (1, 1)] {
        let batch = queue.batch();
        assert_eq!(batch.len(), rows);
        let actual = batch
            .iter()
            .flat_map(|r| r.values.iter().flatten())
            .map(crate::Value::size_bytes)
            .sum::<usize>();
        assert_eq!(actual, bytes);
        queue.complete(true);
    }
}

#[test]
fn empty_open_file_stays_open_even_with_tiny_age_and_size_limits() {
    let (c, run, table, root) = start(Config {
        file_max_age: Duration::from_nanos(1),
        file_max_size: 1,
        ..Config::default()
    });
    let first = root.join(run.id()).join("00000001.duckdb");
    run.faults
        .inject(|| Err(io::Error::other("fail before storing")));
    assert_eq!(
        c.get_client().write(&table, BTreeMap::new()),
        WriteOutcome::Accepted
    );
    until(|| {
        c.diagnostics()
            .run
            .unwrap()
            .production
            .unwrap()
            .writer_status
            == crate::WriterStatus::Failing
    });
    assert!(first.with_added_extension("wal").is_file());
    assert_eq!(
        c.get_client().write(&table, BTreeMap::new()),
        WriteOutcome::Accepted
    );
    run.end().unwrap();
    assert_eq!(store::count_rows(&first).unwrap(), 1);
    assert!(!first.with_file_name("00000002.duckdb").exists());
    fs::remove_dir_all(root).unwrap();
}

fn recovery_fixture() -> (Writer, Arc<Maintenance>, Queue, std::path::PathBuf) {
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let cfg = Config::default();
    let settings = Production::new(&root, "http://localhost", ProducerSettings::new("seal"));
    let writer = Writer::new(&settings, cfg).unwrap();
    let claim = &writer.claim;
    let manifest = Maintenance::new(Arc::clone(claim), false, true, Arc::default());
    let queue = Queue::new(
        &cfg,
        claim.id.clone(),
        false,
        Arc::new(crate::logging::Silent),
    );
    (writer, manifest, queue, root)
}

#[test]
fn transient_recovery_failure_preserves_the_database_and_wal_for_retry() {
    let (writer, manifest, queue, root) = recovery_fixture();
    let file = writer.claim.file(1);
    let wal = file.with_added_extension("wal");
    fs::write(&file, b"database bytes").unwrap();
    fs::write(&wal, b"committed bytes").unwrap();
    let work = Work {
        queue: &queue,
        maintenance: &manifest,
    };
    writer.publish(
        &work,
        1,
        store::FileRows::default(),
        Err(io::Error::from_raw_os_error(24)),
    );
    assert_eq!(fs::read(&file).unwrap(), b"database bytes");
    assert_eq!(fs::read(&wal).unwrap(), b"committed bytes");
    assert_eq!(queue.snapshot().production.unwrap().unreadable_databases, 0);
    assert_eq!(
        manifest.with_location(&writer.claim.id, |files| files.ready()),
        Some(Some(1))
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn run_limit_evicts_the_oldest_file_awaiting_recovery_using_its_stored_counts() {
    let (mut writer, manifest, queue, root) = recovery_fixture();
    let first = writer.claim.file(1);
    let second = writer.claim.file(2);
    fs::write(&first, b"old database").unwrap();
    fs::write(&second, b"new").unwrap();
    queue.open_table(&TableDefinition::time_series("jobs", "ticks", vec![]));
    let work = Work {
        queue: &queue,
        maintenance: &manifest,
    };
    let rows = |count, highest| store::FileRows {
        tables: BTreeMap::from([(("jobs".into(), "ticks".into()), count)]),
        highest,
    };
    writer.publish(&work, 1, rows(3, 3), Err(io::Error::other("unrecognised")));
    writer.publish(&work, 2, rows(1, 4), Ok(()));
    writer.config.run_disk_limit = 3;
    assert!(!writer.needs_space(&work));
    assert!(!first.exists());
    assert_eq!(fs::read(second).unwrap(), b"new");
    assert_eq!(
        queue
            .snapshot()
            .table("jobs", "ticks")
            .unwrap()
            .failures
            .lost_after_store,
        3
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn failed_recovery_of_an_empty_file_counts_it_unreadable_and_removes_it() {
    let (writer, manifest, queue, root) = recovery_fixture();
    let file = writer.claim.file(1);
    fs::write(&file, b"incomplete").unwrap();
    let work = Work {
        queue: &queue,
        maintenance: &manifest,
    };
    writer.publish(
        &work,
        1,
        store::FileRows::default(),
        Err(store::inspect_file(&file).unwrap_err()),
    );
    assert!(!file.exists());
    let snapshot = queue.snapshot();
    assert_eq!(snapshot.production.unwrap().unreadable_databases, 1);
    assert!(snapshot.tables.is_empty());
    fs::remove_dir_all(root).unwrap();
}
