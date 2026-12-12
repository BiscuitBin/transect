# Copyright 2026 Steven Cutting
"""A Python host writes and confirms a real file over loopback at run shutdown."""

from __future__ import annotations

import json
import os
import socket
import time
from concurrent.futures import ThreadPoolExecutor
from datetime import UTC, datetime
from http.client import parse_headers
from types import SimpleNamespace
from typing import TYPE_CHECKING, TypedDict
from uuid import UUID

import duckdb
import pytest
from transectpy import Component, Config, Confluence, Fake, Json, Producer, Production

if TYPE_CHECKING:
    from pathlib import Path


_UUID_VERSION = 7
_PARENT = "0192f3a0-9100-7a00-8001-2b4c6d8e0f10"


class Row(TypedDict):
    """Each Python column type travels through the native writer."""

    ok: bool
    amount: int
    ratio: float
    label: str
    payload: bytes
    at: datetime
    detail: Json


class Scope(TypedDict):
    """Tenant field whose text is stored in a DuckDB STRUCT."""

    org: str


def _receive(listener: socket.socket, target: Path, *, refuse: bool) -> str:
    sock, _ = listener.accept()
    with sock, sock.makefile("rb") as body:
        sock.settimeout(4)
        method, path, version = body.readline().decode("ascii").split()
        run_id = path.split("/")[4]
        assert path == f"/api/v1/runs/{run_id}/files/1"
        assert (method, version) == ("POST", "HTTP/1.1")
        headers = parse_headers(body)
        assert headers["Content-Type"] == "application/vnd.transect.duckdb; version=1"
        length = int(headers["Content-Length"])
        assert target.write_bytes(body.read(length)) == length
        reply = {"file": 1, "run_id": run_id}
        if refuse:
            reply.update(refused=True, reason="test refusal")
        else:
            reply.update(confirmed=True)
        encoded = json.dumps(reply).encode("utf-8")
        status = "422 Unprocessable Entity" if refuse else "200 OK"
        sock.sendall(
            f"HTTP/1.1 {status}\r\nContent-Length: {len(encoded)}\r\n\r\n".encode() + encoded
        )
    return run_id


@pytest.mark.parametrize(
    ("producer", "host", "pid", "refuse"),
    [
        (Producer("tasks"), socket.gethostname(), os.getpid(), False),
        (
            Producer("tasks", host="kiosk", process="jobs", parent_run_id=_PARENT),
            "kiosk",
            os.getpid(),
            False,
        ),
        (Producer("tasks", host=None, pid=None), None, None, True),
    ],
)
def test_final_push_stores_producer_and_typed_row(
    tmp_path: Path, producer: Producer, host: str | None, pid: int | None, *, refuse: bool
) -> None:
    """The Python receiver must run while end waits for its HTTP answer."""
    root, received = tmp_path / "spool", tmp_path / "received.duckdb"
    conf = Confluence()
    table = conf.time_series(
        Row, namespace="tasks", name="events", tenant=Scope, component=Component("runner", "2")
    )
    at = datetime(2020, 10, 12, 15, 30, 59, 123456, tzinfo=UTC)
    row = Row(
        ok=True,
        amount=-11,
        ratio=2.5,
        label="a\0b",
        payload=b"\xff",
        at=at,
        detail=[None, {"x": 7}],
    )
    with (
        socket.create_server(("127.0.0.1", 0)) as listener,
        ThreadPoolExecutor(max_workers=1) as pool,
    ):
        listener.settimeout(4)
        future = pool.submit(_receive, listener, received, refuse=refuse)
        port = listener.getsockname()[1]
        reporter = Production(root, f"http://127.0.0.1:{port}/api/", producer, final_push=True)
        with conf.establish(reporter) as run, conf.get_client(tenant={"org": "x\0y"}) as client:
            client.write(table, row)
        assert future.result(timeout=4) == run.id

    assert UUID(run.id).version == _UUID_VERSION
    assert list(root.iterdir()) == []
    with duckdb.connect(str(received), read_only=True) as db:
        assert db.sql("SELECT * FROM transect.file").fetchall() == [(1, run.id, 1)]
        assert db.sql("SELECT * FROM transect.producers").fetchall() == [
            (run.id, "tasks", host, producer.process, pid, producer.parent_run_id)
        ]
        namespace, name, definition = db.sql("SELECT * FROM transect.tables").fetchall()[0]
        assert (namespace, name) == ("tasks", "events")
        assert json.loads(definition)["component"] == {"name": "runner", "version": "2"}
        assert db.sql("""
            SELECT _transect_run_id, _transect_position, _transect_attribution, _transect_tenant,
                ok, amount, ratio, label, payload, "at", detail
            FROM tasks.events
        """).fetchall() == [
            (
                run.id,
                1,
                "attributed",
                {"org": "x\0y"},
                True,
                -11,
                2.5,
                "a\0b",
                b"\xff",
                at.replace(tzinfo=None),
                '[null,{"x":7}]',
            )
        ]
    snapshot = conf.diagnostics()["run"]
    assert snapshot is not None
    count = snapshot["tables"]["tasks", "events"]
    assert (count["accepted"], count["stored"]) == (1, 1)
    assert count["failures"]["lost_after_store"] == int(refuse)
    assert snapshot["confirmed_position"] == int(not refuse)


