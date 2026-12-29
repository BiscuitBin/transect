# Experimental Plan

This plan covers cards `k04`, `k05`, and `k14` on branch `repro/g3`. It is committed and pushed before any experiment is built or run. Any change made after seeing data will be listed under "Changes after seeing data" in `RESULTS.md`.

## Shared Infrastructure & Logging

- **Toolchain:** Rust `1.99.1` via repository root `rust-toolchain.toml`.
- **Workspace isolation:** Each card lives in its own directory (`k04/`, `k05/`, `k14/`) with its own `[workspace]` table in `Cargo.toml` and its own committed `Cargo.lock`, pinned with exact `=` versions to the crates named in each card.
- **Logging wrapper (`scripts/run_logged.sh`):** One POSIX-compatible script that works on both Linux and macOS (Apple silicon). For every run it writes complete, unedited stdout and stderr to `logs/<card>/<name>.log` (and echoes to stdout). Each log begins with:
  - command
  - git commit
  - UTC and local date/time
  - OS and kernel (`uname -srmo` / `uname -a`)
  - CPU model (Linux `/proc/cpuinfo` or `lscpu`; macOS `sysctl -n machdep.cpu.brand_string`)
  - number of logical cores (Linux `nproc`; macOS `sysctl -n hw.ncpu`)
  - memory (Linux `free -h` / `/proc/meminfo`; macOS `sysctl -n hw.memsize`)
  - load average (Linux `/proc/loadavg`; macOS `sysctl -n vm.loadavg`)
  - `rustc --version`
  and ends with:
  - exit code
  - load average after the run.
- **Execution hygiene:** Only one experiment runs at a time; no background builds or unrelated tasks run during any measurement. Long DuckDB builds run detached with `-j 2` into temporary build logs outside tracked files, and complete fully before any measurement starts.
- **Mac runners (`MAC.md`):** Each card provides `./<card>/run.sh` that builds (release) and runs the full measurement suite using only Rust and the crates named in the card, writing only inside its directory and the system temporary directory, cleaning up all temporary files on exit, and finishing well within 10 minutes after compilation.

---

## Card `k04`: Heap allocations on the way from a received row to DuckDB

### Crate & Versions
- Directory: `k04/` with standalone `[workspace]`.
- Dependencies: `duckdb = "=1.20001.0"` (`features = ["bundled"]`), `rkyv = "=0.8.18"` (default features).
- Release build (`cargo build --release`).

### Measurement Mechanism
- Install a custom `#[global_allocator]` wrapping `std::alloc::System`.
- Gate counting with an `AtomicBool` (`COUNTING`) and track with `AtomicU64` counters (no allocations inside the allocator hook):
  - `alloc_calls` and `alloc_bytes` (covering `alloc` and `alloc_zeroed`, with `alloc_zeroed` also tracked separately to expose zeroed vs non-zeroed calls)
  - `realloc_calls`, `realloc_old_bytes`, and `realloc_new_bytes` (reporting both new size requested and net byte delta)
  - `dealloc_calls` and `dealloc_bytes`
  - Fixed-size static histogram buckets of requested allocation sizes (zero heap allocation) to inspect what sizes are allocated.
- **Visibility caveat:** DuckDB's internal C++ allocations (`malloc`/`new`) bypass Rust's `#[global_allocator]` and are not counted; this will be stated explicitly in `RESULTS.md`.
- Single-threaded execution during all counted regions; no printing/formatting inside counted regions.

### Data Model & Row Shapes
- Message struct (`#[derive(Archive, Serialize)]` with bytecheck validation via default `rkyv =0.8.18` features):
  - `producer_id: u32`
  - `schema_id: u32`
  - `timestamp: i64`
  - `tags: Vec<(String, String)>` (always 2 string pairs, e.g., `("env", "prod")`, `("region", "us-east-1")`)
  - `values: Vec<RowValue>` where `RowValue` is a 7-variant tagged enum:
    `Null`, `Bool(bool)`, `I64(i64)`, `F64(f64)`, `Str(String)`, `Bytes(Vec<u8>)`, `Timestamp(i64)` (microseconds since epoch).
