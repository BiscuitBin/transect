# Research for the MVP build plan

Five wide sweeps, each run by a remote Antigravity session with Gemini 4 Neon from a written brief, and what the planning session measured itself. Read `../CONTEXT.md` first.

| File | Question |
| --- | --- |
| `01-rust-building-blocks.md` | Crates and `std` for the parts the core needs |
| `02-what-duckdb-already-does.md` | What the bundled engine and the `duckdb` crate guarantee |
| `03-how-comparable-clients-are-built.md` | How others split and test a client like this one |
| `04-python-typing-for-the-public-api.md` | Typed rows, keys and tenants in mypy, pyright and ty |
| `05-what-the-operating-system-does.md` | Locks, atomic file operations, bytes on disk, exit and fork, `wolfi-base` |
| `typing-spike.md` | What the planning session measured with the repository's own pinned checkers |
| `briefs/` | The briefs, as sent |

A sweep's report is that session's own work. Its labels and verdicts have not been reviewed as a whole. The plan uses a claim only after checking it.

## Claims the plan uses, and how each was checked

This table grows as the plan is written. A claim that is not in it has not been used.

| Claim | From | Checked by | Found |
| --- | --- | --- | --- |
| With `write(table: Table[RowT], row: RowT)`, a correct `client.write(table, {...})` fails in mypy, pyright and ty | Sweep 4, question 1 | Measured here with the pinned checkers: `typing-spike.md`, variant A | Holds |
| A write whose row type is fixed by its receiver passes all three checkers | Sweep 4, question 1 | Measured here: variants D and F | Holds |
| A bare `dict` given to a parameter typed by a type variable is not held to a `TypedDict` by any checker, and a `TypedDict` with more levels is assignable to one with fewer | Sweep 4, question 3 | Measured here: variants E and G1 | Holds |
| A bare `dict` is held to a `TypedDict` when a declared object carries the call's signature, for a handle's tenant as for a row | Not from a sweep: the maintainer's question of 2026-12-18 | Measured here: variants G2 and G6 | Holds in mypy and pyright. ty reports a correct call that passes two `dict`s written in place |
| conda-forge's pyright carries its JavaScript and needs no download, and the wrapper makes one network call on each run unless `PYRIGHT_PYTHON_IGNORE_WARNINGS` is set | Sweep 4, question 7 (measured there with the network cut off) | Read here in the installed wrapper, `pyright/_utils.py` of 1.1.414: the bundled `dist/` is used when the versions match, and the look for a newer release is skipped when that variable is set. No `~/.cache/pyright-python` appeared after a run. Not measured here with the network cut off | Holds as read |
| A log field given through `extra` that has a name `logging` reserves raises `KeyError` | Sweep 4, question 9 | Measured here on Python 3.14.10: `name`, `message` and `module` raise, `transect_kind` is accepted | Holds |
| A one-member `Enum` is a "not given" value that all three checkers accept in a signature | Sweep 4, question 5 | Measured here in part: the stub's `DETECT` passes mypy and pyright strict and ty. Narrowing on `is DETECT` was not tried here | Holds for the signature |
| PEP 661 is final for Python 3.15 and not in 3.11 to 3.14 | Sweep 4, question 5 | Not checked | Used only as background in `../api/DECISIONS.md` |
