SWEEP 4: PYTHON TYPING FOR THE PUBLIC API

The Python API will be proposed as a type stub and must check cleanly under mypy (strict), pyright (strict) and Astral's `ty`, for Python 3.11 to 3.14. The intended shape, with placeholder names:

    class RequestLog(TypedDict):
        path: str
        status: int
        note: NotRequired[str]

    class Scope(TypedDict):          # tenant levels, in order
        org: str
        project: str

    request_log = confluence.time_series(RequestLog, namespace="web", name="request_log", tenant=Scope)
    settings = confluence.keyed_state(SettingKey, Setting, namespace="web", name="settings", tenant=Scope)

    with confluence.establish(Production(...)):          # or Fake()
        with confluence.get_client(tenant={"org": "a", "project": "b"}) as client:
            client.write(request_log, {"path": "/", "status": 200})
            client.write(settings, {"name": "theme"}, {"value": "dark"})
            client.write(request_log, {...}, tenant={"org": "c", "project": "d"})

The wish: a wrong key or value type in a row, key or tenant `dict` is reported by the checker at the call, and a correct call needs no cast or annotation. Install the newest mypy, pyright and ty in the remote workspace and MEASURE with small files: give each checker's version, the code, and its exact output. That is the main product of this sweep.

1. **A generic table handle.** `Table[RowT]` from `time_series(row: type[RowT], ...)`, and `write(table: Table[RowT], row: RowT)`. Which bound on `RowT` lets all three checkers accept a `TypedDict` class and then check a `dict` literal against it at `write`? (`Mapping[str, object]`, `Mapping[str, Any]`, no bound, a Protocol.) Does each checker infer `RowT` from the table and then check the literal, or widen to `dict[str, object]`? Show the error each prints for a wrong key, a missing key and a wrong value type.
2. **Keyed tables.** `KeyedTable[KeyT, ValueT]` and a `write` that takes two dicts. Compare one overloaded `write` against two methods. How do the three checkers report a call that fits no overload?
3. **Typed tenants.** One handle's tenant is used for tables with different levels: a table may declare `org` only, `org` and `project`, or none. Extra levels on the handle are ignored. Try: (a) a third type parameter `Table[RowT, TenantT]` and `Client[TenantT]`, with `write` accepting a table whose tenant type the handle's is assignable to (a `TypedDict` with more keys is assignable to one with fewer, unless closed); (b) `tenant: Mapping[str, str]` everywhere and no checking; (c) anything better. Which survive all three checkers without casts, and what do the errors look like? Also a per-write `tenant=` that replaces the handle's.
4. **Reading a `TypedDict` at run time**, on Python 3.11 to 3.14: `get_type_hints(include_extras=True)`, `__required_keys__`, `__optional_keys__`, `NotRequired`, `total=False`, inheritance, `from __future__ import annotations`, deferred annotations in 3.14 (`annotationlib`), `ReadOnly`, PEP 728 (`closed`, `extra_items`), a class defined inside a function. Which need `typing_extensions`? How do we refuse `T | None` on a required field?
5. **"Not given" apart from `None`.** PEP 661 and its status, `typing_extensions.Sentinel`, an enum member, and what httpx, the OpenAI and Anthropic SDKs, attrs, pydantic and dataclasses do. How does each read in a signature and in each checker's hover or error text?
6. **Keeping a stub honest for a PyO3 module.** `mypy.stubtest`, `pyright --verifytypes`, `pyo3-stub-gen`, PyO3's own introspection and stub generation (its status in 0.30), and the "pure-Python package over a private native module" layout used by `pydantic-core`, `cryptography`, `polars`, `orjson` and `rpds-py`. How do projects test types: `assert_type`, expected-error comments, `pytest-mypy-plugins`, `mypy-testing`? What is the equivalent of an expected error for pyright and for ty?
7. **Running pyright and ty offline in CI.** The PyPI `pyright` wrapper fetches Node and the pyright package on first use: when exactly, and how to stop it (`PYRIGHT_PYTHON_*` settings, the `pyright[nodejs]` extra, `basedpyright`, conda-forge's `pyright` and `nodejs`). Which route runs with no network after install? For `ty`: current version, release cadence, stability statement, conda-forge and PyPI packages, configuration (`ty.toml`, `[tool.ty]`), and known gaps for `TypedDict`, generics, overloads and stubs.
8. **`fork` and exit in a library with background threads.** `os.register_at_fork`, comparing process ids, Python's own warnings about `fork` with threads, and what OpenTelemetry's batch processor, Sentry, `ddtrace`, `grpc` and `psycopg` do. How is a forked child told apart from a subprocess that started a new program? What happens to a Rust thread at interpreter exit, and how do libraries bound their flush at exit (`atexit`, timeouts)?
9. **Conventions.** Library logging (logger names, no handlers, structured fields through `extra`, how fields are documented), exception hierarchies in comparable libraries (a base class, subclasses of `ValueError` or `RuntimeError`), and context managers in type stubs (`AbstractContextManager`, `Self`, `__exit__` return types).

Write the result to /tmp/sweep-4.md. When it is complete, reply with a summary of under 300 words and end with the final line SWEEP-4-DONE.
