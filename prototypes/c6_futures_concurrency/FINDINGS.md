# Findings: Prototype c6 (`futures-concurrency`)

## Test Environment

Every remote measurement below was recorded on the following machine:

- **Environment:** Remote Linux container (`Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64 GNU/Linux`)
- **OS:** Ubuntu 24.04.5 LTS
- **CPU:** `Intel(R) Xeon(R) CPU @ 2.30GHz`
- **Cores:** 4 vCPUs (`nproc = 4`)
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Dependencies:** `futures-concurrency 7.7.1` (`default-features = false, features = ["alloc"]`; optional crate feature `fc-std` enabled by default to turn on `futures-concurrency/std`), `tokio 1.54.2` (features: `macros`, `rt`, `time`)
- **Runtime flavor:** Tokio default `#[tokio::test]` single-threaded `current_thread` runtime with real wall-clock time (`std::time::Instant`, clock not paused)

---

## Hypothesis Verdicts

**Overall hypothesis:** **partly** (user-facing stack borrowing, single-task concurrent overlap, and early-resolution + drop-on-teardown behaviour **held**; the literal "zero `Arc`, zero `Mutex`" claim **held** for our module and for `futures-concurrency` in `alloc`-only mode at the cost of O(N) re-polling, but **failed** for `futures-concurrency` with `std` enabled and for `tokio` in both configurations).

| Sub-hypothesis | Verdict | Evidence (measured vs. read) |
| --- | --- | --- |
| Dynamic runtime-sized `Vec` of async blocks can hold non-`'static` stack-local borrows (`&local_ctx` of non-`Clone` `LocalContext`, plus disjoint `&mut Option<String>` slots) via `TryJoin::try_join` with no `'static` bound | **held** | *Compiled* cleanly with `rustc 1.99.1` in `src/lib.rs` under both `fc-std` and `--no-default-features` (unboxed concrete async blocks in `Vec<_>`, no `Box::pin`, no `Unpin` bound, `Send` preserved via `assert_send`). Note: `LocalContext` owns a `String`, so the type itself is `'static`; what is non-`'static` are the stack-local borrows `&local_ctx`, `&mut Option<String>`, `&mut ItemLifecycle`, and caller-borrowed `prefix: &str`. |
| Happy path (`batch_size = 10`, `40ms` sleep each) overlaps all 10 branches on a single task well below `400ms` sequential time (`< 180ms` bound) and populates all 10 slots with exact `"<prefix>-<index>"` strings | **held** | *Measured* on `devbox`: `fc-std` elapsed `41.29ms`–`41.36ms` (`latest_started` `41.03µs`–`44.58µs` < `earliest_completed` `41.27ms`–`41.34ms`, `min_item_duration` `41.24ms`–`41.31ms >= 40ms`); `alloc`-only elapsed `41.30ms`–`41.39ms` (`latest_started` `34.11µs`–`87.77µs` < `earliest_completed` `41.28ms`–`41.36ms`, `min_item_duration` `41.26ms`–`41.31ms >= 40ms`). Exact `Vec<Option<String>>` equality asserted for `"batch-0"`..`"batch-9"`. |
| Short-circuit error path (item 3 fails at `10ms`, 9 siblings sleep `300ms`) resolves early with exact `Err` in `< 150ms` and drops pending siblings when `TryJoin` is dropped | **held** | *Measured* on `devbox`: `short_circuit` elapsed `11.21ms`–`11.30ms` (`< 150ms`), exact `Err(ITEM_FAILED_ERR)` returned, all 10 items `started == true`, `completed == false`, `dropped == true`, `dropped_at <= join_finished_at <= returned_at` (max drop `11.21ms`–`11.29ms`). *Measured* + *read* nuance (R1): "short-circuit" means "resolves early"—`TryJoin::poll` (`vec.rs:138-150`) drops only the failing future (`1/10`), and `PinnedDrop` (`vec.rs:187-202`) drops the 9 pending siblings when `TryJoin` itself is dropped (`pinned_try_join_drops_siblings_only_when_dropped`: `1/10` after `Err` poll, `10/10` after `fut` leaves scope). |
| Zero `Arc` and zero `Mutex` — our module (`process_batch` + prompt tests) | **held** | *Read* (`src/lib.rs`): `process_batch` and the two prompt tests use none of `Arc`, `Mutex`, `Rc`, `RefCell`, `Cell`, atomics, channels, `spawn`, or `unsafe` (`#![forbid(unsafe_code)]`). `std::cell::Cell` appears only in the three added probe tests, on purpose. |
| Zero `Arc` and zero `Mutex` — `futures-concurrency 7.7.1` (`fc-std`, default) | **failed** | *Read* (`waker_vec.rs:13,25-28`, `waker.rs:11,23`): allocates `1` `Arc<Mutex<ReadinessVec>>` plus `N` `Arc<InlineWakerVec>` sub-wakers per `Vec::try_join()`. *Measured* trade-off (`waker_poll_count_tradeoff_std_vs_alloc_only`): per-future polls `[2, 2, 2, 2, 2, 2, 2, 2, 2, 2]`, total `20` (O(woken) polling). |
| Zero `Arc` and zero `Mutex` — `futures-concurrency 7.7.1` (`alloc`-only, `--no-default-features`) | **held** (in join path) | *Read* (`no_std.rs:72-104`): `WakerVec` holds a plain `ReadinessVec` that keeps the parent waker, with zero `Arc` and zero `Mutex`, and hands that parent waker to every child. *Measured* (`cargo test --locked --no-default-features`): all 5 tests pass; per-future polls `[2, 3, 4, 5, 6, 7, 8, 9, 10, 11]`, total `65` (O(N) polling of every pending future on every wake). |
| Zero `Arc` and zero `Mutex` — `tokio 1.54.2` (both feature configurations) | **failed** | *Read*: even on single-threaded `current_thread`, Tokio uses `Arc<Handle>` in `src/runtime/scheduler/current_thread/mod.rs:90,158` and `Mutex<InnerState>` in `src/runtime/time/mod.rs:98,151`. |

