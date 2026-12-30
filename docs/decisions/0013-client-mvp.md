---
title: "Decision 0013: The client's MVP"
kind: "decision"
audience: ["contributor", "maintainer", "agent"]
canonical_for: ["decision_client_mvp"]
requires: []
---

# Decision 0013: The client's MVP

This record adopts the part of the
[client specification](../specs/transect-client.allium) that the MVP needs, and
authorises code for it. The maintainer gave every answer behind it between 2026-11-14 and
2026-12-16. The answers are recorded word for word in the hand-backs of the tickets under
`.scratch/client-spec/issues/`, and this record names the ticket each part rests on.

## Context

The first application is a Python background-task project. A parent process starts up to
eight tasks at once as subprocesses, and the parent and its tasks all write rows. They
share one container and its local disk, which goes when the parent does. A task may run
for less than a second or for minutes, and may write 100,000 rows or more. The
application also uses DuckDB itself, at version 1.2.2 (tickets 38 and 39).

Until now the specification was a proposal, and no code could be written for it. Tickets
34 to 41, 43 and 45 measured the storage candidates, settled what blocked the MVP and
checked the result.

"Derived" below has the meaning it has in the specification: the statement follows from
the maintainer's answers but was not put to them by itself.

## Decision

### What the MVP is, and when it is done

In the maintainer's words: "The MVP is done when rows are stored locally, pushed to a
minimal test receiver and confirmed by it. A real collector and object storage come
later."

Five cases show it. All five pass in CI with 8 tasks of 5,000 rows and smaller limits,
and then once at sign-off with 8 tasks of 100,000 rows and the default limits
(ticket 40, "Done check").

1. **No loss.** A parent and 8 tasks write at a pace the queue can hold. Every row
   arrives.
2. **Burst.** A task writes 100,000 rows at full speed. The rows written equal the rows
   received plus the rows counted as lost.
3. **Killed task.** Every row the task had stored arrives.
4. **Receiver faults.** The receiver is down and comes back, is slow, refuses a file, and
   loses a confirmation.
5. **Disk limits.** Both limits are reached. Every missing row is counted.

The check compares totals for each table of each run and names no lost row. A test that
needs every submitted row uses the fake reporter. How each case is run and compared is
Derived. It is in ticket 40's hand-back under "The check that shows the MVP is done", with
the additions in ticket 43's under "The test receiver and the done check" and ticket 45's
changes to both. The build may add to it. It drops or loosens nothing in it without the
maintainer (ticket 42, "Done check").

### What is adopted

The behaviour the specification gives for a Python host is adopted: its value types,
entities, configuration defaults, and everything in this table.

