# Copyright 2026 Steven Cutting
"""Surface HandOver: what a push carries, and its three kinds of answer."""

import os
import socket
import struct
from datetime import UTC, datetime, timedelta, timezone
from enum import IntEnum, StrEnum
from functools import partial
from pathlib import Path
from typing import TypedDict

from duckdb_files import closed_files
from duckdb_files import rows as rows_of
from receiver import Receiver
from support import PATIENT, Event, Setting, SettingKey, online, run_of, stored, until
from transectpy import Component, Config, Confluence, Json, Producer, Production, Table

PARENT_RUN = "0192f3a0-9100-7a00-8001-2b4c6d8e0f10"


def final(root: Path, receiver: Receiver) -> Production:
    """Give a reporter that names its producer in full."""
    return Production(
        root=root,
        endpoint=receiver.endpoint,
        producer=Producer("billing", process="ingest", parent_run_id=PARENT_RUN),
    )


def quick() -> tuple[Confluence, Table[Event, None]]:
    """Give a confluence whose files close 200 ms after their first row.

    So a push starts while the run is established. Its retry waits are small, so a failed
    push is tried again within 50 ms.
    """
    confluence = Confluence(
        Config(
            shutdown_timeout=timedelta(seconds=30),
            file_max_age=timedelta(milliseconds=200),
            retry_initial_wait=timedelta(milliseconds=10),
            retry_max_wait=timedelta(milliseconds=50),
        )
    )
    return confluence, confluence.time_series(Event, namespace="app", name="plain", tenant=None)


def test_a_push_names_its_run_file_producer_and_definitions(
    confluence: Confluence, root: Path, receiver: Receiver
) -> None:
    """WholeFilePush; ValuesPerDeclaredColumn."""
    table = confluence.time_series(
        Event,
        namespace="app",
        name="plain",
        tenant=None,
        component=Component("acme_http", version="2.3.1"),
    )
    with confluence.establish(final(root, receiver)) as run, confluence.get_client() as client:
        client.write(table, {"name": "n", "size": 1})
    (push,) = receiver.pushes()
    assert (push.run_id, push.file_number) == (run.id, 1)
    (producer,) = receiver.producers()
    assert producer == {
        "run_id": run.id,
        "service": "billing",
        "host": socket.gethostname(),
        "process": "ingest",
        "pid": os.getpid(),
        "parent_run_id": PARENT_RUN,
    }
    assert receiver.definitions()["app", "plain"]["component"] == {
        "name": "acme_http",
        "version": "2.3.1",
    }


def test_a_receiver_that_is_down_and_comes_back_gets_every_row(
    root: Path, receiver: Receiver
) -> None:
    """FailPush, EndPushWait (done-check case 4, first part)."""
    rows = 100
    confluence, plain = quick()
    receiver.go_down()
    with confluence.establish(online(root, receiver)):
        with confluence.get_client() as client:
            for size in range(rows):
                client.write(plain, {"name": "n", "size": size})
        until(lambda: (run_of(confluence).push_failures or 0) > 0)
        assert run_of(confluence).push_status == "failing"
        receiver.come_back()
        until(lambda: run_of(confluence).confirmed_position == rows)
        assert run_of(confluence).push_status == "ok"
    assert len(receiver.rows("app", "plain")) == rows


def test_a_refused_file_is_deleted_and_its_rows_counted_as_lost(
    confluence: Confluence, plain: Table[Event, None], root: Path, receiver: Receiver
) -> None:
    """RefuseFile, LoseStoredRow: only a 422 that names the run and file is a refusal."""
    receiver.refuse_next("not wanted")
    with confluence.establish(final(root, receiver)), confluence.get_client() as client:
        client.write(plain, {"name": "n", "size": 1})
    table = run_of(confluence).tables["app", "plain"]
    assert (table.stored, table.lost_after_store, table.purged) == (1, 1, 0)
    assert receiver.rows("app", "plain") == []
    assert closed_files(root) == []


def test_any_other_answer_keeps_the_file_and_tries_again(root: Path, receiver: Receiver) -> None:
    """ThreeOutcomes: every answer but a confirmation or a refusal is an ordinary failure."""
    confluence, plain = quick()
    failures = [500, 404, 302, 411, 413, 415, 422]
    for status in failures:
        receiver.fail_next(status)
    with confluence.establish(online(root, receiver)):
        with confluence.get_client() as client:
            client.write(plain, {"name": "n", "size": 1})
        until(lambda: run_of(confluence).confirmed_position == 1, timeout=30)
    assert [p.status for p in receiver.pushes()] == [*failures, 201]
    assert len(receiver.rows("app", "plain")) == 1
    assert run_of(confluence).push_failures == len(failures)


def test_a_lost_confirmation_is_repeated_and_recognised(root: Path, receiver: Receiver) -> None:
    """AtLeastOnce: the repeat sends the same bytes, and is stored once (done-check case 4)."""
    confluence, plain = quick()
    receiver.lose_next_confirmation()
    with confluence.establish(online(root, receiver)):
        with confluence.get_client() as client:
            client.write(plain, {"name": "n", "size": 1})
        until(lambda: run_of(confluence).confirmed_position == 1, timeout=30)
    first, repeat = receiver.pushes()
    assert (first.status, repeat.status) == (201, 200)
    assert first.sha256 == repeat.sha256
    assert len(receiver.rows("app", "plain")) == 1


