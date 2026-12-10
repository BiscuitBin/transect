# Copyright 2026 Steven Cutting
"""A Python value fits without coercion, or its whole write is rejected."""

from __future__ import annotations

import math
from datetime import UTC, date, datetime, timedelta, tzinfo
from enum import IntEnum, StrEnum
from typing import Never, NotRequired, TypedDict, cast
from zoneinfo import ZoneInfo

import pytest
import transectpy


class Fields(TypedDict):
    """Represent every Python column type with an optional column."""

    boolean: NotRequired[bool]
    integer: NotRequired[int]
    floating: NotRequired[float]
    text: NotRequired[str | None]
    blob: NotRequired[bytes]
    stamp: NotRequired[datetime]
    payload: NotRequired[transectpy.Json]


class Number(IntEnum):
    """Integer subclasses are still signed integers."""

    ITEM = 17


class Text(StrEnum):
    """A text subclass with a non-ASCII representation."""

    ITEM = "é\x00"


class Blob(bytes):
    """A bytes subclass fits a bytes column."""


class RowDict(dict[str, object]):
    """Subclasses of dict are rows too."""


class OffsetZone(tzinfo):
    """A test double that supplies only an offset."""

    def dst(self, dt: datetime | None) -> None:
        """Provide no daylight-saving adjustment."""
        del dt

    def tzname(self, dt: datetime | None) -> None:
        """Provide no name."""
        del dt


class BrokenZone(OffsetZone):
    """A tzinfo can raise an application-specific error."""

    def utcoffset(self, dt: datetime | None) -> timedelta:
        """Raise when asked for an offset."""
        del dt
        msg = "offset unavailable"
        raise LookupError(msg)


class NoZone(OffsetZone):
    """A tzinfo object alone does not guarantee awareness."""

    def utcoffset(self, dt: datetime | None) -> None:
        """Decline to provide an offset."""
        del dt


def write_one(row: object) -> transectpy.RecordedWrite:
    """Write one runtime argument through the public facade."""
    owner = transectpy.Confluence()
    table = owner.time_series(Fields, name="events", namespace="test", tenant=None)
    fake = transectpy.Fake()
    with owner.establish(fake), owner.get_client() as client:
        client.write(table, cast("Fields", row))
    return fake.records[0]


@pytest.mark.parametrize(
    "bad",
    [
        [],
        {4: None},
        {"unknown": None},
        {"boolean": 0},
        {"boolean": 1},
        {"integer": True},
        {"integer": 2**63},
        {"integer": -(2**63) - 1},
        {"integer": 3.0},
        {"floating": 2},
        {"floating": False},
        {"floating": math.inf},
        {"floating": -math.inf},
        {"floating": math.nan},
        {"text": b"abc"},
        {"text": "\udfff"},
        {"text": "\ud800\udfff"},
        {"blob": bytearray(b"abc")},
        {"blob": memoryview(b"abc")},
        {"blob": "abc"},
        {"stamp": datetime(1970, 1, 1, tzinfo=UTC).replace(tzinfo=None)},
        {"stamp": datetime(1970, 1, 1, tzinfo=BrokenZone())},
        {"stamp": datetime(1970, 1, 1, tzinfo=NoZone())},
        {"stamp": date(1970, 1, 1)},
        {"stamp": 0},
        {"stamp": 0.0},
        {"stamp": "1970-01-01"},
    ],
)
def test_refuse_invalid_row(bad: object) -> None:
    """Invalid Python types and values reject the row without raising."""
    assert write_one(bad)["outcome"] == "rejected_invalid"


def test_python_values_preserve_bytes_bits_and_bounds() -> None:
    """Signed endpoints, subclasses, U+0000 and negative zero all fit."""
    valid = RowDict(
        boolean=True,
        integer=Number.ITEM,
        text=Text.ITEM,
        blob=Blob(b"\x00\xff"),
        floating=-0.0,
        stamp=datetime(1969, 12, 31, 23, 59, 59, 999999, tzinfo=UTC),
    )
    record = write_one(valid)
    assert record["outcome"] == "accepted"
    values = record["values"]
    assert values is not None
    assert values["boolean"] is True
    assert values["integer"] == Number.ITEM
    assert values["text"] == "é\x00"
    assert values["blob"] == b"\x00\xff"
    assert math.copysign(1.0, cast("float", values["floating"])) == -1.0
    assert values["stamp"] == -1
    for endpoint in (-(2**63), 2**63 - 1):
        assert write_one({"integer": endpoint})["values"] == {"integer": endpoint}
    assert write_one({"boolean": False})["values"] == {"boolean": False}


