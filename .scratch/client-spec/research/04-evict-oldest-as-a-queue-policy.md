# Research: tokio's `broadcast` channel as the ingest queue

- **Ticket:** `issues/04-propose-evict-oldest-as-a-queue-policy.md`, which is deferred until after the MVP. The maintainer raised this comparable outside the ticket: "We should look at tokio broadcast. It handles shedding the oldest load and reports how much was shed." and then "Broadcast could be a great mvp option. We could refine later." This file covers that one comparable, not the whole ticket.
- **Sources read:** 2026-12-30 (UTC).
- **Web research:** the maintainer asked for this report. Tokio's source, changelog and tutorial were read, and one web search was made.
- **Status:** findings, fit and options, for the maintainer to decide. Nothing here changes the specification, a decision record or any code. No adversarial review has run.

## Summary

- `broadcast` does what was said of it. A full channel overwrites its oldest value without making the sender wait, and the receiver is told exactly how many values it missed.
- It can keep `lost_evicted` for each table, if each queued row counts its own loss when it is dropped. This was run, not only read.
- It has no byte limit, and it cannot shed by bytes. A separate byte total can only refuse the new row.
- It is not fair between tables. A noisy table pushes out a quiet table's rows.
- The build in pull request #69 already uses tokio, with an `mpsc` channel that refuses the new row when full. Against that build, `broadcast` changes which rows are lost, the newest or the oldest. Neither is fair.

## What the queue does in each place it is described

| Where | When the queue is full | Fair between tables |
| --- | --- | --- |
| The specification on `main` at `9b45d4d` (`rows_to_evict`, `RefuseRowWhenQueueFull`, `AcceptRowByEvicting`) | The other table holding most loses its oldest row. If the writing table is the fullest, or tied, the new row is refused | Yes |
| Pull request #69 at `2c173b3`, open (decision 0014, `crates/libtransect/src/queue.rs`) | The new row is refused, whichever table it is for | No |
| `broadcast` | The oldest row goes, whichever table it is for | No |

The first row holds the maintainer's answers "Drop from the fullest" (ticket 38) and "Same rule, in bytes" (ticket 41). Decision 0014 says that it replaces both, quotes the maintainer's wish for "some fairness in terms of how it is balanced so that one queue can not starve the others", and says that its rule gives none.

## The comparable: `tokio::sync::broadcast`

### What it does

Read in the source at tag `tokio-1.55.0`, the version pull request #69 requires as its minimum. The file is identical at `tokio-1.54.1`.

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.55.0/tokio/src/sync/broadcast.rs

- **Shedding.** `send` is not `async` and does not wait for a receiver. It takes a short lock on the tail and one on the slot, and replaces what the slot held.
- **Reporting.** The next receive returns `Lagged(n)`, and the one after it returns the oldest value still held. The count is of values, and does not say what they were.
- **Capacity.** It is counted in values, allocated up front and rounded up to a power of two. There is no limit in bytes.
- **Receiving.** Every receive clones the value, so it must be `Clone`. A large row would be held in an `Arc`.
- **Closing.** Once every sender is dropped, the receiver gets what is left and then `Closed`. `send` fails only when no receiver exists.
- **Runtime.** The `sync` module is documented as "runtime agnostic", and `blocking_recv` serves a plain thread. It has no timeout.

### The stated why

The module's documentation gives the reason for a hard bound that overwrites:

> //! As sent messages must be retained until **all** [`Receiver`] handles receive
> //! a clone, broadcast channels are susceptible to the "slow receiver" problem.

> //! This behavior enables a receiver to detect when it has lagged so far behind
> //! that data has been dropped. The caller may decide how to respond to this:
> //! either by aborting its task or by tolerating lost messages and resuming
> //! consumption of the channel.

**No stated rationale found** for overwriting the oldest value rather than refusing the newest. The module's documentation, the changelog and one web search were looked at. Tokio's issues and pull requests were not: this session had no access to them.

**Inferred:** with many receivers, refusing the newest value would let one stalled receiver stop all the others.

### The constraints behind the choice

It is built for many receivers that each see every value. Tokio's `sync` documentation presents it for "fan out" and "chat" systems. Loss is that of a receiver which fell behind, so it is reported to the receiver and not to the sender.

### Costs and dissent

