//! What the tests of several modules share.

use crate::{
    Attribution, TableDefinition, Value,
    counts::{RunCounts, TableCounts},
    producer::ProducerInfo,
    queue::Row,
    sync::lock,
};
use duckdb::{AccessMode, Config, Connection};
use std::{
    env,
    fs::{self, File},
    io::{self, BufRead, BufReader, Write as _},
    net::{TcpListener, TcpStream},
    os::unix::process::ExitStatusExt as _,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};
use uuid::Uuid;

/// Makes a call that must not wait, in a thread of its own: one that hangs fails the
/// test instead of holding it up for ever.
pub(crate) fn in_time<T: Send + 'static>(call: impl FnOnce() -> T + Send + 'static) -> T {
    let (answer, answered) = mpsc::channel();
    thread::spawn(move || answer.send(call()));
    answered.recv_timeout(Duration::from_secs(10)).unwrap()
}

/// The run of the writer in most tests, and another.
pub(crate) const RUN: Uuid = Uuid::from_u128(0x0192_f3a1_7c2e_7b10_9a41_5d2f_8e6c_0b17);
pub(crate) const OTHER: Uuid = Uuid::from_u128(0x0192_f3a0_9100_7a00_8001_2b4c_6d8e_0f10);

pub(crate) fn producer(run_id: Uuid) -> ProducerInfo {
    ProducerInfo {
        run_id,
        service: "tests".to_owned(),
        host: None,
        process: None,
        pid: None,
        parent_run_id: None,
    }
}

/// A run's hold on a table, as each of its rows has it.
pub(crate) fn table_of(run_id: Uuid, definition: &TableDefinition) -> Arc<TableCounts> {
    let run = Arc::new(RunCounts::new(producer(run_id), None));
    let definition = definition.clone().checked().unwrap();
    Arc::new(TableCounts::new(Arc::new(definition), run))
}

/// A row whose tenant is given by all of its levels, or by none.
pub(crate) fn row(
    table: &Arc<TableCounts>,
    position: u64,
    tenant: &[&str],
    values: Vec<Option<Value>>,
) -> Row {
    let levels = table.definition.levels();
    let attribution = match (levels.is_empty(), tenant.is_empty()) {
        (true, _) => Attribution::Untenanted,
        (_, false) => Attribution::Attributed,
        (_, true) => Attribution::Unattributed,
    };
    let given = |index: usize| tenant.get(index).map(|level| (*level).to_owned());
    Row {
        table: Arc::clone(table),
        position,
        observed_micros: 1_798_243_200_000_001,
        attribution,
        tenant: (0..levels.len()).map(given).collect(),
        values,
        size: 0,
    }
}

pub(crate) fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

/// Opens a closed file the way a receiver does.
pub(crate) fn reader(path: &Path) -> Connection {
    let config = Config::default().access_mode(AccessMode::ReadOnly).unwrap();
    Connection::open_with_flags(path, config).unwrap()
}

pub(crate) fn ask(db: &Connection, sql: &str) -> String {
    db.query_row(sql, [], |found| found.get(0)).unwrap()
}

const CHILD: &str = "TRANSECT_TEST_CHILD";

/// The directory that [`run_in_child`] gave, if this process is its child.
pub(crate) fn child_directory() -> Option<PathBuf> {
    env::var_os(CHILD).map(PathBuf::from)
}

fn child(test: &str, directory: &Path) -> Command {
    let mut child = Command::new(env::current_exe().unwrap());
    child.args(["--exact", test]).env(CHILD, directory);
    child
}

/// Runs one test, named by its full path in the crate, in a process of its own.
pub(crate) fn run_in_child(test: &str, directory: &Path) -> Output {
    child(test, directory).output().unwrap()
}

/// Starts one test as [`run_in_child`] does, and goes on beside it.
pub(crate) fn start_in_child(test: &str, directory: &Path) -> Doomed {
    let said = directory.join("child.log");
    let log = File::create(&said).unwrap();
    let mut child = child(test, directory);
    let child = child.stdin(Stdio::piped()).stderr(log.try_clone().unwrap());
    Doomed(child.stdout(log).spawn().unwrap(), said)
}

/// A child process, and the file with all it says. Dropping it kills it, with `SIGKILL`, and
/// waits until it is gone.
pub(crate) struct Doomed(Child, PathBuf);

impl Drop for Doomed {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
        if thread::panicking() {
            eprintln!("the child said: {}", fs::read_to_string(&self.1).unwrap());
        }
    }
}

/// Waits, in a child of [`start_in_child`], for as long as its parent lives.
pub(crate) fn outlive_the_parent() {
    io::copy(&mut io::stdin(), &mut io::sink()).ok();
}

/// Runs one test as [`run_in_child`] does, which must abort: then neither the client nor `DuckDB` gets to close anything.
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
pub(crate) fn abort_in_child(test: &str, directory: &Path) {
    let child = run_in_child(test, directory);
    let errors = String::from_utf8_lossy(&child.stderr);
    assert_eq!(child.status.signal(), Some(6), "{errors}");
}

