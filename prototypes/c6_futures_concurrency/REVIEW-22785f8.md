# Review of 22785f8 (manager + Codex Astra, read-only)

Written by the manager for the builder. Fix or rebut each numbered finding, in
`FINDINGS.md` under a new "Review" section: finding, verdict (accepted / rebutted),
resolution. Keep the prompt's two tests and their bounds as they are.

Local rerun of `0805a5b` on the manager's machine (macOS 26 / Darwin 25.4.0, Apple
silicon, `rustc 1.99.1`, `cargo test --locked -- --nocapture`): 3 passed.
`happy_path` elapsed 47.482625ms, `short_circuit` elapsed 16.570375ms, max sibling
drop 16.565708ms. No remote/local disagreement. The manager adds the final local
numbers to `FINDINGS.md` after your last push; leave a "Local macOS results" heading
with `TODO manager` under it.

## Findings

### R1. Sibling futures are dropped by `TryJoin`'s destructor, not by the `Err` poll (manager and Astra, both read; manager measured)

`futures-concurrency-7.7.1/src/future/try_join/vec.rs:138-150` drops only the failing
future and returns `Poll::Ready(Err)`. The pending siblings are dropped in
`PinnedDrop` (`vec.rs:187-202`). `process_batch` passes only because
`futures.try_join().await` drops the temporary at the end of that statement. A
`TryJoin` that is pinned or stored and awaited by reference keeps every sibling (and
its borrows) alive after the `Err` is returned.

The manager measured this in a scratch crate (local macOS): with
`let mut fut = pin!(v.try_join()); let r = fut.as_mut().await;`, 1 of 10 drop guards
had run when `r == Err(..)` was observed, and 10 of 10 after `fut` left scope.

Wanted:
- A fourth test that proves it, e.g. `pinned_try_join_drops_siblings_only_when_dropped`:
  ten futures each holding a guard that increments a shared `&Cell<usize>` on drop
  (a `Cell`, because a `&mut` cannot be read while the pinned join still borrows it);
  item 3 fails after 10ms, siblings sleep 300ms; inside a block,
  `let mut fut = std::pin::pin!(v.try_join()); let r = fut.as_mut().await;` then
  assert `r` is the exact `Err` and the drop count is `1`; after the block assert `10`.
  If it does not behave so on your machine, say so with the output.
- `FINDINGS.md`: say that "short-circuit" means "resolves early", and that cancellation
  of the siblings happens when the `TryJoin` value is dropped. Correct the test
  message at `src/lib.rs:297` and the wording at `FINDINGS.md:38` and `:50` to match.

### R2. Make the "zero `Arc` / zero `Mutex` in the library" configuration measured, not read (manager)

`FINDINGS.md:70` says by source inspection that `default-features = false,
features = ["alloc"]` removes the `Arc<Mutex<ReadinessVec>>` wakers. The manager
compiled and ran exactly that in a scratch crate (local macOS) and it works, so it
can be a measured result.

Wanted:
- In `Cargo.toml`: `futures-concurrency = { version = "7.7.1", default-features = false, features = ["alloc"] }`
  plus `[features] default = ["fc-std"]` and `fc-std = ["futures-concurrency/std"]`.
  `cargo test` then runs the default (std) path exactly as now, and
  `cargo test --no-default-features` runs the alloc-only path. All tests must pass in
  both; quote both outputs.
- A test that measures the trade-off the two waker designs make: N = 10 futures that
  wake at staggered times (sleep `5ms * (i + 1)`), each wrapped in a tiny future that
  counts its own polls into a `&Cell<usize>` (a `Pin<Box<F>>` inner field avoids
  `unsafe`). Print and assert the per-future poll counts for each feature set. The
  manager measured (local macOS): std `[2, 2, 2, 2, 2, 2, 2, 2, 2, 2]`, total 20;
  alloc-only `[2, 3, 4, 5, 6, 7, 8, 9, 10, 11]`, total 65. Assert what you measure,
  with `cfg!(feature = "fc-std")` choosing the expectation, and record the numbers
  with the machine.
- `FINDINGS.md`: state the verdict for "zero `Arc`, zero `Mutex`" per configuration:
  our module (held), `futures-concurrency` std (failed), `futures-concurrency`
  alloc-only (held in the join path, at the cost of polling every pending future on
  every wake), `tokio` (failed in both, runtime and timer). Keep the labels *measured*
  and *read* apart.

### R3. The happy-path timing bound alone does not prove overlap (Astra P3)

`src/lib.rs:194-203` would also pass if one branch slept and nine returned at once,
or with no sleep and 35-180ms of descheduling.

Wanted: record `started_at` and `completed_at` (`Instant`) per item in
`ItemLifecycle`, and assert in the happy path that the latest `started_at` is earlier
than the earliest `completed_at` (all ten were in flight at once) and that each item's
`completed_at - started_at >= 40ms`. Describe the `>= 35ms` / `>= 8ms` floors as
sanity checks only.

### R4. `Cell` is in the module (Astra P2)

`src/lib.rs:323` uses `std::cell::Cell`. The prompt's claim is only "zero `Arc` or
`Mutex`", which holds, but `FINDINGS.md:26` and `:60` list more ("zero atomics, zero
`RefCell`") and do not mention `Cell`.

Wanted: say plainly that `process_batch` and the two prompt tests use none of `Arc`,
`Mutex`, `Rc`, `RefCell`, `Cell`, atomics, channels, `spawn` or `unsafe`, and that
`Cell` appears only in the added probe tests, on purpose.

### R5. Two statements claim more than their evidence (Astra P3)

- `FINDINGS.md:38`: compiling does not prove that destructors ran (a future can be
  forgotten safely). Compilation proves the borrows ended; the drop guards and the
  library source prove the drops.
- `FINDINGS.md:23` and `src/lib.rs:18,88`: `LocalContext` owns a `String`, so the type
  itself is `'static`. What is not `'static` is the borrow `&local_ctx` and the
  `&mut` slots. Reword.

## No finding

Astra found nothing wrong with: the exact slot-string assertion, the exact `Err`
assertion and the unloosened 180ms / 150ms bounds, the real-clock measurement, the
borrow structure (prefix copied once, no ownership smuggled into the futures), and
the `Vec` `try_join` API use in the locked 7.7.1.
