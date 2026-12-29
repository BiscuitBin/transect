# Mac (Apple silicon) Commands

Run each command from the repository root. Each script uses Rust `1.99.1` (selected automatically via `rust-toolchain.toml`), builds and runs with `--locked`, writes only below its own card directory and `$TMPDIR`, cleans up temporary directories on exit, and completes in well under 10 minutes after compiling.

## k07

```sh
./k07/run.sh
```

- Requirements: Rust `1.99.1`; Node.js + npm to regenerate and verify the 28 `apache-arrow@21.2.0` IPC streams into a temporary directory (if `node`/`npm` is absent, falls back to the committed streams in `k07/streams/`).
- Typical runtime after compiling: ~2 s.

## k12

```sh
./k12/run.sh
```

- Requirements: Rust `1.99.1` only. Runs in debug profile as specified.
- Typical runtime after compiling: ~66 s.

## k13

```sh
./k13/run.sh
```

- Requirements: Rust `1.99.1` only. Runs both default features and `--no-default-features` (`alloc` only) in debug profile as specified.
- Typical runtime after compiling: ~11 s.
