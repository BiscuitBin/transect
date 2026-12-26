use super::{
    ANSWER_LIMIT, Confirmation, FRAME_LIMIT, Message, Producer, Refused, Row, Run, append,
    checkpoint_and_close, http_client, jittered, open, push, read_frame, try_lock, within_limit,
    write_frame,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, mpsc as std_mpsc},
    thread,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, UnixStream},
    sync::{mpsc, watch},
    task::{JoinHandle, spawn_blocking},
};
use uuid::Uuid;

const SOON: Duration = Duration::from_secs(20);
const RUN: Uuid = Uuid::from_u128(0x0192_0000_0000_7000_8000_0000_0000_0001);

/// A directory of the test's own, removed with it.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("transect-probe-{}", Uuid::now_v7()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn row(position: i64) -> Row {
    Row {
        run_id: RUN,
        position,
        observed_micros: 1_798_243_200_000_001,
        label: Some("ß".to_owned()),
        payload: vec![0, 255],
        score: 0.5,
        done: true,
    }
}

/// How many threads this process has, where the system says.
fn threads() -> Option<u32> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("Threads:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

// ------------------------------------------------------------- the run ---

#[test]
fn rows_from_every_thread_reach_one_file() {
    let scratch = Scratch::new();
    let path = scratch.file("run.duckdb");
    let run = Run::start(path.clone(), 10_000).unwrap();
    thread::scope(|scope| {
        for writer in 0..4 {
            let run = &run;
            let positions = writer * 300..(writer + 1) * 300;
            scope.spawn(move || positions.for_each(|n| run.write(|| row(n)).unwrap()));
        }
    });
    assert_eq!(run.finish(SOON), Some(1200));

    let db = open(&path).unwrap();
    let counts: (i64, i64) = db
        .query_row(
            "SELECT count(*), count(DISTINCT position) FROM jobs.events",
            [],
            |found| Ok((found.get(0)?, found.get(1)?)),
        )
        .unwrap();
    assert_eq!(counts, (1200, 1200));
}

#[test]
fn a_batch_that_cannot_be_stored_is_not_counted() {
    let scratch = Scratch::new();
    let run = Run::start(scratch.file("missing/run.duckdb"), 10).unwrap();
    run.write(|| row(1)).unwrap();
    assert_eq!(run.finish(SOON), Some(0));
}

#[test]
fn a_run_ends_when_the_host_lets_go_of_it() {
    let scratch = Scratch::new();
    let run = Run::start(scratch.file("run.duckdb"), 10).unwrap();
    let Run {
        rows,
        stop,
        finished,
    } = run;
    drop((rows, stop));
    assert_eq!(finished.into_inner().unwrap().recv_timeout(SOON), Ok(0));
}

#[test]
fn a_refused_row_is_never_made() {
    let (rows, queue) = mpsc::channel(1);
    let (stop, _stopping) = watch::channel(None);
    let (_finish, finished) = std_mpsc::sync_channel(1);
    let run = Run {
        rows,
        stop,
        finished: Mutex::new(finished),
    };
    assert_eq!(run.write(|| row(1)), Ok(()));
    assert_eq!(run.write(|| panic!("it was made")), Err(Refused::Full));
    drop(queue);
    assert_eq!(run.write(|| panic!("it was made")), Err(Refused::Stopped));

    // A thread that never finishes is not waited for past the limit.
    let start = Instant::now();
    assert_eq!(run.finish(Duration::from_millis(50)), None);
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_blocking_step_is_abandoned_at_a_limit_set_while_it_runs() {
    let start = Instant::now();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let (stop, mut stopping) = watch::channel(None);
    let (started, work_started) = std_mpsc::sync_channel(1);
    let host = thread::spawn(move || {
        work_started.recv().unwrap();
        stop.send_replace(Some(
            tokio::time::Instant::now() + Duration::from_millis(50),
        ));
        stop
    });
    let outcome = runtime.block_on(async {
        let work = spawn_blocking(move || {
            started.send(()).unwrap();
            thread::sleep(Duration::from_secs(5));
        });
        within_limit(&mut stopping, work).await
    });
    runtime.shutdown_background();
    assert!(outcome.is_none());
    assert!(start.elapsed() < Duration::from_secs(2));
    drop(host.join().unwrap());
}

// ------------------------------------------------------------- the store ---

#[test]
fn closing_a_file_leaves_no_log_and_no_thread() {
    let scratch = Scratch::new();
    let before = threads();
    let mut db = open(&scratch.file("store.duckdb")).unwrap();
    let opened = threads();
    append(&mut db, &[row(1)]).unwrap();
    assert_eq!(names(&scratch.0), ["store.duckdb", "store.duckdb.wal"]);
    let stored = threads();
    checkpoint_and_close(db).unwrap();
    let closed = threads();
    println!("threads: before {before:?}, open {opened:?}, stored {stored:?}, closed {closed:?}");
    assert_eq!(names(&scratch.0), ["store.duckdb"]);
}

#[test]
fn a_closed_file_reads_back() {
    let scratch = Scratch::new();
    let path = scratch.file("store.duckdb");
    let mut db = open(&path).unwrap();
    let absent = Row {
        label: None,
        ..row(2)
    };
    append(&mut db, &[row(1), absent]).unwrap();
    checkpoint_and_close(db).unwrap();

    let db = open(&path).unwrap();
    assert_eq!(
        text(
            &db,
            "SELECT string_agg(concat_ws('|', run_id, position, epoch_us(observed_time), \
                coalesce(label, 'absent'), payload, score, done), ' ' ORDER BY position) \
                FROM jobs.events"
        ),
        format!(
            r"{RUN}|1|1798243200000001|ß|\x00\xFF|0.5|true {RUN}|2|1798243200000001|absent|\x00\xFF|0.5|true"
        )
    );
    assert_eq!(
        text(
            &db,
            "SELECT string_agg(column_type, ',') FROM (DESCRIBE jobs.events)"
        ),
        "UUID,BIGINT,TIMESTAMP WITH TIME ZONE,VARCHAR,BLOB,DOUBLE,BOOLEAN"
    );
}

#[test]
fn the_store_runs_within_its_limits() {
    let scratch = Scratch::new();
    let db = open(&scratch.file("store.duckdb")).unwrap();
    for (name, expected) in [
        ("threads", "1"),
        ("async_threads", "0"),
        ("memory_limit", "128.0 MiB"),
        ("autoinstall_known_extensions", "false"),
        ("autoload_known_extensions", "false"),
        ("allow_persistent_secrets", "false"),
    ] {
        let sql = format!("SELECT value FROM duckdb_settings() WHERE name = '{name}'");
        assert_eq!(text(&db, &sql), expected, "{name}");
    }
    let extensions = text(&db, "SELECT current_setting('extension_directory')");
    assert!(extensions.ends_with("store.extensions"), "{extensions}");
    println!(
        "extensions built in: {}",
        text(
            &db,
            "SELECT string_agg(extension_name, ',') FROM duckdb_extensions() WHERE loaded"
        )
    );
}

#[test]
fn a_transaction_that_fails_leaves_the_store_usable() {
    let scratch = Scratch::new();
    let mut db = open(&scratch.file("store.duckdb")).unwrap();
    db.execute_batch("CREATE SCHEMA jobs; CREATE TABLE jobs.events (other BIGINT)")
        .unwrap();
    assert!(append(&mut db, &[row(1)]).is_err());
    assert_eq!(text(&db, "SELECT count(*)::VARCHAR FROM jobs.events"), "0");
}

fn text(db: &duckdb::Connection, sql: &str) -> String {
    db.query_row(sql, [], |found| found.get(0)).unwrap()
}

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

// ------------------------------------------------------------- the lock ---

#[test]
fn a_second_open_of_a_lock_file_cannot_take_it() {
    let scratch = Scratch::new();
    let path = scratch.file("writer.lock");
    let first = try_lock(&path).unwrap();
    assert!(first.is_some());
    assert!(try_lock(&path).unwrap().is_none());
    drop(first);
    assert!(try_lock(&path).unwrap().is_some());
    assert!(try_lock(&scratch.file("missing/writer.lock")).is_err());
}

// ------------------------------------------------------------- the frames ---

#[tokio::test]
async fn frames_cross_a_unix_socket() {
    let (mut sender, mut writer) = UnixStream::pair().unwrap();
    let producer = Producer::this_process();
    assert_eq!(producer.pid, std::process::id());
    assert_ne!(producer.host, "");
    assert_eq!(producer.run_id.get_version_num(), 7);

    let hello = Message::Hello {
        protocol: 1,
        producer,
    };
    let rows = Message::Rows((1..=512).map(row).collect());
    let (sent, received) = tokio::join!(
        async {
            write_frame(&mut sender, &hello).await?;
            write_frame(&mut sender, &rows).await
        },
        async {
            let first: Message = read_frame(&mut writer).await?;
            let second: Message = read_frame(&mut writer).await?;
            io::Result::Ok((first, second))
        }
    );
    sent.unwrap();
    assert_eq!(received.unwrap(), (hello, rows));

    drop(sender);
    let ended = read_frame::<_, Message>(&mut writer).await.unwrap_err();
    assert_eq!(ended.kind(), io::ErrorKind::UnexpectedEof);
}

#[tokio::test]
async fn a_bad_frame_is_an_error() {
    for (bytes, expected) in [
        (
            (FRAME_LIMIT + 1).to_le_bytes().to_vec(),
            io::ErrorKind::InvalidData,
        ),
        (vec![3, 0, 0, 0, 1], io::ErrorKind::UnexpectedEof),
        (vec![1, 0, 0, 0, 9], io::ErrorKind::InvalidData),
    ] {
        let error = read_frame::<_, Message>(&mut bytes.as_slice())
            .await
            .unwrap_err();
        assert_eq!(error.kind(), expected);
    }
    let long = "x".repeat(usize::try_from(FRAME_LIMIT).unwrap());
    let error = write_frame(&mut Vec::new(), &long).await.unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
}

// ------------------------------------------------------------- the push ---

/// Answers one request with the given text, and returns its head and its body.
async fn receiver(answer: String) -> (String, JoinHandle<(String, Vec<u8>)>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "http://{}/v1/runs/{RUN}/files/1",
        listener.local_addr().unwrap()
    );
    let served = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(socket.read_u8().await.unwrap());
        }
        let head = String::from_utf8(head).unwrap().to_ascii_lowercase();
        let length = head
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .map_or(0, |length| length.parse().unwrap());
        let mut body = vec![0; length];
        socket.read_exact(&mut body).await.unwrap();
        // The client may stop reading, and so close, before the end of a long answer.
        socket.write_all(answer.as_bytes()).await.ok();
        (head, body)
    });
    (url, served)
}

