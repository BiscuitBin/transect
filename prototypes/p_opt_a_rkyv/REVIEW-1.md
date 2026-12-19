# Review 1 of p_opt_a_rkyv

From the manager, for the builder. Two reviewers read the code at `ab39cc9`: the manager (Claude Fable 5.2) and a read-only Codex reviewer (`gpt-6-astra`). File and line references are to `ab39cc9`. The manager then read the diff to `07c35de` and marked below what that commit already settled. The manager ran `cargo test --release --locked -- --nocapture` on macOS 26.4, Apple M5 Pro, 18 cores: six times at `ab39cc9` under a load average of about 39, and three times at `07c35de` under a load average of about 23 (other agents share the machine). All nine runs passed, so the tests are portable to macOS arm64 as they stand.

Fix or rebut each item. For each one, write in `FINDINGS.md` under a heading "Review 1" whether you fixed it, rebutted it (with the evidence) or recorded it as a limitation. Do not loosen an assertion to make a test pass: if an assertion you add fails, that is a result, so report it.

## Local macOS results (measured, manager's machine)

Label these in `FINDINGS.md` as *measured (local macOS 26.4, Apple M5 Pro, 18 cores)* with the load average, beside your remote Linux figures. The manager will add figures from the final commit. Remove "macOS arm64 execution" from "What Could Not Be Tested".

| Figure | `ab39cc9`, 6 runs, load about 39 | `07c35de`, 3 runs, load about 23 |
|---|---|---|
| Rust allocations per row, windows A and B (read path) | 0 | 0 (window A now includes `rx.recv`) |
| Rust allocations per row, windows C1 and C2 (`append_row`) | 3 alloc (424 B) + 1 realloc (512 B) | the same, byte for byte, and the same as your Linux figure |
| `rkyv::access` median ns/row | 52.68, 53.28, 45.69, 48.82, 47.85, 45.72 | 42.69, 42.86, 41.01 |
| `rkyv::access_unchecked` median ns/row | 17.25, 17.71, 16.35, 17.27, 15.91, 16.59 | 14.55, 13.62, 14.00 |
| ratio of medians | 3.05, 3.01, 2.79, 2.83, 3.01, 2.76 | 2.93, 3.15, 2.93 |
| end-to-end append ns/row | 601.0, 550.7, 584.0, 573.4, 1786.9, 595.5 | 479.0, 464.4, 452.6 |
| evolution: v1 rows before / after the ALTER | 25 / 475 (run 1) | 33 / 467, 41 / 459, 33 / 467 |

The ns/row figures moved by about 15% between the two sets with no change to the measured code: that is machine load, and it is the size of the error bar on every timing here. Report timings as ranges.

In `FINDINGS.md`, the claim that validation is "~3.4% of total per-row ingestion time" rests on one remote run of each figure. Give it as a range from several runs, for both machines, or drop the percentage.

## Hypothesis 1: zero consumer-side allocations

1. **High. Windows C1 and C2 only print (`tests/zero_alloc_and_validation.rs:528`, `:577`).** The test passes although `append_row` allocates on every row, so it does not test the hypothesis as the prompt states it. duckdb-rs 1.20001.0 `append_parameter_row` (`src/appender/mod.rs:154`) collects the parameters, the `ToSqlOutput`s and the container slots into three `Vec`s, whatever form the parameters take. Pin what was measured: assert the exact per-row count for C1 and C2 (3 alloc + 1 realloc per row on macOS; say if Linux differs), and print one line that says hypothesis 1 as stated, through `Appender::append_row`, is false, and that it holds for the read path only. The verdict in `FINDINGS.md` is "partly", with that split.
2. **Medium. The windows leave out the real consumer loop.** `07c35de` moved `rx.recv` into window A, which settles the receive. The `schema_id` lookup, dropping the buffer, opening the appender and the flush are still outside every window. Add a window around `drain_with_mode` itself on a channel filled in advance (producers joined, senders dropped), and report total and per-row Rust allocations for it. Say which allocations are once per drain and which are per row.
3. **Wanted, last in priority. Is the allocation inherent, or the wrapper's?** `duckdb::ffi` is public. Add a window D that appends the same rows through the raw C appender (`duckdb_append_int64`, `duckdb_append_varchar_length`, `duckdb_append_blob`, `duckdb_appender_end_row` and so on) from the same borrowed `ValueRef`s, and measure Rust allocations per row. Say how much `unsafe` it needs and whether duckdb-rs gives you the raw connection or you had to open the database through `ffi` yourself. This is a labelled deviation from the prompt, beside `append_row` and not in place of it. If it cannot be done in this crate version, say why.
4. **Record.** The counter sees Rust allocations only. Bundled DuckDB's C++ allocations (including its copy of every string and blob into its own chunk) are invisible. Say so beside every allocation figure.

## Alignment across the queue

