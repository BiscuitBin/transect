---
title: "Commands"
kind: "reference"
audience: ["contributor", "maintainer", "agent"]
canonical_for: ["command_reference"]
requires: []
---

# Commands

The Justfile is the only interface: every command below is `just <recipe>`, and
`just` alone (or `just list`) prints them. Recipes marked **network** reach the network;
every other recipe runs offline once `just initialize` has run.

## Setup

| Recipe | What it does |
| --- | --- |
| `initialize` | The first-run command: pixi environment, toolchain, tools, the Allium checker, lockfile sync and, in the primary checkout, hooks. **Network.** |
| `install-toolchain` | Installs the toolchain `rust-toolchain.toml` pins. **Network.** |
| `check-toolchain` | Refuses a cargo that is not rustup's proxy for the pin, an override that outranks the pin file, and a set `RUSTC`. |
| `install-tools` | Installs `tools.txt` and `tools-source.txt` into `.tools/bin`, and the Python floor interpreter into `.tools/python`. **Network.** |
| `install-allium` | Installs the pinned, checksummed `allium` checker into `.tools/bin`; a present pin downloads nothing ([decision 0012](../decisions/0012-project-managed-allium-cli.md)). **Network.** |
| `install-hooks` | Installs the commit hook and prepares every hook environment; refuses in a secondary worktree. **Network.** |
| `sync` | Fetches and installs exactly what the three lockfiles say. **Network.** |
| `lock` | Updates the lockfiles within the manifests' constraints. **Network.** |
| `lock-upgrade` | Moves transitive dependencies within the manifests' constraints. **Network.** |
| `lock-check` | Proves every lockfile matches its manifest, offline. |
| `compiler-cache-env <dir>` | Prints the settings that send DuckDB's C++ through sccache, with its cache in `<dir>`. CI applies them; a local build does not. |
| `compiler-cache-key` | Prints a hash of what that cache depends on. |
| `compiler-cache-fill` | Compiles DuckDB both ways the gate needs it, to fill that cache. |

## Develop

| Recipe | What it does |
| --- | --- |
| `build` | Builds the workspace. |
| `test` | Runs the Rust tests under nextest, then the doctests. |
| `test-doc` | Runs the doctests. |
| `format` | Formats Rust (workspace and fuzz crate) and TOML. |
| `fix` | Runs every fixer in `.pre-commit-fix.yaml`, then clippy's fixes, then `lint`. |
| `py-develop` | Builds the extension in place into the pixi environment. |
| `bench` | Runs the benchmarks; never a gate. |
| `fuzz-replay <target> <input>` | Replays one saved failing input against a fuzz target; never a gate. |
| `fuzz [target] [seconds]` | Fuzzes a target for a bounded time; never a gate. |
| `mutants` | Mutation testing over `libtransect` and `transect`; a report, never a gate. |
| `py-ty` | Astral's `ty` over the Python that `py-typecheck` covers and over the API proposal; a report, never a gate, until the maintainer decides. |
| `snapshots-review` | Reviews pending snapshots interactively. |
| `snapshots-accept` | Accepts snapshot changes without a terminal. |
| `wheel` | Builds the release wheel for this platform into `dist/`. |

## Gates

Each of these is described on [Quality gates](quality-gates.md).

| Recipe | What it does |
| --- | --- |
| `check` | Runs every gate in order and proves the worktree is unchanged. |
| `check-clean` | Proves the worktree matches a baseline, or is clean. |
| `lint` | Every hook in the gate configuration over every file. |
| `fmt-check` | rustfmt check, workspace and fuzz crate. |
| `toml-check` | taplo format check and lint. |
| `clippy` | Rejects inner `#![allow`, then clippy with warnings denied, workspace and fuzz crate. |
| `fuzz-build` | Builds the fuzz crate the way cargo-fuzz does. |
| `metrics` | rustqual over each crate. |
| `features` | Every feature combination compiles and passes clippy. |
| `coverage` | Line coverage of the Rust tests, with the 90% floor. |
| `doc` | The API reference with every rustdoc warning denied. |
| `deny` | Licences, bans and sources, for the workspace and the fuzz crate. |
| `deps-unused` | Unused dependencies, workspace and fuzz crate. |
| `py-lint` | ruff check and format check, with its positive control. |
| `py-typecheck` | mypy strict, with its positive control. |
| `py-pyright` | pyright strict over the same paths, with its positive control. |
| `api-proposal` | mypy, pyright and the completeness check over the Python API proposal under `.scratch/client-mvp/api/`, with its positive control. |
| `build-plan` | The completeness check over the build plan under `.scratch/client-mvp/plan/`, with its positive control. |
| `py-test` | pytest over the binding and the scripts. By hand, `just py-test --sign-off` runs the done check of [decision 0013](../decisions/0013-client-mvp.md) at full size, in about a quarter of an hour. |
| `py-stubtest` | The stub against the built module. |
| `wheel-smoke` | Installs the wheel offline into a fresh venv and imports it. |
| `wheel-smoke-floor` | The same on the Python 3.11 floor interpreter. |
| `version-check` | One version everywhere. |
| `check-docs` | Markdown lint, typos, the offline link check and the handbook validator. |
| `check-agents` | `AGENTS.md`, its adapters and the bridges of every skill this repository authors satisfy the agent contract. |
| `snapshots-check` | Snapshots match and none is orphaned. |
| `check-specs` | `allium check` over `docs/specs/`; every module must report no diagnostics. |
| `analyse-specs` | `allium analyse` over `docs/specs/`; every module must report no diagnostics and no findings. |

## Outside the gate

| Recipe | What it does |
| --- | --- |
| `audit` | Security advisories, workspace and fuzz crate. **Network.** |
| `check-links-online` | Every link, external ones included. **Network.** |
| `package-dry-run` | Packages `libtransect` and `transect` in dependency order and builds each from its package, uploading nothing. **Network.** |
| `site` | Builds the API reference site GitHub Pages serves into `target/doc`. |

## Related pages

- [Quality gates](quality-gates.md)
- [Develop locally](../how-to/develop-locally.md)
