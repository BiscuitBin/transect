//! Apply root pressure only to locations this sweeping run claimed. Other
//! locations contribute to the measured size but never enter the victim list.

use super::{Claim, Maintenance, lock};
use crate::store::FileRows;
use crate::{
    file_error,
    files::{FileContext, Files},
    queue::Queue,
    sweep::root_bytes,
};
use std::{io, path::Path};

impl Maintenance {
    pub(crate) fn inspect_swept(&self, queue: &Queue, claim: &Claim, number: i64) {
        self.inspect_swept_using(queue, claim, number, |path| self.inspect_file(path));
    }

    fn inspect_swept_using(
        &self,
        queue: &Queue,
        claim: &Claim,
        number: i64,
        read: impl FnOnce(&Path) -> io::Result<FileRows>,
    ) {
        // Opening may be slow. The caller retains the exclusive claim, while
        // shutdown can take the gate and discard an eventual late result.
        if self
            .with_location(&claim.id, |files| files.open(number))
            .is_none()
        {
            return;
        }
        let inspected = read(&claim.file(number));
        let mut state = lock(&self.state);
        if !state.working() {
            return;
        }
        let Some(location) = state.locations.get_mut(&claim.id) else {
            return;
        };
        let files = &mut location.files;
        match inspected {
            Ok(rows) => files.seal(number, rows),
            Err(reason) if !file_error::unreadable(&reason) => files.defer(number, None, reason),
            Err(reason) => files.unreadable(
                number,
                &reason,
                &FileContext {
                    claim,
                    queue,
                    swept: true,
                },
            ),
        }
        self.changed(&state);
    }

    pub(crate) fn enforce_root(&self, queue: &Queue, root: &Path, limit: u64) {
        self.enforce_root_measuring(queue, limit, || root_bytes(root));
    }

    fn enforce_root_measuring(&self, queue: &Queue, limit: u64, mut measure: impl FnMut() -> u64) {
        let ids = lock(&self.state)
            .locations
            .keys()
            .filter(|id| **id != self.own)
            .cloned()
            .collect::<Vec<_>>();
        for id in &ids {
            self.maintain_swept(id, queue, |files, ctx| {
                files.retry_deletes();
                files.delete_finished(ctx)
            });
        }
        while self.sweep_phase().is_some() {
            let removed = queue.files_removed();
            if measure() <= limit || !self.evict_if_current(removed, queue) {
                break;
            }
        }
        for id in &ids {
            self.release_empty(id);
        }
    }

    // A concurrent confirmation can reclaim the bytes we just counted. Retry
    // the scan before evicting from a different view of the manifest.
    fn evict_if_current(&self, removed: u64, queue: &Queue) -> bool {
        let mut state = lock(&self.state);
        if !state.can_maintain(false) {
            return false;
        }
        if queue.files_removed() != removed {
            return true;
        }
        let mut deleted = false;
        // Location keys are canonical UUIDv7s in oldest-first order.
        for (_, location) in state
            .locations
            .iter_mut()
            .filter(|(id, _)| *id != &self.own)
        {
            deleted = location.files.evict(&FileContext {
                claim: &location.claim,
                queue,
                swept: true,
            });
            if deleted || location.files.oldest_at_limit().is_some() {
                break;
            }
        }
        self.changed(&state);
        deleted
    }

    fn maintain_swept(
        &self,
        id: &str,
        queue: &Queue,
        act: impl FnOnce(&mut Files, &FileContext<'_>) -> bool,
    ) -> bool {
        let mut state = lock(&self.state);
        if !state.can_maintain(false) {
            return false;
        }
        let Some(location) = state.locations.get_mut(id) else {
            return false;
        };
        let ctx = FileContext {
            claim: &location.claim,
            queue,
            swept: true,
        };
        let changed = act(&mut location.files, &ctx);
        self.changed(&state);
        changed
    }
}

#[cfg(test)]
#[path = "sweep_open_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
