# Research for the MVP build plan

Five wide sweeps, each run by a remote Antigravity session with Gemini 4 Neon from a written brief, and what the planning session measured itself. Read `../CONTEXT.md` first.

| File | Question |
| --- | --- |
| `01-rust-building-blocks.md` | Crates and `std` for the parts the core needs |
| `02-what-duckdb-already-does.md` | What the bundled engine and the `duckdb` crate guarantee |
| `03-how-comparable-clients-are-built.md` | How others split and test a client like this one |
| `04-python-typing-for-the-public-api.md` | Typed rows, keys and tenants in mypy, pyright and ty |
| `05-what-the-operating-system-does.md` | Locks, atomic file operations, bytes on disk, exit and fork, `wolfi-base` |
| `typing-spike.md` | What the planning session measured with the repository's own pinned checkers |
| `briefs/` | The briefs, as sent |

A sweep's report is that session's own work. Its labels and verdicts have not been reviewed as a whole. The plan uses a claim only after checking it.

## Claims the plan uses, and how each was checked

This table grows as the plan is written. A claim that is not in it has not been used.

| Claim | From | Checked by | Found |
| --- | --- | --- | --- |
| With `write(table: Table[RowT], row: RowT)`, a correct `client.write(table, {...})` fails in mypy, pyright and ty | Sweep 4, question 1 | Measured here with the pinned checkers: `typing-spike.md`, variant A | Holds |
| A write whose row type is fixed by its receiver passes all three checkers | Sweep 4, question 1 | Measured here: variants D and F | Holds |
| A bare `dict` given to a parameter typed by a type variable is not held to a `TypedDict` by any checker, and a `TypedDict` with more levels is assignable to one with fewer | Sweep 4, question 3 | Measured here: variants E and G1 | Holds |
| A bare `dict` is held to a `TypedDict` when a declared object carries the call's signature, for a handle's tenant as for a row | Not from a sweep: the maintainer's question of 2026-12-18 | Measured here: variants G2 and G6 | Holds in mypy and pyright. ty reports a correct call that passes two `dict`s written in place |
| conda-forge's pyright carries its JavaScript and needs no download, and the wrapper makes one network call on each run unless `PYRIGHT_PYTHON_IGNORE_WARNINGS` is set | Sweep 4, question 7 (measured there with the network cut off) | Read here in the installed wrapper, `pyright/_utils.py` of 1.1.414: the bundled `dist/` is used when the versions match, and the look for a newer release is skipped when that variable is set. No `~/.cache/pyright-python` appeared after a run. Not measured here with the network cut off | Holds as read |
| A log field given through `extra` that has a name `logging` reserves raises `KeyError` | Sweep 4, question 9 | Measured here on Python 3.14.10: `name`, `message` and `module` raise, `transect_kind` is accepted | Holds |
| A one-member `Enum` is a "not given" value that all three checkers accept in a signature | Sweep 4, question 5 | Measured here in part: the stub's `DETECT` passes mypy and pyright strict and ty. Narrowing on `is DETECT` was not tried here | Holds for the signature |
| PEP 661 is final for Python 3.15 and not in 3.11 to 3.14 | Sweep 4, question 5 | Not checked | Used only as background in `../api/DECISIONS.md` |
| DuckDB locks its database file with a POSIX `fcntl` lock, which belongs to the process: it is no claim between runs, and closing any other descriptor on that file in the same process drops it | Sweep 2, question 9; sweep 5, question 1a | Read here in the source the crate bundles: `libduckdb-sys` 1.20001.0, `duckdb.tar.gz`, `src/common/local_file_system.cpp` lines 310 to 356 (`fcntl(fd, F_SETLK, &fl)`). That a closed descriptor drops it is POSIX's rule, read in sweep 5 and not run here | Holds as read |
| The `duckdb` crate's default features reach a build-time download through `ureq`, so the dependency needs `default-features = false` | Sweep 1, question 7; sweep 2, question 14 | Read here in the cached manifests: `duckdb` 1.20001.0 has `default = ["libduckdb-sys/default"]`, and `libduckdb-sys` has `default = ["capi-v1", "vcpkg", "pkg-config", "download-lib"]` with `download-lib = ["dep:ureq"]`. Tickets 34 and 45 built with `default-features = false` and the two features | Holds |
| On our build a Rust thread that attaches to Python while the interpreter is ending is not guarded | Sweep 3, question 2 | Read here in the cached source: `pyo3` 0.30.1, `src/internal/state.rs` lines 113 to 121. The check for an ending interpreter is under `#[cfg(Py_3_13)]`; the wheel is built for abi3 from Python 3.11, where that is off. What CPython then does was not run | Holds as read |
| A run id appended through Arrow as `FixedSizeBinary(16)` tagged `arrow.uuid` lands in a `UUID` column | Sweep 1, question 3 (read there, not run) | Measured in this repository before: ticket 45, check C8 (`../../client-spec/research/45-the-layouts-write-path-and-repeat-checks.md`) | Holds |
| One row for each keyed slot needs no constraint: delete what the batch replaces, then insert, in one transaction | Sweep 2, question 8 | Measured in this repository before: ticket 45, check C10, which also found `MERGE INTO` 2.6 to 10.1 times slower | Holds |
| A killed writer leaves the file and its log; reopening recovers every committed row | Sweep 2, question 2; sweep 5, question 5 | Measured in this repository before: ticket 34, measurement 4 (20 of 20 kills on each of macOS and Linux); ticket 45, check C11, which adds that the file must keep its name until it is recovered, and that a large log recovers to the same bytes only with one thread | Holds |
| `std::fs::File::try_lock` is stable since Rust 1.89, calls `flock` on Linux and macOS, and `std` opens files close-on-exec | Sweep 1, question 2; sweep 5, question 1b | Read on the web by a fetch agent: the 1.99.1 documentation of `File` shows 1.89.0 beside `lock`, `try_lock` and `unlock` and says they "currently" correspond to `flock`; the 1.89.0 source, `library/std/src/sys/fs/unix.rs`, calls `libc::flock` for all three on Linux and Apple targets, and `File::open_c` starts its flags with `libc::O_CLOEXEC`. Not run here on any platform | Holds as read. The documentation says the platform call "may change in the future" |
| `ureq` 3 cannot be had without the `log` crate | Sweep 1, question 1 (3.6.0) | Read here in the cached manifest of `ureq` 3.5.1: `[dependencies.log]` has no `optional = true` | Holds as read, one version earlier than the sweep's |
| A bare `wolfi-base` has no `libstdc++`, so a wheel that links it dynamically fails to import there | Sweeps 2, 3 and 5 | Read on the web by a fetch agent: the image's recipe lists `busybox`, `apk-tools` and `wolfi-keys` and names neither `glibc` nor `libstdc++`; what those bring in is not stated. Sweep 5 measured it in the image, with another C++ wheel | Not settled by reading. It is slice 0's first check, with our own wheel |
| The DuckDB crate's own dependencies do not bring in the `log` crate, so choosing `ureq` would be what adds it | Not from a sweep: asked in review | Read here in the cargo registry cache, which holds the `duckdb` crate, `libduckdb-sys` and the Arrow crates they need: of 294 cached crates, only `ureq` and `notify` require `log` unconditionally. No lockfile with the `duckdb` crate was at hand to read | Holds as read. Ticket 01's lockfile settles it |
| A flush is atomic, auto-commit commits in steps of 204,800 rows, and a failed flush lost in a drop lets COMMIT succeed with nothing stored | Sweep 2, question 1 (measured there through the C API) | Not checked here | Ticket 02 runs it with the crate first |
| A plain close hides a failed checkpoint | Sweep 2, question 3 | Not checked here | Ticket 02 runs it first |
| `async_threads=0` removes the threads that one DuckDB thread leaves | Sweep 2, question 5 (measured there on the Python wheel) | Not checked here. Ticket 34 measured 73 threads with one DuckDB thread | Ticket 01 counts the threads of our own build |
| The size of a file and its log from `stat` is exact | Sweep 2, question 4 | Not checked here | Ticket 20 compares length with allocated blocks first |
| Of four canonical-JSON crates, three turn `-0.0` into `0` and round or refuse 64-bit integers, and the fourth refuses every float; `serde_json` changed its float spelling in a patch release | Sweep 1, question 6 | Not checked here | Ticket 05 runs the cases first |
| No channel crate bounds rows and bytes together or evicts from the fullest table | Sweep 1, question 5 (read there) | Not checked here | Ticket 14 builds the queue on `std` either way |
| `getrandom` is already in the lock through DuckDB's crate | Sweep 1, question 3 | Not checked here | Ticket 07 reads the lockfile ticket 01 makes |
| `proptest` and `proptest-state-machine` fit our toolchain and licences | Sweep 1, question 10 | Not checked here | Ticket 03 checks before it adds either |
| Under `from __future__ import annotations`, a TypedDict's `__required_keys__` is wrong until its hints are resolved, and a class defined inside a function cannot be resolved | Sweep 4 | Not checked here | Ticket 03 runs it first, on Python 3.11 |
| A killed holder's `flock` is free at once; a subprocess started as a new program never holds it; a forked child does | Sweep 5, question 1 (measured there on Linux x86_64) | Not checked here | Ticket 07 runs it first, on macOS and Linux |
| A Docker Desktop bind mount on a Mac can grant one exclusive lock twice | Sweep 5, question 1d (read there, from two issues) | Not checked here | Ticket 07 says so in the documentation; nothing is built on it |
| An answer sent before the upload ends may be lost to the client as a broken pipe | Sweep 1, question 1 (read there, not run) | Not checked here | Ticket 10 runs it first |
| A file-system trait in Rust cannot intercept DuckDB's own disk calls; some real faults can be made from outside the process without root | Sweep 1, question 9; sweep 2, question 11 (measured on Linux); sweep 5, question 4 | Not checked here | Ticket 17 lists what it could and could not make happen |
| `os.register_at_fork` fires only for `os.fork()` and cannot free a Rust lock that a vanished thread held; a process id check before any lock is what the sweeps advise | Sweep 4, section 8; sweep 5, question 6 (the lock measured there on Linux) | Not checked here | Ticket 07 checks the lock's shape; ticket 22 runs it first |