| Part | Adopted |
| --- | --- |
| Rules: declaring | `CreateConfluence`, `DeclareTable`, `RedeclareIdenticalTable`, `OpenCountersForLateTable` |
| Rules: establishing | `EstablishProductionReporter`, `CreateRunLocation`, `ClaimOwnLocation`, `EstablishFakeReporter`, `AttachRun`, `StartDataWriter`, `ForkCopiesConfluence`, `InheritedConfluenceCarriesState` |
| Rules: client handles | `OpenClientHandle`, `CloseClientHandle` |
| Rules: writing | `DiscardWriteThroughClosedHandleInPython`, `DiscardWriteWithoutRun`, `DiscardWriteWhileClosing`, `DiscardWriteToForeignTable`, `RefuseInvalidRow`, `RefuseOversizeRow`, `DiscardWriteAfterWriterDied`, `RefuseRowWhenQueueFull`, `AcceptRowByEvicting`, `EvictQueuedRow`, `AcceptRow`, `AcceptRowOnFakeReporter`, `FakeReporterRecordsWrite` |
| Rules: storing | `OpenDatabaseFile`, `AttachOpenFile`, `TakeBatch`, `DropBatchWithoutFile`, `TakeRow`, `StoreBatch`, `StoreBatchAndRecover`, `StoreRow`, `StoreSupersededKeyedRow`, `ReplaceKeyedValue`, `FailBatch`, `FailAnotherBatch`, `LoseRowToStoreFailure`, `KeepWorkingFile`, `CloseUnusableFile`, `StuckBatchLandsLate`, `LandStuckRow`, `LandSupersededStuckRow`, `StuckBatchFailsLate`, `FailStuckRow`, `CloseOpenFile`, `FailCloseOpenFile`, `DataWriterDiesUnexpectedly`, `SealFileOnWriterDeath` |
| Rules: pushing, deleting, disk limits and sweeping | `BeginPushFile`, `ConfirmFile`, `IgnoreLateConfirmation`, `RefuseFile`, `IgnoreLateRefusal`, `FailPush`, `IgnoreLatePushFailure`, `ReportFailedPushesAtEnd`, `EndPushWait`, `BeginOpenFile`, `SweeperRecoversOpenFile`, `LandUnfinishedRow`, `FinishOpeningSealedFile`, `IgnoreLateOpenSuccess`, `MarkUnclosedSweptFileUnreadable`, `MarkFileUnreadable`, `MarkClosedFileUnreadable`, `IgnoreLateUnreadable`, `BeginDeletingFile`, `DeleteFinishedFile`, `DeleteOwnFileAtLimit`, `DeleteSweptFileAtLimit`, `CountSweptRowsLost`, `CountStuckDelete`, `IgnoreLateDelete`, `FailDeleteFile`, `IgnoreLateDeleteFailure`, `ReportFailedDeletesAtEnd`, `PurgeFileRow`, `LoseStoredRow`, `SweeperClaimsLocation`, `FinishFinalSweep`, `RemoveEmptyLocation`, `ReleaseClaim` |
| Rules: the end of establish | `BeginClosing`, `EndPushWaitForFinalPush`, `ShutdownLimitExpires`, `DiscardQueuedRow`, `TimeOutInHandRow`, `DataWriterStopsAtTheEnd`, `FinishClosing` |
| Rules: host log records | `OpenFailureEpisode`, `LogOnset`, `CountIntoEpisode`, `ReportEpisodesAtEnd`, `LogTotal` |
| Surfaces, with every guarantee on them | `Declaring`, `Establishing`, `Writing`, `Storing`, `FileMaintenance`, `HandOver`, `Diagnostics`, `RunDiagnostics`, `HostLog`, `FakeReporterRecords` |
| Invariants | Every one in the module. |

Not adopted:

- `DiscardWriteThroughClosedHandleInRust`, and every sentence that says what a Rust host
  sees. The MVP supports Python hosts only (ticket 38, "Hosts").
- Snapshot state tables. `snapshot_state` is adopted only as a kind whose declaration is
  refused (ticket 38, "Snapshots").
- Whatever the specification says comes after the MVP.

This record also points to the tickets' hand-backs. Where one of them differs from the
specification, the specification wins. Where two differ on something the specification
leaves out, the later one wins. They were answered in this order: 38, 39, 40, 43, 45, 41,
42.

The open questions stay open in the specification. For the MVP:

| Open questions | For the MVP |
| --- | --- |
| 9, 22, 23, 27, 28, 29, 33, 34, 36 | The "Until decided" behaviour is adopted (ticket 38, "Accept nine"). Building it does not answer the question. For 27 that sentence is about a Rust host, so the MVP has only the settled Python half: one thread or task for each handle, documented and not checked. |
| 4, 5, 13, 31 | Wait until after the MVP. Nothing is built for them beyond refusing a snapshot state table (ticket 38, "Snapshots" and "13 and 31"). |
| 37 | The Python half is settled and adopted. The Rust half waits (tickets 38 and 41). |
| 38 | Cannot arise in Python. It waits for a host language that gives a tenant path as pairs (ticket 38). |

### Derived statements

A "Derived" statement in what this record adopts, in the specification or in a hand-back,
is a working default. The build follows it without asking, and it keeps its marker.

The build may change one, together with the specification and a test, only if the change
leaves these as they are:

- any answer the maintainer gave;
- which rows are accepted, refused, delivered, lost or counted;
- the file, the request and its answers;
- the Python API;
- how the MVP's done check is run and compared, except to add to it.

Anything else goes to the maintainer first. The maintainer also confirmed the seven
statements ticket 41 had set apart because each affects which row or file goes, or how a
loss is counted. They are no longer Derived (ticket 42, "Derived" and "Seven rules"), except
the second half of the seventh: that the size on disk is checked after a failed batch too
was not put, and stays Derived.

