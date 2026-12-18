# Typing spike: can a checker hold a write to its table's `TypedDict`?

- **Question:** ticket 38 asked the planning to verify typed rows, keys and tenants "as long as it doesn't end up being too much of a pain". Which shape of `write` lets mypy, pyright and ty check a `dict` against its table, with no cast and no annotation?
- **Who ran it:** the planning session (Claude Fable 5.2), on 2026-12-18 UTC, on arm64 macOS.
- **Measured** with the repository's own pinned checkers, each targeting Python 3.11: mypy 2.4.0 (`--strict`), pyright 1.1.414 (strict) and ty 1.4.0. Every result below is measured. The files are in `typing-spike/`, and `typing-spike/run.sh` runs them again with no network.
- **Corroborated** by research sweep 4, which measured the same question on its own, with mypy 2.5.0, pyright 1.1.414 and ty 1.5.0 on Linux, and reached the same result for variants A, D and E. It did not try variant C.

## The scenes

`use_ok.py` holds calls that are all correct: a bare `dict` on the handle, then writes to tables that declare two tenant levels, one and none; a keyed write; a tenant named on a write; a handle with no tenant; and a row and a tenant held in annotated variables. `use_bad.py` holds eleven mistakes, B1 to B11. The `_d` and `_f` files are the same scenes with the write spelt as that variant spells it.

## The variants

| | The call | How the stub types it |
| --- | --- | --- |
| A | `client.write(table, row)` | `write(table: Table[RowT], row: RowT)`: the obvious way |
| C | `client.write(table, row)` | the table carries the write's whole signature, and `write` takes "what this table takes" (a `ParamSpec` read from a method the table declares) |
| D | `table.write(client, row)` | `write` is a method of `Table[RowT]`, so `RowT` is fixed before the `dict` is looked at |
| F | `client.to(table).write(row)` | `to` returns a `Writer[RowT]`, and `write` is its method |
| E | as D, and `Client[TenantT]` | the handle's tenant is typed too; a table takes any handle whose tenant supplies its levels |

## What each checker did

Correct calls (`use_ok`): does the checker pass all of them?

| | mypy 2.4.0 | pyright 1.1.414 | ty 1.4.0 |
| --- | --- | --- | --- |
| A | fails every write | fails every write | fails every write |
| C | passes | passes | fails 3 of 11 writes: each call that passes two `dict`s written in place |
| D | passes | passes | passes |
| F | passes | passes | passes |
| E | fails the 4 writes through a handle opened with a bare `dict` | the same 4 | the same 4 |

Mistakes (`use_bad`): which are reported?

| Mistake | A | C | D | F | E |
| --- | --- | --- | --- | --- | --- |
| B1 wrong value type, B2 missing key, B3 unknown key | lost among false reports | all three | all three | all three | all three |
| B4 keyed table with one `dict`, B5 time series with two, B6 key and values swapped | lost | all three | all three | all three | all three |
| B7 wrong level on the write, B8 tenant named for a tenant-free table | lost | all three | all three | all three | all three |
| B9 misspelt level on the handle, B10 handle lacks a level | no | no | no | no | **all three** |
| B11 a `dict` built without its `TypedDict` annotation | lost | all three | all three | all three | all three |

"All three" means mypy, pyright and ty each report it. B11 is not a mistake at run time. It is the cost of typed rows in Python: a `dict` held in a variable needs `row: RequestLog = {...}`, or it is a plain `dict[str, object]` to every checker.

## Why A fails

Each checker sees `RowT` twice, in `Table[RowT]` and in `row: RowT`, and tries to satisfy both at once. It infers the `dict` first, as `dict[str, str | int]`, then cannot make that equal `RequestLog`. mypy says `Cannot infer value of type parameter "RowT"`. pyright and ty widen to `RequestLog | dict[str, str | int]` and then report the table as the wrong argument. Sweep 4 found the same under every bound it tried, and cites mypy issue 19201.

## What E costs

A bare `dict` is never a `TypedDict` to a checker, so `get_client(tenant={"org": "a", "project": "b"})` gives a `Client[dict[str, str]]`, and no tenant-scoped table takes it. The handle needs one of:

```python
scope: OrgProject = {"org": "a", "project": "b"}          # an annotation
with confluence.get_client(tenant=scope) as client: ...

with confluence.get_client(tenant=OrgProject(org="a", project="b")) as client: ...   # the class, called
```

With either, one handle serves tables with fewer levels and tenant-free tables with no cast (measured: lines 52 to 56 of `use_ok_d.py` pass in all three). A handle with no tenant can then write to a tenant-scoped table only by naming a tenant on the write, though at run time that write is kept and marked `unattributed`.

## What C costs

- ty 1.4.0 reports a correct call when two `dict`s are written in place in one call: a keyed write, or a row with `tenant=`. It reports the same calls correctly when one `dict` is in a variable. In the proposal's scenes and tests that is 22 false reports, all of this one kind.
- The table needs one method that application code never calls, `_transect_write`, so that the checker can read the signature from it.
- A call that fits is reported well. mypy: `Missing key "status" for TypedDict "RequestLog"`. pyright: `"status" is required in "RequestLog"`.

## Not measured

- Newer checkers than the repository pins: mypy 2.5.0 and ty 1.5.0 exist (read in sweep 4). Whether ty 1.5.0 still fails variant C is not known.
- Editors: what a hover or a completion shows for each variant.
- The run-time side of any variant. No code exists.
