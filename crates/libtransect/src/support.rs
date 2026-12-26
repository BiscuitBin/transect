//! What the tests of several modules share.

use duckdb::{AccessMode, Config, Connection};
use std::{
    env, fs,
    os::unix::process::ExitStatusExt as _,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc,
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

/// Opens a closed file the way a receiver does.
pub(crate) fn reader(path: &Path) -> Connection {
    let config = Config::default().access_mode(AccessMode::ReadOnly).unwrap();
    Connection::open_with_flags(path, config).unwrap()
}

pub(crate) fn ask(db: &Connection, sql: &str) -> String {
    db.query_row(sql, [], |found| found.get(0)).unwrap()
}

const CHILD: &str = "TRANSECT_TEST_CHILD";

/// The directory that [`abort_in_child`] gave, if this process is its child.
pub(crate) fn child_directory() -> Option<PathBuf> {
    env::var_os(CHILD).map(PathBuf::from)
}

/// Runs one test, named by its full path in the crate, again in a process of its own,
/// which must abort: then neither the client nor `DuckDB` gets to close anything.
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
pub(crate) fn abort_in_child(test: &str, directory: &Path) {
    let child = Command::new(env::current_exe().unwrap())
        .args(["--exact", test])
        .env(CHILD, directory)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&child.stderr);
    assert_eq!(child.status.signal(), Some(6), "{errors}");
}

/// A directory of the test's own, removed with it.
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    pub(crate) fn new() -> Self {
        let path = env::temp_dir().join(format!("transect-test-{}", Uuid::now_v7()));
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
