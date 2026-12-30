# Copyright 2026 Steven Cutting
"""What the tests of the package share, and no fixture: ``conftest.py`` has those."""

from __future__ import annotations

import time
from datetime import timedelta
from typing import TYPE_CHECKING, TypedDict

from transectpy import LOGGER_NAME, Config, Producer, Production

if TYPE_CHECKING:
    from collections.abc import Callable, Mapping, Sequence
    from pathlib import Path

    import pytest
    from receiver import Receiver
    from transectpy import Confluence, RunDiagnostics

NO_RECEIVER = "http://127.0.0.1:1"
"""An endpoint that nothing listens on."""

PATIENT = Config(shutdown_timeout=timedelta(seconds=30))
"""The default limits, but for the end of a run: a busy machine may need more than 2 seconds."""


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
