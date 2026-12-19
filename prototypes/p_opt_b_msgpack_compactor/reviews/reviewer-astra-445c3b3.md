Static review of `445c3b3`; no files changed and no Cargo commands run. Paths below are relative to `prototypes/p_opt_b_msgpack_compactor/`. “Read” means established from source, including pinned dependency source where relevant.

1. **High — `src/duckdb_sink.rs:141`: explicit NULLs can become defaults; nil-only batches can also prematurely fix a column’s type. — Read.**

   Claim: all-NULL columns preserve NULL values and defer typing.

   Create `t(id BIGINT, n BIGINT DEFAULT 99)`, then flush `{id:1, n:nil}`. The sink removes the `DataType::Null` column before `INSERT BY NAME`, so DuckDB stores **`n=99`**, not NULL. Including another row with a typed `n` in the same batch changes this outcome: the first row then retains NULL.

   The all-NULL branch at line 163 inserts NULL into the table’s **first column**, regardless of which columns the input names, and leaves other columns to their defaults. Separately, flushing `{n:nil}` into a new table creates `n VARCHAR` at line 177; flushing `{n:7}` afterward stores text, whereas batching both rows produces BIGINT.

   `test_a2_all_null_column_preserves_type` (`tests/prototype_tests.rs:1205`) uses tables without defaults and never starts a new table with an entirely nil-only batch. Round-1 A2 is therefore only partly fixed; `FINDINGS.md:75,108` overstate the result.

2. **High — `src/consumer.rs:55,74–77`: consumer errors discard previously accepted rows without returning a retryable batch. — Read.**

   Claim: transactional borrowed-batch flushing prevents data loss on failure.

   Two concrete sequences:

   - Queue a valid `{id:1}` frame below the threshold, then the malformed frame `b"bad"`. Frame parsing returns through `?`, dropping the compactor and its accepted row.
   - With an existing `t(x SMALLINT)` and threshold two, queue `{x:1}` and `{x:40000}`. Finalization drains both rows; the sink correctly rolls back the failed insert, but the consumer returns only a string error and drops the batch.

   `test_b7_flush_failure_transaction_and_batch_retention` (`:1767`) retains a batch owned by the **test**, calling the sink directly. Its assertions at `:1799–1800` do not establish retention through the consumer. The sink fix works locally; the end-to-end retention claim does not.

3. **High — `src/duckdb_sink.rs:269,302–350`: large integers arriving after DOUBLE lose precision without any loss report. — Read.**

   Claim: lossy numeric widening is explicitly reported.

   Flush `{x:1.5}` first, creating DOUBLE. In a fresh batch, flush `{x:9007199254740993}`. The compactor sees only an integer, so records no promotion. The sink casts it to DOUBLE, storing **9007199254740992**, but its loss-count query runs only when changing an existing BIGINT column to DOUBLE. `lossy_widened_rows` remains empty.

   `test_b8_cross_flush_bigint_to_double_and_alter_cost` (`:1854`) tests only the opposite arrival order. Round-1 B8’s reporting fix misses this path.

4. **Medium — `src/scanner.rs:237–258`: nested JSON conversion silently destroys valid MessagePack values. — Read.**

   Claim: nested payloads are preserved as JSON text.

   A row containing `{x:[NaN,+Infinity,-Infinity]}` becomes `{"x":"[null,null,null]"}` at the conceptual row level: all three distinct floating-point values disappear. The pinned `serde_json::Value` visitor converts non-finite floats to `Value::Null`. A nested map encoded with duplicate entries `{x:{k:1,k:2}}` also silently retains only `k:2` because `obj.insert` overwrites the first value.

   `test_zero_copy_borrowing_and_edge_cases` (`:193–208`) exercises only a nested string array. It cannot substantiate the broader preservation claim or detect either example.

5. **Medium — `src/duckdb_sink.rs:259,488`: timestamps created by the compactor cannot follow its advertised cross-flush fallback policy. — Read.**

   Claim: timestamp-to-VARCHAR conflicts behave consistently inside a batch and across flushes.

   Flush a timestamp extension in `{x:timestamp(...)}` into a new table, then flush `{x:"s"}`. Although the sink created the TIMESTAMP column itself, `is_compactor_managed_type` excludes TIMESTAMP. The second flush therefore attempts `CAST('s' AS TIMESTAMP)` and fails. Putting both rows in one batch succeeds through VARCHAR promotion.

   `test_a3_varchar_representation_parity` explicitly **removes timestamps from its cross-flush input** at `:1364–1389`. Its “timestamp parity” assertion at `:1431` compares against an isolated SQL formatting expression, not schema evolution. The test’s doc comment at `:1320` and the builder’s A3 reply claim a path the test never exercises.

