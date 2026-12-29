# Mac (Apple Silicon) Runner Commands

Run each command from the repository root. Every command builds its standalone crate in release mode using the committed `Cargo.lock` (Rust `1.99.1` via `rust-toolchain.toml`), prints machine/header info and full measurement results to stdout, writes only under `<card>/target/` and the system temporary directory, and cleans up all temporary files and child processes on exit.

## k04
```sh
./k04/run.sh
```
- **Dependencies:** Rust toolchain + C++ compiler (bundled `duckdb =1.20001.0`, `rkyv =0.8.18`).
- **Expected runtime after compile:** < 10 seconds (5 full runs of controls, Parts A/B for 4/7/8/10 columns, Part C bit-flips, and doubt checks).
- **Cleanup:** Deletes the single temporary on-disk DuckDB doubt-check file and its `.wal` sidecar under `$TMPDIR`.

## k05
```sh
./k05/run.sh
```
- **Dependencies:** Rust toolchain + C++ compiler (bundled `duckdb =1.20001.0` with `appender-arrow`/`vtab-arrow`, `crossbeam-channel =0.5.17`).
- **Expected runtime after compile:** ~2–5 minutes (controls, 10 runs of Part A, 5 runs of Part B with `SET fsync_mode = 'FULL'`, 5 runs of Part C under spawned CPU + 4 disk-sync child processes, and 5 post-C Part A runs).
- **Cleanup:** Uses a dedicated `$TMPDIR/k05_work_<pid>` directory removed via RAII guard on exit; Part C child processes are killed and waited on, and all bounded 16 MiB disk-load files and temporary `.duckdb`/`.wal` files are deleted.

## k14
```sh
./k14/run.sh
```
- **Dependencies:** Rust toolchain only (`tokio =1.54.2`, `rayon =1.12.0`).
- **Expected runtime after compile:** ~4–5 minutes (controls, 10 runs of Part A, 10 runs of Part B, 5 runs of Part C, and 3 doubt-check runs).
- **Cleanup:** Creates no files outside `k14/target/`.
