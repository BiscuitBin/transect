---
title: "Decision 0007: Linux and macOS are the supported platforms"
kind: "decision"
audience: ["user", "contributor", "maintainer", "agent"]
canonical_for: ["decision_supported_platforms"]
requires: []
---

# Decision 0007: Linux and macOS are the supported platforms

## Context

The hosts this client is for run on Linux servers and are developed on macOS. Windows
would double the platform work.

## Decision

Linux and macOS are supported; Windows is not. Two sets are distinct:

- **Gated:** every pull request runs the gate on x86_64 Linux (`ubuntu-latest`) and
  arm64 macOS (`macos-latest`). The pixi environment is solved for `linux-64` and
  `osx-arm64`, and the Justfile and scripts are POSIX shell.
- **Intended to ship, for the MVP:** arm64 macOS, and glibc Linux on x86_64 and aarch64.
  Wheels for them are stable-ABI (`abi3`) with a Python 3.11 floor. The MVP's wheel must
  also import and store a row on a plain `wolfi-base` with Python added. aarch64 Linux is
  not gated: the release workflow, `release-pypi.yml`, builds and smoke-tests it.
- **After the MVP:** musl Linux on x86_64 and aarch64.
- **Dropped:** x86_64 macOS.

[Decision 0013](0013-client-mvp.md) narrowed this list from six targets to three, because
it bundles DuckDB. DuckDB 2.0 deprecates x86_64 macOS and 2.1 drops it, and its
documentation says that some workloads run more than five times slower on musl.

## Consequences

A contributor on Windows works through WSL or a Linux container. A dependency that
appears only on Windows is out of scope for the dependency policy. Someone on an Intel Mac
gets no wheel.

`deny.toml` and `release-pypi.yml` name the three targets. The workflow has not run since DuckDB
was added, and nobody has tried a wheel on `wolfi-base`
([open decisions](../project/open-decisions.md)).

## What would reopen this

A host community on Windows large enough to justify it. The end of the MVP, for the two
musl targets.

## Related pages

- [Develop locally](../how-to/develop-locally.md)
- [Decision 0013: The client's MVP](0013-client-mvp.md)
