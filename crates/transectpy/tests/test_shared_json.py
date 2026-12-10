# Copyright 2026 Steven Cutting
"""A shared JSON graph is measured without expanding it past the row budget."""

from __future__ import annotations

import math
import subprocess
import sys
from time import monotonic
from typing import TypedDict, cast

import pytest
from transectpy import ClientClosedError, Config, Confluence, Fake, Json


class Payload(TypedDict):
    """A required JSON payload."""

    data: Json


class Event(Payload):
    """A required scalar beside the payload."""

    count: int


class Key(TypedDict):
    """One slot identifier."""

    number: int


class Scope(TypedDict):
    """One required tenant level."""

    customer: str


def _nested(value: Json, levels: int) -> Json:
    for _ in range(levels):
        value = [value]
    return value


def _large_shared_writes() -> None:
    value: Json = [0]
    for _ in range(40):
        value = [value, value]
    conf = Confluence()
    events = conf.time_series(Event, name="events", namespace="app", tenant=None)
    scoped = conf.time_series(Event, name="scoped", namespace="app", tenant=Scope)
    keyed = conf.keyed_state(Key, Event, name="slots", namespace="app", tenant=None)
    fake = Fake()
    start = monotonic()
    with conf.establish(fake):
        with conf.get_client() as client:
            client.write(events, Event(data=value, count=1))
            client.write(events, Event(data=[value, math.nan], count=1))
            client.write(events, cast("Event", {"data": value}))
            client.write(keyed, cast("Key", {}), Event(data=value, count=1))
            client.write(scoped, Event(data=value, count=1), tenant={"customer": 4})
            text = "é" * (128 * 1024)
            client.write(events, Event(data=[text] * 10_000, count=1))
        with pytest.raises(ClientClosedError):
            client.write(events, Event(data=value, count=1))
    records = fake.records
    assert [r["outcome"] for r in records] == [
        "rejected_oversize",
        "rejected_invalid",
        "rejected_invalid",
        "rejected_invalid",
        "rejected_invalid",
        "rejected_oversize",
        "discarded_client_closed",
    ]
    assert records[0]["values"] is not None
    assert records[0]["values"]["data"] is value
    assert monotonic() - start < 1


def test_shared_json_is_validated_once_before_oversize() -> None:
    """Bound the regression even if an implementation expands the trillion leaves."""
    subprocess.run([sys.executable, __file__], check=True, timeout=5)  # noqa: S603 -- runs this test module.


def test_cached_shared_json_checks_the_depth_of_each_path() -> None:
    """A cached subtree can exceed depth 128 only on its second occurrence."""
    conf = Confluence()
    table = conf.time_series(Event, name="events", namespace="app", tenant=None)
    fake = Fake()
    deep = _nested(0, 100)
    with conf.establish(fake), conf.get_client() as client:
        client.write(table, Event(data=[deep, _nested(deep, 27)], count=1))
        client.write(table, Event(data=[deep, _nested(deep, 28)], count=1))
    assert [r["outcome"] for r in fake.records] == ["accepted", "rejected_invalid"]


def test_shared_json_measures_canonical_float_and_string_bytes() -> None:
    """Charge the exact compact text that reaches DuckDB, including escaped text."""
    subtree: Json = {"é": [1e-7, "\0", None]}
    data: Json = [subtree, subtree]
    # Rust renders the exponent as e-7; Python's json.dumps renders it as e-07.
    size = len('[{"é":[1e-7,"\\u0000",null]},{"é":[1e-7,"\\u0000",null]}]'.encode())
    for budget, expected in [(size, "accepted"), (size - 1, "rejected_oversize")]:
        conf = Confluence(Config(max_row_size=budget))
        table = conf.time_series(Payload, name="events", namespace="app", tenant=None)
        fake = Fake()
        with conf.establish(fake), conf.get_client() as client:
            client.write(table, Payload(data=data))
        assert fake.records[0]["outcome"] == expected
        assert fake.records[0]["values"] == {"data": data}


class DistinctKey(str):
    """A key that compares by identity inside the host's dictionary."""

    __slots__ = ()
    __hash__ = object.__hash__

    def __eq__(self, other: object) -> bool:
        """Let a dictionary contain keys with the same underlying Unicode text."""
        return self is other


def test_json_sizes_normalized_keys_and_validates_shadowed_values() -> None:
    """Both inputs must fit JSON, while only the final value occupies stored bytes."""
    first, last = DistinctKey("a"), DistinctKey("a")
    conf = Confluence(Config(max_row_size=len('{"a":0}')))
    table = conf.time_series(Payload, name="events", namespace="app", tenant=None)
    fake = Fake()
    with conf.establish(fake), conf.get_client() as client:
        client.write(table, Payload(data={first: "x" * 64, last: 0}))
        client.write(table, Payload(data={first: math.nan, last: 0}))
    assert [r["outcome"] for r in fake.records] == ["accepted", "rejected_invalid"]
    assert fake.records[0]["values"] == {"data": {"a": 0}}


if __name__ == "__main__":
    _large_shared_writes()