/// A directory of the test's own, removed with it.
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    pub(crate) fn new() -> Self {
        // Short, and not where the environment says: a socket in it has a short limit.
        let (_, random) = Uuid::now_v7().as_u64_pair();
        let path = Path::new("/tmp").join(format!("tt-{random:x}"));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    pub(crate) fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// The names of what is in it, sorted.
    pub(crate) fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.0).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<_> = names.collect();
        names.sort();
        names
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// One request, as a receiver got it.
#[derive(Clone, Debug)]
pub(crate) struct Request {
    pub(crate) method: String,
    pub(crate) path: String,
    headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

impl Request {
    /// A header, by its name in lower case.
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        let mut headers = self.headers.iter();
        let found = headers.find(|(given, _)| given == name);
        found.map(|(_, value)| value.as_str())
    }

    /// The run id and the file number in its path.
    pub(crate) fn file(&self) -> (Uuid, u64) {
        let mut parts = self.path.rsplit('/');
        let number = parts.next().unwrap().parse().unwrap();
        (parts.nth(1).unwrap().parse().unwrap(), number)
    }

    fn read(stream: &mut impl BufRead) -> io::Result<Self> {
        let mut head = Vec::new();
        for line in stream.lines() {
            let line = line?;
            if line.is_empty() {
                break;
            }
            head.push(line);
        }
        let mut head = head.into_iter();
        let request = head.next().ok_or(io::ErrorKind::UnexpectedEof)?;
        let mut request = request.split(' ').map(str::to_owned);
        let headers = head.map(|line| {
            let (name, value) = line.split_once(": ").unwrap();
            (name.to_ascii_lowercase(), value.to_owned())
        });
        let mut received = Self {
            method: request.next().unwrap(),
            path: request.next().unwrap(),
            headers: headers.collect(),
            body: Vec::new(),
        };
        let length = received.header("content-length").unwrap_or("0");
        received.body = vec![0; length.parse().unwrap()];
        stream.read_exact(&mut received.body)?;
        Ok(received)
    }
}

pub(crate) fn answer(status: u16, body: &str) -> String {
    let length = body.len();
    format!("HTTP/1.1 {status} Said\r\nContent-Length: {length}\r\n\r\n{body}")
}

/// Answers that the file in the path is stored.
pub(crate) fn confirm(push: &Request) -> String {
    let (run, file) = push.file();
    let body = format!(r#"{{"confirmed": true, "run_id": "{run}", "file": {file}, "more": []}}"#);
    answer(201, &body)
}

/// Answers that the file in the path will never be taken.
pub(crate) fn refuse(push: &Request) -> String {
    let (run, file) = push.file();
    let body = format!(
        r#"{{"refused": true, "run_id": "{run}", "file": {file}, "reason": "on purpose"}}"#
    );
    answer(422, &body)
}

fn begin(serving: &Mutex<(usize, usize)>) {
    let mut serving = lock(serving);
    serving.0 += 1;
    serving.1 = serving.1.max(serving.0);
}

/// A receiver on this machine, with threads of its own. It keeps every request.
pub(crate) struct Receiver {
    pub(crate) endpoint: String,
    requests: Arc<Mutex<Vec<Request>>>,
    /// The requests being served now, and the most there ever were at once.
    serving: Arc<Mutex<(usize, usize)>>,
}

impl Receiver {
    /// The answer to a request is the text to send before the connection is cut. It is made
    /// on the connection's own thread and may take its time.
    pub(crate) fn new(answer: impl Fn(&Request) -> String + Send + Sync + 'static) -> Self {
        Self::start(answer, Duration::ZERO)
    }

    /// One that sends this text and then keeps the connection open.
    pub(crate) fn slow_after(text: &'static str) -> Self {
        Self::start(|_| text.to_owned(), Duration::from_secs(60))
    }

    fn start(
        answer: impl Fn(&Request) -> String + Send + Sync + 'static,
        linger: Duration,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let receiver = Self {
            endpoint: format!("http://{}", listener.local_addr().unwrap()),
            requests: Arc::default(),
            serving: Arc::default(),
        };
        let requests = Arc::clone(&receiver.requests);
        let serving = Arc::clone(&receiver.serving);
        let serve = move |mut stream: TcpStream| {
            let request = Request::read(&mut BufReader::new(&stream)).unwrap();
            begin(&serving);
            lock(&requests).push(request.clone());
            let answer = answer(&request);
            // Before the client can know the answer and send the next.
            lock(&serving).0 -= 1;
            // The client may have gone.
            stream.write_all(answer.as_bytes()).ok();
            thread::sleep(linger);
        };
        let serve = Arc::new(serve);
        thread::spawn(move || {
            listener.incoming().for_each(|stream| {
                let serve = Arc::clone(&serve);
                thread::spawn(move || serve(stream.unwrap()));
            });
        });
        receiver
    }

    /// Every request so far, in the order they came.
    pub(crate) fn requests(&self) -> Vec<Request> {
        lock(&self.requests).clone()
    }

    /// The most requests that it ever served at once.
    pub(crate) fn most_at_once(&self) -> usize {
        lock(&self.serving).1
    }
}
