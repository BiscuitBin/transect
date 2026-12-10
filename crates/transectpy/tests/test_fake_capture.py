# Copyright 2026 Steven Cutting
"""Fake receipts preserve the dictionary supplied for the exact attempted write."""

from __future__ import annotations

import threading
from concurrent.futures import ThreadPoolExecutor
from typing import Never, TypedDict, cast

import transectpy


class Key(TypedDict):
    """A keyed table slot."""

    number: int


class Reading(TypedDict):
    """A value whose column will receive an invalid Python type."""

    count: int


class NoCallbacks(dict[object, object]):
    """A dict subclass whose mapping methods belong to the application."""

    def __iter__(self) -> Never:
        """Forbid calling the application iterator to archive a rejected write."""
        msg = "fake capture called the application's __iter__"
        raise RuntimeError(msg)

    def keys(self) -> Never:
        """Forbid delegating dictionary copy to the subclass."""
        msg = "fake capture called the application's keys"
        raise RuntimeError(msg)

    def __getitem__(self, key: object) -> Never:
        """Forbid looking up a value via a host callback."""
        raise RuntimeError(key)


def test_fake_records_malformed_dict_subclasses_without_mapping_callbacks() -> None:
    """Malformed keys and values get a shallow snapshot without consulting the subclass."""
    conf = transectpy.Confluence()
    table = conf.keyed_state(Key, Reading, namespace="test", name="rows", tenant=None)
    key, value = NoCallbacks(number="bad"), NoCallbacks(count="also bad")
    fake = transectpy.Fake()
    with conf.establish(fake), conf.get_client() as client:
        client.write(table, cast("Key", key), cast("Reading", value))
        dict.clear(key)
        dict.clear(value)
        record = fake.records[0]
        assert record["outcome"] == "rejected_invalid"
        assert record["key"] == {"number": "bad"}
        assert record["values"] == {"count": "also bad"}
        record["values"].clear()
    assert fake.records[0]["values"] == {"count": "also bad"}


def test_fake_receipts_match_table_and_attempt_during_concurrent_writes() -> None:
    """Interleaved native and malformed keys keep their table, arguments and outcome together."""
    conf = transectpy.Confluence()
    reporter = transectpy.Fake()
    workers, rounds = 4, 10
    together = threading.Barrier(workers + 1)
    tables = [
        conf.keyed_state(Key, Reading, namespace="apps", name=f"source_{i}", tenant=None)
        for i in range(workers)
    ]

    def write(source: int) -> None:
        with conf.get_client() as client:
            for sequence in range(rounds):
                together.wait(timeout=3)
                key = Key(number=sequence)
                client.write(tables[source], key, Reading(count=source))
                bad = {"count": f"source_{source}/{sequence}"}
                client.write(tables[source], key, cast("Reading", bad))
                together.wait(timeout=3)

    snapshots = []
    with conf.establish(reporter), ThreadPoolExecutor(max_workers=workers) as pool:
        pending = [pool.submit(write, i) for i in range(workers)]
        for _ in range(rounds):
            together.wait(timeout=3)
            snapshots.append(reporter.records)
            together.wait(timeout=3)
        for result in pending:
            result.result(timeout=3)
    snapshots.append(reporter.records)
    assert len(snapshots[-1]) == 2 * workers * rounds
    for records in snapshots:
        for record in records:
            assert record["key"] is not None
            seq = record["key"]["number"]
            name = record["table"]
            assert name is not None
            assert record["outcome"] in ("accepted", "rejected_invalid")
            expected = (
                int(name.removeprefix("source_"))
                if record["outcome"] == "accepted"
                else f"{name}/{seq}"
            )
            assert record["values"] == {"count": expected}


class MutableHash:
    """A malformed column name may become unhashable after insertion."""

    def __init__(self) -> None:
        """Start as a usable dictionary key."""
        self.usable = True

    def __hash__(self) -> int:
        """Raise the application's exception after insertion."""
        if not self.usable:
            msg = "no current hash"
            raise LookupError(msg)
        return 123


def test_invalid_unhashable_now_key_still_records_the_write() -> None:
    """A name that cannot be inserted in a fresh dict still yields a counted fake record."""
    name = MutableHash()
    raw = NoCallbacks({name: "argument"})
    name.usable = False
    conf = transectpy.Confluence()
    table = conf.time_series(Reading, namespace="test", name="rows", tenant=None)
    fake = transectpy.Fake()
    with conf.establish(fake), conf.get_client() as client:
        client.write(table, cast("Reading", raw))
    record = fake.records[0]
    assert record["outcome"] == "rejected_invalid"
    assert record["values"] is not None
    assert list(dict.items(record["values"])) == [(name, "argument")]


class WaitingKey:
    """A malformed key whose hash calls into host code."""

    def __init__(self) -> None:
        """Coordinate two independent attempts to write malformed rows."""
        self.begin = threading.Event()
        self.done = threading.Event()
        self.armed = False
        self.timed_out = False

    def __hash__(self) -> int:
        """Once armed, wait for another host thread to complete a write."""
        if self.armed:
            self.begin.set()
            self.timed_out = not self.done.wait(timeout=2)
        return 7


def test_copying_host_keys_allows_other_writes_to_complete() -> None:
    """Fake capture releases its receipt lock before copying a malformed dict subclass."""
    key = WaitingKey()
    raw = NoCallbacks({key: 1})
    key.armed = True
    conf = transectpy.Confluence()
    table = conf.time_series(Reading, namespace="test", name="rows", tenant=None)
    fake = transectpy.Fake()

    def other_write() -> None:
        assert key.begin.wait(timeout=2)
        with conf.get_client() as other:
            other.write(table, cast("Reading", {"wrong": 2}))
        key.done.set()

    with conf.establish(fake), ThreadPoolExecutor(max_workers=1) as pool:
        pending = pool.submit(other_write)
        with conf.get_client() as client:
            client.write(table, cast("Reading", raw))
        pending.result(timeout=3)
    assert not key.timed_out
    assert [record["outcome"] for record in fake.records] == ["rejected_invalid"] * 2
