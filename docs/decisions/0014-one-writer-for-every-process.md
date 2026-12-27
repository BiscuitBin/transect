---
title: "Decision 0014: One writer for every process"
kind: "decision"
audience: ["contributor", "maintainer", "agent"]
canonical_for: ["decision_one_writer"]
requires: []
---

# Decision 0014: One writer for every process

This record changes how processes share the work in the client's MVP. On one root folder,
one run stores and pushes the rows of every process. It replaces parts of
[decision 0013](0013-client-mvp.md), names each of them, and authorises the code.
Everything in decision 0013 that is not named here still holds.

## Context

Decision 0013 gives each process its own run, queue, data writer, database files and
pusher. The maintainer took that as a first step. In ticket 39 they wrote: "later on, I'd
like to move towards a model where there's only one database, one Pusher, one writer to the
database, and all of the other processes, whether it be parent processes or child
processes, all push via inter-process communication queues to the writer, but this can
happen after the mvp." Decision 0013 lists it as something that would reopen it.

On 2026-12-26 the maintainer brought it forward. The instruction, word for word, without its
last line, which only names the models to use:

> Look at all of the various prototype, experiment, and etc branches of transect. I want you
> to implement end to end in full transect. But I want you do so using a single writer,
> single pusher, single, etc.. having the host processes/threads pushing to a multi-writer
> queue and a single consumer. This should help simplify, reduce overhead, load on the
> collector, and increase compression.
>
> Work hard to keep this simple. Also do use tokio.
>
> You are on your own for this i will not be available for questions. Use your best
> judgement of what my intent is.

### What the maintainer decided, and what the build did

The maintainer gave the direction and nothing else: one writer, one pusher, a multi-writer
queue with a single consumer, tokio, and to keep it simple. The build chose every other
detail in this record without asking, because the maintainer was not available. So every
statement under "Decision" beyond that direction is **Derived**, whether or not it carries
the marker, except where it quotes an answer. Each is the maintainer's to overrule. The
marker is still put on the choices most worth a look.

### What the prototypes and measurements showed

None of these figures was measured again by this build. The prototypes were throwaway
code, their verdicts are not the maintainer's, and most ran on a shared arm64 Mac and a
four-CPU x86_64 Linux virtual machine.

| Branch | What it showed | What follows here |
| --- | --- | --- |
| `prototype/p2-uds-ipc` | Length-prefixed frames on a Unix stream socket were faster than passing shared memory by file descriptor in 20 of 20 pairs on the Mac and 18 of 20 on Linux. When a producer was killed with `SIGKILL`, the others' batches all arrived, and at most one partial frame was dropped. It did not test a slow or a killed consumer. | Senders use a framed stream on a Unix socket. |
| `prototype/p1-iceoryx2-arrow` | Zero-copy decoding held. It had one publisher and one subscriber, and what a crash leaves behind is unknown. | Not chosen. |
| `prototype/c7-cpu-starvation`, `prototype/c8-mailbox-backpressure`, `prototype/c9-cyclic-rpc-deadlock` | Blocking work on a runtime thread made timers late by whole bursts. With a full queue, `try_send` answered in under 0.06 ms, and waiting to send held every waiting message in memory. Queues that form a cycle deadlocked, and removing one edge cured it. | DuckDB runs off the runtime thread. A write that finds no room is refused and counted. There is one queue and nothing sends back into it. |
| `prototype/c1-tokio-util-drain`, `prototype/c2-mailbox-panic-supervisor`, `prototype/c5-joinset-abort` | Work inside a `select!` arm was dropped on cancellation; work outside it finished. A panic loses the item in hand and undoes nothing outside the task. Dropping a set of tasks does not wait for them. | The consumer drains by the shape of its loop. Nothing can cancel it between taking rows and committing them. |
| `prototype/p5-duckdb-sink` | One writer that grouped commits was 8.5 to 9.8 times faster than a commit for each 1,000 rows on Linux, and 2.9 to 3.2 times on the Mac. A forced checkpoint took up to 0.95 seconds. An appender dropped without a flush lost rows silently. | One writer, grouped commits, and every flush checked. |
| `prototype/r1-row-format-shootout`, `prototype/r2-opt-a-rkyv`, `prototype/r3-opt-b-msgpack-compactor`, `prototype/r4-opt-c-rowtape` | Which way rows enter DuckDB mattered more than the row format. postcard gave the smallest rows, 146.5 bytes on average. On the Mac, appending through Arrow was 2.1 to 2.6 times faster end to end than the row appender. The first two did not measure passing owned rows with no encoding. | Owned typed rows inside a process, and postcard only between processes. The row appender, for the reason below. |
| `prototype/p3-python-ffi`, `prototype/p4-node-ffi` | A process id check found each fork in its test. A non-blocking enqueue from the host cost a median of under 1 µs (Node, 8 bytes). Joining the worker thread at shutdown blocked the host. | Host calls never wait, the process id is checked first, and nothing joins a thread without a limit. |

