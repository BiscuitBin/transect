use std::fmt;
use std::io;
use std::sync::{
    Arc,
    mpsc::{self, Receiver, RecvTimeoutError},
};
use std::time::Duration;

use crate::{
    Error, Production,
    claim::Claim,
    client::Shared,
    queue::{Queue, Shutdown, lock},
    writer::Writer,
};

/// Owns one production establish. Ending or dropping the guard drains it
/// within its elapsed shutdown budget. The ID remains stable for this run.
#[must_use]
pub struct Run {
    claim: Arc<Claim>,
    queue: Arc<Queue>,
    shared: Arc<Shared>,
    done: Option<Receiver<io::Result<()>>>,
    timeout: Duration,
}
impl fmt::Debug for Run {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Run")
            .field("id", &self.id())
            .finish_non_exhaustive()
    }
}
impl Run {
    pub(crate) fn start(shared: Arc<Shared>, settings: &Production) -> Result<Self, Error> {
        let writer = Writer::new(settings, shared.config, Arc::clone(&shared.sink))?;
        let claim = Arc::clone(&writer.claim);
        let timeout = shared.config.shutdown_timeout;
        let queue = Arc::new(Queue::new(&shared.config));
        let worker_queue = Arc::clone(&queue);
        let (tx, done) = mpsc::channel();
        std::thread::Builder::new()
            .name("transect-writer".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    writer.work(&worker_queue)
                }))
                .unwrap_or_else(|_| Err(io::Error::other("data writer panicked")));
                worker_queue.stop();
                drop(writer);
                let _ = tx.send(result);
            })
            .inspect_err(|_| {
                let _ = claim.remove_empty();
            })?;
        *lock(&shared.active) = Some(Arc::clone(&queue));
        Ok(Self {
            claim,
            shared,
            queue,
            done: Some(done),
            timeout,
        })
    }
    /// Canonical lowercase, hyphenated `UUIDv7` identifying this producer run.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.claim.id
    }

    /// Stop accepting writes, drain, close and perform the requested final push.
    ///
    /// # Errors
    /// Reports a writer failure or exhaustion of the shutdown budget. Files left
    /// behind stay claimed until the worker finishes.
    pub fn end(mut self) -> Result<(), Error> {
        self.finish()
    }

    fn finish(&mut self) -> Result<(), Error> {
        let Some(done) = self.done.take() else {
            return Ok(());
        };
        let limit = Shutdown::new(self.timeout);
        self.queue.close(limit);
        let result = done.recv_timeout(limit.remaining());
        *lock(&self.shared.active) = None;
        match result {
            Ok(result) => result.map_err(Error::from),
            Err(RecvTimeoutError::Timeout) => Err(Error::ShutdownTimeout),
            Err(RecvTimeoutError::Disconnected) => {
                Err(io::Error::other("data writer disconnected").into())
            }
        }
    }
}
impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}
