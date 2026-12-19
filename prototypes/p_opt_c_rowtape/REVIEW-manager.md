# Manager review of the prototype (round 1, on bf4e0a3 and 15bd0e5)

Written by the spike's manager after reading the whole diff and rerunning the tests on macOS.
For the builder: fix or rebut each item. In `FINDINGS.md` add a table with one row per item
(M1..M16): fixed / rebutted / not done, and the commit. A rebuttal needs the evidence.
Do not delete this file.

Local macOS output for 15bd0e5 is in `manager-runs/15bd0e5-macos-run1.txt` (Apple M5 Pro,
18 cores, macOS 26.4, rustc 1.99.1, load average about 5.6; one run, all four test binaries
pass). Quote it in the findings as *measured (local macOS)* beside your own remote figures;
the manager will add repeat runs and the spread on the final commit.

State of the items after 15bd0e5: M4 is partly done (per-class counts are in; the split of
accepted bit-flip mutants into "decodes to the original values" and "decodes to different
values" is still wanted). Everything else is open.

Each item: what the code does, why it matters to the hypothesis, what to do.

## Tests that prove less than they say

M1. `tests/zero_alloc_encode_decode.rs` section 6: the "Full 10-col decode ns/row" and "Parse + O(1) column(7)" loops decode `scratch` 100,000 times, and `scratch` holds only the last encoded row (i = 99,999). One row shape, perfectly predicted branches: not "100,000 varied rows". Fix: before the timed region, encode the varied rows into one contiguous arena (`Vec<u8>` plus a `Vec<(usize, usize)>` of frame ranges), then time decode and column(7) across all of them.

M2. `tests/duckdb_ingestion.rs` producer: `let mut frame_buf = slab.split();` is taken while `slab` is empty, so the split-off handle has zero capacity and the builder's `resize` allocates a fresh buffer for every frame. Measured by the manager (local macOS, bytes 1.x, counting allocator, 10,000 frames of 118 B): split-before-write = 2.000 allocations per frame; write into the slab then `slab.split().freeze()` = 0.004 per frame. The comment "splitting frames off amortizes heap allocations" is false as written. Fix the pattern, and say in the findings how many producer-side allocations per row the channel hand-off costs (measure it; do not assert zero).

M3. `tests/corruption_and_fuzz.rs`: the prompt says invalid tags and invalid UTF-8 fed to `RowTapeView::parse` return `Err`. Here `parse` returns `Ok` for both, and only `parse_validated` / `column(k)` return `Err`. The prompt allows lazy validation, so this is a deviation to record, not a bug; but the test should assert the lazy contract explicitly for cases 1f to 1k: `parse` is `Ok`, `column(bad)` is the specific `Err`, the other columns still read.

M4. Fuzz totals: one pooled `err_cases > 90%` hides the classes. Print and report per class (truncation, bit flips, random bytes, header-valid random body). For bit flips, also count the mutants that pass `validate_all` and (a) decode to exactly the original values, (b) decode to different values. (b) is the silent-corruption rate of a format with no checksum, and it is a finding the maintainer needs.

M5. No positive control that `catch_unwind` would catch a panic in this profile (it would be vacuous under `panic = "abort"`). Add one line: a closure that panics is caught.

## Behaviour not yet tested that bears on the hypothesis

M6. Lazy validation feeding the appender: `append_row_tape` streams `view.iter()` into `Appender::append_row`. If column k of a frame is malformed, cells 0..k-1 have already been appended when the error surfaces. Test what the appender then holds: feed one frame whose column 4 is invalid UTF-8 between good frames, assert the `Err`, then append further good rows, flush, commit and query. Record exactly what DuckDB ends up with (clean skip, shifted columns, error on the next row, failed flush). If it is not a clean skip, the bridge must call `validate_all` first; measure what that costs in ns/row. Read by the manager in duckdb 1.20001.0 `src/appender/mod.rs` `append_parameter_row`: every `to_sql` result is collected before any cell is bound, so the prediction is a clean skip; the test should confirm or refute that.

M7. Accepted-but-not-canonical frames. `validate_all` checks memory safety only. With an offset table: offsets may be non-monotonic, overlapping or all equal (every I64 column aliasing the same 8 bytes), and payload bytes no column refers to are accepted. Without one: trailing bytes after the last column are accepted. Add a test that pins this down (which of these are accepted today), and say in the findings whether a strict mode would cost another pass.

M8. Lazy UTF-8 is re-validated on every `column(k)` call, so access to a `Utf8` column is O(string length), not O(1), each time. Measure `column(k)` for a `Utf8` value of 16 B, 256 B and 4 KiB, beside `I64`, and `meta()` and `parse` alone, so the 5 to 15 ns claim is reported per kind rather than as one figure.

M9. In `measure_column_access_ns` the view is built once outside the loop and is not passed through `black_box`; do `let view = black_box(&view)` inside the run so the claim does not rest on the optimiser failing to see through it.

## Design facts to state in the findings (no code change needed)

M10. The builder needs `col_count` and the whole metadata slice before the first `put_*`: single pass, but not open-ended streaming (a generator of unknown length cannot be written without buffering or a patch-up).

M11. With the offset table every column costs 1 tag byte + 4 offset bytes, so a `Null` or bool costs 5 bytes, not 0. Report bytes per row for both modes and what share of the frame is header + tags + offsets.

M12. Non-test code uses `.expect(...)` and slice indexing (`&raw[a..b]`, `self.buf[..]`) behind prior bounds checks. The product lints reject the panic family and unchecked indexing outside tests, so the reader would need rewriting with `get(..)` for the product. `unsafe` appears only in the test's `GlobalAlloc` impl, which cannot be written without it. Say both.

M13. `append_row_tape` does not check `schema_id` or that the tags match the table's column types; what DuckDB does with a `Utf8` tag in a `BIGINT` column is untested. List under "not tested".

M14. Nothing here crosses a real FFI boundary: the inputs are `&'static str`. Whether a PyO3 loop over a dict or a napi-rs loop over a JS object can call `put_str` without an intermediate allocation (PyO3 `to_str` borrows; napi-rs strings are UTF-16 or Latin-1 inside V8 and need a copy) is not tested. List under "not tested"; do not claim it.

## Optional, cheap, and it would make "pays off" measurable

M15. A baseline in the zero-alloc test binary: the same 100,000 rows built as `Vec<OwnedValue>` (owned `String` / `Vec<u8>` per cell) and then encoded, with allocations per row and ns/row printed beside the streaming builder's. Without a baseline the hypothesis word "eliminates" has nothing to be compared with.

M16. Consumer-side allocations. Read by the manager in duckdb 1.20001.0 `src/appender/mod.rs` `append_parameter_row`: the row's params are collected into a `Vec`, the `to_sql` outputs into a second `Vec`, and `prepare_owned_containers` builds a third, for every row. So the string and blob bytes are borrowed, but `Appender::append_row` itself allocates on the Rust side per row. Measure it: a counting allocator around N calls of `append_row_tape` (single thread, in-memory or on-disk), allocations per row reported. It bounds what "zero-copy into DuckDB" can mean with this crate's row API; name the alternative the crate offers (`append_record_batch` / the Arrow or data-chunk path) under "not tested".