def test_timestamps_use_the_utc_instant_with_fold() -> None:
    """Ambiguous and skipped local times honour the offset the timezone selected."""
    zone = ZoneInfo("America/Los_Angeles")
    for local in (
        datetime(2020, 11, 1, 1, 30, tzinfo=zone),
        datetime(2020, 11, 1, 1, 30, tzinfo=zone, fold=1),
        datetime(2020, 3, 8, 2, 30, tzinfo=zone),
    ):
        delta = local.astimezone(UTC) - datetime(1970, 1, 1, tzinfo=UTC)
        micros = delta // timedelta(microseconds=1)
        assert write_one({"stamp": local})["values"] == {"stamp": micros}


@pytest.mark.parametrize(
    "bad",
    [
        (),
        {1},
        b"",
        datetime(1970, 1, 1, tzinfo=UTC),
        {1: "bad key"},
        {"\ud800": 1},
        ["\udfff"],
        [2**63],
        -(2**63) - 1,
        math.inf,
        -math.inf,
        math.nan,
        object(),
    ],
)
def test_json_refuses_non_json_shapes_and_values(bad: object) -> None:
    """Only JSON-shaped Python values with valid text and exact numbers fit."""
    assert write_one({"payload": bad})["outcome"] == "rejected_invalid"


def test_json_depth_cycles_and_shared_children() -> None:
    """Depth counts containers and sharing a child does not constitute a cycle."""
    cycle: list[object] = []
    cycle.append(cycle)
    assert write_one({"payload": cycle})["outcome"] == "rejected_invalid"
    nested: object = []
    for _ in range(127):
        nested = [nested]
    assert write_one({"payload": nested})["outcome"] == "accepted"
    assert write_one({"payload": [nested]})["outcome"] == "rejected_invalid"
    shared = {Text.ITEM: [Number.ITEM, None, True, 0.5, -(2**63), 2**63 - 1]}
    assert write_one({"payload": [shared, shared]})["values"] == {"payload": [shared, shared]}
    assert write_one({"payload": "hello"})["values"] == {"payload": "hello"}


def test_optional_none_omits_even_a_json_column() -> None:
    """Top-level None and an omitted optional value have the same stored shape."""
    assert write_one({"text": None, "payload": None})["values"] == write_one({})["values"]


class MisleadingType:
    """An application's proxy can claim to have an unrelated type."""

    def __getattribute__(self, name: str) -> object:
        """Raise if an application accidentally asks the proxy to participate."""
        if name == "__class__":
            msg = "type inspection reached the proxy"
            raise RuntimeError(msg)
        return object.__getattribute__(self, name)


class CustomItems(dict[str, object]):
    """Runtime accepts the entries of dict subclasses."""

    def items(self) -> Never:
        """Reading entries must not call an overridden Python method."""
        msg = "application dict overrides items"
        raise RuntimeError(msg)


def test_type_checks_use_actual_python_types() -> None:
    """A misfit object cannot raise from a write or impersonate a supported value."""
    proxy = MisleadingType()
    assert write_one(proxy)["outcome"] == "rejected_invalid"
    assert write_one({"text": proxy})["outcome"] == "rejected_invalid"
    assert write_one({"payload": [proxy]})["outcome"] == "rejected_invalid"
    assert write_one(CustomItems(text="ok"))["values"] == {"text": "ok"}


class HostDateTime(datetime):
    """Application timestamps can give subtraction unrelated application semantics."""

    def __sub__(self, _other: object) -> Never:
        """Reject arithmetic dispatched through the host subclass."""
        msg = "host arithmetic called"
        raise TypeError(msg)


def test_datetime_subclass_uses_the_stored_utc_instant() -> None:
    """A datetime subclass with an offset contributes its actual microseconds."""
    stamp = HostDateTime(1970, 1, 1, microsecond=17, tzinfo=UTC)
    assert write_one({"stamp": stamp})["values"] == {"stamp": 17}
