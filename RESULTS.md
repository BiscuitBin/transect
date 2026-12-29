# Experimental Results

All measurements below were run on remote Linux (`Linux devbox 6.18.65 x86_64`, Ubuntu 24.04.5 LTS, Intel Xeon @ 2.30 GHz, 4 cores, 15.64 GiB RAM) with `rustc 1.99.1 (58cf8f9c3 2026-10-13)` and Node `v22.23.5`. Every run was recorded unedited via `./scripts/run_logged.sh` under `logs/`. Every number below cites its exact log file and line.

---

## Card `k02`: A supervised chain of actors when the middle one panics

### Answers

- **Part A (Worker busy awaiting `ask` to Session, no timeout):** Under `kameo` `=0.22.2` `RestForOne`, the supervision tree deadlocks its restart of `Session` and `Worker` in **0/30** (600 ms window) and **0/1** (60 s window) executions across all four combinations of `{Permanent, Transient} × {current_thread, multi_thread(2)}`. Neither `Session` nor `Worker` reaches generation 2 (`gens=(1, 1, 1)`), `Worker`'s `ask` remains pending, while `Connection` (generation 1) and the `Supervisor` continue answering normally.
- **Part B (Same, with `reply_timeout(250 ms)`):** Once `Worker`'s `ask` times out at ~251 ms (`Err("Timeout")`), `Worker` exits its handler and the `RestForOne` restart immediately completes: **30/30** valid executions (0 setup faults) recover both `Session` and `Worker` as generation 2 in every combination, with median recovery time **252.1–252.6 ms** from sending `ask` (and from releasing `Session`), while `Connection` stays at generation 1 and both `Connection` and `Supervisor` keep answering.
- **Part C (Worker idle, `Permanent`, 30 runs × 40 panics per runtime):** `Session` and `Worker` both restart cleanly on every panic and `Connection` never restarts (`0` restarts across all 2,400 panics), but `Session` and `Worker` are not started strictly in child-spec order: `Worker::on_start` was entered before `Session::on_start` in **528/1200** panics (44.00%, per-run median 17.0) on `current_thread` and **673/1200** panics (56.08%, per-run median 23.0) on `multi_thread(2)`.

### Numbers and Log Lines

#### Part A (600 ms window, 30 executions per combination; 60 s window, 1 execution per combination)

| Combination | Window | Both answered (gen ≥ 2) | `Session` gen ≥ 2 | `Worker` gen ≥ 2 | Time from `ask` / release (ms) | `Connection` answered (gen 1) | `Supervisor` answered | Log line |
|---|---|---:|---:|---:|---|---:|---:|---|
| Permanent / `current_thread` | 600 ms | 0/30 | 0/30 | 0/30 | N/A | 30/30 (30/30) | 30/30 | `logs/k02/02-part-a-short.log:46` |
| Permanent / `multi_thread_2` | 600 ms | 0/30 | 0/30 | 0/30 | N/A | 30/30 (30/30) | 30/30 | `logs/k02/02-part-a-short.log:78` |
| Transient / `current_thread` | 600 ms | 0/30 | 0/30 | 0/30 | N/A | 30/30 (30/30) | 30/30 | `logs/k02/02-part-a-short.log:110` |
| Transient / `multi_thread_2` | 600 ms | 0/30 | 0/30 | 0/30 | N/A | 30/30 (30/30) | 30/30 | `logs/k02/02-part-a-short.log:142` |
| Permanent / `current_thread` | 60 s | 0/1 | 0/1 | 0/1 | N/A | 1/1 (`Ok(gen=1)`) | 1/1 (`Ok(1)`) | `logs/k02/03-part-a-long.log:15` |
| Permanent / `multi_thread_2` | 60 s | 0/1 | 0/1 | 0/1 | N/A | 1/1 (`Ok(gen=1)`) | 1/1 (`Ok(1)`) | `logs/k02/03-part-a-long.log:16` |
| Transient / `current_thread` | 60 s | 0/1 | 0/1 | 0/1 | N/A | 1/1 (`Ok(gen=1)`) | 1/1 (`Ok(1)`) | `logs/k02/03-part-a-long.log:17` |
| Transient / `multi_thread_2` | 60 s | 0/1 | 0/1 | 0/1 | N/A | 1/1 (`Ok(gen=1)`) | 1/1 (`Ok(1)`) | `logs/k02/03-part-a-long.log:18` |

#### Part B (`reply_timeout(250 ms)`, 5 s window from `ask`, 30 executions per combination)

