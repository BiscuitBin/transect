# Copyright 2026 Steven Cutting
"""Surface Storing: the data writer and its database files.

What a failed store, a file that stops working or a dead data writer does cannot be made
to happen on demand from Python. Those rules are tested in Rust, where the core's tests can
make a step of the store fail, and are not repeated here.
"""

import fcntl
import secrets
from datetime import timedelta
from pathlib import Path

import pytest
from duckdb_files import closed_files
from duckdb_files import rows as rows_of
from support import (
    NO_RECEIVER,
    Event,
    OrgProject,
    Setting,
    SettingKey,
    offline,
    run_of,
    transect_records,
    until,
)
from transectpy import Config, Confluence, Producer, Production, Scope, Table


def test_a_row_is_stored_and_read_back(
    confluence: Confluence,
    events: Table[Event, OrgProject],
    org_project: Scope[OrgProject],
    root: Path,
) -> None:
    """OpenDatabaseFile, TakeBatch, StoreBatch, CloseOpenFile: the MVP sentence, first third."""
    tenant: OrgProject = {"org": "o", "project": "p"}
    with (
        confluence.establish(offline(root)) as run,
        confluence.get_client(org_project, tenant) as client,
    ):
        client.write(events, {"name": "n", "size": 1})
    (file,) = closed_files(root)
    (described,) = rows_of(file, "transect", "file")
    assert described == {"layout_version": 1, "run_id": run.id, "file_number": 1}
    (row,) = rows_of(file, "app", "events")
    assert (
        row["name"],
        row["size"],
        row["_transect_tenant_org"],
        row["_transect_tenant_project"],
    ) == ("n", 1, "o", "p")
    assert (row["_transect_run_id"], row["_transect_position"], row["_transect_attribution"]) == (
        run.id,
        1,
        "attributed",
    )


def test_the_end_of_establish_stores_what_is_queued_and_closes_the_file(
    confluence: Confluence, plain: Table[Event, None], root: Path
) -> None:
    """BeginClosing, DataWriterStopsAtTheEnd, FinishClosing: a closed file has no log beside it."""
    writes = 1_000
    with confluence.establish(offline(root)), confluence.get_client() as client:
        for size in range(writes):
            client.write(plain, {"name": "n", "size": size})
    assert [p.suffix for p in root.iterdir() if p.suffix == ".wal"] == []
    assert sum(len(rows_of(f, "app", "plain")) for f in closed_files(root)) == writes
    snapshot = confluence.diagnostics().run
    assert snapshot is not None
    assert snapshot.tables["app", "plain"].stored == writes


def test_positions_only_increase_across_a_runs_files(root: Path) -> None:
    """PositionsOnlyIncrease; NoLowerPositionLater; FileClosing by size.

    Each name is 100 random characters, which no file stores in fewer than 75 bytes. So a file
    is at 1 MiB within 13,982 rows, and 60,000 rows need more than one file whatever DuckDB's
    block size, checkpoints or compression.
    """
    writes = 60_000
    confluence = Confluence(
        Config(
            shutdown_timeout=timedelta(seconds=30),
            file_max_size=1_048_576,
            queue_capacity=writes,
            retry_initial_wait=timedelta(milliseconds=10),
            retry_max_wait=timedelta(milliseconds=50),
        )
    )
    plain = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.establish(offline(root)), confluence.get_client() as client:
        for size in range(writes):
            client.write(plain, {"name": secrets.token_urlsafe(75), "size": size})
        until(lambda: run_of(confluence).stored_position == writes, timeout=60)
    files = closed_files(root)
    assert len(files) > 1
    # Sorted within each file: the rules order positions between files, and not the rows that a
    # reader gives for one file.
    by_file = [
        sorted(int(str(row["_transect_position"])) for row in rows_of(file, "app", "plain"))
        for file in files
    ]
    positions = [position for in_file in by_file for position in in_file]
    assert positions == sorted(positions)
    assert len(set(positions)) == len(positions)


def test_a_file_closes_on_age(root: Path) -> None:
    """FileClosing: after file_max_age from its first stored row, spread by up to 20%."""
    confluence = Confluence(
        Config(
            shutdown_timeout=timedelta(seconds=30),
            file_max_age=timedelta(milliseconds=200),
            retry_initial_wait=timedelta(milliseconds=10),
            retry_max_wait=timedelta(milliseconds=50),
        )
    )
    plain = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.establish(offline(root)), confluence.get_client() as client:
        client.write(plain, {"name": "n", "size": 1})
        until(lambda: run_of(confluence).stored_position == 1)
        until(lambda: len(closed_files(root)) == 1)
        client.write(plain, {"name": "n", "size": 2})
    _first, _second = closed_files(root)


