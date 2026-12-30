# Copyright 2026 Steven Cutting
"""Surface HostLog: what the client writes to the host's logs."""

import logging
import socket
import sys
import threading
import time
import uuid
from collections.abc import Callable, Mapping
from contextlib import suppress
from datetime import timedelta
from pathlib import Path

import pytest
from receiver import Receiver
from support import Event, Org, offline, online, run_of, stored, transect_records, until
from transectpy import LOGGER_NAME, ClientClosedError, Config, Confluence, Fake, Table


def test_the_logger_has_no_handler_not_even_a_null_one() -> None:
    """StandardFacade (ticket 38, "NullHandler")."""
    assert LOGGER_NAME == "transectpy"
    assert logging.getLogger(LOGGER_NAME).handlers == []


def test_the_first_loss_of_a_kind_is_logged_at_once_and_its_total_at_the_end(
    confluence: Confluence, plain: Table[Event, None], caplog: pytest.LogCaptureFixture
) -> None:
    """OnsetThenTotal: OpenFailureEpisode, LogOnset, CountIntoEpisode, LogTotal."""
    with confluence.establish(Fake()) as run, confluence.get_client() as client:
        for _ in range(3):
            client.write(plain, {"name": "n"})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]
        (onset,) = transect_records(caplog)
        assert onset["levelno"] == logging.WARNING
        assert named(onset) == {
            "transect_event": "table_failure",
            "transect_run_id": run.id,
            "transect_namespace": "app",
            "transect_table": "plain",
            "transect_kind": "invalid",
            "transect_phase": "onset",
            "transect_count": 1,
        }
    _, total = transect_records(caplog)
    assert (total["transect_phase"], total["transect_count"]) == ("total", 3)


def test_each_kind_and_table_has_its_own_pair(
    confluence: Confluence, plain: Table[Event, None], caplog: pytest.LogCaptureFixture
) -> None:
    """OnsetThenTotal: two tables and two kinds."""
    other = confluence.time_series(Event, namespace="app", name="other", tenant=None)
    row: Event = {"name": "n", "size": 1}
    with confluence.establish(Fake()), confluence.get_client() as client:
        client.write(plain, {"name": "n"})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]
        client.write(other, {"name": "n"})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]
        client.write(plain, row, tenant={"org": "o"})  # type: ignore[arg-type]  # pyright: ignore[reportCallIssue]
    seen = sorted(
        (str(r["transect_table"]), str(r["transect_kind"]), str(r["transect_phase"]))
        for r in transect_records(caplog)
    )
    assert seen == [
        ("other", "invalid", "onset"),
        ("other", "invalid", "total"),
        ("plain", "invalid", "onset"),
        ("plain", "invalid", "total"),
        ("plain", "tenant_dropped", "onset"),
        ("plain", "tenant_dropped", "total"),
    ]


def test_unattributed_rows_and_the_four_discards_are_counted_and_not_logged(
    confluence: Confluence, plain: Table[Event, None], caplog: pytest.LogCaptureFixture
) -> None:
    """Open question 22, accepted for the MVP.

    A write as a run ends is driven in the core's tests: nothing in Python can hold an end.
    """
    scoped = confluence.time_series(Event, namespace="app", name="scoped", tenant=Org)
    foreign = Confluence().time_series(Event, namespace="app", name="plain", tenant=None)
    row: Event = {"name": "n", "size": 1}
    with confluence.get_client() as client:
        client.write(plain, row)
        with confluence.establish(Fake()):
            client.write(foreign, row)
            client.write(scoped, row)  # type: ignore[call-overload]  # pyright: ignore[reportCallIssue]
    with pytest.raises(ClientClosedError):
        client.write(plain, row)
    counted = confluence.diagnostics()
    assert (
        counted.discarded_not_established,
        counted.discarded_foreign_table,
        counted.discarded_client_closed,
        run_of(confluence).tables["app", "scoped"].unattributed,
    ) == (1, 1, 1, 1)
    assert transect_records(caplog) == []


def test_failed_pushes_get_one_record_at_the_first_and_one_total(
    root: Path, small: Config, caplog: pytest.LogCaptureFixture
) -> None:
    """FailPush, ReportFailedPushesAtEnd. The final push never succeeds."""
    confluence = Confluence(small)
    plain = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    reporter = offline(root, final_push=True)
    with confluence.establish(reporter), confluence.get_client() as client:
        client.write(plain, {"name": "n", "size": 1})
        until(lambda: stored(confluence))
    # The end took its whole limit, so its last record can come just after the block.
    until(lambda: len(transect_records(caplog)) == len(["onset", "total"]))
    pushes = [r for r in transect_records(caplog) if r["transect_event"] == "failed_push"]
    assert [r["transect_phase"] for r in pushes] == ["onset", "total"]
    assert pushes[0]["transect_count"] == 1


