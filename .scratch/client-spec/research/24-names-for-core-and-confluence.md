# Research: names for core and confluence

- **Ticket:** `issues/24-research-names-for-core-and-confluence.md`. It bears on open question 18 of `docs/specs/transect-client.allium` and resolves nothing.
- **Sources read:** on 2026-12-02 (UTC), from 03:20 to 03:33 for sections A and B, from 03:39 to 03:45 for section C, from 04:07 to 04:09 for C31 to C36, and from 04:05 to 04:23 for five sources the author fetched while applying the reviews' fixes, which was 2026-12-01 in the maintainer's local time (UTC−8). The sections below give the UTC date.
- **Web research:** authorised by the maintainer on 2026-12-01 for this ticket, for the agent working it, for its research subagents and for its reviewers. All of it was read-only: nothing was posted, filed or sent.
- **State of this file:** findings only. It chooses no name, ranks none, says of none that it is good or bad, edits no specification and adds no code. Open question 18 is as open as it was.

## How the sources were checked

- **Survey.** Research subagents each surveyed one group: the component behind a facade in Rust (A1 to A9), the same in Python, Go and Java (A10 to A21), the object definitions are declared against (B1 to B17), and what each name found already means elsewhere (C1 to C30). After the first review a fifth surveyed six names it had found missing (C31 to C36). While applying the reviews' fixes the author fetched five more sources into a manifest of its own: the review of `tracing`'s PR 1015 (A2), sentry-rust's `transports/mod.rs` (A5), Micrometer's `PrometheusMeterRegistry.java` (A19), and Log4j's `LogManager.java` and `ProviderUtil.java` (A20). Each was given leads from the author's memory to check, and fetched every source itself with `curl` or the GitHub CLI, read-only, with a generic user agent. Each saved the raw text and recorded every fetch, with its pin and its time in UTC, in a manifest.
- **Pins.** Every link to a versioned source file or versioned documentation is pinned to the latest release at fetch time: a version, a tag or a commit. Python's documentation is pinned to the 3.15 line, whose index read "Python 3.15.2" when fetched. The exceptions are issue and pull request threads, which have no versions and are cited by comment id where one comment is meant; the slf4j.org pages, which cannot be pinned and are given with the date read; the Prometheus documentation, pinned to the head of `prometheus/docs` `main` when read (`9124693`), which has no releases; Pony's documentation, pinned to the head of `ponyorm/pony-doc` `master` (`a94ec96`), which has no tags; fastrace, which has no tag for 0.7.19 and is pinned to the commit its crate names (A9); the registry APIs in section C; and the live web pages section C cites: the four trademark pages, the product pages of Docker Hub, Heroku's log drains, the OpenTelemetry Collector, Vector's sinks and Unreal Engine's Blueprints, and GitHub's logo policy (https://docs.github.com/en/site-policy/other-site-policies/github-logo-policy, read and not quoted). For these the date read, 2026-12-02 UTC, is the only anchor.
- **Where a quotation was checked.** Source and documentation files were checked against the raw file at their pin. Issue, pull request, review-comment and commit text was checked against the API's `body` field, read with CRLF line endings as LF. An HTML page was checked against its text with the tags stripped and the entities decoded.
- **Condensing.** The reports were condensed into sections A, B and C below. Quotations were moved unchanged, each with its `Source:` line before it. The reasons OpenTelemetry's authors gave for "Provider" are quoted once, in A11, and A4 and B5 point to them.
- **Machine check.** Every blockquote that follows a `Source:` line was checked by machine as a substring of the saved text of the source that line cites. There are 336 blockquotes, from 186 distinct links, and every one matched character for character in the source its own `Source:` line cites. A negative control, with one word changed in one quotation and the link of another changed, failed both as it should.
- **What the machine check does not cover.** Short phrases quoted inside a sentence, and registry JSON, which section C gives in tables. The quotations from this repository, in "The question", "What the two names stand for" and section C, are not blockquotes: they are code blocks marked "repository file", checked against the worktree at `8e0b4d1`.
- **Speakers.** Each stated reason names its speaker and their role. A role comes from the project's own record where one exists, and otherwise from GitHub's association field (`OWNER`, `MEMBER`, `COLLABORATOR`, `CONTRIBUTOR`, `NONE`) as it reads today. Project documentation with no named author is labelled as such.
- **A reason for the name, not for the design.** The ticket asks only for what each comparable calls the thing and any reason its authors gave for the name ("A name is not a behaviour"). So a reason for the design is not reported as a reason for the name, and nothing here records constraints, costs or fit. Where a section says no reason was found, it says where was looked.
- **Earlier research.** Research 16 surveyed some of the same systems (A1 to A4, C1 to C3, E, G, H and T) and what confluence, establish and core already mean (N1 to N3). Nothing here is copied from it: where this file covers the same system, its sources were fetched again at a pin.

## The question

Open question 18 at `8e0b4d1`, `docs/specs/transect-client.allium` line 1486 (repository file):

```text
open question "18. What is core renamed to, and is there a better name than confluence? Settled: establish is final, and core is renamed. Confluence is a well-known product, and core already names the libtransect crate here. Until decided, this module uses confluence and core."
```

The maintainer's answers in ticket 20, as ticket 24 records them. Asked what core should become, they chose "Name it later", with the note:

> Do some research to see if there are similar components in prior art that we could borrow names from.

On confluence they wrote "the name is accurate, and I like it, but I'm open to alternatives", and chose "Keep, still open". Establish is final. This file reports on core and confluence only.

## What the two names stand for in the specification

From `docs/specs/transect-client.allium` at `8e0b4d1`; line numbers are that commit's. These are facts about the proposal as written; none of them is under test here.

The Vocabulary, lines 47 to 59 (repository file):

```text
-- Vocabulary
--   confluence: the object, created at global scope, that tables are
--   declared against. core: what establish gives a confluence for its
--   duration, the production core or a fake core. run: one establish.
```

```text
--   table, within one tenant marking. The names confluence and core are
--   provisional, and establish is final (open question 18).
```

- **The confluence** is an entity, `Confluence` (line 171), commented "The object tables are declared against. A declared table lasts as long as its confluence; nothing removes one." (lines 169 and 170). `CreateConfluence` (line 435) creates one; `DeclareTable` (line 448) declares a table against one "at any time, with or without a run in force" (line 443); `OpenClientHandle` (line 567) opens a handle against one.
- **The core** is not an entity of its own. It is the attribute `core: CoreKind` of a `Run` (line 230), with `enum CoreKind { production | fake }` (line 129). A run is "One establish" (line 225). `EstablishProductionCore` (line 489) creates a run whose core is `production`, with a location, a data writer and local databases (lines 225 and 226); `EstablishFakeCore` (line 508) creates one whose core is `fake`, which "has no location, no data writer, no local databases and no queue bound" and of which "a test reads what it recorded" (lines 501 to 507).
- **Establish** is a block (the `Establishing` guidance, lines 1199 to 1201): "a `with` statement in Python, a guard or a closure scope in Rust. It is meant to be the top-level block of the process." One establish after another is fine, and each is a new run; an establish nested inside an open one is refused (lines 483 and 484).

The handbook's glossary, `docs/project/glossary.md` lines 24 and 25, and 37 to 39 (repository file):

```text
proposals, like the specification itself. Of the two marked provisional, core is to be
renamed and confluence may be.
```

```text
| Confluence (provisional) | The object, created at global scope, that tables are declared against. |
| Establish | The block that gives a confluence a core for its duration. |
| Core (provisional) | What establish supplies: the production core, or a fake core in tests. Not the `libtransect` crate, which this handbook also calls the core. |
```

## The kind test

The ticket's second review question asks whether each comparable's component is "really the same in kind". This file applies the test below to each comparable and reports each part, with its own quotation or "not shown by any source read". A comparable that fits in part is kept, and says which part fails.

- **Core-kind (section A).** (1) It is installed behind a global entry point: a facade, a global function or a global object routes calls to it. (2) It is installed for a duration: a scope, a guard, a set and a restore, or at least replaceable. Installed only once per process fails this part. (3) A real implementation and a test implementation exist, and are named.
- **Confluence-kind (section B).** (1) It is an object at global scope. (2) Definitions are declared or registered against it. (3) Something is later bound or established on it.

Where a comparable's installed object and its backend are different things (a `Logger` built over a `Drain`, a client over a sink, a provider over an exporter), the section says which one each part of the test holds for.

## The names at a glance

The tables keep the order of the survey. "Reason" says whether a reason for the word itself was found; the section gives it with its speaker, or says where was looked.

### The component behind a facade (A)

| | Comparable | Its name | (1) Global entry | (2) Duration | (3) Real and test | Reason for the name |
| --- | --- | --- | --- | --- | --- | --- |
| A1 | `log` | `Log` trait, "logger" | Holds | Fails: once per program | Outside the crate: `testing_logger` | None found |
| A2 | `tracing`, `tracing-core` | `Subscriber`, in a `Dispatch` ("dispatcher"); `Collect` on unreleased master | Holds | Holds: closure and guard, beside a once-only global | Holds: `MockSubscriber`, `tracing-test` | For `Collector` (issue 641) and for the verb form `Collect` (PR 1015 review); none for `Subscriber` or `Dispatch` |
| A3 | `metrics` | `Recorder`, also called "exporters" | Holds | Holds: closure and guard, beside a once-only global | Holds: `DebuggingRecorder` | The crate's docs explain "recording" (no named speaker) |
| A4 | OpenTelemetry Rust | `TracerProvider`, `MeterProvider`; `SdkTracerProvider`; exporters below | Holds | Replaceable only | One level below: in-memory exporters | "Provider": see A11; the `Sdk` prefix: changelog |
| A5 | `sentry` (Rust) | `Hub`, with a bound `Client` and a `Transport` | Holds | Holds: `Hub::run`; the guard from `init` shuts the client down, without restoring | One level below: `ReqwestHttpTransport`; `TestTransport` | None found |
| A6 | `GlobalAlloc` | "the global allocator", `#[global_allocator]` | Holds | Fails: once, at compile time | Fails in part: no test form named | For the `Global` type (PR 49669); none for `GlobalAlloc` |
| A7 | `cadence` | `MetricSink`; a `StatsdClient` is what is installed | Through `cadence-macros`, for the client | Fails: once per process | At the sink level: `NopMetricSink`, `SpyMetricSink` | None found |
| A8 | `slog`, `slog-scope` | `Drain`; a `Logger` is what is installed | Through `slog-scope`, for the logger | Holds: guard and closure | Fails in part: no test drain documented | None found; the docs say what the word usually means |
| A9 | `fastrace` | `Reporter` | Holds | Replaceable only | Holds: `TestReporter`, hidden from the docs | None found; a rename from `Collector` is recorded |
| A10 | CPython `logging` | `Handler` | Holds | Replaceable; scoped in the test form | Holds: `_CapturingHandler` (`assertLogs`), `LogCaptureHandler` (`caplog`) | None found |
| A11 | OpenTelemetry Python | `TracerProvider`, `MeterProvider`; "SDK"; exporter, metric reader | Holds | Fails: once per process | At another layer: in-memory exporter and reader | For "Provider" (OTEP 76; specification PRs 422, 449) |
| A12 | Sentry Python | `Client`, with a `Transport` | Holds | Replaceable; re-initialising is allowed for testing | At the transport, in the SDK's own tests | None found |
| A13 | `structlog` | wrapped logger, logger factory, processors | Holds | Replaceable; the test form is scoped | Holds: `capture_logs`, `ReturnLogger`, `CapturingLogger` | None found |
| A14 | Django | email backend (and cache backend) | Holds | Replaced for the test run, and per test | Holds for email: the locmem backend | None found |
| A15 | OpenFeature | provider | Holds | Replaceable | In part: `InMemoryProvider`; no real provider named | None found |
| A16 | SLF4J | provider, formerly binding | Holds | Fails: once per process; `reset()` is package-private | In part: no test provider found | The FAQ defines both words; no reason for the choice |
| A17 | zap | `zapcore.Core`, formerly `Facility` | Through the `Logger` built on it | Replaceable and restorable | Holds: `zaptest/observer` | Found (PR 291) |
| A18 | Go `log/slog` | `Handler` | Through the `Logger` | Replaceable | In part: no test handler in the release | None found |
| A19 | Micrometer | `MeterRegistry` | Holds | Added and removed | Holds: `SimpleMeterRegistry` | None found |
| A20 | Log4j 2 | provider, and `Appender` | Holds | Provider: fails, once per process; its `LoggerContextFactory`: replaceable; appender: not shown | Appender: `ListAppender`; no test provider shown | None found |
| A21 | Logback | `Appender` | In part | Not shown | In part | None found |

### The object definitions are declared against (B)

| | Comparable | Its name | (1) Global scope | (2) Declared against it | (3) Later bound on it | Reason for the name |
| --- | --- | --- | --- | --- | --- | --- |
| B1 | Prometheus Python | `CollectorRegistry`, `REGISTRY` | Holds | Holds | Fails: passed to an exposition bridge | None found |
| B2 | Prometheus Go | `Registry`, `Registerer`, `DefaultRegisterer` | Holds | Holds | Fails: passed to an HTTP handler | None found |
| B3 | Rust `prometheus` | `Registry`, `default_registry()` | Holds | Holds | Not shown | None found |
| B4 | Rust `prometheus-client` | `Registry` | Fails: no global | Holds | Fails: passed to an encoder | None found |
| B5 | OpenTelemetry specification | `MeterProvider`, `Meter` | Holds, as a SHOULD | Holds, through the `Meter` | Within one SDK provider, where it offers updates (a MAY); unspecified for the global | For "Provider" over "Registry" and "Factory" (A11) |
| B6 | OpenTelemetry Python | `MeterProvider`, `Meter`, `get_meter` | Holds | Holds | Holds: proxies get real instruments | As B5 |
| B7 | OpenTelemetry Rust | `MeterProvider`, `Meter`, `global::meter` | Holds | Holds | Fails for the global | As B5 |
| B8 | SQLAlchemy Core | `MetaData` | In usage | Holds | Fails in 2.x: the engine goes to each operation | The glossary defines the word; none for the class |
| B9 | SQLAlchemy ORM | `registry`, `DeclarativeBase` | In usage | Holds | Not shown | None found |
| B10 | Peewee | `Database`, `DatabaseProxy` | In usage | Holds | Holds: `initialize`, `bind` | None found |
| B11 | Pony ORM | `Database` | In usage | Holds | Holds, once: `bind` | None found |
| B12 | Django | `Apps`, `apps` | Holds | Holds | Fails in order: `populate`, before models are imported | None found |
| B13 | Celery | `Celery`, "app" | In usage, and a default app | Holds, deferred | Holds: configuration, then finalisation | None found |
| B14 | Dagster | `Definitions` | Holds | Fails in form: passed to its constructor | Fails in order | None for the word |
| B15 | Flask | `Blueprint` | In usage | Holds | In reverse: registered on an application | Found (its docs) |
| B16 | Micrometer | `MeterRegistry`, `Metrics.globalRegistry` | Holds | Holds | Holds: registries added after meters | None found |
| B17 | FastAPI | `APIRouter` | In usage | Holds | In reverse: included in an app | None found; an analogy only |

## A. The component behind a facade

### A1. log (v0.4.35)

**1. The name.** The trait is `Log`; an implementation is called a "logger". Installed with
`set_logger` and `set_boxed_logger`.

Source: https://raw.githubusercontent.com/rust-lang/log/v0.4.35/src/lib.rs
> A trait encapsulating the operations required of a logger.

Source: https://raw.githubusercontent.com/rust-lang/log/v0.4.35/src/lib.rs
> Loggers are installed by calling the [`set_logger`] function. The maximum

**2. The kind test.**

- (1) Global entry point: holds.

Source: https://raw.githubusercontent.com/rust-lang/log/v0.4.35/src/lib.rs
> Sets the global logger to a `&'static Log`.

- (2) For a duration: fails. Once per process; `log` has no scoped form.

Source: https://raw.githubusercontent.com/rust-lang/log/v0.4.35/src/lib.rs
> This function may only be called once in the lifetime of a program. Any log

- (3) Real and test implementations: holds outside the crate. Real implementations are other
  crates (the docs name `env_logger` and others); the facade's own default is a no-op. The test
  form is the separate crate `testing_logger`, which installs a `TEST_LOGGER` with `set_logger`.

Source: https://raw.githubusercontent.com/rust-lang/log/v0.4.35/src/lib.rs
> If no logging implementation is selected, the facade falls back to a "noop"

Source: https://raw.githubusercontent.com/rust-lang/log/v0.4.35/src/lib.rs
> //!     * [env_logger]

Source: https://raw.githubusercontent.com/brucechapman/rust_testing_logger/0.1.1/src/lib.rs
> This crate supports testing and asserting that appropriate log messages

Source: https://raw.githubusercontent.com/brucechapman/rust_testing_logger/0.1.1/src/lib.rs
> log::set_logger(&TEST_LOGGER)

**3. A stated reason for the name.** No stated rationale found. Looked in: `src/lib.rs` crate
and item docs at v0.4.35; `CHANGELOG.md` at v0.4.35 (it records the 0.3 to 0.4 rename of
`LogRecord` to `Record`, nothing on `Log` or "logger"); GitHub issue search in `rust-lang/log`
for "rename Log trait" and "Logger trait name" (no results).

### A2. tracing and tracing-core (tracing-0.1.44, tracing-core-0.1.36; master at 74fc079)

**1. The name.** At the released pins the installed component is the trait `Subscriber` (in
`tracing-core`, re-exported by `tracing`), wrapped in a `Dispatch`, "the dispatcher". Installed
with `dispatcher::set_global_default`, `dispatcher::with_default`, and `dispatcher::set_default`,
which returns a `DefaultGuard`. On the unreleased `master` branch the core trait is renamed
`Collect` (PR 1015, below); no release carries it at this pin.

Source: https://raw.githubusercontent.com/tokio-rs/tracing/tracing-core-0.1.36/tracing-core/src/subscriber.rs
> Trait representing the functions required to collect trace data.

Source: https://raw.githubusercontent.com/tokio-rs/tracing/tracing-core-0.1.36/tracing-core/src/dispatcher.rs
> `Dispatch` trace data to a [`Subscriber`].

Source: https://raw.githubusercontent.com/tokio-rs/tracing/tracing-core-0.1.36/tracing-core/src/dispatcher.rs
> The _dispatcher_ is the component of the tracing system which is responsible

The released module's own doc line already uses the later word:

Source: https://raw.githubusercontent.com/tokio-rs/tracing/tracing-core-0.1.36/tracing-core/src/subscriber.rs
> Collectors collect and record trace data.

On unreleased master:

Source: https://raw.githubusercontent.com/tokio-rs/tracing/74fc079d2308a959d3a17907b3ba592ffd0a98f7/tracing-core/src/collect.rs
> pub trait Collect: 'static {

"Core" as prior art: the crate that holds the trait is `tracing-core`.

Source: https://raw.githubusercontent.com/tokio-rs/tracing/tracing-core-0.1.36/tracing-core/src/lib.rs
> Core primitives for `tracing`.

**2. The kind test.**

- (1) Global entry point: holds.

Source: https://raw.githubusercontent.com/tokio-rs/tracing/tracing-core-0.1.36/tracing-core/src/dispatcher.rs
> Every thread in a program using `tracing` has a _default subscriber_. When

- (2) For a duration: holds (closure and guard forms), beside a once-per-process global form.

Source: https://raw.githubusercontent.com/tokio-rs/tracing/tracing-core-0.1.36/tracing-core/src/dispatcher.rs
> duration of a scope, while `set_global_default` sets a default subscriber

Source: https://raw.githubusercontent.com/tokio-rs/tracing/tracing-core-0.1.36/tracing-core/src/dispatcher.rs
> A guard that resets the current default dispatcher to the prior

Source: https://raw.githubusercontent.com/tokio-rs/tracing/tracing-core-0.1.36/tracing-core/src/dispatcher.rs
> Can only be set once; subsequent attempts to set the global default will fail.

- (3) Real and test implementations: holds. Real: `tracing_subscriber::FmtSubscriber`. Test:
  `tracing_mock::subscriber::MockSubscriber` (pre-release only), and the `tracing-test` crate's
  `#[traced_test]`, which installs a global subscriber that writes to memory. Default: an empty
  no-op subscriber.

Source: https://raw.githubusercontent.com/tokio-rs/tracing/tracing-subscriber-0.3.23/tracing-subscriber/src/lib.rs
> pub use fmt::Subscriber as FmtSubscriber;

Source: https://raw.githubusercontent.com/tokio-rs/tracing/tracing-mock-0.1.0-beta.3/tracing-mock/src/subscriber.rs
> The [`MockSubscriber`] is the central component of this crate. The

Source: https://raw.githubusercontent.com/dbrgn/tracing-test/v0.2.6/tracing-test/src/lib.rs
> The macro provided in this crate registers a global default subscriber instead.

Source: https://raw.githubusercontent.com/tokio-rs/tracing/tracing-core-0.1.36/tracing-core/src/dispatcher.rs
> By default, the current subscriber is an empty implementation that does

**3. A stated reason for the name.**

For `Subscriber` and `Dispatch` as first chosen: no stated rationale found. Looked in:
`dispatcher.rs`, `subscriber.rs` and `lib.rs` docs at tracing-core-0.1.36; `CHANGELOG.md` of
tracing-0.1.44 and tracing-core-0.1.36; GitHub issue search in `tokio-rs/tracing` for
"subscriber name", "rename dispatcher" and "Dispatch name" (only issue 641 returned).

For `Collect` / `Collector` (issue 641, PR 1015), two comments give a reason for the word:

Source: https://github.com/tokio-rs/tracing/issues/641#issuecomment-602362481
> it communicates its actual purpose a bit more clearly than `CoreSubscriber` despite it being a larger departure

(davidbarsky, MEMBER, on moving "straight over to `Collector`".)

Source: https://github.com/tokio-rs/tracing/issues/641#issuecomment-619620897
> I like `Collector`, as the word "collect" is used very frequently in the docs though to describe what a `Subscriber` does.

(samschlegel, CONTRIBUTOR.)

Context in the same thread, not itself a reason for `Collector`: the issue gives a reason for
renaming `Layer` (to make it a kind of "subscriber"), and hawkw states a preference only.

Source: https://github.com/tokio-rs/tracing/issues/641
> "Layer" is a somewhat abstract name for describing what it is actually: a _composable_ subscriber.

(davidbarsky, MEMBER, the issue's author.)

Source: https://github.com/tokio-rs/tracing/issues/641#issuecomment-602272964
> If we do decide to rename `tracing_core::Subscriber` to something else (I like `Collector`) later on

(hawkw, MEMBER.)

The rename itself, with no further reason in the PR body (PR author davidbarsky, MEMBER; base
branch `master`; merged 2020-10-22):

Source: https://github.com/tokio-rs/tracing/pull/1015
> - `tracing_core::Subscriber` to `tracing_core::Collect`

In PR 1015's review, before the rename to `Collect`, hawkw gave a reason for a verb rather
than a noun as the trait's name:

Source: https://github.com/tokio-rs/tracing/pull/1015#pullrequestreview-506769239
> As a side note, I wonder if we want to change the trait names to verbs rather than nouns (`Collect` and `Subscribe`) as this is generally considered more idiomatic for traits (e.g. `std::io::Write` rather than `Writer`, `log::Log` rather than `Logger`, etc).

(hawkw, MEMBER, in a review submitted 2020-10-12.)

### A3. metrics (metrics-v0.25.1; metrics-util-v0.21.0)

**1. The name.** The trait is `Recorder`; its implementations are also called "exporters".
Installed with `set_global_recorder`, `with_local_recorder`, and `set_default_local_recorder`,
which returns a `LocalRecorderGuard`.

Source: https://raw.githubusercontent.com/metrics-rs/metrics/metrics-v0.25.1/metrics/src/recorder/mod.rs
> A trait for registering and recording metrics.

Source: https://raw.githubusercontent.com/metrics-rs/metrics/metrics-v0.25.1/metrics/src/recorder/mod.rs
> This is the core trait that allows interoperability between exporter implementations and the macros provided by

Source: https://raw.githubusercontent.com/metrics-rs/metrics/metrics-v0.25.1/metrics/src/lib.rs
> Recorders, also referred to as exporters, must be "installed" such that the emission macros can access them. As

**2. The kind test.**

- (1) Global entry point: holds.

Source: https://raw.githubusercontent.com/metrics-rs/metrics/metrics-v0.25.1/metrics/src/recorder/mod.rs
> Sets the global recorder.

- (2) For a duration: holds (closure and guard forms), beside a once-per-process global form.

Source: https://raw.githubusercontent.com/metrics-rs/metrics/metrics-v0.25.1/metrics/src/recorder/mod.rs
> Runs the closure with the given recorder set as the global recorder for the duration.

Source: https://raw.githubusercontent.com/metrics-rs/metrics/metrics-v0.25.1/metrics/src/recorder/mod.rs
> Sets the recorder as the default for the current thread for the duration of the lifetime of the returned

Source: https://raw.githubusercontent.com/metrics-rs/metrics/metrics-v0.25.1/metrics/src/recorder/mod.rs
> This function may only be called once in the lifetime of a program. Any metrics recorded before this method is

- (3) Real and test implementations: holds. Real: exporter crates such as
  `metrics-exporter-prometheus` (named in the docs; not fetched). Test:
  `metrics_util::debugging::DebuggingRecorder`. Default: a no-op recorder.

Source: https://raw.githubusercontent.com/metrics-rs/metrics/metrics-v0.25.1/metrics/src/lib.rs
> [metrics-exporter-prometheus] - serves a Prometheus scrape endpoint

Source: https://raw.githubusercontent.com/metrics-rs/metrics/metrics-util-v0.21.0/metrics-util/src/debugging.rs
> pub struct DebuggingRecorder {

Source: https://raw.githubusercontent.com/metrics-rs/metrics/metrics-util-v0.21.0/metrics-util/src/debugging.rs
> While these utilities are primarily designed to help aid with testing and debugging of exporters

Source: https://raw.githubusercontent.com/metrics-rs/metrics/metrics-v0.25.1/metrics/src/lib.rs
> In cases where no global recorder is installed, a "noop" recorder lives in its place

**3. A stated reason for the name.** The crate's own documentation (no named speaker) explains
both words: the trait names what exporters do, "recording", while "exporting" names where the
data goes.

Source: https://raw.githubusercontent.com/metrics-rs/metrics/metrics-v0.25.1/metrics/src/lib.rs
> The trait defines what the exporters are doing -- recording

Source: https://raw.githubusercontent.com/metrics-rs/metrics/metrics-v0.25.1/metrics/src/lib.rs
> It's "exporting" the metric data out of your application.

No rename or discussion of the name found. Also looked in: `CHANGELOG.md` at metrics-v0.25.1
(it records the crate's rename from `metrics-facade` and method renames, nothing on
`Recorder`); GitHub issue search in `metrics-rs/metrics` for "rename Recorder" and "recorder
naming" (no results).

### A4. OpenTelemetry Rust (opentelemetry-0.33.1, opentelemetry_sdk-0.33.1)

**1. The name.** The installed component is a "provider": the API traits `TracerProvider` and
`MeterProvider`, set with `global::set_tracer_provider` and `global::set_meter_provider`. The
SDK's implementations are `SdkTracerProvider` and `SdkMeterProvider`; below them sit
"exporters".

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-rust/opentelemetry-0.33.1/opentelemetry/src/global/trace.rs
> Sets the given [`TracerProvider`] instance as the current global provider.

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-rust/opentelemetry-0.33.1/opentelemetry/src/global/metrics.rs
> Sets the given [`MeterProvider`] instance as the current global meter

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-rust/opentelemetry_sdk-0.33.1/opentelemetry-sdk/src/trace/provider.rs
> pub struct SdkTracerProvider {

**2. The kind test.**

- (1) Global entry point: holds.

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-rust/opentelemetry-0.33.1/opentelemetry/src/global/mod.rs
> The global trace API **provides applications access to their configured

- (2) For a duration: holds only as "replaceable": a later call overwrites the global
  provider. A scoped or guard form is not shown by any source read.

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-rust/opentelemetry-0.33.1/opentelemetry/src/global/trace.rs
> **provider = GlobalTracerProvider::new(new_provider);

- (3) Real and test implementations: holds one level below the installed provider: the test
  doubles are exporters (`InMemorySpanExporter`, `InMemoryMetricExporter`) placed inside an SDK
  provider. No-op providers are the default.

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-rust/opentelemetry_sdk-0.33.1/opentelemetry-sdk/src/trace/in_memory_exporter.rs
> This exporter is useful for testing and debugging purposes. It stores

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-rust/opentelemetry_sdk-0.33.1/opentelemetry-sdk/src/trace/in_memory_exporter.rs
> pub struct InMemorySpanExporter {

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-rust/opentelemetry_sdk-0.33.1/opentelemetry-sdk/src/metrics/in_memory_exporter.rs
> pub struct InMemoryMetricExporter {

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-rust/opentelemetry-0.33.1/opentelemetry/src/trace/noop.rs
> A no-op instance of a `TracerProvider`.

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-rust/opentelemetry-0.33.1/opentelemetry/src/metrics/noop.rs
> pub struct NoopMeterProvider {

**3. A stated reason for the name.**

For the `Sdk` prefix, the Rust SDK's changelog (entry for PR 2614):

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-rust/opentelemetry_sdk-0.33.1/opentelemetry-sdk/CHANGELOG.md
> `SdkTracer` to avoid name collision with public API types. `Tracer` is still

For "Provider" itself, the reasons were given in the cross-language OpenTelemetry project
(OTEP 76 and specification pull requests 422 and 449), not in the Rust repository. They are
quoted once, in A11.

### A5. sentry (0.49.6)

**1. The name.** The global entry point is the `Hub`; what is bound to it is a `Client`
(`Hub::bind_client`), which sends through a `Transport`. `sentry::init` returns a
`ClientInitGuard`.

Source: https://raw.githubusercontent.com/getsentry/sentry-rust/0.49.6/sentry-core/src/hub.rs
> The central object that can manage scopes and clients.

Source: https://raw.githubusercontent.com/getsentry/sentry-rust/0.49.6/sentry-core/src/client/mod.rs
> The Client is responsible for event processing and sending events to the

Source: https://raw.githubusercontent.com/getsentry/sentry-rust/0.49.6/sentry-core/src/transport/mod.rs
> The trait for transports.

**2. The kind test.**

- (1) Global entry point: holds, for the `Hub`: the top-level functions dispatch to the current hub, to which a `Client` is bound.

Source: https://raw.githubusercontent.com/getsentry/sentry-rust/0.49.6/sentry-core/src/hub.rs
> toplevel convenience functions are exposed that will automatically dispatch

Source: https://raw.githubusercontent.com/getsentry/sentry-rust/0.49.6/sentry-core/src/hub_impl.rs
> Binds a new client to the hub.

- (2) For a duration: holds through `Hub::run`, which binds a `Hub` to the current thread for a closure. The `ClientInitGuard` from `init` drains the bound `Client` and removes its transport when dropped; it does not unbind the client or restore an earlier one.

Source: https://raw.githubusercontent.com/getsentry/sentry-rust/0.49.6/sentry-core/src/hub_impl.rs
> Binds a hub to the current thread for the duration of the call.

Source: https://raw.githubusercontent.com/getsentry/sentry-rust/0.49.6/sentry/src/init.rs
> When this is dropped events are drained with the configured `shutdown_timeout`.

Source: https://raw.githubusercontent.com/getsentry/sentry-rust/0.49.6/sentry-core/src/client/mod.rs
>     /// client.  After shutting down the transport is removed.

- (3) Real and test implementations: holds one level below the client, for the `Transport`.
  Real: `ReqwestHttpTransport`, `CurlHttpTransport` and `UreqHttpTransport`, each the
  `DefaultTransport` under its own feature. Test: `sentry::test::TestTransport`, with
  `with_captured_events` as the scoped helper.

Source: https://raw.githubusercontent.com/getsentry/sentry-rust/0.49.6/sentry/src/transports/mod.rs
> type DefaultTransport = ReqwestHttpTransport;

Source: https://raw.githubusercontent.com/getsentry/sentry-rust/0.49.6/sentry-core/src/transport/mod.rs
> used for the test system.

Source: https://raw.githubusercontent.com/getsentry/sentry-rust/0.49.6/sentry-core/src/test.rs
> Collects events instead of sending them.

Source: https://raw.githubusercontent.com/getsentry/sentry-rust/0.49.6/sentry-core/src/test.rs
> Runs some code with the default test hub and returns the captured events.

**3. A stated reason for the name.** No stated rationale found. Looked in: `hub.rs`,
`hub_impl.rs`, `client/mod.rs`, `transport/mod.rs` and `test.rs` docs at 0.49.6; the Unified
API page the client docs link to (`https://develop.sentry.dev/sdk/unified-api/`, read
2026-12-02 UTC; it redirected to a "Foundations" index and is not quoted); GitHub issue search in
`getsentry/sentry-rust` for "rename hub" and "why hub" (nothing relevant).

### A6. `GlobalAlloc` and `#[global_allocator]` (Rust 1.100.1)

**1. The name.** The trait is `GlobalAlloc`; the component is "the global allocator",
registered with the `#[global_allocator]` attribute. The entry-point type is `Global`;
`System` is the system allocator. The default global allocator is unspecified, except that
`cdylib`s and `staticlib`s use `System`.

Source: https://raw.githubusercontent.com/rust-lang/rust/1.100.1/library/core/src/alloc/global.rs
> A memory allocator that can be registered as the standard library’s default

Source: https://raw.githubusercontent.com/rust-lang/rust/1.100.1/library/std/src/alloc.rs
> In a given program, the standard library has one “global” memory allocator

Source: https://raw.githubusercontent.com/rust-lang/rust/1.100.1/library/std/src/alloc.rs
> Currently the default global allocator is unspecified. Libraries, however,

**2. The kind test.**

- (1) Global entry point: holds.

Source: https://raw.githubusercontent.com/rust-lang/rust/1.100.1/library/std/src/alloc.rs
> This attribute allows configuring the choice of global allocator.

- (2) For a duration: fails. Chosen once, at compile time, for the whole program.

Source: https://raw.githubusercontent.com/rust-lang/rust/1.100.1/library/std/src/alloc.rs
> The `#[global_allocator]` can only be used once in a crate

- (3) Real and test implementations: fails in part. A real implementation is `System`; no test
  implementation is named. The docs' byte-counting wrapper `Counter` is an example, not
  presented as a test form.

Source: https://raw.githubusercontent.com/rust-lang/rust/1.100.1/library/std/src/alloc.rs
> like `cdylib`s and `staticlib`s are guaranteed to use the [`System`] by

Source: https://raw.githubusercontent.com/rust-lang/rust/1.100.1/library/std/src/alloc.rs
> keeping track of the number of all bytes allocated (note that due to

**3. A stated reason for the name.** For the entry-point type `Global`, not for `GlobalAlloc`:

Source: https://github.com/rust-lang/rust/pull/49669
> Rename the the `Heap` type to `Global`, since it is the entry point for what’s registered with `#[global_allocator]`.

(SimonSapin, CONTRIBUTOR, the PR's author; merged 2018-04-13.) The tracking issue lists the
`Global` name as a question, with an alternative, and gives no reason:

Source: https://github.com/rust-lang/rust/issues/49668
> Name of the `Global` type. `GlobalAllocator`?

For `GlobalAlloc` itself: no stated rationale found. Looked in: PR 49669's body (it introduces
the trait "for use with the `#[global_allocator]` attribute", with no reason for the word),
tracking issue 49668's body, and the two std source files above.

### A7. cadence and cadence-macros (1.8.0)

**1. The name.** The backend trait is `MetricSink` ("sink"), with `UdpMetricSink`,
`BufferedUdpMetricSink`, `NopMetricSink` and `SpyMetricSink`. What `cadence-macros` installs
globally is a `StatsdClient` built over a sink, with `set_global_default`.

Source: https://raw.githubusercontent.com/56quarters/cadence/1.8.0/cadence/src/sinks/core.rs
> Trait for various backends that send Statsd metrics somewhere.

Source: https://raw.githubusercontent.com/56quarters/cadence/1.8.0/cadence/src/sinks/core.rs
> pub trait MetricSink {

**2. The kind test.**

- (1) Global entry point: holds through the companion crate `cadence-macros`; the installed
  object is the client, not the sink.

Source: https://raw.githubusercontent.com/56quarters/cadence/1.8.0/cadence-macros/src/state.rs
> Set the global default `StatsdClient` instance

Source: https://raw.githubusercontent.com/56quarters/cadence/1.8.0/cadence-macros/src/state.rs
> let client = StatsdClient::from_sink("my.prefix", NopMetricSink);

- (2) For a duration: fails. Set once per process; a later call does nothing.

Source: https://raw.githubusercontent.com/56quarters/cadence/1.8.0/cadence-macros/src/state.rs
> If the global default client has already been set, this method does nothing.

- (3) Real and test implementations: holds at the sink level, one level below the installed
  client.

Source: https://raw.githubusercontent.com/56quarters/cadence/1.8.0/cadence/src/sinks/udp.rs
> Implementation of a `MetricSink` that emits metrics over UDP.

Source: https://raw.githubusercontent.com/56quarters/cadence/1.8.0/cadence/src/sinks/udp.rs
> pub struct BufferedUdpMetricSink {

Source: https://raw.githubusercontent.com/56quarters/cadence/1.8.0/cadence/src/sinks/core.rs
> Useful for disabling metric collection or unit tests.

Source: https://raw.githubusercontent.com/56quarters/cadence/1.8.0/cadence/src/sinks/spy.rs
> This is not a general purpose sink, rather it's a sink meant for verifying

**3. A stated reason for the name.** No stated rationale found. Looked in: `sinks/core.rs`,
`sinks/udp.rs`, `sinks/spy.rs` and `cadence-macros/src/state.rs` docs at 1.8.0; `CHANGES.md` at
1.8.0; GitHub issue search in `56quarters/cadence` for "sink name" (no results).

### A8. slog (v2.8.2) and slog-scope (v4.4.1)

**1. The name.** The backend trait is `Drain`. What `slog-scope` installs globally is a
`Logger` built over a root drain, with `set_global_logger` returning a `GlobalLoggerGuard`, and
`scope` for a closure.

Source: https://raw.githubusercontent.com/slog-rs/slog/v2.8.2/src/lib.rs
> pub trait Drain {

Source: https://raw.githubusercontent.com/slog-rs/slog/v2.8.2/src/lib.rs
> `Drain`s are responsible for handling logging statements (`Record`s) from

**2. The kind test.**

- (1) Global entry point: holds through `slog-scope`; the installed object is a `Logger`, not
  the drain.

Source: https://raw.githubusercontent.com/slog-rs/scope/v4.4.1/lib.rs
> Set global `Logger` that is returned by calls like `logger()` outside of any logging scope.

- (2) For a duration: holds (guard and closure forms).

Source: https://raw.githubusercontent.com/slog-rs/scope/v4.4.1/lib.rs
> Guard resetting global logger

Source: https://raw.githubusercontent.com/slog-rs/scope/v4.4.1/lib.rs
> `logger` is the `Logger` to use during the duration of `f`.

- (3) Real and test implementations: fails in part. Real drains live in other crates (the docs
  use `slog_term`). No test drain is documented; `Discard` is described as a null drain, not
  as a test form.

Source: https://raw.githubusercontent.com/slog-rs/slog/v2.8.2/src/lib.rs
> let drain = slog_term::FullFormat::new(decorator).build().fuse();

Source: https://raw.githubusercontent.com/slog-rs/slog/v2.8.2/src/lib.rs
> `/dev/null` of `Drain`s

**3. A stated reason for the name.** No stated reason for choosing the word was found. The
trait's docs (no named speaker) say what the word usually means and that slog widens it:

Source: https://raw.githubusercontent.com/slog-rs/slog/v2.8.2/src/lib.rs
> `Drain`s typically mean destination for logs, but `slog` generalizes the

Also looked in: `CHANGELOG.md` at v2.8.2; slog-scope `lib.rs` at v4.4.1; GitHub issue search in
`slog-rs/slog` for "Drain name" (no results).

### A9. fastrace (0.7.19, commit e1cc8a8)

Added comparable. Pin note: fastrace has no git tag for 0.7.19. The crate tarball
(https://static.crates.io/crates/fastrace/fastrace-0.7.19.crate, saved) names commit
`e1cc8a89a43438034a523050a8b2004b0f00cd2e` in `.cargo_vcs_info.json` with `"dirty": true`.
The four quoted source files fetched at that commit are byte-identical to the same files in the
tarball (checked with `diff`); `CHANGELOG.md` is not in the tarball and is quoted from the
commit only.

**1. The name.** The backend trait is `Reporter`, installed with `fastrace::set_reporter`; the
implementations are `ConsoleReporter` and `TestReporter`. The internal global that holds it is
`GlobalCollector`.

Source: https://raw.githubusercontent.com/fast/fastrace/e1cc8a89a43438034a523050a8b2004b0f00cd2e/crates/fastrace/src/collector/global_collector.rs
> A trait defining the behavior of a reporter. A reporter is responsible for

**2. The kind test.**

- (1) Global entry point: holds.

Source: https://raw.githubusercontent.com/fast/fastrace/e1cc8a89a43438034a523050a8b2004b0f00cd2e/crates/fastrace/src/collector/global_collector.rs
> Sets the reporter and its configuration for the current application.

- (2) For a duration: holds only as "replaceable": a later call replaces the reporter. A scoped
  or guard form is not shown by any source read.

Source: https://raw.githubusercontent.com/fast/fastrace/e1cc8a89a43438034a523050a8b2004b0f00cd2e/crates/fastrace/src/collector/global_collector.rs
> collector.reporter = Some(Box::new(reporter));

- (3) Real and test implementations: holds; the test one is public but hidden from the docs.

Source: https://raw.githubusercontent.com/fast/fastrace/e1cc8a89a43438034a523050a8b2004b0f00cd2e/crates/fastrace/src/collector/console_reporter.rs
> A console reporter that prints span records to the stderr.

Source: https://raw.githubusercontent.com/fast/fastrace/e1cc8a89a43438034a523050a8b2004b0f00cd2e/crates/fastrace/src/collector/mod.rs
> #[doc(hidden)]
> pub use test_reporter::TestReporter;

**3. A stated reason for the name.** No stated rationale found. The changelog records a rename
without a reason:

Source: https://raw.githubusercontent.com/fast/fastrace/e1cc8a89a43438034a523050a8b2004b0f00cd2e/CHANGELOG.md
> Removed `Collector` and replaced it with `Reporter`.

Also looked in: `global_collector.rs`, `console_reporter.rs`, `test_reporter.rs` and `mod.rs`
at the commit; GitHub issue search in `fast/fastrace` for "reporter name" and "rename reporter"
(no results).

### A10. CPython `logging` (v3.15.2; pytest 9.2.0 for `caplog`)

**1. The name.** The component is a `Handler` (class `logging.Handler`), attached to loggers. `basicConfig` adds one to the root logger.

Source: https://raw.githubusercontent.com/python/cpython/v3.15.2/Lib/logging/__init__.py
> Handler instances dispatch logging events to specific destinations.

Source: https://raw.githubusercontent.com/python/peps/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0282.rst
> These Logger objects create **LogRecord** objects which are passed
> to **Handler** objects for output.  Both Loggers and Handlers may

**2. Kind test.**

- (1) Global entry point: holds. The module-level functions route to the root logger, whose handlers do the output.

Source: https://raw.githubusercontent.com/python/cpython/v3.15.2/Lib/logging/__init__.py
> Log a message with severity 'INFO' on the root logger. If the logger has

Source: https://raw.githubusercontent.com/python/cpython/v3.15.2/Lib/logging/__init__.py
> add the handler to the root logger.

- (2) Duration: replaceable, and scoped in the test form. `basicConfig` configures once unless forced. `assertLogs` swaps a logger's handlers for the duration of a `with` block and restores them on exit.

Source: https://raw.githubusercontent.com/python/cpython/v3.15.2/Lib/logging/__init__.py
> This function does nothing if the root logger already has handlers
>     configured, unless the keyword argument *force* is set to ``True``.

Source: https://raw.githubusercontent.com/python/cpython/v3.15.2/Lib/unittest/_log.py
>         self.logger.handlers = self.old_handlers

- (3) Real and test implementations: holds. Real: `StreamHandler`, `FileHandler` and the others PEP 282 lists. Test: `unittest`'s private `_CapturingHandler` (behind `assertLogs`) and pytest's `LogCaptureHandler` (behind the `caplog` fixture).

Source: https://raw.githubusercontent.com/python/peps/11c90dd248b4d144a8ded297c40d14685087730f/peps/pep-0282.rst
> - ``StreamHandler``: A handler for writing to a file-like object.

Source: https://raw.githubusercontent.com/python/cpython/v3.15.2/Lib/unittest/_log.py
>     A logging handler capturing all (raw and formatted) logging output.

Source: https://raw.githubusercontent.com/pytest-dev/pytest/9.2.0/src/_pytest/logging.py
> A logging handler that stores log records and the log text.

**3. Stated reason for the name.** No stated rationale found. Looked in: PEP 282 (whole text; its "Influences" section lists java.util.logging and log4j but gives no reason for the word "Handler"), and the `Handler` docstring in `Lib/logging/__init__.py` at v3.15.2.

### A11. OpenTelemetry Python (opentelemetry-python v1.45.3; specification v1.63.0)

**1. The name.** A `TracerProvider` / `MeterProvider` (the "provider"), installed with `set_tracer_provider` / `set_meter_provider`. The real implementation is called the SDK. The SDK's pluggable output is an "exporter" (traces) or a "metric reader" (metrics).

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-python/v1.45.3/opentelemetry-api/src/opentelemetry/trace/__init__.py
> def set_tracer_provider(tracer_provider: TracerProvider) -> None:

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-python/v1.45.3/opentelemetry-api/src/opentelemetry/metrics/_internal/__init__.py
> def set_meter_provider(meter_provider: MeterProvider) -> None:

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-specification/v1.63.0/specification/overview.md
> The SDK is the implementation of the API provided by the OpenTelemetry project. Within an application, the SDK is installed and managed by the [application owner](glossary.md#application-owner).

**2. Kind test.**

- (1) Global entry point: holds.

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-specification/v1.63.0/specification/trace/api.md
> a global default `TracerProvider`.

- (2) Duration: once per process. Part (2) fails: no scope or restore is shown.

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-python/v1.45.3/opentelemetry-api/src/opentelemetry/trace/__init__.py
>     This can only be done once, a warning will be logged if any further attempt

- (3) Real and test implementations: holds at a different layer. The real provider is the SDK's `TracerProvider`. The named test forms are not providers but plug-ins of the real SDK provider: `InMemorySpanExporter` and `InMemoryMetricReader`.

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-python/v1.45.3/opentelemetry-sdk/src/opentelemetry/sdk/trace/__init__.py
> class TracerProvider(trace_api.TracerProvider):

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-python/v1.45.3/opentelemetry-sdk/src/opentelemetry/sdk/trace/export/in_memory_span_exporter.py
>     This class can be used for testing purposes. It stores the exported spans

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-python/v1.45.3/opentelemetry-sdk/src/opentelemetry/sdk/metrics/_internal/export/__init__.py
>     This is useful for e.g. unit tests.

**3. Stated reason for the name.** Found, in the rename from "Factory"/"Registry" to "Provider" (OTEP 76, carried into the specification by PRs 422 and 449).

Source: https://github.com/open-telemetry/oteps/pull/76#discussion_r364277683
> Factory or Provider are by far much more accurate terms, because they are active, where as registry is passive.

Speaker: yurishkuro, `author_association` MEMBER.

Source: https://github.com/open-telemetry/oteps/pull/76#discussion_r364301193
> I agree that registry is too passive. I can change it to provider. The justification was that a lot of people felt that "Factory" was too oop or java specific.

Speaker: dyladan (the OTEP's author), `author_association` MEMBER.

Source: https://github.com/open-telemetry/oteps/pull/76#discussion_r364359354
> I take issue with "Factory" because it implies something is being built. Nothing about this API demands that the SDK build something new when the factory is called. I believe "Provider" is the best term we have and it is the most literally accurate given what the current specification says.

Speaker: jmacd, `author_association` MEMBER.

Source: https://github.com/open-telemetry/oteps/pull/76#issuecomment-574846369
> Additionally, I previously changed the Factory/Registry wording to Provider given some conversation above and in SIG meetings.

Speaker: dyladan, `author_association` MEMBER.

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/422#issuecomment-578364849
> I'm wondering if we should be strict with regards to this new name (compared to using `Registry` and similar identifiers).

Speaker: carlosalberto, `author_association` CONTRIBUTOR.

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/422#issuecomment-578366881
> It has been discussed in the spec SIG and language agnostic working group. Provider has been the consensus so far.

Speaker: tsloughter (the PR's author), `author_association` MEMBER.

Source: https://github.com/open-telemetry/opentelemetry-specification/pull/449
> - rename factory to provider

No stated rationale found for "SDK", "exporter" or "metric reader".

### A12. Sentry Python SDK (sentry-python 3.0.2)

**1. The name.** A `Client` (`sentry_sdk.Client`), created by `sentry_sdk.init` and set on the global scope. The client sends through a `Transport`. `Hub` is gone in 3.x (see Leads).

Source: https://raw.githubusercontent.com/getsentry/sentry-python/3.0.2/sentry_sdk/_init_implementation.py
>     sentry_sdk.get_global_scope().set_client(client)

Source: https://raw.githubusercontent.com/getsentry/sentry-python/3.0.2/sentry_sdk/client.py
>     The client is internally responsible for capturing the events and

Source: https://raw.githubusercontent.com/getsentry/sentry-python/3.0.2/sentry_sdk/transport.py
>     A transport is used to send an event to sentry.

**2. Kind test.**

- (1) Global entry point: holds. The top-level API routes to the client on the global scope.

Source: https://raw.githubusercontent.com/getsentry/sentry-python/3.0.2/sentry_sdk/api.py
>     return get_current_scope().capture_event(event, hint, scope=scope, **scope_kwargs)

Source: https://raw.githubusercontent.com/getsentry/sentry-python/3.0.2/sentry_sdk/scope.py
>         This checks the current scope, the isolation scope and the global scope for a client.

- (2) Duration: replaceable. `init` sets the client on the global scope, and the older Hub-model page allows re-initialising for tests. `scope.py` also has the context managers `new_scope()`, `use_scope()` and `isolation_scope()`, which restore the original scope after the wrapped code, and `Scope.set_client`. No source read shows a client set inside one of them.

Source: https://raw.githubusercontent.com/getsentry/sentry-docs/f3d9278db58c4611d36b97aec79cef386b6be032/develop-docs/sdk/foundations/state-management/hub-and-scope/index.mdx
> Calling multiple times is permitted (for testing).

(From the developer page for the older Hub model; the 3.0 migration guide replaces the hub with scopes.)

Source: https://raw.githubusercontent.com/getsentry/sentry-python/3.0.2/sentry_sdk/scope.py
>         Sets the client for this scope.

Source: https://raw.githubusercontent.com/getsentry/sentry-python/3.0.2/sentry_sdk/_init_implementation.py
>     sentry_sdk.get_global_scope().set_client(client)

Source: https://raw.githubusercontent.com/getsentry/sentry-python/3.0.2/sentry_sdk/scope.py
>     After the wrapped code is executed, the original scope is restored.

- (3) Real and test implementations: holds at the transport layer, in the SDK's own test suite only. Real: `HttpTransport`. Test: `TestTransport` in `tests/conftest.py`, a no-op. The `capture_events` fixture monkeypatches the real client's transport rather than being a transport.

Source: https://raw.githubusercontent.com/getsentry/sentry-python/3.0.2/sentry_sdk/transport.py
> class HttpTransport(BaseHttpTransport):

Source: https://raw.githubusercontent.com/getsentry/sentry-python/3.0.2/tests/conftest.py
> class TestTransport(Transport):

Source: https://raw.githubusercontent.com/getsentry/sentry-python/3.0.2/tests/conftest.py
>         monkeypatch.setattr(test_client.transport, "capture_envelope", append_event)

**3. Stated reason for the name.** No stated rationale found. Looked in:
- `MIGRATION_GUIDE.md` at 3.0.2 (searched "Hub", "Transport");
- the developer page `hub-and-scope/index.mdx`;
- the docstrings of `Client`, `Transport` and `Scope`;
- GitHub search in getsentry/sentry-python for "rename Hub Scope naming" and "transport rename" (no naming discussion in the results).

### A13. structlog (26.1.0)

**1. The name.** `structlog.configure` sets global defaults: `processors`, `wrapper_class`, `logger_factory`. The object that does the output is the "wrapped logger", produced by the "logger factory".

Source: https://raw.githubusercontent.com/hynek/structlog/26.1.0/docs/glossary.md
>     The logger that is wrapped by *structlog* and that is responsible for the actual output.

Source: https://raw.githubusercontent.com/hynek/structlog/26.1.0/docs/configuration.md
> Therefore you don't configure a class; you configure a *factory* using the `logger_factory` keyword.

**2. Kind test.**

- (1) Global entry point: holds.

Source: https://raw.githubusercontent.com/hynek/structlog/26.1.0/src/structlog/_config.py
>     Configures the **global** defaults.

- (2) Duration: replaceable (it can be called several times, and `reset_defaults` undoes it). The test form is scoped: `capture_logs` replaces the processor chain, not the wrapped logger, for the duration of a `with` block.

Source: https://raw.githubusercontent.com/hynek/structlog/26.1.0/src/structlog/_config.py
>     Use `reset_defaults` to undo your changes.

Source: https://raw.githubusercontent.com/hynek/structlog/26.1.0/src/structlog/testing.py
>     while it is active. Disables all configured processors for the duration

- (3) Real and test implementations: holds. Real wrapped loggers: `structlog.PrintLogger`, or the standard library's `logging.Logger`. Test forms: `LogCapture` (a processor), `capture_logs`, and the wrapped loggers `ReturnLogger` and `CapturingLogger`.

Source: https://raw.githubusercontent.com/hynek/structlog/26.1.0/docs/glossary.md
>     By default it's a {class}`structlog.PrintLogger` for native logging.

Source: https://raw.githubusercontent.com/hynek/structlog/26.1.0/src/structlog/testing.py
>     This is nicer than `ReturnLogger` for unit tests because the bound logger

**3. Stated reason for the name.** No stated rationale found. Looked in: `docs/glossary.md`, `docs/configuration.md` and `src/structlog/testing.py` at 26.1.0, and GitHub search in hynek/structlog for "wrapped logger name".

### A14. Django (6.1.3)

**1. The name.** A "backend": the email backend (`django.core.mail.backends.*.EmailBackend`), configured through `MAILERS` (new in 6.1; `EMAIL_BACKEND` is deprecated). Cache backends are configured through `CACHES`.

Source: https://raw.githubusercontent.com/django/django/6.1.3/docs/topics/email.txt
> Django abstracts the email sending process into an "email backend" class.

Source: https://raw.githubusercontent.com/django/django/6.1.3/docs/topics/email.txt
> The actual sending of an email is handled by the email backend.

Source: https://raw.githubusercontent.com/django/django/6.1.3/docs/releases/6.1.txt
> The new :setting:`MAILERS` setting supports configuring multiple email backends

**2. Kind test.**

- (1) Global entry point: holds. The module-level sending functions hand messages to the configured backend.

Source: https://raw.githubusercontent.com/django/django/6.1.3/docs/topics/email.txt
> :ref:`email backend <topic-email-backends>` is then responsible for sending the

- (2) Duration: the test runner replaces it for the whole test run. `override_settings` or `SimpleTestCase.settings()` replace it per test.

Source: https://raw.githubusercontent.com/django/django/6.1.3/django/test/utils.py
>     Perform global pre-test setup, such as installing the instrumented template
>     renderer and setting the email backend to the locmem email backend.

Source: https://raw.githubusercontent.com/django/django/6.1.3/docs/topics/testing/tools.txt
> For testing purposes it's often useful to change a setting temporarily and

- (3) Real and test implementations: holds for email. Real: the SMTP backend. Test: the locmem `EmailBackend`. For caches, `LocMemCache` is documented as the default cache, not as a test form.

Source: https://raw.githubusercontent.com/django/django/6.1.3/docs/topics/email.txt
>             "BACKEND": "django.core.mail.backends.smtp.EmailBackend",

Source: https://raw.githubusercontent.com/django/django/6.1.3/django/core/mail/backends/locmem.py
>     An email backend for use during test sessions.

Source: https://raw.githubusercontent.com/django/django/6.1.3/docs/topics/cache.txt
> This is the default cache if another is not specified in your settings file. If

**3. Stated reason for the name.** No stated rationale found. Looked in:
- `docs/topics/email.txt` and `docs/topics/cache.txt` at 6.1.3;
- `docs/releases/6.1.txt` at 6.1.3. Its `MAILERS` note gives a design reason ("similar to existing mechanisms for CACHES, DATABASES"), not a reason for either word;
- GitHub search in django/django for "MAILERS". This finds pull requests only: Django's tickets live on Trac, which was not searched.

### A15. OpenFeature (python-sdk v0.11.0; specification v0.9.0)

**1. The name.** A "provider" (`FeatureProvider`), installed with `api.set_provider`.

Source: https://raw.githubusercontent.com/open-feature/python-sdk/v0.11.0/openfeature/api.py
> def set_provider(provider: FeatureProvider, domain: str | None = None) -> None:

Source: https://raw.githubusercontent.com/open-feature/spec/v0.9.0/specification/glossary.md
> An SDK-compliant implementation which resolves flag values from a particular flag management system, allowing the use of the [Evaluation API](./sections/01-flag-evaluation.md#13-flag-evaluation) as an abstraction for the system in question.

**2. Kind test.**

- (1) Global entry point: holds. The API is a global singleton holding the registered provider.

Source: https://raw.githubusercontent.com/open-feature/spec/v0.9.0/specification/sections/01-flag-evaluation.md
> It's important that multiple instances of the `API` not be active, so that state stored therein, such as the registered `provider`, static global `evaluation context`, and globally configured `hooks` allow the `API` to behave predictably.

- (2) Duration: replaceable. `shutdown` resets to a no-op provider, which the specification calls useful for tests. The Python SDK also has `clear_providers`. No scoped install is shown.

Source: https://raw.githubusercontent.com/open-feature/spec/v0.9.0/specification/sections/01-flag-evaluation.md
> It also provides a means of resetting the API object to its default state, removing all hooks, event handlers, evaluation context, transaction context propagators, providers, and setting a "No-op provider"; this is useful for testing purposes.

- (3) Real and test implementations: in part. Real: the specification describes providers that wrap a vendor SDK, but no real provider was fetched by name. Test: `InMemoryProvider`.

Source: https://raw.githubusercontent.com/open-feature/spec/v0.9.0/specification/appendix-a-included-utilities.md
> The in-memory provider is intended to be used for testing; SDK consumers may use it for their use cases.

Source: https://raw.githubusercontent.com/open-feature/python-sdk/v0.11.0/openfeature/provider/in_memory_provider.py
> class InMemoryProvider(AbstractProvider):

**3. Stated reason for the name.** No stated rationale found. Looked in:
- the specification's `glossary.md`, `sections/02-providers.md` and appendix A at v0.9.0;
- GitHub search in open-feature/spec for "rename provider", "provider terminology", "naming provider" and "provider name". The results (issues 325 and 460) concern naming individual providers, not the word;
- the same queries in open-feature/ofep.

### A16. SLF4J (Java; v_2.0.20; slf4j.org pages unpinnable, read 2026-12-02 UTC)

**1. The name.** A "provider" (`org.slf4j.spi.SLF4JServiceProvider`). In 1.7 and earlier it was called a "binding" (`org.slf4j.impl.StaticLoggerBinder`).

Source: https://slf4j.org/manual.html
> SLF4J bindings are called providers. Nevertheless, the general

Source: https://slf4j.org/manual.html
> several jar files referred to as "providers", with each provider

Source: https://raw.githubusercontent.com/qos-ch/slf4j/v_2.0.20/slf4j-api/src/main/java/org/slf4j/spi/SLF4JServiceProvider.java
>  * <p>It replaces the old static-binding mechanism used in SLF4J versions 1.0.x to 1.7.x.

**2. Kind test.**

- (1) Global entry point: holds. The static `LoggerFactory` finds the provider.

Source: https://slf4j.org/manual.html
> As mentioned previously, SLF4J is intended as a facade for

Source: https://raw.githubusercontent.com/qos-ch/slf4j/v_2.0.20/slf4j-api/src/main/java/org/slf4j/LoggerFactory.java
>             serviceLoader = ServiceLoader.load(SLF4JServiceProvider.class, classLoaderOfLoggerFactory);

- (2) Duration: once per process, chosen from the class path at initialisation. Part (2) fails. `LoggerFactory.reset()` exists, but it is package-private and internal, so code outside `org.slf4j` cannot call it.

Source: https://raw.githubusercontent.com/qos-ch/slf4j/v_2.0.20/slf4j-api/src/main/java/org/slf4j/LoggerFactory.java
>      * testing purposes. This method is internal. It can be modified, renamed or

- (3) Real and test implementations: in part. Real: the logback, reload4j and JUL providers. The project ships `slf4j-nop` (`NOPServiceProvider`) and `slf4j-simple`, but neither is described as a test implementation. No capturing test provider is in the v_2.0.20 tree, listed and filtered for "TestLogger", "testing" and "Reporter".

Source: https://slf4j.org/manual.html
> SLF4J bindings/providers external to the SLF4J project, e.g. logback which implements

Source: https://raw.githubusercontent.com/qos-ch/slf4j/v_2.0.20/slf4j-nop/src/main/java/org/slf4j/nop/NOPServiceProvider.java
> public class NOPServiceProvider implements SLF4JServiceProvider {

**3. Stated reason for the name.** The FAQ states what each word denotes: an artifact is named after the mechanism class it contains. It gives no reason for choosing "provider" over another word. The 1.8.0-beta0 news entry gives a design reason for the change (Java 9 split packages), not a naming reason. Speaker: the project's FAQ and news pages; no author is named on either page.

Source: https://slf4j.org/faq.html
> An SLF4J binding and a provider designate the same

Source: https://slf4j.org/faq.html
>     containing a StaticLoggerBinder class is called a

Source: https://slf4j.org/faq.html
>     SLF4JServiceProvider interface is called a

Source: https://slf4j.org/news.html
>    slf4j 1.8.0-beta0 "providers" will no longer act as 1.7.x/1.6.x

Also looked in: `codes.html`, `news.html` (searched "provider", "renam"), and GitHub search in qos-ch/slf4j for "provider binding rename" (no results).

### A17. zap (Go; v1.28.0)

**1. The name.** `zapcore.Core`, renamed from `zapcore.Facility` before 1.0.

Source: https://raw.githubusercontent.com/uber-go/zap/v1.28.0/zapcore/core.go
> // Core is a minimal, fast logger interface. It's designed for library authors

**2. Kind test.**

- (1) Global entry point: holds through the `Logger`, not the `Core` itself. The globals (`zap.L()`, `zap.S()`) hold a `*Logger`, and a `Logger` is built on a `Core`.

Source: https://raw.githubusercontent.com/uber-go/zap/v1.28.0/FAQ.md
> logger := zap.New(core)

- (2) Duration: replaceable and restorable. `ReplaceGlobals` returns a function that restores the previous globals.

Source: https://raw.githubusercontent.com/uber-go/zap/v1.28.0/global.go
> // ReplaceGlobals replaces the global Logger and SugaredLogger, and returns a
> // function to restore the original values. It's safe for concurrent use.

- (3) Real and test implementations: holds. Real: the core that `zapcore.NewCore` builds. Test: `zaptest/observer.New`, which returns a `Core` and `*ObservedLogs`.

Source: https://raw.githubusercontent.com/uber-go/zap/v1.28.0/FAQ.md
> core := zapcore.NewCore(

Source: https://raw.githubusercontent.com/uber-go/zap/v1.28.0/zaptest/observer/observer.go
> // New creates a new Core that buffers logs in memory (without any encoding).
> // It's particularly useful in tests.

**3. Stated reason for the name.** Found, in PR 291, "Rename Facility to Core" (merged 2017-02-14).

Source: https://github.com/uber-go/zap/pull/291
> Rename zapcore.Facility to zapcore.Core, which is a bit more evocative.

Speaker: akshayjshah (the PR's author), `author_association` CONTRIBUTOR.

Source: https://github.com/uber-go/zap/pull/291#issuecomment-279657148
> I'm not sure I love `Core`, but I'm almost at a loss for what to call it. `Facility` is still nice, what about `Pusher` or `Endpoint`?

Speaker: bufdev, `author_association` CONTRIBUTOR.

Source: https://github.com/uber-go/zap/pull/291#issuecomment-279786032
> I'd prefer to go with a name that clearly indicates that it's the primary type in the `zapcore` package. `Pusher` and `Endpoint` sound a bit too much like networking/RPC to me, and `Facility` is a bit vague.

Speaker: akshayjshah, `author_association` CONTRIBUTOR.

Source: https://github.com/uber-go/zap/pull/291#issuecomment-279786032
> Agreed that this is hard. IMO `zapcore.Logger` is the most precise, but will be *very* confusing for users.

The CHANGELOG's 1.0.0-rc.1 entry introduces `zapcore.Core` without giving a reason for the name:

Source: https://raw.githubusercontent.com/uber-go/zap/v1.28.0/CHANGELOG.md
> * The `zapcore.Core` type makes it easy for third-party packages to use zap's

Also looked in: `FAQ.md` at v1.28.0; PR 201 "Refactor zap around Facility" (fetched; its body gives no reason for "Facility"); GitHub search in uber-go/zap for "Facility Core", "rename Facility", "zapcore" and "rename to Core".

### A18. Go `log/slog` (go1.27.4; design doc at golang/proposal@83ee2aa)

**1. The name.** `slog.Handler`.

Source: https://raw.githubusercontent.com/golang/go/go1.27.4/src/log/slog/handler.go
> // A Handler handles log records produced by a Logger.

Source: https://raw.githubusercontent.com/golang/proposal/83ee2aaf9fdcc1a1cf4bb4d20216fc979635cf04/design/56345-structured-logging.md
> A `Handler` describes the logging backend.

**2. Kind test.**

- (1) Global entry point: holds through the `Logger`. `SetDefault` takes a `*Logger`, whose `Handler` receives the output of the top-level functions.

Source: https://raw.githubusercontent.com/golang/go/go1.27.4/src/log/slog/logger.go
> // SetDefault makes l the default [Logger], which is used by
> // the top-level functions [Info], [Debug] and so on.

- (2) Duration: replaceable. `SetDefault` stores `l` over the previous default and has no once-only guard, so it may be called again; no restore function or scope is provided. The design doc expects installation once, in `main`.

Source: https://raw.githubusercontent.com/golang/proposal/83ee2aaf9fdcc1a1cf4bb4d20216fc979635cf04/design/56345-structured-logging.md
> then the application can create a single handler and install it once

Source: https://raw.githubusercontent.com/golang/go/go1.27.4/src/log/slog/logger.go
> 	defaultLogger.Store(l)

- (3) Real and test implementations: in part. Real: `TextHandler`, `JSONHandler`. The standard library has `DiscardHandler`, which is not described as a test form. `testing/slogtest` tests Handler implementations and is not itself a handler. A test handler writing to `testing.TB` is an open proposal (golang/go#80138), not in the release.

Source: https://raw.githubusercontent.com/golang/go/go1.27.4/src/log/slog/handler.go
> // DiscardHandler discards all log output.

Source: https://raw.githubusercontent.com/golang/go/go1.27.4/src/testing/slogtest/slogtest.go
> // Package slogtest implements support for testing implementations of log/slog.Handler.

Source: https://github.com/golang/go/issues/80138
> Add a `slog.Handler` to the standard library whose log output is written to a

**3. Stated reason for the name.** No stated rationale found. Looked in: the design doc `56345-structured-logging.md` (searched "name", "naming", "called", "Handler"), the `Handler` doc comment at go1.27.4, and GitHub search in golang/go for "log/slog Handler name" and "slog Handler name \"Handler\" naming proposal".

### A19. Micrometer (Java; v1.18.0; installed-backend side only)

**1. The name.** A `MeterRegistry`. The global one is `Metrics.globalRegistry`, a `CompositeMeterRegistry` to which registries are added.

Source: https://raw.githubusercontent.com/micrometer-metrics/micrometer/v1.18.0/micrometer-core/src/main/java/io/micrometer/core/instrument/MeterRegistry.java
>  * Creates and manages your application's set of meters. Exporters use the meter registry

Source: https://raw.githubusercontent.com/micrometer-metrics/micrometer/v1.18.0/micrometer-core/src/main/java/io/micrometer/core/instrument/Metrics.java
>     public static final CompositeMeterRegistry globalRegistry = new CompositeMeterRegistry();

**2. Kind test.**

- (1) Global entry point: holds.

Source: https://raw.githubusercontent.com/micrometer-metrics/micrometer/v1.18.0/micrometer-core/src/main/java/io/micrometer/core/instrument/Metrics.java
>  * Generator of meters bound to a static global composite registry. For use especially in

- (2) Duration: registries are added and removed. No scope is shown.

Source: https://raw.githubusercontent.com/micrometer-metrics/micrometer/v1.18.0/micrometer-core/src/main/java/io/micrometer/core/instrument/Metrics.java
>      * Add a registry to the global composite registry.

Source: https://raw.githubusercontent.com/micrometer-metrics/micrometer/v1.18.0/micrometer-core/src/main/java/io/micrometer/core/instrument/Metrics.java
>      * Remove a registry from the global composite registry. Removing a registry does not

- (3) Real and test implementations: holds. Real: a backend-specific registry, for example `PrometheusMeterRegistry`. Test: `SimpleMeterRegistry`.

Source: https://raw.githubusercontent.com/micrometer-metrics/micrometer/v1.18.0/implementations/micrometer-registry-prometheus/src/main/java/io/micrometer/prometheusmetrics/PrometheusMeterRegistry.java
> public class PrometheusMeterRegistry extends MeterRegistry {

Source: https://raw.githubusercontent.com/micrometer-metrics/micrometer/v1.18.0/micrometer-core/src/main/java/io/micrometer/core/instrument/simple/SimpleMeterRegistry.java
>  * A minimal meter registry implementation primarily used for tests.

**3. Stated reason for the name.** No stated rationale found. Looked in: the Javadoc of `MeterRegistry`, `Metrics` and `SimpleMeterRegistry` at v1.18.0, and GitHub search in micrometer-metrics/micrometer for "\"MeterRegistry\" name why registry" and "rename registry".

### A20. Log4j 2 (Java; rel/2.26.1)

**1. The name.** Two layers. Behind the Log4j API facade sits a logging implementation, found through a "provider" (`org.apache.logging.log4j.spi.Provider`). Log4j Core is the reference implementation. Inside Log4j Core, output goes to an `Appender`.

Source: https://raw.githubusercontent.com/apache/logging-log4j2/rel/2.26.1/log4j-api/src/main/java/org/apache/logging/log4j/spi/Provider.java
>  * Service class used to bind the Log4j API with an implementation.

Source: https://raw.githubusercontent.com/apache/logging-log4j2/rel/2.26.1/src/site/antora/modules/ROOT/pages/manual/installation.adoc
> Log4j Core is the reference logging implementation of the Log4j project.

Source: https://raw.githubusercontent.com/apache/logging-log4j2/rel/2.26.1/src/site/antora/modules/ROOT/pages/manual/appenders.adoc
> Appenders are responsible for delivering log events to their destination.

**2. Kind test.**

- (1) Global entry point: holds. `LogManager.getLogger()` returns loggers, and a `log()` call runs through to the appender.

Source: https://raw.githubusercontent.com/apache/logging-log4j2/rel/2.26.1/src/site/antora/modules/ROOT/pages/manual/architecture.adoc
> The `Logger` itself performs no direct actions.

Source: https://raw.githubusercontent.com/apache/logging-log4j2/rel/2.26.1/src/site/antora/modules/ROOT/pages/manual/architecture.adoc
> * A typical `log()` call triggers a chain of invocations through classes `Logger`, `LoggerConfig`, `AppenderControl`, `Appender`, and `AbstractManager` in order

- (2) Duration: the provider is selected once, at first use, by the `log4j.provider` property or the service loader, so part (2) fails for the provider. The `LoggerContextFactory` the provider supplies is replaceable at runtime through the public `LogManager.setFactory`, which its docs discourage after startup. For appenders, not shown by any source read.

Source: https://raw.githubusercontent.com/apache/logging-log4j2/rel/2.26.1/src/site/antora/modules/ROOT/pages/manual/installation.adoc
> log4j.provider = org.apache.logging.log4j.simple.internal.SimpleProvider

Source: https://raw.githubusercontent.com/apache/logging-log4j2/rel/2.26.1/log4j-api/src/main/java/org/apache/logging/log4j/util/ProviderUtil.java
>      * Guards the ProviderUtil singleton instance from lazy initialization.

Source: https://raw.githubusercontent.com/apache/logging-log4j2/rel/2.26.1/log4j-api/src/main/java/org/apache/logging/log4j/LogManager.java
>             ProviderUtil.getProvider().getLoggerContextFactory();

Source: https://raw.githubusercontent.com/apache/logging-log4j2/rel/2.26.1/log4j-api/src/main/java/org/apache/logging/log4j/LogManager.java
>      * Thus, an alternative LoggerContextFactory can be set at runtime.

- (3) Real and test implementations: holds for appenders. Real: `FileAppender`, `RollingFileAppender`, the Socket Appender and others the appenders manual names. Test: `ListAppender` in `log4j-core-test`. No test provider is shown.

Source: https://raw.githubusercontent.com/apache/logging-log4j2/rel/2.26.1/src/site/antora/modules/ROOT/pages/manual/appenders.adoc
> [[FileAppender]][[MemoryMappedFileAppender]][[RandomAccessFileAppender]]Single file appenders:::

Source: https://raw.githubusercontent.com/apache/logging-log4j2/rel/2.26.1/log4j-core-test/src/main/java/org/apache/logging/log4j/core/test/appender/ListAppender.java
>  * This appender is primarily used for testing. Use in a real environment is discouraged as the

**3. Stated reason for the name.** No stated rationale found. Looked in: `Appender.java`, `spi/Provider.java`, `manual/appenders.adoc`, `manual/architecture.adoc` and `manual/installation.adoc` at rel/2.26.1, and GitHub search in apache/logging-log4j2 for "appender name why".

### A21. Logback (Java; v_1.6.8)

**1. The name.** `ch.qos.logback.core.Appender`.

Source: https://raw.githubusercontent.com/qos-ch/logback/v_1.6.8/logback-core/src/main/java/ch/qos/logback/core/Appender.java
>  * Contract for components responsible for delivering logging events to their

**2. Kind test.**

- (1) Global entry point: in part. Logback is reached through SLF4J's static `LoggerFactory` (A16), and a `LoggerContext` manages its appenders. No source read shows how an appender is attached behind that entry point.

Source: https://raw.githubusercontent.com/qos-ch/logback/v_1.6.8/logback-core/src/main/java/ch/qos/logback/core/Appender.java
>  * <p>Implementations are typically configured and managed by a LoggerContext.

- (2) Duration: not shown by any source read.

- (3) Real and test implementations: in part. No real appender was fetched by name. `ListAppender` is a list-backed appender, but no source read describes it as a test form.

Source: https://raw.githubusercontent.com/qos-ch/logback/v_1.6.8/logback-core/src/main/java/ch/qos/logback/core/read/ListAppender.java
> public class ListAppender<E> extends AppenderBase<E> {

**3. Stated reason for the name.** No stated rationale found. Looked in: `Appender.java` and `read/ListAppender.java` at v_1.6.8, and GitHub search in qos-ch/logback for "appender naming".

## B. The object definitions are declared against

### B1. Prometheus Python client, `CollectorRegistry` and `REGISTRY` (v0.26.0)

**Name.** The class is `CollectorRegistry`; the default instance is the module-level
`REGISTRY`; each metric takes a `registry=` argument defaulting to it.

Source: https://raw.githubusercontent.com/prometheus/client_python/v0.26.0/prometheus_client/registry.py
> class CollectorRegistry:
>     """Metric collector registry.

Source: https://raw.githubusercontent.com/prometheus/client_python/v0.26.0/prometheus_client/registry.py
> REGISTRY = CollectorRegistry(auto_describe=True)

Source: https://raw.githubusercontent.com/prometheus/client_python/v0.26.0/prometheus_client/metrics.py
> registry: Optional[CollectorRegistry] = REGISTRY,

**Kind test.** Part 1 holds: `REGISTRY` is a module-level instance (quoted above). Part 2
holds; the cross-language guidance for client libraries requires it:

Source: https://raw.githubusercontent.com/prometheus/docs/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/instrumenting/writing_clientlibs.md
> There MUST be a default CollectorRegistry, the standard metrics MUST by default
> implicitly register into it with no special work required by the user.

Part 3 fails: nothing is bound onto the registry; the registry is handed to an exposition
"bridge":

Source: https://raw.githubusercontent.com/prometheus/docs/9124693ff7c4fbd447c53af355dfd7c224a8f7c0/docs/instrumenting/writing_clientlibs.md
> Data is exposed by passing a CollectorRegistry to a
> class/method/function "bridge", which returns the metrics in a format

**Stated reason for the name.** No stated rationale found. Looked in: `writing_clientlibs.md`
at the pin above (it says what a CollectorRegistry does, not why it is so called); the
`CollectorRegistry` docstring; GitHub issue search of `prometheus/client_python` for
`CollectorRegistry name`.

### B2. Prometheus Go client, `Registry`, `Registerer` and `DefaultRegisterer` (v1.25.0)

**Name.** `Registry` is the concrete type; `Registerer` and `Gatherer` are the interfaces
for its two halves; the globals are `DefaultRegisterer` and `DefaultGatherer`;
`MustRegister` is the package-level convenience function.

Source: https://raw.githubusercontent.com/prometheus/client_golang/v1.25.0/prometheus/registry.go
> // Registry registers Prometheus collectors, collects their metrics, and gathers
> // them into MetricFamilies for exposition.

Source: https://raw.githubusercontent.com/prometheus/client_golang/v1.25.0/prometheus/registry.go
> // Registerer is the interface for the part of a registry in charge of
> // registering and unregistering.

Source: https://raw.githubusercontent.com/prometheus/client_golang/v1.25.0/prometheus/registry.go
> // MustRegister registers the provided Collectors with the DefaultRegisterer and

**Kind test.** Part 1 holds: package-level variables, which the doc comment says may be
changed "with caution":

Source: https://raw.githubusercontent.com/prometheus/client_golang/v1.25.0/prometheus/registry.go
> 	DefaultRegisterer Registerer = defaultRegistry

Source: https://raw.githubusercontent.com/prometheus/client_golang/v1.25.0/prometheus/registry.go
> // registered. This approach to keep default instances as global state mirrors
> // the approach of other packages in the Go standard library.

Part 2 holds (the `MustRegister` line above). Part 3 fails: the registry is passed to the
HTTP handler for exposition; nothing is bound onto it:

Source: https://raw.githubusercontent.com/prometheus/client_golang/v1.25.0/prometheus/doc.go
> //		// Expose metrics and custom registry via an HTTP server

The `Registerer` interface's doc comment names substitution for tests:

Source: https://raw.githubusercontent.com/prometheus/client_golang/v1.25.0/prometheus/registry.go
> // directly). In that way, they are free to use custom Registerer implementation
> // (e.g. for testing purposes).

**Stated reason for the name.** No stated rationale found. Looked in: `registry.go` and
`doc.go` at the pin; GitHub search of `prometheus/client_golang` pull requests for
`Registerer Gatherer` (#2183, a 2026 documentation change, and #385, `promauto`; neither
discusses the names).

### B3. Rust `prometheus` crate, `Registry` and `default_registry()` (0.14.0)

**Name.** `Registry`, with a global default reached through `default_registry()` and the
package-level `register()`.

Source: https://raw.githubusercontent.com/tikv/rust-prometheus/v0.14.0/src/registry.rs
> /// A struct for registering Prometheus collectors, collecting their metrics, and gathering
> /// them into `MetricFamilies` for exposition.

**Kind test.** Part 1 holds:

Source: https://raw.githubusercontent.com/tikv/rust-prometheus/v0.14.0/src/registry.rs
> /// Default registry (global static).
> pub fn default_registry() -> &'static Registry {

Part 2 holds:

Source: https://raw.githubusercontent.com/tikv/rust-prometheus/v0.14.0/src/registry.rs
> /// Registers a new [`Collector`] to be included in metrics collection. It

Part 3: not shown by any source read. The default registry is built in a `lazy_static!`
initialiser with a process collector registered; no source read binds an exporter or
backend onto it.

**Stated reason for the name.** No stated rationale found. Looked in: `src/registry.rs` at
the pin.

### B4. Rust `prometheus-client` crate, `Registry` (0.26.0)

**Name.** `Registry`.

Source: https://raw.githubusercontent.com/prometheus/client_rust/v0.26.0/src/registry.rs
> /// A metric registry.

**Kind test.** Part 1 fails: no static, global or default registry appears in
`registry.rs`, and its example creates one locally:

Source: https://raw.githubusercontent.com/prometheus/client_rust/v0.26.0/src/registry.rs
> /// // Create a metric registry.
> /// let mut registry = Registry::default();

Part 2 holds. Part 3 fails: the registry is passed to an encoder.

Source: https://raw.githubusercontent.com/prometheus/client_rust/v0.26.0/src/registry.rs
> /// First off one registers metrics with the registry via
> /// [`Registry::register`]. Later on the [`Registry`] is passed to an encoder

**Stated reason for the name.** No stated rationale found. Looked in: `src/registry.rs` at
the pin; GitHub search of `prometheus/client_rust` for `registry name in:title` (#373 and
#155, both about metric names, not the type's).

### B5. OpenTelemetry specification, `MeterProvider` and `Meter` (v1.63.0)

**Name.** `MeterProvider` gives out `Meter`s; a `Meter` creates instruments.

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-specification/v1.63.0/specification/metrics/api.md
> `Meter`s can be accessed with a `MeterProvider`.

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-specification/v1.63.0/specification/metrics/api.md
> The meter is responsible for creating [Instruments](#instrument).

**Kind test.** Part 1 holds for `MeterProvider`, as a SHOULD:

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-specification/v1.63.0/specification/metrics/api.md
> Thus, the API SHOULD provide a way to set/register and access a global default
> `MeterProvider`.

Part 2 holds, through the `Meter` the provider hands out:

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-specification/v1.63.0/specification/metrics/api.md
> Instruments are associated with the Meter during creation.

Part 3 holds within one SDK provider that offers configuration updates, which the
specification permits but does not require (a MAY), and is unspecified across the global set.
Where an SDK `MeterProvider` does offer them, configuration added later (such as a
`MetricReader`) must reach meters already handed out:

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-specification/v1.63.0/specification/metrics/sdk.md
> The `MeterProvider` MAY provide methods to update the configuration. If
> configuration is updated (e.g., adding a `MetricReader`), the updated
> configuration MUST also apply to all already returned `Meters` (i.e. it MUST NOT
> matter whether a `Meter` was obtained from the `MeterProvider` before or after
> the configuration change).

Whether a `Meter` obtained from the global default before a provider is set binds to it
later is not specified; an issue raising this was closed as not planned on 2026-08-29:

Source: https://github.com/open-telemetry/opentelemetry-specification/issues/3068
> This does not specify the API behavior when an "access" is made prior to a global being set.

(`MrAlias`, `author_association` CONTRIBUTOR; the issue's table records Go and Python as
returning a delegating no-op, and Java, JS and Ruby as returning a no-op without
delegation.) The language APIs read here differ: B6 and B7.

**Stated reason for the name.** Found, for "Provider" over "Registry" and "Factory". The
names were settled in OTEP 76 (`text/0016-named-tracers.md`), whose draft had changed
`TracerFactory` / `MeterFactory` to `TracerRegistry` / `MeterRegistry`. The review comments
and the specification pull requests that followed are quoted in A11. No reason for the word "Meter"
itself was found; looked in OTEP 76's review comments and the specification glossary at
v1.63.0 (`specification/glossary.md`, which defines "Meter Name" but not the word).

### B6. OpenTelemetry Python API, `MeterProvider`, `Meter`, `get_meter` (v1.45.3)

**Name.** `MeterProvider`, `Meter`, the functions `get_meter`, `set_meter_provider` and
`get_meter_provider`, and the private `_ProxyMeterProvider` and `_ProxyMeter`.

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-python/v1.45.3/opentelemetry-api/src/opentelemetry/metrics/_internal/__init__.py
> The :class:`.MeterProvider` provides users access to the :class:`.Meter` which in
> turn is used to create :class:`.Instrument` objects.

**Kind test.** Part 1 holds: a module-level proxy provider is returned until a real one is
set.

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-python/v1.45.3/opentelemetry-api/src/opentelemetry/metrics/_internal/__init__.py
> _PROXY_METER_PROVIDER = _ProxyMeterProvider()

Part 2 holds:

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-python/v1.45.3/opentelemetry-api/src/opentelemetry/metrics/_internal/__init__.py
>     meter = get_meter("example-meter")
>     counter = meter.create_counter("example-counter")

Part 3 holds: a meter obtained before a provider is set is later given a real backing
meter, and its instruments real backing instruments.

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-python/v1.45.3/opentelemetry-api/src/opentelemetry/metrics/_internal/__init__.py
>         # gives all proxies real instruments off the newly set meter provider
>         _PROXY_METER_PROVIDER.on_set_meter_provider(meter_provider)

Setting is once per process:

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-python/v1.45.3/opentelemetry-api/src/opentelemetry/metrics/_internal/__init__.py
>     This can only be done once, a warning will be logged if any further attempt
>     is made.

**Stated reason for the name.** As B5 (the specification's names); no Python-specific
reason found. Looked in: the module docstring at the pin.

### B7. OpenTelemetry Rust API, `MeterProvider`, `Meter`, `global::meter` (opentelemetry 0.33.1)

**Name.** The trait `MeterProvider`, the struct `Meter`, and the functions
`global::set_meter_provider`, `global::meter_provider` and `global::meter`.

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-rust/opentelemetry-0.33.1/opentelemetry/src/global/metrics.rs
> /// The global `MeterProvider` singleton.

**Kind test.** Part 1 holds (the static singleton above). Part 2 holds, through `Meter` as
in B5. Part 3 fails for the global: a meter obtained before the provider is set does not
follow a later one.

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-rust/opentelemetry-0.33.1/opentelemetry/src/global/metrics.rs
> /// If the global [`MeterProvider`] is changed after getting [`Meter`] instances from these calls, the [`Meter`] instances returned will not reflect the change.

**Stated reason for the name.** As B5; no Rust-specific reason found. Looked in:
`src/global/metrics.rs` at the pin.

### B8. SQLAlchemy Core, `MetaData` and `create_all(bind)` (rel_2_1_9)

**Name.** `MetaData`; a `Table` takes it as its second argument; `MetaData.create_all(bind)`
creates the tables through a `Connection` or `Engine`.

Source: https://raw.githubusercontent.com/sqlalchemy/sqlalchemy/rel_2_1_9/lib/sqlalchemy/sql/schema.py
> class MetaData(HasSchemaAttr):
>     """A collection of :class:`_schema.Table`
>     objects and their associated schema

**Kind test.** Part 1 holds in the documented usage (`metadata_obj = MetaData()` at module
level); nothing requires it.

Source: https://raw.githubusercontent.com/sqlalchemy/sqlalchemy/rel_2_1_9/doc/build/core/metadata.rst
> A collection of metadata entities is stored in an object aptly named

Part 2 holds:

Source: https://raw.githubusercontent.com/sqlalchemy/sqlalchemy/rel_2_1_9/doc/build/core/metadata.rst
> primary arguments are the table name, then the
> :class:`~sqlalchemy.schema.MetaData` object which it will be associated with.

Part 3 fails in 2.x. Binding an engine to `MetaData` was removed; the engine is passed to
each operation instead:

Source: https://raw.githubusercontent.com/sqlalchemy/sqlalchemy/rel_2_1_9/doc/build/changelog/migration_20.rst
>     metadata_obj = MetaData(bind=engine)  # no longer supported

Source: https://raw.githubusercontent.com/sqlalchemy/sqlalchemy/rel_2_1_9/lib/sqlalchemy/sql/schema.py
>         bind: _CreateDropBind,

The class docstring at the pin still speaks of "an optional binding to an `Engine`", which
the migration notes above say was removed.

**Stated reason for the name.** The project's glossary explains the term and cites
Fowler's "Metadata Mapping" (project documentation; no individual speaker):

Source: https://raw.githubusercontent.com/sqlalchemy/sqlalchemy/rel_2_1_9/doc/build/glossary.rst
>         The term "metadata" generally refers to "data that describes data";
>         data that itself represents the format and/or structure of some other
>         kind of data.

Source: https://raw.githubusercontent.com/sqlalchemy/sqlalchemy/rel_2_1_9/doc/build/glossary.rst
>             `Metadata Mapping (via Martin Fowler) <https://www.martinfowler.com/eaaCatalog/metadataMapping.html>`_

This defines the word; no source read says why it was chosen for the class. Also looked:
GitHub search of `sqlalchemy/sqlalchemy` for `"MetaData" rename in:title` (only #5413,
`tometadata` to `to_metadata`).

### B9. SQLAlchemy ORM, `registry` and `DeclarativeBase` (rel_2_1_9)

**Name.** The class `registry` (lower case), and `DeclarativeBase`, which makes one for its
subclasses; `declarative_base()` is the older function form.

Source: https://raw.githubusercontent.com/sqlalchemy/sqlalchemy/rel_2_1_9/lib/sqlalchemy/orm/decl_api.py
> class registry(EventTarget):
>     """Generalized registry for mapping classes.

Source: https://raw.githubusercontent.com/sqlalchemy/sqlalchemy/rel_2_1_9/lib/sqlalchemy/orm/decl_api.py
>     When first used, the :class:`_orm.DeclarativeBase` class instantiates a new
>     :class:`_orm.registry` to be used with the base, assuming one was not

**Kind test.** Part 1 holds in usage (`class Base(DeclarativeBase)` at module level, as in
the docstring's example); nothing requires it. Part 2 holds: mapped classes subclass the
base or use the `registry.mapped` decorator.

Source: https://raw.githubusercontent.com/sqlalchemy/sqlalchemy/rel_2_1_9/lib/sqlalchemy/orm/decl_api.py
>     The :class:`_orm.registry` serves as the basis for maintaining a collection
>     of mappings, and provides configurational hooks used to map classes.

Part 3: not shown by any source read. The engine goes to a `Session` or to
`MetaData.create_all`, not to the registry (B8).

**Stated reason for the name.** No stated rationale found. Looked in: the `registry` and
`DeclarativeBase` docstrings at the pin; GitHub search of `sqlalchemy/sqlalchemy` for
`registry declarative name in:title` (#6054, about a `.registry` attribute clashing with
user attributes, and #1938; neither explains the word).

### B10. Peewee, `Database`, `DatabaseProxy` and `Proxy.initialize` (4.5.3)

**Name.** Models name a `Database` in their `Meta`; a `Database` built with `None` is
initialised later with `init()`; a `DatabaseProxy` (subclass of `Proxy`) is given its
database with `initialize()`; `Database.bind` and `Model.bind` rebind models.

Source: https://raw.githubusercontent.com/coleifer/peewee/4.5.3/peewee.py
> class DatabaseProxy(Proxy):

Source: https://raw.githubusercontent.com/coleifer/peewee/4.5.3/peewee.py
>     def initialize(self, obj):

**Kind test.** Part 1 holds in usage:

Source: https://raw.githubusercontent.com/coleifer/peewee/4.5.3/docs/peewee/database.rst
>       db = DatabaseProxy()

Part 2 holds:

Source: https://raw.githubusercontent.com/coleifer/peewee/4.5.3/docs/peewee/database.rst
>    class BaseModel(Model):
>        """Base model that will use our Sqlite database."""

Part 3 holds, two ways:

Source: https://raw.githubusercontent.com/coleifer/peewee/4.5.3/docs/peewee/database.rst
> 3. **Proxy**. Use a :class:`DatabaseProxy` and set the database at run-time.

Source: https://raw.githubusercontent.com/coleifer/peewee/4.5.3/docs/peewee/database.rst
>    available until run-time **or** it is inconvenient to import connection settings
>    where the database is declared:

The binding methods are used by peewee's own test suite to swap databases:

Source: https://raw.githubusercontent.com/coleifer/peewee/4.5.3/docs/peewee/database.rst
> technique is used by the Peewee test suite to **bind** test model classes to
> various database instances when running tests.

**Stated reason for the name.** No stated rationale found. Looked in:
`docs/peewee/database.rst` and `peewee.py` at the pin; GitHub search of `coleifer/peewee`
for `DatabaseProxy` (first eight results: usage questions and bug reports).

### B11. Pony ORM, `Database`, `db.Entity`, `bind` and `generate_mapping` (v0.7.20)

**Name.** `Database`; entities subclass its `Entity` attribute; `Database.bind` attaches a
provider; `Database.generate_mapping` maps entities to tables.

Source: https://raw.githubusercontent.com/ponyorm/pony/v0.7.20/pony/orm/core.py
>         self.Entity = type.__new__(EntityMeta, "Entity", (Entity,), {})

**Kind test.** Part 1 holds in usage (`db = Database()` in the docs). Part 2 holds:

Source: https://raw.githubusercontent.com/ponyorm/pony-doc/a94ec962e4bda52956016a2092cdddf14117e8a3/database.rst
> * Defining entities which are related to this :py:class:`Database` object
> * Binding the :py:class:`Database` object to a specific database

Part 3 holds, once:

Source: https://raw.githubusercontent.com/ponyorm/pony-doc/a94ec962e4bda52956016a2092cdddf14117e8a3/database.rst
> After the :py:class:`Database` object is created, entities are defined, and a database is bound, the next step is to map entities to the database tables using the :py:meth:`~Database.generate_mapping` method:

Source: https://raw.githubusercontent.com/ponyorm/pony/v0.7.20/pony/orm/core.py
>                 "Database object was already bound to %s provider"

**Stated reason for the name.** No stated rationale found. Looked in: `database.rst` in
`pony-doc` and `pony/orm/core.py` at the pins; GitHub search of `ponyorm/pony` for
`bind generate_mapping name` (usage questions only).

### B12. Django, the application registry `django.apps.apps` (`Apps`) (6.1.3)

**Name.** The class `Apps`; the global instance `apps`; models are recorded with
`register_model`; `populate` loads the registry.

Source: https://raw.githubusercontent.com/django/django/6.1.3/django/apps/registry.py
> class Apps:
>     """
>     A registry that stores the configuration of installed applications.

Source: https://raw.githubusercontent.com/django/django/6.1.3/django/apps/registry.py
> apps = Apps(installed_apps=None)

**Kind test.** Part 1 holds (module-level `apps`, above). Part 2 holds:

Source: https://raw.githubusercontent.com/django/django/6.1.3/django/apps/registry.py
>         # Since this method is called when models are imported, it cannot

Part 3 fails in order. The configuration (`INSTALLED_APPS`) is given to it at `populate`,
before models are declared against it: the docs say models should not be imported before
the applications are loaded:

Source: https://raw.githubusercontent.com/django/django/6.1.3/django/__init__.py
>     apps.populate(settings.INSTALLED_APPS)

Source: https://raw.githubusercontent.com/django/django/6.1.3/docs/ref/applications.txt
>    *At this stage, your code shouldn't import any models!*

**Stated reason for the name.** No stated rationale found. Looked in:
`docs/ref/applications.txt` and `django/apps/registry.py` at the pin. Django tracks work on
Trac, which was not searched.

### B13. Celery, the `Celery` application (`app`), `@app.task` and `shared_task` (v5.7.0)

**Name.** The class `Celery`, whose instance the docs call an application or app; tasks are
declared with `@app.task`; `shared_task` is for code with no app.

Source: https://raw.githubusercontent.com/celery/celery/v5.7.0/docs/userguide/application.rst
> The Celery library must be instantiated before use, this instance
> is called an application (or *app* for short).

**Kind test.** Part 1 holds in usage; the library also keeps a current app and a default
app:

Source: https://raw.githubusercontent.com/celery/celery/v5.7.0/docs/userguide/application.rst
>     Celery always creates a special app - the "default app",
>     and this is used if no custom application has been instantiated.

Part 2 holds, and task creation is deferred:

Source: https://raw.githubusercontent.com/celery/celery/v5.7.0/docs/userguide/application.rst
> The :meth:`@task` decorators don't create the tasks at the point when
> the task is defined, instead it'll defer the creation

Part 3 holds: configuration is loaded onto the app after it is made, and tasks are bound to
the app at finalisation:

Source: https://raw.githubusercontent.com/celery/celery/v5.7.0/docs/userguide/application.rst
> The :meth:`@config_from_object` method loads configuration
> from a configuration object.

Source: https://raw.githubusercontent.com/celery/celery/v5.7.0/docs/userguide/application.rst
>     #. Make sure all tasks are bound to the current app.

`shared_task` declares a task against whichever app is current:

Source: https://raw.githubusercontent.com/celery/celery/v5.7.0/celery/app/__init__.py
>         ~celery.local.Proxy: A proxy that always takes the task from the
>         current apps task registry.

**Stated reason for the name.** No stated rationale found. The docs define "app" as the
library's instance (quoted above) without saying why the word was chosen. Looked in:
`docs/userguide/application.rst` at the pin, including its "default app" note on the
history of the module-based API.

### B14. Dagster, `Definitions` (1.13.31)

**Name.** `Definitions`, found by tools as a top-level variable of a module.

Source: https://raw.githubusercontent.com/dagster-io/dagster/1.13.31/python_modules/dagster/dagster/_core/definitions/definitions_class.py
> class Definitions(IHaveNew):
>     """A set of definitions explicitly available and loadable by Dagster tools.

**Kind test.** Part 1 holds:

Source: https://raw.githubusercontent.com/dagster-io/dagster/1.13.31/python_modules/dagster/dagster/_core/definitions/definitions_class.py
>     A Python module is loadable by Dagster tools if there is a top-level variable
>     that is an instance of :py:class:`Definitions`.

Part 2 fails in form: assets, jobs and schedules are declared on their own and passed to
the constructor as lists, not declared against an existing `Definitions` object. Part 3
fails in order: resources are bound to assets through the same constructor call, not
after it.

Source: https://raw.githubusercontent.com/dagster-io/dagster/1.13.31/python_modules/dagster/dagster/_core/definitions/definitions_class.py
>         resources (Optional[Mapping[str, Any]]): Dictionary of resources to bind to assets.

**Stated reason for the name.** No stated rationale found for the word "Definitions". The
pull request that introduced the class gives a reason for retiring the earlier concept,
"repository", not for the new word:

Source: https://github.com/dagster-io/dagster/pull/10655
> Repository and workspace are duplicate and confusing concepts in Dagster. This is the beginning of an effort to eliminate them and consolidate under the concept of a code location.

(`schrockn`, the pull request's author, `author_association` CONTRIBUTOR.) Looked in: #10655;
#10532 ("Definitions class version", same author, whose body gives no reason); #11424 (a
user request); the `Definitions` docstring at the pin.

### B15. Flask, `Blueprint` and `register_blueprint` (3.1.3)

**Name.** `Blueprint`; routes are declared on it with its decorators and replayed when the
application calls `register_blueprint`.

Source: https://raw.githubusercontent.com/pallets/flask/3.1.3/docs/blueprints.rst
> The basic concept of blueprints is that they record operations to execute
> when registered on an application.

**Kind test.** Part 1 holds in usage (a module-level `simple_page = Blueprint(...)` in the
docs). Part 2 holds:

Source: https://raw.githubusercontent.com/pallets/flask/3.1.3/docs/blueprints.rst
> decorator, the blueprint will record the intention of registering the
> function ``show`` on the application when it's later registered.

Part 3 holds in reverse: the blueprint is registered on an application, possibly several
times, rather than an application being bound onto it.

Source: https://raw.githubusercontent.com/pallets/flask/3.1.3/docs/blueprints.rst
> application -- it's a set of operations which can be registered on an
> application, even multiple times.

**Stated reason for the name.** Found, in the project's documentation (no individual
speaker):

Source: https://raw.githubusercontent.com/pallets/flask/3.1.3/docs/blueprints.rst
> application object, but it is not actually an application.  Rather it is a
> *blueprint* of how to construct or extend an application.

Also looked in `CHANGES.rst` at 3.1.3: its Version 0.7 entries mention blueprints only for
error handlers, and give no reason for the word.

### B16. Micrometer, `MeterRegistry` and `Metrics.globalRegistry` (v1.18.0)

**Name.** `MeterRegistry`; the global `Metrics.globalRegistry`, a `CompositeMeterRegistry`;
backends are attached with `Metrics.addRegistry`.

Source: https://raw.githubusercontent.com/micrometer-metrics/micrometer/v1.18.0/docs/modules/ROOT/pages/concepts/registry.adoc
> Meters in Micrometer are created from and held in a `MeterRegistry`.

Source: https://raw.githubusercontent.com/micrometer-metrics/micrometer/v1.18.0/micrometer-core/src/main/java/io/micrometer/core/instrument/Metrics.java
>     public static final CompositeMeterRegistry globalRegistry = new CompositeMeterRegistry();

**Kind test.** Part 1 holds (the static field above). Part 2 holds:

Source: https://raw.githubusercontent.com/micrometer-metrics/micrometer/v1.18.0/micrometer-core/src/main/java/io/micrometer/core/instrument/Metrics.java
>  * Generator of meters bound to a static global composite registry. For use especially in

Part 3 holds: registries for monitoring systems are added to the global composite, and may
be added after meters are created.

Source: https://raw.githubusercontent.com/micrometer-metrics/micrometer/v1.18.0/docs/modules/ROOT/pages/concepts/registry.adoc
> <3> It is OK to add registries _after_ meters have been created with code like `Metrics.counter(...)`. These meters are added to each registry, as it is bound to the global composite.

The same page names an in-memory registry that exports nothing:

Source: https://raw.githubusercontent.com/micrometer-metrics/micrometer/v1.18.0/docs/modules/ROOT/pages/concepts/registry.adoc
> Micrometer includes a `SimpleMeterRegistry` that holds the latest value of each meter in memory and does not export the data anywhere.

**Stated reason for the name.** No stated rationale found. Looked in: `concepts/registry.adoc`
and `Metrics.java` at the pin. Micrometer's issue tracker was not searched.

### B17. FastAPI, `APIRouter` and `include_router` (0.165.0)

Added beyond the leads, as the FastAPI counterpart of B15.

**Name.** `APIRouter`; routers are included in the app with `include_router`.

Source: https://raw.githubusercontent.com/fastapi/fastapi/0.165.0/fastapi/routing.py
>     `APIRouter` class, used to group *path operations*, for example to structure
>     an app in multiple files. It would then be included in the `FastAPI` app, or

**Kind test.** Part 1 holds in usage (`router = APIRouter()` at module level in the
docstring). Part 2 holds (`@router.get(...)` in the same docstring). Part 3 holds in
reverse, as for Flask: the router is included in an app.

Source: https://raw.githubusercontent.com/fastapi/fastapi/0.165.0/docs/en/docs/tutorial/bigger-applications.md
> If you come from Flask, this would be the equivalent of Flask's Blueprints.

**Stated reason for the name.** No stated rationale found. The docs describe it by analogy
only:

Source: https://raw.githubusercontent.com/fastapi/fastapi/0.165.0/docs/en/docs/tutorial/bigger-applications.md
> You can think of `APIRouter` as a "mini `FastAPI`" class.

Looked in: the `APIRouter` docstring and the "Bigger Applications" tutorial at the pin.

## C. What each name already means elsewhere

Facts for the maintainer on open question 18, for the names sections A and B found, one entry per word: 36 in all. A word of an "Its name" cell in the two tables has no entry of its own when it is a qualifier or a plural of a word that has one. Checked by script against those cells, these words have none: `Log`, the trait of A1 (logger is C1); `Collect`, the verb form on `tracing`'s unreleased master (A2; collector is C5); "global" (A6, B7, B16); `Tracer` (A4, A11); "statsd" in `StatsdClient` (A7); "wrapped" in wrapped logger (A13); `zapcore`, zap's package (A17); `DeclarativeBase` (B9); and "API" in `APIRouter` (B17). Names given only in a section's prose, such as `Gatherer` (B2), were not checked. C1 to C20 are the core-kind names and C21 to C30 the confluence-kind names, as the first survey was given them; C31 to C36 are the six the first review found missing. These names are not comparables, so this section records no stated reason. It ranks no name and says of none that it is good or bad. What confluence, establish and core already meant is in research 16, N1 to N3; core is checked again here (C20).

### How section C was searched

- **Rust.** Latest stable at fetch time: 1.100.1 (`rust-channel-stable.toml`, `[pkg.rust]`
  version "1.100.1 (20ddd0171 2026-11-25)"). Searched: the `all.html` pages of `std`, `core`
  and `alloc` at 1.100.1, matching each name against the last path segment of every listed
  item, case-insensitive. `all.html` lists structs, enums, unions, primitives, traits, macros,
  attribute and derive macros, functions, type aliases, trait aliases and constants. It does
  not list modules or methods. Module names were checked against the module links of
  `std/index.html` and `core/index.html` at 1.100.1: none of the 36 names is a module.
  Methods and other associated items (for example `Vec::drain`, `File::metadata`) were not
  searched, except where an item page names one. Prelude: the re-exports of
  `std::prelude::v1` at 1.100.1, which `rust_2024` extends; no re-export there is named by any
  of the 36 names. Stability is read from each item's own page.
- **Python.** Latest release at fetch time: 3.15.2 (the title of the saved docs index reads
  "Python 3.15.2 documentation"). Searched: the Sphinx inventory `objects.inv` of the 3.15
  docs, matching each name against the last dotted segment of every `py:*` entry,
  case-insensitive. Only the last segment was matched, so names that merely contain the word
  (for example `logging.StreamHandler`) are listed only where noted.
- **crates.io and PyPI.** `https://crates.io/api/v1/crates/<name>` and
  `https://pypi.org/pypi/<name>/json`, User-Agent `research-client/1.0`, read 2026-12-02 UTC. Both
  are unpinnable. Download counts are crates.io totals on that date; PyPI's JSON gives none.
  PyPI dates are the earliest and latest `upload_time_iso_8601` over all files of all
  releases. Descriptions are copied from the JSON with internal newlines collapsed to spaces
  (only `sink` had any). Of the 36 names, only metric reader (C32) and logger factory (C33)
  contain a separator; crates.io was asked for both the `-` and `_` forms, and PyPI for the `-` form.
- **Products and trademarks.** Four owners' trademark pages were fetched and searched, case
  sensitive, for each name capitalised and upper-cased: Apple's trademark list, Atlassian's
  trademark guidelines, Docker's trademark guidelines and the Linux Foundation's trademarks
  page (all unpinnable, read 2026-12-02 UTC). Where a name is not mentioned below, it appears on
  none of the four. Intel's trademark page and Microsoft's trademark list could not be read
  (see "Leads not examined").
- **Repository.** `rg -n -i -w '<name>'` over `docs/`, `crates/`, `AGENTS.md` and
  `.scratch/client-spec/CONTEXT.md`. `-w` also matches inside hyphenated compounds
  (`tracing-appender`, `build-backend`, `fake-core`); those are reported as compounds.

Source: https://doc.rust-lang.org/1.100.1/std/prelude/v1/index.html
> The first version of the prelude of The Rust Standard Library.

The Apple list attributes "Intel Core" to Intel; Intel's own page returned 403:

Source: https://www.apple.com/legal/intellectual-property/trademark/appletmlist.html
> Intel, Intel Core, and Xeon are trademarks of Intel Corp.

### C1. logger

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found (`all.html` of std, core, alloc). Not in the prelude. |
| Python 3.15.2 | `logging.Logger` (class). Also, containing the word: `logging.LoggerAdapter`, `logging.getLogger`, `logging.getLoggerClass`, `logging.setLoggerClass`, `multiprocessing.get_logger`. |
| crates.io | `logger` 0.4.0, "Logging middleware for the Iron framework."; 265,547 downloads; created 2014-12-03, updated 2017-12-05 |
| PyPI | `logger` 1.4, "Python logging helper"; first upload 2013-05-17, latest 2013-10-22 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | Python logging's logger: the client's own logger in the specification. |

Source: https://docs.python.org/3.15/library/logging.html
> Loggers expose the interface that application code directly uses.

Source: https://docs.python.org/3.15/library/logging.html
> NEVER be instantiated directly, but always through the module-level function

Repository file `docs/specs/transect-client.allium:1403`:

```text
        -- the client's own logger name. The client installs no handlers.
```

### C2. subscriber

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None found (no inventory entry ends in or contains "subscriber"). |
| crates.io | `subscriber`: 404 ("crate `subscriber` does not exist") |
| PyPI | `subscriber` 0.1, "API package that provides us the method to fetch the data from the API, along with the method to convert that into proper dataframe"; first upload 2023-11-02, latest 2023-11-02 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | No match. |

### C3. dispatch

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None exact. Containing the word: `functools.singledispatch`, `functools.singledispatchmethod`. |
| crates.io | `dispatch` 0.2.0, "Rust wrapper for Apple's Grand Central Dispatch."; 48,007,191 downloads; created 2015-04-20, updated 2020-01-19 |
| PyPI | `dispatch` 2.0.6, "A publishing platform for modern newspapers"; first upload 2016-03-15, latest 2022-01-28 |
| Product or company | Netflix's Dispatch, an incident-management tool (README at tag `v20241220`, its latest release). Apple's trademark list holds "Grand Central Dispatch" as a compound; the bare word is not listed. |
| This repository | A GitHub Actions workflow dispatch, in the release how-to. |

Source: https://raw.githubusercontent.com/Netflix/dispatch/v20241220/README.md
> Dispatch helps us effectively manage security incidents by deeply integrating with existing tools used throughout an organization

Source: https://www.apple.com/legal/intellectual-property/trademark/appletmlist.html
> Grand Central Dispatch®

Repository file `docs/how-to/release.md:27`:

```text
It runs on a `v<major>.<minor>.<patch>` tag push and on demand. A dispatch has one input,
```

### C4. dispatcher

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None found by last-segment match. |
| crates.io | `dispatcher` 0.0.0, "The platform to build web platforms"; 1,382 downloads; created 2020-06-15, updated 2020-06-15 |
| PyPI | `dispatcher` 1.0, "A library for event-driven programming"; first upload 2012-07-06, latest 2012-07-06 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | No match. |

### C5. collector

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None found. |
| crates.io | `collector` 0.0.0, "i've come to collect your directories"; 1,892 downloads; created 2020-04-30, updated 2020-04-30 |
| PyPI | `collector` 0.4.6, "Visym Collector"; first upload 2022-03-03, latest 2022-07-14 |
| Product or company | The OpenTelemetry Collector. "Collector" is not on the Linux Foundation's trademarks page; the CNCF's own trademark page was not read ("Leads not examined"). |
| This repository | A defined term: the service outside the repository that is handed stored rows. It is an entity in the specification and a glossary entry. 31 matching lines. |

Source: https://opentelemetry.io/docs/collector/
> The OpenTelemetry Collector offers a vendor-agnostic implementation of how to

Repository file `docs/project/glossary.md:45`:

```text
| Collector | The service that is handed stored rows. It is outside this repository. |
```

Repository file `docs/specs/transect-client.allium:164` and `:166`:

```text
-- A collector: the party a run's stored rows are handed to. Its internals
entity Collector {
```

### C6. recorder

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None exact. Containing the word: `test.support.warnings_helper.WarningsRecorder` (in the `test` package's support code). |
| crates.io | `recorder` 0.2.1, "Generate data-only structs with utilities easily"; 4,124 downloads; created 2022-04-25, updated 2023-01-06 |
| PyPI | `recorder` 0.0.2, "a simple audio recorder"; first upload 2020-01-04, latest 2020-01-04 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | No match. (The specification says a fake core "records" writes; the noun does not occur.) |

### C7. exporter

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None found. |
| crates.io | `exporter` 0.1.4, "Contrail exporter for filtered JSONL datasets"; 346 downloads; created 2026-02-15, updated 2026-08-21 |
| PyPI | `exporter` 0.0.4, "exporter helps to export Jupyter notebooks as a Python script."; first upload 2021-02-12, latest 2021-03-01 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | Once, for the OpenTelemetry SDK's exporter, in CONTEXT.md. |

Repository file `.scratch/client-spec/CONTEXT.md:123`:

```text
  - The OpenTelemetry SDK's batch processor drops a failed batch after the exporter's retries; OTLP accepts the duplicates retries cause, and defines no way to recognise them.
```

### C8. provider

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None found. |
| crates.io | `provider` 0.34.7, "A content provider for 'flow' tools"; 16,990 downloads; created 2019-09-23, updated 2021-04-03 |
| PyPI | `provider` 0.11.0, "Common Fate Provider Development Kit"; first upload 2019-09-06, latest 2023-04-25 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | An AI tool vendor whose instruction files and skill bridges the repository carries. |

Repository file `AGENTS.md:3`:

```text
This file is the single source of truth for the whole repository. The provider files
```

Repository file `docs/decisions/0011-vendored-allium-skills.md:23`:

```text
skill with a bridge for each provider and nothing else. rove and the repositories it
```

### C9. hub

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None found. |
| crates.io | `hub` 0.1.0, "tcp/udp hub"; 3,248 downloads; created 2020-11-16, updated 2022-09-27 |
| PyPI | `hub` 3.0.1, "Activeloop Deep Lake"; first upload 2019-08-11, latest 2022-11-14 |
| Product or company | Docker Hub: Docker's trademark guidelines list "DOCKER HUB". The Linux Foundation lists "Artifact Hub". GitHub has "Hub" inside its name; GitHub's logo policy page was read and lists no word marks. The bare word "Hub" is listed by none of these. |
| This repository | No match. |

Source: https://www.docker.com/legal/trademark-guidelines/
> DOCKER HUB, RUNHUB, LIBCONTAINER

Source: https://docs.docker.com/docker-hub/
> Docker Hub simplifies development with the world's largest container registry

Source: https://www.linuxfoundation.org/legal/trademarks
> Artifact Hub™

### C10. client

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | Modules `http.client` and `xmlrpc.client`; function `multiprocessing.connection.Client`; method `tkinter.Wm.client`. |
| crates.io | `client` 0.1.1-beta1, "Decentralized chat client, including the client's main implementation and cli."; 3,921 downloads; created 2024-01-28, updated 2024-01-28 |
| PyPI | `client`: 404 ("Not Found") |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | Three meanings, 130 matching lines: (1) "the client" is the whole library, a glossary term; (2) a "client handle" is what `get_client` gives application code, a separate glossary term; (3) "the Rust client" is the `transect` crate. Also in the compound `transect-client` (the specification's file and module name) and the path `.scratch/client-spec/`. |

Source: https://docs.python.org/3.15/library/http.client.html
> This module defines classes that implement the client side of the HTTP and

Source: https://docs.python.org/3.15/library/xmlrpc.client.html
> XML-RPC is a Remote Procedure Call method that uses XML passed via HTTP(S) as a

Source: https://docs.python.org/3.15/library/multiprocessing.html
> Attempt to set up a connection to the listener which is using address

Repository file `docs/project/glossary.md:18`:

```text
| Client | This repository's library, running inside the host application. Not "SDK" or "agent". |
```

Repository file `docs/project/glossary.md:41`:

```text
| Client handle | What `get_client` gives application code for one unit of work. Not "the client", which is the library. |
```

Repository file `AGENTS.md:17`:

```text
- `crates/transect/` is the Rust client API, built on the core.
```

### C11. transport

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | `asyncio.Transport` (class) and the attribute `asyncio.StreamWriter.transport`. Containing the word: `asyncio.BaseTransport`, `DatagramTransport`, `ReadTransport`, `SubprocessTransport`, `WriteTransport`. |
| crates.io | `transport` 0.1.0, "Transport abstraction library with nat traversal"; 2,781 downloads; created 2016-04-21, updated 2016-04-21 |
| PyPI | `transport`: 404 ("Not Found") |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | Once, for sentry-python's transport worker, in a specification comment. |

Source: https://docs.python.org/3.15/library/asyncio-protocol.html
> Interface representing a bidirectional transport, such as a

Repository file `docs/specs/transect-client.allium:875`:

```text
-- sentry-python's transport worker, which starts a new thread on the next
```

### C12. allocator

| Check | Finding |
|---|---|
| Rust std 1.100.1 | Trait `std::alloc::Allocator`, also at `core::alloc::Allocator` and `alloc::alloc::Allocator`. Its page shows "1.100.0 (const: unstable)" beside the declaration and carries no nightly-only notice. Not in the prelude, but the prelude exports the attribute macro `global_allocator`. |
| Python 3.15.2 | None found. |
| crates.io | `allocator` 0.0.2, "Allocator trait"; 3,856 downloads; created 2014-12-26, updated 2015-12-11 |
| PyPI | `allocator` 1.2.0, "Modern Python package for geographic task allocation, clustering, and routing optimization"; first upload 2017-07-16, latest 2026-04-12 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | No match. |

Source: https://doc.rust-lang.org/1.100.1/std/alloc/trait.Allocator.html
> An implementation of Allocator can allocate, grow, shrink, and deallocate arbitrary blocks of

Source: https://doc.rust-lang.org/1.100.1/std/prelude/v1/index.html
> Attribute macro applied to a static to register it as a global allocator.

### C13. sink

| Check | Finding |
|---|---|
| Rust std 1.100.1 | Struct `std::io::Sink` (stable since 1.0.0) and function `std::io::sink`. `core::io::Sink` exists and is nightly-only (`core_io`). `all.html` of `alloc` also lists `io::Sink` and `io::sink`; their pages were not fetched. Not in the prelude. |
| Python 3.15.2 | None found. |
| crates.io | `sink` 0.1.0, "This crate aims to provide an abstraction for a thing which can be sent values and, immediately, return a Result indicating success / failure of receipt. As a base primitive this should enable a message oriented variant of the inbound params to the familiar imperitive Result 'and_then' composition pattern."; 5,606 downloads; created 2018-07-20, updated 2018-07-20 |
| PyPI | `sink` 0.1.0b2, "Arch Linux AUR installer for the lazy"; first upload 2019-02-19, latest 2019-02-19 |
| Product or company | No product named "Sink" was found in the sources searched; on none of the four trademark pages. Vector, the observability pipeline, calls its output components "sinks". |
| This repository | No match. |

Source: https://doc.rust-lang.org/1.100.1/std/io/struct.Sink.html
> A writer which will move data into the void.

Source: https://doc.rust-lang.org/1.100.1/std/io/fn.sink.html
> Creates an instance of a writer which will successfully consume all data.

Source: https://doc.rust-lang.org/1.100.1/core/io/struct.Sink.html
> This is a nightly-only experimental API.

Source: https://vector.dev/docs/reference/configuration/sinks/
> Deliver your observability data to a variety of destinations

### C14. drain

| Check | Finding |
|---|---|
| Rust std 1.100.1 | Six structs named `Drain`: `std::vec::Drain`, `std::string::Drain`, `std::collections::{binary_heap, hash_map, hash_set, vec_deque}::Drain`. Only `vec::Drain` was fetched: stable since 1.6.0, created by `Vec::drain`. Not in the prelude. |
| Python 3.15.2 | Method `asyncio.StreamWriter.drain`. Containing the word: `termios.tcdrain`. |
| crates.io | `drain` 0.2.1, "A crate that supports graceful shutdown"; 1,100,597 downloads; created 2021-06-03, updated 2025-03-12 |
| PyPI | `drain` 0.0.6, "pipeline library"; first upload 2017-04-14, latest 2018-03-13 |
| Product or company | No product named "Drain" was found in the sources searched; on none of the four trademark pages. Heroku calls its log forwarding destinations "log drains". |
| This repository | Once, as a verb: queues draining. |

Source: https://doc.rust-lang.org/1.100.1/std/vec/struct.Drain.html
> This struct is created by Vec::drain.

Source: https://docs.python.org/3.15/library/asyncio-stream.html
> Wait until it is appropriate to resume writing to the stream.

Source: https://devcenter.heroku.com/articles/log-drains
> This article covers how to configure log drains on Heroku.

Repository file `docs/specs/transect-client.allium:1180`:

```text
        -- The end of establish does not wait for the queues to drain.
```

### C15. reporter

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None found. |
| crates.io | `reporter`: 404 ("crate `reporter` does not exist") |
| PyPI | `reporter` 0.1.2, "Flexible text extraction from HTML in Python."; first upload 2012-10-29, latest 2012-10-29 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | No match. |

### C16. handler

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude; the prelude's experimental attribute macro `alloc_error_handler` contains the word. |
| Python 3.15.2 | `logging.Handler` (class) and module `xml.sax.handler`. 63 further class, module or function names contain the word (for example `logging.StreamHandler`, `http.server.BaseHTTPRequestHandler`, `faulthandler`). |
| crates.io | `handler`: 404 ("crate `handler` does not exist") |
| PyPI | `handler` 1.3.0, "A simple printer of nested list"; first upload 2015-07-16, latest 2015-07-16 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | Python logging's handler, in the specification's logging rules and open question 32. |

Source: https://docs.python.org/3.15/library/logging.html
> Handlers send the log records (created by loggers) to the appropriate

Source: https://docs.python.org/3.15/library/xml.sax.handler.html
> The SAX API defines five kinds of handlers: content handlers, DTD handlers,

Repository file `docs/specs/transect-client.allium:1407`:

```text
        -- NullHandler counts as installing a handler is open question 32,
```

### C17. backend

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | Data `readline.backend`. Containing the word: `pdb.get_default_backend`, `pdb.set_default_backend`. |
| crates.io | `backend` 0.1.6, "A macro library for backend agnostic design"; 14,089 downloads; created 2015-07-16, updated 2015-12-11 |
| PyPI | `backend` 0.2.4.1, "Backend Utility Tools"; first upload 2014-02-02, latest 2014-02-18 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | Only in the compound key `build-backend` (the PEP 517 build backend, maturin). |

Source: https://docs.python.org/3.15/library/readline.html
> The name of the underlying Readline library being used, either

Repository file `crates/transectpy/pyproject.toml:3`:

```text
build-backend = "maturin"
```

### C18. appender

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None found. |
| crates.io | `appender`: 404 ("crate `appender` does not exist") |
| PyPI | `appender`: 404 ("Not Found") |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | Logback's appender, in a specification comment; also the compound crate name `tracing-appender` in CONTEXT.md:148. |

Repository file `docs/specs/transect-client.allium:830`:

```text
-- retry it; most drop it, and one, Logback's plain stream appender, stops
```

### C19. binding

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None found. |
| crates.io | `binding` 0.0.0, "TBD"; 1,595 downloads; created 2023-08-31, updated 2023-08-31 |
| PyPI | `binding` 0.3.1, "Bindable properties for Python"; first upload 2021-05-18, latest 2021-07-15 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | Two meanings, 22 matching lines: (1) the PyO3 binding crate `transectpy`, throughout AGENTS.md, decisions and the handbook; (2) a "tenant binding" in the specification. |

Repository file `AGENTS.md:18`:

```text
- `crates/transectpy/` is the PyO3 binding (`src/lib.rs`), its maturin manifest, the
```

Repository file `docs/specs/transect-client.allium:211`:

```text
-- job or a task. It scopes a tenant binding and holds no rows. Many are
```

### C20. core

| Check | Finding |
|---|---|
| Rust std 1.100.1 | `core` is the name of the Rust core library crate itself (stable since 1.6.0 per its page). No item inside std, core or alloc is named `core`. Not in the prelude. |
| Python 3.15.2 | None exact. Containing the word: `asyncore` (inventory entry), `os.WCOREDUMP`. |
| crates.io | `core`: 404 ("crate `core` does not exist") |
| PyPI | `core` 1.0.1, "" (empty summary); no files in the JSON |
| Product or company | Intel Core (attributed to Intel on Apple's list; Intel's own page returned 403). As compounds: Apple lists "Core Animation", "Core Haptics" and "Core ML"; Atlassian lists "Jira Core"; the Linux Foundation lists "CoreDNS" and "Core Infrastructure Initiative". The bare word is listed by none. |
| This repository | Two meanings, 80 matching lines: (1) the specification's provisional term, what establish gives a confluence (production or fake); (2) the `libtransect` crate, called "the core" in AGENTS.md, decisions and the handbook. The glossary notes the clash. Also in the compound file name `19-a-second-strict-fake-core.md`. |

Source: https://doc.rust-lang.org/1.100.1/core/index.html
> The Rust Core Library is the dependency-free

Source: https://www.apple.com/legal/intellectual-property/trademark/appletmlist.html
> Core ML®

Source: https://www.atlassian.com/legal/trademark
> Jira Core

Source: https://www.linuxfoundation.org/legal/trademarks
> CoreDNS™

Repository file `docs/project/glossary.md:39`:

```text
| Core (provisional) | What establish supplies: the production core, or a fake core in tests. Not the `libtransect` crate, which this handbook also calls the core. |
```

Repository file `docs/specs/transect-client.allium:49` to `:50`:

```text
--   declared against. core: what establish gives a confluence for its
--   duration, the production core or a fake core. run: one establish.
```

Repository file `AGENTS.md:15`:

```text
- `crates/libtransect/` is the core, where every behaviour of the client will live. Unit
```

### C21. registry

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None exact. Containing the word: module `email.headerregistry`, `email.headerregistry.HeaderRegistry`, `importlib.machinery.WindowsRegistryFinder`, `winreg.ConnectRegistry`. |
| crates.io | `registry` 1.3.0, "A safe wrapper for the Windows Registry API"; 333,317 downloads; created 2014-11-21, updated 2024-10-25 |
| PyPI | `registry` 0.4.2, "Windows registry API"; first upload 2009-01-20, latest 2009-02-23 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. Microsoft's trademark list was not read ("Leads not examined"). |
| This repository | Two meanings, 14 matching lines: (1) a package registry (crates.io, PyPI) in the release how-to, decision 0010 and the crate manifests; (2) Confluent Schema Registry, in CONTEXT.md. |

Repository file `docs/how-to/release.md:15`:

```text
crates.io. Both use trusted publishing, and no registry token is stored anywhere.
```

Repository file `.scratch/client-spec/CONTEXT.md:144`:

```text
  - Only Confluent Schema Registry blocks a producer at write time, and it needs an always-available service.
```

### C22. meter

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None found (inventory names containing "meter" are all "parameter"). |
| crates.io | `meter` 0.1.5, "CLI level meter for adjusting microphone gain/levels."; 8,024 downloads; created 2021-08-26, updated 2022-06-21 |
| PyPI | `meter` 0.6.5, "Multi-state Estimates for Time-to-Event Research"; first upload 2021-02-08, latest 2021-02-11 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | No match. |

### C23. metadata

| Check | Finding |
|---|---|
| Rust std 1.100.1 | Struct `std::fs::Metadata` (stable since 1.0.0) and function `std::fs::metadata` (since 1.0.0); function `std::ptr::metadata`, also `core::ptr::metadata`, nightly-only (`ptr_metadata`). Not in the prelude. |
| Python 3.15.2 | Module `importlib.metadata`, its function `importlib.metadata.metadata` and the attribute `importlib.metadata.Distribution.metadata`. |
| crates.io | `metadata` 0.1.13, "Media file metadata for human consumption"; 27,122 downloads; created 2018-09-20, updated 2026-08-05 |
| PyPI | `metadata` 0.2, "Metadata for Humans"; first upload 2012-02-07, latest 2012-02-07 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | Package metadata, 12 matching lines: Cargo's registry metadata and `[package.metadata.*]` tables, and Python's `importlib.metadata` in a test. |

Source: https://doc.rust-lang.org/1.100.1/std/fs/struct.Metadata.html
> Metadata information about a file.

Source: https://doc.rust-lang.org/1.100.1/std/ptr/fn.metadata.html
> Extracts the metadata component of a pointer.

Source: https://docs.python.org/3.15/library/importlib.metadata.html
> Return the distribution metadata corresponding to the named

Repository file `crates/libtransect/Cargo.toml:3`:

```text
# The registry metadata crates.io shows (decision 0010); description, keywords,
```

Repository file `crates/transectpy/tests/test_version.py:4`:

```text
import importlib.metadata
```

### C24. database

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | No name "database". The modules `dbm` and `sqlite3` are the standard library's database interfaces. |
| crates.io | `database` 0.5.0, "Database."; 16,932 downloads; created 2015-07-31, updated 2015-12-11 |
| PyPI | `database` 0.6.0, "Python database connectivity supporting portable SQL mode"; no files in the JSON |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | Two meanings: (1) the specification's local database(s), where a run's stored rows live (the glossary's plural "Local databases" does not match `-w database`); (2) the RustSec advisory database in decision 0005. |

Source: https://docs.python.org/3.15/library/dbm.html
> dbm is a generic interface to variants of the DBM database:

Source: https://docs.python.org/3.15/library/sqlite3.html
> SQLite is a C library that provides a lightweight disk-based database that

Repository file `docs/specs/transect-client.allium:421`:

```text
-- when, is part of open question 16. The local database location is not
```

Repository file `docs/decisions/0005-dependency-policy.md:39`:

```text
`[advisories]`, which needs the RustSec database and so runs from `just audit`, outside
```

### C25. proxy

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | Function `weakref.proxy`; method `tkinter.PanedWindow.proxy`. Containing the word: `types.MappingProxyType`, `weakref.ProxyType`, `multiprocessing.managers.BaseProxy`, `urllib.request.ProxyHandler` and others (9). |
| crates.io | `proxy` 0.1.0, "a tookit to improve website traffic using proxy"; 2,682 downloads; created 2018-07-17, updated 2018-07-17 |
| PyPI | `proxy` 0.0.1, "Collection of object proxies for modern Python"; first upload 2017-07-24, latest 2017-07-24 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | rustup's proxy for cargo, in the toolchain check's docs (4 lines). |

Source: https://docs.python.org/3.15/library/weakref.html
> Return a proxy to object which uses a weak reference.

Repository file `docs/reference/commands.md:21`:

```text
| `check-toolchain` | Refuses a cargo that is not rustup's proxy for the pin, an override that outranks the pin file, and a set `RUSTC`. |
```

### C26. apps

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None found. |
| crates.io | `apps` 0.2.2, "Helps you to create application launchers in gnome based desktops"; 4,387 downloads; created 2023-10-21, updated 2023-10-26 |
| PyPI | `apps`: 404 ("Not Found") |
| Product or company | No product named with the bare plural was found in the sources searched; on none of the four trademark pages as a mark. See C27 for Apple's "App" compounds. |
| This repository | No match. |

### C27. app

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None exact (inventory names containing "app" are words such as `Mapping`, `wrapper`, `application`). |
| crates.io | `app` 0.6.5, "A easy-to-use command-line-parser."; 55,398 downloads; created 2017-04-03, updated 2018-03-02 |
| PyPI | `app` 0.0.1, "a simple egg"; first upload 2016-07-27, latest 2016-07-27 |
| Product or company | Apple's trademark list holds compounds: "App Store" (online marketplace), "App Clips", "App Clip Code", "App Nap", "MacApp". The bare word is not listed. |
| This repository | (1) The glossary names "the app" as a term not to use for the host application; (2) the specification uses `app` as the name of the host-process party in triggers and a surface (15 lines). |

Source: https://www.apple.com/legal/intellectual-property/trademark/appletmlist.html
> App Store®

Repository file `docs/project/glossary.md:17`:

```text
| Host application | The program that links or imports the client. Not "the app" or "the user": the user is a person. |
```

Repository file `docs/specs/transect-client.allium:1206` and `:568`:

```text
    facing app: HostProcess
    when: ApplicationOpensHandle(app, confluence, tenant?)
```

### C28. definitions

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None found. |
| crates.io | `definitions`: 404 ("crate `definitions` does not exist") |
| PyPI | `definitions` 0.2.0, "Load and validate YAML definitions against a schema"; first upload 2016-02-03, latest 2016-05-17 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | Table definitions (11 matching lines): the glossary's hand-over entry, the specification and CONTEXT.md's research titles. Also the heading "1. Definitions." of the Apache licence text in each crate's `LICENSE`. |

Repository file `docs/project/glossary.md:46`:

```text
| Hand-over | What a collector is given: the run, its table definitions and its stored rows. |
```

Repository file `docs/specs/transect-client.allium:1148`:

```text
        -- between runs. Each run's local databases carry the definitions
```

### C29. blueprint

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None found. |
| crates.io | `blueprint` 0.2.0, "Static state machine / protocol blueprints"; 1,020 downloads; created 2025-08-25, updated 2026-09-19 |
| PyPI | `blueprint` 3.4.2, "reverse engineer server configuration"; first upload 2011-02-24, latest 2013-01-06 |
| Product or company | Palantir's Blueprint, a React UI toolkit (README at commit `3f30780`, tag `@blueprintjs/docs-theme@6.2.12`); Unreal Engine's Blueprint Visual Scripting system. Neither owner's trademark page was read ("Leads not examined"). On none of the four trademark pages read; Atlassian's page uses the word only in prose. |
| This repository | No match. |

Source: https://raw.githubusercontent.com/palantir/blueprint/3f30780f4e8239e2ac6e46383928171bee13f92c/README.md
> Blueprint is a React-based UI toolkit for the web.

Source: https://dev.epicgames.com/documentation/en-us/unreal-engine/blueprints-visual-scripting-in-unreal-engine
> The Blueprint Visual Scripting system in Unreal Engine is a complete gameplay scripting system based on the concept of using

### C30. router

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not in the prelude. |
| Python 3.15.2 | None found. |
| crates.io | `router` 0.6.0, "A router for the Iron framework."; 1,109,077 downloads; created 2014-12-03, updated 2017-11-07 |
| PyPI | `router` 0.1, "A simple yet extensible URL routing library for Python"; first upload 2010-08-15, latest 2010-08-15 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. |
| This repository | No match. |

### Six names added after the review (C31 to C36)

The first review found six names in sections A and B that the first survey of this section had not been given (C31 to C36). They were surveyed afterwards by the same method, from 04:07 to 04:09 UTC, with the Rust and Python inventories read from the copies the first survey saved. The two-word names were searched with a hyphen, an underscore and joined.

### C31. sdk

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found (`all.html` of std, core, alloc; survey C's copies). Not a module. Not in the prelude. |
| Python 3.15.2 | None found (no inventory entry ends in or contains "sdk"; survey C's copy). |
| crates.io | `sdk` 0.1.0, "The missing SDK for Rust"; 688 downloads; created 2025-11-19, updated 2025-11-19 |
| PyPI | `SDK` 1.0.0, "Unified data transmission interface"; first upload 2019-09-24, latest 2019-09-24 |
| Product or company | No single product owns the bare word. Of the four trademark pages, only Docker's contains "SDK", as "Extensions SDK" in the site navigation, not in a trademark listing (`c-meanings/raw/tm-docker.html`). OpenTelemetry calls its real implementation the SDK: its Python packages sit under `opentelemetry.sdk` (v1.45.3). |
| This repository | 2 matching lines. The glossary says the client is not called "SDK"; CONTEXT.md names "The OpenTelemetry SDK". |

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-python/v1.45.3/opentelemetry-sdk/src/opentelemetry/sdk/metrics/_internal/export/__init__.py
> import opentelemetry.sdk.metrics._internal

Repository file `docs/project/glossary.md:18`:

```text
| Client | This repository's library, running inside the host application. Not "SDK" or "agent". |
```

Repository file `.scratch/client-spec/CONTEXT.md:123`:

```text
  - The OpenTelemetry SDK's batch processor drops a failed batch after the exporter's retries; OTLP accepts the duplicates retries cause, and defines no way to recognise them.
```

### C32. metric reader

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found (`MetricReader`, `metric_reader`). Not a module. Not in the prelude. |
| Python 3.15.2 | None found (`metricreader`, `metric_reader`). No inventory entry contains both words. |
| crates.io | `metric-reader`: 404 ("crate `metric-reader` does not exist"); `metric_reader`: 404 ("crate `metric_reader` does not exist") |
| PyPI | `metric-reader`: 404 ("Not Found") |
| Product or company | On none of the four trademark pages. OpenTelemetry's SDK has a `MetricReader` base class (Python v1.45.3). |
| This repository | No match (also none for `metric_reader` or `metricreader`). |

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-python/v1.45.3/opentelemetry-sdk/src/opentelemetry/sdk/metrics/_internal/export/__init__.py
> class MetricReader(ABC):

Source: https://raw.githubusercontent.com/open-telemetry/opentelemetry-python/v1.45.3/opentelemetry-sdk/src/opentelemetry/sdk/metrics/_internal/export/__init__.py
> Base class for all metric readers

### C33. logger factory

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found (`LoggerFactory`, `logger_factory`). Not a module. Not in the prelude. |
| Python 3.15.2 | None found (`loggerfactory`, `logger_factory`). No inventory entry contains both words. In `logging`, the entries containing "factory" are `logging.getLogRecordFactory` and `logging.setLogRecordFactory` (functions). |
| crates.io | `logger-factory`: 404 ("crate `logger-factory` does not exist"); `logger_factory`: 404 ("crate `logger_factory` does not exist") |
| PyPI | `logger-factory`: 404 ("Not Found") |
| Product or company | On none of the four trademark pages. SLF4J's entry point is the class `org.slf4j.LoggerFactory` (v_2.0.20, the latest non-alpha tag). structlog's `configure` takes a `logger_factory` (26.1.0). |
| This repository | No match (also none for `logger_factory` or `loggerfactory`). |

Source: https://raw.githubusercontent.com/qos-ch/slf4j/v_2.0.20/slf4j-api/src/main/java/org/slf4j/LoggerFactory.java
> The <code>LoggerFactory</code> is a utility class producing Loggers for

Source: https://raw.githubusercontent.com/hynek/structlog/26.1.0/src/structlog/_config.py
> logger_factory: Callable[..., WrappedLogger] = (

### C34. processor

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not a module. Not in the prelude. |
| Python 3.15.2 | `platform.processor` (function). Containing the word: `urllib.request.HTTPCookieProcessor`, `urllib.request.HTTPErrorProcessor` (classes). No `concurrent.futures` or `multiprocessing` entry is named `processor` or contains it. |
| crates.io | `processor` 0.1.1, "simink 处理器操作底层封装"; 4,251 downloads; created 2023-08-11, updated 2023-08-11 |
| PyPI | `processor` 0.10.0, "A microframework to build source -> filter -> action workflows."; first upload 2015-03-18, latest 2016-01-04 |
| Product or company | No single product owns the bare word; on none of the four trademark pages. structlog calls the functions of its pipeline processors (26.1.0). The OpenTelemetry SDK has a batch processor (named in CONTEXT.md, below). |
| This repository | 1 matching line: "the OpenTelemetry SDK's batch processor", in CONTEXT.md. |

Source: https://docs.python.org/3.15/library/platform.html
> Returns the (real) processor name, e.g. 'amdk6'.

Source: https://raw.githubusercontent.com/hynek/structlog/26.1.0/src/structlog/_config.py
> _BUILTIN_DEFAULT_PROCESSORS: Sequence[Processor] = [

Repository file `.scratch/client-spec/CONTEXT.md:123`:

```text
  - The OpenTelemetry SDK's batch processor drops a failed batch after the exporter's retries; OTLP accepts the duplicates retries cause, and defines no way to recognise them.
```

### C35. facility

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not a module. Not in the prelude. |
| Python 3.15.2 | No inventory entry is named `facility`. The syslog facility is a standard-library meaning. `syslog.openlog` takes a `facility` argument. The `syslog.LOG_*` constants include the facilities (`LOG_USER`, `LOG_MAIL`, `LOG_LOCAL0` to `LOG_LOCAL7` and others). `logging.handlers.SysLogHandler` takes `facility=LOG_USER` and has `encodePriority(facility, priority)`. |
| crates.io | `facility`: 404 ("crate `facility` does not exist") |
| PyPI | `facility`: 404 ("Not Found") |
| Product or company | No single product owns the bare word; on none of the four trademark pages. zap's `zapcore.Core` was named `zapcore.Facility` until PR 291 (merged 2017-02-14). |
| This repository | No match. |

Source: https://docs.python.org/3.15/library/syslog.html
> keyword argument (default is LOG_USER) sets the default facility for

Source: https://docs.python.org/3.15/library/logging.handlers.html
> send the message to the syslog. If facility is not specified,

Source: https://github.com/uber-go/zap/pull/291
> Rename zapcore.Facility to zapcore.Core, which is a bit more evocative.

### C36. registerer

| Check | Finding |
|---|---|
| Rust std 1.100.1 | None found. Not a module. Not in the prelude. |
| Python 3.15.2 | None found. No inventory entry ends in or contains "registerer". 47 contain "register"; all are functions or methods, such as `atexit.register`, `codecs.register` and `abc.ABCMeta.register`. |
| crates.io | `registerer`: 404 ("crate `registerer` does not exist") |
| PyPI | `registerer` 1.0.0, "Everything you need to implement maintainable and easy to use registry patterns in your project."; first upload 2022-05-10, latest 2025-09-15 |
| Product or company | On none of the four trademark pages. The Prometheus Go client has a `Registerer` interface (v1.25.0). |
| This repository | No match. |

Source: https://raw.githubusercontent.com/prometheus/client_golang/v1.25.0/prometheus/registry.go
> // Registerer is the interface for the part of a registry in charge of

### Unverified (names)

- That PyPI treats `metric-reader` and `metric_reader` as one name, and `logger-factory` and `logger_factory` likewise: the underscore forms were not fetched from PyPI (C32, C33).
- .NET's `ILoggerFactory`: no source was read for it (C33).
- "Intel Core" as an Intel trademark rests only on Apple's attribution line; Intel's own
  trademark page returned 403 twice (`raw/tm-intel.html`, `raw/tm-intel-retry.html`).
- Why crates.io answers 404 for `core` (for example, a reserved name) was not checked.
- The stability of `alloc::io::Sink`, `alloc::io::sink` and the five `Drain` structs other
  than `vec::Drain`: their pages were not fetched.

## Comparables that fit the kind only in part

No comparable fails all three parts of its kind test. These fail, or hold only in part, in two or more of the three parts. A part counts as holding only in part where no source read shows it, or where it holds for the installed object but not for the component named. Each stays in the survey; the part that fails is given here and in its section.

- **A6, `GlobalAlloc`.** Part 2 fails: the allocator is chosen once, at compile time. Part 3 fails in part: std names no test implementation.
- **A7, `cadence`.** Part 2 fails: the global client is set once per process. Part 1 holds for the `StatsdClient` that `cadence-macros` installs, not for the `MetricSink` beneath it.
- **A8, `slog` with `slog-scope`.** Part 1 holds for the `Logger` that is installed, not for the `Drain` beneath it. Part 3 fails in part: no test drain is documented.
- **A16, SLF4J.** Part 2 fails: the provider is chosen once, from the class path; `LoggerFactory.reset()` is package-private and internal. Part 3 holds only in part: no test provider was found.
- **A18, Go `log/slog`.** Part 1 holds for the `Logger` that `SetDefault` installs, not for the `Handler` beneath it. Part 3 holds only in part: no test handler is in the release.
- **A20, Log4j 2.** For the provider, part 2 fails (it is selected once per process; only the `LoggerContextFactory` it supplies is replaceable) and no test provider is shown. For the appender, part 3 holds and part 2 is not shown by any source read.
- **A21, Logback.** Parts 1 and 3 hold only in part, and part 2 is not shown by any source read.
- **B4, Rust `prometheus-client`.** Part 1 fails: there is no global registry. Part 3 fails: the registry is passed to an encoder.
- **B14, Dagster `Definitions`.** Part 2 fails in form: definitions are passed to its constructor. Part 3 fails in order: resources are bound in the same call.

Two shapes recur and are not failures of the test, so they are noted here rather than above:

- **The test implementation sits one level below what is installed.** In A4 and A11 (OpenTelemetry) the test forms are exporters and readers inside a real provider; in A5 and A12 (Sentry) a test transport inside a real client; in A7 a sink inside a client. The specification's fake core is chosen at establish, in the same place as the production core.
- **Part 3 holds in reverse.** In B15 (Flask) and B17 (FastAPI) the object definitions are declared against is registered on an application, rather than something being bound onto it.

## Leads that did not hold

Each lead was given to a subagent from the author's memory. These were wrong, in whole or in part:

- **`log` has a test logger.** It documents none of its own; the test form found is the separate crate `testing_logger` (A1).
- **OpenTelemetry's test forms are providers.** In Rust and Python they are exporters and a reader, plugged into a real SDK provider; the providers have only no-op variants (A4, A11).
- **`cadence` installs a `MetricSink` globally.** `cadence_macros::set_global_default` installs a `StatsdClient`, once per process (A7).
- **Tests use counting allocators with `GlobalAlloc`.** std names none; its `Counter` wrapper is a documentation example (A6).
- **`slog` has a test drain.** None is documented; `Discard` is a null drain (A8).
- **Sentry Python has a `Hub`.** It was removed in 3.x; the latest release uses scopes.

Source: https://raw.githubusercontent.com/getsentry/sentry-python/3.0.2/MIGRATION_GUIDE.md
> - Removed the deprecated Hub class and all uses of hub throughout the SDK in arguments, options, etc. Use a scope instead.

- **Sentry Python's `capture_events` is a capturing transport.** It is a fixture that monkeypatches the real client's transport; the SDK's test transport is the no-op `TestTransport` (A12).
- **Django's email backend is set with `EMAIL_BACKEND`.** That setting is deprecated in 6.1 in favour of `MAILERS`.

Source: https://raw.githubusercontent.com/django/django/6.1.3/docs/releases/6.1.txt
> replace :setting:`EMAIL_BACKEND` and related ``EMAIL_*`` settings in Django

- **Django's `LocMemCache` is the test form of the cache backend.** It is documented as the default cache, not a test form (A14).
- **Go's `testing/slogtest` is a test handler.** It tests `Handler` implementations and is not one (A18).
- **zap's `ReplaceGlobals` installs a `Core`.** It installs a `*Logger`, which is built on a `Core`; the restore function it returns does hold (A17).
- **structlog's `capture_logs` replaces the backend.** It replaces the processor chain (A13).
- **SLF4J has a test provider.** `slf4j-nop` and `slf4j-simple` exist, but neither is described as a test implementation (A16).
- **An OpenTelemetry `Meter` obtained before a provider is set binds to it later.** True in Python (B6). False in Rust, whose docs say such meters "will not reflect the change" (B7). The specification leaves it unspecified, and an issue asking for it was closed as not planned (B5).
- **SQLAlchemy binds an engine onto `MetaData`.** `create_all(bind)` exists, but binding onto `MetaData` itself was removed in 2.0 (B8).
- **Rust `prometheus-client` has a global `Registry`.** It has none (B4).
- **Prometheus's documentation or source says why "registry" or "collector".** Neither the client-library guidance nor the sources read gives a reason for either word (B1 to B4).
- **Definitions are declared against Dagster's `Definitions`.** They are passed to its constructor (B14).

## Leads not examined

- **Rust.** Real `metrics` exporters and other `log` back ends, which the docs name and which were not fetched; `logforth`, `fern`, `log4rs` and other facades, beyond the three added comparables a subagent was allowed; Rust RFC 1974 (global allocators), which may hold a reason for `GlobalAlloc`; and the `tokio-trace` design discussion before the crate became `tracing`, which may hold a reason for "subscriber" and "dispatch" (the repository could not be searched).
- **Python, Go and Java.** java.util.logging's `Handler` and Python's `warnings.showwarning`; backend-specific Micrometer registries and Logback's production appenders; Django's Trac, where its tickets live, for `MAILERS` and the word "backend"; and the python-dev discussion of PEP 282 (2002).
- **The object definitions are declared against.** Typer and Click `Group`, SQLModel, `attrs` or dataclass registries, Ibis, Polars or DuckDB catalogs, Kafka Schema Registry and `pluggy`'s `PluginManager`; Django's Trac and mailing lists and Micrometer's and Celery's issue trackers, for naming discussions; OpenTelemetry specification pages other than `metrics/api.md`, `metrics/sdk.md` and `glossary.md`, and the 12 comments on issue 3068.
- **Review threads.** The searches for a stated reason read issue and pull request bodies and their comments. The review threads of pull requests were read only for `tracing`'s PR 1015 (A2), where the first review found a reason the survey had missed; the other sections' pull request reviews were not audited.
- **Other meanings (C).**
  - Rust methods and other associated items (for example `Vec::drain`, `HashMap::drain`, `File::metadata`): `all.html` does not list them, and the search index was not read.
  - Microsoft's trademark list: `https://www.microsoft.com/en-us/legal/intellectualproperty/trademarks/en-us` returned 404, and the page at `/trademarks` is brand guidelines without a list. Bears on app, apps and registry.
  - The CNCF's trademark page (for "OpenTelemetry Collector"), Palantir's and Epic Games' trademark pages (for "Blueprint") and Netflix's (for "Dispatch"): not fetched, to keep within the time budget.
  - Python names that only contain a word were listed for classes, modules and functions only, and in full only where the count is small.
  - Whether Netflix's `dispatch` repository is still maintained: not recorded, as the API response was not saved.
  - For C31 to C36: the OpenTelemetry Collector's "processor" component, which was not fetched; Microsoft's trademark list, which bears on "SDK" and "logger factory" as well.

## What the findings bear on

This section reports. It chooses no name, ranks none, and leaves open question 18 as open as it found it.

### Open question 18: core

- **What comparables call the core-kind component**, in the order of section A: logger (`Log`), subscriber with a dispatcher (`Subscriber`, `Dispatch`; `Collect` on unreleased master), recorder (`Recorder`, also called exporters), provider (`TracerProvider`, `MeterProvider`, and OpenFeature's, SLF4J's and Log4j 2's providers), the SDK, with exporter and metric reader below it (OpenTelemetry), hub, client and transport (Sentry), the global allocator, sink (`MetricSink`), drain (`Drain`), reporter (`Reporter`), handler (`Handler`, in Python's `logging` and Go's `log/slog`), wrapped logger, logger factory and processors (structlog), backend (Django), binding (SLF4J's former word), core (`zapcore.Core`; formerly `Facility`), meter registry (`MeterRegistry`) and appender (`Appender`).
- **Reasons the authors gave for a word.** Found for "Provider" over "Registry" and "Factory" (A11), for zap's `Core` over `Facility` (A17), for `tracing`'s `Collector` over `CoreSubscriber`, and its verb form `Collect` (A2), for `metrics`' "recording" (A3, project documentation), for OpenTelemetry Rust's `Sdk` prefix (A4, the SDK changelog), and for Rust's `Global` type (A6). None was found for the other words; each section says where was looked.
- **"Core" as prior art.** zap's `zapcore.Core` is the component installed behind zap's global `Logger`, with a test form in `zaptest/observer`, and its authors' stated reason for the word (A17). `tracing-core` is the crate of `tracing`'s primitives (A2). What "core" already means elsewhere, and in this repository, is in C and in research 16's N3.
- **Where the test form sits.** In several comparables the test form is not a second installed component but a part of the real one (A4, A5, A7, A11, A12; "Comparables that fit the kind only in part"). The specification's core is chosen at establish, production or fake, as one value of `CoreKind` (line 129).

### Open question 18: confluence

- **What comparables call the confluence-kind object**, in the order of section B: collector registry and registry (`CollectorRegistry`, `Registry`, `Registerer`), meter provider and meter (`MeterProvider`, `Meter`), metadata (`MetaData`), registry (SQLAlchemy's ORM `registry`, with `DeclarativeBase`), database and database proxy (`Database`, `DatabaseProxy`), the application registry (`Apps`), app (Celery), definitions (`Definitions`), blueprint (`Blueprint`), meter registry (`MeterRegistry`) and router (`APIRouter`).
- **Reasons the authors gave for a word.** Found for Flask's "blueprint" (B15, project documentation), and for "Provider" over "Registry" in OpenTelemetry, where one author called a registry "passive" (A11, B5). SQLAlchemy's glossary defines "metadata" without saying why the class has that name (B8). None was found for the other words.
- **Which hold all three parts of the kind test.** B6, B10, B11, B13 and B16 do; B5 within one SDK provider that offers configuration updates (a MAY); B15 and B17 in reverse. B1, B2, B7 and B8 fail part 3; B12 fails part 3 in order; B4 fails parts 1 and 3; B14 fails parts 2 and 3; B3 and B9 do not show part 3 (the table under "The names at a glance").
- **What confluence already means elsewhere** is in research 16's N1, and is not repeated here.

### Other meanings

Facts from section C, by kind of meaning. Each name's section gives the source.

- **Already a term in this repository.** Collector is a glossary term and an entity of the specification, the service a run's stored rows are handed to (C5). Client has three meanings: the library, the client handle and the Rust client crate (C10). Core has two: the specification's provisional term and the `libtransect` crate (C20). Binding has two: the PyO3 binding crate and a tenant binding (C19). The glossary asks that the host application not be called "the app", and the specification names the host-process party `app` (C27). Definitions are table definitions (C28); database appears as the specification's local databases (C24); registry as a package registry and as Confluent Schema Registry (C21); logger and handler as Python logging's, in the specification's logging rules (C1, C16). Others occur in passing: dispatch, a GitHub Actions workflow dispatch (C3); exporter, the OpenTelemetry SDK's (C7); provider, an AI tool vendor whose instruction files the repository carries (C8); transport, sentry-python's transport worker (C11); drain, as a verb (C14); backend, only in `build-backend` (C17); appender, Logback's (C18); metadata, package metadata (C23); proxy, rustup's proxy for cargo (C25). Of the six names added after the review, SDK occurs where the glossary says the client is not called "SDK" (C31), and processor once, for the OpenTelemetry SDK's batch processor (C34). Subscriber, dispatcher, recorder, reporter, sink, allocator, hub, meter, apps, blueprint, router, metric reader, logger factory, facility and registerer do not occur.
- **A Rust standard library item.** `std::io::Sink` and `std::io::sink` (C13); six structs named `Drain` (C14); the trait `Allocator` (C12); `std::fs::Metadata` and `std::fs::metadata` (C23). `core` is the name of the Rust core library crate (C20; research 16, N3). None of the 36 names is in the std prelude; the prelude exports the attribute macro `global_allocator` (C12).
- **A Python standard library name.** Exact matches, with their kind: `logging.Logger` (C1); the modules `http.client` and `xmlrpc.client`, the function `multiprocessing.connection.Client` and the method `tkinter.Wm.client` (C10); `asyncio.Transport` and the attribute `asyncio.StreamWriter.transport` (C11); the method `asyncio.StreamWriter.drain` (C14); `logging.Handler` and the module `xml.sax.handler` (C16); the data `readline.backend` (C17); the module `importlib.metadata`, its function `metadata` and the attribute `Distribution.metadata` (C23); the function `weakref.proxy` and the method `tkinter.PanedWindow.proxy` (C25); the function `platform.processor` (C34). The syslog facility is a standard-library meaning without a name of its own: `syslog.openlog` and `SysLogHandler` take a `facility` (C35).
- **A product of the same name, or a mark that contains it.** The OpenTelemetry Collector (C5); Netflix's Dispatch and Apple's "Grand Central Dispatch" (C3); Docker Hub, listed by Docker as "DOCKER HUB" (C9); Palantir's Blueprint and Unreal Engine's Blueprint Visual Scripting (C29); Intel Core, attributed to Intel on Apple's list and Unverified from Intel's own page, with "Core ML", "Jira Core" and "CoreDNS" as marks that contain the word (C20); Apple's "App Store" (C27). None of the 36 names appears as a bare word on the four trademark pages read ("SDK" appears on Docker's page only inside "Extensions SDK", in its navigation, C31); the pages of Intel, Microsoft, the CNCF, Palantir, Epic Games and Netflix were not read (Leads not examined).
- **No exact crate on crates.io:** subscriber, reporter, handler, appender, definitions, core (`core` answers 404), metric reader, logger factory, facility and registerer. **No exact project on PyPI:** client, transport, appender, apps, metric reader, logger factory and facility. Every other name has an exact crate and an exact project, each listed in its section.
