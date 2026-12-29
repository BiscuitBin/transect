# Experiment Plan

Toolchain: Rust `1.99.1` (pinned in `rust-toolchain.toml`).
Environment: Remote Linux (`x86_64`) for execution and logs; all crates and runner scripts are written to build and run on macOS (Apple silicon) too, with one command per card in `MAC.md`.
Raw logs: Every run is invoked through `scripts/run_logged.sh`, which records the command, git commit, date/time, OS/kernel, CPU model, core count, memory, starting load average, `rustc --version`, complete unedited stdout/stderr, exit code, and ending load average under `logs/<card>/`.
Isolation: Each card lives in its own crate directory (`k07/`, `k07/napi_lint/`, `k12/`, `k13/`) with its own `[workspace]` table and committed `Cargo.lock`. All measurements run one at a time with no concurrent unrelated work.

---

## Card k07: alignment of Arrow data written by JavaScript, and a Node binding's lints

### Layout and exact versions
- `k07/js/`: Node script (`generate.mjs`) with `package.json` and `package-lock.json` pinning `apache-arrow` to exact `21.2.0`. Writes the 27 decimal IPC streams plus 1 non-decimal IPC stream into `k07/streams/` along with a `manifest.json` containing SHA-256 hashes and metadata. The streams and manifest are committed so results are reproducible and inspectable.
- `k07/`: Rust crate with its own `[workspace]` table and `Cargo.lock`, depending on `arrow-ipc = "=60.2.0"`, `arrow-buffer = "=60.2.0"`, `arrow-array = "=60.2.0"`, and `arrow-schema = "=60.2.0"`.
- `k07/napi_lint/`: Separate Rust crate with its own `[workspace]` table and `Cargo.lock`, depending on `napi = { version = "=3.17.0", default-features = false, features = ["napi8"] }` and `napi-derive = "=3.8.0"`.

### Design
1. **Stream generation (JS, `apache-arrow` `21.2.0`):**
   - 27 decimal tables: row counts `1, 2, 3, 4, 5, 7, 9, 16, 17` across 3 shapes:
     - Shape 1: `[dec]` (`Decimal(2, 20, 128)`).
     - Shape 2: `[i32, dec]` (`Int32` with `0, 1, ..., n-1`, `nullValues: [null]`, no nulls; then `dec`).
     - Shape 3: `[utf8, dec]` (`Utf8` with `"row-0", "row-1", ..., "row-(n-1)"`, `nullValues: [null]`, no nulls; then `dec`).
     - In `dec`: built with `makeBuilder({type: new Decimal(2, 20, 128), nullValues: [null]})`; row `i` (0-based) is `null` when `(i + 1) % 4 === 0`, otherwise `new Uint32Array([100 * i + 25, 0, 0, 0])`.
     - Each table is constructed via `new Table({...})` from finished vectors (`builder.finish().toVector()`) and serialized with `tableToIPC(table, 'stream')`.
   - 1 non-decimal table (`no_decimal`): 5 rows with columns `s: Utf8` (`["row-0", null, "row-2", "row-3", null]`), `f: Float64` (`[1.5, 2.5, null, 4.5, 5.5]`), `i: Int32` (`[10, null, 30, 40, 50]`), each built with `makeBuilder({type: ..., nullValues: [null]})`, assembled with `new Table({ s, f, i })`, serialized with `tableToIPC(table, 'stream')`.
