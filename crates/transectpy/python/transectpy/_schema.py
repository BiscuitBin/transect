# Copyright 2026 Steven Cutting
"""Read a table's columns and its tenant levels from ``TypedDict`` classes."""

from __future__ import annotations

import types
import typing
from datetime import datetime
from typing import Annotated, ForwardRef, NotRequired, Required, TypeAlias

_JSON = object()

# Bound to this module, so that a host's annotation resolves wherever it is written.
if typing.TYPE_CHECKING:
    _Nested: TypeAlias = "Json"
else:
    _Nested = ForwardRef("Json", module=__name__)

Json: TypeAlias = Annotated[
    dict[str, _Nested] | list[_Nested] | str | int | float | bool | None, _JSON
]

_TYPES: dict[object, str] = {
    bool: "boolean",
    int: "integer",
    float: "float",
    str: "text",
    bytes: "bytes",
    datetime: "timestamp",
}


def _column_type(annotation: object) -> str:
    if typing.get_origin(annotation) is Annotated and annotation.__metadata__ == (_JSON,):  # type: ignore[attr-defined]
        return "json"
    if column_type := _TYPES.get(annotation):
        return column_type
    msg = f"no column type for the annotation {annotation!r}"
    raise ValueError(msg)


def _column(name: str, annotation: object, *, required: bool) -> tuple[str, str, bool]:
    if (origin := typing.get_origin(annotation)) in (NotRequired, Required):
        required = origin is Required
        (annotation,) = typing.get_args(annotation)
    members = typing.get_args(annotation)
    if typing.get_origin(annotation) in (types.UnionType, typing.Union) and not required:
        # An optional column takes ``None``, which is the same as leaving it out.
        present = [member for member in members if member is not type(None)]
        annotation = present[0] if len(present) == 1 else annotation
    return name, _column_type(annotation), required


def columns(cls: object) -> list[tuple[str, str, bool]]:
    """Give the name and the type of each field in order, and whether it is required."""
    if not typing.is_typeddict(cls):
        msg = f"{cls!r} is not a TypedDict class"
        raise ValueError(msg)
    required: frozenset[str] = vars(cls)["__required_keys__"]
    return [
        _column(name, annotation, required=name in required)
        for name, annotation in typing.get_type_hints(cls, include_extras=True).items()
    ]


def tenant_levels(cls: object) -> list[str]:
    """Give a table's tenant levels in order."""
    levels = columns(cls)
    if any(level[1:] != ("text", True) for level in levels):
        msg = "every tenant level must be a required str"
        raise ValueError(msg)
    return [name for name, _, _ in levels]
