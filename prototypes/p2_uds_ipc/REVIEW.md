# Review of prototype 2 at `5c9bfc2`

Two reviews of the code and `FINDINGS.md` at `5c9bfc2`:

- **Manager** (Claude Fable 5.2): read every source and test file, ran `cargo test --release -- --nocapture` five times on macOS (Apple M5 Pro, 18 cores, macOS 26.4), and ran three mutation checks in scratch copies.
- **Independent reviewer** (Codex, `gpt-6-astra`, read-only sandbox, static reading only). Its report is quoted in full in the appendix.

The manager checked each of the reviewer's findings against the code and accepts all eleven. They are merged with the manager's own below.

## What the builder does with this file

Work through items R1 to R15 in order. For each, either fix it or rebut it with evidence, and write one line under the item's **Resolution:** heading: `fixed in <sha>: <what changed>` or `rebutted: <evidence>`. Do not loosen an assertion to make a test pass. If a fix shows a hypothesis is false, that is a result: record it.

The rules of the builder brief still hold: work only under `prototypes/p2_uds_ipc/`, the gate is `cargo test --release -- --nocapture`, both platforms must compile and run (`cargo check --tests --target aarch64-apple-darwin` before each push), print `PUSHED <sha>` after each push and `DONE <sha>` at the end. Push after each item, so the branch keeps your progress if the session ends. Never force-push: if a push is rejected, `git pull --ff-only` and push again.

Leave the section `## Local macOS results` out of `FINDINGS.md`: the manager adds it after your `DONE`, from runs you cannot make.

## Already confirmed by the manager (no action)

Measured on local macOS, in scratch copies of `5c9bfc2`:

- **Zero-copy check is real.** Making `scm_rights_shm::Consumer` copy out of the mapping into an aligned heap buffer fails the unit test, the SIGKILL test and the benchmark with `zero-copy violation ... is outside mapped range`.
- **Alignment check is real.** Making `framed_stream` land the Arrow bytes 8 past a 64-byte boundary fails with `Arrow IPC input buffer is not 64-byte aligned`.
- **That check is the prototype's, not Arrow's.** See R15.
- **The full suite passes on macOS.** Five runs, 8 of 8 tests each, exit 0. The `shm_open` path runs.

## Items

### R1. The kill is not shown to land during an active write

`tests/p2_uds_ipc.rs:318-350`, `src/framed_stream.rs:158-169`, `src/scm_rights_shm.rs:163-175`. Child #2 completes one `send`, prints the marker and sleeps 8 or 12 ms before the next chunk. The kill lands while it sleeps between chunks. For `scm_rights_shm` the Arrow payload is already written and sealed and only metadata is in flight. The prompt says "while it is actively writing".

Keep the paced round: it is the deterministic truncated-frame case. Add a second, unpaced round to `test_sigkill_producer_isolation` for both transports:

- Child #2 sends 1 MiB batches in a tight loop with no sleep and no marker, for far longer than the test needs.
- The parent kills it at a point not synchronised with its sends, after it has received at least a few of its batches, and repeats the whole round at least 20 times per transport.
- Assert each time: the victim died by signal 9; its received sequence numbers are a gap-free prefix `0..k` with verified content; the consumer discarded 0 or 1 partial frame for it; every survivor batch arrived exactly once, in order, with verified content; the deadline held.
- Print, per transport, how many of the kills left a partial frame in the consumer and the smallest and largest truncated size. That distribution is the evidence that kills landed mid-frame.
- For `scm_rights_shm`, expect about zero partial frames on the socket in this round: the 36-byte control message goes out in one `sendmsg`, and a kill while the producer fills its shared memory is invisible to the consumer. That is the result to record. Do not inflate the metadata to manufacture partial frames here.
- Named shared memory on macOS: an unsynchronised kill can land between `shm_open` and `shm_unlink`, and `FINDINGS.md:151` says the name then outlives the process. The manager runs this round many times on a Mac, so clean up and measure it. On non-Linux targets, after reaping the victim, have the parent try `shm_unlink` on `/p2_<victim pid in hex>_<seq in hex>` for every sequence number from 0 to a bounded margin past the last one it received, and print how many unlinks succeeded across the 20 kills. A non-zero count is a measured leak; zero is also a result.

**Resolution:** fixed in f010d1d: kept the paced truncated-frame round and added a 20-iteration unpaced round (`run_sigkill_unpaced_rounds`) for both transports where child #2 sends 1 MiB+ batches in a tight loop with no sleep or marker, gets killed unsynchronised by signal 9, prints the partial-frame truncation distribution (6/20 kills truncated at 365,440 B on Linux `framed_stream`, 0/20 on `scm_rights_shm`), and on non-Linux unlinks and counts any leftover `/p2_<pid>_<seq>` shm names via `scm_rights_shm::shm_object_name`.

