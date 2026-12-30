---
title: "Repository map"
kind: "project"
audience: ["contributor", "maintainer", "agent"]
canonical_for: ["repository_layout"]
requires: []
---

# Repository map

Where everything lives. Paths are relative to the repository root.

## Code

| Path | What it is |
| --- | --- |
| `crates/libtransect/` | The core crate, with every behaviour. [Architecture](../explanation/architecture.md) says what its modules do. The `*_tests.rs` files beside them are unit tests. `benches/version.rs` is the divan benchmark, which measures `version()` only. |
| `crates/transect/` | The Rust client API crate. `src/lib.rs` re-exports the core's API. |
| `crates/transectpy/` | The PyO3 binding crate (`src/`), its maturin manifest (`pyproject.toml`), the Python package under `python/transectpy/` (with the hand-written stubs `_transectpy.pyi`, the public API, and `_bridge.pyi`, the private module), and the Python tests under `tests/`: the test receiver is `receiver.py`, and the done check is `test_done.py`, `test_done_faults.py` and the `done_*.py` files. `test_how_to.py` runs the examples of [Use the Python client](../how-to/use-the-python-client.md). |
| `fuzz/` | The fuzz crate, outside the workspace, with its own `Cargo.lock` and the `frames` and `definitions` targets. |
| `scripts/` | `initialize.sh`, `version_check.py` and `check_agents.py`. |
| `tests/` | The scripts' tests (`tests/scripts/`), the lint and type-check positive-control fixtures (`tests/fixtures/py-lint-violation/`) and the installed-wheel smoke (`tests/fixtures/smoke/`). |

## Configuration

| Path | What it configures |
| --- | --- |
| `Cargo.toml`, `Cargo.lock` | The workspace, its shared version, lint policy and dependency ranges, and the pin. |
| `rust-toolchain.toml` | The exact Rust release. |
| `pyproject.toml`, `pixi.lock` | The pixi tool environment and the ordered gate list for `just check`; not a Python package. |
| `tools.txt`, `tools-source.txt` | Tools conda-forge lacks, installed into `.tools/`. The Allium checker lands there too, pinned by the tooling package. |
| `Justfile` | Every command. |
| `clippy.toml`, `rustfmt.toml`, `taplo.toml`, `rustqual.toml`, `.config/nextest.toml` | The Rust gates. |
| `deny.toml` | The dependency policy. |
| `ruff.toml`, `mypy.ini`, `pyrightconfig.json` | The Python gates. |
| `.pre-commit-config.yaml`, `.pre-commit-fix.yaml` | The hook gate and the fixers. |
| `.markdownlint-cli2.jsonc`, `_typos.toml`, `lychee.toml`, `.editorconfig` | The document and text checks. |
| `.github/actions/setup/`, `.github/workflows/ci.yml` | The CI setup action and workflow. |
| `.github/workflows/{audit,fuzz,mutants,pages}.yml` | The scheduled and deploy workflows. |
| `.github/workflows/release-pypi.yml`, `.github/workflows/release-crates.yml` | The PyPI and crates.io release workflows; see [Cut a release](../how-to/release.md). |
| `renovate.json` | The dependency bot's configuration. |

## Documents

| Path | What it is |
| --- | --- |
| `docs/` | This handbook; `docs/manifest.yml` registers every page. |
| `docs/specs/` | The Allium specifications. `transect-client.allium` specifies the client. [Decision 0013](../decisions/0013-client-mvp.md) adopts the part the MVP needs, as [decision 0014](../decisions/0014-one-writer-for-every-process.md) changes it, and the rest is a proposal; see [Work with the specifications](../how-to/work-with-the-specs.md). |
| `AGENTS.md` | The canonical agent contract. `CLAUDE.md` and `.github/copilot-instructions.md` point to it; `.agents/skills/` holds the canonical skills, bridged by `.claude/skills/` and `.codex/skills/`, and beside them the Allium skills vendored from upstream, which `skills-lock.json` names ([decision 0011](../decisions/0011-vendored-allium-skills.md)). |
| `README.md`, `CHANGELOG.md`, `SECURITY.md` | The entry files: what the project is, the single changelog, and how to report a vulnerability. |
| `crates/*/README.md`, `crates/*/LICENSE` | Each crate's README and a copy of the root `LICENSE`, which the crate package and the wheel ship; `crates/transectpy/README.md` is the wheel's PyPI long description. |
| `.scratch/` | Tracked tickets: the bootstrap tickets, and under `client-spec/` the tickets for what the client specification deferred or leans on, with the context they share, their review procedure and the research files they write; and under `client-mvp/` the plan for building the MVP that decision 0013 adopts, with its context, its Python API proposal, its research, the measurements of the built client among it, and its build tickets. Decision 0014 supersedes the plan where it says so. `.gitignore` ignores everything else under `.scratch/`; a new file under `client-spec/` or `client-mvp/` is tracked like any other. |

## Generated and local, never committed

`target/`, `dist/`, `.pixi/`, `.tools/`, `ai_tmp/` (agent scratch), `mutants.out*/` and the
fuzz corpora are gitignored; `.gitignore` gives each a reason.

## Related pages

- [Architecture](../explanation/architecture.md)
- [Commands](../reference/commands.md)