The row appender is slower than Arrow, and is chosen because it is simpler and needs no
Arrow code of ours. The draft on `mvp/build-the-client` records about 260,000 rows a second
with it, in batches of 1,000.

Other measurements behind the change:

- A DuckDB file is 536,576 bytes, about 0.51 MiB, whether it holds one row or 1,000, and
  about 5.5 to 5.8 MiB with 100,000 rows (ticket 34, on an arm64 Mac and in an arm64 Linux
  container on it). So many small files cost mostly overhead.
- Storing 1,000 rows took 262 ms on that Mac and 807 ms in that container with a commit for
  each row, and 2.5 and 3.7 ms with one commit (ticket 34).
- One parent that took rows from 8 tasks over a Unix socket and copied them to a plain file
  took in 6.9 million rows a second on the same kind of Mac and 10.3 million in the
  container (ticket 36). It did no DuckDB work. When it was slow, each send blocked. When it
  was killed on Linux, 234 rows that had been sent without error were not in its file. So
  sent is not stored.
- Larger commits do not by themselves make a smaller file. On
  `prototype/p5-duckdb-sink` 500,000 rows took 3.9 MB with grouped commits and 2.6 MB
  without. The gain here is from fewer files, and from sorting each shared file when it closes, as
  "Storing" says.

## Decision

### One writer on a root

- A **run** is still one establish in one process, with its own run id, positions and
  counters.
- The **writer** is the one production run on a root folder that holds the root's lock,
  `<root>/writer.lock`. It has the only queue that is stored, the only open database file
  and the only pusher.
- A **sender** is a production run in any other process, or on another confluence in the
  same process, that names the same root. It stores and pushes nothing. It sends its rows
  to the writer over a Unix socket, `<root>/writer.sock`.
- Nobody configures which is which. Each run tries to take the lock. If it gets it, it is
  the writer until its run ends. If not, it connects to the socket and is a sender. If
  neither works it waits a random time, near 10 ms at first and doubling to 500 ms, and
  tries again. A sender whose connection ends does the same.
- The lock is an advisory lock on the open file, and the file is never deleted. So a root
  never has two writers, and a killed writer's lock is free at once.
- While there is no writer, rows wait in each run's own queue.
- Establish fails loudly if the root cannot be used, or if its path is too long for a
  socket address on the platform.
- The documentation tells the host to establish the long-lived process first. In the first
  application that is the parent, so the parent is the writer and its tasks are senders.

### One queue, one consumer, one thread

- A production run starts one thread, when it is established, that runs a single-threaded
  tokio runtime. Importing the package or making a confluence starts nothing. A fake run
  has no thread.
- Every DuckDB call, and the recovery of files, runs on tokio's blocking pool, one piece at
  a time, so it holds up neither the push nor the timers. The pool has at most four
  threads: the store uses one, a call given up at the end of a run may still hold another,
  and the push takes one to look up the receiver's name and one to read the file.
- In a process, writes go to one bounded tokio channel. In the writer, the rows of every
  sender go to that same channel. One task takes them out.
- That one task owns the open file, the list of closed files and the state of the push. No
  lock guards them. This answers the maintainer's question of 2026-12-18, "why is there a
  lock at all?"
- No Rust thread calls Python. As decision 0013 says, the core queues its log records and
  the binding delivers them.

### Writing

A write is checked, counted and answered as decision 0013 says, and never blocks. Only the
full queue changes.

- **A full queue refuses the new row.** The limits stay at 10,000 rows or 64 MiB of values.
  A row that would pass either is counted in `rejected_queue_full`, whichever table it is
  for.
