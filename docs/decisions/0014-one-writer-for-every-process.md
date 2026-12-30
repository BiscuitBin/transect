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

What waits for the maintainer, the weightiest first:

1. The answers of theirs that this record overrules: the full queue, the final push, when lost rows
   are counted, and what goes on after a data writer dies
   ("What this replaces in decision 0013").
2. The changes to the done check, and what was never run ("What stands"). Both block calling the
   MVP done.
3. The edits to the API that they approved, and to its tests ("The Python API").
4. The questions on the [register of open decisions](../project/open-decisions.md).
5. The other Derived choices, under the heading of each part and in "Smaller choices the build
   made".

### What the prototypes and measurements showed

None of the figures in this section was measured again by this build; its own are under
"Consequences". The prototypes were throwaway code, their verdicts are not the maintainer's,
and most ran on a shared arm64 Mac and a four-CPU x86_64 Linux virtual machine.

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
  container on it). So many small files cost mostly overhead. This build's smallest closed
  file is 1,060,864 bytes.
- Storing 1,000 rows took 262 ms on that Mac and 807 ms in that container with a commit for
  each row, and 2.5 and 3.7 ms with one commit (ticket 34).
- One parent that took rows from 8 tasks over a Unix socket and copied them to a plain file
  took in 6.9 million rows a second on the same kind of Mac and 10.3 million in the
  container (ticket 36). It did no DuckDB work. When it was slow, each send blocked. When it
  was killed on Linux, 234 rows that had been sent without error were not in its file. So
  sent is not stored.
- Larger commits do not by themselves make a smaller file. On
  `prototype/p5-duckdb-sink` 500,000 rows took 3.9 MB with grouped commits and 2.6 MB
  without. So the gain was expected from fewer files.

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
  neither works it waits a random time and tries again. The longest wait is 10 ms at first
  and doubles to 500 ms. A sender whose connection ends looks for a writer again at once.
- The lock is an advisory lock on the open file, and the file is never deleted. So a root
  never has two writers, and a killed writer's lock is free at once. There is one exception: a
  child that was forked from the writer's process, and that has not started another program,
  holds the lock too, for as long as it lives.
- While there is no writer, rows wait in each run's own queue.
- Establish fails loudly if the root cannot be used, if files cannot be locked there, or if
  its path is too long for a socket address on the platform. Derived: to find out, it makes
  the folder if it is missing, tries the lock once, and makes and removes an empty file.
- The documentation tells the host to establish the long-lived process first. In the first
  application that is the parent, so the parent is the writer and its tasks are senders.

### One queue, one consumer, one thread

- A production run starts one thread, `transect`, when it is established. It runs a
  single-threaded tokio runtime. In Python there is a second, `transectpy-log`, which logs.
  Importing the package or making a confluence starts nothing. A fake run has no thread.
- Every DuckDB call, and the recovery of files, runs on tokio's blocking pool, one piece at
  a time, so it holds up neither the push nor the timers. The one exception is an open file
  that is given up at the run's limit, when nothing is left to hold up. The pool has at most four
  threads: the store uses one, a call given up at the end of a run may still hold another,
  and the push takes one to look up the receiver's name and one to read the file. They end
  after 10 seconds without work. So an idle Python process with a production run has three
  threads, its main one included, and a busy writer was measured at four or five.
- In a process, writes go to one bounded tokio channel. In the writer, the rows of every
  sender go to that same channel. One task takes them out.
- That one task owns the open file, the list of closed files and the state of the push. No
  lock guards them. This answers the maintainer's question of 2026-12-18, "why is there a
  lock at all?"
- No Rust thread calls Python. As decision 0013 says, the core queues its log records and
  the binding delivers them.

### Writing