### How processes share the work

> Replaced on 2026-12-26, except the end of establish, durability, `SIGTERM` and the default
> limits, by [decision 0014](0014-one-writer-for-every-process.md): one run on a root stores
> and pushes for every process.

- Each process has its own run, queue, data writer and database files, and pushes its own
  files while it runs. A run established to sweep, such as the parent's, also pushes what
  finished and killed tasks left (ticket 39, "Layout").
- Every process names the same root folder, and each run gets its own folder inside it.
  Only the holder of a folder's claim opens, pushes or deletes what is in it (ticket 39,
  "Task folder" and "Layout"). Derived: the holder is a run, not its process.
- The end of establish stores what is queued and takes at most 2 seconds by default. Rows
  still waiting then are counted as lost (ticket 39, "Exit wait"). A sweeping run also
  makes a final push by default, and any other run makes one only if asked (ticket 40,
  "Final push"). Derived: a sweeping run's can be turned off.
- A stored row survives a killed process. It is not promised to survive power loss
  (ticket 39, "Durability").
- Transect installs no signal handler. Its documentation shows how a host turns SIGTERM
  into a normal exit (ticket 39, "SIGTERM").
- Each process makes one push at a time, and that is not a setting (ticket 41, "One push").
- The limits are configurable. For the two disk limits that is Derived. These are the
  defaults (tickets 38, 39 and 40):

| Limit | Default |
| --- | --- |
| Queue, for each run | 10,000 rows or 64 MiB of values, whichever comes first |
| One row | 256 KiB of values |
| A database file closes | after 5 minutes or at 25 MiB |
| Disk | 100 MiB for each run, 1,000 MiB for the root |
| A push attempt | 30 seconds |
| The wait after a failed push | random, up to 1 second, doubling to 60 |
| Looking for leftovers | at the start, then every 5 seconds |

### The local store

The local store is DuckDB, bundled: it is compiled from source into the client and linked
statically, so the host installs no DuckDB and the client never uses the host's own
(ticket 39, "Engine"). A run writes a series of database files. Each is pushed, confirmed
and deleted whole (ticket 39, "New files").

Derived: the client turns off DuckDB's automatic loading and installing of extensions, and
points it at an empty extension folder. The crate's build turns both on, and DuckDB can
then download an extension by itself (ticket 45).

The comparison had recommended SQLite. The maintainer chose DuckDB for these reasons:
disk space is a significant concern; batched writes suit it; a whole database file can be
pushed as it is; and it supports Apache Arrow better than SQLite does.

### Python

- **Calls.** A confluence is made from a configuration object, `establish(reporter)` is
  the block for a run, and `get_client(...)` the block for a unit of work. Settings come
  only from the configuration object, not from the environment. The production and fake
  reporters are the only two (ticket 38, "Python API").
- **Rows.** A table's columns come from a `TypedDict`, and a row is a plain `dict`.
  `NotRequired[...]` makes a column optional, and `T | None` without it is refused when the
  table is declared. A keyed state table takes two `TypedDict`s, one for its key and one
  for its values, and a write passes a `dict` for each. Tenant levels are declared from a
  `TypedDict` too (ticket 38, "Row shape", "Typed keys" and "T | None"). The maintainer
  wants typed keys "as long as it doesn't end up being too much of a pain and detracting
  from the user experience".
- **Writes never raise,** with two exceptions. A value that does not fit, or a write called
  wrongly, drops the write and counts it. Python itself still raises for an unknown keyword
  (ticket 41, "Wrong call"). A write through a closed handle is counted and then raises
  `ClientClosedError`, a subclass of `RuntimeError`, with or without a run (tickets 38
  and 41).
- **Settings with a shape of their own,** such as the producer settings, are small typed
  objects (ticket 43, "Run parts" and "Comp. place").
