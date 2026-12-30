# Copyright 2026 Steven Cutting
"""Read and change closed files with the ``duckdb`` package, and not through the client."""

from __future__ import annotations

import uuid
from typing import TYPE_CHECKING

import duckdb

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence
    from pathlib import Path


def _query(file: Path, sql: str) -> list[dict[str, object]]:
    with duckdb.connect(str(file), read_only=True) as database:
        result = database.execute(sql)
        names = [column[0] for column in result.description]
        return [
            {
                name: str(value) if isinstance(value, uuid.UUID) else value
                for name, value in zip(names, row, strict=True)
            }
            for row in result.fetchall()
        ]


def change(file: Path, statements: str) -> None:
    """Change a closed file, and so its bytes."""
    with duckdb.connect(str(file)) as database:
        database.execute(statements)


def closed_files(root: Path) -> Sequence[Path]:
    """Give the closed database files under a root, in the order of their numbers.

    A file that a run has open has a log beside it from its first stored row. It is not
    listed, and is never opened to find out.
    """
    return [
        file
        for file in sorted(root.glob("*.duckdb"))
        if not file.with_name(f"{file.name}.wal").exists()
    ]


def rows(
    file: Path, namespace: str, name: str, select: str = "*"
) -> Sequence[Mapping[str, object]]:
    """Give a table's rows, or what ``select`` makes of them; none if there is no such table."""
    if namespace != "transect":
        tables = {(row["namespace"], row["name"]) for row in rows(file, "transect", "tables")}
        if (namespace, name) not in tables:
            return []
    return _query(file, f'SELECT {select} FROM "{namespace}"."{name}"')  # noqa: S608 -- names in a test.