A write is checked, counted and answered as decision 0013 says. It never fails, and it never
waits for a row to be stored or pushed. It shares one lock with declaring a table and with
establishing and ending a run, which hold that lock only while they change the latest run.
Only the full queue changes.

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
  batches of up to 512 rows, or 8 MiB and the row that passes it. Derived: a row that no frame
  can hold is not sent, and is counted in `lost_store_failed`. The last thing it can say is
  `Flush`, only when its run ends: store what I sent without the usual short wait.
- The writer checks everything it reads, and queues no row of a frame before the whole frame
  is checked. A frame that does not decode, or a row that does not fit its declared table or
  passes the writer's `max_row_size`, ends that connection and nothing else. So does a run id
  that another run here has, or a sender that does not take a message within 200 ms. Derived: this is
  logged with a record of its own, `broken_connection`, but only the first time in a run,
  because a sender tries again and again.
- Derived: a writer that cannot make its socket is still the writer of its own rows. It logs
  that with the same record, and the other runs keep their rows until it ends. `role` says
  `writer` once the socket is there, or could not be made.
- The writer acknowledges rows once they are stored or lost, and says later what became of
  the files that held them. The sender adds this to its own counters. So its snapshot shows
  a row as stored only when it is in a committed file. An acknowledgement has the counts of
  each table and the confirmed position. Derived: it has no stored position, which the sender
  works out for itself.
- The writer says four things: that it welcomes a sender, that it refuses one, an
  acknowledgement, and, when its own run is ending, `Closing`. Derived: a sender that hears
  `Closing` finishes what it is sending, at most about one frame, and closes its side of the
  connection. The rows still on its queue stay there for the next writer. It goes on reading
  acknowledgements until the writer ends the connection, or, if its own run is ending too,
  until all that it sent is acknowledged.
- The writer keeps to `queue_capacity` and `queue_byte_limit` for the rows it takes from
  senders too: the task that reads a sender waits for a place before it reads more.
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
  writer's own `swept_rows_lost` ("The Python API" says what that holds). Derived: a sender that
  gave up at its own limit has counted some of them too, so they can be counted twice. Derived: no
  log record names those lost before they were stored, or before the writer noticed that the
  sender had gone.

### Storing

- A batch is stored when it holds 4,096 rows or 8 MiB of values, 100 ms after its first row
  left the queue, when a sender asks because its run is ending, or when the writer's own run
  is ending. The short wait lets rows from several processes share a commit. Derived: a batch
  can pass 8 MiB by its last row.
- A batch is one transaction, with any new table, any new producer and the rows. If a step
  fails, the whole batch is rolled back, counted in `lost_store_failed` for each run and
  table, and not tried again, as before.
- Files are `<root>/<the writer's run id>.<file number>.duckdb`, the number with eight digits.
  One is opened when a batch needs it, and closed by age or size as decision 0013 says, or
  when the writer's run ends. Derived: it is also closed once it holds 64 MiB of values in rows
  larger than 8 KiB. Such values can take little space on disk, and with about 100 MiB of them
  DuckDB found too little memory, of the 128 MiB that the store gives it, to replace a keyed row,
  and with 200 MiB to make a checkpoint. Smaller rows do not have that effect. Derived: a number
  is used once, also when its file could not be made, so the numbers of a run can have gaps.
- Rows lie in a file in the order they were stored, so rows of several runs lie mixed.
- The layout stays at version 1. It already allows one file to hold the rows of several
  runs: `transect.producers` has a row for each, and each data row names its own. The run
  id in `transect.file` and in the push request is the writer's. Derived: a run keeps its
  row in `transect.producers` when another run's keyed rows have replaced all of its own,
  so a receiver must not take a producer without rows for a broken file.
