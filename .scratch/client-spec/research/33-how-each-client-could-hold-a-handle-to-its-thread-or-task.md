# Research: how each client could hold a handle to its thread or task, and how a closed handle could raise in Python

- **Ticket:** `issues/33-research-how-each-client-could-hold-a-handle-to-its-thread-or-task.md`. It bears on `docs/specs/transect-client.allium` (`ClientHandle`, `DiscardWriteThroughClosedHandle`, `surface Writing`, `NeverFailsNeverBlocks`, `EveryWriteIsCountedOnce`, `OneThreadOrTaskPerHandle`, and open questions 27 and 37). It recommends no answer, edits no specification, and adds no code.
- **Sources read:** on 2026-12-06 (UTC), from 21:23 to 21:37 UTC for the initial survey, from 21:56 to 22:03 UTC for key moment 1 round 1 triage, at 22:20 UTC for key moment 1 round 2 triage, and at 22:51 UTC for key moment 2 round 2 triage (`library/std/src/sync/poison/rwlock.rs`). Every section below gives the UTC date.
- **Web research:** authorised by the maintainer on 2026-12-06 for this ticket, for the agent working it, for its research and triage subagents, and for its adversarial reviewers. All fetches were read-only: nothing was posted, filed, or sent.
- **State of this file:** complete after both adversarial reviews. The findings up to "Leads not examined" passed the first adversarial review in two rounds. "Fit" and "What the findings bear on in the specification" were written after it, and the whole file passed the second adversarial review in two rounds. The targeted fixes from the second review's last round were not reviewed again (recorded as an open point in the ticket's hand-back). Nothing here chooses an answer, edits the specification, resolves an open question, or adds code.

## How the sources were checked

