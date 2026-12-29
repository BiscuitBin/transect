# Experiment Plan

This plan covers cards `k06`, `k09`, and `k10` under `RULES.md`. It is committed and pushed before any experiment code is built or run. Any changes made after seeing data will be recorded under **Changes after seeing data** in `RESULTS.md`.

## Shared harness and logging

All experiment runs are executed through a single wrapper script `./run_logged.sh <log-path> <command...>`, saving complete, unedited stdout and stderr to `logs/<card>/<run-name>.log`. Every log begins with:

- `command`
- `commit` (`git rev-parse HEAD` and working tree status)
- `datetime` (UTC ISO-8601 and local time)
- `os_kernel` (`uname -a`)
- `cpu_model`
- `cores`
- `memory`
- `load_average_start`
- `rustc_version` (`rustc --version`)

and ends with:

- `exit_code`
- `load_average_end`

All experiments run sequentially (one measurement at a time, no background builds or concurrent load). Each card lives in its own crate (`k06/`, `k09/`, `k10/`) with its own `[workspace]` table and committed `Cargo.lock`. All three cards are designed to build and run on both remote Linux (`x86_64`) and macOS (Apple Silicon, `aarch64-apple-darwin`), invoked via `./k06/run.sh`, `./k09/run.sh`, and `./k10/run.sh` (listed in `MAC.md`).

---

## Card k06: Two ways of moving Arrow batches over a Unix socket

### Experimental design

- **Crate & versions:** `k06/` (standalone `[workspace]`), Rust 1.99.1 (`--release`), `arrow-array = "=60.2.0"`, `arrow-buffer = "=60.2.0"`, `arrow-ipc = "=60.2.0"`, `arrow-schema = "=60.2.0"`, `libc`.
- **Two processes:** A coordinator driver spawns two separate OS processes (the same compiled binary invoked with `--role consumer` and `--role producer`) connected via a Unix `SOCK_STREAM` socket in a temporary directory.
- **Batch schema & data:** Two non-null columns: `Int64` and `Float64`, populated with deterministic non-trivial values (e.g., `i as i64 * 17 - 3` and `(i as f64) * 1.25 + 0.5`).
  - Small batch: `4,096` rows = `65,536` bytes (`64 KiB`) of column data. `16,384` counted batches = `1,073,741,824` bytes (`1 GiB` = `1,073.741824 MB` at `10^6` bytes/MB).
  - Large batch: `65,536` rows = `1,048,576` bytes (`1 MiB`) of column data. `1,024` counted batches = `1,073,741,824` bytes (`1 GiB`).
  - One uncounted warm-up batch precedes every measurement.
- **Encoding:** The producer prebuilds the `RecordBatch` once before the timed window, and for every send encodes it anew into an Arrow IPC stream (`arrow_ipc::writer::StreamWriter` configured via `IpcWriteOptions` with 64-byte alignment) into a reused `Vec<u8>` buffer (cleared each batch; identical encode step for both transports).
- **Stream transport:**
  - Producer writes an 8-byte little-endian `u64` frame length followed by all encoded bytes to the `SOCK_STREAM` Unix socket.
  - Consumer reads the 8-byte length, allocates a fresh 64-byte-aligned buffer of exact frame length (using `std::alloc::alloc` with 64-byte alignment wrapped in `arrow_buffer::Buffer::from_custom_allocation`, avoiding redundant pre-zeroing since `read_exact` initializes every byte before exposure), reads all frame bytes into it, and decodes in place with `arrow_ipc::reader::StreamDecoder::new().with_require_alignment(true)`.
- **Descriptor transport:**
  - For each batch, the producer creates a fresh shared-memory object: `memfd_create("k06", MFD_CLOEXEC)` on Linux; POSIX `shm_open` with a short unique name (`/k06_<pid>_<seq>`, `O_CREAT | O_EXCL | O_RDWR`, mode `0600`) immediately followed by `shm_unlink` on macOS.
  - The producer sizes the object (`ftruncate`), copies the encoded bytes into it (`write_all` on Linux `memfd`; `mmap(PROT_READ | PROT_WRITE, MAP_SHARED)` + `copy_nonoverlapping` + `munmap` on macOS, since Darwin `shm_open` descriptors do not support `write(2)`), sends the 8-byte frame length plus the file descriptor via `sendmsg` (`SCM_RIGHTS`), and immediately closes its own fd.
  - The consumer receives the 8-byte header and fd via `recvmsg` (`SCM_RIGHTS`), checks `MSG_CTRUNC == 0`, maps it read-only (`mmap(PROT_READ, MAP_SHARED)`), immediately closes the fd, wraps the mapping in a `Buffer` whose custom deallocator calls `munmap` on drop, decodes in place with `StreamDecoder::new().with_require_alignment(true)`, reads values, and drops the `RecordBatch` (triggering `munmap`).
