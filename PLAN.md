# Experiment Plan

## Card `k03`: Two ways of putting the same rows into DuckDB

### 1. Question

One consumer thread receives encoded rows over a bounded channel from 4 producer threads and writes them into a file-backed DuckDB database. How does end-to-end throughput (rows/sec) compare between:

- **Row path:** calling `Appender::append_row` for each received message, then flushing and committing at commit points, vs.
- **Batch path:** accumulating received messages into Apache Arrow array builders, building one `RecordBatch` at each commit point, calling `Appender::append_record_batch` once, then flushing and committing,

when the generated rows, wire format (`rkyv` validated in-place access, or `postcard` deserialized), and commit points (main series: 50,000 and 100,000 rows; second series: 50,000 rows or 250 ms, whichever comes first) are the same?

### 2. How Results Answer the Question Each Way

All outcomes are treated equally with no prior expectation:

- **Batch path faster than row path:** For a given format and series, the ratio of medians `median(batch_rps) / median(row_rps)` is clearly above `1.0` (outside the A/A control's noise band, e.g. `> 1.05`), and individual per-round ratios are consistently `> 1.0` with non-overlapping or well-separated IQRs.
- **Row path faster than batch path:** The ratio of medians is clearly below `1.0` (e.g. `< 0.95`), and individual per-round ratios are consistently `< 1.0` with non-overlapping or well-separated IQRs.
- **No meaningful difference ("about the same"):** The ratio of medians lies near `1.0` (within the empirical noise band observed in the A/A control, e.g. `[0.95, 1.05]`), and per-round ratios straddle `1.0`.
- **Condition-dependent ("it depends"):** The direction or magnitude of the ratio differs meaningfully across wire formats (`rkyv` vs. `postcard`, e.g., if wire deserialization dominates end-to-end time) or across commit policies (main fixed-row series vs. second row-or-time series, e.g., if a slower path triggers more 250 ms time-based commits with smaller batches).
- **Inconclusive ("I could not tell"):** High run-to-run variance swamps the observed difference between paths, or a control fails and invalidates the harness.

### 3. Pinned Versions and Crate Layout

- Rust toolchain: `1.99.1` (pinned in `rust-toolchain.toml`).
- Standalone crate in `k03/` with its own `[workspace]` table and committed `k03/Cargo.lock`:
  - `duckdb = "=1.20001.0"` with `features = ["bundled", "appender-arrow", "vtab-arrow"]` (Arrow types and builders imported via `duckdb::arrow`, which re-exports `arrow 60.3.0`).
  - `rkyv = "=0.8.18"` (default features: `std`, `bytecheck`).
  - `postcard = "=1.2.0"` with `features = ["use-std"]`.
  - `crossbeam-channel = "=0.5.17"`.
  - `serde = "1"` with `features = ["derive"]` (required for `postcard` serialization/deserialization).
- Release build (`cargo build --release --locked`).
- DuckDB opened with default settings (`Connection::open(&db_path)` with no PRAGMA or `Config` overrides), using a brand-new database file in a fresh subdirectory of `std::env::temp_dir()` for every measurement, deleted after post-commit verification.

### 4. Data Generation, Envelope, and Choices Left Open by the Card

All 100,000 rows are generated deterministically before the clock starts using a fixed-seed SplitMix64 PRNG and stored in memory as 4 read-only slices of 25,000 `WireMessage` values (one slice per producer).

- **Table name:** `events_telemetry` (16 ASCII characters).
- **Table schema:**
  ```sql
  CREATE TABLE events_telemetry (
      event_id BIGINT NOT NULL,
      user_id BIGINT NOT NULL,
      latency_ms DOUBLE NOT NULL,
      score DOUBLE,
      is_error BOOLEAN NOT NULL,
      status_code INTEGER NOT NULL,
      service VARCHAR NOT NULL,
      endpoint VARCHAR NOT NULL,
      trace_id VARCHAR,
      payload_tag BLOB NOT NULL
  );
  ```
- **Envelope per message:** `producer_id: u32` (`0..4`), `schema_version: u16` (`1`), `timestamp: i64` (`1_700_000_000_000_000 + event_id`), `table_name: String` (`"events_telemetry"`, 16 chars). The consumer inspects and asserts the envelope (`schema_version == 1`, `table_name == "events_telemetry"`, `producer_id < 4`, `timestamp > 0`) on every message on both paths so the envelope cannot be optimized away.
- **Row values (producer `p in 0..4`, local index `i in 0..25_000`):**
  - `event_id`: `(p * 25_000 + i) as i64` (100,000 unique IDs `0..100_000`).
  - `user_id`: pseudo-random `i64` in `1..=1_000_000`.
  - `latency_ms`: `(rng % 100_000) as f64 / 100.0` (0.00 to 999.99; finite, exact decimal centiseconds for exact verification).
  - `score`: `None` when `i % 10 == 0` (exact 10% null overall and 10% per producer), else `Some((rng % 10_000) as f64 / 1000.0)`.
  - `status_code`: uniform pseudo-random selection from 8 HTTP codes `[200, 201, 204, 304, 400, 404, 500, 503]`.
  - `is_error`: `status_code >= 500` (25% true).
  - `service`: uniform pseudo-random selection from 8 fixed 12-character ASCII strings (`auth-svc-001` .. `srch-svc-008`).
  - `endpoint`: uniform pseudo-random selection from 8 fixed 28-character ASCII strings (`/api/v1/...`).
  - `trace_id`: `None` when `i % 5 == 0` (exact 20% null overall and 20% per producer), else 32 lowercase hexadecimal characters formed from `(rng_hi, mix64(event_id as u64))` where `mix64` is a bijection on `u64`, guaranteeing all 80,000 non-null `trace_id` values are distinct.
  - `payload_tag`: 24 pseudo-random bytes stored as `[u8; 24]` (serialized in `postcard` via `serialize_bytes`/`deserialize_bytes` so it encodes/decodes as a 24-byte slice without per-element loop overhead; archived inline in `rkyv`).
- **Wire formats and channel:**
  - Single bounded `crossbeam_channel::bounded(16_384)` shared by all 4 producers and 1 consumer.
  - `rkyv`: producers call `rkyv::to_bytes::<rkyv::rancor::Error>(&msg)` and send `rkyv::util::AlignedVec` (preserving required alignment); consumer validates and reads in place via `rkyv::access::<ArchivedWireMessage, rkyv::rancor::Error>(&bytes)`.
  - `postcard`: producers call `postcard::to_stdvec(&msg)` and send `Vec<u8>`; consumer deserializes via `postcard::from_bytes::<WireMessage>(&bytes)` into the owned `WireMessage` struct. (Borrowed deserialization is tested separately as a Linux sensitivity check.)

### 5. Consumer Paths, Transactions, and Commit Policies

- **Transaction lifecycle (identical across both paths):** Each commit window begins an explicit DuckDB transaction (`let tx = conn.transaction()?;`). At the commit point, the appender is explicitly flushed (`app.flush()?`), dropped, and `tx.commit()?` is called.
- **Row path:** Opens `let mut app = tx.appender("events_telemetry")?;` at the start of the commit window; for each received message, calls `app.append_row(params![...])?` passing primitive values and zero-copy `&str` / `Option<&str>` / `&[u8]` slices directly from the archived or deserialized message.
- **Batch path:** Holds 10 Arrow builders (`Int64Builder`, `Int64Builder`, `Float64Builder`, `Float64Builder`, `BooleanBuilder`, `Int32Builder`, `StringBuilder` x3, `BinaryBuilder`) pre-allocated for `max_rows = 50_000` (with expected byte capacities for strings and 24-byte blobs). At the commit point, calls `.finish()` on each builder, builds one `RecordBatch`, opens `let mut app = tx.appender("events_telemetry")?;`, calls `app.append_record_batch(batch)?` once, flushes, drops `app`, and calls `tx.commit()?`.
- **Main series commit policy:** Flush and commit when `pending == 50_000` (exactly at 50,000 and 100,000 rows; 2 commits, both triggered by `row_limit`).
- **Second series commit policy:** Flush and commit when `pending == 50_000` (`row_limit`) or 250 ms have elapsed since the first uncommitted row of the current commit window arrived (`time_limit`), whichever comes first. When `pending == 0`, the consumer waits with `rx.recv()` and sets `deadline = Instant::now() + Duration::from_millis(250)` upon receiving the first row of the window. While `pending > 0`, it receives with `rx.recv_deadline(deadline)` and checks `pending >= 50_000` or `Instant::now() >= deadline` after processing each message (and commits on `RecvTimeoutError::Timeout` with `time_limit`, or on `RecvTimeoutError::Disconnected` with `eof` if `pending > 0`). Every commit's row count and trigger are recorded and printed.

### 6. Timing Protocol, Interleaving, and Repetitions

- **Start/stop clock:** Before starting the clock, the DB file and table are created, the channel is constructed, and all 4 producer threads are spawned and synchronized on a `ready_barrier` (size 5). Once all 4 producers reach `ready_barrier`, the consumer records `t0 = Instant::now()`, releases `go_barrier` (size 5) so producers immediately begin encoding and sending, consumes all 100,000 rows, and stops the clock (`elapsed = t0.elapsed()`) immediately after the final `tx.commit()?` returns. Thread joining, post-commit verification, and file cleanup occur after the clock stops.
- **Interleaving and varied order:** Each round runs all 4 cells (`rkyv_row`, `rkyv_batch`, `postcard_row`, `postcard_batch`) once in a balanced 4x4 Latin-square rotation:
  - Round mod 4 == 0: `rkyv_row`, `rkyv_batch`, `postcard_row`, `postcard_batch`
  - Round mod 4 == 1: `rkyv_batch`, `postcard_batch`, `rkyv_row`, `postcard_row`
  - Round mod 4 == 2: `postcard_batch`, `postcard_row`, `rkyv_batch`, `rkyv_row`
  - Round mod 4 == 3: `postcard_row`, `rkyv_row`, `postcard_batch`, `rkyv_batch`
  Every cell appears equally often in positions 1..4, and batch precedes row in half the rounds and follows row in the other half for each wire format.
- **Repetitions:**
  - **Mac (`./k03/run.sh`, default `--profile mac`, intended to complete well under 10 minutes after compilation):**
    - Controls (Section 7) + decode-only diagnostic (2 rounds).
    - Main series: 1 logged warmup round + **16 measured rounds** (16 measurements/cell >= 15).
    - Second series: 1 logged warmup round + **8 measured rounds** (8 measurements/cell >= 5).
  - **Linux (`./k03/run.sh --profile linux`):**
    - Controls (Section 7) + decode-only diagnostic (3 rounds).
    - Main series: 1 logged warmup round + **8 measured rounds** (8 measurements/cell >= 5).
    - Second series: 1 logged warmup round + **8 measured rounds** (8 measurements/cell >= 5).
    - Separate sensitivity run (Section 9): 4 rounds per sensitivity variant.

### 7. Controls

Every control has a known, certain outcome regardless of the answer to `k03`:

1. **Control A — Negative / Null-effect control (A/A symmetry):**
   - Interleave two labels (`aa_left`, `aa_right`) that execute the exact same pipeline (`rkyv` + `row`, main series) for 4 rounds (alternating order `left, right` / `right, left`).
   - **Must show:** Ratio of medians `aa_right / aa_left` near `1.00` (within `[0.90, 1.10]`) with per-round ratios straddling `1.00` and no systematic bias from the harness, barrier, or file creation/cleanup.
2. **Control B — Positive / Known-slowdown control (injected delay):**
   - Interleave `delay_base` (`rkyv` + `row`, main series) vs. `delay_plus400ms` (identical except a deliberate `std::thread::sleep(Duration::from_millis(200))` right before each of the 2 commits, adding 400 ms total wall time) for 4 rounds.
   - **Must show:** `delay_plus400ms` is slower on 4/4 rounds by ~350–450 ms, with observed throughput ratio closely matching `t_base / (t_base + 0.400s)` and clearly `< 1.0`.
3. **Control C — Positive / Timer-trigger control (second-series 250 ms trigger):**
   - Run 1,000 rows (250 rows per producer, well below the 50,000-row limit) paced over ~600 ms total using the exact second-series `RowsOrTime(50_000, 250ms)` consumer loop (2 runs: 1 row path, 1 batch path).
   - **Must show:** At least 2 commits triggered by `time_limit` on each run, and all 1,000 rows arrive accurately. This proves the 250 ms trigger actually fires even if full-speed runs on fast hardware finish each 50,000-row batch in under 250 ms.
4. **Control D — Positive / Verifier-sensitivity control (corruption detection):**
   - On a freshly written and verified 1,000-row DB, apply 4 separate deliberate mutations: (1) delete 1 row, (2) set 1 non-null `score` to `NULL`, (3) alter 1 character in 1 `trace_id`, (4) flip 1 byte in 1 `payload_tag`.
   - **Must show:** The verifier rejects all 4 mutated databases with an error, proving the integrity check cannot silently pass on lost or altered data.

### 8. Data-Arrival Verification

After stopping the clock on every measurement, the writer connection is closed and the on-disk `.duckdb` file is reopened:

- **Every run:** SQL query checks exact `COUNT(*) == 100_000`, `COUNT(DISTINCT event_id) == 100_000`, `MIN/MAX/SUM(event_id)`, exact `SUM(user_id)`, exact `SUM(CAST(ROUND(latency_ms * 100.0) AS BIGINT))`, `COUNT(score) == 90_000`, `SUM(CAST(ROUND(score * 1000.0) AS BIGINT))`, `is_error` true count, `SUM(status_code)`, `COUNT(DISTINCT service) == 8` and byte-length sum `1_200_000`, `COUNT(DISTINCT endpoint) == 8` and byte-length sum `2_800_000`, `COUNT(trace_id) == 80_000`, `COUNT(DISTINCT trace_id) == 80_000`, `MIN/MAX(octet_length(trace_id)) == 32`, `MIN/MAX(octet_length(payload_tag)) == 24`, plus an order-independent 64-bit full-row fingerprint `BIT_XOR(CAST(hash(event_id, user_id, latency_ms, score, is_error, status_code, service, endpoint, trace_id, payload_tag) AS UBIGINT))` verified identical across all runs.
- **Full row-by-row check:** On the first measured round of each cell in each series (8 full 100,000-row scans), every row is read back via `SELECT ... FROM events_telemetry` and compared column-by-column, bit-for-bit against the pre-generated source dataset indexed by `event_id`.

### 9. Doubt Checks / Sensitivity Analyses (Linux)

To check for confounders that could distort the conclusion:

1. **Wire + channel ceiling (decode-only diagnostic):** Run 4 producers -> channel -> consumer that validates (`rkyv`) or deserializes (`postcard`) and validates the envelope without touching DuckDB or Arrow, to measure how much of total wall time is producer/channel/wire overhead vs. DuckDB ingestion.
2. **Borrowed vs. owned `postcard` deserialization:** Compare owned `WireMessage` vs. zero-copy borrowed `WireMessageBorrow<'a>` (`#[serde(borrow)]` `&str` + `&[u8]`) on both row and batch paths (4 rounds, main series) to test whether per-row heap allocation in `postcard` changes the batch-to-row ratio.
3. **Arrow builder pre-allocation vs. default capacity:** Compare pre-sized builders vs. `Builder::new()` (4 rounds, main series) to verify whether builder pre-allocation accounts for any observed difference.
4. **Appender reuse vs. per-transaction Appender:** Test whether DuckDB `1.20001.0` supports reusing a single `Appender` across `COMMIT` / `BEGIN TRANSACTION` boundaries and, if so, compare against per-transaction `tx.appender(...)` (4 rounds, main series).
5. **Warmup / order inspection:** Log warmup rounds explicitly and inspect round-by-round drift across rounds to check for cold-start or thermal effects.

### 10. Logging Script and Deliverables

- One script `k03/run.sh` (portable across Linux and macOS Apple Silicon) prints the required header (command, commit, date/time, OS/kernel, CPU model, cores, memory, load average, `rustc --version`), builds (`cargo build --release --locked`), runs the `k03` binary, and prints the footer (exit code, end time, load average). When passed `--log <path>`, it tees the complete unedited output to `<path>`.
- `MAC.md` lists the single command `./k03/run.sh`.
- `logs/k03/` stores the complete, unedited raw logs from all Linux runs.
- `RESULTS.md` reports answers, tables with exact log file and line citations, control results, doubt/sensitivity findings, choices left open, any changes after seeing data, and what was not done (e.g., Mac hardware execution left to the coordinator).
