# Commands for macOS (Apple Silicon)

Run each command from the root of this repository on macOS (Apple Silicon). Each builds with Rust 1.99.1 (via `rust-toolchain.toml`), runs the full controls and experiment suite, prints complete results to stdout, writes only under its own directory (`target/`) and `$TMPDIR`, and cleans up temporary files on exit.

- **k06:** `./k06/run.sh`
  - Needs: Rust toolchain only.
  - Expected runtime after compiling: ~1–3 minutes (100 transfers of 1 GiB each plus controls).
- **k09:** `./k09/run.sh`
  - Needs: Rust toolchain only.
  - Expected runtime after compiling: < 15 seconds.
- **k10:** `./k10/run.sh`
  - Needs: Rust toolchain and CPython 3.12 or 3.13 with the GIL enabled (uses `uv` if installed, otherwise `python3.12`/`python3.13`/`python3` `venv` + `pip` to install pinned `pyarrow==26.0.1`, `polars==2.2.0`, and `maturin` into a temporary venv under `$TMPDIR` that is removed on exit).
  - Expected runtime after compiling: ~30–60 seconds.
