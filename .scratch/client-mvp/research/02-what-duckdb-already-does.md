# Research sweep 2: What DuckDB already does

- **Question:** what the bundled engine and the `duckdb` crate guarantee, so that less is built and tested here.
- **Who ran it:** one remote Antigravity session (`agy --remote-agent`, Gemini 4 Neon, high), on 2026-12-18 UTC (2026-12-17, US Pacific), briefed by Claude Fable 5.2. The maintainer asked for the wide first searches to be run this way. The session used subagents of its own.
- **The brief:** `briefs/common.md` followed by `briefs/02-what-duckdb-already-does.md`. It names no project and no person.
- **What this file is:** the session's report, word for word, below the line. Its "Measured" and "Read" labels, its fit verdicts and its "My read" paragraphs are the session's own. SHA-256 of the report as fetched: `0255db29c3d1f8f95b0e4a526dab0d61e02d5e27ad0ab6ba1099fcc833f772dd`.
- **How far to trust it:** nothing here is a decision, and nobody has reviewed the report as a whole. The plan uses a claim from it only after checking that claim. `README.md` beside this file lists each claim the plan uses, how it was checked and what was found.

---

# Sweep 2: What DuckDB Already Does for Us

**Date:** 2026-12-18
**Engine:** DuckDB `2.0.1` ([`duckdb/duckdb` `v2.0.1`](https://github.com/duckdb/duckdb/tree/v2.0.1), commit `8d78114e90a53823803660bf821f6073ac87da8c`)
**Rust crates:** `duckdb` `1.20001.0` & `libduckdb-sys` `1.20001.0` ([`duckdb/duckdb-rs` `v1.20001.0`](https://github.com/duckdb/duckdb-rs/tree/v1.20001.0), commit `e3b2d244c90e9074db5e4af635bad58ab469b672`), features `bundled` and `appender-arrow`
**Measurement environment:** Linux x86_64 (4 vCPU, `overlay` fs), Python 3.12.16 (`duckdb==2.0.1` + `pyarrow==26.0.1`; `duckdb==1.2.2`), `rustc 1.100.0` / `cargo 1.100.0`

---

## Summary Table

| Question | Leading candidates / mechanisms | The one fact that matters most |
| --- | --- | --- |
| **1. The appender** | Explicit `Transaction` (`DropBehavior::Rollback`) + `Appender::append_record_batch` + explicit `flush()?` before `tx.commit()?` | `flush()` is atomic per flush, but auto-commit commits partial 204,800-row chunks, `duckdb-rs` flushes prior buffered chunks on mid-batch `duckdb_append_data_chunk` errors, and a forgotten `flush()?` swallowed in `Drop` makes `COMMIT` silently roll back and return `Ok(())`. |
| **2. Durability & a killed process** | Checksummed WAL v2 (`fdatasync`/`fsync` per commit) + CoW dual-header (`h1`/`h2`) checkpoint | Every committed transaction syncs `.wal` and survives `SIGKILL` (including mid-checkpoint), **but** reopen replays `.wal` in memory without deleting it, 0-byte files fail to open, and `bundled` (`cc`) omits `DUCKDB_HAVE_FDATASYNC` (uses `fsync` on Linux). |
| **3. A closed file is one whole file** | Explicit `CHECKPOINT` / `FORCE CHECKPOINT` (or `DETACH`) -> drop sole `Connection` -> verify no `.wal` | `duckdb_close` returns `void` and `AttachedDatabase::Close(TRY_CHECKPOINT)` **silently swallows** checkpoint failures — closing the connection alone is not an error-checked seal before HTTP PUT. |
| **4. Size on disk** | OS `stat` (`std::fs::metadata`) on `<db>` + `<db>.wal` (default `BUFFERED_IO`) | `os.stat` is ~90× faster (8 µs vs 724 µs) and exact; `PRAGMA database_size` omits the 12 KiB header, rounds to 1-decimal strings, and can over-report >2× after tail truncation + reopen (`IO_MODE='MMAP'` creates a 256 GiB sparse file). |
| **5. Limits on the host** | `threads=1` + `async_threads=0` + `allocator_background_threads=false` + `memory_limit` (16–64 MiB) + capped `temp_directory` | `threads=1` alone still spawns `min(4 * cores, 256)` OS threads via `async_threads` (17 threads on 4 cores); only adding `async_threads=0` gives 0 DuckDB background threads, and `memory_limit` does **not** cap `Appender` buffers or process RSS. |
| **6. Lock-down** | Open-time `Config`: `temp_directory` first, then `enable_external_access=false`, `autoinstall/autoload=false`, `allow_community/unsigned=false`, `allow_extension_repositories=forbidden`, `lock_configuration=true` | Open-time `enable_external_access=false` auto-whitelists the main `.db`/WAL/checkpoint/recovery paths + `temp_directory` (blocking file `ATTACH`/external I/O), whereas `disabled_filesystems='LocalFileSystem'` fails at open time and breaks WAL commits; crates.io `bundled` still compiles in `httplib` & `loadable_extensions` (and omits `parquet`/`json`/`icu`). |
| **7. Pinning the storage version** | Open-time `storage_compatibility_version='v1.2.0'` (for `1.2.2` readers) or default `'latest'` (`v2.0.0`) | DuckDB `2.0.1` broke 1.x defaults by writing format `v2.0.0` (version `69`, main header `999`), unreadable by `< 2.0.0`; pinning `v1.2.0` (`65`) restores `1.2.2` reads while keeping `ZSTD`/`Roaring`, but `2.0.1` fails to gate `TIME_NS` on write (`1.2.2` crashes on read). |
| **8. One row per key without index** | Rust/SQL-deduped `TEMP TABLE` + `DELETE ... USING` + `INSERT` in one tx (`IS NOT DISTINCT FROM`); `MERGE INTO` runner-up | `INSERT OR REPLACE` errors without PK/UNIQUE, `=` / `MERGE USING (...)` duplicates `NULL` keys, and DuckDB `2.0.1` neither rejects nor deduplicates intra-batch duplicate keys (even in `MERGE INTO`, contradicting the 2.0 docs). |
| **9. Many files in one process** | One `:memory:` `DatabaseInstance` + `ATTACH`/`DETACH` (vs separate `Connection::open` per file) + dedicated non-DuckDB folder lock | Reusing one `:memory:` instance is 13–14× faster on RO scans (1.80 vs 26.07 ms) and avoids 19 threads/instance (though incompatible with SQL `ATTACH` under `enable_external_access=false`); DuckDB's `fcntl(F_SETLK)` lock silently drops if **any** fd to that inode closes in the same process, disqualifying it as a claim lock. |
| **10. Threads and stuck calls** | Dedicated writer thread owning `Connection` (`Send`, `!Sync`) + `Arc<InterruptHandle>` (`Send + Sync`) | `interrupt()` only flips an atomic enum — it **cannot** wake a thread blocked in `write`/`pwrite`/`read`/`fsync`, can misreport a completed `COMMIT`/`CHECKPOINT` as `InterruptException`, and a stuck thread pins `DatabaseInstance` and the file lock until the OS returns or the process exits. |
| **11. When the disk fails** | Treat `FATAL`/invalidation as drop-and-reopen; explicit `flush()` + `CHECKPOINT` before seal | `ENOSPC`/`EFBIG` on WAL `write()` rolls back and truncates `.wal` cleanly (DB stays usable), whereas any primary-DB `CHECKPOINT` error or POSIX `fsync` `EIO` invalidates the entire `DatabaseInstance` (and `< 100 KB` failed autocheckpoints **did** land in `.wal`, while `>= 100 KB` did not). |
| **12. Arrow types** | `Appender::append_record_batch` (`appender-arrow`) preceded by explicit Rust schema & timestamp-range validation | `append_record_batch` ignores the target table schema, scales all tz-aware timestamps to `TIMESTAMPTZ` (us) with a panic-on-`Err` cast, skips checks on 0-row batches, and DuckDB's `DefaultTryCast` **silently coerces** mismatches (including `TIMESTAMPTZ <-> TIMESTAMP` without session TZ and all-null unimplemented casts). |
| **13. Receiver-side checks as SQL** | Lock down after `ATTACH (READ_ONLY)` -> `duckdb_schemas`/`views`/`tables` -> `duckdb_columns()` -> `SELECT version LIMIT 2` -> `IS NULL LIMIT 1` (or `COUNT(*) FILTER`) + `SELECT DISTINCT` count | `IS NULL LIMIT 1` folds to zero-scan via `BaseStatistics.has_null` (~0.6–1.1 ms) but trusts persisted stats; uniqueness always runs a full `Hash Group By` (~17–26 ms / 500k rows) even with a `PRIMARY KEY`; `duckdb_columns()` includes and binds views unless gated first. |
| **14. Building it** | Native `manylinux_2_28_{x86_64,aarch64}` (`gcc-toolset-14`) + macOS `arm64` (`MACOSX_DEPLOYMENT_TARGET=11.0`), `default-features = false, features = ["bundled", "appender-arrow"]` | `bundled` (`cc`) is a 305-TU `-std=c++17` unity build linking `libstdc++.so.6` dynamically; `auditwheel`/`maturin` whitelists `libstdc++.so.6` (`GLIBCXX <= 3.4.24`) and **never vendors it**, so `wolfi-base` + `apk add python-3.x` fails to import unless `apk add libstdc++` (or `chainguard/python`) is used. |

---

## Crate & Package Metadata

| Package | Pinned / Latest | Release Date | MSRV / Python | Licence | Transitive Deps (`cargo tree` / `cargo metadata`) | Uses `unsafe` | Upkeep |
| --- | --- | --- | --- | --- | --- | --- | --- |
| [`duckdb`](https://crates.io/crates/duckdb/1.20001.0) | `1.20001.0` (= latest) | 2026-11-20 | Rust `1.88` (ed. 2024) | `MIT` | `default-features = false, features = ["bundled", "appender-arrow"]`: **119** crates in `cargo tree` (**87** normal; 127 across all target cfgs in `cargo metadata`, incl. `arrow 60.2.0` `Apache-2.0`); with default features ON: **142** crates (pulls `ureq`/`rustls`/`aws-lc-rs`/`ring`/`log`) (**Measured**, `cargo 1.100.0`, `2026-12-18`). All 127 crates under `default-features = false` satisfy the allowed licence list (`r-efi` has `MIT OR Apache-2.0 OR LGPL-2.1-or-later`; `ryu` has `Apache-2.0 OR BSL-1.0` — both have allowed branches). | Yes (C FFI + raw pointers + 8 `unsafe impl Send/Sync`) (**Read**) | Active (`duckdb/duckdb-rs`, released in lockstep with DuckDB `v2.0.1`; fixed GNU `ld` static extension linking from `1.20000.0`, [`#920`](https://github.com/duckdb/duckdb-rs/issues/920)) |
| [`libduckdb-sys`](https://crates.io/crates/libduckdb-sys/1.20001.0) | `1.20001.0` (= latest) | 2026-11-20 | Rust `1.88` (ed. 2024) | `MIT` | Included above; vendors `duckdb.tar.gz` (`v2.0.1`, `8.5 MiB`, `MIT`) (**Read**) | Yes (bindgen C FFI) (**Read**) | Active (lockstep with `duckdb`) |
| `duckdb` (PyPI) | `2.0.1` / `1.2.2` | — | Python 3.12 tested | `MIT` | Wheel links `core_functions`, `icu`, `json`, `parquet`, `jemalloc` (**Measured** `2026-12-18`) | C++ extension | Official DuckDB Python binding |

---

## 1. The appender

### Mechanism, visibility, durability, and flush atomicity

| Aspect | Behavior (`duckdb` 1.20001.0 `appender-arrow`, DuckDB 2.0.1) | Evidence (`2026-12-18`) |
| --- | --- | --- |
| `append_record_batch` path | Maps Arrow fields to `LogicalTypeHandle`, slices `RecordBatch` by `duckdb_vector_size()` (`2048`), copies into `DataChunkHandle`, calls `duckdb_append_data_chunk` -> `result_from_duckdb_appender`. | **Read** [`src/appender/arrow.rs#L30-L62`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/appender/arrow.rs#L30-L62); **Measured** (`duckdb_vector_size() == 2048`, C API via `ctypes`). |
| Buffering & auto-flush | Buffers chunks in heap `ColumnDataCollection` (`Allocator::DefaultAllocator()`, no byte cap in C API v1). Auto-flushes inside `AppendDataChunk` at `DEFAULT_FLUSH_COUNT = 204,800` rows (`STANDARD_VECTOR_SIZE * 100`). | **Read** [`appender.hpp#L33`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/include/duckdb/main/appender.hpp#L33), [`appender.cpp#L354-L392,L509-L512`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/appender.cpp#L354-L392); **Measured** (C API: 204,799 invisible -> 204,800th auto-flushed). |
| What `Flush()` runs | Builds `INSERT INTO <tbl>[(cols)] FROM __duckdb_internal_appended_data` (`ColumnDataRef` CTE) and calls `ClientContext::Append` -> `ClientContext::Query`. | **Read** [`appender.cpp#L591-L629`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/appender.cpp#L591-L629), [`client_context.cpp#L1387-L1390`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/client_context.cpp#L1387-L1390). |
| Visibility | Auto-commit: invisible while buffered; visible to all connections after `flush()`, `Drop`, or 204,800-row auto-flush. Explicit tx: after flush/auto-flush, visible to **same connection only** until `COMMIT`. | **Read** [`client_context_execution.cpp#L50-L52,L106-L122`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/client_context_execution.cpp#L50-L52); **Measured** (C API). |
| Durability | Durable at **transaction commit** (auto-commit flush or explicit `COMMIT`), never on buffered append or explicit-tx flush. | **Read** [`duck_transaction_manager.cpp#L312-L481`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/transaction/duck_transaction_manager.cpp#L312-L481); **Measured** (`os._exit(0)`: `autocommit_no_flush` -> 0, `autocommit_flush` -> 3, `tx_flush_no_commit` -> 0, `tx_flush_commit` -> 3). |
| Atomicity of one flush | **Atomic per single `Flush()`**: rolls back on error (and invalidates explicit tx under `ALL_ERRORS_INVALIDATE_TRANSACTION`). **Not atomic for >204,800 rows in auto-commit**: earlier auto-flushes already committed. | **Read** [`client_context.cpp#L450-L458`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/client_context.cpp#L450-L458), [`settings.hpp#L1095-L1109`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/include/duckdb/main/settings.hpp#L1095-L1109); **Measured** (101-chunk failing on chunk 100: 204,800 committed in auto-commit, 0 in explicit tx). |

### Explicit transactions & multi-table atomic commits

- **Joins active transaction at flush time (**Read** + **Measured**, `2026-12-18`):** `Appender` does not start a transaction; `FlushInternal` joins whatever transaction is active when `flush()` runs (even if created before `BEGIN`).
- **Multiple tables in one transaction (**Read** + **Measured**, `2026-12-18`):** `Transaction<'conn>` derefs to `Connection` ([`src/transaction.rs#L45-L143`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/transaction.rs#L45-L143)). Two appenders (`tx.appender("a")?`, `tx.appender("b")?`) can coexist, interleave appends/flushes (including >204,800-row auto-flushes), drop before `tx.commit()?`, and commit or roll back atomically.
- **Critical silent-rollback pitfall (**Read** + **Measured**, `2026-12-18`):** `Drop for Appender` discards `duckdb_appender_destroy`'s return code ([`src/appender/mod.rs#L332-L340`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/appender/mod.rs#L332-L340)). When a flush fails inside an explicit transaction, the transaction is invalidated — and `ClientContext::RunTransactionStatementInternal` **silently converts `COMMIT` into `ROLLBACK` and returns `DuckDBSuccess`** ([`client_context.cpp#L1239-L1243`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/client_context.cpp#L1239-L1243)). Dropping an unflushed failing appender and calling `tx.commit()?` returns `Ok(())` with **0 rows committed across all tables**.

### What a failed append or flush leaves behind

| Failure point | Appender handle & buffer | Auto-commit state | Explicit tx state | Evidence (`2026-12-18`) |
| --- | --- | --- | --- | --- |
| 1. Arrow field -> `LogicalType` fails | Handle stays **alive**; prior buffered rows stay and flush on `Drop`. | Unchanged until later flush/`Drop`. | Tx stays **valid**. | **Read** [`src/appender/arrow.rs#L35-L39`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/appender/arrow.rs#L35-L39). |
| 2. Arrow slice `k > 0` -> `DataChunk` fails | Handle stays **alive**; slices `0..k-1` stay buffered and flush on `Drop`. | Earlier auto-flushes committed; `0..k-1` commit on `Drop`. | Slices `0..k-1` buffered/local; tx stays **valid**. | **Read** [`src/appender/arrow.rs#L46-L58`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/appender/arrow.rs#L46-L58). |
| 3. `duckdb_append_data_chunk` fails (col count or cast on slice `k > 0`) | **`duckdb-rs` surprise:** `result_from_duckdb_appender` calls `duckdb_appender_destroy` *without* `duckdb_appender_clear`; `BaseAppender::Close()` sees `column == 0` and **calls `Flush()`** on prior buffered rows, then frees/nulls `self.app`. | **Prior buffered rows are flushed and committed despite `Err`!** | **Prior buffered rows flush into open tx, which stays VALID!** Caller must explicitly roll back. | **Read** [`src/error.rs#L301-L312`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/error.rs#L301-L312), [`appender.cpp#L362-L387,L754-L758`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/appender.cpp#L754-L758); **Measured** (C API: 2,048 rows committed / kept in valid tx; `duckdb_appender_clear` avoids it -> 0 rows, but `duckdb` 1.20001.0 does not wrap it). |
| 4. `flush()` or 204,800-row auto-flush fails (`NOT NULL`, etc.) | `BaseAppender::Flush()` resets `collection` in `catch (...)`; `duckdb-rs` destroys & nulls `self.app`. | Failing flush rolls back; earlier auto-flushes remain committed. | Tx **invalidated/aborted**; `ROLLBACK` (or `COMMIT`) discards all writes across all tables. | **Read** [`appender.cpp#L418-L426`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/appender.cpp#L418-L426), [`src/error.rs#L280-L312`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/error.rs#L280-L312); **Measured** (C API). |

- **Promises** ([data/appender](https://duckdb.org/docs/2.0/data/appender), [c/appender](https://duckdb.org/docs/2.0/clients/c/appender), [rust/data_import](https://duckdb.org/docs/2.0/clients/rust/data_import), `2026-12-18`): Uses connection's active transaction; buffers until flush / 204,800 rows / close; checks constraints at flush time.
- **Does NOT promise:** Whole-batch atomicity in auto-commit; discarding prior buffered slices on `duckdb_append_data_chunk` error in `duckdb-rs`; `COMMIT` returning an error on an aborted tx; memory-bounded or spilling C API appender buffers.
- **Repeat in Rust `duckdb` 1.20001.0:** Verify mid-batch `DefaultTryCast` flush-on-destroy in `append_record_batch`, two simultaneous `Appender`s on `&Transaction` with `DropBehavior::Rollback`, and silent rollback when dropping an unflushed failing appender before `tx.commit()`.

**My read:** Wrapping every multi-table or multi-chunk batch in an explicit `Transaction` (`DropBehavior::Rollback`), calling `flush()?` explicitly on every `Appender`, and rolling back the whole transaction on *any* `Err` from `append_record_batch` or `flush` closes every gap above. The cost is holding uncommitted rows in transaction-local storage until `tx.commit()?` (actually reducing fsync count vs per-chunk auto-commits) while avoiding custom staging or cross-table rollback machinery.

---

## 2. Durability and a killed process

### WAL, commit sync, and checkpoint triggers

| Mechanism / Setting | Behavior & Default (`2.0.1`) | Evidence (`2026-12-18`) |
| --- | --- | --- |
| WAL format (`v2` plain / `v3` enc) | Unchecksummed header (`WAL_VERSION`, `db_identifier`, `checkpoint_iteration`) + framed entries `(uint64 size, uint64 checksum, payload)`; commit appends `WALType::WAL_FLUSH` and syncs. | **Read** [`write_ahead_log.cpp#L564-L576`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/write_ahead_log.cpp#L564-L576). |
| Commit sync (`fsync_mode`) | Default `STANDARD`: Linux `fdatasync(fd)` (if `DUCKDB_HAVE_FDATASYNC`, else `fsync(fd)`), macOS `fsync(fd)`. `FULL`: macOS `F_FULLFSYNC` (same as `STANDARD` on Linux). `NONE`: no sync. `EIO` -> `FatalException`. **No parent-directory `fsync`.** | **Read** [`local_file_system.cpp#L829-L863`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/common/local_file_system.cpp#L829-L863), [I/O docs](https://duckdb.org/docs/2.0/data/io); **Measured** (`strace` on Python 2.0.1): 1 `fdatasync` on DB create, 1/commit (`.wal`), 3/`CHECKPOINT` (`.wal`, `.db` pre-header, `.db` post-header), 0 on parent dir. |
| Auto-checkpoint | `checkpoint_threshold` (alias `wal_autocheckpoint`): default `16.0 MiB` (`1 << 24`), fires when `wal_size + estimated_wal_bytes > checkpoint_wal_size`. `wal_autocheckpoint_entries` default `0`. | **Read** [`config.hpp#L90`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/include/duckdb/main/config.hpp#L90), [`storage_manager.cpp#L975-L992`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/storage_manager.cpp#L975-L992); **Measured** (`duckdb_settings()`). |
| Skip-WAL autocheckpoint | `auto_checkpoint_skip_wal_threshold` (default `100,000` B): auto-checkpointing commits `>= 100 KB` skip writing `.wal` and hold `wal_lock` across the checkpoint. | **Read** [`settings.hpp#L403-L415`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/include/duckdb/main/settings.hpp#L403-L415), [`duck_transaction_manager.cpp#L331-L384`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/transaction/duck_transaction_manager.cpp#L331-L384). |
| Checkpoint crash protocol | 1) Append `WALType::CHECKPOINT{meta_block}` + `Sync` to `.wal`; swap concurrent commits to `.wal.checkpoint`. 2) Write CoW data/metadata/free-list blocks. 3) `Sync` -> write checksummed 4 KiB `DatabaseHeader` (`iteration+1`) to inactive slot (`h1`/`h2`) -> `Sync`. 4) `Truncate` + delete `.wal` (or rename `.wal.checkpoint -> .wal`). | **Read** [`storage_manager.cpp#L257-L342`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/storage_manager.cpp#L257-L342), [`single_file_block_manager.cpp#L709-L728,L1401-L1429`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/single_file_block_manager.cpp#L1401-L1429), [`wal_replay.cpp#L541-L630`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/wal_replay.cpp#L541-L630). |

### `SIGKILL` measurements (Python `duckdb==2.0.1`, `2026-12-18`)

| Case | Scenario | On disk immediately after `SIGKILL` (`rc=-9`) | Reopen result | Label |
| --- | --- | --- | --- | --- |
| (a1) | 5 committed batches (5,000 rows, <16 MiB) -> `SIGKILL` | `.duckdb`: 12,288 B; `.wal`: 1,061,104 B | RO & RW reopen recover **5,000/5,000** rows; `.wal` remains on disk until explicit `CHECKPOINT` or clean `close()` (which compacts to 536,576 B and deletes `.wal`). | **Measured** |
| (a2) | 25 committed batches (50,000 rows, >16 MiB) -> `SIGKILL` | Auto-CP fired at batch 17; at kill: `.duckdb` 3,682,304 B, `.wal` 6,917,558 B | Reopen recovers **50,000/50,000** rows; clean `close()` deletes `.wal`. | **Measured** |
| (b1/b2) | Committed batch 1 (1,000 rows) + uncommitted batch 2 (5k or 500k rows) -> `SIGKILL` | Only batch 1 in `.wal`/`.duckdb` | Reopen sees **1,000** rows only; uncommitted batch cleanly absent. | **Measured** |
| (c1/c2) | Killed **before first commit** (`connect()` only, or uncommitted `CREATE TABLE` + `INSERT`) | `.duckdb`: **12,288 B** (synced headers); **no `.wal`** | Reopens cleanly with 0 tables. | **Measured** |
| (c3) | 0-byte `.duckdb` (killed after `open(O_CREAT)` before header write) | `.duckdb`: 0 B | Reopen **fails**: `IOException: The file "..." exists, but it is not a valid DuckDB database file!` | **Measured** |
| (d1) | **Organic `SIGKILL` mid-`CHECKPOINT`** (600k rows, 69.6 MB `.wal`, killed when `.duckdb` grew > 12,288 B) | `.duckdb`: 798,720 B; `.wal`: 69,642,846 B (+49 B `CHECKPOINT` marker) | Reopen truncated marker off `.wal`, recovered **600,000/600,000** rows; clean `close()` compacted to 31.99 MB and deleted `.wal`. | **Measured** |
| (d3) | `debug_checkpoint_abort` at all 4 stages (`before_header`, `after_free_list_write`, `before_truncate`, `before_wal_finish`) | `.duckdb` (536,576 B) + `.wal` (~216 KiB) | All 4 recovered **2,000/2,000** rows cleanly. | **Measured** |
| (d4) | 1-byte flip in **inactive** `DatabaseHeader` (`h1` at 4096 while `h2` at 8192 is newer & valid) | Corrupt `h1`, valid `h2` | Reopen **fails**: `DataCorruptionException` (`LoadExistingDatabase` checksums *both* `h1` and `h2` unconditionally). | **Measured** |
| (f1/f2) | Torn WAL tail (`-10` B) vs 1-byte bitflip inside committed WAL entry | Truncated / bitflipped `.wal` | Torn tail: drops torn batch 2, keeps batch 1 (unless `debug_abort_on_wal_failure=true`). Bitflip: **fails** with `DataCorruptionException`. | **Measured** |

- **Promises:** Every commit syncs `.wal` before returning (`fsync_mode=STANDARD`) and survives `SIGKILL` (including mid-checkpoint); uncommitted/torn tails roll back; bitflips raise `DataCorruptionException`.
- **Does NOT promise:** Reopen alone does **not** checkpoint or delete `.wal`; 0-byte files fail to open; no parent-dir `fsync`; macOS power-loss needs `fsync_mode=FULL`; torn inactive `h1`/`h2` fails open.
- **Repeat in Rust `duckdb` 1.20001.0:** (1) `SIGKILL` test across Appender buffered vs flushed-autocommit vs flushed-in-tx; (2) **Read** (`libduckdb-sys/build_bundled_cc.rs`): default `bundled` (`cc`) does **not** define `DUCKDB_HAVE_FDATASYNC`, so Linux calls `fsync` instead of `fdatasync` (verify via `strace` if per-commit latency matters); (3) Note `InnerConnection::drop` panics on close error unless already panicking ([`inner_connection.rs#L277-L288`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/inner_connection.rs#L277-L288)).

**My read:** For our target (`SIGKILL` survival, power loss not promised), DuckDB's WAL + CoW checkpointing handles crash durability natively. Our sweep/recovery code only needs to handle two edges: (1) treat a 0-byte `.duckdb` as uninitialized (delete it), and (2) remember that reopening a killed DB replays `.wal` in memory without deleting it, so sweep must open RW, run explicit `CHECKPOINT`, and close cleanly before pushing the file.

---

## 3. A closed file is one whole file

### Comparison: `CHECKPOINT` vs `FORCE CHECKPOINT` vs `DETACH` vs `close()` / `Drop`

| Mechanism | Surfaces checkpoint errors? | Deletes `.wal` when idle? | Behavior with concurrent txns / pitfalls | Evidence (`2026-12-18`) |
| --- | --- | --- | --- | --- |
| `Connection::close` / `Drop` (`duckdb-rs` -> `duckdb_close`) | **No** (`duckdb_close` is `void`; `AttachedDatabase::Close(TRY_CHECKPOINT)` **swallows** all exceptions). | **Yes**, on last connection drop if `checkpoint_on_shutdown=true` and no error/skip condition. | `Connection::close` only calls `duckdb_disconnect`; `duckdb_close` runs only when the last `Arc<Mutex<DatabaseHandle>>` drops (`close_on_drop=true`). Rolls back uncommitted txns; cleans `<db>.tmp/`. | **Read** [`src/lib.rs#L713-L733`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/lib.rs#L713-L733), [`src/inner_connection.rs#L42-L55,L106-L129`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/inner_connection.rs#L42-L55), [`attached_database.cpp#L397-L442`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/attached_database.cpp#L397-L442); **Measured** (Python 2.0.1: `debug_checkpoint_abort='before_header'` + `close()` raised `None` and left empty `.duckdb` + 340 B `.wal`). |
| `CHECKPOINT` | **Yes** (`FatalException` on main DB; `IOException` on attached DB). | **Yes** (unless concurrent writes hit `.wal.checkpoint`). | Succeeds concurrently with RO or `INSERT`/`DELETE`-only txns; fails immediately (`TransactionException`) if another txn holds `SharedCheckpointLock` (`UPDATE`/`ALTER`/`CREATE`/`DROP`/`CREATE INDEX`) or caller has local changes. | **Read** [`duck_transaction_manager.cpp#L211-L257`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/transaction/duck_transaction_manager.cpp#L211-L257); **Measured** (Python 2.0.1). |
| `FORCE CHECKPOINT` | **Yes** (same as `CHECKPOINT`). | **Yes** (unless concurrent `INSERT`-only txn commits after). | Blocks new txns (`start_transaction_lock`) and **waits** (does **not** abort) for `SharedCheckpointLock` holders; does **not** wait for `INSERT`-only txns. Fails if caller itself has an active tx. | **Read** [`duck_transaction_manager.cpp#L217-L249`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/transaction/duck_transaction_manager.cpp#L217-L249); **Measured** (Python 2.0.1). |
| `DETACH <db>` | **Yes, only if `use_count() == 1`** (`IOException`). Deferred detach uses `TRY_CHECKPOINT` (swallows). | **Yes** if `checkpoint_on_detach` is `ENABLED`/`DEFAULT` (with `checkpoint_on_shutdown=true`) and `use_count() == 1`. | Cannot detach session's default DB; if another connection holds an active txn on `<db>`, returns immediately without checkpointing. | **Read** [`database_manager.cpp#L271-L299`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/database_manager.cpp#L271-L299), [`attached_database.cpp#L267-L293`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/attached_database.cpp#L267-L293); **Measured** (Python 2.0.1). |

### When closing does NOT checkpoint or leaves `.wal` behind (**Read** + **Measured**, `2026-12-18`)

- `PRAGMA disable_checkpoint_on_shutdown` (PRAGMA, not a `SET` option in 2.0.1) -> skips CP, `.wal` stays non-empty; copying `.duckdb` alone loses WAL data (**Measured**).
- Exception during shutdown CP (ENOSPC/I/O) -> swallowed by `TRY_CHECKPOINT`, `.wal` left on disk (**Measured** via `debug_checkpoint_abort`).
- Read-only connection (`read_only=true`) -> never checkpoints or deletes `.wal` (even 0-byte `.wal`) (**Measured**).
- Secondary connection / `try_clone()` still open -> `DatabaseInstance` stays alive until last handle drops (**Measured**).
- Already invalidated DB (`ValidChecker::IsInvalidated`, **Measured**), `!load_complete`, uncaught C++ exception unwinding, unbound extension index with buffered WAL replays, `wal_size == 0` with existing 0-byte `.wal`, concurrent commits into `.wal.checkpoint`, `Connection::open_from_raw` (`close_on_drop=false`), or `SIGKILL` (**Read**).

### Byte-for-byte HTTP PUT safety (**Measured**, Python `2.0.1` & `1.2.2`, `2026-12-18`)

- Cleanly closed `2.0.1` `.duckdb` (no `.wal`) copied byte-for-byte opened cleanly in a fresh `2.0.1` RO process with identical SHA-256 and all rows intact. (DuckDB 2.0.1 has no `PRAGMA integrity_check`; block checksums verify on read.)
- Cross-version: default `2.0.1` files fail in `1.2.2` (`version number 999`); files created with `storage_compatibility_version = 'v1.2.0'` open cleanly in both `1.2.2` and `2.0.1` (see Section 7).

- **Promises:** Clean error-free close of the last connection (default `checkpoint_on_shutdown=true`) syncs the header, deletes `.wal` and `<db>.tmp/`, and yields one self-contained file safe for byte-for-byte HTTP PUT.
- **Does NOT promise:** Surfacing checkpoint errors on `close()`/`Drop`; aborting concurrent txns on `FORCE CHECKPOINT`; `.wal` absence after errors or with leaked handles.
- **Repeat in Rust `duckdb` 1.20001.0:** Verify `try_clone()` keeps `.wal` until last drop, `close()` returns `Ok(())` silently under `debug_checkpoint_abort`, and explicit `FORCE CHECKPOINT` surfaces the `Err`.

**My read:** Never treat `conn.close()` / `drop(conn)` as the seal for HTTP PUT because `duckdb_close` is `void` and silently swallows checkpoint failures. The safe seal sequence is: (1) explicit `CHECKPOINT` (or `FORCE CHECKPOINT` / `DETACH`) checking its `Result`, (2) drop the sole `Connection` to release the fd/lock, and (3) assert `<db>.wal` (and `.wal.checkpoint`) does not exist before reading bytes to upload.

---

## 4. Size on disk

### Block size, file layout, and smallest file on disk

| Property | Value / Behavior | Evidence (`2026-12-18`) |
| --- | --- | --- |
| Default / valid `BLOCK_SIZE` | Default `262,144` B (256 KiB); valid powers of two in `[16,384, 262,144]` (16, 32, 64, 128, 256 KiB). Usable payload = `block_alloc_size - 8` (unencrypted). Set via `ATTACH 'p' (BLOCK_SIZE N)` or `default_block_size` at creation; immutable afterwards. | **Read** [`storage_info.hpp#L33-L68`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/include/duckdb/storage/storage_info.hpp#L33-L68), [`storage_info.cpp#L266-L286`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/storage_info.cpp#L266-L286); **Measured** (`8192`/`20000`/`524288` fail `InvalidInputException`). |
| File header (`BLOCK_START`) | `3 × 4,096 = 12,288` B (`MainHeader` @ `0`, `DatabaseHeader` `h1` @ `4096`, `h2` @ `8192`). Block `id` sits at `12288 + id * block_alloc_size`. | **Read** [`single_file_block_manager.hpp#L70`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/include/duckdb/storage/single_file_block_manager.hpp#L70), [`single_file_block_manager.cpp#L593-L627`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/single_file_block_manager.cpp#L593-L627). |
| Smallest file (256 KiB / 16 KiB block) | Empty DB: **12,288 B** (both). 1 table, 0 rows, post-CP: **274,432 B** (256 KiB) / **28,672 B** (16 KiB). 1 table `(BIGINT, VARCHAR)`, 1 row, post-CP: **536,576 B** (256 KiB) / **45,056 B** (16 KiB). | **Measured** (Python `duckdb==2.0.1`, Linux `overlay` fs). |

### Growth, free blocks, `CHECKPOINT`, `VACUUM`, and sparse files

| Mechanism | Behavior | Evidence (`2026-12-18`) |
| --- | --- | --- |
| Small vs large appends | Small commits append to `.wal` (`.db` stays flat). Full row groups (`>= 122,880` rows) write optimistically directly to `.db` in `block_size` steps with a tiny `.wal` pointer. | **Measured** (Python 2.0.1); **Read** [`local_file_system.cpp#L539-L566`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/common/local_file_system.cpp#L539-L566). |
| Free blocks, tail truncation & `VACUUM` | Free blocks are reused lowest-ID first. Checkpoint `Truncate()` `ftruncate`s **only contiguous tail free blocks**, never relocating interior data blocks. `VACUUM` never shrinks files (only rebuilds HLL distinct stats & vacuums indexes). After `DELETE`/`DROP`, CP #1 often lands new metadata on the tail block so file size stays flat until a 2nd real CP (`PRAGMA force_checkpoint; CHECKPOINT;`). | **Read** [`single_file_block_manager.cpp#L913-L932,L1242-L1264`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/single_file_block_manager.cpp#L1242-L1264), [`physical_vacuum.cpp#L60-L107`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/execution/operator/helper/physical_vacuum.cpp#L60-L107); **Measured**. |
| Preallocation / sparse holes (`st_size` vs `st_blocks * 512`) | Default `IO_MODE='BUFFERED_IO'`: **no preallocation, no holes** (`st_size == st_blocks * 512` across empty, growing, and interior-hole `.db` files on Linux `overlay` fs). `trim_free_blocks` defaults `false` and is unexposed in SQL/config. **`IO_MODE='MMAP'` sparsely preallocates 256 GiB** (`st_size = 274,877,906,944 B`, `st_blocks * 512 = 12,288 B`) persisting after `DETACH`. | **Read** [`config.hpp#L111-L113`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/include/duckdb/main/config.hpp#L111-L113), [`database_handle.cpp#L78-L81,L155-L162`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/database_handle.cpp#L78-L81); **Measured**. |

### Introspection APIs vs OS `stat` (**Measured**, Python `2.0.1`, `2026-12-18`)

| Method | Exact `.db` bytes? | Includes `.wal`? | Caveats / Bugs Found | Latency (median / p95) |
| --- | --- | --- | --- | --- |
| `os.stat(db) + os.stat(wal)` | **Yes** (exact `st_size`, incl. 12 KiB header) | **Yes** (add `.wal`, plus transient `.wal.checkpoint`/`.wal.recovery` if live) | Under `IO_MODE='MMAP'`, `st_size` is 256 GiB sparse reserve — avoid `MMAP` or check `st_blocks * 512`. | **8.02 µs** / **8.84 µs** |
| `PRAGMA database_size` / `pragma_database_size()` | **No** (`total_blocks * block_size` omits 12,288 B header; 1-decimal `VARCHAR`) | Separate `wal_size` column (1-decimal `VARCHAR`) | **Header-drift bug:** `WriteHeader` runs *before* `Truncate()`. Reopening after a tail-truncating CP reported **`15.0 MiB` (`total=60, free=33`)** while `st_size` was **`7,090,176 B` (`6.76 MiB`)** (>2× overcount). | **724.4 µs** / **1,025.0 µs** (`690.6 µs` table fn) |
| `duckdb_databases()` | **No** (no size/block columns) | **No** | Attach metadata only (`database_name`, `path`, `readonly`, `tags`, `options`). | **806.5 µs** / **1,054.8 µs** |
| `PRAGMA storage_info('t')` | **No** (per-segment metadata) | **No** (`persistent=False` pre-CP) | Scans every row group's column segments; scales with data size. | **3,026.4 µs** / **4,458.5 µs** |

Sources (**Read**, `2026-12-18`): [`pragma_database_size.cpp#L25-L101`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/function/table/system/pragma_database_size.cpp#L25-L101), [`storage_manager.cpp#L348-L358,L956-L968`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/storage_manager.cpp#L956-L968), [`duckdb_databases.cpp#L17-L135`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/function/table/system/duckdb_databases.cpp#L17-L135), [`pragma_storage_info.cpp#L53-L250`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/function/table/system/pragma_storage_info.cpp#L53-L250).

- **Promises:** `12,288 + total_blocks * block_size` layout in `BUFFERED_IO`; lowest-ID free-block reuse; tail truncation at CP end.
- **Does NOT promise:** Interior compaction (`VACUUM` never shrinks); exact bytes or post-truncate accuracy in `PRAGMA database_size`; dense `st_size` under `IO_MODE='MMAP'`.
- **Repeat in Rust?** No SQL check needed — sum `std::fs::metadata` on `<db>` + optional `<db>.wal` (and `.wal.checkpoint`/`.wal.recovery`) in Rust directly (~1–2 µs), and never enable `IO_MODE='MMAP'`.

**My read:** `std::fs::metadata` on `.db` + `.db.wal` is ~90× faster than `PRAGMA database_size`, lock-free, exact to the byte, and immune to the post-truncate header-drift bug. For 25 MiB rotation thresholds, default 256 KiB blocks cost ~524 KiB minimum on a tiny 5-minute file (~2% of cap); switching to `BLOCK_SIZE 16384` cuts minimum closed-file size to ~28–44 KiB at the cost of slightly worse compression on larger files.

---

## 5. Limits on the host

### Settings & defaults (DuckDB 2.0.1)

| Setting | Default (`2.0.1`) | Behavior & constraints | Evidence (`2026-12-18`) |
| --- | --- | --- | --- |
| `threads` (`worker_threads`) | `max(cgroup/SLURM/cores, 1)` | Regular workers = `threads - external_threads`. Must be `>= 1` and `>= external_threads`. | **Read** [`config.cpp#L707-L724`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/config.cpp#L707-L724), [`task_scheduler.cpp#L387-L402`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/parallel/task_scheduler.cpp#L387-L402). |
| `external_threads` | `1` (`GLOBAL_ONLY`) | Caller threads counted against `threads` (`threads=1, external_threads=1` -> 0 regular workers). | **Read** [`settings.hpp#L1589-L1600`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/include/duckdb/main/settings.hpp#L1589-L1600); **Measured**. |
| **`async_threads`** *(critical 2.0 trap)* | `min(4 * system_threads, 256)` (`16` on 4 cores) | Separate async I/O thread pool **independent of `threads`**. Set `0` to disable (tasks run inline on caller). | **Read** [`config.cpp#L726-L732`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/config.cpp#L726-L732), [`database.cpp#L334-L338`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/database.cpp#L334-L338), [`async_task_queue.hpp#L124-L129`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/include/duckdb/common/serializer/async_task_queue.hpp#L124-L129); **Measured**. |
| `allocator_background_threads` | `false` | Toggles jemalloc `background_thread` on 64-bit Linux builds with `DUCKDB_ENABLE_JEMALLOC` (no-op on macOS, Windows, and `bundled` `cc` standard-allocator builds). **Process-global**; `~DatabaseInstance` resets to `false`. | **Read** [`allocator_jemalloc.cpp#L8-L16,L152-L156`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/common/allocator/allocator_jemalloc.cpp#L8-L16), [`database.cpp#L123`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/database.cpp#L123); **Measured**. |
| `memory_limit` (`max_memory`) | `80%` of `min(RAM, cgroup)` | Caps `BufferPool` tracked memory (blocks + `BufferAllocator`). Excludes C++/Rust heap, **`Appender` buffers** (`Allocator::DefaultAllocator()`), Arrow buffers, and jemalloc overhead. | **Read** [`config.cpp#L663-L672`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/config.cpp#L663-L672), [`buffer_pool.cpp#L527-L547`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/buffer/buffer_pool.cpp#L527-L547), [`appender.cpp#L509`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/appender.cpp#L509). |
| `temp_directory` / `max_temp_directory_size` | `<db>.tmp` / `90%` free disk | Lazily created on first spill, cleaned on close. `temp_directory=''` disables spill. Blocked at runtime if `enable_external_access=false`. | **Read** [`config.cpp#L674-L682`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/config.cpp#L674-L682), [`temporary_file_manager.cpp#L611-L661`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/temporary_file_manager.cpp#L611-L661); **Measured**. |
| `preserve_insertion_order` | `true` | No effect at `threads=1` (`UseBatchIndex` returns `false` and `parallel_streaming_insert` requires `threads > 1`). | **Read** [`plan_insert.cpp#L60-L71,L101-L141`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/execution/physical_plan/plan_insert.cpp#L60-L71); **Measured**. |

### Thread audit (Linux `/proc/self/task`, 4-core host, Python `duckdb==2.0.1`, **Measured** `2026-12-18`)

DuckDB never calls `pthread_setname_np` (all spawned threads inherit parent `comm`).

| Config (`duckdb.connect`) | Before | After open | After 5k insert + CP | After close | Extra threads |
| --- | ---: | ---: | ---: | ---: | --- |
| `{}` (default) | 1 | **20** | 20 | 1 | 3 regular + 16 async |
| `threads=1` | 1 | **17** | 17 | 1 | 0 regular + **16 async** |
| `threads=1, async_threads=0, allocator_background_threads=false` | 1 | **1** | **1** | 1 | **0 DuckDB threads** |
| `threads=1, async_threads=0, allocator_background_threads=true` | 1 | **2** | 2 | 1 | +1 jemalloc bg thread (joined on close) |
| `threads=1, external_threads=0, async_threads=0` | 1 | **2** | 2 | 1 | +1 regular worker |

### Minimum `memory_limit` for 1k–10k small-row batches + `CHECKPOINT` + `close()` (**Measured**, `2026-12-18`)

File-backed DB, `threads=1, async_threads=0`, schema `(BIGINT, DOUBLE, VARCHAR[~22B], TIMESTAMP)`, 10 batches/table:

| Scenario | Min passing `memory_limit` | Highest failing limit & phase | Notes |
| --- | ---: | --- | --- |
| 1 table × 1k rows, spill ON / OFF | **2 MiB** / **3 MiB** | 1 MiB (`batch`) / 2 MiB (`checkpoint`) | `CHECKPOINT` OOM throws `FatalException` |
| 1 table × 10k rows, spill ON / OFF | **5 MiB** / **10 MiB** | 4 MiB / 9 MiB (`checkpoint`) | `CHECKPOINT` requests ~3 MiB atop 6.5 MiB used |
| 1 table × 10k × 15 batches (150k rows), spill ON / OFF | **8 MiB** / **16 MiB** *(pow2)* | 4 MiB / 8 MiB | Crosses 122,880 row-group boundary |
| 5 tables × 1k rows, spill ON / OFF | **4 MiB** / **8 MiB** *(pow2)* | 2 MiB / 4 MiB | Scales with open tables |
| 5 tables × 10k rows (500k rows), spill ON / OFF | **6 MiB** / **28 MiB** | 5 MiB / 26 MiB (`batch_7`) | Spill OFF + `CHECKPOINT` every batch -> **16 MiB** *(pow2)* |
| 10 tables × 10k rows, spill OFF | **64 MiB** *(pow2)* | 32 MiB (`checkpoint`) | ~3–6 MiB per uncheckpointed table |

*Silent close trap (**Measured**):* At 4 MiB (`1tbl_10k_x10`, spill ON), skipping explicit `CHECKPOINT` let `con.close()` return `ok=True` while leaving a `5,006,812 B` `.wal` on disk.

- **Promises:** Zero DuckDB background threads under `threads=1, external_threads=1, async_threads=0, allocator_background_threads=false`; `BufferPool` spills or raises `OutOfMemoryException` at `memory_limit`.
- **Does NOT promise:** Zero threads from `threads=1` alone; hard RSS cap (`Appender` buffers are untracked); recoverable OOM during `CHECKPOINT`.
- **Repeat in Rust `duckdb` 1.20001.0:** Pass `.with("async_threads", "0")` (no typed helper on `Config`), verify 1 OS thread in `/proc/self/task`, and repeat `memory_limit` + `VmHWM` sweeps using `Appender` + explicit per-batch `flush()` under `bundled` (`cc` uses standard allocator, no jemalloc).

**My read:** Missing `async_threads=0` is a huge embedded-library trap: `threads=1` alone spawns up to 256 threads per instance. Pair `threads=1`, `async_threads=0`, `allocator_background_threads=false` with `memory_limit` of `16–32 MiB` (spill enabled & capped via `max_temp_directory_size`, or `32–64 MiB` with `temp_directory=''`) and explicit per-batch `Appender::flush()` so untracked C++ appender buffers stay small and `CHECKPOINT` never hits its fatal OOM cliff.

---

## 6. Lock-down

### Lock-down settings: defaults, open-time vs runtime, and ratchets

All 8 settings (plus 2.0.1 companions `extension_directories` and `allow_extension_repositories`) are `GLOBAL`-scoped.

| Setting | Default (`2.0.1`) | Open-time (`Config`) | Runtime (`SET`) | One-way / `RESET` | Key interactions & caveats | Evidence (`2026-12-18`) |
| --- | --- | --- | --- | --- | --- | --- |
| `enable_external_access` | `true` | Allowed | `false` only | **One-way**; `RESET` throws | At open time (`database.cpp:564-569`), auto-whitelists `<db>`, `.wal`, `.wal.checkpoint`, `.wal.recovery` in `allowed_paths` and `temp_directory` in `allowed_directories`. Blocks file `ATTACH`, `COPY`, `read_csv`, env reads, replacement scans, external `LOAD`, and `INSTALL` (via extension dir check). Allows `:memory:` `ATTACH` and static `LOAD`. | **Read** [`settings.hpp#L1242-L1255`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/include/duckdb/main/settings.hpp#L1242-L1255), [`database.cpp#L564-L569`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/database.cpp#L564-L569), [`custom_settings.cpp#L668-L694`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/settings/custom_settings.cpp#L668-L694); **Measured** Python 2.0.1 |
| `autoinstall_known_extensions` / `autoload_known_extensions` | `true` / `true` | Allowed | Allowed | Reversible unless locked | Gate `InstallExtension` / autoload on missing functions/settings/types. | **Read** [`settings.hpp#L431-L455`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/include/duckdb/main/settings.hpp#L431-L455); **Measured** |
| `extension_directory` *(deprecated)* / `extension_directories` *(2.0.1)* | `""` / `[]` (`~/.duckdb/extensions`) | Allowed (`VARCHAR[]` literal `"[]"`) | Allowed | Reversible unless locked | `extension_directory` is deprecated (hidden from `duckdb_settings()`, still checked first). Passing bare path to `extension_directories` fails cast; `"[]"` or `"['/nonexistent']"` succeeds. | **Read** [`settings.hpp#L1475-L1497`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/include/duckdb/main/settings.hpp#L1475-L1497); **Measured** |
| `allow_community_extensions` | `true` | Allowed | `false` only | **One-way**; `RESET` throws | Blocks community signing keys. | **Read** [`custom_settings.cpp#L181-L188`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/settings/custom_settings.cpp#L181-L188); **Measured** |
| `allow_unsigned_extensions` | `false` | Allowed (`true` **only** here) | `false` only | **One-way**; `RESET` ok (default `false`) | Freezes `extension_repository_directory` at startup when `false`. | **Read** [`custom_settings.cpp#L237-L241`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/settings/custom_settings.cpp#L237-L241); **Measured** |
| `disabled_filesystems` | `""` | **FAILS at open time** (`"Cannot change/set disabled_filesystems before the database is started"`) | Allowed (before `lock_configuration=true`) | **One-way** (additive; `RESET` throws) | `current_setting('disabled_filesystems')` always returns `""`. Disabling `LocalFileSystem` on a file-backed DB **breaks `INSERT` commits** (`File system LocalFileSystem has been disabled by configuration`). Safe only on `:memory:`. | **Read** [`custom_settings.cpp#L69-L75,L594-L612`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/settings/custom_settings.cpp#L594-L612), [`database.cpp#L490-L495`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/database.cpp#L490-L495); **Measured** |
| `lock_configuration` | `false` | Allowed (combinable with all open-time options) | `true` locks `SET`/`RESET` & extension repos | **One-way** once `true` | Only `schema`, `search_path`, and `allowed_configs` stay mutable. | **Read** [`config.cpp#L684-L705`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/config.cpp#L684-L705); **Measured** |
| `allow_extension_repositories` *(2.0.1)* | `'hosts'` | Allowed (`'forbidden'`) | Tightening only | **One-way ratchet** | Blocks user-defined extension repos when `'forbidden'`. | **Read** [`custom_settings.cpp#L193-L226`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/settings/custom_settings.cpp#L193-L226); **Measured** |

**Open-time ordering gotcha (**Read**):** `duckdb_set_config` applies options in call order ([`config-c.cpp#L70-L82`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/capi/v1/config-c.cpp#L70-L82)), and `TempDirectorySetting::SetGlobal` checks `enable_external_access` ([`custom_settings.cpp#L1681-L1691`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/settings/custom_settings.cpp#L1681-L1691)). In Rust `Config`, set `.with("temp_directory", ...)` **before** `.enable_external_access(false)`. Also `allowed_paths`/`allowed_directories` cannot be set at open time.

### Measured file-backed operations under full open-time lock-down (Python `2.0.1`, `2026-12-18`)

- **Allowed:** `CREATE TABLE`, `INSERT`, `SELECT`, `CHECKPOINT`, `FORCE CHECKPOINT`, `ATTACH ':memory:'`, `SET search_path`.
- **Blocked (`PermissionException` / `InvalidInputException`):** `ATTACH '<other.duckdb>'`, `COPY TO`, `read_csv`, `INSTALL httpfs` (blocked at `~/.duckdb/extensions` check before HTTP), external `LOAD`, `SET threads = 1`, `RESET`.

### Extensions linked by `bundled` Cargo features (`duckdb` / `libduckdb-sys` `1.20001.0`) vs Python `2.0.1`

| Build / Cargo features | Statically linked SQL extensions | Capability extensions | Notes & Evidence (`2026-12-18`) |
| --- | --- | --- | --- |
| `default-features = false, features = ["bundled", "appender-arrow"]` (`cc`) | **`core_functions` only** (no `parquet`, `json`, `icu`, `jemalloc`) | `httplib`, `loadable_extensions` (**always** linked & autoregistered) | Drops unused `vcpkg`/`pkg-config`/`ureq`/`rustls` from build-deps. **Read** [`duckdb/Cargo.toml#L20-L43`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/Cargo.toml#L20-L43), [`build_bundled_cc.rs#L37-L44`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/libduckdb-sys/build_bundled_cc.rs#L37-L44), [`static_extension_autoregister_rs.cpp`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/libduckdb-sys/static_extension_autoregister_rs.cpp). |
| `+ parquet` / `+ json` / `+ bundled-icu` / `+ extensions-full` | Adds `parquet` / `json` / `icu` / all three | same | `DUCKDB_EXTENSION_*_LINKED=1` (**Read** [`build_bundled_cc.rs#L41-L43`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/libduckdb-sys/build_bundled_cc.rs#L41-L43)). |
| `bundled-cmake` *(git checkout only; excluded from crates.io)* | `core_functions`, `parquet`, optional `json`/`icu`/`autocomplete`/`httpfs`/`tpcds`/`tpch`, `jemalloc` | Strippable via `DUCKDB_DISABLE_EXTENSION_LOAD=1` | `exclude = ["duckdb-sources"]` in [`libduckdb-sys/Cargo.toml#L19`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/libduckdb-sys/Cargo.toml#L19). |
| **Python `duckdb==2.0.1` wheel** | **`core_functions`, `icu`, `json`, `parquet`** | `httplib`, `loadable_extensions` | **Measured** (`duckdb_extensions()`): 4 static out of 32 known. **Trap:** Python tests have `json`/`parquet`/`icu` statically linked while Rust `bundled` does not. |

Rust `Config` ([`src/config.rs#L50-L153`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/config.rs#L50-L153), **Read**) has typed `enable_external_access(bool)`, `enable_autoload_extension(bool)` (sets both `autoinstall_` and `autoload_`), `access_mode`, `max_memory`, `threads`, and `allow_unsigned_extensions()` (`"true"` only); use `.with(k, v)` for the rest.

- **Promises:** Open-time `enable_external_access=false` keeps main DB + WAL + `temp_directory` working while blocking external I/O and `ATTACH` of other files; one-way ratchets cannot be relaxed by SQL.
- **Does NOT promise:** Compile-time removal of `httplib`/`loadable_extensions` in crates.io `bundled`; usable file-backed commits under `disabled_filesystems='LocalFileSystem'`; mutability locks on `autoinstall`/`autoload`/`extension_directories` without `lock_configuration=true`.
- **Repeat in Rust `duckdb` 1.20001.0:** Test the exact sequential `Config` builder chain in Rust and assert `duckdb_extensions()` statically linked set.

**My read:** Open-time `Config` lock-down cleanly protects a single-file `Connection::open_with_flags`, while leaving `disabled_filesystems` untouched. Note the architectural trade-off with Section 9: open-time `enable_external_access=false` blocks SQL `ATTACH '<other_file>'`, so you must choose between per-file `Connection::open_with_flags` (full open-time lock-down, ~20 ms catalog boot per file) or a shared `:memory:` instance where `enable_external_access` stays `true` for `ATTACH`/`DETACH` (13× faster RO scans, relying on `autoinstall/autoload/community/unsigned/repositories` lock-down instead).

---

## 7. Pinning the storage version

### Mechanisms & defaults (DuckDB 2.0.1)

| Mechanism | Behavior | Evidence (`2026-12-18`) |
| --- | --- | --- |
| Default (no option) | `storage_compatibility_version = 'latest'` -> `StorageVersion::V2_0_0` (`69`); writes `MainHeader = 999`, `DatabaseHeader = 69` (`tags['storage_version'] = 'v2.0.0+'`). **No DuckDB `< 2.0.0` can read it.** | **Read** [`storage_info.cpp#L14-L16`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/storage_info.cpp#L14-L16), [`single_file_block_manager.cpp#L176-L182`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/single_file_block_manager.cpp#L176-L182); **Measured**. |
| `storage_compatibility_version` at open | Sets version for **newly created** DBs (main + subsequent `ATTACH` without explicit `STORAGE_VERSION`). Does not alter existing DBs. Rust: `Config::default().with("storage_compatibility_version", "v1.2.0")?`. | **Read** [`custom_settings.cpp#L1628-L1643`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/settings/custom_settings.cpp#L1628-L1643), [`config.rs#L118-L153`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/config.rs#L118-L153); **Measured**. |
| `SET storage_compatibility_version` | Affects only **subsequently created/attached** DBs, **not** the already-opened main DB. | **Measured** (Python 2.0.1). |
| `ATTACH 'p' (STORAGE_VERSION 'vX.Y.Z')` | Sets version for new file, or **upgrades** existing file (`DatabaseHeader` bumped; `MainHeader` unchanged). **Downgrade rejected** (`InvalidInputException`). Valid: `v0.0.4`..`v2.0.1`, `'latest'` (leading `v` required). | **Read** [`storage_info.cpp#L25-L97`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/storage_info.cpp#L25-L97), [`single_file_block_manager.cpp#L842-L854`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/single_file_block_manager.cpp#L842-L854); **Measured**. |

### Measured compatibility matrix (written by `2.0.1`, 33 core types × 5,000 rows + `CHECKPOINT`, `2026-12-18`)

| Storage level | Strings mapping here | `MainHeader` / `DatabaseHeader` | `2.0.1` tag | Read by `2.0.1` | Read by `1.2.2` |
| --- | --- | --- | --- | --- | --- |
| `< 64` (e.g. `v0.8.1`) | `v0.0.4`..`v0.8.1` (clamped to `64`) | `64` / `1` | `v1.0.0+` | **OK** | **OK** (all 33 cols)* |
| `64` (`v1.0.0`) | `v0.9.0`..`v1.1.3` | `64` / `1` | `v1.0.0+` | **OK** | **OK** (all 33 cols)* |
| `65` (`v1.2.0`) | `v1.2.0`..`v1.2.2` | `65` / `4` | `v1.2.0+` | **OK** | **OK** (all 33 cols)* |
| `66` (`v1.3.0`) | `v1.3.0`..`v1.3.2` | `66` / `5` | `v1.3.0+` | **OK** | **ERR** (`version number 66, can only read 64..65`) |
| `67` (`v1.4.0`) | `v1.4.0`..`v1.4.5` | `67` / `6` | `v1.4.0+` | **OK** | **ERR** (`version number 67`) |
| `68` (`v1.5.0`) | `v1.5.0`..`v1.5.6` | `68` / `7` | `v1.5.0+` | **OK** | **ERR** (`version number 68`) |
| `69` (`v2.0.0`, default) | `v2.0.0`, `v2.0.1`, `latest` | `999` / `69` | `v2.0.0+` | **OK** | **ERR** (`version number 999`) |

*\*In `1.2.2`, `TIMESTAMPTZ` reads cleanly in SQL (`epoch_us` identical); converting to Python `datetime` requires `pytz` in `1.2.2`. Also measured: `2.0.1` appending to an existing `1.2.2` file preserves `64`/`65` so `1.2.2` still reads it.*

### Features & types lost at older storage versions (**Read** + **Measured**, `2026-12-18`)

| Min version | Lost below threshold | Source (`v2.0.1`) |
| --- | --- | --- |
| `v1.2.0` (`65`) | `ZSTD` strings, `Roaring` validity, `ROW_GROUP_SIZE > 122880`. | [`compression_type.cpp#L39-L40`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/common/enums/compression_type.cpp#L39-L40), [`storage_manager.cpp#L602-L607`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/storage_manager.cpp#L602-L607) |
| `v1.3.0` (`66`) | `DICT_FSST` strings (falls back to `Dictionary`/`FSST`). | [`compression_type.cpp#L37-L41`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/common/enums/compression_type.cpp#L37-L41) |
| `v1.4.0` (`67`) | `ENCRYPTION_KEY` (enc v1 needs `v1.5.0`), typed macro parameters. | [`storage_manager.cpp#L36-L86`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/storage_manager.cpp#L36-L86), [`bind_create.cpp#L455-L468`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/planner/binder/statement/bind_create.cpp#L455-L468) |
| `v1.5.0` (`68`) | `VARIANT` columns (hard error `< v1.5.0`), `GEOMETRY` CRS (silently dropped w/ warning), `Roaring` for `BOOLEAN`, ALP uncompressed fallback, ART key encoding. | [`duck_table_entry.cpp#L98-L125`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/catalog/catalog_entry/duck_table_entry.cpp#L98-L125), [`roaring/common.cpp#L172`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/compression/roaring/common.cpp#L172) |
| `v2.0.0` (`69`) | `TUPLE`, empty `STRUCT()`, `AGGREGATE_STATE`, `CREATE TRIGGER`, `CREATE SECURE VIEW`, nested schemas, shredded `VARIANT`, lazy column metadata, per-column writes, rowid gaps. | [`duck_table_entry.cpp#L55-L97`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/catalog/catalog_entry/duck_table_entry.cpp#L55-L97), [`row_group_collection.cpp#L2213-L2222`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/table/row_group_collection.cpp#L2213-L2222) |
| **Ungated bug (`TIME_NS`)** | **Measured:** `2.0.1` writes `TIME_NS` (`LogicalTypeId=35`) into `v1.0.0`/`v1.2.0` files with **no error or warning**; `1.2.2` crashes (`NotImplementedException: unrecognized enum value "35"`). | Absent from [`duck_table_entry.cpp#L53-L131`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/catalog/catalog_entry/duck_table_entry.cpp#L53-L131) |

### Official DuckDB policy (**Read**, `2026-12-18`)

- **Backward compatibility** ([Storage docs](https://duckdb.org/docs/2.0/internals/storage)): *"our goal is to ensure that any DuckDB version released after can read files created by previous versions, starting from this release [v0.10 / v0.9]. We want to ensure that the file format is fully backward compatible."*
- **Editing older files** ([Migration docs](https://duckdb.org/docs/2.0/operations_manual/migration)): *"DuckDB 2.0.0 can read and write existing database files created by earlier versions. These files keep their storage version when v2.0.0 writes to them, so they remain readable by the earlier version."*
- **Forward compatibility & 2.0 default** ([Storage docs](https://duckdb.org/docs/2.0/internals/storage)): *"Forward compatibility is provided on a best effort basis... Starting with DuckDB 2.0, new database files are created with version 69, corresponding to v2.0.0. ... A file created with the v2.0.0 storage format cannot be opened by DuckDB versions prior to v2.0.0. To write a file that older versions can still read, create it with an explicit storage version."*

- **Promises:** Full backward readability from `v0.9+`; version preservation on existing older files; explicit `STORAGE_VERSION` disables newer compression/gated DDL; no silent downgrade.
- **Does NOT promise:** Default forward compatibility across major versions; exhaustive type gating (`TIME_NS` leaks into `v1.2.0`); `MainHeader` reflecting upgraded versions.
- **Repeat in Rust `duckdb` 1.20001.0:** Verify `Config::default().with("storage_compatibility_version", "v1.2.0")` headers and run a `1.2.2` cross-read smoke test over the exact declared schema.

**My read:** If the `duckdb==1.2.2` application must open these files directly, pinning `storage_compatibility_version = 'v1.2.0'` is mandatory (and strictly better than `v1.0.0` since it keeps `ZSTD`/`Roaring`), at the cost of losing `DICT_FSST`, `VARIANT`, and lazy column metadata — plus we must enforce our own type allowlist (no `TIME_NS`). If only `>= 2.0.1` readers open the files, keeping default `v2.0.0` buys better string compression and `VARIANT` support.

---

## 8. One row for each key, with no constraint or index

### Candidate comparison (no `PRIMARY KEY`, `UNIQUE`, or index)

| Candidate | Works w/o index? | NULL-safe `IS NOT DISTINCT FROM`? | Hash Join? | Intra-batch dup keys (undeduplicated) | Pre-existing target dups | Evidence (`2026-12-18`) |
| --- | --- | --- | --- | --- | --- | --- |
| **`DELETE ... USING` + `INSERT`** (deduped `TEMP TABLE`, 1 tx) | **Yes** | **Yes** (`WHERE t.k IS NOT DISTINCT FROM s.k`) | **Yes** (`INNER`) | Deletes target once, **inserts all batch dups** | **Heals** touched keys | **Measured** (Python 2.0.1) |
| **`DELETE ... WHERE EXISTS` + `INSERT`** (1 tx) | **Yes** | **Yes** | **Yes** (`SEMI`) | Deletes once, **inserts all batch dups** | **Heals** touched keys | **Measured** |
| **`MERGE INTO`** | **Yes** | **Yes** in `ON (...)`; **NO** in `USING (k1, k2)` (uses `=`) | **Yes** (`RIGHT`) | **Matched:** silently keeps arbitrary row in `2.0.1` (contradicts [2.0 docs](https://duckdb.org/docs/2.0/sql/statements/merge_into); check reverted by `27b4d104`, [`#29861`](https://github.com/duckdb/duckdb/issues/29861)); **Unmatched:** inserts **all** dups | Preserves dups | **Read** [`bind_merge_into.cpp#L316-L342`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/planner/binder/statement/bind_merge_into.cpp#L316-L342), [`physical_merge_into.cpp#L446-L496`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/execution/operator/persistent/physical_merge_into.cpp#L446-L496); **Measured** |
| **Staging + `ANTI JOIN` (`CREATE OR REPLACE TABLE`)** | **Yes** | **Yes** | **Yes** (`ANTI`) | Keeps all batch dups | **Heals** touched keys | **Measured**: O(\|target\|) rewrite, **10.8× WAL**, silently strips `DEFAULT`/`CHECK`/`NOT NULL` |
| **`INSERT OR REPLACE` / `ON CONFLICT`** | **No** (`BinderException`) | N/A | N/A | N/A | N/A | **Read** [`bind_insert.cpp#L363-L477`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/planner/binder/statement/bind_insert.cpp#L363-L477); **Measured** |

### Measured latency at 1,000 keys/batch (Python `2.0.1`, persistent `.duckdb`, `2026-12-18`)

Composite key `(k1 VARCHAR, k2 VARCHAR)` with 10% NULL `k2`, 50% overlap, 1,200 raw rows -> 1,000 deduped (`QUALIFY row_number()` / `DISTINCT ON`), full `BEGIN ... COMMIT`:

| Target size -> final | `del_using_ins` (`ISNDF`) | `del_exists_ins` (`ISNDF`) | `merge_qualify` (`ISNDF`) | `ctas_antijoin` (`ISNDF`) | `=` on NULL keys |
| --- | ---: | ---: | ---: | ---: | --- |
| **0 -> 1,000** (median ms) | 14.52 | 15.51 | **12.48** | 14.11 | 0 dups (empty) |
| **10,000 -> 10,500** (median ms) | 17.37 | 18.36 | **17.09** | 25.42 | **50 dup keys** |
| **100,000 -> 100,500** scalar (median ms) | **29.53** | 30.65 | 39.12 | 106.49 | **50 dup keys** |
| **100,000 -> 100,500** w/ `VARCHAR[]` col | 32.16 | **30.38** | 45.68 | 161.70 | — |
| **20 consecutive batches** (100k -> 110k) | **629.6 ms** (DB 3.68 MB, WAL 1.26 MB) | — | 723.8 ms (DB 4.73 MB [+28%], WAL 1.32 MB) | 2,540.5 ms (DB 6.04 MB [+64%], WAL 13.57 MB) | — |

`IS NOT DISTINCT FROM` uses native `PhysicalHashJoin` (`COMPARE_NOT_DISTINCT_FROM`, [`physical_hash_join.cpp#L419`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/execution/operator/join/physical_hash_join.cpp#L419)) with ~0 ms penalty over `=`. Complex columns (`VARCHAR[]`) force `MERGE INTO` to serialize actions (`parallel=false`, `BUFFER_ALL`, [`plan_merge_into.cpp#L141-L162`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/execution/physical_plan/plan_merge_into.cpp#L141-L162)).

- **Promises:** Atomic rollback inside `BEGIN ... COMMIT`; native hash join for `IS NOT DISTINCT FROM`; NULL-equal grouping in `PARTITION BY` / `DISTINCT ON`.
- **Does NOT promise:** Intra-batch uniqueness (even in `MERGE INTO`); stable behavior across releases for duplicate matched keys in `MERGE INTO`; space reclamation before `CHECKPOINT`; preserving constraints across `CREATE OR REPLACE TABLE`.
- **Repeat in Rust `duckdb` 1.20001.0:** Benchmark Rust-side batch dedup (last-write-wins, NULL-safe) + `Appender` into `TEMP TABLE stage` + `DELETE ... USING` + `INSERT` on the real target schema.

**My read:** Deduplicating each batch in Rust (since rows are already buffered in memory), appending into a `TEMP TABLE`, and running `BEGIN; DELETE FROM t USING stage WHERE ... IS NOT DISTINCT FROM ...; INSERT INTO t SELECT ... FROM stage; COMMIT;` beats `MERGE INTO` at 100k rows (~25–33% faster, 28% smaller DB after checkpoint), heals pre-existing duplicates, and avoids DuckDB's v2.0.0/v2.0.1 `MERGE INTO` multi-match churn. `MERGE INTO` costs one fewer SQL statement and is marginally faster below 10k scalar rows if the source is pre-deduped and uses explicit `ON ... IS NOT DISTINCT FROM`. Avoid `CREATE OR REPLACE TABLE ... ANTI JOIN` (O(\|target\|) rewrite, 10× WAL, drops constraints).

---

## 9. Many files in one process

### One `:memory:` + `ATTACH`/`DETACH` vs separate `Connection` (`DatabaseInstance`) per file

*Measured `2026-12-18` on Linux (4 vCPU, Python `duckdb==2.0.1`).*

| Benchmark (50 sequential cycles or 10 simultaneous open) | Total ms | Median / cycle | Open/Attach med | Close/Detach med | Peak RSS / ΔRSS | Live OS threads | Evidence |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| **50× write** (create + 100 rows + detach): `:memory:` + `ATTACH`/`DETACH` | **1,744.6** | **31.32 ms** | 5.75 ms | 13.55 ms | 83.8 / +44.8 MiB | **20** (constant) | **Measured** |
| **50× write**: separate `connect(path)` (default threads) | 3,237.5 | 62.43 ms (1.99×) | 28.18 ms (4.9×) | 20.57 ms | 75.3 / +37.6 MiB | 20 open -> 1 closed | **Measured** |
| **50× write**: separate `connect(path, threads=1)` | 3,130.0 | 58.31 ms | 27.45 ms | 18.52 ms | 75.6 / +35.8 MiB | 17 open -> 1 closed | **Measured** |
| **50× RO scan** (`SELECT count(*)`): `:memory:` + `ATTACH (READ_ONLY)` | **100.9** | **1.80 ms** | **0.79 ms** | **0.43 ms** | 74.7 / +38.1 MiB | **20** (constant) | **Measured** |
| **50× RO scan**: separate `connect(path, read_only=True)` | 1,341.5 | 26.07 ms (14.4×) | 21.11 ms (26.7×) | 4.05 ms | 72.9 / +36.0 MiB | 20 open -> 1 closed | **Measured** |
| **50× RO scan**: separate `connect(..., threads=1, async_threads=1)` | 1,158.7 | 22.95 ms | 19.59 ms | ~3.4 ms | — | 2 open | **Measured** |
| **10 simultaneous RO**: `:memory:` + 10× `ATTACH (READ_ONLY)` | **21.5** | — | — | — | 75.3 / **+38.7 MiB** | **20** | **Measured** |
| **10 simultaneous RO**: 10× separate `connect(read_only=True)` | 263.7 | — | — | — | 111.5 / **+74.6 MiB** | **191** (`1 + 10×19`) | **Measured** |

- **Per-instance tax (**Read**):** Each `DatabaseInstance` creates a buffer manager, file cache, catalog, and `(threads - 1) + min(4 * cpus, 256)` threads ([`database.cpp#L310-L415`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/database.cpp#L310-L415)). Even with `threads=1, async_threads=1`, ~19.6 ms/open remains pure catalog/subsystem boot.
- **`DETACH` cleanup (**Read** + **Measured**):** Default `checkpoint_on_detach=DEFAULT` checkpoints, deletes `.wal` (0/50 leftover `.wal`), and drops `duckdb_memory()` to `0.0 KiB` (RSS plateaus at ~80–81 MiB across 50 cycles).
- **`duckdb-rs` lacks `DBInstanceCache` (**Read**):** `Connection::open` calls `duckdb_open_ext` with `cache=nullptr` ([`inner_connection.rs#L92-L103`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/inner_connection.rs#L92-L103), [`duckdb-c.cpp#L81-L83`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/capi/v1/duckdb-c.cpp#L81-L83)), so separate `Connection::open` calls do **not** share `DatabaseFilePathManager`.

### `ATTACH ... (READ_ONLY)` on leftover files (**Measured**, `2026-12-18`)

| Leftover file state | `ATTACH ... (READ_ONLY)` result | `.wal` replayed? | Disk modified? | Evidence |
| --- | --- | --- | --- | --- |
| Cleanly closed (10 rows, no `.wal`) | `10` | N/A | No | **Measured** |
| `SIGKILL`, WAL-only (12 KiB `.db` + 521 B `.wal`) | **`10`** | **Yes** (in-memory) | No (SHA-256 unchanged) | **Measured**; **Read** [`wal_replay.cpp#L385-L402`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/wal_replay.cpp#L385-L402) |
| `SIGKILL`, 5 CP + 11 WAL committed + 3 uncommitted | **`16`** (uncommitted dropped) | **Yes** (in-memory) | No | **Measured** |
| Torn `.wal` tail (last 20 B cut), default config | **`12`** (torn commit silently dropped) | Yes (to last flush) | No | **Measured** (throws `SerializationException` if `debug_abort_on_wal_failure=true`) |
| Bit-flipped `.wal` checksum | **Fails**: `DataCorruptionException` | Aborted | No | **Measured** |

### Cross-process file locking, exact errors, and why it cannot be our claim lock

- **Mechanism (**Read**):** Unix uses advisory whole-file POSIX `fcntl(fd, F_SETLK)` (`F_RDLCK`/`F_WRLCK`), **not** `flock(2)` or `F_OFD_SETLK` ([`local_file_system.cpp#L299-L358`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/common/local_file_system.cpp#L299-L358)). `.wal` is **unlocked** ([`write_ahead_log.cpp#L56-L59`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/write_ahead_log.cpp#L56-L59)).
- **Exact errors (**Measured**, `2026-12-18`):**
  - RW vs RW, and RW vs RO: `IOException: IO Error: Could not set lock on file "<path>": Conflicting lock is held in <exe> (PID <pid>). See also https://duckdb.org/docs/current/connect/concurrency`
  - RO vs RW: same + `However, you would be able to open this database in read-only mode, e.g. by using the -readonly parameter in the CLI.`
  - RO vs RO: succeeds. After `SIGKILL` (`-9`): contender opens RW immediately (`3.67 ms` after `wait()`).
- **Why DuckDB's lock CANNOT serve as our folder/process claim lock:**
  1. **Silent in-process lock drop (**Measured**, `2026-12-18`):** Opening and closing *any* unrelated fd to the DB file in the same process (`with open(db_path, "rb") as f: f.read(64)`) dropped DuckDB's `F_WRLCK`, letting a second process open the DB RW concurrently!
  2. **Wrong scope & lifetime:** Locks only one attached `.duckdb` file while open; disappears on `DETACH`/rotation; leaves `.wal` and the folder unlocked.
  3. **Advisory on Unix (**Measured**):** Another process succeeded at `os.rename()` and `os.unlink()` on the locked file; on `ENOTSUP` filesystems, `READ_LOCK` silently proceeds unlocked ([`local_file_system.cpp#L319-L326`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/common/local_file_system.cpp#L319-L326)).
  4. **Same-process blind spot in `duckdb-rs`:** Separate `Connection::open` handles don't share `DatabaseFilePathManager`, and `fcntl` never conflicts within one PID.

- **Promises:** Single `:memory:` instance shares buffer pool/thread pool/`DatabaseFilePathManager`; `ATTACH (READ_ONLY)` replays `.wal` in memory without modifying disk; `fcntl` locks die on `SIGKILL`.
- **Does NOT promise:** Retaining the lock if the same process closes any other fd to that inode; locking `.wal` or directories; blocking `rename`/`unlink`; sharing `DatabaseFilePathManager` across separate `duckdb-rs` `Connection::open` calls.
- **Repeat in Rust `duckdb` 1.20001.0:** Benchmark `:memory:` + `ATTACH`/`DETACH` vs `Connection::open`, verify same-process double `Connection::open`, and test our dedicated folder lock (`flock` / `std::fs::File::try_lock` on a separate lockfile never reopened in-process) alongside DuckDB.

**My read:** For a process rotating files every 5 minutes or 25 MiB (and occasionally sweeping leftover files), `:memory:` + `ATTACH`/`DETACH` wins on speed (1.8 vs 26 ms RO, 31 vs 62 ms RW), isolates checkpoint errors to the attached DB (Section 11), and avoids thread/catalog churn — **at the cost** of not setting `enable_external_access=false` at open time (which blocks SQL `ATTACH`, Section 6). Opening a fresh `Connection` per file with `threads=1, async_threads=0` permits full open-time lock-down at ~20 ms/file rotation cost (negligible at 5-minute intervals, noticeable if sweeping hundreds of leftover files). In either architecture, use an independent `flock`/`File::try_lock` lockfile for folder claiming — never DuckDB's `fcntl` lock.

---

## 10. Threads and stuck calls

### `Send` / `Sync` matrix (`duckdb` 1.20001.0, **Read** `2026-12-18`)

| Type | `Send` | `Sync` | Source (`v1.20001.0`) |
| --- | --- | --- | --- |
| `Connection` | **Yes** (`unsafe impl Send`) | **No** (`RefCell`) | [`src/lib.rs#L298-L304`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/lib.rs#L298-L304) |
| `InterruptHandle`, `ProgressHandle`, `QueryProgress`, `Column<'_>`, `DuckdbConnectionManager` | **Yes** | **Yes** | [`src/inner_connection.rs#L299-L339`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/inner_connection.rs#L299-L339), [`src/progress.rs#L56-L134`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/progress.rs#L56-L134) |
| `RawStatement`, `StatementCache`, `ExecutedResult` | **Yes** | **No** | [`src/raw_statement.rs#L26-L40,L260`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/raw_statement.rs#L26-L40), [`src/cache.rs#L62-L65`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/cache.rs#L62-L65) |
| `Appender<'conn>` | **No** (`&Connection: !Send`) | **Yes** (`unsafe impl Sync`, all FFI takes `&mut self`) | [`src/appender/mod.rs#L78-L90,L413-L417`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/appender/mod.rs#L78-L90) |
| `Config`, `Statement<'_>`, `CachedStatement<'_>`, `Transaction<'_>`, `Rows<'_>`, `Row<'_>`, `Arrow<'_>`, `DataChunkHandle`, `LogicalTypeHandle` | **No** | **No** | [`src/config.rs#L46-L48`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/config.rs#L46-L48), [`src/transaction.rs#L45-L48`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/transaction.rs#L45-L48) |

### `try_clone()`, `interrupt()`, and hung-disk abandonment

- **`try_clone()` (**Read**):** Clones `Arc<Mutex<DatabaseHandle>>`, calls `ffi::duckdb_connect` for a fresh C++ `ClientContext`, `StatementCache`, and `Arc<InterruptHandle>`. Moveable across threads (`Connection: Send`); `duckdb_close` runs only when the **last** `Arc` drops; per-connection state (transactions, interrupts) is isolated ([`src/inner_connection.rs#L42-L90`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/inner_connection.rs#L42-L90)).
- **`InterruptHandle::interrupt()` (**Read**):** Locks `ConnectionCell` mutex (`Mutex<duckdb_connection>`), checks non-null (UAF-safe no-op after close/drop), calls `duckdb_interrupt` -> `ClientContext::Interrupt()`, which runs **only** an atomic CAS `NOT_INTERRUPTED -> INTERRUPTED` ([`client_context.cpp#L1141-L1184`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/client_context.cpp#L1141-L1184)). Sends no OS signal and wakes no syscalls. Reset at start of next query (`AbandonActiveQuery`).

| Phase | Polls `InterruptCheck()`? | Measured outcome (Python `duckdb==2.0.1`, `2026-12-18`) | Evidence |
| --- | --- | --- | --- |
| CPU-bound query / `FORCE CHECKPOINT` lock wait | **Yes** | Aborted in **1.0 ms** (CPU) / **0.5 ms** (`FORCE CHECKPOINT` wait) with `InterruptException`. | **Read** [`pipeline_executor.cpp#L336`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/parallel/pipeline_executor.cpp#L336), [`duck_transaction_manager.cpp#L240-L249`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/transaction/duck_transaction_manager.cpp#L240-L249); **Measured** |
| `CHECKPOINT` mid-flight / `COMMIT` WAL write | **No** (0 calls in `src/storage/*`) | `CHECKPOINT` ran full **832 ms**, flushed `.wal -> 0 B`, then **still raised `InterruptException`**. Slow `COMMIT` ran full **2765–2777 ms**, committed all 10k rows, and with default threads **raised `InterruptException` despite committing**. | **Read** [`storage_manager.cpp#L879-L945`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/storage_manager.cpp#L879-L945), [`duck_transaction_manager.cpp#L309-L368`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/transaction/duck_transaction_manager.cpp#L309-L368); **Measured** |
| Blocking OS disk syscall (`write`/`pwrite`/`read`/`fsync`) | **No** (0 calls in `local_file_system.cpp`) | `COPY ... TO <fifo>` stayed **`still_blocked=True`** for the full 1,000 ms after `interrupt()` (`threads=1` and `threads=4`), unblocking only on FIFO close (`EPIPE`). | **Read** [`local_file_system.cpp#L495-L590,L829-L863`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/common/local_file_system.cpp#L495-L590); **Measured** |
| Abandoning / closing DB while thread is stuck | **Cannot close or release lock** | Stuck thread owns `Connection` -> `Arc<Mutex<DatabaseHandle>>` & C++ `shared_ptr<DatabaseInstance>` & `context_lock`; 2nd process RW open failed (`IOException: Conflicting lock is held`) until stuck syscall returned. | **Read** [`src/inner_connection.rs#L42-L64`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/inner_connection.rs#L42-L64), [`database.cpp#L96-L109`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/database.cpp#L96-L109); **Measured** |

- **Promises:** `Connection: Send`; `try_clone()` safely shares `DatabaseInstance`; `Arc<InterruptHandle>: Send + Sync` and UAF-safe after drop; CPU queries cancel in ~1 ms.
- **Does NOT promise:** Cancelling blocking disk syscalls; preempting `COMMIT`/`CHECKPOINT`; distinguishing committed vs aborted when `interrupt()` races with `COMMIT`/`CHECKPOINT`; closing DB or releasing its file lock while a thread is stuck in C++.
- **Repeat in Rust `duckdb` 1.20001.0:** Test `Appender::flush()` under `InterruptHandle`, `COMMIT`/`CHECKPOINT` interrupt race, and remember `Config` is `!Send` (build on the opening thread).

**My read:** Our single background writer thread owning a `Connection` fits `duckdb-rs` naturally, and `Arc<InterruptHandle>` is safe from a shutdown watchdog. However, `interrupt()` cannot rescue a thread wedged on a slow disk: the bounded in-memory queue is what guarantees the application's write call never blocks, while a wedged writer thread must be detached/abandoned on shutdown timeout (accepting its DB handle and file lock remain pinned until the OS syscall returns or the process exits).

---

## 11. When the disk fails

### Error-path matrix (DuckDB `2.0.1`, Linux x86_64, `2026-12-18`)

*Measured using unprivileged `RLIMIT_FSIZE` (`SIGXFSZ` ignored -> `EFBIG`) and `strace -e inject=...` (exact `ENOSPC` and `EIO`).*

| Failure phase & syscall | Exception | Invalidates DB? | On-disk state & reopen after freeing space | Evidence (`2026-12-18`) |
| --- | --- | --- | --- | --- |
| Optimistic bulk append (`pwrite` to `.db`, `EFBIG`/`ENOSPC`/`EIO`) | `IOException` | **No** (tx aborted; `ROLLBACK` restores conn) | Unreferenced trailing `.db` blocks; headers untouched; prior rows intact, failed append absent. | **Read** [`optimistic_data_writer.cpp#L74-L113`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/optimistic_data_writer.cpp#L74-L113); **Measured** (`EFBIG`) |
| Mid-commit WAL `write()` (`ENOSPC`/`EFBIG`/`EIO`) | `TransactionException` | **No** (unless `LocalStorage::Flush` or `Rollback`/`RevertCommit` fails) | `RevertCommit()` `ftruncate`s `.wal` back to `initial_wal_size`; live connection stays usable and reopens cleanly. | **Read** [`duck_transaction.cpp#L234-L271`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/transaction/duck_transaction.cpp#L234-L271), [`storage_manager.cpp#L675-L694`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/storage_manager.cpp#L675-L694); **Measured** (`EFBIG` & `strace` `ENOSPC`) |
| Mid-commit WAL `fdatasync` with **`ENOSPC`** | `TransactionException` | **No** (only `errno == EIO` is fatal in `FileSync`) | `.wal` truncated back to `initial_wal_size`; live connection stays usable. | **Read** [`local_file_system.cpp#L857-L862`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/common/local_file_system.cpp#L857-L862); **Measured** (`strace` `ENOSPC`) |
| Mid-commit WAL / block `fdatasync` with **`EIO`** | **`FatalException`** (`fsync failed!`) | **Yes** (whole `DatabaseInstance`) | `.wal` truncated back to `initial_wal_size`; all later queries fail (`database has been invalidated`); reopen recovers all prior rows. | **Read** [`local_file_system.cpp#L855-L859`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/common/local_file_system.cpp#L855-L859), [`#12335`](https://github.com/duckdb/duckdb/issues/12335); **Measured** (`strace` `EIO`) |
| `LocalStorage::Flush` / `Rollback` / `RevertCommit` error | Original or `FatalException` | **Yes** (whole `DatabaseInstance`) | Reopen replays durable `.db` + `.wal`. | **Read** [`local_storage.cpp#L675-L680`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/local_storage.cpp#L675-L680), [`#30154`](https://github.com/duckdb/duckdb/issues/30154) |
| Explicit `CHECKPOINT` on primary DB | **`FatalException`** | **Yes** (whole `DatabaseInstance`) | `.db` header untouched; `.wal` has 60 B checkpoint marker; reopen truncates marker and recovers all prior rows. | **Read** [`storage_manager.cpp#L914-L939`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/storage_manager.cpp#L914-L939), [`#19343`](https://github.com/duckdb/duckdb/issues/19343); **Measured** (`EFBIG`) |
| Autocheckpoint on `COMMIT`, **`< 100 KB`** (`wal_written == true`) | **`FatalException`** (`Transaction COMMIT succeeded and is durable, but the autocheckpoint failed...`) | **Yes** (whole `DatabaseInstance`) | **New commit IS in `.wal`**; reopen recovers the new commit. | **Read** [`duck_transaction_manager.cpp#L27-L34,L341-L364,L472-L480`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/transaction/duck_transaction_manager.cpp#L472-L480); **Measured** (`EFBIG`) |
| Autocheckpoint on `COMMIT`, **`>= 100 KB`** (`auto_checkpoint_skip_wal_threshold`, `wal_written == false`) | **`FatalException`** | **Yes** (whole `DatabaseInstance`) | DuckDB skipped WAL write; **new commit is LOST** on reopen (prior data intact). | **Read** [`settings.hpp#L403-L413`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/include/duckdb/main/settings.hpp#L403-L413), [`duck_transaction_manager.cpp#L475-L479`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/transaction/duck_transaction_manager.cpp#L475-L479); **Measured** (`EFBIG`) |
| Explicit `CHECKPOINT` on **secondary `ATTACH`ed DB** | `IOException` | **Only that `AttachedDatabase`** (host `:memory:` stays usable) | `DETACH` + re-`ATTACH` recovers all rows **in-process without restarting**. | **Read** [`storage_manager.cpp#L934-L938`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/storage_manager.cpp#L934-L938), [`attached_database.cpp#L361-L368`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/attached_database.cpp#L361-L368); **Measured** (`EFBIG`) |
| Shutdown checkpoint (`con.close()`) | **None (swallowed!)** | N/A | `.db` unchanged; `.wal` stays on disk with checkpoint marker; reopen recovers all rows. | **Read** [`attached_database.cpp#L404-L439`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/attached_database.cpp#L404-L439); **Measured** (`EFBIG`) |
| Temp spill failure (`max_temp_directory_size` / `.tmp` `EFBIG`) | `OutOfMemoryException` / `IOException` | **No** | `.db` untouched; connection remains usable. | **Measured** |

*Issue-tracker notes (**Read**, `2026-12-18`):* [`duckdb#27655`](https://github.com/duckdb/duckdb/issues/27655) (silent data loss after WAL `EIO`/`ENOSPC` on indexed table with deletes) is **fixed in `v2.0.1`** ([`chunk_info.cpp#L826-L835`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/table/chunk_info.cpp#L826-L835)). [`duckdb#30154`](https://github.com/duckdb/duckdb/issues/30154) (open, repro on `2.0.1`) confirms OOM during `LocalStorage::Flush` bricks the whole `DatabaseInstance`. [Internal Errors docs](https://duckdb.org/docs/2.0/dev/internal_errors) document restricted mode and warn against `disable_database_invalidation = true`.

- **Promises:** Failed WAL writes truncate `.wal` back to `initial_wal_size`; failed checkpoints preserve prior blocks + `.wal` for reopen recovery; secondary `ATTACH` invalidation is isolated.
- **Does NOT promise:** Keeping a primary `DatabaseInstance` alive after any checkpoint error or POSIX `fsync` `EIO`; rolling back a `< 100 KB` commit whose autocheckpoint failed; surfacing errors on `close()` or C++ `~Appender()`; tolerating a torn inactive `h1`/`h2` header.
- **Repeat in Rust `duckdb` 1.20001.0:** Test `Appender::flush()` under `RLIMIT_FSIZE`, verify how `duckdb::Error` exposes `DUCKDB_ERROR_FATAL` vs `IO` vs `TRANSACTION`, and confirm `DETACH` + `ATTACH` recovery if using `:memory:` + `ATTACH`.

**My read:** On-disk state survives `ENOSPC`/`EIO` cleanly, while in-process survival depends on whether files are primary DBs (any checkpoint `ENOSPC` requires dropping and reopening the `DatabaseInstance`) or `ATTACH`ed to an `:memory:` host (only the attached DB invalidates). In either case, treat any `FATAL`/invalidation error as "drop/detach, enforce disk cap / free space, reopen fresh", and account for the `< 100 KB` autocheckpoint split when counting committed vs lost batches.

---

## 12. Arrow types

### Mechanism (`duckdb` 1.20001.0 `appender-arrow`, `arrow` 60.2.0)

- **Manual Rust copy, NOT Arrow C Data Interface (**Read**, `2026-12-18`):** `Appender::append_record_batch` ([`src/appender/arrow.rs#L30-L62`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/appender/arrow.rs#L30-L62)) builds `LogicalTypeHandle`s solely from `record_batch.schema().fields()` (`to_duckdb_logical_type_for_field`), never calling `duckdb_appender_column_type`; slices in 2048-row chunks; copies via `record_batch_to_duckdb_data_chunk`; calls `duckdb_append_data_chunk`.
- **0-row batch bypass (**Read**):** When `num_rows == 0`, the loop runs 0 times and `duckdb_append_data_chunk` is never called — wrong column counts or incompatible column types silently return `Ok(())`.

### Arrow -> DuckDB type mapping

| Arrow `DataType` | `duckdb` 1.20001.0 `DataChunk` type (`schema.rs`) | `duckdb` 1.20001.0 transform (`to_duckdb.rs`) | DuckDB 2.0.1 C Data Interface (`pyarrow` 26.0.1) | Evidence (`2026-12-18`) |
| --- | --- | --- | --- | --- |
| `Boolean` | `BOOLEAN` | Row loop + null mask | `BOOLEAN` | **Read** [`schema.rs#L15`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/arrow_interop/schema.rs#L15), [`to_duckdb.rs#L486-L493`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/arrow_interop/to_duckdb.rs#L486-L493); **Measured** |
| `Int64` | `BIGINT` | Slice copy `i64` + null mask | `BIGINT` | **Read** [`schema.rs#L19`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/arrow_interop/schema.rs#L19), [`to_duckdb.rs#L347-L349`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/arrow_interop/to_duckdb.rs#L347-L349); **Measured** |
| `Float64` | `DOUBLE` | Slice copy `f64` + null mask (keeps `NaN`, `±Inf`, `-0.0`) | `DOUBLE` | **Read** [`schema.rs#L25`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/arrow_interop/schema.rs#L25), [`to_duckdb.rs#L353-L355`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/arrow_interop/to_duckdb.rs#L353-L355); **Measured** |
| `Utf8` / `LargeUtf8` / `Utf8View` | `VARCHAR` | `duckdb_vector_assign_string_element_len` (embedded `\0` preserved; invalid UTF-8 silently turns to `NULL`) | `VARCHAR` (embedded `\0` preserved) | **Read** [`schema.rs#L40`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/arrow_interop/schema.rs#L40), [`to_duckdb.rs#L183-L201`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/arrow_interop/to_duckdb.rs#L183-L201), [`data_chunk-c.cpp#L167-L183`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/capi/v1/data_chunk-c.cpp#L167-L183); **Measured** |
| `Binary` / `LargeBinary` / `BinaryView` / `FixedSizeBinary(n)` | `BLOB` (`UUID` if `ARROW:extension:name = "arrow.uuid"` & `n == 16`) | `duckdb_vector_assign_string_element_len` (no UTF-8 check; arbitrary bytes preserved) | `BLOB` | **Read** [`schema.rs#L39,L120-L138`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/arrow_interop/schema.rs#L120-L138), [`to_duckdb.rs#L202-L223,L536-L576`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/arrow_interop/to_duckdb.rs#L202-L223); **Measured** |
| `Timestamp(Second, Some(tz))` | `TIMESTAMPTZ` | `arrow::compute::cast` -> `Timestamp(Microsecond, Some(tz))` (`* 1_000_000`; **panics** if `cast` returns `Err`), copies `i64` us; `tz` string discarded (UTC instant preserved). | `TIMESTAMP WITH TIME ZONE` (`* 1_000_000` checked -> `ConversionException`) | **Read** [`schema.rs#L32`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/arrow_interop/schema.rs#L32), [`to_duckdb.rs#L311-L319,L377-L382`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/arrow_interop/to_duckdb.rs#L377-L382), [`arrow_duck_schema.cpp#L199-L216`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/function/table/arrow/arrow_duck_schema.cpp#L199-L216); **Measured** |
| `Timestamp(Millisecond / Microsecond, Some(tz))` | `TIMESTAMPTZ` | Cast to `Microsecond` (`* 1_000` / no-op), copies `i64` UTC epoch us | `TIMESTAMP WITH TIME ZONE` | **Read** [`to_duckdb.rs#L377-L382`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/arrow_interop/to_duckdb.rs#L377-L382); **Measured** |
| `Timestamp(Nanosecond, Some(tz))` | `TIMESTAMPTZ` (us) — **truncates nanos!** | Cast to `Microsecond` (truncates sub-us) | **`TIMESTAMPTZ_NS`** (cast to `TIMESTAMPTZ` rounds) | **Read** [`schema.rs#L32`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/arrow_interop/schema.rs#L32), [`arrow_duck_schema.cpp#L203-L205`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/function/table/arrow/arrow_duck_schema.cpp#L203-L205); **Measured** |
| `Timestamp(Second / Ms / Us / Ns, None)` | `TIMESTAMP_S` / `TIMESTAMP_MS` / `TIMESTAMP` / `TIMESTAMP_NS` | Direct `i64` copy (no scaling) | Same | **Read** [`schema.rs#L26-L31`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/arrow_interop/schema.rs#L26-L31), [`to_duckdb.rs#L383-L394`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/arrow_interop/to_duckdb.rs#L383-L394); **Measured** |

### Mismatch behavior (`AppendDataChunk` runs `VectorOperations::DefaultTryCast` with no `ClientContext`/ICU)

| Mismatch case | Rust `Appender::append_record_batch` (`DefaultTryCast`) | Python `INSERT INTO t SELECT * FROM arrow_tbl` (ICU/session TZ) | Evidence (`2026-12-18`) |
| --- | --- | --- | --- |
| `Timestamp(s/us, Some("UTC"))` -> `TIMESTAMP` (naive) | **Silently succeeds** (`ReinterpretCast`: raw UTC epoch us, ignores session `TimeZone`). | **Silently succeeds**, shifting by session `TimeZone` via ICU. | **Read** [`time_casts.cpp#L152-L154`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/function/cast/time_casts.cpp#L152-L154), [`vector_cast.cpp#L22-L26`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/common/vector_operations/vector_cast.cpp#L22-L26); **Measured** |
| `Timestamp(s, None)` -> `TIMESTAMPTZ` | **Silently succeeds** (`* 1_000_000`, treats naive as UTC). | **Silently succeeds**, interpreting naive in session `TimeZone`. | **Read** [`time_casts.cpp#L283-L287`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/function/cast/time_casts.cpp#L283-L287); **Measured** |
| `Timestamp(s/us, Some("UTC"))` -> `TIMESTAMP_S` | **Silently succeeds** (divides us by `1_000_000`, truncating sub-second; no TZ shift). | Shifts by session TZ, truncates sub-second. | **Read** [`time_casts.cpp#L163-L165`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/function/cast/time_casts.cpp#L163-L165); **Measured** |
| `Int64 -> VARCHAR`, `Float64 -> BIGINT`, `Boolean -> BIGINT/VARCHAR`, `Binary -> VARCHAR` | **Silently succeeds** via `DefaultTryCast`. | Same. | **Read** [`numeric_casts.cpp#L48-L78`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/function/cast/numeric_casts.cpp#L48-L78), [`blob_cast.cpp#L9-L11`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/function/cast/blob_cast.cpp#L9-L11); **Measured** |
| `Int64 -> INTEGER`, `Utf8 -> BIGINT` | **Value-dependent**: succeeds if all values fit/parse; fails (`InvalidInputException: type mismatch...`) on bad value. | Same (`ConversionException`). | **Read** [`appender.cpp#L349-L393`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/appender.cpp#L349-L393); **Measured** |
| Unimplemented cast (`Binary -> BIGINT`, `TIMESTAMPTZ -> BIGINT`) | **Null-dependent:** fails if any row is non-null; **silently succeeds** if all rows in the chunk are `NULL` (`TryVectorNullCast`). | Same! | **Read** [`default_casts.cpp#L84-L93`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/function/cast/default_casts.cpp#L84-L93); **Measured** |
| Column count mismatch | Fails if `num_rows > 0`; **silently `Ok(())` if `num_rows == 0`**. | Fails at bind time even for 0 rows. | **Read** [`appender.cpp#L362-L366`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/appender.cpp#L362-L366), [`src/appender/arrow.rs#L46-L59`](https://github.com/duckdb/duckdb-rs/blob/v1.20001.0/crates/duckdb/src/appender/arrow.rs#L46-L59); **Measured** |
| Nullable Arrow -> `NOT NULL` DuckDB | Arrow `is_nullable()` ignored; actual `NULL`s buffer and fail only on `Flush()` (or silently drop if `flush()` is omitted). | Fails immediately on `NULL`. | **Read** [`appender.cpp#L616-L629`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/main/appender.cpp#L616-L629); **Measured** |

- **Promises:** Exact lossless mapping for `Boolean`, `Int64`, `Float64`, `Utf8`, `Binary`, `Timestamp(Second/Microsecond, Some("UTC")) -> TIMESTAMPTZ` when schemas match (zero-cast fast path); constraint enforcement on `flush()`.
- **Does NOT promise:** Strict schema rejection (`DefaultTryCast` silently coerces mismatches, all-null unimplemented casts, and 0-row batches); panic-free `Timestamp(Second, Some(tz))` cast overflow in `to_duckdb.rs:316`; consistent TZ handling vs SQL.
- **Repeat in Rust `duckdb` 1.20001.0:** Test `arrow::compute::cast` overflow on `Timestamp(Second, Some("UTC"))` (`i64::MAX`), `TIMESTAMPTZ -> TIMESTAMP` under non-UTC TZ, and 0-row schema mismatch.

**My read:** When our Arrow schema matches the table DDL exactly (`BOOLEAN`, `BIGINT`, `DOUBLE`, `VARCHAR`, `BLOB`, `TIMESTAMPTZ`), `append_record_batch` hits DuckDB's zero-cast fast path cleanly. Because DuckDB silently coerces mismatches and skips 0-row validation, validating the `RecordBatch` schema in Rust (plus range-checking `Timestamp(Second, Some("UTC"))` within `±9_223_372_036_854` s so `arrow::compute::cast` cannot panic) is cheap insurance against silent data corruption.

---

## 13. Receiver-side checks as SQL

*Measured `2026-12-18` in Python `duckdb==2.0.1` against checkpointed ~11.0 MiB test DBs (`events` 500k rows / 5 row groups, `metrics` 100k, `devices` 10k, `schema_version` 1 row; 15.0 MiB with `PRIMARY KEY` ART index), attached from fresh `:memory:` via `ATTACH '<path>' AS r (READ_ONLY)` (cold attach overhead: **~21–26 ms**).*

### 13.1 Named columns hold no `NULL` (500k rows / 5 row groups)

| Candidate SQL | Warm ms (`CLEAN` / `NULL_FIRST` / `NULL_LAST` / `DEL_CKPT`) | Cold ms (`CLEAN` / `NULL_LAST`) | Plan & I/O | Evidence (`2026-12-18`) |
| --- | --- | --- | --- | --- |
| `SELECT 1 FROM r.events WHERE kind IS NULL LIMIT 1` | **0.56** / 0.81 / **0.76** / 1.04 | **0.79** / 1.58 | `Empty Result` (0/5 RGs); on `NULL_LAST`: **1/5 RGs** via zonemap | **Measured**; **Read** [`propagate_get.cpp#L198-L235`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/optimizer/statistics/operator/propagate_get.cpp#L198-L235), [`row_group.cpp#L732-L798`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/table/row_group.cpp#L732-L798) |
| `SELECT EXISTS (SELECT 1 FROM r.events WHERE c1 IS NULL), ...` (5 cols) | 2.41 / — / 2.58 / — | — | Each `EXISTS` keeps independent pushdown & 1/5 RG skip (unlike `OR`, which scans 5/5 RGs if ≥2 cols have `has_null=true`) | **Measured**; **Read** [`propagate_operator.cpp#L86-L100`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/optimizer/statistics/expression/propagate_operator.cpp#L86-L100) |
| `SELECT COUNT(*) - COUNT(kind) FROM r.events` (5 cols) | 0.82 (1.40) / 1.36 / 1.51 / 1.36 | 1.10 (1.85) / 2.35 | Rewrites `COUNT(col)` -> `count_star()` via `!CanHaveNull()`, reads partition stats | **Measured**; **Read** [`count.cpp#L278-L286`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/function/aggregate/distributive/count.cpp#L278-L286) |
| `SELECT COUNT(*) FILTER (WHERE kind IS NULL) FROM r.events` (5 cols) | 1.69 (2.72) / 1.62 / 2.24 / 1.51 | 2.91 (4.59) / 3.12 | **Always scans 5/5 RGs** — does **not** trust persisted `has_null` stats | **Measured**; **Read** [`propagate_aggregate.cpp#L196-L199`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/optimizer/statistics/operator/propagate_aggregate.cpp#L196-L199) |
| `pragma_storage_info('r.events')` (`stats.has_null`) | 4.67 / 4.67 / 5.09 / **4.69 (WRONG: `True`)** | 6.25 / 7.38 | 8× slower and **false-positives** after `DELETE` + `CHECKPOINT` | **Measured** |

### 13.2 No key appears twice (500k rows)

| Candidate SQL | Warm ms (`CLEAN` / `DUP_FIRST` / `DUP_LAST` / `WITH_PK`) | Cold ms (`CLEAN`) | 1 `NULL` | 2 `NULL`s | Plan notes (`2026-12-18`) |
| --- | --- | ---: | --- | --- | --- |
| Single: `COUNT(*) != COUNT(DISTINCT k)` | **16.8** / **19.5** / **17.2** / 17.4 | 23.5 | **`True` (BUG)** | `True` | `COUNT(DISTINCT)` skips `NULL` (false-positive on 1 `NULL`) |
| Single: `(SELECT COUNT(*) FROM r.t) != (SELECT COUNT(*) FROM (SELECT DISTINCT k FROM r.t))` | 19.0 / 19.6 / 18.5 / **17.2** | **20.8** | `False` | `True` | Zero-scan `COUNT(*)` + 1 `Hash Group By` |
| Single: `SELECT 1 FROM r.t GROUP BY k HAVING COUNT(*) > 1 LIMIT 1` | 23.7 / 26.6 / 25.7 / 23.4 | 28.9 | `False` | `True` | Pipeline-breaking `Hash Group By` (does not short-circuit on `DUP_FIRST`); can return offending `k` |
| Composite: `(SELECT COUNT(*) FROM r.t) != (SELECT COUNT(*) FROM (SELECT DISTINCT k1, k2 FROM r.t))` | **20.1** / **21.6** / **18.7** / **20.6** | 34.8 | `False` | `True` | Fastest composite (avoids `STRUCT` packing) |
| Composite: `SELECT 1 FROM r.t GROUP BY k1, k2 HAVING COUNT(*) > 1 LIMIT 1` | 22.1 / 28.0 / 25.8 / 21.5 | 35.0 | `False` | `True` | ~2 ms slower; returns offending `(k1, k2)` |

*Note:* `PRIMARY KEY` / `UNIQUE` ART indexes do **not** accelerate uniqueness SQL (**Measured** + **Read** [`remove_redundant_order_keys.cpp#L60`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/optimizer/remove_redundant_order_keys.cpp#L60)).

### 13.3 Version table holds expected value (and exactly 1 row)

| Candidate SQL | Warm / Cold ms | 0 rows | 1 `NULL` | 1 wrong | 1 right | ≥2 rows | Notes (`2026-12-18`) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `SELECT version FROM r.schema_version LIMIT 2` (check `len==1 and val==expected` in host) | **0.65 / 1.06** | `False` | `False` | `False` | `True` | `False` | Reads actual row data (not stats); returns actual value for error logs (**Measured**) |
| `SELECT COUNT(*) = 1 AND COALESCE(MIN(version) = 1, FALSE) FROM r.schema_version` | 1.01 / 1.40 | `False` | `False` | `False` | `True` | `False` | Folds to partition stats (**Measured**; **Read** [`propagate_aggregate.cpp#L176-L226`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/optimizer/statistics/operator/propagate_aggregate.cpp#L176-L226)) |
| `SELECT COUNT(*) = 1 AND COUNT(*) FILTER (WHERE version = 1) = 1 FROM r.schema_version` | 1.23 / 1.53 | `False` | `False` | `False` | `True` | `False` | Pure SQL boolean, scans data (**Measured**) |
| `SELECT (SELECT version FROM r.schema_version) = 1` | 1.08 / 1.47 | **`None`** | **`None`** | `False` | `True` | **Throws** | Avoid (3-valued `NULL` + exception on ≥2 rows) (**Measured**) |

### 13.4 Table definitions match a described layout (attached DB `r`)

| Mechanism | Scope | Warm / Cold ms | Pitfalls & catalog pushdown | Evidence (`2026-12-18`) |
| --- | --- | --- | --- | --- |
| `duckdb_tables()` (`WHERE database_name = 'r' AND NOT internal`) | Base tables only | **1.47 / 2.10** | Skips views (never binds views); pushes `database_name` via `SystemCatalogScanner`. | **Measured**; **Read** [`duckdb_tables.cpp#L143-L172`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/function/table/system/duckdb_tables.cpp#L143-L172) |
| `duckdb_columns()` (`WHERE database_name = 'r' AND NOT internal`) | Tables **and views** | **1.62 / 2.11** | `column_index` (1-based, dense), `data_type`, `is_nullable` (`BOOL`), `is_generated`. **Includes & binds views**! **Join trap:** joining `duckdb_tables() t JOIN duckdb_columns() c` without repeating `AND c.database_name = 'r'` loses pushdown (**24.5 ms** vs **3.55 ms** cold). | **Measured**; **Read** [`duckdb_columns.cpp#L126-L255,L310-L318`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/function/table/system/duckdb_columns.cpp#L126-L255) |
| `information_schema.columns` (`WHERE table_catalog = 'r'`) | Tables **and views** | 3.31 / 4.71 | **~2× slower** SQL view over `duckdb_columns` projecting 44 cols (`is_nullable = 'YES'/'NO'`). | **Measured**; **Read** [`default_views.cpp#L153-L166`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/catalog/default/default_views.cpp#L153-L166) |
| `DESCRIBE r.main.<t>` / `pragma_table_info('r.main.<t>')` | Single table/view | 0.76 (4 tbls: 2.85) / 0.68 | Per-table (cannot detect extra tables/schemas alone); `DESCRIBE` **hides `GENERATED` columns**; `pragma_table_info` mixes generated exprs into `dflt_value`; both bind views. | **Measured**; **Read** [`pragma_table_info.cpp#L40-L158`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/function/table/system/pragma_table_info.cpp#L40-L158) |

All four call `LogicalType::ToString()` identically: `INT4`->`INTEGER`, `INT8`->`BIGINT`, `FLOAT8`->`DOUBLE`, `STRING`/`TEXT`->`VARCHAR`, `BOOL`->`BOOLEAN`, `TIMESTAMPTZ`->`TIMESTAMP WITH TIME ZONE`, `DECIMAL(18, 4)`->`DECIMAL(18,4)` (**Read** + **Measured**).

- **Promises:** Canonical `LogicalType::ToString()` across all catalog functions; sound conservative `has_null` stats for DuckDB-written files; `database_name` pushdown in `SystemCatalogScanner`.
- **Does NOT promise:** Verifying persisted `BaseStatistics` (`has_null`, `min`/`max`) against raw column data on `READ_ONLY` scans ([`base_statistics.cpp#L513-L560`](https://github.com/duckdb/duckdb/blob/v2.0.1/src/storage/statistics/base_statistics.cpp#L513-L560)); excluding views from `duckdb_columns()`; accelerating uniqueness via `PRIMARY KEY`.
- **Host / Python vs Rust note:** After `ATTACH '<path>' AS r (READ_ONLY)`, set `enable_external_access=false` + `lock_configuration=true`, then gate in strict order: (1) `duckdb_schemas()`, `duckdb_views()`, `duckdb_tables()` (exact schema set, zero views, exact table set) *before* `duckdb_columns()`; (2) compare `duckdb_columns()` rows against expected layout; (3) `SELECT version FROM r.schema_version LIMIT 2`; (4) NULL and uniqueness checks using static host identifiers. Heavy work runs in DuckDB C++, so Python receivers don't need Rust reimplementation (just offload via worker thread if async).

**My read:** Use `duckdb_schemas()`/`duckdb_views()`/`duckdb_tables()` + `duckdb_columns()` (2× faster than `information_schema`, exposes `is_generated` unlike `DESCRIBE`, and avoids binding rogue views). For NULL checks, pick based on threat model: `EXISTS (SELECT 1 FROM r.t WHERE col IS NULL)` is ~0.6–2.4 ms via `has_null` pruning for honest writers, while `COUNT(*) FILTER (WHERE col IS NULL)` costs only ~1.7–4.6 ms per 500k rows and actually scans every validity mask if forged statistics are in scope. For uniqueness, `(SELECT COUNT(*)) != (SELECT COUNT(*) FROM (SELECT DISTINCT ...))` is fastest (~19–21 ms / 500k rows), while `GROUP BY ... HAVING COUNT(*) > 1 LIMIT 1` costs ~2–5 ms more to return the offending key.

---

## 14. Building it

### Compilers, build backends, cross-compilation, and RAM profile

| Aspect | Finding | Evidence (`2026-12-18`) |
| --- | --- | --- |
| Rust MSRV & C++ standard | Rust `1.88` (ed. 2024); **C++17 required** (`-std=c++17`; DuckDB 2.0 dropped C++11). | **Read** [`libduckdb-sys/Cargo.toml#L12-L16`](https://github.com/duckdb/duckdb-rs/blob/e3b2d244c90e9074db5e4af635bad58ab469b672/crates/libduckdb-sys/Cargo.toml#L12-L16), [`build_bundled_cc.rs#L106-L109`](https://github.com/duckdb/duckdb-rs/blob/e3b2d244c90e9074db5e4af635bad58ab469b672/crates/libduckdb-sys/build_bundled_cc.rs#L106-L109). |
| `bundled` (`cc`) layout | Compiles vendored `duckdb.tar.gz` (`8.5 MiB` -> `58 MB`) as a **unity build (`ub_*.cpp`)**, NOT a single `duckdb.cpp`. Default `bundled` (`base` + `core_functions`) = **305 TUs** (`25.3 MiB` expanded `.cpp`); `extensions-full` = **411 TUs**. Needs only a C++17 compiler + `ar` (no CMake, Ninja, or `libclang`; pregenerated bindings ship). **No jemalloc**; cannot disable unity builds (`DUCKDB_DISABLE_UNITY` is `bundled-cmake` only). | **Measured** (local `duckdb.tar.gz` & `manifest.json`); **Read** [`build_bundled_cc.rs#L37-L109`](https://github.com/duckdb/duckdb-rs/blob/e3b2d244c90e9074db5e4af635bad58ab469b672/crates/libduckdb-sys/build_bundled_cc.rs#L37-L109). |
| Largest TUs & RAM throttle | Largest expanded TUs: `utf8proc.cpp` (2.27 MB), `ub_src_parser_peg_transformer.cpp` (1.73 MB, 46 files), `ub_src_optimizer.cpp` (1.09 MB, 57 files), `ub_src_common.cpp` (0.99 MB, 55 files). `cc` enables `parallel` and inherits Cargo's jobserver (`CARGO_BUILD_JOBS` / `-j N`) — cap `CARGO_BUILD_JOBS` in RAM-limited CI containers. | **Measured** (local `manifest.json`); **Read** [`libduckdb-sys/Cargo.toml#L129-L132`](https://github.com/duckdb/duckdb-rs/blob/e3b2d244c90e9074db5e4af635bad58ab469b672/crates/libduckdb-sys/Cargo.toml#L129-L132), [`cc-rs/job_token.rs#L27-L44`](https://github.com/rust-lang/cc-rs/blob/6f4f23517d6a15a8c4ad478c372e93bf85594678/src/parallel/job_token.rs#L27-L44). |
| `manylinux_2_28` & macOS `arm64` toolchains | `quay.io/pypa/manylinux_2_28_{x86_64,aarch64}` (AlmaLinux 8) ships **GCC 14** (`gcc-toolset-14-gcc-c++`, `_GLIBCXX_USE_CXX11_ABI=1`; scheduled move to GCC 16 on 2027-01-03 per `pypa/manylinux#1878`). macOS `arm64` uses Apple Clang; set `MACOSX_DEPLOYMENT_TARGET=11.0` explicitly so `cc-rs` matches `macosx_11_0_arm64`. | **Read** [`pypa/manylinux README`](https://github.com/pypa/manylinux/blob/36c293db7b2f0bb2e6bcebba22cb6647234b6430/README.rst), [`platform.hpp#L75-L79`](https://github.com/duckdb/duckdb/blob/8d78114e90a53823803660bf821f6073ac87da8c/src/include/duckdb/common/platform.hpp#L75-L79), [`cc-rs/src/lib.rs#L5996-L6025`](https://github.com/rust-lang/cc-rs/blob/6f4f23517d6a15a8c4ad478c372e93bf85594678/src/lib.rs#L5996-L6025). |
| Cross-compiling `aarch64` Linux | `duckdb-rs` marks `bundled` cross-compilation **"best-effort (not covered by CI)"**; CI builds arm64 natively on `ubuntu-24.04-arm`. `build_bundled_cc.rs` passes no `-march=native` flags, so GNU cross-compilers (`CXX_aarch64_unknown_linux_gnu`) work in principle. **`maturin --zig` caveat:** `zig c++` compiles against LLVM `libc++`, not GNU `libstdc++` (mismatches `cc < 1.8`'s `-lstdc++` default and differs from system `libstdc++`). Native `manylinux_2_28_aarch64` avoids cross-toolchain and QEMU overhead. | **Read** [`duckdb-rs README#L347`](https://github.com/duckdb/duckdb-rs/blob/e3b2d244c90e9074db5e4af635bad58ab469b672/README.md#L347), [`rust.yaml#L118-L246`](https://github.com/duckdb/duckdb-rs/blob/e3b2d244c90e9074db5e4af635bad58ab469b672/.github/workflows/rust.yaml#L118-L246), [`cargo-zigbuild/cargo_env.rs#L123-L137`](https://github.com/rust-cross/cargo-zigbuild/blob/7d2558f9411923b611f5b8531d8605cb865a538e/src/zig/cargo_env.rs#L123-L137). |

### Build environment switches (`libduckdb-sys` 1.20001.0, **Read** `2026-12-18`)

| Switch | Backend | Behavior |
| --- | --- | --- |
| `DUCKDB_DOWNLOAD_LIB` | Linked (non-`bundled`) | **Defaults to ON when unset** (`.duckdb-release` downloads shared `libduckdb` from `https://install.duckdb.org/v2.0.1`). Set `=0` to disable; incompatible with `DUCKDB_STATIC`. Use `default-features = false, features = ["bundled", "appender-arrow"]` to drop `download-lib`/`ureq`/`rustls` completely ([`build_linked.rs#L143-L355`](https://github.com/duckdb/duckdb-rs/blob/e3b2d244c90e9074db5e4af635bad58ab469b672/crates/libduckdb-sys/build_linked.rs#L143-L355)). |
| `DUCKDB_LIB_DIR`, `DUCKDB_INCLUDE_DIR`, `DUCKDB_STATIC` | Linked | Override library/header paths; `DUCKDB_STATIC!=0` links `static=duckdb_static` ([`build_linked.rs#L24-L91`](https://github.com/duckdb/duckdb-rs/blob/e3b2d244c90e9074db5e4af635bad58ab469b672/crates/libduckdb-sys/build_linked.rs#L24-L91)). |
| `DUCKDB_USE_CMAKE` | **Does not exist** | CMake backend is enabled only by Cargo feature `bundled-cmake` (git checkout only; `duckdb-sources` excluded from crates.io) ([`build.rs#L99-L112`](https://github.com/duckdb/duckdb-rs/blob/e3b2d244c90e9074db5e4af635bad58ab469b672/crates/libduckdb-sys/build.rs#L99-L112)). |
| `DEBUG`, `NUM_JOBS`, `OPT_LEVEL`, `CXXSTDLIB_STATIC`, `MACOSX_DEPLOYMENT_TARGET` | `bundled` (`cc`) | Cargo `DEBUG` sets `-DDEBUG` (`D_ASSERT`) vs `-DNDEBUG` ([`build_bundled_cc.rs#L125-L136`](https://github.com/duckdb/duckdb-rs/blob/e3b2d244c90e9074db5e4af635bad58ab469b672/crates/libduckdb-sys/build_bundled_cc.rs#L125-L136)); others handled by `cc-rs`. |

### `libstdc++` linking, `auditwheel`, and Chainguard `wolfi-base`

| Aspect | Verified behavior | Evidence (`2026-12-18`) |
| --- | --- | --- |
| Dynamic vs static `libstdc++` | **Dynamic by default.** `build_bundled_cc.rs` calls `cfg.cpp(true)` -> `cc-rs` emits `-lstdc++` (Linux GNU) / `-lc++` (macOS). | **Read** [`build_bundled_cc.rs#L107-L141`](https://github.com/duckdb/duckdb-rs/blob/e3b2d244c90e9074db5e4af635bad58ab469b672/crates/libduckdb-sys/build_bundled_cc.rs#L107-L141), [`cc-rs/src/lib.rs#L4969-L5055`](https://github.com/rust-lang/cc-rs/blob/6f4f23517d6a15a8c4ad478c372e93bf85594678/src/lib.rs#L4969-L5055). |
| What `auditwheel` & `maturin` do on `manylinux_2_28` | **`libstdc++.so.6` and `libgcc_s.so.1` ARE in `manylinux_2_28`'s `lib_whitelist`**, so `auditwheel repair` / `maturin` **does NOT vendor `libstdc++.so.6`** into `<pkg>.libs/`. Max allowed versions (`x86_64` & `aarch64`): **`GLIBC <= 2.28`**, **`GLIBCXX <= 3.4.24`**, **`CXXABI <= 1.3.11`**, **`GCC <= 7.0.0`**. `gcc-toolset-14` inside `manylinux_2_28` stays `<= GLIBCXX_3.4.24` via `libstdc++_nonshared.a`; building on Ubuntu 24.04 fails `manylinux_2_28` validation. | **Read** [`auditwheel manylinux-policy.json`](https://github.com/pypa/auditwheel/blob/9043912e05ba269debdeb1a4c8050af997ba2395/src/auditwheel/policy/manylinux-policy.json), [`maturin linux.rs#L214-L231`](https://github.com/PyO3/maturin/blob/583d339ecd1564e3d90d02a6bc08a7d9008237c2/src/auditwheel/linux.rs#L214-L231). |
| **Wolfi (`wolfi-base` + Python)** | **`cgr.dev/chainguard/wolfi-base:latest` does NOT ship `libstdc++`** (has `glibc` + `libgcc` only), and Wolfi's `python-3.12`/`3.13`/`3.14` APKs do **not** depend on `libstdc++`. Importing a dynamic-`libstdc++` `manylinux_2_28` wheel in `wolfi-base` + `apk add python-3.x` **will fail** (`libstdc++.so.6: cannot open shared object file`) unless **`apk add libstdc++`** is installed (or `cgr.dev/chainguard/python` / `glibc-dynamic`, which **do** ship `libstdc++`, is used). | **Read** [`wolfi-base/locked_config.json`](https://github.com/chainguard-images/images/blob/cb5ec863c9a8efc6a61c953c7b228c2ded6f4f8d/images/wolfi-base/locked_config.json), [`python/locked_config.json`](https://github.com/chainguard-images/images/blob/cb5ec863c9a8efc6a61c953c7b228c2ded6f4f8d/images/python/locked_config.json), [`wolfi-dev/os python-3.12.yaml`](https://github.com/wolfi-dev/os/blob/d56699d1f1b9d89c69d49d64f4300a44c26c91a8/python-3.12.yaml). |
| Static `libstdc++` option (`CXXSTDLIB_STATIC=1`) | Supported by `cc >= 1.7`, but requires `-fPIC` `libstdc++.a` and risks ELF symbol interposition / duplicate C++ runtime state alongside other C++ wheels (`pyarrow`, `duckdb`) unless C++ symbols are hidden with a linker version script. | **Read** [`cc-rs/src/lib.rs#L345-L354`](https://github.com/rust-lang/cc-rs/blob/6f4f23517d6a15a8c4ad478c372e93bf85594678/src/lib.rs#L345-L354). |
| macOS `arm64` (`maturin` / `delocate`) | Dynamically links `/usr/lib/libc++.1.dylib` (system library, left external). | **Read** [`maturin macos.rs#L298-L313`](https://github.com/PyO3/maturin/blob/583d339ecd1564e3d90d02a6bc08a7d9008237c2/src/auditwheel/macos.rs#L298-L313). |

- **Promises:** `bundled` (`cc`) compiles offline with only a C++17 compiler; `manylinux_2_28` with `gcc-toolset-14` stays `<= GLIBCXX_3.4.24`; `maturin` honors `MACOSX_DEPLOYMENT_TARGET`.
- **Does NOT promise:** Cross-compilation CI coverage (`duckdb-rs`); vendoring `libstdc++.so.6` in `auditwheel`; `libstdc++.so.6` presence in `wolfi-base` + `python-3.x`; disabling unity builds in `bundled` (`cc`).

**My read:** Building natively in `manylinux_2_28_x86_64`, `manylinux_2_28_aarch64` (native arm64 runner, not QEMU or `maturin --zig`), and macOS `arm64` (`MACOSX_DEPLOYMENT_TARGET=11.0`) with `default-features = false, features = ["bundled", "appender-arrow"]` and capped `CARGO_BUILD_JOBS` is the lowest-friction path. The `wolfi-base` constraint forces an explicit choice: either require `apk add libstdc++` (or `cgr.dev/chainguard/python`) in the Wolfi image, or test `CXXSTDLIB_STATIC=1` with a strict linker version script hiding `std::` / `__cxxabiv1` symbols (higher maintenance and ABI-isolation risk if the host also imports `pyarrow` or `duckdb`).

---

## Not verified

- **Compiled Rust binary execution of `duckdb` `1.20001.0` (`bundled` + `appender-arrow`)** — intentionally skipped per sweep instructions (bundled build time/size already measured elsewhere). All Rust crate internals (`appender`, `config`, `inner_connection`, `arrow_interop`, `Send`/`Sync`, `build*.rs`) were verified by **Read** of the exact crates.io `1.20001.0` sources, while DuckDB `2.0.1` engine behavior was **Measured** via Python `duckdb==2.0.1` + C API `ctypes`. Items flagged "Repeat in Rust" across Sections 1–12 remain to be confirmed in Rust integration tests.
- **`arrow-cast` 60.2.0 overflow behavior** on `Timestamp(Second, Some("UTC"))` values exceeding `±9_223_372_036_854` s (`i64::MAX / 1_000_000`): whether default `CastOptions { safe: true }` returns `NULL` or `Err` (which would panic at `to_duckdb.rs:316`).
- **Peak RAM (GB) per compiler job** and empirical `auditwheel show` output inside `quay.io/pypa/manylinux_2_28_{x86_64,aarch64}`, plus whether `gcc-toolset-14` ships `-fPIC` `libstdc++.a` for `CXXSTDLIB_STATIC=1` or whether `maturin --zig` compiles DuckDB `2.0.1` cleanly.
- **macOS `arm64` runtime behavior** (`F_FULLFSYNC` under `fsync_mode=FULL`, `st_blocks` / `Trim`, `allocator_background_threads` no-op) and **real power-loss fault injection** (`dm-flakey` / `dm-log-writes`, torn 4 KiB header during `WriteHeader`) — only Linux `SIGKILL`, `RLIMIT_FSIZE` (`EFBIG`), and `strace` (`ENOSPC`/`EIO`) were measured.
- **Reading `v1.0.0` (`64`) files with DuckDB `1.0.0`** or `v1.3`–`v1.5` files with `1.3`–`1.5` binaries (only `1.2.2` and `2.0.1` Python venvs were provisioned).
- **Network filesystems (NFS/SMB/FUSE)** for `fcntl(F_SETLK)` `ENOTSUP` / lockd behavior (read in C++ only).
- **End-to-end binary forging of `BaseStatistics.has_null`** on disk (inferred from C++ source + `EXPLAIN ANALYZE` showing `0/5` row groups scanned).

## Leads I did not follow

- **C API v2 (`capi-v2` feature in `libduckdb-sys`, `duckdb_v2_*`)** — including `CV2Instance::Attach` whitelisting under `enable_external_access=false` and `DBInstanceCache` routing (not yet wrapped by `duckdb` `1.20001.0`).
- **`QueryAppender` (`duckdb_appender_create_query`)** — supports `MERGE INTO` / `ON CONFLICT` inside an appender in C API / Python 2.0, but is not wrapped in `duckdb` `1.20001.0`.
- **`COPY FROM DATABASE` compaction** for reclaiming interior free blocks (unnecessary under append-only + 5-min/25-MiB file rotation).
- **Encrypted DuckDB files (`ENCRYPTION_KEY`, `WAL_VERSION = 3`)** and `IO_MODE='DIRECT_IO'` / `IO_MODE='MMAP'` (`SIGBUS` on out-of-space) — out of scope for plain local files.
- **Additional catalog object checks on the receiver** (`duckdb_constraints()`, `duckdb_indexes()`, `duckdb_sequences()`, `duckdb_macros()`, `duckdb_types()`) and receiver throughput under `threads=1` with concurrent HTTP PUTs.
- **Impact of `pypa/manylinux#1878`** (scheduled `gcc-toolset-14` -> `gcc-toolset-16` upgrade on 2027-01-03) and `sccache` caching for `cc-rs` CI builds.
