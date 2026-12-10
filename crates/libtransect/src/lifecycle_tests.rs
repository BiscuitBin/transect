//! Production run tests using the same entry points as the binding.
use super::*;
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::time::Duration;

#[test]
fn final_push_confirms_a_closed_layout_one_file() {
    confirm_final_push(false);
}

#[test]
fn final_push_recovers_and_confirms_committed_rows_after_a_close_panic() {
    confirm_final_push(true);
}

fn confirm_final_push(close_panics: bool) {
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let endpoint = format!("http://{}/collect/", listener.local_addr().unwrap());
    let c = Confluence::new(Config::default()).unwrap();
    let table = c
        .declare(TableDefinition::time_series(
            "jobs",
            "events",
            vec![Column::new("label", ColumnType::Text, true)],
        ))
        .unwrap();
    let mut prod = Production::new(&root, endpoint, ProducerSettings::new("tasks"));
    prod.sweep = true;
    let run = c.establish(&prod).unwrap();
    if close_panics {
        run.faults.before_close(|_| panic!("final seal"));
    }
    assert!(run.fake_records().is_none());
    let id = run.id().to_owned();
    let path = root.join(&id);
    assert!(path.join("claim").is_file());
    let receiver = std::thread::spawn(move || {
        confirm_received_file(&listener, &id);
    });
    assert_eq!(
        c.get_client().write(
            &table,
            BTreeMap::from([("label".into(), Value::Text("stored".into()))])
        ),
        WriteOutcome::Accepted
    );
    run.end().unwrap();
    receiver.join().unwrap();
    assert!(!path.exists());
    let snapshot = c.diagnostics().run.unwrap();
    let totals = snapshot.table("jobs", "events").unwrap();
    assert_eq!((totals.accepted, totals.stored, totals.purged), (1, 1, 1));
    assert_eq!(
        (
            snapshot.last_position,
            snapshot.stored_position,
            snapshot.confirmed_position
        ),
        (1, 1, 1)
    );
    let p = snapshot.production.unwrap();
    assert!(p.last_push_at.is_some());
    assert_eq!(
        (p.push_status, p.push_failures, p.local_database_size),
        (PushStatus::Ok, 0, 0)
    );
    fs::remove_dir(root).unwrap();
}

