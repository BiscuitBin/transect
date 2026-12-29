---
title: "Open decisions"
kind: "project"
audience: ["contributor", "maintainer", "agent"]
canonical_for: ["open_decisions"]
requires: []
---

# Open decisions

The single register of what is not yet decided. Nothing here has an answer or a preferred
answer: proposing one is the work of the decision that closes the entry.
Agents and contributors do not choose a design for anything listed here without that
decision. An entry may say what the code does today, and what was tried and measured: those are
facts, and not proposals.

## Product

- **Forked workers.** Whether the client ever supports them. For the MVP,
  [decision 0013](../decisions/0013-client-mvp.md) refuses a production establish in a
  forked child. That also refuses `forkserver`, the default start method of `multiprocessing` on
  Linux since Python 3.14, when the main module makes the confluence. Blocks: nothing in the MVP.

[Decision 0014](../decisions/0014-one-writer-for-every-process.md) makes one run on a root
folder store and push the rows of every process. The build made its Derived choices without the
maintainer, who may overrule any of them. The answers of the maintainer's that it overrules are
listed there, under "What this replaces in decision 0013". The points below are open beside
them. Their figures come from `.scratch/client-mvp/research/06-what-one-writer-measured.md`.

- **A full queue and fairness.** Whether a full queue may simply refuse the new row, whichever
  table it is for. The maintainer asked in tickets 38 and 41 for rows to be dropped from the
  fullest table, so that one table cannot starve the others. The code refuses the new row.
  Blocks: nothing.
- **The writer's own process when the queue is full.** Whether its rows need a share of the queue.
  The rows of senders wait for a place in the writer's queue, and a write in the writer's process
  does not wait. In 5 of 12 bursts from nine processes, with a queue of 500 rows, none of the burst
  rows of the writer's process was accepted. Every refusal was counted. So the burst of the done
  check asks for a received row of each task, and for none of the writer's own run. Of that run, as
  of every run, it asks that each row is received or counted. Blocks: nothing.
- **When lost rows are counted.** Whether the rows of a file that is refused, damaged or over a
  disk limit are counted before the file is deleted. The maintainer's answer in ticket 41 was "Log
  now, count on delete". The code counts first, so a delete that hangs hides no loss. If the
  delete fails, the rows may still arrive later, so the count can be too high and never too low.
  Blocks: nothing.
- **Rows of a sender that has gone.** Whether a loss of such rows before they were stored needs a
  log record. Decision 0013 logs the first failure of each kind at once. The code only counts
  these, in the writer's `swept_rows_lost`. Blocks: nothing.
- **Why a store or a push failed.** Whether the host is told. No adopted log record or counter
  carries the reason of a failed store or a failed push, so it is shown nowhere. The records
  of a refused file, an unreadable file and a broken connection do give theirs. Blocks: nothing.
- **A file that is kept.** Whether the host is told of a file that could not be opened for a reason
  that may pass, such as too little memory. It is tried again and stays on disk, its rows count as
  stored, and no record or counter shows it. Blocks: nothing.
- **Permissions in the root folder.** Whether the client makes its folder and files private to the
  user. They get the process's defaults, so with the usual ones other users of the machine can read
  the rows, and can hold the lock, so that no run stores anything. Private files would stop runs of
  several users from sharing a root. Blocks: nothing.
- **The order of rows in a shared file.** Whether the rows of several runs are put in run order
  before their file is pushed, and how. They lie in the order they were stored, which compresses
  worse. Several equally busy processes that each wrote 400,000 small rows or more, as fast as they
  could, pushed 1.7 to 3.8 times the bytes that a writer for each did. Three ways were measured, on
  synthetic rows, and none is in the client:
  - sorting in place when the file closes, on trial in commit `cfda8e8` and taken out by `a562846`.
    It halved the bytes for equally busy runs, but at 800,000 rows or more from each it still pushed
    1.1 to 1.6 times those of a writer for each. A shared file then closes at about 400,000 small rows,
    so at high rates the receiver gets up to 4 times the requests. One busy run beside a slow one
    made 8 files where it had made 1, and 1.6 times the bytes. A
    keyed table that two runs share paid without a gain, and a recovered file was pushed unsorted. The
    writer's peak memory rose by 55 to 81 MiB;
  - writing the file again into a fresh one, tried by hand. It took 0.7 to 0.9 s for a full file and
    gave about 0.4 times the bytes with no more requests. It needs room for a second file and
    access to it, and failed under the store's memory limit with payloads of 100 KB;
  - a smaller DuckDB block, tried by hand. 128 or 64 KiB halves or quarters the smallest file, which
    is 1,060,864 bytes. 32 KiB or less made a file of small rows 3.6 times as large, and
    large payloads are written more slowly.

  Blocks: nothing.
