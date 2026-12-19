# Review of prototype 3 at `2f8b355`

Two reviews: the manager (Claude Fable 5.2) read the whole diff and reran the tests on macOS arm64; an independent read-only reviewer (Codex, `gpt-6-astra`) was asked whether each test proves its hypothesis or could pass vacuously. Each finding carries a verdict (accepted / accepted in part / declined) and what the builder is asked to do.

**Builder:** address each `R` item below, in one or two pushes. For each, fix it or rebut it with evidence, and write the outcome on the item's `Resolution:` line in this file. Do not loosen an existing assertion except where an item says to remove one. Do not edit the section "Local macOS results": the manager owns it and will add it to `FINDINGS.md` after you are done. Rerun `maturin develop && pytest -s`, update the quoted output and numbers in `FINDINGS.md`, push, and print `DONE <sha>`.

## Local macOS result on `5d99269` (same code as `2f8b355`)

Apple M5 Pro, 18 cores, macOS 26.4, CPython 3.13.13 (GIL build), versions from the committed locks, `dev` profile: **5 passed, 1 xfailed, 1 failed** in 67.87 s.

- Failed: `test_gil_release_control_gil_held`, at `overall_rate < baseline * 0.65`: measured 70,374,588 against a baseline of 98,881,157 inc/s (71%). The in-flight assertions passed (0 increments in flight).
- The fork control "xfailed" through two worker `TimeoutError`s, two `OSError: Resource temporarily unavailable (os error 35)` and a server error `invalid frame magic [0, 0, 0, 0]`, with `accepted_connections=1` and only 2 records. It took about a minute.
- A manager probe (not committed) measured the counter thread's stalls directly during ten 25 MiB publishes: GIL held, 10 gaps over 1 ms, one per call, median about 10 ms, 99 to 112 ms of 224 to 244 ms publish wall; GIL released, 0 or 1 gap over 1 ms. With `simulated_delay_ms=100`: held, 10 gaps, median 116 ms; released, no gap over 1 ms. So the stall is real here, and it covers under half of the publish wall, which is why the 65% bound fails. Why the rest of each call does not stall the counter was not established.
- A second probe: the first Arrow export of a never-exported single-chunk Polars frame gave the same address as `df[col]._s.as_single_ptr()` taken before any export, at 100, 1M and 10M rows, in 33 to 101 us with no size trend (the very first call in the process took 7.9 ms). The same frame's second export took 12 to 19 us.

## Requested changes

### R1. GIL: the control's overall-rate bound is wrong, and the test does not show progress through both phases (manager; Codex 3 and 8) — accepted

`tests/test_p3_python_ffi.py:853` fails on macOS for a reason unrelated to the GIL. Separately (`:779`, `src/lib.rs:1024`), progress is summed over ten calls and `in_flight` stays true while Rust waits to take the GIL back, so a build that encoded with the GIL held and released it only for the write would still pass.

Asked:
- Remove the `overall_rate < baseline * 0.65` assertion.
- Have Rust record, per publish, the encode duration and the write duration (for example in `last_publish_info()`), measured inside the call.
- Have the counter thread measure its longest gap between consecutive iterations (and the gaps over 1 ms), and add assertions that are relative to durations measured in the same run, not absolute: with the GIL released, the longest gap during a large publish is well below both that call's encode duration and its write duration (so the counter was not stalled for the whole of either phase); with the GIL held, there is one gap per publish at least as long as most of encode plus write. Use calls large enough for the phases to dwarf the 5 ms switch interval (for example 2 x 125 MiB instead of 10 x 25 MiB, still 250 MiB), and/or a run with `simulated_delay_ms`.
- Keep the in-flight ratio assertions and state every bound in `FINDINGS.md`.

Resolution:

### R2. Polars zero-copy: the first export is never tested (Codex 2) — accepted

`tests/test_p3_python_ffi.py:206` exports the frame twice before `publish()`. A first export that copied into cached storage would pass every later comparison; the multi-chunk test shows Polars does exactly that when it rechunks.

Asked: take the native pointer before any Arrow export with `df[col]._s.as_single_ptr()` (private API, present in Polars 2.2.0; record that it is private), then make the **first** export of that never-exported frame the Rust one, and assert the addresses match. Do this in the interop test (publish path) for the numeric columns; keep the existing cross-check for the string and boolean columns and say in `FINDINGS.md` that those two are only proved for already-exported frames unless you find a native pointer for them.

Resolution:

### R3. Polars multi-chunk: "second export is zero-copy" can pass through address reuse (Codex 1) — accepted

`tests/test_p3_python_ffi.py:302` compares integer addresses after each Rust import was dropped (`src/lib.rs:212`), so a fresh copy could land on the freed address.

