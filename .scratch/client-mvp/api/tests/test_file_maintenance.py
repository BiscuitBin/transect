"""Surface FileMaintenance: pushing, sweeping, deleting and the disk limits. Slices 3 to 7."""

import secrets
import signal
from datetime import timedelta
from pathlib import Path

from tests.conftest import Event, Receiver, run_of, start_task, until
from transectpy import Config, Confluence, Producer, Production, Table


def test_a_closed_file_is_pushed_confirmed_and_deleted(confluence: Confluence, plain: Table[Event, None], production: Production, receiver: Receiver, root: Path) -> None:
    """BeginPushFile, ConfirmFile, DeleteFinishedFile, PurgeFileRow: the MVP sentence, whole."""
    with confluence.establish(Production(root=root, endpoint=receiver.endpoint, producer=Producer("tests"), final_push=True)) as run:
        with confluence.get_client() as client:
            client.write(plain, {"name": "n", "size": 1})
    assert [(p.run_id, p.file_number, p.status) for p in receiver.pushes()] == [(run.id, 1, 201)]
    assert [r["size"] for r in receiver.rows("app", "plain")] == [1]
    table = run_of(confluence).tables["app", "plain"]
    assert (table.accepted, table.stored, table.purged) == (1, 1, 1)
    assert run_of(confluence).confirmed_position == 1
    assert not (root / run.id).exists()


def test_a_task_does_not_wait_for_its_push(confluence: Confluence, plain: Table[Event, None], production: Production, receiver: Receiver) -> None:
    """BoundedEndOfEstablish: with no final push a run starts no push as it ends, so a slow receiver
    cannot hold the block (ticket 40, "Final push"). A block that ends while a push is running is
    driven in the core's test rig."""
    receiver.be_slow(timedelta(seconds=5))
    import time

    start = time.monotonic()
    with confluence.establish(production):
        with confluence.get_client() as client:
            client.write(plain, {"name": "n", "size": 1})
    assert time.monotonic() - start < 2.0


def test_a_sweeping_parent_pushes_what_a_finished_task_left(root: Path, receiver: Receiver) -> None:
    """SweeperClaimsLocation, RemoveEmptyLocation (done-check case 1 in small)."""
    receiver.go_down()
    task = start_task(root, receiver.endpoint, rows=500)
    assert task.stdout is not None
    task_run = task.stdout.readline().strip()
    assert task.wait(10) == 0
    receiver.come_back()

    parent = Confluence()
    with parent.establish(Production(root=root, endpoint=receiver.endpoint, producer=Producer("tests", process="parent"), sweep=True)):
        until(lambda: len(receiver.rows("app", "plain")) == 500)
        until(lambda: not (root / task_run).exists())
    assert {p.run_id for p in receiver.pushes()} == {task_run}
    assert [p["process"] for p in receiver.producers()] == ["task"]
    assert not (root / task_run).exists()


def test_every_stored_row_of_a_killed_task_arrives(root: Path, receiver: Receiver) -> None:
    """SweeperRecoversOpenFile, LandUnfinishedRow (done-check case 3)."""
    receiver.go_down()
    task = start_task(root, receiver.endpoint, rows=5_000, then="hang")
    assert task.stdout is not None
    task_run = task.stdout.readline().strip()
    task.send_signal(signal.SIGKILL)
    task.wait(10)
    receiver.come_back()

    parent = Confluence()
    with parent.establish(Production(root=root, endpoint=receiver.endpoint, producer=Producer("tests"), sweep=True)):
        until(lambda: len(receiver.rows("app", "plain")) == 5_000, timeout=30)
        # The receiver holds the rows before the parent has taken its answer: wait for what the parent does next.
        until(lambda: not (root / task_run).exists(), timeout=30)
    assert {p.run_id for p in receiver.pushes()} == {task_run}


def test_a_live_runs_folder_is_never_swept(root: Path, receiver: Receiver) -> None:
    """OneHolderPerLocation; SweepingIsolation: a dead process's claim holds nothing, a live one's holds."""
    receiver.go_down()
    task = start_task(root, receiver.endpoint, rows=10, then="hang")
    assert task.stdout is not None
    task_run = task.stdout.readline().strip()
    parent = Confluence(Config(sweep_interval=timedelta(milliseconds=50)))
    with parent.establish(Production(root=root, endpoint=receiver.endpoint, producer=Producer("tests"), sweep=True)):
        receiver.come_back()
        import time

        time.sleep(0.5)
        assert (root / task_run).is_dir()
    task.kill()


def test_a_run_over_its_disk_limit_deletes_whole_files_and_counts_them(root: Path, receiver: Receiver) -> None:
    """DeleteOwnFileAtLimit, LoseStoredRow; DiskLimits (done-check case 5 in small).

    Each name is 100 random characters, which no file stores in fewer than 75 bytes. So the folder is
    over 3 MiB once 41,944 rows are in it, whatever DuckDB's block size, checkpoints or compression.
    The retry waits are small because the receiver never comes back: the wait a failed push starts
    belongs to the process, and would hold the next test's first push.
    """
    receiver.go_down()
    confluence = Confluence(Config(file_max_size=1_048_576, run_disk_limit=3_145_728, queue_capacity=200_000, retry_initial_wait=timedelta(milliseconds=10), retry_max_wait=timedelta(milliseconds=50)))
    plain = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.establish(Production(root=root, endpoint=receiver.endpoint, producer=Producer("tests"))):
        with confluence.get_client() as client:
            for size in range(200_000):
                client.write(plain, {"name": secrets.token_urlsafe(75), "size": size})
        until(lambda: run_of(confluence).tables["app", "plain"].lost_after_store > 0, timeout=60)
    table = run_of(confluence).tables["app", "plain"]
    assert table.accepted == table.stored + table.lost_evicted + table.lost_shutdown + table.lost_store_failed
    assert table.stored >= table.lost_after_store > 0


def test_one_push_at_a_time_in_each_process(root: Path, receiver: Receiver) -> None:
    """OnePushAndWaitPerProcess: two confluences in one process never push at once.

    Both files close within 80 ms of each other and each answer takes a second, so the
    second file is ready while the first is being pushed.
    """
    receiver.be_slow(timedelta(seconds=1))
    config = Config(file_max_age=timedelta(milliseconds=200))
    first, second = Confluence(config), Confluence(config)
    tables = [c.time_series(Event, namespace="app", name="plain", tenant=None) for c in (first, second)]
    reporter = Production(root=root, endpoint=receiver.endpoint, producer=Producer("tests"))
    with first.establish(reporter), second.establish(reporter):
        for confluence, table in zip((first, second), tables, strict=True):
            with confluence.get_client() as client:
                client.write(table, {"name": "n", "size": 1})
        until(lambda: run_of(first).confirmed_position == 1 and run_of(second).confirmed_position == 1)
    assert len(receiver.pushes()) == 2
    assert receiver.most_at_once() == 1
