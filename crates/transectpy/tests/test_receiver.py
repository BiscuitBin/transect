# Copyright 2026 Steven Cutting
"""The loopback receiver reads the versioned contract, including future multi-run files."""

from __future__ import annotations

import json
from contextlib import closing
from dataclasses import asdict
from datetime import UTC, datetime
from http import HTTPStatus
from http.client import HTTPConnection, RemoteDisconnected
from typing import TYPE_CHECKING

import duckdb
import pytest
from receiver import Receiver
from receiver_layout import ReceivedRow

if TYPE_CHECKING:
    from pathlib import Path

_RUN = "0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17"
_OTHER = "0192f3a0-9100-7a00-8001-2b4c6d8e0f10"
_TYPE = "application/vnd.transect.duckdb; version=1"
_NEWEST = 5


def _metadata(db: duckdb.DuckDBPyConnection, number: int) -> None:
    db.execute("""
        CREATE SCHEMA transect;
        CREATE TABLE transect.file(file_number BIGINT, run_id VARCHAR, layout_version INTEGER);
        CREATE TABLE transect.tables(name VARCHAR, definition VARCHAR, namespace VARCHAR);
        CREATE TABLE transect.producers(
            service VARCHAR, pid BIGINT, future VARCHAR, run_id VARCHAR, host VARCHAR,
            process VARCHAR, parent_run_id VARCHAR
        );
        CREATE TABLE transect.future(extra VARCHAR);
    """)
    db.execute("INSERT INTO transect.file VALUES (?, ?, 1)", [number, _RUN])


def _fixture(path: Path, number: int = 1, position: int = _NEWEST) -> None:
    definition = {
        "kind": "keyed_state",
        "tenant_scope": "tenant_scoped",
        "tenant_levels": ["org", "env"],
        "columns": [{"name": "job", "type": "integer", "required": True}],
        "key": ["job"],
        "component": {"name": "acme", "version": None, "future": True},
    }
    with duckdb.connect(str(path)) as db:
        _metadata(db, number)
        db.execute("""
            CREATE SCHEMA "select";
            CREATE TABLE "select"."group"(
                _transect_tenant STRUCT(org VARCHAR, env VARCHAR), job BIGINT,
                _transect_position BIGINT, _transect_observed_time TIMESTAMP,
                _transect_attribution VARCHAR, _transect_future BIGINT, _transect_run_id VARCHAR
            )
        """)
        db.execute(
            "INSERT INTO transect.tables VALUES ('group', ?, 'select')", [json.dumps(definition)]
        )
        db.execute(
            "INSERT INTO transect.producers VALUES (?, NULL, '', ?, NULL, NULL, NULL)",
            ["s" * 300, _RUN],
        )
        db.execute(
            "INSERT INTO transect.producers VALUES ('task', 1, '', ?, NULL, NULL, ?)",
            [_OTHER, _RUN],
        )
        db.execute(
            """INSERT INTO "select"."group" VALUES (struct_pack(org := 'acme', env := 'prod'), 7,
                ?, make_timestamp(123), 'attributed', 1, ?)""",
            [position, _OTHER],
        )


def _post(
    rx: Receiver, path: Path, number: int | str = 1, media: str = _TYPE
) -> tuple[int, object]:
    with closing(HTTPConnection(rx.endpoint.removeprefix("http://"), timeout=5)) as http:
        with path.open("rb") as body:
            http.request(
                "POST",
                f"/v1/runs/{_RUN}/files/{number}",
                body,
                {
                    "Content-Type": media,
                    "Content-Length": str(path.stat().st_size),
                },
            )
        reply = http.getresponse()
        return reply.status, json.loads(reply.read())