Asked: hold a live reference to the rechunked storage (for example a retained `pa.RecordBatchReader.from_stream(df_multi).read_next_batch()`, or `as_single_ptr()` after the rechunk) while the second Rust import happens, and compare against that.

Resolution:

### R4. Fork control accepts any failure (manager; Codex 4) — accepted

`tests/test_p3_python_ffi.py:635`: `xfail(strict=True)` passes on any exception. On macOS it passes through timeouts after about a minute.

Asked: replace the blanket `xfail` with a test that asserts the control's specific symptom and lets anything else fail: `accepted_connections == 1`, no child reconnected, and either more than one pid on connection 1 or a server framing error. Bound it to a few seconds on both platforms (a shorter client write timeout and shorter result timeouts in the control are fine). Record both observed outcomes (Linux: 201 clean frames on one connection; macOS: corruption) in `FINDINGS.md`.

Resolution:

### R5. Fork test checks counts, not messages (Codex 6) — accepted

`tests/test_p3_python_ffi.py:542`, `:588`: fifty copies of one message would pass.

Asked: assert the exact expected set of metadata values (parent pre-fork, every `worker=i;seq=j;pid=p`, parent post-fork), that each child's frames arrive in sequence order on its own connection, and `num_rows`/`num_batches` per record.

Resolution:

### R6. O(1) timing only asserts an absolute ceiling, after warm-up (Codex 5) — accepted

`tests/test_p3_python_ffi.py:348`, `:418`: ratios are printed, not asserted; warm-ups could hide a one-off copy.

Asked: also time the **first** extraction of fresh, never-exported inputs at three sizes (100, 1M, 10M rows) for Polars and pyarrow, after one throwaway call to absorb the one-off per-process cost; assert a generous relative bound (for example large no more than 10x small, and far below a measured `memcpy`-scale time for the same bytes); report the numbers. In `FINDINGS.md` say "consistent with O(1)" and give the evidence, not "proves".

Resolution:

### R7. "Exact schema" and "arbitrary metadata bytes" are weaker than the prompt (Codex 10) — accepted

`tests/test_p3_python_ffi.py:154`, `:257`: `==` on schemas ignores metadata; no field metadata; message metadata is ASCII only.

Asked: compare with `equals(..., check_metadata=True)`, add field-level metadata to the pyarrow leg, assert what schema metadata the Polars leg carries, and publish message metadata that is empty, contains NUL, and is not valid UTF-8, asserting byte equality.

Resolution:

### R8. Missing cases and missing limitations (Codex 9) — accepted in part

Asked, tests: add one sliced pyarrow batch (non-zero offset) to the address check, stating what the Rust side reports for offset and address.

Asked, `FINDINGS.md` "What Could Not Be Tested Here": add Polars export inside a forked child after its thread pool started; a child dropping or closing the inherited publisher before its first publish; nested and dictionary arrays; an exporter whose last Python reference is dropped while the detached work runs; fork while another thread is inside `publish()` (already listed).

Declined: tests for nested/dictionary arrays and for mid-publish fork. They are worth knowing but outside this spike's three hypotheses.

Resolution:

### R9. Claims in `FINDINGS.md` beyond the evidence (Codex 7 and 11; manager) — accepted in part

- `FINDINGS.md:55`: "default `to_arrow()` copies on every call" is not tested. Measure it or mark it unverified.
- `FINDINGS.md:78`: the absence of corruption on Linux is attributed to socket buffer size without a measurement. Mark it as an inference, or read `SO_SNDBUF` and report it for both platforms.
- `FINDINGS.md:208` (and `src/lib.rs:314`): the frame deadline starts only at the first byte of each read, so "never hangs" overstates it. Reword the claim. Declined: changing the mock server's deadline logic; `close()` still terminates through the shutdown flag and the mock is not the subject.
- `FINDINGS.md:249`: remove the macOS item from "could not be tested"; the manager will add the local macOS results.
- State next to the GIL verdict that it is for a non-free-threaded build with one competing pure-Python thread.

Resolution:

## Checked and found sound (no change asked)

- pyarrow leg: all-buffer address equality on the strict `__arrow_c_array__` path and on the publish path cannot be satisfied by a copy (Codex agrees).
- Fork test: the connection-level assertions (5 accepted, one pid per connection, parent connection without EOF, post-pool parent publish on the original connection) discriminate; the barrier forces four distinct workers.
- `src/lib.rs:941`: the pid mismatch drops the inherited stream with no `shutdown(2)`; `src/lib.rs:1032`: encode and write both run inside `py.detach`.
- Read by the manager in the vendored sources: `pyo3 0.30.1` has `Python::detach` and no `allow_threads` (renamed, CHANGELOG #5221); `pyo3-arrow 0.21.0` depends on `numpy` unconditionally.