2. **Parts A and B (Rust zero-copy decoding at controlled addresses):**
   - For each of the 28 streams and each start offset `align_offset` in `{0, 8, 1}` (Part A = `0`, Part B = `8` and `1`):
     - Allocate a 64-byte-aligned backing allocation of size `len + 64` using `std::alloc::Layout::from_size_align(len + 64, 64)` wrapped in an `Arc` owner.
     - Copy the raw IPC bytes into `base_ptr + align_offset`.
     - Construct an `arrow_buffer::Buffer` without copying using `Buffer::from_custom_allocation(NonNull::new(base_ptr.add(align_offset)), len, owner)`.
     - Verify and log `(buf.as_ptr() as usize) % 64 == align_offset` and `buf.len() == len`.
     - Decode using `arrow_ipc::reader::StreamDecoder::new().with_require_alignment(true)`, feeding `&mut buf` to `decode()` until `Ok(None)` or `Err(e)`, and calling `finish()` on EOF.
     - Record accept/reject, exact error message on rejection, and on acceptance:
       - Verify decoded row count, schema, null positions, and values match the JS inputs.
       - Walk every column's `ArrayData` (recursively including null bitmaps and data buffers) and check whether every non-empty buffer range `[ptr, ptr + len)` lies inside `[start_ptr, start_ptr + ipc_len)`. Report zero-length buffers explicitly as well.
   - Source inspection: locate the exact file(s) and line number(s) in pinned `arrow-ipc 60.2.0` / `arrow-buffer 60.2.0` / `arrow-array 60.2.0` where alignment is checked and what alignment/pointer it checks against. Also dump the IPC message and FlatBuffers `RecordBatch` buffer offsets of the JS streams to cross-check the empirical accept/reject pattern.
3. **Part C (`napi-rs` `unsafe_code` lint levels):**
   - `k07/napi_lint/src/lib.rs` defines one trivial `#[napi] pub fn add_one(x: i32) -> i32 { x + 1 }` with no `unsafe` in user code.
   - Crate attributes gated by Cargo features:
     - `--features lint-forbid` enables `#![forbid(unsafe_code)]`.
     - `--features lint-deny` enables `#![deny(unsafe_code)]`.
   - Run `cargo check` for each level, capturing exact compiler diagnostics and error counts.

### Decision criteria (which result answers each way)
- **Parts A & B:**
  - For each `(start_offset, shape)` pair, counts of accepted vs rejected tables directly answer which start addresses and table shapes `StreamDecoder::with_require_alignment(true)` accepts.
  - Zero-copy check: if every non-empty buffer of every column lies within `[start_ptr, start_ptr + ipc_len)`, decoding was zero-copy into the input memory; if any non-empty buffer lies outside that range, a copy occurred.
  - Source check identifies the exact alignment requirement (e.g., per-type alignment like 16 for `Decimal128` vs 8 for `Float64` vs 4 for `Int32` vs 64, checked against virtual address or relative offset).
- **Part C:**
  - Exit code 0 with 0 errors -> compiles under that lint level.
  - Non-zero exit code with `unsafe_code` diagnostics -> does not compile under that lint level; report exact error count and quote first errors.

### Controls
- **Parts A & B negative control (alignment enforcement absent):** Decode all 28 streams at offsets `0`, `8`, and `1` with `StreamDecoder::new().with_require_alignment(false)`. *Must show:* all 28 tables decode cleanly at all 3 offsets with exact value equality, proving every stream is valid Arrow IPC and rejections in A/B come solely from alignment enforcement.
- **Parts A & B positive controls (alignment enforcement present & working):** Generate a Rust-written Arrow IPC stream (via `arrow_ipc::writer::StreamWriter` with `Int32` + `Decimal(20, 2)` columns) and decode it with `with_require_alignment(true)`:
  - At offset `0` (`addr % 64 == 0`): *Must show* acceptance with all non-empty buffers inside the input range (proving our custom-allocation wrapper does not spuriously fail).
  - At offset `1` (`addr % 64 == 1`): *Must show* rejection with an alignment error (proving `with_require_alignment(true)` genuinely inspects the memory address we place the bytes at).
- **Part C negative control (lint disabled):** Compile the exact same `#[napi]` function with `#![allow(unsafe_code)]` (no lint feature). *Must show:* compiles with exit code 0 and 0 errors.
- **Part C positive control (deliberate `unsafe`):** Compile with `--features deliberate-unsafe,lint-forbid` and `--features deliberate-unsafe,lint-deny` (adding a single `unsafe { 0 }` expression in user code). *Must show:* fails to compile with `unsafe_code` errors at BOTH `forbid` and `deny`, proving both lint attributes are active.

### Doubt checks
- Compare `Buffer::from_custom_allocation` (buffer `offset == 0`, base pointer at `64k + align_offset`) against `Buffer::slice_with_length(align_offset, len)` on a 64-byte-aligned `Buffer` to verify whether `Buffer`'s internal offset vs pointer changes the result.
- Run the full A+B sweep across 2 distinct heap allocations per table/offset to confirm address-modulo invariance.
- In Part C, also check `[lints.rust] unsafe_code = "forbid"` / `"deny"` equivalence or verify macro expansion with `cargo check` error span so we know whether errors originate inside `#[napi]` macro expansion.