- **Two reading modes:**
  - `stride` ("touch one row in every 4 KiB of column data"): row stride = `256` rows (`256 * 16 bytes = 4,096 bytes` of combined column data, which also touches every 4 KiB page of both columns).
  - `full` ("read every value"): iterate every row `0..num_rows` of both columns.
  - Both modes accumulate a deterministic `u64` checksum over `i64` values and `f64::to_bits()`, passed through `std::hint::black_box`, and verified against the analytically expected checksum at the end of every measurement.
- **Timing boundary:** After connecting and configuring/reading socket buffers, the producer sends 1 warm-up batch. The consumer decodes, reads, and drops the warm-up batch. The consumer then records `t0 = Instant::now()` and sends a 1-byte `"G"` start token back over the full-duplex Unix stream socket. The producer sends all `N` counted batches with no pauses. The consumer receives, decodes, reads, and drops all `N` counted batches, then records `t1 = Instant::now()`. Throughput is `1_073_741_824.0 / (elapsed_secs * 1_000_000.0)` MB/s.
- **Socket buffer settings (`SO_SNDBUF` and `SO_RCVBUF` on both ends, read back via `getsockopt`):**
  - **Part A:** Stream asks for `4 MiB` (`4,194,304` B); Descriptor asks for `32 KiB` (`32,768` B).
  - **Part B:** Both ask for `32 KiB` (`32,768` B).
  - **Part C:** Stream left at system default (no `setsockopt` call; still read back `getsockopt`).
  - If `setsockopt` returns an error on a platform (e.g. kernel cap), the error is logged verbatim and `getsockopt` is still read back.

### Decision criteria

- For each part (A, B, C) and each of the 4 cells (`{64 KiB, 1 MiB} x {stride, full}`), report all per-run throughputs in MB/s, medians, min/max, granted buffer sizes, and count of cells at or above `1,000 MB/s`.
- For Parts A and B, pair each run's Stream and Descriptor measurement for the same `(batch_size, read_mode)` cell (`4 cells x 5 runs = 20 pairs` per part) and count wins per transport:
  - Stream faster if Stream wins the majority of like-for-like pairs (and check consistency per cell).
  - Descriptor faster if Descriptor wins the majority of like-for-like pairs.
  - "It depends" if the winner flips by batch size, read mode, or socket buffer size (e.g., Stream wins at 64 KiB or 4 MiB buffer while Descriptor wins at 1 MiB or 32 KiB buffer).
  - "No clear winner / inconclusive" if differences are within run-to-run noise and wins split near 50/50 within cells.

### Controls

1. **In-place decode control (negative vs positive):**
   - *Verified in-place (must be inside):* On both Stream and Descriptor, verify that decoded `Int64` and `Float64` column buffer pointers lie strictly within `[buf_start, buf_end)` of the consumer's aligned buffer / `mmap` region, and verify that `munmap` count equals total batches received (warmup + counted).
   - *Positive control for copy detection (must be outside):* Decode the same IPC frame via `arrow_ipc::reader::StreamReader` (which copies into heap buffers) and confirm the resulting column buffer pointers lie strictly *outside* the source buffer range.
2. **Checksum integrity control:**
   - *Negative control (must fail):* Flip one bit in one row on a small verification run and confirm the checksum check detects the corruption and rejects it.
   - *Positive control (must pass):* Verify unmodified runs match the analytically precomputed checksum in both `stride` and `full` modes.
3. **Throughput sensitivity control:**
   - *Slow control (effect present):* Add a deliberate `2 ms` sleep per `1 MiB` batch over 64 batches (`64 MiB`), which must yield throughput `< 500 MB/s` (expected `~450–500 MB/s`), proving the timer accurately measures slowdown.
   - *Fast reference (ceiling):* Measure in-process IPC encode + decode + read of `1 GiB` without any socket/shm IPC to establish the compute ceiling on the host.
4. **Socket buffer option control:**
   - Verify on a test socket pair that requesting `32 KiB` vs `4 MiB` produces distinct `getsockopt` granted values.

### Repetitions and ordering

