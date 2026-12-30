# Research sweep 6: Should the client use tokio?

- **Question:** would tokio make the client easier to build or more correct, and what can be learned from how Apache DataFusion uses it for I/O and for compute.
- **Who ran it:** one remote Antigravity session (`agy --remote-agent`, Gemini 4 Neon, high), on 2026-12-18 UTC, briefed by Claude Fable 5.2. The maintainer asked for it on 2026-12-18 at 07:32 UTC, in answer to the question on the HTTP client: "have a fresh agy Neon session perform the research (in another rex pane) and you evaluate". The session used subagents of its own.
- **The brief:** `briefs/common.md` followed by `briefs/06-should-the-client-use-tokio.md`. It names no project and no person.
- **What this file is:** the session's report, word for word, below the line. Its "Measured" and "Read" labels, its fit verdicts and its "My read" paragraphs are the session's own. SHA-256 of the report as fetched: `27d4c271994d1d909c1003c085a17e33df239862c09130f59637a0329a30f151`.
- **How far to trust it:** nothing here is a decision, and nobody has reviewed the report as a whole. Its live probes ran on Linux x86_64 only. `06-evaluation.md` beside this file is the planning session's evaluation, with what it checked and what it corrects. `README.md` lists each claim the plan uses.

---

# Sweep 6: Should This Client Use Tokio?

*Read-only breadth-first research sweep. Date: 2026-12-18. Local toolchain used for measurements: `rustc 1.100.0` (`0ef1bc386`), `cargo 1.100.0`, `x86_64-unknown-linux-gnu` (4 vCPUs).*

## Summary Table

