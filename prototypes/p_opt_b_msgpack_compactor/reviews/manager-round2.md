# Manager review, round 2 (on `445c3b3`)

Written by the spike's manager (Claude Fable 5.2). `445c3b3` passes 16 of 16 on macOS (Apple M5
Pro) with default threads and with `--test-threads=1`. I read every test; the round-1 fixes
are real and the new tests assert what they say. This round is small: pin what the second
probes and the fuzz found, and tighten a few claims. Nothing here needs a redesign. Where a
behaviour stays, a short asserting test plus a line in `FINDINGS.md` is the whole job.

Evidence, all measured on local macOS against `445c3b3`'s `src/` (copy a `.rs.txt` file to
`tests/` to run it):
- `reviews/manager-round2-probes.rs.txt` and `reviews/manager-round2-probes-output-macos.txt`
- `reviews/manager-round2-parity-fuzz.rs.txt` and `reviews/manager-round2-parity-fuzz-output-macos.txt`
- `reviews/reviewer-astra-445c3b3.md`: an independent read-only review by Codex
  (`gpt-6-astra`), static, no code run. Read it in full; section E below is my triage of it.
- `reviews/manager-round2-reviewer-checks.rs.txt` and
  `reviews/manager-round2-reviewer-checks-output-macos.txt`: I ran the reviewer's main
  findings. Every one I ran reproduced.

Reply per id in `reviews/builder-round2-reply.md`.

## D. From the manager's second probes

**D1. The O(present_fields) test asserts only the favourable variant.** The test's two
assertions are on `wm-hot` ingest and on `naive`. The spread variant and the totals are
printed and never asserted, yet they carry the verdict. Measured, local macOS,
`--test-threads=1`, 10 → 10,000 columns: `wm-hot` ingest 109.7 → 117.2 ns/row (1.07x);
`wm-sprd` ingest 190.0 → 7,672.6 ns/row (40x); `wm-hot` total 110.5 → 4,511.2 ns/row (41x);
`wm-sprd` total 190.3 → 13,980.9 ns/row (73x). Print all four ratios and assert the shape
the findings report: hot ingest stays under 5x, and total (ingest + finalise) grows by more
than 10x for both watermark variants. Then a later reader cannot quote the 1.07x alone.

