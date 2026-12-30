---
title: "How the client works"
kind: "explanation"
audience: ["user", "contributor", "maintainer", "operator", "agent"]
canonical_for: ["client_inner_workings"]
requires: []
---

# How the client works

This page follows a row from `write()` to the receiver, and says why each part is there. The rules
themselves, with their limits and exceptions, are in
[decision 0013](../decisions/0013-client-mvp.md) and
[decision 0014](../decisions/0014-one-writer-for-every-process.md). To use the client, read
[Use the Python client](../how-to/use-the-python-client.md).

```text
 a sender: a run in another process         the writer: the run that has the root's lock

 host threads                               host threads
   | write()                                  | write()
   v                                          v
 its own queue                              one queue ----> one consumer ----> the open file
   |                                          ^                                    | closes
   v                                          |                                    v
 its thread ====== <root>/writer.sock ====> a task for                        closed files
   ^                                        each sender                            | oldest first
   |                                          |                                    v
   +------- what became of the rows ----------+                        one push at a time ----> receiver
```

## The queue

A write runs on the host's own thread. It checks the row, counts it, and puts it on a bounded queue
in memory. That is all it does, so a slow disk or a receiver that is down cannot hold up the
host. When the queue is full the new row is refused and counted. A client that waited, or that
kept every row in memory, would hand its own trouble to the host.

## The one consumer

A production run starts one thread, `transect`. In the writer, one task on that thread takes the rows
from the queue. It alone owns the open database file, the list of closed files and the state of the
push. Nothing else touches them, so no lock guards them. DuckDB's calls block, so they run beside
that thread, one at a time, on up to four short-lived threads named `transect-block`. Those also
read files for a push, and end after 10 seconds without work. Timers, sockets and the push go on
meanwhile.

The consumer waits a moment before it stores, so that rows of several processes share one
transaction. A transaction is stored whole or not at all. Its cost is mostly the commit, and one
commit for many rows is why there is one consumer.

The Python package adds a second thread, `transectpy-log`, which gives the client's log records to
`logging`. No thread of the Rust core calls into Python. A fake run has no thread.

## Files and pushes

Rows go into a DuckDB file in the root folder. After five minutes or 25 MiB the file is closed and
never written again, and the next batch opens a new one. A file with 64 MiB of large values closes
too: they may take little space on disk, but going on with it would take too much memory. A closed
file is what the receiver gets, whole. Because its bytes no longer change, a push can be repeated
safely when its answer was lost.

The writer pushes one file at a time, the oldest first, and deletes it once the receiver has confirmed
or refused it. After any other answer, or none, it waits and tries again. Files that cannot leave
pile up on disk, so two limits delete the oldest, and their rows are counted as lost.

The request and its answers are part of a contract with every receiver, and this page does not repeat
them. Decision 0013 gives them in short, under "The hand-over". Their exact form, and the layout
of the file, are in the hand-back of ticket 45,
`.scratch/client-spec/issues/45-decide-the-file-layouts-types-and-constraints.md`, under "The
request as chosen" and "Layout version 1". The real receiver, `transect-firth` at `a2c2eb5`, accepted
every file that the client pushed to it.

## Who is the writer

Every production run does the same thing. It tries to lock `<root>/writer.lock`. If it gets the lock,
it is the writer until its run ends. If not, it connects to `<root>/writer.sock` and is a sender. If
neither works it waits for a short random time and tries again. The operating system lets the lock go
when a process dies, so a dead writer needs no clean-up and two writers cannot exist.

A sender keeps nothing on disk. Its thread sends the rows of its queue, and the writer acknowledges
them once they are stored or lost. When the writer is slow, the socket fills, then the sender's queue,
and the sender refuses new rows. So the writer's memory stays bounded.

When a writer ends, it first tells its senders. They finish what they are sending and keep the rest on
their queues. The writer stores what it was sent, closes its file, pushes, and lets the lock go last.
Then the senders elect again. The new writer first recovers the files that it finds, and pushes them
under the run id and number in their names.

When a writer is killed, nobody knows which of the rows on their way were stored. The sender counts
them all as lost, and never sends a row twice. So a receiver never gets one row in two files.

## What is counted when

| When | What moves |
| --- | --- |
| `write()` returns | One outcome: `accepted`, or one of the `rejected_` and `discarded_` counters. |
| The transaction with the row is committed | `stored`, and `stored_position`. In a sender, when the acknowledgement arrives. |
| The transaction fails, or a sender loses its writer | `lost_store_failed`. |
| The receiver confirms a file | `confirmed_position` for each run in it, and `purged` once the file is deleted. |
| The writer gives a file up: refused, damaged or over a disk limit | `lost_after_store`, before the file is deleted. For a run that has gone, the writer's `swept_rows_lost`. |
| The end of a run reaches its limit | `lost_shutdown`, for what still waits. |

Rows of a process that is killed are the one loss without a count, because the process that would
count them is gone.

## What one writer gains and costs

At ordinary rates, one writer sends the receiver far fewer files, requests and bytes than a writer
in each process would. When several processes are very busy it is slower than they would be, and
their mixed rows compress worse. Decision 0014 has the measured figures of both, and what the
design gives up. Whether anything should be done about the mixed rows is
[open](../project/open-decisions.md).

## Related pages

- [Use the Python client](../how-to/use-the-python-client.md)
- [Architecture](architecture.md)
- [Glossary](../project/glossary.md)
- [Decision 0014: One writer for every process](../decisions/0014-one-writer-for-every-process.md)