### R2. The timeout does not bound the whole test

`tests/p2_uds_ipc.rs:553`, `:660-684`. The 20 s deadline covers the receive loop only. `child2.wait()`, `stdout_watcher.join()` and the survivors' `wait()` have no deadline, and the EOF pump has its own 2 s. A child that stalls before exiting hangs the test for ever.

Use one deadline from spawn through receipt, EOF handling and reaping: poll `try_wait` against it, and fail if it expires. Add a guard that kills and reaps every child when the test fails or panics, so a failed run leaves no producer behind to disturb the benchmark.

**Resolution:** fixed in ea135db: started one shared `deadline` before spawning children and enforced it through receive, EOF draining, helper-thread join (`wait_thread_with_deadline`), and `try_wait` reaping (`ChildGuard::wait_with_deadline`); added panic-safe `ChildGuard::drop` that `SIGKILL`s and reaps any remaining child processes on failure.

### R3. Survivors are not shown to be still sending when the kill lands

`tests/p2_uds_ipc.rs:593-596`, `:689`. `surviving_at_kill` counts batches the parent has decoded, not batches the children have sent, and the assertion needs only one count below 60. All three survivors could have finished sending into socket queues before the kill.

Record the kill instant with `monotonic_now_ns()` and assert that each of children #1, #3 and #4 delivered at least one batch whose `send_ns` is later than the kill instant. Print the count per survivor.

**Resolution:** fixed in a560ee5: recorded `kill_ts_ns = monotonic_now_ns()` immediately after `SIGKILL`, asserted that each of children #1, #3, and #4 delivered at least one batch with `send_ns > kill_ts_ns` in both the paced round and all 20 unpaced rounds, and printed the per-survivor post-kill send counts (`post_kill_sends={#1:..., #3:..., #4:...}` and `min_post_kill_sends`).

### R4. Survivor batches are outside the hypothesis's size range

`tests/p2_uds_ipc.rs:472`. Survivors send 512-row batches, about 10 KB of Arrow data. The hypothesis is about 64 KB to 1 MB batches.

Use 4,096 rows (64 KiB) for the survivors in the paced round and 65,536 rows (1 MiB) for at least one survivor in the unpaced round of R1.

**Resolution:** fixed in e9e9b30: updated paced-round survivors to 4,096 rows (>= 64 KiB Arrow array data) and unpaced-round survivors to 65,536 rows (>= 1 MiB Arrow array data) for survivor #1 and 4,096 rows (>= 64 KiB) for survivors #3 and #4.

### R5. Extra or duplicate survivor frames after the 60th would go unseen

`tests/p2_uds_ipc.rs:560-566`, `:669-674`. Receiving stops once each survivor has 60 batches. A trailing duplicate or extra frame is never examined. `verify_isolation_batch` does not compare the schema.

After the expected batches, keep receiving under the deadline until every producer connection has reached EOF, and fail on any further batch. Compare each batch's schema with the expected schema.

**Resolution:** fixed in 8e4c624: added `Consumer::has_ready_frames()`, updated both `run_sigkill_isolation` and `run_sigkill_unpaced_rounds` to reject extra/duplicate survivor batches immediately and continue draining under the shared deadline until all 4 producer connections reach EOF (`closed_connections == 4 && active_connections == 0 && !has_ready_frames()`), and extracted `isolation_schema()` (with custom metadata) asserted via full `Schema` equality inside `verify_isolation_batch`.

### R6. Closing the orphaned fd is assumed, not asserted

`src/scm_rights_shm.rs:438-448`, `:687-692`, `tests/p2_uds_ipc.rs:697-709`. The truncated `scm_rights_shm` frame owns an `OwnedFd` that was never mapped, so `live_mappings() == 0` says nothing about it.

Count the parent's open descriptors (entries in `/dev/fd`, which exists on Linux and macOS) and assert the two counts are equal, in both rounds and for both transports. Take the first count before the consumer binds and before any child is spawned. Take the second after the consumer, every child handle and every pipe (child #2's stdout among them) have been dropped and the watcher thread has been joined. Otherwise the test's own pipes make the counts differ.

**Resolution:** fixed in b1c96f8: added `count_open_fds()` reading `/dev/fd` and asserted `fds_after == fds_before` in both the paced round (`run_sigkill_isolation`) and every iteration plus overall across all 20 unpaced rounds (`run_sigkill_unpaced_rounds`) for both transports, measured before binding/spawning and after dropping the consumer, child handles, tempdir, and joined stdout watcher (`open_fds=(4->4)`).

### R7. The benchmark's producer starts before the timer

`tests/p2_uds_ipc.rs:377-386`, `:789-806`. The child begins its measured sends straight after the warm-up batch. The parent starts its clock only after it has received, checked and dropped the warm-up. For `scm_rights_shm` each queued message is 36 bytes on the socket but stands for a whole batch, so the possible head start is large in bytes.