---

## Compile-Time Proofs vs. Runtime Assertions

### Proven by the code compiling (`rustc 1.99.1`)

- **No `'static` bound on joined futures or borrowed references:** `process_batch` borrows a caller-stack `&str` (`prefix`), an optional caller-stack `&mut [ItemLifecycle]`, and creates stack-local `local_ctx: LocalContext` and `results: Vec<Option<String>>` inside its async frame. Although `LocalContext` itself owns a `String` (so the type `LocalContext` is `'static`), the `&local_ctx`, `&mut Option<String>`, and `&mut ItemLifecycle` references captured by every async block in `Vec<_>` have non-`'static` stack-local lifetimes.
- **No `Clone` required on shared context:** `LocalContext` does not implement `Clone` or `Copy`; borrowing `&local_ctx` across all `N` concurrent futures compiles without cloning or wrapping in `Arc`.
- **Disjoint `&mut` slot borrowing without interior mutability:** Splitting `results.iter_mut()` and `lifecycle_slice.iter_mut()` statically proves disjoint mutable access across all `N` concurrent futures.
- **No `Box::pin` or `Unpin` requirement on dynamic `Vec` of futures:** `futures_concurrency::future::TryJoin` is implemented for `Vec<Fut>` where `Fut: IntoFuture<Output = Result<T, E>>` with no `Unpin` bound, so the concrete anonymous async-block type lives unboxed in `Vec<_>`.
- **Borrows end before `process_batch` resumes after `.try_join().await`:** Reading `lifecycle_slice` and returning `results` on the lines immediately following `let outcome = futures.try_join().await;` compiles because all borrows of `local_ctx`, `results`, and `lifecycle_slice` have ended by the end of that statement. (Note: compilation alone proves the *borrows ended*, not that destructors ran, because Rust allows safe forgetting such as `core::mem::forget`; runtime drop guards and the library source prove destructors actually ran.)
- **`Send` preservation and `!Sync` compatibility:** `assert_send(process_batch(...))` in both prompt tests proves that `process_batch` remains `Send` while its inner `Vec::try_join` borrows non-`'static` locals. Separately, `intra_task_allows_non_sync_stack_borrows` proves at compile time that `!Sync` stack locals (`std::cell::Cell<usize>`) can also be borrowed across concurrent `Vec::try_join` branches on a single task.

### Proven by runtime assertions (`cargo test` and `cargo test --no-default-features`)

- **True concurrent overlap and wall-clock bounds (happy path):** `happy_path_concurrent_stack_borrowing` records `started_at` (before `sleep`) and `completed_at` (after `sleep`) per item and asserts:
  - real wall-clock total `elapsed < 180ms` (vs. `400ms` sequential), with `elapsed >= 35ms` as a sanity check only (guarding against a paused clock),
  - `latest_started < earliest_completed` (proving all 10 items were concurrently in flight at the same instant),
  - per-item `completed_at.duration_since(started_at) >= 40ms` (proving every branch actually slept its full `40ms`),
  - exact slot strings `Some("batch-0")` through `Some("batch-9")`.
