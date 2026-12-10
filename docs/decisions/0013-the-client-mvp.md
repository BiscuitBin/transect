---
title: "Decision 0013: The client MVP"
kind: "decision"
audience: ["contributor", "maintainer", "agent"]
canonical_for: ["decision_client_mvp"]
requires: []
---

# Decision 0013: The client MVP

## Status and authority

This record adopts the MVP's part of the client specification and authorises the code
that builds it, on the branch `mvp/build-the-client`. Its authority is the maintainer's
instruction of 2026-12-09, verbatim:

> I want you to go ahead and just implement the MVP. Don't ask me any questions. Just do
> it. Do your best with the open questions from the remaining tickets. Just use your best
> judgment. You can ask Neon (`agy`) for advice and review.

Ticket 42 says a record like this adopts nothing until the maintainer approves its text in
a recorded answer and it is merged to main. For this branch the instruction above replaces
that approval: the maintainer asked for the MVP to be built without questions. Merging the
branch to main still needs the maintainer's reading of this record. Until then main is
unchanged.

What tickets 41, 42 and 45 would have put to the maintainer was chosen by an agent instead.
Every such choice below is marked **Agent-chosen**: it is Derived, and the maintainer has
not reviewed it. Ticket 41's full review of the specification was not done. Tickets 41, 42
and 45 stay open, as written, for the maintainer.

## Context

Tickets 34 to 40, 43 and 44 measured the storage candidates and put every question that
blocked the MVP to the maintainer, except the layout's types and constraints (ticket 45)
and the specification review (ticket 41). Their hand-backs, under
`.scratch/client-spec/issues/`, hold each answer verbatim. This record names what those
answers settle, and adds the few choices the build needs and no answer covers.

## Decision

### What the MVP is

The first application is a Python background-task project. A parent process runs up to
eight tasks, each in a separate process through subprocess calls, with no forked workers.
The parent and every task write rows through Transect (maintainer, 2026-12-07).

The MVP is done when rows are stored locally, pushed to a minimal test receiver and
confirmed by it. The check that shows it is ticket 40's five cases: no loss, burst, killed
task, receiver faults and disk limits. They pass in CI with 8 tasks of 5,000 rows and
smaller limits, and once at sign-off with 8 tasks of 100,000 rows and the default limits.
Ticket 43 adds its producer and component checks to cases 1 and 3.

### What is adopted from the specification

`docs/specs/transect-client.allium` is adopted as the behaviour of the Python client for the
MVP: every rule, invariant, configuration default and surface in it (`Declaring`,
`Establishing`, `Writing`, `Storing`, `FileMaintenance`, `HandOver`, `Diagnostics`,
`RunDiagnostics`, `HostLog` and `FakeReporterRecords`), with these exceptions:

- **Snapshot state tables** are not built: declaring one is refused loudly, as open
  questions 4 and 5 say until they are decided.
- **Rust hosts** are not supported. The `transect` crate is the Rust client API the binding
  builds on, under decision 0003, and promises no Rust host anything yet. Open questions
  37, 38 and 39 wait until a Rust host is supported.
- **Forked workers** are not supported. Only the specification's refusal is built: a
  confluence inherited by a forked child refuses every establish loudly
  (`NoProductionRunInAForkedChild`, `InheritedConfluencesStayInert`, and open question 23
  until it is decided).
- **No signal handler** is installed. The documentation shows how a host turns `SIGTERM`
  into a normal exit.
- **An unreadable file is narrowed.** Ticket 39's answer was that a file that cannot be
  opened is logged, counted as unreadable and deleted. This record narrows that answer: a
  file is unreadable only when it is damaged, or when an unrecognised error persists past
  a bound ("Found during the build"). A transient error is retried instead. This changes
  an answered point, so it is the maintainer's to confirm (**Agent-chosen**).

A statement the specification marks "Derived" is built as written. The full review ticket
41 owns was not done (above), so a Derived statement may still be wrong. The build did not
edit the specification. Where it found the specification silent or wrong, the choice it
made is listed under "Found during the build", for ticket 41 to carry into the
specification.

### Open questions

- **"Until decided" behaviour kept for the MVP**, accepted by the maintainer (ticket 38): 9,
  22, 23, 27, 28, 29, 33, 34 and 36.
