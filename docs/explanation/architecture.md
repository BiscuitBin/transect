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

## What each layer does

**`libtransect`** holds every behaviour. Its parts are:

| Part | Modules under `crates/libtransect/src/` |
| --- | --- |
| Tables, handles, runs and the write path | `confluence`, `run`, `client`, `definition`, `row`, `value`, `json`, `config`, `producer` |
| What the host can see | `diagnostics`, `counts`, `host_log`, `fake`, `error` |
| The queue, the run's thread, the election, the locks and the clock | `queue`, `runtime`, `wait`, `sync` |
| The writer: the one consumer, its files and its pushes | `consumer`, `files`, `store`, `push` |
| Between a sender and the writer | `sender`, `connections`, `wire` |

A file named after a module with a suffix, such as `store_layout.rs`, belongs to that module.
`support` is shared test code. `fuzzing` is public only for the fuzz targets and is no part of the API.

**`transect`** gives a Rust host the core's names, unchanged, and holds no behaviour. Whether it gets
an API of its own is not decided.

**`transectpy`** turns Python values into the core's and back. Its Rust half, `src/`, makes private
handles. Its Python half, `python/transectpy/`, builds the public classes on them, reads
`TypedDict`s, and runs the thread that logs. The stub `_transectpy.pyi` describes the public API.

[How the client works](how-the-client-works.md) follows a row through these parts.

## Related pages

- [How the client works](how-the-client-works.md)
- [Repository map](../project/repository-map.md)
- [Glossary](../project/glossary.md)
