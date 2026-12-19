//! Prototype c6: Zero-`Arc` intra-task structured concurrency with `futures-concurrency`.
//!
//! Tests whether `futures_concurrency::future::TryJoin` on a `Vec` of async blocks can
//! execute a dynamic runtime-sized batch of concurrent operations that borrow stack-local
//! `&T` and disjoint `&mut T` slices directly without `'static` bounds, `Arc`, or `Mutex`
//! in user code—and resolve early on error while dropping pending sibling futures when
//! the `TryJoin` future is dropped.

#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use futures_concurrency::prelude::*;

/// Exact `&'static str` error returned when the configured failing item fails.
pub const ITEM_FAILED_ERR: &str = "simulated failure on item 3";

/// Non-`Clone` local context allocated on the stack of [`process_batch`].
///
/// The struct owns a `String` (so the type `LocalContext` itself is `'static`),
/// while the shared references `&local_ctx` borrowed by each concurrent future
/// have a non-`'static` stack-local lifetime tied to [`process_batch`]'s frame.
#[derive(Debug)]
struct LocalContext {
    prefix: String,
}

/// Parameters controlling a batch run.
#[derive(Debug, Clone, Copy)]
pub struct BatchConfig {
    /// Number of concurrent operations to launch (runtime-sized).
    pub batch_size: usize,
    /// Simulated async I/O duration for non-failing items.
    pub item_delay: Duration,
    /// Optional index of an item that fails instead of writing its result slot.
    pub fail_index: Option<usize>,
    /// Simulated async I/O duration before the failing item returns `Err`.
    pub fail_delay: Duration,
}

/// Per-item lifecycle observations recorded via disjoint `&mut` borrows.
///
/// Uses plain `&mut` references (no `Arc`, no `Mutex`, no `Cell`, no atomics)
/// to prove concurrent overlap (`started_at`, `completed_at`) and dropping
/// (`dropped`, `dropped_at`) before [`process_batch`] returns.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ItemLifecycle {
    /// Set to `true` when the item's future starts polling (before awaiting `sleep`).
    pub started: bool,
    /// Real wall-clock timestamp recorded immediately before awaiting `sleep`.
    pub started_at: Option<Instant>,
    /// Set to `true` only if the item finishes its `sleep` and populates its output slot.
    pub completed: bool,
    /// Real wall-clock timestamp recorded immediately after `sleep` completes.
    pub completed_at: Option<Instant>,
    /// Set to `true` by [`DropGuard::drop`] when the item's future is dropped.
    pub dropped: bool,
    /// Real wall-clock timestamp recorded inside [`DropGuard::drop`].
    pub dropped_at: Option<Instant>,
}

/// Drop guard held inside each item's async block to record the exact moment
/// the future is dropped (either upon completion or upon cancellation).
struct DropGuard<'a> {
    lifecycle: &'a mut ItemLifecycle,
}

impl Drop for DropGuard<'_> {
    fn drop(&mut self) {
        self.lifecycle.dropped = true;
        self.lifecycle.dropped_at = Some(Instant::now());
    }
}

