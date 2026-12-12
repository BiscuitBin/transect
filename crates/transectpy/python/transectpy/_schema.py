# Copyright 2026 Steven Cutting
"""Translate the Python TypedDict vocabulary into the core's column definitions."""

from __future__ import annotations

import types
import typing
from datetime import datetime
from typing import Annotated, ForwardRef, NotRequired, Required, TypeAlias

_JSON_MARKER = object()
# A forward reference bound to this module still resolves when a caller imports
# just the package and annotates a field with the qualified name transectpy.Json.
if typing.TYPE_CHECKING:
    _Child: TypeAlias = "Json | None"
else:
    _Child = ForwardRef("Json | None", module=__name__)

Json: TypeAlias = Annotated[
    dict[str, _Child] | list[_Child] | str | int | float | bool, _JSON_MARKER
]
Column: TypeAlias = tuple[str, str, bool]
_KINDS: dict[object, str] = {
    bool: "boolean",
    int: "integer",
    float: "float",
    str: "text",
    bytes: "bytes",
    datetime: "timestamp",
}


def _column_kind(annotation: object, *, required: bool) -> str:
    args = typing.get_args(annotation)
    origin = typing.get_origin(annotation)
    if origin is Annotated and args[1:] == (_JSON_MARKER,):
        return "json"
    if origin in (types.UnionType, typing.Union) and type(None) in args and not required:
        members = [member for member in args if member is not type(None)]
        if len(members) == 1:
            return _column_kind(members[0], required=True)
    if kind := _KINDS.get(annotation):
        return kind
    msg = f"unsupported column annotation {annotation!r}"
    raise ValueError(msg)


def columns(cls: object) -> list[Column]:
    """Read resolved annotations in field order, honouring per-key requiredness."""
    if not typing.is_typeddict(cls):
        msg = "expected a TypedDict class"
        raise ValueError(msg)
    try:
        fields = typing.get_type_hints(cls, include_extras=True)
        result = []
        for name, field in fields.items():
            origin = typing.get_origin(field)
            if origin in (NotRequired, Required):
                required = origin is Required
                (annotation,) = typing.get_args(field)
            else:
                required = name in vars(cls)["__required_keys__"]
                annotation = field
            result.append((name, _column_kind(annotation, required=required), required))
    except Exception as error:
        msg = f"invalid TypedDict annotation: {error}"
        raise ValueError(msg) from error
    return result


def tenant_levels(cls: object) -> list[str] | None:
    """A scope is tenant-free or a TypedDict whose fields are required strings."""
    if cls is None:
        return None
    levels = columns(cls)
    if any(kind != "text" or not required for _, kind, required in levels):
        msg = "every tenant level must be a required str"
        raise ValueError(msg)
    return [name for name, _, _ in levels]
