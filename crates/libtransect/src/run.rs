use std::fmt;
use std::io;
use std::sync::Arc;

use crate::{
    Config, Error, FakeRecords, LogSink, Production, maintenance::Maintenance, push::Endpoint,
    push_line::Line, queue::Shutdown, session::Session, writer::Writer,
};

/// Owns a production or fake establish. Ending or dropping the guard stops its run.
#[must_use]
pub struct Run {
    pub(crate) session: Arc<Session>,
    origin: u32,
    timeout: std::time::Duration,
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
        line: Arc<Line>,
    ) -> Result<Self, Error> {
        let endpoint = Endpoint::parse(&settings.endpoint).map_err(Error::Endpoint)?;
        let writer = Writer::new(settings, *config)?;
        let claim = Arc::clone(&writer.claim);
        let final_push = settings.final_push.unwrap_or(settings.sweep);
        let files = Maintenance::new(Arc::clone(&claim), settings.sweep, final_push, line);
        let session = Session::new(config, sink, claim.id.clone(), Some(Arc::clone(&files)));
        let mut settings = settings.clone();
        settings.root = claim
            .path
            .parent()
            .ok_or_else(|| io::Error::other("claim has no root"))?
            .into();
        #[cfg(test)]
        let faults = Arc::clone(&writer.faults);
        let workers = Workers {
            session: Arc::clone(&session),
            files: Arc::clone(&files),
            config: *config,
        };
        workers
            .start(writer, endpoint, settings)
            .inspect_err(|_| files.abort_start(&session))?;
        Ok(Self {
            origin: std::process::id(),
            timeout: config.shutdown_timeout,
            session,
            #[cfg(test)]
            faults,
        })
    }

    pub(crate) fn fake(config: &Config, sink: Arc<dyn LogSink>) -> Self {
        let session = Session::new(config, sink, crate::queue::new_run_id(), None);
        Self {
            origin: std::process::id(),
            timeout: config.shutdown_timeout,
            session,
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
    /// A writer that died is reported in diagnostics and log records.
    /// A worker left in a store call retains its claim until it returns.
    ///
    /// # Errors
    /// Returns [`Error::ShutdownTimeout`] if the elapsed shutdown budget runs out.
    pub fn end(mut self) -> Result<(), Error> {
        self.finish()
    }

    fn finish(&mut self) -> Result<(), Error> {
        if self.origin != std::process::id() || self.session.ended() {
            return Ok(());
        }
        let limit = Shutdown::new(self.timeout);
        let result = if let Some(files) = &self.session.maintenance {
            files.close(&self.session, limit)
        } else {
            self.session.queue.close(limit);
            self.session.finish();
            Ok(())
        };
        // A failed delivery-thread start also leaves logs pending, but returns promptly.
        if !self.session.queue.flush_logs(limit) && limit.remaining().is_zero() {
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

struct Workers {
    session: Arc<Session>,
    files: Arc<Maintenance>,
    config: Config,
}

impl Workers {
    fn spawn(
        &self,
        name: &str,
        work: impl FnOnce(&Session, &Maintenance, &Config) + Send + 'static,
    ) -> io::Result<()> {
        let s = Arc::clone(&self.session);
        let m = Arc::clone(&self.files);
        let config = self.config;
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || work(&s, &m, &config))
            .map(drop)
    }

    fn start(&self, writer: Writer, endpoint: Endpoint, settings: Production) -> io::Result<()> {
        self.spawn("transect-pusher", move |s, m, config| {
            m.push_files(&s.queue, &endpoint, config);
        })?;
        if settings.sweep {
            self.spawn("transect-sweeper", move |s, m, config| {
                crate::sweep::work(m, &s.queue, &settings, config);
            })?;
        }
        self.spawn("transect-writer", move |s, m, _| {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| writer.work(&s.queue, m)))
                .is_err()
            {
                writer.died(&s.queue, m);
            } else {
                m.while_working(|| s.queue.stop());
            }
            m.writer_finished(writer.claim);
        })
    }
}
