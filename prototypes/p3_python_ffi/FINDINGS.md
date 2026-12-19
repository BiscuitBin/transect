# Prototype 3 Findings: Python Zero-Copy FFI (`pyo3-arrow`), GIL Release, and `fork()` Safety

## Measurement Environment & Resolved Versions

Labels: a number is **measured (remote Linux)** by the builder on the machine below unless it says otherwise; the manager's rerun on a second machine is in "Local macOS arm64 Results (manager)", where numbers are **measured (local macOS)**; a fact taken from source or documentation is marked **read**.

Every builder-measured number in this document was recorded on the following machine unless noted otherwise:

- **Host label:** `linux-x86_64-devbox` (remote KVM Linux container)
- **OS / Kernel:** `Linux devbox 6.18.65 #1-DevBox SMP PREEMPT_DYNAMIC x86_64 GNU/Linux` (glibc 2.39)
- **CPU:** `Intel(R) Xeon(R) Platinum 8581C CPU @ 2.10GHz`, 4 vCPUs (4 cores, 1 thread/core, 1 socket, KVM)
- **AF_UNIX socket buffers (`getsockopt`):** `SO_SNDBUF = 212,992 bytes`, `SO_RCVBUF = 212,992 bytes`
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

The manager's rerun on macOS arm64 reproduces every result below; its own table, under "Local macOS arm64 Results (manager)", splits the verdicts more finely (zero copy apart from O(1), and the Polars protocol apart from the Polars copy). The core architectural approach works cleanly, with concrete caveats on Polars' PyCapsule surface and multi-chunk behaviour, a mild size trend on fresh first-ever exports (cause not established), and the known multi-threaded `fork()` hazard:

| Sub-Hypothesis | Verdict | Summary |
| :--- | :--- | :--- |
| **1a. PyArrow `RecordBatch` zero-copy, O(1) via `__arrow_c_array__` (`PyRecordBatch`)** | **Held** *(zero-copy held; steady-state consistent with O(1); first export shows mild size trend, cause not established)* | Strict `PyRecordBatch` imports via `__arrow_c_array__`. All Rust buffer addresses (validity bitmap, data, string offsets/values) match Python `buffers()[i].address` bit-for-bit, including sliced batches (`offset=2`, where `arrow-rs` folds byte-aligned offsets into the buffer pointer and preserves bit offset on `NullBuffer`). Exact schema+field+schema metadata survives IPC (`equals(..., check_metadata=True)`), as do arbitrary binary message metadata bytes (empty, NUL-bearing, invalid UTF-8). Steady-state extraction is consistent with O(1) (`12.58 us` vs `12.32 us`, `0.98x`). Fresh first-ever export shows a mild size trend (`22.42 us` at 100 rows -> `93.43 us` at 10M rows / 160 MB, `4.17x` here, up to `~9x` over `100,000x` bytes across runs/platforms, cause not established — not strictly O(1)), while staying far below a 160 MB copy (`0.10%` of the measured `96,096.46 us` `bytearray.copy()` baseline; asserted `<= 10%`). |
| **1b. Polars `DataFrame` zero-copy, O(1) via `__arrow_c_array__` (`PyRecordBatch`)** | **Partly** (Protocol assumption **Failed**; single-chunk `__arrow_c_stream__` **Held** for first-export numerics & post-export strings/bools; multi-chunk **Failed**) | `polars.DataFrame` (Polars 2.2.0) **does NOT implement `__arrow_c_array__`**; it only implements `__arrow_c_stream__`. Strict `pyo3_arrow::PyRecordBatch` rejects `polars.DataFrame`. Via `PyRecordBatchReader` (`__arrow_c_stream__`): **(i)** for a fresh, never-exported single-chunk DataFrame, numeric columns (`Int64`, `Float64`) match Polars' pre-export native pointer (`Series._s.as_single_ptr()`, private Polars 2.2.0 API) on the **very first** Rust `publish()` export; `String` (`Utf8View`) and `Boolean` raise `InvalidOperationError` on `as_single_ptr()` and are proved zero-copy across already-exported Arrow views (`to_arrow(compat_level=newest)` and `from_stream`); **(ii)** steady-state extraction is consistent with O(1) (`13.09 us` vs `13.41 us`, `1.02x`), while fresh first-ever export shows a mild size trend (`37.58 us` at 100 rows -> `155.67 us` at 10M rows / 160 MB, `4.14x` here, up to `~10x` over `100,000x` bytes across runs/platforms, cause not established — not strictly O(1)), still well under `10%` of the measured 160 MB `memcpy` baseline (`0.16%` of `96,096.46 us`); **(iii)** Polars `pl.String` arrives as Arrow `Utf8View` (`string_view`), all fields arrive `nullable=True`, and schema/field metadata is `None`; **(iv)** multi-chunk DataFrames (`rechunk=False`) are **rechunked in place and copied** on first `__arrow_c_stream__` export (`312.23 ms` for 160 MB 2-chunk, mutating `n_chunks()` `2 -> 1`), becoming zero-copy on subsequent exports (verified while holding a live Arrow reference). |
| **2. `multiprocessing` `fork()` safety via `std::process::id()` tracking** | **Held** (with multi-threaded `fork()` caveat) | Tracking `std::process::id()` and dropping the inherited `UnixStream` without calling `shutdown(2)` yields exact FD isolation: 5 accepted connections (1 parent + 4 barrier-synchronized children), 1 PID per connection, exact 201+1 metadata set delivered in sequence order per child connection with `num_rows=1024` and `num_batches=1`, zero server errors, no EOF/shutdown on the parent's socket after children exit, and a post-pool parent publish succeeds on the original `connection_id=1`. With `check_pid=False`, the explicit control observes `accepted_connections=1` with 0 reconnects (Linux: all 5 PIDs multiplexed on conn 1; macOS: framing corruption on conn 1). **Caveat:** `MockCollectorServer` also required an `owner_pid` guard on `Drop`/`close()` so forked children do not unlink the socket path, and Python 3.12 warns that forking a multi-threaded process risks deadlocks (e.g., if another thread holds `RustPublisher`'s `std::sync::Mutex` at `fork()` time). |
| **3. GIL release during 250 MiB Arrow IPC serialization & socket I/O** | **Held** *(measured on a non-free-threaded build, CPython 3.12.16 `Py_GIL_DISABLED=None`, with one competing pure-Python thread)* | Releasing the GIL with `py.detach(...)` (PyO3 0.30.1; `py.allow_threads` was removed) over `2 x 125 MiB` (`250.00 MiB`, `delay_ms=0`) sustains **41.66M inc/s (`100.0%` of single-core baseline; `>= 15%` bound)** strictly while Rust `encode_and_send` is in flight, with a longest counter gap of **`0.49 ms`** (`0` gaps > 1 ms) — well under `50%` of both `min_encode` (`173.82 ms`, `0.3%`) and `min_write` (`223.92 ms`, `0.2%`), proving Python progresses inside **both** encode and write phases. Under the `release_gil=False` control, in-flight progress is **`0 inc/s` (`0.0%`)** and the counter stalls once per publish call for **`521.41 ms`** and **`646.47 ms`** (matching `encode + write` of `517.53 ms` and `642.85 ms`, well above the `80%` stall bound). |