def test_a_refused_file_is_logged_when_the_refusal_arrives(
    confluence: Confluence,
    plain: Table[Event, None],
    root: Path,
    receiver: Receiver,
    caplog: pytest.LogCaptureFixture,
) -> None:
    """RefuseFile: the record gives the run, the file number and the reason, cut at 200.

    It gives no number of rows. They are counted and logged as lost when the file is deleted.
    """
    receiver.refuse_next("x" * 300)
    with (
        confluence.establish(online(root, receiver)) as run,
        confluence.get_client() as client,
    ):
        client.write(plain, {"name": "n", "size": 1})
    (refused,) = [r for r in transect_records(caplog) if r["transect_event"] == "refused_file"]
    assert (
        refused["transect_source_run_id"],
        refused["transect_file_number"],
        refused["transect_reason"],
    ) == (run.id, 1, "x" * 200)
    assert "transect_rows_lost" not in refused
    kinds = [
        (r["transect_kind"], r["transect_phase"])
        for r in transect_records(caplog)
        if r["transect_event"] == "table_failure"
    ]
    assert kinds == [("after_store", "onset"), ("after_store", "total")]


def test_a_burst_logs_its_losses_once_each(
    root: Path, small: Config, caplog: pytest.LogCaptureFixture
) -> None:
    """A task that writes at full speed: thousands of losses, a handful of records."""
    confluence = Confluence(small)
    plain = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
    with confluence.establish(offline(root)), confluence.get_client() as client:
        for size in range(100_000):
            client.write(plain, {"name": "n", "size": size})

    def phases() -> list[object]:
        full = [r for r in transect_records(caplog) if r.get("transect_kind") == "queue_full"]
        return [r["transect_phase"] for r in full]

    until(lambda: phases() == ["onset", "total"])
    assert len(transect_records(caplog)) <= 2 * 4


def named(record: Mapping[str, object]) -> Mapping[str, object]:
    """Give the fields that the client set."""
    return {k: v for k, v in record.items() if k.startswith("transect_")}


def test_an_unreadable_file_is_counted_logged_and_deleted(
    confluence: Confluence, root: Path, caplog: pytest.LogCaptureFixture
) -> None:
    """HostLog: the record names the run and the number in the file's name, and says why."""
    source = str(uuid.uuid4())
    file = root / f"{source}.00000003.duckdb"
    root.mkdir()
    file.write_bytes(b"not a database" * 2_000)
    with confluence.establish(offline(root)) as run:
        until(lambda: run_of(confluence).unreadable_databases == 1)
    until(lambda: transect_records(caplog) != [])
    (record,) = transect_records(caplog)
    assert named(record) == {
        "transect_event": "unreadable_file",
        "transect_run_id": run.id,
        "transect_source_run_id": source,
        "transect_file_number": 3,
        "transect_reason": record["transect_reason"],
    }
    assert isinstance(record["transect_reason"], str)
    assert not file.exists()


def test_a_leftover_lost_at_a_disk_limit_is_counted_and_logged(
    confluence: Confluence, plain: Table[Event, None], root: Path, caplog: pytest.LogCaptureFixture
) -> None:
    """HostLog: the rows are another run's, so they are in no counter of a table."""
    with confluence.establish(offline(root)) as first, confluence.get_client() as client:
        client.write(plain, {"name": "n", "size": 1})
    # Less than the smallest database file.
    tight = Confluence(Config(run_disk_limit=500_000, root_disk_limit=500_000))
    with tight.establish(offline(root)) as run:
        until(lambda: run_of(tight).swept_rows_lost == 1)
    until(lambda: transect_records(caplog) != [])
    (record,) = transect_records(caplog)
    assert named(record) == {
        "transect_event": "swept_file_lost",
        "transect_run_id": run.id,
        "transect_source_run_id": first.id,
        "transect_tables": ["app.plain"],
        "transect_rows_lost": 1,
    }


def test_a_production_run_logs_a_refused_row_during_the_run(
    confluence: Confluence,
    plain: Table[Event, None],
    root: Path,
    caplog: pytest.LogCaptureFixture,
) -> None:
    """LogOnset: at once, on a thread of the client's own."""
    with confluence.establish(offline(root)), confluence.get_client() as client:
        client.write(plain, {"name": "n"})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]
        until(lambda: [r["transect_phase"] for r in transect_records(caplog)] == ["onset"])