- **Deferred until after the MVP** (ticket 38): 4, 5, 13 and 31.
- **Until a Rust host is supported**: 37 (its Rust half), 38 and 39.

### The two register entries this record closes, for the MVP

- **How the client reports its own failures.** Through the diagnostics snapshot and through
  log records, as `Diagnostics`, `RunDiagnostics` and `HostLog` say. The core hands each
  log record to the binding, which emits it through Python's `logging` (ticket 38). The
  logger is named `transectpy` (**Agent-chosen**) and has no handler attached, not even a
  `NullHandler`. Each record carries an event name, such as `transect.loss.onset` and
  `transect.loss.total`, and the fields `namespace`, `table_name`, `kind`, `phase`, `count`,
  `source_run_id`, `file_number`, `tables`, `reason` and `rows_lost` where they apply, as
  `extra` attributes (**Agent-chosen**). The core's threads never call into Python: they
  queue each record, and a Python thread of the binding emits it. Records still queued
  once the interpreter has begun to finalise are dropped (**Agent-chosen**).
- **How the client behaves when the host forks.** Forking is unsupported. A forked child's
  establish is refused loudly. The binding detects the fork with `os.register_at_fork`,
  and the core compares the process id recorded when the confluence was created
  (**Agent-chosen**).

### The process model and the engine (ticket 39)

- Each process has its own run, queue, data writer, database files and pusher. A host names
  a root folder, and each production run has its own location in it, made from its run id.
  A sweeping run, such as the parent's, also pushes what finished and killed runs left.
- The local store is DuckDB, bundled: compiled from source into the extension module, so the
  host's own DuckDB is untouched. Ticket 34 measured two DuckDBs in one process. The
  comparison had recommended SQLite. The maintainer chose DuckDB for disk space, batched
  writes, pushing whole database files, and Arrow.
