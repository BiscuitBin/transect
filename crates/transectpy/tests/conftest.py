# Copyright 2026 Steven Cutting
"""Fixtures for the tests of the package."""

from __future__ import annotations

from datetime import timedelta
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import TYPE_CHECKING

import pytest
from done_harness import CI, SIGN_OFF, Scale, with_limits
from receiver import Receiver
from support import PATIENT, Event, Org, OrgProject, Setting, SettingKey
from transectpy import Config, Confluence, Fake

if TYPE_CHECKING:
    from collections.abc import Iterator

    from transectpy import FakeRun, KeyedTable, Scope, Table


def pytest_addoption(parser: pytest.Parser) -> None:
    """Add the option for the size of the done check that decision 0013 signs off with."""
    parser.addoption(
        "--sign-off",
        action="store_true",
        help=f"run the done check with {SIGN_OFF} rows a process and the default limits",
    )


@pytest.fixture
def scale(request: pytest.FixtureRequest) -> Scale:
    """Give how much each process of the done check writes, and within which limits."""
    if request.config.getoption("--sign-off"):
        full = Config(shutdown_timeout=timedelta(seconds=20))
        return Scale(SIGN_OFF, SIGN_OFF // 3, full, burst=full, patience=420)
    limits = Config(
        shutdown_timeout=timedelta(seconds=20),
        file_max_age=timedelta(seconds=1),
        file_max_size=3 * 512 * 1024,
        retry_initial_wait=timedelta(milliseconds=20),
        retry_max_wait=timedelta(milliseconds=100),
    )
    return Scale(CI, CI, limits, burst=with_limits(limits, queue_capacity=500), patience=30)


@pytest.fixture
def confluence() -> Confluence:
    """Give a confluence of the test's own, with the default limits and a patient end."""
    return Confluence(PATIENT)


@pytest.fixture
def events(confluence: Confluence) -> Table[Event, OrgProject]:
    """Declare a table with two tenant levels."""
    return confluence.time_series(Event, namespace="app", name="events", tenant=OrgProject)


@pytest.fixture
def plain(confluence: Confluence) -> Table[Event, None]:
    """Declare a tenant-free table."""
    return confluence.time_series(Event, namespace="app", name="plain", tenant=None)


@pytest.fixture
def settings(confluence: Confluence) -> KeyedTable[SettingKey, Setting, Org]:
    """Declare a keyed state table."""
    return confluence.keyed_state(SettingKey, Setting, namespace="app", name="settings", tenant=Org)


@pytest.fixture
def org_project(confluence: Confluence) -> Scope[OrgProject]:
    """Declare what a handle for the two-level tables is opened with."""
    return confluence.scope(OrgProject)


@pytest.fixture
def org(confluence: Confluence) -> Scope[Org]:
    """Declare what a handle for the one-level tables is opened with."""
    return confluence.scope(Org)


@pytest.fixture
def fake(confluence: Confluence) -> Iterator[FakeRun]:
    """Establish a fake run for the length of the test."""
    with confluence.establish(Fake()) as run:
        yield run


@pytest.fixture
def root() -> Iterator[Path]:
    """Name a root folder that does not exist yet.

    Its path is short, wherever pytest has its own: a socket in it has a short limit.
    """
    with TemporaryDirectory(prefix="tr-", dir="/tmp") as directory:
        yield Path(directory) / "transect"


@pytest.fixture
def receiver(tmp_path: Path) -> Iterator[Receiver]:
    """Listen for pushes, and fail a test whose client broke the contract."""
    directory = tmp_path / "received"
    directory.mkdir()
    listening = Receiver(directory)
    yield listening
    listening.close()
    assert listening.failures == []


@pytest.fixture
def small() -> Config:
    """Give small limits, so that a test reaches them quickly."""
    return Config(
        queue_capacity=10,
        queue_byte_limit=4_096,
        max_row_size=1_024,
        file_max_size=1_048_576,
        shutdown_timeout=timedelta(seconds=1),
        retry_initial_wait=timedelta(milliseconds=10),
        retry_max_wait=timedelta(milliseconds=50),
    )
