# Research sweep 4: Python typing for the public API

- **Question:** what mypy, pyright and ty do with typed rows, keys and tenants, and how a PyO3 stub is kept honest.
- **Who ran it:** one remote Antigravity session (`agy --remote-agent`, Gemini 4 Neon, high), on 2026-12-18 UTC (2026-12-17, US Pacific), briefed by Claude Fable 5.2. The maintainer asked for the wide first searches to be run this way. The session used subagents of its own.
- **The brief:** `briefs/common.md` followed by `briefs/04-python-typing-for-the-public-api.md`. It names no project and no person.
- **What this file is:** the session's report, word for word, below the line. Its "Measured" and "Read" labels, its fit verdicts and its "My read" paragraphs are the session's own. SHA-256 of the report as fetched: `151d1a15a45fcf4e944d4e92fca19d2329f733a3f214e4cd4543102420ef51b7`.
- **How far to trust it:** nothing here is a decision, and nobody has reviewed the report as a whole. The plan uses a claim from it only after checking that claim. `README.md` beside this file lists each claim the plan uses, how it was checked and what was found.

---

# Sweep 4: Python Typing for the Public API

Date of sweep: **2026-12-18**  
Checker versions measured throughout (unless noted otherwise): **`mypy 2.5.0`** (compiled, `--strict --python-version 3.11` & `3.14`), **`pyright 1.1.414`** (`typeCheckingMode: "strict"`, `pythonVersion: "3.11"` & `"3.14"`), **`ty 1.5.0`** (`--python-version 3.11` & `3.14`), with **`typing-extensions 4.16.0`** on CPython **`3.11.18`**, **`3.12.16`**, **`3.13.18`**, and **`3.14.10`** (Linux x86_64 glibc 2.39, `node v22.23.5`).

---

## Summary Table