- DuckDB runs with `threads = 1`, `async_threads = 0` and a memory cap of 128 MiB.
  Extension autoloading and autoinstalling are off, external access is off, and no
  persistent secret is read (**Agent-chosen**, from ticket 39's Derived "few threads and a
  memory cap"). The build measured that `threads = 1` alone leaves 74 threads with one
  file open, and that `async_threads = 0` brings it to two. With external access off and
  the cap in force, DuckDB still checkpointed a 30 MiB file and spilled to disk.
- A file uses the default storage format of the bundled DuckDB. Ticket 44 found that the
  first application's own `duckdb 1.2.2` cannot open such a file. The client never asks it
  to: only the receiver opens pushed files, and the receiver's DuckDB is upgraded first
  (ticket 40).

### Python rows and values (ticket 38)

Rows, keys and tenant paths are Python dicts, declared from `TypedDict` classes. Every value
rule is ticket 38's table, unchanged: nothing is converted, and a value that does not fit
makes the whole write `rejected_invalid`. Only a write through a closed handle raises,
`ClientClosedError`, a subclass of `RuntimeError`.

The Python names follow the placeholders of tickets 38 and 43 (**Agent-chosen** where they
were placeholders): `Config`, `Confluence`, `Production(root, endpoint, producer, sweep,
final_push)`, `Producer`, `Fake`, `establish()` yielding a `Run` with `.id`,
`get_client(tenant=...)`, `time_series`, `keyed_state`, `ClientClosedError` and
`DeclarationError`.

### The pushed file: layout version 1

This is tickets 40 and 43's layout. The types and constraints that ticket 45 owns are
**Agent-chosen**: they keep tickets 40 and 43's Derived types unchanged.

| Table | Columns, in DuckDB types |
| --- | --- |
| `transect.file` | `layout_version` INTEGER (1), `run_id` VARCHAR, `file_number` BIGINT; one row |
| `transect.tables` | `namespace` VARCHAR, `name` VARCHAR, `definition` VARCHAR holding JSON text with every key present: `kind`, `component`, `tenant_scope`, `tenant_levels`, `columns`, `key` |
| `transect.producers` | `run_id` VARCHAR, `service` VARCHAR, `host` VARCHAR, `process` VARCHAR, `pid` BIGINT, `parent_run_id` VARCHAR |
| `<namespace>.<name>` | `_transect_run_id` VARCHAR, `_transect_position` BIGINT, `_transect_observed_time` TIMESTAMP (UTC, microseconds), `_transect_attribution` VARCHAR, `_transect_tenant` STRUCT of one VARCHAR per level (tenant-scoped tables only), then the declared columns |

Declared columns map as: boolean BOOLEAN, integer BIGINT, float DOUBLE, text VARCHAR, bytes
BLOB, timestamp TIMESTAMP (UTC, microseconds) and json VARCHAR holding compact JSON text.

- **TIMESTAMP, not TIMESTAMPTZ.** TIMESTAMPTZ fits Iceberg better (ticket 44), but its
  behaviour without the `icu` extension was not verified. It is the first change to weigh
  after the MVP.
- **No constraints** (**Agent-chosen**, following the maintainer's leaning: "should we or
  should we not have foreign keys, indexes, primary keys, or any other such constraints? I
  would lean towards no."). The file has no primary key, `UNIQUE`, foreign key, `CHECK`,
  index or `NOT NULL`, so no constraint can fail a stored batch. The layout's never-NULL
  rules stay contract rules, which the receiver checks: a file that breaks one has broken
  producer data, and gets 500.
- **One row for each keyed slot, without a key.** The data writer keeps, for the open file,
  each slot's stored position. Within a batch, the highest position wins each slot. A row
  that loses to a higher stored position is not stored (`StoreSupersededKeyedRow`).
  Otherwise, in the batch's own transaction, the rows the winners replace are deleted by
  `_transect_position`, and then the winners are inserted (**Agent-chosen**).
- **Producer row first.** `transect.file` and `transect.producers` are written and
  committed when a file is opened, before any data row, so no data row is committed before
  its producer row (ticket 43). A file that holds only those is never pushed, only deleted
  (ticket 40). A data table, and its row in `transect.tables`, are created in the
  transaction of the first batch that stores a row of it (**Agent-chosen**).
- **Closing and recovering.** A file is closed with an explicit `CHECKPOINT`, whose result
  is checked, and is closed only when no `.wal` is left beside it. A file with a `.wal` is
  recovered the same way under the claim. A file without one is opened read-only, so its
  bytes never change after it is closed. Deleting a file also deletes DuckDB's companion
  files beside it (**Agent-chosen**).

### The push (tickets 40 and 43)

`POST <endpoint>/v1/runs/<run id>/files/<file number>`, with
`Content-Type: application/vnd.transect.duckdb; version=1`, the file as the body and its
`Content-Length`.

- **200**, with `{"confirmed": true, "run_id": ..., "file": ...}`, confirms, both for a first
  store and for a repeat.
- **422**, with `{"refused": true, "run_id": ..., "file": ..., "reason": ...}`, refuses.
- Everything else is an ordinary failure, retried with exponential backoff and jitter.

The receiver does not compare a repeat's bytes; that is the contract. The test receiver
records each push's SHA-256 and fails a test if a repeat's digest or rows differ. That
exercises the claim, never verified, that a read-only open does not change a file
(**Agent-chosen**).

The client sends the request itself, as HTTP/1.1 over `std::net::TcpStream`:

- one deadline for the whole attempt;
- no `Expect` header and no redirects;
- at most 64 KiB of the answer's body read;
- the answer read even when sending the body fails early.

So it needs no HTTP crate, and no TLS stack under decision 0005's ban on `openssl-sys`
(**Agent-chosen**, answering ticket 40's "a small blocking HTTP/1.1 client with no TLS").

### Choices no answer covers (**Agent-chosen**)

- **Claims.** Each run location `root/<run id>/` holds a file named `claim`. A run holds an
  exclusive `std::fs::File::try_lock` on it while it holds the claim. The lock ends with its
  process, so a killed run holds nothing. Two opens conflict even within one process, so a
  claim belongs to a run.
  - Establish makes the location under a hidden staging name, `root/.<run id>.new/`, then
    creates and locks its `claim`, and renames the folder to `root/<run id>/`. So no other
    run ever sees the location unclaimed. A lock only counts once the locked file is still
    the one at the claim's path, compared by device and inode.
  - Removing a location means renaming it to `root/.<run id>.gone/` under the claim, and
    then deleting it. A sweeping run may finish removing a hidden folder whose claim it can
    lock.
  - Neon's review before the build found the race this avoids: a lock on a claim file that
    another run had unlinked.
- **Files** are named by their number, as `00000001.duckdb`, with DuckDB's `.wal` beside
  them.
- **A panic** while a batch is stored is caught, and the data writer counts as having died
  (`DataWriterDiesUnexpectedly`). The crates keep `panic = "unwind"`, the default.

### Crates and dependencies

All behaviour is in `libtransect`. `transect` re-exports and translates the core for Rust
callers. `transectpy` binds `transect` to Python, under decision 0003. Each dependency below
carries its reason beside its range in the manifest, under decision 0005. Each lands with
the code that first uses it, so `just deps-unused` passes throughout.

| Crate | Where | Why |
| --- | --- | --- |
| `duckdb` `1.20001.0` (DuckDB v2.0.1), `default-features = false`, `bundled` | `libtransect` | The local store, compiled from source: no `download-lib`, no extension, no Arrow appender. Its caret range can move DuckDB, so `Cargo.lock` is the pin. |
| `uuid`, feature `v7` | `libtransect` | Run ids. |
| `serde_json` | `libtransect` | Definition JSON, json values in compact text, and the receiver's answer. |
| `gethostname` | `libtransect` | The host name: `std::net::hostname` is nightly-only on the pinned toolchain, and unsafe code is forbidden (decision 0004). |
| `fastrand` | `libtransect` | Jitter for the push wait. |
| `python-duckdb` `==2.0.1`, conda-forge | pixi, tests only | The test receiver opens pushed files with it. Never a dependency of the wheel. |

The process id needs no dependency: `std::process::id`. No Rust logging crate is added
(ticket 38).

### Platforms

The MVP narrows decision 0007's intended targets to arm64 macOS and glibc Linux on x86_64
and aarch64, and the wheel must import and store a row on plain `wolfi-base` with Python
added (ticket 39). x86_64 macOS is not needed for the MVP, and both musl targets wait until
after it. Decision 0007 is not changed: its gated platforms stand, and the release workflow
is not edited here.

## Consequences

- DuckDB is compiled from C++ source in every Rust gate that builds the core: about a
  minute each on an 18-CPU Mac, and much longer on a CI runner (ticket 34 measured 6.6
  minutes with 4 jobs on Linux). `just check` builds it several times. The 30-minute CI
  jobs are at risk. Nothing here changes them.
- The wheel grows by about 19 MiB, and resolving DuckDB adds about 90 crates to the lock.
- aarch64 Linux needs a C++17 cross-compiler or an ARM builder in the release workflow.
  Neither aarch64 Linux nor `wolfi-base` is checked locally.
- Two DuckDBs load in a host that imports its own (ticket 34 measured this, and found them
  isolated).
- Every Agent-chosen point above is the maintainer's to confirm or change.

## Found during the build

This section lists each point the build found that the specification or this record did
not foresee, and what was done about it.

Neon (`agy`, `gemini-4-neon-xhigh`) advised on this record before any code was written.
Its points on claims, closing and recovering, the producer row, logging from the core's
threads and the log fields changed the text above. Its other points went into the build's
own briefs: the cost of writing a `STRUCT` without the Arrow appender, HTTP framing and
deadlines, the slot map staged until a commit succeeds, and concurrency traps in the
specification.

Slice 1 ran the bundled-DuckDB checks that tickets 40 and 44 asked for, in
`crates/libtransect/src/checks.rs`:

- A TIMESTAMP of `i64::MIN + 1` or `i64::MAX` microseconds reads back as an infinity,
  so the client refuses both as `rejected_invalid`. Every other value round-trips.
- `-0.0`, and text holding U+0000, in a column and in a tenant field, came back as
  stored. Quoted SQL keywords worked as every kind of name, so no name needs reserving
  beyond ticket 40's.
- A read-only open to count rows left the file's SHA-256 unchanged and no `.wal`. An
  unattributed row's tenant STRUCT read back as NULL.
- `UNION ALL BY NAME` over two files filled an added or omitted column with NULL, and
  merged two different sets of tenant levels into one STRUCT.
- Replacing a keyed row by delete and insert in one transaction left one row per slot,
  and a failure rolled both back.
- After a process was aborted following a commit, the file and its `.wal` were recovered
  with every committed row.
- The row appender wrote STRUCT values inside the batch's transaction at about 260,000
  rows a second in batches of 1,000, so the Arrow appender is not needed.

Slice 3 left two timing limits, both accepted for the MVP:

- **DNS.** Resolving the receiver's name has no timeout in the standard library. Its
  time counts against the push attempt, but a resolver that hangs can carry one attempt
  past `push_timeout`.
- **A stalled delete.** The end of establish waits for a delete already in progress, as
  the specification says. On a stalled disk that wait can carry the end past its limit.
  Nothing else does.

Slice 4 found that Python's `logging` reserves a record's `name` for the logger, so the
table's name is the field `table_name`. Strict mypy checks a row against its table's
`TypedDict` when the row is built as `Row(...)` or annotated. A bare dict literal works
at run time but may not be inferred.

Slice 5 built the test receiver and ticket 40's five cases. They pass at CI scale in
`just py-test`, and at sign-off scale in `just py-test --sign-off`, which takes about two
minutes on this Mac.

- The first sign-off run found that the slow-receiver case's own rows, of random and so
  incompressible data, took a run past the default 100 MiB limit while a push was held
  open. The client deleted the oldest file and counted all 270 of its rows as lost, as
  the specification says. Case 4 expects no loss below the limits, so the fixture's data
  was cut to about 51 MiB, which keeps the case below them.
- Python's `duckdb` returns a TIMESTAMP outside the years `datetime` can hold as a
  string. The receiver reads such values as epoch microseconds.

The reviews of the finished build led to these choices (**Agent-chosen**):

- **Ending a run never raises for a timeout or a dead writer.** At the shutdown limit,
  rows not yet stored are counted as `lost_shutdown`, logged and shown in the snapshot,
  as `ShutdownLimitExpires` says, and the `with` block returns normally. A writer that
  died is reported the same way. An exception already leaving the block is never
  replaced. The Rust `end()` still says whether the limit passed.
- **Only damage makes a file unreadable, with a bound.** A file counts as unreadable, and
  is deleted, in two cases:
  - **Damage.** It is missing or truncated, DuckDB reports it with one of the damage
    messages observed on the bundled v2.0.1, or its read-only open fails that way.
  - **A persistent unrecognised error.** An open, recovery or inspection that fails with
    an error not known to be damage is an ordinary failure and is retried. Once it has
    failed at least five times, over at least ten minutes since the first failure, the
    file counts as unreadable.

  Known resource shortages, such as EMFILE or ENOMEM, and transfer failures are always
  retried. So a host briefly short of file descriptors never loses a good file, and a
  damaged file cannot hold its run's later files back for ever.

  The cost: an unrecognised error that persists past both bounds can lose a readable
  file. Counting a file's rows does not check every data block, so a damaged block can
  go unnoticed until the receiver reads it.
- **A log DuckDB keeps without replaying it.** DuckDB leaves in place a `.wal` whose first
  entry it cannot read, and replays none of it. How the client settles it depends on
  whose file it is:
  - **A swept file:** the log is removed, and the rows are counted from the file as it
    is.
  - **One of the run's own files:** the run cannot know that every row it stored
    survived, so it counts the file as unreadable, with all its stored rows lost.
- **The log drain at the end** waits only until the run's shutdown limit, so a stuck log
  handler cannot hold the block open.

Neon's review of slice 1 found nine defects, among them deletes after the run had ended,
the HTTP deadline and framing, claim cleanup, and the JSON value rules. Slices 2 and 3
fixed them. Neon's review and a Claude code review of the finished build, and Neon's
review of the fixes that followed, were triaged by separate Claude subagents. Two fix
passes made the choices above and fixed the rest.

## What would reopen this

- The maintainer's reading of any Agent-chosen point, above all the layout's types (ticket
  45), the logger and event names, and the claim lock.
- A bundled-DuckDB behaviour that tickets 40 and 44 asked the build to check, failing in a
  way the answers did not foresee.
- Ticket 41's review, once done, finding a rule the MVP relies on wrong.
- After the MVP: one database, one writer and one pusher for every process, encryption and
  sign-in, OpenTelemetry trace and span ids, Rust hosts, and snapshot state.

## Related pages

- [Decision 0003: Crate layering](0003-crate-layering.md)
- [Decision 0005: Dependency policy](0005-dependency-policy.md)
- [Decision 0007: Supported platforms](0007-supported-platforms.md)
- [Work with the specifications](../how-to/work-with-the-specs.md)
- [Open decisions](../project/open-decisions.md)