@pytest.mark.parametrize(
    ("endpoint", "producer", "field"),
    [
        ("https://localhost", Producer("tasks"), "endpoint"),
        ("http://localhost", Producer(""), "service"),
        ("http://localhost", Producer("tasks", host="\n"), "host"),
        ("http://localhost", Producer("tasks", process=""), "process"),
        ("http://localhost", Producer("tasks", parent_run_id="bad"), "parent_run_id"),
    ],
)
def test_bad_production_settings_refused(
    tmp_path: Path, endpoint: str, producer: Producer, field: str
) -> None:
    """Errors surface at establish before the host enters its run."""
    conf = Confluence()
    with (
        pytest.raises(ValueError, match=field),
        conf.establish(Production(tmp_path, endpoint, producer)),
    ):
        pytest.fail("invalid establish entered")


class _Tick(TypedDict):
    number: int


@pytest.mark.parametrize("body_exception", [None, SystemExit(0), ValueError("host failure")])
def test_end_at_the_limit_preserves_the_block_outcome(
    tmp_path: Path, body_exception: BaseException | None
) -> None:
    """The deadline leaves stored rows for a sweeper and preserves a host exception."""
    budget = 0.3
    tolerance = 0.5
    confluence = Confluence(Config(shutdown_timeout=budget))
    table = confluence.time_series(_Tick, namespace="ops", name="ticks", tenant=None)
    with socket.socket() as unavailable:
        unavailable.bind(("127.0.0.1", 0))
        port = unavailable.getsockname()[1]
        reporter = Production(tmp_path, f"http://127.0.0.1:{port}", Producer("svc"), sweep=True)
        caught = None
        try:
            with confluence.establish(reporter), confluence.get_client() as client:
                client.write(table, _Tick(number=1))
                store_by = time.monotonic() + 3
                while True:
                    active = confluence.diagnostics()["run"]
                    assert active is not None
                    if active["stored_position"] == 1:
                        break
                    assert time.monotonic() < store_by
                    time.sleep(0.001)
                started = time.monotonic()
                if body_exception is not None:
                    raise body_exception
        except (SystemExit, ValueError) as exc:
            caught = exc
        elapsed = time.monotonic() - started
    assert caught is body_exception
    assert budget <= elapsed < budget + tolerance
    assert list(tmp_path.glob("*/*.duckdb"))
    run = confluence.diagnostics()["run"]
    assert run is not None
    assert run["tables"]["ops", "ticks"]["stored"] == 1
    assert run["confirmed_position"] == 0


def test_cleanup_error_keeps_exception_already_leaving_the_block(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """Even an interruption during cleanup leaves the original host exception in force."""

    def interrupted(_deadline: float) -> None:
        raise KeyboardInterrupt

    monkeypatch.setattr("transectpy._logging.drain", interrupted)
    cause = ValueError("task failed")
    error = SystemExit(23)
    with pytest.raises(SystemExit) as caught, Confluence().establish(Fake()):
        raise error from cause
    assert caught.value is error
    assert caught.value.__cause__ is cause


def test_interrupted_deadline_still_ends_the_run(monkeypatch: pytest.MonkeyPatch) -> None:
    """A host keeping its exception alive can immediately establish another run."""
    interruption = KeyboardInterrupt()

    def interrupt() -> float:
        raise interruption

    conf = Confluence()
    original = SystemExit(23)
    with monkeypatch.context() as patch:
        patch.setattr("transectpy._api.time", SimpleNamespace(monotonic=interrupt))
        with pytest.raises(SystemExit) as caught, conf.establish(Fake()):
            raise original
    with conf.establish(Fake()) as next_run:
        assert caught.value is original
        assert next_run.id


def test_normal_block_exit_counts_queued_rows_lost_at_shutdown(tmp_path: Path) -> None:
    """Single-row files keep the writer busy past the short shutdown limit."""
    conf = Confluence(Config(file_max_size=1, shutdown_timeout=0.000_001))
    table = conf.time_series(_Tick, namespace="ops", name="ticks", tenant=None)
    reporter = Production(tmp_path, "http://127.0.0.1:1", Producer("svc"))
    total = 256
    with conf.establish(reporter), conf.get_client() as client:
        for n in range(total):
            client.write(table, _Tick(number=n))
    run = conf.diagnostics()["run"]
    assert run is not None
    counts = run["tables"]["ops", "ticks"]
    lost = counts["failures"]["lost_shutdown"]
    assert lost > 0
    assert counts["accepted"] == counts["stored"] + lost == total
