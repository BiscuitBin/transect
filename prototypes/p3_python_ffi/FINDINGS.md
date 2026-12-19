# Prototype 3 Findings: Python Zero-Copy FFI (`pyo3-arrow`), GIL Release, and `fork()` Safety

## Measurement Environment & Resolved Versions

Every measured number in this document was recorded on the following machine unless noted otherwise:

- **Host label:** `linux-x86_64-devbox` (remote KVM Linux container)
- **OS / Kernel:** `Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64 GNU/Linux` (glibc 2.39)
- **CPU:** `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz`, 4 vCPUs (4 cores, 1 thread/core, 1 socket, KVM)
- **Build profile:** `maturin develop` default Cargo `dev` profile (unoptimized + debuginfo)
- **Rust toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`
- **Python interpreter:** `CPython 3.12.16 (main, Nov 17 2026, 23:02:19) [GCC 13.3.0]`
  - **Free-threaded build?** **No** (`sysconfig.get_config_var("Py_GIL_DISABLED") == None`, `sys._is_gil_enabled() == True`)

### Resolved Dependency Versions (`Cargo.lock` & `uv.lock`)

| Ecosystem | Package / Crate | Resolved Version |
| :--- | :--- | :--- |
| Rust (`Cargo.lock`) | `pyo3` (`pyo3-ffi`, `pyo3-macros`) | `0.30.1` |
| Rust (`Cargo.lock`) | `pyo3-arrow` | `0.21.0` |
| Rust (`Cargo.lock`) | `arrow-array`, `arrow-buffer`, `arrow-cast`, `arrow-cmp`, `arrow-data`, `arrow-ipc`, `arrow-ord`, `arrow-schema`, `arrow-select` | `60.2.0` |
| Python (`uv.lock`) | `pyarrow` | `26.0.1` |
| Python (`uv.lock`) | `polars` (`polars-runtime-32`) | `2.2.0` |
| Python (`uv.lock`) | `maturin` | `1.16.0` |
| Python (`uv.lock`) | `pytest` | `9.2.0` |

---

## Hypothesis Verdicts

### Overall Hypothesis: **Partly Held**

The core architectural goal works cleanly, with two concrete caveats discovered empirically on Polars and multi-threaded `fork()`:

| Sub-Hypothesis | Verdict | Summary |
| :--- | :--- | :--- |
| **1a. PyArrow `RecordBatch` zero-copy O(1) via `__arrow_c_array__` (`PyRecordBatch`)** | **Held** | Strict `PyRecordBatch` imports via `__arrow_c_array__`. All Rust buffer addresses (validity bitmap, data, string offsets/values) match Python `buffers()[i].address` bit-for-bit. Exact schema (types, nullability, schema metadata) survives IPC roundtrip. Extraction is O(1): `11.16 us` (1.6 KB) vs `11.22 us` (160 MB, `1.00x`). |
| **1b. Polars `DataFrame` zero-copy O(1) via `__arrow_c_array__` (`PyRecordBatch`)** | **Partly** (Protocol assumption **Failed**; single-chunk `__arrow_c_stream__` **Held**; multi-chunk **Failed**) | `polars.DataFrame` (Polars 2.2.0) **does NOT implement `__arrow_c_array__`**; it only implements `__arrow_c_stream__`. Strict `pyo3_arrow::PyRecordBatch` rejects `polars.DataFrame` directly. Using `PyRecordBatchReader` (`__arrow_c_stream__`): **(i)** single-chunk DataFrames ARE true O(1) zero-copy (`11.55 us` for 1.6 KB vs `11.60 us` for 160 MB, `1.00x`; all column buffer addresses including `Utf8View` match identically); **(ii)** Polars `pl.String` arrives as Arrow `Utf8View` (`string_view`), not `Utf8` or `LargeUtf8`, and all fields arrive `nullable=True`; **(iii)** multi-chunk DataFrames (`n_chunks() > 1`, e.g. `pl.concat(..., rechunk=False)`) are **rechunked in place and copied** on their first `__arrow_c_stream__` export (`245.81 ms` for 160 MB 2-chunk vs `11.60 us` single-chunk, mutating `df.n_chunks()` from `2 -> 1`), becoming zero-copy only on subsequent exports. |
| **2. `multiprocessing` `fork()` safety via `std::process::id()` tracking** | **Held** (with multi-threaded `fork()` caveat) | Tracking `std::process::id()` and dropping the inherited `UnixStream` without calling `shutdown(2)` yields exact FD isolation: 5 accepted connections (1 parent + 4 barrier-synchronized children), 1 PID per connection, 201 frames with 0 errors, no EOF/shutdown on the parent's socket after children exit, and a post-pool parent publish succeeds on the original `connection_id=1`. Disabling the PID check (`check_pid=False`) fails the discriminating assertions (`accepted_connections=1`, all 5 PIDs multiplexing on connection 1). **Caveat:** `MockCollectorServer` also required an `owner_pid` guard on `Drop`/`close()` so forked children do not unlink the socket path, and Python 3.12 warns that forking a multi-threaded process risks deadlocks (e.g., if another thread holds `RustPublisher`'s `std::sync::Mutex` at `fork()` time). |
| **3. GIL release during 250 MiB Arrow IPC serialization & socket I/O** | **Held** | Releasing the GIL with `py.detach(...)` (PyO3 0.30.1; `py.allow_threads` was removed) lets a pure-Python counter thread sustain **34.39M inc/s (71.8% of its 47.91M inc/s single-core baseline; >15% bound)** strictly while Rust `publish()` is in flight over 250.00 MiB (0.4616 s wall time, zero artificial sleep). Under the `release_gil=False` control, in-flight progress drops to **0 inc/s (0.0% of baseline)** while overall rate still shows 11.51M inc/s strictly from gaps between the 10 calls — confirming why in-flight sampling is necessary. |

---

## Detailed Measurements (Machine: `linux-x86_64-devbox`, 4 vCPUs, Xeon Platinum 8581C, Cargo `dev` profile)

### 1. Zero-Copy Interop & O(1) Extraction Timing

- **PyArrow `RecordBatch` (`__arrow_c_array__` via `PyRecordBatch`)**:
  - Buffer addresses matched identically on every column (`id: Int64`, `score: Float64` with null validity bitmap, `label: Utf8` with null bitmap + offsets + data, `flag: Boolean`), e.g. `id`: Python `0x25072e00080 ==` Rust `0x25072e00080`.
  - Decoded schema on `MockCollectorServer`: exact match with `pa_schema` (`[('id', 'Int64', False), ('score', 'Float64', True), ('label', 'Utf8', True), ('flag', 'Boolean', False)]`, metadata `{'origin': 'pyarrow', 'schema_ver': '3'}`).
- **Polars `DataFrame` (single-chunk, passed directly — NOT `df.to_arrow()`, via `__arrow_c_stream__` / `PyRecordBatchReader`)**:
  - `hasattr(df, "__arrow_c_array__") == False`, `hasattr(df, "__arrow_c_stream__") == True`.
  - Strict `PyRecordBatch` extraction raises an exception as expected.
  - All column buffer addresses matched Polars' live backing buffers (cross-checked against `df.to_arrow(compat_level=pl.CompatLevel.newest())` and `pa.RecordBatchReader.from_stream(df)`), e.g. `id`: Polars `0x7fe73c458d00 ==` Rust `0x7fe73c458d00` (and `label` `Utf8View` views + variadic string buffer also matched zero-copy).
  - Note: calling `df.to_arrow()` with Polars' default `compat_level` (oldest) allocates and copies `Utf8View` -> `LargeUtf8` on every call, whereas `__arrow_c_stream__` exports Polars' native `Utf8View` zero-copy.
  - Decoded schema on `MockCollectorServer`: `[('id', 'Int64', True), ('score', 'Float64', True), ('label', 'Utf8View', True), ('flag', 'Boolean', True)]` (`arrow-ipc 60.2.0` round-trips `Utf8View` cleanly).
- **Polars `DataFrame` (multi-chunk, `pl.concat([df1, df2], rechunk=False)`)**:
  - 200k rows (`int64`, 2 chunks): original addresses `(0x7fe73c4d35c0, 0x7fe725e93380)` -> first `__arrow_c_stream__` export allocated new buffer `0x7fe7246248c0` (`1139.0 us`, mutated `df_multi.n_chunks()` `2 -> 1`) -> second export returned `0x7fe7246248c0` (`38.4 us`, zero-copy).

| Input (`linux-x86_64-devbox`, 30 runs after 5 warmups) | Protocol Used | Rows / Buffer Size | Median | Min | Max | Large/Small Ratio |
| :--- | :--- | :--- | ---: | ---: | ---: | ---: |
| `pyarrow.RecordBatch` (small) | `__arrow_c_array__` | 100 rows (1.6 KB) | `11.16 us` | `10.99 us` | `21.23 us` | — |
| `pyarrow.RecordBatch` (large) | `__arrow_c_array__` | 10M rows (160 MB) | `11.22 us` | `11.02 us` | `83.04 us` | **`1.00x`** |
| `polars.DataFrame` (small, 1 chunk) | `__arrow_c_stream__` | 100 rows (1.6 KB) | `11.55 us` | `11.31 us` | `75.20 us` | — |
| `polars.DataFrame` (large, 1 chunk) | `__arrow_c_stream__` | 10M rows (160 MB) | `11.60 us` | `11.39 us` | `46.78 us` | **`1.00x`** |
| `polars.DataFrame` (large, 2 chunks, 1st export) | `__arrow_c_stream__` | 10M rows (160 MB) | `245,807.30 us` (`245.81 ms`) | — | — | `~21,190x` (in-place rechunk copy) |

### 2. `multiprocessing` `fork()` Safety & Negative Control

- **`check_pid=True` (enabled):**
  - 1 parent (`pid=22385`, `connection_id=1`) + 4 barrier-synchronized children (`pids=[22758, 22759, 22760, 22761]`, `connection_ids=[2, 3, 4, 5]`).
  - `accepted_connections = 5`, `records = 201`, `server_errors = []`.
  - Each child recorded `reconnect_count == 1`, `connected_pid == os.getpid()`, and 50 frames on its own server connection (`saw_eof=true, closed=true` after pool exit).
  - Parent connection `connection_id=1` carried only 1 pre-fork frame from `pid=22385`, had `saw_eof=false, closed=false, error=None` after all 4 children exited, and received a subsequent post-pool parent publish on original `connection_id=1` (`accepted_connections` stayed `5`, parent `reconnect_count == 0`).
- **`check_pid=False` (negative control, `@pytest.mark.xfail(strict=True)`):**
  - All 4 children reused the inherited parent socket (`reconnect_count == 0`, `connected_pid == 22385`).
  - `accepted_connections = 1`, `ConnectionInfo(connection_id=1, frame_count=201, pids=[22385, 22772, 22773, 22774, 22775])`.
  - Notably, because 16 KB frames fit inside Linux's Unix socket send buffer, all 201 frames decoded without wire corruption — proving that without connection-level assertions (`accepted_connections == 5` and 1 PID per connection), a naive 201-record/5-PID test would falsely pass even with fork safety disabled.

### 3. GIL Release Concurrency & GIL-Held Control

- **Numeric bound asserted:** Strictly in-flight pure-Python counter rate must be `>= 15%` (`MIN_IN_FLIGHT_RATE_RATIO = 0.15`) of the no-publisher single-core baseline rate during `release_gil=True`, and `== 0.0` (`0` in-flight increments) during `release_gil=False` (plus overall rate visibly degraded `< 65%` of baseline).
- **Workload:** 10 batches x 25 MiB (`3,276,800` `int64` rows/batch) = `250.00 MiB` (`262,144,000` raw Arrow bytes), `simulated_delay_ms = 0` (real Arrow IPC encoding + UDS transfer + server Arrow IPC decode validation only).

| Mode (`linux-x86_64-devbox`) | 250 MiB Wall Time | Wire Bytes Written | Arrow IPC Bytes Written | Baseline Counter Rate | In-Flight Increments | In-Flight Rate (% of Baseline) | Overall Counter Rate | Per-Call ms (min/med/max) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `release_gil=True` (`py.detach`) | `0.4616 s` | `262,148,230` (`250.00 MiB`) | `262,147,920` (`250.00 MiB`) | `47,914,474 inc/s` | `15,868,736` | **`34,391,439 inc/s` (`71.8%`)** | `39,678,873 inc/s` | `37.0 / 40.3 / 97.4 ms` |
| `release_gil=False` (control, GIL held) | `0.4757 s` | `262,148,230` (`250.00 MiB`) | `262,147,920` (`250.00 MiB`) | `46,419,707 inc/s` | **`0`** | **`0 inc/s` (`0.0%`)** | `11,506,977 inc/s` (`24.8%`) | `30.3 / 41.4 / 102.0 ms` |

Notice how under `release_gil=False`, the overall counter rate was still `11.5M inc/s` solely from CPython thread switches between the 10 `publish()` calls, whereas sampling strictly while `RustPublisher.is_in_flight()` is `True` (set/cleared inside Rust under the GIL) cleanly separates `71.8%` from `0.0%`.

---

## Quoted Test Output (`linux-x86_64-devbox`)

Command executed in `prototypes/p3_python_ffi/`:

```bash
source .venv/bin/activate && maturin develop && pytest -s
```

Verbatim output:

```text
🐍 Found CPython 3.12 at /home/antigravity/BiscuitBin/transect/prototypes/p3_python_ffi/.venv/bin/python
🔗 Found pyo3 bindings
📡 Using build options features, locked from pyproject.toml
Resolved 9 packages in 97ms
Checked 9 packages in 0.13ms
   Compiling pyo3-ffi v0.30.1
   Compiling pyo3 v0.30.1
   Compiling numpy v0.30.0
   Compiling pyo3-arrow v0.21.0
   Compiling p3_python_ffi v0.1.0 (/home/antigravity/BiscuitBin/transect/prototypes/p3_python_ffi)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 7.96s
