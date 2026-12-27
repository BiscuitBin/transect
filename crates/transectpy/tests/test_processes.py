# Copyright 2026 Steven Cutting
"""Decision 0014 across interpreters: one of them writes and pushes for the others."""

import time
from collections import Counter
from collections.abc import Callable, Sequence
from datetime import timedelta
from pathlib import Path

from receiver import Receiver
from support import Event, online, run_of, said, start_task, tell, until
from transectpy import Client, Config, Confluence, Table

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


def test_the_rows_of_two_interpreters_are_in_one_file(root: Path, receiver: Receiver) -> None:
    """The first is the writer. Only its run id is in the path of a push."""
    with start_task(root, receiver.endpoint, 20, then="wait") as writer:
        writer_run, writer_role = said(writer)
        with start_task(root, receiver.endpoint, 30) as other:
            sender_run, sender_role = said(other)
        assert (writer_role, sender_role) == ("writer", "sender")
        assert receiver.pushes() == []
        tell(writer)
    assert (writer.returncode, other.returncode) == (0, 0)
    assert [(p.run_id, p.file_number, p.status) for p in receiver.pushes()] == [
        (writer_run, 1, 201)
    ]
    by_run = Counter(row["_transect_run_id"] for row in receiver.rows("app", "plain"))
    assert by_run == {writer_run: 20, sender_run: 30}
    pids = {producer["run_id"]: producer["pid"] for producer in receiver.producers()}
    assert pids == {writer_run: writer.pid, sender_run: other.pid}


def test_an_ordinary_change_of_writer_loses_no_row(root: Path, receiver: Receiver) -> None:
    """The sender writes all through the change, and then stores and pushes for itself."""
    confluence, plain = sender()
    with start_task(root, receiver.endpoint, 20, then="wait") as task:
        task_run, _ = said(task)
        with confluence.establish(online(root, receiver)) as run:
            with confluence.get_client() as client:
                client.write(plain, {"name": "first", "size": -1})
                until(lambda: run_of(confluence).stored_position == 1)
                assert run_of(confluence).role == "sender"
                tell(task)
                written = write_until(lambda: run_of(confluence).role == "writer", client, plain)
            assert task.wait(30) == 0
    table = run_of(confluence).tables["app", "plain"]
    assert (table.accepted, table.stored) == (written + 1, written + 1)
    assert sizes_of(receiver, run.id) == list(range(-1, written))
    assert sizes_of(receiver, task_run) == list(range(20))
    assert {push.run_id for push in receiver.pushes()} == {task_run, run.id}


def test_a_killed_writer_costs_its_sender_only_what_was_on_its_way(
    root: Path, receiver: Receiver
) -> None:
    """Every row that a run saw stored arrives, and every other row is counted."""
    confluence, plain = sender()
    with start_task(root, receiver.endpoint, 20, then="wait") as task:
        task_run, _ = said(task)
        with (
            confluence.establish(online(root, receiver)) as run,
            confluence.get_client() as client,
        ):
            write_until(
                lambda: run_of(confluence).tables["app", "plain"].stored > ENOUGH, client, plain
            )
            assert run_of(confluence).role == "sender"
            seen = run_of(confluence).tables["app", "plain"].stored
            task.kill()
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
    assert sizes_of(receiver, task_run) == list(range(20))
    assert {push.run_id for push in receiver.pushes()} == {task_run, run.id}
