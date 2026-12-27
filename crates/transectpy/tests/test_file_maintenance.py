# Copyright 2026 Steven Cutting
"""Surface FileMaintenance: pushing, deleting, leftovers and the disk limits. Slices 3 to 7."""

import secrets
import time
from datetime import timedelta
from functools import partial
from pathlib import Path

from done_compare import compare, no_loss
from done_harness import Application
from done_workload import SERIES
from duckdb_files import closed_files
from receiver import Receiver
from support import Event, online, run_of, until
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
    receiver.hold_next()
    start = time.monotonic()
    reporter = Production(
        root=root, endpoint=receiver.endpoint, producer=Producer("tests"), final_push=False
    )
    with confluence.establish(reporter), confluence.get_client() as client:
        client.write(plain, {"name": "n", "size": 1})
    assert timedelta(seconds=time.monotonic() - start) < timedelta(seconds=2)
    assert receiver.pushes() == []


def one_task(root: Path, receiver: Receiver) -> Application:
    """Give one task in an interpreter of its own, which makes no final push."""
    config = Config(shutdown_timeout=timedelta(seconds=30))
    return Application(root, receiver, config, SERIES, tasks_to_start=0, final_push=False)


def test_the_next_writer_pushes_what_a_finished_task_left(root: Path, receiver: Receiver) -> None:
    """Decision 0014: a new writer pushes the files that an earlier one left."""
    receiver.go_down()
    with one_task(root, receiver) as task:
        task.write(500)
        (left,) = task.end()
    assert left.snapshot["role"] == "writer"
    receiver.come_back()

    with Confluence().establish(online(root, receiver)):
        until(lambda: len(receiver.pushes()) == 1)
        until(lambda: list(root.glob("*.duckdb")) == [])
    assert {p.run_id for p in receiver.pushes()} == {left.run_id}
    assert compare(receiver.files(), [left])[1] == {}
    no_loss([left])
    assert [p["run_id"] for p in receiver.producers()] == [left.run_id]


def test_every_stored_row_of_a_killed_task_arrives(root: Path, receiver: Receiver) -> None:
    """Decision 0014: a new writer recovers the open file of a killed one (done-check case 3)."""
    rows = 5_000
    receiver.go_down()
    with one_task(root, receiver) as task:
        task.write(rows)
        task.reports()
        killed = task.parent.kill()
    assert killed.acknowledged == rows
    receiver.come_back()

    with Confluence().establish(online(root, receiver)):
        until(lambda: len(receiver.pushes()) > 0, timeout=30)
        until(lambda: list(root.glob("*.duckdb")) == [], timeout=30)
    assert {p.run_id for p in receiver.pushes()} == {killed.run_id}
    compare(receiver.files(), [killed])


def test_a_live_writers_files_are_left_to_it(root: Path, receiver: Receiver) -> None:
    """Decision 0014: a live writer's lock on the root holds.

    The second run sends its row to the task that is alive, and pushes none of its files.
    """
    receiver.go_down()
    with one_task(root, receiver) as task:
        task.write(10)
        parent = Confluence()
        plain = parent.time_series(Event, namespace="app", name="plain", tenant=None)
        with parent.establish(online(root, receiver)):
            receiver.come_back()
            with parent.get_client() as client:
                client.write(plain, {"name": "n", "size": 1})
            until(lambda: run_of(parent).stored_position == 1)
            assert run_of(parent).role == "sender"
            files = {file.name.split(".")[0] for file in root.glob("*.duckdb")}
            assert files == {task.parent.run_id}
            assert receiver.pushes() == []
        task.end()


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


def all_stored(confluence: Confluence) -> bool:
    """Say whether every row of the latest run is stored."""
    run = run_of(confluence)
    return run.stored_position == run.last_position


def are_closed(root: Path, count: int) -> bool:
    """Say whether so many files are closed and still there."""
    return len(closed_files(root)) == count


def test_one_push_at_a_time_on_a_root(root: Path, receiver: Receiver) -> None:
    """Decision 0014: a root has one pusher, whatever the number of runs.

    Files with rows of two runs in turn close one after the other, and all but the first are
    ready while its answer is held back.
    """
    held = receiver.hold_next()
    config = Config(file_max_age=timedelta(milliseconds=100))
    first, second = Confluence(config), Confluence(config)
    writes = [
        (c, c.time_series(Event, namespace="app", name="plain", tenant=None))
        for c in (first, second)
    ]
    reporter = online(root, receiver)
    with first.establish(reporter), second.establish(reporter):
        for count, (confluence, table) in enumerate([*writes, *writes], start=1):
            with confluence.get_client() as client:
                client.write(table, {"name": "n", "size": 1})
            # Before its first row is stored, a new file looks closed.
            until(partial(all_stored, confluence))
            until(partial(are_closed, root, count))
        held.let_go.set()
        until(lambda: closed_files(root) == [])
    assert [push.file_number for push in receiver.pushes()] == [1, 2, 3, 4]
    assert len({push.run_id for push in receiver.pushes()}) == 1
    assert receiver.most_at_once() == 1
