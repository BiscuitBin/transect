//! The root folder that every process of an application names, and its lock.

use std::{
    fs::{self, File, TryLockError},
    io,
    os::unix::net::SocketAddr,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
    thread,
    time::{Duration, Instant},
};
use tokio::task::{JoinError, spawn_blocking};
use uuid::Uuid;

/// Held by the root's one writer, and never deleted.
const LOCK: &str = "writer.lock";
/// Where the other runs find the writer. It stays when the writer goes, and the next one
/// replaces it.
const SOCKET: &str = "writer.sock";

/// The runs of this process that may still be at work in their root folders.
static AT_WORK: AtomicUsize = AtomicUsize::new(0);

/// Counts one run in [`AT_WORK`].
#[derive(Debug)]
struct AtWork;

impl AtWork {
    fn begin() -> Self {
        AT_WORK.fetch_add(1, SeqCst);
        Self
    }
}

impl Drop for AtWork {
    fn drop(&mut self) {
        AT_WORK.fetch_sub(1, SeqCst);
    }
}

/// Waits at most `limit` until no run of this process has a hold on a root folder, and so none
/// is inside `DuckDB`. Returns whether that came about.
pub(crate) fn wait_until_idle(limit: Duration) -> bool {
    let start = Instant::now();
    while AT_WORK.load(SeqCst) > 0 {
        if start.elapsed() >= limit {
            return false;
        }
        thread::sleep(Duration::from_millis(2));
    }
    true
}

/// A run's hold on its root folder. Once it has the lock, every clone holds it: the lock
/// is free when the last one is gone.
#[derive(Clone, Debug)]
pub(crate) struct Root {
    pub(crate) folder: PathBuf,
    /// The lock is let go before the run stops counting as at work.
    lock: Arc<(File, AtWork)>,
    #[cfg(test)]
    pub(crate) faults: Faults,
}

impl Root {
    /// Makes the folder if there is none, and checks that a run can use it.
    pub(crate) fn prepare(folder: &Path) -> io::Result<Self> {
        open(folder).map_err(|error| {
            let folder = folder.display();
            let reason = format!("the root folder {folder} cannot be used: {error}");
            io::Error::new(error.kind(), reason)
        })
    }

    pub(crate) fn socket(&self) -> PathBuf {
        socket_in(&self.folder)
    }

    /// Whether the lock is this run's now. It excludes another run of the same process too,
    /// because it is on the open file.
    pub(crate) fn try_lock(&self) -> bool {
        self.lock.0.try_lock().is_ok()
    }
}

/// Runs a step that blocks away from the runtime's one thread. An error means that it
/// panicked. The lock outlives the step and all it had, even if nobody waits for it
/// any more: a new writer must not open a file that is still being written.
pub(crate) async fn blocking<T: Send + 'static>(
    root: &Root,
    step: impl FnOnce(&Root) -> T + Send + 'static,
) -> Result<T, JoinError> {
    let root = root.clone();
    // An answer that nobody takes is dropped before the lock beside it.
    let (answer, _) = spawn_blocking(move || (step(&root), root)).await?;
    Ok(answer)
}

fn socket_in(folder: &Path) -> PathBuf {
    folder.join(SOCKET)
}

fn open(folder: &Path) -> io::Result<Root> {
    // The host may change its working directory during the run.
    let folder = std::path::absolute(folder)?;
    // The path of a socket has a short limit.
    SocketAddr::from_pathname(socket_in(&folder))?;
    fs::create_dir_all(&folder)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join(LOCK))?;
    if is_taken(lock.try_lock())? {
        lock.unlock()?;
    }
    // The lock file may be older than the folder's present permissions. No test covers this:
    // they do not stop the superuser, who may run the tests.
    let check = folder.join(format!("{}.check", Uuid::now_v7()));
    File::create_new(&check)?;
    fs::remove_file(check)?;
    Ok(Root {
        folder,
        lock: Arc::new((lock, AtWork::begin())),
        #[cfg(test)]
        faults: Faults::default(),
    })
}

/// Whether a try took the lock. Where locks do not work at all, no run would ever become
/// the writer.
fn is_taken(tried: Result<(), TryLockError>) -> io::Result<bool> {
    match tried {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

/// The step that a test can make go wrong.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// Before a batch of this many rows is stored, and its file made if need be.
    Store(usize),
    /// Before an open file is closed.
    Close,
    /// Before a file is deleted.
    Delete,
    /// Once a sender has asked for its rows to be stored now. On the runtime's own thread.
    Flush,
    /// After rows are taken from the queue. This one is on the runtime's own thread, and
    /// can only panic.
    Take,
}

/// What a test does before a step, on the step's own thread. It can panic, wait, or fail:
/// then it says whether the store still answers.
#[cfg(test)]
type Fault = Box<dyn FnMut(Step) -> Result<(), bool> + Send>;

#[cfg(test)]
#[derive(Clone, Default)]
pub(crate) struct Faults(Arc<std::sync::Mutex<Option<Fault>>>);

#[cfg(test)]
impl std::fmt::Debug for Faults {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Faults")
    }
}

