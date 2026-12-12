use super::*;
use crate::{
    Confluence, Producer, ProducerSettings, TableDefinition,
    store::{self, Store, StoredRow},
};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn store(claim: &Claim, number: i64, positions: &[i64]) {
    commit(claim, number, positions).close().unwrap();
}

fn commit(claim: &Claim, number: i64, positions: &[i64]) -> Store {
    let producer = Producer {
        service: "source".into(),
        host: None,
        pid: None,
        process: None,
        parent_run_id: None,
    };
    let table = Arc::new(TableDefinition::time_series("jobs", "events", vec![]));
    let mut db = Store::open(&claim.file(number), &claim.id, number, &producer).unwrap();
    let batch: Vec<_> = positions
        .iter()
        .map(|&position| StoredRow {
            table: table.clone(),
            position,
            observed_time: position,
            tenant: None,
            values: vec![],
        })
        .collect();
    db.write(&batch).unwrap();
    db
}

#[test]
fn discover_only_run_ids_and_canonical_regular_database_files() {
    let root = Root::new();
    let claim = Claim::create(&root.0).unwrap();
    fs::write(claim.file(1), [0; 4]).unwrap();
    fs::write(claim.file(1).with_added_extension("wal"), [0; 3]).unwrap();
    fs::write(claim.file(100_000_000), [0; 2]).unwrap();
    for name in [
        "00000000.duckdb",
        "1.duckdb",
        "000000001.duckdb",
        "other.sql",
    ] {
        fs::write(claim.path.join(name), [0; 9]).unwrap();
    }
    std::os::unix::fs::symlink(claim.file(1), claim.file(2)).unwrap();
    for name in ["other", "018efec7-182f-719a-309c-4a981ab4bda2"] {
        let unrelated = root.0.join(name);
        fs::create_dir(&unrelated).unwrap();
        fs::write(unrelated.join("00000001.duckdb"), [0; 9]).unwrap();
    }
    let alias = root.0.join(uuid::Uuid::now_v7().to_string());
    std::os::unix::fs::symlink(&claim.path, alias).unwrap();
    assert_eq!(files(&claim.path).unwrap(), [1, 100_000_000]);
    assert_eq!(root_bytes(&root.0), 9);
}

#[test]
fn inspected_sealed_file_counts_each_table_and_uses_highest_physical_position() {
    let root = Root::new();
    let claim = Claim::create(&root.0).unwrap();
    store(&claim, 5, &[3, 4, 12]);
    let rows = store::inspect_file(&claim.file(5)).unwrap();
    assert_eq!(rows.highest, 12);
    assert_eq!(rows.tables[&("jobs".into(), "events".into())], 3);
}

fn wait_until(done: impl Fn() -> bool) {
    let stop = Instant::now() + Duration::from_secs(3);
    while !done() {
        assert!(Instant::now() < stop);
        thread::yield_now();
    }
}

#[test]
fn finish_final_sweep_preserves_the_source_bytes_producer_and_run_id() {
    let root = Root::new();
    let marker = root.0.join(format!(".{}.gone", uuid::Uuid::now_v7()));
    fs::create_dir(&marker).unwrap();
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut settings = Production::new(
        &root.0,
        format!("http://{}", listener.local_addr().unwrap()),
        ProducerSettings::new("sweeper"),
    );
    settings.sweep = true;
    let c = Confluence::new(Config {
        sweep_interval: Duration::from_secs(3600),
        ..Config::default()
    })
    .unwrap();
    let run = c.establish(&settings).unwrap();
    wait_until(|| !marker.exists());
    let claim = Claim::create(&root.0).unwrap();
    store(&claim, 3, &[9]);
    let id = claim.id.clone();
    let source = fs::read(claim.file(3)).unwrap();
    let path = claim.path.clone();
    drop(claim);
    let receiver = thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&socket);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, format!("POST /v1/runs/{id}/files/3 HTTP/1.1\r\n"));
        loop {
            line.clear();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
        }
        let mut body = vec![0; source.len()];
        reader.read_exact(&mut body).unwrap();
        assert_eq!(body, source);
        let answer = serde_json::json!({"run_id": id, "file":3, "confirmed":true}).to_string();
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{answer}",
            answer.len()
        )
        .unwrap();
    });
    run.end().unwrap();
    receiver.join().unwrap();
    assert!(!path.exists());
    let diag = c.diagnostics().run.unwrap();
    assert_eq!(diag.confirmed_position, 0);
    assert!(diag.production.unwrap().last_push_at.is_some());
}