📦 Built wheel for CPython 3.12 to /tmp/.tmpsH1rJR/p3_python_ffi-0.1.0-cp312-cp312-linux_x86_64.whl
✏️ Setting installed package as editable
🛠 Installed p3-python-ffi-0.1.0
============================= test session starts ==============================
platform linux -- Python 3.12.16, pytest-9.2.0, pluggy-1.7.0
rootdir: /home/antigravity/BiscuitBin/transect/prototypes/p3_python_ffi
configfile: pyproject.toml
collected 7 items

tests/test_p3_python_ffi.py 
=== Prototype 3 Runtime Environment ===
Platform:        Linux-6.18.65-x86_64-with-glibc2.39 (x86_64)
Python:          3.12.16 (main, Nov 17 2026, 23:02:19) [GCC 13.3.0]
Py_GIL_DISABLED: None (_is_gil_enabled=True)
pyarrow:         26.0.1
polars:          2.2.0
pytest:          9.2.0
=====================================

[zero-copy pyarrow] protocol=__arrow_c_array__ id_addr=0x25072e00080 rust_addr=0x25072e00080 schema=[('id', 'Int64', False), ('score', 'Float64', True), ('label', 'Utf8', True), ('flag', 'Boolean', False)]
[zero-copy polars single-chunk] protocol=__arrow_c_stream__ id_addr=0x7fe73c458d00 rust_addr=0x7fe73c458d00 schema=[('id', 'Int64', True), ('score', 'Float64', True), ('label', 'Utf8View', True), ('flag', 'Boolean', True)]
.[polars multi-chunk] before_addrs=(0x7fe73c4d35c0, 0x7fe725e93380) -> first_export_addr=0x7fe7246248c0 (rechunked/copied, 1139.0 us) -> second_export_addr=0x7fe7246248c0 (zero-copy, 38.4 us)
.
=== O(1) PyCapsule Extraction Timing (30 runs, after 5 warmups) ===
PyArrow small (100 rows, 1.6 KB):      median=11.16 us  min=10.99 us  max=21.23 us
PyArrow large (10M rows, 160 MB):      median=11.22 us  min=11.02 us  max=83.04 us  ratio=1.00x
Polars  small (100 rows, 1.6 KB):      median=11.55 us  min=11.31 us  max=75.20 us
Polars  large (10M rows, 160 MB, 1ch): median=11.60 us  min=11.39 us  max=46.78 us  ratio=1.00x
Polars  large (10M rows, 160 MB, 2ch): first_export=245807.30 us (245.81 ms, includes in-place rechunk copy)
.
=== Fork Test Summary (check_pid=True) ===
parent_pid=22385 parent_conn_id=1
worker_outputs=[(22758, 22758, 1, 50), (22759, 22759, 1, 50), (22760, 22760, 1, 50), (22761, 22761, 1, 50)] worker_errors=[]
accepted_connections=5 records=201 got_all=True server_errors=[]
  ConnectionInfo(connection_id=1, frame_count=1, pids=[22385], saw_eof=false, closed=false, error=None)
  ConnectionInfo(connection_id=2, frame_count=50, pids=[22760], saw_eof=true, closed=true, error=None)
  ConnectionInfo(connection_id=3, frame_count=50, pids=[22759], saw_eof=true, closed=true, error=None)
  ConnectionInfo(connection_id=4, frame_count=50, pids=[22761], saw_eof=true, closed=true, error=None)
  ConnectionInfo(connection_id=5, frame_count=50, pids=[22758], saw_eof=true, closed=true, error=None)