- This replaces answers the maintainer gave in tickets 38 and 41: "Drop from the fullest"
  and, for bytes, "Same rule, in bytes". They asked for "some fairness in terms of how it
  is balanced so that one queue can not starve the others", and this rule gives none.
  Derived: evicting needs a locked queue for each table, which one plain multi-writer queue
  is not.
- A row gets its position and its observed time only once it has a place in the queue, so
  positions have no gaps from refused rows.

### From a sender to the writer

- Each message is a four-byte length and a postcard encoding. A frame is at most 16 MiB.
  The protocol is at version 1 and is private to the client: it is not part of the
  hand-over, and both ends must speak the same version.
- A sender first says who it is, with what `transect.producers` holds. It sends a table's
  definition once on each connection, before the table's first row, and then rows in
  batches of up to 512 rows or 8 MiB. Derived: a row that no frame can hold is not sent, and
  is counted in `lost_store_failed`.
- The writer checks everything it reads. A frame that does not decode, or a row that does
  not fit its declared table, ends that connection and nothing else. So does a run id that
  another run here has, or a sender that does not read what it is told. Derived: this is
  logged with a record of its own, `broken_connection`, but only the first time in a run,
  because a sender tries again and again.
- Derived: a writer that cannot make its socket is still the writer of its own rows. It logs
  that with the same record, and the other runs keep their rows until it ends.
- The writer acknowledges rows once they are stored or lost, and says later what became of
  the files that held them. The sender adds this to its own counters. So its snapshot shows
  a row as stored only when it is in a committed file.
- The writer says four things: that it welcomes a sender, that it refuses one, an
  acknowledgement, and, when its own run is ending, `Closing`. Derived: a sender that hears
  `Closing` finishes what it is sending, at most about one frame, and closes its side of the
  connection. The rows still on its queue stay there for the next writer. It goes on reading
  acknowledgements until the writer ends the connection, or, if its own run is ending too,
  until all that it sent is acknowledged.
- The writer keeps to `queue_byte_limit` for the rows it takes from senders too: past it,
  it waits before it reads more.
- If the writer is slow, the socket fills, then the sender's queue, and then writes are
  refused and counted in the sender.
- **If the connection ends during a run,** each row that was sent and not acknowledged is
  counted in `lost_store_failed`, and the sender looks for a writer again. No row is ever
  sent twice, so the receiver never gets one row in two files.
- **When a sender's run ends,** it sends what is queued, asks the writer to store it without
  the usual short wait, and waits for the acknowledgements, inside
  `shutdown_timeout`. What is still queued or not acknowledged then is counted in
  `lost_shutdown`.
- **When a sender has gone,** nobody reads its counts in the writer any more. Rows of it that
  the writer fails to store, or loses with a file, and did not tell it of, are counted in the
  writer's own `swept_rows_lost`. Derived: a sender that gave up at its own limit has counted
  some of them too, so they can be counted twice. Derived: rows lost in this way before they
  were stored, or before the writer noticed that the sender had gone, show in
  `swept_rows_lost` only. No log record names them.

### Storing

- A batch is stored when it holds 4,096 rows or 8 MiB of values, when its oldest row has
  waited 100 ms, when a sender asks because its run is ending, or when the writer's own run
  is ending. The short wait lets rows from several processes
  share a commit.
- A batch is one transaction, with any new table, any new producer and the rows. If a step
  fails, the whole batch is rolled back, counted in `lost_store_failed` for each run and
  table, and not tried again, as before.
- Files are `<root>/<the writer's run id>.<file number>.duckdb`. One is opened when a batch
  needs it, and closed by age or size as decision 0013 says, or when the writer's run ends.
- The layout stays at version 1. It already allows one file to hold the rows of several
  runs: `transect.producers` has a row for each, and each data row names its own. The run
  id in `transect.file` and in the push request is the writer's. Derived: a run keeps its
  row in `transect.producers` when another run's keyed rows have replaced all of its own,
  so a receiver must not take a producer without rows for a broken file.
