use super::{accept, read_post};
use crate::{push_line::Line, *};
use std::{
    fs,
    io::Write,
    net::{TcpListener, TcpStream},
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

fn start(root: &Path, listener: &TcpListener, line: Arc<Line>) -> (Confluence, Run, Table) {
    let config = Config {
        file_max_size: 1,
        retry_initial_wait: Duration::from_millis(1),
        retry_max_wait: Duration::from_millis(3),
        ..Config::default()
    };
    let confluence = Confluence::new(config).unwrap();
    let table = confluence
        .declare(TableDefinition::time_series("jobs", "ticks", vec![]))
        .unwrap();
    let mut settings = Production::new(
        root,
        format!("http://{}", listener.local_addr().unwrap()),
        ProducerSettings::new("service"),
    );
    settings.final_push = Some(true);
    let run = confluence.establish_on(&settings, || line).unwrap();
    (confluence, run, table)
}

fn write(c: &Confluence, table: &Table) {
    assert_eq!(
        c.get_client().write(table, RowValues::new()),
        WriteOutcome::Accepted
    );
}

fn reply(mut socket: TcpStream, id: &str, number: u64, status: u16) {
    let body = serde_json::json!({"run_id":id,"file":number,"confirmed":true}).to_string();
    write!(
        socket,
        "HTTP/1.1 {status} Done\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
}

fn take(listener: &TcpListener, id: &str, n: u64) -> (TcpStream, Vec<u8>) {
    let socket = accept(listener);
    let body = read_post(&socket, &format!("/v1/runs/{id}/files/{n}"));
    (socket, body)
}

#[test]
fn two_confluences_share_one_push_and_retry_in_claim_order_during_final_push() {
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let line = Arc::default();
    let (a, arun, at) = start(&root, &listener, Arc::clone(&line));
    let (b, brun, bt) = start(&root, &listener, line);
    let aid = arun.id().to_owned();
    write(&a, &at);
    let (first, sent) = take(&listener, &aid, 1);
    write(&a, &at);
    write(&b, &bt);
    let m = brun.session.maintenance.as_ref().unwrap();
    let end = Instant::now() + Duration::from_secs(2);
    while m.with_location(brun.id(), |f| f.ready()).flatten() != Some(1) {
        assert!(Instant::now() < end);
        thread::yield_now();
    }
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    let draining = arun.session.clone();
    let final_push = thread::spawn(move || arun.end());
    while !draining.queue.closing() {
        assert!(Instant::now() < end);
        thread::yield_now();
    }
    reply(first, &aid, 1, 500);
    let (other, _) = take(&listener, brun.id(), 1);
    reply(other, brun.id(), 1, 200);
    let (retry, repeated) = take(&listener, &aid, 1);
    assert_eq!(sent, repeated);
    reply(retry, &aid, 1, 200);
    let (second, _) = take(&listener, &aid, 2);
    reply(second, &aid, 2, 200);
    final_push.join().unwrap().unwrap();
    brun.end().unwrap();
    let snapshot = a.diagnostics().run.unwrap();
    assert_eq!(snapshot.confirmed_position, 2);
    assert_eq!(snapshot.table("jobs", "ticks").unwrap().purged, 2);
    let prod = snapshot.production.unwrap();
    assert_eq!((prod.push_failures, prod.push_status), (1, PushStatus::Ok));
    assert!(prod.last_push_at.is_some());
    assert_eq!(
        b.diagnostics()
            .run
            .unwrap()
            .production
            .unwrap()
            .push_failures,
        0
    );
    fs::remove_dir(root).unwrap();
}

#[test]
fn fail_delete_file_allows_later_stores_and_reports_the_total_at_end() {
    let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
    let receiver = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let sink = Arc::new(super::Records::default());
    let config = Config {
        file_max_size: 1,
        sweep_interval: Duration::from_millis(5),
        ..Config::default()
    };
    let c = Confluence::with_sink(config, sink.clone()).unwrap();
    let table = c
        .declare(TableDefinition::time_series("jobs", "ticks", vec![]))
        .unwrap();
    let mut settings = Production::new(
        &root,
        format!("http://{}", receiver.local_addr().unwrap()),
        ProducerSettings::new("service"),
    );
    settings.final_push = Some(true);
    let run = c.establish(&settings).unwrap();
    write(&c, &table);
    let (socket, _) = take(&receiver, run.id(), 1);
    let file = root.join(run.id()).join("00000001.duckdb");
    let obstruction = file.with_added_extension("wal");
    fs::create_dir(&obstruction).unwrap();
    reply(socket, run.id(), 1, 200);
    let until = Instant::now() + Duration::from_secs(2);
    while sink.0.lock().unwrap().is_empty() {
        assert!(Instant::now() < until);
        thread::yield_now();
    }
    write(&c, &table);
    let (second, _) = take(&receiver, run.id(), 2);
    assert!(file.exists());
    assert_eq!(
        c.diagnostics()
            .run
            .unwrap()
            .table("jobs", "ticks")
            .unwrap()
            .purged,
        0
    );
    fs::remove_dir(obstruction).unwrap();
    reply(second, run.id(), 2, 200);
    while file.exists() {
        assert!(Instant::now() < until);
        thread::yield_now();
    }
    run.end().unwrap();
    assert_eq!(
        c.diagnostics()
            .run
            .unwrap()
            .table("jobs", "ticks")
            .unwrap()
            .purged,
        2
    );
    check_delete_warnings(&sink);
    fs::remove_dir(root).unwrap();
}

fn check_delete_warnings(sink: &super::Records) {
    let logs = sink.0.lock().unwrap();
    assert_eq!(logs.len(), 2);
    assert!(
        logs.iter()
            .all(|r| r.level == LogLevel::Warning && r.event == "transect.delete.failed")
    );
    assert_eq!(logs[0].fields["phase"], "onset");
    assert_eq!(logs[1].fields["phase"], "total");
    assert!(logs[1].fields["count"].as_u64().unwrap() >= 1);
}