- **A change of writer while the receiver is down.** Whether the old writer may hold the root for
  its whole `shutdown_timeout` while it tries to push. The senders' rows wait on their own queues
  meanwhile. With the default limits a sender refused rows above about 4,000 a second. Blocks:
  nothing.
- **A start with many leftover files.** Whether a new writer may recover them all before it stores
  its first row. A file took about 21 ms, so 200 took 4.2 seconds, and a queue of 10,000 rows
  filled above about 2,400 rows a second. Blocks: nothing.
- **A leftover file of another layout version.** Whether a client may delete a file that a later
  version of it wrote. The code takes one for damaged, and logs, counts and deletes it. Blocks: a
  second layout version.
- **Timestamps at the ends of the range.** Whether two narrow ranges are refused. An instant within
  half a millisecond of either end of the 64-bit range of microseconds is stored exactly, but
  DuckDB's `epoch_ms` then fails on the whole table. One in about the first four hours of the range
  is stored exactly, but `date_trunc` fails on its row. The code accepts both, and refuses only
  three values: the two that DuckDB reads as infinite, and the lowest of all, below them. No
  Python `datetime` reaches either range. Blocks: nothing.
- **What the done check asks.** Whether the changes that decision 0014 lists under "What stands" are
  accepted. Decision 0013 lets the build loosen nothing there without the maintainer. Blocks: calling
  the MVP done.
- **What was never run.** Whether the client holds on arm64 macOS, on aarch64 Linux and on a plain
  `wolfi-base`, and whether another DuckDB version leaves a closed file as it is. Decision 0013 asks
  for all four, and the build had only x86_64 glibc Linux and one version. In CI, `just test` and
  `just py-test` have since passed on arm64 macOS once, in run 52224186325, after failing there in
  four earlier runs. The done check was not run there at its full size. The release workflow has
  not run since DuckDB was added. Blocks: calling the MVP done, and the first release.

Decision 0013 adopts the client's MVP. What it leaves open about the client's behaviour is
an `open question` in the specification, `docs/specs/transect-client.allium`
([Work with the specifications](../how-to/work-with-the-specs.md)), and is not repeated
here.

## Development and CI

Open points about the toolchain, the gates and the release.

- **Arithmetic overflow.** Whether overflow in `+`, `-`, `*`, shifts and negation, which
  panics in debug builds and is not linted, gets a lint or a checked-arithmetic rule. It
  has come due: the client counts rows, positions and bytes. Its code adds, subtracts and
  multiplies those with the `checked_` and `saturating_` methods and with atomics, whose
  additions wrap. There are a handful of exceptions, and no rule holds it to that. Blocks: nothing.
