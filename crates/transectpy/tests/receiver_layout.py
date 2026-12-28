# Copyright 2026 Steven Cutting
"""The checks a receiver makes on the contents of a new file: layout version 1, by name.

Ticket 45 gives the layout under "Layout version 1". A table or a column that it does not name
is ignored where it says so, and every other difference is a ``LayoutError``.
"""

from __future__ import annotations

import json
import re
from typing import TYPE_CHECKING, Any, TypedDict

import duckdb

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence
    from pathlib import Path

_TENANT = "_transect_tenant_"
_INSTANT = "TIMESTAMP WITH TIME ZONE"
_METADATA = {
    "file": {"layout_version": "INTEGER", "run_id": "UUID", "file_number": "BIGINT"},
    "tables": {"namespace": "VARCHAR", "name": "VARCHAR", "definition": "VARCHAR"},
    "producers": {
        "run_id": "UUID",
        "service": "VARCHAR",
        "host": "VARCHAR",
        "process": "VARCHAR",
        "pid": "BIGINT",
        "parent_run_id": "UUID",
    },
}
_EVERY_ROW = {
    "_transect_run_id": "UUID",
    "_transect_position": "BIGINT",
    "_transect_observed_time": _INSTANT,
    "_transect_attribution": "VARCHAR",
}
_TYPES = {
    "boolean": "BOOLEAN",
    "integer": "BIGINT",
    "float": "DOUBLE",
    "text": "VARCHAR",
    "bytes": "BLOB",
    "timestamp": _INSTANT,
    "json": "VARCHAR",
}


class LayoutError(Exception):
    """A file breaks a rule of the layout."""


class _Column(TypedDict):
    name: str
    required: bool
    type: str


class _Definition(TypedDict):
    columns: list[_Column]
    component: dict[str, str | None] | None
    key: list[str]
    kind: str
    tenant_levels: list[str]
    tenant_scope: str


def check(file: Path, run_id: str, number: int) -> None:
    """Raise a ``LayoutError`` unless the file keeps the layout and is the one named."""
    try:
        with duckdb.connect(str(file), read_only=True) as database:
            _check(database, run_id, number)
    except (duckdb.Error, ValueError, KeyError, TypeError) as error:
        msg = f"cannot be read: {error!r}"
        raise LayoutError(msg) from error


def _check(database: duckdb.DuckDBPyConnection, run_id: str, number: int) -> None:
    held = _columns(database)
    for name, columns in _METADATA.items():
        _expect_columns(("transect", name), columns, held)
    file = database.execute(
        "SELECT layout_version, run_id::VARCHAR, file_number FROM transect.file"
    )
    _expect((rows := file.fetchall()) == [(1, run_id, number)], f"transect.file holds {rows}")
    _expect_none(
        database,
        "a producer without its run or service, or two of one run",
        "SELECT run_id FROM transect.producers GROUP BY run_id "
        "HAVING run_id IS NULL OR count(*) > 1 OR count(service) = 0",
    )
    _expect_none(database, "a constraint", "FROM duckdb_constraints()")
    _expect_none(database, "an index", "FROM duckdb_indexes()")
    tables = database.execute("SELECT namespace, name, definition FROM transect.tables").fetchall()
    listed = [(namespace, name) for namespace, name, _ in tables]
    _expect(len(set(listed)) == len(listed), "a table is listed twice")
    unlisted = {table for table in held if table[0] != "transect"} - set(listed)
    _expect(not unlisted, f"{unlisted} are not in transect.tables")
    for namespace, name, text in tables:
        _check_table(database, (namespace, name), _definition(text), held)
    _check_positions(database, listed)


def _columns(database: duckdb.DuckDBPyConnection) -> dict[tuple[str, str], dict[str, str]]:
    held: dict[tuple[str, str], dict[str, str]] = {}
    for namespace, table, column, kind in database.execute(
        "SELECT schema_name, table_name, column_name, data_type FROM duckdb_columns() "
        "WHERE NOT internal"
    ).fetchall():
        held.setdefault((namespace, table), {})[column] = kind
    return held