- **5 runs** of each part (A, B, C).
- In Parts A and B: `5 runs x 4 cells x 2 transports = 40` 1-GiB transfers per part (`20` like-for-like pairs per part). Transports strictly alternate and their starting order flips across runs and cells (e.g., run `r`, cell `c`: `(r + c) % 2 == 0` runs Stream then Descriptor; `(r + c) % 2 == 1` runs Descriptor then Stream).
- In Part C: `5 runs x 4 cells = 20` 1-GiB transfers (Stream at default socket buffers).

### Doubt-your-result checks

- Compare Linux producer `write_all` vs `mmap+memcpy+munmap` into `memfd` on a side check to see if the producer copy path affects Descriptor throughput.
- Check whether pre-zeroing the consumer's Stream receive buffer (`MutableBuffer::from_len_zeroed`) changes Stream throughput relative to uninitialized `alloc`.
- Check whether CPU load average spikes or thermal throttling occurred across runs.

---

## Card k09: Decoding an Arrow batch out of an iceoryx2 sample

### Experimental design

- **Crate & versions:** `k09/` (standalone `[workspace]`), Rust 1.99.1 (`--release`), `iceoryx2 = "=0.10.1"`, `arrow-array = "=60.2.0"`, `arrow-buffer = "=60.2.0"`, `arrow-ipc = "=60.2.0"`, `arrow-schema = "=60.2.0"`, `bytes = "=1.12.2"`.
- **Service & payload:**
  - `ipc_threadsafe::Service`, publish-subscribe with dynamic slice payload `[u8]` and user header `#[repr(C)] #[derive(Debug, Clone, Copy, ZeroCopySend)] struct UserHeader { a: u32, b: u32, c: u32, d: u32 }`.
  - Isolated per-run `iceoryx2` `Config` with `global.root_path` set to a fresh temporary directory removed on exit (so runs never collide and clean up completely on Linux and macOS).
  - Batch: `32,768` rows of non-null `Int64`, `Float64`, and `Utf8` (`format!("row_{i:016}")`, 20-byte ASCII strings distinct on every row).
  - Payload layout: `13` bytes of metadata, then padding bytes sufficient to align the Arrow IPC stream start to 64 bytes (computed from payload alignment; if payload start is already 64-byte aligned, `51` bytes of padding -> offset `64`; if payload start has non-zero remainder mod 64, dynamically pad so `(payload_addr + 13 + pad) % 64 == 0` — we will inspect Part B's remainders and store the pad length in the metadata/user header!).
  - Zero-`unsafe` buffer construction: wrap `Sample<ipc_threadsafe::Service, [u8], UserHeader>` in a newtype implementing `AsRef<[u8]>`, build `bytes::Bytes::from_owner(...)`, slice to the IPC stream range with `Bytes::slice(start..end)`, convert into `arrow_buffer::Buffer::from(bytes)` (verified zero-`unsafe` in our crate for buffer/decode code), and decode via `arrow_ipc::reader::StreamDecoder::new().with_require_alignment(true)`.
- **Part A (allocations & buffer locations):**
  - Install a `#[global_allocator]` counting wrapper around `std::alloc::System` using atomic counters gated by a thread-local flag enabled ONLY for the decode window (from holding the received `Sample` to holding the decoded `RecordBatch`).
  - Record: allocation call count (`alloc` + `realloc`), total bytes requested (`alloc` + `realloc` growth), `dealloc` count and bytes, net live bytes, Arrow IPC stream length, and whether every buffer of every column (`Int64` values, `Float64` values, `Utf8` offsets, `Utf8` values, plus any null buffers) lies inside `[sample_payload_start, sample_payload_end)`.
  - Verify decoded batch row count, schema, and values match the original batch exactly.
- **Part B (slot payload start addresses mod 64):**
  - Run with two maximum payload sizes: `4,096` bytes, and a size large enough for the 32,768-row batch (e.g. `2 * 1024 * 1024` bytes, or exact payload size rounded up).
  - Configure `subscriber_max_borrowed_samples` and `subscriber_max_buffer_size` so the subscriber can hold at least `16` (exceeding the minimum `8`) distinct samples simultaneously without returning any slot.
  - Record for each held slot: slot index, payload start pointer (hex), `addr % 64`, and verify all addresses are distinct.
- **Part C (pool exhaustion, recovery, and source citation):**
  - Configure a small static-allocation pool (`history_size`, `subscriber_max_buffer_size`, `subscriber_max_borrowed_samples`, `publisher_max_loaned_samples`, `AllocationStrategy::Static` — exact values logged).
  - Loop: publisher loans a slice, writes the batch, sends; subscriber receives, decodes to `RecordBatch`, drops `Sample`/`Bytes`/`Buffer`/`StreamDecoder` locals so ONLY the `RecordBatch` lives in a `Vec<RecordBatch>`. Stop when `loan_slice_uninit` fails and record the exact count and error (`Debug` and `Display`).
  - Drop exactly one `RecordBatch` (ensuring nothing else holds its sample).
  - Immediately attempt the publisher's next loan; record whether it succeeds or fails (and if it fails, test whether `update_connections()` or another call changes it).
  - Read the exact `iceoryx2` `0.10.1` (and workspace subcrate) source in the Cargo registry and cite the exact file paths and line numbers showing when a slot is returned to the publisher on drop and when the publisher reclaims it.

### Decision criteria

- **Part A:**
  - Zero-copy decode keeping the sample alive: all 4 column data buffers lie inside `[sample_payload_start, sample_payload_end)`, and heap allocations during decode are tiny metadata/struct overhead (`<<` Arrow stream size of ~1.31 MiB).
  - Copying decode: any column buffer lies outside the sample memory, or heap allocations are on the order of the Arrow stream size (~1.31 MiB).
- **Part B:** Report the exact empirical distribution of `payload_addr % 64` across >= 8 distinct slots for both `4,096`-byte and batch-sized max payloads (whether always 0, always a fixed non-zero offset, or varying across slots).
- **Part C:**
  - Slot held by `RecordBatch` and returned on drop: loan fails with pool-exhaustion error while decoded batches are held, and succeeds after dropping one `RecordBatch`.
  - Slot NOT held by `RecordBatch`: loan never fails (if decode had copied and dropped the sample early).
  - Slot NOT returned on single drop: loan still fails after dropping one `RecordBatch` (e.g. if something else retains the sample or reclamation requires an explicit call).

### Controls

1. **Part A allocator counter controls:**
   - *Negative control (must show 0 calls, 0 bytes):* empty measurement window.
   - *Positive control (must show >= 1 call, >= 1,048,576 bytes):* deliberate `Vec::<u8>::with_capacity(1_048_576)` allocation inside the measurement window.
   - *Copying-decode positive control (must show buffers outside & >= stream_len bytes):* decode the same IPC bytes from the sample using `arrow_ipc::reader::StreamReader::try_new(Cursor::new(slice), None)` and confirm allocations `>= stream_len` and 0/4 column buffers inside the sample range.
2. **Part B distinct-slot & alignment controls:**
   - Assert all held samples have strictly distinct payload addresses.
   - Test decoding with deliberately unaligned start (`13` bytes, `0` padding -> odd address) under `with_require_alignment(true)` to confirm alignment enforcement actually triggers.
3. **Part C pool-exhaustion controls:**
   - *Raw-sample control:* run the exact same pool config holding raw `Sample`s without Arrow decoding; verify exhaustion and recovery after dropping 1 `Sample`.
   - *Extra-clone control:* hold a cloned `RecordBatch` (sharing the same `Buffer` / `Sample`) while dropping the primary `RecordBatch`, and verify the publisher loan STILL fails until the clone is also dropped.

### Repetitions

- **Part A:** 5 repeated decode trials (separate samples) to verify allocation count and byte count stability (plus warmup/cold check to see if first decode differs from subsequent decodes).
- **Part B:** 16 distinct slots per max payload size (`4,096` B and batch-sized), repeated across 2 fresh service instances.
- **Part C:** 3 independent runs with fresh services.

### Doubt-your-result checks

- Check if `StreamDecoder::new()` allocates differently on the first decode vs reusing a `StreamDecoder`, and verify whether `StreamDecoder` itself holds onto the input `Buffer` if not dropped.
- Check whether `iceoryx2` `payload_alignment` configuration vs default alignment changes Part B remainders.
- Check if `Buffer::from(Bytes)` in `arrow-buffer 60.2.0` actually avoids copying or allocates a small Arc wrapper.

---

## Card k10: Handing Python data frames to Rust

### Experimental design

- **Crate & versions:** `k10/` (standalone `[workspace]`), Rust 1.99.1, `pyo3 = "=0.30.1"`, `pyo3-arrow = "=0.21.0"`, `arrow-array = "=60.2.0"`, `arrow-buffer = "=60.2.0"`, `arrow-schema = "=60.2.0"`, built with `maturin develop --release` into a CPython 3.12 (or 3.13) venv with GIL enabled containing `pyarrow == 26.0.1` and `polars == 2.2.0`.
- **Rust extension (`k10_ext`) exports:**
  - `inspect_record_batch(batch: pyo3_arrow::PyRecordBatch) -> ...`: returns schema/type info, row count, per-column buffer pointers (`as_ptr() as usize`), buffer lengths, array offsets, null buffer pointers, and a checksum of values.
  - `inspect_stream_and_hold(reader: pyo3_arrow::PyRecordBatchReader) -> ...`: iterates chunks from the stream reader without combining them, records per-chunk row counts, column types, buffer addresses/lengths/offsets, checksums, and optionally retains the `Vec<RecordBatch>` in a Rust handle returned to Python so a second export can run while the first export's batches remain live!
  - `extract_record_batch_only(batch: pyo3_arrow::PyRecordBatch) -> usize`: extracts `PyRecordBatch` and returns `num_rows` (used in Part C timing).
  - `extract_stream_only(reader: pyo3_arrow::PyRecordBatchReader) -> usize`: consumes all batches from `PyRecordBatchReader` without combining and returns total rows (used in Part C timing).
  - `copy_record_batch_bytes(batch: pyo3_arrow::PyRecordBatch) -> usize`: extracts batch and explicitly copies every buffer's bytes into fresh Rust `Vec<u8>` allocations (`black_box`) to measure true memory-copy cost on the same data.
  - `copy_stream_bytes(reader: pyo3_arrow::PyRecordBatchReader) -> usize`: same for streams.
  - `noop_pyany(obj: &Bound<'_, PyAny>) -> usize`: no-op control accepting any Python object without Arrow export.
- **Batch schema for Parts A and B:**
  - 4 columns: `Int64`, `Float64` with nulls (~10–25% nulls), string (`pa.string()` in pyarrow; native `pl.String` in polars), and boolean (`pa.bool_()` / `pl.Boolean`).
  - Two sizes: small (`8` rows; sliced `slice(2, 4)`) and large (`1,000,000` rows; sliced `slice(100_000, 500_000)`).
- **Part A (`pyarrow`):**
  - Build unsliced and sliced `pyarrow.RecordBatch`es at both sizes.
  - While each batch is alive, read every column's Python-side buffer addresses (`[b.address if b is not None else 0 for b in col.buffers()]`, `b.size`, `col.offset`) and pass the batch to `inspect_record_batch`.
  - Compare every buffer (null bitmap, values, offsets) on both exact address equality AND containment within `[py_addr, py_addr + py_size)` (to properly interpret slice offset adjustments).
  - Verify values match between Python and Rust (exact element-by-element comparison on small batches; deterministic value checksums on 1M-row batches, including sliced batches).
- **Part B (`polars`):**
  - Check `hasattr(df, "__arrow_c_array__")` and `hasattr(df, "__arrow_c_stream__")` on `polars.DataFrame`.
  - Pass a `polars.DataFrame` to Part A's `inspect_record_batch` (`PyRecordBatch`) and record acceptance or exact exception type and message.
  - For both small (`8` rows) and large (`1,000,000` rows):
    - **One-chunk frame:** build natively with `pl.DataFrame(...)`. Record `n_chunks()` before export. Export via `__arrow_c_stream__` to `inspect_stream_and_hold` as the VERY FIRST Arrow export on that object (measuring elapsed time and RSS delta while holding the exported Rust batches alive). Record `n_chunks()` after export. While still holding Export #1's Rust batches alive, run Export #2 on the same `df` and compare all buffer addresses between Export #1 and Export #2 (and against `df.to_arrow()` afterwards). Also test a frame constructed via `pl.from_arrow(pa_batch)` to directly compare against pre-known buffer addresses.
    - **Two-chunk frame:** build two untouched halves `df_a`, `df_b`, concatenate via `df2 = pl.concat([df_a, df_b], rechunk=False)`. Record `df2.n_chunks()` and per-column `s.n_chunks()` before export. Export `df2` via `__arrow_c_stream__` to `inspect_stream_and_hold` as its VERY FIRST export (measuring time and RSS delta). Record `df2.n_chunks()` and per-column `s.n_chunks()` after export, number of batches yielded by the stream, and their buffer addresses. While holding `df2`'s Export #1 batches alive, export `df_a`, `df_b`, and `df2` again, and compare every buffer address!
- **Part C (Time):**
  - Batch: two 8-byte columns (`Int64`, `Float64`), sizes `100`, `1,000,000`, and `10,000,000` rows.
  - Measure for `pyarrow.RecordBatch` (via `PyRecordBatch`), `polars.DataFrame` 1-chunk (via `PyRecordBatchReader`), and `polars.DataFrame` 2-chunk (`pl.concat(..., rechunk=False)` via `PyRecordBatchReader`):
    - **First export** of each freshly created batch (`N = 10` brand-new batches per size, freeing each batch with `del` + `gc.collect()` before creating the next).
    - **Repeated exports** of each same batch (`10` repeated exports per batch after the first).
    - **Copy baseline** (`copy_record_batch_bytes` / `copy_stream_bytes` on the exact same data, plus Python-side `bytearray`/`bytes` copy of the column buffers) across all 3 sizes.
  - Clock: `time.perf_counter_ns()` around the Python-to-Rust call (covering export + Rust extraction, excluding batch construction).
  - Report medians and spread (IQR, min, max) in `µs`.

### Decision criteria

- **Part A:**
  - Zero-copy: every buffer address in Rust equals the Python buffer address (or lies at `py_addr + slice_byte_offset` inside Python's buffer for sliced batches).
  - Copied: Rust buffer address lies outside the Python buffer's memory range.
- **Part B:**
  - Report exact presence of `__arrow_c_array__` / `__arrow_c_stream__` and exact accept/refuse result for `PyRecordBatch`.
  - One-chunk / two-chunk first export NOT copied: (1) stream yields expected chunks without rechunking (`n_chunks` unchanged), (2) Export #1 and Export #2 (while Export #1 is held alive) share identical buffer addresses (and for two-chunk, match `df_a`/`df_b`'s addresses), AND (3) Export #1 time on 1M/10M rows is `O(1)` (`<<` copy baseline time) with negligible RSS jump.
  - Copied on first export: buffer addresses differ from source chunks or across concurrent held exports, OR `n_chunks` collapses / stream rechunks, OR first export time scales `O(N)` comparable to copying the data (with RSS jump if retained).
  - Partial copy ("it depends on column type or chunk count"): e.g., numeric columns zero-copy while string/boolean columns copy, or 1-chunk zero-copy while 2-chunk copies.
- **Part C:**
  - `O(1)` zero-copy: median extraction time stays approximately flat (~µs to tens of µs) from `100` to `10,000,000` rows, orders of magnitude faster than the `O(N)` copy baseline at `10,000,000` rows.
  - `O(N)` copy: median extraction time scales proportionally with row count and approaches the explicit copy baseline at `1M` and `10M` rows.
  - First-export-only work (e.g., lazy conversion/rechunk): first export scales `O(N)` while repeated exports stay `O(1)`.

### Controls

1. **Address-mismatch positive control (must differ):** Explicitly copy every buffer in Rust (`to_vec()`) and confirm 0% of copied buffer addresses match Python's buffer addresses.
2. **Address-match negative control (must match):** Create a zero-copy slice/view of the same `pyarrow.RecordBatch` on the Python side and confirm matching base addresses before calling Rust.
3. **Timing positive control (must scale `O(N)`):** `copy_record_batch_bytes` at `100`, `1,000,000`, and `10,000,000` rows must show clear linear scaling (10M rows taking milliseconds, orders of magnitude slower than 100 rows).
4. **Timing negative control (must stay `O(1)`):** `noop_pyany` called on `100`, `1,000,000`, and `10,000,000`-row batches must remain flat across all sizes.

### Repetitions

- **Part A:** 3 runs of unsliced and sliced batches at both `8` and `1,000,000` rows.
- **Part B:** 3 independent fresh frames for each of (1-chunk, 2-chunk) x (`8` rows, `1,000,000` rows).
- **Part C:** `10` new batches per size (`100`, `1,000,000`, `10,000,000` rows), exceeding the card's minimum of 5, with `10` repeated exports per batch and `10` copy-baseline measurements per size.

### Doubt-your-result checks

- Check Polars string column Arrow type (`Utf8View` vs `LargeUtf8` vs `Utf8`) and verify whether Polars's `String` column behaves differently from `Int64`/`Float64` (especially around variadic data buffers in `Utf8View` or compatibility mode in `__arrow_c_stream__`).
- Check whether `maturin develop` (debug) vs `maturin develop --release` affects Part C timing, noting our build mode explicitly.
- Check whether Python GC or allocator address reuse could produce a spurious address match if Export #1 were dropped before Export #2 — prevented by explicitly holding Export #1's Rust `RecordBatch`es alive during Export #2.