- **Exact early-resolution `Err`, latency, and drop-on-`TryJoin`-drop timing (short-circuit path):**
  - `short_circuit_error_drops_siblings_before_return` asserts exact `outcome == Err(ITEM_FAILED_ERR)` (`"simulated failure on item 3"`), real wall-clock `elapsed < 150ms` (with `elapsed >= 8ms` as a sanity check only against a paused clock), and for every item `0..10`: `started == true`, `completed == false`, `dropped == true`, `dropped_at <= join_finished_at <= returned_at`, and `dropped_at.duration_since(start) < 150ms`. Because `futures.try_join()` is a temporary consumed by `.await`, its `PinnedDrop` runs at the end of that statement before `process_batch` resumes.
  - `pinned_try_join_drops_siblings_only_when_dropped` pins `let mut fut = std::pin::pin!(futures.try_join());` and awaits `fut.as_mut().await` by reference, proving at runtime that `TryJoin::poll` drops only the failing future (`dropped_count == 1` of `10` when `Err(ITEM_FAILED_ERR)` is observed), and that all 9 pending siblings are dropped only when `fut` leaves scope (`dropped_count == 10` after the block).
- **Waker polling trade-off between `fc-std` and `alloc`-only:** `waker_poll_count_tradeoff_std_vs_alloc_only` runs 10 futures waking at staggered `5ms * (i + 1)` intervals inside a safe `PollCountingFuture` (`Pin<Box<F>>`, zero `unsafe`) and asserts exact per-future poll counts: `[2; 10]` (total `20`) under `fc-std` vs. `[2, 3, 4, 5, 6, 7, 8, 9, 10, 11]` (total `65`) under `--no-default-features`.

---

## Audit of `Arc`, `Mutex`, `Cell`, and `unsafe`

### 1. Prototype module (`prototypes/c6_futures_concurrency/src/lib.rs`)

- **`process_batch` and the two prompt tests (`happy_path_concurrent_stack_borrowing`, `short_circuit_error_drops_siblings_before_return`):** Use none of `Arc`, `Mutex`, `Rc`, `RefCell`, `Cell`, atomics, channels, `spawn`, or `unsafe`. Disjoint `&mut` borrows handle both output slots and drop-lifecycle tracking.
- **Added probe tests (`intra_task_allows_non_sync_stack_borrows`, `pinned_try_join_drops_siblings_only_when_dropped`, `waker_poll_count_tradeoff_std_vs_alloc_only`):** Use `std::cell::Cell` on purpose—to test `!Sync` stack borrowing, to read drop counts while a pinned `TryJoin` still borrows the sibling futures, and to count per-future polls. Still zero `Arc`, `Mutex`, atomics, `spawn`, or `unsafe`.
- **`unsafe`:** None anywhere in the crate (`#![forbid(unsafe_code)]` at crate root).
- **Transect lint compatibility:** Library code (`process_batch` and public types) has zero `unwrap`, `expect`, `panic!`, `assert!`, or `assert_eq!`, and passes both `cargo clippy --lib -- -D warnings` and `cargo clippy --lib --no-default-features -- -D warnings` cleanly even when Clippy inherits Transect's root `clippy.toml`. (`cargo clippy --all-targets -- -D warnings` flags `assert!`/`assert_eq!` in `#[cfg(test)]` solely because Clippy walks up to the repository root's `clippy.toml` `disallowed-macros` while this standalone crate does not inherit the workspace lint table's test allowances.)

### 2. `futures-concurrency 7.7.1` internals

