//! Waiting on the background thread: for a deadline, for the end of the run, and at
//! random.

use std::{future::pending, ops::Range, time::Duration};
use tokio::{
    sync::watch,
    time::{Instant, sleep, sleep_until, timeout},
};

/// Longer than any time that a host means, and short enough to add to any instant.
pub(crate) const LONGEST: Duration = Duration::from_hours(24 * 365);

/// What the background thread sees of the end of its run: `None` while the run is in
/// force, then the instant by which it must have ended.
#[derive(Clone, Debug)]
pub(crate) struct Stopping(pub(crate) watch::Receiver<Option<Instant>>);

impl Stopping {
    pub(crate) fn is_asked(&self) -> bool {
        self.0.borrow().is_some()
    }

    /// Whether the run's limit has passed, so that nobody waits for its work any more.
    pub(crate) fn is_over(&self) -> bool {
        let limit = *self.0.borrow();
        limit.is_some_and(|limit| limit <= Instant::now())
    }

    /// Waits until the run is asked to end, and returns its limit. Without a host that
    /// could still ask, it waits for ever.
    pub(crate) async fn asked(&mut self) -> Option<Instant> {
        let limit = self.0.wait_for(Option::is_some).await.ok();
        match limit.and_then(|limit| *limit) {
            None => pending().await,
            limit => limit,
        }
    }

    /// The work's output, or `None` if the run's limit passes first. The end can be asked
    /// for while the work runs.
    #[expect(
        clippy::integer_division_remainder_used,
        reason = "tokio::select! expands to a `%` by its constant count of branches"
    )]
    pub(crate) async fn within_limit<F: Future>(&mut self, work: F) -> Option<F::Output> {
        let limit_passed = async {
            match self.asked().await {
                Some(limit) => sleep_until(limit).await,
                None => pending().await,
            }
        };
        tokio::select! {
            biased;
            output = work => Some(output),
            () = limit_passed => None,
        }
    }

    /// Waits a random time of at most `longest` between two tries. Being asked to end cuts
    /// the wait short once.
    pub(crate) async fn pause(&mut self, longest: Duration) {
        let wait = random_share(longest, 0.5..1.0);
        if self.is_asked() {
            sleep(wait).await;
        } else {
            timeout(wait, self.asked()).await.ok();
        }
    }
}

/// A random time between two shares of another.
pub(crate) fn random_share(of: Duration, shares: Range<f64>) -> Duration {
    let share = fastrand::f64().mul_add(shares.end - shares.start, shares.start);
    Duration::try_from_secs_f64(of.as_secs_f64() * share).unwrap_or(of)
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;

    const SHORT: Duration = Duration::from_millis(20);
    const LONG: Duration = Duration::from_secs(20);

    #[tokio::test]
    async fn work_is_given_up_at_a_limit_that_is_set_while_it_runs() {
        let (stop, stopping) = watch::channel(None);
        let mut stopping = Stopping(stopping);
        let ask = async {
            sleep(SHORT).await;
            stop.send_replace(Some(Instant::now() + SHORT));
        };
        let start = Instant::now();
        let (outcome, ()) = tokio::join!(stopping.within_limit(pending::<()>()), ask);
        assert_eq!(outcome, None);
        assert!(start.elapsed() >= SHORT * 2);
        // Finished work counts, even at a limit that has passed.
        assert_eq!(stopping.within_limit(async { 7 }).await, Some(7));
    }

    #[tokio::test]
    async fn work_goes_on_without_a_limit() {
        let (stop, stopping) = watch::channel(None);
        let mut stopping = Stopping(stopping);
        drop(stop);
        let work = async {
            sleep(SHORT).await;
            7
        };
        assert_eq!(stopping.within_limit(work).await, Some(7));
        assert!(timeout(SHORT, stopping.asked()).await.is_err());
    }

    #[tokio::test]
    async fn a_pause_is_cut_short_by_the_end_only_once() {
        let (stop, stopping) = watch::channel(None);
        let mut stopping = Stopping(stopping);
        let ask = async { stop.send_replace(Some(Instant::now())) };
        let start = Instant::now();
        tokio::join!(stopping.pause(LONG), ask);
        assert!(start.elapsed() < LONG / 2);
        let start = Instant::now();
        stopping.pause(SHORT).await;
        assert!(start.elapsed() >= SHORT / 2);
    }

    #[test]
    fn a_random_share_stays_between_its_bounds() {
        let shares: Vec<_> = (0..1000).map(|_| random_share(LONG, 0.8..1.2)).collect();
        assert!(
            shares
                .iter()
                .all(|share| (LONG * 4 / 5..=LONG * 6 / 5).contains(share))
        );
        assert!(shares.iter().any(|share| *share < LONG));
        assert!(shares.iter().any(|share| *share > LONG));
        assert_eq!(random_share(Duration::MAX, 2.0..3.0), Duration::MAX);
    }
}
