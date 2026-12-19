# Findings: Prototype c6 (`futures-concurrency`)

## Test Environment

Every measurement below was recorded on the following machine:

- **Environment:** Remote Linux container (`Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64 GNU/Linux`)
- **OS:** Ubuntu 24.04.5 LTS
- **CPU:** `Intel(R) Xeon(R) CPU @ 2.30GHz`
- **Cores:** 4 vCPUs (`nproc = 4`)
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Dependencies:** `futures-concurrency 7.7.1` (default features: `std`, `alloc`), `tokio 1.54.2` (features: `macros`, `rt`, `time`)
- **Runtime flavor:** Tokio default `#[tokio::test]` single-threaded `current_thread` runtime with real wall-clock time (`std::time::Instant`, clock not paused)

---

## Hypothesis Verdicts

**Overall hypothesis:** **partly** (user-facing stack borrowing, concurrency, and immediate short-circuit dropping **held**; the literal "zero `Arc`, zero `Mutex`" claim **held** for the prototype's own module but **failed** inside the dependencies under default features).

| Sub-hypothesis | Verdict | Summary of evidence |
| --- | --- | --- |
| Dynamic runtime-sized `Vec` of async blocks can borrow stack-local `&LocalContext` (non-`Clone`, non-`'static`) and disjoint `&mut Option<String>` slots via `TryJoin::try_join` with no `'static` bound | **held** | Compiles cleanly with `rustc 1.99.1` in `src/lib.rs` (including unboxed concrete async blocks in `Vec<_>`, no `Box::pin`, no `Unpin` bound, and `Send` preserved via `assert_send`). |
| Happy path (`batch_size = 10`, `40ms` sleep each) runs concurrently on a single task well below `400ms` sequential time (`< 180ms` bound) and populates all 10 slots with exact `"<prefix>-<index>"` strings | **held** | Real wall-clock elapsed `41.32ms`–`41.51ms` across 4 runs on the machine above (`< 180ms` bound, `>= 35ms` sanity check); exact `Vec<Option<String>>` equality asserted for `"batch-0"`..`"batch-9"`. |
| Short-circuit error path (item 3 fails at `10ms`, 9 siblings sleep `300ms`) returns the exact `Err` in `< 150ms` and drops all pending sibling futures before `process_batch` returns | **held** | Real wall-clock elapsed `11.22ms`–`11.30ms` across 4 runs on the machine above (`< 150ms` bound); returned exact `Err(ITEM_FAILED_ERR)`; all 9 siblings recorded `started == true`, `completed == false`, `dropped == true`, and `dropped_at <= join_finished_at <= returned_at` (max sibling drop `11.22ms`–`11.29ms`). |
| Zero `Arc` and zero `Mutex` | **partly** | **Held** in `src/lib.rs` (zero `Arc`, zero `Mutex`, zero atomics, zero `RefCell`, `#![forbid(unsafe_code)]`). **Failed** inside dependencies under default features: `futures-concurrency 7.7.1` (`std` feature) allocates `Arc<Mutex<ReadinessVec>>` and `N` `Arc<InlineWakerVec>` sub-wakers per `Vec::try_join()`, and `tokio 1.54.2` uses `Arc` and `Mutex` in its `current_thread` scheduler and timer driver (details below). |

---

## Compile-Time Proofs vs. Runtime Assertions

### Proven by the code compiling (`rustc 1.99.1`)

- **No `'static` bound on joined futures or borrowed state:** `process_batch` borrows a caller-stack `&str` (`prefix`), an optional caller-stack `&mut [ItemLifecycle]`, and creates stack-local `local_ctx: LocalContext` and `results: Vec<Option<String>>` inside its async frame. Every async block in `Vec<_>` borrows `&local_ctx`, `&mut Option<String>`, and `&mut ItemLifecycle` directly.
- **No `Clone` required on shared context:** `LocalContext` does not implement `Clone` or `Copy`; borrowing `&local_ctx` across all `N` concurrent futures compiles without cloning or wrapping in `Arc`.
- **Disjoint `&mut` slot borrowing without interior mutability:** Splitting `results.iter_mut()` and `lifecycle_slice.iter_mut()` statically proves disjoint mutable access across all `N` concurrent futures.
- **No `Box::pin` or `Unpin` requirement on dynamic `Vec` of futures:** `futures_concurrency::future::TryJoin` is implemented for `Vec<Fut>` where `Fut: IntoFuture<Output = Result<T, E>>` with no `Unpin` bound, so the concrete anonymous async-block type lives unboxed in `Vec<_>`.
- **Borrows end strictly before `process_batch` resumes after `.try_join().await`:** Reading `lifecycle_slice` and returning `results` on the lines immediately following `let outcome = futures.try_join().await;` compiles only because the `TryJoin` future (and every inner future borrowing `local_ctx`, `results`, and `lifecycle_slice`) has been dropped by the end of the `.await` expression.
- **`Send` preservation and `!Sync` compatibility:** `assert_send(process_batch(...))` in both main tests proves that the enclosing `process_batch` future remains `Send` (so it could itself run on a multi-threaded executor) while its inner `Vec::try_join` borrows non-`'static` locals. Separately, `intra_task_allows_non_sync_stack_borrows` proves at compile time that `!Sync` stack locals (`std::cell::Cell<usize>`) can also be borrowed across concurrent `Vec::try_join` branches on a single task.

### Proven by runtime assertions (`cargo test`)

- **Real concurrent execution within wall-clock bounds:** `happy_path_concurrent_stack_borrowing` measures real `std::time::Instant` elapsed time (`41.32ms`–`41.51ms`, asserting `< 180ms` vs. `400ms` sequential and `>= 35ms` to confirm real wall-clock sleep).
- **Exact populated slot strings:** `assert_eq!(results, expected)` checks all 10 `Option<String>` slots equal `Some("batch-0")` through `Some("batch-9")`.
- **Exact short-circuit `Err` value and latency:** `short_circuit_error_drops_siblings_before_return` asserts `outcome == Err(ITEM_FAILED_ERR)` (`"simulated failure on item 3"`) and real wall-clock elapsed `< 150ms` (`11.22ms`–`11.30ms` vs. `300ms` sibling sleep, `>= 8ms` sanity check).
- **Sibling futures actually started and were dropped before `process_batch` returned:** Each future holds a `DropGuard<'a>(&'a mut ItemLifecycle)`. Before its `sleep`, it sets `started = true`; after `sleep`, non-failing items set `completed = true`; in `Drop::drop`, it sets `dropped = true` and `dropped_at = Some(Instant::now())`. Immediately after `futures.try_join().await` (still inside `process_batch`), `join_finished_at = Instant::now()` is recorded and `process_batch` checks `lifecycle_slice.iter().all(|item| item.dropped)`. The test then asserts for every item `0..10`:
  - `started == true` (all 9 slow siblings actually entered their `300ms` sleep before item 3 failed),
  - `completed == false` (no 300ms sibling completed or wrote its slot),
  - `dropped == true`,
  - `dropped_at <= join_finished_at <= returned_at` (every sibling's `Drop` ran during `.try_join().await` teardown, strictly before `process_batch` resumed and returned),
  - `dropped_at.duration_since(start) < 150ms` (max observed drop time across all siblings: `11.22ms`–`11.29ms`).

---

## Audit of `Arc`, `Mutex`, and `unsafe`

### 1. Prototype module (`prototypes/c6_futures_concurrency/src/lib.rs`)

- **`Arc`:** None (`0` uses).
- **`Mutex` (or `RwLock`, `RefCell`, atomics):** None (`0` uses). Disjoint `&mut` borrows handle both output slots and drop-lifecycle tracking.
- **`unsafe`:** None (`#![forbid(unsafe_code)]` at crate root).
- **Transect lint compatibility:** Library code (`process_batch` and public types) has zero `unwrap`, `expect`, `panic!`, `assert!`, or `assert_eq!`, and passes `cargo clippy --lib -- -D warnings` cleanly even when Clippy inherits Transect's root `clippy.toml`. (`cargo clippy --all-targets -- -D warnings` flags `assert!`/`assert_eq!` in `#[cfg(test)]` solely because Clippy walks up to the repository root's `clippy.toml` `disallowed-macros` while this standalone crate does not inherit the workspace lint table's test allowances.)

### 2. `futures-concurrency 7.7.1` internals

- **Default features (`std`, `alloc`):** `Vec::try_join()` constructs `WakerVec::new(len)` (`src/utils/wakers/vec/waker_vec.rs:13,25-28`), which allocates:
  - `1` `Arc<Mutex<ReadinessVec>>` (`std::sync::Mutex`), and
  - `len` sub-wakers via `Arc::new(InlineWakerVec::new(i, readiness.clone())).into()`.
  - `TryJoin::poll` locks `self.wakers.readiness()` (`std::sync::Mutex::lock`) to inspect/clear ready bits and unlocks it before polling each ready child future (`src/future/try_join/vec.rs:100-156`); each sub-waker locks the same `Mutex` on wake (`src/utils/wakers/vec/waker.rs:23`). This buys O(woken) polling instead of O(N) polling on wake.
- **Non-default `no_std` + `alloc` (`default-features = false, features = ["alloc"]`):** By source inspection of `src/utils/wakers/vec/mod.rs:1-17` and `src/utils/wakers/vec/no_std.rs:72-104`, disabling `std` replaces `WakerVec` with a wrapper holding `Option<Waker>` with **zero `Arc` and zero `Mutex`**, forwarding the parent waker directly to every child future (at the cost of O(N) polling all pending futures on every wake).
- **`unsafe` inside `futures-concurrency 7.7.1`:** Present on the `Vec::try_join` path:
  - `src/future/try_join/vec.rs:119,136,148,174,194,201`: `Pin::map_unchecked_mut`, `ManuallyDrop::drop`, `OutputVec::take`, `OutputVec::drop`, `FutureVec::drop`.
  - `src/utils/futures/vec.rs:21,30,33,42`: `mem::transmute_copy` from `Vec<T>` to `Vec<ManuallyDrop<T>>`, and `Pin::new_unchecked` on slice elements (with a safety comment noting reliance on `std` transmitting `Pin` invariants through slices).
  - `src/utils/output/vec.rs:36,49`: `MaybeUninit::assume_init_drop` and `Vec::set_len`.
- **Metadata relevant to Transect:** `rust-version = "1.81.0"` (below Transect's `1.99`), license `MIT OR Apache-2.0`.

### 3. `tokio 1.54.2` internals (`features = ["macros", "rt", "time"]`)

- Even on the single-threaded `current_thread` runtime, Tokio uses `Arc` and `Mutex` internally:
  - `src/runtime/scheduler/current_thread/mod.rs:90,158` (`Arc<Handle>` for task scheduling and wakers).
  - `src/runtime/time/mod.rs:98,151` (`Mutex<InnerState>` protecting the timer wheel used by `tokio::time::sleep`).

---

## Quoted Test Output

### Single-threaded test execution with `--nocapture`

Command: `cargo test -- --test-threads=1 --nocapture` (on `devbox`, Ubuntu 24.04.5 LTS, Intel Xeon @ 2.30GHz, 4 vCPUs, `rustc 1.99.1`):

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.03s
     Running unittests src/lib.rs (target/debug/deps/c6_futures_concurrency-14108709ccd1e23b)

running 3 tests
test tests::happy_path_concurrent_stack_borrowing ... [happy_path] batch_size=10 elapsed=41.322825ms (sequential=400ms, bound=<180ms)
ok
test tests::intra_task_allows_non_sync_stack_borrows ... ok
test tests::short_circuit_error_drops_siblings_before_return ... [short_circuit] batch_size=10 fail_index=3 elapsed=11.256607ms max_sibling_drop=11.248725ms (sibling_sleep=300ms, bound=<150ms)
ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s

   Doc-tests c6_futures_concurrency

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Default `cargo test` run

Command: `cargo test` (on `devbox`, Ubuntu 24.04.5 LTS, Intel Xeon @ 2.30GHz, 4 vCPUs, `rustc 1.99.1`):

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.02s
     Running unittests src/lib.rs (target/debug/deps/c6_futures_concurrency-14108709ccd1e23b)

running 3 tests
test tests::intra_task_allows_non_sync_stack_borrows ... ok
test tests::short_circuit_error_drops_siblings_before_return ... ok
test tests::happy_path_concurrent_stack_borrowing ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s

   Doc-tests c6_futures_concurrency

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Repeated wall-clock timing runs (3 consecutive `cargo test -- --nocapture` runs on `devbox`, 4 vCPUs Intel Xeon @ 2.30GHz, `rustc 1.99.1`)

| Run | `happy_path` elapsed (bound `< 180ms`, seq `400ms`) | `short_circuit` elapsed (bound `< 150ms`, sibling `300ms`) | `short_circuit` max sibling drop |
| --- | --- | --- | --- |
| Run 1 | `41.332517ms` | `11.223884ms` | `11.218131ms` |
| Run 2 | `41.512904ms` | `11.295108ms` | `11.289307ms` |
| Run 3 | `41.313154ms` | `11.254126ms` | `11.246863ms` |
| `--test-threads=1` | `41.322825ms` | `11.256607ms` | `11.248725ms` |

---

## Deviations From the Prompt and Reversible Assumptions

1. **Standalone crate instead of existing workspace scaffolding (required by brief):** Created a self-contained crate with its own `[workspace]`, `Cargo.toml`, `Cargo.lock`, and `.gitignore` under `prototypes/c6_futures_concurrency/` without modifying any root files.
2. **`futures_concurrency::prelude::TryJoin` is not directly nameable in `futures-concurrency 7.7.1`:** The prompt wrote `futures_concurrency::prelude::TryJoin::try_join (.try_join().await)`. In `futures-concurrency 7.7.1`, `src/lib.rs:173` re-exports the trait anonymously (`pub use super::future::TryJoin as _;`), so `futures_concurrency::prelude::TryJoin` is not a nameable path. The nameable trait is `futures_concurrency::future::TryJoin`. The prototype uses `use futures_concurrency::prelude::*;` and invokes `futures.try_join().await`.
3. **Optional lifecycle probe arguments on `process_batch`:** To provide runtime evidence that sibling futures actually started and were dropped strictly before `process_batch` returned (without adding `Arc` or `Mutex`), `process_batch` accepts `lifecycles: Option<&mut [ItemLifecycle]>` and `after_try_join: Option<&mut Option<Instant>>` in addition to constructing its stack-local `LocalContext` and stack-local `results: Vec<Option<String>>`. Passing `None` exercises the pure stack-local path.
4. **Minimal Tokio features (`macros`, `rt`, `time`):** Selected minimal features instead of `full`, running `#[tokio::test]` on Tokio's default `current_thread` single-threaded scheduler.
5. **Additional test (`intra_task_allows_non_sync_stack_borrows`) and `assert_send` check:** Kept both required `#[tokio::test]` cases with unloosened bounds and added a third test confirming `!Sync` stack borrows (`Cell<usize>`) also work when `Send` is not required, while `assert_send` in the two primary tests confirms `process_batch` stays `Send`.

---

## Operational Caveat & What Could Not Be Tested

- **Partial mutations on external `&mut` buffers during short-circuit:** In `process_batch`, `results` is stack-local and discarded on `Err`. However, if a caller passes an external `&mut [T]` slice into a `try_join` batch and a fast sibling completes and mutates its slot before a slower sibling returns `Err`, `TryJoin` drops only the futures and its internal `OutputVec`—it cannot roll back in-place mutations already written to caller-owned `&mut` slots. Callers borrowing external `&mut` state must account for partial writes on `Err`.
- **Multi-core parallelism:** Not tested here; `Vec::try_join` is intra-task concurrency (all branches are polled sequentially on one task), so it overlaps async I/O wait time but does not parallelize CPU-bound work across threads.
- **`no_std` / `alloc`-only waker mode:** Verified by source inspection of `futures-concurrency 7.7.1` (`src/utils/wakers/vec/no_std.rs`), not compiled or benchmarked at high `batch_size`.
- **Miri verification of `futures-concurrency`'s internal `unsafe`:** Not run; `FutureVec::new` (`mem::transmute_copy`) and slice-element `Pin::new_unchecked` were audited by source reading only.
- **Unwind/panic behaviour inside a branch:** Not tested; only `Result::Err` short-circuiting was exercised (though `TryJoin`'s `PinnedDrop` would also run during stack unwinding under `panic = "unwind"`).