| Combination | Valid / Setup faults | Both answered (gen ≥ 2) | `ask` to panic (min / med / max ms) | `ask` to both answered (min / med / max ms) | release to both answered (min / med / max ms) | `Connection` answered (gen 1) | `Supervisor` answered | Log line |
|---|---:|---:|---|---|---|---:|---:|---|
| Permanent / `current_thread` | 30/30 (0) | 30/30 | 0.038 / 0.042 / 0.105 | 251.126 / 252.219 / 252.841 | 251.108 / 252.200 / 252.824 | 30/30 (30/30) | 30/30 | `logs/k02/04-part-b.log:46` |
| Permanent / `multi_thread_2` | 30/30 (0) | 30/30 | 0.053 / 0.071 / 0.255 | 251.535 / 252.460 / 253.281 | 251.446 / 252.409 / 253.170 | 30/30 (30/30) | 30/30 | `logs/k02/04-part-b.log:78` |
| Transient / `current_thread` | 30/30 (0) | 30/30 | 0.038 / 0.040 / 0.132 | 251.095 / 252.142 / 252.698 | 251.077 / 252.121 / 252.680 | 30/30 (30/30) | 30/30 | `logs/k02/04-part-b.log:110` |
| Transient / `multi_thread_2` | 30/30 (0) | 30/30 | 0.053 / 0.118 / 0.355 | 251.235 / 252.642 / 254.172 | 251.174 / 252.581 / 254.078 | 30/30 (30/30) | 30/30 | `logs/k02/04-part-b.log:142` |

#### Part C (Worker idle, `Permanent`, 30 runs × 40 panics per runtime)

| Runtime | Runs × Panics | `Worker::on_start` first per run (min / med / max) | Pooled `Worker` first | `Connection` restarts | Log line |
|---|---:|---|---:|---:|---|
| `current_thread` | 30 × 40 | 13 / 17.0 / 25 | 528 / 1200 (44.00%) | 0 | `logs/k02/05-part-c.log:46` |
| `multi_thread_2` | 30 × 40 | 16 / 23.0 / 31 | 673 / 1200 (56.08%) | 0 | `logs/k02/05-part-c.log:78` |

### Controls (`logs/k02/01-controls.log`)

- **No-panic control (effect absent):** Passed **5/5** on `current_thread` (`logs/k02/01-controls.log:21`) and **5/5** on `multi_thread_2` (`logs/k02/01-controls.log:27`): `Worker`'s `ask` returned `Ok(1)`, all three children remained at generation 1, and `Connection` and `Supervisor` answered.
- **Guaranteed-hang control (effect present):** Detected non-recovery **5/5** on `current_thread` (`logs/k02/01-controls.log:34`) and **5/5** on `multi_thread_2` (`logs/k02/01-controls.log:40`), with `gens=(sess=1,work=1)` and `sup=Ok(1)`.
- **Part B `reply_timeout(250 ms)` control:** On a 350 ms sleeping `Session`, `ask` timed out with `Err("Timeout")` at `250.95 ms`, `250.81 ms`, and `250.76 ms` (`logs/k02/01-controls.log:42-44`).
- **Part B setup-fault detector control:** Adding a 350 ms delay before releasing `Session` triggered setup-fault detection **3/3** (`logs/k02/01-controls.log:49`).
- **Part C `on_start` ordering detector control:** Gating `Worker` behind `Session` recorded **0/10** Worker-first (`logs/k02/01-controls.log:51`); gating `Session` behind `Worker` recorded **10/10** Worker-first (`logs/k02/01-controls.log:52`).

### What Could Still Make This Wrong