- Derived: when a file with rows of several runs closes, the rows of each time series table are
  rewritten in the order of run and position, all in one transaction. Mixed, they compress
  badly: with 400,000 small rows or more from each of 2, 4 or 8 equally busy processes, one writer
  pushed 1.7 to 3.8 times the bytes of a writer for each. Sorted, it pushes about half of what it
  did: 0.8 to 1.0 times at 400,000 rows from each, but still 1.1 to 1.6 times at 800,000 or more.
  With one busy process beside one that writes little it also pushes more than two writers do: see
  "Consequences". If the rewrite fails, the file closes as
  it is. If the run's limit cuts the close short before the rewrite's commit, the
  next writer recovers every row but does not sort them: a full file of small rows is then
  about 1.7 times as large. A file
  with one run, and a keyed table, are left alone.
- Derived: for that, DuckDB's checkpoint size is raised from its default of 16 MiB of log to 64
  MiB once a file has rows of a second run. A checkpoint moves rows from the log to the file, and
  the file does not give up their space when they are rewritten. So with the default limits the
  rows of a shared file stay in the log until it closes. A file that a checkpoint reached first
  is not sorted: one run had it alone for 16 MiB of log, or `file_max_size` is larger than 64
  MiB.
- Derived: a timestamp is stored if it is strictly between the two instants that DuckDB
  takes for infinity, `-(2^63 - 1)` and `2^63 - 1` microseconds. Within half a millisecond
  of either, DuckDB's `epoch_ms` fails on the whole table. The first four hours or so of
  the range are below DuckDB's lowest supported timestamp, 290309-12-22 (BC) 00:00:00:
  such an instant is stored exactly, but `date_trunc` fails on its row. No Python
  `datetime` gets to either.

Ticket 43 left two gaps "to the plan for one writer". This record fills both. Derived:

- **One row for each keyed slot in a file, across runs.** A slot is what layout version 1
  says: table, attribution, tenant levels and key, and not the run. Between two rows of one
  run the higher position wins. Between rows of two runs, the one the writer took from its
  queue later wins. So each row replaces the slot's row before it, unless both are of one
  run and the new one has the lower position. Where a batch ends makes no difference, but a
  run's older row can come back after another run's. The client still promises no order
  between processes. The maintainer has said that they are "not trying to solve ordering
  problems across processes" and that the user should model their usage to avoid it.
- **One definition for each table while a writer lives.** The first definition the writer
  meets for a namespace and name is that table's. A row that arrives with another is
  counted in `lost_store_failed` for its run and table, and logged once for them. Until now
  the client compared nothing between processes.

### Pushing, and files left behind

- The writer makes one push at a time, oldest file first, while it goes on storing. The
  request, its answers, the 30-second limit and the random waits do not change.
- **At a disk limit** the oldest closed file goes, and its rows are counted in
  `lost_after_store`. `run_disk_limit` covers the writer's own files and `root_disk_limit`
  everything in the root. The maintainer's answers in ticket 41 stand: a file that is being
  pushed is passed over, and an open file that is closed because of the limit gets one push
  attempt, in its ordinary turn, before it may be deleted.
- **The rows of a file that is refused, found damaged or removed at a limit are counted as
  lost before it is deleted.** So a delete that hangs until the process ends leaves no loss
  uncounted. If the delete fails, the file is the next writer's, and its rows may still
  arrive although they were counted. Derived.
- **Leftovers.** Whatever database file a new writer finds in the root was left by an
  earlier one, which cannot be alive. The new writer recovers it once, in place, and pushes
  it under the run id and number in its name. One that cannot be opened is logged, counted
  and deleted, as before. It looks once, when it starts: nobody else can add a file while
  it holds the lock.
- **The end of the writer's run,** all inside `shutdown_timeout`: it refuses new writes and
  new connections, tells its senders `Closing`, reads what they had sent, stores its queue,
  closes its file, acknowledges, ends its connections, and pushes what is left if
  `final_push` is on. Files still on disk are the next writer's leftovers. Derived: it
  waits about 500 ms for each sender, over all its messages together, and then goes on
  without one that is frozen or does not stop. The time that the store takes is not held
  against a sender. So a peer that sends without a pause is bounded only by
  `shutdown_timeout`, and at that limit the writer leaves its open file to the next writer
  and makes no final push. No sender of this build does that. Derived: the connections end
  before the last pushes, so that a sender keeps its rows in its own queue meanwhile and does
  not send them to nobody. For the same reason a run that is ending already when it gets the
  lock takes no senders.
- The lock is let go last. The maintainer's answer in ticket 39 stands: if a disk write is
  still stuck at the limit, the block returns anyway, and the lock is kept until that write
  stops or the process ends.