### Repetitions
- Deterministic checks: 1 full sweep of 28 tables × 3 offsets × 2 independent heap allocations (plus controls and slice cross-check). Part C: 1 `cargo check` per lint level and control (with clean check artifacts / distinct target or features so diagnostics are never cached away).

---

## Card k12: stopping a group of tasks when one fails

### Layout and exact versions
- `k12/`: Rust crate with its own `[workspace]` table and `Cargo.lock`, depending on `tokio = { version = "=1.54.2", features = ["rt-multi-thread", "time", "sync"] }`.
- **Debug build** (`cargo build` / `cargo run`, without `--release`).
- Runtime: `tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()`.

### Design
- Shared state per trial:
  - `held: Arc<AtomicUsize>` (incremented on `Guard::new`, decremented on `Guard::drop` with `Ordering::SeqCst`).
  - `trial_epoch: Instant` (captured before releasing the tasks).
  - `zero_at_nanos: Arc<AtomicU64>` and `zero_notify: Arc<Notify>`: when `Guard::drop` sees `held.fetch_sub(1, SeqCst) == 1`, it stores `trial_epoch.elapsed().as_nanos() as u64` into `zero_at_nanos` and calls `zero_notify.notify_waiters()`.
  - `ready: Arc<AtomicUsize>` + `all_ready: Arc<Notify>` + `watch::channel(false)`: every JoinSet task creates its `Guard` BEFORE incrementing `ready` and awaiting `start_rx.wait_for(|&go| go)`. The parent waits until `ready == 5` (and asserts `held == 5`), records `t_release = Instant::now()`, and calls `start_tx.send(true)`.
  - Failing task: after release, sleeps `30 ms` (`tokio::time::sleep(Duration::from_millis(30))`) and returns `Err("boom")` (error mode) or executes `panic!("k12_intentional_panic")` (panic mode).
  - Other 4 tasks: after release, loop 10 times sleeping `50 ms` each (`for _ in 0..10 { tokio::time::sleep(Duration::from_millis(50)).await; }`), then increment `completed_workers` (`AtomicUsize`).
  - Panic hook: install a hook that increments an `intentional_panics` counter and suppresses stderr printing ONLY for payload `"k12_intentional_panic"`, forwarding all other panics to the previous hook.
- **Part A:**
  - Parent loops on `set.join_next().await` until the first error (`Ok(Err(_))`) or panic (`Err(e)` where `e.is_panic()`), then calls `set.shutdown().await`.
  - Immediately after `shutdown().await` returns, record:
    - `elapsed_ms`: `t_release.elapsed()` in ms.
    - `held_after_shutdown`: `held.load(SeqCst)`.
    - `completed_workers`: `completed.load(SeqCst)`.
  - Wait until `held == 0` (safety barrier, if non-zero) before the next run.
- **Part B:**
  - Parent awaits `set.join_next().await` until the first error or panic, then calls `drop(set)`.
  - Immediately after `drop(set)` returns, with NOTHING awaited in between:
    - Record `t_after_drop = trial_epoch.elapsed().as_nanos() as u64`.
    - Record `held_after_drop = held.load(SeqCst)`.
  - If `held_after_drop > 0`, await `zero_notify` until `held.load(SeqCst) == 0` (with a 5 s timeout), read `zero_at_nanos`, and compute `delay_ns = zero_at_nanos.saturating_sub(t_after_drop)`. (If `held_after_drop == 0`, delay is 0 ns.)
  - Report: count of trials with `held_after_drop > 0`, and min/median/max delay both over all trials and over only the trials where `held_after_drop > 0`.