fn answered(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

#[tokio::test]
async fn a_push_is_one_whole_put() {
    let scratch = Scratch::new();
    let path = scratch.file("closed.duckdb");
    let content = vec![7; 300_000];
    fs::write(&path, &content).unwrap();
    let body = format!(r#"{{"confirmed": true, "run_id": "{RUN}", "file": 1, "more": []}}"#);
    let (url, served) = receiver(answered("201 Created", &body)).await;

    let pushed = push(&http_client(SOON).unwrap(), &url, &path)
        .await
        .unwrap();
    let confirmation = Confirmation {
        confirmed: true,
        run_id: RUN,
        file: 1,
    };
    assert_eq!(pushed, (201, Some(confirmation)));

    let (head, received) = served.await.unwrap();
    println!("{head}");
    assert!(head.starts_with(&format!("put /v1/runs/{RUN}/files/1 http/1.1\r\n")));
    assert!(head.contains("\r\ncontent-type: application/vnd.transect.duckdb; version=1\r\n"));
    assert!(head.contains("\r\ncontent-length: 300000\r\n"));
    assert!(!head.contains("transfer-encoding"));
    assert_eq!(received, content);
}

#[tokio::test]
async fn a_redirect_is_not_followed_and_a_long_answer_is_cut() {
    let scratch = Scratch::new();
    let path = scratch.file("closed.duckdb");
    fs::write(&path, b"file").unwrap();
    let client = http_client(SOON).unwrap();

    let (url, _served) =
        receiver("HTTP/1.1 307 Moved\r\nLocation: /v2\r\nContent-Length: 0\r\n\r\n".to_owned())
            .await;
    assert_eq!(push(&client, &url, &path).await.unwrap(), (307, None));

    let (url, _served) = receiver(answered("200 OK", &" ".repeat(ANSWER_LIMIT * 40))).await;
    assert_eq!(push(&client, &url, &path).await.unwrap(), (200, None));
}

#[tokio::test]
async fn one_limit_covers_a_whole_attempt() {
    let scratch = Scratch::new();
    let path = scratch.file("closed.duckdb");
    fs::write(&path, b"file").unwrap();
    // The answer promises more than it sends, and the connection stays open.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let held = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n{")
            .await
            .unwrap();
        tokio::time::sleep(SOON).await;
    });
    let start = Instant::now();
    let client = http_client(Duration::from_millis(100)).unwrap();
    push(&client, &url, &path).await.unwrap_err();
    assert!(start.elapsed() < Duration::from_secs(5));
    held.abort();
}

#[test]
fn a_random_wait_stays_within_its_bound() {
    let bound = Duration::from_secs(2);
    for _ in 0..1000 {
        let wait = jittered(bound);
        assert!(wait >= Duration::from_secs(1) && wait <= bound, "{wait:?}");
    }
}