def test_future_producers_and_latest_keyed_value_within_run(tmp_path: Path) -> None:
    """A keyed slot belongs to its row's producer and highest position wins across files."""
    later, earlier = tmp_path / "later.db", tmp_path / "earlier.db"
    independent = tmp_path / "independent.db"
    _fixture(later, number=2)
    _fixture(earlier, position=1)
    _fixture(independent, number=3, position=1)
    with duckdb.connect(str(independent)) as db:
        db.execute("""UPDATE "select"."group" SET _transect_run_id=?""", [_RUN])
    with Receiver(tmp_path / "received") as rx:
        assert _post(rx, later, 2) == (
            HTTPStatus.OK,
            {"confirmed": True, "run_id": _RUN, "file": 2},
        )
        assert _post(rx, earlier, "0001")[0] == HTTPStatus.OK
        assert _post(rx, independent, 3)[0] == HTTPStatus.OK
        stored = rx.files[_RUN, 2]
        assert set(stored.producers) == {_RUN, _OTHER}
        assert stored.producers[_OTHER]["parent_run_id"] == _RUN
        table = ("select", "group")
        assert stored.definitions[table]["tenant_levels"] == ["org", "env"]
        assert asdict(next(stored.rows())) == {
            "table": table,
            "run_id": _OTHER,
            "position": 5,
            "observed_time": 123,
            "attribution": "attributed",
            "tenant": {"org": "acme", "env": "prod"},
            "values": {"job": 7},
        }
        latest = rx.latest()
        assert latest[_OTHER, table, ("acme", "prod"), (7,)].position == _NEWEST
        assert latest[_RUN, table, ("acme", "prod"), (7,)].position == 1
        assert not rx.failures


@pytest.mark.parametrize("unattributed", [False, True])
def test_duplicate_keyed_slot_in_one_file_is_a_test_failure(
    tmp_path: Path, *, unattributed: bool
) -> None:
    """Both a resolved tenant and NULL identify a single slot for the run and key."""
    file = tmp_path / "slots.db"
    _fixture(file)
    with duckdb.connect(str(file)) as db:
        if unattributed:
            db.execute("""UPDATE "select"."group"
                SET _transect_tenant=NULL, _transect_attribution='unattributed'""")
        db.execute("""INSERT INTO "select"."group"
            SELECT * REPLACE (8 AS _transect_position) FROM "select"."group" """)
    with Receiver(tmp_path / "received") as rx:
        assert _post(rx, file)[0] == HTTPStatus.OK
        assert len(rx.failures) == 1
        assert "duplicate keyed slot" in rx.failures[0]
        assert _RUN in rx.failures[0]
        assert "group" in rx.failures[0]


@pytest.mark.parametrize(
    "statement",
    [
        "UPDATE transect.file SET layout_version=2",
        "UPDATE transect.file SET file_number=7",
        "UPDATE transect.file SET run_id='wrong'",
        "DROP TABLE transect.producers",
        "INSERT INTO transect.producers SELECT * FROM transect.producers LIMIT 1",
        "UPDATE transect.producers SET service=NULL",
        "UPDATE transect.producers SET run_id=NULL",
        """UPDATE "select"."group" SET _transect_run_id=NULL""",
        """UPDATE "select"."group" SET _transect_run_id='unknown'""",
        """UPDATE transect.tables SET definition='{}'""",
        """UPDATE transect.tables SET definition='{"component":null}'""",
        """ALTER TABLE "select"."group" DROP COLUMN job""",
        """UPDATE transect.tables SET definition='{"component":false}'""",
        """UPDATE transect.tables SET definition='{"component":{"name":"missing-version"}}'""",
    ],
)
def test_broken_layout_answers_500_and_records_failure(tmp_path: Path, statement: str) -> None:
    """Malformed files remain retryable and leave evidence for the done check."""
    path = tmp_path / "broken.db"
    _fixture(path)
    with duckdb.connect(str(path)) as db:
        db.execute(statement)
    with Receiver(tmp_path / "received") as rx:
        assert _post(rx, path)[0] == HTTPStatus.INTERNAL_SERVER_ERROR
        assert rx.failures
        assert not rx.files


