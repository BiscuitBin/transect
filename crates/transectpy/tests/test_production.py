# Copyright 2026 Steven Cutting
"""A Python host writes and confirms a real file over loopback at run shutdown."""

from __future__ import annotations

import json
import os
import socket
from concurrent.futures import ThreadPoolExecutor
from datetime import UTC, datetime
from http.client import parse_headers
from typing import TYPE_CHECKING, TypedDict
from uuid import UUID

import duckdb
import pytest
from transectpy import Component, Confluence, Json, Producer, Production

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
