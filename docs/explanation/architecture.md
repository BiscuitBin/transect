---
title: "Architecture"
kind: "explanation"
audience: ["contributor", "maintainer", "agent"]
canonical_for: ["architecture_overview"]
requires: []
---

# Architecture

The client is three crates in one direction
([decision 0003](../decisions/0003-crate-layering.md)):

```text
transectpy  (PyO3 binding; the transectpy wheel)
    |
transect    (Rust client API)
    |
libtransect (core)
```

## From a write to a closed file

A confluence keeps its table declarations across runs. Each open client handle
writes to the run in force on that confluence. Only one production or fake run can
be in force at a time. The core resolves each row's tenant, validates its columns
and returns a write outcome. The confluence exposes lifetime discard counts alongside
the latest run's snapshot of queued, stored, purged and lost rows.

A production run shares one queue across tables. Queue admission accounts for both
rows and value bytes. One writer drains the queue in position order. Its DuckDB
transaction replaces superseded keyed rows for the same tenant and key within a
file. The writer rotates files by age and size. It reclaims closed files at the
run's disk limit and counts any unconfirmed rows it removes.

Each file carries the run ID and producer, the file number, and definitions for the
tables that have rows in it. Closing a file checkpoints DuckDB and checks that its
write-ahead log is gone.

## Delivery and recovery

The pusher sends whole files over HTTP, oldest first within each run. A confirmation
for the matching run ID and file number lets the client delete the local copy. All
confluences in the process share one push slot and one retry wait.

A sweeping run also claims leftover locations under its root, recovers their
write-ahead logs and sends their files under the original run IDs.
At the root limit it can reclaim files only from locations it has claimed for
sweeping.

Shutdown stops new writes, drains the queue and closes the open file. A final
push uses the time left in the same shutdown budget. A delete already in progress
can delay exit on a stalled disk. At the deadline a worker still storing or pushing
keeps its claim. The snapshot counts unfinished writes as lost, even if their
transaction later commits.

## Host interfaces

A fake run records writes and outcomes in memory. A host can retain its records after
the run ends. Both kinds of run emit structured warnings on the first occurrence of a
failure for a table and report its total at the end.

The Rust facade re-exports the core types. The Python package resolves a host's
`TypedDict` declarations, translates Python values and wraps the facade's handles in
context managers. A Python write returns `None`. Diagnostics and fake records expose
the core's write decision. The binding releases the GIL during blocking core operations.

The binding's native log sink sends structured records to a bounded channel. A Python
daemon thread delivers them to the host's `transectpy` logger. Leaving an establish
block waits for the daemon to drain queued records within the remaining shutdown
budget. An after-fork hook tells the core when a child inherited a confluence.

## Related pages

- [Repository map](../project/repository-map.md)
- [Glossary](../project/glossary.md)
- [Use the Python client](../how-to/use-the-python-client.md)