def test_a_namespace_can_match_the_uploaded_database_name(tmp_path: Path) -> None:
    """An application's legal namespace can also be the staging file's catalog name."""
    file = tmp_path / "payload.db"
    _fixture(file)
    with duckdb.connect(str(file)) as db:
        db.execute("""
            CREATE SCHEMA upload;
            CREATE TABLE upload."group" AS SELECT * FROM "select"."group";
            UPDATE transect.tables SET namespace='upload'
        """)
    with Receiver(tmp_path / "received") as rx:
        assert _post(rx, file)[0] == HTTPStatus.OK
        assert next(rx.files[_RUN, 1].rows()).table == ("upload", "group")


def test_confirmation_waits_for_the_whole_body(tmp_path: Path) -> None:
    """A second complete upload can finish while the first still lacks its final byte."""
    file = tmp_path / "payload.db"
    _fixture(file)
    body = file.read_bytes()
    with (
        Receiver(tmp_path / "received") as rx,
        closing(HTTPConnection(rx.endpoint.removeprefix("http://"), timeout=5)) as partial,
    ):
        partial.putrequest("POST", f"/v1/runs/{_RUN}/files/1")
        partial.putheader("Content-Type", _TYPE)
        partial.putheader("Content-Length", str(len(body)))
        partial.endheaders(body[:-1])
        assert _post(rx, file)[0] == HTTPStatus.OK
        assert len(rx.pushes) == 1
        assert not rx.pushes[0].repeat
        partial.send(body[-1:])
        response = partial.getresponse()
        assert response.status == HTTPStatus.OK
        assert json.loads(response.read()) == {"confirmed": True, "run_id": _RUN, "file": 1}
        assert rx.pushes[-1].repeat
        assert rx.files[_RUN, 1].path.read_bytes() == body
        assert not rx.failures


@pytest.mark.parametrize(
    "change",
    [
        """UPDATE "select"."group" SET job=84""",
        "INSERT INTO transect.future VALUES ('changed bytes without changing the rows')",
    ],
)
def test_unknown_format_and_conflicting_repeat(tmp_path: Path, change: str) -> None:
    """Identical repeats are confirmed and changed bytes never overwrite the first copy."""
    path = tmp_path / "payload.db"
    _fixture(path)
    with Receiver(tmp_path / "received") as rx:
        assert (
            _post(rx, path, media="application/octet-stream")[0]
            == HTTPStatus.UNSUPPORTED_MEDIA_TYPE
        )
        rx.fault("lose", once=True)
        with pytest.raises(RemoteDisconnected):
            _post(rx, path)
        assert _post(rx, path)[0] == HTTPStatus.OK
        assert rx.pushes[-1].repeat
        assert not rx.failures
        with duckdb.connect(str(path)) as db:
            db.execute(change)
        assert _post(rx, path)[0] == HTTPStatus.OK
        assert next(rx.files[_RUN, 1].rows()).values == {"job": 7}
        assert len(rx.files) == 1
        assert "SHA-256" in rx.failures[0]
        assert any("rows differ" in failure for failure in rx.failures) == change.startswith(
            "UPDATE"
        )