- Gate the measured loop on a go signal: the child waits for one byte on a piped stdin, and the parent starts its clock and then writes that byte.
- Have the child also print its own elapsed time for the send loop, and print it beside the parent's.
- Read back and print the effective `SO_SNDBUF` and `SO_RCVBUF` of the data socket for each transport on each platform (`src/socket_util.rs:50-59` ignores failures and never reads the result).

**Resolution:** fixed in 512f6ee: gated `run_bench_child`'s measured send loop on a 1-byte `'G'` go signal over piped stdin written immediately after starting `bench_start` in the parent, logged `producer_elapsed` beside `parent_elapsed` on every benchmark row (matching to the millisecond), and added `effective_socket_buffers()` readback printing both producer and consumer `SO_SNDBUF`/`SO_RCVBUF` for each transport (on Linux VM: `8388608` B for `framed_stream`, `65536` B for `scm_rights_shm`).

### R8. The consumer probes pages; it does not read the data

`tests/p2_uds_ipc.rs:819-842`. The consumer reads one row in 512, about 0.2% of the values. `framed_stream` has already paid to copy every byte; `scm_rights_shm` has not read them. That favours `scm_rights_shm`.

Keep the page-probe rows, and add a second set of four rows in which the consumer reads every value of both columns (for example a wrapping sum checked against the expected sum). Print both sets, clearly labelled. Give the `>1 GB/s` verdict for each set.

**Resolution:** fixed in 9820d96: added `ReadMode::PageProbe` and `ReadMode::FullRead` to `run_single_benchmark` so `test_throughput_benchmark` runs and prints both clearly labelled 4-row sets (8 rows total), with `mode=full_read` reading and verifying wrapping sums across every value of both columns (100% of 1 GiB Arrow data); per-set `>1 GB/s` verdicts are recorded in `FINDINGS.md` under R11/R14.

### R9. "Per-batch latency" is three different things

`tests/p2_uds_ipc.rs:383-386`, `:808-848`, `FINDINGS.md:33`. `recv` is time inside the consumer's call, `send` is time inside the producer's call, `transit` is producer timestamp to decoded batch. Only `transit` is send-to-delivery. `FINDINGS.md:33` compares framed `recv p50` with shared-memory `send p50`, which is not like for like.

Define all three in `FINDINGS.md`, quote `transit` p50 and p99 as the per-batch latency in the verdict table, and compare like with like. For the full-read rows of R8, take the receive timestamp after the read, so the latency covers consuming the batch.

**Resolution:** fixed in 3d8b55a: defined `recv`, `send`, and `transit` timing boundaries in `FINDINGS.md`, removed the apples-to-oranges `recv p50` vs. `send p50` comparison, and moved `monotonic_now_ns()` in `ReadMode::FullRead` to immediately after the full-column scan completes so `full_read` `transit` covers consuming the batch; verdict table `transit` p50/p99 values are populated from the 5 final runs in R11/R14.

### R10. `FINDINGS.md` claims about macOS that no test supports

`FINDINGS.md:144-146`, `src/scm_rights_shm.rs:963-970`. The test only shows that `map_mut` on the received fd fails. It does not call `mprotect`, and nothing tests a second `ftruncate`. "Leaving no writable handle anywhere" is true only of an honest producer. "Microsecond window" at `:151` is not measured.

- Add a test that maps the received fd read-only and shows `mprotect(PROT_WRITE)` on that mapping fails, on both platforms. If that is not simple with the current dependencies, do not add a dependency: mark the claim as read, not tested.
- Add one test per platform that shows what a producer that keeps a writable handle can do after sending. On Linux: writing to the sealed memfd fails. On macOS (`cfg(target_os = "macos")`): a producer that keeps its writable mapping changes bytes the consumer has already mapped, and the consumer sees the change. The manager runs the macOS one. This turns "no kernel write seal on macOS" from a statement into a measurement.
- Mark every remaining XNU statement (`ftruncate` once, `write(2)` gives `ENOTSUP`, `PSHMNAMLEN`, `RLIMIT_NOFILE`) as **read**, with where it was read, unless a test in the crate shows it.
- Replace "microsecond window" with a statement that the window is not measured and that a descheduled producer widens it.

