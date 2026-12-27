# Copyright 2026 Steven Cutting
"""What the tests of the package share, and no fixture: ``conftest.py`` has those."""

from __future__ import annotations

import subprocess
import sys
import time
from typing import TYPE_CHECKING, TypedDict

from transectpy import LOGGER_NAME, Producer, Production

if TYPE_CHECKING:
    from collections.abc import Callable, Mapping, Sequence
    from pathlib import Path

    import pytest
    from receiver import Receiver
    from transectpy import Confluence, RunDiagnostics

NO_RECEIVER = "http://127.0.0.1:1"
"""An endpoint that nothing listens on."""


class Event(TypedDict):
    """A row of most tables here."""

    name: str
    size: int


class SettingKey(TypedDict):
    """The key of the keyed state table."""

    key: str


class Setting(TypedDict):
    """Its values."""

    value: str


class Org(TypedDict):
    """A tenant of one level."""

    org: str


class OrgProject(TypedDict):
    """A tenant of two levels."""

    org: str
    project: str


def offline(root: Path, *, final_push: bool = False) -> Production:
    """Give a reporter whose receiver is never there: rows are stored and stay."""
    producer = Producer("tests")
    return Production(root=root, endpoint=NO_RECEIVER, producer=producer, final_push=final_push)


def online(root: Path, receiver: Receiver) -> Production:
    """Give a reporter that pushes to a receiver, at its end too."""
    return Production(root=root, endpoint=receiver.endpoint, producer=Producer("tests"))


def transect_records(caplog: pytest.LogCaptureFixture) -> Sequence[Mapping[str, object]]:
    """Give the fields of each record that the client logged."""
    return [record.__dict__ for record in caplog.records if record.name == LOGGER_NAME]


def run_of(confluence: Confluence) -> RunDiagnostics:
    """Give the latest run's part of the snapshot, which is there from the first establish."""
    run = confluence.diagnostics().run
    assert run is not None
    return run


def stored(confluence: Confluence) -> bool:
    """Say whether the first row of the latest run is stored, and no later one is."""
    return run_of(confluence).stored_position == 1


def until(condition: Callable[[], bool], timeout: float = 10.0) -> None:
    """Wait for something the client does on a thread of its own."""
    deadline = time.monotonic() + timeout
    while not condition():
        assert time.monotonic() < deadline, "timed out waiting"
        time.sleep(0.01)


TASK = """
import sys, time
from datetime import timedelta
from typing import TypedDict
from transectpy import Config, Confluence, Producer, Production

class Event(TypedDict):
    name: str
    size: int

root, endpoint, rows, then = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4]
confluence = Confluence(Config(shutdown_timeout=timedelta(seconds=30)))
events = confluence.time_series(Event, namespace="app", name="plain", tenant=None)
producer = Producer("tests", process="task")
with confluence.establish(
    Production(root=root, endpoint=endpoint, producer=producer, final_push=then == "wait")
) as run:
    with confluence.get_client() as client:
        for size in range(rows):
            client.write(events, {"name": "task", "size": size})
    deadline = time.monotonic() + 60
    while confluence.diagnostics().run.stored_position < rows:
        if time.monotonic() > deadline:
            sys.exit("the rows were not stored in time")
        time.sleep(0.01)
    print(run.id, confluence.diagnostics().run.role, flush=True)
    if then == "wait":
        sys.stdin.readline()
"""


def start_task(root: Path, endpoint: str, rows: int, then: str = "exit") -> subprocess.Popen[str]:
    """Start one task of the first application: a subprocess that runs a new program.

    It prints its run id and its role once every row is stored, which ``said`` reads, and then
    leaves its block with no final push. With ``then="wait"`` it first waits until it is killed,
    or until ``tell`` tells it to go on, and does make its final push.
    """
    return subprocess.Popen(  # noqa: S603 -- this interpreter and the program above.
        [sys.executable, "-c", TASK, str(root), endpoint, str(rows), then],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
    )


def said(task: subprocess.Popen[str]) -> tuple[str, str]:
    """Wait for a task's rows to be stored, and give its run id and its role."""
    assert task.stdout is not None
    run_id, role = task.stdout.readline().split()
    return run_id, role


def tell(task: subprocess.Popen[str]) -> None:
    """Let a waiting task go on."""
    assert task.stdin is not None
    task.stdin.write("\n")
    task.stdin.flush()
