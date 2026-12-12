# Copyright 2026 Steven Cutting
"""Compare the processes' write journals with files stored by the receiver."""

from __future__ import annotations

from collections import Counter, defaultdict
from itertools import chain
from typing import TYPE_CHECKING

from done_workload import expected

if TYPE_CHECKING:
    from collections.abc import Mapping

    from done_workload import Report
    from receiver import Receiver

Table = tuple[str, str]  # Producer run id and table name in the ops namespace.


def _counted(failures: Mapping[str, object]) -> int:
    total = 0
    for kind, count in failures.items():
        if kind.startswith(("rejected_", "lost_")) or kind == "discarded_writer_stopped":
            assert isinstance(count, int)
            total += count
    return total


def _swept_losses(reports: dict[str, Report]) -> Counter[Table]:
    """Attribute a sweeping parent's per-file warnings back to the single source table."""
    totals: Counter[Table] = Counter()
    files = set()
    for report in reports.values():
        lost = 0
        for warning in report.warnings:
            source = warning.get("source_run_id")
            if source == report.run_id or "rows_lost" not in warning:
                continue
            rows = warning["rows_lost"]
            assert isinstance(source, str)
            assert isinstance(rows, int)
            assert rows > 0
            key = source, warning["file_number"]
            assert key not in files, key
            files.add(key)
            (table,) = reports[source].writes
            totals[source, table] += rows
            lost += rows
        assert lost == report.snapshot["production"]["swept_rows_lost"], report.run_id
    return totals


def compare(
    receiver: Receiver, reports: list[Report], *, shutdown: bool = False
) -> dict[Table, set[int]]:
    """Verify payloads and uniqueness, then return each time series' missing write numbers."""
    assert not receiver.failures, receiver.failures
    by_id = {report.run_id: report for report in reports}
    assert len(reports) == len(by_id)
    swept = _swept_losses(by_id)
    writes = {
        (report.run_id, table): set(numbers)
        for report in reports
        for table, numbers in report.writes.items()
    }
    positions: dict[str, set[int]] = defaultdict(set)
    received: dict[Table, set[int]] = defaultdict(set)
    for (run, _), file in receiver.files.items():
        for row in file.rows():
            assert row.run_id == run
            assert row.table[0] == "ops"
            table = run, row.table[1]
            number = row.values["number"]
            assert isinstance(number, int)
            assert number in writes[table], (table, number)
            assert number not in received[table], row
            assert row.position not in positions[run], row
            assert 0 < row.position <= by_id[run].snapshot["last_position"], row
            received[table].add(number)
            positions[run].add(row.position)
            assert (row.values, row.attribution, row.tenant) == expected(table[1], number), (
                table,
                number,
            )
    missing = {}
    for run, report in by_id.items():
        journal = report.writes.values()
        assert len(set(chain.from_iterable(journal))) == sum(map(len, journal)), run
        assert report.writes.keys() <= report.snapshot["tables"].keys()
        assert report.snapshot["production"]["unreadable_databases"] == 0
        assert not any(report.snapshot["discards"].values())
        for name, counters in report.snapshot["tables"].items():
            failures = counters["failures"]
            assert shutdown or failures["lost_shutdown"] == 0, (run, name, failures)
            if name == "job_state":
                continue
            table = run, name
            absent = writes.get(table, set()) - received[table]
            counted = swept[table] + _counted(failures)
            if shutdown and failures["lost_shutdown"]:
                assert len(absent) <= counted, (table, len(absent), counted)
            else:
                assert len(absent) == counted, (table, len(absent), counted)
            if absent:
                missing[table] = absent
    return missing