- **Part C:**
  - Same as Part A, except worker 0 spawns a detached task via plain `tokio::spawn` BEFORE signaling readiness.
  - The detached task acquires its own `DetachedGuard` (separate `detached_held: Arc<AtomicUsize>`, separate `detached_drop_nanos: Arc<AtomicU64>`, separate `detached_done: Arc<Notify>`), and runs 10 × 50 ms sleeps, using a thin `FirstPollSignal` wrapper around the first `sleep(50ms)` that polls the inner sleep once (registering the timer and returning `Pending`) and then sets `detached_sleeping = true` + notifies `detached_ready`.
  - Parent waits until `ready == 5`, `held == 5`, `detached_held == 1`, and `detached_sleeping == true`, then releases the 5 JoinSet tasks.
  - On first error (and separately on first panic), parent calls `set.shutdown().await`, immediately records `t_shutdown = trial_epoch.elapsed()`, `held_after_shutdown`, and `detached_held_after_shutdown`, then awaits `detached_done` to measure `detached_after_shutdown_ms = (detached_drop_nanos - t_shutdown)` and whether the detached task ran all 10 sleeps to completion.

### Decision criteria
- **Part A:**
  - If `shutdown().await` stops the other 4 tasks promptly, elapsed time will be near 30 ms (far below 500 ms), `held_after_shutdown == 0`, and `completed_workers == 0`.
  - If `shutdown().await` waits for tasks to finish or leaves guards behind, elapsed time will approach 500 ms or `held_after_shutdown > 0` / `completed_workers > 0`.
- **Part B:**
  - If dropping `JoinSet` cancels synchronously before `drop(set)` returns, `held_after_drop` will be `0` in all trials with 0 delay.
  - If dropping `JoinSet` only signals abort asynchronously, `held_after_drop > 0` in some or all trials, with measurable positive delay until the worker threads drop the remaining task futures.
- **Part C:**
  - If `JoinSet::shutdown().await` stops transitive `tokio::spawn` tasks, `detached_held_after_shutdown == 0` and it will not complete its 10 × 50 ms sleeps.
  - If plain `tokio::spawn` tasks are detached from the `JoinSet`, `detached_held_after_shutdown == 1` when `shutdown().await` returns, and the detached task continues running for ~470 ms after shutdown until its 10 × 50 ms sleeps complete.

### Controls
- **Control 1 (Absent — no early failure):** All 5 tasks sleep 10 × 50 ms and return `Ok(())`; parent drains all 5 and calls `shutdown().await` (3 runs). *Must show:* elapsed time ≥ 500 ms, all 4 workers reach their end (`completed_workers == 4`), `held == 0`. Proves the 10 × 50 ms sleeps actually run to full duration when not cancelled.
- **Control 2 (Present — deliberate held guard):** Parent holds an extra `Guard` outside the `JoinSet` across `shutdown().await` and drops it from a spawned timer 20 ms later (3 runs). *Must show:* `held_after_shutdown == 1` and delay to `0` is ~20 ms. Proves our guard counter and `zero_at_nanos` timer detect a held guard and measure release delay accurately.
- **Control 3 (Present — un-abortable synchronous sleep in one worker):** Worker 0 executes `std::thread::sleep(Duration::from_millis(80))` right after release before its next `.await` (3 runs under `shutdown`, 3 runs under `drop`). *Must show:* `shutdown().await` takes ≥ 80 ms, and `drop(set)` observes `held_after_drop >= 1` with delay ≥ 40 ms. Proves both Part A and Part B detect tasks that are still running/held.

### Doubt checks
- **Panic hook check:** Run 10 panic trials in Part A and 20 in Part B with the unmodified default panic hook (stderr printing enabled) to verify whether silencing intentional panic stderr output changes shutdown time or guard-drop behavior.
- **Parent execution context check (Part B):** Run 30 error trials of Part B where the parent itself runs inside `tokio::spawn` (on one of the 2 worker threads) instead of `rt.block_on` (on the main thread), and 30 trials where the parent spins synchronously for 2 ms after `drop(set)` before awaiting, to test whether worker-thread occupancy or lack of yielding changes when guards reach zero.

### Repetitions
- Part A: **50 runs** with error, **50 runs** with panic (card requires ≥ 30 each).
- Part B: **350 trials** with error, **350 trials** with panic (card requires ≥ 300 each).
- Part C: **30 runs** with error, **30 runs** with panic.
- Controls: 3 runs each. Doubt checks: 10–30 runs as listed above.

---

## Card k13: many futures on one task, joined until the first error

