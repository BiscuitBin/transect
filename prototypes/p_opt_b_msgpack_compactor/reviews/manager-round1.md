# Manager review, round 1 (on `d271fd4`)

Written by the spike's manager (Claude Fable 5.2) after reading all of `src/` and
`tests/prototype_tests.rs` and running the code on macOS (Apple M5 Pro, 18 logical cores).

- `d271fd4` passes 7 of 7 on macOS with `cargo test --release --locked -- --nocapture`,
  twice with default threads and once with `--test-threads=1`.
- The probes are in `reviews/manager-round1-probes.rs.txt` (copy it to `tests/` to run it)
  and their output, measured on local macOS against `d271fd4`'s `src/`, is in
  `reviews/manager-round1-probes-output-macos.txt`. Every "measured" below is from that file
  or from the three local runs.

For each item: fix it, or keep the behaviour and pin it with an asserting test, then say in
`FINDINGS.md` which you did and why. A fault that stays is a finding, not a failure of the
spike: show it, do not hide it. Reply to each item by its id in `reviews/builder-round1-reply.md`.

## A. Faults the probes found

**A1. A row that fails half-way leaks its values into the next row (silent corruption).**
`push_row_bytes` appends field by field and only then bumps `row_count`. Measured (probe 1): a
row `{a: 666, a: 667, id: 1}` returns `DuplicateKeyInRow`, and the next good row `{id: 3}` is
stored as `id = 3, a = 666`. A truncated row does the same (`id = 4, a = 777`). The same
happens for any decode error after the first field (A5 is one). Make a row all-or-nothing.
Arrow builders cannot be truncated, so this probably means decoding and validating the whole
row before the first append. Measure what that costs against the streaming path (ns/row, same
benchmark), because the price of atomic rows is part of the answer. Add a test that asserts
no value of a rejected row is ever stored.

**A2. A batch where a column is nil in every row turns an existing `BIGINT` column into
`VARCHAR`.** `NullOnly` finishes as `Utf8`; the sink then unifies `BIGINT` with `VARCHAR`.
Measured (probe 2): flush 1 `n = 0, 100, 200` as `BIGINT`; flush 2 `n = nil, nil`; the report
says `altered_columns: [("n", "BIGINT", "VARCHAR")]` and `typeof(n)` is `VARCHAR` for all five
rows. An all-nil column must not decide a type. Also decide and test what happens when the
column is new and all nil (create it as what, or not at all until a typed value arrives?).

**A3. The same widening gives different text depending on where it happens.** Inside one
batch the compactor formats with Rust; across flushes DuckDB casts. Measured (probe 3):

| value | widened inside a batch | widened across flushes |
|---|---|---|
| `42.0` (f64) | `42` | `42.0` |
| `1e21` (f64) | `1000000000000000000000` | `1e+21` |
| bytes `de ad` | `0xdead` | `\xDE\xAD` |
| `true` | `true` | `true` |

So the stored text depends on where the 50,000-row boundary fell. Choose one form, or record
that it cannot be made the same, with a test that asserts both paths.

**A4. Keys that differ only by case.** DuckDB identifiers are case-insensitive; the
`IndexMap` is not. Measured (probe 4): `id` and `ID` in one batch: the flush fails with
`Catalog Error: Column with name "ID" already exists!` (what happens to the other rows of
that batch?). `id` in flush 1 and `ID` in flush 2: `ADD COLUMN IF NOT EXISTS "ID"` is a silent
no-op, the report still claims `added_columns: [("ID", "BIGINT")]`, and the values merge into
`id`. Choose a policy (fold and merge everywhere, or reject), make both paths agree, test it.

**A5. MessagePack ext values reject the whole row.** Measured (probe 5): a timestamp
(ext type -1) gives `invalid type: newtype struct, expected a MessagePack value`. Timestamps
are the one ext type the MessagePack specification defines, and producers in other languages
emit it for datetimes. Handle it (to `TIMESTAMP`?) or record it as a limit with a test.

**A6. A table the user made is rewritten to `VARCHAR`.** `unify_duckdb_types` treats every
type outside its six as `VARCHAR`. Measured (probe 6): a table
`(id INTEGER, seen_at TIMESTAMP, small SMALLINT)` receiving one row of integers has all three
columns altered to `VARCHAR`. The prompt's case is "user-provided tables", so this matters.
An existing column of a type the sink does not model should never be altered by an arriving
integer; let DuckDB cast into it, and show what happens when the cast fails (overflow into
`SMALLINT`, text into `TIMESTAMP`): is the batch lost, are the good rows kept?