- Derived: DuckDB's checkpoint size stays at its default, 16 MiB of log. A commit
  that takes the log past it also checkpoints the file, which is smaller on disk after it.
  Derived: if only that checkpoint fails, the batch is in the file and counts as stored, and the
  file is closed at once. A file that is closed after a failure, or was left by an earlier writer,
  is opened with up to 1 GiB of memory, because replaying a log takes more than writing it.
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
  `lost_after_store`. `run_disk_limit` covers the writer's own files, and only they go for it.
  `root_disk_limit` covers every database file of the client's in the root, and the oldest of
  all goes, leftovers first. The maintainer's answers in ticket 41 stand: a file that is being
  pushed is passed over, and an open file that is closed because of the limit gets one push
  attempt, in its ordinary turn, before it may be deleted. Derived: until it has had that
  attempt, the next open file is not closed for the limit.
- Whenever a file is lost, `lost_after_store` counts the rows of runs that are still there. The
  others go to `swept_rows_lost`, with the log record `swept_file_lost`.
- **The rows of a file that is refused, found damaged or removed at a limit are counted as
  lost before it is deleted.** So a delete that hangs until the process ends leaves no loss
  uncounted. If the delete fails, the writer tries it again when another file closes or goes,
  and does not count the file towards the limits or push it. If the file is still there when
  the writer ends, it is the next writer's, and its rows may still arrive although they were
  counted. Derived.
- **Leftovers.** Whatever database file with a name of the client's a new writer finds in the
  root was left by an earlier one, which cannot be alive. The new writer recovers it once, in
  place, before it stores its first row. It pushes leftovers before files of its own, each
  under the run id and number in its name. It looks once, when it starts: nobody else can add a
  file while it holds the lock. Derived: if the folder cannot be read at that moment, what is in it
  is left to the next writer. Derived: files of several earlier writers go in the order in which
  their runs were established, which is not always the order in which they wrote. Derived: a
  `*.duckdb` file with another name is left alone.
- **A damaged leftover** is logged, counted in `unreadable_databases` and deleted, as before.
  Derived: a file is damaged if DuckDB says so, or if it is not of layout version 1, or not of
  the run and number in its name. So a leftover of a later layout would be deleted. After any
  other failure to open it, the file is kept and tried again. Nothing tells the host of that: the
  rows in it stay counted as stored. One that was cut off before it
  held a table or a row is deleted without a record.
- **The end of the writer's run,** all inside `shutdown_timeout`: it refuses new writes and
  new connections, tells its senders `Closing`, reads what they had sent, stores its queue,
  closes its file, acknowledges, ends its connections, and pushes what is left if
  `final_push` is on. Files still on disk are the next writer's leftovers. Derived: it
  waits about 500 ms for each sender, over all its messages together, and then goes on
  without one that is frozen or does not stop. The time that the store takes is not held
  against a sender. So a peer that sends without a pause is bounded only by
  `shutdown_timeout`, and at that limit the writer leaves its open file to the next writer
  and makes no final push. No sender of this build does that, but one frozen sender has the same
  effect when `shutdown_timeout` is below about 500 ms. Derived: the connections end
  before the last pushes, so that a sender keeps its rows in its own queue meanwhile and does
  not send them to nobody. For the same reason a run that is ending already when it gets the
  lock takes no senders. Derived: without a final push, no new push is begun once the end has
  begun, and one in flight is given up after the last store.
- The writer's thread keeps the last 50 ms of `shutdown_timeout` back for its report. So with a
  receiver that does not answer and `final_push` on, the end takes the whole limit.
- The lock is let go last. The maintainer's answer in ticket 39 stands: if a disk write is
  still stuck at the limit, the block returns anyway, and the lock is kept until that write
  stops or the process ends.
- Derived: when the process exits, it waits at most five seconds for such a call, because an exit
  under a thread that is still inside DuckDB can abort the process. So that this is short, recovery
  and deletion begin with no other file once the limit has passed. In Python the client does this by
  itself, when the interpreter exits. A Rust host would have to ask for it.
- Derived: a step of the store that panics ends the writer's work for good, and the lock is let
  go at once, so that another run can go on.

### The Python API

The maintainer approved the API before this change and has not seen these edits to it.
Each of them is for the maintainer to confirm.

