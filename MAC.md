# macOS (Apple Silicon) Run Commands

Each command below builds its crate in release mode using the committed `Cargo.lock` (`--locked`) and Rust `1.99.1` (from root `rust-toolchain.toml`), runs the full experiment and all controls, cleans up all temporary database files on exit, and prints complete logged output (header, raw run lines, summaries, and footer) to stdout.

Every command writes only below its own `<card>/` directory (`<card>/target/`) and the system temporary directory (`$TMPDIR`), needs only Rust (and the standard macOS C/C++ compiler toolchain required by `duckdb`'s `bundled` feature), and uses the network only during `cargo build` to fetch pinned crates.

## k03 (15 main rounds + 5 second-series rounds + controls)

```sh
./k03/run.sh
```

## k16 (Part A: 25 measurements; Part B: width scaling; Part C: SMALLINT overflow; controls)

```sh
./k16/run.sh
```

## k17 (Part A: allocations; Part B: cache-hot reads; Part C: 256 MiB out-of-cache reads; controls)

```sh
./k17/run.sh
```