### Layout and exact versions
- `k13/`: Rust crate with its own `[workspace]` table and `Cargo.lock`:
  - `futures-concurrency = { version = "=7.7.1", default-features = false, features = ["alloc"] }`
  - Crate feature `default = ["futures-concurrency/default"]` so:
    - `cargo run` runs with `futures-concurrency`'s default features.
    - `cargo run --no-default-features` runs with ONLY `futures-concurrency`'s `alloc` feature.
    - `cargo tree -e features` is logged before each run to prove the exact resolved feature set.
  - `tokio = { version = "=1.54.2", features = ["rt", "time"] }`.
- **Debug build**, current-thread runtime (`Builder::new_current_thread().enable_all().build()`), **no `tokio::spawn`**.

### Design
- Custom `#[global_allocator]` (`CountingAlloc`) wrapping `std::alloc::System` with atomic counters (`alloc_count`, `realloc_count`, `dealloc_count`, `alloc_bytes`) gated by an `AtomicBool` measurement toggle so Part C can report exact heap allocation counts without overhead outside Part C.
- **Part A (10 stack-borrowing futures, 40 ms sleep):**
  - Stack locals: `let shared_val: u64 = 1000;` and `let mut slots: Vec<u64> = vec![0; 10];`, plus `Cell<usize>` counters `active` and `max_active` and `RefCell<Vec<(usize, u128, u128)>>` for `(idx, start_us, end_us)` timestamps relative to `t0`.
  - Build a `Vec` of 10 futures from a single `async fn` (no boxing) borrowing `&shared_val` and `&mut slots[i]` via `slots.iter_mut().enumerate()`.
  - Each future increments `active` (updating `max_active`), records `start_us`, awaits `tokio::time::sleep(Duration::from_millis(40))`, writes `*slot = *shared_val + idx as u64`, records `end_us`, decrements `active`, and returns `Ok(())`.
  - Time from immediately before the first poll (`let t0 = Instant::now(); futures.try_join().await`) until `try_join` returns. Verify all 10 slots equal `1000 + idx`.
- **Part B (early error & drop timing):**
  - 10 futures (`idx = 0..10`), each taking ownership of a `DropGuard<'_>` (holding `&Cell<usize>`) from BEFORE `try_join()` is called and binding `let _guard = guard;` across its `.await`.
  - Choice made explicit: "number 3" is 0-indexed `idx == 3` (the 4th element); we also run a single sanity check with 1-indexed `idx == 2` to confirm index position within `1..9` does not change the result.
  - `idx == 3` sleeps 10 ms and returns `Err("boom")`; the other 9 sleep 300 ms and return `Ok(())`.
  - **B1 (pinned join awaited by reference):**
    ```rust
    let drops_on_error;
    {
        let mut join = std::pin::pin!(futures.try_join());
        let res = (&mut join).await;
        assert!(res.is_err());
        drops_on_error = drop_count.get();
    } // join itself is destroyed here
    let drops_after_destroy = drop_count.get();
    ```
  - **B2 (plain `futures.try_join().await`):**
    - Measure both:
      - `let (res, drops_before_semi) = (futures.try_join().await, drop_count.get());` followed by `let drops_after_semi = drop_count.get();`
      - And standalone `let res = futures.try_join().await; let drops_after_plain = drop_count.get();`
- **Part C (source audit + heap allocation counts):**
  - Read the exact source files of `futures-concurrency 7.7.1` and `tokio 1.54.2` in Cargo's registry cache to determine, with file and line citations:
    1. Does `Vec`'s `try_join` path create `Arc` or `Mutex` values with default features?
    2. Does it create `Arc` or `Mutex` values with only `alloc`?
    3. Does `tokio`'s current-thread runtime (`Builder::new_current_thread`) or its timer (`tokio::time::sleep`) create `Arc` or `Mutex` values?
  - Measure heap allocations (`alloc_count`, `realloc_count`, `dealloc_count`, `alloc_bytes`) per `try_join().await` (excluding building the input `Vec`, and separately reporting input `Vec` allocation) in three regimes, under both `default` and `alloc`-only:
    1. 10 immediately-ready non-tokio futures (isolating `futures-concurrency`).
    2. 10 manually-yielding non-tokio futures (1 pending poll each, isolating waker/poll state allocations in `futures-concurrency`).
    3. 10 `tokio::time::sleep(5ms)` futures (including tokio timer path).
