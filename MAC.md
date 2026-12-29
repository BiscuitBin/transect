# macOS (Apple Silicon) Runner Commands

Each command below builds its card's standalone crate in release mode with `--locked` (fetching only the pinned crates from `Cargo.lock`), runs controls and all parts of that card, prints the full output to stdout, writes temporary database/socket/load files only beneath `${TMPDIR:-/tmp}`, and cleans up all temporary files on exit.

## k05

```sh
./k05/run.sh
```

- Builds `k05/` (`duckdb =1.20001.0` with `bundled`, `appender-arrow`, `vtab-arrow`; `crossbeam-channel =0.5.17`; `libc` pinned in `k05/Cargo.lock`). Note: initial compilation of bundled DuckDB C++ may take several minutes; measurement time after compilation is designed to finish within ~2–5 minutes.
- Runs DuckDB settings inspection (`default` and `FULL`), persistence/A-A/positive controls (3 runs each), Part A (10 runs), Part B (`SET fsync_mode = 'FULL'`, 5 runs), Part C (5 runs under `hw.ncpu` CPU-spinning threads + 4 bounded 16 MiB disk-syncing child processes), Part A-after-C (10 runs immediately after stopping and cleaning up load), and the WAL/DB size diagnostic.

## k06

```sh
./k06/run.sh
```

- Builds `k06/` (`arrow-array`, `arrow-buffer`, `arrow-data`, `arrow-ipc`, `arrow-schema`, `arrow-select` all `=60.2.0`; `libc` pinned in `k06/Cargo.lock`). Cross-checked on Linux against `aarch64-apple-darwin` via `cargo check --target aarch64-apple-darwin --locked`.
- Uses POSIX `shm_open` (immediately unlinked via `shm_unlink`) + `ftruncate` + `mmap` on macOS, `SCM_RIGHTS` over Unix `SOCK_STREAM`, and `StreamDecoder::with_require_alignment(true)`.
- Runs structural, negative (A/A), and positive controls (2 runs each), Parts A, B, and C (6 runs × 4 cells × 2 transports each, alternating order), and the single-process encode/read ceiling diagnostic. Finishes within ~2–4 minutes after compilation.
