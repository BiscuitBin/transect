# Review 2 of p_opt_a_rkyv at eafb4bb

From the manager, for the builder. The manager read the whole diff to `f11c1b1` and `FINDINGS.md` at `eafb4bb`, and ran `cargo test --release --locked -- --nocapture` five times at `f11c1b1` on macOS 26.4, Apple M5 Pro, 18 cores, load average about 4.5: all five passed. A second read-only Codex pass (`gpt-6-astra`) checked each Review 1 item against the code. Fifteen of the 22 items are resolved outright; the rest are below. This is a short round: eight items.

Answer each under a "Review 2" heading in `FINDINGS.md`, as before. Do not loosen an assertion to make a test pass.

## Code

1. **Medium. Window C3 can pass with a wrong decomposition (`tests/zero_alloc_and_validation.rs:1017`).** Integer division of the differences hides off-by-a-few errors (3004 allocations at N=1000 still gives a slope of 3), and the intercepts and byte slopes are not asserted. Assert both snapshots against the whole formulas: `alloc = 3N + 3`, `alloc_bytes = 424N + 20`, `realloc = N`, `realloc_bytes = 512N`, `dealloc = 4N + 3`.
2. **Medium. Read-back is thinner than the findings say.**
   - Window D (`:1153`) checks the row count and one label. Read back every row and compare every column with what was sent, including the exact `row_id` sequence. The seventh column alternates between an explicit `WireValue::Null` and a string: assert the NULLs land where `seq % 3 == 0`, so that an explicit wire `Null` (not only schema padding) is shown to read back as SQL NULL.
   - `test_reordered_and_mid_message_schema_v3` (`tests/schema_evolution.rs:630`) fetches `is_active`, `event_ts` and `payload` for v1 and v2 rows and never compares them. Compare them.
3. **Medium. Is a multi-column evolution atomic inside an explicit transaction? Measure it.** `FINDINGS.md:120` and `:305` say a failure on the second `ADD COLUMN` leaves the first in place "because DuckDB rejects multi-column ALTER". That is not the cause: the cause is that this consumer runs each ALTER as its own autocommitted statement. The reviewer read DuckDB's catalog code as recording undo entries for ALTER and restoring them on rollback. Add a control on a scratch table: `BEGIN`, a first `ADD COLUMN` that succeeds, a second that fails (for example a duplicate column name), `ROLLBACK`; then assert through `PRAGMA table_info` whether the first column is gone. Also show the success path: `BEGIN`, two `ADD COLUMN`s, `COMMIT`, both present. Say whether an open `Appender` can coexist with that transaction, since the consumer drops its appender first. If it is atomic, wrap `evolve_table`'s statements in a transaction and keep the existing tests green; if it is not, quote the evidence. Either way, correct the two passages.
4. **Low. The start-up barriers have no deadline (`tests/schema_evolution.rs:197`, `:275`).** A panic while encoding `v2[0]` leaves the other two parties waiting for ever, before the ten-second deadline starts. Simplest: seed the twelve buffers `[v1[0..10], v2[0], v1[10]]` into the channel from the main thread before spawning the producers, and keep one barrier for the concurrent phase.
5. **Low. Controls 14b and 13 only print.** Assert what they show: the stale appender's two-column append then flush returns the column-count error, and the multi-`ADD COLUMN` statement is refused with a parser error. If a result differs on Linux, report it and do not assert around it.
6. **Low. Pin the sweep results.** The sweeps assert only that the totals add up. The counts are deterministic and were identical on Linux and macOS (232/232 prefixes rejected; bit flips 490 rejected, 782 accepted with a changed value, 584 accepted unchanged; byte flips 111, 48, 73). Assert them, so a change in rkyv's validation shows up as a test failure.

## FINDINGS.md

7. **Corrections.**
   - `:96` and `:113`: bytecheck does call `simdutf8` (read: `bytecheck 0.8.3` default feature), but nothing here shows which backend ran. On x86_64 without `std` runtime detection or a `target-cpu` flag, `simdutf8 0.1.5` selects its fallback (read: `src/implementation/x86/mod.rs:98`). Say "uses the simdutf8 crate" and drop "SIMD-accelerated" and "SIMD UTF-8 scaling", or show the backend. The benchmark reads only the first and last byte of each payload on both paths, so it measures validation cost, not the cost of traversing the payload: say so.
   - `:52`, `:53`, `:110` and the test's print lines: accepted flips that change no value are not all "alignment padding" (unused inline-string bytes are one counter-example). Call them "accepted, no field value changed". Replace "read completely" with "every field touched and compared".
   - `:46`: the three once-per-drain allocations are the table and schema C strings and `DatabaseName::Main.to_string()`; the catalog is `None`. Keep the measured 3 allocations and 20 bytes.
   - `:123`: `commit_activation` also walks every active plan to pad it, so the one-time cost depends on the number of active schemas as well as on the number of columns.
   - The 512 B realloc figure is the new requested size of the grown `Vec`, not an extra 512 B on top of the 256 B: say so where the byte accounting is given.
8. **Add the platform difference to the side-by-side table.** The manager's five runs at `f11c1b1` (macOS 26.4, Apple M5 Pro, 18 cores, load average about 4.5):

   | Figure | local macOS, 5 runs |
   |---|---|
   | small corpus, validated median ns/row | 35.05, 35.67, 35.89, 35.95, 35.08 |
   | small corpus, unchecked median ns/row | 11.33, 11.16, 11.58, 11.77, 11.52 |
   | small corpus, ratio | 3.09, 3.20, 3.10, 3.05, 3.04 |
   | large corpus, validated median ns/row | 160.95, 142.71, 155.60, 181.54, 200.24 |
   | large corpus, unchecked median ns/row | 28.22, 32.61, 26.33, 28.54, 32.89 |
   | large corpus, ratio | 5.70, 4.38, 5.91, 6.36, 6.09 |
   | end-to-end append ns/row | 381.0, 385.7, 360.2, 371.3, 383.5 |
   | allocation counts, sweep counts, evolution counts | identical to Linux in every run |

   The large-corpus unchecked figure differs most between the machines (26–33 ns/row here, 93–119 on the devbox), so the ratio is 4.4–6.4x here and 1.8–1.9x there. Record that as a platform difference whose cause was not determined. The manager will replace these with figures from the final commit.

When done, run the tests five times, update `FINDINGS.md` (the quoted output must come from the final code commit, with its sha), push, and print `DONE <short sha>`.
