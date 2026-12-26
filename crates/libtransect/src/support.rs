//! What the tests of several modules share.

use std::{sync::mpsc, thread, time::Duration};

/// Makes a call that must not wait, in a thread of its own: one that hangs fails the
/// test instead of holding it up for ever.
pub(crate) fn in_time<T: Send + 'static>(call: impl FnOnce() -> T + Send + 'static) -> T {
    let (answer, answered) = mpsc::channel();
    thread::spawn(move || answer.send(call()));
    answered.recv_timeout(Duration::from_secs(10)).unwrap()
}
