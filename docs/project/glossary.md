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
snapshot state tables. No code implements them yet.
[Decision 0014](../decisions/0014-one-writer-for-every-process.md) adds "writer" and
"sender". It leaves out a location, a claim, a sweeping run and evicting queued rows, which
stay here because the specification still uses them.

| Term | Meaning |
| --- | --- |
| Table | A set of typed columns, declared before any row is written. It is one of three kinds. |
| Time series table | A table that appends rows. |
| Keyed state table | A table that holds the latest value per key within each database file. Values in different files are all sent, and the receiver keeps the one with the higher position within the run. Application code cannot remove an entry, only replace it. |
| Snapshot state table | A table whose contents a completed capture replaces whole. Declaring one is refused loudly until snapshot capture is decided. |
| Namespace | A name that groups tables. |
| Component | The optional library or component (a required name and an optional version) that declared a table. A third-party library sets it itself without the host's help. |
| Tenant | An ordered path of named levels (non-empty UTF-8 text values) a row may be attributed to. A table is tenant-scoped or tenant-free. |
| Tenant levels | The ordered list of level names a tenant-scoped table declares; an attributed row stores their values in the table's declared order. A tenant-free table declares none. |
| Unattributed | A row of a tenant-scoped table written with no tenant path bound, an empty path, or any declared level missing (or empty). It is kept with no levels stored and never given to any tenant. |
| Dropped tenant | An extra tenant level, not counting one whose value is empty or absent (such as Python's `None`), that an accepted write named and its table does not declare (including any such level named for a tenant-free table, and a key that is not text). The row is kept without it, and the write is counted and logged. |
| Confluence | The object, created at global scope, that tables are declared against. |
| Establish | The block that gives a confluence a reporter for its duration, returning the run so the host can read its run id. |
| Reporter | What establish supplies: the production reporter (which names a root folder, a receiver endpoint, producer settings, whether to sweep and whether to make a final push), or a fake reporter in tests (which carries none of them). |
| Endpoint | The HTTP address of the collector a production establish names. |
| Producer | What a production run states about who produced its rows, fixed at establish: a required service, plus optional host (pod or machine, detected from the OS host name by default), process role, OS process id (detected by default) and parent run id. |
| Run | One establish. |
| Writer | The one production run on a root that holds the root's lock. It stores and pushes the rows of every run on that root. |
| Sender | A production run that is not its root's writer. It sends its rows to the writer and stores nothing itself. |
| Root | The folder a production establish names, inside which each production run gets its own location. |
| Location | One production run's folder inside its root, named by its run id. |
| Claim | A run's exclusive right to open, push or delete what is in a location. It belongs to the run, not its process, and outlasts the run while work in progress stops; a dead process's claim holds nothing. |
| Database file | One local DuckDB file in a run's location: open while the data writer stores into it, closed on age or size, which seals it for pushing, and deleted whole once confirmed, refused, unreadable, empty or removed at a disk limit. |
| Sweeping run | A production run established to claim unclaimed leftover locations under its root, push their files to its own endpoint under their own run ids, delete confirmed, refused, unreadable or empty files and enforce the root disk limit. |
| Client handle | What `get_client` gives application code for one unit of work. Not "the client", which is the library. |
| Local ingest queue | The bounded queue (by rows and value bytes), shared across all tables of a data writer, that a write is offered to. When adding a row would pass either limit, a write from a table that already holds most (or is tied) in the unit of a passed limit is refused; otherwise oldest queued rows of the other table holding most are evicted until the new row fits. |
| Data writer | The one thread of a production run that stores queued rows oldest first into its open database file. |
| Local databases | The database files in a run's location where its stored rows live until their file is deleted: once confirmed, refused, unreadable or empty, or at a disk limit. Stored rows survive their process being killed, but are not promised to survive power loss. |
| Collector | The service that is handed stored rows. It is outside this repository. |
| Test receiver | The small HTTP server in the Python tests that stands in for a collector. It is never published. |
| Hand-over | What a collector is pushed: one closed database file over HTTP, carrying its format version, run id, file number, the producer of each run with data rows in it, definitions of the tables with rows in it (including each table's optional component) and those rows, each naming the run that produced it. |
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
- [Work with the specifications](../how-to/work-with-the-specs.md)
