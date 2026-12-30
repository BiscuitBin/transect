---
title: "Glossary"
kind: "project"
audience: ["user", "contributor", "maintainer", "operator", "agent"]
canonical_for: ["project_glossary"]
requires: []
---

# Glossary

These words mean one thing here.

## Domain

| Term | Meaning |
| --- | --- |
| Host application | The program that links or imports the client. Not "the app" or "the user": the user is a person. |
| Client | This repository's library, running inside the host application. Not "SDK" or "agent". |

## Client specification terms

The client specification
([Work with the specifications](../how-to/work-with-the-specs.md)) uses these.
[Decision 0013](../decisions/0013-client-mvp.md) adopts what they name for the MVP, except
snapshot state tables. [Decision 0014](../decisions/0014-one-writer-for-every-process.md) adds
"writer", "sender" and "leftover", and leaves out a location, a claim and a sweeping run. Those
three are marked "Specification only": the client has none of them.

| Term | Meaning |
| --- | --- |
| Table | A set of typed columns, declared before any row is written. It is one of three kinds. |
| Time series table | A table that appends rows. |
| Keyed state table | A table that holds the latest value per key within each database file. Values in different files are all sent, and the receiver keeps the one with the higher position within the run. Application code cannot remove an entry, only replace it. |
| Snapshot state table | A table whose contents a completed capture replaces whole. The client has none: how a snapshot is captured is not decided. |
| Namespace | A name that groups tables. |
| Component | The optional library or component (a required name and an optional version) that declared a table. A third-party library sets it itself without the host's help. |
| Tenant | An ordered path of named levels (non-empty UTF-8 text values) a row may be attributed to. A table is tenant-scoped or tenant-free. |
| Tenant levels | The ordered list of level names a tenant-scoped table declares; an attributed row stores their values in the table's declared order. A tenant-free table declares none. |
| Unattributed | A row of a tenant-scoped table written with no tenant path bound, an empty path, or any declared level missing (or empty). It is kept with no levels stored and never given to any tenant. |
| Dropped tenant | An extra tenant level, not counting one whose value is empty or absent (such as Python's `None`), that an accepted write named and its table does not declare (including any such level named for a tenant-free table, and a key that is not text). The row is kept without it, and the write is counted and logged. |
| Confluence | The object, created at global scope, that tables are declared against. |
| Establish | The block that gives a confluence a reporter for its duration, returning the run so the host can read its run id. |
| Reporter | What establish supplies: the production reporter (which names a root folder, a receiver endpoint, producer settings and whether to make a final push), or a fake reporter in tests (which carries none of them). |
| Endpoint | The HTTP address of the receiver a production establish names. |
| Producer | What a production run states about who produced its rows, fixed at establish: a required service, plus optional host (pod or machine, detected from the OS host name by default), process role, OS process id (detected by default) and parent run id. |
| Run | One establish. |
| Writer | The one production run on a root that holds the root's lock. It stores and pushes the rows of every run on that root. Not the data writer. |
| Sender | A production run that is not its root's writer. It sends its rows to the writer and stores nothing itself. |
| Root | The folder a production establish names. It holds the lock, the socket and the database files of the writer, and every run that shares them names it. |
| Leftover | A database file that an earlier writer left in the root. The next writer recovers it once, and pushes it before its own files. |
| Location | Specification only. One production run's folder inside its root, named by its run id. |
| Claim | Specification only. A run's exclusive right to open, push or delete what is in a location. In the client, the writer's lock on the root takes its place. |
| Database file | One local DuckDB file in the root, named by the writer's run id and a number: open while the writer stores into it, closed on age or size, which seals it for pushing, and deleted whole once confirmed, refused, unreadable, empty or removed at a disk limit. |
| Sweeping run | Specification only. A production run established to claim and push what other runs left. In the client, a new writer does that once, when it starts. |
| Client handle | What `get_client` gives application code for one unit of work. Not "the client", which is the library. |
| Local ingest queue | The bounded queue (by rows and value bytes), shared across all tables of a run, that a write is offered to. When adding a row would pass either limit, the new row is refused. In the writer it also takes the rows of the senders. |
| Data writer | The part of a production run that takes rows off its queue. In the writer it stores them, oldest first, in the open database file. In a sender it is the thread that sends them. |
| Local databases | The database files in a root, where stored rows live until their file is deleted. Stored rows survive their process being killed, but are not promised to survive power loss. |
| Collector | The service that is handed stored rows. It is outside this repository. To the client it is a receiver. |
| Receiver | Whatever answers the push request at an endpoint: a collector, or the test receiver. |
| Test receiver | The small HTTP server in the Python tests that stands in for a collector. It is never published. |
| Hand-over | What a collector is pushed: one closed database file over HTTP, carrying its format version, run id, file number, the producer of each run that stored a row in it (also when another run's keyed rows have replaced them all), definitions of the tables with rows in it (including each table's optional component) and those rows, each naming the run that produced it. |
| Slot | One key of a keyed state table within one tenant marking: an equal resolved tenant path, or unattributed, or untenanted. Within one database file, a newer value replaces an older one for the same slot. |
| Position | A row's place in its run, from a counter that only increases. |
| Observed time | When the client accepted a row, from its own clock; for a keyed value, when its latest write was accepted. Application code does not supply it. |

## Process

| Term | Meaning |
| --- | --- |
| Gate | A check that must pass before hand-back; `just check` runs them all. |
| Positive control | A deliberate violation, run once and reverted, proving a gate fails when it should. |

## Related pages

- [Purpose and scope](purpose-and-scope.md)
- [Open decisions](open-decisions.md)
- [How the client works](../explanation/how-the-client-works.md)
- [Work with the specifications](../how-to/work-with-the-specs.md)
