# Changelog

All notable changes to this project are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Every
crate and the `transectpy` wheel share one version
([decision 0006](docs/decisions/0006-single-version.md)), so this one changelog covers
them all. Nothing has been released yet.

## [Unreleased]

### Added

- The client MVP for Python hosts. Declare time series and keyed state tables from
  `TypedDict` classes, capture writes with a fake reporter, or store them in DuckDB and
  push closed files over HTTP. A parent can sweep files left by its tasks. Diagnostics
  and structured log records report delivery progress and row loss.
- The read-only `just check` gate on pinned tools, the hook gate, and CI on Linux and
  macOS.
- Weekly advisory, fuzz and mutation-testing workflows, the Pages workflow and Renovate.
- The handbook with its decision records, and the agent contract with its skills.
- Release workflows for PyPI and crates.io, both started by one version tag, and run so
  far only as dry runs.
- A proposed Allium specification of the client, `docs/specs/transect-client.allium`,
  with its open questions, checked by two new gates.
- Decision 0013, which adopts the client's MVP from that specification and authorises
  the code that builds it.
