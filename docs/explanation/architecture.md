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
transaction replaces superseded keyed rows for the same tenant and key. The run keeps
its location claimed until outstanding storage work finishes. If shutdown times out,
the snapshot counts unfinished rows as lost even if the transaction later commits.

A fake run records writes and outcomes in memory. A host can retain its records after
the run ends. Both kinds of run emit structured warnings on the first occurrence of a
failure for a table and report its total at the end.

The Rust client and Python binding currently expose the workspace version through
`transect::version()` and `transectpy.__version__`. The core API is documented in
the `libtransect` rustdoc.

## Related pages

- [Repository map](../project/repository-map.md)
- [Glossary](../project/glossary.md)