def _definition(text: str) -> _Definition:
    definition: _Definition = json.loads(text)
    compact = json.dumps(definition, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    _expect(text == compact, f"a definition is not compact JSON with sorted keys: {text}")
    missing = _Definition.__required_keys__ - set(definition)
    _expect(not missing, f"a definition has no {missing}")
    component = definition["component"]
    _expect(
        component is None or (isinstance(component["name"], str) and "version" in component),
        f"a definition's component is {component}",
    )
    names = {column["name"] for column in definition["columns"]}
    _expect(set(definition["key"]) <= names, "a key column is not declared")
    kind = "keyed_state" if definition["key"] else "time_series"
    _expect(definition["kind"] == kind, f"a table with the key {definition['key']} is not {kind}")
    scope = "tenant_scoped" if definition["tenant_levels"] else "tenant_free"
    _expect(definition["tenant_scope"] == scope, f"a table's scope is not {scope}")
    return definition


def _is_compact(text: str) -> bool:
    """Say whether a value is JSON with the keys of each object sorted and no space around."""

    def in_order(pairs: list[tuple[str, object]]) -> None:
        keys = [key for key, _ in pairs]
        if keys != sorted(set(keys)):
            raise ValueError

    def refuse(_: str) -> None:
        raise ValueError

    try:
        json.loads(text, object_pairs_hook=in_order, parse_constant=refuse)
    except ValueError:
        return False
    return not re.search(r"\s", re.sub(r'"(?:[^"\\]|\\.)*"', "", text))


def _check_table(
    database: duckdb.DuckDBPyConnection,
    table: tuple[str, str],
    definition: _Definition,
    held: Mapping[tuple[str, str], Mapping[str, str]],
) -> None:
    levels = [_TENANT + level for level in definition["tenant_levels"]]
    declared = {column["name"]: _TYPES[column["type"]] for column in definition["columns"]}
    _expect_columns(table, _EVERY_ROW | dict.fromkeys(levels, "VARCHAR") | declared, held)
    extra = {name for name in held[table] if name.startswith(_TENANT)} - set(levels)
    _expect(not extra, f"{table} has {extra}, which are no levels of it")
    required = [column["name"] for column in definition["columns"] if column["required"]]
    for broken, condition in _broken_rows([*_EVERY_ROW, *required], levels):
        _expect_none(database, f"{table}: {broken}", f"FROM {_named(table)} WHERE {condition}")
    found = database.execute(f"SELECT count(*) FROM {_named(table)}").fetchone()  # noqa: S608 -- names of the file, quoted.
    _expect(found != (0,), f"{table} is listed and has no row")
    for column in definition["columns"]:
        if column["type"] == "json":
            name = _quoted(column["name"])
            values = database.execute(f"SELECT {name} FROM {_named(table)} WHERE {name} NOT NULL")  # noqa: S608 -- the same.
            wrong = next((text for (text,) in values.fetchall() if not _is_compact(text)), None)
            _expect(wrong is None, f"{table} has a json value of another form: {wrong}")
    if definition["key"]:
        slot = _list(["_transect_attribution", *levels, *definition["key"]])
        _expect_none(
            database,
            f"{table}: two rows in one slot",
            f"SELECT {slot} FROM {_named(table)} GROUP BY {slot} HAVING count(*) > 1",  # noqa: S608 -- names of the file, quoted.
        )


def _broken_rows(never_null: Sequence[str], levels: Sequence[str]) -> Sequence[tuple[str, str]]:
    """Name what a row may not be, each with the SQL condition that finds it."""
    states = "('attributed', 'unattributed')" if levels else "('untenanted')"
    return [
        ("a NULL that is never one", " OR ".join(f"{_quoted(c)} IS NULL" for c in never_null)),
        ("a position below 1", "_transect_position < 1"),
        ("an attribution of another scope", f"_transect_attribution NOT IN {states}"),
        (
            "a run without a producer",
            "_transect_run_id NOT IN (SELECT run_id FROM transect.producers)",
        ),
        *(
            (
                "a level that does not fit the attribution",
                f"({_quoted(level)} IS NULL) = (_transect_attribution = 'attributed')",
            )
            for level in levels
        ),
    ]


def _check_positions(
    database: duckdb.DuckDBPyConnection, tables: Sequence[tuple[str, str]]
) -> None:
    if tables:
        rows = " UNION ALL ".join(
            f"SELECT _transect_run_id, _transect_position FROM {_named(table)}"  # noqa: S608 -- names of the file, quoted.
            for table in tables
        )
        _expect_none(
            database, "a position twice in a run", f"FROM ({rows}) GROUP BY ALL HAVING count(*) > 1"
        )


def _expect_columns(
    table: tuple[str, str],
    columns: Mapping[str, str],
    held: Mapping[tuple[str, str], Mapping[str, str]],
) -> None:
    present = held.get(table, {})
    wrong = {name: present.get(name) for name, kind in columns.items() if present.get(name) != kind}
    _expect(not wrong, f"{table} has the wrong columns {wrong}")


def _expect_none(database: duckdb.DuckDBPyConnection, what: str, query: str) -> None:
    found: Any = database.execute(f"{query} LIMIT 1").fetchone()
    _expect(found is None, f"{what}: {found}")


def _expect(kept: bool, broken: str) -> None:  # noqa: FBT001 -- what is expected comes first.
    if not kept:
        raise LayoutError(broken)


def _named(table: tuple[str, str]) -> str:
    return f"{_quoted(table[0])}.{_quoted(table[1])}"


def _list(names: Sequence[str]) -> str:
    return ", ".join(map(_quoted, names))


def _quoted(name: str) -> str:
    return '"' + name.replace('"', '""') + '"'