---

## Detailed Measurements (Machine: `linux-x86_64-devbox`, 4 vCPUs, Xeon Platinum 8581C, Cargo `dev` profile)

### 1. Zero-Copy Interop, Slicing, and Extraction Timing

- **PyArrow `RecordBatch` (`__arrow_c_array__` via `PyRecordBatch`)**:
  - All column buffers matched Python `buffers()[i].address` identically on both strict `PyRecordBatch` and `RustPublisher.publish()` (`id`: `0x2a397200080 == 0x2a397200080`, plus `score` validity+values, `label` validity+offsets+values, `flag` values).
  - Decoded schema on `MockCollectorServer` satisfied `decoded.equals(pa_schema, check_metadata=True)` including field metadata (`id`: `{b"unit": b"row_id", b"encoding": b"plain"}`, `score`: `{b"unit": b"points"}`) and schema metadata (`{b"origin": b"pyarrow", b"schema_ver": b"3"}`).
  - Arbitrary binary message metadata (`b""`, `b"before\x00middle\x00after"`, `b"\x80\xff\xfe\x00\xc0\xaf\xed\xa0\x80"`) round-tripped byte-for-byte as Python `bytes`.
- **Sliced PyArrow `RecordBatch` (`offset=2, length=2`)**:
  - Python reported `offset=2` with base buffer addresses (`x`: `0x2a3972002c0`; `s`: validity `0x2a397200340`, offsets `0x2a397200300`, values `0x2a397200380`).
  - Rust (`arrow-rs` C Data Interface import) folded byte-aligned offsets directly into buffer pointers with zero copy: `ArrayData::offset() == 0`, `x` pointer `0x2a3972002d0` (`+16 B = 2 * 8 B`), `s` offsets pointer `0x2a397200308` (`+8 B = 2 * 4 B`), `s` values pointer `0x2a397200380` (unchanged), and `s` validity bitmap `0x2a397200340` with `NullBuffer::offset() == 2`.
- **Polars `DataFrame` (fresh single-chunk, passed directly — NOT `df.to_arrow()`, via `__arrow_c_stream__` / `PyRecordBatchReader`)**:
  - `hasattr(df, "__arrow_c_array__") == False`, `hasattr(df, "__arrow_c_stream__") == True`; strict `PyRecordBatch` rejects `polars.DataFrame`.
  - Pre-export native pointers captured via Polars 2.2.0 private API `Series._s.as_single_ptr()` BEFORE any Arrow export matched Rust's **first-export** `publish()` pointers identically (`id`: `0x7f5fed058d20 == 0x7f5fed058d20`; `score`: `0x7f5fed058d40 == 0x7f5fed058d40`).
  - `Series._s.as_single_ptr()` raises `InvalidOperationError` for `str` and `bool`, so `label` (`Utf8View`) and `flag` (`Boolean`) zero-copy equality is verified across post-export Arrow views (`to_arrow(compat_level=newest)` and `from_stream`), not against a pre-export private pointer.
  - Decoded schema satisfied `equals(expected_pl_schema, check_metadata=True)`: `[('id', 'Int64', True), ('score', 'Float64', True), ('label', 'Utf8View', True), ('flag', 'Boolean', True)]`, with `schema.metadata is None` (`{}`) and `field.metadata is None` on all fields.
  - Separate test `test_polars_default_to_arrow_copies_strings` verified empirically that default `df.to_arrow()` (oldest `compat_level`) converts `String` to `large_string` and allocates distinct offsets/values buffers on consecutive calls (`['0x7f5fed008020', '0x7f5fbfc10000', '0x7f5fbfc10030']` vs `['0x7f5fed008020', '0x7f5fd19ac030', '0x7f5fd19ac060']` while both tables are held alive), whereas `int64` retains the native pointer.
- **Polars `DataFrame` (multi-chunk, `pl.concat([df1, df2], rechunk=False)`)**:
  - 200k rows (`int64`, 2 chunks): pre-export native pointers `(0x7f5fed0d3f40, 0x7f5fd8c52940)` -> first `__arrow_c_stream__` export copied into new buffer `0x7f5fd1824100` (`1067.8 us`, mutating `n_chunks()` `2 -> 1`). Holding a live `pyarrow.RecordBatch` reference (`live_ref=0x7f5fd1824100`, matching `df_multi["id"]._s.as_single_ptr()`) across the second Rust import confirmed `second_export=0x7f5fd1824100` (`54.6 us`) without possibility of freed-address reuse.

#### Extraction Timing Evidence (`linux-x86_64-devbox`)

| Measurement | Protocol Used | 100 rows (1.6 KB) | 1M rows (16 MB) | 10M rows (160 MB) | 10M / 100 Ratio | % of 160 MB memcpy |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: |
| **Fresh first-ever export** — `pyarrow.RecordBatch` (med of 5/5/3 fresh) | `__arrow_c_array__` | `22.42 us` | `91.11 us` | `93.43 us` | `4.17x` | **`0.10%`** (`<= 10%` bound) |
| **Fresh first-ever export** — `polars.DataFrame` 1-chunk (med of 5/5/3 fresh) | `__arrow_c_stream__` | `37.58 us` | `97.18 us` | `155.67 us` | `4.14x` | **`0.16%`** (`<= 10%` bound) |
| **Steady-state** — `pyarrow.RecordBatch` (med of 30, after 5 warmups) | `__arrow_c_array__` | `12.58 us` | — | `12.32 us` | **`0.98x`** (`<= 5x` bound) | `0.01%` |
| **Steady-state** — `polars.DataFrame` 1-chunk (med of 30, after 5 warmups) | `__arrow_c_stream__` | `13.09 us` | — | `13.41 us` | **`1.02x`** (`<= 5x` bound) | `0.01%` |
| **Contrast:** `polars.DataFrame` 2-chunk 1st export (in-place rechunk copy) | `__arrow_c_stream__` | — | — | `312,232.30 us` (`312.23 ms`) | — | `324.9%` |
| **Contrast:** measured 160 MB `bytearray.copy()` baseline (med of 5) | Python memcpy | — | — | `96,096.46 us` (`96.10 ms`) | — | `100.0%` |