5. **No change needed to the test.** Both reviewers agree it proves the in-process claim: the same allocation crosses the channel, the borrowed pointers lie inside it, and a slice offset by one byte is refused. Record plainly in `FINDINGS.md` what it does not show: nothing about a second process, a shared-memory mapping, a socket receive buffer or a frame whose payload starts at an arbitrary offset. In those cases the receiver must place the bytes at an 8-byte-aligned address itself. "Trusted local SHM" in the prompt was not built.

## Corruption and truncation

6. **Medium. The larger truncations are refused for alignment, not content (`:382`, `:386`).** The buffer is 232 bytes; half of it (116) and length minus one (231) put the inferred root at a misaligned address. Add truncations that keep the root aligned (drop 8, 16, 24 … bytes from the end, and from the front).
7. **Medium. Sweep, and count what validation does not catch.** Add (a) every prefix length from 0 to len−1, and (b) for every byte position, a single flipped bit and a whole flipped byte, each into a fresh `AlignedVec`. For each, call only `rkyv::access`. Count rejected and accepted. For each accepted buffer, read every field (it must not crash) and compare with the original message. Report the counts: how many corruptions `rkyv::access` accepted, and of those how many changed a value. Bytecheck checks structure, not integrity, so expect accepted flips in numeric, blob and ASCII bytes: the number is the finding. Never call `access_unchecked` on these.
8. **Settled at `07c35de`.** The named corruptions now print their cause through `rancor::BoxedError`, and deviation 2 records that `rancor::Error` is opaque in a release build. The causes confirm item 6: "half-truncated" and "len-1" are refused as "unaligned pointer", not for their content. Nothing more to do here.
9. **Low. Mutate the root's fields one at a time (`:407`).** Flipping the whole root does not say which check refused it. Corrupt the `values` length alone, then its relative pointer alone.

## Benchmark

10. **Low. Order and scale (`:623`).** Validated always runs first. Alternate the order from run to run. Label the figure "access plus reading every field", which is what it measures. Add a second corpus with large payloads (for example a 1 KiB string and a 4 KiB blob per row) and report both: validation must check UTF-8 over the whole string, so say how each path scales with payload size.

## Hypothesis 2: schema evolution

11. **Medium. No row is shown to have been serialised before the ALTER and appended after it (`tests/schema_evolution.rs:137`).** The only v1 rows guaranteed to arrive after the ALTER are encoded at line 145, after it. Encode every v1 buffer before any v2 message is sent, and make at least one identified v1 buffer sit in the queue behind the first v2 message; assert that row is appended after the ALTER.
12. **Medium. Read-back does not check row identity (`:259`).** Expectations are derived from the returned `row_id`, so 500 copies of one v1 row would pass. Assert the exact ordered sequence of `row_id`s (10000..10499 then 20000..20499) and then each row's values.
13. **Medium. "Altered once" counts episodes, not statements (`src/consumer.rs:174`, `:181`).** One evolution runs two `ALTER TABLE` statements, one per added column. Count both and assert both (1 episode, 2 statements). Record whether DuckDB accepts several `ADD COLUMN` in one statement.
14. **Add a control.** Show the positional check the prompt refers to exists: after the evolution, append an unpadded 5-value row to the 7-column table and assert DuckDB refuses it, quoting the error. Also show what happens if the old appender is kept across the ALTER rather than reopened, if that can be done without poisoning the rest of the test (a separate table or database is fine).
15. **Low. A lost signal hangs the test (`:137`, `:178`).** If the consumer never sets the flag, producer 1 spins while holding a sender and the drain never ends. Give the wait a deadline that fails the test.
16. **Add a case, or record it as untested.** A third schema arriving in flight whose fields are a reordering, or whose new column is not last in the message. The registry maps by name, so it should work: show it or say it was not tested.

## Limitations to record (fix only where it is a few lines)

17. `src/consumer.rs:169`: the registry is updated before the flush and the DDL. A failed `ALTER` leaves plans that expect columns DuckDB does not have, and a failure on the second column leaves half a migration.
18. `src/schema.rs:198`: registering a different definition under an active `schema_id` keeps the old plan and can write values into the wrong columns.
19. `src/schema.rs:201`, `:297`: the dense `Vec` indexed by `schema_id` is what makes the lookup O(1), and it means a large registered id allocates a large table. A message with an unknown id is safe (checked lookup); registration is the exposure.
20. O(1) per field holds for the compiled plan lookup, not for `activate_schema`, which scans columns by name once per new schema.
21. The envelope fields (`producer_id`, `timestamp_us`, `routing_meta`) are read in the benchmark but never written to DuckDB. Say so.
22. Say exactly where `unsafe` appears (file and line) and what each block is for, split into what the prompt's design needs and what only the test's counting allocator needs.

When all of this is done, run `cargo test --release --locked -- --nocapture` at least five times, quote one full output and the spread of the others in `FINDINGS.md`, push, and print `DONE <short sha>`.
