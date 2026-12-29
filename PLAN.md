# Experiment Plan

This plan covers cards `k02`, `k07`, and `k08` before any experiment is compiled or executed.
Every run will be executed one at a time via `./scripts/run_logged.sh` with raw output saved under `logs/<card>/`.
All Rust crates use `rustc 1.99.1` (from `rust-toolchain.toml`), isolated `[workspace]` tables per card directory, exact dependency versions from each card, and committed lockfiles.

---

## Card `k02`: A supervised chain of actors when the middle one panics

### Crate & Build Configuration
- Directory: `k02/` with its own `[workspace]`.
- Dependencies: `kameo = "=0.22.2"`, `tokio = { version = "=1.54.2", features = ["rt", "rt-multi-thread", "macros", "sync", "time"] }`.
- Build: debug build (`cargo build`), `[profile.dev] panic = "unwind"`.
- Supervision: `kameo`'s built-in supervision on a `Supervisor` actor with `SupervisionStrategy::RestForOne`.
- Children spawned in `Supervisor::on_start` in strict order: `Connection`, then `Session`, then `Worker`, using `Spawn::supervise` / `Spawn::supervise_with` with default bounded mailbox (capacity 64) and `.restart_limit(100_000, Duration::from_secs(3600))` so the restart limit is never reached.
- Open choice recorded:
  - Restart policy (`Permanent` or `Transient`) is applied uniformly to all three children (`Connection`, `Session`, `Worker`).
  - Each actor has an `Arc<AtomicUsize>` generation counter incremented at the start of `on_start`, and publishes `(generation, actor_ref)` to a shared `tokio::sync::watch` channel so the harness can probe whichever `ActorRef` belongs to the newest generation (while also probing the original `Connection` and `Supervisor` refs).
  - Each execution in Parts A and B runs inside its own fresh Tokio runtime (`Builder::new_current_thread()` or `Builder::new_multi_thread().worker_threads(2)`), shut down with `shutdown_background()` on timeout so stuck tasks from one trial cannot contaminate the next.
  - A probe of `Connection` or `Supervisor` is an `ask(Ping)` with a 200 ms timeout after the trial's recovery check completes (or times out).

### Experimental Design

#### Part A: Worker busy with Session (no timeout on `ask`)
- Combinations (4): `{Permanent, Transient} × {current_thread, multi_thread(2)}`.
- Repetitions:
  - **30 executions** per combination with a **600 ms** watch window (120 executions total).
  - **1 execution** per combination with a **60 s** watch window (4 long executions total).
- Per-execution protocol:
  1. Spawn `Supervisor` (spawning `Connection` gen 1, `Session` gen 1, `Worker` gen 1). Confirm all three answer `Ping` with gen 1.
  2. Send `SessionMsg::Hold` to `Session` gen 1 and await an acknowledgment proving `Session` is inside its `Hold` handler (with `Session` mailbox queued count == 0).
  3. Send `SessionMsg::Panic` via `tell` to `Session` gen 1. Verify `Session` mailbox queued count (`max_capacity - capacity`) == 1.
  4. Record `t_ask_sent = Instant::now()`. Send `WorkerMsg::AskSession { session: session_gen1_ref, reply_timeout: None }` via `tell` to `Worker` gen 1.
  5. Await acknowledgment that `Worker` entered its handler AND poll until `Session` mailbox queued count == 2 (`max_capacity - capacity == 2`). This proves `Worker` is inside its handler awaiting the reply to an `ask` sitting in `Session`'s mailbox behind the `Panic` message.
  6. Record `t_release = Instant::now()` and release `Session` from `Hold`.
  7. Watch for the window (600 ms or 60 s from `t_release`) until BOTH:
     - `Session` reaches `gen >= 2` and answers `Ping` as a new generation, AND
     - `Worker` reaches `gen >= 2` and answers `Ping` as a new generation.
  8. Record `t_both_answered` (elapsed from `t_ask_sent` and from `t_release`), each actor's final generation, whether `Worker`'s `ask` returned or stayed pending, and whether `Connection` (with its generation) and `Supervisor` answer `Ping`.