def test_a_keyed_table_holds_one_row_for_each_slot_in_a_file(
    confluence: Confluence, org_project: Scope[OrgProject], root: Path
) -> None:
    """ReplaceKeyedValue, StoreSupersededKeyedRow; LatestValuePerKey."""
    settings = confluence.keyed_state(
        SettingKey, Setting, namespace="app", name="settings", tenant=OrgProject
    )
    with confluence.establish(offline(root)):
        with confluence.get_client(org_project, {"org": "o", "project": "p"}) as client:
            client.write(settings, {"key": "theme"}, {"value": "dark"})
            client.write(settings, {"key": "theme"}, {"value": "light"})
            client.write(settings, {"key": "font"}, {"value": "mono"})
        with confluence.get_client(org_project, {"org": "o", "project": "q"}) as client:
            client.write(settings, {"key": "theme"}, {"value": "blue"})
        with confluence.get_client() as client:
            # No tenant on the handle or the write: a type checker reports it, and it is stored
            # unattributed.
            client.write(settings, {"key": "theme"}, {"value": "unattributed"})  # type: ignore[call-overload]  # pyright: ignore[reportCallIssue]
    (file,) = closed_files(root)
    rows = rows_of(file, "app", "settings")
    assert sorted(
        (str(r["_transect_tenant_project"]), str(r["key"]), str(r["value"])) for r in rows
    ) == [
        ("None", "theme", "unattributed"),
        ("p", "font", "mono"),
        ("p", "theme", "light"),
        ("q", "theme", "blue"),
    ]


def test_a_file_names_its_producer(
    confluence: Confluence, plain: Table[Event, None], root: Path
) -> None:
    """VersionedFileLayout: no data row is committed before its run's producer row (ticket 43)."""
    reporter = Production(
        root=root,
        endpoint=NO_RECEIVER,
        producer=Producer("billing", host=None, process="ingest", include_pid=False),
        final_push=False,
    )
    with confluence.establish(reporter) as run, confluence.get_client() as client:
        client.write(plain, {"name": "n", "size": 1})
    (file,) = closed_files(root)
    (producer,) = rows_of(file, "transect", "producers")
    assert (
        producer["run_id"],
        producer["service"],
        producer["host"],
        producer["process"],
        producer["pid"],
    ) == (run.id, "billing", None, "ingest", None)


def test_a_full_queue_refuses_the_new_row_while_no_run_writes(
    root: Path, small: Config, caplog: pytest.LogCaptureFixture
) -> None:
    """RefuseRowWhenQueueFull, as decision 0014 changes it: another process has the root's lock.

    It has no socket either, so the run neither stores its rows nor sends them.
    """
    root.mkdir()
    confluence = Confluence(small)
    plain = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with (root / "writer.lock").open("w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        with confluence.establish(offline(root)):
            with confluence.get_client() as client:
                for size in range(100):
                    client.write(plain, {"name": "n", "size": size})
            assert run_of(confluence).role == "electing"
    table = run_of(confluence).tables["app", "plain"]
    capacity = small.queue_capacity
    assert (table.accepted, table.rejected_queue_full) == (capacity, 100 - capacity)
    assert (table.lost_shutdown, table.stored) == (capacity, 0)
    until(
        lambda: (
            sorted(
                (str(r["transect_kind"]), str(r["transect_phase"]), r["transect_count"])
                for r in transect_records(caplog)
            )
            == [
                ("queue_full", "onset", 1),
                ("queue_full", "total", 100 - capacity),
                ("shutdown", "onset", 1),
                ("shutdown", "total", capacity),
            ]
        )
    )


def test_a_full_queue_loses_no_queued_row_at_any_pace(root: Path, small: Config) -> None:
    """RefuseRowWhenQueueFull as decision 0014 changes it (done-check case 2 in small).

    The writer is at work here, so how many rows it refuses is chance. The queue stays within
    its limit, no queued row is lost for a newer one, and every write is counted once.
    """
    writes = 5_000
    confluence = Confluence(small)
    busy = confluence.time_series(Event, namespace="app", name="busy", tenant=None)
    with confluence.establish(offline(root)):
        with confluence.get_client() as client:
            for size in range(writes):
                client.write(busy, {"name": "n", "size": size})
        queued = run_of(confluence).queued_now
        assert queued is not None
        assert queued <= small.queue_capacity
    done = run_of(confluence).tables["app", "busy"]
    assert done.accepted + done.rejected_queue_full == writes
    assert done.accepted == done.stored + done.lost_shutdown + done.lost_store_failed
