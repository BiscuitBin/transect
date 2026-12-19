# Prototype 3: Python Zero-Copy FFI (`pyo3-arrow`), GIL Release, and `fork()` Safety

Standalone `PyO3` + `pyo3-arrow` spike crate isolating the Python/Rust boundary over a local Unix domain socket loopback server (`MockCollectorServer`) and client (`RustPublisher`). It has its own Cargo `[workspace]`, `Cargo.lock`, `pyproject.toml`, and `uv.lock`, and does not depend on any crate in the parent `transect` workspace.

## Prerequisites

- Rust toolchain (`rustc` / `cargo`; the parent repo's `rust-toolchain.toml` pins `1.99.1`, or any recent Rust >= 1.85 supporting `pyo3 0.30`)
- Python 3.11+ (tested on CPython 3.12.16, standard GIL-enabled build)
- [`uv`](https://docs.astral.sh/uv/) (recommended, to install the exact pinned versions from `uv.lock`) or standard `python3 -m venv` + `pip`

## Create the `.venv` and run the tests (Linux x86_64 & macOS arm64)

From the repository root:

```bash
cd prototypes/p3_python_ffi
```

### Option A: Using `uv` and the committed `uv.lock` (recommended)

```bash
uv sync --locked
source .venv/bin/activate
maturin develop && pytest -s
```

(`uv.lock` is resolved universally with wheels for both Linux x86_64 and macOS arm64; `[tool.maturin] locked = true` in `pyproject.toml` ensures `maturin develop` honours the committed `Cargo.lock`.)

### Option B: Without `uv` (plain `venv` + `pip`)

```bash
python3 -m venv .venv
source .venv/bin/activate
python -m pip install --upgrade pip
python -m pip install "maturin>=1.8,<2.0" "pytest>=8.0" "pyarrow>=18.0" "polars>=1.0"
maturin develop && pytest -s
```

## What the test suite verifies

1. **`test_pycapsule_zero_copy_interop`**: Passes both a `pyarrow.RecordBatch` (`__arrow_c_array__` via `PyRecordBatch`) and a single-chunk `polars.DataFrame` directly (`__arrow_c_stream__` via `PyRecordBatchReader`; proves strict `PyRecordBatch` rejects `polars.DataFrame`), asserting exact buffer memory-address equality between Python and Rust as well as exact decoded schema (including Polars `Utf8View`/`string_view`), row count, and metadata.
2. **`test_polars_multichunk_rechunks_on_arrow_c_stream`**: Demonstrates that a multi-chunk `polars.DataFrame` (`rechunk=False`) rechunks in place and copies on its first `__arrow_c_stream__` export, and is zero-copy on subsequent exports.
3. **`test_pycapsule_o1_extraction_timing`**: Times pure Rust PyCapsule extraction for small (100 rows, 1.6 KB) vs large (10M rows, 160 MB) batches for PyArrow, single-chunk Polars, and 2-chunk Polars.
4. **`test_multiprocessing_fork_safety`** & **`test_multiprocessing_fork_safety_control_without_pid_check`** (`xfail(strict=True)`): Verifies 1 parent + 4 forked children (synchronized with a `Barrier(4)`) produce 5 distinct server connections carrying 1 PID each (201 frames + 1 post-fork parent frame on the original parent connection, with zero EOF/shutdown on the parent's socket), and proves the discriminating assertions fail when the PID check is disabled (`check_pid=False`).
5. **`test_gil_release_concurrency`** & **`test_gil_release_control_gil_held`**: Publishes 250 MiB of Arrow IPC batches over UDS while a pure-Python counter thread measures its rate strictly during in-flight `publish()` calls (`py.detach`), alongside a `release_gil=False` control showing the in-flight counter rate drops to 0 inc/s.

See [`FINDINGS.md`](FINDINGS.md) for verdicts, quoted test outputs, machine metadata, API deviations, and strict-crate audit notes.