#### Part B: Worker busy with Session (`reply_timeout(250 ms)`)
- Combinations (4): `{Permanent, Transient} × {current_thread, multi_thread(2)}`.
- Repetitions: **30 executions** per combination (120 executions total).
- Protocol: identical to Part A, except `Worker` sends `session_ref.ask(SessionMsg::Echo).reply_timeout(Duration::from_millis(250)).send().await`.
- Watch window: **5 s** from `t_ask_sent`.
- Setup-fault guard:
  - `Session`'s `Panic` handler sets `session_entered_panic: AtomicBool` and records `t_panic` immediately before `panic!()`.
  - Right after `Worker`'s `ask(...).reply_timeout(250ms).send().await` returns, `Worker` reads `session_entered_panic`. If `ask` returned before `session_entered_panic` was set (or `t_panic - t_ask_sent >= 250 ms`), the execution is classified as a **setup fault** and excluded from valid trials (while still reported in logs and `RESULTS.md`).

#### Part C: Worker idle
- Combinations (2): `current_thread` and `multi_thread(2)`, policy `Permanent`.
- Repetitions: **30 runs** per runtime × **40 panics** per run (1,200 panics per runtime; 2,400 total).
- Protocol:
  1. Start `Supervisor` with `Connection`, `Session`, `Worker` (gen 1).
  2. Share a single `start_seq: Arc<AtomicUsize>` across `Session` and `Worker`. As the first operation in `on_start` (paired with incrementing that actor's own generation counter), record `(generation, start_seq.fetch_add(1, Ordering::SeqCst))`.
  3. For each panic `p` in `1..=40` (`target_gen = p + 1`):
     - Confirm `Worker` mailbox queued count == 0 (idle).
     - Send `SessionMsg::Panic` to current `Session` ref.
     - Wait until both `Session` and `Worker` reach `target_gen` and answer `Ping` with `target_gen`.
     - Compare `worker_seq[target_gen] < session_seq[target_gen]` to determine whether `Worker::on_start` was entered before `Session::on_start`.
  4. At the end of each 40-panic run, check `Connection`'s generation (`connection_gen - 1` = restarts of `Connection`) and confirm `Connection` and `Supervisor` still answer `Ping`.

### Decision Criteria (What Answers the Question Each Way)
- **Part A:**
  - If all (or most) executions recover both `Session` and `Worker` as new generations within 600 ms / 60 s, then `Worker` awaiting an `ask` to `Session` does not prevent `RestForOne` recovery.
  - If executions fail to recover within 600 ms AND still fail within 60 s (e.g., `Worker` or both remain at gen 1, and/or `Supervisor` becomes unresponsive), then the busy `Worker` stalls/deadlocks `RestForOne` recovery. Differences between `Permanent` vs `Transient` or `current_thread` vs `multi_thread(2)` identify policy or scheduler dependence.
- **Part B:**
  - Comparing recovery rate and timing against Part A shows whether `reply_timeout(250 ms)` unblocks recovery (e.g., recovering shortly after ~250 ms from `t_ask_sent`) or fails to restore both actors (for instance, if `Transient` treats a supervisor-initiated stop differently from `Permanent`).
- **Part C:**
  - `worker_first == 0` across all 1,200 panics per runtime indicates strictly ordered `Session`-before-`Worker` startup; `worker_first > 0` indicates concurrent or reversed startup ordering. `connection_restarts == 0` confirms `RestForOne` leaves `Connection` running untouched; `> 0` would indicate unexpected restart of an older sibling.

### Controls
1. **No-panic control (effect absent):** Run Part A's exact `Hold` -> queue `NoOp` (instead of `Panic`) -> `Worker` `ask` to `Session` -> release sequence (5 repetitions per runtime). Must show: 5/5 `Worker` `ask` returns `Ok`, all three children remain at gen 1 (0 restarts), `Supervisor` answers.
2. **Guaranteed-hang control (effect present):** `Worker` awaits `std::future::pending::<()>()` inside its handler while `Session` panics, observed with Part A's exact 600 ms watchdog (5 repetitions per runtime). Must show: 0/5 recover both actors within 600 ms, proving the probe cannot falsely report recovery.
3. **Part B timeout & setup-fault controls:**
   - (a) `Session` sleeps 350 ms (no panic) while `Worker` sends `ask` with `reply_timeout(250 ms)` (3 repetitions). Must show: `ask` returns timeout error around ~250 ms.
   - (b) Deliberately delay releasing `Session` by 350 ms (> 250 ms) before `Session` panics (3 repetitions). Must show: 3/3 flagged as setup faults by the detector.
4. **Part C `on_start` ordering detector controls:** Two deterministic 10-trial checks using the identical `AtomicUsize` sequence recorder where (a) `Worker` waits on a oneshot fired by `Session` -> must record 0/10 Worker-first; (b) `Session` waits on a oneshot fired by `Worker` -> must record 10/10 Worker-first.

---

## Card `k07`: Alignment of Arrow data written by JavaScript, and a Node binding's lints

### Crate & Tooling Layout
- `k07/js/`: Node.js generator with `apache-arrow` exact `21.2.0` (`package.json` + `package-lock.json`).
- `k07/fixtures/`: Committed Arrow IPC stream files (`.arrow`) for all 27 decimal tables + 1 non-decimal table, plus `sha256sums.txt`. `k07/run.sh` regenerates streams with Node into a temporary directory, verifies SHA-256 hashes match `k07/fixtures/sha256sums.txt`, and feeds them to the Rust decoder.
- `k07/`: Rust crate (`[workspace]`) pinned to `arrow-ipc = "=60.2.0"`, `arrow-array = "=60.2.0"`, `arrow-buffer = "=60.2.0"`, `arrow-data = "=60.2.0"`, `arrow-schema = "=60.2.0"`.
- `k07/napi-probe/`: Separate Rust crate (`[workspace]`) pinned to `napi = { version = "=3.17.0", default-features = false, features = ["napi8"] }`, `napi-derive = "=3.8.0"`.

### Experimental Design

#### Data Generation (`k07/js/generate.mjs`)
- 27 decimal tables: row counts `n ∈ {1, 2, 3, 4, 5, 7, 9, 16, 17}` × 3 shapes:
  - Decimal column: `makeBuilder({ type: new Decimal(2, 20, 128), nullValues: [null] })`. For row `i` (`0..n-1`): append `null` when `(i + 1) % 4 === 0`, else `new Uint32Array([100 * i + 25, 0, 0, 0])`.
  - Shape 1: `[dec]`
  - Shape 2: `[i32, dec]` where `i32` is `makeBuilder({ type: new Int32(), nullValues: [null] })` with values `0..n-1` (no nulls).
  - Shape 3: `[utf8, dec]` where `utf8` is `makeBuilder({ type: new Utf8(), nullValues: [null] })` with values `"row-0".. "row-{n-1}"` (no nulls).
  - Each table built via `new Table({...})` from `.finish().toVector()` vectors (asserting `table.batches.length === 1`), serialized with `tableToIPC(table, 'stream')`.
- Extra non-decimal table (`no_decimal`): 6 rows of `Utf8`, `Float64`, and `Int32` (open choice: `utf8 = ["a", null, "cc", "ddd", null, "fffff"]`, `f64 = [1.5, 2.5, null, 4.5, 5.5, null]`, `i32 = [10, 20, 30, null, 50, 60]`), each built with `makeBuilder({ type: ..., nullValues: [null] })`, serialized with `tableToIPC(table, 'stream')`.

#### Parts A & B: Zero-Copy Alignment Decoding
- Start addresses tested for all 28 tables:
  - Part A: `addr % 64 == 0`
  - Part B: `addr % 64 == 8` and `addr % 64 == 1`
- Buffer placement: allocate `Vec<u8>` of length `stream.len() + 128`, compute `pad = (64 - (ptr % 64)) % 64`, copy bytes to `start = pad + target_mod_64`, wrap with `Buffer::from_vec(vec)` (asserting unchanged base pointer), and slice `.slice_with_length(start, stream.len())` (asserting `buf.as_ptr() as usize % 64 == target_mod_64`).
- Decode with `arrow_ipc::reader::StreamDecoder::new().with_require_alignment(true)`.
- Repetitions: **3 passes** over all 28 tables × 3 alignments (84 decodes per pass = 252 decodes total) with fresh heap allocations each pass to confirm results depend only on `addr % 64` and not accidental allocation addresses.
- Zero-copy check for every accepted table: recursively inspect every `ArrayData` buffer (null buffer and data/offset buffers) of every column in the decoded `RecordBatch`, verifying whether every buffer's memory range `[buf_ptr, buf_ptr + buf_len]` lies inside `[orig_start, orig_end]`. Also check decoded row count and values against expected values.
- Source audit (performed after `PLAN.md` is pushed): locate the exact file and line numbers in the pinned `arrow-*` `60.2.0` crate sources where the alignment check is performed and what alignment value it checks against.

#### Part C: `napi-rs` and `unsafe_code` Lint Levels
- Minimal crate `k07/napi-probe` containing one trivial `#[napi] pub fn add(a: i32, b: i32) -> i32 { a + b }` with no user-written `unsafe`.
- Run `cargo check` with:
  1. `#![forbid(unsafe_code)]` (via `cfg` feature `lint_forbid`, and cross-checked with `RUSTFLAGS="-F unsafe-code"`).
  2. `#![deny(unsafe_code)]` (via `cfg` feature `lint_deny`, and cross-checked with `RUSTFLAGS="-D unsafe-code"`).
- Record compile pass/fail, exact error count, and verbatim first compiler errors if compilation fails.

### Decision Criteria
- **Parts A & B:** Exact accepted/rejected counts per start address (`0`, `8`, `1` mod 64) and per shape (`Shape 1`, `Shape 2`, `Shape 3`, `no_decimal`), list of every rejected table with its exact error string, whether all buffers of accepted tables lie inside the original allocation, and exact source location/criterion of the check in `arrow-*` `60.2.0`.
- **Part C:** Compiles cleanly (exit 0, 0 errors) vs fails to compile (exit non-zero, error count, quoted errors) at `forbid` and at `deny`.

### Controls
1. **Parts A & B must-accept control (effect absent):** An IPC stream written by `arrow-rs` (`StreamWriter::try_new_with_options` with `IpcWriteOptions::try_new(64, false, MetadataVersion::V5)`) containing `Int32` + `Decimal128(20, 2)` (9 rows), placed at `addr % 64 == 0` and decoded with `with_require_alignment(true)`. Must be accepted and all buffers must lie inside the original allocation.
2. **Parts A & B must-reject control (effect present):** The same `arrow-rs` stream placed at `addr % 64 == 1` and decoded with `with_require_alignment(true)`. Must be rejected with an alignment error.
3. **Zero-copy detector control:** The same `arrow-rs` stream placed at `addr % 64 == 1` and decoded with `with_require_alignment(false)`. Must be accepted, and the buffer-range check must report buffers lying OUTSIDE the original allocation (proving our zero-copy detector catches copies).
4. **Part C lint controls** (in a standalone control crate without `napi`):
   - (a) Clean safe function: must compile with 0 errors under both `#![forbid(unsafe_code)]` and `#![deny(unsafe_code)]`.
   - (b) Bare `unsafe {}` block: must fail under both `#![forbid(unsafe_code)]` and `#![deny(unsafe_code)]`.
   - (c) `#[allow(unsafe_code)] unsafe {}`: must fail under `#![forbid(unsafe_code)]` and compile under `#![deny(unsafe_code)]`, proving the test harness distinguishes `forbid` from `deny`.

---

## Card `k08`: What survives when an actor is restarted

### Crate & Build Configuration
- Directory: `k08/` with its own `[workspace]`.
- Dependencies: `tokio = { version = "=1.54.2", features = ["rt", "rt-multi-thread", "macros", "sync", "time"] }`, `kameo = "=0.22.2"`, `ractor = "=0.16.6"`.
- Build: debug build (`cargo build`), `[profile.dev] panic = "unwind"`.
- Open choices recorded:
  - Waiting message set: **6 messages** per trial — 3 expecting a reply (`Ask(1), Ask(3), Ask(5)`) and 3 fire-and-forget (`Tell(2), Tell(4), Tell(6)`), interleaved in order `[Ask(1), Tell(2), Ask(3), Tell(4), Ask(5), Tell(6)]`.
  - Multi-thread runtime worker count: `worker_threads(2)` for all multi-thread cases.
  - State reset probe: each actor holds a mutable field `state_val: u64` initialized to `0`, mutated to `42` via a confirmed request before holding/panicking, and read after restart via `GetState`.
  - Plain Tokio panic limit: `N = 3` (restarts after panics 1, 2, 3; stops for good on panic 4).
  - `ractor` latency repetitions: **120** single crashes (exceeds minimum 100) on a current-thread runtime.

### Experimental Design

#### Accounting & Pre-Panic Handle Check (Shared Across K1, K2, R, T)
- Every actor records `(msg_id, instance_gen)` in a shared log whenever a waiting message is handled.
- For each of the 6 queued messages, classify its outcome into mutually exclusive buckets (verifying `old + new + sender_error + vanished == 6`):
  - `handled_by_old`: handled by `gen == 1`
  - `handled_by_new`: handled by `gen >= 2`
  - `sender_error`: sender observed an error (`ask`/`call` reply error or `tell`/`cast`/`send` error) and message was not handled
  - `vanished`: send returned `Ok`, no error returned to sender, and message was never handled by any instance (verified after the new instance has answered a subsequent fence request, or after a quiet drain window if no new instance started)
- Pre-panic handle check: retain the pre-panic handle (`ActorRef` / `mpsc::Sender`) and, after confirming gen 2 is running (if restarted), send one reply-expecting message and one non-reply message through the pre-panic handle; record whether each reaches gen 2, returns an error, or vanishes, and verify the recovery mechanism (new handle / registry lookup / same handle).

#### Part K: `kameo` `=0.22.2` (`RestForOne` on `[Session, Worker]`)
- Policies: `Permanent` and `Transient` (applied to both `Session` and `Worker`; restart limit 100,000 / 3600 s).
- Repetitions: **50 trials** per case × 6 cases (`K1`, `K2 before`, `K2 after` × `{Permanent, Transient}`) = 300 trials on `multi_thread(2)`.
- **K1 (messages waiting in `Session`):**
  1. Mutate `Session` state to `42`; save `old_session_ref`.
  2. Hold `Session` in `Hold` (wait for entry, confirm `queued == 0`).
  3. Enqueue `Panic`, then enqueue the 6 waiting messages (`Ask`s spawned in tasks, `Tell`s sent). Confirm `old_session_ref.mailbox_sender().max_capacity() - capacity() == 7`.
  4. Release `Session`. Wait for `Session` gen 2 (up to 2 s), send fence `Ping` to gen 2, collect all 6 outcomes, check `GetState`, test `old_session_ref`.
- **K2 before (messages queued in `Worker` before `Session` panics):**
  1. Mutate `Worker` state to `42`; save `old_worker_ref`.
  2. Hold `Worker` in `Hold` (wait for entry, confirm `queued == 0`).
  3. Enqueue the 6 waiting messages to `Worker`. Confirm `old_worker_ref.mailbox_sender().max_capacity() - capacity() == 6` BEFORE triggering `Session` to panic.
  4. Trigger `Session` to panic.
  5. Wait until `Session` has panicked (`session_panicked` atomic set and `old_session_ref.wait_for_shutdown().await` completed) AND `old_worker_ref.mailbox_sender().max_capacity() - capacity() == 7`.
     - **Signal-arrival proof:** `Worker` is blocked inside `Hold` so it cannot dequeue, no other messages are sent to `Worker`, and `kameo`'s bounded mailbox `MailboxSender::capacity()` decrements by 1 when `Signal::SupervisorRestart` enters `Worker`'s `mpsc` channel. (Timeout 2 s if signal never arrives, logged explicitly.)
  6. Release `Worker`. Wait for `Worker` gen 2 (or `old_worker_ref.wait_for_shutdown()` + 200 ms observation if no restart occurs under a policy), collect all 6 outcomes, check `GetState`, test `old_worker_ref`.
- **K2 after (messages queued in `Worker` after `Session` panics and restart signal arrives):**
  1. Mutate `Worker` state to `42`; save `old_worker_ref`.
  2. Hold `Worker` in `Hold` (wait for entry, confirm `queued == 0`).
  3. Trigger `Session` to panic.
  4. Wait until `Session` has panicked (`session_panicked` set + `old_session_ref.wait_for_shutdown().await`) AND `old_worker_ref.mailbox_sender().max_capacity() - capacity() == 1` (proving `Signal::SupervisorRestart` is in `Worker`'s mailbox).
  5. Now send the 6 messages to `old_worker_ref`. Track how many enter the mailbox (raising `queued` from 1 toward 7) vs fail immediately on send. Wait until all 6 have either entered the mailbox or failed immediately.
  6. Release `Worker`. Wait for `Worker` gen 2 (or shutdown + observation window), collect all 6 outcomes, check `GetState`, test `old_worker_ref`.

#### Part R: `ractor` `=0.16.6`
- Supervisor spawns Worker under a registered name (`Actor::spawn_linked(Some(name), ...)`), and in `handle_supervisor_evt` on `SupervisionEvent::ActorFailed`, spawns a replacement under the same registered name.
- **Mailbox / handle / state:** **50 trials** on `multi_thread(2)`:
  1. Mutate Worker state to `42`; save `old_worker_ref`.
  2. Hold Worker in `Hold` (wait for entry).
  3. Send `Panic`, then the 6 messages (3 `call`s + 3 `cast`s; confirm all 6 `send_message` calls have completed before releasing `Hold`).
  4. Release Worker. Wait for gen 2 startup + `registry::where_is(&name)` yielding the new `ActorCell` (new `ActorId`) + fence `Ping`.
  5. Collect all 6 outcomes, check `GetState`, test `old_worker_ref` (`call` and `cast`), and verify `registry::where_is(&name)` reaches gen 2.
- **Restart latency:** **120 sequential single crashes** on a `current_thread` runtime (nothing queued behind `Panic`):
  1. Record `old_id = current_ref.get_id()`, `expected_gen = current_gen + 1`.
  2. Record `t0 = Instant::now()`, send `Panic` via `cast`.
  3. Yield-poll (`tokio::task::yield_now().await`, no sleep) `ractor::registry::where_is(&name)` until a cell with `id != old_id` appears, then send `call(Ping)` to it and verify reply == `expected_gen`; record `t1 = Instant::now()`.
  4. Report min, median, 95th percentile, and max in µs across all 120 crashes (plus a separate cross-check timing via direct supervisor-notified `Notify` to quantify any yield-poll overhead).

#### Part T: Plain Tokio (`mpsc::Receiver` owned by supervisor, `catch_unwind`, `N = 3`)
- Supervisor task owns bounded `mpsc::Receiver` (cap 64) and runs a worker loop inside a custom `CatchUnwind` future wrapper (`std::panic::catch_unwind` around `Future::poll`). On panic, increments `panic_count`; if `panic_count <= 3`, constructs fresh worker state (`state_val = 0`, `gen += 1`) and resumes reading the same `rx`; if `panic_count > 3`, drops `rx` and exits.
- **Mailbox / handle / state (1st panic):** **50 trials** on `multi_thread(2)`: hold, queue `Panic` + 6 messages (`capacity` drops by 7), release, verify gen 2, collect all 6 outcomes, check `GetState`, test `old_tx` (ask + tell).
- **N-th (3rd) and (N+1)-th (4th) panic behavior:** **50 trials** on `multi_thread(2)`: drive panics 1 and 2, then run the 6-queued-message protocol on panic 3 (`N`) and again on panic 4 (`N + 1`), reporting message outcomes, receiver survival vs closure, and `old_tx` behavior at both panics.

### Decision Criteria
- For each of K1, K2 before, K2 after (per policy), R, and T: exact per-trial counts of `(old, new, sender_error, vanished)` across all 50 trials; whether pre-panic handles reach the new instance for reply and non-reply messages (and what the caller must do otherwise); whether state resets (`0`) or persists (`42`).
- For R: restart latency distribution (median, p95, max in µs) over 120 crashes.
- For T: exact behavior at panic `N = 3` (restarts, drains waiting messages) vs panic `N + 1 = 4` (stops for good, drops receiver, waiting asks error, waiting tells vanish, further sends error).

### Controls
1. **No-panic control (effect absent)** for each of K, R, and T (10 trials each): same Hold + `NoOp` (instead of `Panic`) + 6 queued messages. Must show: 6/6 handled by gen 1, 0 by gen 2, 0 errors, 0 vanished, state stays `42`.
2. **Receiver-drop / vanished-message control (effect present):** Enqueue 3 asks + 3 tells into a held bounded `mpsc` channel, then drop the receiver without handling them (10 trials). Must show: 0 handled, 3 asks report `sender_error`, 3 tells report `vanished`, confirming the accounting logic accurately separates sender-notified errors from silent message loss.
3. **K2 mailbox-capacity signal detector control (10 trials):** Hold `Worker` (`queued == 0`) without panicking `Session` and wait 50 ms -> `queued` must remain `0`; send 1 message -> `queued` must become `1`.
4. **R latency timer control (20 trials):** Measure a 5 ms `tokio::time::sleep` and a 0-work baseline with the exact same `Instant::now()` / percentile routine -> must report median ≥ 5000 µs for the sleep and < 100 µs for the baseline.

---

## Doubt & Validation Checks (Cross-Card)
- Never run unrelated work concurrently while any timing measurement executes.
- Commit and push `PLAN.md` before building or running any experiment.
- Inspect any unexpected or anomalous trial (e.g., partial restarts, outliers, unexpected `Transient` behavior, unexpected `arrow-ipc` rejections) and run targeted follow-up checks if needed, logging every run and documenting any plan additions under "Changes after seeing data" in `RESULTS.md`.
- Keep all code portable to macOS (Apple silicon), verify zero external tools beyond Rust + Node (for `k07`), and provide self-cleaning `./k02/run.sh`, `./k07/run.sh`, and `./k08/run.sh` commands in `MAC.md`.
