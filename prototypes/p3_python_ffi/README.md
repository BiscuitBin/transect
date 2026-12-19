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

1. **`test_pycapsule_zero_copy_interop`**: Passes a `pyarrow.RecordBatch` (`__arrow_c_array__` via `PyRecordBatch`) and a fresh, never-exported single-chunk `polars.DataFrame` directly (`__arrow_c_stream__` via `PyRecordBatchReader`; proves strict `PyRecordBatch` rejects `polars.DataFrame`), asserting exact buffer address equality (including Polars' pre-export native `Series._s.as_single_ptr()` for numeric columns), exact schema equality with `equals(..., check_metadata=True)` (including field/schema metadata and Polars `Utf8View`), and arbitrary binary message metadata (empty, embedded NULs, invalid UTF-8).
2. **`test_pyarrow_sliced_batch_zero_copy`**: Verifies zero-copy extraction and IPC roundtrip of a sliced `pyarrow.RecordBatch` (`offset=2, length=2`), asserting Rust's shifted buffer pointers and `NullBuffer` bit offset.
3. **`test_polars_multichunk_rechunks_on_arrow_c_stream`** & **`test_polars_default_to_arrow_copies_strings`**: Demonstrates Polars' in-place rechunk copy on first `__arrow_c_stream__` export of a multi-chunk frame (and zero-copy second export while holding a live Arrow reference), and verifies default `df.to_arrow()` copies `Utf8View` into `large_string` per call.
4. **`test_pycapsule_o1_extraction_timing`**: Times fresh first-ever exports at 100, 1M, and 10M rows plus steady-state extraction for PyArrow and Polars, bounding fresh 160 MB first export to `<= 10%` of a measured 160 MB `bytearray.copy()` baseline and steady-state 10M/100 to `<= 5x`.
5. **`test_multiprocessing_fork_safety`** & **`test_multiprocessing_fork_safety_control_without_pid_check`**: Verifies 1 parent + 4 barrier-synchronized forked children produce 5 distinct server connections carrying 1 PID each with exact metadata sets, per-connection sequence order, and an intact post-pool parent connection, plus an explicit bounded control test (`check_pid=False`) asserting FD sharing / framing corruption symptoms.
6. **`test_gil_release_concurrency`** & **`test_gil_release_control_gil_held`**: Publishes 250 MiB (`2 x 125 MiB`) of Arrow IPC batches over UDS while measuring per-call Rust encode/write durations, strictly in-flight pure-Python counter rates, and longest counter gaps relative to encode and write durations under both `release_gil=True` (`py.detach`) and `release_gil=False`.

See [`FINDINGS.md`](FINDINGS.md) for verdicts, quoted test outputs, machine metadata, API deviations, and strict-crate audit notes.