**Resolution:** fixed in 25c4423: added `shm_fd_mprotect_write_rejected` (using `memmap2::Mmap::make_mut` -> `mprotect(PROT_READ | PROT_WRITE)` with no new dependency, asserting `PermissionDenied` on both platforms), `producer_kept_fd_cannot_mutate_sealed_memfd` (Linux, asserting `write`/`ftruncate`/`map_mut` fail on a kept sealed memfd), and `producer_kept_mapping_can_mutate_consumer_view` (`#[cfg(target_os = "macos")]`, asserting a producer's kept writable mapping mutates the consumer's read-only view live; compile-checked for `aarch64-apple-darwin`); updated `FINDINGS.md` to mark remaining XNU claims (`ftruncate` once, `write(2)` -> `ENOTSUP`, `PSHMNAMLEN`, `RLIMIT_NOFILE`) as read with sources, replace "microsecond window" with an unmeasured preemption-widened window, and refresh the `unsafe` inventory.

### R11. Numbers and explanations with no quoted evidence

`FINDINGS.md:8-11`, `:33-35`, `:51-54`, `:110-125`, `:173`.

- The transit and send ranges in the summary table cannot be traced: the excerpts for runs 1 to 3 cut those columns off.
- The `3,262.7 MB/s` and `193.5 µs` figures and the `~45 µs` page-fault cost come from code that is not committed.
- "16" and "256 minor page faults per batch", "TLB shootdown" and "tmpfs page reclamation" are explanations, not measurements: nothing counts faults.
- The RAM, CPU topology, socket limits and `ulimit` values have no quoted command output.
- `Cargo.toml` does not pin exact versions: it gives compatible ranges and `Cargo.lock` holds the resolution.

After the code changes, run the gate at least five times at the final commit and quote all five outputs in full. Build every range in `FINDINGS.md` from those quoted runs only. Quote the commands that produced the machine facts. Delete figures from uncommitted code, or label them "not reproducible from this commit". Label each explanation as an inference.

**Resolution:** fixed in f3d64f6: quoted verbatim command output for host OS/CPU/RAM/toolchain/sysctl/`ulimit -n`/`aarch64-apple-darwin` check, ran `cargo test --release -- --nocapture` 5 full consecutive times and quoted all 5 outputs uncut in `FINDINGS.md`, rebuilt every summary range strictly from those 5 quoted runs (will be refreshed again after the final unit test in R15), deleted all uncommitted-code figures (`3,262.7 MB/s`, `193.5 µs`, `~45 µs`) and unmeasured fault-count/TLB claims, labelled causal explanations explicitly as inferences, and corrected `Cargo.toml` to compatible SemVer ranges resolved by `Cargo.lock`.

### R12. Larger batches do not give zero-copy on the producer side

`FINDINGS.md:36`, `src/scm_rights_shm.rs:362-374`, `:698-718`. A larger batch changes neither the producer's `write` copy nor the per-frame map and unmap.

Say that larger batches might spread the per-batch cost, and that removing the producer's copy or the per-batch mapping needs a different design that this prototype did not test.

**Resolution:** fixed in ec2656c: replaced the larger-batch implication in `FINDINGS.md` to state that larger batches might spread per-batch overhead, whereas removing the producer's copy (1x on Linux, 2x on macOS) or the consumer's per-batch `mmap`/`munmap` requires a different design that this prototype did not test.

### R13. State the producer's copies and the back-pressure rule plainly

`src/scm_rights_shm.rs:250-254`, `:279`, `:333`, `src/socket_util.rs:17-21`.

- "Zero-copy" is true of the consumer's decode only. The producer copies once on Linux (`write` into the memfd) and twice on macOS (encode into a `Vec`, then copy into the mapping). Put that in the verdict table, not only in the prose.
- `scm_rights_shm` back-pressure counts messages, not bytes: a 36-byte control message stands for a batch of any size, so the shared memory in flight is bounded only by how many messages the control socket holds. Say so, say that a slow consumer was not tested, and list it under what could not be tested.
- The benchmark has one producer and re-sends one pre-built batch. Say that a multi-producer throughput run and fresh batches were not tested.

**Resolution:** fixed in 7aef609: put consumer-only zero-copy and producer copy counts (1x Linux `write`, 2x macOS `Vec` + `mmap_mut`) directly in the verdict table, stated plainly that `scm_rights_shm` back-pressure counts 36-byte control messages rather than Arrow bytes, and listed slow-consumer behavior, contended multi-producer throughput, and fresh non-reused benchmark batches under `## What Could Not Be Tested Here`.

### R14. Qualify the verdicts until the fixes are in, then restate them

`FINDINGS.md:22-27`. After R1 to R9, restate each verdict from the new evidence. Give the `>1 GB/s` verdict per transport, per batch size and per platform row, and say "builder-measured, remote Linux VM" on every remote number. Where one run in five falls under 1 GB/s, the honest word is "partly", with the count.