- **Documentation.** It says that a swept file goes to the sweeping run's endpoint, that
  times are cut to the microsecond, that a write called wrongly shows only in a counter,
  and that a write through a closed handle raises even with no run (ticket 41, "Points to
  know").
- **Values.** Nothing is converted. A write with a value that does not fit is dropped
  whole and counted as invalid (tickets 38 and 41).

| Column | Fits | Does not fit |
| --- | --- | --- |
| boolean | `True`, `False` | `0`, `1` |
| integer | an `int` within 64 bits, signed | a `bool`, `3.0` |
| float | a finite `float` | NaN, infinity, an `int` |
| text | a `str` valid as UTF-8 | `bytes` |
| bytes | `bytes` | `bytearray` |
| timestamp | any aware `datetime`, kept as its instant in UTC and cut to the microsecond | a naive `datetime`, a `date`, a number |
| json | `dict`, `list`, `str`, `int`, `float`, `bool` and nested `None`, up to 128 levels | `tuple`, `set`, `bytes`, `datetime`, NaN, infinity, a key that is not a `str`, a circular value |

Subclasses such as `StrEnum` and `IntEnum` fit. `None` in an optional column is the same as
leaving it out, and does not fit a required one. A tenant level is any non-empty text, and
`""` or `None` means that the level is missing. Ticket 38's hand-back gives the rest under
"Python row shape, typed keys, API, and value rules", part of it Derived, as ticket 41
changed it.

**Names.** Confluence, establish, reporter and `ClientClosedError` are final. Every other
public name in the hand-backs is a placeholder. The build first proposes the whole public
API as the stub, checked with mypy and pyright: calls, settings, exceptions, the logger's
name, the log fields, how a host says "not given" apart from `None`, and what a `write()`
with no argument does. The maintainer approves it before any public name is built
(ticket 42, "Names"). pyright is not one of this repository's tools yet, so it is added
first, with a recipe, as [decision 0008](0008-tool-manager.md) says. The proposal stays
out of `_transectpy.pyi` until the code lands with it, because `just py-stubtest` compares
that file with the built module.

### The hand-over

- **Format.** A push sends one closed DuckDB file, whole, over plain HTTP with no
  encryption or sign-in. The layout inside the file is a contract. It declares no
  constraint or index, and nothing in it is VARIANT (tickets 40 and 45). Derived: it is at
  version 1.
- **Protocol.** `PUT <endpoint>/v1/runs/<run id>/files/<file number>`. A first store
  answers 201 and a repeat 200, each with a body that confirms the run and file. Only a
  422 whose body refuses that run and file is a refusal: the file is deleted and its rows
  are counted as lost. Every other answer is an ordinary failure, and the file is kept and
  tried again (tickets 40 and 45).
- **Producer.** Each file names the run that produced each row. For each such run it gives
  the service, which is required, and the host name, process role, process id and parent
  run id where there are any. Each table's definition may name the component that declared
  it (ticket 43).
- **Every receiver,** the test receiver and the real collector alike, confirms a file only
  after storing the whole of it. It checks the format version first, then whether it
  already holds that run id and file number, and then the contents of a file it does not
  hold (ticket 41, "Repeat check"). It compares a repeat's SHA-256 with the stored file's
  and refuses one that differs. The real collector may keep only recent hashes, but never
  forgets that a file was stored (ticket 45). Any receiver may be sent a file with no data
  rows, and stores and confirms it like any other (ticket 42, "Seven rules"). A new file
  gets 500, never a refusal, if its producer data is broken, a column that must never be
  NULL is NULL, or one keyed slot has two rows (tickets 43 and 45). Derived: so does a file
  that breaks any other rule of the layout. The real collector is built elsewhere; this
  repository builds only the test receiver.
- **The test receiver** is a small HTTP server in the Python tests, and is never
  published. It opens each file with the `duckdb` package, keeps every hash, and can be
  told to be down, be slow, refuse, fail or lose a confirmation. It records every push and
  repeat, and every row and table definition it receives (tickets 40 and 45). Derived: it
  records every producer too (ticket 43).

The exact form is in the hand-backs and is adopted with this record: the file in ticket
45's, under "Layout version 1" and the parts that follow it, and the request and its
answers under "The request as chosen". Ticket 45 names each passage of tickets 40 and 43
that it replaces. The rest of those two stands, except what ticket 41 or 42 changed, as
"What is adopted" says. Ticket 41 settled the order of a receiver's checks, the tables a
file holds from its opening, when a leftover is opened, and when a refusal is logged and
its rows are counted.

### How the client reports its own failures

This answers, for the MVP, what the
[open-decisions register](../project/open-decisions.md) asked: how the client reports its
own failures to the host application. The entry is gone from the register.

- Declaring a table and establish fail loudly: an exception in Python. Opening a handle
  and writing never fail and never block, except for a write through a closed handle or
  with an unknown keyword, as above.
- Every loss in a living process is counted. A leftover file that cannot be opened counts
  as one file, since nobody can tell how many rows it held (ticket 39, "Damaged file"). A
  host reads the counts, and whether pushes are failing, from a diagnostics snapshot
  (ticket 40, "Push errors").
- The client also writes to the host's logs, through Python's `logging`, at WARNING. It
  installs no handler, not even a `NullHandler` (ticket 38, "NullHandler"). The first
  failure of a kind is logged at once, and the total when the run ends (ticket 14).
- There is no other channel. The client exposes no Prometheus metrics.
- The core hands its log records to the Python binding directly, with no Rust logging
  crate (ticket 38, "13 and 31").
- Rows still in memory when a process is killed are lost, and nothing counts them.

### What happens when the host forks

This answers, for the MVP, how the client behaves when the host application forks. The
register keeps one question: whether forked workers are ever supported.

- A forked child is a process that still runs on a copy of the memory of a process in
  which a confluence existed. A subprocess that has started a new program is not one, so
  the first application's tasks are not refused (ticket 39, "Fork wording").
- A production establish in a forked child fails loudly, whatever root it names
  (ticket 17).
- The child's copy of a confluence keeps its tables and open handles and has no run.
  Writes through it are discarded and counted. A fake reporter on that copy is refused,
  but is allowed on a confluence the child makes for itself (tickets 11 and 38).

### Platforms

The MVP runs on arm64 macOS, and on glibc Linux on x86_64 and aarch64. Its wheel must
also import and store a row on a plain `wolfi-base` with Python added (ticket 39,
"Platforms" and "Linux"). musl Linux waits until after the MVP, and x86_64 macOS is
dropped, because DuckDB 2.0 deprecates it and 2.1 drops it (ticket 42, "Platforms").
[Decision 0007](0007-supported-platforms.md) changes with this record.

### What code is authorised

Code that gives the adopted behaviour, with its tests, documentation and build changes,
and nothing else. It stays within [decision 0003](0003-crate-layering.md):

| Where | What |
| --- | --- |
| `crates/libtransect` | Every behaviour: tables, the queue, the data writer, the local store, pushing, sweeping, counters and the JSON text. |
| `crates/transect` | The API the binding reaches the core through. It supports no Rust host yet, so it can still change. |
| `crates/transectpy` | The binding, the stub, the Python package and its tests, the test receiver among them. |
| `fuzz/`, the gates, CI and the release workflow | What the code above needs to be built, tested and released. |

These dependencies are expected. Each needs its reason beside its range or pin in the
manifest, under [decision 0005](0005-dependency-policy.md), and this record is not that
reason. A crate takes a caret range, and what pixi installs takes an exact pin.

| Dependency | For |
| --- | --- |
| The `duckdb` crate, with its `bundled` and `appender-arrow` features | The local store. Ticket 34 measured 1.20001.0, which bundles DuckDB 2.0.1. |
| A small blocking HTTP/1.1 client, without TLS | Pushing. |
| The `gethostname` crate | The host name, in the core (ticket 42, "Host name"). On macOS and Linux it calls `rustix`, which DuckDB's crate already brings in. |
| The `duckdb` Python package, 2.0.1 or later | The test receiver, as a development dependency. |
| pyright | Checking the API proposal beside mypy, as a development tool. |

The build may find that an adopted behaviour needs another dependency, for example to make
a run id. Decision 0005 governs it in the same way. A Rust logging crate is ruled out for
the MVP.

### Left to the build

Within what the specification states, the build chooses:

- the HTTP client's crate;
- the kind of lock behind a claim, and how a subprocess is kept from holding its parent's;
- the names of files on disk, and the order in which a file and its log are deleted;
- what a failed opening leaves on disk, how a file killed before its tables were committed
  is told from one closed cleanly, which thread recovers a run's own file that still has a
  log, when a file is first opened, and what follows if an opening that no batch needs yet
  fails;
- whether bytes on disk means a file's length or its allocated blocks;
- DuckDB's threads, memory limit and checkpoint size. Derived, from the maintainer's wish
  to limit the effect on the host: few threads and a memory limit;
- how one row is kept for each keyed slot, and the exponent form of a float in JSON text.

### What the build must check first

Nobody has run these. If one fails, it goes back to the maintainer (tickets 40 and 45):

- in the bundled DuckDB and in the Python package: timestamps at the ends of the 64-bit
  range and in years that Python's `datetime` cannot hold, `-0.0`, and text that holds
  U+0000;
- SQL keywords, quoted, as names of namespaces, tables and columns, and whether any other
  name must be reserved;
- what a failed close, or a kill while a file is being made, leaves on disk;
- a different DuckDB version reopening a closed file between a push and its repeat;
- one row for each keyed slot, on every type a key may hold and on a tenant-free table;
- a bytes column appended through Arrow and read back;
- ticket 45's union example;
- the file layout's behaviour on macOS, since ticket 45's run was on Linux only.

## Consequences

What it costs to build and run. Ticket 34 measured the figures on an arm64 Mac and in an
arm64 Linux container, with a small test module and not this client:

- The wheel grows to about 19 to 21 MiB. DuckDB's crate brings in 86 crates on macOS, and
  85 on Linux, that the lockfile does not name yet. How many the whole lockfile gains was
  not counted. Their licences have not been checked against `deny.toml`.
- A clean build took 1.5 minutes on the Mac, with 18 CPUs, and 6.6 minutes in the Linux
  container, with 4 compiler jobs. With 18 jobs the container, which had 7.75 GiB, ran out
  of memory.
- Importing the module, opening a store, writing one row and closing the store took 14 ms
  on macOS and 19 ms on Linux. Ticket 39 added these up from ticket 34's medians. Eight
  tasks at once, of 100,000 rows each, took 353 and 658 ms from the first start to the last
  exit, which includes starting Python and parsing the rows. With DuckDB's defaults each
  process had 90 threads.
- Nobody has measured storing large rows, or DuckDB with a push loop in each task (tickets
  39 and 40).
- aarch64 Linux needs a C++ cross-compiler or an ARM builder.
- `deny.toml` and the release workflow still name six targets. The change that adds DuckDB
  narrows them.

What the design gives up, by the maintainer's answers:

- Rows in memory are lost, uncounted, when their process is killed. In the first
  application the disk goes with the parent, so every row not yet pushed is lost with it.
- A disk limit removes a whole file of rows at a time.
- A count of lost rows can be too high, never too low, while its process lives.
- A file damaged after it was closed cleanly is tried again until a disk limit removes it,
  and its run's later files wait behind it.
- While the receiver is down, or if deletes keep failing, the disk can grow past its limit.
- One NaN, or a whole number in a float column, loses its row.
- There is no encryption or sign-in, so the receiver must be on a private network.

What it commits others to:

- The layout inside a pushed file is a contract, and so is the request.
- A collector is upgraded before any client whose bundled DuckDB writes a newer storage
  format. A change of DuckDB in the lockfile can be such a change.

The register's entry on arithmetic overflow comes due with the first real arithmetic in
the client, such as positions and sizes. This record does not answer it.

## What would reopen this

- One of the checks above fails, or the MVP's own check cannot pass at full size.
- DuckDB's bundled build cannot be made for one of the MVP's platforms.
- The first application changes: forked workers, a disk shared between machines, or a Rust
  host.
- After the MVP, the maintainer wants one database, one writer and one pusher, with every
  other process sending rows to it. Nothing built for the MVP may close that off. This
  happened: see [decision 0014](0014-one-writer-for-every-process.md).
- Also after the MVP: whether a dead data writer is restarted, encryption and sign-in, and
  OpenTelemetry trace and span ids.

## Related pages

- [Work with the specifications](../how-to/work-with-the-specs.md)
- [Open decisions](../project/open-decisions.md)
- [Decision 0003: Crate layering](0003-crate-layering.md)
- [Decision 0005: Dependency policy](0005-dependency-policy.md)
- [Decision 0007: Supported platforms](0007-supported-platforms.md)
