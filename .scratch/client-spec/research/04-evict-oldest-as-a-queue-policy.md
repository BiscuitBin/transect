# Research: should the MVP queue use tokio's `broadcast` channel?

- **Ticket:** `issues/04-propose-evict-oldest-as-a-queue-policy.md`, deferred until after the MVP. This report covers one idea for it, not the whole ticket.
- **Why now:** the maintainer said "We should look at tokio broadcast. It handles shedding the oldest load and reports how much was shed." and later "Broadcast could be a great mvp option. We could refine later." They then asked for this report.
- **Sources read:** 2026-12-30 (UTC): tokio's source, changelog and tutorial, and one web search, for the report the maintainer asked for.
- **Status:** for the maintainer to decide. This report changes no specification, decision or code.

## The decision you need to make

**When the queue is full, which rows should the MVP lose?**

The queue holds rows in memory until they are stored. It is full at 10,000 rows or 64 MiB of values, whichever comes first.

| Option | Rows lost when the queue is full | Can a busy table crowd out a quiet one? | Work needed |
| --- | --- | --- | --- |
| **A. Keep the queue in pull request #69** | The newest | Yes | None: it is built |
| **B. Use `broadcast`** | The oldest at the row limit, the newest at the byte limit | Yes | Change the queue and decision 0014 |
| **C. Give each table its own queue** | The oldest rows of the table holding most. If that is the table being written to, the new row | No | Write our own queue, and change decision 0014 |

**Recommendation: choose by what matters most to you.**

- If a quiet table must keep its rows when another is busy, choose C. `broadcast` does not help with this.
- If keeping the newest rows matters most, choose B.
- If neither matters for the MVP, choose A.

You can start with A and change later at low cost, while the queue stays private to `libtransect`. The one public change is that B and C need the `lost_evicted` count and the `evicted` failure kind back in the Python API.

### How this fits your earlier answers

Option C is what you chose before: "Drop from the fullest" (ticket 38) and "Same rule, in bytes" (ticket 41). The specification on `main` still says this.

Pull request #69 is open and replaces those answers through decision 0014. That decision says its own rule gives no fairness. It quotes your wish for "some fairness in terms of how it is balanced so that one queue can not starve the others".

## What `broadcast` does well

- **Writes do not wait for the reader.** When the channel is full, a new row replaces the oldest one.
- **It counts losses exactly.** The next time the reader asks for a row, tokio tells it how many it missed.
- **We can also count losses for each table.** Tokio gives only a total. If each row adds to its own table's count when it is discarded, the table counts are right immediately. We tested this.

## Where `broadcast` falls short

- **It does not protect quiet tables.** It discards the oldest row, whichever table that row belongs to.
- **It has no byte limit.** We would keep our own total, and refuse a new row that would pass 64 MiB. We could not discard old rows to make room, because a writer cannot remove them from the channel.
- **It rounds its size up to a power of two.** A limit of 10,000 rows becomes 16,384.

## What we would have to change to use it

In any design:

- **Make each row count its own loss.** Hold each row in an `Arc`, Rust's shared pointer, because `broadcast` gives the reader a copy. Rust runs a row's `Drop` code when the row is discarded, so the count goes there.
- **Keep that code small.** It runs while tokio holds the channel's locks. It may only update counts, and must not write logs or use the channel.
- **Separate shutdown losses.** Rows left when a run ends belong in `lost_shutdown`, not `lost_evicted`.
- **Choose a new row limit.** A default of 8,192 or 16,384 would match what the channel holds. A limit set by a host would be rounded up too.

Two effects need no change, because the specification already accepts them for discarded rows. A discarded row leaves a gap in the row positions. In a keyed state table, it may be the only queued value for its key.

In pull request #69, `crates/libtransect/src/queue.rs` also relies on four features of tokio's `mpsc` channel that `broadcast` lacks. We read this in the code and did not try the change.

| What the queue does today | `mpsc` feature | With `broadcast` |
| --- | --- | --- |
| Takes many rows in one call | `recv_many` | Take rows one at a time |
| Stops new rows from the reading side | `close` | Drop every sender instead |
| Gives a row its position only once it has a place | `try_reserve` | Give the position before sending |
| Makes rows from other processes wait for room | `reserve` | They would not wait, and could push out the host's own rows |

