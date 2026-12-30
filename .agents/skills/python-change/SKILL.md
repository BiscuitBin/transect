---
name: python-change
description: Implement or review a change to the Python package, its stub, its tests or the repository scripts with the stubtest, pytest and wheel-smoke evidence the invariants require.
---

# Change the Python surface

1. Read `AGENTS.md` and `crates/transectpy/python/transectpy/_transectpy.pyi` first. The
   stub is the canonical description of the Python API; what it does not describe does
   not exist to a user of the extension.
2. Decide where the change lands: behaviour belongs in the core (`rust-change`). What
   Python sees is written in `python/transectpy/_api.py` and the modules beside it, on the
   private handles that `src/bridge.rs` makes and `_bridge.pyi` describes. A public name
   goes into `_api.__all__`, the stub and `__init__.py`.
3. For an exposed API change, change the three artefacts together: the stub, the
   package (with the Rust binding where it needs one) and the pytest case under
   `crates/transectpy/tests/`. Write the pytest case first and watch it fail against a
   rebuilt extension.
4. Repository scripts under `scripts/` are tested under `tests/scripts/`, test-first.
5. Run `just py-lint`, `just py-typecheck`, `just py-pyright`, `just py-test`,
   `just py-stubtest`, `just wheel-smoke`, `just wheel-smoke-floor` and
   `just version-check`, in that order,
   then `just check`. A stubtest failure is a disagreement to resolve, never an allowlist
   entry without a reason beside it. `just py-test` rebuilds the extension first.
6. Report by `file:line`: what changed in the stub, binding and test.