6. **Medium — `src/compactor.rs:488–535,590`: chained promotions make stored values depend on batch boundaries. — Read.**

   Claim: VARCHAR fallback produces equivalent representations across flush boundaries.

   Use rows `{x:42}`, `{x:1.5}`, `{x:"s"}`:

   - One batch promotes `42 → 42.0 → "42.0"`.
   - Flush after the first row, then batch the remaining two: DuckDB converts the stored BIGINT directly to VARCHAR, producing **`"42"`**.

   With `9007199254740993` instead of `42`, the first arrangement loses precision before stringification, while the second preserves the exact integer text.

   A3 tests only individual typed-value-to-string transitions, so its selected cases cannot expose this three-stage sequence.

7. **Medium — `src/compactor.rs:830–847`: an empty-map batch fails finalization after destroying its row count. — Read.**

   Claim: producers can omit fields and accepted rows become a batch.

   Push the valid MessagePack empty map `[0x80]`. It succeeds and increments `row_count`. `finish_batch` then clears the count and calls `RecordBatch::try_new` with no columns. Arrow rejects that construction without an explicit row count. A second finalization returns `None`: the accepted row is gone.

   An empty row followed by a typed row in the same batch works, so this too depends on flush boundaries. None of the 16 tests uses a batch consisting entirely of empty maps.

8. **Medium — `src/scanner.rs:45,426–434`: “complete row” validation accepts and silently ignores trailing bytes. — Read.**

   Claim: the entire supplied row is decoded and validated before mutation.

   Supply:

   ```text
   81 a1 61 01 81 a1 62 02
   ```

   This contains `{a:1}` followed by `{b:2}`. Both decoding routes accept the first map and ignore the suffix. Appending a malformed suffix, such as reserved marker `c1`, is also accepted.

   The pinned `rmp-serde::from_slice` implementation does not check complete consumption, and the low-level scanner does not check its final cursor position. `test_a1_atomic_row_rejection_no_leak` (`:1126–1200`) tests errors **inside** a declared map, not this suffix-validation hole.

9. **Medium — `src/duckdb_sink.rs:157,373`: a failed BEGIN rolls back a transaction owned by the caller. — Read.**

   Claim: rollback undoes the flush transaction.

   Create a table, then use `sink.conn()` to execute `BEGIN; INSERT INTO t VALUES (123)`. Call `flush_batch` with any nonempty valid batch. DuckDB rejects the nested BEGIN, but the unconditional error handler executes ROLLBACK anyway, discarding the caller’s earlier insert.

   B7 always starts in autocommit mode. Its successful rollback test does not exercise transaction ownership.

10. **Medium — `src/duckdb_sink.rs:125,239–248`: the staged cache can commit a schema that never existed and subsequently alter a protected user column. — Read.**

    Claim: cached schema and existing user types remain authoritative across flushes.

    Concrete sequence:

    - Create `t(id INTEGER)` and flush once to populate the cache.
    - Through the exposed connection, execute `ALTER TABLE t ADD COLUMN n SMALLINT`.
    - Flush `{id:2,n:1}`. The cache does not know `n`; `ADD COLUMN IF NOT EXISTS n BIGINT` does nothing, but the cache records **BIGINT**.
    - Flush `{id:3,n:1.25}`. Believing it owns a BIGINT column, the sink executes `ALTER n ... DOUBLE`, changing the user’s SMALLINT declaration.

    Staging makes cache updates transactional; it does not make the cached schema accurate. A6 and B7 never change the catalog after the sink has cached it.

11. **Medium — `src/consumer.rs:63–65`: rejected rows can indefinitely postpone a timeout flush. — Read.**

    Claim: buffered rows flush when the configured timeout elapses.

    Queue one valid row, then keep the channel supplied with duplicate-key rows or frames naming the wrong table. Each rejection executes `continue` before the deadline check. After the deadline, `recv_timeout(Duration::ZERO)` still receives queued messages, so this can continue indefinitely while the sender remains active.

    `test_b1_timeout_flush_without_threshold` (`:1704–1762`) sends valid rows and then leaves the channel idle. It proves an idle timeout path, but not this busy rejection path. Its two-second receive allowance also permits a one-second implementation to pass despite configuring 80 ms.