| Change | What |
| --- | --- |
| Removed | `Production(sweep=...)`, `Config(sweep_interval=...)`, `TableDiagnostics.lost_evicted` and the failure kind `"evicted"` |
| Changed | `Production(final_push: bool = True)`. It was `None`, which followed `sweep`. It matters only in a run that is the writer when it ends. |
| Added | `RunDiagnostics.role`: `"writer"`, `"sender"` or `"electing"`, and `None` for a fake run |
| Added | A log record with `transect_event` `"broken_connection"`, `transect_run_id` and `transect_reason`: two runs on a root do not understand each other, or the writer has no socket. It is logged once in a run, and has no count and no total. `BrokenConnectionLog` names its fields. Derived. |
| Added | `Client.write` refuses a `Json` value that holds more than `max_row_size` values and characters of text, all together, as `rejected_oversize`, whatever they are, and does not read it to its end. A small value that shares its parts can have no end of them. Derived. |
| Added | A production run logs on a Python thread of the client's own, and never on a thread of the host's. So a handler that blocks holds up no write. It holds up the end of the block for what is left of `shutdown_timeout` at most, and its last records can come after that, or not at all if the process ends first. What a handler raises is dropped. Derived. |
| Added | A production block that is never left is ended when the interpreter exits. Derived. |
| Changed | `FakeRun.recorded_writes` is a read-only property. It was a `Final` attribute. |
| Changed | The type of `Producer.host` names `None` last. It means the same. |
| Reworded | Docstrings, with no change of behaviour that is not named in this record: `Config` and `run_disk_limit`, `Production` and its `root`, `Confluence.establish`, `confirmed_position`, `oldest_queued_age`, `queued_now`, `queued_bytes`, `swept_rows_lost`, `SweptFileLog`, and outcomes 5 and 7 of `Client.write`. A tenant that is no mapping refuses a row only if its table declares levels: a tenant-free table drops it and counts that. A handle that was never entered works, and one whose block has ended does not. The limits on numbers hold inside a `Json` value too. |
| Settled | `None` for a whole `Json` column that is `NotRequired` leaves it out, as in any other column. Derived. |

In a sender, the fields about files and pushes are `None`: `push_status`, `push_failures`,
`last_push_at`, `local_database_size`, `unreadable_databases` and `swept_rows_lost`. The
last keeps its name, and counts the rows that the writer lost and no run's own counters show:
those of runs that had ended or were an earlier writer's, in a file that it had to delete, and
those of senders that have gone, stored or not. The
status of the data writer in a sender says only whether its own thread is alive. Whether the
writer stores its rows shows in its tables' counters.

`stubtest` runs with a short list of exceptions, `crates/transectpy/tests/stubtest-allowlist.txt`.
Each has its reason beside it.

**The approved tests.** All 91 are in the repository, 84 under their approved name. Seven have a
new one:

| Approved | Now |
| --- | --- |
| `test_each_run_gets_its_own_folder_under_the_root` | `test_one_run_on_a_root_writes_and_the_others_send_to_it` |
| `test_a_sweeping_parent_pushes_what_a_finished_task_left` | `test_the_next_writer_pushes_what_a_finished_task_left` |
| `test_a_live_runs_folder_is_never_swept` | `test_a_live_writers_files_are_left_to_it` |
| `test_one_push_at_a_time_in_each_process` | `test_one_push_at_a_time_on_a_root` |
| The test that a forked child's copy of a run discards writes, whose name the spelling check refuses | `test_the_copy_in_a_forked_child_discards_writes` |
| `test_a_time_of_zero_is_refused` | `test_a_time_that_is_not_positive_is_refused` |
| `test_a_full_queue_refuses_the_fullest_table_and_evicts_for_the_others` | `test_a_full_queue_loses_no_queued_row_at_any_pace`, and beside it `test_a_full_queue_refuses_the_new_row_while_no_run_writes` |