#[cfg(test)]
impl Faults {
    pub(crate) fn new(fault: impl FnMut(Step) -> Result<(), bool> + Send + 'static) -> Self {
        Self(Arc::new(std::sync::Mutex::new(Some(Box::new(fault)))))
    }

    pub(crate) fn before(&self, step: Step) -> Result<(), bool> {
        let mut fault = crate::sync::lock(&self.0);
        fault.as_mut().map_or(Ok(()), |fault| fault(step))
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;
    use crate::support::{Scratch, in_time};
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn a_folder_is_made_and_keeps_only_its_lock_file() {
        let scratch = Scratch::new();
        let folder = scratch.file("a/b");
        for _ in 0..2 {
            let root = Root::prepare(&folder).unwrap();
            assert_eq!(root.folder, folder);
        }
        let names: Vec<_> = fs::read_dir(&folder).unwrap().collect();
        assert_eq!(names.len(), 1);
        assert!(folder.join("writer.lock").exists());
    }

    #[test]
    fn a_relative_folder_keeps_its_place() {
        let scratch = Scratch::new();
        // No other test looks at the working directory, should one share this process.
        std::env::set_current_dir(scratch.path()).unwrap();
        let root = Root::prepare(Path::new("a")).unwrap();
        assert!(root.folder.is_absolute());
        let expected = fs::canonicalize(scratch.file("a")).unwrap();
        assert_eq!(fs::canonicalize(root.folder).unwrap(), expected);
    }

    #[test]
    fn a_folder_that_cannot_be_used_is_refused_by_name() {
        let scratch = Scratch::new();
        fs::write(scratch.file("file"), "").unwrap();
        let long = "x".repeat(120);
        for name in ["file", "file/below", &long, "nul\0"] {
            let refused = Root::prepare(&scratch.file(name)).unwrap_err();
            let expected = format!("the root folder {}", scratch.file(name).display());
            assert!(refused.to_string().starts_with(&expected), "{refused}");
        }
        assert_eq!(scratch.names(), ["file"]);
    }

    #[test]
    fn one_open_of_the_lock_file_has_the_lock() {
        let scratch = Scratch::new();
        let first = Root::prepare(scratch.path()).unwrap();
        let second = Root::prepare(scratch.path()).unwrap();
        assert!(first.try_lock());
        assert!(!second.try_lock());
        let clone = first.clone();
        drop(first);
        assert!(!second.try_lock());
        drop(clone);
        assert!(second.try_lock());
    }

    /// Something a step had, which looks at the lock when it goes.
    struct Witness(Root, mpsc::Sender<bool>);

    impl Drop for Witness {
        fn drop(&mut self) {
            self.1.send(self.0.try_lock()).unwrap();
        }
    }

    #[test]
    fn the_lock_outlives_a_step_that_nobody_waits_for() {
        let scratch = Scratch::new();
        let root = Root::prepare(scratch.path()).unwrap();
        let next = Root::prepare(scratch.path()).unwrap();
        assert!(root.try_lock());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let (go, gone) = mpsc::channel::<()>();
        let (tell, told) = mpsc::channel();
        let witness = Witness(next.clone(), tell);
        runtime.block_on(async {
            let step = blocking(&root, move |_| {
                gone.recv().unwrap();
                witness
            });
            let waited = tokio::time::timeout(Duration::from_millis(20), step).await;
            assert!(waited.is_err());
        });
        runtime.shutdown_background();
        drop(root);
        assert!(!next.try_lock());
        go.send(()).unwrap();
        assert!(!told.recv().unwrap());
        in_time(move || {
            while !next.try_lock() {
                thread::yield_now();
            }
        });
    }

    #[test]
    fn a_folder_without_locks_is_told_from_one_whose_lock_is_taken() {
        assert!(is_taken(Ok(())).unwrap());
        assert!(!is_taken(Err(TryLockError::WouldBlock)).unwrap());
        let broken = TryLockError::Error(io::ErrorKind::Unsupported.into());
        let refused = is_taken(Err(broken)).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::Unsupported);
        // A run that only looks does not keep it.
        let scratch = Scratch::new();
        let [_first, second] = [(); 2].map(|()| Root::prepare(scratch.path()).unwrap());
        assert!(second.try_lock());
    }
}