[post-fork parent publish] arrived on original connection_id=1 (accepted_connections=5)
.
=== Fork Test Summary (check_pid=False) ===
parent_pid=22385 parent_conn_id=1
worker_outputs=[(22772, 22385, 0, 50), (22773, 22385, 0, 50), (22774, 22385, 0, 50), (22775, 22385, 0, 50)] worker_errors=[]
accepted_connections=1 records=201 got_all=True server_errors=[]
  ConnectionInfo(connection_id=1, frame_count=201, pids=[22385, 22772, 22773, 22774, 22775], saw_eof=false, closed=false, error=None)
x
=== GIL Benchmark (release_gil=True, delay_ms=0) ===
  250 MiB wall time:     0.4616 s (in-flight sum: 0.4614 s)
  Bytes written (wire):  262,148,230 bytes (250.00 MiB)
  Bytes written (IPC):   262,147,920 bytes (250.00 MiB)
  Baseline counter rate: 47,914,474 inc/s
  In-flight increments:  15,868,736
  In-flight rate:        34,391,439 inc/s (71.8% of baseline)
  Overall counter rate:  39,678,873 inc/s
  Per-call ms (min/med/max): 37.0 / 40.3 / 97.4 ms
.
=== GIL Benchmark (release_gil=False, delay_ms=0) ===
  250 MiB wall time:     0.4757 s (in-flight sum: 0.4756 s)
  Bytes written (wire):  262,148,230 bytes (250.00 MiB)
  Bytes written (IPC):   262,147,920 bytes (250.00 MiB)
  Baseline counter rate: 46,419,707 inc/s
  In-flight increments:  0
  In-flight rate:        0 inc/s (0.0% of baseline)
  Overall counter rate:  11,506,977 inc/s
  Per-call ms (min/med/max): 30.3 / 41.4 / 102.0 ms