**Resolution:** fixed in fe55211: restated all verdicts in `FINDINGS.md` per platform (remote Linux VM vs. macOS Apple Silicon compile-checked only, leaving `## Local macOS results` out), per read mode (`page_probe` and `full_read`), per transport, and per batch size, quoting `transit` p50 and p99, labelling every remote figure "builder-measured, remote Linux VM", and marking every cell with `< 5/5` runs `>= 1 GB/s` as **Partly (k/5 runs >= 1 GB/s)** (will refresh counts after the final R15 commit's 5 runs).

### R15. The 64-byte guarantee comes from the prototype's check, not from `.with_require_alignment(true)`

`src/ipc.rs:47-55`, `:138-142`, `FINDINGS.md:25`. Measured by the manager on local macOS in a scratch copy: with `framed_stream` landing the Arrow bytes 8 past a 64-byte boundary and the base-pointer check at `src/ipc.rs:49` disabled, `StreamDecoder::new().with_require_alignment(true)` decoded the `Int64` and `Float64` batch without error. Only the prototype's own post-decode check failed, with `col 0 buffer[0] pointer ... is not 64-byte aligned`. The manager's inference, not measured beyond those two types: the flag enforces each type's own alignment (8 bytes here), not 64.

Verdict 2 in `FINDINGS.md` reads as if the flag gives the 64-byte property. Say instead that the flag rejected a 1-byte shift (the existing unit test) and accepted an 8-byte one, and that the 64-byte property is enforced by this crate's own pointer checks. Add a unit test that pins this: an IPC buffer at 8 mod 64 passed straight to a `StreamDecoder` with the flag set decodes without error, while `decode_single_batch_aligned` rejects it.

**Resolution:** fixed in 33621cc and 3f86b5e: added `ipc::tests::require_alignment_accepts_8_mod_64_while_crate_rejects_it` in `src/ipc.rs` pinning that `StreamDecoder::new().with_require_alignment(true)` decodes an `8 mod 64` `Int64`/`Float64` buffer without error while both `verify_batch_buffers` and `decode_single_batch_aligned` reject it; updated Verdict 2 and API notes in `FINDINGS.md` to attribute 1-byte rejection to Arrow's flag and the 64-byte guarantee to this crate's own pointer checks; re-ran `cargo check --tests --target aarch64-apple-darwin` and 5 full consecutive runs of `cargo test --release -- --nocapture` at final code commit `33621cc` and refreshed all 5 verbatim outputs, summary ranges, and verdict counts in `FINDINGS.md`.

### R16. Follow-up after `8489c48`: on Linux the unpaced kill is not yet shown to land during a write

Added by the manager after reading `8489c48` and running the gate five times on macOS at code commit `33621cc`.

`tests/p2_uds_ipc.rs` `run_sigkill_unpaced_rounds`, `FINDINGS.md:64`. The point of R1 was evidence that the kill interrupts an active write. The two platforms disagree:

- Remote Linux VM (builder-measured, five runs): `framed_stream` kills left a partial frame in 1 of 100 (`365,440` bytes, run 3).
- Local macOS (manager-measured, five runs at `33621cc`): `framed_stream` kills left a partial frame in 97 of 100, every one `235,432` bytes.

So on Linux the victim's state at the kill is unknown, and the Linux verdict for "killed while actively writing" still rests on the paced round, where the victim sleeps between chunks.

On Linux only (`cfg(target_os = "linux")`), measure it:

- Immediately before `kill_process` in the unpaced round, read `/proc/<victim pid>/syscall` and the state field of `/proc/<victim pid>/stat`.
- Tally over the 20 rounds how many kills found the victim inside `sendmsg`, `sendto` or `write`, how many running in user space, and how many anywhere else, and print the tally in the `[sigkill_unpaced]` line. If `/proc/<pid>/syscall` cannot be read in this VM, print that and the error instead: do not guess.
- Also print how many complete victim frames arrived after the kill.
- Change no assertion and nothing in the benchmark.

Then, in `FINDINGS.md`:

- Explain from that evidence why Linux shows almost no partial frames, with each statement labelled measured or inferred. If the evidence does not explain it, say it is unexplained.
- Restate the Linux crash-isolation evidence accordingly: how many of the 100 unpaced kills were measured inside a send system call.
- Say that in the unpaced round the consumer sleeps 3 ms after each victim batch (`tests/p2_uds_ipc.rs:1278-1280`) and why. It is not disclosed today.
- Keep the five quoted benchmark runs at `33621cc` exactly as they are. Add a short section that quotes only the `[sigkill_isolation]` and `[sigkill_unpaced]` lines from five runs at the new commit, and state that the new commit changes only this Linux-only diagnostic.

**Resolution:** fixed in 460bfdf and 064a598: added a `#[cfg(target_os = "linux")]`-only diagnostic in `run_sigkill_unpaced_rounds` (`460bfdf`, no assertion/benchmark/macOS changes; `cargo check --tests --target aarch64-apple-darwin` passed with 0 warnings) reading the victim's `producer_child_` worker thread `/proc/<pid>/task/<tid>/{syscall,stat}` immediately before `kill_process` (resolving past `libtest`'s main thread blocked in `futex(202)`) and tallying post-kill complete victim frames; across 5 runs (100 kills/transport) at `460bfdf` on this Linux VM, `framed_stream` measured `100/100` kills inside `sendmsg` (`syscall 46`, `stat={S:100}`), `0/100` `running`, `0/100` `other`, `0/100` partial frames, and `453` post-kill complete frames (`3–7`/round), while `scm_rights_shm` measured `0/100` in a blocked send syscall, `100/100` `running` (`stat={R:100}`), `0/100` partial frames, and `3,197` post-kill complete frames (`27–39`/round); updated `FINDINGS.md` (`064a598`) to restate Verdict 1 with those 100-kill counts, disclose the consumer's 3 ms pre-kill sleep (`tests/p2_uds_ipc.rs:1467-1469`, `:1278-1280` at `33621cc`) and why, explain the near-zero Linux partial-frame rate with measured/inferred labels and a verbatim standalone `FIONREAD`/`wchan` kernel probe showing Linux `sock_alloc_send_pskb` completing the remaining `954,184` B of the in-progress frame upon `SIGKILL` wakeup when `1..4` frames have been drained below `sk_sndbuf` without waking `unix_write_space`, and quote only the `[sigkill_isolation]`/`[sigkill_unpaced]` lines from 5 runs at `460bfdf` while leaving all 5 verbatim runs at `33621cc` untouched.