#[derive(Default)]
struct Logs(std::sync::Mutex<Vec<crate::LogRecord>>);
impl crate::LogSink for Logs {
    fn record(&self, record: crate::LogRecord) {
        self.0.lock().unwrap().push(record);
    }
}

#[test]
fn delete_swept_file_at_limit_oldest_run_first_and_pass_busy_and_live_locations() {
    let root = Root::new();
    let own = Arc::new(Claim::create(&root.0).unwrap());
    let m = Maintenance::new(own.clone(), true, true, Arc::default());
    let logs = Arc::new(Logs::default());
    let q = Queue::new(&Config::default(), own.id.clone(), false, logs.clone());
    let live = Claim::create(&root.0).unwrap();
    let other = Claim::create(&root.0).unwrap();
    store(&live, 1, &[1]);
    store(&other, 1, &[1]);
    let mut sources = [
        Claim::create(&root.0).unwrap(),
        Claim::create(&root.0).unwrap(),
    ];
    sources.sort_by(|a, b| a.id.cmp(&b.id));
    let [a, b] = sources;
    store(&a, 1, &[4]);
    store(&a, 2, &[8, 16]);
    store(&b, 1, &[9, 12, 44]);
    store(&b, 2, &[99]);
    let (aid, ap, bp) = (a.id.clone(), a.path.clone(), b.path.clone());
    let deleted_bytes = store::database_size(&a.file(2)) + store::database_size(&b.file(1));
    drop((a, b));
    scan(&m, &q, &root.0, u64::MAX);
    assert!(m.with_location(&aid, |f| f.begin(1).is_some()).unwrap());
    m.enforce_root(&q, &root.0, root_bytes(&root.0) - deleted_bytes);
    assert!(ap.join("00000001.duckdb").is_file());
    assert!(!ap.join("00000002.duckdb").exists());
    assert!(!bp.join("00000001.duckdb").exists());
    assert!(bp.join("00000002.duckdb").is_file());
    assert!(live.file(1).is_file());
    assert!(other.file(1).is_file());
    let snapshot = q.snapshot();
    assert_eq!(snapshot.production.unwrap().swept_rows_lost, 5);
    assert!(snapshot.tables.is_empty());
    check_swept_loss(&q, &logs, &aid);
}

fn check_swept_loss(q: &Queue, logs: &Logs, id: &str) {
    assert!(q.flush_logs(crate::queue::Shutdown::new(Duration::from_secs(1))));
    let records = logs.0.lock().unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].event, "transect.file.swept_loss");
    assert_eq!(records[0].fields["source_run_id"], id);
    assert_eq!(
        records[0].fields["tables"],
        serde_json::json!(["jobs.events"])
    );
    assert_eq!(records[0].fields["rows_lost"], 2);
}

#[test]
fn mark_unclosed_swept_file_unreadable_and_delete_empty_files_without_loss() {
    let root = Root::new();
    let own = Arc::new(Claim::create(&root.0).unwrap());
    let m = Maintenance::new(own.clone(), true, true, Arc::default());
    let logs = Arc::new(Logs::default());
    let q = Queue::new(&Config::default(), own.id.clone(), false, logs.clone());
    let abandoned = Claim::create(&root.0).unwrap();
    store(&abandoned, 1, &[]);
    fs::write(abandoned.file(2), b"torn database").unwrap();
    fs::write(abandoned.file(2).with_added_extension("wal"), b"incomplete").unwrap();
    fs::write(abandoned.path.join("unrecognized.txt"), b"leave me").unwrap();
    store(&abandoned, 3, &[5]);
    let path = abandoned.path.clone();
    drop(abandoned);
    scan(&m, &q, &root.0, u64::MAX);
    scan(&m, &q, &root.0, u64::MAX);
    assert!(!path.join("00000001.duckdb").exists());
    assert!(!path.join("00000002.duckdb.wal").exists());
    assert!(!path.join("00000002.duckdb").exists());
    assert!(path.join("00000003.duckdb").is_file());
    assert!(path.join("unrecognized.txt").is_file());
    let p = q.snapshot().production.unwrap();
    assert_eq!((p.unreadable_databases, p.swept_rows_lost), (1, 0));
    assert!(q.flush_logs(crate::queue::Shutdown::new(Duration::from_secs(1))));
    let records = logs.0.lock().unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].event, "transect.file.unreadable");
    assert_eq!(records[0].fields["file_number"], 2);
}

