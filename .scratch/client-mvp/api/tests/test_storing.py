"""Surface Storing: the data writer and its database files. Slice 2 onwards.

What a failed store, a file that stops working or a dead data writer does cannot be made
to happen on demand from Python. Those rules are tested in Rust, in the core's test rig
with scripted events and a fake store, and are not repeated here.
"""

import secrets
from datetime import timedelta
from pathlib import Path

from tests.conftest import Event, FileReader, OrgProject, Setting, SettingKey, until
from transectpy import Config, Confluence, Producer, Production, Scope, Table


def offline(root: Path) -> Production:
    """A production reporter whose receiver is never there: rows are stored and stay."""
    return Production(root=root, endpoint="http://127.0.0.1:1", producer=Producer("tests"))


def stored(confluence: Confluence) -> int:
    run = confluence.diagnostics().run
    assert run is not None
    return run.stored_position


def test_a_row_is_stored_and_read_back(confluence: Confluence, events: Table[Event, OrgProject], org_project: Scope[OrgProject], root: Path, reader: FileReader) -> None:
    """OpenDatabaseFile, TakeBatch, StoreBatch, CloseOpenFile: the MVP sentence, first third."""
    with confluence.establish(offline(root)) as run:
        with confluence.get_client(org_project, {"org": "o", "project": "p"}) as client:
            client.write(events, {"name": "n", "size": 1})
    (file,) = reader.files(root / run.id)
    assert reader.layout_version(file) == 1
    (row,) = reader.rows(file, "app", "events")
    assert (row["name"], row["size"], row["_transect_tenant_org"], row["_transect_tenant_project"]) == ("n", 1, "o", "p")
    assert (row["_transect_run_id"], row["_transect_position"], row["_transect_attribution"]) == (run.id, 1, "attributed")


def test_the_end_of_establish_stores_what_is_queued_and_closes_the_file(confluence: Confluence, plain: Table[Event, None], root: Path, reader: FileReader) -> None:
    """BeginClosing, DataWriterStopsAtTheEnd, FinishClosing: a closed file has no log beside it."""
    with confluence.establish(offline(root)) as run:
        with confluence.get_client() as client:
            for size in range(1_000):
                client.write(plain, {"name": "n", "size": size})
    location = root / run.id
    assert [p.suffix for p in location.iterdir() if p.suffix == ".wal"] == []
    assert sum(len(reader.rows(f, "app", "plain")) for f in reader.files(location)) == 1_000
    snapshot = confluence.diagnostics().run
    assert snapshot is not None and snapshot.tables["app", "plain"].stored == 1_000


def test_positions_only_increase_across_a_runs_files(root: Path, reader: FileReader) -> None:
    """PositionsOnlyIncrease; NoLowerPositionLater; FileClosing by size.

    Each name is 100 random characters, which no file stores in fewer than 75 bytes. So a file is at
    1 MiB within 13,982 rows, and 60,000 rows need more than one file whatever DuckDB's block size,
    checkpoints or compression. From ticket 10 the closed files are pushed to an endpoint nothing
    listens on, so the retry waits are small.
    """
    confluence = Confluence(Config(file_max_size=1_048_576, queue_capacity=60_000, retry_initial_wait=timedelta(milliseconds=10), retry_max_wait=timedelta(milliseconds=50)))
    plain = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.establish(offline(root)) as run:
        with confluence.get_client() as client:
            for size in range(60_000):
                client.write(plain, {"name": secrets.token_urlsafe(75), "size": size})
            until(lambda: stored(confluence) == 60_000, timeout=60)
    files = reader.files(root / run.id)
    assert len(files) > 1
    # Sorted within each file: the rules order positions between files, not the rows a reader gives for one file.
    by_file = [sorted(int(str(row["_transect_position"])) for row in reader.rows(file, "app", "plain")) for file in files]
    positions = [position for in_file in by_file for position in in_file]
    assert positions == sorted(positions) and len(set(positions)) == len(positions)


def test_a_file_closes_on_age(root: Path, reader: FileReader) -> None:
    """FileClosing: after file_max_age from its first stored row, spread by up to 20%.

    From ticket 10 the closed file is pushed to an endpoint nothing listens on, so the retry waits are small.
    """
    confluence = Confluence(Config(file_max_age=timedelta(milliseconds=200), retry_initial_wait=timedelta(milliseconds=10), retry_max_wait=timedelta(milliseconds=50)))
    plain = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.establish(offline(root)) as run:
        with confluence.get_client() as client:
            client.write(plain, {"name": "n", "size": 1})
            until(lambda: len(reader.files(root / run.id)) == 1)
            client.write(plain, {"name": "n", "size": 2})
    assert len(reader.files(root / run.id)) == 2