## Appendix: the independent reviewer's report, verbatim

Codex `gpt-6-astra`, read-only, at `5c9bfc2`. Paths are relative to `prototypes/p2_uds_ipc/`.

Paths below are relative to `prototypes/p2_uds_ipc/`. This is a static review; I did not modify files or run the prototype.

1. **The kill is not proven to interrupt an active write — blocks the verdict.**

   **Weaker than claimed.** In `src/framed_stream.rs:158–169` and `src/scm_rights_shm.rs:163–175`, the first send finishes, the marker is emitted, and the producer sleeps before sending another chunk. The delays are 8 ms and 12 ms respectively (`tests/p2_uds_ipc.rs:318–336`).

   The intended kill point is therefore between chunks, typically during sleep. Reading alone cannot determine the actual instruction executing when SIGKILL lands; nothing asserts that it is inside `send`. For SCM_RIGHTS, the Arrow payload is already completely written and protected, and the producer has closed its fd; only metadata remains in flight.

   Replace the “mid-write” claim in `FINDINGS.md:24` with: “We killed a producer during a deliberately paced, incomplete message; interruption inside a send syscall or shared-memory population was not demonstrated.”

2. **The 20-second timeout does not bound the whole test — blocks the verdict.**

   **Fails the strict-bound requirement.** The deadline starts after spawning (`tests/p2_uds_ipc.rs:553`). Receive expiry fails appropriately, but `child2.wait()`, `stdout_watcher.join()`, and survivor `wait()` calls have no deadline (`:660–678`). EOF processing additionally gets a separate two seconds.

   A survivor that sends its final expected batch and then stalls before exiting can leave the test blocked indefinitely. Receive/decode work also is not interrupted by the polling deadline; deadline enforcement lives in `src/socket_util.rs:131–147`.

   Smallest fix: apply one deadline through receipt, EOF processing and child reaping, with bounded `try_wait` polling and a cleanup guard that kills/reaps children on failure. Until then, replace “never deadlock … within the 20 s timeout” with a claim limited to the receive loop.

3. **Survivors can finish sending before the kill and still pass — blocks the verdict.**

   **Weaker than claimed.** `surviving_at_kill` records batches the parent has decoded, not batches the children have sent (`tests/p2_uds_ipc.rs:593–596`). The assertion only requires **one** received count below 60 (`:689`).

   All three survivors could finish sending into socket queues while the parent is delayed, then the parent could kill the still-paced victim with survivor receive counts below 60. The 3 ms sleeps make overlap likely, not guaranteed.

   Smallest fix: require each survivor to send a designated batch after a post-kill release, and verify receipt. Otherwise say: “Survivor batches remained unread at kill time; continued producer activity was not established.”

4. **Benchmark producers get an unmeasured head start — weakens the verdict.**

   **Weaker than claimed.** After sending warmup, the child immediately starts measured sends (`tests/p2_uds_ipc.rs:377–386`). The parent starts its timer only after receiving, checking and dropping warmup and allocating latency vectors (`:789–806`). There is no start acknowledgement.

   For framed streaming, advance is limited by the effective bulk socket capacity, with 4 MiB requested, plus a batch being prepared/sent. SCM_RIGHTS queues only a 16-byte header plus 20-byte metadata per batch: the requested 32 KiB control buffer represents roughly 910 such messages before kernel accounting, potentially referencing far more Arrow data. Actual limits cannot be calculated from these requests: socket-setting failures are ignored and effective capacities are never read (`src/socket_util.rs:15–21`, `:50–61`).

   The parent timer includes receive/decode, checks, page probes and batch drops; it excludes setup, batch construction, warmup, child reaping and parent percentile sorting.

   Smallest fix: start the parent timer before releasing the child’s measured loop. Until then, label results “receiver-window throughput with unmeasured producer advance.”

