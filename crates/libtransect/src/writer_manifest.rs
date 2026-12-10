//! Changes to the own location's manifest and space accounting under the run gate.
use super::{Work, Writer};
use crate::{
    file_error,
    files::{FileContext, Files},
    queue::Queue,
    store::{self, FileRows, Store},
};
use std::io;

impl Writer {
    pub(super) fn open(&self, work: &Work<'_>, number: i64) -> io::Result<Store> {
        work.maintenance
            .with_location(&self.claim.id, |files| files.open(number))
            .ok_or_else(|| io::Error::other("run ended before opening database"))?;
        let path = self.claim.file(number);
        let opened = Store::open(&path, &self.claim.id, number, &self.producer);
        if let Err(error) = &opened {
            self.failed_open(work, number, error);
        }
        opened
    }

    fn failed_open(&self, work: &Work<'_>, number: i64, error: &io::Error) {
        let path = self.claim.file(number);
        work.maintenance.with_location(&self.claim.id, |files| {
            let ctx = self.context(work.queue);
            if matches!(path.try_exists(), Ok(false)) && store::database_size(&path) == 0 {
                files.seal(number, FileRows::default());
            } else if file_error::unreadable(error) {
                files.unreadable(number, error, &ctx);
            } else {
                files.defer(
                    number,
                    None,
                    io::Error::new(error.kind(), error.to_string()),
                );
            }
            files.delete_finished(&ctx);
        });
    }

    pub(super) fn needs_space(&self, work: &Work<'_>) -> bool {
        work.maintenance.with_location(&self.claim.id, |files| {
            files.retry_deletes();
            self.trim(files, work.queue)
        }) == Some(true)
    }

    pub(super) fn publish(
        &self,
        work: &Work<'_>,
        number: i64,
        rows: FileRows,
        recovery: io::Result<()>,
    ) {
        work.maintenance.with_location(&self.claim.id, |files| {
            let ctx = self.context(work.queue);
            match recovery {
                Err(error) if !file_error::unreadable(&error) => {
                    files.defer(number, Some(rows), error);
                }
                Err(error) => {
                    files.seal(number, rows);
                    files.unreadable(number, &error, &ctx);
                }
                Ok(()) => files.seal(number, rows),
            }
            files.delete_finished(&ctx);
            self.trim(files, work.queue);
        });
    }

    fn context<'a>(&'a self, queue: &'a Queue) -> FileContext<'a> {
        FileContext {
            claim: &self.claim,
            swept: false,
            queue,
        }
    }

    fn trim(&self, files: &mut Files, queue: &Queue) -> bool {
        let ctx = self.context(queue);
        let mut size = self.measure_size(files, queue);
        while size > self.config.run_disk_limit && files.evict(&ctx) {
            size = self.measure_size(files, queue);
        }
        size > self.config.run_disk_limit
    }

    fn measure_size(&self, files: &Files, queue: &Queue) -> u64 {
        let size = files.size(&self.claim);
        queue.account(|stats| {
            stats.set_size(size);
            Vec::new()
        });
        size
    }
}
