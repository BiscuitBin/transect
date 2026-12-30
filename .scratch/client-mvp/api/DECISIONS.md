# The API proposal: what it chooses, and what is yours to choose

`transectpy/__init__.pyi` is the proposal. Decision 0013, "Names", asks for it and says what it must settle: calls, settings, exceptions, the logger's name, the log fields, how a host says "not given" apart from `None`, and what a `write()` with no argument does. This page lists every choice the stub makes. The maintainer answered on 2026-12-18: `../CONTEXT.md` has each answer word for word. Choices 1 to 20 are decided. Choices 21 to 24 followed from the answer on choice 2. They were put to the maintainer afterwards, who approved all four on 2026-12-18 at 07:23 UTC.

Final already, and not reopened: `Confluence`, `establish`, the word "reporter", `ClientClosedError`.

## Two choices that the checkers measured

`../research/typing-spike.md` has the measurements. Both went to the maintainer with the checkers' own output, and both are decided.

| # | Choice | The stub has | Also measured |
| --- | --- | --- | --- |
| 1 | How a write is spelt | `client.write(table, row)`, as ticket 38 chose. It passes mypy and pyright. ty 1.4.0 falsely reports a call that passes two `dict`s written in place. **Decided 2026-12-18: keep the call** | `table.write(client, row)` and `client.to(table).write(row)`: both pass all three checkers. Each changes the call ticket 38 chose |
| 2 | Whether the handle's tenant is checked | Yes, through a declared scope: `org_project = confluence.scope(OrgProject)`, then `confluence.get_client(org_project, {...})`. The scope carries the call's signature as a table carries the write's, so a bare `dict` is checked. `Client` is `Client[Tenant]`; a handle with more levels serves a table with fewer, and any handle serves a tenant-free table. **Decided 2026-12-18: "Declared scope, checked in full"**, after the maintainer asked "Why not make it similar to the write call?" | Loose, `get_client(tenant=...)` taking any mapping: no checker reports a misspelt or missing level. A plain typed argument, or the tenant's class first: each fails 4 of 11 correct calls. A scope with one `write` signature: keeps mypy's clear messages, misses a write with no tenant anywhere and reports one correct call. Both spellings side by side |

## The rest of 0013's list

| # | Item | The stub has | Why, and what else was looked at |
| --- | --- | --- | --- |
| 3 | Calls | `Confluence(config)`, `time_series`, `keyed_state`, `establish`, `get_client`, `diagnostics()`, `client.write`; and `scope`, added by the answer on choice 2 | Ticket 38's three calls, and one method for the snapshot. `tenant=` has no default on a declaration, so leaving it out is an error (ticket 38, item 18) |
| 4 | Settings | `Config`, `Production`, `Producer`, `Component`: small classes with keyword arguments | Ticket 43: "small typed objects". The folder is `root`, the specification's word; the hand-backs' previews said `location` |
| 5 | Times | `timedelta` for every time setting | A number of seconds is the other Python habit. `timedelta` cannot be read in the wrong unit, and a wrong type is refused loudly either way |
| 6 | "Not given" | `Producer(host=DETECT)` by default, text to set it, `None` to send none. `DETECT` is the one member of a private `Enum` | Sweep 4 measured that a one-member `Enum` is the only form all three checkers narrow, without `typing_extensions`. PEP 661 arrives with Python 3.15 |
| 7 | Exceptions | `DeclarationError` and `EstablishError`, each a plain `Exception`; `ValueError` and `TypeError` from `Config`; `ClientClosedError(RuntimeError)` | One class for each loud surface. The specification names no refusal reason and no order between refusals, so the stub adds no subclass for each reason |
| 8 | The logger's name | `"transectpy"`, also as `LOGGER_NAME` | The package's name, as `logging.getLogger(__name__)` gives |
| 9 | The log fields | Flat attributes on the record, each starting `transect_`, with `transect_event` saying which kind of record it is. One `TypedDict` for each kind | The prefix cannot clash with a field `logging` reserves; sweep 4 measured that a clash raises `KeyError`. One nested `transect` field was the other form |
| 10 | `write()` with no argument | Counted in `discarded_foreign_table`, and returns | It names no table, as a first argument that is not a table does not (ticket 41, "Wrong call"). The other choice is to let Python raise `TypeError` |

## Smaller choices the stub makes

| # | Choice | Why |
| --- | --- | --- |
| 11 | A fake run's records are on the run: `FakeRun.recorded_writes` | The specification keeps each fake run's records with that run. The prototype sketch kept them on `Fake` |
| 12 | A write whose first argument is not a table is counted and not recorded | A record names its table, and there is none to name. The specification does not model this call |
| 13 | A keyed write is recorded with its key and values in one mapping | The specification's `RowValues` is one set of columns |
| 14 | Fixed sets of values are `Literal` strings, not `Enum` classes | Ticket 43's guidance allows either. A test compares with a plain string |
| 15 | The snapshot's tables are a mapping by `(namespace, name)` | A table is known by those two within a confluence |
| 16 | A field only a production run has is `None` for a fake run | One class for both, as establish yields one kind of run |
| 17 | `Json` is `dict`, `list` and scalars, not `Mapping` and `Sequence` | A `tuple` does not fit a json column, so the type should not admit one |
| 18 | A table handle shows `namespace`, `name` and `component`, and nothing else | Nothing in the specification reads more from a table |
| 19 | `Production` and `Producer` check nothing when made. Establish does | The specification puts every such refusal at establish. `Config` checks when made, as ticket 38 answered |
| 20 | No `typing_extensions`. Everything used is in Python 3.11 | One dependency fewer for every host |
| 21 | `Confluence.scope` checks nothing and stores nothing at run time | The specification has no rule for a scope: it is the Python binding's device for the type checker. A tenant that does not fit still shows in what becomes of each write, as the specification says. Chosen after the maintainer's answer on choice 2, and not put to them: theirs to overrule |
| 22 | A tenant-free table is `Table[Row, None]` and `KeyedTable[Key, Value, None]`, with no class of its own | Measured for both kinds of table (`research/typing-spike.md`, variant G6): one class serves, told apart by the type of `self`, so choice 2 adds no table name |
| 23 | A handle with no tenant is `get_client()`, and `Client[None]` | A write through it to a table that declares a tenant must name one, or a checker reports it. At run time the row is kept and marked `unattributed`, as before |
| 24 | A tenant held as a plain `dict[str, str]` is a checker error at `get_client` | A cost of choice 2 that the dialog did not show (measured: B14). The value takes its `TypedDict` as its annotation where it is built, as a row does, or a `cast`. Not a mistake at run time |

## What the stub does not have, on purpose

- A way to declare a snapshot state table. The MVP refuses one, so no method makes one.
- A way to delete a keyed entry.
- A reporter of the host's own (open question 34), a getter for the run id on the confluence, metrics, and configuration from the environment.
- Anything for a Rust host.