def _billing_example(path: Path) -> None:
    """The exact first file from tickets 40 and 43, including the two replaced positions."""
    common = {
        "tenant_scope": "tenant_scoped",
        "kind": "time_series",
        "component": {"name": "acme_http_client", "version": "2.3.1"},
        "tenant_levels": ["org", "env"],
        "columns": [
            {"name": "path", "type": "text", "required": True},
            {"name": "status", "type": "integer", "required": True},
            {"name": "ms", "type": "float", "required": False},
        ],
        "key": [],
    }
    state = common | {
        "kind": "keyed_state",
        "component": None,
        "tenant_levels": ["org"],
        "key": ["job"],
        "columns": [
            {"name": "job", "type": "integer", "required": True},
            {"name": "status", "type": "text", "required": True},
        ],
    }
    with duckdb.connect(str(path)) as db:
        _metadata(db, 1)
        db.execute(
            """
            INSERT INTO transect.producers VALUES ('billing-worker',4821,'',?,
            'billing-worker-7c9f8b-xk2pq','ingest_task',?)
        """,
            [_RUN, _OTHER],
        )
        db.executemany(
            "INSERT INTO transect.tables VALUES (?, ?, 'ops')",
            [
                ("request_log", json.dumps(common)),
                ("job_state", json.dumps(state)),
            ],
        )
        db.execute("""
            CREATE SCHEMA ops;
            CREATE TABLE ops.request_log(
                _transect_run_id VARCHAR, _transect_position BIGINT,
                _transect_observed_time TIMESTAMP, _transect_attribution VARCHAR,
                _transect_tenant STRUCT(org VARCHAR, env VARCHAR),
                path VARCHAR, status BIGINT, ms DOUBLE
            );
            CREATE TABLE ops.job_state(
                _transect_run_id VARCHAR, _transect_position BIGINT,
                _transect_observed_time TIMESTAMP, _transect_attribution VARCHAR,
                _transect_tenant STRUCT(org VARCHAR), job BIGINT, status VARCHAR
            );
        """)
        db.execute(
            """INSERT INTO ops.request_log VALUES
            (?,1,'2026-12-08 10:00:00.10','attributed',{'org':'acme','env':'prod'},'/a',200,12.5),
            (?,2,'2026-12-08 10:00:00.31','unattributed',NULL,'/b',500,NULL)""",
            [_RUN, _RUN],
        )
        db.execute(
            """INSERT INTO ops.job_state VALUES
            (?,5,'2026-12-08 10:00:01.02','attributed',{'org':'acme'},7,'done')""",
            [_RUN],
        )


def test_billing_worker_repeats_the_first_file_after_losing_confirmation(tmp_path: Path) -> None:
    """The handover and producer examples describe the same session and three physical rows."""
    file = tmp_path / "00000001.duckdb"
    _billing_example(file)
    request, state = ("ops", "request_log"), ("ops", "job_state")
    ten = int(datetime(2026, 12, 8, 10, tzinfo=UTC).timestamp()) * 1_000_000
    with Receiver(tmp_path / "received") as rx:
        rx.fault("lose", once=True)
        with pytest.raises(RemoteDisconnected):
            _post(rx, file)
        assert _post(rx, file) == (HTTPStatus.OK, {"confirmed": True, "run_id": _RUN, "file": 1})
        assert [(p.key, p.repeat) for p in rx.pushes] == [((_RUN, 1), False), ((_RUN, 1), True)]
        first = rx.files[_RUN, 1]
        assert first.producers == {
            _RUN: {
                "run_id": _RUN,
                "service": "billing-worker",
                "host": "billing-worker-7c9f8b-xk2pq",
                "process": "ingest_task",
                "pid": 4821,
                "parent_run_id": _OTHER,
            }
        }
        assert first.definitions[request]["component"] == {
            "name": "acme_http_client",
            "version": "2.3.1",
        }
        assert first.definitions[request]["tenant_levels"] == ["org", "env"]
        assert first.definitions[state]["component"] is None
        final_job = ReceivedRow(
            state,
            _RUN,
            5,
            ten + 1_020_000,
            "attributed",
            {"org": "acme"},
            {"job": 7, "status": "done"},
        )
        assert sorted(first.rows(), key=lambda r: r.position) == [
            ReceivedRow(
                request,
                _RUN,
                1,
                ten + 100_000,
                "attributed",
                {"org": "acme", "env": "prod"},
                {"path": "/a", "status": 200, "ms": 12.5},
            ),
            ReceivedRow(
                request,
                _RUN,
                2,
                ten + 310_000,
                "unattributed",
                None,
                {"path": "/b", "status": 500, "ms": None},
            ),
            final_job,
        ]
        assert rx.latest() == {(_RUN, state, ("acme",), (7,)): final_job}
        assert not rx.failures