- **`fc-std` (`futures-concurrency/std`, default) — *read* + *measured*:** `Vec::try_join()` constructs `WakerVec::new(len)` (`src/utils/wakers/vec/waker_vec.rs:13,25-28`), allocating `1` `Arc<Mutex<ReadinessVec>>` (`std::sync::Mutex`) and `len` sub-wakers via `Arc::new(InlineWakerVec::new(i, readiness.clone())).into()`. `TryJoin::poll` locks `self.wakers.readiness()` (`src/future/try_join/vec.rs:100-156`) and each sub-waker locks it on wake (`src/utils/wakers/vec/waker.rs:23`). Measured poll count for 10 staggered wakeups: `20` (`[2; 10]`).
- **`alloc`-only (`--no-default-features`, `futures-concurrency` with `default-features = false, features = ["alloc"]`) — *read* + *measured*:** `src/utils/wakers/vec/mod.rs:1-17` and `src/utils/wakers/vec/no_std.rs:72-104` replace `WakerVec` with a wrapper holding a plain `ReadinessVec` that keeps the parent waker, with **zero `Arc` and zero `Mutex`**, passing the parent waker directly to every child future. The absence of `Arc` and `Mutex` is *read* from the source; the tests measure only that this path runs and how often it polls. Measured poll count for 10 staggered wakeups: `65` (`[2, 3, 4, 5, 6, 7, 8, 9, 10, 11]`), because every wakeup re-polls every still-pending future.
- **`unsafe` inside `futures-concurrency 7.7.1` — *read*:** Present on the `Vec::try_join` path in both feature modes:
  - `src/future/try_join/vec.rs:119,136,148,174,194,201`: `Pin::map_unchecked_mut`, `ManuallyDrop::drop`, `OutputVec::take`, `OutputVec::drop`, `FutureVec::drop`.
  - `src/utils/futures/vec.rs:21,30,33,42`: `mem::transmute_copy` from `Vec<T>` to `Vec<ManuallyDrop<T>>`, and `Pin::new_unchecked` on slice elements (with a safety comment noting reliance on `std` transmitting `Pin` invariants through slices).
  - `src/utils/output/vec.rs:36,49`: `MaybeUninit::assume_init_drop` and `Vec::set_len`.