### The Python API

The maintainer approved the API before this change and has not seen these edits to it.

| Change | What |
| --- | --- |
| Removed | `Production(sweep=...)`, `Config(sweep_interval=...)`, `TableDiagnostics.lost_evicted` and the failure kind `"evicted"` |
| Changed | `Production(final_push: bool = True)`. It was `None`, which followed `sweep`. It matters only in a run that is the writer when it ends. |
| Added | `RunDiagnostics.role`: `"writer"`, `"sender"` or `"electing"`, and `None` for a fake run |
| Added | A log record with `transect_event` `"broken_connection"`, `transect_run_id` and `transect_reason`: two runs on a root do not understand each other, or the writer has no socket. It is logged once in a run, and has no count and no total. Derived. |
| Added | `Client.write` refuses a `Json` value that holds more than `max_row_size` values as `rejected_oversize`, whatever they are, and does not read it to its end. A small value that shares its parts can have no end of them. Derived. |
| Added | A production run logs on a Python thread of the client's own, and never on a thread of the host's. So a handler that blocks holds up no write. It holds up the end of the block for what is left of `shutdown_timeout` at most, and its last records can come after that, or not at all if the process ends first. Derived. |
| Added | A production block that is never left is ended when the interpreter exits. Derived. |
| Changed | `FakeRun.recorded_writes` is a read-only property. It was a `Final` attribute. |

In a sender, the fields about files and pushes are `None`: `push_status`, `push_failures`,
`last_push_at`, `local_database_size`, `unreadable_databases` and `swept_rows_lost`. The
last keeps its name, and counts the rows that the writer lost and no run's own counters show:
those of leftover files that it had to delete, and those of senders that have gone. The
status of the data writer in a sender says only whether its own thread is alive. Whether the
writer stores its rows shows in its tables' counters.

### What this replaces in decision 0013

- **"How processes share the work":** each process with its own data writer, files and
  pusher; a folder and a claim for each run; the run that sweeps; and the look for
  leftovers every 5 seconds. Its limits on the end of establish, durability and `SIGTERM`
  stand, as do the default limits in its table except the last row.
- **"A small blocking HTTP/1.1 client, without TLS".** It is now `reqwest` on tokio, still
  without TLS. The maintainer asked about it by name: "What about reqwest?" It brings in
  the `log` and `tracing` crates. The maintainer had accepted that: "for the mvp it's ok if
  a dependency logs if it allows us to simplify and write less code." The client's own
  records still go through no Rust logging crate.
- **The full-queue rule,** as "Writing" says.
- **Which run makes a final push.** Ticket 40's answer was "Parent yes, tasks optional".
  The writer now makes one by default, whichever process it is in.
- **When a refused file's rows are counted.** Ticket 41's answer was "Log now, count on
  delete". Now both happen at once, as "Pushing, and files left behind" says.
- **What goes on after a data writer dies.** Ticket 41's answer was that pushing, deleting
  and sweeping all go on. Now one task stores and pushes, so if a fault ends it, both stop
  in that run. Its rows are counted and later writes are discarded, as before, and it is not
  restarted. Its closed files stay on disk for the next writer.
- **The `appender-arrow` feature** of the `duckdb` crate, which the row appender does not
  need.

These names in the [client specification](../specs/transect-client.allium) were adopted by
decision 0013 and no longer describe the build:

| Part | Names |
| --- | --- |
| Rules: claims and locations | `CreateRunLocation`, `ClaimOwnLocation`, `SweeperClaimsLocation`, `RemoveEmptyLocation`, `ReleaseClaim` |
| Rules: a delete that hangs | `CountStuckDelete`, and the count in `DeleteFinishedFile` and `DeleteOwnFileAtLimit`. The rows are counted before the delete begins. |
| Rules: sweeping | `SweeperRecoversOpenFile`, `MarkUnclosedSweptFileUnreadable`, `DeleteSweptFileAtLimit`, `FinishFinalSweep`. A new writer's recovery takes their place. |
| Rules: push turns | `BeginPushFile`, in the turns it gives to claims. One push at a time, oldest first, still holds. |
| Rules: a full queue | `AcceptRowByEvicting`, `EvictQueuedRow`, and the condition in `RefuseRowWhenQueueFull` |
| Rules: starting, and a dead writer | `StartDataWriter`, which now holds only for the writer, and `SealFileOnWriterDeath` |
| Invariants | `OneClaimPerLocation`, `OwnClaimHoldsWhileRunIsLive`, `OnlyProductionRunsHaveLocations`, `OnlyProductionRunsHoldClaims`, `UniqueRunLocationPerRoot`, `AtMostOneOpenFilePerLocation` |
| Guarantees | `OneHolderPerLocation`, `OneDataWriter`, `PushingAndSweepingSurviveWriterDeath`, `SweepingIsolation`, the turns in `OnePushAndWaitPerProcess`, and `NothingAcrossProcesses` |

