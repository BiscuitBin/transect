# Research: a client handle shared between threads or tasks

- **Ticket:** `issues/22-research-a-client-handle-shared-between-threads-or-tasks.md`. It bears on the client handle of `docs/specs/transect-client.allium` (`ClientHandle`, `OpenClientHandle`, `CloseClientHandle`, `DiscardWriteThroughClosedHandle`, `AcceptRow`, the surface `Writing` and its guarantee `SharedHandle`). It names open question 27 and resolves it not.
- **Sources read:** on 2026-12-02 (UTC), from 03:14 to 03:25 for the survey and from 03:52 to 04:42 for the sources the first review added, and at 05:31 and 06:06 for those the second review added, over its two rounds, which was 2026-12-01 in the maintainer's local time (UTC−8). The sections below give the UTC date.
- **Web research:** authorised by the maintainer on 2026-12-01 for this ticket, for the agent working it, for its research subagents and for its reviewers. All of it was read-only: nothing was posted, filed or sent. The option the maintainer chose also named the subagents that triage the review's findings.
- **State of this file:** the findings, up to "Leads not examined", passed the first adversarial review in two rounds. The sections after them, from "Weighing the findings, by candidate answer" to the end, were written after it; the second review, also in two rounds, covered the whole file. The fixes from its last round were not reviewed again. Nothing here chooses an answer, edits the specification or answers an open question.

## How the sources were checked

- **Survey.** Three research subagents, each on Claude Opus 5.5, each surveyed one group: Rust threads and async tasks (A), Python threads and asyncio (B), and cross-language rules, block lifetime and users' expectations (C). Each was given leads from the author's memory and from research 16 to check, as claims to test, and fetched every source itself with `curl` or the GitHub CLI, read-only, through one shared tool. The tool saved the text and recorded every fetch, with its pin and its time in UTC, in a manifest, one row for each link exactly as it is cited, including one for each issue or review comment. All of them fetched between 03:14 and 03:25 UTC on 2026-12-02.
- **Pins.** Each subagent looked up the current release in its registry (crates.io, PyPI, GitHub tags and releases, the Rust stable channel) on the day, and pinned every link to a version, a tag or a commit. The exceptions are issue and pull request threads, which have no versions and are cited by comment id where one comment is meant, and two blog posts, each marked unversioned beside its link.
- **Where a quotation was checked.** Source and documentation files were checked against the raw file at their pin. Issue, pull request, review-comment and commit text was checked against the API's `body` field, with CRLF line endings read as LF. A versioned web page was checked against its text with the HTML tags stripped, where inline code appears without backticks.
- **Condensing.** The three reports were condensed into sections A, B and C below, with their section ids kept. Quotations were moved unchanged, each with its `Source:` line before it.
- **Sources added at the first review.** The fixes from the first review added quotations, and two comparables, A9 and C7. The author fetched every source those fixes depend on again, through the same tool, into manifests of its own, between 03:52 and 04:42 UTC on 2026-12-02, over its two rounds; the reviewers' and triagers' own downloads were not used.
- **Sources added at the second review.** The fixes from the second review added quotations and corrected the analysis. The author fetched every source those fixes depend on again, through the same tool, into manifests of its own, at 05:31 and 06:06 UTC on 2026-12-02.
- **Machine check.** Every blockquote that follows a `Source:` line was checked by machine as a substring of the saved text of the very source that line cites, looked up through the manifests. There are 334 blockquotes, from 168 distinct links, and every one matched character for character. A negative control, with one word changed in one quotation and the link changed on another, failed both as it should. The one blockquote without a `Source:` line is open question 27, under "The question", checked against the specification.
- **What the machine check does not cover.** A short phrase quoted inside a sentence was checked by a second script against the saved text and the repository files cited, with whitespace and comment markers collapsed; what it could not pair was checked by hand. The quotations from this repository, in "The question" and "What the specification proposes today", were checked against the worktree at `8e0b4d1`.
- **Speakers.** Each stated why names its speaker and their role. A role comes from the project's own record where one exists (an `authors` field, `CODEOWNERS`, a README's list of maintainers), and otherwise from GitHub's association field (`OWNER`, `MEMBER`, `COLLABORATOR`, `CONTRIBUTOR`, `NONE`) as it reads today, not necessarily as it read when the comment was written. A reason given by a user, a reviewer or a third party is labelled as such and is not the authors' stated why.
- **Guidance and expectation.** A guideline that tells library authors what to do, such as C-SEND-SYNC, is recorded as guidance to authors. A statement of what users expect is reported only where a primary source makes one, with its speaker.
- **Absence.** Where a section says no reason was found, it says where was looked.
- **Earlier research.** Research 16 surveyed some of the same systems (its A2, A3, B1, D3, D4 and T1), and research 19 some others. Nothing here is copied from either: where this file covers the same system, its sources were fetched again at today's pin.

## The question

Open question 27, at `8e0b4d1` (`docs/specs/transect-client.allium`, line 1494):

> 27. May one client handle be used from several threads or tasks at once? Before deciding, search prior art, and weigh what users of the Rust client and users of the Python client would each expect. The research in .scratch/client-spec/research/16-client-shape-and-failure-posture.md informs this; it covers neither asyncio tasks nor that comparison. Until decided, a handle may be used from several threads or tasks at once.

The maintainer asked for this research on 2026-12-01, in ticket 20, answering open question 27 with "Research first". The option read: "As the question asks: a follow-up ticket, written on this branch, searches prior art for asyncio tasks and Rust threads and tasks, and compares what Rust and Python users expect. The question and its interim stay as they are."

The ticket asks five things: what comparable libraries promise for threads, for async tasks, and for a carried per-unit-of-work value such as a tenant; what users of each language are stated to expect; and whether one answer can be the same in both clients.

## What the specification proposes today

From `docs/specs/transect-client.allium` at `8e0b4d1`. Line numbers are that commit's. These are facts about the proposal as written; none of them is under test here.

### The handle

- **One unit of work** (lines 210 to 213, the comment on `ClientHandle`): "What get_client gives application code for one unit of work: a request, a job or a task. It scopes a tenant binding and holds no rows. Many are open at once. It works only inside its block: a write through a handle whose block has ended is discarded and counted."
- **Its state** (lines 214 to 223): a confluence, an optional `tenant` ("an opaque identifier (open question 2)") and a status, `open` then `closed`, with `closed` terminal.
- **A block** (`surface Writing`, guidance, line 1244): "A handle is a block: a `with` statement in Python, a guard or a closure scope in Rust."
- **Opening and closing** (lines 566 to 576). `OpenClientHandle` creates an open handle with the tenant given, if any; its comment reads "Never fails and never blocks, whether or not a run is in force." `CloseClientHandle` requires the handle to be open and closes it.
- **Across a fork** (lines 550 to 562, `InheritedConfluenceCarriesState`): a forked child's copy of the confluence gets an open handle, with the same tenant, for each handle open in the parent at the fork.

### How a write finds its tenant

- **The write may name its own.** Every write rule takes `ApplicationWrites(app, handle, table, values, tenant?)`: the write names a handle, and may name a tenant (lines 589 to 709).
- **The write's tenant wins.** `AcceptRow` and `AcceptRowOnFakeCore` both take `let bound = tenant ?? handle.tenant` (lines 676 and 711), and the comment before `AcceptRow` (line 666) reads: "The tenant is the one the write names, else the one its handle bound." So the handle's tenant is a default that each write may override.
- **A tenant-free table** stores no tenant, and "its handle's tenant is not applied" (lines 666 to 667). A write that names a tenant for one is accepted, and counted and logged as `tenant_dropped` (lines 584 to 586).

### The order of the write rules

The comment at lines 580 to 586: "A write matches exactly one rule below, in this order: the handle's block has ended; no run is in force; the run is closing; the row does not fit; the row is too large; the queue is full; accepted. Each is counted once. None fails, none blocks and none returns anything to the caller."

The first of them, `DiscardWriteThroughClosedHandle` (lines 588 to 596), requires `handle.status = closed`, adds one to the confluence's `discarded_client_closed`, and records the write as decided only "if confluence.has_run".

### The promises on the surface `Writing` (lines 1205 to 1250)

- **`NeverFailsNeverBlocks`** (lines 1216 to 1219): "Opening a handle, closing one and writing never fail and never block, whatever the state of the confluence, the run, the queue or the data writer. A write returns nothing."
- **`SharedHandle`** (lines 1239 to 1241): "Until open question 27 is decided, a handle may be used from several threads or tasks at once."

### A reading of the rules, not a statement in them

These follow from the rules as written. The specification does not state them.

- **The rules name no thread and no task.** The party on the surface is the host process (`facing app: HostProcess`, line 1206). Nothing in the rules says which thread or task opens, writes through or closes a handle, so nothing orders a write on one thread against a close on another. Besides `SharedHandle`, the text that names a thread or a task is the comment on `ClientHandle` (a unit of work may be "a task", line 211), the data writer's own thread (lines 1252 and 1268), other libraries' threads (lines 833 and 875 to 876) and open question 27 (line 1494).
- **A second close has no stated outcome.** `CloseClientHandle` requires an open handle, and the surface `Writing` offers `ApplicationClosesHandle` only `when handle.status = open` (line 1212). No rule matches a close of a closed handle, and the specification does not say what one does.
- **The handle is passed explicitly.** Every write names its handle as an argument; the specification describes no ambient "current handle".

### What the earlier research found

Research 16, under "What the findings bear on", "A handle may be shared between threads", reported: a `metrics` handle registered under a capture is `Send + Sync` and keeps recording into the capture from any thread (T1); the scope guards of `tracing` and `metrics` bear on who may end a scope rather than on sharing a handle (A2, A3); Clippy warns on lock guards held across `.await` (D3); and Python's loggers are shared between threads with no work by the caller (B1). D4 covers Python's `with` and `async with`. Research 19, under "One behaviour for both clients", found that a failure raised on another thread lands there in both languages, and read the rules as saying that, under a fake core, a write while establish is ending comes from another thread or task; its C7 found no primary source stating what Rust or Python users expect of a library's test fake.

This file fetched every source again at today's pins. Where it covers the same system, it does not copy from either file.

## The comparables at a glance

What each comparable shares, how, and whether its authors stated a reason for that choice. "Explicit" means a value the caller holds and passes; "ambient" means a current value looked up per thread or per task. "Stated why" says only whether a reason exists in the authors' own words and where; it says nothing about fit, which is not written yet. Each row condenses its section, and the section governs.

| § | Shared thing | Explicit or ambient | Threads and tasks | Carried value, and a per-call override | After its scope | Stated why found |
| --- | --- | --- | --- | --- | --- | --- |
| A1 | `metrics` handle and local recorder | The handle is explicit; its recorder is chosen at registration from a thread-local override or the global | The handle is `Send + Sync`; the local recorder is per thread, and its guard is `!Send` | A recorder binding fixed at registration; no per-call override | The handle keeps recording into its recorder (Inferred, read from source) | For a thread-local scope, PR #414; none for the `!Send` guard |
| A2 | `tracing` `Span` and its guards | The span is explicit; the current span is ambient, per thread | `Span` is `Clone`, `Send` and `Sync`; at 0.1.44 `Entered` is `Send` and `EnteredSpan` `!Send`; `Instrument` carries a span across `.await` | Span fields; each event may name its own parent | The span closes when its last handle is dropped | For `EnteredSpan`, the source; for the `.await` warning, the docs (PR #769); for a `!Send` `Entered`, issue #698, on the unreleased 0.2 line only |
| A3 | Clippy's `await_holding_*` lints | Not applicable | A lint, not a type rule: flags a lock guard, a `RefCell` borrow or a listed type held across `.await` | Not applicable | Not applicable | Each lint's documentation |
| A4 | tokio `task_local!` | Ambient | Not shared: a value per scope; `tokio::spawn` does not inherit it and needs `Send + 'static`; `spawn_local` runs a `!Send` task on the current thread | A request identifier is the stated use; an inner scope replaces it | `try_with` returns an error; `with` panics | PR #2126; a member on issue #6659; the tutorial, for the `Send` and `'static` bounds; `LocalSet`'s documentation, for `!Send` futures |
| A5 | OpenTelemetry Rust `Context` | Explicit, and made current per thread by `attach` | `Context` is immutable and `Send`, and each value it stores must be `Send + Sync`; `ContextGuard` is `!Send`; `with_context` carries it across polls | Any value; a call may pass its own context | The `Context` stays usable; dropping the guard restores the previous one | PR #239, for the `!Send` guard; the trace API docs (PR #3759), against a guard held across `.await` |
| A6 | Rust API Guidelines C-SEND-SYNC | Guidance to library authors | "Where possible" | Not applicable | Not applicable | None beyond the title |
| A7 | sqlx `Pool` and `Connection` | Explicit | The pool is shared; a connection serves one task at a time (`&mut self`); `acquire` can wait | Not applicable | `acquire` after `close` returns an error | The `Pool` documentation: "for various reasons", for one connection; the database's connection limit, for one shared pool |
| A8 | `reqwest::Client` | Explicit | Meant to be reused; an `Arc` inside; `Send` and `Sync` | Unverified | No scope | The documentation: to reuse its connection pool |
| A9 | `log`'s global logger | Ambient: one per process | The trait requires `Sync + Send`; methods take `&self` | None in the trait | No scope: `'static` | A member on issue #51 (2015) |
| B1 | CPython `logging` `Logger` and `LoggerAdapter` | Explicit | "Intended to be thread-safe" through locks; a call can wait on a handler's lock | `LoggerAdapter`'s `extra`; a call overrides it only with `merge_extra=True` (3.13 and later) | No scope or closed state | PEP 282 states the requirement without a reason; the maintainer, on a fixed `extra` |
| B2 | `with` and `async with` | Explicit | The language does nothing; `async with` may suspend | Not applicable | No language rule: left to each manager | PEP 343, on a fresh manager per statement |
| B3 | `contextvars` and asyncio tasks | Ambient | A current context per thread; a task copies the context at creation unless one is passed (`context=`), and tasks passed the same `Context` share it | `set` shadows a value for the current context only | `reset` with a token from another context raises `ValueError`; a task keeps its copy (Inferred) | PEP 567, against thread-locals in async code; none for that `ValueError` |
| B4 | A new thread's context | Ambient, with an explicit `context=` | A copy of the starter's context only where `thread_inherit_context` is on: by default on free-threaded builds only | `context=` per thread | A copy outlives its block (Inferred) | A core developer's issues and pull request (gh-128555, gh-130010, gh-154549); another's forum post, on consistency with asyncio |
| B5 | `sqlite3` connection | Explicit | Refused at run time from another thread, by default; a call can wait on a locked table up to `timeout` (five seconds by default) | Not applicable | Leaving `with connection:` does not close it; after `close()`, `ProgrammingError` | The 3.4 documentation (older SQLite); the maintainer (the wrapper object, and compatibility) |
| B6 | `asyncio.TaskGroup` against a bare `create_task` | Explicit | One event-loop thread; the group's exit waits for its tasks; a bare task outlives its block | A copy of the creator's context; `context=` per task | `create_task` on a finished group raises `RuntimeError` | gh-90908 ("similar to nurseries in Trio"); gh-93297 |
| C1 | The OpenTelemetry API specification | Explicit | Every Span, instrument and Logger method "MUST be documented" safe "for concurrent use by default" | Span attributes, a later one overwriting; `Emit` takes a Context, else the current one | Calls after `End` are ignored (SHOULD) | Two reviewers' reasons, adopted by the author of PR #104; issue #4867 for the rewording; none for ignoring calls after `End` |
| C2 | The OpenTelemetry context specification | Explicit or implicit, per language | An immutable `Context`; the current context follows one execution unit | Context-scoped attributes (OTEP 4931): an item's own attribute wins | `Detach` restores the previous context | OTEP 0066; OTEP 4931 |
| C3 | Rust `std::thread::scope` | Explicit | Shared within the scope (`Scope` is `Sync`; `spawn` takes `&'scope self`); a spawned closure must be `Send` and may not outlive `'scope`; the end of the scope waits for every thread | Not applicable | Refused at compile time | RFC 3151; RFC 1066 |
| C4 | Trio nurseries | The nursery is explicit; per-request values are ambient (`contextvars`) | Not thread-safe; the block waits for its tasks | `contextvars`, inherited by nursery tasks (not by system tasks) and copied into worker threads | `RuntimeError` on a closed nursery | Trio's design document; its author's post |
| C5 | What users expect | Not applicable | Not applicable | Not applicable | Not applicable | No primary source found |
| C6 | Go `context.Context` | Explicit; passed as an argument, and stored in a struct only in a "rare case" (`net/http`, for backward compatibility) | "Safe for simultaneous use by multiple goroutines" | `WithValue` derives a new context; a caller overrides per call | A cancelled context stays usable and reports why | The Go blog, 2014 and 2021 |
| C7 | Sentry's SDK scopes | Ambient, per execution context | Copy-on-write forks; the isolation scope holds the current execution context's data and SHOULD be forked at a request, a job or a task (one per execution context is the unmerged RFC's wording); the deprecated model started a new thread from the main hub | A per-request isolation scope; data passed with one capture wins | A `withScope` fork is discarded when its callback returns | The SDK specification; RFC 0122 (an unmerged draft) |

## A. Rust: threads and async tasks

How Rust libraries let one handle, guard, context or client be used from several threads or async tasks, and why. Every source was read on 2026-12-02 (UTC).

Pins, from today's registries: `metrics` 0.25.1 and `metrics-util` 0.21.0, `tracing` 0.1.44 and `tracing-core` 0.1.36, `tokio` 1.54.1, `opentelemetry` 0.33.1, `sqlx` 0.9.1 and `reqwest` 0.13.5 (crates.io `max_stable_version`), each checked against the repository's tag. Current stable Rust is 1.100.1 (static.rust-lang.org's stable channel); rust-clippy has a `rust-1.100.0` tag and no `rust-1.100.1` tag, so Clippy is read at `rust-1.100.0`. The Rust API Guidelines are read at `97a0969`, the head of `master` today.

The `tracing` repository has at least four lines that must not be confused. The tag `tracing-0.1.44` is the released crate. `main` (at `8d4d4d6`, version 0.1.44 in its `Cargo.toml`) holds changes made since the release. `master` (at `74fc079`, version 0.2.0) is the unreleased 0.2 line. A branch `v0.2.x` (at `134f937`, also version 0.2.0 in `tracing/Cargo.toml`) is the base of PR #2488 (A2); how it relates to `master` was not checked.

### A1. `metrics` handles and local recorders (`metrics` 0.25.1, `metrics-util` 0.21.0)

A metrics facade: macros register a `Counter`, `Gauge` or `Histogram` handle with the current recorder, which is a thread-local override if one is set and otherwise the process-wide global. Read 2026-12-02 (UTC).

**What it does.** The handle is an explicit value holding a type-erased, reference-counted backend:

Source: https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics/src/handles.rs
> #[derive(Clone)]
> #[must_use = "counters do nothing unless you use them"]
> pub struct Counter {
>     inner: Option<Arc<dyn CounterFn + Send + Sync>>,
> }

Source: https://docs.rs/metrics/0.25.1/metrics/struct.Counter.html
> §impl Send for Counterwhere

Source: https://docs.rs/metrics/0.25.1/metrics/struct.Counter.html
> §impl Sync for Counterwhere

The process-wide recorder must be `Sync`:

Source: https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics/src/recorder/mod.rs
> pub fn set_global_recorder<R>(recorder: R) -> Result<(), SetRecorderError<R>>
> where
>     R: Recorder + Sync + 'static,

The override is ambient and per thread:

Source: https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics/src/recorder/mod.rs
> thread_local! {
>     static LOCAL_RECORDER: Cell<Option<NonNull<dyn Recorder>>> = Cell::new(None);
> }

Source: https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics/src/recorder/mod.rs
> /// This only applies as long as the closure is running, and on the thread where `with_local_recorder` is called. This
> /// does not extend to other threads, and so is not suitable for capturing metrics in asynchronous code where multiple
> /// threads are involved.

The guard form, `set_default_local_recorder`, is documented for a single-threaded runtime, and a handle stays with the recorder it was registered under:

Source: https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics/src/recorder/mod.rs
> /// This function is suitable for capturing metrics in asynchronous code, particularly when using a single-threaded
> /// runtime. Any metrics registered prior to the returned guard will remain attached to the recorder that was present at
> /// the time of registration, so this cannot be used to intercept existing metrics.

Source: https://docs.rs/metrics/0.25.1/metrics/struct.LocalRecorderGuard.html
> §impl<'a> !Send for LocalRecorderGuard<'a>

The test recorder in `metrics-util` hands out handles cloned from its registry's `Arc`s (that the registry's storage is atomic is Inferred from the type name `AtomicStorage`; that type was not read):

Source: https://github.com/metrics-rs/metrics/blob/metrics-util-v0.21.0/metrics-util/src/debugging.rs
>         self.inner.registry.get_or_create_counter(&key, |c| Counter::from_arc(c.clone()))

**The stated why.** For a thread-local scope: `tobz` (MEMBER; the crate's `authors` field at the tag names Toby Lawrence, and that this login is that person is Inferred), opening PR #414, which added local recorders:

Source: https://github.com/metrics-rs/metrics/pull/414
> It works on a thread-local basis so one instance of using a local recorder never conflicts with another.

Source: https://github.com/metrics-rs/metrics/pull/414
> As the local recorder override only applies to the current thread, the recorder can use something like `RefCell` internally, and entirely avoid locks, concurrent data structures, atomics, and so on.

For the guard form: its contributor, `mateiidavid` (CONTRIBUTOR, not a maintainer), in PR #523; and `tobz` (MEMBER) on issue #502, which asked for it:

Source: https://github.com/metrics-rs/metrics/pull/523
> In asynchronous contexts, especially where single-threaded runtimes are used, using locally scoped recorders can be cumbersome since `with_local_recorder` does not support async execution (unless the closure itself spawns a runtime).

Source: https://github.com/metrics-rs/metrics/issues/502#issuecomment-2271669326
> Yeah, using the local recorder with async code is indeed painful.

The released sentence on a single-threaded runtime follows, with small changes, a review suggestion by `tobz` (MEMBER) on PR #523:

Source: https://github.com/metrics-rs/metrics/pull/523#discussion_r1786743884
> /// This function is suitable for capturing metrics in asynchronous code, in particular
> /// when using a single-threaded runtime.

The guard's doc comment states why it exists, which is to clear the stored pointer at scope end:

Source: https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics/src/recorder/mod.rs
> /// accessed by the macros. This guard ensures that the pointer we store to the reference is cleared when the guard is
> /// dropped, so that it can't be used after the closure has finished, even if the closure panics and unwinds the stack.

**Inferred.** `LocalRecorderGuard` is `!Send` because both its fields are: `prev_recorder: Option<NonNull<dyn Recorder>>`, and `phantom: PhantomData<&'a dyn Recorder>`, since `Recorder` has no `Sync` bound. The `PhantomData` is there for the lifetime, per the struct's doc comment, not as a marker against `Send` (read from source, not compiled). A handle registered under a local recorder keeps its `Arc` and so goes on recording into that recorder's storage from any thread it is moved or cloned to, and after the guard is dropped; this follows from `Send + Sync` and the `Arc`, and was read from source, not run. A built-in counter's `increment` is a single atomic add:

Source: https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics/src/atomics.rs
>         let _ = self.fetch_add(value, Ordering::Release);

On 32-bit targets that `AtomicU64` is `portable-atomic`'s, whose `fallback` feature the manifest at the tag enables (`portable-atomic` 1.11.1 per the repository's lockfile at the tag; a build elsewhere may resolve another 1.x):

