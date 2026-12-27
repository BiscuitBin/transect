# Copyright 2026 Steven Cutting
"""Surface FileMaintenance: pushing, deleting, leftovers and the disk limits. Slices 3 to 7."""

import secrets
import time
from datetime import timedelta
from functools import partial
from pathlib import Path

from duckdb_files import closed_files
from receiver import Receiver
from support import Event, online, run_of, said, start_task, stored, until
from transectpy import Config, Confluence, Producer, Production, Table


def test_a_closed_file_is_pushed_confirmed_and_deleted(
    confluence: Confluence, plain: Table[Event, None], receiver: Receiver, root: Path
) -> None:
    """ConfirmFile, PurgeFileRow: the MVP sentence, whole."""
    with (
        confluence.establish(online(root, receiver)) as run,
        confluence.get_client() as client,
    ):
        client.write(plain, {"name": "n", "size": 1})
    assert [(p.run_id, p.file_number, p.status) for p in receiver.pushes()] == [(run.id, 1, 201)]
    assert [r["size"] for r in receiver.rows("app", "plain")] == [1]
    table = run_of(confluence).tables["app", "plain"]
    assert (table.accepted, table.stored, table.purged) == (1, 1, 1)
    assert run_of(confluence).confirmed_position == 1
    assert closed_files(root) == []


def test_a_task_does_not_wait_for_its_push(
    confluence: Confluence, plain: Table[Event, None], root: Path, receiver: Receiver
) -> None:
    """BoundedEndOfEstablish: with no final push a run starts no push as it ends.

    So a slow receiver cannot hold the block (ticket 40, "Final push"). A block that ends
    while a push is running is driven in the core's tests.
    """
    receiver.be_slow(timedelta(seconds=5))
    start = time.monotonic()
    reporter = Production(
        root=root, endpoint=receiver.endpoint, producer=Producer("tests"), final_push=False
    )
    with confluence.establish(reporter), confluence.get_client() as client:
        client.write(plain, {"name": "n", "size": 1})
    assert timedelta(seconds=time.monotonic() - start) < timedelta(seconds=2)
    assert receiver.pushes() == []


def test_the_next_writer_pushes_what_a_finished_task_left(root: Path, receiver: Receiver) -> None:
    """Decision 0014: a new writer pushes the files that an earlier one left."""
    rows = 500
    receiver.go_down()
    with start_task(root, receiver.endpoint, rows) as task:
        task_run, role = said(task)
    assert (task.returncode, role) == (0, "writer")
    receiver.come_back()

    parent = Confluence()
    with parent.establish(
        Production(
            root=root, endpoint=receiver.endpoint, producer=Producer("tests", process="parent")
        )
    ):
        until(lambda: len(receiver.pushes()) == 1)
        until(lambda: list(root.glob("*.duckdb")) == [])
    assert {p.run_id for p in receiver.pushes()} == {task_run}
    assert len(receiver.rows("app", "plain")) == rows
    assert [p["process"] for p in receiver.producers()] == ["task"]


def test_every_stored_row_of_a_killed_task_arrives(root: Path, receiver: Receiver) -> None:
    """Decision 0014: a new writer recovers the open file of a killed one (done-check case 3)."""
    rows = 5_000
    receiver.go_down()
    with start_task(root, receiver.endpoint, rows, then="wait") as task:
        task_run, _ = said(task)
        task.kill()
    receiver.come_back()

    parent = Confluence()
    with parent.establish(online(root, receiver)):
        until(lambda: len(receiver.pushes()) > 0, timeout=30)
        until(lambda: list(root.glob("*.duckdb")) == [], timeout=30)
    assert {p.run_id for p in receiver.pushes()} == {task_run}
    assert len(receiver.rows("app", "plain")) == rows


def test_a_live_writers_files_are_left_to_it(root: Path, receiver: Receiver) -> None:
    """Decision 0014: a live writer's lock on the root holds.

    The second run sends its row to the task that is alive, and pushes none of its files.
    """
    receiver.go_down()
    with start_task(root, receiver.endpoint, rows=10, then="wait") as task:
        task_run, _ = said(task)
        parent = Confluence()
        plain = parent.time_series(Event, namespace="app", name="plain", tenant=None)
        with parent.establish(online(root, receiver)):
            receiver.come_back()
            with parent.get_client() as client:
                client.write(plain, {"name": "n", "size": 1})
            until(lambda: run_of(parent).stored_position == 1)
            assert run_of(parent).role == "sender"
            assert {file.name.split(".")[0] for file in root.glob("*.duckdb")} == {task_run}
            assert receiver.pushes() == []
        task.kill()


def test_a_run_over_its_disk_limit_deletes_whole_files_and_counts_them(
    root: Path, receiver: Receiver
) -> None:
    """LoseStoredRow; DiskLimits (done-check case 5 in small).

    Each name is 100 random characters, which no file stores in fewer than 75 bytes. So the
    folder is over 3 MiB once 41,944 rows are in it, whatever DuckDB's block size,
    checkpoints or compression.
    """
    receiver.go_down()
    confluence = Confluence(
        Config(
            file_max_size=1_048_576,
            run_disk_limit=3_145_728,
            queue_capacity=200_000,
            retry_initial_wait=timedelta(milliseconds=10),
            retry_max_wait=timedelta(milliseconds=50),
        )
    )
    plain = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.establish(online(root, receiver)):
        with confluence.get_client() as client:
            for size in range(200_000):
                client.write(plain, {"name": secrets.token_urlsafe(75), "size": size})
        until(lambda: run_of(confluence).tables["app", "plain"].lost_after_store > 0, timeout=60)
    table = run_of(confluence).tables["app", "plain"]
    assert table.accepted == table.stored + table.lost_shutdown + table.lost_store_failed
    assert table.stored >= table.lost_after_store > 0


def test_one_push_at_a_time_on_a_root(root: Path, receiver: Receiver) -> None:
    """Decision 0014: a root has one pusher, whatever the number of runs.

    The files of two runs' rows close one after the other and each answer takes half a second,
    so the second file is ready while the first is being pushed.
    """
    receiver.be_slow(timedelta(milliseconds=500))
    config = Config(file_max_age=timedelta(milliseconds=100))
    first, second = Confluence(config), Confluence(config)
    tables = [
        c.time_series(Event, namespace="app", name="plain", tenant=None) for c in (first, second)
    ]
    reporter = online(root, receiver)
    with first.establish(reporter), second.establish(reporter):
        for confluence, table in zip((first, second), tables, strict=True):
            with confluence.get_client() as client:
                client.write(table, {"name": "n", "size": 1})
            until(partial(stored, confluence))
            until(lambda: closed_files(root) != [])
        until(
            lambda: run_of(first).confirmed_position == 1 and run_of(second).confirmed_position == 1
        )
    one, other = receiver.pushes()
    assert one.run_id == other.run_id
    assert receiver.most_at_once() == 1