5. **Exact survivor assertions cover an expected prefix, not every delivery — weakens the verdict.**

   **Weaker than claimed.** The vectors must equal `0..60`, and every received row’s values and nullable tags are checked (`tests/p2_uds_ipc.rs:175–223`, `:711–730`). Missing, reordered, duplicated or value-corrupted batches **within that consumed prefix** fail.

   However, receiving stops once those counts are reached (`:560–566`). Later pumping can queue additional complete frames without examining them (`:669–674`; `src/framed_stream.rs:437–439`; `src/scm_rights_shm.rs:669–671`). A trailing duplicate can therefore go unnoticed. Schema names, metadata and nullability are also not compared by `verify_isolation_batch`.

   Smallest fix: drain through all producer EOFs under the deadline, reject additional batches, and compare the complete expected schema.

6. **Orphan-fd closure is implemented but not asserted — weakens the verdict.**

   **Weaker than claimed.** The incomplete SCM_RIGHTS frame owns an `OwnedFd` (`src/scm_rights_shm.rs:438–448`), and removing its connection drops that descriptor (`:687–692`). The inspected code therefore closes it through ownership.

   The test asserts truncation counters and `live_mappings() == 0` (`tests/p2_uds_ipc.rs:697–709`). The orphan was never mapped, so the mapping counter says nothing about its fd. An fd leak could leave these assertions green.

   Smallest documentation correction: “The test asserts truncated-frame disposal; orphan-fd closure follows from `OwnedFd` destruction and is not independently checked.”

7. **The consumer probes pages rather than scanning 1 GiB — weakens the verdict.**

   **Weaker than a full-consumption interpretation.** It reads one row every 512 rows plus the last row, in both columns (`tests/p2_uds_ipc.rs:819–842`). This exercises mapped pages but checks only about 0.2% of values. Corruption elsewhere is invisible to this benchmark.

   Framed transport must copy every payload byte through the socket receive path; SCM_RIGHTS avoids that copy and the benchmark does not subsequently scan every value. The same prebuilt batch is reused, with one producer and an immediately draining consumer (`:374–385`, `:777`). These are favorable conditions compared with fresh batches, concurrent producers or a busy sink.

   Blocking socket sends **do** provide kernel back-pressure; application-level back-pressure and slow-consumer behavior are not tested.

   Add: “Throughput measures repeated hot-input IPC with sparse page probes, not a full Arrow scan or a contended multi-producer workload.”

8. **Only transit latency represents send-to-delivery latency — weakens the verdict.**

   **Weaker than an unqualified “per-batch latency.”** The three metrics have different boundaries:

   - `recv`: entry to consumer receive through decoded-batch return, excluding the subsequent page probes and drop (`tests/p2_uds_ipc.rs:808–845`).
   - `send`: producer call duration, including preparation inside `send` and socket blocking, but not consumer delivery (`:383–386`).
   - `transit`: shared monotonic timestamp before sending through decoded-batch return, including serialization and queueing (`:384`, `:813–848`).

   Quote **transit p50/p99** for send-to-decoded-batch latency. None measures latency through consuming the batch’s pages. That distinction particularly matters for lazy shared-memory mapping. The comparison using framed `recv p50` against SCM_RIGHTS `send p50` in `FINDINGS.md:33` is not a like-for-like latency comparison.

   Smallest fix: define all three boundaries and use transit consistently; add a timestamp after page probes if consumption latency is intended.

9. **The macOS protection test proves less than the write-up says — weakens the verdict.**

   **Fails the claimed test coverage.** `FINDINGS.md:144` says the test directly establishes that `mprotect` cannot make the mapping writable. `shm_fd_rejects_writable_mmap` only attempts `map_mut` and checks for any error (`src/scm_rights_shm.rs:963–970`). It never calls `mprotect`, checks its errno, or tests repeated `ftruncate`.

   The implementation does reopen read-only, unlink, populate through the writable mapping, and drop its writable handles before sending (`:318–338`). That establishes this producer’s discipline, not a kernel write seal. “No writable handle anywhere” (`FINDINGS.md:146`) also exceeds what closing this producer’s handles establishes.

   Replace the test claim with: “The test checks rejection of a writable mapping; the stated XNU `mprotect` and repeated-truncation behavior remains unverified here.”

   A kill between creation and unlink leaves the named object behind: `UnlinkGuard` cannot run after SIGKILL. `FINDINGS.md:151` correctly acknowledges this, although its “microsecond window” is not measured or bounded against descheduling.