- **Steady-state extraction** is consistent with O(1): `0.98x` (PyArrow) and `1.02x` (single-chunk Polars) across a `100,000x` byte increase (`1.6 KB -> 160 MB`), asserted `<= 5x` and `< 1000 us`.
- **Fresh first-ever export** is **not** strictly O(1): it exhibits a mild size trend across `100,000x` more bytes (`~4x–8x` across Linux runs, and `~9x–10x` on macOS arm64 where 10M was `75.75–85.79 us` vs `8.38–8.42 us` at 100 rows; cause not established). Even with that mild trend, first export of 160 MB stays orders of magnitude below copying 160 MB (`0.10%–0.16%` of the measured `96.10 ms` `bytearray.copy()` baseline on Linux, asserted `<= 10%` of measured memcpy).

### 2. `multiprocessing` `fork()` Safety & Explicit Control

- **`check_pid=True` (enabled):**
  - 1 parent (`pid=34277`, `connection_id=1`) + 4 barrier-synchronized children (`pids=[34369, 34370, 34371, 34372]`, `connection_ids=[2, 3, 4, 5]`).
  - `accepted_connections = 5`, `records = 201`, `server_errors = []`.
  - Verified exact expected metadata set of all 201 messages (parent pre-fork + every `worker=i;seq=j;pid=p`), per-connection in-sequence arrival `seq=0..49` on each child's dedicated connection, and `num_rows == 1024`, `num_batches == 1` on every record.
  - Parent connection `connection_id=1` had `saw_eof=false, closed=false, error=None` after all 4 children exited, and received the post-pool parent publish (`parent-postfork;pid=34277`, `num_rows=1024`, `num_batches=1`) on original `connection_id=1` (`accepted_connections` stayed `5`, parent `reconnect_count == 0`).
- **`check_pid=False` (explicit control, no blanket `xfail`, bounded with `write_timeout_secs=1.5` and 6s deadline):**
  - **Linux (`linux-x86_64-devbox`, elapsed `0.05 s`):** `accepted_connections = 1`, all 4 children had `reconnect_count == 0` and `connected_pid == 34277`, and all 201 frames across all 5 PIDs arrived on `connection_id=1` (`pids=[34277, 34383, 34384, 34385, 34386]`, `server_errors=[]`). Measured `AF_UNIX SO_SNDBUF = 212,992 bytes` (~13x our ~16 KB frame), which is consistent with (inference) Linux accepting each 16 KB `write_all` atomically into the socket buffer without mid-frame interleaving.
  - **macOS arm64 (measured by the manager, see "Local macOS arm64 Results"):** `accepted_connections = 1` with interleaved writes causing server framing corruption (`invalid frame magic [1, 0, 0, 0]` at `7128e05`) and client write errors, in 3.0 s. The updated server calls `stream.shutdown(Shutdown::Both)` immediately on protocol error alongside the control's `write_timeout_secs=1.5` and 6s shared deadline so macOS completes quickly rather than timing out sequentially.

### 3. GIL Release Concurrency & GIL-Held Control

- **Environment scope:** Non-free-threaded `CPython 3.12.16` (`Py_GIL_DISABLED=None`, `_is_gil_enabled()=True`) with one competing pure-Python counter thread.
- **Workload:** `2 x 125 MiB` (`16,384,000` `int64` rows/batch) = `250.00 MiB` (`262,144,000` raw Arrow bytes), `simulated_delay_ms = 0`.
- **Bounds asserted:**
  1. `release_gil=True`: `in_flight_increments > 0`, `in_flight_rate / baseline_rate >= 0.15` (rate denominator is exact Rust `encode_ns + write_ns` sum; `in_flight` is cleared inside `py.detach` before GIL reacquisition), `max_gap_s < min_encode_s * 0.50`, AND `max_gap_s < min_write_s * 0.50`.
  2. `release_gil=False`: `in_flight_increments == 0`, `in_flight_rate == 0.0`, AND `len([g for g in gaps_over_1ms if g >= min(encode + write) * 0.80]) >= n_batches`.

| Mode (`linux-x86_64-devbox`, `2 x 125 MiB`, `delay_ms=0`) | Wall Time | Rust Encode ms/call | Rust Write ms/call | Wire / IPC Bytes | Baseline Rate | In-Flight Rate (% Baseline) | Overall Rate | Max Counter Gap (gaps > 1 ms) |
| :--- | ---: | :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `release_gil=True` (`py.detach`) | `0.9159 s` | `[173.82, 248.26]` (`422.08 ms`) | `[240.48, 223.92]` (`464.41 ms`) | `262,144,846` / `262,144,784` (`250.00 MiB`) | `41,652,998 inc/s` | **`41,658,658 inc/s` (`100.0%`)** | `41,664,620 inc/s` | **`0.49 ms`** (`[]`) |
| `release_gil=False` (control, GIL held) | `1.1890 s` | `[139.62, 123.8]` (`263.42 ms`) | `[377.91, 519.05]` (`896.97 ms`) | `262,144,846` / `262,144,784` (`250.00 MiB`) | `41,598,666 inc/s` | **`0 inc/s` (`0.0%`)** | `1,720,157 inc/s` | **`646.47 ms`** (`[521.41, 646.47]`) |

Under `release_gil=False`, the two observed counter stalls (`521.41 ms`, `646.47 ms`) match the two calls' `encode + write` sums (`139.62 + 377.91 = 517.53 ms`, `123.80 + 519.05 = 642.85 ms`) nearly 1-to-1, while under `release_gil=True` the longest gap (`0.49 ms`) is `< 0.3%` of either phase.

---

## Local macOS arm64 Results (manager)

Written by the manager (Claude Fable 5.2), who reran the builder's tests on a second machine and read the test code. Every number in this section is **measured (local macOS)** unless it says **read**. Numbers elsewhere in this document are **measured (remote Linux)** by the builder unless they say otherwise.

