//! Changes to the own location's manifest and space accounting under the run gate.
use super::{Work, Writer};
use crate::{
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
            if path.exists() || store::database_size(&path) != 0 {
                files.unreadable(number, error, &ctx);
            } else {
                files.seal(number, FileRows::default());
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
            files.seal(number, rows);
            let ctx = self.context(work.queue);
            if let Err(error) = recovery {
                files.unreadable(number, &error, &ctx);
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
