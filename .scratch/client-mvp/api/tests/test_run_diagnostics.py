"""Surface RunDiagnostics: the latest run in the snapshot. Slices 1 (fake) and 2 to 3."""

from pathlib import Path

from tests.conftest import Event, OrgProject, Receiver
from transectpy import Confluence, Fake, FakeRun, Producer, Production, Table


def test_counters_belong_to_a_run_and_start_at_zero(confluence: Confluence, plain: Table[Event, None]) -> None:
    """Open question 28, accepted for the MVP."""
    for _ in range(2):
        with confluence.establish(Fake()):
            with confluence.get_client() as client:
                client.write(plain, {"name": "n", "size": 1})
            run = confluence.diagnostics().run
            assert run is not None and run.tables["app", "plain"].accepted == 1


def test_the_latest_run_stays_readable_after_it_ends(confluence: Confluence, plain: Table[Event, None]) -> None:
    """Open question 29, accepted for the MVP: the most recent run only."""
    with confluence.establish(Fake()) as run:
        with confluence.get_client() as client:
            client.write(plain, {"name": "n", "size": 1})
    after = confluence.diagnostics().run
    assert after is not None
    assert (after.id, after.last_position, after.tables["app", "plain"].accepted) == (run.id, 1, 1)


def test_every_counter_of_a_table_is_there(confluence: Confluence, fake: FakeRun, events: Table[Event, OrgProject]) -> None:
    run = confluence.diagnostics().run
    assert run is not None
    table = run.tables["app", "events"]
    assert (table.namespace, table.name) == ("app", "events")
    assert [
        table.accepted, table.stored, table.unattributed, table.tenant_dropped,
        table.rejected_queue_full, table.rejected_oversize, table.rejected_invalid,
        table.discarded_writer_stopped, table.lost_store_failed, table.lost_shutdown,
        table.lost_evicted, table.lost_after_store, table.purged, table.queued_now,
    ] == [0] * 14


def test_a_fake_run_has_no_production_fields(confluence: Confluence, fake: FakeRun) -> None:
    run = confluence.diagnostics().run
    assert run is not None
    assert [
        run.last_push_at, run.push_status, run.push_failures, run.queued_now, run.queue_capacity,
        run.queued_bytes, run.queue_byte_limit, run.data_writer_status, run.local_database_size,
        run.unreadable_databases, run.swept_rows_lost,
    ] == [None] * 11


def test_a_production_run_reports_its_queue_writer_and_disk(confluence: Confluence, plain: Table[Event, None], root: Path) -> None:
    with confluence.establish(Production(root=root, endpoint="http://127.0.0.1:1", producer=Producer("tests"))):
        with confluence.get_client() as client:
            client.write(plain, {"name": "n", "size": 1})
        run = confluence.diagnostics().run
        assert run is not None
        assert (run.queue_capacity, run.queue_byte_limit) == (10_000, 64 * 1024 * 1024)
        assert run.data_writer_status == "running"
        assert run.push_status == "ok" and run.push_failures == 0
        assert run.last_position == 1 and run.stored_position <= 1


def test_positions_move_from_last_to_stored_to_confirmed(confluence: Confluence, plain: Table[Event, None], root: Path, receiver: Receiver) -> None:
    with confluence.establish(Production(root=root, endpoint=receiver.endpoint, producer=Producer("tests"), final_push=True)):
        with confluence.get_client() as client:
            for size in range(10):
                client.write(plain, {"name": "n", "size": size})
    run = confluence.diagnostics().run
    assert run is not None
    assert (run.last_position, run.stored_position, run.confirmed_position) == (10, 10, 10)
    assert run.last_store_at is not None and run.last_push_at is not None
    assert run.last_store_at.tzinfo is not None