#[test]
fn discard_write_without_run_and_discard_write_through_closed_handle_in_rust() {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<Confluence>();
    let c = Confluence::new(Config::default()).unwrap();
    let mut client = c.get_client();
    let definition = TableDefinition::time_series("jobs", "events", vec![]);
    let table = c.declare(definition.clone()).unwrap();
    let other = Confluence::new(Config::default())
        .unwrap()
        .declare(definition.clone())
        .unwrap();
    assert_eq!(
        client.write(&table, BTreeMap::new()),
        WriteOutcome::DiscardedNotEstablished
    );
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let prod = Production::new(&root, "http://localhost/", ProducerSettings::new("worker"));
    let mut bad = prod.clone();
    bad.endpoint = "https://localhost/".into();
    assert!(matches!(c.establish(&bad), Err(Error::Endpoint(_))));
    let run = c.establish(&prod).unwrap();
    assert!(matches!(c.establish(&prod), Err(Error::AlreadyEstablished)));
    assert_eq!(
        client.write(&other, BTreeMap::new()),
        WriteOutcome::DiscardedForeignTable
    );
    assert_eq!(
        client.write(
            &table,
            BTreeMap::from([("unknown".into(), Value::Integer(1))])
        ),
        WriteOutcome::RejectedInvalid
    );
    let id = run.id().to_owned();
    drop(run);
    assert!(!root.join(&id).exists());
    let next = c.establish(&prod).unwrap();
    assert_ne!(next.id(), id);
    client.close();
    assert_eq!(
        client.write(&table, BTreeMap::new()),
        WriteOutcome::DiscardedClientClosed
    );
    next.end().unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
fn wrong_confirmation_keeps_file_and_releases_claim() {
    check_answer(false);
}

#[test]
fn refusal_deletes_file_and_logs_reason_and_rows_lost() {
    check_answer(true);
}

fn check_answer(refuse: bool) {
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut prod = Production::new(
        &root,
        format!("http://{}", listener.local_addr().unwrap()),
        ProducerSettings::new("sender"),
    );
    prod.final_push = Some(refuse);
    let sink = std::sync::Arc::new(Records::default());
    let c = Confluence::with_sink(
        Config {
            file_max_size: 1,
            ..Config::default()
        },
        sink.clone(),
    )
    .unwrap();
    let table = c
        .declare(TableDefinition::time_series("ops", "ticks", vec![]))
        .unwrap();
    let run = c.establish(&prod).unwrap();
    let location = root.join(run.id());
    let id = run.id().to_owned();
    let server = std::thread::spawn(move || {
        respond(&listener, &id, refuse);
    });
    assert_eq!(
        c.get_client().write(&table, BTreeMap::new()),
        WriteOutcome::Accepted
    );
    server.join().unwrap();
    if !refuse {
        let end = std::time::Instant::now() + Duration::from_secs(2);
        while c
            .diagnostics()
            .run
            .unwrap()
            .production
            .unwrap()
            .push_failures
            == 0
        {
            assert!(std::time::Instant::now() < end);
            std::thread::yield_now();
        }
    }
    run.end().unwrap();
    check_push_result(&c, &sink, &location, refuse);
    fs::remove_dir_all(root).unwrap();
}

fn check_push_result(c: &Confluence, sink: &Records, location: &std::path::Path, refuse: bool) {
    let records = sink.0.lock().unwrap();
    assert!(records.iter().all(|r| r.level == LogLevel::Warning));
    let snapshot = c.diagnostics().run.unwrap();
    let counters = snapshot.table("ops", "ticks").unwrap();
    assert_eq!(counters.stored, 1);
    assert_eq!(counters.failures.lost_after_store, u64::from(refuse));
    let prod = snapshot.production.unwrap();
    if refuse {
        assert_eq!((prod.push_status, prod.push_failures), (PushStatus::Ok, 0));
        assert_eq!(records.len(), 3);
        check_refusal_warning(location, &records);
    } else {
        assert_eq!(prod.push_status, PushStatus::Failing);
        assert!(prod.push_failures >= 1);
        assert_eq!(records.len(), 2);
        assert!(records.iter().all(|r| r.event == "transect.push.failed"));
        assert_eq!(records[0].fields["phase"], "onset");
        assert_eq!(records[1].fields["phase"], "total");
        assert_eq!(records[1].fields["count"], prod.push_failures);
        check_retained_file(location);
    }
}

fn check_refusal_warning(location: &std::path::Path, records: &[LogRecord]) {
    let record = records
        .iter()
        .find(|r| r.event == "transect.push.refused")
        .unwrap();
    assert!(!location.exists());
    assert_eq!(record.fields["file_number"], 1);
    assert_eq!(record.fields["rows_lost"], 1);
    assert_eq!(record.fields["reason"], "ß".repeat(200));
}

#[derive(Default)]
struct Records(std::sync::Mutex<Vec<LogRecord>>);
impl LogSink for Records {
    fn record(&self, r: LogRecord) {
        self.0.lock().unwrap().push(r);
    }
}

fn confirm_received_file(listener: &TcpListener, id: &str) {
    let mut socket = accept(listener);
    let body = read_post(&socket, &format!("/collect/v1/runs/{id}/files/1"));
    let received = std::env::temp_dir().join(format!("{id}.received.duckdb"));
    fs::write(&received, &body).unwrap();
    let db = duckdb::Connection::open(&received).unwrap();
    let row: (String,i64,String,String) = db.query_row(
        "SELECT _transect_run_id, _transect_position, _transect_attribution, label FROM jobs.events",
        [],
        |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)),
    ).unwrap();
    assert_eq!(
        row,
        (id.to_owned(), 1, "untenanted".into(), "stored".into())
    );
    let metadata: (i32, i64, String) = db.query_row(
        "SELECT layout_version, file_number, service FROM transect.file JOIN transect.producers USING (run_id)",
        [],
        |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
    ).unwrap();
    assert_eq!(metadata, (1, 1, "tasks".into()));
    drop(db);
    fs::remove_file(received).unwrap();
    let answer = serde_json::json!({"confirmed":true,"run_id":id,"file":1}).to_string();
    write!(
        socket,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{answer}",
        answer.len()
    )
    .unwrap();
}