| # | Question | Leading Candidates / Patterns | The One Fact That Matters Most |
| --- | --- | --- | --- |
| 1 | What tokio is, at the size we would use it | `tokio` 1.54.2 (`rt`, `net`, `time`, `sync`, ±`rt-multi-thread`) | Minimal Tokio adds only **4 net new crates** over `duckdb 1.20001.0` (`tokio`, `mio`, `socket2`, `pin-project-lite`; `libc` overlaps) on both Linux and macOS, with `rt-multi-thread` adding 0 extra crates, but brings ~1,102 lines containing `unsafe` in `tokio` itself. |
| 2 | How DataFusion uses tokio for I/O and compute | Separate I/O + CPU Tokio runtimes; `SpawnedTask` / `JoinSet`; pull streams | DataFusion chose Tokio for all-core vectorized DAGs + high-fanout object-store I/O; even its maintainers report I/O starvation before CPU saturation, months lost to two-runtime bugs, and cooperative-cancellation hazards—none of DataFusion's motivating drivers apply to a single-writer, single-pusher client. |
| 3 | Tokio inside a Python extension module | Owned/bounded `Runtime` + `AtomicU32` PID check (`opendal`/`temporalio`) vs global `OnceLock` (`pyo3-async-runtimes`, `datafusion-python`, `obstore`) vs `atfork` (`lancedb`, `dd-trace-py`) | Tokio explicitly forbids using/creating a runtime after `fork()` without `exec` (`tokio-1.54.2/src/runtime/mod.rs:241-253`). Across 12 PyO3 repos, leaked global `OnceLock`s caused `Py_Finalize`/`pthread_exit` `SIGABRT` crashes and hangs (`pyo3-async-runtimes#93`, `lancedb#4175`, `temporalio#2046`), while `pthread_atfork`/`register_at_fork(before=...)` deadlocked macOS `fork_exec` (`dd-trace-py#20629`) and broke parents (`statsig#52`); `abi3-py311` works fine. |
| 4 | Tokio and a blocking C++ library | Dedicated `std::thread` + channel (`tokio-rusqlite`, `async-duckdb`) vs `spawn_blocking` pool (`deadpool-sqlite`) | Even inside Tokio apps, idiomatic DuckDB/SQLite wrappers run a **dedicated `std::thread`** (`tokio-rusqlite#9`, Alice Ryhl); Tokio changes almost nothing inside writer thread (a) and cannot cancel an in-flight DuckDB C++ call. |
| 5 | HTTP client under tokio vs blocking | `hyper 1.13.1` (+ `hyper-util[tokio]` + `http-body-util`) vs `reqwest 0.13.5` vs `ureq 3.6.0` vs hand-written `std::net` | **Measured:** `hyper`/`reqwest` lack client-side `Expect: 100-continue` (blasting 3–5 MiB into an early 422+`close()` RST and losing the 422 body, though full-duplex reads 422 if the server keeps the socket open/FINs); `ureq 3.6.0` supports `Expect: 100-continue` (0 B sent, 422 JSON read cleanly, `#![forbid(unsafe_code)]`) but overshot `timeout_global(1.5s)` to **4.52 s** in `write_all`. |
| 6 | Logging crates | Zero-logging runtime tree: `tokio` min + `hyper` + `http-body-util` (+ `hyper-util[tokio]`) or `std::net` | `tokio` minimal and `hyper` (+ `hyper-util[tokio]`) add **zero** logging crates; `hyper-util[client]`/`client-legacy` hardcodes `tracing`+`tracing-core`; `reqwest` hardcodes `log`+`tracing`+`tracing-core`; `ureq 3` hardcodes `log` (note `duckdb`'s default `download-lib` build-dep also pulls `ureq`+`log`+`webpki-roots` at build time). |
| 7 | Determinism and tests | Sans-IO core (`quinn-proto`, `str0m`, `rustls`) vs `tokio::time::pause`/`start_paused`, `tokio-test`, `turmoil`, `loom`, `madsim` | Tokio's test tools add nothing to a pure sans-IO state machine (and `start_paused` is `current_thread`-only and misfires with real sockets); at most `start_paused` helps test the thin I/O shell's backoff/shutdown glue—the exact layer where `str0m` and `rustls` report bugs. |
| 8 | Bounded shutdown & uncancellable work | Manual `Runtime::shutdown_timeout` + `CancellationToken` vs `Drop` (unbounded) vs dedicated thread detach | Dropping a Tokio `Runtime` **blocks forever** on stuck `spawn_blocking` tasks (and panics inside async); `shutdown_timeout(d)` unblocks after `d` only by **detaching/leaking** stuck OS threads—same OS-level trade-off as detaching a `std::thread`, while `select!` adds cancellation-safety pitfalls and dropped `JoinHandle`s silently swallow panics. |
| 9 | Footprint in the host's process | `current_thread` (0 extra threads until DNS/blocking) vs `multi_thread(1)` (+1 thread) | `current_thread` adds **0 threads**, **3 FDs**, **+212 KiB RSS**, **+162.5 KiB** stripped `cdylib` (+890.9 KiB with `hyper`), and **0 signal handlers** without `signal`/`process`—tiny beside DuckDB—but a blocking pool thread still spawns lazily on DNS (`lookup_host`). |
| 10 | The middle ground | `smol`, `async-io`, `futures-lite`, `pollster`, `mio`, vs `std` threads + `Condvar::wait_timeout` | `futures-lite`/`pollster` have no reactor or timers; `smol`/`async-io` (+28–29 / +12 net crates) spawn an irreversible global `"async-io"` thread with fork hazards and lack a maintained HTTP/1.1 client without pulling `tokio` via `hyper`; `std` threads + `Condvar::wait_timeout` adds **0 crates** and maps directly to threads (b) and (c). |
| 11 | Where async is more/less correct by construction | Tokio (for push/timeout/cancel) vs `std` threads + `Condvar` + `std::net`/`ureq` | Tokio clearly helps **2 of 12** needs (single 30 s push deadline & immediate mid-push socket cancel—except DNS), hurts **4** (fork, interpreter exit, single-lock sans-IO core, no-panic discipline), and is neutral on **6** (process-wide single push, shared backoff, 5 s sweeper, disk-limit eviction, stuck disk writes, `unsafe` forbidden in our crates). |

---

## 1. What Tokio Is, at the Size We Would Use It

### Crate Metadata (`tokio`)

| Field | Value | Label & Source (2026-12-18) |
| --- | --- | --- |
| Latest version & release date | `1.54.2`, released `2026-12-11` (`6eb667d`) | **Measured** (`curl -s -A "sweep6-research/0.1" https://crates.io/api/v1/crates/tokio`) & **Read** ([`tokio-1.54.2` release](https://github.com/tokio-rs/tokio/releases/tag/tokio-1.54.2)) |
| MSRV | Rust `1.85` (well below our `1.99`) | **Read** (`Cargo.toml` in `tokio-1.54.2`, crates.io API) |
| Licence | `MIT` (all 4 transitive deps are `MIT` or `MIT OR Apache-2.0` — all allowed) | **Measured** (`cargo tree --format "{p} \| {l}"`) |
| `unsafe` usage | Heavy inside `tokio` and its deps: `tokio-1.54.2/src` has **1,102** lines matching `\bunsafe\b` across **137** files; `mio 1.2.6` has 165; `socket2 0.6.7` has 256; `pin-project-lite 0.2.19` has 23 | **Measured** (`rg -c '\bunsafe\b'` on fetched crates.io sources for `tokio-1.54.2`, `mio-1.2.6`, `socket2-0.6.7`, `pin-project-lite-0.2.19`) |
| Upkeep | Very active; point releases every ~1–2 months across LTS branches (1.54.2 on 2026-12-11 fixed panic-payload drop abort `#8869`) | **Read** ([`tokio/CHANGELOG.md`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/CHANGELOG.md)) |

### Component Breakdown (What Each Feature Actually Does)

| Component / Feature | Implementation in `tokio 1.54.2` | Label & Source (2026-12-18) |
| --- | --- | --- |
| `rt` (`current_thread`) | Single-threaded scheduler that drives tasks, I/O reactor, and timer wheel *only* while a thread is inside `Runtime::block_on`. Spawns **0** worker OS threads on build. | **Read** ([`tokio::runtime`](https://docs.rs/tokio/1.54.2/tokio/runtime/index.html)) & **Measured** (Section 9) |
| `rt-multi-thread` (`multi_thread`) | Work-stealing multi-threaded scheduler; defaults to `std::thread::available_parallelism()` worker OS threads (configurable down to `.worker_threads(1)`). Adds **0 extra crates** in `tokio 1.54.2` (no `num_cpus` dependency). | **Read** (`tokio-1.54.2/Cargo.toml`) & **Measured** (`cargo tree`, Section 9) |
| `spawn_blocking` & blocking pool | Dedicated OS thread pool shared by both `current_thread` and `multi_thread` runtimes. Threads spawn lazily on first blocking call. Defaults: `max_blocking_threads = 512` (`runtime/builder.rs:324`), idle `KEEP_ALIVE = 10s` (`runtime/blocking/pool.rs:231`). | **Read** ([`builder.rs:324`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/builder.rs#L324), [`pool.rs:231`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/blocking/pool.rs#L231)) |
| `time` (timers) | 6-level hierarchical hashed timing wheel (64 slots/level, 1 ms base resolution; O(1) insert/cancel/fire). Driven during runtime park/poll (`Sleep`, `Interval`, `Timeout`). | **Read** ([Tokio timers post](https://tokio.rs/blog/2018-03-timers), [`runtime/time/mod.rs`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/time/mod.rs)) |
| `net` (`tokio::net`) | Wraps `mio 1.2.6` (epoll on Linux, kqueue on macOS) and `socket2 0.6.7` for non-blocking TCP/UDP/Unix sockets. **DNS exception:** `lookup_host` / string `ToSocketAddrs` calls `std::net::ToSocketAddrs::to_socket_addrs` inside `spawn_blocking` (`src/net/addr.rs:182,219`). | **Read** ([`src/net/addr.rs`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/net/addr.rs#L169-L225)) |
| `fs` (`tokio::fs`) | **Not asynchronous OS I/O on stable.** Thin wrapper dispatching ordinary blocking `std::fs` calls onto the `spawn_blocking` thread pool (`src/fs/mod.rs:11-21`). Experimental `io_uring` exists only behind `--cfg tokio_unstable` on Linux. Docs explicitly recommend batching ops into `spawn_blocking` and warn that dropping a future does not cancel an in-flight disk op. | **Read** ([`tokio::fs` docs](https://docs.rs/tokio/1.54.2/tokio/fs/index.html), [`src/fs/mod.rs`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/fs/mod.rs#L1-L145)) |
| `sync` (`tokio::sync`) | Async synchronization primitives: `mpsc`, `oneshot`, `watch`, `broadcast`, `Notify`, `Semaphore`, `Barrier`, `Mutex`, `RwLock`, `OnceCell`. Requires no extra crate dependencies. | **Read** ([`src/sync/mod.rs`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/sync/mod.rs)) |
| `test-util` clock | Virtual time (`time::pause`, `time::advance`, `Builder::start_paused`) for `current_thread` runtimes only (panics on `multi_thread`). Auto-advances when all tasks are parked on timers. | **Read** ([`src/time/clock.rs`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/time/clock.rs#L161-L275), [`src/runtime/builder.rs:2001`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/builder.rs#L2001)) |

### Transitive Dependencies & Overlap with `duckdb 1.20001.0` (**Measured**)

Command run on `rustc 1.100.0` / `cargo 1.100.0` (`2026-12-18`):
`cargo tree --prefix none --no-dedupe --format "{p} | {l}" -e normal --target <TARGET>` (and `-e normal,build`).
Baseline: `duckdb = { version = "1.20001.0", features = ["bundled", "appender-arrow"] }` (released `2026-11-20`, MSRV `1.88`, `MIT`).

| Configuration | Target | Normal Crates (incl. self) | Normal+Build Crates | Overlap with `duckdb` | Net New over `duckdb` | Exact Net New Crates & Licences |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| `duckdb 1.20001.0` (`bundled,appender-arrow`) | `x86_64-unknown-linux-gnu` | 66 | 117 | — | — | — |
| `duckdb 1.20001.0` (`bundled,appender-arrow`) | `aarch64-apple-darwin` | 67 | 118 | — | — | — |
| `tokio 1.54.2` (`rt,net,time,sync`) | `x86_64-unknown-linux-gnu` | 5 | 5 | 1 (`libc 0.2.191`) | **4** | `tokio 1.54.2` (`MIT`), `mio 1.2.6` (`MIT`), `socket2 0.6.7` (`MIT OR Apache-2.0`), `pin-project-lite 0.2.19` (`Apache-2.0 OR MIT`) |
| `tokio 1.54.2` (`rt,rt-multi-thread,net,time,sync`) | `x86_64-unknown-linux-gnu` | 5 | 5 | 1 (`libc 0.2.191`) | **4** | Identical 4 crates (`rt-multi-thread` adds 0 deps) |
| `tokio 1.54.2` (`rt,net,time,sync`) | `aarch64-apple-darwin` | 5 | 5 | 1 (`libc 0.2.191`) | **4** | Identical 4 crates |
| `tokio 1.54.2` (`rt,rt-multi-thread,net,time,sync`) | `aarch64-apple-darwin` | 5 | 5 | 1 (`libc 0.2.191`) | **4** | Identical 4 crates |

**My read:** Taken purely by dependency count and licence compliance, minimal Tokio (`rt`, `net`, `time`, `sync`, ±`rt-multi-thread`) is surprisingly lean: **4 net new crates** over `duckdb`, all MIT/Apache-2.0, zero proc-macros, and zero extra crates on macOS vs Linux. Its real cost is not crate bloat—it is the semantic footprint of adding an evented scheduler + lazy blocking pool (which `tokio::fs` and `tokio::net::lookup_host` still fall back to) and pulling ~1,500 lines of `unsafe` runtime/socket code into dependencies.

---

## 2. How DataFusion Uses Tokio for I/O and for Compute

*Pinned codebase reference: `apache/datafusion` tag `56.0.0` (commit [`7e7ae72a820e2bf87da1205b96639fba334ed2f7`](https://github.com/apache/datafusion/commit/7e7ae72a820e2bf87da1205b96639fba334ed2f7)), resolved via `gh api repos/apache/datafusion/commits/56.0.0 --jq '.sha'` on **2026-12-18** (**Measured**). All sources below **Read 2026-12-18**.*

### Architecture Summary

| Mechanism | How DataFusion implements it | Source (**Read 2026-12-18**) |
| --- | --- | --- |
| **Pull-based stream execution** | `ExecutionPlan::execute(partition, ctx)` returns `SendableRecordBatchStream` (`Pin<Box<dyn RecordBatchStream + Send>>`). Downstream `poll_next()` pulls one vectorized `RecordBatch` at a time, running operators inline on the polling thread for cache locality. | [`datafusion/execution/src/stream.rs`](https://github.com/apache/datafusion/blob/7e7ae72a820e2bf87da1205b96639fba334ed2f7/datafusion/execution/src/stream.rs) · [`datafusion/core/src/lib.rs` L430–504](https://github.com/apache/datafusion/blob/7e7ae72a820e2bf87da1205b96639fba334ed2f7/datafusion/core/src/lib.rs#L430-L504) |
| **Multi-core compute scheduling** | Uses a Tokio `Runtime` as its work-stealing CPU thread pool (`target_partitions` = core count). `RepartitionExec` / `CoalescePartitionsExec` spawn tasks per partition. Explicitly avoids `spawn_blocking` for compute. | [`datafusion/core/src/lib.rs` L507–633](https://github.com/apache/datafusion/blob/7e7ae72a820e2bf87da1205b96639fba334ed2f7/datafusion/core/src/lib.rs#L507-L633) |
| **Two-runtime I/O vs. CPU split** | Production guidance runs CPU plans on a dedicated `CpuRuntime` (owned by a dedicated `std::thread`, built with `.enable_time()` and **no I/O driver** so accidental I/O panics fast with `A Tokio 1.x context was found, but IO is disabled.`), bridges results over `tokio::sync::mpsc::channel`, and pins remote HTTP/object-store I/O onto the I/O runtime via `SpawnedReqwestConnector::new(io_handle)`. | [`datafusion/core/src/lib.rs` L536–625](https://github.com/apache/datafusion/blob/7e7ae72a820e2bf87da1205b96639fba334ed2f7/datafusion/core/src/lib.rs#L536-L625) · [`thread_pools.rs`](https://github.com/apache/datafusion/blob/7e7ae72a820e2bf87da1205b96639fba334ed2f7/datafusion-examples/examples/query_planning/thread_pools.rs) |
| **`SpawnedTask` & `JoinSet` (cancel-on-drop)** | Raw `tokio::task::spawn` and `spawn_blocking` are banned workspace-wide in `clippy.toml`. `SpawnedTask<R>` wraps `JoinHandle<R>`, calls `self.inner.abort()` in `Drop`, hooks tracing, and re-unwinds panics via `join_unwind` (`spawn_blocking` tasks are only aborted if not yet started). `JoinSet<T>` wraps `tokio::task::JoinSet<T>` (aborts all tasks on drop). | [`clippy.toml`](https://github.com/apache/datafusion/blob/7e7ae72a820e2bf87da1205b96639fba334ed2f7/clippy.toml) · [`common.rs`](https://github.com/apache/datafusion/blob/7e7ae72a820e2bf87da1205b96639fba334ed2f7/datafusion/common-runtime/src/common.rs) · [`join_set.rs`](https://github.com/apache/datafusion/blob/7e7ae72a820e2bf87da1205b96639fba334ed2f7/datafusion/common-runtime/src/join_set.rs) |
| **Cancellation & cooperative yielding** | Dropping a `SendableRecordBatchStream` cancels execution via `SpawnedTask`/`JoinSet` drop-abort. Because `abort()` only takes effect at a yield point, DataFusion added `CooperativeStream` / `CooperativeExec` / `EnsureCooperative` to consume Tokio's coop budget (`poll_proceed`/`consume_budget`, fallback 128 batches) per `RecordBatch`. | [`execution_plan.rs` L523–554](https://github.com/apache/datafusion/blob/7e7ae72a820e2bf87da1205b96639fba334ed2f7/datafusion/physical-plan/src/execution_plan.rs#L523-L554) · [`coop.rs`](https://github.com/apache/datafusion/blob/7e7ae72a820e2bf87da1205b96639fba334ed2f7/datafusion/physical-plan/src/coop.rs) · [DataFusion Cancellation Blog (2025-06-30)](https://datafusion.apache.org/blog/2025/06/30/cancellation/) |

### Stated Reasons (Verbatim Primary Quotes)

| Topic | Source (**Read 2026-12-18**) | Verbatim Quote |
| --- | --- | --- |
| Why Tokio for compute & two runtimes | [`datafusion/core/src/lib.rs` L509–559](https://github.com/apache/datafusion/blob/7e7ae72a820e2bf87da1205b96639fba334ed2f7/datafusion/core/src/lib.rs#L509-L559) | *"DataFusion automatically runs each plan with multiple CPU cores using a [Tokio] [`Runtime`] as a thread pool. While tokio is most commonly used for asynchronous network I/O, the combination of an efficient, work-stealing scheduler, and first class compiler support for automatic continuation generation (`async`) also makes it a compelling choice for CPU intensive applications"* · *"If your system does not fully utilize either the CPU or network bandwidth during execution, or you see significantly higher tail (e.g. p99) latencies responding to network requests, **it is likely you need to use a different [`Runtime`] for DataFusion plans**."* |
| Why not `spawn_blocking` for compute | [`datafusion/core/src/lib.rs` L627–633](https://github.com/apache/datafusion/blob/7e7ae72a820e2bf87da1205b96639fba334ed2f7/datafusion/core/src/lib.rs#L627-L633) | *"Note that DataFusion does not use [`tokio::task::spawn_blocking`] for CPU-bounded work, because `spawn_blocking` is designed for blocking **IO**, not designed CPU bound tasks. Among other challenges, spawned blocking tasks can't yield waiting for input (can't call `await`) so they can't be used to limit the number of concurrent CPU bound tasks or keep the processing pipeline to the same core."* |
| Why InfluxDB IOx / DataFusion picked Tokio over Rayon | Andrew Lamb, [InfluxData Blog (orig. 2022-01-14; repub. 2023-10-20)](https://www.influxdata.com/blog/using-rustlangs-async-tokio-runtime-for-cpu-bound-tasks/) | *"The key point is actually that the same Runtime instance (the same thread pool) should not be used for both I/O and CPU"* · *"Rayon is a great choice for many applications, but it has no support for async , so if your code has to do any I/O at all, you will have to straddle the painful sync/async boundary. I also found it challenging to map a pull-based execution model where a task has to wait for all inputs to be ready before it can run to Rayon."* · *"what is really important to avoid getting nuked by Kubernetes and friends while fully saturating the CPU is to use a separate thread pool - one for 'latency is important' tasks, like responding to /health , and one for CPU-heavy tasks."* |
| Banning raw `tokio::spawn` | [`clippy.toml` L1–4](https://github.com/apache/datafusion/blob/7e7ae72a820e2bf87da1205b96639fba334ed2f7/clippy.toml#L1-L4) & [`common.rs` L15–20](https://github.com/apache/datafusion/blob/7e7ae72a820e2bf87da1205b96639fba334ed2f7/datafusion/common-runtime/src/common.rs#L15-L20) | `clippy.toml`: *"To provide cancel-safety, use `SpawnedTask::spawn` instead (https://github.com/apache/datafusion/issues/6513)"*. `common.rs`: *"Provides guarantees of aborting on `Drop` to keep it cancel-safe. Note that if the task was spawned with `spawn_blocking`, it will only be aborted if it hasn't started yet."* |
| Cooperative cancellation failure | Pepijn Van Eeckhoudt, [DataFusion Blog (2025-06-30)](https://datafusion.apache.org/blog/2025/06/30/cancellation/) | *"When you try to abort a task by calling JoinHandle::abort() , the Tokio runtime can't immediately force it to stop. You're just telling Tokio: 'When this task next yields control, don't call Future::poll anymore.' If the task never yields, it can't be aborted."* |

### Reported Costs and Maintainer Dissent

| Cost / Dissent | Author & Source (**Read 2026-12-18**) | Verbatim Quote / Evidence |
| --- | --- | --- |
| **I/O starvation before CPU saturation** | `tustvold`, [`apache/datafusion#13692`](https://github.com/apache/datafusion/issues/13692) & [comment](https://github.com/apache/datafusion/issues/13692#issuecomment-2535820176) | *"DataFusion currently performs CPU-bound work on the tokio runtime and this can lead to issues where IO tasks are starved and unable to adequately service the IO. Crucially this occurs long before the actual resources of the threadpool are exhausted"* |
| **Two-runtime setup is error-prone** | `tustvold` ([comment](https://github.com/apache/datafusion/issues/13692#issuecomment-2528463952)), `alamb` ([comment](https://github.com/apache/datafusion/issues/13692#issuecomment-4388022999), May 2026) | `tustvold`: *"We at Influx were aware of the need to run separate threadpools, and yet we still lost months to this class of issue."* `alamb`: *"It is easy to get wrong (it is easy to run IO/CPU on the same Runtime; In fact we did this at Influx even when we knew (much) better)"* |
| **Abstraction mismatch dissent** | `tustvold` ([`#13692`](https://github.com/apache/datafusion/issues/13692#issuecomment-2527850275), [`#12393`](https://github.com/apache/datafusion/issues/12393)), `crepererum` ([`#13692`](https://github.com/apache/datafusion/issues/13692#issuecomment-2527658992)) | `tustvold`: *"async is an abstraction designed for IO concurrency, not CPU parallelism. ... having CPU-bound futures fundamentally breaks their abstraction"* · *"the use of async within DataFusion acts as a massive footgun that encourages users to intermix IO and CPU work"*. `crepererum`: *"I question if shoehorning tokio into the CPU-bound workload is really worth it."* |
| **Core-allocation dilemma (overcommit vs stranded cores)** | `alamb`, [`tokio-rs/tokio#8085`](https://github.com/tokio-rs/tokio/issues/8085) (Apr 2026); `Darksonn` [reply](https://github.com/tokio-rs/tokio/issues/8085#issuecomment-4415299001) | Overcommitting (8 CPU + 8 I/O on 8 cores): *"we pay the thread context-switch overhead and are at the mercy of the OS to prioritize the network threads higher."* Static split (6 + 2): *"will not fully use the CPU cores"*. `Darksonn`: *"If any Tokio task could suddenly start blocking, then we have no way of ensuring we do not run out of workers available for I/O work."* |
| **Drop & cancellation bugs** | [`thread_pools.rs` L248–256](https://github.com/apache/datafusion/blob/7e7ae72a820e2bf87da1205b96639fba334ed2f7/datafusion-examples/examples/query_planning/thread_pools.rs#L248-L256), [`#6513`](https://github.com/apache/datafusion/issues/6513), [`#22016`](https://github.com/apache/datafusion/issues/22016) (May 2026) | `thread_pools.rs`: *"Tokio forbids dropping `Runtime`s in async contexts, so creating a separate `Runtime` correctly is somewhat tricky."* `#22016`: retaining an `Arc` to `SpawnedTask` delayed drop-cancellation ~80 ms per operator layer. |
| **Testing / runtime lock-in** | `brancz` & `tustvold`, [`#12784`](https://github.com/apache/datafusion/issues/12784) | `brancz`: *"it's not well simulatable in the context of deterministic simulation testing (madsim exists, but is a bit of a hack)."* Prior decoupling attempt (`#2504`) abandoned in `#6169` due to *"sheer complexity and unclear return"*. |

### Which Constraints Hold for Our System?

| Dimension | DataFusion | Our System | Holds? |
| --- | --- | --- | --- |
| Parallelism | Saturates all CPU cores across dynamic SQL DAGs | 1 DuckDB writer + 1 HTTP PUT pusher + optional 5 s sweeper + 1 Python log waiter | **No** |
| I/O fanout | High-concurrency object-store reads & RPC streams | Single in-flight plain HTTP/1.1 PUT per process | **No** |
| Sync/async boundary | Operators already async Rust streams; no embedded blocking C++ DB in hot path | Embedded DuckDB C++ writes are strictly blocking | **No** (inverted) |
| Isolation of blocking vs I/O | Needs two Tokio runtimes to stop CPU from starving I/O | Dedicated OS threads already give preemptive OS isolation | **Principle holds, mechanism doesn't require Tokio** |
| Drop-based cancellation | Cooperative only; cannot abort in-flight `spawn_blocking` | Strict 2 s shutdown over blocking DuckDB write & 30 s HTTP PUT | **Cautionary match** (shows why drop-abort alone is insufficient for blocking work) |

**My read:** DataFusion's use of Tokio for compute is driven by constraints our client does not have (all-core vectorized DAGs + high-fanout async object-store I/O). Its own maintainers' postmortems—I/O starvation before CPU saturation, two-runtime footguns, `Runtime`-drop panics, and cooperative-cancellation limits—are stronger evidence about what *breaks* when blocking/compute work shares Tokio than a reason for a single-writer, single-pusher client to adopt Tokio.

---

## 3. Tokio Inside a Python Extension Module

*All factual claims below are **Read** on **2026-12-18** from pinned repository commits, manifests, and GitHub issues/PRs.*

### `pyo3-async-runtimes` (`0.30.0`, released 2026-10-15)

- **Repo & pinned commit:** [`PyO3/pyo3-async-runtimes@137f180df1`](https://github.com/PyO3/pyo3-async-runtimes/tree/137f180df167987b27537c4ded024c1c68b65175) | **MSRV:** `1.85` | **Licence:** `Apache-2.0` | **`unsafe`:** **0** blocks (`#![forbid(unsafe_code)]` in proc-macro crate) | **PyO3:** supports `pyo3 = "0.30"` directly (tracked within 1 day of PyO3 0.30.1).
- **Architecture:** Global `OnceLock<Pyo3Runtime>` defaulting to `Builder::new_multi_thread().enable_all()` ([`src/tokio.rs:52-67`](https://github.com/PyO3/pyo3-async-runtimes/blob/137f180df167987b27537c4ded024c1c68b65175/src/tokio.rs#L52-L67)). Bridges Rust futures to Python `asyncio` by re-attaching to Python on Tokio `spawn_blocking` threads to call `call_soon_threadsafe`. Has **no `fork` guard, no `shutdown` API, and no `atexit` hook** (open [`#40`](https://github.com/PyO3/pyo3-async-runtimes/issues/40), [`#93`](https://github.com/PyO3/pyo3-async-runtimes/issues/93)).

### Cross-Project Comparison (12 PyO3 + Tokio Extensions)

*(Note: `pydantic/logfire`, `sentry-python`, and `posthog-python` have no Rust/PyO3/Tokio runtime; four production Rust/PyO3+Tokio telemetry/observability/SDK extensions were inspected instead: `dd-trace-py`, `statsig-python-core`, `temporalio`, and `rerun-sdk`.)*

| Project (Pinned Commit, PyO3) | Where Runtime Lives | Thread Count / Flavor | GIL Release Around `block_on` | `fork()` Handling | Interpreter Exit / Shutdown | `abi3` |
| --- | --- | --- | --- | --- | --- | --- |
| **`pyo3-async-runtimes`** (`137f180d`, `0.30`) | Global `OnceLock` ([`src/tokio.rs:52`](https://github.com/PyO3/pyo3-async-runtimes/blob/137f180df167987b27537c4ded024c1c68b65175/src/tokio.rs#L52-L67)) | `multi_thread` (CPU count; `init(Builder)` opt.) | Bridges to `asyncio` (`future_into_py`) | None | None (leaked `OnceLock`; `#40`, `#93`) | Inherits consumer |
| **`datafusion-python`** (`71f9fad7`, `0.29`) | Global `OnceLock<Runtime>` ([`crates/util/src/lib.rs:47`](https://github.com/apache/datafusion-python/blob/71f9fad7232826b3e2d54f3189fc4e467f8472ea/crates/util/src/lib.rs#L47-L55)) | `Runtime::new()` (`multi_thread`, CPU count) | `py.detach` + 1 s `select!` polling `py.check_signals()` | None | None (leaked `OnceLock`) | Yes (`abi3-py310`) |
| **`deltalake`** (`b95c0757`, `0.30`) | Global `OnceLock<Runtime>` + `PID: OnceLock<u32>` ([`python/src/utils.rs:14`](https://github.com/delta-io/delta-rs/blob/b95c07578cd8cb0f1fe071c4e9df9d41774c8c88/python/src/utils.rs#L14-L28)) | `Runtime::new()` (`multi_thread`, CPU count) | `py.detach(\|\| rt().block_on(...))` | **PID check panics loudly** (`PanicException`, citing `tokio#4301`) | Tokio leaked (`OnceLock`); `atexit` only for OTLP | Yes (`abi3-py311`) |
| **`obstore`** (`354c57be`, `0.30`) | `pyo3_async_runtimes::tokio::get_runtime()` ([`src/get.rs:15`](https://github.com/developmentseed/obstore/blob/354c57bef37833e18b670a86d4f922202049c208/obstore/src/get.rs#L15)) | `multi_thread` (CPU count; `#424` open) | `py.detach(\|\| runtime.block_on(...))`; `gil_used = false` | None | None (leaked `OnceLock`) | Yes (`abi3-py311`) |
| **`opendal`** (`9f7a9750`, `0.30.1`) | `pyo3-async-runtimes` behind `RUNTIME_PID: AtomicU32` ([`src/runtime.rs:31`](https://github.com/apache/opendal/blob/9f7a97507646e95c69410d376f58f72bed8f9495/bindings/python/src/runtime.rs#L31-L81)) | `multi_thread` (CPU count) | `py.detach(move \|\| runtime.block_on(...))` | **CAS `RUNTIME_PID` before touching `OnceLock`; raises `PyRuntimeError`** | None (leaked `OnceLock`) | Yes (`abi3-py311`) |
| **`lancedb`** (`71edff20`, `0.29`) | Custom `ArcSwapOption<Tagged>` (`Runtime` + `generation`) ([`src/runtime.rs:117`](https://github.com/lancedb/lancedb/blob/71edff2085f8215e620278af21563cfe19e44585/python/src/runtime.rs#L117-L144)) | `multi_thread` (CPU count) | `py.detach` + 25 ms `py.check_signals()` poll (`block_in_place` if on worker) | Async-signal-safe `pthread_atfork` child increments `GENERATION`; `mem::forget`s stale `Arc` & rebuilds | **`atexit` `shutdown_runtime` (5 s timeout)** with GIL detached; guards `Handle::try_current()` | Yes (`abi3-py311`) |
| **`granian`** (`d4c51438`, `0.30`) | Per-worker local `RuntimeWrapper` ([`src/runtime.rs:40`](https://github.com/emmett-framework/granian/blob/d4c51438bce633f4bf32b2911e24ee5284414d40/src/runtime.rs#L40-L46)) | Configurable `current_thread` or `multi_thread(N)` | `py.detach(...)` around server loop | Forks workers in Python **before** creating any runtime | `WorkerSignal` drains Hyper + drops local runtime | No |
| **`Robyn`** (`1170748e`, `0.27.2`) | Per-worker `actix_web::rt::System` on OS thread + `pyo3-async-runtimes` | `actix-web` workers + `current_thread` | Older `Python::with_gil` (`0.27.2`) | Spawns `multiprocess.Process` before server start | Python `SIGINT`/`SIGTERM` + Actix shutdown | No |
| **`dd-trace-py`** *(APM/telemetry)* (`80c384a1`, `0.30`) | Process-wide `SharedRuntime` (`RwLock<Arc<ForkSafeRuntime>>` + `pid`) ([`shared_runtime/mod.rs:20`](https://github.com/DataDog/dd-trace-py/blob/80c384a1119ec56fcf2c8ab1ac4973c79a959ae1/src/native/shared_runtime/mod.rs#L20)) | `multi_thread` **`worker_threads(1)`** default | `detach_for_shutdown` checks `is_finalizing() \|\| !is_main_thread()` | `pthread_atfork` + `_posixsubprocess.fork_exec` bypass (fixed macOS resolver deadlock `#20629`) | **`atexit` + exit-signal hook** (3 s default timeout) via helper thread | Auto (`py_limited_api="auto"`) |
| **`statsig-python-core`** *(telemetry/flags)* (`229bac5c`, `0.29`) | Global `OnceLock<ArcSwap<StatsigGlobal>>` + `pid` + `EPOCH` ([`statsig_global.rs:10`](https://github.com/statsig-io/statsig-server-core/blob/229bac5cc1e3c941258dc9ce045e776b819f75be/statsig-rust/src/statsig_global.rs#L10-L42)) | `multi_thread` `worker_threads(5)` | `py.detach(...)` | `os.register_at_fork(before=...)` + `pid` swap (`mem::forget`s stale) — *broke parent in open `#52`* | `atexit` sets `PYTHON_RUNNING = false`; guards `Handle::try_current()` | Yes (`abi3-py310`) |
| **`temporalio`** *(SDK + OTel)* (`b774cfa4`, `0.29`) | **Per-object `Arc<CoreRuntimeHandle>`** (`pid`) + `Weak` registry ([`bridge/src/runtime.rs:46`](https://github.com/temporalio/sdk-python/blob/b774cfa4bc2c9fbd26555419486697d5b22dfb16/temporalio/bridge/src/runtime.rs#L46-L112)) | `multi_thread` (CPU count) | `py.detach` in `shutdown_runtimes` & `Drop` | **PID check raises `AssertionError`**; `Drop` calls `mem::forget` if PID differs | **`atexit` `shutdown_runtimes`** drops same-PID runtimes with GIL released; `Drop` leaks if bypassed | Yes (`abi3-py311`) |
| **`rerun-sdk`** *(telemetry)* (`803e54b1`) | Global `OnceLock<Runtime>` + lint forbidding ad-hoc runtimes ([`rerun_py/src/utils.rs:9`](https://github.com/rerun-io/rerun/blob/803e54b161cdabd36c6cdeb4b1b2067b34758834/rerun_py/src/utils.rs#L9-L20)) | `Runtime::new()` (`multi_thread`, CPU count) | `py.detach(\|\| runtime.block_on(f))` | None | None (leaked `OnceLock`) | Yes (`abi3-py310`) |

### Tokio's Own Documentation on `fork()` (**Read**, pinned [`tokio-1.54.2/src/runtime/mod.rs:241-253`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/mod.rs#L241-L253))

> *"User code that calls `fork(2)` without immediately calling `exec` must not reuse Tokio in the child process. Tokio supports this kind of fork only in two cases: The fork happens before the parent process has used Tokio in any way. The child process does not use Tokio after the fork. Creating or using a Tokio runtime in a child process after the parent has used Tokio is not supported, even if the runtime in the child is newly created. Some Tokio modules, including process and signal handling, use process-global state that cannot currently be reset after `fork`."*

### Real Production Incidents Across Issue Trackers (**Read 2026-12-18**)

| Failure Class | Issue / PR | Key Evidence (Verbatim) |
| --- | --- | --- |
| **Fork deadlock / hang** | [`tokio#4301`](https://github.com/tokio-rs/tokio/issues/4301), [`delta-rs#2744`](https://github.com/delta-io/delta-rs/issues/2744), [`opendal#5330`](https://github.com/apache/opendal/issues/5330) → [`#8660`](https://github.com/apache/opendal/pull/8660) (Nov 2026) | `opendal#8660`: *"On Linux with CPython 3.12, `Operator("fs").stat()` hung in a forked child after the parent had used OpenDAL... Fixed by CASing `RUNTIME_PID` before touching Tokio's `OnceLock` and raising `RuntimeError`."* |
| **Pre-fork hooks backfiring on `subprocess` / `uvloop`** | [`dd-trace-py#20629`](https://github.com/DataDog/dd-trace-py/pull/20629) (Sep 2026), [`statsig-server-core#52`](https://github.com/statsig-io/statsig-server-core/issues/52) (Jun 2026, open) | `dd-trace-py#20629`: *"On macOS, libSystem already holds the resolver lock when the native `pthread_atfork` prepare handler runs... A telemetry worker blocked in `getaddrinfo` ... deadlocks."* `statsig#52`: *"Python: `before`-fork hook kills the parent's background config sync — under uvloop, ANY subprocess spawn permanently freezes flags, silently."* |
| **`Py_Finalize` / `atexit` `SIGABRT` & hangs** | [`pyo3-async-runtimes#40`](https://github.com/PyO3/pyo3-async-runtimes/issues/40), [`#93`](https://github.com/PyO3/pyo3-async-runtimes/issues/93) (Oct 2026, open), [`impit#606`](https://github.com/apify/impit/issues/606), [`temporalio#2046`](https://github.com/temporalio/sdk-python/issues/2046), [`lancedb#4175`](https://github.com/lancedb/lancedb/pull/4175) (Sep 2026), [`pyo3#6564`](https://github.com/PyO3/pyo3/issues/6564) | `impit#606`: *"a non-main thread that reacquires the GIL during finalization is terminated with `pthread_exit()`. glibc implements `pthread_exit` as a forced unwind. It can't unwind through the Rust frames below it, so the process aborts."* `temporalio#2046`: *"Process hangs forever at interpreter exit: Runtime drop waits for a Tokio thread that CPython parks in `take_gil`."* `lancedb#4175`: short-lived Python processes crashed with `SIGABRT` on exit because the leaked `OnceLock` Tokio runtime was never shut down. |
| **"Cannot drop a runtime" panic** | [`ai-dynamo/dynamo#4696`](https://github.com/ai-dynamo/dynamo/issues/4696), [`sglang#7901`](https://github.com/sgl-project/sglang/issues/7901) | *"`pyo3_runtime.PanicException: Cannot drop a runtime in a context where blocking is not allowed.`"* Fixed in `lancedb` and `statsig` by never giving tasks `Arc<Runtime>` and guarding `Handle::try_current().is_ok()`. |
| **Signal handling (`SIGINT`) & GIL deadlocks** | [`datafusion-python#1136`](https://github.com/apache/datafusion-python/issues/1136) → [`#1141`](https://github.com/apache/datafusion-python/pull/1141), [`pyo3#3682`](https://github.com/PyO3/pyo3/issues/3682), [`obstore#450`](https://github.com/developmentseed/obstore/issues/450) | Blocking on Tokio with GIL released ignores `Ctrl+C` unless the main Python thread polls `py.check_signals()` periodically (`PyErr_CheckSignals()` is a no-op off the main thread); forgetting `py.detach` before `block_on` deadlocks the GIL. |

**My read:** Embedding Tokio in an `abi3-py311` wheel is well-trodden (`deltalake`, `obstore`, `opendal`, `lancedb`, `temporalio` all do it) and our invariant that **Rust threads never attach to Python** eliminates the worst failure class (`pyo3-async-runtimes`, `Py_FinalizeEx` / `pthread_exit` `SIGABRT`, and GIL-vs-Drop deadlocks). However, Tokio still adds nontrivial lifecycle plumbing in a PyO3 wheel: you must avoid `pyo3-async-runtimes`'s leaked global `OnceLock`, explicitly cap worker threads (avoiding `9 × N_cores` threads across parent + 8 subprocesses), guard `fork()` with a zero-`unsafe` CAS `AtomicU32` PID check + `mem::forget` on mismatched-PID `Drop` (avoiding `pthread_atfork` prepare hooks that broke `dd-trace-py` and `statsig`), and wire bounded `shutdown_timeout` through explicit `close()` + `atexit`. Plain `std::thread`s still need the PID check + `Drop` guard on fork, but carry no runtime-drop panic or hidden blocking-pool teardown traps.

---

## 4. Tokio and a Blocking C++ Library

*Metadata checked **2026-12-18** against crates.io API and pinned commits/tags; dependency counts **Measured** via `cargo tree` on `rustc 1.100.0`.*

### Wrapper Comparison (`async-duckdb`, `tokio-rusqlite`, `deadpool-sqlite`)

| Dimension | `async-duckdb` | `tokio-rusqlite` | `deadpool-sqlite` |
| --- | --- | --- | --- |
| **Latest version & date** | `0.3.1` (2026-01-13) [**Read**] | `0.11.0` (2026-12-17) [**Read**] | `0.15.0` (2026-12-02) [**Read**] |
| **Pinned source** | [`981fd4b44d96`](https://github.com/jessekrubin/async-duckdb/tree/981fd4b44d964d6435ee695613a7a0696e6d0737) [**Read**] | [`v0.11.0`](https://github.com/programatik29/tokio-rusqlite/tree/v0.11.0) [**Read**] | [`3b11eed23463`](https://github.com/deadpool-rs/deadpool/tree/3b11eed2346338b0594b817ff06db4d991f2ffcf/crates/deadpool-sqlite) [**Read**] |
| **MSRV / Edition** | Unset; edition 2024 (>= 1.85) [**Read**] | Unset; edition 2021 [**Read**] | `1.89`, edition 2024 [**Read**] |
| **Licence** | `MIT` [**Read**] | `MIT` [**Read**] | `MIT OR Apache-2.0` [**Read**] |
| **`unsafe` in crate** | 0 hits (no `forbid`) [**Read**] | `#![forbid(unsafe_code)]` (`src/lib.rs:78`) [**Read**] | `#![forbid(unsafe_code)]` across `deadpool-*` [**Read**] |
| **Transitive deps** (normal / all, **Measured**) | `71` / `90` (+9 over `duckdb 1.20001.0` no-default) | `14` / `16` (+5 over `rusqlite 0.44.0`) | `15` / `17` (+6 over `rusqlite`) |
| **Upkeep** | 10.8k total downloads; *"SED/AWK-ed VERSION OF `async-sqlite`"* (leftover `"sqlite"` error string in `error.rs:25`); 11 months idle [**Read**] | 3.16M downloads; active, tracks `rusqlite` immediately (2026-12-17) [**Read**] | 915k downloads; active; open drop-sync issues [`#330`](https://github.com/deadpool-rs/deadpool/issues/330), [`#468`](https://github.com/deadpool-rs/deadpool/issues/468) [**Read**] |
| **Architecture** | **Dedicated `std::thread::spawn`** per `Client` + `crossbeam-channel` + `futures_channel::oneshot` ([`client.rs:124-156`](https://github.com/jessekrubin/async-duckdb/blob/abaddb0253cd2df1dc1f984bf65bba67ca3cc20c/src/client.rs)). Pool warns **read-only only**. [**Read**] | **Dedicated `std::thread::spawn`** per `Connection` + `crossbeam-channel` + `tokio::sync::oneshot` ([`lib.rs:344-396`](https://github.com/programatik29/tokio-rusqlite/blob/v0.11.0/src/lib.rs)). [**Read**] | **Pool of `SyncWrapper<Connection>`** (`Arc<Mutex<Option<T>>>`) run on **`spawn_blocking`** via `interact()`; `Drop` fires detached `spawn_blocking_background` ([`deadpool-sync/src/lib.rs:126-174`](https://github.com/deadpool-rs/deadpool/blob/3b11eed2346338b0594b817ff06db4d991f2ffcf/crates/deadpool-sync/src/lib.rs)). [**Read**] |

### Stated Design Rationale & `duckdb-rs` Findings (**Read 2026-12-18**)

- **Why dedicated OS thread over `spawn_blocking`:** `tokio-rusqlite` maintainer in [`#9`](https://github.com/programatik29/tokio-rusqlite/issues/9): *"This library uses `thread::spawn` intentionally. The reason for not using `tokio::task::spawn_blocking` is background thread being possibly long running... For long running tasks, `thread::spawn` is the way to go."* Matches Alice Ryhl ([`ryhl.io/blog/async-what-is-blocking/`](https://ryhl.io/blog/async-what-is-blocking/)): *"If a blocking operation keeps running forever, you should run it on a dedicated thread. For example consider a thread that manages a database connection using a channel..."*
- **Detached drop hazard in `spawn_blocking` pools:** In `deadpool-sqlite` (`#330`, `#468`), `SyncWrapper::drop` fires a detached background task to close the connection, giving callers no way to await file closure before deleting or moving the DB file.
- **`duckdb-rs` (`v1.20001.0`):** Pure synchronous C API wrapper ([`duckdb/duckdb-rs#485`](https://github.com/duckdb/duckdb-rs/issues/485): *"duckdb-rs just binds the C API, and the capability isn't there yet"*). `duckdb::Connection` is `Send` (`unsafe impl Send`) but **`!Sync`** (`RefCell<InnerConnection>`); DuckDB also runs its own internal C++ worker thread pool sized by `threads` ([DuckDB 2.0 Rust docs](https://duckdb.org/docs/2.0/clients/rust/connecting)). Cross-thread cancellation exists only via `Connection::interrupt_handle()` (`duckdb_interrupt`), not future-drop ([`inner_connection.rs:291-354`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/inner_connection.rs)). No maintained `tokio-duckdb` / `deadpool-duckdb` crate exists on crates.io (`duckdb` only ships built-in `r2d2` via `conn.try_clone()`).

### How Much of Thread (a) Would Tokio Change?

**Almost nothing.** Because thread (a) owns a single `!Sync` `duckdb::Connection` making sequential blocking C++ calls, even an idiomatic Tokio design keeps thread (a) as a dedicated `std::thread::spawn` reading batches from a channel (changing only the channel type at the boundary if producers are async). Tokio cannot make DuckDB calls non-blocking or cancel an in-flight DuckDB write/flush/close by dropping a future; moving batches onto `spawn_blocking` would add `Arc<Mutex<Option<Connection>>>`, pool-thread hopping, and detached-drop hazards for zero gain.

**My read:** Tokio offers no benefit to writer thread (a), and `async-duckdb` is not worth adopting. Whether or not Tokio is used elsewhere, thread (a) stays a plain `std::thread::spawn` owning `duckdb::Connection` directly.

---

## 5. The HTTP Client Under Tokio, Against the Blocking Candidates

*All dependency trees, licence audits, and live TCP mock-server probes (25 MiB = `26,214,400` B PUT) were **Measured** on **2026-12-18** (`rustc 1.100.0`, `cargo 1.100.0`, Linux `x86_64-unknown-linux-gnu`; trees checked for both `x86_64-unknown-linux-gnu` and `aarch64-apple-darwin`).*

### Dependency Counts (TLS Off) & Net New Over `duckdb 1.20001.0` (**Measured**)

Baseline `duckdb = { version = "=1.20001.0", features = ["bundled", "appender-arrow"] }`: `64` unique names / `66` name+version (`-e normal`) and `114 / 117` (all edges) on Linux; `65 / 67` (`-e normal`) and `115 / 118` (all edges) on macOS.

| Candidate (Pinned Versions, TLS Off) | Standalone `-e normal` (Linux = macOS) | Net New vs `duckdb` `-e normal` (Linux = macOS) | Net New vs `duckdb` All Edges (Linux = macOS) | Key Notes |
| --- | ---: | ---: | ---: | --- |
| `hyper 1.13.1` (`client,http1`) + `http-body-util 0.1.5` + `tokio 1.54.2` min | `17 / 17` | **`+15 / +15`** | `+12 / +12` | Needs ~30-line `TokioIo` wrapper; 0 logging crates. |
| Above + `hyper-util 0.1.22` (`tokio` only) | `18 / 18` | **`+16 / +16`** | `+13 / +13` | Adds `TokioIo` + `TokioTimer`; 0 logging crates. |
| Above + `hyper-util 0.1.22` (`client-legacy,http1,tokio`) | `25 / 25` | **`+23 / +23`** | `+20 / +20` | Adds pool + `GaiResolver` + `tower-service` + **`tracing`/`tracing-core`**. |
| `reqwest 0.13.5` (`default-features = false`) | `66 / 66` | **`+58 / +59`** | `+53 / +53` | Pulls `hyper-util[client-legacy,client-proxy]`, `tower*`, `url`/`idna`/`icu_*` (`syn 3`), **`log`**, **`tracing`/`tracing-core`**. |
| `reqwest 0.13.5` (`default-features = false, features = ["stream"]`) | `68 / 68` | **`+60 / +61`** | `+55 / +55` | Adds `tokio-util`, `futures-sink` (needed for `Body::wrap_stream` / `From<tokio::fs::File>`). |
| `ureq 3.6.0` (`default-features = false`) | `10 / 10` | **`+8 / +8`** | **`+0 / +0`** | Adds `http`, `httparse`, `itoa`, **`log`**, `percent-encoding`, `ureq`, `ureq-proto`, `utf8-zero`. (`+0` all-edges because `libduckdb-sys` default build-dep already pulls `ureq 3.6.0`.) |
| Hand-written HTTP/1.1 on `std::net` | `0 / 0` | **`+0 / +0`** | `+0 / +0` | Zero external crates. |

### Crate Metadata, Licences, `unsafe`, and Upkeep (**Measured** & **Read**)

| Crate | Latest & Date | MSRV | Licence & Transitive Audit | Direct `unsafe` | Upkeep |
| --- | --- | --- | --- | --- | --- |
| `hyper` | `1.13.1` (2026-12-07) | `1.63` | `MIT` (**0** disallowed transitive licences) | 67 lines / 16 files | Active (5 releases Jul–Dec 2026; 359.5M recent DL) |
| `hyper-util` | `0.1.22` (2026-12-09) | `1.85` | `MIT` (**0** violations) | 16 lines / 5 files (`ReadBuf`, `if_nametoindex`) | Active (`0.1.x`; 283.8M recent DL) |
| `http-body-util` | `0.1.5` (2026-08-12) | `1.61` | `MIT` (**0** violations) | 1 block (`src/either.rs:28`) | Stable/active (281.7M recent DL) |
| `reqwest` | `0.13.5` (2026-09-08) | `1.85.0` | `MIT OR Apache-2.0` (trans. includes `Unicode-3.0` via `icu_*` — **0** violations) | 2 blocks (`src/connect.rs:2041-2048`) | Active (329.9M recent DL) |
| `ureq` | `3.6.0` (2026-12-05) | `1.85` | `MIT OR Apache-2.0` (**0** violations) | **`#![forbid(unsafe_code)]`** in both `ureq` & `ureq-proto` (0 blocks) | Very active (5 releases Oct–Dec 2026; 112.6M recent DL) |

### Single Total Timeout (Including DNS), Early 422 Response, and Immediate Abandonment

#### A. Single 30 s Deadline Including DNS

- **`tokio::net::lookup_host` / `hyper-util` `GaiResolver` / `reqwest` (**Read** & **Measured**):** IP literals resolve inline; hostnames run `std::net::ToSocketAddrs` inside `tokio::task::spawn_blocking` (`tokio-1.54.2/src/net/addr.rs:168-222`; `hyper-util-0.1.22/src/client/legacy/connect/dns.rs:121-166`). `tokio::time::timeout` (or `reqwest::ClientBuilder::timeout`, which reuses a single `Sleep` from DNS through response body read) returns `Elapsed` on time (**Measured:** `51.4 ms` on `50 ms` timeout), **but an already-running `getaddrinfo(3)` stays on a Tokio blocking-pool thread until the OS returns** (bounded by `max_blocking_threads`, default 512; `Runtime::drop` blocks on it unless `shutdown_timeout` is used).
- **`ureq 3.6.0` (**Read** & **Measured**):** `DefaultResolver::resolve` (`resolver.rs:108-158`) spawns an **unbounded `std::thread::spawn`** for every timed resolution (even IP literals!) and waits with `rx.recv_timeout`, leaving a detached OS thread on DNS timeout. **Measured `SO_SNDTIMEO` overshoot bug:** `tcp.rs:317` calls `write_all(output)` with one `SO_SNDTIMEO`; when partial bytes write before blocking, `write_all` loops without shrinking the timeout. Against a non-reading server, `timeout_global(1.5s)` returned `Err(Timeout(Global))` after **`4.523 s` (3× the configured limit)**.
- **Hand-written `std::net`:** Full control over per-`write()`/`read()` budget (avoiding `write_all` overshoot), but timing out `getaddrinfo` still requires a helper thread.

#### B. Early Final `422` + JSON Body During a 25 MiB PUT (**Measured**, `2026-12-18`)

| Scenario (25 MiB PUT, server returns `HTTP/1.1 422` + JSON + `Connection: close`) | `hyper 1.13.1` raw | `hyper-util` legacy | `reqwest 0.13.5` (stream & `Vec`) | `ureq 3.6.0` | Naive `std::net` |
| --- | --- | --- | --- | --- | --- |
| **No `Expect`: server sends 422 + `close()` immediately** | **FAIL** `ECONNRESET` (`4 KB` sent) | **FAIL** `ECONNRESET` | **FAIL** `ECONNRESET` | **FAIL** `ECONNRESET` | **FAIL** `ECONNRESET` |
| **No `Expect`: server sends 422 + keeps socket open (or `SHUT_WR` FIN) & stops reading** | **PASS** `422` + JSON in `1.9–4.7 ms` | **PASS** `422` + JSON | **PASS** `422` + JSON | **FAIL** blocks in `send_body`, overshoots timeout (`4.52 s`) | **FAIL** `WouldBlock` at `SO_SNDTIMEO` |
| **No `Expect`: server reads 512 KiB, then sends 422 + `close()`** | **FAIL** `ECONNRESET` | **FAIL** `ECONNRESET` | **FAIL** `ECONNRESET` | **FAIL** `ECONNRESET` | **FAIL** `ECONNRESET` |
| **WITH `Expect: 100-continue`: server rejects 422 + `close()` immediately** | **FAIL** `EPIPE` (**sent `3.15 MiB`!**) | **FAIL** `ECONNRESET` (**sent `4.92 MiB`!**) | **FAIL** `ECONNRESET` (**sent `4.0–4.2 MiB`!**) | **PASS** **`422` + JSON, `0 B` sent!** | Not built-in (~15 lines to add) |
| **WITH `Expect: 100-continue`: server sends `100 Continue`, reads 25 MiB, sends `200`** | **PASS** `200` | **PASS** `200` | **PASS** `200` | **PASS** `200` | Trivial to add |

- **Why (**Read**):** (1) Closing a TCP socket with unread request-body bytes emits a **TCP RST**, breaking *every* client that already sent body bytes. (2) When the server avoids RST (keeps open or sends FIN), `hyper`/`reqwest` read the 422 concurrently because `hyper`'s HTTP/1.1 `Dispatcher` is full-duplex (`dispatch.rs:191-195`), whereas `ureq 3` is strictly half-duplex (`run.rs:177-184`). (3) `hyper 1.13.1` (`role.rs:1233-1281`) has **no client-side `Expect: 100-continue` pause**—both `hyper` and `reqwest` blast 3–5 MiB onto the wire immediately—whereas `ureq 3.6.0` (`await100.rs:30-100`) pauses up to `timeout_await_100` (default `1 s`) and reads the 422 cleanly with 0 bytes sent.

#### C. Abandoning an In-Flight Push Immediately (**Measured**, Linux)

| Candidate | Abandon Mechanism | Measured Latency to TCP EOF / Unblock | Caveats |
| --- | --- | --- | --- |
| `hyper` raw (inline `select!`/`join!` driving `conn`) | Drop attempt future | Server sees TCP EOF in **`4.7 µs`** | Immediate FD close; stuck DNS `spawn_blocking` still cannot be interrupted. |
| `hyper` raw (spawned `conn`) / `reqwest` | Drop future (executor running) | Server sees TCP EOF in **`156–318 µs`** | Requires executor poll (`dispatch.rs:770-776`); stuck DNS stays in blocking pool. |
| `ureq 3.6.0` | `Agent::shutdown(self)` | Worker unblocks **`398 µs`**; server EOF **`292 µs`** | Shuts down entire `Agent` (`agent.rs:208-216`); does not interrupt DNS or `connect()`. |
| `std::net::TcpStream` | `try_clone()` + `shutdown(Shutdown::Both)` | Blocked `read()` **`223 µs`**; `write_all` **`154 µs`** | `read()` wakes with `Ok(0)` EOF (needs cancel flag); does not interrupt DNS or `connect()`. |

**My read:** Neither side wins cleanly on every HTTP detail. `hyper` raw (`+15/+16` crates, 0 logging crates) wins on clean single-deadline enforcement, `<5 µs` cancellation, and full-duplex early-422 (provided the receiver does not RST), but lacks `Expect: 100-continue`. `ureq 3` (`+8` crates, `#![forbid(unsafe_code)]`) is the only crate with working `Expect: 100-continue`, but brings mandatory `log`, half-duplex body writes, unbounded DNS threads, and a measured 3× `timeout_global` overshoot in `write_all`. A small hand-written HTTP/1.1 PUT over `std::net` (`+0` crates, `#![forbid(unsafe_code)]`) can do `Expect: 100-continue`, exact per-`write()` deadlines, and `shutdown(Both)` cancel, at the cost of owning ~200 lines of HTTP/1.1 framing/parsing. `reqwest` (`+58–61` crates) pays a large tax (ICU4X, `syn 3`, `log`, `tracing`) without solving `Expect: 100-continue`.

---

## 6. Logging Crates

**Measured** via `cargo tree -i log`, `cargo tree -i tracing`, `cargo tree -i tracing-core` (`2026-12-18`), verified in each pulling crate's `Cargo.toml` (**Read**).

| Configuration | `log` (`-e normal`) | `log` (all edges) | `tracing` / `tracing-core` (`-e normal` & all) | Pulling Crate(s) & Optionality (**Read**) |
| --- | --- | --- | --- | --- |
| `duckdb 1.20001.0` (`bundled,appender-arrow`, default on) | **Absent** | `log 0.4.35` *(build-only)* | **Absent** | Optional build-dep via `duckdb/default` -> `libduckdb-sys/download-lib` (`ureq[rustls]` + `webpki-roots` `CDLA-Permissive-2.0`); **absent from runtime binary** (`-e normal`). |
| `tokio 1.54.2` (`rt,net,time,sync`, ±`rt-multi-thread`) | **Absent** | **Absent** | **Absent** | `tracing` is `optional = true` + `tokio_unstable` (`tokio-1.54.2/Cargo.toml:1009`). |
| `hyper 1.13.1` (`client,http1`) + `http-body-util 0.1.5` (+ `hyper-util 0.1.22` `tokio` only) + `tokio` min | **Absent** | **Absent** | **Absent** | `hyper/tracing` is optional, off by default; `hyper-util/tokio` enables only `tokio/{rt,time}`. |
| Above + `hyper-util 0.1.22` (`client-legacy,http1,tokio`) | **Absent** | **Absent** | **`tracing 0.1.45` + `tracing-core 0.1.37`** | **Mandatory** for `hyper-util`'s `client` / `client-legacy` features (`Cargo.toml:49-65`). |
| `reqwest 0.13.5` (`default-features = false`, ±`stream`) | **`log 0.4.35`** | **`log 0.4.35`** | **`tracing 0.1.45` + `tracing-core 0.1.37`** | **Both mandatory** on non-wasm (`reqwest-0.13.5/Cargo.toml:348-360`). |
| `ureq 3.6.0` (`default-features = false`) | **`log 0.4.35`** | **`log 0.4.35`** | **Absent** | **Mandatory** in both `ureq` (`Cargo.toml:195`) and `ureq-proto` (`Cargo.toml:67`). |
| Hand-written `std::net` | **Absent** | **Absent** | **Absent** | Zero deps. |

*(No `slog`, `env_logger`, `fern`, or `defmt` appeared in any tree.)*

**My read:** A zero-logging-crate runtime lockfile is achievable with either `std::net` or `tokio` (minimal) + raw `hyper` + `http-body-util` (+ `hyper-util[tokio]`). The exact cutoff where logging crates become unavoidable is `hyper-util`'s `client` feature (`tracing`/`tracing-core`), `ureq 3` (`log`), and `reqwest` (all three). Worth checking separately: setting `default-features = false` on `duckdb` may also drop `libduckdb-sys`'s build-time `ureq`/`log`/`webpki-roots` (`CDLA-Permissive-2.0`).

---

## 7. Determinism and Tests

*Evidence gathered on **2026-12-18**. Claims tagged **Read** (verified from pinned source/docs/issues) or **Measured** (crates.io API, GitHub API, unpacked `.crate` tarballs).*

### Tokio Testing & Deterministic Simulation Ecosystem

| Crate | Latest version & date (**Measured**) | MSRV (**Measured**) | Licence (**Measured**) | `unsafe` in `src/` (**Measured**) | Upkeep & Repo Activity (**Measured**) |
| --- | --- | --- | --- | --- | --- |
| `tokio` (`test-util`) | `1.54.2` (2026-12-11) | `1.85` | `MIT` | 1,068 non-comment keyword hits across 136/380 files | Very active (`tokio-rs/tokio` pushed 2026-12-13, `c0187b1b03`, 492 open issues) |
| `tokio-test` | `0.4.6` (2026-09-25) | `1.71` | `MIT` | 7 hits in 1/5 files (`RawWaker` vtable) | Low-churn maintenance in `tokio-rs/tokio` (`f987088648`) |
| `turmoil` | `0.7.2` (2026-04-24) | Undeclared | `MIT` | 0 hits across 29 files (no `forbid(unsafe_code)`) | Active (`tokio-rs/turmoil` pushed 2026-12-07, `5388c6a008`, 4 open issues) |
| `loom` | `0.7.3` (2026-11-08) | `1.73` | `MIT` | 42 hits across 13/46 files | Steady (`tokio-rs/loom` pushed 2026-11-30, `d450c264e1`, 138 open issues) |
| `madsim` / `madsim-tokio` | `0.2.34` (2025-10-11) / `0.2.30` (2024-10-04) | Undeclared | `Apache-2.0` | 40 hits in 7/47 files (`#[no_mangle] unsafe extern "C"` libc interposition) | Lagging (`madsim-rs/madsim` last pushed 2026-02-16, `519950efb4`, 34 open issues; no 2026 crates.io release) |

| Tool | What it does (**Read**) | Verified limitations (**Read**) | Pinned primary sources (2026-12-18) |
| --- | --- | --- | --- |
| **`tokio::time::{pause, advance}` & `start_paused`** | Freezes `tokio::time::Instant`; auto-advances to next timer when runtime parks idle. | **`current_thread` only** (panics on `multi_thread`: `clock.rs:325-328`, `builder.rs:1196-1200`). `std::time::Instant` still ticks. **Wall-clock I/O footgun:** auto-advance polls I/O with 0-timeout and fast-forwards past real sockets (`runtime/time/mod.rs:263-275`). `spawn_blocking` inhibits auto-advance (`blocking/schedule.rs:25,47`). `advance(d)` fires all timers in `[t, t+d]` in unspecified order. | [`clock.rs`](https://github.com/tokio-rs/tokio/blob/6eb667dfcfb290b906e40949bb2eccf27a6212fc/tokio/src/time/clock.rs), [`builder.rs`](https://github.com/tokio-rs/tokio/blob/6eb667dfcfb290b906e40949bb2eccf27a6212fc/tokio/src/runtime/builder.rs), [`time/mod.rs`](https://github.com/tokio-rs/tokio/blob/6eb667dfcfb290b906e40949bb2eccf27a6212fc/tokio/src/runtime/time/mod.rs) |
| **`tokio-test`** | `block_on`, manual `Future` poll/wake harness (`task::spawn`), scripted `AsyncRead`/`AsyncWrite` mock (`io::Builder`), `assert_ready!`/`assert_pending!`. | No simulator of its own; `io::Builder` panics on unexpected writes; `io`/`stream_mock` disabled under `cfg(loom)`. | [`tokio-test/src/lib.rs`](https://github.com/tokio-rs/tokio/blob/f987088648d9ea95bf991fdd0b05445a40ca4999/tokio-test/src/lib.rs) |
| **`turmoil`** | Single-threaded multi-host simulator (one `current_thread` `start_paused(true)` runtime + `LocalSet` per host); in-memory DNS & `turmoil::net` TCP/UDP with `partition`/`hold`/`crash`. | Code must swap `tokio::net` for `turmoil::net` (*"not yet oppinionated on how to structure your application code to swap in simulated types"*). Seeding Tokio RNG needs `cfg(tokio_unstable)`. FS shim unstable (`#286`). | [`turmoil/src/lib.rs`](https://github.com/tokio-rs/turmoil/blob/4709a564ed8908b2dec57bbe993757ec0d25fa6f/src/lib.rs), [`rt.rs`](https://github.com/tokio-rs/turmoil/blob/4709a564ed8908b2dec57bbe993757ec0d25fa6f/src/rt.rs) |
| **`loom`** | C11 memory-model permutation checker (DPOR) for atomics & custom locks. | Requires `RUSTFLAGS="--cfg loom"` + `cfg`-swapped primitives. Exponential explosion (`MAX_THREADS = 5`). Treats `SeqCst` as `AcqRel`, omits load-buffering; cannot model syscalls or async I/O. | [`loom/README.md`](https://github.com/tokio-rs/loom/blob/9d549cd357a5485951fc1726319659f/README.md), [`rt/mod.rs`](https://github.com/tokio-rs/loom/blob/9d549cd357a5485951fc1726319659f/src/rt/mod.rs) |
| **`madsim`** | FoundationDB-style deterministic async simulator; interposes `getrandom`/`gettimeofday` via `#[no_mangle]` libc symbols. | Requires `RUSTFLAGS="--cfg madsim"`, `tokio = { package = "madsim-tokio" }`, and `[patch.crates-io]` forks. `madsim-tokio` last released 2024-10-04; API drift (`#262` sync vs async `time::advance`, `#257` Rust 2024 edition open). | [`madsim/README.md`](https://github.com/madsim-rs/madsim/blob/79b8a76288c5d84f1586c619982f8b11c300dae5/madsim/README.md), [`#262`](https://github.com/madsim-rs/madsim/issues/262) |

### Runtime-Independent ("Sans-IO") Cores

| Crate (latest, MSRV, `unsafe`, **Measured**) | What it does (**Read**) | Authors' verbatim stated reasons (**Read**, pinned) | Reported costs / dissent (**Read**) | Holds for our system? |
| --- | --- | --- | --- | --- |
| **`quinn-proto`** `0.11.19` (2026-09-30; MSRV `1.85`; `MIT OR Apache-2.0`; 5 `unsafe` hits in `VarInt`; active) | Pure QUIC state machine driven by external UDP packets and `Instant`/`TimeSource`. | *"quinn-proto contains a fully deterministic implementation of QUIC protocol logic. It contains no networking code and does not get any relevant timestamps from the operating system."* ([`lib.rs`](https://github.com/quinn-rs/quinn/blob/8192ed399a26a6e8f0aba43d10ec8badaa5b905e/quinn-proto/src/lib.rs)) · *"The quinn-proto test suite uses simulated IO for reproducibility and to avoid long sleeps in certain timing-sensitive tests."* ([`README.md`](https://github.com/quinn-rs/quinn/blob/60ea3b5307/README.md)) | Heavy async wrapper (`quinn/src/connection.rs` is 59 KB, **Measured**); wrapping state in a `Mutex` caused 3× outgoing datagram differences between `current_thread` and `multi_thread` Tokio ([#1433](https://github.com/quinn-rs/quinn/issues/1433)). | **Partially** — deterministic sleep-free testing holds; public multi-runtime reuse does not. |
| **`str0m`** `0.26.0` (2026-11-22; MSRV `1.89.0`; `MIT OR Apache-2.0`; `#![forbid(unsafe_code)]`; active) | Full WebRTC state machine (`handle_input(now, ...)` / `poll_output()`). | *"Sans I/O is a pattern where we turn both network input/output as well as time passing into external input to the API. This means str0m has no internal threads, just an enormous state machine..."* · *"In str0m there are no `Rc`, `Mutex`, `mpsc`, `Arc`(*), or other locks."* · *"All time is external input. That means it's possible to construct test cases driving an `Rtc` instance faster than realtime"* ([`README.md`](https://github.com/algesten/str0m/blob/6b996d994df0f333c943e77fba2cc35ee484cabe/README.md)) | Fragile caller drain invariant (*"Every mutation ... must be followed by a complete drain of `poll_output` until it returns `Output::Timeout`"*); missing drains caused 1.5 s TTFB stalls ([#382](https://github.com/algesten/str0m/issues/382)); Firezone notes timer-advance busy-loop bugs and verbose sequential workflows ([firezone.dev/blog/sans-io](https://www.firezone.dev/blog/sans-io)). | **Strongly** — matches our core's exact design; highlights glue-layer drain/timer risk. |
| **`rustls`** `0.23.49` (2026-12-11; MSRV `1.71`; `Apache-2.0 OR ISC OR MIT`; `#![forbid(unsafe_code)]`; active) | TLS 1.2/1.3 state machine (`ClientConnection`/`ServerConnection` + `Unbuffered*Connection`). | *"Rustls does not take care of network IO. It doesn't make or accept TCP connections, or do DNS, or read or write files."* · *"If you're already using Tokio for an async runtime you may prefer to use `tokio-rustls` instead of interacting with rustls directly."* ([`lib.rs`](https://github.com/rustls/rustls/blob/b2228364e2f5165f81be82d9d1e8f871a22cf190/rustls/src/lib.rs)) | Double-copy + allocation cost required a second `unbuffered` API ([#1362](https://github.com/rustls/rustls/issues/1362)); glue helper `complete_io()` had a DoS infinite loop ([GHSA-6g7w-8wpp-frhj](https://github.com/rustls/rustls/security/advisories/GHSA-6g7w-8wpp-frhj)); sync callbacks (`Signer`/`ServerCertVerifier`) block async callers ([#850](https://github.com/rustls/rustls/issues/850)). | **Partially** — in-memory testability holds; streaming crypto copy overhead does not. |

### Fit for Our ~100-Rule Deterministic Core

- **Pure core:** Tokio's test tools add **zero value** and would get in the way. Plain synchronous `#[test]` scripts feeding events and fake timestamps into `&mut Core` are faster, simpler, 100% deterministic, and free of runtime constraints.
- **Thin imperative shell:** If Tokio drives the outer shell, `#[tokio::test(start_paused = true)]` + fake/in-memory ports lets backoff timers, 30 s HTTP timeouts, and 2 s shutdown races run in milliseconds—testing the exact glue surface where `str0m` (`#382`) and `rustls` (`complete_io`) hit real bugs. However, `start_paused` cannot test `multi_thread` races and misfires against real loopback sockets.

**My read:** Our sans-IO core already gets the determinism win without paying public-library sans-IO costs (C FFI, multi-runtime generics, double-buffered crypto streams). Tokio's test utilities do not improve core testing; at most `start_paused` is a convenience if we already adopt Tokio for the thin shell, whereas a blocking shell with an injected fake clock/condvar or channel achieves comparable shell testability without Tokio's `current_thread`/loopback-socket caveats.

---

## 8. Bounded Shutdown and Things That Cannot Be Cancelled

*Tokio citations pinned to tag [`tokio-1.54.2`](https://github.com/tokio-rs/tokio/tree/tokio-1.54.2) (`6eb667dfcfb290b906e40949bb2eccf27a6212fc`), **Read 2026-12-18**.*

### Tokio `Runtime` Shutdown & `Drop` Mechanics

| Mechanism | Pinned Source (`tokio-1.54.2`) | Exact Behavior (**Read**) |
| --- | --- | --- |
| **`Runtime::shutdown_timeout(self, d)`** | [`runtime.rs:457-461`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/runtime.rs#L457-L461), [`pool.rs:314-340`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/blocking/pool.rs#L314-L340), [`shutdown.rs:35-69`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/blocking/shutdown.rs#L35-L69) | Closes scheduler and drops yielded async tasks immediately, then waits up to `d` for `BlockingPool` (which also hosts `multi_thread` workers: [`worker.rs:513-517`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/scheduler/multi_thread/worker.rs#L513-L517)). **On timeout, returns without joining—stuck OS threads are detached/leaked and keep running until they return or the process exits.** |
| **`Runtime::shutdown_background(self)`** | [`runtime.rs:494-496`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/runtime.rs#L494-L496), [`shutdown.rs:38-40`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/blocking/shutdown.rs#L38-L40) | Literally `shutdown_timeout(Duration::from_nanos(0))`. Short-circuits before `try_enter_blocking_region()`, so it returns immediately without panicking inside an async context; detaches/leaks all running blocking tasks. |
| **`Drop for Runtime`** | [`runtime.rs:505-522`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/runtime.rs#L505-L522), [`pool.rs:343-347`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/blocking/pool.rs#L343-L347) | Calls `BlockingPool::shutdown(None)` -> **blocks indefinitely** waiting for every `spawn_blocking` task (and MT worker) to exit. **Panics** if dropped inside an async context (`"Cannot drop a runtime in a context where blocking is not allowed"`). `#[tokio::main]` relies on `Drop`, so bounded shutdown requires owning `Runtime` manually. |
| **Stuck `spawn_blocking` task** | [`task/mod.rs:140-144`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/task/mod.rs#L140-L144) | `JoinHandle::abort()` has **no effect** once a `spawn_blocking` closure has started. Stuck FFI/C++/DNS/disk calls run until completion or process exit. |
| **Task panics (`JoinError`)** | [`harness.rs:307-349,552-613`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/task/harness.rs#L552-L574), [`error.rs:15-125`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/task/error.rs#L15-L125) | Caught via `catch_unwind` into `Err(JoinError)` (`is_panic()` / `is_cancelled()`); does **not** abort the process (under `panic = "unwind"`). **Dropping a `JoinHandle` without awaiting silently swallows panics** (runtime continues; `Builder::unhandled_panic(ShutdownRuntime)` is `tokio_unstable` and `current_thread`-only, `#4516`). |

### Cancellation Safety and `tokio::select!` (**Read**, [`select.rs:90-152,336-375`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/macros/select.rs#L90-L152))

- `select!` drops losing branch futures on every iteration. **Cancellation-safe:** `mpsc::Receiver::recv`, `watch::Receiver::changed`, `TcpListener::accept`, `AsyncReadExt::read`, `&mut JoinHandle`. **Not cancellation-safe:** `read_exact` / `write_all` / `read_to_end` (partial bytes lost on drop); `Mutex::lock` / `Semaphore::acquire` / `Notify::notified` (lose FIFO queue slot, risking starvation). Subtle `select!` bugs include racy `if !sleep.is_elapsed()` guards, passing owned `JoinHandle` (detaching on loss), and multi-`.await` workflows inside branches tearing state mid-step.

### Measured Shutdown & Panic Probe (`tokio 1.54.2`, `rustc 1.100.0`, 2026-12-18)

| Case | Measured Output | Proves |
| --- | --- | --- |
| Stuck `spawn_blocking(600ms)` + `shutdown_timeout(150ms)` | `elapsed_ms=150 finished_at_return=false finished_later=true` | Returns at deadline; **leaks/detaches** blocking thread, which finishes ~450 ms later. |
| Parked async `pending()` + `shutdown_timeout(500ms)` | `elapsed_ms=0 future_dropped=true` | Yielded async tasks are dropped immediately without waiting. |
| Non-yielding `std::thread::sleep(600ms)` on MT worker + `shutdown_timeout(150ms)` | `elapsed_ms=150 finished_at_return=false finished_later=true` | Non-yielding MT tasks hit the same timeout-and-detach path. |
| `Drop for Runtime` with `spawn_blocking(350ms)` | `elapsed_ms=344 finished_at_return=true` | `Drop` blocks until blocking work finishes (unbounded if stuck). |
| Inner `Runtime` dropped inside `block_on` vs `shutdown_background()` | `drop` panicked (`"Cannot drop a runtime..."`); `shutdown_background_ok=true` | `Drop` panics in async context; `shutdown_background` does not. |
| Awaited vs detached task panics | `async_is_panic=true blocking_is_panic=true detached_survived=true ok_val=42` | Panics are caught into `JoinError`; detached panics are swallowed. |

### How Real Projects Enforce "Shutdown Takes at Most N Seconds" (**Read**)

1. **Two-layer drain + manual `shutdown_timeout`:** Signal `CancellationToken` / `watch`, await `TaskTracker::wait()` / `JoinSet` under `tokio::time::timeout(grace, ...)`, then call `rt.shutdown_timeout(remaining)` outside `block_on` (used by [`influxdb` `DedicatedExecutor`](https://github.com/influxdata/influxdb/blob/185688a5a813016c0d26ec10abbad2ca770670ed/core/executor/src/lib.rs#L36-L246) and [`materialize` `IsolatedRuntime`](https://github.com/MaterializeInc/materialize/blob/2565481fd884259f7aa6736eaaef137e7b8851d9/src/persist-client/src/async_runtime.rs#L112-L133)). Crates like `tokio-graceful-shutdown` (`0.20.0`) and `tokio-graceful` (`0.2.2`) only bound the async layer and still hang on `Drop` if `#[tokio::main]` is used with stuck blocking tasks.
2. **Dedicated OS thread + interrupt + timed wait + detach:** For uncancellable C++/disk threads, signal stop (and e.g. `duckdb::InterruptHandle::interrupt()`), wait on a completion channel with `recv_timeout(deadline)`, and on expiry drop `std::thread::JoinHandle` to detach rather than calling `join()`.

**My read:** Bounded 2 s shutdown *can* be kept under Tokio, and Tokio makes cancelling a parked network push clean—**except** for anything in `spawn_blocking` (including DNS `lookup_host` and `tokio::fs`) or C++ FFI (DuckDB), where neither Tokio nor plain threads can preempt the OS thread and both must detach/leak on timeout. Meanwhile Tokio adds two failure modes plain threads do not have: unbounded blocking on accidental `Runtime` `Drop` (or panic in async drop) and silent panic swallowing on dropped `JoinHandle`s.

---

## 9. Footprint in the Host's Process

### OS Threads, FDs, RSS, and Signal Handlers (**Measured**)

Measured on `x86_64-unknown-linux-gnu` (4 vCPUs, glibc, `rustc 1.100.0`, `tokio 1.54.2`, release build) reading `/proc/self/status` (`Threads`, `VmRSS`, `SigCgt`) and `/proc/self/fd` before/after runtime creation (`2026-12-18`).

| Runtime Mode (`tokio 1.54.2`: `rt`, `net`, `time`, `sync`, ±`rt-multi-thread`) | OS Threads (before → after build → after `lookup_host("localhost:80")` → after drop) | FDs Added | VmRSS Delta (build) | `SigCgt` Mask Change |
| --- | --- | --- | --- | --- |
| `current_thread` (`enable_io` + `enable_time`) | `1 → 1 → 2 → 1` (**0** threads on build; **+1** lazy blocking thread on DNS lookup; joined on drop) | **+3** (`epoll` + `eventfd` waker + `dup` registry `epoll`; verified in `runtime/io/driver.rs:123–126`) | +212 KiB (`1272 → 1484 kB`) | None on build (`0000000000000440`); bit 32 (`SIGSETXID`, glibc NPTL) set only when first OS thread spawns (identical to plain `std::thread::spawn`) |
| `multi_thread` (`worker_threads(1)`) | `1 → 2 → n/a → 1` (**+1** worker thread immediately) | **+3** | +192 KiB (`1292 → 1484 kB`) | Bit 32 (`SIGSETXID`, glibc NPTL) on worker thread creation |
| `multi_thread` (default on 4-vCPU box) | `1 → 5 → n/a → 1` (**+4** workers = `available_parallelism()`) | **+3** | +300 KiB (`1312 → 1612 kB`) | Bit 32 (`SIGSETXID`, glibc NPTL) |

- **Blocking pool limits (**Read**, [`tokio-1.54.2`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/builder.rs#L324)):** `max_blocking_threads` defaults to **512** (configurable via `Builder::max_blocking_threads`), idle threads exit after `KEEP_ALIVE = 10s` ([`pool.rs:231`](https://github.com/tokio-rs/tokio/blob/tokio-1.54.2/tokio/src/runtime/blocking/pool.rs#L231)), default OS stack size follows Rust `std::thread` (2 MiB virtual / lazily committed). Note: `lookup_host("127.0.0.1:80")` (IP literal) spawns **0** blocking threads; `lookup_host("localhost:80")` (hostname) spawns **1** blocking thread lazily (**Measured**).
- **Signal handlers without `signal` feature (**Read** & **Measured**):** In `tokio-1.54.2/Cargo.toml`, `signal-hook-registry` is gated strictly behind features `signal` and `process` (and `full`). Without them, Tokio compiles zero signal-handling code and installs **no** OS signal handlers. (Enabling `signal` or `process` *would* install process-global POSIX handlers via `signal-hook-registry`, which conflicts with Python's main-thread `SIGINT` handling.)

### Release `cdylib` Size Delta (**Measured**)

Built with `cargo build --release` (`rustc 1.100.0`, `x86_64-unknown-linux-gnu`), stripped with `strip --strip-unneeded` (`2026-12-18`):

| Variant (`crate-type = ["cdylib"]`) | Unstripped `.so` | Stripped `.so` | Delta vs Empty (Stripped) |
| --- | ---: | ---: | ---: |
| Empty `cdylib` (`extern "C" fn ping`) | 402.6 KiB (412,296 B) | 305.8 KiB (313,136 B) | — |
| + `tokio 1.54.2` (`rt,net,time,sync`, `current_thread` + `mpsc` + `sleep`) | 657.6 KiB (673,384 B) | 468.3 KiB (479,560 B) | **+162.5 KiB** |
| + `tokio 1.54.2` (`rt,rt-multi-thread,net,time,sync`) + `hyper 1` + `hyper-util 0.1` + `http-body-util 0.1` + `bytes 1` (HTTP/1.1 PUT client) | 1,786.3 KiB (1,829,176 B) | 1,196.7 KiB (1,225,448 B) | **+890.9 KiB** |

*(For scale, statically linked `libduckdb` C++ in `duckdb 1.20001.0` adds tens of MiB to the wheel; Tokio + Hyper adds < 1 MiB stripped.)*

### Coexistence with Another Tokio Runtime or `asyncio` + `uvloop`

| Host Environment | Interaction Mechanics | Evidence & Label |
| --- | --- | --- |
| **Host or another Python extension already owns a Tokio runtime** | **Separate runtimes are isolated at the Rust/OS level** (each has its own `mio::Poll` epoll/kqueue FD and thread pool, and separate `cdylib` extensions do not even share Rust statics). **Caveats:** (1) Multiple default `multi_thread` runtimes multiply worker threads (`N_cores` each), risking CPU oversubscription and context-switch overhead; setting `current_thread` or `worker_threads(1)` avoids this. (2) Inside a *single* Rust binary/crate, calling `Runtime::block_on` or `Drop` of a second runtime *from inside* an already-entered Tokio runtime panics (`Cannot start a runtime from within a runtime` / `Cannot drop a runtime in a context where blocking is not allowed`). | **Read** ([`tokio-rs/tokio#7980`](https://github.com/tokio-rs/tokio/discussions/7980), [`tokio-rs/tokio#6083`](https://github.com/tokio-rs/tokio/discussions/6083), DataFusion `thread_pools.rs` L248–256) |
| **Host Python process runs `asyncio` (standard selector or `uvloop` / `libuv`)** | **No FD or reactor collision** (`uvloop` wraps `libuv`'s own epoll/kqueue FD; Tokio wraps `mio`'s own epoll/kqueue FD), and without Tokio's `signal`/`process` features, no signal-handler collision. **Real hazard:** Calling a blocking Rust function (such as `rt.block_on(...)` or acquiring a contended lock) from a Python `async def` coroutine blocks the Python `asyncio`/`uvloop` event loop thread unless non-blocking (like our write call, which only enqueues to an in-memory queue) or run off-loop. Note also real-world reports of severe latency regressions when sync ASGI threadpools call into PyO3 extensions holding a Tokio runtime alongside C extensions (e.g. `developmentseed/cng-formats-benchmark#126` with `obstore` + `rasterio`). | **Read** ([`pyo3-async-runtimes` README](https://github.com/PyO3/pyo3-async-runtimes), [`cng-formats-benchmark#126`](https://github.com/developmentseed/cng-formats-benchmark/issues/126)) |

**My read:** Measured footprint is *not* a disqualifier for Tokio: a `current_thread` runtime (or `worker_threads(1)`) adds < 250 KiB RSS, 3 FDs, 0–1 OS threads (plus 1 lazy blocking thread if DNS is used), 0 signal handlers (provided `signal`/`process` stay off), and < 1 MiB stripped binary size alongside `hyper`. The process-level risks in a host Python process come from *lifecycle* (fork, shutdown, `block_on` re-entrancy, and multi-runtime oversubscription if defaults are left untouched), not raw memory or wheel size.

---

## 10. The Middle Ground

*Metadata, source inspections, and `cargo tree` counts verified **2026-12-18** (`rustc 1.100.0`, `cargo 1.100.0`, baseline `duckdb 1.20001.0` = 66 Linux / 67 macOS normal crates). All transitive licences audited across Linux and macOS: **0 violations** of the allowed licence set.*

### Candidate Metadata, Transitive Dependencies, and Threads (**Measured** & **Read**)

| Candidate | Latest & Date | MSRV (Max Trans.) | Licence | `unsafe` in Crate (Trans.) | Net New Deps vs `duckdb` (Linux / macOS) | `log`/`tracing`? | Hidden OS Threads (**Measured**, Linux) |
| --- | --- | --- | --- | --- | :---: | --- | --- |
| **`smol`** | `2.0.2` (2024-09-07) | `1.63` (`1.85`) | `Apache-2.0 OR MIT` | 0 (`forbid`) (Yes trans.) | **+29 / +28** (32 / 31 total) | None | `+1` permanent `"async-io"`, `+1` `"smol-1"` on `spawn`, + `"blocking-*"` pool (up to 500) on `unblock`/DNS/`async-fs` |
| **`async-io`** | `2.6.0` (2025-09-14) | `1.71` (`1.85`) | `Apache-2.0 OR MIT` | 57 lines (Yes trans.) | **+12 / +12** (14 / 15 total) | None (`tracing` opt.) | `+1` permanent `"async-io"` via `OnceLock` (cannot opt out, [`#40`](https://github.com/smol-rs/async-io/issues/40)); 0 blocking pool |
| **`futures-lite`** | `2.7.0` (2026-12-02) | `1.68` | `Apache-2.0 OR MIT` | 0 (`forbid`) (Minimal trans.) | **+6 / +6** (6 total) | None | `0` (`block_on` parks caller thread) |
| **`pollster`** | `1.0.3` (2026-11-18) | `1.69` | `MIT OR Apache-2.0` | 6 lines (0 trans. deps) | **+1 / +1** (1 total) | None | `0` |
| **`mio`** (`os-poll,net`) | `1.2.6` (2026-12-11) | `1.71` | `MIT` | 146 lines (`libc` trans.) | **+1 / +1** (`default-features=false`; **+2** w/ default `log`) | **`log 0.4.35`** if default on; None if off | `0` (caller-owned `Poll`) |
| **No runtime** (`std::thread`, `std::net`, `Condvar`) | Rust `std` | Project MSRV | `MIT OR Apache-2.0` | 0 in our code | **+0 / +0** | None | `0` hidden threads |

*Reference measurement:* `smol 2.0.2` + `smol-hyper 0.1.1` + `hyper 1.13.1` (`client,http1`) = **+39 / +38** net new crates over `duckdb`, and `hyper 1.13.1` **still pulls `tokio 1.54.2` (`sync`)** into the lockfile!

### Gives vs. Costs for Threads (b) (HTTP PUT + Backoff) and (c) (5 s Sweeper)

| Candidate | What It Gives for Threads (b) & (c) | What It Costs / Misses |
| --- | --- | --- |
| **`smol` / `async-io`** | `Timer` + `future::or` gives clean 30 s total timeout, interruptible backoff sleep, and interruptible 5 s sweep ticker. | **HTTP client gap:** no maintained native HTTP/1.1 client (`smol-hyper 0.1.1` unmaintained since 2023-12-29; `hyper 1.13.1` still pulls `tokio` `sync`; `async-h1` stale from 2023). Spawns irreversible `OnceLock` `"async-io"` thread with no `pthread_atfork` (`smol-rs/polling#37` open → fork hazard). Thread (c)'s `async-fs` just ships sync disk ops to `blocking` threads. |
| **`futures-lite` / `pollster`** | Lightweight `block_on` (+ combinators in `futures-lite`) with 0 hidden threads. | **Not a runtime/reactor:** zero timers, zero async I/O, zero HTTP. Cannot drive thread (b) or (c) standalone. |
| **`mio` alone** | Caller-owned non-blocking sockets + `Poll::poll(timeout)` + `mio::Waker` (fork-safe if created after fork; only +1 crate with `default-features = false`). | **No HTTP/1.1, no timers, no async DNS.** Thread (b) requires hand-writing a non-blocking HTTP/1.1 state machine + manual deadline tracking + off-thread `getaddrinfo`. Thread (c) cannot poll regular files on `epoll`/`kqueue` (`Poll::poll(Some(5s))` is just a harder `Condvar`). |
| **No runtime (`std` threads + `std::net` + `Condvar::wait_timeout`)** | **0 crates, 0 hidden threads, 0 `OnceLock` fork hazards.** Thread (c) is trivial: sync `std::fs` sweep + `Condvar::wait_timeout` on a 5 s monotonic deadline (wakes immediately on shutdown `notify_all()`). Thread (b)'s doubling backoff uses the exact same `Condvar::wait_timeout`. Pairs directly with a blocking HTTP/1.1 client or hand-written `std::net` PUT. | Per-syscall `set_read_timeout`/`set_write_timeout` require tracking remaining budget against a 30 s deadline; `ToSocketAddrs` (`getaddrinfo`) blocks outside socket timeouts unless isolated; interrupting an **in-flight** PUT at shutdown requires `TcpStream::shutdown(Shutdown::Both)` on a cloned handle, sliced timeouts, or detaching the thread after the 2 s shutdown budget. |

**My read:** There is no compelling async middle ground here. `futures-lite` and `pollster` lack reactors/timers; `mio` forces writing a non-blocking HTTP/1.1 state machine; `smol`/`async-io` pay Tokio's background-thread and fork-safety costs while *adding* an HTTP-ecosystem gap and pulling more net crates (+12 to +29) than minimal Tokio (+4). The real decision is binary: **Tokio** vs **no runtime (`std` threads + `Condvar`)**.

---

## 11. Where Async Would Be More Correct by Construction, and Where Less

Each of the 12 requirements from the brief is evaluated below against the **Measured** and **Read** evidence from Sections 1–10.

| # | System Requirement | Tokio Verdict | Evidence & Mechanism (Sections 1–10) |
| --- | --- | :---: | --- |
| 1 | **One time limit (30 s) over a whole push attempt** | **Easier** *(except DNS)* | Wrapping connect + write + response body in one `tokio::time::timeout_at(deadline, ...)` (or `reqwest`'s single `Sleep`) enforces a tight total deadline (**Measured:** `51.4 ms` on `50 ms` timeout, Sec. 5.3A), avoiding `ureq 3.6.0`'s measured 3× `write_all` `SO_SNDTIMEO` overshoot (`4.52 s` on `1.5 s`). **Caveat:** `lookup_host`/`GaiResolver` still delegates DNS to `spawn_blocking` (`getaddrinfo`), leaving a running blocking thread after timeout—same OS limit as blocking code (Sec. 5.3A). |
| 2 | **Abandoning a push at the shutdown limit (2 s)** | **Easier** *(except DNS)* | Dropping an inline `hyper` future closes the socket FD in **`4.7 µs`** (`156–318 µs` for spawned `hyper`/`reqwest`, **Measured**, Sec. 5.3C), with no `Ok(0)`-EOF ambiguity. Blocking `std::net` can match socket abort via `try_clone()` + `shutdown(Both)` (**Measured:** `154–223 µs`) or `ureq::Agent::shutdown` (`292–398 µs`), but neither interrupts blocking `connect()` or DNS, and `shutdown(Both)` requires a cancellation flag so `read()` returning `Ok(0)` isn't misread as clean EOF. |
| 3 | **One push at a time for the whole process** | **No different** | In blocking code, **one pusher OS thread** enforces single-flight push **by construction** (impossible to overlap two pushes). In Tokio, a single sequential task loop (or `Semaphore(1)`) does the same—slightly *less* structural if multiple tasks hold a runtime handle and could accidentally spawn a second push. |
| 4 | **A retry wait (random doubling up to 60 s) shared by the process** | **No different** | Blocking: `Condvar::wait_timeout` on the core's mutex wakes immediately on shutdown or new work (Sec. 10). Tokio: `tokio::select!` over `sleep_until` + `Notify`/`watch` does the same, with the added care to avoid `select!` cancellation-safety / `is_elapsed()` precondition pitfalls (Sec. 8.3). |
| 5 | **A look for leftovers every 5 s that never waits for a push** | **No different** | Thread (c) does blocking directory/file I/O (`read_dir`, `open`, `remove_file`). In blocking code, a separate OS thread with `Condvar::wait_timeout(5s)` never waits on thread (b) and gets OS-preemptive isolation. In Tokio, `tokio::fs` just dispatches every file op to `spawn_blocking` (Sec. 1); running sync `fs` on a single-worker Tokio thread would stall pushes unless explicitly offloaded to `spawn_blocking`. |
| 6 | **Deleting at a disk limit while a push is held open** | **No different** | Governed by POSIX unlink semantics (unlinking an open file keeps its inode alive until the pusher closes its FD) and the core state machine's lock/bookkeeping—identical under Tokio or `std::thread`. (Note: if a blocking pool `deadpool`-style detached drop were ever used, file closure timing would become *less* deterministic; Sec. 4.2.) |
| 7 | **A stuck disk write (or DuckDB C++ call) that cannot be cancelled** | **No different** *(slightly trickier with Tokio `Drop`)* | Neither Tokio nor `std::thread` can preempt an in-flight kernel disk write or DuckDB C++ FFI call (`JoinHandle::abort()` is a no-op once `spawn_blocking` starts; Sec. 4.4, 8.1). Both must detach/leak the stuck OS thread at the 2 s limit. Tokio adds the footgun that accidental `Runtime::drop` blocks *forever* on stuck `spawn_blocking` tasks (must use manual `Runtime::shutdown_timeout`; Sec. 8.1, 8.4). |
| 8 | **A forked child that must fail loudly and never hang** | **Harder** | Tokio explicitly documents that using *or even creating* a runtime after `fork()` without `exec` is **unsupported** (`tokio-1.54.2/src/runtime/mod.rs:241-253`, Sec. 3). Both designs need an `AtomicU32` PID check (failing loudly, as in `opendal#8660`) + leaking vanished-thread handles on mismatched-PID `Drop` (`temporalio`), and both must avoid `pthread_atfork`/`register_at_fork(before=...)` hooks (`dd-trace-py#20629`, `statsig#52`). Tokio widens the failure surface because dropping a live `Runtime` in a child tries to join vanished pool threads and hangs, and Tokio warns of unresettable process-global state. |
| 9 | **Interpreter exit (`Py_Finalize` / `atexit`)** | **Harder** | Because our Rust threads never attach to Python, both designs avoid the `pthread_exit` / `take_gil` `SIGABRT` crashes seen in `pyo3-async-runtimes#93` and `temporalio#2046` (Sec. 3). Still, Tokio adds: (a) risk of `"Cannot drop a runtime in a context where blocking is not allowed"` panics if a handle/drop runs on a worker (`dynamo#4696`, Sec. 3 & 8.4), (b) unbounded hang if `Runtime` drops without `shutdown_timeout`, and (c) explicit `atexit` + `py.detach` wiring to shut down the runtime cleanly (as in `lancedb#4175` / `dd-trace-py`). Plain `std::thread`s only need a bounded completion-channel wait + detach on timeout. |
| 10 | **A core that takes one lock and makes no I/O** | **Harder** *(mildly)* | A `std::sync::Mutex` held briefly around pure, non-blocking state transitions works fine inside Tokio (never held across `.await`), **but** async code makes it structurally easier to accidentally hold a `MutexGuard` across `.await` or confuse `std::sync::Mutex` with `tokio::sync::Mutex` (which is not cancellation-safe in `select!`, Sec. 8.3). Also, DataFusion's experience shows async invites mixing blocking work onto async workers (Sec. 2), and `quinn` saw 3× behavioural skew when wrapping a mutexed sans-IO core in `current_thread` vs `multi_thread` Tokio (Sec. 7). |
| 11 | **`unsafe` forbidden in our own crates** | **No different** *(higher dependency `unsafe`)* | Neither Tokio nor `std` threads require `unsafe` in our own crates (both `tokio` APIs and `AtomicU32` PID checks / `std::net` are 100% safe Rust). However, in dependencies, minimal Tokio adds **~1,546 lines containing `unsafe`** (`tokio`: 1,102; `socket2`: 256; `mio`: 165; `pin-project-lite`: 23; Sec. 1), vs `0` in `ureq 3` (`#![forbid(unsafe_code)]`) or `std::net`. |
| 12 | **No panics outside tests** | **Harder** | Tokio introduces runtime-context panic paths that cannot be checked by the type system: calling Tokio I/O/timer/spawn outside a runtime context panics; calling `block_on` or dropping a `Runtime` inside an async context panics (`"Cannot drop a runtime..."`, **Measured**, Sec. 8.4); calling `time::pause()` on `multi_thread` panics; `Builder::worker_threads(0)` panics; and dropping a `JoinHandle` silently swallows task panics unless every handle is tracked/awaited (Sec. 8.2). Under `clippy` pedantic + no-panic discipline, blocking `std::thread` + `Result`-returning `std::net` has a smaller implicit-panic surface. |

### Overall Trade-off Read (No Winner Picked)

| Choice | What It Gives | What It Costs |
| --- | --- | --- |
| **Adopt minimal Tokio** (`rt` `current_thread` on 1 dedicated thread or `multi_thread` `worker_threads(1)`, `net`, `time`, `sync` + raw `hyper 1.13.1` + `http-body-util 0.1.5`) | Tight single 30 s end-to-end push deadline (no `write_all` overshoot); `<5 µs` socket cancellation on shutdown; full-duplex early-422 read (when receiver doesn't RST); 0 logging crates in lockfile; modest footprint (`+15–16` net crates over `duckdb`, `<1 MiB` stripped `cdylib`, 0 signal handlers); optional `start_paused` testing for the thin shell. | Writer thread (a) and sweeper thread (c) remain blocking OS work (DuckDB C++ & `std::fs`) and gain nothing; DNS `lookup_host` still uses `spawn_blocking` and cannot be preempted; `hyper` lacks client-side `Expect: 100-continue` (loses early 422 on immediate server `close()` RST unless shimmed); adds runtime-drop/context panic paths, `select!` cancellation-safety hazards, `Runtime::shutdown_timeout` discipline, unsupported post-`fork()` global state, and ~1,500+ lines of `unsafe` in runtime deps. |
| **Stay thread-based & blocking** (`std::thread`, `Condvar::wait_timeout`, + either hand-written `std::net` HTTP/1.1 PUT or `ureq 3.6.0`) | Zero async runtime (`+0` crates with `std::net`, `+8` with `ureq 3` which has `#![forbid(unsafe_code)]`); zero hidden threads/reactors; single-flight push & OS-preemptive writer/sweeper isolation by construction; simpler `fork()`/exit lifecycle and smaller implicit-panic surface; `ureq 3` (or a ~15-line `std::net` shim) handles `Expect: 100-continue` cleanly with 0 body bytes sent on early 422+`close()`. | Mid-push shutdown requires `TcpStream::try_clone()` + `shutdown(Both)` (with an explicit cancel flag for `read() == Ok(0)`) or `ureq::Agent::shutdown`, and still cannot interrupt blocking `connect()` or `getaddrinfo`; `ureq 3` brings mandatory `log`, half-duplex body writes, unbounded DNS threads, and a measured 3× `timeout_global` overshoot in `write_all`; hand-written `std::net` avoids all of `ureq`'s bugs and logging crates at the cost of owning and testing ~200 lines of plain HTTP/1.1 client framing/parsing. |

---

## Not Verified

- **macOS & Chainguard `wolfi-base` live execution:** Dependency trees and licences were **Measured** for `--target aarch64-apple-darwin` and `x86_64-unknown-linux-gnu`, but all live binary probes (`thread_probe`, `cdylib` size, Tokio shutdown probe, `q5-probe`/`probe2`/`probe3` TCP tests, `async-io`/`smol` thread probe) ran only on Linux `x86_64` (glibc). In particular, macOS XNU `SO_SNDTIMEO` partial-write semantics (`ureq` overshoot), macOS `TcpStream::shutdown(Both)` wakeup behaviour, `kqueue` behaviour, and actual wheel execution on Chainguard `wolfi-base` were not run.
- **`duckdb` compilation & `default-features = false`:** Bundled C++ `duckdb 1.20001.0` was resolved via `cargo tree` / `cargo metadata` (not compiled); we did not test whether `duckdb` compiles cleanly with `default-features = false, features = ["bundled", "appender-arrow"]` to drop `libduckdb-sys/download-lib`'s build-only `ureq` + `log` + `webpki-roots` (`CDLA-Permissive-2.0`), nor whether `async-duckdb 0.3.1` compiles against `duckdb 1.20001.0`.
- **DuckDB `InterruptHandle` scope:** Verified `duckdb-rs` wrapper code (`duckdb_interrupt`), not DuckDB 2.0.1 C++ internals for whether `interrupt()` aborts `CHECKPOINT`, `Appender::flush`, or `Connection::close`.
- **Real unresponsive DNS server:** DNS timeout behaviour was verified by reading Tokio/`hyper-util`/`ureq` source and simulating a 400 ms `spawn_blocking` sleep rather than querying a blackholed UDP/53 server.
- **Unfetched talk/audio media & undeclared MSRVs:** Andrew Lamb's TokioConf 2026 talk slides/video (only title, date, and `tokio#8085` abstract were read), Netstack.FM Episode 16 audio, and `turmoil`/`madsim` MSRVs (no `rust-version` field in manifests).
- **`tokio::time::pause` with live loopback TCP & `LocalRuntime`:** Verified by reading `tokio-1.54.2` source (`clock.rs`, `runtime/time/mod.rs`), not executed in a live loopback reproducer; `shutdown_timeout` was measured on `CurrentThread` and `MultiThread`, not `LocalRuntime`.

## Leads I Did Not Follow

- **Custom ~30-line `Expect: 100-continue` pre-flight on `tokio::net::TcpStream` before `hyper` raw conn:** Would combine Tokio's tight timeout/cancel + zero logging crates with 0-byte early-422 rejection; not prototyped.
- **`reqwest` with `hickory-dns` feature:** Would give genuinely cancellable async DNS without blocking threads, but adds a full async DNS resolver tree; skipped because minimal `default-features = false` was requested.
- **Completion-based runtimes (`compio`, `monoio`, `tokio-uring`):** Out of scope for Q10 and Linux-specific (`io_uring` does not cover arm64 macOS).
- **Additional PyO3 + Tokio repos (`pola-rs/polars`, `pathwaycom/pathway`, `flyte`):** Skipped after covering all 8 requested projects plus 4 telemetry/observability PyO3 extensions (`dd-trace-py`, `statsig-python-core`, `temporalio`, `rerun-sdk`).
- **Free-threaded CPython (`3.13t`/`3.14t`, `abi3t-py315`) & TLS dependency trees (`rustls`/`aws-lc-rs`):** Explicitly outside the brief (`abi3-py311`, plain HTTP/1.1, no TLS).
- **Other concurrency testers (`shuttle`, `miri`) & historical DataFusion/DuckDB branches (`duckdb/duckdb#19422`, `duckdb-neo`, `datafusion#2504`/`#6169`, `tustvold/io_stall`):** Noted from primary links but not cloned or executed.

