# Copyright 2026 Steven Cutting
"""The done check under receiver failures and disk pressure (ticket 40, cases 4 and 5)."""

from __future__ import annotations

import time
from dataclasses import dataclass, replace
from http import HTTPStatus
from typing import TYPE_CHECKING, Literal

import pytest
from done_compare import compare
from done_harness import Family
from done_workload import expected
from receiver import Receiver
from transectpy import Config

if TYPE_CHECKING:
    from collections.abc import Callable, Iterator
    from pathlib import Path

    from done_workload import Report

_TASKS = 8
_CI_ROWS = 5_000
_SHUTDOWN = 20.0


def _wait_for(observed: Callable[[], bool], description: str) -> None:
    deadline = time.monotonic() + _SHUTDOWN
    while not observed():
        assert time.monotonic() < deadline, description
        time.sleep(0.02)


@dataclass
class Case:
    """A private client root, remote receiver and subprocess report directory."""

    directory: Path
    receiver: Receiver
    scale: int

    @property
    def root(self) -> Path:
        """Return only the processes' on-disk locations."""
        return self.directory / "root"

    @property
    def config(self) -> Config:
        """Use the specified shutdown bound and shorter CI retry and sweep intervals."""
        config = Config(shutdown_timeout=_SHUTDOWN)
        if self.scale == _CI_ROWS:
            return replace(config, retry_initial_wait=0.02, retry_max_wait=0.1, sweep_interval=0.1)
        return config

    @property
    def rotating(self) -> Config:
        """Close the first CI file while its producer is alive."""
        if self.scale == _CI_ROWS:
            return replace(self.config, file_max_age=0.08)
        return self.config

    @property
    def mode(self) -> Literal["single", "large"]:
        """In sign-off, incompressible values fill the default-sized files."""
        return "single" if self.scale == _CI_ROWS else "large"

    @property
    def table(self) -> str:
        """Return the single table used by the run with forced rotation."""
        return "request_log" if self.scale == _CI_ROWS else "payload_log"

    def family(self, name: str, *, sweep: bool = False, config: Config | None = None) -> Family:
        """Start a real parent, optionally tasked with picking up previous runs."""
        return Family(
            self.directory / name,
            self.root,
            self.receiver.endpoint,
            config=config or self.config,
            sweep=sweep,
            final_push=sweep,
        )

    def first_file(self, family: Family, index: int = 0) -> int:
        """Write enough rows to trigger a close of file one."""
        count = 64 if self.scale == _CI_ROWS else 320
        family.write([index], count, mode=self.mode)
        family.wait_stored(index)
        return count

    def write_others(self, family: Family, start: int) -> list[int]:
        """Start the other task processes and let them write concurrently."""
        indexes = list(range(start, _TASKS))
        for index in indexes:
            family.start_task(index)
        family.write(indexes, self.scale)
        return indexes

    def other_tasks(self, family: Family, start: int = 1) -> list[Report]:
        """Complete all the other tasks at the same scale as the selected one."""
        return [family.end(index) for index in self.write_others(family, start)]

    def drain(self) -> Report:
        """A new parent takes over all leftover locations before comparison."""
        with self.family("final-sweep", sweep=True) as family:
            result = family.finish()
        assert not list(self.root.rglob("*.duckdb*"))
        return result


@pytest.fixture
def case(tmp_path: Path, scale: int) -> Iterator[Case]:
    """Run the receiver on its own loopback port."""
    with Receiver(tmp_path / "received") as receiver:
        yield Case(tmp_path, receiver, scale)


def _end_with_unavailable_receiver(case: Case, family: Family, index: int, *, slow: bool) -> Report:
    budget = 1.0
    config = replace(case.config, shutdown_timeout=budget)
    run = family.start_task(index, config=config, final_push=True)
    fault = case.receiver.fault("slow", (run, 1)) if slow else None
    try:
        family.write([index], case.scale)
        family.wait_stored(index)
        report = family.end(index)
        assert budget <= report.end_elapsed <= budget + 0.5
        assert list((case.root / run).glob("*.duckdb"))
        if fault is None:
            assert report.snapshot["production"]["push_failures"] > 0
        else:
            assert fault.entered.is_set()
        return report
    finally:
        if fault is not None:
            case.receiver.clear_fault((run, 1))
            fault.release.set()


