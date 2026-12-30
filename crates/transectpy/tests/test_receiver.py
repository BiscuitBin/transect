# Copyright 2026 Steven Cutting
"""The tests' own receiver: it takes a file the client wrote, and none that breaks the contract.

Its answers are those of ticket 45, "The request as chosen".
"""

from collections.abc import Mapping
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from http import HTTPStatus
from http.client import HTTPConnection, RemoteDisconnected
from pathlib import Path
from typing import TypedDict

import pytest
from duckdb_files import change, closed_files
from receiver import Receiver
from support import Event, Org, OrgProject, Setting, SettingKey, offline
from transectpy import Confluence, Json, KeyedTable, Scope, Table

FORMAT = "application/vnd.transect.duckdb; version=1"


class Doc(TypedDict):
    """A row with a json column."""

    doc: Json


@pytest.fixture
def file(
    confluence: Confluence,
    events: Table[Event, OrgProject],
    settings: KeyedTable[SettingKey, Setting, Org],
    org_project: Scope[OrgProject],
    root: Path,
) -> Path:
    """Give a closed file that the client wrote: two events, two settings and a document."""
    docs = confluence.time_series(Doc, namespace="app", name="docs", tenant=None)
    with (
        confluence.establish(offline(root)),
        confluence.get_client(org_project, {"org": "o", "project": "p"}) as client,
    ):
        client.write(events, {"name": "n", "size": 1})
        client.write(events, {"name": "n", "size": 2}, tenant={"org": "o", "project": ""})
        client.write(settings, {"key": "theme"}, {"value": "dark"})
        client.write(settings, {"key": "font"}, {"value": "mono"})
        client.write(docs, {"doc": {"b": [1e300, ' \\" '], "a": {}, "é": None}})
    (written,) = closed_files(root)
    return written


def put(
    receiver: Receiver, path: str, body: bytes, headers: Mapping[str, str]
) -> tuple[int, bytes]:
    """Send a request with these headers and no other but the host's."""
    address = receiver.endpoint.removeprefix("http://")
    with closing(HTTPConnection(address, timeout=10)) as connection:
        connection.putrequest("PUT", path)
        for name, value in headers.items():
            connection.putheader(name, value)
        connection.endheaders(body)
        response = connection.getresponse()
        return response.status, response.read()


def named(file: Path) -> tuple[str, int]:
    """Give the run id and the number in a file's name."""
    run_id, number, _ = file.name.split(".")
    return run_id, int(number)


def push(receiver: Receiver, file: Path) -> tuple[int, bytes]:
    """Push a file as the client does."""
    run_id, number = named(file)
    body = file.read_bytes()
    headers = {"Content-Type": FORMAT, "Content-Length": str(len(body))}
    return put(receiver, f"/v1/runs/{run_id}/files/{number}", body, headers)


def test_a_first_store_and_its_repeats(receiver: Receiver, file: Path) -> None:
    """201, then 200 for the same bytes, whatever became of the first answer."""
    run_id, number = named(file)
    confirmation = f'{{"run_id": "{run_id}", "file": {number}, "confirmed": true}}'.encode()
    receiver.lose_next_confirmation()
    with pytest.raises(RemoteDisconnected):
        push(receiver, file)
    assert [push(receiver, file), push(receiver, file)] == [(200, confirmation)] * 2
    assert [p.status for p in receiver.pushes()] == [201, 200, 200]
    assert len(receiver.files()) == 1


def test_an_answer_waits_until_it_is_let_go(receiver: Receiver, file: Path) -> None:
    """The file is stored meanwhile, and the receiver goes on with other requests."""
    held = receiver.hold_next()
    with ThreadPoolExecutor(1) as pool:
        first = pool.submit(push, receiver, file)
        assert held.arrived.wait(10)
        assert push(receiver, file)[0] == HTTPStatus.OK
        assert not first.done()
        held.let_go.set()
        assert first.result()[0] == HTTPStatus.CREATED
    assert receiver.most_at_once() > 1
    assert {p.size for p in receiver.pushes()} == {file.stat().st_size}


