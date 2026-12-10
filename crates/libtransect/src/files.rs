//! Per-location file states. The caller holds the run's maintenance gate for
//! every transition, including selecting and deleting a file and accounting for it.

use crate::{
    claim::Claim,
    push::Answer,
    queue::{Queue, now_micros},
    store::{self, FileRows},
};
use std::{collections::BTreeMap, io};

#[path = "writer_file.rs"]
mod accounting;

pub(crate) struct FileContext<'a> {
    pub(crate) claim: &'a Claim,
    pub(crate) queue: &'a Queue,
    pub(crate) swept: bool,
}

#[derive(Default)]
enum State {
    #[default]
    Open,
    Ready,
    Pushing,
    Finished(Finish),
}

enum Finish {
    Empty,
    Confirmed,
    Refused(String),
    Unreadable,
}

/// Re-inspect a file under its claim before it can be sent or evicted.
/// The initial error goes through the same retry wait as a failed transfer.
#[derive(Clone, Copy, Default)]
pub(crate) enum Next {
    #[default]
    Push,
    Inspect,
    Recover,
}

#[derive(Default)]
struct Entry {
    state: State,
    next: Next,
    error: Option<io::Error>,
    rows: FileRows,
    delete_failed: bool,
}

impl Entry {
    fn sealed(&mut self) {
        self.next = Next::Push;
        self.state = if self.rows.tables.values().all(|n| *n == 0) {
            State::Finished(Finish::Empty)
        } else {
            State::Ready
        };
    }

    const fn finished(&self) -> bool {
        matches!(self.state, State::Finished(_))
    }
}

#[derive(Default)]
pub(crate) struct Files(BTreeMap<i64, Entry>);

impl Files {
    pub(crate) fn empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn size(&self, claim: &Claim) -> u64 {
        self.0
            .keys()
            .map(|n| store::database_size(&claim.file(*n)))
            .fold(0, u64::saturating_add)
    }

    pub(crate) fn pending(&self) -> bool {
        self.0.values().any(|e| !e.finished() || !e.delete_failed)
    }

    pub(crate) fn open(&mut self, number: i64) {
        self.0.entry(number).or_default();
    }

    pub(crate) fn seal(&mut self, number: i64, rows: FileRows) {
        let entry = self.0.entry(number).or_default();
        if matches!(entry.state, State::Open) {
            entry.rows = rows;
            entry.sealed();
        }
    }

    pub(crate) fn defer(&mut self, number: i64, inventory: Option<FileRows>, error: io::Error) {
        self.0.insert(
            number,
            Entry {
                state: State::Ready,
                next: if inventory.is_some() {
                    Next::Recover
                } else {
                    Next::Inspect
                },
                rows: inventory.unwrap_or_default(),
                error: Some(error),
                delete_failed: false,
            },
        );
    }

    pub(crate) fn recovered(&mut self, number: i64, inventory: Option<FileRows>) {
        if let Some(entry) = self.0.get_mut(&number) {
            if let Some(rows) = inventory {
                entry.rows = rows;
            }
            entry.sealed();
        }
    }

    pub(crate) fn ready(&self) -> Option<i64> {
        let (number, entry) = self.0.iter().find(|(_, e)| !e.finished())?;
        matches!(entry.state, State::Ready).then_some(*number)
    }

    pub(crate) fn begin(&mut self, number: i64) -> Option<io::Result<Next>> {
        if self.ready() != Some(number) {
            return None;
        }
        let entry = self.0.get_mut(&number)?;
        entry.state = State::Pushing;
        Some(entry.error.take().map_or(Ok(entry.next), Err))
    }

    pub(crate) fn failed(&mut self, number: i64) {
        if let Some(entry) = self.0.get_mut(&number)
            && matches!(entry.state, State::Pushing)
        {
            entry.state = State::Ready;
        }
    }

    pub(crate) fn answered(&mut self, number: i64, answer: Answer, ctx: &FileContext<'_>) {
        let Some(entry) = self
            .0
            .get_mut(&number)
            .filter(|e| matches!(e.state, State::Pushing))
        else {
            return;
        };
        let finish = match answer {
            Answer::Confirmed => {
                let position = if ctx.swept { 0 } else { entry.rows.highest };
                ctx.queue.account(|s| {
                    s.confirmed(position, now_micros());
                    Vec::new()
                });
                Finish::Confirmed
            }
            Answer::Refused(reason) => {
                ctx.queue.account(|s| {
                    s.refused();
                    Vec::new()
                });
                Finish::Refused(reason.chars().take(200).collect())
            }
        };
        entry.state = State::Finished(finish);
        entry.delete_failed = false;
    }

    pub(crate) fn unreadable(&mut self, number: i64, reason: &io::Error, ctx: &FileContext<'_>) {
        let entry = self.0.entry(number).or_default();
        if !entry.finished() || matches!(entry.state, State::Finished(Finish::Empty)) {
            ctx.mark_unreadable(number, &entry.rows, reason);
            entry.state = State::Finished(Finish::Unreadable);
            entry.delete_failed = false;
        }
    }

    pub(crate) fn retry_deletes(&mut self) {
        for entry in self.0.values_mut() {
            entry.delete_failed = false;
        }
    }

    pub(crate) fn delete_finished(&mut self, ctx: &FileContext<'_>) -> bool {
        let mut deleted = false;
        while ctx.queue.working() {
            let Some(number) = self.deletable(true) else {
                break;
            };
            deleted |= self.delete(number, ctx);
        }
        deleted
    }

    pub(crate) fn evict(&mut self, ctx: &FileContext<'_>) -> bool {
        while ctx.queue.working() {
            let Some(number) = self.deletable(true).or_else(|| self.deletable(false)) else {
                break;
            };
            if self.delete(number, ctx) {
                return true;
            }
        }
        false
    }

    fn deletable(&self, finished: bool) -> Option<i64> {
        self.0.iter().find_map(|(number, entry)| {
            let eligible = if finished {
                entry.finished()
            } else {
                matches!(entry.state, State::Ready) && matches!(entry.next, Next::Push)
            };
            (eligible && !entry.delete_failed).then_some(*number)
        })
    }

    fn delete(&mut self, number: i64, ctx: &FileContext<'_>) -> bool {
        match store::remove_files(&ctx.claim.file(number)) {
            Ok(()) => {
                if let Some(entry) = self.0.remove(&number) {
                    ctx.queue.file_removed();
                    ctx.deleted(number, &entry);
                }
                true
            }
            Err(reason) => {
                if let Some(entry) = self.0.get_mut(&number) {
                    entry.delete_failed = true;
                }
                ctx.delete_failed(number, &reason);
                false
            }
        }
    }
}

#[cfg(test)]
#[path = "writer_file_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