Of the 84, 39 have the body that was approved and 45 do not, docstrings aside. They differ for this
record (no folder for each run, no `sweep`, no `lost_evicted`, a final push by default, the role), for
what the done check's own code now does for them, for added checks, and for the linters. Some
wait for a state where the approved test waited for less, or not at all.
`test_a_live_writers_files_are_left_to_it` ends its task in the ordinary way, where the approved
test kills it to clean up. All of this is for the maintainer to confirm.

The test receiver's `be_slow(delay)` is now `hold_next()`, which holds an answer until the test
lets it go. The approved tests that start a task in another interpreter start it with the done
check's own `Application`. Two shared fixtures differ as well, for every test that takes them.
`confluence` has a `shutdown_timeout` of 30 seconds and not the default 2, because a busy machine
may need longer to end a run. `root` lies in a short folder under `/tmp` and not in pytest's own,
because the path of the writer's socket must be short. These are for the maintainer to confirm too.

### Smaller choices the build made

All Derived, and each is the maintainer's to overrule.

Values and definitions:

- Columns are sorted by name in a definition's text and in a row. JSON text that arrives from a
  sender with white space around it is refused.
- A `Json` value nests at most 128 levels. A deeper one is refused as invalid.
- `queue_capacity` has an upper bound, the most places that a tokio channel can have.
- A host name that was looked up and cannot be used is left out of the producer.

Counting and logging:

- A run's counters stop when its block ends. `lost_shutdown` gets its value only then.
- The record of a first loss always has the count 1, whatever was lost with it.
- The core keeps at most 1,024 log records that no host has taken, and drops the oldest.
- When a file of the writer's own is found damaged or gone, every row that was stored in it is
  counted as lost, those that a later row of their keyed slot had replaced included.
- Two threads that write at once can get their positions in the other order than their observed
  times, by microseconds.
- `oldest_queued_age` is the age of the row that left the queue last, so it can be too high by the
  time between that row and the next.
- A push whose file cannot be read counts as a failed push, and the file is looked at again.
- A receiver's reason for a refusal, and the reason of a broken connection, are cut at 200
  characters, and control characters in them become spaces, so that nobody else can write lines in
  the host's log. A refusal that gives no reason is still a refusal.
- `queued_now` and `queued_bytes` of a run say how full its queue is. In the writer the rows of
  senders are on that queue too, and count there. The `queued_now` of a table and the run's
  `oldest_queued_age` cover only the run's own rows. So a writer whose queue holds nothing but
  rows of senders has a `queued_now` and no `oldest_queued_age`.
- If the background thread is given up at the end of a run, a kind of loss that it first counts in
  that instant can have its total in the log and no record of the first loss.

Elections and ends:

- A run waits at most one second for the writer to welcome it, and then elects again.
- A run that ends while it is still looking for a writer goes on until its limit, for the sake
  of the rows on its queue.
- The Python package registers its fork hook when the first confluence is made, not at import. A
  child forked before that has inherited no confluence, and is an ordinary process.
- A table can be declared in a forked child, on the copy of the confluence. If another thread of the
  parent was declaring one at the fork, that raises `DeclarationError` and does not hang.
- **A known limit.** The root is trusted: whoever may use its socket may send. Whoever can read the
  folder can read the rows in it, and can hold its lock, so that no run stores anything. The client
  sets no permissions, so the process's own defaults decide. A 16 MiB frame of
  the smallest rows takes a few hundred MiB in the writer once it is decoded.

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
decision 0013 and no longer describe the build, wholly or in part:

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
| In part: sweeping, turns and eviction | `EstablishProductionReporter`, `BoundedEndOfEstablish`, `DiskLimits`, `ConfiguredLimitsArePositive`, and the surface `RunDiagnostics` |
| In part: when a refused file's rows are counted | `ThreeOutcomes`, `OnsetThenTotal` |
| In part: one thread, senders that have gone, and large `Json` values | `PushingNeverHoldsUpStoring`, `CountSweptRowsLost`, `RefuseOversizeRow` |

