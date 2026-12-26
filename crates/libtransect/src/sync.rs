//! Locks and the clock.

use std::{
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicI64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

/// Takes a lock whether or not another thread panicked while it held it: a host's
/// write must not fail because an earlier one did.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// UTC microseconds since the Unix epoch. Within one process no reading is lower than
/// an earlier one, whatever happens to the system's clock.
pub(crate) fn now_micros() -> i64 {
    static LATEST: AtomicI64 = AtomicI64::new(0);
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    // The highest value reads back from the store as infinity.
    let reading = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX - 1);
    never_back(&LATEST, reading)
}

fn never_back(latest: &AtomicI64, reading: i64) -> i64 {
    latest.fetch_max(reading, Ordering::Relaxed).max(reading)
}

#[cfg(test)]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn the_clock_never_goes_back() {
        let latest = AtomicI64::new(0);
        let readings = [5, 9, 7, 9, 10].map(|reading| never_back(&latest, reading));
        assert_eq!(readings, [5, 9, 9, 9, 10]);
        let before = now_micros();
        assert!(now_micros() >= before);
        // Microseconds, whatever the date.
        assert!((1_600_000_000_000_000..10_000_000_000_000_000).contains(&before));
    }

    #[test]
    fn a_panic_does_not_close_a_lock() {
        let mutex = Mutex::new(1);
        let result = thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _held = lock(&mutex);
                    panic!("on purpose");
                })
                .join()
        });
        assert!(result.is_err());
        assert_eq!(*lock(&mutex), 1);
    }
}