**D2. Text parity with DuckDB is close, not exact.** The fuzz compares the three Rust
formatters with DuckDB's own cast. Measured: blobs 0 mismatches of 20,002; timestamps 0
mismatches for years 1 to 9999 and above, and 2,000 of 2,000 before year 1 (DuckDB writes
`9845-04-01 (BC) 17:08:11.23352`, the Rust formatter writes `-9844-04-01 ...`); doubles 39
mismatches of 200,033 (0.019%): NaNs with the sign bit set (`nan` against DuckDB's `-nan`)
and some 16–17-digit values where the last digit differs (`-981446413237567.3` against
`-981446413237567.2`). Add the fuzz as a test that prints the counts and asserts blobs and
year-1-to-9999 timestamps exact, and say in `FINDINGS.md` that A3 is "fixed for the tested
forms, not guaranteed": the stored text of a widened double can still depend on where the
flush boundary fell.

**D3. A `TIMESTAMP` column the compactor itself created behaves differently inside a batch
and across flushes.** Measured (probe 2.1): timestamp then the string `yesterday` in one
batch gives a `VARCHAR` column holding both; the same two values in two flushes gives a
conversion error and the whole second batch is rejected, including its good row.
`is_compactor_managed_type` leaves `TIMESTAMP` out although the compactor now creates it.
Make the two paths agree or pin the difference with a test; either way it goes in the
policy table.

**D4. "User tables are never altered" holds only for types outside the six.** Measured
(probe 2.2): a user-made `orders (id BIGINT, qty BIGINT, note VARCHAR)` receiving
`qty = 'many'` has `qty` altered to `VARCHAR`. The sink decides by type, not by who made the
column. Keep it if you like, but pin it with a test and reword the A6 claim in `FINDINGS.md`
to say exactly this.

**D5. One bad row costs its whole batch, and stops the consumer.** Measured (probe 2.3): a
user table with a `SMALLINT` column, a batch of 6 rows of which 1 overflows:
`run_single_table_consumer` returns `Err`, 0 of the 5 good rows are stored, and 3 frames are
left unread in the channel. The batch itself is dropped inside the consumer (the `&RecordBatch`
retention from B7 is not used there). Pin it with a test and state the failure granularity
in `FINDINGS.md` (per batch, up to 50,000 rows) with what a real consumer would need
(bisect, a dead-letter path, or per-row validation against the table's types).

**D6. Names.** Measured (probe 2.4): `userId` is created as column `userid` (the producer's
spelling is lost); `É` and `é` become two columns (the fold is ASCII only, as you say);
an empty key `""` is accepted by the compactor and then fails the flush with
`Parser Error: zero-length delimited identifier`, losing the batch. Reject the empty key at
`push_row_bytes` (it is a row fault, not a batch fault) and record the other two.

**D7. The promotion log grows without bound.** Measured (probe 2.5): 60,000 entries after
three batches of 20,000 rows, one per lossy value; `finish_batch` never clears it. Record a
count per column per batch instead, or clear at flush; test it.

**D8. The Appender comparison is one run.** `FINDINGS.md` says the Arrow table function
"measured faster than Appender" from one Appender run against five (Linux 378 ms against
327 ms). Measured locally the single Appender run (63.2 ms) sits inside the five-run range
of the table function (60.4–63.8 ms). Run the Appender five times too and report both
ranges, or soften the sentence.

## E. From the independent reviewer (numbers are the reviewer's; "reproduced" means I ran it)

**E1 (reviewer 1, high, reproduced). An explicit nil can be stored as the column's default,
and a first batch of only nils fixes the type.** `t (id BIGINT, n BIGINT DEFAULT 99)`
receiving `{id:1, n:nil}` stores `n = 99`: the sink drops the all-`Null` column from the
`INSERT`, so DuckDB applies the default. The same nil beside a typed value in the batch
stores `NULL`. And a new table whose first batch is `{n:nil}` gets `n VARCHAR`, so a later
`{n:7}` is stored as the text `7`. The round-1 A2 fix is therefore partial. Fix (cast a
typed NULL into an existing column instead of dropping it) or pin both with tests.

**E2 (reviewer 2, high; see D5).** The consumer also returns on a frame that fails to
parse (`?` on `BorrowedFrame::parse`), dropping every row already accepted into the batch.
Cover it in the D5 test.

**E3 (reviewer 3, high, reproduced). A big integer arriving after the column is already
`DOUBLE` loses precision with no report.** Flush `{x:1.5}`, then flush
`{x:9007199254740993}`: stored `9007199254740992`, `promotions()` empty,
`lossy_widened_rows` empty. B8 covers only the other arrival order. Report it or pin it.

**E4 (reviewer 4, medium, reproduced). Nested values are not preserved.** A nested
`[NaN, +inf, -inf]` becomes the text `[null,null,null]`; a nested map with a repeated key
keeps only the last. Pin with a test and correct the wording in `FINDINGS.md`.

**E5 (reviewer 5 = D3).** The reviewer also notes that `test_a3_varchar_representation_parity`
removes the timestamp from its cross-flush input, so its "timestamp parity" assertion never
exercises schema evolution. Fix the test's claim with D3.

**E6 (reviewer 6, medium, reproduced). A chained promotion depends on the flush boundary.**
Rows `x = 42`, `1.5`, `'s'` in one batch store `42.0`; with a flush after the first row
they store `42`. With `9007199254740993` the one-batch path stores `9007199254740992.0`
and the two-flush path stores `9007199254740993`. This is a second reason A3 parity cannot
be claimed in general. Pin it.

**E7 (reviewer 7, medium, reproduced). A batch made only of empty maps loses its rows.**
`[0x80]` is accepted and counted; `finish_batch` returns
`must either specify a row count or at least one column` after clearing the count. Fix
(`RecordBatchOptions` with a row count, or reject the empty map) and test.

**E8 (reviewer 8, medium, reproduced). Trailing bytes after a complete map are ignored.**
`{a:1}` followed by `{b:2}` in one row buffer is accepted as `{a:1}`; so is a reserved
marker `c1` after the map. Require the row buffer to be fully consumed; test.

**E9 (reviewer 9, medium, reproduced). A failed `BEGIN` rolls back the caller's
transaction.** With `BEGIN; INSERT ... (123)` open on `sink.conn()`, `flush_batch` fails on
the nested `BEGIN`, then its error path runs `ROLLBACK` and the caller's insert is gone.
Only roll back a transaction the sink opened; test.

**E10 (reviewer 10, medium, reproduced). The schema cache goes stale and then alters a
user column.** After the sink has cached `t (id INTEGER)`, the user adds `n SMALLINT`; a
flush of `{n:1}` reports `added_columns: [("n", "BIGINT")]` (the `ADD COLUMN IF NOT EXISTS`
was a no-op) and a flush of `{n:1.25}` alters the user's `SMALLINT` to `DOUBLE`. Re-read
the catalogue when the cache misses a column, or pin it.

**E11 (reviewer 11, medium, read by me in `consumer.rs`). Rejected rows postpone the timeout
flush.** `continue` on a rejected row skips the deadline check, so a steady stream of bad
rows keeps good rows buffered past the timeout. Move the check; add a case to the B1 test.
The B1 test also waits up to 2 s for an 80 ms timeout: assert the elapsed time is under a
stated bound.

**E12 (reviewer 12, medium, not run).** Timestamp-96 boundary values: one maps to
`i64::MAX` microseconds, which DuckDB reads as `infinity`; one underflows the intermediate
multiply and is returned as an unknown `Ext`. Pin with a test or record as read.

**E13 (reviewer 13, medium, not run).** `StringBuilder` and `BinaryBuilder` use 32-bit
offsets: 2 GiB of string bytes in one column of one batch panics inside Arrow
(`byte array offset overflow`). The flush threshold counts rows, not bytes. Record it; a
byte threshold is the obvious answer. Do not write a 2 GiB test.

**E15 (reviewer 15, low).** `lossy_widened_rows` and `lossless: false` count values outside
plus or minus 2^53, not values that actually changed (`2^53 + 2` is exact). Rename to "at
risk" in the write-up, or count real changes.

## F. Test evidence and labels (reviewer 14 and 16)

1. `test_heterogeneous_sparse_schema_union`: the flush count is printed, never asserted.
   Assert 1 flush at 50,000 and 5 at 7,000.
2. `test_sparse_watermark_o_present_fields_scaling`: the batches are checked for shape
   only. For the spread variant assert the values and NULL placement of at least one
   column that is present, absent for many rows, then present again.
3. `test_int64_above_2_pow_53_widening_precision_loss` and B8 take both input and expected
   value from `MAX_EXACT_F64_INT`. Use the literals `9007199254740993` and
   `9007199254740992`.
4. `test_a4_case_colliding_keys_fold_and_merge`: add an existing table with a quoted
   `"ID" INTEGER` column, and a row of more than 16 fields with a case collision in the
   last one (the `HashSet` path is untested).
5. `test_compactor_throughput`: only `COUNT(*)` and `SUM(event_id)` are checked. Add one
   aggregate per remaining column, computed from the generator.
6. Labels: `12,101,632 B` is the sum of two 50,000-row batches, not one 100,000-row batch
   or a peak; values divided by 1024^2 are MiB, not MB; the sparse "total ns/row" divides
   finalisation by 5,000 for a 5,001-row batch and adds two medians; "about 14 times faster
   than naive" compares the spread input with the naive variant's hot input. Fix the labels,
   and run the naive variant on the spread input too so the comparison is like for like.

## G. `FINDINGS.md`

- Change hypothesis 2c from HELD to PARTLY HELD, and add a section "Faults and limits that
  remain" as a table: id, what happens, fixed or pinned, the test that shows it. The
  "never drops data" reading of hypothesis 2 has counter-examples (D5, E1, E3, E7 before
  its fix); say so.
- Reword the A3 and A6 claims per D2, D4, E6.
- Leave a marked placeholder section `## Local macOS results (manager)` at the end; I will
  fill it after your DONE, with five runs each way on the final commit. Do not write macOS
  numbers yourself.
- Keep every existing Linux number labelled with its commit; rerun the Linux tables on your
  final commit and commit the raw logs under `runs/linux/` (five runs with default threads,
  five with `--test-threads=1`), so I can recompute the ranges.

Order of work if the allowance runs short: E1, E7, E8, E9, D6 (small fixes) → D5/E2, E3, E6,
E10, D3, D4 (pins) → F → G → the rest. Push after each group. Print `DONE <sha>` at the end.