Other rules mention a claim or a location in passing. Where they do, read the root and its
lock. The specification has not been revised, and until it is, this record wins where the
two differ. Revising it is follow-up work, and it is not done. The build tickets and the
plan under `.scratch/client-mvp/` still describe one writer for each process and are
superseded where this record says so.

### What stands

Everything else in decision 0013: the rest of the Python API, the values, layout version 1,
the request and its answers, the limits, a refused establish in a forked child, the host
log, the platforms, and the done check with its five cases. The check gains two cases:

- a writer that ends while senders are still running, after which one of them becomes the
  writer;
- a killed writer, after which every row the senders had seen stored arrives, and every
  other row of theirs is counted.

### What code is authorised

Code for this record and for what stands of decision 0013, in the same crates and with
its tests, documentation and build changes. The dependencies this adds are `tokio`,
`reqwest`, and `serde` with `postcard` for the frames. Each has its reason beside its range
in `Cargo.toml`, under [decision 0005](0005-dependency-policy.md).

Not built: sending rows again to a new writer, eviction, a periodic sweep, encryption, a
Rust host's API, snapshot tables, and settings from the environment.

`libtransect::fuzzing` is public only because the targets under `fuzz/` need it. It is no part
of the API, and no promise of compatibility covers it.

## Consequences

What it is expected to gain. Measured by this build: to be filled in before hand-back, for
the done check's workload, as files and bytes pushed with one writer against one store for
each process.

What it costs to build. Measured by this build: to be filled in before hand-back, as build
time and wheel size.

What the design gives up:

- **The writer is a single point of failure.** When it dies, every row in flight is lost.
  A sender counts its own as lost, sent and not yet acknowledged. The writer's own rows
  still in memory are lost uncounted, as for any killed process.
- **A count of lost rows can be too high, never too low.** A row may have been stored just
  before the writer died, and then arrives although its sender counted it as lost.
- **After a change of writer a sender does not hear of its earlier files.** `purged` and
  `confirmed_position` do not move for the rows that the old writer stored, even if they
  arrive. If their file is refused or removed, its rows are in the new writer's
  `swept_rows_lost`, and not in the sender's `lost_after_store`.
- **An ordinary change of writer makes the senders wait.** It loses no row of a sender that
  stops when it is asked to. But until the old writer has let the lock go, after its last
  push and at most its shutdown limit, the rows wait on each sender's queue, and a full queue
  refuses new ones. Rows are still lost, and counted in `lost_store_failed`, if the sender is
  frozen for more than about 500 ms, or if the writer's limit passes before it has stored them.
  Derived. This build measured it with one sender of small rows and a writer with the default
  shutdown limit of 2 s, on a four-CPU x86_64 Linux virtual machine, in 10 changes each: a
  sender that wrote as fast as it could lost none of 502,611 rows, and one that wrote at most
  5 rows a millisecond none of 24,170.