10. **Several numbers and explanations lack traceable evidence — weakens the verdict.**

    **Fails complete traceability.** I could not trace these to code or quoted output:

    - The complete **transit-p50 and send-p50 ranges** in `FINDINGS.md:51–54`: earlier-run excerpts at `:110–125` omit both metrics.
    - The earlier **3,262.7 MB/s / 193.5 µs** baseline and the approximately **45 µs** cost attributed to page faults (`:35`).
    - Exactly **16 or 256 minor page faults per batch** (`:33–34`). The benchmark counts neither faults nor their cost; touching pages does not establish one fault per page.
    - RAM, detailed CPU topology, socket/fd limits and compiler-version details (`:8–11`): they are attributed to a machine, but no supporting command output is quoted.

    Append the missing captures or identify these as unverified reports/inferences. Machine attribution itself is present and consistent.

    Separately, `FINDINGS.md:173` incorrectly calls the manifest versions exact pins: `Cargo.toml:10–17` uses compatible version ranges; `Cargo.lock` supplies the exact resolution.

11. **Larger batches do not establish zero-copy production — note.**

    **Fails as written.** `FINDINGS.md:36` suggests larger batches can achieve zero-copy at both ends without per-batch mapping teardown. Increasing batch size changes neither the producer’s `write` copies (`src/scm_rights_shm.rs:362–374`) nor the consumer’s per-frame mapping and destruction (`:698–718`, `:60–65`).

    Replace with: “Larger batches might amortize per-batch overhead; eliminating producer copies or per-batch mappings requires a different, untested implementation.”

Checked and found sound:

- **Holds — real processes and transfer volume.** Producers re-execute `current_exe()` using `Command::spawn` (`tests/p2_uds_ipc.rs:395–416`). Each benchmark case sends exactly 1 GiB of column values: 16,384 × 64 KiB or 1,024 × 1 MiB, plus warmup (`:769–771`, `:902–904`).

- **Holds — truncation is asserted, not merely logged.** Killing requires observed partial bytes; the victim must die from signal 9; exactly one truncated frame must be discarded (`tests/p2_uds_ipc.rs:585–600`, `:660–707`). A kill before **any** consumer partial frame cannot pass that guard. With the current fixtures, a fully transmitted victim cannot satisfy the final truncation assertion. The pre-kill counters are aggregate, however, rather than explicitly associated with child #2.

- **Holds — alignment and nonvacuous consumer zero-copy.** Both transports call the decoder containing `.with_require_alignment(true)` and a 64-byte input-address guard (`src/ipc.rs:47–55`). Framed input uses an aligned allocation and padded offset (`src/framed_stream.rs:482–488`, `:537–538`); shared memory starts at the mapping base. Buffer checks cover validity buffers and require nonempty coverage; shared-memory checks enforce full buffer containment within the mapping (`src/ipc.rs:90–117`, `:133–152`). The shifted-input test exercises the strict decoder itself (`:189–205`). Silent realignment cannot satisfy these shared-memory pointer checks.

- **Holds at the destructor level — mapping lifetime.** The tests assert `0 → 1 → 0` around batch ownership (`src/scm_rights_shm.rs:923–944`). `OwnedMmap::drop` drops the actual `Mmap` before decrementing (`:60–65`); this is meaningful lifetime evidence, though not an independent OS-level check that the address became unmapped. These checks are enabled on both platforms; the supplied runtime transcript establishes Linux execution only.

- **Holds — Linux seals and disclosed producer copies.** Seals are applied before sending (`src/scm_rights_shm.rs:138–140`, `:259–262`), verified during consumer mapping, and explicitly checked by the unit test (`:722–731`, `:973–981`). Linux still copies into the memfd; macOS additionally uses scratch storage and copies into its writable mapping. `FINDINGS.md:36` and `:134–138` disclose these paths.

- **Holds on successful runs — benchmark isolation.** The parent mutex serializes crash and throughput tests, and successful crash cases reap their children (`tests/p2_uds_ipc.rs:463`, `:676–684`, `:893`). Failure paths lack equivalent cleanup, so this guarantee does not extend to failed cases.

- **Holds — unsafe inventory and numerical threshold interpretation.** All five local `unsafe` blocks appear in `FINDINGS.md:163–166`. The quoted throughput supports the narrower reported Linux results: SCM_RIGHTS exceeds decimal 1 GB/s in all four runs; framed 1 MiB falls to 848 MB/s (`FINDINGS.md:118`). Consequently, the full “both sustain >1 GB/s” hypothesis does not hold across the reported runs, even before the methodological limitations above.