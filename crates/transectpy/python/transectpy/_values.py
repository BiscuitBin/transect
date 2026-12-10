# Copyright 2026 Steven Cutting
"""Translate only host-native values the declared column can represent."""

from __future__ import annotations

import json
import math
from datetime import UTC, datetime, timedelta
from typing import TypeAlias, TypeGuard, TypeVar

_T = TypeVar("_T")
_INVALID = object()
_EPOCH = datetime(1970, 1, 1, tzinfo=UTC)
_MICROSECOND = timedelta(microseconds=1)
_MAX_JSON_DEPTH = 128
Tenant: TypeAlias = dict[str, str | bool | None] | bool | None


def _actual(value: object, kind: type[_T]) -> TypeGuard[_T]:
    # isinstance can consult an unrelated proxy's __class__ property. Use
    # the real Python type and its bases so a write never runs that hook.
    return issubclass(type(value), kind)


def _text(value: object) -> TypeGuard[str]:
    if not _actual(value, str):
        return False
    try:
        str.encode(value, "utf-8")
    except UnicodeEncodeError:
        return False
    return True


def _integer(value: int) -> int:
    number = int.__int__(value)
    if not -(2**63) <= number < 2**63:
        msg = "integer outside signed 64-bit range"
        raise ValueError(msg)
    return number


def _json_value(value: object, ancestors: set[int]) -> object:
    if value is None or type(value) is bool:
        return value
    if _actual(value, float):
        return float.__float__(value)
    if _text(value):
        return str.__str__(value)
    if _actual(value, int):
        return _integer(value)

    marker = id(value)
    if marker in ancestors or len(ancestors) >= _MAX_JSON_DEPTH:
        msg = "circular JSON or nesting deeper than 128"
        raise ValueError(msg)
    ancestors.add(marker)
    if _actual(value, list):
        result: object = [_json_value(item, ancestors) for item in list.__iter__(value)]
    elif _actual(value, dict):
        result = {_json_key(key): _json_value(item, ancestors) for key, item in dict.items(value)}
    else:
        msg = "value cannot be represented in JSON"
        raise ValueError(msg)
    ancestors.remove(marker)
    return result


def _json_key(value: object) -> str:
    if _text(value):
        return str.__str__(value)
    msg = "JSON object key must be UTF-8 text"
    raise ValueError(msg)


def _timestamp(value: datetime) -> object:
    try:
        offset = value.utcoffset()
        if offset is None:
            return _INVALID
        # Work in timedeltas; the UTC instant can lie outside Python's date range.
        local = datetime.combine(datetime.date(value), datetime.time(value), UTC)
        delta = local - _EPOCH - offset
        return delta // _MICROSECOND
    except Exception as error:
        # A user-defined tzinfo may raise any ordinary Python exception.
        msg = "invalid UTC offset"
        raise ValueError(msg) from error


def _value(kind: str, value: object) -> object:
    match kind:
        case "boolean" if _actual(value, bool):
            return value
        case "integer" if _actual(value, int) and not _actual(value, bool):
            value = _integer(value)
        case "float" if _actual(value, float) and math.isfinite(value):
            value = float.__float__(value)
        case "timestamp" if _actual(value, datetime):
            value = _timestamp(value)
        case "text" if _text(value):
            return str.__str__(value)
        case "bytes" if _actual(value, bytes):
            return bytes.__bytes__(value)
        case "json":
            value = json.dumps(
                _json_value(value, set()),
                ensure_ascii=False,
                allow_nan=False,
                separators=(",", ":"),
            )
        case _:
            return _INVALID
    return value


def row(kinds: dict[str, str], supplied: object) -> dict[str, object] | None:
    """Translate one value dictionary; a malformed argument reaches the core as invalid."""
    if not _actual(supplied, dict):
        return None
    translated = {}
    try:
        for key, value in dict.items(supplied):
            if not _actual(key, str) or (name := str.__str__(key)) not in kinds:
                return None
            if value is not None:
                translated[name] = _value(kinds[name], value)
                if translated[name] is _INVALID:
                    return None
    except (ValueError, RuntimeError):
        return None
    return translated


def tenant(supplied: object) -> Tenant:
    """Keep invalid shapes and individual invalid levels distinct for rule K7."""
    if supplied is None:
        return None
    if not _actual(supplied, dict):
        return False
    levels: dict[str, str | bool | None] = {}
    try:
        for name, value in dict.items(supplied):
            if not _text(name):
                return False
            if value is None:
                levels[str.__str__(name)] = None
            else:
                levels[str.__str__(name)] = str.__str__(value) if _text(value) else False
    except RuntimeError:
        # The caller mutated the path during iteration.
        return False
    return levels