def test_down_slow_and_lost_confirmation_lose_no_writes(case: Case) -> None:
    """A blocked push permits more writes and stores, bounded shutdown and later replay."""
    rx = case.receiver
    rx.down()
    with case.family("writers") as family:
        family.start_task(0, config=case.rotating)
        first = case.first_file(family)
        _wait_for(
            lambda: family.snapshot(0)["production"]["push_failures"] > 0,
            "the writer reported no failed push while the receiver was down",
        )
        family.write([0], case.scale - first, mode=case.mode)
        assert family.wait_stored(0)["tables"][case.table]["stored"] == case.scale
        down = family.end(0)
        assert down.end_elapsed <= _SHUTDOWN

        down_final = _end_with_unavailable_receiver(case, family, 3, slow=False)

        rx.up()
        slow_run = family.start_task(1, config=case.rotating)
        slow = rx.fault("slow", (slow_run, 1), once=True)
        family.write([1], first, mode=case.mode)
        assert slow.entered.wait(_SHUTDOWN)
        family.write([1], case.scale - first, mode=case.mode)
        assert family.wait_stored(1)["tables"][case.table]["stored"] == case.scale
        held = family.end(1)
        assert held.end_elapsed <= _SHUTDOWN
        slow.release.set()
        slow_final = _end_with_unavailable_receiver(case, family, 4, slow=True)

        run = family.start_task(2, final_push=True)
        lost_key = (run, 1)
        rx.fault("lose", lost_key, once=True)
        family.write([2], case.scale)
        reports = [down, held, family.end(2), down_final, slow_final]
        reports.extend(case.other_tasks(family, 5))
        reports.append(family.finish())
    reports.append(case.drain())
    attempts = [push for push in rx.pushes if push.key == lost_key]
    assert [(push.action, push.repeat) for push in attempts] == [("lose", False), ("ok", True)]
    assert not compare(rx, reports)


@pytest.mark.parametrize("swept", [False, True], ids=["live", "swept"])
def test_refusal_loses_exactly_that_files_rows(case: Case, *, swept: bool) -> None:
    """Only the refused file is missing, and the next file of that same run arrives."""
    rx = case.receiver
    if swept:
        rx.down()
    with case.family("writers") as family:
        run = family.start_task(0, config=case.rotating, final_push=not swept)
        key = (run, 1)
        refusal = rx.fault("refuse", key)
        first = case.first_file(family)
        if swept:
            _wait_for(lambda: family.snapshot(0)["production"]["push_failures"] > 0, "file open")
        else:
            assert refusal.entered.wait(_SHUTDOWN)
        family.write([0], case.scale - first, mode=case.mode)
        task = family.end(0)
        reports = [task, *case.other_tasks(family), family.finish()]
    if swept:
        assert not rx.pushes
        rx.up()
    sweeper = case.drain()
    refused: set[int] = set()
    for row in rx.refused[key].rows():
        number = row.values["number"]
        assert isinstance(number, int)
        assert number not in refused
        assert row.run_id == run
        assert row.table == ("ops", case.table)
        assert (row.values, row.attribution, row.tenant) == expected(case.table, number)
        refused.add(number)
    assert refused
    assert (run, 2) in rx.files
    assert task.snapshot["tables"][case.table]["failures"]["lost_after_store"] == (
        0 if swept else len(refused)
    )
    assert sweeper.snapshot["production"]["swept_rows_lost"] == (len(refused) if swept else 0)
    assert compare(rx, [*reports, sweeper]) == {(run, case.table): refused}


def test_swept_413_blocks_next_file_but_other_runs_arrive(case: Case) -> None:
    """A persistent ordinary failure preserves the entire pending run and yields to others."""
    rx = case.receiver
    rx.down()
    with case.family("writers") as family:
        run = family.start_task(0, config=case.rotating)
        first = case.first_file(family)
        _wait_for(lambda: family.snapshot(0)["production"]["push_failures"] > 0, "file open")
        family.write([0], case.scale - first, mode=case.mode)
        reports = [family.end(0)]
        location = case.root / run
        retained = set(location.glob("*.duckdb"))
        assert location / "00000002.duckdb" in retained
        blocked = (run, 1)
        other_tasks = case.write_others(family, 1)
        error = rx.fault(HTTPStatus.REQUEST_ENTITY_TOO_LARGE, blocked)
        rx.up()
        with case.family("sweeper", sweep=True) as sweeper:
            assert error.entered.wait(_SHUTDOWN)
            reports.extend(family.end(index) for index in other_tasks)
            reports.append(family.finish())
            # Ticket 40 bounds the hold-up to one attempt and two process-wide waits.
            config = case.config
            bound = config.sweep_interval + config.push_timeout + 2 * config.retry_max_wait
            assert rx.wait_for(lambda: any(key[0] != run for key in rx.files), timeout=bound)
            assert rx.wait_for(
                lambda: sum(push.key == blocked for push in rx.pushes) > 1,
                timeout=bound,
            )
            assert set(location.glob("*.duckdb")) == retained
            assert all(
                push.key == blocked and push.action == HTTPStatus.REQUEST_ENTITY_TOO_LARGE
                for push in rx.pushes
                if push.key[0] == run
            )
            rx.clear_fault(blocked)
            reports.append(sweeper.finish())
    assert not list(case.root.rglob("*.duckdb*"))
    assert not compare(rx, reports)


