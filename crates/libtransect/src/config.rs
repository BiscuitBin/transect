use crate::Error;
use std::time::Duration;
use tokio::sync::Semaphore;

/// The limits of one confluence.
///
/// ```
/// let config = libtransect::Config::default();
/// assert_eq!(config.queue_capacity, 10_000);
/// assert!(config.validate().is_ok());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Config {
    /// Queued rows, across all tables.
    pub queue_capacity: usize,
    /// Queued bytes of values, across all tables: at least twice `max_row_size`.
    pub queue_byte_limit: usize,
    /// Bytes of values in one row; a row of exactly this size is accepted.
    pub max_row_size: usize,
    /// How long a database file stays open after its first stored row.
    pub file_max_age: Duration,
    /// Bytes on disk, file and log, at which a database file closes.
    pub file_max_size: u64,
    /// The limit for one whole push attempt.
    pub push_timeout: Duration,
    /// The first upper bound of the random wait after a failed push.
    pub retry_initial_wait: Duration,
    /// The longest upper bound of that wait: not below `retry_initial_wait`.
    pub retry_max_wait: Duration,
    /// The limit for the end of a run.
    pub shutdown_timeout: Duration,
    /// Bytes on disk for the writer's own files.
    pub run_disk_limit: u64,
    /// Bytes on disk across a root folder.
    pub root_disk_limit: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            queue_capacity: 10_000,
            queue_byte_limit: 64 * 1024 * 1024,
            max_row_size: 256 * 1024,
            file_max_age: Duration::from_mins(5),
            file_max_size: 25 * 1024 * 1024,
            push_timeout: Duration::from_secs(30),
            retry_initial_wait: Duration::from_secs(1),
            retry_max_wait: Duration::from_secs(60),
            shutdown_timeout: Duration::from_secs(2),
            run_disk_limit: 100 * 1024 * 1024,
            root_disk_limit: 1000 * 1024 * 1024,
        }
    }
}

impl Config {
    /// Checks every limit against its minimum, and the two rules that span limits.
    ///
    /// # Errors
    ///
    /// [`Error::Config`] names the first setting that is outside its bounds.
    pub fn validate(&self) -> Result<(), Error> {
        let half_the_queue = self.queue_byte_limit.checked_div(2).unwrap_or_default();
        let refused = [
            // The queue's own channel cannot be made any larger.
            (
                "queue_capacity",
                self.queue_capacity == 0 || self.queue_capacity > Semaphore::MAX_PERMITS,
            ),
            ("max_row_size", self.max_row_size == 0),
            ("queue_byte_limit", half_the_queue < self.max_row_size),
            ("file_max_age", self.file_max_age.is_zero()),
            ("file_max_size", self.file_max_size == 0),
            ("push_timeout", self.push_timeout.is_zero()),
            ("retry_initial_wait", self.retry_initial_wait.is_zero()),
            (
                "retry_max_wait",
                self.retry_max_wait < self.retry_initial_wait,
            ),
            ("shutdown_timeout", self.shutdown_timeout.is_zero()),
            ("run_disk_limit", self.run_disk_limit == 0),
            ("root_disk_limit", self.root_disk_limit == 0),
        ]
        .into_iter()
        .find(|(_, refused)| *refused);
        refused.map_or(Ok(()), |(name, _)| Err(Error::Config(name)))
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;

    fn refused(change: impl FnOnce(&mut Config)) -> Option<&'static str> {
        let mut config = Config::default();
        change(&mut config);
        match config.validate() {
            Ok(()) => None,
            Err(Error::Config(name)) => Some(name),
            Err(other) => panic!("{other}"),
        }
    }

    #[test]
    fn a_limit_of_zero_is_refused_by_name() {
        assert_eq!(refused(|c| c.queue_capacity = 0), Some("queue_capacity"));
        assert_eq!(refused(|c| c.max_row_size = 0), Some("max_row_size"));
        assert_eq!(refused(|c| c.file_max_size = 0), Some("file_max_size"));
        assert_eq!(refused(|c| c.run_disk_limit = 0), Some("run_disk_limit"));
        assert_eq!(refused(|c| c.root_disk_limit = 0), Some("root_disk_limit"));
        let zero = Duration::ZERO;
        assert_eq!(refused(|c| c.file_max_age = zero), Some("file_max_age"));
        assert_eq!(refused(|c| c.push_timeout = zero), Some("push_timeout"));
        assert_eq!(
            refused(|c| c.retry_initial_wait = zero),
            Some("retry_initial_wait")
        );
        assert_eq!(
            refused(|c| c.shutdown_timeout = zero),
            Some("shutdown_timeout")
        );
    }

    #[test]
    fn a_capacity_no_channel_can_have_is_refused() {
        let largest = Semaphore::MAX_PERMITS;
        assert_eq!(refused(|c| c.queue_capacity = largest), None);
        assert_eq!(
            refused(|c| c.queue_capacity = largest + 1),
            Some("queue_capacity")
        );
    }

    #[test]
    fn the_queue_holds_two_of_the_largest_rows() {
        let row = Config::default().max_row_size;
        assert_eq!(refused(|c| c.queue_byte_limit = row * 2), None);
        assert_eq!(
            refused(|c| c.queue_byte_limit = row * 2 - 1),
            Some("queue_byte_limit")
        );
        assert_eq!(
            refused(|c| c.max_row_size = usize::MAX),
            Some("queue_byte_limit")
        );
    }

    #[test]
    fn the_longest_wait_is_not_below_the_first() {
        let first = Config::default().retry_initial_wait;
        assert_eq!(refused(|c| c.retry_max_wait = first), None);
        let shorter = first.saturating_sub(Duration::from_nanos(1));
        assert_eq!(
            refused(|c| c.retry_max_wait = shorter),
            Some("retry_max_wait")
        );
    }
}