def test_a_keyed_table_holds_one_row_for_each_slot_in_a_file(confluence: Confluence, org_project: Scope[OrgProject], root: Path, reader: FileReader) -> None:
    """ReplaceKeyedValue, StoreSupersededKeyedRow; LatestValuePerKey."""
    settings = confluence.keyed_state(SettingKey, Setting, namespace="app", name="settings", tenant=OrgProject)
    with confluence.establish(offline(root)) as run:
        with confluence.get_client(org_project, {"org": "o", "project": "p"}) as client:
            client.write(settings, {"key": "theme"}, {"value": "dark"})
            client.write(settings, {"key": "theme"}, {"value": "light"})
            client.write(settings, {"key": "font"}, {"value": "mono"})
        with confluence.get_client(org_project, {"org": "o", "project": "q"}) as client:
            client.write(settings, {"key": "theme"}, {"value": "blue"})
        with confluence.get_client() as client:
            # No tenant on the handle or the write: a type checker reports it, and it is stored unattributed.
            client.write(settings, {"key": "theme"}, {"value": "unattributed"})  # type: ignore[call-overload]  # pyright: ignore[reportCallIssue]  # ty: ignore[no-matching-overload]
    (file,) = reader.files(root / run.id)
    rows = reader.rows(file, "app", "settings")
    assert sorted((str(r["_transect_tenant_project"]), str(r["key"]), str(r["value"])) for r in rows) == [
        ("None", "theme", "unattributed"),
        ("p", "font", "mono"),
        ("p", "theme", "light"),
        ("q", "theme", "blue"),
    ]


def test_a_file_names_its_producer(confluence: Confluence, plain: Table[Event, None], root: Path, reader: FileReader) -> None:
    """VersionedFileLayout: no data row is committed before its run's producer row (ticket 43)."""
    reporter = Production(root=root, endpoint="http://127.0.0.1:1", producer=Producer("billing", host=None, process="ingest", include_pid=False))
    with confluence.establish(reporter) as run:
        with confluence.get_client() as client:
            client.write(plain, {"name": "n", "size": 1})
    (file,) = reader.files(root / run.id)
    (producer,) = reader.rows(file, "transect", "producers")
    assert (producer["run_id"], producer["service"], producer["host"], producer["process"], producer["pid"]) == (run.id, "billing", None, "ingest", None)


def test_a_full_queue_refuses_the_fullest_table_and_evicts_for_the_others(root: Path, small: Config) -> None:
    """RefuseRowWhenQueueFull, AcceptRowByEvicting, EvictQueuedRow (done-check case 2 in small).

    Nothing in Python can hold the data writer, so the burst fills the queue only if the writer
    falls behind it, and no assertion here needs a row to be refused or evicted. The core's rig
    fills the queue itself and shows that. This test asserts what holds at any pace of the
    writer: the queue stays within its limit, a table that holds least is never refused, rows
    are evicted only for another table's row, and every write is counted once.
    """
    confluence = Confluence(small)
    busy = confluence.time_series(Event, namespace="app", name="busy", tenant=None)
    quiet = confluence.time_series(Event, namespace="app", name="quiet", tenant=None)
    with confluence.establish(offline(root)):
        with confluence.get_client() as client:
            for size in range(5_000):
                client.write(busy, {"name": "n", "size": size})
            client.write(quiet, {"name": "n", "size": 1})
        snapshot = confluence.diagnostics().run
    assert snapshot is not None and snapshot.queued_now is not None
    assert snapshot.queued_now <= small.queue_capacity
    b, q = snapshot.tables["app", "busy"], snapshot.tables["app", "quiet"]
    assert b.lost_evicted <= 1
    assert (q.accepted, q.rejected_queue_full, q.lost_evicted) == (1, 0, 0)
    end = confluence.diagnostics().run
    assert end is not None
    done = end.tables["app", "busy"]
    assert done.accepted + done.rejected_queue_full == 5_000
    assert done.accepted == done.stored + done.lost_evicted + done.lost_shutdown + done.lost_store_failed