12. **Medium — `src/scanner.rs:139–143`: valid timestamp96 boundary values are misclassified or become infinity. — Read.**

    Claim: standard timestamp extensions become corresponding finite microsecond timestamps.

    Two valid timestamp96 payloads expose gaps:

    - `seconds = 9_223_372_036_854`, `nanoseconds = 775_807_000` produces `i64::MAX` microseconds. DuckDB’s Arrow import copies that value directly into TIMESTAMP, where it means **positive infinity**, not the finite MessagePack instant.
    - `seconds = -9_223_372_036_855`, `nanoseconds = 224_194_000` has a representable result of `i64::MIN + 2`. The intermediate checked multiplication underflows before the positive fractional part is added, so the decoder returns an unknown `Ext` instead.

    `test_a5_msgpack_ext_timestamp_and_unknown_ext` (`:1508–1579`) checks ordinary dates, including a negative date, but neither boundary. This finding excludes the already-disclosed submicrosecond truncation.

13. **Medium — `src/compactor.rs:466,780`: valid rows can panic before the default flush threshold. — Read.**

    Claim: after validation, appends are infallible.

    Append 32,768 rows, each containing a 65,536-byte string in the same column, with the default 50,000-row threshold. The column reaches 2³¹ bytes. `StringBuilder` uses signed 32-bit offsets; its pinned Arrow implementation calls `expect("byte array offset overflow")`. Binary columns have the same limit.

    This is a deterministic builder limit, not merely a hypothetical allocation failure. The throughput test uses short strings and a row-count threshold, so it cannot expose the panic.

14. **Medium — `tests/prototype_tests.rs:91–2237`: the 16 passing tests provide uneven evidence; several advertised properties are unasserted or unexercised. — Read.**

    This is the complete test audit. “Non-vacuous” means the assertions genuinely establish the stated fixture, not every possible input.

    | Test and lines | Assessment and exposing case |
    |---|---|
    | `test_zero_copy_borrowing_and_edge_cases`, **91–215** | Pointer-range and literal payload assertions genuinely establish borrowing for the tested strings/binary. Nested coverage is only a string array; nested non-finite floats and duplicate maps expose finding 4. Unknown extensions are covered separately by A5. |
    | `test_heterogeneous_sparse_schema_union`, **528–531**, helper **232–521** | Reordering and actual producer switches are asserted. **Flush counts are only printed** at 516–519: disabling threshold flushing would still allow both runs to pass after final flushing. Aggregate checks plus selected rows do not prove exact table parity: swapping `col_b` between unsampled IDs **200001 and 200002** preserves every asserted aggregate and spot check. |
    | `test_sparse_watermark_o_present_fields_scaling`, **541–778** | The hot-subset timing ratio is a meaningful regression check. It does not establish general O(present-fields), which the write-up now acknowledges. Batch assertions at 666–707 check dimensions, not values/null placement; DuckDB checks only count. A column present, absent for several rows, then present again could be zero-filled or misaligned without failing these assertions. |
    | `test_multi_flush_schema_evolution`, **782–956** | **Non-vacuous for its fixture.** It checks flush-related behavior, schema, and every expected row’s columns and NULLs. No vacuous assertion gap found in its four-flush example. |
    | `test_type_conflict_promotion`, **960–1064** | **Non-vacuous for its two tested transitions.** Promotion records, SQL types, and all 502 output rows are checked. It does not test the three-stage sequence in finding 6. |
    | `test_int64_above_2_pow_53_widening_precision_loss`, **1068–1122** | It genuinely observes rounding, but input and expected boundary both derive from `MAX_EXACT_F64_INT`. Changing that implementation constant to `1 << 54` would still satisfy these selected assertions. Literal `9007199254740993` and exactly representable `9007199254740994` would distinguish the real boundary and classification issue. |
    | `test_a1_atomic_row_rejection_no_leak`, **1126–1200** | **Non-vacuous** for duplicate keys, truncated maps, invalid keys, and subsequent-row integrity. It misses trailing bytes after a complete map: finding 8. |
    | `test_a2_all_null_column_preserves_type`, **1205–1318** | Meaningful schema/value assertions for its default-free tables. It omits both an initial wholly nil-only batch and an existing column with a default: finding 1. |
    | `test_a3_varchar_representation_parity`, **1323–1440** | Meaningful comparisons for its selected DOUBLE/BLOB/BOOLEAN values. The claimed timestamp cross-flush path is removed from the input; the assertion substitutes standalone SQL formatting. Restore timestamp rows to expose finding 5; add integer→float→string to expose finding 6. |
    | `test_a4_case_colliding_keys_fold_and_merge`, **1445–1503** | **Non-vacuous compactor folding/duplicate test.** Both cross-flush Arrow schemas have already been lowercased, so it does not test sink catalog case matching. A pre-existing `"ID" INTEGER` column exercises that distinction. A row with more than 16 fields and a final case collision exercises the separate hash-set duplicate path, currently untested. |
    | `test_a5_msgpack_ext_timestamp_and_unknown_ext`, **1508–1579** | **Non-vacuous** ordinary timestamp32/64/96 and unknown-extension borrowing/value checks. It misses the timestamp96 boundary inputs in finding 12. |
    | `test_a6_user_provided_table_preserved_and_cast_errors`, **1585–1699** | **Non-vacuous** for the declared INTEGER/TIMESTAMP/SMALLINT fixture: checks catalog, rejected casts, and final rows. Catalog changes after caching are absent; finding 10 exposes that gap. |
    | `test_b1_timeout_flush_without_threshold`, **1704–1762** | Genuinely proves an idle timeout flush while the sender remains connected. It neither bounds latency near 80 ms nor exercises continued rejected traffic: finding 11. |
    | `test_b7_flush_failure_transaction_and_batch_retention`, **1767–1849** | DDL rollback and subsequent cache recovery assertions are meaningful. Batch dimensions after passing immutable `&RecordBatch` chiefly restate the ownership contract; they do not prove consumer retention. Findings 2 and 9 supply missing scenarios. |
    | `test_b8_cross_flush_bigint_to_double_and_alter_cost`, **1854–1948** | Genuinely checks BIGINT-first rounding and its report, but shares the implementation boundary constant and omits DOUBLE-first arrival. The million-row ALTER experiment checks row counts, not converted values. Findings 3 and 15 expose the reporting gaps. |
    | `test_compactor_throughput`, **1972–2237** | Provides real measurements for its fixed fixture; it is not a size/performance acceptance gate. Sink correctness is checked using count and `SUM(event_id)`; the other nine columns can be corrupted while it passes. Replacing IDs 1000001 and 1000003 with two copies of 1000002 also preserves both checks. The Appender comparison checks only count. |

