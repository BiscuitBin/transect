---
title: "Purpose and scope"
kind: "project"
audience: ["user", "contributor", "maintainer", "agent"]
canonical_for: ["project_purpose", "project_non_goals"]
requires: []
---

# Purpose and scope

## What Transect is

Transect is an observability tool that captures information about an application, its
runtime and its state, and publishes it so it can be queried.

## What this repository is

This repository holds Transect's in-application client: the library a host application
links or imports. It has three parts, one per crate:

- `libtransect`, the core, which holds every behaviour of the client;
- `transect`, the Rust client API, which the Python client is built on. No Rust host is supported yet;
- `transectpy`, the Python client, published as the `transectpy` package.

The client's MVP is built. Python hosts declare tables and write rows
([Use the Python client](../how-to/use-the-python-client.md)). The rows are stored in local database
files and pushed to a receiver. On one root folder, one process does that for all of them
([How the client works](../explanation/how-the-client-works.md)). Nothing is published to
crates.io or PyPI, and the maintainer has still to confirm choices that the build made.

[Decision 0013](../decisions/0013-client-mvp.md) adopts the MVP, and
[decision 0014](../decisions/0014-one-writer-for-every-process.md) changes how processes share the
work. The behaviour is specified under `docs/specs/`
([Work with the specifications](../how-to/work-with-the-specs.md)). What neither decision
adopts there is still a proposal.

## What this repository does not do

- It does not decide the client's design beyond the three crates and the MVP. What is open
  is in the specification and on the [open-decisions register](open-decisions.md) until a
  decision is recorded.
- It does not provide a query engine, a server, or a command-line tool. The MVP's test
  receiver is test code and is never published.
- It does not support Windows ([decision 0007](../decisions/0007-supported-platforms.md)).

## Related pages

- [Repository map](repository-map.md)
- [Glossary](glossary.md)
- [Open decisions](open-decisions.md)
