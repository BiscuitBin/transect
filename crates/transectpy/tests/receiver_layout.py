# Copyright 2026 Steven Cutting
"""Read the push layout by name and retain immutable files for lazy row inspection."""

from __future__ import annotations

import json
from dataclasses import dataclass
from itertools import zip_longest
from typing import TYPE_CHECKING, TypedDict

import duckdb

if TYPE_CHECKING:
    from collections.abc import Iterator
    from pathlib import Path

TableName = tuple[str, str]
FileKey = tuple[str, int]
Slot = tuple[str, TableName, tuple[str, ...] | None, tuple[object, ...]]


class Column(TypedDict):
    """Declared column, including its on-disk type."""

    name: str
    type: str
    required: bool


class Component(TypedDict):
    """Library metadata embedded in a table declaration."""

    name: str
    version: str | None


class Definition(TypedDict):
    """Known keys in a table definition. Future keys are retained."""

    kind: str
    component: Component | None
    tenant_scope: str
    tenant_levels: list[str]
    columns: list[Column]
    key: list[str]


class Producer(TypedDict):
    """Producer fields from the file, ignoring unknown columns."""

    run_id: str
    service: str
    host: str | None
    process: str | None
    pid: int | None
    parent_run_id: str | None


@dataclass(frozen=True, slots=True)
class ReceivedRow:
    """One stored row. Timestamps are UTC epoch microseconds and JSON stays compact text."""

    table: TableName
    run_id: str
    position: int
    observed_time: int
    attribution: str
    tenant: dict[str, str] | None
    values: dict[str, object]


def _quote(name: str) -> str:
    return '"' + name.replace('"', '""') + '"'


def _qualified(catalog: str, table: TableName) -> str:
    return ".".join(map(_quote, (catalog, *table)))


def _connect(path: Path) -> duckdb.DuckDBPyConnection:
    return duckdb.connect(
        str(path),
        read_only=True,
        config={
            "threads": 1,
            "enable_external_access": False,
            "autoload_known_extensions": False,
            "autoinstall_known_extensions": False,
        },
    )


def _producers(db: duckdb.DuckDBPyConnection) -> dict[str, Producer]:
    producers: dict[str, Producer] = {}
    for run_id, service, host, process, pid, parent in db.execute(
        "SELECT run_id, service, host, process, pid, parent_run_id FROM transect.producers"
    ).fetchall():
        if run_id is None or service is None or run_id in producers:
            msg = "NULL required producer field or duplicate producer run_id"
            raise ValueError(msg)
        producers[run_id] = Producer(
            run_id=run_id,
            service=service,
            host=host,
            process=process,
            pid=pid,
            parent_run_id=parent,
        )
    return producers


def _definition(text: str) -> Definition:
    result: Definition = json.loads(text)
    if not isinstance(result, dict) or not Definition.__required_keys__.issubset(result):
        msg = "incomplete table definition"
        raise ValueError(msg)
    component = result["component"]
    if component is not None and (
        not isinstance(component, dict)
        or not isinstance(component.get("name"), str)
        or "version" not in component
        or not isinstance(component["version"], str | None)
    ):
        msg = "component must be null or an object with name and version"
        raise ValueError(msg)
    return result


def _select(catalog: str, table: TableName, definition: Definition) -> str:
    tenant = '"_transect_tenant"' if definition["tenant_scope"] == "tenant_scoped" else "NULL"
    fields = [
        '"_transect_run_id"',
        '"_transect_position"',
        'epoch_us("_transect_observed_time")',
        '"_transect_attribution"',
        tenant,
    ]
    for column in definition["columns"]:
        name = _quote(column["name"])
        fields.append(f"epoch_us({name})" if column["type"] == "timestamp" else name)
    return f"SELECT {', '.join(fields)} FROM {_qualified(catalog, table)}"  # noqa: S608 -- all dynamic identifiers are quoted


@dataclass(frozen=True, slots=True)
class ReceivedFile:
    """The stored bytes own the rows. Only metadata is materialised before confirmation."""

    path: Path
    producers: dict[str, Producer]
    definitions: dict[TableName, Definition]
    duplicate_slots: tuple[TableName, ...]

    def rows(self, *, keyed_only: bool = False, ordered: bool = False) -> Iterator[ReceivedRow]:
        """Read projected values in bounded batches; skip time series for keyed lookups."""
        with _connect(self.path) as db:
            catalog = db.execute("SELECT current_database()").fetchall()[0][0]
            for table, definition in sorted(self.definitions.items()):
                if keyed_only and definition["kind"] != "keyed_state":
                    continue
                columns = [col["name"] for col in definition["columns"]]
                query = _select(catalog, table, definition)
                if ordered:
                    query += ' ORDER BY "_transect_run_id", "_transect_position"'
                result = db.execute(query)
                while batch := result.fetchmany(2048):
                    for run, position, observed, attribution, path, *values in batch:
                        yield ReceivedRow(
                            table,
                            run,
                            position,
                            observed,
                            attribution,
                            path,
                            dict(zip(columns, values, strict=True)),
                        )

    def same_rows(self, other: ReceivedFile) -> bool:
        """Compare sorted row streams, retaining signed zero and Python value types."""
        for a, b in zip_longest(self.rows(ordered=True), other.rows(ordered=True)):
            if a is None or b is None or a != b:
                return False
            for name, first in a.values.items():
                second = b.values[name]
                if type(first) is not type(second):
                    return False
                if (
                    isinstance(first, float)
                    and isinstance(second, float)
                    and first.hex() != second.hex()
                ):
                    return False
        return True


def inspect_file(path: Path, key: FileKey) -> ReceivedFile:
    """Check the envelope and all producer references before the receiver gives an answer."""
    with _connect(path) as db:
        envelope = db.execute(
            "SELECT layout_version, run_id, file_number FROM transect.file"
        ).fetchall()
        if envelope != [(1, *key)]:
            msg = f"transect.file {envelope!r} differs from request {(1, *key)!r}"
            raise ValueError(msg)
        producers = _producers(db)
        definitions = {
            (ns, name): _definition(text)
            for ns, name, text in db.execute(
                "SELECT namespace, name, definition FROM transect.tables"
            ).fetchall()
        }
        catalog = db.execute("SELECT current_database()").fetchall()[0][0]
        duplicates = []
        for table, definition in definitions.items():
            # Bind every declared field now. DuckDB projects only the run id for this scan.
            select = _select(catalog, table, definition)
            query = f'SELECT DISTINCT "_transect_run_id" FROM ({select}) AS data'  # noqa: S608 -- select quotes all identifiers
            if any(run not in producers for (run,) in db.execute(query).fetchall()):
                msg = f"{table} has a row with no matching producer"
                raise ValueError(msg)
            if definition["kind"] == "keyed_state":
                slot = ["_transect_run_id", *definition["key"]]
                if definition["tenant_scope"] == "tenant_scoped":
                    slot.append("_transect_tenant")
                group = ", ".join(map(_quote, slot))
                duplicate = (
                    f"SELECT 1 FROM {_qualified(catalog, table)} "  # noqa: S608 -- quoted identifiers
                    f"GROUP BY {group} HAVING count(*) > 1 LIMIT 1"
                )
                if db.execute(duplicate).fetchone():
                    duplicates.append(table)
    return ReceivedFile(path, producers, definitions, tuple(duplicates))
