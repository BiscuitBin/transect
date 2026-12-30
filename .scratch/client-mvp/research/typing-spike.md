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

- ty 1.4.0 reports a correct call when two `dict`s are written in place in one call: a keyed write, or a row with `tenant=`. It reports the same calls correctly when one `dict` is in a variable. In the proposal's scenes and tests, as first written with a loose handle, that was 22 false reports, all of this one kind.
- The table needs one method that application code never calls, `_transect_write`, so that the checker can read the signature from it.
- A call that fits is reported well. mypy: `Missing key "status" for TypedDict "RequestLog"`. pyright: `"status" is required in "RequestLog"`.

## The handle, checked the way the write is

On 2026-12-18 the maintainer kept variant C for the write and asked of the handle: "Why not make it similar to the write call? lets consider what that would look like and what the tradoffs would be." Four more variants answer that. Each keeps C's `client.write(table, row)` and gives the handle a type, `Client[Tenant]`. All figures are measured with the same pinned checkers, by `run.sh`.

```python
# G1: the tenant's class first
with confluence.get_client(OrgProject, {"org": "a", "project": "b"}) as client: ...

# G2, G4, G5: a scope declared once, beside the tables. It carries the call's signature,
# as a table carries the write's.
org_project = confluence.scope(OrgProject)
with confluence.get_client(org_project, {"org": "a", "project": "b"}) as client: ...
```

| Variant | Correct calls reported in error | Mistakes reported, of 12 | The handle mistakes B9, B10 | B12 |
| --- | --- | --- | --- | --- |
| C, the stub today (loose handle) | mypy 0, pyright 0, ty 3, of 11 | 9 of the first 11 | neither | not planted |
| G1 class first | mypy 4, pyright 4, ty 6, of 11 | 12 | both | yes |
| G2 scope, two write signatures | mypy 0, pyright 0, ty 4, of 13 | 12 | both | yes |
| G4 scope, one write signature | mypy 1, pyright 1, ty 4, of 13 | 11 | both | no |
| G5 as G2, loose spelling kept beside it | mypy 0, pyright 0, ty 3, of 13 | 10 (through the loose spelling) | neither through the loose spelling | yes |

B12 is new: a handle with no tenant writes to a table that declares one, and the write names none. At run time the row is kept and marked `unattributed`. The G files add two correct calls: a handle with one level writing to a one-level table, and the same handle writing to a two-level table with the whole tenant named on the write.

- **G1 fails as E did.** With `get_client(tenant_type: type[T], tenant: T)` each checker still infers the `dict` first, so the handle is not a `Client[OrgProject]` and four correct writes are reported.
- **G2 works because it is the write's own device.** `Scope[T]` has a method `_opens(self, tenant: T) -> Client[T]`; `get_client(scope: _Opens[P, R], *args: P.args, **kwargs: P.kwargs) -> R` reads the signature from the scope, and the `dict` is then checked against `OrgProject` itself. A misspelt level is reported on the `get_client` line: pyright, `Argument of type "dict[str, str]" cannot be assigned to parameter "tenant" of type "OrgProject"`; ty, `Unknown key "ogr" for TypedDict OrgProject`.
- **A checked handle serves smaller tables with no cast.** `Client` is covariant in its tenant, and a `TypedDict` with more keys is assignable to one with fewer, so a `Client[OrgProject]` writes to a table that declares `Org`, and any handle writes to a tenant-free table.
- **What G2 costs: the write's messages.** `write` needs two signatures, one for "the handle supplies the tenant" and one for "the write names it". With an overload, mypy words every mistake on a write as `No overload variant of "write" of "Client" matches argument types "Table[RequestLog, OrgProject]", "dict[str, str]"`, where variant C says `Incompatible types (expression has type "str", TypedDict item "status" has type "int")`. pyright keeps its clear second line only if the overload that names a tenant is listed first (measured both ways): `Argument of type "dict[str, str]" cannot be assigned to parameter "row" of type "RequestLog"`. ty keeps its clear line either way.
- **What G4 costs: one mistake and one correct call.** With one signature the messages stay as C's. But a tenant on the write cannot then be required when the handle has none, so B12 goes unreported, and a handle with one level cannot write to a two-level table even when the write names the whole tenant: that correct call is reported by all three.
- **G5 is two ways to open a handle.** `get_client(tenant={...})` stays and gives a `Client[Any]`, which every write accepts. The checked spelling sits beside it. Nothing existing changes, and a checker helps only those who use the scope.
- **All of G2, G4 and G5 add one call and one name**: `Confluence.scope(TenantClass)` and `Scope`. The specification has no rule for it: it is a typing device of the Python binding, and at run time it would hold the class and nothing else.
- ty's false reports are the same kind as under C: a call with two `dict`s written in place.

### What the maintainer chose, and one more variant

On 2026-12-18 the maintainer chose "Declared scope, checked in full": G2. The spike's G2 gives a tenant-free table a class of its own. **G6** removes that: one `Table[Row, Tenant]` class, where a tenant-free table is `Table[Row, None]` and each of the two methods a write reads is overloaded on the type of `self`. Measured: G6 gives the same figures as G2 in all three checkers (no correct call reported by mypy or pyright, all 12 mistakes reported), and the same holds for a tenant-free keyed table, `KeyedTable[Key, Value, None]`: both handles write to it, and a tenant named on such a write is reported (B13). ty reports 6 of G6's 15 correct writes, each one a call with two `dict`s written in place. The proposal's stub has G6, so `Table` and `KeyedTable` stay the only table names.

**One more cost, measured after the answer (B14).** A tenant that reaches `get_client` as a plain `dict[str, str]`, for example a function's parameter or a value read from a request, is reported by all three checkers. It is not a mistake at run time. It is B11's cost again, for tenants: the value needs its `TypedDict` as its annotation where it is built, or a `cast`. The proposal's own tests needed that cast twice, each time to hand a deliberately wrong tenant to a handle.

On the proposal itself (the stub, six scenes and 91 tests) ty 1.4.0 then reports 10 lines, all `no-matching-overload` on a correct call that passes two `dict`s written in place. Under the loose handle it reported 22 diagnostics on the same kind of call.

## Not measured

- Newer checkers than the repository pins: mypy 2.5.0 and ty 1.5.0 exist (read in sweep 4). Whether ty 1.5.0 still fails variant C is not known.
- Editors: what a hover or a completion shows for each variant.
- The run-time side of any variant. No code exists.
