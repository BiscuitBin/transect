"""Surface HandOver: what a push carries, and its three kinds of answer. Slices 3 and 6."""

from datetime import timedelta
from pathlib import Path

from tests.conftest import Event, Receiver, run_of, until
from transectpy import Component, Config, Confluence, Producer, Production, Table


def final(root: Path, receiver: Receiver) -> Production:
    return Production(root=root, endpoint=receiver.endpoint, producer=Producer("billing", process="ingest"), final_push=True)


def quick() -> tuple[Confluence, Table[Event, None]]:
    """A confluence whose files close 200 ms after their first row, so a push starts while the run is established.

    Its retry waits are small, so a failed push is tried again within 50 ms, whatever limit an earlier test left on the process.
    """
    confluence = Confluence(Config(file_max_age=timedelta(milliseconds=200), retry_initial_wait=timedelta(milliseconds=10), retry_max_wait=timedelta(milliseconds=50)))
    return confluence, confluence.time_series(Event, namespace="app", name="plain", tenant=None)


def test_a_push_names_its_run_file_producer_and_definitions(confluence: Confluence, root: Path, receiver: Receiver) -> None:
    """WholeFilePush; ValuesPerDeclaredColumn."""
    table = confluence.time_series(Event, namespace="app", name="plain", tenant=None, component=Component("acme_http", version="2.3.1"))
    with confluence.establish(final(root, receiver)) as run:
        with confluence.get_client() as client:
            client.write(table, {"name": "n", "size": 1})
    (push,) = receiver.pushes()
    assert (push.run_id, push.file_number) == (run.id, 1)
    (producer,) = receiver.producers()
    assert (producer["run_id"], producer["service"], producer["process"]) == (run.id, "billing", "ingest")
    assert receiver.definitions()["app", "plain"]["component"] == {"name": "acme_http", "version": "2.3.1"}


def test_a_receiver_that_is_down_and_comes_back_gets_every_row(root: Path, receiver: Receiver) -> None:
    """FailPush, EndPushWait (done-check case 4, first part)."""
    confluence, plain = quick()
    receiver.go_down()
    with confluence.establish(Production(root=root, endpoint=receiver.endpoint, producer=Producer("tests"), sweep=True)):
        with confluence.get_client() as client:
            for size in range(100):
                client.write(plain, {"name": "n", "size": size})
        until(lambda: (run_of(confluence).push_failures or 0) > 0)
        assert run_of(confluence).push_status == "failing"
        receiver.come_back()
        until(lambda: len(receiver.rows("app", "plain")) == 100)
        until(lambda: run_of(confluence).push_status == "ok")


def test_a_refused_file_is_deleted_and_its_rows_counted_as_lost(confluence: Confluence, plain: Table[Event, None], root: Path, receiver: Receiver) -> None:
    """RefuseFile, LoseStoredRow: only a 422 that names the run and file is a refusal."""
    receiver.refuse_next("not wanted")
    with confluence.establish(final(root, receiver)) as run:
        with confluence.get_client() as client:
            client.write(plain, {"name": "n", "size": 1})
    table = run_of(confluence).tables["app", "plain"]
    assert (table.stored, table.lost_after_store, table.purged) == (1, 1, 0)
    assert receiver.rows("app", "plain") == []
    assert not (root / run.id).exists()


def test_any_other_answer_keeps_the_file_and_tries_again(root: Path, receiver: Receiver) -> None:
    """ThreeOutcomes: every answer but a confirmation or a refusal is an ordinary failure."""
    confluence, plain = quick()
    for status in (500, 404, 302, 422):
        receiver.fail_next(status)
    with confluence.establish(Production(root=root, endpoint=receiver.endpoint, producer=Producer("tests"), sweep=True)):
        with confluence.get_client() as client:
            client.write(plain, {"name": "n", "size": 1})
        until(lambda: run_of(confluence).confirmed_position == 1, timeout=30)
    assert [p.status for p in receiver.pushes()] == [500, 404, 302, 422, 201]
    assert len(receiver.rows("app", "plain")) == 1
    assert run_of(confluence).push_failures == 4


def test_a_lost_confirmation_is_repeated_and_recognised(root: Path, receiver: Receiver) -> None:
    """AtLeastOnce: the repeat sends the same bytes, and is stored once (done-check case 4)."""
    confluence, plain = quick()
    receiver.lose_next_confirmation()
    with confluence.establish(Production(root=root, endpoint=receiver.endpoint, producer=Producer("tests"), sweep=True)):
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
    confluence = Confluence(Config(shutdown_timeout=timedelta(seconds=20)))
    plain = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.establish(final(root, receiver)):
        with confluence.get_client() as client:
            for size in range(20_000):
                client.write(plain, {"name": "n", "size": size})
    table = run_of(confluence).tables["app", "plain"]
    refused = table.rejected_queue_full + table.rejected_invalid + table.rejected_oversize + table.discarded_writer_stopped
    lost = table.lost_evicted + table.lost_store_failed + table.lost_shutdown + table.lost_after_store
    assert table.accepted + refused == 20_000
    assert table.lost_shutdown == 0
    assert len(receiver.rows("app", "plain")) == table.accepted - lost