fn read_post(socket: &std::net::TcpStream, path: &str) -> Vec<u8> {
    socket
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut reader = BufReader::new(socket);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert_eq!(line, format!("POST {path} HTTP/1.1\r\n"));
    let mut headers = BTreeMap::new();
    loop {
        line.clear();
        assert_ne!(reader.read_line(&mut line).unwrap(), 0);
        if line == "\r\n" {
            break;
        }
        let (k, v) = line.split_once(':').unwrap();
        headers.insert(k.to_ascii_lowercase(), v.trim().to_owned());
    }
    assert_eq!(
        headers["content-type"],
        "application/vnd.transect.duckdb; version=1"
    );
    assert_eq!(headers["connection"].to_ascii_lowercase(), "close");
    assert!(!headers.contains_key("expect"));
    let mut body = vec![0; headers["content-length"].parse().unwrap()];
    reader.read_exact(&mut body).unwrap();
    body
}
fn respond(listener: &TcpListener, id: &str, refuse: bool) {
    let mut socket = accept(listener);
    read_post(&socket, &format!("/v1/runs/{id}/files/1"));
    let (status, body) = if refuse {
        (
            "422 Unprocessable Content",
            serde_json::json!({"refused":true,"run_id":id,"file":1,"reason":"ß".repeat(201)}),
        )
    } else {
        (
            "200 OK",
            serde_json::json!({"confirmed":true,"run_id":"other","file":1}),
        )
    };
    let body = body.to_string();
    write!(
        socket,
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
}

fn accept(listener: &TcpListener) -> std::net::TcpStream {
    listener.set_nonblocking(true).unwrap();
    let start = std::time::Instant::now();
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).unwrap();
                return stream;
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    && start.elapsed() < Duration::from_secs(2) =>
            {
                std::thread::park_timeout(Duration::from_millis(1));
            }
            Err(e) => panic!("receiver did not accept a push: {e}"),
        }
    }
}

#[test]
fn ignore_late_confirmation_without_final_push_and_hold_claim_until_reply() {
    late_push(false, 200);
}

#[test]
fn ignore_late_refusal_after_shutdown_limit_expires() {
    late_push(true, 422);
}

#[test]
fn ignore_late_push_failure_after_shutdown_limit_expires() {
    late_push(true, 500);
}

fn late_push(final_push: bool, status: u16) {
    use std::{
        fs::{File, TryLockError},
        sync::mpsc,
        time::Instant,
    };
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut settings = Production::new(
        &root,
        format!("http://{}", listener.local_addr().unwrap()),
        ProducerSettings::new("late"),
    );
    settings.final_push = Some(final_push);
    let c = Confluence::new(Config {
        file_max_size: 1,
        shutdown_timeout: Duration::from_millis(50),
        ..Config::default()
    })
    .unwrap();
    let table = c
        .declare(TableDefinition::time_series("ops", "ticks", vec![]))
        .unwrap();
    let run = c.establish(&settings).unwrap();
    let id = run.id().to_owned();
    let path = root.join(&id);
    let claim = File::open(path.join("claim")).unwrap();
    let (posted, arrived) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let server = std::thread::spawn(move || delayed_answer(&listener, &id, status, &posted, &wait));
    assert_eq!(
        c.get_client().write(&table, RowValues::new()),
        WriteOutcome::Accepted
    );
    arrived.recv_timeout(Duration::from_secs(3)).unwrap();
    let result = run.end();
    if final_push {
        assert!(matches!(result, Err(Error::ShutdownTimeout)));
    } else {
        result.unwrap();
    }
    let frozen = c.diagnostics();
    assert!(matches!(claim.try_lock(), Err(TryLockError::WouldBlock)));
    release.send(()).unwrap();
    server.join().unwrap();
    let limit = Instant::now() + Duration::from_secs(2);
    while claim.try_lock().is_err() {
        assert!(Instant::now() < limit);
        std::thread::yield_now();
    }
    assert!(path.join("00000001.duckdb").exists());
    assert_eq!(c.diagnostics(), frozen);
    fs::remove_dir_all(root).unwrap();
}

fn delayed_answer(
    listener: &TcpListener,
    id: &str,
    status: u16,
    posted: &std::sync::mpsc::Sender<()>,
    wait: &std::sync::mpsc::Receiver<()>,
) {
    let mut socket = accept(listener);
    read_post(&socket, &format!("/v1/runs/{id}/files/1"));
    posted.send(()).unwrap();
    wait.recv_timeout(Duration::from_secs(2)).unwrap();
    let body =
        serde_json::json!({"confirmed":true,"refused":true,"reason":"late","run_id":id,"file":1});
    let _ = write!(
        socket,
        "HTTP/1.1 {status} Done\r\nContent-Length: {}\r\n\r\n{body}",
        body.to_string().len()
    );
}

#[path = "push_lifecycle_tests.rs"]
mod process;

fn check_retained_file(location: &std::path::Path) {
    let file = location.join("00000001.duckdb");
    assert_eq!(store::count_rows(&file).unwrap(), 1);
    assert!(!file.with_added_extension("wal").exists());
    fs::File::open(location.join("claim"))
        .unwrap()
        .try_lock()
        .unwrap();
}