| # | Question | Leading Candidates | The One Fact That Matters Most |
|---|---|---|---|
| **1** | Generic table handle (`Table[RowT]` + `write`) | (A) Method on `Table` (`table.write(client, {...})`) or curried writer (`client[table].write({...})`); (B) `client.write(table, {...})` with unbound `RowT` on `Table`/`write` + `Mapping[str, object]` bound on factory only | **Measured:** `client.write(request_log, {"path": "/", "status": 200})` **fails in `mypy 2.5.0`** under *every* `RowT` bound (including unbound, [`python/mypy#19201`](https://github.com/python/mypy/issues/19201)), and **fails in `pyright 1.1.414` and `ty 1.5.0`** whenever `RowT` on `write` carries a `Mapping` bound; binding `RowT` on a receiver (`table.write` / `client[table].write`) passes all 3 with pinpoint field errors. |
| **2** | Keyed tables (`KeyedTable[KeyT, ValueT]`) | (A) Two methods (`write` + `write_keyed` or separate methods on `Table` vs `KeyedTable`); (B) One overloaded `write` | **Measured:** On a call that fits no overload, **`mypy 2.5.0` hides the TypedDict field error** behind `[call-overload]` + a dump of all overloads, whereas non-overloaded methods give pinpoint `[typeddict-item]` / `[typeddict-unknown-key]` errors; `pyright 1.1.414` and `ty 1.5.0` select the arity-matching overload and give identical diagnostics either way. |
| **3** | Typed tenants | (A) Covariant `Client[TenantT_co]` + `table.write(client, row)` + `scope(Scope).client({...})`; (B) Contravariant `Table[RowT, TenantT_contra]` + `client.write(...)` (pyright/ty only for literals); (C) `tenant: Mapping[str, str]` everywhere | **Measured:** A raw dict literal in `get_client(tenant={"org": "a", "project": "b"})` infers `dict[str, str]`, never a `TypedDict` (so it cannot satisfy any `TypedDict` tenant); `Scope` (`org, project`) is structurally assignable to `OrgOnly` (`org`) and `NoTenant` (`{}`) in all 3 checkers, and covariant `Client[TenantT_co]` + `scope(Scope).client({...})` + `table.write(...)` passes all 3 with zero casts. |
| **4** | Reading `TypedDict` at runtime (3.11–3.14) | `get_type_hints(cls, include_extras=True)` (+ MRO walk for totality) + `annotationlib` fallback on 3.14 | **Measured across 3.11–3.14:** `from __future__ import annotations` silently **corrupts `__required_keys__` and `__optional_keys__`** for `NotRequired`/`Required` on **all four** Python versions (even unaliased); PEP 728 (`closed`, `extra_items`) is absent from stdlib `typing` through 3.14 (`typing_extensions` only, `PSF-2.0` license flag). |
| **5** | "Not given" sentinel apart from `None` | (A) Public single-member `Enum` + `TypeAlias = Literal[UnsetEnum.UNSET]`; (B) `@final class Omit` singleton; (C) PEP 661 `sentinel` / `typing_extensions.Sentinel` | **Measured:** PEP 661 is **Final for Python 3.15** (not 3.11–3.14), and `pyright 1.1.414` rejects qualified `mod.UNSET` (`typing_extensions.Sentinel`) and fails entirely on lowercase `typing_extensions.sentinel`; single-member `Enum` is the only pattern that narrows on `if x is UNSET:` cleanly in all 3 checkers without `typing_extensions`. |
| **6** | Keeping a PyO3 stub honest & testing types | Hand-written `.pyi` (pure-Python wrapper over private `_native` module) + `mypy.stubtest` + `pyright --verifytypes` + `assert_type` & stacked per-checker ignores | **Measured:** `pyright --verifytypes` is purely static (scored a blatantly wrong stub 100%); only `mypy.stubtest` imports the binary. PyO3 `0.30.1` `experimental-inspect` still lacks `create_exception!`, `@overload`, and generic `#[pyclass]`; `pyo3-stub-gen 0.23.3` adds +96–103 crates and pulls disallowed **`Unicode-DFS-2016`**. |
| **7** | Running `pyright` and `ty` offline in CI | `ty 1.5.0` (single `MIT` Rust binary) + PyPI `pyright 1.1.414` (`pyright[nodejs]` or OS/conda `nodejs`) with `PYRIGHT_PYTHON_IGNORE_WARNINGS=1` | **Measured (`unshare -rn`):** `pyright 1.1.414` bundles JS `dist/` since Jan 2025, **but still makes an outbound PyPI JSON request on every CLI run** unless `PYRIGHT_PYTHON_IGNORE_WARNINGS=1` is set; `basedpyright` entered maintenance mode on 2026-11-24; `ty 1.5.0` reached 1.0 GA on 2026-12-01, runs offline in `0.044s`, and ships minor releases every 2–7 days (pin exact). |
| **8** | `fork` and exit with background threads | Fail-fast PID check (`std::process::id() != origin_pid`) + pure-Rust GIL-free worker + weakref Python `atexit` with short bounded deadline (2–5 s) | **Measured (`Python 3.12.16`):** CPython's 3.12+ `os.fork()` `DeprecationWarning` counts **OS threads** (`/proc/self/stat`, macOS `task_threads()`), so a Rust `std::thread::spawn` triggers it even without `import threading`. Under `abi3-py311`, PyO3 `0.30.1` disables `Py_IsFinalizing()` checks, so background Rust threads must never touch the GIL. |
| **9** | Library conventions (logging, exceptions, context managers) | `logging.getLogger(__name__)` + `NullHandler`; single `Exception` root (or Python-defined dual-inherited leaves via `import_exception!`); explicit `__enter__ -> Self` & `__exit__ -> None` (or `AbstractContextManager[T]` for opaque factories) | **Measured (`Python 3.12.16`, all 3 checkers):** Colliding `extra={...}` keys raise synchronous `KeyError` before handler dispatch (22 reserved keys incl. 3.12's `taskName`); PyO3 `create_exception!` lacks multiple inheritance (`PyO3/pyo3#4979`); annotating a non-suppressing `__exit__` as `-> bool` breaks reachability, narrowing, and pyright bound-variable checks across all 3 checkers. |

---

## 1. A Generic Table Handle (`Table[RowT]` and `write`)

### Measurement Setup (**Measured**, 2026-12-18)

Commands used for every variant below (with `pyrightconfig.json` setting `"typeCheckingMode": "strict"`, `"pythonVersion": "3.11"`):
- `mypy --strict --no-incremental --cache-dir=/dev/null --python-version 3.11 --show-error-codes <file>` (`mypy 2.5.0`)
- `pyright -p pyrightconfig.json` (`pyright 1.1.414`)
- `ty check --no-progress --color=never --output-format=concise --python-version 3.11 --extra-search-path . <file>` (`ty 1.5.0`)

Shared caller code (`valid.py` and `invalid.py`):
```python
class RequestLog(TypedDict):
    path: str
    status: int
    note: NotRequired[str]

request_log = confluence.time_series(RequestLog, namespace="web", name="request_log")
assert_type(request_log, confluence.Table[RequestLog])

# valid.py
client.write(request_log, {"path": "/", "status": 200})
client.write(request_log, {"path": "/", "status": 200, "note": "ok"})

# invalid.py
bad_int = confluence.time_series(int, namespace="web", name="bad_int")
bad_dc = confluence.time_series(BadRow, namespace="web", name="bad_dc")
bad_dict = confluence.time_series(dict[str, str], namespace="web", name="bad_dict")
client.write(request_log, {"path": "/", "status": 200, "extra": 1})   # wrong key
client.write(request_log, {"path": "/"})                              # missing required key
client.write(request_log, {"path": "/", "status": "200"})             # wrong value type
d: dict[str, object] = {"path": "/", "status": 200}
client.write(request_log, d)                                          # widened dict var
```

### Results Matrix Across `RowT` Bounds, Variance, and Call Shapes (**Measured**, 2026-12-18)

| Variant (`confluence/__init__.pyi`) | Rejects `int` / `BadRow` / `dict[str, str]` in `time_series`? | `valid.py` (`mypy` / `pyright` / `ty`) | `invalid.py` catches wrong key, missing key, wrong value, `dict[str, object]`? | Behavior on dict literal |
|---|---|---|---|---|
| **1. `RowT = TypeVar("RowT", bound=Mapping[str, object])`, invariant `Table[RowT]`** | Rejects `int`, `BadRow`; accepts `dict[str, str]` | **FAIL / FAIL / FAIL** | All 3 error, **but valid calls also fail** | All 3 widen `RowT` to `RequestLog \| dict[str, str \| int]` (or fail inference in mypy) because the dict literal satisfies `Mapping[str, object]` before `RowT` is pinned from `Table`. |
| **2. `RowT = TypeVar("RowT", bound=Mapping[str, Any])`, invariant `Table[RowT]`** | Rejects `int`, `BadRow`; accepts `dict[str, str]` | **FAIL / FAIL / FAIL** | Same false-positive failure on valid calls | Identical widening failure in all 3 checkers. |
| **3. `RowT = TypeVar("RowT")` (no bound), invariant `Table[RowT]`** | Rejects nothing in `time_series` | **FAIL / PASS / PASS** | mypy: fails inference even on valid; pyright: **PASS** (field-level errors); ty: **PASS** (table-mismatch error) | `pyright` & `ty` infer `RowT = RequestLog` from `table` and check literal; `mypy` still fails with `[misc]` ([`python/mypy#19201`](https://github.com/python/mypy/issues/19201), open). |
| **4. Factory-only bound** (`RowBoundT(bound=Mapping[str, object])` on `time_series`; **unbound** `RowT` on `Table`/`write`) | Rejects `int`, `BadRow`; accepts `dict[str, str]` | **FAIL / PASS / PASS** | mypy: fails valid; pyright & ty: **PASS** (catches all 4 bad writes) | Best `client.write(table, {...})` shape for `pyright` + `ty`; still fails `mypy` on dict literals (passes in `mypy` if caller writes `RequestLog(path="/", status=200)`). Verified identical under `--python-version 3.14`. |
| **5. Protocol `__getitem__(str) -> object`**, invariant `Table[RowT]` | Rejects `int`, `BadRow`; accepts `dict[str, str]` | **FAIL / FAIL / FAIL** | Same false-positive widening on valid calls | Dict literal satisfies `_RowProto`, triggering the exact same widening as `Mapping[str, object]`. |
| **6. Protocol `__required_keys__` / `__optional_keys__` (`ClassVar[frozenset[str]]`)**, invariant `Table[RowT]` | Rejects `int`, `BadRow`, **and** `dict[str, str]` in mypy/pyright | **FAIL / PASS / FAIL** | `ty` rejects `RequestLog` itself (`RequestLog` does not satisfy `_TypedDictProto`); mypy fails `write` inference | Only `pyright` accepts a `TypedDict` against a `__required_keys__` Protocol and checks dict literals cleanly. |
| **7. Covariant `Table[RowT_co]` (`bound=Mapping[str, object]`)** | Rejects `int`, `BadRow` | **PASS / PASS / PASS** | **DANGEROUS: 0/4 bad writes caught in ALL THREE checkers!** | Covariance allows `Table[RequestLog]` to widen to `Table[Mapping[str, object]]`, **silently accepting every wrong key, missing key, and wrong value type**. Never make `Table` covariant in `RowT`. |
| **8. Contravariant `Table[RowT_contra]`** | Unbound: rejects nothing; Bound: rejects `int`, `BadRow` | Unbound: **FAIL / PASS / PASS**; Bound: **FAIL / PASS / FAIL** | Unbound: pyright & ty catch all 4; Bound: only pyright passes valid | Contravariance lets `pyright` accept a `Mapping` bound on `RowT`, but `ty` still widens and `mypy` still fails. |
| **9. Receiver-bound `RowT`**: `table.write(client, {...})` or `client[table].write({...})` (`bound=Mapping[str, object]`, invariant `Table[RowT]`) | Rejects `int`, `BadRow`; accepts `dict[str, str]` | **PASS / PASS / PASS** (3.11 & 3.14) | **4/4 bad writes caught with field-level errors in ALL THREE checkers** | Because `RowT` is already bound on `Table[RequestLog]` / `TableWriter[RequestLog]` before `.write(...)` is called, the parameter type is concrete `RequestLog`, giving full bidirectional dict-literal checking in mypy, pyright, and ty. |

### Exact Checker Diagnostics (**Measured**, 2026-12-18)

**Shape A — `client.write(request_log, {...})` with factory-only bound (`Table[RowT]` unbound, invariant):**
- **`mypy 2.5.0`** (fails on valid **and** invalid dict literals; open issue [`python/mypy#19201`](https://github.com/python/mypy/issues/19201), read 2026-12-18):
  ```text
  valid.py:13: error: Cannot infer value of type parameter "RowT" of "write" of "Client"  [misc]
  ```
- **`pyright 1.1.414`** (`valid.py`: 0 errors; `invalid.py` pinpoint field errors):
  ```text
  invalid.py:13:60 - error: Argument of type "dict[str, str | int]" cannot be assigned to parameter "row" of type "RowT@write" in function "write"
    "extra" is an undefined item in type "RequestLog" (reportArgumentType)
  invalid.py:15:31 - error: Argument of type "dict[str, str]" cannot be assigned to parameter "row" of type "RowT@write" in function "write"
    "status" is required in "RequestLog" (reportArgumentType)
  invalid.py:17:55 - error: Argument of type "dict[str, str]" cannot be assigned to parameter "row" of type "RowT@write" in function "write"
    "Literal['200']" is not assignable to "int" (reportArgumentType)
  ```
- **`ty 1.5.0`** (`valid.py`: 0 errors; `invalid.py` reports mismatch on `table` rather than the offending dict key):
  ```text
  invalid.py:13:18: error[invalid-argument-type] Argument to bound method `Client.write` is incorrect: Expected `Table[RequestLog | dict[str, str | int]]`, found `Table[RequestLog]`
  invalid.py:15:18: error[invalid-argument-type] Argument to bound method `Client.write` is incorrect: Expected `Table[RequestLog | dict[str, str]]`, found `Table[RequestLog]`
  invalid.py:17:18: error[invalid-argument-type] Argument to bound method `Client.write` is incorrect: Expected `Table[RequestLog | dict[str, str]]`, found `Table[RequestLog]`
  ```

**Shape B — Receiver-bound `client[request_log].write({...})` / `request_log.write(client, {...})` (`bound=Mapping[str, object]`):**
- **`mypy 2.5.0`** (`valid.py`: 0 errors; `invalid.py`):
  ```text
  invalid.py:13: error: Extra key "extra" for TypedDict "RequestLog"  [typeddict-unknown-key]
  invalid.py:15: error: Missing key "status" for TypedDict "RequestLog"  [typeddict-item]
  invalid.py:17: error: Incompatible types (expression has type "str", TypedDict item "status" has type "int")  [typeddict-item]
  ```
- **`pyright 1.1.414`** (`valid.py`: 0 errors; `invalid.py`):
  ```text
  invalid.py:13:60 - error: Argument of type "dict[str, str | int]" cannot be assigned to parameter "row" of type "RequestLog" in function "write"
    "extra" is an undefined item in type "RequestLog" (reportArgumentType)
  invalid.py:15:31 - error: Argument of type "dict[str, str]" cannot be assigned to parameter "row" of type "RequestLog" in function "write"
    "status" is required in "RequestLog" (reportArgumentType)
  invalid.py:17:55 - error: Argument of type "dict[str, str]" cannot be assigned to parameter "row" of type "RequestLog" in function "write"
    "Literal['200']" is not assignable to "int" (reportArgumentType)
  ```
- **`ty 1.5.0`** (`valid.py`: 0 errors; `invalid.py`):
  ```text
  invalid.py:13:31: error[invalid-argument-type] Argument to bound method `TableWriter.write` is incorrect: Expected `RequestLog`, found `dict[str, str | int]`
  invalid.py:13:60: error[unknown-typed-dict-constructor-key] Unknown key "extra" for TypedDict `RequestLog`
  invalid.py:15:31: error[invalid-argument-type] Argument to bound method `TableWriter.write` is incorrect: Expected `RequestLog`, found `dict[Literal["path"], str]`
  invalid.py:15:31: error[missing-typed-dict-key] Missing required key 'status' in TypedDict `RequestLog` constructor
  invalid.py:17:31: error[invalid-argument-type] Argument to bound method `TableWriter.write` is incorrect: Expected `RequestLog`, found `dict[Literal["path", "status"], str]`
  invalid.py:17:55: error[invalid-argument-type] Invalid argument to key "status" with declared type `int` on TypedDict `RequestLog`: value of type `Literal["200"]`
  ```

### My Read (Q1)
Keeping `client.write(request_log, {"path": "/", "status": 200})` literally as written carries a hard cost under `mypy 2.5.0`: because mypy does not propagate `RowT` solved from argument 1 as the contextual type of a dict literal in argument 2 ([`python/mypy#19201`](https://github.com/python/mypy/issues/19201)), mypy users must either write `RequestLog(path="/", status=200)` or annotate a variable (`row: RequestLog = {...}`), and even `pyright`/`ty` only accept dict literals when `RowT` on `Table` and `write` is **unbound** (moving `bound=Mapping[str, object]` to `time_series` alone), with `ty` still emitting noisy union-on-`Table` errors instead of key-level messages. Moving the `write` method onto a table-bound receiver (`request_log.write(client, {...})` or `client[request_log].write({...})` / `client.for_table(request_log).write({...})`) trades away the single `client.write(table, row)` call shape, but buys 0-cast dict-literal checking and field-level diagnostics across all three checkers (`mypy 2.5.0`, `pyright 1.1.414`, and `ty 1.5.0`) while keeping `bound=Mapping[str, object]` everywhere.

---

## 2. Keyed Tables (`KeyedTable[KeyT, ValueT]`)

### Setup & Comparison (**Measured**, 2026-12-18)

Stubs tested with factory-only `Mapping[str, object]` bounds and unbound `RowT`/`KeyT`/`ValueT` on `Table`/`KeyedTable`/`write` (so `pyright` and `ty` accept dict literals cleanly; `mypy` also tested with typed `SettingKey(...)` / `Setting(...)` values and with non-generic overloads in Q3):
```python
# Variant A: one overloaded write
class Client:
    @overload
    def write(self, table: Table[RowT], row: RowT, /) -> None: ...
    @overload
    def write(self, table: KeyedTable[KeyT, ValueT], key: KeyT, value: ValueT, /) -> None: ...

# Variant B: two methods
class Client:
    def write(self, table: Table[RowT], row: RowT, /) -> None: ...
    def write_keyed(self, table: KeyedTable[KeyT, ValueT], key: KeyT, value: ValueT, /) -> None: ...
```

### Measured Output When a Call Fails or Fits No Overload (`mypy 2.5.0`, `pyright 1.1.414`, `ty 1.5.0`)

| Failure Case | `mypy 2.5.0` (Overloaded vs. Two Methods) | `pyright 1.1.414` (Overloaded vs. Two Methods) | `ty 1.5.0` (Overloaded vs. Two Methods) |
|---|---|---|---|
| **Valid calls (dict literals)** | Both FAIL `[misc]` (Q1 limitation); both PASS with `SettingKey(...)` / `Setting(...)` | Both PASS (0 errors) | Both PASS (0 errors) |
| **Bad key/value dict** (e.g., `{"name": "theme"}, {"value": 123}`) | Generic `client.write`: both print `Cannot infer value of type parameter "KeyT"/"ValueT" [misc]`. **On concrete receiver overloads (measured in Q3 `Table.write`):** overloaded prints **`No overload variant ... matches argument types ... [call-overload]` + dumps all overload signatures**, hiding which TypedDict key failed; non-overloaded pinpoints `[typeddict-item]` / `[typeddict-unknown-key]`. | **Identical pinpoint error in both:** `Argument of type "dict[str, int]" cannot be assigned to parameter "value" of type "ValueT@write" ... "Literal[123]" is not assignable to "str" (reportArgumentType)` | **Identical union-on-table error in both:** `Expected KeyedTable[SettingKey, Setting \| dict[str, int]], found KeyedTable[SettingKey, Setting]` |
| **Swapped `key`/`value` typed variables** (`client.write(settings, v, k)`) | Both print `Cannot infer value of type parameter "KeyT"/"ValueT" [misc]` | **Identical pinpoint errors on both params:** `"name" is missing from "Setting"` and `"value" is missing from "SettingKey"` | **Identical:** `Expected KeyedTable[SettingKey \| Setting, Setting \| SettingKey], found KeyedTable[SettingKey, Setting]` |
| **Wrong arity / wrong table kind** (`client.write(settings, {"name": "theme"})`) | **Overloaded:** `No overload variant of "write" of "Client" matches argument types "KeyedTable[SettingKey, Setting]", "dict[str, str]" [call-overload]` + 2 `note:` lines listing every overload. **Two methods:** single line `Argument 1 to "write" of "Client" has incompatible type "KeyedTable[SettingKey, Setting]"; expected "Table[dict[str, str]]" [arg-type]`. | **Both** match the arity-1 signature and report: `"KeyedTable[SettingKey, Setting]" is not assignable to "Table[dict[str, str]]"` (pyright does **not** dump all overloads when arity narrows to one candidate). | **Both** match the arity-1 signature and report: `Expected Table[dict[str, str]], found KeyedTable[SettingKey, Setting]`. |

### Exact No-Overload-Match Output (**Measured**, 2026-12-18)

Calling `client.write(settings, {"name": "theme"})` (1 dict for a `KeyedTable`):
- **`mypy 2.5.0`**:
  ```text
  invalid.py:31: error: No overload variant of "write" of "Client" matches argument types "KeyedTable[SettingKey, Setting]", "dict[str, str]"  [call-overload]
  invalid.py:31: note: Possible overload variants:
  invalid.py:31: note:     def [RowT] write(self, Table[RowT], RowT, /) -> None
  invalid.py:31: note:     def [KeyT, ValueT] write(self, KeyedTable[KeyT, ValueT], KeyT, ValueT, /) -> None
  ```
- **`pyright 1.1.414`**:
  ```text
  invalid.py:31:18 - error: Argument of type "KeyedTable[SettingKey, Setting]" cannot be assigned to parameter "table" of type "Table[RowT@write]" in function "write"
    "KeyedTable[SettingKey, Setting]" is not assignable to "Table[dict[str, str]]" (reportArgumentType)
  ```
- **`ty 1.5.0`**:
  ```text
  invalid.py:31:18: error[invalid-argument-type] Argument to bound method `Client.write` is incorrect: Expected `Table[dict[str, str]]`, found `KeyedTable[SettingKey, Setting]`
  ```

### My Read (Q2)
Under `pyright 1.1.414` and `ty 1.5.0`, one overloaded `write` with distinct arities (2 args vs. 3 args) produces the exact same diagnostics as two separate methods because arity uniquely selects the candidate overload. Under `mypy 2.5.0`, however, adding `@overload` degrades failure messages whenever an argument fails to match (especially noticeable on receiver-bound methods like `Table.write` in Q3, where mypy falls back to `[call-overload]` and hides the specific TypedDict key error). Separate methods (`write` + `write_keyed`, or `.write(client, row)` on `Table` and `.write(client, key, value)` on `KeyedTable` — which needs **zero** overloads while keeping the same `.write` verb!) avoid mypy's overload-diagnostic degradation at the cost of either two method names on `Client` or putting `.write` on the table handle.

---

## 3. Typed Tenants

### Foundational Subtyping Facts (**Measured**, 2026-12-18)

Tested in `/tmp/sweep4_work/q3/opt_c_sub/sub.py` with `OrgMut(TypedDict): org: str` and unrelated `ScopeMut(TypedDict): org: str; project: str` (no inheritance):
- **`ScopeMut` -> `OrgMut`**: **PASS** in `mypy 2.5.0`, `pyright 1.1.414`, and `ty 1.5.0` (structural subtyping holds for open `TypedDict`s with extra keys, even without `ReadOnly`, per [Typing Spec `TypedDict`](https://typing.python.org/en/latest/spec/typeddict.html) / [PEP 728](https://peps.python.org/pep-0728/), read 2026-12-18).
- **`ScopeMut` -> `Mapping[str, object]`**: **PASS** in all 3 checkers.
- **`ScopeMut` -> `Mapping[str, str]`**: **FAIL** in all 3 checkers (`object` is not a subtype of `str`, because an open `TypedDict` may carry extra keys with arbitrary `object` values — only a `closed=True` or `extra_items=str` TypedDict from PEP 728 is assignable to `Mapping[str, str]`).
- **Raw dict literal at client creation (`get_client(tenant={"org": "a", "project": "b"})`)**: **FAILS** to produce a `TypedDict` type in all 3 checkers! Because `get_client` has no `Scope` schema parameter, all 3 infer `Client[dict[str, str]]`, and `dict[str, str]` is **not** assignable to `Scope` or `OrgOnly`. Zero-cast typed tenants require supplying the schema either via a TypedDict constructor (`get_client(tenant=Scope(org="a", project="b"))`) or a schema handle (`app_scope = confluence.scope(Scope); app_scope.client({"org": "a", "project": "b"})`).

### Options Compared (**Measured**, 2026-12-18)

| Option | Stub Design | Survives Without Casts? (`mypy` / `pyright` / `ty`) | Catches Missing Handle Level (`Client[OrgOnly]` -> `Table[..., Scope]`)? | Catches Bad Per-Write `tenant=` Literal? | Key Failure / Cost |
|---|---|---|---|---|---|
| **(a) Contravariant `Table[RowT, TenantT_contra]` + `Client[ClientTenantT]` + `client.write(...)`** (`RowT`/`TenantT` unbound on `Table`/`write`, factory-only `Mapping[str, object]` bound) | `Table(Generic[RowT, TenantT_contra])`; `Client.write` overloaded for default vs. `*, tenant: TenantT`; `NoTenant(TypedDict): ...` for tenantless tables | **FAIL** (dict literals; PASS with `RequestLog(...)` + `Scope(...)`) / **PASS** / **PASS** | **Yes** in all 3 (`pyright`: `"project" is missing from "OrgOnly"`; `ty`: `Expected Table[RequestLog, OrgOnly], found Table[RequestLog, Scope]`; `mypy`: `[arg-type]`) | **pyright**: pinpoint field errors; **ty**: union error `Table[RequestLog, Scope \| dict[str, str]]`; **mypy**: `[misc]` on dict literals | (1) `get_client(tenant={"org": "a", "project": "b"})` fails — must use `Scope(org="a", project="b")` or `scope(Scope).client({...})`. (2) `mypy` rejects dict literals for both `row` and `tenant=`. (3) Extra key on a per-write `tenant=` *literal* (`tenant={"org": "c", "project": "d"}` for an `OrgOnly` table) is **rejected** (dict literals check exact TypedDict keys), whereas a typed `Scope(...)` variable is **accepted** (structural subtyping). |
| **(b) `tenant: Mapping[str, str] \| None` everywhere** | No `TenantT` param on `Table` or `Client`; `time_series(..., tenant: type[Mapping[str, object]] \| None = None)` | Row literal still hits Q1 in `mypy`; **`ty 1.5.0` FAILS** on `time_series(..., tenant=Scope)` (`Expected type[Mapping[str, object]] \| None, found <class 'Scope'>` — `ty` quirk with non-TypeVar `type[Mapping]`, works if `tenant: type[Any] \| None` or TypeVar) | **No** (all missing/misspelled tenant keys pass silently) | Only catches non-`str` values (`{"org": 123}`); misses wrong/missing keys (`{"wrong": "x"}` passes) | Zero static checking of tenant levels or key names; `get_client(tenant={"org": "a", "project": "b"})` works with raw dict literals. |
| **(c) Covariant `Client[ClientTenantT_co]` + `Table[RowT, TenantT].write(client, row, *, tenant=...)` + `scope(Scope).client({...})`** | `Client(Generic[ClientTenantT_co])` (covariant: `Client[Scope] <: Client[OrgOnly] <: Client[NoTenant]`); `Table` holds concrete `RowT` and `TenantT` so `.write` takes `Client[TenantT]` (or `Client[Any]` with `*, tenant: TenantT`) | **PASS / PASS / PASS** (Python 3.11 **and** 3.14, zero casts, plain dict literals for client tenant, row, and per-write `tenant=`!) | **Yes** in all 3 (pyright: `"project" is missing from "OrgOnly"`; ty: `Expected Client[Scope], found Client[OrgOnly]`; mypy: `[call-overload]`) | **Yes** in all 3 (`pyright` & `ty`: pinpoint field-level errors on every key/value error; `mypy`: `[call-overload]` if overloaded, or pinpoint `[typeddict-item]` if split into `write` + `write_for`) | Inverts receiver from `client.write(table, ...)` to `table.write(client, ...)` and introduces `scope(Scope).client({...})` (or `get_client(tenant=Scope(...))`) for client creation. Same literal-vs-variable rule on per-write `tenant=` (extra keys allowed on `Scope(...)` variable, rejected on raw dict literal). |

### Exact Tenant Error Output (`mypy 2.5.0`, `pyright 1.1.414`, `ty 1.5.0`, **Measured** 2026-12-18)

**Option (a) — `c_org.write(log_scope, ...)` (handle has `OrgOnly`, table needs `Scope`) and `c_org.write(log_scope, ..., tenant={"org": "c"})`:**
- **`pyright 1.1.414`**:
  ```text
  invalid.py:21:17 - error: Argument of type "Table[RequestLog, Scope]" cannot be assigned to parameter "table" of type "Table[RowT@write, OrgOnly]" in function "write"
    "Table[RequestLog, Scope]" is not assignable to "Table[RequestLog, OrgOnly]"
      Type parameter "TenantT_contra@Table" is contravariant, but "Scope" is not a supertype of "OrgOnly"
        "project" is missing from "OrgOnly" (reportArgumentType)
  invalid.py:23:65 - error: Argument of type "dict[str, str]" cannot be assigned to parameter "tenant" of type "TenantT@write" in function "write"
    "project" is required in "Scope" (reportArgumentType)
  ```
- **`ty 1.5.0`**:
  ```text
  invalid.py:21:17: error[invalid-argument-type] Argument to bound method `Client.write` is incorrect: Expected `Table[RequestLog, OrgOnly]`, found `Table[RequestLog, Scope]`
  invalid.py:23:17: error[invalid-argument-type] Argument to bound method `Client.write` is incorrect: Expected `Table[RequestLog, Scope | dict[str, str]]`, found `Table[RequestLog, Scope]`
  ```

**Option (c) — `log_scope.write(c_org, ...)` and `log_scope.write(c_org, ..., tenant={"org": "c"})`:**
- **`mypy 2.5.0`**:
  ```text
  invalid.py:22: error: No overload variant of "write" of "Table" matches argument types "Client[OrgOnly]", "dict[str, object]"  [call-overload]
  invalid.py:22: note: Possible overload variants:
  invalid.py:22: note:     def write(self, Client[Scope], RequestLog, /) -> None
  invalid.py:22: note:     def write(self, Client[Any], RequestLog, /, *, tenant: Scope) -> None
  ```
- **`pyright 1.1.414`**:
  ```text
  invalid.py:22:21 - error: Argument of type "Client[OrgOnly]" cannot be assigned to parameter "client" of type "Client[Scope]" in function "write"
    "Client[OrgOnly]" is not assignable to "Client[Scope]"
      Type parameter "ClientTenantT_co@Client" is covariant, but "OrgOnly" is not a subtype of "Scope"
        "project" is missing from "OrgOnly" (reportArgumentType)
  invalid.py:24:65 - error: Argument of type "dict[str, str]" cannot be assigned to parameter "tenant" of type "Scope" in function "write"
    "project" is required in "Scope" (reportArgumentType)
  ```
- **`ty 1.5.0`**:
  ```text
  invalid.py:22:21: error[invalid-argument-type] Argument to bound method `Table.write` is incorrect: Expected `Client[Scope]`, found `Client[OrgOnly]`
  invalid.py:24:58: error[invalid-argument-type] Argument to bound method `Table.write` is incorrect: Expected `Scope`, found `dict[Literal["org"], str]`
  invalid.py:24:65: error[missing-typed-dict-key] Missing required key 'project' in TypedDict `Scope` constructor
  ```

### My Read (Q3)
Typed tenants are **genuinely achievable without casts across all three checkers** — structural subtyping (`Scope <: OrgOnly <: NoTenant`) works out of the box in `mypy 2.5.0`, `pyright 1.1.414`, and `ty 1.5.0` — **except** for two inescapable constraints of Python's type system: (1) `get_client(tenant={"org": "a", "project": "b"})` cannot conjure a `TypedDict` type from a raw dict literal without naming the `Scope` class (via `Scope(org=..., project=...)` or `scope(Scope).client({...})`), and (2) `mypy` requires receiver-bound methods (Option c: covariant `Client[TenantT_co]` + `table.write(client, ...)`) to accept plain dict literals. Option (b) (`Mapping[str, str]`) keeps the exact `get_client(tenant={...})` call syntax with zero generic parameters on `Client`, at the cost of turning every missing or misspelled tenant key into a runtime error.

---

## 4. Reading a `TypedDict` at Run Time (Python 3.11–3.14)

### Multi-Version Runtime Matrix (**Measured**, 2026-12-18)

Measured directly via `uv run --python <3.11|3.12|3.13|3.14> --with typing_extensions` on CPython **`3.11.18`**, **`3.12.16`**, **`3.13.18`**, and **`3.14.10`** with `typing_extensions 4.16.0`.

| Feature / Construct | Python 3.11.18 | Python 3.12.16 | Python 3.13.18 | Python 3.14.10 | Needs `typing_extensions` on 3.11–3.14? |
|---|---|---|---|---|---|
| `NotRequired`, `Required`, `is_typeddict` | Stdlib `typing` | Stdlib `typing` | Stdlib `typing` | Stdlib `typing` | **No** (stdlib since 3.11 / 3.10) |
| `ReadOnly` (PEP 705) | Missing in `typing` | Missing in `typing` | Stdlib `typing` | Stdlib `typing` | **Yes** on 3.11–3.12 (stdlib 3.13+) |
| PEP 728 `closed=True` / `extra_items=T` ([PEP 728](https://peps.python.org/pep-0728/), Status: Final, Python 3.15) | `TypeError` in stdlib `typing.TypedDict` | `TypeError` in stdlib `typing.TypedDict` | `TypeError` in stdlib `typing.TypedDict` | `TypeError` in stdlib `typing.TypedDict` | **Yes on ALL 3.11–3.14** (`te.TypedDict` sets `__closed__` and `__extra_items__`; `NoExtraItems` sentinel when `closed=True`) |
| `get_type_hints(cls, include_extras=False)` | Strips `NotRequired`, `Required`, `Annotated`; **leaves `te.ReadOnly` intact!** | Same as 3.11 | Strips `NotRequired`, `Required`, `Annotated`, **and** `typing.ReadOnly` | Same as 3.13; `Optional[int]` becomes `int \| None` (`types.UnionType`) | Always pass **`include_extras=True`** for uniform behavior |
| `get_type_hints(cls, include_extras=True)` | Preserves `NotRequired`, `Required`, `Annotated`, `te.ReadOnly` | Same | Preserves all + `typing.ReadOnly` | Preserves all; resolves PEP 649 `__annotate__` | Use stdlib `typing.get_type_hints(cls, include_extras=True)` |
| `__required_keys__` / `__optional_keys__` **without** `from __future__ import annotations` | Exact across `total=False`, `Required`, `NotRequired`, inheritance | Exact | Exact | Exact (even with PEP 649 deferred annotations) | No |
| `__required_keys__` / `__optional_keys__` **WITH** `from __future__ import annotations` (PEP 563) | **BROKEN:** `NotRequired` put in `__required_keys__`; `Required` on `total=False` put in `__optional_keys__` (even unaliased!) | **BROKEN** (identical) | **BROKEN** (identical) | **BROKEN** (identical) | **Trap:** never trust `__required_keys__`/`__optional_keys__` alone! |
| Class defined inside a function (eager, no PEP 563) | `get_type_hints` **works** (annotations already evaluated to class objects) | Works | Works | Works (`__annotate__` captures closure cells!) | No |
| Class defined inside a function **with** `from __future__ import annotations` | `get_type_hints` raises `NameError` for local types (unless `localns` supplied) | `NameError` | `NameError` | `NameError` (PEP 563 overrides PEP 649) | Cannot be fixed without `localns` (or refusing local forward refs) |
| Deferred annotations (`annotationlib`, PEP 649/749) | Not available | Not available | Not available | Stdlib `annotationlib` (`Format.VALUE`, `FORWARDREF`, `STRING`, `VALUE_WITH_FAKE_GLOBALS`). Local unquoted forward ref `b: LateType2` resolves via closure cell! Quoted `"LateType"` still fails `get_type_hints` with `NameError` (`Format.FORWARDREF` yields `ForwardRef`). | Stdlib 3.14+ only |

### Key Measured Traps & How to Handle Them

1. **Why `__required_keys__` / `__optional_keys__` cannot be trusted alone (**Measured** on 3.11.18–3.14.10):**
   Under `from __future__ import annotations`:
   ```python
   class UnaliasedFuture(TypedDict):
       a: str
       b: NotRequired[int]
       e: te.ReadOnly[NotRequired[str]]
   # Measured on 3.11, 3.12, 3.13, AND 3.14:
   # UnaliasedFuture.__required_keys__ == frozenset({'a', 'b', 'e'})  <-- WRONG!
   # UnaliasedFuture.__optional_keys__ == frozenset()                 <-- WRONG!
   ```
   Because CPython's `_TypedDictMeta.__new__` checks runtime objects rather than evaluating PEP 563 strings, it falls back to `total` (`True` or `False`) for every stringized field.
   **Reliable algorithm (all 3.11–3.14, handles inheritance + `total=False` + PEP 563 + PEP 649):**
   - Walk `reversed(cls.__mro__)`, filtering to `TypedDict` bases (`is_typeddict(base)`).
   - For each base, read its own annotations (`annotationlib.get_annotations(base, format=Format.VALUE)` on 3.14+ if available, falling back to `get_type_hints(base, include_extras=True)` — or `get_type_hints(cls, include_extras=True)` for the resolved type map while tracking which base introduced each key and that base's `__total__`).
   - For each field's resolved hint (with `include_extras=True`), unwrap outer qualifiers (`Annotated`, `ReadOnly`, `Required`, `NotRequired` from both `typing` and `typing_extensions` if imported):
     - If `Required` was seen -> **required**.
     - Else if `NotRequired` was seen -> **optional**.
     - Else -> required iff the defining base's `__total__` is `True`.
2. **Refusing `T | None` on a required field (**Measured** on 3.11.18–3.14.10):**
   Unwrap **all** qualifier layers in a loop (because `Required[Annotated[ReadOnly[int | None], "meta"]]` and PEP 695 `type MaybeInt = int | None` on 3.12+ can nest in any order):
   - Unwrap `typing.TypeAliasType` (`tp.__value__` on 3.12+).
   - Unwrap `get_origin(tp) in {Annotated, Required, NotRequired, ReadOnly, te.Required, te.NotRequired, te.ReadOnly}` -> `get_args(tp)[0]`.
   - Reject if `tp is type(None)` or `tp is None`, or if `get_origin(tp) in (typing.Union, types.UnionType)` and any member recursively allows `None` (`Optional[T]` normalizes to `typing.Union` on 3.11–3.13 and `types.UnionType` on 3.14).
   - Note: check `te.*` qualifiers lazily (only if `"typing_extensions" in sys.modules`) so the library **never requires `typing_extensions` as a runtime dependency** (avoiding its **`PSF-2.0`** license!).
3. **PEP 728 (`closed`, `extra_items`) license/runtime note:** Because PEP 728 targets Python 3.15, supporting users who pass a `typing_extensions.TypedDict(..., closed=True)` at runtime requires **zero** runtime dependency on `typing_extensions` — just inspect `getattr(cls, "__closed__", False)` and `getattr(cls, "__extra_items__", None)` defensively!

### My Read (Q4)
The library itself does **not** need `typing_extensions` at runtime (keeping runtime deps at zero and avoiding `PSF-2.0`), while still supporting user-defined `TypedDict`s that import `ReadOnly`, `NotRequired`, or PEP 728 `closed`/`extra_items` from `typing_extensions` by lazily checking `sys.modules.get("typing_extensions")` and `getattr` attributes. The single biggest runtime bug waiting to bite is trusting `__required_keys__`/`__optional_keys__` directly: every user file with `from __future__ import annotations` silently breaks them on Python 3.11 through 3.14, so deriving requiredness from `get_type_hints(..., include_extras=True)` plus MRO `__total__` is mandatory.

---

## 5. "Not Given" Apart from `None`

### PEP 661 Status & `typing_extensions.Sentinel` (**Read** & **Measured**, 2026-12-18)

- **PEP 661 (`Sentinel Values`)** (**Read**: [`peps.python.org/pep-0661`](https://peps.python.org/pep-0661/), read 2026-12-18):
  - **Status: `Final`**, **Resolution: `2026-04-23`**, **Python-Version: `3.15`**.
  - Adds a **builtin** `sentinel(name, /, repr=None)` (not a module) and C API `PySentinel_New` / `PySentinel_Check`. Sentinel values are truthy, copy/pickle-safe, and used directly in type expressions (`x: int | MISSING = MISSING`, explicitly **rejecting** `Literal[MISSING]`).
  - **Crucial caveat for 3.11–3.14**: PEP 661 is not in stdlib for Python 3.11–3.14. PEP 661 itself notes: *"A backport exists in the typing-extensions module, though its behavior does not precisely match the current iteration of this PEP."* `typing-extensions 4.16.0` (license **`PSF-2.0`**, flagged outside allowed list) exposes both older `Sentinel("NAME")` and newer lowercase `sentinel("NAME")`.

### Comparable Libraries Audit (**Read** from pinned sources, 2026-12-18)

| Library (Pinned Ref) | Pattern Used | Exact Code / Signature | Authors' Stated Reason (Verbatim) | Constraints / Costs / Fit to Us |
|---|---|---|---|---|
| **`httpx`** ([`0.29.0`](https://github.com/encode/httpx/blob/0.29.0/httpx/_client.py#L94-L112), `c894c553db`, 2026-11-26) | Empty singleton class + module constant | `class UseClientDefault: ...`<br>`USE_CLIENT_DEFAULT = UseClientDefault()`<br>`timeout: TimeoutTypes \| UseClientDefault = USE_CLIENT_DEFAULT` | *"For some parameters such as `auth=...` and `timeout=...` we need to be able to indicate the default 'unset' state, in a way that is distinctly different to using `None`... Note that user code shouldn't need to use the `USE_CLIENT_DEFAULT` constant, but it is used internally when a parameter is not included."* | Zero deps, clean signature/error text; narrowing requires `isinstance(x, UseClientDefault)`, not `x is USE_CLIENT_DEFAULT`. |
| **`openai-python`** ([`v3.72.0`](https://github.com/openai/openai-python/blob/v3.72.0/src/openai/_types.py#L133-L190), `6b3e45477f`, 2026-12-16) | Singleton class (`Omit` replacing `NotGiven`, `__bool__ -> Literal[False]`) | `class Omit: def __bool__(self) -> Literal[False]: return False`<br>`omit = Omit()`<br>`x: str \| None \| Omit = omit` | `# Sentinel class used until PEP 0661 is accepted` ([L133](https://github.com/openai/openai-python/blob/v3.72.0/src/openai/_types.py#L133)); *"For parameters with a meaningful None value, we need to distinguish between the user explicitly passing None, and the user not passing the parameter at all."* | Zero deps, short `Omit` name in hovers/errors; no `is`-narrowing (`isinstance` required). Note: both OpenAI and Anthropic (Stainless-generated) migrated optional params from `NotGiven` to `Omit` (`anthropic-sdk-python` commit [`9f0a11fa61`](https://github.com/anthropics/anthropic-sdk-python/commit/9f0a11fa6168e5d59f8a5820de5dbe7d5c2137bd), 2025-09-26; no rationale in commit message). |
| **`anthropic-sdk-python`** ([`v2.22.0`](https://github.com/anthropics/anthropic-sdk-python/blob/v2.22.0/src/anthropic/_types.py#L232-L293), `7258b8c478`, 2026-12-16) | Singleton class (`Omit` + legacy `NotGiven`), plus `__get_pydantic_core_schema__` | Same as OpenAI (`omit = Omit()`, `not_given = NotGiven()`) | Same verbatim docstring & `# Sentinel class used until PEP 0661 is accepted` ([L232](https://github.com/anthropics/anthropic-sdk-python/blob/v2.22.0/src/anthropic/_types.py#L232)). | Same as OpenAI. |
| **`attrs`** ([`26.1.0`](https://github.com/python-attrs/attrs/blob/26.1.0/src/attr/_make.py#L62-L87), `7bfc49e9b2`, 2026-03-19) | Single-member `enum.Enum` + public type alias | `class _Nothing(enum.Enum): NOTHING = enum.auto()`<br>`NOTHING = _Nothing.NOTHING`<br>Docs: *"When using in 3rd party code, use `attrs.NothingType` for type annotations."* | *"Sentinel to indicate the lack of a value when `None` is ambiguous. If extending attrs, you can use `typing.Literal[NOTHING]` to show that a value may be `NOTHING`."* (Switched to `enum.Enum` in 22.2.0; no further commit rationale quoted here.) | Zero deps, supports `if x is NOTHING:` narrowing in all 3 checkers, pickle/copy-safe. Cost: error text shows `Literal[_Nothing.NOTHING]` unless simplified by checker (`ty`). |
| **`pydantic` / `pydantic-core`** ([`v2.41.5`](https://github.com/pydantic/pydantic-core/blob/v2.41.5/python/pydantic_core/_pydantic_core.pyi#L993-L1000) & [`__init__.py:148`](https://github.com/pydantic/pydantic-core/blob/v2.41.5/python/pydantic_core/__init__.py#L148)) | Two patterns: (1) `@final class PydanticUndefinedType` (PyO3 singleton); (2) `MISSING = typing_extensions.Sentinel('MISSING')` (experimental) | `PydanticUndefined: PydanticUndefinedType` and `MISSING = Sentinel('MISSING')` | On `PydanticUndefined` ([`pydantic#11288`](https://github.com/pydantic/pydantic/issues/11288)): *"PydanticUndefined is used in validation by pydantic-core. As a convenience, Pydantic uses it as a sentinel value in several places..."* | `PydanticUndefinedType` works cleanly across PyO3 + all checkers (needs `isinstance` to narrow); `MISSING` pulls `typing_extensions` (`PSF-2.0`) and hits pyright's qualified-name bug below. |
| **stdlib `dataclasses`** (CPython `3.12.16` `Lib/dataclasses.py`, **Measured**) | Private empty singleton class | `class _MISSING_TYPE: pass`<br>`MISSING = _MISSING_TYPE()` | No stated reason found in `dataclasses.py`. **Inferred:** predates PEP 586 (`Literal`) and PEP 661. | Zero deps; `_MISSING_TYPE` is private (triggers pyright `reportPrivateUsage` if referenced directly) and does not narrow on `is MISSING`. |

### Checker Measurement: Signatures, Narrowing, and Error/Hover Text (**Measured**, 2026-12-18)

Measured on `mypy 2.5.0`, `pyright 1.1.414`, and `ty 1.5.0` (`--python-version 3.11`), passing `"bad"` to `def f(timeout: float | None | <S> = <DEFAULT>) -> float | None`:

| Pattern | `if x is SENTINEL:` narrows cleanly? (`mypy` / `pyright` / `ty`) | `mypy 2.5.0` Error / Expected Type Text | `pyright 1.1.414` Error / Expected Type Text | `ty 1.5.0` Error / Expected Type Text | Gotchas Measured |
|---|---|---|---|---|---|
| **`typing_extensions.Sentinel("UNSET")`** | **PASS** / **PARTIAL** / **PASS** | `expected "float \| UNSET \| None"` | `parameter "timeout" of type "float \| UNSET \| None"` | `Expected float \| None \| UNSET` | **Pyright 1.1.414 bug:** `from mod import UNSET` works, but qualified `mod.UNSET` in a user annotation fails with `Expected class but received "UNSET" (reportGeneralTypeIssues)` (even with `enableExperimentalFeatures: true`)! Requires `typing_extensions` (**`PSF-2.0`**). |
| **`typing_extensions.sentinel("UNSET")`** (lowercase PEP 661 final name) | **PASS** / **FAIL** / **PASS** | `expected "float \| UNSET \| None"` | `Type of "f_low" is "(x: float \| Unknown \| None = UNSET_LOW) -> None"` (`reportUnknownMemberType`) | `Expected float \| None \| UNSET` | **Broken in `pyright 1.1.414`** ([`microsoft/pyright#11882`](https://github.com/microsoft/pyright/issues/11882), open). |
| **Public single-member `Enum`** (`class UnsetEnum(Enum): UNSET = 0; UNSET: Final = UnsetEnum.UNSET; UnsetType: TypeAlias = Literal[UnsetEnum.UNSET]`) | **PASS / PASS / PASS** | `expected "float \| Literal[UnsetEnum.UNSET] \| None"` | `parameter "timeout" of type "float \| Literal[UnsetEnum.UNSET] \| None"` | `Expected float \| None \| UnsetEnum` | Zero runtime deps; narrows via `is`; pickle/copy-safe. Avoid leading `_` on enum class name or pyright strict flags `reportPrivateUsage` when users annotate with it. |
| **`@final class Omit` singleton** (`OMIT: Final[Omit] = Omit()`) | **FAIL / FAIL / FAIL** on `is OMIT` (**PASS** on `isinstance(x, Omit)`) | `expected "float \| Omit \| None"` | `parameter "timeout" of type "float \| Omit \| None"` | `Expected float \| None \| Omit` | Cleanest hover/error text across all 3 checkers and zero deps; **`@final` is important for `ty`** (without `@final`, `isinstance` narrowing leaves `(int & ~Omit) \| (float* & ~Omit) \| None`). Callers checking `if x is OMIT:` will not narrow in any checker. |

### My Read (Q5)
- **Public single-member `Enum` (`Literal[UnsetEnum.UNSET]`)** is the only zero-dependency option that narrows cleanly on `if x is UNSET:` across all three checkers (`mypy 2.5.0`, `pyright 1.1.414`, `ty 1.5.0`) on Python 3.11–3.14, at the cost of slightly noisier `Literal[UnsetEnum.UNSET]` in mypy/pyright hover and error text.
- **`@final class Omit` singleton** (as in `httpx`, OpenAI, Anthropic, and `PydanticUndefinedType`) gives the cleanest hover/error text (`float | Omit | None`) with zero dependencies and maps naturally to a `#[pyclass(frozen)]` singleton in PyO3, at the cost of requiring `isinstance(x, Omit)` rather than `x is OMIT` if callers ever narrow it themselves (fine when callers never construct or pass the sentinel explicitly).
- **`typing_extensions.Sentinel` / `sentinel`** is premature for a 3.11–3.14 library targeting pyright strict: it pulls a **`PSF-2.0`** runtime dependency, `pyright 1.1.414` breaks on lowercase `sentinel` (`#11882`) and on qualified `mod.UNSET` annotations, and `typing_extensions`'s behavior diverges slightly from the final Python 3.15 builtin.

---
## 6. Keeping a Stub Honest for a PyO3 Module & Testing Types

### Stub Verification & Generation Tools (**Read** & **Measured**, 2026-12-18)

| Tool / Crate | Latest Version & Date | MSRV / Min Python | License & Flags | Transitive Deps (**Measured**) | `unsafe` in Crate (**Read**) | Upkeep & Key Gaps |
|---|---|---|---|---|---|---|
| **`mypy.stubtest`** ([PyPI](https://pypi.org/pypi/mypy/json), [`v2.5.0`](https://github.com/python/mypy/tree/v2.5.0)) | `2.5.0` (2026-12-16) | Python `>=3.10` | `MIT` | Bundled with `mypy` (6 runtime dists) | N/A | Imports the live `.so`, checks attributes, constant types, and signatures via PyO3 `__text_signature__`; cannot verify parameter/return types; needs small allowlist for attribute-only PyO3 submodules. |
| **`pyright --verifytypes`** ([PyPI](https://pypi.org/pypi/pyright/json), [`1.1.414`](https://github.com/microsoft/pyright/tree/1.1.414)) | `1.1.414` (2026-09-10) | Python `>=3.7` (+ Node) | `MIT` (**FLAG:** `typing-extensions` `PSF-2.0`) | `nodeenv`, `typing-extensions` (+ Node) | N/A | **Purely static:** checks public export annotation completeness, docstrings, and defaults; **never imports the binary**. |
| **Astral `ty`** ([PyPI](https://pypi.org/pypi/ty/json), [`1.5.0`](https://github.com/astral-sh/ty/tree/1.5.0)) | `1.5.0` (2026-12-17) | Wheel `>=3.8` (checks 3.10+) | `MIT` | 0 Python deps | N/A | **No `stubtest` or `--verifytypes` subcommand** (**Measured** via `ty --help`; [`astral-sh/ty#2895`](https://github.com/astral-sh/ty/issues/2895) closed into [`#686`](https://github.com/astral-sh/ty/issues/686)). |
| **PyO3 `experimental-inspect` + `pyo3-introspection`** ([crates.io](https://crates.io/api/v1/crates/pyo3-introspection), [`v0.30.1`](https://github.com/PyO3/pyo3/tree/v0.30.1)) | `0.30.1` (2026-10-14); `maturin 1.16.0` (2026-10-29) | MSRV `1.85`, ed. 2024 | `MIT OR Apache-2.0` (all 18 crates in allowed list) | **18** crates standalone (`pyo3 0.30.1` `abi3-py311` baseline = **14**) | **0** in `pyo3-introspection/src/` (transitive `goblin`/`plain`/`memchr` out-of-band CLI) | **Experimental** ([`PyO3/pyo3#5137`](https://github.com/PyO3/pyo3/issues/5137)). Supports `__all__`, docstrings, `@final`, `@disjoint_base`, enums, containers, string-quoted `#[pyo3(signature=...)]`. **Missing in 0.30.1:** `create_exception!`, `@overload`, generic `#[pyclass]`, custom stub imports (`#6399`), non-inline `#[pymodule] fn`, and fails `mypy --strict` on `PyList`/`PyDict`/`PyTuple` ([`#6236`](https://github.com/PyO3/pyo3/issues/6236)). |
| **`pyo3-stub-gen`** ([crates.io](https://crates.io/api/v1/crates/pyo3-stub-gen), [`0.23.3`](https://github.com/Jij-Inc/pyo3-stub-gen/tree/0.23.3)) | `0.23.3` (2026-11-20) | No `rust-version`, ed. 2021; `pyo3 >=0.27,<0.31`; Py `>=3.10` | `MIT OR Apache-2.0` — **LICENSE FLAG: `Unicode-DFS-2016`** (`unicode_names2 1.3.0` via `rustpython-parser 0.4.0` inside unconditional `pyo3-stub-gen-derive`) | **110** total crates with `pyo3 0.30.1` (`default-features = false`, **+96**); **117** default (**+103**) | **0** in own `src/`; links `inventory` (linker sections/`unsafe`) | Active (63 open issues), supports exceptions/overrides, **but** requires dual `cdylib`+`rlib`, separate `stub_gen` binary, fails PEP 703 free-threaded ([`#305`](https://github.com/Jij-Inc/pyo3-stub-gen/issues/305)), and violates allowed licenses even when feature-gated. |

**Measured verification (`mypy 2.5.0` `stubtest` vs `pyright 1.1.414` `--verifytypes`, 2026-12-18):** On a synthetic package where `_native.pyi` had 4 deliberate mismatches (`SCALE: str` vs runtime `42`, missing keyword-only `*` on `greet`, phantom `phantom()`, omitted `undocumented_extra()`):
- `stubtest --concise demo_pkg` caught **all 4 discrepancies**.
- `pyright --verifytypes demo_pkg` reported **`Type completeness score: 100%`** (0 errors) because it never imports the runtime module.
- PyO3's own stable guide ([`python-typing-hints.md` @ `v0.30.1`](https://pyo3.rs/v0.30.1/python-typing-hints)) still advises: *"Currently the best solution for the problem is to manually maintain `*.pyi` files and ship them along with the package."*

### Comparable PyO3 Package Layouts (**Read** at pinned tags, 2026-12-18)

| Project (Pinned Ref) | Native Module | Python Wrapper & Stub Location | Stated Author Reason (Verbatim) / Constraints & Costs |
|---|---|---|---|
| **`pydantic-core`** ([`pydantic/pydantic@v2.14.4`](https://github.com/pydantic/pydantic/tree/v2.14.4/pydantic-core), `1642a816`; standalone archived 2026-01-07) | `pydantic_core._pydantic_core` (`maturin` `module-name`) | `python/pydantic_core/__init__.py` (re-exports + `TypedDict`s + `MISSING`), `_pydantic_core/__init__.pyi`, `py.typed` | No stated layout reason found (**Inferred:** isolates Rust boundary for `mypy.stubtest pydantic_core._pydantic_core --allowlist .mypy-stubtest-allowlist` + `pyright`, while keeping Python typing helpers in `__init__.py`). Allowlist notes PyO3 submodules are *"only reachable as attributes, not through a dotted import (see PyO3/pyo3#759)"*. |
| **`cryptography`** ([`51.0.1`](https://github.com/pyca/cryptography/tree/51.0.1), `0221b028`) | `cryptography.hazmat.bindings._rust` | Full Python API in `src/cryptography/`; 12 `.pyi` stubs under `hazmat/bindings/_rust/`; `py.typed` | In [`#5975`](https://github.com/pyca/cryptography/issues/5975): *"we replaced two Python functions with functions from our new rust bindings. However, we lost type hinting with that. We should add type stubs... and enforce that we keep public methods... in sync."* Uses `mypy` in `noxfile.py` (no `stubtest`). |
| **`polars`** ([`py-2.2.0`](https://github.com/pola-rs/polars/tree/py-2.2.0), `08b2814c`) | Separate `polars-runtime-{32,64,compat}` maturin wheels | Pure-Python `polars` (`setuptools`), `polars/_plr.py` + hand-maintained `_plr.pyi`, `py.typed` | [`_plr.py:1-2`](https://github.com/pola-rs/polars/blob/py-2.2.0/py-polars/src/polars/_plr.py#L1-L2): *"This module represents the Rust API functions exposed to Python through PyO3. We do a bit of trickery here to allow overwriting it with other function pointers."* Manual sync cost; `mypy` only. |
| **`orjson`** ([`3.13.0`](https://github.com/ijl/orjson/tree/3.13.0), `bd00937c`; **FLAG:** `MPL-2.0 AND (Apache-2.0 OR MIT)`, reference only) | `orjson.orjson` (non-underscored) | `pysrc/orjson/__init__.py` (`from .orjson import *`), `pysrc/orjson/__init__.pyi`, `py.typed` | No stated reason found (**Inferred:** explicit `__all__` + single flat stub; cost: `__init__.pyi` shadows `__init__.py` unless `stubtest` runs). |
| **`rpds-py`** ([`v2026.11.1`](https://github.com/crate-py/rpds/tree/v2026.11.1), `f52cb11a`) | `rpds` (**maturin pure-Rust layout** — *not* a Python wrapper!) | Auto-generated `__init__.py` & `py.typed` at build time; root `rpds.pyi` | No stated reason found (**Inferred:** 5 Rust classes with zero Python glue; cost: cannot add Python helpers/sentinels without migrating to mixed layout). Tested with strict `pyright` (`reportUnnecessaryTypeIgnoreComment = true`). |

*Maturin's general guidance* ([`v1.16.0` `project_layout.md`](https://github.com/PyO3/maturin/blob/v1.16.0/guide/src/project_layout.md)): *"If the Python module created by Rust has the same name as the Python package in a mixed Rust/Python project, IDEs might get confused. You might also want to discourage end users from using the Rust functions directly by giving it a different name, say `'_my_project'`."*

### Testing Types & Expected-Error Comments (**Read** & **Measured**, 2026-12-18)

| Tool / Mechanism | Version & Date | Min Python | License | Transitive Deps | Checkers Covered | Notes & Pitfalls |
|---|---|---|---|---|---|---|
| **`typing.assert_type`** | Stdlib (3.11+) | `3.11+` | PSF | 0 | **mypy, pyright, ty** | Positive type-inference assertions; zero runtime cost. |
| **Stacked checker-scoped ignores + unused-ignore errors** | Built-in | N/A | N/A | 0 | **mypy, pyright, ty** | `# type: ignore[code]  # pyright: ignore[rule]  # ty: ignore[rule]` (**Measured** below). |
| **`pytest-mypy-plugins`** ([`4.1.0`](https://github.com/typeddjango/pytest-mypy-plugins/tree/4.1.0)) | `4.1.0` (2026-10-23) | `>=3.10` | `MIT` | **23** (`uv pip compile`) | **mypy only** | YAML test cases (`# E:`/`# N:`); heavy unless testing a mypy plugin. |
| **`pytest-mypy-testing`** (`mypy-testing` is 404 on PyPI) ([`0e300ba4`](https://github.com/davidfritzsche/pytest-mypy-testing/tree/0e300ba48cd0)) | `0.2.0` (2026-01-26) | `>=3.10` | `Apache-2.0 OR MIT` | **12** | **mypy only** | Low activity; **open bug [`#66`](https://github.com/davidfritzsche/pytest-mypy-testing/issues/66)** breaks `# R:` (`reveal_type`) on mypy `>=1.20.0`. |
| **`# E:` conformance runner** ([`python/typing`](https://github.com/python/typing/blob/8e4590e74871/conformance/README.md)) | Custom script | `3.12+` | PSF / Apache-2.0 | Custom | All | Not native to any checker; requires custom line-matching harness. |

**Measured expected-error config for one shared `.py` test file (`mypy 2.5.0`, `pyright 1.1.414`, `ty 1.5.0`, 2026-12-18):**
- **mypy:** `--strict --warn-unused-ignores` -> `# type: ignore[arg-type]` (missing error fails with `[unused-ignore]`).
- **pyright:** `"enableTypeIgnoreComments": false` + `"reportUnnecessaryTypeIgnoreComment": "error"` (off by default even in `strict`!) -> `# pyright: ignore[reportArgumentType]` (missing error fails with `(reportUnnecessaryTypeIgnoreComment)`).
- **ty:** `[analysis] respect-type-ignore-comments = false` + `[rules] unused-ignore-comment = "error"` -> `# ty: ignore[invalid-argument-type]` (missing error fails with `error[unused-ignore-comment]`). **Measured pitfall:** with `ty`'s default `respect-type-ignore-comments = true`, even a prose comment mentioning `# type: ignore` was parsed as an unused blanket ignore directive!

### My Read (Q6)
A pure-Python package (`python/<pkg>/__init__.py` + `py.typed`) over a private native PyO3 module (`<pkg>._native` + hand-written `_native.pyi`), validated by **`mypy.stubtest`** (runtime truthfulness) + **`pyright --verifytypes`** (public completeness) + plain `.py` type tests using `assert_type` and stacked scoped ignores, adds zero Rust dependencies, zero disallowed licenses, and covers all three checkers. PyO3 `0.30.1` `experimental-inspect` is clean (18 allowed crates, 0 own `unsafe`) and worth watching, but cannot yet emit `create_exception!`, `@overload`, or generic `#[pyclass]` and hits `#6236` under `mypy --strict`. `pyo3-stub-gen 0.23.3` fails our license policy (`Unicode-DFS-2016`) and adds ~100 crates.

---

## 7. Running `pyright` and `ty` Offline in CI

### Offline Route Comparison (**Read** & **Measured**, 2026-12-18)

| Route | Latest Version (Date) | Network After Install? | Guardrails for Zero Network | Target Platforms (macOS arm64, glibc x86_64/aarch64, Wolfi) | License & Flags |
|---|---|---|---|---|---|
| **PyPI `pyright` + system/Wolfi `node`** | `1.1.414` (2026-09-10) | **Yes by default** (PyPI version check); **No** with env var | `node >=14` on `PATH` (Wolfi has `nodejs-20/22/24/26`, **Measured** from `APKINDEX`), **`PYRIGHT_PYTHON_IGNORE_WARNINGS=1`**, unset `FORCE_VERSION`/`PYLANCE_VERSION`/`NODE_VERSION` | `py3-none-any` wheel (6.2 MB) bundles `pyright/dist/` (38 MB unpacked) since PR `#300` (Jan 2025) | `MIT` + `Apache-2.0` + `BSD-3-Clause`; **FLAGS:** `typing-extensions` (**`PSF-2.0`**), Node bundles `npm` (**`Artistic-2.0`**, [`nodejs/node@v24.19.0 LICENSE:2120`](https://github.com/nodejs/node/blob/v24.19.0/LICENSE#L2120-L2124)) |
| **PyPI `pyright[nodejs]`** | `1.1.414` + `nodejs-wheel-binaries 24.19.0` (2026-08-19) | **Yes by default**; **No** with env var | **`PYRIGHT_PYTHON_IGNORE_WARNINGS=1`**; keep defaults (`NODEJS_WHEEL=1`, `USE_BUNDLED_PYRIGHT=1`) | Wheels (~56–61 MB): `macosx_13_0_arm64`, `manylinux_2_28_{x86_64,aarch64}` (Wolfi glibc compatible) | Same as above (**`PSF-2.0`** + **`Artistic-2.0`** inside Node) |
| **PyPI / conda-forge `basedpyright`** | `1.40.2` (2026-10-04) — **maintenance mode since 2026-11-24** ([commit `5684da2c`](https://github.com/DetachHead/basedpyright/commit/5684da2cb9ac28a52d37d6d34bd4c3f311475c98)) | **No** (no `nodeenv`, no `npm`, no PyPI check) | None (`run_node.py` invokes `nodejs_wheel.executable.node` directly) | Pure wheel (13.7 MB) + `nodejs-wheel-binaries>=20.13.1` (conda-forge uses `nodejs`) | `MIT AND Apache-2.0`; **FLAG:** Node bundles `npm` (**`Artistic-2.0`**); no `typing-extensions` dep |
| **conda-forge `pyright` + `nodejs`** | `pyright 1.1.414` + `nodejs 26.15.1` | **Yes by default**; **No** with env var | **`PYRIGHT_PYTHON_IGNORE_WARNINGS=1`** (conda `bin/node` satisfies `GLOBAL_NODE=1`; sdist already bundles `dist/`) | `osx-arm64`, `linux-64` (`__glibc >=2.17`), `linux-aarch64`, Py 3.11–3.15 | `MIT`; **FLAGS:** `typing_extensions` (**`PSF-2.0`**), `nodejs` bundles `npm` (**`Artistic-2.0`**) |
| **PyPI / conda-forge `ty`** | PyPI **`1.5.0`** (2026-12-17); conda-forge `1.4.0` (PR `#178` open for `1.5.0`, ~1-day lag) | **No** (default `project-manager = "none"`) | Keep default `project-manager` or set **`TY_UV=off`** so `ty` never spawns `uv` | Native wheels (~15–18 MB): `macosx_11_0_arm64`, `manylinux2014_{x86_64,aarch64}` (**Measured** `GLIBC_2.17`), `musllinux_1_2_*`, `ghcr.io/astral-sh/ty:1.5.0` | `MIT` + `Apache-2.0` typeshed, 0 Python deps *(transitive Rust crate licenses in `THIRDPARTY.yml` not audited — see Not Verified)* |

### Exact `pyright-python` (`v1.1.414`) Network Triggers (**Read** & **Measured** in `unshare -rn`, 2026-12-18)

Reading [`RobertCraigie/pyright-python@v1.1.414` `src/pyright/{_utils,node,utils}.py`](https://github.com/RobertCraigie/pyright-python/tree/v1.1.414/src/pyright):
1. **Hidden PyPI check on every CLI run:** `_should_warn_version()` -> `mureq.get('https://pypi.org/pypi/pyright/json', timeout=1)`. **Measured** inside `unshare -rn` (empty network namespace) with `PYRIGHT_PYTHON_DEBUG=1`:
   - Default run logged `Encountered exception while fetching latest release: ... Temporary failure in name resolution` before falling back to `using bundled pyright` + `Using global node binary` (`exit=0`, `1.764s`).
   - With **`PYRIGHT_PYTHON_IGNORE_WARNINGS=1`**: zero network attempt (`exit=0`, `1.724s`, no cache dir created).
2. **Node lookup order (`node.py:117-130`):** (1) `nodejs_wheel` (`PYRIGHT_PYTHON_NODEJS_WHEEL=1`), (2) `PATH` (`PYRIGHT_PYTHON_GLOBAL_NODE=1`), (3) `nodeenv` download from `nodejs.org` (**Measured** offline with `GLOBAL_NODE=0`: fails `exit=1` trying to fetch `index.json`). Trap: setting `PYRIGHT_PYTHON_NODE_VERSION` forces `nodeenv --force` every run if step 3 is reached.
3. **`npm install` trigger:** Only runs if `PYRIGHT_PYTHON_FORCE_VERSION` is `latest` or `!= __pyright_version__`, `PYRIGHT_PYTHON_USE_BUNDLED_PYRIGHT=0` (**Measured** offline: fails `exit=1` on `registry.npmjs.org`), or `dist/` is missing.
4. **Non-existent env vars:** `PYRIGHT_PYTHON_NODEJS_VERSION`, `PYRIGHT_PYTHON_PYRIGHT_VERSION`, and `PYRIGHT_PYTHON_VERBOSE` (stale README) do not exist in `v1.1.414` code.

### Astral `ty` Status, Config, and Known Gaps (**Read** & **Measured**, 2026-12-18)

- **Stability & cadence (**Read**):** Reached **`1.0.0` GA on 2026-12-01** ([`1.0.0` release](https://github.com/astral-sh/ty/releases/tag/1.0.0): *"ready to recommend ty for production use"*), `1.5.0` released 2026-12-17. Minor releases ship every **2–7 days** (`1.0.0` -> `1.5.0` in 16 days); per [`docs/reference/versioning.md`](https://github.com/astral-sh/ty/blob/1.5.0/docs/reference/versioning.md), **minor releases may add new type errors** (exact CI pinning required). **Measured** in `unshare -rn`: `ty check` passed offline in **`0.044s`** (40x faster than `pyright`'s `1.724s`); `readelf` confirmed max symbol `GLIBC_2.17`.
- **Configuration (**Read**, [`docs/configuration.md`](https://github.com/astral-sh/ty/blob/1.5.0/docs/configuration.md)):** `ty.toml` overrides sibling `pyproject.toml` `[tool.ty]`; merges `$XDG_CONFIG_HOME/ty/ty.toml`. Key tables: `[environment]` (`python-version`, `python`, `extra-paths`), `[rules]`, `[analysis]` (`respect-type-ignore-comments`, `strict-equality-semantics`, `strict-generic-narrowing`), `[overrides]`, `[project-manager]` (defaults `"none"`, set `TY_UV=off` to hard-forbid `uv`), `[terminal]`.
- **Known gaps at `1.5.0` (95% typing conformance at 1.0; open `astral-sh/ty` issues read 2026-12-18):**
  - **`TypedDict` (22 open):** No diagnostic on indexing `NotRequired` keys ([`#2810`](https://github.com/astral-sh/ty/issues/2810)), no generic functional `TypedDict(...)` ([`#2512`](https://github.com/astral-sh/ty/issues/2512)), incomplete op/multi-inheritance checks ([`#154`](https://github.com/astral-sh/ty/issues/154)), full-scope bidirectional dict-literal inference ([`#3563`](https://github.com/astral-sh/ty/issues/3563)), open-`TypedDict` unpack soundness ([`#3757`](https://github.com/astral-sh/ty/issues/3757)), plus our **Measured** Q1/Q3 gaps (rejecting `Scope` for non-TypeVar `type[Mapping[str, object]]`; union-on-`Table` error messages).
  - **Generics (168 open):** `ParamSpec`/`TypeVarTuple` not yet migrated to new constraint-set solver ([`#3555`](https://github.com/astral-sh/ty/issues/3555), [`#4152`](https://github.com/astral-sh/ty/issues/4152)), `TypeVarTuple` bounds ignored ([`#5103`](https://github.com/astral-sh/ty/issues/5103)), higher-order generics ([`#3186`](https://github.com/astral-sh/ty/issues/3186)), frozen dataclass covariance on 3.13+ ([`#2666`](https://github.com/astral-sh/ty/issues/2666)).
  - **Overloads (45 open):** No overlapping-overload check ([`#103`](https://github.com/astral-sh/ty/issues/103)), unannotated implementation validation ([`#1232`](https://github.com/astral-sh/ty/issues/1232)), conflicting defaults ([`#2765`](https://github.com/astral-sh/ty/issues/2765)), overloads via `ParamSpec`/`Concatenate` ([`#4539`](https://github.com/astral-sh/ty/issues/4539)).
  - **`.pyi` Stubs (16 open):** No `stubgen`/`stubtest` ([`#1597`](https://github.com/astral-sh/ty/issues/1597), [`#3943`](https://github.com/astral-sh/ty/issues/3943)), `.pyi` vs `.py` nominal equivalence bug ([`#1306`](https://github.com/astral-sh/ty/issues/1306)), no `implicit-reexport` ([`#200`](https://github.com/astral-sh/ty/issues/200)) or missing-`py.typed` rule ([`#3638`](https://github.com/astral-sh/ty/issues/3638)).

### My Read (Q7)
For offline CI, **PyPI `pyright[nodejs]`** (or PyPI/conda-forge `pyright` + Wolfi/conda `nodejs`) with **`PYRIGHT_PYTHON_IGNORE_WARNINGS=1`** runs with zero network after install without adopting `basedpyright` (now in maintenance mode), at the cost of a ~60 MB Node footprint and two license flags if dev/CI tools are audited (`typing-extensions` `PSF-2.0`, bundled `npm` `Artistic-2.0`). **`ty 1.5.0`** is strictly offline (`TY_UV=off`), tiny (~17 MB `GLIBC_2.17` binary), 40x faster, and GA, at the cost of exact-version pinning against its 2–7-day minor cadence and still-maturing generic/overload/stub diagnostics.

---

## 8. `fork` and Exit in a Library with Background Threads

### `os.register_at_fork`, PID Checks, and Python 3.12–3.14 Fork Rules (**Read** & **Measured**, 2026-12-18)

- **`os.register_at_fork` ([CPython `v3.14.0` `Doc/library/os.rst:4833-4867`](https://github.com/python/cpython/blob/ebf955df7a89ed0c7968f79faec1de49f61ed7cb/Doc/library/os.rst#L4833-L4867)):** Has **no unregister API** (must bind via `weakref.WeakMethod` to avoid leaking instances), does not serialize concurrent forks, does not fire for C-level `fork()` or `subprocess` (`execve`) launches, and **cannot unlock Rust mutexes or DuckDB C++ locks** held by threads that vanished at `fork()`. POSIX [`pthread_atfork` Rationale](https://pubs.opengroup.org/onlinepubs/9699919799.2018edition/functions/pthread_atfork.html) notes multi-threaded children may only safely call async-signal-safe functions before `exec` and flags `pthread_atfork` for possible formal deprecation.
- **Distinguishing a forked child from an exec'd subprocess (**Read** & **Measured** on Python `3.12.16`):**
  - An exec'd subprocess (`subprocess.run`/`Popen`, `posix_spawn`, `multiprocessing` `spawn`) replaces the address space via `execve`, closes `O_CLOEXEC` FDs (default in Python 3.4+ and Rust `std::fs`), starts with fresh uninitialized Rust `static`s (`saved_pid == current_pid`), and **never triggers `os.register_at_fork`** (**Measured:** `subprocess.run` produced `events: []`; `os.fork()` produced `['before:63304', 'parent:63304']`).
  - Only a **forked child** sees an already-initialized handle/Rust `static` whose recorded `origin_pid != std::process::id()`. PID reuse cannot occur between a live parent and its direct forked child (Linux `pid_max` **Measured** at `4194304`).
- **Python 3.12+ warnings & Python 3.14 default change (**Read** & **Measured**):**
  - **Python 3.12 (`DeprecationWarning` on `os.fork()`, [`cpython#100228`](https://github.com/python/cpython/issues/100228)):** [`Modules/posixmodule.c:7978-8077`](https://github.com/python/cpython/blob/ebf955df7a89ed0c7968f79faec1de49f61ed7cb/Modules/posixmodule.c#L7978-L8077) counts **OS-level threads** via `/proc/self/stat` field 20 on Linux and `task_threads()` on macOS! **Measured** (`Python 3.12.16` + 10-line C `pthread_create` `.so` with `"threading" not in sys.modules`): calling `os.fork()` emitted `DeprecationWarning: This process (pid=63199) is multi-threaded, use of fork() may lead to deadlocks in the child.` A Rust `std::thread::spawn` triggers this even if the host never imports `threading`.
  - **Python 3.14 ([`cpython#84559`](https://github.com/python/cpython/issues/84559)):** Default `multiprocessing` and `ProcessPoolExecutor` start method on Linux/POSIX changed from `fork` to `forkserver` (`spawn` on macOS since 3.8).

### Comparable Systems Audit (**Read** at pinned commits, 2026-12-18)

| Library (Pinned Ref) | Fork Strategy | Exit Flush & Timeout | Authors' Stated Reason (Verbatim) & Reported Costs | Fit to Our System (Rust + DuckDB + exec'd subprocesses) |
|---|---|---|---|---|
| **OpenTelemetry Python** ([`v1.46.2`](https://github.com/open-telemetry/opentelemetry-python/blob/b70e79b4d8f7aa5f5f20f24c870bc1fad72b0244/opentelemetry-sdk/src/opentelemetry/sdk/_shared_internal/__init__.py#L105-L237)) | `os.register_at_fork(after_in_child=weak)` + lazy `_pid != os.getpid()` on `emit()` -> clears queue, replaces Python locks, spawns new daemon thread | `atexit.register(self.shutdown)` (`timeout_millis=30_000`) | Shutdown comment: *"It's possible that a single export call is ongoing and the thread isn't finished. In this case we will return instead of waiting..."* **Costs:** Other SDK locks still deadlock post-fork ([`#4215`](https://github.com/open-telemetry/opentelemetry-python/issues/4215), [`#5770`](https://github.com/open-telemetry/opentelemetry-python/issues/5770), [`#6062`](https://github.com/open-telemetry/opentelemetry-python/issues/6062)). | Python lock reinit cannot unlock native DuckDB/Rust mutexes; 30 s exit timeout is too slow for short-lived subprocesses. |
| **Sentry SDK** ([`3.1.0`](https://github.com/getsentry/sentry-python/blob/c517f525acbfb3b0b283775dd9db41a959a1ba0a/sentry_sdk/worker.py#L50-L139)) | `BackgroundWorker`: lazy `_thread_for_pid` check only; newer `Monitor`/`_Batcher` added `os.register_at_fork(after_in_child=weak)` | `AtexitIntegration`: `atexit.register(_shutdown)`, `shutdown_timeout = 2` s (0.1 s silent grace + stderr notice) | [`monitor.py:40-48`](https://github.com/getsentry/sentry-python/blob/c517f525acbfb3b0b283775dd9db41a959a1ba0a/sentry_sdk/monitor.py#L40-L48): *"If `os.fork()` runs while another thread holds `self._thread_lock`, the child inherits the lock locked... We bind via a `WeakMethod`... `register_at_fork` has no unregister API."* **Costs:** `BackgroundWorker`'s PID-only check still deadlocks ([`#6164`](https://github.com/getsentry/sentry-python/issues/6164)). | 2 s bounded `atexit` fits short-lived subprocesses well; PID-only check must happen *before* touching any Rust lock. |
| **Datadog `ddtrace`** ([`v4.17.3`](https://github.com/DataDog/dd-trace-py/blob/8801323b93b33b990f2229bb64826e01a0b56898/ddtrace/internal/forksafe.py#L38-L149)) | Serialized `_fork_lock` + `os.register_at_fork` + `ResetObject` proxies + stop/join threads in `before_fork` + 100 ms delayed child restart | `atexit` + `SIGTERM`/`SIGINT` (`SHUTDOWN_TIMEOUT = 5` s; skips default `SIGINT` to avoid breaking `asyncio.Runner`) | [`forksafe.py:92-100`](https://github.com/DataDog/dd-trace-py/blob/8801323b93b33b990f2229bb64826e01a0b56898/ddtrace/internal/forksafe.py#L92-L100): *"CPython runs the before-fork and after-fork-in-parent callbacks outside of any lock... we serialize them."* **Costs:** Real production freezes/deadlocks from joining threads in `before_fork` ([`#18773`](https://github.com/DataDog/dd-trace-py/issues/18773), [`#21770`](https://github.com/DataDog/dd-trace-py/issues/21770)). | Overkill and hazardous for an explicit library whose sibling tasks are exec'd subprocesses, not prefork workers. |
| **`grpcio`** ([`v1.86.1`](https://github.com/grpc/grpc/blob/a06dd0e97b42bebc077fb49c369bffe8308c578e/doc/fork_support.md#L9-L37)) | Opt-in `GRPC_ENABLE_FORK_SUPPORT=1` (`poll`/`epoll1` only), `os.register_at_fork` + C++ `pthread_atfork`, 5 s pre-fork thread drain | No global `atexit`; explicit `close()` / GC | [`doc/fork_support.md`](https://github.com/grpc/grpc/blob/a06dd0e97b42bebc077fb49c369bffe8308c578e/doc/fork_support.md#L9-L37): *"There is no active development to extend fork-support's coverage... if the application only instantiate gRPC Python objects after calling `fork()`, then `fork()` will work normally."* **Costs:** Hangs/crashes ([`#40741`](https://github.com/grpc/grpc/issues/40741), [`#41768`](https://github.com/grpc/grpc/issues/41768)). | Direct cautionary tale: native thread pools + sockets/DB handles cannot safely survive `fork()`. |
| **`psycopg` v3** ([`pool-3.3.4`](https://github.com/psycopg/psycopg/blob/c45ab2a76fcc58387f557c5e1903371439aef448/psycopg_pool/psycopg_pool/pool.py#L119-L138)) | None (explicitly unsupported; advises `open=False` before fork + `open()` after) | No auto-`atexit` (advises user `atexit.register(pool.close)` or `with`); `__del__` joins workers (`timeout=5.0` s) | [`docs/advanced/async.rst:62-69`](https://github.com/psycopg/psycopg/blob/c45ab2a76fcc58387f557c5e1903371439aef448/docs/advanced/async.rst#L62-L69): *"Connections are not process-safe and cannot be shared across processes... make sure that the database connections are created after the worker process is forked."* **Costs:** Opaque socket errors if misused ([`#395`](https://github.com/psycopg/psycopg/issues/395), [`#651`](https://github.com/psycopg/psycopg/issues/651)). | Closest native-resource constraint; adding an explicit PID mismatch check prevents silent corruption. |

### Rust Threads at Interpreter Exit & PyO3 `0.30.1` (`abi3-py311`) (**Read** & **Measured**, 2026-12-18)

- **`Py_FinalizeEx` order ([CPython `v3.14.0` `Python/pylifecycle.c:2025-2255`](https://github.com/python/cpython/blob/ebf955df7a89ed0c7968f79faec1de49f61ed7cb/Python/pylifecycle.c#L2025-L2255)):** (1) joins **only** non-daemon Python `threading.Thread`s (ignores `std::thread::spawn`), (2) runs Python `atexit` callbacks LIFO while interpreter is intact (**Measured** on `3.12.16`: runs on normal exit, `sys.exit`, `SIGINT`; skipped on `os._exit` and default `SIGTERM`), (3) marks runtime finalizing & tears down interpreter, (4) runs C `Py_AtExit` (32-slot global cap, no Python API calls), (5) `main()` exits -> OS kills all unjoined Rust threads abruptly without unwinding, and Rust `static` items **never** call `Drop`.
- **GIL-during-shutdown hazard under `abi3-py311` ([PyO3 `v0.30.1`](https://github.com/PyO3/pyo3/blob/f168538672f2c32e32f7c1b702a502ee92de1edf/src/internal/state.rs#L116-L120)):** On Python 3.11–3.13, acquiring the GIL after finalization triggers `pthread_exit()` (UB in Rust); Python 3.14 hangs the thread instead. PyO3 `v0.30.1` wraps `PyGILState_Ensure` and `PyEval_RestoreThread` (`#6085`) in a `HangThread` drop guard on `<3.14`, **but** `AttachGuard::try_attach`'s `Py_IsFinalizing()` check is gated on `#[cfg(Py_3_13)]` and is **compiled out under `abi3-py311`**. Keeping Rust worker threads **100% GIL-free** (holding zero `Py<T>` objects) avoids every shutdown GIL hazard.

### My Read (Q8)
Transparently reviving a native DuckDB + Rust writer thread across `fork()` carries `ddtrace`/`grpcio`-level deadlock risk with no benefit for an exec-based subprocess workload, while doing nothing (`psycopg`) risks opaque corruption if a caller accidentally forks. Recording `origin_pid = std::process::id()` and failing fast (or dropping/no-oping on the never-fail write path) before touching any Rust mutex — optionally paired with a `WeakMethod` `os.register_at_fork(after_in_child=...)` flag — cleanly separates forked children from exec'd subprocesses. At exit, pairing explicit context-manager `close()` with a weakref-backed Python `atexit` hook (not `Py_AtExit`'s 32-slot cap) and a short bounded deadline (2–5 s, prioritizing local DuckDB flush over HTTP push, with the GIL released) prevents short-lived subprocesses from hanging on a slow network while letting already-flushed DuckDB files survive `SIGTERM`/`SIGKILL`.

---

## 9. Conventions: Logging, Exception Hierarchies, and Context Managers in Stubs

### 9.1 Library Logging (**Read** & **Measured**, 2026-12-18)

- **Stdlib contract ([Python Logging Guide](https://docs.python.org/3/howto/logging.html), read 2026-12-18):** Use `logging.getLogger(__name__)` (never root), attach at most `logging.NullHandler()` on the top-level package logger (no `StreamHandler`/levels unless user opts in), keep `propagate = True`, and document logger names.
- **`extra={...}` pitfalls (**Read** & **Measured** on Python `3.12.16`):**
  - `Logger.makeRecord()` raises **`KeyError` synchronously before handler dispatch** on any collision with `LogRecord` attributes (**Measured:** all 22 keys — `name`, `msg`, `message`, `asctime`, `args`, `levelname`, `module`, `filename`, `lineno`, `funcName`, `created`, `msecs`, `relativeCreated`, `thread`, `threadName`, `process`, `processName`, Python 3.12's `taskName`, `pathname`, `exc_info`, `exc_text`, `stack_info` — raised `KeyError`), directly threatening a never-fail write path unless guarded/prefixed.
  - Formatter interactions: default stdlib `Formatter` ignores `extra`; `structlog 26.1.0` requires `ExtraAdder()`; `python-json-logger v4.2.0` (`merge_record_extra`) **silently drops `_`-prefixed keys**; OTel `LoggingHandler v0.67b2` drops non-primitive attribute values ([`opentelemetry-python#4421`](https://github.com/open-telemetry/opentelemetry-python/issues/4421)).
- **Comparable libraries (**Read** at pinned refs):** `httpx 0.29.0`, `urllib3 2.8.1` (except one internal `pip` workaround), `requests v2.34.2`, `opentelemetry-python v1.46.2`, `psycopg 62c5298d`, `sqlalchemy rel_2_1_10`, and `anyio 4.16.0` all avoid `extra={...}` and use lazy `%s` formatting. `django 7045038d` is the canonical precedent for documenting `extra` fields via per-logger *"Messages to this logger have the following extra context:"* key/type tables.

### 9.2 Exception Hierarchies & PyO3 Constraints (**Read**, 2026-12-18)

| Library (Pinned Ref) | Root & Builtin Inheritance | Stated Author Reason (Verbatim) & Real-World Regrets |
|---|---|---|
| **`polars`** ([`py-2.2.0`](https://github.com/pola-rs/polars/blob/py-2.2.0/crates/polars-python/src/exceptions.rs#L1-L34)) | Single `PolarsError(Exception)` via PyO3 `create_exception!` + 13 subclasses | [`#13615`](https://github.com/pola-rs/polars/pull/13615): *"It's now possible to catch all Polars-native [errors] by catching `PolarsError`, rather than having to catch the specific error."* |
| **`psycopg`** ([`62c5298d`](https://github.com/psycopg/psycopg/blob/62c5298de4/psycopg/psycopg/errors.py#L275-L346)) | Single `Error(Exception)` (PEP 249) | [PEP 249](https://peps.python.org/pep-0249/): *"You can use this to catch all errors with one single except statement... It must be a subclass of the Python `Exception` class."* |
| **`httpx`** ([`0.29.0`](https://github.com/encode/httpx/blob/0.29.0/httpx/_exceptions.py#L1-L355)) | `HTTPError(Exception)` main tree + `StreamError(RuntimeError)` + `InvalidURL(Exception)` | No stated reason for `Exception` vs `OSError` (**Inferred:** HTTP errors aren't OS errors; stream state misuse maps to `RuntimeError`). |
| **`requests`** ([`v2.34.2`](https://github.com/psf/requests/blob/v2.34.2/src/requests/exceptions.py#L20-L146)) | `RequestException(IOError)` + dual-inherited leaves (`InvalidURL(RequestException, ValueError)`) | Moved off `RuntimeError` to `IOError` in [`#1532`](https://github.com/psf/requests/issues/1532); custom constructors/dual inheritance caused pickle bugs ([`#6628`](https://github.com/psf/requests/issues/6628)). |
| **`pydantic`** ([`v2.14.4`](https://github.com/pydantic/pydantic/blob/v2.14.4/pydantic/errors.py#L82-L163)) & **`orjson`** ([`3.13.0`](https://github.com/ijl/orjson/blob/3.13.0/src/typeref.rs#L176-L186)) | No single root; semantic stdlib bases (`ValidationError(ValueError)`, `PydanticUserError(Mixin, RuntimeError)`, `orjson.JSONDecodeError(json.JSONDecodeError)`) | Moving `PydanticUserError` off `TypeError` to `RuntimeError` was a breaking fix ([`pydantic#12576`](https://github.com/pydantic/pydantic/issues/12576)/[`#12579`](https://github.com/pydantic/pydantic/pull/12579)); `ValidationError` pickle issue ([`pydantic-core#959`](https://github.com/pydantic/pydantic-core/issues/959)). |
| **`botocore`** ([`1.45.3`](https://github.com/boto/botocore/blob/1.45.3/botocore/exceptions.py#L31)) | Split roots: `BotoCoreError(Exception)` vs `ClientError(Exception)` | [`botocore#899`](https://github.com/boto/botocore/issues/899) (still open): *"I think the intent was for `ClientError` to subclass from `BotoCoreError`. I think there's a small chance of backwards incompatibility with `except BotoCoreError: ... except ClientError:`."* |

**PyO3 `v0.30.1` constraint (**Read**, [`src/exceptions.rs:167-230`](https://github.com/PyO3/pyo3/blob/v0.30.1/src/exceptions.rs#L167-L230), [PyO3 guide](https://pyo3.rs/v0.30.1/exception)):**
- `create_exception!` supports single-inheritance trees on all `abi3` versions (including `abi3-py311`), but **does NOT support multiple inheritance** ([`PyO3/pyo3#4979`](https://github.com/PyO3/pyo3/issues/4979), open; even `PyErr::new_type` takes a single `Option<&Bound<'py, PyType>>`).
- `#[pyclass(extends=PyException)]` requires **`abi3-py312+`** (unavailable on `abi3-py311`) and also lacks multiple inheritance.
- To dual-inherit `(MyBaseError, ValueError)` without `unsafe` FFI, define exceptions in pure Python and import them into Rust via `pyo3::import_exception!`.

### 9.3 Context Managers in Type Stubs (**Read** & **Measured**, 2026-12-18)

- **`typing.Self` (PEP 673, stdlib 3.11+):** Recommended by [Writing and Maintaining Stub Files](https://typing.python.org/en/latest/guides/writing_stubs.html) and enforced by Ruff `PYI034` for `def __enter__(self) -> Self: ...` when returning `self` (use `-> Client` or `-> None` when returning another object).
- **`AbstractContextManager[T]` vs explicit `__enter__`/`__exit__`:**
  - Use `-> AbstractContextManager[T]` for opaque factory functions (`@contextmanager`-style). In [`typeshed@85cb6b9e18` `stdlib/contextlib.pyi:31-52`](https://github.com/python/typeshed/blob/85cb6b9e18/stdlib/contextlib.pyi#L31-L52), its second parameter `_ExitT_co` defaults to `bool | None` (non-suppressing).
  - On concrete PyO3 classes, declare explicit `__enter__` + `__exit__` directly: matches runtime `__mro__`, satisfies `AbstractContextManager` structurally, passes `stubtest`/mypy/pyright/ty (**Measured**), and avoids mixin-return subtleties ([`microsoft/pyright#6624`](https://github.com/microsoft/pyright/issues/6624)).
- **`__exit__` return type & exception suppression ([Typing Spec: Exceptions](https://typing.python.org/en/latest/spec/exceptions.html), **Measured** on `mypy 2.5.0`, `pyright 1.1.414`, `ty 1.5.0`):**

| `__exit__` Return Type | Suppresses Exceptions? | `def f() -> int: with cm: raise ...` | `with cm: x = 42; return x` | Narrowing `a: str \| None` across `with` | Extra Diagnostics |
|---|---|---|---|---|---|
| **`None`**, **`Literal[False]`**, **`Literal[False] \| None`**, **`bool \| None`**, **`AbstractContextManager[T]`** | **No** (all 3) | **OK** (all 3) | **OK** (all 3) | Narrowed to **`str`** (all 3) | Clean; `bool \| None` allows subclasses to suppress (LSP) |
| **`bool`** (or `Literal[True]`, `AbstractContextManager[T, bool]`) | **YES** (all 3) | **ERROR in all 3** (false missing return: mypy `[return]`, pyright `reportReturnType`, ty `invalid-implicit-return`) | **ERROR in pyright** (`reportPossiblyUnboundVariable`) | **Narrowing lost (`str \| None`) in all 3!** | mypy `[exit-return]` error if body returns `False` |

### My Read (Q9)
- **Logging:** Package-rooted `logging.getLogger(__name__)` + optional `NullHandler()` on the top-level package logger (no other handlers, `propagate=True`) and lazy `%s` messages avoids the synchronous `KeyError` hazard of `extra={...}` on a never-fail write path; if structured `extra` keys are needed, prefix them without a leading `_`, keep values primitive, guard against `KeyError`, and document them per-logger like Django.
- **Exceptions:** A single pure-`Exception` root (`create_exception!` on `abi3-py311`) avoids the unfixable post-1.0 split (`botocore#899`) and PyO3 multiple-inheritance limits (`PyO3/pyo3#4979`). If dual-inheriting leaf errors from `ValueError`/`RuntimeError` is desired for idiomatic catches, defining exceptions in the pure-Python wrapper and using `pyo3::import_exception!` avoids `unsafe` FFI at the cost of verifying pickling and risking over-broad `except ValueError` catches.
- **Context managers in stubs:** Use `-> AbstractContextManager[Client[...]]` for opaque context-manager factories and explicit `def __enter__(self) -> Self` / `def __exit__(self, exc_type: type[BaseException] | None, exc_val: BaseException | None, exc_tb: TracebackType | None, /) -> None` on concrete handles — never `-> bool` unless exceptions are genuinely suppressed.

---

## Not Verified

- **Live `stubtest` run against a compiled PyO3 `0.30.1` `abi3-py311` `.so` binary** (Q6): Measured `stubtest` on a local Python module + `.pyi` pair; PyO3 `__text_signature__` and allowlist behavior were **Read** from PyO3 `v0.30.1` docs and `pydantic-core`'s `.mypy-stubtest-allowlist`.
- **Transitive Rust crate licenses inside `ty 1.5.0`** (Q7) and **exact transitive `unsafe` counts in `pyo3-introspection` / `pyo3-stub-gen` deps** (Q6): Did not extract `THIRDPARTY.yml` from `conda-forge/ty` or run `cargo-geiger` over transitive crates (`goblin`, `inventory`, `rustpython-parser`).
- **Live `unshare -rn` execution of `pyright[nodejs]` and `basedpyright`** (Q7): Offline tests ran `pyright 1.1.414` + system `node v22.23.5` and `ty 1.5.0`; `nodejs-wheel-binaries` and `basedpyright` offline execution paths were **Read** in source code.
- **macOS arm64, Linux aarch64, and Chainguard `wolfi-base` container execution** (Q7, Q8): All measurements ran on Linux x86_64 (`glibc 2.39`); macOS `task_threads()` / `PID_MAX`, `aarch64` wheels, and Wolfi compatibility were **Read** from CPython source, PyPI wheel metadata, conda-forge repodata, Wolfi `APKINDEX`, and `readelf` (`GLIBC_2.17`).
- **DuckDB C++ internal thread-pool behavior on `fork()` / abrupt `exit()`** (Q8) and **POSIX `fcntl` vs `flock` lock inheritance** (Q8): Not measured directly with a DuckDB binary in this sweep.
- **Python 3.11 / 3.13 / 3.14 runtime measurements for Q8 (`atexit`/signals) and Q9 (`LogRecord` reserved keys, `AbstractContextManager[int, None]`)**: Q4 was measured across all four runtimes (`3.11.18`–`3.14.10`); Q8/Q9 runtime scripts ran on `3.12.16` while `3.13`/`3.14` CPython behavior was **Read** in pinned source.
- **`botocore` exhaustive `extra=` audit** (Q9) and **full ~3,000-line `nodejs/node` `LICENSE` parse** (Q7): Audited primary files and major subcomponents only.

## Leads I Did Not Follow

- **Meta's `pyrefly` and `zuban` type checkers** (Q6, Q7): Outside the prompt's target checker set (`mypy`, `pyright`, `ty`).
- **Installing Microsoft's `pyright` directly via `npm`** (Q7): Avoids `pyright-python` and its `typing-extensions` (`PSF-2.0`) dependency, at the cost of managing an npm lockfile alongside Python tooling.
- **Custom `# E:` multi-checker harness** (Q6): Unnecessary while stacked checker-scoped ignores + unused-ignore flags cover all three checkers with zero extra code.
- **`PyUnstable_AtExit` (Python 3.13+)** and **free-threaded CPython (`PEP 703`)** (Q8): Incompatible with `abi3-py311`.
- **Linux `pidfd_open` / `/proc/self/stat` start-time PID-reuse checks** (Q8): Unneeded for detecting a direct fork from a live parent.
- **Async context managers (`__aenter__`/`__aexit__`)** and **PEP 654 `ExceptionGroup` subclassing in PyO3** (Q9): Library is thread-based and synchronous.
