# Research: how other languages reach a Rust core

- **Ticket:** `issues/28-research-how-other-languages-reach-a-rust-core.md`. It bears on decision 0003 (three crates, one direction), decision 0006 (one version) and decision 0004 (the lint policy) under `docs/decisions/`, and on the paragraph of `rough_ideas.md` that begins "Not yet discussed". No open question is about a third host language, and it invents none; it cites open question 15 (the form of a hand-over) and open question 31 (which Rust crate is the logging facade) only as context.
- **Sources read:** on 2026-12-04 (UTC), from 07:19 to 07:44 for the survey and from 08:06 to 08:07 for two author spot-check files (`temporalio/sdk-java` build files at `v1.41.1`), and on 2026-12-05 (UTC) at 01:42 and 02:19 for sources added by the first review's fixes over its two rounds, and at 02:43 and 03:02 for sources added or re-opened by the second review's fixes over its two rounds (2026-12-03 and 2026-12-04 in the maintainer's local time, UTC−8). The sections below give the UTC date.
- **Web research:** authorised by the maintainer on 2026-12-03 for this ticket, for the agent working it, for its research subagents, for its reviewers on Codex and on `agy`, and for the subagents that triage the review's findings. All of it was read-only: nothing was posted, filed or sent.
- **State of this file:** the findings, up to "Leads not examined", passed the first adversarial review in two rounds (`9775e0a`, `c5abb18`, fixes in `77754b2`). The sections after them — "Fit, route by route", "Follow-ups only a measurement could settle", and "What the findings bear on for repository decisions and the brief" — were written afterwards (`7c08527`); the second review, also in two rounds (`7c08527`, `c67563e`), covered the whole file. The fixes from its last round were not reviewed again. Nothing here recommends a route, names a next language, proposes an interface, reopens a decision, edits a specification or adds code.

## How the sources were checked

- **Survey.** Three research subagents, each on Claude Opus 5.5, each surveyed one group: binding crates and C ABIs (A), bindings generators and WebAssembly (B), and clients written again, thin clients, drift and changes of route (C). Each was given leads to test as claims rather than facts, and fetched every source read-only through one shared script (`curl` or `gh api`), saving each text and recording its URL, pin and UTC fetch time in a manifest (`07:19` to `07:44` UTC on 2026-12-04). The author added two manifest-recorded spot-check files for `temporalio/sdk-java` at `v1.41.1` (`08:06` to `08:07` UTC on 2026-12-04), and refetched every new or updated source that the first review's fixes (`01:42` and `02:19` UTC on 2026-12-05) and second review's fixes (`02:43` and `03:02` UTC on 2026-12-05) depend on into manifests of its own.
- **Pins.** Each release version was looked up on 2026-12-04 from its registry (crates.io, PyPI, npm, RubyGems, go.dev, the Rust stable channel) and verified against GitHub tags or releases. Unversioned repositories and documentation trees were pinned to the default-branch head SHA read that day. Issue and pull request threads are cited by comment id where one comment is meant; web pages and blog posts without a version are marked unversioned with their own dates.
- **Where a quotation was checked.** Source and documentation files were checked against the raw file at their pin; issue, pull request, review-comment and commit text against the GitHub API `body` field (with CRLF read as LF); HTML pages against their tag-stripped text.
- **Condensing.** The three survey reports (28 sections, 497 blockquotes, 249 distinct cited links) were condensed into sections A, B and C below, keeping every section id and moving every kept quotation character for character with its `Source:` line.
- **Refused host.** `blog.mozilla.org` returned HTTP 403 to the fetch script. Two further attempts on that host by the group C subagent were refused by the session's permission system before running; the host was not fetched again. Two quotations in B6 come from a Wayback Machine copy of a 2020-10-21 post (`web.archive.org`, snapshot `20260412162524`), kept and labelled as an archive copy with the maintainer's approval on 2026-12-04. Bugzilla's REST endpoint also refused automated queries and was not retried.
- **Machine check.** Every blockquote that follows a `Source:` line was checked by machine as a substring of the saved text of the exact URL that line cites, through the manifests (158 blockquotes from 102 distinct links; every one matched character for character). A negative control, with one word altered in one quotation and the link swapped on another, failed both as it should. Phrases quoted inside prose were checked by a second script against the saved sources and cited repository files, with every unmatched phrase checked by hand.
- **Speakers and absence.** Every stated why names its speaker and their role from a project record where one exists (`authors`, `CODEOWNERS`, `MAINTAINERS.md`, blog byline), or from GitHub's `author_association` field as it reads on 2026-12-04. Commenters' reasons are labelled as such and are not presented as the project's stated why. Where no stated rationale was found, the section says where was looked. Nothing is copied from earlier research files (16, 19 or 22).

## The question

The maintainer wrote the idea down on 2026-12-02. The ticket quotes the sentence in full, from a note that was never committed: "Also, building the core in rust will allow us to reuse it across other languages."

The ticket asks five things:

- **The routes** by which a client in another language can reuse a Rust core. It names four: "a binding crate per language, as decision 0003 foresees; a C ABI that each language calls through its own foreign-function interface; a tool that generates bindings for several languages from one description; and a thin client in each language that works without the core". It asks for any other route the sources show.
- **What comparable projects chose**, whether each changed route later, and the stated why.
- **What each route costs**, as the sources state it: one behaviour across languages; packaging per language and per target; threading and async; errors, panics and the ban on unsafe code; versioning.
- **What a route asks of the core**, or of the Rust client through which a binding reaches the core. The ticket says: "Report it. Do not propose an interface."
- **A thin client that skips the core**: the stated why of the projects that chose it, what they say it gave them, where behaviour drifted, and what they did about it.

This file reports. It recommends no route, names no next language, proposes no interface, edits no specification and adds no code.

## What the repository says today

Each statement below was checked against the worktree at `bf6deef`. These are facts about the repository as it stands; none of them is under test here.

### Three crates, one direction (decision 0003)

- **The reason given.** `docs/decisions/0003-crate-layering.md`, under "Context": "The client has two audiences today, Rust hosts and Python hosts, and both must behave identically. The behaviour therefore lives once, in Rust, and each audience reaches it through a thin layer of its own."
- **The direction.** Under "Decision": "the core knows nothing of its clients, and the binding reaches the core only through the Rust client, so Rust and Python hosts see the same API. PyO3 is a dependency of the binding crate alone."
- **A binding translates.** Under "Consequences": "Python-specific behaviour, if any is ever needed, lives in the binding and is a translation of the Rust API, never a second implementation."
- **What would reopen it.** "A third host language, which would add a sibling of `transectpy` rather than change the direction."
- **In `AGENTS.md`.** Invariant 1 repeats the direction, with "PyO3 appears only in `crates/transectpy`". The same file says: "Behaviour belongs in the core; the Rust client and the binding translate it."

### One version (decision 0006)

- **The reason given.** `docs/decisions/0006-single-version.md`, under "Context": "The core, the Rust client and the Python binding change together: a Rust client release without the matching core, or a wheel built from another core, would be a different client under the same name."
- **The consequence it accepts.** "A change to any crate is a release of all of them. A packaging-only fix to the wheel is still a new version for every crate."
- **What would reopen it.** "A crate with an independent consumer and release rhythm, such as a core used by another product."
- **How it is held.** `just version-check` fails when the workspace, any member crate, the wheel manifest or the installed wheel disagree. The root `Cargo.toml` gives the one version, 0.1.0, and `crates/transectpy/pyproject.toml` repeats it.

### Unsafe code and panics (decision 0004)

- **The reason given.** `docs/decisions/0004-lint-policy.md`, under "Context": "A library embedded in a host application should fail through explicit errors, not panics, and a Rust panic becomes an exception at the PyO3 boundary."
- **The policy.** Under "Decision", the lint tables declare "unsafe code forbidden", and the gate rejects `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!` and `unimplemented!`, unchecked indexing, integer division and the assertion macros outside test code. "A lint is silenced only by `#[expect(lint, reason = "...")]`".
- **The binding crate carries its own copy.** `crates/transectpy/Cargo.toml` sets `unsafe_code = "forbid"` under `[lints.rust]`, beside the comment "Forbid unsafe code even in the bindings; pyo3 emits its own trusted macro internals." The root `Cargo.toml` carries the same line and the same comment under `[workspace.lints.rust]`.
- **What the binding crate holds today.** `crates/transectpy/src/lib.rs` is one `#[pymodule]` function that adds one attribute, `__version__`. It has no `#[pyclass]`, no `#[pyfunction]` and no `#[expect]`. The baseline `just check` passed at `bf6deef` with that crate under `unsafe_code = "forbid"`, with `pyo3` resolved to `0.30.1` in `Cargo.lock`. Section A1 records that PyO3's macros emit `unsafe` into the user's crate and that PyO3's own compile-pass test under `#![forbid(unsafe_code)]` does not claim to cover every emitted `unsafe`. So the repository shows one PyO3 macro, `#[pymodule]`, compiling under the ban at PyO3 0.30.1, and shows nothing about any other macro or any other route.
- **The edition and the toolchain.** The workspace is edition 2024 (`Cargo.toml`), and `rust-toolchain.toml` pins Rust 1.99.1. Section A6 reads Rust's C ABI rules at Rust 1.100.1, the current stable release on the read date, rather than at the pinned 1.99.1.

### One behaviour for Rust and Python

- **Standing guidance.** `CONTEXT.md`, under "Standing guidance from the maintainer": "One behaviour for Rust and Python." The guidance names those two languages. It says nothing about a third.
- **The specification's scope.** `docs/specs/transect-client.allium`, under "Scope" (line 21): "One behaviour for the Rust client and the Python client." The specification names the two where they differ, as in the guidance on the surface `Writing`: "a `with` statement in Python, a guard or a closure scope in Rust".
- **No third language.** The specification's "Scope", "Includes" and "Excludes" blocks (lines 20 to 45) name no third language, and no `open question` in it is about one. `docs/project/open-decisions.md` has no entry about one. A search of both files for "language", "binding" and "FFI" found nothing about a host language but open question 31, on which Rust crate is the logging facade, and the guarantee `StandardFacade` it concerns (line 1419); "binding" matches only "tenant binding" (lines 32 and 211).

### The brief, and the log format it names

- **The brief.** `rough_ideas.md` says "Python is the first target; other languages follow", and its table of settled points has the row "Rust core, Python client first", with the note "Rust is the likely choice; other languages later". Under "Open questions", the paragraph that begins "Not yet discussed" lists "how other languages share the Rust core (bindings versus thin clients that write the log format)".
- **The specification names no log format.** The brief was written before the specification. The specification's "Excludes" block (lines 42 to 43) leaves out "The on-disk form of the local databases, which is private to the client", and the guarantee `PrivateOnDiskForm` (lines 1290 to 1292) says: "The on-disk form of the local databases is private to the client. What a hand-over transmits is a separate concern." The form of a hand-over is open question 15, of which only this is settled: "the client pushes it to the collector."
- **What that leaves a thin client to write against.** As the repository stands, there is no published format, on disk or on the wire, that a client written without the core could target. `CONTEXT.md`, under "Leanings, not decisions", records that the local databases' on-disk format is undecided.

### Platforms and packaging

- **Targets.** Decision 0007 supports Linux and macOS, not Windows, and intends to ship "glibc and musl Linux on x86_64 and aarch64, and macOS on x86_64 and arm64", six targets. "Wheels for them are stable-ABI (`abi3`) with a Python 3.11 floor."
- **The wheel.** `crates/transectpy/pyproject.toml` builds with maturin. The binding crate is a `cdylib` and is not published to crates.io (`publish = false`).

### What the earlier research found on one behaviour for two clients

Three research files have a passage on one behaviour for the Rust client and the Python client. None is about a third language. They are named here because the ticket points to them, and nothing below is copied from them.

- **Research 16**, under "Fit": constraint K1 reads "In-process, with one behaviour for Rust and Python." Under "Guard values and closure scopes (D1 to D4)" it records that the end of a Python `with` can raise to its caller where the end of a Rust guard cannot.
- **Research 19**, under "One behaviour for both clients": a rule can be decided once in the core and expressed twice. It records that "A Rust panic in the core reaches Python as `PanicException`, a `BaseException`".
- **Research 22**, under "One behaviour for both clients": a rule "can be stated once in the core", while enforcement differs: "Rust states it in types at compile time", "Python in documentation, or at run time". It records that PyO3's own rules for sharing a class between Python threads were not surveyed.

## Routes at a glance

Each route shown in the surveyed sources, with the same columns for every route, including the sibling binding crate that decision 0003 foresees. The order of rows is not a preference or ranking. The languages listed are those the surveyed sources cover; that set is not a shortlist for this client. Each row condenses its sections, and the sections govern.

| Route | How the host reaches the logic | Where boundary machinery lives | Languages shown in sources | Packaging unit per host language | Where `unsafe` and panics sit | Sections |
| --- | --- | --- | --- | --- | --- | --- |
| Binding crate per language | Language-specific Rust binding crate calls the host runtime's native extension API (CPython C API, Node-API, JNI, Ruby C API, R C API) | In a per-language Rust binding crate (or, where orphan rules bite, newtypes in that crate wrapping core types). Dependency path from binding to logic as recorded: directly on the core crates (Temporal A9, OpenDAL A8, Polars A7), or a core component crate also carries PyO3 code behind an optional feature (`libdd-ffe`, A10); Statsig (C9), `libsignal` (A11) and Unleash's Python module (C8) are Unverified | Python (PyO3), Node.js (napi-rs, neon), JVM (jni-rs), Ruby (magnus), R (savvy, earlier extendr), Elixir (Rustler, manifest only) | Native extension per target in each language's registry (wheels, npm platform packages, Maven/JAR, gems) | `unsafe` inside the binding crate and/or emitted by its proc-macros (PyO3, jni-rs); panic catch varies by tool (PyO3 catches into `PanicException`, jni-rs catches in `with_env`, napi-rs `catch_unwind` is opt-in) | A1, A2, A3, A7, A8, A9, A10, A11, C7 (`library` engine, default through v6), C8, C9 |
| C ABI called through each language's FFI | Rust exports `extern "C"` symbols (often with a cbindgen header); each host calls them via cgo, purego, Java FFM, ctypes/cffi, P/Invoke or Ruby FFI | In a Rust FFI crate writing `extern "C"` functions and `#[repr(C)]` or opaque types, plus per-language host wrappers | Go (cgo, purego), JVM (FFM/JEP 454), .NET, Ruby, Python (older Glean cffi), C/C++, PHP, Swift | Shared or static native library per target (bundled in gem, NuGet, Go module, release asset, or compiled from submodule) plus host wrapper | `unsafe` written by the crate author (`#[unsafe(no_mangle)]` in edition 2024; raw pointers); uncaught panic at `extern "C"` aborts under `panic=unwind` since Rust 1.81.0; adopters differ in whether and where they catch panics (A10, A11, C8) | A3, A4, A5, A6, A8, A9, A10, A11, B6 (earlier), C4, C5 (earlier), C6, C8, C9 |
| Bindings generator from one description | One interface description (UDL, proc-macros, bridge modules) drives generated Rust FFI scaffolding and generated host-language wrappers | In a separate FFI/bridge crate, or in the core crate itself (Glean, `matrix-sdk` behind a `uniffi` feature); UniFFI requires mirrored definitions for remote types | Kotlin, Swift, Python, Ruby, C, C++, Dart, JS/TS (over Wasm), .NET, plus third-party UniFFI backends | Generator emits source bindings, not packages; adopters build per-target native libraries and per-language packages (AAR, XCFramework, wheels, npm, pub.dev) | Generated Rust scaffolding compiles inside the adopter's crate and may use `unsafe` (UniFFI; where Diplomat's output places `unsafe` is Unverified); UniFFI catches panics with `catch_unwind` (unless `panic=abort`); Diplomat panic behaviour is Unverified; `forbid(unsafe_code)` compatibility is Unverified for both | B1, B2, B5, B6, B7, B8 (also A11's in-house proc-macro bridge) |
| Core compiled to WebAssembly | Rust core compiles to `.wasm` and runs inside the host's JS engine or an embedded Wasm runtime (Wasmtime, `jco`), via `wasm-bindgen`, WIT/`wit-bindgen`, or UniFFI/Diplomat JS backends | `#[wasm_bindgen]` attributes, a separate WIT file with generated `Guest` trait, or UniFFI/Diplomat bridge modules | JavaScript/TypeScript (browsers, Node.js, Deno, edge); Component Model hosts in Rust, JS, Python, Ruby (WASI preview) | One `.wasm` module/component plus generated JS glue or a host runtime per language (npm package, host Wasmtime binding) | `wasm-bindgen` panics abort by default (catching requires nightly `-Zbuild-std`); where `wasm-bindgen` places `unsafe`, and Component Model `unsafe` and panic rules, Unverified; `wasm32-unknown-unknown` has no `std::fs`/`std::net`, while Component Model uses host-granted WASI handles | B2, B3, B4, B7, B8, C7, C8 |
| Local sidecar or daemon process | Host client talks over IPC to a separate compiled process running the core | Separate executable binary plus thin host IPC client (seen only in Prisma's `binary` engine, its only engine until 3.x and still selectable through v6; `libdatadog`/`dd-trace-php` name sidecar crates/features, unread) | TypeScript (Prisma's `binary` engine, C7); PHP (`dd-trace-php` feature unread) | Prebuilt executable binary per target OS/libc/OpenSSL beside the host package | Process boundary separates `unsafe` and panics from the host process (Inferred from separate process); dedicated daemon/sidecar comparables were not examined | C7 (earlier), A10 (Unverified), Leads not examined |
| Thin client written again in each language | Each language implements the client natively against a published format, wire protocol or written specification, with no Rust core | No native boundary; full client logic lives in each language's own codebase | TypeScript/JS, Go, Java, Kotlin, Python, Ruby, PHP, .NET, C++, Swift, Dart, Rust, Erlang, Julia (across surveyed projects) | Host-language package; checked as free of native binaries only for `@grpc/grpc-js`, Glean.js, `kafkajs` and `franz-go` (C1, C4, C5) | No Rust FFI boundary, so no FFI `unsafe` or cross-boundary panic; errors follow each host language's native rules | A9 (Go, Java), C1, C2, C3, C4 (native), C5 (C#, Node.js), C6 (mixed), C7 (execution), C8 (Go, Node.js) |

## A. A binding crate per language, and a C ABI

Tools, language rules and adopters for per-language Rust binding crates and hand-written C ABIs. Every source was read on 2026-12-04 (UTC).

Pins looked up on 2026-12-04: crates.io `max_stable_version` — `pyo3` 0.30.1, `napi` 3.16.3, `neon` 1.1.2, `jni` 0.22.4, `cbindgen` 0.29.4, `polars` 0.55.2, `opendal` 0.59.5, `magnus` 0.9.4, `maturin` 1.16.0; PyPI — `polars` 2.2.0, `opendal` 0.47.12, `temporalio` 1.37.0; npm — `nodejs-polars` 0.26.2, `opendal` 0.49.13, `@temporalio/core-bridge` 1.27.0, `@signalapp/libsignal-client` 0.109.0; RubyGems — `libdatadog` 51.0.1.0.0; Go `go1.27.4` (`go.dev/dl/?mode=json`); Rust `1.100.1` (`static.rust-lang.org/dist/channel-rust-stable.toml`). GitHub tags verified via `git/ref/tags`: `pyo3` `v0.30.1`, `napi-rs` `napi-v3.16.3`, `jni-rs` `v0.22.4`, `cbindgen` `0.29.4`, Polars `py-2.2.0` and `rs-0.55.2`, `nodejs-polars-v0.26.2`, `r-polars` `v2.1.0`, OpenDAL `v0.59.5`, `temporalio/sdk-rust` `v1.3.0` (formerly `temporalio/sdk-core`), `sdk-python` `1.37.0`, `sdk-typescript` `v1.27.0`, `sdk-dotnet` `1.22.0`, `sdk-ruby` `v1.12.0`, `sdk-go` `v1.52.0`, `sdk-java` `v1.41.1`, `libdatadog` `v51.0.1`, `dd-trace-rb` `v2.49.0`, `dd-trace-py` `v4.17.2`, `dd-trace-php` `2.0.0`, `libsignal` `v0.109.0`, `purego` `v0.11.3`, `magnus` `0.9.4`. Unversioned repositories pinned to head SHAs read that day: `napi-rs/website` `91b7b52`, `golang/website` `fb9c874`, `rust-lang/rfcs` `3413cff`, OpenDAL `main` `d413b4b`. JEP 454 and Temporal's blog post are unversioned web pages.

Sections A1 to A6 cover tools and language rules (answering all seven route questions); A7 to A11 cover adopters (answering route, packaging, versioning and interface, citing A1 to A6 for tool-level rules).

### A1. PyO3 (v0.30.1)

Rust bindings to CPython: a binding crate per language, for Python. Read 2026-12-04.

**What it does.** PyO3 exposes Rust types and functions to CPython through `#[pyclass]`, `#[pymethods]`, `#[pyfunction]` and `#[pymodule]`. Its guide puts three restrictions on a `#[pyclass]` type:

Source: https://github.com/pyo3/pyo3/blob/v0.30.1/guide/src/class.md

> In particular, they must have no lifetime parameters, no generic parameters, and must be thread-safe.

**The stated why.** The PyO3 guide (official documentation) states the reasons. On lifetimes:

Source: https://github.com/pyo3/pyo3/blob/v0.30.1/guide/src/class.md

> Python is a reference-counted language and those references can be held for an arbitrarily long time which is untraceable by the Rust compiler.

On generics:

Source: https://github.com/pyo3/pyo3/blob/v0.30.1/guide/src/class.md

> This is incompatible with wrapping `Foo` in Python, where there needs to be a single compiled implementation of `Foo` which is integrated with the Python interpreter.

**Inferred.** None.

**No stated rationale found.** Not applicable.

**Constraints.**

1. *Route and languages.* Python only, via CPython's C API.
2. *Where the machinery lives.* `#[pyclass]` must sit in the crate that defines the type. Answering a request to annotate a foreign type on 2026-01-02, PyO3 maintainer `Icxolu` (GitHub `author_association` MEMBER) wrote:

Source: https://github.com/pyo3/pyo3/issues/5719#issuecomment-3706015363

> Due to the orphan rule we need to be in the same crate that defines the type.

Source: https://github.com/pyo3/pyo3/issues/5719#issuecomment-3706015363

> To work around this your best option is to define newtypes in your external pyo3 lib and forward the implementation to your rust lib:

3. *Where `unsafe` sits, and panics.* Python calls `unsafe extern "C"` trampolines inside PyO3 (`src/impl_/trampoline.rs`), which wrap calls in `std::panic::catch_unwind` and raise `PanicException`:

Source: https://github.com/pyo3/pyo3/blob/v0.30.1/src/panic.rs

> The exception raised when Rust code called from Python panics.
> 
> Like SystemExit, this exception is derived from BaseException so that
> it will typically propagate all the way through the stack and cause the
> Python interpreter to exit.

   PyO3's macros also emit `unsafe` into the user's crate. PyO3 keeps a compile-pass test (`tests/ui/forbid_unsafe.rs`) with `#![forbid(unsafe_code)]`, added after a 0.22.3 regression fixed in 0.22.4 (PR #4574, by MEMBER `Icxolu`):

Source: https://github.com/pyo3/pyo3/pull/4574

> The root cause seemed to be that the `unsafe` code generated for the `get_all` option inherited a `Span`.

Source: https://github.com/pyo3/pyo3/pull/4574

> It probably does not cover every emitted `unsafe`, but we can probably extend it in the future is other cases pop up.

4. *Packaging and distribution.* Platform wheels built by maturin or setuptools-rust. The `abi3` limited API reduces wheel counts at a cost, and free-threaded CPython cannot load `abi3` wheels: it loads `abi3t` wheels (Python 3.15 and later) or version-specific wheels such as `cp314t`:

Source: https://github.com/pyo3/pyo3/blob/v0.30.1/guide/src/building-and-distribution.md

> Package vendors can opt-in to the "abi3" limited Python API which allows their wheels to be used on multiple Python versions, reducing the number of wheels they need to compile, but restricts the functionality they can use.

Source: https://github.com/pyo3/pyo3/blob/v0.30.1/guide/src/building-and-distribution.md

> The free-threaded build of CPython cannot load `abi3` wheels but both builds can load `abi3t` wheels.

Source: https://github.com/pyo3/pyo3/blob/v0.30.1/guide/src/building-and-distribution.md

> You can build an `abi3` wheel for your minimum supported Python version, a `cp314t` version-specific wheel using a free-threaded Python 3.14 interpreter, and an `abi3t` wheel using a Python 3.15 interpreter.

5. *Threads and async.* By default, a `#[pyclass]` must be `Send` and `Sync` ("Python objects may be created and destroyed by different Python threads; therefore `#[pyclass]` objects must be `Send`", `guide/src/class.md`). The guide documents an opt-out with stated costs:

Source: https://github.com/pyo3/pyo3/blob/v0.30.1/guide/src/class/thread-safety.md

> In special cases where it is known that your Python application is never going to use threads (this is rare!), these thread-safety requirements can be opted-out with [`#[pyclass(unsendable)]`](../class.md#customizing-the-class), at the cost of making concurrent access to the Rust data be runtime errors.

Source: https://github.com/pyo3/pyo3/blob/v0.30.1/guide/pyclass-parameters.md

> By using `unsendable`, your class will panic when accessed by another thread.

   Free-threaded CPython has been supported since 0.23, and calling the C API requires an attached thread:

Source: https://github.com/pyo3/pyo3/blob/v0.30.1/guide/src/free-threading.md

> Calling into the CPython C API is only legal when an OS thread is explicitly attached to the interpreter runtime.

   On `async fn`:

Source: https://github.com/pyo3/pyo3/blob/v0.30.1/guide/src/async-await.md

> There is currently no simple way to detach from the interpreter when awaiting a future, *but solutions are currently in development*.

6. *Versioning.* PyO3 (0.30.1) and maturin (1.16.0) release independently; the adopter sets its own crate and wheel versions.
7. *What it asks of the exposed interface.* No lifetime parameters, no generic parameters, and `Send + Sync` by default, with an `unsendable` opt-out the guide calls rare and costly (above). For a foreign error type, the guide gives two strategies: a newtype or explicit conversion with `map_err`:

Source: https://github.com/pyo3/pyo3/blob/v0.30.1/guide/src/function/error-handling.md

> - Use Rust's Result combinators such as `map_err` to write code freely to convert `OtherError` into whatever is needed.
>   This requires boilerplate at every usage however gives unlimited flexibility.

**Costs and dissent.** The `#![forbid(unsafe_code)]` regression fixed in 0.22.4 (above). The `gil_used` default was also reversed after 0.27 (`guide/src/free-threading.md`).

**Unverified.** Whether every macro form compiles under `#![forbid(unsafe_code)]` today: PR #4574 itself notes its test may not cover every emitted `unsafe`.

### A2. napi-rs (napi 3.16.3; docs at napi-rs/website 91b7b52)

A Rust binding library for Node.js over Node-API: a binding crate per language, for Node.js. Read 2026-12-04. Documentation lives in an unversioned repository pinned to `91b7b52`.

**What it does.** `#[napi]` macros export Rust functions, structs and classes over Node-API, Node.js's ABI-stable C interface, paired with a CLI that publishes one native npm package per target.

**The stated why.** The project's release documentation explains its per-platform npm package model:

Source: https://github.com/napi-rs/website/blob/91b7b52cc89d25dc5efa08a9cdc6a9f9afbece3d/content/docs/deep-dive/release.en.mdx

> This model avoids the two common alternatives:
> 
> - Shipping Rust/C/C++ source and requiring every consumer to install a native
>   toolchain.
> - Downloading a binary from GitHub or a CDN in `postinstall`, which introduces
>   install-time network and private-network failures.

**Inferred.** None.

**No stated rationale found.** Not applicable.

**Constraints.**

1. *Route and languages.* Node.js through Node-API (its async-runtime page also names `wasm32-wasip1` builds).
2. *Where the machinery lives.* Not stated in the pages read (class, error handling, threadsafe function, async runtime, release); whether `#[napi]` can annotate foreign types is Unverified.
3. *Where `unsafe` sits, and panics.* Where `#[napi]` places `unsafe` is not stated in the pages read (a custom async backend is an `unsafe impl`). Panics are NOT caught by default:

Source: https://github.com/napi-rs/website/blob/91b7b52cc89d25dc5efa08a9cdc6a9f9afbece3d/content/docs/concepts/error-handling.en.mdx

> A Rust panic is not a supported substitute for `Result` at the FFI boundary. An uncaught panic in a synchronous generated callback can terminate the process.

Source: https://github.com/napi-rs/website/blob/91b7b52cc89d25dc5efa08a9cdc6a9f9afbece3d/content/docs/concepts/error-handling.en.mdx

> `#[napi(catch_unwind)]` wraps a function or method call in `std::panic::catch_unwind` and converts an unwinding payload into a `GenericFailure` error:

   The same page notes that `catch_unwind` covers only that generated boundary, not panics on detached threads, and does not prove external state remains consistent.
4. *Packaging and distribution.* A root npm package lists exact versions of per-target packages in `optionalDependencies` (`os`, `cpu`, `libc`), with a stated publishing risk:

Source: https://github.com/napi-rs/website/blob/91b7b52cc89d25dc5efa08a9cdc6a9f9afbece3d/content/docs/deep-dive/release.en.mdx

> A multi-platform publication is not atomic. npm versions are immutable, and
>   a failure can occur after some platform packages exist but before the root
>   package is published.

   Its recovery procedure publishes missing packages using the unchanged artefacts rather than bumping the version:

Source: https://github.com/napi-rs/website/blob/91b7b52cc89d25dc5efa08a9cdc6a9f9afbece3d/content/docs/deep-dive/release.en.mdx

> Do not immediately bump the version or rebuild. First inventory npm packages,
> the root package, and GitHub assets for the failed version. Published binaries
> must never be replaced with different bits under the same version.

5. *Threads and async.* Calling JavaScript from worker threads goes through `ThreadsafeFunction` (`content/docs/concepts/threadsafe-function.en.mdx`). Exported `async fn`s run on a Tokio runtime managed by napi-rs unless the `async-runtime` SPI replaces it:

Source: https://github.com/napi-rs/website/blob/91b7b52cc89d25dc5efa08a9cdc6a9f9afbece3d/content/docs/concepts/async-runtime.en.mdx

> Exported Rust `async fn`s normally run on the Tokio runtime that NAPI-RS manages when the `async` / `tokio_rt` feature is enabled (see [async fn](/docs/concepts/async-fn)). The `async-runtime` Cargo feature exposes the layer underneath: a service-provider interface (SPI) that lets you back every generated `async fn`, `Env::spawn_future`, and `AsyncBlock` with **your own scheduler instead of Tokio**.

6. *Versioning.* `napi pre-publish` aligns every platform package's version to the root package (`content/docs/cli/pre-publish.en.mdx`).
7. *What it asks of the exposed interface.* Errors cross as `Result` (quoted under 3). Lifetime and generic restrictions are Unverified from the pages read.

**Costs and dissent.** Non-atomic multi-package npm publishes and opt-in panic catching (above).

**Unverified.** Whether `#[napi]` output compiles under `#![forbid(unsafe_code)]`. `neon`, the other Node.js binding crate, was not surveyed (seen in A9 and A11 manifests).

### A3. A JVM route: the `jni` crate (v0.22.4) and Java's Foreign Function & Memory API (JEP 454)

Two JVM routes: JNI via a Rust binding crate (`jni`), or a C ABI called from Java's FFM API. Read 2026-12-04.

**What it does.** `jni` exports `extern "system"` functions that the JVM resolves by mangled name or registers at load time:

Source: https://github.com/jni-rs/jni-rs/blob/v0.22.4/crates/jni/src/lib.rs

> //! #[unsafe(no_mangle)]
> //! pub extern "system" fn Java_HelloWorld_hello<'caller>(

With JEP 454 ("Closed / Delivered" in JDK 22, owner Maurizio Cimadamore; unversioned page), Java invokes a C ABI directly through downcall method handles, optionally generated by `jextract` from C headers.

**The stated why.** JEP 454's owner states why FFM was built to avoid JNI's toolchain overhead:

Source: https://openjdk.org/jeps/454

> JNI involves several tedious artifacts: a Java API (native methods), a C header file derived from the Java API, and a C implementation that calls the native library of interest. Java developers must work across multiple toolchains to keep platform-dependent artifacts in sync, which is especially burdensome when the native library evolves rapidly.

**Inferred.** None.

**No stated rationale found.** Not applicable.

**Constraints.**

1. *Route and languages.* JVM languages: `jni` is a binding crate; FFM calls a C ABI (A5, A6).
2. *Where the machinery lives.* `jni` code sits in a crate exporting `extern "system"` functions; FFM needs only C-ABI exports on the Rust side.
3. *Where `unsafe` sits, and panics.* The `jni` example writes `#[unsafe(no_mangle)]` in the user's crate (above), or `native_method!` generates the wrapper. `with_env` catches panics with `catch_unwind`, whereas disabling it aborts:

Source: https://github.com/jni-rs/jni-rs/blob/v0.22.4/crates/jni/docs/macros/native_method.md

> - `false` - Use `EnvUnowned::with_env_no_catch` (panics will abort when crossing FFI boundary)

   In Java, FFM's unsafe methods are restricted ("Accordingly, the unsafe methods in the FFM API are restricted", JEP 454).
4. *Packaging.* JEP 454 notes keeping JNI artifacts in sync across toolchains; Java packaging for adopters was not read beyond libsignal's Maven release action (A11).
5. *Threads and async.* Threads calling JNI must attach to the JVM (`JavaVM::attach_current_thread` or `attach_current_thread_for_scope`, `crates/jni/src/lib.rs`). Under FFM, memory segments in a confined arena are single-threaded (JEP 454).
6. *Versioning.* `jni` 0.22.4 releases on its own.
7. *What it asks of the interface.* `jni`: JNI-signature functions (checked by `native_method!` against the Java descriptor). FFM: a C ABI (A5, A6).

**Costs and dissent.** JEP 454 states JNI's maintenance burden (above) and explicitly does not replace JNI in place.

**Unverified.** How a Rust panic inside an FFM downcall surfaces to Java: JEP 454 does not state it, leaving Rust's C ABI rules (A6).

### A4. A Go route: cgo (go1.27.4) and purego (v0.11.3)

Go reaches a C ABI through cgo (requiring a C compiler) or `purego` (dynamic loading without cgo). Read 2026-12-04.

**What it does.** cgo compiles C glue with a C compiler and links it into the Go binary. `purego` loads a shared library at run time without cgo ("A library for calling C functions from Go without Cgo", `purego` README).

**The stated why.** Go's cgo docs state a cross-compilation constraint rather than a rationale for choosing cgo:

Source: https://github.com/golang/go/blob/go1.27.4/src/cmd/cgo/doc.go

> It is disabled by default when cross-compiling

`purego`'s authors state their motivation in its README:

Source: https://github.com/ebitengine/purego/blob/v0.11.3/README.md

> - **Simple Cross-Compilation**: No C means you can build for other platforms easily without a C compiler.

Source: https://github.com/ebitengine/purego/blob/v0.11.3/README.md

> - **Smaller Binaries**: Using Cgo generates a C wrapper function for each C function called. Purego doesn't!

**Inferred.** None.

**No stated rationale found.** The sources read (`cmd/cgo/doc.go`, `runtime/cgocall.go`, Go 1.26 release notes) describe the mechanism and one overhead reduction; none calls cgo "costly" in those words. The Go blog and wiki were not read.

**Constraints.**

1. *Route and languages.* Go over a C ABI (adopter: OpenDAL, A8).
2. *Where the machinery lives.* Rust exports the C ABI (A5, A6); Go holds a separate Go package.
3. *Where `unsafe` sits, and panics.* Rust's rules are A6. What a Rust panic does under cgo is not stated in the Go docs read.
4. *Packaging.* cgo requires a C cross-compiler per target (`cmd/cgo/doc.go`). `purego` works without cgo on Tier 1 platforms, with listed exceptions requiring `CGO_ENABLED=1` (`purego` README).
5. *Threads and async.* The Go runtime notes what a cgo call does to scheduling:

Source: https://github.com/golang/go/blob/go1.27.4/src/runtime/cgocall.go

> // runtime.cgocall (below) calls entersyscall so as not to block
> // other goroutines or the garbage collector, and then calls

Source: https://github.com/golang/go/blob/go1.27.4/src/runtime/cgocall.go

> // After it regains control, runtime.cgocall calls exitsyscall, which blocks
> // until this m can run Go code without violating the $GOMAXPROCS limit,

   Go 1.26 release notes record:

Source: https://github.com/golang/website/blob/fb9c874ba2fd2728107c0335e337ec3afabc03ce/_content/doc/go1.26.md

> The baseline runtime overhead of cgo calls has been reduced by ~30%.

6. *Versioning.* Not applicable to a tool.
7. *What it asks of the interface.* A C ABI (A5, A6). `purego` adds an ABI restriction on some architectures:

Source: https://github.com/ebitengine/purego/blob/v0.11.3/README.md

> 3. These architectures do not support passing structs by value as arguments or return values

**Costs and dissent.** `purego` labels itself beta ("This is beta software so expect bugs and potentially API breaking changes", README). OpenDAL's shift off libffi is in A8.

**Unverified.** Goroutine-scheduling constraints beyond `cgocall.go`'s comments.

### A5. cbindgen (0.29.4)

Generates C/C++11 headers by parsing a Rust crate that already exports a C ABI. Read 2026-12-04.

**What it does.** `cbindgen` parses crate source looking for exported `extern` functions and types, writing a C/C++ header (`README.md`, `docs.md`).

**The stated why.** By its authors, in the README:

Source: https://github.com/mozilla/cbindgen/blob/0.29.4/README.md

> While you could do this by hand, it's not a particularly good use of your time.
> It's also much more likely to be error-prone than machine-generated headers that
> are based on your actual Rust code.

**Inferred.** None.

**No stated rationale found.** Not applicable.

**Constraints.**

1. *Route and languages.* C/C++ headers consumed by any language FFI.
2. *Where the machinery lives.* Hand-written `extern` functions and `#[repr(C)]` types live in the exporting crate; `cbindgen` parses source with optional `cbindgen:` doc comments.
3. *Where `unsafe` sits, and panics.* In the exporting crate (A6). `cbindgen` 0.29.4 parses edition 2024 `#[unsafe(no_mangle)]` (`CHANGES`: "Parse unsafe attributes in https://github.com/mozilla/cbindgen/pull/1020"). Panics are not `cbindgen`'s concern.
4. *Packaging.* Run as a CLI binary (builders must install it) or from `build.rs` (rebuilt on Rust compiler updates, `README.md`).
5. *Threads and async.* Not stated.
6. *Versioning.* Not applicable to a tool.
7. *What it asks of the interface.* Guaranteed-layout types get full definitions; others get opaque forward declarations (`docs.md`). Two hard limits:

Source: https://github.com/mozilla/cbindgen/blob/0.29.4/docs.md

> cbindgen cannot support generic functions, as they do not actually have a single defined symbol.

Source: https://github.com/mozilla/cbindgen/blob/0.29.4/docs.md

> cbindgen also cannot support wide pointers like `&dyn Trait` or `&[T]`, as their layout and ABI is not guaranteed. In the case of slices you can at least decompose them into a pointer and length, and reconstruct them with `slice::from_raw_parts`.

**Costs and dissent.** `docs.md` states: "A major limitation of cbindgen is that it does not understand Rust's module system or namespacing."

**Unverified.** None.

### A6. Rust's own rules for a C ABI (Rust 1.100.1, edition 2024)

The compiler and ABI rules every Rust C ABI meets. Read 2026-12-04 (at stable 1.100.1; this repository pins 1.99.1).

**What it does.** Exporting a fixed-name C symbol uses `extern "C"` and an attribute such as `no_mangle`, `export_name` or `link_section`. In edition 2024 those attributes must be written `#[unsafe(...)]`:

Source: https://doc.rust-lang.org/1.100.1/reference/abi.html

> The no_mangle attribute must be marked with unsafe because an unmangled symbol may collide with another symbol with the same name (or with a well-known symbol), leading to undefined behavior.

Source: https://doc.rust-lang.org/1.100.1/edition-guide/rust-2024/unsafe-attributes.html

> Starting with the 2024 Edition, it is now required to mark these attributes as unsafe.

Importing foreign symbols likewise requires `unsafe extern` (`edition-guide/rust-2024/unsafe-extern.html`).

**The stated why.** RFC 3325, by the Rust project:

Source: https://github.com/rust-lang/rfcs/blob/3413cff9191dbc3d0f3853d2dca633a48aa26fc9/text/3325-unsafe-attributes.md

> Some of our attributes, such as `no_mangle`, can be used to
> [cause Undefined Behavior without any `unsafe` block]

**Inferred.** None.

**No stated rationale found.** Not applicable.

**Constraints.**

1. *Route and languages.* Every C ABI consumer (cgo, purego, Java FFM, ctypes, cffi, P/Invoke).
2. *Where the machinery lives.* In whichever crate defines the exported functions.
3. *Where `unsafe` sits, and panics.* The `unsafe_code` lint documentation names the attributes:

Source: https://doc.rust-lang.org/1.100.1/rustc/lints/listing/allowed-by-default.html

> The unsafe_code lint catches usage of unsafe code and other
> potentially unsound constructs like no_mangle, export_name,
> and link_section.

   That documentation shows only bare `#[no_mangle]` and does not mention `extern "C" fn` definitions or `#[unsafe(no_mangle)]`. RFC 3325, which A6 already cites, states the rule:

Source: https://github.com/rust-lang/rfcs/blob/3413cff9191dbc3d0f3853d2dca633a48aa26fc9/text/3325-unsafe-attributes.md

> The `deny(unsafe_code)` lint denies the use of unsafe attributes both inside and
> outside of `unsafe(...)` blocks.

   At the pinned toolchain, `rustc_attr_parsing/src/safety.rs` (`1.99.1`) emits the `unsafe_code` lint for every attribute the compiler treats as unsafe, written as `unsafe(...)` or not:

Source: https://github.com/rust-lang/rust/blob/1.99.1/compiler/rustc_attr_parsing/src/safety.rs

>         // Emit `unsafe_code` lint
>         if let AttributeSafety::Unsafe { note, .. } = expected_safety {

   **Three cases differ.** (1) A hand-written `#[unsafe(no_mangle)]` or `#[unsafe(export_name)]` is rejected under `forbid(unsafe_code)`: stated by RFC 3325 and seen in the 1.99.1 compiler source. (2) A safe `extern "C" fn` with no export attribute is not reported by `UnsafeCode::check_fn` at 1.99.1 (`https://github.com/rust-lang/rust/blob/1.99.1/compiler/rustc_lint/src/builtin.rs`), which matches only `unsafe` function headers: a reading of compiler source, not a stated rule. (3) Export attributes emitted by a proc-macro: see Unverified below.

   On panics, under `panic=unwind`, an uncaught panic reaching a non-unwinding ABI (`"C"`, `"stdcall"`) aborts the process (stabilised in Rust 1.81.0; `"C-unwind"` stabilised in 1.71.0, `RELEASES.md`):

Source: https://github.com/rust-lang/rfcs/blob/3413cff9191dbc3d0f3853d2dca633a48aa26fc9/text/2945-c-unwind-abi.md

> This RFC retains most of that undefined behavior, with one exception: with the
> `panic=unwind` runtime, `panic!` will cause an `abort` if it would otherwise
> "escape" from a function defined with `extern "C"`.

Source: https://doc.rust-lang.org/1.100.1/reference/items/functions.html

> With panic=unwind, when a panic is turned into an abort by a non-unwinding ABI boundary, either no destructors (Drop calls) will run, or all destructors up until the ABI boundary will run. It is unspecified which of those two behaviors will happen.

4–6. *Packaging, threads, versioning.* Not applicable to language rules.
7. *What it asks of the interface.* Unmangled symbols share one global namespace across all linked libraries (`edition-guide/rust-2024/unsafe-attributes.html`), and panics cannot safely cross `extern "C"`.

**Costs and dissent.** Native unwinding into Rust through `extern "C"` remains undefined behaviour (RFC 2945), and whether destructors run before the abort is unspecified (above).

**Unverified.** (3) Export attributes emitted by a proc-macro under `forbid(unsafe_code)`; why the repository's `#[pymodule]` compiles under the ban.

### A7. Polars (Python `py-2.2.0`; Rust `rs-0.55.2`; nodejs-polars `v0.26.2`; r-polars `v2.1.0`)

A DataFrame library with a Rust core and binding-crate clients for Python, Node.js and R. Adopter of PyO3 (A1) and napi-rs (A2). Read 2026-12-04.

**What it does.** All three clients use the binding-crate route, verified from manifests at their release tags: Python uses a pure-Python `polars` package depending on PyO3 native runtime wheels (`abi3-py311`, `abi3t-py315`) built in the main repository; Node.js uses `napi-rs` in `nodejs-polars` against published Rust crates; R uses `savvy` in `r-polars` against a pinned git revision:

Source: https://github.com/pola-rs/polars/blob/py-2.2.0/py-polars/runtime/polars-runtime-64/Cargo.toml

> pyo3 = { workspace = true, features = ["abi3-py311", "abi3t-py315", "chrono", "extension-module", "multiple-pymethods"] }

Source: https://github.com/pola-rs/nodejs-polars/blob/nodejs-polars-v0.26.2/Cargo.toml

> napi = { version = "3.12.4", default-features = false, features = [ "napi8", "serde-json" ] }

Source: https://github.com/pola-rs/r-polars/blob/v2.1.0/src/rust/Cargo.toml

> savvy = { version = "0.11.0", features = ["use-custom-error"] }

Change of route within binding crates: at `v0.22.4`, `r-polars` depended on `extendr-api` (`src/rust/Cargo.toml`).

**The stated why.** For moving R from `extendr` to `savvy` and rewriting `r-polars` to mirror `py-polars`, collaborator `eitsupi` (GitHub `author_association` COLLABORATOR) wrote on 2024-06-02:

Source: https://github.com/pola-rs/r-polars/issues/1126

> it would be far easier to maintain by eliminating the large amount of code written to return a Result type to R with extendr.

Source: https://github.com/pola-rs/r-polars/issues/1126#issuecomment-2169123306

> This is not possible with extendr, which cannot have multiple impl blocks (extendr/extendr#538).

Source: https://github.com/pola-rs/r-polars/issues/1152

> r-polars is a clone of [py-polars](https://github.com/pola-rs/polars/tree/main/py-polars),
> but the package structure is currently quite different.
> Therefore, it was difficult to keep up with frequent updates.

Source: https://github.com/pola-rs/r-polars/issues/1152

> About 1 and 2, I expect that switching from extendr to [savvy](https://github.com/yutannihilation/savvy)
> will improve the situation.

**Inferred.** That the shipped 1.0.0 is the rewrite planned in issue #1152: `NEWS.md` does not name the issue. The tag endpoints are verified: `v0.22.4` uses `extendr-api`, and `v1.0.0`, the next tag, uses `savvy` 0.8 (`src/rust/Cargo.toml`). Issue #1152 (a rewrite "based on savvy and rlang") was closed as completed on 2025-07-12, nine days before the 1.0.0 release.

**No stated rationale found.** For splitting Python into `polars` plus `polars-runtime-*` wheels, or keeping Node.js and R in separate repositories: `py-polars` README/`pyproject.toml` at `py-2.2.0` and `r-polars/NEWS.md` were read, and a GitHub PR search returned nothing.

**Constraints.** Route/languages: Python (PyO3), Node.js (napi-rs), R (savvy; earlier extendr). Packaging: Python ships a pure-Python wheel plus selectable native runtime wheels (`polars-runtime-32 == 2.2.0`, optional `rt64`); Node.js uses `napi-rs` packaging (A2); R packaging was not read. Versioning: separate versions and tags — at `py-2.2.0` the Rust workspace reads `0.55.1` (`Cargo.toml`), crates.io `polars` is `0.55.2` (`rs-0.55.2`), Python is `2.2.0`, Node.js `0.26.2`, R `2.1.0`. Interface: see A1, A2; `extendr`'s single-`impl`-block limit is noted above.

**Costs and dissent.** Changing R's binding crate brought user-visible breaks (`r-polars` `NEWS.md` for 1.0.0: "Therefore it contains many breaking changes compared to the previous R Polars").

**Unverified.** How Node.js and R track Polars releases beyond their manifest pins. Deployment model, guarantees and failure model beyond what is stated above (not read).

### A8. Apache OpenDAL (v0.59.5; `main` at `d413b4b` for Go)

A data-access library with one Rust core and many language bindings in one repository. Adopter of PyO3 (A1), napi-rs (A2), jni (A3), purego (A4) and cbindgen (A5). Read 2026-12-04.

**What it does.** At `v0.59.5`, Python (`pyo3-async-runtimes`), Node.js (`napi` 3.2.2) and Java (`jni` 0.22.4) are binding crates; C (`cbindgen` 0.29.0) exports a C ABI; Go sits on `opendal-c` without cgo. At `v0.59.5` Go used `purego` and `libffi`; on `main` (`d413b4b`), `libffi` is removed:

Source: https://github.com/apache/opendal/blob/v0.59.5/bindings/go/README.md

> It is built on top of `opendal-c` without CGO enabled, using [purego](https://github.com/ebitengine/purego) and libffi.

Source: https://github.com/apache/opendal/blob/d413b4b7e3cb08623a0da011ebe699c564c17d9f/bindings/go/README.md

> It is built on top of `opendal-c` without CGO enabled, using [purego](https://github.com/ebitengine/purego) directly (no `libffi` required).

**The stated why.** For a cgo-free Go binding, OpenDAL MEMBER `yuchanns` (2024-07-03):

Source: https://github.com/apache/opendal/issues/4848

> - No need to enable `CGO`. - It is beneficial to promote opendal to various well-known pure Go basic libraries.

For dropping `libffi` (PR #8513, MEMBER `Xuanwo`, merged 2026-11-12; body includes an AI-assistance disclosure):

Source: https://github.com/apache/opendal/pull/8513

> The Go binding uses libffi to call C APIs that return structs by value. Returning errors directly and writing results through pointers gives those APIs scalar/pointer signatures that Go can bind directly with purego, removing the libffi runtime dependency while retaining `CGO_ENABLED=0`.

**Inferred.** None.

**No stated rationale found.** Not applicable.

**Constraints.** Route/languages: Python (PyO3), Node.js (napi-rs), Java (jni), C (cbindgen), Go (purego over `opendal-c`), plus unreleased bindings. Dropping `libffi` broke the C ABI ("Yes. This breaks the C API and ABI.", PR #8513). Packaging: shipping native libraries for Go remains an open issue — ASF policy forbids binaries in source form (issue #4848 comment by `Xuanwo`), and open tracking issue #9508 (2026-12-02, by `Xuanwo`, drafted with AI assistance) plans to replace a per-service binary-in-Git repository with five platform-scoped companion Go modules served via a static `mod` proxy redirecting to GitHub Release assets. Versioning: independent versions per binding from the same repo (at `v0.59.5`: core 0.59.5, Python 0.47.12, Node.js 0.49.13, Java 0.50.8):

Source: https://github.com/apache/opendal/blob/v0.59.5/bindings/README.md

> We release each binding independently of the
> [`opendal` crate](https://crates.io/crates/opendal) (Rust core). This allows
> bindings to follow their own release cycles and compatibility requirements.

Interface: bindings depend on the Rust core by path; PR #8513 reshaped the C binding's signatures to avoid struct-by-value returns so that Go binds them with `purego` without `libffi` (quoted above); the PR does not attribute this to a `purego` limit.

**Costs and dissent.** Preinstalled `libffi` was listed as a cost in issue #4848 and later dropped at the price of a breaking C ABI change (PR #8513); Go native distribution is still being redesigned (issue #9508). `bindings/README.md` lists Go under "Unreleased Bindings" while `bindings/go/README.md` at the same tag carries a "status-released" badge.

**Unverified.** Whether OpenDAL's Java and Node.js bindings catch panics at their boundary. Deployment model, guarantees and failure model beyond what is stated above (not read).

### A9. Temporal's Rust core (`temporalio/sdk-rust` v1.3.0, formerly `sdk-core`)

One Rust core shared by Temporal's Python, TypeScript, .NET and Ruby SDKs; Go and Java remain separate implementations. Adopter of PyO3 (A1), cbindgen (A5), `neon` and `magnus`. Read 2026-12-04.

**What it does.** Each core-backed SDK pins `sdk-rust` as a git submodule and layers a bridge crate over it. Verified from bridge manifests at today's release tags: Python (`1.37.0`) uses PyO3 (`0.29`); TypeScript (`v1.27.0`) uses `neon` (`1.0.0`); Ruby (`v1.12.0`) uses `magnus` (`0.8`); only .NET (`1.22.0`) uses the C bridge (`sdk-core-c-bridge`, `cbindgen` `0.29`):

Source: https://github.com/temporalio/sdk-rust/blob/v1.3.0/ARCHITECTURE.md

> we use [PyO3](https://github.com/PyO3/pyo3) for Python. Languages using libraries like that layer
> another crate on top of `core` which brings in these language-specific helpers to expose `core` to
> that language in an ergonomic manner.

Source: https://github.com/temporalio/sdk-rust/blob/v1.3.0/ARCHITECTURE.md

> Other SDKs (ex: .NET) directly use C bindings available in this repo

Source: https://github.com/temporalio/sdk-ruby/blob/v1.12.0/temporalio/ext/Cargo.toml

> magnus = "0.8"

Source: https://github.com/temporalio/sdk-dotnet/blob/1.22.0/src/Temporalio/Bridge/Cargo.toml

> default-members = ["sdk-core/crates/sdk-core-c-bridge"]

Go's `go.mod` at `v1.52.0` (`https://github.com/temporalio/sdk-go/blob/v1.52.0/go.mod`) and Java's `settings.gradle` and `temporal-sdk/build.gradle` at `v1.41.1` (`https://github.com/temporalio/sdk-java/blob/v1.41.1/settings.gradle`, `https://github.com/temporalio/sdk-java/blob/v1.41.1/temporal-sdk/build.gradle`) list no dependency on the Rust core.

**The stated why.** For a shared in-process Rust core, Temporal's blog post of 2021-04-20 by Spencer Judge (byline: Engineering; unversioned):

Source: https://temporal.io/blog/why-rust-powers-core-sdk

> We want to support as many languages as possible, while avoiding duplicating the complex logic in each language. On top of that, we need to present an idiomatic-to-their-language interface to our users.

Source: https://temporal.io/blog/why-rust-powers-core-sdk

> desirable from a packaging and performance perspective to be able to live in the same process as the language-specific SDK.

Source: https://temporal.io/blog/why-rust-powers-core-sdk

> For an end user that means they can simply deploy one binary which will run their worker, rather than needing to deploy the core SDK separately.

Source: https://temporal.io/blog/why-rust-powers-core-sdk

> There are other ways we could've tackled the problem (for example by running another process that communicates with the language-specific SDK over some kind of IPC), but those options probably fail our ease-of-use goal.

For keeping Go and Java off the core, two February 2026 GitHub answers come from `yuandrew` and `cretz`. Both carry GitHub `author_association` CONTRIBUTOR, and both repos' `CODEOWNERS` name only `@temporalio/sdk`, so their project role is not established from a project record; these are reported as commenters' reasons, not the project's stated why:

Source: https://github.com/temporalio/sdk-go/issues/2182#issuecomment-3874180647

> The Go SDK was built before we built the Rust Core (Java is the oldest, Go is 2nd), so changing it to use Rust core would require maintaining 2 versions (this pure Go and a Rust-core Go SDK), due to backwards compatibility

Source: https://github.com/temporalio/sdk-go/issues/2182#issuecomment-3874180647

> From a technical side, Go has a very poor native compilation story and poor shared library distribution story.

Source: https://github.com/temporalio/sdk-java/issues/2777#issuecomment-3878161380

> That we already had a pure Java impl by the time Rust Core came about (which would necessitate us maintaining 2 Java versions forever), and that Java has a bad native compilation and shared library distribution story.

**Inferred.** `cretz` closed both issues opened by another user (`NONE`), which suggests triage access on GitHub but does not establish an official project role.

**No stated rationale found.** For choosing `neon` over `napi-rs` in TypeScript, or `magnus` in Ruby: not searched beyond the manifests.

**Constraints.** Deployment model, as stated:

Source: https://temporal.io/blog/why-rust-powers-core-sdk

> We expect instances of the SDK (workflow and activity workers) to often be long lived, and hence the SDK must be extremely reliable

Route/languages: Python (PyO3), TypeScript (neon), Ruby (magnus), .NET (C ABI); Go and Java are separate implementations. The 2021 blog had planned to port Go ("Lastly, we plan to port our existing Go SDK to it as well."); the 2026 comment notes "no current plans to build this." Threading/async: each SDK manages concurrency with language-appropriate primitives (`ARCHITECTURE.md`). Versioning: independent per SDK, each pinning `sdk-rust` by submodule commit (Python `1.37.0`, TypeScript `v1.27.0` and Ruby `v1.12.0` point at `0bf8306`, the `v1.3.0` tag; .NET `1.22.0` at `c675c32`; inside `sdk-rust`, `temporalio-sdk-core` is `0.12.0` while the client crate is `1.3.0`). Interface: Protobuf messages cross between core and language SDKs (`why-rust-powers-core-sdk`).

**Costs and dissent.** Go and Java remained separate (commenters' reasons above). The .NET bridge manifest notes a cross-workspace Cargo build cost:

Source: https://github.com/temporalio/sdk-dotnet/blob/1.22.0/src/Temporalio/Bridge/Cargo.toml

> # sdk-rust gitignores its own, being a published library, so building through their workspace
> # re-resolves every transitive dependency

Source: https://github.com/temporalio/sdk-dotnet/blob/1.22.0/src/Temporalio/Bridge/Cargo.toml

> # The tables below are mirrored verbatim from sdk-core/Cargo.toml: the member crates inherit them
> # with `workspace = true`, and inheritance resolves against *this* root. `mise run bridge:check-sync`
> # fails if they drift.

**Unverified.** The commenters' employment/roles beyond GitHub's CONTRIBUTOR label; per-language packaging of the Temporal SDKs.

### A10. Datadog's `libdatadog` (v51.0.1)

A Rust library of shared profiling, crash-tracking, telemetry and trace-export components for Datadog's tracers. Adopter of cbindgen (A5) and PyO3 (A1). Read 2026-12-04.

**What it does.** Component crates sit beside `-ffi` crates that export a C ABI with `cbindgen`. Consumers read at today's release tags reach it three different ways: Ruby (`dd-trace-rb` `v2.49.0`) depends on a `libdatadog` gem (`~> 48.0.0.1.1`) carrying the shared library (per RFC 0001's undated description); Python (`dd-trace-py` `v4.17.2`) builds a PyO3 extension against Rust crates by git tag (`rev = "v46.1.2"`, including `libdd-ffe` with its own `pyo3` feature, plus `libdd-profiling-ffi`); PHP (`dd-trace-php` `2.0.0`) compiles `-ffi` crates from a git submodule directly into its extension:

Source: https://github.com/DataDog/dd-trace-py/blob/v4.17.2/src/native/Cargo.toml

> libdd-ffe = { git = "https://github.com/DataDog/libdatadog", rev = "v46.1.2", optional = true, features = ["pyo3"] }

Source: https://github.com/DataDog/libdatadog/blob/v46.1.2/libdd-ffe/Cargo.toml

> pyo3 = { workspace = true, features = ["macros"], optional = true }

Source: https://github.com/DataDog/dd-trace-php/blob/2.0.0/Cargo.toml

> runtime = [
>   "dep:arc-swap", "dep:tracing-core", "dep:libdd-common-ffi",
>   "dep:libdd-library-config-ffi",

**The stated why.** RFC 0001 (in `docs/RFCs`, no author line) states why features are bundled into one library rather than shipped separately:

Source: https://github.com/DataDog/libdatadog/blob/v51.0.1/docs/RFCs/0001-delivering-different-features.md

> However by doing so, we expose ourselves to duplicated Rust runtimes (with possibly different versions and behaviours).

Source: https://github.com/DataDog/libdatadog/blob/v51.0.1/docs/RFCs/0001-delivering-different-features.md

> We can deliver a single static library (with all features) for languages that can link against a static library (solution 1).
> For the languages that require shared libraries, we will use the feature solution (solution 2).

**Inferred.** None.

**No stated rationale found.** For writing shared components in Rust behind a C ABI rather than natively per tracer: README, both build RFCs and `CONTRIBUTING.md` were read; Datadog's blog was not searched.

**Constraints.** Route/languages: Ruby (C ABI gem), Python (PyO3 + one `-ffi` crate), PHP (submodule compiling `-ffi` crates). Packaging: Ruby scripts repackage the GitHub Release dynamic library into the `libdatadog` gem (RFC 0001). Versioning: `libdatadog` releases independently (workspace `51.0.0` at tag `v51.0.1`, `libdd-profiling-ffi` `1.0.0`), consumers pin different lines (Ruby 48, Python 46, PHP submodule), and release branches keep breaking changes off consumer lines (`CONTRIBUTING.md`). Interface and panics: `libdatadog`'s contributor guide requires new exported FFI entry points to wrap panics or carry a justified `allow(ffi-panic-boundary)` comment (recognising edition 2024 `#[unsafe(...)]` forms); the rules warn and do not fail CI, while `libdd-common-ffi` denies `clippy::panic` outside tests:

Source: https://github.com/DataDog/libdatadog/blob/v51.0.1/CONTRIBUTING.md

> New exported FFI entry points (`pub` or `#[no_mangle]` / `#[export_name]`, including the `#[unsafe(...)]` forms, with `extern "C"`, bare `extern`, or `extern "system"`) must wrap panics (`wrap_with_ffi_result!`, `catch_panic!`,
> `std::panic::catch_unwind`, …) or carry `// allow(ffi-panic-boundary): <justification>` on a line
> directly above the function.

Source: https://github.com/DataDog/libdatadog/blob/v51.0.1/CONTRIBUTING.md

> Both FFI panic rules are
> warnings for now, so current hits are reported and do not fail the job.

Source: https://github.com/DataDog/libdatadog/blob/v51.0.1/libdd-common-ffi/src/utils.rs

> /// You probably don't want to use this directly. This is used by `wrap_with_*_ffi_result` macros to
> /// turn a panic error into an actual nice error. Because the original panic may have been caused by
> /// being unable to allocate, this helper handles failures to allocate as well, turning them into a
> /// fallback error.

**Costs and dissent.** RFC 0001 notes "Cross team dependencies to deliver artifacts (flaky tests)" for a bundled library. `CONTRIBUTING.md` notes the FFI panic rules currently warn rather than fail CI.

**Unverified.** How .NET, Java, Node.js and Go tracers consume `libdatadog`; the exact process boundary for the repository's `datadog-sidecar` crates and `dd-trace-php`'s `sidecar` feature ("Sidecar services are PHP-version-independent.", `dd-trace-php/Cargo.toml`). Deployment model, guarantees and failure model beyond what is stated above (not read).

### A11. `libsignal` (v0.109.0)

Signal's Rust protocol and cryptography core, exposed to Java/Kotlin, Swift and TypeScript from one set of annotated Rust functions. Adopter of `jni` (A3) and `neon`. Read 2026-12-04.

**What it does.** A custom proc-macro crate (`libsignal-bridge-macros`, `#[bridge_fn]` / `#[bridge_io]`) emits `#[cfg]`-guarded entry points from one Rust definition: JNI for Java/Kotlin (`jni` 0.22.4), a C ABI with generated header for Swift, and `neon` (`1.1.0`) for Node/Electron:

Source: https://github.com/signalapp/libsignal/blob/v0.109.0/rust/bridge/README.md

> [`libsignal-bridge-macros`](./shared/macros/) is a [proc-macro] crate that
> defines the `#[bridge_fn]` and `#[bridge_io]` macros. Attaching one of these
> macros to a function definition causes the macro to emit `#[cfg]`-guarded entry
> point for each supported language. These entry points, before calling the actual
> annotated Rust function, perform functionality like language-specific parsing

Source: https://github.com/signalapp/libsignal/blob/v0.109.0/rust/bridge/README.md

> For Swift, the result is a C-style `.h`
> file and a `.swift` file of helpers; for Java/Kotlin, it's a class with `native` methods and a `.kt`
> file of helpers; for Node/Electron it's a pair of `.ts` files.

**The stated why.** None found; see below.

**Inferred.** None.

**No stated rationale found.** Root `README.md`, `rust/bridge/README.md`, `RELEASE.md` and `CODING_GUIDELINES.md` at `v0.109.0` were read; none states why Signal replaced its earlier Java libraries (`libsignal-protocol-java` and `libsignal-metadata-java`, named in `README.md`) with a Rust core and custom bridge macros. Signal's blog was not searched.

**Constraints.** Route/languages: Java/Kotlin (JNI), Swift (C ABI), TypeScript (neon), generated from one Rust macro annotation. Where machinery lives: in bridge crates under `rust/bridge/`; bridged types implement `ArgTypeInfo` traits and are listed in `ffi_arg_type`, `jni_arg_type` and `node_arg_type` macros (`rust/bridge/README.md`). Where `unsafe` sits and panics: the bridge macros emit `#[unsafe(export_name = ...)]` and `pub unsafe extern "C" fn` (`rust/bridge/shared/macros/src/ffi.rs`, `jni.rs`), and panics are caught and turned into recoverable errors:

Source: https://github.com/signalapp/libsignal/blob/v0.109.0/CODING_GUIDELINES.md

> - **Panics are caught** and reported to apps as recoverable errors, so everything we make has to be unwind-safe in at least a basic sense.

Packaging: one git tag triggers per-platform release actions (Maven, npm, iOS checksum, `RELEASE.md`). Versioning: one workspace version (`0.109.0`) shared across every bridge crate and npm (`@signalapp/libsignal-client` `0.109.0`), with a `0.x` policy signalling no stability guarantee between releases (`RELEASE.md`, `README.md`). Interface: per-language conversion traits and macros; `async` bridged functions take an async runtime as an extra argument (`rust/bridge/README.md`).

**Costs and dissent.** Catching panics requires unwind-safety throughout (quoted above), and `CODING_GUIDELINES.md` avoids duplicate crate versions for code size.

**Unverified.** Panic handling in `node.rs`; whether Swift uses `cbindgen` (no `cbindgen` path found in the file tree at the tag). Deployment model, guarantees and failure model beyond what is stated above (not read).

## B. A tool that generates bindings from one description, and WebAssembly

Tools and adopters for multi-language bindings generators and WebAssembly targets. Every source was read on 2026-12-04 (UTC).

Pins looked up on 2026-12-04: `uniffi` `v0.33.0`, `diplomat` `v0.17.0`, `icu` `icu@2.4.0`, `wasm-bindgen` `0.2.130` (now `wasm-bindgen/wasm-bindgen`), `wit-bindgen` `v0.64.0`, `application-services` `v163.0`, `glean` `v71.2.0` (earlier route read at `v44.2.0`), `matrix-rust-sdk` `matrix-sdk-0.20.0` (every tag verified via `git/ref/tags`). Unversioned repositories pinned to head SHAs read that day: `WebAssembly/component-model` `68b630b`, `WebAssembly/WASI` `463701e`, `matrix-rust-components-kotlin` `7efd66f` (latest release `sdk-v26.12.02`), `matrix-rust-components-swift` `73da848` (latest release `26.11.23`), `badboy/fnordig.de` `b26718b`. One Data@Mozilla post in B6 is read from a Wayback Machine copy (snapshot `20260412162524`) because the live host returned HTTP 403.

Sections B1 to B4 cover tools (answering all seven questions); B5 to B8 cover adopters (answering route, packaging, versioning and interface, citing B1 or B2 for tool rules).

### B1. UniFFI (v0.33.0)

A multi-language bindings generator for Rust, by Mozilla. Read 2026-12-04.

**What it does.** An interface described in a UDL file or by proc-macros drives generated `extern "C"` Rust scaffolding (compiled into the crate) and generated foreign bindings. In-tree languages are Kotlin, Swift, Python (`ctypes` into a dynamic library) and Ruby; third-party generators exist for C, C#, C++, Dart, Go, Haskell, Java, Kotlin Multiplatform, Lua, Zig and JavaScript/Wasm (`README.md`, `internals/rust_calls.md`):

Source: https://github.com/mozilla/uniffi-rs/blob/v0.33.0/README.md

> UniFFI comes with support for **Kotlin**, **Swift**, **Python** and **Ruby** with 3rd party bindings available for **C#** and **Golang**.

Source: https://github.com/mozilla/uniffi-rs/blob/v0.33.0/docs/manual/src/Motivation.md

> UniFFI will generate a bunch of boilerplate Rust code that exposes this API as a C-compatible FFI layer, and include it as part of your crate.

**The stated why.** ADR-0000 (accepted; deciders `rfkelly`, `linacambridge`, `eoger`, `thomcc`; dated ~2020-07-01) states the problem with hand-written FFI and why WebAssembly was rejected at the time:

Source: https://github.com/mozilla/uniffi-rs/blob/v0.33.0/docs/adr/0000-whats-the-big-idea.md

> The FFI layer and foreign-language bindings code is currently written by hand, a tedious and potentially error-prone

Source: https://github.com/mozilla/uniffi-rs/blob/v0.33.0/docs/adr/0000-whats-the-big-idea.md

> * Bad, because we have not been able to identify a mature solution for running WebAssembly on Android or iOS,

Source: https://github.com/mozilla/uniffi-rs/blob/v0.33.0/docs/adr/0000-whats-the-big-idea.md

> * Bad, because `wasm-bindgen` currently only supports JavaScript as a target language.

**Inferred.** None.

**No stated rationale found.** Not applicable.

**Constraints.**

1. *Route and languages.* Generator from one description, as above at `v0.33.0`.
2. *Where the machinery lives.* Proc-macros sit on the defining items, or a UDL file generates scaffolding included in the crate. Types defined in a crate that does not use UniFFI ("remote types") require mirrored definitions because of the orphan rule; types from a UniFFI-using crate ("external types") work automatically under proc-macros:

Source: https://github.com/mozilla/uniffi-rs/blob/v0.33.0/docs/manual/src/types/remote_ext_types.md

> In general, using remote types in UniFFI requires writing a type definition that mirrors the real definition found in the remote crate.

3. *Where `unsafe` sits, and panics.* Generated Rust scaffolding compiles inside the adopter's crate and may use `unsafe` (`internals/design_principles.md`, PR #2447 comments by MEMBER `badboy` on edition 2024 and `#[unsafe(no_mangle)]`):

Source: https://github.com/mozilla/uniffi-rs/blob/v0.33.0/docs/manual/src/internals/design_principles.md

> generated Rust code may use `unsafe` and assume that the generated foreign-language code will uphold

Source: https://github.com/mozilla/uniffi-rs/pull/2447#issuecomment-2703306715

> For now only those in generated code, because the generated code is compiled as part of the user's project, which might be running under edition 2024 mode.

   Panics are caught with `std::panic::catch_unwind` unless the panic handler is `abort` (`internals/rust_calls.md`; note the page calls the unexpected-error code both `UnexpectedError` and `InternalError`):

Source: https://github.com/mozilla/uniffi-rs/blob/v0.33.0/docs/manual/src/internals/rust_calls.md

> UniFFI uses `std::panic::catch_unwind` to try to catch any panics in the Rust code.

Source: https://github.com/mozilla/uniffi-rs/blob/v0.33.0/docs/manual/src/internals/rust_calls.md

> UniFFI can't always catch panics, for example when the Rust panic handler is set to `abort`.

Source: https://github.com/mozilla/uniffi-rs/blob/v0.33.0/docs/manual/src/internals/rust_calls.md

> Panics are treated as unexpected errors as described above.

Source: https://github.com/mozilla/uniffi-rs/blob/v0.33.0/docs/manual/src/internals/rust_calls.md

> The foreign bindings are responsible throwing some sort of UniFFI internal exception.

4. *Packaging.* UniFFI emits bindings, not packages ("UniFFI doesn't provide an end-to-end packaging solution for your Rust code and its generated bindings.", `Motivation.md`).
5. *Threads and async.* Exposed objects must be `Send + Sync`, are wrapped in `Arc`, and cross as `u64` handles (ADR-0004, 2021-04-19, removed hidden generated mutexes for non-`Send + Sync` structs). Async futures are driven by the foreign side's executor, without built-in cancellation (`futures.md`):

Source: https://github.com/mozilla/uniffi-rs/blob/v0.33.0/docs/manual/src/internals/object_references.md

> UniFFI wraps all object instances in an `Arc` and leverages their reference-count based lifetimes,

Source: https://github.com/mozilla/uniffi-rs/blob/v0.33.0/docs/manual/src/futures.md

> In Rust `Future` terminology this means the foreign bindings supply the "executor" - think event-loop, or async runtime.

6. *Versioning.* Pre-1.0; each crate in an application must depend on "a UniFFI version that's compatible with all the others" (Cargo SemVer), so a breaking UniFFI release has to be upgraded in coordination ("All of this means that breaking changes to UniFFI are costly for our consumers.", `docs/uniffi-versioning.md`).
7. *What it asks of the interface.* `Send + Sync` objects behind `Arc`; no borrowed data returned (`internals/design_principles.md`); error types are an `enum` implementing `std::error::Error`, or an `interface` (a struct or `dyn Trait`) returned behind `Arc` (`types/errors.md`):

Source: https://github.com/mozilla/uniffi-rs/blob/v0.33.0/docs/manual/src/types/errors.md

> It's possible to use an `interface` (ie, a rust struct impl or a `dyn Trait`) as an error;

**Costs and dissent.** Authors state: "lowest-common-denominator" APIs (ADR-0000), frequent releases and API churn (`Motivation.md`), serialization of structured data to a byte buffer (`internals/design_principles.md`), and "long way from a 1.0 release" (`README.md`). Edition 2024 support landed in v0.29.1 (`CHANGELOG.md`).

**Unverified.** Whether a crate with `unsafe_code = "forbid"` compiles with UniFFI scaffolding: issue and code searches on `mozilla/uniffi-rs` and greps of fetched manual pages found no statement.

### B2. Diplomat (v0.17.0)

A proc-macro and CLI tool generating an `extern "C"` layer and multi-language bindings from tagged Rust bridge modules. Read 2026-12-04.

**What it does.** `#[diplomat::bridge]` modules drive a generated `extern "C"` layer and unidirectional host-into-Rust bindings for C, C++, Dart, JS/TS (over WebAssembly on the C Spec ABI), .NET, Kotlin (JNA) and Python (nanobind), with Java in progress (`book/src/intro.md`, `README.md`):

Source: https://github.com/rust-diplomat/diplomat/blob/v0.17.0/book/src/intro.md

> Diplomat is a proc macro paired with a tool. The proc macro is capable of generating an `extern "C"` binding layer around tagged Rust code

Source: https://github.com/rust-diplomat/diplomat/blob/v0.17.0/book/src/intro.md

> Diplomat is for _unidirectional_ bindings: it's for when foreign code wishes to call into a Rust library, but not vice versa.

**The stated why.** Design document added by Manish Goregaokar (`Manishearth`, listed in workspace `authors`, commit `3eda706`, 2021-06-18):

Source: https://github.com/rust-diplomat/diplomat/blob/v0.17.0/docs/design_doc.md

> Such tools prioritize a single pair of languages, so the state of the art for generating bindings for multiple languages is to use cbindgen and then manually write wrappers for all the other languages.

Source: https://github.com/rust-diplomat/diplomat/blob/v0.17.0/docs/design_doc.md

> Notably, it's possible for the bindings to go out of sync from the actual C API (or to be written with bugs), causing strange segfaults or link errors.

**Inferred.** None.

**No stated rationale found.** Not applicable.

**Constraints.**

1. *Route and languages.* Generator from one description, as above at `v0.17.0`.
2. *Where the machinery lives.* In `#[diplomat::bridge]` modules inside a bridge crate; Diplomat performs no cross-crate global analysis and treats unknown external types as opaque behind pointers (`book/src/intro.md`, `docs/design_doc.md`, `book/src/types/opaque.md`).
3. *Where `unsafe` sits, and panics.* The macro generates `extern "C"` functions inside the bridge crate (`book/src/abi.md`), and calling them directly from Rust may be unsound (`book/src/safety.md`). Panic behaviour at the boundary and `forbid(unsafe_code)` compatibility are not stated in the docs read.
4. *Packaging.* Not stated by the tool (see B7 for ICU4X).
5. *Threads and async.* Thread safety is left to each backend (`book/src/safety.md`: "Specific backends may choose their own route as to how they apply and enforce thread safety."); async is not covered in the pages read.
6. *Versioning.* Pre-1.0; macro (`0.17.0`) and `diplomat-runtime` (`0.16.1` in `README.md`) can differ.
7. *What it asks of the interface.* Only allowed field types cross directly; other types are opaque behind pointers, and `Box<T>` may only be returned, never accepted as a parameter (`book/src/types/opaque.md`).

**Costs and dissent.** Open aliasing hazard (book `safety.md`, issue 225): "Calling `change_foo_number()` while a reference from `get_foo()` is active could be UB, or cause thread safety issues in multithreaded code." Maintainers commit only minimal work to third-party backends (`book/src/intro.md`).

**Unverified.** Boundary panic behaviour and `forbid(unsafe_code)` / edition 2024 behaviour (GitHub issue searches on `rust-diplomat/diplomat` found no boundary-panic or `unsafe_code` statements).

### B3. `wasm-bindgen` (0.2.130)

A Rust library and CLI tool for WebAssembly-to-JavaScript bindings. Read 2026-12-04.

**What it does.** Compiling the Rust core to WebAssembly with `#[wasm_bindgen]` attributes and generating JavaScript glue for browsers, bundlers, Node.js and Deno (`guide/src/introduction.md`, `reference/deployment.md`).

**The stated why.** The guide describes the tool as "sort of half polyfill" for high-level Wasm-JS interaction (`guide/src/introduction.md`), without a deeper design rationale.

**Inferred.** None.

**No stated rationale found.** `README.md`, `introduction.md`, `rust-targets.md`, `deployment.md`, `catch-unwind.md`, `js-promises-and-rust-futures.md` and `examples/raytrace.md` at `0.2.130` were read; none states a further rationale.

**Constraints.**

1. *Route and languages.* WebAssembly, JavaScript hosts only, at `0.2.130`.
2. *Where the machinery lives.* `#[wasm_bindgen]` on exported items; wrapping foreign-crate types is not stated in the pages read.
3. *Where `unsafe` sits, and panics.* Where `unsafe` sits is not stated in the pages read. Panics abort by default and leak resources; catching them requires nightly Rust and `-Zbuild-std`:

Source: https://github.com/wasm-bindgen/wasm-bindgen/blob/0.2.130/guide/src/reference/catch-unwind.md

> By default, when a Rust function exported to JavaScript panics, Rust will abort
> and any allocated resources will be leaked.

Source: https://github.com/wasm-bindgen/wasm-bindgen/blob/0.2.130/guide/src/reference/catch-unwind.md

> - **Rust nightly compiler** - `-Zbuild-std` is only available on nightly

4. *Packaging.* One `.wasm` module plus generated JS per output target (`bundler`, `web`, `no-modules`, `nodejs`, `deno`, `experimental-nodejs-module`).
5. *Threads and async.* Threaded Wasm requires nightly Rust and a rebuilt standard library (`examples/raytrace.md`); futures run on the JS microtask queue on the current thread (`js-promises-and-rust-futures.md`). On `wasm32-unknown-unknown`, filesystem and network APIs do not work:

Source: https://github.com/wasm-bindgen/wasm-bindgen/blob/0.2.130/guide/src/reference/rust-targets.md

> `std::fs` and `std::net` will simply return errors.

   Clock behaviour is not stated in the pages read.
6. *Versioning.* Pre-1.0 (`0.2.x`); the CLI refuses a Wasm file whose bindgen schema version differs from its own:

Source: https://github.com/wasm-bindgen/wasm-bindgen/blob/0.2.130/crates/cli-support/src/wit/mod.rs

> Currently the bindgen format is unstable enough that these two schema versions
> must exactly match.

7. *What it asks of the interface.* Not stated as a single rule in the pages read.

**Costs and dissent.** Nightly toolchain required for unwinding and threads (above). UniFFI ADR-0000 (B1) rejected this route in 2020 as JavaScript-only and lacking mature mobile Wasm runtimes.

**Unverified.** Whether package-version equality, as opposed to schema equality, is required; where `unsafe` sits.

### B4. The WebAssembly Component Model, WIT and `wit-bindgen` (component-model `68b630b`, `wit-bindgen` v0.64.0, WASI `463701e`)

A standard in progress for language-neutral sandboxed WebAssembly components described in WIT, plus guest-side generators. Read 2026-12-04.

**What it does.** The Rust core compiles to a WebAssembly component whose interface is declared in WIT. `wit-bindgen` generates guest code (Rust, C, C++, C#, Go); host runtimes embed the component in host languages (`wasmtime` for Rust, `jco` for JS, `wasmtime-py` for Python, `wasmtime-rb` for Ruby; `wit-bindgen` `README.md`).

**The stated why.** The standard's high-level goals (`design/high-level/Goals.md`):

Source: https://github.com/WebAssembly/component-model/blob/68b630b3e55fd7875c4a3f65d30c657122f66272/design/high-level/Goals.md

>    * *Language neutrality*: avoid biasing the component model toward just one

Source: https://github.com/WebAssembly/component-model/blob/68b630b3e55fd7875c4a3f65d30c657122f66272/design/high-level/Goals.md

> 3. Support fine-grained sandboxing, where a single application can be composed

**Inferred.** None.

**No stated rationale found.** Not applicable.

**Constraints.**

1. *Route and languages.* WebAssembly component inside an embedded host runtime, as above.
2. *Where the machinery lives.* A separate WIT file; a Rust guest implements a generated `Guest` trait and names its type in `export!` (`wit-bindgen` `README.md`).
3. *Where `unsafe` sits, and panics.* Not stated in the pages read.
4. *Packaging.* A `.wasm` component plus a host runtime (or `jco` polyfill in JS) per host language.
5. *Threads and async.* Components default to single-threaded execution; cooperative threads are planned for later WASI Developer Preview releases, and WASI 0.3 (Preview 3) is the current preview (`UseCases.md`, `component-model/README.md`, `WASI/README.md`). Host resources (files, storage connections) enter only via host-granted unforgeable handles:

Source: https://github.com/WebAssembly/component-model/blob/68b630b3e55fd7875c4a3f65d30c657122f66272/design/high-level/UseCases.md

> In the absence of these features, a component can assume its exports are
> called in a single-threaded manner (just like core wasm).

Source: https://github.com/WebAssembly/component-model/blob/68b630b3e55fd7875c4a3f65d30c657122f66272/design/high-level/UseCases.md

> 2. A host returns non-value, non-copied resources (like files, storage
>    connections and requests/responses) to components via unforgeable handles

6. *Versioning and maturity.* Component Model ships as WASI "Developer Preview" releases (`component-model/README.md`), and `wit-bindgen` 0.x publishes "possibly-API-breaking changes" (`wit-bindgen/README.md`).
7. *What it asks of the interface.* All imports and exports must be described in WIT (`wit-bindgen/README.md`).

**Costs and dissent.** Preview/pre-1.0 maturity (above). No adopter surveyed in this ticket ships a host-language client on this route.

**Unverified.** Rust guest panic behaviour, `unsafe` placement in `wit-bindgen` output, and host-component call overhead.

### B5. Mozilla `application-services` (v163.0)

Mozilla's shared Rust components for Firefox Android (Kotlin), iOS (Swift) and desktop; the team that created UniFFI (B1). Read 2026-12-04.

**What it does.** Rust crates exposed to Kotlin and Swift through UniFFI (`README.md`, `building-a-rust-component.md`); Firefox desktop uses two components with async bridging in C++ (ADR-0010).

**The stated why.** `docs/design/components-strategy.md` states why Mozilla moved from per-application implementations to shared Rust components:

Source: https://github.com/mozilla/application-services/blob/v163.0/docs/design/components-strategy.md

> Before our Rust Components came to life, each application had its own implementation of the sync and FxA client protocols.

Source: https://github.com/mozilla/application-services/blob/v163.0/docs/design/components-strategy.md

> This lead to duplicate logic across platforms. This was problematic since any modification to the sync or FxA client business logic

The same document states the limit of that move:

Source: https://github.com/mozilla/application-services/blob/v163.0/docs/design/components-strategy.md

> However, it's unlikely that we would migrate everything to use the Rust components since some implementations
> may not be prioritized, this is especially true for desktop which already has stable implementations.

For moving from hand-written FFI to UniFFI, see UniFFI ADR-0000 (B1), written by this team.

**Inferred.** None.

**No stated rationale found.** Not applicable.

**Constraints.** Questions 2, 3 and 5: see B1, plus ADR-0010 (accepted 2026-10-14; deciders Jonathan Almeida, Ben Dean-Kawamura, Segun Famisa, Isabella Hugel, Carson Ramsden), which decides to move async bridging from host applications into Rust via UniFFI async because sync/blocking Rust calls caused "a steady source of issues on the iOS" and "JavaScript can't natively schedule work in a background thread" (implementation status Unverified). Packaging: all components compile into one native `.so` ("megazord") to ship one copy of the Rust stdlib (`docs/design/megazords.md`); Android ships per-component Kotlin AARs depending on one megazord AAR, while iOS ships multiple source-based Swift Packages with pre-compiled Rust XCFrameworks via `rust-components-swift` (ADR-0003, 2021-07-22). Versioning: one repository version (`163.0` in `version.txt`, aligned with Firefox's release train); ADR-0006 (2022-12-19, status still "proposed" in-file) dropped semver. Interface: see B1.

**Costs and dissent.** `megazords.md` notes "a handful of rough edges"; ADR-0010 notes blocking-vs-async ambiguity added work for application teams. Full migration is stated as unlikely, especially for desktop, which already has stable implementations. Changes of route: per-app reimplementations -> hand-written Rust FFI -> UniFFI; Carthage -> Swift packages (ADR-0003); host async bridges -> Rust UniFFI async (ADR-0010, accepted 2026-10-14; implementation status Unverified).

**Unverified.** Exact migration dates per component; whether ADR-0006's "proposed" status reflects an unupdated file header. Deployment model, guarantees and failure model beyond what is stated above (not read).

### B6. Glean (v71.2.0; earlier route read at v44.2.0)

Mozilla's in-process telemetry SDK: Rust core (`glean-core`), Rust API (`glean`), and Kotlin, Swift and Python SDKs. Adopter of UniFFI (B1). Read 2026-12-04.

**What it does.** Today (`v71.2.0`): UniFFI for Kotlin, Swift and Python, with `glean-core/src/glean.udl` and `uniffi::include_scaffolding!("glean")` inside the core crate itself (`glean-core` depends on `uniffi` `0.32.0`, `edition = "2021"`), `glean-bundle` building `cdylib`/`staticlib`, and Python wheels built by maturin in UniFFI mode (`bindings = "uniffi"` in `pyproject.toml`). Glean.js is a separate TypeScript core (C1).

Route before (`v44.2.0`): a hand-written `glean-ffi` crate (`ffi-support` + `cbindgen.toml`), loaded by Python via `cffi` (`glean-core/python/ffi_build.py`). In `v50.0.0` (2022-05-20), Glean switched all three foreign SDKs to UniFFI and moved the task dispatcher into Rust:

Source: https://github.com/mozilla/glean/blob/v71.2.0/CHANGELOG.md

>   * Switch to UniFFI-defined and -generated APIs for all 3 foreign-language SDKs

Source: https://github.com/mozilla/glean/blob/v71.2.0/CHANGELOG.md

>   * The task dispatcher has been moved to Rust for all foreign-language SDKs

**The stated why.** Jan-Erik Rediger (first name in `glean-core` `authors`; GitHub `badboy`, MEMBER), on his blog (2020-12-18 and 2021-12-17):

Source: https://github.com/badboy/fnordig.de/blob/b26718b98fb78ea71787e063d76581573b044408/_posts/2020-12-18-glean-in-2021.md

> Implementation of new metric types and fixing bugs or improving the recording APIs of existing ones results in a lot of busy work replicating the same code patterns in all the languages

Source: https://github.com/badboy/fnordig.de/blob/b26718b98fb78ea71787e063d76581573b044408/_posts/2021-12-17-glean-in-2021.md

> With UniFFI we can define the API of metric types once, implement it in Rust and get the code for the SDKs generated automatically.

Travis Long (byline on the project's blog, Data@Mozilla, 2020-10-21; read from an archive copy because the live page returns 403):

Source: https://web.archive.org/web/20260412162524/https://blog.mozilla.org/data/2020/10/21/this-week-in-glean-cross-platform-language-binding-generation-with-rust-and-uniffi/

> Right now if we make a change to a metric type in Glean, we have to touch every single language binding: Rust, Kotlin, Swift, Python, C#, etc.

Source: https://web.archive.org/web/20260412162524/https://blog.mozilla.org/data/2020/10/21/this-week-in-glean-cross-platform-language-binding-generation-with-rust-and-uniffi/

> we still have some state in the language binding layer that probably needs to be moved into the Rust code before Glean could move to using uniffi.

PR #2056 (by `badboy`, MEMBER, 2022-05-19):

Source: https://github.com/mozilla/glean/pull/2056

> Overall we now have a Glean that's a whole bunch less code, a whole bunch more logic in a single language.

**Inferred.** That moving the task dispatcher into Rust was a precondition of the UniFFI move: the 2020 posts name binding-layer state as a blocker and v50.0.0 landed both together (PR #1962 removed the Python dispatcher), though no source states the precondition directly. Reading two changelog entries (v20.2.0 wrong `glean-core` version in `glean-ffi`; v50.1.3 fields unset in v50.0.0–v51.0.0) as costs of hand-written FFI and of the migration is also Inferred.

**No stated rationale found.** Bugzilla tracking bugs (e.g. bug 1746180) could not be read (REST API refused); `docs/dev/` at `v71.2.0` has no ADR directory.

**Constraints.** Questions 2, 3, 5, 7: see B1, plus project facts: `glean-core` itself holds the UDL, includes scaffolding, and hand-writes one `extern "C"` function (`glean_enable_logging`, wrapped in `catch_unwind`). Recording calls enqueue onto a global dispatcher served by a separate thread (`glean-core/ARCHITECTURE.md`, which caveats some details as desired rather than implemented). Before initialisation, tasks go to a pre-init buffer of `GLOBAL_DISPATCHER_LIMIT` = 1,000,000 (`dispatcher/global.rs`), and overflow returns `QueueFull`. After initialisation they go to an unbounded queue (`dispatcher/mod.rs`, test `normal_queue_is_unbounded`). The pre-init limit rose from 100 to 1000 in `v44.1.1` and became 10^6 by default in `v60.5.0` (`CHANGELOG.md`). Misuse is recorded as error metrics rather than raised (`error-reporting.md`); a worker panic surfaces as `DispatchError::WorkerPanic` only when the thread is joined at `shutdown()` or `kill()` (`dispatcher/global.rs`), while `launch`, the recording entry point, returns no result. Packaging: Android Kotlin AAR + `glean-native` AAR; Python `py3-none` platform wheels built by maturin (one per platform, not per Python version; PyPI `71.2.0`; `v54.0.0` of 2023-09-12 notes "Switched the build system to maturin. This should not have any effect on consumers.", `CHANGELOG.md`); Swift XCFramework. Versioning: one version (`71.2.0`) stamped across `glean-core`, `glean` (RLB), `pyproject.toml`, `.buildconfig.yml` and Gradle by `bin/prepare-release.sh` (`glean-bundle` stays unpublished at a fixed version; "We generally support only the latest released version of Glean.", `cut-a-new-release.md`). Interface: foreign SDKs still wrap `glean_*` functions to present the public API (`ARCHITECTURE.md`).

**Costs and dissent.** PR #2056's author noted the migration took 7 months and produced a PR "near impossible to review by any single person really." C# bindings stopped receiving updates at v32.2.0 and generated C# metrics were dropped at v44.0.0 (`CHANGELOG.md`). At v67.4.0 Glean added an experimental `glean-sym` Rust API layered over its UniFFI C FFI (`CHANGELOG.md`).

**Unverified.** A 2022 talk PDF on `fnordig.de` (not fetched); whether the v50.1.3 defect was caused by the UniFFI move.

### B7. ICU4X (`icu@2.4.0`)

Unicode's internationalisation libraries in Rust, with Diplomat-generated C, C++, JS/TS and Dart bindings. Adopter of Diplomat (B2). Read 2026-12-04.

**What it does.** A separate bridge crate (`ffi/capi`, `icu_capi`, "not intended to be used from Rust") generates C, C++, JS/TS (over WebAssembly) and Dart bindings via Diplomat (`ffi/README.md`, `ffi/capi/README.md`, `ffi/npm/package.json`). Before PR #900 (merged 2021-08-02), the C API was hand-written (B2 `design_doc.md`).

**The stated why.** For Rust as an FFI source (`documents/design/why_rust.md`):

Source: https://github.com/unicode-org/icu4x/blob/icu@2.4.0/documents/design/why_rust.md

> Rust can be compiled to virtually any platform and built into a cdylib, making it a suitable source for FFI shared libraries.

For Diplomat itself, see B2 (`design_doc.md` by `Manishearth`, MEMBER on ICU4X PR #900).

**Inferred.** `documents/research/wrapper_layer.md` (undated) describes hand-written host wrappers; inferring it predates Diplomat is mine.

**No stated rationale found.** For ICU4X choosing Diplomat over other generators in ICU4X's own record: PR #900 (body/comments discuss code size and CI only), `documents/design/`, `documents/posts/`, and issue searches (issues 1, 2, 2021 "diplomat" and "FFI strategy") were checked with none found.

**Constraints.** Questions 2, 3, 5, 7: see B2, plus `ffi/capi/src/lib.rs` denies `clippy::indexing_slicing`, `clippy::unwrap_used`, `clippy::expect_used` and `clippy::panic` outside tests, lists lints allowed under `// Diplomat limitations`, and supports a `looping_panic_handler` feature for `no_std`. A constraint behind choosing Rust (rather than Diplomat specifically):

Source: https://github.com/unicode-org/icu4x/blob/icu@2.4.0/documents/design/why_rust.md

> Many of ICU4X's early clients, including Fuchsia and Mozilla, require memory-safe languages for all new code.

Packaging: `icu_capi` crate, committed C/C++ headers, npm (`icu`) and pub.dev (`icu4x`) packages. Two READMEs at the tag disagree on whether npm is published (`ffi/README.md` says not published; `ffi/capi/README.md` links npm and pub.dev, and both registries serve `2.4.0`). Versioning: workspace is `2.4.0`, while `ffi/npm/package.json` and `ffi/dart/pubspec.yaml` in the tagged tree read `2.3.2`; the `extern "C"` API is declared stable within a major version (`ffi/capi/README.md`).

**Costs and dissent.** Lints allowed for "Diplomat limitations" (`ffi/capi/src/lib.rs`); Diplomat's aliasing caveat notes ICU4X has little mutation (`book/src/safety.md`, B2).

**Unverified.** Whether the `2.3.2` npm/Dart manifest versions are rewritten at publish time. Deployment model, guarantees and failure model beyond what is stated above (not read).

### B8. `matrix-rust-sdk` (`matrix-sdk-0.20.0`)

A Matrix client SDK in Rust with UniFFI bindings for Kotlin, Swift and JS/Wasm. Adopter of UniFFI (B1). Read 2026-12-04.

**What it does.** `bindings/matrix-sdk-ffi` (`publish = false`, `cdylib`/`staticlib`/`lib`) exposes UniFFI bindings for Kotlin, Swift and (since PR #5242, merged 2025-06-19) JavaScript over WebAssembly using Rust as an intermediate language. Separate repositories exist for crypto over Wasm and Node.js (unread). Repository docs disagree with each other: `bindings/matrix-sdk-ffi/README.md` still names `wasm-bindgen` for browsers, and `ARCHITECTURE.md` calls `matrix-sdk-crypto-ffi` `wasm-bindgen` while its `Cargo.toml` and `bindings/README.md` say UniFFI.

**The stated why.** None found; see below.

**Inferred.** None.

**No stated rationale found.** `bindings/README.md`, `bindings/matrix-sdk-ffi/README.md`, `ARCHITECTURE.md`, FFI changelog, and GitHub issue/PR searches for `uniffi`, `wasm uniffi matrix-sdk-ffi`, and 2021–2022 `matrix-sdk-ffi` PRs were checked; none stated why UniFFI was chosen or why UniFFI derives sit in the SDK crates.

**Constraints.** Questions 2, 3, 5, 7: see B1, plus: UniFFI machinery is NOT confined to the FFI crate — `crates/matrix-sdk` itself carries a `uniffi` feature, calls `uniffi::setup_scaffolding!()`, and derives `uniffi::Record` on its own types, alongside `matrix-sdk-ffi`'s UDL scaffolding:

Source: https://github.com/matrix-org/matrix-rust-sdk/blob/matrix-sdk-0.20.0/crates/matrix-sdk/Cargo.toml

> uniffi = ["dep:uniffi", "matrix-sdk-base/uniffi", "dep:matrix-sdk-ffi-macros"]

Source: https://github.com/matrix-org/matrix-rust-sdk/blob/matrix-sdk-0.20.0/crates/matrix-sdk/src/room/power_levels.rs

> #[cfg_attr(feature = "uniffi", derive(uniffi::Record))]

On async, `matrix-sdk-ffi` uses a runtime shim (`src/runtime.rs`), awaits async Kotlin/Swift callbacks directly, and uses `wasm-unstable-single-threaded` on Wasm. Packaging: separate Kotlin (`matrix-rust-components-kotlin`) and Swift (`matrix-rust-components-swift`) distribution repositories vendor prebuilt binaries. Versioning: `matrix-sdk-ffi` shares `0.20.0` with the SDK, while Kotlin (`sdk-v26.12.02`) and Swift (`26.11.23`) release independently on date-like tags from a branch or SHA.

**Costs and dissent.** UniFFI's checksums failed consistently on 32-bit ARM Android devices, forcing the project to disable them and pin a patched UniFFI (PR #6764, PR #6112, by CONTRIBUTOR `jmartinesp`):

Source: https://github.com/matrix-org/matrix-rust-sdk/pull/6764

> These checksums consistently fail on Android in ARM 32bit devices and 64bit devices with 32bit OS

**Unverified.** Why UniFFI derives live in the SDK crates; PR #5211 (cited by title only). Deployment model, guarantees and failure model beyond what is stated above (not read).

## C. Clients written again, thin clients, drift and changes of route

Projects with clients written natively per language, projects mixing a compiled core with native clients, and projects that changed route in either direction. Every source was read on 2026-12-04 (UTC).

Pins looked up on 2026-12-04: `mozilla/glean.js` `5.1.0` (npm `latest` reads `5.0.10`); `mozilla/glean` `v71.2.0`; `open-telemetry/opentelemetry-specification` `v1.63.0`; `open-telemetry/community` PR #3744 head `4328c95` (unmerged, fork `codeboten/community`); `prometheus/docs` `9124693`, `prometheus/compliance` `6ae8d35`, `prometheus/client_js` `3474a96`; `librdkafka` `v2.16.0`, `confluent-kafka-python` `v2.16.2`, `-go` `v2.16.1`, `-dotnet` `v2.16.0`, `-javascript` `v1.11.1`, `franz-go` `8112c51`, `IBM/sarama` `v1.62.0`, `kafkajs` `v2.2.4` (last push 2024-08-02); `grpc/grpc` `v1.86.0`, `@grpc/grpc-js@1.14.7`, `grpc@1.24.x` head `39680a5`, `grpc-dotnet` `v2.85.0`, `grpc.io` `88ec59e`, npm `grpc` `1.24.11`; `apache/arrow` `apache-arrow-26.0.1`, `arrow-site` `3676bf1`; `prisma/orm` (formerly `prisma/prisma`) `7.10.1`, `prisma-engines` `d1b3f37` (npm `prisma` `latest` reads `8.0.0-rc.40`, a release candidate, while `@prisma/client` and GitHub read `7.10.1`; whether v8 changes the route is Unverified); `Unleash/yggdrasil` `v0.22.0`, `yggdrasil-bindings` `494f7dc` (newest tag `yggdrasilffi-v0.20.9`), `client-specification` `v6.2.1`, SDKs Ruby `v6.7.0`, Java `v12.3.3`, .NET `6.2.4`, Python `v7.0.1` (PyPI `yggdrasil-engine` `3.0.1`), Node `v6.12.2`, Go `v6.5.1`; `statsig-server-core` `0.24.4`. Unversioned blog posts and docs pages are marked unversioned with their dates.

### C1. Glean.js (`mozilla/glean.js` 5.1.0)

Mozilla's website telemetry SDK written in TypeScript beside Glean's Rust-core SDKs (B6). Read 2026-12-04.

**What it does.** A client written again in TypeScript with no Rust core (`glean/package.json` at `5.1.0` names no Wasm or `glean-core` package). The Glean book distinguishes "either a JavaScript core or a Rust core" (`v71.2.0/docs/user/language-bindings/index.md`). Still released (`5.1.0`, 2026-10-21), while web extensions and Node.js are listed as deprecated platforms to be supported again, usable at `2.0.5` or earlier (`documentation/src/content/docs/getting_started/platforms.md`, `ARCHITECTURE.md`).

**The stated why.** None read in a fetched source. The Glean book lists two 2020 "This Week in Glean" posts (`2020-09-25: [glean-core to Wasm experiment]` and `2020-11-02: [Glean.js]`, `docs/user/appendix/twig.md`), neither of which could be fetched because `blog.mozilla.org` returned HTTP 403.

**Inferred.** None.

**No stated rationale found.** Searched `README.md`, `ARCHITECTURE.md`, `docs/README.md`, `bundle-size.md`, `sizes.md`, `CHANGELOG.md`, `glean/package.json`, `platforms.md` at `5.1.0`, `README.md` at `v0.1.0`, the first ten PRs, Glean book pages at `v71.2.0`, GitHub code/issue searches on `mozilla/glean.js` for Wasm, and `badboy/fnordig.de`'s 2020 post list (neither 2020 post is cross-posted there). `blog.mozilla.org` returned HTTP 403 and Bugzilla REST failed; neither was retried.

**Constraints.** In-process library; on websites tasks run synchronously and "Errors will be caught without ever crashing the application." (`ARCHITECTURE.md`; web extensions ran asynchronously). Consistency relies on pinned `glean_parser`, tests ported from `glean-core`, and Glean JSON schema validation (PR #9 review comments by `brizental` and `Dexterp37`, CONTRIBUTOR). Stated differences and lag: its local database format differs by design from `glean-core` (`glean/docs/dev/core/internal/database.md`):

Source: https://github.com/mozilla/glean.js/pull/9

> As was described in the proposal, the database module will differ from the glean-core database module.

An early fix aligned timespan payload representation to the schema (`CHANGELOG.md`), and `5.1.0` records a feature lag:

Source: https://github.com/mozilla/glean.js/blob/5.1.0/CHANGELOG.md

> Session sampling is not yet supported by Glean.js, so it is currently ignored.

Packaging: one npm package (`@mozilla/glean`), no native artefact. Versioning: independent (`5.1.0` vs `mozilla/glean` `v71.2.0`).

**Costs and dissent.** Platform deprecations, intentional storage-format divergence, and feature lag (above). No stated cost of maintaining two cores was found.

**Unverified.** Why Mozilla wrote Glean again instead of compiling `glean-core` to WebAssembly.

### C2. OpenTelemetry language SDKs (`opentelemetry-specification` v1.63.0; community PR #3744 open)

A written specification implemented natively in each language, with an open 2026 proposal to test a shared C++ or Rust SDK under Python. Read 2026-12-04.

**What it does.** Today: native implementations per language (Go, Java, JS, Python, Ruby, Erlang, PHP, Rust, C++, .NET, Swift, Kotlin) tracked in `spec-compliance-matrix.md`. An unmerged 2026 proposal (`open-telemetry/community` issue #3483 and PR #3744, by MEMBER `codeboten`) tests a Python wrapper around the C++ or Rust SDK:

Source: https://github.com/open-telemetry/community/issues/3483

> tested a Python wrapper around the C++ SDK of OpenTelemetry as a way to mitigate some issues we’ve identified around memory allocations and global lock contention in the OTel Python SDK.

**The stated why.** The specification's documents state aims for per-language SDKs, not a rejection of a shared core (`library-guidelines.md`, `specification-principles.md`):

Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/specification-principles.md

> The specification needs to be implementable across a wide range of languages,
> frameworks, ecosystems and communities. The specification should allow
> OpenTelemetry components to provide idiomatic experiences to their users.

For the 2026 shared-SDK proposal, project lead `codeboten` (MEMBER) cites Python GIL contention (`projects/focused-sdk.md`):

Source: https://github.com/codeboten/community/blob/4328c95511f82b89f7ecca33eb26ba63776ef251/projects/focused-sdk.md

> in Python specifically, the contention with the global interpreter lock which may cause instrumented applications to introduce latency into the application

Source: https://github.com/codeboten/community/blob/4328c95511f82b89f7ecca33eb26ba63776ef251/projects/focused-sdk.md

> A non-goal of this project is to replace existing SDK implementations.

Members `aabmass` and `jmacd` also floated a generic `libotel` C ABI in issue #3483.

**Inferred.** Reading `specification-principles.md` as the reason OpenTelemetry chose native SDKs over a shared core is Inferred; the text describes specification design.

**No stated rationale found.** For originally choosing per-language SDKs over a shared core: `library-guidelines.md`, `specification-principles.md`, `overview.md`, `spec-compliance-matrix.md` at `v1.63.0`, and org-wide issue searches ("shared core", "rust core", "native core", "single implementation", "C++ core") were checked.

**Constraints.** In-process telemetry libraries: "OpenTelemetry implementations MUST NOT throw unhandled exceptions at runtime." (`error-handling.md`) and "Library should not block end user application by default." (`performance.md`). Consistency relies on the specification, compliance matrix, and prototyping API/SDK changes in three languages (`specification-principles.md`). A commenter (`mmanciop`, CONTRIBUTOR, not a project finding) stated in issue #3483: "we have a lot of inconsistencies and incomplete implementations as a result." Packaging: API and SDK MUST ship as independent artefacts per language (`library-guidelines.md`). Versioning: uncoupled per SDK, each stating the specification version it implements (`library-guidelines.md`).

**Costs and dissent.** Members name costs of a shared native layer in issue #3483 (`svrnm`, MEMBER; `peschinskiy`, MEMBER) and PR #3744 (`codeboten`, MEMBER; `tedsuo`, CONTRIBUTOR):

Source: https://github.com/open-telemetry/community/issues/3483#issuecomment-4841139357

> this creates a big burden on the SIG (C++?) that would maintain those shared libraries and components, so this would require a significant investment in additional contributors.

Source: https://github.com/open-telemetry/community/issues/3483#issuecomment-5003643524

> ABI-breaking changes may be challenging and require cross-SIG coordination.

Source: https://github.com/codeboten/community/blob/4328c95511f82b89f7ecca33eb26ba63776ef251/projects/focused-sdk.md

> A requirement of the project is that the performance improvements be worth the investment of time to produce and maintain artifacts moving forward.

**Unverified.** Proposer heap/memory figures in issue #3483; `opentelemetry-php-distro` (mentioned as precedent, unread).

### C3. Prometheus client libraries (`prometheus/docs` `9124693`)

Independent per-language instrumentation libraries written against a written guideline and exposition formats. Read 2026-12-04.

**What it does.** Official libraries written natively in Go, Java/Scala, Node.js, Python, Ruby and Rust, with no shared core. Users may also implement an exposition format directly if no library exists or "you want to avoid dependencies" (`clientlibs.md`).

**The stated why.** `writing_clientlibs.md` (Prometheus project documentation) states its aims:

Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/instrumenting/writing_clientlibs.md

> This document covers what functionality and API Prometheus client libraries
> should offer, with the aim of consistency across libraries, making the easy use
> cases easy and avoiding offering functionality that may lead users down the
> wrong path.

Source: https://github.com/prometheus/docs/blob/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/instrumenting/writing_clientlibs.md

> * Take advantage of each language’s features.

**Inferred.** None.

**No stated rationale found.** For having no shared core: `writing_clientlibs.md`, `clientlibs.md`, and org issue searches for client library consistency were checked.

**Constraints.** In-process instrumentation scraped over HTTP: "Client libraries MUST be thread safe." and metrics "SHOULD avoid blocking when they are being incremented/decremented/set etc." (`writing_clientlibs.md`). Consistency uses RFC 2119 rules and a Go compliance suite (`prometheus/compliance`, `openmetrics/README.md`). Stated drift and repair: in 2017, `prom-client` (now `prometheus/client_js`) did not initialise counters at 0 despite "Counters MUST start at 0."; maintainer `siimon` (emeritus in `MAINTAINERS.md`) agreed ("then we should update prom-client to follow Prometheus docs", issue #118) and published a fix in `10.0.1`. Packaging and versioning: each library ships independently in its language's registry with its own version.

**Costs and dissent.** No authors' statement of the cost of independent libraries was found.

**Unverified.** Whether every official library runs the compliance suite in CI.

### C4. Kafka: Confluent's `librdkafka` wrappers beside native clients (`librdkafka` v2.16.0; Confluent SDKs; `franz-go` `8112c51`; `sarama` v1.62.0; `kafkajs` v2.2.4)

One C library (`librdkafka`) wrapped by Confluent's Python, Go, .NET and JavaScript clients, beside pure-language native clients. Read 2026-12-04.

**What it does.** Two routes side by side: Confluent's Python, Go, .NET and JavaScript clients wrap `librdkafka`'s C ABI; `franz-go` ("Written in pure Go (no wrapper lib for a C library or other bindings)"), `sarama` (`go.mod` has no native wrapper) and `kafkajs` (`"dependencies": {}`) are native reimplementations.

**The stated why.** Confluent's READMEs (Go, .NET, JS, Python) state why they wrap one C library:

Source: https://github.com/confluentinc/confluent-kafka-go/blob/v2.16.1/README.md

> There are a lot of details to get right when writing an Apache Kafka
> client. We get them right in one place (librdkafka) and leverage this work
> across all of our clients

Source: https://github.com/confluentinc/confluent-kafka-python/blob/v2.16.2/README.md

> Built on `librdkafka` (C library) for maximum throughput and minimal latency, significantly outperforming pure Python implementations.

**Inferred.** None.

**No stated rationale found.** For why the native clients avoid cgo or native code: `franz-go` README/issue search, `sarama` README and `kafkajs` README were checked with none found (`franz-go` lists "pure Go" as a feature without stating why).

**Constraints.** In-process libraries. Packaging for the C wrappers ships prebuilt native binaries per platform — bundled inside the Go module (requiring `CGO_ENABLED` not `0`), via `librdkafka.redist` NuGet for .NET, prebuilt Node.js binaries (dropped after Node/OS EOL), and Linux wheels that omit SASL Kerberos/GSSAPI (`confluent-kafka-python` README). Stated differences between `librdkafka` and the Java client (`librdkafka/INTRODUCTION.md`): stricter idempotent-producer error handling, share-consumer preview differences, and `libc` partial-match topic regexes vs Java/broker full-match regexes:

Source: https://github.com/confluentinc/librdkafka/blob/v2.16.0/INTRODUCTION.md

> the broker side regex implementation as well as the Java classic protocol one requires that regexes match the complete topic, while `libc` one only finds the pattern into the topic

Threading/async: Python callbacks run on `poll()`/`flush()` or on the event loop for the async producer. Versioning: Python (`2.16.2`), Go (`2.16.1`) and .NET (`2.16.0`) track `librdkafka`'s major.minor (`2.16`) with own patches; JavaScript (`1.11.1`) keeps its own version and a mapping table.

**Costs and dissent.** Dropped prebuilt binary support at Node/OS EOL (`confluent-kafka-javascript`); missing Kerberos/GSSAPI in prebuilt Linux wheels; `CGO_ENABLED=0` incompatible with `confluent-kafka-go`. `kafkajs` (volunteer-maintained) had its last push on 2024-08-02.

**Unverified.** Native clients' reasons for avoiding native code; Java client's own docs; Confluent's throughput claims.

### C5. gRPC: C# and Node.js leaving the C core (`grpc` v1.86.0; `@grpc/grpc-js@1.14.7`; `grpc-dotnet` v2.85.0)

An RPC framework whose shared C++ core still serves C++, Ruby, Python, PHP and Objective-C, while C# and Node.js moved off it to native rewrites. Read 2026-12-04.

**What it does.** `grpc/grpc` still binds `src/core` for C++, Ruby, Python, PHP and Objective-C (`README.md`). Java, Kotlin, Go, Node.js, Dart, Swift and .NET live in separate repositories. Two changes of route away from the shared core toward native clients written again: C# moved from `Grpc.Core` to `grpc-dotnet` (GA Sept 2019; `Grpc.Core` entered maintenance May 2021, frozen at `2.46.x`); Node.js replaced the `grpc` C++ add-on (stopped at Node 14, deprecated April 2021) with pure-TypeScript `@grpc/grpc-js` (1.0 announced April 2020).

**The stated why.** For C#, Jan Tattermusch (byline on `grpc.io`, 2021-05-01, unversioned) states why the native core was chosen in 2016 ("there was no usable C# HTTP/2 library that we could depend on") and why it was left:

Source: https://github.com/grpc/grpc.io/blob/88ec59ee360ea23b1212ed6bbb12959747ac88e3/content/en/blog/grpc-csharp-future.md

> The benefits of having a native dependency are diminishing, while the
> maintenance burden of having one is staying the same.

Source: https://github.com/grpc/grpc.io/blob/88ec59ee360ea23b1212ed6bbb12959747ac88e3/content/en/blog/grpc-csharp-future.md

> Native interop is tricky to get it right
>   and has many downsides (e.g. more complicated development and build process,
>   complex debugging, hard to maintain, hard to get community contributions, hard
>   to provide support for multiple platforms).

For Node.js, the `grpc-js 1.0` post (Michael Lumish, 2020-04-20) announces "a pure-TypeScript reimplementation" without stating why.

**Inferred.** None.

**No stated rationale found.** For Node.js leaving the C++ add-on: the 2020 announcement, `grpc-node` `README.md` and `PACKAGE-COMPARISON.md`, `grpc@1.24.x` README, npm deprecation notice, `grpc-node` issue #15, `grpc/proposal` gRFC list and `grpc-node` issue searches were checked with none found.

**Constraints.** In-process libraries. Consistency relies on the gRPC wire protocol and cross-language interoperability tests (`grpc/doc/interop-test-descriptions.md`, `grpc-dotnet/doc/implementation_comparison.md`: "100% wire compatible and interoperable"). Stated feature gaps: `grpc-node`'s `PACKAGE-COMPARISON.md` marks `Stats/tracing/monitoring` present in `grpc` and missing in `@grpc/grpc-js`. Versioning: independent rhythms (`grpc` `v1.86.0`, `grpc-dotnet` `v2.85.0`, `@grpc/grpc-js` `1.14.7`; `Grpc.Core` frozen at `2.46.x`).

**Costs and dissent.** Tattermusch notes maintaining `Grpc.Core` was "complex and fragile" and "requires a lot of expertise", and its maintenance period had to be extended repeatedly ("until at least October 2024", 2023-10-02 update).

**Unverified.** Why Node.js left the C++ add-on; whether `Grpc.Core` received patches after October 2024.

### C6. Apache Arrow (`apache-arrow-26.0.1`; `arrow-site` `3676bf1`)

A columnar format with both bindings over a shared C++ library and independent native implementations, plus a zero-copy C Data Interface. Read 2026-12-04.

**What it does.** Python, R, Ruby and C/GLib follow the Arrow C++ library (`docs/source/status.rst`); Java, Go, JavaScript, C#, Rust, Julia, Swift and nanoarrow have separate columns and repositories. A frozen C Data Interface passes data zero-copy between runtimes inside one process without depending on the Arrow C++ library (`format/CDataInterface.rst`).

**The stated why.** For the C Data Interface (`format/CDataInterface.rst`, project docs):

Source: https://github.com/apache/arrow/blob/apache-arrow-26.0.1/docs/source/format/CDataInterface.rst

> However, some projects may face a difficult
> choice between either depending on a fast-evolving project such as the
> Arrow C++ library, or having to reimplement adapters for data interchange,
> which may require significant, redundant development effort.

For cross-language CI integration tests (`format/Integration.rst`): "To ensure Arrow implementations are interoperable between each other, the Arrow project includes cross-language integration tests which are regularly run as Continuous Integration tasks." For detaching Go's repository and version (PMC release post, 2024-10-23):

Source: https://github.com/apache/arrow-site/blob/3676bf1c00ab01eda5d5240101c30d0e0890244d/_posts/2024-10-23-arrow-go-18.0.0-release.md

> This will enable fewer major version releases and facilitate more minor
> version/patch releases instead as it will detach the version number from the
> Arrow C++ and other implementations in the monorepo.

**Inferred.** That Java, Go, JS, C#, Rust, Julia, Swift and nanoarrow are native rather than C++ bindings is Inferred from `status.rst` naming only Python, R, Ruby and C/GLib as following C++ (Go and Rust posts explicitly call those two format implementations). The same table marks Java's ORC and Dataset support as "Through JNI bindings" to C++, so at least those Java features are not native:

Source: https://github.com/apache/arrow/blob/apache-arrow-26.0.1/docs/source/status.rst

> * \(2) Through JNI bindings to Arrow C++ Datasets. (Provided by ``org.apache.arrow:arrow-dataset``)

**No stated rationale found.** For why some languages bind C++ and others are written natively: `status.rst`, `implementations.rst`, `Integration.rst`, `Versioning.rst`, `CDataInterface.rst` and the Go/Rust `arrow-site` posts were checked.

**Constraints.** Format version is decoupled from library versions (`format/Versioning.rst`). Consistency uses the format specification, feature status tables, and pairwise `(producer, consumer)` integration tests run via Archery (`format/Integration.rst`). The C Data Interface freezes `ArrowSchema` and `ArrowArray` forever ("should not change in any way -- including adding new members"), uses a producer release callback, and explicitly excludes cross-process sharing or storage persistence (`CDataInterface.rst`).

**Costs and dissent.** `CDataInterface.rst` states the trade-off between tight integration with the Arrow software project (dependency cost) and minimal format-only integration. No regret about either route was found.

**Unverified.** Whether every listed implementation runs Archery integration tests; why each native implementation started.

### C7. Prisma ORM's query engine (`prisma/orm` 7.10.1; `prisma-engines` `d1b3f37`)

A TypeScript ORM whose Rust query engine moved from a sidecar binary, to a Node-API library, to a Rust WebAssembly query compiler with TypeScript execution. Read 2026-12-04.

**What it does.** Route history from Prisma v6 engine docs (unversioned) and `7.10.1` manifests: until Prisma 3.x the only engine was `binary` (a Rust sidecar executable); through v6 the default was `library` (an in-process Rust Node-API library), with `binary` still selectable as a sidecar; in v7 (`7.10.1`) Prisma is "Rust binary-free by default" — query execution moved to TypeScript while the query compiler remains Rust (`query-compiler/query-compiler-wasm` in `prisma-engines` `d1b3f37`), shipped as WebAssembly inside `@prisma/client`.

**The stated why.** For moving from the sidecar `binary` engine to the Node-API `library` engine (Prisma v6 engine docs, unversioned):

Source: https://docs.prisma.io/docs/orm/v6/more/internals/engines

> The Node-API library approach is recommended since it reduces the communication overhead between Prisma Client and the query engine.

Jon Harrell (Prisma blog, 2025-01-30, unversioned, later edited) explains why Rust was chosen first ("we wanted to build ORMs for as many languages as possible—TypeScript, Go, Python, Scala, Rust, and others") and why Prisma left native Rust binaries:

Source: https://www.prisma.io/blog/from-rust-to-typescript-a-new-chapter-for-prisma-orm.md

> * **Skillset barriers:** Contributing to the query engine requires a combination of Rust and TypeScript proficiency, reducing the opportunity for community involvement.

Source: https://www.prisma.io/blog/from-rust-to-typescript-a-new-chapter-for-prisma-orm.md

> * **Deployment complexity:** Each operating system and OpenSSL library version needs its own binary, complicating deployments and slowing down development.

Source: https://www.prisma.io/blog/from-rust-to-typescript-a-new-chapter-for-prisma-orm.md

> * **Compatibility issues:** Modern JavaScript runtimes, serverless, and edge environments aren’t always compatible with large Rust binaries, limiting how and where Prisma can be deployed.

Source: https://www.prisma.io/blog/from-rust-to-typescript-a-new-chapter-for-prisma-orm.md

> Additionally, the core benefit of the query engine—the ability to support multiple clients—is no longer our focus.

Mike Hartington (Prisma 7 announcement, 2025-11-19, unversioned) adds boundary overhead:

Source: https://www.prisma.io/blog/announcing-prisma-orm-7-0-0.md

> On the technical side, the communication layer between Rust and the JavaScript runtime is much slower than doing things in plain JavaScript, plus it creates additional dependencies on the runtime.

**Inferred.** None.

**No stated rationale found.** Not applicable.

**Constraints.** In-process JS library targeting Node, serverless and edge runtimes. Boundary serialization cost noted for driver adapters ("data must be serialized from JavaScript to Rust and then back to JavaScript", 2025-01-30 post). Packaging moved from per-OS/OpenSSL binaries to a Wasm asset inside `@prisma/client`. Versioning: client `7.10.1` pins `@prisma/engines-version` `8.1.0-1.d1b3f37...` separately.

**Costs and dissent.** The two route transitions themselves document the stated costs of sidecar binaries and native Node-API libraries; the 2025-01-30 post notes the earlier engine's benefit ("freed up language-specific clients like `prisma-client-js` to remain lightweight layers on top of the engine").

**Unverified.** Prisma's own benchmark and bundle-size figures; whether legacy Node-API paths remain in 7.x code.

### C8. Unleash: from native SDKs to a shared Rust engine (`yggdrasil` v0.22.0; `yggdrasil-bindings` `494f7dc`; `client-specification` v6.2.1)

Feature-flag SDKs originally written natively per language against a shared test specification, now partly moved onto a Rust evaluation core. Read 2026-12-04.

**What it does.** Before: per-language SDKs tested against `client-specification` ("we want the clients to follow specific platform and language conventions, but at the same time we want the clients to adhere to the unleash contract"). Today, verified from SDK manifests at release tags: Ruby (`v6.7.0`), .NET (`6.2.4`) and Java (`v12.3.3`) wrap `yggdrasil`'s C ABI crate (`yggdrasil-bindings`); Python (`v7.0.1`) uses a PyO3 module (`yggdrasil-engine` `3.0.1`, built with maturin); JavaScript has a beta Wasm package (`@unleash/yggdrasil-wasm`); Node (`v6.12.2`) and Go (`v6.5.1`) remain native without `yggdrasil`.

Source: https://github.com/Unleash/yggdrasil-bindings/blob/494f7dcc167b72768772051cf9e7295c1de59134/README.md

> JavaScript and Python don't use the FFI. JavaScript binds to the WebAssembly
> build via the npm package `@unleash/yggdrasil-wasm`. Python compiles the
> Yggdrasil core into its own PyO3 extension module (`python-engine/`), built per
> platform with maturin.

**The stated why.** Michael Ferranti (byline: VP of Strategy, Unleash blog, 2024-01-12, unversioned) states why per-language SDKs were replaced by a Rust core, and why C/C++ and Wasm were rejected:

Source: https://www.getunleash.io/blog/yggdrasil-unleash-flag-evaluation-engine

> More edge cases appeared as time passed, and our SDKs drifted apart on some specifics.

Source: https://www.getunleash.io/blog/yggdrasil-unleash-flag-evaluation-engine

> Meanwhile, coordinating updates across 30+ SDKs was awful.

Source: https://www.getunleash.io/blog/yggdrasil-unleash-flag-evaluation-engine

> Eventually, we realized we needed the exact same code to run in all the SDKs.

Source: https://www.getunleash.io/blog/yggdrasil-unleash-flag-evaluation-engine

> C/C++ could have been a viable option, offering a small footprint, but concerns over memory safety and our team’s limited expertise in these languages led us to rule them out.

Source: https://www.getunleash.io/blog/yggdrasil-unleash-flag-evaluation-engine

> An implementation in Go, while appealing, was dismissed due to its larger runtime footprint compared to Rust

Source: https://www.getunleash.io/blog/yggdrasil-unleash-flag-evaluation-engine

> Shipping WebAssembly (WASM) was another consideration; however, the overhead of running a WASM engine in a user’s code was deemed too substantial to justify.

**Inferred.** Reading the C ABI's C-string/JSON helpers and FlatBuffers schema in `yggdrasilffi` as what the boundary asks of the core is Inferred.

**No stated rationale found.** For why Node and Go have not moved onto `yggdrasil`: blog post, `yggdrasil-bindings` README (which lists Go as unsupported), and the Node/Go SDK manifests and READMEs were checked.

**Constraints.** In-process SDKs ("lightweight, unobtrusive, and well-behaved within their host program", blog). Conformance tests from `client-specification` still drive every binding. `yggdrasilffi/src/lib.rs` writes `pub unsafe extern "C" fn` and catches panics via `panic::catch_unwind(AssertUnwindSafe(action))` (whether every export uses that helper was not checked). Packaging: `yggdrasilffi` releases first as a GitHub Release with prebuilt binaries for nine targets, which each binding's publish step downloads. Versioning: intentionally decoupled (`yggdrasil` `v0.22.0`, `yggdrasilffi-v0.20.9`, Python `3.0.1`, Ruby `1.2.2`, .NET `1.3.3`):

Source: https://github.com/Unleash/yggdrasil-bindings/blob/494f7dcc167b72768772051cf9e7295c1de59134/README.md

> these are intentionally cleaved 
> to allow the binding versions to evolve without needing a binary version increment.

**Costs and dissent.** Unmaintained bindings sit in the tree ("Treat them as unmaintained until that changes.", `yggdrasil-bindings/README.md`), and docs drifted (`yggdrasil` `v0.22.0` README still describes directories moved to `yggdrasil-bindings`; the bindings README version table lags PyPI).

**Unverified.** Vendor speed/usage numbers; how many of the "30+ SDKs" remain native.

### C9. Statsig Server Core (`statsig-server-core` 0.24.4)

Feature-flag server SDKs originally written natively per language, now moving onto thin wrappers over one Rust core. Read 2026-12-04.

**What it does.** One Cargo workspace (`0.24.4`) holding `statsig-rust` plus per-language binding crates (`statsig-pyo3` with `pyo3 0.28`/`abi3-py310`, `statsig-node` with `napi`, `statsig_elixir` with Rustler) and `statsig-ffi` (exporting `extern "C"` functions and carrying `jni` `0.21.1`). README lists Node, Python, PHP, Java, Rust and Elixir; `.NET`, Go and C++ directories exist unread. Legacy per-language SDKs stay in maintenance mode.

**The stated why.** Jina Yoon (Technical Content Writer), Tore Hanssen and Daniel Loomb (Software Engineers) (byline, Statsig blog, 2025-04-19, unversioned; the page's structured data names Jina Yoon as author):

Source: https://statsig.com/blog/escaping-sdk-maintenance-hell

> Every new server-side feature meant copying and pasting evaluation logic into 10 repos, wrangling language quirks, and fighting version drift.

Source: https://statsig.com/blog/escaping-sdk-maintenance-hell

> To stay scrappy, we needed to decouple dev headcount from the number of supported languages.

Source: https://statsig.com/blog/escaping-sdk-maintenance-hell

> Last year, we finally decided to start moving all server‑side logic into one Rust binary and turning each SDK into a thin wrapper around that core.

**Inferred.** None.

**No stated rationale found.** Not applicable.

**Constraints.** In-process server SDKs. Boundary latency cost noted by the authors: "Technically, yes, the bindings themselves do add some latency." and "For a while, the new Rust-core-based Node SDK was actually quite a bit slower in our performance tests." Packaging: per-language registries (npm, PyPI, Packagist, Maven Central, crates.io, Hex), with the authors noting "a lot of issues with language-specific package managers too". Versioning: workspace-shared `0.24.4` across Rust crates (`version.workspace = true`).

**Costs and dissent.** Transition workload ("actually makes things a little worse before they get better"), missing Rust FFIs for some languages ("not all of our supported SDK languages have existing FFIs for Rust"), ongoing packaging and long-term maintenance ("There are still a lot of issues with language-specific package managers too, and the new SDKs will still require some degree of maintenance and versioning tasks in the long term"), and carrying legacy SDKs in maintenance mode (`escaping-sdk-maintenance-hell`).

**Unverified.** Vendor speed numbers; whether npm, PyPI and Maven packages mirror `0.24.4`; panic handling in `statsig-ffi`.

## What each route costs, as sources state it

Cross-cutting summary of costs stated in sections A, B and C, grouped by the five cost dimensions the ticket names. Every route — including a sibling binding crate as decision 0003 foresees — is reported on the same terms. Statements attributed to one project are scoped to that project rather than generalised to a whole route; any step worked out here rather than stated by a source is marked **Inferred**.

### Keeping one behaviour across languages

- **Binding crate per language.** Sharing the Rust core keeps domain logic in one codebase (Temporal A9, Statsig C9), but each host language still maintains a hand-written Rust binding crate and ergonomic wrapper. For `r-polars`, A7 records two reasons from collaborator `eitsupi`: the R package's structure differed from `py-polars`, which made frequent updates hard to follow, and `extendr` needed custom `Result` code and allowed no multiple `impl` blocks, which `savvy` was expected to improve; changing R's binding crate brought "many breaking changes compared to the previous R Polars" (A7). Statsig's authors noted that not all supported languages have existing Rust FFIs (C9).
- **C ABI.** Keeps protocol or domain logic in one compiled library (`librdkafka` C4, `libdatadog` A10, `yggdrasil` C8), but each language still writes and maintains its own FFI wrapper. Glean's maintainers stated that under their earlier hand-written `glean-ffi` + per-language bindings, changing a metric type meant touching every binding and duplicating user-visible APIs, and some bindings still held state (B6). Diplomat's design doc states that hand-written wrappers over a `cbindgen` header can go out of sync with the C API and cause segfaults or link errors (B2). JEP 454 states a parallel burden for JNI's multiple artifacts across toolchains (A3).
- **Bindings generator from one description.** Reduces duplicated wrapper code (UniFFI B1, Glean B6, Diplomat B2), at the stated cost of "lowest-common-denominator" APIs (UniFFI ADR-0000, B1) and serialized structured-data crossings (UniFFI B1). Adopters still write thin language-side layers or custom shims where needed: Glean's foreign SDKs still wrap `glean_*` functions (B6), and migrating Glean took 7 months (B6). Third-party backends receive minimal upstream maintenance in Diplomat (B2) and are community-maintained in UniFFI (B1).
- **Core compiled to WebAssembly.** Keeps core logic in Rust (Prisma's query compiler C7, Unleash's beta JS engine C8, ICU4X JS B7, `matrix-rust-sdk` JS B8), while `wasm-bindgen` targets JavaScript only (B1, B3) and the Component Model / WIT remains in WASI Developer Preview with no surveyed host-language client adopter (B4).
- **Local sidecar or daemon process.** Prisma's earlier `binary` engine kept query logic in Rust, but Prisma later left it for a Node-API library and then TypeScript + Wasm (C7); dedicated daemon/sidecar comparables were not examined.
- **Thin client written again in each language.** Allows idiomatic APIs and language features (OpenTelemetry C2, Prometheus C3, Unleash's earlier specification C8), at the cost of reimplementing behaviour per language and policing consistency through specifications, compliance matrices and cross-language test suites (C2, C3, C5, C6, C8). Unleash (C8), Statsig (C9) and Mozilla `application-services` (B5) each stated that per-language reimplementations drifted or made cross-SDK updates painful, and moved logic into a shared Rust core.

### Packaging and distribution per language and per target

- **Binding crate per language.** Requires per-OS/CPU/libc native builds in each language's registry. PyO3 builds platform wheels via maturin or setuptools-rust; `abi3` trims per-Python-version wheels at the cost of restricted C API functionality, and free-threaded CPython cannot load `abi3` wheels, so it needs `abi3t` or a version-specific wheel such as `cp314t` (A1; Polars uses both `abi3-py311` and `abi3t-py315`, A7). `napi-rs` publishes one optional npm package per target plus a root package, which is non-atomic on immutable npm registries (A2). Prisma's 2025 reasons for leaving native Rust (a binary per OS and OpenSSL version; incompatibility with serverless and edge runtimes) were stated while its default was the Node-API `library` engine, and its 2025-11-19 announcement adds that the Rust–JavaScript communication layer "creates additional dependencies on the runtime" (C7). Statsig's authors state that "the bindings themselves do add some latency" and that "the new SDKs will still require some degree of maintenance and versioning tasks in the long term" (C9).
- **C ABI.** Every consumer must still obtain and load a per-target native library. Confluent bundles prebuilt `librdkafka` binaries into Go (requiring `CGO_ENABLED` not `0`), ships `librdkafka.redist` on NuGet, ships prebuilt Node binaries (dropped after Node/OS EOL), and omits Kerberos/GSSAPI from prebuilt Linux wheels (C4). OpenDAL's Go binding avoids cgo via `purego`, but distributing native binaries for Go remains an open redesign under ASF source-release rules (A8, issue #9508). `yggdrasil-bindings` publishes a 9-target GitHub Release first that each language's publish step downloads (C8). `libdatadog` avoids duplicated Rust runtimes by bundling features into one static or feature-selected shared library, noting cross-team artifact delivery friction (A10). Commenters on Temporal Go and Java cited poor native compilation and shared-library distribution stories in Go and Java (A9). gRPC C#'s author cited multi-platform packaging and build complexity as a reason for leaving the C core (C5).
- **Bindings generator from one description.** UniFFI explicitly provides no packaging solution (B1). Adopters build substantial per-platform pipelines themselves: `application-services` compiles all components into one "megazord" `.so`/AAR and separate Swift XCFramework packages (B5); Glean builds Android AARs, Swift XCFrameworks and `py3-none` Python wheels via maturin in UniFFI mode (B6); `matrix-rust-sdk` maintains separate Kotlin and Swift distribution repositories vendoring prebuilt binaries (B8).
- **Core compiled to WebAssembly.** Avoids per-OS/libc native binaries for JavaScript targets (Prisma C7 replaced per-OS/OpenSSL binaries with a Wasm asset inside `@prisma/client`; `wasm-bindgen` emits one `.wasm` + JS glue per output target, B3). For non-JS hosts, the Component Model requires embedding a Wasm host runtime (`wasmtime-py`, `wasmtime-rb`, etc., B4). Of Wasm in general, Unleash's author wrote in 2024 that "the overhead of running a WASM engine in a user’s code was deemed too substantial to justify" (C8); the post names neither the Component Model nor any runtime.
- **Local sidecar or daemon process.** Prisma's docs recommend the Node-API library over the sidecar because it reduces communication overhead (C7). Prisma's 2025 reasons for leaving native Rust (a binary per OS and OpenSSL version, edge incompatibility) apply to its Rust engine as a whole, not to the sidecar alone; see also Binding crate per language.
- **Thin client written again in each language.** Ships host-language packages; checked as free of native binaries only for Glean.js (C1), `@grpc/grpc-js` (C5) and `kafkajs`/`franz-go` (C4). Packaging of the Prometheus client libraries was not read (C3).

### Threading and async

- **Binding crate per language.** Each runtime imposes its own rules: PyO3 requires `#[pyclass]` types to be `Send + Sync` by default (an `unsendable` opt-out turns cross-thread access into a panic), requires an attached OS thread for CPython C API calls (including under free-threaded builds), and notes there is currently no simple way to detach while awaiting an `async fn` (A1). `napi-rs` requires `ThreadsafeFunction` to call JS from worker threads and runs `async fn` on a managed Tokio runtime unless replaced via its SPI (A2). `jni` requires worker threads calling the JVM to attach (`attach_current_thread`, A3). Temporal leaves concurrency primitives to each language SDK (A9).
- **C ABI.** cgo transitions goroutines through `entersyscall`/`exitsyscall` (blocking on return until `$GOMAXPROCS` allows Go execution; Go 1.26 cut baseline cgo overhead ~30%, A4). Java FFM confined arenas are single-threaded (A3). Confluent Python drives delivery callbacks from `poll()`/`flush()` or an event loop (C4).
- **Bindings generator from one description.** UniFFI requires `Send + Sync` objects behind `Arc` (after ADR-0004 removed hidden mutexes) and lets the foreign executor drive Rust futures without built-in cancellation (B1). Blocking sync calls over UniFFI caused steady iOS issues in `application-services`, leading ADR-0010 (accepted 2026-10-14) to decide to move async bridges into Rust; implementation status Unverified (B5). `matrix-rust-sdk` carries a cross-platform async runtime shim and uses `wasm-unstable-single-threaded` on Wasm (B8). Glean queues recording work onto a Rust dispatcher thread, bounded (10^6) only before initialisation and unbounded after (B6). Diplomat leaves thread safety to each backend and notes an open aliasing/thread-safety hazard in `safety.md` (B2).
- **Core compiled to WebAssembly.** `wasm-bindgen` runs futures on the single-threaded JS microtask queue; threaded Wasm requires nightly Rust and `-Zbuild-std` (B3). Component Model components default to single-threaded exports, with cooperative threads planned for later WASI Developer Preview releases (B4).
- **Local sidecar or daemon process.** Not examined; Unverified.
- **Thin client written again in each language.** Uses the host runtime's native concurrency model directly (e.g., Glean.js synchronous on websites / queued async in web extensions, C1; OpenTelemetry's 2026 Python proposal specifically cites Python GIL contention in the pure-Python SDK as a reason to test a native C++/Rust SDK, C2).

### Errors, panics, and where a route meets `unsafe_code`

- **Binding crate per language.** `unsafe` lives inside the binding crate and/or is emitted by its proc-macros. PyO3 wraps trampolines in `catch_unwind` -> `PanicException` (derived from `BaseException`), emits `unsafe` into the user's crate, and keeps a `#![forbid(unsafe_code)]` compile-pass test that PR #4574 notes may not cover every emitted `unsafe` (A1). `napi-rs` does NOT catch panics by default — an uncaught panic in a synchronous callback can terminate the process unless `#[napi(catch_unwind)]` is added — and `forbid(unsafe_code)` behaviour is Unverified (A2). `jni`'s example writes `#[unsafe(no_mangle)]` in user code, which `forbid(unsafe_code)` rejects as a hand-written unsafe attribute (A6, case 1). `jni`'s `native_method!` expansion, as documented, contains an `unsafe` block, and `libsignal`'s bridge macros emit `#[unsafe(export_name = ...)]` and `pub unsafe extern "C" fn` (A3, A11). Whether macro-emitted `unsafe` compiles under `forbid` is Unverified (A6, case 3). `with_env` catches panics unless disabled (A3). `magnus`, not surveyed, states in its README that it contains much internal `unsafe` while users "should be able to do most things without needing to use `unsafe`", and that one safety rule "users of Magnus must maintain this rule manually" (README `0.9.4`; A, Leads not examined).
- **C ABI.** The exporting crate itself writes `extern "C"` and `#[unsafe(no_mangle)]` / `#[unsafe(export_name)]` under Rust edition 2024 (A6). The `unsafe_code` lint documentation names `no_mangle`, `export_name` and `link_section`, and RFC 3325 states that the lint denies unsafe attributes whether or not they are written `unsafe(...)`. A safe `extern "C" fn` without an export attribute is not reported at 1.99.1 (a reading of compiler source), and macro-emitted attributes are Unverified (A6). Since Rust 1.81.0, an uncaught panic reaching `extern "C"` under `panic=unwind` aborts the process (with destructor execution unspecified), and unwinding from foreign code into Rust remains UB (A6). Adopters state their own policies: `libdatadog` asks new entry points to wrap panics or justify an exemption, as a warning (A10); `libsignal` catches panics and reports them as recoverable errors (A11); `yggdrasilffi` has a `catch_unwind` helper, coverage of every export unchecked (C8).
- **Bindings generator from one description.** Both UniFFI and Diplomat generate `extern "C"` Rust code compiled inside the adopter's crate (B1, B2). UniFFI's design principles state generated Rust may use `unsafe`, and PR #2447 updated templates to `#[unsafe(no_mangle)]` for edition 2024; whether UniFFI or Diplomat scaffolding compiles under `unsafe_code = "forbid"` is Unverified (B1, B2). UniFFI catches panics with `catch_unwind` unless `panic=abort` (B1); Diplomat's boundary panic behaviour is Unverified, while ICU4X denies `panic`, `unwrap_used`, `expect_used` and `indexing_slicing` outside tests in `icu_capi` (B2, B7).
- **Core compiled to WebAssembly.** `wasm-bindgen` panics abort by default and leak resources; catching them requires nightly Rust and `-Zbuild-std` (B3). Component Model panic and `unsafe` behaviour is Unverified (B4).
- **Local sidecar or daemon process.** Process isolation keeps Rust `unsafe` and panics out of the host process (**Inferred** from separate-process execution, C7).
- **Thin client written again in each language.** No Rust FFI boundary; no cross-language `unsafe` or panic abort, and errors stay inside the host language's error model (Glean.js C1, OTel C2).

### Versioning and release rhythm

- **One shared version, by unit verified:** Glean — `71.2.0` across `glean-core`, `glean`, `pyproject.toml` and Gradle, with the unpublished `glean-bundle` at a fixed version (B6); `libsignal` — workspace and npm `0.109.0` (A11); `application-services` — one repository version `163.0` (B5); Statsig — Rust workspace members only (`0.24.4`), with foreign packages Unverified (C9).
- **Decoupled versions per binding** are practised by OpenDAL (stated reason: "allows bindings to follow their own release cycles and compatibility requirements", A8), Polars (Rust `0.55.x`, Python `2.2.0`, Node `0.26.2`, R `2.1.0`, A7), Temporal (independent SDKs pinning `sdk-rust` by submodule commit, A9), `libdatadog` (independent release branches; consumers pin lines 46, 48 or submodule, A10), `matrix-rust-sdk` (Kotlin and Swift release on date-like tags from branch/SHA, B8), `yggdrasil-bindings` (stated reason: "intentionally cleaved to allow the binding versions to evolve without needing a binary version increment", C8), Prisma (client `7.10.1` pins engines `8.1.0-1`, C7) and Confluent Kafka JS (mapping table to `librdkafka`, C4).
- **Format-vs-library decoupling** is practised by Apache Arrow (separate Format Version and Library Version; Go detached its repo specifically to decouple major releases from Arrow C++, C6), OpenTelemetry (uncoupled SDK versions naming the spec version, C2), Prometheus (independent repos, C3) and gRPC (independent repos; `Grpc.Core` frozen at `2.46.x`, C5).
- **Generator and tool version coupling:** UniFFI notes breaking changes are costly because every crate in an application must depend on a SemVer-compatible UniFFI version, so a breaking upgrade is coordinated across them (B1). `wasm-bindgen`'s CLI requires an exact schema-version match with the crate (B3).

## What each route asks of the core, as each tool states it

Each requirement below is reported as the tool or route states it. None is a proposal for this client's core or Rust client interface. Each requirement applies to the crate that carries the export machinery. These sections record no adopter whose binding reaches the core through a separate Rust-client crate; that was not searched for.

- **PyO3 (A1).** Types exposed via `#[pyclass]` must have no lifetime or generic parameters, and are `Send + Sync` by default (`unsendable` opts out, at the stated costs). `#[pyclass]` sits in the defining crate, or a binding crate wraps foreign types in newtypes (maintainer comment, issue #5719). For foreign errors the guide offers a newtype or `map_err` conversion at each use.
- **napi-rs (A2).** Errors cross the boundary as `Result`; synchronous callbacks require opt-in `#[napi(catch_unwind)]` if panics must not terminate the process; calling JS from worker threads uses `ThreadsafeFunction`; `async fn` runs on napi-rs's Tokio runtime unless a custom `unsafe impl` SPI is supplied.
- **jni-rs and Java FFM (A3).** `jni` expects functions matching JNI signatures (`extern "system"`, checked by `native_method!`), with worker threads explicitly attaching to the JVM. Java FFM (JEP 454) asks only for a C ABI.
- **C ABI, `cbindgen`, cgo and `purego` (A4, A5, A6, A8, A10).** Exported functions need non-Rust ABIs (`extern "C"`) and globally unique unmangled symbol names (`#[unsafe(no_mangle)]` / `#[unsafe(export_name)]` in edition 2024). `cbindgen` cannot export generic functions or wide pointers (`&dyn Trait`, `&[T]` — slices decompose into pointer + length) and emits full definitions only for guaranteed-layout types (`#[repr(C)]`), forward-declaring opaque types. A panic that reaches an `extern "C"` boundary under `panic=unwind` aborts the process (Rust 1.81.0; A6); whether to catch it first is each adopter's policy. `purego` does not pass or return structs by value on the architectures its README marks with note 3, all in Tier 2 (A4). OpenDAL PR #8513 rewrote C APIs that return structs by value, which its Go binding had called through `libffi`, to scalar/output-pointer signatures so that Go binds them with `purego` directly; the PR names no architecture and no `purego` limit (A8).
- **UniFFI (B1, B6, B8).** Requires an interface description in UDL or proc-macros. Exposed objects must be `Send + Sync` behind `Arc`; functions cannot return borrowed data; exposed errors are an `enum` implementing `std::error::Error`, or an interface object behind `Arc`; foreign executors drive futures without built-in cancellation. Types from a crate without UniFFI ("remote types") require mirrored type definitions due to the orphan rule; Glean (B6) and `matrix-rust-sdk` (B8) instead place UDL or `#[cfg_attr(feature = "uniffi", derive(...))]` inside the core/SDK crate itself.
- **Diplomat (B2, B7).** Requires tagged `#[diplomat::bridge]` modules (can sit in a separate bridge crate such as `icu_capi`), unidirectional calls into Rust, only "allowed types" as exposed fields with other types opaque behind pointers, and `Box<T>` only as return values, never parameters.
- **Custom proc-macro bridge (`libsignal`, A11).** Every bridged type must implement per-language conversion traits and be registered in per-language macros; `async` bridged functions take an async runtime argument; all bridged code must be unwind-safe.
- **WebAssembly: `wasm-bindgen` and Component Model / WIT (B3, B4).** `wasm-bindgen` annotates exported items with `#[wasm_bindgen]`; on `wasm32-unknown-unknown`, `std::fs` and `std::net` return errors, futures run single-threaded on the JS microtask queue, and unwinding or threads require nightly `-Zbuild-std`. The Component Model requires every import and export to be declared in WIT, defaults to single-threaded exports, and passes OS resources (files, storage connections) only as host-granted unforgeable handles.
- **Local sidecar or daemon process.** Not examined; Unverified.
- **Thin client written again in each language (C1 to C6, C8).** Links no Rust core, so asks nothing of its interface. Each surveyed project that chose it wrote against something written down: a wire protocol (gRPC C5), exposition formats (Prometheus C3), a format specification (Arrow C6), a behavioural specification (OpenTelemetry C2, Unleash C8) or a shared schema and parser (Glean.js C1). Most police it with conformance or interoperability tests. No source states this as a requirement of the route. For what this repository has to write against, see "What that leaves a thin client to write against".

## A thin client that skips the core

What the surveyed projects state about writing clients natively in each language instead of binding a compiled core.

- **Stated why of projects that chose it.**
  - *Leaving a shared compiled core:* gRPC C#'s author (Jan Tattermusch, 2021-05-01, C5) stated that once C# had native HTTP/2, the benefits of a native dependency were diminishing while the maintenance burden stayed high ("more complicated development and build process, complex debugging, hard to maintain, hard to get community contributions, hard to provide support for multiple platforms"). Prisma's authors (2025, C7) moved execution from a native Rust engine to TypeScript (retaining only a Rust/Wasm query compiler) citing skillset barriers (requiring both Rust and TypeScript), per-OS/OpenSSL binary deployment complexity, serverless/edge runtime incompatibilities, Rust-JS communication overhead, and dropping their multi-language ORM focus.
  - *Stated aims of multi-language native suites (without stating a rejection of a shared core):* OpenTelemetry's specification principles aim for "idiomatic experiences" and "language-specific expressiveness" across ecosystems (C2; reading this as why no shared core was built is Inferred). Prometheus's client guideline aims for consistency while taking "advantage of each language’s features", and its docs note users can implement an exposition format directly "to avoid dependencies" (C3). Unleash's `client-specification` originally aimed for clients to "follow specific platform and language conventions" while adhering to a shared contract (C8).
  - *Commenters' reasons (not project stated why):* Two Temporal commenters (`CONTRIBUTOR`) cited pre-existing Go and Java SDKs (requiring two versions for backwards compatibility) plus poor native compilation and shared-library distribution in Go and Java (A9).
  - *No stated rationale found:* Glean.js (C1; two 2020 posts on `blog.mozilla.org` returned HTTP 403), gRPC Node.js (`@grpc/grpc-js`, C5), Kafka native clients (`franz-go`, `sarama`, `kafkajs`, C4), and Apache Arrow's native implementations (C6).
- **What they say it gave them.** Pure-language packages across all platforms supported by the host runtime (`@grpc/grpc-js` works on "all platforms that Node.js runs on", C5), no C/Rust build or multi-OS/OpenSSL binary matrix (C5, C7), and avoiding Rust/JS boundary serialization (Prisma C7). OpenTelemetry members weighing a 2026 shared native SDK also noted the inverse: avoiding a heavy maintenance burden on a shared C++/Rust SIG and avoiding cross-SIG ABI coordination (C2).
- **Where behaviour drifted (only where project authors state it).**
  - *Unleash (C8):* Author Michael Ferranti stated "More edge cases appeared as time passed, and our SDKs drifted apart on some specifics", adding to the spec "didn’t magically update each of the SDKs", and coordinating 30+ SDKs "was awful".
  - *Statsig (C9):* Its authors (Jina Yoon, Tore Hanssen, Daniel Loomb) stated each new feature meant "copying and pasting evaluation logic into 10 repos, wrangling language quirks, and fighting version drift". The article reports version drift and duplicated work; it reports no case of implementations evaluating differently.
  - *Prometheus `client_js` (C3):* Maintainer `siimon` acknowledged `prom-client` failed to initialise counters at 0 as required by `writing_clientlibs.md` and released a fix in `10.0.1`.
  - *Note on OpenTelemetry (C2):* A statement of "inconsistencies and incomplete implementations" in issue #3483 comes from a `CONTRIBUTOR` (`mmanciop`), not a project finding.
- **Stated differences and feature gaps, not described by their authors as drift.**
  - *Glean.js (C1):* Intentional by design (PR #9: "the database module will differ from the glean-core database module"; Glean book), an early timespan payload fix to match the Glean schema, and a `5.1.0` feature lag ("Session sampling is not yet supported by Glean.js, so it is currently ignored.").
  - *Kafka `librdkafka` vs Java (C4):* `librdkafka`'s own docs state stricter idempotent-producer error handling, share-consumer preview differences, and partial vs complete topic regex matching.
  - *gRPC Node.js (C5):* `PACKAGE-COMPARISON.md` marks `Stats/tracing/monitoring` missing in `@grpc/grpc-js` compared to the native add-on.
- **What the projects did about it.** Two patterns appear in the sources:
  1. *Conformance machinery around separate implementations:* written RFC 2119 specifications and compliance matrices (OpenTelemetry C2, Prometheus C3), prototyping API changes in three languages (OpenTelemetry C2), shared code-generation/schema checks (`glean_parser` + JSON schema in Glean.js C1), programmatic compliance suites (`prometheus/compliance` C3, Unleash `client-specification` C8), and pairwise cross-language CI integration tests (Arrow Archery C6, gRPC interop tests C5).
  2. *Replacing native implementations with a shared Rust core:* Mozilla `application-services` (B5; stated reason: duplicate logic across platforms; on mobile, while its strategy document states desktop keeps stable native implementations), Unleash for Ruby/.NET/Java/Python (C8), and Statsig for its Server Core SDKs (C9).
  - *Not a response to drift:* OpenTelemetry's open, unmerged 2026 proposal to test a Python wrapper over its C++ or Rust SDK states performance aims (memory, GIL contention) and that replacing existing SDKs is a non-goal (C2).
  - *No stated reason found:* `libsignal` replaced its earlier Java libraries with a Rust core (A11).

## Comparables that chose otherwise, changes of route, leads that did not hold, and leads not examined

### Comparables that chose otherwise

Relative to binding one shared Rust core:

- **Clients written again in each language, with a stated why:** gRPC C# (`grpc-dotnet`, leaving the C core; C5), and Prisma moving query execution from a native Rust engine to TypeScript while keeping the query compiler in Rust/Wasm (C7).
- **Multi-language clients written again in each language, with stated aims and no stated rationale specifically rejecting a shared core:** OpenTelemetry SDKs (C2; also records members' stated costs of a shared native layer in the 2026 proposal) and Prometheus client libraries (C3). Unleash (C8) began on this route with a stated aim ("follow specific platform and language conventions") before moving four SDKs onto Rust while Node and Go stay native.
- **Clients written again in each language, with no stated rationale found (or commenters' reasons only):** Glean.js (C1), gRPC Node.js (C5), Kafka native clients (`franz-go`, `sarama`, `kafkajs`, C4), Apache Arrow's separate language implementations (C6; Java's ORC and Dataset features bind C++ via JNI), and Temporal's Go and Java SDKs (commenters' reasons only, A9).

Within projects that DO share a Rust core, comparables also diverged on the route to reach it: Polars uses per-language binding crates everywhere (A7); OpenDAL mixes binding crates (Python/Node/Java) with a C ABI (`opendal-c` + `purego` for Go, A8); Temporal mixes binding crates (Python/TypeScript/Ruby) with a C bridge (.NET, A9); `libdatadog` serves Ruby via a C ABI gem, Python via PyO3 + one `-ffi` crate, and PHP by compiling `-ffi` crates from a submodule (A10); `libsignal` uses custom proc-macros emitting JNI, C ABI and `neon` from one definition (A11); `application-services`, Glean and `matrix-rust-sdk` use UniFFI (B5, B6, B8); ICU4X uses Diplomat (B7); Unleash mixes a C ABI (Ruby/.NET/Java), PyO3 (Python) and Wasm (JS beta, C8); Statsig mixes workspace binding crates (PyO3, napi-rs, Rustler) with a C ABI/JNI crate (C9).

### Changes of route found

- **Mozilla `application-services` (B5, B1):** per-application sync/FxA implementations -> shared Rust components with hand-written FFI -> UniFFI (ADR-0000, 2020); iOS Carthage -> Swift packages (ADR-0003, 2021); host async bridges -> Rust UniFFI async (ADR-0010, accepted 2026-10-14; implementation status Unverified).
- **Glean (B6):** hand-written `glean-ffi` (`ffi-support` + `cbindgen`, Python via `cffi`, read at `v44.2.0`) -> UniFFI for Kotlin, Swift and Python with task dispatcher moved into Rust (`v50.0.0`, 2022-05-20); the last C# bindings changes came in `v32.2.0`, and generating a C#-specific metrics API was dropped in `v44.0.0`.
- **ICU4X (B7):** hand-written C API -> Diplomat (PR #900, merged 2021-08-02).
- **UniFFI (B1):** generated hidden mutex for non-`Send + Sync` objects -> requiring `Send + Sync` (ADR-0004, 2021-04-19).
- **`matrix-rust-sdk` (B8):** added JS/WebAssembly generation through UniFFI (PR #5242, merged 2025-06-19) beside separate `wasm-bindgen` crypto bindings.
- **`r-polars` (A7):** changed R binding crate from `extendr` at `v0.22.4` -> `savvy` at `v1.0.0` (the next tag, released 2025-07-21; still `savvy` at `v2.1.0`).
- **OpenDAL Go binding (A8):** cgo-free `purego` + `libffi` over `opendal-c` (proposed 2024, shipped in `v0.59.5`) -> `purego` directly without `libffi` on `main` (PR #8513, merged 2026-11-12, breaking the C ABI); Go binary distribution redesign open (issue #9508, 2026-12-02).
- **Temporal (A9):** earlier SDKs written natively per language -> newer SDKs (Python, TypeScript, .NET, Ruby) share Rust core (`sdk-rust`); 2021 blog planned to port Go onto the core, which had not happened by `v1.52.0` (2026 commenter notes no current plans).
- **`libsignal` (A11):** Rust core with generated bridges replaced the earlier Java libraries `libsignal-protocol-java` and `libsignal-metadata-java`.
- **Unleash (C8):** per-language SDKs against `client-specification` -> shared Rust core (`yggdrasil`) for Ruby, .NET, Java and Python (plus beta JS Wasm), while Node and Go remain native.
- **Statsig (C9):** per-language server SDKs -> thin wrappers over `statsig-server-core` for Node, Python, Elixir, Java, Rust and PHP, with legacy SDKs in maintenance mode.
- **Prisma (C7):** Rust sidecar `binary` (until v3.x) -> in-process Rust Node-API `library` (default through v6) -> TypeScript execution with Rust query compiler compiled to WebAssembly (default in v7); multi-language ORM plan dropped.
- **gRPC C# (C5):** `Grpc.Core` over the C core -> pure-C# `grpc-dotnet` (GA Sept 2019; `Grpc.Core` maintenance announced 2021-05-01, frozen at `2.46.x`).
- **gRPC Node.js (C5):** `grpc` C++ add-on over the C core -> pure-TypeScript `@grpc/grpc-js` (1.0 announced 2020-04-20; add-on deprecated April 2021).
- *Recorded for completeness (not route changes):* Apache Arrow moved Go and Rust to separate repositories and version numbers (C6); Glean.js deprecated its web-extension and Node.js platforms (C1); Glean switched its Python build system to maturin (`v54.0.0`, B6) and added an experimental `glean-sym` Rust API over its UniFFI C FFI (`v67.4.0`, B6); OpenTelemetry has an open, unmerged 2026 proposal for a C++/Rust SDK under Python (C2).

### Leads that did not hold

- **Temporal C bridge for .NET and Ruby (A9):** only .NET uses the C bridge; Ruby uses `magnus`, TypeScript uses `neon`, and `temporalio/sdk-core` was renamed to `temporalio/sdk-rust`.
- **`libdatadog` single C FFI for every consumer (A10):** Ruby uses the C ABI gem, PHP compiles `-ffi` crates from a submodule, and Python uses PyO3 against Rust crates (one with a `pyo3` feature) plus one `-ffi` crate.
- **OpenDAL Go on `purego` + `libffi` (A8):** true at `v0.59.5`, stale on `main` where `libffi` is gone (PR #8513).
- **Go docs calling cgo "costly" and shipping static libraries (A4, A8):** Go's docs read state the cross-compile default and Go 1.26's ~30% call overhead cut, not "costly"; OpenDAL loads a shared library at run time.
- **`napi-rs` catching panics by default (A2):** false; `#[napi(catch_unwind)]` is opt-in.
- **Rust `unsafe_code` lint docs settling `#[unsafe(no_mangle)]` and `extern "C" fn` (A6):** the lint listing does not settle either; RFC 3325 and the 1.99.1 compiler source settle the attribute case. The plain `extern "C" fn` case rests on reading source, and the macro case stays Unverified.
- **PyO3 guide stating `#[pyclass]` defining-crate rule (A1):** held only via a maintainer's issue comment citing the orphan rule; the guide states the orphan rule only for foreign error types.
- **`matrix-rust-sdk` keeping UniFFI annotations only in the FFI crate (B8):** partly false; `matrix-sdk` itself carries a `uniffi` feature, `setup_scaffolding!()`, and `uniffi::Record` derives. Its own docs also disagree on `wasm-bindgen` vs UniFFI for crypto.
- **ICU4X npm/Dart publication (B7):** `ffi/README.md` says not published, while `ffi/capi/README.md` links npm/pub.dev and both registries serve `2.4.0` (manifests in tree read `2.3.2`).
- **OpenTelemetry "declined" a shared core (C2):** false; a shared C++/Rust SDK under Python is an active open 2026 proposal (issue #3483, PR #3744).
- **gRPC Node.js, Kafka native clients, Arrow native implementations, Glean.js stated whys (C1, C4, C5, C6):** no author-stated why found in the sources read (for gRPC, only C# had a stated why).
- **Prisma "Rust-free" rewrite (C7):** partly false; the query compiler is still Rust compiled to WebAssembly (`prisma/orm`).
- **Unleash Go on `yggdrasil` and Python on C FFI (C8):** false; Go (`v6.5.1`) does not use `yggdrasil` (marked unsupported), Python uses PyO3, and bindings moved to `Unleash/yggdrasil-bindings`.
- **Glean.js web extensions active (C1):** web extensions and Node.js are deprecated platforms that "will be supported again in the future", usable at `2.0.5` or earlier (`platforms.md`).

### Leads not examined

- **Local daemon / sidecar comparables** (DogStatsD / Datadog Agent, OpenTelemetry Collector, Dapr): not examined for budget; Prisma's former `binary` engine (C7) is the only sidecar case recorded, and `libdatadog`'s sidecar crates (A10) were not read.
- **Refused hosts:** `blog.mozilla.org` returned HTTP 403 (blocking the two 2020 Glean.js posts and `twig-leveraging-rust`, with two retries refused before running; one 2020-10-21 post in B6 was read from a Wayback copy with maintainer approval); Mozilla Bugzilla REST returned a refusal message and was not retried.
- **Optional tools and adopters skipped for budget:** `neon` (manifest mentions only), `magnus` (`https://github.com/matsadler/magnus/blob/0.9.4/README.md`, `unsafe` statement only: "Magnus itself contains a large amount of code marked with the `unsafe` keyword", while "users of Magnus should be able to do most things without needing to use `unsafe`", and one safety rule "users of Magnus must maintain this rule manually"), `cxx`, `Interoptopus`, Automerge, Delta kernel, DuckDB, Bitwarden, Sentry, protobuf `upb`, PyIceberg.
- **Unread within surveyed projects:** Go blog/wiki; Signal and Datadog blogs; Datadog .NET/Java/Node/Go tracers; Temporal SDK packaging; Apache Kafka Java client docs; `opentelemetry-php-distro`; Statsig .NET/Go/C++ bindings; `matrix-rust-sdk-crypto-wasm` and `-nodejs`; `wasmtime-py`, `jco`, `wasmtime-rb` docs; `fnordig.de` 2022 talk PDF; OpenDAL Discussion #8512; `r-polars` issue #1152 comments (35; not read).

## Fit, route by route

This section weighs each route from "Routes at a glance" against the constraints of this client, in the same order and on the same terms. The order of routes is not a preference or ranking. Every route faces the same five differences recorded in the ticket and repository:

1. **In-process library:** embedded inside the host application's process (`docs/decisions/0004-lint-policy.md`; ephemeral Kubernetes pods such as GKE and DuckDB local storage are recorded in `CONTEXT.md` as **leanings, not decisions**, while push collection was decided on 2026-12-01 in ticket 20 with its format still open question 15).
2. **A write that never fails and never blocks:** `NeverFailsNeverBlocks` in `docs/specs/transect-client.allium` (opening a handle, closing one and writing never fail and never block, and a write returns nothing).
3. **One behaviour for Rust and Python, not extended to a third language:** `CONTEXT.md`'s standing guidance and `docs/specs/transect-client.allium`'s "Scope" name Rust and Python only; whether a third language must share one behaviour is undecided.
4. **One version for every crate:** decision 0006 (`docs/decisions/0006-single-version.md`: every member crate and the wheel share one version, and a packaging-only fix to the wheel is still a new version for every crate).
5. **Unsafe code forbidden in every crate:** decision 0004 (`docs/decisions/0004-lint-policy.md`: `unsafe_code = "forbid"` in every crate including `crates/transectpy`, and the panic family rejected outside tests).

Under `CONTEXT.md` ("Citing a comparable"), a comparable **justifies** a choice only when its own authors stated the reason AND that stated reason itself fits this client without resting on an Inferred step; otherwise it **informs**. Because this ticket proposes no route, names no next language, and leaves open whether a third language shares one behaviour or one version, **every route's fit verdict below is `informs`**, never `justifies`.

### 1. Binding crate per language (the sibling crate decision 0003 foresees)

**Verdict: informs.** Stated reasons from Temporal (avoid duplicating complex logic while staying in-process and idiomatic, A9), Statsig (decouple dev headcount from the number of supported languages, after copying evaluation logic into 10 repos, C9), Prisma (leaving native Node-API binaries over skillset barriers, per-OS/OpenSSL packaging, serverless/edge compatibility, and JS–Rust boundary overhead, C7), and Polars (`r-polars` rewriting from `extendr` to `savvy` to reduce boilerplate and track `py-polars`, A7) each inform different sides of this route. None justifies it here because the next host language is unnamed, some languages lack mature Rust binding crates (Statsig C9), and, where the dependency path was recorded, each binding depends on the core crates directly (A7, A8, A9; `libdd-ffe` carries PyO3 code itself, A10), while that path is Unverified for C9, A11 and C8's Python module and a path through a separate Rust-client crate was not searched for; what decision 0003's extra crate boundary changes for a binding is **Inferred**.

- **In-process library.** Matches the in-process model of every surveyed binding-crate adopter (PyO3 A1, napi-rs A2, jni A3, Temporal A9, Statsig C9, Prisma v3–v6 C7). Prisma states two separate constraints (C7): a binary for each operating system and OpenSSL library version, and JavaScript, serverless and edge runtimes that are not always compatible with large Rust binaries. Decision 0007 names none of the runtimes in the second. The first is a per-target binary matrix, which decision 0007's six Linux (glibc/musl) and macOS targets already form (**Inferred**); whether an OpenSSL-version dimension would arise for this client depends on what the core links, which is undecided. Kubernetes pods are a leaning (`CONTEXT.md`). Packaging needs a native extension per target in each language's registry (decision 0007's six targets): `abi3` wheels do not load on free-threaded CPython, which needs `abi3t` or `cp314t` (A1); `napi-rs` multi-platform npm publishes are not atomic (A2); Statsig's authors note "a lot of issues with language-specific package managers too" (C9).
- **Write that never fails and never blocks.** Boundary overhead and panic semantics vary by binding tool: PyO3 catches panics into `PanicException` (a `BaseException`, A1), `jni` catches inside `with_env` unless disabled (A3), and `napi-rs` does NOT catch panics by default so an uncaught synchronous panic can terminate the process without `#[napi(catch_unwind)]` (A2). A panic that PyO3 turns into `PanicException` (A1), or `napi-rs` into a `GenericFailure` error (A2), still reaches the host as a raised error, which `NeverFailsNeverBlocks` does not allow a write to do (**Inferred** from A1, A2 and the specification). Both Prisma (C7) and Statsig (C9) reported measurable JS–Rust boundary latency. Threading rules also vary by host runtime (CPython thread attachment and `Send + Sync` default with `unsendable` panic opt-out, A1; Node-API `ThreadsafeFunction` and Tokio runtime SPI, A2; JVM thread attachment, A3). How a given binding crate interacts with a non-blocking, non-failing write path is therefore tool-specific and requires measurement (see "Follow-ups only a measurement could settle", items 3, 4, 6 and 7).
- **One behaviour for Rust and Python (third language undecided).** Keeps core logic in one Rust codebase, while each host language maintains its own translation crate and wrapper API (A1, A7, A9). Divergent binding-crate structure still creates maintenance lag (as `r-polars` reported against `py-polars`, A7). If the maintainer extends "one behaviour" to a third language, translation fidelity remains a per-language maintenance duty (**Inferred** from A7, A9, C9); if not, each sibling crate can still share the core without enforcing identical surface idioms. Where a binding exposes a type defined in another crate, a PyO3 maintainer states that the `#[pyclass]` must sit in the defining crate, or that the binding defines newtypes and forwards to it (issue #5719, A1); UniFFI likewise asks for mirrored remote types (B1). What decision 0003's direction would ask of a binding above `transect` is not known, because what that binding would expose is undecided (see "Decision 0003" below).
- **One version for every crate.** Every multi-language binding-crate adopter surveyed with verified foreign-package versions decouples versions across languages (Polars A7, OpenDAL A8, Temporal A9, `libdatadog` A10); Statsig shares one Rust workspace version with foreign packages Unverified (C9), and `libsignal` (custom proc-macro bridge, A11) shares one `0.x` version across workspace and npm with no stability promise. Decision 0006 names the workspace crates and the wheel, and makes a packaging-only fix to the wheel a new version for every crate; it names no package for another language. `napi-rs`'s recovery procedure for a partial publication republishes the unchanged artefacts and says not to bump the version first (A2); reading such a retry as no change under decision 0006 is **Inferred**, since the decision names no retry. Whether a packaging-only fix to another language's package would be a new version for every crate is not settled by decision 0006's text (**Inferred** from A2 and decision 0006).
- **Unsafe code forbidden in every crate.** The repository shows only PyO3's `#[pymodule]` compiling under `unsafe_code = "forbid"` at PyO3 0.30.1 (What the repository says today). PyO3's macros emit `unsafe` into the user's crate and its own `forbid_unsafe.rs` test does not claim to cover every emitted `unsafe` (A1); hand-written `jni` `#[unsafe(no_mangle)]` exports are rejected under `forbid(unsafe_code)` (A3, A6 case 1); and macro-emitted `unsafe` in PyO3 (`#[pyclass]`/`#[pyfunction]`), `napi-rs`, `jni` `native_method!`, and `libsignal`-style macros is Unverified under `forbid(unsafe_code)` (A1, A2, A6 case 3). Meeting decision 0004 across a third language's binding crate therefore cannot be assumed without measurement (see "Follow-ups only a measurement could settle", items 1 and 2).

### 2. C ABI called through each language's FFI

**Verdict: informs.** Stated reasons from Confluent (implement complex protocol details once in `librdkafka`, C4), `libdatadog` RFC 0001 (avoid duplicated Rust runtimes across features, A10), Unleash (eliminate drift across 30+ SDKs, C8), OpenDAL (cgo-free Go via `purego` and dropping `libffi`, A8), JEP 454 (avoid JNI's multi-toolchain artifacts via Java FFM, A3), and gRPC C# (leaving the C core due to build, debugging, multi-platform and contribution burden, C5) inform both the reach and the maintenance cost of a C ABI. None justifies this route here: several comparables (Confluent C4, gRPC C5, OpenDAL A8) serve network/storage protocols or pre-existing C ecosystems, and a hand-written C ABI directly encounters decision 0004's `unsafe_code = "forbid"` ban (A6 case 1).

- **In-process library.** Runs inside the host process in every adopter read (Confluent C4, Temporal .NET A9, `libdatadog` Ruby A10, Unleash Ruby/.NET/Java C8, OpenDAL Go A8). Packaging still requires building and shipping per-target native libraries (decision 0007's six Linux/macOS targets); Go native distribution is an open redesign in OpenDAL under an ASF rule against binaries in source form (issues #4848 and #9508, A8), Confluent's Go client requires `CGO_ENABLED` not `0` (C4), and Temporal commenters cited poor native compilation and shared-library distribution in Go and Java (A9).
- **Write that never fails and never blocks.** Since Rust 1.81.0, an uncaught panic reaching `extern "C"` under `panic=unwind` aborts the host process with unspecified destructor execution, and native unwinding into Rust is UB (A6). Preserving `NeverFailsNeverBlocks` over a C ABI requires catching panics before the boundary and not reporting them to the caller as a failure (**Inferred** from A6 and the specification). None of the adopters read is recorded as suppressing a caught panic: `libdatadog` turns one into an error result, under wrapping rules that only warn (A10); `libsignal` reports panics "to apps as recoverable errors" (A11); and `yggdrasilffi` has a `catch_unwind` helper whose result on a panic was not read (C8). `libdatadog` also prevents panics by lint, as decision 0004 does (A10). On Go, `cgo` transitions through `entersyscall`/`exitsyscall` and may block returning until `$GOMAXPROCS` permits execution (A4); `purego` avoids cgo but does not support struct-by-value on Tier 2 architectures (A4). On Java FFM, confined arenas are single-threaded (A3).
- **One behaviour for Rust and Python (third language undecided).** One C ABI can serve many host languages, but each host language still maintains a hand-written wrapper. Glean's authors left hand-written `glean-ffi` + `cbindgen` + per-language wrappers because every metric change touched every binding and bindings held duplicated state (B6), and Diplomat's design doc states hand-written wrappers over `cbindgen` headers can drift out of sync and cause segfaults or link errors (B2).
- **One version for every crate.** Surveyed C ABI adopters predominantly decouple versions (`libdatadog` release branches A10, `yggdrasil-bindings` "intentionally cleaved" C8, OpenDAL A8, Confluent JS mapping table C4; Confluent Python/Go/.NET track `librdkafka` major.minor with own patches, C4). Moreover, changing C signatures breaks ABI compatibility for all consumers at once (OpenDAL PR #8513, A8; OTel issue #3483 member comment on cross-SIG ABI coordination, C2). Keeping one version across core, C ABI and every host package under decision 0006 would tie every wrapper fix to a core release (**Inferred** from decision 0006 and C8).
- **Unsafe code forbidden in every crate.** Under Rust edition 2024 and pinned Rust 1.99.1, hand-written `#[unsafe(no_mangle)]` or `#[unsafe(export_name)]` is rejected by `forbid(unsafe_code)` (RFC 3325 and `rustc_attr_parsing/src/safety.rs`, A6 case 1), and dereferencing raw pointers or reconstructing slices from pointer+length (`cbindgen` A5) requires `unsafe`. A hand-written C ABI crate in this workspace therefore cannot compile under decision 0004's current workspace-wide `unsafe_code = "forbid"` without either reopening decision 0004 for that crate or establishing an alternative export mechanism (**Inferred** from A5, A6 and decision 0004).

### 3. Bindings generator from one description (UniFFI, Diplomat, custom proc-macro bridge)

**Verdict: informs.** Stated reasons from Mozilla `application-services` / UniFFI ADR-0000 (eliminating tedious, error-prone hand-written FFI and wrappers, B1, B5), Glean (defining metric APIs once and moving logic/state into Rust, B6), and Diplomat's design doc (preventing `cbindgen` + manual wrapper drift and segfaults, B2) closely address multi-language maintenance, while UniFFI ADR-0000 and Glean PR #2056 also state costs (lowest-common-denominator APIs, pre-1.0 churn, 7-month migration, no built-in packaging, B1, B6). None justifies this route here: the supported in-tree languages differ by generator (UniFFI: Kotlin, Swift, Python, Ruby; Diplomat: C, C++, Dart, JS/TS, .NET, Kotlin, Python), this client has no named third language, and `forbid(unsafe_code)` compatibility is Unverified for both UniFFI and Diplomat (B1, B2, A6 case 3).

- **In-process library.** All surveyed generator adopters run in-process (`application-services` B5, Glean B6, ICU4X B7, `matrix-rust-sdk` B8, `libsignal` A11). Packaging remains the adopter's responsibility: UniFFI provides no packaging solution (B1), and adopters build multi-artefact pipelines (AARs, XCFrameworks, maturin `py3-none` wheels, separate distribution repos, B5, B6, B8).
- **Write that never fails and never blocks.** Glean — itself an in-process telemetry SDK that records misuse rather than raising — runs UniFFI over a global dispatcher thread (bounded at `10^6` pre-init, unbounded after init; `launch` returns nothing, B6). UniFFI catches panics via `catch_unwind` unless `panic=abort` and treats a caught panic as an unexpected error, for which the foreign bindings throw an internal exception (B1); a caught panic therefore still reaches the host as a raised error, which `NeverFailsNeverBlocks` does not allow a write to do (**Inferred** from B1 and the specification). UniFFI also serializes structured data through byte buffers, and requires `Send + Sync` objects behind `Arc` (B1); Diplomat's boundary panic behaviour is Unverified (ICU4X denies panic/unwrap/expect/indexing lints in `icu_capi`), and Diplomat documents an open aliasing/thread-safety hazard on mutation (B2, B7). `application-services` found sync/blocking UniFFI calls caused iOS issues (ADR-0010, B5). Whether serialization overhead or `Arc`/handle indirection fits a non-blocking hot write path requires measurement (see "Follow-ups only a measurement could settle", item 3).
- **One behaviour for Rust and Python (third language undecided).** Generating bindings from one UDL, proc-macro set, or `#[diplomat::bridge]` module keeps signatures aligned across generated languages (B1, B2, B6), though adopters still write idiomatic wrappers above generated `glean_*` calls (B6) and UniFFI notes "lowest-common-denominator" limits (B1). Notably, Glean and `matrix-rust-sdk` placed UDL or `uniffi` derives inside their core/SDK crates (`glean-core` B6, `matrix-sdk` B8) rather than mirroring remote types across a crate boundary (UniFFI's orphan-rule requirement, B1), whereas ICU4X keeps Diplomat in a separate `icu_capi` bridge crate with opaque pointers (B2, B7).
- **One version for every crate.** Adopters split: Glean stamps one version across `glean-core`, `glean`, Python wheel and Android (keeping `glean-bundle` unpublished at a fixed version, B6), `application-services` uses one non-semver train version (B5), `libsignal` shares one `0.x` version (A11), while `matrix-rust-sdk` releases Kotlin and Swift on independent date-like tags (B8) and ICU4X's tagged tree showed version lag in npm/Dart manifests (B7). Pre-1.0 tool churn also applies: UniFFI requires SemVer-compatible versions across crates in an application (B1), and `matrix-rust-sdk` had to disable UniFFI checksums and pin a patched UniFFI for 32-bit ARM Android (B8). Decision 0006 names the workspace crates and the wheel; it names no generated package.
- **Unsafe code forbidden in every crate.** Both UniFFI and Diplomat emit `extern "C"` Rust code compiled inside the adopter's crate (B1, B2), UniFFI's design principles state generated Rust may use `unsafe`, and PR #2447 updated UniFFI's templates to `#[unsafe(no_mangle)]` for edition 2024 (B1). Whether UniFFI or Diplomat generated scaffolding compiles under `unsafe_code = "forbid"` at Rust 1.99.1 is Unverified (B1, B2, A6 case 3) and requires measurement (see "Follow-ups only a measurement could settle", item 2).

### 4. Core compiled to WebAssembly (`wasm-bindgen`, Component Model / WIT, Wasm backends)

**Verdict: informs.** Stated reasons from Prisma (eliminating per-OS/OpenSSL binaries for JS serverless/edge runtimes by shipping a Wasm query compiler, C7) and the Component Model (language neutrality and fine-grained sandboxing, B4) show where WebAssembly eliminates native binary matrices, while UniFFI ADR-0000 (B1) and Unleash (C8) stated reasons they rejected Wasm (JS-only tooling / mobile runtime maturity in 2020; Wasm engine overhead in 2024). None justifies this route here: `wasm-bindgen` serves JavaScript only (B3), the Component Model remains in WASI Developer Preview with no surveyed host-language client adopter (B4), and Wasm's sandboxed I/O and threading limits diverge sharply from a local-database in-process client.

- **In-process library.** Runs inside the host's JS engine (`wasm-bindgen` B3, Prisma C7, Unleash beta C8, ICU4X B7, `matrix-rust-sdk` B8) or an embedded Wasm runtime in non-JS hosts (`wasmtime-py`, `wasmtime-rb`, B4). However, `wasm32-unknown-unknown` returns errors for `std::fs` and `std::net` (B3), and Component Model guests reach files and storage only through host-granted WASI handles (B4). Because this client writes local databases and pushes hand-overs (`CONTEXT.md`, ticket 20), running the core inside a Wasm sandbox would constrain filesystem, storage-engine (e.g., DuckDB, a leaning) and network access (**Inferred** from B3, B4 and `CONTEXT.md`).
- **Write that never fails and never blocks.** `wasm-bindgen` aborts and leaks resources on Rust panics unless built on nightly Rust with `-Zbuild-std`, and runs futures single-threaded on the JS microtask queue (threads also require nightly `-Zbuild-std`, B3). Component Model exports are single-threaded by default (cooperative threads are planned for later WASI previews) and guest panic behaviour is Unverified (B4). Unleash's author judged running a Wasm engine in user code to carry too much overhead (C8). Whether a background writer thread and non-blocking write path can work cleanly across a Wasm boundary requires measurement (see "Follow-ups only a measurement could settle", item 7).
- **One behaviour for Rust and Python (third language undecided).** The Component Model states language neutrality as a goal (B4); that one `.wasm` component would therefore serve every host that embeds a Wasm runtime is **Inferred**, and each host still needs its own runtime (`wasmtime-py`, `wasmtime-rb`, `jco`; B4), whose effect on keeping one behaviour was not read (Unverified); in practice, every surveyed adopter using Wasm uses it only for JavaScript/TypeScript while using native bindings for other languages (ICU4X B7, `matrix-rust-sdk` B8, Unleash C8), and Prisma uses it for TypeScript only (C7).
- **One version for every crate.** `wasm-bindgen`'s CLI requires an exact bindgen schema-version match with the crate (B3), and `wit-bindgen` 0.x publishes possibly-API-breaking changes under WASI Developer Previews (B4). Prisma pins `@prisma/engines-version` separately from `@prisma/client` (C7). Decision 0006 names the workspace crates and the wheel; it names no `.wasm` package.
- **Unsafe code forbidden in every crate.** Where `wasm-bindgen` and `wit-bindgen` macros emit `unsafe` and whether they compile under `unsafe_code = "forbid"` at Rust 1.99.1 is Unverified (B3, B4, A6 case 3) and requires measurement (see "Follow-ups only a measurement could settle", item 2).

### 5. Local sidecar or daemon process

**Verdict: informs (thin evidence).** Dedicated daemon/sidecar comparables (DogStatsD/Datadog Agent, OpenTelemetry Collector, Dapr) were not examined for budget, and `libdatadog`'s sidecar crates were not read (A10, Leads not examined). Temporal's author considered running the core as another process over IPC and judged that "those options probably fail our ease-of-use goal", tied in the same post to deploying one binary rather than the core separately (A9); Temporal did not build that route, so this is a stated rejection, not an implemented comparable. The only implemented sidecar recorded is Prisma's former `binary` engine, which Prisma's v6 docs moved away from in favour of an in-process Node-API library specifically because the library "reduces the communication overhead", before leaving native Rust binaries altogether over per-OS/OpenSSL packaging and edge compatibility (C7). Both inform only, on ease of deployment, IPC overhead and binary packaging; neither justifies adopting or rejecting a sidecar.

- **In-process library.** Directly diverges from the repository's current in-application library posture (`AGENTS.md`, decision 0004): a sidecar moves the core into a separate process alongside the host application, introducing process lifecycle, IPC and deployment concerns (and on Kubernetes — a leaning in `CONTEXT.md` — sidecar container management, **Inferred**).
- **Write that never fails and never blocks.** IPC overhead was Prisma's stated reason for moving from sidecar `binary` to in-process `library` (C7). How a thin client talking to a local daemon preserves non-blocking, non-failing writes when the daemon is slow, full or absent was not examined here (Unverified).
- **One behaviour for Rust and Python (third language undecided).** Moving core logic into a separate process would share the core across languages over an IPC protocol (**Inferred**), while leaving thin IPC client libraries to maintain in each language (Unverified).
- **One version for every crate.** Separate client and daemon processes introduce version skew between host clients and the sidecar binary unless tightly co-packaged (**Inferred**; Prisma pinned `@prisma/engines-version` separately from `@prisma/client`, C7).
- **Unsafe code forbidden in every crate.** Process isolation keeps Rust `unsafe` and panics out of the host process (**Inferred** from separate-process execution, C7), and the sidecar binary itself needs no FFI export symbols (`#[unsafe(no_mangle)]`), though its IPC protocol and Rust crates would still live under decision 0004's workspace lints if kept in this workspace (**Inferred**).

### 6. Thin client written again in each language without the core

**Verdict: informs.** Stated reasons from gRPC C# (diminishing value of a native dependency against high build, debug, maintenance, contribution and multi-platform costs, C5) and Prisma (eliminating Rust+TypeScript skillset barriers, per-OS/OpenSSL binaries, serverless/edge limits and boundary overhead, C7), alongside OpenTelemetry/Prometheus aims for idiomatic per-language libraries (C2, C3) and OTel members' warnings on shared-library SIG burden and cross-SIG ABI coordination (C2), inform the benefits of native per-language clients. Equally, Unleash (C8), Statsig (C9) and Mozilla `application-services` (B5) stated why they moved away from per-language reimplementations (drift on edge cases, duplicate logic, awful cross-SDK coordination, headcount scaling with language count). None justifies this route here: unlike every surveyed thin-client project (C1–C6, C8), this repository currently has no published on-disk or wire format to target (`PrivateOnDiskForm` and open question 15).

- **In-process library.** Runs natively in-process in each host language with no native binaries to ship (verified native-free for Glean.js C1, `@grpc/grpc-js` C5, `kafkajs` and `franz-go` C4; C6 Arrow Java mixes in JNI for ORC/Datasets; Prometheus C3 packaging unread). Also avoids the C/Rust build and multi-platform packaging matrix of decision 0007 for any added language.
- **Write that never fails and never blocks.** Uses each host language's native concurrency and error handling directly (e.g., Glean.js catches all errors synchronously on websites, C1; OTel requires no unhandled runtime exceptions and non-blocking defaults, C2; Prometheus requires client libraries to be thread safe ("MUST") and says metrics "SHOULD avoid blocking" when updated, which is weaker than a write that never blocks, C3), with no FFI panic abort or FFI serialization crossing. Conversely, host runtime limits apply directly — OpenTelemetry's 2026 Python proposal cites Python GIL contention and memory allocations in the pure-Python SDK as its reason to prototype a native C++/Rust SDK (C2).
- **One behaviour for Rust and Python (third language undecided).** This route trades shared code for a written specification plus conformance tests (OTel C2, Prometheus C3, Arrow C6, gRPC C5, Unleash C8, Glean.js C1); Unleash stated that its SDKs drifted apart despite a shared specification (C8), and Statsig that copied evaluation logic meant "fighting version drift" (C9). For this repository, decision 0003 already chose one shared Rust core for Rust and Python; whether a third language must match that behaviour is undecided, and without a published on-disk or wire format (`PrivateOnDiskForm`, open question 15) a thin client currently has no stable external contract to write against.
- **One version for every crate.** Every surveyed native-per-language project versions each language library independently (OTel C2, Prometheus C3, gRPC C5, Arrow C6, Glean.js C1), tracking a format or specification version separately rather than sharing one crate version as decision 0006 does.
- **Unsafe code forbidden in every crate.** Eliminates the Rust FFI boundary altogether for the added language, so decision 0004's `unsafe_code = "forbid"` does not meet any FFI export in that language's client.

## Follow-ups only a measurement could settle

Each item below is a question raised by the findings that primary documentation does not settle and only a measurement or compile probe could answer. None is measured here, and no probe is built.

1. **PyO3 macros beyond `#[pymodule]` under `unsafe_code = "forbid"` (A1, What the repository says today).**
   - *What would be measured:* Whether `#[pyclass]` (including `get_all` and `#[pymethods]`), `#[pyfunction]`, and error conversions compile with zero `unsafe_code` diagnostics under the workspace's `unsafe_code = "forbid"` and pedantic clippy tables.
   - *On what data:* A minimal throwaway crate compiling against pinned Rust `1.99.1`, edition `2024`, and `Cargo.lock`'s `pyo3` `0.30.1` (`abi3-py311`), exporting one handle struct, one write function, and one error enum.
2. **Macro-emitted `unsafe` and export attributes in other routes under `unsafe_code = "forbid"` (A2, A3, A6 case 3, B1, B2, B3, B4).**
   - *What would be measured:* Whether each candidate tool's generated code compiles under `[lints.rust] unsafe_code = "forbid"` and the workspace's pedantic clippy tables (or which exact lint diagnostics fire, distinguishing emitted `unsafe` blocks from emitted `#[unsafe(no_mangle)]` / `#[unsafe(export_name)]`).
   - *On what data:* Minimal throwaway crates at Rust `1.99.1` (edition `2024`) exercising `napi-rs` (`#[napi]`), `jni` (`native_method!`), UniFFI (proc-macros and `include_scaffolding!`), Diplomat (`#[diplomat::bridge]`), `wasm-bindgen` (`#[wasm_bindgen]`), and `wit-bindgen` (`export!`).
3. **Per-write boundary latency and allocation overhead across routes (A1, A2, A3, A4, B1, B2, B3, B4, C7, C9).**
   - *What would be measured:* p50, p99 and p99.9 call latency, CPU time and host/Rust heap allocations per write call under single-threaded and multi-threaded contention.
   - *On what data:* Synthetic write workloads modelled on `CONTEXT.md`'s worked examples (mixed text, integer and optional float columns, optional tenant string, small and large row batches) across candidate routes (PyO3, napi-rs, C ABI via cgo/`purego`/Java FFM/`ctypes`, UniFFI, Diplomat, Wasm/Wasmtime, and a pure host-language baseline).
4. **Panic survival and resource cleanup across FFI boundaries (A1, A2, A3, A6, B1, B2, B3, B4).**
   - *What would be measured:* Whether a controlled Rust panic under `panic=unwind` (and under `panic=abort`) surfaces as a catchable host error, terminates the host process, or leaks resources, and whether detached background-thread panics differ from synchronous call panics.
   - *On what data:* Controlled panic triggers in test builds of each route (especially `napi-rs` with and without `#[napi(catch_unwind)]`, Diplomat, `wit-bindgen` Rust guests, and `extern "C"` with and without `catch_unwind`).
5. **Packaging matrix, binary size and container-image compatibility on decision 0007's six targets (A1, A2, A8, B5, B6, C4, C7).**
   - *What would be measured:* Compiled artefact size, CI build duration, install-time reliability offline/in private networks, and dynamic-loader / libc compatibility (including `abi3` vs `cp314t`/`abi3t` on free-threaded CPython).
   - *On what data:* Release builds across Linux glibc/musl (`x86_64`, `aarch64`) and macOS (`x86_64`, `arm64`) tested in clean Debian-slim, Alpine (musl) and distroless container images (citing `CONTEXT.md`'s Kubernetes pod leaning as a leaning).
6. **Host concurrency interaction: free-threaded CPython, Python `async`, and Go `cgo` vs `purego` (A1, A4, A8, C2).**
   - *What would be measured:* Throughput, tail latency and thread/goroutine scheduler contention under concurrent writers — specifically GIL vs free-threaded CPython (`3.14t`/`3.15t`) and interpreter detachment in PyO3 `async fn`, and Go `cgo` (`entersyscall`/`exitsyscall`) vs `purego` on Go 1.26+/1.27+ across Linux/macOS `amd64`/`arm64`.
   - *On what data:* Multi-threaded Python and multi-goroutine Go benchmark harnesses issuing concurrent non-blocking writes into a bounded in-memory queue.
7. **A background writer thread beside a write that does not wait, by host runtime (A2, A3, B1, B3, B4).**
   - *What would be measured:* Whether a thread the core starts keeps draining a bounded queue while host calls to write return without waiting on it, and what each host runtime requires for that thread to run at all, to attach to the host, or to call back into it.
   - *On what data:* The synthetic writes of item 3, through `wasm-bindgen` on `wasm32-unknown-unknown` (stable, and nightly with `-Zbuild-std` threads), a Component Model guest under Wasmtime, `napi-rs` with and without `ThreadsafeFunction`, `jni` with `attach_current_thread`, and UniFFI with a foreign executor.

## What the findings bear on for repository decisions and the brief

This section reports what the findings bear on for existing decisions and open text in the repository. It reopens no decision, resolves no open question, recommends no route, names no next language and proposes no interface.

### Decision 0003: three crates, one direction

`docs/decisions/0003-crate-layering.md` states: "the core knows nothing of its clients, and the binding reaches the core only through the Rust client, so Rust and Python hosts see the same API. PyO3 is a dependency of the binding crate alone." Under "What would reopen this", it names: "A third host language, which would add a sibling of `transectpy` rather than change the direction."

What the findings bear on:

- **More than one route exists for a third language.** Surveyed multi-language projects with a Rust core do not all add a uniform sibling binding crate per language; many mix routes across languages (for example, binding crates for Python/Node/Ruby alongside a C ABI for .NET or Go in Temporal A9, OpenDAL A8, `libdatadog` A10, Unleash C8 and Statsig C9; or a single generator in Glean B6, `application-services` B5, ICU4X B7 and `matrix-rust-sdk` B8).
- **Orphan rules and dependency direction.** No surveyed adopter's binding was recorded as reaching its core through a separate Rust-client crate, and none was searched for ("What each route asks of the core"); Polars, OpenDAL and Temporal depend on the core crates directly (A7, A8, A9). Three adopters carry binding code inside a core or SDK crate: `glean-core` holds `glean.udl` and its scaffolding (B6), `matrix-sdk` has a `uniffi` feature (B8), and `libdd-ffe` has a `pyo3` feature (A10). Decision 0003 rules that layout out: the core knows nothing of its clients, and PyO3 is a dependency of the binding crate alone. B8 records a search that found no stated reason for the placement; the searches B6 and A10 record were for other questions (Glean's move to UniFFI; a C ABI rather than native code per tracer), so the sections record no stated reason for the placement in either. That the placement avoids PyO3's newtypes for foreign types (A1) or UniFFI's mirrored remote types (B1) is **Inferred**. Those requirements apply where a binding exposes a type defined in another crate. The binding crate today exposes one attribute, `__version__`, with no `#[pyclass]` and no newtype ("What the repository says today"). What a binding above `transect` would expose is undecided, so the wrapping that decision 0003's direction would ask of it is not known.
- **Boundary constraints vs core design.** Every non-rewrite route places stated constraints on the crate carrying the export machinery (no lifetimes/generics and `Send + Sync` default in PyO3 A1; `#[repr(C)]`/opaque pointers and no generics/wide pointers in `cbindgen` A5; `Send + Sync` behind `Arc`, no borrowed returns and enum/interface errors in UniFFI B1; allowed/opaque types and return-only `Box<T>` in Diplomat B2; WIT declarations in the Component Model B4). How far those constraints stop at a translation crate versus reaching `transect` or `libtransect` depends on the chosen route and wrapper strategy.

Decision 0003 is not reopened here.

### Decision 0006: one version

`docs/decisions/0006-single-version.md` binds every workspace crate and the Python wheel to one version ("A packaging-only fix to the wheel is still a new version for every crate"), and under "What would reopen this" names: "A crate with an independent consumer and release rhythm, such as a core used by another product."

What the findings bear on:

- **Shared vs decoupled rhythms across languages.** Only a minority of surveyed multi-language Rust-core projects stamp one version across core and language packages (Glean B6, with unpublished `glean-bundle` fixed; `libsignal` A11 with a `0.x` no-stability policy; `application-services` B5 non-semver Firefox train). Most version their bindings apart from the core (OpenDAL A8, Polars A7, Temporal A9, `libdatadog` A10, `matrix-rust-sdk` B8, Unleash C8). Two state why: OpenDAL, so that bindings "follow their own release cycles and compatibility requirements" (A8), and Unleash, so that binding versions can "evolve without needing a binary version increment" (C8). For the other four, the sections record the arrangement without a stated reason.
- **Multi-registry release friction.** Adding another host language introduces its own registry rules — such as `napi-rs`'s non-atomic multi-package npm publishes (A2) or separate binary release pipelines (OpenDAL Go A8, `yggdrasil-bindings` C8, `matrix-rust-sdk` B8). Decision 0006 makes a packaging-only fix to the wheel a new version for every crate and names no package for another language; reading a retry that republishes unchanged artefacts, as `napi-rs` prescribes (A2), as no change under decision 0006 is **Inferred**; the decision names no retry. Whether a packaging-only fix to another language's package would be one is not settled by decision 0006's text.
- **Tooling version coupling.** If a generator or Wasm tool is used, its own compatibility rules enter the release matrix (UniFFI's Cargo SemVer compatibility across crates in an application, B1; `wasm-bindgen`'s exact CLI/crate schema match, B3).

Decision 0006 is not reopened here.

### Decision 0004: unsafe code forbidden and panic policy

`docs/decisions/0004-lint-policy.md` forbids `unsafe_code` in every crate (including `crates/transectpy`) and rejects panic-family constructs outside tests.

What the findings bear on:

- **Hand-written export attributes conflict with `forbid(unsafe_code)`.** Under edition 2024 and Rust 1.99.1, hand-written `#[unsafe(no_mangle)]` and `#[unsafe(export_name)]` are rejected by `forbid(unsafe_code)` (RFC 3325 and `rustc_attr_parsing/src/safety.rs`, A6 case 1). A hand-written C ABI crate or hand-written `jni` export crate therefore meets decision 0004 directly.
- **Macro-generated `unsafe` is largely Unverified.** The workspace proves only that PyO3's `#[pymodule]` compiles under `forbid(unsafe_code)` at PyO3 0.30.1. Other PyO3 macros, `napi-rs`, `jni` `native_method!`, UniFFI, Diplomat, `wasm-bindgen` and `wit-bindgen` all require compile-time measurement under `forbid(unsafe_code)` (see "Follow-ups only a measurement could settle", items 1 and 2).
- **Cross-boundary panics.** Rust 1.81.0 turns uncaught panics reaching `extern "C"` into a process abort (A6), `napi-rs` requires opt-in `#[napi(catch_unwind)]` (A2), and `wasm-bindgen` aborts by default without nightly `-Zbuild-std` (B3). Preventing panics in core code (decision 0004) and catching them at FFI boundaries are separate concerns, and adopters enforce boundary catches differently (`libdatadog` A10, `libsignal` A11, PyO3 A1, UniFFI B1).

Decision 0004 is not reopened here.

### The brief (`rough_ideas.md`) and standing guidance (`CONTEXT.md`)

- **`rough_ideas.md` ("Not yet discussed"):** "how other languages share the Rust core (bindings versus thin clients that write the log format)". As `docs/specs/transect-client.allium` stands (`PrivateOnDiskForm` and open question 15), there is no published on-disk or wire format for a thin client to write against. Every surveyed thin-client project that skips a shared core targets a written wire protocol, exposition format, format specification, schema or behavioural specification (C1–C6, C8).
- **Standing guidance (`CONTEXT.md`):** "One behaviour for Rust and Python" names those two languages only. The reason most often stated for moving onto a shared Rust core is duplicated logic and the work of keeping it in step across languages (Temporal A9, Statsig C9, Glean B6, `application-services` B5); Unleash alone states a behavioural reason, that its SDKs "drifted apart on some specifics" and it "needed the exact same code to run in all the SDKs" (C8). Native per-language implementations rely on specifications and conformance suites, and Unleash (C8) and Prometheus `client_js` (C3) report drift, Glean.js a stated difference and feature lag (C1), and Statsig version drift (C9). Whether a third language must share one behaviour with Rust and Python remains the maintainer's choice.