- **Part D (poll counts when futures become ready 5 ms apart):**
  - 10 futures (`idx = 0..10`), each wrapping `tokio::time::sleep(Duration::from_millis((idx as u64 + 1) * 5))` (5, 10, 15, ..., 50 ms) in a `PollCountingFuture` that increments `polls[idx]` on every `Future::poll` call and records the timestamp when it returns `Poll::Ready`.
  - Run under both `default` features and `alloc`-only features. Report the full 10-element poll count list per run and summary across runs.

### Decision criteria
- **Part A:**
  - Elapsed time ~40 ms (<< 400 ms), `max_active == 10`, and all 10 `start_us < min(end_us)` -> futures run concurrently (overlap) on the single thread.
  - Elapsed time ≥ 400 ms and `max_active == 1` -> futures run sequentially.
- **Part B:**
  - `drops_on_error == 10` -> `try_join` eagerly drops the remaining 9 pending futures before returning `Err`.
  - `drops_on_error == 1` (only failing future dropped) and `drops_after_destroy == 10` -> `try_join` retains the remaining 9 futures inside the join state until the join itself is dropped.
  - Any intermediate value is reported directly with per-index drop records.
- **Part C:**
  - Explicit yes/no per question backed by exact crate source file and line citations, cross-checked against observed heap allocation counts.
- **Part D:**
  - Polls near `[2, 2, ..., 2]` -> selective wakeup (only woken future is re-polled).
  - Polls near `[2, 3, 4, ..., 11]` -> linear/all-pending re-poll on every wakeup.
  - Actual observed counts reported directly for both feature sets.

### Controls
- **Part A negative control (sequential):** Await the exact same 10 × 40 ms futures sequentially (`for f in futures { f.await?; }`, 3 runs). *Must show:* elapsed time ≥ 400 ms and `max_active == 1`.
- **Part A positive control (concurrent):** Join two 40 ms futures with `tokio::join!` (3 runs). *Must show:* elapsed time ~40 ms (< 75 ms) and `max_active == 2`.
- **Part B controls:**
  - Absent control: construct the 10 guarded futures and read `drop_count` before polling -> *must show* `0`.
  - Present control: drop the unpolled `Vec` of 10 futures -> *must show* `10`; also drop 1 standalone guard -> *must show* `+1`.
- **Part C allocator controls:**
  - Absent control: run a stack-only computation inside the counting window -> *must show* `0` allocs, `0` bytes.
  - Present control: allocate `std::hint::black_box(Box::new([0u8; 64]))` and drop it inside the counting window -> *must show* `1` alloc, `64` bytes, `1` dealloc.
- **Part D controls:**
  - Absent/minimum control: 10 immediately-ready futures -> *must show* `[1, 1, 1, 1, 1, 1, 1, 1, 1, 1]`.
  - Present/multi-poll control: a single future returning `Pending` 3 times (waking itself via `cx.waker().wake_by_ref()`) before returning `Ready` -> *must show* `4` polls.

### Doubt checks
- **Part B:** Check both `idx == 3` (0-based) and `idx == 2` (1-based 3rd) and record which specific indices dropped on error vs on join destruction.
- **Part D (timer coalescing check):** Real 5 ms timers can occasionally coalesce into a single wakeup tick on a busy kernel. Record exact readiness timestamps for every run, AND run two doubt checks:
  1. 3 runs with 20 ms spacing (`(i + 1) * 20` ms) to avoid timer coalescing.
  2. 3 runs with a deterministic driver (no OS timers: a custom single-task waker sequence waking futures `0, 1, ..., 9` strictly one per poll round) to prove the exact algorithmic poll counts free of timer jitter.

### Repetitions
- Run the entire `k13` suite twice: once with `futures-concurrency` default features, once with `--no-default-features` (`alloc` only).
- Part A: **20 runs** per feature set (card requires ≥ 10).
- Part B: **10 runs** per feature set (both B1 pinned and B2 plain).
- Part C: **5 runs** of allocation measurements per regime and feature set (after 1 warmup run outside counting to exclude one-time runtime/TLS init, plus reporting the cold 1st run separately!).
- Part D: **10 runs** at 5 ms spacing per feature set, plus 3 runs at 20 ms spacing and 3 deterministic non-timer runs.