- **Sorting at the close has a price.** Only a file that several runs share pays it: a run alone
  on a root pushes the files it did before. Measured by this build in the release wheel, with
  small rows from 8 senders on a four-CPU x86_64 Linux virtual machine:
  - A file is shared as soon as a second run has one row in it. Its log then counts in full
    against `file_max_size`, so it closes at about 400,000 such rows, however few of them are the
    second run's. Above about 1,400 rows a second in all, the receiver gets more and smaller
    requests than before, of 1.6 to 1.8 MB each.
  - With 8 senders at the same rate, 3.2 million rows made 8 files with 14.5 MB, where it was 3
    with 28.1 MB. A writer for each process made 8 with 16.9 MB.
  - With more rows from each sender, one writer pushes more bytes and more requests than a writer
    for each. Every shared file of about 400,000 rows has a fixed 1.06 MB in it, while a run alone
    put 3.2 million rows in one file of about 8 MB. 2 senders with 1.6 million rows each made 8
    files with 12.7 MB, where it was 3 with 30.4 MB, against 2 with about 9 MB. 2 with 3.2 million
    each made 16 with 25.1 MB, against 2 with about 16 MB. 4 with 800,000 each made 8 with 14.5
    MB, against 4 with 11.6 MB. 8 with 1.6 million each made 31 with 57.3 MB, where it was 9 with
    110.2 MB, against 8 with about 51 MB.
  - With one busy run beside one that wrote 3 rows a second there is next to nothing to sort, and
    the price is paid all the same. 3.2 million rows made 8 files with 12.7 MB, where it was one
    with about 7.9 MB. A writer for each of the two made 2 with about 9 MB. 9.6 million rows made
    24 files, where it was 3, and 4 from two writers.
  - A keyed table that several runs share has nothing to sort and pays too. At 10,000 rows a
    second from two runs to 1,000 slots, 150 seconds made 3 files with 4.2 MB, where it was one
    with 1.6 MB.
  - Sorting can make a file larger if the runs write the same long values at the same time,
    because equal values then no longer lie together: 8.1 MB and not 6.3 MB in a trial
    made for it.
  - The writer stored as many rows a second as before, about 250,000. Its peak memory rose by
    about 55 MiB, and by up to 81 MiB with large payloads. While a file closes, the disk holds
    up to three times its size, and not twice.
  - The end of a run with a nearly full file took about 0.25 seconds, where it was 0.21, and up
    to 1.5 seconds beside 8 senders that wrote as fast as they could, where it was up to 1.3.
    On a machine with nothing else to do, the default limit of 2 seconds was not reached in 60
    ends. With other work on all four CPUs, the ends beside 8 such senders reached it in 9 of 17
    runs with the change and in 5 of 17 without it.
- **A killed sender's rows can go uncounted.** That holds for its rows in its own memory,
  for those the writer had not yet put on its queue when it gave that sender up (still in
  the socket, or in the frame it was reading), and for those the writer still had in memory
  when its thread died or its limit passed. A loss that the writer had told it of just
  before is gone with it too. The process that would have counted them is dead.
- **A slow writer pushes back on every sender.** All processes share one queue, one store
  and one disk. One busy process, or one busy table, can fill the queue for all.
- **Whichever run comes first is the writer,** even one that lives for a second. It then
  does the storing and pushing for everyone, its end can take up to the shutdown limit, and
  the others elect again. The documentation can only advise on the order.
- **The writer's settings apply to every row.** Rows go to the writer's endpoint and follow
  its limits on files and disk, whatever a sender was given.
- **One file names several runs.** A reader takes the producer of a row from the row's own
  run id, not from the file's. One refused or damaged file, or one removed at a disk limit,
  costs rows of several processes.
- **A keyed value can hide another run's.** Two runs that write one slot leave one row in
  the file.
- **Two versions of one table do not mix.** While a writer lives, every row with the later
  definition is lost and counted.
- **All processes on a root need the same protocol version.** A sender that the writer
  refuses keeps trying, and its queue fills.
- **More crates.** `reqwest` alone was counted as 58 more than `duckdb` brings on Linux, in
  the research on tokio, and not counted again here.
- **Forked workers are further away.** tokio does not support using a runtime in a child
  forked from a process that used one.

## What would reopen this

- The maintainer overrules one of the Derived choices, the full-queue rule first of all.
- The figures above show no gain in files, bytes or load.
- The writer cannot keep up with the first application's 8 tasks.
- Losing the rows in flight when a writer dies turns out to matter. A sender could then
  keep its rows until they are acknowledged and send them again.
- Processes that share a root need different endpoints, or different versions of the client.
- Forked workers, a Rust host, or a disk shared between machines.

## Related pages

- [Decision 0013: The client's MVP](0013-client-mvp.md)
- [Decision 0003: Crate layering](0003-crate-layering.md)
- [Decision 0005: Dependency policy](0005-dependency-policy.md)
- [Glossary](../project/glossary.md)
- [Work with the specifications](../how-to/work-with-the-specs.md)