def test_a_fault_stays_until_it_is_cleared(receiver: Receiver, file: Path) -> None:
    """And a refused file is kept apart from those that were stored."""
    receiver.fail_always(HTTPStatus.SERVICE_UNAVAILABLE)
    assert [push(receiver, file)[0] for _ in range(3)] == [HTTPStatus.SERVICE_UNAVAILABLE] * 3
    receiver.fail_always(None)
    receiver.refuse_next("not wanted")
    assert push(receiver, file)[0] == HTTPStatus.UNPROCESSABLE_ENTITY
    assert receiver.files() == []
    assert push(receiver, file)[0] == HTTPStatus.CREATED
    (refused,), (stored,) = receiver.refused(), receiver.files()
    assert refused.read_bytes() == stored.read_bytes() == file.read_bytes()


def test_a_repeat_with_other_bytes_is_refused(receiver: Receiver, file: Path) -> None:
    """422, and the first copy stays."""
    assert push(receiver, file)[0] == HTTPStatus.CREATED
    change(file, "UPDATE app.events SET size = 3")
    status, body = push(receiver, file)
    assert (status, b'"refused": true' in body) == (422, True)
    assert sorted(str(row["size"]) for row in receiver.rows("app", "events")) == ["1", "2"]
    assert len(receiver.failures) == 1
    receiver.failures.clear()


def test_a_request_of_another_form_is_no_push(receiver: Receiver, file: Path) -> None:
    """404 for another path, 411 without a length, and 415 for another format."""
    run_id, number = named(file)
    path = f"/v1/runs/{run_id}/files/{number}"
    form = {"Content-Type": FORMAT, "Content-Length": "1"}
    assert (
        put(receiver, f"/v1/runs/{run_id.upper()}/files/1", b"x", form)[0] == HTTPStatus.NOT_FOUND
    )
    assert put(receiver, path, b"", {"Content-Type": FORMAT})[0] == HTTPStatus.LENGTH_REQUIRED
    later = form | {"Content-Type": FORMAT.replace("1", "2")}
    assert put(receiver, path, b"x", later)[0] == HTTPStatus.UNSUPPORTED_MEDIA_TYPE
    _path, _length, _format = receiver.failures
    assert receiver.pushes() == []
    receiver.failures.clear()


def test_a_body_that_ends_short_is_not_a_push(receiver: Receiver, file: Path) -> None:
    """The file is sent again whole, and is a first store then."""
    run_id, number = named(file)
    body = file.read_bytes()
    address = receiver.endpoint.removeprefix("http://")
    with closing(HTTPConnection(address, timeout=10)) as connection:
        connection.putrequest("PUT", f"/v1/runs/{run_id}/files/{number}")
        connection.putheader("Content-Type", FORMAT)
        connection.putheader("Content-Length", str(len(body)))
        connection.endheaders(body[:-1])
    assert push(receiver, file)[0] == HTTPStatus.CREATED
    assert len(receiver.pushes()) == 1