- **Metadata relevant to Transect — *read*:** `rust-version = "1.81.0"` (below Transect's `1.99`), license `MIT OR Apache-2.0`.

### 3. `tokio 1.54.2` internals (`features = ["macros", "rt", "time"]`) — *read*

- Even on the single-threaded `current_thread` runtime, Tokio uses `Arc` and `Mutex` internally in both feature configurations:
  - `src/runtime/scheduler/current_thread/mod.rs:90,158` (`Arc<Handle>` for task scheduling and wakers).
  - `src/runtime/time/mod.rs:98,151` (`Mutex<InnerState>` protecting the timer wheel used by `tokio::time::sleep`).

---

## Quoted Test Output (Remote `devbox`)

Machine for every run below: remote Linux container `devbox` (`Linux 6.18.65 x86_64`), Ubuntu 24.04.5 LTS, `Intel(R) Xeon(R) CPU @ 2.30GHz`, 4 vCPUs, `rustc 1.99.1 (58cf8f9c3 2026-10-13)`.

### Default features (`fc-std`, `futures-concurrency/std`) — `--test-threads=1 --nocapture`

Command: `cargo test -- --test-threads=1 --nocapture`:

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 7.65s
     Running unittests src/lib.rs (target/debug/deps/c6_futures_concurrency-2099dd6615a35730)

running 5 tests
test tests::happy_path_concurrent_stack_borrowing ... [happy_path] batch_size=10 elapsed=41.359397ms latest_started=41.805µs earliest_completed=41.335156ms min_item_duration=41.305783ms (sequential=400ms, bound=<180ms)
ok
test tests::intra_task_allows_non_sync_stack_borrows ... ok
test tests::pinned_try_join_drops_siblings_only_when_dropped ... [pinned_try_join] elapsed=11.244113ms dropped_after_err_poll=1/10
[pinned_try_join] dropped_after_try_join_drop=10/10 total_elapsed=11.442199ms
ok
test tests::short_circuit_error_drops_siblings_before_return ... ok
test tests::waker_poll_count_tradeoff_std_vs_alloc_only ... [short_circuit] batch_size=10 fail_index=3 elapsed=11.259878ms max_sibling_drop=11.211245ms (sibling_sleep=300ms, bound=<150ms)
[poll_counts:fc-std] per_future=[2, 2, 2, 2, 2, 2, 2, 2, 2, 2] total=20 (O(woken) Arc<Mutex<ReadinessVec>> wakers)
ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s

   Doc-tests c6_futures_concurrency

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Alloc-only (`--no-default-features`, `futures-concurrency` `alloc` without `std`) — `--test-threads=1 --nocapture`

Command: `cargo test --no-default-features -- --test-threads=1 --nocapture`:

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 6.72s
     Running unittests src/lib.rs (target/debug/deps/c6_futures_concurrency-96bf0ad46491cd02)

running 5 tests
test tests::happy_path_concurrent_stack_borrowing ... [happy_path] batch_size=10 elapsed=41.318511ms latest_started=34.109µs earliest_completed=41.297672ms min_item_duration=41.275823ms (sequential=400ms, bound=<180ms)
ok
test tests::intra_task_allows_non_sync_stack_borrows ... ok
test tests::pinned_try_join_drops_siblings_only_when_dropped ... [pinned_try_join] elapsed=11.218002ms dropped_after_err_poll=1/10
[pinned_try_join] dropped_after_try_join_drop=10/10 total_elapsed=11.282306ms
ok
test tests::short_circuit_error_drops_siblings_before_return ... ok
test tests::waker_poll_count_tradeoff_std_vs_alloc_only ... [short_circuit] batch_size=10 fail_index=3 elapsed=11.230923ms max_sibling_drop=11.226034ms (sibling_sleep=300ms, bound=<150ms)
[poll_counts:alloc-only] per_future=[2, 3, 4, 5, 6, 7, 8, 9, 10, 11] total=65 (O(N) parent-waker polling, zero Arc/Mutex)
ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s

   Doc-tests c6_futures_concurrency

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Locked test runs (`cargo test --locked` and `cargo test --locked --no-default-features`)

```text
=== LOCKED DEFAULT ===
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.02s
     Running unittests src/lib.rs (target/debug/deps/c6_futures_concurrency-2099dd6615a35730)

running 5 tests
test tests::intra_task_allows_non_sync_stack_borrows ... ok
test tests::pinned_try_join_drops_siblings_only_when_dropped ... ok
test tests::short_circuit_error_drops_siblings_before_return ... ok
test tests::happy_path_concurrent_stack_borrowing ... ok
test tests::waker_poll_count_tradeoff_std_vs_alloc_only ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s

   Doc-tests c6_futures_concurrency

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

=== LOCKED ALLOC-ONLY ===
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.02s
     Running unittests src/lib.rs (target/debug/deps/c6_futures_concurrency-96bf0ad46491cd02)

running 5 tests
test tests::intra_task_allows_non_sync_stack_borrows ... ok
test tests::short_circuit_error_drops_siblings_before_return ... ok
test tests::pinned_try_join_drops_siblings_only_when_dropped ... ok
test tests::happy_path_concurrent_stack_borrowing ... ok
test tests::waker_poll_count_tradeoff_std_vs_alloc_only ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s

   Doc-tests c6_futures_concurrency

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### Repeated measurements on `devbox` (Ubuntu 24.04.5 LTS, Intel Xeon @ 2.30GHz, 4 vCPUs, `rustc 1.99.1`)

| Config & Run | `happy_path` elapsed (`<180ms`) | `latest_started` / `earliest_completed` / `min_item` | `short_circuit` elapsed (`<150ms`) / max drop | `pinned_try_join` drops (poll -> drop) | Staggered poll counts (total) |
| --- | --- | --- | --- | --- | --- |
| `fc-std` Run 0 | `41.359ms` | `41.8µs` / `41.335ms` / `41.306ms` | `11.260ms` / `11.211ms` | `1/10 -> 10/10` | `[2; 10]` (`20`) |
| `fc-std` Run 1 | `41.315ms` | `42.2µs` / `41.293ms` / `41.262ms` | `11.298ms` / `11.292ms` | `1/10 -> 10/10` | `[2; 10]` (`20`) |
| `fc-std` Run 2 | `41.311ms` | `44.6µs` / `41.288ms` / `41.256ms` | `11.213ms` / `11.207ms` | `1/10 -> 10/10` | `[2; 10]` (`20`) |
| `fc-std` Run 3 | `41.293ms` | `41.0µs` / `41.270ms` / `41.241ms` | `11.242ms` / `11.236ms` | `1/10 -> 10/10` | `[2; 10]` (`20`) |
| `alloc`-only Run 0 | `41.319ms` | `34.1µs` / `41.298ms` / `41.276ms` | `11.231ms` / `11.226ms` | `1/10 -> 10/10` | `[2..=11]` (`65`) |
| `alloc`-only Run 1 | `41.355ms` | `37.0µs` / `41.335ms` / `41.310ms` | `11.211ms` / `11.207ms` | `1/10 -> 10/10` | `[2..=11]` (`65`) |
| `alloc`-only Run 2 | `41.304ms` | `37.9µs` / `41.285ms` / `41.257ms` | `11.246ms` / `11.242ms` | `1/10 -> 10/10` | `[2..=11]` (`65`) |
| `alloc`-only Run 3 | `41.386ms` | `87.8µs` / `41.361ms` / `41.290ms` | `11.293ms` / `11.288ms` | `1/10 -> 10/10` | `[2..=11]` (`65`) |

---

## Local macOS results

Added by the manager. Every figure here is *measured (local macOS)* on the code at
commit `7100a26`, the last commit that changes `src/`, `Cargo.toml` or `Cargo.lock`;
the commits after it touch `FINDINGS.md` only.

- **Machine:** macOS 26.4 (25E246), Darwin 25.4.0, `arm64`, Apple M5 Pro, 18 cores.
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`,
  the same pin as the remote run (the repository's `rust-toolchain.toml` applies here).
- **Lock:** both commands ran with `--locked` against the committed `Cargo.lock`, which
  the builder's feature change at `7100a26` did not alter.

**Result: no disagreement between remote Linux and local macOS.** All five tests pass
in both feature sets on both machines, with the prompt's bounds unchanged. The local
runs are the one quoted below plus ten repeats of the same command.

| Figure | Remote Linux (`devbox`, 4 runs per feature set) | Local macOS (11 runs per feature set) |
| --- | --- | --- |
| `happy_path` elapsed, `fc-std` (bound `< 180ms`, sequential `400ms`) | `41.29ms`–`41.36ms` | `48.03ms`–`51.52ms` |
| `happy_path` elapsed, `alloc`-only | `41.30ms`–`41.39ms` | `42.52ms`–`51.06ms` |
| `short_circuit` elapsed, `fc-std` (bound `< 150ms`, siblings `300ms`) | `11.21ms`–`11.30ms` | `13.12ms`–`16.55ms` |
| `short_circuit` elapsed, `alloc`-only | `11.21ms`–`11.29ms` | `13.41ms`–`16.58ms` |
| Drop guards run after `Err`, pinned `TryJoin` still alive / after it is dropped | `1/10` / `10/10` in all 8 runs | `1/10` / `10/10` in all 22 runs |
| Per-future polls, `fc-std` | `[2; 10]`, total `20`, in all 4 runs | `[2; 10]`, total `20`, in all 11 runs |
| Per-future polls, `alloc`-only | `[2..=11]`, total `65`, in all 4 runs | `[2..=11]`, total `65`, in all 11 runs |

The local sleeps overshoot more than the remote ones (a 40ms sleep returns after
42–52ms here, about 41ms there). Both are far inside the bounds: the widest local
figures leave 128ms of headroom under 180ms and 133ms under 150ms.

### `cargo test --locked -- --nocapture` at `7100a26` (default features, `fc-std`)

```text
     Running unittests src/lib.rs (target/debug/deps/c6_futures_concurrency-6371613570d1241d)

running 5 tests
test tests::intra_task_allows_non_sync_stack_borrows ... ok
[short_circuit] batch_size=10 fail_index=3 elapsed=13.119541ms max_sibling_drop=13.11525ms (sibling_sleep=300ms, bound=<150ms)
test tests::short_circuit_error_drops_siblings_before_return ... ok
[pinned_try_join] elapsed=14.170209ms dropped_after_err_poll=1/10
[pinned_try_join] dropped_after_try_join_drop=10/10 total_elapsed=14.180792ms
test tests::pinned_try_join_drops_siblings_only_when_dropped ... ok
[happy_path] batch_size=10 elapsed=49.299667ms latest_started=48.334µs earliest_completed=49.289ms min_item_duration=49.24475ms (sequential=400ms, bound=<180ms)
test tests::happy_path_concurrent_stack_borrowing ... ok
[poll_counts:fc-std] per_future=[2, 2, 2, 2, 2, 2, 2, 2, 2, 2] total=20 (O(woken) Arc<Mutex<ReadinessVec>> wakers)
test tests::waker_poll_count_tradeoff_std_vs_alloc_only ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s

   Doc-tests c6_futures_concurrency

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### `cargo test --locked --no-default-features -- --nocapture` at `7100a26` (`alloc`-only)

```text
     Running unittests src/lib.rs (target/debug/deps/c6_futures_concurrency-ac5edc661486fcfd)

running 5 tests
test tests::intra_task_allows_non_sync_stack_borrows ... ok
[pinned_try_join] elapsed=16.602167ms dropped_after_err_poll=1/10
[pinned_try_join] dropped_after_try_join_drop=10/10 total_elapsed=16.63425ms
[short_circuit] batch_size=10 fail_index=3 elapsed=16.581125ms max_sibling_drop=16.579125ms (sibling_sleep=300ms, bound=<150ms)
test tests::pinned_try_join_drops_siblings_only_when_dropped ... ok
test tests::short_circuit_error_drops_siblings_before_return ... ok
[happy_path] batch_size=10 elapsed=42.523125ms latest_started=47.166µs earliest_completed=42.516416ms min_item_duration=42.472875ms (sequential=400ms, bound=<180ms)
test tests::happy_path_concurrent_stack_borrowing ... ok
[poll_counts:alloc-only] per_future=[2, 3, 4, 5, 6, 7, 8, 9, 10, 11] total=65 (O(N) parent-waker polling, zero Arc/Mutex)
test tests::waker_poll_count_tradeoff_std_vs_alloc_only ... ok

test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s

   Doc-tests c6_futures_concurrency

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### What the manager checked by reading, at `7100a26`

- **`Arc` and `Mutex` in the module:** `rg '\bArc\b|\bMutex\b' src/lib.rs` matches only
  doc comments (lines 1, 5, 43) and two `eprintln!` strings (lines 509, 515). No use.
- **Other constructs:** no `unsafe`, `Rc`, `RefCell`, atomics, `spawn`, channels,
  `Box::leak`, `start_paused` or `time::pause` anywhere in `src/lib.rs`. `Cell` appears
  only in the three probe tests, as the audit above says.
- **Test strength:** the two prompt tests measure with `std::time::Instant`, keep
  `< 180ms` and `< 150ms`, compare all ten slots with the exact strings and the result
  with the exact `Err` value.
- **Library citations:** the `futures-concurrency 7.7.1` and `tokio 1.54.2` lines cited
  in the audit were opened in the local registry copy and say what the audit says.
  The manager corrected one wording in place: in `alloc`-only mode `WakerVec` holds a
  `ReadinessVec`, which keeps the parent waker (`no_std.rs`); the file contains no
  `Arc`, `Mutex` or atomic.
- **Clippy:** `cargo clippy --lib --locked -- -D warnings` passes here in both feature
  sets, as the builder reported for the remote machine.

### Caveats the manager adds

- **The poll-count assertion is exact and depends on timing.** It expects ten timers
  5ms apart to fire in ten separate wake-ups. It was stable in all 30 runs across both
  machines, but a stall of 5ms or more could merge two wake-ups and change the counts.
  That would be a flaky probe, not a change in the finding.
- **The heap cost of the `fc-std` wakers is *read*, not measured.** One
  `Arc<Mutex<ReadinessVec>>` plus one `Arc` per future per `try_join` call comes from
  the source. Counting allocations needs a custom global allocator, which needs
  `unsafe`, so it was left out.
- **`tokio` is outside either configuration's "zero `Arc`, zero `Mutex`".** The
  `alloc`-only verdict covers the join path of `futures-concurrency` only; the runtime
  and its timer still use both.

---

## Review

Response to [REVIEW-22785f8.md](./REVIEW-22785f8.md) (manager + Codex Astra):

- **R1 — Sibling futures are dropped by `TryJoin`'s destructor, not by the `Err` poll**
  - **Verdict:** accepted
  - **Resolution:** Added `pinned_try_join_drops_siblings_only_when_dropped` in `src/lib.rs`, measuring `dropped_after_err_poll = 1/10` while the pinned `TryJoin` remains in scope and `dropped_after_try_join_drop = 10/10` once it leaves scope (verified on `devbox` in both `fc-std` and `alloc`-only modes). Updated the assertion message in `short_circuit_error_drops_siblings_before_return` and reworded `FINDINGS.md` so "short-circuit" is stated as early resolution and sibling cancellation is attributed accurately to `TryJoin`'s `PinnedDrop`.
- **R2 — Make the "zero `Arc` / zero `Mutex` in the library" configuration measured, not read**
  - **Verdict:** accepted
  - **Resolution:** Updated `Cargo.toml` to depend on `futures-concurrency = { version = "7.7.1", default-features = false, features = ["alloc"] }` with `[features] default = ["fc-std"]` and `fc-std = ["futures-concurrency/std"]` (`Cargo.lock` required no changes and passes `--locked` in both modes). Added `waker_poll_count_tradeoff_std_vs_alloc_only` using a safe `Pin<Box<F>>` `PollCountingFuture` and measured `[2; 10]` (total `20`) under `fc-std` vs. `[2, 3, 4, 5, 6, 7, 8, 9, 10, 11]` (total `65`) under `--no-default-features` on `devbox`. Quoted both test outputs, gave per-configuration verdicts, and kept *measured* and *read* labels separate.
- **R3 — The happy-path timing bound alone does not prove overlap**
  - **Verdict:** accepted
  - **Resolution:** Added `started_at` and `completed_at` (`Option<Instant>`) to `ItemLifecycle` in `src/lib.rs`, asserted `latest_started < earliest_completed` and per-item `completed_at - started_at >= 40ms` in `happy_path_concurrent_stack_borrowing` while keeping the `< 180ms` bound intact, and labelled the `>= 35ms` / `>= 8ms` floors as sanity checks only in both code comments and `FINDINGS.md`.
- **R4 — `Cell` is in the module**
  - **Verdict:** accepted
  - **Resolution:** Explicitly stated in `FINDINGS.md` (both verdict table and audit section) that `process_batch` and the two prompt tests use none of `Arc`, `Mutex`, `Rc`, `RefCell`, `Cell`, atomics, channels, `spawn`, or `unsafe`, and that `std::cell::Cell` appears only in the three added probe tests, on purpose.
- **R5 — Two statements claim more than their evidence**
  - **Verdict:** accepted
  - **Resolution:** Reworded `FINDINGS.md` so compilation is credited only with proving that borrows ended (not that destructors ran, given `mem::forget`), while the drop guards and `vec.rs:187-202` prove the drops. Reworded `src/lib.rs` comments and `FINDINGS.md` so `LocalContext` is accurately described as owning a `String` (making the type `'static`), while `&local_ctx` and the `&mut` slots are the non-`'static` stack-local borrows.

---

## Deviations From the Prompt and Reversible Assumptions

1. **Standalone crate instead of existing workspace scaffolding (required by brief):** Created a self-contained crate with its own `[workspace]`, `Cargo.toml`, `Cargo.lock`, and `.gitignore` under `prototypes/c6_futures_concurrency/` without modifying any root files.
2. **`futures_concurrency::prelude::TryJoin` is not directly nameable in `futures-concurrency 7.7.1`:** The prompt wrote `futures_concurrency::prelude::TryJoin::try_join (.try_join().await)`. In `futures-concurrency 7.7.1`, `src/lib.rs:173` re-exports the trait anonymously (`pub use super::future::TryJoin as _;`), so `futures_concurrency::prelude::TryJoin` is not a nameable path. The nameable trait is `futures_concurrency::future::TryJoin`. The prototype uses `use futures_concurrency::prelude::*;` and invokes `futures.try_join().await`.
3. **Optional lifecycle probe arguments on `process_batch`:** To provide runtime evidence of concurrent overlap (`started_at`, `completed_at`) and sibling drop timing (`dropped`, `dropped_at`) without adding `Arc` or `Mutex`, `process_batch` accepts `lifecycles: Option<&mut [ItemLifecycle]>` and `after_try_join: Option<&mut Option<Instant>>` in addition to constructing its stack-local `LocalContext` and stack-local `results: Vec<Option<String>>`.
4. **Feature toggle `fc-std` (default) vs. `--no-default-features`:** Added per R2 so default `cargo test` exercises `futures-concurrency`'s default `std` waker path while `cargo test --no-default-features` measures the `alloc`-only waker path.
5. **Minimal Tokio features (`macros`, `rt`, `time`):** Selected minimal features instead of `full`, running `#[tokio::test]` on Tokio's default `current_thread` single-threaded scheduler.
6. **Three added probe tests alongside the two prompt tests:** Kept both required `#[tokio::test]` cases with unloosened bounds (`< 180ms`, `< 150ms`) and added `intra_task_allows_non_sync_stack_borrows`, `pinned_try_join_drops_siblings_only_when_dropped`, and `waker_poll_count_tradeoff_std_vs_alloc_only` (using `Cell` only in these probe tests).

---

## Operational Caveat & What Could Not Be Tested

- **Partial mutations on external `&mut` buffers during short-circuit:** In `process_batch`, `results` is stack-local and discarded on `Err`. However, if a caller passes an external `&mut [T]` slice into a `try_join` batch and a fast sibling completes and mutates its slot before a slower sibling returns `Err`, `TryJoin` drops only the futures and its internal `OutputVec`—it cannot roll back in-place mutations already written to caller-owned `&mut` slots. Callers borrowing external `&mut` state must account for partial writes on `Err`.
- **Multi-core parallelism:** Not tested here; `Vec::try_join` is intra-task concurrency (all branches are polled sequentially on one task), so it overlaps async I/O wait time but does not parallelize CPU-bound work across threads.
- **High-`N` scaling benchmark of `alloc`-only O(N) re-polling:** Measured at `N = 10` (`65` polls vs. `20` polls); quadratic `O(N^2)` total polls for `N` staggered wakeups at large `N` (e.g., `N = 1000`) was not benchmarked.
- **Miri verification of `futures-concurrency`'s internal `unsafe`:** Not run; `FutureVec::new` (`mem::transmute_copy`) and slice-element `Pin::new_unchecked` were audited by source reading only.
- **Unwind/panic behaviour inside a branch:** Not tested; only `Result::Err` early resolution was exercised (though `TryJoin`'s `PinnedDrop` would also run during stack unwinding under `panic = "unwind"`).
