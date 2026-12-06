# 32: Propose how third-party libraries declare tables

**Status:** handed back on 2026-12-06: proposal in this ticket, findings in `research/32-how-third-party-libraries-declare-tables.md`, and throwaway sketch under `.scratch/prototype-libraries/`; recommends no option, closes no open question, edits no specification, and adds no crate code; not pushed

**Blocked by:** ticket 26, whose answers this ticket starts from. It is written on ticket 26's branch and can start once that branch is merged.

**External precondition:** Web research must be authorised in the session that picks this up, if the proposal leans on another system. Without it, the proposal cites no comparable.

**What to build:** The maintainer can see how third-party libraries would declare tables in this client, how the specification would model it, and what the interface would look like in practice, before deciding any of it. This ticket delivers a proposal and a throwaway sketch. It decides nothing, closes no open question, and adds no code to the crates.

Where this comes from. In ticket 26, on 2026-12-04, the maintainer answered that third-party libraries, as well as the host application's own code, are expected to declare tables (ticket 26's hand-back, answer 24), and chose to record it in the specification and in `CONTEXT.md` (answer 26). With that answer they added a note, quoted in full as written: "I'd also like you to create a ticket to consider what this would look like internally, how we model it, as well as what the interface would look like (e.g. sketch out a prototype of what this would look like in practice). /to-tickets".

What the specification says today, at the commit that adds this ticket. Check each against `docs/specs/transect-client.allium` before relying on it:

