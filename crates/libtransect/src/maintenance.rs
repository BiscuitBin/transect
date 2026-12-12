//! The run gate serializes file transitions, deletion accounting and shutdown.
//! `DuckDB` calls and network requests run outside it while retaining their claim.
use crate::{
    Error,
    claim::Claim,
    files::Files,
    push_line::{Line, Ticket},
    queue::{Queue, Shutdown, lock},
    session::Session,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Condvar, Mutex, OnceLock},
};

#[path = "maintenance_push.rs"]
mod pushing;
#[path = "sweep_limit.rs"]
mod sweep_limit;
#[path = "maintenance_sweep.rs"]
mod sweeping;

struct Location {
    claim: Arc<Claim>,
    files: Files,
    ticket: Ticket,
    inspecting: bool,
}

impl Location {
    fn new(claim: Arc<Claim>, inspecting: bool, ticket: Ticket) -> Self {
        Self {
            claim,
            inspecting,
            files: Files::default(),
            ticket,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FinalPush {
    Off,
    AwaitingDrain,
    Drained,
}

impl FinalPush {
    const fn enabled(self) -> bool {
        !matches!(self, Self::Off)
    }
}

struct State {
    locations: BTreeMap<String, Location>,
    shutdown: Arc<OnceLock<Shutdown>>,
    ended: bool,
    writer_finished: bool,
    final_push: FinalPush,
    final_sweep_done: bool,
}

impl State {
    fn working(&self) -> bool {
        !self.ended && !self.shutdown.get().is_some_and(|s| s.remaining().is_zero())
    }

    fn can_maintain(&self, own: bool) -> bool {
        self.working() && (own || self.shutdown.get().is_none() || self.final_push.enabled())
    }

    fn can_push(&self) -> bool {
        self.working()
            && (self.shutdown.get().is_none()
                || (self.final_push.enabled() && self.writer_finished))
    }

    fn done(&self) -> bool {
        self.writer_finished
            && (!self.final_push.enabled()
                || (self.final_sweep_done
                    && self.locations.values().all(|loc| !loc.files.pending())))
    }
}

pub(crate) struct Maintenance {
    own: String,
    line: Arc<Line>,
    shutdown: Arc<OnceLock<Shutdown>>,
    state: Mutex<State>,
    wake: Condvar,
}

impl Maintenance {
    pub(crate) fn new(
        claim: Arc<Claim>,
        sweep: bool,
        final_push: bool,
        line: Arc<Line>,
    ) -> Arc<Self> {
        let own = claim.id.clone();
        let locations = BTreeMap::from([(own.clone(), Location::new(claim, false, line.join()))]);
        let shutdown = Arc::new(OnceLock::new());
        Arc::new(Self {
            own,
            line,
            shutdown: Arc::clone(&shutdown),
            wake: Condvar::new(),
            state: Mutex::new(State {
                shutdown,
                ended: false,
                writer_finished: false,
                final_push: if final_push {
                    FinalPush::AwaitingDrain
                } else {
                    FinalPush::Off
                },
                final_sweep_done: !sweep,
                locations,
            }),
        })
    }

    fn changed(&self, s: &State) {
        let eligible = s.can_push();
        for location in s.locations.values() {
            location
                .ticket
                .ready(eligible && location.files.ready().is_some());
        }
        self.wake.notify_all();
        self.line.notify();
    }

    fn closing_changed(&self, s: &mut State) {
        self.changed(s);
        if s.final_push == FinalPush::AwaitingDrain && s.shutdown.get().is_some() && s.can_push() {
            s.final_push = FinalPush::Drained;
            self.line.end_wait();
        }
    }

    pub(crate) fn while_working<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        let s = lock(&self.state);
        s.working().then(f)
    }

    pub(crate) fn with_location<T>(
        &self,
        id: &str,
        act: impl FnOnce(&mut Files) -> T,
    ) -> Option<T> {
        let mut s = lock(&self.state);
        if !s.can_maintain(self.own == id) {
            return None;
        }
        let result = act(&mut s.locations.get_mut(id)?.files);
        self.changed(&s);
        Some(result)
    }

    pub(crate) fn local_bytes(&self) -> Option<u64> {
        let s = lock(&self.state);
        let loc = s.locations.get(&self.own)?;
        Some(loc.files.size(&loc.claim))
    }

    pub(crate) fn writer_finished(&self, claim: Arc<Claim>) {
        let mut s = lock(&self.state);
        if s.ended {
            let _ = claim.remove_empty();
            return;
        }
        drop(claim);
        s.writer_finished = true;
        self.closing_changed(&mut s);
    }

    /// Linearize `BeginClosing` and file reservations, then let workers drain.
    pub(crate) fn close(&self, session: &Session, limit: Shutdown) -> Result<(), Error> {
        // Stop admission and new maintenance before waiting for an unlink
        // that was already inside the gate. The same elapsed limit applies.
        let _ = self.shutdown.set(limit);
        session.queue.close(limit);
        let mut s = lock(&self.state);
        self.closing_changed(&mut s);
        let (mut s, _) = self
            .wake
            .wait_timeout_while(s, limit.remaining(), |s| !s.done())
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let timed_out = !s.done() || limit.remaining().is_zero();
        self.end_locked(&mut s, session);
        if timed_out {
            Err(Error::ShutdownTimeout)
        } else {
            Ok(())
        }
    }

    fn end_locked(&self, s: &mut State, session: &Session) {
        s.ended = true;
        if let Some(loc) = s.locations.get(&self.own) {
            let bytes = loc.files.size(&loc.claim);
            session.queue.account(|stats| {
                stats.set_size(bytes);
                Vec::new()
            });
            if s.writer_finished && loc.files.empty() {
                let _ = loc.claim.remove_empty();
            }
        }
        session.finish();
        // Only workers actually opening, storing or pushing retain a claim.
        s.locations.clear();
        self.changed(s);
    }

    pub(crate) fn abort_start(&self, session: &Session) {
        let mut s = lock(&self.state);
        // Startup launches the writer last. A failed spawn leaves no writer.
        s.writer_finished = true;
        self.end_locked(&mut s, session);
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;
    use crate::{Config, files::FileContext, logging::Silent, store::FileRows};
    use std::{
        collections::BTreeMap,
        fs,
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };

    fn hold_delete(
        m: &Maintenance,
        claim: &Claim,
        queue: &Queue,
        inside: &mpsc::Sender<()>,
        blocked: &mpsc::Receiver<()>,
    ) {
        m.with_location(&claim.id, |files| {
            files.seal(
                1,
                FileRows {
                    tables: BTreeMap::from([(("jobs".into(), "ticks".into()), 1)]),
                    highest: 1,
                },
            );
            inside.send(()).unwrap();
            blocked.recv_timeout(Duration::from_secs(2)).unwrap();
            assert!(files.evict(&FileContext {
                claim,
                queue,
                swept: false
            }));
        });
    }

    #[test]
    fn begin_closing_stops_writes_and_waits_for_delete_accounting_under_the_gate() {
        let root = std::env::temp_dir().join(uuid::Uuid::now_v7().to_string());
        let claim = Arc::new(Claim::create(&root).unwrap());
        let m = Maintenance::new(claim.clone(), false, false, Arc::default());
        let s = Session::new(
            &Config::default(),
            Arc::new(Silent),
            claim.id.clone(),
            Some(m.clone()),
        );
        s.queue.open_table(&crate::TableDefinition::time_series(
            "jobs",
            "ticks",
            vec![],
        ));
        m.writer_finished(claim.clone());
        fs::write(claim.file(1), [7]).unwrap();
        thread::scope(|scope| {
            let (inside, entered) = mpsc::channel();
            let (unblock, blocked) = mpsc::channel();
            let (ended, result) = mpsc::channel();
            let (m, s, claim) = (&m, &s, &claim);
            scope.spawn(move || hold_delete(m, claim, &s.queue, &inside, &blocked));
            entered.recv_timeout(Duration::from_secs(2)).unwrap();
            scope.spawn(move || {
                ended
                    .send(m.close(s, Shutdown::new(Duration::from_secs(2))))
                    .unwrap();
            });
            let until = Instant::now() + Duration::from_secs(2);
            while !s.queue.closing() {
                assert!(Instant::now() < until);
                thread::yield_now();
            }
            assert!(matches!(result.try_recv(), Err(mpsc::TryRecvError::Empty)));
            unblock.send(()).unwrap();
            result
                .recv_timeout(Duration::from_secs(2))
                .unwrap()
                .unwrap();
        });
        assert_eq!(
            s.snapshot()
                .table("jobs", "ticks")
                .unwrap()
                .failures
                .lost_after_store,
            1
        );
        assert!(!claim.path.exists());
        assert_eq!(m.while_working(|| true), None);
        fs::remove_dir(root).unwrap();
    }
}