## B. Tests that do not yet prove their claim

**B1. The timeout flush does not exist.** The prompt says flush on `row_count >= 50_000` or
timeout. Add the time-based flush to a real consumer loop (`recv_timeout` on the channel) and
a test: fewer rows than the threshold reach DuckDB after the timeout, with no further input.

**B2. The compaction figure includes two `Instant::now()` calls per row** and the frame
parse. Time a compaction-only pass as one interval around the whole loop (no DuckDB), and the
end-to-end pass separately. Say what is in each figure. Print the `RecordBatch` size in
memory (`get_array_memory_size`) beside the wire bytes for the same rows.

**B3. Timing tests overlap other tests** under the default thread count (the scaling table's
lines interleave with the throughput runs in every local default-thread log). Take one shared
`static Mutex` in every test that prints a timing, and have `FINDINGS.md` report runs made
both ways (default and `--test-threads=1`).

**B4. The O(present_fields) measurement.** It does separate the two variants (measured, local
macOS, `--test-threads=1`: watermark 85–87 ns/row at 10 through 10,000 columns; naive 110 to
71,892 ns/row). Three things are missing:

1. A warm-up. The 10-column case runs first and cold: one local run gave 170.7 ns/row at 10
   columns and 90.6 at 10,000, a "ratio" of 0.53x. Add an untimed pass first.
2. A variant where each row's four present fields are spread over all N columns (a
   deterministic pseudo-random choice per row), so the map and long backfill gaps are
   exercised, not the same four hot columns every time.
3. The finalisation cost, amortised. Measured locally at 10,000 columns and 5,001 rows:
   `finish_batch` took 11–25 ms, which is 2,200–4,900 ns per row against 87 ns per row of
   ingest. Per row, ingest is O(present fields); per flush, the dense batch is
   O(columns x rows) in time and memory. Print total (ingest + finalise) ns/row for both
   variants, the batch's memory size, and the DuckDB flush time for the wide batch (at least
   at 1,000 columns), and state the conclusion plainly in `FINDINGS.md`.

**B5. Test 1 does not show interleaving or reordering.** Print and assert the number of
producer switches in arrival order (three contiguous blocks would pass today), and assert
that a producer B frame's first key on the wire is `ts`. The test is also a single flush:
run the same 30,000 rows again with a threshold of 7,000 and assert the same SQL results, so
`col_b`, `col_c` and `col_d` each cross a flush boundary.

**B6. Wire size: say what the bytes are.** Measured locally: row-only 135 / 140.72 / 143 B
(min / mean / max), whole frame 175 / 183.41 / 187 B. The row is inside the prompt's
110–160 B and the frame is above it. Print the split of the row between key names and
values, and the size of the same row as a positional MessagePack array (`rmp_serde::to_vec`,
no names), so the cost of being self-describing is a number.

**B7. A flush is several autocommit statements.** `ALTER` then `INSERT` are not in one
transaction. Test what the table looks like when the `INSERT` fails after an `ALTER`
succeeded, and what the caller holds afterwards: `finish_batch` has already drained the
builders, so is a batch whose flush fails gone?

**B8. Cross-flush `BIGINT` to `DOUBLE` is unflagged.** The in-batch path records a lossy
promotion above 2^53; the `ALTER COLUMN ... SET DATA TYPE DOUBLE` path records nothing about
the rows already stored. Test it with a stored value above 2^53. `ALTER COLUMN TYPE` also
rewrites the column: measure it once on a table of about a million rows.

## C. For `FINDINGS.md`

- Verdict per hypothesis, with hypothesis 2 split: per-row ingest, the dense batch at flush,
  and schema evolution in DuckDB.
- The type-conflict policy as a table (from, to, lossless or not, the text form), the
  alternatives you rejected and why.
- Deviations from the prompt: the header layout you chose, `serde_json` as an added
  dependency, the Arrow table function in place of the Arrow appender and why, anything else.
- Whether `unsafe` was needed (I saw none).
- What was not tested.