.

=============================== warnings summary ===============================
tests/test_p3_python_ffi.py::test_multiprocessing_fork_safety
tests/test_p3_python_ffi.py::test_multiprocessing_fork_safety
tests/test_p3_python_ffi.py::test_multiprocessing_fork_safety
tests/test_p3_python_ffi.py::test_multiprocessing_fork_safety
tests/test_p3_python_ffi.py::test_multiprocessing_fork_safety_control_without_pid_check
tests/test_p3_python_ffi.py::test_multiprocessing_fork_safety_control_without_pid_check
tests/test_p3_python_ffi.py::test_multiprocessing_fork_safety_control_without_pid_check
tests/test_p3_python_ffi.py::test_multiprocessing_fork_safety_control_without_pid_check
  /opt/pyenv/versions/3.12.16/lib/python3.12/multiprocessing/popen_fork.py:66: DeprecationWarning: This process (pid=22385) is multi-threaded, use of fork() may lead to deadlocks in the child.
    self.pid = os.fork()

-- Docs: https://docs.pytest.org/en/stable/how-to/capture-warnings.html
=================== 6 passed, 1 xfailed, 8 warnings in 2.89s ===================
```

---

## Deviations from the Prompt & Reversible Assumptions

1. **`py.detach(...)` instead of `py.allow_threads(...)`**: In `pyo3 0.30.1`, `Python::allow_threads` no longer exists (removed in favor of `Python::detach`). We used `py.detach(|| ...)` throughout.
2. **`__arrow_c_stream__` (`PyRecordBatchReader`) support alongside `__arrow_c_array__` (`PyRecordBatch`)**: The prompt assumed `PyRecordBatch` (`__arrow_c_array__`) would cover both `pyarrow.RecordBatch` and `polars.DataFrame`. Empirically, `polars 2.2.0` `DataFrame` exposes only `__arrow_c_stream__`, not `__arrow_c_array__`. `RustPublisher.publish` dispatches `__arrow_c_array__` -> `PyRecordBatch` and `__arrow_c_stream__` -> `PyRecordBatchReader` and explicitly records `used_protocol` so nothing is hidden; a separate `extract_py_record_batch_strict` test helper proves strict `PyRecordBatch` rejects `polars.DataFrame`.
3. **`arrow_schema::Metadata` in `arrow-schema 60.2.0`**: `Schema::metadata()` returns `arrow_schema::Metadata` (not directly `HashMap<String, String>`), converted with `.into()` when returning schema metadata to Python.
4. **Rich `ReceivedRecord` & `ConnectionInfo` types**: Instead of bare `(pid, metadata, num_rows)` tuples, `drain_records()` returns `ReceivedRecord` objects exposing `connection_id`, `pid`, `metadata` (Python `bytes`), `num_rows`, `num_batches`, `wire_bytes`, `ipc_bytes`, `schema` (`PySchema` via `__arrow_c_schema__`), `schema_fields`, and `schema_metadata`, and `MockCollectorServer` exposes `accepted_connections()`, `connection_stats()`, `errors()`, `total_wire_bytes()`, `total_ipc_bytes()`, and `wait_for_records(...)` to support Manager Additions #1–#3 without polling hacks or unbounded waits.
5. **Frame magic (`b"TRN3"`) and frame-size caps**: Added a 4-byte magic prefix and `16 MiB` / `512 MiB` caps to the UDS framing header so that if concurrent processes interleave writes in the `check_pid=False` control test, the server immediately detects frame corruption instead of allocating gigabytes or hanging waiting for corrupted lengths.
6. **`MockCollectorServer` `owner_pid` guard on `Drop`/`close()`**: Forked children inherit Python references to `MockCollectorServer`. Guarding shutdown/unlink with `std::process::id() == self.owner_pid` prevents exiting child processes from unlinking the parent's Unix socket file on disk.
7. **Short `/tmp/p3_*` socket directory**: Used `tempfile.TemporaryDirectory(prefix="p3_", dir="/tmp")` instead of pytest's `tmp_path` so Unix socket paths stay well under macOS's 104-byte `sun_path` limit.
8. **Test-only switches & helpers**: Added `check_pid`, `release_gil`, `simulated_delay_ms`, `is_in_flight()`, `always_true()`, `last_publish_info()`, `inspect_arrow_input()`, and `extract_py_record_batch_strict()` solely for verification and negative controls.
9. **GIL test `simulated_delay_ms=0`**: Real 250 MiB Arrow IPC serialization + UDS write took ~0.46 s (~40 ms/call), so no artificial sleep was required to prove GIL release; `simulated_delay_ms` remains supported as an optional parameter.

---

## `unsafe` and Strict Product-Crate Audit

Checked against `BiscuitBin/transect`'s root `Cargo.toml` / `crates/transectpy/Cargo.toml` invariants:

1. **`unsafe` code in this crate: ZERO (`0` occurrences).**
   - `cargo clippy --locked --features pyo3/extension-module -- -F unsafe_code` passes with **0 errors**.
   - Buffer address inspection (`Buffer::as_ptr() as usize`), PyCapsule import (`pyo3-arrow`), GIL release (`py.detach`), PID tracking (`std::process::id()`), and closing an inherited `UnixStream` without `shutdown(2)` (`guard.stream = None`) all require **no `unsafe`** in our own crate.
   - **Where `unsafe` still lives (transitively):**
     - `pyo3` / `pyo3-ffi` / `pyo3-macros` (C-API FFI & proc-macro expansion internals, same as `crates/transectpy`).
     - `pyo3-arrow` + `arrow-array::ffi` / `arrow-array::ffi_stream` (C Data Interface `ArrowArray` / `ArrowSchema` / `ArrowArrayStream` raw pointer import/export and C `release` callbacks).
     - Note: if a future product crate wants to avoid `pyo3-arrow`'s heavy transitive graph (below) by calling `arrow-array::ffi` + `PyCapsule` directly, that crate **would** have to introduce audited `unsafe` blocks for `PyCapsule` pointer extraction.
2. **Duplicate crate versions (`cargo tree -d` / `cargo-deny` `multiple-versions`):**
   - `pyo3-arrow 0.21.0` + `arrow-* 60.2.0` + `pyo3 0.30.1` pull in **two major versions of `syn`**:
     - `syn v2.0.119` (via `zerocopy-derive 0.8.66` <- `zerocopy 0.8.66` <- `ahash` / `half` <- `arrow-*` / `numpy`)
     - `syn v3.0.10` (via `pyo3-macros 0.30.1`, `pyo3-macros-backend 0.30.1`, `thiserror-impl 2.0.21`)
   - A strict `cargo-deny` check forbidding multiple crate versions would fail on `syn` without an explicit skip entry.
3. **Transitive dependency footprint of `pyo3-arrow 0.21.0`:**
   - Even when only extracting `PyRecordBatch` / `PyRecordBatchReader` / `PySchema`, `pyo3-arrow 0.21.0` unconditionally depends on `numpy 0.30.0`, `ndarray 0.17.2`, `matrixmultiply`, `comfy-table`, `arrow-cast`, `arrow-ord`, `arrow-select`, `chrono`, `chrono-tz`, `half`, and `indexmap`. Under `transect` decision 0005, each direct dependency and its transitive footprint would require a decision note.
4. **Clippy / rustc strict-lint violations in prototype `src/lib.rs` (53 warnings under parent lint flags):**
   - `0` violations of `unsafe_code`, `unwrap_used`, `expect_used`, `panic`, or `integer_division_remainder_used`.
   - Violations present that a product crate would need to clean up:
     - `clippy::disallowed_types` (6): `std::collections::HashMap` (parent `clippy.toml` requires `BTreeMap` for deterministic iteration).
     - `clippy::indexing_slicing` (2): `&buf[filled..]` and `&header[0..4]` / `batches[0]` (replace with `.get(...)`).
     - `clippy::cast_possible_truncation` (4): `as u32`, `as u64`, `as usize` casts (replace with `TryFrom`).
     - `missing_docs` (19), `missing_debug_implementations` (2), and missing `#[non_exhaustive]` on public types.
     - `clippy::excessive_nesting` (11), `clippy::too_many_lines` (2), `clippy::needless_continue` (3), `clippy::needless_pass_by_value` (2), `clippy::used_underscore_binding` (1), `clippy::unused_self` (1).