def test_the_totals_add_up(root: Path, receiver: Receiver) -> None:
    """The done check compares totals for each table of each run: written = received + counted lost.

    The shutdown limit is the done check's 20 seconds, so the final push ends before it. A row
    stored and not yet pushed at the limit would be neither received nor counted.
    """
    writes = 20_000
    confluence = Confluence(Config(shutdown_timeout=timedelta(seconds=20)))
    plain = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.establish(final(root, receiver)), confluence.get_client() as client:
        for size in range(writes):
            client.write(plain, {"name": "n", "size": size})
    table = run_of(confluence).tables["app", "plain"]
    refused = (
        table.rejected_queue_full
        + table.rejected_invalid
        + table.rejected_oversize
        + table.discarded_writer_stopped
    )
    lost = table.lost_store_failed + table.lost_shutdown + table.lost_after_store
    assert table.accepted + refused == writes
    assert table.lost_shutdown == 0
    assert len(receiver.rows("app", "plain")) == table.accepted - lost


class Sample(TypedDict):
    """The columns whose values a file could change."""

    moment: datetime
    measure: float
    label: str
    blob: bytes
    doc: Json


def test_values_at_their_edges_arrive_as_written(
    confluence: Confluence, root: Path, receiver: Receiver
) -> None:
    """Decision 0013, "What the build must check first", through the duckdb package.

    An aware datetime can name an instant just outside the years that Python holds in UTC.
    """
    table = confluence.time_series(Sample, namespace="select", name="group", tenant=None)
    instants = {
        datetime.min.replace(tzinfo=timezone(timedelta(hours=1))): -62_135_600_400_000_000,
        datetime(1970, 1, 1, microsecond=1, tzinfo=UTC): 1,
        datetime.max.replace(tzinfo=timezone(-timedelta(hours=1))): 253_402_304_399_999_999,
    }
    with confluence.establish(final(root, receiver)), confluence.get_client() as client:
        for moment in instants:
            client.write(
                table,
                {
                    "moment": moment,
                    "measure": -0.0,
                    "label": "a\0\u03b2",
                    "blob": b"\0\xff",
                    "doc": {"b": [1, 1.0, None], "a": "\0\u03b2"},
                },
            )
    (file,) = receiver.files()
    rows = rows_of(file, "select", "group", "epoch_us(moment) AS moment, measure, label, blob, doc")
    assert sorted(int(str(row["moment"])) for row in rows) == sorted(instants.values())
    for row in rows:
        assert struct.pack(">d", row["measure"]) == struct.pack(">d", -0.0)
        assert (row["label"], row["blob"]) == ("a\0\u03b2", b"\0\xff")
        assert row["doc"] == '{"a":"\\u0000\u03b2","b":[1,1.0,null]}'


class Word(StrEnum):
    """Text of a type of its own."""

    ONE = "one"


class Number(IntEnum):
    """An integer of a type of its own."""

    TWO = 2


# The golden texts of json values, from a host's own values to the file. Stored values hold
# them: a change here is a decision, not a repair.
JSON_TEXTS: list[tuple[Json, str]] = [
    ({"b": {"d": 1, "c": 2}, "a": [{}, [], ""]}, '{"a":[{},[],""],"b":{"c":2,"d":1}}'),
    # By their UTF-8 bytes, which is not the order of UTF-16.
    ({"\U0001f600": 1, "\ue000": 2, "z": 3, "Z": 4}, '{"Z":4,"z":3,"\ue000":2,"\U0001f600":1}'),
    ([True, False, None, 0, -(2**63), 2**63 - 1], f"[true,false,null,0,{-(2**63)},{2**63 - 1}]"),
    ([0.0, -0.0, 1.0, 0.1, 1e15, 1e16, 1e21], "[0.0,-0.0,1.0,0.1,1000000000000000.0,1e+16,1e+21]"),
    ([1e-4, 1e-5, 2.5e-7, 5e-324], "[0.0001,0.00001,2.5e-7,5e-324]"),
    (85826394969431.125, "85826394969431.12"),
    ('"\\/\b\f\n\r\t\0\x1f\x7f\u2028', '"\\"\\\\/\\b\\f\\n\\r\\t\\u0000\\u001f\x7f\u2028"'),
    ({Word.ONE: Number.TWO, "a": Word.ONE}, '{"a":"one","one":2}'),
]


class Noted(TypedDict):
    """A json value, and which one it is."""

    n: int
    doc: Json


def test_a_json_value_has_one_exact_text(
    confluence: Confluence, root: Path, receiver: Receiver
) -> None:
    """size_of, json: the compact text with sorted keys, which is the text that is stored."""
    table = confluence.time_series(Noted, namespace="app", name="noted", tenant=None)
    with confluence.establish(final(root, receiver)), confluence.get_client() as client:
        for n, (doc, _) in enumerate(JSON_TEXTS):
            client.write(table, {"n": n, "doc": doc})
    texts = {row["n"]: row["doc"] for row in receiver.rows("app", "noted")}
    assert texts == {n: text for n, (_, text) in enumerate(JSON_TEXTS)}


def test_two_runs_that_write_one_slot_leave_one_row(root: Path, receiver: Receiver) -> None:
    """Decision 0014: the later run's row stays, and both runs stay among the producers."""
    first, second = Confluence(PATIENT), Confluence(PATIENT)
    tables = [
        c.keyed_state(SettingKey, Setting, namespace="app", name="settings", tenant=None)
        for c in (first, second)
    ]
    with first.establish(online(root, receiver)) as writer:
        until(lambda: run_of(first).role == "writer")
        with second.establish(online(root, receiver)) as sender:
            for confluence, table, value in zip(
                (first, second), tables, ("dark", "light"), strict=True
            ):
                with confluence.get_client() as client:
                    client.write(table, {"key": "theme"}, {"value": value})
                until(partial(stored, confluence))
    (row,) = receiver.rows("app", "settings")
    assert (row["_transect_run_id"], row["value"]) == (sender.id, "light")
    assert {producer["run_id"] for producer in receiver.producers()} == {writer.id, sender.id}