- **Who declares.** The comment over `surface Declaring`: "The developer, at global scope. Third-party libraries, as well as the host application's own code, are expected to declare tables." The rules have one actor, `DeveloperDeclaresTable(developer, confluence, definition)`, and do not say how a library reaches a confluence it did not create.
- **Namespaces.** Every table belongs to exactly one namespace, which its declaration names, with no default; within a confluence a table is known by its namespace and name (the comment above `DeclareTable`, from ticket 26's answers 22 and 25). What a namespace promises beyond a name is open question 9.
- **Refusals.** A declaration that conflicts with an earlier one is refused loudly, and open question 20 settles further causes of refusal that the rules do not model yet. Whether a declaration refused while a run is in force should fail loudly is open question 36, which notes that "the reasons it set aside for resting on them may bear on this".
- **One behaviour for Rust and Python** (`CONTEXT.md`, standing guidance).

What the proposal covers. It sets out options for each question below, with what each costs, and recommends none unless the maintainer asks for a recommendation:

- *Reaching the confluence.* How a library's code finds the confluence its host created, or declares without one, and what happens when it declares before the host has created one or established a run.
- *Modelling it.* What, if anything, the specification would add for a library: an actor, an event, a field on a table, or nothing. The proposal shows each as the text it would leave in the specification. It does not edit the specification.
- *Names.* How two libraries, or a library and its host, avoid declaring the same namespace and name, given that every declaration names its namespace and there is no default. How this meets open question 9, and ticket 31's question of how a producer identifies itself, if ticket 31 has been worked; if not, the proposal says so.
- *Refusals.* What a library's declaration that is refused does to the host, under today's interim of open question 36, and what each option would change if open question 36 were decided either way. The proposal answers no open question.
- *Tests.* How a library tests its own declarations, and how a host's tests meet them, with the fake reporter.
- *The interface.* What a library author writes, in Rust and in Python, shown in the sketch below.

The sketch. A throwaway sketch in `.scratch/prototype-libraries/`, laid out as `.scratch/prototype-confluence/` is: a `README.md` that says what the sketch claims, what it does not, and where its claims end, and a few files that show a library and a host using it. `AGENTS.md` lets a design be proposed only in the specification under `docs/specs/`. `.scratch/prototype-confluence/` is kept by the maintainer's explicit exception to that rule, and this sketch stands on the same footing, by the note quoted above. Before writing it, confirm with the maintainer that the exception covers it. The sketch builds nothing, is imported by nothing, and is not tested. Where it disagrees with the specification, the specification wins.

The rules:

- Nothing open is closed, and the agent answers no question for the maintainer.
- A comparable informs a proposal unless its own authors' stated reason, and an argument that the reason fits this client, are written down beside it (`CONTEXT.md`, "Citing a comparable"). A fit that rests on an Inferred step only informs. The research file, if any, is `research/32-how-third-party-libraries-declare-tables.md`.
- No code in the crates, no type, no trait, no dependency and no decision record.

**Adversarial review:** Follow `.scratch/client-spec/REVIEW.md` with the conformance and breakage lenses, at one key moment: before hand-back. If the proposal cites another system, a reviewer with the sources lens reads its research file first. When this ticket was written, neither `REVIEW.md`'s table of lenses nor `CONTEXT.md`'s table of research files named it; ticket 26 put to the maintainer whether to add it. Questions to put to the reviewers:

1. Does the proposal choose, sketch or imply a design anywhere beyond the options it sets out and the sketch the maintainer allowed?
2. Is any open question answered, or any "Until decided" behaviour changed?
3. Does any text say "because" of a comparable whose stated reason and fit are not written down?
4. Does the sketch's `README.md` say what it claims and where its claims end, and does it agree with the specification where it claims anything?

- [x] The proposal covers each question above, with options and costs, and recommends none unless asked
- [x] The sketch is under `.scratch/prototype-libraries/`, with a `README.md`, and the maintainer confirmed the exception covers it
- [x] Each comparable cited informs, unless its stated reason and fit are written down
- [x] No open question is closed, and the specification is not edited
- [x] The adversarial review ran as `REVIEW.md` says, and the hand-back lists every finding with its verdict, its resolution and the reviewing model
- [x] No code is added to the crates

## Proposal

This proposal sets out options and their costs for each of the six questions above, as checked against `docs/specs/transect-client.allium` at commit `1d11a27`. It recommends no option, closes no open question, does not edit `docs/specs/transect-client.allium`, and adds no code to the crates. Every comparable cited below **informs** the options and costs; none justifies choosing one. The primary-source checks, quotations, and fit analyses for the comparables live in `.scratch/client-spec/research/32-how-third-party-libraries-declare-tables.md` (hereafter `research/32`), alongside earlier findings in `research/16`, `research/23`, and `research/31`.

### 1. Reaching the confluence

Today (`docs/specs/transect-client.allium`, commit `1d11a27`), a `Confluence` is an explicit object created by `DeveloperCreatesConfluence(developer)`, tables belong to one `Confluence` (`Table.confluence`), `DeclareTable` attaches `config.queue_capacity` and `config.max_row_size` when a table is first declared (open question 16), and `OpenCountersForLateTable` makes tables declared while a run is in force usable at once. Four architectural options address how a third-party library reaches a confluence or declares without one:

#### Option R1: Explicit hand-off (host passes `&Confluence` / `confluence`, or invokes a library binder)

- **How it works.** The library holds no global state. It exposes a registration function or binder (for example `register_tables(confluence, ...)` returning typed table handles) or accepts a `Confluence` in its constructor. The host creates its `Confluence(config)`, calls each library's registration function during start-up, and then calls `establish`. On the serving path, the library writes either through a host-passed `ClientHandle` (inheriting the host's tenant binding) or by opening a short-lived handle on a `Confluence` it was given.
- **Before the host creates a confluence or establishes.** The library cannot declare before the host creates a `Confluence` and hands it over. Declarations made before `establish` are attached to the `Confluence` and receive `TableCounters` in `AttachRun` when `establish` starts; writes made before `establish` hit `DiscardWriteWithoutRun` and are counted in `discarded_not_established`. Declarations made after `establish` (for example inside a lazily constructed library object) hit `OpenCountersForLateTable` and become usable immediately.
- **Informed by:** Rust `prometheus-client` (`research/32` O1), Micrometer's `MeterBinder` (`research/32` C3), and explicit logger passing in `slog-rs`, `zap`, and `go-kit/log` (`research/16` H1, H2, H4).
- **What it gives.** Zero global state, zero import-time side effects, identical semantics in Rust and Python (`CONTEXT.md` standing guidance), host `Config` is guaranteed to exist before any library declares (open question 16), and unit tests isolate cleanly without global races.
- **Costs.**
  - Every host must explicitly wire every instrumented library into its `Confluence`; transitive dependencies (a library inside a library) are invisible unless the intermediate library threads `Confluence` or re-exports a binder.
  - Library functions that do not take a handle, context, or client object cannot emit telemetry without changing their signatures (the plumbing cost noted in Prometheus's client-library guidelines, `research/32` C2).
  - **Non-atomic multi-table registration.** Because declared tables last for the life of their confluence (`entity Confluence`: nothing removes one), if a library's `register_tables` declares table 1 and fails on table 2, table 1 stays permanently orphaned on the confluence unless the host creates a fresh confluence or an atomic batch-declare API is added.

#### Option R2: Process-global default confluence (with optional explicit override)

- **How it works.** The client library provides one process-wide default `Confluence` (for example `transect::default_confluence()` / `transectpy.default_confluence()`), alongside `Confluence::new(...)` / `Confluence(...)`. Third-party libraries declare against the default confluence by default — at module import time in Python, or lazily via `OnceLock` on first construction/use in Rust — and optionally accept an explicit `Confluence` for tests. The host calls `establish` on the default confluence.
- **Before the host creates a confluence or establishes.** The default confluence exists lazily on first access, inert with no run. Early declarations succeed before `establish`; early writes are discarded and counted in `discarded_not_established`. When the host later calls `establish` on the default confluence, `AttachRun` opens `TableCounters` for every table already declared.
- **Informed by:** OpenTelemetry's global default `MeterProvider` and Python's optional `meter_provider=` (`research/32` C1), Prometheus Python's default `REGISTRY` with `registry=` (`research/32` C2), Micrometer's `Metrics.globalRegistry` (`research/32` C3), Rust `metrics` (`research/32` C4), and Python `logging` (`research/32` C5).
- **What it gives.** Zero host registration wiring for instrumented libraries, automatic participation by transitive dependencies, and library free functions can emit telemetry without threading a `Confluence` through their signatures.
- **Costs.**
  - **Config ordering tension (open question 16).** In today's specification, `DeclareTable` copies `config.queue_capacity` and `config.max_row_size` when a table is first declared, and neither has a default. If a Python library declares on `default_confluence()` at `import` time (before `main()` configures `Config`), either the default confluence must take configuration from defaults/environment variables, or `DeclareTable` must stop binding `Config` until `establish` (matching Micrometer's late-filter ordering hazard in `research/32` C3).
  - **Rust vs Python timing asymmetry.** Python executes declarations at module import time; Rust has no import-time hook (without Option R4's linker/constructor machinery), so Rust libraries declare lazily on first construction or first call — often *while a run is already in force* (bearing directly on open question 36).
  - **Import side effects and surprise tables.** Simply importing a helper library registers its tables on the default confluence (the hazard `prometheus-client`'s maintainer cites in `research/32` O1).
  - **Semver split-brain in Rust.** Two crates depending on semver-incompatible major versions of `transect` each link their own static `default_confluence()` (`research/16` A3; `research/32` C4).
  - **Parallel-test collisions and Q24 mismatches.** Sharing one global confluence breaks parallel `Fake` tests under `OneRunInForcePerConfluence`, and mixing a host-created `Confluence` with a library bound to `default_confluence()` silently triggers open question 24's foreign-table discard.

#### Option R3: Detached declaration values with late binding (explicit inclusion R3a, or global pending proxy R3b)

- **How it works.** Libraries construct standalone, immutable `TableDef` (or `TableBundle`) values at module/crate scope with **no `Confluence` at all**. Binding them to a `Confluence` happens in one of two ways:
  - **R3a (Explicit host inclusion).** The host creates `Confluence(config)` and calls `confluence.declare_all(lib.TABLES)` (or `lib.register(confluence)`). Library code writes by passing its `TableDef` (or the returned `Table` handle) to a host-supplied `ClientHandle`.
  - **R3b (Global pending proxy).** Declaring a detached proxy table appends to a process-global pending list; when the host creates or binds its `Confluence(config)` (before `establish`), pending declarations are replayed onto it, upgrading the proxy handles to real tables (as OpenTelemetry Python's `_ProxyMeterProvider` and Micrometer's `CompositeMeterRegistry.add` do, `research/32` C1, C3).
- **Before the host creates a confluence or establishes.** Under R3a, detached `TableDef` values are inert data with no side effects until the host registers them. Under R3b, proxy declarations record definitions before any `Confluence` exists; writes through an unbound proxy are discarded (and cannot be counted on a confluence that does not exist yet unless a process-wide pre-bind counter is added).
- **Informed by:** OpenTelemetry Python's `_ProxyMeterProvider` / `_ProxyInstrument` (`research/32` C1) and Micrometer's `CompositeMeterRegistry` replay (`research/32` C3).
- **What it gives.** Decouples declaring table definitions from `Confluence` construction and `Config` ordering (open question 16): R3a keeps zero global state while letting libraries export static schema constants; R3b allows import-time library declarations without requiring `Config` before import.
- **Costs.**
  - **R3a:** Still requires explicit host wiring. If a library writes using a raw `TableDef` that the host forgot to register on that confluence, the client must either discard it (like open question 24) or auto-declare lazily on write — and auto-declaring on write cannot fail loudly without violating `NeverFailsNeverBlocks`.
  - **R3b:** Defers declaration refusals away from the library's declaration site to the host's bind call (losing the declaring call stack in Python/Rust), adds proxy indirection to every write (OpenTelemetry Rust `0.33.1` omits proxies, though whether hot-path indirection motivated that is `Inferred` in `research/32` C1 — no primary source checked states that reason), and retains global state for tests and Rust semver split-brain.

#### Option R4: Automatic discovery (`inventory` / `linkme` in Rust; `importlib.metadata.entry_points` in Python)

- **How it works.** Libraries advertise table declarations statically — via `inventory::submit!` or `#[distributed_slice]` in Rust, and via `entry_points` metadata in `pyproject.toml` / `*.dist-info` in Python. The host calls `confluence.discover()` (or `Confluence::new` discovers automatically) before `establish`.
- **Before the host creates a confluence or establishes.** Nothing runs before `discover()` (for `linkme` and Python `entry_points`; `inventory` runs life-before-main constructors). Once `discover()` runs on a configured `Confluence`, every discovered table is declared before `establish`.
- **Informed by:** `dtolnay/inventory`, `dtolnay/linkme`, and Python's Entry Points specification (`research/32` O2).
- **What it gives.** Eliminates both a central host registration list and import-order sensitivity: the host supplies `Config` first and then discovers every linked crate's or installed package's declarations in one call before `establish`.
- **Costs.**
  - **Breaks "one behaviour for Rust and Python".** Rust link-time collection discovers every crate linked into the binary (including dev-dependencies during tests), while Python `entry_points` discovers only *installed* distributions with `*.dist-info` (missing local modules or scripts) and must import each module on `.load()`.
  - **Linker and platform fragility in Rust.** Although the earlier unused-module bug (`rust-lang/rust#47384`) was fixed in `rustc 1.62.0`, unreferenced dependency crates are still not linked without an explicit reference (e.g. `extern crate`), GNU `ld` COFF `--gc-sections` still strips `linkme` sections on `x86_64-pc-windows-gnu` (`linkme#25`, `rust-lang/rust#145362`), `inventory` silently yields zero entries on unsupported platforms, and both use `unsafe` internally and emit `unsafe` tokens in their macro expansions (`research/32` O2; whether `rustc` rejects those expansions under a caller's `#![forbid(unsafe_code)]` is Unverified).
  - **Nondeterministic conflict outcomes.** Rust `inventory` and `linkme` give no ordering guarantee, so if two discovered libraries conflict on `(namespace, name)`, which one succeeds first and which is refused is arbitrary.
  - **No opt-out for unwanted transitive libraries.** Every installed/linked library's tables are pulled in unless the host configures an allow/deny filter.

---

### 2. Modelling it in `docs/specs/transect-client.allium`

The specification is **not edited** by this ticket. Below are five modelling options — covering nothing, a declarer parameter or event, reaching state, a table/definition field, and a library actor — each showing the exact Allium text it would leave in `docs/specs/transect-client.allium` if adopted, together with its costs. Every snippet below was spliced into a temporary copy of `docs/specs/transect-client.allium` in `ai_tmp/` and checked against the pinned `.tools/bin/allium` (`3.6.1`) with zero diagnostics and zero findings.

#### Option M1: Add nothing (keep `HostProcess` and `DeveloperDeclaresTable`)

- **Text it would leave in `docs/specs/transect-client.allium`:** no change to entities, rules, invariants, or surfaces. The existing comment over `surface Declaring` already records third-party libraries:

```allium
-- The developer, at global scope. Third-party libraries, as well
-- as the host application's own code, are expected to declare
-- tables.
surface Declaring {
    facing developer: HostProcess

    provides:
        DeveloperCreatesConfluence(developer)
        DeveloperDeclaresTable(developer, confluence, definition)
```

- **Costs.** Keeps the specification minimal and honest about what the client can observe at runtime (host code and third-party library code execute inside the same `HostProcess`). Does not model a process-global default confluence (R2), deferred pending declarations (R3b), or any distinction between host and library refusals (if open question 36 ever wanted to separate them).

#### Option M2: Distinguish declarer parameter (M2a) or event (M2b) on `surface Declaring`

- **Text it would leave in `docs/specs/transect-client.allium` (variant M2a — `enum DeclarerKind` stored on `Table` and passed on `DeveloperDeclaresTable`):**
  *(Note: Allium `3.6.1` forbids type annotations on rule trigger parameters and flags an `enum` unused unless referenced by a field type, so `DeclarerKind` is referenced on `entity Table`.)*

```allium
-- New enum:
enum DeclarerKind { host | library }

-- On entity Table:
entity Table {
    confluence: Confluence
    definition: TableDefinition
    declarer: DeclarerKind
    capacity: Integer               -- rows its queue may hold
    max_row_size: Integer           -- a row exactly this size is accepted

    is_keyed: definition.kind = keyed_state
    is_tenant_scoped: definition.tenant_scope = tenant_scoped
}

-- Updated rules:
rule DeclareTable {
    when: DeveloperDeclaresTable(developer, confluence, definition, declarer)
    requires: definition.tenant_scope != null
    requires: not confluence.tables.any(t => t.definition.namespace = definition.namespace and t.definition.name = definition.name)
    ensures: Table.created(
        confluence: confluence, definition: definition, declarer: declarer,
        capacity: config.queue_capacity, max_row_size: config.max_row_size
    )
}

-- Identical means every part of the declaration: the maintainer's answer was
-- "everything", queue capacity and maximum row size included. Today a
-- declaration carries neither, so the definition and declarer must match
-- (open question 16). The developer is given the table that already exists.
rule RedeclareIdenticalTable {
    when: DeveloperDeclaresTable(developer, confluence, definition, declarer)
    requires: confluence.tables.any(t => t.definition = definition and t.declarer = declarer)
    ensures: ExistingTableReturned(confluence: confluence, definition: definition)
}

-- In rule InheritedConfluenceCarriesState:
        for table in copy.origin.tables:
            Table.created(
                confluence: copy, definition: table.definition, declarer: table.declarer,
                capacity: table.capacity, max_row_size: table.max_row_size
            )

-- In surface Declaring:
    provides:
        DeveloperCreatesConfluence(developer)
        DeveloperDeclaresTable(developer, confluence, definition, declarer)
```

- **Text it would leave in `docs/specs/transect-client.allium` (variant M2b — separate `LibraryDeclaresTable` event and rules on `surface Declaring`, preserving today's interim semantics without resolving open question 36):**

```allium
-- New rules beside DeclareTable and RedeclareIdenticalTable:
rule LibraryDeclareTable {
    when: LibraryDeclaresTable(developer, confluence, definition)
    requires: definition.tenant_scope != null
    requires: not confluence.tables.any(t => t.definition.namespace = definition.namespace and t.definition.name = definition.name)
    ensures: Table.created(
        confluence: confluence, definition: definition,
        capacity: config.queue_capacity, max_row_size: config.max_row_size
    )
}

rule LibraryRedeclareIdenticalTable {
    when: LibraryDeclaresTable(developer, confluence, definition)
    requires: confluence.tables.any(t => t.definition = definition)
    ensures: ExistingTableReturned(confluence: confluence, definition: definition)
}

-- In surface Declaring:
    provides:
        DeveloperCreatesConfluence(developer)
        DeveloperDeclaresTable(developer, confluence, definition)
        LibraryDeclaresTable(developer, confluence, definition)
```

- **Costs.** Makes it possible for rules or guarantees to treat host and library declarations differently (for example, under open question 36). Under the settled "identical means everything" rule (`RedeclareIdenticalTable` / open question 16), M2a requires `t.declarer = declarer` for an identical redeclaration, so a host and a library declaring the same `(namespace, name)` with identical `definition` conflict loudly unless `declarer` is explicitly exempted from equality (which would revisit that settled rule). Moreover, inside one OS process the client cannot enforce which code calls which entry point unless the API exposes two distinct surfaces; without a behavioural difference between the two, the extra enum/rules add ceremony without changing any invariant.

#### Option M3: Model reaching state — a default confluence (M3a, for R2) or pending declarations (M3b, for R3b)

- **Text it would leave in `docs/specs/transect-client.allium` (variant M3a, for Option R2 — one default confluence per process):**

```allium
-- On entity HostProcess (projection used by both default-confluence rules):
entity HostProcess {
    alive: Boolean
    fork_child: Boolean

    confluences: Confluence with process = this
}

-- On entity Confluence:
entity Confluence {
    process: HostProcess
    is_default: Boolean
    origin: Confluence?
    -- ...existing fields unchanged...
}

-- Updated CreateConfluence and new ObtainDefaultConfluence / ReturnExistingDefaultConfluence:
rule CreateConfluence {
    when: DeveloperCreatesConfluence(developer)
    ensures: Confluence.created(
        process: developer, is_default: false, origin: null, latest_run: null,
        discarded_not_established: 0, discarded_closing: 0, discarded_client_closed: 0
    )
}

rule ObtainDefaultConfluence {
    when: DeveloperObtainsDefaultConfluence(developer)
    requires: not developer.confluences.any(c => c.is_default)
    ensures: Confluence.created(
        process: developer, is_default: true, origin: null, latest_run: null,
        discarded_not_established: 0, discarded_closing: 0, discarded_client_closed: 0
    )
}

rule ReturnExistingDefaultConfluence {
    when: DeveloperObtainsDefaultConfluence(developer)
    requires: developer.confluences.any(c => c.is_default)
    ensures: ExistingDefaultConfluenceReturned(process: developer)
}

-- Updated ForkCopiesConfluence:
rule ForkCopiesConfluence {
    when: HostForks(host, confluence, child)
    requires: confluence.process = host
    requires: child.fork_child
    ensures: Confluence.created(
        -- Illustrative placeholder: whether an inherited default confluence
        -- keeps is_default: confluence.is_default (which also needs the guard
        -- `requires: not (confluence.is_default and child.confluences.any(c => c.is_default))`
        -- to preserve AtMostOneDefaultConfluencePerProcess) or resets to
        -- is_default: false is an open fork trade-off (see Costs below).
        process: child, is_default: false, origin: confluence, latest_run: null,
        discarded_not_established: 0, discarded_closing: 0, discarded_client_closed: 0
    )
}

-- New invariant:
invariant AtMostOneDefaultConfluencePerProcess {
    for a in Confluences:
        for b in Confluences:
            a != b and a.process = b.process and a.is_default implies not b.is_default
}

-- In surface Declaring:
    provides:
        DeveloperCreatesConfluence(developer)
        DeveloperObtainsDefaultConfluence(developer)
        DeveloperDeclaresTable(developer, confluence, definition)
```

- **Text it would leave in `docs/specs/transect-client.allium` (variant M3b, for Option R3b — detached pending declarations replayed atomically onto a confluence under today's `LoudFailure` interim):**

```allium
-- On entity HostProcess:
entity HostProcess {
    alive: Boolean
    fork_child: Boolean

    pending_declarations: PendingDeclaration with process = this
    active_pending: pending_declarations where status = pending
}

-- New entity:
entity PendingDeclaration {
    process: HostProcess
    definition: TableDefinition
    status: pending | bound

    transitions status {
        pending -> bound
        terminal: bound
    }
}

-- New rules:
rule StagePendingDeclaration {
    when: DeveloperStagesDeclaration(developer, definition)
    requires: definition.tenant_scope != null
    ensures: PendingDeclaration.created(
        process: developer, definition: definition, status: pending
    )
}

-- Under today's interim of open question 36, binding is all-or-nothing:
-- if any pending declaration conflicts with an existing table on confluence
-- or with another pending declaration in the same batch, this rule does not
-- match, failing loudly and changing nothing.
rule BindPendingDeclarations {
    when: HostBindsPendingDeclarations(host, confluence)
    requires: confluence.process = host
    requires: not confluence.is_inherited
    requires: not host.active_pending.any(d =>
        confluence.tables.any(t =>
            t.definition.namespace = d.definition.namespace
            and t.definition.name = d.definition.name
            and t.definition != d.definition
        )
    )
    requires: not host.active_pending.any(a =>
        host.active_pending.any(b =>
            a.definition.namespace = b.definition.namespace
            and a.definition.name = b.definition.name
            and a.definition != b.definition
        )
    )
    ensures:
        for decl in host.active_pending:
            PendingDeclarationBindRequested(confluence: confluence, declaration: decl)
}

rule BindNewPendingDeclaration {
    when: PendingDeclarationBindRequested(confluence, declaration)
    requires: declaration.status = pending
    requires: not confluence.tables.any(t => t.definition.namespace = declaration.definition.namespace and t.definition.name = declaration.definition.name)
    ensures:
        declaration.status = bound
        Table.created(
            confluence: confluence, definition: declaration.definition,
            capacity: config.queue_capacity, max_row_size: config.max_row_size
        )
}

rule BindIdenticalPendingDeclaration {
    when: PendingDeclarationBindRequested(confluence, declaration)
    requires: declaration.status = pending
    requires: confluence.tables.any(t => t.definition = declaration.definition)
    ensures:
        declaration.status = bound
        ExistingTableReturned(confluence: confluence, definition: declaration.definition)
}

-- In surface Declaring:
    provides:
        DeveloperCreatesConfluence(developer)
        DeveloperDeclaresTable(developer, confluence, definition)
        DeveloperStagesDeclaration(developer, definition)

-- In surface Establishing:
    provides:
        HostBindsPendingDeclarations(host, confluence)
        HostEstablishes(host, confluence, reporter, location?)
        HostEndsEstablish(host, run)
        HostForks(host, confluence, child)

    @guarantee LoudFailure
        -- An establish or bind that is refused fails loudly and changes
        -- nothing: an exception in Python, an error result in Rust, never a
        -- panic. If the host catches it, the confluence is as it was: inert
        -- if it had no run, still in its run if a refused establish was
        -- nested inside an open one, and with pending declarations still
        -- pending if a bind was refused.
```

- **Costs.**
  - **M3a:** Creates a fork dilemma on `is_default`:
    - If `ForkCopiesConfluence` copies `is_default: confluence.is_default` into the child, it must add `requires: not (confluence.is_default and child.confluences.any(c => c.is_default))` to preserve `AtMostOneDefaultConfluencePerProcess` (in case `child` already obtained a default confluence), and the inherited default confluence stays inert (`InheritedConfluencesStayInert`), preventing the child from obtaining a fresh default confluence (blocking `EstablishFakeReporter` on a child-created default confluence).
    - If `ForkCopiesConfluence` resets `is_default: false`, `InheritedConfluenceCarriesState` copies the parent's tables and open handles onto that inherited (`is_default: false`) confluence (where inherited-handle writes to inherited tables hit `DiscardWriteWithoutRun`); a subsequent `ObtainDefaultConfluence` in the child creates a new empty default confluence (`is_default: true`), so writes using pre-fork library table handles (belonging to the inherited confluence) through newly opened handles on the child's default confluence — or newly declared tables on the child's default confluence written through inherited handles — cross confluences and trigger open question 24's foreign-table discard.
  - **M3b:** Introduces a two-phase lifecycle (`pending -> bound`) with four design choices to settle: (a) under today's interim of open question 36, the snippet above fails loudly and atomically at bind time if any pending declaration conflicts with `confluence` or with another pending declaration; alternative designs are refusing conflicts earlier at stage time (requiring cross-pending guards in `StagePendingDeclaration`) or adopting per-declaration quiet refusal (adding a `refused` status if open question 36 or start-up `LoudFailure` moves to a quiet path); (b) single-use process-scoped consumption (`pending -> bound` once per `HostProcess`) means a second `Confluence` in the same process (such as a parallel test) sees no pending declarations unless binding is modelled per confluence and non-consuming; (c) `ForkCopiesConfluence` does not copy `PendingDeclaration`s to a forked child without extra rules; and (d) whether `HostBindsPendingDeclarations` is permitted while `confluence.has_run` is true (which triggers `OpenCountersForLateTable`), and what becomes of writes made against a `pending` (or, under a quiet-refusal variant, `refused`) declaration.

#### Option M4: Add an optional provenance/scope field on `Table` (M4a) or `TableDefinition` (M4b)

- **Text it would leave in `docs/specs/transect-client.allium` (variant M4a — `scope: String?` on `entity Table`, attribution metadata only, `(namespace, name)` uniqueness unchanged):**

```allium
-- On entity Table:
entity Table {
    confluence: Confluence
    definition: TableDefinition
    scope: String?
    capacity: Integer               -- rows its queue may hold
    max_row_size: Integer           -- a row exactly this size is accepted

    is_keyed: definition.kind = keyed_state
    is_tenant_scoped: definition.tenant_scope = tenant_scoped
}

-- Updated rules:
rule DeclareTable {
    when: DeveloperDeclaresTable(developer, confluence, definition, scope?)
    requires: definition.tenant_scope != null
    requires: not confluence.tables.any(t => t.definition.namespace = definition.namespace and t.definition.name = definition.name)
    ensures: Table.created(
        confluence: confluence, definition: definition, scope: scope,
        capacity: config.queue_capacity, max_row_size: config.max_row_size
    )
}

-- Identical means every part of the declaration: the maintainer's answer was
-- "everything", queue capacity and maximum row size included. Today a
-- declaration carries neither, so the definition and scope must match
-- (open question 16). The developer is given the table that already exists.
rule RedeclareIdenticalTable {
    when: DeveloperDeclaresTable(developer, confluence, definition, scope?)
    requires: confluence.tables.any(t => t.definition = definition and t.scope = scope)
    ensures: ExistingTableReturned(confluence: confluence, definition: definition)
}

-- In rule InheritedConfluenceCarriesState:
        for table in copy.origin.tables:
            Table.created(
                confluence: copy, definition: table.definition, scope: table.scope,
                capacity: table.capacity, max_row_size: table.max_row_size
            )

-- In surface Declaring:
    provides:
        DeveloperCreatesConfluence(developer)
        DeveloperDeclaresTable(developer, confluence, definition, scope?)

-- Optionally in surface HandOver (for c in run.counters):
        for c in run.counters:
            c.table.definition.namespace
            c.table.definition.name
            c.table.scope
```

- **Text it would leave in `docs/specs/transect-client.allium` (variant M4b — `scope: String?` on `value TableDefinition` with `(scope, namespace, name)` uniqueness for Option N3):**

```allium
-- On value TableDefinition:
value TableDefinition {
    namespace: String
    name: String
    scope: String?
    kind: TableKind
    tenant_scope: TenantScope?
    columns: Set<ColumnDefinition>
    key: Set<String>
}

-- Updated DeclareTable comment and requires (uniqueness becomes (scope, namespace, name)):
-- Every table belongs to exactly one namespace, which its declaration
-- names, and within a confluence a table is known by its scope (if any),
-- namespace and name. A declaration that omits the tenant scope matches
-- neither rule here, and neither does one that repeats a scope, namespace
-- and name with any difference: both fail loudly and change nothing. Open
-- question 20 settles further causes of refusal, which these rules do not
-- model.
rule DeclareTable {
    when: DeveloperDeclaresTable(developer, confluence, definition)
    requires: definition.tenant_scope != null
    requires: not confluence.tables.any(t => t.definition.scope = definition.scope and t.definition.namespace = definition.namespace and t.definition.name = definition.name)
    ensures: Table.created(
        confluence: confluence, definition: definition,
        capacity: config.queue_capacity, max_row_size: config.max_row_size
    )
}

-- In surface Declaring:
    @guarantee RedeclarationReturnsTheSameTable
        -- Redeclaring a scope (if any), namespace and name with an identical
        -- definition gives back the table that already exists. Any difference
        -- within the same (scope, namespace, name) fails loudly.

-- In surface HandOver (both table definitions AND offered rows):
        for c in run.counters:
            c.table.definition.scope
            c.table.definition.namespace
            c.table.definition.name
            -- ...remaining fields unchanged...
        for row in run.offered_rows:
            row.counters.table.definition.scope
            row.counters.table.definition.namespace
            row.counters.table.definition.name
            -- ...remaining fields unchanged...

-- In surface HostLog:
    exposes:
        record.counters.table.definition.scope
        record.counters.table.definition.namespace
        record.counters.table.definition.name
        record.kind
        record.phase
        record.count

-- In surface FakeReporterRecords:
    exposes:
        for write in run.recorded_writes:
            write.table.definition.scope
            write.table.definition.namespace
            write.table.definition.name
            -- ...remaining fields unchanged...
```

- **Costs.** M4a keeps `(namespace, name)` uniqueness and includes `t.scope = scope` in `RedeclareIdenticalTable` to respect the settled "identical means everything" rule (`RedeclareIdenticalTable` / open question 16) — so two declarers supplying differing `scope`s for the same `(namespace, name)` still fail loudly even with identical columns unless `scope` is explicitly exempted from equality (revisiting that settled rule) — and adds attribution metadata that does not prevent collisions. M4b prevents collisions across distinct scopes, at the cost of **revisiting ticket 26's settled `(namespace, name)` table-identity decision** (answers 22 and 25), raising **open question 20** validity questions for `scope: String?` (whether `scope` shares the `[A-Za-z0-9_]` character grammar, length limit, reserved-word list, and case-folding rule, and whether `scope: ""` is refused or treated as distinct from `scope: null`), and widening `TableDefinition`, `DeclareTable`, `surface Declaring` (`RedeclarationReturnsTheSameTable`), `surface HandOver` (both table definitions and offered rows), `surface HostLog`, and `surface FakeReporterRecords`. Both variants overlap with open question 9 (what a namespace promises), open question 15 (hand-over form), and ticket 31 (how components identify themselves).

#### Option M5: Model a third-party library as its own actor (`entity Library` and `surface LibraryDeclaring`)

- **Text it would leave in `docs/specs/transect-client.allium`:**

```allium
-- New plain entity (no creation rule, per docs/how-to/work-with-the-specs.md):
entity Library {
    process: HostProcess
}

-- New rules beside DeclareTable and RedeclareIdenticalTable:
rule LibraryDeclareTable {
    when: LibraryDeclaresTable(library, confluence, definition)
    requires: confluence.process = library.process
    requires: definition.tenant_scope != null
    requires: not confluence.tables.any(t => t.definition.namespace = definition.namespace and t.definition.name = definition.name)
    ensures: Table.created(
        confluence: confluence, definition: definition,
        capacity: config.queue_capacity, max_row_size: config.max_row_size
    )
}

rule LibraryRedeclareIdenticalTable {
    when: LibraryDeclaresTable(library, confluence, definition)
    requires: confluence.process = library.process
    requires: confluence.tables.any(t => t.definition = definition)
    ensures: ExistingTableReturned(confluence: confluence, definition: definition)
}

-- Updated header comment on surface Declaring:
-- The host application's developer, at global scope. Third-party
-- libraries declare through surface LibraryDeclaring below.
surface Declaring {
    -- ...unchanged body...
}

-- New surface:
-- A third-party library declaring tables against a confluence in the same process.
surface LibraryDeclaring {
    facing library: Library

    provides:
        LibraryDeclaresTable(library, confluence, definition)

    @guarantee LoudFailure
        -- A library declaration that is refused fails loudly and changes
        -- nothing: an exception in Python, an error result in Rust, never a
        -- panic (under today's interim of open question 36).

    @guarantee RedeclarationReturnsTheSameTable
        -- Redeclaring a namespace and name with an identical definition
        -- gives back the table that already exists. Any difference fails
        -- loudly.

    @guarantee NothingAcrossRuns
        -- The client enforces nothing about a definition that changed
        -- between runs. Each run's local databases carry the definitions
        -- they were written with.
}
```

- **Costs.** Gives third-party libraries their own actor, surface, and guarantees (allowing future rules or open question 36 to separate host and library declarations cleanly). However, inside a single OS process the client still cannot distinguish host code from library code unless the API exposes separate entry points, and if library declarations behave identically to host declarations today, the extra entity, surface, and duplicated rules add ceremony without changing any invariant.

---

### 3. Names: avoiding collisions, open question 9, and ticket 31

#### Current specification constraints and how this meets open question 9 and ticket 31

- **Every table has one required namespace, with no default** (`DeclareTable`, settled in ticket 26 answers 22 and 25; open question 10 was removed). Within a confluence, a table is uniquely identified by `(namespace, name)`.
- **Character grammar settled in open question 20:** table, namespace, and column names may hold **only ASCII letters, digits, and underscores** (`[A-Za-z0-9_]`; further grammar details and case folding remain open in open question 20). Consequently, dot-separated conventions such as OpenTelemetry's illustrative example `io.opentelemetry.contrib.mongodb` (`research/32` C1) or Python `logging`'s `orgname.foo` (`research/32` C5) cannot be used verbatim as Transect namespaces without translating `.` to `_` (or revisiting open question 20).
- **Meeting open question 9 ("Should a namespace promise anything beyond a name? Until decided, it is a name only").** `CONTEXT.md` notes a downstream leaning: atomic publishing per namespace. If third-party libraries also use `namespace` as their collision-avoidance bucket (for example, every library claims a namespace named after its package), then `namespace` does double duty: *library author identity* vs *host domain/publishing boundary*. If a host later wants atomic publishing across one application domain including a library's tables (or wants to isolate two libraries), a single fixed library-chosen namespace cannot serve both roles unless the host can override it or a separate attribute carries component identity.
- **Meeting ticket 31 (worked and handed back on 2026-12-04).** Ticket 31's research file (`.scratch/client-spec/research/31-how-an-application-and-its-components-identify-themselves.md`) is complete and surveyed thirteen comparables across telemetry, logs, and data pipelines. Its findings show two main patterns for keeping components inside one application — and tables across multiple applications feeding one collector/store — distinct:
  1. *A separate component attribute beside the name:* OpenTelemetry's Instrumentation Scope stated once per handle (`research/31` A1; `research/32` C1), Snowplow's tracker namespace (`research/31` C2), or ECS's `event.module`/`event.dataset` (`research/31` B2).
  2. *A prefix or namespace inside the name:* Prometheus's application metric-name prefix (`research/31` A2) and three-part `namespace_subsystem_name` (`research/32` C2), CloudEvents' reverse-DNS `type` (`research/31` B3), Snowplow's vendor prefix (`research/31` C2), and syslog's `@<enterprise number>` (`research/31` B1).
  Ticket 31 also found that across nearly all comparables, uniqueness of operator- or library-chosen names is an unpoliced convention (no central registry, fitting `CONTEXT.md`'s low-coordination guidance), and that `surface HandOver` currently carries no producer or component identity beyond `run.id`, `namespace`, and `name`.

#### Options for collision avoidance

#### Option N1: Library-chosen namespace by convention (package/crate name in `[A-Za-z0-9_]`, lowercase by convention; case folding is open in OQ 20)

- **How it works.** Documentation advises library authors to declare tables under a namespace derived from their published crate/package name (or `<org>_<library>`), using only ASCII letters, digits, and underscores (for example `acme_http_pool`), and never generic names like `http`, `db`, or `metrics`. When one library is instantiated twice against different resources in one process, it distinguishes instances with a column (as Prometheus advises with labels, `research/32` C2) rather than dynamic table names.
- **Informed by:** OpenTelemetry's Instrumentation Scope naming (`research/32` C1), Python `logging`'s `orgname.foo` advice (`research/32` C5), and `research/31`'s prefix/namespace comparables.
- **Costs.**
  - Zero API surface and zero coordination (`CONTEXT.md` standing guidance).
  - No built-in escape hatch if two unrelated libraries pick the same namespace and table name (for example both declare `("http", "requests")` with different columns): the second fails loudly under `LoudFailure`, and the host cannot resolve it without modifying one of the libraries.
  - Couples `namespace` to library identity, which creates friction if open question 9 assigns namespaces a host-controlled downstream publishing promise.

#### Option N2: Host-controlled namespace override or prefixing (scoped registration)

- **How it works.** Libraries supply a default namespace (as in N1), and either the library's registration function accepts a `namespace` parameter (under R1/R3a) or `Confluence` offers a scoped view (`confluence.with_namespace("billing_http")` / `confluence.with_prefix("billing")`) that overrides or prefixes the namespace of every table declared through it.
- **Informed by:** Rust `prometheus-client`'s `Registry::sub_registry_with_prefix` (`research/32` O1).
- **Costs.**
  - Gives the host a coordination-free escape hatch to resolve any collision between two third-party libraries and to align library tables with host publishing namespaces (open question 9).
  - Downstream dashboards, queries, or schemas that expect a fixed library namespace (`acme_http_pool.pool_acquire`) must know the host's chosen namespace; and library write calls must reference the returned `Table` handle rather than hardcoding `(namespace, name)`.
  - **Non-atomic retry hazard.** Because tables on a `Confluence` cannot be removed (`entity Confluence`), catching `DeclarationError` after a library's second or later table collides and retrying with a different `namespace=` on the *same* confluence leaves earlier tables permanently orphaned on that confluence (receiving `TableCounters`, `HandOver` definitions, and `RunDiagnostics` entries). Avoiding orphans requires assigning distinct namespaces up front, retrying on a fresh `Confluence`, or adding an atomic batch-declare API.
  - In Rust, if implemented as a scoped borrow like `prometheus-client`'s `sub_registry_with_prefix(&mut self) -> &mut Self`, it prevents late declarations after setup (`prometheus-client` instead handles dynamic subsystems via separate owned `Registry::with_prefix` instances composed at encode time, `research/32` O1, PR `#205`); an owned/cloned `ScopedConfluence` value avoids the borrow-lifetime limit.

#### Option N3: Separate component/library scope attribute alongside `namespace`

- **How it works.** Keep `namespace` for domain/publishing grouping (open question 9) and add an optional component/library scope identifier on `Table` (Option M4a) or `TableDefinition` (Option M4b) and optionally on `surface HandOver` (connecting directly to ticket 31). Either uniqueness stays `(namespace, name)` (scope is attribution metadata only, M4a), or uniqueness becomes `(scope, namespace, name)` so two libraries never collide even in the same namespace (M4b).
- **Informed by:** OpenTelemetry's Instrumentation Scope (`research/31` A1; `research/32` C1) and Snowplow's tracker namespace (`research/31` C2).
- **Costs.**
  - Cleanly separates library attribution from open question 9's namespace semantics and feeds directly into ticket 31's multi-component identification problem.
  - Under M4b (`(scope, namespace, name)` uniqueness), `scope` must be carried across `DeclareTable`, `surface HandOver` (both table definitions in `run.counters` and offered rows in `run.offered_rows`), `surface HostLog`, and `surface FakeReporterRecords`, and downstream storage and queries must also key tables by all three (which is outside the specification's Scope).

#### Option N4: Reserved prefix / central naming registry (contrasting boundary)

- **How it works.** Either reserve a small prefix for Transect's own tables (for example `transect_*` if ticket 07's diagnostics tables are ever added, aligning with open question 20's open reserved-words list), or maintain a central registry of library namespaces.
- **Informed by:** Python entry-point group naming (`PyPI name + .`, `research/32` O2) and RFC 9562 / OpenTelemetry declining central registries (`research/31` D1, A1).
- **Costs.** Reserving a client prefix is cheap and low-coordination, though it does not prevent collisions *between* two third-party libraries; a central registry contradicts `CONTEXT.md`'s standing guidance to prefer coordination-free or low-coordination solutions.

---

### 4. Refusals: impact on the host and interaction with open question 36

Today (`docs/specs/transect-client.allium`, commit `1d11a27`):

- `LoudFailure` on `surface Declaring` states: a refused declaration (omitted tenant scope, a conflicting redeclaration of `(namespace, name)`, or the validity causes settled in open question 20 once modelled) fails loudly and changes nothing — an exception in Python, an error result in Rust, never a panic.
- **Open question 36** asks whether a declaration refused *while a run is in force* should fail loudly, as one refused at start-up does. Until decided, every refused declaration fails loudly whenever it is made.
- `research/23` found that many quiet comparables' stated reasons (OpenTelemetry B1.9, B1.28, B1.43; Micrometer B3.9, B3.10, B3.14) rested on third-party libraries the host developer does not control, which `research/23` had set aside under constraint L2 before ticket 26 confirmed third-party libraries will declare tables. Those reasons now bear directly on open question 36, without settling it.

The table below sets out what a library's refused declaration does to the host under **today's interim**, under **open question 36's quiet-during-a-run alternative**, and — **beyond open question 36** — if start-up `LoudFailure` were also revisited to be quiet at all times, across the reaching options. No option here answers open question 36.

| Reaching option | Under today's interim (OQ 36 decided: **loud at all times**) | If OQ 36 decided: **quiet while a run is in force (loud only before a run)** | Beyond OQ 36: **quiet at all times** (revisiting start-up `LoudFailure`) |
| --- | --- | --- | --- |
| **R1 / R3a (Explicit host wiring before `establish`)** | **Python:** `register_tables(confluence)` raises `DeclarationError` inside the host's start-up code; the host can abort start-up or catch and degrade (or retry under N2, noting the non-atomic orphan-table cost if a second or later table collides after earlier tables succeeded). **Rust:** returns `Result<_, DeclarationError>`; host propagates `?` at start-up or handles it (with the same orphan-table caveat on partial registration). Late declarations inside a lazily created library object surface mid-run (exception in Python; `Result::Err` in Rust, which the library must either propagate into a business method or swallow). | Host-wired `register_tables(confluence)` runs *before* `establish`, so conflicts and invalid schemas still fail loudly at start-up. Only truly lazy declarations made *during* a run hit the quiet path (returning whatever quiet handle/outcome OQ 36 defines, without breaking the serving request). | Every declaration (even at start-up) follows the quiet path; host start-up never fails due to a library's bad or colliding table, at the cost of hiding misconfigured declarations until logs/diagnostics or downstream queries are inspected. |
| **R2 (Global default confluence)** | **Python:** import-time declaration raises `DeclarationError` during `import library`. If imported at start-up, the host fails fast; if lazily imported inside a request handler while a run is in force, an uncaught exception fails that request. **Rust:** no import hook, so lazy `OnceLock` declaration commonly fires *during a run*; because Transect's standing guidance is never to harm the host application (`CONTEXT.md`) and `surface Declaring`'s `LoudFailure` returns `Result::Err` rather than panicking, Rust libraries are pressured either to swallow `Err` into `Option::None` (silently disabling their telemetry — and stranding any earlier table already declared by that library as a permanent orphan on `default_confluence()`) or to make business constructors/methods fallible — or else panic in library code, harming the host. | Python top-level imports before `establish` fail loudly at start-up; Python lazy imports and Rust lazy `OnceLock` declarations firing during a run hit the quiet path instead of failing a serving call — but note a Rust/Python asymmetry: the same conflicting library fails start-up in Python (imported before `establish`) while quietly degrading in Rust (lazily declared after `establish`). | Both Python import-time and Rust lazy declarations follow the quiet path, restoring Rust/Python symmetry at the cost of silent start-up failures (logs/diagnostics only). |
| **R3b (Global pending proxy replayed at host bind)** | Refusals fire during the host's bind call (typically before `establish`), rather than at `import` or mid-request; host start-up sees `DeclarationError` / `Err`, though the stack trace points to replay rather than the library's declaration site. | Same as loud-at-all-times for every declaration staged before `establish`; only declarations staged *after* `establish` hit the quiet path. | Replay records/logs refused declarations and leaves those proxy handles inert without failing start-up. |
| **R4 (Auto-discovery before `establish`)** | `confluence.discover()` raises / returns `Err` during host start-up if any linked crate or installed package conflicts. Because discovery order is unspecified in Rust (`research/32` O2), which of two conflicting libraries is refused is nondeterministic, and a transitive package the host never uses can fail start-up. | Because `discover()` runs before `establish`, conflicts still fail start-up loudly; late dynamic loads (`dlopen` / late `discover()`) hit the quiet path. | Discovery logs/skips conflicting tables without failing start-up; nondeterministic order still means an arbitrary library wins the name. |

**Important constraint if open question 36 adopts any quiet path (from `research/23` L7).** A quiet refusal must still define what the declaring call returns and what later writes to it do. Three sub-options exist if OQ 36 goes quiet (none chosen here):

1. Return an **inert / no-op table handle** whose writes are discarded and counted (noting that logging either the refused declaration or writes to an inert handle through `HostLog` / `OnsetThenTotal` would require extending `LogRecord`, `FailureEpisode`, and `FailureKind` — which today require an existing `TableCounters` on a declared `Table` in an active `Run` — and intersects open question 22 on logging non-table discards), ensuring the second library never writes mismatched columns into the first library's table.
2. Return an **absent handle** (`Option::None` in Rust, `None` in Python) while leaving the confluence unchanged — preserving Rust/Python parity (note that returning `Result::Err` in Rust is already `LoudFailure`, not a quiet refusal), at the cost that every library write site must guard against `None` before calling `write` (in Python, passing `None` to `client.write` would otherwise raise `TypeError`/`AttributeError` and violate `NeverFailsNeverBlocks`, unless `write` accepts `None` as a no-op, which collapses into sub-option 1).
3. **Collision-avoidance mitigation (partial):** keep cross-scope definitions side by side by keying tables by `(scope, namespace, name)` (Option N3 / M4b). Note that this removes only cross-scope `(namespace, name)` collisions and does not define a quiet-refusal return value or write outcome for omitted tenant scope, open question 20 invalid definitions, or same-scope collisions (including two unscoped `scope: null` tables), which still require sub-option 1 or 2.

---

### 5. Tests: library tests and host tests with the fake reporter

Under `docs/specs/transect-client.allium`, `EstablishFakeReporter` creates a fake run on a `Confluence` with no location, data writer, or queue bound, applies the same declaration, row, and tenant rules, and exposes every write and its `WriteOutcome`, `Attribution`, `tenant`, and `tenant_dropped` via `FakeReporterRecords`. `OneRunInForcePerConfluence` forbids two overlapping runs on the same `Confluence` (even fake runs).

#### A. A library testing its own declarations and writes

- **Under R1 / R3a (explicit confluence).** Each test creates a fresh `Confluence(test_config)`, registers the library's tables, establishes a `Fake`, exercises the library, and asserts on `fake.writes` (accepted rows, column fit, tenant attribution, `tenant_dropped == False`, and refusal of invalid/conflicting declarations). Every test owns its own `Confluence`, so tests run fully in parallel (`cargo nextest`, `pytest -n auto`) with zero shared state.
- **Under R2 (global default confluence).**
  - *Pure global (no override parameter):* Parallel tests collide on `default_confluence().establish(Fake())` — the second test fails loudly with `AlreadyEstablished` (`OneRunInForcePerConfluence`). Furthermore, because declared tables last for the lifetime of their confluence (`entity Confluence`), a test cannot verify first-time declaration or conflict behaviour cleanly against a dirty global confluence. Running tests requires serialisation (a process-wide lock or single-threaded runner) and still cannot reset declared tables without a test-only reset API (which OpenTelemetry's Technical Committee declined globally, `research/32` C1, `research/16` C1).
  - *Hybrid (default confluence + optional `confluence=` parameter on library APIs):* Library unit tests pass a private `Confluence` and run in parallel, matching OpenTelemetry Python (`meter_provider=`) and Prometheus Python (`registry=`, `research/32` C1, C2). Cost: every library author must remember to plumb an optional `confluence` parameter (and in Rust, manage lifetimes or `Arc<Confluence>`/`&'static Confluence`).
  - *Thread-local / task-local override:* `research/16` A2/A3 and `research/32` C4 document serious hazards in Rust (`tracing` and `metrics`): thread-local overrides do not cross multi-threaded async executors (`tokio`), out-of-order guard drops corrupt restoration, and table handles bound before the override stay bound to the earlier confluence.
- **Under R3b / R4 (proxy / auto-discovery).** Library tests can create a private `Confluence` and explicitly bind/register just the library's own `TableDef`s, avoiding global state; however, calling `discover()` in a Rust test binary discovers every crate linked into the test target (including dev-dependencies and other test modules).

#### B. A host's tests meeting third-party libraries

- **Shared `Fake` records.** When a host wires third-party libraries into its `Confluence` (R1/R3a) or uses `default_confluence()` (R2), a host test that establishes `Fake()` captures **both** host rows and library rows in `fake.writes`.
  - *Cost to existing host test style:* A test written like `.scratch/prototype-confluence/scene_tests_with_fake_reporter.py` (`[log, build] = fake.writes` or `assert len(fake.writes) == 2`) breaks whenever a third-party library used by the code under test begins emitting rows. Host tests must either filter `fake.writes` by `(namespace, name)` (`[w for w in fake.writes if w.namespace == "billing" and w.name == "orders"]`, matching `surface FakeReporterRecords`) or omit wiring the library in unit tests that do not test it (possible under R1/R3a; impossible without an override under pure R2).
- **Silent disconnection hazard (open question 24).** Under a hybrid R2 design, if a host's test creates a fresh private `Confluence` and establishes `Fake()` on it, while a third-party library inside the code under test still holds tables declared on `default_confluence()`:
  - If the library writes through a handle opened on `default_confluence()`, those writes hit `DiscardWriteWithoutRun` (counted on `default_confluence()`, invisible in the host's `Fake`).
  - If the library writes through a host-passed `ClientHandle` opened on the test's private `Confluence`, the table belongs to a different confluence from the handle, so the write is discarded and counted on the test's confluence (settled in open question 24) rather than recorded as accepted.

---

### 6. The interface (Rust and Python sketch)

A throwaway sketch showing what a third-party library author and a host author write in **Python** and **Rust** — including isolated library tests and host tests with `Fake` — lives under `.scratch/prototype-libraries/`:

- `.scratch/prototype-libraries/README.md` — scope, claims, what is not claimed, strawman index, divergences, and where claims end.
- `.scratch/prototype-libraries/python_option_r1_explicit.py` — Python library (`acme_http_pool`), host wiring, and `Fake` tests under Option R1 (+ Option N2 namespace override), annotating host wiring, signature plumbing, and non-atomic multi-table registration costs.
- `.scratch/prototype-libraries/python_option_r2_global.py` — Python library, host, and `Fake` tests under Option R2 (process-global `default_confluence()` with optional `confluence=` override), annotating both what R2 avoids and its Config ordering (Q16), Q36 late refusal, Q24 cross-confluence write, and `OneRunInForcePerConfluence` test trade-offs.
- `.scratch/prototype-libraries/rust_option_r1_explicit.rs` — Rust crate (`acme_http_pool`), host binary, and `Fake` tests under Option R1 (+ Option N2), returning `Result<PoolTables, DeclarationError>` without panicking and annotating R1's costs.
- `.scratch/prototype-libraries/rust_option_r2_global.rs` — Rust crate, host binary, and `Fake` tests under Option R2 (`transect::default_confluence()` with `OnceLock` lazy declaration and `with_confluence` test override), annotating both what R2 avoids and the Rust-specific Q36, Q16, semver split-brain, and parallel-test trade-offs.

---

## Hand-back

The proposal is above in this ticket (Sections 1–6), its primary-source comparable research and fit analysis live in `.scratch/client-spec/research/32-how-third-party-libraries-declare-tables.md` (`research/32`), and the throwaway Rust and Python interface sketch lives under `.scratch/prototype-libraries/`. This ticket recommends no option, closes no open question, confirms no `Derived` statement, leaves `docs/specs/transect-client.allium` untouched, and adds no code, types, traits, dependencies, or decision records to the crates.

### Summary of deliverables

- **Proposal (Sections 1–6 above):**
  - *Reaching the confluence:* Options R1 (explicit hand-off / binder), R2 (process-global default confluence, pure or hybrid), R3a/R3b (detached schema constants / deferred proxy binding), and R4 (auto-discovery via `inventory`/`linkme` and Python `entry_points`), each with symmetric strengths and costs.
  - *Modelling it:* Five options (M1 nothing, M2a/M2b declarer parameter or event, M3a/M3b reaching state for default confluence or atomic pending declarations, M4a/M4b `scope` field on `Table` or `TableDefinition`, and M5 `entity Library` + `surface LibraryDeclaring`), each shown as exact Allium text checked against the pinned `.tools/bin/allium` (`3.6.1`) with zero diagnostics and zero findings in `ai_tmp/` without modifying `docs/specs/transect-client.allium`.
  - *Names, open question 9, and ticket 31:* Options N1 (convention), N2 (host-controlled override/prefixing), N3 (separate scope attribute), and N4 (reserved prefix / central registry boundary), grounded in ticket 26's settled `(namespace, name)` identity and `[A-Za-z0-9_]` character grammar, open question 9, and ticket 31's completed research (`research/31`).
  - *Refusals and open question 36:* Matrix across R1–R4 under today's interim, under OQ 36's quiet-during-a-run alternative, and (beyond OQ 36) if start-up `LoudFailure` were revisited, plus quiet-refusal return/write sub-options.
  - *Tests with the fake reporter:* Isolated library unit tests and host tests meeting third-party libraries under `OneRunInForcePerConfluence`, `FakeReporterRecords`, and open question 24's cross-confluence discard.
  - *The interface:* Throwaway Rust and Python sketches under `.scratch/prototype-libraries/` showing Options R1 (+ N2) and R2.
- **Research (`research/32-how-third-party-libraries-declare-tables.md`):** Seven comparables — five main (C1 OpenTelemetry, C2 Prometheus Python & guidelines, C3 Micrometer, C4 Rust `metrics`, C5 Python `logging`) and two that chose otherwise (O1 Rust `prometheus-client`, O2 `inventory`/`linkme` & Python `entry_points`) — each with every field under "Citing a comparable" in `CONTEXT.md`. Every comparable's fit verdict is **Informs**.
- **Throwaway sketch (`.scratch/prototype-libraries/`):** `README.md` (claims, non-claims, strawman index using `transectpy_sketch.py`'s scheme, divergences, and where claims end) plus `python_option_r1_explicit.py`, `python_option_r2_global.py`, `rust_option_r1_explicit.rs`, and `rust_option_r2_global.rs` (tracked via `!.scratch/prototype-libraries/` in `.gitignore` under the maintainer's 2026-12-06 exception).

### The maintainer's answers

Recorded verbatim before the adversarial review (`REVIEW.md` §1). Asked on 2026-12-06 before any network setup, web fetch, or writing `.scratch/prototype-libraries/`:

1. **Exception for `.scratch/prototype-libraries/`.** "Does the maintainer exception to AGENTS.md (as for .scratch/prototype-confluence/) cover writing the throwaway sketch under .scratch/prototype-libraries/?"
   > (Recommended) Yes, the exception covers .scratch/prototype-libraries/
2. **External precondition (web research).** "Ticket 32 external precondition: is read-only web research authorised for this session (for me and review/triage subagents; nothing posted, filed, or sent)?"
   > (Recommended) Yes, authorise read-only web research (and write research/32-how-third-party-libraries-declare-tables.md if comparables are cited)
3. **Environment setup and `just check`.** "This fresh VM does not have pixi, just, or the pinned 1.99.1 Rust toolchain installed yet, so baseline just check cannot run without setup. May I install pixi and run scripts/initialize.sh?"
   > (Recommended) Yes, install pixi and run scripts/initialize.sh (network) so just check runs for baseline and hand-back
4. **Adversarial review tooling.** "Neither the agy CLI nor the codex CLI is installed in this VM. How should the REVIEW.md adversarial reviews (Conformance, Breakage, plus Sources if comparables are cited) be run?"
   > (Recommended) Use independent Antigravity subagents here (same model) and record that agy/Codex CLIs were unavailable

### Adversarial review

- **Key moment and rounds.** One key moment (before hand-back, per ticket 32), run for two rounds (`REVIEW.md` §4 maximum). Because ticket 32 cites comparables in `research/32`, every round ran three parallel lenses: **Sources** (on `research/32` and ticket 32's citations), **Conformance**, and **Breakage**.
- **Tools, models, and why.** Neither `agy` nor `codex` CLI was installed in this VM. As authorised by the maintainer (answer 4 above), every reviewer and every triager ran as an independent Antigravity `self` subagent using the session's inherited model (`Model: inherit`, same model as the author), with no author conclusions passed to reviewers and independent triage subagents separate from both author and reviewers.
  - *Round 1 reviewers:* Sources (`8543d06bf5c97af9172165afdc1a75b4`), Conformance (`f263045597c99d566656ebb52fa01d4d`), Breakage (`613fd36ff7dd8afa925a95da8bb24633`).
  - *Round 1 triagers:* Sources (`a8e08239fafb2d3e7a47319136517dc4`), Conformance & Breakage (`96744a7b660af6f1aae4773b3c7da87c`).
  - *Round 2 reviewers:* Sources (`085231c2f07f76a119315a56bcfdc895`), Conformance (`4c3b15d66b7d0373824152168b6cbd66`), Breakage (`69580bf5462e8f43d0f8b42d33c940f3`).
  - *Round 2 triager:* Unified Sources, Conformance & Breakage (`5123b26e191e3ca0830d0bad06ceba49`).
- **Files (scratch, gitignored, uncommitted):** Full reviewer reports and triage reports live under `ai_tmp/client-spec-review/32/hand-back-round-1/` and `hand-back-round-2/`; Allium verification copies live under `ai_tmp/32-allium-check/` and `ai_tmp/32-allium-check-r2/`.

**Every finding (40 numbered findings and 6 suspicions/notes across Rounds 1 and 2).** All reviewers and triagers ran on Antigravity `self` subagents (`Model: inherit`; `agy`/`codex` CLIs unavailable).

| Round, lens | # | Finding | Verdict | Resolution |
| --- | --- | --- | --- | --- |
| R1, Sources | 1 | `rust-lang/rust#47384`, `linkme#31`, `inventory#32` presented as active bug despite fix in `rustc 1.62.0` (2022) | Valid | Distinguished fixed unused-module bug from active unreferenced-crate (`extern crate`) and GNU `ld` COFF `--gc-sections` (`linkme#25`, `rust#145362`) hazards in `research/32` O2, Fit, and ticket 32 R4 |
| R1, Sources | 2 | Fit table claims "OpenTelemetry's global is one-shot", contradicting Rust `0.33.1` (`RwLock` overwrite) and `otel-spec#3068` | Valid | Scoped one-shot to Python and noted Rust `0.33.1` `RwLock` overwrite and cross-SDK divergence (`#3068`) in `research/32` C1 and Fit |
| R1, Sources | 3 | Ticket 32 R3b drops `Inferred` qualifier on OpenTelemetry Rust omitting proxies | Valid | Restored explicit `Inferred` qualifier in ticket 32 R3b Costs |
| R1, Sources | 4 | `prometheus/client_rust#204` `sub_registry_with_prefix` paragraph was struck through as resolved by `encode_registry`/`encode_eof` | Valid | Recorded `#204`'s strikethrough and resolution in `research/32` O1, Fit, and ticket 32 N2 (refined to PR `#205` in R2 S1) |
| R1, Sources | 5 | `metrics_exporter_otel` cited without URL, version, quote, or disclosure that it is unofficial third-party (`0.3.1`) | Valid | Added `metrics/src/recorder/mod.rs` quote, official `metrics-exporter-prometheus`, and linked third-party `metrics-exporter-otel` `0.3.1` docs in `research/32` C4 |
| R1, Sources | 6 | Ticket 32 cites `research/32` C1 for `io.opentelemetry.contrib.mongodb` (absent there); Fit overstates "scope names use dots" | Valid | Quoted `specification/metrics/api.md` illustrative example in `research/32` C1 and narrowed Fit table and ticket 32 §3 |
| R1, Sources | 7 | C1 misattributes Python metrics proxies to PR `#1726` (tracer only); C1/C3 testing claims omit primary-source links | Valid | Split `#1726` (tracer) vs `#2169`/`#2254` (metrics) and added primary-source links/quotes for `InMemoryMetricReader` and `SimpleMeterRegistry` in `research/32` |
| R1, Sources | 8 | C3 `#4920` summary omits maintainer replies attributing Guice/Ktor warnings to instrumentation bugs and alters `sanyarnd`'s quote | Valid | Restored verbatim `sanyarnd` quote, `jonatan-ivanov` Vert.x reply, `o-nix` Ktor quote, and `brunobat` Quarkus quote in `research/32` C3 |
| R1, Sources | 9 | C2 attributes `clear()` requests to `#626/#671/#818/#921/#1141` when only `#1141` asks for `clear()` | Valid | Replaced with accurate linked attributions for `#537`, `#626`, `#921`, `#993`, `#1042`, `#1071`, and `#1141` in `research/32` C2 |
| R1, Sources | 10 | Undocumented `unsafe` claim for `inventory`/`linkme`; unattributed AI comment on `linkme#25`; UTC date off by 1 day and dropped `@aabmass `; 4 minor quote formatting defects | Valid | Added `inventory`/`linkme` source citations to `research/32` O2, anchored `linkme#25` on `HampusMat` (noting AI banner on `caniko` comment), fixed `2021-04-03 UTC` + `@aabmass `, and fixed all 4 quotes |
| R1, Conformance | 1 | §2 omits actor option and leaves M2, M3a, M3b, M4 Allium snippets incomplete | Valid | Replaced §2 with complete, `.tools/bin/allium` `3.6.1`-verified snippets for M1, M2a, M2b, M3a, M3b, M4a, M4b, and new actor option M5 |
| R1, Conformance | 2 | `README.md` mislabels `Q35` and `Q27` as `[follows]`; `rust_option_r1_explicit.rs` contradicts Q27 | Valid | Relabelled `Q35 [departs]`, fixed `Q27 [follows]` prose in `README.md`, and aligned Q27 comments in both Rust sketches |
| R1, Conformance | 3 | `README.md`/`python_option_r1_explicit.py` cite absent names (`host_health`, `discarded_foreign_table`, `Confluence` arg); omitted divergences & R2 `STRAWMAN` markers | Valid | Fixed all three mismatches, aligned Python R1 assertions to `(namespace, name)`, added `Divergences` section to `README.md`, and added `STRAWMAN` markers to R2 sketches |
| R1, Conformance | 4 | Missing links/dates/`History` in `research/32` O2 and misattributed `research/31` A2 `namespace_subsystem_name` | Valid | Scoped `research/31` A2 to application prefix vs `research/32` C2 `namespace_subsystem_name`, added `History` to O2, and reconciled primary-source links |
| R1, Conformance | 5 | Ticket 32 & Rust sketches misapply `NeverFailsNeverBlocks` and `AGENTS.md` invariant 3 to third-party declarations | Valid | Replaced with `CONTEXT.md` standing guidance ("never harms the host") and `surface Declaring` `LoudFailure` across ticket 32 §4 and both Rust sketches |
| R1, Conformance | 6 | §1 framing asymmetry (only R1 had Benefits bullet) and unmarked `Inferred` OTel Rust rationale | Valid | Gave R1, R2, R3a/R3b, and R4 symmetric **What it gives** / **Costs** bullets and restored `Inferred` on R3b |
| R1, Conformance | 7 | Lowercase `[a-z0-9_]` vs settled `[A-Za-z0-9_]` (OQ 20), unused `research/21`, Rust R2 missing `pool_health` write | Valid | Updated OQ 20 character class notes across ticket 32 and sketches, removed `research/21` from ticket 32 intro, added missing `pool_health` write in `rust_option_r2_global.rs` |
| R1, Conformance | S1 | External URLs/quotations & `Metrics.java` Jon Schneider attribution | Valid in part | External URL defects resolved under Sources F1–F10; `@author Jon Schneider` verified in `Metrics.java` Javadoc and cited explicitly |
| R1, Conformance | S2 | Verbatim fidelity of maintainer answers & baseline timing | Out of scope | Checked against verbatim hand-back record per `REVIEW.md` §1; no edit |
| R1, Conformance | S3 | `.scratch/prototype-libraries/__pycache__/` created on disk | Valid | Deleted `__pycache__/` and switched syntax checks to `python3 -B` with `ast.parse` |
| R1, Breakage | 1 | M3a fails `allium`, breaks `CreateConfluence`/`ForkCopiesConfluence` and repeated `default_confluence()` calls | Valid | Replaced M3a with verified `HostProcess.confluences` projection, `ReturnExistingDefaultConfluence`, updated `CreateConfluence`/`ForkCopiesConfluence`, and explicit fork dilemma |
| R1, Breakage | 2 | M3b fails `allium`, omits `RedeclareIdenticalTable`, violates `LoudFailure` on invalid declarations, breaks fork/multi-confluence | Valid | Added `transitions status`, `tenant_scope != null`, `not confluence.is_inherited`, surface hooks, and Costs notes (refined to atomic `LoudFailure` bind in R2 B1) |
| R1, Breakage | 3 | M2 Variant 1 fails `allium` (`enum` unused / arity mismatch); Variant 2 dead event passes vacuously | Valid | Replaced with verified M2a (`Table.declarer`, 4-arg rules) and M2b (`LibraryDeclareTable` / `LibraryRedeclareIdenticalTable`) |
| R1, Breakage | 4 | Multi-table `register_tables` + catch-and-retry / `.ok()` strands orphaned non-removable tables | Valid | Documented non-atomic orphan-table hazard in ticket 32 N2, §4 R1/R2 cells, `python_option_r1_explicit.py`, and `rust_option_r2_global.rs` |
| R1, Breakage | 5 | M4 + N3 leaves `HandOver` offered rows, `DeclareTable`, `HostLog`, and `FakeReporterRecords` ambiguous | Valid | Split into verified M4a (`Table.scope`) and M4b (`TableDefinition.scope` updating `DeclareTable`, `HandOver` counters + offered rows, `HostLog`, `FakeReporterRecords`) |
| R1, Breakage | 6 | `README.md` mislabels `Q35`/`Q27` (`!Sync` nuance), absent names, unmarked fallible `Confluence::new?` (Q16), omitted divergences | Valid | Applied Conformance F2/F3 fixes plus switched Rust sketches to `Config::new(...)?` + infallible `Confluence::new(config)` with explicit `Q16 [departs]` note |
| R1, Breakage | 7 | §4 overstates OQ 36 scope ("quiet at all times"), proposes incompatible `HostLog`/`TableCounters` path, misattributes invariant 3 | Valid | Relabelled third column "Beyond OQ 36", explained `LogRecord`/`FailureEpisode`/`FailureKind` + OQ 22 constraints for inert handles, fixed invariant 3 wording |
| R1, Breakage | 8 | Unmarked `Inferred` (OTel Rust) and uncited `unsafe` claim (`inventory`/`linkme`) | Valid | Resolved alongside Sources F3 & F10 |
| R1, Breakage | 9 | Asymmetric framing across §1 and `.scratch/prototype-libraries/` favouring R1 (+ N2) | Valid | Added symmetric **What it gives** / **Costs** in §1, added `COST 1..3` comments to R1 sketches, and noted what R2 avoids in R2 sketches |
| R1, Breakage | 10 | Rust R2 `else` branch omits `pool_health` write (mismatch with Python R2 & `Some` branch) | Valid | Added matching `client.write(&tables.health, ...)` in `rust_option_r2_global.rs` |
| R1, Breakage | S1 | `inventory`/`linkme` macro expansion under `#![forbid(unsafe_code)]` (`AGENTS.md` invariant 2) | Valid | Distinguished internal `unsafe` from caller macro expansion and marked `#![forbid(unsafe_code)]` compilation `Unverified` (refined in R2 S3) |
| R2, Sources | S1 | O1 cites closed-unmerged PR `#154` as merged `2024-10-20` instead of merged PR `#205` (`2024-07-07`) and inverts `#204` chronology | Valid | Corrected chronology and PR `#154` (closed unmerged) vs PR `#205` (merged `2024-07-07`) across `research/32` O1, Fit, and ticket 32 N2 |
| R2, Sources | S2 | 11 single blockquotes in `research/32` splice non-contiguous passages (including reversed order in C3, mid-bullet in C3, omitted balancing concession in O1 `#25`) | Valid | Split/restored all 11 passages into separate contiguous, attributed verbatim blockquotes in `research/32` (C1, C2, C3, C5, O1, O2) |
| R2, Sources | S3 | O2 `dtolnay/inventory` `src/lib.rs` misstates `submit` line span and cites macro-expanded `unsafe` at line 523 as internal-only | Valid | Fixed line spans (`ErasedNode::submit` 195/199–204, `Registry::submit` 235–263, `__do_submit` macro 510–525), added `linkme` proc-macro `unsafe` citations (`declaration.rs`, `element.rs`), kept `rustc` `#![forbid(unsafe_code)]` check `Unverified` |
| R2, Sources | S4 | Phantom `opentelemetry.io` in C1 header; `client_python#921` used local `CollectorRegistry()`; `adamchalmers` misattributed on `client_rust#25` | Valid | Removed `opentelemetry.io`, clarified `#921`'s local `CollectorRegistry()` in C2, and attributed `thedodd` vs `adamchalmers` accurately in O1 |
| R2, Conformance | C1 | `README.md` mislabels `Q24` as `[fills]` and `Q20` as `[follows/fills]` under `transectpy_sketch.py`'s five-tag scheme | Valid | Replaced with `Q20 [departs]`, `Q20 [syntax]`, and `Q24 [departs]` in `.scratch/prototype-libraries/README.md` |
| R2, Conformance | C2 | Missing `#4920` comment links (`perracodex`, `jonatan-ivanov` `#2261722398`), missing URLs/read dates (`#2254`, `#4917`), and unused `research/21` in `research/32` | Valid | Added all missing URLs and read dates, removed `research/21`, and noted `research/31` is cited in ticket 32's proposal |
| R2, Conformance | C3 | `python_option_r2_global.py` omits `DeclarationError` in placeholder-errors comment; `rust_option_r1_explicit.rs` numbers `COST 1/3/2` out of order | Valid | Added `DeclarationError` to Python R2 comment and renumbered Rust R1 `COST 1/2/3` in reading order |
| R2, Breakage | B1 | M3b's `RefuseConflictingPendingDeclaration` models quiet partial binding rather than `LoudFailure` / OQ 36 interim | Valid | Replaced M3b with atomic all-or-nothing `BindPendingDeclarations` (two-state `pending \| bound`), updated `surface Establishing` `@guarantee LoudFailure`, updated M3b Costs, and re-verified with `.tools/bin/allium` `3.6.1` |
| R2, Breakage | B2 | M2a and M4a omit `t.declarer = declarer` / `t.scope = scope` from `RedeclareIdenticalTable`, contradicting settled "identical means everything" | Valid | Added `t.declarer = declarer` / `t.scope = scope` to `RedeclareIdenticalTable` in M2a/M4a, updated Costs, and re-verified with `.tools/bin/allium` `3.6.1` |
| R2, Breakage | B3 | M4b widens identity to `(scope, namespace, name)` without updating `DeclareTable` comment / `@guarantee RedeclarationReturnsTheSameTable` or flagging revisit of ticket 26 and OQ 20 `scope` validity | Valid | Added updated `DeclareTable` comment and `@guarantee RedeclarationReturnsTheSameTable` to M4b, flagged ticket 26 revisit + OQ 20 `scope` validity in Costs, and re-verified with `.tools/bin/allium` `3.6.1` |
| R2, Breakage | B4 | §4 quiet sub-options 2 and 3 mix Rust `Result::Err` (loud) with Python `None` (`NeverFailsNeverBlocks` risk) and conflate cross-scope collision avoidance with non-collision refusals | Valid | Replaced sub-option 2 with parity-preserving absent handle (`Option::None` / `None`) + write-guard cost, and scoped sub-option 3 explicitly as partial collision-avoidance mitigation |
| R2, Breakage | B5 | M5 `surface LibraryDeclaring` drops `RedeclarationReturnsTheSameTable` and `NothingAcrossRuns` and leaves `surface Declaring` comment contradicting split | Valid | Added updated `surface Declaring` header comment and all three guarantees to `surface LibraryDeclaring`, and re-verified with `.tools/bin/allium` `3.6.1` |
| R2, Breakage | B6 | M3a Costs misstates post-fork `is_default: false` Q24 mismatch direction and omits `AtMostOneDefaultConfluencePerProcess` guard on `is_default: true` horn | Valid | Corrected `is_default: false` cross-confluence discard direction, documented `requires: not (confluence.is_default and child.confluences.any(c => c.is_default))` guard on `is_default: true` horn, and re-verified both horns with `.tools/bin/allium` `3.6.1` |
| R2, Conformance | S1, S2 | Out-of-lens notes: external URLs belong to Sources; interactive maintainer transcript/baseline untracked | Not actionable | External URLs verified under Sources; maintainer answers checked against verbatim record per `REVIEW.md` §1 |

### Open points

- **Round 2 fixes were not reviewed in a third round.** `REVIEW.md` §4 caps adversarial review at two rounds per key moment. All 13 Round 2 fixes were applied verbatim from the independent Round 2 triage report and re-verified mechanically: all 8 modified Allium variants (`m2a`, `m3a_false`, `m3a_copy_guarded`, `m3b`, `m4a_no_handover`, `m4a_with_handover`, `m4b`, `m5`) passed `.tools/bin/allium check` and `.tools/bin/allium analyse` (`3.6.1`) with 0 diagnostics and 0 findings; both Python sketch files passed `python3 -B` `ast.parse` with no `__pycache__/`; and `just check` passed.
- **Same-model review tooling.** Because neither `agy` nor `codex` CLI was installed in this VM, independent Antigravity `self` subagents on the same inherited model (`Model: inherit`) ran both reviews and triage, as authorised by the maintainer.
- **Throwaway sketches not compiled or executed.** The files under `.scratch/prototype-libraries/` are illustrative sketches only (`README.md` states their limits); where anything disagrees with `docs/specs/transect-client.allium`, the specification wins.
- **Unverified Rust macro expansion under `#![forbid(unsafe_code)]`.** Both `inventory` (`0.3.25`) and `linkme` (`0.3.38`) are verified from source to use `unsafe` internally and emit `unsafe` tokens in macro expansions, but whether `rustc` rejects those expansions in a caller crate with `#![forbid(unsafe_code)]` was not compiled and remains **Unverified**.
- **Unpinned web pages.** Documentation pages on `prometheus.io`, `docs.micrometer.io`, `docs.python.org`, and `packaging.python.org` have no immutable tag URL and are dated `read 2026-12-06` in `research/32`.

### Gates and files

- **Baseline**, on the untouched worktree at commit `1d11a27` (`git status --short` empty), after installing `pixi` and running `scripts/initialize.sh` (authorised): `just check` ended with:
  > `All checks passed and the worktree is unchanged.`
- **At hand-back**, with this hand-back in place and committed on local branch `ticket/32-propose-how-third-party-libraries-declare-tables`, `just check` ends with `All checks passed and the worktree is unchanged.` and `git status --short` is empty.
- **Files changed on the branch:**
  - `.gitignore` (adds `!.scratch/prototype-libraries/` under the maintainer's 2026-12-06 exception)
  - `.scratch/client-spec/issues/32-propose-how-third-party-libraries-declare-tables.md`
  - `.scratch/client-spec/research/32-how-third-party-libraries-declare-tables.md`
  - `.scratch/prototype-libraries/README.md`
  - `.scratch/prototype-libraries/python_option_r1_explicit.py`
  - `.scratch/prototype-libraries/python_option_r2_global.py`
  - `.scratch/prototype-libraries/rust_option_r1_explicit.rs`
  - `.scratch/prototype-libraries/rust_option_r2_global.rs`
- **No other tracked file was modified.** `docs/specs/transect-client.allium`, `CONTEXT.md`, `REVIEW.md`, `AGENTS.md`, `docs/`, `crates/`, and `fuzz/` are untouched.
- **Scratch, not committed (gitignored under `ai_tmp/`):** `ai_tmp/32-sources/`, `ai_tmp/32-draft-research.md`, `ai_tmp/32-allium-check/`, `ai_tmp/32-allium-check-r2/`, and `ai_tmp/client-spec-review/32/`.
- **Not pushed:** changes are committed only on the local branch; nothing was pushed and no pull request was opened.
