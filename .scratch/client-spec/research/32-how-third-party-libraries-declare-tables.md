# Research: how third-party libraries declare tables

- **Ticket:** `.scratch/client-spec/issues/32-propose-how-third-party-libraries-declare-tables.md`
- **Dates sources were read:** 2026-12-06 (UTC)
- **Web research authorised by:** the maintainer, on 2026-12-06 (recorded verbatim in ticket 32's hand-back: read-only fetching by the agent and review/triage subagents; nothing posted, filed, or sent)

## Scope and relation to earlier research

This file gathers primary-source evidence for the comparable systems cited in ticket 32's proposal on how third-party libraries declare tables in Transect: how library code reaches a host-owned registry/provider or declares without one, what happens before the host initialises or starts a run, how libraries avoid name collisions with each other and with the host, and how libraries and hosts test declarations.

Earlier research files in this folder cover adjacent questions rather than being repeated in full here:

- `research/16-client-shape-and-failure-posture.md` (cited below: Rust facades `log`/`tracing`/`metrics`, OpenTelemetry Rust/Python/Java, Python `logging`, explicit passing in `slog-rs`/`zap`/`prometheus-client`/`go-kit`, and test fakes)
- `research/23-a-declaration-refused-during-a-run.md` (cited below: refusals during a run, including the reasons that rest on third-party libraries)
- `research/31-how-an-application-and-its-components-identify-themselves.md` (cited in ticket 32's proposal alongside this file: producer and component identity, downstream name collision avoidance)

Every comparable cited in ticket 32's proposal is checked here from primary sources read on 2026-12-06 at pinned tags or dated documentation pages, following "Citing a comparable" in `CONTEXT.md`. This file reports findings and fit verdicts; it recommends no design and resolves no open question.

---

## C1. OpenTelemetry (Specification `v1.63.0`, Python `v1.46.1`, Rust `opentelemetry-0.33.1`)

Checked 2026-12-06 from `open-telemetry/opentelemetry-specification` at tag `v1.63.0`, `open-telemetry/opentelemetry-python` at tag `v1.46.1`, and `open-telemetry/opentelemetry-rust` at tag `opentelemetry-0.33.1`.

### What it does

- **API/SDK split for libraries.** Third-party libraries depend only on the API package; the host application installs and configures the SDK. Without an SDK, API calls run against a minimal no-op implementation so the host still builds and runs.
  - Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/library-guidelines.md (read 2026-12-06)
    > The API package is a self-sufficient dependency, in the sense that if the end user application or a third-party library depends only on it and does not plug a full SDK implementation then the application will still build and run without failing, although no telemetry data will be actually delivered to a telemetry backend.
- **Global default provider plus explicit injection.** The Metrics API specifies that a `MeterProvider` SHOULD be accessible globally while also allowing callers to obtain a `Meter` from an explicit `MeterProvider`.
  - Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/api.md (read 2026-12-06)
    > Normally, the `MeterProvider` is expected to be accessed from a central place. Thus, the API SHOULD provide a way to set/register and access a global default `MeterProvider`.
  - In Python `v1.46.1`, `metrics.get_meter(...)` accepts an optional `meter_provider: MeterProvider | None = None` and falls back to `get_meter_provider()` when omitted; `set_meter_provider` is one-shot (logs a warning on later attempts).
    - Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.46.1/opentelemetry-api/src/opentelemetry/metrics/_internal/__init__.py (read 2026-12-06; `get_meter`, line 995)
      > If meter_provider is omitted the current configured one is used.
    - Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.46.1/opentelemetry-api/src/opentelemetry/metrics/_internal/__init__.py (read 2026-12-06; `set_meter_provider`, lines 1017–1020)
      > Sets the current global :class:`~.MeterProvider` object.
      >
      > This can only be done once, a warning will be logged if any further attempt
      > is made.
- **Declarations before the host sets the provider: Python proxies, Rust stays no-op (and allows overwriting its global).**
  - In Python `v1.46.1`, before `set_meter_provider` runs (and when `OTEL_PYTHON_METER_PROVIDER` is unset), `get_meter_provider()` returns `_PROXY_METER_PROVIDER`. It records `_ProxyMeter` and `_ProxyInstrument` objects created at import time; when the host calls `set_meter_provider`, `on_set_meter_provider` walks every proxy meter and binds every proxy instrument to the real `MeterProvider`.
    - Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.46.1/opentelemetry-api/src/opentelemetry/metrics/_internal/__init__.py (read 2026-12-06)
      > Creates a real backing meter for this instance and notifies all created instruments so they can create real backing instruments.
    - Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.46.1/opentelemetry-api/src/opentelemetry/metrics/_internal/instrument.py (read 2026-12-06)
      > We don't need any locking on proxy instruments because it's OK if some measurements get dropped while a real backing instrument is being created.
  - In Rust `opentelemetry-0.33.1`, `global::meter()` reads the current global `RwLock` (`NoopMeterProvider` before `set_meter_provider`) and does **not** proxy: a `Meter` obtained early never upgrades when `set_meter_provider` is called later. Unlike Python's one-shot setter, `set_meter_provider` overwrites the `RwLock` unconditionally (logging an info event), though previously created `Meter` instances do not reflect the replacement. Libraries are instructed not to call `set_meter_provider`.
    - Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry/src/global/metrics.rs (read 2026-12-06; `set_meter_provider`, lines 18–20)
      > Libraries should NOT call this function. It is intended for applications/executables.
      >
      > **NOTE:** This function should be called before getting [`Meter`] instances via [`meter()`] or [`meter_with_scope()`]. Otherwise, you could get no-op [`Meter`] instances.
    - Source: https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-0.33.1/opentelemetry/src/global/metrics.rs (read 2026-12-06; `meter`, lines 51–52)
      > **NOTE:** Calls to [`meter()`] return a [`Meter`] backed by the global [`MeterProvider`] configured during the method invocation.
      > If the global [`MeterProvider`] is changed after getting [`Meter`] instances from these calls, the [`Meter`] instances returned will not reflect the change.
- **Naming to avoid collisions (Instrumentation Scope).** Each library obtains its `Meter` with an `InstrumentationScope` tuple `(name, version, schema_url, attributes)` identifying the instrumenting library.
  - Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/common/instrumentation-scope.md (read 2026-12-06)
    > This tuple SHOULD uniquely identify the logical unit of software that emits the telemetry. A typical approach to ensure uniqueness is to use the fully qualified name of the emitting software unit (e.g. fully qualified library name or fully qualified class name).
  - The specification does not mandate a separator syntax, though its illustrative example uses reverse-DNS dot notation (`io.opentelemetry.contrib.mongodb`):
    - Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/metrics/api.md (read 2026-12-06)
      > `name`: Specifies the name of the [instrumentation scope](../common/instrumentation-scope.md), such as the [instrumentation library](../glossary.md#instrumentation-library) (e.g. `io.opentelemetry.contrib.mongodb`), package, module or class name.
  - Python's `MeterProvider.get_meter` docstring warns against passing `__name__` across files of one library:
    - Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.46.1/opentelemetry-api/src/opentelemetry/metrics/_internal/__init__.py (read 2026-12-06)
      > ``__name__`` should be avoided as this can result in different meter names if the meters are in different files. It is better to use a fixed string that can be imported where needed and used consistently as the name of the meter.
- **Testing.** The library guidelines list an in-memory mock exporter for unit tests (`library-guidelines.md`), and OpenTelemetry Python provides `InMemoryMetricReader` attached to a local `MeterProvider` passed explicitly via `meter_provider=` (avoiding Python's one-shot global).
  - Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/library-guidelines.md (read 2026-12-06)
    > In-memory (mock) exporter that accumulates telemetry data in the local memory and allows to inspect it (useful for e.g. unit tests).
  - Source: https://github.com/open-telemetry/opentelemetry-python/blob/v1.46.1/opentelemetry-sdk/src/opentelemetry/sdk/metrics/_internal/export/__init__.py (read 2026-12-06)
    > Implementation of `MetricReader` that returns its metrics from :func:`get_metrics_data`.
    >
    > This is useful for e.g. unit tests.

### The stated why

- **API/SDK separation so libraries stay usable without telemetry:**
  - Source: https://github.com/open-telemetry/opentelemetry-specification/blob/v1.63.0/specification/library-guidelines.md (read 2026-12-06)
    > The rationale is that third-party libraries and frameworks which are instrumented with OpenTelemetry must still be fully usable in the applications which do not want to use OpenTelemetry (so this removes the need for framework developers to have "instrumented" and "non-instrumented" versions of their framework).
- **Proxy binding in Python because import order is outside users' control:**
  - `owais` (contributor) on `opentelemetry-python#1159` (2020-12-03 and 2021-04-03 UTC):
    - Source: https://github.com/open-telemetry/opentelemetry-python/issues/1159#issuecomment-738293081 (read 2026-12-06)
      > Sure, just wanted to share it as it showed a real world example of where import order is not necessarily in users' control.
    - Source: https://github.com/open-telemetry/opentelemetry-python/issues/1159#issuecomment-812943009 (read 2026-12-06)
      > @aabmass If I remember correctly, this happens because when we run the service with manage.py, django imports the urls, views, models etc to inspect internally before running the extra code we add.
  - `aabmass` (org member) recording the SIG decision on `opentelemetry-python#1159` (2021-01-14):
    - Source: https://github.com/open-telemetry/opentelemetry-python/issues/1159#issuecomment-760345226 (read 2026-12-06)
      > We discussed in the 2021-01-14 SIG meeting and agreed to go with the proxy approach in #1445. It will be a little more complicated for metrics (must have `ProxyCounter`, `ProxyValueObserver`, etc..) but should be doable.

### An inferred why

- **Inferred:** OpenTelemetry Rust omits proxies because Rust crates rarely execute arbitrary registration code at import time (there is no Python-style module import side effect) and proxying every instrument adds indirection on the recording hot path. No primary source checked states this explicitly for Rust.

### No stated rationale found

- Checked `specification/metrics/api.md` and `specification/library-guidelines.md` at `v1.63.0`: no rationale is stated for preferring a global provider over dependency injection beyond "Normally, the `MeterProvider` is expected to be accessed from a central place." (Matches `research/16` C1.)

### The constraints behind the choice

- **Deployment model:** Multi-language specification targeting both manual library instrumentation and zero-code auto-instrumentation agents (which inject an SDK without changing application code).
- **Guarantees:** Libraries work with zero SDK installed; runtime telemetry calls must not throw unhandled exceptions (`research/16` C1, `research/23` B1).
- **Failure model:** Conflicting or invalid instruments are handled quietly (warning/no-op); global override in Python warns rather than raises, while Rust overwrites the `RwLock`.
- **History:** Python originally froze the default no-op provider on early `get_tracer()`, breaking Django and similar frameworks; PR #1726 (`https://github.com/open-telemetry/opentelemetry-python/pull/1726`, merged 2021-04-07, read 2026-12-06) added tracer proxies, and PR #2169 (`https://github.com/open-telemetry/opentelemetry-python/pull/2169`, merged 2021-10-14, read 2026-12-06; merged to `main` in PR #2254, `https://github.com/open-telemetry/opentelemetry-python/pull/2254`, on 2021-11-02, read 2026-12-06) added proxy instruments for metrics. Specification issue #3068 (2023) documented that languages already diverged on get-before-set and multiple sets.

### Costs and dissent

- **Cross-language divergence on globals.** `MrAlias` (contributor), `opentelemetry-specification#3068`:
  - Source: https://github.com/open-telemetry/opentelemetry-specification/issues/3068 (read 2026-12-06)
    > This does not specify the API behavior when an "access" is made prior to a global being set. Nor does it specify the behavior of multiple set operations. This seems like a source of user confusion if implementations deviate in behavior.
- **Global initialization hazards.** `carlosalberto` (contributor), `opentelemetry-specification#5299` (motivating relaxing global `Propagators` from MUST to SHOULD so Kotlin could initially omit globals):
  - Source: https://github.com/open-telemetry/opentelemetry-specification/issues/5299 (read 2026-12-06)
    > Exposing global instances of `TracerProvider`, `MeterProvider`, `LoggerProvider` and `Propagators`, although useful, has been a source of problems in a few SIGs (e.g. Java), due to the problems related to initialization, with its functionality being _mostly_ specially useful for auto instrumentation agents (as the injected SDK needs to be exposed for end user usage).
- **Proxy drops early measurements.** `aabmass` (org member), `opentelemetry-python#1159`:
  - Source: https://github.com/open-telemetry/opentelemetry-python/issues/1159#issuecomment-742724245 (read 2026-12-06)
    > I would rather folks explicitly set what they want than lose traces/metrics because things ran in an unexpected order or an import took longer than expected. I'm worried the proxy approach might encourage this.
- **One-shot global hurts test isolation in Python.** Because Python's `set_meter_provider` is one-shot (warning on subsequent calls) and the spec Technical Committee declined a global reset (`research/16` C1, issue #3302), library unit tests must pass an explicit `meter_provider=` rather than reuse the global.

---

## C2. Prometheus Python (`prometheus/client_python` `v0.26.0`) and Prometheus Client Guidelines

Checked 2026-12-06 from `prometheus/client_python` at tag `v0.26.0` and `prometheus.io` official documentation ("Writing client libraries" and "Instrumentation").

### What it does

- **Module-global default `REGISTRY`, with per-metric override.** Every metric constructor defaults to `registry=REGISTRY` (where `REGISTRY = CollectorRegistry(auto_describe=True)`) and accepts either a custom `CollectorRegistry` or `registry=None` to skip registration.
  - Source: https://github.com/prometheus/client_python/blob/v0.26.0/prometheus_client/registry.py (read 2026-12-06)
    > `REGISTRY = CollectorRegistry(auto_describe=True)`
  - Source: https://github.com/prometheus/client_python/blob/v0.26.0/prometheus_client/metrics.py (read 2026-12-06)
    > `registry: Optional[CollectorRegistry] = REGISTRY,`
- **Loud refusal on name collision.** Registering a collector whose metric names overlap an already-registered collector raises `DuplicateTimeseries(ValueError)`.
  - Source: https://github.com/prometheus/client_python/blob/v0.26.0/prometheus_client/registry.py (read 2026-12-06)
    > ```python
    > msg = 'Duplicated timeseries in CollectorRegistry: {}'.format(
    >     duplicates)
    > ```
- **Three-part name prefixing.** Metric constructors accept `namespace` and `subsystem` prefixes, joined into `namespace_subsystem_name`, to prevent collisions across subsystems and libraries.
  - Source: https://prometheus.io/docs/instrumenting/writing_clientlibs/ (read 2026-12-06)
    > Many client libraries offer setting the name in three parts: `namespace_subsystem_name` of which only the name is mandatory.
- **Library instrumentation guidance.** Libraries are advised to instrument with zero configuration required by users and to use labels when multiple independent parts of an application use the same library.
  - Source: https://prometheus.io/docs/practices/instrumentation/ (read 2026-12-06; "Libraries", paragraph 1)
    > Libraries should provide instrumentation with no additional configuration required by users.
  - Source: https://prometheus.io/docs/practices/instrumentation/ (read 2026-12-06; "Libraries", paragraph 4)
    > A library may be used by multiple independent parts of an application against different resources, so take care to distinguish uses with labels where appropriate.
- **Testing.** Libraries/users pass a dedicated `CollectorRegistry()` (or `registry=None`) and read values with `CollectorRegistry.get_sample_value(...)`.
  - Source: https://prometheus.io/docs/instrumenting/writing_clientlibs/ (read 2026-12-06)
    > Client libraries are ENCOURAGED to offer ways that make it easy for users to unit-test their use of the instrumentation code. For example, the `CollectorRegistry.get_sample_value` in Python.

### The stated why

- **Why a default global registry MUST exist (avoiding plumbing and ad-hoc wrappers), while still allowing opt-out for tests:**
  - Source: https://prometheus.io/docs/instrumenting/writing_clientlibs/ (read 2026-12-06)
    > The common use case is instrumenting a piece of code overall, not a piece of code in the context of one instance of an object. Users shouldn’t have to worry about plumbing their metrics throughout their code, the client library should do that for them (and if it doesn’t, users will write a wrapper around the library to make it "easier" - which rarely tends to go well).
    >
    > There MUST be a default CollectorRegistry, the standard metrics MUST by default implicitly register into it with no special work required by the user. There MUST be a way to have metrics not register to the default CollectorRegistry, for use in batch jobs and unittests.

### An inferred why

- **Inferred:** `namespace` and `subsystem` parameters exist so independent libraries and modules registering into the shared global `REGISTRY` can partition a flat metric name space without coordinating. The guideline states the three-part form and library zero-config instrumentation, but does not explicitly link the two in the pages read.

### No stated rationale found

- No stated rationale was found in `writing_clientlibs` or `client_python` `registry.py` for why `REGISTRY` raises on an identical repeat rather than returning the existing metric (`research/23` A2 records `client_python`'s ambiguity reason for two places sharing one metric).

### The constraints behind the choice

- **Deployment model:** Pull/scrape model where one HTTP endpoint exposes the process's metrics; a metric's name must be unique in the scraped exposition (`research/23` A2).
- **Guarantees:** Thread-safe collectors; duplicate names refused at registration time rather than corrupting a scrape.
- **Failure model:** `DuplicateTimeseries` (`ValueError`) raised eagerly on registration.
- **History:** Multi-process Python servers (e.g. Gunicorn) require a separate multiprocess mode where normal registries cannot be used as usual (`https://prometheus.github.io/client_python/multiprocess/`, read 2026-12-06).

### Costs and dissent

- **Registry collision & test-cleanup friction.** Users repeatedly hit `Duplicated timeseries in CollectorRegistry` when modules reload (`research/23` A2, issues `#993` and `#1042`), when code instantiates metrics inside functions or loops rather than module globals (`research/23` A2, `#537` on the default `REGISTRY`; and `https://github.com/prometheus/client_python/issues/921`, read 2026-12-06, hitting the same `CollectorRegistry` duplicate-timeseries error inside a loop against a local `CollectorRegistry()`), across shared middleware or multiprocess setups (`research/23` A2, `#1071`; `https://github.com/prometheus/client_python/issues/626`, read 2026-12-06), or when requesting a `clear()` helper on `CollectorRegistry` (`https://github.com/prometheus/client_python/issues/1141`, read 2026-12-06, where maintainer `csmarchbanks` advised creating a separate registry for a library).
- **Explicit dissent within the Prometheus organisation itself:** `prometheus/client_rust` (`O1` below) deliberately chose NOT to provide a default global registry despite the guideline's MUST.

---

## C3. Micrometer (`micrometer-metrics/micrometer` `v1.18.0`)

Checked 2026-12-06 from `micrometer-metrics/micrometer` at tag `v1.18.0`, `docs.micrometer.io` (1.18.0 reference), and GitHub issues `#4920` and `#5461`.

### What it does

Micrometer offers **two** mechanisms side by side:

1. **Explicit declarative bundle (`MeterBinder`).** A library packages its metric registrations into a `MeterBinder` with one method `void bindTo(MeterRegistry registry)`. The host application (or its DI container, e.g. Spring Boot) creates the `MeterRegistry`, configures all `MeterFilter`s first, and then invokes `binder.bindTo(registry)` on each library's binder.
   - Source: https://github.com/micrometer-metrics/micrometer/blob/v1.18.0/micrometer-core/src/main/java/io/micrometer/core/instrument/binder/MeterBinder.java (read 2026-12-06)
     > Binders register one or more metrics to provide information about the state of some aspect of the application or its container.
     > ```java
     > public interface MeterBinder {
     >
     >     void bindTo(MeterRegistry registry);
     >
     > }
     > ```
2. **Global static composite registry (`Metrics.globalRegistry`).** A static `CompositeMeterRegistry` that libraries can register meters into without holding a `MeterRegistry` reference. Backends are added later via `Metrics.addRegistry(registry)`, which copies already-registered meters into the newly added backend registry — while logging a warning if meters were already registered before the backend arrived.
   - Source: https://github.com/micrometer-metrics/micrometer/blob/v1.18.0/micrometer-core/src/main/java/io/micrometer/core/instrument/Metrics.java (read 2026-12-06; `@author Jon Schneider` in Javadoc)
     > Generator of meters bound to a static global composite registry. For use especially in places where dependency injection of {@link MeterRegistry} is not possible for an instrumented type.
   - Source: https://docs.micrometer.io/micrometer/reference/concepts/registry.html (read 2026-12-06; "Composite Registries")
     > Meters should be registered *after* registry configuration is completed (after all registries and filters have been added). Recordings have no effect until there is a non-composite registry in the composite. Also, if a `MeterRegistry` is added to the `CompositeMeterRegistry` that already has registered meters, meter recordings that occurred before the registry was added will not be reflected in the newly added registry.
   - Source: https://docs.micrometer.io/micrometer/reference/concepts/registry.html (read 2026-12-06; "Global Registry")
     > It is OK to add registries *after* meters have been created with code like `Metrics.counter(…)`. These meters are added to each registry, as it is bound to the global composite.
   - Source: https://github.com/micrometer-metrics/micrometer/blob/v1.18.0/micrometer-core/src/main/java/io/micrometer/core/instrument/composite/CompositeMeterRegistry.java (read 2026-12-06)
     > `A MeterRegistry is being added to this CompositeMeterRegistry that already has registered Meters. Meter recordings (e.g. increments, recordings) that occurred before this registry was added will not be reflected in it. If adding the registry after registering meters was not intentional, update your configuration to add all MeterRegistries to the composite before registering any Meters.`
- **Testing.** Micrometer provides an in-memory `SimpleMeterRegistry` (`new SimpleMeterRegistry()`, a `MeterRegistry` subclass) primarily for tests, which can be passed directly to a library's `MeterBinder.bindTo(registry)` or constructor without touching `Metrics.globalRegistry`.
  - Source: https://github.com/micrometer-metrics/micrometer/blob/v1.18.0/micrometer-core/src/main/java/io/micrometer/core/instrument/simple/SimpleMeterRegistry.java (read 2026-12-06)
    > A minimal meter registry implementation primarily used for tests.
  - Source: https://docs.micrometer.io/micrometer/reference/concepts/registry.html (read 2026-12-06)
    > Micrometer includes a SimpleMeterRegistry that holds the latest value of each meter in memory and does not export the data anywhere.

### The stated why

- **Why `Metrics.globalRegistry` exists:** explicitly as an escape hatch "where dependency injection of `MeterRegistry` is not possible for an instrumented type" (`Metrics.java` Javadoc above, `@author Jon Schneider`).
- **Why `MeterBinder` + host-ordered setup is preferred over early/global registration:** registering meters before filters or backends are configured prevents `MeterFilter`s (common tags, config overrides) from applying to early-registered meters.
  - `shakuzen` (member), issue `#4920` (2024-04-03):
    - Source: https://github.com/micrometer-metrics/micrometer/issues/4920 (read 2026-12-06; paragraph 3)
      > It is ideal to configure all desired MeterFilters before registering any Meters so that all registered Meters will have all configured MeterFilters applied.
    - Source: https://github.com/micrometer-metrics/micrometer/issues/4920 (read 2026-12-06; paragraph 4)
      > It may also be the case that something out of a user's direct control is causing this situation to happen - a framework or library the user is using may be configuring MeterFilters or registering Meters at timing not controlled by the user.
  - `jonatan-ivanov` (member), issue `#4920` (2024-08-01):
    - Source: https://github.com/micrometer-metrics/micrometer/issues/4920#issuecomment-2263730798 (read 2026-12-06; paragraph 2)
      > Spring Boot has auto-configuration for `MeterFilter`s and `MeterBinder`s so after Boot creates the registry it will configure `MeterFilter` beans if they are available and after that `MeterBinder`s too (binders are creating meters).
    - Source: https://github.com/micrometer-metrics/micrometer/issues/4920#issuecomment-2263730798 (read 2026-12-06; numbered step 3)
      > 3. Setup the Spectator bridge (fyi: using the global registry is not a good idea, please try to avoid if you can)

### An inferred why

- **Inferred:** `MeterBinder` lets a library separate *describing what it wants to measure* from *owning or finding the host's registry*, which matches DI-heavy Java applications (Spring Boot) while leaving `Metrics.globalRegistry` for non-DI code.

### No stated rationale found

- No separate design doc stating why `MeterBinder` takes `bindTo(MeterRegistry)` rather than returning meter descriptors was found in `MeterBinder.java` or `docs.micrometer.io/micrometer/reference/concepts/registry.html`; issue `#5461` (`https://github.com/micrometer-metrics/micrometer/issues/5461`, read 2026-12-06) notes that `MeterBinder`'s multi-registry and thread-safety contract was not yet fully documented (`shakuzen`, member, 2024-09-12: "even our own MeterBinder implementations may not be consistent on whether the implementation is done in such a way that the same MeterBinder instance can be bound to multiple registries without issue").

### The constraints behind the choice

- **Deployment model:** JVM ecosystem where DI frameworks (Spring Boot, Micronaut, Quarkus) commonly assemble registries and binders in lifecycle phases, alongside plain Java apps without DI.
- **Guarantees:** Recordings to `CompositeMeterRegistry` with no backing registry are no-ops; adding a registry later binds existing meters without replaying earlier recordings.
- **Failure model:** Core registry throws on type conflicts; Prometheus registry logs and ignores (`research/23` B3).
- **History:** Added late-filter warning in PR `#4917` (`https://github.com/micrometer-metrics/micrometer/pull/4917`, read 2026-12-06) / issue `#4920` (`https://github.com/micrometer-metrics/micrometer/issues/4920`, 2024, read 2026-12-06) specifically because libraries/frameworks registering meters out of order silently skipped host configuration.

### Costs and dissent

- **Order-of-configuration friction outside Spring Boot's lifecycle.** In `#4920`, users across several frameworks hit the late-`MeterFilter` warning:
  - `sanyarnd` (`NONE`, 2024-05-23, using Vert.x with Guice) noted workarounds because Guice has no built-in lifecycle phases, though Micrometer maintainer `jonatan-ivanov` (`MEMBER`, 2024-07-10) replied that this specific warning stemmed from a Vert.x instrumentation bug (later tracked in `vert-x3/vertx-micrometer-metrics#224`), and Ktor reports (`perracodex`, `o-nix`) likewise traced to a Ktor plugin bug (`KTOR-7035`, registering a gauge before filters):
    - Source: https://github.com/micrometer-metrics/micrometer/issues/4920#issuecomment-2128138411 (read 2026-12-06; `sanyarnd`, `NONE`)
      > Guice doesn't have lifecycle support.
      >
      > You can cheat it by registering default binders after injector creation (or by creating a fake bean):
    - Source: https://github.com/micrometer-metrics/micrometer/issues/4920#issuecomment-2221646721 (read 2026-12-06; `jonatan-ivanov`, `MEMBER`)
      > I get that but that's not an issue with Guice but seemingly a bug in the instrumentation of Vert.x since it seems it creates meters and registers filters after that.
    - Source: https://github.com/micrometer-metrics/micrometer/issues/4920#issuecomment-2132271065 (read 2026-12-06; `perracodex`, `NONE`, 2024-05-26, reporting the warning on a Ktor server)
    - Source: https://github.com/micrometer-metrics/micrometer/issues/4920#issuecomment-2187382643 (read 2026-12-06; `o-nix`, `NONE`)
      > Seems Ktor installs a gauge before registering a filter: https://github.com/ktorio/ktor/blob/1bc44e0715d4b7ffd9669a03a3fe02314c0b11b6/ktor-server/ktor-server-plugins/ktor-server-metrics-micrometer/jvm/src/io/ktor/server/metrics/micrometer/MicrometerMetrics.kt#L121
    - Source: https://github.com/micrometer-metrics/micrometer/issues/4920#issuecomment-2261722398 (read 2026-12-06; `jonatan-ivanov`, `MEMBER`, 2024-08-01, linking `vert-x3/vertx-micrometer-metrics#224` and `KTOR-7035`)
  - `brunobat` (`NONE`, 2024-08-20) also reported a static-vs-runtime initialization-order tension in Quarkus:
    - Source: https://github.com/micrometer-metrics/micrometer/issues/4920#issuecomment-2298348202 (read 2026-12-06; `brunobat`, `NONE`)
      > However there are MeterFilters that will need runtime data, therefore then cannot be setup at that point.
- **Global registry discouraged by maintainers** (`jonatan-ivanov` on `#4920` above) despite being shipped in the core API.

---

## C4. Rust `metrics` (`metrics-rs/metrics` `metrics-v0.25.1`)

Checked 2026-12-06 from `metrics-rs/metrics` at tag `metrics-v0.25.1` (`metrics/src/lib.rs`, `metrics/src/recorder/mod.rs`, `metrics/src/recorder/noop.rs`).

### What it does

- **Facade with process-global static recorder.** Libraries depend only on `metrics` and invoke `describe_counter!` / `counter!` macros without receiving any host handle. The host executable installs one global `Recorder` once via `set_global_recorder`.
  - Source: https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics/src/lib.rs (read 2026-12-06)
    > Libraries need only include the `metrics` crate to emit metrics. When an executable installs a recorder, all included crates which emitting metrics will now emit their metrics to that record, which allows library authors to seamless emit their own metrics without knowing or caring which exporter implementation is chosen, or even if one is installed.
- **Calls before installation — including `describe_*!` — hit `NoopRecorder` and are silently discarded.** There is no pending buffer or proxy.
  - Source: https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics/src/recorder/noop.rs (read 2026-12-06)
    > `impl Recorder for NoopRecorder {`
    > `    fn describe_counter(&self, _key: KeyName, _unit: Option<Unit>, _description: SharedString) {}`
  - Source: https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics/src/lib.rs (read 2026-12-06)
    > Initialization of the global recorder isn't required for macros to function, but any metrics emitted before a global recorder is installed will not be recorded, so initialization and installation of an exporter should happen as early as possible in the application lifecycle.
- **Thread-local override for tests.** `with_local_recorder` and `set_default_local_recorder` install a recorder for the current thread only, with explicit limits documented for multi-threaded async code and pre-registered handles.
  - Source: https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics/src/recorder/mod.rs (read 2026-12-06)
    > This only applies as long as the closure is running, and on the thread where `with_local_recorder` is called. This does not extend to other threads, and so is not suitable for capturing metrics in asynchronous code where multiple threads are involved.

### The stated why

- **Decoupling libraries from the executable's exporter choice:**
  - Source: https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics/src/lib.rs (read 2026-12-06)
    > Libraries can use the metrics API provided by this crate, and the consumer of those libraries can choose the metrics implementation that is most suitable for its use case.
- (Additional stated whys for one-shot install and leaking the recorder for `'static` references are recorded in `research/16` A3.)

### An inferred why

- **Inferred:** `describe_*!` is dropped by `NoopRecorder` rather than buffered because `metrics` is a zero-allocation, no-global-registry facade that delegates all storage to the installed `Recorder`. No source read states this explicitly.

### No stated rationale found

- No stated rationale was found in `metrics/src/lib.rs` or `metrics/src/recorder/mod.rs` for having no namespace or collision-avoidance mechanism across crates, nor for having no error channel on `Recorder` (`research/23` B5).

### The constraints behind the choice

- **Deployment model:** Rust library ecosystem where many crates emit metrics and only the final binary chooses an exporter.
- **Guarantees:** Minimal no-op overhead when unestablished; one global per semver-incompatible major version of `metrics` (`research/16` A3).
- **Failure model:** `set_global_recorder` returns `Result<(), SetRecorderError<R>>`; `describe_*` and `counter!` return no error.
- **History:** Added `with_local_recorder` (0.22.0) and `LocalRecorderGuard` (0.24.0) for testing and single-threaded async (`research/16` A3).

### Costs and dissent

- **Lost metadata before installation and recorder-dependent `describe_*!` ordering.** Any library calling `describe_counter!` before the binary installs its recorder loses its description/unit silently. After installation, `metrics` leaves post-registration `describe_*!` behaviour to each `Recorder` implementation (`metrics/src/recorder/mod.rs` lines 28–30):
  - Source: https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics/src/recorder/mod.rs (read 2026-12-06)
    > Callers may provide the unit or a description of the counter being registered. Whether or not a metric can be re-registered to provide a unit/description, if one was already passed or not, as well as how units/descriptions are used by the underlying recorder, is an implementation detail.
  - For example, the official `metrics-exporter-prometheus` stores missing descriptions when `describe_*` arrives (`https://github.com/metrics-rs/metrics/blob/metrics-v0.25.1/metrics-exporter-prometheus/src/recorder.rs` line 397, read 2026-12-06), whereas the unofficial third-party crate `metrics-exporter-otel` (`0.3.1`, `https://github.com/palindrom615/metrics`) requires `describe_*!` *before* recording, creating a narrow ordering window between recorder install and first emission:
    - Source: https://docs.rs/metrics-exporter-otel/0.3.1/metrics_exporter_otel/ (read 2026-12-06)
      > CAUTION: These macros must be called before the metrics are recorded. The instruments created before calling these macros will not have descriptions or units.
- **Test hazards in multi-threaded async and cached handles.** `with_local_recorder` does not cross threads, and any handle registered before the local guard stays bound to the earlier recorder (`research/16` A3).
- **Semver split-brain.** Two crates depending on semver-incompatible versions of `metrics` have separate globals (`research/16` A3).

---

## C5. Python `logging` (Python 3.15 documentation)

Checked 2026-12-06 from `https://docs.python.org/3/howto/logging.html` ("Configuring Logging for a Library").

### What it does

- **Process-global logger hierarchy, keyed by dotted package/module name.** Libraries call `logging.getLogger(__name__)` (or `'orgname.foo'`) at module import time — before the host configures logging — and do not install handlers other than `NullHandler`.
  - Source: https://docs.python.org/3/howto/logging.html (read 2026-12-06; "Configuring Logging for a Library", prose)
    > If an organisation produces a number of libraries, then the logger name specified can be ‘orgname.foo’ rather than just ‘foo’.
  - Source: https://docs.python.org/3/howto/logging.html (read 2026-12-06; "Configuring Logging for a Library", first Note)
    > It is strongly advised that you *do not log to the root logger* in your library. Instead, use a logger with a unique and easily identifiable name, such as the `__name__` for your library’s top-level package or module.
  - Source: https://docs.python.org/3/howto/logging.html (read 2026-12-06; "Configuring Logging for a Library", second Note)
    > It is strongly advised that you *do not add any handlers other than* `NullHandler` *to your library’s loggers*.
- **Early lookup survives host configuration.** A `Logger` obtained at import time automatically routes records to handlers configured later by the application (unless `dictConfig`/`fileConfig` runs with `disable_existing_loggers=True`, its default — `research/16` B1).

### The stated why

- **Why libraries use a unique package-named logger and leave handlers to the host:**
  - Source: https://docs.python.org/3/howto/logging.html (read 2026-12-06; "Configuring Logging for a Library", first Note)
    > Logging to the root logger will make it difficult or impossible for the application developer to configure the logging verbosity or handlers of your library as they wish.
  - Source: https://docs.python.org/3/howto/logging.html (read 2026-12-06; "Configuring Logging for a Library", second Note)
    > This is because the configuration of handlers is the prerogative of the application developer who uses your library. The application developer knows their target audience and what handlers are most appropriate for their application: if you add handlers ‘under the hood’, you might well interfere with their ability to carry out unit tests and deliver logs which suit their requirements.

### An inferred why

- None needed: the HOWTO states the reasons directly.

### No stated rationale found

- Not applicable for logger naming and handler ownership.

### The constraints behind the choice

- **Deployment model:** Python's standard library, present in every Python process, with a single process-wide `Logger.manager` dictionary.
- **Guarantees:** Loggers are cheap singletons by name; no schema is declared on a logger (any message/record shape is accepted).
- **Failure model:** Unconfigured warnings go to `lastResort` (`stderr`) unless `NullHandler` is attached; handler errors are swallowed by `handleError` by default (`research/16` B1).
- **History:** `NullHandler` added in Python 3.1; `dictConfig` in Python 3.2.

### Costs and dissent

- **`disable_existing_loggers` trap.** Loggers created at import time before `dictConfig`/`fileConfig` are silently disabled unless the host passes `disable_existing_loggers=False` (`research/16` B1).
- **Name format uses dots.** Python's hierarchy relies on `.` separators (`orgname.foo.bar`), which does not fit a character set restricted to ASCII letters, digits, and underscores without translation.

---

## Comparables that chose otherwise

### O1. Rust `prometheus-client` (`prometheus/client_rust` `v0.26.0`) — explicit `Registry` passing, no global, host-controlled prefixing

Checked 2026-12-06 from `prometheus/client_rust` at tag `v0.26.0` (`src/registry.rs`, `src/encoding/text.rs`), GitHub issues `#25` and `#204`, and PRs `#154` (closed unmerged) and `#205` (merged `2024-07-07`). (Also surveyed in `research/16` H3.)

#### What it does

- **No global registry.** The application owns a `Registry` and passes `&mut Registry` explicitly to subsystems/libraries to register metrics.
- **Host-controlled namespacing via sub-registries.** `Registry::sub_registry_with_prefix` and `Registry::sub_registry_with_label` let the host hand a library a scoped `&mut Registry` that automatically prepends a prefix or attaches a label to every metric the library registers.
  - Source: https://github.com/prometheus/client_rust/blob/v0.26.0/src/registry.rs (read 2026-12-06; `sub_registry_with_prefix` doctest, lines 239–240)
    > `let subsystem_a_registry = registry.sub_registry_with_prefix("subsystem_a");`
    > `subsystem_a_registry.register("counter_1", "", subsystem_a_counter_1.clone());`
  - Source: https://github.com/prometheus/client_rust/blob/v0.26.0/src/registry.rs (read 2026-12-06; `sub_registry_with_prefix` doc comment, lines 251–252)
    > See [`Registry::sub_registry_with_label`] for the same functionality,
    > but namespacing with a label instead of a metric name prefix.
- **Testing.** Every test instantiates its own `Registry::default()`, registers the library's metrics into it, and encodes/inspects it in complete isolation with no global state.

#### The stated why

- **Why no global registry (surprising import side effects from third-party libraries):**
  - Max Inden (`mxinden`, org member), `prometheus/client_rust#25` (2021-11-13):
    - Source: https://github.com/prometheus/client_rust/issues/25#issuecomment-968138848 (read 2026-12-06)
      > I am undecided on the topic of global registries. Not offering it within `open-metrics-client` thus far has been by design.
      >
      > On the one hand I do understand that offering a global metrics registry within `open-metrics-client` directly simplifies instrumentation across ones application.
      >
      > On the other hand:
      >
      > - I consider global variables in general and a global metric registry in specific error prone. The implicit side effect of registering metrics with a global registry might catch folks by surprise, e.g. when importing an external library for the sake of a single helper function.
      > - Instead of `open-metrics-client` offering a global registry, users can define their own within their binary.

#### An inferred why

- **Inferred:** `sub_registry_with_prefix` lets the host prevent name collisions when two independent subsystems register the same metric name (`counter_1` in the doctest above) without forcing the subsystems to coordinate. The doctest demonstrates two subsystems registering `"counter_1"` and `"counter_2"`, though no prose comment states collision prevention explicitly.

#### No stated rationale found

- No stated rationale beyond the doctest was found in `src/registry.rs` for `sub_registry_with_prefix` vs `sub_registry_with_label`.

#### The constraints behind the choice

- **Deployment model:** Rust library crate; deliberately departs from Prometheus's client-library guideline requiring a default global registry (C2).
- **Guarantees:** No `unsafe`, type safety, isolated registries.
- **Failure model:** `Registry` is mutable at registration time (`&mut Registry`), then typically frozen/shared for scraping; no global state means no cross-test interference.
- **History:** Issue `#25` (requesting a global registry) opened in 2021 and remains open at `v0.26.0`.

#### Costs and dissent

- **Ergonomics and plumbing.** In `#25`, the issue author (`thedodd`) noted that a global registry makes getting started easier (`https://github.com/prometheus/client_rust/issues/25`, read 2026-12-06); `adamchalmers` initially asked for an example of a global registry (`https://github.com/prometheus/client_rust/issues/25#issuecomment-1062202939`, `2022-03-08`, read 2026-12-06), then later argued you do not need a global registry and can instead keep global metrics registered into a local registry (`https://github.com/prometheus/client_rust/issues/25#issuecomment-1251182822`, `2022-09-19`, read 2026-12-06).
- **Borrow-lifetime constraint on `sub_registry_with_prefix` (addressed by composing separate registries).** Because `Registry::sub_registry_with_prefix(&mut self, prefix)` returns `&mut Self` (`src/registry.rs` line 253), a library cannot retain that borrowed sub-registry to register new metrics dynamically later. A user (`ver-nyan`) initially filed this limitation in `prometheus/client_rust#204` (`2024-06-25`), then struck through that part of the issue 31 minutes later upon discovering the then-open PR `#154` (which proposed `encode_registry` and `encode_end` and was later closed unmerged on `2024-10-20` after its author declined DCO sign-off). `ver-nyan` then opened `prometheus/client_rust#205` (merged `2024-07-07`), which added `encode_registry` and `encode_eof` (`src/encoding/text.rs` lines 143, 269) so subsystems can own independent `Registry::with_prefix(...)` instances (`src/registry.rs` line 72, pre-existing) and compose them at scrape time:
  - Source: https://github.com/prometheus/client_rust/issues/204#issuecomment-2189730470 (read 2026-12-06; `ver-nyan`, `CONTRIBUTOR`)
    > Actually #154 solves the first part of my usecase since I can just stitch together the registries of my sub-systems. 👍
  - Source: https://github.com/prometheus/client_rust/pull/154 (read 2026-12-06; closed unmerged `2024-10-20` in favour of `#205`)
  - Source: https://github.com/prometheus/client_rust/pull/205 (read 2026-12-06; merged `2024-07-07`)
  - Source: https://github.com/prometheus/client_rust/blob/v0.26.0/src/encoding/text.rs (read 2026-12-06)

---

### O2. Distributed auto-discovery: Rust `inventory` (`0.3.25`) & `linkme` (`0.3.38`) and Python `importlib.metadata` Entry Points

Checked 2026-12-06 from `dtolnay/inventory` (`0.3.25`: `README.md`, `src/lib.rs`, issue `#32`), `dtolnay/linkme` (`0.3.38`: `README.md`, `src/distributed_slice.rs`, `impl/src/declaration.rs`, `impl/src/element.rs`, issues `#25`, `#31`, `#61`), `rust-lang/rust` issues `#47384` and `#145362`, and the Python Packaging User Guide Entry Points specification (`https://packaging.python.org/en/latest/specifications/entry-points/`).

#### What it does

- **Rust `inventory` (`0.3.25`):** Crates anywhere in the dependency graph declare `inventory::submit! { ... }` at module scope without holding any host registry. `inventory` generates C-constructor-style life-before-main shims (`__attribute__((constructor))` equivalent) so `inventory::iter::<T>` yields every submitted item across all linked crates (and `dlopen`'d libraries) in unspecified order.
  - Source: https://github.com/dtolnay/inventory/blob/0.3.25/README.md (read 2026-12-06; intro)
    > This crate provides a way to set up a plugin registry into which plugins can be registered from any source file linked into your application. There does not need to be a central list of all the plugins.
  - Source: https://github.com/dtolnay/inventory/blob/0.3.25/README.md (read 2026-12-06; iteration order)
    > There is no guarantee about the order that plugins of the same type are visited by the iterator. They may be visited in any order.
  - Source: https://github.com/dtolnay/inventory/blob/0.3.25/README.md (read 2026-12-06; "How it works")
    > Beyond this, other platforms will simply find that no plugins have been registered.
- **Rust `linkme` (`0.3.38`):** Uses `link_section` attributes and platform linker support to gather `#[distributed_slice(...)]` `const` items from any linked crate into a contiguous `&'static [T]` with no life-before-main constructors.
  - Source: https://github.com/dtolnay/linkme/blob/0.3.38/README.md (read 2026-12-06)
    > The implementation is based on `link_section` attributes and platform-specific linker support. It does not involve life-before-main or any other runtime initialization on any platform.
- **Python `importlib.metadata.entry_points`:** Installed distributions advertise components in `entry_points.txt` inside `*.dist-info` under a consumer-owned group name (e.g. `transectpy.tables`); the host queries `entry_points(group=...)` and calls `.load()` on each entry point to import the referenced object.
  - Source: https://packaging.python.org/en/latest/specifications/entry-points/ (read 2026-12-06; intro)
    > Entry points are a mechanism for an installed distribution to advertise components it provides to be discovered and used by other code.
  - Source: https://packaging.python.org/en/latest/specifications/entry-points/ (read 2026-12-06; "Data model — group")
    > To avoid clashes, consumers defining a new group should use names starting with a PyPI name owned by the consumer project, followed by `.`.
  - Source: https://packaging.python.org/en/latest/specifications/entry-points/ (read 2026-12-06; "Data model — name")
    > If different distributions provide the same name, the consumer decides how to handle such conflicts.

#### The stated why

- **Rust `inventory`:** avoiding a central list that causes merge conflicts in large codebases:
  - Source: https://github.com/dtolnay/inventory/blob/0.3.25/README.md (read 2026-12-06)
    > This is the flag registration style used by [gflags] and is better suited for large scale development than maintaining a single central list of flags, as the central list would become an endless source of merge conflicts in an application developed simultaneously by thousands of developers.
- **Python entry points:** portable package-level plugin discovery across build and runtime tools without coupling to `setuptools`:
  - Source: https://packaging.python.org/en/latest/specifications/entry-points/ (read 2026-12-06)
    > It is now defined as a Python packaging interoperability specification in order to allow build tools other than setuptools to publish `importlib.metadata` compatible entry point metadata, and runtime libraries other than `importlib.metadata` to portably read published entry point metadata (potentially with different caching and conflict resolution strategies).

#### An inferred why

- **Inferred:** `linkme` avoids life-before-main constructors (unlike `inventory`) to remain zero-cost and free of pre-`main` execution hazards, at the cost of requiring `const` initializers and platform-specific linker section survival.

#### No stated rationale found

- No rationale found for why `inventory` silently yields zero plugins on unsupported platforms rather than failing to compile (`README.md` only states the behaviour).

#### The constraints behind the choice

- **Deployment model:** Static/dynamic linking in Rust (`inventory`/`linkme`); installed wheel/`dist-info` distributions in Python (`entry_points`).
- **Guarantees:** Unordered discovery in Rust; Python `entry_points` requires distributions to be installed (not merely local `.py` files on `sys.path`).
- **Failure model:** Platform/linker gaps and unreferenced dependency crates can silently omit registrations (e.g. GNU `ld` COFF `--gc-sections` on `x86_64-pc-windows-gnu` for `linkme`, unsupported targets for `inventory`, or a dependency crate never referenced with `use` / `extern crate`); Python `.load()` executes module imports and raises import/attribute errors at discovery time.
- **History:** In Rust, `rust-lang/rust#47384` (unused enclosing modules dropped in `inventory` and `linkme`) was closed in May 2022 and fixed in `rustc 1.62.0` / `inventory 0.3.0` / `linkme 0.3.0` (`linkme#31`, `inventory#32`; macOS follow-up `linkme#61` closed in June 2025), while GNU `ld` COFF `--gc-sections` section stripping on `x86_64-pc-windows-gnu` remains open (`linkme#25`, `rust-lang/rust#145362`). In Python, the Entry Points interoperability specification decoupled `entry_points.txt` from `setuptools` so any build tool and `importlib.metadata` can publish and read it.

#### Costs and dissent

- **Historical unused-module bug (fixed in 2022) and remaining linker/unreferenced-crate hazards in Rust.** Historically, `rust-lang/rust#47384` caused unused enclosing modules to be dropped (`dtolnay`, `OWNER`, `linkme#31`, 2020-07-04):
  - Source: https://github.com/dtolnay/linkme/issues/31#issuecomment-653794521 (read 2026-12-06)
    > Looks like this compiler bug: https://github.com/rust-lang/rust/issues/47384. If nothing else from the enclosing module is used by the program, the whole module is incorrectly dropped.
  - That compiler bug was closed on 2022-05-16 (`https://github.com/rust-lang/rust/issues/47384`), and `dtolnay` (`OWNER`) closed both `linkme#31` and `inventory#32` on 2022-06-30 (the macOS follow-up `https://github.com/dtolnay/linkme/issues/61` closed on 2025-06-05):
    - Source: https://github.com/dtolnay/linkme/issues/31#issuecomment-1171518028 (read 2026-12-06)
      > This is fixed in rustc 1.62.0 / linkme 0.3.0.
    - Source: https://github.com/dtolnay/inventory/issues/32#issuecomment-1171550940 (read 2026-12-06)
      > This is fixed in rustc 1.62.0 / inventory 0.3.0.
  - Two distinct hazards remain open/relevant on modern toolchains:
    1. A dependency crate never referenced by the binary (no `use` or `extern crate`) is not linked, so its entries are absent (`TheNeikos`, `NONE`, 2023-05-03, on `rustc 1.69.0`/Linux):
       - Source: https://github.com/dtolnay/linkme/issues/31#issuecomment-1533045648 (read 2026-12-06)
         > Unless I do `extern crate dep` it is not included in my static array.
    2. On `x86_64-pc-windows-gnu`, GNU `ld`'s `--gc-sections` still strips `linkme` sections (`https://github.com/dtolnay/linkme/issues/25`, open; `https://github.com/rust-lang/rust/issues/145362`, open). `HampusMat` (`NONE`, 2025-08-13) reproduced the section stripping in C and opened `rust-lang/rust#145362`:
       - Source: https://github.com/dtolnay/linkme/issues/25#issuecomment-3183176765 (read 2026-12-06)
         > I'm able to reproduce this in C when compiling with x86_64-w64-mingw32-gcc but only when passing it `-Wl,--gc-sections` (Cargo also passes it this). This confirms my suspicion that the linker is too aggresive with garbage collecting sections.
       - Source: https://github.com/dtolnay/linkme/issues/25#issuecomment-3185474160 (read 2026-12-06)
         > A bug report have been made for the aforementioned problem with `#[used(linker)]`:
         > https://github.com/rust-lang/rust/issues/145362
       (A later comment on `linkme#25`, `https://github.com/dtolnay/linkme/issues/25#issuecomment-6558900106`, 2026-11-01, explicitly headed `Claude Opus 5.5 responding on behalf of caniko`, reported the same COFF `--gc-sections` behaviour on `linkme 0.3.37` / `rustc 1.101 nightly`.)
- **`unsafe` internals and macro-emitted `unsafe` in both Rust crates.** Both `inventory` (`0.3.25`) and `linkme` (`0.3.38`) rely on `unsafe` internally AND emit `unsafe` tokens in their macro expansions (`__do_submit!` in `inventory`; `#[distributed_slice]` proc-macros in `linkme`) — even though Transect's own crates forbid `unsafe` (`AGENTS.md` invariant 2), depending on either crate brings `unsafe` into the dependency tree, and whether `rustc` accepts or rejects their macro expansions in a caller crate under `#![forbid(unsafe_code)]` was not tested in a compiled check and is **Unverified**:
  - Source: https://github.com/dtolnay/inventory/blob/0.3.25/src/lib.rs (read 2026-12-06; internal: `unsafe impl Sync for Node` at line 189, `ErasedNode::submit` at lines 195 and 199–204, `Registry::submit` at lines 235–263; macro-expanded into callers: `unsafe extern "C" fn __ctor()` inside `#[macro_export] macro_rules! __do_submit` at lines 510–525)
  - Source: https://github.com/dtolnay/linkme/blob/0.3.38/src/distributed_slice.rs (read 2026-12-06; internal: `unsafe impl<T> Send/Sync for StaticPtr<T>` at lines 146–148, `unsafe { slice::from_raw_parts(start, len) }` at line 246)
  - Source: https://github.com/dtolnay/linkme/blob/0.3.38/impl/src/declaration.rs and https://github.com/dtolnay/linkme/blob/0.3.38/impl/src/element.rs (read 2026-12-06; macro-expanded `unsafe` tokens at `declaration.rs` lines 124–158, 229–241 and `element.rs` lines 233–236)
- **Non-deterministic iteration order.** Because Rust `inventory`/`linkme` give no order guarantee, two conflicting declarations discovered automatically do not have a deterministic winner.
- **Asymmetry between Rust and Python.** Link-time collection of compiled crates and runtime scanning of installed Python `dist-info` metadata have very different failure modes, scopes (dev/test crates vs installed venv packages), and visibility rules.

---

## Fit

### This client's constraints

Taken from `docs/specs/transect-client.allium` (at commit `1d11a27`), `CONTEXT.md`, and `AGENTS.md`:

- **T1. One behaviour for Rust and Python** (`CONTEXT.md`, standing guidance).
- **T2. Low coordination** (`CONTEXT.md`, standing guidance: "strive for coordination free solutions or at least low coordination").
- **T3. The client never harms the host application** (`CONTEXT.md`, standing guidance); opening a handle, closing one, and writing never fail and never block (`NeverFailsNeverBlocks`, with open question 37 settling that Python raises on a closed handle).
- **T4. Explicit `Confluence` object, repeatable `establish`, and per-confluence tables.** Today a `Confluence` is an explicit object created at global scope (`CreateConfluence`), tables belong to one `Confluence` (`Table.confluence`), `establish` has a duration and may be called sequentially (`OneRunInForcePerConfluence`), and a write naming a table from another confluence is discarded and counted on the handle's confluence (settled in open question 24).
- **T5. Every table has one required namespace with no default, and names use ASCII letters, digits, and underscores.** Settled in ticket 26 (`DeclareTable`, open question 20); what a namespace promises beyond a name is open question 9.
- **T6. Refused declarations currently fail loudly, with late refusals open.** `LoudFailure` fails with an exception in Python or an error result in Rust, never a panic (`AGENTS.md` invariant 2 forbids `unsafe` in Transect's crates; invariant 3 forbids panics outside tests). Whether a declaration refused while a run is in force should fail loudly is open question 36.
- **T7. Configuration is currently read at declaration time.** `DeclareTable` attaches `config.queue_capacity` and `config.max_row_size` when a table is first declared (open question 16: no defaults yet, how a table gets its own is open).
- **T8. Fake reporter applies the same declaration, row, and tenant rules** (`EstablishFakeReporter`, `FakeReporterRecords`), and one confluence allows only one run in force at a time (`OneRunInForcePerConfluence`).
- **T9. Third-party libraries are expected to declare tables** (`surface Declaring` comment; `CONTEXT.md`, "Leanings, not decisions" / ticket 26 answer 24).

### Fit of each comparable

Under `CONTEXT.md`'s rule (applied strictly per ticket 15: a comparable **justifies** only if its authors' stated reason fits without an Inferred step; otherwise it **informs**):

| Comparable | What its stated reason covers | Holds here | Does not hold here | Verdict |
| --- | --- | --- | --- | --- |
| **C1 OpenTelemetry** | API/SDK split so instrumented libraries stay usable without telemetry; Python proxies so import order outside users' control does not disable telemetry; unique scope names (`name`) | T9 (third-party libraries instrument without forcing hosts to establish a run); import-order hazards in Python frameworks like Django | Transect has one client library (not separate API/SDK packages) that is already inert without `establish` (`DiscardWriteWithoutRun`); OpenTelemetry's global diverges across languages — Python's `set_meter_provider` is one-shot with proxies, whereas Rust `0.33.1` allows overwriting the global `RwLock` with no proxies (stale early `Meter`s do not update), and `opentelemetry-specification#3068` records similar divergence across other SDKs — creating tension with T1 (one behaviour) and T4 (repeatable `establish`); common scope-name conventions (such as the spec's reverse-DNS example `io.opentelemetry.contrib.mongodb`) use dots, which would conflict with T5 unless translated (the spec itself does not mandate dots) | **Informs** |
| **C2 Prometheus Python & guidelines** | Default global registry avoids plumbing metrics through code; explicit registry opt-out serves batch jobs and unit tests; `namespace_subsystem_name` parts | Plumbing burden on hosts/libraries (T9) and test isolation via explicit registry (T8) | Prometheus's default global is paired with a scrape endpoint and a single flat registry with no repeatable `establish` lifecycle (T4); its `DuplicateTimeseries` refuses even identical repeats, whereas Transect returns the existing table (`RedeclareIdenticalTable`); its guideline's MUST is contradicted by Prometheus's own Rust crate (O1) | **Informs** |
| **C3 Micrometer** | `MeterBinder` lets hosts/frameworks order configuration (`MeterFilter`) before library meter registration; `Metrics.globalRegistry` is an escape hatch when DI is unavailable | Ordering host configuration (`Config`, T7) before library declarations; explicit testing with an in-memory registry (T8) | Micrometer's `MeterBinder` relies heavily on JVM DI frameworks (Spring Boot) for automatic lifecycle ordering; Transect has no DI container and serves both Rust and Python (T1); `CompositeMeterRegistry` supports multiple simultaneous backends, whereas a `Confluence` has at most one active `Run` (T4) | **Informs** |
| **C4 Rust `metrics`** | Facade decouples libraries from the executable's exporter choice | Libraries emitting without knowing the reporter (`Production` vs `Fake`, T8, T9) | `metrics` is a one-shot leaked global with no `Confluence` object, no repeatable `establish` (T4), no error channel for refused declarations (T6), and silently drops `describe_*!` called before install; its thread-local test override breaks across async threads and cached handles | **Informs** |
| **C5 Python `logging`** | Libraries use unique package-named loggers and install no handlers so the host controls configuration and tests | Host owns reporter/establish configuration (T4) and tests (T8); library picks a distinct name | Loggers have no schema declaration, no conflict refusal (T6), no `Config` attached at declaration (T7), and rely on dot-separated names (T5) and a Python-only process-wide registry (T1) | **Informs** |
| **O1 Rust `prometheus-client`** | No global registry avoids surprising side effects when importing a library; host owns `Registry` and can prefix subsystems via `sub_registry_with_prefix` | Explicit host-owned `Confluence` (T4), clean parallel test isolation (T8), and host-controlled collision resolution | `sub_registry_with_prefix` holds a short-lived `&mut Registry` borrow, preventing late declarations through it (`client_rust` instead expects subsystems that register dynamically to own separate `Registry::with_prefix` instances composed via `encode_registry`/`encode_eof`, PR `#205`); no global option imposes explicit wiring/plumbing on every host and transitive library | **Informs** |
| **O2 `inventory` / `linkme` & Python `entry_points`** | Avoids maintaining a central list of plugins; lets installed packages advertise components | Removes manual host registration boilerplate | Rust discovery still carries linker and linking hazards (unreferenced crates require `extern crate`, GNU `ld` COFF `--gc-sections` strips `linkme` sections on `x86_64-pc-windows-gnu` per `linkme#25` and `rust-lang/rust#145362`, and `inventory` silently yields zero entries on unsupported platforms; the earlier unused-module bug `rust-lang/rust#47384` was fixed in `rustc 1.62.0`), iteration order is unspecified (making conflict outcomes nondeterministic under T6), and Rust static linking vs Python installed `dist-info` metadata do not share one behaviour (T1) | **Informs** |

**Summary of verdicts:** Every comparable **informs** ticket 32's proposal; none justifies adopting a specific option on its own.

---

## What the findings bear on in the specification

This section reports without recommending any option or resolving any open question:

- **`surface Declaring` and `Confluence` (`CreateConfluence`, `DeclareTable`).** Today every table is declared against an explicit `Confluence` (`DeveloperDeclaresTable(developer, confluence, definition)`). C1–C5 and O1–O2 show the main design axis: explicit hand-off/binders (O1, C3) keep configuration ordering (T7) and parallel test isolation (T8) simple at the cost of host wiring; a process-global default confluence (C1, C2, C4, C5) removes wiring at the cost of import-time side effects, config-before-declaration ordering, cross-language parity on early declarations (Python proxies vs Rust statics), and parallel `Fake`-reporter tests (`OneRunInForcePerConfluence`).
- **Open question 16 (queue capacity and max row size configuration).** Because `DeclareTable` currently reads `config.queue_capacity` and `config.max_row_size` when a table is first declared, any option where a library declares at import time before the host constructs `Config` (C1 Python proxies, C2 global `REGISTRY`, C3 `globalRegistry`) meets Micrometer's exact late-configuration ordering problem (C3, `#4920`).
- **Open question 9 (what a namespace promises) and open question 20 (valid names).** C1 (Instrumentation Scope), C2 (`namespace_subsystem_name`), C5 (`orgname.foo`), and O1 (`sub_registry_with_prefix`) show two distinct ways libraries avoid collisions: self-chosen library-scoped names vs host-assigned prefixes. Because ticket 26 settled that names contain only ASCII letters, digits, and underscores (no dots) and every table has one required namespace with no default, self-chosen library namespaces cannot use dotted Python/reverse-DNS names directly and may pull `namespace` toward library identity even if open question 9 assigns namespaces a downstream publishing role.
- **Open question 24 (table declared on another confluence).** Hybrid designs (a global default confluence alongside explicit test confluences, as in C1 and C2) make it easy for a library's table declared on the default confluence to meet a handle from a test's private confluence, exercising open question 24's foreign-table discard path.
- **Open question 36 (refused declaration while a run is in force).** C1, C2, C3, and O1 show that *when* a library declares depends directly on *how* it reaches the confluence: explicit host binders (`MeterBinder`, O1 `register`) run before `establish`, whereas lazy/on-first-use or lazily imported global declarations can fire mid-run during serving.
- **`EstablishFakeReporter` and `FakeReporterRecords`.** Under `OneRunInForcePerConfluence`, parallel tests cannot share one global `Confluence` without serialization or a scoped override; C1, C2, C3, and O1 all rely on explicit per-test instances for isolated parallel unit tests, while C4's thread-local override documents multi-threaded async and cached-handle pitfalls.