- The changelog records a soundness fix in this channel: "synchronize `clone()` call in broadcast channel" (#7232). It is in the version read.
- Tokio's own `mpsc` chose otherwise. A full bounded channel makes the sender wait, or gives the value back from `try_send`. The tutorial's why is that the system should "gracefully handle the load", since unbounded queues "eventually fill up all available memory".

Source: https://github.com/tokio-rs/tokio/blob/tokio-1.55.0/tokio/CHANGELOG.md

Source: https://github.com/tokio-rs/website/blob/71cdb3858fbb943843e8cf0e8baf547fe22180f7/content/tokio/tutorial/channels.md

### Fit

- **Holds:** a write must never wait, memory must be bounded, and losses must be counted.
- **Does not hold:** the stated problem is one slow receiver among many. This client has one consumer for each queue.

So this comparable informs a proposal and does not justify one, under "Citing a comparable" in `CONTEXT.md`. Choosing it would rest on the maintainer's own preference for keeping the newest rows.

## What was run

A throwaway program, outside the repository and not committed, on tokio 1.55.0 with only the `sync` feature, `rustc` 1.100.1, Linux, 4 CPUs. No tokio runtime was started. It checked behaviour, not speed.

Each row was an `Arc` holding its table's counters. Taking a row marked it as taken. Its `Drop` gave its bytes back, and counted a loss if it had not been taken.

| Check | Result |
| --- | --- |
| `channel(10_000)`, 20,000 values sent, none received | `Lagged(3616)`: it held 16,384 |
| Capacity 8, 3 rows of a quiet table, then 12 of a noisy one | The quiet table lost all 3 rows and the noisy one 4. Both counts were right before any receive, and `Lagged(7)` agreed |
| Receiver dropped with 5 rows unread | All 5 were counted as evicted, and the next `send` failed |
| Every sender dropped with 2 values unread | Both were received, then `Closed` |
| 20 runs of 4 writing threads, 200,000 rows each, with a slowed receiver | In every run, received plus lagged equalled sent, each table's taken plus lost equalled its writes, the losses equalled the lag, and the bytes returned to 0. Between 176,976 and 278,976 rows were shed in a run |

## What it would take to use it

- **Counting.** `Lagged(n)` names no table, so the count must come from the row's own `Drop`. That runs inside `send`, while the channel's locks are held, so it may only update counters. It must not log or touch the channel.
- **Shutdown.** A row dropped at the end of a run is not an eviction. The `Drop` must tell the two apart, or `lost_shutdown` is counted as `lost_evicted`.
- **Bytes.** A sender cannot remove a chosen row, so a row that would pass 64 MiB can only be refused. A full queue would then shed the oldest at the row limit and refuse the newest at the byte limit.
- **Capacity.** 10,000 rows becomes 16,384. A default of 8,192 or 16,384 would say what is held, and a host's own setting would need the same rule.
- **Keyed state.** An overwritten row may be the only queued value for its key. The specification already accepts that for eviction.
- **Positions.** An evicted row leaves a gap, as the specification already allows.

In pull request #69 as it stands, these parts of `queue.rs` also have no direct equivalent (read, not tried):

- `recv_many`, which fills a batch in one call.
- `close` on the receiving side. `broadcast` closes when every sender is dropped.
- `try_reserve`, which gives a row its position only once it has a place.
- `send` for rows from other processes, which waits for room. With `broadcast` those rows would never wait, and could push out the host's own.

That build also removed `lost_evicted` and the failure kind `evicted` from the Python API. Shedding the oldest would bring them back.

## Options

| Option | Rows lost when full | Fair | Cost |
| --- | --- | --- | --- |
| A. Keep `mpsc`, as pull request #69 has it | The newest | No | None: it is built |
| B. `broadcast`, with a byte total beside it | The oldest at the row limit, the newest at the byte limit | No | The changes above, and an amendment to decision 0014 |
| C. A queue for each table behind one lock, as the specification has it | The fullest table's oldest | Yes | Our own code. Decision 0014 gives this lock as its reason for not evicting |

**The researcher's view, not a decision:** B is workable and is worth its cost only if keeping the newest rows matters for the MVP. If the concern is one table starving the others, B does not address it and C does. If neither matters yet, A is already built. Moving from A to B or C later stays cheap while the queue is private to `libtransect`, except that `lost_evicted` would return to the public API.

## What the findings bear on

- **Ticket 04:** evict-oldest as a policy for each table is not what `broadcast` offers. It sheds across every table that shares the channel.
- **Ticket 05:** one shared bound with a guaranteed share for each table cannot be built on one `broadcast` channel.
- **Decision 0014, in pull request #69:** its rule for a full queue is the one B or C would change.
- **For the maintainer:** when the queue is full, should the MVP lose the newest rows, the oldest rows, or the fullest table's oldest rows?