- **Survey.** Three independent research subagents ran in parallel, one per group: Rust thread/task affinity and async runtime costs (A), PyO3 thread affinity on GIL and free-threaded builds (B), and Python use-after-close handling and counting (C). Every cited URL was fetched read-only through one shared tool (`fetch_source.py` using `curl` and `gh api`) that saved the exact retrieved text and recorded its URL, pin, fetch mode, and UTC timestamp in a local manifest.
- **Pins.** Every source file and documentation page is pinned to the latest stable release or repository head verified on 2026-12-06 (UTC): Rust `1.100.1`, Rustonomicon `b0bb569`, Rust Reference `8ae7bb4`, `rusqlite` `v0.43.0`, `prometheus` `v0.14.0`, `tokio` `tokio-1.54.1` (`tokio-rs/website` `71cdb385`), `axum` `axum-v0.8.9`, `actix-rt` `actix-rt-v2.16.0`, `monoio` `0.2.4`, `glommio` `0.9.0` (`DataDog/glommio` `master` `8434815`, no `v0.9.0` git tag), `sqlx` `v0.9.1`, `opentelemetry-rust` `opentelemetry-0.33.1`, `pyo3` `v0.30.1` (also the exact version pinned in this repository's `Cargo.lock`), `oxigraph` `v0.5.13`, `fastar` `v0.12.0`, `pyca/cryptography` `51.0.1`, `pydantic-core` `2.50.5` (`pydantic/pydantic` `v2.14.4`), CPython `v3.15.2`, `python/peps` `11c90dd`, Trio `v0.35.0`, `httpx` `0.29.0`, `aiohttp` `v3.14.5`, `requests` `v2.34.2`, `opentelemetry-python` `v1.46.1`, `open-telemetry/semantic-conventions` `v1.45.0`, `sentry-python` `3.0.2`, `getsentry/sentry-docs` `c808c34` (Client Reports `spec_version: 1.26.0`), `duckdb-python` `v2.0.1`, and `confluent-kafka-python` `v2.16.2`. GitHub issues and pull requests are unversioned and cited by comment ID where a specific comment is quoted; one blog post (Without Boats, 2023-04-08) is unversioned and marked as such.
- **Machine check.** Every blockquote following a `Source:` line is verified by machine as an exact character-for-character substring of the saved text of that exact URL in the manifest (with CRLF normalised to LF, and for HTML pages `<script>`/`<style>` skipped, HTML tags stripped with block-level tags mapped to newlines, and HTML entities unescaped by `fetch_source.py`). A negative control (altering one word in a quotation and swapping a URL on another) is run to confirm the checker rejects mismatches.
- **Speakers.** Each stated why names its speaker and their role, taken from the repository's own record (`Cargo.toml` `authors`, project documentation) where present and otherwise from GitHub's `author_association` field (`MEMBER`, `COLLABORATOR`, `CONTRIBUTOR`, `NONE`) as read on 2026-12-06. Statements by users or non-maintainers are labelled as such and are not treated as the authors' stated why.
- **Absence.** Where no stated rationale was found, the section states explicitly where was looked.
- **Relation to research 22.** Research 22 (`.scratch/client-spec/research/22-a-client-handle-shared-between-threads-or-tasks.md`) already surveyed `metrics` (A1), `tracing` (A2), Clippy's `await_holding_*` lints (A3), `tokio::task_local!` / `tokio::spawn` / `spawn_local` (A4), OpenTelemetry Rust `ContextGuard` (A5), Rust API Guidelines C-SEND-SYNC (A6), `sqlx` `Pool`/`Connection` (A7), `sqlite3` `check_same_thread` (B5), `asyncio.TaskGroup` (B6), OpenTelemetry's API specification for an ended `Span` (C1), `std::thread::scope` / RFC 3151 / RFC 1066 (C3), and Trio nurseries (C4). Per ticket 33, this file starts from research 22, cross-references those sections where needed, and does not repeat them.

## The questions

From `docs/specs/transect-client.allium` at `1d11a27`:

Open question 27 (line 1522):

> 27. How does the Rust client hold a caller to using a handle only on the thread or task that opened it? The research in .scratch/client-spec/research/16-client-shape-and-failure-posture.md and .scratch/client-spec/research/22-a-client-handle-shared-between-threads-or-tasks.md informs this; no primary source it found states what Rust or Python users in general expect. Settled: a handle is used only by the thread or task that opened it, and the Python client states this in documentation and does not check it. The maintainer counts this as one behaviour for both clients: they differ only in how a caller is held to it. Until decided, the Rust client states it as the Python client does.

Open question 37 (line 1532):

> 37. How does the Python client raise for a write through a handle whose block has ended, is that write still counted, and what does the Rust client do? Settled: in the Python client such a write raises. The maintainer's view: 'For python, if attempting to write to a closed client handle, it should raise, imo.' The rules do not model the raise: until decided, such a write is discarded and counted in both clients.

Ticket 33 asks for findings in three parts:
1. **Rust:** how a library keeps a value to the thread or task that created it (`!Send` and `!Sync` types, closure scopes, `&mut self`), the costs each brings for async runtimes (`tokio::spawn`, `spawn_local`), and how Rust handles use-after-close.
2. **PyO3:** how a class exposed to Python can be kept to one thread, on both the default (GIL-enabled) and free-threaded (`Py_GIL_DISABLED`) builds, and what happens when Python code breaks that.
3. **Python, use after close:** how comparables answer a call on an object whose block or scope has ended — raising, ignoring, or something else — with which exception and whether the call is counted.

## What the specification proposes today

Checked against `docs/specs/transect-client.allium` at `1d11a27`:

- **`ClientHandle` (lines 211 to 225):** "What get_client gives application code for one unit of work: a request, a job or a task. It scopes a tenant binding and holds no rows. Many are open at once. It works only inside its block: a write through a handle whose block has ended is discarded and counted; open question 37 settles that the Python client raises for it." State: `confluence`, optional `tenant`, and `status: open | closed` (`closed` terminal). The tenant stays explicit on the handle, not ambient (ticket 26, answer 33).
- **`OpenClientHandle` and `CloseClientHandle` (lines 588 to 598):** opening a handle "Never fails and never blocks, whether or not a run is in force"; closing transitions `open -> closed`.
- **`DiscardWriteThroughClosedHandle` (lines 612 to 620):** the first rule in the write order (lines 602 to 610). When `handle.status = closed`, it increments `confluence.discarded_client_closed` and, if `confluence.has_run`, emits `WriteDecided(..., outcome: discarded_client_closed)` (which `FakeReporterRecordsWrite`, lines 765 to 772, records under a fake reporter).
- **`surface Writing` guarantees and guidance (lines 1230 to 1280):**
  - **`NeverFailsNeverBlocks` (lines 1242 to 1246):** "Opening a handle, closing one and writing never fail and never block, whatever the state of the confluence, the run, the queue or the data writer. A write returns nothing. The one exception is settled in open question 37."
  - **`EveryWriteIsCountedOnce` (lines 1248 to 1257):** every write not accepted is counted once, with open question 24 as one exception and: "Whether the write through a closed handle that the Python client raises for is still counted is open question 37."
  - **`OneThreadOrTaskPerHandle` (lines 1267 to 1271):** "A handle is used only by the thread or task that opened it (settled in open question 27). The Python client states this in documentation and does not check it; how the Rust client holds a caller to it is open question 27."
  - **`@guidance` (lines 1273 to 1275):** "A handle is a block: a `with` statement in Python, a guard or a closure scope in Rust."

## The comparables at a glance

Each row condenses its section, and the section governs. Every comparable's fit verdict under "Fit" below is `informs`.

| § | Comparable | Pin | Mechanism / behaviour | What breaks or fails | Stated why found |
| --- | --- | --- | --- | --- | --- |
| A1 | Rust stdlib markers (`Send`, `Sync`, `MutexGuard`, `Rc`, `Cell`/`RefCell`, `LocalKey::with`) | `1.100.1` | `!Send` (thread affinity), `!Sync` (no cross-thread `&T`), `&mut self` (single-call exclusivity), sync closure scope (`LocalKey::with`) | Compile-time error; `!Send` alone does *not* stop multi-task sharing on one thread | `MutexGuard` (`std` docs, `rust#23465`, Nomicon); `Rc`, `Cell`/`RefCell`, `LocalKey::with` (`std` docs); none for `Cell`/`RefCell: Send` |
| A2 | `rusqlite::Connection` | `v0.43.0` | `Send + !Sync` (`RefCell<InnerConnection>`); `&self` queries, `&mut self` `transaction`, consuming `close(self)` | Cross-thread `&Connection` / nested transactions refused at compile time | `src/lib.rs`, `src/transaction.rs`, `#188`, `#342` (`gwenn`, `jgallagher`); none for `&self` on `execute`/`prepare` |
| A3 | `prometheus` local metrics (`LocalCounter`, `LocalHistogram`) | `v0.14.0` | `Send + !Sync` (`RefCell`); `&self` mutators (`AFLocalCounter` wraps TLS) | Cross-thread `&LocalCounter` refused at compile time; `LocalCounter` has no `Drop` flush | `#102` (`siddontang`, `breezewish`), PR `#251` (`breezewish`), PR `#116` (`nolouch` for `LocalHistogram: Send`); none for `GenericLocalCounter: Send` or no `Drop` on counter |
| A4 | Async runtime costs (`tokio`, `axum`, `actix-rt`, `monoio`, `glommio`) | `tokio 1.54.1`, `axum 0.8.9`, `actix-rt 2.16.0`, `monoio 0.2.4`, `glommio 0.9.0` (`8434815`) | `!Send` / `&!Sync` across `.await` breaks `tokio::spawn` & `axum::Handler`; `LocalRuntime` is single-thread; no sound async scoped tasks; thread-per-core runtimes drop `Send` | Compile-time `Send` error on work-stealing runtimes; `mem::forget` makes async scoped tasks unsound; thread-per-core loses work-stealing | Tokio tutorial, `#6739` & `#3162` (`Darksonn`), Without Boats (2023), `actix-rt`/`monoio`/`glommio` docs; none for `axum` `Handler: Send` |
| A5 | Rust use-after-close (`rusqlite`, `std::fs::File`, `sqlx::Pool`, `mpsc`, `opentelemetry_sdk::trace::Span`) | `1.100.1`, `rusqlite 0.43.0`, `sqlx 0.9.1`, `tokio 1.54.1`, `opentelemetry-0.33.1` | Consuming `close(self)` / `Drop` / closure scope vs runtime `Err(...)` (`PoolClosed`, `SendError`) vs non-consuming `end(&mut self)` silent `()` no-op (`Span`) | Compile-time impossibility for unique owned/scoped handles; `Err` when shared or detached peer; silent `()` no-op on ended `Span` | `rusqlite` `src/lib.rs`, `tokio` `mpsc/mod.rs`, `sqlx` `pool/mod.rs` (graceful close); none for `File` lacking `close(self)`, `sqlx` taking `&self`, or `Span` ignoring post-end calls / taking `&mut self` |
| B1 | PyO3 `#[pyclass]` vs `#[pyclass(unsendable)]` (GIL build) | `v0.30.1` | Default requires `Send + Sync` (since 0.23.0) + atomic `BorrowFlag`; `unsendable` checks `ThreadId` at runtime | Cross-thread access panics -> `PanicException` (`BaseException`); cross-thread drop -> unraisable `RuntimeError` + **permanent leak**; cross-thread GC traverse -> no-op | PR #948, PR #1009, PR #3176, PR #3689, #2783, #3918, PR #6631 (active deprecation); none for `ensure()` panicking vs returning `Err` |
| B2 | PyO3 on free-threaded Python (`Py_GIL_DISABLED`) | `v0.30.1`, PEP 703 | `gil_used = false` default (since 0.28); `Send + Sync` + atomic `BorrowFlag` (`RuntimeError: Already borrowed`), no auto-mutex; `unsendable` unchanged but biased refcounting + GC worsen foreign-thread leaks | Concurrent `&mut self` -> `RuntimeError: Already borrowed`; `unsendable` foreign drops/leaks far easier to trigger | `guide/src/free-threading.md`, #5407, PR #6626, PR #6631; none for keeping `unsendable` enabled under `Py_GIL_DISABLED` |
| B3 | PyO3 alternatives & ecosystem (`pyoxigraph`, `fastar`, `cryptography`, `pydantic-core`, `sqlite3`) | `oxigraph 0.5.13`, `fastar 0.12.0`, `cryptography 51.0.1`, `pydantic-core 2.50.5` (`pydantic` `v2.14.4`), CPython `3.15.2` | `Send + Sync` (`frozen` or `&mut self` + atomic `BorrowFlag`), explicit `ThreadId` check on `Send` type, vs `unsendable` | `pyoxigraph` leaked 7/100 queries; `fastar` hit `PanicException`; `cryptography`/`pydantic-core` avoid `unsendable`; `sqlite3` raises `ProgrammingError` and cleans up on foreign dealloc | `davidhewitt` (PR #6631), `Tpt` (PR #6631), `alex` (`cryptography#12489`), `pydantic-core#1628`, `#1006` (`davidhewitt` on `frozen` for `__reduce__`); none for `fastar` or a separate free-threading rationale for `SchemaValidator` `frozen` |
| C1 | CPython `io` (`IOBase` / `FileIO` / `_pyio`) | `v3.15.2`, PEP 3116 | Raises on call after `close()` / `__exit__()` | `ValueError` (`"I/O operation on closed file."`), no drop counter in API | None found for `ValueError` vs `OSError`/`RuntimeError` |
| C2a | CPython `concurrent.futures.Executor` | `v3.15.2`, PEP 3148 | Raises on `submit()` after `shutdown()` / `__exit__()` | `RuntimeError` (`"cannot schedule new futures after shutdown"`), no drop counter in API | PEP 3148 specifies `RuntimeError` without rationale; `#152915` notes plain-`RuntimeError` matching cost |
| C2b | DB-API 2.0 (PEP 249) & `sqlite3` (ext. research 22 B5) | `v3.15.2`, PEP 249 | Raises domain `Error` subclass after `close()` | `sqlite3.ProgrammingError` (`DatabaseError` -> `Error`), no drop counter in API | PEP 249 states why all errors share one `Error` root; none for `sqlite3` choosing `ProgrammingError` |
| C2c | Trio nursery & `asyncio.TaskGroup` (ext. research 22 C4, B6) | Trio `v0.35.0`, CPython `v3.15.2` | Raises after `async with` ends (`TaskGroup` also calls `coro.close()`) | `RuntimeError`, no drop counter in API | gh-115957 for `coro.close()`; none found for `RuntimeError` itself |
| C2d | Trio resource/channel handles (`MemorySendChannel`, `ClosedResourceError`) | Trio `v0.35.0` | Raises custom non-DB-API exception after `close()` / `__exit__()` | `trio.ClosedResourceError` (`Exception`), no drop counter in API | `src/trio/_core/_exceptions.py` (separating caller-closed handle from peer/external `BrokenResourceError`), `trio#620` (`njsmith`, single shared `ClosedResourceError` across layered resources); none for `ClosedResourceError` vs `Nursery` `RuntimeError` |
| C3a | `httpx.Client` / `AsyncClient` | `0.29.0` | Tri-state `ClientState`; raises after `close()` / `__exit__()` | `RuntimeError` (`"Cannot send a request, as the client has been closed."`), no drop counter in API | `#1317`, `#1332`, PR `#1346` (`lovelydinosaur`, `njsmith`) for hard enforcement; none for `RuntimeError` |
| C3b | `aiohttp.ClientSession` | `v3.14.5` | Raises after `close()` / `__aexit__()` | `RuntimeError` (`"Session is closed"`), no drop counter in API | `#787` (`asvetlov`) for connector ownership; none for `RuntimeError` |
| C3c | `requests.Session` (chose otherwise) | `v2.34.2` | No closed flag; `close()` clears pools only; silently reopens pools | None (succeeds and leaks new pools), no drop counter in API | None found |
| C4a | OpenTelemetry Python SDK (`Span`, processors, providers; ext. research 22 C1) | `v1.46.1`, semconv `v1.45.0` | Ended `Span`: ignores + logs `WARNING`. Processors after `shutdown()`: drops + logs. `MeterProvider` after `shutdown()`: warns + `NoOpMeter` | None (except `Span.end()` on *not-started* span -> `RuntimeError`). Ended `Span`: **not counted**. Processors after `shutdown()`: **counted** (`error.type="already_shutdown"`) | PRs `#5509`/`#5512` (`cijothomas`) & semconv `v1.45.0` for counting `already_shutdown`; `#4317` (`lmolkova`); PR `#1259` (`codeboten`); none for `Span` logging `WARNING` without counting |
| C4b | `sentry-python` (`Scope`, `Client`) | `3.0.2`, `getsentry/sentry-docs` `c808c34` (spec `1.26.0`) | `Scope`: no closed state (stays mutable). `Client.capture_event()` after `close()`: silently drops and returns `None` | None; **not counted** in `record_lost_event` (`self.transport` is `None` after `close()`; no closed-client discard reason) | Client Reports spec (`getsentry/sentry-docs` `1.26.0`) for best-effort approximation & 2026 reversal away from transport-anchored tracking (SDK `3.0.2` still keeps `record_lost_event` on transport); none for silent drop on closed `Client` |
| C4c | CPython `logging.Handler` (`FileHandler`, `StreamHandler`) | `v3.15.2` | `StreamHandler`: catches `ValueError` -> `handleError()`. Closed `FileHandler`: drops in `mode='w'`, silently **reopens** in `mode != 'w'` | None propagated to caller, no drop counter in API | `handleError` docstring (logging errors shouldn't break app); PR `#27310` commit title (approved by `vsajip`) for preventing `mode='w'` truncation (no separate maintainer rationale prose); none for reopening in `mode='a'` |
| C5a | `duckdb` Python (`DuckDBPyConnection`) | `v2.0.1` | Raises on held closed connection; module default connection silently replaces itself | `duckdb.ConnectionException` (`OperationalError` -> `DatabaseError` -> `Error`), no drop counter in API | `exceptions.cpp` cites DB-API 2.0; none for `ConnectionException` over `ProgrammingError` |
| C5b | `confluent-kafka-python` (`Producer`) | `v2.16.2` | Raises on `produce()` after `close()` / `__exit__()`; `__len__` returns `0` | `RuntimeError` (`"Producer has been closed"`), no wrapper drop counter (`close()` destroys `rk` before raising) | `#1244` (`mhowlett`), PR `#2114` (`k-raina`) for deterministic teardown & crash prevention; none for `RuntimeError` |

## A. Rust: keeping a value to the thread or task that created it

Starts from research 22 (A1, A2, A4, A5, A6, A7, C3) without repeating it. Every source in this section was read on 2026-12-06 (UTC).

### A1. Rust stdlib markers and thread-bound types (`std` 1.100.1; Rustonomicon `b0bb569`; Rust Reference `8ae7bb4`)

Rust's core marker traits (`Send`, `Sync`, `PhantomData`), representative thread-restricted stdlib types (`MutexGuard`, `Rc`, `Cell`, `RefCell`), and closure-scoped thread-local access (`LocalKey::with`). Read 2026-12-06 (UTC).

**What it does.**

`Send` and `Sync` are `unsafe auto trait`s in `core::marker`. A shared reference `&T` is `Send` if and only if `T` is `Sync`; raw pointers `*const T` and `*mut T` have negative impls for both `Send` and `Sync`:

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/core/src/marker.rs
> pub unsafe auto trait Send {
>     // empty.
> }
>
> #[stable(feature = "rust1", since = "1.0.0")]
> impl<T: PointeeSized> !Send for *const T {}
> #[stable(feature = "rust1", since = "1.0.0")]
> impl<T: PointeeSized> !Send for *mut T {}
>
> // Most instances arise automatically, but this instance is needed to link up `T: Sync` with
> // `&T: Send` (and it also removes the unsound default instance `T Send` -> `&T: Send` that would
> // otherwise exist).
> #[stable(feature = "rust1", since = "1.0.0")]
> unsafe impl<T: Sync + PointeeSized> Send for &T {}

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/core/src/marker.rs
> /// A shorter overview of how [`Sync`] and [`Send`] relate to referencing:
> /// * `&T` is [`Send`] if and only if `T` is [`Sync`]
> /// * `&mut T` is [`Send`] if and only if `T` is [`Send`]
> /// * `&T` and `&mut T` are [`Sync`] if and only if `T` is [`Sync`]

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/core/src/marker.rs
> pub unsafe auto trait Sync {

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/core/src/marker.rs
> impl<T: PointeeSized> !Sync for *const T {}
> #[stable(feature = "rust1", since = "1.0.0")]
> impl<T: PointeeSized> !Sync for *mut T {}

Negative impls (`impl !Send`, `impl !Sync`) are unstable outside the standard library; user crates remove `Send` and/or `Sync` on stable Rust by embedding a `PhantomData<T>` field (for example, `PhantomData<*const ()>` or `PhantomData<Rc<()>>` for `!Send + !Sync`, as Tokio's `LocalSet` and `LocalRuntime` and OpenTelemetry's `ContextGuard` do, or `PhantomData<Cell<()>>` for `Send + !Sync`, or `PhantomData<MutexGuard<'static, ()>>` for `!Send + Sync`):

Source: https://github.com/rust-lang/reference/blob/8ae7bb4e14595acba232a957446c440066bafeb3/src/special-types-and-traits.md
> [`std::marker::PhantomData<T>`] is a [zero-sized], [1-aligned] type that is considered to own a `T` for the purposes of [variance], [drop check], and [auto traits](#auto-traits).

Source: https://github.com/rust-lang/reference/blob/8ae7bb4e14595acba232a957446c440066bafeb3/src/special-types-and-traits.md
> Auto traits can also have negative implementations, shown as `impl !AutoTrait for T` in the standard library documentation, that override the automatic implementations. For example `*mut T` has a negative implementation of `Send`, and so `*mut T` is not `Send`, even if `T` is. There is currently no stable way to specify additional negative implementations; they exist only in the standard library.

Four stdlib types illustrate the distinct combinations of thread and aliasing restrictions:

1. **`std::sync::MutexGuard<'_, T>` (`!Send`, `Sync` when `T: Sync`).** Cannot be moved to another thread, but `&MutexGuard<'_, T>` may be shared across threads if `T: Sync`:

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/sync/poison/mutex.rs
> impl<T: ?Sized> !Send for MutexGuard<'_, T> {}
>
> /// `T` must be `Sync` for a [`MutexGuard<T>`] to be `Sync`
> /// because it is possible to get a `&T` from `&MutexGuard` (via `Deref`).
> #[stable(feature = "mutexguard", since = "1.19.0")]
> unsafe impl<T: ?Sized + Sync> Sync for MutexGuard<'_, T> {}

2. **`std::rc::Rc<T>` (`!Send`, `!Sync`).** Neither movable nor shareable across threads:

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/alloc/src/rc.rs
> impl<T: ?Sized, A: Allocator> !Send for Rc<T, A> {}
>
> // Note that this negative impl isn't strictly necessary for correctness,
> // as `Rc` transitively contains a `Cell`, which is itself `!Sync`.
> // However, given how important `Rc`'s `!Sync`-ness is,
> // having an explicit negative impl is nice for documentation purposes
> // and results in nicer error messages.
> #[stable(feature = "rust1", since = "1.0.0")]
> impl<T: ?Sized, A: Allocator> !Sync for Rc<T, A> {}

3. **`std::cell::Cell<T>` and `std::cell::RefCell<T>` (`Send` when `T: Send`, `!Sync`).** Movable to another thread when uniquely owned, but `&Cell<T>` / `&RefCell<T>` cannot be shared across threads:

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/core/src/cell.rs
> unsafe impl<T: ?Sized> Send for Cell<T> where T: Send {}
>
> // Note that this negative impl isn't strictly necessary for correctness,
> // as `Cell` wraps `UnsafeCell`, which is itself `!Sync`.
> // However, given how important `Cell`'s `!Sync`-ness is,
> // having an explicit negative impl is nice for documentation purposes
> // and results in nicer error messages.
> #[stable(feature = "rust1", since = "1.0.0")]
> impl<T: ?Sized> !Sync for Cell<T> {}

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/core/src/cell.rs
> unsafe impl<T: ?Sized> Send for RefCell<T> where T: Send {}
>
> #[stable(feature = "rust1", since = "1.0.0")]
> impl<T: ?Sized> !Sync for RefCell<T> {}

4. **`std::thread::LocalKey::with` (closure scope over `&T`).** Yields a shared reference `&T` strictly inside a synchronous closure `F: FnOnce(&T) -> R`:

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/thread/local.rs
> /// The [`with`] method yields a reference to the contained value which cannot
> /// outlive the current thread or escape the given closure.

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/thread/local.rs
>     pub fn with<F, R>(&'static self, f: F) -> R
>     where
>         F: FnOnce(&T) -> R,

5. **`&mut self` (Rust aliasing/mutability rule).** Enforces exclusive access at a single call site:

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/core/src/cell.rs
> //! Rust memory safety is based on this rule: Given an object `T`, it is only possible to
> //! have one of the following:
> //!
> //! - Several immutable references (`&T`) to the object (also known as **aliasing**).
> //! - One mutable reference (`&mut T`) to the object (also known as **mutability**).

**The stated why.**

- **`Send` / `Sync` and raw pointers** (Rustonomicon, project documentation, no individual speaker):

Source: https://github.com/rust-lang/nomicon/blob/b0bb569883a3e65ab19d4f1adf1b8dbc1629d0a6/src/send-and-sync.md
> However it's important that they aren't thread-safe to prevent types that
> contain them from being automatically marked as thread-safe. These types have
> non-trivial untracked ownership, and it's unlikely that their author was
> necessarily thinking hard about thread safety.

- **`MutexGuard` `!Send` and `Sync`**: stated in `std/src/sync/poison/mutex.rs` (project documentation, no individual speaker), in `rust-lang/rust#23465` by `alexcrichton` (MEMBER), and in the Rustonomicon (project documentation, no individual speaker):

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/sync/poison/mutex.rs
> /// A [`MutexGuard`] is not `Send` to maximize platform portability.
> ///
> /// On platforms that use POSIX threads (commonly referred to as pthreads) there is a requirement to
> /// release mutex locks on the same thread they were acquired.
> /// For this reason, [`MutexGuard`] must not implement `Send` to prevent it being dropped from
> /// another thread.

Source: https://github.com/rust-lang/rust/issues/23465#issuecomment-82730326
> These are actually intentionally not sendable. To [quote the standard](http://pubs.opengroup.org/onlinepubs/009695399/functions/pthread_mutex_lock.html):
>
> > If a thread attempts to unlock a mutex that it has not locked or a mutex which is unlocked, undefined behavior results.
>
> As a result these structures are not sendable as we must guarantee that the lock is only released on the same thread that acquired it.

Source: https://github.com/rust-lang/nomicon/blob/b0bb569883a3e65ab19d4f1adf1b8dbc1629d0a6/src/send-and-sync.md
> If you were
> able to Send a MutexGuard to another thread the destructor would run in the
> thread you sent it to, violating the requirement. MutexGuard can still be Sync
> because all you can send to another thread is an `&MutexGuard` and dropping a
> reference does nothing.

- **`Rc` `!Send` + `!Sync`** (stdlib docs, project documentation, no individual speaker):

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/alloc/src/rc.rs
> //! [`Rc`] uses non-atomic reference counting. This means that overhead is very
> //! low, but an [`Rc`] cannot be sent between threads, and consequently [`Rc`]
> //! does not implement [`Send`]. As a result, the Rust compiler
> //! will check *at compile time* that you are not sending [`Rc`]s between
> //! threads.

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/core/src/marker.rs
> /// Another example of a non-`Sync` type is the reference-counting
> /// pointer [`Rc`][rc]. Given any reference [`&Rc<T>`][rc], you can clone
> /// a new [`Rc<T>`][rc], modifying the reference counts in a non-atomic way.

- **`Cell` / `RefCell` `!Sync`** (stdlib docs, project documentation, no individual speaker):

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/core/src/marker.rs
> /// Types that are not `Sync` are those that have "interior
> /// mutability" in a non-thread-safe form, such as [`Cell`][cell]
> /// and [`RefCell`][refcell]. These types allow for mutation of
> /// their contents even through an immutable, shared reference. For
> /// example the `set` method on [`Cell<T>`][cell] takes `&self`, so it requires
> /// only a shared reference [`&Cell<T>`][cell]. The method performs no
> /// synchronization, thus [`Cell`][cell] cannot be `Sync`.

- **`LocalKey::with` closure scope and `&T` only** (stdlib source comment and docs, project documentation, no individual speaker):

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/thread/local.rs
>     // Note that the thunk is itself unsafe because the returned lifetime of the
>     // slot where data lives, `'static`, is not actually valid. The lifetime
>     // here is actually slightly shorter than the currently running thread!

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/thread/local.rs
> /// Though there is no potential race with other threads, it is still possible to
> /// obtain multiple references to the thread-local data in different places on
> /// the call stack. For this reason, only shared (`&T`) references may be obtained.

**Inferred.**

Inferred: comparing what each Rust mechanism actually enforces — and the distinction between **one OS thread** and **one async task**:

- **`!Send + !Sync` (e.g. `PhantomData<*const ()>` or `PhantomData<Rc<()>>`) vs `!Send + Sync` (e.g. `MutexGuard<'_, T>` when `T: Sync`):** `!Send` enforces *thread affinity* for the owned value — it stops moving the value into `std::thread::spawn`, `std::thread::scope`, or `tokio::spawn`, stops holding the value across an `.await` in any future required to be `Send`, and prevents wrapping the handle in `Arc<Mutex<Handle>>` to share across threads (because `std::sync::Mutex<T>` implements `Send` and `Sync` only when `T: Send`, `library/std/src/sync/poison/mutex.rs`). Adding `!Sync` (`!Send + !Sync`) also blocks borrowing `&Handle` from another thread; by contrast, a `!Send + Sync` type still has `&Handle: Send`, so another OS thread can borrow `&Handle` via `std::thread::scope` and call `&self` methods. Neither `!Send + !Sync` nor `!Send + Sync` enforces *one task* or single-branch exclusivity: on a single-threaded executor (`tokio::task::LocalSet` / `LocalRuntime`, `actix-rt`, `monoio`), multiple tasks on the same thread can hold clones of `Rc<Handle>` and call `&self` methods concurrently (or use `Rc<RefCell<Handle>>` for `&mut self`, with runtime borrow checks); separately, inside a single `!Send` task—whether on a single-threaded executor or on a multi-threaded Tokio `Runtime` via `Runtime::block_on` (whose root future has no `Send` bound, `tokio/src/runtime/runtime.rs` at `tokio-1.54.1`)—multiple `tokio::join!` branches can share `&Handle` concurrently on that same task. (Tokio's own `LocalSet` doc example in `tokio/src/task/local.rs` lines 102–118 explicitly clones an `Rc` into two concurrent `spawn_local` tasks on the same thread.)
- **`Send + !Sync` (e.g. `Cell`/`RefCell` or `PhantomData<Cell<()>>`):** prevents sharing `&T` across threads (via `Arc<T>` or `std::thread::scope`), and prevents holding `&T` across an `.await` in a `Send` future (because `&T: Send` iff `T: Sync`). Because `T` is still `Send`, the owned value (or `&mut T`) *can* move across threads between `.await` points inside a `tokio::spawn` task, and a caller can also wrap it in `Arc<Mutex<Handle>>` (or `Arc<tokio::sync::Mutex<Handle>>`) to share one handle across threads and `tokio::spawn` tasks (`Mutex<T>: Send + Sync` whenever `T: Send`, `library/std/src/sync/poison/mutex.rs`). In a `!Send` task (such as `block_on` or `spawn_local`), `Send + !Sync` with `&self` does not stop two branches of `tokio::join!` on the same task (or two `spawn_local` tasks via `Rc<T>`) from calling `&self` methods on the same handle concurrently; inside a `Send` task (`tokio::spawn`), however, two `join!` branches capturing `&Handle` fail to compile because each branch future captures `!Send` `&Handle` across `join!`'s `.await`.
- **`&mut self` (with `Send + !Sync` or `Send + Sync`):** enforces exclusive access at a single call site at a time — even within one thread and one task. Two branches of `tokio::join!` cannot both hold `&mut Handle` at the same time (borrow-checker error, in both `Send` and `!Send` tasks), and wrapping the handle in `Rc<Handle>` does not grant `&mut self` without `RefCell` (runtime borrow panic if re-entered). If the handle is `Send`, a single task can still hold the handle across `.await` points on a work-stealing runtime (`tokio::spawn`), moving between worker threads while still belonging to that one task. However, `&mut self` on a `Send` handle does *not* stop a caller from moving the owned handle into a different thread or task (`tokio::spawn(async move { ... })`), nor from wrapping it in `Arc<Mutex<Handle>>` (or `Arc<tokio::sync::Mutex<Handle>>`) to share one handle across threads and tasks.
- **Closure scope (`FnOnce(&Handle)` or `FnOnce(&mut Handle)`):** bounds **lexical lifetime**, preventing the borrowed reference from escaping the lexical scope or being moved into `'static` spawns (`std::thread::spawn`, `tokio::spawn`, `spawn_local`), but does **not** by itself enforce thread affinity or single-branch exclusivity: when `Handle: Send`, `&mut Handle` is `Send` and can be moved onto another OS thread via `std::thread::scope` inside the closure; when `Handle: Sync`, `&Handle` is `Send` and can be shared concurrently across multiple OS threads via `std::thread::scope` (or across `tokio::join!` branches inside an async closure). Blocking `std::thread::scope` requires `Handle: !Sync` (for `&Handle`) or `Handle: !Send` (for `&mut Handle`), which makes an async closure's future `!Send` (A4). A synchronous closure cannot contain `.await`; an async closure or combinator also runs into the cancellation/leaking constraints covered in A4.

**No stated rationale found.**

For why `Cell<T>` and `RefCell<T>` implement `Send` when `T: Send`: `library/core/src/cell.rs` at `1.100.1` declares `unsafe impl<T: ?Sized> Send for Cell<T> where T: Send {}` and the matching `RefCell` impl without an explanatory doc comment. RFC history for `LocalKey::with` was not searched beyond `library/std/src/thread/local.rs` at `1.100.1`.

**Constraints.**

- Memory safety and data-race freedom are the guarantees behind `Send`, `Sync`, and aliasing rules; `MutexGuard`'s `!Send` adds a platform ABI guarantee (POSIX pthreads / Windows SRW lock unlock-on-owning-thread).
- Negative impls are stdlib-only on stable Rust (`1.100.1`), so external crates rely on `PhantomData` fields carrying `!Send`/`!Sync` types.
- `LocalKey` TLS destructors are "best effort" with platform caveats (e.g., Unix main thread, Windows process exit / fibers, `cdylib` unload), documented in `library/std/src/thread/local.rs`.

**Costs and dissent.**

- In `rust-lang/rust#23465`, users repeatedly asked whether `MutexGuard` (and types wrapping it such as `StdinLock`) could become `Send` after Rust 1.62 replaced pthread mutexes with futexes on Linux; contributors noted non-futex Unix platforms and Windows SRW locks still require same-thread unlock, and the issue remains open as a known ergonomics pain point (especially for holding locks across `.await`, cross-ref A4 and research 22 A3).
- Comparable that chose otherwise for `MutexGuard`: `tokio::sync::MutexGuard` is `Send` (cross-ref Tokio's `shared-state.md` in A4, which contrasts non-`Send` `std::sync::MutexGuard` with `Send` guards).

**Unverified.**

- Whether any Rust RFC specifically discusses `LocalKey::with`'s closure form versus alternative TLS designs (not searched).

### A2. `rusqlite::Connection` (`rusqlite` `v0.43.0`)

An explicit, single-connection SQLite handle that is `Send` and `!Sync`, taking `&self` for queries/writes and `&mut self` for transactions. Read 2026-12-06 (UTC).

**What it does.**

`Connection` wraps its inner handle in a `RefCell<InnerConnection>` (making it `!Sync`) and explicitly implements `Send`:

Source: https://github.com/rusqlite/rusqlite/blob/v0.43.0/src/lib.rs
> pub struct Connection {
>     db: RefCell<InnerConnection>,
>     #[cfg(feature = "cache")]
>     cache: StatementCache,
>     transaction_behavior: TransactionBehavior,
> }
>
> unsafe impl Send for Connection {}

Confirmed by rustdoc auto-trait listings at `0.43.0`:

Source: https://docs.rs/rusqlite/0.43.0/rusqlite/struct.Connection.html
> impl Send for Connection

Source: https://docs.rs/rusqlite/0.43.0/rusqlite/struct.Connection.html
> impl !Sync for Connection

Write and query methods (`execute`, `execute_batch`, `prepare`) take `&self` (mutating through `RefCell<InnerConnection>`), while `transaction` takes `&mut self` (with an `unchecked_transaction(&self)` escape hatch):

Source: https://github.com/rusqlite/rusqlite/blob/v0.43.0/src/lib.rs
>     pub fn execute<P: Params>(&self, sql: &str, params: P) -> Result<usize> {

Source: https://github.com/rusqlite/rusqlite/blob/v0.43.0/src/lib.rs
>     pub fn prepare(&self, sql: &str) -> Result<Statement<'_>> {

Source: https://github.com/rusqlite/rusqlite/blob/v0.43.0/src/transaction.rs
>     pub fn transaction(&mut self) -> Result<Transaction<'_>> {

Source: https://github.com/rusqlite/rusqlite/blob/v0.43.0/src/transaction.rs
>     pub fn unchecked_transaction(&self) -> Result<Transaction<'_>> {

Closing explicitly consumes `self` by value (`pub fn close(self) -> Result<(), (Self, Error)>`; see A5).

**The stated why.**

- **Why `Send` and `!Sync`:** Stated in `OpenFlags::SQLITE_OPEN_NO_MUTEX` and `SQLITE_OPEN_FULL_MUTEX` documentation (project documentation, no individual speaker), and in issues `#188` and `#342` by `gwenn` (`COLLABORATOR`) and `jgallagher` (`CONTRIBUTOR`; listed in `rusqlite` `0.0.1` `Cargo.toml` `authors`):

Source: https://github.com/rusqlite/rusqlite/blob/v0.43.0/src/lib.rs
>         /// This is used by default, as proper `Send`/`Sync` usage (in
>         /// particular, the fact that [`Connection`] does not implement `Sync`)
>         /// ensures thread-safety without the need to perform locking around all
>         /// calls.

Source: https://github.com/rusqlite/rusqlite/blob/v0.43.0/src/lib.rs
>         /// This is both because of the additional per-connection state stored
>         /// by `rusqlite` (for example, the prepared statement cache), and
>         /// because not all of SQLites functions are fully thread safe, even in
>         /// serialized/`SQLITE_OPEN_FULLMUTEX` mode.

Source: https://github.com/rusqlite/rusqlite/issues/188#issuecomment-260733417
> Currently,
> the Rust type system ensures that one `rusqlite::Connection` can be used by only one thread at the same time because it is not `Sync`ed.
> But `rusqlite::Connection` is `Send`able so rusqlite must ensure that the SQLite library is thread-safe (i.e. not in single-thread mode).

Source: https://github.com/rusqlite/rusqlite/issues/188#issuecomment-269851172
> One of the main goals of rusqlite is that the library takes care of this kind of concern for you, and the compiler refuses to allow you to do things that might be unsafe (such as both the `lazy_static` and the attempt to share a connection between threads).

Source: https://github.com/rusqlite/rusqlite/issues/342#issuecomment-592624109
> `rusqlite` is designed such as `Connection` are not `Sync`.
> Based on Rust guarantees, the `sqlite3` handle can be set to `multi-thread` mode (instead of `serialized` mode).
> It seems wise because some API are not threadsafe even in `serialized` mode:
> - https://sqlite.org/c3ref/errcode.html
> - https://sqlite.org/c3ref/last_insert_rowid.html
> - https://sqlite.org/c3ref/changes.html

Source: https://github.com/rusqlite/rusqlite/issues/342#issuecomment-2812206895
> Here are other API not threadsafe:
> https://sqlite.org/c3ref/column_database_name.html

- **Why `&mut self` for `transaction`:** Stated in `src/transaction.rs` (project documentation, no individual speaker):

Source: https://github.com/rusqlite/rusqlite/blob/v0.43.0/src/transaction.rs
>     /// Attempt to open a nested transaction will result in a SQLite error.
>     /// `Connection::transaction` prevents this at compile time by taking `&mut
>     /// self`, but `Connection::unchecked_transaction()` may be used to defer
>     /// the checking until runtime.

**Inferred.**

Inferred: `execute` and `prepare` take `&self` (backed by `RefCell<InnerConnection>`) rather than `&mut self` so that multiple `Statement<'_>` values can borrow `&Connection` simultaneously on the same thread, and so single-threaded callers can wrap a `Connection` in `Rc<Connection>` (as shown in `unchecked_transaction`'s own doc example). Because `Connection` is `Send + !Sync`, an owned `Connection` can be moved across threads (e.g., into `spawn_blocking` or inside a `Mutex<Connection>`), while `&Connection` cannot be sent across threads or held across `.await` in a `Send` future.

**No stated rationale found.**

For why `execute` and `prepare` take `&self` instead of `&mut self`: checked `src/lib.rs`, `src/transaction.rs`, and `#188`/`#342`; no explicit author statement found in those files.

**Constraints.**

- Wraps C SQLite (`sqlite3*`) opened in multi-thread mode (`SQLITE_OPEN_NOMUTEX`) by default, avoiding per-call C mutex overhead because Rust's `!Sync` prevents concurrent multi-thread access.
- Synchronous C API; not designed for direct async polling without `spawn_blocking` or a dedicated thread.
- Multiple threads needing database access either open one `Connection` per thread or wrap a `Connection` in a `Mutex` (stated in `src/lib.rs` lines 1305–1307).

**Costs and dissent.**

- Issues `#188` and `#342` (both still open) collect recurring user requests to make `Connection` `Sync` (for `lazy_static!`, `RwLock`, or sharing across async tasks). `gwenn` (`COLLABORATOR`) consistently rejected `Sync` because SQLite's `SQLITE_OPEN_FULLMUTEX` still leaves per-connection APIs (`errcode`, `last_insert_rowid`, `changes`, column metadata) and `rusqlite`'s own statement cache unsafe to share concurrently.
- Users also reported friction in `#188` with `Send + !Sync` in async code (holding `&Connection` across `.await` fails `Send` bounds, requiring `Mutex<Connection>` or keeping the owned `Connection` inside a `spawn_blocking` closure).
- Comparable that chose otherwise: `sqlx::Pool` (`Send + Sync + Clone`, research 22 A7) provides a shared pool handle and checks out `&mut self` `Connection`s per task; `rusqlite` itself recommends one `Connection` per thread or `Mutex<Connection>`.

**Unverified.**

- Whether `rusqlite` has an older issue/commit explaining `&self` on `execute`/`prepare` (git history was not searched).

### A3. `prometheus` Rust client's local metrics (`prometheus` `v0.14.0`)

Research 22 ("Leads not examined") flagged `tikv/rust-prometheus`'s `local()` metrics as a single-threaded unsync counter API. Read 2026-12-06 (UTC).

**What it does.**

`GenericCounter::local(&self)` returns a `GenericLocalCounter<P>` (aliased as `LocalCounter` for `f64` and `LocalIntCounter` for `u64`), and `Histogram::local(&self)` returns a `LocalHistogram`:

Source: https://github.com/tikv/rust-prometheus/blob/v0.14.0/src/lib.rs
> pub mod local {
>     /*!
>
>     Unsync local metrics, provides better performance.
>
>     */

Source: https://github.com/tikv/rust-prometheus/blob/v0.14.0/src/counter.rs
>     /// Return a [`GenericLocalCounter`] for single thread usage.
>     pub fn local(&self) -> GenericLocalCounter<P> {
>         GenericLocalCounter::new(self.clone())
>     }

Source: https://github.com/tikv/rust-prometheus/blob/v0.14.0/src/counter.rs
> pub struct GenericLocalCounter<P: Atomic> {
>     counter: GenericCounter<P>,
>     val: RefCell<P::T>,
> }

**Lead correction:** Both `GenericLocalCounter` and `LocalHistogram` are **`Send` and `!Sync`**, not `!Send + !Sync`. Because `GenericCounter<P>` is `Send + Sync` and `RefCell` is `Send + !Sync`, the auto traits are `Send` and `!Sync` (confirmed on docs.rs at `0.14.0`):

Source: https://docs.rs/prometheus/0.14.0/prometheus/core/struct.GenericLocalCounter.html
> impl<P> !Sync for GenericLocalCounter<P>
> §
> impl<P> Send for GenericLocalCounter<P>
> where
>     GenericCounter<P>: Send,
>     RefCell<<P as Atomic>::T>: Send,

Source: https://docs.rs/prometheus/0.14.0/prometheus/local/struct.LocalHistogram.html
> impl !Sync for LocalHistogram
> §
> impl Send for LocalHistogram

Mutation methods (`inc`, `inc_by`, `reset`, `flush`) on `GenericLocalCounter` take `&self` via `RefCell::borrow_mut()`. In contrast, `GenericLocalCounterVec::with_label_values` takes `&mut self` (modifying a `HashMap` without `RefCell`):

Source: https://github.com/tikv/rust-prometheus/blob/v0.14.0/src/counter.rs
>     pub fn inc(&self) {
>         *self.val.borrow_mut() += P::T::from_i64(1);
>     }

Source: https://github.com/tikv/rust-prometheus/blob/v0.14.0/src/counter.rs
>     pub fn with_label_values<'a>(&'a mut self, vals: &[&str]) -> &'a mut GenericLocalCounter<P> {

Flush and drop behaviour differ between local counters and local histograms:
- `LocalHistogram` implements `Drop` to flush accumulated samples automatically when dropped:

Source: https://github.com/tikv/rust-prometheus/blob/v0.14.0/src/histogram.rs
> impl Drop for LocalHistogram {
>     fn drop(&mut self) {
>         self.flush()
>     }
> }

- `GenericLocalCounter` has **no `Drop` implementation** in `src/counter.rs` at `v0.14.0`; callers must call `flush(&self)` explicitly (or use `AFLocalCounter` in `src/auto_flush.rs`, which accesses a `thread_local!` `LocalKey<T>` via `.with(...)` and invokes `MayFlush::may_flush()` on each update, flushing when `flush_interval_millis` has elapsed):

Source: https://github.com/tikv/rust-prometheus/blob/v0.14.0/src/auto_flush.rs
>     pub fn inc(&self) {
>         self.get_root_metric().with(|m| {
>             let counter = self.get_counter(m);
>             counter.inc();
>             m.may_flush();
>         })
>     }

`AFLocalCounter<T, V, D>` itself implements `Send` when `D: Send` and `T: Send, V: Send`, and `Sync` when `D: Sync` and `T: Send, V: Send` (because `_p: PhantomData<(Mutex<T>, Mutex<V>)>` wraps `T` and `V` in `parking_lot::Mutex`, which requires only `Send`—not `Sync`—on its inner types; verified on docs.rs at `0.14.0`):

Source: https://docs.rs/prometheus/0.14.0/prometheus/local/struct.AFLocalCounter.html
> impl<T, V, D> Send for AFLocalCounter<T, V, D>
> where
>     D: Send,
>     PhantomData<(Mutex<RawMutex, T>, Mutex<RawMutex, V>)>: Send,

Source: https://docs.rs/prometheus/0.14.0/prometheus/local/struct.AFLocalCounter.html
> impl<T, V, D> Sync for AFLocalCounter<T, V, D>
> where
>     D: Sync,
>     PhantomData<(Mutex<RawMutex, T>, Mutex<RawMutex, V>)>: Sync,

**The stated why.**

- **Why unsync local metrics exist:** Stated in `src/lib.rs` (project documentation, no individual speaker) and in `tikv/rust-prometheus#102` by `siddontang` (`v0.14.0` `Cargo.toml` author; GitHub `CONTRIBUTOR`) and `breezewish` (`MEMBER`):

Source: https://github.com/tikv/rust-prometheus/issues/102
> Now using metrics across multi threads has a low performance, so we have to use local metric and then flush to the global metric sometimes, it is not convenient, maybe we can use core-local metrics, But I don't know whether it is easy to do or not.

Source: https://github.com/tikv/rust-prometheus/issues/102#issuecomment-696497013
> This kind of thread local metric avoids frequently updating a global shared memory, i.e. reduces contention to improve performance. It is mostly useful if you update your metrics very frequently in multiple threads (e.g. 1000 times per sec, updated by multiple worker threads).

- **Why `GenericLocalCounter` switched from `&mut self` to `&self` (interior mutability via `RefCell`):** Stated in PR `#251` by `breezewish` (MEMBER):

Source: https://github.com/tikv/rust-prometheus/pull/251
> When local metrics are used in thread local environments, it would be better to provide immutable interfaces, so that there is no need to wrap local metrics with a `RefCell`.
>
> `LocalHistogram` is already immutable, so this PR makes `Local(Int)Counter` immutable.

- **Why `LocalHistogram` was made `Send` (removing `Rc` around `RefCell`):** Stated in PR `#116` (`2017-10-11`, `"histogram: remove Rc in LocalHistogram"`) by `nolouch` (`CONTRIBUTOR`, reviewed by `Cargo.toml` author `siddontang` and approved by `overvenus`, `MEMBER`):

Source: https://github.com/tikv/rust-prometheus/pull/116
> We need LocalHistgram impl Send.remove the unnecessary Rc wrap.

**Inferred.**

Inferred: while PR `#116` shows `Send` was explicitly sought on `LocalHistogram` by removing `Rc`, no equivalent statement was found for `GenericLocalCounter`, which is `Send + !Sync` through wrapping `RefCell<P::T>`. This permits moving a local metric into a worker thread or `tokio::spawn` task (unique ownership) while preventing concurrent sharing of `&LocalCounter` / `&LocalHistogram` across threads. Because `GenericLocalCounter` has no `Drop` impl, dropping an unflushed `GenericLocalCounter` loses its buffered delta.

**No stated rationale found.**

- For why `GenericLocalCounter` specifically is `Send` rather than `!Send` (beyond sibling `LocalHistogram`'s PR `#116` removing `Rc` so it implements `Send`): checked `src/counter.rs`, `src/lib.rs`, and PR `#251`; no separate statement found.
- For why `LocalHistogram` flushes on `Drop` while `GenericLocalCounter` does not implement `Drop`: checked `src/counter.rs`, `src/histogram.rs`, and the issue tracker search for `LocalCounter`/`LocalHistogram` drop; no stated rationale found.

**Constraints.**

- Built for high-frequency metric increments in TiKV where atomic contention on a global `Counter` degrades throughput.
- Global scrapes (`gather()` / push) read only the shared atomic `Counter`; local counts are invisible until `flush()` (or `auto_flush` timer expiry).
- Thread-local auto-flush (`AFLocalCounter`) hides the `!Sync` handle behind `std::thread::LocalKey::with`, making the outer `AFLocalCounter` facade `Send + Sync` (when `D` is `Send`/`Sync` and `T`, `V` are `Send`, verified on docs.rs at `0.14.0`) and usable from any thread without passing a local handle explicitly.

**Costs and dissent.**

- Manual flushing is inconvenient: `siddontang` noted in `#102` ("we have to use local metric and then flush to the global metric sometimes, it is not convenient") and opened `#102` (still open) to explore core-local metrics.
- Auto-flushing (`AFLocalCounter` + `MayFlush::try_flush`) adds a timestamp check on every update and only flushes when an update arrives after the interval (`breezewish`, `#102#issuecomment-696497013`), so an idle thread's last buffered counts stay unflushed until another update happens.
- Comparable that chose otherwise: `prometheus`'s own default `Counter` / `IntCounter` (`Send + Sync`, atomic updates on every `inc()`) pays per-update atomic overhead to avoid local handles and manual flushing altogether.

**Unverified.**

None.

### A4. Async runtime costs of `!Send`, `!Sync`, closure scopes, and `&mut self` (`tokio` 1.54.1; `tokio-rs/website` `71cdb38`; `axum` 0.8.9; `actix-rt` 2.16.0; `monoio` 0.2.4; `glommio` 0.9.0 (`8434815`); Without Boats 2023-04-08)

Cross-reference: research 22 A4 already established that `tokio::spawn` requires `F: Future + Send + 'static`, that `spawn_local` drops `Send` while keeping `'static`, and that `tokio::task_local!` uses a scoped future rather than a guard; research 22 A2, A3, and A5 covered `tracing`'s `EnteredSpan`, Clippy's `await_holding_*` lints, and OpenTelemetry Rust's `!Send` `ContextGuard`; research 22 C3 covered `std::thread::scope`, RFC 3151, and RFC 1066 (`mem::forget`). This section covers the concrete async-ecosystem costs of `!Send` / `!Sync`, closure scopes in async Rust, and thread-per-core runtimes that chose `!Send`. Read 2026-12-06 (UTC).

**What it does.**

1. **Holding a `!Send` value (or `&T` where `T: !Sync`) across `.await` infects the enclosing future.**
   In Tokio's tutorial (`spawning.md` and `shared-state.md`), any variable live across an `.await` becomes part of the compiler-generated future state machine; if that variable is `!Send` (such as `Rc`, a `!Send` guard, or `&T` for `T: !Sync`), the entire `async fn` / `async` block becomes `!Send` and fails to compile with `tokio::spawn`:

Source: https://github.com/tokio-rs/website/blob/71cdb3858fbb943843e8cf0e8baf547fe22180f7/content/tokio/tutorial/spawning.md
> Tasks are `Send` when **all** data that is held **across** `.await` calls is
> `Send`. This is a bit subtle. When `.await` is called, the task yields back to
> the scheduler. The next time the task is executed, it resumes from the point it
> last yielded. To make this work, all state that is used **after** `.await` must
> be saved by the task. If this state is `Send`, i.e. can be moved across threads,
> then the task itself can be moved across threads. Conversely, if the state is not
> `Send`, then neither is the task.

Source: https://github.com/tokio-rs/website/blob/71cdb3858fbb943843e8cf0e8baf547fe22180f7/content/tokio/tutorial/shared-state.md
> that you cannot hold a `MutexGuard` across an `.await`. If you don't, you will
> either have compiler errors (in case of non-Send guards) or your code will
> deadlock (in case of Send guards).

   Work-stealing web frameworks enforce the same `Send` bound on every handler future. In `axum` `0.8.9`, `Handler` requires `Fut: Future<Output = Res> + Send` (and `type Future: Future<Output = Response> + Send + 'static`), and `axum` ships `#[axum::debug_handler]` specifically because trait-bound errors on non-`Handler` async functions are otherwise opaque:

Source: https://github.com/tokio-rs/axum/blob/axum-v0.8.9/axum/src/handler/mod.rs
> pub trait Handler<T, S>: Clone + Send + Sync + Sized + 'static {
>     /// The type of future calling this handler returns.
>     type Future: Future<Output = Response> + Send + 'static;

Source: https://github.com/tokio-rs/axum/blob/axum-v0.8.9/axum/src/handler/mod.rs
>     Fut: Future<Output = Res> + Send,

2. **Running `!Send` futures in Tokio: `LocalSet` and `LocalRuntime`.**
   Using `LocalSet` restricts where the set can be driven — it cannot be awaited or run inside a `tokio::spawn` task, forcing callers inside a multi-threaded Tokio app to spawn a dedicated OS thread and talk to it over an `mpsc` channel:

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/task/local.rs
>     /// The two methods mentioned above cannot be used inside `tokio::spawn`, so
>     /// to spawn `!Send` futures from inside `tokio::spawn`, we need to do
>     /// something else. The solution is to create the `LocalSet` somewhere else,
>     /// and communicate with it using an [`mpsc`] channel.

   Tokio `1.54.1` also provides the stabilized `tokio::runtime::LocalRuntime` (itself `!Send + !Sync` via `PhantomData<*mut u8>`), which runs `!Send` tasks directly via `spawn_local` without `LocalSet`, but only supports a single-threaded `current_thread` scheduler (no multi-thread work-stealing):

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/runtime/local_runtime/runtime.rs
> /// This runtime is capable of driving tasks which are not `Send + Sync` without the use of a
> /// `LocalSet`, and thus supports `spawn_local` without the need for a `LocalSet` context.
> ///
> /// This runtime cannot be moved between threads or driven from different threads.

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/runtime/local_runtime/runtime.rs
> /// Currently, this runtime supports one flavor, which is internally identical to `current_thread`,
> /// save for the aforementioned differences related to `spawn_local`.

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/runtime/local_runtime/runtime.rs
>     /// Marker used to make this !Send and !Sync.
>     _phantom: PhantomData<*mut u8>,

3. **Closure scopes and scoped tasks in async Rust.**
   - `tokio::task::JoinSet` aborts remaining tasks on `Drop`, yet both `JoinSet::spawn` (`Send + 'static`) and `JoinSet::spawn_local` (`'static`) still require `'static` futures — they cannot borrow from an enclosing stack frame or closure scope:

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/task/join_set.rs
> /// When the `JoinSet` is dropped, all tasks in the `JoinSet` are immediately aborted.

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/task/join_set.rs
>     pub fn spawn<F>(&mut self, task: F) -> AbortHandle
>     where
>         F: Future<Output = T>,
>         F: Send + 'static,
>         T: Send,

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/task/join_set.rs
>     pub fn spawn_local<F>(&mut self, task: F) -> AbortHandle
>     where
>         F: Future<Output = T>,
>         F: 'static,

   - `tokio::join!` allows branches to borrow non-`'static` local data across `.await`, because all branches are multiplexed on the *same* task (concurrent, not parallel):

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/macros/join.rs
>         /// The `join!` macro takes a list of async expressions and evaluates them
>         /// concurrently on the same task. Each async expression evaluates to a future
>         /// and the futures from each expression are multiplexed on the current task.

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/macros/join.rs
>         /// By running all async expressions on the current task, the expressions are
>         /// able to run **concurrently** but not in **parallel**.

   - There is no stdlib or Tokio async equivalent to `std::thread::scope` (leaving RFC 3151's open async question unresolved in Tokio `1.54.1`).

4. **Comparables that chose otherwise (thread-per-core `!Send` async runtimes).**
   - **`actix-rt` `2.16.0`:** Wraps Tokio's `current_thread` runtime and a `LocalSet`, exposing `Runtime::spawn` with no `Send` bound (`F: Future + 'static`):

Source: https://github.com/actix/actix-net/blob/actix-rt-v2.16.0/actix-rt/src/runtime.rs
> /// All spawned futures will be executed on the current thread. Therefore, there is no `Send` bound
> /// on submitted futures.

Source: https://github.com/actix/actix-net/blob/actix-rt-v2.16.0/actix-rt/src/runtime.rs
>     pub fn spawn<F>(&self, future: F) -> JoinHandle<F::Output>
>     where
>         F: Future + 'static,
>     {
>         self.local.spawn_local(future)
>     }

   - **`monoio` `0.2.4`:** A pure thread-per-core `io_uring`/epoll/kqueue runtime where tasks do not require `Send` or `Sync`.
   - **`glommio` `0.9.0` (`master` `8434815`):** A Linux `io_uring` cooperative thread-per-core runtime with optional CPU pinning, one `LocalExecutor` per thread, and no helper threads.

**The stated why.**

- **Why Tokio added `LocalRuntime` (and the costs of `LocalSet`):** `Darksonn` (MEMBER), in `tokio-rs/tokio#6739`:

Source: https://github.com/tokio-rs/tokio/issues/6739
> Currently, to spawn `!Send` tasks on Tokio you must use a combination of a current-thread runtime and `LocalSet` to make that work. However, tasks on a `LocalSet` are separate from the rest of the runtime in an uncomfortable way. For example:
>
> * Tasks on the `LocalSet` can `tokio::spawn` to get onto the runtime, but once you're on the runtime, you can no longer `spawn_local` to get back into the `LocalSet`.
> * From the runtime's perspective, all of the tasks in the `LocalSet` behave like a single task using `FuturesUnordered`, so various runtime options such as [`event_interval`](https://docs.rs/tokio/latest/tokio/runtime/struct.Builder.html#method.event_interval) behave in a very surprising way by counting many tasks at once.
> * After discussions with Deno, the `LocalSet` has been shown to involve considerable performance overhead compared to unsafely spawning the `!Send` tasks onto a current-thread runtime.

- **Why async scoped tasks (async closure scopes spawning child tasks that borrow from the scope) are unsound in Rust today:** `Darksonn` (MEMBER), in `tokio-rs/tokio#3162`:

Source: https://github.com/tokio-rs/tokio/issues/3162#issuecomment-745218533
> Sorry, scoped tasks cannot rely on `Drop` because you can use `mem::forget` to skip running the destructor. There is no way to write a scoped task API that can be used from async code. The only scoped async API you _can_ write that is also safe is one that allows you to spawn scoped async tasks _from non-async code_. Creating the scope in async code is fundamentally not possible.

Source: https://github.com/tokio-rs/tokio/issues/3162#issuecomment-1695228078
> Either the scope function is not async, in which case it will [block the thread](https://ryhl.io/blog/async-what-is-blocking/), or the scope function is async, in which case it will be subject to the `mem::forget` issue and be unsound.
>
> Neither is really an acceptable solution in async code.

Source: https://github.com/tokio-rs/tokio/issues/3162#issuecomment-1695254210
> Let's say that you call `scope`, which borrows from a local variable called `data`. If the `scope` function is async, then it returns a future. You can poll that future once, which ensures that the background task is spawned. Then you can `mem::forget` the future returned by `scope`. Once its been forgotten, you can destroy `data`. However, the background task is still running, and if it tries to touch `data`, that's a use-after-free.

- **The general structural reason ("The Scoped Task trilemma"):** Without Boats (author of Rust's `async`/`await` RFCs and former Rust language/library team member; writing in a personal blog post, 2023-04-08):

Source: https://without.boats/blog/the-scoped-task-trilemma/
> Any sound API can
> only provide at most two of the following three desirable properties:
>
> Concurrency: Child tasks proceed concurrently with the parent.
>
> Parallelizability: Child tasks can be made to proceed in parallel with the parent.
>
> Borrowing: Child tasks can borrow data from the parent without synchronization.

Source: https://without.boats/blog/the-scoped-task-trilemma/
> These APIs allow the child task(s) to proceed independently with the parent task while borrowing
> from it. The work inside the child task can be executed on another thread while borrowing from the
> parent context. But what you lose is the ability to run code concurrently between the parent scope
> and the child scope - the parent cannot execute code from outside of the scope while this work is
> going on (and so its thread must either be put to work running the child tasks or block).

- **Why thread-per-core `!Send` runtimes chose otherwise:**
  - `actix-rt` (`actix-rt/src/lib.rs`, project documentation, no individual speaker):

Source: https://github.com/actix/actix-net/blob/actix-rt-v2.16.0/actix-rt/src/lib.rs
> //! In most parts of the the Actix ecosystem, it has been chosen to use !Send futures. For this
> //! reason, a single-threaded runtime is appropriate since it is guaranteed that futures will not
> //! be moved between threads. This can result in small performance improvements over cases where
> //! atomics would otherwise be needed.
> //!
> //! To achieve similar performance to multi-threaded, work-stealing runtimes, applications
> //! using `actix-rt` will create multiple, mostly disconnected, single-threaded runtimes.
> //! This approach has good performance characteristics for workloads where the majority of tasks
> //! have similar runtime expense.

  - `monoio` (`README.md`, project documentation, no individual speaker):

Source: https://github.com/bytedance/monoio/blob/0.2.4/README.md
> Moreover, Monoio is designed with a thread-per-core model in mind. Users do not need to worry about tasks being `Send` or `Sync`, as thread local storage can be used safely. In other words, the data does not escape the thread on await points, unlike on work-stealing runtimes such as Tokio. This is because for some use cases, specifically those targeted by this runtime, it is not necessary to make task schedulable between threads. For example, if we were to write a load balancer like NGINX, we would write it in a thread-per-core way. The thread local data does not need to be shared between threads, so the `Sync` and `Send` do not need to be implemented in the first place.

  - `glommio` (`glommio/src/lib.rs`, project documentation, no individual speaker):

Source: https://github.com/DataDog/glommio/blob/8434815962ce0bc161ace1967137213dc2334e4b/glommio/src/lib.rs
> //! Although pinned threads are not required for use of glommio, by creating N
> //! executors and binding each to a specific CPU one can use this crate to
> //! implement a thread-per-core system where context switches essentially never
> //! happen, allowing much higher efficiency.

**Inferred.**

Inferred: the async costs differ sharply across the four Rust handle designs:

1. **`!Send` handle:** Cannot be held across `.await` in `tokio::spawn` or `axum` handlers at all. Callers on a work-stealing runtime must either drop the handle before every `.await` (splitting one logical unit of work into many short handle lifetimes) or switch the runtime to `LocalSet` / `LocalRuntime` / `actix-rt` / `monoio` / `glommio` (losing work-stealing).
2. **`Send + !Sync` handle (like `rusqlite::Connection` or `prometheus::LocalCounter`):** An *owned* handle (or `&mut Handle`) *can* be held across `.await` inside a single `tokio::spawn` task or `axum` handler, because `Handle: Send` and `&mut Handle: Send`. Only a shared borrow `&Handle` is `!Send` (so `&Handle` cannot be held across `.await` in a `Send` future, nor shared across `tokio::spawn` via `Arc`).
3. **`&mut self` methods on a `Send` handle (like `sqlx::Connection`):** Works across `.await` inside one `tokio::spawn` task, and prevents two branches of `tokio::join!` on that same task from calling write methods concurrently (whereas `&self` on a `Send + !Sync` handle fails to compile if two `join!` branches capture `&Handle` inside a `Send` `tokio::spawn` task — because `join!` holds the `!Send` branch futures across `.await` — and permits concurrent `join!` sharing only in a `!Send` task such as `block_on` or `spawn_local`; `&mut self` blocks concurrent `join!` branches in both `Send` and `!Send` tasks).
4. **Closure scope (`with_handle(|h| ...)`):**
   - A *sync* closure (`FnOnce(&Handle)` or `FnOnce(&mut Handle)`) cannot `.await` inside the scope.
   - An *async* closure / combinator (`async fn with_handle<F>(..., f: F)`) that lends `&Handle` or `&mut Handle` to a single inner future *without* spawning parallel child tasks avoids the scoped-task use-after-free (the inner future cannot pass `&Handle` to `tokio::spawn` or `JoinSet::spawn` because of `'static`), and if `Handle` is `Send` (for `&mut Handle`) or `Send + Sync` (for `&Handle`, because the outer async state machine owns `Handle` across `.await` as well as lending `&Handle` to the inner future) the outer future remains `Send`; a `!Send + Sync` handle makes the outer future `!Send`. However, because any Rust `Future` can be dropped (cancelled by `select!`, timeouts, or `JoinHandle::abort`) or leaked (`mem::forget`) before returning `Poll::Ready`, post-await code after `f(&mut handle).await` is not guaranteed to run; cleanup must live in `Drop` (which runs on cancellation/drop, though not on `mem::forget`, per RFC 1066).

**No stated rationale found.**

For why `axum`'s `Handler` requires `Fut: Send` rather than offering a `!Send` variant: `axum/src/handler/mod.rs` and `axum-macros/src/lib.rs` at `axum-v0.8.9` state the bound without a rationale comment (Axum issues for `!Send` handlers were not read in full).

**Constraints.**

- Work-stealing runtimes (`tokio` multi-thread, `axum`/`tower`) assume tasks may migrate between worker threads at any `.await`, making `Send` pervasive in the Rust async ecosystem.
- Rust's `Future` model permits dropping a future at any `.await` (cancellation) and leaking any value without running `Drop` (`mem::forget`, RFC 1066).
- Thread-per-core runtimes (`monoio`, `glommio`) carry additional platform constraints (`glommio` is Linux-only with `io_uring` >= 5.8 and `memlock` rlimit; `monoio` supports Linux `io_uring`/epoll and macOS kqueue, with experimental Windows support, and custom IO traits).

**Costs and dissent.**

- **Costs of thread-per-core `!Send` runtimes** (stated by their own authors):
  - `actix-rt` (`actix-rt/src/lib.rs`):

Source: https://github.com/actix/actix-net/blob/actix-rt-v2.16.0/actix-rt/src/lib.rs
> //! The disadvantage is that idle threads will not steal work from very busy, stuck or otherwise
> //! backlogged threads. Tasks that are disproportionately expensive should be offloaded to the
> //! blocking task thread-pool using [`task::spawn_blocking`].

  - `monoio` (`README.md`):

Source: https://github.com/bytedance/monoio/blob/0.2.4/README.md
> 2. Monoio can not solve all problems. If the workload is very unbalanced, it may cause performance degradation than Tokio since CPU cores may not be fully utilized.

  - `monoio` (`docs/en/comparing-with-others.md`, authored by `ihciah`):

Source: https://github.com/bytedance/monoio/blob/0.2.4/docs/en/comparing-with-others.md
> Although we are superior to other runtimes in terms of benchmark data, this does not mean that others are "bad" design. It is just the difference in trade-offs brought about by different target scenarios.

- **Dissent on Rust's `mem::forget` / async scope limitation:** In `tokio#3162` and Without Boats's post, users and library authors repeatedly asked for non-`'static` async scopes or non-leakable (`!Leak`) types; Without Boats notes that changing Rust's leaking rule would carry "enormous and disruptive" backwards-compatibility problems, and Tokio closed `#3162` without adding an async scope API.

**Unverified.**

- Whether `axum` has an official issue comment stating why `Handler` requires `Send` (not fetched).
- Whether `glommio`'s `LocalExecutor` API docs give additional rationale for `!Send` beyond `glommio/src/lib.rs` (only `README.md` and `glommio/src/lib.rs` were read).

### A5. Rust use-after-close: compile-time prevention vs runtime closed state (`rusqlite` 0.43.0; `std` 1.100.1; `sqlx` 0.9.1; `tokio` 1.54.1; `opentelemetry-rust` `opentelemetry-0.33.1`)

How Rust libraries prevent or answer calls after a handle or resource is closed — bearing on open question 37 ("and what does the Rust client do?"). Read 2026-12-06 (UTC).

**What it does.**

Rust libraries fall into four distinct patterns:

1. **Consuming `self` by value (`fn close(self)`) and/or `Drop` — use-after-close is impossible at compile time.**
   - `rusqlite::Connection::close(self)` moves the connection out of the caller's scope; on error it hands `(Self, Error)` back so the caller may retry:

Source: https://github.com/rusqlite/rusqlite/blob/v0.43.0/src/lib.rs
>     /// Close the SQLite connection.
>     ///
>     /// This is functionally equivalent to the `Drop` implementation for
>     /// `Connection` except that on failure, it returns an error and the
>     /// connection itself (presumably so closing can be attempted again).
>     ///
>     /// # Failure
>     ///
>     /// Will return `Err` if the underlying SQLite call fails.
>     #[cfg_attr(
>         all(feature = "cache", target_pointer_width = "64"),
>         expect(clippy::result_large_err)
>     )]
>     #[inline]
>     pub fn close(self) -> Result<(), (Self, Error)> {

   - `std::fs::File` has no `close` method at all and relies solely on `Drop` (once dropped or moved out of scope, the binding cannot be used):

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/fs.rs
> /// Files are automatically closed when they go out of scope.  Errors detected
> /// on closing are ignored by the implementation of `Drop`.  Use the method
> /// [`sync_all`] if these errors must be manually handled.

2. **Closure-scope borrowing (`&'scope Handle`) — use-after-scope is impossible at compile time.**
   - `std::thread::LocalKey::with` (A1) and `std::thread::scope` (research 22 C3, RFC 3151) hand the caller a reference bounded by the closure's lifetime; the borrow checker refuses any use after the closure returns.

3. **Runtime closed state returning `Err(...)` — used when multiple handles share the resource or another side can close it.**
   - `sqlx::Pool` (`sqlx` 0.9.1, cross-ref research 22 A7) is `Clone + Send + Sync`; `Pool::close(&self)` takes `&self` (so other clones may remain live), and subsequent operations return `Err(Error::PoolClosed)`:

Source: https://github.com/launchbadge/sqlx/blob/v0.9.1/sqlx-core/src/pool/mod.rs
>     /// Upon calling this method, any currently waiting or subsequent calls to [`Pool::acquire`] and
>     /// the like will immediately return [`Error::PoolClosed`] and no new connections will be opened.

Source: https://github.com/launchbadge/sqlx/blob/v0.9.1/sqlx-core/src/pool/mod.rs
>     /// Waiting for connections to be gracefully closed is optional, but will allow the database
>     /// server to clean up the resources sooner rather than later. This is especially important
>     /// for tests that create a new pool every time, otherwise you may see errors about connection
>     /// limits being exhausted even when running tests in a single thread.
>     ///
>     /// If the returned `Future` is not run to completion, any remaining connections will be dropped
>     /// when the last handle for the given pool instance is dropped, which could happen in a task
>     /// spawned by `Pool` internally and so may be unpredictable otherwise.
>     ///
>     /// `.close()` may be safely called and `.await`ed on multiple handles concurrently.

Source: https://github.com/launchbadge/sqlx/blob/v0.9.1/sqlx-core/src/pool/mod.rs
>     pub fn close(&self) -> impl Future<Output = ()> + '_ {

   - `std::sync::mpsc::Sender::send(&self, t)` and `tokio::sync::mpsc` (`Receiver::close` / dropping `Receiver`): when the receiving end closes, live `Sender` handles remain valid Rust values and return `Err(SendError(t))` on subsequent sends:

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/sync/mpsc.rs
>     /// // This send will fail because the receiver is gone
>     /// drop(rx);
>     /// assert_eq!(tx.send(1).unwrap_err().0, 1);

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/sync/mpsc/mod.rs
> //! If the [`Receiver`] handle is dropped, then messages can no longer
> //! be read out of the channel. In this case, all further attempts to send will
> //! result in an error.

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/sync/mpsc/mod.rs
> //! shutdown. To do this, the receiver first calls `close`, which will prevent
> //! any further messages to be sent into the channel. Then, the receiver
> //! consumes the channel to completion, at which point the receiver can be
> //! dropped.

4. **Non-consuming `&mut self` close with silent `()` no-op after close — used by uniquely owned telemetry handles whose writes return `()` and whose metadata stays readable after end.**
   - `opentelemetry_sdk::trace::Span` (`opentelemetry-rust` `opentelemetry-0.33.1`) is uniquely owned (`!Clone`), ends on `Drop` as well as on explicit `end(&mut self)`, and holds `data: Option<SpanData>`. Calling `end(&mut self)` takes `self.data.take()` and exports the span; every subsequent mutator (`set_attribute`, `add_event_with_timestamp`, `set_status`, `update_name`, `add_link`) returns `()` and routes through `self.with_data(|data| ...)` (`self.data.as_mut().map(f)`), silently doing nothing — logging nothing and counting nothing — while `span_context(&self)` remains readable after `end(&mut self)` (contrasting with `opentelemetry-python` C4a, which logs `WARNING`):

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry/src/trace/span.rs
>     /// Signals that the operation described by this span has now ended.
>     fn end(&mut self) {
>         self.end_with_timestamp(crate::time::now());
>     }
>
>     /// Signals that the operation described by this span ended at the given time.
>     fn end_with_timestamp(&mut self, timestamp: SystemTime);

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry-sdk/src/trace/span.rs
> //! The `Span`'s start and end timestamps reflect the elapsed real time of the operation. A `Span`'s
> //! start time is set to the current time on span creation. After the `Span` is created, it
> //! is possible to change its name, set its `Attributes`, and add `Links` and `Events`.
> //! These cannot be changed after the `Span`'s end time has been set.

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry-sdk/src/trace/span.rs
> pub struct Span {
>     span_context: SpanContext,
>     data: Option<SpanData>,
>     tracer: crate::trace::SdkTracer,
>     span_limits: SpanLimits,
> }

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry-sdk/src/trace/span.rs
>     /// Operate on a mutable reference to span data
>     fn with_data<T, F>(&mut self, f: F) -> Option<T>
>     where
>         F: FnOnce(&mut SpanData) -> T,
>     {
>         self.data.as_mut().map(f)
>     }

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry-sdk/src/trace/span.rs
>     fn ensure_ended_and_exported(&mut self, timestamp: Option<SystemTime>) {
>         // skip if data has already been exported
>         let mut data = match self.data.take() {
>             Some(data) => data,
>             None => return,
>         };

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry-sdk/src/trace/span.rs
>     #[test]
>     fn allows_to_get_span_context_after_end() {
>         let mut span = create_span();
>         span.end();
>         assert_eq!(span.span_context(), &SpanContext::empty_context());
>     }

**The stated why.**

- For `rusqlite::Connection::close(self)`: `src/lib.rs` states the reason for the explicit `close(self)` alongside `Drop` — `Drop` cannot return an error, whereas `close(self)` returns `Result<(), (Self, Error)>` so closing errors can be observed and retried while still consuming `self` on success.
- For `tokio::sync::mpsc::Receiver::close`: `tokio/src/sync/mpsc/mod.rs` states it enables a "clean shutdown" where the receiver stops new sends and drains already-buffered messages before dropping.
- For `sqlx::Pool::close(&self)`: `sqlx-core/src/pool/mod.rs` (quoted above) states that waiting for connections to close gracefully avoids exhausting database connection limits (especially in tests) and that `.close()` may be called concurrently on multiple clones of the pool.

**Inferred.**

Inferred: in Rust, a handle that is uniquely owned (not `Clone`) and closed only by its own caller prevents use-after-close at compile time through move semantics (`close(self)` and/or `Drop`) or through a closure scope (`&Handle` / `&mut Handle`), with zero runtime closed-state check needed. A runtime closed state arises either when another handle or peer can outlive the close event (shared/cloneable handles like `sqlx::Pool`, a detached peer like `mpsc::Sender` after `Receiver` closes) or when a uniquely owned handle intentionally takes non-consuming `&mut self` / `&self` to close so callers can still inspect post-close metadata (like `opentelemetry_sdk::trace::Span::span_context()`) or call `()`-returning no-op mutators. (Separately, in `docs/specs/transect-client.allium`, run shutdown leaves `handle.status = open` and is governed by `DiscardWriteWithoutRun` / `DiscardWriteWhileClosing`, distinct from `DiscardWriteThroughClosedHandle`.)

**No stated rationale found.**

- For why `std::fs::File` has no `close(self)` method: `library/std/src/fs.rs` at `1.100.1` documents `Drop` closing and points to `sync_all`, without stating why no `close(self)` exists (stdlib RFCs/issues on `File::close` were not searched).
- For why `sqlx::Pool::close(&self)` takes `&self` rather than consuming `self`: `sqlx-core/src/pool/mod.rs` at `v0.9.1` documents concurrent `.close()` on multiple clones and graceful shutdown to avoid exhausting connection limits, without explicitly stating why the signature is `&self` over `self`.
- For why `opentelemetry_sdk::trace::Span` ignores post-end calls without logging or counting and why `Span::end` takes `&mut self` instead of consuming `self`: looked in `opentelemetry/src/trace/span.rs` and `opentelemetry-sdk/src/trace/span.rs` at `opentelemetry-0.33.1`, and `open-telemetry/opentelemetry-rust` issues searched for `Span` + `end` (and research 22 C1 likewise found no stated rationale in the OpenTelemetry Trace API specification for ignoring calls after `End` rather than failing them); that `end` takes `&mut self` so `span_context(&self)` remains callable after `end()` (tested by `allows_to_get_span_context_after_end`) and to match the trait-based `Span` API is **Inferred**.

**Constraints.**

- Rust's affine ownership (move semantics) and borrow checker make use-after-close unrepresentable for uniquely owned or scope-borrowed handles, unlike Python where a variable bound by `with open(...) as f:` remains in scope after `__exit__`.
- Because `Drop::drop(&mut self)` cannot return a `Result`, types with fallible close either ignore errors in `Drop` (`std::fs::File`) or add a consuming `close(self) -> Result<...>` (`rusqlite::Connection`).
- `opentelemetry_sdk::trace::Span` follows the telemetry write-never-fails posture (`()`-returning mutators) and exposes read-only post-end `span_context(&self)`, which precludes consuming `self` in `end()`.

**Costs and dissent.**

- Consuming `close(self)` is ergonomic for owned handles, but cannot be called through `&self` or `&mut self` (e.g. a handle stored in a struct field must be wrapped in `Option<Handle>` and `.take()`n to call `close(self)` — Inferred).
- Comparables that chose otherwise: `sqlx::Pool::close(&self)` takes `&self` on a `Clone`, task-shared handle (not consuming `self` because clones remain live is **Inferred**) and returns `Error::PoolClosed` on later calls; `opentelemetry_sdk::trace::Span::end(&mut self)` takes `&mut self` on a uniquely owned `!Clone` handle, leaves `span_context(&self)` readable after `end()` (that this is why `end` does not consume `self` is **Inferred**), and silently no-ops later `()` mutators without logging or counting.

**Unverified.**

- Whether Rust stdlib has a dedicated RFC or tracking issue on `File::close(self)` (not searched).

## B. PyO3: keeping a Python-exposed class to one thread on GIL and free-threaded builds

Research 22 did not survey PyO3. Every source in this section was read on 2026-12-06 (UTC), pinned to `pyo3` `v0.30.1` (the latest stable release on crates.io and the exact version pinned in this repository's `Cargo.lock`).

### B1. PyO3 `#[pyclass]` default threading rules vs `#[pyclass(unsendable)]` on the default (GIL-enabled) build (`pyo3` `v0.30.1`)

**What it does.**

**Default `#[pyclass]` trait bounds and mutability (`v0.30.1`).** On both GIL-enabled and free-threaded builds, the `#[pyclass]` proc macro unconditionally requires the Rust struct to implement both `Send` and `Sync`, unless `unsendable` is specified. In `pyo3-macros-backend/src/pyclass.rs`:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/pyo3-macros-backend/src/pyclass.rs
>         // Classes must implement send / sync, unless `#[pyclass(unsendable)]` is used
>         if attr.options.unsendable.is_none() {
>             let pyo3_path = locate_tokens_at(pyo3_path.to_token_stream(), cls.span());
>             assertions.extend(quote_spanned! { cls.span() => #pyo3_path::impl_::pyclass::assert_pyclass_send_sync::<#cls>(); });
>         };

The compile-time assertion in `src/impl_/pyclass/assertions.rs` enforces `Send + Sync` with no `#[cfg(Py_GIL_DISABLED)]` gate:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/src/impl_/pyclass/assertions.rs
> pub const fn assert_pyclass_send_sync<T>()
> where
>     T: Send + Sync,
> {
> }

In addition to `Send + Sync`, PyO3 `v0.30.1` rejects any `#[pyclass]` struct with lifetime parameters (`pyo3-macros-backend/src/pyclass.rs` lines 275–282, `guide/src/class.md`):

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/guide/src/class.md
> As soon as Rust data is exposed to Python, there is no guarantee that the Rust compiler can make on how long the data will live.
> Python is a reference-counted language and those references can be held for an arbitrarily long time which is untraceable by the Rust compiler.
> The only possible way to express this correctly is to require that any `#[pyclass]` does not borrow data for any lifetime shorter than the `'static` lifetime, i.e. the `#[pyclass]` cannot have any lifetime parameters.

This changed relative to older PyO3 releases: `Send` has been required since PyO3 `0.11.0` (with `unsendable` added in `0.11.1`), and `Sync` has been required since PyO3 `0.23.0` (PR #4566):

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/guide/src/migration.md
> Because `#[pyclass]` structs can be sent between threads by the Python interpreter, they must implement `Send` or declared as `unsendable` (by `#[pyclass(unsendable)]`).
> Note that `unsendable` is added in PyO3 `0.11.1` and `Send` is always required in PyO3 `0.11.0`.

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/CHANGELOG.md
> - The `#[pyclass]` macro now requires a types to be `Sync`. (Except for `#[pyclass(unsendable)]` types). [#4566](https://github.com/PyO3/pyo3/pull/4566)

By default at `v0.30.1`, a `#[pyclass]` is still mutable (`MutableClass`), not `frozen`. PyO3 guards `&self` and `&mut self` borrows with a runtime atomic borrow counter (`BorrowFlag(AtomicUsize)` in `src/pycell/impl_.rs`), raising `RuntimeError: Already borrowed` when overlapping borrows occur rather than locking:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/src/pycell/impl_.rs
> #[derive(Debug)]
> struct BorrowFlag(AtomicUsize);

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/src/pycell.rs
> impl fmt::Display for PyBorrowMutError {
>     fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
>         fmt::Display::fmt("Already borrowed", f)
>     }
> }
>
> impl From<PyBorrowMutError> for PyErr {
>     fn from(other: PyBorrowMutError) -> Self {
>         PyRuntimeError::new_err(other.to_string())
>     }
> }

Opting into `#[pyclass(frozen)]` replaces `BorrowChecker` with `EmptySlot` (`ImmutableClass`), disabling `&mut self` methods and removing runtime borrow-check overhead. The User Guide notes that `frozen` may become the default in a future release (tracked in issues #4369 and #5643), but at `v0.30.1` it remains opt-in:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/guide/src/class.md
> Frozen classes are likely to become the default thereby guiding the PyO3 ecosystem towards a more deliberate application of interior mutability.
> Eventually, this should enable further optimizations of PyO3's internals and avoid downstream code paying the cost of interior mutability when it is not actually required.

**How `#[pyclass(unsendable)]` works internally.** When `unsendable` is passed, the macro omits `assert_pyclass_send_sync::<T>()` (so `T` need be neither `Send` nor `Sync`) and sets `PyClassImpl::ThreadChecker` to `ThreadCheckerImpl` instead of `NoopThreadChecker`:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/pyo3-macros-backend/src/pyclass.rs
>         let thread_checker = if self.attr.options.unsendable.is_some() {
>             quote! { #pyo3_path::impl_::pyclass::ThreadCheckerImpl }
>         } else {
>             quote! { #pyo3_path::impl_::pyclass::NoopThreadChecker }
>         };

`PyClassObjectContents<T>` embeds `thread_checker: T::ThreadChecker` inside every instance, initialised to `ThreadCheckerImpl(thread::current().id())` when the Python object is created:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/src/impl_/pyclass.rs
> /// Thread checker for `#[pyclass(unsendable)]` types.
> /// Panics when the value is accessed by another thread.
> #[doc(hidden)]
> pub struct ThreadCheckerImpl(thread::ThreadId);
>
> impl ThreadCheckerImpl {
>     fn ensure(&self, type_name: &'static str) {
>         assert_eq!(
>             thread::current().id(),
>             self.0,
>             "{type_name} is unsendable, but sent to another thread"
>         );
>     }
>
>     fn check(&self) -> bool {
>         thread::current().id() == self.0
>     }
>
>     fn can_drop(&self, py: Python<'_>, type_name: &'static str) -> bool {
>         if thread::current().id() != self.0 {
>             PyRuntimeError::new_err(format!(
>                 "{type_name} is unsendable, but is being dropped on another thread"
>             ))
>             .write_unraisable(py, None);
>             return false;
>         }
>
>         true
>     }
> }

**What happens when Python code breaks `#[pyclass(unsendable)]`.** There are three distinct runtime paths:

1. **Calling a method or borrowing the object from another thread -> Rust panic -> `pyo3_runtime.PanicException` (subclass of `BaseException`, not `Exception`), or process abort under `panic = "abort"`.** Every shared or mutable borrow (`PyClassGuard::try_from_class_object`, `PyClassGuardMut::try_from_class_object`, `PyRef::try_borrow`, `PyRefMut::try_borrow`) calls `obj.ensure_threadsafe()` before checking the borrow flag:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/src/pyclass/guard.rs
>     pub(crate) fn try_from_class_object(
>         obj: &'a <T as PyClassImpl>::Layout,
>     ) -> Result<Self, PyBorrowError> {
>         obj.ensure_threadsafe();
>         obj.borrow_checker().try_borrow().map(|_| Self {
>             ptr: NonNull::from(obj).cast(),
>             marker: PhantomData,
>         })
>     }

On a non-origin thread, `ThreadCheckerImpl::ensure()` panics via `assert_eq!`. PyO3's FFI trampoline wraps method execution in `std::panic::catch_unwind` (when compiled with `std` and `panic = "unwind"`, the default; with `panic = "abort"`, the panic aborts the process):

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/src/impl_/trampoline.rs
>     let out = cfg_select! {
>         wip_feature_std => panic_result_into_callback_output(
>             py,
>             std::panic::catch_unwind(move || -> PyResult<_> { body(py) }),
>         ),
>         _ => result_into_callback_output(py, body(py)),
>     };

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/src/impl_/trampoline.rs
>     let py_err = match panic_result {
>         Ok(result) => return result_into_callback_output(py, result),
>         Err(payload) => PanicException::from_panic_payload(payload),
>     };
>     py_err.restore(py);
>     R::ERR_VALUE

`PanicException` inherits from `PyBaseException` (`BaseException`), not `Exception`:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/src/panic.rs
> pyo3_exception!(
>     "
> The exception raised when Rust code called from Python panics.
>
> Like SystemExit, this exception is derived from BaseException so that
> it will typically propagate all the way through the stack and cause the
> Python interpreter to exit.
> ",
>     PanicException,
>     PyBaseException
> );

2. **Dropping / deallocating an `unsendable` object on another thread -> unraisable `RuntimeError` via `sys.unraisablehook` AND permanent leak of the Rust `T` value.** When Python calls `tp_dealloc` on a thread other than the creating thread, `PyClassObjectContents::dealloc` checks `self.thread_checker.can_drop(py)`:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/src/pycell/impl_.rs
>     unsafe fn dealloc(&mut self, py: Python<'_>, py_object: *mut ffi::PyObject) {
>         if self.thread_checker.can_drop(py) {
>             unsafe { ManuallyDrop::drop(&mut self.value) };
>         }
>         self.dict.release_dict(py);
>         unsafe { self.weakref.clear_weakrefs(py_object, py) };
>     }

Because `can_drop` returns `false` on a foreign thread (after calling `.write_unraisable(py, None)` with `RuntimeError: <type_name> is unsendable, but is being dropped on another thread`), `ManuallyDrop::drop(&mut self.value)` is **never executed**. Python still frees the `PyObject` allocation, releases `__dict__`, and clears weakrefs, while any Rust-owned resources inside `T` (heap buffers, file handles, locks, `Rc` counts, `Drop` side effects) are permanently leaked. PyO3's own test `drop_unsendable_elsewhere` asserts both that `Drop` did not run and that `sys.unraisablehook` received that `RuntimeError`:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/tests/test_class_basics.rs
>         assert_eq!(
>             err.to_string(),
>             "RuntimeError: test_class_basics::drop_unsendable_elsewhere::Unsendable is unsendable, but is being dropped on another thread"
>         );

3. **Cyclic GC traversal (`tp_traverse`) on another thread -> silent no-op for Rust fields, potentially leaking cycles.** During `tp_traverse`, `PyClassTraverseGuard::try_from_class_object` calls the non-panicking `contents.thread_checker.check()` instead of `ensure()`:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/src/pyclass/gc.rs
>     /// If the Rust state cannot be safely traversed (e.g. unsendable or currently borrowed),
>     /// this returns `None`. This will lead to an incomplete traversal, which is safe but
>     /// may leak memory.
>     pub(crate) fn try_from_class_object(class_object: PyBorrowedUnbound<'a, T>) -> Option<Self> {
>         let contents = T::Layout::contents_during_gc(class_object);
>
>         if !contents.thread_checker.check() {
>             return None;
>         }

When `None` is returned, `traverse_impl` (`src/impl_/pymethods.rs`) returns `Ok(())` without invoking `T::__traverse__` (though it still traverses the instance `__dict__` beforehand).

**The stated why.**

- **Why `#[pyclass]` requires `Send` and `Sync` by default.**
  - `davidhewitt` (`PyO3/pyo3` GitHub `MEMBER`) in PR #948 (2020-05-31), introducing the `Send` requirement:

Source: https://github.com/PyO3/pyo3/pull/948
> I realised that we have to require `Send` + `Sync` for `#[pyclass]`.
>
> Otherwise we violate Rust's thread safety by allowing things like `Rc<RefCell<T>>` to cross between threads, which isn't good!

  - `PyO3/pyo3` User Guide (`guide/src/class/thread-safety.md` at `v0.30.1`), stating the rationale for both `Send` and `Sync`:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/guide/src/class/thread-safety.md
> Python objects are freely shared between threads by the Python interpreter.
> This means that:
>
> - there is no control which thread might eventually drop the `#[pyclass]` object, meaning `Send` is required.
> - multiple threads can potentially be reading the `#[pyclass]` data simultaneously, meaning `Sync` is required.

  - `PyO3/pyo3` migration guide (`guide/src/migration.md` at `v0.30.1`), explaining why `Sync` was added in PyO3 `0.23`:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/guide/src/migration.md
> Because this build allows multiple Python threads to operate simultaneously on underlying Rust data, the `#[pyclass]` macro now requires that types it operates on implement `Sync`.

- **Why `#[pyclass(unsendable)]` was added.**
  - `kngwyu` (`PyO3/pyo3` GitHub `MEMBER`) in PR #1009 (2020-06-29):

Source: https://github.com/PyO3/pyo3/pull/1009
> Now `PyClass` requires `Send`, but what should we do when we *really* don't want it sent to another thread?
> Then we can use `#[pyclass(unsendable)]`.
> Inspired by [send-wrapper](https://github.com/thk1/send_wrapper), a class with `unsendable` panics when it is accessed by another thread.

- **Why `unsendable` access panics and raises `PanicException` (subclass of `BaseException`) rather than returning a normal `Exception`.**
  - For panicking specifically on cross-thread access in `unsendable`: `kngwyu` modeled it on `send_wrapper` (PR #1009 above), and the `PyClassImpl::ThreadChecker` doc comment notes that panicking prevents unsound access to `!Send` data. No primary source was found explaining why `ThreadCheckerImpl::ensure` panics instead of returning `Err(PyBorrowError)` (as `PyClassObjectBaseLayout::check_threadsafe` does). *Where checked:* PR #1009, PR #3689, issue #3918, `src/impl_/pyclass.rs`, `src/pycell/impl_.rs`, `src/pyclass/guard.rs`.
  - For `PanicException` inheriting `BaseException` rather than `Exception`: `davidhewitt` (`PyO3/pyo3` GitHub `MEMBER`) on issue #3918 (2024-03-01):

Source: https://github.com/PyO3/pyo3/issues/3918#issuecomment-1973234207
> The point is that Rust typically treats a panic as a fatal crash, and so we made a deliberate choice to inherit `BaseException` to model that same property.

  - `adamreichold` (`PyO3/pyo3` GitHub `MEMBER`) on issue #2783 (2022-11-27):

Source: https://github.com/PyO3/pyo3/issues/2783#issuecomment-1328241289
> As explained above, panics in Rust indicate logic errors and similarly unrecoverable failures that might have corrupted a library's internal state and it usually is the best course of action to e.g. crash the service and let the supervisor layer restart it cleanly.

  - `mejrs` (`PyO3/pyo3` GitHub `MEMBER`) on issue #2783 (2023-02-27):

Source: https://github.com/PyO3/pyo3/issues/2783#issuecomment-1446469529
> What matters most for me is which option is most likely to encourage and lead users to write robust and correct programs. Handling panics as exceptions makes it easy to continue running buggy programs (possibly with corrupted internal state) which goes against that.

- **Why foreign-thread `Drop` skips `Drop` and writes an unraisable error, and why foreign-thread `__traverse__` is a no-op.**
  - `adamreichold` (`PyO3/pyo3` GitHub `MEMBER`) in PR #3176 (2023-05-22):

Source: https://github.com/PyO3/pyo3/pull/3176
> This change avoids running the `Drop` implementation in such a case even though Python will still free the underlying memory. This might leak resources owned by the object, but it avoids undefined behaviour due to access the unsendable type from another thread.

  - `adamreichold` (`PyO3/pyo3` GitHub `MEMBER`) in PR #3689 (2023-12-22), fixing issue #3688 (hard abort on cross-thread GC traversal):

Source: https://github.com/PyO3/pyo3/pull/3689
> This can imply leaking the underlying resource if the originator thread has already exited so that the GC will never run there again, but it does avoid hard aborts as we cannot raise an exception from within `call_traverse`.

**Inferred.** None beyond the source-code paths quoted above.

**No stated rationale found.** For why `ThreadCheckerImpl::ensure` panics instead of returning `Err(PyBorrowError)`: checked PR #1009, PR #3689, issue #3918, `src/impl_/pyclass.rs`, `src/pycell/impl_.rs`, and `src/pyclass/guard.rs` at `v0.30.1`.

**Constraints.**

- CPython's object model allows any Python object reference to be stored in a module global, passed across threads via `threading` or `asyncio.to_thread`, referenced from a stack frame involved in a reference cycle, and traversed or deallocated by cyclic GC on whichever thread triggers collection.
- `tp_dealloc` and `tp_traverse` are CPython C-API slots that cannot propagate normal Python exceptions to a caller (`tp_dealloc` returns `void`; `tp_traverse` returns a C status int and cannot safely attach/raise).
- Rust's soundness contract forbids both accessing a `!Sync` value concurrently from multiple threads and running `Drop` for a `!Send` value on a thread other than the one that created it.

**Costs and dissent.**

- **PyO3's own documentation strongly discourages `unsendable`:**

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/guide/src/class/thread-safety.md
> In special cases where it is known that your Python application is never going to use threads (this is rare!), these thread-safety requirements can be opted-out with [`#[pyclass(unsendable)]`](../class.md#customizing-the-class), at the cost of making concurrent access to the Rust data be runtime errors.
> This is only for very specific use cases; it is almost always better to make proper thread-safe types.

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/guide/pyclass-parameters.md
> | `unsendable` | Required if your struct is not [`Send`][params-3]. Rather than using `unsendable`, consider implementing your struct in a thread-safe way by e.g. substituting [`Rc`][params-4] with [`Arc`][params-5]. By using `unsendable`, your class will panic when accessed by another thread. Also note the Python's GC is multi-threaded and while unsendable classes will not be traversed on foreign threads to avoid UB, this can lead to memory leaks. |

- **Active deprecation proposal (open PR #6631, opened 2026-11-28).** `davidhewitt` (`PyO3/pyo3` GitHub `MEMBER`) proposed deprecating `#[pyclass(unsendable)]` altogether, citing internal soundness friction (#5407), cycle-driven foreign-thread GC drops on GIL builds, and thread-biased reference counting on free-threaded builds:

Source: https://github.com/PyO3/pyo3/pull/6631
> This has been a long-standing feature of PyO3, and it's very convenient for users to use, but I think it's a footgun and we need to rip the band-aid off. Removing it will also allow PyO3 to tighten up the internal `Sync` and `Send` reasoning, see #5407
>
> Reasons why `unsendable` is problematic have been uncovered over time and are gradually getting worse with free-threaded Python:
> - On GIL-enabled builds, we discovered that `#[pyclass(unsendable)]` can be forcefully transferred to another thread if it participates in (or is child of) a cycle, where GC might free it on the wrong thread.
> - `unsendable` types in libraries generally don't help those library consumers, because they can easily be passed to the wrong thread in pure-Python code. This can lead to access errors or freeing it on the wrong thread.
> - On free-threaded Python, the thread which deletes a last reference to an object is not necessarily the one that frees it due to thread-biased reference counting. I hit this most recently in #6626 where several attempts were needed to fix test flake.
>
> In all cases if the free happens on the wrong thread, the value is permanently leaked. I don't think we should be encouraging this pattern as it makes it easy for Python code to originally be single-threaded and "correct" but as soon as a program becomes multi-threaded it might start subtly leaking memory.

- **Earlier maintainer concern over `unsendable` weakening `PyClassGuard`'s `Sync` invariant (#5407, 2025-09).** `Icxolu` (`PyO3/pyo3` GitHub `MEMBER`) asked:

Source: https://github.com/PyO3/pyo3/issues/5407#issuecomment-3254471733
> Should we perhaps start deprecating `unsendable`, so that we can require it in the future? It always felt quite hacky to me and with free-threading its usefulness seems questionable.

- **Earlier 2023 user-perspective defence against deprecating `unsendable` (PR #3169 / PR #3176, 2023-05-22):** When `davidhewitt` (`MEMBER`) floated deprecating `unsendable` on PR #3169:

Source: https://github.com/PyO3/pyo3/pull/3169#issuecomment-1556661723
> I'm now feeling somewhat tempted to deprecate `unsendable` to simplify the framework and just put `T: Send` as a general `#[pyclass]` requirement in a couple releases time, if users don't report a compelling reason to keep it.

  `adamreichold` (`PyO3/pyo3` GitHub `MEMBER`, explicitly distinguishing his maintainer judgement from his own single-threaded user case) replied in follow-up PR #3176:

Source: https://github.com/PyO3/pyo3/pull/3176#issuecomment-1556694821
> With my maintainer hat on, I whole-heartedly agree. But I actually am a user of that feature: I had simulations which were not thread safe internally for performance reasons (but parallelized by running multiple instances in multiple processes). They would never be moved between threads (or actually be used in multi-threaded programs) and I would be totally fine with aborting the process if dropping these classes on the wrong thread was attempted.

- **Dissent on `PanicException` inheriting `BaseException` (and its interaction with `unsendable`).**
  - Maintainer dissent from `birkenfeld` (`PyO3/pyo3` GitHub `MEMBER`) on issue #2783 (2023-02-27):

Source: https://github.com/PyO3/pyo3/issues/2783#issuecomment-1446391695
> While I've been strongly in the BaseException camp before, I can see that this question is getting raised again and again, since panics-as-termination strongly goes against the Python feeling that "everything can be caught".
>
> And since PyO3 is mostly integrating Rust into Python, not the other way round, maybe it really is better to adapt to expectations?

  - User report on `multiprocessing.Pool` / `threading` hanging when `BaseException` escapes (`mesner`, GitHub `NONE`, on issue #3918, 2024-03-01):

Source: https://github.com/PyO3/pyo3/issues/3918#issuecomment-1973335427
> The python multiprocessing and threading modules seem to assume basic handling of Exceptions (and not BaseException).
>
> So if I run a task in a multiprocessing.pool.map() (or variant) that calls a function that raises a pyo3 panic, the thread / process hangs.

  - Contributor report hitting `unsendable` + `PanicException` in testing (`ngoldbaum`, GitHub `CONTRIBUTOR`, on issue #3918, 2026-03-18):

Source: https://github.com/PyO3/pyo3/issues/3918#issuecomment-4085776349
> But then I have to write code like this, because there's no way to import `PanicException`:
>
> ```
> with pytest.raises(BaseException, match="fastar::reader::ArchiveReader is unsendable"):
>     with ArchiveReader.open(archive_path, read_mode) as reader:
>         with ThreadPoolExecutor(max_workers=1) as tpe:
>             tpe.submit(worker, reader, target_path).result()
> ```
>
> Maybe it makes sense for pyo3 to somehow catch this situation in its panic unwinder and raise a different exception like RuntimeError? It seems like something that you could only detect at runtime...

- **Note on `PyClassGuard` soundness:** At `v0.30.1`, `PyClassGuard<'_, T>` implements `Send` and `Sync` when `T: Sync` (`src/pyclass/guard.rs`), and `PyClass` itself does not carry a trait-level `T: Sync` bound because `unsendable` opts out of `assert_pyclass_send_sync`. Issue #5407 remains open to resolve this tension.

**Unverified.** Whether PyO3 `0.31+` will merge PR #6631 or change `PanicException`'s base class.

### B2. PyO3 on the free-threaded build (`Py_GIL_DISABLED`, PEP 703, `pyo3` `v0.30.1`)

**What it does.**

**Module-level opt-out default (`gil_used = false`).** Since PyO3 `0.28`, `#[pymodule]` defaults to `gil_used = false`, setting CPython's `Py_MOD_GIL` slot to `Py_MOD_GIL_NOT_USED` so importing the module leaves the GIL disabled on free-threaded builds:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/guide/src/free-threading.md
> Since PyO3 0.28, PyO3 defaults to assuming Python modules created with it are thread-safe.
> This will be the case except for Rust code which has used `unsafe` to assume thread-safety incorrectly.
> An example of this is `unsafe` code which was written with the historical assumption that Python was single-threaded due to the GIL, and so the `Python<'py>` token used by PyO3 could be used to guarantee thread-safety.
> A module can opt-out of supporting free-threaded Python until it has audited its `unsafe` code for correctness by declaring the module with `#[pymodule(gil_used = true)]` (see below).

Opting out with `gil_used = true` causes CPython to re-enable the GIL at import time and emit a `RuntimeWarning` (unless forced off via `PYTHON_GIL=0` / `-Xgil=0`).

**How `#[pyclass]` prevents data races without the GIL.** PyO3 does **not** wrap mutable `#[pyclass]` values in a `PyMutex` or CPython critical section automatically. Instead:
1. Compile-time `Send + Sync` (`assert_pyclass_send_sync`) ensures concurrent `&T` access is sound.
2. Mutable `#[pyclass]` instances use `BorrowFlag(AtomicUsize)` (`src/pycell/impl_.rs`) with atomic compare-and-exchange (`Ordering::AcqRel` on acquire, `Ordering::Release` on release; a TSAN-reported data race in `BorrowFlag` was fixed in PR #4948). Two Python threads concurrently invoking `&mut self` (or `&self` + `&mut self`) methods on the same instance will fail the borrow check and raise `RuntimeError: Already borrowed`:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/guide/src/free-threading.md
> Data attached to `pyclass` instances is protected from concurrent access by a `RefCell`-like pattern of runtime borrow checking.
> Like a `RefCell`, PyO3 will raise exceptions (or in some cases panic) to enforce exclusive access for mutable borrows.
> It was always possible to generate panics like this in PyO3 in code that releases the GIL with [`Python::detach`] or calling a python method accepting `&self` from a `&mut self` (see [the docs on interior mutability](./class.md#bound-and-interior-mutability),) but now in free-threaded Python there are more opportunities to trigger these panics from Python because there is no GIL to lock concurrent access to mutably borrowed data from Python.

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/guide/src/free-threading.md
> We may allow user-selectable semantics for mutable pyclass definitions in a future version of PyO3, allowing some form of opt-in locking to emulate the GIL if that is needed.
> For now you should explicitly add locking, possibly using conditional compilation or using the critical section API, to avoid creating deadlocks with the GIL.

3. `#[pyclass(frozen)]` disables `BorrowFlag` (`EmptySlot`) and requires Rust interior mutability (`Atomic*`, `std::sync::Mutex` acquired via `MutexExt::lock_py_attached`, `std::sync::RwLock` for `Send + Sync` inner values acquired via `RwLockExt::read_py_attached` / `write_py_attached` so blocking waits detach from the runtime, or channels; or Python-side mutable objects such as `Py<PyDict>`) for any mutation, eliminating `Already borrowed` errors. By contrast, `pyo3::sync::critical_section::with_critical_section` (`src/sync/critical_section.rs` lines 132–146) locks a Python object's per-object `PyMutex` on `Py_GIL_DISABLED` (and is a no-op on GIL builds) around an `FnOnce() -> R` closure without yielding `&mut` access to Rust fields or making `!Sync` cells `Sync` (and callbacks into the CPython C API inside the closure may temporarily release the critical section, lines 36–41); the helper that does yield `&mut T` (`with_critical_section_mutex` / `EnteredCriticalSection::get_mut`, lines 81–99, 195–205) requires `unsafe` and is excluded under `Py_LIMITED_API`.

**How `#[pyclass(unsendable)]` behaves on free-threaded builds (`Py_GIL_DISABLED`).** `ThreadCheckerImpl`, `PyClassObjectContents::dealloc`, `PyClassGuard::try_from_class_object`, and `PyClassTraverseGuard::try_from_class_object` contain **no** `#[cfg(Py_GIL_DISABLED)]` conditional branches in `v0.30.1`. `#[pyclass(unsendable)]` still compiles and runs under `Py_GIL_DISABLED` with the exact same `ThreadId` check:
- Foreign-thread borrow -> `assert_eq!` panic -> `pyo3_runtime.PanicException` (`BaseException`).
- Foreign-thread `tp_dealloc` -> unraisable `RuntimeError` via `sys.unraisablehook` and permanent leak of `T`.
- Foreign-thread `tp_traverse` -> silent no-op for Rust fields.

However, PEP 703's **biased reference counting** changes *which thread* runs `tp_dealloc` on free-threaded CPython. Under PEP 703, objects are initially owned by their creating thread (`ob_tid`) with a local refcount (`ob_ref_local`) and an atomic shared refcount (`ob_ref_shared`). When a non-owning thread decrefs an object whose shared refcount goes negative, the object enters the `queued` state for merging; if the owning thread has terminated (or after merging into the `merged` state where `ob_tid == 0`), another thread merges the refcounts and deallocates the object:

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0703.rst
> The queued state indicates that the a non-owning thread has requested
> that the reference count fields be merged.  This can happen when the
> shared reference count becomes negative (due to an imbalance between
> increfs and decrefs between threads).  The object is inserted into the
> owning thread's queue of objects to be merged.

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0703.rst
> If the owning thread has terminated, the acting thread immediately
> merges the local and shared reference count fields and transitions to
> the merged state.

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0703.rst
> The merged state indicates that the object is not owned by any thread.
> The ``ob_tid`` field is zero in this state and ``ob_ref_local`` is not
> used.  Once the shared reference count reaches zero, the object can
> be deallocated from the merged state.

PyO3's own `drop_unsendable_elsewhere` test documents this directly:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/tests/test_class_basics.rs
>                         // On the free-threaded build, dropping an object on its non-origin thread
>                         // will not immediately drop it because the refcounts need to be merged.
>                         //
>                         // Force GC to ensure the drop happens now on the wrong thread.
>                         py.run(c"import gc; gc.collect()", None, None).unwrap();

And `davidhewitt` (`PyO3/pyo3` GitHub `MEMBER`) noted on issue #5407 (2025-09-07) and PR #6631 (2026-11-28) that free-threaded GC and biased refcounting make `unsendable` leaks substantially harder to avoid (see PR #6631 quoted in B1 above, and #5407 below).

**Factual context on `abi3` vs `abi3t` at `pyo3` `v0.30.1` (relevant to this workspace's `abi3-py311` feature in root `Cargo.toml`, inherited by `crates/transectpy/Cargo.toml`).** `guide/src/features.md` and `guide/src/building-and-distribution.md` at `v0.30.1` document that PyO3 `v0.30.1` supports both `abi3` (GIL-enabled limited API for Python 3.2+, not free-threaded builds) and `abi3t` (PEP 803's stable ABI for Python 3.15+, targeting **both GIL-enabled and free-threaded builds** with a single extension module, requiring `maturin >= 1.14`), while `abi3` alone falls back to version-specific extensions on free-threaded interpreters:

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/guide/src/features.md
> There are two "flavors" of stable ABI: `abi3`, supported on Python 3.2 and newer but *not* the free-threaded builds and `abi3t`, supported on Python 3.15 and newer for both the GIL-enabled and free-threaded builds of Python.

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/guide/src/building-and-distribution.md
>    If you only enable the `"abi3"` feature, you will produce `abi3` extensions if the host interpreter is a GIL-enabled build of CPython and version-specific extensions otherwise.
>
>    We suggest enabling both features and using multiple python interpreters to build several wheels.
>    You can build an `abi3` wheel for your minimum supported Python version, a `cp314t` version-specific wheel using a free-threaded Python 3.14 interpreter, and an `abi3t` wheel using a Python 3.15 interpreter.

By source inspection of `src/sync.rs`, `src/sync/critical_section.rs`, and `pyo3-ffi/src/critical_section.rs` at `v0.30.1`, `MutexExt::lock_py_attached` and `pyo3::sync::critical_section::with_critical_section` / `with_critical_section2` have no `not(Py_LIMITED_API)` exclusion on Python 3.15+ (`abi3t`) (though `with_critical_section` / `with_critical_section2` do not grant safe `&mut` access to Rust fields), whereas `PyMutex` and `with_critical_section_mutex` / `EnteredCriticalSection::get_mut` are both gated behind `not(Py_LIMITED_API)` (and `get_mut` is `unsafe`).

(Note: `guide/src/free-threading.md` at `v0.30.1` still contains an older section saying "there is not yet an equivalent to the limited API for the free-threaded ABI" and that `abi3` / `abi3-pyxx` prints a warning and is ignored on free-threaded builds, which predates the `abi3t` / Python 3.15 documentation in `guide/src/features.md` and `guide/src/building-and-distribution.md`.)

**The stated why.**

- **Why PyO3 relies on Rust's `Send`/`Sync` + `BorrowFlag` (and recommends `frozen` + atomics/locks) instead of an automatic GIL-like lock on mutable `#[pyclass]`:**
  - `PyO3/pyo3` User Guide (`guide/src/free-threading.md` at `v0.30.1`):

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/guide/src/free-threading.md
> PyO3's support for free-threaded Python will enable authoring native Python extension modules that are thread-safe by construction, with much stronger safety guarantees than C extension modules.
> Our goal is to enable ["fearless concurrency"](https://doc.rust-lang.org/book/ch16-00-concurrency.html) in the native Python runtime by building on the Rust [`Send` and `Sync`](https://doc.rust-lang.org/nomicon/send-and-sync.html) traits.

  - For `gil_used = false` becoming the default in `0.28`: PyO3's `guide/src/free-threading.md` states that safe Rust code compiled against PyO3's `Send + Sync` rules is already thread-safe unless `unsafe` code assumed the GIL serialized execution (quoted above).
  - For why `unsendable` is especially problematic under free-threading: `davidhewitt` (`PyO3/pyo3` GitHub `MEMBER`) on issue #5407 (2025-09-07):

Source: https://github.com/PyO3/pyo3/issues/5407#issuecomment-3263522534
> `unsendable` also has flaws which are seemingly unavoidable with free-threaded Python, such as the GC always runs in a separate thread so will move all data involved in cycles. Our solution here is to leak `unsendable` data involved in GC.

**Inferred.** Because `ThreadCheckerImpl` has no `#[cfg(Py_GIL_DISABLED)]` branch in `v0.30.1`, `#[pyclass(unsendable)]` enforces the exact same runtime `ThreadId` check on free-threaded builds as on GIL builds.

**No stated rationale found.** For keeping `#[pyclass(unsendable)]` enabled under `Py_GIL_DISABLED` at `v0.30.1` rather than rejecting it at compile time: checked `guide/src/free-threading.md`, `src/impl_/pyclass.rs`, `src/pycell/impl_.rs`, issue #5407, and PR #6631.

**Constraints.**

- Under `Py_GIL_DISABLED`, `Python<'py>` guarantees only that the current OS thread is *attached* to the interpreter runtime, not that it has exclusive access (`guide/src/free-threading.md`).
- Stop-the-world global synchronization events (GC, `os.fork()`, `sys.settrace`/`sys.setprofile`) require long-running Rust code and blocking locks held while attached to detach (`Python::detach` / `MutexExt::lock_py_attached`) to avoid deadlocks.
- Biased reference counting decouples which thread drops the last Python reference from which thread executes `tp_dealloc`, breaking the assumption that keeping references on one thread guarantees deallocation on that thread once any cross-thread reference or GC cycle occurs.

**Costs and dissent.**

- Mutable `#[pyclass]` instances that worked without errors under the GIL can begin raising `RuntimeError: Already borrowed` under free-threaded Python when two Python threads invoke `&mut self` methods concurrently (`guide/src/free-threading.md`).
- Even PyO3's own test suite hit CI flakiness on `test_unsendable` under free-threaded Python due to thread-biased reference counting and cross-thread cleanup (PR #6626, `davidhewitt`, `MEMBER`, 2026-11-27), which directly motivated PR #6631 to deprecate `unsendable`.
**Unverified.** Whether PyO3 `0.31+` will merge PR #6631 as proposed or retain a separate opt-in wrapper crate (PR #6631 is open as of 2026-12-06); compiling a test extension with both `abi3-py311` and `abi3t` against Python 3.14t/3.15t was not run (source `#[cfg]` inspection only).

### B3. Alternatives to `#[pyclass(unsendable)]` and ecosystem comparables

#### B3a. PyO3's documented `Send + Sync` alternatives (default `BorrowFlag`, `frozen`, and explicit `ThreadId` check on a `Send` inner type)

**What it does.**

Rather than marking a class `#[pyclass(unsendable)]`, PyO3's User Guide and lead maintainer describe two `Send + Sync` patterns:
- **Default mutable `#[pyclass]` or `#[pyclass(frozen)]` (`Send + Sync`, no thread-affinity check in PyO3):** PyO3 enforces `Send + Sync` at compile time and performs no `ThreadId` check. Default mutable classes guard `&mut self` with PyO3's atomic `BorrowFlag` (raising `RuntimeError: Already borrowed` on overlapping concurrent borrows), while `#[pyclass(frozen)]` disables `BorrowFlag` and relies on Rust interior mutability (`Atomic*`, `Mutex` acquired with `MutexExt::lock_py_attached`, `RwLock` for `Send + Sync` inner values acquired with `RwLockExt::read_py_attached` / `write_py_attached` when attached to Python, or channels).
- **Explicit Rust-side `ThreadId` check on a `Send` (wrapped for `Sync`) or `Send + Sync` inner type, allowing `Drop` on any thread:** Keep the wrapped value `Send` (for example `Box<dyn Iterator + Send>`, wrapped to satisfy `Sync`—such as in `Mutex` in safe Rust—because `#[pyclass]` without `unsendable` requires `Send + Sync`), check thread identity inside `#[pymethods]`, and allow `Drop` to run safely on whichever thread CPython finalizes the object.

**The stated why.**

- `davidhewitt` (`PyO3/pyo3` GitHub `MEMBER`) proposed the explicit `ThreadId`-check-with-any-thread-`Drop` pattern in PR #6631 (2026-11-29) when reviewing `pyoxigraph`'s `unsendable` query iterators:

Source: https://github.com/PyO3/pyo3/pull/6631#issuecomment-7255421850
> I guess the minimal change to avoid full thread-safety would be `Box<dyn Iterator + Send>`, wrap the iterator in a thread affinity check so it can only be iterated on the creating thread, but allow any thread to perform the `Drop`.

- For `#[pyclass(frozen)]` with atomics instead of `unsendable` or default `BorrowFlag`, `PyO3/pyo3` User Guide (`guide/src/class/thread-safety.md` at `v0.30.1`):

Source: https://github.com/PyO3/pyo3/blob/v0.30.1/guide/src/class/thread-safety.md
> To remove the possibility of having overlapping `&self` and `&mut self` references produce runtime errors, consider using `#[pyclass(frozen)]` and use [atomic data structures](https://doc.rust-lang.org/std/sync/atomic/) to control modifications directly.

**Inferred.** Checking `thread::current().id()` inside `#[pymethods]` lets the binding return a regular `PyErr` subclass of `Exception` instead of panicking with `PanicException`, and catches only cross-OS-thread misuse; it does not distinguish two `asyncio` tasks running on the same event-loop thread.

**No stated rationale found.** For why PyO3 does not offer a built-in `#[pyclass]` option that checks `ThreadId` on methods while allowing `Drop` on any thread (returning a regular `Exception` rather than panicking): not discussed beyond `davidhewitt`'s comment on PR #6631 and issue #3918.

**Constraints.**

- `#[pyclass]` without `unsendable` requires the Rust struct to implement `Send + Sync`.
- A **`Send + !Sync`** field (such as `RefCell<T>` where `T: Send`, `Box<dyn Iterator + Send>`, or `rusqlite::Connection`) *can* be wrapped in an exclusive lock such as `std::sync::Mutex` in safe Rust to satisfy `Send + Sync`, because `Mutex<T>` implements both `Send` and `Sync` whenever `T: Send` and does not require `T: Sync` (`library/std/src/sync/poison/mutex.rs` at `1.100.1`). By contrast, `std::sync::RwLock<T>` requires `T: Send + Sync` to implement `Sync` (`library/std/src/sync/poison/rwlock.rs` at `1.100.1`), so wrapping a `Send + !Sync` value in `RwLock` leaves it `!Sync` and fails `assert_pyclass_send_sync`. Under `unsafe_code = "forbid"`, wrapping a `Send + !Sync` inner value in `std::sync::Mutex` adds lock acquisition (and `PoisonError` or `try_lock` handling) around every method call; alternatively, the `Send + !Sync` value can be offloaded to a dedicated thread behind a `Send + Sync` channel handle.
- A **`!Send`** field (such as `Rc<T>`, `PhantomData<*const ()>`, or `Box<dyn Trait>` without `+ Send`) **cannot** be made `Send + Sync` by wrapping it in `Mutex` or `Arc` (`Mutex<T>: Send + Sync` requires `T: Send`; `Arc<T>: Send + Sync` requires `T: Send + Sync`). Under `unsafe_code = "forbid"`, exposing a `!Send` type without `#[pyclass(unsendable)]` requires replacing the inner type with a `Send` type or offloading the `!Send` value to a dedicated thread behind a `Send + Sync` channel handle.
- If `#[pyclass(frozen)]` is used under `unsafe_code = "forbid"`, all mutation of Rust fields must go through safe `Sync` interior mutability (`Atomic*`, `Mutex` using `MutexExt::lock_py_attached`, `RwLock` for `Send + Sync` inner values using `RwLockExt::read_py_attached` / `write_py_attached` to avoid deadlocks while attached, or channels); `pyo3::sync::critical_section::with_critical_section` does not grant `&mut` access to Rust fields, and `with_critical_section_mutex` / `EnteredCriticalSection::get_mut` requires both `unsafe` and `not(Py_LIMITED_API)`.

**Costs and dissent.**

- Checking `thread::current().id()` inside methods adds a per-call thread-ID check and cannot catch a caller who passes the handle to a coroutine running on the same OS thread (e.g., another `asyncio` task on the same event-loop thread — `Inferred`).
- Without an application-layer `ThreadId` check, a `#[pyclass(frozen)]` (`Send + Sync`) avoids both `PanicException` and foreign-thread `Drop` leaks, and cross-thread calls proceed without error *because* Rust enforces `Send + Sync` (memory-safe sharing) at compile time — so any single-thread usage contract is unenforced at runtime. On a default mutable `#[pyclass]` (`&mut self`), sequential cross-thread calls also proceed without error, while overlapping concurrent cross-thread calls raise `RuntimeError: Already borrowed` via PyO3's `BorrowFlag`.

**Unverified.** None.

#### B3b. PyO3 ecosystem comparables that used `#[pyclass(unsendable)]`

##### 1. `pyoxigraph` (`oxigraph` `v0.5.13`)

**What it does.** `pyoxigraph` marks its SPARQL query result iterators `PyQuerySolutions` and `PyQueryTriples` with `#[pyclass(unsendable)]` (`python/src/sparql.rs`):

Source: https://github.com/oxigraph/oxigraph/blob/v0.5.13/python/src/sparql.rs
> #[pyclass(unsendable, name = "QuerySolutions", module = "pyoxigraph")]
> pub struct PyQuerySolutions {
>     inner: PyQuerySolutionsVariant,
> }

Source: https://github.com/oxigraph/oxigraph/blob/v0.5.13/python/src/sparql.rs
> #[pyclass(unsendable, name = "QueryTriples", module = "pyoxigraph")]
> pub struct PyQueryTriples {
>     inner: UngilQueryTripleIter,
> }

**The stated why.** `Tpt` (listed in `oxigraph` `Cargo.toml` as `authors = ["Tpt <thomas@pellissier-tanon.fr>"]`, GitHub `CONTRIBUTOR` on `PyO3/pyo3`) explained on PyO3 PR #6631 (2026-11-29):

Source: https://github.com/PyO3/pyo3/pull/6631#issuecomment-7252961262
> It's mostly to expose some Rust structs that are not `Send`. For example, in `pyoxigraph` the query evaluator returns an `Iterator` implementation that is not `Send` so its wrapper that exposes `__next__` to Python is `unsendable` ([code](https://github.com/oxigraph/oxigraph/blob/486233b6dc993e7f427bf3fcc87128b2b51ecdfa/python/src/sparql.rs#L293))

**Inferred.** None.

**No stated rationale found.** Not applicable: `Tpt` stated the reason on PyO3 PR #6631.

**Constraints.** The underlying Rust query evaluator returns non-`Send` boxed iterators (`Box<dyn Iterator>`), so PyO3 would reject the `#[pyclass]` without `unsendable` unless the wrapped iterator were made both `Send` and `Sync` (for example `Box<dyn Iterator + Send>` wrapped in a `Mutex`, since `#[pyclass]` enforces `Send + Sync`; notably, `PyQueryTriples` in `python/src/sparql.rs` lines 502–511 already wraps `QueryTripleIter<'static>` in `UngilQueryTripleIter` with `unsafe impl Send`, yet remains `!Sync` and `#[pyclass(unsendable)]`).

**Costs and dissent.** A downstream application (`ralforion/orionbelt-analytics`, PR #168, `ralfbecher`, GitHub `COLLABORATOR`, 2026-10-04) discovered memory leaks in its test suite that reproduced through the server's own handler path (7 in 100 CONSTRUCT queries in a reproduction) from `PyQueryTriples` being garbage-collected on the asyncio event-loop thread after running SPARQL queries inside `asyncio.to_thread`:

Source: https://github.com/ralforion/orionbelt-analytics/pull/168
> The test suite printed `RuntimeError: pyoxigraph::sparql::PyQueryTriples is unsendable, but is being dropped on another thread`. It is not test noise: it reproduces through the server's own path (handlers run SPARQL via `asyncio.to_thread`), and each such drop is a result object pyoxigraph refuses to free, i.e. a leak. 7 in 100 CONSTRUCT queries in a reproduction.

Source: https://github.com/ralforion/orionbelt-analytics/pull/168
> `query_sparql_construct` ran `reject_federation` and the query in one frame. The federation check's rdflib parse leaves reference cycles that reach back to the calling frame, so the `QueryTriples` held there outlived the call; the garbage collector then freed it on whichever thread ran it, usually the event loop's. pyoxigraph results are thread-bound and refuse that drop.

On PyO3 PR #6631, `davidhewitt` cited this incident as concrete evidence that `unsendable` is a footgun, and `Tpt` agreed with deprecating `unsendable` given a grace period.

**Unverified.** Whether `pyoxigraph` has migrated away from `unsendable` on its development branch after `v0.5.13`.

##### 2. `fastar` (`v0.12.0`)

**What it does.** `fastar` marks `ArchiveReader` with `#[pyclass(unsendable)]` (`src/reader.rs`), storing `Option<Archive<Box<dyn Read>>>` (a trait object without `+ Send`):

Source: https://github.com/DoctorJohn/fastar/blob/v0.12.0/src/reader.rs
> #[pyclass(unsendable)]
> pub struct ArchiveReader {
>     archive: Option<Archive<Box<dyn Read>>>,
> }

**The stated why.** None found.

**Inferred.** `Box<dyn Read>` without `+ Send` does not implement `Send` or `Sync`, so `#[pyclass(unsendable)]` was needed for the struct to compile as written.

**No stated rationale found.** From `fastar`'s author for choosing `#[pyclass(unsendable)]` over making the inner archive `Send + Sync` (e.g., `Box<dyn Read + Send>` wrapped in a `Mutex`). *Where looked:* `src/reader.rs` at `v0.12.0`, `DoctorJohn/fastar` issue #59 and PR #62.

**Constraints.** `Box<dyn Read>` without `+ Send` does not implement `Send` or `Sync`, so `#[pyclass]` without `unsendable` will not compile.

**Costs and dissent.** When testing `fastar` on free-threaded Python 3.14t (`DoctorJohn/fastar#59`, 2026-03-18), contributor `ngoldbaum` (GitHub `CONTRIBUTOR`) observed that calling `reader.unpack(...)` from a worker thread raised `pyo3_runtime.PanicException`:

Source: https://github.com/DoctorJohn/fastar/issues/59#issuecomment-4084303883
> `ArchiveReader` isn't `Send`, so it can't be used from multiple threads:
>
> ```
>     def worker(barrier, reader, target_path, thread_index):
>         barrier.wait()
>         thread_target_path = target_path / f"thread_{thread_index}"
> >       reader.unpack(thread_target_path)
> E       pyo3_runtime.PanicException: assertion `left == right` failed: fastar::reader::ArchiveReader is unsendable, but sent to another thread
> E         left: ThreadId(11)
> E        right: ThreadId(1)
> ```

In `DoctorJohn/fastar#62` and `PyO3/pyo3#3918#issuecomment-4085776349`, `ngoldbaum` noted that tests had to catch `BaseException` because `PanicException` cannot be imported from Python and does not subclass `Exception`, and pointed out that `#[pyclass(frozen)]` with `Mutex` could improve the multithreaded experience for `ArchiveWriter`:

Source: https://github.com/DoctorJohn/fastar/pull/62
> It's possible to improve the multithreaded Python user experience a little bit for `ArchiveWriter` by using [the `frozen` option to PyClass](https://pyo3.rs/main/doc/pyo3/attr.pyclass) and using interior mutability (via `std::sync::Mutex` or some other mechanism) to handle concurrent access.

#### B3c. Comparables that chose otherwise (avoiding `#[pyclass(unsendable)]`)

##### 1. `pyca/cryptography` (`51.0.1`)

**What it does.** `pyca/cryptography` has zero uses of `#[pyclass(unsendable)]` across its Rust bindings (verified on the default branch `main` via GitHub code search on `pyca/cryptography` on 2026-12-06, with zero `unsendable` diffs between `51.0.1` and `main`). It marks immutable types (keys, ASN.1 types, X.509 objects, exceptions) with `#[pyo3::pyclass(frozen, ...)]`, uses default mutable `#[pyo3::pyclass]` (`Send + Sync`, protected by PyO3's runtime atomic `BorrowFlag`) for stateful single-stream objects such as `HMAC`, `CMAC`, `Hash`, and `CipherContext`, and declares `#[pyo3::pymodule(gil_used = false)]`:

Source: https://github.com/pyca/cryptography/blob/51.0.1/src/rust/src/backend/hmac.rs
> #[pyo3::pyclass(
>     module = "cryptography.hazmat.bindings._rust.openssl.hmac",
>     name = "HMAC"
> )]
> pub(crate) struct Hmac {
>     #[pyo3(get)]
>     algorithm: pyo3::Py<pyo3::PyAny>,
>     ctx: Option<cryptography_openssl::hmac::Hmac>,
> }

Source: https://github.com/pyca/cryptography/blob/51.0.1/src/rust/src/backend/hmac.rs
> #[pyo3::pymodule(gil_used = false)]
> pub(crate) mod hmac {
>     #[pymodule_export]
>     use super::Hmac;
> }

**The stated why.** `alex` (`pyca/cryptography` GitHub `MEMBER`) explained on issue #12489 (2025-02-24) why stateful mutable contexts use default `&mut self` runtime borrow checking (raising `RuntimeError: Already borrowed` on concurrent mutation) rather than adding locks or `unsendable`:

Source: https://github.com/pyca/cryptography/issues/12489#issuecomment-2679298696
> I don't believe any locks are required. All of the places where we have
> mutable data (e.g., Hash, CipherContext) only mutate with &mut references,
> which pyo3 ensures are exclusive.
>
> There's no coherent behavior for two threads to update any of these objects
> concurrently without their own synchronization, so its fine IMO that those
> simply raise.

And on PR #12555 (2025-07-29), confirming `gil_used = false`:

Source: https://github.com/pyca/cryptography/pull/12555#issuecomment-3134262843
> And yes, going to gil_used=False is fine, we don't rely on it.

**Inferred.** None.

**No stated rationale found.** Not applicable: `alex` stated the rationale in issue #12489 and PR #12555.

**Constraints.** All underlying OpenSSL/Rust wrapper types are `Send + Sync`, so objects can be safely transferred between threads sequentially and dropped on any thread; only *simultaneous* overlapping borrows raise `RuntimeError` (a regular `Exception`, not `PanicException`).

**Costs and dissent.** Sequential cross-thread use of a stateful `HMAC` or `CipherContext` is permitted rather than rejected (only overlapping concurrent calls raise `RuntimeError: Already borrowed`), and callers who want concurrent mutation must synchronize externally.

**Unverified.** The full tagged tree at `51.0.1` was not downloaded to grep exhaustively outside GitHub code search on `main` and the GitHub compare diff between `51.0.1` and `main`.

##### 2. `pydantic-core` (`2.50.5`, in `pydantic/pydantic` `v2.14.4`)

**What it does.** `pydantic/pydantic-core` was merged into the `pydantic/pydantic` monorepo (`pydantic-core/`, README archive notice merged 2025-11-06, last push 2026-01-07) and archived on GitHub on 2026-04-11. On `pydantic/pydantic`'s default branch `main`, `pydantic-core` has zero uses of `#[pyclass(unsendable)]` (verified via GitHub code search on `pydantic/pydantic` `path:pydantic-core` on 2026-12-06; `main...v2.14.4` also showed no `unsendable` diffs). Its central validator object `SchemaValidator` is declared `#[pyclass(module = "pydantic_core._pydantic_core", frozen)]` holding `Arc<CombinedValidator>` (`pydantic-core/src/validators/mod.rs`), and `pydantic-core/src/lib.rs` declares `#[pymodule(gil_used = false)]` for free-threaded Python (added in PR #1628):

Source: https://github.com/pydantic/pydantic/blob/v2.14.4/pydantic-core/src/validators/mod.rs
> #[pyclass(module = "pydantic_core._pydantic_core", frozen)]
> #[derive(Debug)]
> pub struct SchemaValidator {
>     validator: Arc<CombinedValidator>,
>     definitions: Definitions<Arc<CombinedValidator>>,

**The stated why.**
- For `gil_used = false`: `davidhewitt` (`pydantic/pydantic-core` GitHub `COLLABORATOR`) in PR #1628 (2025-02-06):

Source: https://github.com/pydantic/pydantic-core/pull/1628
> Adds the PyO3 flag `#[pymodule(gil_used = false)]` to declare full support for free-threading.

- For adding `#[pyclass(frozen)]` (PR #1006, 2023-10-06, merged 2023-10-09): `davidhewitt` (`pydantic/pydantic-core` GitHub `COLLABORATOR`) recommended `#[pyclass(frozen)]` on `SchemaSerializer` so `__reduce__` could call `slf.get()` for read access during pickle serialization, and PR author `edoakes` (`CONTRIBUTOR`) applied the same `#[pyclass(frozen)]` + `__reduce__` pattern to `SchemaValidator` in the same PR:

Source: https://github.com/pydantic/pydantic-core/pull/1006#discussion_r1349339290
> You'll need to update the `#[pyclass]` definition above for `SchemaSerializer` to include `#[pyclass(frozen)]`.
>
> Justifications:
>
> 1. `slf: &PyCell<Self>` is equivalent to `self` Python object
> 2. `slf.get()` gives read access to the Rust data as long as it's `frozen`

Source: https://github.com/pydantic/pydantic-core/pull/1006
> I've also updated the existing `SchemaValidator` codepath to match this one, including fixing a bug where the `config` object was being lost on serialization.

**Inferred.** Beyond `__reduce__`, keeping `SchemaValidator` `frozen` avoids `BorrowFlag` atomic contention when a single validator is shared concurrently across threads during validation (matching PyO3's `guide/pyclass-parameters.md`).

**No stated rationale found** for choosing `frozen` on `SchemaValidator` specifically for free-threading or atomic-contention reasons beyond PR #1006's `__reduce__` (`slf.get()`) rationale. *Where looked:* `pydantic-core/src/validators/mod.rs` at `pydantic/pydantic` `v2.14.4`, `pydantic/pydantic-core` PR #1006, PR #1628, and issue #1555.

**Constraints.** `SchemaValidator` is a long-lived, immutable validator constructed once and shared concurrently across threads under both GIL-enabled and free-threaded (`gil_used = false`) Python, storing `Arc<CombinedValidator>` and `Definitions<Arc<CombinedValidator>>` (`pydantic-core/src/validators/mod.rs` at `v2.14.4`). Under PyO3's `Send + Sync` rule and `gil_used = false`, exposed types cannot retain `RefCell`-based interior mutability across threads (noted in `pydantic/pydantic-core#1555` for `SerializationCallable`).

**Costs and dissent.** Making the type `Sync` required removing `RefCell`-based interior state from types exposed across threads (noted as a blocker in issue #1555 for `SerializationCallable`).

**Unverified.** Whether any `pydantic/pydantic` issue or PR after the monorepo merge discussed `frozen` on `SchemaValidator` separately from PR #1006; the full tagged tree at `v2.14.4` was not downloaded to grep exhaustively for `unsendable` (GitHub code search indexes `main`, and `v2.14.4...main` exceeded GitHub's 300-file compare limit).

##### 3. CPython `sqlite3.Connection` (`v3.15.2`, cross-referencing research 22 B5)

**What it does.** Outside PyO3, CPython's `sqlite3.Connection` enforces a single-thread rule at runtime without panicking, without raising a `BaseException`, and without leaking on cross-thread finalization. On operations (including explicit `.close()`), `pysqlite_check_thread` compares `PyThread_get_thread_ident()` against the stored `thread_ident` and raises `sqlite3.ProgrammingError` (a subclass of `Exception`):

Source: https://github.com/python/cpython/blob/v3.15.2/Modules/_sqlite/connection.c
> int pysqlite_check_thread(pysqlite_Connection* self)
> {
>     if (self->check_same_thread) {
>         if (PyThread_get_thread_ident() != self->thread_ident) {
>             PyErr_Format(self->ProgrammingError,
>                         "SQLite objects created in a thread can only be used in that same thread. "
>                         "The object was created in thread id %lu and this is thread id %lu.",
>                         self->thread_ident, PyThread_get_thread_ident());
>             return 0;
>         }
>
>     }
>     return 1;
> }

By contrast, `connection_dealloc` invokes `connection_finalize`, which calls `connection_close(con)` directly **without** calling `pysqlite_check_thread`, closing the underlying SQLite handle with `sqlite3_close_v2` even if garbage collection runs on another thread:

Source: https://github.com/python/cpython/blob/v3.15.2/Modules/_sqlite/connection.c
> static void
> connection_dealloc(PyObject *self)
> {
>     if (PyObject_CallFinalizerFromDealloc(self) < 0) {
>         return;
>     }
>     PyTypeObject *tp = Py_TYPE(self);
>     PyObject_GC_UnTrack(self);
>     (void)tp->tp_clear(self);
>     tp->tp_free(self);
>     Py_DECREF(tp);
> }

**The stated why.** Covered in research 22 (B5): older SQLite thread-affinity constraints originally motivated `check_same_thread=True`, and the `sqlite3` maintainer kept the check for wrapper object safety and backwards compatibility. No separate stated rationale was found in `Modules/_sqlite/connection.c` at `v3.15.2` for bypassing `pysqlite_check_thread` in `connection_finalize` (other than the comment "Clean up if user has not called .close() explicitly").

**Inferred.** `pysqlite_check_thread` compares OS thread identity only, so it does not detect two `asyncio` tasks on the same thread sharing one connection.

**No stated rationale found.** For bypassing `pysqlite_check_thread` in `connection_finalize`: checked `Modules/_sqlite/connection.c` at `v3.15.2` (comment says only "Clean up if user has not called .close() explicitly").

**Constraints.** Because `sqlite3_close_v2` can be called safely from the finalizing thread, CPython avoids leaking database handles when GC finalizes a connection on a thread other than the one that opened it.

**Costs and dissent.** Raising `ProgrammingError` on cross-thread calls is catchable with `except Exception:` and does not hang `multiprocessing`/`threading` pools, unlike PyO3's `PanicException`, while still checking only OS thread identity (not asyncio task identity — `Inferred`).

**Unverified.** None beyond research 22 B5.

## C. Python, use after close: raising, ignoring, reopening, and whether calls are counted

Starts from research 22 (B5, B6, C1, C4) without repeating it, covering standard context managers, HTTP/database/streaming clients, and observability libraries. Every source in this section was read on 2026-12-06 (UTC).

On whether use-after-close calls are counted, the comparables surveyed in Group C fall into three distinct situations: (1) APIs with no drop-counting or self-telemetry surface at the wrapper/API boundary (C1, C2a–C2d, C3a–C3c, C4c, C5a, and C5b `confluent-kafka-python`'s CPython wrapper, where `Handle_rk_use_begin` raises before touching `librdkafka`'s destroyed `rk` and `librdkafka`'s own `stats_cb` statistics were not audited); (2) APIs whose drop-counting machinery is tied to a transport torn down by `close()` (C4b `sentry-python`, whose `record_lost_event` lives on `self.transport`, set to `None` by `close()`); and (3) APIs with a live self-telemetry counter at the boundary (C4a `opentelemetry-python`, which never raises, does not count mutators on an ended `Span`, and counts post-shutdown processor drops as `error.type="already_shutdown"`). **None of the comparables surveyed in Group C combines raising on use-after-close with a live client-side drop counter at that boundary.**

### C1. CPython `io` (`IOBase`, `FileIO`, `_pyio`) and PEP 3116 (CPython `v3.15.2`; `python/peps` `11c90dd`)

Python's canonical `with`-block resource: file and stream objects reject I/O operations after `close()` or `__exit__()` with `ValueError`. Read 2026-12-06.

**What it does**

In the C implementation (`Modules/_io/iobase.c` and `Modules/_io/fileio.c`) and the pure-Python reference implementation (`Lib/_pyio.py`), exiting a `with` block calls `self.close()`, and subsequent operations (including re-entering `__enter__`, reading, writing, seeking, or flushing) check closed state and raise `ValueError`:

Source: https://github.com/python/cpython/blob/v3.15.2/Modules/_io/iobase.c
> static int
> iobase_check_closed(PyObject *self)
> {
>     PyObject *res;
>     int closed;
>     /* This gets the derived attribute, which is *not* __IOBase_closed
>        in most cases! */
>     closed = PyObject_GetOptionalAttr(self, &_Py_ID(closed), &res);
>     if (closed > 0) {
>         closed = PyObject_IsTrue(res);
>         Py_DECREF(res);
>         if (closed > 0) {
>             PyErr_SetString(PyExc_ValueError, "I/O operation on closed file.");
>             return -1;
>         }
>     }
>     return closed;
> }

Source: https://github.com/python/cpython/blob/v3.15.2/Modules/_io/fileio.c
> static PyObject *
> err_closed(void)
> {
>     PyErr_SetString(PyExc_ValueError, "I/O operation on closed file");
>     return NULL;
> }

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/_pyio.py
>     def _checkClosed(self, msg=None):
>         """Internal: raise a ValueError if file is closed
>         """
>         if self.closed:
>             raise ValueError("I/O operation on closed file."
>                              if msg is None else msg)
>
>     ### Context manager ###
>
>     def __enter__(self):  # That's a forward reference
>         """Context management protocol.  Returns self (an instance of IOBase)."""
>         self._checkClosed()
>         return self
>
>     def __exit__(self, *args):
>         """Context management protocol.  Calls close()"""
>         self.close()

Concrete stream classes in `Lib/_pyio.py` raise `ValueError` with operation-specific messages (e.g., `ValueError("write to closed file")` in `BufferedWriter.write` and `TextIOWrapper.write`, `ValueError("read from closed file")` in `BytesIO.read` and `TextIOWrapper.readline`). The `io` documentation specifies `ValueError` as the contract for closed streams, while `UnsupportedOperation` (subclassing both `OSError` and `ValueError`) is used for unsupported operations on open streams:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/io.rst
>    Note that calling any method (even inquiries) on a closed stream is
>    undefined.  Implementations may raise :exc:`ValueError` in this case.

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/io.rst
>    .. method:: close()
>
>       Flush and close this stream. This method has no effect if the file is
>       already closed. Once the file is closed, any operation on the file
>       (e.g. reading or writing) will raise a :exc:`ValueError`.

For comparison, CPython's built-in exception definitions classify `ValueError` as an argument with the right type and an inappropriate value, and `RuntimeError` as a fallback category:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/builtins/exceptions.rst
> .. exception:: ValueError
>
>    Raised when an operation or function receives an argument that has the
>    right type but an inappropriate value, and the situation is not described by a
>    more precise exception such as :exc:`IndexError`.

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/builtins/exceptions.rst
> .. exception:: RuntimeError
>
>    Raised when an error is detected that doesn't fall in any of the other
>    categories.  The associated value is a string indicating what precisely went
>    wrong.

This API has no drop-counting or self-telemetry surface: `iobase_check_closed`, `err_closed`, and `_checkClosed` set `PyExc_ValueError` and return immediately.

**The stated why**

None found for choosing `ValueError` rather than `OSError` or `RuntimeError` on a closed file. PEP 3116 ("New I/O", which designed the Python 3 `io` hierarchy) specifies `IOError` (merged into `OSError` in Python 3.3) for unsupported operations on open streams — such as `.write()` on a read-only stream or `.seek()` on a socket — and `ValueError` for invalid arguments to `open()`, without discussing closed-stream exceptions:

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-3116.rst
> If one of these functions would not make sense on the object,
> the implementation must raise an IOError exception.  For example, if a
> file is opened read-only, the ``.write()`` method will raise an
> ``IOError``.

**Inferred**

- `ValueError("I/O operation on closed file")` predates PEP 3116 (it existed on Python 2's built-in `file` type and `StringIO`), and `io` preserved that established exception type when replacing Python 2's file object (Unverified against Python 1.x/2.x `fileobject.c` commit history, which was not read).
- Treating `self` as an implicit first argument whose state ("closed") is an inappropriate value fits `ValueError`'s wording only loosely; newer standard-library context managers (`concurrent.futures.Executor`, `asyncio.TaskGroup`) instead chose `RuntimeError` (C2).

**No stated rationale found**

For why `ValueError` (rather than `OSError` or `RuntimeError`) was chosen for operations on a closed file: looked in PEP 3116 (`peps/pep-3116.rst` at `11c90dd`), `Doc/library/io.rst`, `Doc/builtins/exceptions.rst`, `Modules/_io/iobase.c`, `Modules/_io/fileio.c`, `Lib/_pyio.py` (all at `v3.15.2`), and `python/cpython` GitHub issues searched for `"I/O operation on closed file ValueError"`, `"ValueError closed file"`, and `"ValueError OSError closed"`.

**Constraints**

- Resource model: wraps an OS file descriptor or in-memory buffer whose lifetime is explicitly ended by `close()` / `__exit__()`. `close()` itself is idempotent (`"As a convenience, it is allowed to call this method more than once; only the first call, however, will have an effect."`).
- Failure model: operations on an open stream may fail with `OSError` (including `BlockingIOError`) for I/O failures; operations on a closed stream fail deterministically with `ValueError` before touching the OS descriptor.
- Counting: no drop-counting or self-telemetry surface exists in this API.

**Costs and dissent**

- No dissent found on `io` raising `ValueError` on a closed file in the searched sources; the split between `io` (`ValueError`) and later context managers (`RuntimeError` in `concurrent.futures`, `asyncio.TaskGroup`, `httpx`, `aiohttp`, `confluent-kafka`) leaves Python without a single built-in exception type for use-after-close.

**Unverified**

- Python 1.x / 2.x `Objects/fileobject.c` history and python-dev mailing-list threads from before PEP 3116 were not searched.

### C2. CPython `concurrent.futures.Executor` (`RuntimeError`), DB-API 2.0 / `sqlite3` (PEP 249 `ProgrammingError`), and Trio / `asyncio.TaskGroup` rationale check

Three standard/structured-concurrency families that raise on use after close, showing the split between built-in `RuntimeError` and a domain-specific exception hierarchy. Read 2026-12-06.

#### C2a. `concurrent.futures.ThreadPoolExecutor` and `ProcessPoolExecutor` (CPython `v3.15.2`; PEP 3148 at `11c90dd`)

**What it does**

`Executor.__exit__` calls `self.shutdown(wait=True)` (`Lib/concurrent/futures/_base.py`). Calling `submit()` after shutdown (or after interpreter shutdown) raises `RuntimeError` in both `ThreadPoolExecutor` and `ProcessPoolExecutor`:

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/concurrent/futures/_base.py
>     def __exit__(self, exc_type, exc_val, exc_tb):
>         self.shutdown(wait=True)
>         return False

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/concurrent/futures/thread.py
>     def submit(self, fn, /, *args, **kwargs):
>         with self._shutdown_lock, _global_shutdown_lock:
>             if self._broken:
>                 raise self.BROKEN(self._broken)
>
>             if self._shutdown:
>                 raise RuntimeError('cannot schedule new futures after shutdown')
>             if _shutdown:
>                 raise RuntimeError('cannot schedule new futures after '
>                                    'interpreter shutdown')

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/concurrent/futures/process.py
>     def submit(self, fn, /, *args, **kwargs):
>         with self._shutdown_lock:
>             if self._broken:
>                 raise BrokenProcessPool(self._broken)
>             if self._shutdown_thread:
>                 raise RuntimeError('cannot schedule new futures after shutdown')
>             if _global_shutdown:
>                 raise RuntimeError('cannot schedule new futures after '
>                                    'interpreter shutdown')

This API has no drop-counting or self-telemetry surface: both `submit()` implementations raise immediately under `self._shutdown_lock` before creating a `Future`, enqueuing a `_WorkItem`, or incrementing `self._queue_count` (in `ProcessPoolExecutor`).

**The stated why**

PEP 3148 ("futures - execute computations asynchronously") specifies `RuntimeError` for post-shutdown calls without stating why `RuntimeError` was chosen over another exception class:

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-3148.rst
> ``shutdown(wait=True)``
>
>     Signal the executor that it should free any resources that it is
>     using when the currently pending futures are done executing.
>     Calls to ``Executor.submit`` and ``Executor.map`` and made after
>     shutdown will raise ``RuntimeError``.

**Inferred**

- `RuntimeError` serves as CPython's general invalid-lifecycle-state exception when an object is no longer accepting work, contrasting with `BrokenExecutor(RuntimeError)` which was later added as a typed subclass for worker crashes.

**No stated rationale found**

For why `RuntimeError` (rather than `ValueError` or a dedicated subclass) was chosen in PEP 3148: looked in `peps/pep-3148.rst` (`11c90dd`), `Doc/library/concurrent.futures.rst`, `Lib/concurrent/futures/_base.py`, `thread.py`, `process.py` (`v3.15.2`), and `python/cpython` GitHub issues searched for `"cannot schedule new futures after shutdown"`.

**Constraints**

- Resource model: manages a pool of worker threads or processes; `shutdown()` is idempotent and waits for pending futures by default.
- Failure model: `submit()` raises `RuntimeError` after shutdown and `BrokenExecutor` (a `RuntimeError` subclass) if the pool broke.
- Counting: no drop-counting or self-telemetry surface exists in this API.

**Costs and dissent**

- Plain `RuntimeError` makes it hard for callers to distinguish expected shutdown races from unrelated `RuntimeError`s without matching the exception message string. CPython issue `#152915` (open, filed 2026-07-02 by `loganrosen`, GitHub association `NONE`) proposes adding a typed `ExecutorShutdownError(RuntimeError)` subclass for this reason (this is a user proposal, not a maintainer decision):

Source: https://github.com/python/cpython/issues/152915
> This makes it difficult for callers to distinguish expected executor lifecycle failures from unrelated `RuntimeError`s without matching exception message strings:

Source: https://github.com/python/cpython/issues/152915
> This would mirror the existing benefit of typed executor failures such as `BrokenExecutor`, where callers can distinguish executor state from arbitrary runtime failures without inspecting exception text.

**Unverified**

- Pre-GitHub `python-dev` / `stdlib-sig` mailing list discussions of PEP 3148 were not searched.

#### C2b. DB-API 2.0 (PEP 249) and `sqlite3` (CPython `v3.15.2`; `python/peps` `11c90dd` — extending research 22 B5)

Research 22 B5 already covered `sqlite3`'s `check_same_thread=True`, `threadsafety`, and its `with connection:` transaction semantics (leaving `with connection:` commits or rolls back and does **not** close the connection). Here we examine why DB-API 2.0 / `sqlite3` uses a custom domain exception hierarchy (`ProgrammingError` -> `DatabaseError` -> `Error`) rather than built-in `ValueError` or `RuntimeError` for a closed connection, and whether rejected calls are counted.

**What it does**

PEP 249 requires that after `Connection.close()` or `Cursor.close()`, any further operation raises `Error` (or a subclass of `Error`):

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0249.rst
> `.close() <#Connection.close>`_
>     Close the connection now (rather than whenever ``.__del__()`` is
>     called).
>
>     The connection will be unusable from this point forward; an Error_
>     (or subclass) exception will be raised if any operation is
>     attempted with the connection. The same applies to all cursor
>     objects trying to use the connection.

CPython's `Modules/_sqlite/connection.c` enforces this in `pysqlite_check_connection()`, raising `sqlite3.ProgrammingError` (which subclasses `DatabaseError` -> `Error` -> `Exception`):

Source: https://github.com/python/cpython/blob/v3.15.2/Modules/_sqlite/connection.c
> int pysqlite_check_connection(pysqlite_Connection* con)
> {
>     if (!con->initialized) {
>         pysqlite_state *state = pysqlite_get_state_by_type(Py_TYPE(con));
>         PyErr_SetString(state->ProgrammingError,
>                         "Base Connection.__init__ not called.");
>         return 0;
>     }
>
>     if (!con->db) {
>         PyErr_SetString(con->state->ProgrammingError,
>                         "Cannot operate on a closed database.");
>         return 0;
>     } else {
>         return 1;
>     }
> }

This API has no drop-counting or self-telemetry surface: `pysqlite_check_connection()` sets the exception and returns `0` immediately.

**The stated why**

PEP 249 states why database modules root all errors under a single module-level `Error` hierarchy (rather than scattering built-in exceptions):

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0249.rst
> `Error`_
>     Exception that is the base class of all other error
>     exceptions. You can use this to catch all errors with one single
>     ``except`` statement. Warnings are not considered errors and thus
>     should not use this class as base. It must be a subclass of the
>     Python ``Exception`` class [10]_.

PEP 249 defines `ProgrammingError` for caller mistakes (e.g., wrong parameter count, syntax errors, calling `.commit()` inside an active two-phase commit), and separately defines `InterfaceError` (interface errors) and `OperationalError` (database operation errors), but leaves the choice of subclass for a closed connection open (`"an Error (or subclass) exception"`).

**Inferred**

- Routing closed-connection calls through a domain `Error` subclass gives callers one base class (`except sqlite3.Error:`) covering every failure from the module, while separating caller lifecycle misuse (`ProgrammingError`) from transient or environmental failures (`OperationalError`, such as a locked database).

**No stated rationale found**

For why `sqlite3` specifically picked `ProgrammingError` over `InterfaceError` or `OperationalError` for a closed connection: looked in `Modules/_sqlite/connection.c`, `Doc/library/sqlite3.rst` (`v3.15.2`), and PEP 249 (`11c90dd`); pre-CPython `pysqlite` history was not read.

**Constraints**

- Specification constraint: PEP 249 mandates `Error` (or a subclass) for all operations on a closed connection or cursor, so a compliant DB-API 2.0 driver cannot raise a bare `ValueError` or `RuntimeError` unless it also subclasses `Error`.
- Counting: no drop-counting or self-telemetry surface exists in this API.

**Costs and dissent**

- Because PEP 249 specifies only `Error` (or a subclass) for use-after-close, drivers diverge on the subclass: `sqlite3` raises `ProgrammingError` while `duckdb-python` (C5a) raises `ConnectionException` (subclass of `OperationalError`), even though both inherit from `DatabaseError` -> `Error`.

**Unverified**

- Pre-CPython `pysqlite` commits explaining the choice of `ProgrammingError` were not searched.

#### C2c. Trio nursery (`v0.35.0`) and `asyncio.TaskGroup` (`v3.15.2`) — rationale check (extending research 22 C4 and B6)

Research 22 C4 and B6 covered what Trio's nursery and `asyncio.TaskGroup` do on use after their `async with` block exits, and explicitly noted that no tracker search was run for why `RuntimeError` was chosen on a closed nursery (C4) or why `TaskGroup` added `coro.close()` in 3.13 (B6). Here we verify counting in source and report the tracker check.

**What it does**

Both raise `RuntimeError` immediately; neither API has a drop-counting or self-telemetry surface:

Source: https://github.com/python-trio/trio/blob/v0.35.0/src/trio/_core/_run.py
>         if self._closed:
>             raise RuntimeError("Nursery is closed to new arrivals")

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/asyncio/taskgroups.py
>     def create_task(self, coro, **kwargs):
>         """Create a new task in this group and return it.
>
>         Similar to `asyncio.create_task`.
>         """
>         if not self._entered:
>             coro.close()
>             raise RuntimeError(f"TaskGroup {self!r} has not been entered")
>         if self._exiting and not self._tasks:
>             coro.close()
>             raise RuntimeError(f"TaskGroup {self!r} is finished")
>         if self._aborting:
>             coro.close()
>             raise RuntimeError(f"TaskGroup {self!r} is shutting down")

**The stated why**

For `asyncio.TaskGroup` closing the passed coroutine before raising `RuntimeError` (Python 3.13 change, gh-115957): reporter `arthur-tacca` (`NONE`) pointed out that when `tg.create_task(coro)` raises `RuntimeError`, the caller already receives the error and should not also get a spurious `RuntimeWarning: coroutine '...' was never awaited` on GC. Guido van Rossum (`gvanrossum`, `MEMBER`) confirmed and accepted the change:

Source: https://github.com/python/cpython/issues/115957#issuecomment-1965596056
> If we inserted `coro.close()` before each of the three `raise` statements there we would no longer get the warning. When using the common pattern, the coroutine would be closed without executing a single line of code.

**Inferred**

- `asyncio.TaskGroup` followed Trio's nursery design (as Guido van Rossum stated in gh-90908, quoted in research 22 B6), which already raised `RuntimeError` for a closed nursery.

**No stated rationale found**

- For why Trio chose `RuntimeError` (rather than `ValueError`, a custom `trio.ClosedResourceError`, or ignoring) on a closed nursery: looked in `src/trio/_core/_run.py` (`v0.35.0`), `python-trio/trio` GitHub issues searched for `"Nursery is closed"` and `"closed RuntimeError nursery"`, pull requests searched for `"closed"`, and commit search for `"closed to new arrivals"`. None discussed the choice of `RuntimeError`.
- For why `asyncio.TaskGroup` chose `RuntimeError` itself: looked in `Lib/asyncio/taskgroups.py` (`v3.15.2`), `python/cpython` GitHub issues searched for `"TaskGroup RuntimeError"`, and gh-115957 (plus gh-90908 already checked in research 22 B6).

**Constraints**

- Both enforce structured concurrency: accepting a task after the block exits would break the invariant that all child tasks have completed before the `async with` block returns.
- Counting: no drop-counting or self-telemetry surface exists in this API.

**Costs and dissent**

- In gh-115957, the reporter noted that Trio avoids the unawaited-coroutine warning naturally because `nursery.start_soon(fn, *args)` takes a callable rather than an already-instantiated coroutine object. No dissent was found against raising `RuntimeError`. Contrast with Trio's own resource/channel handles (`C2d`), which raise a dedicated `trio.ClosedResourceError` rather than `RuntimeError`.

**Unverified**

- Trio's earliest 2016–2017 nursery commits before `src/trio/_core/_run.py` was moved were not traced by git rename history.

#### C2d. Trio resource and channel handles (`trio.ClosedResourceError`, `MemorySendChannel`; Trio `v0.35.0`)

A non-DB-API Python comparable that defines a dedicated custom exception (`trio.ClosedResourceError`) for context-managed resource and channel handles whose block has ended. Read 2026-12-06.

**What it does**

`trio.MemorySendChannel` supports synchronous context management (`with send_channel:` calling `self.close()` in `__exit__`) and non-blocking `send_nowait()`. Calling `send_nowait()` (or `send()` / `clone()`) after `close()` raises `trio.ClosedResourceError` (a direct subclass of `Exception`, not `RuntimeError` or `ValueError`):

Source: https://github.com/python-trio/trio/blob/v0.35.0/src/trio/_channel.py
>         if self._closed:
>             raise trio.ClosedResourceError
>         if self._state.open_receive_channels == 0:
>             raise trio.BrokenResourceError

Source: https://github.com/python-trio/trio/blob/v0.35.0/src/trio/_channel.py
>     def __enter__(self) -> Self:
>         return self
>
>     def __exit__(
>         self,
>         exc_type: type[BaseException] | None,
>         exc_value: BaseException | None,
>         traceback: TracebackType | None,
>     ) -> None:
>         self.close()

`MemorySendChannel.statistics()` tracks open send/receive channel counts, current buffer usage, and waiting tasks; this API has no drop-counting or self-telemetry surface for rejected post-close sends.

**The stated why**

`src/trio/_core/_exceptions.py` (project documentation, no individual speaker) states the distinction between caller-closed resources (`ClosedResourceError`) and peer or external failures (`BrokenResourceError` / `OSError`):

Source: https://github.com/python-trio/trio/blob/v0.35.0/src/trio/_core/_exceptions.py
> class ClosedResourceError(Exception):
>     """Raised when attempting to use a resource after it has been closed.
>
>     Note that "closed" here means that *your* code closed the resource,
>     generally by calling a method with a name like ``close`` or ``aclose``, or
>     by exiting a context manager. If a problem arises elsewhere – for example,
>     because of a network failure, or because a remote peer closed their end of
>     a connection – then that should be indicated by a different exception
>     class, like :exc:`BrokenResourceError` or an :exc:`OSError` subclass.
>
>     """

Source: https://github.com/python-trio/trio/blob/v0.35.0/src/trio/_core/_exceptions.py
> class BrokenResourceError(Exception):
>     """Raised when an attempt to use a resource fails due to external
>     circumstances.
>
>     For example, you might get this if you try to send data on a stream where
>     the remote side has already closed the connection.
>
>     You *don't* get this error if *you* closed the resource – in that case you
>     get :class:`ClosedResourceError`.

For consolidating on one shared `ClosedResourceError` across layered resources (sockets, streams, and channels) rather than defining per-class closed exceptions, Nathaniel J. Smith (`njsmith`, `python-trio/trio` GitHub `MEMBER`) stated in `python-trio/trio#620` (2018-09-28):

Source: https://github.com/python-trio/trio/issues/620#issuecomment-425399770
> `sock.send`'s contract is that when the socket is closed out from under it, it raises `ClosedResourceError`. `stream.send_all`'s contract is that when the stream is closed out from under it, it raises `ClosedResourceError`. `channel.send`'s contract is that when the channel is closed out from under it, it raises `ClosedResourceError`. So... because everyone's contract just *happens* to use the same exception type, everything automagically works out. The socket implementation has to do some clever inter-task coordination, but for the other classes the naive implementation automatically handles this tricky edge cause correctly. But if we had to translate `ClosedSocketError` into `ClosedStreamError` into `ClosedChannelError`, it would be pretty annoying, and I doubt it would really be that much more useful to users either. (If the exception comes out of `channel.send`, then obviously it's the channel that was closed! You know what method you called.)

**Inferred**

- Unlike `sqlite3` (C2b) and `duckdb` (C5a), Trio is not constrained by PEP 249, yet still defines a dedicated domain exception (`ClosedResourceError`) for closable resource and channel handles to separate caller-side lifecycle misuse from external/peer failures, while keeping built-in `RuntimeError` for closed `Nursery` blocks (C2c).

**No stated rationale found**

`python-trio/trio#620` explains why Trio shares one `ClosedResourceError` across layered resources, while no stated rationale was found there (or in `src/trio/_core/_exceptions.py`, `src/trio/_channel.py`, `src/trio/_core/_run.py` at `v0.35.0`, or GitHub issue searches for `ClosedResourceError`) for using `ClosedResourceError` on `Resource`/`Channel` handles versus `RuntimeError` on `Nursery`.

**Constraints**

- Resource model: structured-concurrency resource and channel handles (`SendChannel`, `ReceiveChannel`, `Stream`); `MemorySendChannel.send_nowait` is non-blocking (`WouldBlock` when buffer is full, `BrokenResourceError` when all receivers are closed, `ClosedResourceError` when this handle is closed).
- Counting: no drop-counting or self-telemetry surface exists in this API.

**Costs and dissent**

- Splits use-after-close exceptions even within Trio itself (`ClosedResourceError` for resource/channel handles vs `RuntimeError` for `Nursery` and `RunFinishedError(RuntimeError)` for finished `trio.run`); callers must import `trio.ClosedResourceError` rather than catching a built-in exception, in exchange for unambiguous catching without matching `RuntimeError` message strings.

**Unverified**

- Earlier 2017 Trio design issues introducing `ClosedResourceError` prior to `#620` (2018) were not fetched.

### C3. HTTP client context managers: `httpx` (`0.29.0`) and `aiohttp` (`v3.14.5`) vs `requests.Session` (`v2.34.2`, chose otherwise)

HTTP client sessions/clients are explicit context-managed handles holding connection pools. `httpx` and `aiohttp` raise `RuntimeError` after close; `requests.Session` does not enforce closed state and silently reopens pools. Read 2026-12-06.

#### C3a. `httpx.Client` and `httpx.AsyncClient` (`0.29.0`)

**What it does**

`httpx` models client lifecycle with a tri-state `ClientState` (`UNOPENED`, `OPENED`, `CLOSED`). Exiting `with httpx.Client() as client:` / `async with httpx.AsyncClient() as client:` (or calling `.close()` / `.aclose()`) transitions `self._state` to `ClientState.CLOSED`. Any subsequent `.send()` (and `.get()`, `.post()`, etc., which call `.send()`) or re-entering the context manager raises `RuntimeError`:

Source: https://github.com/encode/httpx/blob/0.29.0/httpx/_client.py
>     def __enter__(self: T) -> T:
>         if self._state != ClientState.UNOPENED:
>             msg = {
>                 ClientState.OPENED: "Cannot open a client instance more than once.",
>                 ClientState.CLOSED: (
>                     "Cannot reopen a client instance, once it has been closed."
>                 ),
>             }[self._state]
>             raise RuntimeError(msg)

Source: https://github.com/encode/httpx/blob/0.29.0/httpx/_client.py
>     def __exit__(
>         self,
>         exc_type: type[BaseException] | None = None,
>         exc_value: BaseException | None = None,
>         traceback: TracebackType | None = None,
>     ) -> None:
>         self._state = ClientState.CLOSED
>
>         self._transport.__exit__(exc_type, exc_value, traceback)
>         for transport in self._mounts.values():
>             if transport is not None:
>                 transport.__exit__(exc_type, exc_value, traceback)

Source: https://github.com/encode/httpx/blob/0.29.0/httpx/_client.py
>         if self._state == ClientState.CLOSED:
>             raise RuntimeError("Cannot send a request, as the client has been closed.")

`AsyncClient` has the identical checks in `__aenter__`, `__aexit__`, `aclose`, and `send` (`httpx/_client.py`). This API has no drop-counting or self-telemetry surface; the check raises immediately.

**The stated why**

In 2020, `httpx` originally had a boolean `_is_closed` that started `True` and flipped to `False` on the first request, allowing a closed client to silently reopen. Issue `#1317` (reported by `johtso`, `CONTRIBUTOR`) flagged that unused clients failed to close custom transports, and issue `#1332` (reported by `geofft`, `NONE`) showed an `asyncio` task using an `AsyncClient` after its `async with` block exited and getting confusing behaviour. Nathaniel J. Smith (`njsmith`, `NONE` in `encode/httpx`) proposed the tri-state lifecycle, and maintainer Tom Christie (`lovelydinosaur`, `MEMBER` — addressed as `@tomchristie` by `florimondmanca` in `#1332`) adopted hard enforcement in PR `#1346`:

Source: https://github.com/encode/httpx/issues/1317#issuecomment-698198191
> > Clients are not "re-entrant".
>
> We'd not been explicit about that before, but it's probably the sensible thing to do, yup.
>
> I'd suggest we probably want the next proper version bump to hard-enforce that, raising an error if you attempt to send a request on a closed client.

Source: https://github.com/encode/httpx/issues/1317#issuecomment-698199331
> If you *do* want clients that can be reopened, then that makes sense, which I think was partly what pushed us in this direction originally, but yeah the more constrained variation is more in line with requests, and probably more in line with user expectations.

Source: https://github.com/encode/httpx/issues/1332#issuecomment-700329224
> Or possibly `_is_closed` should be a tristate: `NOT_YET_OPENED` → `OPEN` → `CLOSED`

Source: https://github.com/encode/httpx/pull/1346
> * Clients may no longer used once closed. Calling `client.get(...)` and pals will raise a runtime error if attempted.
> * Clients that have not sent a request should still call `.close()` on the underlying transports

**Inferred**

- Notably, Tom Christie's comment in `#1317` assumed the constrained non-reopenable model was "more in line with requests", whereas `requests.Session` actually permits reuse after `close()` (C3c). Even so, the primary stated reason in `#1317` and `#1332` was matching user expectations and preventing silent use of a client whose transport was closed (especially when an async task outlives an `async with` block).

**No stated rationale found**

For choosing `RuntimeError` specifically over `ValueError` or a custom `httpx.HTTPError` subclass: looked in `httpx/_client.py`, `docs/advanced/clients.md` (`0.29.0`), issues `#1317` and `#1332`, and PRs `#1218` and `#1346`.

**Constraints**

- Resource model: owns an HTTP transport and connection pool (and mounted transports) whose teardown is explicit via `with` / `async with` or `.close()` / `.aclose()`.
- Failure model: network errors raise `httpx.HTTPError` subclasses; lifecycle misuse (sending after close, re-entering an open or closed client) raises `RuntimeError`.
- Counting: no drop-counting or self-telemetry surface exists in this API.

**Costs and dissent**

- The reversal itself is documented in `#1317` and `#1332`: allowing silent reopening after close caused real confusion with async tasks outliving an `async with` block and broke deterministic cleanup of custom transports.
- Comparable that chose otherwise: `requests.Session` (C3c).

**Unverified**

- PR `#1320` (mentioned in `#1317` and `#1332`, superseded by `#1346`) was not fetched.

#### C3b. `aiohttp.ClientSession` (`v3.14.5`)

**What it does**

`ClientSession.__aexit__` awaits `self.close()`, which closes the underlying connector (when owned) and marks the session closed. Calling `._request()` (used by `.get()`, `.post()`, etc.) on a closed session raises `RuntimeError("Session is closed")`:

Source: https://github.com/aio-libs/aiohttp/blob/v3.14.5/aiohttp/client.py
>         try:
>             if self.closed:
>                 raise RuntimeError("Session is closed")

Source: https://github.com/aio-libs/aiohttp/blob/v3.14.5/docs/client_reference.rst
>    .. method:: close()
>       :async:
>
>       Close underlying connector.
>
>       Release all acquired resources.

This API has no drop-counting or self-telemetry surface: `_request()` raises `RuntimeError` immediately when `self.closed` is true.

**The stated why**

None found for choosing `RuntimeError` specifically. In issue `#787` (an early report of `RuntimeError('Session is closed')` when sharing a connector with the old module-level `aiohttp.request()`), maintainer Andrew Svetlov (`asvetlov`, `MEMBER`) stated the ownership model behind closing the session's connector:

Source: https://github.com/aio-libs/aiohttp/issues/787#issuecomment-235184023
> Session _owns_ connector.

**Inferred**

- Once the owned connector is closed and its socket pool torn down, no request can be dispatched without silently recreating network resources; raising `RuntimeError` surfaces the lifecycle violation immediately.

**No stated rationale found**

For choosing `RuntimeError` over `ValueError` or an `aiohttp.ClientError` subclass: looked in `aiohttp/client.py`, `docs/client_reference.rst` (`v3.14.5`), issue `#787`, and `aio-libs/aiohttp` GitHub issues searched for `"Session is closed"`, `"Session is closed RuntimeError"`, and `"closed RuntimeError"`, plus commit search for `"Session is closed"`.

**Constraints**

- Resource model: `ClientSession` is an `async with` context manager bound to an asyncio event loop and owning a `BaseConnector` (unless `connector_owner=False`).
- Failure model: HTTP/transport errors raise `aiohttp.ClientError` subclasses; use after close raises `RuntimeError`.
- Counting: no drop-counting or self-telemetry surface exists in this API.

**Costs and dissent**

- Issue `#787` shows users hitting `RuntimeError('Session is closed')` unexpectedly when sharing a connector with short-lived sessions before ownership rules were understood.
- Comparable that chose otherwise: `requests.Session` (C3c).

**Unverified**

- The earliest 2015 commit introducing `if self.closed: raise RuntimeError("Session is closed")` in `aiohttp` was not located by GitHub commit search.

#### C3c. `requests.Session` (`v2.34.2`) — comparable that chose otherwise

**What it does**

`requests.Session` implements `__enter__` and `__exit__`, and its documentation describes `with requests.Session() as s:` as closing the session on block exit:

Source: https://github.com/psf/requests/blob/v2.34.2/docs/user/advanced.rst
> Sessions can also be used as context managers::
>
>     with requests.Session() as s:
>         s.get('https://httpbin.org/cookies/set/sessioncookie/123456789')
>
> This will make sure the session is closed as soon as the ``with`` block is
> exited, even if unhandled exceptions occurred.

However, in `src/requests/sessions.py`, `Session.close()` simply calls `v.close()` on each mounted adapter and sets **no closed flag** on the `Session`. `HTTPAdapter.close()` in `src/requests/adapters.py` only calls `self.poolmanager.clear()` (and `proxy.clear()`), which closes currently pooled connections while leaving the `urllib3.PoolManager` usable:

Source: https://github.com/psf/requests/blob/v2.34.2/src/requests/sessions.py
>     def __enter__(self) -> Self:
>         return self
>
>     def __exit__(self, *args: Any) -> None:
>         self.close()

Source: https://github.com/psf/requests/blob/v2.34.2/src/requests/sessions.py
>     def close(self) -> None:
>         """Closes all adapters and as such the session"""
>         for v in self.adapters.values():
>             v.close()

Source: https://github.com/psf/requests/blob/v2.34.2/src/requests/adapters.py
>     def close(self) -> None:
>         """Disposes of any internal state.
>
>         Currently, this closes the PoolManager and any active ProxyManager,
>         which closes any pooled connections.
>         """
>         self.poolmanager.clear()
>         for proxy in self.proxy_manager.values():
>             proxy.clear()

Consequently, calling `s.get(...)` or `s.send(...)` on a `Session` after `with requests.Session() as s:` exits or `s.close()` is called raises **no exception**, logs nothing, counts nothing, and silently allocates fresh `urllib3` connection pools to perform the request (leaving new open sockets unless closed again).

**The stated why**

None found.

**Inferred**

- `Session.close()` was implemented as a thin delegation to `BaseAdapter.close()` -> `urllib3.PoolManager.clear()` to release leaked keep-alive sockets, rather than as a one-way state machine; because `PoolManager.clear()` empties the pool map without disabling future pool creation, reuse after `close()` worked by default and became de facto backwards-compatible behaviour.

**No stated rationale found**

For allowing requests on a `Session` after `close()` / `__exit__()`: looked in `src/requests/sessions.py`, `src/requests/adapters.py`, `docs/user/advanced.rst` (`v2.34.2`), `psf/requests` GitHub issues searched for `"session.close"`, `"after close"`, `"after closing"`, `"closed session"`, `"Session close reuse"`, and `"reopen"`, and commit search for `"Session.close"`.

**Constraints**

- Resource model: synchronous HTTP client wrapping `urllib3.PoolManager` through pluggable `BaseAdapter` instances.
- Failure model: `close()` is an idle-pool flush, not a terminal handle state; use after `with` block exit silently succeeds and opens new connections.
- Counting: no drop-counting or self-telemetry surface exists in this API.

**Costs and dissent**

- Silent reuse after `with requests.Session() as s:` means code that accidentally holds onto `s` past the `with` block leaks fresh connection pools without any error or warning. Notably, `httpx`'s maintainer explicitly moved away from reopenable clients in `#1317` and PR `#1346` (C3a), citing user expectations.

**Unverified**

- Whether `urllib3`'s own `PoolManager.clear()` has a stated rationale for remaining reusable was not checked.

### C4. Observability and telemetry Python libraries (write-never-fails posture)

Libraries designed so telemetry writes do not crash the host application. Unlike standard resource handles (C1–C3, C5), all three avoid raising on post-close or post-shutdown emission — yet they diverge sharply on **logging**, **silent dropping vs reopening**, and **counting**. Read 2026-12-06.

#### C4a. OpenTelemetry Python SDK (`opentelemetry-sdk` `v1.46.1`; `semantic-conventions` `v1.45.0` — extending research 22 C1)

Research 22 C1 read only the cross-language OpenTelemetry specification (`v1.63.0`), which says implementations `SHOULD ignore` calls on a `Span` after `End` and counts nothing at the API-spec level. Here we check what the Python SDK (`v1.46.1`) actually does on an ended `Span`, on `BatchSpanProcessor` / `SimpleSpanProcessor` after `shutdown()`, and on `TracerProvider` / `MeterProvider` after `shutdown()`.

**What it does**

1. **`Span` after `end()` (including after `with tracer.start_as_current_span(...) as span:` exits):**
   `Span.__exit__` calls `end()`. Once `self._end_time` is set (and `_on_ending` callbacks have finished, clearing `_ending_thread`), `self._is_mutable()` returns `False`. Every mutator ignores the call, logs at `WARNING`, does **not** raise, and increments **no counter or metric**:
   - `set_attribute` and `set_attributes` check `self._is_mutable()` under `self._lock` and log `"Setting attribute on ended span."`.
   - `add_event`, `add_link`, `update_name`, and `set_status` delegate to methods wrapped in `@_check_span_ended` (for `add_event` and `add_link`, `_add_event` and `_add_link` carry the decorator; `record_exception` builds attributes and calls `self.add_event(...)`), which checks `self._is_mutable()` under `self._lock` and logs `"Tried calling %s on an ended span."`.
   - `end()` itself logs `"Calling end() on an ended span."` and returns — by contrast, calling `end()` on a *not-started* span raises `RuntimeError("Calling end() on a not started span.")`.

Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.46.1/opentelemetry-sdk/src/opentelemetry/sdk/trace/__init__.py
> def _check_span_ended(func):
>     def wrapper(self, *args, **kwargs):
>         already_ended = False
>         with self._lock:  # pylint: disable=protected-access
>             if self._is_mutable():  # pylint: disable=protected-access
>                 func(self, *args, **kwargs)
>             else:
>                 already_ended = True
>
>         if already_ended:
>             logger.warning("Tried calling %s on an ended span.", func.__name__)
>
>     return wrapper

Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.46.1/opentelemetry-sdk/src/opentelemetry/sdk/trace/__init__.py
>     def set_attribute(self, key: str, value: types.AnyValue) -> None:
>         with self._lock:
>             if not self._is_mutable():
>                 logger.warning("Setting attribute on ended span.")
>                 return
>
>             self._attributes[key] = value

Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.46.1/opentelemetry-sdk/src/opentelemetry/sdk/trace/__init__.py
>         with self._lock:
>             if self._start_time is None:
>                 raise RuntimeError("Calling end() on a not started span.")
>             if self._end_time is not None:
>                 logger.warning("Calling end() on an ended span.")
>                 return

2. **`BatchSpanProcessor` and `SimpleSpanProcessor` after `shutdown()` — DROPPED AND COUNTED:**
   Both `BatchSpanProcessor` (via `BatchProcessor.emit` in `_shared_internal`) and `SimpleSpanProcessor.on_end` drop spans received after `shutdown()`, log (`INFO` in `BatchProcessor.emit`, `WARNING` in `SimpleSpanProcessor.on_end`), do **not** raise, and **explicitly count the dropped span** in the SDK self-telemetry counter `otel.sdk.processor.span.processed` with `error.type = "already_shutdown"` (alongside `error.type = "queue_full"`):

Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.46.1/opentelemetry-sdk/src/opentelemetry/sdk/_shared_internal/__init__.py
>     def emit(self, data: Telemetry) -> None:
>         if self._shutdown:
>             _logger.info("Shutdown called, ignoring %s.", self._exporting)
>             self._metrics.drop_items(1, "already_shutdown")
>             return

Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.46.1/opentelemetry-sdk/src/opentelemetry/sdk/trace/export/__init__.py
>         if self._shutdown:
>             logger.warning("Processor is already shutdown, ignoring call")
>             self._metrics.drop_items(1, "already_shutdown")
>             return

Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.46.1/opentelemetry-sdk/src/opentelemetry/sdk/_shared_internal/_processor_metrics.py
>         self._dropped_attrs = {
>             **self._standard_attrs,
>             ERROR_TYPE: "queue_full",
>         }
>
>         self._already_shutdown_attrs = {
>             **self._standard_attrs,
>             ERROR_TYPE: "already_shutdown",
>         }

Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.46.1/opentelemetry-sdk/src/opentelemetry/sdk/_shared_internal/_processor_metrics.py
>     def drop_items(self, count: int, error_type: str = "queue_full") -> None:
>         if error_type == "already_shutdown":
>             self._processed.add(count, self._already_shutdown_attrs)
>         elif error_type == "recursion":
>             self._processed.add(count, self._recursion_attrs)
>         else:
>             self._processed.add(count, self._dropped_attrs)

3. **`TracerProvider` and `MeterProvider` after `shutdown()`:**
   - `TracerProvider.shutdown()` shuts down `_active_span_processor`; `TracerProvider.get_tracer()` does not check a shutdown flag, so spans created after shutdown run until `end()`, where the shut-down span processors drop and count them as `already_shutdown`.
   - `MeterProvider.get_meter()` after `shutdown()` logs a `WARNING` and returns a `NoOpMeter` (no exception, not counted):

Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.46.1/opentelemetry-sdk/src/opentelemetry/sdk/metrics/_internal/__init__.py
>         if self._shutdown:
>             _logger.warning("A shutdown `MeterProvider` can not provide a `Meter`")
>             return NoOpMeter(name, version=version, schema_url=schema_url)

**The stated why**

- For counting post-shutdown drops with `error.type = "already_shutdown"`: Cijo Thomas (`cijothomas`, `MEMBER`) authored PRs `#5509` and `#5512` (August 2026) explicitly to implement OpenTelemetry's SDK self-observability semantic conventions (`v1.45.0`), which standardize `error.type = "already_shutdown"` on `otel.sdk.processor.span.processed`:

Source: https://github.com/open-telemetry/opentelemetry-python/pull/5509
> Follow-up to #5472. The batch (span + log) and simple log processors dropped records silently once shut down. This counts those drops on `otel.sdk.processor.{span,log}.processed` with `error.type=already_shutdown`, which the semantic conventions define as a valid value for this metric.

Source: https://github.com/open-telemetry/opentelemetry-python/pull/5512
> After `shutdown()`, `SimpleSpanProcessor` now drops ended spans instead of passing them to the exporter, and counts them on `otel.sdk.processor.span.processed` with `error.type=already_shutdown`.

Source: https://github.com/open-telemetry/semantic-conventions/blob/v1.45.0/docs/otel/sdk-metrics.md
> **[1]:** For successful processing, `error.type` MUST NOT be set. For failed processing, `error.type` MUST contain the failure cause.
> SDK Batching Span Processors MUST use `queue_full` as the value of `error.type` for spans dropped due to a full queue.
> If a processor reports a span dropped because it has already been shut down, `error.type` MUST be `already_shutdown`.
> Whether and when a processor drops such spans is governed by the SDK specification, not by this metric.

- For dropping calls gracefully after processor/provider shutdown (issue `#4317`), Liudmila Molkova (`lmolkova`, `MEMBER`) cited the OTel SDK specification and noted `"it's nice to fix it to prevent bugs and side-effects"`:

Source: https://github.com/open-telemetry/opentelemetry-python/issues/4317
> Spec says
>
> > Shutdown SHOULD be called only once for each LogRecordProcessor instance. After the call to Shutdown, subsequent calls to OnEmit are not allowed. SDKs SHOULD ignore these calls gracefully, if possible.

- For `@_check_span_ended`'s lock discipline: Alex Boten (`codeboten`, `MEMBER`) added the decorator in PR `#1259` to close a TOCTOU race where one thread checked ended-ness and another ended the span before the mutation ran:

Source: https://github.com/open-telemetry/opentelemetry-python/pull/1259
> Before this change, the following would cause unintended behaviour in the Span API's add_event, update_name and set_status methods:
>
> - thread A calls set_status, locks to check if a span has ended, and releases the lock
> - thread B obtains the lock and ends a span
> - thread A continues its call of set_status
>
> This change ensures that the update operations are done with the lock being held.

**Inferred**

- OpenTelemetry Python draws a sharp boundary between **span-level misuse** (mutating an ended `Span`, which logs a `WARNING` and is *not* counted in any metric) and **pipeline-level post-shutdown drops** (ending a span into a shut-down processor, which is *counted* on the same `processed` counter as `queue_full`, distinguishing `error.type="already_shutdown"` from `error.type="queue_full"`).

**No stated rationale found**

- For why mutating an ended `Span` logs `WARNING` rather than being silent or counting a metric (beyond following the OTel Trace API spec's `SHOULD ignore`, research 22 C1): looked in `opentelemetry-sdk/src/opentelemetry/sdk/trace/__init__.py` (`v1.46.1`), PR `#1259`, and `open-telemetry/opentelemetry-python` issues/PRs searched for `"ended span"` and `"ended"`.

**Constraints**

- Deployment model: telemetry SDK embedded in host applications; must not crash application code on instrumentation misuse or shutdown races.
- Counting: **not counted** on an ended `Span`; **counted** (`otel.sdk.processor.span.processed`, `error.type="already_shutdown"`) when a processor drops a span after `shutdown()` (when a `MeterProvider` is configured for self-telemetry; otherwise `NoOpProcessorMetrics`). Inferred: if `MeterProvider` is also shut down at process exit (setting `self._shutdown = True` and shutting down metric readers), any self-telemetry increments recorded after `MeterProvider.shutdown()` may never be exported.

**Costs and dissent**

- In PR `#5509`, `cijothomas` flagged that adding a shutdown gate to `SimpleSpanProcessor` was a breaking behaviour change for callers relying on post-shutdown exports, and split it into `#5512` after reviewer `DylanRussell` (`CONTRIBUTOR`) agreed to align with the spec.
- Calling `add_event` or `record_exception` on an ended span still allocates `BoundedAttributes` and formats the stacktrace before `_add_event` acquires the lock and discards the event (`sdk/trace/__init__.py` lines 955–974, 1138–1158).

**Unverified**

- Whether `LoggerProvider` / `BatchLogRecordProcessor` has any additional post-shutdown paths beyond `_shared_internal.BatchProcessor` was not separately inspected in the `_logs` subpackage.

#### C4b. `sentry-python` (`sentry-sdk` `3.0.2`; `getsentry/sentry-docs` `c808c34`, Client Reports spec `1.26.0`)

**What it does**

1. **`Scope` after `with sentry_sdk.new_scope() as scope:` or `with sentry_sdk.isolation_scope() as scope:` exits:**
   `new_scope()` and `isolation_scope()` fork the current `Scope`, bind it in a `ContextVar` (`_current_scope` / `_isolation_scope`), yield it, and in `finally:` only call `.reset(token)` (catching `(LookupError, ValueError)` via `capture_internal_exception`). `Scope` has **no closed state** (`close` does not appear on `Scope` anywhere in `sentry_sdk/scope.py`, only `session.close()` for release-health sessions). Holding a reference to `scope` after the `with` block exits and calling `scope.set_tag(...)` or `scope.capture_event(...)` still runs without raising, warning, or counting — mutating that detached `Scope` object (though ambient `sentry_sdk.capture_message(...)` no longer sees it unless re-bound via `with sentry_sdk.use_scope(scope):`, which explicitly relies on detached `Scope` objects remaining usable):

Source: https://github.com/getsentry/sentry-python/blob/3.0.2/sentry_sdk/scope.py
>     # fork current scope
>     current_scope = Scope.get_current_scope()
>     new_scope = current_scope.fork()
>     token = _current_scope.set(new_scope)
>
>     try:
>         yield new_scope
>
>     finally:
>         try:
>             # restore original scope
>             _current_scope.reset(token)
>         except (LookupError, ValueError):
>             capture_internal_exception(sys.exc_info())

Source: https://github.com/getsentry/sentry-python/blob/3.0.2/sentry_sdk/scope.py
> @contextmanager
> def use_scope(scope: "Scope") -> "Generator[Scope, None, None]":
>     """
>     .. versionadded:: 2.0.0
>
>     Context manager that uses the given `scope` and runs the wrapped code in it.
>     After the wrapped code is executed, the original scope is restored.
>
>     Example Usage:
>     Suppose the variable `scope` contains a `Scope` object, which is not currently
>     the active scope.

2. **`Client.capture_event()` after `client.close()` — silently dropped and NOT counted in `record_lost_event`:**
   `Client.close()` flushes, closes components, kills the transport, and sets `self.transport = None` (note: `Client.is_active()` continues to return `True` unconditionally). Calling `client.capture_event(...)` after `client.close()` does **not** raise and does **not** log a warning: it prepares the event and builds the `Envelope`, checks `if self.transport is not None:`, skips sending, and returns `None` (unless `self.spotlight` is enabled):

Source: https://github.com/getsentry/sentry-python/blob/3.0.2/sentry_sdk/client.py
>     def is_active(self) -> bool:
>         """
>         .. versionadded:: 2.0.0
>
>         Returns whether the client is active (able to send data to Sentry)
>         """
>         return True

Source: https://github.com/getsentry/sentry-python/blob/3.0.2/sentry_sdk/client.py
>     def close(
>         self,
>         timeout: "Optional[float]" = None,
>         callback: "Optional[Callable[[int, float], None]]" = None,
>     ) -> None:
>         """
>         Close the client and shut down the transport. Arguments have the same
>         semantics as :py:meth:`Client.flush`.
>         """
>         if self.transport is not None:
>             if self._has_async_transport():
>                 logger.warning(
>                     "close() used with AsyncHttpTransport. Use close_async() instead.",
>                 )
>                 self._flush_components()
>             else:
>                 self.flush(timeout=timeout, callback=callback)
>             self._close_components()
>             self.transport.kill()
>             self.transport = None

Source: https://github.com/getsentry/sentry-python/blob/3.0.2/sentry_sdk/client.py
>         return_value = None
>         if self.spotlight:
>             self.spotlight.capture_envelope(envelope)
>             return_value = event_id
>
>         if self.transport is not None:
>             self.transport.capture_envelope(envelope)
>             return_value = event_id
>
>         return return_value

   **Not counted in `record_lost_event` (client reports):** `record_lost_event()` is a method on the transport (`sentry_sdk/transport.py`), accumulating into `self._discarded_events[data_category, reason]`, and every call site in `sentry_sdk/client.py` guards with `if self.transport is not None:` (or `if self.transport:`). Once `client.close()` kills the transport and sets `self.transport = None`, nothing can record or emit a client report for subsequent calls. Moreover, Sentry's Client Reports specification (`getsentry/sentry-docs` `develop-docs/sdk/telemetry/client-reports.mdx`, `spec_version: 1.26.0`) defines 16 `discard_reason` values (`queue_overflow`, `cache_overflow`, `ratelimit_backoff`, `network_error`, `sample_rate`, `before_send`, `event_processor`, `send_error`, `internal_sdk_error`, `insufficient_data`, `backpressure`, `buffer_overflow`, `ignored`, `invalid`, `no_parent_span`, `callback_error`) — none of which is a closed-client or post-shutdown reason.

Source: https://github.com/getsentry/sentry-python/blob/3.0.2/sentry_sdk/transport.py
>     def record_lost_event(
>         self,
>         reason: str,
>         data_category: "Optional[EventDataCategory]" = None,
>         item: "Optional[Item]" = None,
>         *,
>         quantity: int = 1,
>     ) -> None:
>         if not self.options["send_client_reports"]:
>             return

Source: https://github.com/getsentry/sentry-python/blob/3.0.2/sentry_sdk/transport.py
>         self._discarded_events[data_category, reason] += quantity

**The stated why**

Sentry's Client Reports specification (`getsentry/sentry-docs` `develop-docs/sdk/telemetry/client-reports.mdx`, `spec_version: 1.26.0`, project documentation, no individual speaker) states that client reports are intentionally approximate and exclude SDK bugs (`core-operation`), and in `1.20.0` (`2026-03-04`, `telemetry-processor-integration`, `status="candidate"`) explicitly reversed the original specification's recommendation to keep discard tracking inside the transport:

Source: https://github.com/getsentry/sentry-docs/blob/c808c34daf1e4fab1c3dc4ff192e0bdb87716059/develop-docs/sdk/telemetry/client-reports.mdx
> Bugs in SDKs are out of scope for client reports and are not tracked using client reports (since 1.7.0).
>
> Client reports do not expect 100 percent correct numbers, and it is acceptable for SDKs to lose a small number of client reports. The expectation is to give users an approximation of specific outcomes.

Source: https://github.com/getsentry/sentry-docs/blob/c808c34daf1e4fab1c3dc4ff192e0bdb87716059/develop-docs/sdk/telemetry/client-reports.mdx
> The original specification suggested tracking client reports directly within the transport. However, due to the increase in telemetry data types and the possibility of data loss at various stages in the SDK, this approach no longer scales well. Client reports must be accessible across different parts of the SDK. Thus, we now recommend developing a separate `ClientReports` component rather than integrating it into the transport.
>
> SDKs **SHOULD** own the `ClientReports` component at the client level, regardless of whether they implement the full [telemetry processor](/sdk/foundations/processing/telemetry-processor/) architecture. This keeps the transport focused on delivery.

**Inferred**

- Because `sentry-python` `3.0.2` still attaches `record_lost_event` to `self.transport` and delivers client reports as envelope items over that transport, once `client.close()` kills the transport and sets `self.transport = None`, there is no remaining transport instance or delivery channel for subsequent lost-event counts (even under the `1.20.0` client-level `ClientReports` architecture, no closed-client discard reason is defined and closed transports cannot ship further envelopes).
- `Scope` is a data bag for context propagation (`use_scope`, `fork`) rather than an owned resource with teardown, so a `with new_scope()` block only scopes *which* `Scope` is active in the `ContextVar`, not the lifetime of the `Scope` object itself.

**No stated rationale found**

- For why `Client.capture_event()` after `client.close()` silently drops instead of raising or warning, and why `Client.is_active()` returns `True` after `close()`: looked in `sentry_sdk/client.py`, `sentry_sdk/scope.py`, `sentry_sdk/transport.py`, `sentry_sdk/worker.py` (`3.0.2`), and `getsentry/sentry-python` GitHub issues searched for `"closed client"`, `"new_scope closed"`, and `"close"`.

**Constraints**

- Failure model: error-reporting SDK must never raise into user code during `capture_event` or scope exit (`capture_internal_exception`).
- Counting: operational drops while the transport is alive (`queue_overflow`, `before_send`, `sample_rate`, `ratelimit_backoff`, `network_error`, etc.) are counted via `transport.record_lost_event()`; drops after `client.close()` are **not** counted.

**Costs and dissent**

- Calling `client.capture_event()` on a closed `Client` still executes `_prepare_event`, scope application, sampling, and `Envelope` construction before discovering `self.transport is None` and returning `None`.
- **Spec reversal vs `sentry-python` `3.0.2`:** Sentry's Client Reports specification reversed its transport-anchored tracking guidance in `1.20.0` (`2026-03-04`, candidate), recommending a separate client-owned `ClientReports` component; `sentry-python` `3.0.2` still keeps `record_lost_event` on `self.transport` and sets `self.transport = None` on `close()`. Contrast with OpenTelemetry Python (C4a): OTel processors count post-shutdown drops as `already_shutdown` on a separate self-telemetry meter, whereas `sentry-python` `3.0.2` counts nothing after `client.close()` and Sentry's Client Reports spec defines no closed-client discard reason.

**Unverified**

- Whether `sentry-sdk` `Client._capture_telemetry` (logs/metrics/spans) behaves identically to `capture_event` after `close()` (the `_record_lost_telemetry` helper checks `if self.transport is None: return`, confirming it cannot count lost telemetry after `close()`).

#### C4c. CPython `logging.Handler` (`FileHandler`, `StreamHandler`, and `logging.shutdown()`, `v3.15.2`)

**What it does**

`Handler.close()` sets `self._closed = True` and removes the handler from the internal `_handlers` name-lookup dict, but does **not** detach the handler from any `Logger.handlers` list (`Lib/logging/__init__.py`). `logging.shutdown()` (registered via `atexit`) flushes and closes every handler in `_handlerList`, ignoring `(OSError, ValueError)` from already-closed handlers.

What happens when a log record is emitted through a closed handler depends on the handler subclass:

1. **`StreamHandler`:** Does not override `close()` and does not close its underlying stream (`sys.stderr`/`sys.stdout` may be used). If the stream itself was closed externally, `stream.write()` raises `ValueError`, which `StreamHandler.emit()` catches (`except Exception: self.handleError(record)`). `handleError()` never re-raises to the caller: if `logging.raiseExceptions` is `True` (default), it prints `'--- Logging error ---'` and the traceback to `sys.stderr`; if `False`, it silently swallows it.
2. **`FileHandler`:** `close()` flushes and closes `self.stream`, sets `self.stream = None`, and calls `StreamHandler.close(self)` (setting `self._closed = True`). On a subsequent `emit(record)`:
   - If `self.mode == 'w'` and `self._closed` is `True`: it **silently drops** the record (no exception, no warning, no reopen).
   - If `self.mode != 'w'` (including the default `mode='a'`): `self.stream is None` triggers `self.stream = self._open()`, **silently reopening the file** and writing the record!

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/logging/__init__.py
>     def close(self):
>         """
>         Tidy up any resources used by the handler.
>
>         This version removes the handler from an internal map of handlers,
>         _handlers, which is used for handler lookup by name. Subclasses
>         should ensure that this gets called from overridden close()
>         methods.
>         """
>         #get the module data lock, as we're updating a shared structure.
>         with _lock:
>             self._closed = True
>             if self._name and self._name in _handlers:
>                 del _handlers[self._name]

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/logging/__init__.py
>         if self.stream is None:
>             if self.mode != 'w' or not self._closed:
>                 # Report an error while opening the file, like emit errors.
>                 try:
>                     self.stream = self._open()
>                 except Exception:
>                     self.handleError(record)
>                     return
>         if self.stream:
>             StreamHandler.emit(self, record)

This API has no drop-counting or self-telemetry surface in any path (`Handler`, `StreamHandler`, `FileHandler`, or `shutdown()`).

**The stated why**

- For never propagating emit errors (including closed-stream `ValueError`) to the caller, `Handler.handleError`'s docstring states:

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/logging/__init__.py
>         This method should be called from handlers when an exception is
>         encountered during an emit() call. If raiseExceptions is false,
>         exceptions get silently ignored. This is what is mostly wanted
>         for a logging system - most users will not care about errors in
>         the logging system, they are more interested in application errors.

- For silently dropping records emitted to a closed `mode='w'` `FileHandler` instead of reopening (CPython gh-86544 / bpo-42378, PR `#27310`): non-maintainer bug reporter `ecatmur` (`MANNEQUIN`, migrated bugs.python.org reporter) reported that late logging during interpreter shutdown reopened `'w'`-mode log files and truncated existing logs; `akulakov` (`CONTRIBUTOR`) authored the fix, and `logging` package author Vinay Sajip (`vsajip`, `MEMBER`) approved PR `#27310` with an empty approval body (automerged by `miss-islington` with `Automerge-Triggered-By: GH:vsajip`), without writing an independent rationale comment beyond accepting the truncation fix:

Source: https://github.com/python/cpython/commit/96cf5a63d2dbadaebf236362b4c7c09c51fda55c
> bpo-42378: fixed log truncation on logging shutdown (GH-27310)
>
>
>
> Automerge-Triggered-By: GH:vsajip

**Inferred**

- Reopening in `mode='a'` (default) was preserved because `FileHandler` uses `self.stream is None` both for `delay=True` (deferred first open) and for post-close state, and late shutdown logs appending to a log file were considered benign compared to `'w'`-mode truncation.

**No stated rationale found**

- For keeping `mode='a'` reopening after `close()` rather than refusing all post-close emits: looked in `Lib/logging/__init__.py`, `Doc/library/logging.rst` (`v3.15.2`), gh-86544, and PR `#27310`.
- No independent maintainer-authored rationale statement (beyond the PR `#27310` / commit `96cf5a6` title `"bpo-42378: fixed log truncation on logging shutdown"` approved by `vsajip`, `MEMBER`) appears on `gh-86544` or PR `#27310` for dropping `mode='w'` post-close records silently rather than raising or routing through `handleError()`.

**Constraints**

- Resource / lifecycle model: unlike C1–C3 and C5, `logging.Handler` (`StreamHandler`, `FileHandler`) is **not** a context manager (no `__enter__`/`__exit__` in `Lib/logging/__init__.py` at `v3.15.2`) and not a per-unit-of-work handle; it is a long-lived sink attached to process-wide `Logger` instances and registered in `_handlerList` to be closed globally at interpreter exit by `logging.shutdown()` via `atexit` (while remaining attached to `Logger.handlers`).
- Failure model: `logging` treats logging failures as non-fatal to the host application (`handleError` never propagates exceptions other than `RecursionError`).
- Counting: no drop-counting or self-telemetry surface exists in this API.

**Costs and dissent**

- Reopening a closed `FileHandler` in `mode='a'` after `logging.shutdown()` leaks an open file descriptor that will not be closed by `atexit` again (since `shutdown()` already ran). In `mode='w'`, post-close log records are dropped silently with neither stderr notice nor counter.

**Unverified**

- Subclasses in `Lib/logging/handlers.py` (such as `RotatingFileHandler`, `SocketHandler`, `MemoryHandler`) were not individually audited for post-close behaviour.

### C5. Embedded database and streaming producer Python clients: `duckdb` (`v2.0.1`) and `confluent-kafka-python` (`v2.16.2`)

Two native C/C++-backed Python clients that wrap explicit `with`-managed handles to an embedded engine (`duckdb`, named as a leaning in `CONTEXT.md`) or a background-thread producer (`confluent-kafka-python`, wrapping `librdkafka`). Both raise on use after close and count nothing. Read 2026-12-06.

#### C5a. `duckdb` Python (`duckdb/duckdb-python` `v2.0.1`)

**What it does**

`DuckDBPyConnection.__exit__` calls `self.Close()`, which releases the underlying native `Connection` pointer (`con.Release()`). Calling `.execute()`, `.sql()`, or any method on a relation bound to that connection after `with duckdb.connect() as con:` exits (or `con.close()` is called) raises `duckdb.ConnectionException`:
- On the direct connection path (`GetConnection()` -> `ThrowConnectionException()` in `pyconnection.hpp`): `ConnectionException("Connection already closed!")`.
- On the relational API / seam path (`OpenSession()` / `OpenConnection()` / `CatalogVersion()` in `src/pyconnection/seam.cpp`, verified by `test_connection_close.py` and `test_rapi_close.py`): `ConnectionException("Connection has already been closed")`.

Source: https://github.com/duckdb/duckdb-python/blob/v2.0.1/src/pyconnection.cpp
> void DuckDBPyConnection::Exit(DuckDBPyConnection &self, const nb::object &exc_type, const nb::object &exc,
>                               const nb::object &traceback) {
> 	self.Close();
> 	if (exc_type.ptr() != Py_None) {
> 		// Propagate the exception if any occurred
> 		PyErr_SetObject(exc_type.ptr(), exc.ptr());
> 		throw nb::python_error();
> 	}
> }

Source: https://github.com/duckdb/duckdb-python/blob/v2.0.1/src/include/duckdb_python/pyconnection/pyconnection.hpp
> 		throw ConnectionException("Connection already closed!");

Source: https://github.com/duckdb/duckdb-python/blob/v2.0.1/src/pyconnection/seam.cpp
> static engine::Session OpenSession(DuckDBPyConnection &self) {
> 	if (self.con.ConnectionIsClosed()) {
> 		throw ConnectionException("Connection has already been closed");
> 	}
> 	return self.EngineSession();
> }

In `src/common/exceptions.cpp`, `duckdb.ConnectionException` inherits from `duckdb.OperationalError` -> `duckdb.DatabaseError` -> `duckdb.Error` (implementing the DB-API 2.0 / PEP 249 exception tree):

Source: https://github.com/duckdb/duckdb-python/blob/v2.0.1/src/common/exceptions.cpp
> 	// OperationalError
> 	auto operational_error = nb::exception<OperationalError>(m, "OperationalError", db_error).ptr();
> 	nb::exception<PyTransactionException>(m, "TransactionException", operational_error);
> 	nb::exception<PyOutOfMemoryException>(m, "OutOfMemoryException", operational_error);
> 	nb::exception<PyConnectionException>(m, "ConnectionException", operational_error);

A notable exception for the **module-level default connection** (`DefaultConnectionHolder::Get` in `src/pyconnection.cpp`, tested in `test_connection_close.py`): calling `duckdb.sql(...)` after `duckdb.close()` silently creates a fresh default connection, whereas any held reference to the closed `DuckDBPyConnection` still raises `duckdb.ConnectionException`:

Source: https://github.com/duckdb/duckdb-python/blob/v2.0.1/tests/fast/api/test_connection_close.py
>         # This does not error because the closed connection is silently replaced
>         duckdb.sql("select 42").fetchall()
>
>         # Show that the 'default_con' is still closed
>         with pytest.raises(duckdb.ConnectionException, match="Connection has already been closed"):
>             default_con.sql("select 42").fetchall()

This API has no drop-counting or self-telemetry surface: `ThrowConnectionException()` and `OpenSession()` throw immediately.

**The stated why**

`src/common/exceptions.cpp` explicitly comments that the Python exception tree implements the DB-API 2.0 specification (whose rationale for a single `Error` root is quoted in C2b):

Source: https://github.com/duckdb/duckdb-python/blob/v2.0.1/src/common/exceptions.cpp
> // This is the error structure defined in the DBAPI spec

No stated rationale was found for mapping closed-connection errors specifically to `ConnectionException` (`OperationalError`) rather than `ProgrammingError` (as `sqlite3` does) or `RuntimeError`.

**Inferred**

- DuckDB's C++ engine already has a `duckdb::ConnectionException` mapped to `ExceptionType::CONNECTION` -> `PyConnectionException` (`OperationalError`), so the Python binding reused that existing engine exception type when guarding null/released `Connection` pointers.

**No stated rationale found**

For choosing `ConnectionException` (`OperationalError`) over `ProgrammingError` or `RuntimeError` on closed connections: looked in `src/common/exceptions.cpp`, `src/pyconnection.cpp`, `src/pyconnection/seam.cpp`, `src/include/duckdb_python/pyconnection/pyconnection.hpp`, `tests/fast/api/test_connection_close.py` (`v2.0.1`), and `duckdb/duckdb-python` and `duckdb/duckdb` GitHub issues searched for `"closed connection"` and `"Connection has already been closed"`.

**Constraints**

- Resource model: wraps a native C++ `duckdb::Connection` and `duckdb::DuckDB` instance (`nanobind` bindings); accessing a released pointer would be UB/segfault (see `duckdb/duckdb#5560`).
- Specification constraint: implements DB-API 2.0 (PEP 249), requiring an `Error` subclass.
- Counting: no drop-counting or self-telemetry surface exists in this API.

**Costs and dissent**

- Two slightly different messages exist for the same condition (`"Connection already closed!"` on the `execute()` path vs `"Connection has already been closed"` on the relational API / seam path).
- Contrasts with `sqlite3` (C2b): both follow PEP 249, yet `sqlite3` raises `ProgrammingError` while `duckdb` raises `ConnectionException` (`OperationalError`).

**Unverified**

- Earlier `duckdb/duckdb` PRs that introduced `PyConnectionException` before `duckdb-python` was split into its own repository were not searched.

#### C5b. `confluent-kafka-python` (`Producer`, `v2.16.2`)

**What it does**

`Producer` is an asynchronous, non-blocking write-side streaming client backed by a `librdkafka` C handle (`rd_kafka_t *rk`) and background threads. `Producer.__exit__` calls `Producer_close()`, which aborts any in-progress transaction, flushes pending messages, and destroys `self->rk`. Calling `Producer.produce()` (or `produce_batch()`, etc.) after `with Producer(...) as p:` exits or `p.close()` is called invokes `Producer_rk_use_begin()` -> `Handle_rk_use_begin(self, ERR_MSG_PRODUCER_CLOSED)`, which raises `RuntimeError("Producer has been closed")`:

Source: https://github.com/confluentinc/confluent-kafka-python/blob/v2.16.2/src/confluent_kafka/src/Producer.c
> static int Producer_rk_use_begin(Handle *self) {
>         return Handle_rk_use_begin(self, ERR_MSG_PRODUCER_CLOSED);
> }

Source: https://github.com/confluentinc/confluent-kafka-python/blob/v2.16.2/src/confluent_kafka/src/confluent_kafka.h
> #define ERR_MSG_PRODUCER_CLOSED       "Producer has been closed"

Source: https://github.com/confluentinc/confluent-kafka-python/blob/v2.16.2/src/confluent_kafka/src/confluent_kafka.c
> int Handle_rk_use_begin(Handle *h, const char *err_msg) {
>         unsigned long self_tid = PyThread_get_thread_ident();
>
>         if ((atomic_int_get(&h->closing) &&
>              atomic_ulong_get(&h->closing_thread) != self_tid) ||
>             !atomic_ptr_get(&h->rk)) {
>                 PyErr_SetString(PyExc_RuntimeError, err_msg);
>                 return 0;
>         }
>         atomic_int_inc(&h->active_calls);
>         /* close() may have started between our check above and the
>          * increment; re-check now that we're counted. */
>         if ((atomic_int_get(&h->closing) &&
>              atomic_ulong_get(&h->closing_thread) != self_tid) ||
>             !atomic_ptr_get(&h->rk)) {
>                 atomic_int_dec(&h->active_calls);
>                 PyErr_SetString(PyExc_RuntimeError, err_msg);
>                 return 0;
>         }
>         return 1;
> }

One method explicitly chooses **not** to raise: `Producer.__len__` returns `0` when closed, because Python's `len()` protocol is expected not to fail on teardown:

Source: https://github.com/confluentinc/confluent-kafka-python/blob/v2.16.2/src/confluent_kafka/src/Producer.c
>         /* __len__ must never raise, so we can't use Handle_rk_use_begin()
>          * (which sets an exception on failure) -- fall back to returning 0,
>          * , if the Handle is closed/closing. */
>         if (atomic_int_get(&self->closing) || !atomic_ptr_get(&self->rk))
>                 return 0;

**Counting:** No wrapper-side drop counter. `close()` destroys `librdkafka`'s `rd_kafka_t *rk`, and `Handle_rk_use_begin` raises in the CPython wrapper before touching `rk`. `h->active_calls` is purely a concurrency refcount synchronizing in-flight calls against concurrent `close()` (added for free-threaded Python in PR `#2347`) and is decremented back on rejection.

**The stated why**

Context manager support (`__enter__`/`__exit__`) and explicit `Producer.close()` were added in November 2025 (PRs `#2114` and `#2039`, addressing community issues `#1244` and `#2061`). Matt Howlett (`mhowlett`, `CONTRIBUTOR`) motivated `__exit__` by deterministic `rd_kafka_destroy` rather than relying on GC; Kaushik Raina (`k-raina`, `MEMBER`) stated the closed-handle checks in PR `#2114` prevent crashes after context exit:

Source: https://github.com/confluentinc/confluent-kafka-python/issues/1244#issuecomment-1290819673
> my view is we need to implement `__enter__()` and `__exit__()` in order to ensure the call to `rd_kafka_destroy` is deterministic (i believe this is not the case currently, as reference counting is not guaranteed to be used for resource cleanup), but these should not automatically call `close` or `flush`.

Source: https://github.com/confluentinc/confluent-kafka-python/pull/2114
> 1. **Producer Context Manager** (`src/confluent_kafka/src/Producer.c`):
>    - Added `__enter__` method that returns the producer instance
>    - Added `__exit__` method that automatically flushes pending messages and destroys the producer
>    - Added NULL checks to prevent crashes when methods are called after context exit
>    - Flushes all pending messages before destruction to ensure message delivery

**Inferred**

- `RuntimeError` matched the existing `Consumer` closed-handle check (`ERR_MSG_CONSUMER_CLOSED`, `"Consumer closed"`) and separates handle-lifecycle misuse from Kafka protocol/queue errors (`KafkaException`, `BufferError` on full local queue).

**No stated rationale found**

For choosing `RuntimeError` specifically over `ValueError` or `KafkaException`: looked in `Producer.c`, `confluent_kafka.c`, `confluent_kafka.h` (`v2.16.2`), PRs `#2039`, `#2114`, and `#2347`, and issues `#1244` and `#2061`.

**Constraints**

- Resource model: C extension wrapping `librdkafka`'s `rd_kafka_t *` handle and background worker threads; `produce()` is non-blocking (raises `BufferError` when the local queue is full) while `close()` / `__exit__()` flushes and destroys `rk`.
- Concurrency model: supports free-threaded Python (`NOGIL`, PR `#2347`), using atomic `closing`, `closing_thread`, and `active_calls` to prevent use-after-free if another thread calls `close()` concurrently.
- Counting: no wrapper-side drop counter; `close()` destroys `librdkafka`'s `rd_kafka_t *rk`, and `Handle_rk_use_begin` raises before touching `rk`.

**Costs and dissent**

- In PR `#2039` (`Add close() to producer`), Emanuele Sabellico (`emasab`, `CONTRIBUTOR`) initially questioned whether `Producer.close()` was needed (since callers could flush and deallocate) and flagged that calling `rd_kafka_wait_destroyed` blocked on unrelated GC'd instances; `mhowlett` in `#1244` had also argued `__exit__` should destroy without automatically flushing, whereas PR `#2114` chose to flush on `__exit__`.

**Unverified**

- Whether `Consumer.c` and `Admin.c` have any additional closed-handle error paths beyond `Handle_rk_use_begin` was not checked.
- `librdkafka`'s native `stats_cb` statistics (wired in `confluent_kafka.c`) were not audited for whether `librdkafka` maintains internal drop counters (though `Handle_rk_use_begin` raises in the CPython wrapper before invoking `librdkafka`).

## Comparables that chose otherwise

- **Rust thread-per-core `!Send` runtimes (`actix-rt`, `monoio`, `glommio`, A4)** choose *not* to require `Send` on async futures, trading away cross-core work-stealing (which their authors state degrades unbalanced workloads) to avoid atomic synchronisation and thread migration. By contrast, `tokio` (multi-threaded) and `axum` require `Send` across `.await` for work-stealing.
- **Rust `tokio::sync::MutexGuard` (A1/A4)** chooses `Send` guards over `std::sync::MutexGuard`'s `!Send`, at the cost of potential deadlocks if held across `.await` (stated in Tokio's tutorial).
- **Rust `sqlx::Pool::close(&self)`, `mpsc` channels, and `opentelemetry_sdk::trace::Span` (A5)** choose a runtime closed state instead of compile-time consuming `close(self)` (`rusqlite::Connection`): `sqlx::Pool` (cloneable across handles; taking `&self` rather than consuming `self` because other clones may stay live is **Inferred**) and `mpsc` (where a detached `Receiver` can close while `Sender`s remain live) return `Err(...)`, whereas `opentelemetry_sdk::trace::Span` (uniquely owned, `!Clone`) takes non-consuming `end(&mut self)`, leaves `span_context(&self)` readable after end (rationale for `&mut self` and silent no-op is **Inferred** / not stated), and silently no-ops subsequent `()` mutators.
- **PyO3 ecosystem (`pyca/cryptography`, `pydantic-core`, B3c)** choose `Send + Sync` (`#[pyclass(frozen)]` or default mutable `&mut self` with atomic `BorrowFlag`) with zero uses of `#[pyclass(unsendable)]` (for `pydantic-core`, verified on `main`; exhaustive check of tag `v2.14.4` is unverified, `B3c.2`), avoiding `PanicException` (`BaseException`) and permanent foreign-thread `Drop` leaks; `pyca/cryptography` lets concurrent overlapping `&mut self` calls raise regular `RuntimeError: Already borrowed` (`alex`, `#12489`). Outside PyO3, CPython's `sqlite3.Connection` (B3c) checks thread identity at runtime with catchable `ProgrammingError` on methods while cleaning up safely on any thread in `connection_dealloc`.
- **Python use-after-close with a custom non-DB-API exception (`trio.ClosedResourceError`, C2d):** unlike built-in `RuntimeError` (`concurrent.futures`, `asyncio.TaskGroup`, `httpx`, `aiohttp`, `confluent-kafka-python`, Trio `Nursery`) and `ValueError` (`io`), Trio defines a dedicated `ClosedResourceError` for resource and channel handles to separate caller-closed handles from peer/external `BrokenResourceError`.
- **Python use-after-close without raising (`requests.Session` C3c, OpenTelemetry Python C4a, `sentry-python` C4b, CPython `logging.Handler` C4c):**
  - `requests.Session` (C3c) and CPython `logging.FileHandler` in `mode='a'` (C4c) silently reopen underlying resources after `close()` (no stated rationale found for either; for `FileHandler`, preserving `delay=True`/append semantics is **Inferred**).
  - OpenTelemetry Python's ended `Span` (C4a) ignores mutators and logs `WARNING` without raising or counting, whereas its shut-down span processors drop, log, and **count** `error.type="already_shutdown"` per `semantic-conventions` `v1.45.0`.
  - `sentry-python`'s `Scope` (C4b) has no closed state at all (`use_scope` relies on detached scopes remaining usable), and `Client.capture_event()` after `client.close()` silently drops without raising, warning, or counting in `record_lost_event`.
  - CPython `logging.StreamHandler` (C4c) catches closed-stream `ValueError` into `handleError()` (never propagating to the caller), and `FileHandler` in `mode='w'` silently drops after `close()` to avoid truncating existing log files (gh-86544).

## Leads that did not hold

- **`rust-prometheus` local metrics as `!Send + !Sync` (A3):** At `v0.14.0`, both `GenericLocalCounter<P>` (`LocalCounter`, `LocalIntCounter`) and `LocalHistogram` are **`Send` and `!Sync`** (via `RefCell`, verified in source and on docs.rs), not `!Send + !Sync`. Moreover, `LocalHistogram` flushes on `Drop`, whereas `GenericLocalCounter` has no `Drop` implementation and loses buffered increments unless `flush()` is called.
- **PyO3 `#[pyclass]` requiring only `Send` on GIL builds (B1):** Since PyO3 `0.23.0` (PR #4566), `#[pyclass]` unconditionally enforces **`Send + Sync`** on both GIL and free-threaded builds unless `unsendable` is specified; furthermore, PyO3 lead maintainer `davidhewitt` opened PR #6631 on 2026-11-28 proposing to deprecate `#[pyclass(unsendable)]` altogether.
- **PyO3 `#[pyclass(unsendable)]` panicking or aborting on cross-thread `Drop` (B1):** Since PR #3176, foreign-thread `tp_dealloc` does *not* panic or abort; it writes an unraisable `RuntimeError` via `sys.unraisablehook` and skips `ManuallyDrop::drop`, **permanently leaking** the Rust value's owned resources. Foreign-thread `tp_traverse` (PR #3689) is a silent no-op for Rust fields.
- **Tom Christie's remark on `requests.Session` (C3a vs C3c):** On `httpx#1317`, `httpx`'s maintainer thought refusing calls on a closed client was "more in line with requests"; checking `requests` `v2.34.2` directly shows `Session.close()` sets no closed flag and subsequent calls silently reopen connection pools.
- **`sentry-python` `Scope` closing on block exit or counting closed-client drops (C4b):** `Scope` has no closed state (`with new_scope()` only resets the `ContextVar` token), and in `sentry-python` `3.0.2` `Client.capture_event()` after `client.close()` is **not** counted in `record_lost_event` / client reports because `sentry-python` `3.0.2` still stores discard counts on `self.transport` (which `close()` sets to `None`) and Sentry's Client Reports spec (`1.26.0`) defines no closed-client discard reason (even after reversing its transport-anchored tracking recommendation in `1.20.0`).

## Leads not examined

- Pre-GitHub `python-dev` / `stdlib-sig` mailing lists and Python 1.x/2.x `fileobject.c` history for `io` (`ValueError`) and `concurrent.futures` (`RuntimeError`), and pre-CPython `pysqlite` commits for `sqlite3.ProgrammingError`.
- Trio's earliest 2016–2017 git rename history prior to `src/trio/_core/_run.py`.
- `urllib3.PoolManager.clear()`'s own rationale for remaining reusable after clear.
- `axum` GitHub issues discussing `!Send` handlers beyond `axum/src/handler/mod.rs` at `axum-v0.8.9`.
- `rust-lang` RFCs on `std::fs::File::close(self)` or `LocalKey::with`.
- `polars` and `orjson` PyO3 bindings (`pyoxigraph`, `fastar`, `pyca/cryptography`, and `pydantic-core` already cover both sides of `unsendable` in PyO3).
- Subclasses in CPython `Lib/logging/handlers.py` (`RotatingFileHandler`, `SocketHandler`, `MemoryHandler`) and `confluent-kafka-python` `Consumer.c` / `Admin.c` beyond `Handle_rk_use_begin`.
- Other Python observability/telemetry clients (`ddtrace`, `structlog`, `prometheus_client`, `statsd`) and OpenTelemetry Python's `_logs` subpackage beyond `_shared_internal.BatchProcessor`: not audited for whether any raises on use-after-close while incrementing a live client-side drop counter.

## Fit

This section was written after the findings above passed the first adversarial review in two rounds. It reports how each comparable's stated rationale and constraints fit this client, and recommends no answer to any open question.

### This client's constraints

Every fit below is weighed against the constraints stated in `docs/specs/transect-client.allium` (at `1d11a27`), `AGENTS.md`, and `CONTEXT.md`:

- **K1 — Settled thread/task rule (`OneThreadOrTaskPerHandle`, open question 27):** a handle is used only by the thread or task that opened it. The Python client states this in documentation and does not check it; how the Rust client holds a caller to it is open (open question 27). (Ticket 26 answer 66's round-2 correction notes that if ticket 33 finds PyO3 itself refuses a use from a second thread, whether "does not check it" still describes that is not settled.)
- **K2 — One behaviour for Rust and Python (`CONTEXT.md` standing guidance; ticket 26 answer 37):** the maintainer counts `OneThreadOrTaskPerHandle` as one behaviour for both clients, differing only in how a caller is held to it. For open question 37 (use after close), Python raising while Rust is open has not yet been weighed against one behaviour.
- **K3 — `NeverFailsNeverBlocks` (`allium:1242–1246`), with open question 37's one settled exception:** opening a handle, closing one, and writing never fail and never block, and a write returns nothing, whatever the state of the confluence, the run, the queue, or the data writer — except that in the Python client a write through a handle whose block has ended raises (settled in open question 37; exception class, counting, and Rust behaviour are open).
- **K4 — `EveryWriteIsCountedOnce` (`allium:1248–1257`) and `DiscardWriteThroughClosedHandle` (`allium:612–620`):** under today's rules, every write not accepted is counted once (except open question 24's cross-confluence write, `allium:1251–1256`) and recorded by `FakeReporterRecordsWrite` when a **fake** run is in force (`run.reporter = fake`, `allium:765–772`), with `confluence.discarded_client_closed` (`surface Diagnostics`, `allium:1378`) counting writes through closed handles. Whether the write through a closed handle that the Python client raises for is still counted is open (open question 37).
- **K5 — Explicit handle and explicit tenant binding (`ClientHandle`, `allium:211–225`; ticket 26 answer 33):** the handle holds `confluence`, an immutable optional `tenant`, and `status: open | closed` (`closed` terminal), holds no rows, and is passed explicitly as an argument (not an ambient thread-local or context variable).
- **K6 — Block shape guidance (`surface Writing` `@guidance`, `allium:1273–1275`):** "A handle is a block: a `with` statement in Python, a guard or a closure scope in Rust."
- **K7 — Crate layering, `unsafe_code = "forbid"`, no panics, and pinned PyO3 (`AGENTS.md` Invariants 1–3; `Cargo.lock`):** `transectpy` depends on `transect`, which depends on `libtransect` (never the reverse, and PyO3 appears only in `crates/transectpy`); `unsafe_code = "forbid"` and the panic family are rejected outside tests in every crate; the workspace pins `pyo3` `0.30.1` with `abi3-py311` (in root `Cargo.toml`, inherited by `crates/transectpy/Cargo.toml`).
- **K8 — Leanings, not facts (`CONTEXT.md`):** ephemeral cloud pods (such as GKE) and DuckDB as a possible local storage engine are leanings, not adopted decisions, and are cited only as leanings.

By `CONTEXT.md`'s rule ("Citing a comparable"), a comparable **justifies** a proposal only with a reason its own authors stated and an argument that the constraints behind that reason hold for this client with no `Inferred` step; otherwise it **informs**. **Every comparable fit verdict below is `informs`.**

### Fit of Group A (Rust: thread/task affinity, async costs, and use-after-close)

- **A1 (Rust stdlib markers: `Send`, `Sync`, `MutexGuard`, `Rc`, `Cell`/`RefCell`, `LocalKey::with`) — `informs`.**
  - *Holds:* Rust's compile-time auto-trait rules (`&T: Send` iff `T: Sync`, `&mut T: Send` iff `T: Send`, `Mutex<T>: Send + Sync` iff `T: Send`), stable `PhantomData` encoding of `!Send` / `!Sync`, and the distinction between one OS thread (`!Send`), no cross-thread shared borrows (`!Sync`), and exclusive single-call-site access (`&mut self`, which blocks concurrent borrows such as across `tokio::join!` branches but does not by itself pin a `Send` handle to one task or thread) apply directly to any Rust API in `crates/transect` (K1, K7).
  - *Does not hold:* Each stdlib type's stated reason rests on a constraint `ClientHandle` does not share: `MutexGuard`'s `!Send` rests on POSIX/Windows unlock-on-owning-thread ABI rules (K5: a handle holds no OS lock); `Rc`'s `!Send + !Sync` rests on non-atomic reference counting; `Cell`/`RefCell`'s `!Sync` rests on unsynchronized interior mutability; `LocalKey::with`'s closure scope rests on thread-local storage whose lifetime is shorter than `'static` (K5: a handle is explicit, not TLS).
- **A2 (`rusqlite::Connection`: `Send + !Sync`, `&mut self` for `transaction`, `close(self)`) — `informs`.**
  - *Holds:* Demonstrates a single-connection explicit handle kept from cross-thread `&T` sharing via `!Sync` while remaining `Send` (so it can move into `spawn_blocking` or across `.await` when owned), and using `&mut self` for operations that must not nest.
  - *Does not hold:* Its stated reasons are specific to C SQLite (`SQLITE_OPEN_NOMUTEX` avoiding per-call C locks, non-thread-safe SQLite C APIs like `errcode`/`last_insert_rowid`, and SQLite's ban on nested transactions), whereas `ClientHandle` is a pure-Rust handle holding no rows and no database connection (K5; DuckDB is a leaning for the data writer's local databases, not for `ClientHandle`, K8). Also, `Send + !Sync` allows sequential moves across threads and sharing via `Arc<Mutex<Handle>>` (A1 `Inferred`), neither of which pins a handle to the thread or task that opened it (K1).
- **A3 (`prometheus` local metrics: `LocalCounter`, `LocalHistogram`, `AFLocalCounter`) — `informs`.**
  - *Holds:* Demonstrates an explicit unsync (`Send + !Sync`) per-worker telemetry handle alongside a `Send + Sync` facade (`AFLocalCounter` via TLS).
  - *Does not hold:* Its stated reasons are reducing cross-thread atomic contention on high-frequency global counters (`#102`), avoiding outer `RefCell` wrappers in TLS (`#251`), and needing `LocalHistogram` to be `Send` (`#116`). `ClientHandle` is not an unsync thread-local aggregation buffer (K5), and `GenericLocalCounter` omits `Drop` flushing, which has no counterpart in `ClientHandle` (which holds no rows).
- **A4 (Async runtime costs: `tokio`, `axum`, `actix-rt`, `monoio`, `glommio`, Without Boats) — `informs`.**
  - *Holds:* The Rust async ecosystem constraints hold directly for callers of `crates/transect`: on multi-threaded work-stealing runtimes (`tokio::spawn`, `axum::Handler`), holding a `!Send` handle across `.await` fails to compile, forcing callers to either end the handle before every `.await` or move to `LocalSet` / `LocalRuntime` / a thread-per-core runtime (`actix-rt`, `monoio`, `glommio`), which their own authors state trades away cross-core work-stealing on unbalanced workloads. By contrast, with a `Send + !Sync` handle, callers on `tokio::spawn` or `axum::Handler` can still hold an owned `Handle` (or `&mut Handle`) across `.await` and are prevented only from holding a shared borrow `&Handle` across `.await` in a `Send` future (`A4`). Likewise, Rust's `mem::forget` rule makes sound async scoped task spawning unavailable today (`tokio#3162`, Without Boats).
  - *Does not hold:* None of these runtimes prescribes how an observability handle should restrict thread/task usage; they establish the caller-side costs each Rust mechanism in K1 imposes.
- **A5 (Rust use-after-close: `rusqlite::Connection::close(self)`, `std::fs::File`, `sqlx::Pool::close(&self)`, `mpsc`, `opentelemetry_sdk::trace::Span`) — `informs`.**
  - *Holds:* Maps the four Rust patterns for post-close behaviour: compile-time impossibility via consuming `close(self)` / `Drop` or closure-scope borrowing (`&Handle` / `&mut Handle`), versus runtime closed state returning `Err(...)` or silently no-oping `()`.
  - *Does not hold:* `rusqlite::Connection::close(self)`'s stated reason is returning fallible SQLite close errors (K3: `CloseClientHandle` never fails); `sqlx::Pool::close(&self)`'s stated reason is graceful teardown on a shared, cloneable connection pool (K1/K5: a handle is single-owner, not shared); `mpsc::Receiver::close`'s stated reason is draining a channel when a detached receiver shuts down; `std::fs::File` and `opentelemetry_sdk::trace::Span` have no stated rationale for their signatures or silent post-end no-op.

### Fit of Group B (PyO3: GIL build, free-threaded build, and alternatives)

- **B1 & B2 (`pyo3` `v0.30.1`: `#[pyclass]` `Send + Sync`, `#[pyclass(unsendable)]`, `Py_GIL_DISABLED`, `abi3`/`abi3t`) — `informs` (and records platform constraints of the repository's pinned PyO3 dependency, K7).**
  - *Holds:* `crates/transectpy` already depends on `pyo3` `v0.30.1` with `abi3-py311` and `unsafe_code = "forbid"` (K7). Consequently, PyO3's compile-time `assert_pyclass_send_sync::<T>()` (unless `unsendable`), its no-lifetime / `'static` requirement on `#[pyclass]`, `#[pymodule]`'s `gil_used = false` default, `BorrowFlag`'s `RuntimeError: Already borrowed` on overlapping mutable borrows, and `#[pyclass(unsendable)]`'s three failure paths (`PanicException` subclassing `BaseException` on foreign-thread access, unraisable `RuntimeError` + permanent Rust value leak on foreign-thread `tp_dealloc`, silent no-op on foreign-thread `tp_traverse`, and PR #6631's active deprecation proposal) directly constrain how `crates/transectpy` wraps any handle exposed by `crates/transect`.
  - *Does not hold:* PyO3's stated reasons for `#[pyclass(unsendable)]` are keeping a `#[pyclass]` from being sent to another thread once `Send` became required (`kngwyu`, `PR #1009`) and exposing Rust structs that are not `Send` (`guide/pyclass-parameters.md` at `v0.30.1`), while `PanicException` inheriting `BaseException` models Rust panics as fatal crashes (`#2783`/`#3918`). Those runtime refusals bear on K1 (open question 27 settled that the Python client documents the single-thread rule and **does not check it**, though ticket 26 answer 66's round-2 correction leaves unsettled whether a PyO3-level refusal still counts as "does not check it"), and conflict with K3 (writes never fail, except for a closed handle in Python) and decision 0004's no-panic boundary goal (`"fail through explicit errors, not panics, and a Rust panic becomes an exception at the PyO3 boundary"` — noting that Invariant 3's Clippy lints check workspace crates rather than PyO3's own `ThreadCheckerImpl::ensure` `assert_eq!`). Likewise, `#[pyclass(unsendable)]` would impose a runtime check that raises `BaseException` and leaks memory on foreign-thread GC (worsened by PEP 703 biased refcounting on free-threaded builds).
- **B3 (PyO3 alternatives & ecosystem: B3a PyO3's documented `Send + Sync` patterns, B3b `pyoxigraph` & `fastar`, B3c `pyca/cryptography`, `pydantic-core`, `sqlite3`) — `informs`.**
  - *Holds:* `pyoxigraph` (7/100 CONSTRUCT queries leaked under `asyncio.to_thread` + `rdflib` cycles) and `fastar` (`PanicException` testing friction on 3.14t) show observed real-world costs of `#[pyclass(unsendable)]` in Python applications. `pyca/cryptography` and `pydantic-core` show PyO3 libraries running with `gil_used = false` and zero `unsendable` classes (for `pydantic-core`, verified on `main`; tag `v2.14.4` unverified, `B3c.2`) (`frozen` for shared/immutable types; default mutable `#[pyclass]` for single-stream stateful types).
  - *Does not hold:*
    - `pyoxigraph`'s stated reason (`Tpt`, `CONTRIBUTOR` on `PyO3/pyo3`, PR `#6631`, `B3b.1`) is exposing non-`Send` query-evaluator iterators (`PyQuerySolutions`), while `PyQueryTriples` (the class involved in `orionbelt-analytics`'s 7/100 leak) uses `unsafe impl Send` on `UngilQueryTripleIter` and remains `Send + !Sync` (`B3b.1`); `fastar` (`B3b.2`) states no rationale and wraps a `!Send` `Box<dyn Read>`. Transect's `ClientHandle` does not wrap an existing `!Send` trait object (`K5`) and cannot use `unsafe impl Send` under `unsafe_code = "forbid"` (`K7`).
    - `pyca/cryptography`'s stated reason (`alex`, `#12489`) accepts raising `RuntimeError: Already borrowed` on simultaneous overlapping `&mut self` calls because concurrent updates to a cipher/hash state have no coherent meaning. On a GIL-enabled build, non-detaching `&mut self` writes invoking no Python callbacks cannot overlap across threads; under `Py_GIL_DISABLED`, `BorrowFlag` raises only on simultaneous overlapping calls (a concurrent breach of K1) while sequential cross-thread misuse passes silently (`B3a`). In Transect, open question 27 settled that Python does not check cross-thread use (K1; ticket 26 answer 66's round-2 correction notes whether a PyO3-level refusal counts as "does not check it" is not settled), and K3 forbids raising on writes (except on a closed handle, open question 37).
    - `pydantic-core`'s stated reason for `frozen` (`davidhewitt`, PR `#1006`) is pickle `__reduce__` via `slf.get()`, and its `SchemaValidator` is an immutable validator meant to be shared across threads (K5: `ClientHandle` has terminal `open -> closed` state and is not shared).
    - `davidhewitt`'s PR `#6631` suggestion (an explicit `ThreadId` check on a `Send + Sync` wrapper) enforces a runtime check, whereas open question 27 settled that Python documents the rule and does not check it (K1); and wrapping a `Send + !Sync` Rust handle in `std::sync::Mutex` to satisfy `assert_pyclass_send_sync` introduces lock acquisition on each call, contending/blocking on concurrent breaches of K1 (while `Mutex::try_lock`, `B3a`, avoids blocking on contention at the cost of choosing an outcome when contended, bearing on K3's "never blocks").
    - CPython `sqlite3`'s stated reasons (wrapper safety and backwards compatibility, research 22 B5) enforce a runtime `ProgrammingError` check (contradicting K1's settled no-check rule in Python and K3), though its `connection_dealloc` shows that finalization can be kept safe on any thread even when methods check thread identity.

### Fit of Group C (Python, use after close: exception type, non-raising alternatives, and counting)

- **C1 (CPython `io`: `ValueError`), C2a (`concurrent.futures.Executor`: `RuntimeError`), C2c (Trio nursery & `asyncio.TaskGroup`: `RuntimeError`), C3a (`httpx`: `RuntimeError`), C3b (`aiohttp`: `RuntimeError`), C5b (`confluent-kafka-python`: `RuntimeError`) — `informs`.**
  - *Holds:* All six are context-managed Python objects (`with` / `async with`) that raise when called after their block ends, matching open question 37's settled Python raise (K3) and K6 (`with` block). For `httpx`, maintainer `lovelydinosaur` (`MEMBER`) cited matching user expectations (`#1317`) when adopting hard enforcement (PR `#1346`).
  - *Does not hold:* All six own underlying OS/native resources or structured-concurrency scopes torn down on `__exit__` (OS file descriptors in `io`, worker pools in `Executor`, child task scopes in `Nursery`/`TaskGroup`, HTTP transports/connection pools in `httpx`/`aiohttp`, and `librdkafka`'s `rd_kafka_t *rk` + background threads in `confluent-kafka-python`), whereas Transect's `ClientHandle` owns none of those (the data writer and local databases belong to `establish`/`Run`, K5). Specifically, in `confluent-kafka-python`, maintainer `k-raina` (`MEMBER`, PR `#2114`) added post-exit `NULL` checks to prevent crashes on a destroyed native handle (while `"deterministic"` `rd_kafka_destroy` in `#1244` was a `CONTRIBUTOR` comment by `mhowlett`, not a maintainer rationale for PR `#2114`), and in `httpx`, the async-task-outliving-`async with` scenario in `#1332` was reported by non-maintainer user `geofft` and synthesized as `Inferred` in C3a (not stated by a maintainer). None of the six states a rationale for choosing `RuntimeError` vs `ValueError` vs a custom exception class, none is bound by a telemetry write-never-fails posture on open handles (all can raise I/O, network, queue, or shutdown errors while open), and none has a live client-side drop counter at the wrapper/API boundary (bearing on K4).
- **C2b (DB-API 2.0 / PEP 249 & `sqlite3`: `ProgrammingError`) and C5a (`duckdb` Python: `ConnectionException`) — `informs`.**
  - *Holds:* Both raise a library-specific subclass of a module-level `Error` base class after `close()`.
  - *Does not hold:* Both are governed by PEP 249 (DB-API 2.0), whose stated reason is letting callers catch every database driver error with one `except Error:` clause, and both wrap native C/C++ database connection pointers whose release avoids UB/segfault (`C5a`), whereas `ClientHandle` holds no database connection (K5; DuckDB is only a leaning for the data writer's local databases, K8). In addition, `sqlite3.Connection`'s `with` block commits or rolls back and does **not** close the connection (`C2b`, unlike Transect's K6 handle block). Transect is not a DB-API driver, whether Transect defines a module-level exception hierarchy is undecided, neither comparable states why it chose its specific subclass (`ProgrammingError` vs `ConnectionException` under `OperationalError`), and neither has a drop-counting surface (K4).
- **C2d (`trio.ClosedResourceError`, `MemorySendChannel`) — `informs`.**
  - *Holds:* A non-DB-API comparable with a synchronous `with` block and non-blocking `send_nowait()` that defines a dedicated custom exception (`trio.ClosedResourceError`) for caller-closed handles, giving callers an unambiguous class to catch without matching `RuntimeError` message strings (contrast C2a `#152915`).
  - *Does not hold:* Its stated reasons are separating caller-closed errors from peer/external errors (`BrokenResourceError` / `OSError`) and avoiding exception translation across layered sockets, streams, and channels (`trio#620`). Transect's `Writing` surface has no external/peer write errors (`NeverFailsNeverBlocks`, K3) and no stacked socket/stream/channel hierarchy (K5), and `MemorySendChannel` has no drop-counting surface (K4).
- **C3c (`requests.Session`), C4a (`opentelemetry-python`), C4b (`sentry-python`), C4c (CPython `logging.Handler`) — `informs`.**
  - *Holds:* C4a and C4b share Transect's embedded-telemetry posture where normal writes do not crash the host application (K3) and where dropped telemetry is counted in diagnostics/self-telemetry (K4). C4a (`opentelemetry-python` `v1.46.1`) is the one comparable surveyed in Group C that owns a live self-telemetry drop counter at the boundary: it separates **object-level post-end misuse** (ended `Span` mutators: ignored + `WARNING`, **not counted**) from **pipeline-level post-shutdown drops** (shut-down processors: dropped + logged + **counted** as `error.type="already_shutdown"` alongside `"queue_full"`).
  - *Does not hold:* All four do **not** raise on use after close, whereas open question 37 settles that the Python client raises (K3). For `opentelemetry-python` (`C4a`), `error.type="already_shutdown"` (`semantic-conventions` `v1.45.0`) applies to **pipeline/processor shutdown** (analogous to `establish` closing/ended in `DiscardWriteWhileClosing`/`DiscardWriteWithoutRun`, not `ClientHandle` close), while ended-`Span` mutators modify a single already-ended telemetry record rather than emitting new rows into tables and have no stated rationale for their non-counting `WARNING` beyond following the OTel Trace API spec's `SHOULD ignore`. `requests.Session` (no stated rationale) and `FileHandler` in `mode='a'` (inferred) silently reopen resources; `sentry-python`'s `Scope` has no closed state and `sentry-python` `3.0.2`'s `Client.close()` tears down `self.transport` (so `record_lost_event` cannot count post-close drops, and Sentry's Client Reports spec `1.26.0` explicitly excludes SDK bugs and defines no closed-client discard reason); CPython `logging.Handler` is not a context manager (closed globally via `atexit`).

## What the findings bear on in the specification

This section reports what the findings above bear on in `docs/specs/transect-client.allium` (at `1d11a27`). It decides nothing, resolves no open question, and recommends no answer.

### 1. Open question 27 and `OneThreadOrTaskPerHandle` (how the Rust client holds a caller to one thread or task)

Open question 27 settles that a handle is used only by the thread or task that opened it, that the Python client states this in documentation and does not check it, and that the maintainer counts this as one behaviour for both clients; how the Rust client holds a caller to it is open. The findings in Group A (extending research 22) and Group B map six Rust approaches (and their async-runtime trade-offs) alongside the PyO3 coupling and wheel-ABI constraints that bear on choosing among them:

1. **What each Rust mechanism actually enforces — and what it misses (`A1`, `A2`, `A3`, `A4`, research 22 A1/A2/A4/A5/A7/C3):**
   - **Documentation only** (today's `"Until decided"` interim, matching Python): imposes zero async runtime restrictions and leaves `Handle` `Send + Sync` (if its fields are), at the cost of zero compile-time enforcement.
   - **`!Send + !Sync`** (e.g., `PhantomData<*const ()>` or `PhantomData<Rc<()>>`): refuses moving the handle to another OS thread (`std::thread::spawn`, `std::thread::scope`, `tokio::spawn`), refuses sharing `&Handle` across threads, and refuses `Arc<Mutex<Handle>>` sharing across threads. **Costs:** (a) holding the handle across `.await` makes the enclosing future `!Send`, breaking `tokio::spawn` and `axum::Handler` (`A4`), so async callers on work-stealing runtimes must either drop the handle before every `.await` or use `LocalSet` / `LocalRuntime` / a thread-per-core runtime (`actix-rt`, `monoio`, `glommio`), losing cross-core work-stealing; (b) it enforces **one OS thread**, not **one task** — on a single-threaded executor (`LocalSet`, `LocalRuntime`, `actix-rt`, `monoio`), multiple tasks on the same thread can still share `Rc<Handle>` via `&self` (or `Rc<RefCell<Handle>>`), and multiple `tokio::join!` branches inside one `!Send` task (including multi-threaded `Runtime::block_on`) can still share `&Handle` (`A1`).
   - **`!Send + Sync`** (like `std::sync::MutexGuard<'_, T>` when `T: Sync`): carries the same async `!Send` cost as `!Send + !Sync` while still permitting `&Handle` to be sent to another OS thread via `std::thread::scope` (`A1`), so it enforces less than `!Send + !Sync` for thread affinity.
   - **`Send + !Sync`** (like `rusqlite::Connection` `A2` and `prometheus`'s `LocalCounter`/`LocalHistogram` `A3`): allows an owned `Handle` (or `&mut Handle`) to be held across `.await` inside `tokio::spawn` and `axum::Handler`, while refusing `&Handle` across threads or across `.await` in `Send` futures (including `tokio::join!` branches inside a `Send` task). **Costs:** allows sequential hand-off of the owned handle to another thread or `tokio::spawn` task, allows wrapping in `Arc<Mutex<Handle>>` to share across threads/tasks (`A1`), and still permits `&self` sharing across `tokio::join!` or `Rc<Handle>` in `!Send` tasks.
   - **`&mut self` write methods (on a `Send` or `!Send` handle, like `sqlx::Connection` in research 22 A7 and `rusqlite::Connection::transaction` `A2`):** enforces exclusive single-call-site access even across `tokio::join!` branches inside both `Send` and `!Send` tasks (`A1`, `A4`). Combined with `Send`, it works across `.await` in `tokio::spawn` while still allowing sequential moves to another thread/task and `Arc<Mutex<Handle>>` wrapping (`A1`); combined with `!Send + !Sync`, it enforces both thread affinity and single-branch exclusivity at the cost of `!Send` across `.await`.
   - **Closure scope (`with_handle(|h| ...)`):** bounds **lexical lifetime** (blocking `'static` spawns and use-after-scope) rather than thread affinity by itself:
     - A *sync* closure (`FnOnce(&Handle)` or `FnOnce(&mut Handle)`, like `LocalKey::with` `A1` and `std::thread::scope` research 22 C3) prevents the borrowed reference from escaping the lexical block or entering `'static` spawns (`std::thread::spawn`, `tokio::spawn`, `spawn_local`), but cannot contain `.await` (`A4`) and still permits non-`'static` cross-thread use via `std::thread::scope` unless `Handle` is also `!Send` (for `&mut Handle`) or `!Sync` (for `&Handle`) (`A1`).
     - An *async* closure/combinator (`async fn with_handle<F>(..., f: F)`) lending `&mut Handle` (with `Handle: Send`) or `&Handle` (with `Handle: Send + Sync`) works across `.await` in a `Send` task without permitting `'static` spawns (`tokio::spawn`, `JoinSet::spawn`), but: (a) with those `Send`/`Sync` bounds, `&mut Handle` can still move to another OS thread via `std::thread::scope`, and `&Handle` can be shared across multiple OS threads via `std::thread::scope` or across concurrent `tokio::join!` branches inside the `Send` task (blocking `std::thread::scope` requires `!Send` for `&mut Handle` or `!Sync` for `&Handle`, reintroducing the `!Send` async runtime cost, `A1`/`A4`); (b) cannot spawn parallel scoped child tasks borrowing the handle (`tokio#3162`, Without Boats `A4`); and (c) must place close/cleanup in `Drop` because any `Future` can be dropped/cancelled before completion (and `mem::forget` can skip `Drop`, RFC 1066).

2. **Coupling between the Rust client's handle type and `crates/transectpy` (`B1`, `B2`, `B3a`, `K7`):**
   - Under Invariant 1 (`transectpy -> transect -> libtransect`), Invariant 2 (`unsafe_code = "forbid"`), and pinned `pyo3` `v0.30.1` (`assert_pyclass_send_sync`), every `#[pyclass]` without `unsendable` must implement **`Send + Sync`** on both GIL and free-threaded builds (`B1`, `B2`).
   - If `crates/transect`'s handle is **`!Send`**, `crates/transectpy` cannot wrap that same Rust type in a `Send + Sync` `#[pyclass]` (not even inside `Mutex` or `Arc`, because `Mutex<T>: Send + Sync` requires `T: Send`, `B3a`). Wrapping it with `#[pyclass(unsendable)]` would: (i) add a runtime thread-ID check that panics into `pyo3_runtime.PanicException` (`BaseException`, not `Exception`) on foreign-thread access, bearing on open question 27's settled Python rule ("states this in documentation and does not check it" — ticket 26 answer 66's round-2 correction leaves unsettled whether a PyO3-level refusal still counts as "does not check it") and contradicting K3 (`NeverFailsNeverBlocks`); (ii) write an unraisable `RuntimeError` and **permanently leak** the Rust handle on foreign-thread GC/deallocation (exacerbated by PEP 703 biased refcounting on free-threaded builds, `B2`); and (iii) depend on a PyO3 feature currently proposed for deprecation (PR `#6631`, `B1`). Avoiding `unsendable` when `crates/transect`'s public handle is `!Send` would require `crates/transect` to expose a `Send + Sync` (or `Send`) inner/alternative representation for `transectpy` (without violating Invariant 1's crate direction) or offloading to a dedicated thread (`B3a`).
   - If `crates/transect`'s handle is **`Send + !Sync`**, it does **not** satisfy `assert_pyclass_send_sync` directly even in a default mutable `#[pyclass]` (because `pyo3` `v0.30.1` requires `T: Send + Sync` unconditionally on every non-`unsendable` `#[pyclass]`, `B1`). Under `unsafe_code = "forbid"` (K7), safe-Rust ways for `crates/transectpy` to bridge it without `unsendable` are: placing it inside an exclusive `Sync` container such as `std::sync::Mutex` (in either a default mutable or `frozen` `#[pyclass]`, since `Mutex<T>: Sync` requires only `T: Send`, whereas `std::sync::RwLock<T>: Sync` requires `T: Send + Sync` and does not satisfy `assert_pyclass_send_sync` for a `Send + !Sync` handle, `B3a`) — introducing lock acquisition on every call, with contention/blocking on concurrent breaches of K1 (or a `try_lock` outcome choice on contention, bearing on K3's never-blocks rule, `B3a`); offloading the handle to a dedicated worker thread behind a `Send + Sync` channel (`B3a`); or `crates/transect` exposing a separate `Send + Sync` representation for `crates/transectpy`.
   - If `crates/transect`'s handle is **`Send + Sync`** and takes **`&mut self`** on write/close methods, `crates/transectpy` can wrap it directly in a default mutable `#[pyclass]` without a `Mutex`. PyO3 performs no thread-ID check: sequential cross-thread misuse passes silently (and on a GIL-enabled build, non-detaching writes that invoke no Python callbacks cannot overlap across threads), whereas simultaneous overlapping `&mut self` calls (on `Py_GIL_DISABLED` free-threaded builds, or on GIL builds if a call detaches or re-enters Python callbacks) raise `RuntimeError: Already borrowed` via `BorrowFlag` (`B1`, `B2`, `B3a`). That concurrent-breach exception bears on K3's never-fails rule and on K1's settled no-check rule in Python (ticket 26 answer 66's round-2 correction notes that whether a PyO3-level refusal still counts as "does not check it" is not settled).
   - If the handle exposed to PyO3 is **`#[pyclass(frozen)]`** over a `Send + Sync` Rust type using lock-free interior mutability for its closed state (`B1`, `B2`, `B3a`), PyO3 performs no runtime thread check, never raises `Already borrowed` or `PanicException`, never leaks on foreign-thread GC on GIL or free-threaded builds, and matches `gil_used = false`. **Costs and couplings:** (i) cross-thread misuse goes unseen and writes from another thread succeed silently (matching ticket 26 answer 66's noted cost, "a breach goes unseen"); (ii) a write on one thread racing `__exit__` / `close()` on another has an unordered check-then-write window unless serialized (contrast `confluent-kafka-python`'s `active_calls` guard in `C5b` or a lock; see research 22 and ticket 26 answer 32); and (iii) exposing a `Send + Sync` handle to `crates/transectpy` either means `crates/transect`'s public Rust handle is itself `Send + Sync` (giving up `!Send`/`!Sync` compile-time enforcement in Rust) or requires `crates/transect` to maintain a separate `Send + Sync` representation/path for `crates/transectpy` under Invariant 1.
   - **If `crates/transect` exposes only a closure-scope API (`FnOnce(&Handle)` / `FnOnce(&mut Handle)` or `async fn with_handle`) with no owned `'static` handle/guard type:** PyO3 rejects `#[pyclass]` structs with lifetime parameters (`'static` required, `B1`), so `crates/transectpy` cannot store a closure-borrowed `&'scope Handle` or `&'scope mut Handle` inside a Python `#[pyclass]` across a `with` block (`__enter__` to `__exit__`). Bridging a Rust-only closure scope to Python's `with` handle therefore requires either an owned `'static` handle/guard representation exposed by `crates/transect` for `crates/transectpy` (under Invariant 1) or driving the closure on a dedicated worker thread behind channels.
   - **Wheel ABI factual context (`B2`):** this workspace's `abi3-py311` feature builds `abi3` wheels on GIL-enabled Python and falls back to version-specific extensions on free-threaded builds; PyO3 `v0.30.1` supports `abi3t` (added in `0.29.0`, PEP 803, Python 3.15+, targeting both GIL and free-threaded builds) alongside version-specific `cp314t` wheels. `MutexExt::lock_py_attached` and `with_critical_section` have no `not(Py_LIMITED_API)` exclusion on `abi3t` (though `with_critical_section` does not yield safe `&mut` access to Rust fields), whereas `PyMutex` and `with_critical_section_mutex` are excluded under `Py_LIMITED_API`.

### 2. Open question 37, `NeverFailsNeverBlocks`, `EveryWriteIsCountedOnce`, `DiscardWriteThroughClosedHandle`, and `FakeReporterRecordsWrite`

Open question 37 settles that in the Python client a write through a handle whose block has ended raises, and leaves open: (a) which exception Python raises, (b) whether that write is still counted, and (c) what the Rust client does.

1. **Which exception the Python client raises (`C1`–`C5`):**
   - **Built-in `RuntimeError`:** used by `concurrent.futures.Executor` (`C2a`), Trio's `Nursery` and `asyncio.TaskGroup` (`C2c`), `httpx.Client` / `AsyncClient` (`C3a`), `aiohttp.ClientSession` (`C3b`), and `confluent-kafka-python`'s `Producer` (`C5b`). No surveyed comparable stated a rationale for `RuntimeError` over `ValueError`. Cost noted in CPython `#152915`: catching plain `RuntimeError` does not distinguish lifecycle-closed errors from unrelated `RuntimeError`s without matching message text.
   - **Built-in `ValueError`:** used by CPython `io` (`IOBase` / `FileIO` / `_pyio`, `C1`), with no stated rationale found in PEP 3116 or `Doc/library/io.rst`.
   - **Custom library exception (either standalone or subclassing a built-in / module base `Error`):** used by Trio resource/channel handles (`trio.ClosedResourceError(Exception)`, `C2d`, with stated reasons in `_exceptions.py` and `trio#620`), DB-API 2.0 drivers (`sqlite3.ProgrammingError` `C2b`, `duckdb.ConnectionException` `C5a`, under PEP 249's single `Error` root), and proposed in CPython `#152915` (`ExecutorShutdownError(RuntimeError)`). Allows unambiguous `except` without message matching, at the cost of requiring callers to import the library's exception class (and, if subclassing a module `Error`, deciding whether Transect exposes an exception hierarchy — currently undecided).

2. **Whether a Python write that raises is still counted (`EveryWriteIsCountedOnce`, `DiscardWriteThroughClosedHandle`, `FakeReporterRecordsWrite`, `C1`–`C5`):**
   - **No comparable surveyed in Group C both raises on use-after-close and keeps a live client-side drop counter at that boundary.** All raising comparables surveyed (`C1`, `C2a`–`C2d`, `C3a`–`C3b`, `C5a`, `C5b`'s CPython wrapper) have no drop-counting surface at that boundary.
   - Among non-raising telemetry comparables with counters, `opentelemetry-python` (`C4a`) counts post-shutdown *processor* drops (`error.type="already_shutdown"`) while **not** counting post-end *Span* mutators, and `sentry-python` `3.0.2` (`C4b`) counts neither (`self.transport` is `None` after `close()`, and Sentry's Client Reports spec `1.26.0` excludes SDK bugs and defines no closed-client discard reason).
   - **Bearing on the specification's rules:** under today's rules (`allium:612–620`, `765–772`, `1248–1257`, `1378`), `DiscardWriteThroughClosedHandle` increments `confluence.discarded_client_closed` and (when `confluence.has_run`) emits `WriteDecided(..., outcome: discarded_client_closed)` for `FakeReporterRecordsWrite`. If Python raises *and* increments `confluence.discarded_client_closed` (and records under a fake reporter), `EveryWriteIsCountedOnce` and `surface Diagnostics` stay intact for closed-handle writes; if Python raises *without* counting, `EveryWriteIsCountedOnce` gains a second exception (alongside open question 24), `confluence.discarded_client_closed` in Python stays zero (unless another path increments it), and a fake reporter would not record the rejected write unless specified otherwise.

3. **What the Rust client does on use after close (`A5`, `K2`, `K3`, `K4`):**
   - **Compile-time prevention (`A5` patterns 1 and 2):** if a Rust handle is uniquely owned (`!Clone`) and closed only by consuming `close(self)` / `Drop` (like `rusqlite::Connection::close(self)` or `std::fs::File`) or lent only by a closure scope (`&Handle` / `&mut Handle`, like `LocalKey::with` or `std::thread::scope`), a write through a closed handle is unrepresentable in safe Rust. Under that shape, `NeverFailsNeverBlocks` ("A write returns nothing") holds with no exception in Rust, `DiscardWriteThroughClosedHandle` cannot trigger from safe Rust code, and `confluence.discarded_client_closed` can only ever be non-zero in Rust if another closed-handle path exists. **Cross-client coupling with Python's runtime close and counting:** combining compile-time prevention in Rust with Python's settled runtime raise (open question 37) means (a) `crates/transectpy` must bridge deterministic `__exit__` close with a Python object that remains alive until GC: for an owned `transect` handle (`close(self)` / `Drop`), dropping it on `__exit__` requires synchronized mutable access (e.g., default mutable `#[pyclass]` or a lock) rather than a lock-free `#[pyclass(frozen)]` closed flag alone (which would otherwise keep the wrapped handle alive until GC unless `transect` also provides a `&self` close path); and if `crates/transect` exposes *only* a closure-scope API (`&'scope Handle` / `&'scope mut Handle`), PyO3's no-lifetime / `'static` restriction (`B1`) prevents storing that borrowed reference in a `#[pyclass]` across `__enter__` to `__exit__`, requiring either an owned `'static` handle/guard exposed by `crates/transect` for `crates/transectpy` (under Invariant 1) or driving the closure on a dedicated worker thread behind channels; and (b) if open question 37 keeps counting Python's closed-handle writes in `confluence.discarded_client_closed` (and recording them via `FakeReporterRecordsWrite`), the discard-recording behaviour lives in `crates/libtransect` (`AGENTS.md`: behaviour belongs in the core), and because `crates/transectpy` may depend only on `crates/transect` (Invariant 1, decision 0003), `crates/transect` must expose a `pub` path for `crates/transectpy` to reach it — making that path part of `crates/transect`'s public crate interface (even if `#[doc(hidden)]`, it remains `pub` in Rust), which bears on decision 0003's goal that Rust and Python hosts see the same API.
   - **Runtime closed state (`A5` patterns 3 and 4):** if the Rust handle remains callable after close (e.g., via a non-consuming `close(&self)` / `close(&mut self)` or cloneable handle):
     - Returning `Result<(), ClosedError>` (like `sqlx::Pool::close(&self)` -> `Error::PoolClosed` or `mpsc::Sender::send` -> `SendError`) would mirror Python's failure loudly, but would change every Rust write's return type and contradict `NeverFailsNeverBlocks` ("A write returns nothing") as written.
     - Discarding and counting without failing (today's `DiscardWriteThroughClosedHandle` rule; compare `opentelemetry_sdk::trace::Span`'s silent `()` no-op after `end(&mut self)` in `A5`, which neither logs nor counts) keeps `NeverFailsNeverBlocks` ("A write returns nothing") in Rust while differing from Python's settled raise (bearing on K2, "one behaviour for Rust and Python", which is the maintainer's to weigh).

### 3. `surface Writing` `@guidance` ("a guard or a closure scope in Rust")

The findings in `A1`, `A4`, and `A5` bear on the specification's guidance that a Rust handle is "a guard or a closure scope" (`allium:1273–1275`):
- **Guard (owned value dropped at end of block, optionally with consuming `close(self)`):** works in both sync and async functions; if `Send`, can be held across `.await` in `tokio::spawn` and `axum::Handler`; prevents use-after-close at compile time if `!Clone` and closed by `Drop` / `close(self)` (`A5`); does not prevent moving an owned `Send` handle into a spawned task (`A1`, `A4`) unless `!Send`, which breaks holding it across `.await` in `Send` futures (`A4`).
- **Sync closure scope (`FnOnce(&Handle)` / `FnOnce(&mut Handle)`):** prevents both escape into `'static` spawns and use-after-scope at compile time (`A1`, `A5`, research 22 C3), but cannot contain `.await` (`A4`) and permits non-`'static` cross-thread use via `std::thread::scope` unless `Handle` is also `!Send` (for `&mut Handle`) or `!Sync` (for `&Handle`) (`A1`) (and, because PyO3 `#[pyclass]` requires `'static`, a closure-only Rust API cannot be stored directly inside a Python `#[pyclass]` across a `with` block without an owned `'static` handle or worker thread, `B1` / §1 item 2).
- **Async closure/combinator (`async fn with_handle` lending `&Handle` or `&mut Handle`):** prevents escape into `'static` spawns and use-after-scope while allowing `.await` inside one task (remaining `Send` when `Handle: Send` for `&mut Handle`, or `Handle: Send + Sync` for `&Handle`, `A4`), but under those `Send`/`Sync` bounds still allows `std::thread::scope` cross-thread use (and `tokio::join!` concurrent sharing for `&Handle`, with blocking `std::thread::scope` reintroducing `!Send` costs, `A1`/`A4`), cannot spawn parallel scoped child tasks borrowing the handle (`tokio#3162`, Without Boats `A4`), must rely on `Drop` for cleanup on cancellation (`mem::forget` excepted, RFC 1066), and because PyO3 `#[pyclass]` requires `'static`, a closure-only Rust API cannot be stored directly inside a Python `#[pyclass]` across a `with` block without an owned `'static` handle or worker thread (`B1` / §1 item 2).

This guidance is not an open question; the findings report these trade-offs and decide nothing about it.