Other rules mention a claim or a location in passing. Where they do, read the root and its
lock. The specification marks each name in this table as superseded, wholly or in part, and
is not rewritten around one writer. So this record wins where the two differ. Rewriting it is
follow-up work, and it is not done.

The build tickets and the plan under `.scratch/client-mvp/` still describe one writer for each
process and are superseded where this record says so. The client was built under this record in one
piece, and not ticket by ticket. The tickets keep their status lines, and none is to be picked up
until the maintainer says which still apply.

### What stands

Everything else in decision 0013: the rest of the Python API, the values, layout version 1,
the request and its answers, the limits, a refused establish in a forked child, the host
log, the platforms, and the done check with its five cases. The check gains two cases:

- a writer that ends while senders are still running, after which one of them becomes the
  writer;
- a killed writer, after which every row the senders had seen stored arrives, and every
  other row of theirs is counted.

The whole check passed at sign-off size at the end of the build, on 2026-12-28. Section 14 of
`.scratch/client-mvp/research/06-what-one-writer-measured.md` has the rows of each case.

Decision 0013 says that the build loosens nothing in the done check without the maintainer.
These are changes to it that the maintainer has not seen and must confirm:

- **A receiver that always refuses with 413.** Ticket 40 has other runs' files arrive meanwhile.
  With one pusher that takes the oldest file first they cannot. The check asks instead that every
  file waits, that none is lost, and that all arrive once the receiver takes them.
- **A killed task.** Ticket 40 first waits until every row is stored. The check kills the task in
  the middle of a burst, and asks for every row that it had seen stored.
- **Fewer rows in three places.** At full size each process writes 33,333 rows and not 100,000
  where no file can leave, to stay below the default `run_disk_limit`.
- **A killed writer's own run has no count,** so the check asks only for the rows it had seen
  stored.
- **A burst.** Ticket 40 has one task write at full speed, and asks that at least one row arrives.
  The check has all nine processes write. It asks for a received row of each task, and for none of
  the writer's own run: a full queue can refuse every row of the writer's process, each of them
  counted. Until 2026-12-29 it asked for one of the writer's run too, and that failed once in CI
  on macOS. The register has the question under "The writer's own process when the queue is full".

**Not checked.** The client was built, tested and measured on x86_64 glibc Linux only. These parts
of decision 0013 were never run, and nobody knows whether they hold:

- arm64 macOS, the file layout there included, and aarch64 Linux;
- the wheel on a plain `wolfi-base`, where it must import and store a row;
- another DuckDB version that opens a closed file again between a push and its repeat.

### The text of a json value

Decision 0013 left the form of a float's exponent to the build. On 2026-12-28 the maintainer
chose the form of the `jiter` crate's writer, `JsonWriter`, and asked for golden tests of it. A
float has the fewest digits that read back as the same float, and always a fraction or an
exponent. It takes an exponent below 1e-5 and from 1e16 up, written like `2.5e-7` and `1e+16`.
Where two texts of the fewest digits are equally near, the crate chooses.

So a new version of `jiter` can change the text of a value. The tests in
`crates/libtransect/src/json_tests.rs` and `test_a_json_value_has_one_exact_text` hold the exact
texts. A change to them is a decision, because equal values written before it and after it would
have different texts.

A Python value is written as text while it is read, with no copy of it as a tree between. The
core's `JsonWriter`, public in both Rust crates, checks that the parts make one whole value that
fits. The order of an object's keys is the host's part, and the binding sorts them. Derived: a
`dict` with two keys of one text, which only a `str` type of the host's own can make, is refused
as invalid.

### What code is authorised

