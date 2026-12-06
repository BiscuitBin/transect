# Prototype: third-party libraries declaring tables

A throwaway Python and Rust sketch of how a third-party library and its host
application would declare tables, write rows, and test with the fake reporter.
Kept for the record alongside ticket 32
(`.scratch/client-spec/issues/32-propose-how-third-party-libraries-declare-tables.md`).
Nothing builds, imports, compiles, tests, or maintains it.

## What it claims

These parts are what the sketch illustrates, side by side across two contrasting
reaching options from ticket 32 without recommending either:

- **Option R1 — Explicit hand-off (`python_option_r1_explicit.py`,
  `rust_option_r1_explicit.rs`).** The library declares no global state. It
  exposes a registration entry point (`register_tables(confluence, ...)` /
  `register_tables(&confluence, ...)`) that declares its tables against a
  host-supplied `Confluence` (with an optional host namespace override, option
  N2), and writes through a host-supplied `ClientHandle`. Library unit tests
  and host tests each construct an isolated `Confluence` and establish a `Fake`
  reporter. The sketches annotate R1's costs (explicit host wiring, signature
  plumbing, and non-atomic multi-table registration).
- **Option R2 — Process-global default confluence with optional explicit
  override (`python_option_r2_global.py`, `rust_option_r2_global.rs`).** The
  library declares against `default_confluence()` when the host passes no
  confluence, and accepts an optional explicit `Confluence` for isolated tests.
  The sketches illustrate both what R2 avoids (host registration wiring and
  `Confluence` plumbing) and the tensions ticket 32's proposal analyses:
  import-time / lazy declaration before the host configures `Config` (open
  question 16), parallel test races on `default_confluence().establish(Fake())`
  (`OneRunInForcePerConfluence`), and cross-confluence writes (open question 24).

For the other two reaching options in ticket 32: **Option R3** (detached
`TableDef` values bound later explicitly or via a pending proxy) shares the
library-side declaration value of R1 (R3a) or the replay-at-setup surface of R2
(R3b); **Option R4** (link-time `inventory`/`linkme` in Rust and
`importlib.metadata` entry points in Python) has no single cross-language
declaration call to sketch and is analysed in ticket 32's proposal and research
file instead.

## What it does not claim

Everything outside the library-to-confluence wiring and test shape is
background, present only so the files read naturally:

- Row representation and column type annotations/macros (still open under open
  question 20 and D7 of `.scratch/prototype-confluence/`).
- `Config` defaults, environment variables, or per-table overrides (open
  question 16).
- Which validation rules beyond omitted tenant scope and conflicting
  redeclaration are modelled (open question 20).
- Whether a declaration refused while a run is in force fails loudly or quietly
  (open question 36; the sketches follow today's interim loud failure and note
  where a late refusal lands).
- How the Rust client enforces `OneThreadOrTaskPerHandle` (open question 27)
  and how the Python client raises on a closed handle (open question 37).
- Logging (`HostLog`, open questions 31–33), diagnostics fields, local storage,
  and the hand-over wire form (open question 15).

Where anything here disagrees with `docs/specs/transect-client.allium`, the
specification wins.

## Strawman index

Concrete guesses made so the sketches read cleanly, labelled as in
`.scratch/prototype-confluence/transectpy_sketch.py`:

- `Q9  [follows]` Namespaces are plain strings (`str` / `&str`) with no promise
  beyond a name; every table states its namespace with no default.
- `Q16 [departs]` `Config(queue_capacity=10_000, max_row_size=65_536)` /
  `Config::new(10_000, 65_536)?` validates configuration values up front so
  `Confluence(config)` / `Confluence::new(config)` stays infallible (matching
  `CreateConfluence`); Q16 leaves what refuses invalid values open. R2 assumes
  `default_confluence()` either reads defaults/config lazily or resolves
  configuration before `establish` (highlighting the ordering tension with
  `DeclareTable` reading `config` at declaration time).
- `Q20 [departs]` Table, namespace, and column names use ASCII letters,
  digits, and underscores only (`acme_http_pool`, `pool_acquire`, `pool_health`;
  lowercase here by convention, while case folding remains open in Q20), and
  the R1 docstrings adopt Q20's settled refusal of invalid names/declarations
  rather than Q20's "until decided" wording (where only omitted tenant scope
  and conflicting redeclaration are refused); length limit, reserved words,
  case folding, and further grammar remain open.
- `Q20 [syntax]` Typed Python dataclasses and Rust row structs are used as a
  surface stand-in for column definitions and row values.
- `Q24 [departs]` Writing a table declared on confluence A through a handle
  from confluence B is discarded and counted on confluence B — adopting Q24's
  settled discard rather than Q24's "until decided, this module gives it no
  outcome" wording, without filling the open counter name.
- `Q27 [follows]` A `ClientHandle` is used only on the thread or task that
  opened it; both clients state this in documentation (following Q27's "until
  decided" wording). Rust sketches use a closure scope (`with_client`) to bound
  handle lifetime (`surface Writing` guidance), and note that how Rust enforces
  thread/task affinity (e.g. `!Send`/`!Sync` or runtime checks) remains open in
  Q27.
- `Q35 [departs]` `Production(location)` takes a required location and `Fake()`
  takes none, following the maintainer's leaning in Q35 rather than Q35's
  "until decided" wording (where a missing production location fails loudly at
  runtime and a location given to a fake reporter is ignored).
- `Q36 [follows]` Every refused declaration fails loudly (Python exception, Rust
  `Result::Err`, never a panic), whether before or during a run, matching today's
  interim wording.
- `Q37 [follows]` Writes through an open handle never fail, never block, and
  return nothing; closed-handle behaviour in Python is noted as settled in Q37.

## Divergences from `transect-client.allium`

- **`Fake.writes` / `fake.writes()` on the reporter.** Recorded writes live on
  the `Fake` object rather than on `Run.recorded_writes` (the same
  binding-level departure recorded as D4 in `.scratch/prototype-confluence/`).
- **Illustrative error names.** Concrete refusal error names
  (`DeclarationError`, `AlreadyEstablished`, `EstablishError::AlreadyEstablished`)
  are placeholders; `docs/specs/transect-client.allium` (`EstablishProductionReporter`
  comment) names no refusal reasons or precedence order.

## Where its claims end

- **Kept by explicit exception.** `AGENTS.md` permits proposing a design only
  in `docs/specs/`. This folder is kept by the maintainer's explicit exception
  to that rule, confirmed on 2026-12-06 and recorded verbatim in ticket 32's
  hand-back (and noted in `.gitignore`).
- **Not adopted and recommends nothing.** Nothing here adopts a design, closes
  an open question, changes `docs/specs/transect-client.allium`, updates
  `docs/project/glossary.md` or `docs/project/open-decisions.md`, or authorises
  any code in `crates/`.
- **Not runnable or compiled.** The `.py` files reference a hypothetical
  `transectpy` API and were checked only for Python syntax (`ast.parse` with
  `python3 -B`); the `.rs` files reference a hypothetical `transect` API and
  are not part of the Cargo workspace or compiled by `rustc`.
