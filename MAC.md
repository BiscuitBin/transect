# Commands for macOS (Apple silicon)

Run from the repository root (`rust-toolchain.toml` pins Rust `1.99.1`).
Each command builds with `--locked`, runs controls and all parts of its card, prints full output to stdout/stderr, writes only under its card directory (`target/`) and the system temporary directory, and cleans up temporary files on exit.

## k02

```sh
./k02/run.sh
```

- Requirements: Rust (`rustup` / `cargo`, toolchain `1.99.1`).
- Expected runtime after compiling: ~6 minutes (includes the 4 × 60 s Part A long watches, 120 × 600 ms Part A short watches, 120 × ~252 ms Part B watches, 2,400 Part C idle panics, and all controls).

## k07

```sh
./k07/run.sh
```

- Requirements: Rust (`1.99.1`) and Node.js / `npm` (installs pinned `apache-arrow@21.2.0` from `k07/js/package-lock.json` inside a temporary directory and deletes it on exit).
- Expected runtime after compiling: ~15 seconds (regenerates all 28 Arrow IPC streams, verifies SHA-256 match against `k07/fixtures/sha256sums.txt`, runs Parts A & B with controls, and runs Part C `napi-rs` lint checks and controls).

## k08

```sh
./k08/run.sh
```

- Requirements: Rust (`1.99.1`).
- Expected runtime after compiling: ~15–20 seconds (runs all controls, Part K 6 × 50 trials, Part R 50 trials + 2 × 120 latency crashes, and Part T 3 × 50 trials).