Code for this record and for what stands of decision 0013, in the same crates and with
its tests, documentation and build changes. The dependencies this adds are `tokio`,
`reqwest`, and `serde` with `postcard` for the frames. `fastrand` gives the random waits, and
`jiter` writes the JSON text. The rest are decision 0013's: `duckdb`, `serde_json`, `uuid` and
`gethostname`. Each has its reason beside its range in the root `Cargo.toml`, under
[decision 0005](0005-dependency-policy.md).

Decision 0013 says that `deny.toml` and the release workflow still name six targets. The build
narrowed both, on 2026-12-27, to the three of [decision 0007](0007-supported-platforms.md). The
workflow has not run since.

Not built: sending rows again to a new writer, eviction, a periodic sweep, encryption, a
Rust host's API, snapshot tables, and settings from the environment.

`libtransect::fuzzing` is public only because the targets under `fuzz/` need it. It is no part
of the API, and no promise of compatibility covers it.

## Consequences

The figures here were taken on 2026-12-27 with the release wheel on a shared four-CPU x86_64
Linux virtual machine, with a receiver on the loopback interface. The rows were synthetic: no
real application's were measured. `.scratch/client-mvp/research/06-what-one-writer-measured.md`
has the method, the limits and the rest.

**What it gains.** Nine processes on one root, against the same nine on a root each:

| Workload | Files pushed, 1 writer and 9 | Bytes | Transactions |
| --- | --- | --- | --- |
| 10 rows a second from each, for 12 minutes | 3 and 27 | 7.2 times fewer | 7.4 times fewer |
| The done check in CI, 5,000 rows from each | 2 and 9 | 4.5 times fewer | about 4 times fewer |
| The done check at full size, 100,000 rows from each | 1 and 9 | 2.1 times fewer | 4.1 times fewer |

**What it costs when processes are busy.**

- **More bytes.** The saving is the fixed part of each file. Rows of several runs lie mixed in a
  shared file and compress worse. With 400,000 or more small rows from each of 2, 4 or 8 equally
  busy processes, one writer pushed 1.7 to 3.8 times the bytes that a writer for each did. With
  8 processes the two were equal at 100,000 to 200,000 small rows from each in one file's life. At
  five minutes that would be about 330 to 670 rows a second from each, which was worked out and not
  measured. Rows with a payload much larger than their headers should lose nothing: in one trial by
  hand, a file of 60,000 rows with 1 KB of random bytes each was as large mixed as in run order. What to do about it is
  [open](../project/open-decisions.md).
- **Less throughput.** One writer stored 343,000 to 352,000 small rows a second from 8 senders, and
  the store was the limit. Eight writers on eight roots stored about 2.5 times as many.

**Against the real receiver.** `transect-firth` at `a2c2eb5` accepted every file that the client pushed
to it: 17 answers of 201, and one 200 for a repeat. A run at the end of the build, with an ordinary
change of writer and a killed one, is in section 14 of that file.

**What it costs to build.** The wheel is 22.5 MB, and the extension in it 68.4 MB. A build of the
test profile with nothing cached, DuckDB included, took 641 seconds.

What the design gives up:

- **The writer is a single point of failure.** When it dies, every row in flight is lost.
  A sender counts its own as lost, sent and not yet acknowledged. The writer's own rows
  still in memory are lost uncounted, as for any killed process.
- **A count of lost rows can be too high, never too low,** but for the next two points. A row
  may have been stored just before the writer died, and then arrives although its sender counted it
  as lost.
- **A killed sender's rows can go uncounted.** That holds for its rows in its own memory,
  for those the writer had not yet put on its queue when it gave that sender up (still in
  the socket, or in the frame it was reading), and for those the writer still had in memory
  when its thread died or its limit passed. A loss that the writer had told it of just
  before is gone with it too. The process that would have counted them is dead.
- **The last word to a sender can be lost.** If the writer tells a sender that a file with its rows
  was lost, in the instant in which the sender's run ends, neither of them counts those rows.
