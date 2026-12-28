# Experiment Plan

## Card `k01`: two actors that call each other

### Question
Two actors each handle an outside request (`Trigger`) by sending a `Query` to the peer actor, awaiting the peer's `oneshot` reply inside the handler, and then answering the outside caller. How often do both outside requests complete, how often does one, how often does neither, and under which conditions?

### Build and runtime environment
- Crate directory: `k01/`, standalone workspace (`[workspace]` table in `k01/Cargo.toml`), committed `k01/Cargo.lock`.
- Toolchain: Rust `1.99.1` via repository root `rust-toolchain.toml`.
- Dependency: `tokio = { version = "=1.54.2", features = ["rt-multi-thread", "sync", "time"] }` only (no actor framework, no extra runtime crates).
- Build profile: `dev` (debug build, `cargo build --manifest-path k01/Cargo.toml --locked`).
- Runtime: `tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_time().build()`, one fresh runtime per run (one OS process invocation per run).
- Portability: code and runner scripts (`k01/log_run.sh`, `k01/run.sh`) work on both remote Linux and macOS (Apple silicon). `MAC.md` will point to `./k01/run.sh`.

### Actor and trial design (shared across parts)
- **Messages:** Strictly two variants:
  - `Msg::Trigger { reply: oneshot::Sender<TriggerReply> }`
  - `Msg::Query { reply: oneshot::Sender<u64> }`
- **Typed reply (`TriggerReply`):**
  - `Answered(u64)`: peer answered `Query` normally and actor replied to outside caller.
  - `PeerTimeout`: in Part C (and timeout controls), `tokio::time::timeout(40 ms, peer_rx)` expired.
  - `PeerSendFailed` / `PeerRecvClosed`: unexpected peer channel failure (counted separately from both normal answers and `PeerTimeout`).
- **Actor loop:** Each actor is a spawned task owning `mpsc::Receiver<Msg>` (capacity 4) and `peer_tx: mpsc::Sender<Msg>`. It handles one message to completion inside `while let Some(msg) = rx.recv().await` before calling `rx.recv().await` again:
  - On `Trigger { reply }`:
    1. If configured with a one-shot handler barrier (`Option<Arc<tokio::sync::Barrier>>`), take it (`barrier.take()`) and await `barrier.wait().await`. Using `.take()` ensures the barrier applies only to each actor's first `Trigger`, never to a later `Trigger` (Part C).
    2. Create a `oneshot::channel::<u64>()` (`q_tx, q_rx`), send `Msg::Query { reply: q_tx }` to `peer_tx`.
    3. Await `q_rx` (directly in Parts A/B; wrapped in `tokio::time::timeout(Duration::from_millis(40), q_rx)` in Part C).
    4. Send the resulting `TriggerReply` on `reply`.
  - On `Query { reply }`: immediately `let _ = reply.send(actor_id);` (no await).
- **Trigger release:** Two spawned tasks share `Arc<tokio::sync::Barrier>::new(2)`. Each awaits the barrier, records `Instant::now()` right before calling `tx.send(Msg::Trigger { reply }).await`, and returns that timestamp. The harness concurrently polls both outside `oneshot::Receiver`s and the trigger task `JoinHandle`s, recording exact arrival instants and starting the per-trial observation window once both trigger sends finish.
- **Trial isolation & cleanup:** Fresh actors and fresh `mpsc::channel(4)` pairs for every trial. After a trial finishes (either both outside callers replied or the observation window expired), both actor tasks (and any unfinished helper tasks) are stopped with `JoinHandle::abort()` and awaited via `handle.await` before the next trial starts. An `Arc<()>` drop token held by each actor is checked (`Arc::strong_count == 1`) after awaiting to prove zero actor tasks leak between trials.

### Parts and repetitions

#### Part A: Ordinary timing
- **Setup:** No synchronization inside the actors (`handler_barrier = None`, `peer_timeout = None`).
- **Repetitions:** 2,000 trials per run × 5 runs = 10,000 trials pooled (each run is a separate process invocation and log file).
- **Observation window:** **35 ms** per trial (strictly above the 30 ms minimum). Trials where both outside callers receive a reply complete immediately without waiting for the window.
- **Distinguishing "will never complete" from "slow":**
  1. **Latency gap:** Record min, p50, p95, p99, max completion times of all completing trials and compare the slowest completion against the 35 ms cutoff.
  2. **Extended-window verification:** For the first **3 incomplete trials in each run** (up to 15 trials across 5 runs), continue observing from 35 ms up to **2,000 ms (2 s)** and report whether any reply arrives in `(35 ms, 2,000 ms]`. Both the 35 ms classification and the 2,000 ms classification are recorded.
  3. **Non-invasive mailbox inspection:** At window expiry (before aborting actors), read `4 - tx.capacity()` for both actors' `mpsc` channels (zero instrumentation inside the actors). A depth of `(1, 1)` indicates each actor has one unread message queued.
  4. **Diagnostic D2** (below): 100 trials with a 200 ms window and atomic actor phase markers.