## How we tested it

We wrote a small program outside the repository, and did not commit it. It used tokio 1.55.0 with only the `sync` feature, `rustc` 1.100.1, and Linux with 4 CPUs. It needed no tokio runtime.

| Test | Result |
| --- | --- |
| Ask for 10,000 places, then send 20,000 values | The channel kept 16,384 and reported 3,616 lost |
| With 8 places, send 3 rows from a quiet table, then 12 from a busy one | The quiet table lost all 3 rows and the busy one lost 4. The table counts were right before the reader asked for a row, and tokio's total of 7 agreed |
| Stop the reader with 5 rows unread | All 5 were counted as discarded, and the next write failed |
| Stop every writer with 2 values unread | The reader received both, and then learned that the channel was closed |
| Write from 4 threads at once, 200,000 rows each, with a slow reader, 20 times | Every row was counted once, as received or lost. The table counts matched tokio's total, and the byte total returned to 0. Each run lost between 176,976 and 278,976 rows |

## What tokio's authors say

This repository's rule is that another system can justify a choice only if its authors' reason also applies to us. See "Citing a comparable" in `CONTEXT.md`. **Here the reason does not fully apply, so `broadcast` can inform the choice but not justify it.** Choosing B would rest on your own preference for the newest rows.

**What it is for.** `broadcast` sends every value to many readers. Tokio's documentation suggests it for "fan out" and "chat" systems. Because a loss happens to a reader that fell behind, tokio reports it to the reader and not to the writer.

**Their reason for a fixed limit.** One slow reader could otherwise make the channel grow:

> //! As sent messages must be retained until **all** [`Receiver`] handles receive
> //! a clone, broadcast channels are susceptible to the "slow receiver" problem.

**Their reason for reporting losses.** The reader can then decide what to do:

> //! This behavior enables a receiver to detect when it has lagged so far behind
> //! that data has been dropped. The caller may decide how to respond to this:
> //! either by aborting its task or by tolerating lost messages and resuming
> //! consumption of the channel.

**Why they discard the oldest value and not the newest.** No stated rationale found, in the module's documentation, the changelog or one web search. Inferred: refusing new values would let one slow reader hold up all the others.

**What applies to us.** We also need writes that never wait, limited memory and counted losses. But each of our queues has one reader, so one slow reader among many is not our problem.

**A known fault, now fixed.** The changelog records a memory-safety ("soundness") fix: "synchronize `clone()` call in broadcast channel" (#7232). The version we read includes it.

**Tokio's own alternative.** A full `mpsc` channel makes the writer wait, or hands the value back. Tokio's tutorial says a system should "gracefully handle the load", because unbounded queues "eventually fill up all available memory".

Sources:

- The channel: https://github.com/tokio-rs/tokio/blob/tokio-1.55.0/tokio/src/sync/broadcast.rs (version 1.55.0, the lowest that pull request #69 accepts; the file is the same in 1.54.1)
- The `sync` documentation: https://github.com/tokio-rs/tokio/blob/tokio-1.55.0/tokio/src/sync/mod.rs
- The changelog: https://github.com/tokio-rs/tokio/blob/tokio-1.55.0/tokio/CHANGELOG.md
- The tutorial: https://github.com/tokio-rs/website/blob/71cdb3858fbb943843e8cf0e8baf547fe22180f7/content/tokio/tutorial/channels.md

## What we do not know

- **Speed.** We did not measure it.
- **Tokio's discussions.** We could not read its issues or pull requests, which may explain why it discards the oldest value.
- **What a reviewer would find.** No adversarial review of this report has run.

## What this affects

We compared `broadcast` with the specification at `9b45d4d` and with pull request #69 at `2c173b3`.

- **Decision 0014, in pull request #69.** B or C would change its rule for a full queue. Its reason for not discarding queued rows is that this needs a locked queue for each table. That holds for C, but not for B.
- **Ticket 04.** It asks for a rule that each table can choose. One `broadcast` channel applies one rule to every table that shares it.
- **Ticket 05.** It asks for a shared limit with a guaranteed share for each table. One `broadcast` channel cannot give that.
- **The specification.** C matches the rules there now (`rows_to_evict`, `RefuseRowWhenQueueFull` and `AcceptRowByEvicting`). A or B would replace them.