#[test]
fn a_foreign_spill_file_and_symlink_target_are_untouched() {
    let root = Root::new();
    let claim = Claim::create(&root.0).unwrap();
    let path = claim.file(1);
    fs::write(&path, [13; 8]).unwrap();
    let dir = path.with_added_extension("tmp");
    fs::create_dir(&dir).unwrap();
    let ours = dir.join("duckdb_temp_storage_DEFAULT-0.tmp");
    let foreign = dir.join("user data");
    fs::write(&ours, [1; 9]).unwrap();
    fs::write(&foreign, [2; 99]).unwrap();
    assert_eq!(store::database_size(&path), 17);
    store::remove_files(&path).unwrap();
    assert!(!ours.exists());
    assert_eq!(fs::read(&foreign).unwrap(), [2; 99]);
    let next = claim.file(2);
    fs::write(&next, [3; 4]).unwrap();
    std::os::unix::fs::symlink(&dir, next.with_added_extension("tmp")).unwrap();
    assert_eq!(store::database_size(&next), 4);
    assert_eq!(
        store::recover_file(&next).unwrap_err().kind(),
        std::io::ErrorKind::InvalidData
    );
    store::remove_files(&next).unwrap();
    assert!(foreign.exists());
}

#[test]
fn a_foreign_link_at_a_wal_path_survives_removal_of_an_unreadable_database() {
    let root = Root::new();
    let claim = Claim::create(&root.0).unwrap();
    let path = claim.file(1);
    let wal = path.with_added_extension("wal");
    let foreign = root.0.join("operator-notes");
    fs::write(&path, [3]).unwrap();
    fs::write(&foreign, b"keep").unwrap();
    std::os::unix::fs::symlink(&foreign, &wal).unwrap();
    assert!(store::recover_file(&path).is_err());
    store::remove_files(&path).unwrap();
    assert!(!path.exists());
    assert_eq!(fs::read_link(wal).unwrap(), foreign);
    assert_eq!(fs::read(foreign).unwrap(), b"keep");
}

#[test]
fn sweeper_recovers_open_file_after_the_writer_process_aborts() {
    use std::{env, os::unix::process::ExitStatusExt, process::Command};
    const CHILD: &str = "TRANSECT_SWEEP_CRASH_ROOT";
    if let Some(root) = env::var_os(CHILD) {
        let holder = Claim::create(Path::new(&root)).unwrap();
        let _open = commit(&holder, 1, &[8, 11]);
        std::process::abort();
    }
    let root = Root::new();
    let child = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "sweep::tests::sweeper_recovers_open_file_after_the_writer_process_aborts",
        ])
        .env(CHILD, &root.0)
        .current_dir(&root.0)
        .output()
        .unwrap();
    assert_eq!(child.status.signal(), Some(6));
    let (_, path) = directories(&root.0).unwrap().pop().unwrap();
    let file = path.join("00000001.duckdb");
    assert!(file.with_added_extension("wal").exists());
    let own = Arc::new(Claim::create(&root.0).unwrap());
    let q = Queue::new(
        &Config::default(),
        own.id.clone(),
        false,
        Arc::new(Logs::default()),
    );
    let m = Maintenance::new(own, true, true, Arc::default());
    scan(&m, &q, &root.0, u64::MAX);
    assert!(!file.with_added_extension("wal").exists());
    assert_eq!(store::inspect_file(&file).unwrap().highest, 11);
    let other = fs::File::open(path.join("claim")).unwrap();
    assert!(other.try_lock().is_err());
    drop(m);
    other.try_lock().unwrap();
}

#[test]
fn sweeper_claims_newly_released_location_on_the_next_interval() {
    let root = Root::new();
    let dead = Claim::create(&root.0).unwrap();
    let path = dead.path.clone();
    let marker = root.0.join(format!(".{}.new", uuid::Uuid::now_v7()));
    fs::create_dir(&marker).unwrap();
    let mut prod = Production::new(
        &root.0,
        "http://127.0.0.1/",
        ProducerSettings::new("sweeper"),
    );
    prod.sweep = true;
    prod.final_push = Some(false);
    let c = Confluence::new(Config {
        sweep_interval: Duration::from_millis(10),
        ..Config::default()
    })
    .unwrap();
    let guard = c.establish(&prod).unwrap();
    wait_until(|| !marker.exists());
    assert!(path.is_dir());
    drop(dead);
    wait_until(|| !path.exists());
    guard.end().unwrap();
}