Source: https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics/src/atomics.rs
> #[cfg(target_pointer_width = "32")]
> pub use portable_atomic::AtomicU64;

Source: https://github.com/taiki-e/portable-atomic/blob/v1.11.1/src/lib.rs
> inline assembly. Otherwise synchronizes using global locks.

So the add does not wait on a 64-bit target, and on a 32-bit target only where the platform has 64-bit atomic instructions; elsewhere it takes a global lock (Inferred, read from source; `is_lock_free` was not run on any target).

**No stated rationale found.** For why the guard is `!Send`: the `LocalRecorderGuard` and `set_default_local_recorder` doc comments at the tag; the bodies, comments and review comments of PR #523, PR #414 and issue #502; the 0.25.1 `CHANGELOG.md`; tracker searches `repo:metrics-rs/metrics LocalRecorderGuard Send` and `repo:metrics-rs/metrics local recorder thread` (results read by title; none discusses `Send` on the guard).

**Constraints.**
1. Explicit or ambient: the handle is an explicit value; the recorder it binds to is chosen at registration from an ambient thread-local (or the global).
2. How sharing is made safe: the handle requires `Send + Sync` of its backend through the trait-object bound; the built-in backend uses atomics. Whether a call can block depends on the recorder: the facade promises nothing, and only the atomics were read.
3. Per-unit-of-work value: a recorder binding, fixed at registration; labels belong to the key. A per-call override of the recorder through the same handle: none exists in `handles.rs` (read in full).
4. Use after scope: the lifetime `'a` refuses at compile time a recorder dropped before its guard. After the guard is dropped, the macros use the previous recorder; a handle registered earlier is unaffected (Inferred, above).

**Costs and dissent.** The PR that added the guard was reviewed for nesting order. `tobz` asked that the guard restore the previous recorder, as `tracing`'s `DefaultGuard` does, because otherwise:

Source: https://github.com/metrics-rs/metrics/pull/523#issuecomment-2386952189
> we would be clearing out any previously-set local records.

`mateiidavid` (CONTRIBUTOR) then showed that dropping an outer guard before an inner one could later restore a recorder that had since been dropped, in a test named `it_will_segfault`, and listed options without settling on one (comment 2389078754). None of the PR's later comments, review comments or reviews addresses this, and the released `Drop` at the tag restores one saved pointer (read from source and the GitHub API; the example was not compiled or run); research 16 (A3) recorded the hazard as not addressed:

Source: https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics/src/recorder/mod.rs
>         LOCAL_RECORDER.with(|local_recorder| local_recorder.replace(self.prev_recorder.take()));

**Unverified.** What happens when a task holding the guard moves between worker threads: no source states it, and no test was compiled. Whether a third-party recorder's handle can block.

### A2. `tracing`: `Span`, `Entered`, `EnteredSpan`, `Instrument`, and `DefaultGuard` (`tracing` 0.1.44, `tracing-core` 0.1.36)

Structured, span-based diagnostics. A `Span` is a handle; entering it makes it the subscriber's current span on that thread. Read 2026-12-02 (UTC).

**What it does.** A `Span` is explicit and may be shared:

Source: https://github.com/tokio-rs/tracing/blob/tracing-0.1.44/tracing/src/span.rs
> //!     <code>Span</code>s are <code>Clone</code>, <code>Send</code>, and
> //!     <code>Sync</code>, it is entirely valid for multiple threads to enter the
> //!     same span concurrently.

Its enter guards differ. In the released 0.1.44, `Span::enter`'s `Entered` holds only a reference and is `Send`; `Span::entered`'s `EnteredSpan` is `!Send`:

Source: https://github.com/tokio-rs/tracing/blob/tracing-0.1.44/tracing/src/span.rs
> pub struct Entered<'a> {
>     span: &'a Span,
> }

Source: https://docs.rs/tracing/0.1.44/tracing/span/struct.Entered.html
> §impl<'a> Send for Entered<'a>

Source: https://docs.rs/tracing/0.1.44/tracing/span/struct.EnteredSpan.html
> §impl !Send for EnteredSpan

The docs warn against `Span::enter` across `.await`, and name `in_scope` and `Instrument` as the carriers:

Source: https://github.com/tokio-rs/tracing/blob/tracing-0.1.44/tracing/src/span.rs
>     /// `Span::enter` should be used very carefully or avoided entirely. Holding
>     /// the drop guard returned by `Span::enter` across `.await` points will
>     /// result in incorrect traces. For example,

Source: https://github.com/tokio-rs/tracing/blob/tracing-0.1.44/tracing/src/instrument.rs
>     /// The attached [`Span`] will be [entered] every time the instrumented
>     /// [`Future`] is polled or [`Drop`]ped.

`WithSubscriber` is the async carrier for a subscriber rather than a span:

Source: https://github.com/tokio-rs/tracing/blob/tracing-0.1.44/tracing/src/instrument.rs
>     /// The attached [`Subscriber`] will be set as the [default] when the returned
>     /// [`Future`] is polled.

The dispatcher's scoped default is a different guard. `tracing-core`'s `set_default` returns `DefaultGuard`, which is `Send`:

Source: https://docs.rs/tracing-core/0.1.36/tracing_core/dispatcher/struct.DefaultGuard.html
> §impl Send for DefaultGuard

Its drop writes back into whichever thread's state it runs on:

Source: https://github.com/tokio-rs/tracing/blob/tracing-core-0.1.36/tracing-core/src/dispatcher.rs
>         let prev = CURRENT_STATE.try_with(|state| state.default.replace(self.0.take()));

**The stated why.** For `EnteredSpan`'s `!Send`, in the source at the tag (project text, no individual speaker):

Source: https://github.com/tokio-rs/tracing/blob/tracing-0.1.44/tracing/src/span.rs
> /// Sending an `EnteredSpan` guard between threads cannot cause memory unsafety.
> /// However, it *would* result in incorrect behavior, so we add a
> /// `PhantomNotSend` to prevent it from being sent between threads. This is
> /// because it must be *dropped* on the same thread that it was created;
> /// otherwise, the span will never be exited on the thread where it was entered,
> /// and it will attempt to exit the span on a thread that may never have entered
> /// it. However, we still want them to be `Sync` so that a struct holding an
> /// `Entered` guard can be `Sync`.