- **Machine:** Apple M5 Pro, 18 cores, macOS 26.4 (arm64). The machine was not idle: its 1-minute load average was 5.93 the one time it was sampled during these runs, so timings are noisy.
- **Interpreter:** CPython 3.13.13, standard GIL build (`Py_GIL_DISABLED=0`); the remote runs used CPython 3.12.16.
- **Versions:** the committed `uv.lock` and `Cargo.lock` (`uv sync --locked`, `maturin develop` with `locked = true`): the same `pyo3 0.30.1`, `pyo3-arrow 0.21.0`, `arrow-* 60.2.0`, `pyarrow 26.0.1`, `polars 2.2.0` as the remote runs. `dev` profile.
- **AF_UNIX socket buffers:** `SO_SNDBUF = SO_RCVBUF = 8,192` bytes (remote Linux: 212,992).
- **Result at `7128e05`** (the last commit that changes code; later commits change only `FINDINGS.md` and `REVIEW.md`): **9 passed**, in the quoted run below and in five further runs of the same commit.

### Verdicts, both machines

| Hypothesis | Verdict | Remote Linux (builder) | Local macOS (manager) |
| :--- | :--- | :--- | :--- |
| 1a. pyarrow `RecordBatch` crosses without a copy through `__arrow_c_array__` | **Held** | every buffer address equal | every buffer address equal, sliced batch included |
| 1a. ... in O(1) time | **Partly**: flat once warm; the first export of a fresh batch grows mildly with size, far below a copy | warm 12.58 -> 12.32 us (100 rows -> 160 MB); first export 22.42 -> 93.43 us (4.17x) | warm 6.92 -> 6.58 us; first export 12.50 -> 71.92 us (5.75x; 5.4x to 7.2x over six runs) |
| 1b. Polars `DataFrame` crosses through `__arrow_c_array__` | **Failed**: Polars 2.2.0 has no `__arrow_c_array__` on a DataFrame, and `PyRecordBatch` rejects it | asserted | asserted |
| 1b. ... crosses without a copy through `__arrow_c_stream__` | **Partly**: held for a single-chunk frame (numeric columns proved on the first export; string and boolean only against already-exported views); **failed** for a multi-chunk frame, which Polars rechunks and copies in place on first export | addresses equal; 2-chunk 160 MB first export 312.23 ms | addresses equal; 2-chunk 160 MB first export 38.54 ms |
| 2. An inherited publisher survives `fork()` by tracking the pid | **Held** for an idle parent publishing pyarrow batches | 5 connections, 201 + 1 frames, parent connection untouched | the same |
| 3. Encoding and writing release the GIL | **Held**, on a GIL build with one competing Python thread | counter at 100.0% of baseline in flight; longest gap 0.49 ms | counter at 90.9% to 101.2% of baseline in flight over six runs; longest gap 0.00 to 0.49 ms |

### What differed on macOS

Two test bounds failed here while passing remotely. Both were faults in a bound, not in a hypothesis, and both were replaced with stricter-in-kind checks (see `REVIEW.md`, R1 and R6).

1. **At `5d99269`: 5 passed, 1 xfailed, 1 failed.** The GIL-held control asserted that the counter's overall rate fell below 65% of its baseline; here it was 71% (70,374,588 against 98,881,157 inc/s). A probe outside the repository measured the stall directly over ten 25 MiB publishes: with the GIL held, ten gaps over 1 ms, one per call, median about 10 ms, 99 to 112 ms of 224 to 244 ms of publish wall time; with the GIL released, none or one. So the counter did stall, but for under half of the publish wall time. Why the rest of each call did not stall it was not established. The bound was replaced by the per-call stall and phase-duration assertions now in the tests.
2. **At `8a04873`: 8 passed, 1 failed.** The first-export timing test asserted that 10M rows took at most 10x as long as 100 rows; the manager had suggested that bound. Polars took 85.79 us against 8.38 us (10.24x). It was replaced by a bound against a measured copy of the same bytes.
3. **The fork control behaves differently, as the builder predicted.** With the pid check off, remote Linux delivers all 201 frames intact down the one inherited connection. Here, with an 8 KB socket buffer, the children's writes interleave: the server reports `invalid frame magic [1, 0, 0, 0]` after 2 records and shuts the connection, and all four workers fail with `Resource temporarily unavailable (os error 35)`. Both outcomes satisfy the control's assertions (one accepted connection, no child reconnected, and either several pids or a framing error on it). Before the fix the whole suite took 67.87 s here against 5 to 7 s now; the control's own share of that was not timed. The control now takes 3.0 s.

### Measurements

**Extraction time** (`extract_ns`, timed inside Rust around the capsule import only):

