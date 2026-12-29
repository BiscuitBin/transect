# Commands for macOS (Apple silicon)

Run from the repository root. Each script compiles its crate in debug mode using the committed `Cargo.lock` (`--locked`) and runs the full measurement (controls and all parts), writing only under its own crate directory (`target/`) and the system temporary directory, and printing its complete output to stdout.

- **k02:** `./k02/run.sh`
- **k11:** `./k11/run.sh`
- **k15:** `./k15/run.sh`