For the `.await` warning: `hawkw` (MEMBER; signs PR #1001 as Eliza Weisman, whom `tracing`'s `Cargo.toml` lists first under `authors`), in PR #769, which added the section:

Source: https://github.com/tokio-rs/tracing/pull/769
> - Add a new section to the `Span::enter` docs that explains why

Source: https://github.com/tokio-rs/tracing/pull/769
> it should be avoided in async code, and suggests alternatives.

and the docs' own reason (later clarified by PR #2010, `arifd`, CONTRIBUTOR):

Source: https://github.com/tokio-rs/tracing/blob/tracing-0.1.44/tracing/src/span.rs
>     /// point, the current scope is _exited_, but values in that scope are
>     /// **not** dropped (because the async block will eventually resume
>     /// execution from that await point). This means that _another_ task will
>     /// begin executing while _remaining_ in the entered span. This results in
>     /// an incorrect trace.

For `Entered` itself: `hawkw` (MEMBER) wanted it `!Send` and called the change breaking:

Source: https://github.com/tokio-rs/tracing/issues/698
> We should consider making `Entered` `!Send`. _Technically_, this is a breaking change, but the current behavior is incorrect.

The same issue, and PR #1001's body, give why it is incorrect:

Source: https://github.com/tokio-rs/tracing/issues/698
> This would cause the original thread to never exit the span,. and the thread to which the `Entered` guard was sent would exit a span that it never observed an enter for.

PR #1001 did so, merged into `master`, and the 0.2 breaking-changes tracking issue lists it as done:

Source: https://github.com/tokio-rs/tracing/issues/923
> - [x] Make `Entered` `!Send` (#698)

Source: https://github.com/tokio-rs/tracing/blob/74fc079d2308a959d3a17907b3ba592ffd0a98f7/tracing/src/span.rs
>     /// impl AssertSend for Entered<'_> {}
>     /// ```
>     _not_send: PhantomNotSend,

For `DefaultGuard`: the reporter, `bgw` (NONE, a user), stated the defect; `hawkw` (MEMBER) answered for 0.2, named the cost of one 0.1 fix, a guard that handles being sent across threads, and named a non-breaking alternative:

Source: https://github.com/tokio-rs/tracing/issues/2482
> However, because `DefaultGuard` is `Send`, that may be a different thread local.

Source: https://github.com/tokio-rs/tracing/issues/2482#issuecomment-1439101937
> We should definitely make the guard `!Send` in v0.2.x.

Source: https://github.com/tokio-rs/tracing/issues/2482#issuecomment-1439101937
> I agree that the potential performance penalty for making the guard handle the case where it's sent across threads is quite unfortunate, especially if it's paid in all uses of the scoped dispatcher API...

Source: https://github.com/tokio-rs/tracing/issues/2482#issuecomment-1439101937
> Alternative approaches include adding a new version of the `set_default` API in v0.1.x (under a different name) that returns a `!Send` guard, and deprecating `set_default` in favor of that.

`Span::entered` and `EnteredSpan` came later, in PR #1252 by `matklad` (CONTRIBUTOR), whose title and body speak of simplifying the common case of entering a span at once, and say nothing about threads or `.await`.

**Inferred.** `Entered` stays `Send` in 0.1.x because the change is breaking and the fix landed only on the unreleased 0.2 line; no source says this in one place.

**No stated rationale found.** Why #1001 was not backported to 0.1.x: commit history of `tracing/src/span.rs` up to `tracing-0.1.44` (subjects filtered for `await`, `async`, `enter`, `instrument` and `send`; of the eight matches, the one naming `!Send`, #2073, concerns the `log` feature making futures `!Send`, per its commit message, not `Entered`); tracker searches `repo:tokio-rs/tracing PhantomNotSend` and `repo:tokio-rs/tracing Entered Send in:title`.

**Constraints.**
1. Explicit or ambient: a `Span` is an explicit value; "the current span" is ambient, per thread, kept by the subscriber. Events default to it.
2. How sharing is made safe: `Span` is `Clone + Send + Sync`, entering takes `&self`; the guards' thread rule is enforced by `!Send` for `EnteredSpan` only. Whether entering can block depends on the subscriber: Unverified.
3. Per-unit-of-work value: a span carries fields, and each event may name its own parent:

Source: https://github.com/tokio-rs/tracing/blob/tracing-0.1.44/tracing/src/lib.rs
> //! event. Optionally, the, [target] and [parent span] may be overridden. If the
> //! target and parent span are not overridden, they will default to the
> //! module path where the macro was invoked and the current span (as determined
> //! by the subscriber), respectively.

4. Use after scope: a span stays open while any handle lives, and dropping the last one closes it:

Source: https://github.com/tokio-rs/tracing/blob/tracing-0.1.44/tracing/src/span.rs
> //! If there is only a single handle with the capacity to exit a span, dropping
> //! that handle "closes" the span, since the capacity to enter it no longer
> //! exists.

An `Entered` held across `.await` compiles, and the docs say it gives an incorrect trace; an `EnteredSpan` held across `.await` makes the future `!Send` (both Inferred from the auto traits, not compiled).

**Costs and dissent.** PR #2488 (`bgw`, NONE), against the `v0.2.x` branch, to make `DefaultGuard` `!Send` is open, and says:

Source: https://github.com/tokio-rs/tracing/pull/2488
> As discussed in #2482, we should mark `DefaultGuard` as `!Send`. **This is a breaking API change.**

Guards dropped out of order leave the wrong default in place, an issue open since 2021 (#1657, `lilyball`, CONTRIBUTOR):

Source: https://github.com/tokio-rs/tracing/issues/1657
> Dropping `DefaultGuard`s in a different order than they were created will leave the wrong dispatch active.

Since the release, `main` has added a Clippy suggestion (PR #3463, `WaterWhisperer`, CONTRIBUTOR, merged; not in 0.1.44):

Source: https://github.com/tokio-rs/tracing/blob/8d4d4d6ceaba222a1fcf94d98f030d2970a26611/tracing/src/span.rs
>     /// Additionally, the [`clippy::await_holding_invalid_type`] lint may be
>     /// used to detect cases where code holds a span guard across an `.await`
>     /// point.

**Unverified.** Whether entering a span can block under the common subscribers.

### A3. Clippy `await_holding_lock`, `await_holding_refcell_ref`, `await_holding_invalid_type` (rust-clippy `rust-1.100.0`)

Lints, in the `suspicious` group, that flag a value held across an `.await`. Read 2026-12-02 (UTC).

**What it does.** `await_holding_lock` flags a `std::sync` or `parking_lot` `MutexGuard` held across `.await`; `await_holding_refcell_ref` a `RefCell` `Ref` or `RefMut`; `await_holding_invalid_type` any type the user lists in `clippy.toml`:

Source: https://github.com/rust-lang/rust-clippy/blob/rust-1.100.0/clippy_lints/src/await_holding_invalid.rs
>     ///   { path = "OtherCustomLockType", reason = "Relies on a thread local" }

**The stated why.** In each lint's "Why is this bad?" (project documentation, no individual speaker):

Source: https://github.com/rust-lang/rust-clippy/blob/rust-1.100.0/clippy_lints/src/await_holding_invalid.rs
>     /// The Mutex types found in [`std::sync`](https://doc.rust-lang.org/stable/std/sync/) and
>     /// [`parking_lot`](https://docs.rs/parking_lot/latest/parking_lot/) are
>     /// not designed to operate in an async context across await points.

Source: https://github.com/rust-lang/rust-clippy/blob/rust-1.100.0/clippy_lints/src/await_holding_invalid.rs
>     /// `RefCell` refs only check for exclusive mutable access
>     /// at runtime. Holding a `RefCell` ref across an await suspension point
>     /// risks panics from a mutable ref shared while other refs are outstanding.

Source: https://github.com/rust-lang/rust-clippy/blob/rust-1.100.0/clippy_lints/src/await_holding_invalid.rs
>     /// There are some types which are perfectly safe to use concurrently from
>     /// a memory access perspective, but that will cause bugs at runtime if
>     /// they are held in such a way.

**Inferred.** None.

**No stated rationale found.** Not applicable for the lints themselves; the pull requests that introduced them were not read.

**Constraints.**
1. Explicit or ambient: the lints look at values held in an `async` body, explicit or not.
2. Safety: a lint, not the type system; the compile still succeeds. The lock lint's why says only that those mutex types are not designed for use across await points; it does not say whether the held lock blocks other tasks.
3. Per-unit-of-work value: not applicable.
4. Use after scope: not applicable.

**Costs and dissent.** Both lock and `RefCell` lints document false positives for explicitly dropped guards (rust-clippy issues #6446 and #6353, named in the lint text; not fetched).

**Unverified.** None. The `suspicious` group warns by default:

Source: https://github.com/rust-lang/rust-clippy/blob/rust-1.100.0/README.md
> | `clippy::suspicious`  | code that is most likely wrong or useless                                           | **warn**      |

### A4. tokio `task_local!` and `tokio::spawn` (`tokio` 1.54.1; tokio-rs/website at `71cdb38`)

An async runtime. `task_local!` gives an ambient value scoped to a future; `tokio::spawn` starts a task that may run on another thread and outlive its caller. Read 2026-12-02 (UTC).

**What it does.** A value is set for the duration of one future or closure, and dropped at its end:

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/task/task_local.rs
>     /// On completion of `scope`, the task-local will be dropped.

Outside a scope, `try_with` returns an error and `with` panics:

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/task/task_local.rs
>     /// If the task-local with the associated key is not present, this
>     /// method will return an `AccessError`. For a panicking variant,
>     /// see `with`.

A spawned task must be `Send` and `'static`, and is not guaranteed to finish:

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/task/spawn.rs
>         F: Future + Send + 'static,

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/task/spawn.rs
>     /// There is no guarantee that a spawned task will execute to completion.
>     /// When a runtime is shutdown, all outstanding tasks are dropped,
>     /// regardless of the lifecycle of that task.

Whether a spawned task leaves the calling thread depends on the runtime:

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/task/spawn.rs
>     /// spawned task may execute on the current thread, or it may be sent to a
>     /// different thread to be executed. The specifics depend on the current

`spawn_local` runs a task that need not be `Send` on the current thread, inside a `LocalSet` or a local runtime; it still needs `'static`:

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/task/local.rs
>     /// Spawns a `!Send` future on the current [`LocalSet`] or [`LocalRuntime`].

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/task/local.rs
>     pub fn spawn_local<F>(future: F) -> JoinHandle<F::Output>
>     where
>         F: Future + 'static,

Source: https://github.com/tokio-rs/website/blob/71cdb3858fbb943843e8cf0e8baf547fe22180f7/content/tokio/tutorial/spawning.md
> When you spawn a task on the Tokio runtime, its type's lifetime must be `'static`. This
> means that the spawned task must not contain any references to data owned
> outside the task.

Source: https://github.com/tokio-rs/website/blob/71cdb3858fbb943843e8cf0e8baf547fe22180f7/content/tokio/tutorial/spawning.md
> If a single piece of data must be accessible from more than one task
> concurrently, then it must be shared using synchronization primitives such as
> `Arc`.

**The stated why.** For scoped task-locals: PR #2126, opened by `LucioFranco` (MEMBER), whose example is a request identifier:

Source: https://github.com/tokio-rs/tokio/pull/2126
> The goal for task-local storage is to be able to provide some ambiant context in
> an asynchronous context. One primary use case is for distributed tracing style
> systems where a request identifier is made available during the context of a
> request / response exchange.

Source: https://github.com/tokio-rs/tokio/pull/2126
> `join!` multiplexes the execution of both branches on the same runtime task.
> Given this, if `REQUEST_ID` is scoped by the runtime task, the request ID would
> leak across the request / response exchange processing.

Source: https://github.com/tokio-rs/tokio/pull/2126
> This is not a theoretical problem, but was hit repeatedly in practice.

For no inheritance by `spawn`: `Darksonn` (MEMBER), on issue #6659:

Source: https://github.com/tokio-rs/tokio/issues/6659#issuecomment-2194050128
> Tokio task locals do not support inheritance, and it's not possible to add inheritance to them. Their design is fundamentally tied to scopes, and task inheritance would not work with that assumption.

Earlier, on PR #2126 itself, `seanmonstar` (MEMBER) asked whether a spawned task could inherit a scope such as `REQUEST_ID`, and the PR's author, `LucioFranco` (MEMBER), answered:

Source: https://github.com/tokio-rs/tokio/pull/2126#issuecomment-575315685
> That is not directly possible to do since that would require us to know dynamically all the scopes set on the stack. The real solution is as a user to know what task locals you might want to propagate and set them explicitly on spawn.

Source: https://github.com/tokio-rs/tokio/pull/2126#issuecomment-575315685
> I think this is ok to keep it this way since this is _task_ locals and this behavior is the same with thread locals.

For the `Send` bound, the tutorial (project documentation, no individual speaker):

Source: https://github.com/tokio-rs/website/blob/71cdb3858fbb943843e8cf0e8baf547fe22180f7/content/tokio/tutorial/spawning.md
> Tasks spawned by `tokio::spawn` **must** implement `Send`. This allows the Tokio
> runtime to move the tasks between threads while they are suspended at an
> `.await`.

For the `'static` bound, the same tutorial:

Source: https://github.com/tokio-rs/website/blob/71cdb3858fbb943843e8cf0e8baf547fe22180f7/content/tokio/tutorial/spawning.md
> When we say that a value is `'static`, all that means is that it would not be
> incorrect to keep that value around forever. This is important because the
> compiler is unable to reason about how long a newly spawned task stays around.
> We have to make sure that the task is allowed to live forever, so that Tokio
> can make the task run as long as it needs to.

For `LocalSet`, its documentation (project documentation, no individual speaker):

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.54.1/tokio/src/task/local.rs
>     /// In some cases, it is necessary to run one or more futures that do not
>     /// implement [`Send`] and thus are unsafe to send between threads. In these
>     /// cases, a [local task set] may be used to schedule one or more `!Send`
>     /// futures to run together on the same thread.

**Inferred.** A value borrowed from a closure scope cannot be moved into `tokio::spawn`, because of the `'static` bound; only an owned or reference-counted value can. A task-local set around a caller is not visible inside a task it spawns.

**No stated rationale found.** Not applicable for the `Send` and `'static` bounds: the tutorial states both reasons, above.

**Constraints.**
1. Explicit or ambient: ambient. The value lives in a thread-local that the scope's future sets at each poll:

Source: https://github.com/tokio-rs/tokio/pull/2126
> `tokio::task_local` will define a new thread-local. The future returned from
> `scope` will set this thread-local at the start of `poll` and unset it at the
> end of `poll`.

2. How sharing is made safe: it is not shared; each scope has its own value, and across tasks the tutorial points to `Arc` and synchronization. Reading the value does not block (Inferred: a thread-local access).
3. Per-unit-of-work value: yes, a request identifier is the stated use. An inner `scope` replaces it for its own future (the type's own example nests scopes). The value is read by code, not passed to calls, so no per-call override exists in `task_local.rs` (Inferred).
4. Use after scope: `try_with` returns `AccessError`, `with` panics.

**Costs and dissent.** The PR's own stated disadvantage:

Source: https://github.com/tokio-rs/tokio/pull/2126
> The primary disadvantage of this strategy is that the "set and forget" pattern
> with thread-locals is not possible.

On PR #2126 itself, `carllerche` (MEMBER) suggested that "inheritable" locals might be better factored in with structured concurrency (#1879) and asked for `Matthias247`'s view; `Matthias247` (CONTRIBUTOR) favoured inheritance, naming Kotlin's `CoroutineContext` (not examined), while expecting it to need a different design, and in the same comment preferred explicit parameter passing to task-locals. These are a member's suggestion and a contributor's view, not tokio's stated why:

Source: https://github.com/tokio-rs/tokio/pull/2126#issuecomment-575336266
> It might make more sense to factor in "inheritable" locals w/ "structured concurrency" (#1879).

Source: https://github.com/tokio-rs/tokio/pull/2126#issuecomment-575471801
> I think `scope`s inheriting properties from their parent scopes makes a lot of sense. That can contain task locals, scheduler settings, etc. Kotlin does the same for `CoroutineContext` by default. If we would want to do that, we would however likely need a different design.

Source: https://github.com/tokio-rs/tokio/pull/2126#issuecomment-575471801
> Oh, and on the question whether task-locals should be supported at all: I'm rather a fan of explicit parameter passing than implicit. It's easier to understand and easier to test.

Issue #6659's reporter (`junderw`, NONE, a user) asked for inheritance; it was declined.

**Unverified.** None beyond the Inferred lines.

### A5. OpenTelemetry Rust `Context` and `ContextGuard` (`opentelemetry` 0.33.1)

The OpenTelemetry API's propagation context: an immutable map of values, made current per thread. Read 2026-12-02 (UTC).

**What it does.**

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry/src/context.rs
> /// [`Context`]s are immutable, and their write operations result in the creation
> /// of a new context containing the original values and the new specified values.

Source: https://docs.rs/opentelemetry/0.33.1/opentelemetry/context/struct.Context.html
> §impl Send for Context

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry/src/context.rs
>     /// Replaces the current context on this thread with this context.

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry/src/context.rs
>     // Ensure this type is !Send as it relies on thread locals
>     _marker: PhantomData<*const ()>,

Source: https://docs.rs/opentelemetry/0.33.1/opentelemetry/context/struct.ContextGuard.html
> §impl !Send for ContextGuard

The `attach` and `ContextGuard` docs in `context.rs` at the tag say nothing about `.await` (a grep of `context.rs` for `await` finds only test code). The trace API's documentation in `tracer.rs` at the tag does warn against it, and PR #239 describes the case it made the guard `!Send` for; both are under "The stated why". For async code, `FutureExt::with_context` sets the context around each poll:

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry/src/context/future_ext.rs
>     /// When the wrapped type is a future, stream, or sink, the attached context
>     /// will be set as current while it is being polled.

**The stated why.** `jtescher` (MEMBER; listed as an emeritus Maintainer in the README at the tag), in PR #239, which made the guard `!Send`:

Source: https://github.com/open-telemetry/opentelemetry-rust/pull/239
> This may cause inconsistent and buggy behavior as `ContextGuard`s rely on thread locals, this change causes the compiler to catch this case by marking the guard as `!Send` though a phantom type that is `!Send`.

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/README.md
> * [Julian Tescher](https://github.com/jtescher), Maintainer

The trace API's documentation at the tag gives a second reason, one that holds without the guard leaving its thread. It was added by PR #3759 (https://github.com/open-telemetry/opentelemetry-rust/pull/3759), by `darkraider01` (MEMBER; not listed among the README's maintainers or approvers at the tag), merged on 2026-10-05 by `scottgerring` (a Maintainer in the README at the tag):

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry/src/trace/tracer.rs
> /// Pass a [`Context`] explicitly to [`Tracer::start_with_context`] when you
> /// want to choose a span's parent. To make a context current within async
> /// code, use [`FutureExt::with_context`]. Do not hold a [`Context::attach`]
> /// guard or a [`mark_span_as_active`] guard across an `.await`: while the
> /// task is suspended, unrelated code on the same thread could see that
> /// context as current.

**Inferred.** `!Send` keeps a guard from moving to another thread, which rules out holding one across an `.await` in a future that must be `Send`, such as one given to `tokio::spawn` (A4). It does not rule out the same-thread case the documentation above describes, in a future that need not be `Send`.

**No stated rationale found.** For `Context` being `Send + Sync`: the `Context` doc comment at the tag gives none beyond immutability.

**Constraints.**
1. Explicit or ambient: both. `Context` is an explicit value; `attach` makes it the ambient current context of the thread, read by `Context::current()`.
2. How sharing is made safe: the map is immutable (writes make a new one), and every value stored in it must be `Send + Sync`; a stored value may synchronise itself, as a span stored in a context does, behind a `Mutex` that span operations through the context lock (`inner.lock()`, read from source); the guard is `!Send`. Blocking: Unverified for `attach` and `current`.

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry/src/context.rs
>     pub fn with_value<T: 'static + Send + Sync>(&self, value: T) -> Self {

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry/src/trace/context.rs
>     /// Mutable span inner that requires synchronization
>     inner: Option<Mutex<global::BoxedSpan>>,
3. Per-unit-of-work value: yes, any typed value. A call may name its own context instead of the current one:

Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry/src/trace/tracer.rs
>     fn start_with_context<T>(&self, name: T, parent_cx: &Context) -> Self::Span

4. Use after scope: dropping the guard restores the previous current context; the `Context` value remains usable. A guard cannot leave its thread (compile time).

**Costs and dissent.** Out-of-order guard drops needed a rewrite to a stack: PR #2378 by `bantonsson` (CONTRIBUTOR; an Approver in the README at the tag):

Source: https://github.com/open-telemetry/opentelemetry-rust/pull/2378
> This PR changes the single _current_ `Context` to a more robust stack that is resilient to out of order and overlapping `Context` scopes.

**Unverified.** Whether `attach` or `current` can block.

### A6. Rust API Guidelines, C-SEND-SYNC (rust-lang/api-guidelines at `97a0969`)

Guidance to library authors, not a statement of what users expect. Read 2026-12-02 (UTC).

**What it does.**

Source: https://github.com/rust-lang/api-guidelines/blob/97a0969cb07fe4cabb0eed8a56234053f47d83dc/src/interoperability.md
> ## Types are `Send` and `Sync` where possible (C-SEND-SYNC)

Source: https://github.com/rust-lang/api-guidelines/blob/97a0969cb07fe4cabb0eed8a56234053f47d83dc/src/interoperability.md
> In types that manipulate raw pointers, be vigilant that the `Send` and `Sync`
> status of your type accurately reflects its thread safety characteristics.

**The stated why.** None beyond the rule's place in the "Interoperability" chapter.

**Inferred.** None.

**No stated rationale found.** The C-SEND-SYNC section of `src/interoperability.md` at the commit. The guideline's history was not searched.

**Constraints.** 1 to 4: not applicable; it is a rule for authors, with the caveat "where possible".

**Costs and dissent.** None found; not searched. Inferred, as a cross-reference: A2 (`EnteredSpan`) and A5 (`ContextGuard`) each mark a guard `!Send` on purpose where `Send` would be memory-safe but behave incorrectly.

**Unverified.** None.

### A7. sqlx `Pool` and `Connection`: a comparable that refuses sharing one connection (`sqlx` 0.9.1)

An async SQL toolkit. A connection is used by one task at a time; the pool is the shared value. Read 2026-12-02 (UTC).

**What it does.** Connection methods take `&mut self`, and the trait requires `Send` only:

Source: https://github.com/launchbadge/sqlx/blob/v0.9.1/sqlx-core/src/connection.rs
> pub trait Connection: Send {

Source: https://github.com/launchbadge/sqlx/blob/v0.9.1/sqlx-core/src/connection.rs
>     fn ping(&mut self) -> impl Future<Output = Result<(), Error>> + Send + '_;

Source: https://github.com/launchbadge/sqlx/blob/v0.9.1/sqlx-core/src/pool/mod.rs
> /// `Pool` is `Send`, `Sync` and `Clone`. It is intended to be created once at the start of your
> /// application/daemon/web server/etc. and then shared with all tasks throughout the process'
> /// lifetime.

Acquiring can wait:

Source: https://github.com/launchbadge/sqlx/blob/v0.9.1/sqlx-core/src/pool/mod.rs
> /// The pool has a maximum connection limit that it will not exceed; if `acquire()` is called
> /// when at this limit and all connections are checked out, the task will be made to wait until
> /// a connection becomes available.

**The stated why.** In the `Pool` doc comment (project documentation, no individual speaker). For one connection it gives no reasons beyond "for various reasons":

Source: https://github.com/launchbadge/sqlx/blob/v0.9.1/sqlx-core/src/pool/mod.rs
> /// A single database connection (in general) cannot be used by multiple threads simultaneously
> /// for various reasons, but an application or web server will typically need to execute numerous
> /// queries or commands concurrently

Source: https://github.com/launchbadge/sqlx/blob/v0.9.1/sqlx-core/src/pool/mod.rs
> /// You could place the connection in a `Mutex` but this will make it a huge bottleneck.

For one pool shared by the whole application, the database server's connection limit, with callers waiting:

Source: https://github.com/launchbadge/sqlx/blob/v0.9.1/sqlx-core/src/pool/mod.rs
> /// Instead, with a connection pool, clients are made to wait in a fair queue for a connection to
> /// become available; by using a single connection pool for your whole application, you can ensure
> /// that you don't exceed the connection limit of your database server while allowing response
> /// time to degrade gracefully at high load.

**Inferred.** The `&mut self` receivers make the compiler refuse two concurrent uses of one connection.

**No stated rationale found.** For `&mut self` on `Connection`: `connection.rs` and `pool/mod.rs` at the tag. The tracker was not searched.

**Constraints.**
1. Explicit or ambient: explicit (a pool, and a connection acquired from it).
2. How sharing is made safe: refused by the type system for a connection; the pool is reference-counted. `acquire` can wait.
3. Per-unit-of-work value: a checked-out connection is one task's for its use. Per-call override: not applicable.
4. Use after scope: after `Pool::close`, `acquire` returns an error:

Source: https://github.com/launchbadge/sqlx/blob/v0.9.1/sqlx-core/src/pool/mod.rs
> /// connection is being closed), you can call [Pool::close] which causes all waiting and subsequent
> /// calls to [Pool::acquire] to return [Error::PoolClosed], and waits until all connections have

**Costs and dissent.** Not searched.

**Unverified.** Whether the concrete connection types are `Sync`.

### A8. `reqwest::Client`: an explicit, cloneable client meant to be shared (`reqwest` 0.13.5)

An HTTP client. Optional lead. Read 2026-12-02 (UTC).

**What it does.**

Source: https://github.com/seanmonstar/reqwest/blob/v0.13.5/src/async_impl/client.rs
> /// You do **not** have to wrap the `Client` in an [`Rc`] or [`Arc`] to **reuse** it,
> /// because it already uses an [`Arc`] internally.

**The stated why.** In the doc comment (project documentation, no individual speaker):

Source: https://github.com/seanmonstar/reqwest/blob/v0.13.5/src/async_impl/client.rs
> /// The `Client` holds a connection pool internally to improve performance
> /// by reusing connections and avoiding setup overhead, so it is advised that
> /// you create one and **reuse** it.

**Inferred.** None.

**No stated rationale found.** Not applicable.

**Constraints.** 1: explicit. 2: an `Arc` around shared state; blocking: Unverified. 3: per-request settings were not read: Unverified. 4: not applicable (no scope).

**Costs and dissent.** Not searched.

**Unverified.** None. `Client` is `Send` and `Sync`:

Source: https://docs.rs/reqwest/0.13.5/reqwest/struct.Client.html
> §impl Send for Client

Source: https://docs.rs/reqwest/0.13.5/reqwest/struct.Client.html
> §impl Sync for Client

### A9. The `log` facade's global logger (`log` 0.4.35)

A logging facade: its macros call one process-wide logger, set once. Optional; added at the first review. Read 2026-12-02 (UTC).

**What it does.** Every logger must be `Sync + Send`, and the logger is a `'static` reference shared by every thread:

Source: https://github.com/rust-lang/log/blob/v0.4.35/src/lib.rs
> pub trait Log: Sync + Send {

Source: https://github.com/rust-lang/log/blob/v0.4.35/src/lib.rs
> pub fn set_logger(logger: &'static dyn Log) -> Result<(), SetLoggerError> {

Source: https://github.com/rust-lang/log/blob/v0.4.35/src/lib.rs
> pub fn logger() -> &'static dyn Log {

**The stated why.** `alexcrichton` (MEMBER), in 2015, answering a request to let `log` take `&mut self` (issue #51); the bounds are the same at 0.4.35:

Source: https://github.com/rust-lang/log/issues/51#issuecomment-125662452
> Each instance of `Log` can be shared among many threads concurrently (due to the global nature), hence the required `Send` and `Sync` bounds. The only kind of reference that can be shared among threads is `&T`, so for as little overhead as possible the trait signature is `&self` instead of `&mut self`.

Source: https://github.com/rust-lang/log/issues/51#issuecomment-125662452
> If you need a mutable borrow (such as for mutating inner fields), you can use a `Mutex<T>` which will grant you mutable access once locked (and also indicates that your logger is threadsafe)

**Inferred.** The trait requires `Sync + Send`, not a lock. A `Mutex`, the way the stated why suggests for a logger that mutates its fields, can make a log call wait while another thread holds it; how other implementations synchronise was not read. The facade itself promises nothing about blocking.

**No stated rationale found.** Not applicable for the bounds.

**Constraints.**
1. Explicit or ambient: ambient; the macros look up the one global logger.
2. How sharing is made safe: `Sync + Send` on the trait and `&self` on its methods, so an implementation synchronises itself. Whether a call can block is the implementation's (Inferred, above).
3. Per-unit-of-work value: none in the `Log` trait or the global logger (read in `lib.rs`); per-call metadata was not read.
4. Use after its scope ends: no scope; the logger is `'static`.

**Costs and dissent.** The request in issue #51 (`Geal`, NONE, a user) was for a logger holding a `TcpStream`; the answer was a `Mutex`. Not searched further (tracker search `repo:rust-lang/log "Sync + Send"`, results read by title).

**Unverified.** None beyond the Inferred line.

**What Rust users expect, across group A.** No primary source found that states what Rust users expect of a handle shared between threads or tasks. Looked in: the doc comments and pull request threads above. The statements found are guidance to authors (A6, A3) or authors' reasons (A1, A2, A4, A5, A7, A9). Issue #502 (`asmello`, NONE) and issue #6659 (`junderw`, NONE) are users' requests, each from one user.

## B. Python: threads and asyncio

What CPython and its standard library do and say, and why, when one logger, context manager, context, thread, connection or task is shared across threads or tasks, or outlives its block. Every source was read on 2026-12-02 (UTC).

Pins, looked up on 2026-12-02 (UTC, from `date -u`): CPython's newest release tag is `v3.15.2` (`gh api repos/python/cpython/tags`; `v3.16.0a2` is a pre-release). PEPs are read at python/peps `11c90dd248b4d144a8ded297c40d14685087730f`, the head of `main` on that date. Every source below was read on 2026-12-02 (UTC). Issue and pull request pages are unversioned; their text is the body or comment at the read time. Roles come from CPython's `.github/CODEOWNERS` at `v3.15.2` where it names the speaker, otherwise from GitHub's `author_association`.

Source: https://github.com/python/cpython/blob/v3.15.2/.github/CODEOWNERS
> Doc/**/logging*               @vsajip
> Lib/logging/                  @vsajip

Source: https://github.com/python/cpython/blob/v3.15.2/.github/CODEOWNERS
> **/contextvars*                     @1st1

Source: https://github.com/python/cpython/blob/v3.15.2/.github/CODEOWNERS
> Lib/asyncio/                  @1st1 @asvetlov @kumaraditya303 @willingc

Source: https://github.com/python/cpython/blob/v3.15.2/.github/CODEOWNERS
> Lib/sqlite3/                  @erlend-aasland

### B1. CPython `logging`: `Logger`, handler locks and `LoggerAdapter(extra=…, merge_extra=…)` (CPython 3.15.2; PEP 282 at python/peps `11c90dd`)

The standard library's logging package: named `Logger` objects, handlers that each hold a lock, and `LoggerAdapter`, a caller-built value that adds fixed `extra` fields to every call. Read 2026-12-02.

**What it does**

The docs say the module is meant to be thread-safe through two kinds of lock:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/logging.rst
> The logging module is intended to be thread-safe without any special work
> needing to be done by its clients. It achieves this through using threading
> locks; there is one lock to serialize access to the module's shared data, and
> each handler also creates a lock to serialize access to its underlying I/O.

`Handler.handle` takes the handler's lock around `emit`:

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/logging/__init__.py
>         if rv:
>             with self.lock:
>                 self.emit(record)

A grep for `_lock` across `Lib/logging/__init__.py` at `v3.15.2` finds the module lock taken in configuration, handler registration and removal, `getLogger`, cache clearing, `getChildren` and `isEnabledFor`. Of the functions on a log call's path that were read (`Logger.log`, `_log`, `makeRecord`, `Logger.handle`, `callHandlers`, `Handler.handle`, `isEnabledFor`), only `isEnabledFor` takes it, and only when the level cache misses; the handler list is walked without it:

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/logging/__init__.py
>         try:
>             return self._cache[level]
>         except KeyError:
>             with _lock:

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/logging/__init__.py
>                 # Replace the list instead of mutating it in place, so that
>                 # callHandlers() can iterate it without a lock (gh-79366).
>                 handlers = self.handlers.copy()

`LoggerAdapter` carries a caller-supplied `extra` mapping. By default a call's own `extra` is ignored; with `merge_extra=True` (added in 3.13) both are merged and the call's keys win:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/logging.rst
>    Returns an instance of :class:`LoggerAdapter` initialized with an
>    underlying :class:`Logger` instance, an optional dict-like object (*extra*),
>    and an optional boolean (*merge_extra*) indicating whether or not
>    the *extra* argument of individual log calls should be merged with
>    the :class:`LoggerAdapter` extra.
>    The default behavior is to ignore the *extra* argument of individual log
>    calls and only use the one of the :class:`LoggerAdapter` instance

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/logging/__init__.py
>         By default, LoggerAdapter objects will drop the "extra" argument
>         passed on the individual log calls to use its own instead.
>
>         Initializing it with merge_extra=True will instead merge both
>         maps when logging, the individual call extra taking precedence
>         over the LoggerAdapter instance extra

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/logging/__init__.py
>         if self.merge_extra and kwargs.get("extra") is not None:
>             if self.extra is not None:
>                 kwargs["extra"] = {**self.extra, **kwargs["extra"]}
>         else:
>             kwargs["extra"] = self.extra

The cookbook names the ambient alternatives for per-request fields, a `threading.local` read by a `Filter`, and `contextvars`:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/howto/logging-cookbook.rst
> Since Python 3.7, the :mod:`contextvars` module has provided context-local storage
> which works for both :mod:`threading` and :mod:`asyncio` processing needs. This type
> of storage may thus be generally preferable to thread-locals.

**The stated why**

Thread safety without user action is a requirement in PEP 282 (authors Vinay Sajip and Trent Mick; Vinay Sajip, `@vsajip`, is the CODEOWNER of `Lib/logging/`). The PEP states the requirement, not a reason for it:

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0282.rst
> The logging system should support thread-safe operation without
> any special action needing to be taken by its users.

Why the module lock is re-entrant, in a source comment (author not recorded in the file):

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/logging/__init__.py
> #_lock is used to serialize access to shared data structures in this module.
> #This needs to be an RLock because fileConfig() creates and configures
> #Handlers, and so might arbitrary user threads. Since Handler code updates the
> #shared dictionary _handlers, it needs to acquire the lock. But if configuring,
> #the lock would already have been acquired - so we need an RLock.

Why `LoggerAdapter` ignores a call's `extra` by default, from `@vsajip` (CODEOWNER, logging) in the issue that later led to `merge_extra`:

Source: https://github.com/python/cpython/issues/76913#issuecomment-1234296465
> The `LoggerAdapter` is for when you have a fixed set of `extra` values to be passed each time - you then pass those to the `LoggerAdapter` constructor.

Source: https://github.com/python/cpython/issues/76913#issuecomment-1235900109
> But then the `extra` information as a whole varies from call to call, and so the normal thing to do then is to use `Logger`.

`@vsajip` then accepted an opt-in flag that leaves the default alone, and did not backport it:

Source: https://github.com/python/cpython/issues/76913#issuecomment-1591234487
> OK, I'll look at a PR along these lines.

Source: https://github.com/python/cpython/issues/76913#issuecomment-2003180186
> 3.13 (not yet released). It's a behaviour change, so not backported to earlier versions.

The pull request's author (`romuald`, CONTRIBUTOR) gave the reason for the flag:

Source: https://github.com/python/cpython/pull/107292
> By default, LoggerAdapter objects ignores all `extra=` parameter used in the individual log methods, which may be confusing for some users.

Why a handler may block, from the cookbook (CPython docs; `Doc/**/logging*` is owned by `@vsajip`):

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/howto/logging-cookbook.rst
> Sometimes you have to get your logging handlers to do their work without
> blocking the thread you're logging from. This is common in web applications,
> though of course it also occurs in other scenarios.

**Inferred**

- From `with self.lock: self.emit(record)`: a log call that reaches a handler waits while another thread holds that handler's lock, for as long as the other thread's `emit` runs. The docs do not say "block" of the locks themselves; the cookbook says handlers' I/O can block.
- `LoggerAdapter` takes no lock and keeps `extra` as a plain attribute; `process` builds a new dict per call when merging, so concurrent calls do not write to the adapter's own `extra`.

**No stated rationale found**

For the per-handler lock design and for "thread-safe" as a requirement: PEP 282 at the pin (section "Thread Safety" states it without a reason), `Doc/library/logging.rst` "Thread Safety" at `v3.15.2`, and the comments in `Lib/logging/__init__.py` at `v3.15.2` beyond the RLock comment above.

**Constraints**

In-process library, global registry of named loggers; handlers do the I/O synchronously in the calling thread unless a `QueueHandler` is used (cookbook, "Dealing with handlers that block").

1. Explicit or ambient: explicit. A `Logger` is fetched by name from a process-wide registry and held by the caller; a `LoggerAdapter` is built and held by the caller. The cookbook's ambient alternatives (`threading.local`, `contextvars`) are left to the user.
2. How sharing is made safe: locks (one module `RLock`; one `RLock` per handler). A call can block on a handler lock while another thread emits, and inside `emit` on I/O (Inferred above for the lock; the cookbook for I/O). The docs warn of deadlock when `emit` calls back into locking APIs:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/logging.rst
>       .. warning:: This method is called after a handler-level lock is acquired, which
>          is released after this method returns. When you override this method, note
>          that you should be careful when calling anything that invokes other parts of
>          the logging API which might do locking, because that might result in a
>          deadlock. Specifically:

3. Per-unit value and override: `LoggerAdapter.extra` carries fixed fields. A call overrides them only when the adapter was built with `merge_extra=True` (3.13+), and then the call's keys win; by default a call's `extra` is dropped.
4. Use after its scope: a `Logger` or `LoggerAdapter` has no scope or closed state. A closed `FileHandler` opened in mode `'w'` does not emit; in other modes it reopens the file:

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/logging/__init__.py
>         If stream is not open, current mode is 'w' and `_closed=True`, record
>         will not be emitted (see Issue #42378).

**Costs and dissent**

- The default that drops a call's `extra` was disputed from the issue's opening in 2018 until the opt-in flag in 3.13. A user's statement of expectation (the reporter, a migrated bpo account, MANNEQUIN), not a stated why:

Source: https://github.com/python/cpython/issues/76913#issuecomment-1093775462
> I expect extras are merged. More precisely, I expect local extra override the ones given in \_\_init__

The maintainer's first answer:

Source: https://github.com/python/cpython/issues/76913#issuecomment-1093775470
> This is not a bug, so I have closed the PR and am closing the issue. You might expect extras to be merged, but you can either pass extras in the constructor (as you have observed) or by subclassing LoggerAdapter and overriding the process method to do what you need.

A later user (NONE):

Source: https://github.com/python/cpython/issues/76913#issuecomment-1305607422
> And for maintainers: even if the docs will be updated it still will be an unintuitive behavior.

- What Python users expect of a logger shared between threads: no primary source found (looked in the logging docs and cookbook at `v3.15.2`, PEP 282, and gh-76913). The statements above are individual users' statements about `extra`, not about threads.

**Unverified**

- Whether any CPython logging lock is held across I/O other than inside `Handler.handle` (only `Handler.handle`, `isEnabledFor`, `FileHandler.emit` and the module-lock comment were read).
- The reason behind "Issue #42378" for the closed `'w'` handler; that issue was not read.

### B2. `with` and `async with` (CPython 3.15.2 reference; PEP 343 and PEP 492 at python/peps `11c90dd`)

The language statements that open a block around a context manager object. Read 2026-12-02.

**What it does**

The statement guarantees `__exit__` once `__enter__` returned:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/reference/compound_stmts.rst
> The :keyword:`with` statement guarantees that if the :meth:`~object.__enter__`
>       method returns without an error, then :meth:`~object.__exit__` will always be
>       called.

Its expansion binds the target and never unbinds it:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/reference/compound_stmts.rst
>     try:
>         TARGET = value
>         SUITE

A context manager may also be driven without the statement:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/reference/datamodel.rst
> execution of the block of code.  Context managers are normally invoked using the
> :keyword:`!with` statement (described in section :ref:`with`), but can also be
> used by directly invoking their methods.

`async with` (PEP 492, author Yury Selivanov) is the same protocol with enter and exit methods that may suspend:

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0492.rst
> An *asynchronous context manager* is a context manager that is able to
> suspend execution in its *enter* and *exit* methods.

What a manager does after its block is left to the manager. `contextlib` describes three kinds:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/contextlib.rst
> Most context managers are written in a way that means they can only be
> used effectively in a :keyword:`with` statement once. These single use
> context managers must be created afresh each time they're used -
> attempting to use them a second time will trigger an exception or
> otherwise not work correctly.

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/contextlib.rst
> Files are an example of effectively single use context managers, since
> the first :keyword:`with` statement will close the file, preventing any
> further IO operations using that file object.

**The stated why**

PEP 343 (authors Guido van Rossum and Alyssa Coghlan) gives the purpose:

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0343.rst
> This PEP adds a new statement "with" to the Python language to make
> it possible to factor out standard uses of ``try/finally`` statements.

and why a fresh manager per statement is the norm, naming threads:

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0343.rst
> Many context managers (such as files and generator-based contexts)
> will be single-use objects. Once the ``__exit__()`` method has been
> called, the context manager will no longer be in a usable state
> (e.g. the file has been closed, or the underlying generator has
> finished execution).
>
> Requiring a fresh manager object for each with statement is the
> easiest way to avoid problems with multi-threaded code and nested
> with statements trying to use the same context manager. It isn't
> coincidental that all of the standard library context managers
> that support reuse come from the threading module - they're all
> already designed to deal with the problems created by threaded
> and nested usage.

**Inferred**

- From the expansion: after the block, the name bound by `as` still refers to whatever `__enter__` returned, so code can keep using it; what happens then is that object's own behaviour.

**No stated rationale found**

For any language rule on an object used after `__exit__`: none exists in `Doc/reference/compound_stmts.rst` ("The with statement", "The async with statement") or `Doc/reference/datamodel.rst` ("With Statement Context Managers") at `v3.15.2`, or in PEP 343 or PEP 492 at the pin. The language makes no rule; the source shows it is left to each manager.

**Constraints**

Language feature since Python 2.5 (PEP 343) and 3.5 (`async with`, PEP 492).

1. Explicit or ambient: explicit. The manager is an expression's value; the `as` target is an ordinary name.
2. How sharing is made safe: the language does nothing. PEP 343 says a fresh object per statement avoids threaded and nested misuse, and that the reusable standard managers are the threading primitives. `contextlib` separates re-entrancy from thread safety:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/contextlib.rst
> Note also that being reentrant is *not* the same thing as being thread safe.
> :func:`redirect_stdout`, for example, is definitely not thread safe, as it
> makes a global modification to the system state by binding :data:`sys.stdout`
> to a different stream.

   Whether a call blocks depends on `__enter__`/`__exit__`; `async with` may suspend in both.
3. Per-unit value and override: none in the language. Not applicable.
4. Use after the block: no language rule. By library: a closed file refuses further I/O; a `@contextmanager` object refuses a second `with`, though the documentation and the source at the tag disagree on the exception; re-entrant and reusable managers (`threading.RLock`, `threading.Lock`, `redirect_stdout`) accept further use. The documentation shows a `RuntimeError`:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/contextlib.rst
> Context managers created using :deco:`contextmanager` are also single use
> context managers, and will complain about the underlying generator failing
> to yield if an attempt is made to use them a second time::

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/contextlib.rst
>     >>> with cm:
>     ...     pass
>     ...
>     Traceback (most recent call last):
>         ...
>     RuntimeError: generator didn't yield

   The source deletes the manager's arguments before it advances the generator:

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/contextlib.py
>     def __enter__(self):
>         # do not keep args and kwds alive unnecessarily
>         # they are only needed for recreation, which is not possible anymore
>         del self.args, self.kwds, self.func
>         try:
>             return next(self.gen)
>         except StopIteration:
>             raise RuntimeError("generator didn't yield") from None

   Inferred, read from source and not run at 3.15.2: a second `with` fails at the `del` with `AttributeError` and never reaches that `RuntimeError`.

**Costs and dissent**

None found in the sources read. What Python users expect of an object used after its `with` block: no primary source found (looked in the reference, `contextlib` docs and PEPs 343 and 492).

**Unverified**

- Which exception a second `with` of a `@contextmanager` object raises at 3.15.2: the documentation shows `RuntimeError` and the source reads as `AttributeError` (above); neither was run at 3.15.2.

### B3. `contextvars` and the asyncio task context (CPython 3.15.2; PEP 567, and PEP 550 as history, at python/peps `11c90dd`)

Context variables: values looked up in an ambient "current context", copied into each asyncio task when it is created unless the task is given a `Context` of its own. Read 2026-12-02.

**What it does**

A task copies the current context when it is created and runs every step in that copy (PEP 567's specification, author Yury Selivanov):

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0567.rst
> Tasks in asyncio need to maintain their own context that they inherit
> from the point they were created at.  ``asyncio.Task`` is modified
> as follows::
>
>     class Task:
>         def __init__(self, coro):
>             ...
>             # Get the current context snapshot.
>             self._context = contextvars.copy_context()

The 3.15 docs say the same of `create_task` when no *context* is passed; a `Context` that is passed is used as it is:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/asyncio-task.rst
>    An optional keyword-only *context* argument allows specifying a
>    custom :class:`contextvars.Context` for the *coro* to run in.
>    The current context copy is created when no *context* is provided.

Source: https://github.com/python/cpython/blob/v3.15.2/Lib/asyncio/tasks.py
>         if context is None:
>             self._context = contextvars.copy_context()
>         elif not isinstance(context, contextvars.Context):
>             # gh-157301: the passed value must be a contextvars.Context
>             self._log_destroy_pending = False
>             raise TypeError('a contextvars.Context was expected, '
>                             f'got {type(context).__name__}')
>         else:
>             self._context = context

`asyncio.to_thread` carries the current context into its worker thread:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/asyncio-task.rst
>    to *func*. Also, the current :class:`contextvars.Context` is propagated,
>    allowing context variables from the event loop thread to be accessed in the
>    separate thread.

The current context is kept per thread; a `Context` may be entered from one thread at a time:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/contextvars.rst
>    Since each thread has its own context stack, :class:`ContextVar` objects
>    behave in a similar fashion to :func:`threading.local` when values are
>    assigned in different threads.
>
>    Attempting to enter an already entered context, including contexts entered in
>    other threads, raises a :exc:`RuntimeError`.
>
>    After exiting a context, it can later be re-entered (from any thread).

`ContextVar.reset(token)` refuses a token from another variable, from another context, or used twice:

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0567.rst
> The ``ContextVar.reset()`` method raises:
>
> * a ``ValueError`` if it is called with a token object created
>   by another variable;
>
> * a ``ValueError`` if the current ``Context`` object does not match
>   the one where the token object was created;
>
> * a ``RuntimeError`` if the token object has already been used once
>   to reset the variable.

Source: https://github.com/python/cpython/blob/v3.15.2/Python/context.c
>     if (ctx != tok->tok_ctx) {
>         PyErr_Format(PyExc_ValueError,
>                      "%R was created in a different Context", tok);
>         return -1;

Since 3.14 the token that `set` returns is a context manager, which binds a value to a `with` block and resets it on exit:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/contextvars.rst
>       For convenience, the token object can be used as a context manager
>       to avoid calling :meth:`ContextVar.reset` manually::
>
>           var = ContextVar('var', default='default value')
>
>           with var.set('new value'):
>               assert var.get() == 'new value'
>
>           assert var.get() == 'default value'

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/contextvars.rst
>       .. versionadded:: 3.14
>
>          Added support for using tokens as context managers.

**The stated why**

PEP 567's rationale (author Yury Selivanov, per the PEP's header):

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0567.rst
> Thread-local variables are insufficient for asynchronous tasks that
> execute concurrently in the same OS thread.  Any context manager that
> saves and restores a context value using ``threading.local()`` will
> have its context values bleed to other code unexpectedly when used
> in async/await code.

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0567.rst
> * Request-related data, such as security tokens and request
>   data in web applications, language context for ``gettext``, etc.
>
> * Profiling, tracing, and logging in large code bases.

Why `contextvars` gives no direct reference to the current context, only a copy (PEP 567, accepted in 2018):

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0567.rst
> It is not possible to get a direct reference to the current ``Context``
> object, but it is possible to obtain a shallow copy of it using the
> ``contextvars.copy_context()`` function.  This ensures that the
> *caller* of ``Context.run()`` is the sole owner of its ``Context``
> object.

Since 3.12, asyncio's `Task` returns the `Context` object associated with it:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/asyncio-task.rst
>    .. method:: get_context()
>
>       Return the :class:`contextvars.Context` object
>       associated with the task.
>
>       .. versionadded:: 3.12

Inferred: that object is the task's own context, not a copy (the pure-Python `Task` in `Lib/asyncio/tasks.py` returns `self._context`; the C task was not read), so code holding a task can reach it, and the sole ownership PEP 567 gives as its reason does not hold for a task's context from 3.12 (not run).

Why copies are cheap:

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0567.rst
> The ``Context`` mapping is implemented using an immutable dictionary.
> This allows for a O(1) implementation of the ``copy_context()``
> function.

The docs' guidance to authors of stateful context managers:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/contextvars.rst
> Context managers that have state should use Context Variables
> instead of :func:`threading.local` to prevent their state from
> bleeding to other code unexpectedly, when used in concurrent code.

History: PEP 550 (same author) was withdrawn:

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0550.rst
> Due to its breadth and the lack of general consensus on some aspects, this
> PEP has been withdrawn and superseded by a simpler :pep:`567`, which has
> been accepted and included in Python 3.7.

**Inferred**

- From the task-copy code, for a task created without a `context` argument: a value set inside a `with` block and seen by a task created in that block stays visible to the task after the block ends, because the task holds its own copy; a `reset` in the creating code does not reach the task's copy.
- Where each task has its own copy, as by default, each task's `set` lands in that copy, so per-task values do not leak to sibling tasks or to the parent. A `Context` passed as `context=` is stored as it is, not copied, so tasks passed the same `Context` share it, and a `set` in one is seen by the others (read from source; not run at 3.15.2).

**No stated rationale found**

For why `reset` refuses a token created in a different `Context` (a `ValueError`): PEP 567 at the pin lists the error without a reason (the whole file was searched, case-insensitively, for "ValueError", "RuntimeError" and "different context", and its "contextvars.Token" section was read); PEP 550 at the pin mentions "token" only as "security tokens"; `Doc/library/contextvars.rst` at `v3.15.2` does not mention this error, and its `reset` entry says only:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/contextvars.rst
>       The same *token* cannot be used twice.

`Python/context.c` at `v3.15.2` gives the message only.

**Constraints**

In-process, per OS thread; built into asyncio since 3.7.

1. Explicit or ambient: ambient. A `ContextVar` is an explicit key, but its value is read from the current thread's current `Context`; a task or `Context.run` makes a context current.
2. How sharing is made safe: immutable mapping plus copy (O(1) copy via an immutable dictionary), the copy made only when a task is not given a `Context`; the copy is shallow ("a shallow copy", in the PEP 567 passage on `copy_context()` quoted above), so it separates bindings, not the objects bound: a mutable object bound to a variable is shared by every copy (Inferred; B4 records a reported case); a `Context` entered in one thread cannot be entered in another at the same time (`RuntimeError`). Whether a call can block: no lock is described in PEP 567 or the docs; Unverified for the free-threaded build.
3. Per-unit value and override: yes; any code may `set` a new value in its current context, which shadows the inherited one for that context only, and `reset(token)` restores it.
4. Use after scope: a token used again raises `RuntimeError`; a token reset from another context raises `ValueError`; a task created inside a block without a `context` argument keeps its copy after the block (Inferred above).

**Costs and dissent**

- PEP 550 withdrawn "Due to its breadth and the lack of general consensus on some aspects" (quoted above); PEP 567 narrowed the support to asynchronous tasks.
- What Python users expect of context variables across tasks: no primary source found in PEP 567, PEP 550 or the docs read. For threads, see B4.

**Unverified**

- Locking inside `contextvars` on the free-threaded build (not read).

### B4. Threads and the context: `threading.Thread(context=…)` and `sys.flags.thread_inherit_context` (CPython 3.15.2)

Whether a new thread starts with a copy of its starter's context, and how that default came to differ by build. Read 2026-12-02.

**What it does**

At `v3.15.2` the default depends on a flag, which is on for free-threaded builds and off otherwise:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/threading.rst
>    *context* is the :class:`~contextvars.Context` value to use when starting
>    the thread.  The default value is ``None`` which indicates that the
>    :data:`sys.flags.thread_inherit_context` flag controls the behaviour.  If
>    the flag is true, threads will start with a copy of the context of the
>    caller of :meth:`~Thread.start`.  If false, they will start with an empty
>    context.  To explicitly start with an empty context, pass a new instance of
>    :class:`~contextvars.Context()`.  To explicitly start with a copy of the
>    current context, pass the value from :func:`~contextvars.copy_context`. The
>    flag defaults true on free-threaded builds and false otherwise.

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/using/cmdline.rst
>    * :samp:`-X thread_inherit_context={0,1}` causes :class:`~threading.Thread`
>      to, by default, use a copy of context of the caller of
>      ``Thread.start()`` when starting.  Otherwise, threads will start
>      with an empty context.  If unset, the value of this option defaults
>      to ``1`` on free-threaded builds and to ``0`` otherwise.  See also
>      :envvar:`PYTHON_THREAD_INHERIT_CONTEXT`.

Added in 3.14:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/whatsnew/3.14.rst
> A new :data:`~sys.flags.thread_inherit_context` flag has been added,
> which if enabled means that threads created with :class:`threading.Thread`
> start with a copy of the :class:`~contextvars.Context()` of the caller of
> :meth:`~threading.Thread.start`.  Most significantly, this makes the warning
> filtering context established by :class:`~warnings.catch_warnings` be
> "inherited" by threads (or asyncio tasks) started within that context.  It also
> affects other modules that use context variables, such as the :mod:`decimal`
> context manager.
> This flag defaults to true for the free-threaded build and false for
> the GIL-enabled build.

**The stated why**

The feature request (gh-128555, `nascheme`, MEMBER):

Source: https://github.com/python/cpython/issues/128555
> It would be convenient and likely less surprising if threads inherited the context of their creator, rather than starting with an empty context.

The pull request that landed the flags (gh-130010, `nascheme`, MEMBER; merged 2025-04-09, and its file list includes `Lib/threading.py` and a NEWS entry for gh-128555, both per the GitHub API, not saved to the manifest), on the `warnings` change it carried. In the second quotation "the flag" is `context_aware_warnings`; the third covers both flags:

Source: https://github.com/python/cpython/pull/130010
> This makes using the context manager thread-safe in multi-threaded programs and safe for asyncio coroutines and tasks.

Source: https://github.com/python/cpython/pull/130010
> It is expected that one day the flag might default to true for all Python builds, not just the free-threaded one.  However, I think it makes sense to not commit to a schedule to do that until we have a better idea of what code is affected by this change.

Source: https://github.com/python/cpython/pull/130010
> Likely programs would like to set both flags to true to get the most intuitive behavior.

A later, still-open proposal to flip the default everywhere (gh-154549, `nascheme`, MEMBER). The "confirmed in discussion with Yury" is nascheme's report:

Source: https://github.com/python/cpython/issues/154549
> It is an oversight in the initial implementation of contextvars (confirmed in discussion with Yury).

Source: https://github.com/python/cpython/issues/154549
> The reason to change is that libraries want to replace global state with context-local state (typically to be thread-safe or to be asyncio compatible).  It is surprising and inconvenient if this context-local state is "lost" when a new thread is started.

Why the free-threaded build already defaults it on, from the same issue:

Source: https://github.com/python/cpython/issues/154549
> For the free-threaded build, `thread_inherit_context` already defaults to true, since that's required for sensible thread-safe behavior from the `warnings` module.

**Inferred**

- With inheritance on, a thread started inside a `with` block that set a context variable keeps its copy after the block ends, as a task does (B3).

**No stated rationale found**

For why threads started with an empty context in 3.7 to 3.13: PEP 567 at the pin gives none: it shows code run in another thread through an explicit copy (its section "Offloading execution to other threads"), but does not say what context a new thread starts with (searched for "thread"); the only statement found is nascheme's "oversight" above. PEP 703 at the pin does not mention context variables or the flag (searched for "contextvar", "inherit", "warnings").

**Constraints**

CPython 3.14+; the flag is settable by `-X thread_inherit_context` and `PYTHON_THREAD_INHERIT_CONTEXT`; free-threaded builds default it on.

1. Explicit or ambient: ambient context, with an explicit override (`Thread(context=…)`).
2. How sharing is made safe: the docs give three starts: a copy of the starter's context, an empty context, or whatever `Context` the caller passes as `context=`. Each thread then has its own context stack (B3), but a copied context still refers to the same objects (Inferred, B3; a reported case under Costs and dissent). No lock is described; whether a call blocks: Unverified.
3. Per-unit value and override: inherited only with the flag or `context=`; the thread may `set` its own values in its copy.
4. Use after scope: not defined by the flag; the copy outlives the starting block (Inferred). Thread pools reuse threads, so a worker keeps the context of whichever `submit()` started it (below).

**Costs and dissent**

- An objection to inheritance on gh-128555 from `rhettinger` (CONTRIBUTOR per GitHub; a CODEOWNER of other modules such as `Lib/functools.py`, not of `threading` or `contextvars`):

Source: https://github.com/python/cpython/issues/128555#issuecomment-2578690879
> My mental model for context vars is that they operate similarly to `thread.local()` and that it would be surprising if they didn't.

- The warning that would precede a flip was dropped for now (gh-154558, closed unmerged per the GitHub API; `nascheme`, MEMBER, closing it):

Source: https://github.com/python/cpython/pull/154558#issuecomment-7089067899
> Closing, not planning to warn about this (at least likely not until 3.17 or 3.18 if at all).

- Thread pools: with inheritance on, `ThreadPoolExecutor` workers keep the context of the `submit()` that started them (gh-159964, open). The report, by `ngoldbaum` (CONTRIBUTOR):

Source: https://github.com/python/cpython/issues/159964
> `ThreadPoolExecutor` workers copy the context of the `submit()` call that happened to start them, and every later task on that worker sees that copy

`nascheme` (MEMBER) in reply:

Source: https://github.com/python/cpython/issues/159964#issuecomment-6304012982
> I think you could argue that this is a bug.

`ngoldbaum` (CONTRIBUTOR), after trying a fix:

Source: https://github.com/python/cpython/issues/159964#issuecomment-6322337241
> Unfortunately there are significant downstream uses that making this change would break.

- A reported case of a mutable object shared through inherited contexts. `nas` ("CPython core developer" per the forum, which shows the name Neil Schemenauer, the name GitHub gives `nascheme`; that they are one person is Inferred), in the Discourse thread described below, on the `decimal` context, suspecting the same of other libraries; whether `decimal` at `v3.15.2` still shares that object was not checked (Unverified):

Source: https://discuss.python.org/t/108205/6
> Briefly, because the decimal context object is mutable, inheriting the context causes this mutable object to be shared between threads and asyncio tasks.  I suspect other libraries that use contextvar might use a similar pattern in that the object they bind to the contextvar is mutable and the “real” context local settings are inside that object.

An open pull request by `nascheme` (MEMBER), gh-162138 (opened 2026-11-16 against `main` and unmerged, per the GitHub API), describes the change it would make; it informs, and does not settle, whether `decimal` at `v3.15.2` shares that object:

Source: https://github.com/python/cpython/pull/162138
> This change makes `Thread.start()` replace the decimal context in the new thread's context with a copy, so the behaviour matches the documentation.

- What Python users expect: the statements above are `nascheme`'s (MEMBER: "less surprising", "surprising and inconvenient") and `rhettinger`'s opposite ("surprising if they didn't"). gh-128555 also has one user's (NONE) "+1". The Discourse thread gh-154549 links, "Enabling thread_inherit_context and context_aware_warnings by default on both builds" (38 posts, read 2026-12-02 and searched for "expect", "surpris" and "intuitiv"), has more, in both directions, about a thread started inside a `with` block that set a context variable. Statements of surprise also come from `mikeshardmind` and `seberg`, and more from `nas` (`nascheme`, above); four are quoted here. Roles are the forum's titles. Its opening post, by `ngoldbaum` ("CPython core developer"):

Source: https://discuss.python.org/t/108205/1
> With Python 3.14 and thread_inherit_context enabled, the spawned thread sees the state that was active where it was started, as the structure of the code suggests

and its reason, consistency with the other ways work starts:

Source: https://discuss.python.org/t/108205/1
> everywhere else we’ve already decided that propagation is the right behavior: asyncio tasks copy the creating context, asyncio.to_thread() explicitly propagates it, and the free-threaded build has thread_inheric_context on by default. Plain threading.Thread is the odd one out.

`thomas` ("Steering Council Member", "posting for myself, not the SC"), whose report of Yury Selivanov's view is second-hand:

Source: https://discuss.python.org/t/108205/13
> @yselivanov was very clear at the EuroPython sprints that he considers the current (GIL-build) behaviour a bug and an oversight. I agree with him. The current behaviour is confusing and unexpected and non-obvious, and we should fix it.

`carltongibson`, writing "For asgiref" (role not checked), on the free-threaded default:

Source: https://discuss.python.org/t/108205/29
> The inheritance on the free-threading builds was the surprise for us (as a new behaviour)

`zbentley` (no title), on the opposite expectation, with an informal poll of their colleagues:

Source: https://discuss.python.org/t/108205/37
> Specifically, I and many colleagues* thought thread_inherit_context=0 was the intended purpose of contextvars until reading this issue!

Source: https://discuss.python.org/t/108205/37
> *highly informal poll w/ N=9. 6 had this belief; 3 either didn’t know or understood the actual existing behavior.

The same post goes on:

Source: https://discuss.python.org/t/108205/37
> I agree that this bad default should be fixed everywhere.

`mikeshardmind` (no title), before post 35, would keep the documented behaviour, remove the interpreter-wide option and configure inheritance per concurrency abstraction (post 34); after it, they called the per-variable flag the wrong place, holding that the choice belongs to the code that starts a thread, `Thread` or an executor (post 36). `zbentley` agrees that the variable is the wrong place, and would have users who start threads configure the context explicitly:

Source: https://discuss.python.org/t/108205/34
> I think the answer is actually to keep the documented behavior, remove the interpreter option, and change how we’re thinking about this from being configured application-wide or per-variable (which may also be incorrect) to configuring it per concurrency abstraction

Source: https://discuss.python.org/t/108205/36
> Placing this on threading.Thread, as well as abstractions ontop of threading (like executors) places it where the decision should be made

Source: https://discuss.python.org/t/108205/38
> Those users should explicitly configure the context when starting the thread a la Thread(..., context=Context() / copy_context()).

`nas` gave a provisional plan on 2026-08-11: a per-variable flag, a warning after 3.16, and in time inheritance by default, with one reading of the thread's consensus. The pull request it links for the flag, gh-154564 (`nascheme`, MEMBER), was closed unmerged on 2026-11-23 by its author, who said a better design existed (quoted below); that design was not found, and the flag's issue, gh-154562, is open with no comments (per the GitHub API; not saved to the manifest). In post 30 the opening poster no longer advocated a warning in 3.15.

Source: https://discuss.python.org/t/108205/35
> The plan is to start fixing this in 3.16.

Source: https://discuss.python.org/t/108205/35
> The consensus seems to be this is the better default and what most contextvar users want.

The flag's pull request, closed by its author:

Source: https://github.com/python/cpython/pull/154564#issuecomment-7089048569
> Closing, we have a better design.

All of these are individual statements, not a survey; post 35's is one core developer's reading of the thread's consensus, about context variables, not a handle. No primary source states what Python users in general expect.

**Unverified**

- The Discourse thread linked from gh-128555 ("Thread safe warning filters") was not read.
- Whether the flag changes in a 3.16 pre-release (not checked; the flag's pull request linked from post 35 was closed unmerged for a better design that was not found, above).

### B5. `sqlite3.connect(check_same_thread=True)`: a comparable that refuses sharing (CPython 3.15.2; history at `v3.4.0`)

The standard library's SQLite binding: by default a `Connection` raises when used from a thread other than its creator. Read 2026-12-02.

**What it does**

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/sqlite3.rst
>    :param bool check_same_thread:
>        If ``True`` (default), :exc:`ProgrammingError` will be raised
>        if the database connection is used by a thread
>        other than the one that created it.
>        If ``False``, the connection may be accessed in multiple threads;
>        write operations may need to be serialized by the user
>        to avoid data corruption.
>        See :attr:`threadsafety` for more information.

`threadsafety` reports the SQLite library's compiled mode (dynamic since 3.11):

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/sqlite3.rst
>    | single-thread    | 0                    | 0                    | Threads may not share the     |
>    |                  |                      |                      | module                        |
>    +------------------+----------------------+----------------------+-------------------------------+
>    | multi-thread     | 1                    | 2                    | Threads may share the module, |
>    |                  |                      |                      | but not connections           |
>    +------------------+----------------------+----------------------+-------------------------------+
>    | serialized       | 3                    | 1                    | Threads may share the module, |
>    |                  |                      |                      | connections and cursors       |

A closed connection raises:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/sqlite3.rst
>    Exception raised for :mod:`!sqlite3` API programming errors,
>    for example supplying the wrong number of bindings to a query,
>    or trying to operate on a closed :class:`Connection`.

**The stated why**

A reason in the docs at `v3.4.0` (no individual author named in the file). The sentence is absent from `Doc/library/sqlite3.rst` at `v3.15.2` (searched for "Older SQLite" and "Multithreading"):

Source: https://github.com/python/cpython/blob/v3.4.0/Doc/library/sqlite3.rst
> Older SQLite versions had issues with sharing connections between threads.
> That's why the Python module disallows sharing connections and cursors between
> threads. If you still try to do so, you will get an exception at runtime.

The current maintainer (`@erlend-aasland`, CODEOWNER of `Lib/sqlite3/`) on keeping the check even when SQLite is serialized:

Source: https://github.com/python/cpython/issues/128697#issuecomment-2582142001
> IIUC, you want `check_same_thread` to be set dynamically? That would be a breaking change; we're not going to do that.

Source: https://github.com/python/cpython/issues/128697#issuecomment-2582142001
> Moreover, if the underlying `sqlite3 *` database pointer is thread-safe, that does not imply our `pysqlite_Connection` wrapper is also thread-safe. You may still have to lock in order to prevent races on the connection object itself (the Python object, not the SQLite database pointer).

On why `threadsafety` became dynamic (same maintainer):

Source: https://github.com/python/cpython/issues/89776#issuecomment-1093935164
> Currently, the sqlite3 DB-API 2.0 attribute 'threadsafety' is hard-coded to 1, meaning "threads may share the module, but not connections". This is not always true, since it depends on the default SQLite threaded mode, selected at compile-time with the SQLITE_THREADSAFE define.

**Inferred**

- The reason in the `v3.4.0` docs (older SQLite) and the maintainer's 2025 reasons (the Python wrapper object itself, and compatibility) differ; the check outlived the reason the `v3.4.0` docs gave.

**No stated rationale found**

For the default of `True` at the time it was introduced: not looked for beyond the `v3.4.0` docs (the pysqlite history before CPython was not read).

**Constraints**

DB-API 2.0 module (PEP 249 requires `threadsafety`); the binding wraps a C library whose own thread mode is fixed at compile time.

1. Explicit or ambient: explicit; the caller holds the `Connection`.
2. How sharing is made safe: refused at run time by default (`ProgrammingError` from another thread). With `check_same_thread=False`, the docs leave serialising writes to the user. A call can wait: on a locked table the connection waits up to `timeout` seconds, five by default, before raising `OperationalError`. Whether anything else blocks inside SQLite: Unverified (SQLite's own docs were not read).

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/sqlite3.rst
>    :param float timeout:
>        How many seconds the connection should wait before raising
>        an :exc:`OperationalError` when a table is locked.
>        If another connection opens a transaction to modify a table,
>        that table will be locked until the transaction is committed.
>        Default five seconds.
3. Per-unit value and override: none. Not applicable.
4. Use after its scope ends: leaving `with connection:` ends the transaction and does not close the connection, which stays usable; use after `close()` is an error, `ProgrammingError`.

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/sqlite3.rst
>    The context manager neither implicitly opens a new transaction
>    nor closes the connection. If you need a closing context manager, consider
>    using :meth:`contextlib.closing`.

**Costs and dissent**

- A user (gh-128697's reporter, CONTRIBUTOR) argued the check contradicts `threadsafety == 3`; the maintainer declined (above). This is that user's view, not a stated why.
- What Python users expect: no primary source found (looked in the `sqlite3` docs at `v3.15.2` and `v3.4.0`, gh-128697, gh-89776, gh-60713 and gh-71377).

**Unverified**

- When the `v3.4.0` sentence was removed from the docs (only `v3.4.0` and `v3.15.2` were read).
- Open issues seen in a tracker search (crashes and deadlocks with a shared connection on free-threaded builds) were not read and are not relied on.

### B6. `asyncio.TaskGroup` and a task that outlives its block (CPython 3.15.2)

An `async with` block that owns the tasks created in it, against `asyncio.create_task`, whose task may outlive the block that made it. Read 2026-12-02.

**What it does**

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/asyncio-task.rst
> .. class:: TaskGroup()
>
>    An :ref:`asynchronous context manager <async-context-managers>`
>    holding a group of tasks.
>    Tasks can be added to the group using :meth:`create_task`.
>    All tasks are awaited when the context manager exits.

Creating a task in a finished group is an error, and the coroutine is closed:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/asyncio-task.rst
>       If the task group is inactive (e.g. not yet entered,
>       already finished, or in the process of shutting down),
>       we will close the given ``coro`` and raise :exc:`RuntimeError`.

A bare `create_task` task is not bound to any block; the loop holds it weakly:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/asyncio-task.rst
>       Save a reference to the result of this function, to avoid
>       a task disappearing mid-execution. The event loop only keeps
>       weak references to tasks. A task that isn't referenced elsewhere
>       may get garbage collected at any time, even before it's done.

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/asyncio-task.rst
>       Note that this approach never awaits the tasks, so if a task
>       fails, its exception is never retrieved and asyncio logs a
>       "Task exception was never retrieved" message when the task is
>       garbage collected.  To avoid this, use :class:`asyncio.TaskGroup`
>       which keeps a strong reference to each task, awaits them and
>       propagates their exceptions::

**The stated why**

The proposal (gh-90908, `gvanrossum`, MEMBER):

Source: https://github.com/python/cpython/issues/90908#issuecomment-1093944756
> I am proposing to add a new class, asyncio.TaskGroup, which introduces structured concurrency similar to nurseries in Trio.

Source: https://github.com/python/cpython/issues/90908#issuecomment-1093944756
> The key change I made to EdgeDb's TaskGroup is that subtasks can keep spawning more subtasks while \_\_aexit__ is running; \_\_aexit__ exits once the last subtask is done.

Against `gather`, in the docs:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/asyncio-task.rst
>       A new alternative to create and run tasks concurrently and
>       wait for their completion is :class:`asyncio.TaskGroup`. *TaskGroup*
>       provides stronger safety guarantees than *gather* for scheduling a nesting of subtasks:
>       if a task (or a subtask, a task scheduled by a task)
>       raises an exception, *TaskGroup* will, while *gather* will not,
>       cancel the remaining scheduled tasks.

Why the group holds its tasks strongly (gh-93297, `1st1`, MEMBER and asyncio CODEOWNER):

Source: https://github.com/python/cpython/issues/93297
> We discovered that sometimes child tasks in a task group can be picked up by a GC which leads to extremely hard to debug problems.

**Inferred**

- A task made with bare `create_task` inside a `with` or `async with` block keeps running after the block ends (nothing in the block's protocol touches it) and keeps the context copied at creation (B3).

**No stated rationale found**

For why structured concurrency was wanted, beyond "similar to nurseries in Trio" and the `gather` comparison: the first message of gh-90908, and all 16 of its saved comments searched for "structured", "reason", "because" and "why"; the Trio and EdgeDB sources it cites were not read. For the 3.13 change that closes the coroutine on an inactive group: the docs give the change, not its reason; its issue was not read.

**Constraints**

Single-threaded event loop; `create_task` raises `RuntimeError` when no loop runs in the current thread.

1. Explicit or ambient: explicit; the `TaskGroup` is an `async with` value. Its 3.15 `cancel()` docs describe passing an unused group to other code, so that code can cancel what runs in the group.
2. How sharing is made safe: within one event loop, tasks share its thread. The block's exit waits for every task in the group; it does not return before they finish. Across threads, almost all asyncio objects are documented as not thread-safe, with `call_soon_threadsafe` as the way in from another thread:

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/asyncio-dev.rst
> Almost all asyncio objects are not thread safe, which is typically
> not a problem unless there is code that works with them from outside
> of a Task or a callback.  If there's a need for such code to call a
> low-level asyncio API, the :meth:`loop.call_soon_threadsafe` method
> should be used, e.g.::

Source: https://github.com/python/cpython/blob/v3.15.2/Doc/library/asyncio-sync.rst
> * asyncio primitives are not thread-safe, therefore they should not
>   be used for OS thread synchronization (use :mod:`threading` for
>   that);

3. Per-unit value and override: each task gets a copy of the creator's context, and `context=` overrides it per task.
4. Use after the block: `TaskGroup.create_task` after the group finished raises `RuntimeError` and closes the coroutine; a bare `create_task` task outlives the block, may be garbage-collected if unreferenced, and an unretrieved exception is only logged.

**Costs and dissent**

- The change to cancellation semantics was flagged by its author as possibly surprising:

Source: https://github.com/python/cpython/issues/90908#issuecomment-1093944756
> This change in semantics did not cause any asyncio unittests to fail. However, it may be surprising (especially to Trio folks, where the semantics are pretty much the opposite, once a Trio task is cancelled all further await calls in that task fail unless explicitly shielded).

- What Python users expect of a task that outlives its block: no primary source found (looked in `asyncio-task.rst` at `v3.15.2`, gh-90908, gh-93297).

**Unverified**

- None beyond the unread sources named above.

## C. Cross-language rules, block lifetime and users' expectations

One rule stated for several languages, blocks whose tasks cannot outlive them, and what primary sources say users expect. Every source was read on 2026-12-02 (UTC).

Issue and pull request threads come from the GitHub API and are unversioned. Pins come from today's registries: the OpenTelemetry specification's latest release `v1.63.0` (published 2026-11-23); Rust stable `1.100.1`; rust-lang/rfcs at `058b4d0`; rust-lang/api-guidelines at `97a0969`; Trio `v0.35.0` (PyPI's latest); CPython `3.15.2` (the docs pages are the 3.15 series); python/peps at `11c90dd`; Go `go1.27.4`.

### C1. The OpenTelemetry specification: concurrency requirements and a Span after `End` (v1.63.0)

The cross-language specification of the OpenTelemetry API, read at tag `v1.63.0`. Read 2026-12-02.

**What it does**

Each API states its concurrency requirement once, for every language "which support concurrent execution". For tracing, every method of the provider, the tracer and the span:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/trace/api.md
> For languages which support concurrent execution the Tracing APIs provide
> specific guarantees and safeties. Not all of API functions are safe to
> be called concurrently.

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/trace/api.md
> **Span** - all methods MUST be documented that implementations need to be safe
> for concurrent use by default.

The metrics API says the same of `MeterProvider`, `Meter` and every instrument, and the logs API of `LoggerProvider` and `Logger`:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/api.md
> **Instrument** - all methods MUST be documented that implementations need to be
> safe for concurrent use by default.

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/logs/api.md
> **Logger** - all methods MUST be documented that implementations need to
> be safe for concurrent use by default.

After `End`, a span ignores every later call, as a SHOULD with an exception for streaming implementations; the span becomes non-recording, and its context stays usable as a parent:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/trace/api.md
> Implementations SHOULD ignore all subsequent calls to `End` and any other Span methods,
> i.e. the Span becomes non-recording by being ended

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/trace/api.md
> It MUST still be possible to use an ended span as parent via a Context it is
> contained in.

The same section names Python's `with` as a language-specific way to end a span, which must call `End`:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/trace/api.md
> Language SIGs MAY provide methods other than `End` in the API that also end the
> span to support language-specific features like `with` statements in Python.

`End` must not block on I/O, and locking is to be minimised, not forbidden:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/trace/api.md
> This operation itself MUST NOT perform blocking I/O on the calling thread.
> Any locking used needs be minimized and SHOULD be removed entirely if
> possible.

A general principle in the performance document:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/performance.md
> - **Library should not block end user application by default.**

**The stated why**

*Why a Span is safe to share (2019).* Issue 91, opened by SergeyKanzhelev (MEMBER), asked for a rule; pull request 104 by tigrannajaryan (MEMBER), merged 2019-06-12, wrote one. Its author first proposed narrow guarantees:

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/91
> We need to set an expectation on thread safety of APIs

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/104#discussion_r292664927
> My approach is that we should not provide thread-safety guarantees to methods for which it is not needed by users, a safety guarantee usually has an unneccessary performance impact.

SergeyKanzhelev, reviewing as the issue's author, gave a use case; songy23 (MEMBER) pointed to the Java reference implementation, in which every Span method was thread-safe; and the pull request's author changed the text to make every Span method thread-safe:

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/104#discussion_r292674602
> So you have a `Span` representing an incoming request to an app. During request processing you started 2 threads. Each needs to add an attribute to the `Span` representing the entire request. I believe this is a legitimate scenario

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/104#discussion_r292679305
> Actually they are (and should be).

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/104#discussion_r292682826
> It looks like this has been thought through and we want them to thread-sfe, so I will change this doc to reflect it.

These reasons are reviewers' (both MEMBER; one the issue's author). The pull request's author adopted them and stated no further reason. The reviewer who pointed to Java also qualified it: some combinations of calls across threads are discouraged, among them starting a span on one thread and ending it on another:

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/104#discussion_r292657738
> Most Span APIs are thread-safe, however it's discouraged to start a span on one thread but end it on another thread.

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/104#discussion_r292679305
> What I said in my previous comment is certain combinations of API calls across threads are discouraged.

*Why the requirement is now "MUST be documented that implementations need to be safe" (2026).* Issue 4867 asked whether the older line ("All methods of any Instrument are safe to be called concurrently") bound implementations. reyang (MEMBER), author of pull request 4887 (merged 2026-03-04), which reworded the trace API, summarised the outcome:

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/4887#discussion_r2862871901
> This PR is a result of #4867, which is essentially saying "I don't want API spec to say MUST be concurrent safe, because API cannot guarantee that all implementations are good citizens".

In the issue, dashpole (on the Technical Committee; CONTRIBUTOR per GitHub) gave a reason for a requirement that binds every implementation, and jack-berg (on the Technical Committee; MEMBER per GitHub) gave reasons of their own, weighed the benefit to the project against the effort it asks of other implementations, and spoke to its cost (roles below):

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/4867#issuecomment-3843257104
> Instrumentation authors need to be able to rely on the API being safe to call concurrently regardless of the implementation. Otherwise, writing correct instrumentation would require locking around instruments in concurrent scenarios since someone could be using an alternative SDK.

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/4867#issuecomment-3849234667
> Concurrent safety is table stakes for a useful metrics system.

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/4867#issuecomment-3849234667
> IMO, too bad to these alternative SDK implementations. The benefit we as a project get from clearly signaling concurrent safety to instrumentation authors outweighs the restriction / extra effort on alternative implementations.

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/4867#issuecomment-3849234667
> If we design a spec / API that requires instrumentation authors to worry about this, we're dead on arrival.

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/4867#issuecomment-3849234667
> The cost of synchronization is not free, but is often driven by contention. So if concurrent safe implementations are used in a single threaded environment, their overhead is reduced. (Of course I'm generalizing here.)

Roles in the project's own record. OpenTelemetry's `community-members.md`, read at commit `8412d9b` on `main` (the file's last change before issue 4867's comments, dated 2026-02-02; not a tag), names the Technical Committee's members as the maintainers of the specification, and lists dashpole, jack-berg, jmacd, reyang, tigrannajaryan and carlosalberto (C2) on it. It lists MrAlias, cijothomas and Oberon00 as specification sponsors, trask on the Governance Committee, and SergeyKanzhelev as an emeritus member of the Technical Committee; the record was not read as of 2019 or 2020. The other labels in C1 and C2 give GitHub's association field, beside these roles:

Source: https://github.com/open-telemetry/community/blob/8412d9b6848d77c2d34594856302b65467b59674/community-members.md
> Members of the Technical Committee are the maintainers of
> [Project specs](https://github.com/open-telemetry/opentelemetry-specification)
> and [Proto definitions](https://github.com/open-telemetry/opentelemetry-proto).

Source: https://github.com/open-telemetry/community/blob/8412d9b6848d77c2d34594856302b65467b59674/community-members.md
> - [David Ashpole](https://github.com/dashpole), Google
> - [Jack Berg](https://github.com/jack-berg), Grafana Labs

*Why `IsRecording` after `End` is only a SHOULD (2020).* Oberon00 (MEMBER), author of pull request 1011 (merged 2020-10-12), reporting the specification SIG meeting:

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/1011#discussion_r500417108
> There may be implementations were synchronization is problematic (although synchronization of other stuff is already required) or expensive -- as IsRecording is meant for improving performance, implementations should be allowed to continue returning true after end if changing the return value would be too expensive.

No stated reason was found for ignoring calls after `End` rather than failing them (see "No stated rationale found").

**Inferred**

None. The 2019 reason is the reviewers' scenario quoted above: one span for one incoming request, written to from two threads at once.

**No stated rationale found**

For "SHOULD ignore all subsequent calls to `End` and any other Span methods": pull request 1011's body and its review threads (all fetched) discuss `IsRecording` after end and who must end a span, not why later calls are ignored rather than refused. The commit history of `specification/trace/api.md` (122 commits listed through the API) was searched by subject for "end", "ignore", "record" and "finish"; only pull requests 1011 and 1555 matched on `End`, and both were read.

**Constraints**

- Deployment model: an API that libraries depend on, with a pluggable SDK behind it; the specification states requirements for every language.
- Guarantee: documented concurrent safety "by default"; `End` itself performs no blocking I/O on the calling thread, a requirement that excludes downstream span processors and exporters meant for testing, prototypes or debugging:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/trace/api.md
> Some downstream SpanProcessors and subsequent SpanExporters called
> from this operation may be used for testing, proof-of-concept ideas, or
> debugging and may not be designed for production use themselves. They are not
> in the scope of this requirement and recommendation.
- Failure model: a call after `End` is ignored (SHOULD).
- History: pull request 104 (merged 2019-06-12) made every Span method thread-safe; pull request 720 (merged 2020-07-21) added the metrics requirements, to `specification/concurrency.md`, a file absent at the tag, and pull request 1557 (merged 2021-03-23) wrote them into `specification/metrics/new_api.md`, which pull request 1672 renamed to the metrics API document (both per the GitHub API), where issue 4867 found them (its author, comment 3842992028; MrAlias names both pull requests, comment 3843426482); pull request 4887 (merged 2026-03-04) reworded the trace API to "MUST be documented that implementations need to be safe for concurrent use by default", and its author names 4868 and 4885 as the metrics and logs counterparts.
1. Explicit or ambient: the Tracer, Meter, Logger and Span are explicit values the caller holds; a Span may also be made active in a `Context` (C2).
2. How sharing is made safe: the specification names no mechanism. It permits locks in `End` but asks that they be minimised. Inferred: `End` may therefore wait on a lock, and may wait on I/O only in a processor or exporter the requirement excludes. The trace API states no blocking requirement for any other Span method (searched for "block" at the tag). The 2021 thread on pull request 1555 records that a thread-safe span and a non-blocking `End` were read as in tension (see Costs).
3. Per-unit-of-work value and override: a Span carries attributes, and a later attribute with the same key overwrites ("Setting an attribute with the same key as an existing attribute SHOULD overwrite"). `Emit` on a Logger takes a Context, defaulting to the current one:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/logs/api.md
>   When implicit Context is supported, then this parameter SHOULD be optional and
>   if unspecified then MUST use current Context.

4. Use after its scope ends: a silent no-op (SHOULD), and the span reports non-recording; nothing is counted by the specification.

**Costs and dissent**

- Dissent on the API promising concurrency at all. MrAlias (CONTRIBUTOR, who in the thread calls themself a maintainer of the Go SIG):

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/4867#issuecomment-3843426482
> I oppose making the current API-level concurrency requirement normative. The existing non-normative language in the [Metrics API Concurrency requirements](https://github.com/open-telemetry/opentelemetry-specification/blob/0ee7dafebc005751fc058824bd28ffd5e3f1ebb7/specification/metrics/api.md#concurrency-requirements) creates a false sense of safety for instrumentation authors and imposes unreasonable constraints on SDK implementations.

- A Rust-specific alternative inside a safe-by-default recommendation, from jmacd (MEMBER): a safe interface that every API MUST offer, and a non-safe one that it MAY offer, documented as such, as a single-threaded Rust API would be:

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/4867#issuecomment-3848733468
> Rust lets you specify API contracts about concurrency through the `Sync` and `Send` traits, and it would be reasonable to support two OTel APIs for Rust, one for multi-threaded environments and one for single-threaded environments. It makes me think that we're looking at a language-specific concern. My recommended solution is to specify that APIs are safe by default using two normative statements:
>
> - OTel APIs MUST offer a safe-by-default interface that does not assume caller-controlled concurrency
> - OTel APIs MAY offer a non-safe interface as an optional feature which MUST be documented as such

cijothomas (MEMBER; listed under Maintainers in the OpenTelemetry Rust README at `opentelemetry-0.33.1`) on Rust's compiler refusing to share such a type, on a standing Rust request for one, and on a Rust project, OTel Arrow, that made its own (not examined):

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/4867#issuecomment-3855548521
> If OTel Rust does a NonConcurrentSafeCounter, and user tries to share it in multiple threads, the code won't compile.

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/4867#issuecomment-3855548521
> We had requests to have a non-concurrent safe Metrics API for a while. That was not done yet due to lack of bandwidth (OTel Arrow project in Rust made a custom implementation that is not concurrent safe (but fast!)).

The request, opentelemetry-rust#1386 (open; shaun-cox, CONTRIBUTOR, an emeritus Approver in the same README), gives performance as its reason:

Source: https://github.com/open-telemetry/opentelemetry-rust/issues/1386
> If the API could take advantage of Rust type-system features to distinguish when in a "thread-local" context where things are `!Send`, then modifying metrics could be even more performant than they are today.  i.e. not baking in the assumptions of `Arc<Mutex<State>>` when `Rc<RefCell<State>>` would do.

Later comments in that thread measure per-thread instances against shared ones; they are a contributor's and a user's benchmarks, not a stated why:

Source: https://github.com/open-telemetry/opentelemetry-rust/issues/1386#issuecomment-2653115603
> Mutexes and atomics impose minimal performance overhead when there is no contention. The key to improved performance is reducing contention by using per-thread instances of OpenTelemetry types.

Source: https://github.com/open-telemetry/opentelemetry-rust/issues/1386#issuecomment-2653559484
> The last two lines suggest that uncontended locks/atomics reduce performance by approximately 43.72% in this scenario.

The first benchmark's author, about three hours after it, reported a difference between atomics and none once attributes and timing calls were removed, and called that example impractical; cijothomas answered that reporting with no attributes is expected of the planned bound instruments (comment 2654060377):

Source: https://github.com/open-telemetry/opentelemetry-rust/issues/1386#issuecomment-2653562364
> Now the results actually show some differences between using atomics vs non-atomics. But at this point, we are in the micro-optimalizations category as the example is not practical anymore.

- How the dissent ended. MrAlias supported jmacd's direction, with a reservation: they called adding a requirement for a concurrent-safe API a backwards-incompatible change for compliant implementations (comment 3855508791). trask (MEMBER) then proposed "Implementations of the API MUST be safe for concurrent use by default" (comments 3861347689 and 3862552451), and MrAlias agreed, restating it as the form the specification now uses (comment 3862625144):

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/4867#issuecomment-3855508791
> I also really appreciate your suggestion for a solution here. I am in support of going in this direction.

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/4867#issuecomment-3862625144
> [the API] MUST be documented that implementations need to be safe for concurrent use by default

tigrannajaryan accepted a second, non-concurrent-safe API alongside, provided the safe one is required, and left that choice to each language's maintainers:

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/4867#issuecomment-3862409183
> Lastly, I do not mind if implementations have both concurrent-safe and non-concurrent-safe APIs (multiple APIs, like in Rust), provided that concurrent-safe is a "MUST have". Language maintainers should be free to decide if they want to additionally support non-concurrent-safe version of the API.

- The cost of safety, granted by its proponent, tigrannajaryan (MEMBER):

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/4867#issuecomment-3844506778
> However I think in this case the potential performance overhead is minimal, while possible misuse of the API is possible and dangerous.

- A thread-safe span against a non-blocking `End`. Pull request 1555's author, MrAlias:

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/1555
> This introduces a logical inconsistency.

It was resolved by narrowing "non-blocking" to no blocking I/O and minimal locking (the text quoted above).

- A `Link`'s concurrent safety is a SHOULD, not a MUST ("Links are immutable and SHOULD be safe for concurrent use by default", at the tag). In pull request 4887's review, dashpole (on the Technical Committee; CONTRIBUTOR per GitHub) reported that Go's `Link` is a mutable struct, and after a Go SIG discussion asked for a SHOULD because implementations would violate a MUST; reyang made the change. dashpole also called Go's choice an oversight:

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/4887#discussion_r2801975853
> our `Link` struct is not immutable or concurrent safe, as the fields are public on the struct

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/4887#discussion_r2848915246
> Would it be possible to make this a SHOULD instead of a MUST given that there are implementations that would be in violation of the normative language?

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/4887#discussion_r2818337997
> Given the existing language, we should have made our link immutable + concurrent safe. I view it as an oversight on our part, which is excusable given the lack of normative language in the spec.

**Unverified**

- Whether trask's "by default" was taken from jmacd's "safe by default": jmacd's proposal came first and MrAlias supported it, but no comment in issue 4867 says the one came from the other.
- What each language SDK does after `End` beyond the specification.

### C2. The OpenTelemetry context specification, OTEP 0066, and OTEP 4931 (v1.63.0)

How OpenTelemetry carries an execution-scoped value, and a proposal to carry a per-request attribute set (its example is a tenant). Read 2026-12-02.

**What it does**

A `Context` is immutable; a write returns a new one. Whether it is passed explicitly or held implicitly is left to the language:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/context/README.md
> A `Context` MUST be immutable, and its write operations MUST
> result in the creation of a new `Context` containing the original
> values and the specified values updated.

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/context/README.md
> Languages are expected to use the single, widely used `Context` implementation
> if one exists for them. In the cases where an extremely clear, pre-existing
> option is not available, OpenTelemetry MUST provide its own `Context`
> implementation. Depending on the language, its usage may be either explicit
> or implicit.

The "current context" operations are optional, for implicit languages only, and are bound to an execution unit, which the glossary defines as a thread, coroutine or fiber:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/context/README.md
> These operations are expected to only be implemented by languages
> using `Context` implicitly, and thus are optional.

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/glossary.md
> An umbrella term for the smallest unit of sequential code execution, used in different concepts of multitasking. Examples are threads, coroutines or fibers.

OTEP 4931, "Context-scoped attributes" (merged 2026-06-22), names multi-tenancy as a typical use, and gives an item's own attributes priority over the context's:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/4931-context-scoped-attributes.md
> A typical use case is supporting multi tenancy, with tenant information existing
> in the request itself (e.g. header key, access token, request parameter).

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/4931-context-scoped-attributes.md
> add them to the newly created telemetry item, skipping attributes with
> keys already present in the telemetry items (as Context-scoped attributes have
> lower priority).

They apply whether that `Context` is current or passed explicitly:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/4931-context-scoped-attributes.md
> Context-scoped attributes MUST be added to telemetry items of signals for which the
> feature is enabled, when those items are emitted while the Context containing the
> Context-scoped attributes is active, or when that Context is explicitly set as their parent.

**The stated why**

OTEP 0066 (the layered context proposal, in the specification repository) gives the reason for implicit propagation where a language allows it:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/0066-separate-context-propagation.md
> In this version of pseudocode above, we assume that the context object is
> explicit, and is pass and returned from every function as an ordinary parameter.
> This is cumbersome, and in many languages, a mechanism exists which allows
> context to be propagated automatically.

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/0066-separate-context-propagation.md
> In order for Context to function, it must always remain bound to the execution
> of code it represents. By default, this means that the programmer must pass a
> Context down the call stack as a function parameter. However, many languages
> provide automated context management facilities, such as thread locals.
> OpenTelemetry should leverage these facilities when available, in order to
> provide automatic context management.

It also says the current context does not follow a thread switch:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/0066-separate-context-propagation.md
> Scope management may be
> different in each language, but as long as the scope does not change (by
> switching threads, for example) the current context follows the execution of
> the program.

OTEP 4931's reason for a context-scoped set rather than one SDK per tenant:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/4931-context-scoped-attributes.md
> * Having an SDK instance per tenant (in order to report tenant-specific information) can be prohibitive
>   as there could be hundreds or thousands of different tenants, and the processing/exporting pipeline
>   would be duplicated N-times.

**Inferred**

Inferred: because a `Context` is immutable, which value each key is bound to in a given `Context` cannot change, so several threads can read those bindings without synchronising on the `Context` itself; the specification states immutability but not this consequence. It says nothing about the values a `Context` carries, which may themselves be mutable.

**No stated rationale found**

For requiring immutability: not stated in `context/README.md` at the tag; OTEP 0066 notes immutability's effect on held handles but not its reason. No tracker search was run for it.

**Constraints**

- Deployment model: the same API and SDK split as C1. OTEP 4931 is an accepted proposal; whether its text is in the specification proper at `v1.63.0` was not checked.
1. Explicit or ambient: either, per language. Logger `Emit` accepts an explicit Context and falls back to the current one (C1).
2. How sharing is made safe: immutability of the `Context` itself. The specification says nothing about locks or blocking, for its operations or for the values a `Context` carries; whether an implementation's operations block is Unverified.
3. Per-unit-of-work value and override: context-scoped attributes (OTEP 4931) are a per-request default; an item's own attribute with the same key wins.
4. Use after its scope ends: `Detach` restores the previous context; on a wrong call order it "can emit a signal to warn users ... such as logging an error or returning an error value". An immutable `Context` held explicitly stays valid: OTEP 0066 says "explicit handles to prior contexts will not be updated when the current context is changed".

**Costs and dissent**

OTEP 4931 makes the feature opt-in per signal, for its cost:

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/oteps/4931-context-scoped-attributes.md
> SDKs MUST offer Context-scoped attributes as per-signal opt-in feature.
> This is done in order to reduce the possibility of unexpected side effects,
> as well as any performance hit due to additional allocations.

It leaves asynchronous metrics unsupported. No regret or reversal of the explicit-or-implicit rule was found; none was searched for beyond the files above.

**Unverified**

- Whether any implementation's context operations can block (the specification is silent).
- Whether any OpenTelemetry SDK implements OTEP 4931 at today's releases.
- OTEP 4931's pull request was opened by carlosalberto (CONTRIBUTOR per GitHub); the OTEP names Christian Neumüller (linked to the login Oberon00) as original author. OpenTelemetry's community record, as of 2026-02-02, lists carlosalberto on the Technical Committee and Oberon00 as a specification sponsor (C1, "The stated why").

### C3. Rust `std::thread::scope` and RFC 3151, with RFC 1066 and RFC 1084 as history (Rust 1.100.1; rust-lang/rfcs `058b4d0`)

A closure scope in the standard library: every thread spawned in it is joined before `scope` returns. Stable since 1.63.0. Read 2026-12-02.

**What it does**

Source: https://doc.rust-lang.org/1.100.1/std/thread/fn.scope.html
> Unlike non-scoped threads, scoped threads can borrow non-'static data,
> as the scope guarantees all threads will be joined at the end of the scope.

The join runs even when the closure panics:

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/thread/scoped.rs
>     // Run `f`, but catch panics so we can make sure to wait for all the threads to join.

A spawned closure must be `Send` and may live only for `'scope`:

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/thread/scoped.rs
>         F: FnOnce() -> T + Send + 'scope,

**The stated why**

RFC 3151 (the RFC text names no author; its pull request was opened by bstrie, CONTRIBUTOR, and merged 2022-01-22). Its history, and why a closure rather than a guard:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/3151-scoped-threads.md
> Fortunately, the old scoped threads could be fixed by relying on closures rather than
> guards to ensure spawned threads get automatically joined.

Its reason for scoped threads as a default:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/3151-scoped-threads.md
>   * Scoped threads are typically a better default than `thread::spawn()` because
>     they make sure spawned threads are joined and don't get accidentally "leaked".

Its reason for a handle that cannot leave the scope:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/3151-scoped-threads.md
> 4. `ScopedJoinHandle` got parametrized over `'scope` in order to prevent it from
>    escaping the scope.

History, briefly. RFC 1066 (accepted 2015) recorded why the guard design was unsound: its safety rested on a destructor, and Rust does not guarantee destructors run:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/1066-safe-mem-forget.md
> Put another way, the safety of `thread::scoped` relied
> on the fact that the `Drop` implementation for `JoinGuard` was *always* run.

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/1066-safe-mem-forget.md
> It has never been a guarantee of Rust that destructors for a type will run, and
> this aspect was overlooked with the `thread::scoped` API which requires that its
> destructor be run!

RFC 1084, "Scoped threads, take 2", by Aaron Turon (aturon, CONTRIBUTOR), opened 2015-04-23 and closed unmerged 2015-07-01, proposed the closure form:

Source: https://github.com/rust-lang/rfcs/pull/1084
> This RFC proposes an alternative to the `thread::scoped` API that does not rely
> on RAII, and is therefore memory safe even if destructors can be leaked.

**Inferred**

Inferred: in Rust, a guard value's `Drop` cannot be what makes a later use memory-safe, because safe code may skip it (`mem::forget`); a closure scope can, because `scope` does not return until every thread it spawned is joined. This concerns memory safety only: in the ordinary case a guard's `Drop` still ends what it began, as the guards in A2 and A5 restore the previous context. RFC 1066 and RFC 3151 state the parts; neither states it of handles in general. RFC 1066's framing:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/1066-safe-mem-forget.md
> Given the premise that types must be written assuming that their
> destructor may not run, it is the fault of the type in question if `mem::forget`
> would trigger memory unsafety, hence allowing `mem::forget` to be a safe
> function.

**No stated rationale found**

Not applicable: each behaviour cited has its reason stated above.

**Constraints**

- Guarantee: all threads joined before `scope` returns; a panic in a thread joined automatically at the end of the scope becomes a panic of `scope`, while a caller that joins a thread through its handle before then receives that thread's panic itself:

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/thread/scoped.rs
> /// If any of the automatically joined threads panicked, this function will panic.
> ///
> /// If you want to handle panics from spawned threads,
> /// [`join`][ScopedJoinHandle::join] them before the end of the scope.
- History: guard (`thread::scoped`, removed before 1.0), crossbeam's closure scope, then std (RFC 3151, 1.63.0).
1. Explicit or ambient: explicit; the closure receives a `&Scope`.
2. How sharing is made safe: by bounds, not by refusing it. Threads spawned in one scope share the scope and may borrow the same data: `Scope` is `Sync`, `spawn` takes `&'scope self`, and the documentation's example borrows `a` from two scoped threads at once. What the type system refuses is a spawned closure that is not `Send`, a closure whose borrows do not outlive `'scope`, and a `ScopedJoinHandle` that escapes the scope. The end of the scope blocks: it waits for every thread.

Source: https://doc.rust-lang.org/1.100.1/std/thread/struct.Scope.html
> §impl<'scope, 'env> Sync for Scope<'scope, 'env>

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/thread/scoped.rs
>     pub fn spawn<F, T>(&'scope self, f: F) -> ScopedJoinHandle<'scope, T>

Source: https://github.com/rust-lang/rust/blob/1.100.1/library/std/src/thread/scoped.rs
> /// thread::scope(|s| {
> ///     s.spawn(|| {
> ///         println!("hello from the first scoped thread");
> ///         // We can borrow `a` here.
> ///         dbg!(&a);
> ///     });
> ///     s.spawn(|| {
> ///         println!("hello from the second scoped thread");
> ///         // We can even mutably borrow `x` here,
> ///         // because no other threads are using it.
> ///         x += a[0] + a[2];
> ///     });
3. Per-unit-of-work value: not applicable; the scope carries borrowed data, not a default that calls override.
4. Use after its scope ends: refused at compile time.

**Costs and dissent**

RFC 3151 leaves async open:

Source: https://github.com/rust-lang/rfcs/blob/058b4d0f78eae7dc7d25a9371c75c0c265c6ab2e/text/3151-scoped-threads.md
> Can this concept be extended to async? Would there be any behavioral or API differences?

The std docs note a limit of the automatic join:

Source: https://doc.rust-lang.org/1.100.1/std/thread/fn.scope.html
> However, note that joining will only wait for the main function of these threads to finish; even
> when this function returns, destructors of thread-local variables in these threads might still
> be running.

**Unverified**

- That the async question in RFC 3151 is still open in std at 1.100.1 (no async scope API was looked for).

### C4. Trio's nurseries (v0.35.0) and Nathaniel J. Smith's "Notes on structured concurrency" (post dated 25 April 2018, unversioned)

Trio is a Python async library that starts a task in a nursery, an `async with` block that waits for its children; the exception found is a low-level system task, which goes into an internal nursery instead (Constraints, below). Smith is Trio's author by its own record:

Source: https://github.com/python-trio/trio/blob/v0.35.0/pyproject.toml
> authors = [{name = "Nathaniel J. Smith"

Read 2026-12-02.

**What it does**

The block does not exit until every task in it has finished; then the nursery is closed:

Source: https://github.com/python-trio/trio/blob/v0.35.0/docs/source/reference-core.rst
> * Since all of the tasks are running concurrently inside the ``async
>   with`` block, the block does not exit until *all* tasks have
>   completed.

Source: https://github.com/python-trio/trio/blob/v0.35.0/docs/source/reference-core.rst
>   * The nursery is marked as "closed", meaning that no new tasks can
>     be started inside it.

A nursery is an explicit object that may be passed to another task, which may then start tasks in it while the block is open:

Source: https://github.com/python-trio/trio/blob/v0.35.0/docs/source/reference-core.rst
> The solution here is simple once you see it: there's no requirement
> that a nursery object stay in the task that created it!

Starting a task in a closed nursery raises:

Source: https://github.com/python-trio/trio/blob/v0.35.0/src/trio/_core/_run.py
>             RuntimeError: If this nursery is no longer open
>                           (i.e. its ``async with`` block has
>                           exited).

Trio's API is not thread-safe:

Source: https://github.com/python-trio/trio/blob/v0.35.0/docs/source/reference-core.rst
> The vast majority of Trio's API is *not* thread safe: it can only be
> used from inside a call to :func:`trio.run`.

A per-request value travels in `contextvars`, which Trio copies into worker threads; a value set in a copy does not reach the parent:

Source: https://github.com/python-trio/trio/blob/v0.35.0/docs/source/reference-core.rst
> But it also means that as the context is not the same but a copy, if you `set` the
> context variable value *inside* one of these functions that work in threads, the
> new value will only be available in that context (that was copied).

**The stated why**

Trio's design document ties nurseries to propagating exceptions. The lines quoted from it are Nathaniel J. Smith's (`njsmith`), per `git blame` at the tag, apart from one later change of case by `oremanj`:

Source: https://github.com/python-trio/trio/blob/v0.35.0/docs/source/design.rst
> we
> feel that there are far too many situations where no human will ever
> look at stderr and notice the problem, and insist that Trio APIs find
> a way to propagate exceptions "up the stack" – whatever that might
> mean.

And to an invariant about causality, with passing the nursery as the marked exception:

Source: https://github.com/python-trio/trio/blob/v0.35.0/docs/source/design.rst
> * The only way to violate causality (which is an important feature,
>   just one that needs to be handled carefully) is to explicitly create
>   a nursery object in one task and then pass it into another task.

Smith's post gives the reason in terms of a `with` block:

Source: https://vorpus.org/blog/notes-on-structured-concurrency-or-go-statement-considered-harmful/
> But
> what if the ... code spawns a background task? Then our guarantee
> is lost: the operations that look like they're inside the with
> block might actually keep running after the with block ends, and
> then crash because the file gets closed while they're still using it.

Source: https://vorpus.org/blog/notes-on-structured-concurrency-or-go-statement-considered-harmful/
> Because nurseries follow the black box rule, they make with blocks
> work again.

On the escape hatch of passing a nursery on:

Source: https://vorpus.org/blog/notes-on-structured-concurrency-or-go-statement-considered-harmful/
> Since nursery objects have to be passed around explicitly, you can
> immediately identify which functions violate normal flow control by
> looking at their call sites, so local reasoning is still possible.

**Inferred**

None.

**No stated rationale found**

For raising `RuntimeError` on a closed nursery rather than ignoring the call: not stated in `design.rst`, `reference-core.rst` or the `start_soon` docstring at the tag. No tracker search was run.

**Constraints**

- Deployment model: one Trio run loop per thread; Trio objects belong to it.
- Guarantee: a nursery's block waits for all its tasks; an unhandled exception in a child cancels the others and is re-raised in the parent.
- The post is unversioned; it shows "Wed 25 April 2018" and is a companion to Smith's PyCon 2018 talk.
1. Explicit or ambient: the nursery is explicit; a per-request value is ambient (`contextvars`).
2. How sharing is made safe: within one thread, by the single-threaded event loop; across threads, not at all (not thread-safe; `trio.from_thread` is the bridge). The end of the block waits (awaits) for the children.
3. Per-unit-of-work value and override: a `contextvars` value is inherited by child tasks started in a nursery and copied into worker threads; a set in the child shadows it for the child only. A system task, started by `spawn_system_task` (exported by `trio.lowlevel`), needs no explicit nursery and inherits none:

Source: https://github.com/python-trio/trio/blob/v0.35.0/src/trio/_core/_run.py
>         * They don't need an explicit nursery; instead they go into the
>           internal "system nursery".

Source: https://github.com/python-trio/trio/blob/v0.35.0/src/trio/_core/_run.py
>         * System tasks do not inherit context variables from their creator.

4. Use after its scope ends: an error, `RuntimeError("Nursery is closed to new arrivals")`.

**Costs and dissent**

Trio's own docs advise against context variables where arguments will do:

Source: https://github.com/python-trio/trio/blob/v0.35.0/docs/source/reference-core.rst
> But have in mind that in many cases it might be a lot simpler to *not* use context
> variables in your own code and instead pass values in arguments, as it might be more
> explicit and might be easier to reason about.

Research 16 S1 records Martin Sústrik's doubt that Trio can express a scope with a deadline wait; not re-checked here.

**Unverified**

None beyond the above.

### C5. What Rust users and Python users expect of a handle shared between threads or tasks (Rust 1.100.1; API Guidelines `97a0969`; Python 3.15; python/peps `11c90dd`)

The candidates the leads named. Read 2026-12-02.

**What it does**

Rust. The Book describes what the type system ensures, not what users expect:

Source: https://doc.rust-lang.org/1.100.1/book/ch16-04-extensible-concurrency-sync-and-send.html
> The Sync marker trait indicates that it is safe for the type implementing
> Sync to be referenced from multiple threads.

Source: https://doc.rust-lang.org/1.100.1/book/ch16-04-extensible-concurrency-sync-and-send.html
> Therefore, Rust’s type system and trait bounds ensure that you can never
> accidentally send an Rc<T> value across threads unsafely.

The API Guidelines' C-SEND-SYNC is guidance to library authors, with no reason given beyond its title:

Source: https://github.com/rust-lang/api-guidelines/blob/97a0969cb07fe4cabb0eed8a56234053f47d83dc/src/interoperability.md
> ## Types are `Send` and `Sync` where possible (C-SEND-SYNC)

Python. The glossary defines thread-safe and context variables; it states no expectation:

Source: https://docs.python.org/3.15/glossary.html
> A module, function, or class that behaves correctly when used by multiple
> threads concurrently.

Source: https://docs.python.org/3.15/glossary.html
> Context variables are primarily used to isolate state between
> concurrent asynchronous tasks.

The "Thread Safety Guarantees" page (3.15) defines five levels for documenting the C API and built-in types, from "Incompatible" to "Atomic"; one of them:

Source: https://docs.python.org/3.15/builtins/threadsafety.html
> A function or operation that is safe for concurrent use on the same
> object. The implementation uses internal synchronization (such as
> per-object locks or
> critical sections) to protect shared
> mutable state, so callers do not need to supply their own locking.

Whether a thread inherits the caller's context variables differs by build:

Source: https://docs.python.org/3.15/howto/free-threading-python.html
> In the free-threaded build, the flag thread_inherit_context
> is set to true by default which causes threads created with
> threading.Thread to start with a copy of the
> Context() of the caller of
> start().  In the default GIL-enabled build, the flag
> defaults to false so threads start with an
> empty Context().

**The stated why**

The Book's reason that not every type is thread-safe (the Rust project, as authors of the Book):

Source: https://doc.rust-lang.org/1.100.1/book/ch16-03-shared-state.html
> The reason is that
> thread safety comes with a performance penalty that you only want to pay when
> you really need to.

The nearest a primary source comes to stating an expectation is a PEP author's claim of what is "intuitively expected" of a `with`-scoped value under concurrency. PEP 550 (Yury Selivanov and Elvis Pranskevichus, authors; status Withdrawn), on a `decimal` context set in a `with` block inside two interleaved generators:

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0550.rst
> The intuitively expected value of ``items`` is::

PEP 567 (Selivanov, author; Final), which calls itself "a simplified version of :pep:`550`":

Source: https://github.com/python/peps/blob/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0567.rst
> Thread-local variables are insufficient for asynchronous tasks that
> execute concurrently in the same OS thread.  Any context manager that
> saves and restores a context value using ``threading.local()`` will
> have its context values bleed to other code unexpectedly when used
> in async/await code.

These are the PEP authors' statements of what they take to be intuitive, not a report of what users said.

**Inferred**

Inferred: Rust answers "may this be shared between threads?" in the type, at compile time. Python has no equivalent compile-time check: a Python library states its answer in documentation, and may also enforce it at run time or synchronise internally, as `sqlite3` refuses a connection used from another thread with `ProgrammingError` by default (B5) and `logging` takes locks (B1).

**No stated rationale found**

No primary source found that states what Rust users, or Python users, expect of a handle, logger, client or context used from several threads or tasks at once. Looked in: the Rust Book chapters 16.3 and 16.4 at 1.100.1; the API Guidelines' interoperability page at `97a0969` (C-SEND-SYNC); the Python 3.15 glossary, the "Thread Safety Guarantees" page and the free-threading HOWTO, each searched for "expect"; PEPs 550, 567 and 703 at `11c90dd`, searched for "expect". The statements of expectation found are each one person's, not a survey: a PEP author's "intuitively expected" (PEP 550, above); several in a Python forum thread on a thread's context, in both directions, and a core developer's reading of that thread's consensus, "what most contextvar users want" (B4); and, in issue 4867 (C1), tigrannajaryan's (MEMBER). That person supposed what others expect, on 2026-02-04:

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/4867#issuecomment-3844506778
> I would imagine most people (including those who don't read documentation) have the expectation that they are concurrency-safe.

and, the day before, had twice stated their own expectation as a caller of OpenTelemetry's Go API, opening the issue and on MrAlias's proposal:

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/4867
> My expectations after reading this sentence was that if I obtain an instrument in a particular language implementation, it should be safe to calls its methods concurrently.

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/4867#issuecomment-3843570471
> My expectation is that either the interface method explicitly documents that it is safe to do so or doesn't. When it is explicitly documented that it is safe I expect the call to be safe regardless of what interface implementation I use. When it does not document that then I can only assume it is unsafe and I will have to use my own locks to avoid concurrent calls.

**Constraints**

The Book describes Rust's compile-time rule: a type that is not `Sync` cannot be referenced from several threads. The Python page's levels are documentation vocabulary for the C API and built-in types.

**Costs and dissent**

The Book (ch16-03) and tigrannajaryan's comment in issue 4867 both name the performance cost of thread safety; the latter judged it "minimal" for metric instruments.

**Unverified**

Any claim about what users "expect" beyond these documents.

### C6. Go's `context.Context` (go1.27.4), optional lead

Go's per-request value: deadlines, cancellation and request-scoped values, passed explicitly. A comparable that chose an explicit argument, and chose against storing a per-request value in a longer-lived struct. Read 2026-12-02.

**What it does**

Source: https://github.com/golang/go/blob/go1.27.4/src/context/context.go
> // Do not store Contexts inside a struct type; instead, pass a Context
> // explicitly to each function that needs it.

Source: https://github.com/golang/go/blob/go1.27.4/src/context/context.go
> // The same Context may be passed to functions running in different goroutines;
> // Contexts are safe for simultaneous use by multiple goroutines.

After cancellation the context still answers; `Err` reports why:

Source: https://github.com/golang/go/blob/go1.27.4/src/context/context.go
> 	// After Err returns a non-nil error, successive calls to Err return the same error.

**The stated why**

Sameer Ajmani, on the Go blog (29 July 2014, unversioned), on why one context goes to many goroutines:

Source: https://go.dev/blog/context
> The set of goroutines working on a request typically needs access to
> request-specific values such as the identity of the end user, authorization
> tokens, and the request’s deadline.

Source: https://go.dev/blog/context
> A Context is safe for simultaneous use by multiple goroutines.
> Code can pass a single Context to any number of goroutines and cancel that
> Context to signal all of them.

Jean Barkhuysen and Matt T. Proud, on the Go blog (24 February 2021, unversioned), on why not to store it in a struct:

Source: https://go.dev/blog/context-and-structs
> The problem with it is that when you store the context in a struct, you obscure lifetime to the callers, or worse intermingle two scopes together in unpredictable ways:

Source: https://go.dev/blog/context-and-structs
> This prevents the callers of Fetch and Process (which may themselves have different contexts) from specifying a deadline, requesting cancellation, and attaching metadata on a per-call basis.

**Inferred**

Inferred, read from source: `cancel` stores the error before it closes the done channel, so a call to `Err` that races a cancellation can wait for that close.

**No stated rationale found**

Not applicable.

**Constraints**

1. Explicit or ambient: explicit, the first parameter by convention.
2. How sharing is made safe: immutable bindings plus internal atomics and a mutex; the values a context carries must themselves be safe for simultaneous use, which the 2014 post puts on the caller. `Err` takes an atomic fast path and, once it sees an error, waits on the done channel; `Done` takes a mutex only while its channel has not yet been created:

Source: https://github.com/golang/go/blob/go1.27.4/src/context/context.go
> 	// An atomic load is ~5x faster than a mutex, which can matter in tight loops.

Source: https://github.com/golang/go/blob/go1.27.4/src/context/context.go
> 		// Ensure the done channel has been closed before returning a non-nil error.
> 		<-c.Done()

Source: https://go.dev/blog/context
> Value allows a Context to carry request-scoped data.
> That data must be safe for simultaneous use by multiple goroutines.

3. Per-unit-of-work value and override: `WithValue` returns a derived context; a caller overrides for one call by passing a derived context. The 2021 post's reason is exactly per-call control.
4. Use after its scope ends: a cancelled context stays usable; `Done` is closed and `Err` is non-nil. Nothing is refused.

**Costs and dissent**

The 2021 post names `net/http`'s context-in-struct as a backward-compatibility exception, and calls storing a context in a struct "disfavored".

Source: https://go.dev/blog/context-and-structs
> It also highlights a rare case where storing Context in a struct type may make sense, and how to do so safely.

**Unverified**

Whether any Go API states a reason for permitting an ended (cancelled) context to remain usable; not looked for.

### C7. Sentry's SDK specification: from Hub and Scope to three scopes (getsentry/sentry-docs at `f3d9278`; RFC 0122, unmerged, at `c4b1fb4`), optional lead

Sentry's SDKs apply contextual data, such as the user and tags, to every event captured during a request. Their shared SDK specification replaced a per-thread stack of mutable scopes with scopes that fork on write. Added at the first review. Read 2026-12-02.

**What it does**

The old model is marked deprecated. A new thread's hub started from the main hub, not from the thread that started it:

Source: https://github.com/getsentry/sentry-docs/blob/f3d9278db58c4611d36b97aec79cef386b6be032/develop-docs/sdk/foundations/state-management/hub-and-scope/index.mdx
> When a new thread or execution context is created, the current hub **SHOULD** be initialized as a clone of the main hub's top stack entry, giving it the same client and a copy of the scope.

The new model keeps a per-request scope ambient, forked at a request, a job or a task:

Source: https://github.com/getsentry/sentry-docs/blob/f3d9278db58c4611d36b97aec79cef386b6be032/develop-docs/sdk/foundations/state-management/scopes/index.mdx
> The isolation scope **MUST** contain data specific to the current execution context: a single request (on a server), a single tab (in a browser), or a single user session (on mobile).

Source: https://github.com/getsentry/sentry-docs/blob/f3d9278db58c4611d36b97aec79cef386b6be032/develop-docs/sdk/foundations/state-management/scopes/index.mdx
> The isolation scope **SHOULD** be implemented using a context variable, thread-local storage, async-local storage, or an equivalent mechanism appropriate for the platform.

Source: https://github.com/getsentry/sentry-docs/blob/f3d9278db58c4611d36b97aec79cef386b6be032/develop-docs/sdk/foundations/state-management/scopes/index.mdx
> SDKs **SHOULD** fork the isolation scope at natural isolation boundaries:
> - Incoming HTTP request (server)
> - New tab or navigation (browser)
> - New user session (mobile)
> - Queue job or background task

Source: https://github.com/getsentry/sentry-docs/blob/f3d9278db58c4611d36b97aec79cef386b6be032/develop-docs/sdk/foundations/state-management/scopes/index.mdx
> After forking, the original and forked scopes are fully independent. Mutations to either do not affect the other.

Data passed with one capture overrides every scope:

Source: https://github.com/getsentry/sentry-docs/blob/f3d9278db58c4611d36b97aec79cef386b6be032/develop-docs/sdk/foundations/state-management/scopes/index.mdx
> When the same key exists in multiple scopes, the more specific scope wins: current > isolation > global. Event-level data (from step 4) takes highest precedence.

**The stated why**

The specification pages (project documentation, no individual speaker):

Source: https://github.com/getsentry/sentry-docs/blob/f3d9278db58c4611d36b97aec79cef386b6be032/develop-docs/sdk/foundations/state-management/scopes/index.mdx
> This replaces the old model where users had to manually create hub clones to achieve isolation in async contexts.

Source: https://github.com/getsentry/sentry-docs/blob/f3d9278db58c4611d36b97aec79cef386b6be032/develop-docs/sdk/foundations/state-management/hub-and-scope/index.mdx
> The decision to remove the Hub from all Sentry SDKs was confirmed on 2024-05-03

RFC 0122, a draft in pull request getsentry/rfcs#122, open and unmerged, by `mydea` (MEMBER), read at the branch head; it is cited as a proposal, not as adopted text:

Source: https://github.com/getsentry/rfcs/blob/c4b1fb4fd2915246760156285393340af093d591/text/0122-sdk-hub-scope-merge.md
> Apart from generally being unclear to users - what is applied when, why, how? - there are also problems with the way we currently instruct users to add event data.

Source: https://github.com/getsentry/rfcs/blob/c4b1fb4fd2915246760156285393340af093d591/text/0122-sdk-hub-scope-merge.md
> A major reason for this change is also to better align with OpenTelemetry. In OpenTelemetry (OTEL), the equivalent to our scope is the "Context". However, the Context is immutable in OTEL, and works via copy-on-write - so each time you want to change _anything_ on the context, you fork it.

Why the concepts are aligned across every SDK, even where an environment has only one execution context:

Source: https://github.com/getsentry/rfcs/blob/c4b1fb4fd2915246760156285393340af093d591/text/0122-sdk-hub-scope-merge.md
> However, we still want to align the concepts across all SDKs for the following reasons:
>
> 1. To ensure the experience is somewhat consistent across SDKs, and concepts can be ported.
> 2. To handle isomorphic cases, e.g. in JS you have Server and Client code, and it should be as portable as possible.
> 3. To prepare for the future - even if e.g. multi-execution-context is not important in an SDK right now, it may become so in the future.

and why the per-request scope is ambient rather than passed:

Source: https://github.com/getsentry/rfcs/blob/c4b1fb4fd2915246760156285393340af093d591/text/0122-sdk-hub-scope-merge.md
> Similar to the global scope, it does not matter where you call it, but you can always be sure that data is correctly attached/available. This can especially be useful when writing hooks or plugins where you may not easily get access to the scope of a request:

**Inferred**

Under the old model, data set on a request's scope in one thread did not follow into a thread it started, which began from the main hub (read from the SHOULD above; no SDK was read).

**No stated rationale found**

For starting a new thread's hub from the main hub rather than from the starting thread: the deprecated page states the rule without a reason.

**Constraints**

1. Explicit or ambient: ambient; top-level calls write to the current execution context's isolation scope.
2. How sharing is made safe: by forks, which the specification calls copy-on-write: after a fork, "the original and forked scopes are fully independent". The isolation scope holds the current execution context's data, SHOULD be forked at the boundaries quoted above, and SHOULD NOT be forked "more than necessary"; the current scope MUST be forked when a span starts and whenever the isolation scope is. That each execution context always has exactly one current and one isolation scope is the unmerged RFC's wording ("For each execution context, there will _always_ be exactly one current & isolation scope"), not the specification's. The old model required "concurrency-safe context storage". Whether a call can block: Unverified.
3. Per-unit-of-work value and override: the isolation scope holds per-request data; data passed with one capture wins over every scope.
4. Use after its scope ends: a fork made by `withScope` is "discarded when the callback returns"; what a write to it after that does is not stated (Unverified).

**Costs and dissent**

- The reversal itself: the Hub is deprecated. The page's own changelog dates the deprecation differently from the confirmation quoted above:

Source: https://github.com/getsentry/sentry-docs/blob/f3d9278db58c4611d36b97aec79cef386b6be032/develop-docs/sdk/foundations/state-management/hub-and-scope/index.mdx
>     date: 2024-03-15
>     summary: Deprecated — superseded by three-scope model (RFC 0122)

- The new model warns against forking too much:

Source: https://github.com/getsentry/sentry-docs/blob/f3d9278db58c4611d36b97aec79cef386b6be032/develop-docs/sdk/foundations/state-management/scopes/index.mdx
> SDKs **SHOULD NOT** fork isolation scopes more than necessary — excessive forking reintroduces the problems isolation scopes are designed to solve.

**Unverified**

- What sentry-python and sentry Rust do; their code and changelogs were not read.
- Whether the confirmed decision matches the RFC's draft text; the pull request's comments were not read.

## Comparables that chose otherwise

Relative to the interim in `SharedHandle`, under which one handle may be used from several threads or tasks at once, and to the handle's carried tenant, which each write may override. The heading compares with the interim only; it does not treat the interim as decided. Each comparable's why is given where its authors stated one.

- **`sqlite3` (B5)** refuses, by default, a connection used from a thread other than its creator's, with `ProgrammingError`. The 3.4 documentation gave older SQLite versions as the reason; the current maintainer keeps the check because changing it would be "a breaking change", and because a thread-safe SQLite pointer does not make the Python wrapper object thread-safe.
- **sqlx (A7)** lets a connection serve one task at a time (`&mut self`), and shares a pool instead. Its documentation says a single connection "(in general) cannot be used by multiple threads simultaneously for various reasons", and that a `Mutex` around one "will make it a huge bottleneck"; one pool for the whole application keeps within the database server's connection limit, with callers waiting in a fair queue.
- **Guards bound to one thread (A1, A2, A5).** `tracing`'s `EnteredSpan` and OpenTelemetry Rust's `ContextGuard` are `!Send` on purpose: each restores a thread-local when dropped, so it "must be *dropped* on the same thread that it was created" (A2), and holding one across an `.await` "may cause inconsistent and buggy behavior" (A5). `metrics`' `LocalRecorderGuard` is `!Send` too, with no stated reason found (A1). Each guards an ambient value kept per thread.
- **tokio's task-locals (A4)** are not inherited by a spawned task: their "design is fundamentally tied to scopes".
- **Trio (C4)** keeps most of its API "*not* thread safe": usable only inside `trio.run`. No reason for that was quoted, and C4 records no search for one.
- **Dissent inside OpenTelemetry (C1).** A Go SIG maintainer opposed making the API's concurrency requirement normative, as creating "a false sense of safety", and later agreed to the 2026 wording, which requires that implementations be documented as safe "by default". Another member, of the Technical Committee, recommended a safe interface by default, with an optional non-safe one documented as such, such as a single-threaded Rust API. A Rust request for a `!Send` metrics API, for performance, is open (opentelemetry-rust#1386).
- **On the carried value.** `LoggerAdapter` (B1), by default, drops the `extra` a call passes and keeps its own, because it "is for when you have a fixed set of `extra` values"; per-call merging is an opt-in since 3.13. Go's `context` documentation advises against storing a context in a struct (C6), and the Go blog's 2021 post gives why: "when you store the context in a struct, you obscure lifetime to the callers", and it prevents per-call control.

## Leads that did not hold

Each research subagent was given leads from the author's memory and from research 16 to check. These did not hold, or held only in part.

### Group A, Rust

- Lead 2, "`Span::enter` returns `Entered`, which is `!Send` (`PhantomNotSend`)": at 0.1.44, `Entered` is `Send` (docs.rs, auto traits) and its struct has no `PhantomNotSend`. `!Send` is `EnteredSpan` (from `Span::entered`). `Entered` is `!Send` only on the unreleased 0.2 `master` (#1001, #923).
- Lead 1, "find the authors' stated why for the guard being `!Send`": none found; the `!Send` follows from the guard's fields (Inferred).
- Lead 1, version: `metrics` is 0.25.1 and `metrics-util` 0.21.0 today, not 0.24.6 and 0.20.4 as in research 16. On the points read here, the source matches research 16's account of 0.24.6; no diff between the versions was read.

### Group B, Python

- **Lead 1 (logging):** the docs' word is "intended to be thread-safe", not a promise; PEP 282 states thread safety as a requirement and gives no reason. A log call does not take the module lock on every call: of the functions on its path that were read, only `isEnabledFor` takes it, on a level-cache miss, and `callHandlers` walks the handler list without a lock (source comment citing gh-79366). The per-handler lock does hold.
- **Lead 3 (contextvars):** `reset` with a token from another context does raise `ValueError` ("was created in a different Context"), but no stated reason for it was found. The 3.15 `contextvars` docs do not list that error at all; only PEP 567 and `Python/context.c` do.
- **Lead 4 (threads):** the flag is not from PEP 703, which does not mention it. It came from gh-128555 and landed with gh-130010 (the `warnings` change); gh-128209, the "context keyword parameter" pull request, is unmerged per the GitHub API (looked up, not saved to the manifest, not cited); gh-130010's file list includes `Lib/threading.py`. At `v3.15.2` the default is on only for free-threaded builds; the proposal to flip it everywhere (gh-154549) is open and its warning pull request was closed unmerged.
- **Lead 6 (TaskGroup):** gh-90908 gives what TaskGroup is (structured concurrency "similar to nurseries in Trio") and how it differs from EdgeDB's, not why structured concurrency was wanted.

### Group C, cross-language

- **OpenTelemetry's requirements "stated once across languages" (C1).** Held in part, with a change of wording: since pull request 4887 (2026) and, per its author, 4868 and 4885, each says "MUST be documented that implementations need to be safe for concurrent use by default", not "all methods ... are safe to be called concurrently". The older wording was called non-normative in issue 4867. The trace section still says "Not all of API functions are safe to be called concurrently".
- **Calls on an ended span are ignored (C1).** Held in part: a SHOULD, with an exception for streaming implementations. The section before it also says the methods "may" not be called after the span is finished: "none of the below may be called after the `Span` is finished".
- **The context specification says what languages must provide (C2).** Held in part: it requires a `Context` implementation only where no widely used one exists, and leaves explicit or implicit to the language; the current-context operations are optional. Its stated why is in OTEP 0066, not the specification.
- **Research 16 S1 on Smith's post.** Research 16 describes the link as a "dated URL, no version"; the URL itself carries no date. The page shows "Wed 25 April 2018".
- **OpenTelemetry's supplementary guidelines on thread safety (optional lead).** None found. The metrics and logs supplementary guidelines at `v1.63.0` mention threads only in passing; `library-guidelines.md` has a "Concurrency and Thread-Safety" section that only points to the API files.
- **A PEP that states what users expect (C5).** None states a user expectation; PEP 550 states the authors' "intuitively expected" value.

## Leads not examined

- slog `Logger` (optional): dropped to keep the survey to one or two systems per form. Sentry's cross-SDK specification, which defines the `Hub`, is C7 (sentry Rust's own code was not read), and the `log` facade is A9, both added at the first review.
- None of the required leads was dropped. Lead 8 (a task that outlives its block, in tokio) is covered inside A4, beside lead 4.
- **Lead 5, `requests.Session`:** dropped; `sqlite3`'s `check_same_thread` covers "refuses sharing, with its why", and the target is one or two systems per form.
- **Earlier research:** research 16 (B1, D4) and research 19 were used for leads only and were not compared with these findings; nothing here is copied from them.
- **Optional leads:** structlog, OpenTelemetry Python's context, sentry-python's own scopes code, httpx, and the free-threading HOWTO on built-in types were not examined, for time. `asyncio.to_thread` was examined inside B3.
- RFC 3151's pull request thread (rust-lang/rfcs#3151) and tracking issue rust-lang/rust#93203: not fetched; the RFC text was enough for its stated why.
- The "leakpocalypse" post (`cglab.ca/~abeinges/blah/everyone-poops/`) and rust-lang/rust#24292: not fetched; RFC 1066 covers the history in the project's own record.
- OpenTelemetry pull requests 4868 and 4885 (the metrics and logs rewordings): not fetched; 4887 and issue 4867 carry the reason.
- Go's `net/http` context-in-struct case in detail.
- tracing-appender's `NonBlocking` writer (0.2.5 on crates.io today): per docs.rs, cloneable, `Send` and `Sync`, returned with a `WorkerGuard`, and counting the logs it drops when lossy; research 13 and 16 cover it, and it was not examined here.
- rust-prometheus's local metrics (`src/counter.rs` and `src/lib.rs` at `v0.14.0`), which cijothomas named in issue 4867 (C1): a counter's `local()` returns an unsync counter for use on one thread, and the module is documented as giving better performance; not examined further.
- OpenTelemetry Rust's planned bound instruments (opentelemetry-rust#1374), to which a maintainer pointed in #1386 (C1): attributes bound once to an instrument and attached to each later call; not examined.
- PyO3's rules for sharing a class it exposes between Python threads, on the default and the free-threaded builds. They bear on how the Python client, a binding over the Rust core, could carry either answer (see "One behaviour for both clients"); they were not surveyed.

## Weighing the findings, by candidate answer

The sections from here to the end were written after the first adversarial review. They report and recommend nothing. Where they say a client "could" do something, or what a check could do, it is a possibility the findings leave open, not a proposal.

Each candidate answer to open question 27 is taken in turn, and under each the same five questions in the same order: threads, async tasks, the carried tenant binding, a thread or task that outlives the block, and what users are stated to expect. The order of the candidates is not a preference.

### What each fit faces

Every fit below faces three things in which this client may differ from a comparable:

- **A write never fails and never blocks.** `NeverFailsNeverBlocks`: opening a handle, closing one and writing never fail and never block, and a write returns nothing.
- **A handle carries a tenant binding.** A handle is opened with a tenant or none, and no rule changes it afterwards; each write may name its own tenant, which wins (`let bound = tenant ?? handle.tenant`).
- **One behaviour serves Rust and Python.** The maintainer's standing guidance asks for one behaviour in both clients, and `AGENTS.md` puts behaviour in the core, with the clients translating it.

A comparable justifies only with a reason its authors stated and an argument that the reason fits this client (`CONTEXT.md`, "Citing a comparable"); otherwise it informs. A fit that rests on any Inferred step informs. Every fit verdict below is "informs".

### A reading that bears on every fit

As specified, a handle holds no rows, its tenant does not change after it is opened, and its status changes once, from open to closed (`ClientHandle`, `OpenClientHandle`, `CloseClientHandle`). Its comment adds that "Many are open at once" (lines 210 to 213), and each handle names its confluence (lines 214 to 223). So the state that several threads or tasks reach at once already exists behind the handles, in their confluence, whatever the answer to open question 27; what the question adds is one handle's own state, its tenant and its status, reached from several at once. The status is the state a write and a close on two threads would both reach, and the rules do not order them ("A thread or task that outlives the block", below). This is a reading of the rules; the specification states no implementation. It bears on the comparables whose locks guard a shared backend, a handler (B1) or a logger (A9), which correspond to what sits behind the handles rather than to one handle (Inferred).

### Candidate 1: a handle may be used from several threads or tasks at once

This is the interim in `SharedHandle`; the heading names it, and decides nothing.

**Threads.**

- *Comparables.* A value meant to be shared between threads, explicit in each case but `log`'s global logger, which is ambient (A9): `metrics`' `Counter` (A1), `tracing`'s `Span` (A2), `reqwest::Client` (A8), sqlx's `Pool` (A7), `log`'s global logger (A9), CPython's `Logger` (B1), the OpenTelemetry API's Span, instruments and Logger (C1), and Go's `context.Context` (C6).
- *Their stated why.* `log`: "Each instance of `Log` can be shared among many threads concurrently (due to the global nature)" (A9). OpenTelemetry: one span for one incoming request, written to from two threads at once, the reviewers' scenario that the pull request's author adopted (C1); in 2026, in the issue behind the rewording, reasons from two members of the Technical Committee, which the project's record names as the specification's maintainers: that instrumentation authors must be able to rely on the API being safe whatever the implementation, and that concurrent safety is "table stakes for a useful metrics system", whose clear signalling outweighs the extra effort on other implementations (C1). Go: "The set of goroutines working on a request typically needs access to request-specific values" (C6). sqlx: one pool for the whole application keeps within the database server's connection limit, with callers waiting in a fair queue (A7). `reqwest`: reuse of one client, for its connection pool; A8 records no search for a reason to share it between threads. PEP 282 states thread safety as a requirement and gives no reason (B1). A1 and A2 record no search for why `Counter` or `Span` is `Send + Sync`.
- *How they make it safe.* An atomic add, which does not wait on a 64-bit target and may fall back to a global lock on a 32-bit one (A1, Inferred from source). Locks, on which a call can wait (B1, Inferred from source; A9, where an implementation takes one). Immutable bindings, with the values bound left to the caller or to their own synchronisation (C2, C6, A5): OpenTelemetry Rust keeps a span in a context behind a `Mutex` (A5), Go's `Done` takes a mutex while its channel is not yet made and `Err` can wait on a racing cancellation (C6, Inferred from source), and the context specification is silent on blocking (C2). For OpenTelemetry's `End`: locks minimised, and no blocking I/O outside excluded processors and exporters (C1).
- *Fit.*
  - *Never fails, never blocks.* Of the mechanisms found, only the atomic add is read as not waiting, and on a 32-bit target without 64-bit atomic instructions it falls back to a global lock (A1, Inferred); the locks can wait (B1, A9, both Inferred), sqlx's stated reason for one shared pool has callers wait in a fair queue (A7), and the immutable comparables do not settle blocking for what they carry (C2, A5, C6). OpenTelemetry's specification once held both a thread-safe span and an `End` that must not block, which the author of pull request 1555 called "a logical inconsistency", and resolved it by narrowing non-blocking to no blocking I/O and minimal locking (C1). Under the reading above, the state a lock in B1 or A9 guards corresponds to what sits behind the handles, which is shared whatever the answer; a handle's own state is a tenant that does not change and a status that changes once, which is the state a write and a close on two threads would both reach.
  - *A tenant binding.* The comparables whose stated reason concerns a per-request value shared across threads, OpenTelemetry's request span (C1) and Go's request values (C6), are the nearest to a handle carrying a tenant; Go also requires the carried data to be safe for simultaneous use. The others named share a value meant for the whole process or for reuse: A9's global logger, one per process, with no per-request value in its trait, and A8's client, reused for its connection pool, whose per-request settings were not read.
  - *One behaviour.* Rust states sharing in the type (`Send`, `Sync`), and C-SEND-SYNC tells library authors to make types `Send` and `Sync` "where possible" (A6); Python states it in documentation (B1). The same rule would be stated in both, and checked only in Rust (C5, Inferred).
  - **Informs.** The stated reasons concern values their authors meant to be shared; whether a client handle is such a value is the question itself.

**Async tasks.**

- *Rust.* A value given to `tokio::spawn` must be `Send`, so that the runtime can move the task between threads while it is suspended at an `.await`, and `'static`, because "the compiler is unable to reason about how long a newly spawned task stays around" (A4). So a handle could reach a spawned task only as an owned or reference-counted value, not as a borrow from a closure scope (Inferred, A4). Threads spawned inside `std::thread::scope` may borrow it (C3). Holding a guard for an ambient value across an `.await` is the documented hazard (A2, A5); Clippy's `await_holding_invalid_type` flags it only for guard types the user lists, as `tracing`'s unreleased `main` suggests (A3, A2). A handle passed as an argument sets no ambient value (a reading of the rules).
- *Python.* Tasks share one event-loop thread, and almost all asyncio objects are documented as not thread-safe (B6). Nothing in the language stops one object being passed to several tasks (B2).
- *Fit.*
  - *Never fails, never blocks.* The bounds and the hazard concern how a value reaches a task and what it holds across an `.await`, not a call failing or waiting; a shared handle holding no ambient state is outside the `.await` hazard (a reading).
  - *A tenant binding.* Every task writing through one shared handle writes under its tenant unless the write names its own; nothing in A4 or B6 bears on that.
  - *One behaviour.* `tokio::spawn`'s `Send` bound has no Python counterpart. tokio's `spawn_local` runs `!Send` tasks on the current thread, with `'static` and no `Send` (A4), and asyncio's tasks share one thread (B6).
  - **Informs.**

**The tenant binding.**

- *Sharing a handle shares its tenant.* Every thread or task writing through one handle writes under its tenant, unless the write names its own.
- *The same precedence.* OTEP 4931's context-scoped attributes, for which the OTEP names multi-tenancy as a typical use case, give an item's own attribute priority over the context's (C2; an accepted OTEP, whose place in the specification proper and whose implementation were not checked); Sentry gives data passed with one capture priority over every scope (C7). Sentry carries the default ambiently, in a scope; OTEP 4931 in a `Context` that is either current or explicitly set as an item's parent, and the context specification leaves explicit or implicit use to each language (C2).
- *The opposite default.* `LoggerAdapter` drops a call's own `extra` unless built with `merge_extra=True`, because it "is for when you have a fixed set of `extra` values" (B1).
- *Per-call control.* Go's `context` package documentation says to pass a context explicitly to each function rather than store it in a struct, and the Go blog's 2021 post gives the reason, that callers can attach values "on a per-call basis" (C6).
- *Fit.*
  - *Never fails, never blocks.* OTEP 4931 makes the feature opt-in, partly for "any performance hit due to additional allocations" (C2); an allocation is a cost, and the OTEP says nothing of waiting or failing (searched for "block", "wait", "fail", "error" and "lock"). The others say nothing about the cost of applying the default.
  - *A tenant binding.* OTEP 4931's precedence matches `tenant ?? handle.tenant`, and its stated reason, that an SDK instance per tenant "can be prohibitive", concerns a pipeline per tenant, which this client, as specified, does not have. Go's stated reason, per-call control, concerns the same kind of per-call value as a write's own tenant; the specification gives no reason of its own for letting a write name one.
  - *One behaviour.* OTEP 4931 and Sentry's scopes are each specified once for many languages: Sentry's ambiently, OTEP 4931's in a `Context` used explicitly or implicitly as each language does (C2). This client's tenant is an explicit argument in both clients, so the binding does not differ between them.
  - **Informs.**

**A thread or task that outlives the block.**

- *As specified.* A write through a handle whose block has ended is discarded and counted (`DiscardWriteThroughClosedHandle`). Under sharing, such a write can come from a thread or task the handle was passed to (research 19 read the same of a write while establish is ending).
- *Comparables.* OpenTelemetry's implementations SHOULD ignore calls on an ended span, with an exception for streaming implementations; no stated reason was found (C1). Trio and `asyncio.TaskGroup` raise `RuntimeError` on a closed nursery or a finished group (C4, B6). `std::thread::scope` refuses at compile time a borrow that outlives it, and RFC 1066 and RFC 3151 give the reason that its memory safety cannot rest on a destructor, which safe code may skip (C3). Python leaves the name bound after a `with` block (B2).
- *Ordering.* The rules do not order a write on one thread against a close on another (a reading of the rules). One of OpenTelemetry's 2019 reviewers discouraged starting a span on one thread and ending it on another (C1).
- *Fit.*
  - *Never fails, never blocks.* The discard and the count give such a write an outcome that neither fails nor blocks. Trio's and asyncio's refusals raise, which the promise excludes for a write; a compile-time refusal fails nothing at run time, and exists only in Rust.
  - *A tenant binding.* A write after the block is discarded whatever tenant it names (the order of the write rules); none of the comparables bears on that.
  - *One behaviour.* Rust can refuse a borrowed handle's escape at compile time with a closure scope (C3); Python cannot (B2). The discard and the count would be the same in both.
  - **Informs.**

**What users are stated to expect.** No primary source found states what Rust users or Python users in general expect of a handle shared between threads or tasks (A, C5). Individual statements exist: an OpenTelemetry member's supposition that most people expect instruments to be safe for concurrent use, and the same member's own expectation as a reader of the specification (C5, C1); and, on whether a new Python thread should inherit the starting thread's context, statements in both directions: one core developer's reading of a forum thread's consensus that inheritance is "what most contextvar users want", and one participant's informal poll in which six of nine colleagues had taken not inheriting to be the intended purpose of context variables (B4). Both concern an ambient value, not a handle, and neither is a survey. None is a finding about users in general, and none is weighed as one.

### Candidate 2: a handle is used by one thread or task at a time

**Threads.**

- *Comparables that refuse sharing.* `sqlite3` refuses, at run time and by default, a connection used from a thread other than the one that created it (B5); sqlx gives a connection to one task at a time through `&mut self`, and the connection is `Send`, so it may pass from one task to another (A7, Inferred); `tracing`'s `EnteredSpan`, OpenTelemetry Rust's `ContextGuard` and `metrics`' `LocalRecorderGuard` are `!Send`, and `tracing`'s source says it still wants its guards `Sync` (A2, A5, A1); most of Trio is usable only inside `trio.run` (C4). They refuse different things (a reading of these sections): the candidate's words, one thread or task at a time, describe sqlx's restriction; `sqlite3`, the guards and Trio instead bind a value to one thread, a different restriction rather than a narrower one: binding to a thread does not by itself stop several tasks on that thread from reaching the value (Inferred), as a `LocalSet` runs several `!Send` futures together on one thread (A4) and a Trio nursery may be passed to another task (C4).
- *Their stated why.* `sqlite3`: older SQLite versions (the 3.4 documentation), and now the Python wrapper object's own state and compatibility (the maintainer) (B5). sqlx: "for various reasons", and a `Mutex` "will make it a huge bottleneck" (A7). `EnteredSpan` and `ContextGuard`: each restores a per-thread value when dropped (A2, A5). A1's search found no reason for `LocalRecorderGuard`'s `!Send`; C4 records no search for why Trio is not thread-safe.
- *Fit.*
  - *Never fails, never blocks.* `sqlite3`'s refusal raises, which the promise excludes for opening, closing and writing. A refusal in the type system (`!Send`, `!Sync`, `&mut self`) fails nothing at run time, and exists only in Rust. In Python the refusal could be documentation alone, or a run-time check that, to keep the promise, could not raise, such as a discard and a count like a write through a closed handle; no comparable surveyed does the latter (Inferred from absence among those surveyed).
  - *A tenant binding.* The guards' reason, a per-thread value restored on drop, would carry over only if a handle's block restored an ambient value per thread; the specification passes the handle explicitly and describes no such value (a reading of the rules). `sqlite3`'s stated reasons concern older SQLite versions, its Python wrapper object's own state, and compatibility (B5), and sqlx states none for one connection beyond "for various reasons" and a `Mutex`'s bottleneck (A7); under the reading above, a handle's own state is a tenant that does not change and a status that changes once, which is the state a write and a close on two threads would both reach.
  - *One behaviour.* Rust can refuse at compile time; Python can refuse only in documentation or at run time (B5; C5, Inferred).
  - **Informs.**

**Async tasks.**

- *Comparables.* tokio's task-locals give each scope its own value and are not inherited by a spawned task (A4). asyncio gives each task its own copy of the context by default; the copy is shallow, so a mutable object bound in it is shared, and tasks given the same `Context` share it (B3, both Inferred from source, not run). Sentry's specification has its per-request scope forked at natural boundaries, a request, a job or a task, as a SHOULD (C7).
- *Their stated why.* tokio: a request identifier must not leak across a request and response handled on one runtime task, and the design "is fundamentally tied to scopes" (A4). PEP 567: thread-locals "bleed" between tasks on one thread (B3). Sentry: users "had to manually create hub clones to achieve isolation in async contexts" (C7).
- *A limit in Rust.* `!Send` keeps a guard on its thread; it does not stop the same-thread hazard of holding one across an `.await` that OpenTelemetry Rust's documentation describes (A5).
- *Fit.*
  - *Never fails, never blocks.* These keep a value per task without refusing to share anything; outside a scope, tokio's `try_with` returns an error and `with` panics (A4), which concerns reading a missing value, not sharing one.
  - *A tenant binding.* Each keeps a per-request value per task ambiently; a handle's tenant is an explicit value. Their reasons concern an ambient value leaking between tasks, which an explicit handle does not do by being passed (Inferred).
  - *One behaviour.* A4 is Rust's and B3 is Python's, and they differ: tokio does not inherit, asyncio copies at creation.
  - **Informs.**

**The tenant binding.**

- *Under this candidate* a handle, and so its tenant, is used by one thread or task at a time; whether it may pass from one to another is not settled by the candidate (sqlx's connection may, A7, Inferred; `sqlite3`'s may not, B5).
- *The nearest comparables* keep a per-request value per task: A4's request identifier, B3's request data, C7's isolation scope. All are ambient. Among them, Sentry's move from a per-thread hub to forked scopes is a reversal (C7); B4 records a change of default for a new thread's context, an ambient value of the same kind. Other changes the file records concern guards and sharing (A2, A5, B5, C1).
- *Fit.*
  - *Never fails, never blocks.* Of these, PEP 567 speaks to cost: a copy of the context is O(1) (B3). Otherwise as under async tasks, above.
  - *A tenant binding.* The comparables carry the value ambiently, and this client explicitly; the precedence of a write's own tenant is the same under either candidate.
  - *One behaviour.* The tenant is an argument in both clients; it does not differ.
  - **Informs.**

**A thread or task that outlives the block.**

- *Rust.* A handle lent by a closure scope cannot leave it (C3), and a borrow cannot reach `tokio::spawn` (A4).
- *Python.* A task created inside the block keeps its context copy (B3) and can keep a reference to the handle (B2); only documentation or a run-time check could stop a later write.
- *Fit.*
  - *Never fails, never blocks.* As under candidate 1, the discard and the count give a later write an outcome that neither fails nor blocks.
  - *A tenant binding.* Does not bear.
  - *One behaviour.* Rust can refuse at compile time, Python cannot.
  - **Informs.**

**What users are stated to expect.** As under candidate 1: no primary source states it for users in general. `rhettinger`'s stated mental model treats context variables like thread-locals (B4), which bears on ambient values, not on a handle.

### Candidate 3: shared in one client and not in the other

**The two splits.** Either client could be the one that refuses.

- *Rust refuses, Python allows.* Rust's types refuse to share a handle, with no run-time outcome; Python allows it.
- *Python refuses, Rust allows.* Rust's handle is `Send` and `Sync`; Python refuses in documentation alone, or at run time with a check that could not raise, such as a discard and a count.

Both splits are expressible from the findings; the second's run-time check has no comparable among those surveyed (candidate 2).

**Threads, async tasks and the end of a block.** Each client takes the findings of its own answer under candidates 1 and 2: Rust's bounds and closure scopes (A4, C3), Python's one-thread event loop and bound names (B6, B2).

**The tenant binding.** The binding is the same under either split: an explicit tenant, which a write's own overrides.

**Comparables.** A member of OpenTelemetry's Technical Committee recommended a safe interface by default with an optional non-safe one, documented as such, such as a single-threaded Rust API; a Rust request for such a metrics API is open (C1). Neither is adopted. The member's recommendation keeps a safe default in every language, with the non-safe API beside it; the Rust request asks for a `!Send` API in Rust and says nothing of other languages. The reason given for the option is language-specific: the member called it "a language-specific concern", from Rust's `Send` and `Sync`; a Rust maintainer said Rust's compiler would refuse to share such a type; and the issue's author would leave the option to each language's maintainers (C1).

**Fit.**

- *Never fails, never blocks.* As under candidates 1 and 2 for each client: a refusal in Rust's types fails nothing at run time; a refusal in Python at run time could not raise, such as a discard and a count.
- *A tenant binding.* Does not differ between the splits.
- *One behaviour.* The nearest stated reason for an API that differs by language is OpenTelemetry's, above: Rust's compiler checks the non-safe option (C1). It concerns an option beside a safe default, not a refusal in one client only. Whether a split, or one rule in the core expressed differently by each client, meets the standing guidance is the maintainer's to say, as research 19 found for a strict fake.
- **Informs.**

**What users are stated to expect.** As under candidates 1 and 2.

## One behaviour for both clients

- **What can be the same.** Either rule, shared or one at a time, can be stated once in the core, and under either a write's outcome is the same in both clients: counted, never failing, never blocking.
- **What differs, whichever rule is chosen.**
  - *Enforcement.* Rust states it in types at compile time (A6, C3); Python in documentation, or at run time (B1, B5). C5 draws this contrast as Inferred.
  - *Tasks.* A task given to `tokio::spawn` may be sent to another thread, depending on the runtime, and needs `Send` and `'static`; one given to `spawn_local` stays on the current thread and needs `'static` only (A4). asyncio's tasks share one thread, and almost all asyncio objects are documented as not thread-safe (B6).
  - *Ambient context across threads.* Whether a new Python thread inherits the starting thread's context depends on the build and a flag (B4); Rust's thread-locals and task-locals are not inherited (A1, A4). This bears on an ambient value only; the specified handle is explicit.
  - *The end of a block.* Python leaves the name bound after a `with` block (B2). A Rust closure scope can refuse a borrowed handle's use after it at compile time (C3); a guard returned to the caller is a value the caller owns, and the findings record no compile-time refusal of its later use (Inferred).
  - *The binding itself.* The Python client wraps the Rust core through PyO3. How a class PyO3 exposes may be used from several Python threads, on the default and the free-threaded builds, was not surveyed (see "Leads not examined").
- **Stated reasons about one model across languages.** Sentry's draft RFC 0122 gives reasons for aligning its concepts across all its SDKs, even where an environment has only one execution context: a consistent experience, portable code, and the future (C7). In OpenTelemetry's issue 4867, the reason given for an optional non-safe API beside a safe default was specific to Rust (C1, candidate 3). Both are reasons stated for other systems; both inform.
- **Whether one answer can be the same in both.** "May be shared" can be the same rule in both, carried by `Send` and `Sync` in Rust and by the object's own safety in Python. "One at a time" can be stated the same in both, but only Rust can enforce it with no run-time outcome; in Python it would be documentation, or a check that must not fail the write. Whether either counts as one behaviour under the standing guidance is the maintainer's to say.

## What the findings bear on

This section reports. It decides nothing, and it recommends no answer to any open question.

- **Open question 27** and the interim `SharedHandle`. The findings under each candidate above bear on it; the question and its interim stay as they are.
- **`NeverFailsNeverBlocks`.** Under sharing, how a handle's own state is kept safe bears on "never blocks": of the mechanisms found, only an atomic add is read as not waiting, and not on every target (A1, Inferred), and locks can wait (B1, A9, both Inferred). OpenTelemetry met a shared span and a non-blocking `End` together, and narrowed "non-blocking" (C1). Under one at a time, a Python run-time refusal that raises would contradict the promise as written.
- **`DiscardWriteThroughClosedHandle` and the order of the write rules.** Under sharing, a write on one thread can race a close on another, which the rules do not order (a reading of the rules). OpenTelemetry's API says implementations SHOULD ignore later calls on an ended span, with an exception for streaming implementations, and an ended span stays usable as a parent through a `Context` (C1); no stated reason was found.
- **How a write finds its tenant.** OTEP 4931, an accepted proposal, and Sentry give the per-call value the same precedence as `tenant ?? handle.tenant`; `LoggerAdapter` defaults to the opposite (C2, C7, B1).
- **The guidance that a Rust handle is "a guard or a closure scope".** C3 and RFC 3151 bear on which of the two can refuse a use after the block, and A2 and A5 on why a guard that restores a per-thread value is `!Send`. This is guidance in the specification, not an open question; the findings decide nothing about it.
- **`InheritedConfluenceCarriesState`.** A forked child receives the parent's open handles. How threads and tasks fare across a fork was not surveyed here; ticket 08 owns fork.
- **What users expect.** No primary source states it for Rust users or Python users in general. The individual statements found about a new Python thread's context concern context variables rather than a handle, and point both ways: one core developer's reading of a forum thread's consensus, that inheritance is "what most contextvar users want", and one participant's informal poll in which six of nine colleagues had taken not inheriting to be the intended purpose of context variables (B4). Anything said about their expectations beyond the individual statements cited is Unverified.
