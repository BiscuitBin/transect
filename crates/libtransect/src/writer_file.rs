//! Account for physical rows under the location's maintenance gate.
use super::{Entry, FileContext, Finish, State};
use crate::{LogLevel, LogRecord, diagnostics::RunStats, store::FileRows};
use std::{collections::BTreeMap, io};

impl FileContext<'_> {
    pub(super) fn mark_unreadable(&self, number: i64, rows: &FileRows, reason: &io::Error) {
        self.queue.account(|s| {
            let mut records = self.own_rows(s, rows, true);
            if let Some(prod) = &mut s.snapshot.production {
                prod.unreadable_databases += 1;
            }
            let mut warning = self.warning(
                number,
                "transect.file.unreadable",
                "Closed file could not be read",
            );
            warning
                .fields
                .insert("reason".into(), reason.to_string().into());
            records.push(warning);
            records
        });
    }

    pub(super) fn delete_failed(&self, number: i64, reason: &io::Error) {
        self.queue.account(|s| {
            s.delete_failed()
                .into_iter()
                .map(|mut r| {
                    r.fields
                        .insert("source_run_id".into(), self.claim.id.clone().into());
                    r.fields.insert("file_number".into(), number.into());
                    r.fields.insert("reason".into(), reason.to_string().into());
                    r
                })
                .collect()
        });
    }

    pub(super) fn deleted(&self, number: i64, entry: &Entry) {
        self.queue.account(|s| match &entry.state {
            State::Ready => self.at_limit(s, number, &entry.rows),
            State::Finished(Finish::Refused(reason)) => {
                let mut logs = self.lost_rows(s, &entry.rows);
                let mut warning =
                    self.warning(number, "transect.push.refused", "Receiver refused file");
                warning
                    .fields
                    .insert("reason".into(), reason.clone().into());
                warning
                    .fields
                    .insert("rows_lost".into(), entry.rows.total().into());
                logs.push(warning);
                logs
            }
            State::Finished(Finish::Confirmed) => self.own_rows(s, &entry.rows, false),
            _ => Vec::new(),
        });
    }

    fn at_limit(&self, stats: &mut RunStats, number: i64, rows: &FileRows) -> Vec<LogRecord> {
        let mut logs = self.lost_rows(stats, rows);
        if self.swept {
            let mut warning = self.warning(
                number,
                "transect.file.swept_loss",
                "Swept file deleted at the root disk limit",
            );
            let tables: Vec<_> = rows
                .tables
                .keys()
                .map(|(ns, t)| format!("{ns}.{t}"))
                .collect();
            warning.fields.insert("tables".into(), tables.into());
            warning
                .fields
                .insert("rows_lost".into(), rows.total().into());
            logs.push(warning);
        }
        logs
    }

    fn lost_rows(&self, stats: &mut RunStats, rows: &FileRows) -> Vec<LogRecord> {
        if self.swept
            && let Some(prod) = &mut stats.snapshot.production
        {
            prod.swept_rows_lost = prod.swept_rows_lost.saturating_add(rows.total());
        }
        self.own_rows(stats, rows, true)
    }

    fn own_rows(&self, stats: &mut RunStats, rows: &FileRows, lost: bool) -> Vec<LogRecord> {
        if self.swept {
            return Vec::new();
        }
        rows.tables
            .iter()
            .filter_map(|(key, n)| stats.deleted_rows(key, *n, lost))
            .collect()
    }

    fn warning(&self, number: i64, event: &'static str, message: &str) -> LogRecord {
        LogRecord {
            level: LogLevel::Warning,
            event,
            message: message.into(),
            fields: BTreeMap::from([
                ("source_run_id".into(), self.claim.id.clone().into()),
                ("file_number".into(), number.into()),
            ]),
        }
    }
}