#### Part B: Forced overlap
- **Setup:** As Part A, plus a shared two-party `tokio::sync::Barrier` awaited by each actor inside its `Trigger` handler before sending `Query`.
- **Repetitions:** 200 trials per run × 3 runs = 600 trials pooled (each run is a separate process invocation and log file).
- **Observation window:** **40 ms** per trial for standard trials, and **5,000 ms (5 s)** for the first **3 trials of each run** (9 trials total watched for 5 seconds). For the 5,000 ms trials, status is logged at both the 40 ms checkpoint and the 5,000 ms endpoint.

#### Part C: A bound on the wait + later `Trigger`
- **Setup:** As Part B (shared two-party handler barrier consumed once via `.take()`), plus `tokio::time::timeout(Duration::from_millis(40), q_rx)` around awaiting the peer's `Query` reply; on expiry, the outside caller receives `TriggerReply::PeerTimeout`.
- **Repetitions:** 200 trials per run × 3 runs = 600 trials pooled (each run is a separate process invocation and log file).
- **Outer observation window:** **500 ms** for the initial pair of `Trigger`s and **500 ms** for the later `Trigger` (12.5× the 40 ms internal timeout so genuine timeouts are never clipped by the harness).
- **Later `Trigger`:** After the initial pair completes (or its 500 ms outer window expires), send one more `Trigger` to one actor of the same pair — alternating Actor 1 on even trial indices and Actor 2 on odd trial indices — without recreating the actors. Record its outcome (`Answered`, `PeerTimeout`, `OtherError`, `WindowExpired`) and latency, stratified by target actor and initial pair outcome.
- **Timing reported (min, median, max, in ms):**
  - `t0 = min(t_send_1, t_send_2)` (trigger release timestamp).
  - `last_reply_ms`: `t0` to the later of the two initial outside callers receiving any reply (normal answer or typed error), over trials where both completed.
  - `last_answer_ms`: `t0` to the last normal (`Answered`) reply, over trials where at least one caller received a normal answer.
  - `later_trigger_ms`: from sending the later `Trigger` to receiving its reply.

### Controls (Rule 4)
All controls run through the same harness, runtime (2 worker threads, debug build), `mpsc` (cap 4), trigger barrier, and classification code, with outcomes certain regardless of the answer to `k01`:

1. **Control N1a (Effect absent — acyclic, no handler barrier):** Actor 1 handles `Trigger` by querying Actor 2 and awaiting Actor 2's reply; Actor 2 handles `Trigger` immediately without calling Actor 1 (and answers `Query` immediately). 200 trials, 35 ms window.
   - **Must show:** 200/200 both complete as normal `Answered`, 0 one-complete, 0 neither-complete, max latency well below 35 ms. Proves the harness does not fabricate hangs when no mutual wait exists.
2. **Control N1b (Effect absent — acyclic, with handler barrier and 40 ms timeout):** Same acyclic pair, with Part C's handler barrier and 40 ms timeout plus the later `Trigger`. 200 trials, 500 ms outer window.
   - **Must show:** 200/200 both complete as normal `Answered`, 0 `PeerTimeout`, 0 incomplete, and 200/200 later `Trigger`s complete as normal `Answered` well below 40 ms. Proves the handler barrier and timeout wrapper do not falsely trigger timeouts without a cycle.
3. **Control P1 (Effect present — deliberate mutual hang):** Both actors await `std::future::pending::<()>()` inside `Trigger`. 50 trials at 35 ms window + 2 trials at 5,000 ms window.
   - **Must show:** 50/50 neither-complete at 35 ms (measured window >= 35 ms), 2/2 neither-complete at 5,000 ms (measured window >= 5,000 ms), 0 both-complete, 0 one-complete, and 0 leaked actors across all trials. Proves the harness detects non-completion, enforces the window, and cleans up hung tasks.
4. **Control P2 (Effect present — deliberate asymmetric hang):** Actor 1 answers `Trigger` immediately; Actor 2 awaits `std::future::pending::<()>()`. 50 trials at 35 ms window.
   - **Must show:** 50/50 one-complete (specifically Actor 1 only), 0 both-complete, 0 neither-complete. Proves the harness accurately detects and classifies the "one completes" outcome.
5. **Control P3a (Effect present — deliberate double 40 ms timeout):** Both actors await `std::future::pending::<()>()` inside `tokio::time::timeout(40 ms, ...)`. 50 trials, 500 ms outer window.
   - **Must show:** 50/50 trials with 0 normal answers and 2 `PeerTimeout` errors, 0 incomplete, elapsed time >= 40 ms. Proves typed timeout classification and timing work for double expiry.
