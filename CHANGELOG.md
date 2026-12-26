# Changelog

All notable changes to this project are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Every
crate and the `transectpy` wheel share one version
([decision 0006](docs/decisions/0006-single-version.md)), so this one changelog covers
them all. Nothing has been released yet.

## [Unreleased]

### Added

- The three-crate foundation: the `libtransect` core, the `transect` Rust client API and
  the `transectpy` PyO3 binding with its Python package, each exposing only its version.
- The read-only `just check` gate on pinned tools, the hook gate, and CI on Linux and
  macOS.
- Weekly advisory, fuzz and mutation-testing workflows, the Pages workflow and Renovate.
- The handbook with its decision records, and the agent contract with its skills.
- Release workflows for PyPI and crates.io, both started by one version tag, and run so
  far only as dry runs.
- A proposed Allium specification of the client, `docs/specs/transect-client.allium`,
  with its open questions, checked by two new gates.
- Decision 0013, which adopts the part of that specification the client's MVP needs and
  authorises its code. No behaviour is implemented yet.
- pyright as a second type checker, with the `py-pyright` gate, and `ty` as a report
  through `just py-ty`.
- The Python API proposal that decision 0013 asks for, under `.scratch/client-mvp/api/`,
  with the `api-proposal` gate. It is a proposal: the package does not have it yet.
- The plan for building the MVP, under `.scratch/client-mvp/plan/`, with the `build-plan`
  gate, and its 23 build tickets under `.scratch/client-mvp/issues/`. No ticket has started.
- The client's core: declared tables, handles, the check and the outcome of every write,
  the bounded queue, the counters, the host's log records and a fake reporter for tests.
  Nothing stores or pushes a row yet, and the Python package does not have it.
- The core's local store: DuckDB files in layout version 1, one transaction for each
  batch, one row for each keyed slot, and the recovery of a file whose writer was killed.
  No run uses it yet.