- **CI's time limits.** Whether a cold run may take as long as it does now that DuckDB is compiled
  from source, or its build should be made cheaper. In the first five runs on the client's pull
  request, jobs were cancelled at the limit of the time, which was 30 minutes: `check` on both
  systems and `rust` on Linux in all five, and `python` on Linux in the last two. Tests also failed
  in the first four, and none in the fifth. Limits that a cold run did not fit, or barely fitted,
  were raised to about one and a half times its length as estimated at the time. Two runs under the
  new limits have passed, both without a cargo cache: run 52289808833 on `b48f8b8`, in 78 minutes,
  and run 52417253745 on `0f9954f`, in 70.

  | Job | Limit, minutes | Before | Cold builds of DuckDB | A cold run, minutes |
  | --- | --- | --- | --- | --- |
  | `check` in `ci.yml` | 120 | 30 | 6 on Linux, 7 on macOS | 77 and 63 on Linux; 70 and 70 on macOS |
  | `rust` in `ci.yml` | 70 | 30 | 4 on Linux, 1 on macOS | 37 and 37 on Linux; 13 and 14 on macOS |
  | `python` in `ci.yml` | 60 | 30 | 2 | 31 and 29 on Linux; 20 and 23 on macOS |
  | `coverage` in `ci.yml` | 25 | 20 | 1 | 9 and 12; 10 to 15 in the first five runs |
  | `build` in `pages.yml` | 25 | 15 | 1 | 9 to 14, estimated |
  | `verify` in `release-crates.yml` | 150 | 45 | 7 | 80 to 95, estimated |
  | `publish` in `release-crates.yml` | 30 | 30 | 1 | 15 to 20, estimated |
  | `linux` and `macos` in `release-pypi.yml` | 45 | 45 | 1 each | 25 and 13, estimated |
  | `fuzz` in `fuzz.yml` | 35 | 30 | 1 for each target | 16 to 22 with 5 of fuzzing, estimated |

  The times without "estimated" are those of the two runs that passed, the run on `b48f8b8` first.
  On macOS, `check` compiled DuckDB a seventh time, for `just py-test`, in both runs: maturin asked for
  macOS 11.0 and the other recipes for a newer one. Now they all ask for 11.0. The times of single builds were measured in the first five runs, and depend on the runner.
  The builds of the two runs that passed were not added to them:

  | A build that compiles DuckDB | Linux, minutes | macOS, minutes |
  | --- | --- | --- |
  | For `just clippy`, `just features`, `just test` or `just py-test` | 5.5 to 9.4 | 4.1 to 9.4 |
  | For `just coverage` | 7.4 to 11.5 | not run |
  | For `just fuzz-build` | 8.0 to 11.6 | 15.3 and 16.6 |
  | For the release wheel | 13.6 and 16.2 | 10.2 |

  Two more release builds on Linux were cancelled unfinished, one of them 17 minutes into its step,
  so the estimates allow 20. Why `just fuzz-build` is so slow on macOS is not proven. `cargo-fuzz`
  is an x86_64 program there and runs under Rosetta 2, which may be the reason.

  `pages.yml`, `fuzz.yml`, `mutants.yml` and the two release workflows have not run on the client
  since DuckDB was added. The build that packaging a crate makes was never timed: it compiles DuckDB
  with debug information, because a packaged crate does not carry the workspace's profile. That one
  build serves both crates was seen with two small stand-in crates, not with DuckDB.

  Run 52289808833 compiled DuckDB 23 times, which was about 67 to 76% of the time of all its jobs.
  Since then `ci.yml` has a compiler cache, sccache. The gate's builds of DuckDB are of two kinds,
  unoptimised and for the wheel. On one Mac, the cache was filled with both and `just check` run:
  every file of its seven builds of DuckDB came from the cache, which held 184 MB. A run is estimated
  at 27 to 31 minutes, or 45 to 48 when it must fill the cache. No run in CI has used it yet, and Linux
  was not measured.

  The cargo cache is saved only by a run on `main` that succeeds. `verify` builds cold until a dry
  run started from `main` has saved its own, and `publish` and `release-pypi.yml` have no cache. None
  of the three uses the compiler cache. These points are open:

  - Whether the compiler cache makes a run short enough, and which limits of `ci.yml` can then be
    lowered. If it does not, the `check` job on Linux repeats what the other Linux jobs run.
  - Whether `fuzz.yml`, `mutants.yml` and `pages.yml` should read the compiler cache too.
  - Whether the caches of all jobs together fit in what GitHub allows one repository. Each job on
    each system keeps its own, with its own builds of DuckDB. Their size was not measured. If they
    do not fit, some jobs build cold on every run.

  A cold `check` fits on the runner's disk. In both runs that passed, the gate wrote about 18 GiB on
  Linux, which left 66 GiB free, and about 15 GiB on macOS, which left 78 or 79 GiB free. The job
  prints the free space before and after the gate.

  Blocks: nothing for a merge. Both runs ended with a green `ci-ok`, the one check that a merge
  should require. The limits of the workflows that have not run are still estimates.
- **The wiring of the Python package.** Whether the native module holds only the private handles, and
  the public stub moves to `__init__.pyi`. Today `src/lib.rs` also puts the public names, which are
  written in Python, into the native module, so that the stub `_transectpy.pyi` describes it. The
  other form was estimated to save about 15 lines of Rust and one list of names. It would change
  `AGENTS.md`, which calls that stub canonical, decision 0013 and the release workflow. Blocks: nothing.
- **Mutation testing at the core's size.** How the weekly report covers the core. A whole
  run of `just mutants` would take roughly 18 hours: one was stopped after 90 minutes with 63 of 877
  mutants tried. The scheduled workflow tries mutants in random order for 20 minutes, and building
  DuckDB alone took 9 to 11 minutes on the build's own machine, so it covers a handful each week at
  most. Run by hand, `just mutants -f <file>` covers one module in half an hour to two hours.
  Blocks: nothing; the run is a report and not a gate.
- **Free-threaded wheels.** Whether the release workflow also builds `cp314t` wheels for
  free-threaded Python, which the stable ABI does not cover. Blocks: nothing; the abi3
  wheels serve every supported CPython.
- **API compatibility checks.** Whether and when cargo-semver-checks guards the published
  crates' API: proposed as an advisory `just semver` at the first release that changes
  the public API, and a gate before 1.0
  ([decision 0010](../decisions/0010-release-process.md)). Blocks: nothing yet;
  nothing has been released.
- **A GitHub Release for the tag.** Whether a release tag also creates a GitHub Release
  from its changelog section, which would give a release job `contents: write`
  ([decision 0010](../decisions/0010-release-process.md)). Blocks: nothing.

## Related pages

- [Architecture decisions](../decisions/README.md)
- [Glossary](glossary.md)
- [Work with the specifications](../how-to/work-with-the-specs.md)
