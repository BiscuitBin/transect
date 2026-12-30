# Copyright 2026 Steven Cutting
"""Decision 0014 across interpreters: one of them writes and pushes for the others."""

import os
import time
from collections import Counter
from collections.abc import Callable, Sequence
from datetime import timedelta
from pathlib import Path

from done_compare import compare, no_loss
from done_harness import Application
from done_workload import SERIES
from receiver import Receiver
from support import Event, online, run_of, until
from transectpy import Client, Config, Confluence, Table

ROWS = 20
"""Rows of the first interpreter."""
ENOUGH = 100
"""Rows of a sender that are stored before its writer is killed."""


def sender() -> tuple[Confluence, Table[Event, None]]:
    """Give a confluence with a long limit on the end of its run, and its table."""
    confluence = Confluence(Config(shutdown_timeout=timedelta(seconds=30)))
    return confluence, confluence.time_series(Event, namespace="app", name="plain", tenant=None)


def write_until(done: Callable[[], bool], client: Client[None], table: Table[Event, None]) -> int:
    """Write rows of sizes from 0, about one each millisecond, and give how many.

    The last one is written when it is done.
    """
    size = 0
    deadline = time.monotonic() + 60
    ended = False
    while not ended:
        assert time.monotonic() < deadline, "timed out writing"
        ended = done()
        client.write(table, {"name": "sender", "size": size})
        size += 1
        time.sleep(0.001)
    return size


def sizes_of(receiver: Receiver, run_id: str) -> Sequence[int]:
    """Give the sizes that a run wrote and the receiver got, in order."""
    rows = receiver.rows("app", "plain")
    return sorted(int(str(r["size"])) for r in rows if r["_transect_run_id"] == run_id)


def first_writer(root: Path, receiver: Receiver) -> Application:
    """Give an interpreter with a run of its own, established first and so the writer."""
    config = Config(shutdown_timeout=timedelta(seconds=30))
    return Application(root, receiver, config, SERIES, tasks_to_start=0)


def test_the_rows_of_two_interpreters_are_in_one_file(root: Path, receiver: Receiver) -> None:
    """The first is the writer. Only its run id is in the path of a push."""
    confluence, plain = sender()
    with first_writer(root, receiver) as first:
        writer = first.parent
        first.write(ROWS)
        with confluence.establish(online(root, receiver)) as run:
            with confluence.get_client() as client:
                client.write(plain, {"name": "n", "size": 1})
            until(lambda: run_of(confluence).stored_position == 1)
            assert run_of(confluence).role == "sender"
        assert receiver.pushes() == []
        reports = first.end()
    assert [(p.run_id, p.file_number, p.status) for p in receiver.pushes()] == [
        (writer.run_id, 1, 201)
    ]
    assert compare(receiver.files(), reports)[1] == {}
    assert sizes_of(receiver, run.id) == [1]
    pids = {producer["run_id"]: producer["pid"] for producer in receiver.producers()}
    assert pids == {writer.run_id: writer.pid, run.id: os.getpid()}


def test_an_ordinary_change_of_writer_loses_no_row(root: Path, receiver: Receiver) -> None:
    """The sender writes all through the change, and then stores and pushes for itself."""
    confluence, plain = sender()
    with first_writer(root, receiver) as first:
        writer = first.parent
        first.write(ROWS)
        with confluence.establish(online(root, receiver)) as run:
            with confluence.get_client() as client:
                client.write(plain, {"name": "first", "size": -1})
                until(lambda: run_of(confluence).stored_position == 1)
                assert run_of(confluence).role == "sender"
                writer.end()
                written = write_until(lambda: run_of(confluence).role == "writer", client, plain)
            ended = writer.ended()
    table = run_of(confluence).tables["app", "plain"]
    assert (table.accepted, table.stored) == (written + 1, written + 1)
    assert sizes_of(receiver, run.id) == list(range(-1, written))
    assert compare(receiver.files(), [ended])[1] == {}
    no_loss([ended])
    assert {push.run_id for push in receiver.pushes()} == {writer.run_id, run.id}


def test_a_killed_writer_costs_its_sender_only_what_was_on_its_way(
    root: Path, receiver: Receiver
) -> None:
    """Every row that a run saw stored arrives, and every other row is counted."""
    confluence, plain = sender()
    with first_writer(root, receiver) as first:
        writer = first.parent
        first.write(ROWS)
        writer.report()
        with (
            confluence.establish(online(root, receiver)) as run,
            confluence.get_client() as client,
        ):
            write_until(
                lambda: run_of(confluence).tables["app", "plain"].stored > ENOUGH, client, plain
            )
            assert run_of(confluence).role == "sender"
            seen = run_of(confluence).tables["app", "plain"].stored
            killed = writer.kill()
            write_until(lambda: run_of(confluence).role == "writer", client, plain)
    ended = run_of(confluence)
    table = ended.tables["app", "plain"]
    assert table.stored + table.lost_store_failed == table.accepted
    assert table.lost_shutdown + table.lost_after_store == 0
    received = Counter(
        row["_transect_position"]
        for row in receiver.rows("app", "plain")
        if row["_transect_run_id"] == run.id
    )
    assert set(received.values()) == {1}
    # The writer died with rows it had stored and not yet acknowledged, or with none.
    assert table.stored <= len(received) <= table.accepted
    assert set(range(1, seen + 1)) <= set(received)
    assert (ended.swept_rows_lost, ended.unreadable_databases) == (0, 0)
    assert killed.acknowledged == killed.written == ROWS
    compare(receiver.files(), [killed])
    assert {push.run_id for push in receiver.pushes()} == {writer.run_id, run.id}
