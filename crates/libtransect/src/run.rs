use std::fmt;
use std::io;
use std::sync::{
    Arc,
    mpsc::{self, Receiver, RecvTimeoutError},
};

use crate::{
    Config, Error, FakeRecords, LogSink, Production, queue::Shutdown, session::Session,
    writer::Writer,
};

/// Owns a production or fake establish. Ending or dropping the guard stops its run.
#[must_use]
pub struct Run {
    pub(crate) session: Arc<Session>,
    // A failed worker can exit before the host ends the run.
    _claim: Option<Arc<crate::claim::Claim>>,
    origin: u32,
    timeout: std::time::Duration,
    done: Option<Receiver<io::Result<()>>>,
    #[cfg(test)]
    pub(crate) faults: Arc<crate::writer::StoreFault>,
}
impl fmt::Debug for Run {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Run")
            .field("id", &self.id())
            .finish_non_exhaustive()
    }
}
impl Run {
    pub(crate) fn start(
        config: &Config,
        sink: Arc<dyn LogSink>,
        settings: &Production,
    ) -> Result<Self, Error> {
        let writer = Writer::new(settings, *config)?;
        let claim = Arc::clone(&writer.claim);
        let session = Session::new(config, sink, claim.id.clone(), Some(claim.first_file()));
        let worker = Arc::clone(&session);
        let (tx, done) = mpsc::channel();
        #[cfg(test)]
        let faults = Arc::clone(&writer.faults);
        std::thread::Builder::new()
            .name("transect-writer".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    writer.work(&worker.queue)
                }))
                .unwrap_or_else(|_| Err(io::Error::other("data writer panicked")));
                worker.queue.stop();
                drop(writer);
                let _ = tx.send(result);
            })
            .inspect_err(|_| {
                let _ = claim.remove_empty();
            })?;
        Ok(Self {
            _claim: Some(claim),
            origin: std::process::id(),
            timeout: config.shutdown_timeout,
            session,
            done: Some(done),
            #[cfg(test)]
            faults,
        })
    }

    pub(crate) fn fake(config: &Config, sink: Arc<dyn LogSink>) -> Self {
        let session = Session::new(config, sink, crate::queue::new_run_id(), None);
        Self {
            _claim: None,
            origin: std::process::id(),
            timeout: config.shutdown_timeout,
            session,
            done: None,
            #[cfg(test)]
            faults: Arc::default(),
        }
    }

    /// Canonical lowercase, hyphenated `UUIDv7` identifying this run.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.session.id
    }

    /// Obtain a handle to this fake run's records. Production returns `None`.
    #[must_use]
    pub fn fake_records(&self) -> Option<FakeRecords> {
        self.session.records.clone()
    }

    /// Stop accepting writes, settle outstanding work and report episode totals.
    ///
    /// # Errors
    /// Reports a writer failure or exhaustion of the elapsed shutdown budget.
    /// A worker left in a store call retains its claim until it returns.
    pub fn end(mut self) -> Result<(), Error> {
        self.finish()
    }

    fn finish(&mut self) -> Result<(), Error> {
        if self.origin != std::process::id() || self.session.ended() {
            return Ok(());
        }
        let limit = Shutdown::new(self.timeout);
        self.session.queue.close(limit);
        let result =
            self.done
                .take()
                .map_or(Ok(()), |done| match done.recv_timeout(limit.remaining()) {
                    Ok(result) => result.map_err(Error::from),
                    Err(RecvTimeoutError::Timeout) => Err(Error::ShutdownTimeout),
                    Err(RecvTimeoutError::Disconnected) => {
                        Err(io::Error::other("data writer disconnected").into())
                    }
                });
        self.session.finish();
        if !self.session.queue.flush_logs(limit) {
            return Err(Error::ShutdownTimeout);
        }
        result
    }
}
impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}
