# Copyright 2026 Steven Cutting
"""Core warning episodes reach the host's logging configuration."""

from __future__ import annotations

import logging
import subprocess
import sys
import textwrap
import threading
import time
from typing import TypedDict

import pytest
from transectpy import Config, Confluence, Fake


class Row(TypedDict):
    """A row whose text can exceed the configured byte limit."""

    value: str


class Observed(logging.Handler):
    """Signal when the handler ran on the delivery daemon."""

    def __init__(self) -> None:
        """Allocate the signal before installing the handler."""
        super().__init__()
        self.on_daemon = threading.Event()
        self.inner = Confluence()

    def emit(self, record: logging.LogRecord) -> None:
        """Record delivery before the establish block ends."""
        if record.name == "transectpy" and threading.current_thread().daemon:
            # A host handler can reenter end-of-establish while delivery is in flight.
            with self.inner.establish(Fake()) as nested:
                assert nested.id
            self.on_daemon.set()


def test_host_log_drains_episode_at_end(caplog: pytest.LogCaptureFixture) -> None:
    """Onset arrives on the daemon, and the total is visible immediately on exit."""
    conf = Confluence(Config(max_row_size=1))
    table = conf.time_series(Row, namespace="logs", name="rows", tenant=None)
    observer = Observed()
    logger = logging.getLogger("transectpy")
    assert logger.handlers == []
    logger.addHandler(observer)
    try:
        with conf.establish(Fake()), conf.get_client() as client:
            client.write(table, Row(value="long"))
            assert observer.on_daemon.wait(timeout=3)
            client.write(table, Row(value="also long"))
    finally:
        logger.removeHandler(observer)
    records = [rec for rec in caplog.records if rec.name == "transectpy"]
    assert [rec.levelno for rec in records] == [logging.WARNING, logging.WARNING]
    fields = [vars(rec) for rec in records]
    assert [f["event"] for f in fields] == ["transect.loss.onset", "transect.loss.total"]
    assert [f["count"] for f in fields] == [1, 2]
    assert [f["phase"] for f in fields] == ["onset", "total"]
    assert all(f["namespace"] == "logs" and f["table_name"] == "rows" for f in fields)