15. **Low — `FINDINGS.md:76–89`; `src/compactor.rs:444–460`; `src/duckdb_sink.rs:269–281`: “lossy rows” includes integers represented exactly. — Read.**

    Claim: integers with magnitude greater than 2⁵³ cannot be represented exactly, and the reported count measures actual loss.

    **9007199254740994 = 2⁵³+2 is exactly representable as f64**, yet both the in-batch range test and cross-flush SQL query label it lossy. The range identifies values outside the interval where *every* integer is exact; it does not identify which individual integers lose precision.

    Both precision tests select odd values that really do round. Neither distinguishes a conservative risk count from an actual loss count.

16. **Low — `FINDINGS.md:20,29,36`; `tests/prototype_tests.rs:734–755,2093`: several measurement labels exceed what was measured. — Read.**

    - **12,101,632 bytes is the sum of two 50,000-row batches**, accumulated at line 2093. It is not a measured single 100,000-row batch or peak live memory.
    - Values computed using division by `1024²` are **MiB**, although the output and write-up label them MB.
    - Sparse “total ns/row” adds separately computed medians and divides finalization by 5,000, although the finalized batch contains 5,001 rows. It excludes the seed row’s setup and is not the median total duration of processing the complete batch.
    - The “~14× faster than naive” spread comparison uses random-column watermark input against the naive **hot-column** workload. It is not a matched-input algorithm comparison.

    These do not erase the measurements, but they require narrower labels and comparisons.

I would retain **Hypothesis 1: PARTLY HELD**, scoped to the measured event fixture; the row/frame distinction and borrowing evidence are sound. I would retain **2a: PARTLY HELD** and the wide-table failure in **2b**, while narrowing moderate-width success to the tested nonempty, bounded-size cases. I would change **2c from HELD to PARTLY HELD**: ordinary transactional schema evolution is demonstrated, but NULL/default corruption, unreported numeric loss, batch-dependent promotions, and failed timestamp evolution contradict general loss-preserving behavior. The broader “never drops data” claim is unsupported and has concrete counterexamples.