| Input | 100 rows (1.6 KB) | 1M rows (16 MB) | 10M rows (160 MB) |
| :--- | ---: | ---: | ---: |
| pyarrow, warm (median of 30) | 6.92 us | not measured | 6.58 us |
| Polars single chunk, warm (median of 30) | 6.52 us | not measured | 6.58 us |
| pyarrow, first export of a fresh batch (median of 5/5/3) | 12.50 us | 44.83 us | 71.92 us |
| Polars single chunk, first export of a fresh frame (median of 5/5/3) | 11.08 us | 83.29 us | 87.00 us |
| Polars two chunks, first export (rechunk and copy) | not measured | not measured | 38,543 us |
| `bytearray.copy()` of 160 MB (the test's copy baseline) | | | 3,186 us |

Over the six runs the first export of 160 MB took 41 to 72 us (pyarrow) and 56 to 87 us (Polars), which is 1.4% to 2.8% of that run's copy baseline (the test asserts at most 10%). The first export does grow with size (5x to 11x over 100,000x the bytes), so it is not strictly constant; the cause was not established. The copy baseline (2.5 to 3.2 ms for 160 MB) is fast for a copy of that size: the test copies a zero-filled `bytearray` that nothing has written to (`tests/test_p3_python_ffi.py:573`), which is probably cheaper than copying real data. That errs on the strict side: a slower, truer baseline would make the assertion easier to pass and these percentages smaller. The same run holds a second 160 MB copy to compare with, the two-chunk rechunk at 38.5 ms, of which a first export is about 0.2%.

A separate probe confirmed the Polars first-export result outside the test suite: for never-exported single-chunk frames of 100, 1M and 10M rows, the address Rust saw on the first export equalled `Series._s.as_single_ptr()` taken beforehand, in 33 to 101 us with no clear size trend. The first capsule import in that process took 7.9 ms (Polars); the first pyarrow import, later in the same process, took 0.8 ms. Both look like one-off costs, which the test absorbs with a throwaway call.

**GIL**, two publishes of 125 MiB each (250.00 MiB, 262,144,846 wire bytes), no simulated delay:

| Mode | Wall time | Rust encode per call | Rust write per call | Counter in flight | Counter gaps over 1 ms |
| :--- | ---: | :--- | :--- | ---: | :--- |
| GIL released (`py.detach`) | 0.2682 s | 21.88, 56.47 ms | 106.83, 56.66 ms | 86,849,333 inc/s (101.2% of 85,805,899) | none; longest gap 0.00 ms |
| GIL held (control) | 0.2091 s | 31.24, 33.94 ms | 64.90, 51.84 ms | 0 inc/s | 96.29, 85.95 ms (encode + write: 96.14, 85.78 ms) |

In five of the six local runs the publish took longer in wall time with the GIL released than with it held (0.27 to 0.35 s against 0.20 to 0.21 s), while the competing Python thread ran flat out; the remote run shows the opposite (0.92 s against 1.19 s). Two calls per run is too few to draw a conclusion, and the cause was not established.

### What the manager read in the code and did not test

- **Zero copy holds on the way in only.** `encode_framed_message` (`src/lib.rs:257`) writes the Arrow IPC stream into one `Vec` (`:271`) and then copies it into a second `Vec` for the frame (`:294`, `:300`), so each publish holds two further full copies of the batch in Rust memory before the write. That is a property of this mock sink, outside the hypothesis, but a design that wants zero copy end to end would have to write differently.
- **A lock taken before the GIL is released brings the stall back.** `publish` locks the publisher's `Mutex` with the GIL held (`src/lib.rs:1075`, to store test-only bookkeeping) before it detaches (`:1086`). If two Python threads share one publisher, the second would wait for that lock while holding the GIL for as long as the first is writing. The tests publish from one thread at a time, so this never happens in them.
- **The same `Mutex` is the fork hazard** already listed below: a fork while another thread is inside `publish()` leaves the child's copy locked for ever.
- **`unsafe`:** the prototype's own `src/lib.rs` contains none (searched). The builder's lint counts further down are the builder's measurement and were not rerun here.
- **`pyo3 0.30.1`** has `Python::detach` and no `Python::allow_threads` (read in the vendored source and its changelog, #5221), and **`pyo3-arrow 0.21.0`** lists `numpy` as a non-optional dependency (read in its `Cargo.toml`).

### Quoted test output (local macOS, commit `7128e05`)

Run in `prototypes/p3_python_ffi/` with `uv sync --locked --python 3.13 && source .venv/bin/activate && maturin develop && python -m pytest -s`. The long `worker_errors` line repeats the same `OSError` four times and is quoted in full. The only edit to the output is that the home directory in two paths is replaced by `<worktree>` and `<home>`.

```text
============================= test session starts ==============================
platform darwin -- Python 3.13.13, pytest-9.2.0, pluggy-1.7.0
rootdir: <worktree>/prototypes/p3_python_ffi
configfile: pyproject.toml
collected 9 items

tests/test_p3_python_ffi.py 
=== Prototype 3 Runtime Environment ===
Platform:        macOS-26.4-arm64-arm-64bit-Mach-O (arm64)
Python:          3.13.13 (main, May 10 2026, 19:20:37) [Clang 22.1.3 ]
Py_GIL_DISABLED: 0 (_is_gil_enabled=True)
pyarrow:         26.0.1
polars:          2.2.0
pytest:          9.2.0
AF_UNIX buffers: SO_SNDBUF=8192 bytes, SO_RCVBUF=8192 bytes
=====================================

[zero-copy pyarrow] protocol=__arrow_c_array__ id_addr=0x49da1a00080 rust_addr=0x49da1a00080 schema_eq_with_meta=True schema=[('id', 'Int64', False), ('score', 'Float64', True), ('label', 'Utf8', True), ('flag', 'Boolean', False)]
[zero-copy polars first-export] protocol=__arrow_c_stream__ native_id=0x10bab0d40 rust_id=0x10bab0d40 native_score=0x10bab0d60 rust_score=0x10bab0d60 schema_meta=None schema=[('id', 'Int64', True), ('score', 'Float64', True), ('label', 'Utf8View', True), ('flag', 'Boolean', True)]
[arbitrary metadata bytes] verified 3 payloads (empty, NUL-bearing, invalid UTF-8) byte-for-byte
.[sliced pyarrow offset=2] x: py_base=0x49da1a002c0 rust_ptr=0x49da1a002d0 (+16B, rust_offset=0); s: null_addr=0x49da1a00340 (bit_offset=2), offsets_ptr=0x49da1a00308 (+8B), values_ptr=0x49da1a00380
.[polars multi-chunk] before_ptrs=(0x10dc7ca00, 0x10dd5db00) -> first_export=0x110a37900 (rechunked/copied, 766.4 us) -> live_ref=0x110a37900 == second_export=0x110a37900 (zero-copy, 17.8 us)
.[polars default to_arrow] label_type=large_string t1_bufs=['0x10ba20020', '0x110008060', '0x110008090'] t2_bufs=['0x10ba20020', '0x110a10090', '0x110a100c0']
.
=== O(1) PyCapsule Extraction Timing ===
First-ever export of fresh, never-exported inputs (median of 5/5/3 fresh objects):
  PyArrow: 100=12.50 us | 1M=44.83 us | 10M=71.92 us (10M/100 ratio=5.75x)
  Polars:  100=11.08 us | 1M=83.29 us | 10M=87.00 us (10M/100 ratio=7.85x)
  Measured 160 MB bytearray.copy() baseline: median=3186.33 us (3.19 ms)
Steady-state extraction (30 runs, after 5 warmups):
  PyArrow small (100 rows, 1.6 KB):      median=6.92 us  min=6.62 us  max=20.62 us
  PyArrow large (10M rows, 160 MB):      median=6.58 us  min=6.29 us  max=6.96 us  ratio=0.95x
  Polars  small (100 rows, 1.6 KB):      median=6.52 us  min=6.25 us  max=61.17 us
  Polars  large (10M rows, 160 MB, 1ch): median=6.58 us  min=6.29 us  max=37.29 us  ratio=1.01x
  Polars  large (10M rows, 160 MB, 2ch): first_export=38543.33 us (38.54 ms, includes in-place rechunk copy)
.
=== Fork Test Summary (check_pid=True) ===
parent_pid=37936 parent_conn_id=1
worker_outputs=[(0, 38506, 38506, 1, 50), (1, 38508, 38508, 1, 50), (2, 38511, 38511, 1, 50), (3, 38512, 38512, 1, 50)]
accepted_connections=5 records=201 got_all=True server_errors=[]
  ConnectionInfo(connection_id=1, frame_count=1, pids=[37936], saw_eof=false, closed=false, error=None)
  ConnectionInfo(connection_id=2, frame_count=50, pids=[38506], saw_eof=true, closed=true, error=None)
  ConnectionInfo(connection_id=3, frame_count=50, pids=[38512], saw_eof=true, closed=true, error=None)
  ConnectionInfo(connection_id=4, frame_count=50, pids=[38508], saw_eof=true, closed=true, error=None)
  ConnectionInfo(connection_id=5, frame_count=50, pids=[38511], saw_eof=true, closed=true, error=None)
[post-fork parent publish] arrived on original connection_id=1 (accepted_connections=5)
.
=== Fork Control Summary (check_pid=False, elapsed=3.02s) ===
parent_pid=37936 parent_conn_id=1
worker_outputs=[] worker_errors=[OSError('Failed to write frame (16884 bytes): Resource temporarily unavailable (os error 35)'), OSError('Failed to write frame (16884 bytes): Resource temporarily unavailable (os error 35)'), OSError('Failed to write frame (16884 bytes): Resource temporarily unavailable (os error 35)'), OSError('Failed to write frame (16884 bytes): Resource temporarily unavailable (os error 35)')]
accepted_connections=1 records=2 server_errors=['conn 1: invalid frame magic [1, 0, 0, 0] (possible concurrent socket corruption)']
  ConnectionInfo(connection_id=1, frame_count=2, pids=[37936, 38516], saw_eof=false, closed=true, error=Some("conn 1: invalid frame magic [1, 0, 0, 0] (possible concurrent socket corruption)"))
.
=== GIL Benchmark (2x125 MiB, release_gil=True, delay_ms=0) ===
  Wall time:             0.2682 s
  Rust encode ms/call:   [21.88, 56.47] (sum=78.35 ms)
  Rust write  ms/call:   [106.83, 56.66] (sum=163.49 ms)
  Bytes written (wire):  262,144,846 bytes (250.00 MiB)
  Bytes written (IPC):   262,144,784 bytes (250.00 MiB)
  Baseline counter rate: 85,805,899 inc/s
  In-flight increments:  21,004,352
  In-flight rate:        86,849,333 inc/s (101.2% of baseline)
  Overall counter rate:  91,829,689 inc/s
  Max counter gap:       0.00 ms (gaps > 1 ms: [])
.
=== GIL Benchmark (2x125 MiB, release_gil=False, delay_ms=0) ===
  Wall time:             0.2091 s
  Rust encode ms/call:   [31.24, 33.94] (sum=65.19 ms)
  Rust write  ms/call:   [64.9, 51.84] (sum=116.74 ms)
  Bytes written (wire):  262,144,846 bytes (250.00 MiB)
  Bytes written (IPC):   262,144,784 bytes (250.00 MiB)
  Baseline counter rate: 91,502,325 inc/s
  In-flight increments:  0
  In-flight rate:        0 inc/s (0.0% of baseline)
  Overall counter rate:  28,182,464 inc/s
  Max counter gap:       96.29 ms (gaps > 1 ms: [96.29, 85.95])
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
  <home>/.local/share/uv/python/cpython-3.13.13-macos-aarch64-none/lib/python3.13/multiprocessing/popen_fork.py:67: DeprecationWarning: This process (pid=37936) is multi-threaded, use of fork() may lead to deadlocks in the child.
    self.pid = os.fork()

-- Docs: https://docs.pytest.org/en/stable/how-to/capture-warnings.html
======================== 9 passed, 8 warnings in 7.04s =========================
```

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
Resolved 9 packages in 3ms
Checked 9 packages in 0.12ms
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.04s
📦 Built wheel for CPython 3.12 to /tmp/.tmpr2Y7Jb/p3_python_ffi-0.1.0-cp312-cp312-linux_x86_64.whl
✏️ Setting installed package as editable
🛠 Installed p3-python-ffi-0.1.0
============================= test session starts ==============================
platform linux -- Python 3.12.16, pytest-9.2.0, pluggy-1.7.0
rootdir: /home/antigravity/BiscuitBin/transect/prototypes/p3_python_ffi
configfile: pyproject.toml
collected 9 items

tests/test_p3_python_ffi.py 
=== Prototype 3 Runtime Environment ===
Platform:        Linux-6.18.65-x86_64-with-glibc2.39 (x86_64)
Python:          3.12.16 (main, Nov 17 2026, 23:02:19) [GCC 13.3.0]
Py_GIL_DISABLED: None (_is_gil_enabled=True)
pyarrow:         26.0.1
polars:          2.2.0
pytest:          9.2.0
AF_UNIX buffers: SO_SNDBUF=212992 bytes, SO_RCVBUF=212992 bytes
=====================================

[zero-copy pyarrow] protocol=__arrow_c_array__ id_addr=0x2a397200080 rust_addr=0x2a397200080 schema_eq_with_meta=True schema=[('id', 'Int64', False), ('score', 'Float64', True), ('label', 'Utf8', True), ('flag', 'Boolean', False)]
[zero-copy polars first-export] protocol=__arrow_c_stream__ native_id=0x7f5fed058d20 rust_id=0x7f5fed058d20 native_score=0x7f5fed058d40 rust_score=0x7f5fed058d40 schema_meta=None schema=[('id', 'Int64', True), ('score', 'Float64', True), ('label', 'Utf8View', True), ('flag', 'Boolean', True)]
[arbitrary metadata bytes] verified 3 payloads (empty, NUL-bearing, invalid UTF-8) byte-for-byte
.[sliced pyarrow offset=2] x: py_base=0x2a3972002c0 rust_ptr=0x2a3972002d0 (+16B, rust_offset=0); s: null_addr=0x2a397200340 (bit_offset=2), offsets_ptr=0x2a397200308 (+8B), values_ptr=0x2a397200380
.[polars multi-chunk] before_ptrs=(0x7f5fed0d3f40, 0x7f5fd8c52940) -> first_export=0x7f5fd1824100 (rechunked/copied, 1067.8 us) -> live_ref=0x7f5fd1824100 == second_export=0x7f5fd1824100 (zero-copy, 54.6 us)
.[polars default to_arrow] label_type=large_string t1_bufs=['0x7f5fed008020', '0x7f5fbfc10000', '0x7f5fbfc10030'] t2_bufs=['0x7f5fed008020', '0x7f5fd19ac030', '0x7f5fd19ac060']
.
=== O(1) PyCapsule Extraction Timing ===
First-ever export of fresh, never-exported inputs (median of 5/5/3 fresh objects):
  PyArrow: 100=22.42 us | 1M=91.11 us | 10M=93.43 us (10M/100 ratio=4.17x)
  Polars:  100=37.58 us | 1M=97.18 us | 10M=155.67 us (10M/100 ratio=4.14x)
  Measured 160 MB bytearray.copy() baseline: median=96096.46 us (96.10 ms)
Steady-state extraction (30 runs, after 5 warmups):
  PyArrow small (100 rows, 1.6 KB):      median=12.58 us  min=12.23 us  max=554.12 us
  PyArrow large (10M rows, 160 MB):      median=12.32 us  min=12.18 us  max=45.39 us  ratio=0.98x
  Polars  small (100 rows, 1.6 KB):      median=13.09 us  min=12.78 us  max=29.61 us
  Polars  large (10M rows, 160 MB, 1ch): median=13.41 us  min=12.87 us  max=55.97 us  ratio=1.02x
  Polars  large (10M rows, 160 MB, 2ch): first_export=312232.30 us (312.23 ms, includes in-place rechunk copy)
.
=== Fork Test Summary (check_pid=True) ===
parent_pid=34277 parent_conn_id=1
worker_outputs=[(0, 34369, 34369, 1, 50), (1, 34370, 34370, 1, 50), (2, 34371, 34371, 1, 50), (3, 34372, 34372, 1, 50)]
accepted_connections=5 records=201 got_all=True server_errors=[]
  ConnectionInfo(connection_id=1, frame_count=1, pids=[34277], saw_eof=false, closed=false, error=None)
  ConnectionInfo(connection_id=2, frame_count=50, pids=[34371], saw_eof=true, closed=true, error=None)
  ConnectionInfo(connection_id=3, frame_count=50, pids=[34372], saw_eof=true, closed=true, error=None)
  ConnectionInfo(connection_id=4, frame_count=50, pids=[34369], saw_eof=true, closed=true, error=None)
  ConnectionInfo(connection_id=5, frame_count=50, pids=[34370], saw_eof=true, closed=true, error=None)
[post-fork parent publish] arrived on original connection_id=1 (accepted_connections=5)
.
=== Fork Control Summary (check_pid=False, elapsed=0.05s) ===
parent_pid=34277 parent_conn_id=1
worker_outputs=[(0, 34383, 34277, 0, 50), (1, 34384, 34277, 0, 50), (2, 34385, 34277, 0, 50), (3, 34386, 34277, 0, 50)] worker_errors=[]
accepted_connections=1 records=201 server_errors=[]
  ConnectionInfo(connection_id=1, frame_count=201, pids=[34277, 34383, 34384, 34385, 34386], saw_eof=false, closed=false, error=None)
.
=== GIL Benchmark (2x125 MiB, release_gil=True, delay_ms=0) ===
  Wall time:             0.9159 s
  Rust encode ms/call:   [173.82, 248.26] (sum=422.08 ms)
  Rust write  ms/call:   [240.48, 223.92] (sum=464.41 ms)
  Bytes written (wire):  262,144,846 bytes (250.00 MiB)
  Bytes written (IPC):   262,144,784 bytes (250.00 MiB)
  Baseline counter rate: 41,652,998 inc/s
  In-flight increments:  36,929,984
  In-flight rate:        41,658,658 inc/s (100.0% of baseline)
  Overall counter rate:  41,664,620 inc/s
  Max counter gap:       0.49 ms (gaps > 1 ms: [])
.
=== GIL Benchmark (2x125 MiB, release_gil=False, delay_ms=0) ===
  Wall time:             1.1890 s
  Rust encode ms/call:   [139.62, 123.8] (sum=263.42 ms)
  Rust write  ms/call:   [377.91, 519.05] (sum=896.97 ms)
  Bytes written (wire):  262,144,846 bytes (250.00 MiB)
  Bytes written (IPC):   262,144,784 bytes (250.00 MiB)
  Baseline counter rate: 41,598,666 inc/s
  In-flight increments:  0
  In-flight rate:        0 inc/s (0.0% of baseline)
  Overall counter rate:  1,720,157 inc/s
  Max counter gap:       646.47 ms (gaps > 1 ms: [521.41, 646.47])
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
  /opt/pyenv/versions/3.12.16/lib/python3.12/multiprocessing/popen_fork.py:66: DeprecationWarning: This process (pid=34277) is multi-threaded, use of fork() may lead to deadlocks in the child.
    self.pid = os.fork()

-- Docs: https://docs.pytest.org/en/stable/how-to/capture-warnings.html
======================== 9 passed, 8 warnings in 6.44s =========================
```

---

## Deviations from the Prompt & Reversible Assumptions

1. **`py.detach(...)` instead of `py.allow_threads(...)`**: In `pyo3 0.30.1`, `Python::allow_threads` was removed in favour of `Python::detach`.
2. **`__arrow_c_stream__` (`PyRecordBatchReader`) support alongside `__arrow_c_array__` (`PyRecordBatch`)**: `polars 2.2.0` `DataFrame` exposes only `__arrow_c_stream__`, not `__arrow_c_array__`. `RustPublisher.publish` dispatches `__arrow_c_array__` -> `PyRecordBatch` and `__arrow_c_stream__` -> `PyRecordBatchReader` while recording `used_protocol` transparently; `extract_py_record_batch_strict` proves strict `PyRecordBatch` rejects `polars.DataFrame`.
3. **`arrow_schema::Metadata` in `arrow-schema 60.2.0`**: `Schema::metadata()` returns `arrow_schema::Metadata`, converted with `.into()` for Python dict access.
4. **Rich `ReceivedRecord` & `ConnectionInfo` types**: Instead of bare `(pid, metadata, num_rows)` tuples, `drain_records()` returns `ReceivedRecord` objects exposing `connection_id`, `pid`, `metadata` (Python `bytes`), `num_rows`, `num_batches`, `wire_bytes`, `ipc_bytes`, `schema` (`PySchema` via `__arrow_c_schema__`), `schema_fields`, and `schema_metadata`, and `MockCollectorServer` exposes `accepted_connections()`, `connection_stats()`, `errors()`, `total_wire_bytes()`, `total_ipc_bytes()`, and `wait_for_records(...)`.
5. **Frame magic (`b"TRN3"`), caps, and server read/shutdown behaviour**: Added a 4-byte magic prefix, `16 MiB` / `512 MiB` frame-size caps, and immediate `stream.shutdown(Shutdown::Both)` on protocol error so corrupted streams in the `check_pid=False` control fail fast instead of allocating gigabytes or stalling writers. Note on server read deadlines: `read_exact_pollable` starts `FRAME_READ_DEADLINE` (30 s) only after the first byte of a read arrives (so an idle connection waiting at byte 0 of a frame or payload does not trigger a read timeout by itself; `server.close()` terminates all server threads via the `shutdown` atomic flag checked every 50 ms).
6. **`MockCollectorServer` `owner_pid` guard on `Drop`/`close()`**: Forked children inherit Python references to `MockCollectorServer`. Guarding shutdown/unlink with `std::process::id() == self.owner_pid` prevents exiting child processes from unlinking the parent's Unix socket path.
7. **Short `/tmp/p3_*` socket directory**: Used `tempfile.TemporaryDirectory(prefix="p3_", dir="/tmp")` instead of pytest's `tmp_path` to stay under macOS's 104-byte `sun_path` limit.
8. **Private Polars API for pre-export pointers**: Used `Series._s.as_single_ptr()` (private Polars 2.2.0 API, available for numeric series only) to obtain backing buffer addresses before any Arrow export.
9. **Test-only switches & helpers**: Added `check_pid`, `release_gil`, `simulated_delay_ms`, `write_timeout_secs`, `is_in_flight()` (cleared inside `py.detach` before GIL reacquisition), `always_true()`, `last_publish_info()` (including per-publish `encode_ns`, `write_ns`, `wire_bytes`, `ipc_bytes`, and `null_buffer_offset`), `inspect_arrow_input()`, and `extract_py_record_batch_strict()`.
10. **GIL test payload shape (`2 x 125 MiB`, `simulated_delay_ms=0`)**: Still 250.00 MiB total, sized in two 125 MiB calls so both the encode phase and the write phase individually dwarf CPython's 5 ms GIL switch interval without requiring artificial sleep.

---

## `unsafe` and Strict Product-Crate Audit

Checked against `BiscuitBin/transect`'s root `Cargo.toml` / `crates/transectpy/Cargo.toml` invariants:

1. **`unsafe` code in this crate: ZERO (`0` occurrences).**
   - `cargo clippy --locked --features pyo3/extension-module -- -F unsafe_code` passes with **0 errors**.
   - Buffer address inspection (`Buffer::as_ptr() as usize`), PyCapsule import (`pyo3-arrow`), GIL release (`py.detach`), PID tracking (`std::process::id()`), and closing an inherited `UnixStream` without `shutdown(2)` (`guard.stream = None`) require **no `unsafe`** in our own crate.
   - **Where `unsafe` still lives (transitively):**
     - `pyo3` / `pyo3-ffi` / `pyo3-macros` (C-API FFI & proc-macro expansion internals, same as `crates/transectpy`).
     - `pyo3-arrow` + `arrow-array::ffi` / `arrow-array::ffi_stream` (C Data Interface raw pointer import/export and C `release` callbacks).
     - Note: avoiding `pyo3-arrow`'s transitive footprint by importing PyCapsules directly with `arrow-array::ffi` + `pyo3` would introduce audited `unsafe` blocks in the binding crate.
2. **Duplicate crate versions (`cargo tree -d` / `cargo-deny` `multiple-versions`):**
   - `pyo3-arrow 0.21.0` + `arrow-* 60.2.0` + `pyo3 0.30.1` pull in **two major versions of `syn`**: `syn v2.0.119` (via `zerocopy-derive 0.8.66` <- `zerocopy` <- `ahash` / `half` <- `arrow-*` / `numpy`) and `syn v3.0.10` (via `pyo3-macros 0.30.1`, `pyo3-macros-backend 0.30.1`, `thiserror-impl 2.0.21`).
3. **Transitive dependency footprint of `pyo3-arrow 0.21.0`:**
   - Unconditionally depends on `numpy 0.30.0`, `ndarray 0.17.2`, `matrixmultiply`, `comfy-table`, `arrow-cast`, `arrow-ord`, `arrow-select`, `chrono`, `chrono-tz`, `half`, and `indexmap`, even when only importing `PyRecordBatch` / `PyRecordBatchReader` / `PySchema`.
4. **Clippy / rustc strict-lint violations in prototype `src/lib.rs` (55 warnings under parent lint flags):**
   - `0` violations of `unsafe_code`, `unwrap_used`, `expect_used`, `panic`, or `integer_division_remainder_used`.
   - Violations present that a product crate would clean up: `missing_docs` (19), `clippy::excessive_nesting` (11), `clippy::disallowed_types` (6 — `HashMap` instead of `BTreeMap`), `clippy::cast_possible_truncation` (6), `clippy::needless_continue` (3), `clippy::indexing_slicing` (2), `clippy::too_many_lines` (2), `clippy::needless_pass_by_value` (2), `missing_debug_implementations` (2), `clippy::redundant_closure_for_method_calls` (1), `clippy::unused_self` (1), plus `#[non_exhaustive]` on public types.
5. **Architectural hazard for production `fork()` safety:**
   - `RustPublisher` guards its connection state with `std::sync::Mutex`. If a multi-threaded Python process calls `os.fork()` while another thread holds that mutex inside `publish()`, the child inherits a permanently locked mutex and deadlocks. Supporting multi-threaded `fork()` in production would require lock-free / per-thread handles, `pthread_atfork` coordination (requiring `unsafe` libc FFI), or restricting callers to single-threaded `fork()` / `spawn`.

---

## What Could Not Be Tested Here

1. **Polars export inside a forked child after Polars' Rayon thread pool has started:** Fork tests published `pyarrow.RecordBatch` inside children; calling Polars export/compute inside a forked child after Rayon initialization was not tested and carries known fork-with-threadpool deadlock risks.
2. **A forked child dropping or closing the inherited `RustPublisher` before its first publish:** Every child in the fork test called `publish()` (triggering PID-mismatch reconnect) before exiting; a child that drops or explicitly calls `close()` on the inherited publisher without ever calling `publish()` was not exercised by a dedicated test (code guards `close()` on `pid == connected_pid` and omits `shutdown()` in `Drop`, but remains untested empirically).
3. **Nested and dictionary-encoded Arrow arrays:** Only flat primitive, boolean, string (`Utf8`), and string view (`Utf8View`) columns were tested.
4. **An exporter whose last Python reference is dropped while detached Rust work is running:** In the tests, the Python caller holds a reference to the batch throughout `publish()` (and Rust holds the C Data Interface `ArrowArray` ownership until `drop(extracted)` after `py.detach`); an exporter whose Python-side refcount hits 0 concurrently from another thread while `py.detach` is running (especially one whose C `release` callback re-acquires the GIL) was not tested.
5. **Forking while another thread in the parent is inside `publish()`:** Not tested (would deadlock `RustPublisher`'s `std::sync::Mutex` in the child; documented above as a production design constraint).
6. **Free-threaded Python (`3.13t` / `3.14t` with `Py_GIL_DISABLED=1`):** Tested only on standard GIL-enabled CPython 3.12.16.
7. **Release-profile (`maturin develop --release`) performance:** All numbers were measured under default `maturin develop` (`dev` profile).
