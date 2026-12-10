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

## What exists

A confluence keeps its table declarations and client handles across runs. One production
or fake run can be in force at a time. Each write resolves its tenant, validates the
column values and returns an outcome. The confluence exposes lifetime discard counts
alongside the latest run's snapshot of queued, stored, purged and lost rows.

A production run shares one queue across tables. Queue admission accounts for both
rows and value bytes. One writer drains the queue in position order. Its DuckDB
transaction replaces superseded keyed rows for the same tenant and key within a
file. The writer rotates files by age and size. It reclaims closed files at the
run's disk limit and counts any unconfirmed rows it removes.

A pusher sends closed files in sequence. All confluences in the process share one
push slot and one retry wait. A sweeping run also claims leftover locations under
its root, recovers their logs and sends their files under the original run IDs.
At the root limit it can reclaim files only from locations it has claimed for
sweeping. With final pushing enabled, shutdown drains the queue, closes the
writer and waits for delivery within one elapsed timeout. An operation still in
progress keeps its claim. The snapshot counts unfinished writes as lost at the
deadline, even if their transaction later commits.

A fake run records writes and outcomes in memory. A host can retain its records after
the run ends. Both kinds of run emit structured warnings on the first occurrence of a
failure for a table and report its total at the end.

The Rust facade re-exports the core types. The Python package resolves a host's
`TypedDict` declarations, translates Python values and wraps the facade's handles in
context managers. A Python write returns `None`. Diagnostics and fake records expose
the core's write decision. The binding releases the GIL during blocking core operations.

The binding's native log sink sends structured records to a bounded channel. A Python
daemon thread delivers them to the host's `transectpy` logger. Leaving an establish
block drains queued records before returning to the host. An after-fork hook tells the
core when a child inherited a confluence.

## Related pages

- [Repository map](../project/repository-map.md)
- [Glossary](../project/glossary.md)
