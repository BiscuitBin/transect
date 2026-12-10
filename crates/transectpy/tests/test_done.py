# Copyright 2026 Steven Cutting
"""Ticket 40's no-loss, burst and killed-task cases, with ticket 43's producers."""

from __future__ import annotations

import socket
from collections import defaultdict
from typing import TYPE_CHECKING

import pytest
from done_compare import compare
from done_harness import Family
from done_workload import expected
from receiver import Receiver
from transectpy import Config

if TYPE_CHECKING:
    from pathlib import Path

    from done_workload import Report

_TASKS = list(range(8))
_CUSTOM_HOST = "task-supplied-host"
_CI = 5_000
_END_TOLERANCE = 0.5


def _no_files(root: Path) -> None:
    assert not list(root.rglob("*.duckdb"))
    assert not list(root.rglob("*.wal"))


def _producers(receiver: Receiver, reports: list[Report], parent: str, custom: str | None) -> None:
    by_id = {report.run_id: report for report in reports}
    assert len({report.pid for report in reports}) == len(reports)
    for (run, _), file in receiver.files.items():
        report = by_id[run]
        assert file.producers == {
            run: {
                "run_id": run,
                "service": "billing-worker",
                "process": "parent" if run == parent else "ingest_task",
                "parent_run_id": None if run == parent else parent,
                "host": _CUSTOM_HOST if run == custom else socket.gethostname(),
                "pid": None if run == custom else report.pid,
            }
        }
        for (_, name), definition in file.definitions.items():
            component = {"name": "acme_http_client", "version": "2.3.1"}
            assert definition["component"] == (component if name == "request_log" else None)
            levels = {"request_log": ["org", "env"], "heartbeat": [], "job_state": ["org"]}
            assert definition["tenant_levels"] == levels[name]


def _last_keyed_values(receiver: Receiver, reports: list[Report]) -> None:
    wanted = {}
    for report in reports:
        for number in report.writes["job_state"]:
            values, _, tenant = expected("job_state", number)
            path = tuple(tenant.values()) if tenant is not None else None
            wanted[report.run_id, ("ops", "job_state"), path, (values["job"],)] = values
    assert {slot: row.values for slot, row in receiver.latest().items()} == wanted


def test_no_loss(tmp_path: Path, scale: int) -> None:
    """Every write is accounted for, including replaced slots and file-number gaps."""
    root = tmp_path / "root"
    config = Config(file_max_size=32 * 1024, shutdown_timeout=20) if scale == _CI else None
    with Receiver(tmp_path / "received") as receiver:
        with Family(tmp_path / "reports", root, receiver.endpoint, config=config) as family:
            tasks = [family.start_task(i, custom_host=i == 0) for i in _TASKS]
            family.write([*_TASKS, -1], scale, mode="mixed")
            reports = [family.end(i) for i in _TASKS]
            reports.append(family.finish())
        _no_files(root)
        assert not compare(receiver, reports)
        _producers(receiver, reports, family.parent, tasks[0])
        _last_keyed_values(receiver, reports)
        numbers: dict[str, list[int]] = defaultdict(list)
        for run_id, number in receiver.files:
            numbers[run_id].append(number)
        for report in reports:
            assert sorted(numbers[report.run_id]) == list(range(1, 1 + len(numbers[report.run_id])))
            assert max(numbers[report.run_id]) > 1 or scale != _CI
            for table, writes in report.writes.items():
                counters = report.snapshot["tables"][table]
                assert counters["accepted"] == counters["stored"] == len(writes)
                assert not any(counters["failures"].values())


@pytest.mark.parametrize("short", [False, True], ids=["ordinary-end", "shutdown-limit"])
def test_burst(tmp_path: Path, scale: int, *, short: bool) -> None:
    """Account for a full-speed burst, using the upper bound only for a timed-out end."""
    root = tmp_path / "root"
    settings = Config(
        shutdown_timeout=0.000_001 if short else 20,
        queue_capacity=500 if scale == _CI else 10_000,
    )
    with Receiver(tmp_path / "received") as receiver:
        with Family(tmp_path / "reports", root, receiver.endpoint) as family:
            for i in _TASKS:
                family.start_task(i, config=settings)
            if short:
                # Establish a committed prefix, then race only the tail against shutdown.
                family.write(_TASKS, 2, mode="burst")
                for i in _TASKS:
                    family.wait_stored(i)
                reports = [
                    family.write_and_end(i, scale - 2, mode="burst", pace=False) for i in _TASKS
                ]
            else:
                family.write(_TASKS, scale, mode="burst", pace=False)
                reports = [family.end(i) for i in _TASKS]
            parent = family.finish()
        assert parent.snapshot["production"]["swept_rows_lost"] == 0
        reports.append(parent)
        if list(root.rglob("*.duckdb")):
            with Family(tmp_path / "recovery", root, receiver.endpoint) as recovery:
                reports.append(recovery.finish())
        _no_files(root)
        missing = compare(receiver, reports, shutdown=short)
        assert sum(map(len, missing.values())) < scale * len(_TASKS)
        if short:
            timed_out = [
                r
                for r in reports
                if any(
                    table["failures"]["lost_shutdown"] for table in r.snapshot["tables"].values()
                )
            ]
            assert timed_out
            # Allow scheduler and Python logging latency around a microsecond core deadline.
            assert all(report.end_elapsed < _END_TOLERANCE for report in timed_out)
            assert all(report.timed_out for report in timed_out)


def test_killed_task(tmp_path: Path, scale: int) -> None:
    """Recover the SIGKILLed task's committed rows from its open file under a new claim."""
    root = tmp_path / "root"
    with Receiver(tmp_path / "received") as receiver:
        with Family(tmp_path / "reports", root, receiver.endpoint) as family:
            for i in _TASKS:
                family.start_task(i)
            family.write(_TASKS, scale, mode="two")
            killed = family.kill_stored(0)
            reports = [killed, *(family.end(i) for i in _TASKS[1:]), family.finish()]
        _no_files(root)
        assert not compare(receiver, reports)
        _producers(receiver, reports, family.parent, None)
        assert any(run_id == killed.run_id for run_id, _ in receiver.files)
