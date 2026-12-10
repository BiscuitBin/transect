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

The core provides the first production path. A confluence holds table declarations across
runs. Its client handles validate rows and offer them to the current run's bounded queue.
One writer owns the DuckDB connection and the claim on the run's location. It drains the
queue in position order, checkpoints the file, and can send the closed file to the
receiver when the host ends the run. The shutdown budget covers the drain and the push.

The Rust client and Python binding currently expose the workspace version through
`transect::version()` and `transectpy.__version__`. The core API is documented in
the `libtransect` rustdoc.

## Related pages

- [Repository map](../project/repository-map.md)
- [Glossary](../project/glossary.md)