def _calibrate_run_limit(case: Case, family: Family) -> tuple[Config, Report]:
    """Measure a checkpointed file from a sibling writing the same rows on this DuckDB."""
    run = family.start_task(1, config=case.rotating)
    count = case.first_file(family, 1)
    _wait_for(
        lambda: family.snapshot(1)["production"]["push_failures"] > 0,
        "the sibling's first file did not close",
    )
    path = case.root / run / "00000001.duckdb"
    assert not path.with_suffix(".duckdb.wal").exists()
    size = path.stat().st_size
    limit = size + size // 2
    family.write([1], case.scale - count, mode=case.mode)
    return replace(case.rotating, run_disk_limit=limit), family.end(1)


def _disk_pressure(case: Case, family: Family, first: int) -> None:
    family.write([0], case.scale - first, mode=case.mode)
    family.wait_stored(0)
    _wait_for(
        lambda: family.snapshot(0)["tables"][case.table]["failures"]["lost_after_store"] > 0,
        "disk pressure did not delete any of the live run's closed files",
    )


def test_disk_pressure_deletes_live_and_swept_files_while_down(case: Case) -> None:
    """Apply root pressure to the sealed leftovers; restore the receiver after all writes."""
    rx = case.receiver
    rx.down()
    with case.family("writers") as family:
        constrained, sibling = _calibrate_run_limit(case, family)
        run = family.start_task(0, config=constrained)
        first = case.first_file(family)
        _wait_for(lambda: family.snapshot(0)["production"]["push_failures"] > 0, "file open")
        _disk_pressure(case, family, first)
        live = family.end(0)
        remaining = {int(path.stem) for path in (case.root / run).glob("*.duckdb")}
        # File one had already closed before the second phase. Even if a retry
        # held it during eviction, at least one of the numbered files has gone.
        last = max(remaining | {2})
        assert set(range(1, last + 1)) - remaining
        reports = [live, sibling, *case.other_tasks(family, 2), family.finish()]

    # Base the limit on the *closed* files. Their WALs have been checkpointed away.
    retained = {path: path.stat().st_size for path in case.root.glob("*/*.duckdb")}
    assert not list(case.root.rglob("*.wal"))
    limit = sum(retained.values()) - min(retained.values())
    with case.family(
        "sweeper", sweep=True, config=replace(case.config, root_disk_limit=limit)
    ) as family:
        _wait_for(lambda: family.snapshot(-1)["production"]["swept_rows_lost"] > 0, "no root loss")
        assert any(not path.exists() for path in retained)
        assert sum(size for path, size in retained.items() if path.exists()) <= limit
        assert not rx.pushes
        rx.up()
        reports.append(family.finish())
    assert not list(case.root.rglob("*.duckdb*"))
    assert compare(rx, reports)


def test_disk_pressure_preserves_a_push_in_progress(case: Case) -> None:
    """Other files are deleted before the held push succeeds on its very first attempt."""
    rx = case.receiver
    rx.down()
    with case.family("writers") as family:
        constrained, sibling = _calibrate_run_limit(case, family)
        rx.up()
        run = family.start_task(0, config=constrained, final_push=True)
        key = (run, 1)
        held = rx.fault("slow", key, once=True)
        first = case.first_file(family)
        assert held.entered.wait(_SHUTDOWN)
        _disk_pressure(case, family, first)
        path = case.root / run / "00000001.duckdb"
        assert path.exists()
        assert family.snapshot(0)["confirmed_position"] == 0
        held.release.set()
        _wait_for(lambda: family.snapshot(0)["confirmed_position"] > 0, "pinned file not confirmed")
        live = family.end(0)
        assert live.snapshot["production"]["push_failures"] == 0
        assert [push.action for push in rx.pushes if push.key == key] == ["slow"]
        reports = [live, sibling, *case.other_tasks(family, 2), family.finish()]
    reports.append(case.drain())
    missing = compare(rx, reports)
    assert set(missing) == {(run, case.table)}
    assert (
        len(missing[run, case.table])
        == live.snapshot["tables"][case.table]["failures"]["lost_after_store"]
    )
