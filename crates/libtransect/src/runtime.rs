//! The one thread of a production run, and what the run is on its root folder. Nobody
//! configures that: the run that has the root's lock is the writer.

use crate::{
    Config, Role,
    consumer::{Consumer, consume},
    files::Root,
    run::Work,
};
use std::{io, path::Path, thread, time::Duration};
use tokio::runtime::{Builder, Runtime};

/// Of these threads the store uses one, a call given up at the end of the run may still
/// hold another, looking up the receiver's name takes one and reading a file the last. None
/// is there before it is needed, and an idle one goes after ten seconds.
const BLOCKING_THREADS: usize = 4;

/// The first and the last bound of the random wait between two tries for the lock.
const FIRST_WAIT: Duration = Duration::from_millis(10);
const LAST_WAIT: Duration = Duration::from_millis(500);

/// Checks the root folder, and starts the thread that does all the work of a run.
pub(crate) fn start(work: Work, folder: &Path, config: Config) -> io::Result<()> {
    start_in(Root::prepare(folder)?, work, config)
}

pub(crate) fn start_in(root: Root, work: Work, config: Config) -> io::Result<()> {
    let runtime = make_runtime()?;
    thread::Builder::new()
        .name("transect".to_owned())
        .spawn(move || run_thread(runtime, work, root, config))?;
    Ok(())
}

fn make_runtime() -> io::Result<Runtime> {
    Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .max_blocking_threads(BLOCKING_THREADS)
        .thread_name("transect-blocking")
        .build()
}

/// Nobody joins this thread. The host waits for its last word instead, and not for long.
fn run_thread(runtime: Runtime, work: Work, root: Root, config: Config) {
    let finished = work.finished.clone();
    let mut stopping = work.stopping.clone();
    // A task of its own, so that a panic in it ends the task and nothing else.
    let role = runtime.spawn(play(work, root, config));
    // This one limit covers every wait of the role: past it, all it has is dropped.
    runtime.block_on(stopping.within_limit(role));
    // Drops the role without waiting for a store call that is still running. That call and
    // the open file each have their own hold on the root's lock.
    runtime.shutdown_background();
    // The host may have stopped waiting, which is not an error.
    finished.try_send(()).ok();
}

/// Finds the run its role and does that until the run ends.
async fn play(mut work: Work, root: Root, config: Config) {
    if win_lock(&mut work, &root).await {
        work.state.set_role(Role::Writer);
        consume(Consumer::new(work, root, config)).await;
    }
}

/// Tries for the lock until this run has it. Rows wait in the run's queue for as long, and
/// it gives up only when the run is ending and has none.
async fn win_lock(work: &mut Work, root: &Root) -> bool {
    let mut bound = FIRST_WAIT;
    while !root.try_lock() {
        work.stopping.pause(bound).await;
        if work.stopping.is_asked() {
            work.queue.close();
            if work.queue.is_empty() {
                return false;
            }
        }
        bound = bound.saturating_mul(2).min(LAST_WAIT);
    }
    true
}

#[cfg(test)]
#[path = "runtime_tests.rs"]
#[expect(
    clippy::disallowed_macros,
    reason = "a failing test assertion should panic"
)]
mod tests;