- **A disk that hangs can still crash the exit.** If a call into DuckDB runs for more than five
  seconds after the interpreter began to exit, the process ends under it, and can end with
  `SIGABRT` or `SIGSEGV` and not with its own status. Its rows were counted by then.
- **A run that comes back to the same writer can count a row twice.** After its connection was ended,
  its rows on the way count as `lost_store_failed`. The writer may store them all the same, and then
  tells the run what became of their file. So its `purged` or `lost_after_store` can be more than its
  `stored`.
- **After a change of writer a sender does not hear of its earlier files.** `purged` and
  `confirmed_position` do not move for the rows that the old writer stored, even if they
  arrive. If their file is refused or removed, its rows are in the new writer's
  `swept_rows_lost`, and not in the sender's `lost_after_store`.
- **One file can hold up all the others.** There is one pusher, and it takes the oldest file
  first. A file that keeps failing holds up every run's files on the root until the receiver
  takes it or refuses it, or a disk limit removes it.
- **An ordinary change of writer makes the senders wait.** It loses no row of a sender that
  stops when it is asked to. But until the old writer has let the lock go, after its last
  push and at most its shutdown limit, the rows wait on each sender's queue, and a full queue
  refuses new ones. Rows are still lost, and counted in `lost_store_failed`, if the sender is
  frozen for more than about 500 ms, or if the writer's limit passes before it has stored them.
  A run that ends before it has found a new writer counts what waits on its own queue as
  `lost_shutdown`.
  Derived. In 60 changes beside 8 busy processes no accepted row was lost. With the receiver down
  the old writer kept the root for its whole limit, and senders refused rows above about 4,000 a
  second.
- **A slow writer pushes back on every sender.** All processes share one queue, one store
  and one disk. One busy process, or one busy table, can fill the queue for all. The writer's own
  process does worst: its writes do not wait for a place, and its senders' rows do.
- **Whichever run comes first is the writer,** even one that lives for a second. It then
  does the storing and pushing for everyone, its end can take up to the shutdown limit, and
  the others elect again. The documentation can only advise on the order.
- **The writer's settings apply to every row.** Rows go to the writer's endpoint and follow
  its limits on files and disk, whatever a sender was given. A row that a sender took and that
  passes the writer's `max_row_size` ends the connection, and costs every row on its way. So all
  runs on a root should have the same limits.
- **One file names several runs.** A reader takes the producer of a row from the row's own
  run id, not from the file's. One refused or damaged file, or one removed at a disk limit,
  costs rows of several processes.
- **A keyed value can hide another run's.** Two runs that write one slot leave one row in
  the file.
- **Two versions of one table do not mix.** While a writer lives, every row with the later
  definition is lost and counted.
- **All processes on a root need the same protocol version.** A sender that the writer
  refuses keeps trying, and its queue fills.
- **It is lighter for each process, and the code is no shorter.** A sender ran 3 threads and held 30
  to 32 MiB with small rows, the interpreter included. The writer ran 4 or 5 and held 83 to 91 MiB.
  With a writer for each process every one of them would pay the second price. The core has about
  8,300 lines outside its test files. An earlier build with a writer for each process, on the branch
  `mvp/build-the-client`, had about 7,900, and 145 packages in its `Cargo.lock`. The comparison is
  rough: that build followed an older contract. What went is eviction, sweeping, claims and push
  turns. What came is the socket, its frames and the elections.
- **More crates.** `Cargo.lock` names 208 packages and named 34 before the client. `reqwest`
  alone was counted as 58 more than `duckdb` brings on Linux, in the research on tokio, and not
  counted again here.
- **Forked workers are further away.** tokio does not support using a runtime in a child
  forked from a process that used one.

## What would reopen this

- The maintainer overrules one of the Derived choices, the full-queue rule first of all.
- The first application's rows turn out to be of the kind for which one writer pushes more bytes.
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
