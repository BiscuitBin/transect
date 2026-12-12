use super::{Claim, Location, Maintenance, lock};
use crate::store;
use std::{io, path::Path, sync::Arc, time::Duration};

impl Maintenance {
    pub(super) fn inspect_file(&self, path: &Path) -> io::Result<store::FileRows> {
        store::inspect_with(path, |wal| self.remove_unreplayed_log(wal))
    }

    pub(crate) fn remove_unreplayed_log(&self, wal: &Path) -> io::Result<()> {
        // The engine open may have outlasted the run. Serialize only the
        // explicit unlink with the end of establish.
        self.while_working(|| store::remove_unreplayed_log(wal))
            .unwrap_or_else(|| Err(io::Error::other("run ended during WAL recovery")))
    }

    pub(crate) fn sweep_phase(&self) -> Option<bool> {
        let s = lock(&self.state);
        s.can_maintain(false).then_some(s.shutdown.get().is_some())
    }

    pub(crate) fn while_sweeping<T>(&self, act: impl FnOnce() -> T) -> Option<T> {
        let s = lock(&self.state);
        s.can_maintain(false).then(act)
    }

    pub(crate) fn contains(&self, id: &str) -> bool {
        lock(&self.state).locations.contains_key(id)
    }

    pub(crate) fn register(&self, claim: Arc<Claim>) -> bool {
        let mut s = lock(&self.state);
        if !s.can_maintain(false) || s.locations.contains_key(&claim.id) {
            return false;
        }
        s.locations.insert(
            claim.id.clone(),
            Location::new(claim, true, self.line.join()),
        );
        self.changed(&s);
        true
    }

    pub(crate) fn release_empty(&self, id: &str) {
        let mut s = lock(&self.state);
        if let Some(loc) = s.locations.get_mut(id) {
            loc.inspecting = false;
        }
        s.release_empty(id, &self.own);
        self.changed(&s);
    }

    pub(crate) fn after_scan(&self, final_scan: bool, interval: Duration) -> bool {
        let mut s = lock(&self.state);
        if final_scan {
            s.final_sweep_done = true;
            self.changed(&s);
            return false;
        }
        let (s, _) = self
            .wake
            .wait_timeout_while(s, interval, |s| s.working() && s.shutdown.get().is_none())
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        s.can_maintain(false)
    }
}

impl super::State {
    pub(super) fn release_empty(&mut self, id: &str, own: &str) {
        if id == own || !self.can_maintain(false) {
            return;
        }
        if let Some(loc) = self.locations.get(id)
            && !loc.inspecting
            && loc.files.empty()
        {
            let _ = loc.claim.remove_empty();
            self.locations.remove(id);
        }
    }
}
