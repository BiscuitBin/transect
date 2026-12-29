# Changelog

All notable changes to this project are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Every
crate and the `transectpy` wheel share one version
([decision 0006](docs/decisions/0006-single-version.md)), so this one changelog covers
them all. Nothing has been released yet.

## [Unreleased]

### Added

- The three-crate foundation: the `libtransect` core, the `transect` Rust client API and
  the `transectpy` PyO3 binding with its Python package.
- The read-only `just check` gate on pinned tools, the hook gate, and CI on Linux and
  macOS.
- A compiler cache in CI, sccache, for DuckDB's C++. Release workflows do not use it.
- Weekly advisory, fuzz and mutation-testing workflows, the Pages workflow and Renovate.
- The handbook with its decision records, and the agent contract with its skills.
- Release workflows for PyPI and crates.io, both started by one version tag, and run so
  far only as dry runs.
- A proposed Allium specification of the client, `docs/specs/transect-client.allium`,
  with its open questions, checked by two new gates.
- Decision 0013, which adopts the part of that specification the client's MVP needs and
  authorises its code.
- Decision 0014, which replaces parts of decision 0013: on one root folder, one run stores and
  pushes the rows of every process. It lists what the build chose for the maintainer to confirm,
  and the figures measured. The open points are in the register of open decisions.
- pyright as a second type checker, with the `py-pyright` gate, and `ty` as a report
  through `just py-ty`.
- The Python API proposal that decision 0013 asks for, under `.scratch/client-mvp/api/`,
  with the `api-proposal` gate.
- The plan for building the MVP, under `.scratch/client-mvp/plan/`, with the `build-plan`
  gate, and its 23 build tickets under `.scratch/client-mvp/issues/`.
- The client's core: declared tables, handles, the check and the outcome of every write,
  the bounded queue, the counters, the host's log records and a fake reporter for tests.
- The core's local store: DuckDB files in layout version 1, one transaction for each
  batch, one row for each keyed slot, and the recovery of a file whose writer was killed.
- Production runs in the core: `Confluence::establish_production` starts one thread, on
  which the run that has the root folder's lock stores rows in batches, closes its files by
  age and size, and recovers the files that an earlier writer left.
- Pushing in the core: the writer sends one closed file at a time to the receiver, the
  oldest first, and deletes it once it is confirmed or refused. A failed push is tried
  again after a random wait that doubles. Two limits on the disk space delete the oldest
  files, and every row that this costs is counted. The end of a run pushes what is left
  within `shutdown_timeout`, unless its settings turn that off.
- Senders in the core: any number of runs, in one process or in many, can share a root
  folder. The one that has its lock is the writer. The others send it their rows over a Unix
  socket in the folder and count what it acknowledges. When the writer goes, another run
  takes its place. A writer that ends first asks its senders to stop, and stores what
  they sent, so an ordinary change of writer loses no row that it can store within its
  `shutdown_timeout`. A new log record,
  `broken_connection`, says that two runs could not understand each other.
- Fuzz targets for what a sender sends to the writer: its frames (`frames`) and the text of
  its table definitions (`definitions`). They replace the `smoke` target.
- The Python package has the client: the approved API with the changes of decision 0014.
  Tables are declared from `TypedDict`s, handles and runs are `with` blocks, diagnostics are
  immutable objects, and log records go to `logging.getLogger("transectpy")`.
  `BrokenConnectionLog` names the fields of the new log record. Its tests push to a receiver
  of their own, which checks the layout of every file with the `python-duckdb` package, and
  start several interpreters on one root.
- Two handbook pages: how to use the Python client, and how the client works.
- `HostLog::wake` in the core, which ends a wait for log records.
- `wait_for_disk` in the core and in `transect`. The Python package calls it when the interpreter
  exits, and waits at most five seconds for a write to the disk that a run gave up at its limit.
- A file also closes once it holds 64 MiB of values in rows larger than 8 KiB.
- The done check of decisions 0013 and 0014 in `just py-test`: a parent and eight tasks, each
  a process, in seven cases, which compare every row they wrote with what the test receiver
  stored and what the client counted. `just py-test --sign-off` runs it at full size.

### Changed

- `deny.toml` and the PyPI release workflow name the three targets of decision 0007, not six. The
  workflow no longer builds wheels for musl Linux or x86_64 macOS.
