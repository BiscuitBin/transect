---
title: "Quality gates"
kind: "reference"
audience: ["contributor", "maintainer", "agent"]
canonical_for: ["quality_gate_reference"]
requires: []
---

# Quality gates

`just check` runs the recipes listed under `[tool.biscuit-games-tooling] recipes` in
`pyproject.toml`, in this order, snapshotting the worktree before the first and
comparing after each, then runs `check-clean`. A recipe that fails, or that changes the
worktree, stops the run. On success it prints
`All checks passed and the worktree is unchanged.`

| # | Gate | What it proves | CI job |
| --- | --- | --- | --- |
| 1 | `check-toolchain` | cargo is rustup's proxy for the pinned release. | `rust`, both platforms |
| 2 | `lock-check` | `Cargo.lock`, `fuzz/Cargo.lock` and `pixi.lock` match their manifests. | `rust`, both platforms |
| 3 | `lint` | Every hook in `.pre-commit-config.yaml` passes over every file. | `documents` |
| 4 | `fmt-check` | Rust is formatted. | `rust`, Linux |
| 5 | `toml-check` | TOML is formatted and valid. | `rust`, Linux |
| 6 | `clippy` | The lint policy of [decision 0004](../decisions/0004-lint-policy.md) holds, with no inner `#![allow`. | `rust`, Linux |
| 7 | `fuzz-build` | The fuzz crate builds under cargo-fuzz. | `rust`, Linux |
| 8 | `metrics` | Complexity, cohesion and coupling stay within `rustqual.toml`. | `rust`, Linux |
| 9 | `features` | Every feature combination compiles and passes clippy. | `rust`, Linux |
| 10 | `test-doc` | The doctests pass. | `rust`, both platforms (through `test`) |
| 11 | `coverage` | The Rust tests pass and cover at least 90% of lines. | `coverage` |
| 12 | `doc` | The API reference builds with no warning. | `rust`, Linux |
| 13 | `deny` | The dependency policy of [decision 0005](../decisions/0005-dependency-policy.md) holds. | `deny` |
| 14 | `deps-unused` | No dependency is unused. | `rust`, Linux |
| 15 | `py-lint` | ruff passes, and its positive control fails. | `python`, both platforms |
| 16 | `py-typecheck` | mypy strict passes, and its positive control fails. | `python`, both platforms |
| 17 | `py-pyright` | pyright strict passes over the same paths, and its positive control fails. | `python`, both platforms |
| 18 | `api-proposal` | The Python API proposal of [decision 0013](../decisions/0013-client-mvp.md) passes mypy and pyright, places every call, field and setting of the specification's surfaces, and its positive control fails both checkers. | `python`, both platforms |
| 19 | `build-plan` | The build plan places every rule [decision 0013](../decisions/0013-client-mvp.md) adopts in one component, one slice and one ticket, maps every surface, invariant and guarantee to a test, gives each test of the API proposal a ticket that waits for its fixtures, and reports each fault its positive control plants. | `python`, both platforms |
| 20 | `py-test` | The Python tests pass against a develop build. | `python`, both platforms |
| 21 | `py-stubtest` | The stub matches the built module. | `python`, both platforms |
| 22 | `wheel-smoke` | Exactly one `cp311-abi3` wheel installs offline and imports. | `python`, both platforms |
| 23 | `wheel-smoke-floor` | The same wheel works on CPython 3.11. | `python` and `wheel-smoke-py311`, both platforms |
| 24 | `version-check` | One version everywhere ([decision 0006](../decisions/0006-single-version.md)). | `python`, both platforms |
| 25 | `check-docs` | The documents lint clean and the handbook contract holds. | `documents` |
| 26 | `check-agents` | `AGENTS.md`, its adapters and the bridges of every skill this repository authors satisfy the agent contract; the vendored skills are left out ([decision 0011](../decisions/0011-vendored-allium-skills.md)). | `documents` |
| 27 | `snapshots-check` | Snapshots match and none is orphaned. | `rust`, Linux |
| 28 | `check-specs` | Every module under `docs/specs/` reports an empty `diagnostics` array to `allium check`. | `documents` |
| 29 | `analyse-specs` | Every module reports an empty `findings` array to `allium analyse` too. | `documents` |

Gates 28 and 29 run the pinned `allium` binary from the gitignored `.tools/bin`, and so
does `lint`, through two hooks. A worktree without the binary fails all three until
`just install-allium` installs it
([decision 0012](../decisions/0012-project-managed-allium-cli.md)). Neither exit code is
the verdict: the recipes read the JSON the tool prints. The waiver terms are on
[Work with the specifications](../how-to/work-with-the-specs.md).

The `check` job also runs `just check` whole on both platforms. Every CI job ends by
proving the worktree clean: `just check-clean` where it has `just`, `git status` in
`wheel-smoke-py311`. The `ci-ok` job needs every other job and fails if any failed, was
cancelled or was skipped; it is the one status branch protection should require.

The jobs that compile DuckDB share a compiler cache for its C++, one for each system. The
`check` job fills and saves it, before its gate, when the compiler, DuckDB or the flags have
changed; the others only read it. Release workflows never use it, so what ships is compiled
from source. The setup is in `.github/actions/setup/`, and its settings are the
`compiler-cache-*` recipes.

## Related pages

- [Commands](commands.md)
- [Work with the specifications](../how-to/work-with-the-specs.md)
- [Decision 0004: The lint policy](../decisions/0004-lint-policy.md)