- In Part A, the `60 s` check ran once per combination; in principle a timeout longer than 60 s could exist, though inspecting `kameo-0.22.2/src/supervision.rs:657-715` confirms a true wait cycle with no internal timeout (`Session`'s preserved `MailboxReceiver` holds `Worker`'s `ask` reply sender inside the supervisor's pending restart state while the supervisor waits for `Worker` to process `Signal::SupervisorRestart` before respawning `Session`).
- Part A logs did not print `ask_to_panic_ms` on each trial line (unlike Part B), though Part A and Part B execute the exact same `run_busy_trial` function where Part B logged `ask_to_panic_ms` of 0.038–0.355 ms across all 120 trials (`logs/k02/04-part-b.log:46,78,110,142`), and Control 1 confirmed the `Hold` release delivers the queued message behind it.
- Part C's `on_start` ordering percentages (44.00% vs 56.08%) depend on Tokio task scheduling and will vary quantitatively across machines and core counts (for example on Apple silicon macOS), though the qualitative observation—that `kameo` spawns restarted `RestForOne` children without awaiting `Session::on_start` before `Worker::on_start`—comes directly from `PreparedActor::spawn` in `new_factory`.

### Choices the Card Left Open

- Applied the restart policy (`Permanent` or `Transient`) uniformly to all three children (`Connection`, `Session`, `Worker`).
- Used `restart_limit(100_000, Duration::from_secs(3600))` and default bounded mailboxes (capacity 64).
- Ran each Part A/B trial in a fresh Tokio runtime (`shutdown_timeout(50 ms)` on teardown) and probed `Connection` and `Supervisor` with a 200 ms `ask(Ping)` timeout.
- Installed a filtered panic hook suppressing stderr output only for the exact intentional panic string `"k02 intentional session panic"`.

### Changes After Seeing Data

- None for `k02`.

### What Was Not Done

- Did not run on macOS (Apple silicon); `./k02/run.sh` is provided in `MAC.md` for the coordinator.

---

## Card `k07`: Alignment of Arrow data written by JavaScript, and a Node binding's lints

### Answers

- **Part A (`addr % 64 == 0`):** Of the 27 JS-written decimal tables, `StreamDecoder::with_require_alignment(true)` accepts **10/27** and rejects **17/27** (all 9 Shape 1 tables, 4/9 Shape 2, and 4/9 Shape 3), every rejection reporting `"Invalid argument error: Misaligned buffers[0] in array of type Decimal128(20, 2), offset from expected alignment of 16 by 8"`. The non-decimal table (`Utf8`, `Float64`, `Int32`) is **accepted (1/1)**, and all decoded buffers of all accepted tables lie inside the original allocation (zero-copy).
- **Part B (`addr % 64 == 8` and `addr % 64 == 1`):** At `addr % 64 == 8`, the accepted/rejected set of the 27 decimal tables flips to the exact complement—**17/27 accepted** (all 9 Shape 1, 4/9 Shape 2, 4/9 Shape 3) and **10/27 rejected** with the same 16-byte `Decimal128` alignment error, while the non-decimal table is again **accepted (1/1)** and all accepted buffers lie inside the original allocation. At `addr % 64 == 1`, **0/27** decimal tables and **0/1** non-decimal tables decode (**28/28 rejected** with alignment errors on `Decimal128` (16), `Int32` (4), or `Utf8` offsets (4)).
- **Part C (`napi =3.17.0` with `napi8`/default-features off, `napi-derive =3.8.0`):** With `unsafe_code` at **`forbid`**, the crate **does not compile**, failing with **3 errors** (all `error[E0453]: allow(unsafe_code) incompatible with previous forbid` on `#[napi]` originating in `$crate::__ctor_parse_impl`). With `unsafe_code` at **`deny`**, it **compiles cleanly with 0 errors** (tested both via `#![deny(unsafe_code)]` and via `cargo rustc --lib -- -D unsafe-code`).

### Numbers and Log Lines

#### Parts A & B (Primary run: `logs/k07/01-parts-ab.log`, verified identically across 3 heap-allocation passes and in `logs/k07/04-run-sh-verify.log`)

| Start address | `dec27` Accepted / Rejected | Shape 1 (`dec`) | Shape 2 (`i32, dec`) | Shape 3 (`utf8, dec`) | `no_decimal` (`utf8, f64, i32`) | Accepted buffers inside original memory | Log lines |
|---|---:|---:|---:|---:|---:|---:|---|
| `addr % 64 == 0` (Part A) | **10/27** / **17/27** | 0 acc / 9 rej | 5 acc / 4 rej | 5 acc / 4 rej | 1 acc / 0 rej | 11/11 (`true`) | `logs/k07/01-parts-ab.log:50-55` |
| `addr % 64 == 8` (Part B) | **17/27** / **10/27** | 9 acc / 0 rej | 4 acc / 5 rej | 4 acc / 5 rej | 1 acc / 0 rej | 18/18 (`true`) | `logs/k07/01-parts-ab.log:85-90` |
| `addr % 64 == 1` (Part B) | **0/27** / **27/27** | 0 acc / 9 rej | 0 acc / 9 rej | 0 acc / 9 rej | 0 acc / 1 rej | N/A (0 accepted) | `logs/k07/01-parts-ab.log:120-125` |

- **Rejected tables at `addr % 64 == 0`** (17 tables, all `"Invalid argument error: Misaligned buffers[0] in array of type Decimal128(20, 2), offset from expected alignment of 16 by 8"`, `logs/k07/01-parts-ab.log:22-48,55`):
  - Shape 1: `s1_rows01`, `s1_rows02`, `s1_rows03`, `s1_rows04`, `s1_rows05`, `s1_rows07`, `s1_rows09`, `s1_rows16`, `s1_rows17` (all 9)
  - Shape 2: `s2_rows03`, `s2_rows04`, `s2_rows07`, `s2_rows16` (4)
  - Shape 3: `s3_rows05`, `s3_rows07`, `s3_rows09`, `s3_rows17` (4)
- **Rejected tables at `addr % 64 == 8`** (10 tables, all `"Invalid argument error: Misaligned buffers[0] in array of type Decimal128(20, 2), offset from expected alignment of 16 by 8"`, `logs/k07/01-parts-ab.log:58-82,90`):
  - Shape 1: none (0)
  - Shape 2: `s2_rows01`, `s2_rows02`, `s2_rows05`, `s2_rows09`, `s2_rows17` (5)
  - Shape 3: `s3_rows01`, `s3_rows02`, `s3_rows03`, `s3_rows04`, `s3_rows16` (5)
- **Rejected tables at `addr % 64 == 1`** (all 28 tables, `logs/k07/01-parts-ab.log:92-119,125`):
  - Shape 1 (9): `"Invalid argument error: Misaligned buffers[0] in array of type Decimal128(20, 2), offset from expected alignment of 16 by 7"`
  - Shape 2 (9): `"Invalid argument error: Misaligned buffers[0] in array of type Int32, offset from expected alignment of 4 by 1"`
  - Shape 3 (9) and `no_decimal_rows06` (1): `"Invalid argument error: Misaligned buffers[0] in array of type Utf8, offset from expected alignment of 4 by 1"`
- **Committed streams and hashes:** All 28 `.arrow` streams and their SHA-256 checksums are committed under `k07/fixtures/` (`k07/fixtures/sha256sums.txt`), and regenerating them from a fresh `npm ci` matched 28/28 identically (`logs/k07/04-run-sh-verify.log:56`).

#### Where the Alignment Check Is Made in the Pinned Crates (`arrow-ipc 60.2.0` / `arrow-data 60.2.0`)

1. `arrow-ipc-60.2.0/src/reader/stream.rs:251`: `StreamDecoder::decode` forwards `.with_require_alignment(self.require_alignment)` to `RecordBatchDecoder`.
2. `arrow-ipc-60.2.0/src/reader.rs:291-298`: `RecordBatchDecoder::create_array_from_builder` sets `builder.align_buffers(!self.require_alignment)` (line 292) and calls `builder.build()?` (line 297).
3. `arrow-data-60.2.0/src/data.rs:2476-2482`: `ArrayDataBuilder::build` skips `data.align_buffers()` when `align_buffers` is `false` (i.e. `require_alignment == true`) and invokes `data.validate_data()?` (which calls `self.validate()?`).
4. `arrow-data-60.2.0/src/data.rs:983-1035` (`ArrayData::validate`): looks up `layout(&self.data_type)` (line 988) and for each `BufferSpec::FixedWidth { byte_width, alignment }` checks `let align_offset = buffer.as_ptr().align_offset(*alignment);` at **line 1027**, returning `ArrowError::InvalidArgumentError("Misaligned buffers[{i}] ...")` at **lines 1028-1034** whenever `align_offset != 0`.
5. **What it checks against (`arrow-data-60.2.0/src/data.rs:1991-2152`):** Rust's `std::mem::align_of::<T>()` for the element/offset type (`DataTypeLayout::new_fixed_width::<T>()` at lines 2104-2109 and `new_binary::<T>()` at lines 2138-2152):
   - `DataType::Decimal128(_, _)` (`data.rs:2031`): `mem::align_of::<i128>()` = **16 bytes**.
   - `DataType::Float64` (`data.rs:2017`): `mem::align_of::<f64>()` = **8 bytes**.
   - `DataType::Int32` (`data.rs:2009`) and `DataType::Utf8` offsets (`data.rs:2046,2144`): `mem::align_of::<i32>()` = **4 bytes** (`Utf8` value bytes are `BufferSpec::VariableWidth`, unchecked; null bitmaps are unchecked).
6. **Why JS streams fail selectively:** `apache-arrow` `21.2.0` pads Flatbuffer headers (`src/ipc/writer.ts:222`, `alignment = 8`) and body buffers (`src/ipc/writer.ts:368-370`, `((size + 7) & ~7) - size`) to **8-byte** boundaries rather than 16 or 64. Thus every buffer offset is a multiple of 8 (always sufficient for `Int32`/`Utf8`/`Float64` at `addr % 64 ∈ {0, 8}`), while `Decimal128` buffers land at `0 mod 16` or `8 mod 16` depending on preceding header and column buffer lengths.

#### Part C (`napi =3.17.0` + `napi-derive =3.8.0`)

| Case | Lint level | Compiles | Compiler error count | Log line |
|---|---|---|---:|---|
| `napi_attr_forbid` (`#![forbid(unsafe_code)]`) | `forbid` | **No** (`exit_code=101`) | **3** | `logs/k07/02-part-c.log:170-183` |
| `napi_attr_deny` (`#![deny(unsafe_code)]`) | `deny` | **Yes** (`exit_code=0`) | **0** | `logs/k07/02-part-c.log:189` |
| `napi_cli_forbid` (`cargo rustc --lib -- -F unsafe-code`) | `forbid` | **No** (`exit_code=101`) | **3** | `logs/k07/02-part-c.log:214-226` |
| `napi_cli_deny` (`cargo rustc --lib -- -D unsafe-code`) | `deny` | **Yes** (`exit_code=0`) | **0** | `logs/k07/02-part-c.log:232` |

First error quoted verbatim from `logs/k07/02-part-c.log:170-182` (rustc deduplicated 3 identical-span `E0453` diagnostics in human output; all 3 appear individually in JSON output at `logs/k07/03-part-c-json.log:57-59`, `61`):

```text
error[E0453]: allow(unsafe_code) incompatible with previous forbid
 --> src/lib.rs:6:1
  |
1 | #![cfg_attr(feature = "lint_forbid", forbid(unsafe_code))]
  |                                             ----------- `forbid` level set here
...
6 | #[napi]
  | ^^^^^^^ overruled by previous forbid
  |
  = note: this error originates in the macro `$crate::__ctor_parse_impl` which comes from the expansion of the attribute macro `napi` (in Nightly builds, run with -Z macro-backtrace for more info)

For more information about this error, try `rustc --explain E0453`.
error: could not compile `k07-napi-probe` (lib) due to 3 previous errors
```

### Controls

- **Parts A & B (`logs/k07/01-parts-ab.log:16-18`):**
  1. `arrow-rs` 64-byte-aligned control stream at `addr % 64 == 0` with `require_alignment=true`: **accepted**, all 3 buffers inside original allocation (`logs/k07/01-parts-ab.log:16`).
  2. Same control stream at `addr % 64 == 1` with `require_alignment=true`: **rejected** with `Misaligned buffers[0] in array of type Int32, offset from expected alignment of 4 by 1` (`logs/k07/01-parts-ab.log:17`).
  3. Same control stream at `addr % 64 == 1` with `require_alignment=false`: **accepted**, and our buffer-range detector reported `all_inside=false` (both `i32.buf0` and `dec.buf0` copied outside original memory, `logs/k07/01-parts-ab.log:18`).
- **Part C (`logs/k07/02-part-c.log:20,26,53,80,117,132`):**
  1. Clean safe crate (`k07-lint-control`): compiles at both `forbid` (`:20`) and `deny` (`:26`).
  2. Bare `unsafe {}` block: fails with 1 error at both `forbid` (`:53`) and `deny` (`:80`).
  3. `#[allow(unsafe_code)] unsafe {}`: fails with 2 errors (`E0453` + `unsafe_code`) at `forbid` (`:117`) and **compiles** at `deny` (`:132`), directly demonstrating why `#[allow(unsafe_code)]` inside macro expansion passes `deny` but fails `forbid`.

### What Could Still Make This Wrong

- `k07-napi-probe` compiles as an `rlib` rather than linking a Node `cdylib` (to stay portable to macOS without adding `napi-build` linker flags); lint checking happens in rustc before linking, so `cdylib` link behavior would not alter `unsafe_code` lint results, though we did not test linking a `.node` binary.
- Alignment acceptance for `Decimal128` depends on `mem::align_of::<i128>() == 16` (true on Rust 1.99.1 for both `x86_64-unknown-linux-gnu` and `aarch64-apple-darwin`), and on `apache-arrow` `21.2.0` producing identical stream layouts across platforms (which `k07/run.sh` verifies via `diff -u` against `k07/fixtures/sha256sums.txt`).

### Choices the Card Left Open

- Non-decimal table (`no_decimal_rows06.arrow`): 6 rows of `Utf8` (`["a", null, "cc", "ddd", null, "fffff"]`), `Float64` (`[1.5, 2.5, null, 4.5, 5.5, null]`), and `Int32` (`[10, 20, 30, null, 50, 60]`).
- Passed streams from Node to Rust via `.arrow` files loaded into a `Vec<u8>` over-allocated by 128 bytes and sliced via `Buffer::from_vec` + `slice_with_length` (asserting zero reallocation and exact `ptr % 64`).
- Repeated Parts A & B over 3 independent heap allocation passes.
- For Part C, used `#[napi] pub fn add(a: i32, b: i32) -> i32 { a + b }` in a standalone `rlib` crate and tested both crate attributes (`#![forbid/deny(unsafe_code)]`) and CLI flags (`cargo rustc --lib -- -F/-D unsafe-code`).

### Changes After Seeing Data

- After observing rustc print 1 deduplicated `E0453` diagnostic while reporting `due to 3 previous errors` in `logs/k07/02-part-c.log:170-182`, added an extra JSON diagnostic capture (`logs/k07/03-part-c-json.log`) confirming all 3 errors are `E0453` from `$crate::__ctor_parse_impl`.
- Hardened `k07/run.sh` for macOS (`${TMP_BASE%/}` and `--cache "$TMPDIR_K07/npm-cache"`) and ran an end-to-end verification from a clean `npm ci` (`logs/k07/04-run-sh-verify.log`).

### What Was Not Done

- Did not run on macOS (Apple silicon); `./k07/run.sh` is provided in `MAC.md`.
- Did not test linking a `.node` shared library with `napi-build`.

---

## Card `k08`: What survives when an actor is restarted

### Answers

- **Part K (`kameo =0.22.2`, `RestForOne` on `[Session, Worker]`):**
  - **K1 (waiting in panicking `Session`), both `Permanent` and `Transient`:** All 6 waiting messages (3 asks + 3 tells) survive in `Session`'s reused mailbox and are handled by the **new** instance (**50/50** trials). State is reset (`42 -> 0`), and the pre-panic `ActorRef` continues to reach the new instance for both `ask` and `tell`.
  - **K2 before (waiting in `Worker` ahead of `Signal::SupervisorRestart`), both `Permanent` and `Transient`:** All 6 waiting messages are handled by the **old** `Worker` instance before it processes `Signal::SupervisorRestart` and restarts (**50/50** trials). State is reset (`42 -> 0`), and the pre-panic `ActorRef` continues to reach the new instance for both `ask` and `tell`.
  - **K2 after (waiting in `Worker` behind `Signal::SupervisorRestart`), `Permanent` vs `Transient`:** Policy changes what happens to waiting messages! Under **`Permanent`**, all 6 messages survive and are handled by the **new** `Worker` (**50/50** trials). Under **`Transient`**, `Worker` still restarts (**50/50** trials) and state resets (`42 -> 0`), **but all 3 waiting `ask`s fail with `SendError::ActorNotRunning` and all 3 waiting `tell`s vanish without telling the sender** (**50/50** trials), because `kameo` handles `Signal::SupervisorRestart` via `handle_stop()` returning `ActorStopReason::Normal` (`spawn.rs:554-557`, `kind.rs:418-424`), causing `LinksInner::will_restart` under `Transient` to mispredict a permanent stop and call `drain_undelivered`. In both policies, the pre-panic `ActorRef` still reaches the restarted `Worker` for subsequent `ask` and `tell` messages (`same_id=true, same_chan=true`).
  - **Signal-arrival proof for K2:** `Worker` has a bounded mailbox (capacity 64) and is blocked inside `Hold` with no other senders; `old_worker.mailbox_sender().capacity()` drops by 1 (`queued` rising `6 -> 7` in K2 before, `0 -> 1` in K2 after) when the supervisor enqueues `Signal::SupervisorRestart`.
- **Part R (`ractor =0.16.6`, registered worker restarted by supervisor on `ActorFailed`):** All 3 waiting `call`s come back to the sender as an error (`SenderError(oneshot_dropped)`) and all 3 waiting `cast`s vanish without telling the sender (**50/50** trials); 0 are handled by either old or new instance. State is reset (`42 -> 0`), and the pre-panic `ActorRef` cannot reach the new instance for either `call` or `cast` (both return `MessagingErr`), so callers must re-resolve the actor by name via `ractor::registry::where_is`. Single-crash restart latency over 120 crashes on `current_thread` is **median 132.9 µs**, **p95 262.8 µs**, **max 632.2 µs** (`yield_now` registry polling; direct-notify cross-check median 128.4 µs, default panic hook median 146.1 µs).
- **Part T (Plain Tokio supervisor owning `mpsc::Receiver`, `catch_unwind`, `N = 3`):** On panics 1 through `N = 3`, all 6 waiting messages survive in the receiver and are handled by the **new** worker (**50/50** trials), state is reset (`42 -> 0`), and the pre-panic `mpsc::Sender` continues to reach the new worker for both reply and non-reply messages. On panic `N + 1 = 4`, the supervisor stops for good and drops `Receiver` (**50/50** trials): 0 waiting messages are handled, all 3 waiting asks return `RecvError(oneshot_dropped)`, all 3 waiting tells vanish without telling the sender, and subsequent sends on the `mpsc::Sender` fail with `SendError(channel closed)`.

### Numbers and Log Lines

#### Waiting Messages, Pre-Panic Handles, and State (50 trials × 6 messages = 300 messages per case; 3 asks + 3 tells per trial)

| Case | Restarted | Old handled (ask/tell) | New handled (ask/tell) | Sender error (ask/tell) | Vanished (ask/tell) | Pre-panic handle reaches new (ask / tell) | State reset (`42 -> 0`) | Log line |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| K1 `Permanent` | 50/50 | 0 (0/0) | 300 (150/150) | 0 (0/0) | 0 (0/0) | 50/50 / 50/50 | 50/50 | `logs/k08/02-part-k.log:15-16` |
| K2 before `Permanent` | 50/50 | 300 (150/150) | 0 (0/0) | 0 (0/0) | 0 (0/0) | 50/50 / 50/50 | 50/50 | `logs/k08/02-part-k.log:17-18` |
| K2 after `Permanent` | 50/50 | 0 (0/0) | 300 (150/150) | 0 (0/0) | 0 (0/0) | 50/50 / 50/50 | 50/50 | `logs/k08/02-part-k.log:19-20` |
| K1 `Transient` | 50/50 | 0 (0/0) | 300 (150/150) | 0 (0/0) | 0 (0/0) | 50/50 / 50/50 | 50/50 | `logs/k08/02-part-k.log:21-22` |
| K2 before `Transient` | 50/50 | 300 (150/150) | 0 (0/0) | 0 (0/0) | 0 (0/0) | 50/50 / 50/50 | 50/50 | `logs/k08/02-part-k.log:23-24` |
| K2 after `Transient` | 50/50 | 0 (0/0) | 0 (0/0) | 150 (150/0) | 150 (0/150) | 50/50 / 50/50 | 50/50 | `logs/k08/02-part-k.log:25-26` |
| R (`ractor`) | 50/50 | 0 (0/0) | 0 (0/0) | 150 (150/0) | 150 (0/150) | 0/50 / 0/50 | 50/50 | `logs/k08/03-part-r.log:15-16` |
| T (1st panic) | 50/50 | 0 (0/0) | 300 (150/150) | 0 (0/0) | 0 (0/0) | 50/50 / 50/50 | 50/50 | `logs/k08/04-part-t.log:15-16` |
| T (`N`-th = 3rd panic) | 50/50 | 0 (0/0) | 300 (150/150) | 0 (0/0) | 0 (0/0) | 50/50 / 50/50 | 50/50 | `logs/k08/04-part-t.log:17-18` |
| T (`N+1`-th = 4th panic) | 0/50 | 0 (0/0) | 0 (0/0) | 150 (150/0) | 150 (0/150) | 0/50 / 0/50 | N/A (stopped 50/50) | `logs/k08/04-part-t.log:19-21` |

- Zero anomalies across all 500 primary trials (`anomalies=0` in every row) and all 500 end-to-end verification trials (`logs/k08/06-run-sh-verify.log:32-59`).
- Exact waiting-ask error variants confirmed in `logs/k08/05-doubt-checks.log` and `logs/k08/06-run-sh-verify.log`:
  - `K2_after_Transient`: `ActorNotRunning` (`logs/k08/05-doubt-checks.log:33`, `logs/k08/06-run-sh-verify.log:43`)
  - `R_mailbox_mt2`: `SenderError(oneshot_dropped)` (`logs/k08/05-doubt-checks.log:50`, `logs/k08/06-run-sh-verify.log:46`)
  - `T_Nplus1_panic4_mt2`: `RecvError(oneshot_dropped)` (`logs/k08/05-doubt-checks.log:112`, `logs/k08/06-run-sh-verify.log:58`)

#### Part R Restart Latency (120 single crashes on `current_thread`, µs)

| Run | Crashes | Spawn errors | First (µs) | Min (µs) | Median (µs) | p95 (µs) | Max (µs) | Log line |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| Primary: `where_is` yield-poll (filtered hook) | 120 | 0 | 242.1 | 126.7 | **132.9** | **262.8** | **632.2** | `logs/k08/03-part-r.log:18` |
| Cross-check: direct supervisor `Notify` (filtered hook) | 120 | 0 | 209.2 | 126.7 | 128.4 | 209.2 | 251.9 | `logs/k08/03-part-r.log:20` |
| Doubt check: `where_is` yield-poll (default panic hook) | 120 | 0 | 193.7 | 135.6 | 146.1 | 247.9 | 445.3 | `logs/k08/05-doubt-checks.log:474` |
| End-to-end `run.sh` verify: yield-poll / direct-notify | 120 / 120 | 0 / 0 | 204.8 / 140.9 | 126.9 / 127.0 | 133.7 / 131.2 | 254.5 / 234.6 | 955.3 / 477.9 | `logs/k08/06-run-sh-verify.log:48,50` |

### Controls (`logs/k08/01-controls.log`)

- **No-panic controls (effect absent, 10 trials each):** `K` (`:15-16`), `R` (`:17-18`), and `T` (`:19-20`) all recorded 0/10 restarts, 60/60 messages handled by gen 1 (old instance), 0 errors, 0 vanished, and state retained at `42` (10/10).
- **Explicit receiver-drop control (effect present, 10 trials):** Recorded 0 handled, 30/30 asks returning error (`RecvError`), and 30/30 tells vanishing silently (`logs/k08/01-controls.log:21-22`), proving the accounting separates sender-notified errors from silent loss.
- **K2 mailbox-capacity detector control (10 trials):** Passed 10/10 — 0 spurious capacity changes over 50 ms while `Worker` was held, and exact +1 queued count upon sending one message (`logs/k08/01-controls.log:23`).
- **Part R latency timer control (20 trials):** 5 ms `tokio::time::sleep` reported min 5195.8 µs / median 6219.9 µs / p95 6455.4 µs / max 6556.0 µs (`logs/k08/01-controls.log:24`); `yield_now` baseline reported median 6.4 µs (`logs/k08/01-controls.log:25`).

### What Could Still Make This Wrong

- In `K2_after_Transient`, `kameo` invokes `Actor::on_undelivered` for drained tells; our actor used the default no-op implementation, so those tells vanished from the sender's perspective (as the card asks: "without the sender being told"), whereas an actor overriding `on_undelivered` could observe them inside the dying actor.
- In Part R, `ractor`'s `where_is` polling runs on the same `current_thread` runtime and can observe scheduling tails (max 632.2 µs in `03-part-r.log:18`, 955.3 µs in `06-run-sh-verify.log:48`), though the direct-notify cross-check confirmed median restart latency is ~128–133 µs.
- In Part T, our `CatchUnwindFut` uses a standard `unsafe` structural pin projection on its sole field; while sound (never moved after pinning), `futures::FutureExt::catch_unwind` could also be used.

### Choices the Card Left Open

- Waiting message set: 6 interleaved messages `[Ask(1), Tell(2), Ask(3), Tell(4), Ask(5), Tell(6)]` (3 expecting reply, 3 fire-and-forget).
- Multi-thread runtime worker threads: `worker_threads(2)`.
- State probe: in-actor `u64` counter initialized to `0`, set to `42` before holding/panicking, queried after restart.
- Plain Tokio restart limit: `N = 3` (restarts on panics 1–3, stops for good and drops `Receiver` on panic 4), bounded `mpsc::channel(64)`.
- `ractor` latency repetitions: 120 crashes (exceeding minimum 100), using `tokio::task::yield_now()` registry polling plus a direct-`Notify` cross-check.
- Filtered intentional panic message in stderr hook for primary runs, with an unfiltered default-hook doubt check in `logs/k08/05-doubt-checks.log`.

### Changes After Seeing Data

- After observing `K2_after_Transient` drop all 6 waiting messages (`3 err, 3 vanished`) while `K2_after_Permanent` delivered all 6 to the new instance, added `sample_ask_err` logging and `--doubt-checks` (`logs/k08/05-doubt-checks.log`) to record the exact `SendError` variant (`ActorNotRunning`) and also compare `ractor` latency under Rust's default unfiltered panic hook (`median 146.1 µs` vs `132.9 µs`).
- Ran full end-to-end verification of `./k08/run.sh` (`logs/k08/06-run-sh-verify.log`), reproducing every result identically.

### What Was Not Done

- Did not run on macOS (Apple silicon); `./k08/run.sh` is provided in `MAC.md`.
- Did not override `kameo`'s `Actor::on_undelivered` hook in `K2_after_Transient`.

---

## Inventory of All Committed Runs (`logs/`)

| Log file | Purpose | Exit code | Notes |
|---|---|---:|---|
| `logs/start.txt` | Initial checkout state (`pwd`, `ls -a`, branch, commit) | — | Step 1 of `RULES.md` |
| `logs/k02/01-controls.log` | `k02` controls (1, 2, 3a, 3b, 4) | 0 | All controls passed |
| `logs/k02/02-part-a-short.log` | `k02` Part A (4 × 30 trials, 600 ms) | 0 | 0/30 recovered in all 4 combinations |
| `logs/k02/03-part-a-long.log` | `k02` Part A long (4 × 1 trial, 60 s) | 0 | 0/1 recovered in all 4 combinations |
| `logs/k02/04-part-b.log` | `k02` Part B (4 × 30 trials, 250 ms `reply_timeout`, 5 s window) | 0 | 30/30 valid, 30/30 recovered in all 4 combinations |
| `logs/k02/05-part-c.log` | `k02` Part C (2 runtimes × 30 runs × 40 panics) | 0 | 528/1200 and 673/1200 Worker-first; 0 Connection restarts |
| `logs/k07/01-parts-ab.log` | `k07` Parts A & B + controls (3 passes × 28 tables × 3 alignments) | 0 | 10/27 (`mod 0`), 17/27 (`mod 8`), 0/27 (`mod 1`) |
| `logs/k07/02-part-c.log` | `k07` Part C controls + `napi-probe` (`forbid` & `deny`, attr & CLI) | 0 | `forbid`: fails (3 errors); `deny`: compiles (0 errors) |
| `logs/k07/03-part-c-json.log` | `k07` Part C JSON diagnostics for `napi_attr_forbid` | 101 | Expected non-zero exit; shows all 3 `E0453` diagnostics |
| `logs/k07/04-run-sh-verify.log` | End-to-end `./k07/run.sh` check from clean `npm ci` | 0 | Exact 28/28 SHA-256 match and identical Parts A/B/C results |
| `logs/k08/01-controls.log` | `k08` controls (1, 2, 3, 4) | 0 | All controls passed |
| `logs/k08/02-part-k.log` | `k08` Part K (6 cases × 50 trials) | 0 | Reveals `K2_after_Transient` drop vs `K2_after_Permanent` delivery |
| `logs/k08/03-part-r.log` | `k08` Part R (50 mailbox trials + 2 × 120 latency crashes) | 0 | All waiting lost/errored; median 132.9 µs (128.4 µs direct notify) |
| `logs/k08/04-part-t.log` | `k08` Part T (50 trials each: panic 1, panic 3, panic 4) | 0 | Survives panics 1–3; stops & drops receiver on panic 4 |
| `logs/k08/05-doubt-checks.log` | `k08` doubt checks (exact ask errors + default panic hook latency) | 0 | Confirms `ActorNotRunning`; default hook median 146.1 µs |
| `logs/k08/06-run-sh-verify.log` | End-to-end `./k08/run.sh` verification | 0 | Identical results across all controls and Parts K, R, T |
