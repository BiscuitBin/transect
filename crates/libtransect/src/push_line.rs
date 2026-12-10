//! Claims share one push and one retry wait across all confluences in a process.
//! An idle claim keeps its place until it completes an attempt.
use crate::{Config, queue::lock};
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

static PROCESS: LazyLock<Arc<Line>> = LazyLock::new(Arc::default);

#[derive(Default)]
struct Line {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    claims: VecDeque<Place>,
    next_id: u64,
    in_flight: Option<u64>,
    generation: u64,
    retry: Retry,
}

struct Place {
    id: u64,
    ready: bool,
}

#[derive(Default)]
struct Retry {
    limit: Option<Duration>,
    waiting: Option<(Instant, Duration)>,
}

impl Retry {
    fn fail(&mut self, config: &Config, now: Instant, random: impl FnOnce(Duration) -> Duration) {
        let cap = self.limit.map_or(config.retry_initial_wait, |last| {
            last.saturating_mul(2)
                .clamp(config.retry_initial_wait, config.retry_max_wait)
        });
        self.limit = Some(cap);
        self.waiting = Some((now, random(cap)));
    }

    fn remaining(&self, now: Instant) -> Option<Duration> {
        let (start, delay) = self.waiting?;
        delay
            .checked_sub(now.saturating_duration_since(start))
            .filter(|d| !d.is_zero())
    }
}

fn jitter(cap: Duration) -> Duration {
    let nanos = fastrand::u128(0..=cap.as_nanos());
    Duration::new(
        u64::try_from(nanos.checked_div(1_000_000_000).unwrap_or_default()).unwrap_or(u64::MAX),
        u32::try_from(nanos.checked_rem(1_000_000_000).unwrap_or_default()).unwrap_or_default(),
    )
}

impl Line {
    fn changed(&self, state: &mut State) {
        state.generation = state.generation.wrapping_add(1);
        self.changed.notify_all();
    }

    fn end_wait(&self) {
        let mut state = lock(&self.state);
        if state.retry.waiting.take().is_some() {
            self.changed(&mut state);
        }
    }

    fn wait(&self, observed: u64, timeout: Duration) {
        let mut state = lock(&self.state);
        if state.generation != observed {
            return;
        }
        let remaining = state.retry.remaining(Instant::now());
        if state.retry.waiting.is_some() && remaining.is_none() {
            state.retry.waiting = None;
            self.changed(&mut state);
            return;
        }
        let timeout = remaining.map_or(timeout, |d| timeout.min(d));
        let _result = self.changed.wait_timeout(state, timeout);
    }
}

/// Read before examining work. A transition in the meantime makes wait return immediately.
pub(crate) fn generation() -> u64 {
    lock(&PROCESS.state).generation
}

pub(crate) fn wait(observed: u64, timeout: Duration) {
    PROCESS.wait(observed, timeout);
}

pub(crate) fn notify() {
    PROCESS.changed(&mut lock(&PROCESS.state));
}

pub(crate) fn end_wait() {
    PROCESS.end_wait();
}

pub(crate) struct Ticket {
    line: Arc<Line>,
    id: u64,
}

impl Ticket {
    pub(crate) fn join() -> Self {
        Self::on(Arc::clone(&PROCESS))
    }

    fn on(line: Arc<Line>) -> Self {
        let mut state = lock(&line.state);
        let id = state.next_id;
        state.next_id = id.wrapping_add(1);
        state.claims.push_back(Place { id, ready: false });
        drop(state);
        Self { line, id }
    }

    pub(crate) fn ready(&self, ready: bool) {
        let mut state = lock(&self.line.state);
        if let Some(place) = state.claims.iter_mut().find(|p| p.id == self.id)
            && place.ready != ready
        {
            place.ready = ready;
            self.line.changed(&mut state);
        }
    }

    pub(crate) fn try_begin(&self) -> Option<Permit> {
        let mut state = lock(&self.line.state);
        if state.in_flight.is_some()
            || state.retry.remaining(Instant::now()).is_some()
            || state.claims.iter().find(|p| p.ready)?.id != self.id
        {
            return None;
        }
        state.in_flight = Some(self.id);
        Some(Permit {
            line: Arc::clone(&self.line),
            id: self.id,
            active: true,
        })
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let mut state = lock(&self.line.state);
        state.claims.retain(|p| p.id != self.id);
        self.line.changed(&mut state);
    }
}

/// Dropping a reserved slot without starting its request leaves the claim's place unchanged.
pub(crate) struct Permit {
    line: Arc<Line>,
    id: u64,
    active: bool,
}

impl Permit {
    pub(crate) fn finish(self, failed: bool, settings: &Config) {
        self.finish_at(failed.then_some(settings), Instant::now(), jitter);
    }

    fn finish_at(
        mut self,
        failure: Option<&Config>,
        now: Instant,
        random: impl FnOnce(Duration) -> Duration,
    ) {
        let mut state = lock(&self.line.state);
        if let Some(config) = failure {
            state.retry.fail(config, now, random);
        } else {
            state.retry = Retry::default();
        }
        if let Some(i) = state.claims.iter().position(|p| p.id == self.id)
            && let Some(place) = state.claims.remove(i)
        {
            state.claims.push_back(place);
        }
        self.active = false;
        state.in_flight = None;
        self.line.changed(&mut state);
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        if self.active {
            let mut state = lock(&self.line.state);
            state.in_flight = None;
            self.line.changed(&mut state);
        }
    }
}

#[cfg(test)]
#[path = "push_line_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
