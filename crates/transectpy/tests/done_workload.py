# Copyright 2026 Steven Cutting
"""What the done check's processes write: numbered rows that the receiver's side can make again.

Decision 0013 names the check, and ticket 40 says how it compares. A run's rows are numbered
from 1, and the number alone says which table a row is for and what is in it.
"""

from __future__ import annotations

import random
from typing import TYPE_CHECKING, TypedDict

from transectpy import Component, Confluence

if TYPE_CHECKING:
    from collections.abc import Sequence

    from transectpy import Client, Config

MIXED = ("request_log", "heartbeat", "job_state")
"""Both kinds of table, and every attribution."""
SERIES = ("request_log", "heartbeat")
"""Time series only, whose every row arrives or is counted."""
FILLING = ("payload_log", "request_log")
"""Time series with 96 KiB of random bytes in every 470th row, so that files fill up.

At sign-off a third of what nine processes write is about 60 MiB, which is at least two files of
the default size and stays below the default limit of the writer's files.
"""

LIBRARY = Component("acme_http_client", version="2.3.1")
_JOBS = 7
_PADDED = 470


class Sample(TypedDict):
    """The values of most rows."""

    number: int
    status: str


class Payload(TypedDict):
    """A row that can be large."""

    number: int
    payload: bytes


class Job(TypedDict):
    """The key of the keyed state table."""

    job: int


class Scope(TypedDict):
    """The tenant of the request log."""

    org: str
    env: str


class JobScope(TypedDict):
    """The tenant of the keyed state table."""

    org: str


def table_of(tables: Sequence[str], number: int) -> str:
    """Say which of the tables a run writes this row to: they take turns."""
    return tables[number % len(tables)]


def _sample(number: int) -> Sample:
    return {"number": number, "status": "running" if number % 2 else "done"}


def _payload(number: int) -> Payload:
    size = 0 if number % _PADDED else 96 * 1024
    return {"number": number, "payload": random.Random(number).randbytes(size)}  # noqa: S311 -- bytes to make again.


def _job(index: int, number: int) -> Job:
    """Give each process jobs of its own: which run is last in a shared slot is chance."""
    return {"job": index * _JOBS + number % _JOBS}


def _org(number: int) -> str:
    """Leave the tenant out of every third write to a table that has one."""
    return ("acme", "west", "")[number // 3 % 3]


def expected(index: int, table: str, number: int) -> dict[str, object]:
    """Give a row as the file holds it, but for what the client itself adds to it."""
    row: dict[str, object] = {"_transect_attribution": "untenanted"}
    if table == "payload_log":
        return row | _payload(number)
    row |= _sample(number)
    if table == "heartbeat":
        return row
    org = _org(number)
    row["_transect_attribution"] = "attributed" if org else "unattributed"
    row["_transect_tenant_org"] = org or None
    if table == "job_state":
        return row | _job(index, number)
    return row | {"_transect_tenant_env": "prod" if org else None}


class Workload:
    """The tables of one process, and its writes to them."""

    def __init__(self, config: Config, index: int, tables: Sequence[str]) -> None:
        """Declare every table, whichever of them this process writes to."""
        self.confluence = Confluence(config)
        self.written = 0
        self._index = index
        self._tables = tables
        self._requests = self.confluence.time_series(
            Sample, namespace="ops", name="request_log", tenant=Scope, component=LIBRARY
        )
        self._heartbeats = self.confluence.time_series(
            Sample, namespace="ops", name="heartbeat", tenant=None
        )
        self._payloads = self.confluence.time_series(
            Payload, namespace="ops", name="payload_log", tenant=None
        )
        self._jobs = self.confluence.keyed_state(
            Job, Sample, namespace="ops", name="job_state", tenant=JobScope
        )

    def write(self, client: Client[None], count: int) -> None:
        """Write the next rows as fast as this process can."""
        for number in range(self.written + 1, self.written + count + 1):
            match table_of(self._tables, number):
                case "request_log":
                    tenant: Scope = {"org": _org(number), "env": "prod"}
                    client.write(self._requests, _sample(number), tenant=tenant)
                case "heartbeat":
                    client.write(self._heartbeats, _sample(number))
                case "payload_log":
                    client.write(self._payloads, _payload(number))
                case _:
                    job = _job(self._index, number)
                    client.write(self._jobs, job, _sample(number), tenant={"org": _org(number)})
        self.written += count
