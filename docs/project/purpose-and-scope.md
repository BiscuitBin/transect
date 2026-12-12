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

This repository holds the client a Python host imports as `transectpy`. A host
declares time series and keyed state tables and writes rows while its reporter is
active. In production the client stores rows in local DuckDB files and sends the
closed files to a collector. A fake reporter records writes in memory for tests.

The specification also describes proposals beyond the MVP. The core, Rust API and
Python binding implement the scope adopted in [decision 0013](../decisions/0013-the-client-mvp.md).

## What this repository does not do

- It does not decide the client's design beyond the MVP that decision 0013 adopts. The
  open questions are on the [open-decisions register](open-decisions.md) until a
  decision is recorded.
- It does not provide a query engine, a server, or a command-line tool.
- It does not support Windows ([decision 0007](../decisions/0007-supported-platforms.md)).

## Related pages

- [Repository map](repository-map.md)
- [Architecture](../explanation/architecture.md)
- [Use the Python client](../how-to/use-the-python-client.md)
- [Glossary](glossary.md)
- [Open decisions](open-decisions.md)
