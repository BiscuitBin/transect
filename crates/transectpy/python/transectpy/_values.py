# Copyright 2026 Steven Cutting
"""Translate only host-native values the declared column can represent."""

from __future__ import annotations

import json
import math
from datetime import UTC, datetime, timedelta
from typing import NamedTuple, TypeAlias, TypeGuard, TypeVar, cast

from ._bridge import _json_float_size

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


class _Part(NamedTuple):
    value: object
    height: int = 0


class _Json:
    """Validate the host graph, keeping shared children shared in the normalized value."""

    def __init__(self) -> None:
        self.active: set[int] = set()
        self.memo: dict[int, tuple[object, _Part]] = {}

    @staticmethod
    def _scalar(value: object) -> _Part:
        if value is None or type(value) is bool:
            return _Part(value)
        if _actual(value, int):
            return _Part(_integer(value))
        if _actual(value, float):
            real = float.__float__(value)
            if math.isfinite(real):
                return _Part(real)
        msg = "value cannot be represented in JSON"
        raise ValueError(msg)

    def part(self, value: object) -> _Part:
        """Return each distinct string or container once and check depth at every reference."""
        if not (_actual(value, str) or _actual(value, list) or _actual(value, dict)):
            return self._scalar(value)
        marker = id(value)
        cached = self.memo.get(marker)
        if cached is not None:
            self._check_depth(cached[1].height)
            return cached[1]
        if _actual(value, str):
            text = str.__str__(value)
            for start in range(0, len(text), 4096):
                text[
                    start : start + 4096
                ].encode()  # Reject surrogates anywhere, even past the limit.
            result = _Part(text)
        else:
            self._check_depth(1)
            if marker in self.active:
                msg = "circular JSON"
                raise ValueError(msg)
            self.active.add(marker)
            result = self._container(cast("list[object] | dict[object, object]", value))
            self.active.remove(marker)
        self.memo[marker] = (value, result)
        return result

    def _check_depth(self, height: int) -> None:
        if len(self.active) + height > _MAX_JSON_DEPTH:
            msg = "JSON nesting deeper than 128"
            raise ValueError(msg)

    def _container(self, value: list[object] | dict[object, object]) -> _Part:
        height = 1
        if _actual(value, list):
            items: list[object] = []
            for item in list.__iter__(value):
                part = self.part(item)
                height = max(height, part.height + 1)
                items.append(part.value)
            return _Part(items, height)
        fields: dict[object, object] = {}
        for key, item in dict.items(cast("dict[object, object]", value)):
            if not _actual(key, str):
                msg = "JSON object key must be UTF-8 text"
                raise ValueError(msg)
            name = self.part(key)
            part = self.part(item)
            height = max(height, part.height + 1)
            fields[name.value] = part.value
        return _Part(fields, height)


class _OversizeError(Exception):
    """The known-valid value already exceeds the byte budget."""


class _JsonSize:
    """Measure only normalized entries, stopping at the first byte past the budget."""

    def __init__(self, limit: int) -> None:
        self.remaining = limit
        self.memo: dict[int, int] = {}

    def _charge(self, size: int) -> None:
        self.remaining -= size
        if self.remaining < 0:
            raise _OversizeError

    def measure(self, value: object) -> None:
        """Reuse the expanded size at each reference without expanding the object."""
        if isinstance(value, (str, dict, list)):
            marker = id(value)
            if marker in self.memo:
                self._charge(self.memo[marker])
                return
            before = self.remaining
            self._measure_part(value)
            self.memo[marker] = before - self.remaining
        elif isinstance(value, float):
            self._charge(_json_float_size(repr(value)))
        else:
            # None, False, True and integers have equal repr and compact JSON lengths.
            self._charge(len(repr(value)))

    def _measure_part(self, value: str | list[object] | dict[object, object]) -> None:
        if isinstance(value, str):
            self._charge(2 + len(value))  # Quotes and at least one byte per character.
            for start in range(0, len(value), 4096):
                chunk = value[start : start + 4096]
                quoted = json.dumps(chunk, ensure_ascii=False).encode()
                self._charge(len(quoted) - 2 - len(chunk))
            return
        self._charge(2 + max(0, len(value) - 1))  # Brackets or braces, plus commas.
        if isinstance(value, dict):
            self._charge(len(value))  # Colons.
            for key, item in value.items():
                self.measure(key)
                self.measure(item)
        else:
            for item in value:
                self.measure(item)


def _json(value: object, limit: int) -> str | None:
    normalized = _Json().part(value).value
    try:
        _JsonSize(limit).measure(normalized)
    except _OversizeError:
        # Host None omits the column. A retained None marks oversized, valid JSON.
        return None
    return json.dumps(normalized, ensure_ascii=False, allow_nan=False, separators=(",", ":"))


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


def _value(kind: str, value: object, limit: int) -> object:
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
            value = _json(value, limit)
        case _:
            return _INVALID
    return value


def row(kinds: dict[str, str], supplied: object, limit: int) -> dict[str, object] | None:
    """Translate one value dictionary; a malformed argument reaches the core as invalid."""
    if not _actual(supplied, dict):
        return None
    translated = {}
    try:
        for key, value in dict.items(supplied):
            if not _actual(key, str) or (name := str.__str__(key)) not in kinds:
                return None
            if value is not None:
                translated[name] = _value(kinds[name], value, limit)
                if translated[name] is _INVALID:
                    return None
    except (ValueError, RuntimeError, MemoryError):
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
