---
title: "Maintain dependencies"
kind: "how-to"
audience: ["maintainer", "agent"]
canonical_for: ["dependency_updates"]
requires: []
---

# Maintain dependencies

Renovate proposes every version bump in this repository; nothing merges automatically.
`renovate.json` holds its configuration, which follows alliumpy's.

## What it tracks, and how

| Pin | Where | Arrives |
| --- | --- | --- |
| Crates, except `duckdb` | `Cargo.lock`, `fuzz/Cargo.lock`, ranges in the manifests | Grouped, one pull request, opened without approval once a release is seven days old; lockfile-only within the caret ranges. |
| DuckDB | the `duckdb` crate's range and `Cargo.lock`, and `python-duckdb` in `pyproject.toml` together | Held for dashboard approval. No gate compares the two: check that both name one DuckDB release (the crate's 1.20001.0 is DuckDB 2.0.1). The core also reads the text of two kinds of DuckDB's errors, as said below. |
| GitHub Actions | SHA and version comment in every workflow and the setup action | Grouped, opened without approval after seven days. |
| Rust toolchain | `rust-toolchain.toml` channel, `rust-version` in both manifests | Held for dashboard approval: a toolchain moves the lint set. |
| pixi tools | `pyproject.toml` exact pins (including maturin and uv) | Held for dashboard approval; the app relocks `pixi.lock`. |
| cargo-nextest | `pyproject.toml` and `.config/nextest.toml` together | Held for dashboard approval. |
| Tool lists | `tools.txt`, `tools-source.txt` | Held for dashboard approval. |
| Python floor | `python_floor` in the `Justfile`, 3.11 only | Held for dashboard approval. |
| biscuit-games-tooling | its tag in `pyproject.toml` | Held for dashboard approval. The Allium checker's pin rides this tag. |
| pixi itself | `requires-pixi` and the setup action's `pixi-version` together | Held for dashboard approval. |
| Hook revisions | both prek configurations | Held for dashboard approval. |
| Lockfile maintenance | all three lockfiles | Held for dashboard approval. |

The `setup-python` floor input moves by hand; the tooling interpreter moves only within
3.14, and lychee's revision and its two `LYCHEE_VERSION` arguments move together. A vulnerability fix skips the approval hold.

## DuckDB's error messages

`crates/libtransect/src/store_error.rs` decides two things from the words of the bundled DuckDB:
`is_durable`, whether a commit that failed is in the file all the same, and `names_damage`, whether a
file is damaged. If a new release words them otherwise, stored rows can count as lost, or a damaged file
can be kept. `a_commit_that_is_too_large_to_checkpoint_is_stored_all_the_same` and
`damage_is_recognised_wherever_it_is` in `store_tests.rs` guard them, and run in `just test`. Before
you take an update of DuckDB, see that both pass, and never change them only to fit the new words.

## Taking an update

1. Approve it on the dependency dashboard issue if it is held.
2. Check out the pull request and run `just check`.
3. Read the lockfile diff. A new transitive dependency is a dependency added: it needs
   the review [decision 0005](../decisions/0005-dependency-policy.md) asks for.
4. Merge one release at a time.

## Moving the Allium checker

The `allium` binary is pinned inside the tooling package, not in a lockfile
([decision 0012](../decisions/0012-project-managed-allium-cli.md)). It moves only when the
package's tag moves. After taking that update, run `just install-allium`, then
`just check-specs` and `just analyse-specs`: a new checker may report what the old one
missed. Verify again every waiver and every workaround listed on
[Work with the specifications](work-with-the-specs.md).

## Related pages

- [Decision 0005: Dependency policy](../decisions/0005-dependency-policy.md)
- [Scheduled maintenance](../operations/maintenance.md)