6. **Control P3b (Effect present — mixed 15 ms answer + 40 ms timeout):** Actor 1 sleeps 15 ms then answers normally; Actor 2 awaits `std::future::pending::<()>()` inside `tokio::time::timeout(40 ms, ...)`. 50 trials, 500 ms outer window.
   - **Must show:** 50/50 trials with 1 normal answer (at >= 15 ms) and 1 `PeerTimeout` error (at >= 40 ms), 0 incomplete. Proves typed timeout errors are cleanly counted apart from normal answers and timestamps accurately reflect both events.

### Diagnostics to doubt our own result (Rule 5)
1. **D1 (Built into Part A):** First 3 incomplete trials per Part A run extended to 2,000 ms + non-invasive `mpsc` queue depth check `(4 - tx.capacity())` on all incomplete trials.
2. **D2 (Wide window + phase probe for Part A):** 100 trials of Part A with a 200 ms observation window and `AtomicU8` actor state markers (`Idle`, `InTrigger`, `AwaitingPeerReply`, `Replied`, `InQuery`) to directly verify what state stalled actors occupy and whether a ~5.7× wider window changes completion counts.
3. **D3 (Cold-spawn vs warm-actor check for Part A):** 300 trials of Part A (35 ms window) where both actors first answer a readiness `Query` ping before the trigger barrier is released, checking whether the Part A overlap rate is sensitive to actors not yet having been polled when `Trigger`s arrive.
4. **D4 (Symmetry breakdown):** Across Parts A, B, and C, log per-actor counts (`only_a1` vs `only_a2`, `a1_ans_a2_to` vs `a1_to_a2_ans`, and later-`Trigger` results split by target actor 1 vs actor 2) to detect any spawn-order or scheduling asymmetry.

### Which results answer the question each way
- **Part A (Ordinary timing):**
  - *Nearly all both-complete (0 or trace neither-complete):* Under ordinary timing on 2 worker threads, the two requests rarely or never overlap in a way that blocks completion.
  - *Mix of both-complete and neither-complete (with incomplete trials still incomplete at 2,000 ms and at 200 ms in D2):* Outcomes depend on scheduling overlap; when the two `Trigger` handlers overlap before either finishes, neither request completes, whereas non-overlapping schedules allow both to complete.
  - *Nearly all neither-complete (confirmed at 2,000 ms):* Concurrent triggers routinely prevent both requests from completing.
  - *Substantial one-complete:* Asymmetric completion occurs (must investigate actor/channel behavior).
  - *Trials incomplete at 35 ms complete during `(35 ms, 2,000 ms]` or shift sharply at 200 ms (D2):* The 35 ms window was too short to separate "slow" from "never completes" — would require re-evaluating window or reporting "I could not tell".
- **Part B (Forced overlap):**
  - *All (or nearly all) neither-complete across 600 trials including all 9 trials watched for 5 s:* Forced overlap prevents both outside requests from completing (permanent mutual wait under these actor rules).
  - *Any both-complete or one-complete trials:* Forced overlap does not unconditionally prevent completion; examine logs and actor state to determine how progress happened.
- **Part C (40 ms timeout + later `Trigger`):**
  - *0 answers + 2 `PeerTimeout` (all or most trials):* Both timeouts expire before either actor can service the peer's queued `Query`; both outside callers receive typed errors near ~40 ms.
  - *1 normal answer + 1 `PeerTimeout` (all or some trials):* One actor's timeout expires first, freeing it to answer the peer's queued `Query` before the peer's own timeout expires; one caller gets a typed error and the other gets a normal answer near ~40 ms.
  - *2 normal answers:* Both answered within 40 ms despite the barrier (would require re-checking barrier synchronization).
  - *Any incomplete trials within 500 ms:* The 40 ms timeout failed to bound the wait.
  - *Later `Trigger` completes normally (<< 40 ms):* The actor pair recovers cleanly after the bounded wait and serves subsequent requests normally.
  - *Later `Trigger` times out or does not complete:* The actor pair remains impaired after the timed-out overlap.

### Logging and runtime budget
- One logging wrapper script (`k01/log_run.sh`) records the exact Rule 6 header (command, commit, UTC timestamp, OS/kernel, CPU model, cores, memory, load average, `rustc --version`) before the command and the footer (exit code, load average) after.
- All Linux runs save complete unedited logs under `logs/k01/` and are committed.
- Total runtime of `./k01/run.sh` (controls + Parts A, B, C + diagnostics) is bounded under ~9.2 minutes even in the theoretical worst case of 100% hangs in Part A, and ~2–4 minutes under typical overlap rates, fitting comfortably within the 10-minute Mac budget.