def test_system_exit_in_host_handler_preserves_delivery_and_prompt_exit(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """The next record reaches the host even when the first handler call exits."""
    events: list[str] = []
    errors: list[BaseException] = []

    class ExitOnce(logging.Handler):
        def emit(self, record: logging.LogRecord) -> None:
            events.append(vars(record)["event"])
            if len(events) == 1:
                raise SystemExit(23)

    monkeypatch.setattr(sys, "excepthook", lambda _kind, error, _tb: errors.append(error))
    logger = logging.getLogger("transectpy")
    handler = ExitOnce()
    logger.addHandler(handler)
    try:
        conf = Confluence(Config(max_row_size=1, shutdown_timeout=5))
        table = conf.time_series(Row, namespace="logs", name="rows", tenant=None)
        with conf.establish(Fake()), conf.get_client() as client:
            client.write(table, Row(value="long"))
        assert events == ["transect.loss.onset", "transect.loss.total"]
        assert len(errors) == 1
        assert isinstance(errors[0], SystemExit)
        with conf.establish(Fake()):
            start = time.monotonic()
        assert time.monotonic() - start < 1
    finally:
        logger.removeHandler(handler)


def test_exit_wakes_drains_when_log_delivery_terminates() -> None:
    """Even the host's exception hook can terminate the daemon during a drain."""
    program = """
        import logging
        import sys
        import time
        from typing import TypedDict
        from transectpy import Config, Confluence, Fake

        class Row(TypedDict):
            value: str

        class Raise(logging.Handler):
            def emit(self, record):
                raise RuntimeError("handler failed")

        def terminate(*args):
            sys.excepthook = sys.__excepthook__
            raise SystemExit

        logging.getLogger("transectpy").addHandler(Raise())
        sys.excepthook = terminate
        conf = Confluence(Config(max_row_size=1, shutdown_timeout=5))
        table = conf.time_series(Row, namespace="logs", name="rows", tenant=None)
        with conf.establish(Fake()), conf.get_client() as client:
            client.write(table, {"value": "long"})
            start = time.monotonic()
        assert time.monotonic() - start < 1
        with conf.establish(Fake()):
            start = time.monotonic()
        assert time.monotonic() - start < 1
    """
    subprocess.run(  # noqa: S603 -- isolate a deliberately terminated delivery daemon.
        [sys.executable, "-c", textwrap.dedent(program)], check=True, timeout=8
    )


@pytest.mark.parametrize("inflight", [False, True])
def test_blocked_host_handler_cannot_hold_the_end(*, inflight: bool) -> None:
    """Bound exit with a stuck onset or with a handler first blocked by the total."""
    entered = threading.Event()
    onset_seen = threading.Event()
    release = threading.Event()
    total_seen = threading.Event()

    class Hold(logging.Handler):
        def emit(self, record: logging.LogRecord) -> None:
            onset = vars(record)["event"] == "transect.loss.onset"
            if onset:
                onset_seen.set()
            if inflight == onset:
                entered.set()
                release.wait(timeout=2)
            if not onset:
                total_seen.set()

    budget = 0.15
    conf = Confluence(Config(max_row_size=1, shutdown_timeout=budget))
    table = conf.time_series(Row, namespace="logs", name="rows", tenant=None)
    logger = logging.getLogger("transectpy")
    handler = Hold()
    logger.addHandler(handler)
    try:
        with conf.establish(Fake()), conf.get_client() as client:
            client.write(table, Row(value="long"))
            assert onset_seen.wait(timeout=2)
            start = time.monotonic()
        elapsed = time.monotonic() - start
        assert entered.is_set()
        assert elapsed < budget + 0.5
        assert not total_seen.is_set()
        release.set()
        assert total_seen.wait(timeout=2)
    finally:
        release.set()
        logger.removeHandler(handler)


@pytest.mark.parametrize("inflight", [False, True])
def test_exit_stops_daemon_and_drops_late_records(*, inflight: bool) -> None:
    """A host exit hook can run after delivery stops without waking a thread."""
    program = """
        import atexit
        import logging
        import os
        import sys
        import threading
        from typing import TypedDict

        def daemon_alive():
            return any(t.name == "transectpy-log" for t in threading.enumerate())

        inflight = sys.argv[1] == "True"
        entered, resume = threading.Event(), threading.Event()

        class Hold(logging.Handler):
            def emit(self, record):
                entered.set()
                resume.wait()

        def late_host_hook():
            if not inflight and daemon_alive():
                os._exit(10)
            if inflight:
                # This exit must complete even while a host handler awaits this hook.
                try:
                    pending.__exit__(None, None, None)
                finally:
                    resume.set()
            with conf.establish(Fake()), conf.get_client() as client:
                client.write(table, {"value": "over limit"})
            if not inflight and daemon_alive():
                os._exit(11)

        atexit.register(late_host_hook)
        from transectpy import Config, Confluence, Fake

        class Row(TypedDict):
            value: str

        assert not daemon_alive()
        conf = Confluence(Config(max_row_size=1))
        table = conf.time_series(Row, namespace="logs", name="rows", tenant=None)
        assert daemon_alive()
        if inflight:
            logging.getLogger("transectpy").addHandler(Hold())
            pending = conf.establish(Fake())
            pending.__enter__()
            with conf.get_client() as client:
                client.write(table, {"value": "over limit"})
            assert entered.wait(timeout=2)
    """
    finished = subprocess.run(  # noqa: S603 -- run this fixed fixture with the test interpreter.
        [sys.executable, "-c", textwrap.dedent(program), str(inflight)],
        check=True,
        capture_output=True,
        timeout=5,
    )
    assert finished.stderr == b""