- **7-column row (primary):**
  1. `BIGINT` (`RowValue::I64`)
  2. `BOOLEAN` (`RowValue::Bool`)
  3. `DOUBLE` (`RowValue::F64`)
  4. `TIMESTAMP` (`RowValue::Timestamp`, mapped to DuckDB `ValueRef::Timestamp(TimeUnit::Microsecond, v)`)
  5. `VARCHAR` (19 ASCII characters, varying per row)
  6. `BLOB` (6 bytes, varying per row)
  7. `VARCHAR` (`RowValue::Null` when `row_idx % 3 == 0` — exact 1/3 of rows — else 13 ASCII characters, varying per row)
- **Additional column counts for Part B (and Part A for comparison):**
  - **4 columns:** `BIGINT, BOOLEAN, DOUBLE, VARCHAR(19)` (mix of fixed and variable-length columns; also check prefix-only `BIGINT, BOOLEAN, DOUBLE, TIMESTAMP` in doubt checks if type sensitivity appears).
  - **8 columns:** the 7 primary columns + `BIGINT`.
  - **10 columns:** the 7 primary columns + `BIGINT, VARCHAR(19), DOUBLE`.
- All archived messages are serialized into properly aligned `rkyv::util::AlignedVec` buffers before warmup and before the counted region.
- **Row count & warmup:** 300 warmup rows (outside counted region, after opening `Appender`), followed by **3,000 counted rows** (divisible by 3 for exact 1/3 nulls, and exceeding DuckDB's 2,048-row vector size). Opening the appender and flushing/closing it happen outside the counted region.

### Parts
- **Part A (Reading):**
  - Loop over 3,000 pre-archived messages inside the counted region.
  - Run `rkyv::access::<ArchivedMessage, rancor::Error>(buf)`, read `producer_id`, `schema_id`, `timestamp`, both `tags` pairs, and borrow all 7 `values` (`&str`, `&[u8]`, primitives), feeding them to `std::hint::black_box`. No DuckDB calls.
- **Part B (Appending):**
  - Use DuckDB's `Appender::append_row` with borrowed values (`duckdb::types::ValueRef<'_>` / `&dyn duckdb::ToSql`, choosing the lowest-allocation borrowing representation supported by `duckdb =1.20001.0`, verified from crate source) in two parameter-passing styles:
    1. **ExactSizeIterator (`duckdb::appender_params_from_iter`):** an iterator whose `len()` is known (`ExactSizeIterator`) over the borrowed row parameters.
    2. **Fixed-size array:** fixed-size array (`[...; K]`) passed directly to `append_row`.
  - For each style and each column count `K ∈ {4, 7, 8, 10}`, measure three separate counted regions on the same 3,000 rows:
    1. `prep_only`: our own per-row work that must happen inside the loop (`rkyv::access` + extracting/assembling the parameter array/iterator), passed to `black_box`, without calling `append_row`.
    2. `append_only`: counter enabled around ONLY `appender.append_row(...)` (with `rkyv::access` + parameter assembly performed just outside the counter toggle for each row).
    3. `combined`: counter enabled continuously across the full per-row loop (access + prep + `append_row`), verifying `combined == prep_only + append_only`.
- **Part C (Damaged bytes):**
  - Take one archived 7-column message (specifically a non-null 7th-column row; also check a null 7th-column row as a secondary check).
  - Record exact byte length `L` (`8 * L` single-bit flips).
  - For every byte `b in 0..L` and bit `k in 0..8`: copy into an aligned buffer, flip bit `1 << k`, run `rkyv::access::<ArchivedMessage, rancor::Error>(&corrupted)`.
  - Classify each flip as:
    - `rejected`: `rkyv::access` returned `Err(_)`.
    - `accepted`: `rkyv::access` returned `Ok(archived)`.
    - Within `accepted`, compare every field (`producer_id`, `schema_id`, `timestamp`, `tags`, and all 7 `values`, comparing `f64` by `to_bits()` and also noting NaN/value differences separately if any) against the original message to count `accepted_different_value` and `accepted_same_value`.

### What Results Answer the Question Each Way
- **Part A:** `0` allocs/row and `0` reallocs/row means `rkyv` validated in-place reading and borrowing performs zero Rust heap allocations; any non-zero count quantifies the exact allocation overhead per row.
- **Part B:** Comparing `prep_only`, `append_only`, and `combined` for `appender_params_from_iter` vs fixed-size array across `K ∈ {4, 7, 8, 10}` tells us: (a) whether Rust heap allocations occur inside `append_row` or in our glue, (b) whether fixed-size array avoids allocations that `appender_params_from_iter` makes (or vice versa, or both are equal), and (c) whether allocations/reallocations/bytes are constant per row, scale with column count `K`, or depend on specific column types.
- **Part C:** The exact triple `(rejected, accepted, accepted_different_value)` out of `8 * L` flips quantifies what fraction of single-bit corruption bytecheck catches versus accepts silently (with or without changing read-back field values). Identical counts across repetitions confirm determinism.

### Controls
1. **Negative allocator control (effect absent):** 3,000 iterations reading fields from a pre-built Rust struct on the stack/slice and feeding them to `black_box`. Must show `0` allocs, `0` reallocs, `0` bytes.
2. **Positive allocator control — alloc (effect present):** 3,000 iterations allocating `Vec::<u8>::with_capacity(64)`, writing bytes, passing to `black_box`, and dropping. Must show `1.000` alloc/row, `0.000` realloc/row, `64.000` bytes/row.
3. **Positive allocator control — realloc (effect present):** 3,000 iterations allocating `Vec::<u8>::with_capacity(16)` and growing via `reserve_exact(64)` (so total capacity becomes 64) and passing to `black_box`. Must show `1.000` alloc/row (16 B) and `1.000` realloc/row (new size 64 B).
4. **Part C controls:**
   - Negative control: unmodified archived message -> accepted, 0 differing fields.
   - Positive reject control: overwrite an enum discriminant byte (or string byte to invalid UTF-8 `0xFF`) -> rejected by `rkyv::access`.
   - Positive silent-change control: flip lowest bit of `producer_id` bytes -> accepted with differing `producer_id`.

### Doubt Checks
- Check `N = 1,002` vs `N = 3,000` (below vs above DuckDB's 2,048-row DataChunk boundary) to detect any amortized/chunk-boundary Rust allocation.
- Check on-disk temp database vs in-memory database for Part B (7 cols) to confirm storage mode does not change Rust global allocations.
- Verify `SELECT COUNT(*)` after flushing Part B matches `warmup + counted` rows so we know rows actually landed in DuckDB.

### Repetitions
- **5 full runs** (controls + Part A + Part B for 4, 7, 8, 10 columns + Part C + doubt checks) to confirm exact repeatability.

---

## Card `k05`: One commit per batch, or many batches per commit

### Crate & Versions
- Directory: `k05/` with standalone `[workspace]`.
- Dependencies: `duckdb = "=1.20001.0"` (`features = ["bundled", "appender-arrow", "vtab-arrow"]`), `crossbeam-channel = "=0.5.17"`.
- Use Arrow types re-exported by `duckdb::arrow` so Arrow versions match `duckdb =1.20001.0` exactly.
- Release build (`cargo build --release`).

### Workload & Measurement Design
- **Data preparation (before clock starts):** Build 500 Arrow `RecordBatch`es of 1,000 rows each (500,000 rows total) with schema (all `NOT NULL`):
  - `event_id: Int64` (`0..500_000`)
  - `ts_us: Int64` (`1_700_000_000_000_000 + event_id`)
  - `val: Int64` (deterministic non-constant values)
  - `tag: Utf8` (10 characters, 256 distinct: `"tag_000000"`..`"tag_000255"`)
  - `producer_id: Utf8` (10 characters, 4 distinct: `"prod_00000"`..`"prod_00003"`)
  - `ingested_at_us: Int64` (`ts_us + 500`)
  Before each timed measurement, create a fresh database file on disk inside a temp directory, open a DuckDB connection, execute `CREATE TABLE events (...)` (all `NOT NULL`), and apply any part-specific setting (`SET fsync_mode = 'FULL'` in Part B), logging `SELECT current_setting('fsync_mode')`. Clone the 500 `RecordBatch` Arc handles into the producer's `Vec` before the clock starts so batch construction is excluded from timing.
- **Pipeline:**
  - Bounded channel `crossbeam_channel::bounded::<RecordBatch>(64)`.
  - One producer thread sends all 500 batches in order and drops the sender.
  - One writer thread receives batches and appends via `Appender::append_record_batch`, flushes with `Appender::flush()`, and commits.
  - **Per-batch mode:** for each received batch: `BEGIN TRANSACTION`, `append_record_batch`, time `flush()` + `COMMIT` together (also recording `flush()` and `COMMIT` separately for diagnostics). Expect 500 commits.
  - **Gathered mode:** receive first batch, record `first_at = Instant::now()`, keep calling `recv_timeout(250ms - elapsed)` while accumulated `rows < 122_880` and `elapsed < 250ms` and channel not disconnected. Then in one transaction: `BEGIN TRANSACTION`, `append_record_batch` for every gathered batch, time `flush()` + `COMMIT`. (With 500 batches of 1,000 rows arriving in memory, expect 4 commits of 123 batches + 1 commit of 8 batches = 5 commits.)
  - **Clock boundaries:** Start `Instant::now()` immediately when releasing the producer thread (synchronized via barrier after both threads are spawned); stop immediately after the writer thread finishes its final commit and `conn.close()` returns `Ok(())`.
  - **Phase breakdown (logged alongside required metrics):** append time, flush+commit median (and sum), `conn.close()` time, number of commits.
  - **Verification (after clock stops):** Re-open the DB file on disk and query `SELECT COUNT(*), MIN(event_id), MAX(event_id), COUNT(DISTINCT tag), COUNT(DISTINCT producer_id) FROM events`. Assert `count == 500_000`, `min == 0`, `max == 499_999`, `distinct_tag == 256`, `distinct_producer == 4`. Delete DB file and any sidecar `.wal`/`.tmp` files afterwards.
- **Pairing & ordering:** Each run measures both `per_batch` and `gathered`, alternating which runs first across run numbers (even runs: `per_batch` then `gathered`; odd runs: `gathered` then `per_batch`) to avoid ordering/cache/thermal bias. Log load average before and after each measurement.

### Parts
- **Part A:** DuckDB default settings. **10 runs** (paired per-batch & gathered).
- **Part B:** `SET fsync_mode = 'FULL'` on the writer connection before the clock starts. **5 runs** (paired per-batch & gathered).
- **Part C (exploratory):** As Part A, while background load processes spawned by our own binary keep the machine busy:
  - 1 CPU-load child process spawning `available_parallelism()` spinning threads.
  - 4 disk-load child processes, each repeatedly writing 64 KiB blocks to a bounded 16 MiB file in the same directory/filesystem as the DuckDB files (wrapping at 16 MiB so disk usage stays bounded at 64 MiB total) and calling `file.sync_all()` after each write.
  - All load children monitor stdin EOF and are killed, waited on, and their files deleted via a RAII guard before post-C runs begin.
  - **5 runs** under load (paired per-batch & gathered), logging load average for every run.
  - **Post-C Part A:** Immediately after stopping and cleaning up all Part C load processes and scratch files, run **5 runs** of Part A again to observe recovery.

### What Results Answer the Question Each Way
- **Per-batch / gathered total time ratio > 1.0** (beyond negative-control spread): gathering batches into larger commits is faster; ratio ≈ 1.0: no meaningful difference; ratio < 1.0: per-batch is faster.
- **What the difference depends on:**
  - Comparing Part A vs Part B shows sensitivity to DuckDB's `fsync_mode` (durability/fsync per commit).
  - Comparing Part A vs Part C and post-C Part A shows sensitivity to CPU and concurrent disk-sync contention.
  - Comparing median flush+commit time × commit count vs append time and `close()` time isolates whether per-transaction commit/WAL/fsync overhead, checkpointing, or Arrow ingestion dominates total time.

### Controls
1. **Negative control (effect absent):** 3 paired runs comparing `gathered` vs `gathered` (identical settings and commit count) on fresh DB files. Must show ratio centered near `1.0` and identical commit counts (`5` vs `5`), establishing baseline noise and confirming no harness bias between first/second slot.
2. **Positive control (effect present):** 2 paired runs of a 50-batch mini-workload where each transaction additionally performs a deliberate 2 ms `std::thread::sleep` (or explicit per-commit companion file `sync_all` + 2 ms sleep) inside the flush-and-commit window. Per-batch (50 commits) must show median flush+commit `>= 2 ms` and total time at least ~95 ms longer than Gathered (1 commit), proving the harness accurately detects and attributes per-commit latency.

### Doubt Checks
- Verify via `SELECT current_setting('fsync_mode')` that Part A's default and Part B's `'FULL'` actually differ (or document if they are the same on this DuckDB version).
- Check `conn.close()` time separately from the commit loop to see whether DuckDB defers WAL checkpointing until close, and check DB / `.wal` file sizes before and after close on a diagnostic run.
- Check whether `Appender` lifetime (one appender reused across commits vs new appender per transaction) works cleanly in `duckdb =1.20001.0` and whether it alters behavior.

### Repetitions
- Controls: 3 negative control pairs, 2 positive control pairs.
- Part A: **10 runs**; Part B: **5 runs**; Part C: **5 runs**; Post-C Part A: **5 runs**. (Same counts on both Linux and Mac; expected post-compile runtime ~2–4 minutes.)

---

## Card `k14`: A small actor beside CPU work

### Crate & Versions
- Directory: `k14/` with standalone `[workspace]`.
- Dependencies: `tokio = "=1.54.2"` (`features = ["rt-multi-thread", "sync", "time", "macros"]`), `rayon = "=1.12.0"`.
- Release build (`cargo build --release`).

### Workload & Measurement Design
- Each case of each run builds a **fresh** Tokio multi-threaded runtime with `worker_threads(2)` and `enable_time()` (and for `Pool`, a fresh `rayon::ThreadPoolBuilder::new().num_threads(2).build()`), and shuts them down cleanly before the next case so idle blocking threads or timers cannot leak across cases.
- **Actor:** Spawned via `rt.spawn(...)`. Loops on `tokio::sync::mpsc::Receiver<oneshot::Sender<()>>` (channel capacity 16); on each received sender, immediately calls `let _ = reply.send(());`. Stops when sender is dropped.
- **Probe (Parts A & B):** Runs on the thread calling `rt.block_on(...)` (outside the 2 worker threads).
  - Waits briefly until load tasks are spawned and (for non-Idle modes) at least one burst has started (`bursts_started >= 1`) so measurements begin under active load, then runs 100 pings:
    - For ping `i in 0..100`:
      - `t0 = Instant::now()`, create `oneshot`, `ping_tx.send(reply_tx).await`, `reply_rx.await`, record `rtt = t0.elapsed()`.
      - If `i < 99`: sleep 5 ms (`tokio::time::sleep(Duration::from_millis(5)).await`), also recording sleep lateness (`actual - 5ms`) as a diagnostic.
  - When all 100 pings finish, sets `stop.store(true, Ordering::Release)` and records `probe_end = Instant::now()`.
- **CPU burst function:**
  - Increments `active_bursts` (`AtomicUsize`), updates `max_concurrent_bursts` via `fetch_max`.
  - Spins in a tight wrapping multiply-add loop with `std::hint::black_box` until `start.elapsed() >= Duration::from_millis(40)`.
  - Decrements `active_bursts`, increments `bursts_completed`, records actual burst duration min/max in atomics for sanity verification.
- **Load tasks (`N` tasks spawned onto the Tokio runtime):**
  - Each loops while `!stop.load(Ordering::Acquire)`:
    - **Idle:** `N = 0` load tasks.
    - **Inline:** calls `cpu_burst(...)` directly inside the async task, then `tokio::task::yield_now().await`.
    - **Blocking:** calls `tokio::task::spawn_blocking(move || cpu_burst(...)).await.unwrap()`, then `tokio::task::yield_now().await`.
    - **Pool:** creates a `oneshot`, submits `move || { cpu_burst(...); let _ = done_tx.send(()); }` to the 2-thread `rayon` pool, awaits `done_rx.await`, then `tokio::task::yield_now().await`.
    - **Gated:** acquires a permit from a shared `Arc<tokio::sync::Semaphore>` with 2 permits (`sem.acquire().await.unwrap()`). Immediately checks `if stop.load(Ordering::Acquire) { drop(permit); break; }`. Otherwise awaits `tokio::task::spawn_blocking(move || cpu_burst(...)).await.unwrap()`, drops the permit, then `tokio::task::yield_now().await`.
  - **Design choice documented:** Once a burst is submitted to `spawn_blocking` or `rayon`, `cpu_burst` itself runs its full 40 ms without aborting mid-burst; tasks check `stop` before submitting (and in `Gated`, again right after acquiring the permit before submitting, matching the card's specification).
- **Drain time (Part B):** After setting `stop = true` at `probe_end`, await all `N` load task `JoinHandle`s; record `drain_time = probe_end.elapsed()`.
- **Part C (`N = 8`, `Inline`, spawned probe):**
  - The probe itself is spawned via `rt.spawn(...)` onto the 2-worker Tokio runtime (main thread only awaits the probe's `JoinHandle` via `rt.block_on`).
  - Records both the 100 ping RTTs and the lateness of every 5 ms `tokio::time::sleep` between pings (99 sleeps; lateness = `actual_elapsed - 5 ms`, reported as both raw signed ms and non-negative `saturating_sub`, with nearest-rank `p99` plus `p50, p95, max`).
- **Nearest-rank percentile definition:** For sorted values `x[0..n]` (0-indexed), `p`-th percentile is `x[((p as f64 / 100.0) * (n as f64)).ceil() as usize - 1]`. For `n = 100`: `p50 = x[49]`, `p95 = x[94]`, `p99 = x[98]`, `max = x[99]`.

### Parts
- **Part A (`N = 8`):** `Idle`, `Inline`, `Blocking`, `Pool`.
- **Part B (`N = 256`):** `Blocking`, `Gated`, `Pool` (also reporting drain time from probe end until all 256 load tasks end).
- **Part C (`N = 8`, `Inline`, spawned probe):** Ping RTTs + sleep lateness of every 5 ms sleep (`p99` nearest-rank).

### What Results Answer the Question Each Way
- **Low ping RTT (close to `Idle`, sub-ms to a few ms):** the CPU offloading strategy keeps the 2 Tokio worker threads responsive to the actor.
- **High ping RTT (tens to hundreds of ms, near multiples of 40 ms):** CPU work starves the Tokio worker threads (`Inline`) or causes severe OS-thread oversubscription/contention (`Blocking` at high `N`).
- **Drain time in Part B:** small drain (~1 burst ≈ 40 ms) indicates bounded in-flight work (`Gated`); large drain (seconds) indicates deep queued backlog (`Pool`) or heavy thread-pool backlog/contention (`Blocking`).
- **Sleep lateness in Part C:** high `p99` lateness (tens of ms) shows that spawning the probe onto a CPU-starved runtime delays timer wakeups and probe scheduling itself; low lateness (near Idle) shows timers/probe are unaffected.

### Controls
1. **Negative control — ping RTT (effect absent):** `Idle` mode (`N = 0`) in Part A. Must show sub-ms / low-ms ping RTTs and `max_concurrent_bursts == 0`.
2. **Positive control — ping RTT (effect present):** `Idle` actor modified to spin/sleep 15 ms per ping for 20 pings. Must show `p50, p95, p99, max >= 15.0 ms`, proving the ping RTT measurement captures latency accurately.
3. **Positive control — burst duration & concurrency counter:** 4 OS threads synchronized on a `Barrier(4)` each running `cpu_burst`. Must show `max_concurrent_bursts == 4` and every burst wall duration `>= 40.0 ms`, proving neither the spin loop nor the concurrency counter can silently fail or be optimized away.
4. **Part C sleep-lateness controls:**
   - Negative control: spawned probe on `Idle` 2-worker runtime (100 pings, 99 sleeps) -> sleep lateness `p99` small (near 0–2 ms).
   - Positive control: spawned probe on a 1-worker Tokio runtime beside 1 inline continuous 40 ms spinner (20 pings, 19 sleeps) -> sleep lateness `p99 >= 20 ms`, proving sleep-lateness detection works.

### Doubt Checks
- Log actual min/max duration of `cpu_burst` calls in every run to verify the compiler did not elide or shorten the 40 ms spin in release mode.
- In Part A `Inline`, compare `tokio::time::sleep(5ms)` vs `std::thread::sleep(5ms)` on the `block_on` thread (1 extra diagnostic run) to verify whether Tokio's time driver being held by busy worker threads delays `block_on`'s own sleep or distorts ping spacing/RTT.
- Log `bursts_completed` and `active_at_probe_start` to confirm load was genuinely running throughout the probe window.

### Repetitions
- **10 runs of Part A**, **10 runs of Part B**, and **5 runs of Part C** (exceeding the required minimums of 10/10/3 on Mac and 5/5/3 on Linux, and identical in `./k14/run.sh` for Mac; expected runtime ~2–3 minutes).