def test_runs_that_do_not_understand_each_other_say_so_once(
    confluence: Confluence, root: Path, caplog: pytest.LogCaptureFixture
) -> None:
    """Decision 0014: ``broken_connection`` has a reason, and no count and no total."""

    def broken() -> list[Mapping[str, object]]:
        return [r for r in transect_records(caplog) if r["transect_event"] == "broken_connection"]

    with confluence.establish(offline(root)) as run:
        until(lambda: run_of(confluence).role == "writer")
        for _ in range(2):
            with socket.socket(socket.AF_UNIX) as stranger:
                stranger.connect(str(root / "writer.sock"))
                stranger.sendall(b"\xff" * 64)
                # The writer hangs up, and may do so before it has read every byte.
                with suppress(ConnectionResetError):
                    assert stranger.recv(1) == b""
        until(lambda: broken() != [])
    (record,) = broken()
    assert named(record) == {
        "transect_event": "broken_connection",
        "transect_run_id": run.id,
        "transect_reason": record["transect_reason"],
    }
    assert isinstance(record["transect_reason"], str)
    assert record["levelno"] == logging.WARNING


class Handler(logging.Handler):
    """A host's handler that does what a test says."""

    def __init__(self, act: Callable[[], object]) -> None:
        """Act on every record."""
        super().__init__()
        self._act = act

    def emit(self, record: logging.LogRecord) -> None:  # noqa: ARG002 -- the base class names it.
        """Act."""
        self._act()

    def __enter__(self) -> None:
        """Listen to the client."""
        logging.getLogger(LOGGER_NAME).addHandler(self)

    def __exit__(self, *_raised: object) -> None:
        """Stop listening."""
        logging.getLogger(LOGGER_NAME).removeHandler(self)


def test_a_handler_that_raises_stops_neither_a_write_nor_an_end(
    confluence: Confluence, plain: Table[Event, None], root: Path
) -> None:
    """NeverFailsNeverBlocks: what a host's handler raises is not a write's."""
    calls: list[None] = []

    def fail() -> None:
        calls.append(None)
        msg = "the host's handler"
        raise OSError(msg)

    with Handler(fail), confluence.establish(offline(root)), confluence.get_client() as client:
        client.write(plain, {"name": "n"})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]
        client.write(plain, {"name": "n", "size": 1})
    _onset, _total = calls
    assert run_of(confluence).stored_position == 1


def test_a_handler_that_raises_does_not_replace_the_hosts_error(
    confluence: Confluence, plain: Table[Event, None], root: Path
) -> None:
    """The error of the block comes out with its cause, whatever a handler does at the end."""
    cause = KeyError("the cause")
    error = ValueError("the host's own")

    def fail() -> None:
        raise OSError

    def work() -> None:
        with confluence.establish(offline(root)), confluence.get_client() as client:
            client.write(plain, {"name": "n"})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]
            raise error from cause

    with Handler(fail), pytest.raises(ValueError, match="the host's own") as raised:
        work()
    assert raised.value is error
    assert (error.__cause__, error.__context__) == (cause, None)


def test_a_handler_that_blocks_holds_neither_a_write_nor_the_end(
    root: Path, small: Config, caplog: pytest.LogCaptureFixture
) -> None:
    """NeverFailsNeverBlocks; BoundedEndOfEstablish: nothing of the host's waits for its handlers.

    The final push never succeeds, so the run's own end takes the whole second of the limit, and
    the handler gets next to none after it. The handler lets go by itself, so that a client
    that does wait fails this test.
    """
    confluence = Confluence(small)
    tables = [
        confluence.time_series(Event, namespace="app", name=name, tenant=None)
        for name in ("one", "two")
    ]
    entered, release = threading.Event(), threading.Event()

    def block() -> None:
        entered.set()
        release.wait(10)

    with Handler(block):
        with confluence.establish(offline(root, final_push=True)):
            with confluence.get_client() as client:
                start = time.monotonic()
                client.write(tables[0], {"name": "n", "size": 1})
                client.write(tables[0], {"name": "n"})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]
                assert entered.wait(10)
                client.write(tables[1], {"name": "n"})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]
                assert timedelta(seconds=time.monotonic() - start) < timedelta(seconds=2.5)
            until(lambda: stored(confluence))
            start = time.monotonic()
        assert timedelta(seconds=time.monotonic() - start) < timedelta(seconds=1.3)
        release.set()

    def phases() -> list[str]:
        losses = [r for r in transect_records(caplog) if r["transect_event"] == "table_failure"]
        return sorted(str(r["transect_phase"]) for r in losses)

    until(lambda: phases() == ["onset", "onset", "total", "total"])


def test_a_handler_that_ends_its_thread_does_not_end_the_logging(
    confluence: Confluence, plain: Table[Event, None], root: Path
) -> None:
    """OnsetThenTotal: a ``SystemExit`` on the client's own thread has nobody to reach."""
    calls: list[None] = []

    def leave() -> None:
        calls.append(None)
        sys.exit()

    with Handler(leave), confluence.establish(offline(root)), confluence.get_client() as client:
        client.write(plain, {"name": "n"})  # type: ignore[call-overload]  # pyright: ignore[reportArgumentType, reportCallIssue]
    until(lambda: len(calls) == len(["onset", "total"]))
