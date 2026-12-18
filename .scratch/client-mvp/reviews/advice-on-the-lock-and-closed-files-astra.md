# Advice on the core's lock and on closed files: Astra

Asked on 2026-12-18 by the planning session, after the maintainer asked why the core has a lock and whether a closed file should go on a queue the pusher takes from. This is advice, not a decision: the maintainer decides both. It was given at commit `96d959d`, from reading. Neither adviser built or measured anything.

- **Adviser:** Astra (Codex, `gpt-6-astra`, high reasoning effort, read-only), in its own copy of the repository's documents. The copy was unchanged afterwards (hashes compared).
- **The text below is the adviser's, word for word,** but for the targets of its links, which pointed into its copy and now point into this repository. A link into `WORK/draft-branch/` leads nowhere here: those were five files of the maintainer's draft branch `mvp/build-the-client` (`queue.rs`, `push_line.rs`, `writer.rs`, `maintenance.rs`, `client.rs`), given as a worked example of several locks and not compared with this plan.
- **What became of it:** `CONTEXT.md`, "The maintainer's answers on the lock, closed files, ticket wording and PR 68".

## The brief

The adviser was told: "You are an adviser. This folder is a copy of a repository's documents. Read AGENTS.md first. Take most care over what the records require, allow and leave open." Then:

> This is a request for advice on two open design choices, not a review of finished work. The maintainer raised both while reading a picture of the plan, in these words: "why is there a lock at all? Shouldn't the data writer thead be handling closing and switching to a new DB file and while it is doing that it is not consuming from the queue? Also, shouldn't the now closed duckdb file be added to another queue (the qeueue that the "pusher" will pull from)?" Read `.scratch/client-mvp/CONTEXT.md`, the section "The maintainer's questions on the core's lock and on a queue of closed files", for what was answered. No product code exists on this branch. The maintainer decides both; your advice goes to them with the question.
>
> Read: `.scratch/client-mvp/plan/plan.json` (parts "core" and "runtime", and the components `core.*`, `runtime.*`, `ports.*`), tickets 03, 07, 08, 10, 14 and 22 under `.scratch/client-mvp/issues/`, `docs/decisions/0013-client-mvp.md`, `docs/specs/transect-client.allium`, and `.scratch/client-mvp/research/01-rust-building-blocks.md` (question 5) and `03-how-comparable-clients-are-built.md`. WORK/draft-branch/ holds five files from a separate draft branch by the maintainer, which is NOT part of this plan and has not been compared with it: it took a different shape (a queue with its own lock and condition variable, a process-wide push line with its own). Use it only as a worked example of the second option below.
>
> A. How the core's memory is shared between threads. The threads are: any number of host threads calling write(), one data writer for each run, one pusher for each process, one sweeper in a sweeping run, and whoever takes a diagnostics snapshot. The options:
>   A1. One lock around one state machine: an event goes in, the state changes in one step, work comes out (the plan: ticket 03's criterion, `runtime.*`).
>   A2. Several locks, one for each part (queue and counters; files and the push line; claims).
>   A3. One thread owns the state and the others send it messages.
>   Judge each against what is adopted: a write never blocks on I/O and returns its one outcome, counted once; the queue's two limits, rows and bytes, with eviction from the other table that holds most; a snapshot whose counters balance; the specification's statement that a rule and the rules that answer it are one step; the invariants that a test rig is to check after every step; the gates (no unsafe, no panic family, 90% line coverage); a forked child that must never wait on a lock a vanished thread held (tickets 07 and 22); and decision 0013's "What would reopen this" (one database, one writer and one pusher for many processes must stay possible). Name the rules and invariants that span two parts, so that A2 would need an order of locks or A3 a reply. Say what each option costs under many host threads writing at once, and whether anything here has been measured.
>
> B. How a closed file reaches the pusher. The options:
>   B1. The pusher asks the core what to push next, and the core chooses from what it knows of the files (the plan).
>   B2. The data writer also puts each closed file on a queue that the pusher takes from.
>   B3. B1, plus a wake-up from the writer to the pusher when a file is sealed.
>   Judge each against `BeginPushFile` (the oldest eligible file, claims taking turns), `DeleteOwnFileAtLimit`, `FailPush` and the retry wait, files a sweeper finds on disk, a final push at shutdown, and `PushingNeverHoldsUpStoring`. The plan says only that the pusher "wake[s] for the retry wait": say what else must wake it, what the plan leaves unsaid, and the smallest addition that would say it, and in which ticket.
>
> C. For each of A and B: must it be decided before its ticket starts (ticket 03 for A, ticket 10 for B), or can the ticket go ahead and the choice be changed later at small cost? List, without editing anything, which sentences of which tickets or of plan.json would have to change under each option.
>
> Give for each of A and B: your recommendation in one sentence; the reasons, each labelled "read" (with file and line or rule) or "measured" (and by whom); what evidence would change your mind; and what you could not check. Where you lean on another system, give its authors' stated reason and say whether that reason fits this client: a comparable without a stated reason informs and does not justify. Do not present as settled anything decision 0013 or the specification leaves open. Change no file.

## The advice

**For A, I recommend A1 for the initial implementation: one atomic core step under one lock, with every DuckDB, filesystem and network operation outside it, subject to the maintainer’s decision before ticket 03.**

**For B, I recommend B3: retain core-selected work and add a reliable wake-up when sealing a file—or another transition—makes work eligible.**

The maintainer is right about closing: the writer performs the close itself and consumes no batch while doing so. The lock protects shared bookkeeping used by callers, workers and diagnostics; it does not serialize the writer against itself inside DuckDB. The context explicitly records both choices as open, and retracts the earlier assertion that a second queue was excluded. **read:** [CONTEXT.md:234](../../../.scratch/client-mvp/CONTEXT.md:234).

**A: why I lean toward one lock**

**read:** The specification requires a rule and its responding rules to form one uninterrupted step, with invariants checked between steps. This is an adopted **Derived working default**, not a requirement to use a mutex. A1 implements that boundary directly; A2 and A3 can implement it too. [Specification:1277](../../../docs/specs/transect-client.allium:1277), [decision 0013:100](../../../docs/decisions/0013-client-mvp.md:100).

These are the principal operations crossing the proposed subdivisions. Rule and invariant names below refer to that specification.

| Operation | Parts that must agree within a step | Relevant rules and invariants |
|---|---|---|
| Admit or evict a row | Handle/run lifecycle, writer status, queue, positions, counters and failure episodes | `RefuseRowWhenQueueFull`, `AcceptRowByEvicting` → `EvictQueuedRow`, `AcceptRow`; `QueueDepthWithinCapacity`, `QueueBytesWithinLimit`, `PositionsAreUniqueWithinARun`, `PositionsWereAssigned`; `Writing.EveryWriteIsCountedOnce` |
| Take and settle a batch | Queue/in-hand rows, current file, writer status, stored/lost counters; keyed replacement when added | `TakeBatch` → `TakeRow`, `StoreBatch`, `StoreBatchAndRecover`, `FailBatch`, `FailAnotherBatch`; `CountersMatchTheRows`, `EveryLossIsCountedOnce`, `OneStoredValuePerSlot`, `NewerStoredValueReplacesOlder` |
| Reserve a push, recovery or deletion | File eligibility and busy status, active claim, run lifecycle, process-wide push slot and retry state | `BeginPushFile`, `BeginOpenFile`, `BeginDeletingFile`; `OneClaimPerLocation`, `AtMostOnePushPerProcess`, `AtMostOneDeletePerRun`; the mutually excluding `File.is_busy` guards |
| Complete a push or deletion | Claim reservation, file state, process retry/turn, positions, counters and warnings | `ConfirmFile`, `FailPush`, `DeleteFinishedFile` → `PurgeFileRow`, `DeleteOwnFileAtLimit` → `LoseStoredRow`, `DeleteSweptFileAtLimit`; `PurgedRowsWereConfirmed`, `NothingWaitingIsConfirmed`, `CountersMatchTheRows`, `EveryLossIsCountedOnce`, `RetryWaitWithinBounds` |
| Stop a writer or run | Admission, queued/in-hand rows, files, outstanding reservations, claims and final log totals | `DataWriterDiesUnexpectedly`, `BeginClosing`, `ShutdownLimitExpires`, `CountStuckDelete`, `FinishClosing`, `ReleaseClaim`; `EveryLossIsCountedOnce`, `CountersMatchTheRows`, `OwnClaimHoldsWhileRunIsLive` |
| Take diagnostics | All contributing counters and the queue/row state they describe | `Diagnostics`, `RunDiagnostics`, `CountersMatchTheRows`, `EveryLossIsCountedOnce`; `core.counters` explicitly promises a consistent snapshot |

For example, removing rows from the queue and updating their accounting in separate observable steps would allow a snapshot to see rows missing from both places. Likewise, selecting a pushable file and reserving it separately would leave a window for deletion. A2 needs coordinated locking or an equivalent atomic publication protocol across these boundaries; merely making each collection thread-safe is insufficient.

| Option | Assessment and cost with many simultaneous writers — **read-based judgment, not measured** |
|---|---|
| **A1: one lock** | Simplest correspondence between the specification, implementation and deterministic rig. All callers serialize their state-changing steps, including callers unrelated to a worker completion or snapshot. Eviction and copying a large snapshot can extend the critical section; a descheduled lock holder delays others. Keeping I/O outside the lock prevents I/O-duration stalls, but does not prove low lock latency. |
| **A2: several locks** | Can let independent admission and file-management work proceed concurrently. However, callers writing to the same run still contend on its shared queue, limits, positions and accounting. Cross-part operations need a documented lock order, reservations and a consistent snapshot protocol. That complexity is justified if measurements show useful independent work being held up by A1; the documents do not establish that yet. |
| **A3: one state-owning thread** | Preserves atomic transitions naturally and keeps mutable state private. It must be a coordinator that delegates I/O: making the blocking DuckDB writer the sole state owner would make admission wait behind stores and closes. Host calls need replies establishing their actual admission outcomes; snapshots need a coherent reply; workers need reservation decisions before starting effects. Under contention, mailbox operations, scheduling and replies replace mutex contention, while one coordinator still serializes decisions. A bounded mailbox introduces another capacity/wait decision; an unbounded one introduces another accumulation point. Neither may silently alter the adopted row-loss policy. |

**read:** The dual queue limits make coordination unavoidable. A write can require repeated eviction from the other table currently holding most, until **both** limits fit. If the arriving table is tied for most in an exceeded dimension, it is refused. Queue state and its accounting therefore belong in one admission transaction even under A2. The research’s `Mutex<QueueState>` recommendation supports that narrower conclusion; it does **not** establish that the entire core needs one lock. [Ticket 14:33](../../../.scratch/client-mvp/issues/14-a-full-queue.md:33), [research 01:222](../../../.scratch/client-mvp/research/01-rust-building-blocks.md:222).

**read:** “Exactly one outcome” is the core’s decision, not a proposed Python return value: `Writing.NeverFailsNeverBlocks` says a write returns nothing, with the specified closed-handle exception. Consequently, sending an undecided write to an actor and returning immediately would not satisfy the requested synchronous decision boundary. Also, `core.admission`’s sentence **“No I/O, so it cannot block”** proves too much: a mutex acquisition or actor reply can wait without doing I/O. The plan should distinguish no waiting for I/O or queue space from any stronger latency or wait-free claim; this advice does not silently weaken the specification. [plan.json:168](../../../.scratch/client-mvp/plan/plan.json:168), specification `Writing.NeverFailsNeverBlocks`.

**read:** Fork safety is a condition on **all three** options. The child must identify inherited state before touching synchronization that a vanished thread could own. A2 expands the lock inventory; A3 also introduces a vanished coordinator and potentially locked channels or reply waits. Changing to messages does not solve fork safety. The child path must still preserve the required tables/handles, count discards and avoid inherited worker teardown waits. Tickets 07 and 22 explicitly require evidence, including deliberate lock-holding if a test hook permits it. [Ticket 07:40](../../../.scratch/client-mvp/issues/07-a-production-run-and-its-folder.md:40), [ticket 22:34](../../../.scratch/client-mvp/issues/22-a-forked-host.md:34).

**read:** All three can use safe Rust and meet the panic restrictions. A1 has the smallest synchronization surface to exercise, but 90% line coverage and a sequential rig do not prove absence of deadlocks, missed wakes or bad interleavings. A2 needs concurrency tests around its cross-part transactions; A3 needs them around request/reply, lifecycle and worker completion. Poisoned locks and disconnected channels need invariant-preserving handling, rather than panic-based shortcuts.

**read:** The future shared database/writer/pusher does not select A3 today. A1 and A2 can live inside that future owning process, while its external boundary receives rows. The important constraint is to keep host submission and effect execution separable from process-local synchronization. A3 resembles the future communication shape, but implementing IPC or a shared-service lifecycle now would go beyond the adopted MVP. [Decision 0013:404](../../../docs/decisions/0013-client-mvp.md:404).

The draft illustrates A2 concretely: `Queue` combines backlog, in-hand accounting and statistics under its mutex; `Maintenance` has a separate run gate; `Line` holds process-wide turns, an in-flight slot and retry state under another mutex. Its maintenance callbacks enter queue accounting and update line readiness, showing why several locks still need cross-part coordination. This is **read**, solely as a worked example—not a conformance finding or evidence of performance. [queue.rs:97](../../../WORK/draft-branch/queue.rs:97), [maintenance.rs:124](../../../WORK/draft-branch/maintenance.rs:124), [push_line.rs:9](../../../WORK/draft-branch/push_line.rs:9).

For external comparisons, **read:** the supplied research quotes str0m’s authors preferring exclusive mutable access to lock-heavy state, and describes their strict mutate-then-drain contract. That supports keeping the transition engine exclusively mutable; it does not decide how this client’s many host threads obtain access. Cadence’s authors changed a test recorder to channels because assertions while holding its mutex poisoned it. That reason fits avoiding assertions/user callbacks under a held guard, not adopting an actor for Transect’s whole core. [Research 03:202](../../../.scratch/client-mvp/research/03-how-comparable-clients-are-built.md:202), [research 03:437](../../../.scratch/client-mvp/research/03-how-comparable-clients-are-built.md:437).

**measured:** Neither I nor the supplied research measured A1/A2/A3 throughput, lock hold times, admission tail latency or snapshot interference. Gemini 4 Neon’s research measured dependency/source properties; ticket 34 measured a small storage module and concurrent processes, not this shared-state contention problem.

I would change my A recommendation if representative many-host-thread tests showed unacceptable admission latency attributable to the central lock, and A2 or A3 materially improved it while preserving the same outcomes and snapshots. A failure of ticket 07’s fork check would also require revisiting the shape. I could not check either condition without an implementation; the five draft files also omit supporting modules and most tests.

**B: why I prefer selection plus notification**

**read:** `BeginPushFile` selects the earliest eligible **claim**, then that location’s oldest eligible file. It is not a process-wide FIFO ordered by when writers finish closing files. An earlier unfinished file can prevent a later file in its location from being pushed even when that later file is otherwise ready. After an attempt, the **claim** moves back; a failed file remains its location’s oldest outstanding file. [Specification:2390](../../../docs/specs/transect-client.allium:2390), `File.is_oldest_to_push_for`, `FailPush`.

| Requirement | B1: core selection | B2: writer-populated file queue | B3: core selection plus wake-up |
|---|---|---|---|
| Oldest file; claims take turns | Direct fit. Internal representation remains unspecified. | Needs per-claim ordering and arbitration, or revalidation through the core. A simple global FIFO is insufficient. | Same selection as B1. Notification carries no scheduling authority. |
| Disk-limit deletion | File remains visible to deletion policy until reserved or removed. | Waiting entries need removal or stale-entry detection. Taking an entry must reserve the file against deletion atomically. | Same as B1; changes exposing another candidate trigger reconsideration. |
| Failure and retry wait | Retain file, rotate claim, observe process-wide wait. | Cannot simply append the failed file behind newer files of its location. Must retain/reinsert it in the correct place and preserve the shared wait. | Wake-ups recheck the wait; ordinary seals do not cancel it. |
| Swept files | Disk discovery and recovery update the same selection state. | Writer publication cannot be the only ingress. Sweeper discovery/recovery must publish too, with duplicate handling. | Those transitions also notify. |
| Final push | Completion depends on run/file/claim state. | Queue emptiness alone proves nothing about in-flight pushes, pending recovery or final sweep. | Lifecycle changes wake the scheduler; core rules determine eligibility and completion. |
| Storing independent of pushing | Works if runtime waits and I/O release shared locks. | Enqueue must not wait for pusher capacity or network progress. | A short notification does not wait for receipt or upload. |

These assessments are **read-based judgments** from `BeginPushFile`, `DeleteOwnFileAtLimit`, `BeginDeletingFile`, `FailPush`, `SweeperClaimsLocation`, `BeginClosing`, `EndPushWaitForFinalPush` and `FileMaintenance.PushingNeverHoldsUpStoring`.

B2 is therefore possible. A queue can be the core’s scheduling index, or a queue of candidate identifiers checked against authoritative state. Neither is forbidden. But if it becomes a second authoritative inventory, every deletion, recovery, failure and shutdown transition must keep both inventories consistent. That is additional work without demonstrated benefit.

**read:** The plan’s specific gap is the transition from **idle with no retry timer** to **a newly eligible file**. “Wake for the retry wait” does not cover it. B1 could use polling, but its polling interval and lifecycle responsiveness would need specification in the runtime plan. B3 supplies a direct reason to reconsider work without prescribing a second file inventory. [plan.json:630](../../../.scratch/client-mvp/plan/plan.json:630).

The pusher must reconsider work:

- on startup, including work already available before it starts waiting;
- after sealing, swept-file discovery or recovery makes a file eligible;
- after confirmation, refusal, unreadability or deletion removes a predecessor’s blockage;
- when an outstanding push releases the process slot;
- when the retry deadline expires;
- when closing changes eligibility, particularly when final-push draining finishes;
- when shutdown or final-sweep completion changes what remains to do.

Some are handled by continuing the pusher’s own loop rather than sending a separate signal. Notifications may be coalesced, but the predicate check and entry into waiting must not lose an intervening change.

**read:** Final push cancels the process retry wait when the closing run becomes eligible, through `BeginClosing` or `EndPushWaitForFinalPush`. It still takes its ordinary claim turn and waits for an existing push. It must not gain priority merely because the writer sent a notification. The sweeper retains its own start/interval schedule; it cannot depend on a writer producing a file. Specification `EndPushWaitForFinalPush`, `FileMaintenance.Sweeping`.

The smallest addition belongs in **ticket 10**, mirrored in `runtime.handover`:

> After publishing a state change that can enable push work, including sealing a file, notify the pusher without waiting for it. The pusher rechecks core-selected work before sleeping and after notification or a deadline, using a wait protocol that cannot lose a change between the check and sleep. A notification does not override retry, claim-order, file-reservation or shutdown guards.

Add a test where an idle pusher has no retry timer, the writer seals a file at the check-to-sleep boundary, and the file is pushed. Also test that a blocked push does not stop storing. Later tickets extend the same mechanism for sweeping/recovery, shutdown and retry.

This does **not** move retry implementation into ticket 10: its explicit interim unsuccessful-attempt behavior remains until ticket 16. Nor does it choose the still-open owner of finished-file deletion or own-file recovery. **read:** [ticket 10:56](../../../.scratch/client-mvp/issues/10-one-file-pushed-confirmed-and-deleted.md:56).

For comparables, **read:** Segment Kotlin’s authors state that storing each batch in its upload format lets the file be sent as-is. That reason fits whole-file hand-over here, but does not justify a particular queue or lock arrangement. Sentry Rust’s authors explain using nonblocking submission to prevent a full channel blocking callers. That reason fits avoiding backpressure from pushing into storing, but their drop-on-full policy cannot be imported into this client’s closed-file hand-over. The reported separate writer/uploader arrangements inform the choice; without a stated reason specifically for their queue mechanism, they do not justify B2 over B3. [Research 03:63–66](../../../.scratch/client-mvp/research/03-how-comparable-clients-are-built.md:63).

**measured:** No supplied measurement compares B1 polling, B2 file queues and B3 notifications. I would reconsider B3 if measured selection cost or file volume justified a maintained ready-file index, or if a specified polling interval met the needed responsiveness more simply. An index could still remain inside B1/B3. I could not check missed-wake behavior, selection complexity or shutdown responsiveness without implementation and tests.

**Decision timing and the text that would change**

For **A**, obtain the maintainer’s answer **before ticket 03’s implementation starts**. That is explicitly recorded in CONTEXT despite ticket 03 still saying “can start immediately.” Its purpose is to establish the core’s shape, and later tickets rely on it. Encapsulation can reduce migration cost, but changing ownership, snapshots and synchronization later is not safely described as cheap. Ticket 07 remains the planned fork feasibility checkpoint.

For **B**, ticket 08 can proceed with recording close results and preserving file identity; it need not settle the pusher’s internal representation. Resolve the operational contract **at the start of ticket 10**, before building hand-over. B1↔B3 is comparatively inexpensive if waiting is isolated from selection. Switching later to an independently authoritative B2 queue is more consequential. Ticket 10’s separate HTTP-client decision remains a precondition.

The following are proposed edits only; none was made.

| Choice | Existing sentences to replace or clarify; necessary additions |
|---|---|
| **All A choices** | Ticket 03 **Status / Blocked by / External precondition** (lines 3–7): record the maintainer’s pending synchronization decision, then its resolution. `core.admission.tested_alone` (plan line 168): replace “No I/O, so it cannot block” with the precise no-I/O/no-capacity-wait obligation and separate synchronization evidence. |
| **A1** | No structural replacement of the existing one-lock wording is needed. Clarify ticket 03 line 67’s atomic-step boundary and how process-wide push state across confluences is covered. Keep ticket 07’s fork check; do not treat choosing A1 as passing it. |
| **A2** | Replace “behind one lock” in ticket 03 lines 13 and 67. Clarify line 77’s “one machine” as one **logical atomic step** coordinated across parts. Replace singular-lock descriptions in ticket 08 line 61, ticket 10’s first sentence at line 56, and plan `parts.runtime.job`, `core.counters.shape`, `runtime.writer.job`, `runtime.handover.job`. Add the ownership/lock order and snapshot transaction contract to the affected core components. Broaden ticket 07 line 40 and ticket 22 lines 34 and 46 to every inherited lock relevant to the child path. |
| **A3** | Make the same singular-lock replacements, describing requests, committed replies and worker completion messages. Change `core.counters.shape` from copying under a lock to a snapshot produced at a coordinator step. Extend `parts.runtime` and `runtime.*` with coordinator ownership, startup/termination, mailbox and reply behavior. Rewrite ticket 07 line 40 and ticket 22 lines 34/46 to test both inherited channel synchronization and a vanished coordinator. The pure `parts.core` event/effect description can remain: the runtime starts the thread. |
| **B1** | Keep `core.push` selection and ticket 10’s “ask what is next” sentence. Add the actual waiting/polling policy to ticket 10 and replace/extend `runtime.handover.job`’s “wake for the retry wait”; extend its `shape` and `tested_alone` accordingly. |
| **B2** | Add writer publication to ticket 08’s close criterion (line 48) or explicitly wire it as ticket 10 work. Amend `runtime.writer.job/gives`, `runtime.handover.job/takes/shape`, and ticket 10 line 56’s “ask what is next” wording to describe queued candidates and reservation. Specify queue ownership, ordering, invalidation and retry handling in `core.push.takes/shape` and its relationship to `core.delete`, `core.leftover`, `core.claim`. Record sweeper/recovery publication requirements for tickets 12/13. Preserve core authority for the adopted selection guards. |
| **B3** | Keep existing selection sentences. Add the proposed notification/wait contract and tests to ticket 10; extend `runtime.writer.job/gives` and `runtime.handover.job/takes/shape/tested_alone` to describe notifications and race-free waiting. Include later sweeper/recovery and lifecycle notifications without moving their rules into ticket 10. |

Ticket 14’s acceptance semantics and invariants stay unchanged under every A option; its tests should exercise whichever concurrency boundary is chosen. The `ports.store`, `ports.transport`, `ports.files` and `ports.clock` contracts need no behavioral change for any option. No recommendation here requires changing adopted outcomes, claim fairness, retry policy or the specification’s open questions.

I read the supplied draft only as an example, did not compare it for conformance, and did not independently recheck the research’s upstream sources. No files were changed and no implementation gates or benchmarks were run. This documents copy has no Git repository metadata, so `git status` could not verify cleanliness.