/// Execute `config.batch_size` concurrent async operations that hold non-`'static`
/// stack-local borrows of `&local_ctx` and disjoint `&mut Option<String>` output slots
/// from a stack-local `Vec<Option<String>>`.
///
/// Callers may optionally pass a caller-stack-borrowed `&mut [ItemLifecycle]` slice
/// (length `config.batch_size`) and `&mut Option<Instant>` to observe when each future
/// started, completed, and was dropped relative to the temporary `TryJoin` value being
/// dropped at the end of `.try_join().await` inside `process_batch`.
pub async fn process_batch(
    prefix: &str,
    config: BatchConfig,
    lifecycles: Option<&mut [ItemLifecycle]>,
    after_try_join: Option<&mut Option<Instant>>,
) -> Result<Vec<Option<String>>, &'static str> {
    if let Some(ref slice) = lifecycles
        && slice.len() != config.batch_size
    {
        return Err("lifecycles slice length must match batch_size");
    }

    // Stack-local, non-Clone context; `&local_ctx` borrows below are non-'static.
    let local_ctx = LocalContext {
        prefix: prefix.to_owned(),
    };

    // Stack-local results vector, split into disjoint non-'static `&mut Option<String>` slots.
    let mut results: Vec<Option<String>> = vec![None; config.batch_size];

    let mut local_lifecycles: Vec<ItemLifecycle> = if lifecycles.is_none() {
        vec![ItemLifecycle::default(); config.batch_size]
    } else {
        Vec::new()
    };
    let lifecycle_slice: &mut [ItemLifecycle] = match lifecycles {
        Some(slice) => slice,
        None => &mut local_lifecycles,
    };

    // Build a dynamic Vec of concrete async blocks borrowing `&local_ctx` and
    // disjoint `&mut Option<String>` / `&mut ItemLifecycle` references.
    let futures: Vec<_> = results
        .iter_mut()
        .zip(lifecycle_slice.iter_mut())
        .enumerate()
        .map(|(index, (slot, lifecycle))| {
            let ctx = &local_ctx;
            let should_fail = config.fail_index == Some(index);
            let delay = if should_fail {
                config.fail_delay
            } else {
                config.item_delay
            };

            async move {
                let guard = DropGuard { lifecycle };
                guard.lifecycle.started = true;
                guard.lifecycle.started_at = Some(Instant::now());

                tokio::time::sleep(delay).await;

                if should_fail {
                    return Err(ITEM_FAILED_ERR);
                }

                *slot = Some(format!("{}-{index}", ctx.prefix));
                guard.lifecycle.completed = true;
                guard.lifecycle.completed_at = Some(Instant::now());
                Ok::<(), &'static str>(())
            }
        })
        .collect();

    // Concurrently poll all futures via `futures_concurrency::future::TryJoin::try_join`
    // (brought into scope by `futures_concurrency::prelude::*`).
    // Because `futures.try_join()` is a temporary consumed by `.await`, its `PinnedDrop`
    // runs at the end of this statement, dropping all remaining pending siblings on `Err`.
    let outcome = futures.try_join().await;

    // Immediately after `.try_join().await`, all borrows of `local_ctx`, `results`,
    // and `lifecycle_slice` have ended; the check below verifies at runtime that every
    // item's `DropGuard` actually ran before `process_batch` returns.
    let join_finished_at = Instant::now();
    if let Some(slot) = after_try_join {
        *slot = Some(join_finished_at);
    }

    if !lifecycle_slice.iter().all(|item| item.dropped) {
        return Err("sibling future was not dropped before process_batch returned");
    }

    outcome?;
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::future::Future;
    use std::pin::Pin;
    use std::task::{Context, Poll};

    fn assert_send<F: Future + Send>(fut: F) -> F {
        fut
    }

    #[tokio::test]
    async fn happy_path_concurrent_stack_borrowing() {
        let batch_size = 10;
        let config = BatchConfig {
            batch_size,
            item_delay: Duration::from_millis(40),
            fail_index: None,
            fail_delay: Duration::ZERO,
        };

        // Non-'static stack-local borrows passed into `process_batch`.
        let prefix = String::from("batch");
        let mut lifecycles = vec![ItemLifecycle::default(); batch_size];
        let mut after_try_join = None;

        let start = Instant::now();
        let results = assert_send(process_batch(
            &prefix,
            config,
            Some(&mut lifecycles),
            Some(&mut after_try_join),
        ))
        .await
        .expect("happy path batch should succeed");
        let returned_at = Instant::now();
        let elapsed = returned_at.duration_since(start);

        // Real wall-clock bound: must be well below 400ms sequential (prompt bound: < 180ms).
        assert!(
            elapsed < Duration::from_millis(180),
            "expected concurrent completion under 180ms (vs 400ms sequential), took {elapsed:?}"
        );
        // Sanity check only (guards against a paused clock); overlap is proved below via per-item timestamps.
        assert!(
            elapsed >= Duration::from_millis(35),
            "expected real >= 40ms sleep (not paused clock), took {elapsed:?}"
        );

        let expected: Vec<Option<String>> = (0..batch_size)
            .map(|i| Some(format!("batch-{i}")))
            .collect();
        assert_eq!(results, expected);

        let join_finished_at = after_try_join.expect("after_try_join timestamp must be recorded");
        assert!(join_finished_at <= returned_at);

        let mut latest_started: Option<Instant> = None;
        let mut earliest_completed: Option<Instant> = None;
        let mut min_item_duration = Duration::MAX;

        for (i, lifecycle) in lifecycles.iter().enumerate() {
            assert!(lifecycle.started, "item {i} should have started");
            assert!(lifecycle.completed, "item {i} should have completed");
            assert!(lifecycle.dropped, "item {i} should have been dropped");
            let started_at = lifecycle
                .started_at
                .expect("started_at timestamp must be recorded");
            let completed_at = lifecycle
                .completed_at
                .expect("completed_at timestamp must be recorded");
            let item_duration = completed_at.duration_since(started_at);
            assert!(
                item_duration >= Duration::from_millis(40),
                "item {i} slept less than 40ms: {item_duration:?}"
            );
            min_item_duration = min_item_duration.min(item_duration);
            latest_started = Some(match latest_started {
                Some(prev) => prev.max(started_at),
                None => started_at,
            });
            earliest_completed = Some(match earliest_completed {
                Some(prev) => prev.min(completed_at),
                None => completed_at,
            });

            let dropped_at = lifecycle
                .dropped_at
                .expect("dropped_at timestamp must be recorded");
            assert!(
                dropped_at <= join_finished_at,
                "item {i} dropped after temporary TryJoin was dropped"
            );
        }

        let latest_started = latest_started.expect("batch_size > 0");
        let earliest_completed = earliest_completed.expect("batch_size > 0");
        assert!(
            latest_started < earliest_completed,
            "all {batch_size} items must be in flight simultaneously (latest_started={:?} after start, earliest_completed={:?} after start)",
            latest_started.duration_since(start),
            earliest_completed.duration_since(start)
        );

        eprintln!(
            "[happy_path] batch_size={batch_size} elapsed={elapsed:?} latest_started={:?} earliest_completed={:?} min_item_duration={min_item_duration:?} (sequential=400ms, bound=<180ms)",
            latest_started.duration_since(start),
            earliest_completed.duration_since(start),
        );
    }

    #[tokio::test]
    async fn short_circuit_error_drops_siblings_before_return() {
        let batch_size = 10;
        let fail_index = 3;
        let config = BatchConfig {
            batch_size,
            item_delay: Duration::from_millis(300),
            fail_index: Some(fail_index),
            fail_delay: Duration::from_millis(10),
        };

        let prefix = String::from("batch");
        let mut lifecycles = vec![ItemLifecycle::default(); batch_size];
        let mut after_try_join = None;

        let start = Instant::now();
        let outcome = assert_send(process_batch(
            &prefix,
            config,
            Some(&mut lifecycles),
            Some(&mut after_try_join),
        ))
        .await;
        let returned_at = Instant::now();
        let elapsed = returned_at.duration_since(start);

        assert_eq!(
            outcome,
            Err(ITEM_FAILED_ERR),
            "expected exact Err value from failing item {fail_index}"
        );

        // Real wall-clock bound: must return promptly after 10ms failure (prompt bound: < 150ms vs 300ms siblings).
        assert!(
            elapsed < Duration::from_millis(150),
            "expected short-circuit under 150ms (vs 300ms siblings), took {elapsed:?}"
        );
        // Sanity check only (guards against a paused clock).
        assert!(
            elapsed >= Duration::from_millis(8),
            "expected real ~10ms sleep (not paused clock), took {elapsed:?}"
        );

        let join_finished_at = after_try_join.expect("after_try_join timestamp must be recorded");
        assert!(
            join_finished_at <= returned_at,
            "after_try_join must precede process_batch return"
        );

        for (i, lifecycle) in lifecycles.iter().enumerate() {
            assert!(
                lifecycle.started,
                "item {i} must have started polling before item {fail_index} failed"
            );
            assert!(
                !lifecycle.completed,
                "item {i} must not have completed (siblings sleep 300ms, item {fail_index} returns Err)"
            );
            assert!(
                lifecycle.dropped,
                "item {i} future must have been dropped before process_batch returned"
            );
            let dropped_at = lifecycle
                .dropped_at
                .expect("dropped_at timestamp must be recorded");
            assert!(
                dropped_at <= join_finished_at,
                "item {i} must be dropped when the temporary TryJoin value is dropped at the end of .try_join().await, before process_batch resumes"
            );
            assert!(
                dropped_at <= returned_at,
                "item {i} must be dropped before process_batch returns"
            );
            assert!(
                dropped_at.duration_since(start) < Duration::from_millis(150),
                "item {i} dropped too late: {:?}",
                dropped_at.duration_since(start)
            );
        }

        let max_drop_delay = lifecycles
            .iter()
            .map(|l| l.dropped_at.unwrap().duration_since(start))
            .max()
            .unwrap();

        eprintln!(
            "[short_circuit] batch_size={batch_size} fail_index={fail_index} elapsed={elapsed:?} max_sibling_drop={max_drop_delay:?} (sibling_sleep=300ms, bound=<150ms)"
        );
    }

    #[tokio::test]
    async fn intra_task_allows_non_sync_stack_borrows() {
        // `Cell<usize>` is `!Sync`, so it could never be shared across `tokio::spawn` tasks,
        // yet `TryJoin` on a `Vec` of futures can share `&Cell<usize>` across all branches
        // on the same task. (`Cell` is used only in these probe tests, not in `process_batch`.)
        let started_count = Cell::new(0usize);
        let mut slots: Vec<Option<usize>> = vec![None; 5];

        let mut futures = Vec::with_capacity(slots.len());
        for (i, slot) in slots.iter_mut().enumerate() {
            let counter = &started_count;
            futures.push(async move {
                counter.set(counter.get() + 1);
                tokio::time::sleep(Duration::from_millis(5)).await;
                *slot = Some(i * 2);
                Ok::<(), &'static str>(())
            });
        }

        futures.try_join().await.expect("all branches succeed");
        assert_eq!(started_count.get(), 5);
        assert_eq!(slots, vec![Some(0), Some(2), Some(4), Some(6), Some(8)]);
    }

    /// Drop guard used in the pinned `TryJoin` probe test so drop counts can be read
    /// through `&Cell<usize>` while `TryJoin` still holds borrows of the sibling futures.
    struct CellDropGuard<'a> {
        dropped: &'a Cell<usize>,
    }

    impl Drop for CellDropGuard<'_> {
        fn drop(&mut self) {
            self.dropped.set(self.dropped.get() + 1);
        }
    }

    #[tokio::test]
    async fn pinned_try_join_drops_siblings_only_when_dropped() {
        let batch_size = 10usize;
        let fail_index = 3usize;
        let dropped_count = Cell::new(0usize);

        let start = Instant::now();
        {
            let mut futures = Vec::with_capacity(batch_size);
            for i in 0..batch_size {
                let counter = &dropped_count;
                let should_fail = i == fail_index;
                let delay = if should_fail {
                    Duration::from_millis(10)
                } else {
                    Duration::from_millis(300)
                };

                futures.push(async move {
                    let _guard = CellDropGuard { dropped: counter };
                    tokio::time::sleep(delay).await;
                    if should_fail {
                        return Err(ITEM_FAILED_ERR);
                    }
                    Ok::<(), &'static str>(())
                });
            }

            let mut fut = std::pin::pin!(futures.try_join());
            let r = fut.as_mut().await;
            let after_poll_drops = dropped_count.get();

            assert_eq!(r, Err(ITEM_FAILED_ERR));
            // `TryJoin::poll` drops only the failing future and returns `Poll::Ready(Err)`;
            // the 9 pending siblings remain alive until `fut` itself is dropped.
            assert_eq!(
                after_poll_drops, 1,
                "expected only the failing future (1 of {batch_size}) to be dropped while pinned TryJoin is still alive"
            );
            eprintln!(
                "[pinned_try_join] elapsed={:?} dropped_after_err_poll={after_poll_drops}/{batch_size}",
                start.elapsed()
            );
        }

        // Now `fut` has left scope and its `PinnedDrop` has dropped all 9 pending siblings.
        let after_drop = dropped_count.get();
        assert_eq!(
            after_drop, batch_size,
            "expected all {batch_size} futures to be dropped once TryJoin leaves scope"
        );
        eprintln!(
            "[pinned_try_join] dropped_after_try_join_drop={after_drop}/{batch_size} total_elapsed={:?}",
            start.elapsed()
        );
    }

    /// Safe wrapper (no `unsafe`, via `Pin<Box<F>>`) that counts every `poll` invocation
    /// on an individual child future inside `Vec::try_join()`.
    struct PollCountingFuture<'a, F> {
        inner: Pin<Box<F>>,
        polls: &'a Cell<usize>,
    }

    impl<F: Future> Future for PollCountingFuture<'_, F> {
        type Output = F::Output;

        fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            self.polls.set(self.polls.get() + 1);
            self.inner.as_mut().poll(cx)
        }
    }

    #[tokio::test]
    async fn waker_poll_count_tradeoff_std_vs_alloc_only() {
        let batch_size = 10usize;
        let poll_counts: Vec<Cell<usize>> = (0..batch_size).map(|_| Cell::new(0)).collect();

        let mut futures = Vec::with_capacity(batch_size);
        for (i, counter) in poll_counts.iter().enumerate() {
            let delay = Duration::from_millis(5 * (i as u64 + 1));
            futures.push(PollCountingFuture {
                inner: Box::pin(async move {
                    tokio::time::sleep(delay).await;
                    Ok::<usize, &'static str>(i)
                }),
                polls: counter,
            });
        }

        let results = futures
            .try_join()
            .await
            .expect("all staggered futures should succeed");
        assert_eq!(results, (0..batch_size).collect::<Vec<_>>());

        let counts: Vec<usize> = poll_counts.iter().map(Cell::get).collect();
        let total: usize = counts.iter().sum();

        if cfg!(feature = "fc-std") {
            eprintln!(
                "[poll_counts:fc-std] per_future={counts:?} total={total} (O(woken) Arc<Mutex<ReadinessVec>> wakers)"
            );
            assert_eq!(counts, vec![2; batch_size]);
            assert_eq!(total, 20);
        } else {
            eprintln!(
                "[poll_counts:alloc-only] per_future={counts:?} total={total} (O(N) parent-waker polling, zero Arc/Mutex)"
            );
            assert_eq!(counts, vec![2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
            assert_eq!(total, 65);
        }
    }
}