5. **Architectural hazard for production `fork()` safety:**
   - `RustPublisher` guards its connection state with `std::sync::Mutex`. If a multi-threaded Python process calls `os.fork()` while another thread holds that mutex inside `publish()`, the forked child will inherit a permanently locked mutex and deadlock. A production client supporting `fork()` from multi-threaded processes needs either a lock-free / per-thread handle design, `pthread_atfork` coordination (which requires `unsafe` libc FFI), or documented restriction to single-threaded fork / `spawn`.

---

## What Could Not Be Tested Here

1. **macOS arm64 (Apple Silicon) build and test execution:** Built and measured only on `linux-x86_64-devbox`. macOS arm64 specifics—including smaller default `AF_UNIX` `SO_SNDBUF` (~8 KB, where `check_pid=False` may also trigger mid-frame write interleaving and server protocol errors), macOS `fork()` behaviour with `pyarrow` / `polars` loaded, and Apple Silicon timings—must be verified by the manager on macOS arm64.
2. **Free-threaded Python (`3.13t` / `3.14t` with `Py_GIL_DISABLED=1`):** Tested only on standard GIL-enabled CPython 3.12.16.
3. **Forking mid-publish from a multi-threaded parent:** Not tested (would intentionally deadlock `std::sync::Mutex` in the child; documented above as a production design constraint).
4. **Release-profile (`maturin develop --release`) performance:** All numbers were measured under the default `maturin develop` (`dev` profile) specified in the test method.