@pytest.mark.parametrize(
    "statement",
    [
        "UPDATE transect.file SET layout_version = 2",
        "UPDATE transect.file SET file_number = 7",
        "UPDATE transect.file SET run_id = uuid()",
        "INSERT INTO transect.file FROM transect.file",
        "DROP TABLE transect.producers",
        "DELETE FROM transect.producers",
        "INSERT INTO transect.producers FROM transect.producers",
        "UPDATE transect.producers SET service = NULL",
        "ALTER TABLE transect.producers ALTER run_id TYPE VARCHAR",
        "DELETE FROM transect.tables WHERE name = 'events'",
        "INSERT INTO transect.tables FROM transect.tables",
        "UPDATE transect.tables SET definition = NULL",
        "UPDATE transect.tables SET definition = '{}'",
        "UPDATE transect.tables SET definition = replace(definition, ':', ': ')",
        "UPDATE transect.tables SET definition = replace(definition, 'null', 'false')",
        "UPDATE transect.tables SET definition = replace(definition, 'keyed_state', 'other')",
        "UPDATE transect.tables SET definition = replace(definition, 'tenant_scoped', 'other')",
        "ALTER TABLE app.events DROP size",
        "ALTER TABLE app.events ALTER size TYPE INTEGER",
        "ALTER TABLE app.events ALTER _transect_observed_time TYPE TIMESTAMP",
        "ALTER TABLE app.events DROP _transect_tenant_org",
        "ALTER TABLE app.events ADD _transect_tenant_env VARCHAR",
        "ALTER TABLE app.events ALTER size SET NOT NULL",
        "CREATE INDEX positions ON app.events (_transect_position)",
        "UPDATE app.events SET size = NULL",
        "UPDATE app.events SET _transect_run_id = NULL",
        "UPDATE app.events SET _transect_run_id = uuid()",
        "UPDATE app.events SET _transect_position = 1",
        "UPDATE app.events SET _transect_position = 3 WHERE size = 1",
        "UPDATE app.events SET _transect_position = 0 WHERE size = 1",
        "UPDATE app.events SET _transect_attribution = 'untenanted'",
        "UPDATE app.events SET _transect_attribution = 'attributed'",
        "UPDATE app.events SET _transect_attribution = 'unattributed'",
        "UPDATE app.settings SET key = 'theme'",
        "DELETE FROM app.events",
        "UPDATE app.docs SET doc = 'none'",
        "UPDATE app.docs SET doc = 'NaN'",
        "UPDATE app.docs SET doc = '[1, 2]'",
        """UPDATE app.docs SET doc = '{"b":1,"a":2}'""",
        """UPDATE app.docs SET doc = '{"a":1,"a":2}'""",
    ],
)
def test_a_file_that_breaks_the_layout_is_not_stored(
    receiver: Receiver, file: Path, statement: str
) -> None:
    """500, never a refusal: the file waits for a receiver that takes it."""
    change(file, statement)
    assert push(receiver, file)[0] == HTTPStatus.INTERNAL_SERVER_ERROR
    assert receiver.files() == []
    (failure,) = receiver.failures
    assert "cannot be read" not in failure or "definition = " in statement
    receiver.failures.clear()


def test_a_file_that_is_no_database_is_not_stored(receiver: Receiver, file: Path) -> None:
    """500 for a storage format that the receiver cannot read."""
    file.write_bytes(b"not a database")
    assert push(receiver, file)[0] == HTTPStatus.INTERNAL_SERVER_ERROR
    assert len(receiver.failures) == 1
    receiver.failures.clear()


def test_what_the_layout_leaves_open_is_taken(receiver: Receiver, file: Path) -> None:
    """Tables, columns and keys of a later client, and a file of several runs.

    A producer may have no row left: another run replaced its keyed rows (decision 0014).
    """
    change(
        file,
        """
        CREATE TABLE transect.later (extra VARCHAR);
        ALTER TABLE transect.producers ADD later VARCHAR;
        ALTER TABLE app.events ADD _transect_later BIGINT;
        UPDATE transect.tables SET definition = left(definition, -1) || ',"x_later":1}';
        INSERT INTO transect.producers (run_id, service) VALUES
            ('0192f3a0-9100-7a00-8001-2b4c6d8e0f10', 'task'),
            ('0192f3a1-7c2e-7b10-9a41-5d2f8e6c0b17', 'task without rows');
        INSERT INTO app.events
            SELECT * REPLACE (CAST('0192f3a0-9100-7a00-8001-2b4c6d8e0f10' AS UUID)
                AS _transect_run_id) FROM app.events;
        """,
    )
    assert push(receiver, file)[0] == HTTPStatus.CREATED


def test_a_file_without_a_row_is_taken(receiver: Receiver, file: Path) -> None:
    """Any receiver may be sent one, and stores it like any other (decision 0013)."""
    change(
        file,
        "DROP SCHEMA app CASCADE; DELETE FROM transect.tables; DELETE FROM transect.producers",
    )
    assert push(receiver, file)[0] == HTTPStatus.CREATED
