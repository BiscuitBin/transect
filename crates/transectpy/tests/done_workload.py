# Copyright 2026 Steven Cutting
"""Reconstructible numbered writes and the evidence a process saves when it ends."""

from __future__ import annotations

import json
import os
import random
import socket
import time
from dataclasses import asdict, dataclass
from typing import TYPE_CHECKING, Any, Literal, TypedDict

from transectpy import Component, Confluence

if TYPE_CHECKING:
    from pathlib import Path

    from transectpy import Client, Config
    from transectpy._types import _DiscardCounters, _ProductionDiagnostics, _TableCounters

Mode = Literal["mixed", "single", "burst", "two", "large"]


class _Sample(TypedDict):
    number: int
    status: str


class _Payload(TypedDict):
    number: int
    payload: bytes


class _Scope(TypedDict):
    org: str
    env: str


class _JobScope(TypedDict):
    org: str


class _Key(TypedDict):
    job: int


class Snapshot(TypedDict):
    """All production diagnostics, using table names within the one test namespace."""

    run_id: str
    last_position: int
    stored_position: int
    confirmed_position: int
    oldest_queued_age: float | None
    last_store_at: int | None
    production: _ProductionDiagnostics
    tables: dict[str, _TableCounters]
    discards: _DiscardCounters


@dataclass
class Report:
    """One process's numbered inputs, expected identity, warnings and final diagnostics."""

    run_id: str
    pid: int
    parent_run_id: str | None
    service: str
    process: str
    host: str
    producer_pid: int | None
    writes: dict[str, list[int]]
    snapshot: Snapshot
    warnings: list[dict[str, Any]]
    end_elapsed: float
    timed_out: bool

    def save(self, directory: Path, *, killed: bool = False) -> str:
        """Use a distinct name for the live snapshot taken just before SIGKILL."""
        suffix = ".ready.json" if killed else ".json"
        path = directory / f"{self.run_id}{suffix}"
        path.write_text(json.dumps(asdict(self), separators=(",", ":")), encoding="utf-8")
        return str(path)


_PADDED_ROWS = 540


def _payload(number: int) -> bytes:
    # 50.6 MiB rotates default files and exceeds the calibrated disk limit, even
    # after a checkpoint. The WAL and the sealed files still fit in a default run.
    return random.Random(number).randbytes(96 * 1024) if number <= _PADDED_ROWS else b""  # noqa: S311 -- reproducible fixture bytes.


def _sample(number: int) -> _Sample:
    return {"number": number, "status": "running" if number % 2 else "done"}


def _tenant(table: str, number: int) -> dict[str, str] | None:
    if table not in {"request_log", "job_state"} or number // 3 % 3 == 1:
        return None
    org = "acme" if number // 3 % 3 == 0 else "west"
    return {"org": org, "env": "prod"} if table == "request_log" else {"org": org}


def expected(table: str, number: int) -> tuple[dict[str, object], str, dict[str, str] | None]:
    """Recreate one written row from its table and its run-local write number."""
    tenant = _tenant(table, number)
    if table == "payload_log":
        return {"number": number, "payload": _payload(number)}, "untenanted", None
    values: dict[str, object] = dict(_sample(number))
    if table == "heartbeat":
        return values, "untenanted", None
    if table == "job_state":
        values["job"] = number % 7
    assert table in {"request_log", "job_state"}
    return values, "attributed" if tenant else "unattributed", tenant


class Workload:
    """The tables declared and the writes attempted by one real process."""

    def __init__(self, config: Config) -> None:
        """Declare the scoped library table, an unscoped table and keyed state."""
        self.config = config
        self.conf = Confluence(config)
        self.requests = self.conf.time_series(
            _Sample,
            namespace="ops",
            name="request_log",
            tenant=_Scope,
            component=Component("acme_http_client", "2.3.1"),
        )
        self.heartbeats = self.conf.time_series(
            _Sample, namespace="ops", name="heartbeat", tenant=None
        )
        self.state = self.conf.keyed_state(
            _Key, _Sample, namespace="ops", name="job_state", tenant=_JobScope
        )
        self.payload = self.conf.time_series(
            _Payload, namespace="ops", name="payload_log", tenant=None
        )
        self.writes: dict[str, list[int]] = {}
        self.next_number = 1

    def snapshot(self) -> Snapshot:
        """Make the complete public snapshot representable by JSON object keys."""
        diagnostics = self.conf.diagnostics()
        run = diagnostics["run"]
        assert run is not None
        assert run["production"] is not None
        return Snapshot(
            run_id=run["run_id"],
            last_position=run["last_position"],
            stored_position=run["stored_position"],
            confirmed_position=run["confirmed_position"],
            oldest_queued_age=run["oldest_queued_age"],
            last_store_at=run["last_store_at"],
            production=run["production"],
            discards=diagnostics["discards"],
            tables={
                name: counters
                for (namespace, name), counters in run["tables"].items()
                if namespace == "ops"
            },
        )

    def wait_stored(self) -> Snapshot:
        """Wait for all issued writes, allowing losses that occur after storage."""
        deadline = time.monotonic() + 60
        while True:
            snapshot = self.snapshot()
            if all(snapshot["tables"][t]["stored"] == len(ns) for t, ns in self.writes.items()):
                return snapshot
            for table in snapshot["tables"].values():
                assert all(
                    v == 0 for k, v in table["failures"].items() if k != "lost_after_store"
                ), snapshot
            assert time.monotonic() < deadline, snapshot
            time.sleep(0.002)

    def write(self, client: Client, count: int, mode: Mode, *, pace: bool) -> None:
        """Issue batches concurrently with the writer, or run flat out for a burst."""
        cycles = {
            "single": ("request_log",),
            "mixed": ("request_log", "heartbeat", "job_state"),
            "two": ("request_log", "heartbeat"),
            "burst": ("request_log", "heartbeat"),
            "large": ("payload_log",),
        }
        cycle = cycles[mode]
        batch = min(2048, max(1, self.config.queue_capacity // 2))
        if mode == "large":
            batch = min(batch, max(1, self.config.queue_byte_limit // (2 * 96 * 1024)))
        first = self.next_number
        for number in range(first, first + count):
            if pace and (number - first) % batch == 0:
                self.wait_stored()
            table = cycle[(number - 1) % len(cycle)]
            self.writes.setdefault(table, []).append(number)
            if table == "request_log":
                client.write(self.requests, _sample(number), tenant=_tenant(table, number))
            elif table == "heartbeat":
                client.write(self.heartbeats, _sample(number))
            elif table == "job_state":
                client.write(
                    self.state, _Key(job=number % 7), _sample(number), tenant=_tenant(table, number)
                )
            else:
                client.write(self.payload, _Payload(number=number, payload=_payload(number)))
        self.next_number += count

    def report(
        self,
        parent_id: str | None,
        warnings: list[dict[str, Any]],
        elapsed: float,
        *,
        custom_host: bool,
        timed_out: bool,
    ) -> Report:
        """Record what this process did independently of what the receiver saw."""
        snapshot = self.snapshot()
        return Report(
            snapshot["run_id"],
            os.getpid(),
            parent_id,
            "billing-worker",
            "parent" if parent_id is None else "ingest_task",
            "task-supplied-host" if custom_host else socket.gethostname(),
            None if custom_host else os.getpid(),
            self.writes,
            snapshot,
            warnings,
            elapsed,
            timed_out,
        )
