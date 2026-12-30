"""Fixtures for the tests of the API proposal.

These tests are written against the stub, before any Rust exists. They are type-checked
now. pytest does not collect them yet: each test joins the repository's tests with the
ticket that `plan/plan.json` names for it, and the fixtures below that are not built yet say
which slice builds them.

The receiver and the file reader are given as Protocols, so that the tests can be typed
before the `duckdb` package joins the development environment.
"""

import logging
import subprocess
import sys
import time
from collections.abc import Callable, Iterator, Mapping, Sequence
from datetime import timedelta
from pathlib import Path
from typing import Protocol, TypedDict

import pytest

from transectpy import Config, Confluence, Fake, FakeRun, KeyedTable, Producer, Production, RunDiagnostics, Scope, Table


class Event(TypedDict):
    name: str
    size: int


class SettingKey(TypedDict):
    key: str


class Setting(TypedDict):
    value: str


class Org(TypedDict):
    org: str


class OrgProject(TypedDict):
    org: str
    project: str


class Push(Protocol):
    """One PUT the test receiver took, a repeat included."""

    run_id: str
    file_number: int
    status: int
    sha256: str


class Receiver(Protocol):
    """The test receiver of decision 0013: a small HTTP server inside the tests.

    It opens each file with the `duckdb` package, keeps every hash, records every push and
    repeat and the most requests it held open at once, and can be told to misbehave. It gives
    a run id as text. It records what the hand-backs call a test failure, and the `receiver`
    fixture fails a test that ends with one recorded. Built with slice 3.
    """

    endpoint: str

    def pushes(self) -> Sequence[Push]: ...
    def most_at_once(self) -> int:
        """The most requests it was handling at one moment, slow ones included."""
        ...

    def rows(self, namespace: str, name: str) -> Sequence[Mapping[str, object]]: ...
    def producers(self) -> Sequence[Mapping[str, object]]: ...
    def definitions(self) -> Mapping[tuple[str, str], Mapping[str, object]]: ...
    def go_down(self) -> None: ...
    def come_back(self) -> None: ...
    def be_slow(self, delay: timedelta) -> None: ...
    def refuse_next(self, reason: str) -> None: ...
    def fail_next(self, status: int = 500) -> None: ...
    def lose_next_confirmation(self) -> None:
        """Store the next file and record its push, then close the connection with no answer.

        The connection breaks, as in the worked example of tickets 40 and 45, so the client's
        attempt fails at once and not after `push_timeout`. The push is recorded with the status
        the receiver would have sent. `be_slow` is the call that holds an answer back.
        """
        ...


class FileReader(Protocol):
    """Reads a closed database file with the `duckdb` package, giving a run id as text. Built with slice 2."""

    def files(self, root: Path) -> Sequence[Path]:
        """The closed database files in a run's folder, oldest first.

        A file the run still has open is not listed, and is never opened to find out.
        """
        ...

    def rows(self, file: Path, namespace: str, name: str) -> Sequence[Mapping[str, object]]: ...
    def layout_version(self, file: Path) -> int: ...


@pytest.fixture
def confluence() -> Confluence:
    """A confluence of the test's own, with the default limits."""
    return Confluence()


@pytest.fixture
def events(confluence: Confluence) -> Table[Event, OrgProject]:
    return confluence.time_series(Event, namespace="app", name="events", tenant=OrgProject)


@pytest.fixture
def plain(confluence: Confluence) -> Table[Event, None]:
    return confluence.time_series(Event, namespace="app", name="plain", tenant=None)


@pytest.fixture
def settings(confluence: Confluence) -> KeyedTable[SettingKey, Setting, Org]:
    return confluence.keyed_state(SettingKey, Setting, namespace="app", name="settings", tenant=Org)


@pytest.fixture
def org_project(confluence: Confluence) -> Scope[OrgProject]:
    """What a handle for the two-level tables is opened with."""
    return confluence.scope(OrgProject)


@pytest.fixture
def org(confluence: Confluence) -> Scope[Org]:
    return confluence.scope(Org)


@pytest.fixture
def fake(confluence: Confluence) -> Iterator[FakeRun]:
    with confluence.establish(Fake()) as run:
        yield run


@pytest.fixture
def root(tmp_path: Path) -> Path:
    return tmp_path / "transect"


@pytest.fixture
def receiver() -> Receiver:
    raise NotImplementedError("the test receiver is built with slice 3")


@pytest.fixture
def reader() -> FileReader:
    raise NotImplementedError("the file reader is built with slice 2")


@pytest.fixture
def production(root: Path, receiver: Receiver) -> Production:
    return Production(root=root, endpoint=receiver.endpoint, producer=Producer("tests", process="test"))


@pytest.fixture
def small() -> Config:
    """Small limits, so that a test reaches them quickly."""
    return Config(
        queue_capacity=10,
        queue_byte_limit=4_096,
        max_row_size=1_024,
        file_max_size=1_048_576,
        shutdown_timeout=timedelta(seconds=1),
        retry_initial_wait=timedelta(milliseconds=10),
        retry_max_wait=timedelta(milliseconds=50),
    )


def fields(record: logging.LogRecord) -> Mapping[str, object]:
    """A log record's fields, the ones the client set through `extra` among them."""
    return record.__dict__


def transect_records(caplog: pytest.LogCaptureFixture) -> Sequence[Mapping[str, object]]:
    return [fields(r) for r in caplog.records if r.name == "transectpy"]


def run_of(confluence: Confluence) -> RunDiagnostics:
    """The latest run's part of the snapshot. There is one once an establish has begun."""
    run = confluence.diagnostics().run
    assert run is not None
    return run


def until(condition: Callable[[], bool], timeout: float = 10.0) -> None:
    """Wait for something the client does on a thread of its own."""
    deadline = time.monotonic() + timeout
    while not condition():
        if time.monotonic() > deadline:
            raise AssertionError("timed out waiting")
        time.sleep(0.01)


TASK = """
import sys, time
from typing import TypedDict
from transectpy import Confluence, Producer, Production

class Event(TypedDict):
    name: str
    size: int

root, endpoint, rows, then = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4]
confluence = Confluence()
events = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
with confluence.establish(Production(root=root, endpoint=endpoint, producer=Producer("tests", process="task"))) as run:
    with confluence.get_client() as client:
        for size in range(rows):
            client.write(events, {"name": "task", "size": size})
    while confluence.diagnostics().run.stored_position < rows:
        time.sleep(0.01)
    print(run.id, flush=True)
    if then == "hang":
        time.sleep(3600)
"""


def start_task(root: Path, endpoint: str, rows: int, then: str = "exit") -> "subprocess.Popen[str]":
    """One task of the first application: a subprocess that has started a new program.

    It prints its run id once every row is stored. With `then="hang"` it then waits to be
    killed, as done-check case 3 needs.
    """
    return subprocess.Popen(
        [sys.executable, "-c", TASK, str(root), endpoint, str(rows), then],
        stdout=subprocess.PIPE,
        text=True,
    )
