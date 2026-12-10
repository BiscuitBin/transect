use std::time::Duration;

use crate::Error;

/// Resource and elapsed-time limits shared by runs of a confluence.
///
/// ```
/// use libtransect::Config;
/// let limits = Config::default();
/// assert_eq!(limits.file_max_size, 25 * 1024 * 1024);
/// assert!(limits.validate().is_ok());
/// ```
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Config {
    /// Maximum number of waiting rows.
    pub queue_capacity: usize,
    /// Maximum total queued value bytes.
    pub queue_byte_limit: usize,
    /// Maximum value bytes in one write.
    pub max_row_size: usize,
    /// Maximum elapsed time from the first stored row in a file.
    pub file_max_age: Duration,
    /// Target maximum file and log bytes before rotation.
    pub file_max_size: usize,
    /// Interval between searches for leftover files.
    pub sweep_interval: Duration,
    /// Elapsed time allowed for one HTTP attempt.
    pub push_timeout: Duration,
    /// Initial upper bound on the retry delay.
    pub retry_initial_wait: Duration,
    /// Maximum upper bound on the retry delay.
    pub retry_max_wait: Duration,
    /// Total elapsed time allowed for draining, closing and final push.
    pub shutdown_timeout: Duration,
    /// Space limit for an active run, in bytes.
    pub run_disk_limit: u64,
    /// Space limit across the producer root, in bytes.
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
            sweep_interval: Duration::from_secs(5),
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
    /// Check all individual limits and their relationships.
    ///
    /// # Errors
    /// Returns a configuration error for a zero limit or inconsistent bounds.
    pub fn validate(&self) -> Result<(), Error> {
        for (name, zero) in [
            ("queue_capacity", self.queue_capacity == 0),
            ("max_row_size", self.max_row_size == 0),
            ("file_max_size", self.file_max_size == 0),
            ("run_disk_limit", self.run_disk_limit == 0),
            ("root_disk_limit", self.root_disk_limit == 0),
            ("file_max_age", self.file_max_age.is_zero()),
            ("push_timeout", self.push_timeout.is_zero()),
            ("sweep_interval", self.sweep_interval.is_zero()),
            ("retry_initial_wait", self.retry_initial_wait.is_zero()),
            ("shutdown_timeout", self.shutdown_timeout.is_zero()),
        ] {
            if zero {
                return Err(Error::Config(name));
            }
        }
        if self.max_row_size > self.queue_byte_limit.checked_div(2).unwrap_or_default() {
            return Err(Error::Config("queue_byte_limit"));
        }
        if self.retry_max_wait < self.retry_initial_wait {
            return Err(Error::Config("retry_max_wait"));
        }
        Ok(())
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;
    #[test]
    fn create_confluence_refuses_invalid_limits() {
        let good = Config::default();
        assert_eq!(good.queue_capacity, 10_000);
        assert!(good.validate().is_ok());
        let invalid = [
            Config {
                queue_capacity: 0,
                ..good
            },
            Config {
                queue_byte_limit: 0,
                ..good
            },
            Config {
                max_row_size: 0,
                ..good
            },
            Config {
                file_max_size: 0,
                ..good
            },
            Config {
                run_disk_limit: 0,
                ..good
            },
            Config {
                root_disk_limit: 0,
                ..good
            },
        ];
        for config in invalid {
            assert!(config.validate().is_err());
        }
    }
    #[test]
    fn create_confluence_checks_deadlines_and_relationships() {
        let good = Config::default();
        let invalid = [
            Config {
                file_max_age: Duration::ZERO,
                ..good
            },
            Config {
                sweep_interval: Duration::ZERO,
                ..good
            },
            Config {
                push_timeout: Duration::ZERO,
                ..good
            },
            Config {
                retry_initial_wait: Duration::ZERO,
                ..good
            },
            Config {
                retry_max_wait: Duration::ZERO,
                ..good
            },
            Config {
                shutdown_timeout: Duration::ZERO,
                ..good
            },
            Config {
                queue_byte_limit: good.max_row_size * 2 - 1,
                ..good
            },
            Config {
                max_row_size: usize::MAX,
                ..good
            },
            Config {
                retry_max_wait: Duration::from_millis(999),
                ..good
            },
        ];
        for config in invalid {
            assert!(config.validate().is_err());
        }
        assert!(
            Config {
                queue_byte_limit: 2 * good.max_row_size,
                retry_max_wait: good.retry_initial_wait,
                ..good
            }
            .validate()
            .is_ok()
        );
    }
}
