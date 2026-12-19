//! Prototype c6: Zero-`Arc` intra-task structured concurrency with `futures-concurrency`.
//!
//! Tests whether `futures_concurrency::future::TryJoin` on a `Vec` of async blocks can
//! execute a dynamic runtime-sized batch of concurrent operations that borrow stack-local
//! `&T` and disjoint `&mut T` slices directly without `'static` bounds, `Arc`, or `Mutex`
//! in user code—and short-circuit immediately on error while dropping all pending sibling
//! futures before the enclosing async function returns.

#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use futures_concurrency::prelude::*;

/// Exact `&'static str` error returned when the configured failing item fails.
pub const ITEM_FAILED_ERR: &str = "simulated failure on item 3";

/// Non-`Clone`, non-`'static`-wrapped local context allocated on the stack of
/// [`process_batch`].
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
/// Uses plain `&mut` references (no `Arc`, no `Mutex`, no atomics) to prove both
/// concurrent polling (`started`) and prompt cancellation/dropping (`dropped`,
/// `dropped_at`) before [`process_batch`] returns.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ItemLifecycle {
    /// Set to `true` when the item's future starts polling (before awaiting `sleep`).
    pub started: bool,
    /// Set to `true` only if the item finishes its `sleep` and populates its output slot.
    pub completed: bool,
    /// Set to `true` by [`DropGuard::drop`] when the item's future is dropped.
    pub dropped: bool,
    /// Real wall-clock timestamp recorded inside [`DropGuard::drop`].
    pub dropped_at: Option<Instant>,
}

/// Drop guard held inside each item's async block to record the exact moment
/// the future is dropped (either upon completion or upon short-circuit cancellation).
struct DropGuard<'a> {
    lifecycle: &'a mut ItemLifecycle,
}

impl Drop for DropGuard<'_> {
    fn drop(&mut self) {
        self.lifecycle.dropped = true;
        self.lifecycle.dropped_at = Some(Instant::now());
    }
}

/// Execute `config.batch_size` concurrent async operations that borrow a stack-local
/// `LocalContext` (`&LocalContext`) and disjoint `&mut Option<String>` output slots
/// from a stack-local `Vec<Option<String>>`.
///
/// Callers may optionally pass a caller-stack-borrowed `&mut [ItemLifecycle]` slice
/// (length `config.batch_size`) and `&mut Option<Instant>` to observe when each future
/// started, completed, and was dropped relative to the completion of `.try_join().await`
/// inside `process_batch`.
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

    // Stack-local, non-Clone, non-'static-wrapped context.
    let local_ctx = LocalContext {
        prefix: prefix.to_owned(),
    };

    // Stack-local results vector, split into disjoint `&mut Option<String>` slots.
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

                tokio::time::sleep(delay).await;

                if should_fail {
                    return Err(ITEM_FAILED_ERR);
                }

                *slot = Some(format!("{}-{index}", ctx.prefix));
                guard.lifecycle.completed = true;
                Ok::<(), &'static str>(())
            }
        })
        .collect();

    // Concurrently poll all futures via `futures_concurrency::future::TryJoin::try_join`
    // (brought into scope by `futures_concurrency::prelude::*`).
    let outcome = futures.try_join().await;

    // Immediately after `.try_join().await`, the `TryJoin` future has been dropped,
    // releasing all borrows of `local_ctx`, `results`, and `lifecycle_slice`.
    let join_finished_at = Instant::now();
    if let Some(slot) = after_try_join {
        *slot = Some(join_finished_at);
    }

    // Every item's DropGuard must have already run before `process_batch` exits.
    if !lifecycle_slice.iter().all(|item| item.dropped) {
        return Err("sibling future was not dropped before process_batch returned");
    }

    outcome?;
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;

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

        // Non-'static stack-local prefix and lifecycle buffer owned by this test frame.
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
        // Sanity check that real wall-clock time passed (no paused Tokio clock).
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

        for (i, lifecycle) in lifecycles.iter().enumerate() {
            assert!(lifecycle.started, "item {i} should have started");
            assert!(lifecycle.completed, "item {i} should have completed");
            assert!(lifecycle.dropped, "item {i} should have been dropped");
            let dropped_at = lifecycle
                .dropped_at
                .expect("dropped_at timestamp must be recorded");
            assert!(
                dropped_at <= join_finished_at,
                "item {i} dropped after try_join finished"
            );
        }

        eprintln!(
            "[happy_path] batch_size={batch_size} elapsed={elapsed:?} (sequential=400ms, bound=<180ms)"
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
                "item {i} must be dropped during .try_join().await before process_batch resumes"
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
        use std::cell::Cell;

        // `Cell<usize>` is `!Sync`, so it could never be shared across `tokio::spawn` tasks,
        // yet `TryJoin` on a `Vec` of futures can share `&Cell<usize>` across all branches
        // on the same task with zero synchronization primitives.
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
}
