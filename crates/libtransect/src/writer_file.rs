//! Final hand-over of the writer's own closed file.
use super::{FileState, Writer};
use crate::{
    LogLevel, LogRecord,
    push::Answer,
    queue::{Queue, Shutdown, lock, now_micros},
    store::{self, FileRows},
};
use std::{collections::BTreeMap, io, path::Path};

impl Writer {
    pub(super) fn measure_size(queue: &Queue, file: &Path) {
        let size = store::database_size(file);
        queue.update_stats(|stats| {
            if let Some(p) = stats.snapshot.production.as_mut() {
                p.local_database_size = size;
            }
            Vec::new()
        });
    }

    pub(super) fn finish_file(
        &self,
        queue: &Queue,
        file: &Path,
        limit: Shutdown,
        rows: Option<&FileRows>,
    ) {
        let Some(rows) = rows.filter(|r| self.can_finish(limit, r)) else {
            return;
        };
        if self.reserve_closed_file() {
            let outcome = self.hand_over(queue, file, limit, rows);
            *lock(&self.file_state) = outcome;
        }
    }

    fn can_finish(&self, limit: Shutdown, rows: &FileRows) -> bool {
        !limit.remaining().is_zero() && (rows.tables.is_empty() || self.final_push)
    }

    fn reserve_closed_file(&self) -> bool {
        let mut state = lock(&self.file_state);
        if *state != FileState::Closed && !(*state == FileState::NeedsRecovery && self.final_push) {
            return false;
        }
        *state = FileState::Pushing;
        true
    }

    fn hand_over(&self, queue: &Queue, file: &Path, limit: Shutdown, rows: &FileRows) -> FileState {
        let answer = match store::count_rows(file) {
            Ok(0) => None,
            Ok(_) => {
                let Some(answer) = self.offer(queue, file, limit, rows.highest) else {
                    return FileState::Closed;
                };
                Some(answer)
            }
            Err(error) => {
                self.unreadable(queue, rows, &error);
                None
            }
        };
        if limit.remaining().is_zero() {
            return FileState::Closed;
        }
        self.delete_finished(queue, file, rows, answer)
    }

    fn delete_finished(
        &self,
        queue: &Queue,
        file: &Path,
        rows: &FileRows,
        answer: Option<Answer>,
    ) -> FileState {
        match store::remove_files(file) {
            Ok(()) => {
                self.account_deleted(queue, rows, answer);
                Self::measure_size(queue, file);
                FileState::Deleted
            }
            Err(error) => {
                queue.update_stats(|s| with_reason(s.delete_failed(), &error));
                FileState::Closed
            }
        }
    }

    fn offer(&self, queue: &Queue, file: &Path, limit: Shutdown, highest: i64) -> Option<Answer> {
        if limit.remaining().is_zero() {
            return None;
        }
        let result = self.endpoint.push(
            file,
            (&self.claim.id, 1),
            self.config.push_timeout,
            limit.deadline(),
        );
        match result {
            Ok(answer) => {
                queue.update_stats(|s| {
                    match answer {
                        Answer::Confirmed => s.confirmed(highest, now_micros()),
                        Answer::Refused(_) => s.refused(),
                    }
                    Vec::new()
                });
                Some(answer)
            }
            Err(error) => {
                queue.update_stats(|s| with_reason(s.push_failed(), &error));
                None
            }
        }
    }

    fn account_deleted(&self, queue: &Queue, rows: &FileRows, answer: Option<Answer>) {
        let Some(answer) = answer else { return };
        queue.update_stats(|s| {
            let refusal = matches!(answer, Answer::Refused(_));
            let mut records: Vec<_> = rows
                .tables
                .iter()
                .filter_map(|(key, count)| s.deleted_rows(key, *count, refusal))
                .collect();
            if let Answer::Refused(reason) = answer {
                let reason = reason.chars().take(200).collect::<String>();
                let mut record =
                    self.file_warning("transect.push.refused", "Receiver refused file", reason);
                record
                    .fields
                    .insert("rows_lost".into(), rows.tables.values().sum::<u64>().into());
                records.push(record);
            }
            records
        });
    }

    fn unreadable(&self, queue: &Queue, rows: &FileRows, error: &io::Error) {
        queue.update_stats(|s| {
            if let Some(p) = s.snapshot.production.as_mut() {
                p.unreadable_databases += 1;
            }
            let mut records: Vec<_> = rows
                .tables
                .iter()
                .filter_map(|(key, count)| s.deleted_rows(key, *count, true))
                .collect();
            records.push(self.file_warning(
                "transect.file.unreadable",
                "Closed file could not be read",
                error.to_string(),
            ));
            records
        });
    }

    fn file_warning(&self, event: &'static str, message: &str, reason: String) -> LogRecord {
        LogRecord {
            level: LogLevel::Warning,
            event,
            message: message.into(),
            fields: BTreeMap::from([
                ("source_run_id".into(), self.claim.id.clone().into()),
                ("file_number".into(), 1.into()),
                ("reason".into(), reason.into()),
            ]),
        }
    }
}

fn with_reason(record: Option<LogRecord>, error: &io::Error) -> Vec<LogRecord> {
    record
        .into_iter()
        .map(|mut record| {
            record.fields.insert("file_number".into(), 1.into());
            record
                .fields
                .insert("reason".into(), error.to_string().into());
            record
        })
        .collect()
}

#[cfg(test)]
#[path = "writer_file_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
